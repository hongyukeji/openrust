use std::collections::BTreeMap;

use app::User;
use openrust::{Application, database::Db, testing::TestApp};
use openrust_tinker::Session;
use serde_json::json;

#[test]
fn tinker_session_queries_the_public_application_model() {
    let fixture = TestApp::create(|builder| builder).unwrap();
    let root = fixture.root().to_path_buf();
    let session = Session::boot(|| {
        Application::configure_at(root)
            .with_config(|_, _| {
                Ok(BTreeMap::from([(
                    "database".into(),
                    json!({
                        "default": "sqlite",
                        "connections": {
                            "sqlite": {"driver": "sqlite", "database": ":memory:"}
                        }
                    }),
                )]))
            })
            .create()
    })
    .unwrap();

    session
        .run(|| async {
            Db::statement("create table users (id integer primary key)", &[])
                .await
                .unwrap();
            Db::statement("insert into users (id) values (1)", &[])
                .await
                .unwrap();
        })
        .unwrap();

    let count = session
        .run(|| async { User::query().count().await })
        .unwrap()
        .unwrap();
    assert_eq!(count, 1);
}
