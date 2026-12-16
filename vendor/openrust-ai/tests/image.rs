use std::{error::Error, fs, time::Duration};

use openrust::{
    filesystem::Storage,
    foundation::configuration::Routing,
    http::{HttpError, Response, StatusCode},
    support::{Str, facades::Route},
    testing::TestApp,
};
use openrust_ai::{AiError, Image, ImageAttachment, ImageFormat};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::TcpListener,
    time::timeout,
};

const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAIAAAABCAIAAAB7QOjdAAAAD0lEQVR4nGPg2S9/4D8DAAjEAqoqtepMAAAAAElFTkSuQmCC";

#[tokio::test]
async fn gemini_interactions_images_require_a_successful_terminal_response()
-> Result<(), Box<dyn Error + Send + Sync>> {
    let upstream = TcpListener::bind("127.0.0.1:0").await?;
    let address = upstream.local_addr()?;
    let fixture = tokio::spawn(async move {
        for state in ["completed", "requires_action", "failed"] {
            let (socket, _) = timeout(Duration::from_secs(5), upstream.accept()).await??;
            let mut socket = BufReader::new(socket);
            let mut line = String::new();
            socket.read_line(&mut line).await?;
            assert_eq!(line.trim_end(), "POST /v1beta/interactions HTTP/1.1");
            let mut headers = http::HeaderMap::new();
            loop {
                line.clear();
                assert_ne!(socket.read_line(&mut line).await?, 0);
                if line == "\r\n" {
                    break;
                }
                let (name, value) = line.split_once(':').unwrap();
                headers.insert(
                    http::HeaderName::from_bytes(name.as_bytes())?,
                    value.trim().parse()?,
                );
            }
            assert_eq!(headers["x-goog-api-key"], "gemini-fixture");
            let mut payload = vec![0; headers["content-length"].to_str()?.parse()?];
            socket.read_exact(&mut payload).await?;
            assert_eq!(
                serde_json::from_slice::<Value>(&payload)?,
                json!({
                    "model":"fixture-image","store":false,
                    "input":[{"type":"text","text":"Draw a pear"}],
                    "response_format":{"type":"image","image_size":"2K","aspect_ratio":"16:9"}
                })
            );
            let response = json!({
                "status":state,"model":"resolved-image",
                "steps":[{"type":"model_output","content":[{"type":"image","data":PNG,"mime_type":"image/png"}]}],
                "usage":{"total_input_tokens":10,"total_output_tokens":12,"total_thought_tokens":3,
                    "output_tokens_by_modality":[{"modality":"image","tokens":12}]}
            }).to_string();
            socket.get_mut().write_all(format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response}",
                response.len()
            ).as_bytes()).await?;
        }
        Ok::<_, Box<dyn Error + Send + Sync>>(())
    });
    let mut app = TestApp::create(|builder| {
        builder
            .with_providers(openrust_ai::package_providers())
            .with_config(|_, _| {
                Ok([("app".into(), json!({"locale":"en","fallback_locale":"en"}))].into())
            })
            .with_route_files(Routing::default().web(|| {
                Route::get("/gemini-interactions-image", || async {
                    let request = || {
                        Image::of("Draw a pear")
                            .unwrap()
                            .size("16:9")
                            .quality("medium")
                    };
                    let response = request().generate().await.unwrap();
                    assert_eq!(response.model, "resolved-image");
                    assert_eq!(response.usage.tokens.prompt_tokens, Some(10));
                    assert_eq!(response.usage.tokens.completion_tokens, Some(15));
                    assert_eq!(response.usage.image_output_tokens, Some(12));
                    assert_eq!(
                        response.first_image().unwrap().content(),
                        Str::from_base64(PNG).unwrap()
                    );
                    for _ in 0..2 {
                        assert!(matches!(
                            request().generate().await,
                            Err(AiError::InvalidResponse)
                        ));
                    }
                    "verified"
                })?;
                Ok(())
            }))
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_IMAGE_PROVIDER=gemini\nGEMINI_IMAGE_MODEL=fixture-image\nGEMINI_URL=http://{address}/v1beta\nGEMINI_API_KEY=gemini-fixture\n"
        ),
    )?;
    app.get("/gemini-interactions-image").await?.assert_ok();
    fixture.await??;
    Ok(())
}

#[tokio::test]
async fn sdk_image_generation_edits_and_storage_use_the_public_entry_points()
-> Result<(), Box<dyn Error + Send + Sync>> {
    image_generation_edits_and_storage("openai").await
}

#[tokio::test]
async fn azure_images_use_the_configured_deployment_and_v1_path()
-> Result<(), Box<dyn Error + Send + Sync>> {
    image_generation_edits_and_storage("azure").await
}

#[tokio::test]
async fn openrouter_images_send_inline_references() -> Result<(), Box<dyn Error + Send + Sync>> {
    image_generation_edits_and_storage("openrouter").await
}

async fn image_generation_edits_and_storage(
    provider_name: &'static str,
) -> Result<(), Box<dyn Error + Send + Sync>> {
    let upstream = TcpListener::bind("127.0.0.1:0").await?;
    let address = upstream.local_addr()?;
    let azure = provider_name == "azure";
    let openrouter = provider_name == "openrouter";
    let version_path = if azure { "/openai/v1" } else { "/v1" };
    let provider = tokio::spawn(async move {
        for (path, valid) in [
            ("generations", true),
            ("edits", true),
            ("generations", false),
        ] {
            let (socket, _) = timeout(Duration::from_secs(5), upstream.accept())
                .await
                .unwrap()
                .unwrap();
            let mut socket = BufReader::new(socket);
            let mut line = String::new();
            socket.read_line(&mut line).await.unwrap();
            let expected_path = if openrouter {
                "/api/v1/images".to_owned()
            } else {
                format!("{version_path}/images/{path}")
            };
            assert_eq!(line.trim_end(), format!("POST {expected_path} HTTP/1.1"));
            let mut size = 0;
            let mut kind = String::new();
            let mut authorized = false;
            loop {
                line.clear();
                assert_ne!(socket.read_line(&mut line).await.unwrap(), 0);
                if line == "\r\n" {
                    break;
                }
                let (key, value) = line.split_once(':').unwrap();
                let value = value.trim();
                match key.to_ascii_lowercase().as_str() {
                    "content-length" => size = value.parse().unwrap(),
                    "authorization" if !azure => authorized = value == "Bearer image-fixture",
                    "api-key" if azure => authorized = value == "image-fixture",
                    "authorization" => panic!("Azure 请求应使用 api-key"),
                    "content-type" => kind = value.into(),
                    _ => (),
                }
            }
            assert!(authorized);
            let mut payload = vec![0; size];
            socket.read_exact(&mut payload).await.unwrap();
            if openrouter {
                assert_eq!(kind, "application/json");
                let body: Value = serde_json::from_slice(&payload).unwrap();
                if path == "edits" {
                    let reference = json!({"type":"image_url","image_url":{"url":format!("data:image/png;base64,{PNG}")}});
                    assert_eq!(
                        body,
                        json!({"model":"image-override","prompt":"Edit the pear",
                        "aspect_ratio":"3:2","input_references":[reference.clone(),reference]})
                    );
                } else if valid {
                    assert_eq!(
                        body,
                        json!({"model":"image-default","prompt":"Sketch a pear",
                        "aspect_ratio":"2:3","quality":"high"})
                    );
                }
            } else if path == "generations" {
                let body: Value = serde_json::from_slice(&payload).unwrap();
                assert_eq!(kind, "application/json");
                if valid {
                    assert_eq!(
                        body,
                        json!({
                            "model":"image-default","prompt":"Sketch a pear","quality":"high","size":"1024x1536",
                        })
                    );
                }
            } else {
                assert!(kind.starts_with("multipart/form-data; boundary="));
                let body = String::from_utf8_lossy(&payload);
                assert_eq!(body.matches("name=\"image[]\"").count(), 2);
                for expected in [
                    "image/png",
                    "reference-0.png",
                    "reference-1.png",
                    "image-override",
                    "1536x1024",
                    "Edit the pear",
                ] {
                    assert!(body.contains(expected), "{expected}");
                }
                let png = Str::from_base64(PNG).unwrap();
                assert_eq!(
                    payload
                        .windows(png.len())
                        .filter(|window| *window == png)
                        .count(),
                    2
                );
            }
            let output=json!({
                "data":[{"b64_json":if valid {PNG} else {"%%%"},"revised_prompt":"A simple pear"}],
                "model":"image-response","usage":{"input_tokens":20,"output_tokens":15,
                "input_tokens_details":{"image_tokens":12},"output_tokens_details":{"image_tokens":13}},
            }).to_string();
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                output.len()
            );
            socket.get_mut().write_all(head.as_bytes()).await.unwrap();
            socket.get_mut().write_all(output.as_bytes()).await.unwrap();
        }
    });
    let mut app = TestApp::create(|builder| {
        builder
            .with_providers(openrust_ai::package_providers())
            .with_config(|base, _| {
                Ok([
                    (
                        "app".into(),
                        serde_json::json!({"locale":"en","fallback_locale":"en"}),
                    ),
                    (
                        "filesystems".into(),
                        json!({"default":"local","disks":{
                            "local":{"driver":"local","root":base.join("private"),"throw":true},
                        }}),
                    ),
                ]
                .into())
            })
            .with_route_files(Routing::default().web(|| {
                Route::get("/images", || async {
                    assert!(matches!(Image::of("   "), Err(AiError::InvalidPrompt)));
                    assert!(matches!(
                        ImageAttachment::from_bytes(b"text".to_vec()),
                        Err(AiError::InvalidImage)
                    ));
                    let response = Image::of("Sketch a pear")
                        .unwrap()
                        .portrait()
                        .quality("high")
                        .generate()
                        .await
                        .unwrap();
                    assert_eq!(response.model, "image-response");
                    assert_eq!(response.usage.tokens.prompt_tokens, Some(20));
                    assert_eq!(response.usage.image_input_tokens, Some(12));
                    assert_eq!(response.usage.image_output_tokens, Some(13));
                    let image = response.first_image().unwrap();
                    assert_eq!(image.revised_prompt.as_deref(), Some("A simple pear"));
                    assert_eq!(image.format(), ImageFormat::Png);
                    let decoder = openrust::image::ImageManager::new(Default::default());
                    let image_size = decoder
                        .from_bytes(image.content().to_vec())
                        .dimensions()
                        .await
                        .unwrap();
                    assert_eq!(image_size, (2, 1));
                    assert_eq!(image.data_url(), format!("data:image/png;base64,{PNG}"));
                    let path = response
                        .store_as("generated", "pear.png", None)
                        .await
                        .unwrap();
                    assert_eq!(Storage::get(&path).await.unwrap().unwrap(), image.content());
                    assert!(
                        response
                            .store_as("generated", "../escape.png", None)
                            .await
                            .is_err()
                    );
                    let first = ImageAttachment::from_storage(&path, None).await.unwrap();
                    let second =
                        ImageAttachment::from_bytes(Str::from_base64(PNG).unwrap()).unwrap();
                    let response = Image::of("Edit the pear")
                        .unwrap()
                        .landscape()
                        .attachments([first, second])
                        .generate_with(None, Some("image-override"))
                        .await
                        .unwrap();
                    assert_eq!(response.first_image().unwrap().content(), image.content());
                    assert!(matches!(
                        Image::of("Invalid upstream bytes")
                            .unwrap()
                            .generate()
                            .await,
                        Err(AiError::InvalidResponse)
                    ));
                    Ok::<_, HttpError>(Response::empty(StatusCode::OK))
                })?;
                Ok(())
            }))
    })?;
    fs::write(
        app.root().join(".env.testing"),
        if azure {
            format!(
                "AI_IMAGE_PROVIDER=azure\nAZURE_OPENAI_IMAGE_DEPLOYMENT=image-default\nAZURE_OPENAI_DEPLOYMENT=text-deployment\nAZURE_OPENAI_URL=http://{address}\nAZURE_OPENAI_API_KEY=image-fixture\n"
            )
        } else if openrouter {
            format!(
                "AI_IMAGE_PROVIDER=openrouter\nOPENROUTER_IMAGE_MODEL=image-default\nOPENROUTER_URL=http://{address}/api/v1\nOPENROUTER_API_KEY=image-fixture\n"
            )
        } else {
            format!(
                "AI_IMAGE_PROVIDER=openai\nOPENAI_IMAGE_MODEL=image-default\nOPENAI_URL=http://{address}/v1\nOPENAI_API_KEY=image-fixture\n"
            )
        },
    )?;
    assert_eq!(app.get("/images").await?.status(), StatusCode::OK);
    provider.await?;
    Ok(())
}
