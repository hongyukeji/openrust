use std::{
    collections::{BTreeMap, HashMap},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::Duration,
};

use openrust::{
    contracts::http::Kernel as _,
    database::{DatabaseError, Db},
    foundation::{Application, configuration::Routing, http::Kernel},
    http::{HttpError, Json},
    model::{Changes, Model, create, model},
    routing::Router,
    search::{self, Document, Engine, Hits, Index, Search, Searchable},
};
use serde_json::{Value, json};

#[model(table = "search_write_entries", searchable(index = "entries"))]
struct Entry {
    id: i64,
    #[search]
    title: String,
    #[search(filterable)]
    visible: bool,
    memo: String,
}

impl Searchable for Entry {
    fn indexed(
        query: openrust::database::eloquent::Builder<'static, Self>,
    ) -> openrust::database::eloquent::Builder<'static, Self> {
        query.filter(Self::visible.eq(true))
    }
}

#[model(table = "search_write_entries", searchable(index = "all_entries"))]
struct AllEntry {
    id: i64,
    #[search]
    title: String,
    visible: bool,
    memo: String,
}

impl Searchable for AllEntry {}

#[test]
fn reindex_checks_declared_fields_and_indexed_predicates() {
    let entry = Entry::from_state(Default::default());
    let all = AllEntry::from_state(Default::default());
    assert!(entry.needs_reindex(&Changes::columns_only(vec!["memo"])));
    assert!(all.needs_reindex(&Changes::columns_only(vec!["title"])));
    assert!(all.needs_reindex(&Changes::columns_only(vec!["id"])));
    assert!(!all.needs_reindex(&Changes::columns_only(vec!["visible", "memo"])));
}

#[derive(Default)]
struct Recording {
    documents: Mutex<HashMap<(String, String), Document>>,
    changes: AtomicUsize,
    attempts: AtomicUsize,
    fail_once: AtomicBool,
}

impl Recording {
    fn fields(&self, index: &str, id: i64) -> Option<Value> {
        self.documents
            .lock()
            .unwrap()
            .get(&(index.to_owned(), id.to_string()))
            .map(|document| json!(document.fields))
    }

    fn changes(&self) -> usize {
        self.changes.load(Ordering::SeqCst)
    }
}

struct RecordingEngine(Arc<Recording>);

impl Engine for RecordingEngine {
    async fn upsert(&self, index: &Index, documents: &[Document]) -> openrust::Result<()> {
        if self.0.fail_once.swap(false, Ordering::SeqCst) {
            return Err(openrust::fail("fixture engine unavailable"));
        }
        let mut state = self.0.documents.lock().unwrap();
        for document in documents {
            state.insert(
                (index.name.clone(), document.key.to_string()),
                document.clone(),
            );
        }
        self.0.changes.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }

    async fn delete(&self, index: &Index, keys: &[Value]) -> openrust::Result<()> {
        let mut state = self.0.documents.lock().unwrap();
        for key in keys {
            state.remove(&(index.name.clone(), key.to_string()));
        }
        self.0.changes.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }

    async fn search(&self, _: &Index, _: &Search) -> openrust::Result<Hits> {
        Err(openrust::fail("write consumer should not request search"))
    }

    async fn flush(&self, index: &Index) -> openrust::Result<()> {
        self.delete_index(&index.name).await.map(drop)
    }

    async fn sync_index(&self, _: &Index) -> openrust::Result<()> {
        Ok(())
    }

    async fn delete_index(&self, name: &str) -> openrust::Result<bool> {
        let mut state = self.0.documents.lock().unwrap();
        let before = state.len();
        state.retain(|(index, _), _| index != name);
        Ok(before != state.len())
    }
}

async fn add_entry(id: i64, title: &str, visible: bool) -> Result<Entry, DatabaseError> {
    create!(Entry {
        id: id,
        title: title,
        visible: visible,
        memo: "initial"
    })
    .await
}

async fn create_through_http() -> Result<Json<i64>, HttpError> {
    let model = add_entry(1, "created over HTTP", true).await?;
    Ok(Json(model.id))
}

async fn verify_write_sync(connection: Value) {
    let recording = Arc::new(Recording::default());
    let root = tempfile::tempdir().unwrap();
    let config = json!({
        "app":{"locale":"en","env":"testing"},
        "database":{"default":"search","connections":{"search":connection}},
        "cache":{"default":"array","stores":{"array":{"driver":"array"}}},
        "search":{"engine":"recording","prefix":"site_","engines":{"recording":{"tag":"write-fixture"}}},
    });
    std::fs::write(root.path().join("search.json"), config.to_string()).unwrap();
    let mut application = Application::configure(root.path().into())
        .with_config(|root, _| {
            let bytes = std::fs::read(root.join("search.json")).unwrap();
            Ok(serde_json::from_slice::<BTreeMap<String, Value>>(&bytes).unwrap())
        })
        .with_services({
            let recording = recording.clone();
            move |services| {
                services.search().extend("Recording", move |_, definition| {
                    let recording = recording.clone();
                    async move {
                        assert_eq!(definition.driver(), "recording");
                        assert_eq!(definition.settings::<Value>()?["tag"], "write-fixture");
                        recording.attempts.fetch_add(1, Ordering::SeqCst);
                        Ok(RecordingEngine(recording))
                    }
                });
            }
        })
        .with_routing(Routing::default().api(|router: &mut Router| {
            router.post("/search-entries", create_through_http)?;
            Ok(())
        }))
        .create()
        .unwrap();
    application.boot().await.unwrap();
    assert_eq!(recording.attempts.load(Ordering::SeqCst), 0);
    application
        .scope(async {
            Db::connection(None)
                .unwrap()
                .get_schema_builder()
                .create("search_write_entries", |table| {
                    table.id();
                    table.string("title", 100);
                    table.boolean("visible");
                    table.string("memo", 80);
                })
                .await
                .unwrap();
        })
        .await;

    let mut kernel = Kernel::new(application);
    kernel.bootstrap().await.unwrap();
    let kernel = Arc::new(kernel);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!(
        "http://{}/api/search-entries",
        listener.local_addr().unwrap()
    );
    let server = tokio::spawn({
        let kernel = kernel.clone();
        async move {
            let router = axum::Router::new().fallback(move |request: axum::extract::Request| {
                kernel.clone().handle_transport(request)
            });
            axum::serve(listener, router).await.unwrap();
        }
    });
    let response = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(10))
        .build()
        .unwrap()
        .post(endpoint)
        .send()
        .await
        .unwrap();
    let status = response.status();
    let body = response.text().await.unwrap();
    assert_eq!(status, 200, "{body}");
    assert_eq!(body, "1");
    assert_eq!(
        recording.fields("site_entries", 1),
        Some(json!({"title":"created over HTTP","visible":true}))
    );
    assert_eq!(recording.attempts.load(Ordering::SeqCst), 1);

    kernel
        .get_application()
        .scope(async {
            let before = recording.changes();
            let rolled_back = Db::transaction(
                |_| {
                    Box::pin(async {
                        add_entry(2, "rolled back", true).await?;
                        Err::<(), _>(DatabaseError::InvalidQuery("rollback fixture"))
                    })
                },
                1,
            )
            .await;
            assert!(matches!(
                rolled_back,
                Err(DatabaseError::InvalidQuery("rollback fixture"))
            ));
            assert_eq!(recording.changes(), before);
            assert!(Entry::query().find(2).await.unwrap().is_none());

            Db::transaction(
                {
                    let recording = recording.clone();
                    move |_| {
                        let recording = recording.clone();
                        Box::pin(async move {
                            let nested = Db::transaction(
                                |_| {
                                    Box::pin(async {
                                        add_entry(8, "savepoint only", true).await?;
                                        Err::<(), _>(DatabaseError::InvalidQuery(
                                            "savepoint fixture",
                                        ))
                                    })
                                },
                                1,
                            )
                            .await;
                            assert!(matches!(
                                nested,
                                Err(DatabaseError::InvalidQuery("savepoint fixture"))
                            ));
                            let mut entry = add_entry(3, "first title", true).await?;
                            entry.title = "committed title".into();
                            entry.save().await?;
                            assert_eq!(recording.changes(), before);
                            Ok(())
                        })
                    }
                },
                1,
            )
            .await
            .unwrap();
            assert_eq!(
                recording.fields("site_entries", 3).unwrap()["title"],
                "committed title"
            );
            assert!(recording.fields("site_entries", 8).is_none());

            let mut visible = Entry::query().find(3).await.unwrap().unwrap();
            visible.visible = false;
            visible.save().await.unwrap();
            assert!(recording.fields("site_entries", 3).is_none());
            let first = Entry::query().find(1).await.unwrap().unwrap();
            first.delete().await.unwrap();
            assert!(recording.fields("site_entries", 1).is_none());

            let mut plain = create!(AllEntry {
                id: 7,
                title: "plain",
                visible: false,
                memo: "initial"
            })
            .await
            .unwrap();
            assert_eq!(
                recording.fields("site_all_entries", 7).unwrap()["title"],
                "plain"
            );
            let before = recording.changes();
            plain.memo = "outside index".into();
            plain.save().await.unwrap();
            assert_eq!(recording.changes(), before);
            plain.title = "indexed edit".into();
            plain.save().await.unwrap();
            assert_eq!(
                recording.fields("site_all_entries", 7).unwrap()["title"],
                "indexed edit"
            );

            search::without_syncing(async || {
                search::without_syncing(async || {
                    add_entry(4, "muted", true).await?;
                    Ok(())
                })
                .await?;
                assert!(recording.fields("site_entries", 4).is_none());
                search::sync(Entry::query().filter(Entry::id.eq(4_i64))).await?;
                add_entry(5, "still muted", true).await?;
                Ok(())
            })
            .await
            .unwrap();
            assert_eq!(
                recording.fields("site_entries", 4).unwrap()["title"],
                "muted"
            );
            assert!(recording.fields("site_entries", 5).is_none());

            recording.fail_once.store(true, Ordering::SeqCst);
            let saved = add_entry(6, "recoverable", true).await.unwrap();
            assert!(recording.fields("site_entries", 6).is_none());
            assert_eq!(
                Entry::query().find(6).await.unwrap().unwrap().title,
                "recoverable"
            );
            recording.fail_once.store(true, Ordering::SeqCst);
            assert!(
                search::sync(&saved)
                    .await
                    .unwrap_err()
                    .to_string()
                    .contains("fixture engine unavailable")
            );
            search::sync(&saved).await.unwrap();
            assert_eq!(
                recording.fields("site_entries", 6).unwrap()["title"],
                "recoverable"
            );
            let visible = Entry::query()
                .filter(Entry::visible.eq(true))
                .get()
                .await
                .unwrap();
            search::sync(visible.into_iter().collect::<Vec<_>>())
                .await
                .unwrap();
            assert_eq!(
                recording.fields("site_entries", 5).unwrap()["title"],
                "still muted"
            );

            Db::connection(None)
                .unwrap()
                .get_schema_builder()
                .drop("search_write_entries")
                .await
                .unwrap();
        })
        .await;
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
}

#[tokio::test]
async fn sqlite_model_write_sync() {
    verify_write_sync(json!({"driver":"sqlite","database":":memory:"})).await;
}

#[tokio::test]
async fn mysql_model_write_sync() {
    let Ok(url) = std::env::var("TEST_SEARCH_MYSQL_URL") else {
        assert!(std::env::var_os("REQUIRE_SEARCH_MYSQL").is_none());
        return;
    };
    verify_write_sync(json!({"driver":"mysql","url":url})).await;
}

#[tokio::test]
async fn postgres_model_write_sync() {
    let Ok(url) = std::env::var("TEST_SEARCH_POSTGRES_URL") else {
        assert!(std::env::var_os("REQUIRE_SEARCH_POSTGRES").is_none());
        return;
    };
    verify_write_sync(json!({"driver":"pgsql","url":url})).await;
}
