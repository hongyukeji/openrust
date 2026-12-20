//! 同一隔离站点上的商品、库存、标签、媒体、分类及数据权限。
use super::{Shop, http, session::Session, site, tokens, typescript};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use rusqlite::Connection;
use serde_json::{Value, Value::Null, json};
use std::{collections::BTreeSet, env, path::PathBuf, time::Duration};
fn field(rows: &Value, key: &str) -> Vec<Value> {
    rows.as_array()
        .unwrap()
        .iter()
        .map(|v| v[key].clone())
        .collect()
}
fn schema(db: &Connection) -> (i64, i64) {
    db.execute(site::ACCOUNT, []).unwrap();
    db.execute_batch("INSERT INTO products(author_id,title,stock) VALUES (2,'其他商户',1);
 CREATE TABLE shop_catalog(id INTEGER PRIMARY KEY, seller_id INTEGER NOT NULL, above INTEGER NOT NULL DEFAULT 0, sort_key INTEGER NOT NULL DEFAULT 1000000, caption TEXT NOT NULL, revision INTEGER NOT NULL DEFAULT 1);
 CREATE INDEX catalog_parent ON shop_catalog(seller_id,above,id);
 INSERT INTO shop_catalog(seller_id,caption) VALUES(2,'Kitchen');").unwrap();
    let hidden = db.last_insert_rowid();
    db.execute_batch("ALTER TABLE products ADD COLUMN removed_at INTEGER;
 ALTER TABLE products ADD COLUMN collection_id INTEGER REFERENCES shop_catalog(id);
 CREATE INDEX products_by_collection ON products(collection_id);
 CREATE TABLE shop_variants(id INTEGER PRIMARY KEY, owner_id INTEGER NOT NULL, owner_type TEXT COLLATE NOCASE NOT NULL, sort_order INTEGER NOT NULL, sku TEXT NOT NULL, price INTEGER NOT NULL);
 INSERT INTO shop_variants VALUES(1,2,'other',0,'Private',1);
 CREATE TABLE shop_product_tag(product_id INTEGER NOT NULL REFERENCES products(id), tag_id INTEGER NOT NULL REFERENCES blog_tags(id), PRIMARY KEY(product_id,tag_id));
 CREATE INDEX shop_tag_product ON shop_product_tag(tag_id,product_id);
 INSERT INTO blog_tags(author_id,name) VALUES(2,'External');").unwrap();
    (hidden, db.last_insert_rowid())
}
fn upload(api: &Session, name: &str) -> u64 {
    let mut body=format!("--shop\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{name}.png\"\r\nContent-Type: image/png\r\n\r\n").into_bytes();
    body.extend(STANDARD.decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=").unwrap());
    body.extend_from_slice(b"\r\n--shop--\r\n");
    let cookie = api.cookies.values().cloned().collect::<Vec<_>>().join("; ");
    let response = http::request_bytes(
        api.server.address,
        "POST",
        "/api/admin/v1/media",
        "application/json",
        [
            ("Cookie", cookie.as_str()),
            ("X-CSRF-TOKEN", api.token.as_str()),
            ("Content-Type", "multipart/form-data; boundary=shop"),
        ],
        &body,
        Duration::from_secs(5),
    )
    .unwrap();
    assert_eq!(response.status(), 201);
    serde_json::from_str::<Value>(&response.body).unwrap()["data"]["id"]
        .as_u64()
        .unwrap()
}
fn menu(host: &Shop, api: &mut Session) {
    let preview = api.call(
        "POST",
        "dashboard/generator",
        json!({"model":"Product","module":"Shop"}),
        200,
    );
    assert_eq!(
        preview["path"],
        "modules/shop/src/admin/resources/product_resource.rs"
    );
    assert_eq!(preview["status"], "conflict");
    assert!(!preview["source"].as_str().unwrap().contains("LowStock"));
    assert_eq!(
        preview["command"],
        "./artisan make:admin-resource Product --generate --module=Shop"
    );
    let report: Value = serde_json::from_str(&host.artisan(&[
        "make:admin-resource",
        "Product",
        "--module=Shop",
        "--generate",
        "--dry-run",
        "--json",
    ]))
    .unwrap();
    assert_eq!(preview["source"], report["source"]);
    let items = api.call("GET", "menus", Null, 200);
    let find = |key: &str| {
        items
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["resource"] == key)
            .unwrap()
    };
    assert_eq!(find("low-stock")["dashboard_order"], 20);
    find("warehouse-page");
    find("inventory-page");
    assert_eq!(find("restock-widget")["dashboard_order"], 100);
    for (key, title) in [
        ("inventory-page", "Inventory"),
        ("restock-widget", "Restock"),
    ] {
        assert_eq!(
            api.call("GET", &format!("schemas/{key}"), Null, 200)["blocks"],
            json!([{"type":"text","title":title,"body":format!("{title} custom content")}])
        );
    }
    for key in ["low-stock", "products"] {
        assert_eq!(find(key)["group"], "扩展示例");
    }
}
fn total(api: &mut Session, path: &str) -> Value {
    api.envelope("GET", path, Null, 200)["meta"]["total"].clone()
}
fn stock(api: &mut Session) -> Value {
    api.call("GET", "schemas/low-stock", Null, 200)["blocks"][0]["value"].clone()
}
fn category(api: &mut Session, caption: &str, above: u64) -> u64 {
    api.call(
        "POST",
        "shop-catalog",
        json!({"caption":caption,"above":above}),
        201,
    )["id"]
        .as_u64()
        .unwrap()
}
fn version(id: u64, revision: u8) -> Value {
    json!({"versions":{(id.to_string()):revision}})
}
fn products(api: &mut Session, db: &Connection, hidden: i64, other: i64) {
    assert_eq!(stock(api), "0");
    api.call("GET", "products/1", Null, 404);
    api.call("POST", "products", json!({"title":"B","stock":-1}), 422);
    api.call(
        "POST",
        "products",
        json!({"title":"B","stock":1,"author_id":2}),
        422,
    );
    assert_eq!(total(api, "products"), 0);
    let tag = api.call("POST", "blog-tags", json!({"name":"Kitchen"}), 201)["id"]
        .as_u64()
        .unwrap();
    let options = "products/options/tag_ids";
    let labels = json!([{"id":tag,"label":"Kitchen"}]);
    assert_eq!(api.call("GET", options, Null, 200), labels);
    let front = upload(api, "front");
    let back = upload(api, "back");
    let kitchen = category(api, "Kitchen", 0);
    let cups = category(api, "Cups", kitchen);
    let branch = "products/options/collection_id?parent=";
    assert_eq!(
        api.call("GET", &format!("{branch}0"), Null, 200),
        json!([{"id":kitchen,"label":"Kitchen","has_children":true}])
    );
    assert_eq!(
        api.call("GET", &format!("{branch}{kitchen}"), Null, 200),
        json!([{"id":cups,"label":"Cups","has_children":false}])
    );
    api.call("GET", &format!("{branch}{hidden}"), Null, 404);
    api.call(
        "POST",
        "shop-catalog",
        json!({"caption":"Out of scope","above":hidden}),
        422,
    );
    let parent = format!("shop-catalog/{kitchen}");
    api.call(
        "PATCH",
        &parent,
        json!({"above":cups,"versions":{(kitchen.to_string()):1}}),
        422,
    );
    api.call("DELETE", &parent, version(kitchen, 1), 409);
    let cup = json!({"collection_id":cups,"gallery":[back,front],"portrait":front,"title":"  茶杯  ","stock":2,"variants":[{"sku":"Blue","price":990}],"tag_ids":[tag]});
    for (field, value) in [
        ("collection_id", json!(hidden)),
        ("tag_ids", json!([other])),
        (
            "variants",
            json!([{"sku":"Blue","price":990},{"sku":"Red","price":0}]),
        ),
        ("gallery", json!([front, front])),
        ("gallery", json!([back, front, 999])),
        ("portrait", json!([front])),
    ] {
        let mut bad = cup.clone();
        bad[field] = value;
        api.call("POST", "products", bad, 422);
    }
    for refs in field(&api.call("GET", "media", Null, 200), "references") {
        assert!(refs.as_array().unwrap().is_empty());
    }
    assert_eq!(total(api, "products"), 0);
    let id = api.call("POST", "products", cup, 201)["id"]
        .as_u64()
        .unwrap();
    assert_eq!(id, 2);
    db.execute(
        "INSERT INTO shop_variants VALUES(3,2,'Product',0,'Case',1)",
        [],
    )
    .unwrap();
    assert_eq!(
        db.query_row(
            "SELECT COUNT(*) FROM shop_variants WHERE owner_type='product'",
            [],
            |row| row.get::<_, i64>(0)
        )
        .unwrap(),
        2
    );
    let path = "products/2";
    let item = api.call("GET", path, Null, 200);
    assert_eq!(item["collection_id"], cups);
    assert_eq!(
        api.envelope("GET", path, Null, 200)["related"]["collection_id"],
        json!([{"id":cups,"label":"Cups"}])
    );
    for (key, n) in [(cups, 1), (kitchen, 0)] {
        assert_eq!(
            total(api, &format!("products?related[collection_id]={key}")),
            n
        );
    }
    api.call(
        "DELETE",
        &format!("shop-catalog/{cups}"),
        version(cups, 1),
        409,
    );
    assert_eq!(item["gallery"], json!([front, back]));
    assert_eq!(item["portrait"], front);
    api.call("DELETE", &format!("media/{back}"), Null, 409);
    api.call("GET", &format!("branding/{front}"), Null, 404);
    assert_eq!(item["title"], "茶杯");
    assert_eq!(item["revision"], 1);
    assert_eq!(item["stock"], 2);
    assert_eq!(item["$display"], json!({"stock":"库存 2"}));
    assert_eq!(
        api.call("GET", "products", Null, 200)[0]["$display"],
        item["$display"]
    );
    assert_eq!(
        field(
            &api.call("GET", "schemas/products", Null, 200)["custom"],
            "name"
        ),
        ["approve", "restock"]
    );
    api.call("POST", "products/2/actions/approve", version(id, 1), 403);
    assert_eq!(api.call("GET", path, Null, 200), item);
    api.call("DELETE", &format!("blog-tags/{tag}"), version(tag, 1), 409);
    assert_eq!(api.call("GET", path, Null, 200), item);
    assert_eq!(item["tag_ids"], json!([tag]));
    assert_eq!(
        api.envelope("GET", path, Null, 200)["related"]["tag_ids"],
        labels
    );
    api.call(
        "PATCH",
        path,
        json!({"versions":{"2":1},"tag_ids":[other],"stock":99,"variants":[]}),
        422,
    );
    assert_eq!(api.call("GET", path, Null, 200), item);
    let role = db
        .query_row(
            "SELECT id FROM admin_roles WHERE name='administrator'",
            [],
            |row| row.get::<_, i64>(0),
        )
        .unwrap();
    db.execute(
        "DELETE FROM admin_role_permissions WHERE role_id=? AND ability='blog.tag.view_any'",
        [role],
    )
    .unwrap();
    api.call("GET", options, Null, 403);
    let hidden = api.envelope("GET", path, Null, 200);
    for name in ["data", "related"] {
        assert!(hidden[name].get("tag_ids").is_none());
    }
    let fields = ["collection_id", "gallery", "portrait"];
    assert_eq!(
        hidden["related"]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect::<BTreeSet<_>>(),
        BTreeSet::from(fields)
    );
    assert_eq!(
        field(
            &api.call("GET", "schemas/products", Null, 200)["selects"],
            "name"
        ),
        fields
    );
    api.call(
        "PATCH",
        path,
        json!({"versions":{"2":1},"tag_ids":[],"variants":[]}),
        403,
    );
    db.execute(
        "INSERT INTO admin_role_permissions(role_id,ability) VALUES(?,'blog.tag.view_any')",
        [role],
    )
    .unwrap();
    assert_eq!(api.call("GET", path, Null, 200), item);
    assert_eq!(item["variants"], json!([{"id":2,"sku":"Blue","price":990}]));
    for (key, sku) in [(1, "Private"), (3, "Case")] {
        api.call(
            "PATCH",
            path,
            json!({"stock":999,"versions":{"2":1},"variants":[{"id":key,"sku":sku,"price":2}]}),
            422,
        );
    }
    assert_eq!(api.call("GET", path, Null, 200), item);
    assert_eq!(stock(api), "1");
    api.call(
        "PATCH",
        path,
        json!({"stock":20,"gallery":[front],"versions":{"2":1}}),
        200,
    );
    api.call("DELETE", path, version(id, 1), 409);
    assert_eq!(stock(api), "0");
    api.call("DELETE", &format!("media/{back}"), Null, 204);
    api.call("DELETE", &format!("media/{front}"), Null, 409);
    api.call("DELETE", path, version(id, 2), 200);
    assert_eq!(total(api, "products"), 0);
    api.call("GET", path, Null, 404);
    assert_eq!(
        api.call("GET", "products/trash", Null, 200)[0]["$display"],
        json!({"stock":"库存 20"})
    );
    api.call("DELETE", &format!("media/{front}"), Null, 409);
    api.call("POST", "products/2/restore", version(id, 2), 409);
    api.call("POST", "products/2/restore", version(id, 3), 200);
    let restored = api.envelope("GET", "products/2?blocks=1", Null, 200);
    assert_eq!(restored["data"]["variants"], item["variants"]);
    assert_eq!(restored["data"]["tag_ids"], json!([tag]));
    assert_eq!(restored["data"]["gallery"], json!([front]));
    assert_eq!(restored["data"]["portrait"], front);
    assert_eq!(restored["data"]["collection_id"], cups);
    assert_eq!(
        restored["history"][0]["event"],
        "admin.api.products.restore_deleted"
    );
    api.call("DELETE", path, version(id, 4), 200);
    api.call("DELETE", "products/2/force", version(id, 5), 200);
    assert_eq!(total(api, "products/trash"), 0);
    api.call("DELETE", &format!("media/{front}"), Null, 204);
    let bowls = category(api, "Bowls", kitchen);
    api.call("POST","shop-catalog/reorder",json!({"parent":kitchen,"ids":[bowls,cups],"versions":{(cups.to_string()):1,(bowls.to_string()):1}}),200);
    let rows = api.call("GET", "shop-catalog?tree=1", Null, 200);
    assert_eq!(
        rows.as_array()
            .unwrap()
            .iter()
            .filter(|v| v["above"] == kitchen)
            .map(|v| v["caption"].clone())
            .collect::<Vec<_>>(),
        ["Bowls", "Cups"]
    );
    for key in [cups, bowls, kitchen] {
        api.call(
            "DELETE",
            &format!("shop-catalog/{key}"),
            version(key, if key == kitchen { 1 } else { 2 }),
            200,
        );
    }
}
pub(super) fn verify(host: &Shop) {
    host.artisan(&["migrate", "--force"]);
    let db = host.db();
    let (hidden, other) = schema(&db);
    host.artisan(&["admin:user", "1"]);
    {
        let launch = || http::Server::launch(host.command().env("APP_ENV", "local"));
        let server = launch();
        let mut api = Session::login(&server, "admin");
        menu(host, &mut api);
        products(&mut api, &db, hidden, other);
        let peer = launch();
        typescript::verify(
            &PathBuf::from(env::var_os("ADMIN_CLIENT_DIR").unwrap()),
            peer.address.port(),
            host.artisan(&["admin:openapi"]).as_bytes(),
            include_str!("../../../admin/shop_client.mts"),
            &[],
        );
        tokens::verify(host, &db, &peer, &mut api);
        assert_eq!(total(&mut api, "products"), 0);
    }
    let query = |sql: &str| {
        db.prepare(sql)
            .unwrap()
            .query_map([], |row| row.get::<_, String>(0))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap()
    };
    assert_eq!(
        query("SELECT CAST(COUNT(*) AS TEXT) FROM shop_product_tag"),
        ["0"]
    );
    assert_eq!(
        query("SELECT name FROM blog_tags ORDER BY id"),
        ["External", "Kitchen"]
    );
    assert_eq!(
        query("SELECT owner_type||':'||sku FROM shop_variants ORDER BY id"),
        ["other:Private", "Product:Case"]
    );
    assert_eq!(
        query("SELECT author_id||':'||title FROM products"),
        ["2:其他商户"]
    );
}
