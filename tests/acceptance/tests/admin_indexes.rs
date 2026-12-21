//! 后台索引登记、授权、独立 Worker 与真正搜索结果共用同一宿主。
#[path = "../../support/database_session.rs"]
pub mod db;
#[path = "../../support/live_http.rs"]
pub mod http;
#[path = "../../support/docker_service.rs"]
pub mod service;
#[path = "admin/session.rs"]
mod session;
#[path = "admin/site.rs"]
pub mod site;

use acceptance::{HostFile, Scratch, build, run, source};
use serde_json::{Value, Value::Null, json};
use session::Session;
use std::{
    process::Command,
    time::{Duration, Instant},
};

const IMAGE: &str =
    "getmeili/meilisearch@sha256:fe500cf9cca05cb9f027981583f28eccf17d35d94499c1f8b7b844e7418152fc";
const KEY: &str = "local-fixture-only-meili-301";
const PAGE: &str = "schemas/search-indexes";
const IMPORT: &str = "pages/search-indexes/submit";

#[test]
fn index_batches_follow_publication_and_authorization() {
    let src = source();
    let _web = HostFile::edit(
        src.join("routes/web.rs"),
        &[(
            "pub fn routes(route: &mut Router) {",
            r#"
        use crate::app::models::User;
        use openrust::{model::model,database::eloquent::Builder};
        use openrust_admin::SearchIndexes;
        #[model(table = "users", searchable(index = "native-fixture"))]
        struct NativeFixture {
            id: i64,
            #[search]
            name: String,
        }
        impl openrust::search::Searchable for NativeFixture {
            fn indexed(query:Builder<'static,Self>)->Builder<'static,Self> {
                query.filter(Self::id.eq(2))
            }
        }

        #[model(table = "users")]
        pub(crate) struct ScoutFixture {
            id: i64,
            name: String,
        }
        impl openrust_scout::Searchable for ScoutFixture {
            fn should_be_searchable(&self)->bool{
                self.name.starts_with("Visible")
            }
        }

        struct Indexes;
        impl SearchIndexes for Indexes {
            type User = User;
            const TARGETS:&'static [(&'static str,&'static str)]=&[
                ("search:native-fixture","Native fixture"), ("scout:ScoutFixture", "Scout fixture"),
            ];
        }
        openrust_admin::register_search_indexes!(Indexes);
        pub fn routes(route: &mut Router) {
        "#,
        )],
    );
    let _provider = HostFile::edit(
        src.join("app/providers/app_service_provider.rs"),
        &[(
            "fn boot(&mut self, _app: &Application) -> HttpFuture<'_, ProviderResult> {\n        Box::pin(async {",
            r#"fn boot<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
            Box::pin(async move {
                let scout = app.make::<openrust_scout::EngineManager>().await?;
                scout.register::<crate::routes::web::ScoutFixture>(app,"ScoutFixture").await?;
        "#,
        )],
    );
    let bin = build(&src, &["admin"]);
    let search = service::Service::configured(
        IMAGE,
        &[7700],
        &[
            ("MEILI_MASTER_KEY", KEY),
            ("MEILI_NO_ANALYTICS", "true"),
            ("MEILI_DB_PATH", "/data/index"),
            ("MEILI_ENV", "production"),
        ],
    );
    let endpoint = format!("http://{}", search.address(7700));
    let scratch = Scratch::new("admin-indexes");
    let root = scratch.path();
    wait_for(|| read(&endpoint, "health").is_some_and(|value| value["status"] == "available"));
    let driver = match (
        std::env::var_os("REQUIRE_POSTGRES"),
        std::env::var_os("REQUIRE_MYSQL"),
    ) {
        (Some(_), None) => "pgsql",
        (None, Some(_)) => "mysql",
        (None, None) => "sqlite",
        _ => panic!("一次只使用一个隔离数据库"),
    };
    let db = db::Database::new(driver, root);
    let app = || {
        let mut cmd = site::command(&bin, root);
        db.configure(&mut cmd);
        cmd.envs([
            ("QUEUE_CONNECTION", "database"),
            ("APP_DISABLED_RUNNERS", "queue,schedule"),
            ("SEARCH_ENGINE", "meilisearch"),
            ("SEARCH_PREFIX", "actual_native_"),
            ("SEARCH_QUEUE", "false"),
            ("SCOUT_DRIVER", "meilisearch"),
            ("SCOUT_PREFIX", "actual_scout_"),
            ("SCOUT_QUEUE", "false"),
            ("MEILISEARCH_HOST", endpoint.as_str()),
            ("MEILISEARCH_KEY", KEY),
            ("NO_PROXY", "127.0.0.1,localhost"),
            ("no_proxy", "127.0.0.1,localhost"),
        ]);
        cmd
    };
    assert!(run(app().args(["artisan", "migrate", "--force"]), 60).success());
    db.fixture_write(site::ACCOUNT);
    for (name, email) in [
        ("Visible story", "visible@example.test"),
        ("Hidden draft", "draft@example.test"),
    ] {
        db.fixture_write(&format!("INSERT INTO users(name,email,password) SELECT '{name}','{email}',password FROM users WHERE id=1"));
    }
    assert!(run(app().args(["artisan", "admin:user", "1"]), 30).success());

    let a = http::Server::launch(&mut app());
    let b = http::Server::launch(&mut app());
    let mut actor = Session::login(&a, "admin");
    let mut peer = Session::login(&b, "admin");
    let config = actor.call("GET", PAGE, Null, 200);
    assert_eq!(
        config["blocks"][0]["items"],
        json!([
            ["Native fixture", "meilisearch"],
            ["Scout fixture", "meilisearch"]
        ])
    );
    assert!(!config.to_string().contains(KEY));
    actor.call(
        "POST",
        IMPORT,
        json!({"target":"search:unknown","mode":"fresh"}),
        422,
    );
    let payload = json!({"target":"search:native-fixture","mode":"import"});
    actor.call("POST", IMPORT, payload.clone(), 200);
    let [role]: [String; 1] = db
        .column("SELECT id FROM admin_roles WHERE name='administrator'")
        .try_into()
        .unwrap();
    let ability = "admin.pages.search-indexes.submit";
    db.fixture_write(&format!(
        "DELETE FROM admin_role_permissions WHERE role_id={role} AND ability='{ability}'"
    ));
    peer.call("POST", IMPORT, payload, 403);
    let work = || {
        assert!(
            run(
                app().args([
                    "artisan",
                    "queue:work",
                    "database",
                    "--stop-when-empty",
                    "--memory=256"
                ]),
                60
            )
            .success()
        )
    };
    work();
    assert!(read(&endpoint, "indexes/actual_native_native-fixture/documents").is_none());
    let failures = peer.call("GET", "dashboard/failures", Null, 200);
    assert_eq!(failures["items"].as_array().unwrap().len(), 1);
    let id = failures["items"][0]["id"].clone();
    db.fixture_write(&format!(
        "INSERT INTO admin_role_permissions(role_id,ability) VALUES({role},'{ability}')"
    ));
    let retry = peer.call("POST", "dashboard/failures/retry", json!({"ids":[id]}), 200);
    assert_eq!(retry["items"][0]["status"], "queued");
    let mut browser = Command::new("node");
    browser
        .current_dir(&src)
        .arg("tests/admin/indexes.mjs")
        .arg(format!("http://{}", a.address));
    assert!(run(&mut browser, 60).success());
    let batches = peer.call("GET", "dashboard/batches", Null, 200);
    assert!(
        batches["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|value| value["pending"] == 1)
    );
    work();
    for index in ["actual_native_native-fixture", "actual_scout_users"] {
        let path = format!("indexes/{index}/documents");
        wait_for(|| {
            read(&endpoint, &path).is_some_and(|value| {
                value["results"]
                    .as_array()
                    .is_some_and(|rows| rows.len() == 1 && rows[0]["name"] == "Visible story")
            })
        });
    }
    let batches = peer.call("GET", "dashboard/batches", Null, 200);
    for item in batches["items"].as_array().unwrap() {
        assert_eq!(item["pending"], 0);
        assert_eq!(item["failed"], 0);
        assert_eq!(item["succeeded"], 1);
        assert_eq!(item["retryable"], 0);
    }
    assert_eq!(db.column("SELECT COUNT(*) FROM failed_jobs"), ["0"]);
}
fn wait_for(mut complete: impl FnMut() -> bool) {
    let start = Instant::now();
    while !complete() {
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "搜索夹具未达到预期状态"
        );
        std::thread::sleep(Duration::from_millis(200));
    }
}
fn read(endpoint: &str, path: &str) -> Option<Value> {
    let output = Command::new("curl")
        .args([
            "--noproxy",
            "*",
            "--fail",
            "--silent",
            "--max-time",
            "3",
            "-H",
            &format!("Authorization: Bearer {KEY}"),
            &format!("{endpoint}/{path}"),
        ])
        .output()
        .unwrap();
    output
        .status
        .success()
        .then(|| serde_json::from_slice(&output.stdout).unwrap())
}
