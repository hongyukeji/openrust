use openrust::{
    contracts::{config::Repository, foundation::Application as _},
    database::{DatabaseManager, migrations::MigrationEntry},
    foundation::Application,
    testing::TestApp,
};
use openrust_webhook_client::{
    CreateWebhookCallsTable, WebhookClientServiceProvider, WebhookConfig, WebhookConfigRepository,
};
use serde_json::json;

#[tokio::test]
async fn standalone_webhook_calls_migration_runs_through_artisan() {
    static MIGRATIONS: &[MigrationEntry] = &[MigrationEntry::new(
        "database/migrations/2026_11_25_000001_create_webhook_calls_table.rs",
        &CreateWebhookCallsTable,
    )];
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([
                    (
                        "app".into(),
                        json!({"env":"testing","locale":"en","fallback_locale":"en"}),
                    ),
                    (
                        "database".into(),
                        json!({
                            "default":"sqlite",
                            "connections":{"sqlite":{"driver":"sqlite","database":":memory:","max_connections":1}}
                        }),
                    ),
                ]
                .into())
            })
            .with_migrations(MIGRATIONS)
    })
    .unwrap();
    app.boot().await.unwrap();
    let manager = app.app().make::<DatabaseManager>().await.unwrap();
    let mut schema = manager.connection(None).unwrap().get_schema_builder();

    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    assert!(schema.has_table("webhook_calls").await.unwrap());
    app.artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
    assert!(!schema.has_table("webhook_calls").await.unwrap());
}

#[test]
fn replacing_a_named_config_preserves_a_concurrent_reader_snapshot() {
    let repository = WebhookConfigRepository::new();
    let revision = |name| {
        WebhookConfig::new("account", "test-only")
            .unwrap()
            .with_revision(name)
            .unwrap()
    };
    repository.add_config(revision("original"));
    repository.add_config(WebhookConfig::new("another", "test-only").unwrap());

    let (snapshot_taken, reader_ready) = std::sync::mpsc::channel();
    let (replacement_ready, replacement_done) = std::sync::mpsc::channel();
    let route_config = || {
        repository
            .get_config_for_route(Some("webhook-client-account.token"), true)
            .unwrap()
    };
    std::thread::scope(|scope| {
        scope.spawn(move || {
            let snapshot = route_config();
            snapshot_taken.send(()).unwrap();
            replacement_done.recv().unwrap();
            assert_eq!(snapshot.revision(), "original");
            assert_eq!(route_config().revision(), "replacement");
        });
        reader_ready.recv().unwrap();
        repository.add_config(revision("replacement"));
        replacement_ready.send(()).unwrap();
    });
    assert!(repository.get_config("another").unwrap().is_some());
    assert!(repository.get_config("Account").unwrap().is_none());
}

#[tokio::test]
async fn retained_revisions_resolve_from_a_recreated_application_without_becoming_current() {
    use std::time::{Duration, UNIX_EPOCH};

    let root = tempfile::tempdir().unwrap();
    let old = format!("WEBHOOK_TEST_{}_OLD", fastrand_id());
    let current = format!("WEBHOOK_TEST_{}_CURRENT", fastrand_id());
    std::fs::write(
        root.path().join(".env"),
        format!("{old}=retained-secret\n{current}=current-secret\n"),
    )
    .unwrap();
    let config = json!({
        "configs":[{
            "name":"account", "scope":"tenant-a", "revision":"two",
            "signing_secret":{"env":current}
        }],
        "retained_configs":[
            {"name":"account", "scope":"tenant-a", "revision":"one",
             "signing_secret":{"env":old}, "retained_until":120},
            {"name":"account", "scope":"tenant-b", "revision":"one",
             "signing_secret":{"env":old}, "retained_until":120},
            {"name":"account", "scope":"tenant-a", "revision":"missing",
             "signing_secret":{"env":"MISSING_WEBHOOK_TEST_SECRET"}, "retained_until":120},
            {"name":"removed", "scope":"tenant-a", "revision":"one",
             "signing_secret":{"env":old}, "retained_until":120}
        ]
    });
    let create = || {
        Application::configure_at(root.path().to_path_buf())
            .with_providers(vec![Box::new(WebhookClientServiceProvider)])
            .create()
    };
    let mut first = create();
    first.boot().await.unwrap();
    first
        .make_named::<dyn Repository>("config")
        .await
        .unwrap()
        .set("webhook-client", config.clone())
        .unwrap();
    let repo = first.make::<WebhookConfigRepository>().await.unwrap();
    let before = UNIX_EPOCH + Duration::from_secs(119);
    let expires = UNIX_EPOCH + Duration::from_secs(120);
    assert_eq!(
        repo.get_config_for_route(Some("webhook-client-account"), false)
            .unwrap()
            .signing_secret(),
        "current-secret"
    );
    drop(repo);
    drop(first);

    let mut restarted = create();
    restarted.boot().await.unwrap();
    restarted
        .make_named::<dyn Repository>("config")
        .await
        .unwrap()
        .set("webhook-client", config.clone())
        .unwrap();
    let repo = restarted.make::<WebhookConfigRepository>().await.unwrap();
    let signing = repo
        .get_config_revision("tenant-a", "account", "one", before)
        .unwrap()
        .unwrap();
    assert_eq!(signing.signing_secret(), "retained-secret");
    assert!(!format!("{signing:?}").contains("retained-secret"));
    for (scope, name, revision, time) in [
        ("tenant-a", "account", "one", expires),
        ("tenant-b", "account", "one", before),
        ("tenant-a", "removed", "one", before),
        ("tenant-a", "account", "unknown", before),
    ] {
        assert!(
            repo.get_config_revision(scope, name, revision, time)
                .unwrap()
                .is_none()
        );
    }
    assert!(
        repo.get_config_revision("tenant-a", "account", "missing", before)
            .is_err()
    );
    assert_eq!(
        repo.get_config_revision("tenant-a", "account", "two", expires)
            .unwrap()
            .unwrap()
            .signing_secret(),
        "current-secret"
    );
    let mut duplicate = config.clone();
    let archived = duplicate["retained_configs"].as_array_mut().unwrap();
    archived.push(archived[0].clone());
    let env = restarted
        .make::<openrust::config::Environment>()
        .await
        .unwrap();
    assert!(WebhookConfigRepository::from_configuration(&duplicate, env).is_err());
    let config = restarted
        .make_named::<dyn Repository>("config")
        .await
        .unwrap();
    let cached_shape = config.get("webhook-client").unwrap().to_string();
    assert!(!cached_shape.contains("retained-secret"));
    assert!(!cached_shape.contains("current-secret"));
}

#[tokio::test]
async fn provider_is_lazy_scoped_and_keeps_credential_references_out_of_configuration() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let env_name = format!("WEBHOOK_TEST_{}", fastrand_id());
    std::fs::write(
        a.path().join(".env"),
        format!("{env_name}=first-private-secret\n"),
    )
    .unwrap();
    std::fs::write(
        b.path().join(".env"),
        format!("{env_name}=second-private-secret\n"),
    )
    .unwrap();
    let create = |root: std::path::PathBuf| {
        Application::configure_at(root)
            .with_providers(vec![Box::new(WebhookClientServiceProvider)])
            .create()
    };
    let mut first = create(a.path().into());
    let mut second = create(b.path().into());
    first.boot().await.unwrap();
    second.boot().await.unwrap();
    let config = first.make_named::<dyn Repository>("config").await.unwrap();
    let value = json!({"configs":[{"name":"one","signing_secret":{"env":env_name}},{"name":"one","revision":"two","signing_secret":{"env":env_name}}]});
    config.set("webhook-client", value.clone()).unwrap();
    second
        .make_named::<dyn Repository>("config")
        .await
        .unwrap()
        .set("webhook-client", value)
        .unwrap();
    let a = first.make::<WebhookConfigRepository>().await.unwrap();
    let b = second.make::<WebhookConfigRepository>().await.unwrap();
    assert_eq!(
        a.get_config("one").unwrap().unwrap().signing_secret(),
        "first-private-secret"
    );
    assert_eq!(a.get_config("one").unwrap().unwrap().revision(), "two");
    assert_eq!(
        b.get_config("one").unwrap().unwrap().signing_secret(),
        "second-private-secret"
    );
    assert!(
        !config
            .get("webhook-client")
            .unwrap()
            .to_string()
            .contains("first-private-secret")
    );
    a.add_config(WebhookConfig::new("runtime", "injected").unwrap());
    assert!(b.get_config("runtime").unwrap().is_none());
    let old = first
        .container()
        .scope(async {
            let one = first.make::<WebhookConfigRepository>().await.unwrap();
            one.add_config(WebhookConfig::new("request-only", "private").unwrap());
            assert!(std::sync::Arc::ptr_eq(
                &one,
                &first.make::<WebhookConfigRepository>().await.unwrap()
            ));
            one
        })
        .await;
    first
        .container()
        .scope(async {
            let next = first.make::<WebhookConfigRepository>().await.unwrap();
            assert!(!std::sync::Arc::ptr_eq(&old, &next));
            assert!(next.get_config("request-only").unwrap().is_none());
        })
        .await;
    let env = first.make::<openrust::config::Environment>().await.unwrap();
    let unlimited = WebhookConfig::from_config(
        &json!({"name":"verified","verified_requests_per_minute":null}),
        &env,
    )
    .unwrap();
    assert_eq!(unlimited.verified_requests_per_minute().unwrap(), None);
    let scoped = unlimited
        .with_scope("test-scope")
        .unwrap()
        .with_verified_requests_per_minute(3)
        .unwrap();
    assert_eq!(scoped.verified_requests_per_minute().unwrap(), Some(3));
    assert!(scoped.with_verified_requests_per_minute(0).is_err());
    for policy in [
        json!(0),
        json!(-1),
        json!(false),
        json!("3"),
        json!(u64::MAX),
    ] {
        assert!(WebhookConfig::from_config(&json!({"name":"verified","scope":"test-scope","verified_requests_per_minute":policy}), &env).is_err());
    }
    assert!(
        WebhookConfig::from_config(
            &json!({"name":"verified","verified_requests_per_minute":3}),
            &env
        )
        .is_err()
    );
    for (policy, enabled) in [
        (json!(null), true),
        (json!(true), true),
        (json!(false), false),
    ] {
        let config = WebhookConfig::from_config(
            &json!({"name":"attachments","store_attachments":policy}),
            &env,
        )
        .unwrap();
        assert_eq!(config.store_attachments().unwrap(), enabled);
        assert_eq!(
            config
                .with_store_attachments(!enabled)
                .store_attachments()
                .unwrap(),
            !enabled
        );
    }
    assert!(
        WebhookConfig::from_config(
            &json!({"name":"attachments","store_attachments":"false"}),
            &env,
        )
        .is_err()
    );
    for policy in [
        json!(["*"]),
        json!(true),
        json!(["bad\nheader"]),
        json!(vec!["x"; 129]),
    ] {
        assert!(
            WebhookConfig::from_config(&json!({"name":"headers","store_headers":policy}), &env)
                .is_err()
        );
    }
    for policy in [json!("*"), json!(["X-Source"]), json!([]), json!(null)] {
        assert!(
            WebhookConfig::from_config(&json!({"name":"headers","store_headers":policy}), &env)
                .is_ok()
        );
    }
    assert!(
        WebhookConfig::from_config(
            &json!({"name":"bad","signing_secret":"unsafe-inline"}),
            &env
        )
        .is_err()
    );
    assert!(
        WebhookConfig::from_config(
            &json!({"name":"bad","signing_secret":{"env":"NO_SUCH_WEBHOOK_SECRET_422"}}),
            &env
        )
        .is_err()
    );
}
fn fastrand_id() -> String {
    format!(
        "{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    )
}
