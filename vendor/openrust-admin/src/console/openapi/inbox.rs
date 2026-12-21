//! 消息记录按收件人隔离。个人活动和全局审计使用不同的查询条件与字段。
use super::{csrf_header, operation, query};
use serde_json::{Value, json};

pub(super) fn describe(paths: &mut Value) {
    let text = json!({"type":"string"});
    let dashboard = json!({
        "type":"object","required":["counts","links"],"properties":{
            "counts":{"type":"object","additionalProperties":{"type":"integer","minimum":0}},
            "links":{"type":"array","items":{"type":"object","required":["name","url"],
                "properties":{"name":text,"url":text}}},
            "versions":{"type":"object","description":"仅授予 admin.system.view 时返回",
                "required":["framework","admin"],"properties":{"framework":text,"admin":text}}
        }
    });
    paths["/dashboard"] = json!({"get":operation("admin.access", "200", dashboard, false)});
    if paths.get("/notifications").is_none() {
        notifications(paths);
    }
    #[cfg(feature = "activitylog")]
    {
        paths["/me/activity"] = json!({"get":audit(true)});
        paths["/audit"] = json!({"get":audit(false)});
        describe_risks(paths);
        #[cfg(feature = "telescope")]
        describe_exceptions(paths);
        #[cfg(feature = "excel")]
        {
            let mut export = operation("admin.audit.export", "200", Value::Null, false);
            export["x-required-abilities"] = json!(["admin.audit.view", "admin.audit.export"]);
            let mut parameters = csrf_header();
            if let (Some(fields), Some(extra)) = (
                parameters.as_array_mut(),
                paths["/audit"]["get"]["parameters"].as_array(),
            ) {
                fields.extend(extra.iter().cloned());
            }
            export["parameters"] = parameters;
            export["responses"]["200"]["content"] =
                json!({"text/csv":{"schema":{"type":"string","format":"binary"}}});
            paths["/audit/export"] = json!({"post":export});
        }
    }
}

fn notifications(paths: &mut Value) {
    let optional = json!({"type":["string","null"]});
    let item = json!({"type":"object",
    "required":["id","type","sender","resource","title","body","created_at","unread"],
    "properties":{
        "id":{"type":"string"},"type":{"type":"string"},"sender":optional,"resource":optional,
        "title":optional,"body":optional,"created_at":{"type":"string"},"unread":{"type":"boolean"}
    }});
    let mut index = operation(
        "admin.access",
        "200",
        json!({"type":"array","items":item,"maxItems":20}),
        true,
    );
    let day = json!({"type":"string","format":"date","description":"UTC 日期，含当日"});
    index["parameters"] = json!([
        query(
            "page",
            json!({"type":"integer","minimum":1,"maximum":u32::MAX})
        ),
        query("unread", json!({"type":"integer","enum":[0,1]})),
        query(
            "type",
            json!({"type":"string","minLength":1,"maxLength":255})
        ),
        query("created_from", day.clone()),
        query("created_through", day)
    ]);
    paths["/notifications"] = json!({"get":index});
    let mut mark = operation("admin.access", "204", Value::Null, false);
    mark["parameters"] = csrf_header();
    let mut all = mark.clone();
    all["requestBody"] = json!({"required":true,"content":{"application/json":{"schema":{
        "type":"object","additionalProperties":false,"maxProperties":0
    }}}});
    paths["/notifications/read"] = json!({"put":all});
    paths["/notifications/{notification}/read"] = json!({
        "parameters":[{"in":"path","name":"notification","required":true,
            "schema":{"type":"string","format":"uuid"}}],
        "put":mark,"delete":mark
    });
}

#[cfg(feature = "activitylog")]
fn audit(personal: bool) -> Value {
    let seconds = json!({"type":"integer","minimum":0,"maximum":253402300799_i64,"description":"Unix 秒，起点包含，终点不包含"});
    let positive = json!({"type":"integer","minimum":1});
    let count = json!({"type":"integer","minimum":0});
    let text = json!({"type":"string"});
    let optional = json!({"type":["string","null"]});
    let mut params = vec![
        query("before", positive.clone()),
        query("created_from", seconds.clone()),
        query("created_before", seconds),
        query(
            "status",
            json!({"type":"integer","minimum":100,"maximum":599}),
        ),
        query("event", json!({"type":"string","maxLength":160})),
    ];
    let mut fields = json!({
        "id":positive,"event":optional,"actor":optional,"ip":optional,
        "created_at":{"type":"integer","description":"Unix 毫秒"},
        "status":count,"record":count,"resource":text,"action":text
    });
    fields["module"] = text.clone();
    params.push(query(
        "module",
        json!({"type":"string","pattern":"^[A-Za-z0-9_-]{1,128}$"}),
    ));
    params.push(query("channel",json!({"type":"string","enum":["password","email_code","sms_code","two_factor","passkey","socialite","oidc"],"description":"仅用于登录事件"})));
    fields["platform"] = text.clone();
    let ability = if personal {
        "admin.access"
    } else {
        let link = json!({"type":"string","pattern":"^[A-Za-z0-9]{32}$","description":"审计关联号，不含会话凭据"});
        params.push(query("session_ref", link.clone()));
        fields["session_ref"] = link;
        params.push(query("actor", positive));
        params.push(query(
            "assignment",
            json!({"type":"string","pattern":"^(companies|departments|positions):[1-9][0-9]*$","description":"按当前任职筛选，需 admin.organization.manage，范围内最多 1000 人"}),
        ));
        for key in [
            "revoked",
            "changed",
            "role",
            "user",
            "department",
            "position",
            "destination",
        ] {
            fields[key] = count.clone();
        }
        fields["ids"] = json!({"type":"array","maxItems":100,"items":count});
        fields["results"] = json!({"type":"array","items":{"type":"object","required":["id","status"],
            "properties":{"id":text,"status":text}}});
        fields["request_id"] = text.clone();
        fields["targets"] = json!({"type":"array","items":text});
        fields["changes"] = json!({"type":"object","description":"可公开的版本差异与已脱敏字段"});
        fields["mode"] = text;
        "admin.audit.view"
    };
    let item =
        json!({"type":"object","required":["id","event","actor","created_at"],"properties":fields});
    let mut list = operation(
        ability,
        "200",
        json!({"type":"object","required":["items","next"],"properties":{
            "items":{"type":"array","maxItems":20,"items":item},"next":{"type":["integer","null"]}
        }}),
        false,
    );
    list["parameters"] = json!(params);
    list
}

#[cfg(feature = "activitylog")]
fn describe_risks(paths: &mut Value) {
    let id = json!({"type":"integer","minimum":1});
    let risk = json!({"type":"string","enum":["denied","revoke","reset","permissions"]});
    let severity = json!({"type":"string","enum":["warning","high"]});
    let state = json!({"type":"string","enum":["open","acknowledged","resolved"]});
    let result =
        json!({"type":"string","enum":["acknowledged","verified","contained","false_positive"]});
    let action = json!({"type":"object","required":["actor","created_at","result"],"properties":{"actor":{"type":"string"},"created_at":{"type":"integer"},"result":result}});
    let item = json!({"type":"object","required":["id","event","created_at","risk","severity","state"],"properties":{"id":id,"event":{"type":"string"},"actor":{"type":["string","null"]},"created_at":{"type":"integer"},"risk":risk,"severity":severity,"state":state,"acknowledged":action,"resolved":action,"request_id":{"type":"string"},"user":id,"role":id,"status":{"type":"integer"}}});
    let data = json!({"type":"object","required":["items","next"],"properties":{"items":{"type":"array","items":item,"maxItems":20},"next":{"type":["integer","null"]}}});
    let mut list = operation("admin.audit.view", "200", data, false);
    list["parameters"] = json!([
        query("before", id.clone()),
        query("risk", risk),
        query("severity", severity),
        query("state", state)
    ]);
    paths["/audit/risks"] = json!({"get":list});
    let payload = json!({"type":"object","required":["result"],"additionalProperties":false,"properties":{"result":result}});
    let response =
        json!({"type":"object","required":["id","result"],"properties":{"id":id,"result":result}});
    let mut op = super::write(
        operation("admin.audit.respond", "200", response, false),
        payload,
        "事件状态已变化，请刷新后操作",
    );
    op["x-required-abilities"] = json!(["admin.audit.view", "admin.audit.respond"]);
    if let Some(parameters) = op["parameters"].as_array_mut() {
        parameters.push(json!({"name":"record","in":"path","required":true,"schema":id}));
    }
    paths["/audit/risks/{record}"] = json!({"post":op});
}

#[cfg(all(feature = "telescope", feature = "activitylog"))]
fn describe_exceptions(paths: &mut Value) {
    let id = json!({"type":"string","format":"uuid"});
    let text = json!({"type":["string","null"]});
    let frame = json!({"type":"object","properties":{"file":text,"line":{"type":["integer","null"]},"function":text}});
    let sample = json!({"type":"object","required":["id","occurrences","resolved"],"properties":{"id":id,"class":text,"module":text,"environment":text,"request_id":text,"occurrences":{"type":"integer"},"first_at":text,"last_at":text,"resolved":{"type":"boolean"}}});
    let page = json!({"type":"object","required":["enabled","items","next"],"properties":{"enabled":{"type":"boolean"},"items":{"type":"array","items":sample},"next":{"type":["integer","null"]}}});
    let mut list = operation("admin.exceptions.view", "200", page, false);
    let seconds = json!({"type":"integer","minimum":0});
    let name = json!({"type":"string","maxLength":160});
    list["parameters"] = json!([
        query("class", name.clone()),
        query("module", name),
        query("created_from", seconds.clone()),
        query("created_before", seconds),
        query("before", json!({"type":"integer","minimum":1}))
    ]);
    list["x-required-abilities"] = json!(["admin.audit.view", "admin.exceptions.view"]);
    paths["/audit/exceptions"] = json!({"get":list});
    let trace = json!({"type":"object","properties":{"location":frame,"frames":{"type":"array","items":frame,"maxItems":50}}});
    for (path, method, ability, code, data) in [
        ("trace", "get", "admin.exceptions.trace", "200", trace),
        (
            "resolve",
            "post",
            "admin.exceptions.resolve",
            "204",
            Value::Null,
        ),
    ] {
        let mut op = operation(ability, code, data, false);
        op["x-required-abilities"] = json!(["admin.audit.view", "admin.exceptions.view", ability]);
        op["parameters"] = if method == "post" {
            csrf_header()
        } else {
            json!([])
        };
        if let Some(params) = op["parameters"].as_array_mut() {
            params.push(json!({"name":"incident","in":"path","required":true,"schema":id}));
        }
        op["responses"]["404"] = json!({"description":"未启用采集或异常不存在"});
        if method == "post" {
            op["responses"]["409"] = json!({"description":"异常已处理或有新记录"});
        }
        paths[format!("/audit/exceptions/{{incident}}/{path}")] = json!({method:op});
    }
}
