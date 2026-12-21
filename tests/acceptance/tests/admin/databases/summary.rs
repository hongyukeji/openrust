use super::*;
const ARTICLES: &str = "blog-articles";
pub(super) fn linked(client: &mut Session, peer: &mut Session) {
    let data = json!({"title":"Normal","content":"Original"});
    client.call(
        "POST",
        ARTICLES,
        updated(&data, json!({"title":"Special"})),
        422,
    );
    let key = insert(client, ARTICLES, data);
    let path = format!("{ARTICLES}/{key}");
    let mut patch = |n, values, status| {
        client.envelope("PATCH", &path, updated(&revision(key, n), values), status)
    };
    assert!(
        patch(1, json!({"title":"Special"}), 422)["errors"]
            .get("summary")
            .is_some()
    );
    assert_eq!(get(peer, &path)["title"], "Normal");
    patch(1, json!({"summary":"Second field"}), 200);
    patch(2, json!({"title":"Special"}), 200);
    assert!(
        patch(3, json!({"summary":null}), 422)["errors"]
            .get("summary")
            .is_some()
    );
    assert_eq!(get(peer, &path)["summary"], "Second field");
    patch(3, json!({"title":"Ordinary","summary":null}), 200);
    assert_eq!(get(peer, &path).get("summary"), Some(&Null));
}
pub(super) fn protected(client: &mut Session, peer: &mut Session, db: &Database) {
    let read = "blog.article.fields.summary.read";
    let write = "blog.article.fields.summary.write";
    let role = one(db, "SELECT id FROM admin_roles WHERE name='administrator'");
    let revoke = |key: &str| {
        db.fixture_write(&format!(
            "DELETE FROM admin_role_permissions WHERE role_id={role} AND ability='{key}'"
        ))
    };
    let restore = |key: &str| {
        db.fixture_write(&format!(
            "INSERT INTO admin_role_permissions(role_id,ability) VALUES({role},'{key}')"
        ))
    };
    let schema = |peer: &mut Session| get(peer, "schemas/blog-articles");
    let includes = |value: &Value| value.as_array().unwrap().contains(&json!("summary"));
    let values = json!({"title":"Field policy","summary":"Limited summary","content":"Body"});
    let id = insert(client, ARTICLES, values.clone());
    let path = format!("{ARTICLES}/{id}");
    assert!(includes(&schema(peer)["writable"]));
    assert_eq!(get(peer, &path)["summary"], values["summary"]);
    revoke(write);
    let meta = schema(peer);
    assert!(includes(&meta["grid"]) && !includes(&meta["writable"]));
    peer.call(
        "PATCH",
        &path,
        updated(
            &revision(id, 1),
            json!({"title":"Not committed","summary":null}),
        ),
        403,
    );
    peer.call(
        "PATCH",
        &path,
        updated(&revision(id, 1), json!({"title":"Changed title"})),
        200,
    );
    assert_eq!(get(client, &path)["summary"], values["summary"]);
    let denied = |peer: &mut Session| {
        assert_eq!(schema(peer)["custom"], json!([]));
        peer.call(
            "POST",
            &format!("{path}/actions/submit"),
            revision(id, 2),
            403,
        );
        assert_eq!(get(peer, &path)["revision"], 2);
        peer.call(
            "POST",
            &format!("{path}/actions/restore"),
            updated(&revision(id, 2), json!({"source_revision":1})),
            403,
        );
    };
    denied(peer);
    revoke(read);
    restore(write);
    denied(peer);
    let meta = schema(peer);
    assert!(!includes(&meta["grid"]) && meta["form"]["properties"].get("summary").is_none());
    assert!(get(peer, &path).get("summary").is_none());
    assert!(
        get(peer, ARTICLES)
            .as_array()
            .unwrap()
            .first()
            .unwrap()
            .get("summary")
            .is_none()
    );
    assert!(!export::grid(peer, ARTICLES, "").contains("summary"));
    peer.call("GET", "blog-articles?match[summary]=Limited", Null, 422);
    peer.call(
        "GET",
        "blog-articles?match_mode=any&match[title]=a&match[summary]=Limited",
        Null,
        422,
    );
    assert!(!includes(&schema(peer)["search_columns"]));
    let result = peer.envelope("GET", "blog-articles?search=Limited", Null, 200);
    assert_eq!(result["meta"]["total"], 0);
    assert_eq!(result["data"], json!([]));
    assert!(!export::grid(peer, ARTICLES, "?search=Limited").contains("Limited"));
    peer.call("POST", ARTICLES, values, 403);
    peer.call(
        "PATCH",
        &path,
        updated(&revision(id, 2), json!({"summary":"No"})),
        403,
    );
    restore(read);
    assert!(export::grid(peer, ARTICLES, "").contains("Limited summary"));
    assert_eq!(
        get(peer, "blog-articles?match[summary]=Limited")[0]["id"],
        id
    );
    assert_eq!(get(peer, "blog-articles?search=Limited")[0]["id"], id);
    assert_eq!(get(client, &path)["summary"], "Limited summary");
    peer.call(
        "PATCH",
        &path,
        updated(&revision(id, 2), json!({"summary":"Allowed"})),
        200,
    );
    let current = get(client, &path);
    assert_eq!(current["summary"], "Allowed");
    client.call(
        "DELETE",
        &path,
        revision(id, current["revision"].as_u64().unwrap()),
        200,
    );
}
