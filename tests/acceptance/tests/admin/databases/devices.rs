use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
fn check_handle(db: &Database, row: &Value) -> String {
    assert_eq!(row["current"], false);
    let handle = row["device"].as_str().unwrap().to_string();
    assert_eq!(handle.len(), 64);
    assert!(!db.column("SELECT id FROM sessions").contains(&handle));
    handle
}
pub(super) fn single(site: &Site) {
    let first = site.sessions(true);
    let second = site.sessions(true);
    let path = "me/devices";
    let mut owner = Session::login(&first, "admin");
    let mut target = Session::login(&second, "admin");
    let [current, device]: [Value; 2] =
        serde_json::from_value(get(&mut owner, path)["items"].take()).unwrap();
    assert!(current["current"] == true && current.get("device").is_none());
    let handle = check_handle(&site.db, &device);
    let proof = json!({"device":handle,"current_password":PASSWORD});
    let mut survivor = Session::login(&second, "admin");
    survivor.call("DELETE", path, proof.clone(), 404);
    owner.call(
        "DELETE",
        path,
        updated(&proof, json!({"current_password":"invalid"})),
        422,
    );
    get(&mut target, "me");
    race(
        [&owner, &on(&owner, &second)],
        "DELETE",
        [path; 2],
        [proof.clone(), proof.clone()],
        204,
        &[404],
    );
    target.call("GET", "me", Null, 401);
    owner.call("DELETE", path, proof, 404);
    get(&mut survivor, "me");
    assert_eq!(get(&mut owner, path)["items"].as_array().unwrap().len(), 2);
    let log = get(&mut owner, "audit?event=admin.api.devices.destroy");
    let events = &log["items"];
    let mut statuses = events
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["status"].as_u64().unwrap())
        .collect::<Vec<_>>();
    statuses.sort_unstable();
    assert_eq!(statuses, [204, 404, 404, 404, 422]);
    assert!(!events.to_string().contains(PASSWORD) && !events.to_string().contains(&handle));
}
pub(super) fn team(site: &Site) {
    let first = site.sessions(true);
    let second = site.sessions(true);
    let db = &site.db;
    let path = "roles/members/2/devices";
    let mut manager = Session::login(&first, "admin");
    let mut peer = Session::login(&second, "admin");
    let mut target = Session::login(&second, "writer");
    target.call("GET", path, Null, 403);
    manager.call("GET", "roles/members/1/devices", Null, 403);
    manager.call("GET", "roles/members/99999/devices", Null, 404);
    let [row]: [Value; 1] =
        serde_json::from_value(get(&mut manager, path)["items"].take()).unwrap();
    let handle = check_handle(db, &row);
    assert!(
        !matches!(row["last_activity"], Null | Value::Bool(false))
            && row["last_activity"] != 0
            && row["last_activity"] != ""
    );
    let proof = json!({"devices":[handle],"current_password":PASSWORD});
    peer.call("DELETE", path, proof.clone(), 404);
    manager.call(
        "DELETE",
        path,
        updated(&proof, json!({"current_password":"wrong"})),
        422,
    );
    let admin = one(db, "SELECT id FROM admin_roles WHERE name='administrator'");
    let ability = |name: &str, enabled: bool| {
        if enabled {
            db.fixture_write(&format!("INSERT INTO admin_role_permissions(role_id,ability) VALUES ({admin},'admin.sessions.{name}')"));
        } else {
            db.fixture_write(&format!("DELETE FROM admin_role_permissions WHERE role_id={admin} AND ability='admin.sessions.{name}'"));
        }
    };
    ability("revoke", false);
    assert!(
        get(&mut peer, path)["items"]
            .as_array()
            .unwrap()
            .first()
            .unwrap()
            .get("device")
            .is_none()
    );
    manager.call("DELETE", path, proof.clone(), 403);
    ability("revoke", true);
    ability("view", false);
    manager.call("GET", path, Null, 403);
    peer.call("DELETE", path, proof.clone(), 403);
    ability("view", true);
    db.fixture_write(&format!(
        "INSERT INTO admin_role_users(role_id,user_id) VALUES({admin},2)"
    ));
    peer.call("GET", path, Null, 403);
    manager.call("DELETE", path, proof.clone(), 403);
    db.fixture_write(&format!(
        "DELETE FROM admin_role_users WHERE role_id={admin} AND user_id=2"
    ));
    get(&mut target, "me");
    let mut survivor = Session::login(&first, "writer");
    race(
        [&manager, &on(&manager, &second)],
        "DELETE",
        [path; 2],
        [proof.clone(), proof.clone()],
        200,
        &[404],
    );
    target.call("GET", "me", Null, 401);
    get(&mut survivor, "me");
    let mut another = Session::login(&second, "writer");
    let devices = get(&mut peer, path);
    let handles = devices["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["device"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(handles.len(), 2);
    assert_ne!(handles[0], handles[1]);
    let mut later = Session::login(&first, "writer");
    let result = peer.call(
        "DELETE",
        path,
        updated(&proof, json!({"devices":handles})),
        200,
    );
    assert_eq!(result, json!({"revoked":2,"changed":0}));
    survivor.call("GET", "me", Null, 401);
    another.call("GET", "me", Null, 401);
    get(&mut later, "me");
    assert_eq!(
        get(&mut manager, path)["items"].as_array().unwrap().len(),
        1
    );
    manager.call(
        "DELETE",
        path,
        updated(&proof, json!({"devices":handles.repeat(2)})),
        422,
    );
    manager.call(
        "DELETE",
        "me/other-sessions",
        json!({"current_password":PASSWORD}),
        429,
    );
    let log = get(
        &mut manager,
        "audit?event=admin.api.members.devices.destroy",
    );
    let events = log["items"].as_array().unwrap();
    let success = || events.iter().filter(|v| v["status"] == 200);
    let mut actions = success()
        .map(|v| v["action"].as_str().unwrap())
        .collect::<Vec<_>>();
    actions.sort_unstable();
    assert_eq!(actions, ["revoke_device", "revoke_devices"]);
    let mut counts = success()
        .map(|v| {
            (
                v["revoked"].as_u64().unwrap(),
                v["changed"].as_u64().unwrap(),
            )
        })
        .collect::<Vec<_>>();
    counts.sort_unstable();
    assert_eq!(counts, [(1, 0), (2, 0)]);
    assert!(events.iter().all(|e| e["actor"] == "1" && e["user"] == 2));
    for secret in [handles[0], handles[1], &handle, PASSWORD] {
        assert!(!log["items"].to_string().contains(secret));
    }
}
pub(super) fn deadline(site: &Site) {
    let first = site.sessions(false);
    let second = site.sessions(false);
    let db = &site.db;
    let path = "settings/ui_security";
    let mut manager = Session::login(&first, "admin");
    let mut older = Session::login(&second, "admin");
    let mut old_request = |method: &str, action: &str, body: Value, status: u16| {
        let reply = older.request_with_agent(method, action, body, Some("Admin deadline fixture"));
        assert_eq!(reply.status(), status, "{method} {action}");
        older.accept(&reply)["data"].take()
    };
    old_request("GET", "me", Null, 200);
    let read = |condition: &str| -> Value {
        let value = one(
            db,
            &format!(
                "SELECT payload FROM sessions WHERE {condition}user_agent='Admin deadline fixture'"
            ),
        );
        serde_json::from_slice(&STANDARD.decode(value).unwrap()).unwrap()
    };
    let mut attrs = read("user_id=1 AND ");
    let start = &mut attrs["admin"]["session_start"]["at"];
    *start = json!(start.as_i64().unwrap() - 301);
    attrs["login_secondary"] = json!(2);
    let encoded = STANDARD.encode(serde_json::to_vec(&attrs).unwrap());
    db.fixture_write(&format!(
        "UPDATE sessions SET payload='{encoded}' WHERE user_agent='Admin deadline fixture'"
    ));
    old_request("GET", "me", Null, 200);
    let current = get(&mut manager, path);
    manager.call("PATCH",path,json!({"original":current["values"],"revision":current["revision"],"values":{"session_minutes":5}}),204);
    old_request(
        "POST",
        "roles/groups",
        json!({"name":"拒绝写入","code":"expired","enabled":true}),
        401,
    );
    assert!(
        db.column("SELECT id FROM admin_user_groups WHERE code='expired'")
            .is_empty()
    );
    assert_eq!(
        old_request("GET", "session", Null, 200)["authenticated"],
        false
    );
    assert_eq!(read("")["login_secondary"], 2);
    let [event]: [Value; 1] = serde_json::from_value(
        get(&mut manager, "audit?event=admin.api.session.expired")["items"].take(),
    )
    .unwrap();
    assert_eq!(event["status"], 401);
    assert_eq!(event["actor"], "1");
    let latest = get(&mut manager, path);
    manager.call(
        "POST",
        "settings/ui_security/reset/session_minutes",
        json!({"original":latest["values"],"revision":latest["revision"]}),
        204,
    );
    assert_eq!(
        get(&mut Session::login(&second, "admin"), path)["values"]["session_minutes"],
        0
    );
}
pub(super) fn reset(site: &Site, member: u64) -> String {
    let db = &site.db;
    let first = site.sessions(true);
    let second = site.sessions(true);
    let mut client = Session::login(&first, "admin");
    let mut peer = Session::login(&second, "admin");
    let mut old = Session::login(&second, "new");
    let path = format!("roles/members/{member}/password");
    get(&mut old, "me");
    old.call("GET", &path, Null, 403);
    for id in [1, 2] {
        client.call("GET", &format!("roles/members/{id}/password"), Null, 403);
    }
    let admin = one(db, "SELECT id FROM admin_roles WHERE name='administrator'");
    db.fixture_write(&format!(
        "UPDATE users SET remember_token='before-reset' WHERE id={member}"
    ));
    let payload = |api: &mut Session, password: &str| {
        let policy = get(api, &path);
        fields(
            &policy,
            &["revision", "password_min", "password_composition"],
        );
        json!({"revision":policy["revision"],"current_password":PASSWORD,"password":password,"password_confirmation":password})
    };
    let a = payload(&mut client, "Updated-member-001");
    let b = payload(&mut peer, "Updated-member-002");
    assert_ne!(a["revision"], b["revision"]);
    peer.call("PUT", &path, a.clone(), 409);
    for bad in [
        json!({"current_password":"bad"}),
        json!({"password_confirmation":"wrong"}),
        json!({"password":"short","password_confirmation":"short"}),
    ] {
        client.call("PUT", &path, updated(&a, bad), 422);
    }
    let security = "settings/ui_security";
    let policy = get(&mut client, security);
    client.call("PATCH",security,json!({"original":policy["values"],"revision":policy["revision"],"values":{"password_composition":"strong"}}),204);
    peer.call(
        "PUT",
        &path,
        updated(
            &b,
            json!({"password":"MissingSymbols12","password_confirmation":"MissingSymbols12"}),
        ),
        422,
    );
    let policy = get(&mut client, security);
    client.call(
        "POST",
        "settings/ui_security/reset/password_composition",
        json!({"original":policy["values"],"revision":policy["revision"]}),
        204,
    );
    db.fixture_write(&format!("DELETE FROM admin_role_permissions WHERE role_id={admin} AND ability='admin.users.reset_password'"));
    peer.call("PUT", &path, b.clone(), 403);
    let members = get(&mut peer, &format!("roles/members?search={member}"));
    assert!(
        members["items"]
            .as_array()
            .unwrap()
            .first()
            .unwrap()
            .get("can_reset_password")
            .is_none()
    );
    db.fixture_write(&format!("INSERT INTO admin_role_permissions(role_id,ability) VALUES({admin},'admin.users.reset_password')"));
    db.fixture_write(&format!(
        "INSERT INTO admin_role_users(role_id,user_id) VALUES({admin},{member})"
    ));
    peer.call("PUT", &path, b.clone(), 403);
    db.fixture_write(&format!(
        "DELETE FROM admin_role_users WHERE role_id={admin} AND user_id={member}"
    ));
    get(&mut old, "me");
    let winner = race(
        [&client, &peer],
        "PUT",
        [&path; 2],
        [a.clone(), b.clone()],
        204,
        &[409],
    );
    client.call("PUT", &path, a.clone(), 409);
    client.call(
        "DELETE",
        "me/other-sessions",
        json!({"current_password":PASSWORD}),
        429,
    );
    assert_eq!(
        one(
            db,
            &format!("SELECT id FROM users WHERE id={member} AND remember_token IS NULL")
        ),
        member.to_string()
    );
    old.call("GET", "me", Null, 401);
    get(&mut client, "me");
    let mut guest = on(&old, &second);
    get(&mut guest, "session");
    let credentials = json!({"email":"new@example.test","password":PASSWORD});
    guest.call("POST", "login", credentials.clone(), 401);
    assert_eq!(
        guest.call(
            "POST",
            "login",
            updated(&credentials, json!({"password":winner["password"]})),
            200
        )["allowed"],
        true
    );
    let log = get(&mut client, "audit?event=admin.api.members.password.reset");
    let events = log["items"].as_array().unwrap();
    assert_eq!(events.iter().filter(|e| e["status"] == 204).count(), 1);
    assert!(
        events
            .iter()
            .all(|e| e["actor"] == "1" && e["user"] == member)
    );
    let serialized = log["items"].to_string();
    for proof in [a, b] {
        for value in proof.as_object().unwrap().values() {
            assert!(!serialized.contains(value.as_str().unwrap()));
        }
    }
    winner["password"].as_str().unwrap().to_owned()
}
