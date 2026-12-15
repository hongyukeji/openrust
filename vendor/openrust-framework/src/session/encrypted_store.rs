use std::{sync::Arc, time::Duration};

use crate::contracts::{encryption::Encrypter, session::SessionHandler};

use super::{SessionError, SessionFuture, SessionResult, Write};

/// Encrypts the serialized session at the storage boundary.
pub struct EncryptedStore {
    handler: Box<dyn SessionHandler>,
    encrypter: Arc<dyn Encrypter>,
}

impl EncryptedStore {
    pub fn new(handler: Box<dyn SessionHandler>, encrypter: Arc<dyn Encrypter>) -> Self {
        Self { handler, encrypter }
    }
}

impl SessionHandler for EncryptedStore {
    fn read<'a>(&'a mut self, id: &'a str) -> SessionFuture<'a, SessionResult<Option<Vec<u8>>>> {
        Box::pin(async move {
            let stored = self.handler.read(id).await?;
            // 记录存在但不可解密时丢弃全部属性，仍按 Existing 写入，避免重建已并发删除的记录。
            Ok(stored.map(|bytes| {
                std::str::from_utf8(&bytes)
                    .ok()
                    .and_then(|encrypted| self.encrypter.decrypt(encrypted, true).ok())
                    .unwrap_or_else(|| b"{}".to_vec())
            }))
        })
    }

    fn write<'a>(
        &'a mut self,
        id: &'a str,
        payload: &'a [u8],
    ) -> SessionFuture<'a, SessionResult<()>> {
        self.write_with_mode(id, payload, Write::New)
    }

    fn write_with_mode<'a>(
        &'a mut self,
        id: &'a str,
        payload: &'a [u8],
        mode: Write,
    ) -> SessionFuture<'a, SessionResult<()>> {
        Box::pin(async move {
            let encrypted = self
                .encrypter
                .encrypt(payload, true)
                .map_err(|_| SessionError::Encoding)?;
            self.handler
                .write_with_mode(id, encrypted.as_bytes(), mode)
                .await
        })
    }

    fn destroy<'a>(&'a mut self, id: &'a str) -> SessionFuture<'a, SessionResult<()>> {
        self.handler.destroy(id)
    }

    fn destroy_other_sessions<'a>(
        &'a mut self,
        user_id: &'a crate::database::Value,
        except: &'a str,
        matches: &'a (dyn Fn(&[u8]) -> bool + Send + Sync),
    ) -> SessionFuture<'a, SessionResult<()>> {
        Box::pin(async move {
            let encrypter = self.encrypter.as_ref();
            let decrypt_and_match = |payload: &[u8]| {
                std::str::from_utf8(payload)
                    .ok()
                    .and_then(|text| encrypter.decrypt(text, true).ok())
                    .is_some_and(|decoded| matches(&decoded))
            };
            self.handler
                .destroy_other_sessions(user_id, except, &decrypt_and_match)
                .await
        })
    }

    fn gc(&mut self, lifetime: Duration) -> SessionFuture<'_, SessionResult<Option<u64>>> {
        self.handler.gc(lifetime)
    }
}
