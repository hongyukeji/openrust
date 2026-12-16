use std::path::PathBuf;

use openrust::{
    console::Application as Artisan,
    contracts::{console::Kernel as _, foundation::Application as _},
    foundation::{Application, console::Kernel},
    localization::Localizer,
    testing::TestApp,
    view::Factory,
};
use package_probe::ProbeProvider;

#[tokio::test]
async fn boot_keeps_package_services_and_commands_in_their_application() {
    let release = TestApp::create(|builder| builder).unwrap();
    let root = release.root().to_owned();
    let resources = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources");
    let host = || {
        Application::configure(root.clone()).with_config(|_, _| {
            Ok(std::collections::BTreeMap::from([(
                "app".into(),
                serde_json::json!({"locale":"en","fallback_locale":"en"}),
            )]))
        })
    };
    let first = host()
        .with_providers(vec![Box::new(ProbeProvider(resources))])
        .create()
        .unwrap();
    let second = host().create().unwrap();
    let mut first = Kernel::new(first, Artisan::new());
    let mut second = Kernel::new(second, Artisan::new());
    let (first_result, second_result) = tokio::join!(first.bootstrap(), second.bootstrap());
    first_result.unwrap();
    second_result.unwrap();

    let app = first.get_application();
    let uninstalled = second.get_application();
    assert!(app.config().unwrap().has("probe.shallow"));
    assert!(!uninstalled.config().unwrap().has("probe.shallow"));
    assert!(
        app.make::<Factory>()
            .await
            .unwrap()
            .exists("probe::welcome")
    );
    assert!(
        !uninstalled
            .make::<Factory>()
            .await
            .unwrap()
            .exists("probe::welcome")
    );
    let key = "probe::messages.title";
    for (application, expected) in [(app, "Package title"), (uninstalled, key)] {
        let localizer = application.make::<Localizer>().await.unwrap();
        assert_eq!(
            localizer.string(key, &Default::default(), None).unwrap(),
            expected
        );
    }
    let literal = "JSON package only";
    for (application, expected) in [(app, "Package JSON fallback"), (uninstalled, literal)] {
        let localizer = application.make::<Localizer>().await.unwrap();
        assert_eq!(
            localizer
                .string(literal, &Default::default(), None)
                .unwrap(),
            expected
        );
    }
    assert!(
        first
            .all()
            .iter()
            .any(|command| command.name() == "package:probe")
    );
    assert!(
        !second
            .all()
            .iter()
            .any(|command| command.name() == "package:probe")
    );
}
