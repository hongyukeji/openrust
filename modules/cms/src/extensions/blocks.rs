use super::{RegistrationError, Registry, valid_key};
use std::sync::Arc;

/// 自定义区块仅产生纯文本摘要。返回 None 拒绝保存，原始参数不会出现在公开接口。
pub trait BlockType: Send + Sync + 'static {
    fn project(&self, input: &str) -> Option<String>;
}

impl Registry {
    pub fn register_block(
        &self,
        key: &str,
        block: impl BlockType,
    ) -> Result<(), RegistrationError> {
        self.install_block(key, block, false)
    }
    pub fn replace_block(&self, key: &str, block: impl BlockType) -> Result<(), RegistrationError> {
        self.install_block(key, block, true)
    }
    fn install_block(
        &self,
        key: &str,
        block: impl BlockType,
        replace: bool,
    ) -> Result<(), RegistrationError> {
        if !valid_key(key) || matches!(key, "text" | "heading" | "feature" | "placement") {
            return Err(RegistrationError::Invalid(key.into()));
        }
        let mut map = self.blocks.write().expect("CMS 区块注册表锁中毒");
        match (map.contains_key(key), replace) {
            (true, false) => return Err(RegistrationError::Duplicate(key.into())),
            (false, true) => return Err(RegistrationError::Missing(key.into())),
            _ => {}
        }
        let previous = map.insert(key.to_owned(), Arc::new(block));
        drop(map);
        drop(previous);
        Ok(())
    }
    pub fn block(&self, key: &str) -> Option<Arc<dyn BlockType>> {
        self.blocks
            .read()
            .expect("CMS 区块注册表锁中毒")
            .get(key)
            .cloned()
    }
}
