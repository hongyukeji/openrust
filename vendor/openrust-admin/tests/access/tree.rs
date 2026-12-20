use super::*;
use openrust_admin::{Block, ResourceSlot, Tree};

pub(super) struct Shelves;
impl Resource for Shelves {
    const PATH: &'static str = "shelves";
    const ABILITY: &'static str = "category";
    const BULK_DELETE: bool = true;
    const BULK_ACTIONS: &'static [&'static str] = &["rename"];
    const ACTIONS: &'static [openrust_admin::Action] = &[openrust_admin::Action {
        name: "rename",
        label: "修改名称",
        fields: &[Field::new("new_title", "新名称").writable("required|string|max:32")],
        handle: |query, input| {
            Box::pin(async move {
                let title = input.values["new_title"].as_str().unwrap();
                if input.actor.as_i64().is_none() || input.id <= 0 {
                    return Err(openrust::abort(403).into());
                }
                query
                    .update(Values::new().set("title", title.to_owned()))
                    .await?;
                Ok(())
            })
        },
    }];
    const VERSION_COLUMN: Option<&'static str> = Some("revision");
    const TREE: Option<Tree> = Some(Tree::new("shop_shelves", "above", "title"));
    const FIELDS: &'static [Field] = &[
        Field::new("id", "编号").kind(FieldType::Integer),
        Field::new("revision", "版本").kind(FieldType::Integer),
        Field::new("title", "名称").writable("required|string|max:100"),
        Field::new("above", "归属")
            .kind(FieldType::Integer)
            .writable("sometimes|integer|min:0"),
    ];
    async fn record_blocks(_: &Value, record: &Value) -> Result<Vec<Block>, HttpError> {
        Ok(vec![Block::Text {
            title: "当前目录".into(),
            body: format!(
                "{} · 版本 {}",
                record["title"].as_str().unwrap(),
                record["revision"]
            ),
        }])
    }
    fn blocks(slot: ResourceSlot, actor: &Value) -> Vec<Block> {
        match slot {
            ResourceSlot::Header => vec![Block::Component {
                title: "负责人".into(),
                name: "admin-editor",
                data: json!({"id":actor}),
            }],
            ResourceSlot::Toolbar => vec![Block::Text {
                title: "目录".into(),
                body: "可批量改名".into(),
            }],
            ResourceSlot::Create => vec![Block::Text {
                title: "新增提示".into(),
                body: "请确认上级目录".into(),
            }],
            ResourceSlot::Edit => vec![Block::Text {
                title: "编辑提示".into(),
                body: "修改仅对当前目录生效".into(),
            }],
            ResourceSlot::Detail => vec![Block::Text {
                title: "目录详情".into(),
                body: "<em>只读</em>".into(),
            }],
        }
    }
    fn scope(actor: &Value, _: Operation) -> Result<Builder<'static>, HttpError> {
        Ok(openrust::support::facades::Db::table("shop_shelves")?
            .r#where("owner", "=", actor.as_i64().unwrap())
            .or_where("owner", "=", 0_i64))
    }
    fn creating(actor: &Value, values: Values) -> Result<Values, HttpError> {
        Ok(values
            .set("owner", actor.as_i64().unwrap())
            .set("above", 99))
    }
    fn before_validate(
        _: &Value,
        _: Operation,
        field: &'static Field,
        value: &mut Value,
    ) -> Result<(), HttpError> {
        if field.name == "title"
            && let Some(input) = value.as_str()
        {
            *value = Value::from(input.trim());
        }
        Ok(())
    }
}

#[tokio::test]
async fn tree_uses_declared_columns_and_preserves_visibility_and_hooks() {
    let mut app = resource_app::<Shelves, false>();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    db.statement("CREATE TABLE shop_shelves(id INTEGER PRIMARY KEY,above INTEGER NOT NULL DEFAULT 0,title TEXT NOT NULL,owner INTEGER NOT NULL,revision INTEGER NOT NULL DEFAULT 1)", &[]).await.unwrap();
    db.statement(
        "INSERT INTO shop_shelves(id,above,title,owner) VALUES(1,0,'甲',7),(2,1,'乙',7),(3,2,'其他账号',9)",
        &[],
    )
    .await
    .unwrap();
    let write = |method: &str, path: &str, data: Value| {
        http::Request::builder()
            .method(method)
            .uri(format!("/service/admin/v1/shelves{path}?7"))
            .header("content-type", "application/json")
            .header("accept", "application/json")
            .header("sec-fetch-site", "same-origin")
            .body(Body::from(data.to_string()))
            .unwrap()
    };
    app.get("/service/admin/v1/schemas/shelves?7")
        .await
        .unwrap()
        .assert_json_path("data.slots.header.0.data.id", 7)
        .assert_json_path("data.slots.create.0.title", "新增提示")
        .assert_json_path("data.slots.edit.0.title", "编辑提示")
        .assert_json_path("data.slots.detail.0.title", "目录详情")
        .assert_json_path("data.tree", json!({"parent":"above","label":"title"}));
    app.call(write("POST", "", json!({"above":3,"title":"不可见"})))
        .await
        .unwrap()
        .assert_status(422);
    app.call(write("DELETE", "/2", json!({"versions":{"2":1}})))
        .await
        .unwrap()
        .assert_status(409);
    app.call(write("POST", "", json!({"above":2,"title":" 丙 "})))
        .await
        .unwrap()
        .assert_status(201);
    app.get("/service/admin/v1/shelves/4?7")
        .await
        .unwrap()
        .assert_json_path("data.above", 2);
    app.call(write("PATCH", "/1", json!({"versions":{"1":1},"above":4})))
        .await
        .unwrap()
        .assert_status(422);
    app.call(write("PATCH", "/4", json!({"versions":{"4":1},"above":3})))
        .await
        .unwrap()
        .assert_status(422);
    app.call(write("PATCH", "/3", json!({"versions":{"3":1},"above":1})))
        .await
        .unwrap()
        .assert_status(404);
    app.call(write("PATCH", "/4", json!({"versions":{"4":1},"above":1})))
        .await
        .unwrap()
        .assert_ok();
    app.get("/service/admin/v1/shelves?7&tree=1")
        .await
        .unwrap()
        .assert_json_path("meta.total", 3)
        .assert_json_path("data.2.above", 1)
        .assert_json_path("data.2.title", "丙");

    let change = "/1/actions/rename";
    app.call(write("POST", change, json!({"new_title":"甲"})))
        .await
        .unwrap()
        .assert_status(403);
    app.app()
        .make::<GateRegistry>()
        .await
        .unwrap()
        .define("category.rename", |_, _| {
            Box::pin(async { Ok(true.into()) })
        });
    app.get("/service/admin/v1/schemas/shelves?7")
        .await
        .unwrap()
        .assert_json_path("data.custom.0.form.properties.new_title.maxLength", 32)
        .assert_json_path("data.custom.0.bulk", true);
    for mut bad in [
        json!({}),
        json!({"new_title":"甲","owner":9}),
        json!({"new_title":"长".repeat(33)}),
    ] {
        bad["versions"] = json!({"1":1});
        app.call(write("POST", change, bad))
            .await
            .unwrap()
            .assert_status(422);
    }
    app.call(write(
        "POST",
        change,
        json!({"new_title":"甲一","versions":{"1":1}}),
    ))
    .await
    .unwrap()
    .assert_ok();
    app.get("/service/admin/v1/shelves/1?7")
        .await
        .unwrap()
        .assert_json_path("data.title", "甲一");
    app.call(write(
        "POST",
        "/bulk/rename",
        json!({"ids":[2,1],"new_title":"共同","versions":{"1":2,"2":1}}),
    ))
    .await
    .unwrap()
    .assert_json_path("data.ids", json!([1, 2]));
    app.get("/service/admin/v1/shelves/2?7")
        .await
        .unwrap()
        .assert_json_path("data.title", "共同");
    for invalid in [json!({}), json!({"4":0}), json!({"4":2,"1":3})] {
        app.call(write(
            "PATCH",
            "/4",
            json!({"title":"不能覆盖","versions":invalid}),
        ))
        .await
        .unwrap()
        .assert_status(422);
    }
    for method in ["PATCH", "DELETE"] {
        let mut body = json!({"versions":{"4":1}});
        if method == "PATCH" {
            body["title"] = json!("不能覆盖");
        }
        app.call(write(method, "/4", body))
            .await
            .unwrap()
            .assert_status(409);
    }
    app.call(write(
        "POST",
        change,
        json!({"new_title":"旧版本","versions":{"1":1}}),
    ))
    .await
    .unwrap()
    .assert_status(409);
    app.call(write(
        "POST",
        "/bulk/rename",
        json!({"ids":[1,2],"new_title":"全部撤回","versions":{"1":3,"2":1}}),
    ))
    .await
    .unwrap()
    .assert_status(409);
    app.get("/service/admin/v1/shelves/1?7")
        .await
        .unwrap()
        .assert_json_path("data.revision", 3)
        .assert_json_path("data.title", "共同");
    app.get("/service/admin/v1/shelves/4?7")
        .await
        .unwrap()
        .assert_json_path("data.revision", 2)
        .assert_json_path("data.title", "丙");
    app.call(write("DELETE", "/4", json!({"versions":{"4":2}})))
        .await
        .unwrap()
        .assert_ok();
    // 编号 6 仍有不可见子节点，必须整批拒绝，不能删除排在前面的叶节点。
    db.statement(
        "INSERT INTO shop_shelves(id,above,title,owner) VALUES(5,0,'丁',7),(6,0,'戊',7),(7,6,'子',9),(8,0,'己',7)",
        &[],
    ).await.unwrap();
    app.call(write(
        "POST",
        "/bulk/delete",
        json!({"ids":[6,5],"versions":{"5":1,"6":1}}),
    ))
    .await
    .unwrap()
    .assert_status(409);
    app.get("/service/admin/v1/shelves/5?7")
        .await
        .unwrap()
        .assert_json_path("data.title", "丁");
    app.call(write(
        "POST",
        "/bulk/delete",
        json!({"ids":[8,5],"versions":{"5":1,"8":1}}),
    ))
    .await
    .unwrap()
    .assert_ok()
    .assert_json_path("data.ids", json!([5, 8]));
    for id in [5, 8] {
        app.get(&format!("/service/admin/v1/shelves/{id}?7"))
            .await
            .unwrap()
            .assert_status(404);
    }
    app.get("/service/admin/v1/shelves/6?7")
        .await
        .unwrap()
        .assert_json_path("data.title", "戊");
    let gate = app.app().make::<GateRegistry>().await.unwrap();
    for ability in ["category.view", "category.create"] {
        gate.define(ability, |_, _| Box::pin(async { Ok(false.into()) }));
    }
    let response = app
        .get("/service/admin/v1/schemas/shelves?7")
        .await
        .unwrap();
    response.assert_ok().assert_json_path(
        "data.slots",
        json!({
            "header":[{"type":"component","title":"负责人","name":"admin-editor","data":{"id":7}}],
            "toolbar":[{"type":"text","title":"目录","body":"可批量改名"}]
        }),
    );
    let export = app.artisan(["admin:openapi"]).await;
    export.assert_successful();
    let spec: Value = serde_json::from_str(export.output()).unwrap();
    let paths = &spec["paths"];
    let bulk = &paths["/shelves/bulk/delete"]["post"];
    assert_eq!(bulk["x-admin-soft-delete"], false);
    assert_eq!(
        bulk["requestBody"]["content"]["application/json"]["schema"]["required"],
        json!(["ids", "versions"])
    );
    let show = &paths["/shelves/{record}"]["get"];
    assert_eq!(show["parameters"][0]["name"], "blocks");
    assert_eq!(show["parameters"][1]["name"], "block_cursor");
    assert_eq!(
        show["responses"]["200"]["content"]["application/json"]["schema"]["properties"]["next_block_cursor"]
            ["type"],
        "string"
    );
    assert_eq!(
        show["responses"]["200"]["content"]["application/json"]["schema"]["properties"]["blocks"]["type"],
        "array"
    );
    for method in ["patch", "delete"] {
        let op = &paths["/shelves/{record}"][method];
        assert!(op["responses"]["409"].is_object());
        let schema = &op["requestBody"]["content"]["application/json"]["schema"];
        assert_eq!(schema["required"], json!(["versions"]));
        assert_eq!(
            schema["properties"]["versions"]["x-version-column"],
            "revision"
        );
        if method == "patch" {
            assert_eq!(schema["minProperties"], 2);
        }
    }
    for (url, required) in [
        (
            "/shelves/bulk/rename",
            json!(["ids", "new_title", "versions"]),
        ),
        (
            "/shelves/{record}/actions/rename",
            json!(["new_title", "versions"]),
        ),
    ] {
        let schema = &paths[url]["post"]["requestBody"]["content"]["application/json"]["schema"];
        assert_eq!(schema["required"], required);
        assert_eq!(schema["properties"]["new_title"]["maxLength"], 32);
    }
}
