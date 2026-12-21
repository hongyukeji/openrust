//! 系统、缓存与开发工具的只读检查，以及受控的单键失效。
use super::{csrf_header, operation};
use serde_json::{Value, json};

pub(super) fn describe(paths: &mut Value) {
    describe_cache(paths);
    describe_schema(paths);
    for (endpoint, ability) in [
        ("api-docs", "admin.docs.view"),
        ("api-console", "admin.console.view"),
    ] {
        paths[format!("/dashboard/{endpoint}")] = json!({"get":operation(ability,"200",json!({"type":"object","required":["openapi","info","paths"]}),false)});
    }
    let string = json!({"type":"string"});
    let number = json!({"type":"integer","minimum":0});
    let optional_string = json!({"type":["string","null"]});
    let boolean = json!({"type":"boolean"});
    let probe = json!({"type":"object","required":["status","ms"],"properties":{
        "status":{"enum":["ok","timeout","error","unconfigured"]},"ms":number}});
    let system = json!({"type":"object","required":["framework","admin","health","checked_at","links","os","arch","route_count","package_count","environment","build"],
    "properties":{
        "framework":string,"admin":string,"application_version":optional_string,
        "os":string,"os_version":optional_string,"arch":string,"environment":string,"build":string,
        "route_count":number,"package_count":number,"configuration_cached":boolean,"routes_cached":boolean,
        "metrics":{"type":["object","null"]},"checked_at":number,
        "health":{"type":"object","required":["cache","queue","database"],"properties":{"cache":probe,"queue":probe,"database":probe}},
        "links":{"type":"array","items":{"type":"object","required":["name","url"],"properties":{"name":string,"url":{"type":"string","pattern":"^/"}}}}
    }});
    let extensions = json!({"type":"array","items":{"type":"object",
        "required":["name","module","selected","compiled","requires","package","version","configuration"],
        "properties":{"name":string,"module":boolean,"selected":{"type":["boolean","null"]},
            "compiled":boolean,"requires":{"type":["array","null"],"items":string},
            "package":optional_string,"version":optional_string,"configuration":optional_string}}});
    paths["/dashboard/extensions"] =
        json!({"get":operation("admin.packages.view","200",extensions,false)});
    let routes = json!({"type":"array","items":{"type":"object","required":["methods","uri"],
        "properties":{"methods":{"type":"array","items":string},"uri":string,"name":optional_string,"handler":optional_string,"middleware":{"type":"array","items":string}}}});
    let packages = json!({"type":"array","items":{"type":"object","required":["name","version"],
        "properties":{"name":string,"version":optional_string}}});
    for (name, body) in [
        ("system", system),
        ("routes", routes),
        ("packages", packages),
    ] {
        paths[format!("/dashboard/{name}")] =
            json!({"get":operation(&format!("admin.{name}.view"),"200",body,false)});
    }
}

fn describe_cache(paths: &mut Value) {
    let status = json!({"type":"object","required":["store","configured_driver","probe","hit_rate","configuration_cached","routes_cached","scopes","locks"],
    "properties":{
        "store":{"type":"string"},"configured_driver":{"type":["string","null"]},"probe":{"type":"object","required":["status","ms"],"properties":{"status":{"enum":["ok","error","timeout"]},"ms":{"type":"integer","minimum":0}}},
        "hit_rate":{"type":["number","null"]},"configuration_cached":{"type":"boolean"},"routes_cached":{"type":"boolean"},
        "locks":{"type":"array","items":{"type":"string"}},"scopes":{"type":"array","items":{"type":"string"}}
    }});
    let mut read = operation("admin.system.view", "200", status, false);
    let mut write = operation("admin.cache.invalidate", "204", Value::Null, false);
    write["x-required-abilities"] = json!(["admin.system.view", "admin.cache.invalidate"]);
    let mut parameters = csrf_header();
    parameters.as_array_mut().expect("CSRF 请求头为参数列表").push(json!({"in":"path","name":"scope","required":true,"schema":{"type":"string","pattern":"^[A-Za-z0-9_-]{1,64}$"}}));
    let mut lock = operation(
        "admin.system.view",
        "200",
        json!({"type":"object","required":["locked"],"properties":{"locked":{"type":"boolean"}}}),
        false,
    );
    lock["parameters"] = json!([parameters[1]]);
    lock["responses"]["404"] = json!({"description":"未登记该锁"});
    lock["responses"]["503"] = json!({"description":"无法查询锁状态"});
    paths["/dashboard/cache/{scope}/lock"] = json!({"get":lock});
    write["parameters"] = parameters;
    write["responses"]["404"] = json!({"description":"未登记该缓存范围"});
    write["responses"]["429"] = json!({"description":"请求过于频繁"});
    for op in [&mut read, &mut write] {
        op["responses"]["503"] = json!({"description":"缓存不可用或登记配置无效"});
    }
    paths["/dashboard/cache"] = json!({"get":read});
    paths["/dashboard/cache/{scope}/invalidate"] = json!({"post":write});
}

fn describe_schema(paths: &mut Value) {
    let ability = "admin.schema.view";
    let entry = json!({"type":"object","required":["id","table","connection"],"properties":{
        "id":{"type":"string"},"table":{"type":"string"},"connection":{"type":["string","null"]}}});
    paths["/dashboard/schema"] =
        json!({"get":operation(ability,"200",json!({"type":"array","items":entry}),false)});
    let mut body = json!({"type":"object","required":["table","connection","columns","indexes","foreign_keys","generator"],
        "properties":{"table":{"type":"string"},"connection":{"type":"string"},"generator":{"type":["object","null"]}}});
    for (name, fields) in [
        (
            "columns",
            &[
                "name",
                "type",
                "nullable",
                "primary",
                "auto_increment",
                "default",
                "comment",
            ][..],
        ),
        ("indexes", &["name", "type", "columns", "unique", "primary"]),
        ("foreign_keys", &["name", "columns", "target"]),
    ] {
        body["properties"][name] =
            json!({"type":"array","items":{"type":"object","required":fields}});
    }
    paths["/dashboard/schema/{entry}"] = json!({"parameters":[{"name":"entry","in":"path","required":true,"schema":{"type":"string"}}],"get":operation(ability,"200",body,false)});
}
