use super::*;

async fn form(app: &mut TestApp, author: &Client, kind: &str) -> (i64, i64) {
    let model=create(app,author,"cms-models",json!({"title":"Feedback","handle":"feedback","attributes":[
        {"handle":"note","label":"Feedback text","kind":"text","is_required":true,"max_length":50},
        {"handle":"source","label":"Source","kind":"text","required_with":"rank"},
        {"handle":"rank","label":"Rank","kind":"integer"}
    ]})).await;
    let id = create(
        app,
        author,
        "cms-forms",
        json!({"title":"Talk to us","kind":kind,"visible":true,"model_id":model}),
    )
    .await;
    (model, id)
}

fn send(id: i64, guest: &Client, body: Value) -> http::Request<Body> {
    http::Request::post(format!("/cms/forms/{id}"))
        .header("accept", "application/json")
        .header("content-type", "application/json")
        .header("cookie", &guest.cookie)
        .header("x-csrf-token", &guest.token)
        .body(Body::from(body.to_string()))
        .unwrap()
}

fn payload(revision: i64, answers: Value) -> Value {
    json!({"revision":revision,"answers":answers,"token":openrust::str::uuid7().to_string()})
}

#[tokio::test]
async fn published_definition_and_inbox_follow_separate_revisions() {
    let (mut app, author, other) = Box::pin(translation_site::<true, true>()).await;
    let (model, id) = form(&mut app, &author, "custom").await;
    let guest = Client::from(&app.get("/api/admin/v1/session").await.unwrap());
    let url = format!("/cms/forms/{id}");
    let r = app.get(&url).await.unwrap();
    r.assert_ok()
        .assert_see_html("Feedback text")
        .assert_header("cache-control", "no-store, private");
    for bad in [
        json!({"unexpected":"a","note":"test"}),
        json!({"rank":"4","note":"test"}),
        json!({"rank":"abc","source":"a","note":"test"}),
        json!({"source":"a"}),
        json!({"note":"a".repeat(51)}),
        json!({"note":[1]}),
    ] {
        app.call(send(id, &guest, payload(1, bad)))
            .await
            .unwrap()
            .assert_status(422);
    }
    let m = format!("cms-models/{model}");
    let mut fields = app
        .call(author.request("GET", &m, json!({})))
        .await
        .unwrap()
        .json()["data"]["attributes"]
        .clone();
    fields[0]["label"] = json!("New label");
    fields
        .as_array_mut()
        .unwrap()
        .push(json!({"handle":"contact","label":"Name","kind":"text","is_required":true}));
    app.call(author.request(
        "PATCH",
        &m,
        json!({"attributes":fields,"versions":{model.to_string():1}}),
    ))
    .await
    .unwrap()
    .assert_ok();
    app.get(&url)
        .await
        .unwrap()
        .assert_ok()
        .assert_see_html("Feedback text")
        .assert_dont_see_html("New label");
    let good = payload(1, json!({"note":"keep private","rank":"5","source":"x"}));
    app.call(send(id, &guest, good.clone()))
        .await
        .unwrap()
        .assert_status(201)
        .assert_dont_see_html("keep private");
    let path = format!("cms-forms/{id}");
    app.call(author.request(
        "PATCH",
        &path,
        json!({"title":"Updated","versions":{id.to_string():1}}),
    ))
    .await
    .unwrap()
    .assert_ok();
    app.get(&url)
        .await
        .unwrap()
        .assert_ok()
        .assert_see_html("New label");
    app.call(send(id, &guest, payload(1, json!({"note":"stale"}))))
        .await
        .unwrap()
        .assert_status(409);
    app.call(send(id, &guest, payload(2, json!({"note":"no name"}))))
        .await
        .unwrap()
        .assert_status(422);
    let saved = app
        .call(author.request("GET", "cms-submissions", json!({})))
        .await
        .unwrap();
    saved.assert_ok().assert_dont_see_html("keep private");
    let rows = saved.json()["data"].clone();
    assert_eq!(rows.as_array().unwrap().len(), 1);
    assert_eq!(rows[0]["form_revision"], 1);
    let detail = format!("cms-submissions/{}?blocks=1", rows[0]["id"]);
    app.call(other.request("GET", &detail, json!({})))
        .await
        .unwrap()
        .assert_status(404);
    app.call(guest.request("GET", &detail, json!({})))
        .await
        .unwrap()
        .assert_status(401);
    let response = app
        .call(author.request("GET", &detail, json!({})))
        .await
        .unwrap();
    response
        .assert_ok()
        .assert_see_html("Feedback text")
        .assert_see_html("keep private")
        .assert_dont_see_html("New label");
    app.call(author.request(
        "PATCH",
        &path,
        json!({"visible":false,"versions":{id.to_string():2}}),
    ))
    .await
    .unwrap()
    .assert_ok();
    app.get(&url).await.unwrap().assert_status(404);
    app.call(send(id, &guest, good))
        .await
        .unwrap()
        .assert_status(404);
}

#[tokio::test]
async fn message_replay_and_rate_limit_preserve_one_receipt() {
    let (mut app, author, _) = Box::pin(translation_site::<true, true>()).await;
    let (_, id) = form(&mut app, &author, "message").await;
    let guest = Client::from(&app.get("/api/admin/v1/session").await.unwrap());
    let good = payload(1, json!({"note":"One message"}));
    app.call(send(id, &guest, good.clone()))
        .await
        .unwrap()
        .assert_status(201);
    for _ in 1..10 {
        app.call(send(id, &guest, good.clone()))
            .await
            .unwrap()
            .assert_status(409);
    }
    app.call(send(id, &guest, payload(1, json!({"note":"Another"}))))
        .await
        .unwrap()
        .assert_status(429);
    let saved = app
        .call(author.request("GET", "cms-submissions", json!({})))
        .await
        .unwrap();
    saved.assert_ok();
    assert_eq!(saved.json()["data"].as_array().unwrap().len(), 1);
}

#[tokio::test]
#[ignore = "需要 Chromium 和 ADMIN_PLAYWRIGHT_MODULE"]
async fn browser_submits_the_public_form() {
    let (mut app, author, _) = Box::pin(translation_site::<true, true>()).await;
    let (_, id) = form(&mut app, &author, "message").await;
    let (addr, server) = fixture::listen(&app).await;
    let status = tokio::task::spawn_blocking(move || {
        std::process::Command::new("node")
            .arg("../../tests/admin/cms_forms.mjs")
            .arg(addr.port().to_string())
            .arg(id.to_string())
            .status()
            .unwrap()
    })
    .await
    .unwrap();
    server.abort();
    assert!(status.success());
    let list = app
        .call(author.request("GET", "cms-submissions", json!({})))
        .await
        .unwrap()
        .json();
    let rows = list["data"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    for row in rows {
        let path = format!("cms-submissions/{}?blocks=1", row["id"]);
        app.call(author.request("GET", &path, json!({})))
            .await
            .unwrap()
            .assert_ok()
            .assert_see_html("Browser message");
    }
}

#[tokio::test]
async fn last_place_is_serialized_and_deadline_is_exclusive() {
    let (mut app, author, _) = Box::pin(translation_site::<true, true>()).await;
    let (model, _) = form(&mut app, &author, "message").await;
    let now = app.freeze_second().await.unwrap();
    let deadline =
        openrust::time::Timestamp::from_second(now.as_date_time().timestamp().as_second() + 60)
            .unwrap()
            .to_string();
    let draft = json!({"title":"Event","kind":"signup","visible":true,"model_id":model,"deadline":deadline,"capacity":1});
    let mut bad = draft.clone();
    bad["capacity"] = json!(0);
    app.call(author.request("POST", "cms-forms", bad))
        .await
        .unwrap()
        .assert_status(422);
    let id = create(&mut app, &author, "cms-forms", draft).await;
    let db = if fixture::connection().is_none() {
        Some(app.root().join("cms.sqlite"))
    } else {
        None
    };
    let mut other = Box::pin(site_on::<true, true, true>(vec![Box::new(
        extensions::PublicApi(db),
    )]))
    .await;
    other.travel_to(now);
    let first = Client::from(&app.get("/api/admin/v1/session").await.unwrap());
    let second = Client::from(&other.get("/api/admin/v1/session").await.unwrap());
    let url = format!("/cms/forms/{id}");
    other
        .get(&url)
        .await
        .unwrap()
        .assert_ok()
        .assert_see_html("Places left 1")
        .assert_see_html(&deadline);
    let (a, b) = tokio::join!(
        app.call(send(id, &first, payload(1, json!({"note":"First"})))),
        other.call(send(id, &second, payload(1, json!({"note":"Second"}))))
    );
    let mut results = [a.unwrap().status().as_u16(), b.unwrap().status().as_u16()];
    results.sort();
    assert_eq!(results, [201, 409]);
    other.get(&url).await.unwrap().assert_status(410);
    let path = format!("cms-forms/{id}");
    app.call(author.request(
        "PATCH",
        &path,
        json!({"capacity":2,"versions":{id.to_string():1}}),
    ))
    .await
    .unwrap()
    .assert_ok();
    other
        .get(&url)
        .await
        .unwrap()
        .assert_ok()
        .assert_see_html("Places left 1");
    other.travel(60).seconds().await.unwrap();
    other.get(&url).await.unwrap().assert_status(410);
    other
        .call(send(id, &second, payload(2, json!({"note":"Late"}))))
        .await
        .unwrap()
        .assert_status(409);
    let saved = app
        .call(author.request("GET", "cms-submissions", json!({})))
        .await
        .unwrap();
    saved.assert_ok();
    assert_eq!(saved.json()["data"].as_array().unwrap().len(), 1);
    assert_eq!(saved.json()["data"][0]["kind"], "signup");
}

#[tokio::test]
async fn inquiries_bind_products_and_retry_assignment_without_losing_private_answers() {
    let (mut app, author, agent) = Box::pin(translation_site::<true, true>()).await;
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    let (model, _) = form(&mut app, &author, "message").await;
    db.statement("INSERT INTO admin_media(id,user_id,name,path,mime,bytes) VALUES (1,1,'guide.png','one.png','image/png',20)",&[]).await.unwrap();
    let catalog=create(&mut app,&author,"cms-models",json!({"title":"Catalog","handle":"catalog","attributes":[{"handle":"public_spec_size","label":"Size","kind":"text"}]})).await;
    let product=create(&mut app,&author,"cms-entries",json!({"title":"Chair","model_id":catalog,"page_layout":"product","content":"New chair","gallery_ids":[1],"attributes":[{"handle":"public_spec_size","field_value":"small"}]})).await;
    let draft = json!({"title":"Ask","kind":"inquiry","product_id":product,"visible":true,"model_id":model});
    app.call(author.request("POST", "cms-forms", draft.clone()))
        .await
        .unwrap()
        .assert_status(422);
    let review = publish(&mut app, &author, &agent, product).await;
    let id = create(&mut app, &author, "cms-forms", draft).await;
    let guest = Client::from(&app.get("/api/admin/v1/session").await.unwrap());
    let url = format!("/cms/forms/{id}");
    app.get(&url)
        .await
        .unwrap()
        .assert_ok()
        .assert_see_html("Chair");
    let body = |source: i64| {
        let mut v = payload(1, json!({"note":"confidential inquiry"}));
        v["product_id"] = json!(source);
        v
    };
    app.call(send(id, &guest, body(product + 1)))
        .await
        .unwrap()
        .assert_status(422);
    app.call(send(id, &guest, body(product)))
        .await
        .unwrap()
        .assert_status(201);
    let list = app
        .call(author.request("GET", "cms-submissions", json!({})))
        .await
        .unwrap()
        .json();
    let receipt = list["data"][0]["id"].as_i64().unwrap();
    assert_eq!(list["data"][0]["product_id"], product);
    let detail = format!("cms-submissions/{receipt}?blocks=1");
    let assign = || {
        author.request(
            "POST",
            &format!("cms-submissions/{receipt}/actions/assign"),
            json!({"versions":{receipt.to_string():1},"assignee_id":2}),
        )
    };
    app.call(agent.request("GET", &detail, json!({})))
        .await
        .unwrap()
        .assert_status(404);
    app.call(assign()).await.unwrap().assert_status(403);
    db.statement(
        "INSERT INTO admin_assignments(user_id,department_id,position_id) VALUES(1,10,1),(2,10,1)",
        &[],
    )
    .await
    .unwrap();
    // 仅在独占临时库模拟站内信写失败。恢复表后，同一版本仍可分派。
    db.statement(
        "ALTER TABLE notifications RENAME TO held_notifications",
        &[],
    )
    .await
    .unwrap();
    app.call(assign()).await.unwrap().assert_status(500);
    db.statement(
        "ALTER TABLE held_notifications RENAME TO notifications",
        &[],
    )
    .await
    .unwrap();
    app.call(agent.request("GET", &detail, json!({})))
        .await
        .unwrap()
        .assert_status(404);
    app.call(author.request("GET", &detail, json!({})))
        .await
        .unwrap()
        .assert_ok()
        .assert_see_html("confidential inquiry");
    app.call(assign()).await.unwrap().assert_ok();
    app.call(assign()).await.unwrap().assert_status(409);
    app.call(agent.request("GET", &detail, json!({})))
        .await
        .unwrap()
        .assert_ok()
        .assert_see_html("confidential inquiry");
    let inbox = app
        .call(agent.request("GET", "notifications", json!({})))
        .await
        .unwrap();
    inbox
        .assert_ok()
        .assert_dont_see_html("confidential inquiry");
    assert_eq!(inbox.text().matches("cms.inquiry").count(), 1);
    db.statement("DELETE FROM admin_assignments WHERE user_id=2", &[])
        .await
        .unwrap();
    app.call(agent.request("GET", &detail, json!({})))
        .await
        .unwrap()
        .assert_status(404);
    app.call(agent.request(
        "POST",
        &format!("cms-reviews/{review}/actions/withdraw"),
        json!({"versions":{review.to_string():2}}),
    ))
    .await
    .unwrap()
    .assert_ok();
    app.get(&url).await.unwrap().assert_status(404);
    app.call(send(id, &guest, body(product)))
        .await
        .unwrap()
        .assert_status(409);
    assert_eq!(db.table("cms_submissions").count().await.unwrap(), 1);
}
