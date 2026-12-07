use std::time::{SystemTime, UNIX_EPOCH};

use openrust::{
    contracts::foundation::Application as _,
    database::{Db, query::Vector},
    foundation::configuration::Routing,
    http::{HttpError, Json},
    model::{Model, create, model},
    routing::Router,
    search::{self, Searchable},
    testing::TestApp,
};
use serde_json::{Value, json};

#[model(table = "listings", searchable(index = "listings"))]
struct Listing {
    #[key]
    code: String,
    #[search]
    description: String,
    #[search(weight = 5)]
    title: String,
    #[search(filterable)]
    category: String,
    #[search(filterable, sortable)]
    priority: i64,
    #[search]
    label: Option<String>,
}

impl Searchable for Listing {}

#[model(table = "vector_listings", searchable(embedding(dimensions = 2)))]
struct VectorListing {
    id: i64,
    #[search]
    title: String,
}

impl Searchable for VectorListing {}

async fn nearest() -> Result<Json<Vec<i64>>, HttpError> {
    Ok(Json(
        VectorListing::search("journey")
            .semantic()
            .min_similarity(0.9)
            .keys()
            .await?,
    ))
}

async fn ranked() -> Result<Json<Vec<String>>, HttpError> {
    let listings = Listing::search("needle")
        .filter(Listing::category.eq("tools, hardware"))
        .get()
        .await?;
    Ok(Json(
        listings.into_iter().map(|listing| listing.code).collect(),
    ))
}

fn application(
    port: u16,
    api_key: Option<&str>,
    prefix: &str,
    embedding_model: Option<&str>,
) -> TestApp {
    let app = TestApp::create(|builder| {
        builder
            .with_config(|root, _| {
                let bytes = std::fs::read(root.join("search.json")).unwrap();
                Ok(serde_json::from_slice(&bytes).unwrap())
            })
            .with_routing(Routing::default().api(|router: &mut Router| {
                router.get("/ranked-listings", ranked)?;
                router.get("/nearest-listings", nearest)?;
                Ok(())
            }))
            .with_services(|services| {
                services.search().embed_with(|texts| async move {
                    Ok(texts
                        .iter()
                        .map(|text| {
                            Vector::from(match text.as_str() {
                                "journey" | "travel" => vec![1.0, 0.0],
                                _ => vec![0.0, 1.0],
                            })
                        })
                        .collect())
                });
            })
    })
    .unwrap();
    let config = json!({
        "app":{"locale":"en","env":"testing"},
        "database":{"default":"sqlite","connections":{"sqlite":{"driver":"sqlite","database":":memory:"}}},
        "cache":{"default":"array","stores":{"array":{"driver":"array"}}},
        "search":{"engine":"Typesense","prefix":prefix,"engines":{"typesense":{"host":"127.0.0.1","port":port,"api_key":api_key,"embedding_model":embedding_model}}},
    });
    std::fs::write(
        app.app().base_path().join("search.json"),
        config.to_string(),
    )
    .unwrap();
    app
}

#[tokio::test]
async fn selecting_typesense_requires_a_nonempty_key() {
    for key in [None, Some("")] {
        let error = application(8108, key, "", None).boot().await.unwrap_err();
        assert!(error.to_string().contains("TYPESENSE_API_KEY"), "{error}");
    }
}

#[tokio::test]
async fn typesense_indexes_and_searches_application_vectors() {
    let Ok(port) = std::env::var("TEST_TYPESENSE_PORT") else {
        assert!(std::env::var_os("REQUIRE_TYPESENSE").is_none());
        return;
    };
    let port = port.parse().unwrap();
    let key = std::env::var("TEST_TYPESENSE_KEY").unwrap();
    let prefix = format!("vectors_{}_", std::process::id());
    let mut app = application(port, Some(&key), &prefix, None);
    app.boot().await.unwrap();
    app.app()
        .scope(async {
            Db::connection(None)
                .unwrap()
                .get_schema_builder()
                .create("vector_listings", |table| {
                    table.id();
                    table.string("title", 100);
                })
                .await
                .unwrap();
            assert!(
                VectorListing::search("journey")
                    .semantic()
                    .keys()
                    .await
                    .unwrap()
                    .is_empty()
            );
            search::without_syncing(async || {
                create!(VectorListing {
                    id: 1_i64,
                    title: "travel"
                })
                .await?;
                create!(VectorListing {
                    id: 2_i64,
                    title: "plumbing"
                })
                .await?;
                create!(VectorListing {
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
    app.artisan(["search:index", "VectorListing"])
        .await
        .assert_successful();
    app.artisan(["search:import", "VectorListing"])
        .await
        .assert_successful();
    app.get("/api/nearest-listings")
        .await
        .unwrap()
        .assert_ok()
        .assert_exact_json(&json!([1]));
    app.app()
        .scope(async {
            let hybrid = VectorListing::search("travel")
                .hybrid()
                .weights(1.0, 2.0)
                .min_similarity(0.9);
            let page = hybrid.paginate(1).await.unwrap();
            assert_eq!(page.items()[0].id, 1);
            assert!(hybrid.raw().await.unwrap()["hits"].is_array());
            assert!(
                VectorListing::search("journey")
                    .semantic()
                    .options(json!({"vector_query":"invalid"}))
                    .raw()
                    .await
                    .unwrap_err()
                    .to_string()
                    .contains("查询失败")
            );
            let mut listing = VectorListing::query().find(1).await.unwrap().unwrap();
            listing.title.clear();
            listing.save().await.unwrap();
            assert!(
                VectorListing::search("journey")
                    .semantic()
                    .min_similarity(0.9)
                    .keys()
                    .await
                    .unwrap()
                    .is_empty()
            );
            assert!(VectorListing::search("").keys().await.unwrap().contains(&1));
        })
        .await;
    app.artisan(["search:delete-index", "VectorListing"])
        .await
        .assert_successful();
}

#[tokio::test]
async fn typesense_searches_engine_generated_vectors() {
    let Ok(model) = std::env::var("TEST_TYPESENSE_EMBEDDING_MODEL") else {
        return;
    };
    let port = std::env::var("TEST_TYPESENSE_PORT")
        .unwrap()
        .parse()
        .unwrap();
    let key = std::env::var("TEST_TYPESENSE_KEY").unwrap();
    let prefix = format!("embedded_{}_", std::process::id());
    let mut app = application(port, Some(&key), &prefix, Some(&model));
    app.boot().await.unwrap();
    app.app()
        .scope(async {
            Db::connection(None)
                .unwrap()
                .get_schema_builder()
                .create("listings", |table| {
                    table.string("code", 32).primary();
                    table.string("title", 100);
                    table.string("description", 100);
                    table.string("category", 100);
                    table.big_integer("priority");
                    table.string("label", 100).nullable();
                })
                .await
                .unwrap();
            search::without_syncing(async || {
                create!(Listing {
                    code: "rail",
                    title: "Train travel",
                    description: "Railway vacations",
                    category: "travel",
                    priority: 1_i64
                })
                .await?;
                create!(Listing {
                    code: "faucet",
                    title: "Sink plumbing",
                    description: "Repair a leaking kitchen faucet",
                    category: "home",
                    priority: 2_i64
                })
                .await?;
                Ok(())
            })
            .await
            .unwrap();
        })
        .await;
    app.artisan(["search:index", "Listing"])
        .await
        .assert_successful();
    app.artisan(["search:import", "Listing"])
        .await
        .assert_successful();
    app.app()
        .scope(async {
            assert_eq!(
                Listing::search("railway holiday")
                    .semantic()
                    .first()
                    .await
                    .unwrap()
                    .unwrap()
                    .code,
                "rail"
            );
            assert_eq!(
                Listing::search("train trip")
                    .hybrid()
                    .weights(1.0, 2.0)
                    .first()
                    .await
                    .unwrap()
                    .unwrap()
                    .code,
                "rail"
            );
        })
        .await;
    app.artisan(["search:delete-index", "Listing"])
        .await
        .assert_successful();
}

#[tokio::test]
async fn typesense_searches_real_collections_through_artisan_and_http() {
    let Ok(port) = std::env::var("TEST_TYPESENSE_PORT") else {
        assert!(std::env::var_os("REQUIRE_TYPESENSE").is_none());
        return;
    };
    let port = port.parse().unwrap();
    let key = std::env::var("TEST_TYPESENSE_KEY").unwrap();
    let epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let prefix = format!("fixture_{}_{epoch}_", std::process::id());
    let name = format!("{prefix}listings");
    let url = format!("http://127.0.0.1:{port}/collections/{name}");
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let mut app = application(port, Some(&key), &prefix, None);
    app.boot().await.unwrap();
    app.app()
        .scope(async {
            Db::connection(None)
                .unwrap()
                .get_schema_builder()
                .create("listings", |table| {
                    table.string("code", 32).primary();
                    table.string("title", 80);
                    table.string("description", 80);
                    table.string("category", 80);
                    table.big_integer("priority");
                    table.string("label", 80).nullable();
                })
                .await
                .unwrap();
            assert_eq!(Listing::search("needle").raw().await.unwrap(), Value::Null);
            create!(Listing {
                code: "a",
                title: "needle",
                description: "straw",
                category: "tools, hardware",
                priority: 1_i64
            })
            .await
            .unwrap();
            assert_eq!(Listing::search("needle").keys().await.unwrap(), ["a"]);
            search::without_syncing(async || {
                create!(Listing {
                    code: "b",
                    title: "straw",
                    description: "needle",
                    category: "tools, hardware",
                    priority: 2_i64
                })
                .await?;
                for priority in 3..=262_i64 {
                    create!(Listing {
                        code: format!("item-{priority}"),
                        title: "padding",
                        description: "straw",
                        category: "other",
                        priority: priority
                    })
                    .await?;
                }
                Ok(())
            })
            .await
            .unwrap();
        })
        .await;

    let schema: Value = client
        .get(&url)
        .header("X-TYPESENSE-API-KEY", &key)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(
        schema["fields"]
            .as_array()
            .unwrap()
            .iter()
            .any(|field| field["name"] == "priority" && field["sort"] == true)
    );
    assert!(
        schema["fields"]
            .as_array()
            .unwrap()
            .iter()
            .all(|field| field["name"] != "id")
    );
    client
        .patch(&url)
        .header("X-TYPESENSE-API-KEY", &key)
        .json(&json!({"fields":[{"name":"label","drop":true}]}))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();
    app.artisan(["search:index", "Listing"])
        .await
        .assert_successful();
    let schema: Value = client
        .get(&url)
        .header("X-TYPESENSE-API-KEY", &key)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(
        schema["fields"]
            .as_array()
            .unwrap()
            .iter()
            .any(|field| field["name"] == "label" && field["optional"] == true)
    );

    app.artisan(["search:import", "Listing", "--fresh"])
        .await
        .assert_successful();
    app.get("/api/ranked-listings")
        .await
        .unwrap()
        .assert_ok()
        .assert_exact_json(&json!(["a", "b"]));
    app.app()
        .scope(async {
            let ordered = Listing::search("").order_by(Listing::priority.asc());
            let keys = ordered.keys().await.unwrap();
            assert_eq!(keys.len(), 262);
            assert_eq!(keys[250], "item-251");
            assert_eq!(keys[261], "item-262");
            let page = ordered.paginate(250).page(2).await.unwrap();
            assert_eq!(page.total(), 262);
            assert_eq!(page.items()[0].code, "item-251");
            let raw = Listing::search("needle")
                .filter(Listing::code.eq("b"))
                .options(json!({"include_fields":"id,title"}))
                .raw()
                .await
                .unwrap();
            assert_eq!(
                raw["hits"][0]["document"],
                json!({"id":"b","title":"straw"})
            );
            assert!(
                Listing::search("")
                    .filter(Listing::code.gt("a"))
                    .raw()
                    .await
                    .is_err()
            );
            assert!(
                Listing::search("")
                    .order_by(Listing::code.asc())
                    .raw()
                    .await
                    .is_err()
            );
            Listing::query()
                .find("b".to_owned())
                .await
                .unwrap()
                .unwrap()
                .delete()
                .await
                .unwrap();
            assert_eq!(Listing::search("needle").keys().await.unwrap(), ["a"]);
        })
        .await;

    app.artisan(["search:flush", "listings"])
        .await
        .assert_successful();
    app.app()
        .scope(async {
            assert!(Listing::search("").keys().await.unwrap().is_empty());
        })
        .await;
    // 额外的必填字段使服务在 HTTP 200 的 JSONL 中返回逐条失败。
    client
        .patch(&url)
        .header("X-TYPESENSE-API-KEY", &key)
        .json(&json!({"fields":[
            {"name":"required_remote","type":"string","optional":false},
        ]}))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();
    let failed = app.artisan(["search:import", "Listing"]).await;
    assert_ne!(failed.status, 0);
    assert!(failed.stderr.contains("Typesense 导入集合"), "{failed:?}");
    app.artisan(["search:delete-index", &name])
        .await
        .assert_successful();
    let repeated = app.artisan(["search:delete-index", "listings"]).await;
    repeated.assert_successful();
    assert!(repeated.stdout.contains("不存在"));

    let denied = application(port, Some("invalid-key"), &prefix, None)
        .artisan(["search:index", "Listing"])
        .await;
    assert_ne!(denied.status, 0);
    assert!(
        denied.stderr.contains("401") || denied.stderr.contains("403"),
        "{denied:?}"
    );
}
