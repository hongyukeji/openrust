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
    commands: crate::console::Commands,
    events: crate::event::Dispatcher,
    pub(crate) middleware: crate::foundation::configuration::Middleware,
    pub(crate) routing: crate::foundation::configuration::PackageRouting,
    registrations: Vec<Registration>,
    head: Option<crate::head::HeadConfig>,
    views: Option<crate::view::ViewConfig>,
    errors: Option<crate::errors::Errors>,
    search: Option<crate::search::Drivers>,
    queue: Option<crate::queue::Drivers>,
    mail: Option<crate::mail::Drivers>,
    logging: Option<crate::foundation::LogLayers>,
    sessions: Option<crate::session::Drivers>,
    cache: Option<crate::cache::Drivers>,
    features: Option<crate::feature::Drivers>,
    social: Option<crate::auth::social::Drivers>,
    workflow: Option<crate::workflow::Drivers>,
    ticks: Option<crate::task::Ticks>,
    schedule: Option<crate::schedule::Schedule>,
    migrations: crate::database::Migrations,
}

impl<'a> Registrar<'a> {
    pub(crate) fn new(
        config: &'a dyn Repository,
        commands: crate::console::Commands,
        events: crate::event::Dispatcher,
    ) -> Self {
        Self {
            config,
            commands,
            events,
            middleware: Default::default(),
            routing: Default::default(),
            registrations: Vec::new(),
            head: None,
            views: None,
            errors: None,
            search: None,
            queue: None,
            mail: None,
            logging: None,
            sessions: None,
            cache: None,
            features: None,
            social: None,
            workflow: None,
            ticks: None,
            schedule: None,
            migrations: Default::default(),
        }
    }

    pub fn config(&self) -> &dyn Repository {
        self.config
    }

    pub fn routing(&mut self) -> &mut crate::foundation::configuration::PackageRouting {
        &mut self.routing
    }

    /// 扩展按注册顺序配置同一组中间件，应用的配置回调最后执行。
    pub fn middleware(&mut self) -> &mut crate::foundation::configuration::Middleware {
        &mut self.middleware
    }

    /// 直接在应用的事件分发器上登记类型化监听器。
    pub fn events(&mut self) -> &mut crate::event::Dispatcher {
        &mut self.events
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

    /// 只登记命令，不发现服务、事件和计划任务。
    pub fn commands(&mut self) -> &mut crate::console::Commands {
        &mut self.commands
    }

    /// 追加扩展的编译期迁移，和应用迁移共用名称空间。
    pub fn migrations(&mut self) -> &mut crate::database::Migrations {
        &mut self.migrations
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
        self.events.discover(crate_name);
        self.commands.discover(crate_name);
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

    pub fn logging(&mut self) -> &mut crate::foundation::LogLayers {
        self.logging.get_or_insert_with(Default::default)
    }

    pub fn cache(&mut self) -> &mut crate::cache::Drivers {
        self.cache.get_or_insert_with(Default::default)
    }

    pub fn sessions(&mut self) -> &mut crate::session::Drivers {
        self.sessions.get_or_insert_with(Default::default)
    }

    /// 为命名邮件器登记首次发送时执行的异步传输工厂。
    pub fn mail(&mut self) -> &mut crate::mail::Drivers {
        self.mail.get_or_insert_with(Default::default)
    }

    pub fn queue(&mut self) -> &mut crate::queue::Drivers {
        self.queue.get_or_insert_with(Default::default)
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
        if !self.migrations.0.is_empty() {
            container
                .make::<crate::database::migrations::Migrator>()?
                .register_migrations(self.migrations)
                .map_err(crate::foundation::StartupError::Migrations)?;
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
        if let Some(queue) = self.queue {
            queue.install(app.container_handle())?;
        }
        if let Some(mail) = self.mail {
            mail.install(app.container_handle())?;
        }
        if let Some(logging) = self.logging {
            app.register_log_layers(logging)?;
        }
        if let Some(cache) = self.cache {
            cache.install(app.container_handle())?;
        }
        if let Some(sessions) = self.sessions {
            sessions.install(app.container_handle())?;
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
