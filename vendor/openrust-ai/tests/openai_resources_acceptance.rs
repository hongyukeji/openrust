use std::{error::Error, time::Duration};

use openrust::{foundation::configuration::Routing, support::facades::Route, testing::TestApp};
use openrust_ai::{AiError, FileUpload, Files, StoreOptions, Stores};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::TcpListener,
    time::timeout,
};

#[tokio::test]
async fn openai_resources_preserve_pagination_and_report_partial_deletion()
-> Result<(), Box<dyn Error + Send + Sync>> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let upstream = tokio::spawn(async move {
        let file = json!({"id":"file-a","filename":"sample.txt"});
        let store = json!({"id":"vs-a","status":"completed","file_counts":{"completed":1}});
        let member = json!({"id":"file-a","vector_store_id":"vs-a","status":"completed"});
        let create = json!({"name":"docs","metadata":{"description":"sample"},"expires_after":{"anchor":"last_active_at","days":2}});
        let calls = [
            ("POST", "/v1/files", None, file.clone(), "200 OK"),
            (
                "GET",
                "/v1/files/file-a/content",
                None,
                json!("original bytes"),
                "200 OK",
            ),
            (
                "GET",
                "/v1/files?limit=1",
                None,
                json!({"data":[file],"has_more":true,"last_id":"file-a"}),
                "200 OK",
            ),
            (
                "GET",
                "/v1/files?limit=1&after=file-a",
                None,
                json!({"data":[{"id":"file-b"}],"has_more":false}),
                "200 OK",
            ),
            (
                "POST",
                "/v1/vector_stores",
                Some(create),
                store.clone(),
                "200 OK",
            ),
            (
                "GET",
                "/v1/vector_stores/vs-a",
                None,
                store.clone(),
                "200 OK",
            ),
            (
                "GET",
                "/v1/vector_stores?limit=1",
                None,
                json!({"data":[store],"has_more":false}),
                "200 OK",
            ),
            (
                "POST",
                "/v1/vector_stores/vs-a/files",
                Some(json!({"file_id":"file-a","attributes":{"section":3}})),
                member.clone(),
                "200 OK",
            ),
            (
                "GET",
                "/v1/vector_stores/vs-a/files?limit=1",
                None,
                json!({"data":[member],"has_more":true,"last_id":"file-a"}),
                "200 OK",
            ),
            (
                "GET",
                "/v1/vector_stores/vs-a/files?limit=1&after=file-a",
                None,
                json!({"data":[{"id":"file-b","vector_store_id":"vs-a"}],"has_more":false}),
                "200 OK",
            ),
            (
                "DELETE",
                "/v1/vector_stores/vs-a/files/file-a",
                None,
                json!({"id":"file-a","deleted":true}),
                "200 OK",
            ),
            (
                "DELETE",
                "/v1/files/file-a",
                None,
                json!({"error":{"message":"fixture unavailable"}}),
                "503 Service Unavailable",
            ),
            (
                "GET",
                "/v1/vector_stores/vs-a/files?limit=1",
                None,
                json!({"data":[],"has_more":false}),
                "200 OK",
            ),
            (
                "DELETE",
                "/v1/vector_stores/vs-a",
                None,
                json!({"id":"vs-a","deleted":true}),
                "200 OK",
            ),
            (
                "GET",
                "/v1/vector_stores/vs-a",
                None,
                json!({}),
                "404 Not Found",
            ),
        ];
        for (method, path, expected, response, status) in calls {
            let (socket, _) = timeout(Duration::from_secs(10), listener.accept()).await??;
            let mut socket = BufReader::new(socket);
            let mut line = String::new();
            socket.read_line(&mut line).await?;
            assert_eq!(line.trim_end(), format!("{method} {path} HTTP/1.1"));
            let mut length = 0;
            let mut token = false;
            let mut multipart = false;
            loop {
                line.clear();
                assert_ne!(socket.read_line(&mut line).await?, 0);
                if line == "\r\n" {
                    break;
                }
                let (name, value) = line.split_once(':').unwrap();
                if name.eq_ignore_ascii_case("content-length") {
                    length = value.trim().parse()?;
                }
                if name.eq_ignore_ascii_case("authorization") {
                    token = value.trim() == "Bearer resource-fixture";
                }
                if name.eq_ignore_ascii_case("content-type") {
                    multipart = value.trim().starts_with("multipart/form-data; boundary=");
                }
            }
            assert!(token);
            let mut body = vec![0; length];
            socket.read_exact(&mut body).await?;
            if (method, path) == ("POST", "/v1/files") {
                assert!(multipart);
                let body = String::from_utf8(body)?;
                for part in [
                    "name=\"file\"",
                    "filename=\"sample.txt\"",
                    "original bytes",
                    "name=\"purpose\"",
                    "user_data",
                ] {
                    assert!(body.contains(part), "missing {part}");
                }
            } else if let Some(expected) = expected {
                assert_eq!(serde_json::from_slice::<Value>(&body)?, expected);
            } else {
                assert!(body.is_empty());
            }
            let (content_type, body) = match response.as_str() {
                Some(raw) => ("text/plain", raw.to_owned()),
                None => ("application/json", response.to_string()),
            };
            socket.get_mut().write_all(format!(
                "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()
            ).as_bytes()).await?;
        }
        Ok::<_, Box<dyn Error + Send + Sync>>(())
    });
    let mut app = TestApp::create(|builder| {
        builder
            .with_providers(openrust_ai::package_providers())
            .with_config(|_, env| Ok([
                ("app".into(), json!({"locale":"en","fallback_locale":"en"})),
                ("ai".into(), json!({"providers":{"native":{"driver":"openai","url":env.get_utf8("RESOURCE_TEST_URL")?,"key_env":"RESOURCE_TEST_TOKEN"}}})),
            ].into()))
            .with_route_files(Routing::default().web(|| {
                Route::get("/resources", || async {
                    let provider = Some("native");
                    assert!(Files::get("../invalid", provider).await.is_err());
                    let file = Files::put(FileUpload::from_bytes("original bytes", "sample.txt").unwrap(), provider).await.unwrap();
                    assert_eq!(file.contents().await.unwrap(), "original bytes");
                    let files = Files::list(None, 1, provider).await.unwrap();
                    assert_eq!(files.files[0].id(), file.id());
                    assert_eq!(Files::list(files.next_cursor.as_deref(), 1, provider).await.unwrap().files[0].id(), "file-b");
                    let options = StoreOptions { description: Some("sample"), expires_after_days: Some(2), ..Default::default() };
                    let store = Stores::create_with("docs", options, provider).await.unwrap();
                    assert_eq!(store.refresh().await.unwrap().info().file_counts.completed, Some(1));
                    assert_eq!(Stores::list(None, 1, provider).await.unwrap().stores[0].id(), store.id());
                    let attributes = json!({"section":3});
                    let member = store.add(&file, attributes.as_object().unwrap()).await.unwrap();
                    assert_eq!(member.file_id(), Some(file.id()));
                    let members = store.files(None, 1).await.unwrap();
                    assert_eq!(members.files[0].id(), member.id());
                    assert_eq!(store.files(members.next_cursor.as_deref(), 1).await.unwrap().files[0].id(), "file-b");
                    assert!(matches!(store.remove(&member, true).await, Err(AiError::DetachedFileDeletionFailed { file_id, source }) if file_id == file.id() && matches!(*source, AiError::ProviderOverloaded(503))));
                    assert!(store.files(None, 1).await.unwrap().files.is_empty());
                    assert!(store.delete().await.unwrap());
                    assert!(matches!(Stores::get(store.id(), provider).await, Err(AiError::ProviderStatus(404))));
                    "verified"
                })?;
                Ok(())
            }))
    })?;
    std::fs::write(
        app.root().join(".env.testing"),
        format!("RESOURCE_TEST_URL=http://{addr}/v1\nRESOURCE_TEST_TOKEN=resource-fixture\n"),
    )?;
    app.get("/resources").await?.assert_ok();
    upstream.await??;
    Ok(())
}
