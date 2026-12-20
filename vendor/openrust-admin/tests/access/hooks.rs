use super::*;
use openrust::{
    contracts::events::{Event, Listener},
    events::{Delivery, EventContext, EventError, EventFuture, EventResult, ListenerResponse},
    support::facades::{Db, Event as Events},
};
use openrust_admin::{Change, ResourceChanged};
use std::sync::Mutex;

struct Drafts;

struct AuditConsumer;

impl Listener for AuditConsumer {
    fn handle<'a>(
        &'a self,
        event: &'a dyn Event,
        _: &'a mut EventContext<'_>,
    ) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
        Box::pin(async move {
            let event = event.downcast_ref::<ResourceChanged>().unwrap();
            assert_eq!(event.resource, Drafts::PATH);
            let change = &event.change;
            assert!(change.id > 0);
            if matches!(change.operation, Operation::Action("publish")) {
                assert_eq!(change.actor, 10);
                step(if change.id == 1 {
                    "first event"
                } else {
                    "second event"
                });
            } else {
                assert_eq!(change.actor, 7);
                step("event");
            }
            if change.operation == Operation::Update {
                return Err(EventError::Listener {
                    source: "模拟提交后监听失败".into(),
                });
            }
            Ok(None)
        })
    }
}

// 本夹具只由下方一个测试使用，事务外观察回调顺序和回滚后的行为。
static STEPS: Mutex<Vec<&str>> = Mutex::new(Vec::new());

fn step(name: &'static str) {
    STEPS.lock().unwrap().push(name);
}

fn expect_steps(expected: &[&str]) {
    let steps = std::mem::take(&mut *STEPS.lock().unwrap());
    assert_eq!(steps, expected);
}

impl Resource for Drafts {
    const PATH: &'static str = Articles::PATH;
    const ABILITY: &'static str = Articles::ABILITY;
    const FIELDS: &'static [Field] = Articles::FIELDS;
    const IMPORT: bool = true;
    const ACTIONS: &'static [openrust_admin::Action] = Articles::ACTIONS;
    const BULK_ACTIONS: &'static [&'static str] = Articles::BULK_ACTIONS;

    fn scope(actor: &Value, operation: Operation) -> Result<Builder<'static>, HttpError> {
        Articles::scope(actor, operation)
    }
    fn creating(actor: &Value, values: Values) -> Result<Values, HttpError> {
        Articles::creating(actor, values)
    }
    fn before_validate(
        _: &Value,
        _: Operation,
        field: &'static Field,
        value: &mut Value,
    ) -> Result<(), HttpError> {
        if field.name == "title" {
            step("normalize");
            if let Some(title) = value.as_str() {
                *value = json!(title.trim());
            }
        }
        Ok(())
    }
    async fn before_save(_: &Value, _: Option<i64>, input: &Value) -> Result<(), HttpError> {
        step("save");
        if input["title"] == "blocked" {
            return Err(openrust::abort(409).into());
        }
        Ok(())
    }
    async fn before_delete(_: &Value, id: i64) -> Result<(), HttpError> {
        step("delete");
        if id == 1 {
            return Err(openrust::abort(409).into());
        }
        Ok(())
    }
    async fn before_action(
        actor: &Value,
        id: i64,
        action: &'static str,
        _: &Value,
    ) -> Result<(), HttpError> {
        assert_eq!(actor, &json!(10));
        assert_eq!(action, "publish");
        step(if id == 1 {
            "check first"
        } else {
            "check second"
        });
        if Db::table("articles")?
            .r#where("id", "=", id)
            .r#where("title", "=", "hold")
            .exists()
            .await?
        {
            return Err(openrust::abort(409).into());
        }
        Ok(())
    }
    async fn after_write(
        change: &Change,
        _tx: &mut openrust::database::Transaction,
    ) -> Result<(), HttpError> {
        step("written");
        if Db::table("articles")?
            .r#where("id", "=", change.id)
            .r#where("title", "=", "rollback")
            .exists()
            .await?
        {
            return Err(openrust::abort(409).into());
        }
        Ok(())
    }
    async fn after_commit(change: Change) {
        if matches!(change.operation, Operation::Action("publish")) {
            assert_eq!(change.actor, 10);
            step(if change.id == 1 {
                "first committed"
            } else {
                "second committed"
            });
            return;
        }
        assert_eq!(change.actor, 7);
        step("committed");
    }
}

#[tokio::test]
async fn authorized_writes_validate_before_save_and_defer_effects_until_commit() {
    let mut app = resource_app::<Drafts, false>();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    app.app()
        .scope(async {
            Events::listen(
                ResourceChanged::NAME,
                std::sync::Arc::new(AuditConsumer),
                Delivery::Sync,
            )
            .unwrap();
        })
        .await;
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    db.statement("CREATE TABLE articles (id INTEGER PRIMARY KEY, title TEXT, content TEXT, status TEXT, author_id INTEGER)", &[]).await.unwrap();
    let write = |method: &str, path: &str, data: Value| {
        http::Request::builder()
            .method(method)
            .uri(format!("/service/admin/v1/articles{path}"))
            .header("accept", "application/json")
            .header("content-type", "application/json")
            .header("sec-fetch-site", "same-origin")
            .body(Body::from(data.to_string()))
            .unwrap()
    };
    let draft = |title: &str| json!({"title":title, "content":"正文"});
    app.call(write("POST", "?8", draft("forbidden")))
        .await
        .unwrap()
        .assert_status(403);
    app.call(write(
        "POST",
        "?7",
        json!({"id":1,"title":"x","content":"正文"}),
    ))
    .await
    .unwrap()
    .assert_status(422);
    expect_steps(&[]);
    app.call(write("POST", "?7", draft("   ")))
        .await
        .unwrap()
        .assert_status(422);
    expect_steps(&["normalize"]);
    app.call(write("POST", "?7", draft(" blocked ")))
        .await
        .unwrap()
        .assert_status(409);
    expect_steps(&["normalize", "save"]);
    app.call(write("POST", "?7", draft(" one ")))
        .await
        .unwrap()
        .assert_status(201);
    expect_steps(&["normalize", "save", "written", "committed", "event"]);
    app.call(write("PATCH", "/1?9", draft("hidden")))
        .await
        .unwrap()
        .assert_status(404);
    app.call(write("DELETE", "/1?9", json!({})))
        .await
        .unwrap()
        .assert_status(404);
    expect_steps(&[]);
    app.call(write("PATCH", "/1?7", draft("rollback")))
        .await
        .unwrap()
        .assert_status(409);
    expect_steps(&["normalize", "save", "written"]);
    app.call(write("DELETE", "/1?7", json!({})))
        .await
        .unwrap()
        .assert_status(409);
    expect_steps(&["delete"]);
    assert!(
        db.table("articles")
            .r#where("title", "=", "one")
            .exists()
            .await
            .unwrap()
    );
    app.call(write("PATCH", "/1?7", json!({"title":" two "})))
        .await
        .unwrap()
        .assert_ok();
    expect_steps(&["normalize", "save", "written", "committed", "event"]);
    assert!(
        db.table("articles")
            .r#where("title", "=", "two")
            .exists()
            .await
            .unwrap()
    );
    #[cfg(feature = "excel")]
    {
        app.call(excel::upload(
            &[("first", "body"), ("rollback", "body")],
            "content",
        ))
        .await
        .unwrap()
        .assert_status(409);
        expect_steps(&[
            "normalize",
            "normalize",
            "save",
            "written",
            "save",
            "written",
        ]);
        assert_eq!(db.table("articles").count().await.unwrap(), 1);
    }
    app.call(write("POST", "?7", draft("third")))
        .await
        .unwrap()
        .assert_status(201);
    expect_steps(&["normalize", "save", "written", "committed", "event"]);
    app.call(write("DELETE", "/2?7", json!({})))
        .await
        .unwrap()
        .assert_ok();
    expect_steps(&["delete", "written", "committed", "event"]);
    assert_eq!(db.table("articles").count().await.unwrap(), 1);
    db.statement(
        "INSERT INTO articles(id,title,status,author_id) VALUES (2,'hold','draft',7)",
        &[],
    )
    .await
    .unwrap();
    let batch = || write("POST", "/bulk/publish?10", json!({"ids":[2,1]}));
    app.call(write("POST", "/1/actions/publish?7", json!({})))
        .await
        .unwrap()
        .assert_status(403);
    app.call(write("POST", "/bulk/publish?10", json!({"ids":[1,99]})))
        .await
        .unwrap()
        .assert_status(404);
    expect_steps(&[]);
    app.call(batch()).await.unwrap().assert_status(409);
    expect_steps(&["check first", "check second"]);
    db.statement("UPDATE articles SET title='rollback' WHERE id=2", &[])
        .await
        .unwrap();
    app.call(batch()).await.unwrap().assert_status(409);
    expect_steps(&["check first", "check second", "written", "written"]);
    assert_eq!(
        db.table("articles")
            .r#where("status", "=", "draft")
            .count()
            .await
            .unwrap(),
        2
    );
    db.statement("UPDATE articles SET title='reviewed' WHERE id=2", &[])
        .await
        .unwrap();
    app.call(batch()).await.unwrap().assert_ok();
    expect_steps(&[
        "check first",
        "check second",
        "written",
        "written",
        "first committed",
        "first event",
        "second committed",
        "second event",
    ]);
    assert_eq!(
        db.table("articles")
            .r#where("status", "=", "published")
            .count()
            .await
            .unwrap(),
        2
    );
    db.statement("UPDATE articles SET status='draft' WHERE id=1", &[])
        .await
        .unwrap();
    app.call(write("POST", "/1/actions/publish?10", json!({})))
        .await
        .unwrap()
        .assert_ok();
    expect_steps(&["check first", "written", "first committed", "first event"]);
}
