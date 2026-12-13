use std::{borrow::Cow, path::Path, sync::Arc};

use super::{FileViewFinder, Html, ViewFile};

/// 渲染指定扩展名的模板。通过 `ViewConfig::engine` 注册。
pub trait Engine: Send + Sync + 'static {
    fn render(&self, template: &Template<'_>) -> crate::Result<Html>;
}

impl<E: Engine + ?Sized> Engine for Arc<E> {
    fn render(&self, template: &Template<'_>) -> crate::Result<Html> {
        (**self).render(template)
    }
}

/// 向渲染引擎提供模板内容、绑定数据及同一应用的查找器。
pub struct Template<'a> {
    pub(super) name: &'a str,
    pub(super) file: &'a ViewFile,
    pub(super) data: serde_json::Map<String, serde_json::Value>,
    pub(super) block: Option<&'a str>,
    pub(super) finder: &'a Arc<FileViewFinder>,
    pub(super) debug: bool,
}

impl Template<'_> {
    pub const fn name(&self) -> &str {
        self.name
    }

    pub fn path(&self) -> &Path {
        &self.file.path
    }

    pub fn extension(&self) -> &str {
        &self.file.extension
    }

    pub fn source(&self) -> crate::Result<Cow<'static, str>> {
        Ok(self.file.contents()?)
    }

    pub fn data(&self) -> serde_json::Map<String, serde_json::Value> {
        self.data.clone()
    }

    pub const fn block(&self) -> Option<&str> {
        self.block
    }

    pub const fn finder(&self) -> &Arc<FileViewFinder> {
        self.finder
    }

    pub const fn debug(&self) -> bool {
        self.debug
    }
}
