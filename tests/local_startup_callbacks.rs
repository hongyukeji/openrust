use std::{cell::RefCell, rc::Rc, sync::Arc};

use openrust::{
    Application,
    config::Environment,
    contracts::{config::Repository, container::Container as _, foundation::Application as _},
    foundation::configuration::ApplicationBuilder,
    http::HttpFuture,
    routing::Router,
    support::{ProviderResult, ServiceProvider},
};
use serde_json::json;

struct Package;

impl ServiceProvider for Package {
    fn config(&self, config: &dyn Repository, env: &Environment) -> ProviderResult {
        let label = env.get_utf8("TEST_STARTUP_LABEL")?.unwrap_or_default();
        self.merge_startup_config(config, json!({"label": label}), "startup_probe")
    }

    fn register<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            tokio::task::yield_now().await;
            assert_eq!(
                app.config()?.get("startup_probe.label"),
                Some(json!("selected"))
            );
            app.container().instance(Arc::new(Ready))?;
            Ok(())
        })
    }
}

struct Ready;

fn routes(route: &mut Router) {
    route.get("/startup-probe", async || "ready");
}

fn configured(
    root: &std::path::Path,
    events: &Rc<RefCell<Vec<&'static str>>>,
) -> ApplicationBuilder {
    let auth = events.clone();
    let routing = events.clone();
    let middleware = events.clone();
    Application::configure_at(root.to_owned())
        .with_env("TEST_STARTUP_LABEL", "selected")
        .with_providers(vec![Box::new(Package)])
        .with_config(|_, _| {
            Ok([("startup_probe".into(), json!({"override":"application"}))].into())
        })
        .with_auth(move |_, config| {
            assert_eq!(config.get("startup_probe.label"), Some(json!("selected")));
            assert_eq!(
                config.get("startup_probe.override"),
                Some(json!("application"))
            );
            auth.borrow_mut().push("auth");
        })
        .with_routing(move |routes_config, config| {
            assert_eq!(config.get("startup_probe.label"), Some(json!("selected")));
            routing.borrow_mut().push("routing");
            routes_config.web(routes);
        })
        .with_middleware(move |_, config| {
            assert_eq!(config.get("startup_probe.label"), Some(json!("selected")));
            middleware.borrow_mut().push("middleware");
        })
}

#[test]
fn synchronous_create_consumes_non_send_callbacks_before_handing_off_application() {
    struct Cleanup(std::path::PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let directory = Cleanup(std::env::temp_dir().join(openrust::support::Str::random(24)));
    std::fs::create_dir(&directory.0).unwrap();
    let events = Rc::new(RefCell::new(Vec::new()));
    let app = configured(&directory.0, &events).create();
    assert_eq!(*events.borrow(), ["auth", "routing", "middleware"]);

    let original_thread = std::thread::current().id();
    std::thread::spawn(move || {
        assert_ne!(original_thread, std::thread::current().id());
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async move {
                let mut app = app;
                app.boot().await.unwrap();
                assert!(app.container().bound::<Ready>());
                assert_eq!(app.handle_command(&["list".into()]).await.unwrap(), 0);
            });
    })
    .join()
    .unwrap();
    assert_eq!(*events.borrow(), ["auth", "routing", "middleware"]);
}

#[test]
fn synchronous_provider_configuration_errors_stop_before_callbacks() {
    struct Invalid;
    impl ServiceProvider for Invalid {
        fn config(&self, _: &dyn Repository, _: &Environment) -> ProviderResult {
            Err("fixture configuration failed".into())
        }
    }
    let invoked = Rc::new(RefCell::new(false));
    let captured = invoked.clone();
    let result = Application::configure_at(std::env::current_dir().unwrap())
        .with_providers(vec![Box::new(Invalid)])
        .with_auth(move |_, _| *captured.borrow_mut() = true)
        .try_create();
    let Err(error) = result else {
        panic!("服务提供者配置失败后不能返回应用");
    };
    assert!(error.to_string().contains("fixture configuration failed"));
    assert!(!*invoked.borrow());
}
