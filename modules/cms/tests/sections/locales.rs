use super::*;

async fn detail(app: &mut TestApp, id: i64) -> Value {
    let response = app.get(&format!("/api/v1/cms/entries/{id}")).await.unwrap();
    response.assert_ok();
    let data = response.json()["data"].clone();
    for key in [
        "editor_id",
        "owner_id",
        "translation_of",
        "snapshot",
        "attributes",
    ] {
        assert!(data.get(key).is_none(), "{key}");
    }
    data
}

async fn modify_review(
    app: &mut TestApp,
    user: &Client,
    key: i64,
    action: &str,
    revision: i64,
    status: u16,
) {
    let mut values = json!({"versions":{key.to_string():revision}});
    if action == "schedule" {
        values["publish_at"] = json!("2099-01-01T00:00:00Z");
    }
    app.call(user.request(
        "POST",
        &format!("cms-reviews/{key}/actions/{action}"),
        values,
    ))
    .await
    .unwrap()
    .assert_status(status);
}

#[tokio::test]
async fn languages_share_only_their_approved_alternatives() {
    let (mut app, author, reviewer) = Box::pin(translation_site::<true, true>()).await;
    let model = create(
        &mut app,
        &author,
        "cms-models",
        json!({"title":"Press","handle":"press"}),
    )
    .await;
    let draft = |locale: &str, slug: &str, title: &str| json!({"model_id":model,"content_locale":locale,"url_slug":slug,"title":title,"content":format!("{title} body")});
    let en = create(
        &mut app,
        &author,
        "cms-entries",
        draft("en", "update", "Press"),
    )
    .await;
    let translated = |source: i64, locale: &str, slug: &str, title: &str| {
        let mut item = draft(locale, slug, title);
        item["translation_of"] = json!(source);
        item
    };
    for lang in ["en", "xx", "zh", "en-GB", ""] {
        app.call(author.request(
            "POST",
            "cms-entries",
            translated(en, lang, "invalid", "test"),
        ))
        .await
        .unwrap()
        .assert_status(422);
    }
    let cn = create(
        &mut app,
        &author,
        "cms-entries",
        translated(en, "zh-Hans", "cn", "简体新闻"),
    )
    .await;
    let tw = create(
        &mut app,
        &author,
        "cms-entries",
        translated(en, "zh-Hant", "tw", "繁體新聞"),
    )
    .await;
    for source in [en, tw] {
        app.call(author.request(
            "POST",
            "cms-entries",
            translated(source, "zh-Hans", "duplicate", "duplicate"),
        ))
        .await
        .unwrap()
        .assert_status(422);
    }
    let other = create(
        &mut app,
        &reviewer,
        "cms-models",
        json!({"title":"Other","handle":"other"}),
    )
    .await;
    let mut foreign = translated(en, "zh-Hant", "foreign", "foreign");
    foreign["model_id"] = json!(other);
    app.call(reviewer.request("POST", "cms-entries", foreign))
        .await
        .unwrap()
        .assert_status(422);
    let path = format!("cms-entries/{cn}");
    app.call(author.request(
        "PATCH",
        &path,
        json!({"versions":{cn.to_string():1},"content_locale":"en"}),
    ))
    .await
    .unwrap()
    .assert_status(422);
    app.call(reviewer.request(
        "PATCH",
        &path,
        json!({"versions":{cn.to_string():1},"title":"foreign"}),
    ))
    .await
    .unwrap()
    .assert_status(404);
    let original = publish(&mut app, &author, &reviewer, en).await;
    app.get("/cms/update")
        .await
        .unwrap()
        .assert_ok()
        .assert_dont_see_html("/cms/cn")
        .assert_dont_see_html("/cms/tw");
    app.get("/cms/cn").await.unwrap().assert_status(404);
    assert_eq!(
        detail(&mut app, en).await["translations"],
        json!([{"id":en,"locale":"en"}])
    );
    publish(&mut app, &author, &reviewer, cn).await;
    let tw_path = format!("cms-entries/{tw}");
    app.call(author.request(
        "POST",
        &format!("{tw_path}/actions/submit"),
        json!({"versions":{tw.to_string():1}}),
    ))
    .await
    .unwrap()
    .assert_ok();
    let key = app
        .call(reviewer.request("GET", "cms-reviews?filter[review_state]=pending", json!({})))
        .await
        .unwrap()
        .json()["data"][0]["id"]
        .as_i64()
        .unwrap();
    modify_review(&mut app, &reviewer, key, "schedule", 1, 200).await;
    modify_review(&mut app, &reviewer, key, "publish", 2, 409).await;
    assert_eq!(
        detail(&mut app, en).await["translations"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    app.get("/cms/tw").await.unwrap().assert_status(404);
    modify_review(&mut app, &reviewer, key, "cancel", 2, 200).await;
    let now = app
        .freeze_time()
        .await
        .unwrap()
        .as_date_time()
        .timestamp()
        .as_second();
    let at = openrust::time::Timestamp::from_second(now + 60).unwrap();
    app.call(reviewer.request(
        "POST",
        &format!("cms-reviews/{key}/actions/schedule"),
        json!({"versions":{key.to_string():3},"publish_at":at.to_string()}),
    ))
    .await
    .unwrap()
    .assert_ok();
    app.artisan(["schedule:run"]).await.assert_successful();
    app.get("/cms/tw").await.unwrap().assert_status(404);
    app.travel(61).seconds().await.unwrap();
    app.artisan(["schedule:run"]).await.assert_successful();
    app.artisan(["schedule:run"]).await.assert_successful();
    app.get("/cms/tw").await.unwrap().assert_ok();
    for (id, slug, language, title) in [
        (en, "update", "en", "Press"),
        (cn, "cn", "zh-Hans", "简体新闻"),
        (tw, "tw", "zh-Hant", "繁體新聞"),
    ] {
        let web = app.get(&format!("/cms/{slug}")).await.unwrap();
        web.assert_ok()
            .assert_see_html(title)
            .assert_see_html(&format!("<html lang=\"{language}\">"));
        for suffix in ["update", "cn", "tw"] {
            web.assert_see_html(&format!("http://localhost/cms/{suffix}"));
        }
        let data = detail(&mut app, id).await;
        assert_eq!(data["title"], title);
        assert_eq!(data["locale"], language);
        assert_eq!(data["revision"], 2);
        assert_eq!(data["translations"].as_array().unwrap().len(), 3);
    }
    app.call(author.request(
        "PATCH",
        &path,
        json!({"versions":{cn.to_string():2},"title":"改稿"}),
    ))
    .await
    .unwrap()
    .assert_ok();
    assert_eq!(detail(&mut app, cn).await["title"], "简体新闻");
    app.call(author.request(
        "POST",
        &format!("{path}/actions/restore"),
        json!({"source_revision":1,"versions":{cn.to_string():3}}),
    ))
    .await
    .unwrap()
    .assert_ok();
    publish_revision(&mut app, &author, &reviewer, cn, 4).await;
    assert_eq!(detail(&mut app, cn).await["revision"], 5);
    assert_eq!(detail(&mut app, tw).await["revision"], 2);
    modify_review(&mut app, &reviewer, original, "withdraw", 2, 200).await;
    app.get("/cms/update").await.unwrap().assert_status(404);
    app.get(&format!("/api/v1/cms/entries/{en}"))
        .await
        .unwrap()
        .assert_status(404);
    app.get("/cms/cn")
        .await
        .unwrap()
        .assert_ok()
        .assert_dont_see_html("/cms/update")
        .assert_see_html("http://localhost/cms/tw");
    assert_eq!(
        detail(&mut app, tw).await["translations"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    app.get("/cms/sitemap.xml")
        .await
        .unwrap()
        .assert_ok()
        .assert_see_html("/cms/cn")
        .assert_see_html("/cms/tw")
        .assert_dont_see_html("/cms/update");
}
