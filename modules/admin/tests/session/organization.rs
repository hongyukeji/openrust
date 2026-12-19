use super::*;

#[tokio::test]
async fn department_scope_follows_live_memberships() {
    let mut app = application().await;
    let admin = Client::login(&mut app, "admin@example.test").await;
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    for sql in [
        "INSERT INTO users(id,email,password) SELECT 2,'reader@example.test',password FROM users WHERE id=1",
        "INSERT INTO users(id,email,password) SELECT 3,'writer@example.test',password FROM users WHERE id=1",
        "CREATE TABLE reports(id INTEGER PRIMARY KEY,owner_id INTEGER)",
        "INSERT INTO reports VALUES (1,3),(2,2)",
    ] {
        db.statement(sql, &[]).await.unwrap();
    }
    app.call(admin.request("POST","roles",json!({"name":"读者","abilities":["admin.access","report.view_any","report.view","report.delete"]}))).await.unwrap().assert_status(201);
    app.call(admin.request("PUT", "roles/2/users/2", json!({})))
        .await
        .unwrap()
        .assert_status(204);
    let reader = Client::login(&mut app, "reader@example.test").await;
    app.call(reader.request("GET", "organization", json!({})))
        .await
        .unwrap()
        .assert_status(403);
    app.call(reader.request("GET", "reports", json!({})))
        .await
        .unwrap()
        .assert_json_path("meta.total", 0);
    for (kind, name) in [
        ("departments", "编辑部"),
        ("departments", "市场部"),
        ("positions", "编辑"),
        ("positions", "审核"),
    ] {
        app.call(admin.request(
            "POST",
            &format!("organization/{kind}"),
            json!({"name":name}),
        ))
        .await
        .unwrap()
        .assert_status(201);
    }
    // 不同分支的同名部门按主键隔离。调岗后旧链接必须立即失效。
    for parent in [1, 2] {
        app.call(admin.request(
            "POST",
            "organization/departments",
            json!({"name":"支持组", "parent_id":parent}),
        ))
        .await
        .unwrap()
        .assert_status(201);
    }
    for (member, status) in [
        ("1/3/1", 403),
        ("99/3/1", 404),
        ("2/3/1", 204),
        ("2/3/1", 204),
        ("3/3/1", 204),
        ("3/3/2", 204),
    ] {
        app.call(admin.request("PUT", &format!("organization/members/{member}"), json!({})))
            .await
            .unwrap()
            .assert_status(status);
    }
    app.call(admin.request("DELETE", "organization/departments/3", json!({})))
        .await
        .unwrap()
        .assert_status(409);
    app.call(reader.request("GET", "reports", json!({})))
        .await
        .unwrap()
        .assert_json_path("meta.total", 2);
    app.call(reader.request("GET", "reports/1", json!({})))
        .await
        .unwrap()
        .assert_ok();
    for (method, assignment) in [("DELETE", "2/3/1"), ("PUT", "2/4/1")] {
        app.call(admin.request(
            method,
            &format!("organization/members/{assignment}"),
            json!({}),
        ))
        .await
        .unwrap()
        .assert_status(204);
    }
    app.call(reader.request("GET", "reports", json!({})))
        .await
        .unwrap()
        .assert_json_path("data", json!([{"id":2}]));
    for method in ["GET", "DELETE"] {
        app.call(reader.request(method, "reports/1", json!({})))
            .await
            .unwrap()
            .assert_status(404);
    }
}
