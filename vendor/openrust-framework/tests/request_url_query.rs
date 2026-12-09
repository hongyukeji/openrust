use openrust::{
    foundation::configuration::Routing,
    http::{Body, Json, Request},
    support::facades::{Request as CurrentRequest, Route},
    testing::TestApp,
};
use serde_json::json;

const QUERY: &str = "tag=a&filters%5Brole%5D=admin&tag=b&filters.role=raw&page=3";

#[tokio::test]
async fn route_builds_query_urls_from_ordered_pairs_and_preserves_existing_facade() {
    let mut app = TestApp::create(|builder| {
        builder
            .with_middleware(|middleware| {
                middleware
                    .trust_proxies(&["127.0.0.1"], openrust::http::TrustedProxyHeaders::DEFAULT)
                    .unwrap();
            })
            .with_routing(Routing::default().api(|| {
                Route::get("/users", |request: Request| async move {
                    let sorted: String =
                        request.full_url_with_query([("sort", "name"), ("dir", "desc")]);
                    let replaced: String = request.full_url_with_query([("page", 4)]);
                    let removed: String = request.full_url_without_query(["filters", "page"]);
                    let dropped_tag: String = request.full_url_without_query(["tag"]);
                    let legacy = CurrentRequest::full_url_with_query(&json!({"page": 8})).unwrap();
                    let legacy_removed =
                        CurrentRequest::full_url_without_query(&["filters.role"]).unwrap();
                    Json(json!({
                        "sorted": sorted,
                        "replaced": replaced,
                        "removed": removed,
                        "dropped_tag": dropped_tag,
                        "legacy": legacy,
                        "legacy_removed": legacy_removed,
                    }))
                })?;
                Ok(())
            }))
    })
    .unwrap();

    let base = "http://example.test:80/api/users";
    let request = ::http::Request::get(format!("{base}?{QUERY}"))
        .body(Body::empty())
        .unwrap();
    let response = app.call(request).await.unwrap();
    response.assert_ok();
    response.assert_json_path(
        "sorted",
        &json!(format!("{base}?{QUERY}&sort=name&dir=desc")),
    );
    response.assert_json_path(
        "replaced",
        &json!(format!(
            "{base}?tag=a&filters%5Brole%5D=admin&tag=b&filters.role=raw&page=4"
        )),
    );
    response.assert_json_path(
        "removed",
        &json!(format!("{base}?tag=a&tag=b&filters.role=raw")),
    );
    response.assert_json_path(
        "dropped_tag",
        &json!(format!(
            "{base}?filters%5Brole%5D=admin&filters.role=raw&page=3"
        )),
    );
    let data: serde_json::Value = response.try_json().unwrap();
    assert!(data["legacy"].as_str().unwrap().contains("page=8"));
    assert!(
        data["legacy_removed"]
            .as_str()
            .unwrap()
            .contains("filters_role=raw")
    );
    assert!(
        !data["legacy_removed"]
            .as_str()
            .unwrap()
            .contains("filters%5Brole%5D")
    );

    let mut forwarded = ::http::Request::get("/api/users?page=3")
        .header("host", "internal.test")
        .header("x-forwarded-host", "example.test")
        .header("x-forwarded-port", "8443")
        .header("x-forwarded-proto", "https")
        .header("x-forwarded-prefix", "/portal")
        .body(Body::empty())
        .unwrap();
    forwarded
        .extensions_mut()
        .insert(axum::extract::ConnectInfo(
            "127.0.0.1:12345".parse::<std::net::SocketAddr>().unwrap(),
        ));
    app.call(forwarded)
        .await
        .unwrap()
        .assert_ok()
        .assert_json_path(
            "removed",
            &json!("https://example.test:8443/portal/api/users"),
        );
}

#[test]
fn raw_origin_slashes_and_array_parameters_are_kept_or_replaced_as_documented() {
    let request = Request::from(
        ::http::Request::get("https://EXAMPLE.test:443/papers/?tag%5B0%5D=x&tag%5B%5D=y&tags=a+b")
            .body(Body::empty())
            .unwrap(),
    );
    assert_eq!(
        request.full_url_with_query([("tag", "new value"), ("tag", "literal&")]),
        "https://EXAMPLE.test:443/papers/?tags=a+b&tag=new+value&tag=literal%26",
    );
    assert_eq!(
        request.full_url_without_query(["tag", "tags"]),
        "https://EXAMPLE.test:443/papers/",
    );

    let keys = vec!["tag", "tags"];
    let legacy: Result<String, _> = request.full_url_without_query(&keys);
    assert_eq!(legacy.unwrap(), "https://example.test/papers");
}
