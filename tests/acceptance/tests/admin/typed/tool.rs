//! 以实际 OpenAPI 消费者和浏览器验证表单权限在同一会话中即时生效。
use super::{Host, Session, fixture, http, typescript};
use acceptance::{run, source};
use serde_json::{Value, Value::Null, json};
use std::{env, path::PathBuf, process::Command, sync::Mutex};
const PATH: &str = "pages/estimate/submit";
const SCHEMA: &str = "schemas/estimate";

pub(super) fn check(host: &Host, server: &http::Server, spec: &Value) {
    let op = &spec["paths"]["/pages/estimate/submit"]["post"];
    let permissions = ["admin.pages.estimate.view", "admin.pages.estimate.submit"];
    assert_eq!(op["x-required-abilities"], json!(permissions));
    let form = &op["requestBody"]["content"]["application/json"]["schema"];
    assert_eq!(form["required"], json!(["units"]));
    assert_eq!(form["properties"]["units"]["type"], "integer");
    let mut api = Session::login(server, "admin");
    let client = PathBuf::from(env::var_os("ADMIN_CLIENT_DIR").unwrap());
    typescript::verify(
        &client,
        server.address.port(),
        spec.to_string().as_bytes(),
        include_str!("../../../../admin/tool_client.mts"),
        &[],
    );
    assert_eq!(&api.call("GET", SCHEMA, Null, 200)["tool"]["form"], form);
    for bad in [
        json!({}),
        json!({"units":0}),
        json!({"units":100}),
        json!({"units":2,"actor_id":1}),
    ] {
        api.call("POST", PATH, bad, 422);
    }
    assert_eq!(
        api.call("POST", PATH, json!({"units":100,"note":"estimate"}), 200),
        json!([{"type":"statistic","title":"预计用量","value":"500"}])
    );
    let roles = host
        .db
        .column("SELECT id FROM admin_roles WHERE name='administrator'");
    let [role] = roles.as_slice() else {
        panic!("管理员角色不唯一")
    };
    let role = role.parse::<u64>().unwrap();
    let client = Mutex::new(api);
    let grant = |permission: &str| {
        host.db.fixture_write(&format!(
            "INSERT INTO admin_role_permissions(role_id,ability) VALUES({role},'{permission}')"
        ))
    };
    let bridge = fixture::Fixture::new();
    let (status, _) = bridge.respond(
        2,
        |i, request| {
            let mut api = client.lock().unwrap();
            let permission = permissions[1 - i];
            assert_eq!(request.method, "POST");
            assert_eq!(request.uri, format!("/{permission}"));
            if i == 1 {
                grant(permissions[1]);
            }
            host.db.fixture_write(&format!(
                "DELETE FROM admin_role_permissions WHERE role_id={role} AND ability='{permission}'"
            ));
            api.call("POST", PATH, json!({"units":2}), 403);
            if i == 0 {
                assert!(api.call("GET", SCHEMA, Null, 200).get("tool").is_none());
            } else {
                api.call("GET", SCHEMA, Null, 403);
                grant(permission);
            }
            fixture::Reply::json(json!({}))
        },
        || {
            run(
                Command::new("node")
                    .current_dir(source())
                    .arg("tests/admin/tool.mjs")
                    .arg(format!("http://localhost:{}/admin", server.address.port()))
                    .arg(bridge.url()),
                120,
            )
        },
    );
    assert!(status.success());
    assert_eq!(
        client
            .into_inner()
            .unwrap()
            .call("POST", PATH, json!({"units":2}), 200)[0]["value"],
        "10"
    );
}
