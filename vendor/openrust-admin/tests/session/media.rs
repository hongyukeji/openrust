use super::*;

// 一像素 PNG，用于实际解码和缩略图响应。
const PNG: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 4, 0,
    0, 0, 181, 28, 12, 2, 0, 0, 0, 11, 73, 68, 65, 84, 120, 218, 99, 100, 248, 15, 0, 1, 5, 1, 1,
    39, 24, 227, 102, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];

fn upload(client: &Client, name: &str, bytes: &[u8]) -> http::Request<Body> {
    let mut body=format!("--admin-test\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{name}\"\r\nContent-Type: image/png\r\n\r\n").into_bytes();
    body.extend_from_slice(bytes);
    body.extend_from_slice(b"\r\n--admin-test--\r\n");
    http::Request::post("/api/admin/v1/media")
        .header("accept", "application/json")
        .header("cookie", &client.cookie)
        .header("x-csrf-token", &client.token)
        .header("content-type", "multipart/form-data; boundary=admin-test")
        .body(Body::from(body))
        .unwrap()
}

#[tokio::test]
async fn unavailable_disk_never_reads_or_deletes_a_matching_local_path() {
    let mut app = application().await;
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    let admin = Client::login(&mut app, "admin@example.test").await;
    app.call(upload(&admin, "local.png", PNG))
        .await
        .unwrap()
        .assert_status(201);
    db.statement("INSERT INTO admin_media_cleanup(media_id,user_id,path,disk) SELECT 42,user_id,path,'s3' FROM admin_media WHERE id=1", &[]).await.unwrap();
    app.call(admin.request("POST", "media/cleanup", json!({"ids":[42]})))
        .await
        .unwrap()
        .assert_status(202)
        .assert_json_path("data.pending", json!([42]));
    app.call(admin.request("GET", "media/1", json!({})))
        .await
        .unwrap()
        .assert_download("local.png");
    db.statement("UPDATE admin_media SET disk='s3' WHERE id=1", &[])
        .await
        .unwrap();
    for path in ["media/1", "media/1/thumbnail", "media/1/convert/webp"] {
        app.call(admin.request("GET", path, json!({})))
            .await
            .unwrap()
            .assert_status(503);
    }
    app.call(admin.request("GET", "media?disk=s3", json!({})))
        .await
        .unwrap()
        .assert_json_path("data.0.disk", "s3");
}

#[tokio::test]
async fn private_media_checks_content_ownership_and_revocation() {
    let mut app = application().await;
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    db.statement("INSERT INTO users(email,password) SELECT 'writer@example.test',password FROM users WHERE id=1",&[]).await.unwrap();
    let admin = Client::login(&mut app, "admin@example.test").await;
    app.call(admin.request("POST","roles",json!({"name":"作者","abilities":["admin.access","admin.media.view","admin.media.upload","admin.media.delete"]}))).await.unwrap().assert_status(201);
    app.call(admin.request("PUT", "roles/2/users/2", json!({})))
        .await
        .unwrap()
        .assert_status(204);
    let writer = Client::login(&mut app, "writer@example.test").await;
    for (name, data) in [
        ("fake.png", b"not a png".as_slice()),
        ("fake.pdf", PNG),
        ("fake.html", PNG),
    ] {
        app.call(upload(&writer, name, data))
            .await
            .unwrap()
            .assert_status(422);
    }
    for (client, bytes) in [
        (&admin, b"\x89PNG\r\n\x1a\nfixture".as_slice()),
        (&writer, PNG),
    ] {
        app.call(upload(client, "test.png", bytes))
            .await
            .unwrap()
            .assert_status(201);
    }
    let list = app
        .call(writer.request("GET", "media", json!({})))
        .await
        .unwrap();
    list.assert_ok()
        .assert_json_path("meta.total", 1)
        .assert_json_path("data.0.user_id", 2);
    assert!(list.json()["data"][0].get("path").is_none());
    let avif = openrust::foundation::starter::AVIF_ENABLED;
    let mut formats = vec!["png", "jpg", "webp"];
    if avif {
        formats.push("avif");
    } else {
        app.call(writer.request("GET", "media/2/convert/avif", json!({})))
            .await
            .unwrap()
            .assert_status(404);
    }
    list.assert_json_path("data.0.conversions", json!(formats));
    for (path, status) in [("media/1/convert/png", 404), ("media/2/convert/html", 404)] {
        app.call(writer.request("GET", path, json!({})))
            .await
            .unwrap()
            .assert_status(status);
    }
    app.call(admin.request("GET", "media/1/convert/png", json!({})))
        .await
        .unwrap()
        .assert_status(422);
    for format in formats {
        let mime = if format == "jpg" {
            "image/jpeg".to_owned()
        } else {
            format!("image/{format}")
        };
        app.call(writer.request("GET", &format!("media/2/convert/{format}"), json!({})))
            .await
            .unwrap()
            .assert_ok()
            .assert_header("cache-control", "private, no-store")
            .assert_header("content-type", &mime)
            .assert_header("x-content-type-options", "nosniff");
    }
    let selection = json!({"original":null,"media_id":2});
    app.call(admin.request("PUT", "me/avatar", json!({"original":null,"media_id":1})))
        .await
        .unwrap()
        .assert_status(422);
    app.call(admin.request("PUT", "me/avatar", selection.clone()))
        .await
        .unwrap()
        .assert_status(404);
    app.call(writer.request("PUT", "me/avatar", selection))
        .await
        .unwrap()
        .assert_status(204);
    app.call(admin.request("GET", "roles/members?search=2", json!({})))
        .await
        .unwrap()
        .assert_json_path("data.items.0.avatar_id", 2);
    app.call(writer.request("DELETE", "media/2", json!({})))
        .await
        .unwrap()
        .assert_status(409);
    app.call(writer.request("GET", "branding/2", json!({})))
        .await
        .unwrap()
        .assert_status(404);
    for client in [&admin, &writer] {
        app.call(client.request("POST", "media/folders", json!({"name":"Editorial"})))
            .await
            .unwrap()
            .assert_status(201);
    }
    let folders = app
        .call(writer.request("GET", "media/folders", json!({})))
        .await
        .unwrap();
    assert_eq!(
        folders.json()["data"],
        json!([{"id":2,"user_id":2,"name":"Editorial"}])
    );
    for (method, path, body) in [
        ("PUT", "media/folders/1", json!({"name":"Other"})),
        ("DELETE", "media/folders/1", json!({})),
        ("POST", "media/folders/1/move", json!({"ids":[2]})),
        ("POST", "media/folders/2/move", json!({"ids":[2,1]})),
    ] {
        app.call(writer.request(method, path, body))
            .await
            .unwrap()
            .assert_status(404);
    }
    app.call(admin.request("POST", "media/folders/1/move", json!({"ids":[2]})))
        .await
        .unwrap()
        .assert_status(404);
    app.call(writer.request("GET", "media", json!({})))
        .await
        .unwrap()
        .assert_json_path("data.0.folder_id", 0);
    app.call(admin.request("POST", "media/folders/2/move", json!({"ids":[2]})))
        .await
        .unwrap()
        .assert_status(204);
    for method in ["GET", "DELETE"] {
        app.call(writer.request(method, "media/1", json!({})))
            .await
            .unwrap()
            .assert_status(404);
    }
    app.call(writer.request("DELETE", "media", json!({"ids":[2,1]})))
        .await
        .unwrap()
        .assert_status(404);
    db.statement("INSERT INTO admin_media_cleanup(media_id,user_id,path) VALUES (99,1,'admin/media/1/removed.png')",&[]).await.unwrap();
    let hidden = app
        .call(writer.request("GET", "media/cleanup", json!({})))
        .await
        .unwrap();
    assert_eq!(hidden.json()["data"], json!([]));
    app.call(writer.request("POST", "media/cleanup", json!({"ids":[99]})))
        .await
        .unwrap()
        .assert_status(404);
    app.call(admin.request("POST", "media/cleanup", json!({"ids":[99]})))
        .await
        .unwrap()
        .assert_status(204);
    for client in [&admin, &writer] {
        let response = app
            .call(client.request("GET", "media/2", json!({})))
            .await
            .unwrap();
        response
            .assert_ok()
            .assert_download("test.png")
            .assert_header("cache-control", "private, no-store");
        assert_eq!(response.body(), PNG);
    }
    db.statement("DELETE FROM admin_role_permissions WHERE ability='admin.media.manage_all' OR role_id=2 AND ability='admin.media.delete'",&[]).await.unwrap();
    app.call(admin.request("DELETE", "media", json!({"ids":[1,2]})))
        .await
        .unwrap()
        .assert_status(404);
    app.call(writer.request("DELETE", "media", json!({"ids":[2]})))
        .await
        .unwrap()
        .assert_status(403);
    app.call(writer.request("POST", "media/cleanup", json!({"ids":[2]})))
        .await
        .unwrap()
        .assert_status(403);
    app.call(admin.request("POST", "media/folders/0/move", json!({"ids":[2]})))
        .await
        .unwrap()
        .assert_status(404);
    app.call(writer.request("DELETE", "media/folders/2", json!({})))
        .await
        .unwrap()
        .assert_status(403);
    db.statement(
        "DELETE FROM admin_role_permissions WHERE role_id=2 AND ability='admin.media.upload'",
        &[],
    )
    .await
    .unwrap();
    app.call(writer.request(
        "POST",
        "media/2/crop",
        json!({"x":0,"y":0,"width":1,"height":1}),
    ))
    .await
    .unwrap()
    .assert_status(403);
    app.call(writer.request("POST", "media/folders/0/move", json!({"ids":[2]})))
        .await
        .unwrap()
        .assert_status(403);
    app.call(admin.request("GET", "media/2", json!({})))
        .await
        .unwrap()
        .assert_status(404);
    // 账号管理员可以查看当前头像缩略图，但不能据此下载原文件。
    app.call(admin.request("GET", "avatars/2/2", json!({})))
        .await
        .unwrap()
        .assert_ok()
        .assert_header("cache-control", "private, no-store");
    db.statement(
        "DELETE FROM admin_role_permissions WHERE role_id=2 AND ability='admin.media.view'",
        &[],
    )
    .await
    .unwrap();
    app.call(writer.request("GET", "media/2/convert/webp", json!({})))
        .await
        .unwrap()
        .assert_status(403);
    app.call(writer.request("PUT", "me/avatar", json!({"original":2,"media_id":2})))
        .await
        .unwrap()
        .assert_status(403);
    app.call(writer.request("PUT", "me/avatar", json!({"original":2,"media_id":null})))
        .await
        .unwrap()
        .assert_status(204);
    app.call(admin.request("GET", "avatars/2/2", json!({})))
        .await
        .unwrap()
        .assert_status(404);
    app.call(writer.request("DELETE", "media/2", json!({})))
        .await
        .unwrap()
        .assert_status(403);
    app.call(admin.request("DELETE", "media/1", json!({})))
        .await
        .unwrap()
        .assert_status(204);
    app.call(admin.request("GET", "media/1", json!({})))
        .await
        .unwrap()
        .assert_status(404);
    let folder = app.root().join("private/admin/media/1");
    assert_eq!(folder.read_dir().unwrap().count(), 0);
    db.statement("DROP TABLE admin_media", &[]).await.unwrap();
    app.call(upload(&admin, "failure.png", PNG))
        .await
        .unwrap()
        .assert_status(500);
    assert_eq!(folder.read_dir().unwrap().count(), 0);
}
