use super::{
    request::authorized, DriveError, DriveStage, DriveToken, GoogleDriveClient, ENVIRONMENT,
};
use crate::error::{CoreError, CoreResult};
use reqwest::{header, Response};
use serde_json::{json, Value};
use std::collections::HashSet;

const FIELDS: &str = "id,name,spaces,trashed,createdTime,size,appProperties,version";

pub(super) fn unavailable() -> CoreError {
    DriveError::invalid(DriveStage::Metadata)
}

pub(super) fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 512
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
}

pub(super) fn file_id(file: &Value) -> CoreResult<&str> {
    file["id"]
        .as_str()
        .filter(|id| valid_id(id))
        .ok_or_else(unavailable)
}

pub(super) fn in_app_data(file: &Value) -> bool {
    file["trashed"] == false
        && file["spaces"]
            .as_array()
            .is_some_and(|v| v.iter().any(|s| s == "appDataFolder"))
}

pub(super) fn untagged(file: &Value) -> bool {
    in_app_data(file)
        && (file.get("appProperties").is_none()
            || file["appProperties"]
                .as_object()
                .is_some_and(|props| props.is_empty()))
}

impl GoogleDriveClient {
    pub(super) fn prefix(&self, purpose: &str) -> String {
        format!("ost_v2_{ENVIRONMENT}_{}_{purpose}", self.owner.digest())
    }

    pub(super) fn properties(&self, purpose: &str, kind: &str) -> Value {
        json!({"ostOwner": self.owner.digest(), "ostEnv": ENVIRONMENT, "ostType": purpose, "ostKind": kind})
    }

    pub(super) fn owns(&self, file: &Value, purpose: &str) -> bool {
        let props = &file["appProperties"];
        in_app_data(file)
            && props["ostEnv"] == ENVIRONMENT
            && props["ostOwner"] == self.owner.digest()
            && props["ostType"] == purpose
    }

    pub(super) fn scope(&self, purpose: &str) -> String {
        format!(
            "appProperties has {{ key='ostOwner' and value='{}' }} and appProperties has {{ key='ostEnv' and value='{ENVIRONMENT}' }} and appProperties has {{ key='ostType' and value='{purpose}' }}",
            self.owner.digest()
        )
    }

    /// Filter metadata again at each caller. Never interpret a partial page as
    /// proof that a lock or a backup is absent.
    pub(super) async fn list_files(
        &self,
        token: &(impl DriveToken + ?Sized),
        query: &str,
    ) -> CoreResult<Vec<Value>> {
        let mut seen = HashSet::new();
        let mut ids = HashSet::new();
        let mut next = String::new();
        let mut files = Vec::new();
        loop {
            let mut req = self.http.get(format!("{}/files", self.api_base)).query(&[
                ("spaces", "appDataFolder"),
                ("q", &format!("({query}) and trashed = false")),
                (
                    "fields",
                    &format!("nextPageToken,incompleteSearch,files({FIELDS})"),
                ),
                ("orderBy", "createdTime desc"),
                ("pageSize", "100"),
            ]);
            if !next.is_empty() {
                req = req.query(&[("pageToken", &next)]);
            }
            let page: Value = authorized(req, token, DriveStage::List)
                .await?
                .json()
                .await
                .map_err(|_| DriveError::invalid(DriveStage::List))?;
            if page["incompleteSearch"] == true {
                return Err(unavailable());
            }
            for file in page["files"].as_array().ok_or_else(unavailable)? {
                if ids.insert(file_id(file)?.to_owned()) {
                    files.push(file.clone());
                }
            }
            match page.get("nextPageToken") {
                None | Some(Value::Null) => break,
                Some(Value::String(s)) if s.is_empty() => break,
                Some(Value::String(s)) if seen.insert(s.clone()) => next.clone_from(s),
                _ => return Err(unavailable()),
            }
        }
        Ok(files)
    }

    pub(super) fn file_url(&self, id: &str) -> CoreResult<String> {
        if !valid_id(id) {
            return Err(CoreError::OwnerMismatch);
        }
        Ok(format!("{}/files/{id}", self.api_base))
    }

    pub(super) async fn metadata(
        &self,
        token: &(impl DriveToken + ?Sized),
        id: &str,
    ) -> CoreResult<(Value, Option<header::HeaderValue>)> {
        let req = self
            .http
            .get(self.file_url(id)?)
            .query(&[("fields", FIELDS)]);
        let res = authorized(req, token, DriveStage::Metadata).await?;
        let etag = res.headers().get(header::ETAG).cloned();
        let file: Value = res.json().await.map_err(|_| unavailable())?;
        if file_id(&file)? != id || !in_app_data(&file) {
            return Err(CoreError::OwnerMismatch);
        }
        Ok((file, etag))
    }

    pub(super) async fn media(
        &self,
        token: &(impl DriveToken + ?Sized),
        file: &Value,
    ) -> CoreResult<Response> {
        let req = self
            .http
            .get(self.file_url(file_id(file)?)?)
            .query(&[("alt", "media")]);
        authorized(req, token, DriveStage::Download).await
    }

    pub(super) async fn upload(
        &self,
        token: &(impl DriveToken + ?Sized),
        name: &str,
        properties: Value,
        mime: &str,
        content: Vec<u8>,
    ) -> CoreResult<String> {
        let boundary = format!("ost_{}", uuid::Uuid::new_v4().simple());
        let meta = json!({"name": name, "parents": ["appDataFolder"], "appProperties": properties});
        let mut body = format!(
            "--{boundary}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n{meta}\r\n--{boundary}\r\nContent-Type: {mime}\r\n\r\n"
        ).into_bytes();
        body.extend_from_slice(&content);
        body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
        let req = self
            .http
            .post(format!("{}/files", self.upload_base))
            .query(&[("uploadType", "multipart"), ("fields", "id")])
            .header(
                header::CONTENT_TYPE,
                format!("multipart/related; boundary={boundary}"),
            )
            .body(body);
        let stage = if properties["ostType"] == "lock" {
            DriveStage::LockWrite
        } else {
            DriveStage::Upload
        };
        let file: Value = authorized(req, token, stage)
            .await?
            .json()
            .await
            .map_err(|_| DriveError::invalid(stage))?;
        Ok(file_id(&file)?.to_owned())
    }
}
