//! 公开实际可见的菜单与页面目录结构。权限和可见性仍按每次请求求值。
use super::{csrf_header, operation};
use serde_json::{Value, json};

const MANAGE: &str = "admin.menus.manage";

fn entry() -> Value {
    let label = json!({"type":"string","minLength":1,"maxLength":100});
    json!({
        "type":"object","required":["resource","label"],"additionalProperties":false,
        "properties":{
            "resource":label, "label":label, "group":label,
            "subgroups":{"type":"array","maxItems":crate::panel::menus::MAX_DEPTH - 1,"uniqueItems":true,"items":label},
            "href":{"type":"string"},"unplaced":{"type":"boolean"},
            "personal":{"type":"boolean"},"personal_tasks":{"type":"boolean"},
            "dashboard_order":{"type":"integer","minimum":0,"maximum":65535},
            "options":{"type":"object","additionalProperties":false,"properties":{
                "labels":{"type":"object","additionalProperties":label},
                "icon":{"type":"string"},"ability":{"type":"string"},
                "hidden":{"type":"boolean"},"disabled":{"type":"boolean"}
            }}
        }
    })
}

fn page() -> Value {
    let labels = json!({"type":"array","minItems":3,"maxItems":3,"items":{"type":"string"}});
    let list = json!({"type":"array","items":{"type":"string"}});
    json!({"type":"object","required":["id","name","group","section","kind","fields","filters","actions","target","connected","tab"],
      "properties":{
        "id":{"type":"string"},"name":labels,"group":labels,"section":labels,
        "kind":{"type":"string"},"fields":list,"filters":list,"actions":list,"target":{"type":["string","null"]},
        "connected":{"type":"boolean"},"tab":{"type":"string"}
      }
    })
}

pub(super) fn describe(doc: &mut Value) {
    doc["components"]["schemas"]["MenuItem"] = entry();
    doc["components"]["schemas"]["AdminPage"] = page();
    let paths = &mut doc["paths"];
    let menus = json!({"type":"array","items":{"$ref":"#/components/schemas/MenuItem"}});
    paths["/menus"]["get"] = operation("admin.access", "200", menus.clone(), false);
    paths["/menus"]["get"]["responses"]["200"]["content"]["application/json"]["schema"]["properties"]
        ["menu_depth"] =
        json!({"type":"integer","minimum":2,"maximum":crate::panel::menus::MAX_DEPTH});
    paths["/menus"]["get"]["parameters"] = json!([{"in":"query","name":"pages","description":"展开当前账号可访问的独立页面","schema":{"type":"integer","enum":[0,1],"default":0}}]);
    let mut items = menus.clone();
    items["minItems"] = json!(1);
    items["maxItems"] = json!(500);
    paths["/menus"]["put"] = json!({
        "x-ability":MANAGE, "parameters":csrf_header(),
        "requestBody":{"required":true,"content":{"application/json":{"schema":{
            "type":"object","required":["items"],"properties":{"items":items,"original":menus}
        }}}},
        "responses":{"204":{"description":"保存成功"},"401":{"description":"请先登录"},
            "403":{"description":"无权限或 CSRF 校验失败"},"409":{"description":"菜单已变化，请重新读取"},
            "422":{"description":"菜单项或层级无效"}}
    });
    let page = json!({"$ref":"#/components/schemas/AdminPage"});
    paths["/dashboard/pages"]["get"] =
        operation(MANAGE, "200", json!({"type":"array","items":page}), false);
    let mut detail = operation(MANAGE, "200", page, false);
    detail["parameters"] =
        json!([{"in":"path","name":"page","required":true,"schema":{"type":"string"}}]);
    paths["/dashboard/pages/{page}"]["get"] = detail;
}
