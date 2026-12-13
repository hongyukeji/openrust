use std::sync::Arc;

use super::{BindingResolutionError, Container, FactoryFuture};
use crate::{
    contracts::{config::Repository, container::Container as _},
    http::HttpFuture,
    support::ProviderResult,
};

type Registration =
    Box<dyn for<'a> FnOnce(&'a crate::Application) -> HttpFuture<'a, ProviderResult> + Send>;

/// 在 Provider 注册后，使用应用配置声明类型化服务。
///
/// 声明依次提交给应用容器，沿用容器的生命周期、覆盖顺序和重新绑定通知。
pub struct Registrar<'a> {
    config: &'a dyn Repository,
    registrations: Vec<Registration>,
    head: Option<crate::head::HeadConfig>,
    views: Option<crate::view::ViewConfig>,
    errors: Option<crate::errors::Errors>,
    search: Option<crate::search::Drivers>,
    features: Option<crate::feature::Drivers>,
    social: Option<crate::auth::social::Drivers>,
    workflow: Option<crate::workflow::Drivers>,
    ticks: Option<crate::task::Ticks>,
    schedule: Option<crate::schedule::Schedule>,
}

impl<'a> Registrar<'a> {
    pub(crate) fn new(config: &'a dyn Repository) -> Self {
        Self {
            config,
            registrations: Vec::new(),
            head: None,
            views: None,
            errors: None,
            search: None,
            features: None,
            social: None,
            workflow: None,
            ticks: None,
            schedule: None,
        }
    }

    pub fn config(&self) -> &dyn Repository {
        self.config
    }

    /// 为套件声明页面头部默认值及错误页元数据。
    pub fn head(&mut self) -> &mut crate::head::HeadConfig {
        self.head
            .get_or_insert_with(crate::head::HeadConfig::default)
    }

    /// 为套件声明视图配置。
    pub fn views(&mut self) -> &mut crate::view::ViewConfig {
        self.views.get_or_insert_with(Default::default)
    }

    /// 在应用异常回调之前登记套件的状态、报告和渲染规则。
    pub fn errors(&mut self) -> &mut crate::errors::Errors {
        self.errors
            .get_or_insert_with(crate::errors::Errors::default)
    }

    /// 为应用声明搜索引擎工厂。
    pub fn search(&mut self) -> &mut crate::search::Drivers {
        self.search
            .get_or_insert_with(crate::search::Drivers::default)
    }

    /// 为应用声明特性存储驱动工厂。
    pub fn features(&mut self) -> &mut crate::feature::Drivers {
        self.features.get_or_insert_with(Default::default)
    }

    /// 登记应用的第三方登录驱动工厂。
    pub fn social(&mut self) -> &mut crate::auth::social::Drivers {
        self.social.get_or_insert_with(Default::default)
    }

    pub fn workflow(&mut self) -> &mut crate::workflow::Drivers {
        self.workflow.get_or_insert_with(Default::default)
    }

    pub fn ticks(&mut self) -> &mut crate::task::Ticks {
        self.ticks.get_or_insert_with(Default::default)
    }

    /// 为当前应用登记计划任务。
    pub fn schedule(&mut self) -> &mut crate::schedule::Schedule {
        self.schedule.get_or_insert_with(Default::default)
    }

    /// 发现指定 crate 的服务、监听器、Artisan 命令和计划任务。
    pub fn discover(&mut self, crate_name: &str) -> &mut Self {
        let crate_name = crate_name.to_owned();
        let preceding = self.schedule.take();
        self.registrations.push(Box::new(move |app| {
            Box::pin(async move {
                if let Some(schedule) = preceding {
                    app.append_schedule(schedule);
                }
                app.discover_crate(&crate_name).await
            })
        }));
        self
    }

    pub fn instance<T: Send + Sync + 'static>(&mut self, service: T) -> &mut Self {
        self.instance_as(Arc::new(service))
    }

    pub fn instance_as<T: ?Sized + Send + Sync + 'static>(&mut self, service: Arc<T>) -> &mut Self {
        self.registrations.push(Box::new(move |app| {
            Box::pin(async move {
                app.container_handle().instance(service)?;
                Ok(())
            })
        }));
        self
    }

    pub fn bind<T, F>(&mut self, factory: F) -> &mut Self
    where
        T: Send + Sync + 'static,
        F: for<'b> Fn(&'b Container) -> HttpFuture<'b, Result<T, BindingResolutionError>>
            + Send
            + Sync
            + 'static,
    {
        self.bind_as(move |container| {
            let build = factory(container);
            Box::pin(async move { build.await.map(Arc::new) })
        })
    }

    pub fn bind_as<T, F>(&mut self, factory: F) -> &mut Self
    where
        T: ?Sized + Send + Sync + 'static,
        F: for<'b> Fn(&'b Container) -> FactoryFuture<'b, T> + Send + Sync + 'static,
    {
        self.registrations.push(Box::new(move |app| {
            Box::pin(async move {
                app.container_handle().bind_async(factory).await?;
                Ok(())
            })
        }));
        self
    }

    pub fn singleton<T, F>(&mut self, factory: F) -> &mut Self
    where
        T: Send + Sync + 'static,
        F: for<'b> Fn(&'b Container) -> HttpFuture<'b, Result<T, BindingResolutionError>>
            + Send
            + Sync
            + 'static,
    {
        self.singleton_as(move |container| {
            let build = factory(container);
            Box::pin(async move { build.await.map(Arc::new) })
        })
    }

    pub fn singleton_as<T, F>(&mut self, factory: F) -> &mut Self
    where
        T: ?Sized + Send + Sync + 'static,
        F: for<'b> Fn(&'b Container) -> FactoryFuture<'b, T> + Send + Sync + 'static,
    {
        self.registrations.push(Box::new(move |app| {
            Box::pin(async move {
                app.container_handle().singleton_async(factory).await?;
                Ok(())
            })
        }));
        self
    }

    pub(crate) async fn register(
        self,
        app: &crate::Application,
    ) -> Result<Option<crate::schedule::Schedule>, Box<dyn std::error::Error + Send + Sync>> {
        use crate::contracts::foundation::Application as _;
        let container = app.container();
        for register in self.registrations {
            register(app).await?;
        }
        if let Some(head) = self.head {
            head.install(container)?;
        }
        if let Some(views) = self.views {
            views.install(app, crate::view::ViewOrigin::Package)?;
        }
        if let Some(errors) = self.errors {
            errors.install(container, crate::errors::ErrorOrigin::Package)?;
        }
        if let Some(search) = self.search {
            search.install(container)?;
        }
        if let Some(features) = self.features {
            features.install(container)?;
        }
        if let Some(social) = self.social {
            social.install(container)?;
        }
        if let Some(workflow) = self.workflow {
            workflow.install(container)?;
        }
        if let Some(ticks) = self.ticks {
            ticks.install(container)?;
        }
        Ok(self.schedule)
    }
}
