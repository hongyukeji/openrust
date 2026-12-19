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
        .assert_json_path("data.1.label", "编辑简报");
    gate.define("admin.pages.briefing.view", |_, _| {
        Box::pin(async { Ok(false.into()) })
    });
    app.get(path).await.unwrap().assert_status(403);
    app.get("/service/admin/v1/menus?7")
        .await
        .unwrap()
        .assert_json_path("data", json!([{"resource":"articles","label":"文章"},{"resource":"notifications","label":"消息中心","personal":true}]));
}
