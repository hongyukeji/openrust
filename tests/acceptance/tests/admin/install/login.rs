use super::*;
fn challenge(c: &Client, session: &Value, credentials: &Value) -> (Value, String) {
    assert_eq!(session["login"], "/login");
    assert_eq!(session["challenge"], "/two-factor-challenge");
    let token = text(&session["csrf_token"]);
    c.call("POST", "login", 404, credentials.clone(), token);
    c.call("POST", "/login", 200, credentials.clone(), token);
    let active = c.get("session");
    let token = text(&active["csrf_token"]);
    assert_eq!(c.get("me/profile")["editable"], false);
    c.call(
        "POST",
        "/user/confirm-password",
        201,
        json!({"password":credentials["password"]}),
        token,
    );
    c.call(
        "POST",
        "/user/two-factor-authentication",
        200,
        json!({}),
        token,
    );
    let secret = c.get("/user/two-factor-secret-key");
    let codes = c.get("/user/two-factor-recovery-codes");
    assert_eq!(array(&codes).len(), 8);
    let code = otp::totp(text(&secret["secretKey"]), now() / 30);
    c.call(
        "POST",
        "/user/confirmed-two-factor-authentication",
        200,
        json!({"code":code}),
        token,
    );
    c.call("POST", "logout", 204, json!({}), token);
    let guest = c.get("session");
    let sign_in = |guest: &Value| {
        let result = c.call(
            "POST",
            text(&guest["login"]),
            200,
            credentials.clone(),
            text(&guest["csrf_token"]),
        );
        assert_eq!(result["data"]["two_factor"], true);
    };
    c.call(
        "POST",
        "login",
        404,
        credentials.clone(),
        text(&guest["csrf_token"]),
    );
    sign_in(&guest);
    let pending = c.get("session");
    assert_eq!(pending["allowed"], false);
    assert_eq!(pending["authenticated"], false);
    c.deny("me", 401);
    let path = text(&pending["challenge"]);
    let rejected = c.call(
        "POST",
        path,
        422,
        json!({"code":"invalid"}),
        text(&pending["csrf_token"]),
    );
    assert!(!array(&rejected["errors"]["code"]).is_empty());
    c.deny("roles", 401);
    let recover = |path: &str, status, key: usize| {
        c.call(
            "POST",
            path,
            status,
            json!({"recovery_code":codes[key]}),
            text(&c.get("session")["csrf_token"]),
        )
    };
    recover(path, 204, 0);
    let verified = c.get("session");
    assert_eq!(verified["allowed"], true);
    assert!(verified["csrf_token"] != pending["csrf_token"]);
    c.call(
        "POST",
        "logout",
        204,
        json!({}),
        text(&verified["csrf_token"]),
    );
    c.deny("me", 401);
    let guest = c.get("session");
    sign_in(&guest);
    let path = text(&guest["challenge"]);
    let replay = recover(path, 422, 0);
    assert!(!array(&replay["errors"]["recovery_code"]).is_empty());
    c.deny("me", 401);
    recover(path, 204, 1);
    (c.get("session"), text(&codes[2]).to_owned())
}
pub(super) fn authenticate(c: &mut Client, manage: bool) -> Option<Value> {
    let session = c.get("session");
    let token = text(&session["csrf_token"]);
    c.call("DELETE", "me/devices", 401, json!({}), token);
    let credentials = json!({"email":"admin@example.test","password":if c.host.mode.interactive{"Six!42"}else{"admin-session-fixture"}});
    c.call("POST", "login", 403, credentials.clone(), "");
    if c.host.mode.passkey {
        browser::launch(
            c,
            &json!({"base":c.host.base,"credentials":credentials,"manage":manage}),
            "tests/admin/passkey.mjs",
        );
        if manage {
            return None;
        }
    }
    let (login, browser_recovery) = if c.host.mode.fortify {
        let (login, recovery) = challenge(c, &session, &credentials);
        (login, Some(recovery))
    } else {
        (
            c.call("POST", "login", 200, credentials.clone(), token)["data"].take(),
            None,
        )
    };
    assert_eq!(login["allowed"], true);
    c.token = text(&login["csrf_token"]).to_owned();
    assert!(c.token != token);
    assert_eq!(
        login["host_methods"].get("two_factor").is_some(),
        c.host.mode.fortify
    );
    if c.host.mode.fortify {
        c.deny("roles/members/2/password", 404);
    } else {
        c.deny("roles/members/1/password", 403);
    }
    assert_eq!(c.get("me")["id"], 1);
    Some(json!({
        "session":session,"credentials":credentials,"login":login,
        "browserRecovery":browser_recovery
    }))
}
