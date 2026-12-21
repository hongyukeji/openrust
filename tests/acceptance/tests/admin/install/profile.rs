use super::*;
pub(super) fn features(c: &Client, context: &mut Value) {
    if c.host.mode.page {
        let content = c.raw(
            "GET",
            "/admin/briefing",
            &[if c.host.mode.api { 404 } else { 200 }],
            Null,
            "",
        );
        if !c.host.mode.api {
            let html = String::from_utf8(content).unwrap();
            assert!(
                html.contains("<title>编辑部</title>") && html.contains("data-primary=\"#00796b\"")
            );
        }
        let listed = || {
            array(&c.get("menus"))
                .iter()
                .any(|i| i["resource"] == "briefing")
        };
        assert!(listed());
        assert_eq!(
            c.get("schemas/briefing")["blocks"],
            json!([{"type":"details","title":"当前账号","items":[["用户编号","1"]]}])
        );
        c.host
            .sql("DELETE FROM admin_role_permissions WHERE ability='admin.pages.briefing.view'");
        c.deny("schemas/briefing", 403);
        assert!(!listed());
    }
    assert!(
        array(&c.get("me")["abilities"])
            .iter()
            .any(|a| a == "admin.users.export")
    );
    let packages = c.get("dashboard/packages");
    let packages = array(&packages)
        .iter()
        .map(|p| text(&p["name"]))
        .collect::<Vec<_>>();
    assert_eq!(
        packages.iter().filter(|&&p| p == "openrust-admin").count(),
        1
    );
    assert!(!packages.contains(&"module-admin"));
    for name in [
        "openrust-settings",
        "openrust-activitylog",
        "openrust-sms",
        "openrust-horizon",
        "openrust-pulse",
        "openrust-telescope",
    ] {
        assert!(packages.contains(&name), "{name}");
    }
    if c.host.mode.inbox {
        let messages = c.get("notifications?unread=1");
        let [msg] = array(&messages) else {
            panic!("预期一条未读通知")
        };
        assert_eq!(msg["title"], "后台任务完成");
        assert!(msg.get("internal").is_none());
        c.write(
            "PUT",
            &format!("notifications/{}/read", text(&msg["id"])),
            204,
            json!({}),
        );
        assert_eq!(c.get("notifications?unread=1"), json!([]));
    } else {
        assert_eq!(c.get("notifications"), json!([]));
    }
    let audit = c.get("audit?event=admin.api.login");
    if !c.host.mode.fortify {
        let entry = &audit["items"][0];
        assert_eq!(entry["event"], "admin.api.login");
        assert_eq!(entry["actor"], "1");
        assert_eq!(entry["status"], 200);
        assert_eq!(entry["ip"], "127.0.0.1");
        let last = || {
            c.get("roles/members?search=2")["items"][0]
                .get("last_login")
                .unwrap()
                .clone()
        };
        assert_eq!(last(), Null);
        let role = json!([[context["role"]]]);
        let h = c.host;
        h.change(
            "INSERT INTO admin_role_permissions(role_id,ability) VALUES (?,'admin.access')",
            &role,
        );
        h.change(
            "INSERT INTO admin_role_users(role_id,user_id) VALUES (?,2)",
            &role,
        );
        let reader = Client::new(h);
        let guest = reader.get("session");
        let response = reader.call(
            "POST",
            "login",
            200,
            updated(
                &context["credentials"],
                json!({"email":"reader@example.test"}),
            ),
            text(&guest["csrf_token"]),
        );
        reader.deny("audit?event=admin.api.login&actor=2", 403);
        reader.deny("me/activity?actor=1", 422);
        let personal = reader.get("me/activity");
        assert!(array(&personal["items"]).iter().all(|r| r["actor"] == "2"));
        assert!(
            array(&personal["items"])
                .iter()
                .any(|r| r["event"] == "admin.api.login")
        );
        if h.mode.sessions {
            assert_eq!(
                h.db()
                    .execute(
                        "UPDATE sessions SET user_id=2,user_agent='foreign device' WHERE user_id=1",
                        []
                    )
                    .unwrap(),
                1
            );
            let devices = reader.get("me/devices");
            let [own] = array(&devices["items"]) else {
                panic!("设备列表发生串读")
            };
            assert_eq!(own["current"], true);
            h.sql("UPDATE sessions SET user_id=1 WHERE user_agent='foreign device'");
        }
        reader.call(
            "POST",
            "logout",
            204,
            json!({}),
            text(&response["data"]["csrf_token"]),
        );
        h.change(
            "DELETE FROM admin_role_users WHERE role_id=? AND user_id=2",
            &role,
        );
        h.change(
            "DELETE FROM admin_role_permissions WHERE role_id=? AND ability='admin.access'",
            &role,
        );
        let history = c.get("audit?event=admin.api.login&actor=2");
        context["history"] = history["items"].clone();
        let [login] = array(&history["items"]) else {
            panic!("登录事件数量有误")
        };
        assert_eq!(login["ip"], "127.0.0.1");
        assert_eq!(
            last(),
            json!({"created_at":login["created_at"],"ip":"127.0.0.1"})
        );
    }
    for secret in [
        text(&context["credentials"]["email"]),
        text(&context["credentials"]["password"]),
        &c.token,
    ] {
        assert!(!audit.to_string().contains(secret), "登录审计含有敏感数据");
    }
}
pub(super) fn revoke(c: &Client, context: &Value) {
    c.host.sql("DELETE FROM admin_role_users");
    let a = &context["access"];
    for url in [
        "me",
        "me/devices",
        text(&a["roster"]),
        text(&a["companyRoster"]),
        text(&a["users"]),
        "todos",
        "audit",
        "settings/ui_brand",
        "settings/website",
    ] {
        c.deny(url, 403);
    }
    c.write("DELETE", "me/devices", 403, json!({}));
    for key in ["leader", "companyLeader"] {
        c.write(
            "PUT",
            text(&a[key]),
            403,
            json!({"leader_id":0,"original":0}),
        );
    }
    c.write(
        "PUT",
        text(&context["primary"]),
        403,
        context["selectPost"].clone(),
    );
    c.write("PATCH", text(&context["jobs"]), 403, a["newJob"].clone());
    c.write("PUT", text(&a["department"]), 403, json!({"enabled":false}));
    c.write(
        "PUT",
        text(&a["switch"]),
        403,
        json!({"original":a["first"]}),
    );
    for key in ["company", "position"] {
        c.write("PUT", text(&a[key]), 403, json!({"enabled":false}));
    }
    c.write("POST", "dashboard/schedule/pause", 403, json!({}));
    c.write("POST", "logout", 204, json!({}));
    c.deny("me", 401);
}
pub(super) fn personal(c: &Client, ctx: &Value) {
    if c.host.mode.settings {
        assert_eq!(c.get("settings")[0]["editable"], true);
        let path = "settings/site";
        assert_eq!(c.get(path)["resettable"], false);
        c.write("POST", "settings/site/reset", 404, json!({}));
        let initial = c.get(path)["values"].take();
        exact_keys(&initial, &["title", "registration_enabled"]);
        let change =
            json!({"original":initial,"values":{"title":"示例网站","registration_enabled":true}});
        c.write("PATCH", path, 204, change.clone());
        c.write("PATCH", path, 409, change.clone());
        assert_eq!(c.get(path)["values"], change["values"]);
    }
    let menus = c.get("menus");
    let todos = find(&menus, "resource", "todos");
    assert_eq!(todos["personal"], true);
    assert_eq!(todos["personal_tasks"], true);
    assert_eq!(c.get("dashboard")["counts"]["todos"], 0);
    let entry = json!({"title":"检查首装","content":"- [ ] 复核菜单","priority":"urgent","status":"pending"});
    let path = format!("todos/{}", c.insert("todos", entry.clone()));
    c.write("PATCH", &path, 200, json!({"status":"done"}));
    assert_eq!(c.get(&path)["content"], entry["content"]);
    assert_eq!(c.read("todos?filter%5Bstatus%5D=done")["meta"]["total"], 1);
    c.write("PATCH", &path, 200, json!({"status":"pending"}));
    if std::env::var_os("TEST_ADMIN_PREVIEW_PORT").is_some() {
        println!("{}/admin", c.host.base);
        std::thread::sleep(Duration::from_secs(180));
    }
    let h = c.host;
    h.sql("DELETE FROM admin_role_permissions WHERE ability IN ('admin.queue.view','admin.users.manage','admin.dictionaries.manage')");
    let dict = "dashboard/dictionaries";
    c.deny(dict, 403);
    c.write("POST",dict,403,json!({"code":"channels","label":"渠道","enabled":true,"entries":[{"value":"web","label":"网页","enabled":true}]}));
    c.deny("roles/groups", 403);
    assert_eq!(c.get("roles/scopes")["can_filter_groups"], false);
    let mut input =
        json!({"name":"Editors","code":"Editorial","description":"Team","enabled":true});
    if !h.mode.modules.is_empty() {
        let forum = h.mode.modules.contains(&"forum");
        let resource = if forum {
            "forum-topics"
        } else {
            "blog-articles"
        };
        c.deny(
            &format!(
                "roles/scopes/preview/1?operation=read&resource={resource}&group_id={}",
                ctx["archive"]
            ),
            403,
        );
        input = json!({"title":"模块示例","content":"测试正文"});
        if forum {
            input["kind"] = json!("discussion");
        } else {
            input["summary"] = json!("简述");
        }
    }
    c.write("POST", "roles/groups", 403, input);
    c.write(
        "POST",
        &format!("roles/groups/{}/transfer/{}", ctx["group"], ctx["archive"]),
        403,
        json!({"ids":[1]}),
    );
    for page in ["U02", "M02"] {
        assert_eq!(
            c.get(&format!("dashboard/pages/{page}"))["connected"],
            false
        );
    }
    h.sql("DELETE FROM admin_role_permissions WHERE ability IN ('admin.menus.manage','admin.settings.website.update','admin.settings.ui_security.update','admin.settings.ui_uploads.update','admin.settings.ui_mail.update')");
    let admin = json!([[ctx["adminRole"]]]);
    h.change(
        "DELETE FROM admin_role_permissions WHERE role_id=? AND ability='admin.roles.manage'",
        &admin,
    );
    c.deny("roles/scopes/users", 403);
    h.change(
        "INSERT INTO admin_role_permissions(role_id,ability) VALUES (?,'admin.roles.manage')",
        &admin,
    );
    h.change(
        "UPDATE admin_roles SET name='delegated-manager' WHERE id=?",
        &admin,
    );
    c.deny("roles/scopes/users", 403);
    h.change(
        "UPDATE admin_roles SET name='administrator' WHERE id=?",
        &admin,
    );
    c.write(
        "PATCH",
        "settings/ui_mail",
        403,
        updated(
            &snapshot(&ctx["savedMail"]),
            json!({"values":ctx["savedMail"]["values"]}),
        ),
    );
    let draft =
        json!({"original":ctx["baseline"],"values":{"directory":"news","max_kib":1,"png":false}});
    c.write("POST", "settings/ui_uploads/test", 403, draft.clone());
    c.write("PATCH", "settings/ui_uploads", 403, draft);
    let path = "settings/ui_security";
    let current = c.get(path)["values"].take();
    c.write(
        "PATCH",
        path,
        403,
        json!({"original":current,"values":{"login_mode":"configured"}}),
    );
    assert_eq!(c.get(path)["values"], current);
    c.write(
        "POST",
        "settings/ui_security/reset/attempts",
        403,
        snapshot(&ctx["same"]),
    );
    c.write(
        "POST",
        "settings/ui_security/reset",
        403,
        json!({"original":current}),
    );
    let current = c.get("settings/website");
    c.write(
        "POST",
        "settings/website/reset",
        403,
        json!({"original":current["values"]}),
    );
    c.deny("dashboard/pages", 403);
    c.deny("dashboard/pages/M02", 403);
    if !h.mode.fortify {
        devices(c, &ctx["credentials"]);
    }
}
fn exact_keys(row: &Value, keys: &[&str]) {
    assert_eq!(row.as_object().unwrap().len(), keys.len());
    for key in keys {
        assert!(row.get(*key).is_some());
    }
}
fn devices(c: &Client, credentials: &Value) {
    let mut peer = Client::new(c.host);
    peer.agent = "Shared guard fixture".to_string();
    let guest = peer.get("session");
    peer.call(
        "POST",
        "login",
        200,
        credentials.clone(),
        text(&guest["csrf_token"]),
    );
    let path = "me/devices";
    let data = c.get(path);
    assert_eq!(data["listed"], c.host.mode.sessions);
    let devices = array(&data["items"]);
    assert_eq!(devices[0]["current"], true);
    let mut keys = vec!["current", "ip", "agent", "last_activity"];
    exact_keys(&devices[0], &keys);
    keys.push("device");
    for device in &devices[1..] {
        exact_keys(device, &keys);
        assert_eq!(text(&device["device"]).len(), 64);
    }
    assert_eq!(devices.iter().filter(|d| d["current"] == true).count(), 1);
    if c.host.mode.sessions {
        assert!(devices.len() >= 2);
        assert!(devices[1..].iter().all(|v| number(&v["last_activity"]) > 0));
        let selected = find(&data["items"], "agent", &peer.agent);
        let db = c.host.db();
        let (id,original):(String,String)=db.query_row("SELECT id,payload FROM sessions WHERE user_agent='Shared guard fixture' AND user_id=1",[],|r|Ok((r.get(0)?,r.get(1)?))).unwrap();
        assert!(!data.to_string().contains(&id));
        let mut attrs: Value = serde_json::from_slice(&B64.decode(&original).unwrap()).unwrap();
        attrs["login_secondary"] = json!(2);
        let mixed = B64.encode(attrs.to_string());
        assert_eq!(
            db.execute("UPDATE sessions SET payload=? WHERE id=?", [&mixed, &id])
                .unwrap(),
            1
        );
        c.write(
            "DELETE",
            path,
            404,
            json!({"device":selected["device"],"current_password":credentials["password"]}),
        );
        assert!(
            find(&c.get(path)["items"], "agent", &peer.agent)
                .get("device")
                .is_none()
        );
        assert_eq!(
            db.execute(
                "UPDATE sessions SET payload=? WHERE id=? AND payload=?",
                [original, id, mixed]
            )
            .unwrap(),
            1
        );
    } else {
        assert_eq!(devices.len(), 1);
    }
    c.write(
        "DELETE",
        "me/other-sessions",
        422,
        json!({"current_password":"invalid"}),
    );
    c.write(
        "DELETE",
        "me/other-sessions",
        204,
        json!({"current_password":credentials["password"]}),
    );
    assert_eq!(array(&c.get(path)["items"]).len(), 1);
    assert_eq!(
        c.get("audit?event=admin.api.other-sessions.destroy")["items"][0]["status"],
        204
    );
    peer.deny(path, 401);
}
