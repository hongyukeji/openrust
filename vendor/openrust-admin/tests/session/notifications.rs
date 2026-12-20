use super::*;
use openrust::{
    http::{HttpError, HttpFuture, Request, Response},
    notifications::{
        Notifiable, Notification, NotificationResult,
        channels::{Channel, DatabaseChannel},
        messages::DatabaseMessage,
    },
    routing::{Router, RoutingError},
};
use openrust_admin::AdminRecipient;

struct Notice(&'static str);
impl Notification for Notice {
    fn id(&self) -> Option<&str> {
        Some(self.0)
    }
    fn via(&self, _: &dyn Notifiable) -> NotificationResult<Vec<String>> {
        Ok(vec!["database".into()])
    }
    fn to_database(&self, _: &dyn Notifiable) -> NotificationResult<Option<DatabaseMessage>> {
        Ok(Some(DatabaseMessage {
            data: json!({"title":"导出完成","body":"请查看报表","token":"private-token","sender":"测试助手","resource":"https://example.invalid/","url":"https://example.invalid/"}),
            kind: Some("test.export".into()),
            read_at: None,
        }))
    }
}
const MINE: &str = "00000000-0000-4000-8000-000000000001";
const OTHER: &str = "00000000-0000-4000-8000-000000000002";

fn deliver(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let db = openrust::database::Db::connection(None).unwrap();
        let mine = DatabaseChannel
            .queue_payload(&AdminRecipient(1), &Notice(MINE))
            .await
            .unwrap()
            .unwrap();
        db.statement("CREATE TRIGGER reject_message BEFORE INSERT ON notifications BEGIN SELECT RAISE(ABORT,'temporary failure'); END", &[]).await.unwrap();
        assert!(DatabaseChannel.send_queued(mine.clone()).await.is_err());
        db.statement("DROP TRIGGER reject_message", &[])
            .await
            .unwrap();
        DatabaseChannel.send_queued(mine).await.unwrap();
        AdminRecipient(2).notify(&Notice(OTHER)).await.unwrap();
        Ok(Response::no_content())
    })
}

pub(super) fn routes(router: &mut Router) -> Result<(), RoutingError> {
    router.get("/fixture-send", deliver);
    Ok(())
}

async fn inbox() -> TestApp {
    let mut app = build_host(false, true).await;
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    app.get("/api/fixture-send")
        .await
        .unwrap()
        .assert_status(204);
    db.statement("INSERT INTO notifications(id,type,notifiable_type,notifiable_id,data,created_at) SELECT '00000000-0000-4000-8000-000000000003',type,'users',notifiable_id,data,created_at FROM notifications WHERE id=?",&[MINE.into()]).await.unwrap();
    app
}

#[tokio::test]
#[ignore = "手工消息中心联调，使用 ADMIN_PREVIEW_PORT 指定本地端口"]
async fn inbox_preview() {
    super::preview::serve(inbox().await).await;
}

#[tokio::test]
async fn notifications_are_built_in_and_scoped_to_the_recipient() {
    let mut guest = application().await;
    guest
        .get("/api/admin/v1/notifications")
        .await
        .unwrap()
        .assert_status(401);
    let mut app = inbox().await;
    let admin = Client::login(&mut app, "admin@example.test").await;
    let get = || admin.request("GET", "notifications?unread=1", json!({}));
    let first = app.call(get()).await.unwrap();
    first
        .assert_ok()
        .assert_json_path("meta.total", 1)
        .assert_json_path("data.0.id", MINE)
        .assert_json_path("data.0.title", "导出完成")
        .assert_json_path("data.0.unread", true);
    assert!(!first.json().to_string().contains("private-token"));
    assert!(!first.json().to_string().contains("example.invalid"));
    first
        .assert_json_path("data.0.sender", "测试助手")
        .assert_json_path("data.0.type", "test.export");
    for query in [
        "type=other",
        "created_from=9999-01-01",
        "created_through=2000-12-31",
    ] {
        app.call(admin.request("GET", &format!("notifications?{query}"), json!({})))
            .await
            .unwrap()
            .assert_json_path("meta.total", 0);
    }
    for query in [
        "created_from=2026-02-30",
        "created_through=2026-2-2",
        "created_from=2026-03-01&created_through=2026-02-28",
    ] {
        app.call(admin.request("GET", &format!("notifications?{query}"), json!({})))
            .await
            .unwrap()
            .assert_status(422);
    }
    let mark = |method: &str, id: &str| {
        admin.request(method, &format!("notifications/{id}/read"), json!({}))
    };
    for id in [OTHER, "00000000-0000-4000-8000-000000000003", "invalid"] {
        app.call(mark("PUT", id)).await.unwrap().assert_status(404);
    }
    for method in ["PUT", "PUT", "DELETE", "DELETE"] {
        app.call(mark(method, MINE))
            .await
            .unwrap()
            .assert_status(204);
        app.call(get())
            .await
            .unwrap()
            .assert_json_path("meta.total", usize::from(method == "DELETE"));
    }
    app.call(admin.request("PUT", "notifications/read", json!({"user_id":2})))
        .await
        .unwrap()
        .assert_status(422);
    app.call(get())
        .await
        .unwrap()
        .assert_json_path("meta.total", 1);
    for _ in 0..2 {
        app.call(admin.request("PUT", "notifications/read", json!({})))
            .await
            .unwrap()
            .assert_status(204);
        app.call(get())
            .await
            .unwrap()
            .assert_json_path("meta.total", 0);
    }
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    let unread = db
        .table("notifications")
        .where_null("read_at")
        .count_column("*")
        .await
        .unwrap();
    assert_eq!(unread, 2, "其他接收者和同编号宿主账号的消息仍应未读");
}

#[cfg(feature = "activitylog")]
#[tokio::test]
async fn login_alerts_compare_successful_sessions_and_keep_device_details_private() {
    const ALERTS: &str = "notifications?type=admin.login.changed";
    let mut app = inbox().await;
    for (agent, password, count) in [
        ("Windows private-build", "session-fixture", Some(0)),
        ("Android private-build", "incorrect", None),
        ("Windows private-update", "session-fixture", Some(0)),
        ("Android private-build", "session-fixture", Some(1)),
        ("Android private-update", "session-fixture", Some(1)),
    ] {
        let guest = Client::from(&app.get("/api/admin/v1/session").await.unwrap());
        let mut login = guest.request(
            "POST",
            "login",
            json!({"email":"admin@example.test","password":password}),
        );
        login
            .headers_mut()
            .insert("user-agent", agent.parse().unwrap());
        let response = app.call(login).await.unwrap();
        let Some(expected) = count else {
            response.assert_status(401);
            continue;
        };
        let member = Client::from(&response);
        assert_ne!(member.token, guest.token);
        let inbox = app
            .call(member.request("GET", ALERTS, json!({})))
            .await
            .unwrap();
        inbox.assert_ok().assert_json_path("meta.total", expected);
        if expected > 0 {
            inbox
                .assert_json_path("data.0.type", "admin.login.changed")
                .assert_json_path("data.0.unread", true);
            let data = inbox.json().to_string();
            assert!(data.contains("设备平台"));
            for sensitive in [
                "private-",
                "Windows",
                "Android",
                "session-fixture",
                "admin@example.test",
            ] {
                assert!(!data.contains(sensitive));
            }
        }
    }
}
