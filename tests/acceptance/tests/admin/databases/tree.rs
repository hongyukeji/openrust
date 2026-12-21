use super::*;
pub(super) fn check(client: &mut Session, peer: &mut Session, db: &Database, resource: &str) {
    let (table, owner, label, ability) = match resource {
        "blog-categories" => (
            "blog_categories",
            "author_id",
            "name",
            "blog.category.update",
        ),
        "cms-sections" => ("cms_sections", "owner_id", "title", "cms.section.update"),
        _ => panic!("未定义的树资源"),
    };
    let path = format!("{resource}/reorder");
    let create = |api: &mut Session, name: &str, parent| {
        insert(api, resource, json!({(label):name,"parent_id":parent}))
    };
    let parent = create(client, "Order", 0u64);
    let ids = ["Node A", "Node B", "Node C"].map(|n| create(client, n, parent));
    let [a, b, c] = ids;
    let snapshot = |api: &mut Session| {
        get(api, &format!("{resource}?tree=1"))
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["parent_id"] == parent)
            .map(|r| (r["id"].as_u64().unwrap(), r["revision"].as_u64().unwrap()))
            .collect::<Vec<_>>()
    };
    let payload = |ids: &[u64], n: u64| {
        let versions = ids
            .iter()
            .map(|id| (id.to_string(), json!(n)))
            .collect::<serde_json::Map<_, _>>();
        json!({"ids":ids,"parent":parent,"versions":versions})
    };
    let baseline = ids.map(|i| (i, 1));
    assert_eq!(snapshot(peer), baseline);
    let body = payload(&[c, b, a], 1);
    for invalid in [
        payload(&[a, b, a], 1),
        updated(&body, json!({"versions":{}})),
        updated(&body, json!({"position":99})),
    ] {
        client.call("POST", &path, invalid, 422);
    }
    for invalid in [payload(&[a, b], 1), payload(&[a, b, parent], 1)] {
        client.call("POST", &path, invalid, 409);
    }
    db.fixture_write(&format!(
        "INSERT INTO {table}({owner},{label},parent_id) VALUES(2,'Hidden order',{parent})"
    ));
    let hidden = one(
        db,
        &format!("SELECT id FROM {table} WHERE {label}='Hidden order'"),
    )
    .parse()
    .unwrap();
    peer.call("POST", &path, payload(&[a, b, hidden], 1), 409);
    assert_eq!(snapshot(peer), baseline);
    let role = one(db, "SELECT id FROM admin_roles WHERE name='administrator'");
    db.fixture_write(&format!(
        "DELETE FROM admin_role_permissions WHERE role_id={role} AND ability='{ability}'"
    ));
    peer.call("POST", &path, body.clone(), 403);
    db.fixture_write(&format!(
        "INSERT INTO admin_role_permissions(role_id,ability) VALUES({role},'{ability}')"
    ));
    let winner = race(
        [client, peer],
        "POST",
        [&path; 2],
        [body.clone(), payload(&[b, a, c], 1)],
        200,
        &[409],
    );
    let mut result = winner["ids"]
        .as_array()
        .unwrap()
        .iter()
        .map(|id| (id.as_u64().unwrap(), 2))
        .collect::<Vec<_>>();
    assert_eq!(snapshot(peer), result);
    peer.call("POST", &path, body, 409);
    assert_eq!(
        one(
            db,
            &format!("SELECT revision FROM {table} WHERE id={hidden}")
        ),
        "1"
    );
    let fourth = create(client, "Additional", parent);
    client.call("POST", &path, payload(&ids, 2), 409);
    result.push((fourth, 1));
    assert_eq!(snapshot(peer), result);
    db.fixture_write(&format!("DELETE FROM {table} WHERE id={hidden}"));
    for id in [a, b, c, fourth, parent] {
        client.call(
            "DELETE",
            &format!("{resource}/{id}"),
            revision(id, if ids.contains(&id) { 2 } else { 1 }),
            200,
        );
    }
}
