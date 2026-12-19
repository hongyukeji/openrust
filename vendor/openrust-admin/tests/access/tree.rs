use super::*;
use openrust_admin::Tree;

pub(super) struct Shelves;
impl Resource for Shelves {
    const PATH: &'static str = "shelves";
    const ABILITY: &'static str = "category";
    const TREE: Option<Tree> = Some(Tree::new("shop_shelves", "above", "title"));
    const FIELDS: &'static [Field] = &[
        Field::new("id", "编号").kind(FieldType::Integer),
        Field::new("title", "名称").writable("required|string|max:100"),
        Field::new("above", "归属")
            .kind(FieldType::Integer)
            .writable("sometimes|integer|min:0"),
    ];
    fn scope(actor: &Value, _: Operation) -> Result<Builder<'static>, HttpError> {
        Ok(
            openrust::support::facades::Db::table("shop_shelves")?.r#where(
                "owner",
                "=",
                actor.as_i64().unwrap(),
            ),
        )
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
    db.statement("CREATE TABLE shop_shelves(id INTEGER PRIMARY KEY,above INTEGER NOT NULL DEFAULT 0,title TEXT NOT NULL,owner INTEGER NOT NULL)", &[]).await.unwrap();
    db.statement(
        "INSERT INTO shop_shelves VALUES(1,0,'甲',7),(2,1,'乙',7),(3,2,'其他账号',9)",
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
        .assert_json_path("data.tree", json!({"parent":"above","label":"title"}));
    app.call(write("POST", "", json!({"above":3,"title":"不可见"})))
        .await
        .unwrap()
        .assert_status(422);
    app.call(write("DELETE", "/2", json!({})))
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
    app.call(write("PATCH", "/1", json!({"above":4})))
        .await
        .unwrap()
        .assert_status(422);
    app.call(write("PATCH", "/4", json!({"above":3})))
        .await
        .unwrap()
        .assert_status(422);
    app.call(write("PATCH", "/3", json!({"above":1})))
        .await
        .unwrap()
        .assert_status(404);
    app.call(write("PATCH", "/4", json!({"above":1})))
        .await
        .unwrap()
        .assert_ok();
    app.get("/service/admin/v1/shelves?7&tree=1")
        .await
        .unwrap()
        .assert_json_path("meta.total", 3)
        .assert_json_path("data.2.above", 1)
        .assert_json_path("data.2.title", "丙");
}
