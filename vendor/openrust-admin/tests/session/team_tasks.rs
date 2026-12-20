use super::*;

async fn call(
    app: &mut TestApp,
    user: &Client,
    method: &str,
    path: &str,
    data: serde_json::Value,
    status: u16,
) -> serde_json::Value {
    let response = app.call(user.request(method, path, data)).await.unwrap();
    response.assert_status(status);
    if status == 204 || status >= 400 {
        return serde_json::Value::Null;
    }
    response.json()
}

#[tokio::test]
async fn team_tasks_enforce_live_scope_revision_and_private_ownership() {
    let mut app = application().await;
    let root = Client::login(&mut app, "admin@example.test").await;
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    for id in 2..=5 {
        db.statement(&format!("INSERT INTO users(id,name,email,password) SELECT {id},'Member{id}','m{id}@example.test',password FROM users WHERE id=1"),&[]).await.unwrap();
    }
    for (user, name, grants) in [
        (2, "主管", json!(["admin.access", "admin.tasks.dispatch"])),
        (
            3,
            "作者",
            json!(["admin.access", "todo.view_any", "todo.view", "todo.create"]),
        ),
    ] {
        call(
            &mut app,
            &root,
            "POST",
            "roles",
            json!({"name":name,"abilities":grants}),
            201,
        )
        .await;
        call(
            &mut app,
            &root,
            "PUT",
            &format!("roles/{user}/users/{user}"),
            json!({}),
            204,
        )
        .await;
    }
    for id in [4, 5] {
        call(
            &mut app,
            &root,
            "PUT",
            &format!("roles/3/users/{id}"),
            json!({}),
            204,
        )
        .await;
    }
    for (kind, name) in [
        ("departments", "编辑部"),
        ("departments", "财务"),
        ("positions", "编辑"),
    ] {
        call(
            &mut app,
            &root,
            "POST",
            &format!("organization/{kind}"),
            json!({"name":name}),
            201,
        )
        .await;
    }
    for member in ["2/1/1", "3/1/1", "4/1/1", "5/2/1"] {
        call(
            &mut app,
            &root,
            "PUT",
            &format!("organization/members/{member}"),
            json!({}),
            204,
        )
        .await;
    }
    let lead = Client::login(&mut app, "m2@example.test").await;
    let first = Client::login(&mut app, "m3@example.test").await;
    let next = Client::login(&mut app, "m4@example.test").await;
    let outsider = Client::login(&mut app, "m5@example.test").await;
    let private =
        json!({"title":"个人记录","content":"私人内容","priority":"normal","status":"pending"});
    call(&mut app, &first, "POST", "todos", private, 201).await;
    call(&mut app, &lead, "GET", "todos/1", json!({}), 403).await;
    call(&mut app, &root, "GET", "todos/1", json!({}), 404).await;
    let eligible = call(
        &mut app,
        &lead,
        "GET",
        "team-tasks/members?page=1&name=",
        json!({}),
        200,
    )
    .await;
    let filtered = call(
        &mut app,
        &lead,
        "GET",
        "team-tasks/members?page=1&name=Member4",
        json!({}),
        200,
    )
    .await;
    assert_eq!(filtered["meta"]["total"], 1);
    assert_eq!(filtered["data"][0]["id"], 4);
    assert_eq!(eligible["meta"]["total"], 2);
    let task = |user| json!({"title":"博客审核","content":"审核待发布文章","assignee_id":user,"due_at":openrust::time::Timestamp::now().as_second()+600,"priority":"urgent"});
    call(&mut app, &first, "POST", "team-tasks", task(4), 403).await;
    for id in [2, 5, 99] {
        call(&mut app, &lead, "POST", "team-tasks", task(id), 403).await;
    }
    call(&mut app, &lead, "POST", "team-tasks", task(3), 201).await;
    let sent = call(
        &mut app,
        &lead,
        "GET",
        "team-tasks?assignee_id=3",
        json!({}),
        200,
    )
    .await;
    assert_eq!(sent["meta"]["total"], 1);
    assert_eq!(sent["data"][0]["title"], "博客审核");
    assert!(!sent.to_string().contains("私人"));
    for other in [&next, &outsider, &root] {
        assert_eq!(
            call(&mut app, other, "GET", "me/team-tasks", json!({}), 200).await["meta"]["total"],
            0
        );
    }
    let update = |rev| json!({"action":"complete","revision":rev,"result":"审核通过"});
    call(&mut app, &lead, "PATCH", "team-tasks/1", update(1), 403).await;
    call(
        &mut app,
        &lead,
        "PATCH",
        "team-tasks/1",
        json!({"action":"remind","revision":1}),
        204,
    )
    .await;
    let inbox = call(&mut app, &first, "GET", "notifications", json!({}), 200).await;
    assert_eq!(inbox["meta"]["total"], 2);
    assert!(!inbox.to_string().contains("博客审核"));
    let waiting = call(
        &mut app,
        &first,
        "GET",
        "me/team-tasks?issuer_id=2",
        json!({}),
        200,
    )
    .await;
    assert!(waiting["data"][0]["reminded_at"].as_i64().unwrap() > 0);
    call(&mut app, &first, "PATCH", "me/team-tasks/1", update(1), 409).await;
    call(
        &mut app,
        &lead,
        "PATCH",
        "team-tasks/1",
        json!({"action":"reassign","revision":2,"assignee_id":5}),
        403,
    )
    .await;
    call(
        &mut app,
        &lead,
        "PATCH",
        "team-tasks/1",
        json!({"action":"reassign","revision":2,"assignee_id":4}),
        204,
    )
    .await;
    assert_eq!(
        call(&mut app, &first, "GET", "me/team-tasks", json!({}), 200).await["meta"]["total"],
        0
    );
    call(&mut app, &first, "PATCH", "me/team-tasks/1", update(3), 404).await;
    let received = call(&mut app, &next, "GET", "me/team-tasks", json!({}), 200).await;
    assert_eq!(received["data"][0]["reminded_at"], 0);
    call(&mut app, &next, "PATCH", "me/team-tasks/1", update(3), 204).await;
    call(
        &mut app,
        &lead,
        "PATCH",
        "team-tasks/1",
        json!({"action":"revoke","revision":4}),
        409,
    )
    .await;
    let done = call(
        &mut app,
        &lead,
        "GET",
        "team-tasks?status=done",
        json!({}),
        200,
    )
    .await;
    assert_eq!(done["data"][0]["result"], "审核通过");
    call(&mut app, &lead, "POST", "team-tasks", task(3), 201).await;
    db.statement("UPDATE admin_team_tasks SET due_at=1 WHERE id=2", &[])
        .await
        .unwrap();
    let due = call(
        &mut app,
        &first,
        "GET",
        "me/team-tasks?status=overdue",
        json!({}),
        200,
    )
    .await;
    assert_eq!(due["data"][0]["overdue"], true);
    call(
        &mut app,
        &lead,
        "PATCH",
        "team-tasks/2",
        json!({"action":"revoke","revision":1}),
        204,
    )
    .await;
    call(&mut app, &first, "PATCH", "me/team-tasks/2", update(2), 409).await;
    call(&mut app, &lead, "POST", "team-tasks", task(4), 201).await;
    call(
        &mut app,
        &root,
        "DELETE",
        "organization/members/4/1/1",
        json!({}),
        204,
    )
    .await;
    assert_eq!(
        call(&mut app, &next, "GET", "me/team-tasks", json!({}), 200).await["meta"]["total"],
        0
    );
    call(&mut app, &next, "PATCH", "me/team-tasks/3", update(1), 404).await;
    assert_eq!(
        call(&mut app, &first, "GET", "todos/1", json!({}), 200).await["data"]["content"],
        "私人内容"
    );
}
