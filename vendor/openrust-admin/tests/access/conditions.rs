use super::*;

static CALLS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

struct DeliveryResource<const RESERVED: bool>;
type Deliveries = DeliveryResource<false>;

#[test]
fn messaging_path_is_reserved_even_for_valid_resources() {
    let mut router = openrust::routing::Router::new();
    assert!(matches!(
        openrust_admin::register::<DeliveryResource<true>>(&mut router),
        Err(openrust::routing::RoutingError::ExtensionRegistration { .. })
    ));
}

impl<const RESERVED: bool> Resource for DeliveryResource<RESERVED> {
    const PATH: &'static str = if RESERVED {
        "deliveries"
    } else {
        "parcel-deliveries"
    };
    const LABEL: &'static str = "配送";
    const ABILITY: &'static str = "article";
    const ACTION_STATES: &'static [openrust_admin::ActionState] = &[openrust_admin::ActionState {
        action: "dispatch",
        field: "delivery",
        values: &["ship", "same,day"],
    }];
    const ACTION_DISPLAY: &'static [openrust_admin::ActionDisplay] =
        &[openrust_admin::ActionDisplay {
            action: "dispatch",
            icon: Some("history"),
            confirmation: Some("核对地址"),
            on_edit: true,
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
    let create = schema("/parcel-deliveries", "post");
    let patch = schema("/parcel-deliveries/{record}", "patch");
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
        ("", json!({}), 422),
        ("", json!({"delivery":"ship"}), 422),
        ("", json!({"delivery":"pickup","address":null}), 201),
        ("/1", json!({}), 422),
        ("/1", json!({"unknown":"x"}), 422),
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
            .uri(format!("/service/admin/v1/parcel-deliveries{path}?7"))
            .header("accept", "application/json")
            .header("content-type", "application/json")
            .header("sec-fetch-site", "same-origin")
            .body(Body::from(body.to_string()))
            .unwrap();
        let response = app.call(request).await.unwrap();
        response.assert_status(status);
        if body == json!({}) && path.is_empty() {
            assert!(response.json()["errors"]["delivery"].is_array());
        } else if body == json!({}) || body.get("unknown").is_some() {
            assert!(response.json().get("errors").is_none());
        } else if status == 422 {
            assert!(response.json()["errors"]["address"].is_array());
        }
    }
    let result = app
        .get("/service/admin/v1/parcel-deliveries/1?7")
        .await
        .unwrap();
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
    let schema = app
        .get("/service/admin/v1/schemas/parcel-deliveries?7")
        .await
        .unwrap()
        .json();
    let action = &schema["data"]["custom"][0];
    assert_eq!(action["confirmation"], "核对地址");
    assert_eq!(action["on_edit"], true);
    assert_eq!(action["icon"], "history");
    assert_eq!(action["bulk"], true);
    let submit = || {
        http::Request::post("/service/admin/v1/parcel-deliveries/bulk/dispatch?7")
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

struct Destinations;

impl Resource for Destinations {
    const PATH: &'static str = "destinations";
    const LABEL: &'static str = "收件地址";
    const ABILITY: &'static str = "article";
    const FIELDS: &'static [Field] = &[
        Field::new("id", "编号"),
        Field::new("delivery", "方式").writable("required|string"),
        Field::new("address", "地址")
            .only_when_required()
            .writable(r#"nullable|required_if:delivery,ship,"same,day"|string"#),
    ];
    fn scope(_: &Value, _: Operation) -> Result<Builder<'static>, HttpError> {
        Ok(openrust::support::facades::Db::table("destinations")?)
    }
    fn creating(_: &Value, values: Values) -> Result<Values, HttpError> {
        Ok(values)
    }
}

#[tokio::test]
async fn conditional_display_uses_one_branch_for_all_matching_values() {
    let mut app = resource_app::<Destinations, false>();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let spec: Value = serde_json::from_str(app.artisan(["admin:openapi"]).await.output()).unwrap();
    let schema = &spec["paths"]["/destinations"]["post"]["requestBody"]["content"]["application/json"]
        ["schema"];
    assert_eq!(
        schema["allOf"],
        json!([{
            "if":{"properties":{"delivery":{"enum":["ship","same,day"]}},"required":["delivery"]},
            "then":{"required":["address"],"properties":{"address":{"not":{"type":"null"}}}},
            "else":{"properties":{"address":{"type":"null"}}}
        }])
    );
    assert_eq!(
        schema["properties"]["address"]["x-admin-required-if"],
        json!([["delivery", "ship"], ["delivery", "same,day"]])
    );
    app.app().make::<DatabaseManager>().await.unwrap().connection(None).unwrap().statement(
        "CREATE TABLE destinations(id INTEGER PRIMARY KEY, delivery TEXT NOT NULL, address TEXT)", &[],
    ).await.unwrap();
    for (path, body, status) in [
        ("", json!({"delivery":"ship"}), 422),
        ("", json!({"delivery":"same,day"}), 422),
        ("", json!({"delivery":"pickup","address":"上海"}), 422),
        ("", json!({"delivery":"ship","address":"上海"}), 201),
        ("/1", json!({"delivery":"same,day"}), 200),
        ("/1", json!({"address":"成都"}), 200),
        ("/1", json!({"address":null}), 422),
        ("/1", json!({"delivery":"pickup"}), 422),
        ("/1", json!({"delivery":"pickup","address":null}), 200),
        ("/1", json!({"address":"北京"}), 422),
    ] {
        let request = http::Request::builder()
            .method(if path.is_empty() { "POST" } else { "PATCH" })
            .uri(format!("/service/admin/v1/destinations{path}?7"))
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
    let result = app.get("/service/admin/v1/destinations/1?7").await.unwrap();
    result.assert_json_path("data.delivery", "pickup");
    result.assert_json_path("data.address", Value::Null);
}

struct Pickup;

impl Resource for Pickup {
    const PATH: &'static str = "pickup";
    const LABEL: &'static str = "预约";
    const ABILITY: &'static str = "article";
    const FIELDS: &'static [Field] = &[
        Field::new("id", "编号"),
        Field::new("delivery", "方式").writable("required|string"),
        Field::new("urgent", "加急").writable("required|string"),
        Field::new("address", "地址")
            .only_when_required()
            .writable("nullable|required_if:delivery,ship,courier|required_if:urgent,yes|string"),
    ];

    fn scope(_: &Value, _: Operation) -> Result<Builder<'static>, HttpError> {
        Ok(openrust::support::facades::Db::table("pickup")?)
    }

    fn creating(_: &Value, values: Values) -> Result<Values, HttpError> {
        Ok(values)
    }

    async fn before_save(_: &Value, id: Option<i64>, input: &Value) -> Result<(), HttpError> {
        if id.is_some() && input["delivery"] == "pickup" {
            assert_eq!(*input, json!({"delivery":"pickup"}));
        }
        Ok(())
    }
}

#[tokio::test]
async fn any_visible_source_can_keep_the_field_active_across_partial_updates() {
    let mut app = resource_app::<Pickup, false>();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let spec: Value = serde_json::from_str(app.artisan(["admin:openapi"]).await.output()).unwrap();
    let schema =
        &spec["paths"]["/pickup"]["post"]["requestBody"]["content"]["application/json"]["schema"];
    assert_eq!(
        schema["allOf"],
        json!([{
            "if":{"anyOf":[
                {"properties":{"delivery":{"const":"ship"}},"required":["delivery"]},
                {"properties":{"delivery":{"const":"courier"}},"required":["delivery"]},
                {"properties":{"urgent":{"const":"yes"}},"required":["urgent"]}
            ]},
            "then":{"required":["address"],"properties":{"address":{"not":{"type":"null"}}}},
            "else":{"properties":{"address":{"type":"null"}}}
        }])
    );
    app.app().make::<DatabaseManager>().await.unwrap().connection(None).unwrap().statement(
        "CREATE TABLE pickup(id INTEGER PRIMARY KEY,delivery TEXT NOT NULL,urgent TEXT NOT NULL,address TEXT)",&[]
    ).await.unwrap();
    for (path, body, status) in [
        ("", json!({"delivery":"pickup","urgent":"yes"}), 422),
        (
            "",
            json!({"delivery":"pickup","urgent":"no","address":"A"}),
            422,
        ),
        (
            "",
            json!({"delivery":"courier","urgent":"no","address":"A"}),
            201,
        ),
        ("/1", json!({"urgent":"yes"}), 200),
        ("/1", json!({"delivery":"pickup"}), 200),
        ("/1", json!({"address":null}), 422),
        ("/1", json!({"urgent":"no"}), 422),
        ("/1", json!({"address":"B"}), 200),
        ("/1", json!({"urgent":"no","address":null}), 200),
        ("/1", json!({"address":"C"}), 422),
        ("/1", json!({"delivery":"ship"}), 422),
        ("/1", json!({"urgent":"yes","address":"D"}), 200),
    ] {
        let request = http::Request::builder()
            .method(if path.is_empty() { "POST" } else { "PATCH" })
            .uri(format!("/service/admin/v1/pickup{path}?7"))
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
    let result = app.get("/service/admin/v1/pickup/1?7").await.unwrap();
    result.assert_json_path("data.delivery", "pickup");
    result.assert_json_path("data.urgent", "yes");
    result.assert_json_path("data.address", "D");
}

struct Shipments;

impl Resource for Shipments {
    const PATH: &'static str = "shipments";
    const LABEL: &'static str = "配货";
    const ABILITY: &'static str = "article";
    const FIELDS: &'static [Field] = &[
        Field::new("id", "编号").kind(FieldType::Integer),
        Field::new("priority", "加急")
            .checkbox()
            .writable("required|boolean:strict"),
        Field::new("parcels", "件数")
            .kind(FieldType::Integer)
            .writable("required|integer:strict"),
        Field::new("reason", "原因")
            .only_when_required()
            .writable("nullable|required_if:priority,true|required_if:parcels,10,20|string"),
        Field::new("contact", "联系人")
            .only_when_required()
            .writable("nullable|required_if:parcels,10,20|string"),
    ];
    fn scope(_: &Value, _: Operation) -> Result<Builder<'static>, HttpError> {
        Ok(openrust::support::facades::Db::table("shipments")?)
    }
    fn creating(_: &Value, values: Values) -> Result<Values, HttpError> {
        Ok(values)
    }
}

#[tokio::test]
async fn typed_dependencies_keep_json_types_on_create_and_locked_partial_writes() {
    let mut app = resource_app::<Shipments, false>();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let spec: Value = serde_json::from_str(app.artisan(["admin:openapi"]).await.output()).unwrap();
    let guards = &spec["paths"]["/shipments"]["post"]["requestBody"]["content"]["application/json"]
        ["schema"]["allOf"];
    assert_eq!(
        guards[0]["if"]["anyOf"],
        json!([
            {"properties":{"priority":{"const":true}},"required":["priority"]},
            {"properties":{"parcels":{"const":10}},"required":["parcels"]},
            {"properties":{"parcels":{"const":20}},"required":["parcels"]}
        ])
    );
    assert_eq!(
        guards[1]["if"]["properties"]["parcels"]["enum"],
        json!([10, 20])
    );
    app.app().make::<DatabaseManager>().await.unwrap().connection(None).unwrap().statement(
        "CREATE TABLE shipments(id INTEGER PRIMARY KEY,priority BOOLEAN NOT NULL,parcels INTEGER NOT NULL,reason TEXT,contact TEXT)",&[]
    ).await.unwrap();
    for (path, body, status) in [
        ("", json!({"priority":"true","parcels":1,"reason":"A"}), 422),
        (
            "",
            json!({"priority":false,"parcels":"10","reason":"A","contact":"B"}),
            422,
        ),
        ("", json!({"priority":false,"parcels":1,"reason":"A"}), 422),
        ("", json!({"priority":true,"parcels":1}), 422),
        ("", json!({"priority":true,"parcels":1,"reason":"A"}), 201),
        ("/1", json!({"reason":null}), 422),
        ("/1", json!({"reason":"B"}), 200),
        ("/1", json!({"priority":false}), 422),
        ("/1", json!({"parcels":10}), 422),
        ("/1", json!({"parcels":20,"contact":"C"}), 200),
        ("/1", json!({"priority":false}), 200),
        ("/1", json!({"parcels":0,"reason":null}), 422),
        ("/1", json!({"parcels":0,"reason":null,"contact":null}), 200),
    ] {
        let request = http::Request::builder()
            .method(if path.is_empty() { "POST" } else { "PATCH" })
            .uri(format!("/service/admin/v1/shipments{path}?7"))
            .header("accept", "application/json")
            .header("content-type", "application/json")
            .header("sec-fetch-site", "same-origin")
            .body(Body::from(body.to_string()))
            .unwrap();
        let result = app.call(request).await.unwrap();
        result.assert_status(status);
    }
    let result = app.get("/service/admin/v1/shipments/1?7").await.unwrap();
    result.assert_json_path("data.priority", false);
    result.assert_json_path("data.parcels", 0);
    result.assert_json_path("data.reason", Value::Null);
    result.assert_json_path("data.contact", Value::Null);
}

#[test]
fn reject_ambiguous_numeric_or_boolean_activation() {
    struct Invalid<const CASE: u8>;
    impl<const CASE: u8> Resource for Invalid<CASE> {
        const PATH: &'static str = "invalid-trigger";
        const ABILITY: &'static str = "article";
        const FIELDS: &'static [Field] = &[
            Field::new("id", "编号"),
            match CASE {
                0 => Field::new("source", "条件")
                    .checkbox()
                    .writable("required|boolean"),
                1 => Field::new("source", "条件")
                    .checkbox()
                    .writable("required|boolean:strict"),
                _ => Field::new("source", "条件")
                    .kind(FieldType::Integer)
                    .writable("required|integer:strict"),
            },
            Field::new("note", "备注")
                .only_when_required()
                .writable(match CASE {
                    0 => "nullable|required_if:source,true|string",
                    1 => "nullable|required_if:source,1|string",
                    2 => "nullable|required_if:source,01|string",
                    _ => "nullable|required_if:source,9007199254740992|string",
                }),
        ];
        fn scope(_: &Value, _: Operation) -> Result<Builder<'static>, HttpError> {
            unreachable!()
        }
    }
    let mut router = openrust::routing::Router::new();
    for result in [
        openrust_admin::register::<Invalid<0>>(&mut router),
        openrust_admin::register::<Invalid<1>>(&mut router),
        openrust_admin::register::<Invalid<2>>(&mut router),
        openrust_admin::register::<Invalid<3>>(&mut router),
    ] {
        assert!(matches!(
            result,
            Err(openrust::routing::RoutingError::ExtensionRegistration { .. })
        ));
    }
}

#[test]
fn action_display_requires_a_real_unique_action_and_nonempty_text() {
    use openrust_admin::ActionDisplay;
    struct Invalid<const CASE: u8>;
    impl<const CASE: u8> Resource for Invalid<CASE> {
        const PATH: &'static str = Deliveries::PATH;
        const ABILITY: &'static str = Deliveries::ABILITY;
        const FIELDS: &'static [Field] = Deliveries::FIELDS;
        const ACTIONS: &'static [openrust_admin::Action] = Deliveries::ACTIONS;
        const ACTION_DISPLAY: &'static [ActionDisplay] = match CASE {
            2 => &[ActionDisplay {
                action: "dispatch",
                icon: Some("  "),
                confirmation: None,
                on_edit: true,
            }],
            3 => &[ActionDisplay {
                action: "dispatch",
                icon: None,
                confirmation: Some(" "),
                on_edit: true,
            }],
            _ => &[
                ActionDisplay {
                    action: "dispatch",
                    icon: None,
                    confirmation: None,
                    on_edit: true,
                },
                ActionDisplay {
                    action: if CASE == 0 { "unknown" } else { "dispatch" },
                    icon: None,
                    confirmation: None,
                    on_edit: true,
                },
            ],
        };
        fn scope(_: &Value, _: Operation) -> Result<Builder<'static>, HttpError> {
            unreachable!()
        }
    }
    let mut router = openrust::routing::Router::new();
    for result in [
        openrust_admin::register::<Invalid<0>>(&mut router),
        openrust_admin::register::<Invalid<1>>(&mut router),
        openrust_admin::register::<Invalid<2>>(&mut router),
        openrust_admin::register::<Invalid<3>>(&mut router),
    ] {
        assert!(matches!(
            result,
            Err(openrust::routing::RoutingError::ExtensionRegistration { .. })
        ));
    }
}

#[test]
fn date_range_rejects_unknown_recursive_incompatible_or_protected_start() {
    struct Period<const CASE: u8>;
    impl<const CASE: u8> Resource for Period<CASE> {
        const PATH: &'static str = "periods";
        const ABILITY: &'static str = "period";
        const PROTECTED_FIELDS: &'static [&'static str] =
            if CASE == 3 { &["starts_on"] } else { &[] };
        const FIELDS: &'static [Field] = &[
            Field::new("id", "编号"),
            Field::new("starts_on", "起点")
                .kind(if CASE == 2 {
                    FieldType::UtcDateTime
                } else {
                    FieldType::Date
                })
                .writable("nullable"),
            Field::new("ends_on", "终点")
                .kind(FieldType::Date)
                .after_or_equal(match CASE {
                    0 => "unknown",
                    1 => "ends_on",
                    _ => "starts_on",
                })
                .writable("nullable"),
        ];
        fn scope(_: &Value, _: Operation) -> Result<Builder<'static>, HttpError> {
            unreachable!()
        }
    }
    let mut router = openrust::routing::Router::new();
    for result in [
        openrust_admin::register::<Period<0>>(&mut router),
        openrust_admin::register::<Period<1>>(&mut router),
        openrust_admin::register::<Period<2>>(&mut router),
        openrust_admin::register::<Period<3>>(&mut router),
    ] {
        assert!(matches!(
            result,
            Err(openrust::routing::RoutingError::ExtensionRegistration { .. })
        ));
    }
}
