use super::*;
pub(super) fn copy(
    client: &mut Session,
    peer: &mut Session,
    writer: &mut Session,
    role: u64,
    policy: &Value,
) {
    let current = |api: &mut Session| {
        get(api, "roles?kind=custom")
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["id"] == role)
            .unwrap()
            .clone()
    };
    let old = current(peer);
    assert_eq!(old["members"], 1);
    assert_eq!(old["scoped"], true);
    assert_eq!(old["code"], format!("role-{role}"));
    let path = format!("roles/{role}");
    let base = json!({"name":old["name"],"abilities":old["abilities"],"original":role_fields(&old),"code":"Review_QA"});
    let edits = ["Reviewer", "Editor"].map(|note| updated(&base, json!({"description":note})));
    let winner = race([client, peer], "PUT", [&path; 2], edits, 200, &[409]);
    let [changed]: [Value; 1] =
        serde_json::from_value(get(peer, "roles?search=REVIEW_QA&kind=custom")).unwrap();
    assert_eq!(changed["code"], "review_qa");
    assert_eq!(changed["description"], winner["description"]);
    assert_eq!(get(peer, "roles?search=review_qa&kind=builtin"), json!([]));
    let original = role_fields(&changed);
    client.call(
        "PUT",
        &path,
        updated(
            &original,
            json!({"original":original,"abilities":["admin.access"]}),
        ),
        200,
    );
    writer.call("GET", "media", Null, 403);
    peer.call(
        "PUT",
        &path,
        updated(&original, json!({"original":original})),
        409,
    );
    client.call(
        "PUT",
        &path,
        updated(&original, json!({"original":role_fields(&current(peer))})),
        200,
    );
    get(writer, "media");
    let scope = json!({"resource":"forum-topics","operation":"write","mode":"custom:group","departments":[]});
    client.call(
        "PUT",
        &format!("{path}/scopes"),
        updated(
            &scope,
            json!({"original":{"mode":"inherit","departments":[]}}),
        ),
        204,
    );
    let copy = format!("{path}/copy");
    let mut body = json!({"name":"二审员","code":"second_review","description":"仅复核","original":role_fields(&old)});
    peer.call("POST", &copy, body.clone(), 409);
    body["original"] = original;
    writer.call("POST", &copy, body.clone(), 403);
    for (change, status) in [
        (json!({"abilities":["admin.access"]}), 422),
        (json!({"code":"REVIEW_QA"}), 409),
        (json!({"code":"role-108"}), 422),
        (json!({"description":"x".repeat(501)}), 422),
    ] {
        peer.call("POST", &copy, updated(&body, change), status);
    }
    let second = updated(&body, json!({"name":"另一复核员","code":"SECOND_REVIEW"}));
    let winner = race(
        [client, peer],
        "POST",
        [&copy; 2],
        [body, second],
        201,
        &[409],
    );
    let [copied]: [Value; 1] =
        serde_json::from_value(get(peer, "roles?search=second_review")).unwrap();
    let target = copied["id"].as_u64().unwrap();
    assert_eq!(copied["name"], winner["name"]);
    assert_eq!(copied["members"], 0);
    assert_eq!(copied["abilities"], old["abilities"]);
    assert_eq!(copied["scoped"], true);
    let rules = get(client, "roles/scopes");
    for existing in [policy, &scope] {
        assert!(
            rules["rules"]
                .as_array()
                .unwrap()
                .contains(&updated(existing, json!({"role":target})))
        );
    }
    let item = format!("roles/{target}");
    peer.call("DELETE", &item, Null, 409);
    client.call(
        "PUT",
        &format!("{item}/scopes"),
        updated(policy, json!({"mode":"inherit","departments":[]})),
        204,
    );
    peer.call("DELETE", &item, Null, 409);
    for key in [role, target] {
        client.call(
            "PUT",
            &format!("roles/{key}/scopes"),
            updated(
                &scope,
                json!({"mode":"inherit","original":{"mode":"custom:group","departments":[]}}),
            ),
            204,
        );
    }
    peer.call("DELETE", &item, Null, 204);
    let events = get(peer, "audit?event=admin.api.roles.copy");
    assert!(
        events["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["status"] == 201 && r["role"] == role && r["ids"] == json!([target]))
    );
}
pub(super) fn retired(
    client: &mut Session,
    peer: &mut Session,
    writer: &mut Session,
    department: u64,
    db: &Database,
) {
    let role = insert(
        client,
        "roles",
        json!({"name":"停用资源","abilities":["admin.access"]}),
    );
    let path = format!("roles/{role}");
    let clear = format!("{path}/scopes/retired");
    let data = json!({"resource":"legacy-reports","operation":"read","original":{"mode":"selected","departments":[department]}});
    db.fixture_write(&format!("INSERT INTO admin_data_scopes(role_id,resource,operation,mode) VALUES ({role},'legacy-reports','read','selected')"));
    db.fixture_write(&format!("INSERT INTO admin_scope_departments(role_id,resource,operation,department_id) VALUES ({role},'legacy-reports','read',{department})"));
    let [stale]: [Value; 1] =
        serde_json::from_value(get(peer, "roles/scopes")["retired"].take()).unwrap();
    assert_eq!(
        stale,
        updated(
            &data["original"],
            json!({"role":role,"resource":"legacy-reports","operation":"read"})
        )
    );
    peer.call("DELETE", &path, Null, 409);
    writer.call("DELETE", &clear, data.clone(), 403);
    for changes in [
        json!({"resource":"blog-articles"}),
        json!({"resource":"LEGACY-REPORTS"}),
        json!({"original":{"mode":"selected","departments":[]}}),
    ] {
        peer.call("DELETE", &clear, updated(&data, changes), 409);
    }
    let user = format!("{path}/users/2");
    client.call("PUT", &user, json!({}), 204);
    peer.call("DELETE", &clear, data.clone(), 409);
    client.call("DELETE", &user, Null, 204);
    race(
        [client, peer],
        "DELETE",
        [&clear; 2],
        [data.clone(), data],
        204,
        &[409],
    );
    assert_eq!(get(client, "roles/scopes")["retired"], json!([]));
    assert!(
        db.column(&format!(
            "SELECT role_id FROM admin_scope_departments WHERE role_id={role}"
        ))
        .is_empty()
    );
    peer.call("DELETE", &path, Null, 204);
    let log = get(client, "audit?event=admin.api.scopes.retired");
    assert!(
        log["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["resource"] == "legacy-reports"
                && r["role"] == role
                && r["action"] == "read.retired"
                && r["status"] == 204)
    );
}
pub(super) fn sync(
    client: &mut Session,
    peer: &mut Session,
    writer: &mut Session,
    role: u64,
    db: &Database,
) {
    let path = format!("roles/{role}/permissions/sync");
    let catalog = get(client, "permissions");
    let me = get(client, "me");
    assert_eq!(catalog["stale"], json!([]));
    for name in ["abilities", "permission_labels"] {
        assert_eq!(catalog[name], me[name]);
    }
    writer.call("GET", "permissions", Null, 403);
    db.fixture_write(&format!("INSERT INTO admin_role_permissions(role_id,ability) VALUES ({role},'legacy.article.publish'),({role},'legacy.article.edit')"));
    let [mut stale]: [Value; 1] =
        serde_json::from_value(get(peer, "permissions")["stale"].take()).unwrap();
    assert_eq!(
        stale.as_object_mut().unwrap().remove("role"),
        Some(json!(role))
    );
    assert_eq!(
        stale["inactive"],
        json!(["legacy.article.edit", "legacy.article.publish"])
    );
    writer.call("POST", &path, stale.clone(), 403);
    client.call("POST", &path, updated(&stale, json!({"inactive":[]})), 422);
    for invalid in [
        json!({"inactive":["admin.access"]}),
        json!({"name":"old"}),
        json!({"original":stale["inactive"]}),
    ] {
        client.call("POST", &path, updated(&stale, invalid), 409);
    }
    db.fixture_write(&format!(
        "INSERT INTO admin_role_permissions(role_id,ability) VALUES ({role},'admin.roles.manage')"
    ));
    assert_eq!(get(writer, "permissions")["stale"], json!([]));
    writer.call("POST", &path, stale.clone(), 403);
    client.call("POST", &path, stale.clone(), 409);
    db.fixture_write(&format!(
        "DELETE FROM admin_role_permissions WHERE role_id={role} AND ability='admin.roles.manage'"
    ));
    writer.call("GET", "permissions", Null, 403);
    race(
        [client, peer],
        "POST",
        [&path; 2],
        [stale.clone(), stale],
        200,
        &[409],
    );
    assert_eq!(get(peer, "permissions")["stale"], json!([]));
    assert_eq!(
        db.column(&format!(
            "SELECT ability FROM admin_role_permissions WHERE role_id={role} ORDER BY ability"
        )),
        ["admin.access", "admin.media.view"]
    );
    get(writer, "media");
    let events = get(peer, "audit?event=admin.api.permissions.sync");
    assert!(
        events["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["role"] == role && r["status"] == 200 && r["action"] == "remove_inactive")
    );
    assert!(!events["items"].to_string().contains("legacy.article"));
}
