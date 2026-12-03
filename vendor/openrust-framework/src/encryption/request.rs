use std::sync::{Arc, OnceLock, Weak};

use crate::{
    container::Container,
    contracts::container::{BindingResolutionError, Container as _},
    http::{HttpError, Request},
};

use super::Encrypter;

/// 只在应用消费者实际需要加密时解析已注册的单例。
#[derive(Clone)]
pub(crate) struct RequestEncrypter {
    container: Weak<Container>,
    encrypter: OnceLock<Arc<Encrypter>>,
}

impl RequestEncrypter {
    pub(crate) fn new(container: &Arc<Container>) -> Self {
        Self {
            container: Arc::downgrade(container),
            encrypter: OnceLock::new(),
        }
    }

    fn resolve(&self) -> Result<&Arc<Encrypter>, BindingResolutionError> {
        if let Some(encrypter) = self.encrypter.get() {
            return Ok(encrypter);
        }
        let container = self
            .container
            .upgrade()
            .ok_or(BindingResolutionError::FacadeNotSet)?;
        let encrypter = container.get::<Encrypter>("encrypter")?;
        Ok(self.encrypter.get_or_init(|| encrypter))
    }
}

impl Request {
    /// 读取当前请求所属应用的加密器，并支持该应用的旧密钥。
    pub fn encrypter(&self) -> Result<&Encrypter, HttpError> {
        self.encrypter_handle().map(Arc::as_ref)
    }

    pub(crate) fn encrypter_handle(&self) -> Result<&Arc<Encrypter>, HttpError> {
        Ok(self
            .extension::<RequestEncrypter>()
            .ok_or(BindingResolutionError::FacadeNotSet)?
            .resolve()?)
    }
}
