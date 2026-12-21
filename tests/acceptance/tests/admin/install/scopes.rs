use super::*;
pub(super) fn check(c: &Client, ctx: &Value) {
    let menus = c.get("menus");
    for (module, resource, extra, ability) in [
        (
            "blog",
            "blog-articles",
            json!({"summary":"简述"}),
            "blog.article.view_any",
        ),
        (
            "forum",
            "forum-topics",
            json!({"kind":"discussion"}),
            "forum.topic.view_any",
        ),
    ] {
        let listed = array(&menus).iter().any(|v| v["resource"] == resource);
        if !c.host.mode.modules.contains(&module) {
            assert!(!listed);
            c.deny(resource, 404);
            continue;
        }
        assert!(listed);
        let payload = updated(&json!({"title":"模块示例","content":"测试正文"}), extra);
        c.write(
            "POST",
            resource,
            422,
            updated(&payload, json!({"author_id":2})),
        );
        if module == "forum" {
            c.write(
                "POST",
                resource,
                422,
                updated(&payload, json!({"kind":"unknown"})),
            );
        }
        let id = c.insert(resource, payload.clone());
        let item = format!("{resource}/{id}");
        let patch = |status, revision, title: &str| {
            c.write(
                "PATCH",
                &item,
                status,
                json!({"title":title,"versions":{(id.to_string()):revision}}),
            );
        };
        patch(200, 1, "更新标题");
        assert_eq!(c.get(&item)["title"], "更新标题");
        let path = text(&ctx["scopePath"]);
        let policy = |op: &str, mode: &str, ids: &[u64], status| {
            c.write(
                "PUT",
                path,
                status,
                json!({"operation":op,"resource":resource,"mode":mode,"departments":ids}),
            );
        };
        assert_eq!(
            ctx["scopes"]["custom"][resource]["custom:group"],
            "同一启用分组"
        );
        let change = |op: &str, old: &str, new: &str, status| {
            c.write("PUT",path,status,json!({"operation":op,"resource":resource,"mode":new,"departments":[],"original":{"mode":old,"departments":[]}}));
        };
        change("read", "inherit", "custom:missing", 422);
        policy("read", "custom:group", &[], 422);
        for op in ["read", "write"] {
            change(op, "inherit", "custom:group", 204);
        }
        policy("read", "all", &[], 409);
        change("read", "inherit", "all", 409);
        let preview = format!("roles/scopes/preview/1?operation=read&resource={resource}");
        let owners = || {
            let mut ids = identifiers(&c.get(&preview));
            ids.sort_unstable();
            ids
        };
        let dest = number(&ctx["archive"]);
        let archive = format!("roles/groups/{dest}");
        let members = format!("{archive}/members");
        let group = |enabled| {
            c.write(
                "PUT",
                &archive,
                200,
                json!({"name":"Archive","code":"archive","description":"Team","enabled":enabled}),
            );
        };
        let reader = json!([{"id":2,"name":"Reader"}]);
        group(false);
        assert!(owners().is_empty());
        assert_eq!(c.get(&format!("{preview}&group_id={dest}")), json!([]));
        c.deny(&item, 404);
        patch(404, 2, "denied");
        c.write("POST", resource, 403, payload.clone());
        group(true);
        if c.host.mode.browser {
            c.write("PUT", &members, 204, json!({"ids":[2]}));
        }
        assert_eq!(owners(), [1, 2]);
        assert_eq!(
            c.get(&format!("{preview}&group_id={dest}&search=Reader")),
            reader
        );
        for bad in ["group_id=0", "group_id=bad", "primary=2", "primary=false"] {
            c.deny(&format!("{preview}&{bad}"), 422);
        }
        patch(200, 2, "更新标题");
        let total = |path: &str| number(&c.read(path)["meta"]["total"]);
        assert_eq!(total(resource), 1);
        c.write("DELETE", &members, 204, json!({"ids":[1]}));
        assert!(owners().is_empty());
        c.deny(&item, 404);
        assert_eq!(c.get("dashboard")["counts"][resource], 0);
        c.write("PUT", &members, 204, json!({"ids":[1]}));
        if c.host.mode.browser {
            c.write("DELETE", &members, 204, json!({"ids":[2]}));
        }
        let audit = c.get("audit?event=admin.api.scopes.save");
        assert!(
            array(&audit["items"])
                .iter()
                .any(|r| r["resource"] == resource
                    && r["mode"] == "custom:group"
                    && r["action"] == "write.custom")
        );
        let h = c.host;
        h.change("UPDATE admin_data_scopes SET mode='custom:retired' WHERE role_id=? AND resource=? AND operation='read'",&json!([[ctx["role"],resource]]));
        assert!(owners().is_empty());
        c.deny(&item, 404);
        change("read", "custom:retired", "inherit", 204);
        change("write", "custom:group", "inherit", 204);
        let leaf = number(&ctx["leaf"]);
        let department = number(&ctx["department"]);
        let position = number(&ctx["position"]);
        let newsroom = number(&ctx["newsroom"]);
        let company = number(&ctx["company"]);
        let editor = number(&ctx["editor"]);
        let other = number(&ctx["other"]);
        let status = text(&ctx["access"]["department"]);
        policy("read", "selected", &[], 422);
        policy("read", "selected", &[999999], 404);
        c.write("PUT", status, 204, json!({"enabled":false}));
        policy("read", "selected", &[leaf], 404);
        c.write("PUT", status, 204, json!({"enabled":true}));
        policy("read", "selected", &[leaf], 204);
        c.write("PUT", status, 409, json!({"enabled":false}));
        policy("read", "department", &[], 204);
        policy("write", "selected", &[department], 204);
        c.deny(&item, 404);
        patch(404, 3, "blocked");
        c.write(
            "DELETE",
            &item,
            404,
            json!({"versions":{(id.to_string()):3}}),
        );
        c.write("POST", resource, 403, payload.clone());
        assert_eq!(total(resource), 0);
        assert_eq!(c.get("dashboard")["counts"][resource], 0);
        let counts = |user, op: &str, status| {
            c.write(
                "POST",
                &format!("roles/scopes/effective/{user}"),
                status,
                json!({"operation":op,"resource":resource}),
            )["data"]
                .take()
        };
        assert_eq!(
            counts(1, "read", 200)["counts"],
            json!({"view_any":0,"view":0})
        );
        assert_eq!(
            counts(1, "write", 200)["counts"],
            json!({"update":0,"delete":0})
        );
        assert_eq!(counts(2, "read", 200)["access"], false);
        counts(999999, "read", 404);
        assert!(owners().is_empty());
        let insert =
            "INSERT INTO admin_assignments(user_id,department_id,position_id) VALUES (?,?,?)";
        h.change(
            insert,
            &json!([[1, department, position], [2, department, position]]),
        );
        assert_eq!(owners().len(), 2);
        assert_eq!(
            counts(1, "read", 200)["counts"],
            json!({"view_any":1,"view":1})
        );
        assert_eq!(
            counts(1, "write", 200)["counts"],
            json!({"update":1,"delete":1})
        );
        assert_eq!(c.get(&item)["title"], "更新标题");
        patch(200, 3, "Allowed");
        let remove = "DELETE FROM admin_assignments WHERE department_id=?";
        h.change(remove, &json!([[department]]));
        c.deny(&item, 404);
        assert_eq!(total(&format!("{resource}?search=Allowed")), 0);
        policy("read", "department_tree", &[newsroom], 422);
        for op in ["read", "write"] {
            policy(op, "department_tree", &[], 204);
        }
        let mut stale = json!({"operation":"read","resource":resource,"mode":"all","departments":[],"original":{"mode":"department","departments":[]}});
        c.write("PUT", path, 409, stale.clone());
        c.deny(&item, 404);
        c.write("POST", resource, 403, payload);
        h.change(insert, &json!([[1, newsroom, editor]]));
        let assignment = text(&ctx["jobs"]);
        c.write("PUT", assignment, 204, json!({}));
        assert_eq!(owners(), [1, 2]);
        let by_company = format!("{preview}&organization_id={company}");
        let by_leaf = format!("{preview}&department_id={leaf}");
        let by_newsroom = format!("{by_company}&department_id={newsroom}");
        for invalid in ["0", "-1", "bad"] {
            c.deny(&format!("{preview}&department_id={invalid}"), 422);
        }
        assert_eq!(c.get(&by_leaf), reader);
        let primary = format!("{by_leaf}&primary=1");
        assert_eq!(total(&primary), 0);
        assert_eq!(total(&format!("{by_leaf}&organization_id={other}")), 0);
        let search = format!("{by_newsroom}&search=Reader");
        assert_eq!(total(&search), 0);
        for invalid in ["0", "Publishing"] {
            c.deny(&format!("{preview}&organization_id={invalid}"), 422);
        }
        assert_eq!(total(&format!("{preview}&organization_id={other}")), 0);
        let company_filter = format!("{by_company}&search=Reader");
        assert_eq!(c.get(&company_filter), reader);
        let additional = format!("organization/members/2/{newsroom}/{editor}");
        c.write("PUT", &additional, 204, json!({}));
        c.write("PUT", text(&ctx["primary"]), 204, ctx["selectPost"].clone());
        assert_eq!(c.get(&primary), reader);
        assert_eq!(
            c.get(&format!("{by_newsroom}&primary=1&search=Reader")),
            json!([])
        );
        assert_eq!(total(&search), 1);
        assert_eq!(total(&by_company), 2);
        c.write("DELETE", &additional, 204, json!({}));
        patch(200, 4, "Tree");
        policy("read", "department", &[], 204);
        assert_eq!(owners(), [1]);
        assert_eq!(total(&by_leaf), 0);
        assert_eq!(total(&company_filter), 0);
        policy("read", "selected", &[leaf], 204);
        stale["original"] = json!({"mode":"selected","departments":[newsroom]});
        c.write("PUT", path, 409, stale);
        assert_eq!(owners(), [2]);
        c.write("PATCH", assignment, 204, ctx["access"]["newJob"].clone());
        assert!(owners().is_empty());
        assert_eq!(c.get(&by_leaf), json!([]));
        assert_eq!(c.get(&format!("{by_newsroom}&primary=1")), json!([]));
        c.write(
            "PATCH",
            &additional,
            204,
            json!({"organization":company,"department":leaf,"position":ctx["reporterPosition"]}),
        );
        assert_eq!(owners(), [2]);
        assert_eq!(total(&primary), 1);
        policy("read", "department_tree", &[], 204);
        let table = resource.replace('-', "_");
        h.change(
            &format!("UPDATE {table} SET author_id=2 WHERE id=?"),
            &json!([[id]]),
        );
        c.deny(&item, 404);
        patch(404, 5, "Blocked");
        let branch = format!("organization/departments/{}", ctx["branch"]);
        c.write("PUT", &branch, 200, json!({"name":"Local","parent_id":0}));
        assert_eq!(owners(), [1]);
        policy("read", "all", &[], 204);
        assert!(owners().contains(&2));
        assert_eq!(
            counts(1, "read", 200)["counts"],
            json!({"view_any":0,"view":0})
        );
        let probe = h.change(
            "INSERT INTO admin_roles(name) VALUES (?)",
            &json!([[format!("check-{module}")]]),
        );
        h.change(
            "INSERT INTO admin_role_users(role_id,user_id) VALUES (?,2)",
            &json!([[probe]]),
        );
        let grant = "INSERT INTO admin_role_permissions(role_id,ability) VALUES (?,?)";
        h.change(grant, &json!([[probe, "admin.access"], [probe, ability]]));
        assert_eq!(
            counts(2, "read", 200)["counts"],
            json!({"view_any":1,"view":null})
        );
        assert_eq!(c.get("me")["id"], 1);
        h.sql("INSERT INTO admin_suspensions(user_id) VALUES (2)");
        assert_eq!(counts(2, "read", 200)["access"], false);
        assert_eq!(
            counts(2, "read", 200)["counts"],
            json!({"view_any":null,"view":null})
        );
        h.sql("DELETE FROM admin_suspensions WHERE user_id=2");
        for sql in [
            "DELETE FROM admin_role_users WHERE role_id=?",
            "DELETE FROM admin_role_permissions WHERE role_id=?",
            "DELETE FROM admin_roles WHERE id=?",
        ] {
            h.change(sql, &json!([[probe]]));
        }
        let params = json!([[ctx["adminRole"], ability]]);
        h.change(
            "DELETE FROM admin_role_permissions WHERE role_id=? AND ability=?",
            &params,
        );
        counts(1, "read", 403);
        h.change(grant, &params);
        let audit = c.get("audit?event=admin.api.scopes.effective");
        assert!(
            array(&audit["items"])
                .iter()
                .any(|r| r["action"] == resource && r["user"] == 2 && r["actor"] == "1")
        );
        c.deny(&item, 404);
        policy("read", "department_tree", &[], 204);
        c.write(
            "PUT",
            &branch,
            200,
            json!({"name":"Local","parent_id":newsroom}),
        );
        assert_eq!(owners(), [1, 2]);
        c.write("DELETE", assignment, 204, json!({}));
        assert_eq!(owners(), [1]);
        assert_eq!(total(&by_company), 1);
        h.change(
            &format!("UPDATE {table} SET author_id=1 WHERE id=?"),
            &json!([[id]]),
        );
        h.change(remove, &json!([[newsroom]]));
        c.deny(&item, 404);
        assert!(
            array(&c.get("audit?event=admin.api.scopes.save")["items"])
                .iter()
                .any(|r| r["action"] == "read.department_tree")
        );
        policy("read", "own", &[], 204);
        assert_eq!(owners().len(), 1);
        c.read(&item);
        for op in ["read", "write"] {
            policy(op, "inherit", &[], 204);
        }
        let archived = format!(
            "SELECT id,author_id,revision,deleted_at FROM {table} WHERE deleted_at IS NOT NULL ORDER BY id"
        );
        let before = h.rows(&archived);
        assert_eq!(
            h.rows(&format!(
                "SELECT id FROM {table} WHERE author_id=1 AND deleted_at IS NULL"
            )),
            json!([[id]])
        );
        assert_eq!(h.db().execute(&format!("UPDATE {table} SET author_id=2 WHERE id=? AND author_id=1 AND deleted_at IS NULL"),[i64::try_from(id).unwrap()]).unwrap(),1);
        assert_eq!(h.rows(&archived), before);
        c.deny(&item, 404);
        assert_eq!(total(resource), 0);
    }
}
