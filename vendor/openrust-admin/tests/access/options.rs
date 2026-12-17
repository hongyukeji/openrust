use super::*;

struct Categories;
impl Resource for Categories {
    const PATH: &'static str = "categories";
    const ABILITY: &'static str = "article";
    const FIELDS: &'static [Field] = &[
        Field::new("id", "编号"),
        Field::new("kind", "分类")
            .options(&[("news", "新闻"), ("rust,web", "开发")])
            .writable("required"),
        Field::new("title", "标题").writable("required|string"),
    ];
    fn scope(_: &Value, _: Operation) -> Result<Builder<'static>, HttpError> {
        Ok(openrust::support::facades::Db::table("categories")?)
    }
    fn creating(_: &Value, values: Values) -> Result<Values, HttpError> {
        Ok(values)
    }
}

#[tokio::test]
async fn dictionary_validates_writes_and_preserves_stored_keys() {
    let mut app = resource_app::<Categories, false>();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let spec: Value = serde_json::from_str(app.artisan(["admin:openapi"]).await.output()).unwrap();
    let kind = &spec["paths"]["/categories"]["post"]["requestBody"]["content"]["application/json"]
        ["schema"]["properties"]["kind"];
    assert_eq!(kind["enum"], json!(["news", "rust,web"]));
    assert_eq!(kind["x-enum-labels"], json!(["新闻", "开发"]));
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    db.statement(
        "CREATE TABLE categories(id INTEGER PRIMARY KEY, kind TEXT NOT NULL, title TEXT NOT NULL)",
        &[],
    )
    .await
    .unwrap();
    let write = |method: &str, path: &str, body: Value| {
        http::Request::builder()
            .method(method)
            .uri(format!("/service/admin/v1/categories{path}?7"))
            .header("accept", "application/json")
            .header("content-type", "application/json")
            .header("sec-fetch-site", "same-origin")
            .body(Body::from(body.to_string()))
            .unwrap()
    };
    app.call(write("POST", "", json!({"kind":"rust,web","title":"示例"})))
        .await
        .unwrap()
        .assert_status(201);
    for value in [
        json!(null),
        json!(1),
        json!(""),
        json!("rust"),
        json!("新闻"),
    ] {
        let response = app
            .call(write("PATCH", "/1", json!({"kind":value})))
            .await
            .unwrap();
        response.assert_status(422);
        assert!(response.json()["errors"]["kind"].is_array());
    }
    app.call(write("PATCH", "/1", json!({"title":"修订"})))
        .await
        .unwrap()
        .assert_ok();
    app.get("/service/admin/v1/categories/1?7")
        .await
        .unwrap()
        .assert_json_path("data.kind", "rust,web");
}
