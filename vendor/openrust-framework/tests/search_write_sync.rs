use std::{
    collections::{BTreeMap, HashMap},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::Duration,
};

use openrust::{
    contracts::{foundation::Application as _, http::Kernel as _},
    database::{
        DatabaseError, Db,
        eloquent::Builder,
        query::{Vector, col},
    },
    foundation::{Application, configuration::Routing, http::Kernel},
    http::{HttpError, HttpFuture, Json, Request, Response, StatusCode},
    model::{Changes, HasMany, Model, create, model},
    pagination::PageOptions,
    routing::Router,
    search::{self, Document, Engine, Hits, Index, Operator, Ranking, Search, Searchable},
    testing::TestApp,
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
        query
            .filter(Self::visible.eq(true))
            .order_by(Self::memo.desc())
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

#[model(
    table = "search_archives",
    soft_deletes = "deleted_at",
    searchable(index = "archives")
)]
struct Archive {
    id: i64,
    #[search]
    title: String,
    #[search(sortable)]
    views: i64,
    deleted_at: Option<openrust::time::Timestamp>,
}

impl Searchable for Archive {}

async fn verify_archive(recording: &Recording) {
    let db = Db::connection(None).unwrap();
    let mut schema = db.get_schema_builder();
    schema
        .create("search_archives", |table| {
            table.id();
            table.string("title", 100);
            table.big_integer("views");
            table.soft_deletes();
        })
        .await
        .unwrap();
    let mut archive = create!(Archive {
        id: 1_i64,
        title: "published".to_owned(),
        views: 1_i64
    })
    .await
    .unwrap();
    let document = || recording.fields("site_archives", 1);
    assert_eq!(document().unwrap()["views"], 1);
    archive
        .increment("views", 2_i64, Default::default())
        .await
        .unwrap();
    assert_eq!(document().unwrap()["views"], 3);
    let before = recording.changes();
    archive
        .increment_quietly("views", 1_i64, Default::default())
        .await
        .unwrap();
    assert_eq!(recording.changes(), before);
    archive.delete().await.unwrap();
    assert!(Archive::find(1_i64).await.unwrap().is_none());
    assert!(document().is_none());
    let mut archived = <Archive as Model>::query()
        .unwrap()
        .only_trashed()
        .first()
        .await
        .unwrap()
        .unwrap();
    assert!(archived.deleted_at.is_some());
    assert!(archived.restore().await.unwrap());
    assert!(archived.deleted_at.is_none());
    assert_eq!(document().unwrap()["views"], 4);
    assert!(archived.force_delete().await.unwrap());
    assert!(document().is_none());
    assert_eq!(
        db.table("search_archives").count_column("*").await.unwrap(),
        0
    );
    schema.drop("search_archives").await.unwrap();
}

#[model(
    table = "search_write_entries",
    searchable(index = "vector_entries", embedding(dimensions = 2))
)]
struct VectorEntry {
    id: i64,
    #[search]
    title: String,
    memo: String,
}

impl Searchable for VectorEntry {
    fn embedding_input(&self) -> Option<String> {
        Some(self.memo.clone())
    }
}

#[model(table = "search_write_entries", searchable(index = "labels", document = LookupDocument))]
struct LookupEntry {
    id: i64,
    title: String,
    visible: bool,
    #[has_many(foreign_key = "entry_id")]
    remarks: HasMany<SearchRemark>,
}

#[model(table = "search_write_remarks")]
struct SearchRemark {
    id: i64,
    entry_id: i64,
    label: String,
}

#[derive(search::Document)]
struct LookupDocument {
    #[search]
    title: String,
    #[search(filterable, sortable)]
    score: i64,
    #[search(filterable)]
    note: Option<String>,
    #[search(filterable)]
    released_at: Option<jiff::Timestamp>,
}

impl From<&LookupEntry> for LookupDocument {
    fn from(entry: &LookupEntry) -> Self {
        Self {
            title: entry.title.clone(),
            score: entry.id,
            note: None,
            released_at: None,
        }
    }
}

impl Searchable for LookupEntry {
    fn indexed(query: Builder<'static, Self>) -> Builder<'static, Self> {
        query.filter(Self::visible.eq(true))
    }
}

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
    searches: Mutex<Vec<Search>>,
    changes: AtomicUsize,
    attempts: Arc<AtomicUsize>,
    fail_once: AtomicBool,
    synced_indexes: Mutex<Vec<String>>,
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

    async fn search(&self, index: &Index, request: &Search) -> openrust::Result<Hits> {
        assert!(matches!(
            index.name.as_str(),
            "site_labels" | "site_vector_entries"
        ));
        self.0.searches.lock().unwrap().push(request.clone());
        let values = match request.terms.as_str() {
            "lookup" => vec![
                json!("6"),
                json!(7),
                json!(4),
                json!(99),
                json!(6),
                json!(5),
            ],
            "page" => vec![json!(6), json!(4), json!(5)],
            "bad key" => vec![json!(true)],
            "failure" => return Err(openrust::fail("fixture search failed")),
            _ => Vec::new(),
        };
        let total = values.len() as u64;
        let keys = values
            .into_iter()
            .skip(usize::try_from(request.offset).unwrap_or(usize::MAX))
            .take(
                request
                    .limit
                    .and_then(|limit| usize::try_from(limit).ok())
                    .unwrap_or(usize::MAX),
            )
            .collect::<Vec<_>>();
        let raw = json!({"index":index.name,"keys":keys,"options":request.options});
        Ok(Hits::new(keys, total).raw(raw))
    }

    async fn flush(&self, index: &Index) -> openrust::Result<()> {
        self.delete_index(&index.name).await.map(drop)
    }

    async fn sync_index(&self, index: &Index) -> openrust::Result<()> {
        self.0
            .synced_indexes
            .lock()
            .unwrap()
            .push(index.name.clone());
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

fn read_through_http(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let page = LookupEntry::search("page")
            .filter(col("score").ge(1_i64))
            .with(LookupEntry::remarks)
            .options(json!({"locale": "en"}))
            .limit(1)
            .paginate(2)
            .page_name("n")
            .await?;
        Response::json(
            StatusCode::OK,
            json!(page.map(|entry| json!({
                "id": entry.id,
                "remarks": entry.remarks.iter().map(|remark| &remark.label).collect::<Vec<_>>(),
            }))),
        )
    })
}

async fn read_vectors_through_http() -> Result<Json<Vec<i64>>, HttpError> {
    let keys = VectorEntry::search("page")
        .hybrid()
        .weights(1.0, 3.0)
        .min_similarity(0.75)
        .limit(2)
        .keys()
        .await?;
    Ok(Json(keys))
}

async fn verify_read_requests(recording: &Recording) {
    let db = Db::connection(None).unwrap();
    db.enable_query_log();
    let keys = LookupEntry::search("lookup").keys().await.unwrap();
    assert_eq!(keys, [6, 7, 4, 99, 6, 5]);
    let instant: jiff::Timestamp = "2026-01-01T00:00:00Z".parse().unwrap();
    let raw = LookupEntry::search("lookup")
        .filter(col("score").ge(5_i64))
        .filter(!col("note").is_null())
        .filter(col("released_at").is_in([instant]))
        .filter(!col("score").is_in([1_i64, 2]))
        .order_by(col("score").desc())
        .options(json!({"limit":3,"locale":"zh-Hans"}))
        .options(json!({"limit":4}))
        .raw()
        .await
        .unwrap();
    assert_eq!(raw["options"], json!({"limit":4,"locale":"zh-Hans"}));
    {
        let requests = recording.searches.lock().unwrap();
        let request = requests.last().unwrap();
        assert_eq!(
            request
                .filters
                .iter()
                .map(|spec| (spec.field.as_str(), spec.operator, spec.value.clone()))
                .collect::<Vec<_>>(),
            [
                ("score", Operator::Ge, json!(5)),
                ("note", Operator::Ne, Value::Null),
                ("released_at", Operator::In, json!([instant.as_second()])),
                ("score", Operator::NotIn, json!([1, 2])),
            ]
        );
        assert_eq!(request.sort[0].field, "score");
        assert!(request.sort[0].descending);
        assert!(!request.count);
    }
    let requests_before = recording.searches.lock().unwrap().len();
    assert!(matches!(
        LookupEntry::search("lookup")
            .filter(LookupEntry::title.eq("hidden"))
            .keys()
            .await,
        Err(DatabaseError::InvalidSearch(_))
    ));
    assert!(matches!(
        LookupEntry::search("lookup")
            .order_by_column("score", "asc")
            .raw()
            .await,
        Err(DatabaseError::UnsupportedOperation(_))
    ));
    assert_eq!(recording.searches.lock().unwrap().len(), requests_before);
    assert!(matches!(
        LookupEntry::search("bad key").get().await,
        Err(DatabaseError::InvalidSearch(_))
    ));
    assert!(
        matches!(LookupEntry::search("failure").get().await, Err(DatabaseError::SearchEngine(error)) if error.to_string().contains("fixture search failed"))
    );
    assert!(db.get_query_log().is_empty());

    let got = LookupEntry::search("lookup").get().await.unwrap();
    assert_eq!(
        got.into_iter().map(|entry| entry.id).collect::<Vec<_>>(),
        [6, 4, 5]
    );
    assert_eq!(
        LookupEntry::search("page")
            .first()
            .await
            .unwrap()
            .unwrap()
            .id,
        6
    );
    assert_eq!(
        recording.searches.lock().unwrap().last().unwrap().limit,
        Some(1)
    );
    let page = LookupEntry::search("page")
        .limit(1)
        .simple_paginate(2)
        .await
        .unwrap();
    assert_eq!(
        page.items()
            .iter()
            .map(|entry| entry.id)
            .collect::<Vec<_>>(),
        [6, 4]
    );
    assert!(page.has_more_pages());
    {
        let requests = recording.searches.lock().unwrap();
        let request = requests.last().unwrap();
        assert_eq!(request.limit, Some(3));
        assert!(!request.count);
    }

    let page = LookupEntry::search("page")
        .paginate_with(PageOptions {
            page: Some(2),
            per_page: Some(2),
            per_page_using: Some(&|total| {
                assert_eq!(total, 3);
                Ok(Some(1))
            }),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(page.items()[0].id, 4);
    let requests = recording.searches.lock().unwrap();
    let requests = &requests[requests.len() - 2..];
    assert_eq!(
        (requests[0].offset, requests[0].limit, requests[0].count),
        (0, Some(0), true)
    );
    assert_eq!(
        (requests[1].offset, requests[1].limit, requests[1].count),
        (1, Some(1), false)
    );
}

async fn verify_write_sync(connection: Value) {
    let recording = Arc::new(Recording::default());
    let root = tempfile::tempdir().unwrap();
    let config = json!({
        "app":{"locale":"en","env":"testing"},
        "database":{"default":"search","connections":{"search":connection}},
        "cache":{"default":"array","stores":{"array":{"driver":"array"}}},
        "search":{"engine":"discard","prefix":"unused_"},
    });
    std::fs::write(root.path().join("search.json"), config.to_string()).unwrap();
    let mut application = Application::configure_at(root.path().into())
        .with_config(|root, _| {
            let bytes = std::fs::read(root.join("search.json")).unwrap();
            Ok(serde_json::from_slice::<BTreeMap<String, Value>>(&bytes).unwrap())
        })
        .with_services({
            let recording = recording.clone();
            move |services| {
                use openrust::config::search::{EngineConfig, Search as SearchConfig};
                services.search().configure(SearchConfig {
                    engine: EngineConfig::custom("RECORDING")
                        .settings(recording.attempts.clone())
                        .into(),
                    prefix: "site_".into(),
                    ..Default::default()
                });
                services.search().extend("Recording", move |_, definition| {
                    let recording = recording.clone();
                    async move {
                        assert_eq!(definition.driver(), "recording");
                        assert_eq!(definition.json_settings::<Value>()?, Value::Null);
                        assert_eq!(definition.config().driver(), "RECORDING");
                        assert!(definition.settings::<String>().is_err());
                        let attempts = definition.settings::<Arc<AtomicUsize>>()?;
                        assert!(Arc::ptr_eq(attempts, &recording.attempts));
                        attempts.fetch_add(1, Ordering::SeqCst);
                        Ok(RecordingEngine(recording))
                    }
                });
                services.search().embed_with(|texts| async move {
                    texts
                        .iter()
                        .map(|text| match text.as_str() {
                            "page" => Ok(Vector::from(vec![0.0, 1.0])),
                            "initial" => Ok(Vector::from(vec![1.0, 0.0])),
                            _ => Err(openrust::fail("fixture embedding failed")),
                        })
                        .collect()
                });
            }
        })
        .with_route_files(Routing::default().api(|router: &mut Router| {
            router.post("/search-entries", create_through_http);
            router.get("/search-reads", read_through_http);
            router.get("/search-vectors", read_vectors_through_http);
            Ok(())
        }))
        .create();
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
    let endpoint = format!("http://{}/api", listener.local_addr().unwrap());
    let server = tokio::spawn({
        let kernel = kernel.clone();
        async move {
            let router = axum::Router::new().fallback(move |request: axum::extract::Request| {
                kernel.clone().handle_transport(request)
            });
            axum::serve(listener, router).await.unwrap();
        }
    });
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(10))
        .build()
        .unwrap();
    let response = client
        .post(format!("{endpoint}/search-entries"))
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

            let db = Db::connection(None).unwrap();
            db.get_schema_builder()
                .create("search_write_remarks", |table| {
                    table.id();
                    table.big_integer("entry_id");
                    table.string("label", 70);
                })
                .await
                .unwrap();
            create!(SearchRemark {
                id: 11,
                entry_id: 6,
                label: "verified"
            })
            .await
            .unwrap();
            verify_read_requests(&recording).await;
            let mut entry = VectorEntry::query().find(6).await.unwrap().unwrap();
            search::sync(&entry).await.unwrap();
            let fields = recording.fields("site_vector_entries", 6).unwrap();
            assert_eq!(fields["embedding"], json!([1.0, 0.0]));
            entry.memo.clear();
            entry.save().await.unwrap();
            let fields = recording.fields("site_vector_entries", 6).unwrap();
            assert!(fields.get("embedding").is_none());

            assert_eq!(
                LookupEntry::search("page").semantic().keys().await.unwrap(),
                [6, 4, 5]
            );
            let search_count = {
                let requests = recording.searches.lock().unwrap();
                assert_eq!(
                    requests.last().unwrap().ranking,
                    Ranking::Semantic {
                        vector: None,
                        min_similarity: None
                    }
                );
                requests.len()
            };
            let error = VectorEntry::search("invalid input")
                .semantic()
                .keys()
                .await
                .unwrap_err();
            assert!(
                error.to_string().contains("fixture embedding failed"),
                "{error}"
            );
            assert_eq!(recording.searches.lock().unwrap().len(), search_count);
        })
        .await;

    let response = client
        .get(format!("{endpoint}/search-reads?q=page&n=1"))
        .send()
        .await
        .unwrap();
    let status = response.status();
    let page: Value = response.json().await.unwrap();
    assert_eq!(status, 200, "{page}");
    assert_eq!(
        page["data"],
        json!([{"id":6,"remarks":["verified"]},{"id":4,"remarks":[]}])
    );
    assert_eq!(page["total"], 3);
    assert_eq!(page["next_page_url"], "/api/search-reads?q=page&n=2");
    {
        let searches = recording.searches.lock().unwrap();
        let last = searches.last().unwrap();
        assert_eq!((last.offset, last.limit, last.count), (0, Some(2), true));
    }
    let vectors: Vec<i64> = client
        .get(format!("{endpoint}/search-vectors"))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(vectors, [6, 4]);
    let ranking = recording
        .searches
        .lock()
        .unwrap()
        .last()
        .unwrap()
        .ranking
        .clone();
    assert_eq!(
        ranking,
        Ranking::Hybrid {
            vector: Some(Vector::from(vec![0.0, 1.0])),
            min_similarity: Some(0.75),
            text_weight: 1.0,
            semantic_weight: 3.0,
        }
    );

    kernel
        .get_application()
        .scope(async {
            Box::pin(verify_archive(&recording)).await;
            let mut schema = Db::connection(None).unwrap().get_schema_builder();
            for table in ["search_write_remarks", "search_write_entries"] {
                schema.drop(table).await.unwrap();
            }
        })
        .await;
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
}

#[tokio::test]
async fn sqlite_model_write_sync() {
    Box::pin(verify_write_sync(
        json!({"driver":"sqlite","database":":memory:"}),
    ))
    .await;
    verify_index_commands(json!({"driver":"sqlite","database":":memory:"})).await;
}

#[tokio::test]
async fn cached_search_configuration_and_engine_registrations_are_application_local() {
    use openrust::config::search::{EngineConfig, Search as SearchConfig};

    let routes = || {
        Routing::default().api(|router: &mut Router| {
            router.get("/search-snapshot", || async {
                let result = LookupEntry::search("page").raw().await?;
                Ok::<_, HttpError>(Json(result))
            });
            Ok(())
        })
    };
    let register = |recording: Arc<Recording>| {
        move |services: &mut openrust::container::Registrar<'_>| {
            services.search().extend("recording", move |_, definition| {
                let recording = recording.clone();
                async move {
                    assert_eq!(
                        definition.json_settings::<Value>()?,
                        json!({"label":"snapshot"})
                    );
                    assert!(definition.settings::<Arc<AtomicUsize>>().is_err());
                    recording.attempts.fetch_add(1, Ordering::SeqCst);
                    Ok(RecordingEngine(recording))
                }
            });
        }
    };

    let original = Arc::new(Recording::default());
    let mut first = TestApp::create(|builder| {
        let register = register(original.clone());
        builder
            .with_services(move |services| {
                services.search().configure(SearchConfig {
                    engine: EngineConfig::custom("RECORDING")
                        .json_settings(json!({"label":"snapshot"}))
                        .unwrap()
                        .into(),
                    prefix: "site_".into(),
                    ..SearchConfig::default()
                });
                register(services);
            })
            .with_route_files(routes())
    })
    .unwrap();
    first.boot().await.unwrap();
    let search = first.app().config().unwrap().get("search").unwrap();
    let cached = Arc::new(Recording::default());
    let mut second = TestApp::create(|builder| {
        builder
            .with_config(|_, _| panic!("应从配置缓存读取搜索驱动"))
            .with_services(register(cached.clone()))
            .with_route_files(routes())
    })
    .unwrap();
    let snapshot = second.root().join("storage/framework/config.json");
    std::fs::create_dir_all(snapshot.parent().unwrap()).unwrap();
    std::fs::write(
        snapshot,
        serde_json::to_vec(&json!({"app":{"env":"testing","locale":"en"},"search":search}))
            .unwrap(),
    )
    .unwrap();
    second.boot().await.unwrap();
    assert_eq!(original.attempts.load(Ordering::SeqCst), 0);
    assert_eq!(cached.attempts.load(Ordering::SeqCst), 0);

    first
        .get("/api/search-snapshot")
        .await
        .unwrap()
        .assert_json_path("index", json!("site_labels"));
    assert_eq!(original.attempts.load(Ordering::SeqCst), 1);
    assert_eq!(cached.attempts.load(Ordering::SeqCst), 0);
    let error = first
        .app()
        .register_services(|services| {
            services.search().configure(SearchConfig::default());
        })
        .await
        .unwrap_err();
    assert!(error.to_string().contains("搜索引擎已经初始化"), "{error}");
    for app in [&mut first, &mut second] {
        app.get("/api/search-snapshot")
            .await
            .unwrap()
            .assert_json_path("keys", json!([6, 4, 5]));
    }
    assert_eq!(original.attempts.load(Ordering::SeqCst), 1);
    assert_eq!(cached.attempts.load(Ordering::SeqCst), 1);
    assert_eq!(original.searches.lock().unwrap().len(), 2);
    assert_eq!(cached.searches.lock().unwrap().len(), 1);
}

async fn verify_index_commands(connection: Value) {
    let recording = Arc::new(Recording::default());
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|root, _| {
                let bytes = std::fs::read(root.join("search.json")).unwrap();
                Ok(serde_json::from_slice(&bytes).unwrap())
            })
            .with_services({
                let recording = recording.clone();
                move |services| {
                    services.search().extend("recording", move |_, _| {
                        let recording = recording.clone();
                        async move { Ok(RecordingEngine(recording)) }
                    });
                }
            })
    })
    .unwrap();
    let config = json!({
        "app":{"locale":"en","env":"testing"},
        "database":{"default":"search","connections":{"search":connection}},
        "search":{"engine":"recording","prefix":"site_"},
    });
    std::fs::write(
        app.app().base_path().join("search.json"),
        config.to_string(),
    )
    .unwrap();
    app.boot().await.unwrap();
    let db = app
        .app()
        .scope(async {
            let db = Db::connection(None).unwrap();
            db.get_schema_builder()
                .create("search_write_entries", |table| {
                    table.id();
                    table.string("title", 100);
                    table.boolean("visible");
                    table.string("memo", 80);
                })
                .await
                .unwrap();
            search::without_syncing(async || {
                for id in 1..=1202 {
                    create!(Entry {
                        id: id,
                        title: "imported",
                        visible: id != 501,
                        memo: format!("{id:04}"),
                    })
                    .await?;
                }
                Ok(())
            })
            .await
            .unwrap();
            db
        })
        .await;

    let list = app.artisan(["list", "--raw"]).await;
    list.assert_successful();
    for name in [
        "search:import",
        "search:flush",
        "search:index",
        "search:delete-index",
    ] {
        assert!(
            list.stdout
                .lines()
                .any(|line| line.split_whitespace().next() == Some(name)),
            "{name}"
        );
    }
    app.artisan(["search:index", "Entry"])
        .await
        .assert_successful();
    assert_eq!(*recording.synced_indexes.lock().unwrap(), ["site_entries"]);
    app.artisan(["search:index"]).await.assert_successful();
    let mut indexes = recording.synced_indexes.lock().unwrap().clone();
    indexes.sort_unstable();
    assert_eq!(
        indexes,
        [
            "site_all_entries",
            "site_archives",
            "site_entries",
            "site_entries",
            "site_labels",
            "site_vector_entries",
        ]
    );

    for operation in ["search:import", "search:flush", "search:index"] {
        let unknown = app.artisan([operation, "Missing"]).await;
        assert_ne!(unknown.status, 0);
        assert!(
            unknown.stderr.contains("Missing") && unknown.stderr.contains("Entry"),
            "{unknown:?}"
        );
    }
    recording.fail_once.store(true, Ordering::SeqCst);
    let failed = app.artisan(["search:import", "entries"]).await;
    assert_ne!(failed.status, 0);
    assert!(
        failed.stderr.contains("fixture engine unavailable"),
        "{failed:?}"
    );

    app.artisan(["search:import", "site_entries"])
        .await
        .assert_successful();
    assert_eq!(recording.changes(), 3);
    for id in 1..=1202 {
        assert_eq!(
            recording.fields("site_entries", id).is_some(),
            id != 501,
            "unexpected index membership for {id}",
        );
    }

    db.table("search_write_entries")
        .r#where("id", "=", 1_i64)
        .delete()
        .await
        .unwrap();
    app.artisan(["search:import", "Entry", "--fresh"])
        .await
        .assert_successful();
    assert!(recording.fields("site_entries", 1).is_none());
    assert!(recording.fields("site_entries", 502).is_some());
    app.artisan(["search:flush", "entries"])
        .await
        .assert_successful();
    assert!(recording.fields("site_entries", 502).is_none());

    app.artisan(["search:import", "Entry"])
        .await
        .assert_successful();
    app.artisan(["search:delete-index", "Entry"])
        .await
        .assert_successful();
    assert!(recording.fields("site_entries", 502).is_none());
    for name in ["retired_entries", "site_retired_entries"] {
        let deleted = app.artisan(["search:delete-index", name]).await;
        deleted.assert_successful();
        assert!(
            deleted.stdout.contains("`site_retired_entries`"),
            "{deleted:?}"
        );
    }
    db.get_schema_builder()
        .drop("search_write_entries")
        .await
        .unwrap();
}

#[tokio::test]
async fn index_commands_can_run_without_an_indexed_driver() {
    let mut app = TestApp::create(|builder| builder).unwrap();
    app.boot().await.unwrap();
    for engine in ["database", "discard"] {
        app.app()
            .config()
            .unwrap()
            .set("search.engine", json!(engine))
            .unwrap();
        for arguments in [
            vec!["search:import", "Entry", "--fresh"],
            vec!["search:flush", "Entry"],
            vec!["search:index"],
            vec!["search:delete-index", "retired_entries"],
        ] {
            let result = app.artisan(arguments).await;
            result.assert_successful();
            assert!(result.stdout.contains(engine), "{result:?}");
        }
    }
}

async fn queued_app(shared: Option<&std::path::Path>, inline: bool) -> (TestApp, Arc<Recording>) {
    let recording = Arc::new(Recording::default());
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|root, _| {
                Ok(
                    serde_json::from_slice(&std::fs::read(root.join("search.json")).unwrap())
                        .unwrap(),
                )
            })
            .with_services({
                let recording = recording.clone();
                move |services| {
                    services.search().extend("recording", move |_, definition| {
                        let recording = recording.clone();
                        async move {
                            assert_eq!(
                                definition.json_settings::<Value>()?["tag"],
                                "write-fixture"
                            );
                            assert!(definition.settings::<Arc<AtomicUsize>>().is_err());
                            Ok(RecordingEngine(recording))
                        }
                    });
                }
            })
    })
    .unwrap();
    let database = shared
        .map(|path| path.join("search.sqlite"))
        .unwrap_or_else(|| ":memory:".into());
    let cache = match shared {
        Some(path) => {
            json!({"default":"file","stores":{"file":{"driver":"file","path":path.join("cache")}}})
        }
        None => json!({"default":"array","stores":{"array":{"driver":"array"}}}),
    };
    let config = json!({
        "app":{"locale":"en","env":"testing"},
        "database":{"default":"search","connections":{"search":{"driver":"sqlite","database":database}}},
        "cache":cache,
        "queue":{"default":if inline {"sync"} else {"database"},"connections":{
            "sync":{"driver":"sync"},
            "database":{"driver":"database","connection":"search","table":"jobs","queue":"search","retry_after":90}
        },"failed":{"driver":"null"}},
        "search":{"engine":"recording","prefix":"site_","queue":true,
            "debounce_for":86400,"max_wait":86400,"engines":{"recording":{"tag":"write-fixture"}}}
    });
    std::fs::write(app.root().join("search.json"), config.to_string()).unwrap();
    app.boot().await.unwrap();
    (app, recording)
}

async fn create_search_tables(app: &TestApp) {
    app.app()
        .scope(async {
            let db = Db::connection(None).unwrap();
            let mut schema = db.get_schema_builder();
            schema
                .create("search_write_entries", |table| {
                    table.id();
                    table.string("title", 100);
                    table.boolean("visible");
                    table.string("memo", 80);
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
        })
        .await;
}

#[tokio::test]
async fn inline_search_waits_for_commit_and_skips_rollback() {
    let (app, recording) = queued_app(None, true).await;
    create_search_tables(&app).await;
    app.app()
        .scope(async {
            for id in [1, 2] {
                let result = Db::transaction(
                    |_| {
                        let recording = recording.clone();
                        Box::pin(async move {
                            add_entry(id, "inline", true).await?;
                            assert_eq!(recording.changes(), 0);
                            if id == 1 {
                                return Err(DatabaseError::InvalidQuery("rollback"));
                            }
                            Ok(())
                        })
                    },
                    1,
                )
                .await;
                if id == 1 {
                    assert!(matches!(
                        result,
                        Err(DatabaseError::InvalidQuery("rollback"))
                    ));
                    assert_eq!(recording.changes(), 0);
                } else {
                    result.unwrap();
                    assert_eq!(
                        recording.fields("site_entries", 2).unwrap()["title"],
                        "inline"
                    );
                }
            }
            assert_eq!(
                Db::connection(None)
                    .unwrap()
                    .table("jobs")
                    .count_column("*")
                    .await
                    .unwrap(),
                0
            );
        })
        .await;
}

#[tokio::test]
async fn search_worker_reloads_claims_across_processes() {
    const ROOT: &str = "TEST_SEARCH_WORKER_FIXTURE";
    if let Some(root) = std::env::var_os(ROOT) {
        let root = std::path::Path::new(&root);
        let (mut app, recording) = queued_app(Some(root), false).await;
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
        std::fs::write(
            root.join("result.json"),
            json!([recording.changes(), recording.fields("site_entries", 1)]).to_string(),
        )
        .unwrap();
        return;
    }
    let shared = tempfile::tempdir().unwrap();
    let root = shared.path();
    std::fs::File::create(root.join("search.sqlite")).unwrap();
    let (app, _) = queued_app(Some(root), false).await;
    create_search_tables(&app).await;
    let db = app
        .app()
        .scope(async {
            let mut entry = add_entry(1, "first", true).await.unwrap();
            entry.title = "second".into();
            entry.save().await.unwrap();
            let db = Db::connection(None).unwrap();
            assert_eq!(db.table("jobs").count_column("*").await.unwrap(), 2);
            assert_eq!(
                db.table("jobs")
                    .where_raw("available_at - created_at >= 86390", vec![])
                    .count_column("*")
                    .await
                    .unwrap(),
                2
            );
            db.unprepared("UPDATE jobs SET available_at = 0")
                .await
                .unwrap();
            db.unprepared("UPDATE search_write_entries SET title = 'latest'")
                .await
                .unwrap();
            db
        })
        .await;
    for expected in [0, 1] {
        let mut worker = tokio::process::Command::new(std::env::current_exe().unwrap());
        worker
            .args(["--exact", "search_worker_reloads_claims_across_processes"])
            .env(ROOT, root)
            .kill_on_drop(true);
        let result = tokio::time::timeout(Duration::from_secs(20), worker.output())
            .await
            .unwrap()
            .unwrap();
        assert!(result.status.success(), "{result:?}");
        let report: Value =
            serde_json::from_slice(&std::fs::read(root.join("result.json")).unwrap()).unwrap();
        assert_eq!(report[0], expected);
        if expected == 1 {
            assert_eq!(report[1]["title"], "latest");
        }
    }
    assert_eq!(db.table("jobs").count_column("*").await.unwrap(), 0);
}

#[tokio::test]
async fn search_worker_compares_uuid_values_and_retries_unreadable_claims() {
    use openrust::cache::{Cache, Value as Cached};

    let shared = tempfile::tempdir().unwrap();
    let root = shared.path();
    std::fs::File::create(root.join("search.sqlite")).unwrap();
    let (mut app, recording) = queued_app(Some(root), false).await;
    create_search_tables(&app).await;
    let db = app
        .app()
        .scope(async { Db::connection(None).unwrap() })
        .await;
    let worker = [
        "queue:work",
        "database",
        "--queue=search",
        "--once",
        "--sleep=0",
        "--memory=0",
    ];
    for (id, case, writes) in [
        (1, "compact", 1),
        (2, "invalid", 2),
        (3, "superseded", 2),
        (4, "expired", 3),
        (5, "unreadable", 4),
    ] {
        let key = app
            .app()
            .scope(async {
                add_entry(id, case, true).await.unwrap();
                let raw = db
                    .table("jobs")
                    .value::<String>("payload")
                    .await
                    .unwrap()
                    .unwrap();
                let payload: Value = serde_json::from_str(&raw).unwrap();
                let key = payload["data"]["debounce"].as_str().unwrap();
                let Cached::Json(mut claim) = Cache::get(key).await.unwrap().unwrap() else {
                    panic!("搜索同步记录必须是 JSON")
                };
                assert_eq!(claim["latest"], payload["uuid"]);
                match case {
                    "compact" => {
                        claim["latest"] = json!(
                            payload["uuid"]
                                .as_str()
                                .unwrap()
                                .replace('-', "")
                                .to_uppercase()
                        )
                    }
                    "invalid" => claim["latest"] = json!("invalid-id"),
                    "superseded" | "expired" => {
                        claim["latest"] = json!("00000000-0000-4000-8000-000000000001");
                        if case == "expired" {
                            claim["retention_seconds"] = json!(0);
                        }
                    }
                    "unreadable" => {}
                    _ => unreachable!(),
                }
                assert!(
                    Cache::put(key, &Cached::Json(claim), Duration::from_secs(600))
                        .await
                        .unwrap()
                );
                key.to_owned()
            })
            .await;
        let release = "UPDATE jobs SET available_at = 0";
        if case == "unreadable" {
            // 文件读取失败与可读取的非法标识不同。恢复原文件后由 Worker 重试。
            let digest = aws_lc_rs::digest::digest(&aws_lc_rs::digest::SHA256, key.as_bytes());
            let file = digest
                .as_ref()
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>();
            let path = root.join("cache/entries").join(format!("{file}.record"));
            let original = std::fs::read(&path).unwrap();
            std::fs::write(&path, b"invalid cache record").unwrap();
            app.app()
                .scope(async { assert!(Cache::get(&key).await.is_err()) })
                .await;
            db.unprepared(release).await.unwrap();
            app.artisan(worker).await.assert_successful();
            assert_eq!(recording.changes(), writes - 1);
            assert_eq!(db.table("jobs").count().await.unwrap(), 1);
            std::fs::write(path, original).unwrap();
        }
        db.unprepared(release).await.unwrap();
        app.artisan(worker).await.assert_successful();
        assert_eq!(recording.changes(), writes, "{case}");
        assert_eq!(
            recording.fields("site_entries", id).is_some(),
            case != "superseded"
        );
        assert_eq!(db.table("jobs").count().await.unwrap(), 0);
    }
}

#[test]
fn search_configuration_only_validates_the_selected_engine() {
    use openrust::config::{Environment, search::Search as SearchConfig};

    let invalid = [
        ("TYPESENSE_PORT", "65536"),
        ("MEILISEARCH_EMBEDDER", "existing"),
        ("MEILISEARCH_EMBEDDING_SOURCE", "huggingFace"),
        ("MEILISEARCH_EMBEDDING_MODEL", "local"),
    ];
    let defaults = SearchConfig::from_env(&Environment::from_iter(invalid)).unwrap();
    assert_eq!(defaults, SearchConfig::default());
    assert_eq!(
        defaults.into_value().unwrap(),
        json!({"engine":"database","prefix":"","queue":false})
    );
    for (driver, key) in [
        ("typesense", "TYPESENSE_PORT"),
        ("meilisearch", "MEILISEARCH_EMBEDDING_SOURCE"),
    ] {
        let env = Environment::from_iter(invalid.into_iter().chain([("SEARCH_ENGINE", driver)]));
        let error = SearchConfig::from_env(&env).unwrap_err();
        assert!(error.to_string().contains(key), "{error}");
    }
}

#[tokio::test]
async fn subsecond_search_deadline_survives_the_next_update_and_repeated_imports_coalesce() {
    use openrust::{config::search::Search as SearchConfig, time::Timestamp};

    let (mut app, recording) = queued_app(None, false).await;
    create_search_tables(&app).await;
    let db = app
        .app()
        .scope(async {
            let settings = app.app().config().unwrap();
            let windows = SearchConfig {
                debounce_for: Duration::from_millis(300).into(),
                max_wait: Duration::from_millis(500).into(),
                ..Default::default()
            }
            .into_value()
            .unwrap();
            for field in ["debounce_for", "max_wait"] {
                settings
                    .set(&format!("search.{field}"), windows[field].clone())
                    .unwrap();
            }
            let db = Db::connection(None).unwrap();
            app.app()
                .travel_to(Timestamp::new(2_000_000_000, 750_000_000).unwrap());
            let mut entry = add_entry(1, "initial", true).await.unwrap();
            for (id, nanos, name, replaceable) in [
                (2, 249_999_999, "before", true),
                (3, 250_000_000, "deadline", false),
                (4, 250_000_001, "next", true),
            ] {
                app.app()
                    .travel_to(Timestamp::new(2_000_000_001, nanos).unwrap());
                entry.title = name.into();
                entry.save().await.unwrap();
                let raw = db
                    .table("jobs")
                    .r#where("id", "=", id)
                    .value::<String>("payload")
                    .await
                    .unwrap()
                    .unwrap();
                let payload: Value = serde_json::from_str(&raw).unwrap();
                assert_eq!(
                    payload["data"]["debounce"].is_string(),
                    replaceable,
                    "{name}"
                );
            }
            db
        })
        .await;

    // 数据库队列按整秒领取，统一放行以单独核验任务的替代关系。
    db.unprepared("UPDATE jobs SET available_at = 0")
        .await
        .unwrap();
    let worker = [
        "queue:work",
        "database",
        "--queue=search",
        "--stop-when-empty",
        "--sleep=0",
        "--memory=0",
    ];
    app.artisan(worker).await.assert_successful();
    assert_eq!(db.table("jobs").count().await.unwrap(), 0);
    assert_eq!(recording.changes(), 2);
    assert_eq!(
        recording.fields("site_entries", 1).unwrap()["title"],
        "next"
    );

    for target in ["Entry", "site_entries"] {
        app.artisan(["search:import", target])
            .await
            .assert_successful();
    }
    assert_eq!(db.table("jobs").count().await.unwrap(), 2);
    app.artisan(worker).await.assert_successful();
    assert_eq!(db.table("jobs").count().await.unwrap(), 0);
    assert_eq!(recording.changes(), 3);
}

#[tokio::test]
async fn shorter_search_windows_keep_superseded_and_restored_claims_until_delivery() {
    use openrust::time::ToSpan;

    let (mut app, recording) = queued_app(None, false).await;
    create_search_tables(&app).await;
    let db = app
        .app()
        .scope(async {
            add_entry(1, "replaced", true).await.unwrap();
            let mut entry = add_entry(2, "stale", true).await.unwrap();
            entry.title = "restored".into();
            entry.save().await.unwrap();
            let db = Db::connection(None).unwrap();
            assert_eq!(db.table("jobs").count().await.unwrap(), 3);
            let config = app.app().config().unwrap();
            config.set("search.debounce_for", json!(1)).unwrap();
            config.set("search.max_wait", json!(1)).unwrap();
            search::sync(Entry::query().filter(Entry::id.eq(1_i64)))
                .await
                .unwrap();
            db.unprepared(
                "CREATE TRIGGER reject_search BEFORE INSERT ON jobs \
             BEGIN SELECT raise(abort, 'queue unavailable'); END",
            )
            .await
            .unwrap();
            let rejected = search::sync(Entry::query().filter(Entry::id.eq(2_i64))).await;
            db.unprepared("DROP TRIGGER reject_search").await.unwrap();
            assert!(rejected.is_err());
            assert_eq!(db.table("jobs").count().await.unwrap(), 4);
            db
        })
        .await;

    let args = [
        "queue:work",
        "database",
        "--queue=search",
        "--once",
        "--sleep=0",
        "--memory=0",
    ];
    app.artisan(args).await.assert_successful();
    assert_eq!(recording.changes(), 1);
    assert_eq!(
        recording.fields("site_entries", 1).unwrap()["title"],
        "replaced"
    );

    // 越过短窗口的五分钟保留期。两个旧任务应跳过，只有恢复的任务可写入。
    app.app().travel(1.hour());
    db.unprepared("UPDATE jobs SET available_at = 0")
        .await
        .unwrap();
    for remaining in [2, 1] {
        app.artisan(args).await.assert_successful();
        assert_eq!(recording.changes(), 1);
        assert_eq!(db.table("jobs").count().await.unwrap(), remaining);
    }
    app.artisan(args).await.assert_successful();
    assert_eq!(recording.changes(), 2);
    assert_eq!(
        recording.fields("site_entries", 2).unwrap()["title"],
        "restored"
    );
    assert_eq!(db.table("jobs").count().await.unwrap(), 0);
}

#[tokio::test]
async fn queued_search_models_are_reloaded_by_artisan_after_commit() {
    let (mut app, recording) = queued_app(None, false).await;
    create_search_tables(&app).await;
    let db = app
        .app()
        .scope(async {
            let db = Db::connection(None).unwrap();
            let rollback = Db::transaction(
                |_| {
                    Box::pin(async {
                        add_entry(1, "rollback", true).await?;
                        assert_eq!(
                            Db::connection(None)?
                                .table("jobs")
                                .count_column("*")
                                .await?,
                            0
                        );
                        Err::<(), _>(DatabaseError::InvalidQuery("rollback search job"))
                    })
                },
                1,
            )
            .await;
            assert!(rollback.is_err());
            assert_eq!(db.table("jobs").count_column("*").await.unwrap(), 0);
            Db::transaction(
                |_| {
                    Box::pin(async {
                        let mut entry = add_entry(2, "first", true).await?;
                        entry.title = "committed".into();
                        entry.save().await?;
                        assert_eq!(
                            Db::connection(None)?
                                .table("jobs")
                                .count_column("*")
                                .await?,
                            0
                        );
                        Ok(())
                    })
                },
                1,
            )
            .await
            .unwrap();
            assert_eq!(db.table("jobs").count_column("*").await.unwrap(), 2);
            db
        })
        .await;
    // 手动同步入队失败后，原有自动同步任务仍应持有最新记录。
    app.app()
        .scope(async {
            db.unprepared(
                "create trigger reject_search before insert on jobs \
                 begin select raise(abort, 'queue unavailable'); end",
            )
            .await
            .unwrap();
            let failed = Box::pin(search::sync(Entry::query().filter(Entry::id.eq(2_i64)))).await;
            db.unprepared("drop trigger reject_search").await.unwrap();
            assert!(failed.is_err());
            assert_eq!(db.table("jobs").count_column("*").await.unwrap(), 2);
        })
        .await;

    let args = [
        "queue:work",
        "database",
        "--queue=search",
        "--once",
        "--sleep=0",
        "--memory=0",
    ];
    assert_eq!(recording.changes(), 0);
    app.artisan(args).await.assert_successful();
    assert_eq!(db.table("jobs").count_column("*").await.unwrap(), 2);
    let release_jobs = || {
        db.table("jobs")
            .update(BTreeMap::from([("available_at".into(), 0_i64.into())]))
    };
    release_jobs().await.unwrap();
    app.artisan(args).await.assert_successful();
    assert_eq!(db.table("jobs").count_column("*").await.unwrap(), 1);
    assert_eq!(recording.changes(), 0, "过期派发不写索引");
    recording.fail_once.store(true, Ordering::SeqCst);
    app.artisan(args).await.assert_successful();
    assert_eq!(db.table("jobs").count_column("*").await.unwrap(), 1);
    assert_eq!(recording.changes(), 0);
    db.table("search_write_entries")
        .r#where("id", "=", 2_i64)
        .update(BTreeMap::from([("title".into(), "read again".into())]))
        .await
        .unwrap();
    release_jobs().await.unwrap();
    app.artisan(args).await.assert_successful();
    assert_eq!(
        recording.fields("site_entries", 2).unwrap()["title"],
        "read again"
    );
    assert_eq!(db.table("jobs").count_column("*").await.unwrap(), 0);

    app.app()
        .scope(async {
            Entry::query()
                .find(2)
                .await
                .unwrap()
                .unwrap()
                .delete()
                .await
                .unwrap();
        })
        .await;
    assert!(recording.fields("site_entries", 2).is_some());
    release_jobs().await.unwrap();
    app.artisan(args).await.assert_successful();
    assert!(recording.fields("site_entries", 2).is_none());

    app.app()
        .scope(async {
            search::without_syncing(async || {
                add_entry(3, "batch A", true).await?;
                add_entry(4, "batch B", true).await?;
                Ok(())
            })
            .await
            .unwrap();
            search::sync(Entry::query().filter(Entry::id.ge(3_i64)))
                .await
                .unwrap();
        })
        .await;
    assert_eq!(db.table("jobs").count_column("*").await.unwrap(), 1);
    app.artisan(args).await.assert_successful();
    assert_eq!(
        recording.fields("site_entries", 3).unwrap()["title"],
        "batch A"
    );
    assert_eq!(
        recording.fields("site_entries", 4).unwrap()["title"],
        "batch B"
    );
    assert_eq!(db.table("jobs").count_column("*").await.unwrap(), 0);

    app.app()
        .config()
        .unwrap()
        .set("search.max_wait", json!(0))
        .unwrap();
    app.app()
        .scope(async {
            let mut entry = add_entry(9, "waiting", true).await.unwrap();
            entry.title = "deadline".into();
            entry.save().await.unwrap();
            entry.title = "latest".into();
            entry.save().await.unwrap();
        })
        .await;
    let before = recording.changes();
    app.artisan(args).await.assert_successful();
    assert_eq!(recording.changes(), before);
    app.artisan(args).await.assert_successful();
    assert_eq!(
        recording.fields("site_entries", 9).unwrap()["title"],
        "latest"
    );
    assert_eq!(db.table("jobs").count_column("*").await.unwrap(), 1);
    app.artisan(args).await.assert_successful();
    assert_eq!(db.table("jobs").count_column("*").await.unwrap(), 0);

    let imported = app.artisan(["search:import", "Entry", "--fresh"]).await;
    imported.assert_successful();
    assert!(imported.stdout.contains("已排队导入"), "{imported:?}");
    assert!(recording.fields("site_entries", 9).is_none());
    assert_eq!(db.table("jobs").count_column("*").await.unwrap(), 1);
    app.artisan(args).await.assert_successful();
    assert!(recording.fields("site_entries", 9).is_some());
}

#[tokio::test]
async fn mysql_model_write_sync() {
    let Ok(url) = std::env::var("TEST_SEARCH_MYSQL_URL") else {
        assert!(std::env::var_os("REQUIRE_SEARCH_MYSQL").is_none());
        return;
    };
    let connection = json!({"driver":"mysql","url":url});
    Box::pin(verify_write_sync(connection.clone())).await;
    verify_index_commands(connection).await;
}

#[tokio::test]
async fn postgres_model_write_sync() {
    let Ok(url) = std::env::var("TEST_SEARCH_POSTGRES_URL") else {
        assert!(std::env::var_os("REQUIRE_SEARCH_POSTGRES").is_none());
        return;
    };
    let connection = json!({"driver":"pgsql","url":url});
    Box::pin(verify_write_sync(connection.clone())).await;
    verify_index_commands(connection).await;
}
