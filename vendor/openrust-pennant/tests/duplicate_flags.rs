use openrust::testing::TestApp;
use openrust_pennant::PennantServiceProvider;

mod alpha {
    #[openrust::feature::flag(name = "shared-preview")]
    fn first_preview() -> bool {
        true
    }
}

mod beta {
    #[openrust::feature::flag(name = "shared-preview")]
    fn second_preview() -> bool {
        false
    }
}

#[tokio::test]
async fn package_boot_reports_both_declarations_of_a_duplicate_flag() {
    let mut app = TestApp::create(|builder| {
        builder
            .with_env("FEATURE_STORE", "memory")
            .with_providers(vec![Box::new(PennantServiceProvider)])
    })
    .unwrap();
    let error = app.boot().await.unwrap_err().to_string();
    assert!(error.contains("特性名称 `shared-preview` 重复"), "{error}");
    assert!(error.contains("alpha::first_preview"), "{error}");
    assert!(error.contains("beta::second_preview"), "{error}");
}
