use super::*;
const MEMBERS: &str = "roles/members";
const LOOKUP: &str = "roles/members/lookup";
pub(super) fn logins(client: &mut Session, second: &http::Server) {
    let log = get(client, "audit?actor=1&event=admin.api.login");
    let rows = log["items"].as_array().unwrap();
    assert!(
        !rows.is_empty()
            && rows
                .iter()
                .all(|r| r["actor"] == "1" && r["event"] == "admin.api.login")
    );
    assert_eq!(rows[0]["status"], 200);
    assert_eq!(
        get(client, "audit?actor=999999&event=admin.api.login")["items"],
        json!([])
    );
    assert_eq!(get(client, "me")["personal_activity"], true);
    for bad in [
        "actor=2",
        "actor=1",
        "actor=",
        "module=login.bad",
        "module=",
        "before=0",
        "created_before=7&created_from=7",
    ] {
        client.call("GET", &format!("me/activity?{bad}"), Null, 422);
    }
    let start = rows[0]["created_at"].as_u64().unwrap() / 1000;
    let query = "me/activity?event=admin.api.login&status=200&module=login";
    let mine = get(
        client,
        &format!("{query}&created_from={start}&created_before={}", start + 1),
    );
    assert_eq!(mine["items"][0]["id"], rows[0]["id"]);
    assert!(
        mine["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r["actor"] == "1" && r["status"] == 200)
    );
    assert_eq!(
        get(client, &format!("{query}&created_from={}", start + 1))["items"],
        json!([])
    );
    assert_eq!(
        get(client, &query.replace("module=login", "module=media"))["items"],
        json!([])
    );
    client.call(
        "DELETE",
        "me/devices",
        json!({"device":"0".repeat(64),"current_password":PASSWORD}),
        404,
    );
    assert_eq!(get(client, "notifications"), json!([]));
    let mut other = Session::login(second, "admin");
    client.call(
        "DELETE",
        "me/other-sessions",
        json!({"current_password":"wrong"}),
        422,
    );
    get(&mut other, "me");
    let mut idle = Session::login(second, "admin");
    client.call(
        "DELETE",
        "me/other-sessions",
        json!({"current_password":PASSWORD}),
        204,
    );
    other.call("GET", "me", Null, 401);
    other.call("GET", "me/activity", Null, 401);
    idle.call("GET", "me", Null, 401);
    get(&mut Session::login(second, "admin"), "me");
    assert!(
        get(client, "me")["abilities"]
            .as_array()
            .unwrap()
            .contains(&json!("admin.media.view"))
    );
}
pub(super) fn register(client: &mut Session, peer: &mut Session, role: u64, db: &Database) -> u64 {
    let account = json!({"name":"新成员","email":"new@example.test","role_id":role,"password":PASSWORD,"password_confirmation":PASSWORD});
    let security = "settings/ui_security";
    let changes = |state: &Value| json!({"original":state["values"],"revision":state["revision"]});
    let policy = get(client, security);
    assert_eq!(policy["values"]["allow_registration"], true);
    client.call(
        "PATCH",
        security,
        updated(
            &changes(&policy),
            json!({"values":{"allow_registration":false}}),
        ),
        204,
    );
    let disabled = get(peer, security);
    assert_eq!(disabled["values"]["allow_registration"], false);
    peer.call(
        "POST",
        "settings/ui_security/reset/allow_registration",
        changes(&policy),
        409,
    );
    peer.call(
        "POST",
        "settings/ui_security/reset/allow_registration",
        changes(&disabled),
        204,
    );
    let policy = get(client, security);
    assert_eq!(policy["values"]["allow_registration"], true);
    assert_eq!(policy["values"]["password_composition"], "length");
    assert_eq!(get(peer, "me")["password_composition"], "length");
    client.call(
        "PATCH",
        security,
        updated(
            &changes(&policy),
            json!({"values":{"password_composition":"strong"}}),
        ),
        204,
    );
    peer.call("POST", MEMBERS, account.clone(), 422);
    assert_eq!(get(peer, "me")["password_composition"], "strong");
    peer.call(
        "PATCH",
        security,
        updated(&changes(&policy), json!({"values":{"attempts":3}})),
        409,
    );
    assert_eq!(
        one(
            db,
            "SELECT COUNT(*) FROM users WHERE email='new@example.test'"
        ),
        "0"
    );
    let changed = get(peer, security);
    peer.call(
        "POST",
        "settings/ui_security/reset/password_composition",
        changes(&changed),
        204,
    );
    let member = insert(client, MEMBERS, account.clone());
    assert_eq!(get(client, "me")["password_composition"], "length");
    assert_eq!(
        one(
            db,
            "SELECT COUNT(*) FROM users WHERE created_at IS NOT NULL AND updated_at IS NOT NULL"
        ),
        "1"
    );
    for sort in ["created_at", "-created_at"] {
        let list = get(client, &format!("{MEMBERS}?sort={sort}"));
        assert_eq!(list["has_created_at"], true);
        assert_eq!(list["items"][0]["id"], member);
        assert!(!list["items"][0]["created_at"].is_null() && list["items"][0]["created_at"] != "");
        assert_eq!(list["items"][1].get("created_at"), Some(&Null));
    }
    client.call("GET", "roles/members?sort=password", Null, 422);
    let page = client.envelope(
        "GET",
        "roles/members?sort=-created_at&per_page=1&page=2",
        Null,
        200,
    );
    assert_eq!(ids(&page["data"]["items"]), [2]);
    assert_eq!(
        ["page", "per_page", "total", "total_pages"].map(|k| page["meta"][k].as_u64().unwrap()),
        [2, 1, 2, 2]
    );
    assert_eq!(
        client.envelope("GET", "roles/members?status=granted&per_page=1", Null, 200)["meta"]["total"],
        1
    );
    let login = json!({"login":account["email"]});
    assert_eq!(
        client.call(
            "POST",
            &format!("{LOOKUP}?role={role}&status=granted"),
            login.clone(),
            200
        )["items"][0]["id"],
        member
    );
    assert_eq!(
        client.envelope(
            "POST",
            "roles/members/lookup?status=suspended",
            login.clone(),
            200
        )["meta"]["total"],
        0
    );
    assert_eq!(
        client.envelope("POST", LOOKUP, json!({"login":"writer@example.test"}), 200)["meta"]["total"],
        0
    );
    client.call("POST", LOOKUP, json!({"login":" "}), 422);
    client.call(
        "POST",
        LOOKUP,
        updated(&login, json!({"field":"password"})),
        422,
    );
    for bad in ["0", "101", "abc", "1&page=18446744073709551615"] {
        client.call("GET", &format!("{MEMBERS}?per_page={bad}"), Null, 422);
    }
    client.call("POST", MEMBERS, account, 409);
    member
}
pub(super) fn suspend(
    client: &mut Session,
    created: &mut Session,
    member: u64,
    role: u64,
    site: &Site,
    export: bool,
) {
    let path = "roles/members/suspensions";
    let targets = json!({"ids":[member,2]});
    let total = |actor: &mut Session| {
        actor.envelope("GET", "roles/members?status=suspended", Null, 200)["meta"]["total"]
            .as_u64()
            .unwrap()
    };
    for _ in 0..2 {
        client.call("PUT", path, targets.clone(), 204);
    }
    created.call("GET", "me", Null, 403);
    assert_eq!(total(client), 2);
    let can_export = get(client, "me")["abilities"]
        .as_array()
        .unwrap()
        .contains(&json!("admin.users.export"));
    if export {
        assert!(can_export, "缺少成员导出能力");
    }
    if can_export {
        client.call(
            "POST",
            "roles/members/export",
            json!({"ids":[1,member]}),
            403,
        );
        let sheet = export::download(client, MEMBERS, "", &targets.to_string(), "members");
        for term in ["Writer", "新成员", "验收角色", "suspended"] {
            assert!(sheet.contains(term));
        }
        assert!(!sheet.contains("@example.test"));
    }
    client.call("DELETE", path, json!({"ids":[member,1]}), 403);
    client.call("DELETE", path, json!({"ids":[member,999]}), 404);
    assert_eq!(total(client), 2);
    for _ in 0..2 {
        client.call("DELETE", path, targets.clone(), 204);
    }
    assert_eq!(total(client), 0);
    get(created, "me");
    client.call(
        "PATCH",
        &format!("{MEMBERS}/{member}"),
        json!({"name":"改名后"}),
        204,
    );
    assert_eq!(get(created, "me/profile")["name"], "改名后");
    let password = devices::reset(site, member);
    created.call("GET", "me", Null, 401);
    get(created, "session");
    created.call(
        "POST",
        "login",
        json!({"email":"new@example.test","password":password}),
        200,
    );
    get(created, "me");
    client.call("DELETE", &format!("roles/{role}/users/{member}"), Null, 204);
    assert_eq!(
        client.envelope("POST", LOOKUP, json!({"login":"new@example.test"}), 200)["meta"]["total"],
        0
    );
    created.call("GET", "me", Null, 403);
}
