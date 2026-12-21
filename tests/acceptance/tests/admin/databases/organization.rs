use super::*;
use migrations::Siblings;
const DEPARTMENTS: &str = "organization/departments";
const POSITIONS: &str = "organization/positions";
const STAFF: &str = "organization/users/2/primary";
pub(super) fn initial(client: &mut Session, writer: &mut Session, role: u64, site: &Site) {
    assert_eq!(get(writer, "me")["id"], 2);
    assert_eq!(
        get(client, "roles/members/2/devices"),
        json!({"listed":false,"items":[]})
    );
    devices::team(site);
    let path = "roles/members/2/suspension";
    client.call("PUT", path, json!({}), 204);
    writer.call("GET", "me", Null, 403);
    let filtered = client.envelope(
        "GET",
        &format!("roles/members?status=suspended&role={role}&search=Writer"),
        Null,
        200,
    );
    assert_eq!(filtered["meta"]["total"], 1);
    assert_eq!(filtered["data"]["items"][0]["status"], "suspended");
    for (status, count) in [("granted", 0), ("unassigned", 1)] {
        assert_eq!(
            client.envelope("GET", &format!("roles/members?status={status}"), Null, 200)["meta"]["total"],
            count
        );
    }
    client.call("GET", "roles/members?status=unknown", Null, 422);
    client.call("GET", "roles/members?role=1", Null, 422);
    client.call("DELETE", path, json!({}), 204);
    assert_eq!(
        client.envelope(
            "GET",
            &format!("roles/members?status=granted&role={role}"),
            Null,
            200
        )["meta"]["total"],
        1
    );
    get(writer, "media");
    writer.call("GET", "organization", Null, 403);
    writer.call(
        "POST",
        "organization/companies",
        json!({"name":"公司"}),
        403,
    );
    assert_eq!(
        get(client, "organization/users?search=Writer"),
        json!([{"id":2,"name":"Writer"}])
    );
    for path in [DEPARTMENTS, POSITIONS] {
        client.call("POST", path, json!({"name":"编辑"}), 201);
        client.call("POST", path, json!({"name":"编辑"}), 409);
        client.call("PUT", &format!("{path}/1"), json!({"name":"审核"}), 200);
    }
    let assignment = "organization/members/2/1/1";
    for _ in 0..2 {
        client.call("PUT", assignment, json!({}), 204);
    }
    assert_eq!(
        get(client, "organization?user=2")["assignments"],
        json!([{"department":1,"position":1,"primary":false}])
    );
    client.call("DELETE", "organization/positions/1", Null, 409);
    client.call("DELETE", assignment, Null, 204);
    for path in [DEPARTMENTS, POSITIONS] {
        client.call("DELETE", &format!("{path}/1"), Null, 204);
    }
}
struct Departments {
    first: u64,
    second: u64,
    dept: u64,
    other: u64,
    branch: u64,
    left: u64,
    right: u64,
    sibling: Value,
}
fn create(client: &mut Session, peer: &mut Session, writer: &mut Session) -> Departments {
    let [first, second] = ["某某公司", "另一公司"]
        .map(|name| insert(client, "organization/companies", json!({"name":name})));
    let [dept, other] = [first, second].map(|id| {
        insert(
            client,
            DEPARTMENTS,
            json!({"name":"科技部","organization_id":id}),
        )
    });
    let branch = insert(
        client,
        DEPARTMENTS,
        json!({"name":"服务部","organization_id":first}),
    );
    let sibling = json!({"name":"支持组","organization_id":first,"parent_id":dept});
    let left = insert(client, DEPARTMENTS, sibling.clone());
    let right = insert(
        client,
        DEPARTMENTS,
        updated(&sibling, json!({"parent_id":branch})),
    );
    writer.call("POST", DEPARTMENTS, sibling.clone(), 403);
    client.call(
        "POST",
        DEPARTMENTS,
        updated(&sibling, json!({"name":" 支持组 "})),
        409,
    );
    client.call(
        "PUT",
        &format!("{DEPARTMENTS}/{right}"),
        updated(&sibling, json!({"sort_order":22})),
        409,
    );
    client.call(
        "PUT",
        &format!("{DEPARTMENTS}/{branch}"),
        json!({"name":"科技部"}),
        409,
    );
    let contested = updated(&sibling, json!({"name":"运营组"}));
    race(
        [client, peer],
        "POST",
        [DEPARTMENTS; 2],
        [contested.clone(), contested],
        201,
        &[409],
    );
    let org = get(peer, "organization");
    let nodes = org["departments"].as_array().unwrap();
    let node = |id: u64| nodes.iter().find(|v| v["id"] == id).unwrap();
    assert_eq!(node(right)["parent_id"], branch);
    assert_eq!(node(right)["sort_order"], 0);
    assert_eq!(node(left)["parent_id"], dept);
    assert_eq!(node(branch)["name"], "服务部");
    let [id]: [u64; 1] = nodes
        .iter()
        .filter(|v| v["name"] == "运营组")
        .map(|v| v["id"].as_u64().unwrap())
        .collect::<Vec<_>>()
        .try_into()
        .unwrap();
    race(
        [client, peer],
        "DELETE",
        [&format!("{DEPARTMENTS}/{id}"); 2],
        [json!({}), json!({})],
        204,
        &[404],
    );
    Departments {
        first,
        second,
        dept,
        other,
        branch,
        left,
        right,
        sibling,
    }
}
fn activity(client: &mut Session, right: u64) {
    let audit = get(client, "audit?event=admin.api.organization.rename");
    let rows = audit["items"].as_array().unwrap();
    assert_eq!(
        rows.iter()
            .filter(|r| r["action"] == "move_department" && r["ids"] == json!([right]))
            .count(),
        2
    );
    assert!(rows.iter().any(|r| r["status"] == 409));
    let history = get(client, "me/activity?module=organization&status=409");
    let rows = history["items"].as_array().unwrap();
    assert!(!rows.is_empty());
    for row in rows {
        assert!(
            row["actor"] == "1"
                && row["status"] == 409
                && row["event"]
                    .as_str()
                    .unwrap()
                    .starts_with("admin.api.organization.")
        );
        for field in [
            "department",
            "destination",
            "ids",
            "user",
            "mode",
            "targets",
            "results",
        ] {
            assert!(row.get(field).is_none());
        }
    }
    let page = get(client, "me/activity");
    assert_eq!(page["items"].as_array().unwrap().len(), 20);
    let next = page["next"].as_u64().unwrap();
    assert_eq!(page["items"][19]["id"], next);
    let tail = get(client, &format!("me/activity?before={next}"));
    let rows = tail["items"].as_array().unwrap();
    assert!(
        !rows.is_empty()
            && rows
                .iter()
                .all(|r| r["actor"] == "1" && r["id"].as_u64().unwrap() < next)
    );
}
fn positions(
    client: &mut Session,
    peer: &mut Session,
    writer: &mut Session,
    d: &Departments,
) -> (u64, u64) {
    let job = insert(
        client,
        POSITIONS,
        json!({"name":"开发主管","department_id":d.dept,"code":" Lead_IT "}),
    );
    let current = format!("{POSITIONS}/{job}");
    writer.call(
        "PUT",
        &current,
        json!({"name":"开发主管","code":"override"}),
        403,
    );
    for code in [
        json!("pos-1"),
        json!("POS-custom"),
        json!("a".repeat(65)),
        json!("bad code"),
        json!("开发"),
        json!(123),
        json!(true),
    ] {
        client.call("PUT", &current, json!({"name":"开发主管","code":code}), 422);
    }
    client.call(
        "POST",
        DEPARTMENTS,
        updated(&d.sibling, json!({"name":"非法编码","code":"lead_it"})),
        422,
    );
    client.call(
        "POST",
        POSITIONS,
        json!({"name":"开发主管","department_id":d.other,"code":"LEAD_IT"}),
        409,
    );
    let alternative = insert(
        client,
        POSITIONS,
        json!({"name":"开发主管","department_id":d.other}),
    );
    let mut find = |id: u64| {
        get(peer, "organization")["positions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["id"] == id)
            .unwrap()
            .clone()
    };
    assert_eq!(find(alternative)["code"], format!("pos-{alternative}"));
    client.call("PUT", &current, json!({"name":"开发主管"}), 200);
    assert_eq!(find(job)["code"], "lead_it");
    client.call(
        "PUT",
        &current,
        json!({"name":"开发主管","code":"team-lead"}),
        200,
    );
    client.call(
        "PUT",
        &format!("{POSITIONS}/{alternative}"),
        json!({"name":"新岗位","code":"TEAM-LEAD"}),
        409,
    );
    assert_eq!(find(alternative)["name"], "开发主管");
    client.call("PUT", &current, json!({"name":"开发主管","code":null}), 200);
    assert_eq!(find(job)["code"], format!("pos-{job}"));
    client.call(
        "PUT",
        &current,
        json!({"name":"开发主管","code":"lead_it"}),
        200,
    );
    assert!(
        get(peer, "audit?event=admin.api.organization.rename")["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["action"] == "update_position" && r["ids"] == json!([job]))
    );
    client.call(
        "PUT",
        &format!("organization/members/2/{}/{job}", d.other),
        json!({}),
        422,
    );
    client.call(
        "PUT",
        &format!("organization/members/2/{}/{job}", d.dept),
        json!({}),
        204,
    );
    (job, alternative)
}

fn staff() -> Value {
    json!([{"id":2,"name":"Writer"}])
}

fn group_filter(
    client: &mut Session,
    peer: &mut Session,
    writer: &mut Session,
    db: &Database,
    d: &Departments,
    role: u64,
    job: u64,
) -> (String, String, Value) {
    let active =
        json!({"name":"支持分组","code":"support-members","description":"Team","enabled":true});
    let id = insert(client, "roles/groups", active.clone());
    let group = format!("roles/groups/{id}");
    let members = format!("{group}/members");
    let candidates = format!("{group}/candidates");
    let selection = format!("{candidates}?assignment=companies:{}&search=2", d.first);
    assert_eq!(get(peer, &selection), staff());
    peer.call(
        "GET",
        &format!("{candidates}?assignment=positions:0"),
        Null,
        422,
    );
    client.call("PUT", &members, json!({"ids":[2]}), 204);
    assert_eq!(get(peer, &selection), json!([]));
    assert_eq!(
        get(
            peer,
            &format!("{members}?assignment=positions:{job}&per_page=1")
        ),
        staff()
    );
    assert_eq!(
        get(
            peer,
            &format!("{members}?assignment=departments:{}", d.branch)
        ),
        json!([])
    );
    db.fixture_write(&format!(
        "INSERT INTO admin_role_permissions(role_id,ability) VALUES ({role},'admin.users.manage')"
    ));
    assert_eq!(get(writer, &members), staff());
    for endpoint in [members, candidates] {
        writer.call(
            "GET",
            &format!("{endpoint}?assignment=companies:{}", d.first),
            Null,
            403,
        );
    }
    db.fixture_write(&format!(
        "DELETE FROM admin_role_permissions WHERE role_id={role} AND ability='admin.users.manage'"
    ));
    let check = format!(
        "roles/scopes/preview/1?operation=read&resource=blog-articles&group_id={id}&primary=1&search=2"
    );
    assert_eq!(
        peer.envelope(
            "GET",
            &format!(
                "{check}&organization_id={}&department_id={}",
                d.first, d.dept
            ),
            Null,
            200
        )["meta"]["total"],
        1
    );
    assert_eq!(
        get(peer, &format!("{check}&organization_id={}", d.second)),
        json!([])
    );
    (group, check, active)
}

pub(super) fn transfer(
    client: &mut Session,
    peer: &mut Session,
    writer: &mut Session,
    site: &Site,
    role: u64,
    member: u64,
    modules: bool,
) -> Siblings {
    let db = &site.db;
    let d = create(client, peer, writer);
    let Departments {
        first,
        second,
        dept,
        other,
        branch,
        left,
        right,
        ref sibling,
    } = d;
    let item = format!("{DEPARTMENTS}/{right}");
    let target = json!({"name":"支持组","organization_id":second,"parent_id":0});
    if modules {
        let policy = json!({"resource":"blog-articles","operation":"read","mode":"selected","departments":[right]});
        let path = format!("roles/{role}/scopes");
        client.call("PUT", &path, policy.clone(), 204);
        roles::copy(client, peer, writer, role, &policy);
        roles::sync(client, peer, writer, role, db);
        roles::retired(client, peer, writer, right, db);
        client.call("PUT", &item, target.clone(), 409);
        assert_eq!(
            one(
                db,
                &format!("SELECT organization_id FROM admin_departments WHERE id={right}")
            ),
            first.to_string()
        );
        assert_eq!(
            one(
                db,
                &format!("SELECT department_id FROM admin_scope_departments WHERE role_id={role}")
            ),
            right.to_string()
        );
        client.call(
            "PUT",
            &path,
            updated(&policy, json!({"mode":"inherit","departments":[]})),
            204,
        );
    }
    client.call("PUT", &item, target, 200);
    peer.call(
        "PUT",
        &item,
        updated(sibling, json!({"parent_id":branch})),
        200,
    );
    activity(client, right);
    let (job, alternative) = positions(client, peer, writer, &d);
    let lead = format!("organization/companies/{first}/leader");
    let roster = format!("organization/companies/{first}/members");
    let nominate = json!({"leader_id":2,"original":0});
    writer.call("PUT", &lead, nominate.clone(), 403);
    writer.call("GET", &roster, Null, 403);
    client.call(
        "PUT",
        &format!("organization/companies/{second}/leader"),
        nominate.clone(),
        422,
    );
    race(
        [client, peer],
        "PUT",
        [&lead; 2],
        [nominate.clone(), nominate],
        204,
        &[409],
    );
    assert_eq!(get(peer, &roster), staff());
    let outside = format!("organization/members/2/{other}/{alternative}");
    let main = format!("organization/members/2/{dept}/{job}");
    let secondary = insert(
        client,
        POSITIONS,
        json!({"name":"服务主管","department_id":branch}),
    );
    let additional = format!("organization/members/2/{branch}/{secondary}");
    client.call("PUT", &outside, json!({}), 204);
    let post = json!({"department":dept,"position":job});
    let alternate = json!({"department":other,"position":alternative});
    let choices = [&post, &alternate].map(|value| json!({"original":null,"primary":value}));
    writer.call("PUT", STAFF, choices[0].clone(), 403);
    let winner = race([client, peer], "PUT", [STAFF; 2], choices, 204, &[409]);
    assert_eq!(
        one(
            db,
            "SELECT COUNT(*) FROM admin_assignments WHERE user_id=2 AND is_primary=1"
        ),
        "1"
    );
    if winner["primary"] != post {
        peer.call(
            "PUT",
            STAFF,
            json!({"original":alternate,"primary":post}),
            204,
        );
    }
    let filters = modules.then(|| {
        let filter = group_filter(client, peer, writer, db, &d, role, job);
        let previous = access::prepare(
            client,
            peer,
            writer,
            db,
            access::Transfer {
                role,
                department: dept,
                child: left,
                alternate: other,
                member,
            },
        );
        (filter, previous)
    });
    peer.call("DELETE", &main, Null, 409);
    let target = json!({"organization":first,"department":branch,"position":secondary});
    let original = json!({"organization":first,"department":dept,"position":job});
    writer.call("PATCH", &main, target.clone(), 403);
    client.call(
        "PATCH",
        &main,
        updated(&target, json!({"organization":second})),
        409,
    );
    client.call(
        "PATCH",
        &main,
        updated(&target, json!({"position":job})),
        422,
    );
    race(
        [client, peer],
        "PATCH",
        [&main; 2],
        [target.clone(), target],
        204,
        &[409],
    );
    assert_eq!(
        one(
            db,
            "SELECT position_id FROM admin_assignments WHERE user_id=2 AND is_primary=1"
        ),
        secondary.to_string()
    );
    if let Some(((group, check, active), previous)) = filters {
        access::after_move(client, peer, writer, db, previous);
        assert_eq!(
            get(client, &format!("{check}&department_id={dept}")),
            json!([])
        );
        assert_eq!(
            get(peer, &format!("{group}/members?assignment=positions:{job}")),
            json!([])
        );
        assert_eq!(
            get(
                peer,
                &format!("{group}/members?assignment=departments:{branch}")
            ),
            staff()
        );
        assert_eq!(
            peer.envelope("GET", &format!("{check}&department_id={branch}"), Null, 200)["meta"]["total"],
            1
        );
        client.call(
            "PUT",
            &group,
            updated(&active, json!({"enabled":false})),
            200,
        );
        assert_eq!(get(peer, &check), json!([]));
    }
    client.call("PUT", STAFF, json!({"original":post,"primary":null}), 409);
    client.call(
        "PUT",
        STAFF,
        json!({"original":{"department":branch,"position":secondary},"primary":null}),
        204,
    );
    assert_eq!(
        get(client, &format!("{DEPARTMENTS}/{dept}/members")),
        json!([])
    );
    assert_eq!(
        get(peer, &format!("{DEPARTMENTS}/{branch}/members")),
        staff()
    );
    let across = json!({"organization":second,"department":other,"position":alternative});
    client.call("DELETE", &outside, Null, 204);
    peer.call("PATCH", &additional, across.clone(), 409);
    assert_eq!(get(client, &roster), staff());
    client.call("PUT", &outside, json!({}), 204);
    client.call("PUT", &main, json!({}), 204);
    peer.call("PATCH", &additional, original.clone(), 409);
    assert_eq!(
        get(client, "organization?user=2")["assignments"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    race(
        [client, peer],
        "DELETE",
        [&main, &additional],
        [json!({}), json!({})],
        204,
        &[409],
    );
    assert_eq!(
        one(
            db,
            &format!(
                "SELECT COUNT(*) FROM admin_assignments WHERE user_id=2 AND department_id IN ({dept},{branch})"
            )
        ),
        "1"
    );
    assert_eq!(
        get(client, "organization")["companies"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["id"] == first)
            .unwrap()["leader_id"],
        2
    );
    client.call("PUT", &lead, json!({"leader_id":0,"original":2}), 204);
    client.call("PUT", &main, json!({}), 204);
    client.call("DELETE", &outside, Null, 204);
    client.call("PATCH", &main, across, 204);
    assert_eq!(
        get(peer, &format!("organization/companies/{second}/members")),
        staff()
    );
    peer.call("PATCH", &outside, original, 204);
    for endpoint in [
        additional,
        format!("{POSITIONS}/{alternative}"),
        format!("{POSITIONS}/{secondary}"),
    ] {
        client.call("DELETE", &endpoint, Null, 204);
    }
    client.call(
        "PUT",
        &format!("{POSITIONS}/{job}"),
        json!({"name":"开发主管","department_id":other,"code":"changed"}),
        409,
    );
    client.call(
        "DELETE",
        &format!("organization/companies/{first}"),
        Null,
        409,
    );
    client.call("DELETE", &format!("{DEPARTMENTS}/{dept}"), Null, 409);
    let directory = get(client, "organization?user=2");
    assert_eq!(directory["positions"][0]["department_id"], dept);
    assert_eq!(directory["positions"][0]["code"], "lead_it");
    assert_eq!(
        directory["assignments"],
        json!([{"department":dept,"position":job,"primary":false}])
    );
    client.call(
        "PUT",
        &format!("roles/{role}"),
        json!({"name":"验收角色","abilities":["admin.access"]}),
        200,
    );
    if modules {
        let rows = get(peer, "roles?search=review_qa");
        assert_eq!(rows.as_array().unwrap().len(), 1);
        assert_eq!(rows[0]["id"], role);
        assert!(matches!(
            rows[0]["description"].as_str(),
            Some("Reviewer" | "Editor")
        ));
    }
    writer.call("GET", "media", Null, 403);
    Siblings {
        left,
        right,
        branch,
        job,
        sibling: d.sibling,
        path: DEPARTMENTS.to_owned(),
        item,
    }
}
