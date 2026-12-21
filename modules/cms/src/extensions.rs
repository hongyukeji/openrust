//! 每个应用各有一份 CMS 扩展注册表。宿主在 Provider 的 boot 阶段登记实现。
mod blocks;
pub use blocks::BlockType;
mod hooks;
pub use hooks::{Draft, DraftField, DraftHook};
use std::{
    collections::BTreeMap,
    error::Error,
    fmt,
    sync::{Arc, RwLock},
};

/// 字段值始终按原始文本保存。公开摘要必须显式返回，默认不公开。
pub trait FieldType: Send + Sync + 'static {
    fn validate(&self, value: &str) -> bool;

    fn public_value(&self, _value: &str) -> Option<String> {
        None
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum RegistrationError {
    Invalid(String),
    Duplicate(String),
    Missing(String),
}

impl fmt::Display for RegistrationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(key) => write!(f, "CMS 扩展标识无效：{key}"),
            Self::Duplicate(key) => write!(f, "CMS 扩展已登记：{key}"),
            Self::Missing(key) => write!(f, "CMS 扩展尚未登记：{key}"),
        }
    }
}
impl Error for RegistrationError {}

#[derive(Default)]
pub struct Registry {
    blocks: RwLock<BTreeMap<String, Arc<dyn BlockType>>>,
    hooks: RwLock<Vec<hooks::Registered>>,
    fields: RwLock<BTreeMap<String, Arc<dyn FieldType>>>,
}

fn valid_key(key: &str) -> bool {
    key.len() <= 32
        && key.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
        && key
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
}

impl Registry {
    pub fn register_field(
        &self,
        key: &str,
        field: impl FieldType,
    ) -> Result<(), RegistrationError> {
        self.install(key, field, false)
    }

    /// 仅覆盖已登记的类型，拼错标识不能静默变成新增。
    pub fn replace_field(&self, key: &str, field: impl FieldType) -> Result<(), RegistrationError> {
        self.install(key, field, true)
    }

    fn install(
        &self,
        key: &str,
        field: impl FieldType,
        replace: bool,
    ) -> Result<(), RegistrationError> {
        if !valid_key(key) || matches!(key, "text" | "integer" | "datetime" | "custom") {
            return Err(RegistrationError::Invalid(key.into()));
        }
        let mut fields = self.fields.write().expect("CMS 字段注册表锁中毒");
        match (fields.contains_key(key), replace) {
            (true, false) => return Err(RegistrationError::Duplicate(key.into())),
            (false, true) => return Err(RegistrationError::Missing(key.into())),
            _ => {}
        }
        let old = fields.insert(key.into(), Arc::new(field));
        drop(fields);
        drop(old);
        Ok(())
    }

    pub fn field(&self, key: &str) -> Option<Arc<dyn FieldType>> {
        self.fields
            .read()
            .expect("CMS 字段注册表锁中毒")
            .get(key)
            .cloned()
    }
}

/// 每份已提交草稿修订对应一个事件，只包含标识，不向监听器复制正文或字段原值。
#[derive(Clone, Debug, openrust::queue::Queueable, openrust::event::Event)]
pub struct RevisionSaved {
    pub entry_id: i64,
    pub revision: i64,
    pub editor_id: i64,
    pub restored_from: Option<i64>,
}
