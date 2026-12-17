use std::{
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use openrust::{
    contracts::{container::Container as _, foundation::Application as _, http::Kernel as _},
    foundation::{
        configuration::{ApplicationBuilder, Routing},
        http::Kernel,
    },
    prelude::*,
    routing::{__Parameter, Resource, ResourceAction, ResourceController},
    testing::TestApp,
    validation::{Rule, RuleSet},
};
use serde_json::{Value, json};
use tokio::net::TcpListener;

#[openrust::model::model(table = "route_articles", route_key = "slug")]
struct Article {
    id: i64,
    #[column("public_slug")]
    slug: String,
    external_public_record_identifier_v2: String,
    title: String,
    visible: bool,
}

#[openrust::model::model(table = "route_articles")]
struct ArticleById {
    id: i64,
    title: String,
}

#[openrust::model::model(table = "route_articles", route_key = "visible")]
struct ArticleByFlag {
    id: i64,
    visible: bool,
}

#[openrust::model::model(table = "route_sections")]
struct Section {
    id: i64,
    code: String,
    active: bool,
    #[has_many(foreign_key = "section_id")]
    stories: openrust::model::HasMany<Story>,
    #[has_many(foreign_key = "backup_id")]
    backup_stories: openrust::model::HasMany<Story>,
    #[has_many(foreign_key = "section_id")]
    current_notices: openrust::model::HasMany<Notice>,
    #[has_many(foreign_key = "backup_id")]
    archived_notices: openrust::model::HasMany<Notice>,
    #[belongs_to_many(
        table = "route_section_labels",
        foreign_join_key = "section_id",
        related_join_key = "label_id"
    )]
    labels: openrust::model::BelongsToMany<Label>,
}

#[openrust::model::model(table = "route_stories")]
struct Story {
    id: i64,
    section_id: i64,
    backup_id: i64,
    slug: String,
    #[has_many(foreign_key = "story_id")]
    chapters: openrust::model::HasMany<Chapter>,
}

struct StoryResource;

impl StoryResource {
    fn show<'a>(&self, request: &'a mut Request) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async move {
            let section = request.model::<Section>("section").await?;
            let story = request.model::<Story>("story").await?;
            Response::json(StatusCode::OK, json!([section.id, story.id]))
        })
    }
}

#[openrust::model::model(table = "route_chapters")]
struct Chapter {
    id: i64,
    story_id: i64,
    slug: String,
}

#[openrust::model::model(table = "route_editions")]
struct Edition {
    id: i64,
    publisher_code: String,
    slug: String,
    #[belongs_to(foreign_key = "publisher_code", owner_key = "code", filter = Section::active.eq(true))]
    publisher: openrust::model::BelongsTo<Option<Section>>,
}

#[openrust::model::model(table = "route_notices")]
struct Notice {
    id: i64,
    section_id: i64,
    backup_id: i64,
    slug: String,
}

#[openrust::model::model(table = "route_labels")]
struct Label {
    id: i64,
    slug: String,
}

fn route_model_config(
    _: &std::path::Path,
    _: &openrust::config::Environment,
) -> Result<std::collections::BTreeMap<String, Value>, openrust::config::ConfigError> {
    let database = std::env::var("TEST_ROUTE_MODEL_DATABASE_URL").map_or_else(
        |_| json!({"driver":"sqlite","database":":memory:"}),
        |url| json!({"url":url}),
    );
    Ok([
        (
            "app".to_owned(),
            json!({"locale":"en","key":"a".repeat(32)}),
        ),
        (
            "database".to_owned(),
            json!({"default":"test","connections":{"test":database}}),
        ),
    ]
    .into())
}

async fn declared_article(article: Article, Bound(bound): Bound<Article>) -> Json<Value> {
    assert_eq!(article.id, bound.id);
    Json(json!({"id":article.id,"slug":article.slug,"title":article.title}))
}

async fn article_by_id(article: ArticleById) -> Json<String> {
    Json(article.title)
}

async fn article_by_slug(article: Article) -> Json<i64> {
    Json(article.id)
}

async fn article_by_external_id(article: Article) -> Json<i64> {
    Json(article.id)
}

async fn signed_article(article: Article) -> Json<i64> {
    Json(article.id)
}

async fn invalid_article_field(article: Article) -> Json<i64> {
    Json(article.id)
}

async fn unsupported_article_field(article: Article) -> Json<i64> {
    Json(article.id)
}

async fn article_by_flag(article_by_flag: ArticleByFlag) -> Json<i64> {
    Json(article_by_flag.id)
}

async fn article_redirect(article: Article) -> Redirect {
    redirect!(article_by_slug, article)
}

async fn article_links(article: Article) -> Result<Json<Value>, HttpError> {
    use openrust::{routing::UrlError, url};

    let error = |result: Result<String, UrlError>| match result {
        Err(UrlError::ModelRouteField(message)) => message,
        result => panic!("应返回模型路由字段错误：{result:?}"),
    };
    let article_flag = ArticleByFlag::find(article.id)
        .await?
        .ok_or(HttpError::NotFound)?;
    Ok(Json(json!({
        "default": route!(declared_article, &article)?,
        "slug": route!(article_by_slug, article = article.clone())?,
        "external": route!(article_by_external_id, &article)?,
        "column": route!(article_by_column, &article)?,
        "key": url::route(article_by_primary_key, &article)?,
        "signed": url::signed_route(signed_article, &article)?,
        "direct": url::RouteParam::to_route_param(&article),
        "unknown": error(route!(invalid_article_field, &article)),
        "unsupported": error(route!(unsupported_article_field, &article)),
        "unsupported_default": error(route!(article_by_flag, article_flag)),
    })))
}

async fn article_by_column(article: Article) -> Json<Value> {
    declared_article(article.clone(), Bound(article)).await
}

async fn article_by_primary_key(article: Article) -> Json<Value> {
    declared_article(article.clone(), Bound(article)).await
}

#[tokio::test]
async fn declared_models_resolve_directly_from_their_route_parameters() {
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(route_model_config)
            .with_route_files(Routing::default().api(|router: &mut Router| {
                router.get("/articles/{article}", declared_article);
                router.get(
                    "/article-by-column/{article:public_slug}",
                    article_by_column,
                );
                router.get("/article-by-key/{article:id}", article_by_primary_key);
                router.get("/article-by-primary/{article_by_id}", article_by_id);
                router.get("/unknown/{article:missing}", invalid_article_field);
                router.get("/unsupported/{article:visible}", unsupported_article_field);
                router.get("/article-by-flag/{article_by_flag}", article_by_flag);
                router.get("/article-by-slug/{article:slug}", article_by_slug);
                router.get(
                    "/external/{article:external_public_record_identifier_v2}",
                    article_by_external_id,
                );
                router.get("/article-links/{article}", article_links);
                router.get("/article-redirect/{article}", article_redirect);
                router
                    .get("/signed-article/{article:slug}", signed_article)
                    .middleware_name("signed");
                Ok(())
            }))
    })
    .unwrap();
    app.boot().await.unwrap();
    let connection = app
        .app()
        .container()
        .make::<openrust::database::DatabaseManager>()
        .unwrap()
        .connection(None)
        .unwrap();
    connection
        .statement("CREATE TABLE route_articles (id BIGINT PRIMARY KEY, public_slug VARCHAR(80) NOT NULL, title VARCHAR(80) NOT NULL, visible BOOLEAN NOT NULL, external_public_record_identifier_v2 VARCHAR(80) NOT NULL)", &[])
        .await
        .unwrap();
    connection
        .statement(
            "INSERT INTO route_articles VALUES (17, 'launch-note', 'Release notes', TRUE, 'feature/notes'), (19, 'feature/notes', 'Feature notes', TRUE, 'public/19')",
            &[],
        )
        .await
        .unwrap();
    for route in [
        "articles/launch-note",
        "article-by-column/launch-note",
        "article-by-key/17",
    ] {
        app.get(&format!("/api/{route}"))
            .await
            .unwrap()
            .assert_exact_json(json!({
                "id":17,"slug":"launch-note","title":"Release notes"
            }));
    }
    app.get("/api/article-by-primary/17")
        .await
        .unwrap()
        .assert_exact_json("Release notes");
    for route in [
        "articles/missing",
        "article-by-key/bad",
        "article-by-primary/18",
    ] {
        app.get(&format!("/api/{route}"))
            .await
            .unwrap()
            .assert_not_found();
    }
    app.get("/api/unknown/launch-note")
        .await
        .unwrap()
        .assert_status(500);

    let response = app.get("/api/article-links/feature%2Fnotes").await.unwrap();
    response.assert_ok();
    let links = response.json();
    assert_eq!(links["direct"], "feature/notes");
    assert!(links["unknown"].as_str().unwrap().contains("`missing`"));
    assert!(links["unsupported"].as_str().unwrap().contains("`visible`"));
    assert!(
        links["unsupported_default"]
            .as_str()
            .unwrap()
            .contains("`visible`")
    );
    for (name, expected, payload) in [
        (
            "default",
            "/api/articles/feature%2Fnotes",
            json!({"id":19,"slug":"feature/notes","title":"Feature notes"}),
        ),
        ("slug", "/api/article-by-slug/feature%2Fnotes", json!(19)),
        ("external", "/api/external/public%2F19", json!(19)),
        (
            "column",
            "/api/article-by-column/feature%2Fnotes",
            json!({"id":19,"slug":"feature/notes","title":"Feature notes"}),
        ),
        (
            "key",
            "/api/article-by-key/19",
            json!({"id":19,"slug":"feature/notes","title":"Feature notes"}),
        ),
        ("signed", "/api/signed-article/feature%2Fnotes", json!(19)),
    ] {
        let link = ::url::Url::parse(links[name].as_str().unwrap()).unwrap();
        assert_eq!(link.path(), expected);
        let target = if let Some(query) = link.query() {
            format!("{}?{query}", link.path())
        } else {
            link.path().to_owned()
        };
        app.get(&target).await.unwrap().assert_exact_json(payload);
    }
    app.get("/api/article-redirect/feature%2Fnotes")
        .await
        .unwrap()
        .assert_redirect_to(links["slug"].as_str().unwrap());
}

#[tokio::test]
async fn declared_models_resolve_through_the_previous_parameter() {
    async fn story(story: Story, Bound(section): Bound<Section>) -> Json<[i64; 2]> {
        Json([section.id, story.id])
    }

    let mut app = TestApp::create(|builder| {
        builder
            .with_config(route_model_config)
            .with_bindings(|_| Ok(Arc::new(StoryResource)))
            .with_route_files(Routing::default().api(|router: &mut Router| {
                router.prefix("handlers").try_group(|route| {
                    route
                        .resource("sections.stories", Resource::new().show(story))
                        .middleware(openrust::http::layer(tower::layer::util::Identity::new()))
                        .scope_bindings();
                    Ok(())
                })?;
                router
                    .scope_bindings()
                    .prefix("handlers-independent")
                    .try_group(|route| {
                        route
                            .resource("sections.stories", Resource::new().show(story))
                            .without_scoped_bindings();
                        Ok(())
                    })?;
                router.resource(
                    "resource/sections.stories",
                    ResourceController::new()
                        .only(&[ResourceAction::Show])
                        .action(ResourceAction::Show, StoryResource::show)
                        .scope_bindings(),
                )?;
                router.get("/sections/{section}/stories/{story:slug}", story);
                router
                    .get("/primary/{section}/{story}", story)
                    .scope_bindings();
                router.get("/default/{section}/{story}", story);
                router
                    .get("/unscoped/{section}/{story:slug}", story)
                    .without_scoped_bindings();
                router.get(
                    "/nested/{section}/{story:slug}/{chapter:slug}",
                    |chapter: Chapter| async move { Json(chapter.id) },
                );
                router.get(
                    "/independent/{section}/{story}/{chapter:slug}",
                    |chapter: Chapter, section: Section, Bound(story): Bound<Story>| async move {
                        Json([section.id, story.id, chapter.id])
                    },
                );
                router.get(
                    "/publishers/{publisher:code}/editions/{edition:slug}",
                    |edition: Edition| async move { Json(edition.id) },
                );
                router.get(
                    "/ambiguous/{section}/{notice:slug}",
                    |notice: Notice| async move { Json(notice.id) },
                );
                router.get(
                    "/labels/{section}/{label:slug}",
                    |label: Label| async move { Json(label.id) },
                );
                router.get(
                    "/unrelated/{chapter}/{label:slug}",
                    |label: Label| async move { Json(label.id) },
                );
                Ok(())
            }))
    })
    .unwrap();
    app.boot().await.unwrap();
    let connection = app
        .app()
        .container()
        .make::<openrust::database::DatabaseManager>()
        .unwrap()
        .connection(None)
        .unwrap();
    for sql in [
        "CREATE TABLE route_sections (id BIGINT PRIMARY KEY, code VARCHAR(40) UNIQUE NOT NULL, active BOOLEAN NOT NULL)",
        "CREATE TABLE route_stories (id BIGINT PRIMARY KEY, section_id BIGINT NOT NULL, backup_id BIGINT NOT NULL, slug VARCHAR(40) NOT NULL)",
        "CREATE TABLE route_chapters (id BIGINT PRIMARY KEY, story_id BIGINT NOT NULL, slug VARCHAR(40) NOT NULL)",
        "CREATE TABLE route_editions (id BIGINT PRIMARY KEY, publisher_code VARCHAR(40) NOT NULL, slug VARCHAR(40) NOT NULL)",
        "CREATE TABLE route_labels (id BIGINT PRIMARY KEY, slug VARCHAR(40) NOT NULL)",
        "CREATE TABLE route_section_labels (section_id BIGINT NOT NULL, label_id BIGINT NOT NULL)",
        "INSERT INTO route_sections VALUES (1, 'news', TRUE), (2, 'closed', FALSE)",
        "INSERT INTO route_stories VALUES (10, 1, 2, 'story-one'), (20, 2, 1, 'story-two')",
        "INSERT INTO route_chapters VALUES (100, 10, 'start'), (200, 20, 'end')",
        "INSERT INTO route_editions VALUES (12, 'news', 'spring'), (22, 'closed', 'autumn')",
        "INSERT INTO route_labels VALUES (51, 'featured'), (52, 'foreign-label')",
        "INSERT INTO route_section_labels VALUES (1, 51), (2, 52)",
    ] {
        connection.statement(sql, &[]).await.unwrap();
    }

    for (route, expected) in [
        ("handlers/sections/1/stories/10", json!([1, 10])),
        ("handlers-independent/sections/1/stories/20", json!([1, 20])),
        ("resource/sections/1/stories/10", json!([1, 10])),
        ("sections/1/stories/story-one", json!([1, 10])),
        ("primary/1/10", json!([1, 10])),
        ("default/1/20", json!([1, 20])),
        ("unscoped/1/story-two", json!([1, 20])),
        ("nested/1/story-one/start", json!(100)),
        ("publishers/news/editions/spring", json!(12)),
        ("labels/1/featured", json!(51)),
        ("unrelated/999/featured", json!(51)),
    ] {
        app.get(&format!("/api/{route}"))
            .await
            .unwrap()
            .assert_exact_json(expected);
    }
    for route in [
        "handlers/sections/1/stories/20",
        "resource/sections/1/stories/20",
        "sections/1/stories/story-two",
        "sections/999/stories/story-one",
        "primary/1/20",
        "nested/1/story-one/end",
        "nested/2/story-one/start",
        "independent/1/20/start",
        "publishers/news/editions/autumn",
        "publishers/closed/editions/autumn",
        "labels/1/foreign-label",
    ] {
        app.get(&format!("/api/{route}"))
            .await
            .unwrap()
            .assert_not_found();
    }
    app.get("/api/ambiguous/1/anything")
        .await
        .unwrap()
        .assert_status(500);

    connection.enable_query_log();
    app.get("/api/independent/1/20/end")
        .await
        .unwrap()
        .assert_exact_json(json!([1, 20, 200]));
    let queries = connection.get_query_log();
    for table in ["route_sections", "route_stories", "route_chapters"] {
        assert_eq!(
            queries
                .iter()
                .filter(|query| query.query.contains(table))
                .count(),
            1,
            "{table}"
        );
    }
}

#[derive(Default)]
struct Catalog(AtomicUsize);

#[derive(Clone, Debug, PartialEq)]
struct Product {
    id: i64,
    stock: u32,
    lookup: usize,
    account: Option<String>,
}

impl RouteModel for Product {
    const PARAMETER: &'static str = "product";
    type Key = i64;

    async fn find(id: i64) -> Result<Option<Self>, HttpError> {
        tokio::task::yield_now().await;
        let catalog = openrust::resolve::<Catalog>().await?;
        let lookup = catalog.0.fetch_add(1, Ordering::Relaxed) + 1;
        if id == 8 {
            return Err(std::io::Error::other("查询失败").into());
        }
        Ok((id == 2).then_some(Self {
            id,
            stock: 3,
            lookup,
            account: None,
        }))
    }

    async fn __find_in_route(
        parameter: &__Parameter,
        parents: &[__Parameter],
    ) -> Result<Option<Self>, HttpError> {
        let id = match parameter.field.as_deref() {
            Some("slug") if parameter.value == "coffee" => 2,
            Some("slug") => return Ok(None),
            _ => parameter.value.parse().map_err(|_| HttpError::NotFound)?,
        };
        Ok(Self::find(id).await?.map(|mut entry| {
            entry.account = parents.last().map(|parent| parent.value.clone());
            entry
        }))
    }
}

#[derive(Clone)]
struct FixedProduct(Product);

impl RouteModel for FixedProduct {
    const PARAMETER: &'static str = "fixed";
    type Key = i64;

    async fn find(id: i64) -> Result<Option<Self>, HttpError> {
        Ok(Product::find(id).await?.map(Self))
    }
}

async fn fixed(Bound(fixed): Bound<FixedProduct>) -> Json<Value> {
    Json(json!({"id": fixed.0.id, "lookup": fixed.0.lookup}))
}

#[openrust::input]
struct StoreOrder {
    #[validate(required, min_value(1))]
    quantity: u32,
}

impl ValidatesRequest for StoreOrder {
    async fn authorize(request: &mut Request) -> Result<bool, HttpError> {
        Ok(request.try_header("x-deny")?.is_none())
    }

    async fn rules(&self, request: &mut Request, rules: RuleSet) -> Result<RuleSet, HttpError> {
        let product: Product = request.model("product").await?;
        Ok(rules.append_field("quantity", [Rule::max_value(product.stock)])?)
    }
}

async fn store(input: ValidRequest<StoreOrder>) -> Result<Json<Value>, HttpError> {
    let (one, two) = tokio::try_join!(
        input.request().model::<Product>("product"),
        input.request().model::<Product>("product"),
    )?;
    assert_eq!(one, two);
    Ok(Json(
        json!({"quantity": input.quantity, "lookup": one.lookup}),
    ))
}

async fn show(Bound(product): Bound<Product>, Bound(again): Bound<Product>) -> Json<Value> {
    assert_eq!(product, again);
    Json(json!({"id": product.id, "account": product.account, "lookup": product.lookup}))
}

fn missing_parameter(request: &mut Request) -> HttpFuture<'_, Result<String, HttpError>> {
    Box::pin(async move {
        let product = request.model::<Product>("other").await?;
        Ok(product.id.to_string())
    })
}

fn configure(builder: ApplicationBuilder) -> ApplicationBuilder {
    builder
        .with_config(|_, _| Ok([("app".into(), json!({"env":"testing", "locale":"en"}))].into()))
        .with_services(|services| {
            services.instance(Catalog::default());
        })
        .with_middleware(|middleware, _| {
            middleware.skip_trim_strings_when(|request| request.uri().path().ends_with("/orders"));
            middleware
                .convert_empty_strings_to_null(|request| request.uri().path().ends_with("/orders"));
        })
        .with_route_files(Routing::default().api(|router: &mut Router| {
            router.get("/products/{product}", show);
            router.post("/products/{product}/orders", store);
            router.get("/accounts/{account}/products/{product:slug}", show);
            router
                .get("/unscoped/{account}/products/{product:slug}", show)
                .without_scoped_bindings();
            router.get("/no-parameter", missing_parameter);
            router.get("/fixed/{fixed}", fixed);
            router.get("/fixed-by-name/{fixed:slug}", fixed);
            router.bind::<FixedProduct, _>("pinned", |_| {
                Box::pin(async {
                    Ok(Some(FixedProduct(Product {
                        id: 42,
                        stock: 1,
                        lookup: 0,
                        account: None,
                    })))
                })
            });
            router.get("/pinned/{pinned}", pinned);
            router.get("/concurrent/{product}", concurrent);
            Ok(())
        }))
}

fn pinned(request: &mut Request) -> HttpFuture<'_, Result<Json<Value>, HttpError>> {
    Box::pin(async move {
        let record: FixedProduct = request.model("pinned").await?;
        Ok(Json(json!({"id": record.0.id, "lookup": record.0.lookup})))
    })
}

fn concurrent(request: &mut Request) -> HttpFuture<'_, Result<Json<Value>, HttpError>> {
    Box::pin(async move {
        let (one, two) = tokio::try_join!(
            request.model::<Product>("product"),
            request.model::<Product>("product"),
        )?;
        assert_eq!(one, two);
        Ok(Json(json!({"lookup": one.lookup})))
    })
}

async fn listen() -> (String, tokio::task::JoinHandle<()>) {
    let root = tempfile::tempdir().unwrap();
    let app = configure(Application::configure_at(root.path().to_owned())).create();
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let kernel = std::sync::Arc::new(kernel);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let authority = listener.local_addr().unwrap();
    let service = axum::Router::new()
        .fallback(move |request: axum::extract::Request| kernel.clone().handle_transport(request));
    let server = tokio::spawn(async move {
        let _root = root;
        axum::serve(listener, service).await.unwrap();
    });
    (format!("http://{authority}/api"), server)
}

fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .no_proxy()
        .default_headers(
            [(
                http::header::ACCEPT,
                http::HeaderValue::from_static("application/json"),
            )]
            .into_iter()
            .collect(),
        )
        .build()
        .unwrap()
}

#[tokio::test]
async fn router_extracts_models_and_shares_the_request_lookup() {
    let (base, server) = listen().await;
    let client = client();
    for (path, status, expected) in [
        (
            "/products/2",
            200,
            json!({"id": 2, "account": null, "lookup": 1}),
        ),
        (
            "/accounts/team/products/coffee",
            200,
            json!({"id": 2, "account": "team", "lookup": 2}),
        ),
        (
            "/unscoped/team/products/coffee",
            200,
            json!({"id": 2, "account": null, "lookup": 3}),
        ),
        ("/concurrent/2", 200, json!({"lookup": 4})),
        ("/fixed/2", 200, json!({"id": 2, "lookup": 5})),
        ("/fixed/invalid", 404, Value::Null),
        ("/fixed-by-name/coffee", 500, Value::Null),
        ("/pinned/preloaded", 200, json!({"id": 42, "lookup": 0})),
        ("/products/no-number", 404, Value::Null),
        ("/products/1", 404, Value::Null),
        ("/products/8", 500, Value::Null),
        ("/no-parameter", 500, Value::Null),
    ] {
        let response = client.get(format!("{base}{path}")).send().await.unwrap();
        assert_eq!(response.status(), status, "{path}");
        if !expected.is_null() {
            assert_eq!(response.json::<Value>().await.unwrap(), expected, "{path}");
        }
    }
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
    let mut app = TestApp::create(configure).unwrap();
    let routes = app.artisan(["route:list", "--json"]).await;
    routes.assert_successful();
    assert!(
        routes.stdout.contains("api/products/{product}/orders"),
        "{routes:?}"
    );
}

#[tokio::test]
async fn request_model_adds_dynamic_rules_and_is_used_after_validation() {
    let (base, server) = listen().await;
    let client = client();
    for (key, quantity, expected) in [(2, 4, 422), (2, 1, 200), (1, 1, 404)] {
        let response = client
            .post(format!("{base}/products/{key}/orders"))
            .json(&json!({"quantity": quantity}))
            .send()
            .await
            .unwrap();
        let status = response.status();
        let json: Value = response.json().await.unwrap();
        assert_eq!(status, expected, "{json}");
        if expected == 200 {
            assert_eq!(json, serde_json::json!({"quantity": 1, "lookup": 2}));
        } else if expected == 422 {
            assert!(json["errors"]["quantity"].is_array(), "{json}");
        }
    }
    let denied = client
        .post(format!("{base}/products/8/orders"))
        .header("content-type", "application/json")
        .header("x-deny", "1")
        .body("{")
        .send()
        .await
        .unwrap();
    assert_eq!(denied.status(), StatusCode::FORBIDDEN);
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
}
