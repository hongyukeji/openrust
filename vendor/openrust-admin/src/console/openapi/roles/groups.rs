//! 用户分组只维护分类，角色授权仍走独立的角色接口。
use super::{USERS, no_content, operation, query, selection, write};
use serde_json::{Value, json};

fn index(id: &Value, form: &Value) -> Value {
    let mut group = form.clone();
    group["required"] = json!(["id", "name", "code", "enabled", "description", "members"]);
    group["properties"]["description"] = json!({"type":"string","maxLength":500});
    group["properties"]["id"] = id.clone();
    group["properties"]["members"] = json!({"type":"integer","minimum":0});
    let mut list = operation(USERS, "200", json!({"type":"array","items":group}), true);
    // 不带分页参数时列表用于下拉框，返回所有匹配项且没有 meta。
    list["responses"]["200"]["content"]["application/json"]["schema"]["required"] = json!(["data"]);
    list["parameters"] = json!([
        query(
            "search",
            json!({"type":"string","minLength":1,"maxLength":100})
        ),
        query("enabled", json!({"type":"string","enum":["0","1"]})),
        query("member_id", id.clone()),
        query("page", id.clone()),
        query(
            "per_page",
            json!({"type":"integer","minimum":1,"maximum":100})
        )
    ]);
    list
}

pub(super) fn describe(doc: &mut Value, id: &Value, pairs: &Value) {
    let record = json!({"name":"record","in":"path","required":true,"schema":id});
    let form = json!({"type":"object","additionalProperties":false,
        "required":["name","code","enabled"],"properties":{
            "name":{"type":"string","minLength":1,"maxLength":100},
            "code":{"type":"string","pattern":"^[a-zA-Z0-9_-]{1,64}$"},
            "enabled":{"type":"boolean"},"description":{"type":["string","null"],"maxLength":500}
        }
    });
    let mut update = form.clone();
    update["properties"]["original"] = form.clone();
    let save = |status, body| {
        let data = json!({"type":"object","required":["id"],"properties":{"id":id}});
        let mut op = write(operation(USERS, status, data, false), body);
        op["responses"]["409"] = json!({"description":"分组标识重复或原始分组快照已过期"});
        op
    };
    let paths = &mut doc["paths"];
    let mut delete = no_content(USERS);
    delete["responses"]["409"] = json!({"description":"分组仍有成员"});
    paths["/roles/groups"] = json!({"get":index(id,&form),"post":save("201",form)});
    paths["/roles/groups/{record}"] =
        json!({"parameters":[record],"put":save("200",update),"delete":delete});
    for suffix in ["members", "candidates"] {
        let mut page = operation(USERS, "200", pairs.clone(), true);
        page["parameters"] = json!([
            query("search", json!({"type":"string"})),
            query("assignment", json!({"type":"string"})),
            query("page", id.clone()),
            query(
                "per_page",
                json!({"type":"integer","minimum":1,"maximum":100})
            )
        ]);
        paths[format!("/roles/groups/{{record}}/{suffix}")] =
            json!({"parameters":[record],"get":page});
    }
    let mut change = write(no_content(USERS), selection(id));
    change["responses"]["409"] = json!({"description":"成员归属冲突或目标分组已停用"});
    for method in ["put", "delete"] {
        paths["/roles/groups/{record}/members"][method] = change.clone();
    }
    paths["/roles/groups/{record}/transfer/{destination}"] = json!({
        "parameters":[record,{"name":"destination","in":"path","required":true,"schema":id}],"post":change
    });
}
