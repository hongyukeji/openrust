use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use openrust::{
    contracts::{container::Container as _, foundation::Application as _},
    foundation::{Application, BootstrapError},
    http::HttpFuture,
    support::{ProviderResult, ServiceProvider},
};

#[derive(Debug)]
struct Service;

struct YieldOnBoot;
impl ServiceProvider for YieldOnBoot {
    fn boot<'a>(&'a mut self, _: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async {
            tokio::task::yield_now().await;
            Ok(())
        })
    }
}

#[tokio::test]
async fn resolves_before_explicit_boot_and_waits_for_the_same_boot() {
    let calls = Arc::new(AtomicUsize::new(0));
    let app = Application::configure(std::env::current_dir().unwrap())
        .with_providers(vec![Box::new(YieldOnBoot)])
        .with_singletons(|_| Ok(Arc::new(Service)))
        .booted({
            let calls = calls.clone();
            move |app| {
                calls.fetch_add(1, Ordering::SeqCst);
                assert!(app.is_booted());
                Ok(())
            }
        })
        .create()
        .unwrap();
    assert!(!app.is_booted());
    let (first, second) = tokio::join!(app.resolve::<Service>(), app.resolve::<Service>());
    let first: Arc<Service> = first.into();
    let second: Arc<Service> = second.into();
    assert!(Arc::ptr_eq(&first, &second));
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn failed_boot_hook_cannot_be_observed_as_a_successful_lazy_boot() {
    let mut app = Application::configure(std::env::current_dir().unwrap())
        .registered(|app| {
            app.container().instance(Arc::new(Service))?;
            Ok(())
        })
        .booted(|_| Err(std::io::Error::other("late failure").into()))
        .create()
        .unwrap();
    assert!(matches!(
        app.boot().await,
        Err(BootstrapError::LifecycleFailed { .. })
    ));
    let app = Arc::new(app);
    let resolve = {
        let app = app.clone();
        tokio::spawn(async move { app.resolve::<Service>().await })
    };
    assert!(resolve.await.unwrap_err().is_panic());
    assert!(!app.is_booted());
}

#[tokio::test]
#[should_panic(expected = "服务解析失败")]
async fn missing_service_panics_after_boot() {
    let app = Application::configure(std::env::current_dir().unwrap())
        .create()
        .unwrap();
    let _ = app.resolve::<Service>().await;
}
