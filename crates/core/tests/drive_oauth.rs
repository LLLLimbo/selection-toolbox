use chrono::{DateTime, Duration, Utc};
use ozon_sel_core::{
    credentials::GoogleDriveCredential,
    drive::{DriveError, DriveIssue, DriveStage, GoogleDriveClient},
    error::{CoreError, CoreResult},
    workspace::Owner,
};
use serde_json::{json, Value};
use wiremock::{
    matchers::{header, method, path},
    Mock, MockServer, ResponseTemplate,
};

fn client(server: &MockServer) -> GoogleDriveClient {
    GoogleDriveClient::with_endpoints(
        &Owner::from_subject("https://example.invalid/oidc", "demo").unwrap(),
        server.uri(),
        server.uri(),
        format!("{}/token", server.uri()),
    )
}

fn legacy() -> GoogleDriveCredential {
    serde_json::from_value(json!({
        "client_id": "local-fixture", "client_secret": "private-fixture",
        "access_token": "previous-access", "refresh_token": "previous-refresh",
        "account_email":"original@example.invalid", "expires_at": null
    }))
    .unwrap()
}

async fn grant(client: &GoogleDriveClient) -> CoreResult<GoogleDriveCredential> {
    client
        .exchange_code(
            "local-fixture",
            None,
            "code",
            "http://127.0.0.1",
            "verifier",
        )
        .await
}

async fn token(server: &MockServer, response: ResponseTemplate, count: u64) {
    Mock::given(method("POST"))
        .and(path("/token"))
        .respond_with(response)
        .expect(count)
        .mount(server)
        .await;
}

fn assert_failure<T>(
    result: CoreResult<T>,
    stage: DriveStage,
    issue: DriveIssue,
    status: Option<u16>,
) {
    let Err(CoreError::Drive(error)) = result else {
        panic!("expected a typed Drive error")
    };
    assert_eq!(
        error,
        DriveError {
            stage,
            issue,
            status
        }
    );
    let text = format!("{error:?} {error}");
    assert_eq!(CoreError::Drive(error).code(), issue.code());
    if matches!(
        issue,
        DriveIssue::RequestFailed | DriveIssue::InvalidResponse
    ) {
        assert!(text.contains(issue.code()));
    }
    assert!(!text.contains("private-fixture") && !text.contains("example.invalid"));
}

fn issued() -> Value {
    json!({"scope":"https://www.googleapis.com/auth/drive.appdata https://www.googleapis.com/auth/userinfo.email",
        "access_token":"fixture-access", "refresh_token":"fixture-offline","expires_in":3600})
}

#[test]
fn pre_upgrade_grant_deserializes_without_inventing_an_expiration() {
    let cred = legacy();
    assert!(cred.account_id.is_none() && !cred.reauthorization_required);
    assert!(cred.refresh_token_expires_at.is_none());
    let debug = format!("{cred:?}");
    assert!(
        !debug.contains("fixture")
            && !debug.contains("previous")
            && !debug.contains("example.invalid")
    );
    let url = GoogleDriveClient::build_authorize_url(
        "local-fixture",
        "http://127.0.0.1",
        &GoogleDriveClient::generate_pkce(),
        true,
    )
    .unwrap();
    assert!(url.contains("access_type=offline") && url.contains("prompt=consent"));
}

#[tokio::test]
async fn only_a_rejected_refresh_identifies_a_lost_grant() {
    let server = MockServer::start().await;
    let api = client(&server);
    token(
        &server,
        ResponseTemplate::new(400).set_body_json(json!({
            "error":"invalid_grant","error_description":"private-fixture original@example.invalid"
        })),
        2,
    )
    .await;
    assert_failure(
        api.refresh_access_token(&legacy()).await,
        DriveStage::Refresh,
        DriveIssue::GrantExpired,
        Some(400),
    );
    assert_failure(
        grant(&api).await,
        DriveStage::Exchange,
        DriveIssue::ExchangeFailed,
        Some(400),
    );
    server.reset().await;
    token(
        &server,
        ResponseTemplate::new(400).set_body_json(json!({})),
        1,
    )
    .await;
    assert_failure(
        api.refresh_access_token(&legacy()).await,
        DriveStage::Refresh,
        DriveIssue::RequestFailed,
        Some(400),
    );
    server.reset().await;
    token(
        &server,
        ResponseTemplate::new(401).set_body_json(json!({"error":"invalid_client"})),
        1,
    )
    .await;
    assert_failure(
        api.refresh_access_token(&legacy()).await,
        DriveStage::Refresh,
        DriveIssue::ClientConfig,
        Some(401),
    );
}

#[tokio::test]
async fn empty_json_and_gateway_html_are_transient_even_when_refreshing() {
    for response in [
        ResponseTemplate::new(503).set_body_json(json!({})),
        ResponseTemplate::new(503).set_body_string("<html>private-fixture</html>"),
        ResponseTemplate::new(503).set_body_json(json!({"error":"invalid_grant"})),
    ] {
        let server = MockServer::start().await;
        token(&server, response, 3).await;
        assert_failure(
            client(&server).refresh_access_token(&legacy()).await,
            DriveStage::Refresh,
            DriveIssue::Server,
            Some(503),
        );
    }
}

#[tokio::test]
async fn drive_http_errors_distinguish_limits_from_permissions() {
    for (status, reason, issue) in [
        (401, "authError", DriveIssue::Unauthorized),
        (403, "insufficientPermissions", DriveIssue::Permissions),
        (403, "userRateLimitExceeded", DriveIssue::RateLimited),
        (403, "storageQuotaExceeded", DriveIssue::StorageFull),
        (403, "accessNotConfigured", DriveIssue::ClientConfig),
        (403, "domainPolicy", DriveIssue::Restricted),
        (429, "other", DriveIssue::RateLimited),
        (408, "other", DriveIssue::Timeout),
    ] {
        let server = MockServer::start().await;
        let response = ResponseTemplate::new(status)
            .insert_header("Retry-After", "60")
            .set_body_json(
                json!({"error":{"message":"private-fixture","errors":[{"reason":reason}]}}),
            );
        Mock::given(method("GET"))
            .and(path("/files"))
            .respond_with(response)
            .expect(1)
            .mount(&server)
            .await;
        assert_failure(
            client(&server).list_snapshots("test").await,
            DriveStage::List,
            issue,
            Some(status),
        );
    }
}

#[tokio::test]
async fn invalid_offline_grants_are_rejected_before_profile_or_lock_requests() {
    for (field, value, issue) in [
        ("refresh_token", json!("  "), DriveIssue::MissingRefresh),
        ("refresh_token", Value::Null, DriveIssue::MissingRefresh),
        (
            "scope",
            json!("email https://www.googleapis.com/auth/drive.file"),
            DriveIssue::Permissions,
        ),
        (
            "scope",
            json!("https://www.googleapis.com/auth/drive.appdata"),
            DriveIssue::Permissions,
        ),
        ("scope", Value::Null, DriveIssue::Permissions),
        ("access_token", Value::Null, DriveIssue::InvalidResponse),
        ("expires_in", json!(i64::MAX), DriveIssue::InvalidResponse),
        (
            "refresh_token_expires_in",
            json!(-1),
            DriveIssue::InvalidResponse,
        ),
    ] {
        let server = MockServer::start().await;
        let mut body = issued();
        body[field] = value;
        token(&server, ResponseTemplate::new(200).set_body_json(body), 1).await;
        assert_failure(
            grant(&client(&server)).await,
            DriveStage::Exchange,
            issue,
            None,
        );
        assert_eq!(server.received_requests().await.unwrap().len(), 1);
    }
}

#[tokio::test]
async fn identity_requires_a_verified_profile_and_stable_identifier() {
    for profile in [
        json!({"id":"subject","email":"account@example.invalid","verified_email":false}),
        json!({"email":"account@example.invalid","verified_email":true}),
        json!({"id":"subject","verified_email":true}),
    ] {
        let server = MockServer::start().await;
        token(
            &server,
            ResponseTemplate::new(200).set_body_json(issued()),
            1,
        )
        .await;
        Mock::given(method("GET"))
            .and(path("/userinfo"))
            .and(header("authorization", "Bearer fixture-access"))
            .respond_with(ResponseTemplate::new(200).set_body_json(profile))
            .expect(1)
            .mount(&server)
            .await;
        assert_failure(
            grant(&client(&server)).await,
            DriveStage::Profile,
            DriveIssue::Identity,
            None,
        );
    }
}

#[tokio::test]
async fn exchange_and_renewal_keep_or_rotate_offline_grants_and_known_lifetime() {
    let server = MockServer::start().await;
    let api = client(&server);
    let mut body = issued();
    body["refresh_token_expires_in"] = json!(86400);
    token(&server, ResponseTemplate::new(200).set_body_json(body), 1).await;
    Mock::given(method("GET"))
        .and(path("/userinfo"))
        .and(header("authorization", "Bearer fixture-access"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id":"subject","email":"account@example.invalid", "verified_email":true
        })))
        .expect(1)
        .mount(&server)
        .await;
    let issued = grant(&api).await.unwrap();
    assert_eq!(issued.account_id.as_deref(), Some("subject"));
    let exp =
        DateTime::parse_from_rfc3339(issued.refresh_token_expires_at.as_ref().unwrap()).unwrap();
    assert!(
        (exp.with_timezone(&Utc) - (Utc::now() + Duration::days(1)))
            .num_seconds()
            .abs()
            < 5
    );
    server.verify().await;
    server.reset().await;
    token(
        &server,
        ResponseTemplate::new(200).set_body_json(json!({
            "access_token":"first", "expires_in":3600
        })),
        1,
    )
    .await;
    let renewed = api.refresh_access_token(&issued).await.unwrap();
    assert_eq!(
        renewed.refresh_token_expires_at,
        issued.refresh_token_expires_at
    );
    assert!(renewed.refresh_token == issued.refresh_token);
    server.verify().await;
    server.reset().await;
    token(
        &server,
        ResponseTemplate::new(200).set_body_json(json!({
            "access_token":"second","refresh_token":"new-fixture","refresh_token_expires_in":7200,
            "scope":"email https://www.googleapis.com/auth/drive.appdata"
        })),
        1,
    )
    .await;
    let rotated = api.refresh_access_token(&renewed).await.unwrap();
    assert!(rotated.refresh_token == "new-fixture");
    assert!(rotated.expires_at.is_some());
    assert_ne!(
        rotated.refresh_token_expires_at,
        renewed.refresh_token_expires_at
    );
    assert_eq!(rotated.account_id, issued.account_id);
}
