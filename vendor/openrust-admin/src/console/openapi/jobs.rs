//! 运行面板通过会话管理失败项和批次。资源令牌不能取得全局任务权限。
use super::{csrf_header, operation, query};
use serde_json::{Value, json};

fn identifier() -> Value {
    json!({"type":"string","minLength":1,"maxLength":128,"pattern":"^[A-Za-z0-9_.:-]+$"})
}

fn list(ability: &str, item: Value, parameter: Value) -> Value {
    let page = json!({"type":"object","required":["items","more"],"properties":{
        "items":{"type":"array","maxItems":50,"items":item},"more":{"type":"boolean"}
    }});
    let mut op = operation(ability, "200", page, false);
    let name = json!({"type":"string","minLength":1,"maxLength":255});
    let mut filters = vec![
        parameter,
        query("connection", name.clone()),
        query("queue", name.clone()),
    ];
    if ability == "admin.failures.view" {
        filters.push(query("job", name));
        for key in ["failed_from", "failed_before"] {
            filters.push(query(
                key,
                json!({"type":"integer","minimum":0,"maximum":253402300799_u64}),
            ));
        }
    } else {
        op["description"] = json!("按队列筛选时同时传入 connection 和 queue");
    }
    op["parameters"] = json!(filters);
    op["responses"]["503"] = json!({"description":"队列或批次存储暂不可用"});
    json!({"get":op})
}

fn action(view: &str, ability: &str, status: &str, result: Value) -> Value {
    let mut op = operation(ability, status, result, false);
    op["x-required-abilities"] = json!([view, ability]);
    op["parameters"] = csrf_header();
    op["responses"]["429"] = json!({"description":"请求过于频繁"});
    op["responses"]["503"] = json!({"description":"队列或批次存储暂不可用"});
    op
}

fn results(statuses: &[&str]) -> Value {
    json!({"type":"object","required":["items"],"properties":{"items":{
        "type":"array","items":{"type":"object","required":["id","status"],
        "properties":{"id":{"type":"string"},"status":{"type":"string","enum":statuses}}}
    }}})
}

pub(super) fn describe(paths: &mut Value) {
    let text = json!({"type":"string"});
    let number = json!({"type":"integer","minimum":0});
    let optional = json!({"type":["integer","null"],"minimum":0});
    let failure = json!({"type":"object","required":["id","job","queue","connection","failed_at","exception","batch","attempts","max_tries"],
        "properties":{"id":text,"job":text,"queue":text,"connection":text,"failed_at":text,"exception":text,
        "batch":{"type":["string","null"]},"attempts":optional,"max_tries":optional}});
    let batch = json!({"type":"object","required":["id","name","total","pending","processed","succeeded","progress","failed","retryable","cancelled_at","finished_at","created_at"],
        "properties":{"id":text,"name":text,"total":number,"pending":number,"processed":number,
        "succeeded":optional,"progress":{"type":"integer","minimum":0,"maximum":100},
        "failed":number,"retryable":number,"cancelled_at":optional,"finished_at":optional,"created_at":number}});
    let failures = "admin.failures.view";
    let batches = "admin.batches.view";
    paths["/dashboard/failures"] = list(
        failures,
        failure,
        query(
            "page",
            json!({"type":"integer","minimum":1,"maximum":100000}),
        ),
    );
    paths["/dashboard/batches"] = list(batches, batch, query("before", identifier()));

    // 任务编号由队列驱动提供，不能复用资源批量操作的整型主键。
    let body = json!({"required":true,"content":{"application/json":{"schema":{
        "type":"object","required":["ids"],"properties":{"ids":{
            "type":"array","minItems":1,"maxItems":50,"uniqueItems":true,"items":identifier()
        }}
    }}}});
    let retry = results(&["queued", "unsupported", "missing", "busy", "error"]);
    let mut enqueue = action(failures, "admin.failures.retry", "200", retry.clone());
    enqueue["requestBody"] = body.clone();
    paths["/dashboard/failures/retry"] = json!({"post":enqueue});
    let mut remove = action(
        failures,
        "admin.failures.delete",
        "200",
        results(&["deleted", "missing", "busy", "error"]),
    );
    remove["requestBody"] = body;
    paths["/dashboard/failures/delete"] = json!({"post":remove});

    let parameter = json!([{"in":"path","name":"batch","required":true,"schema":identifier()}]);
    let mut cancel = action(batches, "admin.batches.cancel", "204", Value::Null);
    cancel["responses"]["409"] = json!({"description":"批次已完成或已取消"});
    paths["/dashboard/batches/{batch}/cancel"] = json!({"parameters":parameter,"post":cancel});
    let mut again = action(batches, "admin.batches.retry", "200", retry);
    again["responses"]["409"] = json!({"description":"批次没有可重试的失败任务"});
    paths["/dashboard/batches/{batch}/retry"] = json!({"parameters":parameter,"post":again});
}
