//! 消息记录按收件人隔离。个人活动和全局审计使用不同的查询条件与字段。
use super::{csrf_header, operation, query};
use serde_json::{Value, json};

pub(super) fn describe(paths: &mut Value) {
    let text = json!({"type":"string"});
    let dashboard = json!({
        "type":"object","required":["counts","links"],"properties":{
            "counts":{"type":"object","additionalProperties":{"type":"integer","minimum":0}},
            "links":{"type":"array","items":{"type":"object","required":["name","url"],
                "properties":{"name":text,"url":text}}},
            "versions":{"type":"object","description":"仅授予 admin.system.view 时返回",
                "required":["framework","admin"],"properties":{"framework":text,"admin":text}}
        }
    });
    paths["/dashboard"] = json!({"get":operation("admin.access", "200", dashboard, false)});
    if paths.get("/notifications").is_none() {
        notifications(paths);
    }
    #[cfg(feature = "activitylog")]
    {
        paths["/me/activity"] = json!({"get":audit(true)});
        paths["/audit"] = json!({"get":audit(false)});
    }
}

fn notifications(paths: &mut Value) {
    let optional = json!({"type":["string","null"]});
    let item = json!({"type":"object",
    "required":["id","type","sender","resource","title","body","created_at","unread"],
    "properties":{
        "id":{"type":"string"},"type":{"type":"string"},"sender":optional,"resource":optional,
        "title":optional,"body":optional,"created_at":{"type":"string"},"unread":{"type":"boolean"}
    }});
    let mut index = operation(
        "admin.access",
        "200",
        json!({"type":"array","items":item,"maxItems":20}),
        true,
    );
    let day = json!({"type":"string","format":"date","description":"UTC 日期，含当日"});
    index["parameters"] = json!([
        query(
            "page",
            json!({"type":"integer","minimum":1,"maximum":u32::MAX})
        ),
        query("unread", json!({"type":"integer","enum":[0,1]})),
        query(
            "type",
            json!({"type":"string","minLength":1,"maxLength":255})
        ),
        query("created_from", day.clone()),
        query("created_through", day)
    ]);
    paths["/notifications"] = json!({"get":index});
    let mut mark = operation("admin.access", "204", Value::Null, false);
    mark["parameters"] = csrf_header();
    let mut all = mark.clone();
    all["requestBody"] = json!({"required":true,"content":{"application/json":{"schema":{
        "type":"object","additionalProperties":false,"maxProperties":0
    }}}});
    paths["/notifications/read"] = json!({"put":all});
    paths["/notifications/{notification}/read"] = json!({
        "parameters":[{"in":"path","name":"notification","required":true,
            "schema":{"type":"string","format":"uuid"}}],
        "put":mark,"delete":mark
    });
}

#[cfg(feature = "activitylog")]
fn audit(personal: bool) -> Value {
    let seconds = json!({"type":"integer","minimum":0,"maximum":253402300799_i64,"description":"Unix 秒，起点包含，终点不包含"});
    let positive = json!({"type":"integer","minimum":1});
    let count = json!({"type":"integer","minimum":0});
    let text = json!({"type":"string"});
    let optional = json!({"type":["string","null"]});
    let mut params = vec![
        query("before", positive.clone()),
        query("created_from", seconds.clone()),
        query("created_before", seconds),
        query(
            "status",
            json!({"type":"integer","minimum":100,"maximum":599}),
        ),
        query("event", json!({"type":"string","maxLength":160})),
    ];
    let mut fields = json!({
        "id":positive,"event":optional,"actor":optional,"ip":optional,
        "created_at":{"type":"integer","description":"Unix 毫秒"},
        "status":count,"record":count,"resource":text,"action":text
    });
    fields["module"] = text.clone();
    params.push(query(
        "module",
        json!({"type":"string","pattern":"^[A-Za-z0-9_-]{1,128}$"}),
    ));
    let ability = if personal {
        fields["platform"] = text;
        "admin.access"
    } else {
        params.push(query("actor", positive));
        params.push(query(
            "assignment",
            json!({"type":"string","pattern":"^(companies|departments|positions):[1-9][0-9]*$","description":"按当前任职筛选，需 admin.organization.manage，范围内最多 1000 人"}),
        ));
        for key in [
            "revoked",
            "changed",
            "role",
            "user",
            "department",
            "position",
            "destination",
        ] {
            fields[key] = count.clone();
        }
        fields["ids"] = json!({"type":"array","maxItems":100,"items":count});
        fields["results"] = json!({"type":"array","items":{"type":"object","required":["id","status"],
            "properties":{"id":text,"status":text}}});
        fields["mode"] = text;
        "admin.audit.view"
    };
    let item =
        json!({"type":"object","required":["id","event","actor","created_at"],"properties":fields});
    let mut list = operation(
        ability,
        "200",
        json!({"type":"object","required":["items","next"],"properties":{
            "items":{"type":"array","maxItems":20,"items":item},"next":{"type":["integer","null"]}
        }}),
        false,
    );
    list["parameters"] = json!(params);
    list
}
