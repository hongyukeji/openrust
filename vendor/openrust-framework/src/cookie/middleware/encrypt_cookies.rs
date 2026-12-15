use std::{collections::HashSet, sync::Arc};

use ::http::{
    HeaderMap, HeaderValue,
    header::{COOKIE, SET_COOKIE},
};
use percent_encoding::{percent_decode_str, utf8_percent_encode};
use serde_json::Value;
use zeroize::Zeroizing;

use crate::{
    contracts::{container::Container as _, encryption::Encrypter, http::Middleware},
    cookie::{CookieEncryption, CookieError, CookieValuePrefix},
    http::{BorrowedNext, HttpError, HttpFuture, Request, Response},
};

/// Decrypts request cookies and encrypts response cookies for the application.
pub struct EncryptCookies {
    encrypter: Option<Arc<dyn Encrypter>>,
    except: Arc<HashSet<String>>,
}

impl EncryptCookies {
    pub fn new(encrypter: Arc<dyn Encrypter>) -> Self {
        Self {
            encrypter: Some(encrypter),
            except: Arc::default(),
        }
    }

    pub(crate) fn for_application(except: Arc<HashSet<String>>) -> Self {
        Self {
            encrypter: None,
            except,
        }
    }

    fn resolve_encrypter(&self) -> Result<Arc<dyn Encrypter>, HttpError> {
        if let Some(encrypter) = &self.encrypter {
            return Ok(encrypter.clone());
        }
        crate::support::facades::current_container()
            .ok_or(CookieError)?
            .get::<dyn Encrypter>(crate::container::ServiceKey::typed::<dyn Encrypter>())
            .map_err(Into::into)
    }

    pub fn disable_for(&mut self, names: impl IntoIterator<Item = impl Into<String>>) {
        Arc::make_mut(&mut self.except).extend(names.into_iter().map(Into::into));
    }

    pub fn is_disabled(&self, name: &str) -> bool {
        self.except.contains(name)
    }

    fn decrypt_value(encrypter: &dyn Encrypter, name: &str, value: &mut Value) -> Result<(), ()> {
        match value {
            Value::String(ciphertext) => {
                *value = CookieEncryption::decrypt_request_value(encrypter, name, ciphertext)?
                    .map_or(Value::Null, Value::String);
            }
            Value::Array(items) => {
                for (index, value) in items.iter_mut().enumerate() {
                    Self::decrypt_value(encrypter, &format!("{name}[{index}]"), value)?;
                }
            }
            Value::Object(items) => {
                for (key, value) in items {
                    Self::decrypt_value(encrypter, &format!("{name}[{key}]"), value)?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn decrypt(
        &self,
        encrypter: &dyn Encrypter,
        cookies: &mut Value,
        plaintext: Option<&crate::testing::PlaintextRequestCookies>,
    ) {
        let apply = |name: &str, value: &mut Value| {
            if !self.is_disabled(name)
                && !plaintext.is_some_and(|cookies| cookies.0.contains(name))
                && Self::decrypt_value(encrypter, name, value).is_err()
            {
                *value = Value::Null;
            }
        };
        match cookies {
            Value::Object(cookies) => {
                for (name, value) in cookies {
                    apply(name, value);
                }
            }
            Value::Array(cookies) => {
                for (index, value) in cookies.iter_mut().enumerate() {
                    apply(&index.to_string(), value);
                }
            }
            _ => {}
        }
    }

    fn encrypt(&self, encrypter: &dyn Encrypter, response: &mut Response) -> Result<(), HttpError> {
        let parts = response.parts_mut();
        let cookies = parts
            .extensions
            .remove::<crate::cookie::ResponseCookies>()
            .unwrap_or_default();
        let headers = &mut parts.headers;
        if !headers.contains_key(SET_COOKIE) {
            return Ok(());
        }
        let encrypted = headers
            .get_all(SET_COOKIE)
            .iter()
            .map(|header| {
                let cookie = cookies
                    .0
                    .iter()
                    .find(|(current, _)| current == header)
                    .map(|(_, cookie)| cookie);
                self.encrypt_header(encrypter, header, cookie)
            })
            .collect::<Result<Vec<_>, _>>()?;
        headers.remove(SET_COOKIE);
        for header in encrypted {
            headers.append(SET_COOKIE, header);
        }
        Ok(())
    }

    fn encrypt_header(
        &self,
        encrypter: &dyn Encrypter,
        header: &HeaderValue,
        cookie: Option<&crate::cookie::Cookie>,
    ) -> Result<HeaderValue, HttpError> {
        let text = header.to_str().map_err(|_| CookieError)?;
        let (pair, attributes) = text.split_once(';').unwrap_or((text, ""));
        let (name, value) = pair.split_once('=').ok_or(CookieError)?;
        let decoded_name = match cookie {
            Some(cookie) => std::borrow::Cow::Borrowed(cookie.name()),
            None => percent_decode_str(name.trim())
                .decode_utf8()
                .map_err(|_| CookieError)?,
        };
        if self.is_disabled(&decoded_name) {
            return Ok(header.clone());
        }
        let value = match cookie {
            Some(cookie) => std::borrow::Cow::Borrowed(cookie.value().unwrap_or_default()),
            None => percent_decode_str(value)
                .decode_utf8()
                .map_err(|_| CookieError)?,
        };
        let mut clear = Zeroizing::new(Vec::with_capacity(41 + value.len()));
        clear.extend_from_slice(&CookieValuePrefix::create(
            &decoded_name,
            encrypter.get_key(),
        ));
        clear.extend_from_slice(value.as_bytes());
        let ciphertext =
            encrypter
                .encrypt_string(&clear)
                .map_err(|source| HttpError::Internal {
                    source: Box::new(source),
                })?;
        let ciphertext =
            utf8_percent_encode(&ciphertext, super::super::cookie_definition::URL_ENCODE);
        let mut wire = format!("{name}={ciphertext}");
        // 浏览器预算只计编码后的名称、等号和密文，不计 Path 等属性。
        if let Some(limit) = cookie.and_then(crate::cookie::Cookie::encrypted_header_limit)
            && wire.len() > limit
        {
            use crate::support::facades::Config;

            let error = crate::fail(format!(
                "加密会话 Cookie 为 {} 字节，超过浏览器的 {limit} 字节限制，请减少会话数据或改用服务端驱动",
                wire.len()
            ));
            if Config::get("app.debug")?.and_then(|value| value.as_bool()) == Some(true)
                || Config::get("app.env")?
                    .as_ref()
                    .and_then(|value| value.as_str())
                    == Some("testing")
            {
                return Err(error.into());
            }
            crate::report(error);
        }
        if !attributes.is_empty() {
            wire.push(';');
            wire.push_str(attributes);
        }
        if wire.len() > 64 * 1024 {
            return Err(CookieError.into());
        }
        let mut result = HeaderValue::from_str(&wire).map_err(|_| CookieError)?;
        result.set_sensitive(true);
        Ok(result)
    }
}

impl Middleware for EncryptCookies {
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
        next: BorrowedNext<'a>,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async move {
            let encrypter = self.resolve_encrypter()?;
            let mut cookies = request.cookie_input(None)?.unwrap_or_default();
            let plaintext = request
                .extensions()
                .get::<crate::testing::PlaintextRequestCookies>();
            self.decrypt(encrypter.as_ref(), &mut cookies, plaintext);
            let plaintext = plaintext.cloned();
            let mut request_headers = HeaderMap::new();
            for value in request.headers().get_all(COOKIE) {
                request_headers.append(COOKIE, value.clone());
            }
            let previous = request.replace_cookies(Some(cookies));
            let previous_encryption = request.cookie_encryption.replace(CookieEncryption {
                encrypter: encrypter.clone(),
                exceptions: self.except.clone(),
                request_headers: Arc::new(request_headers),
                plaintext,
            });
            let mut response = next.run(request).await;
            request.cookie_encryption = previous_encryption;
            request.replace_cookies(previous);
            self.encrypt(encrypter.as_ref(), &mut response)?;
            Ok(response)
        })
    }
}
