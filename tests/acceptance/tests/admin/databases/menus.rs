use super::*;
fn current(client: &mut Session) -> Vec<Value> {
    client
        .call("GET", "menus", Null, 200)
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row["resource"] == "media" || row["resource"] == "menus")
        .cloned()
        .collect()
}
fn save(client: &mut Session, payload: Value, status: u16) {
    client.call("PUT", "menus", payload, status);
}
pub(super) fn check(client: &mut Session, peer: &mut Session, db: &Database) {
    let before = current(client);
    assert_eq!(before.len(), 2);
    assert_eq!(current(peer), before);
    let changes = ["目录一", "目录二"].map(|group| {
        let items = before
            .iter()
            .rev()
            .map(|row| updated(row, json!({"group":group})))
            .collect::<Vec<_>>();
        json!({"original":before,"items":items})
    });
    let winner = race([client, peer], "PUT", ["menus"; 2], changes, 204, &[409]);
    let changed = current(client);
    assert_eq!(changed, current(peer));
    assert_eq!(winner["items"], json!(changed));
    save(peer, json!({"original":changed[..1],"items":before}), 422);
    save(peer, json!({"original":before,"items":before}), 409);
    assert_eq!(current(client), changed);
    save(client, json!({"original":changed,"items":before}), 204);
    assert_eq!(current(peer), before);
    let nested = [0, 1].map(|i| {
        updated(
            &before[i],
            json!({"group":(["内容中心","资料中心"][i]),"subgroups":["同名","报表","年度"]}),
        )
    });
    save(client, json!({"original":before,"items":nested}), 204);
    assert_eq!(current(peer), nested);
    let replace = |path: Value| updated(&nested[0], json!({"subgroups":path}));
    for path in [
        json!(["同名", "同名"]),
        json!(["1", "2", "3", "4"]),
        json!([""]),
        json!([" 同名 ", "同名"]),
        json!(["1".repeat(101)]),
        json!(["内容中心"]),
    ] {
        save(peer, json!({"items":[replace(path)]}), 422);
        assert_eq!(current(client), nested);
    }
    save(peer, json!({"items":[replace(json!([" a "]))]}), 204);
    assert_eq!(current(client), [replace(json!(["a"])), nested[1].clone()]);
    save(client, json!({"items":nested}), 204);
    let leaf = &nested[0];
    let changed = [replace(json!(["新子目录"])), nested[1].clone()];
    save(client, json!({"original":[leaf],"items":[changed[0]]}), 204);
    save(peer, json!({"original":[leaf],"items":[leaf]}), 409);
    assert_eq!(current(peer), changed);
    assert_eq!(
        one(
            db,
            "SELECT COUNT(*) FROM admin_menus WHERE name='年度' AND resource IS NULL"
        ),
        "1"
    );
    let folder = |name: &str| {
        one(
            db,
            &format!("SELECT id FROM admin_menus WHERE name='{name}' AND resource IS NULL"),
        )
    };
    let root = folder("资料中心");
    let child = folder("年度");
    db.fixture_write(&format!(
        "UPDATE admin_menus SET parent_id={child} WHERE id={root}"
    ));
    client.call("GET", "menus", Null, 409);
    save(peer, json!({"items":before}), 409);
    db.fixture_write(&format!(
        "UPDATE admin_menus SET parent_id=NULL WHERE id={root}"
    ));
    assert_eq!(current(peer), changed);
    save(client, json!({"items":before}), 204);
    assert_eq!(current(peer), before);
    assert_eq!(
        one(
            db,
            "SELECT COUNT(*) FROM admin_menus WHERE name IN ('内容中心','资料中心','年度','新子目录') AND resource IS NULL"
        ),
        "0"
    );
    options(client, peer, db, &before);
}
fn options(client: &mut Session, peer: &mut Session, db: &Database, before: &[Value]) {
    let row = |key: &str| before.iter().find(|v| v["resource"] == key).unwrap();
    let media = row("media");
    let editor = row("menus");
    for options in [
        json!({"labels":{"xx":"Invalid"}}),
        json!({"labels":{"en":" "}}),
        json!({"icon":"@raw"}),
        json!({"ability":"unregistered"}),
        json!({"html":"x"}),
    ] {
        save(
            client,
            json!({"items":[updated(media,json!({"options":options}))]}),
            422,
        );
    }
    for options in [
        json!({"disabled":true}),
        json!({"hidden":true}),
        json!({"ability":"admin.access"}),
    ] {
        save(
            client,
            json!({"items":[updated(editor,json!({"options":options}))]}),
            422,
        );
    }
    let admin = one(db, "SELECT id FROM admin_roles WHERE name='administrator'");
    let mut last = media.clone();
    for (options, shown) in [
        (
            json!({"labels":{"zh-Hans":"资源库","en":"Library"},"icon":"tags"}),
            true,
        ),
        (json!({"ability":"admin.menus.manage"}), false),
        (json!({"hidden":true}), false),
        (json!({"disabled":true}), false),
    ] {
        let target = updated(media, json!({"options":options}));
        save(client, json!({"original":[last],"items":[target]}), 204);
        save(peer, json!({"original":[last],"items":[media]}), 409);
        assert!(current(peer).contains(&target));
        db.fixture_write(&format!("DELETE FROM admin_role_permissions WHERE role_id={admin} AND ability='admin.menus.manage'"));
        assert_eq!(current(peer).contains(&target), shown);
        peer.call("GET", "media", Null, 200);
        save(peer, json!({"items":[media]}), 403);
        db.fixture_write(&format!("INSERT INTO admin_role_permissions(role_id,ability) VALUES({admin},'admin.menus.manage')"));
        last = target;
    }
    save(client, json!({"original":[last],"items":[media]}), 204);
    assert_eq!(
        one(
            db,
            "SELECT COUNT(*) FROM admin_menus WHERE options IS NOT NULL"
        ),
        "0"
    );
}
