use super::*;

struct Categories;
impl Resource for Categories {
    const PATH: &'static str = "categories";
    const ABILITY: &'static str = "article";
    const FIELDS: &'static [Field] = &[
        Field::new("id", "编号"),
        Field::new("kind", "分类")
            .radio()
            .options(&[("news", "新闻"), ("rust,web", "开发")])
            .writable("required"),
        Field::new("title", "标题").writable("required|string"),
        Field::new("visible", "展示")
            .checkbox()
            .writable("required|boolean"),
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
        "CREATE TABLE categories(id INTEGER PRIMARY KEY, kind TEXT NOT NULL, title TEXT NOT NULL, visible BOOLEAN NOT NULL)",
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
    app.call(write(
        "POST",
        "",
        json!({"kind":"rust,web","title":"示例","visible":false}),
    ))
    .await
    .unwrap()
    .assert_status(201);
    let data = app
        .get("/service/admin/v1/schemas/categories?7")
        .await
        .unwrap()
        .json();
    let find = |name: &str| {
        data["data"]["fields"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["name"] == name)
            .unwrap()
    };
    assert_eq!(find("kind")["control"], "radio");
    assert_eq!(find("visible")["control"], "checkbox");
    assert!(find("title").get("control").is_none());
    app.get("/service/admin/v1/categories/1?7")
        .await
        .unwrap()
        .assert_json_path("data.visible", false);
    app.call(write("PATCH", "/1", json!({"visible":true})))
        .await
        .unwrap()
        .assert_ok();
    app.call(write("PATCH", "/1", json!({"visible":null})))
        .await
        .unwrap()
        .assert_status(422);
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
        .assert_json_path("data.visible", true)
        .assert_json_path("data.kind", "rust,web");
}

#[test]
fn incompatible_controls_fail_during_registration() {
    struct Invalid<const CASE: u8>;
    impl<const CASE: u8> Resource for Invalid<CASE> {
        const PATH: &'static str = "invalid-controls";
        const ABILITY: &'static str = "article";
        const FIELDS: &'static [Field] = &[
            Field::new("id", "编号"),
            match CASE {
                0 => Field::new("mode", "模式")
                    .radio()
                    .writable("required|string"),
                1 => Field::new("show", "展示")
                    .checkbox()
                    .writable("nullable|boolean"),
                2 => Field::new("price", "价格").money("???", 2),
                3 => Field::new("price", "价格").decimal(3).sortable(),
                4 => Field::new("rate", "占比")
                    .percent(2)
                    .kind(FieldType::Integer),
                5 => Field::new("data", "内容").json().sortable(),
                6 => Field::new("size", "尺寸").slider(5, 5),
                7 => Field::new("score", "评分").rating().kind(FieldType::Text),
                9 => Field::new("node", "选项")
                    .tree_select(&[("a", "b")])
                    .writable("required"),
                10 => Field::new("node", "选项")
                    .options(&[("a", "甲"), ("b", "乙")])
                    .cascader(&[("a", "b"), ("b", "a")])
                    .writable("required"),
                11 => Field::new("node", "选项")
                    .options(&[("a", "甲"), ("b", "乙")])
                    .tree_select(&[("a", "missing")])
                    .writable("required"),
                12 => Field::new("node", "选项")
                    .options(&[("a", "甲"), ("b", "乙"), ("c", "丙")])
                    .cascader(&[("a", "b"), ("a", "c")])
                    .writable("required"),
                13 => Field::new("node", "选项")
                    .options(&[("a", "甲"), ("b", "乙")])
                    .tree_select(&[("a", "a")])
                    .writable("required"),
                14 => Field::new("glyph", "图标")
                    .icon_picker()
                    .writable("nullable"),
                20 => Field::new("source", "来源").hidden(" "),
                21 => Field::new("source", "来源").hidden("web").filterable(),
                19 => Field::new("password", "密码").password(),
                17 => Field::new("phone", "手机").mobile().writable("nullable"),
                18 => Field::new("citizen", "证件").id_card().writable("nullable"),
                16 => Field::new("region", "地区")
                    .options(&[("01", "北区"), ("0101", "一街")])
                    .region(&[("0101", "01")])
                    .writable("nullable")
                    .initial_option("01"),
                15 => Field::new("glyph", "图标")
                    .options(&[("roles", "角色")])
                    .icon_picker(),
                22 => Field::new("title", "标题")
                    .component("script")
                    .writable("string"),
                23 => Field::new("title", "标题")
                    .component("admin-../bad")
                    .writable("string"),
                24 => Field::new("title", "标题").component("admin-title"),
                25 => Field::new("title", "标题")
                    .component("admin-title")
                    .writable("required|integer"),
                26 => Field::new("title", "标题")
                    .component("admin-title")
                    .writable("string")
                    .options(&[("a", "甲")]),
                27 => Field::new("password", "密码")
                    .component("admin-title")
                    .writable("string"),
                _ => Field::new("body", "代码").code().kind(FieldType::Boolean),
            },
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
        openrust_admin::register::<Invalid<4>>(&mut router),
        openrust_admin::register::<Invalid<5>>(&mut router),
        openrust_admin::register::<Invalid<6>>(&mut router),
        openrust_admin::register::<Invalid<7>>(&mut router),
        openrust_admin::register::<Invalid<8>>(&mut router),
        openrust_admin::register::<Invalid<9>>(&mut router),
        openrust_admin::register::<Invalid<10>>(&mut router),
        openrust_admin::register::<Invalid<11>>(&mut router),
        openrust_admin::register::<Invalid<12>>(&mut router),
        openrust_admin::register::<Invalid<13>>(&mut router),
        openrust_admin::register::<Invalid<14>>(&mut router),
        openrust_admin::register::<Invalid<15>>(&mut router),
        openrust_admin::register::<Invalid<16>>(&mut router),
        openrust_admin::register::<Invalid<17>>(&mut router),
        openrust_admin::register::<Invalid<18>>(&mut router),
        openrust_admin::register::<Invalid<19>>(&mut router),
        openrust_admin::register::<Invalid<20>>(&mut router),
        openrust_admin::register::<Invalid<21>>(&mut router),
        openrust_admin::register::<Invalid<22>>(&mut router),
        openrust_admin::register::<Invalid<23>>(&mut router),
        openrust_admin::register::<Invalid<24>>(&mut router),
        openrust_admin::register::<Invalid<25>>(&mut router),
        openrust_admin::register::<Invalid<26>>(&mut router),
        openrust_admin::register::<Invalid<27>>(&mut router),
    ] {
        assert!(matches!(
            result,
            Err(openrust::routing::RoutingError::ExtensionRegistration { .. })
        ));
    }
}
