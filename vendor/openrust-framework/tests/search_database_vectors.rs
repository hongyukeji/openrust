use openrust::{
    contracts::foundation::Application as _,
    database::{Db, eloquent::Builder, query::Vector},
    foundation::configuration::Routing,
    http::{HttpError, Json},
    model::{Model, create, model},
    routing::Router,
    search::{self, Searchable},
    testing::TestApp,
};
use serde_json::{Value, json};

#[model(table = "search_notes", searchable(embedding(dimensions = 2)))]
struct Note {
    id: i64,
    #[search]
    title: String,
    #[search(filterable)]
    visible: bool,
}

impl Searchable for Note {
    fn indexed(query: Builder<'static, Self>) -> Builder<'static, Self> {
        query.filter(Self::visible.eq(true))
    }
}

async fn nearest() -> Result<Json<Vec<i64>>, HttpError> {
    let ids = Note::search("travel").semantic().keys().await?;
    Ok(Json(ids))
}

fn application(connection: Value) -> TestApp {
    let app = TestApp::create(|builder| {
        builder
            .with_config(|root, _| {
                let bytes = std::fs::read(root.join("search.json")).unwrap();
                Ok(serde_json::from_slice(&bytes).unwrap())
            })
            .with_services(|services| {
                services.search().embed_with(|texts| async move {
                    Ok(texts
                        .iter()
                        .map(|text| {
                            Vector::from(match text.as_str() {
                                "travel" | "holiday" => vec![1.0, 0.0],
                                "travel train" => vec![0.8, 0.6],
                                "absent" => vec![-1.0, 0.0],
                                _ => vec![0.0, 1.0],
                            })
                        })
                        .collect())
                });
            })
            .with_route_files(Routing::default().api(|router: &mut Router| {
                router.get("/nearest-notes", nearest);
                Ok(())
            }))
    })
    .unwrap();
    let config = json!({
        "app":{"locale":"en","env":"testing"},
        "cache":{"default":"array","stores":{"array":{"driver":"array"}}},
        "database":{"default":"search","connections":{"search":connection}},
        "queue":{"default":"database","connections":{"database":{"driver":"database","connection":"search","table":"jobs","queue":"search","retry_after":90}},"failed":{"driver":"null"}},
        "search":{"debounce_for":0},
    });
    std::fs::write(
        app.app().base_path().join("search.json"),
        config.to_string(),
    )
    .unwrap();
    app
}

#[tokio::test]
async fn unsupported_databases_reject_vector_queries_before_embedding() {
    let mut app = application(json!({"driver":"sqlite","database":":memory:"}));
    app.boot().await.unwrap();
    app.app()
        .scope(async {
            let error = Note::search("travel").semantic().keys().await.unwrap_err();
            assert!(error.to_string().contains("pgvector"), "{error}");
        })
        .await;
    let import = app.artisan(["search:import", "Note"]).await;
    assert_ne!(import.status, 0);
    assert!(import.stderr.contains("pgvector"), "{import:?}");
}

#[tokio::test]
async fn database_vectors_are_written_and_ranked_through_application_entrypoints() {
    let Ok(url) = std::env::var("TEST_SEARCH_DATABASE_VECTOR_URL") else {
        assert!(std::env::var_os("REQUIRE_SEARCH_DATABASE_VECTOR").is_none());
        return;
    };
    let driver = if url.starts_with("mariadb:") {
        "mariadb"
    } else {
        "pgsql"
    };
    let mut app = application(json!({"driver":driver,"url":url}));
    app.boot().await.unwrap();
    app.app()
        .scope(async {
            let mut schema = Db::connection(None).unwrap().get_schema_builder();
            schema
                .create("search_notes", |table| {
                    table.id();
                    table.string("title", 100);
                    table.boolean("visible");
                    table.vector("embedding", Some(2)).nullable();
                })
                .await
                .unwrap();
            schema
                .create("jobs", |table| {
                    table.id();
                    table.string("queue", 255);
                    table.long_text("payload");
                    table.unsigned_integer("attempts");
                    table.unsigned_big_integer("reserved_at").nullable();
                    table.unsigned_big_integer("available_at");
                    table.unsigned_big_integer("created_at");
                })
                .await
                .unwrap();
            create!(Note {
                id: 1_i64,
                title: "holiday",
                visible: true
            })
            .await
            .unwrap();
            assert_eq!(Note::search("travel").semantic().keys().await.unwrap(), [1]);
            search::without_syncing(async || {
                create!(Note {
                    id: 2_i64,
                    title: "travel train",
                    visible: true
                })
                .await?;
                create!(Note {
                    id: 3_i64,
                    title: "travel costs",
                    visible: true
                })
                .await?;
                create!(Note {
                    id: 4_i64,
                    title: "holiday",
                    visible: false
                })
                .await?;
                Ok(())
            })
            .await
            .unwrap();
        })
        .await;

    let imported = app.artisan(["search:import", "Note", "--fresh"]).await;
    imported.assert_successful();
    assert!(
        imported.stdout.contains("3 条记录的搜索向量"),
        "{imported:?}"
    );
    app.get("/api/nearest-notes")
        .await
        .unwrap()
        .assert_ok()
        .assert_exact_json(json!([1, 2]));
    app.app()
        .scope(async {
            let semantic = Note::search("travel").semantic().min_similarity(0.75);
            let page = semantic.paginate(1).page(2).await.unwrap();
            assert_eq!(page.total(), 2);
            assert_eq!(page.items()[0].id, 2);
            let simple = semantic.simple_paginate(1).await.unwrap();
            assert!(simple.has_more_pages());
            let hybrid = Note::search("travel").hybrid().weights(1.0, 2.0);
            assert_eq!(hybrid.keys().await.unwrap(), [2, 1, 3]);
            let page = hybrid.paginate(2).page(2).await.unwrap();
            assert_eq!(page.total(), 3);
            assert_eq!(page.items()[0].id, 3);
            let empty = Note::search("absent").hybrid().min_similarity(1.0);
            assert!(empty.keys().await.unwrap().is_empty());
            assert!(semantic.raw().await.is_err());
            let mut note = Note::query().find(1).await.unwrap().unwrap();
            note.title.clear();
            note.save().await.unwrap();
            assert_eq!(semantic.keys().await.unwrap(), [2]);
        })
        .await;

    app.app()
        .config()
        .unwrap()
        .set("search.queue", json!(true))
        .unwrap();
    app.app()
        .scope(async {
            let mut note = Note::query().find(1).await.unwrap().unwrap();
            note.title = "holiday".into();
            note.save().await.unwrap();
        })
        .await;
    app.artisan([
        "queue:work",
        "database",
        "--queue=search",
        "--once",
        "--sleep=0",
        "--memory=0",
    ])
    .await
    .assert_successful();
    app.get("/api/nearest-notes")
        .await
        .unwrap()
        .assert_ok()
        .assert_exact_json(json!([1, 2]));
}
