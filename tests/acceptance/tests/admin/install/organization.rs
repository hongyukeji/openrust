use super::*;
const ORG: &str = "organization";
const COMPANIES: &str = "organization/companies";
const DEPTS: &str = "organization/departments";
const POSTS: &str = "organization/positions";
const GROUPS: &str = "roles/groups";
fn groups(c: &Client, reader: &Value) -> (u64, u64) {
    let input = json!({"name":"Editors","code":"Editorial","description":"Team","enabled":true});
    let snapshot = updated(&input, json!({"code":"editorial"}));
    c.write(
        "POST",
        GROUPS,
        422,
        updated(&input, json!({"code":"bad code"})),
    );
    let key = c.insert(GROUPS, input.clone());
    let item = format!("{GROUPS}/{key}");
    let members = format!("{item}/members");
    c.write("POST", GROUPS, 409, snapshot.clone());
    c.write("PUT", &members, 422, json!({"ids":[1,1]}));
    c.write("PUT", &members, 404, json!({"ids":[1,999999]}));
    assert_eq!(c.get(&members), json!([]));
    c.write("PUT", &members, 204, json!({"ids":[1,2]}));
    assert_eq!(c.get(GROUPS)[0]["members"], 2);
    assert_eq!(&c.get(&format!("{members}?search=Reader")), reader);
    assert_eq!(c.get(&format!("{item}/candidates")), json!([]));
    assert_eq!(
        c.host
            .rows("SELECT 1 FROM admin_role_users WHERE user_id=2"),
        json!([])
    );
    c.write("DELETE", &item, 409, Null);
    c.write(
        "PUT",
        &item,
        200,
        updated(&input, json!({"enabled":false,"original":snapshot})),
    );
    c.write(
        "PUT",
        &item,
        409,
        updated(&input, json!({"name":"Stale","original":snapshot})),
    );
    assert_eq!(
        c.get("audit?event=admin.api.groups.update")["items"][0]["status"],
        409
    );
    c.write("PUT", &item, 422, updated(&input, json!({"original":null})));
    c.write("DELETE", &members, 409, json!({"ids":[2,999999]}));
    assert_eq!(c.get(GROUPS)[0]["members"], 2);
    let team = updated(
        &input,
        json!({"name":"Archive","code":"archive","enabled":false}),
    );
    let dest = c.insert(GROUPS, team.clone());
    let archive = format!("{GROUPS}/{dest}");
    for bad in [
        "page=0",
        "per_page=101",
        "enabled=2",
        &format!("search={}", "a".repeat(101)),
    ] {
        c.deny(&format!("{GROUPS}?{bad}"), 422);
    }
    for (page, ids) in [(1, vec![dest]), (2, vec![key]), (3, vec![])] {
        let result = c.read(&format!("{GROUPS}?page={page}&per_page=1&enabled=0"));
        assert_eq!(result["meta"]["total"], 2);
        assert_eq!(identifiers(&result["data"]), ids);
    }
    for term in ["EDITORIAL", "ditors"] {
        let result = c.read(&format!(
            "{GROUPS}?page=1&member_id=2&enabled=0&search={term}"
        ));
        assert_eq!(result["meta"]["total"], 1);
        assert_eq!(
            result["data"][0],
            updated(&snapshot, json!({"id":key,"enabled":false,"members":2}))
        );
    }
    for term in ["_", "%25", "!"] {
        assert_eq!(c.get(&format!("{GROUPS}?search={term}")), json!([]));
    }
    let transfer = format!("{item}/transfer/{dest}");
    c.deny("roles/groups?member_id=0", 422);
    c.write(
        "POST",
        &format!("{item}/transfer/{key}"),
        422,
        json!({"ids":[1]}),
    );
    c.write("POST", &transfer, 409, json!({"ids":[1]}));
    c.write(
        "PUT",
        &archive,
        200,
        updated(&team, json!({"enabled":true})),
    );
    c.write("POST", &transfer, 409, json!({"ids":[1,999999]}));
    c.write(
        "PUT",
        &format!("{archive}/members"),
        204,
        json!({"ids":[2]}),
    );
    c.host
        .sql("UPDATE users SET created_at='2024-02-29 23:59:59.999' WHERE id=2");
    for (dates, expected) in [
        (
            "created_from=2024-02-29&created_through=2024-02-29",
            vec![2],
        ),
        ("created_from=2024-03-01", vec![]),
        ("created_through=2024-02-28", vec![]),
        (
            &format!("group_id={dest}&created_from=2024-02-29&status=unassigned"),
            vec![2],
        ),
    ] {
        assert_eq!(
            identifiers(&c.get(&format!("roles/members?{dates}"))["items"]),
            expected
        );
    }
    for bad in [
        "created_from=2023-02-29",
        "created_through=2024-03-01T00:00:00",
        "created_from=2024-03-01&created_through=2024-02-29",
        "group_id=-1",
        "group_id=unknown",
        "group_id=999999",
    ] {
        c.deny(&format!("roles/members?{bad}"), 422);
    }
    assert_eq!(c.read("roles/members?group_id=0")["meta"]["total"], 0);
    let filtered = c.read(&format!(
        "roles/members?group_id={key}&search=Reader&status=unassigned&per_page=1"
    ));
    assert_eq!(filtered["meta"]["total"], 1);
    let account = &filtered["data"]["items"][0];
    assert_eq!(account["group_ids"], json!([key, dest]));
    assert_eq!(record(&filtered["data"]["groups"], key)["enabled"], false);
    assert_eq!(account["role_ids"], json!([]));
    (key, dest)
}

pub(super) fn check(c: &Client, context: &mut Value) {
    let initial = c.get(ORG);
    for resource in ["departments", "positions"] {
        assert_eq!(initial[resource], json!([]));
    }
    let [default] = array(&initial["companies"]) else {
        panic!("缺少唯一默认组织")
    };
    assert_eq!(default["code"], "default");
    assert_eq!(default["enabled"], true);
    assert_eq!(default["is_default"], true);
    let first = number(&default["id"]);
    let first_path = format!("{COMPANIES}/{first}");
    c.write("DELETE", &first_path, 409, json!({}));
    c.write(
        "PUT",
        &format!("{first_path}/status"),
        409,
        json!({"enabled":false}),
    );
    c.write("PUT", &first_path, 200, json!({"name":"Head office"}));
    let old = c.insert(DEPTS, json!({"name":"Headquarters"}));
    let shared = c.insert(POSTS, json!({"name":"Legacy position"}));
    let company = c.insert(COMPANIES, json!({"name":"Publishing"}));
    let other = c.insert(COMPANIES, json!({"name":"External"}));
    let company_leader = format!("{COMPANIES}/{company}/leader");
    let company_roster = format!("{COMPANIES}/{company}/members");
    let switch = format!("{COMPANIES}/{company}/default");
    c.write("PUT", &switch, 422, json!({}));
    for status in [204, 409] {
        c.write("PUT", &switch, status, json!({"original":first}));
    }
    let newsroom = c.insert(DEPTS, json!({"name":"Newsroom"}));
    let data = c.get(ORG);
    assert_eq!(
        array(&data["companies"])
            .iter()
            .filter(|r| r["is_default"] == true)
            .map(|r| number(&r["id"]))
            .collect::<Vec<_>>(),
        [company]
    );
    assert_eq!(record(&data["companies"], first)["code"], "default");
    assert_eq!(array(&data["departments"]).len(), 2);
    for (department, id) in [(old, first), (newsroom, company)] {
        assert_eq!(
            record(&data["departments"], department)["organization_id"],
            id
        );
    }
    c.write(
        "PUT",
        &format!("{ORG}/members/2/{newsroom}/{shared}"),
        422,
        json!({}),
    );
    for method in ["PUT", "DELETE"] {
        c.write(
            method,
            &format!("{ORG}/members/2/{old}/{shared}"),
            204,
            json!({}),
        );
    }
    assert!(
        array(&c.get("audit?event=admin.api.organization.default")["items"])
            .iter()
            .any(|r| r["action"] == "set_default" && r["ids"] == json!([first, company]))
    );
    c.write(
        "PUT",
        &format!("{first_path}/default"),
        204,
        json!({"original":company}),
    );
    let branch = c.insert(
        DEPTS,
        json!({"name":"Local","organization_id":company,"parent_id":newsroom}),
    );
    let leaf = c.insert(
        DEPTS,
        json!({"name":"Desk","organization_id":company,"parent_id":branch}),
    );
    let editor = c.insert(POSTS, json!({"name":"Editor","department_id":newsroom}));
    let reporter = c.insert(POSTS, json!({"name":"Reporter","department_id":leaf}));
    let scopes = c.get("roles/scopes");
    assert_eq!(scopes["department_tree"], true);
    let desk = record(&scopes["departments"], leaf);
    assert_eq!(desk["parent_id"], branch);
    assert_eq!(desk["organization_name"], "Publishing");
    let parent = format!("{DEPTS}/{newsroom}");
    for invalid in [json!(leaf), json!(newsroom), json!(999999), json!(-1)] {
        c.write(
            "PUT",
            &parent,
            422,
            json!({"name":"Newsroom","parent_id":invalid}),
        );
    }
    c.write(
        "PUT",
        &parent,
        409,
        json!({"name":"Newsroom","organization_id":other}),
    );
    c.write("DELETE", &parent, 409, json!({}));
    c.write(
        "POST",
        DEPTS,
        422,
        json!({"name":"Bad","organization_id":other,"parent_id":branch}),
    );
    let leaf_path = format!("{DEPTS}/{leaf}");
    let leader = format!("{leaf_path}/leader");
    let dept_status = format!("{leaf_path}/status");
    let jobs = format!("{ORG}/members/2/{leaf}/{reporter}");
    c.write(
        "PUT",
        &format!("{parent}/status"),
        409,
        json!({"enabled":false}),
    );
    c.write("PUT", &dept_status, 422, json!({"enabled":0}));
    c.write("PUT", &dept_status, 204, json!({"enabled":false}));
    c.write(
        "POST",
        DEPTS,
        409,
        json!({"name":"Blocked","organization_id":company,"parent_id":leaf}),
    );
    c.write(
        "POST",
        POSTS,
        409,
        json!({"name":"Blocked","department_id":leaf}),
    );
    c.write("PUT", &jobs, 409, json!({}));
    assert!(!identifiers(&c.get("roles/scopes")["departments"]).contains(&leaf));
    assert_eq!(record(&c.get(ORG)["departments"], leaf)["enabled"], false);
    c.write("PUT", &dept_status, 204, json!({"enabled":true}));
    let actions = c.get("audit?event=admin.api.organization.status");
    assert_eq!(
        array(&actions["items"])
            .iter()
            .filter(|e| e["status"] == 204)
            .map(|r| text(&r["action"]))
            .collect::<std::collections::BTreeSet<_>>(),
        std::collections::BTreeSet::from(["enable", "disable"])
    );
    let company_status = format!("{COMPANIES}/{other}/status");
    let position_status = format!("{POSTS}/{reporter}/status");
    c.write(
        "PUT",
        &format!("{COMPANIES}/{company}/status"),
        409,
        json!({"enabled":false}),
    );
    for path in [&company_status, &position_status] {
        c.write("PUT", path, 422, json!({"enabled":false,"name":"Changed"}));
        c.write("PUT", path, 204, json!({"enabled":false}));
    }
    let data = c.get(ORG);
    c.write(
        "PUT",
        &format!("{COMPANIES}/{other}/default"),
        409,
        json!({"original":first}),
    );
    c.write(
        "PUT",
        &format!("{COMPANIES}/{other}/leader"),
        409,
        json!({"original":0,"leader_id":2}),
    );
    for (kind, name) in [("companies", "External"), ("positions", "Reporter")] {
        assert_eq!(
            array(&data[kind])
                .iter()
                .filter(|v| v["enabled"] == false)
                .map(|r| text(&r["name"]))
                .collect::<Vec<_>>(),
            [name]
        );
    }
    c.write(
        "POST",
        DEPTS,
        409,
        json!({"name":"Blocked","organization_id":other}),
    );
    c.write(
        "PUT",
        &leaf_path,
        409,
        json!({"name":"Desk","organization_id":other,"parent_id":0}),
    );
    c.write("PUT", &jobs, 409, json!({}));
    for path in [&company_status, &position_status] {
        c.write("PUT", path, 204, json!({"enabled":true}));
    }
    let log = c.get("audit?event=admin.api.organization.status");
    for (kind, id) in [("company", other), ("position", reporter)] {
        for action in ["enable", "disable"] {
            let event = format!("{action}_{kind}");
            assert!(
                array(&log["items"])
                    .iter()
                    .any(|r| r["action"] == event && r["record"] == id)
            );
        }
    }
    for bad in [
        json!({"leader_id":2}),
        json!({"leader_id":-1,"original":0}),
        json!({"leader_id":2,"original":0}),
    ] {
        for url in [&leader, &company_leader] {
            c.write("PUT", url, 422, bad.clone());
        }
    }
    for bad in [json!(-1), json!(1000000), json!(1.5)] {
        c.write(
            "PUT",
            &leaf_path,
            422,
            json!({"name":"Desk","sort_order":bad}),
        );
    }
    c.write(
        "PUT",
        &leaf_path,
        200,
        json!({"name":"Desk","sort_order":90}),
    );
    for id in [0, branch] {
        c.write(
            "PUT",
            &leaf_path,
            200,
            json!({"name":"Desk","parent_id":id}),
        );
        c.write("PUT", &leaf_path, 200, json!({"name":"Desk"}));
        let data = c.get(ORG);
        let rows = &data["departments"];
        assert_eq!(record(rows, leaf)["parent_id"], id);
        let last = array(rows).last().unwrap();
        assert_eq!(last["id"], leaf);
        assert_eq!(last["sort_order"], 90);
    }
    assert!(
        array(&c.get("audit?event=admin.api.organization.rename")["items"])
            .iter()
            .any(|r| r["record"] == leaf)
    );
    let host = c.host;
    let role = host.change(
        "INSERT INTO admin_roles(name) VALUES ('scope-test')",
        &json!([[]]),
    );
    host.change(
        "INSERT INTO admin_role_users(role_id,user_id) VALUES (?,1)",
        &json!([[role]]),
    );
    let department = host.change(
        "INSERT INTO admin_departments(name,organization_id) VALUES ('Alpha',0)",
        &json!([[]]),
    );
    let position = host.change(
        "INSERT INTO admin_positions(name,department_id) VALUES ('Desk',?)",
        &json!([[department]]),
    );
    let scope_path = format!("roles/{role}/scopes");
    let reader = json!([{"id":2,"name":"Reader"}]);
    assert_eq!(c.get("roles/scopes/users?search=Reader"), reader);
    assert_eq!(c.get("roles/scopes/users?search=1")[0]["id"], 1);
    assert_eq!(c.get("roles/scopes/users?page=2&per_page=1"), reader);
    c.deny("roles/scopes/users?search=%20", 422);
    c.write(
        "POST",
        "roles/scopes/effective/1",
        422,
        json!({"operation":"read","resource":"todos"}),
    );
    c.write(
        "PUT",
        &scope_path,
        422,
        json!({"operation":"read","resource":"todos","mode":"own","departments":[]}),
    );
    c.deny("dashboard/pages/unknown", 404);
    let (key, dest) = groups(c, &reader);
    c.write("PUT", &jobs, 204, json!({}));
    for url in [&position_status, &dept_status] {
        c.write("PUT", url, 409, json!({"enabled":false}));
    }
    let second = c.insert(POSTS, json!({"name":"Proofreader","department_id":leaf}));
    let extra = format!("{ORG}/members/2/{leaf}/{second}");
    c.write("PUT", &extra, 204, json!({}));
    let primary = "organization/users/2/primary";
    let first_post = json!({"department":leaf,"position":reporter});
    let second_post = json!({"department":leaf,"position":second});
    let select = json!({"original":null,"primary":first_post});
    c.write("PUT", "organization/users/1/primary", 403, select.clone());
    for bad in [
        json!({}),
        json!({"primary":first_post}),
        updated(&select, json!({"user":1})),
        json!({"original":null,"primary":{"department":leaf,"position":0}}),
        json!({"original":null,"primary":null}),
    ] {
        c.write("PUT", primary, 422, bad);
    }
    c.write(
        "PUT",
        primary,
        409,
        json!({"original":null,"primary":{"department":newsroom,"position":editor}}),
    );
    c.write("PUT", primary, 204, select.clone());
    c.write(
        "PUT",
        primary,
        409,
        json!({"original":null,"primary":second_post}),
    );
    c.write(
        "PUT",
        primary,
        204,
        json!({"original":first_post,"primary":second_post}),
    );
    let both = json!([
        updated(&first_post, json!({"primary":false})),
        updated(&second_post, json!({"primary":true}))
    ]);
    assert_eq!(c.get("organization?user=2")["assignments"], both);
    let users = "organization/users?with_assignments=1&search=Reader&per_page=1&assignment=";
    for scope in [
        format!("companies:{company}"),
        format!("departments:{newsroom}"),
        format!("positions:{second}"),
    ] {
        let result = c.read(&format!("{users}{scope}"));
        assert_eq!(result["meta"]["total"], 1);
        assert_eq!(
            result["data"],
            json!([{"id":2,"name":"Reader","assignments":both}])
        );
    }
    assert_eq!(
        c.read(&format!("{users}companies:{other}"))["meta"]["total"],
        0
    );
    c.deny(&format!("{users}positions:999999"), 422);
    c.deny("organization/users?with_assignments=yes", 422);
    c.write(
        "PUT",
        primary,
        204,
        json!({"original":second_post,"primary":null}),
    );
    c.write("PUT", primary, 204, select.clone());
    assert!(
        array(&c.get("audit?event=admin.api.organization.primary")["items"])
            .iter()
            .any(|r| r["action"] == "change_primary"
                && r["user"] == 2
                && r["ids"] == json!([leaf, reporter, leaf, second]))
    );
    let elect = json!({"leader_id":2,"original":0});
    c.write("PUT", &leader, 204, elect.clone());
    c.write(
        "PUT",
        &format!("{COMPANIES}/{other}/leader"),
        422,
        elect.clone(),
    );
    c.write("PUT", &company_leader, 204, elect.clone());
    for path in [&company_leader, &leader] {
        c.write("PUT", path, 409, json!({"leader_id":0,"original":0}));
    }
    c.write("PUT", &format!("{parent}/leader"), 422, elect);
    let org = c.get(ORG);
    let lead = record(&org["departments"], leaf);
    assert_eq!(lead["leader_id"], 2);
    assert_eq!(lead["leader_name"], "Reader");
    assert_eq!(
        host.rows("SELECT 1 FROM admin_role_users WHERE user_id=2"),
        json!([])
    );
    let roster = format!("{leaf_path}/members");
    let nodes = c.get(ORG);
    assert_eq!(
        record(&nodes["companies"], company)["leader_name"],
        "Reader"
    );
    for (kind, node, count) in [
        ("companies", company, 1),
        ("companies", other, 0),
        ("departments", leaf, 1),
        ("departments", branch, 0),
        ("positions", reporter, 1),
        ("positions", second, 1),
    ] {
        assert_eq!(record(&nodes[kind], node)["members"], count);
        let listed = c.read(&format!("{ORG}/{kind}/{node}/members?per_page=1"));
        assert_eq!(listed["meta"]["total"], count);
        assert_eq!(
            listed["data"],
            if count == 1 {
                reader.clone()
            } else {
                json!([])
            }
        );
    }
    assert_eq!(c.get(&format!("{roster}?search=1")), json!([]));
    assert_eq!(
        c.read(&format!("{roster}?search=Reader"))["meta"]["total"],
        1
    );
    c.deny(&format!("{roster}?page=0"), 422);
    c.deny("organization/positions/999999/members", 404);
    assert_eq!(
        c.read(&format!("{company_roster}?search=Reader"))["meta"]["total"],
        1
    );
    c.deny("organization/companies/999999/members", 404);
    c.write("DELETE", &extra, 204, json!({}));
    c.write("DELETE", &jobs, 409, json!({}));
    let replacement = json!({"organization":company,"department":leaf,"position":second});
    let old = updated(&replacement, json!({"position":reporter}));
    let new_job = json!({"organization":company,"department":newsroom,"position":editor});
    for invalid in [
        json!({}),
        old.clone(),
        updated(&replacement, json!({"position":0})),
        updated(&replacement, json!({"organization":true})),
        updated(&replacement, json!({"user":1})),
    ] {
        c.write("PATCH", &jobs, 422, invalid);
    }
    c.write(
        "PATCH",
        &format!("{ORG}/members/1/{leaf}/{reporter}"),
        403,
        replacement.clone(),
    );
    c.write("PATCH", &jobs, 409, new_job.clone());
    c.write("PATCH", &jobs, 204, replacement.clone());
    c.write("PATCH", &jobs, 409, replacement);
    assert_eq!(
        c.get("organization?user=2")["assignments"],
        json!([updated(&second_post, json!({"primary":true}))])
    );
    c.write("PATCH", &extra, 204, old);
    assert!(
        array(&c.get("audit?event=admin.api.organization.transfer")["items"])
            .iter()
            .any(|r| r["action"] == "transfer_assignment"
                && r["user"] == 2
                && r["department"] == leaf
                && r["position"] == reporter
                && r["ids"] == json!([company, leaf, second]))
    );
    let revoke = json!({"leader_id":0,"original":2});
    c.write("PUT", &leader, 204, revoke.clone());
    c.write("DELETE", &jobs, 409, json!({}));
    let check_leader = |kind: &str, id| {
        let audit = c.get(&format!("audit?event=admin.api.organization.{kind}"));
        for action in ["set_leader", "clear_leader"] {
            assert!(
                array(&audit["items"])
                    .iter()
                    .any(|e| e["action"] == action && e["record"] == id && e["ids"] == json!([2]))
            );
        }
    };
    check_leader("leader", leaf);
    c.write("DELETE", &format!("{POSTS}/{second}"), 204, json!({}));
    let editing = format!("{ORG}/members/2/{newsroom}/{editor}");
    c.write("PUT", &editing, 204, json!({}));
    assert_eq!(c.read(&company_roster)["meta"]["total"], 1);
    let assigned = format!("roles/members?group_id={dest}&assignment=");
    for filter in [
        format!("companies:{company}"),
        format!("departments:{newsroom}"),
        format!("departments:{branch}"),
        format!("positions:{reporter}"),
    ] {
        let result = c.read(&format!("{assigned}{filter}"));
        assert_eq!(result["meta"]["total"], 1);
        assert_eq!(array(&result["data"]["items"][0]["assignments"]).len(), 2);
    }
    assert_eq!(
        c.read(&format!("{assigned}companies:{other}"))["meta"]["total"],
        0
    );
    for bad in ["positions:999999", "departments:0", "users:1", "1"] {
        c.deny(&format!("{assigned}{bad}"), 422);
    }
    c.write("DELETE", &jobs, 204, json!({}));
    assert_eq!(c.get(&roster), json!([]));
    assert_eq!(
        c.read(&format!("{assigned}departments:{branch}"))["meta"]["total"],
        0
    );
    c.write("DELETE", &editing, 409, json!({}));
    c.write("PUT", &company_leader, 204, revoke);
    check_leader("company_leader", company);
    c.write("DELETE", &editing, 204, json!({}));
    let item = format!("{GROUPS}/{key}");
    let members = format!("{item}/members");
    let archive = format!("{GROUPS}/{dest}/members");
    let transfer = format!("{item}/transfer/{dest}");
    c.write("POST", &transfer, 409, json!({"ids":[1,2]}));
    assert_eq!(array(&c.get(&members)).len(), 2);
    assert_eq!(array(&c.get("roles/groups?member_id=1")).len(), 1);
    c.write("DELETE", &archive, 204, json!({"ids":[2]}));
    c.write("POST", &transfer, 204, json!({"ids":[1,2]}));
    assert_eq!(
        c.read(&format!("roles/members?group_id={key}"))["meta"]["total"],
        0
    );
    assert_eq!(identifiers(&c.get("roles/groups?member_id=2")), [dest]);
    assert_eq!(array(&c.get(&archive)).len(), 2);
    assert_eq!(
        host.rows("SELECT 1 FROM admin_role_users WHERE user_id=2"),
        json!([])
    );
    for event in ["transfer", "attach"] {
        if event == "attach" {
            c.write("PUT", &members, 409, json!({"ids":[2]}));
            c.write("DELETE", &item, 204, Null);
            c.deny(&members, 404);
        }
        assert!(
            array(&c.get(&format!("audit?event=admin.api.groups.{event}"))["items"])
                .iter()
                .any(|r| r["record"] == key
                    && r["status"] == 204
                    && r["ids"] == json!([1, 2])
                    && (event == "attach" || r["destination"] == dest))
        );
    }
    *context = updated(
        context,
        json!({
          "org":endpoint(ORG),"company":company,"other":other,"group":key,"archive":dest,"scopes":scopes,"department":department,"position":position,"role":role,"scopePath":scope_path,"leaf":leaf,"branch":branch,"newsroom":newsroom,"reporterPosition":reporter,"editor":editor,"leafPath":endpoint(&leaf_path),"jobs":endpoint(&jobs),"selectPost":select,"primary":endpoint(primary),"groups":endpoint(GROUPS),
          "access":{"roster":roster,"leader":leader,"companyLeader":company_leader,"companyRoster":company_roster,"users":format!("{users}companies:{company}"),"newJob":new_job,"department":dept_status,"switch":switch,"first":first,"company":company_status,"position":position_status}
        }),
    );
}
