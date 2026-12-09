use std::{
    sync::atomic::{AtomicUsize, Ordering},
    time::Duration,
};

use openrust::{
    contracts::{container::Container as _, foundation::Application as _, http::Kernel as _},
    foundation::{
        configuration::{ApplicationBuilder, Routing},
        http::Kernel,
    },
    prelude::*,
    routing::__Parameter,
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
    title: String,
}

#[openrust::model::model(table = "route_articles")]
struct ArticleById {
    id: i64,
    title: String,
}

async fn declared_article(article: Article, Bound(bound): Bound<Article>) -> Json<Value> {
    assert_eq!(article.id, bound.id);
    Json(json!({"id":article.id,"slug":article.slug,"title":article.title}))
}

async fn article_by_id(article: ArticleById) -> Json<String> {
    Json(article.title)
}

#[tokio::test]
async fn declared_models_resolve_directly_from_their_route_parameters() {
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                let database = std::env::var("TEST_ROUTE_MODEL_DATABASE_URL").map_or_else(
                    |_| json!({"driver":"sqlite","database":":memory:"}),
                    |url| json!({"url":url}),
                );
                Ok([
                    ("app".to_owned(), json!({"locale":"en"})),
                    (
                        "database".to_owned(),
                        json!({"default":"test","connections":{"test":database}}),
                    ),
                ]
                .into())
            })
            .with_routing(Routing::default().api(|router: &mut Router| {
                router.get("/articles/{article}", declared_article)?;
                router.get("/article-by-column/{article:public_slug}", declared_article)?;
                router.get("/article-by-key/{article:id}", declared_article)?;
                router.get("/article-by-primary/{article_by_id}", article_by_id)?;
                router.get("/unknown/{article:missing}", declared_article)?;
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
        .statement("CREATE TABLE route_articles (id BIGINT PRIMARY KEY, public_slug VARCHAR(80) NOT NULL, title VARCHAR(80) NOT NULL)", &[])
        .await
        .unwrap();
    connection
        .statement(
            "INSERT INTO route_articles VALUES (17, 'launch-note', 'Release notes')",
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
        Ok(request.header("x-deny")?.is_none())
    }

    async fn rules(&self, request: &mut Request, rules: RuleSet) -> Result<RuleSet, HttpError> {
        let product: Product = request.model("product").await?;
        Ok(rules.append_field("quantity", [Rule::max_value(product.stock)])?)
    }
}

fn store(input: ValidRequest<'_, StoreOrder>) -> HttpFuture<'_, Result<Json<Value>, HttpError>> {
    Box::pin(async move {
        let (one, two) = tokio::try_join!(
            input.request().model::<Product>("product"),
            input.request().model::<Product>("product"),
        )?;
        assert_eq!(one, two);
        Ok(Json(
            json!({"quantity": input.quantity, "lookup": one.lookup}),
        ))
    })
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
        .with_middleware(|middleware| {
            middleware.skip_trim_strings_when(|request| request.uri().path().ends_with("/orders"));
            middleware
                .convert_empty_strings_to_null(|request| request.uri().path().ends_with("/orders"));
        })
        .with_routing(Routing::default().api(|router: &mut Router| {
            router.get("/products/{product}", show)?;
            router.post("/products/{product}/orders", store)?;
            router.get("/accounts/{account}/products/{product:slug}", show)?;
            router
                .get("/unscoped/{account}/products/{product:slug}", show)?
                .without_scoped_bindings();
            router.get("/no-parameter", missing_parameter)?;
            router.get("/fixed/{fixed}", fixed)?;
            router.get("/fixed-by-name/{fixed:slug}", fixed)?;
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
            router.get("/pinned/{pinned}", pinned)?;
            router.get("/concurrent/{product}", concurrent)?;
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
    let app = configure(Application::configure(root.path().to_owned()))
        .create()
        .unwrap();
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
