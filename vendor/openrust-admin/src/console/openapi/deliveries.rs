use super::{operation, write};
use serde_json::{Value, json};

pub(super) fn describe(paths: &mut Value) {
    let grant = "admin.messages.dispatch";
    let id = json!({"type":"integer","minimum":1});
    let ids = json!({"type":"array","maxItems":100,"items":id});
    let string = json!({"type":"string"});
    let time = json!({"type":"integer","minimum":0});
    let audience = json!({"type":"object","properties":{"users":ids,"departments":ids,"roles":ids},"additionalProperties":false});
    let plan = json!({"type":"object","properties":{"template":id,"version":id,"scheduled_at":time,"audience":audience,"values":{"type":"object","additionalProperties":string}},"required":["template","version","values","audience"],"additionalProperties":false});
    let ticket = json!({"type":"object","properties":{"ticket":string},"required":["ticket"],"additionalProperties":false});
    let preview = json!({"type":"object","properties":{"ticket":string,"channel":string,"count":id,"code":string,"scheduled_at":time,"title":string,"body":string}});
    let receipt = json!({"type":"object","properties":{"id":id},"required":["id"]});
    let retry = json!({"type":"object","properties":{"attempt":id},"required":["attempt"],"additionalProperties":false});
    let entry = json!({"type":"object","properties":{"id":id,"name":string}});
    let template = json!({"type":"object","properties":{"id":id,"name":string,"variables":{"type":"array","items":string},"locale":string,"version":id,"channel":string,"available":{"type":"boolean"}}});
    let status = json!({"type":"string","enum":["queued","sent","submitting","failed","cancelled","uncertain"]});
    let item = json!({"type":"object","properties":{"id":id,"batch_id":id,"template_id":id,"user_id":id,"channel":string,"attempt":id,"masked_address":string,"status":status,"reason":string,"version":id,"code":string,"created_at":time,"updated_at":time,"scheduled_at":time}});
    for (path, schema) in [
        ("/deliveries", item),
        ("/deliveries/options/{kind}", entry),
        ("/deliveries/templates", template),
    ] {
        let mut op = operation(grant, "200", json!({"type":"array","items":schema}), true);
        let mut params = vec![json!({"in":"query","name":"page","schema":id})];
        if path == "/deliveries" {
            for (key, shape) in [
                ("batch_id", &id),
                ("code", &string),
                ("from", &time),
                ("until", &time),
                ("status", &status),
            ] {
                params.push(json!({"in":"query","name":key,"schema":shape}));
            }
        } else {
            params.push(json!({"in":"query","name":"name","schema":string}));
        }
        if path.contains("{kind}") {
            params.push(json!({"in":"path","name":"kind","required":true,"schema":{"type":"string","enum":["users","roles","departments"]}}));
        }
        op["parameters"] = json!(params);
        paths[path]["get"] = op;
    }
    for (path, code, data, body) in [
        ("/deliveries/preview", "200", preview, plan),
        ("/deliveries/test", "204", Value::Null, ticket.clone()),
        ("/deliveries", "202", receipt.clone(), ticket),
        (
            "/deliveries/{batch}/cancel",
            "204",
            Value::Null,
            Value::Null,
        ),
        (
            "/deliveries/{batch}/retry/{delivery}",
            "202",
            receipt,
            retry,
        ),
    ] {
        let mut op = write(
            operation(grant, code, data, false),
            body,
            "名单、版本或状态已变化",
        );
        for name in ["batch", "delivery"] {
            if path.contains(&format!("{{{name}}}")) {
                op["parameters"]
                    .as_array_mut()
                    .expect("请求头参数")
                    .push(json!({"in":"path","name":name,"required":true,"schema":id}));
            }
        }
        if path.ends_with("/test") {
            op["responses"]["429"] = json!({"description":"试发频繁"});
        }
        op["responses"]["503"] = json!({"description":"渠道或队列不可用"});
        paths[path]["post"] = op;
    }
}
