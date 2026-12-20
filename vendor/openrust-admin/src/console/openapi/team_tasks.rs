use super::{operation, write};
use serde_json::{Value, json};

pub(super) fn describe(paths: &mut Value) {
    let grant = "admin.tasks.dispatch";
    let id = json!({"type":"integer","minimum":1});
    let title = json!({"type":"string","maxLength":160,"minLength":1});
    let body = json!({"type":"string","maxLength":20000});
    let priority = json!({"type":"string","enum":["normal","urgent"]});
    let data = json!({"type":"object","properties":{
        "id":id,"issuer_id":id,"assignee_id":id,"revision":id,
        "title":title,"content":body,"priority":priority,"due_at":id,
        "status":{"type":"string","enum":["pending","done","revoked"]},
        "overdue":{"type":"boolean"},"reminded_at":{"type":"integer"},"result":body
    },"required":["id","issuer_id","assignee_id","revision","title","content","priority","due_at","status","overdue","reminded_at","result"]});
    let page = json!({"name":"page","in":"query","schema":id});
    let mut members = operation(
        grant,
        "200",
        json!({"type":"array","items":{
        "type":"object","properties":{"id":id,"name":{"type":["string","null"]}},"required":["id","name"]}}),
        true,
    );
    members["parameters"] =
        json!([page,{"name":"name","in":"query","schema":{"type":"string","maxLength":80}}]);
    paths["/team-tasks/members"]["get"] = members;
    let input = json!({"type":"object","additionalProperties":false,
        "properties":{"title":title,"content":body,"priority":priority,"due_at":id,"assignee_id":id},
        "required":["title","content","priority","due_at","assignee_id"]});
    paths["/team-tasks"]["post"] = write(
        operation(
            grant,
            "201",
            json!({"type":"object","required":["id"],"properties":{"id":id}}),
            false,
        ),
        input,
        "派发冲突",
    );
    let manager = json!({"oneOf":[
        {"type":"object","additionalProperties":false,"required":["action","revision"],
         "properties":{"action":{"type":"string","enum":["remind","revoke"]},"revision":id}},
        {"type":"object","additionalProperties":false,"required":["action","revision","assignee_id"],
         "properties":{"action":{"type":"string","enum":["reassign"]},"revision":id,"assignee_id":id}}
    ]});
    let completion = json!({"type":"object","additionalProperties":false,"required":["action","revision","result"],
        "properties":{"action":{"type":"string","enum":["complete"]},"revision":id,"result":{"type":"string","minLength":1,"maxLength":20000}}});
    for (path, ability, peer, action) in [
        ("/team-tasks", grant, "assignee_id", manager),
        ("/me/team-tasks", "admin.access", "issuer_id", completion),
    ] {
        let mut list = operation(ability, "200", json!({"type":"array","items":data}), true);
        list["parameters"] = json!([page,{"name":peer,"in":"query","schema":id},
            {"name":"status","in":"query","schema":{"type":"string","enum":["pending","done","overdue","revoked"]}}]);
        paths[path]["get"] = list;
        let mut change = write(
            operation(ability, "204", Value::Null, false),
            action,
            "任务已改变，请刷新",
        );
        change["parameters"]
            .as_array_mut()
            .expect("缺少请求头参数")
            .push(json!({"name":"task","in":"path","required":true,"schema":id}));
        paths[format!("{path}/{{task}}")]["patch"] = change;
    }
}
