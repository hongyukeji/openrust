use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::contracts::session::SessionHandler;

use super::{
    SessionError, SessionFuture, SessionResult,
    store::{unix_seconds, valid_id},
};

pub(super) const COOKIE_LIMIT: usize = 4096;

/// 会话由 EncryptCookies 整体加密，处理器只负责封装会话数据。
pub struct CookieSessionHandler {
    incoming: Option<Payload>,
    seconds: i64,
    pub(super) output: Arc<Mutex<String>>,
}

#[derive(Deserialize, Serialize)]
struct Payload {
    id: String,
    data: Map<String, Value>,
    expires: i64,
}

impl CookieSessionHandler {
    pub(super) fn new(cookie: Option<&str>, lifetime: Duration) -> SessionResult<Self> {
        let incoming = cookie
            .filter(|value| value.len() <= COOKIE_LIMIT)
            .and_then(|value| serde_json::from_str::<Payload>(value).ok())
            .filter(|payload| valid_id(&payload.id) && payload.expires > unix_seconds());
        Ok(Self {
            incoming,
            seconds: i64::try_from(lifetime.as_secs()).map_err(|_| SessionError::Configuration)?,
            output: Arc::default(),
        })
    }

    pub(super) fn incoming_id(&self) -> Option<&str> {
        self.incoming.as_ref().map(|payload| payload.id.as_str())
    }
}

impl SessionHandler for CookieSessionHandler {
    fn read<'a>(&'a mut self, id: &'a str) -> SessionFuture<'a, SessionResult<Option<Vec<u8>>>> {
        Box::pin(async move {
            self.incoming
                .as_ref()
                .filter(|payload| payload.id == id && payload.expires > unix_seconds())
                .map(|payload| {
                    serde_json::to_vec(&payload.data).map_err(|_| SessionError::Encoding)
                })
                .transpose()
        })
    }

    fn write<'a>(
        &'a mut self,
        id: &'a str,
        bytes: &'a [u8],
    ) -> SessionFuture<'a, SessionResult<()>> {
        Box::pin(async move {
            if !valid_id(id) {
                return Err(SessionError::Encoding);
            }
            let payload = Payload {
                id: id.to_owned(),
                data: serde_json::from_slice(bytes).map_err(|_| SessionError::Encoding)?,
                expires: unix_seconds()
                    .checked_add(self.seconds)
                    .ok_or(SessionError::Clock)?,
            };
            let value = serde_json::to_string(&payload).map_err(|_| SessionError::Encoding)?;
            *self.output.lock().map_err(|_| SessionError::Storage)? = value;
            self.incoming = Some(payload);
            Ok(())
        })
    }

    fn destroy<'a>(&'a mut self, id: &'a str) -> SessionFuture<'a, SessionResult<()>> {
        Box::pin(async move {
            if self.incoming_id() == Some(id) {
                self.incoming = None;
            }
            Ok(())
        })
    }

    fn gc(&mut self, _: Duration) -> SessionFuture<'_, SessionResult<Option<u64>>> {
        Box::pin(async { Ok(Some(0)) })
    }
}
