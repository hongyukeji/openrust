use openrust::{
    auth::{AuthIdentifier, AuthManager, access::GateRegistry},
    contracts::auth::Authenticatable,
    database::{
        DatabaseManager,
        query::{Builder, Values},
    },
    foundation::Application,
    http::{Body, HttpError, HttpFuture},
    support::{ProviderResult, ServiceProvider},
    testing::TestApp,
};
use openrust_admin::{Field, FieldType, Operation, Resource};
use serde_json::{Value, json};

#[path = "access/children.rs"]
mod children;
#[path = "access/conditions.rs"]
mod conditions;
#[cfg(feature = "excel")]
#[path = "access/excel.rs"]
mod excel;
#[path = "access/forum.rs"]
mod forum;
#[path = "access/generator.rs"]
mod generator;
#[path = "access/hooks.rs"]
mod hooks;
#[path = "access/page.rs"]
mod page;
#[path = "support/preview.rs"]
mod preview;
#[cfg(feature = "sanctum")]
#[path = "access/token.rs"]
mod token;

struct Articles;
#[path = "access/options.rs"]
mod options;
impl Resource for Articles {
    const PATH: &'static str = "articles";
    const LABEL: &'static str = "文章";
    const DASHBOARD_COUNT: bool = true;
    const IMPORT: bool = true;
    const EXPORT: bool = true;
    const ABILITY: &'static str = "article";
    const FIELDS: &'static [Field] = &[
        Field::new("id", "编号").kind(FieldType::Integer),
        Field::new("title", "标题")
            .writable("required|string|max:100")
            .sortable(),
        Field::new("content", "正文")
            .kind(FieldType::Textarea)
            .writable("required|string"),
        Field::new("status", "状态")
            .filterable()
            .options(&[("draft", "草稿"), ("published", "已发布")]),
        Field::new("author", "作者"),
    ];
    const BELONGS_TO: &'static [openrust_admin::BelongsTo] = &[openrust_admin::BelongsTo {
        field: "author",
        foreign_key: "author_id",
        display: "name",
        scope: |actor| {
            let query = openrust::support::facades::Db::table("users")?;
            Ok(if actor == 10 {
                query.r#where("name", "!=", "受限")
            } else {
                query.r#where("id", "=", actor.as_i64().unwrap())
            })
        },
    }];
    const FORM_SECTIONS: &'static [openrust_admin::FormSection] = &[
        openrust_admin::FormSection::new("headline", "标题", &["title"]),
        openrust_admin::FormSection::new("body", "正文", &["content"]),
    ];
    const CREATE_LAYOUT: openrust_admin::FormLayout = openrust_admin::FormLayout::Steps;
    const EDIT_LAYOUT: openrust_admin::FormLayout = openrust_admin::FormLayout::Tabs;
    const SEARCH: &'static [&'static str] = &["title"];
    const ACTION_STATES: &'static [openrust_admin::ActionState] = &[openrust_admin::ActionState {
        action: "publish",
        field: "status",
        values: &["draft"],
    }];
    const BULK_ACTIONS: &'static [&'static str] = &["publish"];
    fn grid() -> Vec<&'static Field> {
        Self::FIELDS
            .iter()
            .filter(|f| f.name != "content")
            .collect()
    }
    const ACTIONS: &'static [openrust_admin::Action] = &[openrust_admin::Action {
        name: "publish",
        label: "发布",
        fields: &[],
        handle: |query, _| {
            Box::pin(async move {
                if query
                    .r#where("status", "=", "draft")
                    .update(Values::new().set("status", "published"))
                    .await?
                    == 0
                {
                    return Err(openrust::abort(404).into());
                }
                Ok(())
            })
        },
    }];
    fn scope(actor: &Value, op: Operation) -> Result<Builder<'static>, HttpError> {
        if matches!(
            op,
            Operation::Index | Operation::Show | Operation::Action("publish")
        ) && actor == 10
        {
            return Ok(openrust::support::facades::Db::table("articles")?);
        }
        Ok(openrust::support::facades::Db::table("articles")?.r#where(
            "author_id",
            "=",
            actor.as_i64().unwrap(),
        ))
    }
    fn creating(actor: &Value, values: Values) -> Result<Values, HttpError> {
        Ok(values
            .set("author_id", actor.as_i64().unwrap())
            .set("status", "draft"))
    }
}

#[derive(Debug)]
struct Actor(u64);
impl Authenticatable for Actor {
    fn get_auth_identifier_name(&self) -> &str {
        "id"
    }
    fn get_auth_identifier(&self) -> AuthIdentifier {
        self.0.into()
    }
    fn get_auth_password_name(&self) -> &str {
        "password"
    }
    fn get_auth_password(&self) -> Option<&str> {
        None
    }
    fn get_remember_token(&self) -> Option<&str> {
        None
    }
    fn set_remember_token(&mut self, _: Option<String>) {}
    fn get_remember_token_name(&self) -> &str {
        "remember_token"
    }
}

struct Fixture;
impl ServiceProvider for Fixture {
    fn boot<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            app.make::<AuthManager>()
                .await?
                .via_request("fixture", |request| {
                    let actor = request
                        .uri()
                        .query()
                        .and_then(|q| q.split('&').next())
                        .and_then(|s| s.parse().ok())
                        .map(|id| Box::new(Actor(id)) as Box<dyn Authenticatable>);
                    Box::pin(async move { Ok(actor) })
                });
            app.make::<GateRegistry>()
                .await?
                .define("admin.access", |user, _| {
                    let allowed = [7, 9, 10]
                        .into_iter()
                        .any(|id| user.get_auth_identifier() == Actor(id).get_auth_identifier());
                    Box::pin(async move { Ok(allowed.into()) })
                });
            let gate = app.make::<GateRegistry>().await?;
            #[cfg(feature = "excel")]
            for op in ["import", "export"] {
                gate.define(format!("article.{op}"), |user, _| {
                    let allowed = user.get_auth_identifier() == Actor(7).get_auth_identifier();
                    Box::pin(async move { Ok(allowed.into()) })
                });
            }
            gate.define("article.publish", |user, _| {
                let allowed = user.get_auth_identifier() == Actor(10).get_auth_identifier();
                Box::pin(async move { Ok(allowed.into()) })
            });
            for action in ["view_any", "view", "create", "update", "delete"] {
                gate.define(format!("category.{action}"), |_, _| {
                    Box::pin(async { Ok(true.into()) })
                });
                gate.define(format!("todo.{action}"), |_, _| {
                    Box::pin(async { Ok(true.into()) })
                });
                gate.define(format!("article.{action}"), |_, _| {
                    Box::pin(async { Ok(true.into()) })
                });
            }
            Ok(())
        })
    }
}

/// 仅在回环地址提供隔离的 SQLite 夹具，供浏览器与独立客户端联调。
#[tokio::test]
#[ignore = "手工浏览器联调，使用 ADMIN_PREVIEW_PORT 指定本地端口"]
async fn browser_preview() {
    let mut app = article_sessions().await;
    if let Some(path) = std::env::var_os("ADMIN_PREVIEW_SPEC") {
        let export = app.artisan(["admin:openapi"]).await;
        export.assert_successful();
        std::fs::write(path, export.output()).unwrap();
    }
    preview::serve(app).await;
}

async fn article_sessions() -> TestApp {
    let mut app = build_app::<true>();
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
    db.statement("CREATE TABLE articles (id INTEGER PRIMARY KEY, title TEXT NOT NULL, content TEXT NOT NULL, status TEXT NOT NULL, author_id INTEGER NOT NULL)",&[]).await.unwrap();
    db.statement("INSERT INTO articles(title,content,status,author_id) VALUES ('OpenRust 入门','示例正文','draft',7)",&[]).await.unwrap();
    db.statement("CREATE TABLE users(id INTEGER PRIMARY KEY, name TEXT, email TEXT, password TEXT, remember_token TEXT)",&[]).await.unwrap();
    for (id, name) in [(1, "admin"), (7, "author"), (9, "other"), (10, "editor")] {
        db.statement(
            "INSERT INTO users(id,name,email,password) VALUES(?,?,?,?)",
            &[
                id.into(),
                name.into(),
                format!("{name}@example.test").into(),
                "$2y$04$NiFeH4RpBAK.Tren4LgyiuuCBTXFHvWablgIKzxOLkEgC11QG0rO2".into(),
            ],
        )
        .await
        .unwrap();
    }
    db.statement("CREATE TABLE shop_shelves(id INTEGER PRIMARY KEY,above INTEGER NOT NULL DEFAULT 0,title TEXT NOT NULL,owner INTEGER NOT NULL,revision INTEGER NOT NULL DEFAULT 1)",&[]).await.unwrap();
    db.statement(
        "INSERT INTO shop_shelves(id,above,title,owner) VALUES(1,0,'展示柜',1)",
        &[],
    )
    .await
    .unwrap();
    app.artisan(["admin:user", "1"]).await.assert_successful();
    app
}

fn application() -> TestApp {
    build_app::<false>()
}

struct PrivateArticles;
impl Resource for PrivateArticles {
    const CREATE_LAYOUT: openrust_admin::FormLayout = openrust_admin::FormLayout::Dividers;
    const FORM_SECTIONS: &'static [openrust_admin::FormSection] = &[
        openrust_admin::FormSection::new("identity", "私有标题", &["title"]),
        openrust_admin::FormSection::new("body", "正文", &["content"]).collapsible(),
    ];
    const PATH: &'static str = Articles::PATH;
    const ABILITY: &'static str = Articles::ABILITY;
    const FIELDS: &'static [Field] = Articles::FIELDS;
    const BELONGS_TO: &'static [openrust_admin::BelongsTo] = Articles::BELONGS_TO;
    const SEARCH: &'static [&'static str] = Articles::SEARCH;
    const PROTECTED_FIELDS: &'static [&'static str] = &["title", "author", "status"];
    const DETAIL_SECTIONS: Option<&'static [openrust_admin::FormSection]> = Some(&[
        openrust_admin::FormSection::new("private", "受限", &["title", "author"]),
        openrust_admin::FormSection::new("metadata", "基本信息", &["id", "status"]).columns(2),
    ]);
    async fn record_blocks(
        _: &Value,
        record: &Value,
    ) -> Result<Vec<openrust_admin::Block>, HttpError> {
        Ok(vec![openrust_admin::Block::Component {
            title: "当前记录".into(),
            name: "admin-editor",
            data: record.clone(),
        }])
    }
    const EXPORT: bool = true;
    const IMPORT: bool = true;
    fn scope(actor: &Value, op: Operation) -> Result<Builder<'static>, HttpError> {
        let query = Articles::scope(actor, op)?;
        Ok(if matches!(op, Operation::Index) {
            query.or_where("status", "=", "published")
        } else {
            query
        })
    }
    fn creating(actor: &Value, values: Values) -> Result<Values, HttpError> {
        Articles::creating(actor, values)
    }
}

async fn restricted_articles() -> TestApp {
    let mut app = resource_app::<PrivateArticles, false>();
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
    db.statement("CREATE TABLE articles (id INTEGER PRIMARY KEY, title TEXT, content TEXT, status TEXT, author_id INTEGER)",&[]).await.unwrap();
    db.statement(
        "INSERT INTO articles VALUES (1,'保密标题','公开正文','draft',7)",
        &[],
    )
    .await
    .unwrap();
    app
}

#[tokio::test]
async fn list_filters_constrain_both_branches_of_a_resource_scope() {
    let mut app = restricted_articles().await;
    let gates = app.app().make::<GateRegistry>().await.unwrap();
    gates.define("article.fields.title.read", |_, _| {
        Box::pin(async { Ok(true.into()) })
    });
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    db.statement(
        "INSERT INTO articles VALUES (2,'Found','A','published',9),(3,'Found','B','draft',9)",
        &[],
    )
    .await
    .unwrap();
    for condition in ["search=Found", "match[title]=Found"] {
        app.get(&format!("/service/admin/v1/articles?7&{condition}"))
            .await
            .unwrap()
            .assert_json_path("meta.total", 1)
            .assert_json_path("data.0.id", 2);
    }
}

#[tokio::test]
async fn job_management_contract_preserves_permissions_cursors_and_string_identifiers() {
    let mut app = article_sessions().await;
    let export = app.artisan(["admin:openapi"]).await;
    export.assert_successful();
    let spec: Value = serde_json::from_str(export.output()).unwrap();
    let paths = &spec["paths"];
    for (group, parameter, actions) in [
        ("failures", "page", ["retry", "delete"]),
        ("batches", "before", ["retry", "cancel"]),
    ] {
        let base = format!("/dashboard/{group}");
        let index = &paths[&base]["get"];
        assert_eq!(index["x-ability"], format!("admin.{group}.view"));
        assert_eq!(index["parameters"][0]["name"], parameter);
        let fields = &index["responses"]["200"]["content"]["application/json"]["schema"]["properties"]
            ["data"]["properties"];
        assert_eq!(fields["items"]["maxItems"], 50);
        assert_eq!(fields["more"]["type"], "boolean");
        let item = &fields["items"]["items"]["properties"];
        assert_eq!(item["id"]["type"], "string");
        assert!(item.get("payload").is_none());
        for name in actions {
            let resource = if group == "batches" {
                format!("{base}/{{batch}}/{name}")
            } else {
                format!("{base}/{name}")
            };
            let write = &paths[resource]["post"];
            assert_eq!(write["parameters"][0]["name"], "X-CSRF-TOKEN");
            assert_eq!(
                write["x-required-abilities"],
                json!([
                    format!("admin.{group}.view"),
                    format!("admin.{group}.{name}")
                ])
            );
            if group == "failures" {
                let ids = &write["requestBody"]["content"]["application/json"]["schema"]["properties"]
                    ["ids"];
                assert_eq!(ids["items"]["type"], "string");
                assert_eq!(ids["maxItems"], 50);
                assert_eq!(ids["uniqueItems"], true);
            } else {
                assert!(write["responses"]["409"].is_object());
            }
        }
    }
}

#[tokio::test]
async fn field_permissions_restrict_projection_search_and_writes() {
    let mut app = restricted_articles().await;
    let export = app.artisan(["admin:openapi"]).await;
    export.assert_successful();
    let spec: Value = serde_json::from_str(export.output()).unwrap();
    let field = &spec["paths"]["/articles"]["post"]["requestBody"]["content"]["application/json"]["schema"]
        ["properties"]["title"];
    assert_eq!(field["x-admin-read"], "article.fields.title.read");
    assert_eq!(field["x-admin-write"], "article.fields.title.write");
    let schema = "/service/admin/v1/schemas/articles?7";
    let item = "/service/admin/v1/articles/1?7";
    let list = "/service/admin/v1/articles?7";
    let write = |method: &str, url: &str, data: Value| {
        http::Request::builder()
            .method(method)
            .uri(url)
            .header("sec-fetch-site", "same-origin")
            .header("accept", "application/json")
            .header("content-type", "application/json")
            .body(Body::from(data.to_string()))
            .unwrap()
    };
    let response = app.get(schema).await.unwrap();
    response
        .assert_json_path("data.searchable", false)
        .assert_json_path("data.grid", json!(["id", "content"]))
        .assert_json_path("data.create_layout","dividers")
        .assert_json_path("data.edit_layout","dividers")
        .assert_json_path("data.sections",json!([{"name":"body","label":"正文","fields":["content"],"columns":1,"collapsible":true}]))
        .assert_json_path("data.detail_sections",json!([{"name":"metadata","label":"基本信息","fields":["id"],"columns":2,"collapsible":false}]))
        .assert_json_path("data.writable", json!(["content"]));
    assert!(
        !response.json()["data"]["actions"]
            .as_array()
            .unwrap()
            .contains(&json!("create"))
    );
    assert!(
        response.json()["data"]["fields"]
            .as_array()
            .unwrap()
            .iter()
            .all(|f| f["name"] == "id" || f["name"] == "content")
    );
    assert!(
        response.json()["data"]["form"]["properties"]
            .get("title")
            .is_none()
    );
    app.get(list)
        .await
        .unwrap()
        .assert_json_path("data.0", json!({"id":1,"content":"公开正文"}));
    app.get(item)
        .await
        .unwrap()
        .assert_json_path("data", json!({"id":1,"content":"公开正文"}));
    assert!(app.get(item).await.unwrap().json().get("blocks").is_none());
    app.get(&format!("{item}&blocks=1"))
        .await
        .unwrap()
        .assert_json_path("blocks.0.data", json!({"id":1,"content":"公开正文"}));
    let cursor =
        openrust::pagination::Cursor::new([("id", openrust::database::Value::Integer(1))], true)
            .unwrap()
            .encode()
            .unwrap();
    app.get(&format!("{item}&blocks=1&block_cursor={cursor}"))
        .await
        .unwrap()
        .assert_status(422);
    app.get("/service/admin/v1/articles/999?7&blocks=1")
        .await
        .unwrap()
        .assert_status(404);
    for query in ["search=hidden", "filter[status]=draft", "sort=title"] {
        app.get(&format!("{list}&{query}"))
            .await
            .unwrap()
            .assert_status(422);
    }
    let gates = app.app().make::<GateRegistry>().await.unwrap();
    gates.define("article.fields.title.write", |_, _| {
        Box::pin(async { Ok(true.into()) })
    });
    app.call(write(
        "POST",
        list,
        json!({"title":"越权","content":"正文"}),
    ))
    .await
    .unwrap()
    .assert_status(403);
    app.call(write(
        "PATCH",
        item,
        json!({"title":null,"content":"被拒绝"}),
    ))
    .await
    .unwrap()
    .assert_status(403);
    gates.define("article.fields.title.write", |_, _| {
        Box::pin(async { Ok(false.into()) })
    });
    gates.define("article.fields.title.read", |_, _| {
        Box::pin(async { Ok(true.into()) })
    });
    app.get(item)
        .await
        .unwrap()
        .assert_json_path("data.title", "保密标题")
        .assert_json_path("data.content", "公开正文");
    app.call(write("PATCH", item, json!({"title":"只读"})))
        .await
        .unwrap()
        .assert_status(403);
    app.call(write("PATCH", item, json!({"content":"允许修改"})))
        .await
        .unwrap()
        .assert_status(200);
    gates.define("article.fields.title.write", |_, _| {
        Box::pin(async { Ok(true.into()) })
    });
    app.call(write("PATCH", item, json!({"title":"新标题"})))
        .await
        .unwrap()
        .assert_status(200);
    app.get(item)
        .await
        .unwrap()
        .assert_json_path("data.title", "新标题");
}

#[tokio::test]
async fn export_follows_host_routes_and_resource_projections() {
    let mut app = application();
    let export = app.artisan(["admin:openapi"]).await;
    export.assert_successful();
    let spec: Value = serde_json::from_str(export.output()).unwrap();
    assert_eq!(spec["servers"][0]["url"], "/service/admin/v1");
    let paths = &spec["paths"];
    let member_paths = &paths["/roles/members"];
    assert_eq!(member_paths["get"]["x-ability"], "admin.users.manage");
    assert_eq!(
        member_paths["post"]["requestBody"]["content"]["application/json"]["schema"]["properties"]
            ["password"]["writeOnly"],
        true
    );
    assert_eq!(
        paths.get("/roles/members/export").is_some(),
        cfg!(feature = "excel")
    );
    let required = spec["components"]["schemas"]["AdminMember"]["required"]
        .as_array()
        .unwrap();
    assert!(required.contains(&json!("status")));
    for name in ["email", "username", "phone"] {
        assert!(!required.contains(&json!(name)));
    }
    let error = &spec["components"]["schemas"]["ApiError"];
    assert_eq!(error["required"], json!(["success", "code", "message"]));
    assert_eq!(error["properties"]["success"]["const"], false);
    assert_eq!(
        error["properties"]["errors"]["additionalProperties"],
        json!({"type": "array", "items": {"type": "string"}})
    );
    for (path, method, status) in [
        ("/articles", "get", "401"),
        ("/logout", "post", "403"),
        ("/menus", "put", "409"),
        ("/articles/bulk/publish", "post", "422"),
    ] {
        let response = &paths[path][method]["responses"][status];
        assert!(response["description"].is_string());
        assert_eq!(
            response["content"]["application/json"]["schema"]["$ref"],
            "#/components/schemas/ApiError"
        );
    }
    let articles = &paths["/articles"];
    let status = articles["get"]["parameters"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == "filter[status]")
        .unwrap();
    assert_eq!(status["schema"]["enum"], json!(["draft", "published"]));
    if cfg!(feature = "excel") {
        assert_eq!(
            paths["/articles/export"]["post"]["x-required-abilities"],
            json!(["article.view_any", "article.export"])
        );
        assert_eq!(
            paths["/articles/import"]["post"]["x-ability"],
            "article.import"
        );
    } else {
        assert!(paths.get("/articles/export").is_none() && paths.get("/articles/import").is_none());
    }
    for path in [
        "/articles/bulk/publish",
        "/articles/{record}/actions/publish",
    ] {
        assert_eq!(
            paths[path]["post"]["x-admin-action-state"],
            json!({"field":"status","values":["draft"]})
        );
    }
    assert_eq!(
        paths["/articles/bulk/publish"]["post"]["x-ability"],
        "article.publish"
    );
    let grid = &articles["get"]["responses"]["200"]["content"]["application/json"]["schema"]["properties"]
        ["data"]["items"];
    assert_eq!(grid["required"], json!(["id", "title", "status", "author"]));
    assert_eq!(
        grid["properties"]["author"]["type"],
        json!(["string", "null"])
    );
    assert!(grid["properties"].get("content").is_none());
    let create = &articles["post"]["requestBody"]["content"]["application/json"]["schema"];
    assert_eq!(create["required"], json!(["title", "content"]));
    assert!(create["properties"].get("status").is_none());
    assert_eq!(create["properties"]["title"]["maxLength"], 100);
    assert_eq!(
        paths["/articles/{record}/actions/publish"]["post"]["x-ability"],
        "article.publish"
    );
}

fn build_app<const SESSION: bool>() -> TestApp {
    resource_app::<Articles, SESSION>()
}

fn resource_app<R: Resource, const SESSION: bool>() -> TestApp {
    TestApp::create(move |b| {
        let mut providers = openrust_admin::package_providers();
        #[cfg(feature="activitylog")]
        providers.extend(openrust_activitylog::package_providers());
        if !SESSION {providers.push(Box::new(Fixture));}
        b.with_config(move |root, _| {
            std::fs::write(root.join("admin.sqlite"), []).unwrap();
            Ok([
                ("database".into(),json!({"default":"test","connections":{"test":{"driver":"sqlite","database":root.join("admin.sqlite"),"max_connections":1}}})),
                ("api".into(), json!({"prefix":"service"})),
                ("admin".into(),json!({"title":"编辑部 <内测>","primary":"#00796b","components":"/service/briefing.js","personal_todos":false})),
                (
                    "app".into(),
                    json!({"url":"http://localhost","locale":"en","fallback_locale":"en","key":"01234567890123456789012345678901","cipher":"AES-256-CBC"}),
                ),
                ("session".into(), json!({"driver":"array","cookie":"article_session"})),
                ("cache".into(),json!({"default":"file","stores":{"file":{"driver":"file","path":root.join("cache"),"lock_path":root.join("locks")}}})),
                ("hashing".into(),json!({"driver":"bcrypt","bcrypt":{"rounds":4}})),
                (
                    "auth".into(),
                    if SESSION {json!({"defaults":{"guard":"web"},"guards":{"web":{"driver":"session","provider":"users"}},"providers":{"users":{"driver":"database","table":"users"}}})}else{json!({"defaults":{"guard":"web"},"guards":{"web":{"driver":"fixture"}}})},
                ),
            ]
            .into())
        })
        .with_route_files(openrust::foundation::configuration::Routing::default().api(|router:&mut openrust::routing::Router| {
            router.get("/briefing.js",page::component);
            if SESSION { openrust_admin::register::<tree::Shelves>(router)?; }
            openrust_admin::register::<R>(router)
        }))
        .with_providers(providers)
    })
    .unwrap()
}

#[tokio::test]
#[cfg(feature = "ui")]
async fn page_uses_request_language_and_direction() {
    let mut app = application();
    for lang in [
        "en", "zh-Hans", "zh-Hant", "ja", "ko", "fr", "de", "es", "pt", "it", "ru", "ar", "hi",
        "id", "vi", "th", "tr", "nl", "en",
    ] {
        let direction = if lang == "ar" { "rtl" } else { "ltr" };
        let req = http::Request::get("/admin")
            .header("accept-language", lang)
            .body(Body::empty())
            .unwrap();
        app.call(req)
            .await
            .unwrap()
            .assert_ok()
            .assert_see(&format!("<html lang=\"{lang}\" dir=\"{direction}\">"))
            .assert_see("data-locale-key=\"\"");
    }
    app.get("/admin?locale=ar&unrelated=private-marker")
        .await
        .unwrap()
        .assert_ok()
        .assert_see("data-locale-key=\"locale\" data-locale=\"ar\"")
        .assert_dont_see("private-marker");
}

#[tokio::test]
async fn page_and_embedded_assets_follow_the_ui_feature() {
    let mut app = application();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let page = app.get("/admin/articles?7").await.unwrap();
    #[cfg(feature = "ui")]
    let script = include_bytes!("../resources/assets/admin.js");
    let asset = app.get("/vendor/admin/admin.js").await.unwrap();
    if cfg!(feature = "ui") {
        page.assert_ok()
            .assert_see("<title>编辑部 &lt;内测&gt;</title>")
            .assert_see("data-primary=\"#00796b\"")
            .assert_see("data-components=\"/service/briefing.js\"")
            .assert_see("data-api=\"/service/admin/v1\"");
        asset.assert_ok();
        #[cfg(feature = "ui")]
        assert!(asset.body() == script, "后台脚本与预构建资源不一致");
        app.get("/admin/articles?8")
            .await
            .unwrap()
            .assert_status(403);
    } else {
        page.assert_status(404);
        asset.assert_status(404);
    }
}

#[tokio::test]
async fn identity_obeys_custom_api_prefix_and_admission() {
    let mut app = application();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    app.get("/service/admin/v1/menus?7")
        .await
        .unwrap()
        .assert_ok()
        .assert_json_path("data.0.label", "文章");
    app.app()
        .make::<GateRegistry>()
        .await
        .unwrap()
        .define("article.view_any", |_, _| {
            Box::pin(async { Ok(false.into()) })
        });
    app.get("/service/admin/v1/menus?7")
        .await
        .unwrap()
        .assert_json_path(
            "data",
            json!([{"resource":"notifications","label":"消息中心","personal":true}]),
        );
    app.get("/service/admin/v1/articles?7")
        .await
        .unwrap()
        .assert_status(403);
    // 未建文章表，撤权后不能发起计数查询。
    app.get("/service/admin/v1/dashboard?7")
        .await
        .unwrap()
        .assert_ok()
        .assert_json_path("data.counts", json!({}));
    app.get("/api/admin/v1/me?7")
        .await
        .unwrap()
        .assert_status(404);
    app.get("/service/admin/v1/me")
        .await
        .unwrap()
        .assert_status(401);
    app.get("/service/admin/v1/me?8")
        .await
        .unwrap()
        .assert_status(403);
    app.get("/service/admin/v1/me?7")
        .await
        .unwrap()
        .assert_ok()
        .assert_json_path("data.id", 7);
}

#[path = "access/tree.rs"]
mod tree;

#[tokio::test]
async fn category_branches_move_without_cycles_or_orphans() {
    let mut app = resource_app::<openrust_admin::Categories, false>();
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
    db.statement("CREATE TABLE categories(id INTEGER PRIMARY KEY,name TEXT,description TEXT,status TEXT,parent_id INTEGER NOT NULL DEFAULT 0)",&[]).await.unwrap();
    let write = |method: &str, path: &str, data: Value| {
        http::Request::builder()
            .method(method)
            .uri(format!("/service/admin/v1/categories{path}?7"))
            .header("content-type", "application/json")
            .header("accept", "application/json")
            .header("sec-fetch-site", "same-origin")
            .body(Body::from(data.to_string()))
            .unwrap()
    };
    app.get("/service/admin/v1/schemas/categories?7")
        .await
        .unwrap()
        .assert_ok()
        .assert_json_path("data.fields.0.label", "Category name")
        .assert_json_path("data.fields.3.initial", "enabled")
        .assert_json_path("data.fields.3.options.0.1", "Disabled");
    app.call(write(
        "POST",
        "",
        json!({"name":"No status","description":"Missing"}),
    ))
    .await
    .unwrap()
    .assert_status(422);
    for (name, parent) in [("技术", 0), ("语言", 1), ("Rust", 2), ("教程", 0)] {
        app.call(write(
            "POST",
            "",
            json!({"name":name,"description":"简介","status":"enabled","parent_id":parent}),
        ))
        .await
        .unwrap()
        .assert_status(201);
    }
    for bad in [1, 3, 99, -1] {
        app.call(write("PATCH", "/1", json!({"parent_id":bad})))
            .await
            .unwrap()
            .assert_status(422);
    }
    app.call(write("DELETE", "/1", json!({})))
        .await
        .unwrap()
        .assert_status(409);
    app.call(write("PATCH", "/2", json!({"parent_id":4})))
        .await
        .unwrap()
        .assert_ok();
    app.call(write("DELETE", "/1", json!({})))
        .await
        .unwrap()
        .assert_ok();
    app.get("/service/admin/v1/categories?7&tree=1")
        .await
        .unwrap()
        .assert_json_path("data.0.parent_id", 4)
        .assert_json_path("data.1.parent_id", 2);
}

#[tokio::test]
async fn personal_todos_keep_content_private_and_support_title_only_records() {
    let mut app = resource_app::<openrust_admin::PersonalTodos, false>();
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
    db.statement("CREATE TABLE todos(id INTEGER PRIMARY KEY, owner_id INTEGER NOT NULL, title TEXT NOT NULL, content TEXT, priority TEXT NOT NULL, status TEXT NOT NULL)", &[]).await.unwrap();
    app.get("/service/admin/v1/schemas/todos?7")
        .await
        .unwrap()
        .assert_json_path(
            "data.form.properties.content.type",
            json!(["string", "null"]),
        )
        .assert_json_path("data.form.properties.content.maxLength", 20000);
    let write = |method: &str, path: &str, data: Value| {
        http::Request::builder()
            .method(method)
            .uri(format!("/service/admin/v1/todos{path}"))
            .header("content-type", "application/json")
            .header("accept", "application/json")
            .header("sec-fetch-site", "same-origin")
            .body(Body::from(data.to_string()))
            .unwrap()
    };
    app.call(write(
        "POST",
        "?7",
        json!({"title":"备忘","priority":"normal","status":"pending"}),
    ))
    .await
    .unwrap()
    .assert_status(201);
    let body = "## 选题\n\n- [ ] 确认日期\n- [x] 准备材料";
    app.call(write("PATCH", "/1?7", json!({"content":body})))
        .await
        .unwrap()
        .assert_ok();
    for data in [json!({"owner_id":9}), json!({"content":"长".repeat(20001)})] {
        app.call(write("PATCH", "/1?7", data))
            .await
            .unwrap()
            .assert_status(422);
    }
    app.get("/service/admin/v1/todos/1?9")
        .await
        .unwrap()
        .assert_status(404);
    app.call(write("PATCH", "/1?9", json!({"content":"改写"})))
        .await
        .unwrap()
        .assert_status(404);
    app.get("/service/admin/v1/todos?9")
        .await
        .unwrap()
        .assert_json_path("meta.total", 0);
    app.get("/service/admin/v1/todos/1?7")
        .await
        .unwrap()
        .assert_json_path("data.content", body);
    app.call(write("PATCH", "/1?7", json!({"content":""})))
        .await
        .unwrap()
        .assert_ok();
    app.get("/service/admin/v1/todos/1?7")
        .await
        .unwrap()
        .assert_json_path("data.content", Value::Null);
}

#[tokio::test]
async fn scoped_crud_does_not_disclose_other_authors_or_accept_status_changes() {
    let mut app = application();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    app.get("/service/admin/v1/me?7").await.unwrap().assert_ok();
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    db.statement("CREATE TABLE articles (id INTEGER PRIMARY KEY, title TEXT NOT NULL, content TEXT NOT NULL, status TEXT NOT NULL, author_id INTEGER NOT NULL)",&[]).await.unwrap();
    db.statement(
        "CREATE TABLE users (id INTEGER PRIMARY KEY, name TEXT, password TEXT)",
        &[],
    )
    .await
    .unwrap();
    db.statement(
        "INSERT INTO users(id,name) VALUES (7,'作者甲'),(9,'作者乙')",
        &[],
    )
    .await
    .unwrap();
    let request = |method: &str, path: &str, body: Value| {
        http::Request::builder()
            .method(method)
            .uri(format!("/service/admin/v1/articles{path}"))
            .header("accept", "application/json")
            .header("content-type", "application/json")
            .header("sec-fetch-site", "same-origin")
            .body(Body::from(body.to_string()))
            .unwrap()
    };
    for actor in [7, 9] {
        app.call(request(
            "POST",
            &format!("?{actor}"),
            json!({"title":"Rust","content":"文章"}),
        ))
        .await
        .unwrap()
        .assert_status(201);
    }
    for (actor, total) in [(7, 1), (9, 1), (10, 2)] {
        app.get(&format!("/service/admin/v1/dashboard?{actor}"))
            .await
            .unwrap()
            .assert_ok()
            .assert_json_path("data.counts.articles", total);
    }
    db.enable_query_log();
    app.get("/service/admin/v1/articles?10")
        .await
        .unwrap()
        .assert_ok()
        .assert_json_path("data.0.author", "作者甲")
        .assert_json_path("data.1.author", "作者乙");
    let log = db.get_query_log();
    assert_eq!(log.iter().filter(|q| q.query.contains("users")).count(), 1);
    assert!(log.iter().all(|q| !q.query.contains("password")));
    db.statement("UPDATE users SET name='受限' WHERE id=9", &[])
        .await
        .unwrap();
    app.get("/service/admin/v1/articles/2?10")
        .await
        .unwrap()
        .assert_ok()
        .assert_json_path("data.author", Value::Null);
    db.statement("UPDATE users SET name='作者乙' WHERE id=9", &[])
        .await
        .unwrap();
    db.statement("DELETE FROM users WHERE id=9", &[])
        .await
        .unwrap();
    app.get("/service/admin/v1/articles/2?10")
        .await
        .unwrap()
        .assert_json_path("data.author", Value::Null);
    let mut forgery = request("DELETE", "/1?7", json!({}));
    forgery.headers_mut().remove("sec-fetch-site");
    app.call(forgery)
        .await
        .unwrap()
        .assert_status(403)
        .assert_json_path("code", "csrf_token_mismatch");
    app.get("/service/admin/v1/schemas/articles?7")
        .await
        .unwrap()
        .assert_ok()
        .assert_json_path("data.grid", json!(["id", "title", "status", "author"]))
        .assert_json_path(
            "data.detail",
            json!(["id", "title", "content", "status", "author"]),
        )
        .assert_json_path("data.writable", json!(["title", "content"]))
        .assert_json_path("data.form.required", json!(["title", "content"]))
        .assert_json_path("data.form.properties.title.maxLength", 100)
        .assert_json_path("data.fields.2.kind", "textarea")
        .assert_json_path(
            "data.fields.3.options",
            json!([["draft", "草稿"], ["published", "已发布"]]),
        )
        .assert_json_path("data.custom", json!([]));
    app.get("/service/admin/v1/schemas/articles?10")
        .await
        .unwrap()
        .assert_ok()
        .assert_json_path("data.custom.0.name", "publish")
        .assert_json_path("data.custom.0.bulk", true)
        .assert_json_path(
            "data.custom.0.state",
            json!({"field":"status","values":["draft"]}),
        );
    for (body, status) in [
        (json!({"ids":[]}), 422),
        (json!({"ids":[1,1]}), 422),
        (json!({"ids":[1,"2"]}), 422),
        (json!({"ids":[1], "status":"published"}), 422),
        (json!({"ids":(1..=101).collect::<Vec<_>>()}), 422),
        (json!({"ids":[1,999]}), 404),
    ] {
        app.call(request("POST", "/bulk/publish?10", body))
            .await
            .unwrap()
            .assert_status(status);
    }
    app.call(request("POST", "/bulk/publish?7", json!({"ids":[1,2]})))
        .await
        .unwrap()
        .assert_status(403);
    app.call(request("POST", "/1/actions/publish?7", json!({})))
        .await
        .unwrap()
        .assert_status(403);
    app.app()
        .make::<GateRegistry>()
        .await
        .unwrap()
        .define("article.publish", |_, _| {
            Box::pin(async { Ok(true.into()) })
        });
    app.call(request("POST", "/bulk/publish?7", json!({"ids":[1,2]})))
        .await
        .unwrap()
        .assert_status(404);
    assert_eq!(
        db.table("articles")
            .r#where("status", "=", "draft")
            .count_column("*")
            .await
            .unwrap(),
        2
    );
    app.call(request("POST", "/2/actions/publish?10", json!({})))
        .await
        .unwrap()
        .assert_ok();
    app.get("/service/admin/v1/articles/2?9")
        .await
        .unwrap()
        .assert_json_path("data.status", "published");
    app.call(request("POST", "/bulk/publish?10", json!({"ids":[1,2]})))
        .await
        .unwrap()
        .assert_status(404);
    app.get("/service/admin/v1/articles/1?7")
        .await
        .unwrap()
        .assert_json_path("data.status", "draft");
    for _ in 0..2 {
        app.call(request(
            "POST",
            "?9",
            json!({"title":"批量","content":"正文"}),
        ))
        .await
        .unwrap()
        .assert_status(201);
    }
    app.call(request("POST", "/bulk/publish?10", json!({"ids":[4,3]})))
        .await
        .unwrap()
        .assert_ok()
        .assert_json_path("data.ids", json!([3, 4]));
    assert_eq!(
        db.table("articles")
            .r#where("status", "=", "published")
            .count_column("*")
            .await
            .unwrap(),
        3
    );
    app.app()
        .make::<GateRegistry>()
        .await
        .unwrap()
        .define("article.publish", |_, _| {
            Box::pin(async { Ok(false.into()) })
        });
    app.call(request("POST", "/1/actions/publish?10", json!({})))
        .await
        .unwrap()
        .assert_status(403);
    app.get("/service/admin/v1/articles?7&search=Rust&filter[status]=draft&sort=-title&per_page=1")
        .await
        .unwrap()
        .assert_ok()
        .assert_json_path("meta.total", 1)
        .assert_json_path(
            "data.0",
            json!({"id":1,"title":"Rust","status":"draft","author":"作者甲"}),
        )
        .assert_json_path("data.0.id", 1);
    app.get("/service/admin/v1/articles/1?9")
        .await
        .unwrap()
        .assert_status(404);
    app.get("/service/admin/v1/articles?7")
        .await
        .unwrap()
        .assert_ok()
        .assert_json_path("data.0.id", 1);
    for invalid in [
        "sort=author_id",
        "sort=id",
        "filter[content]=Rust",
        "filter[status]=unknown",
        "per_page=101",
        "page=0",
    ] {
        app.get(&format!("/service/admin/v1/articles?7&{invalid}"))
            .await
            .unwrap()
            .assert_status(422);
    }
    for (method, path, data, status) in [
        ("PATCH", "/1?9", json!({"title":"越权"}), 404),
        ("DELETE", "/1?9", json!({}), 404),
        ("PATCH", "/1?7", json!({"status":"published"}), 422),
        ("PATCH", "/1?7", json!({"title":""}), 422),
        ("PATCH", "/1?7", json!({"title":"修改"}), 200),
    ] {
        app.call(request(method, path, data))
            .await
            .unwrap()
            .assert_status(status);
    }
    app.get("/service/admin/v1/articles/1?7")
        .await
        .unwrap()
        .assert_ok()
        .assert_json_path("data.title", "修改")
        .assert_json_path("data.content", "文章")
        .assert_json_path("data.status", "draft");
    app.call(request("DELETE", "/1?7", json!({})))
        .await
        .unwrap()
        .assert_ok();
    assert_eq!(db.table("articles").count_column("*").await.unwrap(), 3);
}
