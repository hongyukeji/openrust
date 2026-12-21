use super::*;
const RESOURCE: &str = "blog-articles";
pub(super) fn check(client: &mut Session, peer: &mut Session, db: &Database) {
    let original = json!({"title":"Initial","content":"private-old-body","summary":null});
    let key = insert(client, RESOURCE, original.clone());
    let other = insert(
        peer,
        RESOURCE,
        json!({"title":"Other","content":"Other body"}),
    );
    let path = format!("{RESOURCE}/{key}");
    let details = format!("{path}?blocks=1");
    let action = format!("{path}/actions/restore");
    let history = format!("blog_article_revisions WHERE article_id={key}");
    let restore = |n, source| updated(&revision(key, n), json!({"source_revision":source}));
    client.call(
        "PATCH",
        &path,
        updated(
            &revision(key, 1),
            json!({"title":"Second","content":"next","summary":"new"}),
        ),
        200,
    );
    assert!(
        peer.envelope("GET", &path, Null, 200)
            .get("history")
            .is_none()
    );
    let detail = peer.envelope("GET", &details, Null, 200);
    let timeline = &detail["blocks"];
    let entries = &detail["history"];
    assert_eq!(entries.as_array().unwrap().len(), 2);
    for (i, (event, status)) in [
        ("admin.api.blog-articles.update", 200),
        ("admin.api.blog-articles.store", 201),
    ]
    .into_iter()
    .enumerate()
    {
        let row = &entries[i];
        assert_eq!(row["event"], event);
        assert_eq!(row["status"], status);
        fields(
            row,
            &["id", "event", "actor", "created_at", "status", "action"],
        );
    }
    let second = peer.envelope("GET", &format!("{RESOURCE}/{other}?blocks=1"), Null, 200);
    for id in ids(&second["history"]) {
        assert!(!ids(entries).contains(&id));
    }
    assert!(!entries.to_string().contains("private-old-body"));
    let audit = get(peer, "audit?event=admin.api.blog-articles.store");
    assert!(
        audit["items"]
            .as_array()
            .unwrap()
            .first()
            .unwrap()
            .get("targets")
            .is_none()
    );
    assert_eq!(timeline.as_array().unwrap().len(), 1);
    assert_eq!(timeline[0]["type"], "timeline");
    fields(&timeline[0], &["type", "title", "items"]);
    let items = timeline[0]["items"].as_array().unwrap();
    assert_eq!(items.len(), 2);
    for (item, label) in items.iter().zip(["#2", "#1"]) {
        assert_eq!(item.as_array().unwrap().len(), 2);
        assert!(!item[1].as_str().unwrap().is_empty());
        assert_eq!(item[0], label);
    }
    assert!(!timeline.to_string().contains("private-old-body"));
    peer.call("POST", &action, restore(1, 1), 409);
    peer.call("POST", &action, restore(2, 2), 422);
    peer.call(
        "POST",
        &action,
        updated(&restore(2, 1), json!({"author_id":2})),
        422,
    );
    assert_eq!(get(peer, &path)["revision"], 2);
    let role = one(db, "SELECT id FROM admin_roles WHERE name='administrator'");
    let withdraw = |ability: &str| {
        db.fixture_write(&format!(
            "DELETE FROM admin_role_permissions WHERE role_id={role} AND ability='{ability}'"
        ))
    };
    let grant = |ability: &str| {
        db.fixture_write(&format!(
            "INSERT INTO admin_role_permissions(role_id,ability) VALUES({role},'{ability}')"
        ))
    };
    withdraw("admin.audit.view");
    peer.call("GET", "audit", Null, 403);
    let activity = get(peer, "me/activity?module=blog-articles");
    let owned = activity["items"].as_array().unwrap();
    let actor = get(peer, "me")["id"].as_u64().unwrap().to_string();
    assert!(!owned.is_empty() && owned.iter().all(|v| v["actor"] == actor));
    let restricted = peer.envelope("GET", &details, Null, 200);
    assert!(restricted.get("history").is_none());
    assert_eq!(&restricted["blocks"], timeline);
    grant("admin.audit.view");
    for (ability, expected) in [
        ("blog.article.update", vec![]),
        ("blog.article.restore", vec!["move_category", "submit"]),
    ] {
        withdraw(ability);
        let schema = get(peer, "schemas/blog-articles");
        let names = schema["custom"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| i["name"].as_str().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(names, expected);
        peer.call("POST", &action, restore(2, 1), 403);
        grant(ability);
    }
    race(
        [client, peer],
        "POST",
        [&action; 2],
        [restore(2, 1), restore(2, 1)],
        200,
        &[409],
    );
    let restored = client.envelope("GET", &details, Null, 200);
    assert_eq!(
        restored["data"],
        updated(
            &original,
            json!({"id":key,"revision":3,"author":"Fixture","references":[],"tag_ids":[],"category_id":null,"cover_id":null,"attachment_ids":[]})
        )
    );
    assert_eq!(restored["blocks"][0]["items"][0][0], "#3 ← #1");
    assert_eq!(restored["history"].as_array().unwrap().len(), 3);
    assert_eq!(restored["history"][0]["action"], "restore");
    let count = || {
        one(db, &format!("SELECT COUNT(*) FROM {history}"))
            .parse::<usize>()
            .unwrap()
    };
    assert_eq!(count(), 3);
    db.fixture_write(&format!("DELETE FROM {history} AND revision=1"));
    peer.call("POST", &action, restore(3, 1), 404);
    assert_eq!(get(client, &path)["revision"], 3);
    client.call("POST", &action, restore(3, 2), 200);
    assert_eq!(get(client, &path)["summary"], "new");
    for n in 4..23 {
        peer.call(
            "PATCH",
            &path,
            updated(&revision(key, n), json!({"title":format!("Edit {n}")})),
            200,
        );
    }
    let snapshot = client.envelope("GET", &details, Null, 200);
    let recent = ids(&snapshot["history"]);
    assert_eq!(recent.len(), 20);
    assert!(recent.windows(2).all(|pair| pair[0] > pair[1]));
    let labels = snapshot["blocks"][0]["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r[0].as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(
        labels,
        (5..=23)
            .rev()
            .map(|n| format!("#{n}"))
            .chain(["#4 ← #2".to_owned()])
            .collect::<Vec<_>>()
    );
    assert_eq!(count(), 22);
    peer.call("POST", &action, restore(23, 2), 200);
    assert_eq!(get(client, &path)["title"], "Second");
    peer.call("DELETE", &path, revision(key, 24), 200);
    assert!(count() >= 23);
    peer.call("DELETE", &format!("{path}/force"), revision(key, 25), 200);
    assert_eq!(count(), 0);
    assert_eq!(
        one(
            db,
            &format!("SELECT COUNT(*) FROM blog_article_revisions WHERE article_id={other}")
        ),
        "1"
    );
    client.call(
        "DELETE",
        &format!("{RESOURCE}/{other}"),
        revision(other, 1),
        200,
    );
}
