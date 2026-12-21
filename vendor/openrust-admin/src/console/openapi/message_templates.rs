use super::{operation, write};
use serde_json::{Value, json};

pub(super) fn describe(paths: &mut Value) {
    let grant = "admin.messages.manage";
    let key = json!({"type":"integer","minimum":1});
    let channel = json!({"type":"string","enum":["database","mail","sms"]});
    let locale =
        json!({"type":"string","pattern":"^[a-zA-Z]{2,3}(-[a-zA-Z0-9]{1,8})*$","maxLength":35});
    let code = json!({"type":"string","pattern":"^[a-z0-9_-]{1,64}$"});
    let render = json!({"type":"object","properties":{"title":{"type":"string","minLength":1,"maxLength":160},"body":{"type":"string","minLength":1,"maxLength":20000}},"required":["title","body"]});
    let mut draft = render.clone();
    draft["additionalProperties"] = json!(false);
    draft["properties"]["variables"] = json!({"type":"array","maxItems":32,"uniqueItems":true,"items":{"type":"string","pattern":"^[a-z][a-z0-9_]{0,63}$"}});
    draft["required"] = json!(["title", "body", "variables"]);
    let input = json!({"type":"object","properties":{"code":code,"locale":locale,"channel":channel,"draft":draft},"additionalProperties":false,"required":["code","locale","channel","draft"]});
    let mut summary = input.clone();
    summary["properties"]["id"] = key.clone();
    summary["properties"]["enabled"] = json!({"type":"boolean"});
    summary["properties"]["available"] = json!({"type":"boolean"});
    summary["properties"]["revision"] = key.clone();
    summary["properties"]["version"] = json!({"type":"integer","minimum":0});
    summary["required"] = json!([
        "code",
        "locale",
        "channel",
        "id",
        "enabled",
        "available",
        "revision",
        "version",
        "draft"
    ]);
    let item = json!({"in":"path","name":"template","required":true,"schema":key});
    let page = json!({"in":"query","name":"page","schema":key});
    let mut list = operation(grant, "200", json!({"type":"array","items":summary}), true);
    list["parameters"] = json!([page,{"in":"query","name":"channel","schema":channel},{"in":"query","name":"locale","schema":locale},{"in":"query","name":"enabled","schema":{"type":"string","enum":["0","1"]}}]);
    paths["/message-templates"]["get"] = list;
    paths["/message-templates"]["post"] = write(
        operation(
            grant,
            "201",
            json!({"type":"object","properties":{"id":key},"required":["id"]}),
            false,
        ),
        input,
        "同键同语言同渠道的模板已存在",
    );
    let mut history = operation(
        grant,
        "200",
        json!({"type":"array","items":{"type":"object","properties":{"version":key,"published_at":key,"definition":draft},"required":["version","published_at","definition"]}}),
        true,
    );
    history["parameters"] = json!([item, page]);
    paths["/message-templates/{template}/versions"]["get"] = history;
    let edit = json!({"oneOf":[
        {"type":"object","properties":{"action":{"const":"edit"},"revision":key,"draft":draft},"required":["action","revision","draft"],"additionalProperties":false},
        {"type":"object","properties":{"action":{"const":"enable"},"revision":key,"enabled":{"type":"boolean"}},"required":["action","revision","enabled"],"additionalProperties":false},
        {"type":"object","properties":{"action":{"const":"publish"},"revision":key},"required":["action","revision"],"additionalProperties":false}
    ]});
    let values = json!({"type":"object","properties":{"revision":key,"values":{"type":"object","additionalProperties":{"type":"string","maxLength":1000,"minLength":1}}},"required":["revision","values"],"additionalProperties":false});
    for (suffix, method, status, output, body) in [
        ("", "patch", "204", Value::Null, edit),
        ("/preview", "post", "200", render, values.clone()),
        ("/test", "post", "204", Value::Null, values),
    ] {
        let mut op = write(
            operation(grant, status, output, false),
            body,
            "版本或渠道已变化",
        );
        op["parameters"]
            .as_array_mut()
            .expect("请求头参数")
            .push(item.clone());
        if suffix == "/test" {
            for code in ["429", "502", "503"] {
                op["responses"][code] = json!({"description":"试发受限或未确认"});
            }
        }
        paths[format!("/message-templates/{{template}}{suffix}")][method] = op;
    }
}
