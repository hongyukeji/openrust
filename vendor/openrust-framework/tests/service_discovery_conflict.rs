use openrust::{
    container::{bind, singleton},
    contracts::container::BindingResolutionError,
    foundation::{Application, BootstrapError},
};

struct Service;

#[bind]
async fn first() -> Result<Service, BindingResolutionError> {
    Ok(Service)
}

#[singleton]
async fn second() -> Result<Service, BindingResolutionError> {
    Ok(Service)
}

#[tokio::test]
async fn duplicate_service_discovery_reports_both_factories() {
    let root = tempfile::tempdir().unwrap();
    let mut app = Application::configure(root.path().to_path_buf())
        .discover_services(env!("CARGO_CRATE_NAME"))
        .create()
        .unwrap();
    let error = app.boot().await.unwrap_err();
    assert!(matches!(
        error,
        BootstrapError::ServiceDiscoveryFailed { .. }
    ));
    assert!(
        error
            .to_string()
            .contains("service_discovery_conflict::first")
    );
    assert!(
        error
            .to_string()
            .contains("service_discovery_conflict::second")
    );
}
