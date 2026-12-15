use aws_lc_rs::hmac;

use crate::{
    auth::{AuthError, AuthResult},
    contracts::{auth::Authenticatable, config::Repository},
    encryption::{Encrypter, resolve_encrypter},
};
use subtle::ConstantTimeEq as _;

pub(crate) struct SessionFingerprint {
    encrypter: Encrypter,
    version_attribute: Option<serde_json::Value>,
}

impl SessionFingerprint {
    pub(crate) fn session_key(guard: &str) -> String {
        format!("password_hash_{guard}")
    }

    fn from_config(config: &dyn Repository) -> AuthResult<Self> {
        Ok(Self {
            encrypter: resolve_encrypter(config).map_err(AuthError::backend)?,
            version_attribute: config
                .get("auth.session_credential_version_attribute")
                .filter(|value| !value.is_null()),
        })
    }

    pub(crate) fn for_guard(config: &dyn Repository, guard: &str) -> crate::auth::AuthResult<Self> {
        let mut value = Self::from_config(config)?;
        if !super::credential_scope::guard_applies(config, guard)? {
            value.version_attribute = None;
        }
        Ok(value)
    }

    pub(crate) fn credential_version(
        &self,
        user: &dyn crate::contracts::auth::Authenticatable,
    ) -> crate::auth::AuthResult<Option<u64>> {
        let Some(attribute) = &self.version_attribute else {
            return Ok(None);
        };
        let attribute = attribute.as_str().filter(|name| !name.is_empty()).ok_or(
            crate::auth::AuthError::Configuration("auth.session_credential_version_attribute"),
        )?;
        Ok(Some(match user.get_auth_attribute(attribute)? {
            Some(crate::database::Value::Integer(value)) if value >= 0 => value as u64,
            Some(crate::database::Value::Unsigned(value)) => value,
            _ => {
                return Err(crate::auth::AuthError::Configuration(
                    "用户持久化凭据版本必须是非负整数",
                ));
            }
        }))
    }

    /// 应用可选择持久化版本列，使无本地密码账户也具有跨节点撤销点。
    fn sign_with(
        &self,
        key: &[u8],
        user: &dyn Authenticatable,
        guard: &str,
    ) -> AuthResult<Vec<u8>> {
        let key = hmac::Key::new(hmac::HMAC_SHA256, key);
        let Some(version) = self.credential_version(user)? else {
            let password = user.get_auth_password().unwrap_or_default();
            return Ok(hmac::sign(&key, password.as_bytes()).as_ref().to_vec());
        };
        let password = user.get_auth_password().unwrap_or_default();
        let identity = serde_json::to_string(&user.get_auth_identifier())?;
        let name = user.get_auth_identifier_name();
        let value = format!(
            "session-credentials:v1:{}:{}:{}:{}:{}:{}:{}",
            name.len(),
            name,
            identity.len(),
            identity,
            password.len(),
            password,
            version
        );
        let value = hmac::sign(&key, value.as_bytes());
        let mut input = format!("{}:{}:", guard.len(), guard).into_bytes();
        input.extend_from_slice(value.as_ref());
        Ok(hmac::sign(&key, &input).as_ref().to_vec())
    }

    pub(crate) fn sign_for_guard(
        &self,
        user: &dyn crate::contracts::auth::Authenticatable,
        guard: &str,
    ) -> crate::auth::AuthResult<Vec<u8>> {
        self.sign_with(self.encrypter.get_key(), user, guard)
    }

    pub(crate) fn signatures(
        &self,
        user: &dyn Authenticatable,
        guard: &str,
    ) -> AuthResult<Vec<Vec<u8>>> {
        self.encrypter
            .keys()
            .map(|key| self.sign_with(key, user, guard))
            .collect()
    }

    pub(crate) fn matches(
        &self,
        user: &dyn Authenticatable,
        guard: &str,
        stored: &[u8],
    ) -> AuthResult<bool> {
        for key in self.encrypter.keys() {
            if bool::from(stored.ct_eq(&self.sign_with(key, user, guard)?)) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    pub(crate) fn matches_session(
        &self,
        user: &dyn Authenticatable,
        guard: &str,
        stored: &serde_json::Value,
    ) -> AuthResult<bool> {
        let Ok(tag) = serde_json::from_value::<[u8; 32]>(stored.clone()) else {
            return Ok(false);
        };
        self.matches(user, guard, &tag)
    }
}
