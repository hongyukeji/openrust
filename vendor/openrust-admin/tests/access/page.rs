use super::*;
use openrust_admin::{Block, Page};

pub(super) fn component(
    _: &mut openrust::http::Request,
) -> HttpFuture<'_, Result<openrust::http::Response, HttpError>> {
    Box::pin(async {
        Ok(openrust::http::Response::new(
            r#"customElements.define('admin-editor',class extends HTMLElement {
            connectedCallback(){this.textContent=`编辑账号 ${this.data.id}`}
        })"#,
        )
        .with_header("content-type", "text/javascript"))
    })
}

struct Briefing;
impl Page for Briefing {
    const PATH: &'static str = "briefing";
    const LABEL: &'static str = "编辑简报";
    const MENU_GROUP: Option<&'static str> = Some("编辑部");
    const DASHBOARD_ORDER: Option<u16> = Some(10);
    fn blocks(
        request: &mut openrust::http::Request,
    ) -> HttpFuture<'_, Result<Vec<Block>, HttpError>> {
        Box::pin(async move {
            let (id, _) = openrust::auth::user_id(request)
                .await?
                .ok_or_else(openrust::auth::unauthenticated)?;
            Ok(vec![
                Block::Text {
                    title: "审核提示".into(),
                    body: "标题中的 <em> 按文本显示".into(),
                },
                Block::Statistic {
                    title: "我的文章".into(),
                    value: Articles::scope(&id, Operation::Index)?
                        .count_column("*")
                        .await?
                        .to_string(),
                },
                Block::Details {
                    title: "当前账号".into(),
                    items: vec![("用户编号".into(), id.to_string())],
                },
                Block::Component {
                    title: "当前编辑".into(),
                    name: "admin-editor",
                    data: json!({"id":id}),
                },
            ])
        })
    }
}
openrust_admin::register_page!(Briefing);

#[tokio::test]
async fn page_scope_and_menu_follow_permission_changes() {
    let mut app = application();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let path = "/service/admin/v1/schemas/briefing?7";
    app.get("/service/admin/v1/schemas/briefing")
        .await
        .unwrap()
        .assert_status(401);
    app.get(path).await.unwrap().assert_status(403);
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    db.statement(
        "CREATE TABLE articles(id INTEGER PRIMARY KEY,author_id INTEGER)",
        &[],
    )
    .await
    .unwrap();
    db.statement("INSERT INTO articles VALUES (1,7),(2,9)", &[])
        .await
        .unwrap();
    let gate = app.app().make::<GateRegistry>().await.unwrap();
    gate.define("admin.pages.briefing.view", |_, _| {
        Box::pin(async { Ok(true.into()) })
    });
    app.get(path)
        .await
        .unwrap()
        .assert_ok()
        .assert_json_path("data.blocks.1.value", "1")
        .assert_json_path("data.blocks.2.items.0.1", "7");
    app.get("/service/admin/v1/menus?7")
        .await
        .unwrap()
        .assert_json_path("data.1.label", "编辑简报")
        .assert_json_path("data.1.group", "编辑部")
        .assert_json_path("data.1.dashboard_order", 10);
    gate.define("admin.menus.manage", |_, _| {
        Box::pin(async { Ok(true.into()) })
    });
    // 用户可以移出默认分组，不能通过菜单请求提升为工作台区块或更改区块优先级。
    let save = http::Request::put("/service/admin/v1/menus?7")
        .header("accept", "application/json")
        .header("content-type", "application/json")
        .header("sec-fetch-site", "same-origin")
        .body(Body::from(
            json!({
                "original":[
                    {"resource":"articles","label":"文章"},
                    {"resource":"briefing","label":"编辑简报","group":"编辑部"}
                ],
                "items":[
                    {"resource":"articles","label":"文章","dashboard_order":1},
                    {"resource":"briefing","label":"编辑简报","group":null,"dashboard_order":2}
                ]
            })
            .to_string(),
        ))
        .unwrap();
    app.call(save).await.unwrap().assert_status(204);
    app.get("/service/admin/v1/menus?7")
        .await
        .unwrap()
        .assert_json_path("data.0", json!({"resource":"articles","label":"文章"}))
        .assert_json_path(
            "data.1",
            json!({"resource":"briefing","label":"编辑简报","dashboard_order":10}),
        );
    gate.define("admin.menus.manage", |_, _| {
        Box::pin(async { Ok(false.into()) })
    });
    gate.define("admin.pages.briefing.view", |_, _| {
        Box::pin(async { Ok(false.into()) })
    });
    app.get(path).await.unwrap().assert_status(403);
    app.get("/service/admin/v1/menus?7")
        .await
        .unwrap()
        .assert_json_path("data", json!([{"resource":"articles","label":"文章"},{"resource":"notifications","label":"消息中心","personal":true}]));
}
