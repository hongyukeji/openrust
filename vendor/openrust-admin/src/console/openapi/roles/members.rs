//! 成员列表只保证基本投影。登录标识、组织及设备信息由宿主与当前权限决定。
use super::{USERS, csrf_header, no_content, operation, query};
use serde_json::{Value, json};

fn body(mut op: Value, schema: Value) -> Value {
    op["requestBody"] = json!({"required":true,"content":{"application/json":{"schema":schema}}});
    op
}

fn directory(doc: &mut Value, id: &Value, pairs: &Value) {
    let status = json!({"type":"string","enum":["suspended","unassigned","granted"]});
    let ids = json!({"type":"array","items":id});
    let optional_text = json!({"type":["string","null"]});
    doc["components"]["schemas"]["AdminMember"] = json!({
        "type":"object","required":["id","name","status","role_ids","group_ids","suspended","can_export","can_suspend"],
        "properties":{
            "id":id,"name":{"type":"string"},"status":status,"role_ids":ids,"group_ids":ids,
            "suspended":{"type":"boolean"},"can_export":{"type":"boolean"},"can_suspend":{"type":"boolean"},
            "can_reset_password":{"type":"boolean"},"can_view_devices":{"type":"boolean"},
            "email":{"type":"string"},"username":optional_text,"phone":optional_text,"created_at":optional_text,
            "avatar_id":id,"last_login":{"type":["object","null"]},"assignments":{"type":"array","items":{"type":"object"}}
        }
    });
    doc["components"]["schemas"]["MemberDirectory"] = json!({
        "type":"object","required":["items","roles","groups","organization","manage_accounts","initial_roles","member_fields","initial_identifiers","has_created_at"],
        "properties":{
            "items":{"type":"array","items":{"$ref":"#/components/schemas/AdminMember"}},
            "roles":pairs,"initial_roles":ids,"groups":{"type":"array","items":{"type":"object","properties":{
                "id":id,"name":{"type":"string"},"code":{"type":"string"},"enabled":{"type":"boolean"}
            }}},
            "organization":{"type":["object","null"]},"manage_accounts":{"type":"boolean"},
            "member_fields":{"type":"array","items":{"type":"string"}},
            "initial_identifiers":{"type":["array","null"],"items":{"type":"string"}},"has_created_at":{"type":"boolean"}
        }
    });
    let mut list = operation(
        USERS,
        "200",
        json!({"$ref":"#/components/schemas/MemberDirectory"}),
        true,
    );
    list["parameters"] = json!([
        query("search", json!({"type":"string","minLength":1})),
        query("role", id.clone()),
        query("group_id", json!({"type":"integer","minimum":0})),
        query("assignment", json!({"type":"string"})),
        query("status", status),
        query("created_from", json!({"type":"string","format":"date"})),
        query("created_through", json!({"type":"string","format":"date"})),
        query(
            "sort",
            json!({"type":"string","enum":["created_at","-created_at"]})
        ),
        query("page", id.clone()),
        query(
            "per_page",
            json!({"type":"integer","minimum":1,"maximum":100})
        )
    ]);
    let mut lookup = list.clone();
    if let Some(parameters) = lookup["parameters"].as_array_mut() {
        parameters.extend(csrf_header().as_array().into_iter().flatten().cloned());
    }
    doc["paths"]["/roles/members"]["get"] = list;
    doc["paths"]["/roles/members/lookup"]["post"] = body(
        lookup,
        json!({
            "type":"object","required":["login"],"additionalProperties":false,
            "properties":{"login":{"type":"string","minLength":1,"maxLength":254}}
        }),
    );
}

pub(super) fn describe(doc: &mut Value, id: &Value, pairs: &Value) {
    directory(doc, id, pairs);
    let paths = &mut doc["paths"];
    let user = json!({"name":"user","in":"path","required":true,"schema":id});
    let handle = json!({"type":"string","pattern":"^[0-9a-f]{64}$","description":"仅限当前操作会话和目标成员的设备句柄"});
    let device = json!({"type":"object","required":["current","last_activity","ip","agent"],"properties":{
        "current":{"type":"boolean"},"last_activity":{"type":"integer"},"ip":{"type":["string","null"]},"agent":{"type":["string","null"]},"device":handle
    }});
    let mut read = operation(
        USERS,
        "200",
        json!({"type":"object","required":["listed","items"],"properties":{"listed":{"type":"boolean"},"items":{"type":"array","items":device}}}),
        false,
    );
    read["x-required-abilities"] = json!([USERS, "admin.sessions.view"]);
    let mut revoke = operation(
        USERS,
        "200",
        json!({"type":"object","required":["revoked","changed"],"properties":{"revoked":{"type":"integer"},"changed":{"type":"integer"}}}),
        false,
    );
    revoke["parameters"] = csrf_header();
    revoke["x-required-abilities"] = json!([USERS, "admin.sessions.view", "admin.sessions.revoke"]);
    let proof = json!({"type":"object","additionalProperties":false,"required":["current_password","devices"],"properties":{
        "devices":{"type":"array","minItems":1,"maxItems":100,"uniqueItems":true,"items":handle},
        "current_password":{"type":"string","format":"password","writeOnly":true}
    }});
    paths["/roles/members/{user}/devices"] =
        json!({"parameters":[user],"get":read,"delete":body(revoke,proof)});
    let update = json!({"type":"object","required":["name"],"additionalProperties":false,
        "properties":{"name":{"type":"string","minLength":1,"maxLength":100},"username":{"type":"string"},"phone":{"type":"string"}}});
    let mut create = update.clone();
    create["required"] = json!([
        "name",
        "email",
        "password",
        "password_confirmation",
        "role_id"
    ]);
    create["properties"]["email"] = json!({"type":"string","format":"email","maxLength":254});
    create["properties"]["role_id"] = id.clone();
    for name in ["password", "password_confirmation"] {
        create["properties"][name] = json!({"type":"string","format":"password","writeOnly":true});
    }
    let mut store = operation(
        USERS,
        "201",
        json!({"type":"object","required":["id"],"properties":{"id":id}}),
        false,
    );
    store["parameters"] = csrf_header();
    store["responses"]["409"] = json!({"description":"登录标识已存在"});
    store["responses"]["429"] = json!({"description":"请求过于频繁"});
    paths["/roles/members"]["post"] = body(store, create);
    let mut rename = no_content(USERS);
    rename["responses"]["409"] = json!({"description":"登录标识已存在"});
    paths["/roles/members/{user}"] = json!({"parameters":[user],"patch":body(rename,update)});
    let bulk = super::selection(id);
    paths["/roles/members/{user}/suspension"]["parameters"] = json!([user]);
    for method in ["put", "delete"] {
        let mut op = no_content(USERS);
        op["responses"]["409"] = json!({"description":"成员状态冲突"});
        paths["/roles/members/{user}/suspension"][method] = op.clone();
        paths["/roles/members/suspensions"][method] = body(op, bulk.clone());
    }
    #[cfg(feature = "excel")]
    {
        let mut export = operation(USERS, "200", Value::Null, false);
        export["parameters"] = csrf_header();
        export["x-required-abilities"] = json!([USERS, "admin.users.export"]);
        export["responses"]["200"]["content"] = json!({"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet":{"schema":{"type":"string","format":"binary"}}});
        paths["/roles/members/export"]["post"] = body(export, bulk);
    }
}
