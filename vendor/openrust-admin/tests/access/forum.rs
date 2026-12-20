use super::*;
use openrust::support::facades::Db;

use std::sync::atomic::{AtomicUsize, Ordering};
static LOCK_CALLS: AtomicUsize = AtomicUsize::new(0);

struct Topics;

impl Resource for Topics {
    const PATH: &'static str = "topics";
    const DELETABLE: bool = false;
    const ABILITY: &'static str = "topic";
    const FIELDS: &'static [Field] = &[
        Field::new("id", "编号").kind(FieldType::Integer),
        Field::new("title", "主题"),
        Field::new("board_id", "版块")
            .kind(FieldType::Integer)
            .filterable(),
        Field::new("state", "状态"),
    ];
    const BULK_ACTIONS: &'static [&'static str] = &["lock"];
    const ACTIONS: &'static [openrust_admin::Action] = &[openrust_admin::Action {
        name: "lock",
        label: "锁帖",
        fields: &[],
        handle: |query, input| {
            LOCK_CALLS.fetch_add(1, Ordering::SeqCst);
            assert_eq!(input.values, json!({}));
            Box::pin(async move {
                if query
                    .r#where("state", "=", "open")
                    .update(Values::new().set("state", "locked"))
                    .await?
                    != 1
                {
                    return Err(openrust::abort(409).into());
                }
                Ok(())
            })
        },
    }];
    fn scope(actor: &Value, _: Operation) -> Result<Builder<'static>, HttpError> {
        let mut boards = Db::table("moderators")?.select(["board_id"]).r#where(
            "user_id",
            "=",
            actor.as_i64().unwrap(),
        );
        Ok(Db::table("topics")?.where_in_sub("board_id", &mut boards)?)
    }
    fn creating(_: &Value, _: Values) -> Result<Values, HttpError> {
        Err(openrust::abort(403).into())
    }
}

#[tokio::test]
async fn moderators_lock_only_topics_in_their_current_boards() {
    let mut app = resource_app::<Topics, false>();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let gate = app.app().make::<GateRegistry>().await.unwrap();
    for ability in ["topic.view_any", "topic.view", "topic.lock", "topic.delete"] {
        gate.define(ability, |_, _| Box::pin(async { Ok(true.into()) }));
    }
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    for sql in [
        "CREATE TABLE moderators(user_id INTEGER, board_id INTEGER, PRIMARY KEY(user_id,board_id))",
        "CREATE TABLE topics(id INTEGER PRIMARY KEY, board_id INTEGER, title TEXT, state TEXT)",
        "INSERT INTO moderators VALUES (7,11),(9,22)",
        "INSERT INTO topics VALUES (1,11,'甲','open'),(2,22,'乙','open'),(3,11,'丙','open')",
    ] {
        db.statement(sql, &[]).await.unwrap();
    }
    for (actor, hidden, board, total) in [(7, 2, 22, 2), (9, 1, 11, 1)] {
        app.get(&format!("/service/admin/v1/topics?{actor}"))
            .await
            .unwrap()
            .assert_ok()
            .assert_json_path("meta.total", total);
        app.get(&format!(
            "/service/admin/v1/topics?{actor}&filter[board_id]={board}"
        ))
        .await
        .unwrap()
        .assert_ok()
        .assert_json_path("data", json!([]));
        app.get(&format!("/service/admin/v1/topics/{hidden}?{actor}"))
            .await
            .unwrap()
            .assert_status(404);
    }
    // 即使宿主 Gate 允许删除，也不能给仅供版主锁帖的入口增加通用写路径。
    let spec: Value = serde_json::from_str(app.artisan(["admin:openapi"]).await.output()).unwrap();
    let item = &spec["paths"]["/topics/{record}"];
    assert!(item.get("get").is_some());
    assert!(item.get("delete").is_none());
    assert!(item.get("patch").is_none());
    assert!(spec["paths"]["/topics/{record}/actions/lock"]["post"].is_object());
    app.get("/service/admin/v1/schemas/topics?7")
        .await
        .unwrap()
        .assert_ok()
        .assert_json_path("data.actions", json!(["view"]));
    app.call(
        http::Request::delete("/service/admin/v1/topics/1?7")
            .header("accept", "application/json")
            .header("sec-fetch-site", "same-origin")
            .body(Body::empty())
            .unwrap(),
    )
    .await
    .unwrap()
    .assert_status(405);
    let lock = |ids: [i64; 2]| {
        http::Request::builder()
            .method("POST")
            .uri("/service/admin/v1/topics/bulk/lock?7")
            .header("accept", "application/json")
            .header("content-type", "application/json")
            .header("sec-fetch-site", "same-origin")
            .body(Body::from(json!({"ids":ids}).to_string()))
            .unwrap()
    };
    app.call(lock([1, 2])).await.unwrap().assert_status(404);
    let single = |id: i64| {
        http::Request::post(format!("/service/admin/v1/topics/{id}/actions/lock?7"))
            .header("accept", "application/json")
            .header("sec-fetch-site", "same-origin")
            .body(Body::empty())
            .unwrap()
    };
    app.call(single(2)).await.unwrap().assert_status(404);
    assert_eq!(LOCK_CALLS.load(Ordering::SeqCst), 0);
    assert_eq!(
        db.table("topics")
            .r#where("state", "=", "open")
            .count_column("*")
            .await
            .unwrap(),
        3
    );
    app.call(single(3)).await.unwrap().assert_ok();
    app.call(lock([1, 3])).await.unwrap().assert_status(409);
    app.get("/service/admin/v1/topics/1?7")
        .await
        .unwrap()
        .assert_json_path("data.state", "open");
    db.statement("UPDATE topics SET state='open' WHERE id=3", &[])
        .await
        .unwrap();
    app.call(lock([1, 3])).await.unwrap().assert_ok();
    app.get("/service/admin/v1/topics/2?9")
        .await
        .unwrap()
        .assert_json_path("data.state", "open");
    db.statement("DELETE FROM moderators WHERE user_id=7", &[])
        .await
        .unwrap();
    app.call(lock([1, 3])).await.unwrap().assert_status(404);
    assert_eq!(
        db.table("topics")
            .r#where("state", "=", "locked")
            .count_column("*")
            .await
            .unwrap(),
        2
    );
}
