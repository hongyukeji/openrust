//! 导入任务仅供会话账号使用。每次重试必须携带列表中的最新尝试编号。
use super::{Resource, operation, query, write};
use serde_json::{Value, json};

pub(super) fn describe<R: Resource>(paths: &mut Value, upload: &Value, record: &Value) {
    let root = format!("/{}", R::PATH);
    let import = format!("{}.import", R::ABILITY);
    let view = format!("{}.view_any", R::ABILITY);
    let read = json!([view, import]);
    let start = json!([view, import, format!("{}.create", R::ABILITY)]);
    let number = json!({"type":"integer","minimum":1});
    let receipt = json!({"type":"object","required":["id","attempt","batch"],"properties":{
        "id":number,"attempt":number,"batch":{"type":"string"}
    }});
    let mut transfer = shape();
    transfer["properties"]["resource"] = json!({"const":R::PATH});
    transfer["properties"]["direction"] = json!({"const":"import"});
    let mut list = operation(
        &import,
        "200",
        json!({"type":"array","maxItems":25,"items":transfer}),
        false,
    );
    list["x-required-abilities"] = read.clone();
    list["parameters"] = json!([query("before", number.clone())]);
    paths[format!("{root}/transfers")] = json!({"get":list});
    let mut queue = write(
        operation(&import, "202", receipt.clone(), false),
        Value::Null,
        "任务状态已变化",
    );
    queue["requestBody"] = upload.clone();
    queue["x-required-abilities"] = start.clone();
    queue["responses"]["503"] = json!({"description":"异步队列或私有存储不可用"});
    paths[format!("{root}/import/queue")] = json!({"post":queue});
    for (action, code, response, permissions) in [
        ("cancel", "204", Value::Null, read),
        ("retry", "202", receipt, start),
    ] {
        let payload = json!({"type":"object","additionalProperties":false,"required":["attempt"],"properties":{"attempt":number}});
        let mut op = write(
            operation(&import, code, response, false),
            payload,
            "任务状态已变化，请刷新后再操作",
        );
        op["x-required-abilities"] = permissions;
        op["responses"]["503"] = json!({"description":"队列或私有存储不可用"});
        paths[format!("{root}/transfers/{{record}}/{action}")] =
            json!({"parameters":[record],"post":op});
    }
}

fn shape() -> Value {
    let number = json!({"type":"integer","minimum":1});
    json!({"type":"object","required":["id","owner_id","resource","direction","attempt","format","total","status","succeeded","failed","batch","created_at","expires_at"],"properties":{
        "id":number,"owner_id":number,"resource":{"type":"string"},"direction":{"enum":["import","export"]},"download":{"type":"boolean"},
        "attempt":number,"format":{"type":"string","enum":["csv","xlsx"]},"total":{"type":"integer","minimum":0},
        "status":{"type":"string","enum":["preparing","queued","failed","cancelled","completed","expired"]},
        "succeeded":{"type":"integer"},"failed":{"type":"integer"},"batch":{"type":["string","null"]},
        "created_at":number,"expires_at":number
    }})
}
pub(super) fn history(paths: &mut Value) {
    let mut list = operation(
        "admin.access",
        "200",
        json!({"type":"array","maxItems":25,"items":shape()}),
        false,
    );
    list["parameters"] = json!(
        ["before", "direction", "resource", "status", "from", "until"].map(|k| query(
            k,
            if matches!(k, "before" | "from" | "until") {
                json!({"type":"integer","minimum":1})
            } else {
                json!({"type":"string"})
            }
        ))
    );
    list["responses"]["403"] = json!({"description":"没有可用的资源导入或导出权限"});
    paths["/transfers"]["get"] = list;
}

pub(super) fn exports<R: Resource>(paths: &mut Value, direct: &Value, record: &Value) {
    let ability = format!("{}.export", R::ABILITY);
    let path = R::PATH;
    let receipt = json!({"type":"object","properties":{"id":{"type":"integer"},"attempt":{"type":"integer"},"batch":{"type":"string"}}});
    let mut start = operation(&ability, "202", receipt.clone(), false);
    start["parameters"] = direct["parameters"].clone();
    start["x-required-abilities"] = direct["x-required-abilities"].clone();
    start["responses"]["503"] = json!({"description":"队列或私有存储不可用"});
    paths[format!("/{path}/export/queue")]["post"] = start;
    let mut download = write(
        operation(&ability, "200", Value::Null, false),
        Value::Null,
        "导出未完成或数据已变化",
    );
    download["responses"]["200"]["content"] = direct["responses"]["200"]["content"].clone();
    download["responses"]["410"] = json!({"description":"结果已过期"});
    for (action, mut op) in [
        ("download", download),
        ("cancel", operation(&ability, "204", Value::Null, false)),
        ("retry", operation(&ability, "202", receipt, false)),
    ] {
        if action != "download" {
            op = write(
                op,
                json!({"type":"object","required":["attempt"],"properties":{"attempt":{"type":"integer","minimum":1}},"additionalProperties":false}),
                "任务状态已变化",
            );
        }
        op["x-required-abilities"] = direct["x-required-abilities"].clone();
        paths[format!("/{path}/exports/{{record}}/{action}")] =
            json!({"parameters":[record],"post":op});
    }
}
