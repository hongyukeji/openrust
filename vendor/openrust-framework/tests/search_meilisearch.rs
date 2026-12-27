use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use axum::{
    Json as WireJson, Router as WireRouter,
    extract::{Request as WireRequest, State},
    routing::get,
};
use openrust::{
    contracts::{foundation::Application as _, http::Kernel as _},
    database::{Db, query::Vector},
    foundation::configuration::Routing,
    http::{HttpError, Json, RequestSecurity},
    model::{Model, create, model},
    routing::Router,
    search::{self, Searchable},
    testing::TestApp,
};
use serde_json::{Value, json};

#[model(table = "articles", searchable(index = "articles"))]
struct Article {
    id: i64,
    #[search]
    body: String,
    #[search(weight = 5)]
    title: String,
    #[search(filterable)]
    visible: bool,
    #[search(filterable)]
    review_score: Option<i64>,
    #[search(sortable)]
    priority: i64,
}

impl Searchable for Article {}

#[model(
    table = "vector_articles",
    searchable(index = "vector_articles", embedding(dimensions = 2))
)]
struct VectorArticle {
    id: i64,
    #[search]
    title: String,
}

impl Searchable for VectorArticle {}

async fn meaning_results() -> Result<Json<Vec<i64>>, HttpError> {
    let keys = VectorArticle::search("meaning")
        .semantic()
        .min_similarity(0.8)
        .keys()
        .await?;
    Ok(Json(keys))
}

async fn ranked_results() -> Result<Json<Vec<i64>>, HttpError> {
    let articles = Article::search("needle")
        .filter(Article::visible.eq(true))
        .get()
        .await?;
    Ok(Json(articles.iter().map(|article| article.id).collect()))
}

async fn review_results() -> Result<Json<[Vec<i64>; 2]>, HttpError> {
    let pending = Article::search("needle")
        .filter(Article::visible.eq(true))
        .filter(Article::review_score.is_null())
        .keys()
        .await?;
    let reviewed = Article::search("needle")
        .filter(Article::visible.eq(true))
        .filter(Article::review_score.is_not_null())
        .keys()
        .await?;
    Ok(Json([pending, reviewed]))
}

async fn native_meaning_results() -> Result<Json<Vec<i64>>, HttpError> {
    let keys = Article::search("meaning")
        .semantic()
        .min_similarity(0.8)
        .keys()
        .await?;
    Ok(Json(keys))
}

async fn password_help_results() -> Result<Json<Vec<i64>>, HttpError> {
    let page = Article::search("I forgot my account password")
        .semantic()
        .paginate(1)
        .await?;
    Ok(Json(
        page.items().iter().map(|article| article.id).collect(),
    ))
}

fn application(host: &str, key: &str, prefix: &str) -> TestApp {
    application_with_embedder(host, key, prefix, json!({}))
}

fn application_with_embedder(host: &str, key: &str, prefix: &str, settings: Value) -> TestApp {
    let app = TestApp::create(|builder| {
        builder
            .with_config(|root, _| {
                let bytes = std::fs::read(root.join("search.json")).unwrap();
                Ok(serde_json::from_slice(&bytes).unwrap())
            })
            .with_route_files(Routing::default().api(|router: &mut Router| {
                router.get("/ranked-articles", ranked_results);
                router.get("/review-results", review_results);
                router.get("/meaning", meaning_results);
                router.get("/native-meaning", native_meaning_results);
                router.get("/password-help", password_help_results);
                Ok(())
            }))
            .with_services(|services| {
                services.search().embed_with(|texts| async move {
                    Ok(texts
                        .iter()
                        .map(|text| {
                            Vector::from(match text.as_str() {
                                "wrong-dimension" => vec![1.0],
                                "nonfinite" => vec![f32::NAN, 1.0],
                                "other" => vec![0.0, 1.0],
                                _ => vec![1.0, 0.0],
                            })
                        })
                        .collect())
                });
            })
    })
    .unwrap();
    let mut config = json!({
        "app":{"env":"testing","locale":"en"},
        "database":{"default":"sqlite","connections":{"sqlite":{"driver":"sqlite","database":":memory:"}}},
        "cache":{"default":"array","stores":{"array":{"driver":"array"}}},
        "queue":{"default":"database","connections":{"database":{"driver":"database","connection":"sqlite","table":"jobs","queue":"search","retry_after":90}},"failed":{"driver":"null"}},
        "search":{"engine":"Meilisearch","prefix":prefix,"engines":{"meilisearch":{"host":host,"key":key}}},
    });
    config["search"]["engines"]["meilisearch"]
        .as_object_mut()
        .unwrap()
        .extend(settings.as_object().unwrap().clone());
    std::fs::write(
        app.app().base_path().join("search.json"),
        config.to_string(),
    )
    .unwrap();
    app
}

async fn wait_for_idle(client: &reqwest::Client, host: &str, key: &str, index: &str) {
    tokio::time::timeout(Duration::from_secs(20), async {
        loop {
            let response: Value = client
                .get(format!("{host}/tasks"))
                .query(&[
                    ("indexUids", index),
                    ("statuses", "enqueued,processing,failed,canceled"),
                ])
                .bearer_auth(key)
                .send()
                .await
                .unwrap()
                .error_for_status()
                .unwrap()
                .json()
                .await
                .unwrap();
            let tasks = response["results"].as_array().unwrap();
            for task in tasks {
                assert!(
                    !matches!(task["status"].as_str(), Some("failed" | "canceled")),
                    "{task}"
                );
            }
            if tasks.is_empty() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
    })
    .await
    .unwrap();
}

async fn create_article(
    id: i64,
    title: &str,
    body: &str,
    visible: bool,
) -> openrust::database::DatabaseResult<Article> {
    create!(Article {
        id: id,
        title: title,
        body: body,
        visible: visible,
        review_score: (id == 2).then_some(3_i64),
        priority: 3_i64
    })
    .await
}

async fn create_articles_table() {
    Db::connection(None)
        .unwrap()
        .get_schema_builder()
        .create("articles", |table| {
            table.id();
            table.string("title", 128);
            table.string("body", 128);
            table.boolean("visible");
            table.integer("review_score").nullable();
            table.integer("priority");
        })
        .await
        .unwrap();
}

#[tokio::test]
async fn native_meilisearch_handles_artisan_http_and_worker_consumers() {
    let Ok(host) = std::env::var("TEST_MEILISEARCH_URL") else {
        assert!(std::env::var_os("REQUIRE_MEILISEARCH").is_none());
        return;
    };
    let key = std::env::var("TEST_MEILISEARCH_KEY").unwrap();
    let epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let prefix = format!("fixture_{}_{epoch}_", std::process::id());
    let index = format!("{prefix}articles");
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(10))
        .build()
        .unwrap();
    let mut app = application(&format!("{host}/"), &key, &prefix);
    app.boot().await.unwrap();
    app.app()
        .scope(async {
            create_articles_table().await;
            let mut schema = Db::connection(None).unwrap().get_schema_builder();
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
            assert_eq!(Article::search("needle").raw().await.unwrap(), Value::Null);
            search::without_syncing(async || {
                create_article(1, "needle", "straw", true).await?;
                create_article(2, "straw", "needle", true).await?;
                create_article(3, "needle", "straw", false).await?;
                Ok(())
            })
            .await
            .unwrap();
        })
        .await;

    for args in [["search:index", "Article"], ["search:index", &index]] {
        app.artisan(args).await.assert_successful();
    }
    let settings: Value = client
        .get(format!("{host}/indexes/{index}/settings"))
        .bearer_auth(&key)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(settings["searchableAttributes"], json!(["title", "body"]));
    assert_eq!(
        settings["filterableAttributes"],
        json!(["id", "visible", "review_score"])
    );
    assert_eq!(settings["sortableAttributes"], json!(["id", "priority"]));
    assert_eq!(settings["rankingRules"][0], "sort");

    app.artisan(["search:import", "Article"])
        .await
        .assert_successful();
    wait_for_idle(&client, &host, &key, &index).await;
    app.get("/api/ranked-articles")
        .await
        .unwrap()
        .assert_ok()
        .assert_exact_json(json!([1, 2]));
    app.get("/api/review-results")
        .await
        .unwrap()
        .assert_ok()
        .assert_exact_json(json!([[1], [2]]));
    app.app()
        .scope(async {
            let sorted = Article::search("needle")
                .filter(Article::visible.eq(true))
                .order_by(Article::priority.asc());
            assert_eq!(sorted.keys().await.unwrap(), [2, 1]);
            let page = sorted.paginate(1).page(2).await.unwrap();
            assert_eq!(page.total(), 2);
            let document = sorted
                .options(json!({"attributesToRetrieve":["id","title"]}))
                .raw()
                .await
                .unwrap();
            assert_eq!(document["hits"][0]["title"], "straw");
            assert!(
                Article::search("needle")
                    .options(json!({"sort":["unknown:asc"]}))
                    .raw()
                    .await
                    .is_err()
            );

            let mut old = Article::query().find(1).await.unwrap().unwrap();
            old.title = "straw".into();
            old.save().await.unwrap();
            Article::query()
                .find(2)
                .await
                .unwrap()
                .unwrap()
                .delete()
                .await
                .unwrap();
        })
        .await;
    wait_for_idle(&client, &host, &key, &index).await;
    app.get("/api/ranked-articles")
        .await
        .unwrap()
        .assert_ok()
        .assert_exact_json(json!([]));

    app.app()
        .config()
        .unwrap()
        .set("search.queue", json!(true))
        .unwrap();
    app.artisan(["search:import", "Article", "--fresh"])
        .await
        .assert_successful();
    wait_for_idle(&client, &host, &key, &index).await;
    app.app()
        .scope(async {
            assert!(Article::search("").get().await.unwrap().is_empty());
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
    wait_for_idle(&client, &host, &key, &index).await;
    app.app()
        .scope(async {
            assert_eq!(Article::search("").keys().await.unwrap().len(), 2);
        })
        .await;

    app.artisan(["search:flush", "articles"])
        .await
        .assert_successful();
    wait_for_idle(&client, &host, &key, &index).await;
    app.app()
        .scope(async {
            assert!(Article::search("").keys().await.unwrap().is_empty());
        })
        .await;
    app.artisan(["search:delete-index", &index])
        .await
        .assert_successful();
    wait_for_idle(&client, &host, &key, &index).await;
    let repeated = app.artisan(["search:delete-index", "articles"]).await;
    repeated.assert_successful();
    assert!(repeated.stdout.contains("不存在"));

    let mut unauthorized = application(&host, "invalid-api-key", &prefix);
    let denied = unauthorized.artisan(["search:index", "Article"]).await;
    assert_ne!(denied.status, 0);
    assert!(denied.stderr.contains("403"), "{denied:?}");
}

#[tokio::test]
async fn native_meilisearch_imports_and_queries_application_vectors() {
    let Ok(host) = std::env::var("TEST_MEILISEARCH_URL") else {
        assert!(std::env::var_os("REQUIRE_MEILISEARCH").is_none());
        return;
    };
    let key = std::env::var("TEST_MEILISEARCH_KEY").unwrap();
    let prefix = format!("semantic_{}_", std::process::id());
    let index = format!("{prefix}vector_articles");
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(10))
        .build()
        .unwrap();
    let mut app = application(&host, &key, &prefix);
    app.boot().await.unwrap();
    app.app()
        .scope(async {
            Db::connection(None)
                .unwrap()
                .get_schema_builder()
                .create("vector_articles", |table| {
                    table.id();
                    table.string("title", 100);
                })
                .await
                .unwrap();
            search::without_syncing(async || {
                create!(VectorArticle {
                    id: 1_i64,
                    title: "relevant"
                })
                .await?;
                create!(VectorArticle {
                    id: 2_i64,
                    title: "other"
                })
                .await?;
                create!(VectorArticle {
                    id: 3_i64,
                    title: ""
                })
                .await?;
                Ok(())
            })
            .await
            .unwrap();
        })
        .await;

    for _ in 0..2 {
        app.artisan(["search:index", "VectorArticle"])
            .await
            .assert_successful();
    }
    app.artisan(["search:import", "VectorArticle", "--fresh"])
        .await
        .assert_successful();
    wait_for_idle(&client, &host, &key, &index).await;
    app.get("/api/meaning")
        .await
        .unwrap()
        .assert_ok()
        .assert_exact_json(json!([1]));
    app.app()
        .scope(async {
            let query = VectorArticle::search("relevant")
                .hybrid()
                .weights(1.0, 2.0)
                .min_similarity(0.8);
            let page = query.paginate(1).await.unwrap();
            assert_eq!(page.items()[0].id, 1);
            for terms in ["wrong-dimension", "nonfinite"] {
                let error = VectorArticle::search(terms)
                    .semantic()
                    .keys()
                    .await
                    .unwrap_err();
                assert!(error.to_string().contains("2 维有限向量"), "{error}");
            }
            assert!(
                VectorArticle::search("meaning")
                    .semantic()
                    .order_by(VectorArticle::id.asc())
                    .raw()
                    .await
                    .is_err()
            );
            assert!(
                VectorArticle::search("meaning")
                    .hybrid()
                    .weights(0.0, 1.0)
                    .keys()
                    .await
                    .is_err()
            );
            assert!(
                VectorArticle::search("meaning")
                    .min_similarity(0.5)
                    .keys()
                    .await
                    .is_err()
            );
            let mut article = VectorArticle::query().find(1).await.unwrap().unwrap();
            article.title.clear();
            article.save().await.unwrap();
        })
        .await;
    wait_for_idle(&client, &host, &key, &index).await;
    app.get("/api/meaning")
        .await
        .unwrap()
        .assert_ok()
        .assert_exact_json(json!([]));
    app.artisan(["search:delete-index", "VectorArticle"])
        .await
        .assert_successful();
    wait_for_idle(&client, &host, &key, &index).await;
}

#[tokio::test]
async fn native_meilisearch_queries_a_named_rest_embedder() {
    let Ok(host) = std::env::var("TEST_MEILISEARCH_URL") else {
        assert!(std::env::var_os("REQUIRE_MEILISEARCH").is_none());
        return;
    };
    let key = std::env::var("TEST_MEILISEARCH_KEY").unwrap();
    let prefix = format!("native_semantic_{}_", std::process::id());
    let index = format!("{prefix}articles");
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let calls = Arc::new(AtomicUsize::new(0));
    let routes = WireRouter::new()
        .route(
            "/embed",
            axum::routing::post(
                |State(calls): State<Arc<AtomicUsize>>, WireJson(input): WireJson<Value>| async move {
                    let text = input["input"].as_str().unwrap();
                    if text == "meaning" {
                        calls.fetch_add(1, Ordering::Relaxed);
                    }
                    let vector = if text.contains("unrelated") {
                        [0.0, 1.0]
                    } else {
                        [1.0, 0.0]
                    };
                    WireJson(json!({"embedding":vector}))
                },
            ),
        )
        .with_state(calls.clone());
    let service = tokio::spawn(async move { axum::serve(listener, routes).await.unwrap() });
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(10))
        .build()
        .unwrap();
    let mut app = application_with_embedder(&host, &key, &prefix, json!({"embedder":"fixture"}));
    app.boot().await.unwrap();
    app.app()
        .scope(async {
            create_articles_table().await;
            search::without_syncing(async || {
                create_article(1, "relevant", "straw", true).await?;
                create_article(2, "unrelated", "needle", true).await?;
                Ok(())
            })
            .await
            .unwrap();
        })
        .await;
    app.artisan(["search:index", "Article"])
        .await
        .assert_successful();
    let settings_url = format!("{host}/indexes/{index}/settings");
    client
        .patch(&settings_url)
        .bearer_auth(&key)
        .json(&json!({"embedders":{
            "application":{"source":"userProvided","dimensions":2},
            "fixture":{
                "source":"rest", "url":format!("http://{address}/embed"), "dimensions":2,
                "request":{"input":"{{text}}"}, "response":{"embedding":"{{embedding}}"},
                "documentTemplate":"{{doc.title}}"
            }
        }}))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();
    wait_for_idle(&client, &host, &key, &index).await;
    app.artisan(["search:index", "Article"])
        .await
        .assert_successful();
    let settings: Value = client
        .get(settings_url)
        .bearer_auth(&key)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(settings["embedders"].get("application").is_none());
    assert_eq!(settings["embedders"]["fixture"]["source"], "rest");
    app.artisan(["search:import", "Article"])
        .await
        .assert_successful();
    wait_for_idle(&client, &host, &key, &index).await;
    app.get("/api/native-meaning")
        .await
        .unwrap()
        .assert_ok()
        .assert_exact_json(json!([1]));
    assert!(calls.load(Ordering::Relaxed) > 0);
    app.app()
        .scope(async {
            let page = Article::search("meaning")
                .hybrid()
                .weights(1.0, 2.0)
                .paginate(1)
                .await
                .unwrap();
            assert_eq!(page.items()[0].id, 1);
        })
        .await;
    app.artisan(["search:delete-index", "Article"])
        .await
        .assert_successful();
    service.abort();
}

#[tokio::test]
#[ignore = "需要独立 Meilisearch 实例及已缓存的 Hugging Face 模型"]
async fn managed_hugging_face_embeds_documents_and_ranks_http_results() {
    const MODEL: &str = "sentence-transformers/all-MiniLM-L6-v2";

    let host = std::env::var("TEST_MEILISEARCH_URL").expect("需要配置 TEST_MEILISEARCH_URL");
    let key = std::env::var("TEST_MEILISEARCH_KEY").expect("需要配置 TEST_MEILISEARCH_KEY");
    let epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let prefix = format!("fixture_hf_{}_{epoch}_", std::process::id());
    let index = format!("{prefix}articles");
    let index_url = format!("{host}/indexes/{index}");
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(10))
        .build()
        .unwrap();
    let mut app = application_with_embedder(
        &host,
        &key,
        &prefix,
        json!({"embedding_source":"huggingFace","embedding_model":MODEL}),
    );
    app.boot().await.unwrap();
    app.app()
        .scope(async {
            create_articles_table().await;
            search::without_syncing(async || {
                create_article(
                    1,
                    "Recover access to your account",
                    "Reset your credentials",
                    true,
                )
                .await?;
                create_article(
                    2,
                    "Grow spring vegetables",
                    "Plant seeds in rich soil",
                    true,
                )
                .await?;
                Ok(())
            })
            .await
            .unwrap();
        })
        .await;

    app.artisan(["search:index", "Article"])
        .await
        .assert_successful();
    let settings: Value = client
        .get(format!("{index_url}/settings"))
        .bearer_auth(&key)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    let embedder = &settings["embedders"]["application"];
    assert_eq!(embedder["source"], "huggingFace");
    assert_eq!(embedder["model"], MODEL);

    app.artisan(["search:import", "Article"])
        .await
        .assert_successful();
    wait_for_idle(&client, &host, &key, &index).await;
    let mut vectors = Vec::new();
    for id in [1, 2] {
        let document: Value = client
            .get(format!("{index_url}/documents/{id}"))
            .query(&[("retrieveVectors", true)])
            .bearer_auth(&key)
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .json()
            .await
            .unwrap();
        let embedder = &document["_vectors"]["application"];
        assert_eq!(embedder["regenerate"], true);
        let [vector] = embedder["embeddings"].as_array().unwrap().as_slice() else {
            panic!("每条文档应有一个模型向量");
        };
        let values: Vec<f64> = serde_json::from_value(vector.clone()).unwrap();
        assert_eq!(values.len(), 384);
        assert!(values.iter().any(|value| *value != 0.0));
        vectors.push(values);
    }
    assert_ne!(vectors[0], vectors[1]);

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let mut kernel = app.http_kernel();
    kernel.bootstrap().await.unwrap();
    let kernel = Arc::new(kernel);
    let routes = WireRouter::new().fallback(move |mut request: WireRequest| {
        request.extensions_mut().insert(RequestSecurity(false));
        kernel.clone().handle_transport(request)
    });
    let server = tokio::spawn(async move { axum::serve(listener, routes).await.unwrap() });
    let results: Vec<i64> = client
        .get(format!("http://{address}/api/password-help"))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(results, [1]);
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
    app.artisan(["search:delete-index", "Article"])
        .await
        .assert_successful();
    wait_for_idle(&client, &host, &key, &index).await;
    assert_eq!(
        client
            .get(index_url)
            .bearer_auth(&key)
            .send()
            .await
            .unwrap()
            .status(),
        reqwest::StatusCode::NOT_FOUND,
    );
}

#[tokio::test]
async fn meilisearch_artisan_manages_only_its_own_embedder() {
    for (settings, message) in [
        (
            json!({"embedder":"fixture","embedding_source":"openAi"}),
            "只能设置一个",
        ),
        (
            json!({"embedding_source":"unknown"}),
            "仅支持 huggingFace 或 openAi",
        ),
        (
            json!({"embedding_source":"huggingFace"}),
            "MEILISEARCH_EMBEDDING_MODEL",
        ),
        (
            json!({"embedding_source":"openAi","embedding_model":"text-embedding-3-small"}),
            "MEILISEARCH_EMBEDDING_API_KEY",
        ),
    ] {
        let error = application_with_embedder("http://localhost:7700", "", "", settings)
            .boot()
            .await
            .unwrap_err();
        assert!(error.to_string().contains(message), "{error}");
    }

    let current = Arc::new(Mutex::new(
        json!({"embedders":{"fixture":{"source":"rest"}}}),
    ));
    let patches = Arc::new(Mutex::new(Vec::<Value>::new()));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let routes = WireRouter::new()
        .route("/indexes/articles", get(|| async { WireJson(json!({})) }))
        .route(
            "/indexes/articles/settings",
            get({
                let current = current.clone();
                move || async move { WireJson(current.lock().unwrap().clone()) }
            })
            .patch({
                let current = current.clone();
                let patches = patches.clone();
                move |WireJson(input): WireJson<Value>| async move {
                    if let Some(changes) = input["embedders"].as_object() {
                        let mut current = current.lock().unwrap();
                        let embedders = current["embedders"].as_object_mut().unwrap();
                        for (name, settings) in changes {
                            if settings.is_null() {
                                embedders.remove(name);
                            } else {
                                let mut settings = settings.clone();
                                if settings.get("apiKey").is_some() {
                                    settings["apiKey"] = json!("masked");
                                }
                                embedders.insert(name.clone(), settings);
                            }
                        }
                    }
                    patches.lock().unwrap().push(input);
                    WireJson(json!({"taskUid":1}))
                }
            }),
        )
        .route(
            "/tasks/1",
            get(|| async { WireJson(json!({"status":"succeeded"})) }),
        );
    let service = tokio::spawn(async move { axum::serve(listener, routes).await.unwrap() });
    let mut app = application_with_embedder(
        &address,
        "",
        "",
        json!({
            "embedding_source":"openAi","embedding_model":"text-embedding-3-small",
            "embedding_api_key":"fixture-provider-key"
        }),
    );
    for _ in 0..2 {
        app.artisan(["search:index", "Article"])
            .await
            .assert_successful();
    }
    let mut named = application_with_embedder(&address, "", "", json!({"embedder":"application"}));
    named
        .artisan(["search:index", "Article"])
        .await
        .assert_successful();
    let mut unconfigured = application(&address, "", "");
    unconfigured
        .artisan(["search:index", "Article"])
        .await
        .assert_successful();
    let patches = patches.lock().unwrap();
    assert_eq!(patches.len(), 4);
    assert_eq!(
        patches[0]["embedders"],
        json!({"application":{
            "source":"openAi","model":"text-embedding-3-small",
            "documentTemplate":"{{doc.body}}\n\n{{doc.title}}","apiKey":"fixture-provider-key"
        }})
    );
    assert!(patches[1].get("embedders").is_none());
    assert!(patches[2].get("embedders").is_none());
    assert_eq!(patches[3]["embedders"], json!({"application":null}));
    assert_eq!(
        current.lock().unwrap()["embedders"],
        json!({"fixture":{"source":"rest"}})
    );
    service.abort();
}
