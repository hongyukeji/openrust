//! 字典的写入按修订号整体替换。资源当前可选值仍由每次请求的表单提供。
use super::{operation, write};
use serde_json::{Value, json};

const MANAGE: &str = "admin.dictionaries.manage";

fn form() -> Value {
    let translation = json!({"type":["string","null"],"maxLength":100});
    let label = json!({"type":"string","minLength":1,"maxLength":100});
    let entry = json!({"type":"object","additionalProperties":false,
        "required":["value","label","enabled"],"properties":{
            "value":{"type":"string","minLength":1,"maxLength":128,"description":"不超过 128 字节，无首尾空白，字典内唯一"},
            "enabled":{"type":"boolean"},"label":label,"en":translation,"hant":translation,
            "color":{"type":["string","null"],"pattern":"^#[0-9a-fA-F]{6}$"}
        }
    });
    json!({"type":"object","additionalProperties":false,
        "required":["code","label","enabled"],"properties":{
            "code":{"type":"string","pattern":"^[a-z0-9_-]{1,64}$"},
            "label":label,"en":translation,"hant":translation,"enabled":{"type":"boolean"},
            "description":{"type":["string","null"],"maxLength":500},
            "entries":{"type":"array","items":entry,"maxItems":500},
            "revision":{"type":"integer","const":0}
        }
    })
}

fn index(mut item: Value, id: &Value) -> Value {
    item["required"] = json!([
        "id",
        "code",
        "label",
        "en",
        "hant",
        "enabled",
        "description",
        "entries",
        "revision"
    ]);
    let fields = &mut item["properties"];
    fields["id"] = id.clone();
    fields["revision"] = id.clone();
    for name in ["en", "hant", "description"] {
        fields[name]["type"] = json!("string");
    }
    fields["entries"]["items"]["required"] =
        json!(["value", "label", "en", "hant", "enabled", "color"]);
    let binding = json!({"type":"object","required":["references","options"],"properties":{
        "references":{"type":"array","items":{"type":"string"}},
        "options":{"type":["array","null"],"items":{"type":"array","items":{"type":"string"},"minItems":2,"maxItems":2}}
    }});
    operation(
        MANAGE,
        "200",
        json!({"type":"object","required":["items","bindings"],"properties":{
            "items":{"type":"array","items":item},
            "bindings":{"type":"object","additionalProperties":binding}
        }}),
        false,
    )
}

pub(super) fn describe(doc: &mut Value) {
    let id = json!({"type":"integer","minimum":1});
    let saved =
        json!({"type":"object","required":["id","revision"],"properties":{"id":id,"revision":id}});
    let create = form();
    let mut update = create.clone();
    update["required"] = json!(["code", "label", "enabled", "revision"]);
    update["properties"]["revision"] = id.clone();
    let delete = json!({"type":"object","required":["revision"],"properties":{"revision":id}});
    let mutation = |status, data, body| {
        write(
            operation(MANAGE, status, data, false),
            body,
            "编码冲突、修订过期、已绑定或字典仍有条目",
        )
    };
    doc["paths"]["/dashboard/dictionaries"] = json!({
        "get":index(create.clone(),&id),"post":mutation("201",saved.clone(),create)
    });
    doc["paths"]["/dashboard/dictionaries/{record}"] = json!({
        "parameters":[{"in":"path","name":"record","required":true,"schema":id}],
        "put":mutation("200",saved,update),
        "delete":mutation("204",Value::Null,delete)
    });
}
