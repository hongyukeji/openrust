//! 从已注册的设置组导出会话接口。只描述允许投影的字段，不读取设置实例和默认值。
use super::{FieldType, Registry, operation, write};
use crate::settings::{SettingsPage, abilities};
use serde_json::{Value, json};

pub(super) fn describe(paths: &mut Value, registry: &Registry) {
    let catalog = json!({"type":"array","items":{
        "type":"object","required":["group","label","editable"],"properties":{
            "group":{"type":"string"},"label":{"type":"string"},"editable":{"type":"boolean"},
            "switches":{"type":"array","items":{"type":"string"}}
        }
    }});
    paths["/settings"]["get"] = operation("admin.access", "200", catalog, false);
    for page in registry
        .settings
        .read()
        .expect("后台设置注册表锁中毒")
        .values()
    {
        (page.describe)(paths);
    }
}

pub(crate) fn group<T: SettingsPage>(paths: &mut Value) {
    let [view, update] = abilities(T::group());
    let base = format!("/settings/{}", T::group());
    let keys: Vec<_> = T::FIELDS.iter().map(|f| f.name).collect();
    let mut values =
        json!({"type":"object","additionalProperties":false,"properties":{},"required":keys});
    let mut parameters = values.clone();
    for field in T::FIELDS {
        let kind = match field.kind {
            FieldType::Boolean => "boolean",
            FieldType::Integer => "integer",
            _ => "string",
        };
        values["properties"][field.name] = json!({"type":kind});
        parameters["properties"][field.name] = json!({"type":"object","required":["default","overridden","locked"],
            "properties":{"default":{"type":kind},"overridden":{"type":"boolean"},"locked":{"type":"boolean"}}});
    }
    let mut data = json!({"type":"object","required":["values","fields","resettable","public_images"],"properties":{
        "values":values,"fields":{"type":"array","items":{"type":"object","additionalProperties":true}},
        "resettable":{"type":"boolean"},"public_images":{"type":"array","items":{"type":"string"}},
        "context":{}
    }});
    let changes = json!({"type":"object","additionalProperties":false,"minProperties":1,
        "properties":values["properties"]});
    let mut snapshot = json!({"type":"object","required":["original"],"additionalProperties":false,"properties":{"original":values}});
    if T::PARAMETER_SCOPE.is_some() {
        let revision = json!({"type":["string","null"]});
        data["properties"]["parameters"] = parameters;
        data["properties"]["scope"] = json!({"type":"string"});
        data["properties"]["revision"] = revision.clone();
        data["required"] = json!([
            "values",
            "fields",
            "resettable",
            "public_images",
            "parameters",
            "scope",
            "revision"
        ]);
        snapshot["properties"]["revision"] = revision;
    }
    let mut read = operation(&view, "200", data, false);
    read["responses"]["503"] = json!({"description":"设置暂不可用"});
    paths[&base]["get"] = read;
    let save = |body| {
        let mut op = write(
            operation(&update, "204", Value::Null, false),
            body,
            "设置已变更",
        );
        op["x-required-abilities"] = json!([view, update]);
        op["responses"]["503"] = json!({"description":"设置暂不可用"});
        op
    };
    let mut patch = snapshot.clone();
    patch["properties"]["values"] = changes;
    patch["required"] = json!(["original", "values"]);
    paths[&base]["patch"] = save(patch.clone());
    if T::PREFLIGHT {
        paths[format!("{base}/test")]["post"] = save(patch);
    }
    if T::RESETTABLE {
        paths[format!("{base}/reset")]["post"] = save(snapshot.clone());
        if T::PARAMETER_SCOPE.is_some() {
            snapshot["required"] = json!(["original", "revision"]);
            let mut reset = save(snapshot);
            reset["parameters"].as_array_mut().expect("写操作包含 CSRF 请求头").push(json!({
                "in":"path","name":"parameter","required":true,"schema":{"type":"string","enum":keys}
            }));
            paths[format!("{base}/reset/{{parameter}}")]["post"] = reset;
        }
    }
}
