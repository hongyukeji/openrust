use super::{Client, DatabaseManager, application, json};

#[tokio::test]
async fn member_managers_only_see_and_assign_grantable_roles() {
    let mut app = application().await;
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    for email in ["manager@example.test", "member@example.test"] {
        db.statement(
            "INSERT INTO users(email,password) SELECT ?,password FROM users WHERE id=1",
            &[email.into()],
        )
        .await
        .unwrap();
    }
    let admin = Client::login(&mut app, "admin@example.test").await;
    for (name, abilities) in [
        ("分配员", vec!["admin.access", "admin.users.manage"]),
        ("访客", vec!["admin.access"]),
        ("运营", vec!["admin.access", "admin.menus.manage"]),
    ] {
        app.call(admin.request("POST", "roles", json!({"name":name,"abilities":abilities})))
            .await
            .unwrap()
            .assert_status(201);
    }
    app.call(admin.request("PUT", "roles/2/users/2", json!({})))
        .await
        .unwrap()
        .assert_status(204);
    let manager = Client::login(&mut app, "manager@example.test").await;
    app.call(manager.request("GET", "menus", json!({})))
        .await
        .unwrap()
        .assert_json_path("data", json!([{"resource":"notifications","label":"消息中心","personal":true},{"resource":"roles","label":"成员管理"}]));
    app.call(manager.request("GET", "menus?pages=1", json!({})))
        .await
        .unwrap()
        .assert_json_path(
            "data",
            json!([
                {"resource":"@groups","label":"用户分组"},
                {"resource":"@members","label":"用户管理"},
                {"resource":"notifications","label":"消息中心","personal":true},
                {"resource":"team-tasks","label":"团队待办"}
            ]),
        );
    // 仅可查看自己的收件列表。管理成员不能自动取得派发权或成员候选目录。
    app.call(manager.request("GET", "me/team-tasks", json!({})))
        .await
        .unwrap()
        .assert_json_path("meta.total", 0);
    for path in ["team-tasks", "team-tasks/members"] {
        app.call(manager.request("GET", path, json!({})))
            .await
            .unwrap()
            .assert_status(403);
    }
    app.call(manager.request("GET", "assignable-roles", json!({})))
        .await
        .unwrap()
        .assert_json_path(
            "data",
            json!([{"id":2,"name":"分配员"},{"id":3,"name":"访客"}]),
        );
    for path in [
        "roles",
        "roles/1/users",
        "roles/4/users",
        "roles/4/candidates",
    ] {
        app.call(manager.request("GET", path, json!({})))
            .await
            .unwrap()
            .assert_status(403);
    }
    app.call(manager.request("PUT", "roles/4/users/3", json!({})))
        .await
        .unwrap()
        .assert_status(403);
    app.call(manager.request("PUT", "roles/3/users/3", json!({})))
        .await
        .unwrap()
        .assert_status(204);
    let member = Client::login(&mut app, "member@example.test").await;
    app.call(member.request("GET", "assignable-roles", json!({})))
        .await
        .unwrap()
        .assert_status(403);
    app.call(admin.request(
        "PUT",
        "roles/2",
        json!({"name":"分配员","abilities":["admin.access"]}),
    ))
    .await
    .unwrap()
    .assert_ok();
    app.call(manager.request("GET", "assignable-roles", json!({})))
        .await
        .unwrap()
        .assert_status(403);
}
