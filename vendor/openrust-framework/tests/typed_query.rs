use std::{net::SocketAddr, sync::Arc, time::Duration};

use openrust::{
    contracts::http::Kernel as _,
    foundation::{
        configuration::{ApplicationBuilder, Routing},
        http::Kernel,
    },
    prelude::*,
    testing::TestApp,
    validation::{Field, RuleError, ValidationRule},
};
use serde::Serialize;
use serde_json::{Value, json};
use tokio::{
    io::{AsyncReadExt as _, AsyncWriteExt as _},
    net::{TcpListener, TcpStream},
    time::timeout,
};

#[openrust::query]
#[derive(Serialize)]
#[serde(rename_all(serialize = "camelCase"))]
#[serde(rename_all(deserialize = "camelCase"))]
struct Filters {
    #[validate(min_length(2))]
    q: String,
    #[default = 1]
    #[validate(invalid = "Use a page number.")]
    page_number: u32,
    #[default]
    keyword: String,
    #[serde(default = "default_limit")]
    #[validate(integer, rule(openrust::validation::Rule::max(100)))]
    limit: u8,
    active: Option<bool>,
    #[serde(skip_serializing_if = "Sometimes::is_missing")]
    maybe_page: Sometimes<u8>,
    #[serde(default)]
    #[transform(uppercase)]
    country: String,
}

#[openrust::query]
struct CountFilter {
    #[serde(alias = "rows")]
    #[validate(label = "row count", invalid = "Enter a whole :attribute.")]
    count: u32,
    #[validate(min_value(10))]
    limit: u8,
    #[serde(alias = "offset")]
    #[validate(max_value(10))]
    extra: Option<u32>,
}

struct HeaderRegion;

impl ValidationRule for HeaderRegion {
    async fn validate(&self, field: &Field<'_>) -> Result<(), RuleError> {
        let request = field.request("header_region")?;
        let region = request
            .headers()
            .get("x-region")
            .and_then(|value| value.to_str().ok());
        if region.is_some() && field.value.and_then(|value| value.as_str()) == region {
            Ok(())
        } else {
            Err(field.reject("The query region does not match this request."))
        }
    }
}

#[openrust::query]
struct RegionalQuery {
    #[validate(HeaderRegion)]
    region: String,
    page: u32,
}

struct PendingRule;

impl ValidationRule for PendingRule {
    async fn validate(&self, _: &Field<'_>) -> Result<(), RuleError> {
        std::future::pending().await
    }
}

#[openrust::query]
struct PendingQuery {
    #[validate(PendingRule)]
    marker: String,
}

#[openrust::query]
struct ControlQuery {
    #[default = 1]
    page: u32,
    #[validate(prohibited_if(page, 1))]
    export: String,
}

#[openrust::query]
#[serde(default, deny_unknown_fields)]
struct StrictQuery {
    #[cfg(any())]
    #[default = 7]
    inactive: u32,
    #[serde(alias = "p")]
    page: u32,
    q: String,
}

#[openrust::query]
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
struct QueryPage {
    #[default]
    page: u32,
}

async fn http_query(page: openrust::http::Query<QueryPage>) -> Json<Value> {
    let from_prelude: Query<QueryPage> = page;
    let pages = std::collections::HashSet::from([page]);
    Json(json!({
        "page": from_prelude.page,
        "default": pages.contains(&Query::default()),
    }))
}

impl Default for StrictQuery {
    fn default() -> Self {
        Self {
            page: 1,
            q: String::new(),
        }
    }
}

fn default_limit() -> u8 {
    20
}

async fn search(Query(filters): Query<Filters>) -> Json<Filters> {
    Json(filters)
}

async fn count(Query(filter): Query<CountFilter>) -> Json<Value> {
    Json(json!({"count": filter.count, "limit": filter.limit, "extra": filter.extra}))
}

async fn body(
    Params(id): Params<u32>,
    Query(filters): Query<Filters>,
    Json(contents): Json<Value>,
) -> Json<Value> {
    Json(json!({"id": id, "filters": filters, "payload": contents}))
}

fn explicit(request: &mut Request) -> HttpFuture<'_, Result<Json<Filters>, HttpError>> {
    Box::pin(async move { Ok(Json(request.query_as().await?)) })
}

async fn facade() -> Result<Json<Filters>, HttpError> {
    use openrust::support::facades::Request as CurrentRequest;
    Ok(Json(CurrentRequest::query_as().await?))
}

async fn region(Query(query): Query<RegionalQuery>) -> Json<Value> {
    Json(json!({"region":query.region,"page":query.page}))
}

fn region_explicit(request: &mut Request) -> HttpFuture<'_, Result<Json<Value>, HttpError>> {
    Box::pin(async move {
        let query: RegionalQuery = request.query_as().await?;
        Ok(Json(json!({"region":query.region,"page":query.page})))
    })
}

async fn region_facade() -> Result<Json<Value>, HttpError> {
    let query: RegionalQuery = openrust::support::facades::Request::query_as().await?;
    Ok(Json(json!({"region":query.region,"page":query.page})))
}

async fn controls(Query(query): Query<ControlQuery>) -> Json<Value> {
    Json(json!({"page":query.page,"export":query.export}))
}

#[openrust::query]
struct MapQuery {
    #[serde(alias = "rows")]
    items: std::collections::BTreeMap<u32, String>,
    #[serde(alias = "opts")]
    options: Option<std::collections::BTreeMap<u32, String>>,
}

async fn mapped(Query(query): Query<MapQuery>) -> Json<Value> {
    Json(json!({"items": query.items, "options": query.options}))
}

async fn strict(Query(query): Query<StrictQuery>) -> Json<Value> {
    Json(json!({"page":query.page,"q":query.q}))
}

fn api(router: &mut Router) -> Result<(), openrust::routing::RoutingError> {
    router.get("/search", search);
    router.get("/search-explicit", explicit);
    router.get("/search-facade", facade);
    router.get("/search-count", count);
    router.get("/regional", region);
    router.get("/regional-explicit", region_explicit);
    router.get("/regional-facade", region_facade);
    router.get("/controls", controls);
    router.get("/strict", strict);
    router.get("/mapped", mapped);
    router.get("/http-query", http_query);
    router.post("/search/{id}", body);
    Ok(())
}

fn build(builder: ApplicationBuilder) -> ApplicationBuilder {
    builder
        .with_config(|_, _| {
            Ok([(
                "app".into(),
                json!({"env": "testing", "locale": "en", "url": "http://localhost"}),
            )]
            .into())
        })
        .with_route_files(Routing::default().api(api))
}

async fn send(address: SocketAddr, method: &str, uri: &str, body: &str, status: u16) -> Value {
    timeout(Duration::from_secs(5), async {
        let mut stream = TcpStream::connect(address).await.unwrap();
        let request = format!(
            "{method} {uri} HTTP/1.1\r\nHost: {address}\r\nAccept: application/json\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut wire = String::new();
        stream.read_to_string(&mut wire).await.unwrap();
        assert!(wire.starts_with(&format!("HTTP/1.1 {status} ")), "{uri}: {wire}");
        serde_json::from_str(wire.split_once("\r\n\r\n").unwrap().1).unwrap()
    }).await.unwrap()
}

#[tokio::test]
async fn typed_query_uses_only_the_query_string_and_aggregates_optional_fallbacks() {
    let root = tempfile::tempdir().unwrap();
    let app = build(Application::configure_at(root.path().to_owned())).create();
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let kernel = Arc::new(kernel);
    let service = axum::Router::new()
        .fallback(move |request: axum::extract::Request| kernel.clone().handle_transport(request));
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });

    let mapped = send(
        address,
        "GET",
        "/api/mapped?rows[7]=one&opts[8]=two",
        "",
        200,
    )
    .await;
    assert_eq!(mapped, json!({"items":{"7":"one"},"options":{"8":"two"}}));
    let mapped = send(
        address,
        "GET",
        "/api/mapped?rows[7]=one&opts[7]=two&opts[07]=three",
        "",
        200,
    )
    .await;
    assert_eq!(mapped, json!({"items":{"7":"one"},"options":null}));
    for query in ["rows[07]=two", "rows[7]=one&rows[07]=two&opts[8]=three"] {
        let mapped = send(address, "GET", &format!("/api/mapped?{query}"), "", 400).await;
        assert_eq!(
            mapped["errors"]
                .as_object()
                .unwrap()
                .keys()
                .collect::<Vec<_>>(),
            ["rows.07"]
        );
    }
    let fallback = json!({
        "q": "Rust", "pageNumber": 1, "keyword": "", "limit": 20, "active": null, "country": "",
    });
    let result = send(address, "GET", "/api/search?q=Rust", "", 200).await;
    assert_eq!(result, fallback);
    for query in [
        "page=bad&q=rust",
        "p=bad&q=rust",
        "p=&q=rust",
        "page=2&p=3&q=rust",
        "p=3&page=2&q=rust",
        "page=bad&p=3&q=rust",
    ] {
        let result = send(address, "GET", &format!("/api/strict?{query}"), "", 200).await;
        assert_eq!(result, json!({"page":1,"q":"rust"}));
    }
    for query in ["extra=1", "extra=", "extra=+"] {
        let result = send(address, "GET", &format!("/api/strict?{query}"), "", 400).await;
        assert_eq!(
            result["errors"]["extra"][0], "The extra field is prohibited.",
            "{query}: {result}"
        );
    }
    let result = send(address, "GET", "/api/strict?inactive=bad", "", 400).await;
    assert!(result["errors"]["inactive"].is_array());
    for (query, page, default) in [("page=12", 12, false), ("page=bad", 0, true)] {
        let result = send(address, "GET", &format!("/api/http-query?{query}"), "", 200).await;
        assert_eq!(result, json!({"page": page, "default": default}));
    }
    let result = send(address, "GET", "/api/strict?p=bad&extra=1&other=", "", 400).await;
    assert_eq!(
        result["errors"]["extra"][0],
        "The extra field is prohibited."
    );
    assert_eq!(
        result["errors"]["other"][0],
        "The other field is prohibited."
    );
    assert!(result["errors"]["p"].is_null(), "{result}");
    let result = send(
        address,
        "GET",
        "/api/search-count?count=abc&limit=bad&extra=bad",
        "",
        400,
    )
    .await;
    assert_eq!(result["errors"]["count"][0], "Enter a whole row count.");
    assert!(result["errors"]["limit"].is_array(), "{result}");
    assert!(result["errors"]["extra"].is_null(), "{result}");
    let result = send(
        address,
        "GET",
        "/api/search-count?count=12&limit=30&extra=bad",
        "",
        200,
    )
    .await;
    assert_eq!(result, json!({"count":12,"limit":30,"extra":null}));
    let result = send(
        address,
        "GET",
        "/api/search-count?rows=12&limit=30&offset=99",
        "",
        200,
    )
    .await;
    assert_eq!(result, json!({"count":12,"limit":30,"extra":null}));
    let result = send(
        address,
        "GET",
        "/api/search-count?rows=abc&limit=30&offset=bad",
        "",
        400,
    )
    .await;
    assert_eq!(result["errors"]["rows"][0], "Enter a whole row count.");
    assert!(result["errors"]["offset"].is_null(), "{result}");
    let result = send(
        address,
        "GET",
        "/api/search-count?rows=abc&limit=2&offset=99",
        "",
        400,
    )
    .await;
    assert_eq!(result["errors"]["rows"][0], "Enter a whole row count.");
    assert!(result["errors"]["limit"].is_array(), "{result}");
    assert!(result["errors"]["offset"].is_null(), "{result}");
    let result = send(
        address,
        "GET",
        "/api/search?q=Rust&pageNumber=no&active=unset&keyword=%20&limit=200&maybePage=no",
        "",
        200,
    )
    .await;
    assert_eq!(result, fallback);
    let result = send(address, "GET", "/api/search?q=R&pageNumber=3", "", 400).await;
    assert!(result["errors"]["q"].is_array(), "{result}");
    let result = send(address, "GET", "/api/search?q=%20", "", 400).await;
    assert!(result["errors"]["q"].is_array(), "{result}");
    let result = send(
        address,
        "GET",
        "/api/search-explicit?q=Rust&active=on&country=nl&maybePage=4",
        "",
        200,
    )
    .await;
    assert_eq!(result["active"], true);
    assert_eq!(result["country"], "NL");
    assert_eq!(result["maybePage"], 4);
    let result = send(address, "GET", "/api/search-facade?q=Rust", "", 200).await;
    assert_eq!(result, fallback);

    for uri in [
        "/api/controls?export=csv",
        "/api/controls?export=csv&page=no",
    ] {
        let response = send(address, "GET", uri, "", 400).await;
        assert!(response["errors"]["export"].is_array(), "{response}");
        assert!(response["errors"]["page"].is_null(), "{response}");
    }
    let response = send(address, "GET", "/api/controls?export=csv&page=2", "", 200).await;
    assert_eq!(response, json!({"page":2,"export":"csv"}));

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .no_proxy()
        .build()
        .unwrap();
    for path in ["regional", "regional-explicit", "regional-facade"] {
        let endpoint = format!("http://{address}/api/{path}?region=north&page=1");
        for (header, status) in [("north", 200), ("south", 400)] {
            let response = client
                .get(&endpoint)
                .header("accept", "application/json")
                .header("x-region", header)
                .send()
                .await
                .unwrap();
            assert_eq!(response.status().as_u16(), status, "{path}");
            let body = response.json::<Value>().await.unwrap();
            if status == 200 {
                assert_eq!(body, json!({"region":"north","page":1}), "{path}");
            } else {
                assert_eq!(
                    body["errors"]["region"][0], "The query region does not match this request.",
                    "{path}"
                );
            }
        }
        let malformed = client
            .get(format!("http://{address}/api/{path}?region=north&page=bad"))
            .header("accept", "application/json")
            .header("x-region", "south")
            .send()
            .await
            .unwrap();
        assert_eq!(malformed.status(), StatusCode::BAD_REQUEST, "{path}");
        let body = malformed.json::<Value>().await.unwrap();
        assert!(body["errors"]["page"].is_array(), "{path}: {body}");
        assert_eq!(
            body["errors"]["region"][0],
            "The query region does not match this request."
        );
    }

    let result = send(
        address,
        "POST",
        "/api/search/9?q=Rust",
        r#"{"q":"From body","pageNumber":99}"#,
        200,
    )
    .await;
    assert_eq!(
        result,
        json!({"id":9,"filters":fallback,"payload":{"q":"From body","pageNumber":99}})
    );
    let result = send(
        address,
        "POST",
        "/api/search/9",
        r#"{"q":"From body"}"#,
        400,
    )
    .await;
    assert!(result["errors"]["q"].is_array(), "{result}");

    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
    let mut app = TestApp::create(build).unwrap();
    let routes = app.artisan(["route:list", "--json"]).await;
    routes.assert_successful();
    assert!(routes.stdout.contains("api/search/{id}"), "{routes:?}");
}

#[tokio::test]
async fn query_extracts_axum_request_parts_without_a_body() {
    use axum::extract::FromRequestParts as _;
    let request = http::Request::get("/?q=Rust&pageNumber=bad")
        .body(())
        .unwrap();
    let (mut parts, ()) = request.into_parts();
    let Query(filters) = Query::<Filters>::from_request_parts(&mut parts, &())
        .await
        .unwrap();
    assert_eq!(filters.q, "Rust");
    assert_eq!(filters.page_number, 1);
    let request = http::Request::get("/?q=").body(()).unwrap();
    let (mut parts, ()) = request.into_parts();
    let rejection = Query::<Filters>::from_request_parts(&mut parts, &())
        .await
        .err()
        .unwrap();
    assert_eq!(rejection.status(), StatusCode::BAD_REQUEST);

    let request = http::Request::get("/?region=north&page=1")
        .header("x-region", "north")
        .extension(Arc::new("native-extension"))
        .body(())
        .unwrap();
    let (mut parts, ()) = request.into_parts();
    let Query(regional) = Query::<RegionalQuery>::from_request_parts(&mut parts, &())
        .await
        .unwrap();
    assert_eq!(regional.region, "north");
    assert_eq!(regional.page, 1);
    assert_eq!(parts.headers["x-region"], "north");
    assert_eq!(
        parts.extensions.get::<Arc<&str>>().map(|value| **value),
        Some("native-extension")
    );

    parts.headers.insert("x-region", "south".parse().unwrap());
    let rejection = Query::<RegionalQuery>::from_request_parts(&mut parts, &())
        .await
        .err()
        .unwrap();
    assert_eq!(rejection.status(), StatusCode::BAD_REQUEST);
    assert_eq!(parts.headers["x-region"], "south");

    use futures_util::FutureExt as _;
    let request = http::Request::get("/?marker=ready")
        .header("x-region", "north")
        .body(())
        .unwrap();
    let (mut parts, ()) = request.into_parts();
    let result = Query::<PendingQuery>::from_request_parts(&mut parts, &())
        .now_or_never()
        .map(|result| result.unwrap().0.marker);
    assert!(result.is_none());
    assert_eq!(parts.uri.query(), Some("marker=ready"));
    assert_eq!(parts.headers["x-region"], "north");

    let app = axum::Router::new().route(
        "/",
        axum::routing::post(
            |Query(query): Query<RegionalQuery>, body: String| async move {
                format!("{}:{}:{body}", query.region, query.page)
            },
        ),
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let response = reqwest::Client::new()
        .post(format!("http://{address}/?region=north&page=2"))
        .header("x-region", "north")
        .body("untouched")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.text().await.unwrap(), "north:2:untouched");
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
}
