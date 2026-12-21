use super::*;
pub(super) fn check(client: &mut Session, peer: &mut Session, db: &Database) {
    let role = one(db, "SELECT id FROM admin_roles WHERE name='administrator'");
    for (resource, ability, inline) in [
        ("blog-articles", "blog.article", "title"),
        ("forum-topics", "forum.topic", "kind"),
    ] {
        let table = resource.replace('-', "_");
        let mut data = json!({"title":"TrashedRecord","content":"Still here"});
        if resource == "forum-topics" {
            data["kind"] = json!("discussion")
        }
        let create =
            |api: &mut Session, row| api.call("POST", resource, row, 201)["id"].as_u64().unwrap();
        let id = create(client, data.clone());
        let key = id.to_string();
        let item = format!("{resource}/{key}");
        let trash = format!("{resource}/trash?search=TrashedRecord");
        let force = format!("{item}/force");
        let restore = format!("{item}/restore");
        let schema = format!("schemas/{resource}");
        let version = |n| json!({"versions":{(key.clone()):n}});
        let revoked = |peer: &mut Session, name: &str, path: &str, method: &str, body| {
            let grant = format!("{ability}.{name}");
            db.fixture_write(&format!(
                "DELETE FROM admin_role_permissions WHERE role_id={role} AND ability='{grant}'"
            ));
            peer.call(method, path, body, 403);
            let meta = peer.call("GET", &schema, Null, 200);
            assert!(!meta["actions"].as_array().unwrap().contains(&json!(name)));
            if name == "delete" {
                assert_eq!(meta["bulk_delete"], false)
            }
            if matches!(name, "view" | "update") {
                assert_eq!(meta["inline_edit"], json!([]))
            }
            db.fixture_write(&format!(
                "INSERT INTO admin_role_permissions(role_id,ability) VALUES({role},'{grant}')"
            ));
        };
        assert_eq!(
            peer.call("GET", &schema, Null, 200)["inline_edit"],
            json!([inline])
        );
        assert_eq!(peer.call("GET", &schema, Null, 200)["bulk_delete"], true);
        let bulk = format!("{resource}/bulk/delete");
        let other = create(client, updated(&data, json!({"title":"OtherDraft"})));
        let batch = json!({"ids":[other,id],"versions":{(key.clone()):1,(other.to_string()):1}});
        revoked(peer, "delete", &bulk, "POST", batch.clone());
        for change in [
            json!({"ids":[other,other]}),
            version(1),
            json!({"force":true}),
            json!({"ids":(1..=101).collect::<Vec<_>>()}),
        ] {
            peer.call("POST", &bulk, updated(&batch, change), 422);
        }
        peer.call(
            "POST",
            &bulk,
            updated(
                &batch,
                json!({"versions":{(key.clone()):1,(other.to_string()):2}}),
            ),
            409,
        );
        assert_eq!(client.call("GET", &item, Null, 200)["revision"], 1);
        let reassign = |who, author| {
            db.fixture_write(&format!(
                "UPDATE {table} SET author_id={author} WHERE id={who}"
            ))
        };
        reassign(other, 2);
        peer.call("POST", &bulk, batch, 404);
        assert_eq!(client.call("GET", &item, Null, 200)["revision"], 1);
        reassign(other, 1);
        let last = create(client, updated(&data, json!({"title":"LastDraft"})));
        let valid =
            json!({"ids":[last,other],"versions":{(last.to_string()):1,(other.to_string()):1}});
        assert_eq!(
            peer.call("POST", &bulk, valid.clone(), 200)["ids"],
            json!([other, last])
        );
        client.call("POST", &bulk, valid, 404);
        for removed in [other, last] {
            client.call("GET", &format!("{resource}/{removed}"), Null, 404);
            peer.call(
                "DELETE",
                &format!("{resource}/{removed}/force"),
                json!({"versions":{(removed.to_string()):2}}),
                200,
            );
        }
        revoked(peer, "view", &item, "GET", Null);
        revoked(
            peer,
            "update",
            &item,
            "PATCH",
            updated(&version(1), json!({"title":"No access"})),
        );
        assert_eq!(client.call("GET", &item, Null, 200)["title"], data["title"]);
        assert_eq!(
            peer.call("GET", &schema, Null, 200)["inline_edit"],
            json!([inline])
        );
        assert_eq!(peer.call("GET", &trash, Null, 200), json!([]));
        peer.call("DELETE", &force, version(1), 404);
        client.call("POST", &restore, version(1), 404);
        race(
            [client, peer],
            "DELETE",
            [&item; 2],
            [version(1), version(1)],
            200,
            &[404],
        );
        client.call("GET", &item, Null, 404);
        peer.call(
            "PATCH",
            &item,
            updated(&version(2), json!({"title":"Changed"})),
            404,
        );
        assert_eq!(
            client.call(
                "GET",
                &format!("{resource}?search=TrashedRecord"),
                Null,
                200
            ),
            json!([])
        );
        let records = peer.call("GET", &trash, Null, 200);
        assert_eq!(records.as_array().unwrap().len(), 1);
        assert_eq!(records[0]["revision"], 2);
        assert_eq!(records[0]["id"], id);
        if resource == "blog-articles" {
            assert!(!export::grid(client, resource, "").contains("TrashedRecord"));
            peer.call(
                "POST",
                &format!("{item}/actions/restore"),
                updated(&version(2), json!({"source_revision":1})),
                404,
            );
        }
        revoked(peer, "view_trashed", &trash, "GET", Null);
        revoked(peer, "restore_deleted", &restore, "POST", version(2));
        revoked(peer, "force_delete", &force, "DELETE", version(2));
        reassign(id, 2);
        assert_eq!(peer.envelope("GET", &trash, Null, 200)["meta"]["total"], 0);
        peer.call("POST", &restore, version(2), 404);
        client.call("DELETE", &force, version(2), 404);
        reassign(id, 1);
        peer.call("POST", &restore, version(1), 409);
        race(
            [client, peer],
            "POST",
            [&restore; 2],
            [version(2), version(2)],
            200,
            &[404],
        );
        assert_eq!(client.call("GET", &trash, Null, 200), json!([]));
        assert_eq!(peer.call("GET", &item, Null, 200)["revision"], 3);
        client.call("DELETE", &item, version(3), 200);
        peer.call("DELETE", &force, version(3), 409);
        race(
            [client, peer],
            "DELETE",
            [&force; 2],
            [version(4), version(4)],
            200,
            &[404],
        );
        assert!(
            db.column(&format!("SELECT id FROM {table} WHERE id={id}"))
                .is_empty()
        );
    }
}
