use super::*;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use ring::{
    rand::SystemRandom,
    signature::{EcdsaKeyPair, KeyPair, ECDSA_P384_SHA384_FIXED_SIGNING as ES384},
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256, Sha384};
use std::collections::HashMap;
use wiremock::{
    matchers::{method, path},
    Mock, MockServer, Request, ResponseTemplate,
};

fn pair() -> EcdsaKeyPair {
    let rng = SystemRandom::new();
    let pk = EcdsaKeyPair::generate_pkcs8(&ES384, &rng).unwrap();
    EcdsaKeyPair::from_pkcs8(&ES384, pk.as_ref(), &rng).unwrap()
}

fn sign(key: &EcdsaKeyPair, claims: &Value) -> String {
    let header = URL_SAFE_NO_PAD.encode(br#"{"alg":"ES384","kid":"ephemeral","typ":"JWT"}"#);
    let payload = URL_SAFE_NO_PAD.encode(claims.to_string());
    let data = format!("{header}.{payload}");
    let signature = key.sign(&SystemRandom::new(), data.as_bytes()).unwrap();
    format!("{data}.{}", URL_SAFE_NO_PAD.encode(signature))
}

fn jwks(key: &EcdsaKeyPair) -> Value {
    let pk = key.public_key().as_ref();
    json!({"keys":[{"kty":"EC","use":"sig","kid":"ephemeral","crv":"P-384","alg":"ES384",
        "x":URL_SAFE_NO_PAD.encode(&pk[1..49]),"y":URL_SAFE_NO_PAD.encode(&pk[49..])}]})
}

fn claims(provider: &Provider) -> Value {
    let now = Utc::now().timestamp();
    json!({"iss":provider.issuer,"aud":provider.client,"exp":now+300,"iat":now,
        "sub":"account-A","email":"test@example.invalid","nonce":"challenge",
        "at_hash":URL_SAFE_NO_PAD.encode(&Sha384::digest(b"access")[..24])})
}

fn metadata(issuer: &str) -> Value {
    json!({
        "issuer":issuer,"authorization_endpoint":format!("{issuer}/auth"),
        "token_endpoint":format!("{issuer}/token"),"jwks_uri":format!("{issuer}/jwks"),
        "revocation_endpoint":format!("{issuer}/token/revocation"),
        "userinfo_endpoint":format!("{issuer}/me"),
        "id_token_signing_alg_values_supported":["ES384"],"code_challenge_methods_supported":["S256"],
    })
}

#[test]
fn signature_nonce_and_claims_are_mandatory() {
    let key = pair();
    let provider = Provider::new("https://fixture.example/oidc", "test").unwrap();
    let doc: Discovery = serde_json::from_value(metadata(&provider.issuer)).unwrap();
    let verify = |jwt: String, refresh| {
        let parsed = jwt.parse::<LogtoIdToken>().unwrap();
        provider.verify(
            serde_json::from_value(jwks(&key)).unwrap(),
            &doc,
            &parsed,
            "access",
            "challenge",
            refresh,
        )
    };
    let mut valid = claims(&provider);
    assert!(verify(sign(&key, &valid), false).is_ok());
    assert!(verify(sign(&pair(), &valid), false).is_err());
    for (field, value) in [
        ("iss", json!("https://other.invalid/oidc")),
        ("aud", json!("other")),
        ("aud", json!(["test", "untrusted"])),
        ("azp", json!("other")),
        ("exp", json!(Utc::now().timestamp() - 1)),
        ("iat", json!(Utc::now().timestamp() + 120)),
        ("nonce", json!("other")),
        ("at_hash", json!("other")),
    ] {
        let mut invalid = valid.clone();
        invalid[field] = value;
        assert!(verify(sign(&key, &invalid), false).is_err(), "{field}");
    }
    valid.as_object_mut().unwrap().remove("nonce");
    assert!(verify(sign(&key, &valid), false).is_err());
    assert!(verify(sign(&key, &valid), true).is_ok());
}

async fn setup(server: &MockServer, key: &EcdsaKeyPair) -> Provider {
    let issuer = format!("{}/oidc", server.uri());
    let provider = Provider::new(&issuer, "fixture").unwrap();
    for (endpoint, body) in [
        (".well-known/openid-configuration", metadata(&issuer)),
        ("jwks", jwks(key)),
    ] {
        Mock::given(method("GET"))
            .and(path(format!("/oidc/{endpoint}")))
            .respond_with(ResponseTemplate::new(200).set_body_json(body))
            .mount(server)
            .await;
    }
    provider
}

fn form(req: &Request) -> HashMap<String, String> {
    url::form_urlencoded::parse(&req.body)
        .into_owned()
        .collect()
}

#[tokio::test]
async fn browser_callback_pkce_rotation_userinfo_and_revocation() {
    let server = MockServer::start().await;
    let key = pair();
    let provider = setup(&server, &key).await;
    let mut valid = claims(&provider);
    let (tx, rx) = tokio::sync::oneshot::channel();
    let login = provider.interactive(true, |url| tx.send(url).map_err(|_| AuthError::Browser));
    let browser = async {
        let fields: HashMap<String, String> =
            rx.await.unwrap().query_pairs().into_owned().collect();
        assert_eq!(fields["prompt"], "login consent");
        assert_eq!(fields["scope"], "openid profile email phone offline_access");
        assert!(!fields.contains_key("direct_sign_in"));
        assert_eq!(fields["code_challenge_method"], "S256");
        let redirect = fields["redirect_uri"].clone();
        assert!(redirect.starts_with("http://127.0.0.1:"));
        valid["nonce"] = json!(fields["nonce"]);
        let jwt = sign(&key, &valid);
        let mut callback = Url::parse(&redirect).unwrap();
        callback
            .query_pairs_mut()
            .append_pair("state", &fields["state"])
            .append_pair("code", "example");
        let challenge = fields["code_challenge"].clone();
        Mock::given(method("POST")).and(path("/oidc/token"))
            .and(move |req:&Request| {
                let data=form(req);
                data["grant_type"]=="authorization_code" && data["code"]=="example"
                    && data["redirect_uri"]==redirect && data["client_id"]=="fixture"
                    && !data.contains_key("client_secret")
                    && URL_SAFE_NO_PAD.encode(Sha256::digest(data["code_verifier"].as_bytes()))==challenge
            })
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "id_token":jwt, "expires_in":3600, "access_token":"access","token_type":"Bearer","refresh_token":"first"
            }))).expect(1).mount(&server).await;
        assert!(Client::builder()
            .no_proxy()
            .build()
            .unwrap()
            .get(callback)
            .send()
            .await
            .unwrap()
            .status()
            .is_success());
    };
    let (verified, ()) = tokio::join!(login, browser);
    let verified = verified.unwrap();
    assert!(verified.expires <= Utc::now() + TimeDelta::seconds(301));
    assert_eq!(verified.account.label, "test@example.invalid");
    assert!(verified.account.password_page.is_none());
    let original = verified.refresh.unwrap();
    assert_eq!(original.token, "first");
    Mock::given(method("POST"))
        .and(path("/oidc/token"))
        .and(|req: &Request| form(req).get("refresh_token").is_some_and(|s| s == "first"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "expires_in":600, "access_token":"new","token_type":"bearer","refresh_token":"second"
        })))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/oidc/me"))
        .and(wiremock::matchers::header("Authorization", "Bearer new"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({"sub":"account-A","email":"changed@example.invalid"})),
        )
        .expect(1)
        .mount(&server)
        .await;
    let Renewal::Verified(renewed) = provider.refresh(&original).await.unwrap() else {
        panic!("verified subject expected")
    };
    assert!(verified.owner == renewed.owner);
    let rotated = renewed.refresh.unwrap();
    assert_eq!(rotated.token, "second");
    Mock::given(method("POST"))
        .and(path("/oidc/token/revocation"))
        .and(|req: &Request| {
            form(req)["token"] == "second" && form(req)["token_type_hint"] == "refresh_token"
        })
        .respond_with(ResponseTemplate::new(200))
        .expect(1)
        .mount(&server)
        .await;
    provider.revoke(&rotated).await;
}

#[tokio::test]
async fn mismatched_subject_invalid_grant_and_service_outage_are_distinct() {
    let server = MockServer::start().await;
    let provider = setup(&server, &pair()).await;
    let mut refresh = Refresh {
        issuer: provider.issuer.clone(),
        client: provider.client.clone(),
        owner: Owner::from_subject(&provider.issuer, "account-A")
            .unwrap()
            .digest()
            .to_owned(),
        nonce: "old".into(),
        token: "a".into(),
    };
    Mock::given(method("GET"))
        .and(path("/oidc/me"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({"sub":"account-B","email":"test@example.invalid"})),
        )
        .mount(&server)
        .await;
    for (token, status, body, expected) in [
        (
            "a",
            200,
            json!({"expires_in":600,"access_token":"new","token_type":"bearer"}),
            AuthError::Invalid,
        ),
        (
            "b",
            400,
            json!({"error":"invalid_grant"}),
            AuthError::Expired,
        ),
        ("c", 503, json!({}), AuthError::Network),
    ] {
        refresh.token = token.into();
        Mock::given(method("POST"))
            .and(path("/oidc/token"))
            .and(move |req: &Request| form(req)["refresh_token"] == token)
            .respond_with(ResponseTemplate::new(status).set_body_json(body))
            .expect(1)
            .mount(&server)
            .await;
        assert_eq!(provider.refresh(&refresh).await.err(), Some(expected));
    }
    refresh.issuer = "https://foreign.invalid/oidc".into();
    assert_eq!(
        provider.refresh(&refresh).await.err(),
        Some(AuthError::Invalid)
    );
}

fn issued_token(key: &EcdsaKeyPair, data: &Value) -> TokenResponse {
    TokenResponse {
        token_type: "Bearer".to_owned(),
        access_token: "access".to_owned(),
        expires_in: 3600,
        id_token: Some(sign(key, data).parse().unwrap()),
        refresh_token: Some("initial".to_owned()),
    }
}

#[tokio::test]
async fn signed_password_profiles_open_and_renew_without_email_or_name() {
    let server = MockServer::start().await;
    let key = pair();
    let provider = setup(&server, &key).await;
    let mut subject = claims(&provider);
    subject.as_object_mut().unwrap().remove("email");
    for (field, value, expected) in [
        ("username", "linmei", "linmei"),
        ("phone_number", "+8613800001234", "+86 138****1234"),
    ] {
        let mut data = subject.clone();
        data[field] = json!(value);
        let user = provider
            .identify(
                provider.discover().await.unwrap(),
                Utc::now(),
                issued_token(&key, &data),
                "challenge",
                None,
            )
            .await
            .unwrap();
        assert_eq!(user.account.label, expected);
        assert!(user.account.password_page.is_some());
        let grant = user.refresh.unwrap();
        let stored = serde_json::to_string(&grant).unwrap();
        assert!(!stored.contains(value));
        assert!(!stored.contains(expected));
        data.as_object_mut().unwrap().remove("nonce");
        let _token = Mock::given(method("POST"))
            .and(path("/oidc/token"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "access_token":"access","token_type":"Bearer","expires_in":600,
                "id_token":sign(&key,&data),"refresh_token":"renewed"
            })))
            .expect(1)
            .mount_as_scoped(&server)
            .await;
        let Renewal::Verified(fresh) = provider.refresh(&grant).await.unwrap() else {
            panic!("expected verified renewal")
        };
        assert!(fresh.owner == user.owner);
        assert!(fresh.account == user.account);
        assert_eq!(fresh.refresh.unwrap().token, "renewed");
    }
    assert!(server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .all(|req| req.url.path() != "/oidc/me"));
}

#[tokio::test]
async fn userinfo_can_supply_a_missing_login_only_for_the_signed_subject() {
    let server = MockServer::start().await;
    let key = pair();
    let provider = setup(&server, &key).await;
    let mut data = claims(&provider);
    data["preferred_username"] = json!("nickname");
    for (subject, same_user) in [("account-A", true), ("account-B", false)] {
        let _me = Mock::given(method("GET"))
            .and(path("/oidc/me"))
            .and(wiremock::matchers::header("Authorization", "Bearer access"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "sub":subject,"username":"linmei"
            })))
            .expect(1)
            .mount_as_scoped(&server)
            .await;
        let result = provider
            .identify(
                provider.discover().await.unwrap(),
                Utc::now(),
                issued_token(&key, &data),
                "challenge",
                None,
            )
            .await;
        if same_user {
            let user = result.unwrap();
            assert_eq!(user.account.label, "test@example.invalid");
            assert!(user.account.password_page.is_some());
        } else {
            assert_eq!(result.err(), Some(AuthError::Invalid));
        }
    }
}

#[tokio::test]
async fn userinfo_only_renewal_recognizes_phone_login_and_keeps_subject() {
    let server = MockServer::start().await;
    let key = pair();
    let provider = setup(&server, &key).await;
    let mut data = claims(&provider);
    data["email"] = json!(null);
    let _me = Mock::given(method("GET"))
        .and(path("/oidc/me"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "sub":"account-A","phone_number":"8613800001234"
        })))
        .expect(2)
        .mount_as_scoped(&server)
        .await;
    let user = provider
        .identify(
            provider.discover().await.unwrap(),
            Utc::now(),
            issued_token(&key, &data),
            "challenge",
            None,
        )
        .await
        .unwrap();
    assert_eq!(user.account.label, "+86 138****1234");
    Mock::given(method("POST"))
        .and(path("/oidc/token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "access_token":"new","token_type":"Bearer","expires_in":600
        })))
        .expect(1)
        .mount(&server)
        .await;
    let Renewal::Verified(fresh) = provider.refresh(&user.refresh.unwrap()).await.unwrap() else {
        panic!("expected a verified UserInfo response")
    };
    assert!(fresh.owner == user.owner);
    assert!(fresh.account == user.account);
}

#[tokio::test]
#[ignore = "live Logto dev tenant discovery, without user authorization"]
async fn development_discovery_and_loopback_redirect() {
    let provider = Provider::new(DEV_ISSUER, DEV_CLIENT).unwrap();
    verify_tenant(&provider, true, "66f2tjvfk570c6yftlzyg").await;
}

#[tokio::test]
#[ignore = "live production Logto discovery and anonymous authorization, no user session"]
async fn production_discovery_and_loopback_redirect() {
    let issuer = std::env::var("LOGTO_ISSUER").unwrap();
    let app = std::env::var("LOGTO_APP_ID").unwrap();
    let provider = Provider::production(Some(&issuer), Some(&app)).unwrap();
    verify_tenant(&provider, false, "u0itd05jzhm0576qwj48i").await;
}

async fn verify_tenant(provider: &Provider, development: bool, connector: &str) {
    let doc = provider.discover().await.unwrap().doc;
    let experience: Value = response(
        provider.http.get(
            Url::parse(&provider.issuer)
                .unwrap()
                .join("/api/.well-known/sign-in-exp")
                .unwrap(),
        ),
    )
    .await
    .unwrap();
    assert_eq!(experience["isDevelopmentTenant"], development);
    assert_eq!(experience["signInMode"], "SignInAndRegister");
    assert_eq!(
        experience["socialSignInConnectorTargets"],
        json!(["google"])
    );
    if development {
        assert_eq!(
            experience["signIn"]["methods"],
            json!([
                {"identifier":"username","password":true,"verificationCode":false,"isPasswordPrimary":true},
                {"identifier":"phone","password":true,"verificationCode":false,"isPasswordPrimary":true}
            ])
        );
        assert_eq!(
            experience["usernamePolicy"],
            json!({
                "caseSensitive":true, "minLength":1, "maxLength":128,
                "allowedChars":{"lowercase":true,"uppercase":false,"numbers":false,"underscore":false}
            })
        );
        assert_eq!(
            experience["forgotPassword"],
            json!({"phone":false,"email":false})
        );
    } else {
        // Keep the production contract separate until the password rollout.
        assert_eq!(experience["signIn"]["methods"], json!([]));
    }
    assert_eq!(experience["signUp"]["identifiers"], json!([]));
    assert_eq!(experience["signUp"]["secondaryIdentifiers"], json!([]));
    assert_eq!(experience["signUp"]["password"], false);
    assert_eq!(experience["signUp"]["verify"], false);
    assert_eq!(experience["socialSignIn"]["automaticAccountLinking"], false);
    assert_eq!(experience["socialSignIn"]["skipRequiredIdentifiers"], true);
    assert!(experience["socialConnectors"]
        .as_array()
        .unwrap()
        .iter()
        .any(|c| c["target"] == "google" && c["id"] == connector));
    if !development {
        assert_eq!(experience["socialConnectors"].as_array().unwrap().len(), 1);
        assert_eq!(experience["color"]["isDarkModeEnabled"], true);
        assert!(experience["customCss"]
            .as_str()
            .unwrap()
            .contains("Ozon 智能选品"));
    }
    let receiver = Callback::bind("/oidc/callback").await.unwrap();
    let uri = receiver.redirect_uri();
    let state = CsrfToken::new_random();
    let (challenge, _) = PkceCodeChallenge::new_random_sha256();
    let res = provider
        .http
        .get(doc.authorization_endpoint)
        .query(&[
            ("client_id", provider.client.as_str()),
            ("redirect_uri", uri.as_str()),
            ("response_type", "code"),
            ("scope", LOGIN_SCOPE),
            ("state", state.secret().as_str()),
            ("nonce", Nonce::new_random().secret().as_str()),
            ("code_challenge_method", "S256"),
            ("code_challenge", challenge.as_str()),
            ("prompt", "none"),
        ])
        .send()
        .await
        .map_err(|_| AuthError::Network)
        .unwrap();
    assert!(res.status().is_redirection());
    let redirect = Url::parse(res.headers()["location"].to_str().unwrap()).unwrap();
    assert!(redirect.as_str().starts_with(&format!("{uri}?")));
    assert!(redirect
        .query_pairs()
        .any(|(k, v)| k == "state" && v == *state.secret()));
    assert!(redirect
        .query_pairs()
        .any(|(k, v)| k == "error" && v == "login_required"));
}

#[test]
fn production_never_falls_back_to_development_or_untrusted_transport() {
    let issuer = Some("https://production.example/oidc");
    let client = Some("public-client");
    for (tenant, app) in [
        (None, client),
        (issuer, None),
        (Some(DEV_ISSUER), client),
        (issuer, Some(DEV_CLIENT)),
        (Some("http://127.0.0.1:9999/oidc"), client),
        (Some("https://production.example/oidc?issuer=test"), client),
        (Some("https://name@production.example/oidc"), client),
        (issuer, Some("")),
    ] {
        assert_eq!(
            Provider::production(tenant, app).err(),
            Some(AuthError::Config)
        );
    }
    assert!(Provider::production(issuer, client).is_ok());
}

#[tokio::test]
async fn rejects_discovery_endpoint_substitution_and_redirects() {
    let server = MockServer::start().await;
    let base = format!("{}/oidc", server.uri());
    let provider = Provider::new(&base, "fixture").unwrap();
    for field in [
        "issuer",
        "authorization_endpoint",
        "token_endpoint",
        "jwks_uri",
        "revocation_endpoint",
        "userinfo_endpoint",
    ] {
        let mut doc = metadata(&base);
        doc[field] = json!("https://foreign.invalid/oidc/token");
        let _guard = Mock::given(method("GET"))
            .and(path("/oidc/.well-known/openid-configuration"))
            .respond_with(ResponseTemplate::new(200).set_body_json(doc))
            .mount_as_scoped(&server)
            .await;
        assert_eq!(
            provider.discovery().await.err(),
            Some(AuthError::Invalid),
            "{field}"
        );
    }
    Mock::given(method("GET"))
        .and(path("/oidc/.well-known/openid-configuration"))
        .respond_with(ResponseTemplate::new(302).insert_header("location", "/elsewhere"))
        .mount(&server)
        .await;
    assert_eq!(provider.discovery().await.err(), Some(AuthError::Invalid));
    assert!(server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .all(|r| r.url.path() == "/oidc/.well-known/openid-configuration"));
}
