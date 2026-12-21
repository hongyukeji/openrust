use super::*;
const SECURITY: &str = "settings/ui_security";
const MAIL: &str = "settings/ui_mail";
const SEND: &str = "settings/ui_mail/send-test";
pub(super) fn setup(c: &Client, ctx: &mut Value) {
    let sms = c.get("settings/ui_sms");
    assert!(
        array(&sms["context"]["profiles"])
            .iter()
            .all(|p| array(p).len() == 2 && p[1] != "log")
    );
    c.write(
        "PATCH",
        "settings/ui_sms",
        422,
        updated(
            &snapshot(&sms),
            json!({"values":{"enabled":true,"profile":"log"}}),
        ),
    );
    let mail = c.get(MAIL);
    assert_eq!(
        find(&mail["fields"], "name", "from_address")["kind"],
        "email"
    );
    assert_eq!(
        mail["values"],
        json!({"enabled":false,"from_address":"default@example.test","from_name":"Host"})
    );
    let h = c.host;
    let admin = number(&ctx["adminRole"]);
    let revision = json!({"revision":mail["revision"]});
    if h.mode.api {
        c.write("POST", SEND, 409, revision);
    } else {
        h.sql("DELETE FROM admin_role_permissions WHERE ability='admin.settings.ui_mail.update'");
        c.write("POST", SEND, 403, revision);
        h.change("INSERT INTO admin_role_permissions(role_id,ability) VALUES (?,'admin.settings.ui_mail.update')",&json!([[admin]]));
    }
    for invalid in [
        json!({"from_address":"invalid"}),
        json!({"password":"not-allowed"}),
        json!({"host":"not-allowed"}),
    ] {
        c.write(
            "PATCH",
            MAIL,
            422,
            updated(&snapshot(&mail), json!({"values":invalid})),
        );
    }
    let sender = json!({"enabled":true,"from_name":"Editorial","from_address":"team@example.test"});
    c.write(
        "PATCH",
        MAIL,
        204,
        updated(&snapshot(&mail), json!({"values":sender})),
    );
    let saved = c.get(MAIL);
    assert_eq!(saved["values"], sender);
    let message = json!({"revision":saved["revision"]});
    c.write(
        "POST",
        SEND,
        422,
        updated(&message, json!({"to":"reader@example.test"})),
    );
    h.mail.empty();
    if !h.mode.browser {
        c.write(
            "POST",
            SEND,
            if h.mode.api { 502 } else { 204 },
            message.clone(),
        );
    }
    *ctx = updated(
        ctx,
        json!({"security":endpoint(SECURITY),"mail":endpoint(MAIL),"savedMail":saved,"senderDefaults":mail["values"],"testMessage":message,"token":c.token}),
    );
    let security = c.get(SECURITY);
    let defaults = &security["values"];
    assert_eq!(
        *defaults,
        json!({"allow_registration":true,"password_min":6,"password_composition":"length","attempts":5,"decay_seconds":60,"session_minutes":0,"login_mode":"configured","password_login":true,"login_captcha":false,"email_code":false,"sms_code":false,"code_ttl":300,"code_interval":60,"code_daily":10,"code_attempts":5})
    );
    if !h.mode.fortify {
        assert_eq!(security["context"]["registration_routes"], json!([]));
        c.deny("/register", 404);
    }
    let change = updated(
        &snapshot(&security),
        json!({"values":{"allow_registration":false}}),
    );
    assert_eq!(h.db().execute("DELETE FROM admin_role_permissions WHERE role_id=? AND ability='admin.settings.ui_security.update'",[i64::try_from(admin).unwrap()]).unwrap(),1);
    c.write("PATCH", SECURITY, 403, change.clone());
    assert_eq!(&c.get(SECURITY)["values"], defaults);
    h.change("INSERT INTO admin_role_permissions(role_id,ability) VALUES (?,'admin.settings.ui_security.update')",&json!([[admin]]));
    c.write(
        "PATCH",
        SECURITY,
        422,
        updated(&change, json!({"values":{"allow_registration":"open"}})),
    );
    c.write("PATCH", SECURITY, 204, change);
    let closed = c.get(SECURITY);
    assert_eq!(
        closed["values"],
        updated(defaults, json!({"allow_registration":false}))
    );
    c.write(
        "POST",
        "settings/ui_security/reset/allow_registration",
        204,
        snapshot(&closed),
    );
    let first = c.get(SECURITY);
    assert_eq!(&first["values"], defaults);
    let invalid = |values: Value| {
        c.write(
            "PATCH",
            SECURITY,
            422,
            json!({"original":defaults,"values":values}),
        );
    };
    for minutes in [json!(-1), json!(1), json!(4), json!(1441), json!(true)] {
        invalid(json!({"session_minutes":minutes}));
    }
    for value in [
        json!({"password_login":false}),
        json!({"sms_code":true}),
        json!({"code_interval":15}),
        json!({"code_ttl":601}),
        json!({"code_attempts":6}),
        json!({"code_ttl":60,"code_interval":120}),
        json!({"code_daily":21}),
    ] {
        invalid(value);
    }
    assert_eq!(first["context"]["host_login"], h.mode.fortify);
    assert_eq!(
        first["parameters"]["attempts"],
        json!({"default":5,"overridden":false,"locked":false})
    );
    c.write(
        "PATCH",
        SECURITY,
        204,
        updated(&snapshot(&first), json!({"values":{"attempts":5}})),
    );
    let same = c.get(SECURITY);
    ctx["same"] = same.clone();
    assert_eq!(&same["values"], defaults);
    assert_eq!(same["parameters"]["attempts"]["overridden"], true);
    c.write(
        "PATCH",
        SECURITY,
        409,
        updated(&snapshot(&first), json!({"values":{"login_mode":"email"}})),
    );
    c.write(
        "POST",
        "settings/ui_security/reset/attempts",
        409,
        snapshot(&first),
    );
    c.write(
        "POST",
        "settings/ui_security/reset/attempts",
        204,
        snapshot(&same),
    );
    for value in [
        json!({"password_min":5}),
        json!({"password_min":33}),
        json!({"password_composition":"unknown"}),
        json!({"attempts":0}),
        json!({"decay_seconds":901}),
    ] {
        invalid(value);
    }
    for mode in ["phone", "none", "", "username_phone"] {
        invalid(json!({"login_mode":mode}));
    }
    let strict = updated(
        defaults,
        json!({"password_min":20,"password_composition":"strong","attempts":2,"decay_seconds":120,"login_mode":"email_username"}),
    );
    c.write(
        "PATCH",
        SECURITY,
        204,
        json!({"original":defaults,"values":strict}),
    );
    assert_eq!(
        c.get("session")["login_fields"],
        ctx["session"]["login_fields"]
    );
    assert_eq!(c.get("me")["password_min"], 20);
    assert_eq!(c.get("me")["password_composition"], "strong");
    if !h.mode.fortify {
        lockout(c, ctx);
    }
    assert!(
        array(&c.get("audit?event=admin.api.settings.ui_security.update")["items"])
            .iter()
            .any(|r| r["status"] == 204)
    );
    c.write(
        "POST",
        "settings/ui_security/reset",
        204,
        json!({"original":strict}),
    );
    assert_eq!(c.get("me")["password_min"], 6);
    assert_eq!(c.get("me")["password_composition"], "length");
}
fn lockout(c: &Client, ctx: &mut Value) {
    for (path, method, values) in [
        (
            "me/password",
            "PUT",
            json!({"current_password":ctx["credentials"]["password"]}),
        ),
        (
            "roles/members",
            "POST",
            json!({"name":"Example","email":"short@example.test","role_id":ctx["role"]}),
        ),
    ] {
        for weak in ["Example-123456", "ExampleWithoutSymbols1234"] {
            let rejected = c.write(
                method,
                path,
                422,
                updated(
                    &values,
                    json!({"password":weak,"password_confirmation":weak}),
                ),
            );
            assert!(rejected["errors"].get("password").is_some());
            assert!(!rejected.to_string().contains(weak));
        }
    }
    let denied = Client::new(c.host);
    let guest = denied.get("session");
    for status in [401, 401, 429] {
        denied.call(
            "POST",
            "login",
            status,
            json!({"email":"reader@example.test","password":"wrong"}),
            text(&guest["csrf_token"]),
        );
    }
    let failed = c.get("audit?event=admin.api.login")["items"][0].take();
    assert_eq!(failed["status"], 429);
    assert_eq!(failed.get("actor"), Some(&Null));
    assert_eq!(failed["ip"], "127.0.0.1");
    assert_eq!(
        c.get("audit?event=admin.api.login&actor=2")["items"],
        ctx["history"]
    );
    let stamp = number(&failed["created_at"]) / 1000;
    let limited = "audit?event=admin.api.login&status=429";
    assert_eq!(
        c.get(&format!(
            "{limited}&created_from={stamp}&created_before={}",
            stamp + 1
        ))["items"],
        json!([failed])
    );
    for extra in [
        format!("created_before={stamp}"),
        format!("created_from={}", stamp + 1),
        "actor=2".to_owned(),
    ] {
        assert_eq!(c.get(&format!("{limited}&{extra}"))["items"], json!([]));
    }
    for invalid in [
        "status=99",
        "status=600",
        "status=bad",
        "created_from=-1",
        "created_before=bad",
        "created_from=1&created_before=1",
    ] {
        c.deny(&format!("audit?{invalid}"), 422);
    }
    let records = c.get("audit?status=204");
    let next = number(&records["next"]);
    assert_eq!(array(&records["items"]).len(), 20);
    assert!(next > 0);
    let more = c.get(&format!("audit?status=204&before={next}"));
    assert!(
        array(&records["items"])
            .iter()
            .chain(array(&more["items"]))
            .all(|e| e["status"] == 204)
    );
    assert!(number(&more["items"][0]["id"]) < next);
    ctx["failedLogin"] = failed;
}
pub(super) fn finish(c: &Client, ctx: &Value) {
    let h = c.host;
    for kind in ["schedule", "queue"] {
        let url = format!("dashboard/{kind}");
        let state = c.get(&url);
        if kind == "queue" && h.queue() == "sync" {
            assert_eq!(state["connection"], "sync");
            assert_eq!(state["controllable"], false);
            c.write("POST", &format!("{url}/pause"), 409, json!({}));
            continue;
        }
        assert_eq!(state["paused"], false);
        if kind == "queue" {
            assert_eq!(state["sizes"]["pending"], 0);
            assert_eq!(state["connection"], "database");
        }
        for action in ["pause", "resume"] {
            c.write("POST", &format!("{url}/{action}"), 204, json!({}));
            assert_eq!(c.get(&url)["paused"], action == "pause");
            if kind == "schedule" {
                let out = h
                    .command()
                    .args(["artisan", "schedule:list", "--status-json"])
                    .output()
                    .unwrap();
                assert!(out.status.success());
                assert_eq!(
                    serde_json::from_slice::<Value>(&out.stdout).unwrap()["paused"],
                    action == "pause"
                );
            }
        }
        h.change(
            "DELETE FROM admin_role_permissions WHERE ability=?",
            &json!([[format!("admin.{kind}.control")]]),
        );
        c.get(&url);
        c.write("POST", &format!("{url}/pause"), 403, json!({}));
    }
    if h.mode.browser {
        for _ in 0..3 {
            c.raw(
                "POST",
                SEND,
                &[422, 429],
                updated(&ctx["testMessage"], json!({"to":"reader@example.test"})),
                &c.token,
            );
        }
    }
    c.write("POST", SEND, 429, ctx["testMessage"].clone());
    if h.mode.api {
        h.mail.empty();
    } else {
        let otp = h.mode.browser && !h.mode.fortify;
        let msg = h.mail.message(if otp { 2 } else { 1 }, usize::from(otp));
        assert_eq!(msg["To"][0]["Address"], "admin@example.test");
        assert_eq!(msg["From"]["Address"], "team@example.test");
        assert_eq!(msg["From"]["Name"], "Editorial");
        assert_eq!(msg["Subject"], "OpenRust Admin SMTP");
    }
    let audit = c.get("audit?event=admin.api.settings.ui_mail.send_test");
    assert!(
        array(&audit["items"])
            .iter()
            .any(|e| e["status"] == if h.mode.api { 502 } else { 204 })
    );
    assert!(!audit["items"].to_string().contains("example.test"));
    c.write(
        "POST",
        "settings/ui_mail/reset",
        204,
        snapshot(&ctx["savedMail"]),
    );
    assert_eq!(c.get(MAIL)["values"], ctx["senderDefaults"]);
}
