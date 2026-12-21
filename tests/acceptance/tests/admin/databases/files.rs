use super::*;
fn upload(client: &Session) -> u64 {
    media::upload(client, &media::png(), "file.png")
        .try_into()
        .unwrap()
}
pub(super) fn check(client: &mut Session, peer: &mut Session, db: &Database) {
    let resource = "blog-articles";
    let second = upload(client);
    let schema = "schemas/blog-articles";
    let meta = get(peer, schema);
    let choice = |name: &str| {
        meta["selects"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["name"] == name)
            .unwrap()
    };
    let cover = choice("cover_id");
    let files = choice("attachment_ids");
    assert_eq!(cover["thumbnail"], true);
    assert!(files.get("thumbnail").is_none());
    assert_eq!(cover["media"], "image");
    assert_eq!(cover["many"], false);
    assert_eq!(files["media"], "file");
    assert_eq!(files["max"], 8);
    assert_eq!(files["upload"], true);
    let options = |actor: &mut Session, name: &str| {
        get(actor, &format!("{resource}/options/{name}"))
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v["id"].as_u64().unwrap())
            .collect::<Vec<_>>()
    };
    let mut ids = options(peer, "cover_id");
    ids.sort_unstable();
    assert_eq!(ids, [1, second]);
    let data = json!({"title":"Private attachments","content":"Draft","cover_id":1,"attachment_ids":[1,second]});
    for bad in [
        json!({"cover_id":[1]}),
        json!({"attachment_ids":1}),
        json!({"attachment_ids":[1,1]}),
        json!({"cover_id":99999}),
        json!({"attachment_ids":(1..10).collect::<Vec<_>>()}),
    ] {
        peer.call("POST", resource, updated(&data, bad), 422);
    }
    db.fixture_write(&format!(
        "UPDATE admin_media SET user_id=2 WHERE id={second}"
    ));
    assert_eq!(options(peer, "attachment_ids"), [1]);
    peer.call("POST", resource, data.clone(), 422);
    db.fixture_write(&format!(
        "UPDATE admin_media SET user_id=1,mime='application/pdf' WHERE id={second}"
    ));
    peer.call(
        "POST",
        resource,
        updated(&data, json!({"cover_id":second})),
        422,
    );
    assert_eq!(options(peer, "cover_id"), [1]);
    db.fixture_write(&format!(
        "UPDATE admin_media SET mime='image/png' WHERE id={second}"
    ));
    let key = insert(client, resource, data);
    let path = format!("{resource}/{key}");
    let refs = || {
        one(
            db,
            "SELECT COUNT(*) FROM admin_media_references WHERE settings_group LIKE '@r:%'",
        )
    };
    assert_eq!(refs(), "3");
    let linked = peer.envelope("GET", &path, Null, 200);
    assert_eq!(linked["data"]["attachment_ids"], json!([1, second]));
    assert_eq!(linked["data"]["cover_id"], 1);
    assert_eq!(
        linked["related"]["cover_id"],
        json!([{"id":1,"label":"file.png"}])
    );
    let item = |actor: &mut Session| {
        get(actor, "blog-articles?search=Private")
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["id"] == key)
            .unwrap()
            .clone()
    };
    assert_eq!(item(peer)["cover_id"], 1);
    assert!(item(peer).get("attachment_ids").is_none());
    for (alter, restore) in [
        ("user_id=99999", "user_id=1"),
        ("mime='text/plain'", "mime='image/png'"),
    ] {
        db.fixture_write(&format!("UPDATE admin_media SET {alter} WHERE id=1"));
        assert!(item(peer).get("cover_id").is_none());
        db.fixture_write(&format!("UPDATE admin_media SET {restore} WHERE id=1"));
    }
    for row in get(client, "media?usage=used").as_array().unwrap() {
        let refs = row["references"].as_array().unwrap();
        assert!(!refs.is_empty() && refs.iter().all(|v| v == "@resource"));
    }
    for id in [1, second] {
        peer.call("GET", &format!("branding/{id}"), Null, 404);
        peer.call("DELETE", &format!("media/{id}"), Null, 409);
    }
    let role = one(db, "SELECT id FROM admin_roles WHERE name='administrator'");
    db.fixture_write(&format!(
        "DELETE FROM admin_role_permissions WHERE role_id={role} AND ability='admin.media.view'"
    ));
    peer.call("GET", "blog-articles/options/cover_id", Null, 403);
    assert!(item(peer).get("cover_id").is_none());
    let clear = updated(&revision(key, 1), json!({"cover_id":null}));
    peer.call("PATCH", &path, clear.clone(), 403);
    let limited = peer.envelope("GET", &path, Null, 200);
    for name in ["cover_id", "attachment_ids"] {
        assert!(limited["data"].get(name).is_none() && limited["related"].get(name).is_none());
        assert!(
            get(peer, schema)["selects"]
                .as_array()
                .unwrap()
                .iter()
                .all(|s| s["name"] != name)
        );
    }
    assert_eq!(refs(), "3");
    db.fixture_write(&format!(
        "INSERT INTO admin_role_permissions(role_id,ability) VALUES({role},'admin.media.view')"
    ));
    peer.call(
        "PATCH",
        &path,
        updated(
            &revision(key, 1),
            json!({"cover_id":second,"attachment_ids":[]}),
        ),
        200,
    );
    assert_eq!(refs(), "1");
    client.call("PATCH", &path, clear, 409);
    assert_eq!(get(peer, &path)["cover_id"], second);
    assert_eq!(item(peer)["cover_id"], second);
    client.call("DELETE", &path, revision(key, 2), 200);
    peer.call("DELETE", &format!("media/{second}"), Null, 409);
    client.call("POST", &format!("{path}/restore"), revision(key, 3), 200);
    assert_eq!(get(peer, &path)["cover_id"], second);
    assert_eq!(item(peer)["cover_id"], second);
    client.call("DELETE", &path, revision(key, 4), 200);
    client.call("DELETE", &format!("{path}/force"), revision(key, 5), 200);
    assert_eq!(refs(), "0");
    peer.call("DELETE", &format!("media/{second}"), Null, 204);
}
pub(super) fn avatar(
    client: &mut Session,
    peer: &mut Session,
    writer: &mut Session,
    role: u64,
    db: &Database,
) {
    let path = "settings/ui_uploads";
    let policy = get(peer, path);
    assert_eq!(policy["values"]["disk"], "local");
    writer.call("GET", path, Null, 403);
    client.call(
        "PATCH",
        path,
        json!({"original":policy["values"],"values":{"disk":"public"}}),
        422,
    );
    client.call(
        "PATCH",
        path,
        json!({"original":policy["values"],"values":{"png":false}}),
        204,
    );
    let png = |actor: &mut Session| {
        get(actor, "media/policy")["extensions"]
            .as_array()
            .unwrap()
            .contains(&json!("png"))
    };
    assert!(!png(peer));
    let latest = get(peer, path);
    peer.call(
        "POST",
        "settings/ui_uploads/reset",
        json!({"original":latest["values"]}),
        204,
    );
    assert!(png(client));
    assert_eq!(upload(client), 1);
    assert_eq!(get(client, "media")[0]["name"], "file.png");
    assert_eq!(one(db, "SELECT disk FROM admin_media"), "local");
    let avatar = "me/avatar";
    let link = "avatars/1/1";
    let change = json!({"original":null,"media_id":1});
    client.call("PUT", avatar, json!({"media_id":1}), 422);
    writer.call("PUT", avatar, change.clone(), 403);
    client.call(
        "PUT",
        &format!("roles/{role}"),
        json!({"name":"验收角色","abilities":["admin.access","admin.media.view"]}),
        200,
    );
    writer.call("PUT", avatar, change.clone(), 404);
    race(
        [client, peer],
        "PUT",
        [avatar; 2],
        [change.clone(), change],
        204,
        &[409],
    );
    assert_eq!(get(peer, "me/profile")["avatar_id"], 1);
    assert_eq!(
        get(peer, "media?user_id=1&usage=used")[0]["references"],
        json!(["@avatar.1"])
    );
    assert_eq!(get(writer, "media?user_id=2"), json!([]));
    peer.call("GET", "branding/1", Null, 404);
    writer.call("GET", link, Null, 403);
    assert!(media::image(peer, link, false).starts_with(b"\x89PNG"));
    peer.call("DELETE", "media/1", Null, 409);
    client.call("PUT", avatar, json!({"original":1,"media_id":null}), 204);
    peer.call("GET", link, Null, 404);
    let result = get(client, "audit?event=admin.api.avatar.update");
    let actions = result["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["status"] == 204)
        .map(|r| r["action"].as_str().unwrap())
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(
        actions,
        ["set_avatar", "clear_avatar"].into_iter().collect()
    );
}
