mod support;

use std::{error::Error, fs, sync::Arc, time::Duration};

use openrust::{
    filesystem::Storage,
    foundation::configuration::Routing,
    http::{HttpError, HttpFuture, Response, StatusCode, UploadedFile},
    json_schema::{JsonSchemaTypeFactory, types::ObjectType},
    support::facades::Route,
    testing::TestApp,
};
use openrust_ai::{
    Agent, AgentResponse, Ai, AiError, AiResult, Audio, AudioFormat, AudioPrompt, AudioProvider,
    AudioResponse, PromptOptions, StreamEvent, StreamEventData, StreamableAgentResponse,
    TextPrompt, TextProvider, ToAudio, Transcription, TranscriptionAudio, TranscriptionPrompt,
    TranscriptionProvider, TranscriptionResponse, TranscriptionUsage, Usage, agent,
};
use openrust_ai::{
    AgentPrompt, FinishReason, ModelCatalog, ModelInfo, StepEvent, StepEventStream, StepResponse,
    StepTextGateway, Tool, ToolCall, ToolDefinition, ToolRequest, ToolStep,
};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::TcpListener,
    time::timeout,
};

fn wav() -> Vec<u8> {
    let mut wav = b"RIFF\x28\x00\x00\x00WAVEfmt \x10\x00\x00\x00\x01\x00\x01\x00".to_vec();
    wav.extend(b"\x80\x3e\x00\x00\x00\x7d\x00\x00\x02\x00\x10\x00data\x04\x00\x00\x00");
    wav.extend([0, 0, 5, 0]);
    wav
}

struct CustomMediaProvider;

struct Notice;

impl Tool for Notice {
    fn name(&self) -> &str {
        "notice"
    }

    fn description(&self) -> &str {
        "读取通知"
    }

    fn schema(&self, schema: JsonSchemaTypeFactory) -> ObjectType {
        schema.object([("section", schema.string().required(true).into())])
    }

    fn handle<'a>(&'a self, request: ToolRequest<'a>) -> HttpFuture<'a, AiResult<String>> {
        Box::pin(async move {
            assert_eq!(
                request.get("section").and_then(Value::as_str),
                Some("hours")
            );
            Ok("九点开放".into())
        })
    }
}

impl StepTextGateway for CustomMediaProvider {
    fn generate_text_step<'a>(
        &'a self,
        prompt: &'a AgentPrompt<'a>,
        tools: &'a [ToolDefinition],
        history: &'a [ToolStep],
    ) -> HttpFuture<'a, AiResult<StepResponse>> {
        Box::pin(async move {
            assert_eq!(prompt.text.model, "custom-text");
            assert_eq!(tools.len(), 1);
            assert_eq!(tools[0].name, "notice");
            let (text, tool_calls, finish_reason) = if history.is_empty() {
                let call = ToolCall {
                    id: "notice-call".into(),
                    name: "notice".into(),
                    arguments: [("section".into(), json!("hours"))].into_iter().collect(),
                    result_id: None,
                };
                (None, vec![call], FinishReason::ToolCalls)
            } else {
                assert_eq!(history.len(), 1);
                assert_eq!(history[0].results.len(), 1);
                let result = &history[0].results[0];
                assert_eq!(result.id, "notice-call");
                assert_eq!(result.text(), "九点开放");
                (Some(result.result.clone()), Vec::new(), FinishReason::Stop)
            };
            Ok(StepResponse {
                model: Some("notice-revision".into()),
                text,
                finish_reason,
                reasoning: String::new(),
                usage: Usage {
                    prompt_tokens: Some(3),
                    completion_tokens: Some(2),
                    ..Default::default()
                },
                citations: Vec::new(),
                tool_calls,
                provider_content: None,
            })
        })
    }

    fn stream_text_step<'a>(
        &'a self,
        prompt: &'a AgentPrompt<'a>,
        tools: &'a [ToolDefinition],
        history: &'a [ToolStep],
    ) -> HttpFuture<'a, AiResult<StepEventStream>> {
        Box::pin(async move {
            let response = self.generate_text_step(prompt, tools, history).await?;
            let delta = response.text.clone().map(StepEvent::TextDelta);
            let end = StepEvent::Finished {
                reason: if history.is_empty() {
                    "tool_calls"
                } else {
                    "stop"
                }
                .into(),
                response: Box::new(response),
            };
            let events = delta.into_iter().chain([end]).map(Ok);
            Ok(Box::pin(futures_util::stream::iter(events)) as StepEventStream)
        })
    }
}

impl TextProvider for CustomMediaProvider {
    fn name(&self) -> &str {
        "custom-media"
    }

    fn default_text_model(&self) -> AiResult<&str> {
        Ok("custom-text")
    }

    fn models(&self) -> HttpFuture<'_, ModelCatalog> {
        Box::pin(async {
            ModelCatalog {
                models: vec![ModelInfo {
                    id: "custom-text".into(),
                    name: Some("通知".into()),
                    input_modalities: Some(vec!["text".into()]),
                    output_modalities: Some(vec!["text".into()]),
                    configured: false,
                    discovered: true,
                }],
                discovery_error: None,
            }
        })
    }

    fn generate_text<'a>(
        &'a self,
        prompt: TextPrompt<'a>,
    ) -> HttpFuture<'a, AiResult<AgentResponse>> {
        Box::pin(async move {
            Ok(AgentResponse::new(
                format!("{}: {}", prompt.instructions, prompt.prompt),
                Usage::default(),
                TextProvider::name(self),
                prompt.model,
            ))
        })
    }

    fn stream_text<'a>(
        &'a self,
        prompt: TextPrompt<'a>,
    ) -> HttpFuture<'a, AiResult<StreamableAgentResponse>> {
        Box::pin(async move {
            let events = [
                StreamEventData::StreamStart {
                    provider: TextProvider::name(self).into(),
                    model: prompt.model.into(),
                },
                StreamEventData::TextStart {
                    message_id: "notice".into(),
                },
                StreamEventData::TextDelta {
                    message_id: "notice".into(),
                    delta: prompt.prompt.into(),
                },
                StreamEventData::TextEnd {
                    message_id: "notice".into(),
                },
                StreamEventData::StreamEnd {
                    reason: "stop".into(),
                    usage: Usage {
                        prompt_tokens: Some(3),
                        completion_tokens: Some(2),
                        ..Default::default()
                    },
                },
            ];
            let events = events.into_iter().enumerate().map(|(index, data)| {
                Ok(StreamEvent {
                    id: format!("notice-{index}"),
                    invocation_id: "custom-invocation".into(),
                    timestamp: 0,
                    data,
                })
            });
            Ok(StreamableAgentResponse::from_events(Box::pin(
                futures_util::stream::iter(events),
            )))
        })
    }

    fn audio_provider(&self) -> Option<Arc<dyn AudioProvider>> {
        Some(Arc::new(Self))
    }

    fn step_text_gateway(&self) -> Option<&dyn StepTextGateway> {
        Some(self)
    }

    fn transcription_provider(&self) -> Option<Arc<dyn TranscriptionProvider>> {
        Some(Arc::new(Self))
    }
}

impl AudioProvider for CustomMediaProvider {
    fn name(&self) -> &str {
        "custom-media"
    }

    fn default_audio_model(&self) -> AiResult<&str> {
        Ok("custom-speech")
    }

    fn default_audio_format(&self) -> AudioFormat {
        AudioFormat::Wav
    }

    fn generate_audio<'a>(
        &'a self,
        prompt: AudioPrompt<'a>,
    ) -> HttpFuture<'a, AiResult<AudioResponse>> {
        Box::pin(async move {
            assert_eq!(prompt.text, "Read the notice");
            assert_eq!(prompt.format, AudioFormat::Wav);
            AudioResponse::from_bytes(
                wav(),
                prompt.format,
                AudioProvider::name(self),
                prompt.model,
            )
        })
    }
}

impl TranscriptionProvider for CustomMediaProvider {
    fn name(&self) -> &str {
        "custom-media"
    }

    fn default_transcription_model(&self) -> AiResult<&str> {
        Ok("custom-transcription")
    }

    fn generate_transcription<'a>(
        &'a self,
        prompt: TranscriptionPrompt<'a>,
    ) -> HttpFuture<'a, AiResult<TranscriptionResponse>> {
        Box::pin(async move {
            assert_eq!(prompt.audio.content(), wav());
            assert!(prompt.diarize);
            Ok(TranscriptionResponse {
                text: "Read the notice".into(),
                segments: Vec::new(),
                language: prompt.language.map(str::to_owned),
                usage: TranscriptionUsage {
                    seconds: Some(0.1),
                    ..Default::default()
                },
                provider: TranscriptionProvider::name(self).into(),
                model: prompt.model.into(),
            })
        })
    }
}

#[tokio::test]
async fn custom_provider_uses_sdk_generation_entry_points()
-> Result<(), Box<dyn Error + Send + Sync>> {
    let mut app = TestApp::create(|builder| {
        builder
            .with_providers(openrust_ai::package_providers())
            .with_config(|_, _| {
                Ok([
                    ("app".into(), json!({"locale":"en","fallback_locale":"en"})),
                    (
                        "ai".into(),
                        json!({
                            "default_for_audio":"custom-media",
                            "default_for_transcription":"custom-media",
                            "providers":{"custom-media":{"driver":"custom-media"}}
                        }),
                    ),
                ]
                .into())
            })
            .with_route_files(Routing::default().web(|| {
                Route::get("/custom-text-stream", || async {
                    Ai::manager()
                        .unwrap()
                        .extend("custom-media", |_| Ok(Arc::new(CustomMediaProvider)));
                    agent("通知")
                        .stream_with(
                            "请阅读",
                            PromptOptions {
                                provider: Some("custom-media"),
                                ..Default::default()
                            },
                        )
                        .await
                        .unwrap()
                        .then(|completed| {
                            assert_eq!(completed.response.text, "请阅读");
                            assert_eq!(completed.response.meta().model, "custom-text");
                            assert_eq!(completed.response.usage.completion_tokens, Some(2));
                        })
                        .to_response()
                })?;
                Route::get("/custom-tool-stream", || async {
                    agent("通知")
                        .with_tools(vec![Arc::new(Notice)])
                        .stream_with(
                            "何时开放",
                            PromptOptions {
                                provider: Some("custom-media"),
                                ..Default::default()
                            },
                        )
                        .await
                        .unwrap()
                        .then(|completed| {
                            let reply = &completed.response;
                            assert_eq!(reply.text, "九点开放");
                            assert_eq!(reply.model, "notice-revision");
                            assert_eq!(reply.steps.len(), 2);
                            assert_eq!(reply.usage.prompt_tokens, Some(6));
                            assert_eq!(reply.usage.completion_tokens, Some(4));
                        })
                        .to_response()
                })?;
                Route::get("/custom-media", || async {
                    let manager = Ai::manager().unwrap();
                    manager.extend("custom-media", |_| Ok(Arc::new(CustomMediaProvider)));
                    let options = PromptOptions {
                        provider: Some("custom-media"),
                        ..Default::default()
                    };
                    let text = agent("通知").prompt_with("请阅读", options).await.unwrap();
                    assert_eq!(text.text, "通知: 请阅读");
                    assert_eq!(text.meta().provider, "custom-media");
                    assert_eq!(text.meta().model, "custom-text");
                    let catalog = Ai::models(Some("custom-media")).await.unwrap();
                    assert!(catalog.discovery_error.is_none());
                    assert_eq!(catalog.models.len(), 1);
                    let model = &catalog.models[0];
                    assert_eq!(model.id, text.meta().model);
                    assert_eq!(model.name.as_deref(), Some("通知"));
                    assert_eq!(model.input_modalities, Some(vec!["text".into()]));
                    assert_eq!(model.output_modalities, Some(vec!["text".into()]));
                    assert!(model.discovered && !model.configured);
                    let reply = agent("通知")
                        .with_tools(vec![Arc::new(Notice)])
                        .prompt_with("何时开放", options)
                        .await
                        .unwrap();
                    assert_eq!(reply.text, "九点开放");
                    assert_eq!(reply.model, "notice-revision");
                    assert_eq!(reply.steps.len(), 2);
                    assert_eq!(reply.usage.prompt_tokens, Some(6));
                    assert_eq!(reply.usage.completion_tokens, Some(4));
                    let audio = Audio::of("Read the notice")
                        .unwrap()
                        .generate()
                        .await
                        .unwrap();
                    assert_eq!(audio.provider, "custom-media");
                    assert_eq!(audio.model, "custom-speech");
                    let result = Transcription::of(TranscriptionAudio::try_from(&audio).unwrap())
                        .language("en")
                        .diarize(true)
                        .generate()
                        .await
                        .unwrap();
                    assert_eq!(result.provider, "custom-media");
                    assert_eq!(result.model, "custom-transcription");
                    assert_eq!(result.text, "Read the notice");
                    assert_eq!(result.language.as_deref(), Some("en"));
                    assert_eq!(result.usage.seconds, Some(0.1));
                    Ok::<_, HttpError>(Response::empty(StatusCode::OK))
                })?;
                Ok(())
            }))
    })?;
    app.get("/custom-media").await?.assert_ok();
    let response = app.get("/custom-text-stream").await?;
    response.assert_ok();
    let body = std::str::from_utf8(response.streamed_content())?;
    let frames: Vec<Value> = body
        .lines()
        .filter_map(|line| line.strip_prefix("data: "))
        .filter(|line| *line != "[DONE]")
        .map(serde_json::from_str)
        .collect::<Result<_, _>>()?;
    assert_eq!(frames[2]["delta"], "请阅读");
    assert_eq!(frames[4]["usage"]["prompt_tokens"], 3);
    assert!(body.ends_with("data: [DONE]\n\n"));
    let response = app.get("/custom-tool-stream").await?;
    response.assert_ok();
    let body = std::str::from_utf8(response.streamed_content())?;
    let frames: Vec<Value> = body
        .lines()
        .filter_map(|line| line.strip_prefix("data: "))
        .filter(|line| *line != "[DONE]")
        .map(serde_json::from_str)
        .collect::<Result<_, _>>()?;
    let tool_frames: Vec<_> = frames
        .iter()
        .filter(|frame| matches!(frame["type"].as_str(), Some("tool_call" | "tool_result")))
        .collect();
    assert_eq!(tool_frames.len(), 2);
    assert_eq!(tool_frames[0]["call"]["id"], "notice-call");
    assert_eq!(tool_frames[1]["result"]["id"], "notice-call");
    assert_eq!(tool_frames[1]["result"]["result"], "九点开放");
    let step_usage: Vec<_> = frames
        .iter()
        .filter(|frame| frame["type"] == "stream_end")
        .map(|frame| {
            (
                frame["usage"]["prompt_tokens"].as_u64(),
                frame["usage"]["completion_tokens"].as_u64(),
            )
        })
        .collect();
    assert_eq!(step_usage, [(Some(3), Some(2)); 2]);
    assert!(body.ends_with("data: [DONE]\n\n"));
    Ok(())
}

#[tokio::test]
async fn speech_and_transcription_use_binary_audio_and_report_usage()
-> Result<(), Box<dyn Error + Send + Sync>> {
    let upstream = TcpListener::bind("127.0.0.1:0").await?;
    let address = upstream.local_addr()?;
    let fixture = tokio::spawn(async move {
        for phase in [
            "speech",
            "text",
            "diarize",
            "invalid",
            "xai",
            "xai-speech",
            "openrouter-speech",
            "openrouter-transcription",
        ] {
            let (socket, _) = timeout(Duration::from_secs(5), upstream.accept())
                .await
                .unwrap()
                .unwrap();
            let mut socket = BufReader::new(socket);
            let mut line = String::new();
            socket.read_line(&mut line).await.unwrap();
            let path = match phase {
                "speech" => "/v1/audio/speech",
                "xai" => "/v1/stt",
                "xai-speech" => "/v1/tts",
                "openrouter-speech" => "/router/api/v1/audio/speech",
                "openrouter-transcription" => "/router/api/v1/audio/transcriptions",
                _ => "/v1/audio/transcriptions",
            };
            assert_eq!(line.trim_end(), format!("POST {path} HTTP/1.1"));
            let mut size = 0;
            let mut content_type = String::new();
            let mut authorized = false;
            loop {
                line.clear();
                assert_ne!(socket.read_line(&mut line).await.unwrap(), 0);
                if line == "\r\n" {
                    break;
                }
                let (key, value) = line.split_once(':').unwrap();
                match key.to_ascii_lowercase().as_str() {
                    "content-length" => size = value.trim().parse().unwrap(),
                    "content-type" => content_type = value.trim().into(),
                    "authorization" => authorized = value.trim() == "Bearer audio-fixture",
                    _ => (),
                }
            }
            assert!(authorized);
            let mut payload = vec![0; size];
            socket.read_exact(&mut payload).await.unwrap();
            let (kind, body) = if phase == "speech" {
                let body: Value = serde_json::from_slice(&payload).unwrap();
                assert_eq!(content_type, "application/json");
                assert_eq!(
                    body,
                    json!({"model":"tts-default","input":"Read the notice","voice":"nova","response_format":"wav","instructions":"Speak clearly"})
                );
                ("audio/wav", wav())
            } else if phase == "openrouter-speech" {
                assert_eq!(content_type, "application/json");
                let body: Value = serde_json::from_slice(&payload).unwrap();
                assert_eq!(
                    body,
                    json!({
                        "model":"openai/gpt-4o-mini-tts","input":"Read the notice","voice":"alloy","response_format":"wav"
                    })
                );
                ("audio/wav", wav())
            } else if phase == "xai-speech" {
                let body: Value = serde_json::from_slice(&payload).unwrap();
                assert_eq!(content_type, "application/json");
                assert_eq!(
                    body,
                    json!({
                        "text": "听见", "voice_id": "rex", "language": "auto",
                        "output_format": {"codec": "wav"}
                    })
                );
                ("audio/wav", wav())
            } else {
                assert!(content_type.starts_with("multipart/form-data; boundary="));
                let original = wav();
                assert!(payload.windows(original.len()).any(|part| part == original));
                let body = String::from_utf8_lossy(&payload);
                assert!(body.contains("name=\"file\"; filename=\"audio.wav\""));
                assert!(body.contains("Content-Type: audio/wav"));
                let response = if phase == "text" {
                    assert!(body.contains("\r\n\r\nen\r\n"));
                    assert!(body.contains("\r\n\r\ntranscript-default\r\n"));
                    assert!(body.contains("\r\n\r\njson\r\n"));
                    json!({"text":"Read the notice","usage":{"input_tokens":12,"output_tokens":3,"input_token_details":{"audio_tokens":11}}})
                } else if phase == "diarize" {
                    assert!(body.contains("\r\n\r\ndiarized_json\r\n"));
                    assert!(body.contains("\r\n\r\nauto\r\n"));
                    assert!(body.contains("\r\n\r\ndiarize-model\r\n"));
                    json!({"text":"Voice A: Read","segments":[{"start":0.0,"end":1.2,"text":"Read","speaker":"A"}],"usage":{"type":"duration","seconds":1.2}})
                } else if phase == "openrouter-transcription" {
                    assert!(body.contains("\r\n\r\nopenai/whisper-1\r\n"));
                    assert!(body.contains("\r\n\r\nen\r\n"));
                    assert!(body.contains("\r\n\r\njson\r\n"));
                    json!({"text":"Read the notice","usage":{"seconds":1.2,"input_tokens":12,"output_tokens":3}})
                } else if phase == "xai" {
                    assert!(!body.contains("name=\"response_format\""));
                    assert!(body.contains("\r\n\r\ngrok-voice-transcribe-2.0\r\n"));
                    let diarize = body.find("\r\n\r\ntrue\r\n").unwrap();
                    let file = body.find("name=\"file\"").unwrap();
                    assert!(diarize < file);
                    json!({"text":"Read","language":"en","duration":1.2,"words":[{"start":0.0,"end":1.0,"text":"Read","speaker":0}]})
                } else {
                    json!({"text":"invalid","segments":[{"start":2.0,"end":1.0,"text":"reversed"}]})
                };
                ("application/json", serde_json::to_vec(&response).unwrap())
            };
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            socket.get_mut().write_all(head.as_bytes()).await.unwrap();
            socket.get_mut().write_all(&body).await.unwrap();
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
                Route::get("/audio", || async {
                    assert!(matches!(Audio::of(" "), Err(AiError::InvalidPrompt)));
                    assert!(matches!(
                        Transcription::from_bytes(b"not audio".to_vec()),
                        Err(AiError::InvalidAudio)
                    ));
                    let reply = "Read the notice"
                        .to_audio()
                        .unwrap()
                        .female()
                        .format(AudioFormat::Wav)
                        .instructions("Speak clearly")
                        .generate()
                        .await
                        .unwrap();
                    assert_eq!(reply.content(), wav());
                    assert_eq!(reply.mime_type(), "audio/wav");
                    assert_eq!(reply.model, "tts-default");
                    assert_eq!(
                        TranscriptionAudio::try_from(&reply).unwrap().mime_type(),
                        "audio/wav"
                    );
                    let path = reply.store_as("audio", "notice.wav", None).await.unwrap();
                    assert_eq!(Storage::get(&path).await.unwrap().unwrap(), wav());
                    let transcript = Transcription::from_storage(&path, None)
                        .await
                        .unwrap()
                        .language("en")
                        .generate()
                        .await
                        .unwrap();
                    assert_eq!(transcript.text, "Read the notice");
                    assert_eq!(transcript.usage.audio_input_tokens, Some(11));
                    assert!(transcript.segments.is_empty());
                    let file = UploadedFile::from_bytes(
                        "fake.txt".into(),
                        Some("text/plain".into()),
                        wav().into(),
                    );
                    let transcript = Transcription::from_upload(&file)
                        .unwrap()
                        .diarize(true)
                        .generate_with(Some("openai"), Some("diarize-model"))
                        .await
                        .unwrap();
                    assert_eq!(transcript.segments[0].speaker.as_deref(), Some("A"));
                    assert_eq!(transcript.usage.seconds, Some(1.2));
                    assert!(matches!(
                        Transcription::from_path(Storage::disk(None).unwrap().path(&path).unwrap())
                            .await
                            .unwrap()
                            .generate()
                            .await,
                        Err(AiError::InvalidResponse)
                    ));
                    let transcript = Transcription::from_upload(&file)
                        .unwrap()
                        .diarize(true)
                        .generate_with(Some("xai"), None)
                        .await
                        .unwrap();
                    assert_eq!(transcript.text, "Read");
                    assert_eq!(transcript.language.as_deref(), Some("en"));
                    assert_eq!(transcript.segments[0].speaker.as_deref(), Some("0"));
                    assert_eq!(transcript.usage.seconds, Some(1.2));
                    let speech = Audio::of("听见")
                        .unwrap()
                        .male()
                        .format(AudioFormat::Wav)
                        .generate_with(Some("xai"), None)
                        .await
                        .unwrap();
                    assert_eq!(speech.content(), wav());
                    assert_eq!(speech.model, "tts");
                    let speech = Audio::of("Read the notice")
                        .unwrap()
                        .format(AudioFormat::Wav)
                        .generate_with(Some("openrouter"), None)
                        .await
                        .unwrap();
                    assert_eq!(speech.provider, "openrouter");
                    assert_eq!(speech.content(), wav());
                    assert_eq!(speech.mime_type(), "audio/wav");
                    let rejected = Transcription::from_upload(&file)
                        .unwrap()
                        .diarize(true)
                        .generate_with(Some("openrouter"), None)
                        .await;
                    assert!(matches!(
                        rejected,
                        Err(AiError::InvalidConfiguration("transcription.diarize"))
                    ));
                    let result = Transcription::from_storage(&path, None)
                        .await
                        .unwrap()
                        .language("en")
                        .generate_with(Some("openrouter"), None)
                        .await
                        .unwrap();
                    assert_eq!(result.text, "Read the notice");
                    assert_eq!(result.provider, "openrouter");
                    assert_eq!(result.model, "openai/whisper-1");
                    assert_eq!(result.usage.seconds, Some(1.2));
                    assert_eq!(result.usage.tokens.prompt_tokens, Some(12));
                    Ok::<_, HttpError>(Response::empty(StatusCode::OK))
                })?;
                Ok(())
            }))
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_AUDIO_PROVIDER=openai\nAI_TRANSCRIPTION_PROVIDER=openai\nOPENAI_AUDIO_MODEL=tts-default\nOPENAI_TRANSCRIPTION_MODEL=transcript-default\nOPENAI_URL=http://{address}/v1\nOPENAI_API_KEY=audio-fixture\nXAI_URL=http://{address}/v1\nXAI_API_KEY=audio-fixture\nXAI_TRANSCRIPTION_MODEL=grok-voice-transcribe-2.0\nOPENROUTER_URL=http://{address}/router/api/v1\nOPENROUTER_API_KEY=audio-fixture\nOPENROUTER_AUDIO_MODEL=openai/gpt-4o-mini-tts\nOPENROUTER_TRANSCRIPTION_MODEL=openai/whisper-1\n"
        ),
    )?;
    assert_eq!(app.get("/audio").await?.status(), StatusCode::OK);
    fixture.await?;
    Ok(())
}

#[tokio::test]
async fn audio_and_transcription_fakes_record_requests_with_no_provider_credentials()
-> Result<(), Box<dyn Error + Send + Sync>> {
    use openrust_ai::{Ai, AudioResponse, AudioVoice};

    let create_app = || {
        TestApp::create(|builder| {
            builder
                .with_providers(openrust_ai::package_providers())
                .with_config(support::config)
                .with_route_files(Routing::default().web(|| {
                    Route::get("/fake-audio", || async {
                        assert!(!Audio::is_faked().unwrap());
                        assert!(!Transcription::is_faked().unwrap());
                        assert!(matches!(
                            Audio::assert_nothing_generated(),
                            Err(AiError::FakeNotInstalled)
                        ));
                        let audio = Audio::fake([AudioResponse::from_bytes(
                            wav(),
                            AudioFormat::Wav,
                            "fixture",
                            "audio-v1",
                        )
                        .unwrap()])
                        .unwrap();
                        audio.prevent_stray_audio(true);
                        Ai::assert_no_audio_generated().unwrap();
                        let speech = Audio::of("Read the notice")
                            .unwrap()
                            .format(AudioFormat::Wav)
                            .female()
                            .instructions("Slowly")
                            .generate_with(Some("isolated"), Some("explicit"))
                            .await
                            .unwrap();
                        assert_eq!(speech.content(), wav());
                        assert_eq!(speech.model, "audio-v1");
                        let error = Audio::of("Unexpected").unwrap().generate().await.err();
                        assert_eq!(error, Some(AiError::FakeExhausted));
                        Audio::assert_not_generated(|request| request.text == "Unexpected")
                            .unwrap();
                        Ai::assert_audio_generated(|request| {
                            request.provider.as_deref() == Some("isolated")
                                && request.model.as_deref() == Some("explicit")
                                && request.voice == AudioVoice::Female
                                && request.instructions.as_deref() == Some("Slowly")
                        })
                        .unwrap();
                        let transcript = Transcription::fake_with(|request| {
                            assert_eq!(request.audio.as_ref(), wav());
                            assert_eq!(request.mime_type, "audio/wav");
                            Ok("Recorded notice".into())
                        })
                        .unwrap();
                        let result =
                            Transcription::of(TranscriptionAudio::try_from(&speech).unwrap())
                                .language("en")
                                .diarize(true)
                                .generate()
                                .await
                                .unwrap();
                        assert_eq!(result.text, "Recorded notice");
                        assert_eq!(result.segments[0].speaker.as_deref(), Some("Speaker 1"));
                        Ai::assert_transcription_generated(|request| request.diarize).unwrap();
                        Transcription::assert_not_generated(|request| {
                            request.language.as_deref() == Some("fr")
                        })
                        .unwrap();
                        assert_eq!(transcript.recorded().len(), 1);
                        Ok::<_, HttpError>(Response::empty(StatusCode::OK))
                    })?;
                    Ok(())
                }))
        })
    };
    let mut first = create_app()?;
    let mut second = create_app()?;
    assert_eq!(first.get("/fake-audio").await?.status(), StatusCode::OK);
    assert_eq!(second.get("/fake-audio").await?.status(), StatusCode::OK);
    Ok(())
}
