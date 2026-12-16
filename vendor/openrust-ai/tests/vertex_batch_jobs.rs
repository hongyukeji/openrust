use std::{error::Error, time::Duration};

use futures_util::StreamExt;
use openrust::http::client::Factory;
use openrust::{foundation::configuration::Routing, support::facades::Route, testing::TestApp};
use openrust_ai::{Ai, VertexBatchJobs, VertexBatchObjects};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::TcpListener,
    time::timeout,
};

#[tokio::test]
async fn vertex_objects_only_access_the_configured_storage_prefix()
-> Result<(), Box<dyn Error + Send + Sync>> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let endpoint = format!("http://{}/edge", listener.local_addr()?);
    let objects = VertexBatchObjects::with_endpoint("gs://batch-bucket/team/", &endpoint)?;
    let fixture = tokio::spawn(async move {
        for (method, path, status, body) in [
            (
                "POST",
                "/edge/upload/storage/v1/b/batch-bucket/o?uploadType=media&name=team%2Fjob%2Finput.jsonl&ifGenerationMatch=0",
                "200 OK",
                "{}",
            ),
            (
                "GET",
                "/edge/storage/v1/b/batch-bucket/o/team%2Fjob%2Finput.jsonl?alt=media",
                "200 OK",
                "{}\n",
            ),
            (
                "GET",
                "/edge/storage/v1/b/batch-bucket/o?prefix=team%2Fjob%2F&fields=items%28name%29%2CnextPageToken&maxResults=200",
                "200 OK",
                r#"{"items":[{"name":"team/job/predictions.jsonl"}],"nextPageToken":"next/+"}"#,
            ),
            (
                "GET",
                "/edge/storage/v1/b/batch-bucket/o?prefix=team%2Fjob%2F&fields=items%28name%29%2CnextPageToken&maxResults=200&pageToken=next%2F%2B",
                "200 OK",
                r#"{"items":[{"name":"team/another-job/predictions.jsonl"}]}"#,
            ),
            (
                "DELETE",
                "/edge/storage/v1/b/batch-bucket/o/team%2Fjob%2Finput.jsonl",
                "204 No Content",
                "",
            ),
            (
                "DELETE",
                "/edge/storage/v1/b/batch-bucket/o/team%2Fjob%2Finput.jsonl",
                "404 Not Found",
                "",
            ),
        ] {
            let (socket, _) = timeout(Duration::from_secs(8), listener.accept()).await??;
            let mut socket = BufReader::new(socket);
            let mut line = String::new();
            socket.read_line(&mut line).await?;
            assert_eq!(line.trim_end(), format!("{method} {path} HTTP/1.1"));
            let mut length = 0;
            let mut authorized = false;
            loop {
                line.clear();
                assert_ne!(socket.read_line(&mut line).await?, 0);
                if line == "\r\n" {
                    break;
                }
                let (key, value) = line.split_once(':').unwrap();
                if key.eq_ignore_ascii_case("content-length") {
                    length = value.trim().parse()?;
                }
                if key.eq_ignore_ascii_case("authorization") {
                    authorized = value.trim() == "Bearer fixture";
                }
            }
            assert!(authorized);
            if method == "POST" {
                let mut uploaded = vec![0; length];
                socket.read_exact(&mut uploaded).await?;
                assert_eq!(uploaded, b"{}\n");
            }
            socket.get_mut().write_all(format!(
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            ).as_bytes()).await?;
        }
        Ok::<_, Box<dyn Error + Send + Sync>>(())
    });
    let factory = Factory::new()?;
    let request = || factory.pending_request().with_token("fixture");
    assert!(
        objects
            .delete(request(), "gs://batch-bucket/team-other/result.jsonl")
            .await
            .is_err()
    );
    assert!(objects.object_uri("../result.jsonl").is_err());
    let uri = objects.object_uri("job/input.jsonl")?;
    objects.upload(request(), &uri, b"{}\n".to_vec()).await?;
    let mut stream = objects.download(request(), &uri).await?;
    let mut content = Vec::new();
    while let Some(chunk) = stream.next().await {
        content.extend_from_slice(&chunk?);
    }
    assert_eq!(content, b"{}\n");
    let directory = "gs://batch-bucket/team/job/";
    let (files, cursor) = objects.list(request(), directory, None).await?;
    assert_eq!(files, ["gs://batch-bucket/team/job/predictions.jsonl"]);
    assert_eq!(cursor.as_deref(), Some("next/+"));
    assert!(
        objects
            .list(request(), directory, cursor.as_deref())
            .await
            .is_err()
    );
    assert!(objects.delete(request(), &uri).await?);
    assert!(!objects.delete(request(), &uri).await?);
    fixture.await??;
    Ok(())
}

#[tokio::test]
async fn vertex_jobs_use_the_configured_project_and_location()
-> Result<(), Box<dyn Error + Send + Sync>> {
    const COLLECTION: &str = "projects/image-project/locations/us-central1/batchPredictionJobs";
    const JOB: &str = "projects/image-project/locations/us-central1/batchPredictionJobs/42";
    const BATCH_ID: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAV";
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let endpoint = format!("http://{}/edge", listener.local_addr()?);
    let client = VertexBatchJobs::with_endpoint("image-project", "us-central1", &endpoint)?;
    let fixture = tokio::spawn(async move {
        for (step, (method, path)) in [
            ("POST", COLLECTION.to_owned()),
            ("GET", JOB.to_owned()),
            ("POST", format!("{JOB}:cancel")),
            ("DELETE", JOB.to_owned()),
            ("POST", format!("upload/storage/v1/b/input-bucket/o?uploadType=media&name=batch%2F{BATCH_ID}%2Finput.jsonl&ifGenerationMatch=0")),
            ("POST", COLLECTION.to_owned()),
            ("GET", JOB.to_owned()),
        ].into_iter().enumerate() {
            let (socket, _) = timeout(Duration::from_secs(8), listener.accept()).await??;
            let mut socket = BufReader::new(socket);
            let mut line = String::new();
            socket.read_line(&mut line).await?;
            let path_prefix = if step == 4 { "/edge/" } else { "/edge/v1/" };
            assert_eq!(
                line.trim_end(),
                format!("{method} {path_prefix}{path} HTTP/1.1")
            );
            let mut length = 0;
            let mut authorized = false;
            loop {
                line.clear();
                assert_ne!(socket.read_line(&mut line).await?, 0);
                if line == "\r\n" {
                    break;
                }
                let (key, value) = line.split_once(':').unwrap();
                if key.eq_ignore_ascii_case("content-length") {
                    length = value.trim().parse()?;
                }
                if key.eq_ignore_ascii_case("authorization") {
                    authorized = value.trim() == "Bearer fixture";
                }
            }
            assert!(authorized);
            let mut body = vec![0; length];
            socket.read_exact(&mut body).await?;
            if step == 4 {
                assert_eq!(body, b"{}\n");
            }
            if path == COLLECTION {
                let input = if step == 5 { format!("gs://input-bucket/batch/{BATCH_ID}/input.jsonl") } else { "gs://input-bucket/batch/input.jsonl".into() };
                let output = if step == 5 { format!("gs://input-bucket/batch/{BATCH_ID}/output/") } else { "gs://output-bucket/batch/".into() };
                let mut expected = json!({
                        "displayName":"Image batch",
                        "model":"publishers/google/models/gemini-3.1-flash-image",
                        "inputConfig":{"instancesFormat":"jsonl","gcsSource":{"uris":[input]}},
                        "outputConfig":{"predictionsFormat":"jsonl","gcsDestination":{"outputUriPrefix":output}}
                    });
                if step == 5 {
                    expected["instanceConfig"] = json!({"keyField":"key"});
                }
                assert_eq!(serde_json::from_slice::<Value>(&body)?, expected);
            }
            let body = if path == COLLECTION || method == "GET" {
                json!({"name":JOB,"state":"JOB_STATE_PENDING"}).to_string()
            } else {
                "{}".to_owned()
            };
            socket.get_mut().write_all(format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            ).as_bytes()).await?;
        }
        Ok::<_, Box<dyn Error + Send + Sync>>(())
    });
    let factory = Factory::new()?;
    let request = || factory.pending_request().with_token("fixture");
    let cross_project = "projects/different-project/locations/us-central1/batchPredictionJobs/42";
    assert!(client.get(request(), cross_project).await.is_err());
    let job = client
        .create(
            request(),
            "gemini-3.1-flash-image",
            "Image batch",
            "gs://input-bucket/batch/input.jsonl",
            "gs://output-bucket/batch/",
        )
        .await?;
    assert_eq!(job["name"], JOB);
    assert_eq!(
        client.get(request(), JOB).await?["state"],
        "JOB_STATE_PENDING"
    );
    client.cancel(request(), JOB).await?;
    client.delete(request(), JOB).await?;
    let mut app = TestApp::create(|builder| {
        builder
                .with_providers(openrust_ai::package_providers())
                .with_config(|_, env| {
                    Ok([("app".into(), serde_json::json!({"locale":"en","fallback_locale":"en"})), ("ai".into(), json!({"providers":{"images":{
                    "driver":"vertex", "project":"image-project","location":"us-central1",
                    "url":env.get_utf8("VERTEX_TEST_URL")?,
                    "storage_url":env.get_utf8("VERTEX_TEST_URL")?,
                    "storage_prefix":"gs://input-bucket/batch/","key_env":"VERTEX_TEST_TOKEN"
                }}}))].into())
                })
                .with_route_files(Routing::default().web(|| {
                    Route::get("/vertex", || async {
                        let provider = Ai::text_provider(Some("images")).unwrap();
                        assert_eq!(provider.name(), "images");
                        let vertex = provider.vertex_batch_provider().unwrap();
                        let created = vertex
                            .submit(
                                BATCH_ID,
                                "gemini-3.1-flash-image",
                                "Image batch",
                                b"{}\n".to_vec(),
                            )
                            .await
                            .unwrap();
                        assert_eq!(created["name"], JOB);
                        let job = vertex.get(JOB).await.unwrap();
                        assert_eq!(job["name"], JOB);
                        openrust::http::Response::json(openrust::http::StatusCode::OK, job)
                    })?;
                    Ok(())
                }))
    })?;
    std::fs::write(
        app.root().join(".env.testing"),
        format!("VERTEX_TEST_URL={endpoint}\nVERTEX_TEST_TOKEN=fixture\n"),
    )?;
    app.get("/vertex").await?.assert_ok();
    fixture.await??;
    Ok(())
}
