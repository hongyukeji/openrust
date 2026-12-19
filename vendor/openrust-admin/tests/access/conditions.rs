use super::*;

static CALLS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

struct Deliveries;

impl Resource for Deliveries {
    const PATH: &'static str = "deliveries";
    const LABEL: &'static str = "配送";
    const ABILITY: &'static str = "article";
    const ACTION_STATES: &'static [openrust_admin::ActionState] = &[openrust_admin::ActionState {
        action: "dispatch",
        field: "delivery",
        values: &["ship", "same,day"],
    }];
    const BULK_ACTIONS: &'static [&'static str] = &["dispatch"];
    const ACTIONS: &'static [openrust_admin::Action] = &[openrust_admin::Action {
        name: "dispatch",
        label: "发货",
        fields: &[],
        handle: |_, _| {
            CALLS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Box::pin(async { Ok(()) })
        },
    }];
    const FIELDS: &'static [Field] = &[
        Field::new("id", "编号"),
        Field::new("delivery", "方式").writable("required|string"),
        Field::new("address", "地址").writable(
            r#"nullable|required_if:delivery,ship,"same,day"|required_if:urgent,yes|string"#,
        ),
        Field::new("urgent", "加急").writable("nullable|string"),
    ];
    fn scope(_: &Value, _: Operation) -> Result<Builder<'static>, HttpError> {
        Ok(openrust::support::facades::Db::table("deliveries")?)
    }
    fn creating(_: &Value, values: Values) -> Result<Values, HttpError> {
        Ok(values)
    }
    async fn before_save(_: &Value, id: Option<i64>, input: &Value) -> Result<(), HttpError> {
        if id.is_some() && input["delivery"] == "same,day" {
            assert_eq!(input, &json!({"delivery":"same,day"}));
        }
        Ok(())
    }
}

#[tokio::test]
async fn conditions_use_locked_state_but_update_only_supplied_fields() {
    let mut app = resource_app::<Deliveries, false>();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let spec: Value = serde_json::from_str(app.artisan(["admin:openapi"]).await.output()).unwrap();
    let schema = |path: &str, method: &str| {
        spec["paths"][path][method]["requestBody"]["content"]["application/json"]["schema"].clone()
    };
    let create = schema("/deliveries", "post");
    let patch = schema("/deliveries/{record}", "patch");
    assert_eq!(create["allOf"].as_array().unwrap().len(), 3);
    assert!(patch.get("allOf").is_none());
    assert_eq!(
        patch["properties"]["address"]["x-admin-required-if"],
        json!([
            ["delivery", "ship"],
            ["delivery", "same,day"],
            ["urgent", "yes"]
        ])
    );
    app.app().make::<DatabaseManager>().await.unwrap().connection(None).unwrap().statement(
        "CREATE TABLE deliveries(id INTEGER PRIMARY KEY, delivery TEXT NOT NULL, address TEXT, urgent TEXT)", &[],
    ).await.unwrap();
    for (path, body, status) in [
        ("", json!({"delivery":"ship"}), 422),
        ("", json!({"delivery":"pickup","address":null}), 201),
        ("/1", json!({"delivery":"ship"}), 422),
        ("/1", json!({"delivery":"same,day"}), 422),
        ("/1", json!({"urgent":"yes"}), 422),
        ("/1", json!({"address":null}), 200),
        ("/1", json!({"address":"上海"}), 200),
        ("/1", json!({"delivery":"same,day"}), 200),
        ("/1", json!({"address":null}), 422),
        ("/1", json!({"delivery":"pickup","address":null}), 200),
    ] {
        let request = http::Request::builder()
            .method(if path.is_empty() { "POST" } else { "PATCH" })
            .uri(format!("/service/admin/v1/deliveries{path}?7"))
            .header("accept", "application/json")
            .header("content-type", "application/json")
            .header("sec-fetch-site", "same-origin")
            .body(Body::from(body.to_string()))
            .unwrap();
        let response = app.call(request).await.unwrap();
        response.assert_status(status);
        if status == 422 {
            assert!(response.json()["errors"]["address"].is_array());
        }
    }
    let result = app.get("/service/admin/v1/deliveries/1?7").await.unwrap();
    result.assert_json_path("data.delivery", "pickup");
    result.assert_json_path("data.address", Value::Null);
}

#[tokio::test]
async fn actions_check_the_entire_batch_before_the_first_callback() {
    use std::sync::atomic::Ordering;
    let mut app = resource_app::<Deliveries, false>();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    app.app()
        .make::<GateRegistry>()
        .await
        .unwrap()
        .define("article.dispatch", |_, _| {
            Box::pin(async { Ok(true.into()) })
        });
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    db.statement("CREATE TABLE deliveries(id INTEGER PRIMARY KEY,delivery TEXT COLLATE NOCASE, address TEXT,urgent TEXT)", &[]).await.unwrap();
    db.statement(
        "INSERT INTO deliveries(id,delivery) VALUES(1,'ship'),(2,'SHIP')",
        &[],
    )
    .await
    .unwrap();
    let submit = || {
        http::Request::post("/service/admin/v1/deliveries/bulk/dispatch?7")
            .header("accept", "application/json")
            .header("content-type", "application/json")
            .header("sec-fetch-site", "same-origin")
            .body(Body::from(json!({"ids":[1,2]}).to_string()))
            .unwrap()
    };
    app.call(submit()).await.unwrap().assert_status(404);
    assert_eq!(CALLS.load(Ordering::SeqCst), 0);
    db.statement("UPDATE deliveries SET delivery='same,day' WHERE id=2", &[])
        .await
        .unwrap();
    app.call(submit()).await.unwrap().assert_ok();
    assert_eq!(CALLS.load(Ordering::SeqCst), 2);
}
