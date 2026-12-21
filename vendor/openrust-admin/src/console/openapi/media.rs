//! 由数据接口消费私有媒体。签名链接不绕过登录与资源授权。
use super::{csrf_header, operation, query};
use serde_json::{Value, json};

const VIEW: &str = "admin.media.view";
const UPLOAD: &str = "admin.media.upload";
const DELETE: &str = "admin.media.delete";

fn object(properties: Value) -> Value {
    let required = properties
        .as_object()
        .expect("媒体字段必须为对象")
        .keys()
        .collect::<Vec<_>>();
    json!({"type":"object","required":required,"properties":properties})
}

fn body(mut op: Value, input: Value) -> Value {
    let mut schema = object(input);
    schema["additionalProperties"] = json!(false);
    op["parameters"] = csrf_header();
    op["requestBody"] = json!({"required":true,"content":{"application/json":{"schema":schema}}});
    op
}

fn listing() -> Value {
    let number = json!({"type":"integer"});
    let text = json!({"type":"string"});
    let nullable = json!({"type":["integer","null"]});
    let time = json!({"type":"integer","minimum":0,"maximum":253402300800_i64});
    let disk = json!({"type":"string","enum":["local","s3"]});
    let item = object(json!({
        "id":number,"user_id":number,"folder_id":number,"disk":disk,"name":text,"mime":text,
        "bytes":number,"width":nullable,"height":nullable,"uploaded_at":nullable,
        "conversions":{"type":"array","items":conversion_format()},
        "references":{"type":"array","items":text}
    }));
    let mut op = operation(VIEW, "200", json!({"type":"array","items":item}), true);
    op["parameters"] = json!([
        query("page", json!({"type":"integer","minimum":1})),
        query("user_id", json!({"type":"integer","minimum":1})),
        query("folder_id", json!({"type":"integer","minimum":0})),
        query("type", json!({"type":"string","enum":["image","pdf"]})),
        query("disk", disk),
        query("usage", json!({"type":"string","enum":["used","unused"]})),
        query("search", text),
        query("uploaded_from", time.clone()),
        query("uploaded_before", time)
    ]);
    op
}

fn conversion_format() -> Value {
    let formats = crate::media::conversions()
        .map(|format| format.extension())
        .collect::<Vec<_>>();
    json!({"type":"string","enum":formats})
}

fn binary(mime: &str) -> Value {
    let mut op = operation(VIEW, "200", Value::Null, false);
    op["responses"]["200"]["content"] =
        json!({(mime):{"schema":{"type":"string","format":"binary"}}});
    op
}

fn removal() -> Value {
    let pending = object(json!({"pending":{"type":"array","items":{"type":"integer"}}}));
    let mut op = operation(DELETE, "202", pending, false);
    op["parameters"] = csrf_header();
    op["responses"]["202"]["description"] = json!("仍有文件待清理");
    op["responses"]["204"] = json!({"description":"已清理"});
    op["responses"]["409"] = json!({"description":"图片仍有引用"});
    op
}

pub(super) fn describe(paths: &mut Value) {
    let integer = json!({"type":"integer","minimum":1});
    let id = object(json!({"id":integer}));
    let record = json!({"in":"path","name":"record","required":true,"schema":integer});
    let policy =
        object(json!({"max_kib":integer,"extensions":{"type":"array","items":{"type":"string"}}}));
    paths["/media/policy"]["get"] = operation(UPLOAD, "200", policy, false);
    paths["/media"]["get"] = listing();
    let mut upload = operation(UPLOAD, "201", id.clone(), false);
    upload["parameters"] = json!([
        csrf_header()[0],
        query("folder_id", json!({"type":"integer","minimum":0}))
    ]);
    upload["requestBody"] = json!({"required":true,"content":{"multipart/form-data":{"schema":object(json!({"file":{"type":"string","format":"binary"}}))}}});
    upload["responses"]["413"] = json!({"description":"文件超出请求限制"});
    paths["/media"]["post"] = upload;
    paths["/media/{record}"] =
        json!({"parameters":[record],"get":binary("*/*"),"delete":removal()});
    let mut conversion = operation(VIEW, "200", Value::Null, false);
    let mut content = json!({});
    for format in crate::media::conversions() {
        content[format.mime_type()] = json!({"schema":{"type":"string","format":"binary"}});
    }
    conversion["responses"]["200"]["content"] = content;
    paths["/media/{record}/convert/{format}"] = json!({"parameters":[record,{"name":"format","in":"path","required":true,"schema":conversion_format()}],"get":conversion});
    paths["/media/{record}/thumbnail"] = json!({"parameters":[record],"get":binary("image/png")});
    let link = object(json!({"url":{"type":"string"},"expires_at":integer}));
    let issue = body(
        operation(VIEW, "200", link, false),
        json!({"minutes":{"type":"integer","minimum":1,"maximum":60}}),
    );
    paths["/media/{record}/link"] = json!({"parameters":[record],"post":issue});
    let mut download = binary("*/*");
    download["parameters"] = json!([
        {"in":"query","name":"expires","required":true,"schema":integer},
        {"in":"query","name":"signature","required":true,"schema":{"type":"string"}}
    ]);
    paths["/media/{record}/temporary"] = json!({"parameters":[record],"get":download});
    let start = json!({"type":"integer","minimum":0,"maximum":8191});
    let size = json!({"type":"integer","minimum":1,"maximum":8192});
    let mut crop = body(
        operation(UPLOAD, "201", id, false),
        json!({"x":start,"y":start,"width":size,"height":size}),
    );
    crop["x-abilities"] = json!([VIEW, UPLOAD]);
    paths["/media/{record}/crop"] = json!({"parameters":[record],"post":crop});
    let ids =
        json!({"type":"array","items":integer,"minItems":1,"maxItems":100,"uniqueItems":true});
    let mut batch = body(removal(), json!({"ids":ids}));
    batch["x-abilities"] = json!([VIEW, DELETE]);
    paths["/media"]["delete"] = batch.clone();
    let mut pending = operation(
        DELETE,
        "200",
        json!({"type":"array","items":integer,"maxItems":100}),
        false,
    );
    pending["x-abilities"] = json!([VIEW, DELETE]);
    paths["/media/cleanup"] = json!({"get":pending,"post":batch});
}
