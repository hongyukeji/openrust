use super::*;
const RESOURCES: [(&str, &str); 2] = [
    ("blog-articles", "blog.article"),
    ("forum-topics", "forum.topic"),
];
fn excel(actor: &mut Session) -> bool {
    get(actor, "me")["abilities"]
        .as_array()
        .unwrap()
        .contains(&json!("admin.users.export"))
}
fn scope(client: &mut Session, path: &str, name: &str, operation: &str, mode: &str, ids: &[u64]) {
    client.call(
        "PUT",
        &format!("{path}/scopes"),
        json!({"operation":operation,"resource":name,"mode":mode,"departments":ids}),
        204,
    );
}
fn counts(peer: &mut Session, id: u64, name: &str, visible: bool) {
    let n = u64::from(visible);
    for (operation, expected) in [
        ("read", json!({"view_any":n,"view":n})),
        ("write", json!({"update":n,"delete":n})),
    ] {
        let result = peer.call(
            "POST",
            &format!("roles/scopes/effective/{id}"),
            json!({"resource":name,"operation":operation}),
            200,
        );
        assert_eq!(result["counts"], expected);
    }
}
fn check(peer: &mut Session, writer: &mut Session, name: &str, available: bool, export: bool) {
    counts(peer, 2, name, available);
    assert_eq!(
        writer.envelope("GET", name, Null, 200)["meta"]["total"],
        u64::from(available)
    );
    assert_eq!(
        get(writer, "dashboard")["counts"][name],
        u64::from(available)
    );
    if export {
        assert_eq!(
            export::grid(writer, name, "").contains("Team transfer"),
            available
        );
    }
}
pub(super) struct Transfer {
    pub role: u64,
    pub department: u64,
    pub child: u64,
    pub alternate: u64,
    pub member: u64,
}
pub(super) struct Previous {
    resources: Vec<(&'static str, u64, Value)>,
    path: String,
    excel: bool,
    alternate: u64,
    undo: Value,
}
pub(super) fn prepare(
    client: &mut Session,
    peer: &mut Session,
    writer: &mut Session,
    db: &Database,
    setup: Transfer,
) -> Previous {
    let Transfer {
        role,
        department,
        child,
        alternate,
        member,
    } = setup;
    let path = format!("roles/{role}");
    let [current]: [Value; 1] =
        serde_json::from_value(get(client, "roles?search=review_qa")).unwrap();
    let original = role_fields(&current);
    let excel = excel(client);
    let mut actions = vec!["view_any", "view", "update", "delete", "create"];
    if excel {
        actions.push("export")
    }
    let mut granted = vec![];
    for (_, prefix) in RESOURCES {
        for action in &actions {
            granted.push(format!("{prefix}.{action}"));
        }
    }
    let mut permissions: Vec<String> =
        serde_json::from_value(original["abilities"].clone()).unwrap();
    permissions.extend(granted.iter().cloned());
    permissions.sort();
    let changed = updated(&original, json!({"abilities":permissions}));
    client.call(
        "PUT",
        &path,
        updated(&changed, json!({"original":original})),
        200,
    );
    let allowed: Vec<String> =
        serde_json::from_value(get(writer, "me")["abilities"].clone()).unwrap();
    assert!(granted.iter().all(|a| allowed.contains(a)));
    let post = insert(
        client,
        "organization/positions",
        json!({"name":"下级协作岗","department_id":child}),
    );
    client.call(
        "PUT",
        &format!("organization/members/1/{child}/{post}"),
        json!({}),
        403,
    );
    let subordinate = format!("organization/members/{member}/{child}/{post}");
    client.call("PUT", &subordinate, json!({}), 204);
    let mut resources = vec![];
    for (resource, _) in RESOURCES {
        let preview = format!("roles/scopes/preview/2?resource={resource}&operation=read");
        let owners = db
            .column("SELECT id FROM users ORDER BY id")
            .iter()
            .map(|s| s.parse::<u64>().unwrap())
            .collect::<Vec<_>>();
        assert!(owners.len() > 2);
        writer.call("GET", &preview, Null, 403);
        for (mode, expected) in [
            ("all", owners),
            ("own", vec![2]),
            ("department", vec![2]),
            ("department_tree", vec![2, member]),
        ] {
            scope(client, &path, resource, "read", mode, &[]);
            let mut actual = ids(&get(peer, &preview));
            actual.sort_unstable();
            assert_eq!(actual, expected);
        }
        for op in ["read", "write"] {
            scope(client, &path, resource, op, "selected", &[department]);
        }
        let mut body = json!({"title":"Team transfer","content":"Department fixture"});
        if resource == "forum-topics" {
            body["kind"] = json!("discussion")
        }
        let id = insert(writer, resource, body.clone());
        resources.push((resource, id, body));
        assert_eq!(get(writer, &format!("{resource}/{id}"))["revision"], 1);
        check(peer, writer, resource, true, excel);
        for mode in ["own", "all"] {
            scope(client, &path, resource, "read", mode, &[]);
            check(peer, writer, resource, true, excel);
        }
        scope(client, &path, resource, "read", "selected", &[department]);
    }
    client.call("DELETE", &subordinate, Null, 204);
    client.call(
        "DELETE",
        &format!("organization/positions/{post}"),
        Null,
        204,
    );
    Previous {
        resources,
        path,
        excel,
        alternate,
        undo: updated(&original, json!({"original":changed})),
    }
}
pub(super) fn after_move(
    client: &mut Session,
    peer: &mut Session,
    writer: &mut Session,
    db: &Database,
    previous: Previous,
) {
    let Previous {
        resources,
        path,
        excel,
        alternate,
        undo,
    } = previous;
    for &(name, id, ref payload) in &resources {
        let link = format!("{name}/{id}");
        assert_eq!(
            one(
                db,
                &format!(
                    "SELECT COUNT(*) FROM admin_assignments WHERE user_id=2 AND department_id={alternate}"
                )
            ),
            "1"
        );
        check(peer, writer, name, false, excel);
        writer.call("GET", &link, Null, 404);
        writer.call(
            "PATCH",
            &link,
            updated(&revision(id, 1), json!({"title":"Stale tab"})),
            404,
        );
        writer.call("DELETE", &link, revision(id, 1), 404);
        writer.call("POST", name, payload.clone(), 403);
        for op in ["read", "write"] {
            scope(client, &path, name, op, "selected", &[alternate]);
        }
        check(peer, writer, name, true, excel);
        let saved = get(writer, &link);
        assert_eq!(saved["revision"], 1);
        assert_eq!(saved["title"], payload["title"]);
        writer.call(
            "PATCH",
            &link,
            updated(&revision(id, 1), json!({"title":"Transferred"})),
            200,
        );
        assert_eq!(get(writer, &link)["revision"], 2);
        for op in ["read", "write"] {
            scope(client, &path, name, op, "inherit", &[]);
        }
    }
    client.call("PUT", &path, undo, 200);
    for (name, id, _) in resources {
        writer.call("GET", &format!("{name}/{id}"), Null, 403);
        writer.call("GET", name, Null, 403);
        assert!(get(writer, "dashboard")["counts"].get(name).is_none());
    }
}
fn audit(log: &Value, mut expected: Vec<u64>) {
    let mut actual = log
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["status"].as_u64().unwrap())
        .collect::<Vec<_>>();
    actual.sort_unstable();
    expected.sort_unstable();
    assert_eq!(actual, expected);
}
pub(super) fn groups(
    client: &mut Session,
    peer: &mut Session,
    member: &mut Session,
    db: &Database,
    role: u64,
    modules: bool,
) {
    let groups = "roles/groups";
    let original =
        json!({"name":"Editorial","code":"editorial","description":"Team","enabled":true});
    let source = insert(client, groups, original.clone());
    let target = insert(
        peer,
        groups,
        updated(&original, json!({"name":"Archive","code":"archive"})),
    );
    let item = format!("{groups}/{source}");
    let archive = format!("{groups}/{target}");
    let left = format!("{item}/members");
    let right = format!("{archive}/members");
    let members = json!({"ids":[1,2]});
    client.call("PUT", &left, members.clone(), 204);
    member.call("GET", groups, Null, 403);
    member.call("PUT", &left, members.clone(), 403);
    member.call("GET", "roles/scopes/users", Null, 403);
    assert!(
        db.column("SELECT role_id FROM admin_role_users WHERE user_id=2")
            .is_empty()
    );
    let result = peer.envelope(
        "GET",
        "roles/groups?page=1&member_id=2&enabled=1&search=EDITORIAL",
        Null,
        200,
    );
    assert_eq!(result["meta"]["total"], 1);
    assert_eq!(
        result["data"],
        json!([updated(&original, json!({"id":source,"members":2}))])
    );
    for term in ["_", "%25", "!"] {
        assert_eq!(get(peer, &format!("{groups}?search={term}")), json!([]));
    }
    let edits = ["Revised", "Edited"]
        .map(|name| updated(&original, json!({"original":original,"name":name})));
    let winner = race([client, peer], "PUT", [&item; 2], edits, 200, &[409]);
    assert_eq!(
        get(client, "roles/groups?member_id=2")[0]["name"],
        winner["name"]
    );
    client.call(
        "PUT",
        &item,
        updated(&original, json!({"original":original,"enabled":false})),
        409,
    );
    peer.call("PUT", &right, json!({"ids":[2]}), 204);
    let transfer = format!("{item}/transfer/{target}");
    client.call("POST", &transfer, members.clone(), 409);
    let mut current = ids(&get(peer, &left));
    current.sort_unstable();
    assert_eq!(current, [1, 2]);
    peer.call("DELETE", &right, json!({"ids":[2]}), 204);
    client.call("POST", &transfer, members.clone(), 204);
    assert_eq!(get(peer, &left), json!([]));
    assert_eq!(
        peer.envelope(
            "GET",
            &format!("roles/members?group_id={target}"),
            Null,
            200
        )["meta"]["total"],
        1
    );
    audit(
        &get(peer, "audit?event=admin.api.groups.transfer")["items"],
        vec![204, 409],
    );
    let scopes = get(peer, "roles/scopes");
    let excel = excel(client);
    for (resource, ability) in RESOURCES {
        let Some(modes) = scopes["custom"].get(resource) else {
            assert!(!modules, "缺失 {resource} 范围");
            continue;
        };
        assert_eq!(modes["custom:group"], "同一启用分组", "{resource}");
        db.fixture_write(&format!(
            "INSERT INTO admin_role_users(role_id,user_id) VALUES ({role},1)"
        ));
        let path = format!("roles/{role}/scopes");
        let policy = json!({"operation":"read","resource":resource,"mode":"custom:group","departments":[],"original":{"mode":"inherit","departments":[]}});
        let own = updated(&policy, json!({"mode":"own"}));
        let winner = race(
            [client, peer],
            "PUT",
            [&path; 2],
            [policy.clone(), own.clone()],
            204,
            &[409],
        );
        if winner["mode"] == "own" {
            client.call(
                "PUT",
                &path,
                updated(&policy, json!({"original":{"mode":"own","departments":[]}})),
                204,
            );
        }
        peer.call("PUT", &path, own, 409);
        client.call(
            "PUT",
            &path,
            updated(&policy, json!({"operation":"write"})),
            204,
        );
        let id = group_record(client, peer, db, resource);
        let link = format!("{resource}/{id}");
        if excel {
            db.fixture_write(&format!("INSERT INTO admin_role_permissions(role_id,ability) VALUES ({role},'{ability}.view_any')"));
            get(member, resource);
            member.call("POST", &format!("{resource}/export"), json!({}), 403);
            db.fixture_write(&format!("DELETE FROM admin_role_permissions WHERE role_id={role} AND ability='{ability}.view_any'"));
            let sheet = export::grid(peer, resource, "");
            assert!(sheet.contains("Before removal") && sheet.contains("Fixture"));
            for term in ["Body omitted from export", "author_id", "Writer"] {
                assert!(!sheet.contains(term));
            }
            assert!(!export::grid(peer, resource, "?search=Other").contains("Before removal"));
        }
        let preview = format!("roles/scopes/preview/1?operation=read&resource={resource}");
        let mut owners = ids(&get(peer, &preview));
        owners.sort_unstable();
        assert_eq!(owners, [1, 2]);
        assert_eq!(
            get(peer, &format!("{preview}&group_id={target}&search=2")),
            json!([{"id":2,"name":"Writer"}])
        );
        assert_eq!(
            get(peer, &format!("{preview}&group_id={source}")),
            json!([])
        );
        assert_eq!(
            get(peer, &format!("{preview}&group_id={target}&primary=1")),
            json!([])
        );
        client.call("DELETE", &right, json!({"ids":[1]}), 204);
        assert_eq!(
            get(peer, &format!("{preview}&group_id={target}")),
            json!([])
        );
        assert_eq!(get(peer, &preview), json!([]));
        assert_eq!(
            peer.envelope("GET", resource, Null, 200)["meta"]["total"],
            0
        );
        if excel {
            assert!(!export::grid(peer, resource, "").contains("Before removal"));
            let log = get(client, &format!("audit?event=admin.api.{resource}.export"));
            audit(&log["items"], vec![200, 200, 200, 403]);
            assert!(!log["items"].to_string().contains("Before removal"));
        }
        peer.call("GET", &link, Null, 404);
        if resource == "blog-articles" {
            peer.call("GET", &format!("{link}?blocks=1"), Null, 404);
            peer.call(
                "POST",
                &format!("{link}/actions/restore"),
                updated(&revision(id, 3), json!({"source_revision":1})),
                404,
            );
        }
        peer.call(
            "PATCH",
            &link,
            updated(&revision(id, 1), json!({"title":"Denied"})),
            404,
        );
        peer.call("DELETE", &link, revision(id, 1), 404);
        counts(peer, 1, resource, false);
        client.call("PUT", &right, json!({"ids":[1]}), 204);
        assert_eq!(get(peer, &link)["title"], "Before removal");
        if excel {
            assert!(export::grid(peer, resource, "").contains("Before removal"));
        }
        for operation in ["read", "write"] {
            peer.call("PUT",&path,updated(&policy,json!({"operation":operation,"mode":"inherit","original":{"mode":"custom:group","departments":[]}})),204);
        }
        db.fixture_write(&format!(
            "DELETE FROM admin_role_users WHERE role_id={role} AND user_id=1"
        ));
    }
    client.call("DELETE", &item, Null, 204);
    client.call("DELETE", &archive, Null, 409);
    client.call("DELETE", &right, members, 204);
    peer.call("DELETE", &archive, Null, 204);
}
fn group_record(client: &mut Session, peer: &mut Session, db: &Database, resource: &str) -> u64 {
    let mut payload = json!({"title":"  Group access  ","content":"Body omitted from export"});
    if resource == "forum-topics" {
        payload["title"] = json!("Group access");
        payload["kind"] = json!("discussion");
    }
    let record = insert(client, resource, payload.clone());
    let link = format!("{resource}/{record}");
    let initial = get(peer, &link);
    assert_eq!(initial["title"], "Group access");
    assert_eq!(initial["author"], "Fixture");
    assert!(initial.get("author_id").is_none());
    for change in [json!({"author":"Writer"}), json!({"author_id":2})] {
        client.call("POST", resource, updated(&payload, change.clone()), 422);
        peer.call("PATCH", &link, updated(&revision(record, 1), change), 422);
    }
    db.fixture_write("UPDATE users SET name='Current writer' WHERE id=1");
    let row = get(client, &link);
    assert_eq!(row["author"], "Current writer");
    assert_eq!(row["revision"], 1);
    let [found]: [Value; 1] =
        serde_json::from_value(get(peer, &format!("{resource}?search=Group%20access"))).unwrap();
    assert_eq!(found["author"], row["author"]);
    assert!(found.get("author_id").is_none());
    db.fixture_write("UPDATE users SET name='Fixture' WHERE id=1");
    assert_eq!(get(peer, &link)["revision"], 1);
    assert_eq!(
        get(client, &format!("schemas/{resource}"))["version_column"],
        "revision"
    );
    peer.call("PATCH", &link, json!({"title":"Missing"}), 422);
    peer.call(
        "PATCH",
        &link,
        updated(
            &revision(record, 1),
            json!({"title":"Forbidden","revision":9}),
        ),
        422,
    );
    let edits = ["First editor", "Second editor"]
        .map(|title| updated(&revision(record, 1), json!({"title":title})));
    let winner = race([client, peer], "PATCH", [&link; 2], edits, 200, &[409]);
    let saved = get(peer, &link);
    assert_eq!(saved["title"], winner["title"]);
    assert_eq!(saved["revision"], 2);
    client.call("DELETE", &link, revision(record, 1), 409);
    peer.call(
        "PATCH",
        &link,
        updated(&revision(record, 2), json!({"title":"Before removal"})),
        200,
    );
    assert_eq!(get(client, &link)["revision"], 3);
    record
}
