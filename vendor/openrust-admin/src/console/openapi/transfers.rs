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
    let transfer = json!({"type":"object","required":["id","owner_id","resource","direction","attempt","format","total","status","succeeded","failed","batch","created_at","expires_at"],"properties":{
        "id":number,"owner_id":number,"resource":{"const":R::PATH},"direction":{"const":"import"},
        "attempt":number,"format":{"type":"string","enum":["csv","xlsx"]},"total":number,
        "status":{"type":"string","enum":["preparing","queued","failed","cancelled","completed","expired"]},
        "succeeded":{"type":"integer"},"failed":{"type":"integer"},"batch":{"type":["string","null"]},
        "created_at":number,"expires_at":number
    }});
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
