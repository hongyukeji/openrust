# AI SDK

`ai` and `ai-gateway` can handle image requests using format and dimension metadata alone. Add `image` for local resizing or `avif` for AVIF encoding and decoding. For Amazon Bedrock, enable `bedrock` (includes `ai`), for example with `cargo run --features ai-gateway,bedrock`. With Bedrock disabled, the SDK skips its driver and default connection configuration. `install:full` includes all these features. Supply credentials only for services you use.

## Support status {#support-status}

The optional `ai` feature provides `Ai`, `AiManager`, `Agent`, and a text fake. Use OpenAI Responses, OpenAI-compatible Chat Completions, Anthropic Messages, or Gemini GenerateContent for text and streaming. Agents can save text conversations in the application database.

The SDK and gateway use the framework’s [HTTP client](../digging-deeper/http-client.md).

## Available entry points {#available-entry-points}

Add `ai` to `[features].default` in your application’s `Cargo.toml` to register the SDK through package discovery. Choose a supported connection and set its credential and model ID. For example, connect to DeepSeek using the compatible driver:

```dotenv
AI_PROVIDER=deepseek
DEEPSEEK_API_KEY=
DEEPSEEK_MODEL=deepseek-flash
```

Set the API key in the application environment. Override the official base URL with `DEEPSEEK_URL` when needed. You can also define named connections in `ai.providers` in `config/ai.rs`. Set the model ID as the connection's `models.text.default` or specify it on an individual call.

```rust
use openrust_ai::{Agent, agent};

let response = agent("Answer briefly.").prompt("How do I request a refund?").await?;
let answer = response.text;
```

Use `AgentResponse::then` to inspect a completed text response in a synchronous callback and keep using the returned response.
`AgentResponse` implements `Display`. Calling `response.to_string()` returns the response text as-is.
Use `StructuredAgentResponse::then` to inspect decoded data and model metadata in a synchronous callback. The method returns the structured response for further use.
Convert a `StructuredAgentResponse` to compact JSON with `to_string()` or string formatting.

To test reasoning summaries, pass `AgentResponse::fake_with_reasoning(reasoning, text).into()` to `Ai::fake_responses::<YourAgent>`. Pass an empty string for a response with only a reasoning summary.

The SDK service provider loads the package defaults. To customize them, run `./artisan vendor:publish --tag=ai-config`, add `mod ai;` to `config/mod.rs`, and add `("ai".to_owned(), ai::load(env)?),` to the configuration map in `load`. Rebuild after editing `config/ai.rs`. In application tests, use `Ai::fake::<YourAgent>(responses)` to replace an agent's responses and assert prompt content and counts.

Run `./artisan ai:models deepseek` to list models, or add `--json` to distinguish discovered and configured entries. Add manual model IDs under the connection’s `models.text.ids`. The listing merges IDs and keeps manual entries when discovery fails. Run `./artisan ai:prompt "Reply briefly" --provider=deepseek --model=deepseek-flash` to test the selected model.

Run `./artisan ai:select-model --save --default` to choose a model and save its connection as the application default. Artisan uses the current default or suggests the only configured connection with credentials. To select a specific connection, supply its name. Use `--model=your-model-id` to enter a model manually and `--no-interaction` to run without prompts. Saving uses the application’s selected environment file. If the configuration is cached, rebuild it after saving.

With DeepSeek Chat Completions in thinking mode, use automatic tool selection. OpenRust keeps the upstream reasoning field with the tool step and sends it back when continuing that call. For strict JSON Schema output on DeepSeek, add a named connection with `driver: "openai"` and `url: "https://api.deepseek.com/v1"` to use the Responses API. It can use the same `DEEPSEEK_API_KEY` environment variable. [DeepSeek thinking mode](https://api-docs.deepseek.com/guides/thinking_mode/) · [DeepSeek Responses API](https://api-docs.deepseek.com/api/create-response/)

AI command help follows the application locale. Run `./artisan help ai:select-model` or `./artisan ai:prompt --help` to see localized descriptions. Override a package description in `lang/vendor/ai/<locale>/console.json` under `commands.<command>.description`, or set a command-specific argument description under `commands.<command>.arguments.<argument>`.

`make:agent`, `make:tool`, and `make:agent-middleware` use the application locale for prompts, generation results, and name validation. Override these messages under `make` in `lang/vendor/ai/<locale>/console.json`. The `:path` placeholder in `created` expands to the generated file path.

Interactive connection and model selection, including validation messages, follow the application locale. Numeric menu choices and the returned model ID stay stable across languages. Override the prompts and validation messages through `lang/vendor/ai/<locale>/console.json` under `select_model`.

Artisan displays connection and provider diagnostics in the application locale. To override a message, use `console` in `lang/vendor/ai/<locale>/errors.json`. Scripts that call `ai:models --json` continue to receive the same discovery data.

Use `agent(instructions).with_messages(history)` to include earlier turns. Build the history in order with `Message::user(text)` and `Message::assistant(text)`. Both `prompt` and `stream` send those turns before the latest prompt. Artisan accepts the same history as a JSON array of `role` and `content` entries in `--messages`.

Use `Message::try_from(value)` to read a message from a JSON object. Supply a `role` of `user`, `assistant`, or `tool_result`, and a `content` string or `null`. The SDK represents `null` content as an empty string.

When calling a `TextProvider` directly, use `AgentPrompt::contains` to check the current prompt text. Use `prompt.revise(text, None)` to change the text and keep the attachments, or pass `Some(attachments)` to replace them. Use `with_attachments` to replace only the attachments. Use `prompt.prepend(text)` or `prompt.append(text)` to add paragraphs to the prompt. Chain the methods and pass `composed.as_prompt()` to the provider.

In an HTTP route, return the default SDK SSE events with `agent(instructions).stream(prompt).await?.to_response()`. Use `into_stream()` to consume the events directly.

A custom `TextProvider::stream_text` implementation can return `StreamableAgentResponse::from_events(events)` with an `AgentEventStream`. Use a consistent invocation ID across events and end a successful stream with `StreamEnd` or `ToolApprovalRequest`.

Call `using_vercel_data_protocol(message_id)` before `to_response()` to return Vercel AI SDK UI text events. Call `using_agent_user_interaction_protocol(thread_id, run_id)` for AG-UI text events. Pass `None` to let the SDK provide IDs. Both formats include the end state and reported token usage. Use `using_protocol` to provide a custom renderer for the same Agent events.

Attach `.catch(|error| { /* record the error */ })` to a `StreamableAgentResponse` before consuming it. Each registered callback runs once when the stream reports an error, in registration order. The consumer still receives the stream error. Handle connection and request startup failures through the result of `stream(...).await`.

Use `stream.each(|event| { inspect(event); true }).await?` to visit events and keep the response for later use. Returning `false` pauses the visit. Later consumption through `each`, `into_stream`, or `to_response` replays the inspected events with their original IDs and reads any remaining events from the same upstream request.

Register `stream.then(callback)` to receive a `StreamedAgentResponse` when consumption completes. It carries the combined text and usage, tool calls and results, and original events. A stream that pauses for approval also includes its saved approval batch. Register a callback after a complete `each` visit to receive the result immediately.
On the completed response, `to_string()` returns the combined text, `has_pending_approvals()` checks whether any tool calls await approval, and `then` runs a synchronous callback and returns the response.

Read `result.response.steps` in the callback for each step’s text, public reasoning, citations, tool calls and results. Each step carries the model, usage, and finish reason reported by the provider. If the provider leaves the model unspecified, the step uses the model from its start event. A step paused for approval includes its tool calls and any reported usage. The response uses the last step’s model and includes reported usage from the paused step.

OpenAI Responses text streams expose web citations as `citation` events in native SSE, `source-url` in Vercel, and `CUSTOM` events named `citation` in AG-UI. Each native citation is associated with its text message. Use `StreamedAgentResponse::citations()` in a completion callback to read the ordered citations and their reported text offsets. Tool continuations keep the citations from every model step in emission order.

Anthropic Messages streams emit web search and web fetch citations through the same native SSE, Vercel, and AG-UI formats. Each model turn emits the first occurrence of a source URL and retains its title. Gemini GenerateContent streams emit the selected candidate’s grounding sources in those formats. Sources repeated across frames are emitted once per model turn.

Buffered OpenAI Responses results expose the connection, model, and URL citations through `response.meta()`. Citations keep the upstream order and each text part’s reported offsets. The method is also available on structured results. Custom text providers can use `AgentResponse::new` to initialize a response and then fill its citations. For buffered tool calls, the top-level metadata belongs to the final model step.

Buffered responses from built-in text drivers expose each model turn through `response.steps`. A step includes its own model, usage, finish reason, public summaries and citations, plus the tool calls and results for that turn. The top-level totals cover the entire invocation.

Buffered Anthropic Messages includes web search and web fetch citations. Buffered Gemini GenerateContent includes web sources from the selected candidate’s grounding metadata. Both preserve the first occurrence of each URL and expose its public title.

For a Responses model that provides public reasoning summaries, set `reasoning.summary` to `auto` in `with_provider_options`. Summary fragments have their own events in native SSE, Vercel, and AG-UI. Use `StreamedAgentResponse::reasoning()` to read the joined summary in a completion callback. Buffered Responses expose the public summary as `response.reasoning`, including structured results. A buffered tool call exposes the final model step’s summary.

The Vercel and AG-UI stream adapters use the application locale for generation failure messages. Override the generic message under `stream` in `lang/vendor/ai/<locale>/errors.json`.

Use `agent(instructions).with_schema(schema).prompt(text)` to request a JSON object. Build the schema with the framework’s `JsonSchema` builder. Read members from `response.structured` or use `response.decode::<YourType>()`. A model must support the connection’s native structured-output format. The structured stream emits the generated JSON as text deltas. To try a schema from Artisan, pass a JSON object schema to `./artisan ai:prompt` with `--schema`. The SDK disables additional properties on objects in the outgoing schema, including nested objects. Mark every property required when your model enforces strict OpenAI schemas.

For a connection needed only during the current request or command, use `Ai::build(config)` with the same fields as a named provider. Use the resulting provider's `name()` in a prompt or look it up with `Ai::text_provider` during that scope. Names reserved by the SDK or configured in the application are unavailable for temporary connections. `Ai::flush_state()` clears the current scope’s temporary connections.

### Provider failover {#provider-failover}

Plain text, structured output, and text streams can try named connections in order. Use `with_providers` on an anonymous agent or implement `Agent::providers` on a custom agent. Each connection can select a model or use its configured model tier.

```rust
use openrust_ai::{Agent, ProviderTarget, agent};

let responder = agent("Answer briefly.").with_providers([
    ProviderTarget::new("openai").with_model("first-model-id"),
    ProviderTarget::new("deepseek"),
]);
let answer = responder.prompt("What can I do next?").await?;
```

A confirmed connection setup failure, rate limit, insufficient credit, or supported overload response can trigger failover. Timeouts, disconnects after transmission, and interrupted streams after a successful HTTP response return an error to avoid replaying a request the upstream may have processed. Listen for `openrust_ai::events::AgentFailedOver` to correlate attempts by invocation ID. Setting `PromptOptions.provider` explicitly selects a single connection. A stream stays with its current connection once it delivers its first event. Tool streams can switch at startup. Tool results and subsequent model turns stay with the selected connection. Buffered tool calls can switch if the first model turn fails. The first successful model turn selects the connection and subsequent errors are returned to the caller. Calls with prompt middleware currently use only the first connection.

For built-in text protocols, the SDK retries the same request once when a rate limit or supported overload response supplies an integer `Retry-After` from 0 to 10 seconds. An exhausted quota or credit response goes directly to failover handling. The retry keeps the original invocation ID and emits a failover event only if the connection changes.

The SDK applies this short retry to Groq Flex HTTP 498. An explicit `x-should-retry: false` suppresses the same-connection retry.

On HTTP 429, a valid `retry-after-ms` takes precedence over `Retry-After`. A delay above 10 seconds skips the same-connection retry. The Mistral driver classifies HTTP 429 codes `3505` and `3801` as model overload.

For Bedrock ConverseStream, a retryable exception in the first upstream event can trigger failover. An exception after text has been delivered preserves that text and returns a classified error.

Anthropic Messages can retry or fail over on HTTP 529 and fail over on credit errors recognized by the SDK. Applications can match `AiError::ProviderOverloaded` or `AiError::ProviderInsufficientCredits` to read the HTTP status. The error omits the upstream body.

### Agent prompt events {#agent-prompt-events}

Buffered prompts dispatch `PromptingAgent` before each provider attempt, followed by `AgentPrompted` with the response or `AgentFailed` with the typed error. Listen through the framework’s Event facade using each event’s `NAME`. Every attempt and any `AgentFailedOver` event share the invocation ID. `event.prompt.as_prompt()` exposes the request resolved for that connection before step middleware.

The SDK dispatches `StreamingAgent` before starting each provider attempt for a stream. A fully consumed stream dispatches `AgentStreamed` with the result, and startup or read errors dispatch `AgentFailed`. Approval pauses carry the saved approval batch. A remembered conversation is saved before the success event, and the event includes its conversation ID. Register listeners before starting the request. A client that stops consuming a stream can leave it without a success event.

For buffered or streaming generation, listen to `StartingStep`, `StepCompleted`, and `StepFailed` to inspect actual model attempts. Step numbers start at zero. The starting event carries the resolved request and the preceding tool results. The request snapshot reflects any changes made by step middleware. The completion event carries the provider’s reported model, usage, and finish reason before the step’s tools run. Middleware that returns a response directly produces no model-step event.

### Connect to a Responses gateway {#responses-gateway}

For a Sub2API connection that exposes OpenAI Responses, use `driver: "openai"` and the gateway's v1 base URL. The SDK uses `/models` for discovery and `/responses` for generation. Set `store: false` to send a request without provider-side storage.

```rust
config["providers"]["sub2api"] = serde_json::json!({
    "driver": "openai",
    "url": env.get_utf8("SUB2API_URL")?.unwrap_or("https://ai.example.com/v1"),
    "key_env": "SUB2API_API_KEY",
    "store": false,
    "models": {"text": {"default": "gpt-6.1-sol"}},
    "headers": {"x-openai-actor-authorization": "local-image-extension"}
});
```

Set the bearer key in `SUB2API_API_KEY`. Add a `headers` object only if your deployment requires extra headers. Names and values must be valid HTTP headers. Authentication and headers managed by the SDK remain controlled by the connection and protocol. Run `./artisan ai:models sub2api --json` to check whether the configured model is also discoverable.

## Live WebRTC connections {#live-webrtc}

On a named `openai` driver connection, set `"live": "openai"` to use the public OpenAI Live API and configure its bearer credential with `key_env`. Use `"live": "codex"` for an authorized Codex Live connection. Point its URL at the configured Codex API base and supply the upstream-required account headers, including a valid `x-oai-attestation` from your deployment’s authorized attestation provider. Use environment-backed configuration for credential and attestation values.

Create the call with the caller’s SDP offer and session object. The returned SDP answer belongs to the WebRTC peer connection. Open the Sideband WebSocket with the returned call ID and the same named connection for server events and controls. The public OpenAI Live adapter also supports `hangup_live_call`.

```rust
use openrust_ai::{Ai, AiError};
use serde_json::json;

let provider = Ai::text_provider(Some("voice"))?;
let live = provider.live_gateway().ok_or(AiError::EndpointNotSupported)?;
let session = json!({"model": model});
let call = live.create_live_call(&offer_sdp, &session).await?;
let control = live.connect_live_sideband(&call.id).await?;
```

## Azure OpenAI {#azure-openai}

To use the `azure` preset, set `AZURE_OPENAI_URL` to your Azure resource URL and set `AZURE_OPENAI_API_KEY`. The preset appends `/openai/v1` when needed. Use your deployment name as `AZURE_OPENAI_DEPLOYMENT` for text. For a different named connection, use `driver: "openai"`, the full v1 URL, and `auth: "api-key"`.

## Scope {#scope}

Responses provide text, the connection, the model, and input and output token counts when reported by the upstream service. Native Anthropic and Gemini connections also support text, SSE, and paginated model discovery.

For text, `Usage` exposes the total prompt and completion tokens and any cache-read, cache-write, or reasoning counters reported by the provider. Cache tokens are included in the prompt total, and reasoning tokens in the completion total. `total_tokens()` and `uncached_input_tokens()` derive totals when the required counts are available. Stream formats carry the same reported counters.

Use `later.combine(&earlier)` to merge the reported usage from two steps. Each cache and reasoning counter keeps any reported value. Token totals, tool counts, and costs require both steps to report the corresponding value.

## Model gateway {#model-gateway}

Add `ai-gateway` to `[features].default` in your application’s `Cargo.toml` and set `AI_GATEWAY_ENABLED=true`. The gateway service provider loads the package defaults. To configure public models and client permissions, run `./artisan vendor:publish --tag=ai-gateway-config`. Add `mod ai_gateway;` to `config/mod.rs` and add `("ai_gateway".to_owned(), ai_gateway::load(env)?),` to the configuration map in `load`. Update `models` and `keys` in `config/ai_gateway.rs` with your public model mappings and client permissions, then rebuild the application.

```json
{
  "models": {"support-chat": {"provider": "deepseek", "model": "deepseek-flash"}},
  "keys": {"support": {"key_env": "AI_GATEWAY_SUPPORT_KEY", "models": ["support-chat"], "requests_per_minute": 60}}
}
```

Set a separate randomly generated secret for `AI_GATEWAY_SUPPORT_KEY` in the application environment. The upstream connection uses `DEEPSEEK_API_KEY`. Set the external client’s base URL to `https://your-app.example/v1`, use the client Key as a Bearer credential, and select `support-chat`. `GET /v1/models` lists published models available to that Key. The optional `requests_per_minute` uses the application's configured rate-limit cache.

Gateway authentication errors and terminal SSE failure messages follow the application’s locale, including its configured language header. Override `invalid_api_key` and `stream` in `lang/vendor/ai-gateway/<locale>/errors.json`.

`POST /v1/chat/completions` supports OpenAI and compatible connections. `POST /v1/responses` can route natively to OpenAI connections or translate requests to Anthropic Messages. Both support JSON and SSE. Responses can also route to a Chat Completions-only connection. For this mapping, the gateway converts stateless text, system instructions, basic generation options, JSON object mode, and client-side function tools. It keeps tool call IDs and streams argument deltas. Attachments and JSON Schema require a connection or conversion that supports them. Responses defaults to `store: false`. To retain or continue a response on an eligible native OpenAI connection, configure [Stored Responses](#responses-state). Server-side web search requires explicit permission on the published model. The `ai_gateway.call` structured log records outcomes and upstream-reported token counts. Set `usage_channel` to select a logging channel that accepts `info` records. Unreported token counts are recorded as `null`.

For an Anthropic client, set the base URL to your application domain and send the client Key in `x-api-key`. The gateway accepts `/v1/messages` and `/v1/messages/count_tokens` for models mapped to Anthropic connections. Messages requests can also route to a published OpenAI Responses or Chat Completions model. The gateway preserves client tool call IDs and sends each tool's content block in order. `/v1/models` and `/v1/models/{model}` use the Anthropic format with `x-api-key` and the OpenAI format with Bearer authentication.

Use `POST /v1/responses/input_tokens` to count the input for a published OpenAI or Anthropic model. Send the model and stateless input in JSON. The gateway uses the upstream tokenizer and returns `input_tokens`. The Messages counting endpoint can use an OpenAI Responses connection as well. Counting requests share the Key's request limit, and generation logs omit these counts.

Both counting endpoints can use a Bedrock connection whose model and region support the runtime `CountTokens` operation. To publish both paths, include `responses/input_tokens` and `messages/count_tokens` in the gateway model's `endpoints`. Both accept text, system instructions and client-side function history. Messages counting also accepts inline Base64 attachments supported by Bedrock Converse. Include a text block in any message with a document. The gateway records the attempt. It leaves generation usage, charges and monetary budget balances unchanged. Check AWS model support before publishing the endpoints. [Amazon Bedrock token counting](https://docs.aws.amazon.com/bedrock/latest/userguide/count-tokens.html)

Both routes also support Mistral’s native Responses counter and Gemini’s native `countTokens`. The Gemini conversion accepts text, system instructions, inline images and PDFs, and client-side function definitions and history. For xAI, set `allow_text_token_count` to `true` on the public model to enable the text tokenizer. Send a single user text without system instructions, tools, or attachments. `Token-Count-Scope: text-only` indicates that the count covers the supplied text. The xAI inference API adds protocol tokens. [xAI token usage](https://docs.x.ai/developers/faq/billing)

Both endpoints also support Vertex AI and send `CountTokens` requests to the publisher model in the configured project and location. Gemini clients can use `/v1beta/models/{model}:countTokens` with the public alias. For Cohere, set `allow_text_token_count` to `true` on the public model. Both endpoints count a single nonempty user text with Cohere’s tokenizer and return `Token-Count-Scope: text-only`.

For Volcengine Ark, set `allow_text_token_count` to `true` on a public model using the `ark` provider. Both endpoints send a single user text to Ark’s native `tokenization` API and return `Token-Count-Scope: text-only`. A custom OpenAI-compatible Ark connection can enable `ark_tokenization` in its provider configuration. [Ark Tokenization API](https://docs.volcengine.com/docs/ark/tokenization-api)

For Kimi, use the `kimi` connection with `MOONSHOT_API_KEY` and enable `allow_text_token_count` on the public model. Both endpoints send system instructions and ordered text messages to Kimi’s `tokenizers/estimate-token-count` API and return its estimate with `Token-Count-Scope: text-only`. Use `KIMI_URL` to override the connection base URL. [Kimi Estimate Tokens](https://platform.kimi.ai/docs/api/estimate)

Inline PNG and JPEG in user messages are supported with the same opt-in. Image requests return `Token-Count-Scope: text-and-images`. Use a Base64 data URL in Responses or a Base64 image source in Messages.

Kimi also counts completed client function history. Supply each call and its result with matching IDs.

For MiniMax conversation estimates, configure a named connection with `driver: "openai"`, `url: "https://api.minimax.io/v1"`, and `key_env: "MINIMAX_API_KEY"`. Map a public model to `MiniMax-M3.1-Flash` with the `responses/input_tokens` and `messages/count_tokens` endpoints. Both send the conversation history and system instructions to MiniMax’s Responses count endpoint. [MiniMax Estimate Input Tokens](https://platform.minimax.io/docs/api-reference/responses-input-tokens)

For GLM, bind the public model to the `glm` connection, set `ZAI_API_KEY`, and enable `allow_text_token_count`. Both public count endpoints send ordered conversation messages to the GLM `tokenizer` endpoint and return `usage.total_tokens`. Use `ZAI_URL` to override the base URL. [GLM Tokenizer](https://docs.bigmodel.cn/api-reference/模型-api/文本分词器)

For Qwen, set `DASHSCOPE_TOKENIZER_URL` to the workspace’s native DashScope API base ending in `/api/v1`, and enable `allow_text_token_count` on the public model. Both count endpoints send ordered text messages to `/tokenizer` and return `usage.input_tokens`. The Chat Completions base is configured separately with `QWEN_URL`. [DashScope Tokenization SDK](https://dashscope.github.io/dashscope-sdk-python/reference/resources/#tokenization)

GLM count requests also accept client function definitions with a JSON object schema. Use `parameters` in Responses and `input_schema` in Messages. Explicit strict mode is rejected by the gateway.

Set `unversioned_paths` to `true` in `config/ai_gateway.rs` to enable the following aliases. They share authorization, limits, model aliases, and usage records with the corresponding `/v1` routes. Rebuild the route cache after changing the setting.

| Protocol | Unversioned paths |
| --- | --- |
| Catalog and inference | `GET /models`, `GET /models/{model}`, `POST /chat/completions`, `POST /responses`, `GET /responses` (WebSocket), `POST /responses/input_tokens`, `POST /responses/compact`, `POST /responses/{response_id}/cancel`, `POST /embeddings`, `POST /messages/count_tokens` |
| Images | `POST /images/generations`, `POST /images/edits`, `POST /images/generations/async`, `POST /images/edits/async`, `GET /images/tasks/{id}`, `GET /images/tasks/{id}/files/{index}` |
| Video | `POST /videos`, `POST /videos/generations`, `POST /videos/edits`, `POST /videos/extensions`, `GET /videos/{id}`, `GET /videos/{id}/content`, `GET /videos/{operation}/{id}`, `GET /videos/{operation}/{id}/content` |
| Ark video | `POST /contents/generations/tasks`, `GET /contents/generations/tasks/{id}`, `DELETE /contents/generations/tasks/{id}` |
| xAI voice | `POST /tts`, `POST /stt`, `GET /realtime` (WebSocket), `GET /custom-voices`, `POST /custom-voices`, `GET /custom-voices/{id}`, `PATCH /custom-voices/{id}`, `DELETE /custom-voices/{id}`, `GET /custom-voices/{id}/audio` |
| Search | `POST /web_search`, `POST /x_search`, `POST /alpha/search` |

Both conversion directions support buffered JSON and SSE, and use the published model name in client responses. When upstream reports cache reads or writes, the gateway includes those counts using the destination protocol’s usage fields.

The same published Anthropic model can serve Messages, Responses, and Chat Completions clients. Translation supports text, system instructions, basic sampling options and client function tools in JSON and SSE. Tool conversion preserves call IDs, streams argument deltas and accepts text results in both directions. Use a native endpoint for structured output or attachments.

Gemini clients use the `/v1beta` API and send the client Key in `x-goog-api-key`. The gateway lists authorized Gemini models and accepts `:generateContent`, `:streamGenerateContent`, and `:countTokens` under `/v1beta/models/{model}`. In the SDK and Artisan, choose the `gemini` connection and enter its model ID with or without the `models/` prefix.

`:streamGenerateContent` streams a JSON array by default. Send `?alt=json` to request it explicitly or `?alt=sse` for server-sent events. Each array element is a Gemini response chunk. A failure after streaming starts appears as a Gemini error object at the end of the array.

For `:countTokens`, send `contents` directly or put the full prompt configuration in `generateContentRequest`. The latter includes system instructions, client functions, generation settings and an optional gateway `cachedContent` name. If the nested request specifies `model`, use the same published model as the path. Send one request form at a time. The gateway preserves the provider’s `totalTokens` and optional `cachedContentTokenCount` without including them in generation usage.

To publish Gemini context caching, enable usage storage, run the gateway migrations, and set `"gemini_cached_contents": true` on a published Gemini generation model. Create a cache with `POST /v1beta/cachedContents` and put the published name in `model`, for example `models/support-chat`. Send the gateway Key in `x-goog-api-key`. List your caches with `GET /v1beta/cachedContents`, using `pageSize` and `pageToken`. Use `GET`, `PATCH`, or `DELETE` at `/v1beta/{name}` to manage one cache. PATCH updates `ttl` or `expireTime`.

Use the gateway’s returned `name` as `cachedContent` in `:generateContent` or `:streamGenerateContent` with the same Key and model. The gateway sends the request to the connection that created the cache. Use inline content and client function definitions when creating the cache. Generation uses the configured cached-input rate. If a group or account budget rejects unbounded costs, the gateway rejects cache creation and expiry updates before sending them upstream.

The gateway records cache creation, expiry updates and deletion as separate lifecycle operations. `ai:gateway:usage:list --billing` links them to generation through `resource_id` and shows provider request IDs and reported resource metrics. Creation and expiry updates remain pending upstream costs until billing evidence arrives. The lifecycle calls create no customer receivable. Import matching evidence with `ai:gateway:billing:import` when the source provides request IDs. Keep SKU-only storage totals under a separate `category`. The gateway preserves the amount without assigning it to individual operations or adding it to generation token totals.

For a Gemini storage SKU total, set the report item’s `category` to `gemini_context_cache_storage`. Configure `cache_storage_per_million_token_hours` under the model’s upstream tariff as a decimal amount per million cached tokens per hour. For a closed billing period, the gateway clips the observed cache lifetime to the report window, applies the tariff snapshots from creation and expiry updates, and rounds once after summing. Read `storage.estimated` and `storage.estimated_difference` for the estimate and the reported amount minus the estimate. Missing timing, pricing, or uncertain lifecycle evidence leaves the affected resources pending. The estimate stays in the SKU comparison and does not create per-resource charges.

To publish asynchronous Gemini batches, enable gateway usage storage, publish and run the `ai-gateway-migrations`, and add `batchGenerateContent` or `asyncBatchEmbedContent` to the public model's `endpoints`. Submit batches to `POST /v1beta/models/{alias}:batchGenerateContent` or `POST /v1beta/models/{alias}:asyncBatchEmbedContent`. Use the gateway's returned `batches/…` name to poll, cancel or delete the job. `GET /v1beta/batches` lists jobs for the current Key and accepts `pageSize` and `pageToken`. All these paths use `x-goog-api-key`.

Set tariffs for the named batch connection and public model to the appropriate batch rates. The gateway records each submission once and settles it when final item usage is available. For a monetary ceiling, set a trustworthy per-item `input_token_limit` for the upstream model. Embeddings batches use the same per-item input bound. Batch generation with a monetary ceiling or output quota supports text output. The gateway applies the strictest configured per-item limit across all candidates, preserves lower requested limits and sends the resulting per-candidate `maxOutputTokens` without changing thinking settings. Both candidate output and thinking tokens count toward the quota. The gateway keeps capacity reserved when usage cannot be confirmed. If Gemini returns a result file, the gateway exposes an owned `response.responsesFile` name. Use `GeminiBatches::download` or `GET /download/v1beta/{responsesFile}:download?alt=media` with the same Key. Downloads stream JSONL and support lines up to 64 MiB. Retry an interrupted download in full.

For JSONL files up to 8 MiB, use `Files::put` or start a Gemini resumable session at `POST /upload/v1beta/files` and send one `upload, finalize` request. For larger files, use the returned upload URL and send `upload` requests with `X-Goog-Upload-Offset` in bytes. After a disconnect, send `query` and continue at `X-Goog-Upload-Size-Received`. Finish with `upload, finalize` on the last part, or send `finalize` at the total size after all parts arrive. The gateway accepts up to 32 MiB per file, 8 MiB per request and 256 parts. It stores the parts on the private `local` disk, which gateway processes must share. Use the returned `files/input-…` as `batch.inputConfig.fileName` with the same Key. Read metadata or delete the staged file at `/v1beta/{fileName}`. The gateway verifies the file and applies configured limits before it uploads the JSONL to the selected connection. The staged file can be removed after the gateway accepts the batch.

Upload sessions and staged files expire after 48 hours. The file retention window starts when the upload finishes. Run `./artisan ai:gateway:batch-files:prune --pretend` to preview cleanup. Run the same command without `--pretend` to remove expired files and metadata in bounded batches. Schedule it from `app/console/mod.rs` for automatic cleanup.

```rust
Schedule::configure(|schedule| {
    schedule
        .command("ai:gateway:batch-files:prune", [])
        .cron("0 * * * *")?
        .without_overlapping();
    Ok(())
})?;
```

Run [the scheduler](../digging-deeper/scheduling.md) on a process that shares the gateway’s private disk and usage database.

Add `fallbacks` to a public model mapping to try backup connections in order. Each entry specifies `provider` and `model`, for example `[{"provider":"openai","model":"backup-model"}]`. The gateway can retry stateless requests after eligible upstream failures, including 429 and 5xx responses. It keeps the same public model and records each attempt under one request ID. Requests with tools or stored output, and streams already sent to the client, are excluded from replay.

Eligible gateway failures include upstream HTTP 402, Groq Flex HTTP 498, and Anthropic Messages HTTP 400 when it explicitly reports a low credit balance. To allow failover for rejected credentials, set `accounts.<provider>.fallback_on_unauthorized = true`. This covers HTTP 401 and xAI HTTP 400 responses that explicitly reject the API key. If the account also has a cooldown, credential rejection activates it. The usage ledger records the original upstream status.

Use `accounts.deepseek.cooldown_seconds = 30` in `config/ai_gateway.rs` to pause a named upstream connection after HTTP 429, 503, or 529. A valid upstream `Retry-After` takes precedence, up to 24 hours. The pause applies to every published model using that connection. When all eligible connections are cooling down, the gateway returns HTTP 503 with `Retry-After`. Set `account_cache_store` to a shared store such as `redis` to coordinate across gateway processes.

To keep a client session on the last successful upstream target, set `account_session_ttl` to a value from 1 to 86400 seconds and send `X-Session-ID` on each request. The ID is scoped to the downstream Key and public model. The preferred target still goes through authorization, cooldown and concurrency checks. Successful responses refresh the TTL. During a cache outage the gateway uses the configured order. Reuse `account_cache_store` for shared affinity across replicas.

Set `accounts.deepseek.max_concurrent_requests` to cap active requests for that connection across replicas using the same cache. A stream holds a slot until it finishes or the caller disconnects. When the connection is full, the gateway checks the next eligible connection before sending the request. If all available connection slots are full, it returns HTTP 503 with `upstream_busy`.

To share an access policy across keys, add a group and set the key's `group` field. A group's `models` lists published aliases. Its optional `providers` limits upstream connections for both initial requests and fallback. A key can also specify `models` to narrow that group's model list.

```rust
"groups": {
    "support-team": {"models": ["support-chat"], "providers": ["deepseek", "openai"]},
},
"keys": {
    "support": {"key_env": "AI_GATEWAY_SUPPORT_KEY", "group": "support-team"},
},
```

For database-managed keys, set `managed_keys.enabled` to `true`. The optional `managed_keys.connection` selects a named database connection. Run the package migration and issue a key for an existing group.

```shell
./artisan migrate
./artisan ai:gateway:key:create support-client support-team --expires-in=86400 --requests-per-minute=60
./artisan ai:gateway:key:list
./artisan ai:gateway:key:rotate KEY_ID
./artisan ai:gateway:key:revoke KEY_ID
```

Creation and rotation return the bearer token once. The database stores its SHA-256 digest. Rotation preserves the key ID, group, expiry and request limit. Subsequent requests with rotated, revoked or expired tokens receive HTTP 401. To customize the migration, publish it with `./artisan vendor:publish --tag=ai-gateway-migrations` and rebuild before running migrations. The published files keep their original names so the application can use them in place of the bundled migrations and retain the same migration history.

### Responses session compaction {#responses-compact}

Publish an OpenAI protocol model with `"endpoints": ["responses", "responses/compact"]`. Send its public alias and the full inline conversation as `input` to `POST /v1/responses/compact`. Codex can use `/backend-api/codex/responses/compact`. Enable `unversioned_paths` for `/responses/compact`.

Keep the full returned `output` array and use it as the next Responses input, followed by any new messages. OpenRust wraps each encrypted compaction item for the gateway Key, public model, and upstream connection that produced it. Keep the item intact. Set the same application encryption key across gateway processes that can handle the next request.

Compaction is synchronous and records upstream-reported usage. Use the inline context for this route. Requests requiring upstream stored response IDs, background execution, or shared upstream resource references are rejected.

For server-side compaction in a normal Responses call, set `"context_management": [{"type": "compaction", "compact_threshold": 200000}]`, or place one `{"type": "compaction_trigger"}` item at the end of the input to compact immediately. Use a model published for both Responses and Compact. The gateway applies the same protection to completed compaction items in JSON, SSE, and WebSocket responses. Continue by supplying the returned items inline.

### Stored Responses {#responses-state}

Set `"responses_state": true` on a public model backed by a native OpenAI Responses connection. Send `"store": true` when creating a response. JSON, SSE and WebSocket return an opaque `resp_or_` ID. With the same gateway Key and public model, use that ID as `previous_response_id` in another HTTP or WebSocket call. Set `store` again to retain the new response.

Use `GET /v1/responses/{response_id}` to retrieve a stored response and `DELETE /v1/responses/{response_id}` to delete it. Retrieval returns JSON and omits the upstream parent ID. Keep the application encryption key and upstream credentials consistent across gateway instances. The upstream connection stores the response and determines retention. This setting covers stored responses created during normal generation. Streamed retrieval and shared upstream resource references are outside this setting.

Use `GET /v1/responses/{response_id}/input_items` to inspect the saved inputs. The endpoint supports `limit` (1–100), `order` (`asc` or `desc`) and `include`. When `has_more` is true, pass the returned `last_id` as `after` on the same response. The gateway checks that the cursor belongs to that response and Key before contacting the upstream.

Use the signed item ID returned by `input_items` as the `id` in an explicit `item_reference` in the top-level `input` array. Supply that same saved response as `previous_response_id`. The gateway verifies the item against the parent response, gateway Key, public model, and upstream connection. Use inline attachments for files and images.

### Background Responses {#responses-background}

Run `artisan ai:gateway:responses:recover --limit=50` to enqueue polls for due background responses when clients are no longer polling. The Worker uses the original upstream connection and credentials. Polling continues after an upstream 404. When retrieval returns 410, the gateway records `background_expired`, stops polling, and releases the receivable reservation. Usage remains unknown, and output token and provider cost reservations remain held. Import matching provider billing evidence and use `ai:gateway:budget:reconcile` to settle the cost reservation.

On supporting OpenAI Responses upstreams, set `background_options.completion_window` to `2h` or `8h`. Enable `background` and omit `stream` or set it to `false`. The gateway sends `service_tier: "default"` for these windows and scopes `continuation_id` to the gateway key, public model, and upstream connection. The default `soonest` window supports streaming.

Configure `completion_windows` in the upstream and downstream tariffs independently, for example `{"2h":{"input":"0.70","output":"2.80"},"8h":{"input":"0.60","output":"2.40"}}`. Amounts are per million tokens in the tariff currency. You can also set `cache_read`, `cache_write`, and `reasoning`. The ledger stores the selected window and rates for settlement, including background recovery. A side with a missing rate stays unpriced. Hard budgets configured to reject unknown costs block the request. [OpenAI background mode](https://developers.openai.com/api/docs/guides/background)

Set `"stream": true` together with `"background": true` to receive an SSE stream. Save the gateway response ID from `response.created` and the last stored event’s `sequence_number`. Reconnect with the same Key using `GET /v1/responses/{response_id}?stream=true&starting_after=<sequence_number>`. Use the default completion window for streaming. A resumed stream uses the original usage attempt and its billing snapshot.

Enable gateway usage storage and set `"background": true` in a JSON Responses request for a model with `responses_state` enabled. The response ID lets the same Key poll `GET /v1/responses/{response_id}` while the upstream status is `queued` or `in_progress`. Send `POST /v1/responses/{response_id}/cancel` to cancel. Polling and cancellation can run on another gateway instance using the same database, application encryption key, and upstream credentials.

The gateway settles the original generation attempt when it reads a terminal state. Polling and cancellation do not create generation attempts. Pending responses can be deleted after a terminal state has been observed. The upstream controls retention, including temporary availability when `store` is false. Background streaming, completion-window options, and automatic polling are outside this setting.

### Responses over WebSocket {#responses-websocket}

Set `"responses_websocket": true` on a public model with a native OpenAI Responses upstream to relay foreground turns over an upstream WebSocket. Turns on the same lane reuse the connection when the gateway Key, model, and target match. After an interruption, the next request opens a new connection. Background requests use HTTP.

A native WebSocket model accepts `generate: false` on `response.create` to prepare context. Use the response ID as `previous_response_id` on the same lane. The gateway records the usage reported by the upstream and discards the upstream connection if warmup fails.

Connect to `wss://your-app.example/v1/responses` with the same Bearer Key as the HTTP endpoint. With `unversioned_paths` enabled you can also connect to `/responses`. Send a `response.create` JSON text frame and read the Responses events until `response.completed` or `response.incomplete`.

```json
{
  "type": "response.create",
  "model": "support-chat",
  "input": "How do I return an item?"
}
```

Use a distinct `stream_id` for each parallel stream. A socket accepts up to four active streams with one response per stream. Events carry their stream ID. Every turn uses the same authorization, routing, limits and usage accounting as HTTP. Closing the socket cancels all its active responses.

For text and client-side function calls, send the latest completed response ID as `previous_response_id` and send only new messages or function results in `input`. Use the same stream to continue or a new `stream_id` to branch from an available response. Omit `model` to reuse the parent alias. `instructions` applies to the current turn. The gateway retains up to four recent histories on the socket, each bounded to 512 KiB and 256 items. If you reconnect, change the model, or receive `previous_response_not_found`, resend the full context.

Text frames are limited to 2 MiB. Reconnect after one hour.

### Codex model catalog {#codex-model-catalog}

A Bearer-authenticated request to `/v1/models?client_version=0.170.0` returns the Codex catalog. Codex clients can also set the base URL to `https://your-app.example/backend-api/codex`. That prefix serves `/models`, `/responses` over HTTP and WebSocket, and `/responses/input_tokens`. Only aliases available to the current Key through the Responses endpoint appear. The ordinary OpenAI and Anthropic model endpoints keep their original formats.

Add an optional `codex` object to a public model mapping to set its display name, description, context window, input modalities and reasoning choices. By default the catalog uses the public alias for its display name and advertises text input. A conditional request with `If-None-Match` can reuse the existing authorized catalog.

```json
{
  "models": {
    "support-chat": {
      "provider": "openai",
      "model": "upstream-model",
      "codex": {
        "display_name": "Support Assistant",
        "context_window": 40000,
        "input_modalities": ["text", "image"]
      }
    }
  }
}
```

Set a Responses provider for Codex with the gateway base URL, such as `https://your-app.example/v1`, and the downstream Key. Use a published alias as the model. Native Responses upstreams can receive client tool namespaces. For upstream web search, allow `"server_tools": ["web_search"]` on the public model. Set `web_search = "disabled"` in the Codex client configuration when the model has no web search enabled.

For native xAI Responses, publish the tools needed by the public model. Use `code_interpreter` for the xAI sandbox, and `file_search` for searching collections listed in `file_search_collections`. Every requested collection ID must match an allowed ID exactly. The downstream key must also be eligible to use a native connection that supports all requested tools. Tool requests with an unknown cost ceiling follow the configured budget policy. The default rejects these requests when a hard budget applies, and `unknown: "monitor"` allows them with billing observation.

Native OpenAI Responses also supports `file_search` with a public model’s `file_search_collections` allowlist. Publish separate model aliases with separate grants when callers need access to different collections.

```rust
"grok-tools": {
    "provider": "xai",
    "model": "grok-4.7",
    "endpoints": ["responses"],
    "server_tools": ["web_search", "code_interpreter", "file_search"],
    "file_search_collections": ["collection-id"],
},
```


### Gateway image generation and editing {#gateway-images}

Publish an image model in `ai_gateway.models` with explicit `images/generations` and `images/edits` endpoints. Authorize its public name in the usual Key or group configuration. Use an OpenAI connection or an OpenAI-compatible connection with image support configured under `models.images`.

```json
{
  "catalog-image": {
    "provider": "openai",
    "model": "gpt-image-1",
    "endpoints": ["images/generations", "images/edits"]
  }
}
```

Use `POST /v1/images/generations` with JSON and `POST /v1/images/edits` with JSON or multipart. Multipart accepts `image` or an ordered `image[]` list and an optional `mask`. Use inline URLs or data for JSON references. Provider file IDs are unavailable through shared gateway credentials. `stream: true` relays partial and completed SSE images. The gateway records upstream-reported usage and sends each image request upstream once. Groups with text output-token quotas need a separate group for images.

For a Bedrock text-to-image model, publish only `images/generations`. The response contains Base64 PNG in `data[].b64_json`. Titan Image Generator can return up to five images in one AWS call. Portrait and landscape requests map to the Bedrock presets `768x1152` and `1152x768`. Stability Stable Image uses the aspect ratio and default quality, with one image per request. Bedrock generation uses a buffered JSON response.

For Bedrock image billing, publish and run the latest `ai-gateway-migrations`. Set `image` in the upstream and downstream tariffs to a decimal amount per image in the tariff currency, for example `"image": "0.04"`. Use `image_tiers` for size and quality prices, for example `{"768x1152/premium": "0.08"}`. The gateway selects the tier from the request sent to Bedrock. Stability uses keys such as `3:2/default`. Use `image` as a flat fallback for unmatched tiers. When neither rate exists, that side stays unpriced and a hard budget cannot reserve against it. The ledger saves the selected `image_tier` and unit price. Set `input` and `output` to `"0"` for an image-only tariff. The gateway reserves against the requested count `n`, then settles against the validated images actually returned. `output_images` appears in the attempt ledger and in `/v1/usage` when a count is available. Unknown provider charges remain pending and can be reconciled against AWS billing.

### Gateway Live and Sideband {#gateway-live}

Configure a [Live provider connection](#live-webrtc), then publish the upstream model with `"endpoints": ["live"]` in `config/ai_gateway.rs`. Enable `ai_gateway.usage.enabled` and run `ai-gateway-migrations`. Give the caller’s gateway Key access to the public model alias. Live requests under a hard budget or output quota are rejected until the gateway can reserve those costs and units.

Send `POST /v1/live` with the Bearer gateway Key and JSON or multipart fields `sdp` and `session`. The `session.model` field selects the public alias. It can be omitted when exactly one Live alias is available. The response is the SDP answer and a local Sideband URL in `Location`. Codex clients can use `POST /backend-api/codex/realtime/calls` with a Codex Live connection.

For Codex 0.170.0 WebRTC, set the call base URL to the gateway’s `/backend-api/codex` prefix. Use that prefix as the V3 Sideband base, or append `/realtime` for V1. The gateway issues a local `rtc_` call ID. V3 attaches to `GET /backend-api/codex/{call_id}`; V1 uses `GET /backend-api/codex/realtime?call_id={call_id}`. Both require the same gateway Key used to create the call.

Open the Sideband URL with the same gateway Key. One control connection can use the session at a time. You can reconnect with the same Key after the active controller releases it, including through another gateway process. The session stays bound to the original upstream connection and model and expires after one hour. The `ai-gateway-live` runner observes unattended sessions, yields to an authorized controller, and recovers expired calls after a restart. Keep it enabled on at least one gateway process. Each process can observe up to 32 sessions concurrently. Drain existing sessions before changing the upstream connection or its credentials so the runner can still reach their original account.

Use `./artisan ai:gateway:usage:list --request-id=<call-id>` with the ID from `Location`. The gateway records one terminal outcome and its observed elapsed time in `resource_usage.session_duration_ms`. Supplier usage and money can remain unknown. The session duration is separate from transcription duration. For Codex calls, remove the `rtc_` prefix before querying Artisan.

### Gateway xAI Realtime {#gateway-xai-realtime}

In `config/ai_gateway.rs`, publish an `xai` connection and its upstream voice model with `"endpoints": ["realtime"]`. Grant the alias to the gateway Key. Connect to `GET /v1/realtime?model=<alias>` with a Bearer Key and WebSocket upgrade. A Key with one Realtime alias can omit `model`. With `unversioned_paths` enabled, `GET /realtime` also works.

Use xAI's native JSON events and audio frames on the connection. One connection can carry several generations. Send `response.cancel` to cancel the current generation and wait for its `response.done` before starting the next one. The gateway keeps the original model and upstream account for the connection, allows authorized voices and tools, and limits the connection to one hour. Direct SDK callers can use `Ai::text_provider(...).xai_realtime_gateway().connect_xai_realtime(...)` through the selected xAI connection.

With usage persistence enabled, `ai:gateway:usage:list` reports the largest cumulative provider duration in `resource_usage.billable_audio_duration_ms`. Each valid increase is persisted as it arrives. Repeated terminal events do not add time. This is observed usage evidence. The gateway rejects upgrades when a configured hard budget or output quota requires a reservation.

### Gateway speech synthesis {#gateway-speech}

To expose `POST /v1/tts`, publish a model for an `xai` connection and authorize it for the caller’s gateway Key. For example, add this entry under `models` in `config/ai_gateway.rs`.

```rust
"speech": {"provider": "xai", "model": "tts", "endpoints": ["tts"]}
```

Send a bearer gateway Key and the xAI JSON fields `text` and `language`. When the Key can access exactly one TTS alias, the alias is selected automatically. With multiple aliases, include the public name in the request’s `model` field. The gateway sends the native request to xAI and streams MP3, WAV, PCM, μ-law (`mulaw`), or A-law (`alaw`) audio. The HTTP response finishes after settlement. Cancelling the download closes the upstream stream. Set `with_timestamps: true` for a JSON response containing Base64 audio and character-level `audio_timestamps`. Use a built-in xAI voice ID or an [owned custom voice](#gateway-custom-voices). With `unversioned_paths` enabled, `POST /tts` is also available.

With usage persistence enabled, Artisan lists `input_characters` for each synthesis attempt. The caller’s `/v1/usage` summaries count characters in dispatched requests, including failed attempts. The gateway counts Unicode scalar values in the original `text` field, including spaces and markers. Pronunciation replacement and text normalization do not alter the count.

Set `speech_per_million_characters` on the upstream and downstream tariffs to price synthesis. Use decimal strings per million characters in the configured currency. Set `input` and `output` to `"0"` for a synthesis-only tariff. Hard budgets reserve funds from the selected rates before dispatch. Failed attempts can retain an upstream reservation until the cost is reconciled. Import supplier synthesis totals with `category: "text_to_speech"`.

### Gateway custom voices {#gateway-custom-voices}

Publish an xAI [speech synthesis alias](#gateway-speech), enable `ai_gateway.usage.enabled`, and publish and run the current `ai-gateway-migrations`. Use the same bearer gateway Key for voice management and synthesis. The upstream connection needs access to the xAI Custom Voices API. xAI currently requires Enterprise access for API creation and restricts it by region. xAI accepts reference clips up to 120 seconds.

- `POST /v1/custom-voices` accepts a multipart reference audio `file` and optional xAI metadata such as `name` and `language`. When the Key can access multiple synthesis aliases, add `?model=<public-alias>`. The gateway streams the reference file through private temporary storage and retains only the ownership and upstream reference in the database.
- `GET /v1/custom-voices` lists the Key’s voices. Pass `limit` (1–1,000, default 100) and use the returned `pagination_token` for the next page.
- `GET /v1/custom-voices/{id}` reads metadata. `PATCH` on the same path updates supplied fields. Omit a field to keep its value, or send `null` to clear it. Append `/audio` to a GET request to stream the original sample. `DELETE` removes the voice and returns `{"deleted":true}`.
- Pass the returned `voice_id` to `POST /v1/tts` with the same alias. The voice stays with the connection and upstream account on which it was created. Changing those credentials makes the old ID unavailable through that target. Other Keys cannot access it even when they share the same upstream credentials.

Enable `unversioned_paths` to expose the same operations under `/custom-voices`.

### Gateway speech transcription {#gateway-transcription}

Publish an `xai` connection with `"endpoints": ["stt"]` and the upstream transcription model in `config/ai_gateway.rs`. Grant the public alias to the caller’s gateway Key. `POST /v1/stt` takes a bearer Key and one multipart `file`. The audio file can contain up to 500 MB (500,000,000 bytes). The total multipart body has a separate limit of 500 MB plus 256 KiB. The gateway accepts requests with a declared length and chunked HTTP uploads. It stages the file in private application storage and closes the temporary file when the request finishes, fails, or disconnects. A Key with one transcription alias can omit `model`. For multiple aliases, send the public alias as the multipart `model` field. Enable `unversioned_paths` to also expose `POST /stt`.

The gateway forwards repeated `keyterm` and `redact` fields and uploads the file last. Raw PCM, μ-law and A-law require `audio_format` and a supported `sample_rate`. The response retains provider timestamps, speaker numbers and duration. With usage persistence enabled, the attempt and the reported duration in `audio_duration_ms` appear in Artisan and the caller’s `/v1/usage` summaries. Hard budgets that reject unknown costs block the request before dispatch.

Set `audio_per_hour` on both upstream and downstream tariffs to price xAI transcription by reported audio duration. For requests with `redact` fields, configure the additional `audio_redaction_per_hour` on each tariff. An explicit `"0"` specifies a free surcharge. Rates are decimal strings per audio hour in the configured currency. Set `input` and `output` to `"0"` for a transcription-only tariff. Missing rates or missing duration keep the relevant amount pending. Import provider totals with `category: "speech_to_text"` to reconcile transcription costs independently of token totals.

### Standalone xAI search {#gateway-xai-search}

Publish an xAI connection as a gateway model and allow each search operation under both `endpoints` and `server_tools`. For a model that also serves ordinary inference, add `responses` to its endpoints.

```json
{
  "provider": "xai",
  "model": "<xAI model ID>",
  "endpoints": ["web_search", "x_search"],
  "server_tools": ["web_search", "x_search"]
}
```

Send `POST /v1/web_search` or `POST /v1/x_search` with the gateway Bearer key and a JSON body such as `{"query":"Rust release notes","max_results":5}`. You can use `input` in place of `query`. Include the public `model` alias when the key can access multiple models for the operation. The result limit defaults to 5 and is capped at 20. Unversioned aliases require `unversioned_paths: true`.

X Search accepts `allowed_x_handles`, `excluded_x_handles`, `from_date`, `to_date`, `enable_image_understanding`, and `enable_video_understanding`. Both routes return `query`, `results`, `provider`, and `max_results`. Each result contains a cited HTTP(S) `url`, `title`, and `snippet`.

With gateway usage enabled, a successful search records `resource_usage.search_requests` and any upstream token counts or reported cost. A group or account budget that requires a known cost ceiling rejects these searches before dispatch.

### TypeSafe System One gateway {#gateway-system-one}

Publish a `systemone` model using the existing `typesafe` connection. Set `TYPESAFE_API_KEY` on the gateway and use its public model alias with a gateway Bearer key.

```json
{
  "public-jev": {
    "provider": "typesafe",
    "model": "jev-latest",
    "endpoints": ["systemone"]
  }
}
```

Send `POST /v1/systemone` with `model`, a string, object, or array as `state`, and a nonempty `questions` object keyed by question name. This gateway endpoint supports synchronous `noul`, `choice`, and `score` questions. For image assets, use the direct TypeSafe SDK connection.

```json
{
  "model": "public-jev",
  "state": "I would like to return my order.",
  "questions": {
    "return": {"type": "noul", "instructions": "Is this a return request?"}
  }
}
```

To call the gateway from `Classification`, configure a `system-one` connection with the gateway base URL ending in `/v1`, the gateway key, and the public classification model alias. If the gateway policy requires a fixed output-token or cost ceiling, the request is rejected before dispatch.

### Codex standalone Alpha Search {#gateway-alpha-search}

For an OpenAI connection that serves native Alpha Search, set its base URL to the upstream prefix, such as a provisioned `/v1` or `/backend-api/codex`. Publish the public model with both the `alpha/search` endpoint and the `web_search` server tool.

```json
{
  "provider": "openai",
  "model": "<upstream model ID>",
  "endpoints": ["alpha/search"],
  "server_tools": ["web_search"]
}
```

Use the gateway Bearer key with `POST /v1/alpha/search` or `POST /backend-api/codex/alpha/search`. Enable `unversioned_paths` to expose `POST /alpha/search`. Send the public model alias in the Codex search request.

The gateway preserves search results and encrypted output from the upstream. It records a successful standalone request and any reported tokens when usage storage is enabled. This mode requires an upstream credential provisioned for Alpha Search.

For a provisioned Codex PAT connection that supports hosted web search through Responses, set `"alpha_search": "responses"` in that provider’s configuration alongside `driver`, `url`, and `key_env`. The incoming Alpha Search paths and public model alias stay the same. The gateway uses the provider’s `responses` path, waits for a successful completion event, and returns the text and citations as Alpha Search JSON. The default provider mode is `native`.

For Codex 0.170.0, configure a custom Responses provider with a base URL ending in `/backend-api/codex`, `supports_standalone_web_search = true`, and an `env_key` that references the gateway Key. Enable `features.standalone_web_search` and set `web_search` to `cached` or `live`. Codex uses that connection for both model responses and the `web.run` search, so the public alias must also list `responses` in `endpoints`.

### Antigravity gateway paths {#gateway-antigravity}

Configure authorized Anthropic and Gemini protocol connections to an Antigravity-compatible upstream. In `config/ai_gateway.rs`, mark each connection under `accounts` with `"platform": "antigravity"`, then publish model aliases for those connections.

The dedicated routes use only marked connections. A marked account can also serve ordinary gateway routes if you set `"mixed_scheduling": true` on that account. Key and group model and provider permissions apply in both cases.

Use `GET /antigravity/models` or `GET /antigravity/v1/models` for the authorized catalog, and `POST /antigravity/v1/messages` and `POST /antigravity/v1/messages/count_tokens` for Anthropic calls. `GET /antigravity/v1/usage` returns usage for the same gateway Key. Use the Anthropic authentication headers on these paths.

Google clients use the `/antigravity/v1beta/models` catalog and individual model routes with the `x-goog-api-key` header. The supported actions are `generateContent`, `streamGenerateContent`, and `countTokens`. Rebuild any route cache after enabling the dedicated paths.

### Connect DeepSeek Harness {#dsh-model-connection}

In DeepSeek Harness, open **Settings → Models → Add model provider** and choose **Custom model API**. Enter a provider ID, the gateway's downstream Key, and the base URL for the chosen protocol.

| DSH protocol | Base URL |
| --- | --- |
| OpenAI Chat Completions | `https://your-app.example/v1` |
| OpenAI Responses | `https://your-app.example/v1` |
| Anthropic Messages | `https://your-app.example` |
| Gemini API | `https://your-app.example/v1beta` |

Choose an alias from **Fetch available models**, or enter a published alias with **Add model**. Create the provider, then select its model in the composer.

### Gateway Database Tables {#gateway-storage}

The gateway registers migrations for the configured features. The counts below include only gateway tables.

| Deployment or feature | Tables added |
| --- | --- |
| Forwarding with environment keys | 0 |
| Managed keys | 1 key table on `managed_keys.connection` |
| Usage recording | 1 usage table on `usage.connection` |
| Group output quota | 1 quota table |
| `billing.enabled` | 2 tables for charges and adjustments |
| Configured group or upstream monetary budget | 2 tables for budget windows and settlements |
| `billing.reconciliation = true` | 6 tables for supplier reports, evidence, totals, paginated imports, and pull checkpoints |
| Async Gemini/Vertex batch endpoints | 2 tables for batches and their files |
| Gemini cached contents, xAI TTS or realtime, Live, async image tasks, xAI video, or Ark video | 1 per enabled feature |
| All features enabled | 21 gateway tables |

Enable usage recording for billing, budgets, output quotas and persistent resources. Reconciliation also requires billing. You can run schema migrations with the configured feature flags while the gateway routes are disabled. Turning on a feature registers its pending migrations. Rebuild the configuration cache after changing settings, then run `./artisan migrate`. To customize migration sources, run `./artisan vendor:publish --tag=ai-gateway-migrations` for the enabled features and rebuild. The application copy keeps the package filename and follows the same feature selection. Disabling a feature preserves its existing tables and rows. Keep resource and budget configuration enabled while draining outstanding work.

Enable `billing.reconciliation` before scheduling OpenAI cost pulls or running supplier imports, reports, adjustments, or budget reconciliation. These commands stop before accessing their storage when the feature is disabled. Historical snapshots remain available to settlement for outstanding tasks even if new request pricing is turned off.

When upgrading from the five-file gateway baseline, keep the migration ledger and the existing named connections. Run `./artisan migrate` with the required features enabled. The new per-table entries recognize the recorded grouped migrations without re-creating their tables or rewriting history. If the old resource migration ran without its Vertex result-key migration, enabling Gemini/Vertex batches completes the result-key column through an additive, rerunnable upgrade. Leave existing data and migration history in place.

### Async image workers {#gateway-image-workers}

Set `image_tasks_disk` to a private disk accessible from both the HTTP and worker processes. Tasks use the application's default queue connection. Set `image_tasks_queue_connection` to select a named worker connection, such as `database` or `redis`. For the database driver, run the application's standard queue migrations.

```shell
./artisan queue:work --queue=ai-gateway-images --memory=256
```

If the gateway uses a named connection, pass the same connection as the first argument to `queue:work`. For drivers with a `retry_after` setting, use a value greater than the image job's 310-second timeout. Size the worker memory limit for the expected image payloads.

Schedule `ai:gateway:images:dispatch` to restore pending jobs after an interrupted dispatch or queue data loss. A pending task becomes eligible for redispatch five minutes after its previous dispatch attempt. Schedule `ai:gateway:images:recover` to settle interrupted tasks using their saved result. A task already in progress is never sent upstream again by either command.

### Gateway resource polling {#gateway-poll-queue}

Run `./artisan queue:work --queue=ai-gateway-polls` and schedule `ai:gateway:poll:dispatch` every minute to reconcile pending background Responses and xAI or Ark video tasks. `ai:gateway:responses:recover` and `ai:gateway:videos:recover` queue the same work for specific resource types. These commands report how many jobs were dispatched. The Worker queries the existing upstream resource and records its result in the usage ledger.

Set `ai_gateway.queue_connection` to override the application's default queue connection. Image jobs also accept `image_tasks_queue_connection`. Poll deduplication uses the application's default cache store, configured separately. The usage ledger remains the source for redispatch after queue or cache data loss.

AI SDK OAuth connections cache encrypted access tokens through the application's cache configuration. Use `cache_store` inside the OAuth connection options to select another named store with lock support. Access-token caching uses the application encryption key. Refresh-token rotation and revocation use the existing persistent credential store.

### Persist gateway usage {#gateway-usage}

Set `usage.enabled` to `true` in `config/ai_gateway.rs` and run the migration. Set `usage.connection` to a named database connection when gateways share a usage database.

```shell
./artisan migrate
./artisan ai:gateway:usage:list --limit=20
./artisan ai:gateway:usage:list --request-id=REQUEST_ID
```

When persistent usage is enabled, the gateway saves reported final usage before sending the downstream completion marker. A stream can end before the provider reports final counts. In that case, any available counts remain in the attempt record.

The Artisan attempt list reports `usage_state` as `not_dispatched`, `unknown`, `partial`, `final`, or `legacy`. Explicit zero counts are preserved. It also shows the dispatch time, upstream request ID and reported model when available. A recorded dispatch time means the gateway was about to send the request, so an interrupted attempt may still require reconciliation.

### Token billing {#text-billing}

Set `billing.enabled` and `usage.enabled` to true. Publish and run the gateway migrations. Specify the price version, upstream rates by connection and upstream model, and receivable rates by published model.

```json
{
  "billing": {
    "enabled": true,
    "version": "prices-2026-11",
    "upstream": {
      "openai": {"upstream-model": {"currency": "USD", "input": "1", "output": "4"}}
    },
    "downstream": {
      "published-model": {"currency": "USD", "input": "1.25", "output": "5"}
    }
  }
}
```

Each rate is a decimal string in the specified currency per million tokens. Set `cache_read`, `cache_write` or `reasoning` only when those tokens have distinct rates. Each charge uses its captured tariff. Missing usage evidence or prices can leave an amount pending. Use `./artisan ai:gateway:usage:list --billing` to inspect cost and receivable records, their price versions and their exact decimal amounts. Each page reads usage and charges in one database statement. Invoice evidence is included when reconciliation is enabled.

For `/v1/embeddings` and Gemini's `embedContent` and `batchEmbedContents`, cost and receivable use the input token rate. The tariff still takes an `output` field, which can be `"0"` for an embedding model. A reported zero yields a zero charge. If upstream omits input usage, the amount stays pending.

Set `groups.<group>.rate_multiplier` to a nonnegative decimal string such as `"0.5"` to adjust the published model’s downstream charge for that group. The gateway applies the multiplier before rounding the amount and before reserving group funds. The recorded price snapshot retains the multiplier in effect when the request started.

Each upstream attempt has its own record. Retries share a `request_id`. The record includes the downstream Key or group, published model, connection, upstream model, response status, and the token counts the upstream actually reports. Missing counts are `null`. The ledger omits Key secrets, request bodies and response text.

Set `"forward_usage_context": true` on the SDK connection to your gateway in `ai.providers`. The gateway records `consumer_invocation` and the zero-based `model_turn` for each actual text request. Use `./artisan ai:gateway:usage:list --billing --invocation-id=<id>` to inspect the attempts, and add `--invocation-scope=<scope>` to limit results to the originating Key scope. Each model turn gets its own gateway request ID. Correlation IDs have no effect on charging or request deduplication.

To use native xAI tools from an SDK Agent through your gateway, add a separate connection in `ai.providers` with `driver: "xai"`. Set its URL to the gateway base URL ending in `/v1`, use a downstream gateway key, and set `models.text.default` to the published model alias. Set `store: false` and enable `forward_usage_context` to correlate the model steps in the gateway ledger. Pass `ProviderTool::options` under this SDK connection name. When replaying provider tool results or encrypted reasoning between steps, pin the public model to the upstream connection that can read that state.

A request cannot be sent upstream until its attempt is recorded. The gateway settles complete responses, errors and cancellations. A process that stops before settlement can leave a `pending` record for reconciliation.

With the same Key used for generation, call `GET /v1/usage?days=7` using Bearer or `x-api-key` authentication. The response includes today's totals, lifetime totals, and a daily series in UTC for that Key. Set `days` from 1 to 90. Retries count once as a request and separately as attempts. Missing token counts remain `null`.

`model_stats` reports the Key’s usage by public model name over the last 30 days. Set `start_date` and `end_date` to UTC dates in `YYYY-MM-DD` format to choose another range. Both dates are inclusive. Missing or invalid dates use the corresponding default. This range applies only to `model_stats`.

Managed Keys retain their usage history after rotation. Replacing an environment Key starts a new history for its new credential. The operator's Artisan ledger includes earlier attempts and upstream details.

#### Pull daily OpenAI organization costs {#pull-openai-costs}

Set `OPENAI_ADMIN_API_KEY` to a credential with organization cost access and run `./artisan ai:gateway:billing:pull-openai <day> <project> <provider> --actor=operator`. Use a past UTC midnight as Unix seconds or `yesterday`. The command imports daily totals by currency for the selected project. Use `--complete` once the reporting window is confirmed complete.

Retry with the same arguments to resume from the saved page or retry import of an already downloaded report. Add `--restart` to fetch from the first page again when a cursor expires or a downloaded report needs to be replaced before import. Use a higher `--revision` to import a correction to a report that was already accepted.

#### Import provider cost evidence {#import-cost-evidence}

Use `./artisan ai:gateway:billing:import invoice.json --actor=operator` for a provider statement with per-request amounts. The command matches the named provider and its request ID within the UTC time window. The start is inclusive and the end is exclusive.

```json
{
  "source": "provider-invoice",
  "statement_id": "daily-2026-11-26",
  "revision": 1,
  "complete": true,
  "starts_at": 1795651200,
  "ends_at": 1795737600,
  "entries": [
    {
      "id": "invoice-line-1",
      "provider": "openai",
      "upstream_request_id": "req_example",
      "currency": "USD",
      "amount": "0.03"
    }
  ]
}
```

Use `complete: false` for a partial statement. For a corrected statement, keep its source, statement ID and time window, then increase the revision. Reimporting the same revision and contents is idempotent. The usage list's original `amount` preserves the rate-based estimate, and `actual` shows the confirmed supplier cost when available. A currency mismatch or conflicting report is visible for operator review.

### Aggregate provider statements {#provider-cost-totals}

For a statement grouped by upstream connection and currency, supply `totals` to the same import command. Convert the provider’s original statement window to UTC timestamps. Use `category: "tokens"` for token charges. Other categories are retained with their original amounts.

For DeepSeek, export usage from the platform. Use the cost CSV for the reported amount and the usage CSV to cross-check request count, cache hits, cache misses, and output tokens. Convert the export's interval to UTC. Import an open interval as `complete: false` and re-export it after it closes. Compare the total only with a connection covering the same account and interval. Retain supplier totals at the exported granularity when the CSV omits request IDs.

```json
{
  "source": "daily-provider-costs",
  "statement_id": "2026-11-26",
  "revision": 1,
  "complete": true,
  "starts_at": 1795651200,
  "ends_at": 1795737600,
  "totals": [
    {
      "id": "tokens-usd",
      "provider": "openai",
      "currency": "USD",
      "category": "tokens",
      "amount": "0.16"
    }
  ]
}
```

At import, the gateway compares each total with the ledger for that connection, currency and window. Confirmed per-request evidence takes precedence over the corresponding price calculation. The result stores the reported and recorded amounts, the signed difference and counts of priced and pending attempts. Partial statements, unknown costs and unmapped categories stay available for review. Aggregate differences stay at the statement level.

Run `./artisan ai:gateway:billing:report <report-id>` to read the saved entries, comparison and import details. Use the `report_id` printed by the import command.

For a statement split across files, include `"page": {"number": 1, "total": 3}` and keep the source, statement ID, revision, UTC window and `complete` value identical across files. Run the same import command for each file, in any order. Use `billing:report` and its `pagination.received_pages` field to find missing pages. The gateway assembles the statement and records its evidence after all pages arrive. A complete set of pages declared with `complete: false` stays a partial statement.

### Debit and credit adjustments {#billing-adjustments}

Run `./artisan ai:gateway:billing:adjust adjustment.json --actor=operator` to add a debit or credit to a finalized charge. Use `direction: "cost"` for upstream expense or `"receivable"` for a downstream charge. Use the charge currency. The reference identifies the supporting document or line. When the supporting evidence is a complete imported statement, its `report_id` can be included.

```json
{
  "attempt_id": "01J9GVMJMGV80VGEX9TEXA8ETB",
  "direction": "receivable",
  "kind": "credit",
  "currency": "USD",
  "amount": "0.05",
  "reference": "credit-memo-42",
  "reason": "Approved correction"
}
```

The original rate, amount and evidence remain available. `usage:list --billing` displays `adjustments` with debits, credits, net amount and audit entries. Submit the same attempt, direction and reference with the same contents to retry safely. If the original amount still needs confirmation, the net stays pending. Aggregate comparisons use the net available when the statement is imported.

### Daily group billing budget {#billing-budget}

In `config/ai_gateway.rs`, enable usage and billing and run the gateway migrations. Set the group budget in `groups.<group>.budget`. In `billing.upstream.<connection>.<model>`, set `input_token_limit` to the upstream model's verified maximum billable input Tokens per request, including cached Tokens. Set a downstream rate in the same currency. The limit applies across all Keys in the group and all gateway instances using the same database.

For embedding requests, the reservation uses the configured maximum billable input tokens for the whole upstream request. It uses no output allowance. Verify the total input bound when publishing an endpoint that accepts batches.

```json
{
  "groups": {
    "team": {
      "models": ["published"],
      "budget": {
        "currency": "USD",
        "daily_limit": "20.00",
        "max_output_tokens": 4096
      }
    }
  }
}
```

The gateway caps outgoing text generation before reserving the maximum receivable. Successful calls settle at the recorded rate and release the difference. Failed attempts without a downstream charge release their receivable reservation. If final usage is missing or the process stops after dispatch, the reservation stays in its original UTC day. An upstream amount above the declared maximum stops further admissions for that group in that window and remains visible in the charge ledger.

Run `./artisan ai:gateway:budget:show team` to see the current UTC window's limit, reserved amount, amount booked within the limit and available balance. Exhaustion returns HTTP 429 with `budget_exceeded`. Routes without a verified ceiling return `budget_unbounded` unless you set `unknown` to `monitor`. Monitor routes keep their regular usage and billing behavior.

After a restart, run `./artisan ai:gateway:budget:recover team` to release stale reservations for attempts that never reached the dispatch marker. The default age is 300 seconds. Use `--after=SECONDS` and `--limit=COUNT` to control the scan. Recovery closes the attempt and its charge records together with the reservation release. Other dispatched attempts stay available for reconciliation.

For a Titan batch interrupted before its final settlement, the recovery command handles the whole batch in one transaction, even when it contains more rows than `--limit`. It releases downstream reservations, prices confirmed input usage from the saved tariff, and keeps the account reservation for dispatched calls with unknown usage. The age check includes the latest dispatch marker. Run recovery after confirming the request has stopped.

### Daily upstream account cost budget {#upstream-cost-budget}

Configure `accounts.<connection>.budget` with the same fields as a group budget. Use the currency of the upstream rate. An account budget applies to every public model and group routed through that connection. When both budgets apply, the gateway reserves the cost and receivable in one transaction before dispatch.

```json
{
  "accounts": {
    "openai": {
      "budget": {
        "currency": "USD",
        "daily_limit": "100.00",
        "max_output_tokens": 4096
      }
    }
  }
}
```

If the account budget has no room, the gateway can select another authorized upstream. The gateway returns HTTP 429 with `upstream_budget_exceeded` when all eligible accounts are out of budget. A failed upstream attempt with unknown cost keeps its cost reservation. The group receivable from that attempt can still be zero.

Run `./artisan ai:gateway:budget:show openai --account` to inspect the account balance or `./artisan ai:gateway:budget:recover openai --account` to recover stale, never-dispatched attempts by connection. Recovery releases both reservations for an attempt that held both.

After a supplier statement or charge adjustment resolves a cost, run `./artisan ai:gateway:budget:reconcile <attempt-id> --direction=cost --reference=<evidence-id> --actor=operator`. Use `--direction=receivable` for a downstream adjustment. The command settles the confirmed amount in the original budget window. Retrying the same evidence reference returns its original record. For a corrected amount, use a new evidence reference. An amount above the original reservation ceiling stops new admissions for that window and remains visible for review.

Run `./artisan help ai:gateway:budget:reconcile` for gateway command help in the application locale. Override descriptions in `lang/vendor/ai-gateway/<locale>/console.json` under `commands.<command>.description` or `commands.<command>.arguments.<argument>`. Command, argument, and option names stay the same across locales.

### Group output-token quotas {#gateway-output-quota}

Enable the usage ledger and run the migrations before adding a group quota. All keys in the group share a daily output-token budget across gateway instances. The window resets at midnight UTC.

```json
{
  "groups": {
    "support-team": {
      "models": ["support-chat"],
      "quota": {
        "output_tokens_per_day": 100000,
        "max_output_tokens": 4096
      }
    }
  }
}
```

The gateway caps each attempt at `max_output_tokens` and reserves that amount before calling upstream. Explicit lower limits reduce the reservation. Successful responses settle against reported output tokens. Failed or cancelled attempts without a final count keep their reservation until the window resets. Each fallback needs its own reservation.

Exhaustion returns HTTP 429 with `Retry-After`. A provider that reports more output than reserved blocks further generation for the group until the next window. Apply the quota to Chat Completions, Responses and Anthropic Messages generation. Token-count and embedding requests use their existing request limits.

## Remembered conversations {#conversations}

Implement `RemembersConversations` on an Agent to store its conversation in the application's database. Publish the migration, rebuild the application, then migrate.

```bash
cargo run --features ai -- artisan vendor:publish --tag=ai-migrations
cargo run --features ai -- artisan migrate
```

The pre-release schema uses one SDK migration and four gateway migrations. For a development database using the earlier split migrations, create a fresh database and remove the old published AI migration copies from the application before publishing the replacement files.

```rust
use openrust_ai::{ConversationParticipant, RemembersConversations};

impl RemembersConversations for SupportAgent {}

let participant = ConversationParticipant::new("customer", authenticated_id);
let first = agent.for_participant(participant.clone()).prompt("Hello").await?;
let next = agent.r#continue(first.conversation_id, participant).prompt("Continue").await?;
```

Pass the authenticated participant's type and ID when continuing a conversation. `for_user(&user)` can start a conversation directly from an authenticatable model. `continue_last_conversation(participant)` finds that participant's last conversation with the same Agent type and starts a new conversation if none exists.

The SDK saves completed user and assistant messages together. The next prompt receives the latest 100 messages in chronological order by default. Change `conversations.max_messages` in `config/ai.rs` to adjust that limit. The store uses the default database connection unless `AI_CONVERSATIONS_CONNECTION` names another connection. For a history screen, use `Ai::conversation_store()?.paginate_conversation_messages(id, &participant, 15, cursor)` for newest-first cursor pagination. Use `stream()` for a streamed turn and pass its `response` to your SSE renderer. The conversation ID is available immediately. The SDK saves the turn before sending the final completion event. If an upstream call fails after a tool step completed, the database keeps the completed steps and marks the assistant message as `failed`. An upstream error before the first tool step completes leaves no new messages. If the final structured output is invalid, the same rule preserves any tool steps that already completed. For an Agent with a schema, use `prompt_structured()` or `stream_structured()`.

For a new conversation, the database store generates a title using the successful connection’s cheapest text model. The title Agent receives at most 500 display columns from the first prompt. Set `conversations.generate_title` to `false` in `config/ai.rs` or set `AI_CONVERSATIONS_GENERATE_TITLE=false` to use a 50-column preview. A failed title request uses a 100-column preview. An Agent Fake can supply a title through `ConversationTitleAgent::fake`.

Override the table names before running the published migration. Set `conversations.tables.conversations` and `conversations.tables.messages` in `config/ai.rs`, or set `AI_CONVERSATIONS_TABLE` and `AI_CONVERSATION_MESSAGES_TABLE`. The defaults are `agent_conversations` and `agent_conversation_messages`. Use distinct SQL identifiers with letters, digits, or underscores and an optional schema supported by the database. Keep the same configuration for migration, runtime, and rollback. To change the names on an existing deployment, migrate the existing tables and their data before switching the configuration.

Assistant history for completed SDK turns includes the model, total usage, and `steps` with each step’s reported model, usage, finish reason, and tool outcomes. Older records retain their stored steps. The next prompt reconstructs the recorded assistant tool calls and their results in order. `conversations.max_messages` limits the stored rows before expansion. Conversation history pagination still returns each stored row with its `steps`. For manual histories, use `Message::assistant_with_tool_calls` followed by `Message::tool_results`.

A tool step can replay Chat Completions private reasoning, Responses encrypted reasoning, Anthropic signed blocks, or Gemini thought signatures on the same connection, credentials, and requested model. The selected alias remains eligible when the provider reports a different model revision. Changing the connection or model uses the recorded calls and results. Public history, callbacks, and stream events keep their existing response format.

Conversation messages and pending approval checkpoints store file references in the database. Files are written with private visibility to the `local` disk by default. Set `conversations.attachments.disk` in `config/ai.rs` or `AI_CONVERSATION_ATTACHMENTS_DISK` to select a private disk shared by your application processes. Keep disks referenced by existing records available when changing the setting.

Implement `ConversationStore` and install it during application boot with `Ai::set_conversation_store(Arc::new(store))` to use a different backend. `Ai::conversation_store()` returns the configured store. Each implementation checks participant ownership and saves the user and assistant messages atomically. Use `DatabaseConversationStore` for durable tool approvals. A custom store can opt into attachments through `supports_attachments` and `store_turn_with_message`.

To import conversation history, call `store_conversation`, `store_user_message`, and `store_assistant_message` through `Ai::conversation_store()`. Pass an existing ID when creating a conversation, or pass `None` to generate a UUIDv7. Each write takes a participant, and appending checks conversation ownership. The database store writes user attachments to the configured private disk. Pass `Some(&error)` when saving an assistant message to record the failure and its error summary. Each call commits independently. Regular Agent conversations still save each turn atomically.

## Text generation options {#text-generation-options}

Set the output token limit and sampling options on an Agent. Use `with_generation_options` for an anonymous Agent or implement `Agent::generation_options` for a named Agent. The settings also apply to structured output and streaming tool steps. Agent middleware can override them for one step.

```rust
use openrust_ai::{Agent, TextGenerationOptions, agent};

let response = agent("Keep the answer concise.")
    .with_generation_options(TextGenerationOptions {
        max_tokens: Some(256),
        temperature: Some(0.5),
        ..Default::default()
    })
    .prompt("Summarize our return policy.")
    .await?;
```

The driver maps options to the provider’s wire format. With Anthropic, the SDK sends sampling options for supported Claude models. If you set both temperature and top-p, it sends temperature.

### Provider-specific options {#provider-options}

Use `with_provider_options` for a named connection or implement `Agent::provider_options`. Extensions apply when that connection is selected and continue through its tool steps. Core request fields such as the model, messages, streaming mode, and structured schema are set through the SDK. Gemini’s `generationConfig` accepts extra entries alongside the SDK’s settings.

```rust
use openrust_ai::{Agent, ProviderOptions, agent};
use serde_json::json;

let options = ProviderOptions::from_iter([("reasoning".into(), json!({"effort": "low"}))]);
let assistant = agent("Keep the answer concise.")
    .with_provider_options("openai", options);
let response = assistant.prompt("Summarize our return policy.").await?;
```

## Text summarization {#text-summarization}

Import the extension traits to use the same summarization agent from `Str` and `Stringable`. The default requests at most three sentences. `summarize_with` accepts a sentence count and the usual `PromptOptions` for a connection, model and timeout.

```rust
use openrust::support::Str;
use openrust_ai::{PromptOptions, Summarizes, SummarizesText};

let short = Str::summarize(article).await?;
let detailed = Str::of(article)
    .summarize_with(5, PromptOptions::default())
    .await?;
```

Summarization uses `models.text.cheapest` for the selected connection. Agents can also choose `TextModelTier::Smartest`, which uses `models.text.smartest`. For presets, set `OPENAI_MODEL_CHEAPEST` and `OPENAI_MODEL_SMARTEST` or use the same suffixes with the preset’s model variable. An unset tier uses the connection’s default model. An explicit model takes precedence over a tier.

## Image attachments {#prompt-images}

```rust
use openrust_ai::{Agent, ImageAttachment, agent};

let photo = ImageAttachment::from_storage("photos/sample.png", None).await?;
let response = agent("Describe the scene.")
    .with_attachments([photo])
    .prompt("What can you see?")
    .await?;
```

Read an uploaded image with `ImageAttachment::from_upload(&file)`, a local file with `ImageAttachment::from_path(path).await`, or raw bytes with `ImageAttachment::from_bytes(bytes)`. Supply the attachments through `Agent::attachments` on a named agent or `with_attachments` on an anonymous agent.

The selected model must support image input. OpenAI Responses, Chat Completions, Anthropic Messages, and Gemini each use their native image format. The SDK accepts PNG, JPEG, and WebP, with at most 16 attachments and less than 50 MB of raw images per prompt. Provider limits also apply. Attachments can accompany text or be the only input. They travel with the current turn and its tool steps.

### Document attachments {#document-attachments}

Load a PDF, UTF-8 text file, or Markdown file with `DocumentAttachment`. It supports `from_bytes(filename, bytes)`, `from_upload(&file)`, `from_path(path).await`, and `from_storage(path, disk).await`. Wrap mixed files in `Attachment` to keep them in the order you supply.

```rust
use openrust_ai::{Agent, Attachment, DocumentAttachment, ImageAttachment, agent};

let report = DocumentAttachment::from_storage("reports/quarterly.pdf", None).await?;
let chart = ImageAttachment::from_storage("reports/chart.png", None).await?;
let response = agent("Review the quarterly report.")
    .with_attachments([Attachment::from(report), Attachment::from(chart)])
    .prompt("Summarize the results.")
    .await?;
```

Use a document-capable model. Responses, Anthropic Messages, and Gemini accept these three document formats. Chat Completions accepts PDF only. Documents and images share the per-prompt count and size limits.

Use `Message::user_with_attachments(text, attachments)` with `with_messages` to supply attachments on a specific earlier user message. The current turn and its history share the attachment limits of 16 files and less than 50 MB of raw data. Read the files through `Message::attachments` in Rust. The standard JSON representation of `Message` contains the role and text.

## Agent tools {#agent-tools}

Implement `Tool` with a name, description, JSON Schema, and asynchronous `handle` method. Use `ToolRequest::validate` to apply framework validation rules or `decode` to read arguments into a Rust type. The tool receives an ID for the provider call and a separate ID for its execution.

```rust
let response = agent("Check the catalog before answering.")
    .with_tools(vec![std::sync::Arc::new(LookupInventory)])
    .prompt("How many units are available?")
    .await?;
let answer = response.text;
```

Agent tools work with buffered and streaming Chat Completions, Responses, Anthropic Messages, and Gemini GenerateContent. Claude and Gemini receive their original model content again with the tool results so the provider can verify its signatures. The SDK streams text as it arrives, then emits the completed tool call and its result before the next model step. The default SSE, Vercel UI, and AG-UI formats carry these tool events. The Agent sends results back with their call IDs and exposes `tool_calls` and `tool_results` on the response. Use `with_max_steps(n)` to limit model steps. Tool execution stops on the last step, and any calls proposed in that step appear as failed results.

### Tool execution events {#tool-execution-events}

Listen to `InvokingTool`, `ToolInvoked`, and `ToolFailed` through the Event facade. The events share the Agent invocation ID and a tool invocation ID for the handler run. `event.invocation.call` contains the tool name, provider call ID, and actual arguments, including edits made during approval. The terminal event carries the result or typed error and the handler duration. Pending, rejected, and skipped calls do not run the handler or dispatch execution events.

### Choose a tool {#tool-choice}

Use `with_tool_choice` on an anonymous Agent or `Agent::tool_choice` on a named Agent. `Auto` lets the model choose, `None` forbids tool calls, and `Required` requires at least one tool call. `ToolChoice::tool(name)` selects one registered tool. Required and named choices apply to the first step. Subsequent steps can use the result and answer normally.

```rust
use std::sync::Arc;
use openrust_ai::{Agent, ToolChoice, agent};

let response = agent("Check inventory before answering.")
    .with_tools(vec![Arc::new(LookupInventory)])
    .with_tool_choice(ToolChoice::tool("lookup_inventory"))
    .prompt("Is this item in stock?")
    .await?;
```

### Similarity search tool {#similarity-search}

`SimilaritySearch::using_model` converts a tool’s search text into a vector and queries an Eloquent model, returning document fields. Use `using_model_with` to add your application’s query constraints or `using` to supply an async search function. Pass `rerank` a function that extracts text from each result and an optional limit to rank the candidates with your configured reranking connection.

The default tool and `query` descriptions use the current locale when the schema is generated. Override these phrases with `similarity_search.description` and `similarity_search.query` in `lang/vendor/ai/<locale>/tools.json`. An explicit `with_description` is used as provided.

```rust
use std::sync::Arc;
use openrust_ai::{Agent, SimilaritySearch, agent};

let search = SimilaritySearch::using_model::<PolicyDocument>("embedding", 0.6, 15)?;
let response = agent("Search the policy documents before answering.")
    .with_tools(vec![Arc::new(search)])
    .prompt("When can I return an order?")
    .await?;
```

### Use an agent as a tool {#agent-as-tool}

Wrap an agent with `AgentTool::new(your_agent)` and pass it to the parent like any other tool. The tool uses the child type name by default and accepts a required `task` string. Implement `CanActAsTool` and call `into_tool()` to set the name and description explicitly. Use `with_structured_output()` on a child implementing `HasStructuredOutput` to return its output as a JSON string within the tool result.

The child uses its own instructions, model and provider. The parent sends the task only. The child's response is returned when it completes, including when the parent is streaming.

The default description and the `task` field help are translated when the tool schema is generated, using the current application locale and its configured fallback. Override individual phrases in `lang/vendor/ai/<locale>/tools.json` under `agent.description` and `agent.task`. Use `:agent` in the description to insert the tool name.

### MCP client tools {#mcp-tools}

Use a connected `rmcp` client to discover the tools your application wants to expose. Pass its peer and the selected definition to `McpTool::new`. The application manages the MCP connection, authentication, and transport. The model sees the tool name with a `mcp_tools_` prefix, and OpenRust sends the original name and arguments to MCP. When an input schema cannot be represented, the model sees an empty parameter object. The MCP server still receives the arguments supplied by the model.

```rust
use std::sync::Arc;
use openrust_ai::{McpTool, agent};

let tool = McpTool::new(client.peer().clone(), definition)?;
let assistant = agent("").with_tools(vec![Arc::new(tool)]);
```

Use `with_approval` to apply an application policy to the tool call. `annotations()` returns the hints published by the MCP server.

For Streamable HTTP, enable `transport-streamable-http-client-reqwest` on the application’s `rmcp` dependency and connect with `StreamableHttpClientTransport`. Reuse the connected peer across Agent calls when they share the same MCP session.

To expose an application-owned MCP server tool directly to an Agent, pass its definition and async handler to `McpServerTool::new`. The handler receives `CallToolRequestParams` and returns `AiResult<CallToolResult>`. The Agent uses the tool’s declared name and can apply the same approval policy. An input schema that cannot be represented returns `AiError::InvalidSchema` when creating the adapter.

### Skills {#agent-skills}

Use `Skill::from_directory` to open a directory with `SKILL.md`. YAML metadata supplies the skill name and description, and the Markdown body supplies the instructions. Use `Skill::new` to define a skill in Rust and add any inline resources to its `files`.

Use `with_skills` for an anonymous Agent or implement `Agent::skills` for a named Agent. Sources can be a `Skill`, a directory of skill folders, or a resolver. A resolver runs when a real call prepares its tools. When the Agent also registers a `LoadSkill`, OpenRust merges its declared skills into that tool.

The model calls `load_skill` with `name` to read the instructions and file list. Add a relative `path` to read a bundled UTF-8 file up to 256 KiB. The tool's prompts use the application locale.

Use `LoadSkill::new` to register resolved skills directly. `LoadSkill::from_sources([])` discovers skills under the application's `resources/skills` directory.

```rust
use openrust_ai::{Skill, agent};

let skill = Skill::from_directory("resources/skills/catalog")?;
let assistant = agent("").with_skills(skill);
```

### Tool approval policy {#tool-approval}

Implement `Tool::should_request_approval` to request approval for selected arguments. When the invocation has no resumable approval context, the SDK returns `AiError::ApprovalNotResumable` before executing any tool in the step. The buffered error carries the pending call IDs, tool names, arguments, and reasons.

```rust
use openrust_ai::{Approval, ToolRequest};

impl Tool for TransferFunds {
    fn should_request_approval(&self, request: &ToolRequest<'_>) -> Option<Approval> {
        let amount = request.get("amount")?.as_u64()?;
        (amount > 100).then(|| Approval::new(Some("Confirm this amount.".into())))
    }
}
```

### Resume a conversation after tool approval {#resume-tool-approval}

`SimilaritySearch`, `AgentTool`, `McpTool`, and `McpServerTool` accept `require_approval(Some(reason))` to pause before execution and include the reason in the approval request. Use `require_approval(None)` to request approval without a reason. Call `without_approval()` to clear the requirement.

On either MCP adapter, `with_approval` can decide whether to pause using the current tool arguments. Each approval configuration call replaces the previous policy for that tool instance.

Publish the AI migrations with `./artisan vendor:publish --tag=ai-migrations`, rebuild the application to register the migration files, and run `./artisan migrate --force`. An agent that implements `RemembersConversations` can use `prompt_with_approvals` to pause before running any tool in the current batch.

```rust
use openrust_ai::{ApprovalResponse, Decision, RemembersConversations};

let result = agent
    .for_participant(participant.clone())
    .prompt_with_approvals(prompt, Default::default())
    .await?;

if let ApprovalResponse::Pending(pending) = result.response {
    let conversation_id = result.conversation_id;
    let approval_id = pending.id;
    // Resume after the authenticated participant submits their decisions.
    let _result = agent
        .r#continue(conversation_id, participant)
        .resume_approval(&approval_id, Decision::approve_all())
        .await?;
}
```

Use `result.response.has_pending_approvals()` to check whether a buffered conversation response contains tool calls awaiting approval. After approval completes, `ApprovalResponse::Completed(response)` contains a boxed `AgentResponse`. Read `response.steps` from it.

Keep the conversation ID and approval ID. For the same authenticated participant and agent, use `pending_approvals_for` to reload the requests before showing them to the user. Call `resume_approval` with a decision for each request. `Decisions::new` accepts per-call approval, rejection or edited arguments and can apply a default to the remaining requests.

Rejecting with `Decision::reject(None)`, boolean `false`, or a blank result ends the turn after saving the approval decisions and completed tool results. The resumed call incurs zero model usage. Pass a nonempty result if the model should continue based on the rejection, for example `Decision::reject(Some("The user requested the original amount.".into()))`. Tools explicitly approved in the same batch still run.

`ToolResult.denied` marks a rejected approval. `ToolResult.failed` marks an execution failure. `successful()` checks both flags and `error()` returns the result text for an unsuccessful call. Vercel streams emit `tool-output-denied` for a rejection. AG-UI reports it in `metadata.denied` on the tool result. To construct a tool result, use `ToolResult::new(id, name, result)` and set the applicable flag.

`ToolResult.arguments` contains the arguments used for the call, including any approved edits. For rejected calls it contains the proposed arguments. Old records without this field deserialize with an empty map.

A Responses function call with distinct item and call IDs exposes the item ID as `ToolCall.id` and the call ID as `result_id`. Submit approval decisions using the ID returned in the approval request. Provider replies and history replay use `result_id` when present.

When a turn pauses for approval, history immediately shows its user message and a `paused` assistant message. After approval, the SDK saves the tool results on that assistant message. The message keeps its ID through further pauses, completion, or failure. The original user message retains its attachment references.

Resuming approval saves the step’s tool results before the next model request. Call `approval_results_for` with the same participant, agent, conversation, and approval ID to read the saved results while the turn is active. After completion, read them from conversation history. If the resuming process exits before it finishes, the saved results remain available and duplicate approval calls are rejected to prevent repeating tools.

With `Decision::edit`, the tool runs with the approved arguments. The approval checkpoint saves the edit with its result, and the response and conversation history retain the executed arguments. When replay requires native reasoning blocks for the same connection and model, the SDK preserves the original blocks and supplies the actual tool results. Generic replay uses the edited arguments.

The SDK verifies participant, agent and provider connection before resuming. Only one request can claim a pending batch. The current approval window is 24 hours. A failed or interrupted request after claiming approval may already have executed a tool. The SDK does not automatically replay it. If the next model call fails after the tool ran, the SDK saves the completed tool results to the failed turn and settles the approval. Approval checkpoints preserve current and historical pictures and documents through private file references. Resuming verifies the participant, Agent and connection before loading the files.

For streamed text, start with `stream_with_approvals` and pass the result through your usual SSE response adapter. The SDK saves the checkpoint before sending the approval event. The default `tool_approval_request` event carries `conversation_id` and `approval_id`. Vercel sends the batch IDs in `data-tool-approval` and one `tool-approval-request` per call. AG-UI sends the IDs in each interrupt's metadata. Submit the decisions with `resume_approval` to continue the conversation and receive the buffered result.

To continue with streaming, call `resume_approval_stream(&approval_id, decisions)` and return the result through your SSE adapter. The stream sends the saved tool results first, then delivers model deltas. If another step requires approval, it uses the same approval ID. The final frame follows successful conversation persistence, which retains steps and usage from before and after the pause.

When your application renders an approval error, its display message follows the current locale. Override individual messages in `lang/vendor/ai/<locale>/errors.json` under `approval`. Match the `AiError` variant when choosing an HTTP status or handling a retry.

Listen to `openrust_ai::events::ToolApprovalRequested::NAME` for a stored approval request and `ToolApprovalResolved::NAME` for saved resolution results. The typed events carry the conversation, participant, agent type, invocation and approval identifiers. The resolved event carries the tool results for that approval batch.

## Queued agents {#queued-agents}

For anonymous Agents, call `agent(...).queue(...)` or `agent(...).with_schema(schema).queue(...)`. Register callback names in both the application and the worker with `AnonymousAgent::register_queue_then` and `AnonymousAgent::register_queue_catch`. A named Agent with `HasStructuredOutput` uses `queue_structured` or `queue_structured_with`. Anonymous jobs preserve serializable settings and history. Configure the same private `local` disk for the application and worker to restore current and historical attachments. Dispatch rejects local tools, skills, and middleware.

Implement `QueueableAgent` on a named Agent that derives `Serialize` and `Deserialize`. Give it a stable `QUEUE_JOB` name. Register it in the application service provider’s `boot` method with `TicketAgent::register_queue(queue.as_ref())`, where `queue` is the application’s `QueueManager`.

```rust
use openrust_ai::Agent;

let delivery = agent.queue("Summarize the latest conversation")
    .on_connection("database")
    .on_queue("ai")
    .then("persist")
    .catch("record_failure")
    .dispatch()
    .await?;
```

Define `queued_then` and `queued_catch` to resolve callback names to typed functions. A success callback receives the restored Agent and its `AgentResponse`. A failure callback receives the Agent and the terminal queue error. The queue uses its normal retries and backoff. Make callback side effects idempotent because the queue may redeliver a job. Credentials come from the worker’s named provider configuration.

### Broadcast streamed events {#broadcast-agents}

Call `broadcast_now` to publish each event immediately, or `broadcast` to enqueue delivery through the framework. Both return a stream, so consume it or return `to_response()` to start delivery. Use a private channel for user data and authorize subscriptions with the application’s channel rules.

```rust
use openrust::broadcasting::PrivateChannel;
use openrust_ai::Agent;

let channel = PrivateChannel { name: format!("tickets.{ticket_id}") };
let stream = agent.broadcast_now("Summarize this ticket", [channel.into()]).await?;
let response = stream.to_response();
```

Use `broadcast_on_queue` to generate and publish the stream in a worker. Read `invocation_id()` before dispatch to correlate client events. Success callbacks receive the combined text, usage across all model steps, tool outcomes, and each step’s metadata. A terminal error emits `stream_failed` with the same invocation ID. The worker defaults to one attempt for a broadcast because subscribers may have already received some events.

An Agent can override `without_broadcasting` to exclude event types from delivery while keeping them in the HTTP stream. Immediate delivery failures are logged. The broadcaster’s payload limits still apply.

## Generate an Agent or tool {#generators}

```shell
./artisan make:agent CatalogAgent
./artisan make:agent Products/StockAgent --structured
./artisan make:tool LookupInventory
./artisan make:agent-middleware CheckInventory
./artisan vendor:publish --tag=ai-stubs
```

Agents and tools are generated under `app/ai/agents` and `app/ai/tools`. Declare the generated modules in their parent Rust modules and recompile. Add `--force` to replace an existing generated file. Use the published files in `stubs/` to customize the templates.

Declare reusable middleware with `Agent::middleware`, or pass it to an anonymous Agent using `with_middleware`. For each generation step, `PendingStep` exposes the selected model, step number, previous steps and usage. Call `next.run(step)` to continue. Use `with_model`, `with_instructions` and `only_tools` to change that step.

Use `step.with_max_tokens(Some(512))` to set the output token limit for the current step, or `step.with_max_tokens(None)` to use the provider's default behavior for that step.

Use `step.with_tools(tools)?` to replace the application tools for the current step. Supply a `Vec<Arc<dyn Tool>>`, or an empty vector to disable all application tools. Later steps start with the Agent's tools. If the step pauses for approval, each tool waiting to run must come from the Agent's registered tools so it can be recovered after a restart.

To select tools for the entire invocation, implement `Agent::resolve_tools` or set `with_tool_resolver` on an anonymous Agent. The resolver receives the declared tools after skill loading is configured. Its return value supplies the tools for each step unless middleware replaces them.

Implement `handle` for buffered calls and `handle_stream` for streaming calls. The generated middleware stub includes both. In `handle_stream`, `NextStreamStep::run` returns a `StepResult` that keeps the upstream stream live. Use `StepResult::then` to inspect the terminal response or `StepResult::from_response` to supply a response from middleware. A middleware that defines only `handle` returns `StreamingMiddlewareNotSupported` on a streaming call.

Call `result.response().await` to inspect a complete step before returning it. This buffers that step and preserves its events for the caller. Return `StepResult::stop()` before `next.run` to end the stream with a cancellation status. The response retains the steps and usage already produced.

Use `with_middleware(vec![Arc::new(Stop::when(|step: &PendingStep<'_>| !step.is_first_step()))])` to stop an Agent after its first model request. Import `Stop` and `PendingStep` from `openrust_ai`. `Stop::new`, `Stop::when`, and `Stop::unless` accept a boolean or a step predicate. `unless` stops when its condition is false.

Stopping skips the pending model request. Stopping before the first step leaves the steps and usage empty and skips conversation persistence. Stopping later preserves completed tool results and usage. A stream ends with reason `cancelled`. When a stop leaves structured generation without a final object, the buffered result has an empty `structured` map and retains any completed steps. Custom buffered middleware can return `StepResponse::stop()` before calling `next.run`.

### Testing Agents {#agent-fake}

Use `SupportAgent::fake` to supply an ordered list of strings, or `SupportAgent::fake_with` to return a result based on the `RecordedPrompt`. A callback can return text, a JSON object, or a complete `AgentResponse` using `.into()`. The Fake records each invocation once for `assert_prompted` and `assert_prompted_times`, including callbacks that return an error. The callback runs for each model step and sees the model selected by middleware plus any preceding tool results in `prompt.steps`. A fake model response that requests a registered tool goes through the normal tool handler. A streamed response keeps the supplied model, usage, public reasoning, citations, and tool outcomes.

Use `SupportAgent::fake_responses` for an ordered list that mixes text, JSON objects, full responses, and `ToolCall` values. An empty or exhausted sequence supplies a sample for a structured prompt. The sample follows declared properties, enum values, defaults, sizes, and numeric bounds. Enable `prevent_stray_prompts(true)` to require a supplied result for each model step.

Use `SupportAgent::assert_queued`, `assert_not_queued`, and `assert_never_queued` to check dispatched prompts. Queued prompts and executed prompts have separate records. A separately started Worker uses its own application’s Fake registration.

## Embeddings {#embeddings}

Set `AI_EMBEDDINGS_PROVIDER=openai` and `OPENAI_EMBEDDING_MODEL` to the model ID from your provider. The SDK sends text inputs as a batch and orders the vectors by the original input index.

```rust
use openrust_ai::Embeddings;

let response = Embeddings::r#for(["Shipping", "Returns"])?
    .generate()
    .await?;
let vectors = response.embeddings;
```

Use `with_providers` with ordered `ProviderTarget` values to try backup embedding connections after a retryable provider error. Each target can specify its own model. `generate_with` and `queue_with` select a single connection when given an explicit provider or model.

Use `with_provider_options(connection, options)` to send extra fields with a named text embedding connection. OpenAI-compatible requests accept fields such as `user`, and Gemini applies these fields to each batch entry, such as `taskType` for `gemini-embedding-001`. The SDK preserves the model, input, vector dimensions and response encoding. Both cache modes distinguish option values, and queued jobs restore the options for each connection.

For mixed text and media, call `Embeddings::generate_multimodal_with_options(provider, prompt, Some(&options))`. Gemini adds the supplied fields to each batch entry. Set vector dimensions on `MultimodalEmbeddingsPrompt`.

For OpenAI-compatible and Gemini text embeddings, use `with_headers(connection, headers)?` with a `BTreeMap<String, String>`. For Gemini multimodal embeddings, call `Embeddings::generate_multimodal_with_headers`. Call headers replace matching connection headers, and text vector caches distinguish their values. Queued text jobs store these values in the job payload. Set credentials on the named connection.

Queue text embeddings with `queue()` or `queue_with(provider, model)`, then call `dispatch().await`. The job preserves input order, dimensions, timeout, and cache settings. Register named callbacks in both the producer and Worker with `Embeddings::register_queue_then` and `Embeddings::register_queue_catch`. Use `assert_queued`, `assert_not_queued`, and `assert_nothing_queued` with an Embeddings Fake to inspect dispatches.

Use `response.len()` to count vectors, `response.first()` to borrow the first vector, or `for vector in &response` to iterate in input order. Iterating over the response by value moves out its vectors.

Use `dimensions(n)` when the selected model supports explicit dimensions. For an OpenAI-compatible connection, configure its `models.embeddings` before using it for embeddings. To publish a vector model through `POST /v1/embeddings`, map its public name and set `"endpoints": ["embeddings"]` on that mapping. Grant the alias to the client Key as with a text model.

A published Bedrock embedding model uses the same `/v1/embeddings` endpoint. Cohere Embed accepts a string or a batch of strings at the model's native vector size. Titan Text Embeddings V2 accepts a string or up to 2048 strings, with 256, 512, or 1024 dimensions. The gateway sends one AWS request per input, returns vectors in input order, and reserves the batch budget before sending. If a request in the batch fails, the gateway returns an error and records confirmed upstream costs. The failed batch incurs no downstream charge. Both can return float arrays or Base64-encoded little-endian float32 vectors. The gateway includes aggregate `usage` when Bedrock reports input tokens for every call.

Select `cohere`, `jina`, or `voyageai` in `AI_EMBEDDINGS_PROVIDER` to use one of the named retrieval connections. Each shares its API key and base URL with reranking.

| Connection | Embedding model |
| --- | --- |
| `cohere` | `COHERE_EMBEDDING_MODEL` |
| `jina` | `JINA_EMBEDDING_MODEL` |
| `voyageai` | `VOYAGE_EMBEDDING_MODEL` |

Cohere uses its native float embeddings and billed input tokens. Jina uses `retrieval.passage`. Voyage uses the native text API and routes text for `voyage-multimodal-3` and `voyage-multimodal-3.5` to its multimodal endpoint. The original `voyage-multimodal-3` returns 1024 dimensions. For Cohere, requested dimensions are checked against the model output.

For Gemini’s native API, set `AI_EMBEDDINGS_PROVIDER=gemini` and `GEMINI_EMBEDDING_MODEL`. The SDK uses `batchEmbedContents` for text, including one-item batches, and accepts the model ID with or without the `models/` prefix. It preserves input order, passes the requested dimensions and reports input tokens when Gemini supplies them.

For Groq, set `GROQ_API_KEY`, `AI_PROVIDER=groq` and `GROQ_MODEL`. To override the default `https://api.groq.com/openai/v1`, set `GROQ_URL`. The driver supports Chat Completions, SSE, local tool rounds and image input on capable models. A buffered structured request without tools uses native JSON Schema. With tools or streaming, the SDK embeds the schema in the prompt and checks that the final result is a JSON object. For audio transcription, set `AI_TRANSCRIPTION_PROVIDER=groq` and `GROQ_TRANSCRIPTION_MODEL`. Groq returns text, timestamps and reported duration. For speaker diarization, select another transcription connection.

For Amazon Bedrock Converse, set `AI_PROVIDER=bedrock`, `BEDROCK_MODEL`, and your AWS region in `AWS_REGION` or `AWS_DEFAULT_REGION`. You can override the runtime endpoint with `BEDROCK_URL`. Use `AWS_BEARER_TOKEN_BEDROCK`, explicit AWS credentials with an optional `AWS_SESSION_TOKEN`, or an AWS credential chain. The SDK supports ordinary text, conversation history, and inline PNG, JPEG, WebP, PDF, plain text, and Markdown. Set `BEDROCK_MODEL_CHEAPEST` or `BEDROCK_MODEL_SMARTEST` to select a separate model tier. For an assumed role, set `assume_role.arn` on the named connection. Optional settings are `session_name`, `duration_seconds`, and `external_id` inside `assume_role`. The AWS SDK obtains and refreshes the resulting credentials.

Use `Agent::stream` for Bedrock ConverseStream. The SDK reads the native AWS event stream and delivers text and visible reasoning as SSE. It reports the finish reason and token usage from the final metadata. A truncated stream or invalid AWS event produces a stream error, and the configured request timeout also applies while reading events.

To publish a Bedrock model through the gateway, add `chat/completions` to its `endpoints` in `config/ai_gateway.rs`. Clients call `POST /v1/chat/completions` with the published model name. Both JSON and SSE support leading system or developer instructions and text message history. The gateway maps the maximum output token count, temperature, top-p and up to four stop strings to Bedrock. Set `stream_options.include_usage` to `true` for a final usage chunk. The gateway records usage even when that chunk is omitted.

This endpoint supports text and client-side function tools. Send `tools` with optional `tool_choice`, then return each function result as a `tool` message with the original `tool_call_id`. Keep the tool definitions in the follow-up request. Parallel results are grouped into one Bedrock message. If `parallel_tool_calls` is false, the gateway rejects an upstream reply that requests multiple calls. Streamed tool calls are delivered after Bedrock sends complete arguments and final usage.

When a completed Bedrock turn contains signed reasoning, Chat Completions adds `reasoning_replay` to the assistant message or to one SSE delta. Keep that field on the reconstructed assistant message and send the preceding messages unchanged, followed by the tool result or a new user message. The OpenRust SDK handles the field automatically for tool runs. Replay uses the same gateway Key, published model and Bedrock connection. Explicit Bearer or SigV4 credentials retain their existing scope. With the AWS default credential chain, the gateway confirms the caller through STS `GetCallerIdentity`. When AWS refreshes temporary credentials for the same IAM role, the conversation can continue across role sessions. The encrypted state is valid for one hour and can be read by workers that share the application key.

With Responses, set `store` to `false` and send the previous input and output items in order, followed by a new user message or a `function_call_output` item. Retain the returned `reasoning.encrypted_content` exactly as received. Both JSON and SSE carry the reasoning item. You can also request it with `include: ["reasoning.encrypted_content"]`.

User messages can include inline PNG, JPEG or WebP images and PDF, UTF-8 text or Markdown documents. In Chat Completions, send images as `image_url.url` with a Base64 data URL and documents as `file` with `filename` and Base64 `file_data`. In Responses, use `input_image` and `input_file`. Each document message needs a text block. The image detail setting accepts `auto`. The gateway accepts up to 16 attachments across the request, including up to five documents. Each image is limited to 3.75 MB and 8,000 pixels per side, and each document to 4.5 MB. These routes accept inline data.

For structured output, set `response_format.type` to `json_schema` and provide `response_format.json_schema` with a `name`, an object `schema` and optional `description`. If you also publish `responses`, send the same fields in `text.format` alongside `type: "json_schema"`. Both JSON and SSE map to Bedrock’s native schema enforcement. Use a model that supports structured output and set `additionalProperties: false` on every object in its schema. Bedrock requires an explicit schema for this route and returns a validation error for unsupported schemas. The gateway allows 120 seconds for this mode to accommodate initial schema compilation.

Bedrock supports local functions configured with `with_tools` in both Converse and ConverseStream. The SDK retains the original tool IDs and replays provider-signed reasoning with the tool result in the next step. Set `ToolChoice::Required` or `ToolChoice::tool` only on models that support the corresponding Bedrock tool choice. Streamed tools execute after the complete stop and usage events arrive.

With the AWS default credential chain, the SDK confirms the caller through STS `GetCallerIdentity`. Another application process can approve a pending tool or continue a conversation with its saved signed tool steps using the same Bedrock connection, model, and IAM role. Temporary credentials can rotate within the same role. Approval recovery rejects the request before running any tool if the caller changes or cannot be verified. Signatures and redacted reasoning stay in the internal replay state. Explicit Bearer or SigV4 credentials follow their existing replay rules.

Bedrock supports `with_schema` for ordinary and streamed calls. The SDK sends the schema in a dedicated tool definition and treats its arguments as the final JSON response. With local functions, it allows them on earlier steps and selects the schema tool on the final step. For models that reject forced tool selection, it sends the schema as a system instruction and checks that the final text decodes to a JSON object.

For Bedrock text embeddings, set `AI_EMBEDDINGS_PROVIDER=bedrock` and `BEDROCK_EMBEDDING_MODEL=amazon.titan-embed-text-v2:0`, then use `Embeddings::for` (`Embeddings::r#for` in Rust). Titan sends one input per request and defaults to 1024 dimensions. Use `.dimensions(256)` or `.dimensions(512)` with Titan V2 when your vector index requires that size. Cohere Embed models send the inputs in one request as `search_document` and use the model's native vector size.

For Bedrock reranking, set `AI_RERANKING_PROVIDER=bedrock` and `BEDROCK_RERANKING_MODEL=cohere.rerank-v3-5:0`. Call `Reranking::of(documents)?.limit(3).rerank(query).await?`. Results contain the zero-based index and relevance score in the order returned by the provider. To return the original records in ranked order, use `Reranks` on a `Collection`.

For Bedrock text-to-image generation, set `AI_IMAGE_PROVIDER=bedrock` and `BEDROCK_IMAGE_MODEL=stability.stable-image-core-v1:1`, then call `Image::of(prompt)?.portrait().generate().await?`. The driver supports Titan Image Generator and Stability Stable Image models that use Bedrock's `images` response. AWS retired Nova Canvas on September 30, 2026. The driver retains its request mapping for compatible backends. Use `square`, `portrait`, or `landscape` to choose the aspect ratio. Save the generated image to a configured disk with `store` or `store_as`. To edit using a reference image, select a driver that supports image attachments.

Run `./artisan ai:models bedrock` to discover regional foundation models and active inference profiles. Discovery uses the configured Bedrock bearer key or the AWS IAM credential chain. The credential must allow `bedrock:ListFoundationModels` and `bedrock:ListInferenceProfiles`. Set `BEDROCK_CATALOG_URL` to override the Bedrock control-plane address separately from the inference address. If one listing fails, the command still shows models from the other listing and configured text model IDs, along with the discovery error. Discovery leaves your selected model to application configuration.

For xAI text, set `AI_PROVIDER=xai`, `XAI_API_KEY`, and `XAI_MODEL`. Override the default `https://api.x.ai/v1` with `XAI_URL`. Use `XAI_MODEL_CHEAPEST` and `XAI_MODEL_SMARTEST` for model tiers. The connection uses native Responses with SSE, structured output, local function calls, and image input on supported models. Local tool rounds carry encrypted reasoning in the request when the provider returns it. Run `./artisan ai:models xai` to see discovered and configured models.

With the native xAI connection, SDK usage and the gateway ledger count reasoning tokens once in the output total and keep the reasoning count available separately. If xAI also reports a total, the accounting checks whether the output count already includes reasoning. Native gateway responses retain the upstream usage fields on the wire.

Native xAI reports actual charges in USD ticks. Read `response.usage.cost_in_usd_ticks` for text or `response.usage.tokens.cost_in_usd_ticks` for images. One US dollar equals 10¹⁰ ticks. A buffered multi-step Agent response totals the charges when every step reports one. With gateway billing enabled, `./artisan ai:gateway:usage:list --billing` shows final native Responses charges in `reported_cost_usd`, alongside the configured rate calculation and downstream receivable. A conflicting invoice appears as `actual.state=conflicting_evidence`. The gateway billing migration includes this column.

Read xAI Responses search counts from `usage.xai_search_usage` in a buffered response, an individual tool step, or a terminal stream event. Each combined count is available when every step reports that field.

For provider-side tools on xAI, pass `ProviderTool::options` to `with_provider_options` for the connection. Available choices are `WebSearch` with up to five allowed domains, `CodeExecution` in the provider sandbox, and `FileSearch` over existing xAI collections. Use the collection IDs as `vector_store_ids`. The provider executes these tools, and the same agent can also run local functions configured through `with_tools`.

```rust
use openrust_ai::{ProviderTool, agent};

let assistant = agent("").with_provider_options(
    "xai",
    ProviderTool::options([
        ProviderTool::WebSearch {
            allowed_domains: vec!["example.com".into()],
        },
        ProviderTool::FileSearch {
            vector_store_ids: vec!["collection-id".into()],
            max_num_results: Some(10),
        },
    ]),
);
```


For a Gemini GenerateContent connection, enable Google Search with `ProviderTool::options([ProviderTool::WebSearch { allowed_domains: vec![] }])` and pass the options to `with_provider_options` for that connection. Choose a model that supports Google Search. The SDK rejects an explicit domain list for this tool. Read the reported queries and sources in `Step::provider_tool_results` for buffered responses or `ProviderToolResult` events for streaming responses. `server_tool_calls` counts the non-blank queries in the supplied list. Actual charges come from the provider’s billing records.

Gemini Interactions connections also accept these options. The result ID matches the provider’s search call ID, and text citations carry the offsets supplied by Gemini. Search suggestions are available as returned HTML in `search_results`. Exact billed query counts and charges come from Gemini billing records.

For Mistral’s native API, set `MISTRAL_API_KEY`, `AI_PROVIDER=mistral` and `MISTRAL_MODEL`. Override the base URL `https://api.mistral.ai/v1` with `MISTRAL_URL`. List models with `./artisan ai:models mistral`. Native chat supports buffered and SSE responses, structured output, tool rounds, images and document parts. The SDK separates reasoning chunks from answer text. For embeddings, set `AI_EMBEDDINGS_PROVIDER=mistral` and `MISTRAL_EMBEDDING_MODEL`. The SDK requests the model’s native vector size and validates any dimensions you specify.

For the native Ollama SDK connection, set `AI_PROVIDER=ollama` and `OLLAMA_MODEL`. The default is `http://127.0.0.1:11434`. Override it with `OLLAMA_URL` and set `OLLAMA_API_KEY` for an authenticated proxy. The catalog uses `/api/tags`. Chat, structured output, and tool rounds use `/api/chat`, with both buffered and native NDJSON streaming responses. The SDK emits text and reasoning incrementally and executes tools only after the upstream sends a complete step. Set `AI_EMBEDDINGS_PROVIDER=ollama` and `OLLAMA_EMBEDDING_MODEL` to use `/api/embed`.

To publish a native Gemini embedding model, set its mapping to the Gemini connection and specify `"endpoints": ["embedContent", "batchEmbedContents"]`. The authorized model appears under `/v1beta/models`. Send Google-format requests to `POST /v1beta/models/{alias}:embedContent` or `POST /v1beta/models/{alias}:batchEmbedContents` with `x-goog-api-key`. When a request includes a model name in its body, it must match the published alias. The gateway substitutes the configured upstream model and accepts inline input.

Call `cache(Some(600), None)` to cache embeddings for 600 seconds. The configuration under `ai.caching.embeddings` defines the default lifetime, the cache store and whether to enable caching for all SDK calls. Individual caching reuses each vector across batches and sends only misses to the provider. Pass `Some(false)` as the second argument to cache the full, ordered batch. Use `cache(Some(0), None)` to bypass caching for an individual call. Usage on a partial hit reflects the inputs sent upstream.

### Search vectors using text {#querying-embeddings}

Import `ToEmbeddings` to generate one vector from a string. The query builder and Eloquent can also embed search text through the configured SDK connection. For PostgreSQL, enable pgvector and use a vector column with the same dimensions as the embedding model.

```rust
use openrust::{database::Db, support::Str};
use openrust_ai::ToEmbeddings;

let embedding = Str::of("return policy").to_embeddings().await?;
let documents = Db::table("documents")?
    .where_vector_similar_to_text("embedding", "return policy", 0.8, true)
    .await?
    .get_rows()
    .await?;
```

Both paths use the cache settings under `ai.caching.embeddings`. An application that registers its own database embedding provider can keep using it.

### Testing embeddings {#embeddings-fake}

Register `Embeddings::fake` with one vector batch per expected generation. Use `fake_with` to build the vectors from the recorded request. A Fake with an empty sequence generates unit vectors when you specify a dimension. Turn on `prevent_stray_embeddings(true)` to require a scripted response for every call.

```rust
let fake = Embeddings::fake([vec![vec![0.5, 0.2]]])?;
fake.prevent_stray_embeddings(true);
let result = Embeddings::r#for(["Shipping"])?.dimensions(2).generate().await?;
Embeddings::assert_generated(|call| call.inputs == ["Shipping"]);
```

Faked calls are recorded by the SDK and do not contact the provider or write to the configured embeddings cache.

## Reranking {#reranking}

Set `AI_RERANKING_PROVIDER` to choose the default connection, then fill in its API key and the reranking model ID.

| Connection | Base URL | URL override | API Key | Model ID |
| --- | --- | --- | --- | --- |
| `cohere` | `https://api.cohere.com/v2` | `COHERE_URL` | `COHERE_API_KEY` | `COHERE_RERANK_MODEL` |
| `jina` | `https://api.jina.ai/v1` | `JINA_URL` | `JINA_API_KEY` | `JINA_RERANK_MODEL` |
| `voyageai` | `https://api.voyageai.com/v1` | `VOYAGE_URL` | `VOYAGE_API_KEY` | `VOYAGE_RERANK_MODEL` |
| `openrouter` | `https://openrouter.ai/api/v1` | `OPENROUTER_URL` | `OPENROUTER_API_KEY` | `OPENROUTER_RERANK_MODEL` |

```rust
use openrust_ai::Reranking;

let result = Reranking::of(["Shipping", "Exchanges", "Returns"])?
    .limit(2)
    .rerank("How do I return an item?")
    .await?;
```

Set ordered `ProviderTarget` values with `with_providers` to try backup reranking connections after a retryable provider error. Each target can select its own model. Explicit provider or model arguments to `rerank_with` select a single connection.

Use `result.first()` to borrow the top-ranked result, `result.len()` to count the results, or `for ranked in &result` to iterate in ranking order.

Results keep the provider’s ranking order. Each `index` points to the document’s original position, so you can select the ranked items from the input collection.

Import `Reranks` to call `collection.rerank(|item| item.title.clone(), query).await?`. The result contains the original items in ranked order. Use `rerank_with` and `RerankingOptions` to change the result limit, timeout, connection, or model.

Use `Reranking::fake([])?` to generate a fake ranking without an outbound request. Supply scripted results or use `Reranking::fake_with` for a callback. Assert calls with `assert_reranked`, `assert_not_reranked`, or `assert_nothing_reranked`. Call `prevent_stray_rerankings(true)` on the fake to reject unconfigured responses.

## Cohere, OpenRouter, and Azure OpenAI presets {#additional-provider-presets}

Set a named Messages connection’s `driver` to `anthropic` and `auth` to `bearer` when the upstream uses Bearer authentication. Use `key_env` to reference the credential and set the versioned base URL, such as `https://api.moonshot.ai/anthropic/v1` for Kimi Messages.

For Cohere text generation, set `AI_PROVIDER=cohere-chat`, `COHERE_API_KEY`, and `COHERE_CHAT_MODEL`. This preset uses Cohere's Chat Completions compatibility endpoint for buffered and streamed text. Use `COHERE_CHAT_URL` to override the endpoint. The `cohere` preset uses the native API for embeddings and reranking.

For OpenRouter media, set `OPENROUTER_API_KEY` and select an appropriate model for each operation.

- Set `AI_IMAGE_PROVIDER=openrouter` and `OPENROUTER_IMAGE_MODEL` for a model on the Image API. `Image` uses `/api/v1/images` and accepts inline reference images on capable models. It reads inline Base64 output.
- Set `AI_AUDIO_PROVIDER=openrouter` and `OPENROUTER_AUDIO_MODEL` for speech synthesis. Choose a voice and format supported by the selected model.
- Set `AI_TRANSCRIPTION_PROVIDER=openrouter` and `OPENROUTER_TRANSCRIPTION_MODEL` for multipart transcription. The SDK preserves reported duration and token counts. Requests for speaker diarization return a configuration error.

For Azure OpenAI, set `AZURE_OPENAI_URL` to the resource URL or its full `/openai/v1` endpoint and provide `AZURE_OPENAI_API_KEY`. Set `AI_EMBEDDINGS_PROVIDER=azure` with `AZURE_OPENAI_EMBEDDING_DEPLOYMENT` for embeddings, or `AI_IMAGE_PROVIDER=azure` with `AZURE_OPENAI_IMAGE_DEPLOYMENT` for image generation and edits. Dimension overrides and reference image edits depend on the deployed model.

## Image generation {#images}

Select a connection and an image model. For OpenAI, use the existing `OPENAI_API_KEY` and optional `OPENAI_URL` override.

```dotenv
AI_IMAGE_PROVIDER=openai
OPENAI_IMAGE_MODEL=gpt-image-1.5
```

```rust
use openrust_ai::Image;

let response = Image::of("A watercolor pear")?.square().quality("high").generate().await?;
let path = response.store_as("generated", "pear.png", None).await?;
```

Use `square()`, `portrait()` or `landscape()` for standard sizes. Use `size()`, `quality()` or `timeout()` to set request options. To edit an image, pass `ImageAttachment::from_bytes` or load one from a Storage disk with `ImageAttachment::from_storage`, then call `attachments()` before `generate()`.

OpenAI and OpenAI-compatible connections that implement the Images API can return inline PNG, JPEG, or WebP. Add `models.images` to enable this capability on a compatible connection. Read MIME type and bytes through `first_image()`, or save them with `store` and `store_as`. Use `store_publicly` or `store_publicly_as` to request public visibility from the selected disk.

For Gemini image generation and edits, set `AI_IMAGE_PROVIDER=gemini` and `GEMINI_IMAGE_MODEL` to an image-capable model. The connection uses `GEMINI_API_KEY` and accepts a `GEMINI_URL` override. The SDK calls the Interactions API. Set an aspect ratio with `size("16:9")`, or use `square()`, `portrait()` or `landscape()`. Quality values `low`, `medium` and `high` map to `1K`, `2K` and `4K`, subject to model support. The response includes each returned image and any reported image token counts.

For xAI, set `AI_IMAGE_PROVIDER=xai`, `XAI_API_KEY`, and `XAI_IMAGE_MODEL`. The connection accepts a `XAI_URL` override. Use the same `Image` entry point for generation and edits with up to five reference images. Set an aspect ratio with `size("16:9")`. Quality values `low`, `medium`, and `high` request `1k`, `2k`, and `2k` resolution respectively.

Use `Image::fake([])?` to return placeholder bytes, or supply an `ImageResponse` with valid images when a test reads or stores the result. Use `Image::fake_with` to build the response from the recorded prompt, reference images, size, quality and selected connection. Call `assert_generated` or `assert_queued` for the corresponding step. Enable `prevent_stray_images(true)` to catch an exhausted response sequence.

To queue a generation or edit, use `queue()` or `queue_with(provider, model)`, configure the job and call `dispatch().await`. Load queued reference images with `ImageAttachment::from_storage` or `from_path` so the Worker can reopen them. The queue stores file references in attachment order. Register named callbacks during application boot with `Image::register_queue_then` and `Image::register_queue_catch`.

## Speech and transcription {#audio}

Choose a connection and model for each capability. OpenAI uses `OPENAI_API_KEY` and supports the optional `OPENAI_URL` override.

```dotenv
AI_AUDIO_PROVIDER=openai
OPENAI_AUDIO_MODEL=gpt-4o-mini-tts
AI_TRANSCRIPTION_PROVIDER=openai
OPENAI_TRANSCRIPTION_MODEL=gpt-4o-transcribe
```

```rust
use openrust_ai::{Audio, AudioFormat, Transcription};

let speech = Audio::of("Read the notice")?.format(AudioFormat::Wav).generate().await?;
let path = speech.store_as("audio", "notice.wav", None).await?;
let transcript = Transcription::from_storage(&path, None).await?.language("en").generate().await?;
```

Use `Audio::of(text)` or the `ToAudio` extension on a string. Set the voice with `voice()`, `male()` or `female()` and select MP3, WAV, Opus, AAC, FLAC or PCM output. Save the bytes to the configured Storage disk with `store` or `store_as`.

Use `Transcription::from_storage` for recordings on a disk, or `from_path`, `from_upload` or `from_bytes` for local input. Call `language()` when the language is known. To get speaker labels and timed segments, enable `diarize(true)` and select a model that supports it. Responses include the text and upstream usage when reported. OpenAI-compatible connections can enable either capability with `models.audio` or `models.transcription`.

Mistral uses the same `Audio` and `Transcription` entry points. Set `MISTRAL_API_KEY` and optionally override the connection with `MISTRAL_URL`.

```dotenv
AI_AUDIO_PROVIDER=mistral
MISTRAL_AUDIO_MODEL=voxtral-mini-tts-3-0
AI_TRANSCRIPTION_PROVIDER=mistral
MISTRAL_TRANSCRIPTION_MODEL=voxtral-mini-transcribe-3-0
```

Speech defaults to MP3 and also supports WAV, Opus, FLAC and PCM. `male()` selects `en_paul_neutral`, while the default and `female()` select `gb_jane_neutral`. Use `voice()` for a Mistral voice ID. The Mistral driver takes speech direction from the input text. `diarize(true)` requests speaker segments and takes precedence over `language()`.

Gemini uses the native Interactions API for speech and transcription. Set `AI_AUDIO_PROVIDER=gemini` with `GEMINI_AUDIO_MODEL`, or `AI_TRANSCRIPTION_PROVIDER=gemini` with `GEMINI_TRANSCRIPTION_MODEL`. Both use `GEMINI_API_KEY` and accept a `GEMINI_URL` override. Speech defaults to WAV and also accepts explicit PCM. The SDK wraps legacy PCM replies as WAV when needed. Transcription models can return speaker turns assembled from word timestamps. General-purpose Gemini models can return plain text or timed segments through the same SDK.

For ElevenLabs, set `ELEVENLABS_API_KEY` and select the `eleven` connection with `AI_AUDIO_PROVIDER` or `AI_TRANSCRIPTION_PROVIDER`. Choose the model with `ELEVENLABS_AUDIO_MODEL` or `ELEVENLABS_TRANSCRIPTION_MODEL`. Use `ELEVENLABS_URL` to override the default `https://api.elevenlabs.io/v1`. List models with `./artisan ai:models eleven`. Speech supports MP3, WAV, Opus and PCM. Call `voice()` with an ElevenLabs voice ID to override the default. With diarization enabled, transcription returns timestamped words and the speaker IDs reported by the provider.

For xAI speech synthesis, set `AI_AUDIO_PROVIDER=xai` and `XAI_API_KEY`, then call `Audio::of(text)?.generate().await?`. The native `/v1/tts` operation has no upstream model parameter. The SDK reports `tts` in `AudioResponse::model` as the operation identifier. MP3 is the default. WAV and PCM are also available. The default voice is `eve`, `male()` uses `rex`, and `female()` uses `ara`. Use `voice()` for a specific voice ID. The provider detects the language automatically. Put supported style tags such as `<whisper>…</whisper>` in the text. [xAI Text to Speech](https://docs.x.ai/developers/model-capabilities/audio/text-to-speech)

For xAI speech-to-text, set `AI_TRANSCRIPTION_PROVIDER=xai` and `XAI_API_KEY`. The SDK uses the native `/v1/stt` route. Set `XAI_TRANSCRIPTION_MODEL=grok-voice-transcribe-2.0` or pass a model with `generate_with`. Use `XAI_URL` to override the base URL. Word-level timestamps appear in `segments`. With `diarize(true)`, numeric speaker IDs appear as strings, such as `"0"`. The provider reports audio duration in `usage.seconds`. [xAI Speech to Text](https://docs.x.ai/developers/model-capabilities/audio/speech-to-text)

In application tests, install `Audio::fake([])?` or `Transcription::fake(["Recorded notice".into()])?` inside the application scope. Use `fake_with` for a request-based callback. The default speech fixture is placeholder bytes. Supply an `AudioResponse::from_bytes` fixture when the test consumes or transcribes the generated audio. Assert calls with `assert_generated`, `assert_not_generated` or `assert_nothing_generated`. Enable `prevent_stray_audio(true)` or `prevent_stray_transcriptions(true)` on the returned gateway to catch exhausted response sequences.

### Queue a media request {#queued-audio}

Both builders expose `queue()` and `queue_with(provider, model)`. Configure the queue and retry options before calling `dispatch().await`. For queued transcription, select an existing file with `Transcription::from_storage` or `from_path`. Keep the named disk and object accessible to the Worker, or use a local path shared with the Worker. The payload stores the file reference, and the Worker resolves provider credentials when it runs.

```rust
use openrust_ai::Transcription;

Transcription::from_storage("recordings/notice.mp3", Some("local"))
    .await?
    .diarize(true)
    .queue()?
    .on_queue("media")
    .then("save_transcript")
    .dispatch()
    .await?;
```

Register named `then` and `catch` callbacks during application boot with `Audio::register_queue_then`, `Audio::register_queue_catch` or the corresponding `Transcription` methods. Use the same registration in producers and Workers. The terminal failure callback runs after the configured retries. In tests, use `assert_queued`, `assert_not_queued` and `assert_nothing_queued` to inspect dispatches separately from generated responses.

## Classification {#classification}

Set `AI_CLASSIFICATION_PROVIDER` to the connection name and set its default model to an ID that supports the provider's Decisions API.

| Connection | Default model environment variable |
| --- | --- |
| `openai` | `OPENAI_CLASSIFICATION_MODEL` |
| `typesafe` | `TYPESAFE_CLASSIFICATION_MODEL` |
| `openrouter` | `OPENROUTER_CLASSIFICATION_MODEL` |
| `gemini` | `GEMINI_CLASSIFICATION_MODEL` |

Each preset uses its own credentials and URL settings. TypeSafe uses `TYPESAFE_API_KEY` and `TYPESAFE_URL`. Custom connections can use the `system-one` driver, or set `models.classification.protocol = "openrouter-decisions"` on an OpenAI-compatible connection to send classification requests to OpenRouter’s `/api/alpha/decisions`. A compatible connection that implements OpenAI Decisions can enable it by setting its default model in `models.classification`.

```rust
use openrust_ai::{Classification, classification::{Boolean, Choice}};

let result = Classification::of("The item arrived damaged")?
    .question("eligible", Boolean::new("Is this a return request?"))
    .question("category", Choice::new("Choose a category", ["return", "other"]))
    .classify()
    .await?;

let category = result.answer("category");
```

Classification accepts text, a JSON object or a JSON array. Add keyed `Boolean`, `Choice` or `Score` questions. You can supply inline images with `attachments()`. Responses expose typed answers, explicit refusals, and the token counts reported by the provider.

TypeSafe accepts PNG and JPEG attachments. When the state is a JSON object, TypeSafe reserves `images` for the attachment references. The OpenRouter and Gemini connections also accept WebP. Availability depends on the selected model and account.

For a yes-or-no decision, import `Decides` for strings and `Stringable`, or `DecidesText` for `Str::decide`. Import `DecidesBetween` to select an original item from a collection. Use `decide_by` to supply each item’s label and description, or `decide_key` to select a key from a key-to-description collection. `DecideOptions` can specify a probability threshold, provider, model, and timeout. A choice below the threshold returns `None`.

```rust
use openrust::support::{Collection, Str};
use openrust_ai::{Decides, DecidesBetween};

let eligible = Str::of("The item arrived damaged")
    .decide("Is this a return request?")
    .await?;
let department = Collection::make(["sales", "support"]);
let assigned = department
    .decide("Which department should reply?", "My blender arrived damaged")
    .await?;
```

In tests, use `Classification::fake([])` for generated typed answers, supply a sequence of answer maps or complete responses, or use `fake_with` to compute answers from the request. Use `assert_classified`, `assert_not_classified`, and `assert_nothing_classified` to check calls. Enable `prevent_stray_classifications(true)` to fail after the supplied responses are exhausted.

## Provider files {#provider-files}

Set `AI_FILE_PROVIDER` to a named Files API connection, or use the default AI connection. OpenAI, Azure OpenAI, Anthropic, Gemini, and the global OpenRouter endpoint support files directly. Set `files: true` on a custom OpenAI-compatible connection if its endpoint exposes the same Files API.

```rust
use openrust_ai::{FileUpload, Files};

let document = FileUpload::from_path("policy.txt").await?
    .with_mime_type("text/plain")?;
let file = Files::put(document, None).await?;
let id = file.id();
let private_path = file.store_as("ai", "policy.txt", Some("local")).await?;
```

Use `FileUpload::from_upload` for an HTTP upload, `from_bytes` for in-memory data, or `Files::put_from_storage` for a configured disk. Change the upload filename, MIME type, or purpose on `FileUpload`. The default purpose is `user_data`. The Azure preset uses `assistants`. Anthropic and OpenRouter manage purpose on the server and accept the default setting.

`Files::get` retrieves metadata and `Files::list` supplies a cursor with each page. Handles retain their original connection for downloading, refreshing, and deleting. `store_as` writes the downloaded file to a private disk location. Before accepting a file ID from a user, check that the file belongs to that user in the application. If the provider reports `downloadable: false`, reading or storing the file returns `AiError::FileNotDownloadable`. Anthropic and OpenRouter apply this rule to user uploads.

Gemini returns a resource name such as `files/policy`. You can pass the resource name or its short ID to `Files::get` and `Files::delete`. Use `refresh()` to check for `ACTIVE` after upload, and pass the pagination token back unchanged. The Gemini adapter covers upload and metadata operations. Keep the uploaded original in Storage if the application needs to read it later.

When calling the shared gateway, send inline attachments using the endpoint’s native format. File IDs from an upstream account can be used through the SDK with the connection that created them.

With Anthropic Messages, call `attachment()` on a file returned by `Files::get` or `Files::put`. The SDK sends PDF and plain-text files as document blocks and JPEG, PNG, GIF, and WebP files as image blocks. Use the same named Anthropic connection when prompting or resuming a conversation.

With xAI Responses, use `Files::get` or `Files::put` on the named xAI connection and call `attachment()` on the returned file. The SDK sends its ID in an `input_file` part, including when resuming a conversation. xAI may invoke its attachment-search tool for these requests.

In tests, call `Files::fake([])?` for in-memory uploads, lookups, and deletes. Pass a sequence of byte responses or use `fake_with` to generate bytes from the requested ID. Enable `prevent_stray_operations(true)` on the fake to reject unconfigured lookups. Use `assert_stored`, `assert_not_stored`, `assert_deleted`, and `assert_not_deleted` to check operations. `Files::fake_id("policy.txt")` returns the deterministic test ID.

## Gemini context caching {#gemini-caches}

Use `GeminiCaches::for_connection("gemini")` to create and manage an explicit Gemini cache. Pass the model and the native cache fields to `create`. Prepare a `reference` string that meets your model’s minimum cacheable input size.

```rust
use openrust_ai::{Agent, GeminiCaches, PromptOptions, agent};
use serde_json::json;

let cache = GeminiCaches::for_connection("gemini")?;
let entry = cache.create("your-model", &json!({
    "displayName": "reference",
    "ttl": "1800s",
    "contents": [{"role": "user", "parts": [{"text": reference}]}]
})).await?;
let options = json!({"cachedContent": entry.name});
let response = agent("")
    .with_provider_options("gemini", options.as_object().unwrap().clone())
    .prompt_with("Summarize the reference.", PromptOptions {
        provider: Some("gemini"),
        model: Some(&entry.model),
        ..Default::default()
    }).await?;
```

Use `get` for metadata, `list` with the returned page token to navigate, and `delete` to remove the cache. `update` accepts `GeminiCacheExpiration::Ttl("3600s")` or `GeminiCacheExpiration::ExpireTime(...)`. Use the same named connection and model when generating. Put the system instructions and tool definitions for the cached prefix in the cache. Gemini reports cached input tokens in `response.usage.cache_read_input_tokens` for ordinary and streamed responses. These operations use the direct Gemini SDK connection.

## Gemini batch jobs {#gemini-batches}

Use `GeminiBatches::for_connection("gemini")` with a named Gemini Developer API connection. Pass the model ID and the contents of Google's `batch` object to `generate(model, &batch)` or `embed(model, &batch)`. The batch can reference a Gemini input file or include requests inline.

```rust
use openrust_ai::GeminiBatches;
use serde_json::json;

let batches = GeminiBatches::for_connection("gemini")?;
let job = batches.generate("your-model", &json!({
    "displayName": "inventory",
    "inputConfig": { "requests": { "requests": [{
        "request": { "contents": [{ "parts": [{ "text": "Summarize the inventory." }] }] },
        "metadata": { "key": "inventory-1" }
    }] } }
})).await?;
let latest = batches.get(&job.name).await?;
```

Store the returned `batches/…` name to check it later from a worker. `state()`, `done`, `response`, and `error` expose Google's status and results, including individual item failures. Use `download(&job.name)` to stream a completed job's JSONL result file. Pass the `next_page_token` from `list(limit, cursor)` back unchanged. `cancel` and `delete` use the selected Gemini account's permissions. These SDK calls connect directly to Gemini. [Google Batch API](https://ai.google.dev/gemini-api/docs/batch-api)

## Vector stores {#vector-stores}

Set `AI_STORE_PROVIDER` to the named connection for vector stores, or use the default AI connection. OpenAI, Azure OpenAI, and Gemini File Search support them directly. Set `stores: true` for a custom OpenAI-compatible vector stores endpoint and `files: true` when that same connection also accepts file uploads.

```rust
use openrust_ai::{Files, Stores};

let store = Stores::create("Support policies", None).await?;
let file = Files::get("file-policy", Some(store.provider())).await?;
let member = store.add(&file, &Default::default()).await?;
let ready = store.refresh().await?.is_ready();
```

Use `StoreOptions` to set trusted initial file IDs. OpenAI also accepts a description and an idle expiry in days. `refresh()` reports indexing counts and readiness. Use `Stores::list` and `Store::files` for cursor pagination.

The store and file must come from the same connection. `Store::remove(&member, false)` detaches a member while retaining the source file. Passing `true` also deletes that source. If deletion fails after the detach, `DetachedFileDeletionFailed` reports the original file ID so it can be handled separately. Use `add_file_id` only with IDs already authorized by your application.

When using Gemini, pass a resource name such as `files/policy` as the source file ID. Imports wait for the indexing operation and return a separate document ID. `StoreFile::file_id()` returns `Some` when the source file ID is known. Gemini document listings omit that ID, so call `remove(&member, false)` to remove a listed document. If an initial import fails after creating a store, `StorePopulationFailed` includes the created store ID.

Use `Stores::fake([])?` to test store creation, membership, and deletion in memory. It also installs the File Fake, so a test can upload a file, add it to a store, and assert whether it was deleted. Use `Stores::fake_with_files([], false)?` to keep the current file provider. Supply a sequence of retrieval names or use `fake_with` for a callback. Use `assert_created`, `assert_not_created`, `assert_deleted`, and `assert_not_deleted` to check store operations.
