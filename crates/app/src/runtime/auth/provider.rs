use super::{AuthError, Refresh, Verified};
use crate::runtime::{callback::Callback, platform::open_external_url};
use chrono::{DateTime, TimeDelta, Utc};
use openidconnect::core::{
    CoreIdToken, CoreIdTokenVerifier, CoreJsonWebKeySet, CoreJwsSigningAlgorithm as Alg,
};
use openidconnect::{
    AccessToken, AccessTokenHash, ClientId, CsrfToken, IssuerUrl, Nonce, PkceCodeChallenge,
};
use ozon_sel_core::workspace::Owner;
use reqwest::{Client, RequestBuilder};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use std::time::Duration;
use url::Url;

#[cfg(test)]
#[path = "provider_tests.rs"]
mod tests;

const DEV_ISSUER: &str = "https://la3ni0.logto.app/oidc";
const DEV_CLIENT: &str = "tidfap11o3uw1twspoggn";
type Result<T> = std::result::Result<T, AuthError>;

#[derive(Clone)]
pub(super) struct Provider {
    issuer: String,
    client: String,
    http: Client,
}

#[derive(Deserialize)]
struct Discovery {
    issuer: String,
    authorization_endpoint: Url,
    token_endpoint: Url,
    jwks_uri: Url,
    userinfo_endpoint: Url,
    revocation_endpoint: Url,
    id_token_signing_alg_values_supported: Vec<String>,
    code_challenge_methods_supported: Vec<String>,
}

struct Metadata {
    doc: Discovery,
    keys: CoreJsonWebKeySet,
}

#[derive(Deserialize)]
struct TokenResponse {
    token_type: String,
    access_token: String,
    expires_in: i64,
    id_token: Option<CoreIdToken>,
    refresh_token: Option<String>,
}

#[derive(Deserialize)]
struct Profile {
    sub: String,
    email: Option<String>,
    name: Option<String>,
}

/// The token endpoint can invalidate the previous refresh grant before a
/// separate UserInfo request succeeds. A replacement alone proves no identity.
pub(super) enum Renewal {
    Verified(Verified),
    AwaitingProfile(Refresh),
}

impl Provider {
    pub fn configured() -> Result<Self> {
        if cfg!(debug_assertions) {
            return Self::new(DEV_ISSUER, DEV_CLIENT);
        }
        Self::production(option_env!("LOGTO_ISSUER"), option_env!("LOGTO_APP_ID"))
    }

    fn production(issuer: Option<&str>, client: Option<&str>) -> Result<Self> {
        let issuer = issuer.ok_or(AuthError::Config)?;
        let client = client.ok_or(AuthError::Config)?;
        if issuer.eq_ignore_ascii_case(DEV_ISSUER)
            || client == DEV_CLIENT
            || !issuer.starts_with("https://")
        {
            return Err(AuthError::Config);
        }
        Self::new(issuer, client)
    }

    pub(super) fn new(issuer: &str, client: &str) -> Result<Self> {
        let url = Url::parse(issuer).map_err(|_| AuthError::Config)?;
        let transport_ok = url.scheme() == "https"
            || (cfg!(test) && url.scheme() == "http" && url.host_str() == Some("127.0.0.1"));
        if !transport_ok
            || !safe_url(&url)
            || url.as_str() != issuer
            || url.path() != "/oidc"
            || client.is_empty()
            || !client
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
        {
            return Err(AuthError::Config);
        }
        let http = Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(7))
            .timeout(Duration::from_secs(15))
            .build()
            .map_err(|_| AuthError::Config)?;
        Ok(Self {
            issuer: issuer.to_owned(),
            client: client.to_owned(),
            http,
        })
    }

    async fn discovery(&self) -> Result<Discovery> {
        let doc: Discovery = response(
            self.http
                .get(format!("{}/.well-known/openid-configuration", self.issuer)),
        )
        .await?;
        let issuer = Url::parse(&self.issuer).map_err(|_| AuthError::Config)?;
        if doc.issuer != self.issuer
            || !doc
                .code_challenge_methods_supported
                .iter()
                .any(|s| s == "S256")
            || [
                &doc.token_endpoint,
                &doc.authorization_endpoint,
                &doc.userinfo_endpoint,
                &doc.revocation_endpoint,
                &doc.jwks_uri,
            ]
            .iter()
            .any(|url| {
                url.origin() != issuer.origin()
                    || !safe_url(url)
                    || !url.path().starts_with("/oidc/")
            })
        {
            return Err(AuthError::Invalid);
        }
        Ok(doc)
    }

    async fn discover(&self) -> Result<Metadata> {
        let doc = self.discovery().await?;
        let keys = response(self.http.get(doc.jwks_uri.clone())).await?;
        Ok(Metadata { doc, keys })
    }

    pub async fn sign_in(&self, choose_account: bool) -> Result<Verified> {
        self.interactive(choose_account, |url| {
            open_external_url(url.as_str()).map_err(|_| AuthError::Browser)
        })
        .await
    }

    async fn interactive(
        &self,
        choose_account: bool,
        launch: impl FnOnce(Url) -> Result<()>,
    ) -> Result<Verified> {
        let meta = self.discover().await?;
        let listener = Callback::bind("/oidc/callback").await?;
        let redirect = listener.redirect_uri();
        let state = CsrfToken::new_random();
        let nonce = Nonce::new_random();
        let (challenge, verifier) = PkceCodeChallenge::new_random_sha256();
        let mut auth = meta.doc.authorization_endpoint.clone();
        auth.query_pairs_mut().extend_pairs([
            ("client_id", self.client.as_str()),
            ("redirect_uri", &redirect),
            ("response_type", "code"),
            ("scope", "openid profile email offline_access"),
            ("code_challenge_method", "S256"),
            ("code_challenge", challenge.as_str()),
            ("state", state.secret()),
            ("nonce", nonce.secret()),
            ("ui_locales", "zh-CN"),
            (
                "prompt",
                if choose_account {
                    "login consent"
                } else {
                    "consent"
                },
            ),
        ]);
        launch(auth)?;
        let code = listener.wait(state.secret()).await?;
        let request = self.http.post(meta.doc.token_endpoint.clone()).form(&[
            ("grant_type", "authorization_code"),
            ("client_id", self.client.as_str()),
            ("code", &code),
            ("redirect_uri", &redirect),
            ("code_verifier", verifier.secret()),
        ]);
        let issued = Utc::now();
        let token = response(request).await?;
        self.identify(meta, issued, token, nonce.secret(), None)
            .await
    }

    fn accepts(&self, previous: &Refresh) -> bool {
        previous.issuer == self.issuer
            && previous.client == self.client
            && !previous.token.is_empty()
            && !previous.nonce.is_empty()
            && previous.owner.len() == 64
    }

    pub async fn refresh(&self, previous: &Refresh) -> Result<Renewal> {
        if !self.accepts(previous) {
            return Err(AuthError::Invalid);
        }
        let meta = self.discover().await?;
        let request = self.http.post(meta.doc.token_endpoint.clone()).form(&[
            ("grant_type", "refresh_token"),
            ("client_id", self.client.as_str()),
            ("refresh_token", &previous.token),
        ]);
        let issued = Utc::now();
        let token: TokenResponse = response(request).await?;
        let rotated = token
            .refresh_token
            .clone()
            .filter(|s| !s.is_empty() && *s != previous.token);
        let identity = self
            .identify(meta, issued, token, &previous.nonce, Some(previous))
            .await;
        match (identity, rotated) {
            (Ok(user), _) => Ok(Renewal::Verified(user)),
            (Err(AuthError::Network), Some(token)) => Ok(Renewal::AwaitingProfile(Refresh {
                token,
                ..previous.clone()
            })),
            (Err(err), _) => Err(err),
        }
    }

    pub async fn revoke(&self, refresh: &Refresh) {
        if !self.accepts(refresh) {
            return;
        }
        let Ok(doc) = self.discovery().await else {
            return;
        };
        let _ = self
            .http
            .post(doc.revocation_endpoint)
            .form(&[
                ("token", refresh.token.as_str()),
                ("token_type_hint", "refresh_token"),
                ("client_id", &self.client),
            ])
            .send()
            .await;
    }

    async fn identify(
        &self,
        meta: Metadata,
        now: DateTime<Utc>,
        token: TokenResponse,
        nonce: &str,
        previous: Option<&Refresh>,
    ) -> Result<Verified> {
        if !token.token_type.eq_ignore_ascii_case("bearer")
            || token.access_token.is_empty()
            || token.expires_in <= 0
        {
            return Err(AuthError::Invalid);
        }
        let mut expires = TimeDelta::try_seconds(token.expires_in)
            .and_then(|delta| now.checked_add_signed(delta))
            .ok_or(AuthError::Invalid)?;
        let check_owner = |subject: &str| {
            let owner =
                Owner::from_subject(&self.issuer, subject).map_err(|_| AuthError::Invalid)?;
            if previous.is_some_and(|r| r.owner != owner.digest()) {
                return Err(AuthError::Invalid);
            }
            Ok(owner)
        };
        let (owner, label) = if let Some(id) = token.id_token {
            let (subject, email, exp) = self.verify(
                meta.keys,
                &meta.doc,
                &id,
                &token.access_token,
                nonce,
                previous.is_some(),
            )?;
            let owner = check_owner(&subject)?;
            expires = expires.min(exp);
            let label = match email.filter(|s| !s.is_empty()) {
                Some(email) => Some(email),
                None => {
                    let info = self.profile(&meta.doc, &token.access_token).await?;
                    if info.sub != subject {
                        return Err(AuthError::Invalid);
                    }
                    info.email.or(info.name)
                }
            };
            (owner, label)
        } else if previous.is_some() {
            let info = self.profile(&meta.doc, &token.access_token).await?;
            (check_owner(&info.sub)?, info.email.or(info.name))
        } else {
            return Err(AuthError::Invalid);
        };
        if expires <= Utc::now() {
            return Err(AuthError::Expired);
        }
        let label = label
            .filter(|s| !s.trim().is_empty())
            .ok_or(AuthError::Invalid)?;
        let refresh = token
            .refresh_token
            .or_else(|| previous.map(|r| r.token.clone()))
            .filter(|t| !t.is_empty())
            .map(|token| Refresh {
                issuer: self.issuer.clone(),
                client: self.client.clone(),
                owner: owner.digest().to_owned(),
                nonce: nonce.to_owned(),
                token,
            });
        Ok(Verified {
            owner,
            label,
            expires,
            refresh,
        })
    }

    async fn profile(&self, doc: &Discovery, token: &str) -> Result<Profile> {
        response(
            self.http
                .get(doc.userinfo_endpoint.clone())
                .bearer_auth(token),
        )
        .await
    }

    fn verify(
        &self,
        keys: CoreJsonWebKeySet,
        doc: &Discovery,
        id: &CoreIdToken,
        access: &str,
        nonce: &str,
        renewing: bool,
    ) -> Result<(String, Option<String>, DateTime<Utc>)> {
        let allowed =
            doc.id_token_signing_alg_values_supported
                .iter()
                .filter_map(|name| match name.as_str() {
                    "ES384" => Some(Alg::EcdsaP384Sha384),
                    "ES256" => Some(Alg::EcdsaP256Sha256),
                    "RS256" => Some(Alg::RsaSsaPkcs1V15Sha256),
                    _ => None,
                });
        let verifier = CoreIdTokenVerifier::new_public_client(
            ClientId::new(self.client.clone()),
            IssuerUrl::new(self.issuer.clone()).map_err(|_| AuthError::Config)?,
            keys,
        )
        .set_allowed_algs(allowed);
        let claims = id
            .claims(&verifier, |got: Option<&Nonce>| {
                if got.map_or(renewing, |n| n.secret() == nonce) {
                    Ok(())
                } else {
                    Err("nonce".into())
                }
            })
            .map_err(|_| AuthError::Invalid)?;
        if claims.audiences().len() != 1
            || claims
                .authorized_party()
                .is_some_and(|p| p.as_str() != self.client)
            || claims.issue_time() > Utc::now() + TimeDelta::seconds(60)
            || claims.issue_time() >= claims.expiration()
        {
            return Err(AuthError::Invalid);
        }
        if let Some(expected) = claims.access_token_hash() {
            let actual = AccessTokenHash::from_token(
                &AccessToken::new(access.to_owned()),
                id.signing_alg().map_err(|_| AuthError::Invalid)?,
                id.signing_key(&verifier).map_err(|_| AuthError::Invalid)?,
            )
            .map_err(|_| AuthError::Invalid)?;
            if &actual != expected {
                return Err(AuthError::Invalid);
            }
        }
        Ok((
            claims.subject().to_string(),
            claims.email().map(|e| e.to_string()),
            claims.expiration(),
        ))
    }
}

fn safe_url(url: &Url) -> bool {
    url.username().is_empty()
        && url.password().is_none()
        && url.query().is_none()
        && url.fragment().is_none()
}

async fn response<T: DeserializeOwned>(request: RequestBuilder) -> Result<T> {
    let reply = request.send().await.map_err(|_| AuthError::Network)?;
    let status = reply.status();
    if status.is_server_error() || status.as_u16() == 429 || status.as_u16() == 408 {
        return Err(AuthError::Network);
    }
    if !status.is_success() {
        let error = reply.json::<serde_json::Value>().await.ok();
        return Err(match error.as_ref().and_then(|v| v["error"].as_str()) {
            Some("invalid_grant" | "invalid_token") => AuthError::Expired,
            Some("temporarily_unavailable" | "server_error") => AuthError::Network,
            _ => AuthError::Invalid,
        });
    }
    reply.json().await.map_err(|e| {
        if e.is_decode() {
            AuthError::Invalid
        } else {
            AuthError::Network
        }
    })
}
