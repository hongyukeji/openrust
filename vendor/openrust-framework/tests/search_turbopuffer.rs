use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};

use axum::{
    Json as WireJson, Router as WireRouter,
    extract::State,
    http::{HeaderMap, Method, StatusCode, Uri},
};
use openrust::{
    contracts::foundation::Application as _,
    database::{Db, query::Vector},
    foundation::configuration::Routing,
    http::{HttpError, Json},
    model::{create, model},
    routing::Router,
    search::Searchable,
    testing::TestApp,
};
use serde_json::{Value, json};

#[model(table = "articles", searchable(index = "articles"))]
struct Article {
    id: i64,
    #[search]
    body: String,
    #[search(weight = 3)]
    title: String,
    #[search(filterable)]
    published: bool,
    #[search(filterable, sortable)]
    priority: i64,
}

impl Searchable for Article {}

#[model(
    table = "articles",
    searchable(index = "vectors", embedding(dimensions = 2))
)]
struct VectorArticle {
    id: i64,
    #[search]
    body: String,
    #[search(weight = 3)]
    title: String,
    #[search(filterable)]
    published: bool,
    priority: i64,
}

impl Searchable for VectorArticle {}

async fn ranked() -> Result<Json<Value>, HttpError> {
    let page = Article::search("rust web")
        .filter(Article::published.eq(true))
        .filter(Article::priority.ge(3_i64))
        .paginate(2)
        .await?;
    Ok(Json(
        json!({"ids": page.items().iter().map(|article| article.id).collect::<Vec<_>>(), "total":page.total()}),
    ))
}

fn application(base_url: &str, api_key: Option<&str>, embedding_model: Option<&str>) -> TestApp {
    let app = TestApp::create(|builder| {
        builder
            .with_config(|root, _| {
                let bytes = std::fs::read(root.join("search.json")).unwrap();
                Ok(serde_json::from_slice(&bytes).unwrap())
            })
            .with_route_files(Routing::default().api(|router: &mut Router| {
                router.get("/ranked", ranked);
                Ok(())
            }))
            .with_services(|services| {
                services.search().embed_with(|texts| async move {
                    Ok(texts.iter().map(|_| Vector::from(vec![1.0, 0.0])).collect())
                });
            })
    })
    .unwrap();
    let config = json!({
        "app":{"locale":"en","env":"testing"},
        "database":{"default":"sqlite","connections":{"sqlite":{"driver":"sqlite","database":":memory:"}}},
        "cache":{"default":"array","stores":{"array":{"driver":"array"}}},
        "search":{"engine":"Turbopuffer","prefix":"test.","engines":{"turbopuffer":{"base_url":base_url,"api_key":api_key,"embedding_model":embedding_model}}},
    });
    std::fs::write(
        app.app().base_path().join("search.json"),
        config.to_string(),
    )
    .unwrap();
    app
}

#[derive(Default)]
struct Fixture {
    exists: AtomicBool,
    requests: Mutex<Vec<(Method, Value)>>,
}

#[tokio::test]
async fn turbopuffer_vectors_use_ann_and_weighted_fusion_through_http() {
    let fixture = Arc::new(Fixture::default());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}/fixture/", listener.local_addr().unwrap());
    let routes = WireRouter::new()
        .route(
            "/fixture/v2/namespaces/{namespace}",
            axum::routing::any(namespace_api),
        )
        .route(
            "/fixture/v2/namespaces/{namespace}/query",
            axum::routing::post(namespace_api),
        )
        .with_state(fixture.clone());
    let service = tokio::spawn(async move { axum::serve(listener, routes).await.unwrap() });
    let mut app = application(&address, Some("fixture-key"), Some("fixture-model"));
    app.boot().await.unwrap();
    app.app()
        .scope(async {
            Db::connection(None)
                .unwrap()
                .get_schema_builder()
                .create("articles", |table| {
                    table.id();
                    table.string("body", 128);
                    table.string("title", 128);
                    table.boolean("published");
                    table.big_integer("priority");
                })
                .await
                .unwrap();
            openrust::search::without_syncing(async || {
                create!(Article {
                    id: 1_i64,
                    title: "",
                    body: "",
                    published: true,
                    priority: 3_i64
                })
                .await?;
                create!(Article {
                    id: 2_i64,
                    title: "Rust for web",
                    body: "Introduction",
                    published: true,
                    priority: 3_i64
                })
                .await?;
                Ok(())
            })
            .await
            .unwrap();
        })
        .await;
    app.artisan(["search:index", "VectorArticle"])
        .await
        .assert_successful();
    app.artisan(["search:import", "VectorArticle"])
        .await
        .assert_successful();
    app.app()
        .scope(async {
            let search = VectorArticle::search("journey")
                .semantic()
                .filter(VectorArticle::published.eq(true));
            assert_eq!(search.limit(1).keys().await.unwrap(), [2]);
            let mixed = VectorArticle::search("rust web")
                .hybrid()
                .weights(1.0, 2.0)
                .filter(VectorArticle::published.eq(true));
            let page = mixed.paginate(1).page(2).await.unwrap();
            assert_eq!(page.items()[0].id, 1);
            assert_eq!(page.total(), 10000);
            assert!(
                VectorArticle::search("journey")
                    .semantic()
                    .min_similarity(0.5)
                    .keys()
                    .await
                    .unwrap_err()
                    .to_string()
                    .contains("min_similarity")
            );
        })
        .await;
    app.artisan(["search:index", "Article"])
        .await
        .assert_successful();
    app.artisan(["search:import", "Article"])
        .await
        .assert_successful();
    app.app()
        .scope(async {
            assert_eq!(
                Article::search("journey").semantic().keys().await.unwrap(),
                [2, 1]
            );
        })
        .await;

    let requests = fixture.requests.lock().unwrap();
    assert_eq!(requests.len(), 8);
    let (_, schema) = &requests[0];
    assert_eq!(
        schema["schema"]["embedding"],
        json!({"type":"[2]f32","ann":true})
    );
    assert_eq!(schema["distance_metric"], "cosine_distance");
    assert!(schema["schema"].get("embedding_input").is_none());
    assert_eq!(
        requests[1].1["upsert_rows"][0]["embedding"],
        json!([0.0, 0.0])
    );
    assert_eq!(
        requests[1].1["upsert_rows"][1]["embedding"],
        json!([1.0, 0.0])
    );
    let filters = json!(["published", "Eq", true]);
    let nearest = json!(["embedding", "ANN", [1.0, 0.0]]);
    assert_eq!(
        requests[2].1,
        json!({"rank_by":nearest,"filters":filters,"limit":1})
    );
    assert_eq!(requests[3].1["queries"][0]["rank_by"][0], "Sum");
    assert_eq!(
        requests[3].1["queries"][1],
        json!({"rank_by":nearest,"filters":filters,"limit":2})
    );
    assert_eq!(
        requests[3].1["rerank_by"],
        json!(["RRF",{"weights":[1.0,2.0]}])
    );
    assert_eq!(
        requests[4].1,
        json!({"aggregate_by":{"count":["Count"]},"filters":filters})
    );
    assert_eq!(
        requests[5].1["schema"]["embedding_input"],
        json!({"type":"string","embed":"fixture-model","filterable":false})
    );
    assert_eq!(requests[6].1["upsert_rows"][0]["embedding_input"], " ");
    assert_eq!(
        requests[6].1["upsert_rows"][1]["embedding_input"],
        "Rust for web\n\nIntroduction"
    );
    assert_eq!(
        requests[7].1["rank_by"],
        json!(["embedding_input", "ANN", ["Embed", "journey"]])
    );
    service.abort();
}

async fn namespace_api(
    State(fixture): State<Arc<Fixture>>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    body: Option<WireJson<Value>>,
) -> (StatusCode, WireJson<Value>) {
    if headers
        .get("Authorization")
        .and_then(|key| key.to_str().ok())
        != Some("Bearer fixture-key")
    {
        return (
            StatusCode::UNAUTHORIZED,
            WireJson(json!({"error":"no access"})),
        );
    }
    let body = body.map_or(Value::Null, |body| body.0);
    fixture
        .requests
        .lock()
        .unwrap()
        .push((method.clone(), body.clone()));
    let not_found = || (StatusCode::NOT_FOUND, WireJson(json!({"error":"missing"})));
    let answer = if uri.path().ends_with("/query") {
        if !fixture.exists.load(Ordering::SeqCst) {
            return not_found();
        }
        if body["include_attributes"] == json!(["indexing"]) {
            return (StatusCode::ACCEPTED, WireJson(json!({"status":"indexing"})));
        }
        if body.get("aggregate_by").is_some() {
            json!({"aggregations":{"count":12000}})
        } else if body.get("queries").is_some() {
            json!({"results":[{"rows":[{"id":2,"$dist":3.0},{"id":1,"$dist":1.0}]}]})
        } else {
            json!({"rows":[{"id":2,"$dist":3.0},{"id":1,"$dist":1.0}]})
        }
    } else if method == Method::DELETE {
        if !fixture.exists.swap(false, Ordering::SeqCst) {
            return not_found();
        }
        json!({"status":"OK"})
    } else if method == Method::POST {
        if body.get("deletes").is_none() {
            fixture.exists.store(true, Ordering::SeqCst);
        }
        json!({"status":"OK"})
    } else {
        return not_found();
    };
    (StatusCode::OK, WireJson(answer))
}

#[tokio::test]
async fn turbopuffer_uses_http_namespace_requests_from_application_and_artisan() {
    let fixture = Arc::new(Fixture::default());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}/fixture/", listener.local_addr().unwrap());
    let routes = WireRouter::new()
        .route(
            "/fixture/v2/namespaces/test.articles",
            axum::routing::any(namespace_api),
        )
        .route(
            "/fixture/v2/namespaces/test.articles/query",
            axum::routing::post(namespace_api),
        )
        .with_state(fixture.clone());
    let service = tokio::spawn(async move { axum::serve(listener, routes).await.unwrap() });
    let missing = application(&address, None, None).boot().await.unwrap_err();
    assert!(missing.to_string().contains("TURBOPUFFER_API_KEY"));
    let mut app = application(&address, Some("fixture-key"), None);
    app.boot().await.unwrap();
    app.app()
        .scope(async {
            Db::connection(None)
                .unwrap()
                .get_schema_builder()
                .create("articles", |table| {
                    table.id();
                    table.string("body", 128);
                    table.string("title", 128);
                    table.boolean("published");
                    table.big_integer("priority");
                })
                .await
                .unwrap();
            assert_eq!(Article::search("rust").raw().await.unwrap(), Value::Null);
        })
        .await;
    app.artisan(["search:index", "Article"])
        .await
        .assert_successful();
    app.app()
        .scope(async {
            for id in 1..=2_i64 {
                create!(Article {
                    id: id,
                    title: "Rust for web",
                    body: "Introduction",
                    published: true,
                    priority: 3_i64
                })
                .await
                .unwrap();
            }
        })
        .await;

    app.get("/api/ranked")
        .await
        .unwrap()
        .assert_ok()
        .assert_exact_json(json!({"ids":[2,1], "total":10000}));
    let start = fixture.requests.lock().unwrap().len();
    app.app()
        .scope(async {
            assert_eq!(Article::search("rust web").keys().await.unwrap(), [2, 1]);
            assert!(
                Article::search("rust")
                    .order_by(Article::priority.asc())
                    .raw()
                    .await
                    .is_err()
            );
            assert!(
                Article::search("")
                    .order_by(Article::priority.asc())
                    .order_by(Article::id.asc())
                    .raw()
                    .await
                    .is_err()
            );
        })
        .await;
    assert_eq!(fixture.requests.lock().unwrap().len(), start + 1);
    app.app()
        .scope(async {
            let order = || Article::search(" ").order_by(Article::priority.desc());
            let page = order().paginate(5000).page(3).await.unwrap();
            assert_eq!(page.total(), 10000);
            assert!(page.items().is_empty());
            let raw = order()
                .options(json!({"include_attributes":["priority"]}))
                .raw()
                .await
                .unwrap();
            assert_eq!(raw["rows"][0]["$dist"], 3.0);
            let rebuilding = order()
                .options(json!({"include_attributes":["indexing"]}))
                .raw()
                .await
                .unwrap_err();
            assert!(rebuilding.to_string().contains("索引正在构建"));
            Article::query()
                .find(1)
                .await
                .unwrap()
                .unwrap()
                .delete()
                .await
                .unwrap();
        })
        .await;

    app.artisan(["search:import", "Article", "--fresh"])
        .await
        .assert_successful();
    app.artisan(["search:delete-index", "test.articles"])
        .await
        .assert_successful();
    let repeated = app.artisan(["search:delete-index", "articles"]).await;
    repeated.assert_successful();
    assert!(repeated.stdout.contains("不存在"));
    let denied = application(&address, Some("bad-key"), None)
        .artisan(["search:index", "Article"])
        .await;
    assert_ne!(denied.status, 0);
    assert!(denied.stderr.contains("401"), "{denied:?}");
    assert_ne!(
        app.artisan(["search:delete-index", "invalid/name"])
            .await
            .status,
        0
    );

    let requests = fixture.requests.lock().unwrap();
    let schema = json!({
        "id":"uint", "body":{"type":"string","full_text_search":true,"filterable":false},
        "title":{"type":"string","full_text_search":true,"filterable":false},
        "published":"bool", "priority":"int",
    });
    assert_eq!(
        requests[1],
        (
            Method::POST,
            json!({"create_namespace":true,"schema":schema})
        )
    );
    assert_eq!(
        requests[2].1,
        json!({"upsert_rows":[{"id":1,"title":"Rust for web","body":"Introduction","published":true,"priority":3}],"schema":schema})
    );
    let filters = json!(["And", [["published", "Eq", true], ["priority", "Gte", 3]]]);
    assert_eq!(
        requests[4].1,
        json!({
            "rank_by":["Sum",[
                ["Product",3,["Sum",[["title","BM25","rust web"],["title","BM25","web",{"last_as_prefix":true}]]]],
                ["Sum",[["body","BM25","rust web"],["body","BM25","web",{"last_as_prefix":true}]]]
            ]],"offset":0,"limit":2,"filters":filters
        })
    );
    assert_eq!(
        requests[5].1,
        json!({"aggregate_by":{"count":["Count"]},"filters":["And",[
            ["Or",[["title","ContainsAnyToken","rust web",{"last_as_prefix":true}],["body","ContainsAnyToken","rust web",{"last_as_prefix":true}]]],filters
        ]]})
    );
    assert_eq!(requests[7].1, json!({"aggregate_by":{"count":["Count"]}}));
    assert_eq!(requests[8].1["rank_by"], json!(["priority", "desc"]));
    assert_eq!(requests[10].1, json!({"deletes":[1]}));
    assert_eq!(requests[11].0, Method::DELETE);
    assert_eq!(requests[12].1["upsert_rows"][0]["id"], 2);
    assert_eq!(requests[13].0, Method::DELETE);
    assert_eq!(requests[14].0, Method::DELETE);
    assert_eq!(requests.len(), 15);
    service.abort();
}
