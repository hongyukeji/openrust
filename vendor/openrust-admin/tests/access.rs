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
use openrust_admin::{Field, Operation, Resource};
use serde_json::{Value, json};

struct Articles;
impl Resource for Articles {
    const PATH: &'static str = "articles";
    const LABEL: &'static str = "文章";
    const ABILITY: &'static str = "article";
    const FIELDS: &'static [Field] = &[
        Field::new("id", "编号").sortable(),
        Field::new("title", "标题")
            .writable("required|string|max:100")
            .sortable(),
        Field::new("content", "正文").writable("required|string"),
        Field::new("status", "状态").filterable(),
    ];
    const SEARCH: Option<&'static str> = Some("title");
    const ACTIONS: &'static [openrust_admin::Action] = &[openrust_admin::Action {
        name: "publish",
        label: "发布",
        handle: |query| {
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
        if op == Operation::Action("publish") && actor == 10 {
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
                        .headers()
                        .get("x-admin-fixture")
                        .and_then(|v| v.to_str().ok())
                        .or_else(|| request.uri().query().and_then(|q| q.split('&').next()))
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
            gate.define("article.publish", |user, _| {
                let allowed = user.get_auth_identifier() == Actor(10).get_auth_identifier();
                Box::pin(async move { Ok(allowed.into()) })
            });
            for action in ["view_any", "view", "create", "update", "delete"] {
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
    use openrust::contracts::http::Kernel as _;
    use std::sync::Arc;
    let port: u16 = std::env::var("ADMIN_PREVIEW_PORT")
        .unwrap()
        .parse()
        .unwrap();
    let mut app = application();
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
    let mut kernel = app.http_kernel();
    kernel.bootstrap().await.unwrap();
    let kernel = Arc::new(kernel);
    let router = axum::Router::new().fallback(move |mut request: axum::extract::Request| {
        let kernel = kernel.clone();
        request
            .headers_mut()
            .insert("x-admin-fixture", http::HeaderValue::from_static("7"));
        async move { kernel.handle_transport(request).await }
    });
    let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, port))
        .await
        .unwrap();
    axum::serve(listener, router)
        .with_graceful_shutdown(async {
            tokio::time::sleep(std::time::Duration::from_secs(600)).await
        })
        .await
        .unwrap();
}

fn application() -> TestApp {
    TestApp::create(|b| {
        let mut providers = openrust_admin::package_providers();
        providers.push(Box::new(Fixture));
        b.with_config(|root, _| {
            std::fs::write(root.join("admin.sqlite"), []).unwrap();
            Ok([
                ("database".into(),json!({"default":"test","connections":{"test":{"driver":"sqlite","database":root.join("admin.sqlite"),"max_connections":1}}})),
                ("api".into(), json!({"prefix":"service"})),
                (
                    "app".into(),
                    json!({"locale":"en","fallback_locale":"en","key":"01234567890123456789012345678901","cipher":"AES-256-CBC"}),
                ),
                ("session".into(), json!({"driver":"array"})),
                (
                    "auth".into(),
                    json!({"defaults":{"guard":"web"},"guards":{"web":{"driver":"fixture"}}}),
                ),
            ]
            .into())
        })
        .with_route_files(openrust::foundation::configuration::Routing::default().api(|router: &mut openrust::routing::Router|openrust_admin::register::<Articles>(router)))
        .with_providers(providers)
    })
    .unwrap()
}

#[tokio::test]
async fn page_and_embedded_assets_follow_the_ui_feature() {
    let mut app = application();
    let page = app.get("/admin/articles?7").await.unwrap();
    let asset = app.get("/vendor/admin/admin.js").await.unwrap();
    if cfg!(feature = "ui") {
        page.assert_ok()
            .assert_see("data-api=\"/service/admin/v1\"");
        asset.assert_ok();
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
        .assert_json_path("data", json!([]));
    app.get("/service/admin/v1/articles?7")
        .await
        .unwrap()
        .assert_status(403);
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
        .assert_json_path("data.custom", json!([]));
    app.get("/service/admin/v1/schemas/articles?10")
        .await
        .unwrap()
        .assert_ok()
        .assert_json_path("data.custom.0.name", "publish");
    app.call(request("POST", "/1/actions/publish?7", json!({})))
        .await
        .unwrap()
        .assert_status(403);
    app.call(request("POST", "/2/actions/publish?10", json!({})))
        .await
        .unwrap()
        .assert_ok();
    app.get("/service/admin/v1/articles/2?9")
        .await
        .unwrap()
        .assert_json_path("data.status", "published");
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
        .assert_json_path("data.0.id", 1);
    app.get("/service/admin/v1/articles/1?9")
        .await
        .unwrap()
        .assert_status(404);
    app.get("/service/admin/v1/articles?7&sort=author_id")
        .await
        .unwrap()
        .assert_status(422);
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
        .assert_json_path("data.status", "draft");
    app.call(request("DELETE", "/1?7", json!({})))
        .await
        .unwrap()
        .assert_ok();
    assert_eq!(db.table("articles").count_column("*").await.unwrap(), 1);
}
