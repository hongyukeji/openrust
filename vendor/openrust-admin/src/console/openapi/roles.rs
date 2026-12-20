//! 权限预览与角色写入使用不同的快照，不能将下线能力重新提交为授权。
use super::{csrf_header, operation, query};
use serde_json::{Value, json};

mod groups;
mod members;

fn selection(id: &Value) -> Value {
    json!({"type":"object","required":["ids"],"additionalProperties":false,
        "properties":{"ids":{"type":"array","minItems":1,"maxItems":100,"uniqueItems":true,"items":id}}})
}

const ROLES: &str = "admin.roles.manage";
const USERS: &str = "admin.users.manage";

fn write(mut op: Value, schema: Value) -> Value {
    op["parameters"] = csrf_header();
    op["responses"]["409"] = json!({"description":"名称、编码或当前授权与快照冲突"});
    op["requestBody"] = json!({"required":true,"content":{"application/json":{"schema":schema}}});
    op
}

fn no_content(ability: &str) -> Value {
    json!({"parameters":csrf_header(),"x-ability":ability,"responses":{
        "204":{"description":"成功"},"401":{"description":"请先登录"},
        "403":{"description":"无权限或 CSRF 校验失败"},"404":{"description":"资源不存在"},
        "409":{"description":"角色已被引用"},"422":{"description":"参数无效"}
    }})
}

fn permissions(doc: &mut Value, role: &Value) {
    let names = json!({"type":"array","items":{"type":"string"},"uniqueItems":true});
    let mut snapshot = json!({"type":"object","additionalProperties":false,
    "required":["name","original","inactive"],"properties":{
        "name":{"type":"string"},"original":names,"inactive":names
    }});
    snapshot["properties"]["inactive"]["minItems"] = json!(1);
    let label = json!({"$ref":"#/components/schemas/PermissionLabels"});
    let sync = write(
        operation(
            ROLES,
            "200",
            json!({"type":"object","required":["removed"],"properties":{"removed":{"type":"integer"}}}),
            false,
        ),
        snapshot.clone(),
    );
    snapshot["required"] = json!(["role", "name", "original", "inactive"]);
    snapshot["properties"]["role"] = role["schema"].clone();
    let index = json!({"type":"object","required":["abilities","permission_labels","stale"],"properties":{
        "abilities":names,"permission_labels":label,"stale":{"type":"array","items":snapshot}
    }});
    doc["paths"]["/permissions"]["get"] = operation(ROLES, "200", index, false);
    doc["paths"]["/roles/{role}/permissions/sync"] = json!({"parameters":[role],"post":sync});
}

pub(super) fn describe(doc: &mut Value) {
    let id = json!({"type":"integer","minimum":1});
    let role = json!({"name":"role","in":"path","required":true,"schema":id});
    permissions(doc, &role);
    let name = json!({"type":"string","minLength":1,"maxLength":100});
    let code = json!({"type":"string"});
    let description = json!({"type":"string","maxLength":500});
    let abilities =
        json!({"type":"array","items":{"type":"string","maxLength":150},"uniqueItems":true});
    let original = json!({"type":"object","additionalProperties":false,"required":["name","code","abilities"],
        "properties":{"name":name,"code":code,"description":description,"abilities":abilities}});
    let roles = json!({"type":"array","items":{"type":"object",
        "required":["id","name","code","description","members","scoped","editable","abilities"],
        "properties":{"id":id,"name":name,"code":code,"description":description,"members":{"type":"integer"},
         "scoped":{"type":"boolean"},"editable":{"type":"boolean"},"abilities":abilities}
    }});
    let result = json!({"type":"object","required":["id"],"properties":{"id":id}});
    let mut form = json!({"type":"object","required":["name","abilities"],"properties":{
        "name":name,"code":{"type":["string","null"]},"description":{"type":["string","null"],"maxLength":500},"abilities":abilities
    }});
    form["properties"]["abilities"]["minItems"] = json!(1);
    form["properties"]["abilities"]["maxItems"] = json!(500);
    let paths = &mut doc["paths"];
    paths["/roles"]["get"] = operation(ROLES, "200", roles, false);
    paths["/roles"]["get"]["parameters"] = json!([
        query("search", json!({"type":"string","maxLength":100})),
        query("kind", json!({"type":"string","enum":["builtin","custom"]}))
    ]);
    paths["/roles"]["post"] = write(operation(ROLES, "201", result.clone(), false), form.clone());
    form["properties"]["original"] = original;
    let update = write(operation(ROLES, "200", result.clone(), false), form.clone());
    paths["/roles/{role}"] = json!({"parameters":[role],"put":update,"delete":no_content(ROLES)});
    form["required"] = json!(["name", "original"]);
    form["additionalProperties"] = json!(false);
    form["properties"]
        .as_object_mut()
        .expect("角色输入字段")
        .remove("abilities");
    let copy = write(operation(ROLES, "201", result, false), form);
    paths["/roles/{role}/copy"] = json!({"parameters":[role],"post":copy});
    let pairs = json!({"type":"array","items":{"type":"object","required":["id","name"],"properties":{"id":id,"name":{"type":"string"}}}});
    paths["/assignable-roles"]["get"] = operation(USERS, "200", pairs.clone(), false);
    for suffix in ["users", "candidates"] {
        let mut page = operation(USERS, "200", pairs.clone(), true);
        page["parameters"] = json!([
            role,
            query("search", json!({"type":"string"})),
            query("page", id.clone()),
            query(
                "per_page",
                json!({"type":"integer","minimum":1,"maximum":100})
            )
        ]);
        paths[format!("/roles/{{role}}/{suffix}")]["get"] = page;
    }
    paths["/roles/{role}/users/{user}"] = json!({
        "parameters":[role,{"name":"user","in":"path","required":true,"schema":id}],
        "put":no_content(USERS),"delete":no_content(USERS)
    });
    members::describe(doc, &id, &pairs);
    groups::describe(doc, &id, &pairs);
}
