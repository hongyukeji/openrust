use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode, decode_header, jwk::Jwk};
use serde_json::Value;

use super::{Driver, Email, Error, Profile, Tokens, drivers::string};

const MICROSOFT: &str = "https://login.microsoftonline.com";
const CONSUMERS: &str = "9188040d-6c67-4c5b-b112-36a304b66dad";

pub(super) enum Oidc {
    Google,
    Microsoft(String),
}

impl Oidc {
    pub(super) fn microsoft(tenant: String) -> Result<Self, Error> {
        if tenant.is_empty()
            || tenant.split('.').any(|label| {
                label.is_empty()
                    || !label
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
            })
        {
            return Err(Error::Unavailable);
        }
        Ok(Self::Microsoft(tenant.to_ascii_lowercase()))
    }

    async fn signed_claims(&self, tokens: &Tokens<'_>) -> Result<Value, Error> {
        let token = tokens.response.id_token()?;
        let header = decode_header(token).map_err(|_| invalid_token())?;
        let kid = header
            .kid
            .as_deref()
            .filter(|kid| !kid.is_empty())
            .ok_or_else(invalid_token)?;
        if header.alg != Algorithm::RS256 {
            return Err(invalid_token());
        }

        let key_url = match self {
            Self::Google => "https://www.googleapis.com/oauth2/v3/certs".to_owned(),
            Self::Microsoft(tenant) => format!("{MICROSOFT}/{tenant}/discovery/v2.0/keys"),
        };
        let response = tokens
            .http
            .pending_request()
            .without_redirecting()
            .accept_json()
            .get(&key_url)
            .await
            .map_err(|_| invalid_token())?;
        if !response.successful() {
            return Err(invalid_token());
        }
        let keys: Value = response.json().map_err(|_| invalid_token())?;
        let mut matches = keys
            .get("keys")
            .and_then(Value::as_array)
            .ok_or_else(invalid_token)?
            .iter()
            .filter(|key| key.get("kid").and_then(Value::as_str) == Some(kid));
        let material = matches.next().ok_or_else(invalid_token)?;
        if matches.next().is_some()
            || material.get("kty").and_then(Value::as_str) != Some("RSA")
            || material
                .get("use")
                .is_some_and(|value| value.as_str() != Some("sig"))
            || material
                .get("alg")
                .is_some_and(|value| value.as_str() != Some("RS256"))
            || material.get("key_ops").is_some_and(|ops| {
                !ops.as_array()
                    .is_some_and(|ops| ops.iter().any(|op| op.as_str() == Some("verify")))
            })
        {
            return Err(invalid_token());
        }
        let key: Jwk = serde_json::from_value(material.clone()).map_err(|_| invalid_token())?;
        let key = DecodingKey::from_jwk(&key).map_err(|_| invalid_token())?;
        let mut validation = Validation::new(Algorithm::RS256);
        validation.set_audience(&[tokens.client_id]);
        validation.set_required_spec_claims(&["exp", "iss", "aud"]);
        validation.leeway = 0;
        validation.validate_nbf = true;
        let claims = decode::<Value>(token, &key, &validation)
            .map_err(|_| invalid_token())?
            .claims;

        let audiences = claims.get("aud").and_then(Value::as_array);
        let authorized_party = claims.get("azp").and_then(Value::as_str);
        if (claims.get("azp").is_some() || audiences.is_some_and(|audiences| audiences.len() > 1))
            && authorized_party != Some(tokens.client_id)
        {
            return Err(invalid_token());
        }
        if let Self::Microsoft(_) = self {
            let tenant = required(&claims, "tid")?;
            let issuer = required(&claims, "iss")?;
            if let Some(key_issuer) = material.get("issuer") {
                let key_issuer = key_issuer.as_str().ok_or_else(invalid_token)?;
                if key_issuer.replace("{tenantid}", &tenant) != issuer {
                    return Err(invalid_token());
                }
            }
        }
        Ok(claims)
    }
}

impl Driver for Oidc {
    fn authorize_url(&self) -> String {
        match self {
            Self::Google => "https://accounts.google.com/o/oauth2/v2/auth".into(),
            Self::Microsoft(tenant) => format!("{MICROSOFT}/{tenant}/oauth2/v2.0/authorize"),
        }
    }

    fn token_url(&self) -> String {
        match self {
            Self::Google => "https://oauth2.googleapis.com/token".into(),
            Self::Microsoft(tenant) => format!("{MICROSOFT}/{tenant}/oauth2/v2.0/token"),
        }
    }

    fn scopes(&self) -> &[&str] {
        &["openid", "email", "profile"]
    }

    async fn user(&self, tokens: &Tokens<'_>) -> Result<Profile, Error> {
        let claims = self.signed_claims(tokens).await?;
        let issuer = required(&claims, "iss")?;
        let (id, verified, avatar) = match self {
            Self::Google => {
                if !matches!(
                    issuer.as_str(),
                    "https://accounts.google.com" | "accounts.google.com"
                ) {
                    return Err(invalid_token());
                }
                (
                    required(&claims, "sub")?,
                    claims.get("email_verified").and_then(Value::as_bool) == Some(true),
                    string(&claims, "picture"),
                )
            }
            Self::Microsoft(configured) => {
                let tenant = required(&claims, "tid")?;
                let tenant_id = uuid::Uuid::parse_str(&tenant).map_err(|_| invalid_token())?;
                let expected_issuer = format!("{MICROSOFT}/{tenant}/v2.0");
                let allowed = match configured.as_str() {
                    "consumers" => tenant == CONSUMERS,
                    "organizations" => tenant != CONSUMERS,
                    other => {
                        uuid::Uuid::parse_str(other).map_or(true, |expected| expected == tenant_id)
                    }
                };
                if !allowed || issuer != expected_issuer {
                    return Err(invalid_token());
                }
                let verified = tenant == CONSUMERS
                    || matches!(claims.get("xms_edov"), Some(Value::Bool(true)))
                    || matches!(
                        claims.get("xms_edov").and_then(Value::as_str),
                        Some("1" | "true")
                    );
                (required(&claims, "oid")?, verified, None)
            }
        };
        Ok(Profile {
            id,
            name: string(&claims, "name"),
            email: string(&claims, "email").map(|address| Email { address, verified }),
            avatar,
            raw: claims,
            ..Profile::default()
        })
    }
}

fn required(claims: &Value, key: &str) -> Result<String, Error> {
    string(claims, key)
        .filter(|value| !value.is_empty())
        .ok_or_else(invalid_token)
}

pub(super) fn invalid_token() -> Error {
    Error::Provider("供应商 ID Token 无效".into())
}
