use super::{operation, write};
use serde_json::{Value, json};

pub(super) fn describe(paths: &mut Value) {
    let grant = "admin.announcements.manage";
    let positive = json!({"type":"integer","minimum":1});
    let nonnegative = json!({"type":"integer","minimum":0});
    let status = json!({"type":"string","enum":["draft","published","withdrawn"]});
    let title = json!({"type":"string","minLength":1,"maxLength":160});
    let body = json!({"type":"string","minLength":1,"maxLength":20000});
    let draft = json!({"type":"object","additionalProperties":false,
        "properties":{"title":title,"content":body,"starts_at":nonnegative,"expires_at":positive,"department_id":nonnegative,"pinned":{"type":"boolean"}},
        "required":["title","content","starts_at","expires_at","department_id","pinned"]});
    let mut public = json!({"id":positive,"title":title,"content":body,"starts_at":nonnegative,"expires_at":positive,"pinned":{"type":"boolean"},"published_at":nonnegative});
    for (path, ability) in [
        ("/me/announcements", "admin.access"),
        ("/announcements", grant),
    ] {
        let mut params = vec![json!({"in":"query","name":"page","schema":positive})];
        if ability == grant {
            for key in ["from", "until"] {
                params.push(json!({"in":"query","name":key,"schema":nonnegative}));
            }
            params.push(json!({"in":"query","name":"status","schema":status}));
            for key in ["department_id", "withdrawn_at", "recipient_count"] {
                public[key] = nonnegative.clone();
            }
            public["status"] = status.clone();
            public["department_name"] = json!({"type":"string"});
            public["revision"] = positive.clone();
        }
        let keys = public
            .as_object()
            .expect("公告字段")
            .keys()
            .collect::<Vec<_>>();
        let mut list = operation(
            ability,
            "200",
            json!({"type":"array","items":{"type":"object","properties":public,"required":keys}}),
            true,
        );
        list["parameters"] = json!(params);
        paths[path]["get"] = list;
    }
    paths["/announcements"]["post"] = write(
        operation(
            grant,
            "201",
            json!({"type":"object","properties":{"id":positive},"required":["id"]}),
            false,
        ),
        draft.clone(),
        "草稿冲突",
    );
    paths["/announcements/departments"]["get"] = operation(
        grant,
        "200",
        json!({"type":"array","items":{"type":"object","properties":{"id":nonnegative,"name":{"type":"string"}},"required":["id","name"]}}),
        false,
    );
    let parameter = json!({"in":"path","name":"announcement","required":true,"schema":positive});
    let mut preview = operation(
        grant,
        "200",
        json!({"type":"object","properties":{"revision":positive,"count":nonnegative,"sample":{"type":"array","maxItems":10,"items":{"type":"object","properties":{"id":positive,"name":{"type":["string","null"]}},"required":["id","name"]}}},"required":["revision","count","sample"]}),
        false,
    );
    preview["parameters"] = json!([parameter]);
    preview["responses"]["409"] = json!({"description":"请重新核对草稿和部门"});
    paths["/announcements/{announcement}/audience"]["get"] = preview;
    let actions = json!({"oneOf":[
       {"type":"object","additionalProperties":false,"properties":{"action":{"const":"edit"},"revision":positive,"draft":draft},"required":["action","revision","draft"]},
       {"type":"object","additionalProperties":false,"properties":{"action":{"const":"publish"},"revision":positive,"count":positive},"required":["action","revision","count"]},
       {"type":"object","additionalProperties":false,"properties":{"action":{"const":"withdraw"},"revision":positive},"required":["action","revision"]}
    ]});
    let mut change = write(
        operation(grant, "204", Value::Null, false),
        actions,
        "公告或接收人数已改变，请刷新",
    );
    change["parameters"]
        .as_array_mut()
        .expect("请求头参数")
        .push(parameter);
    paths["/announcements/{announcement}"]["patch"] = change;
}
