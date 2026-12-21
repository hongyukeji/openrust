//! 与后台的 Web 会话共用 Cookie 和 CSRF，宿主接管登录时不导出直登入口。
use super::{csrf_header, operation};
use openrust::support::facades::Config;
use serde_json::{Value, json};

fn state() -> Value {
    let link = json!({"type":["string","null"]});
    let flags = json!({"type":"boolean"});
    let fields = json!({"type":"array","items":{"type":"string"}});
    let data = json!({
        "type":"object",
        "properties":{
            "authenticated":flags,"allowed":flags,
            "csrf_token":{"type":"string"},
            "login_fields":fields, "login_methods":fields, "login_captcha":flags,
            "code_interval":{"type":"integer"},
            "login":link,"host_methods":{"type":["object","null"],"properties":{"api_tokens":{"type":"string","pattern":"^/[^/]"}}},
            "profile_available":flags,"password_update":link, "challenge":link
        },
        "required":["authenticated","allowed","csrf_token","login_fields","login_methods","login_captcha","code_interval","login","host_methods","profile_available","password_update","challenge"]
    });
    let mut op = operation("", "200", data, false);
    op.as_object_mut()
        .expect("会话操作应为对象")
        .remove("x-ability");
    op["security"] = json!([]);
    op
}

fn credentials() -> Value {
    let mut code = code_target();
    if let Some(properties) = code["properties"].as_object_mut() {
        properties.remove("captcha");
        properties.remove("captcha_id");
    }
    code["properties"]["code"] = json!({"type":"string","pattern":"^[0-9]{6}$","writeOnly":true});
    code["required"] = json!(["method", "login", "code"]);
    let identifier = json!({"type":"string","minLength":1});
    json!({"oneOf":[
        {"type":"object","required":["password"],"anyOf":[{"required":["login"]},{"required":["email"]},{"required":["phone"]},{"required":["username"]}],
        "properties":{"method":{"const":"password","type":"string"},"login":identifier,"email":identifier,"username":identifier,"phone":identifier,
        "captcha_id":{"type":"string"},"captcha":{"type":"string","pattern":"^[0-9]{5}$","writeOnly":true},
        "password":{"type":"string","writeOnly":true,"minLength":1}}},
        code
    ]})
}

fn code_target() -> Value {
    json!({"type":"object","additionalProperties":false,"required":["method","login"],
        "properties":{"method":{"type":"string","enum":["sms_code","email_code"]},"login":{"type":"string"},
        "captcha_id":{"type":"string"},"captcha":{"type":"string","pattern":"^[0-9]{5}$","writeOnly":true}}})
}

fn submit(mut op: Value, input: Value) -> Value {
    op["parameters"] = csrf_header();
    op["requestBody"] = json!({"required":true,"content":{"application/json":{"schema":input}}});
    op["responses"]["409"] = json!({"description":"已有登录会话"});
    op["responses"]["429"] = json!({"description":"请求过于频繁"});
    op["responses"]["503"] = json!({"description":"验证码服务不可用"});
    op
}

fn empty() -> Value {
    json!({"parameters":csrf_header(),"responses":{
        "204":{"description":"成功，无正文"},
        "401":{"description":"请先登录"},"403":{"description":"无权操作或 CSRF 校验失败"}
    }})
}

pub(super) fn describe(doc: &mut Value, host_login: bool) {
    let cookie = Config::string_or("session.cookie", "session");
    doc["components"]["securitySchemes"] =
        json!({"session":{"type":"apiKey","in":"cookie","name":cookie}});
    doc["security"] = json!([{"session":[]}]);
    doc["components"]["schemas"]["PermissionLabels"] = json!({"type":"object","additionalProperties":{"type":"object","required":["group","action"],"properties":{"group":{"type":"string"},"action":{"type":["string","null"]}}}});
    let paths = &mut doc["paths"];
    paths["/session"]["get"] = state();
    paths["/session/locale"]["delete"] = empty();
    paths["/logout"]["post"] = empty();
    if !host_login {
        paths["/login"]["post"] = submit(state(), credentials());
        let mut prompt = operation(
            "",
            "200",
            json!({"type":"object","required":["id","image","audio","expires_in"],
            "properties":{"id":{"type":"string"},"image":{"type":"string"},"audio":{"type":"string"},"expires_in":{"type":"integer"}}}),
            false,
        );
        prompt
            .as_object_mut()
            .expect("验证码操作应为对象")
            .remove("x-ability");
        prompt["security"] = json!([]);
        paths["/login/captcha"]["post"] = submit(prompt, json!({"type":"object"}));
        paths["/login"]["post"]["responses"]["422"] =
            json!({"description":"登录参数有误或图形验证码无效"});
        let mut issue = empty();
        issue["security"] = json!([]);
        issue["responses"]["404"] = json!({"description":"未启用该登录方式"});
        issue["responses"]["422"] = json!({"description":"参数校验失败"});
        paths["/login/code"]["post"] = submit(issue, code_target());
    }
    paths["/me"]["get"] = operation(
        "admin.access",
        "200",
        json!({
            "type":"object",
            "required":["id","abilities","permission_labels","personal_activity","manages_scopes","password_min","password_composition"],
            "properties":{
              "id":{"type":["integer","string"]},
              "abilities":{"type":"array","items":{"type":"string"}},
              "permission_labels":{"$ref":"#/components/schemas/PermissionLabels"},
              "personal_activity":{"type":"boolean"},"manages_scopes":{"type":"boolean"},
              "password_min":{"type":"integer"},"password_composition":{"type":"string","enum":["length","alphanumeric","mixed","strong"]}
            }
        }),
        false,
    );
}
