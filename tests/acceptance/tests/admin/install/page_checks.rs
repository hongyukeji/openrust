//! 用正式应用入口逐页核对授权。页面目录、浏览器和业务动作各有独立断言。
use super::*;

// 第三列表示只授予后台准入的账号可以读取该入口。写入权限单独检查。
const READS: &[(&str, &str, bool)] = &[
    ("W01", "dashboard", true),
    ("W02", "dashboard", true),
    ("B01", "blog-articles", false),
    ("B02", "blog-reviews", false),
    ("B03", "blog-comments", false),
    ("B04", "blog-categories", false),
    ("B05", "blog-tags", false),
    ("B06", "forum-boards", false),
    ("B07", "forum-topics", false),
    ("B08", "forum-replies", false),
    ("B09", "forum-reports", false),
    ("B10", "forum-appeals", false),
    ("U01", "roles/members", false),
    ("U02", "roles/groups", false),
    ("U03", "roles", false),
    ("U04", "permissions", false),
    ("U05", "menus?pages=1", true),
    ("U06", "roles/scopes", false),
    ("U07", "organization", false),
    ("U08", "organization", false),
    ("U09", "organization", false),
    ("U10", "organization/users?with_assignments=1", false),
    ("S01", "settings/website", false),
    ("S02", "settings/ui_brand", false),
    ("S03", "settings/ui_security", false),
    ("S04", "settings/ui_uploads", false),
    ("S05", "settings/ui_mail", false),
    ("S06", "settings", true),
    ("S07", "dashboard/dictionaries", false),
    ("S08", "dashboard/dictionaries", false),
    ("S09", "media", false),
    ("S10", "announcements", false),
    ("S11", "message-templates", false),
    ("S12", "deliveries/templates", false),
    ("S13", "deliveries", false),
    ("S14", "team-tasks", false),
    ("S15", "transfers", false),
    ("J01", "audit?event=admin.api.login", false),
    ("J02", "audit", false),
    ("J03", "audit/risks", false),
    ("J04", "audit/exceptions", false),
    ("M01", "roles/members/2/devices", false),
    ("M02", "dashboard/queue", false),
    ("M03", "dashboard/failures", false),
    ("M04", "dashboard/batches", false),
    ("M05", "dashboard/schedule", false),
    ("M06", "dashboard/cache", false),
    ("M07", "dashboard/system", false),
    ("M08", "dashboard/system", false),
    ("T02", "dashboard/schema", false),
    ("T03", "dashboard/routes", false),
    ("T04", "dashboard/api-docs", false),
    ("T05", "dashboard/api-console", false),
    ("T06", "dashboard/packages", false),
    ("T07", "settings", true),
];

fn sign_in<'a>(host: &'a Host, email: &str) -> Client<'a> {
    let mut client = Client::new(host);
    let before = client.get("session");
    let session = client.call(
        "POST",
        "login",
        200,
        json!({"email":email,"password":"admin-session-fixture"}),
        text(&before["csrf_token"]),
    );
    client.token = text(&session["data"]["csrf_token"]).to_owned();
    assert_ne!(before["csrf_token"], client.token);
    client
}

#[test]
fn page_authorization_matrix() {
    let _lock = LOCK.lock().unwrap_or_else(|error| error.into_inner());
    let src = source();
    let bin = build(&src, &["admin", "blog", "cms", "forum"]);
    let scratch = Scratch::new("r7-page-actions");
    let host = Host::new(
        &scratch,
        &bin,
        Mode {
            local_catalog: true,
            sessions: true,
            queue: true,
            modules: &["blog", "cms", "forum"],
            ..Mode::default()
        },
    );
    host.install();
    host.sql("INSERT INTO users(name,email,password) SELECT 'Peer','peer@example.test',password FROM users WHERE id=1");
    host.cli(&["admin:user", "3"]);
    let server = Server::start(&host);
    let guest = Client::new(&host);
    let admin = sign_in(&host, "admin@example.test");
    let role = admin.insert(
        "roles",
        json!({"name":"Page reader","abilities":["admin.access"]}),
    );
    admin.write("PUT", &format!("roles/{role}/users/2"), 204, json!({}));
    let reader = sign_in(&host, "reader@example.test");

    let pages = admin.get("dashboard/pages");
    let declared: std::collections::BTreeSet<_> =
        array(&pages).iter().map(|row| text(&row["id"])).collect();
    let mapped: std::collections::BTreeSet<_> =
        READS.iter().map(|&(id, _, _)| id).chain(["T01"]).collect();
    assert_eq!(declared.len(), 56);
    assert_eq!(mapped, declared);
    assert_eq!(READS.len() + 1, declared.len());

    for &(id, uri, limited_can_read) in READS {
        assert!(
            array(&pages)
                .iter()
                .any(|page| page["id"] == id && page["connected"] == true),
            "{id}"
        );
        println!("R7 检查 {id} GET {uri}");
        let data = admin.get(uri);
        assert!(data.is_object() || data.is_array(), "{id} {uri}");
        guest.deny(uri, 401);
        let limited = if limited_can_read {
            let projected = reader.get(uri);
            assert!(projected.is_object() || projected.is_array(), "{id} {uri}");
            200
        } else {
            reader.deny(uri, 403);
            403
        };
        println!("R7 通过 {id} GET {uri} 管理员=200 访客=401 有限角色={limited}");
    }

    let settings = reader.get("settings");
    assert_eq!(settings, json!([]));
    reader.deny("settings/ui_brand", 403);
    let navigation = reader.get("menus?pages=1");
    let menu: Vec<_> = array(&navigation)
        .iter()
        .map(|item| text(&item["resource"]))
        .collect();
    assert!(menu.contains(&"notifications"));
    for restricted in [
        "audit",
        "blog-articles",
        "roles",
        "@features",
        "@member-sessions",
    ] {
        assert!(
            !menu.contains(&restricted),
            "仅准入账号不应导航到 {restricted}"
        );
    }
    reader.write("PUT", "menus", 403, json!({}));
    assert_eq!(reader.get("me/team-tasks"), json!([]));
    reader.write("POST", "team-tasks", 403, json!({}));
    reader.write("POST", "dashboard/generator", 403, json!({"model":"User"}));
    admin.write(
        "POST",
        "dashboard/generator",
        422,
        json!({"model":"MissingModel"}),
    );
    admin.deny("dashboard/schema/unregistered", 404);
    println!("R7 通过 T01 生成预览权限=403 未登记模型=422");

    runtime_switch(&admin, &reader);
    personal(&host, &guest, &admin, &reader);
    server.shutdown();
}

fn runtime_switch(admin: &Client, reader: &Client) {
    let path = "settings/ui_uploads";
    let catalog = admin.get("settings");
    let uploads = find(&catalog, "group", "ui_uploads");
    assert!(array(&uploads["switches"]).contains(&json!("png")));
    let initial = admin.get(path);
    assert_eq!(initial["values"]["png"], true);
    let change = json!({"original":initial["values"],"revision":initial["revision"],
        "values":{"png":false}});
    reader.write("PATCH", path, 403, change.clone());
    admin.write("PATCH", path, 204, change.clone());
    admin.write("PATCH", path, 409, change);
    assert!(!array(&admin.get("media/policy")["extensions"]).contains(&json!("png")));
    let current = admin.get(path);
    let reset = json!({"original":current["values"],"revision":current["revision"]});
    admin.write(
        "POST",
        "settings/ui_uploads/reset/unregistered",
        404,
        reset.clone(),
    );
    admin.write("POST", "settings/ui_uploads/reset/png", 204, reset);
    assert_eq!(admin.get(path)["values"], initial["values"]);
    assert!(array(&admin.get("media/policy")["extensions"]).contains(&json!("png")));
    for event in [
        "admin.api.settings.ui_uploads.update",
        "admin.api.settings.ui_uploads.reset_parameter",
    ] {
        let audit = admin.get(&format!("audit?event={event}&status=204"));
        assert_eq!(array(&audit["items"]).len(), 1, "{event}");
    }
    println!("R7 通过 T07 登记、停用、恢复 PNG 并核对审计，越权=403 旧版本=409 未登记=404");
}

fn personal(host: &Host, guest: &Client, admin: &Client, reader: &Client) {
    let before = guest.get("session");
    guest.call(
        "POST",
        "login",
        401,
        json!({"email":"admin@example.test","password":"incorrect-fixture-password"}),
        text(&before["csrf_token"]),
    );
    assert_eq!(admin.get("me")["id"], 1);
    assert_eq!(reader.get("me")["id"], 2);
    println!("R7 通过 L01 合法会话轮换，错误凭据=401");
    sign_in(host, "admin@example.test").logout_and_check_previous_session();
    println!("R7 通过 L02 退出并重放旧会话=401");
    admin.deny("dashboard/pages/unknown", 404);
    println!("R7 通过 L03 未知页面编号=404");

    for (id, uri) in [
        ("P01", "me/profile"),
        ("P03", "me/devices"),
        ("P05", "me/activity"),
        ("P07", "notifications"),
    ] {
        assert!(!admin.get(uri).is_null(), "{id}");
        assert!(!reader.get(uri).is_null(), "{id}");
        guest.deny(uri, 401);
        println!("R7 通过 {id} 本人读取 GET {uri}=200 访客=401");
    }
    let personal = reader.get("me/profile");
    assert_ne!(personal, admin.get("me/profile"));
    reader.deny("roles/members/1/devices", 403);
    let data = json!({"current_password":"incorrect-fixture-password",
        "password":"New-Fixture-Password42","password_confirmation":"New-Fixture-Password42"});
    reader.write("PUT", "me/password", 422, data);
    assert_eq!(reader.get("me")["id"], 2);
    println!("R7 通过 P02 错误当前密码=422 原会话有效");

    let id = admin.insert(
        "todos",
        json!({"title":"R7 personal record","content":"Owner only","priority":"normal","status":"pending"}),
    );
    let item = format!("todos/{id}");
    assert_eq!(admin.get(&item)["content"], "Owner only");
    reader.deny(&item, 403);
    let peer = sign_in(host, "peer@example.test");
    peer.deny(&item, 404);
    peer.write("DELETE", &item, 404, json!({}));
    assert_eq!(admin.get(&item)["content"], "Owner only");
    println!("R7 通过 P04 创建读回=201/200 仅后台准入=403 同权限账号跨所有者读写=404");
}
