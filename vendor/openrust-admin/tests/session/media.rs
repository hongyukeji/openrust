use super::*;

const PNG: &[u8] = b"\x89PNG\r\n\x1a\nfixture";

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
    for client in [&admin, &writer] {
        app.call(upload(client, "test.png", PNG))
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
    for method in ["GET", "DELETE"] {
        app.call(writer.request(method, "media/1", json!({})))
            .await
            .unwrap()
            .assert_status(404);
    }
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
    app.call(admin.request("GET", "media/2", json!({})))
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
