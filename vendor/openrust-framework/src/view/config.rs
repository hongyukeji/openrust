use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use crate::{
    contracts::{container::Container as _, foundation::Application as _},
    foundation::Application,
    support::ProviderResult,
};

use super::{Factory, ViewData};

/// 声明应用或套件的视图命名空间和全局共享数据。
#[derive(Default)]
pub struct ViewConfig {
    namespaces: BTreeMap<String, PathBuf>,
    shared: ViewData,
    #[cfg(feature = "minijinja")]
    minijinja: Vec<super::jinja::Configure>,
}

impl ViewConfig {
    /// 为命名空间设置目录。相对路径从应用根目录解析。
    pub fn namespace(&mut self, namespace: &str, directory: impl AsRef<Path>) -> &mut Self {
        self.namespaces
            .insert(namespace.to_owned(), directory.as_ref().to_owned());
        self
    }

    /// 为所有视图共享可序列化的值。视图自己的同名数据优先。
    ///
    /// # Panics
    ///
    /// 数据无法序列化为 JSON 时发生 panic。
    #[track_caller]
    pub fn share(&mut self, key: &str, value: impl serde::Serialize) -> &mut Self {
        let value = serde_json::to_value(value)
            .unwrap_or_else(|error| panic!("共享视图数据 `{key}` 无法序列化：{error}"));
        self.shared.insert(key.to_owned(), value.into());
        self
    }

    /// 注册 MiniJinja 环境配置，例如自定义过滤器或函数。
    #[cfg(feature = "minijinja")]
    pub fn minijinja(
        &mut self,
        configure: impl Fn(&mut minijinja::Environment<'static>) + Send + Sync + 'static,
    ) -> &mut Self {
        self.minijinja.push(std::sync::Arc::new(configure));
        self
    }

    pub(crate) fn install(self, app: &Application) -> ProviderResult {
        let factory = app.container().make::<Factory>()?;
        for (namespace, directory) in self.namespaces {
            let path = app.base_path().join(directory);
            factory.get_finder().replace_hints(&namespace, &[&path])?;
        }
        factory.share_globally(self.shared);
        #[cfg(feature = "minijinja")]
        factory.configure_minijinja(self.minijinja);
        Ok(())
    }
}
