use std::{error::Error, time::Duration};

use openrust::http::client::Factory;
use openrust_ai::VertexBatchJobs;
use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::TcpListener,
    time::timeout,
};

#[tokio::test]
async fn vertex_jobs_use_the_configured_project_and_location()
-> Result<(), Box<dyn Error + Send + Sync>> {
    const COLLECTION: &str = "projects/image-project/locations/us-central1/batchPredictionJobs";
    const JOB: &str = "projects/image-project/locations/us-central1/batchPredictionJobs/42";
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let endpoint = format!("http://{}/edge", listener.local_addr()?);
    let client = VertexBatchJobs::with_endpoint("image-project", "us-central1", &endpoint)?;
    let fixture = tokio::spawn(async move {
        for (method, path) in [
            ("POST", COLLECTION.to_owned()),
            ("GET", JOB.to_owned()),
            ("POST", format!("{JOB}:cancel")),
            ("DELETE", JOB.to_owned()),
        ] {
            let (socket, _) = timeout(Duration::from_secs(8), listener.accept()).await??;
            let mut socket = BufReader::new(socket);
            let mut line = String::new();
            socket.read_line(&mut line).await?;
            assert_eq!(
                line.trim_end(),
                format!("{method} /edge/v1/{path} HTTP/1.1")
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
            if path == COLLECTION {
                assert_eq!(
                    serde_json::from_slice::<Value>(&body)?,
                    json!({
                        "displayName":"Image batch",
                        "model":"publishers/google/models/gemini-3.1-flash-image",
                        "inputConfig":{"instancesFormat":"jsonl","gcsSource":{"uris":["gs://input-bucket/batch/input.jsonl"]}},
                        "outputConfig":{"predictionsFormat":"jsonl","gcsDestination":{"outputUriPrefix":"gs://output-bucket/batch/"}}
                    })
                );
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
    fixture.await??;
    Ok(())
}
