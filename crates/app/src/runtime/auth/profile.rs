//! Reduce verified claims to a display label and an optional, tenant-owned link.
//! Only the issuer and subject are used for workspace ownership.
use super::{Account, AuthError};
use openidconnect::core::{
    CoreGenderClaim, CoreJweContentEncryptionAlgorithm, CoreJwsSigningAlgorithm,
};
use openidconnect::{AdditionalClaims, IdToken, IdTokenClaims};
use serde::{Deserialize, Serialize};
use url::Url;

#[derive(Debug, Deserialize, Serialize)]
pub(super) struct LogtoClaims {
    username: Option<String>,
}

impl AdditionalClaims for LogtoClaims {}

pub(super) type LogtoIdToken = IdToken<
    LogtoClaims,
    CoreGenderClaim,
    CoreJweContentEncryptionAlgorithm,
    CoreJwsSigningAlgorithm,
>;

#[derive(Deserialize)]
pub(super) struct Profile {
    pub sub: String,
    email: Option<String>,
    username: Option<String>,
    phone_number: Option<String>,
    preferred_username: Option<String>,
    name: Option<String>,
}

impl Profile {
    pub fn from_claims(claims: &IdTokenClaims<LogtoClaims, CoreGenderClaim>) -> Self {
        Self {
            sub: claims.subject().to_string(),
            email: claims.email().map(|v| v.to_string()),
            username: claims.additional_claims().username.clone(),
            phone_number: claims.phone_number().map(|v| v.to_string()),
            preferred_username: claims.preferred_username().map(|v| v.to_string()),
            name: claims
                .name()
                .and_then(|name| name.get(None))
                .map(|v| v.to_string()),
        }
    }

    pub fn needs_userinfo(&self) -> bool {
        // Logto may expose the actual username only in UserInfo. A preferred
        // username alone is a display alias, even when it looks like a login.
        self.login_name().is_none()
            && (clean(&self.preferred_username).is_some()
                || (self.email().is_none() && self.phone().is_none()))
    }

    pub fn supplement(&mut self, other: Self) -> Result<(), AuthError> {
        if self.sub != other.sub {
            return Err(AuthError::Invalid);
        }
        if self.email().is_none() {
            self.email = other.email;
        }
        if self.login_name().is_none() {
            self.username = other.username;
        }
        if self.phone().is_none() {
            self.phone_number = other.phone_number;
        }
        if clean(&self.preferred_username).is_none() {
            self.preferred_username = other.preferred_username;
        }
        if clean(&self.name).is_none() {
            self.name = other.name;
        }
        Ok(())
    }

    fn email(&self) -> Option<&str> {
        clean(&self.email).filter(|s| {
            !s.contains(char::is_whitespace)
                && s.split_once('@').is_some_and(|(local, domain)| {
                    !local.is_empty() && !domain.is_empty() && !domain.contains('@')
                })
        })
    }

    fn login_name(&self) -> Option<&str> {
        self.username
            .as_deref()
            .filter(|s| (1..=128).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_lowercase()))
    }

    fn phone(&self) -> Option<String> {
        mask_phone(clean(&self.phone_number)?)
    }

    pub fn into_account(self, issuer: &str) -> Result<Account, AuthError> {
        let login = self.login_name();
        let phone = self.phone();
        let identifier = self.email().or(login).or(phone.as_deref());
        let label = identifier
            .map(str::to_owned)
            .or_else(|| display_alias(&self.preferred_username))
            .or_else(|| display_alias(&self.name))
            .unwrap_or_else(|| "工作区账号".to_owned());
        let password_page = if login.is_some() || phone.is_some() {
            // The security page displays the browser's current identity before
            // editing. A direct link to the password form skips this safeguard.
            // Build the URL only from the validated issuer, never from claims.
            Some(
                Url::parse(issuer)
                    .and_then(|url| url.join("/account/security?ui_locales=zh-CN"))
                    .map_err(|_| AuthError::Config)?,
            )
        } else {
            None
        };
        Ok(Account {
            label,
            password_page,
            identifiable: identifier.is_some(),
        })
    }
}

fn clean(value: &Option<String>) -> Option<&str> {
    value
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.contains(char::is_control))
}

fn display_alias(alias: &Option<String>) -> Option<String> {
    let value = clean(alias)?;
    // Some providers copy phone numbers into display names. Suppress mixed
    // labels containing a possible number when we cannot mask them reliably.
    mask_phone(value).or_else(|| {
        (value.chars().filter(char::is_ascii_digit).count() < 7).then(|| value.to_owned())
    })
}

fn mask_phone(value: &str) -> Option<String> {
    let number = value.strip_prefix('+').unwrap_or(value);
    if !number
        .bytes()
        .all(|b| b.is_ascii_digit() || b" ()-.".contains(&b))
    {
        return None;
    }
    let digits: String = number.chars().filter(char::is_ascii_digit).collect();
    if !(5..=15).contains(&digits.len()) {
        return None;
    }
    let last = &digits[digits.len() - 4..];
    Some(match digits.len() {
        13 if digits.starts_with("86") => format!("+86 {}****{last}", &digits[2..5]),
        // A bare 11-digit number starting with 1 can also be a local number.
        11 if value.starts_with("+1") => format!("+1 *** *** {last}"),
        _ => format!("****{last}"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    fn account(fields: Value) -> Account {
        let profile: Profile = serde_json::from_value(fields).unwrap();
        profile.into_account("https://tenant.example/oidc").unwrap()
    }

    #[test]
    fn login_names_and_phone_numbers_share_one_tenant_password_page() {
        for (data, label) in [
            (json!({"sub":"a","username":"linmei"}), "linmei"),
            (
                json!({"sub":"a","phone_number":"8613800001234"}),
                "+86 138****1234",
            ),
            (
                json!({"sub":"a","phone_number":"+1 (202) 555-0123"}),
                "+1 *** *** 0123",
            ),
            (json!({"sub":"a","phone_number":"12025550123"}), "****0123"),
            (json!({"sub":"a","phone_number":"13800001234"}), "****1234"),
            (
                json!({"sub":"a","phone_number":"+447700900123"}),
                "****0123",
            ),
            (
                json!({"sub":"a","username":"linmei","phone_number":"8613800001234"}),
                "linmei",
            ),
            (
                json!({"sub":"a","email":" owner@example.invalid ","username":"linmei",
                   "preferred_username":"other","name":"alias","profile":"https://unrelated.invalid"}),
                "owner@example.invalid",
            ),
        ] {
            let user = account(data);
            assert_eq!(user.label, label);
            assert!(user.identifiable);
            assert_eq!(
                user.password_page.unwrap().as_str(),
                "https://tenant.example/account/security?ui_locales=zh-CN"
            );
        }
    }

    #[test]
    fn alias_or_missing_profile_never_enables_binding_or_password_controls() {
        for (data, label) in [
            (json!({"sub":"a","name":"Name"}), "Name"),
            (
                json!({"sub":"a","preferred_username":"alias","name":"Name"}),
                "alias",
            ),
            (
                json!({"sub":"a","preferred_username":"+8613800001234"}),
                "+86 138****1234",
            ),
            (
                json!({"sub":"a","preferred_username":"手机 +86 138 0000 1234", "name":"Name"}),
                "Name",
            ),
            (
                json!({"sub":"a","email":"@","name":"电话 13800001234"}),
                "工作区账号",
            ),
            (
                json!({"sub":"a","email":" ","username":" ","phone_number":null}),
                "工作区账号",
            ),
            (
                json!({"sub":"a","phone_number":"1234","preferred_username":" "}),
                "工作区账号",
            ),
            (json!({"sub":"a","phone_number":"invalid"}), "工作区账号"),
            (json!({"sub":"a"}), "工作区账号"),
        ] {
            let user = account(data);
            assert_eq!(user.label, label);
            assert!(!user.identifiable);
            assert!(user.password_page.is_none());
        }
        let google =
            account(json!({"sub":"a","email":"user@example.invalid","preferred_username":"alias"}));
        assert!(google.identifiable);
        assert!(google.password_page.is_none());
    }

    #[test]
    fn admin_created_login_names_obey_the_lowercase_policy() {
        for (username, valid) in [
            ("a", true),
            (&"z".repeat(128), true),
            (&"a".repeat(129), false),
            ("", false),
            (" linmei ", false),
            ("LinMei", false),
            ("linmei2", false),
            ("lin_mei", false),
            ("中文", false),
            ("8613800001234", false),
        ] {
            let user = account(json!({"sub":"user","username": username}));
            assert_eq!(user.identifiable, valid);
            assert_eq!(user.password_page.is_some(), valid);
        }
    }
}
