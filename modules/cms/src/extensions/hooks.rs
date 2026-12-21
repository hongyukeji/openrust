//! 文本规范化在资源校验前执行，修订校验在保存事务内执行。
use super::{RegistrationError, Registry};
use openrust::http::HttpError;
use std::sync::Arc;

/// 宿主仅能改写本次提交的标题或正文，不能改写归属、版本或关联。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DraftField {
    Title,
    Content,
}

/// 在完整正文和关联校验后读取即将保存的修订，避免只检查 PATCH 中的部分字段。
pub struct Draft<'a> {
    pub id: i64,
    pub revision: i64,
    pub editor_id: i64,
    pub title: &'a str,
    pub content: &'a str,
    pub restored_from: Option<i64>,
}

/// 回调必须无外部副作用。任意回调返回错误时立即终止操作。
pub trait DraftHook: Send + Sync + 'static {
    fn normalize(
        &self,
        _editor_id: i64,
        _field: DraftField,
        _value: &mut String,
    ) -> Result<(), HttpError> {
        Ok(())
    }
    fn validate(&self, _draft: &Draft<'_>) -> Result<(), HttpError> {
        Ok(())
    }
}

pub(super) struct Registered {
    name: String,
    order: i32,
    handler: Arc<dyn DraftHook>,
}

impl Registry {
    /// 先按顺序值从小到大执行。同一顺序按类型标识排序，避免依赖链接顺序。
    pub fn register_hook(
        &self,
        key: &str,
        order: i32,
        hook: impl DraftHook,
    ) -> Result<(), RegistrationError> {
        if !super::valid_key(key) {
            return Err(RegistrationError::Invalid(key.into()));
        }
        let mut hooks = self.hooks.write().expect("CMS 钩子注册表锁中毒");
        if hooks.iter().any(|item| item.name == key) {
            return Err(RegistrationError::Duplicate(key.into()));
        }
        let position =
            hooks.partition_point(|item| (item.order, item.name.as_str()) < (order, key));
        hooks.insert(
            position,
            Registered {
                name: key.into(),
                order,
                handler: Arc::new(hook),
            },
        );
        Ok(())
    }

    pub(crate) fn draft_hooks(&self) -> Vec<Arc<dyn DraftHook>> {
        self.hooks
            .read()
            .expect("CMS 钩子注册表锁中毒")
            .iter()
            .map(|item| item.handler.clone())
            .collect()
    }
}
