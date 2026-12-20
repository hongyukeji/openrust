//! 组织目录按节点类型区分读写字段。任职和主岗使用部门、岗位联合标识。
use super::{operation, query, write};
use crate::organization_api::MANAGE;
use serde_json::{Value, json};

fn change(data: Value) -> Value {
    write(
        operation(MANAGE, "204", Value::Null, false),
        data,
        "节点仍在使用、任职冲突或原始选择已变化",
    )
}

fn directory(id: &Value, link: &Value) -> Value {
    let zero = json!({"type":"integer","minimum":0});
    let mut rows = json!({"type":"array","items":{"type":"object","required":["id","name","enabled","members"],"properties":{
        "id":id,"name":{"type":"string"},"enabled":{"type":"boolean"},"members":zero
    }}});
    let mut positions = rows.clone();
    positions["items"]["required"] = json!(["id", "name", "enabled", "members", "code"]);
    let props = &mut positions["items"]["properties"];
    props["department_id"] = id.clone();
    props["shared_organization_id"] = id.clone();
    props["code"] = json!({"type":"string"});
    rows["items"]["properties"]["leader_id"] = zero.clone();
    rows["items"]["properties"]["leader_name"] = json!({"type":["string","null"]});
    let mut companies = rows.clone();
    companies["items"]["required"] = json!([
        "id",
        "name",
        "enabled",
        "members",
        "leader_id",
        "leader_name",
        "is_default",
        "code"
    ]);
    companies["items"]["properties"]["code"] = json!({"type":"string"});
    companies["items"]["properties"]["is_default"] = json!({"type":"boolean"});
    rows["items"]["required"] = json!([
        "id",
        "name",
        "enabled",
        "members",
        "leader_id",
        "leader_name",
        "parent_id",
        "sort_order"
    ]);
    let props = &mut rows["items"]["properties"];
    props["parent_id"] = zero.clone();
    props["sort_order"] = zero;
    props["organization_id"] = id.clone();
    let mut index = operation(
        MANAGE,
        "200",
        json!({"type":"object","required":["companies","departments","positions","assignments"],"properties":{
            "companies":companies,"departments":rows,"positions":positions,"assignments":link
        }}),
        false,
    );
    index["parameters"] = json!([query("user", id.clone())]);
    index
}

fn save(id: &Value, status: &str) -> Value {
    let mut company = json!({"type":"object","required":["name"],"additionalProperties":false,"properties":{"name":{"type":"string","minLength":1,"maxLength":100}}});
    let mut department = company.clone();
    department["description"] = json!("departments 可指定所属组织、上级及顺序");
    let props = &mut department["properties"];
    props["organization_id"] = id.clone();
    props["parent_id"] = json!({"type":"integer","minimum":0});
    props["sort_order"] = json!({"type":"integer","minimum":0,"maximum":999999});
    let mut position = company.clone();
    position["description"] = json!("positions 可指定所属部门及编码");
    position["properties"]["department_id"] = id.clone();
    position["properties"]["code"] = json!({"type":["string","null"]});
    company["description"] = json!("companies 只提交名称");
    let saved = json!({"type":"object","required":["id"],"properties":{"id":id}});
    write(
        operation(MANAGE, status, saved, false),
        json!({"anyOf":[company,department,position]}),
        "名称、编码、上级或引用冲突",
    )
}

pub(super) fn describe(doc: &mut Value) {
    let paths = &mut doc["paths"];
    let id = json!({"type":"integer","minimum":1});
    let param = |name: &str| json!({"in":"path","name":name,"required":true,"schema":id});
    let kind = json!({"in":"path","name":"kind","required":true,"schema":{"type":"string","enum":["companies","departments","positions"]}});
    let record = param("record");
    let user = param("user");
    let link = json!({"type":"array","items":{"type":"object","required":["department","position","primary"],
      "properties":{"department":id,"position":id,"primary":{"type":"boolean"}}}});
    paths["/organization"]["get"] = directory(&id, &link);
    paths["/organization/{kind}"] = json!({"parameters":[kind],"post":save(&id,"201")});
    paths["/organization/{kind}/{record}"] =
        json!({"parameters":[kind,record],"put":save(&id,"200"),"delete":change(Value::Null)});
    let status = json!({"type":"object","required":["enabled"],"properties":{"enabled":{"type":"boolean"}},"additionalProperties":false});
    paths["/organization/{kind}/{record}/status"] =
        json!({"parameters":[kind,record],"put":change(status)});
    let default = json!({"type":"object","required":["original"],"properties":{"original":id},"additionalProperties":false});
    paths["/organization/companies/{record}/default"] =
        json!({"parameters":[record],"put":change(default)});
    let zero = json!({"type":"integer","minimum":0});
    let leader = json!({"type":"object","required":["original","leader_id"],"properties":{"original":zero,"leader_id":zero},"additionalProperties":false});
    for node in ["companies", "departments"] {
        paths[format!("/organization/{node}/{{record}}/leader")] =
            json!({"parameters":[record],"put":change(leader.clone())});
    }
    let mut members = json!({"type":"array","items":{"type":"object","required":["id","name"],"properties":{"id":id,"name":{"type":"string"}}}});
    let mut page = operation(MANAGE, "200", members.clone(), true);
    page["parameters"] = json!([
        query("search", json!({"type":"string"})),
        query("page", id.clone()),
        query(
            "per_page",
            json!({"type":"integer","minimum":1,"maximum":100})
        )
    ]);
    paths["/organization/{kind}/{record}/members"] = json!({"parameters":[kind,record],"get":page});
    members["items"]["properties"]["assignments"] = link;
    page["responses"]["200"]["content"]["application/json"]["schema"]["properties"]["data"] =
        members;
    if let Some(params) = page["parameters"].as_array_mut() {
        params.push(query(
            "assignment",
            json!({"type":"string","pattern":"^(companies|departments|positions):[1-9][0-9]*$"}),
        ));
        params.push(query(
            "with_assignments",
            json!({"type":"string","enum":["1"]}),
        ));
    }
    paths["/organization/users"]["get"] = page;
    let job = json!({"type":["object","null"],"required":["department","position"],"properties":{"department":id,"position":id},"additionalProperties":false});
    let primary = json!({"type":"object","required":["original","primary"],"properties":{"original":job,"primary":job},"additionalProperties":false});
    paths["/organization/users/{user}/primary"] =
        json!({"parameters":[user],"put":change(primary)});
    let destination = json!({"type":"object","required":["organization","department","position"],"properties":{"organization":id,"department":id,"position":id},"additionalProperties":false});
    paths["/organization/members/{user}/{department}/{position}"] = json!({"parameters":[user,param("department"),param("position")],
        "put":change(Value::Null),"patch":change(destination),"delete":change(Value::Null)});
}
