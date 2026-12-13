use std::{collections::BTreeMap, sync::Arc};

use crate::{
    contracts::{container::Container as _, foundation::Application as _},
    foundation::Application,
    support::ProviderResult,
};

use super::{Engine, Factory, ViewData, ViewSource};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ViewOrigin {
    Application,
    Package,
}

/// 声明应用或套件的视图命名空间和全局共享数据。
#[derive(Default)]
pub struct ViewConfig {
    namespaces: BTreeMap<String, ViewSource>,
    engines: Vec<(String, Arc<dyn Engine>)>,
    shared: ViewData,
    #[cfg(feature = "minijinja")]
    minijinja: Vec<super::jinja::Configure>,
}

impl ViewConfig {
    /// 为命名空间设置目录或嵌入文件。相对路径从应用根目录解析。
    pub fn namespace(&mut self, namespace: &str, source: impl Into<ViewSource>) -> &mut Self {
        self.namespaces.insert(namespace.to_owned(), source.into());
        self
    }

    /// 为扩展名注册引擎。未指定扩展名的视图优先尝试最近注册的引擎。
    pub fn engine(&mut self, extension: &str, engine: impl Engine) -> &mut Self {
        self.engines.push((
            extension.trim_start_matches('.').to_owned(),
            Arc::new(engine),
        ));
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

    pub(crate) fn install(self, app: &Application, origin: ViewOrigin) -> ProviderResult {
        let factory = app.container().make::<Factory>()?;
        for (namespace, source) in self.namespaces {
            let source = match source {
                ViewSource::Directory(path) => ViewSource::Directory(app.base_path().join(path)),
                source => source,
            };
            factory.configure_namespace(&namespace, source, origin)?;
        }
        for (extension, engine) in self.engines {
            factory.register_engine(&extension, engine, origin)?;
        }
        factory.share_globally(self.shared, origin);
        #[cfg(feature = "minijinja")]
        factory.configure_minijinja(self.minijinja, origin);
        Ok(())
    }
}
