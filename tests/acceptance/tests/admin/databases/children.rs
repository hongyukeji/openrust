use super::*;
const RESOURCE: &str = "blog-articles";
fn rows(client: &mut Session, path: &str) -> Vec<Value> {
    serde_json::from_value(get(client, path)["references"].take()).unwrap()
}
pub(super) fn limits(client: &mut Session, peer: &mut Session, db: &Database) {
    let book = json!({"title":"Imported","kind":"book"});
    let key = insert(
        client,
        RESOURCE,
        json!({"title":"Limit","content":"Parent","references":[book]}),
    );
    let path = format!("{RESOURCE}/{key}");
    let extra = (1..=20)
        .map(|n| format!("({key},{n},'Imported {n}','book')"))
        .collect::<Vec<_>>()
        .join(",");
    db.fixture_write(&format!(
        "INSERT INTO blog_references(article_id,position,title,kind) VALUES {extra}"
    ));
    peer.call("GET", &path, Null, 409);
    let changes = |n, refs: Value| updated(&revision(key, n), json!({"references":refs}));
    for refs in [json!([]), json!([book])] {
        peer.call(
            "PATCH",
            &path,
            updated(&changes(1, refs), json!({"title":"Lost"})),
            409,
        );
        assert_eq!(
            one(
                db,
                &format!("SELECT COUNT(*) FROM blog_references WHERE article_id={key}")
            ),
            "21"
        );
        assert_eq!(
            one(
                db,
                &format!("SELECT revision FROM blog_articles WHERE id={key}")
            ),
            "1"
        );
        assert_eq!(
            one(
                db,
                &format!("SELECT COUNT(*) FROM blog_article_revisions WHERE article_id={key}")
            ),
            "1"
        );
    }
    db.fixture_write(&format!(
        "DELETE FROM blog_references WHERE article_id={key} AND position>=3"
    ));
    db.fixture_write(&format!(
        "UPDATE blog_references SET position=4 WHERE article_id={key} AND position=2"
    ));
    db.fixture_schema(
        "CREATE UNIQUE INDEX admin_test_position ON blog_references(article_id,position)",
    );
    let [first, second, third]: [Value; 3] = rows(client, &path).try_into().unwrap();
    let order = [second.clone(), first, third, book.clone()];
    peer.call("PATCH", &path, changes(1, json!(order)), 200);
    let saved = rows(client, &path);
    assert_eq!(saved.len(), 4);
    assert_eq!(saved[..3], order[..3]);
    assert_eq!(
        db.column(&format!(
            "SELECT position FROM blog_references WHERE article_id={key} ORDER BY position"
        )),
        ["0", "1", "2", "3"]
    );
    peer.call(
        "PATCH",
        &path,
        changes(2, json!([book, saved[3], second])),
        200,
    );
    let next = rows(client, &path);
    assert_eq!(next[1..], [saved[3].clone(), second]);
    assert!(saved.iter().all(|r| r["id"] != next[0]["id"]));
    client.call("DELETE", &path, revision(key, 3), 200);
    client.call("DELETE", &format!("{path}/force"), revision(key, 4), 200);
}
pub(super) fn check(client: &mut Session, peer: &mut Session, db: &Database) {
    let book = json!({"title":"First","kind":"book"});
    let web = json!({"title":"Second","kind":"web","url":"https://example.test/reference"});
    let body = json!({"title":"Original","content":"Parent content","references":[book,web]});
    let total = || one(db, "SELECT COUNT(*) FROM blog_articles");
    let count = total();
    let mut invalid = |items: Value| {
        client.envelope(
            "POST",
            RESOURCE,
            updated(&body, json!({"references":items})),
            422,
        )
    };
    assert!(
        invalid(json!([book,{"title":"Missing","kind":"web"}]))["errors"]
            .get("references.1.url")
            .is_some()
    );
    assert!(
        invalid(json!([updated(&book, json!({"url":web["url"]}))]))["errors"]
            .get("references.0.url")
            .is_some()
    );
    for url in [
        "//example.test/",
        "javascript:alert(1)",
        "ftp://example.test/",
        "data:text/plain,test",
        "https://",
    ] {
        assert!(
            invalid(json!([book, updated(&web, json!({"url":url}))]))["errors"]
                .get("references.1.url")
                .is_some()
        );
    }
    for bad in [
        Null,
        json!({}),
        json!([updated(&book, json!({"children":[book]}))]),
        json!([updated(&book, json!({"title":{"nested":true}}))]),
        json!([updated(&book, json!({"article_id":7}))]),
        json!([updated(&web, json!({"id":1}))]),
        json!([updated(&web, json!({"url":"file:///tmp"}))]),
        json!(vec![book.clone(); 21]),
    ] {
        invalid(bad);
    }
    assert_eq!(total(), count);
    let a = insert(client, RESOURCE, body.clone());
    let b = insert(client, RESOURCE, body);
    let item = format!("{RESOURCE}/{a}");
    let other = format!("{RESOURCE}/{b}");
    let before = get(peer, &item);
    let [first, second]: [Value; 2] = serde_json::from_value(before["references"].clone()).unwrap();
    assert_eq!(first.get("url"), Some(&Null));
    assert_eq!(second["url"], web["url"]);
    assert!(
        get(peer, RESOURCE)
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r.get("references").is_none())
    );
    let foreign = rows(peer, &other).remove(0);
    let changes = |refs: Value, n| updated(&revision(a, n), json!({"references":refs}));
    for refs in [
        json!([first, foreign]),
        json!([first, first]),
        json!([first, updated(&web, json!({"id":999999}))]),
    ] {
        peer.call(
            "PATCH",
            &item,
            updated(&changes(refs, 1), json!({"title":"Rejected"})),
            422,
        );
        assert_eq!(get(client, &item), before);
    }
    assert_eq!(
        one(
            db,
            &format!("SELECT COUNT(*) FROM blog_article_revisions WHERE article_id={a}")
        ),
        "1"
    );
    let changed = updated(&first, json!({"title":"Changed"}));
    client.call(
        "PATCH",
        &item,
        changes(json!([second, changed, book]), 1),
        200,
    );
    let saved = rows(peer, &item);
    assert_eq!(saved[..2], [second.clone(), changed]);
    assert_eq!(saved.len(), 3);
    assert_ne!(saved[2]["id"], first["id"]);
    client.call("PATCH", &item, changes(json!([]), 1), 409);
    client.call(
        "PATCH",
        &item,
        updated(&revision(a, 2), json!({"title":"Kept"})),
        200,
    );
    assert_eq!(rows(peer, &item), saved);
    peer.call("PATCH", &item, changes(json!([second]), 3), 200);
    assert_eq!(rows(client, &item), [second]);
    peer.call("PATCH", &item, changes(json!([]), 4), 200);
    assert!(rows(client, &item).is_empty());
    client.call("DELETE", &item, revision(a, 5), 200);
    assert_eq!(rows(peer, &other)[0], foreign);
    peer.call("DELETE", &other, revision(b, 1), 200);
    assert_eq!(
        one(
            db,
            &format!("SELECT COUNT(*) FROM blog_references WHERE article_id={b}")
        ),
        "2"
    );
    client.call("POST", &format!("{other}/restore"), revision(b, 2), 200);
    assert_eq!(rows(peer, &other)[0], foreign);
    peer.call("DELETE", &other, revision(b, 3), 200);
    peer.call("DELETE", &format!("{other}/force"), revision(b, 4), 200);
    peer.call("DELETE", &format!("{item}/force"), revision(a, 6), 200);
    assert_eq!(
        one(
            db,
            &format!("SELECT COUNT(*) FROM blog_references WHERE article_id IN ({a},{b})")
        ),
        "0"
    );
}
