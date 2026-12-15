#![recursion_limit = "256"]
use openrust::{
    contracts::foundation::Application as _,
    database::{
        Connection, DatabaseManager, Value,
        eloquent::{Model, ModelMetadata, ModelState, SearchColumn},
        query::Vector,
    },
    foundation::{Application, configuration::Routing},
    http::{HttpError, HttpFuture, Request, Response},
    pagination::PaginatorOptions,
    support::{ProviderResult, ServiceProvider, facades::Route},
    testing::TestApp,
};
use openrust_scout::{
    Builder, EngineManager, ScoutFuture, ScoutServiceProvider, SearchEmbedding, Searchable,
    engines::{CollectionEngine, Engine, SearchResults},
};
use serde_json::{Value as Json, json};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};

#[openrust::model::model(table = "scout_vector_articles")]
struct VectorArticle {
    id: i64,
    title: String,
    visible: bool,
}

impl Searchable for VectorArticle {
    fn database_search_columns() -> &'static [SearchColumn] {
        &[SearchColumn::Contains("title")]
    }
    fn database_embedding_dimensions() -> Option<u32> {
        Some(2)
    }
    fn searchable_embedding_column(&self) -> &str {
        "semantic_vector"
    }
    fn to_searchable_embedding(&self) -> openrust_scout::Result<Option<SearchEmbedding>> {
        Ok(match self.title.as_str() {
            "" => None,
            "holiday" => Some(SearchEmbedding::Vector(Vector::from(vec![1.0, 0.0]))),
            title => Some(SearchEmbedding::Text(title.into())),
        })
    }
}

struct RegisterVectors;
impl ServiceProvider for RegisterVectors {
    fn boot<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            app.make::<EngineManager>()
                .await?
                .register::<VectorArticle>(app, "VectorArticle")
                .await?;
            Ok(())
        })
    }
}

fn vector_search(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async {
        let results = VectorArticle::search("travel")
            .and_then(|search| search.r#where("visible", "=", true).semantic(Some(0.75)))
            .map_err(internal)?
            .keys()
            .await
            .map_err(internal)?;
        Response::json(
            openrust::http::StatusCode::OK,
            results.iter().map(number).collect::<Vec<_>>(),
        )
    })
}

#[tokio::test]
async fn scout_database_vectors_use_sql_http_artisan_and_worker() {
    if std::env::var_os("TEST_SCOUT_DATABASE_VECTOR_URL").is_none() {
        assert!(std::env::var_os("REQUIRE_SCOUT_DATABASE_VECTOR").is_none());
        return;
    }
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|root, environment| {
                let url = std::env::var("TEST_SCOUT_DATABASE_VECTOR_URL").unwrap();
                let driver = if url.starts_with("mariadb:") {
                    "mariadb"
                } else {
                    "pgsql"
                };
                let mut values = config(root, environment)?;
                values.get_mut("database").unwrap()["connections"]["test"] =
                    json!({"driver":driver,"url":url,"max_connections":4});
                values.get_mut("scout").unwrap()["driver"] = json!("database");
                Ok(values)
            })
            .with_providers(vec![
                Box::new(ScoutServiceProvider),
                Box::new(RegisterVectors),
            ])
            .with_services(|services| {
                services.search().embed_with(|texts| async move {
                    Ok(texts
                        .into_iter()
                        .map(|text| {
                            Vector::from(match text.as_str() {
                                "travel" => vec![1.0, 0.0],
                                "travel train" => vec![0.8, 0.6],
                                "invalid" => vec![1.0],
                                _ => vec![0.0, 1.0],
                            })
                        })
                        .collect())
                });
            })
            .with_routing(
                Routing::default().api(|router: &mut openrust::routing::Router| {
                    router.get("/vector-search", vector_search)?;
                    Ok(())
                }),
            )
    })
    .unwrap();
    app.boot().await.unwrap();
    app.app()
        .scope(async {
            let connection = openrust::database::Db::connection(None).unwrap();
            let mut schema = connection.get_schema_builder();
            for table in ["scout_vector_articles", "jobs"] {
                schema.drop_if_exists(table).await.unwrap();
            }
            schema
                .create("scout_vector_articles", |table| {
                    table.id();
                    table.string("title", 120);
                    table.boolean("visible");
                    table.vector("semantic_vector", Some(2)).nullable();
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
            for (id, title, visible) in [
                (1_i64, "holiday", true),
                (2, "travel train", true),
                (3, "travel costs", true),
                (4, "holiday", false),
            ] {
                openrust::model::create!(VectorArticle {
                    id: id,
                    title: title,
                    visible: visible
                })
                .await
                .unwrap();
            }
            let query = || {
                VectorArticle::search("travel")
                    .unwrap()
                    .r#where("visible", "=", true)
            };
            let semantic = query().semantic(Some(0.75)).unwrap();
            assert_eq!(
                semantic
                    .keys()
                    .await
                    .unwrap()
                    .iter()
                    .map(number)
                    .collect::<Vec<_>>(),
                [1, 2]
            );
            let page = semantic.paginate(1, 2).await.unwrap();
            assert_eq!(page.total(), 2);
            assert_eq!(page.items()[0].id, 2);
            let raw = semantic
                .paginate_raw(1, 1)
                .await
                .unwrap()
                .into_results()
                .raw;
            assert_eq!(raw["results"][0]["semantic_vector"], json!([1.0, 0.0]));
            assert!(
                semantic
                    .simple_paginate(1, 1)
                    .await
                    .unwrap()
                    .has_more_pages()
            );
            let hybrid = query().hybrid(1.0, 2.0, Some(0.75)).unwrap();
            assert_eq!(
                hybrid
                    .keys()
                    .await
                    .unwrap()
                    .iter()
                    .map(number)
                    .collect::<Vec<_>>(),
                [2, 1, 3]
            );
            let error = VectorArticle::search("invalid")
                .unwrap()
                .semantic(None)
                .unwrap()
                .keys()
                .await
                .unwrap_err();
            assert!(error.to_string().contains("2 维"), "{error}");
            assert!(
                query()
                    .semantic(Some(f64::NAN))
                    .unwrap()
                    .keys()
                    .await
                    .is_err()
            );
            assert!(
                query()
                    .semantic(None)
                    .unwrap()
                    .order_by("id", "asc")
                    .keys()
                    .await
                    .is_err()
            );
            let mut article = VectorArticle::query().find(1).await.unwrap().unwrap();
            article.title.clear();
            article.save().await.unwrap();
            assert_eq!(
                semantic
                    .keys()
                    .await
                    .unwrap()
                    .iter()
                    .map(number)
                    .collect::<Vec<_>>(),
                [2]
            );
        })
        .await;
    app.artisan(["scout:import", "VectorArticle", "--fresh"])
        .await
        .assert_successful();
    app.app()
        .config()
        .unwrap()
        .set(
            "scout.queue",
            json!({"connection":"database","queue":"scout"}),
        )
        .unwrap();
    app.app()
        .scope(async {
            let mut article = VectorArticle::query().find(1).await.unwrap().unwrap();
            article.title = "holiday".into();
            article.save().await.unwrap();
        })
        .await;
    app.artisan([
        "queue:work",
        "database",
        "--queue=scout",
        "--once",
        "--sleep=0",
        "--memory=0",
    ])
    .await
    .assert_successful();
    app.get("/api/vector-search")
        .await
        .unwrap()
        .assert_ok()
        .assert_exact_json(json!([1, 2]));
}

#[derive(Clone)]
struct Article(ModelState);
impl Model for Article {
    type Key = i64;
    type Create = openrust::database::eloquent::CreateBuilder<Self>;

    fn metadata() -> &'static ModelMetadata {
        static META: ModelMetadata = ModelMetadata::new("scout_articles")
            .fillable(&["id", "title", "status", "category", "deleted_at"])
            .timestamps(None, None)
            .soft_deletes("deleted_at");
        &META
    }
    fn from_state(state: ModelState) -> Self {
        Self(state)
    }
    fn state(&self) -> &ModelState {
        &self.0
    }
    fn state_mut(&mut self) -> &mut ModelState {
        &mut self.0
    }
}
impl Searchable for Article {
    fn indexable_as(&self) -> openrust_scout::Result<String> {
        Ok(format!("{}_index", self.searchable_as()?))
    }

    fn database_search_columns() -> &'static [SearchColumn] {
        &[
            SearchColumn::FullText("title"),
            SearchColumn::Prefix("status"),
            SearchColumn::Contains("id"),
        ]
    }

    fn searchable_using(&self) -> openrust_scout::Result<Arc<dyn Engine<Self>>> {
        let manager = Self::scout_manager()?;
        if manager.get_default_driver() == "select-in-model" {
            return manager.engine::<Self>(Some("model-engine"));
        }
        manager.engine::<Self>(self.scout_driver().as_deref())
    }

    fn make_all_searchable_using(
        mut query: openrust::database::eloquent::Builder<'static, Self>,
    ) -> openrust_scout::Result<openrust::database::eloquent::Builder<'static, Self>> {
        query.r#where("category", "<>", -1_i64);
        Ok(query)
    }
    fn search_index_should_be_updated(&self) -> bool {
        self.get_attribute("title") != Some(&Value::Text("skip-index".into()))
    }
    fn should_be_searchable(&self) -> bool {
        self.get_attribute("status") == Some(&Value::Text("published".into()))
    }
    fn to_searchable_array(&self) -> openrust_scout::Result<serde_json::Map<String, Json>> {
        Ok(json!({"title":match self.get_attribute("title"){Some(Value::Text(v))=>v.clone(),_=>String::new()},"nested":{"locale":"中文"}}).as_object().unwrap().clone())
    }
}

#[derive(Clone)]
struct GroupedArticle(ModelState);

impl Model for GroupedArticle {
    type Key = i64;
    type Create = openrust::database::eloquent::CreateBuilder<Self>;

    fn metadata() -> &'static ModelMetadata {
        static META: ModelMetadata = ModelMetadata::new("scout_articles").timestamps(None, None);
        &META
    }
    fn from_state(state: ModelState) -> Self {
        Self(state)
    }
    fn state(&self) -> &ModelState {
        &self.0
    }
    fn state_mut(&mut self) -> &mut ModelState {
        &mut self.0
    }
}

impl Searchable for GroupedArticle {
    fn typesense_collection_schema(
        &self,
    ) -> openrust_scout::Result<Option<serde_json::Map<String, Json>>> {
        Ok(json!({"fields":[
            {"name":"title","type":"string"},
            {"name":"category","type":"int32","facet":true}
        ]})
        .as_object()
        .cloned())
    }

    fn typesense_search_parameters(&self) -> openrust_scout::Result<serde_json::Map<String, Json>> {
        Ok(
            json!({"query_by":"title","group_by":"category","group_limit":2})
                .as_object()
                .unwrap()
                .clone(),
        )
    }
}
fn config(
    root: &std::path::Path,
    _: &openrust::config::Environment,
) -> Result<BTreeMap<String, Json>, openrust::config::ConfigError> {
    let driver = std::env::var("SCOUT_TEST_DRIVER").unwrap_or("sqlite".into());
    let db = match driver.as_str() {
        "sqlite" => {
            std::fs::write(root.join("scout.sqlite"), []).unwrap();
            json!({"driver":"sqlite","database":root.join("scout.sqlite"),"max_connections":4,"busy_timeout":10000})
        }
        "pgsql" => {
            assert_eq!(std::env::var("REQUIRE_POSTGRES").as_deref(), Ok("1"));
            assert!(std::env::var("ACCEPTANCE_POSTGRES_CONTAINER").is_ok());
            json!({"driver":"pgsql","url":std::env::var("TEST_POSTGRES_URL").unwrap(),"max_connections":4})
        }
        "mysql" => {
            assert_eq!(std::env::var("REQUIRE_MYSQL").as_deref(), Ok("1"));
            assert!(std::env::var("ACCEPTANCE_MYSQL_CONTAINER").is_ok());
            json!({"driver":"mysql","url":std::env::var("TEST_MYSQL_URL").unwrap(),"max_connections":4})
        }
        _ => panic!("unsupported isolated driver"),
    };
    Ok(BTreeMap::from([
        (
            "app".into(),
            json!({"env":"testing","debug":true,"locale":"en","fallback_locale":"en"}),
        ),
        (
            "database".into(),
            json!({"default":"test","connections":{"test":db}}),
        ),
        (
            "scout".into(),
            json!({"driver":"collection","after_commit":true,"soft_delete":true,"chunk":{"searchable":2},
                "meilisearch":{"index-settings":{"fixture":{"searchableAttributes":["title"]}}}}),
        ),
        (
            "cache".into(),
            json!({"default":"file","stores":{"file":{"driver":"file","path":root.join("cache"),"lock_path":root.join("locks")}}}),
        ),
        (
            "queue".into(),
            json!({"default":"database","connections":{"database":{"driver":"database","table":"jobs","queue":"scout","retry_after":90}},"failed":{"driver":"null"}}),
        ),
    ]))
}
fn immediate_config(
    root: &std::path::Path,
    env: &openrust::config::Environment,
) -> Result<BTreeMap<String, Json>, openrust::config::ConfigError> {
    let mut config = config(root, env)?;
    config.get_mut("scout").unwrap()["after_commit"] = false.into();
    Ok(config)
}
struct Register;
impl ServiceProvider for Register {
    fn boot<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            app.make::<EngineManager>()
                .await?
                .register::<Article>(app, "Article")
                .await?;
            Ok(())
        })
    }
}
fn routes() -> Result<(), openrust::routing::RoutingError> {
    Route::get("/search", search)?;
    Route::get("/search/raw", search_raw)?;
    Route::get("/search/trigram", search_trigram)?;
    Route::get("/search/meilisearch", search_meilisearch)?;
    Route::get("/search/meilisearch/metadata", search_meilisearch_metadata)?;
    Route::get("/search/typesense", search_typesense)?;
    Route::get("/search/typesense/semantic", search_typesense_semantic)?;
    Route::get("/search/turbopuffer", search_turbopuffer)?;
    Route::get("/search/algolia", search_algolia)?;
    Route::get("/search/meilisearch/semantic", search_meilisearch_semantic)?;
    Route::get("/sync", manual_sync)?;
    Ok(())
}

fn search_algolia(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async {
        let page = Article::search("rust")
            .map_err(internal)?
            .where_in("id", vec![1_i64.into(), 2_i64.into()])
            .r#where("status", "!=", "O'Reilly")
            .options(json!({"filters":"visible:true","getRankingInfo":true}))
            .paginate_raw_with(
                1,
                None,
                PaginatorOptions {
                    page_name: Some("hits"),
                    ..Default::default()
                },
            )
            .await
            .map_err(internal)?;
        Response::json(openrust::http::StatusCode::OK, page)
    })
}

fn search_turbopuffer(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async {
        let page = Article::search("rust").map_err(internal)?
            .within("puffer.scout_articles_index")
            .where_in("id", vec![1_i64.into(), 2_i64.into()])
            .options(json!({"include_attributes":["title"],"filters":["visible","Eq",true],"consistency":{"level":"strong"}}))
            .paginate_raw_with(1, None, PaginatorOptions {
                page_name: Some("hits"),
                ..Default::default()
            }).await.map_err(internal)?;
        Response::json(openrust::http::StatusCode::OK, page)
    })
}

fn search_typesense_semantic(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async {
        let page = Article::search("journey")
            .map_err(internal)?
            .within("vectors_scout_articles_index")
            .hybrid(1.0, 3.0, Some(0.8))
            .map_err(internal)?
            .paginate_raw(1, 1)
            .await
            .map_err(internal)?;
        Response::json(openrust::http::StatusCode::OK, page)
    })
}

fn search_typesense(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async {
        let page = Article::search("rust")
            .map_err(internal)?
            .within("typed_scout_articles_index")
            .where_in("title", vec!["Rust 001".into(), "Rust 002".into()])
            .order_by("title", "asc")
            .options(json!({"include_fields":"title"}))
            .paginate_raw_with(
                1,
                None,
                PaginatorOptions {
                    page_name: Some("hits"),
                    ..Default::default()
                },
            )
            .await
            .map_err(internal)?;
        Response::json(openrust::http::StatusCode::OK, page)
    })
}

fn search_meilisearch_metadata(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async {
        let page = Article::search("rust")
            .map_err(internal)?
            .within("team_scout_articles_index")
            .order_by("id", "asc")
            .options(json!({"showRankingScore":true}))
            .paginate(1, 1)
            .await
            .map_err(internal)?;
        let article = &page.items()[0];
        Response::json(
            openrust::http::StatusCode::OK,
            json!({
                "score":article.scout_metadata()["_rankingScore"],
                "label":article.scout_metadata()["_label"],
                "article":article.to_array().map_err(internal)?
            }),
        )
    })
}

fn search_meilisearch_semantic(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async {
        let page = Article::search("meaning")
            .map_err(internal)?
            .within("semantic_scout_articles_index")
            .hybrid(1.0, 3.0, Some(0.8))
            .map_err(internal)?
            .options(json!({"showRankingScore":true}))
            .paginate_raw(1, 1)
            .await
            .map_err(internal)?;
        Response::json(openrust::http::StatusCode::OK, page)
    })
}

fn search_meilisearch(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async {
        let page = Article::search("rust")
            .map_err(internal)?
            .within("team_scout_articles_index")
            .where_in("title", vec!["Rust guide".into(), "Rust reference".into()])
            .where_not_in("title", vec!["draft".into()])
            .order_by("id", "asc")
            .options(json!({"attributesToRetrieve":["title"]}))
            .paginate_raw_with(
                1,
                None,
                PaginatorOptions {
                    page_name: Some("hits"),
                    ..Default::default()
                },
            )
            .await
            .map_err(internal)?;
        Response::json(openrust::http::StatusCode::OK, page)
    })
}

fn search_trigram(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async {
        let page = Article::search("rustacan")
            .map_err(internal)?
            .options(json!({"language":"simple","trigram":["title"],"rank":"ts_rank_cd"}))
            .paginate_raw_with(1, None, PaginatorOptions::default())
            .await
            .map_err(internal)?;
        Response::json(openrust::http::StatusCode::OK, page)
    })
}

fn search_raw(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async {
        let page = Article::search("RUST")
            .map_err(internal)?
            .order_by("id", "asc")
            .with_raw_results(|mut results| {
                results.raw["provider"] = json!("fixture");
                Ok(results)
            })
            .paginate_raw_with(
                1,
                None,
                PaginatorOptions {
                    page_name: Some("hits"),
                    ..Default::default()
                },
            )
            .await
            .map_err(internal)?;
        Response::json(openrust::http::StatusCode::OK, page)
    })
}
fn search(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async {
        let results = Article::search("RUST")
            .map_err(internal)?
            .order_by("id", "asc")
            .with_raw_results(|mut results| {
                results.total = 0;
                Ok(results)
            })
            .paginate(1, 1)
            .await
            .map_err(internal)?;
        Response::json(
            openrust::http::StatusCode::OK,
            json!({"total":results.total(),"title":results.items()[0].get_attribute("title").and_then(|v|if let Value::Text(v)=v{Some(v)}else{None})}),
        )
    })
}
fn manual_sync(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async {
        use openrust_scout::SearchableCollection;
        let result = async {
            let manager = Article::scout_manager()?;
            let nested = Article::without_syncing_to_search(async {
                let mut model = Article::find(1_i64).await.unwrap().unwrap();
                model.set_attribute("title", "suppressed");
                model.save().await.unwrap();
                Article::without_syncing_to_search(async {
                    model.set_attribute("title", "nested");
                    model.save().await.unwrap();
                })
                .await
                .unwrap();
            })
            .await;
            nested?;
            let cancelled = tokio::time::timeout(
                std::time::Duration::from_millis(1),
                Article::without_syncing_to_search(std::future::pending::<()>()),
            )
            .await;
            assert!(cancelled.is_err());
            assert!(!manager.syncing_disabled_for::<Article>());
            let mut model = Article::find(1_i64).await?.unwrap();
            model.set_attribute("title", "restored");
            model.save().await?;
            model.searchable_sync().await?;
            let models = Article::query()?.get_collection().await?;
            models.unsearchable_sync().await?;
            assert_eq!(model.searchable_as()?, "scout_articles");
            Ok::<_, openrust_scout::Error>(())
        }
        .await;
        result.map_err(internal)?;
        Ok(Response::from("sync accepted"))
    })
}
fn internal(source: impl std::error::Error + Send + Sync + 'static) -> HttpError {
    HttpError::Internal {
        source: Box::new(source),
    }
}
struct Fixture {
    app: TestApp,
    db: Connection,
    manager: Arc<EngineManager>,
}
impl Fixture {
    async fn new(after: bool) -> Self {
        let mut app = TestApp::create(move |builder| {
            builder
                .with_config(if after { config } else { immediate_config })
                .with_providers(vec![Box::new(ScoutServiceProvider), Box::new(Register)])
                .with_routing(Routing::default().api(routes))
                .with_services(|services| {
                    services.search().embed_with(|texts| async move {
                        Ok(texts
                            .iter()
                            .map(|text| {
                                Vector::from(if text.contains("unrelated") {
                                    vec![0.0, 1.0]
                                } else {
                                    vec![1.0, 0.0]
                                })
                            })
                            .collect())
                    });
                })
        })
        .unwrap();
        app.boot().await.unwrap();
        let db = app
            .app()
            .make::<DatabaseManager>()
            .await
            .unwrap()
            .connection(None)
            .unwrap();
        for name in ["scout_articles", "jobs"] {
            db.get_schema_builder().drop_if_exists(name).await.unwrap();
        }
        db.get_schema_builder()
            .create("scout_articles", |table| {
                table.id();
                table.string("title", 255);
                table.string("status", 32);
                table.integer("category");
                table.timestamp("deleted_at", None).nullable();
            })
            .await
            .unwrap();
        db.get_schema_builder()
            .create("jobs", |table| {
                table.id();
                table.string("queue", 255).index();
                table.long_text("payload");
                table.unsigned_integer("attempts");
                table.unsigned_big_integer("reserved_at").nullable();
                table.unsigned_big_integer("available_at");
                table.unsigned_big_integer("created_at");
            })
            .await
            .unwrap();
        let manager = app.app().make::<EngineManager>().await.unwrap();
        Self { app, db, manager }
    }
    fn article(&self, id: i64, title: &str, status: &str) -> Article {
        Article::new_instance_on(
            &self.db,
            [
                ("id".into(), id.into()),
                ("title".into(), title.into()),
                ("status".into(), status.into()),
                ("category".into(), (id % 2).into()),
            ]
            .into(),
        )
        .unwrap()
    }
    fn search(&self, q: &str) -> Builder<Article> {
        Builder::new(
            Article::new_instance_on(&self.db, Default::default()).unwrap(),
            q,
            self.manager.clone(),
        )
    }
    fn recording(&self) -> Arc<Recording> {
        let engine = Arc::new(Recording::default());
        self.manager.extend::<Article>("recording", engine.clone());
        self.app
            .app()
            .config()
            .unwrap()
            .set("scout.driver", json!("recording"))
            .unwrap();
        engine
    }
}
fn number(v: &Value) -> i64 {
    match v {
        Value::Integer(v) => *v,
        Value::Unsigned(v) => i64::try_from(*v).unwrap(),
        _ => panic!("integer id: {v:?}"),
    }
}
fn ids(models: impl IntoIterator<Item = Article>) -> Vec<i64> {
    models
        .into_iter()
        .map(|m| number(&m.get_scout_key().unwrap()))
        .collect()
}
#[derive(Clone, Debug, PartialEq)]
struct Action {
    kind: &'static str,
    ids: Vec<i64>,
    trashed: Vec<bool>,
    titles: Vec<String>,
}
#[derive(Default)]
struct Recording {
    actions: Mutex<Vec<Action>>,
    indexes: Mutex<BTreeMap<String, Json>>,
    fail_next: std::sync::atomic::AtomicBool,
}
impl Recording {
    fn take(&self) -> Vec<Action> {
        std::mem::take(&mut *self.actions.lock().unwrap())
    }
    fn record(&self, kind: &'static str, models: &[Article]) {
        self.actions.lock().unwrap().push(Action {
            kind,
            ids: models
                .iter()
                .map(|m| number(&m.get_scout_key().unwrap()))
                .collect(),
            trashed: models.iter().map(Model::trashed).collect(),
            titles: models
                .iter()
                .map(|m| match m.get_attribute("title") {
                    Some(Value::Text(s)) => s.clone(),
                    _ => String::new(),
                })
                .collect(),
        });
    }
}
impl Engine<Article> for Recording {
    fn update<'a>(&'a self, models: &'a [Article]) -> ScoutFuture<'a, ()> {
        Box::pin(async move {
            if self
                .fail_next
                .swap(false, std::sync::atomic::Ordering::SeqCst)
            {
                return Err(openrust_scout::Error::NotSupported(
                    "temporary engine failure".into(),
                ));
            }
            self.record("update", models);
            Ok(())
        })
    }
    fn delete<'a>(&'a self, models: &'a [Article]) -> ScoutFuture<'a, ()> {
        Box::pin(async move {
            self.record("delete", models);
            Ok(())
        })
    }
    fn search<'a>(&'a self, b: &'a Builder<Article>) -> ScoutFuture<'a, SearchResults> {
        CollectionEngine.search(b)
    }
    fn paginate<'a>(
        &'a self,
        b: &'a Builder<Article>,
        size: u64,
        page: u64,
    ) -> ScoutFuture<'a, SearchResults> {
        CollectionEngine.paginate(b, size, page)
    }
    fn flush<'a>(&'a self, m: &'a Article) -> ScoutFuture<'a, ()> {
        Box::pin(async move {
            let _ = m;
            self.record("flush", &[]);
            Ok(())
        })
    }
    fn create_index<'a>(&'a self, name: &'a str, options: &'a Json) -> ScoutFuture<'a, ()> {
        Box::pin(async move {
            self.indexes
                .lock()
                .unwrap()
                .insert(name.into(), options.clone());
            Ok(())
        })
    }
    fn delete_index<'a>(&'a self, name: &'a str) -> ScoutFuture<'a, ()> {
        Box::pin(async move {
            self.indexes.lock().unwrap().remove(name).ok_or_else(|| {
                openrust_scout::Error::NotSupported(format!("索引 `{name}` 不存在"))
            })?;
            Ok(())
        })
    }
}
#[tokio::test]
async fn scout_artisan_manages_model_and_named_indexes_on_the_configured_engine() {
    let mut fixture = Fixture::new(true).await;
    let engine = Arc::new(Recording::default());
    let override_engine = Arc::new(Recording::default());
    fixture
        .manager
        .extend::<Article>("select-in-model", engine.clone());
    fixture
        .manager
        .extend::<Article>("model-engine", override_engine.clone());
    let config = fixture.app.app().config().unwrap();
    config
        .set("scout.driver", json!("select-in-model"))
        .unwrap();
    config.set("scout.prefix", json!("team_")).unwrap();

    fixture
        .app
        .artisan(["scout:index", "Article", "-k", "external_id"])
        .await
        .assert_successful()
        .expects_output("   INFO  已创建 Scout 搜索索引 `team_scout_articles_index`");
    assert_eq!(
        engine.indexes.lock().unwrap()["team_scout_articles_index"],
        json!({"primaryKey":"external_id"})
    );
    assert!(override_engine.indexes.lock().unwrap().is_empty());

    fixture
        .app
        .artisan(["scout:index", "archive"])
        .await
        .assert_exit_code(1);
    fixture
        .manager
        .manage_indexes_using::<Article>("select-in-model");
    fixture
        .app
        .artisan(["scout:index", "team_archive"])
        .await
        .assert_successful()
        .expects_output("   INFO  已创建 Scout 搜索索引 `team_archive`");
    assert_eq!(engine.indexes.lock().unwrap()["team_archive"], json!({}));
    fixture
        .app
        .artisan(["scout:delete-index", "archive"])
        .await
        .assert_successful()
        .expects_output("   INFO  已删除 Scout 搜索索引 `team_archive`");
    let missing = fixture.app.artisan(["scout:delete-index", "archive"]).await;
    missing.assert_exit_code(1);
    assert!(missing.stderr.contains("索引 `team_archive` 不存在"));
    fixture
        .app
        .artisan(["scout:delete-index", "Article"])
        .await
        .assert_successful();
    assert!(engine.indexes.lock().unwrap().is_empty());

    config.set("scout.driver", json!("database")).unwrap();
    fixture
        .app
        .artisan(["scout:delete-index", "archive"])
        .await
        .assert_successful()
        .expects_output("   INFO  Scout 引擎 `database` 无独立索引 `team_archive`");
    fixture
        .app
        .artisan(["scout:index", "Article"])
        .await
        .assert_successful()
        .expects_output("   INFO  Scout 引擎 `database` 无独立索引 `team_scout_articles_index`");
}

#[tokio::test]
async fn scout_meilisearch_real_service_uses_http_artisan_observers_and_worker() {
    let Ok(url) = std::env::var("TEST_MEILISEARCH_URL") else {
        assert!(std::env::var_os("REQUIRE_MEILISEARCH").is_none());
        return;
    };
    let key = std::env::var("TEST_MEILISEARCH_KEY").unwrap();
    let mut fixture = Fixture::new(true).await;
    let config = fixture.app.app().config().unwrap();
    let original = config.get("scout.meilisearch").unwrap();
    assert!(original["host"].is_string());
    assert_eq!(
        original["index-settings"]["fixture"]["searchableAttributes"],
        json!(["title"])
    );
    config.set("scout.driver", json!("meilisearch")).unwrap();
    config.set("scout.prefix", json!("team_")).unwrap();
    config
        .set(
            "scout.meilisearch",
            json!({
                "host":url,
                "key":key,
                "index-settings": {
                    "Article": {
                "filterableAttributes":["title"],
                        "sortableAttributes":["id"],
                        "searchableAttributes":["title"]
                    },
                    "team_archive":{"searchableAttributes":["title"]}
                }
            }),
        )
        .unwrap();
    fixture
        .app
        .artisan(["scout:index", "Article", "-k", "id"])
        .await
        .assert_successful();
    fixture
        .app
        .artisan(["scout:index", "archive", "--key=external_id"])
        .await
        .assert_successful();
    fixture
        .app
        .app()
        .scope(async {
            let request = || {
                openrust::http::client::Http::accept_json()
                    .unwrap()
                    .with_token(&key)
            };
            let archive: Json = request()
                .get(&format!("{url}/indexes/team_archive"))
                .await
                .unwrap()
                .json()
                .unwrap();
            assert_eq!(archive["primaryKey"], "external_id");
            let settings: Json = request()
                .get(&format!("{url}/indexes/team_scout_articles_index/settings"))
                .await
                .unwrap()
                .json()
                .unwrap();
            let filters = settings["filterableAttributes"].as_array().unwrap();
            assert_eq!(filters.len(), 2);
            assert!(filters.contains(&json!("__soft_deleted")));
            assert!(filters.contains(&json!("title")));
        })
        .await;

    let mut first = fixture.article(1, "Rust guide", "published");
    let mut second = fixture.article(2, "Rust reference", "published");
    first.with_scout_metadata("_label", "guide");
    first.push_soft_delete_metadata();
    second.with_scout_metadata("_label", "reference");
    assert_eq!(first.scout_metadata()["__soft_deleted"], 0);
    fixture
        .app
        .app()
        .scope(async {
            first.save().await.unwrap();
            second.save().await.unwrap();
        })
        .await;
    let search = fixture.search("rust").within("team_scout_articles_index");
    async fn wait_for_ids(app: &Application, search: &Builder<Article>, expected: &[i64]) {
        app.scope(async {
            for _ in 0..100 {
                let ids: Vec<_> = search
                    .clone()
                    .order_by("id", "asc")
                    .keys()
                    .await
                    .unwrap()
                    .iter()
                    .map(number)
                    .collect();
                if ids == expected {
                    return;
                }
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            }
            panic!("Meilisearch did not expose model IDs {expected:?}");
        })
        .await;
    }
    wait_for_ids(fixture.app.app(), &search, &[1, 2]).await;
    let metadata = fixture
        .app
        .get("/api/search/meilisearch/metadata")
        .await
        .unwrap();
    metadata.assert_ok();
    let metadata: Json = metadata.try_json().unwrap();
    assert!(metadata["score"].is_number());
    assert_eq!(metadata["label"], "guide");
    assert!(metadata["article"].get("_label").is_none());

    fixture
        .app
        .app()
        .scope(async {
            use futures_util::TryStreamExt as _;
            let ordered = search
                .clone()
                .order_by_desc("id")
                .options(json!({"showRankingScore":true}));
            let models = ordered.get().await.unwrap();
            let first = models.first().unwrap();
            assert_eq!(first.scout_metadata()["_label"], "reference");
            assert!(!first.scout_metadata().contains_key("title"));
            assert!(first.get_attribute("_rankingScore").is_none());
            assert!(
                first
                    .fresh()
                    .await
                    .unwrap()
                    .unwrap()
                    .scout_metadata()
                    .is_empty()
            );
            assert_eq!(first.clone().scout_metadata()["_label"], "reference");
            let streamed = ordered
                .clone()
                .cursor()
                .try_collect::<Vec<_>>()
                .await
                .unwrap();
            assert_eq!(streamed[0].scout_metadata()["_label"], "reference");
            assert_eq!(streamed[1].scout_metadata()["_label"], "guide");
            let mapped = ordered
                .with_raw_results(|mut results| {
                    let hits = results.raw["hits"].as_array_mut().unwrap();
                    hits.reverse();
                    hits[0]["_label"] = json!("updated");
                    Ok(results)
                })
                .get()
                .await
                .unwrap();
            assert_eq!(
                mapped.first().unwrap().scout_metadata()["_label"],
                "reference"
            );
            assert_eq!(mapped.get(1).unwrap().scout_metadata()["_label"], "updated");
        })
        .await;
    let response = fixture
        .app
        .get("/api/search/meilisearch?hits=2")
        .await
        .unwrap();
    response.assert_ok();
    let body: Json = response.try_json().unwrap();
    assert_eq!(body["data"]["hits"][0]["id"], 2);
    assert_eq!(body["data"]["hits"][0]["title"], "Rust reference");
    assert_eq!(body["total"], 2);
    assert_eq!(body["current_page"], 2);

    fixture.app.app().scope(first.delete()).await.unwrap();
    wait_for_ids(fixture.app.app(), &search, &[2]).await;
    wait_for_ids(fixture.app.app(), &search.clone().only_trashed(), &[1]).await;
    fixture.app.app().scope(first.restore()).await.unwrap();
    wait_for_ids(fixture.app.app(), &search, &[1, 2]).await;
    fixture
        .app
        .artisan(["scout:flush", "Article"])
        .await
        .assert_successful();
    wait_for_ids(fixture.app.app(), &search, &[]).await;
    fixture
        .app
        .artisan(["scout:import", "Article"])
        .await
        .assert_successful();
    wait_for_ids(fixture.app.app(), &search, &[1, 2]).await;

    config.set("scout.queue", json!(true)).unwrap();
    fixture
        .app
        .app()
        .scope(second.force_delete())
        .await
        .unwrap();
    wait_for_ids(fixture.app.app(), &search, &[1, 2]).await;
    fixture
        .app
        .artisan([
            "queue:work",
            "database",
            "--queue=scout",
            "--once",
            "--sleep=0",
            "--memory=0",
        ])
        .await
        .assert_successful();
    wait_for_ids(fixture.app.app(), &search, &[1]).await;

    fixture
        .app
        .app()
        .scope(async {
            assert!(
                search
                    .clone()
                    .r#where("id", "LIKE", 1_i64)
                    .keys()
                    .await
                    .is_err()
            );
            let models = search
                .clone()
                .query(|mut query| {
                    query.r#where("id", "=", 1_i64);
                    Ok(query)
                })
                .get()
                .await
                .unwrap();
            assert_eq!(ids(models), [1]);
        })
        .await;

    fixture
        .app
        .artisan(["scout:delete-index", "Article"])
        .await
        .assert_successful();
    wait_for_ids(fixture.app.app(), &search, &[]).await;
    fixture
        .app
        .artisan(["scout:delete-index", "archive"])
        .await
        .assert_successful();
    config
        .set("scout.meilisearch.key", json!("invalid"))
        .unwrap();
    fixture
        .app
        .artisan(["scout:index", "archive"])
        .await
        .assert_exit_code(1);
}

#[tokio::test]
async fn scout_meilisearch_semantic_search_uses_application_and_native_embedders() {
    let Ok(url) = std::env::var("TEST_MEILISEARCH_URL") else {
        assert!(std::env::var_os("REQUIRE_MEILISEARCH").is_none());
        return;
    };
    let key = std::env::var("TEST_MEILISEARCH_KEY").unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}/embed", listener.local_addr().unwrap());
    let query_calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let observed = query_calls.clone();
    let server = tokio::spawn(async move {
        let handler = move |axum::Json(input): axum::Json<Json>| {
            let observed = observed.clone();
            async move {
                let text = input["input"].as_str().unwrap();
                if text == "meaning" {
                    observed.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                }
                let vector = if text.contains("unrelated") {
                    [0.0, 1.0]
                } else {
                    [1.0, 0.0]
                };
                axum::Json(json!({"embedding":vector}))
            }
        };
        axum::serve(
            listener,
            axum::Router::new().route("/embed", axum::routing::post(handler)),
        )
        .await
        .unwrap();
    });
    let mut fixture = Fixture::new(true).await;
    let config = fixture.app.app().config().unwrap();
    config.set("scout.driver", json!("collection")).unwrap();
    config.set("scout.prefix", json!("semantic_")).unwrap();
    config.set("scout.meilisearch", json!({
        "host":url, "key":key,
        "index-settings":{
            "Article":{
                "searchableAttributes":["title"],
                "embedders":{
                    "app":{"source":"userProvided","dimensions":2},
                    "remote":{
                        "source":"rest","url":endpoint,"dimensions":2,
                        "request":{"input":"{{text}}"},"response":{"embedding":"{{embedding}}"},
                        "documentTemplate":"{{doc.title}}"
                    }
                }
            }
        },
        "model-settings":{
            (std::any::type_name::<Article>()):{"embedding":{"embedder":"app","dimensions":2}}
        }
    })).unwrap();
    fixture
        .app
        .artisan(["scout:sync-index-settings"])
        .await
        .assert_exit_code(1);
    fixture
        .app
        .artisan(["scout:sync-index-settings", "--driver=meilisearch"])
        .await
        .assert_successful()
        .expects_output("   INFO  已同步 Scout 索引 `semantic_scout_articles_index` 的设置");
    config.set("scout.driver", json!("meilisearch")).unwrap();
    config.set("scout.queue", json!(true)).unwrap();
    fixture
        .app
        .app()
        .scope(async {
            fixture
                .article(1, "related", "published")
                .save()
                .await
                .unwrap();
            fixture
                .article(2, "unrelated meaning", "published")
                .save()
                .await
                .unwrap();
        })
        .await;
    for _ in 0..2 {
        fixture
            .app
            .artisan([
                "queue:work",
                "database",
                "--queue=scout",
                "--once",
                "--sleep=0",
                "--memory=0",
            ])
            .await
            .assert_successful();
    }
    let search = fixture
        .search("meaning")
        .within("semantic_scout_articles_index");
    fixture
        .app
        .app()
        .scope(async {
            let semantic = search.clone().semantic(Some(0.8)).unwrap();
            let ready = fixture.search("").within("semantic_scout_articles_index");
            for _ in 0..100 {
                if ready.keys().await.unwrap().len() == 2 {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            }
            assert_eq!(ready.keys().await.unwrap().len(), 2);
            assert_eq!(ids(semantic.get().await.unwrap()), [1]);
            assert_eq!(
                semantic
                    .clone()
                    .options(json!({"vector":[0.0, 1.0]}))
                    .keys()
                    .await
                    .unwrap()
                    .iter()
                    .map(number)
                    .collect::<Vec<_>>(),
                [2]
            );
            assert!(
                semantic
                    .clone()
                    .options(json!({"vector":[1.0]}))
                    .keys()
                    .await
                    .is_err()
            );
            assert!(semantic.options(json!({"hybrid":{}})).keys().await.is_err());
        })
        .await;
    let response = fixture
        .app
        .get("/api/search/meilisearch/semantic")
        .await
        .unwrap();
    response.assert_ok();
    let body: Json = response.try_json().unwrap();
    assert_eq!(body["data"]["hits"][0]["id"], 1);
    assert!(body["data"]["hits"][0]["_rankingScore"].is_number());
    config.set("scout.meilisearch.model-settings", json!({
        (std::any::type_name::<Article>()):{"embedding":{"embedder":"remote","driver":"meilisearch"}}
    })).unwrap();
    fixture
        .app
        .app()
        .scope(async {
            assert_eq!(
                ids(search
                    .clone()
                    .semantic(Some(0.8))
                    .unwrap()
                    .get()
                    .await
                    .unwrap()),
                [1]
            );
            assert!(
                search
                    .semantic(Some(f64::NAN))
                    .unwrap()
                    .keys()
                    .await
                    .is_err()
            );
        })
        .await;
    fixture
        .app
        .artisan(["scout:delete-index", "Article"])
        .await
        .assert_successful();
    assert!(query_calls.load(std::sync::atomic::Ordering::Relaxed) > 0);
    server.abort();
}

#[tokio::test]
async fn scout_typesense_service_creates_collections_and_queries_model_results() {
    let Ok(port) = std::env::var("TEST_TYPESENSE_PORT") else {
        assert!(std::env::var_os("REQUIRE_TYPESENSE").is_none());
        return;
    };
    let key = std::env::var("TEST_TYPESENSE_KEY").unwrap();
    let mut fixture = Fixture::new(true).await;
    let config = fixture.app.app().config().unwrap();
    config.set("scout.driver", json!("typesense")).unwrap();
    config.set("scout.prefix", json!("typed_")).unwrap();
    config.set("scout.chunk.searchable", json!(500)).unwrap();
    config.set("scout.typesense", json!({
        "client-settings":{"api_key":key,"nodes":[{"host":"127.0.0.1","port":port,"protocol":"http"}]},
        "model-settings":{
            (std::any::type_name::<Article>()):{
                "collection-schema":{"fields":[
                    {"name":"title","type":"string","facet":true,"sort":true}
                ]},
                "search-parameters":{"query_by":"title"}
            }
        }
    })).unwrap();
    fixture
        .app
        .artisan(["scout:index", "Article"])
        .await
        .assert_successful()
        .expects_output("   INFO  Typesense 集合 `typed_scout_articles_index` 将在首次同步时创建");
    let search = fixture
        .search("rust")
        .within("typed_scout_articles_index")
        .order_by("title", "asc");
    fixture
        .app
        .app()
        .scope(async {
            assert!(search.keys().await.unwrap().is_empty());
        })
        .await;

    let records = (1_i64..=253)
        .map(|id| {
            let title = format!("Rust {id:03}");
            [
                ("id".into(), id.into()),
                ("title".into(), title.into()),
                ("status".into(), "published".into()),
                ("category".into(), 0_i64.into()),
            ]
            .into()
        })
        .collect::<Vec<_>>();
    for chunk in records.chunks(100) {
        fixture
            .db
            .table("scout_articles")
            .insert(chunk)
            .await
            .unwrap();
    }
    fixture
        .app
        .artisan(["scout:import", "Article"])
        .await
        .assert_successful();
    let response = fixture
        .app
        .get("/api/search/typesense?hits=2")
        .await
        .unwrap();
    response.assert_ok();
    let response: Json = response.try_json().unwrap();
    assert_eq!(response["total"], 2);
    assert_eq!(response["data"]["hits"][0]["document"]["title"], "Rust 002");
    assert_eq!(response["data"]["hits"][0]["document"]["id"], "2");
    fixture
        .app
        .app()
        .scope(async {
            let raw = search.clone().take(252).raw().await.unwrap();
            assert_eq!(raw.total, 253);
            assert_eq!(raw.ids.len(), 252);
            assert_eq!(raw.raw["hits"].as_array().unwrap().len(), 252);
            assert_eq!(number(&raw.ids[251]), 252);
            assert_eq!(
                ids(search
                    .clone()
                    .r#where("id", "=", 2_i64)
                    .get()
                    .await
                    .unwrap()),
                [2]
            );
            let page = search.paginate(251, 1).await.unwrap();
            assert_eq!(page.items().len(), 251);
            assert_eq!(page.total(), 253);
        })
        .await;

    let mut article = Article::query_on(&fixture.db)
        .find(1_i64)
        .await
        .unwrap()
        .unwrap();
    fixture.app.app().scope(article.delete()).await.unwrap();
    fixture
        .app
        .app()
        .scope(async {
            assert_eq!(ids(search.clone().only_trashed().get().await.unwrap()), [1]);
            assert_eq!(ids(search.clone().take(1).get().await.unwrap()), [2]);
        })
        .await;
    config.set("scout.queue", json!(true)).unwrap();
    fixture
        .app
        .app()
        .scope(article.force_delete())
        .await
        .unwrap();
    fixture
        .app
        .artisan([
            "queue:work",
            "database",
            "--queue=scout",
            "--once",
            "--sleep=0",
            "--memory=0",
        ])
        .await
        .assert_successful();
    fixture
        .app
        .app()
        .scope(async {
            assert!(
                search
                    .clone()
                    .only_trashed()
                    .get()
                    .await
                    .unwrap()
                    .is_empty()
            );
        })
        .await;
    fixture
        .app
        .artisan(["scout:flush", "Article"])
        .await
        .assert_successful();
    fixture
        .app
        .app()
        .scope(async {
            assert!(search.keys().await.unwrap().is_empty());
        })
        .await;
    fixture
        .app
        .artisan(["scout:delete-index", "scout_articles_index"])
        .await
        .assert_successful();
    config
        .set("scout.typesense.client-settings.api_key", json!("invalid"))
        .unwrap();
    fixture
        .app
        .app()
        .scope(async { assert!(search.keys().await.is_err()) })
        .await;
}

#[tokio::test]
async fn scout_typesense_application_and_native_vector_search() {
    let Ok(port) = std::env::var("TEST_TYPESENSE_PORT") else {
        assert!(std::env::var_os("REQUIRE_TYPESENSE").is_none());
        return;
    };
    let key = std::env::var("TEST_TYPESENSE_KEY").unwrap();
    let mut fixture = Fixture::new(true).await;
    let config = fixture.app.app().config().unwrap();
    config.set("scout.driver", json!("typesense")).unwrap();
    config.set("scout.prefix", json!("vectors_")).unwrap();
    config.set("scout.queue", json!(true)).unwrap();
    config.set("scout.typesense", json!({
        "client-settings":{"api_key":key,"nodes":[{"host":"127.0.0.1","port":port}]},
        "model-settings":{
            (std::any::type_name::<Article>()):{
                "collection-schema":{"fields":[{"name":"title","type":"string","facet":true}]},
                "search-parameters":{"query_by":"title"},
                "embedding":{"attribute":"meaning_vector","dimensions":2}
            }
        }
    })).unwrap();
    fixture
        .app
        .app()
        .scope(async {
            fixture
                .article(1, "Train travel and railway vacations", "published")
                .save()
                .await
                .unwrap();
            fixture
                .article(2, "unrelated sink plumbing", "published")
                .save()
                .await
                .unwrap();
        })
        .await;
    for _ in 0..2 {
        fixture
            .app
            .artisan([
                "queue:work",
                "database",
                "--queue=scout",
                "--once",
                "--sleep=0",
                "--memory=0",
            ])
            .await
            .assert_successful();
    }
    let search = fixture
        .search("journey")
        .within("vectors_scout_articles_index");
    fixture
        .app
        .app()
        .scope(async {
            let semantic = search.clone().semantic(Some(0.8)).unwrap();
            assert_eq!(ids(semantic.get().await.unwrap()), [1]);
            assert_eq!(
                ids(semantic
                    .clone()
                    .options(json!({"vector":[0.0,1.0]}))
                    .get()
                    .await
                    .unwrap()),
                [2]
            );
            assert!(
                semantic
                    .clone()
                    .options(json!({"vector":[1.0]}))
                    .get()
                    .await
                    .is_err()
            );
            assert!(
                semantic
                    .options(json!({"vector_query":"manual:([1.0,0.0])"}))
                    .get()
                    .await
                    .is_err()
            );
            assert!(
                search
                    .clone()
                    .semantic(Some(-0.1))
                    .unwrap()
                    .get()
                    .await
                    .is_err()
            );
        })
        .await;
    let response = fixture
        .app
        .get("/api/search/typesense/semantic")
        .await
        .unwrap();
    response.assert_ok();
    let response: Json = response.try_json().unwrap();
    assert_eq!(response["data"]["hits"][0]["document"]["id"], "1");
    assert!(
        response["data"]["hits"][0]["document"]
            .get("meaning_vector")
            .is_none()
    );
    assert!(response["data"]["hits"][0]["vector_distance"].is_number());
    fixture
        .app
        .artisan(["scout:delete-index", "Article"])
        .await
        .assert_successful();

    let Ok(native_model) = std::env::var("TEST_TYPESENSE_EMBEDDING_MODEL") else {
        return;
    };
    config
        .set("scout.prefix", json!("native_vectors_"))
        .unwrap();
    config.set("scout.queue", json!(false)).unwrap();
    config
        .set(
            "scout.typesense.model-settings",
            json!({
                (std::any::type_name::<Article>()):{
                    "collection-schema":{"fields":[
                        {"name":"title","type":"string","facet":true},
                        {"name":"provider_vector","type":"float[]","embed":{
                            "from":["title"],"model_config":{"model_name":native_model}
                        }}
                    ]},
                    "search-parameters":{"query_by":"title","query_by_weights":"2"},
                    "embedding":{"attribute":"provider_vector","driver":"typesense"}
                }
            }),
        )
        .unwrap();
    fixture
        .app
        .artisan(["scout:import", "Article"])
        .await
        .assert_successful();
    fixture
        .app
        .app()
        .scope(async {
            let name = "native_vectors_scout_articles_index";
            let semantic = fixture
                .search("railway holiday")
                .within(name)
                .semantic(None)
                .unwrap();
            assert_eq!(
                number(
                    &semantic
                        .first()
                        .await
                        .unwrap()
                        .unwrap()
                        .get_scout_key()
                        .unwrap()
                ),
                1
            );
            let hybrid = fixture
                .search("train trip")
                .within(name)
                .hybrid(1.0, 2.0, None)
                .unwrap();
            let page = hybrid.paginate(1, 1).await.unwrap();
            assert_eq!(number(&page.items()[0].get_scout_key().unwrap()), 1);
        })
        .await;
    fixture
        .app
        .artisan(["scout:delete-index", "Article"])
        .await
        .assert_successful();
}

#[tokio::test]
async fn scout_typesense_uses_node_paths_and_maps_grouped_results_after_failover() {
    use axum::{
        Router,
        body::{Body, to_bytes},
        extract::Request as ProxyRequest,
        http::StatusCode,
        response::Response as ProxyResponse,
    };
    use std::sync::atomic::{AtomicU16, AtomicUsize, Ordering};
    let Ok(real_port) = std::env::var("TEST_TYPESENSE_PORT") else {
        assert!(std::env::var_os("REQUIRE_TYPESENSE").is_none());
        return;
    };
    let key = std::env::var("TEST_TYPESENSE_KEY").unwrap();
    let mut servers = Vec::new();
    let nearest_status = Arc::new(AtomicU16::new(503));
    let nearest_calls = Arc::new(AtomicUsize::new(0));
    let backup_calls = Arc::new(AtomicUsize::new(0));
    let backup_status = Arc::new(AtomicU16::new(200));
    for (status, calls) in [
        (nearest_status.clone(), nearest_calls.clone()),
        (backup_status, backup_calls.clone()),
    ] {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let factory = openrust::http::client::Factory::new().unwrap();
        let base = format!("http://127.0.0.1:{real_port}");
        let router = Router::new().fallback(move |incoming: ProxyRequest| {
            let (base, status, calls, factory) =
                (base.clone(), status.clone(), calls.clone(), factory.clone());
            async move {
                let (request, body) = incoming.into_parts();
                let Some(path) = request
                    .uri
                    .path_and_query()
                    .and_then(|path| path.as_str().strip_prefix("/search-api/"))
                else {
                    return ProxyResponse::builder()
                        .status(404)
                        .body(Body::empty())
                        .unwrap();
                };
                calls.fetch_add(1, Ordering::SeqCst);
                let code = status.load(Ordering::SeqCst);
                if code != 200 {
                    return ProxyResponse::builder()
                        .status(code)
                        .body(Body::empty())
                        .unwrap();
                }
                let mut outgoing = factory.pending_request().without_redirecting();
                if let Some(key) = request.headers.get("x-typesense-api-key") {
                    outgoing = outgoing.with_header(
                        axum::http::HeaderName::from_static("x-typesense-api-key"),
                        key.clone(),
                    );
                }
                if let Some(content_type) = request.headers.get("content-type") {
                    outgoing = outgoing.with_body(
                        to_bytes(body, 1024 * 1024).await.unwrap(),
                        content_type.clone(),
                    );
                }
                let response = outgoing
                    .send(request.method, &format!("{base}/{path}"))
                    .await
                    .unwrap();
                ProxyResponse::builder()
                    .status(response.status())
                    .body(Body::from(response.body().unwrap()))
                    .unwrap()
            }
        });
        let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        servers.push((port, server));
    }
    // 释放端口，以便连接该节点时收到拒绝。
    let dead = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let dead_port = dead.local_addr().unwrap().port();
    drop(dead);

    let mut fixture = Fixture::new(true).await;
    fixture
        .manager
        .register::<GroupedArticle>(fixture.app.app(), "GroupedArticle")
        .await
        .unwrap();
    let config = fixture.app.app().config().unwrap();
    config.set("scout.driver", json!("typesense")).unwrap();
    config.set("scout.prefix", json!("network_")).unwrap();
    config.set("scout.typesense.client-settings", json!({
        "api_key":key,
        "nearest_node":{"host":"127.0.0.1","port":servers[0].0,"path":"/search-api"},
        "nodes":[{"host":"127.0.0.1","port":dead_port}, {"host":"127.0.0.1","port":servers[1].0,"path":"/search-api/"}],
        "num_retries":2,"connection_timeout_seconds":0.2,"healthcheck_interval_seconds":2,"retry_interval_seconds":0
    })).unwrap();
    let records = [
        (1, "Rust first", 10),
        (2, "Rust second", 10),
        (3, "Rust last", 20),
    ]
    .map(|(id, title, category)| {
        [
            ("id".into(), id.into()),
            ("title".into(), title.into()),
            ("status".into(), "published".into()),
            ("category".into(), category.into()),
        ]
        .into()
    });
    fixture
        .db
        .table("scout_articles")
        .insert(&records)
        .await
        .unwrap();
    fixture
        .app
        .artisan(["scout:import", "GroupedArticle"])
        .await
        .assert_successful();
    assert_eq!(nearest_calls.load(Ordering::SeqCst), 1);
    let search = fixture
        .app
        .app()
        .scope(async {
            GroupedArticle::search("Rust")
                .unwrap()
                .order_by("category", "asc")
        })
        .await;
    fixture
        .app
        .app()
        .scope(async {
            use futures_util::TryStreamExt as _;
            let raw = search.clone().paginate_raw(1, 1).await.unwrap();
            assert_eq!(
                raw.results().raw["grouped_hits"][0]["hits"]
                    .as_array()
                    .unwrap()
                    .len(),
                2
            );
            assert_eq!(raw.results().total, 2);
            let page = search.paginate(1, 2).await.unwrap();
            assert_eq!(page.items()[0].get_scout_key().unwrap(), 3_i64.into());
            let cursor = search.cursor().try_collect::<Vec<_>>().await.unwrap();
            assert_eq!(cursor.len(), 2);
        })
        .await;
    assert_eq!(nearest_calls.load(Ordering::SeqCst), 1);
    assert!(backup_calls.load(Ordering::SeqCst) > 0);

    nearest_status.store(200, Ordering::SeqCst);
    tokio::time::sleep(std::time::Duration::from_millis(2100)).await;
    fixture
        .app
        .app()
        .scope(async {
            assert_eq!(search.keys().await.unwrap().len(), 2);
        })
        .await;
    assert!(nearest_calls.load(Ordering::SeqCst) > 1);
    let backup_before = backup_calls.load(Ordering::SeqCst);
    nearest_status.store(StatusCode::UNAUTHORIZED.as_u16(), Ordering::SeqCst);
    fixture
        .app
        .app()
        .scope(async {
            assert!(search.keys().await.is_err());
        })
        .await;
    assert_eq!(backup_calls.load(Ordering::SeqCst), backup_before);
    nearest_status.store(503, Ordering::SeqCst);
    config
        .set("scout.typesense.import_action", json!("create"))
        .unwrap();
    fixture
        .app
        .artisan(["scout:import", "GroupedArticle"])
        .await
        .assert_exit_code(1);
    assert_eq!(backup_calls.load(Ordering::SeqCst), backup_before);
    nearest_status.store(200, Ordering::SeqCst);
    fixture
        .app
        .artisan(["scout:delete-index", "GroupedArticle"])
        .await
        .assert_successful();
    for (_, server) in servers {
        server.abort();
    }
}

#[tokio::test]
async fn scout_algolia_uses_the_http_contract_for_artisan_worker_and_pagination() {
    use axum::{
        Router,
        body::to_bytes,
        extract::{Request as WireRequest, State},
        http::{Method, StatusCode},
        response::IntoResponse as _,
    };
    type Calls = Arc<Mutex<Vec<(Method, String, Json)>>>;
    let calls: Calls = Arc::default();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/search-mock", listener.local_addr().unwrap());
    let app = Router::new()
        .fallback(
            |State(calls): State<Calls>, request: WireRequest| async move {
                let (request, body) = request.into_parts();
                if request.headers["x-algolia-application-id"] != "LOCAL123"
                    || request.headers["x-algolia-api-key"] != "algolia-fixture"
                {
                    return StatusCode::UNAUTHORIZED.into_response();
                }
                let body = to_bytes(body, 1024 * 1024).await.unwrap();
                let body: Json = if body.is_empty() {
                    Json::Null
                } else {
                    serde_json::from_slice(&body).unwrap()
                };
                let path = request.uri.path();
                calls
                    .lock()
                    .unwrap()
                    .push((request.method, path.to_owned(), body.clone()));
                if path.ends_with("/query") {
                    if path.contains("/missing/") {
                        return StatusCode::NOT_FOUND.into_response();
                    }
                    let hits = [
                        json!({"objectID":"2","_rankingInfo":{"nbTypos":0}}),
                        json!({"objectID":"1","_rankingInfo":{"nbTypos":1}}),
                    ];
                    let size = body["hitsPerPage"].as_u64().unwrap_or(2) as usize;
                    let offset = body["page"].as_u64().unwrap_or(0) as usize * size;
                    let hits = hits.into_iter().skip(offset).take(size).collect::<Vec<_>>();
                    return axum::Json(json!({"hits": hits,"nbHits":2})).into_response();
                }
                axum::Json(json!({"taskID":7})).into_response()
            },
        )
        .with_state(calls.clone());
    let service = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let mut fixture = Fixture::new(true).await;
    let config = fixture.app.app().config().unwrap();
    config.set("scout.driver", json!("algolia")).unwrap();
    config.set("scout.prefix", json!("test_")).unwrap();
    config
        .set(
            "scout.algolia",
            json!({
                "base_url":base,"id":"LOCAL123","secret":"algolia-fixture","batch_size":1,
                "index-settings":{"Article":{"attributesForFaceting":["status"]}}
            }),
        )
        .unwrap();
    let mut first = fixture.article(1, "Rust guide", "published");
    let mut second = fixture.article(2, "Rust book", "published");
    fixture
        .app
        .app()
        .scope(async {
            first.save().await.unwrap();
            second.save().await.unwrap();
            let results = fixture.search("rust").get().await.unwrap();
            assert_eq!(number(&results[0].get_scout_key().unwrap()), 2);
            assert_eq!(results[0].scout_metadata()["_rankingInfo"]["nbTypos"], 0);
            assert!(
                fixture
                    .search("rust")
                    .where_in("id", vec![])
                    .keys()
                    .await
                    .unwrap()
                    .is_empty()
            );
            assert!(
                fixture
                    .search("rust")
                    .within("missing")
                    .keys()
                    .await
                    .unwrap()
                    .is_empty()
            );
        })
        .await;
    let response = fixture.app.get("/api/search/algolia?hits=2").await.unwrap();
    response.assert_ok();
    let response: Json = response.try_json().unwrap();
    assert_eq!(response["data"]["hits"][0]["objectID"], "1");
    assert_eq!(response["total"], 2);
    assert_eq!(response["current_page"], 2);
    fixture
        .app
        .artisan(["scout:index", "Article"])
        .await
        .assert_successful();
    fixture
        .app
        .artisan(["scout:import", "Article"])
        .await
        .assert_successful();
    fixture
        .app
        .artisan(["scout:sync-index-settings", "--driver=algolia"])
        .await
        .assert_successful();
    config.set("scout.queue", json!(true)).unwrap();
    fixture
        .app
        .app()
        .scope(second.force_delete())
        .await
        .unwrap();
    fixture
        .app
        .artisan([
            "queue:work",
            "database",
            "--queue=scout",
            "--once",
            "--sleep=0",
            "--memory=0",
        ])
        .await
        .assert_successful();
    fixture
        .app
        .artisan(["scout:flush", "Article"])
        .await
        .assert_successful();
    fixture
        .app
        .artisan(["scout:delete-index", "scout_articles_index"])
        .await
        .assert_successful();
    config
        .set("scout.algolia.secret", json!("invalid"))
        .unwrap();
    fixture
        .app
        .app()
        .scope(async {
            assert!(fixture.search("rust").keys().await.is_err());
        })
        .await;
    let calls = calls.lock().unwrap();
    assert!(calls.iter().any(|(_, path, body)| path.ends_with("/query")
        && body["page"] == 1 && body["hitsPerPage"] == 1
        && body["filters"] == r"visible:true AND __soft_deleted:'0' AND NOT status:'O\'Reilly' AND (objectID:'1' OR objectID:'2')"));
    assert!(
        calls
            .iter()
            .any(|(method, path, body)| method == Method::PUT
                && path.ends_with("/settings")
                && body["attributesForFaceting"]
                    == json!(["status", "filterOnly(__soft_deleted)"]))
    );
    assert!(calls.iter().any(|(_, path, body)| path.ends_with("/batch")
        && body["requests"] == json!([{"action":"deleteObject","body":{"objectID":"2"}}])));
    assert!(calls.iter().any(|(_, path, body)| path.ends_with("/batch")
        && body["requests"][0]["body"]["objectID"] == "1"
        && body["requests"][0]["body"]["__soft_deleted"] == 0));
    assert!(calls.iter().any(|(_, path, _)| path.ends_with("/clear")));
    assert!(
        calls
            .iter()
            .any(|(method, path, _)| method == Method::DELETE
                && path == "/search-mock/1/indexes/test_scout_articles_index")
    );
    service.abort();
}

#[tokio::test]
async fn scout_algolia_routes_retries_through_the_configured_hosts() {
    use axum::{
        Router,
        body::to_bytes,
        extract::Request as WireRequest,
        http::{Method, StatusCode},
        response::IntoResponse as _,
    };
    use std::sync::atomic::{AtomicU16, Ordering};
    use std::time::Duration;

    type Calls = Arc<Mutex<Vec<(Method, String, Json)>>>;
    async fn service(
        status: Arc<AtomicU16>,
        calls: Calls,
    ) -> (String, tokio::task::JoinHandle<()>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/algolia", listener.local_addr().unwrap());
        let router = Router::new().fallback(move |request: WireRequest| {
            let status = status.clone();
            let calls = calls.clone();
            async move {
                let (request, body) = request.into_parts();
                assert_eq!(request.headers["x-algolia-application-id"], "LOCAL123");
                assert_eq!(request.headers["x-algolia-api-key"], "test-algolia-key");
                let body = to_bytes(body, 1024 * 1024).await.unwrap();
                let body = if body.is_empty() {
                    Json::Null
                } else {
                    serde_json::from_slice(&body).unwrap()
                };
                let path = request.uri.path().to_owned();
                calls
                    .lock()
                    .unwrap()
                    .push((request.method, path.clone(), body));
                let code = status.load(Ordering::SeqCst);
                if code == 429 {
                    status.store(200, Ordering::SeqCst);
                    return (StatusCode::TOO_MANY_REQUESTS, [("retry-after", "1")]).into_response();
                }
                if code == 201 {
                    tokio::time::sleep(Duration::from_millis(1500)).await;
                }
                if code >= 400 {
                    return StatusCode::from_u16(code).unwrap().into_response();
                }
                let result = if path.ends_with("/query") {
                    json!({"hits":[{"objectID":"1"}],"nbHits":1})
                } else {
                    json!({"taskID":1})
                };
                axum::Json(result).into_response()
            }
        });
        let task = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        (url, task)
    }

    let primary = Arc::new(AtomicU16::new(429));
    let backup = Arc::new(AtomicU16::new(200));
    let primary_calls: Calls = Arc::default();
    let backup_calls: Calls = Arc::default();
    let (primary_url, primary_server) = service(primary.clone(), primary_calls.clone()).await;
    let (backup_url, backup_server) = service(backup.clone(), backup_calls.clone()).await;

    let mut fixture = Fixture::new(true).await;
    let config = fixture.app.app().config().unwrap();
    config.set("scout.driver", json!("algolia")).unwrap();
    config
        .set(
            "scout.algolia",
            json!({
                "base_url":primary_url, "fallback_urls":[backup_url],
                "id":"LOCAL123", "secret":"test-algolia-key", "connect_timeout":1,
                "read_timeout":1, "write_timeout":3, "max_rate_limit_retries":1,
            }),
        )
        .unwrap();
    let search = fixture.search("rust").within("transport");
    let query = || search.keys();

    let retry_start = std::time::Instant::now();
    assert_eq!(fixture.app.app().scope(query()).await.unwrap().len(), 1);
    assert!(retry_start.elapsed() >= Duration::from_secs(1));
    assert_eq!(primary_calls.lock().unwrap().len(), 2);
    assert!(backup_calls.lock().unwrap().is_empty());
    {
        let retries = primary_calls.lock().unwrap();
        assert_eq!(retries[0], retries[1]);
    }

    primary.store(201, Ordering::SeqCst);
    assert_eq!(fixture.app.app().scope(query()).await.unwrap().len(), 1);
    assert_eq!(backup_calls.lock().unwrap().len(), 1);
    fixture
        .app
        .artisan(["scout:delete-index", "transport"])
        .await
        .assert_successful();
    assert_eq!(primary_calls.lock().unwrap().len(), 4);
    assert_eq!(backup_calls.lock().unwrap().len(), 1);

    primary.store(401, Ordering::SeqCst);
    assert!(fixture.app.app().scope(query()).await.is_err());
    assert_eq!(backup_calls.lock().unwrap().len(), 1);

    primary.store(503, Ordering::SeqCst);
    assert_eq!(fixture.app.app().scope(query()).await.unwrap().len(), 1);
    let failed_primary = primary_calls.lock().unwrap().len();
    assert_eq!(fixture.app.app().scope(query()).await.unwrap().len(), 1);
    assert_eq!(primary_calls.lock().unwrap().len(), failed_primary);
    fixture
        .app
        .artisan(["scout:delete-index", "transport"])
        .await
        .assert_successful();
    assert_eq!(
        backup_calls.lock().unwrap().last().unwrap().0,
        Method::DELETE
    );

    backup.store(503, Ordering::SeqCst);
    assert!(fixture.app.app().scope(query()).await.is_err());
    primary.store(200, Ordering::SeqCst);
    assert_eq!(fixture.app.app().scope(query()).await.unwrap().len(), 1);
    assert_eq!(primary_calls.lock().unwrap().len(), failed_primary + 1);

    primary_server.abort();
    backup_server.abort();
}

#[tokio::test]
async fn scout_turbopuffer_uses_the_http_contract_for_artisan_worker_and_pagination() {
    use axum::{
        Router,
        body::to_bytes,
        extract::{Request as WireRequest, State},
        http::{Method, StatusCode},
        response::IntoResponse as _,
    };
    #[derive(Default)]
    struct Namespace {
        requests: Vec<(Method, String, Json)>,
        rows: BTreeMap<u64, Json>,
        fail_next_query: bool,
        rejected_queries: usize,
    }
    let namespace = Arc::new(Mutex::new(Namespace::default()));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/test", listener.local_addr().unwrap());
    let app = Router::new()
        .fallback(
            |State(namespace): State<Arc<Mutex<Namespace>>>, request: WireRequest| async move {
                let (request, body) = request.into_parts();
                if request
                    .headers
                    .get("authorization")
                    .and_then(|value| value.to_str().ok())
                    != Some("Bearer local-scout-fixture")
                {
                    return StatusCode::UNAUTHORIZED.into_response();
                }
                let body = to_bytes(body, 1024 * 1024).await.unwrap();
                let body: Json = if body.is_empty() {
                    Json::Null
                } else {
                    serde_json::from_slice(&body).unwrap()
                };
                let path = request.uri.path();
                let mut namespace = namespace.lock().unwrap();
                namespace
                    .requests
                    .push((request.method.clone(), path.to_owned(), body.clone()));
                if path.ends_with("/query") && std::mem::take(&mut namespace.fail_next_query) {
                    namespace.rejected_queries += 1;
                    return StatusCode::TOO_MANY_REQUESTS.into_response();
                }
                if request.method == Method::DELETE {
                    namespace.rows.clear();
                    return StatusCode::OK.into_response();
                }
                if !path.ends_with("/query") {
                    for row in body["upsert_rows"].as_array().into_iter().flatten() {
                        namespace
                            .rows
                            .insert(row["id"].as_u64().unwrap(), row.clone());
                    }
                    for id in body["deletes"].as_array().into_iter().flatten() {
                        namespace.rows.remove(&id.as_u64().unwrap());
                    }
                    return StatusCode::OK.into_response();
                }
                if namespace.rows.is_empty() {
                    return StatusCode::NOT_FOUND.into_response();
                }
                let rows: Vec<_> = namespace
                    .rows
                    .values()
                    .filter(|row| row["__soft_deleted"] == 0)
                    .collect();
                if body.get("aggregate_by").is_some() {
                    return axum::Json(json!({"aggregations":{"count":rows.len()}}))
                        .into_response();
                }
                if body.get("queries").is_some() || body["rank_by"][1] == "ANN" {
                    let rows = rows
                        .into_iter()
                        .map(|row| json!({"id":row["id"],"$dist":0.1}))
                        .collect::<Vec<_>>();
                    return axum::Json(if body.get("queries").is_some() {
                        json!({"results":[{"rows":rows}]})
                    } else {
                        json!({"rows":rows})
                    })
                    .into_response();
                }
                let page: Vec<_> = rows
                    .into_iter()
                    .skip(body["offset"].as_u64().unwrap_or(0) as usize)
                    .take(body["limit"].as_u64().unwrap() as usize)
                    .collect();
                axum::Json(json!({"rows":page})).into_response()
            },
        )
        .with_state(namespace.clone());
    let service = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

    let mut fixture = Fixture::new(true).await;
    let config = fixture.app.app().config().unwrap();
    config.set("scout.driver", json!("turbopuffer")).unwrap();
    config.set("scout.prefix", json!("puffer.")).unwrap();
    config
        .set(
            "scout.turbopuffer",
            json!({
                "base_url":base,"api_key":"local-scout-fixture","retries":1,
                "model-settings":{(std::any::type_name::<Article>()):{
                    "searchable-attributes":{"title":3},
                    "schema":{"visible":"bool"}
                }}
            }),
        )
        .unwrap();
    fixture
        .app
        .artisan(["scout:index", "Article"])
        .await
        .assert_successful()
        .expects_output(
            "   INFO  Turbopuffer 命名空间 `puffer.scout_articles_index` 将在首次同步时创建",
        );
    assert!(namespace.lock().unwrap().requests.is_empty());
    let search = fixture.search("rust").within("puffer.scout_articles_index");
    fixture
        .app
        .app()
        .scope(async {
            assert!(search.keys().await.unwrap().is_empty());
        })
        .await;

    let mut first = fixture.article(1, "Rust guide", "published");
    let mut second = fixture.article(2, "Rust book", "published");
    first.with_scout_metadata("visible", true);
    second.with_scout_metadata("visible", true);
    fixture
        .app
        .app()
        .scope(async {
            first.save().await.unwrap();
            second.save().await.unwrap();
        })
        .await;
    let response = fixture
        .app
        .get("/api/search/turbopuffer?hits=2")
        .await
        .unwrap();
    response.assert_ok();
    let response: Json = response.try_json().unwrap();
    assert_eq!(response["data"]["rows"][0]["id"], 2);
    assert_eq!(response["total"], 2);
    assert_eq!(response["current_page"], 2);
    fixture
        .app
        .app()
        .scope(async {
            assert_eq!(ids(search.clone().take(1).get().await.unwrap()), [1]);
            assert!(
                search
                    .clone()
                    .order_by("title", "asc")
                    .keys()
                    .await
                    .is_err()
            );
        })
        .await;
    config
        .set(
            "scout.turbopuffer.model-settings",
            json!({
                (std::any::type_name::<Article>()):{
                    "searchable-attributes":["title"],
                    "embedding":{"attribute":"vector_data","dimensions":2}
                }
            }),
        )
        .unwrap();
    fixture
        .app
        .artisan(["scout:import", "Article"])
        .await
        .assert_successful();
    namespace.lock().unwrap().fail_next_query = true;
    fixture
        .app
        .app()
        .scope(async {
            use futures_util::TryStreamExt as _;
            let semantic = search
                .clone()
                .semantic(None)
                .unwrap()
                .options(json!({"vector":[1.0,0.0]}));
            let hits = semantic.clone().get().await.unwrap();
            assert_eq!(
                hits.first().unwrap().scout_metadata()["_turbopuffer_dist"],
                0.1
            );
            assert_eq!(
                semantic
                    .cursor()
                    .try_collect::<Vec<_>>()
                    .await
                    .unwrap()
                    .len(),
                2
            );
            let hybrid = search
                .clone()
                .hybrid(1.0, 2.0, None)
                .unwrap()
                .options(json!({"consistency":{"level":"strong"},"vector_encoding":"float"}));
            let page = hybrid.paginate_raw(1, 2).await.unwrap();
            assert_eq!(page.results().raw["rows"][0]["id"], 2);
            assert_eq!(page.results().total, 2);
            assert!(
                search
                    .clone()
                    .semantic(Some(0.8))
                    .unwrap()
                    .keys()
                    .await
                    .is_err()
            );
            assert!(
                search
                    .clone()
                    .semantic(None)
                    .unwrap()
                    .options(json!({"vector":[1.0]}))
                    .keys()
                    .await
                    .is_err()
            );
        })
        .await;
    config.set("scout.turbopuffer.model-settings", json!({
        (std::any::type_name::<Article>()):{
            "searchable-attributes":["title"],
            "schema":{"title":{"type":"string","embed":{"model":"fixture-model","attribute":"generated_vector"}}},
            "embedding":{"attribute":"title","driver":"turbopuffer"}
        }
    })).unwrap();
    first.with_scout_metadata("generated_vector", json!([1.0, 0.0]));
    fixture
        .app
        .app()
        .scope(async {
            first.searchable_sync().await.unwrap();
            assert_eq!(
                search
                    .clone()
                    .semantic(None)
                    .unwrap()
                    .keys()
                    .await
                    .unwrap()
                    .len(),
                2
            );
        })
        .await;
    fixture.app.app().scope(first.delete()).await.unwrap();
    config.set("scout.queue", json!(true)).unwrap();
    fixture
        .app
        .app()
        .scope(second.force_delete())
        .await
        .unwrap();
    fixture
        .app
        .artisan([
            "queue:work",
            "database",
            "--queue=scout",
            "--once",
            "--sleep=0",
            "--memory=0",
        ])
        .await
        .assert_successful();
    fixture
        .app
        .artisan(["scout:flush", "Article"])
        .await
        .assert_successful();
    fixture
        .app
        .artisan(["scout:delete-index", "scout_articles_index"])
        .await
        .assert_successful();
    config
        .set("scout.turbopuffer.api_key", json!("invalid"))
        .unwrap();
    fixture
        .app
        .app()
        .scope(async {
            assert!(search.keys().await.is_err());
        })
        .await;

    let wire = namespace.lock().unwrap();
    assert_eq!(wire.rejected_queries, 1);
    let app_rank = json!(["vector_data", "ANN", [1.0, 0.0]]);
    assert!(
        wire.requests
            .windows(2)
            .any(|pair| { pair[0].2["rank_by"] == app_rank && pair[0] == pair[1] })
    );
    assert!(wire.requests.iter().any(|(_, _, body)| {
        body["upsert_rows"][0]["vector_data"] == json!([1.0, 0.0])
            && body["schema"]["vector_data"] == json!({"type":"[2]f32","ann":true})
    }));
    assert!(wire.requests.iter().any(|(_, _, body)| {
        body["rerank_by"] == json!(["RRF",{"weights":[1.0,2.0]}])
            && body["consistency"]["level"] == "strong"
            && body["vector_encoding"] == "float"
            && body["queries"][1]["limit"] == 2
            && body["queries"][1].get("consistency").is_none()
    }));
    assert!(
        wire.requests
            .iter()
            .any(|(_, _, body)| body["rank_by"] == json!(["title", "ANN", ["Embed", "rust"]]))
    );
    assert!(wire.requests.iter().any(|(_, _, body)| {
        body["schema"]["title"]["embed"]["attribute"] == "generated_vector"
            && body["upsert_rows"][0].get("generated_vector").is_none()
    }));
    let write = &wire
        .requests
        .iter()
        .find(|(_, _, body)| body.get("upsert_rows").is_some())
        .unwrap()
        .2;
    assert_eq!(
        write["schema"]["title"],
        json!({"type":"string","full_text_search":true})
    );
    assert_eq!(write["schema"]["__soft_deleted"], "int");
    let query = &wire
        .requests
        .iter()
        .find(|(_, _, body)| body["offset"] == 1)
        .unwrap()
        .2;
    assert_eq!(
        query["rank_by"],
        json!(["Product", 3.0, ["title", "BM25", "rust"]])
    );
    assert_eq!(
        query["filters"],
        json!([
            "And",
            [
                ["__soft_deleted", "Eq", 0],
                ["id", "In", [1, 2]],
                ["visible", "Eq", true]
            ]
        ])
    );
    assert_eq!(query["include_attributes"], json!(["title", "id"]));
    let count = &wire
        .requests
        .iter()
        .find(|(_, _, body)| body.get("aggregate_by").is_some())
        .unwrap()
        .2;
    assert_eq!(
        count["filters"][1][1],
        json!(["title", "ContainsAnyToken", "rust"])
    );
    assert_eq!(count["consistency"]["level"], "strong");
    assert!(
        wire.requests
            .iter()
            .any(|(_, _, body)| body["upsert_rows"][0]["__soft_deleted"] == 1)
    );
    assert!(
        wire.requests
            .iter()
            .any(|(_, _, body)| body["deletes"] == json!([2]))
    );
    assert!(wire.requests.iter().all(|(_, path, _)| path.starts_with("/test/v2/namespaces/puffer.scout_articles_index")));
    service.abort();
}

#[tokio::test]
async fn collection_search_filters_maps_callbacks_soft_deletes_pages_and_native_http() {
    use futures_util::TryStreamExt as _;
    let mut f = Fixture::new(true).await;
    for (id, title, status) in [
        (1, "Rust Guide", "published"),
        (2, "Trust in Rust", "published"),
        (3, "draft Rust", "draft"),
        (4, "Database 中文", "published"),
    ] {
        f.article(id, title, status).save().await.unwrap();
    }
    assert_eq!(ids(f.search("RUST").get().await.unwrap()), vec![2, 1]);
    assert_eq!(
        ids(f
            .search("rust")
            .r#where("category", "=", 1_i64)
            .get()
            .await
            .unwrap()),
        vec![1]
    );
    assert_eq!(
        ids(f
            .search("")
            .where_in("id", vec![1_i64.into(), 4_i64.into()])
            .where_not_in("id", vec![4_i64.into()])
            .get()
            .await
            .unwrap()),
        vec![1]
    );
    assert_eq!(ids(f.search("中文").get().await.unwrap()), vec![4]);
    assert_eq!(
        ids(f
            .search(r"\u4e2d")
            .order_by("id", "asc")
            .get()
            .await
            .unwrap()),
        vec![1, 2, 4]
    );
    assert_eq!(ids(f.search("").take(1).get().await.unwrap()), vec![4]);
    let page = f
        .search("rust")
        .order_by("id", "asc")
        .take(1)
        .paginate(1, 2)
        .await
        .unwrap();
    assert_eq!(page.total(), 2);
    assert_eq!(number(&page.items()[0].get_scout_key().unwrap()), 2);
    assert!(!page.has_more_pages());
    let page = f.search("rust").simple_paginate(1, 1).await.unwrap();
    assert!(page.has_more_pages());
    assert_eq!(f.search("absent").paginate(2, 1).await.unwrap().total(), 0);
    assert!(f.search("rust").paginate(0, 1).await.is_err());
    assert_eq!(
        ids(f
            .search("rust")
            .order_by("id", "asc")
            .cursor()
            .try_collect::<Vec<_>>()
            .await
            .unwrap()),
        vec![1, 2]
    );
    let filtered = f
        .search("rust")
        .query(|mut query| {
            query.r#where("id", "=", 1_i64);
            Ok(query)
        })
        .get()
        .await
        .unwrap();
    assert_eq!(ids(filtered), vec![1]);
    let callback = f
        .search("")
        .where_in("id", vec![1_i64.into()])
        .callback(|mut query| {
            query.r#where("id", "=", 4_i64);
            Ok(query)
        })
        .get()
        .await
        .unwrap();
    assert_eq!(ids(callback), vec![4]);
    let raw = f.search("rust").with_raw_results(|mut results| {
        results.ids.reverse();
        Ok(results)
    });
    assert_eq!(ids(raw.get().await.unwrap()), vec![1, 2]);
    assert_eq!(
        raw.keys()
            .await
            .unwrap()
            .iter()
            .map(number)
            .collect::<Vec<_>>(),
        vec![2, 1]
    );
    let mapped_page = f.search("rust").with_raw_results(|mut results| {
        results.total = 0;
        Ok(results)
    });
    assert_eq!(mapped_page.paginate(1, 1).await.unwrap().total(), 2);
    assert!(
        mapped_page
            .simple_paginate(1, 1)
            .await
            .unwrap()
            .has_more_pages()
    );
    let capped = f
        .search("rust")
        .take(1)
        .query(Ok)
        .paginate(1, 1)
        .await
        .unwrap();
    assert_eq!(capped.total(), 1);
    let string_keys = f.search("rust").with_raw_results(|mut results| {
        results.ids = results
            .ids
            .into_iter()
            .map(|key| number(&key).to_string().into())
            .collect();
        Ok(results)
    });
    assert_eq!(ids(string_keys.get().await.unwrap()), vec![2, 1]);
    assert_eq!(
        ids(string_keys.cursor().try_collect::<Vec<_>>().await.unwrap()),
        vec![2, 1]
    );
    assert!(f.search("").semantic(None).is_err());
    assert!(
        f.search("rust")
            .semantic(None)
            .unwrap()
            .get()
            .await
            .is_err()
    );
    assert!(f.search("rust").hybrid(0.0, 1.0, None).is_err());
    assert!(
        f.search("rust")
            .hybrid(1.0, 1.0, None)
            .unwrap()
            .get()
            .await
            .is_err()
    );
    f.app
        .get("/api/search")
        .await
        .unwrap()
        .assert_ok()
        .assert_exact_json(json!({"total":2,"title":"Rust Guide"}));
    let mut article = Article::query_on(&f.db).find(1_i64).await.unwrap().unwrap();
    article.delete().await.unwrap();
    assert_eq!(ids(f.search("rust").get().await.unwrap()), vec![2]);
    assert_eq!(
        ids(f.search("rust").with_trashed().get().await.unwrap()),
        vec![2, 1]
    );
    assert_eq!(
        ids(f.search("rust").only_trashed().get().await.unwrap()),
        vec![1]
    );
    article.restore().await.unwrap();
    assert_eq!(ids(f.search("rust").get().await.unwrap()), vec![2, 1]);
    assert!(f.search("  ").get().await.unwrap().is_empty());
    for (operator, bound, expected) in [
        (">", 2_i64, vec![4]),
        ("<", 2, vec![1]),
        (">=", 2, vec![2, 4]),
        ("<=", 2, vec![1, 2]),
        ("!=", 2, vec![1, 4]),
    ] {
        assert_eq!(
            ids(f
                .search("")
                .r#where("id", operator, bound)
                .order_by("id", "asc")
                .get()
                .await
                .unwrap()),
            expected
        );
    }
    f.article(5, "Agent 0", "published").save().await.unwrap();
    f.article(6, "Agent 00", "published").save().await.unwrap();
    assert_eq!(ids(f.search("0").get().await.unwrap()), vec![6, 5]);
    let zero = f
        .search("0")
        .order_by("id", "asc")
        .paginate(1, 2)
        .await
        .unwrap();
    assert_eq!(zero.total(), 2);
    assert_eq!(number(&zero.items()[0].get_scout_key().unwrap()), 6);
    f.app
        .app()
        .config()
        .unwrap()
        .set("scout.driver", json!("null"))
        .unwrap();
    assert!(f.search("").get().await.unwrap().is_empty());
    f.app
        .app()
        .config()
        .unwrap()
        .set("scout.driver", json!("missing"))
        .unwrap();
    assert!(f.search("").get().await.is_err());
}
#[tokio::test]
async fn raw_engine_pages_preserve_provider_payload_and_pagination_contract() {
    let mut fixture = Fixture::new(true).await;
    fixture
        .article(1, "Rust Guide", "published")
        .save()
        .await
        .unwrap();
    fixture
        .article(2, "Trust in Rust", "published")
        .save()
        .await
        .unwrap();

    let response = fixture.app.get("/api/search/raw?hits=2").await.unwrap();
    response
        .assert_ok()
        .assert_json_path("current_page", json!(2))
        .assert_json_path("total", json!(2))
        .assert_json_path("from", json!(2))
        .assert_json_path("to", json!(2))
        .assert_json_path("data.results.0.title", json!("Trust in Rust"))
        .assert_json_path("data.provider", json!("fixture"))
        .assert_json_path("prev_page_url", json!("/api/search/raw?query=RUST&hits=1"));

    let adjusted = fixture.search("rust").with_raw_results(|mut results| {
        results.total = 1;
        results.raw = json!({"hits":results.raw["results"],"trace":{"id":"fixture"}});
        Ok(results)
    });
    let page = adjusted.paginate_raw(1, 1).await.unwrap();
    assert_eq!(page.pagination().total(), 1);
    assert_eq!(
        page.results().ids.iter().map(number).collect::<Vec<_>>(),
        [2]
    );
    assert_eq!(page.into_results().raw["trace"]["id"], "fixture");
    let page = adjusted.simple_paginate_raw(1, 1).await.unwrap();
    assert!(!page.pagination().has_more_pages());
    assert_eq!(
        serde_json::to_value(page).unwrap()["data"]["hits"][0]["id"],
        2
    );

    let filtered = fixture.search("rust").query(|mut query| {
        query.r#where("id", "=", 1_i64);
        Ok(query)
    });
    let numbered = filtered.paginate_raw(1, 1).await.unwrap();
    assert_eq!(numbered.pagination().total(), 1);
    assert_eq!(number(&numbered.results().ids[0]), 2);
    let simple = filtered.simple_paginate_raw(1, 1).await.unwrap();
    assert!(simple.pagination().has_more_pages());
    assert_eq!(number(&simple.results().ids[0]), 2);

    let rejected = fixture.search("rust").with_raw_results(|_| {
        Err(openrust_scout::Error::NotSupported(
            "fixture callback failed".into(),
        ))
    });
    assert_eq!(
        rejected.paginate_raw(1, 1).await.unwrap_err().to_string(),
        "fixture callback failed"
    );
    assert_eq!(
        rejected
            .simple_paginate_raw(1, 1)
            .await
            .unwrap_err()
            .to_string(),
        "fixture callback failed"
    );
    assert!(matches!(
        rejected.paginate_raw(0, 1).await,
        Err(openrust_scout::Error::Pagination(_))
    ));
    assert!(matches!(
        rejected.simple_paginate_raw(0, 1).await,
        Err(openrust_scout::Error::Pagination(_))
    ));

    let empty = fixture.search("absent").paginate_raw(1, 1).await.unwrap();
    assert_eq!(empty.pagination().total(), 0);
    assert!(empty.results().ids.is_empty());
    assert!(serde_json::to_value(empty).unwrap()["from"].is_null());
}

#[tokio::test]
async fn scout_postgres_trigram_options_rank_and_paginate_matches() {
    if std::env::var_os("TEST_SCOUT_TRIGRAM").is_none() {
        return;
    }
    let mut fixture = Fixture::new(true).await;
    assert_eq!(fixture.db.get_driver_name(), "pgsql");
    fixture
        .app
        .app()
        .config()
        .unwrap()
        .set("scout.driver", json!("database"))
        .unwrap();
    for (id, title) in [(1, "rustacean"), (2, "rustaceans"), (3, "other")] {
        fixture
            .article(id, title, "published")
            .save()
            .await
            .unwrap();
    }
    let typo = fixture
        .search("rustacan")
        .options(json!({"language":"simple","trigram":"title","rank":"ts_rank_cd"}));
    let Err(error) = typo.get().await else {
        panic!("未安装 pg_trgm 时搜索应返回配置错误");
    };
    assert!(error.to_string().contains("pg_trgm"), "{error}");
    fixture
        .db
        .statement("create extension pg_trgm", &[])
        .await
        .unwrap();

    let strict = fixture
        .search("rustacean")
        .options(json!({"language":"simple","trigram":"title"}));
    assert_eq!(ids(strict.get().await.unwrap()), [1]);
    assert!(strict.paginate(1, 2).await.unwrap().items().is_empty());
    let blended = strict.options(
        json!({"language":"simple","trigram":["title"],"trigram_mode":"blend","rank":"ts_rank_cd"}),
    );
    assert_eq!(ids(blended.clone().get().await.unwrap()), [1, 2]);
    assert_eq!(
        ids(blended.order_by("id", "desc").get().await.unwrap()),
        [2, 1]
    );
    let page = typo.paginate_raw(1, 2).await.unwrap();
    assert_eq!(page.pagination().total(), 2);
    assert_eq!(number(&page.results().ids[0]), 2);
    assert_eq!(
        ids(fixture
            .search("rustacean")
            .options(json!({"language":"simple","mode":"raw","rank":"ts_rank_cd"}))
            .get()
            .await
            .unwrap()),
        [1]
    );
    for option in [
        json!({"rank":"invalid"}),
        json!({"language":"invalid"}),
        json!({"trigram":[false]}),
        json!({"trigram_mode":"invalid"}),
    ] {
        assert!(matches!(
            fixture.search("rustacean").options(option).get().await,
            Err(openrust_scout::Error::InvalidConfiguration(_))
        ));
    }
    fixture
        .app
        .get("/api/search/trigram?page=2")
        .await
        .unwrap()
        .assert_ok()
        .assert_json_path("total", json!(2))
        .assert_json_path("current_page", json!(2))
        .assert_json_path("data.results.0.id", json!(2));
    fixture.db.statement(
        "alter table scout_articles alter column title type tsvector using to_tsvector('simple', title)",
        &[],
    ).await.unwrap();
    let stored = fixture
        .search("rustacean")
        .options(json!({"language":"simple","vector":true,"rank":"ts_rank_cd"}))
        .query(|query| Ok(query.select(["id"])));
    assert_eq!(ids(stored.get().await.unwrap()), [1]);
}

#[tokio::test]
async fn scout_database_driver_filters_ranks_and_paginates_in_sql() {
    let mut fixture = Fixture::new(true).await;
    if fixture.db.get_driver_name() != "sqlite" {
        fixture
            .db
            .get_schema_builder()
            .table("scout_articles", |table| {
                table.full_text(&["title"], None);
            })
            .await
            .unwrap();
    }
    fixture
        .app
        .app()
        .config()
        .unwrap()
        .set("scout.driver", json!("database"))
        .unwrap();
    for (id, title, status) in [
        (1, "Rust Guide", "published"),
        (2, "Rust Reference", "published"),
        (11, "History", "draft"),
        (12, "Other", "literal%prefix"),
        (13, "Other", "literalXprefix"),
    ] {
        fixture.article(id, title, status).save().await.unwrap();
    }

    let search = fixture.search("Rust").order_by("id", "asc");
    assert_eq!(ids(search.get().await.unwrap()), [1, 2]);
    if fixture.db.get_driver_name() == "mysql" {
        let boolean = fixture
            .search("+rust +guide")
            .options(json!({"mode":"boolean"}));
        assert_eq!(ids(boolean.get().await.unwrap()), [1]);
        let expanded = fixture.search("rust").options(json!({"expanded":true}));
        assert_eq!(ids(expanded.get().await.unwrap()), [2, 1]);
    }
    let filtered = search.clone().query(|mut query| {
        query.r#where("id", "=", 1_i64);
        Ok(query)
    });
    let page = filtered.paginate(1, 1).await.unwrap();
    assert_eq!(page.total(), 1);
    assert_eq!(number(&page.items()[0].get_scout_key().unwrap()), 1);
    let first = search.simple_paginate(1, 1).await.unwrap();
    assert!(first.has_more_pages());
    let second = search.paginate_raw(1, 2).await.unwrap();
    assert_eq!(second.pagination().total(), 2);
    assert_eq!(number(&second.results().ids[0]), 2);

    assert_eq!(ids(fixture.search("1").get().await.unwrap()), [1]);
    assert_eq!(ids(fixture.search("publ").get().await.unwrap()), [2, 1]);
    assert_eq!(ids(fixture.search("literal%").get().await.unwrap()), [12]);
    assert!(
        fixture
            .search("published")
            .r#where("category", "=", 9_i64)
            .get()
            .await
            .unwrap()
            .is_empty()
    );
    assert!(matches!(
        fixture.search("Rust").semantic(None).unwrap().get().await,
        Err(openrust_scout::Error::NotSupported(_))
    ));

    let mut article = Article::query_on(&fixture.db)
        .find(1_i64)
        .await
        .unwrap()
        .unwrap();
    article.delete().await.unwrap();
    assert_eq!(
        ids(search.clone().with_trashed().get().await.unwrap()),
        [1, 2]
    );
    assert_eq!(ids(search.clone().only_trashed().get().await.unwrap()), [1]);
    assert_eq!(
        ids(search
            .r#where("__soft_deleted", "=", 0_i64)
            .get()
            .await
            .unwrap()),
        [2]
    );
    article.restore().await.unwrap();
    fixture
        .app
        .get("/api/search")
        .await
        .unwrap()
        .assert_ok()
        .assert_exact_json(json!({"total":2,"title":"Rust Guide"}));

    fixture
        .app
        .artisan(["scout:import", "Article", "--fresh"])
        .await
        .assert_successful();
    assert_eq!(
        fixture
            .db
            .table("scout_articles")
            .count_column("*")
            .await
            .unwrap(),
        5
    );
}

#[tokio::test]
async fn model_engine_override_is_shared_by_http_artisan_and_worker() {
    let mut fixture = Fixture::new(true).await;
    let engine = Arc::new(Recording::default());
    fixture
        .manager
        .extend::<Article>("model-engine", engine.clone());
    fixture
        .app
        .app()
        .config()
        .unwrap()
        .set("scout.driver", json!("select-in-model"))
        .unwrap();

    fixture
        .db
        .table("scout_articles")
        .insert(&[[
            ("id".into(), 1_i64.into()),
            ("title".into(), "Rust Guide".into()),
            ("status".into(), "published".into()),
            ("category".into(), 1_i64.into()),
        ]
        .into()])
        .await
        .unwrap();
    assert_eq!(ids(fixture.search("rust").get().await.unwrap()), [1]);
    fixture
        .app
        .get("/api/search")
        .await
        .unwrap()
        .assert_ok()
        .assert_exact_json(json!({"total":1,"title":"Rust Guide"}));

    let mut article = Article::query_on(&fixture.db)
        .find(1_i64)
        .await
        .unwrap()
        .unwrap();
    article.set_attribute("title", "Updated Rust");
    article.save().await.unwrap();
    assert_eq!(engine.take()[0].titles, ["Updated Rust"]);
    fixture
        .app
        .artisan(["scout:import", "Article", "--fresh"])
        .await
        .assert_successful();
    let actions = engine.take();
    assert_eq!(
        actions.iter().map(|action| action.kind).collect::<Vec<_>>(),
        ["flush", "update"]
    );

    fixture
        .app
        .app()
        .config()
        .unwrap()
        .set(
            "scout.queue",
            json!({"connection":"database","queue":"scout"}),
        )
        .unwrap();
    article.force_delete().await.unwrap();
    assert!(engine.take().is_empty());
    fixture
        .app
        .artisan([
            "queue:work",
            "database",
            "--queue=scout",
            "--once",
            "--sleep=0",
            "--memory=0",
        ])
        .await
        .assert_successful();
    let actions = engine.take();
    assert_eq!(actions.len(), 1);
    assert_eq!(actions[0].kind, "delete");
    assert_eq!(actions[0].ids, [1]);

    fixture
        .app
        .app()
        .config()
        .unwrap()
        .set("scout.driver", json!("unknown"))
        .unwrap();
    let failed = fixture.app.artisan(["scout:flush", "Article"]).await;
    assert_ne!(failed.status, 0);
    assert!(failed.stderr.contains("unknown"));
}

#[tokio::test]
async fn observer_waits_for_outer_commit_discards_rollback_and_tracks_soft_delete_lifecycle() {
    let f = Fixture::new(true).await;
    let engine = f.recording();
    let mut transaction = f.db.begin_transaction().await.unwrap();
    let mut article = f.article(1, "Rust", "published");
    article.save_in_transaction(&mut transaction).await.unwrap();
    assert!(engine.take().is_empty());
    transaction.roll_back(None).await.unwrap();
    assert!(engine.take().is_empty());
    let mut outer = f.db.begin_transaction().await.unwrap();
    let mut article = f.article(2, "Rust", "published");
    article.save_in_transaction(&mut outer).await.unwrap();
    assert!(engine.take().is_empty());
    outer.begin_transaction().await.unwrap();
    f.article(3, "rolled back inner", "published")
        .save_in_transaction(&mut outer)
        .await
        .unwrap();
    outer.roll_back(Some(1)).await.unwrap();
    outer.begin_transaction().await.unwrap();
    f.article(4, "committed inner", "published")
        .save_in_transaction(&mut outer)
        .await
        .unwrap();
    outer.commit().await.unwrap();
    assert!(engine.take().is_empty());
    outer.commit().await.unwrap();
    assert_eq!(
        engine
            .take()
            .iter()
            .flat_map(|a| a.ids.clone())
            .collect::<Vec<_>>(),
        vec![4, 2]
    );
    article.set_attribute("status", "draft");
    article.save().await.unwrap();
    assert_eq!(engine.take()[0].kind, "delete");
    article.set_attribute("status", "published");
    article.save().await.unwrap();
    engine.take();
    article.set_attribute("title", "skip-index");
    article.save().await.unwrap();
    assert!(engine.take().is_empty());
    article.delete().await.unwrap();
    let actions = engine.take();
    assert_eq!(actions.len(), 1);
    assert_eq!(actions[0].kind, "update");
    assert_eq!(actions[0].trashed, vec![true]);
    article.restore().await.unwrap();
    assert!(engine.take().iter().all(|a| a.kind == "update"));
    article.force_delete().await.unwrap();
    let actions = engine.take();
    assert_eq!(actions.len(), 1);
    assert_eq!(actions[0].kind, "delete");
    f.manager.disable_syncing_for::<Article>();
    f.article(3, "Rust", "published").save().await.unwrap();
    assert!(engine.take().is_empty());
    f.manager.enable_syncing_for::<Article>();
    assert!(
        f.manager
            .register::<Article>(f.app.app(), "DuplicateAlias")
            .await
            .is_err()
    );
}
#[tokio::test]
async fn native_queue_reloads_latest_models_deletes_tombstones_and_import_commands_use_chunks() {
    let mut f = Fixture::new(true).await;
    let engine = f.recording();
    f.app
        .app()
        .config()
        .unwrap()
        .set(
            "scout.queue",
            json!({"connection":"database","queue":"scout"}),
        )
        .unwrap();
    let mut transaction = f.db.begin_transaction().await.unwrap();
    let mut first = f.article(1, "Rust", "published");
    first.save_in_transaction(&mut transaction).await.unwrap();
    assert_eq!(f.db.table("jobs").count_column("*").await.unwrap(), 0);
    transaction.commit().await.unwrap();
    assert_eq!(f.db.table("jobs").count_column("*").await.unwrap(), 1);
    assert!(engine.take().is_empty());
    // Queue updates restore the current model instead of indexing stale serialized fields.
    f.db.table("scout_articles")
        .r#where("id", "=", 1_i64)
        .update(openrust::database::query::Record::from([(
            "title".into(),
            "Updated Rust".into(),
        )]))
        .await
        .unwrap();
    engine
        .fail_next
        .store(true, std::sync::atomic::Ordering::SeqCst);
    f.app
        .artisan([
            "queue:work",
            "database",
            "--queue=scout",
            "--once",
            "--tries=2",
            "--backoff=0",
            "--sleep=0",
            "--memory=0",
        ])
        .await
        .assert_successful();
    assert!(engine.take().is_empty());
    assert_eq!(f.db.table("jobs").count_column("*").await.unwrap(), 1);
    f.db.table("scout_articles")
        .r#where("id", "=", 1_i64)
        .update(openrust::database::query::Record::from([(
            "title".into(),
            "Retried Rust".into(),
        )]))
        .await
        .unwrap();
    f.app
        .artisan([
            "queue:work",
            "database",
            "--queue=scout",
            "--stop-when-empty",
            "--tries=2",
            "--sleep=0",
            "--memory=0",
        ])
        .await
        .assert_successful();
    let actions = engine.take();
    assert_eq!(actions.len(), 1);
    assert_eq!(actions[0].ids, vec![1]);
    assert_eq!(actions[0].titles, vec!["Retried Rust"]);
    assert_eq!(f.db.table("jobs").count_column("*").await.unwrap(), 0);
    assert_eq!(actions[0].kind, "update");
    first.force_delete().await.unwrap();
    assert_eq!(
        f.db.table("scout_articles")
            .count_column("*")
            .await
            .unwrap(),
        0
    );
    f.app
        .artisan([
            "queue:work",
            "database",
            "--queue=scout",
            "--stop-when-empty",
            "--tries=2",
            "--sleep=0",
            "--memory=0",
        ])
        .await
        .assert_successful();
    assert_eq!(engine.take()[0].kind, "delete");
    f.app
        .app()
        .config()
        .unwrap()
        .set("scout.queue", json!(false))
        .unwrap();
    for id in 2..7 {
        f.article(id, "Rust", "published").save().await.unwrap();
    }
    engine.take();
    f.app
        .artisan(["scout:import", "Article", "--fresh", "-c", "2"])
        .await
        .assert_successful();
    let actions = engine.take();
    assert_eq!(
        actions
            .iter()
            .filter(|a| a.kind == "update")
            .map(|a| a.ids.len())
            .collect::<Vec<_>>(),
        vec![2, 2, 1]
    );
    assert_eq!(actions[0].kind, "flush");
    assert_eq!(
        f.db.table("scout_articles")
            .count_column("*")
            .await
            .unwrap(),
        5
    );
    f.app
        .artisan(["scout:flush", "Article"])
        .await
        .assert_successful();
    assert_eq!(engine.take()[0].kind, "flush");
    assert_eq!(
        f.db.table("scout_articles")
            .count_column("*")
            .await
            .unwrap(),
        5
    );
    f.app
        .artisan(["scout:import", "missing"])
        .await
        .assert_exit_code(1);
    f.app
        .artisan(["scout:import", "Article", "--chunk=0"])
        .await
        .assert_exit_code(1);
}
#[tokio::test]
async fn immediate_observer_indexes_before_transaction_completion_when_after_commit_is_disabled() {
    let f = Fixture::new(false).await;
    let engine = f.recording();
    let mut transaction = f.db.begin_transaction().await.unwrap();
    f.article(1, "Rust", "published")
        .save_in_transaction(&mut transaction)
        .await
        .unwrap();
    assert_eq!(engine.take()[0].kind, "update");
    transaction.roll_back(None).await.unwrap();
}

#[tokio::test]
async fn native_scope_restores_nested_and_cancelled_sync_suppression_and_collection_methods() {
    let mut f = Fixture::new(false).await;
    let engine = f.recording();
    f.article(1, "Rust", "published").save().await.unwrap();
    engine.take();
    f.app.get("/api/sync").await.unwrap().assert_ok();
    let actions = engine.take();
    assert_eq!(
        actions.iter().map(|a| a.kind).collect::<Vec<_>>(),
        vec!["update", "update", "delete"]
    );
    assert_eq!(actions[0].titles, vec!["restored"]);
    let other = Fixture::new(false).await;
    assert!(!other.manager.syncing_disabled_for::<Article>());
}

#[derive(Clone)]
struct SearchValue(ModelState);
impl Model for SearchValue {
    type Key = i64;
    type Create = openrust::database::eloquent::CreateBuilder<Self>;

    fn metadata() -> &'static ModelMetadata {
        Article::metadata()
    }
    fn from_state(state: ModelState) -> Self {
        Self(state)
    }
    fn state(&self) -> &ModelState {
        &self.0
    }
    fn state_mut(&mut self) -> &mut ModelState {
        &mut self.0
    }
}
impl Searchable for SearchValue {
    fn to_searchable_array(&self) -> openrust_scout::Result<serde_json::Map<String, Json>> {
        let Some(Value::Text(text)) = self.get_attribute("title") else {
            panic!("fixture JSON")
        };
        Ok(serde_json::Map::from_iter([(
            "value".into(),
            serde_json::from_str(text).unwrap(),
        )]))
    }
}
#[tokio::test]
async fn collection_matches_fixed_php_scalar_and_json_reference() {
    let fixture = Fixture::new(true).await;
    let reference: Json =
        serde_json::from_str(include_str!("fixtures/collection-php.json")).unwrap();
    for (index, value) in reference["values"].as_array().unwrap().iter().enumerate() {
        fixture
            .article(index as i64 + 1, &value.to_string(), "published")
            .save()
            .await
            .unwrap();
    }
    for case in reference["cases"].as_array().unwrap() {
        let model = SearchValue::new_instance_on(&fixture.db, Default::default()).unwrap();
        let result = Builder::new(
            model,
            case["query"].as_str().unwrap(),
            fixture.manager.clone(),
        )
        .order_by("id", "asc")
        .keys()
        .await
        .unwrap();
        let actual: Vec<i64> = result.iter().map(number).collect();
        let expected: Vec<i64> = case["ids"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_i64().unwrap())
            .collect();
        assert_eq!(actual, expected, "query: {}", case["query"]);
    }
}

#[tokio::test]
async fn collection_matches_original_engine_unicode_filter_mapping_and_pagination() {
    let fixture = Fixture::new(true).await;
    let reference: Json =
        serde_json::from_str(include_str!("fixtures/collection-engine.json")).unwrap();
    for record in reference["records"].as_array().unwrap() {
        let mut article = fixture.article(
            record["id"].as_i64().unwrap(),
            record["title"].as_str().unwrap(),
            record["status"].as_str().unwrap(),
        );
        article.set_attribute("category", record["category"].as_i64().unwrap());
        article.save().await.unwrap();
    }
    for case in reference["cases"].as_array().unwrap() {
        let model = Article::new_instance_on(&fixture.db, Default::default()).unwrap();
        let mut builder = Builder::new(
            model,
            case["query"].as_str().unwrap(),
            fixture.manager.clone(),
        )
        .order_by("id", "asc");
        match case["mode"].as_str().unwrap() {
            "in" => builder = builder.where_in("category", vec![2_i64.into()]),
            "not_in" => builder = builder.where_not_in("category", vec![2_i64.into()]),
            "where" => builder = builder.r#where("id", ">", 2_i64),
            "limit" => builder = builder.take(2),
            _ => {}
        }
        let engine = CollectionEngine;
        let result = if case["mode"] == "page" {
            engine.paginate(&builder, 2, 2).await.unwrap()
        } else {
            engine.search(&builder).await.unwrap()
        };
        let ids: Vec<i64> = result.ids.iter().map(number).collect();
        assert_eq!(json!(ids), case["ids"], "{case}");
        assert_eq!(json!(result.total), case["total"], "{case}");
        let mapped = engine.map(&builder, &result).await.unwrap();
        let mapped: Vec<i64> = mapped
            .iter()
            .map(|model| number(model.get_key().unwrap()))
            .collect();
        assert_eq!(json!(mapped), case["mapped"], "{case}");
    }
}

fn bulk_import_routes() -> Result<(), openrust::routing::RoutingError> {
    Route::post("/import/{chunk}", bulk_import_http)?;
    Ok(())
}
fn bulk_import_http(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    let chunk = request
        .route("chunk")
        .filter(|value| *value != "default")
        .map(|value| value.parse::<u64>().unwrap());
    Box::pin(async move {
        match Article::make_all_searchable(chunk).await {
            Ok(count) => Response::json(openrust::http::StatusCode::OK, json!({"imported":count})),
            Err(_) => Response::json(
                openrust::http::StatusCode::UNPROCESSABLE_ENTITY,
                json!({"failed":true}),
            ),
        }
    })
}
async fn bulk_transport(
    axum::extract::State(kernel): axum::extract::State<Arc<openrust::foundation::http::Kernel>>,
    request: axum::extract::Request,
) -> axum::response::Response {
    kernel.handle_transport(request).await
}
#[tokio::test]
async fn model_bulk_import_runs_over_real_http_with_filter_soft_delete_and_zero_chunk() {
    use axum::handler::Handler as _;
    use openrust::contracts::http::Kernel as _;
    let root = tempfile::tempdir().unwrap();
    let mut app = Application::configure(root.path().to_path_buf())
        .with_config(config)
        .with_providers(vec![Box::new(ScoutServiceProvider), Box::new(Register)])
        .with_routing(Routing::default().api(bulk_import_routes))
        .create()
        .unwrap();
    app.boot().await.unwrap();
    let db = app
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    db.get_schema_builder()
        .drop_if_exists("scout_articles")
        .await
        .unwrap();
    db.get_schema_builder()
        .create("scout_articles", |table| {
            table.id();
            table.string("title", 255);
            table.string("status", 32);
            table.integer("category");
            table.timestamp("deleted_at", None).nullable();
        })
        .await
        .unwrap();
    for (id, status, deleted) in [
        (1, "published", false),
        (2, "draft", false),
        (3, "published", true),
        (4, "published", false),
        (5, "published", false),
    ] {
        db.table("scout_articles")
            .insert(&[[
                ("id".into(), Value::Integer(id)),
                ("title".into(), "Rust".into()),
                ("status".into(), status.into()),
                (
                    "category".into(),
                    Value::Integer(if id == 5 { -1 } else { 1 }),
                ),
                (
                    "deleted_at".into(),
                    if deleted {
                        "2020-01-01 00:00:00".into()
                    } else {
                        Value::Null
                    },
                ),
            ]
            .into()])
            .await
            .unwrap();
    }
    let mut kernel = openrust::foundation::http::Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        axum::serve(
            listener,
            bulk_transport
                .with_state(Arc::new(kernel))
                .into_make_service(),
        )
        .await
        .unwrap();
    });
    let client = openrust::http::client::Factory::new().unwrap();
    for chunk in ["default", "1"] {
        let response = client
            .pending_request()
            .post(&format!("http://{address}/api/import/{chunk}"), &json!({}))
            .await
            .unwrap();
        assert_eq!(response.status(), openrust::http::StatusCode::OK);
        assert_eq!(response.json::<Json>().unwrap(), json!({"imported":3}));
    }
    let response = client
        .pending_request()
        .post(&format!("http://{address}/api/import/0"), &json!({}))
        .await
        .unwrap();
    assert_eq!(
        response.status(),
        openrust::http::StatusCode::UNPROCESSABLE_ENTITY
    );
    server.abort();
    let _ = server.await;
    db.get_schema_builder()
        .drop("scout_articles")
        .await
        .unwrap();
}
