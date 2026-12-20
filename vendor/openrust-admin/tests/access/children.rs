use super::*;
use openrust_admin::HasMany;

struct Posts<const ALIAS: bool = false>;

impl<const ALIAS: bool> Resource for Posts<ALIAS> {
    const PATH: &'static str = if ALIAS { "unsafe-posts" } else { "articles" };
    const ABILITY: &'static str = if ALIAS { "unsafe.posts" } else { "article" };
    const VERSION_COLUMN: Option<&'static str> = Some("revision");
    const FIELDS: &'static [Field] = &[
        Field::new("id", "编号").kind(FieldType::Integer),
        Field::new("title", "标题").writable("required|string"),
        Field::new("revision", "版本").kind(FieldType::Integer),
    ];
    const HAS_MANY: &'static [HasMany] = &[HasMany {
        name: "sources",
        label: "资料",
        table: "sources",
        foreign_key: "parent_id",
        position: "position",
        morph: Some(("parent_type", "article")),
        fields: &[
            Field::new(if ALIAS { "PARENT_TYPE" } else { "title" }, "名称")
                .writable("required|string"),
        ],
        max: 4,
    }];
    fn scope(actor: &Value, operation: Operation) -> Result<Builder<'static>, HttpError> {
        Articles::scope(actor, operation)
    }
    fn creating(actor: &Value, values: Values) -> Result<Values, HttpError> {
        Articles::creating(actor, values)
    }
}

#[tokio::test]
async fn polymorphic_children_never_expose_or_replace_another_type() {
    let mut app = resource_app::<Posts, false>();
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
    for sql in [
        "CREATE TABLE articles (id INTEGER PRIMARY KEY, title TEXT, status TEXT, author_id INTEGER, revision INTEGER DEFAULT 1)",
        "CREATE TABLE sources (id INTEGER PRIMARY KEY, title TEXT, parent_id INTEGER, parent_type TEXT COLLATE NOCASE, position INTEGER)",
        "INSERT INTO sources VALUES(1,'论坛',1,'topic',0),(2,'其他',1,'Article',0)",
    ] {
        db.statement(sql, &[]).await.unwrap();
    }
    let request = |method: &str, suffix: &str, data: Value| {
        http::Request::builder()
            .method(method)
            .uri(format!("/service/admin/v1/articles{suffix}"))
            .header("accept", "application/json")
            .header("content-type", "application/json")
            .header("sec-fetch-site", "same-origin")
            .body(Body::from(data.to_string()))
            .unwrap()
    };
    app.call(request(
        "POST",
        "?7",
        json!({"title":"文章","sources":[{"title":"原始资料"}]}),
    ))
    .await
    .unwrap()
    .assert_status(201);
    for row in [
        json!({"id":1,"title":"越权"}),
        json!({"id":2,"title":"大小写"}),
        json!({"parent_type":"topic","title":"伪造类型"}),
    ] {
        app.call(request(
            "PATCH",
            "/1?7",
            json!({"versions":{"1":1},"title":"覆盖","sources":[row]}),
        ))
        .await
        .unwrap()
        .assert_status(422);
    }
    app.call(request("GET", "/1?9", json!({})))
        .await
        .unwrap()
        .assert_status(404);
    app.call(request("GET", "/1?7", json!({})))
        .await
        .unwrap()
        .assert_status(200)
        .assert_json_path("data.revision", 1)
        .assert_json_path("data.title", "文章")
        .assert_json_path("data.sources", json!([{"id":3,"title":"原始资料"}]));
    app.call(request(
        "PATCH",
        "/1?7",
        json!({"versions":{"1":1},"sources":[{"id":3,"title":"修改"}]}),
    ))
    .await
    .unwrap()
    .assert_status(200);
    app.call(request("DELETE", "/1?7", json!({"versions":{"1":2}})))
        .await
        .unwrap()
        .assert_status(200);
    let rows = db.table("sources").order_by("id").get_rows().await.unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].try_get::<String>("title").unwrap(), "论坛");
    assert_eq!(rows[1].try_get::<String>("title").unwrap(), "其他");

    // 标识符可能忽略大小写，普通可写字段不能别名到服务端控制的类型列。
    app.app()
        .scope(async {
            let mut router = openrust::routing::Router::new();
            assert!(matches!(
                openrust_admin::register::<Posts<true>>(&mut router),
                Err(openrust::routing::RoutingError::ExtensionRegistration { .. })
            ));
        })
        .await;
}
