# AI SDK

`ai` 和 `ai-gateway` 只需讀取圖片格式與尺寸，可以在沒有圖片轉換驅動的情況下處理圖片請求。應用需要本機縮放時加 `image`，需要 AVIF 編解碼時加 `avif`。使用 Amazon Bedrock 時啟用 `bedrock`（包含 `ai`），例如 `cargo run --features ai-gateway,bedrock`。關閉時不會註冊該驅動或載入其預設連線設定。`install:full` 包含這些功能，憑證依需要提供。

## 支援狀態 {#support-status}

選用的 `ai` feature 提供 `Ai`、`AiManager`、`Agent` 與文字 Fake。一般文字與串流呼叫支援 OpenAI Responses、OpenAI 相容 Chat Completions、Anthropic Messages 和 Gemini GenerateContent。Agent 可以將文字對話儲存在應用程式資料庫。

SDK 和閘道共用框架的 [HTTP 用戶端](../digging-deeper/http-client.md)。

## 可用入口 {#available-entry-points}

在應用程式 `Cargo.toml` 的 `[features].default` 中加入 `ai` 後，套件探索會註冊 SDK。選擇支援的連線，填寫對應的憑證與模型 ID。例如，使用相容驅動程式連線至 DeepSeek：

```dotenv
AI_PROVIDER=deepseek
DEEPSEEK_API_KEY=
DEEPSEEK_MODEL=deepseek-flash
```

將 API Key 填入應用程式環境。官方基礎位址可透過 `DEEPSEEK_URL` 覆寫。也可在 `config/ai.rs` 裡自訂 `ai.providers` 的具名連線。模型 ID 可寫入連線的 `models.text.default`，或於呼叫時明確指定。

```rust
use openrust_ai::{Agent, agent};

let response = agent("用繁體中文簡要回答。").prompt("如何申請退款？").await?;
let answer = response.text;
```

使用 `AgentResponse::then` 可在同步回呼中查看已完成的文字回應，並繼續使用傳回的回應。
`AgentResponse` 實作了 `Display`。呼叫 `response.to_string()` 會原樣傳回回應文字。
使用 `StructuredAgentResponse::then` 可在同步回呼中讀取解碼後的資料和模型中繼資料，再繼續使用傳回的結構化回應。
使用 `to_string()` 或字串格式化可將 `StructuredAgentResponse` 轉為緊湊 JSON。

測試推理摘要時，將 `AgentResponse::fake_with_reasoning(reasoning, text).into()` 傳給 `Ai::fake_responses::<YourAgent>`。只需要推理摘要時，可傳入空的回答文字。

SDK 的服務 Provider 會載入套件內的預設設定。需要自訂時，執行 `./artisan vendor:publish --tag=ai-config`，在 `config/mod.rs` 宣告 `mod ai;`，並在 `load` 的設定映射中加入 `("ai".to_owned(), ai::load(env)?),`。編輯 `config/ai.rs` 後重新建置應用程式。在應用程式測試中，使用 `Ai::fake::<YourAgent>(responses)` 安裝應用程式層級的替身，可檢查提示文字與呼叫次數。

執行 `./artisan ai:models deepseek` 查看模型，或加上 `--json` 區分上游探索與本地設定。手動填寫的模型放在連線的 `models.text.ids`，清單會依原始 ID 合併並保留手填項目。用 `./artisan ai:prompt "請簡短回答" --provider=deepseek --model=deepseek-flash` 試呼叫所選模型。

執行 `./artisan ai:select-model --save --default` 選擇模型，並將該連線設為應用程式預設。Artisan 使用目前的預設連線，或在只有一家設定了憑證時直接提示該連線的模型。也可以指定連線名稱。手填模型使用 `--model=your-model-id`，自動化情境可加上 `--no-interaction`。儲存會寫入應用程式實際載入的環境檔。使用設定快取時，儲存後重新產生快取。

使用 DeepSeek Chat Completions 的思考模式時，採用自動工具選擇。OpenRust 將上游推理欄位保留在工具步驟中，續接同一次呼叫時回傳。需要 DeepSeek 嚴格 JSON Schema 輸出時，可新增一個具名連線，使用 `driver: "openai"` 和 `url: "https://api.deepseek.com/v1"` 接入 Responses API，沿用 `DEEPSEEK_API_KEY` 環境變數。 [DeepSeek 思考模式](https://api-docs.deepseek.com/zh-cn/guides/thinking_mode/) · [DeepSeek Responses API](https://api-docs.deepseek.com/zh-cn/api/create-response/)

AI 命令說明使用應用程式目前的語言。執行 `./artisan help ai:select-model` 或 `./artisan ai:prompt --help` 可查看本地化說明。可在 `lang/vendor/ai/<locale>/console.json` 中透過 `commands.<命令>.description` 覆寫命令說明，透過 `commands.<命令>.arguments.<參數>` 覆寫個別命令的參數說明。

`make:agent`、`make:tool` 和 `make:agent-middleware` 的互動、產生結果與名稱驗證文字使用應用程式目前的語言。可在 `lang/vendor/ai/<locale>/console.json` 的 `make` 下覆寫文字，`created` 中的 `:path` 會替換為產生的檔案路徑。

互動式連線與模型選擇及驗證提示使用應用程式目前的語言。各語言共用相同的數字選項和最終輸出的模型 ID。可在 `lang/vendor/ai/<locale>/console.json` 的 `select_model` 下覆寫互動及驗證提示。

Artisan 使用應用程式目前的語言顯示連線和供應商診斷。可在 `lang/vendor/ai/<locale>/errors.json` 的 `console` 下覆寫文字。`ai:models --json` 繼續輸出原有的模型目錄資料。

透過 `agent(instructions).with_messages(history)` 帶入歷史對話。依序使用 `Message::user(text)` 和 `Message::assistant(text)` 建立歷史訊息，`prompt` 和 `stream` 會先傳送歷史，再傳送本次提示詞。Artisan 的 `--messages` 接受由 `role` 和 `content` 組成的 JSON 訊息陣列。

使用 `Message::try_from(value)` 從 JSON 物件讀取訊息。`role` 可為 `user`、`assistant` 或 `tool_result`，`content` 可為字串或 `null`。SDK 將 `null` 內容表示為空字串。

直接呼叫 `TextProvider` 時，可用 `AgentPrompt::contains` 檢查目前的提示詞。使用 `prompt.revise(text, None)` 可改寫提示詞並保留附件，傳入 `Some(attachments)` 可同時替換附件。只替換附件時使用 `with_attachments`。 使用 `prompt.prepend(text)` 或 `prompt.append(text)` 在提示詞前後新增段落。可以鏈式呼叫，接著將 `composed.as_prompt()` 交給供應商。

在 HTTP 路由中，可使用 `agent(instructions).stream(prompt).await?.to_response()` 回傳 SDK 的預設 SSE 事件。也可透過 `into_stream()` 消費事件。

自訂驅動實作 `TextProvider::stream_text` 時，可將 `AgentEventStream` 傳入 `StreamableAgentResponse::from_events(events)`。同一串流的事件應使用一致的呼叫 ID，成功時以 `StreamEnd` 或 `ToolApprovalRequest` 收尾。

在 `to_response()` 之前呼叫 `using_vercel_data_protocol(message_id)` 可回傳 Vercel AI SDK UI 文字事件，呼叫 `using_agent_user_interaction_protocol(thread_id, run_id)` 可回傳 AG-UI 文字事件。傳入 `None` 時由 SDK 提供 ID。兩種格式都會附上結束狀態和上游回報的 Token 用量。應用程式可使用 `using_protocol` 自訂同一批 Agent 事件的輸出格式。

消費 `StreamableAgentResponse` 前可用 `.catch(|error| { /* 記錄錯誤 */ })` 登記回呼。串流回報錯誤時，各回呼依註冊順序執行一次，消費端仍會收到串流錯誤。連線與請求啟動失敗透過 `stream(...).await` 的結果處理。

可用 `stream.each(|event| { inspect(event); true }).await?` 逐一處理事件並保留回應。回呼傳回 `false` 時暫停本次走訪。之後透過 `each`、`into_stream` 或 `to_response` 消費回應時，會依原本的 ID 重播已走訪的事件，並從同一次上游請求讀取剩餘事件。

可用 `stream.then(callback)` 在串流消費完成時取得 `StreamedAgentResponse`。其中包含合併後的文字與用量、工具呼叫及結果和原始事件。串流暫停等候審批時，也會提供已儲存的審批批次。在 `each` 完整走訪後註冊回呼會立即取得結果。
對彙整後的回應呼叫 `to_string()` 可取得合併文字，`has_pending_approvals()` 可檢查是否有工具呼叫等待審批，`then` 會立即執行同步回呼並傳回該回應。

在回呼中讀取 `result.response.steps`，可取得每個步驟的文字、公開推理摘要、引文、工具呼叫和結果。每個步驟提供供應商回報的模型、用量和結束原因。供應商未回報模型時，沿用該步驟串流開始事件中的模型。暫停等候審批的步驟帶有工具呼叫和已回報的用量。回應使用最後一步的模型，並將暫停步驟中已回報的用量計入彙總。

OpenAI Responses 文字串流的網頁引文在原生 SSE 中使用 `citation` 事件，在 Vercel 中使用 `source-url`，在 AG-UI 中使用名為 `citation` 的 `CUSTOM` 事件。原生引文會附上對應的文字訊息 ID。可在完成回呼中透過 `StreamedAgentResponse::citations()` 依序讀取引文和上游回報的文字位置。 工具續輪會依事件順序保留各次模型呼叫的引文。

Anthropic Messages 串流透過同一套原生 SSE、Vercel 和 AG-UI 格式傳送網頁搜尋與擷取引文。每個模型步驟傳送每個 URL 的首次出現，並保留公開標題。 Gemini GenerateContent 串流也透過這些格式傳送選中候選的 Grounding 網頁來源。同一模型步驟內，跨資料框重複的來源只傳送一次。

OpenAI Responses 的一般回應可透過 `response.meta()` 讀取來源連線、模型與網頁引文。引文沿用上游順序與各文字分段回報的位置。結構化回應也提供該方法。自訂文字驅動可使用 `AgentResponse::new` 建立回應，再填入引文。 非串流工具呼叫的回應中繼資料取自最後一個模型步驟。

內建文字驅動的非串流回應透過 `response.steps` 提供各個模型步驟。每步包含自己的模型、用量、結束原因、公開摘要與引文，以及本步的工具呼叫和結果。頂層用量彙總整個呼叫。

非串流 Anthropic Messages 提供網頁搜尋和擷取引文。非串流 Gemini GenerateContent 提供選中候選的 Grounding 網頁來源。兩者保留每個 URL 首次出現的順序和公開標題。

Responses 模型支援公開推理摘要時，可透過 `with_provider_options` 將 `reasoning.summary` 設為 `auto`。摘要片段在原生 SSE、Vercel 和 AG-UI 中使用獨立事件。可在完成回呼中用 `StreamedAgentResponse::reasoning()` 讀取合併後的摘要。 非串流 Responses 在 `response.reasoning` 中提供公開摘要，結構化回應同樣可讀。非串流工具呼叫提供最後一個模型步驟的公開摘要。

Vercel 和 AG-UI 串流配接器使用目前的應用程式語言顯示產生失敗提示。可在 `lang/vendor/ai/<locale>/errors.json` 下覆寫 `stream` 文字。

使用 `agent(instructions).with_schema(schema).prompt(text)` 請求 JSON 物件。Schema 使用框架既有的 `JsonSchema` 建立。可讀取 `response.structured`，或透過 `response.decode::<YourType>()` 轉成 Rust 型別。所選模型必須支援連線的原生結構化輸出格式。結構化串流會將 JSON 作為文字增量傳送。可透過 `./artisan ai:prompt` 的 `--schema` 傳入 JSON 物件 Schema 進行試呼叫。 SDK 會在送出的 Schema 中停用物件的額外屬性，包括巢狀物件。如果模型執行 OpenAI 嚴格 Schema 驗證，請將所有屬性標示為必填。

目前的請求或命令需要暫時連線時，可使用 `Ai::build(config)`，欄位沿用具名連線設定。透過回傳的 `name()` 在提示詞呼叫中指定連線，或在同一作用域內透過 `Ai::text_provider` 查找。框架保留名稱及應用程式既有名稱無法用作暫時連線。`Ai::flush_state()` 會清除目前作用域的暫時連線。

### 供應商容錯移轉 {#provider-failover}

一般文字、結構化輸出和文字串流可以依序嘗試多個具名連線。匿名 Agent 使用 `with_providers`，自訂 Agent 可實作 `Agent::providers`。每個連線可指定模型，省略時採用該連線的模型級別。

```rust
use openrust_ai::{Agent, ProviderTarget, agent};

let responder = agent("Answer briefly.").with_providers([
    ProviderTarget::new("openai").with_model("first-model-id"),
    ProviderTarget::new("deepseek"),
]);
let answer = responder.prompt("What can I do next?").await?;
```

確定連線未成功建立、流量限制、費用不足或指定的上游過載狀態可觸發切換。請求逾時、送出後斷線，以及收到成功回應後首個資料框中斷時，SDK 傳回錯誤，避免自動重送上游可能已處理的請求。應用程式可監聽 `openrust_ai::events::AgentFailedOver`，用呼叫 ID 關聯已嘗試的連線。使用 `PromptOptions.provider` 明確指定連線時只會呼叫該連線。串流在交付首個事件後固定使用目前連線。具有工具的串流可在啟動時切換，工具結果與後續模型步驟留在選中的連線。非串流工具呼叫可在第一個模型步驟失敗時切換。第一個成功的模型步驟確定連線，後續錯誤會傳回呼叫端。使用提示詞中介軟體的呼叫目前只使用首選連線。

內建文字協定遇到流量限制或指定的過載狀態時，如果上游的 `Retry-After` 是 0 到 10 秒的整數，SDK 會等待後重試目前請求一次。上游回報額度或餘額耗盡時直接依容錯移轉規則處理。切換事件只記錄連線切換，同一連線重試沿用原呼叫 ID。

Groq Flex 回傳 HTTP 498 時也適用短重試。上游明確回傳 `x-should-retry: false` 時跳過同一連線的重試。

對於 HTTP 429，有效的 `retry-after-ms` 優先於 `Retry-After`。等待時間超過 10 秒時跳過同一連線的重試。Mistral 驅動將 HTTP 429 的 `3505` 和 `3801` 歸為模型過載。

Bedrock ConverseStream 的第一個上游事件若為可重試例外，可觸發容錯移轉。已交付文字後發生例外時，SDK 保留已交付的文字並傳回分類錯誤。

Anthropic Messages 的 HTTP 529 可觸發重試或切換。Messages 傳回SDK 可辨識的額度錯誤時也可切換。發生這兩類錯誤時，應用程式可分別比對 `AiError::ProviderOverloaded` 和 `AiError::ProviderInsufficientCredits`，取得 HTTP 狀態。原始錯誤本文不會進入應用程式錯誤。

### Agent 提示事件 {#agent-prompt-events}

非串流提示在每次供應商嘗試前分派 `PromptingAgent`，隨後分派帶有回應的 `AgentPrompted` 或帶有型別化錯誤的 `AgentFailed`。透過框架的 `Event` 門面依各事件的 `NAME` 註冊監聽器。每次嘗試及 `AgentFailedOver` 共用呼叫 ID。`event.prompt.as_prompt()` 可讀取目前連線在步驟中介層執行前的請求參數。

串流呼叫在每次供應商嘗試啟動前分派 `StreamingAgent`。完整消費的串流分派帶有結果的 `AgentStreamed`，啟動或讀取出錯時分派 `AgentFailed`。暫停等候審批時會帶上已儲存的審批批次。持久會話先寫入再分派成功事件，事件帶有會話 ID。請在發起請求前註冊監聽器。用戶端提前停止消費時，可能收不到成功事件。

非串流與串流生成皆可監聽 `StartingStep`、`StepCompleted` 和 `StepFailed`，查看實際發起的模型步驟。步驟編號從零開始。起始事件帶有已解析的請求及先前的工具結果。請求快照包含步驟中介層的調整。完成事件在本步驟的工具執行前分派，帶有供應商回報的模型、用量和結束原因。中介層直接回傳回應時不會產生模型步驟事件。

### 接入 Responses 閘道 {#responses-gateway}

接入提供 OpenAI Responses 的 Sub2API 執行個體時，使用 `driver: "openai"` 和該執行個體的 v1 基礎位址。SDK 使用 `/models` 探索模型，透過 `/responses` 發出生成請求。設定 `store: false` 可請求上游關閉回應儲存。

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

在 `SUB2API_API_KEY` 設定 Bearer 憑證。執行個體需要額外標頭時，可在連線中設定 `headers`。名稱和值均須符合 HTTP 規範，驗證和通訊協定所需的標頭由連線及 SDK 管理。可用 `./artisan ai:models sub2api --json` 確認設定的模型也在探索結果中。

## Live WebRTC 連線 {#live-webrtc}

在使用 `openai` 驅動的具名連線中加入 `"live": "openai"`，接入 OpenAI 公開 Live API，並用 `key_env` 設定 Bearer 憑證。接入已授權的 Codex Live 時，使用 `"live": "codex"`，將 URL 指向對應 Codex API 基礎位址，並設定上游要求的帳號標頭，其中 `x-oai-attestation` 由部署方獲授權的證明服務提供。憑證與證明值透過環境變數注入設定。

使用用戶端的 SDP offer 與工作階段物件建立呼叫。將回傳的 SDP answer 交給 WebRTC 對端連線。用回傳的呼叫 ID 在同一個具名連線上建立 Sideband WebSocket，接收伺服器事件並傳送控制指令。OpenAI 公開 Live 轉接器也提供 `hangup_live_call`。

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

使用 `azure` 預設時，將 `AZURE_OPENAI_URL` 設為 Azure 資源位址，再填寫 `AZURE_OPENAI_API_KEY`。預設會視需要附加 `/openai/v1`。文字呼叫使用 `AZURE_OPENAI_DEPLOYMENT` 指定部署名稱。新增其他具名連線時，使用 `driver: "openai"`、完整的 v1 URL 和 `auth: "api-key"`。

## 範圍 {#scope}

目前回應提供文字、來源連線、模型，以及上游實際回報的輸入與輸出 Token 數。Anthropic 與 Gemini 原生連線也支援一般文字、SSE 和分頁模型目錄。

文字 `Usage` 提供提示與輸出 Token 總量，並保留上游回報的快取讀取、快取寫入和推理計數。提示總量包含快取計數，輸出總量包含推理計數。可用 `total_tokens()` 和 `uncached_input_tokens()` 根據已知計數取得總量與未快取輸入量，串流回應同樣帶上實際回報的計數。

使用 `later.combine(&earlier)` 合併兩個步驟回報的用量。快取和推理計數保留任一步回報的值。Token 總量、工具次數和費用需要兩步均回報對應值才會累計。

## 模型閘道 {#model-gateway}

在應用程式 `Cargo.toml` 的 `[features].default` 中加入 `ai-gateway`，並設定 `AI_GATEWAY_ENABLED=true`。閘道的服務 Provider 會載入套件內的預設設定。執行 `./artisan vendor:publish --tag=ai-gateway-config`，在 `config/mod.rs` 宣告 `mod ai_gateway;`，並在 `load` 的設定映射中加入 `("ai_gateway".to_owned(), ai_gateway::load(env)?),`。在 `config/ai_gateway.rs` 的 `models` 和 `keys` 中填寫發佈關係及下游 Key 的權限，然後重新建置應用程式：

```json
{
  "models": {"support-chat": {"provider": "deepseek", "model": "deepseek-flash"}},
  "keys": {"support": {"key_env": "AI_GATEWAY_SUPPORT_KEY", "models": ["support-chat"], "requests_per_minute": 60}}
}
```

在應用程式環境中為 `AI_GATEWAY_SUPPORT_KEY` 設定獨立的隨機金鑰，`DEEPSEEK_API_KEY` 仍由上游連線單獨使用。外部用戶端的基礎 URL 設為 `https://你的應用程式網域/v1`，使用下游 Key 作為 Bearer 憑證，模型填寫 `support-chat`。`GET /v1/models` 只顯示目前 Key 有權呼叫的已發佈模型。選用的 `requests_per_minute` 由應用程式的速率限制快取執行。

閘道驗證失敗與 SSE 終止錯誤文字使用應用程式選定的語言，可透過應用程式設定的語言請求標頭選擇。可在 `lang/vendor/ai-gateway/<locale>/errors.json` 中覆寫 `invalid_api_key` 和 `stream`。

`POST /v1/chat/completions` 支援 OpenAI 和相容連線。`POST /v1/responses` 可原生轉發至 OpenAI 連線，也可將請求轉換為 Anthropic Messages。兩個入口皆支援 JSON 和 SSE。Responses 也可路由至只提供 Chat Completions 的連線。這條轉換支援無狀態文字、系統指令、基本生成參數、JSON 物件模式和用戶端函式工具。工具呼叫 ID 原樣回傳，參數增量會串流傳送。附件與 JSON Schema 需要支援對應功能的連線或轉換。Responses 預設使用 `store: false`。若要在支援此功能的原生 OpenAI 連線儲存或續接回應，請參閱[持久回應](#responses-state)。伺服器端網頁搜尋需要在公開模型上明確啟用。閘道使用結構化日誌 `ai_gateway.call` 記錄呼叫結果和上游回報的 Token 數。可用 `usage_channel` 指定日誌通道，通道必須允許 `info` 層級。未回報的計數記為 `null`。

使用 Anthropic 用戶端時，基礎 URL 指向應用程式網域，下游 Key 透過 `x-api-key` 提交。閘道支援 `/v1/messages` 和 `/v1/messages/count_tokens`，模型可對應到 Anthropic 原生連線。Messages 請求也可路由至已發佈的 OpenAI Responses 或 Chat Completions 模型。閘道保留用戶端工具呼叫 ID，並依序傳送每個工具的內容區塊。附帶 `x-api-key` 的 `/v1/models` 和 `/v1/models/{model}` 使用 Anthropic 格式，Bearer 模型目錄使用 OpenAI 格式。

透過 `POST /v1/responses/input_tokens` 統計已發佈的 OpenAI 或 Anthropic 模型輸入。傳送包含模型與無狀態輸入的 JSON，閘道呼叫上游計數並回傳 `input_tokens`。Messages 計數入口也可使用 OpenAI Responses 連線。計數請求納入下游 Key 的請求次數，計數結果不計入生成用量。

兩種計數入口也可使用 Bedrock 連線，前提是所選模型和區域支援執行階段的 `CountTokens` 操作。若要同時發佈兩條路徑，在閘道模型的 `endpoints` 中加入 `responses/input_tokens` 和 `messages/count_tokens`。兩種入口都接受文字、系統指令和用戶端函式歷史。Messages 計數亦接受 Bedrock Converse 支援的內嵌 Base64 附件，含文件的訊息必須同時包含文字區塊。閘道記錄對上游的請求，生成用量、計費金額和貨幣預算餘額維持原值。發佈前可確認 AWS 的模型支援情況。[Amazon Bedrock Token 計數](https://docs.aws.amazon.com/bedrock/latest/userguide/count-tokens.html)

兩條計數路徑也支援 Mistral 原生 Responses 計數與 Gemini 原生 `countTokens`。Gemini 轉換接受文字、系統指令、內嵌圖片和 PDF 以及用戶端函式定義與歷史。xAI 須在公開模型將 `allow_text_token_count` 設為 `true`。請求只接受單條使用者文字，系統指令、工具與附件會被拒絕。回應標頭 `Token-Count-Scope: text-only` 表示計數範圍為提交的文字。xAI 生成端點還會加入協定 Token。[xAI 用量說明](https://docs.x.ai/developers/faq/billing)

兩條計數路徑也支援 Vertex AI，依設定的專案與區域呼叫發布者模型的 `CountTokens`。Gemini 用戶端可透過 `/v1beta/models/{model}:countTokens` 使用公開模型別名。使用 Cohere 時，在公開模型上將 `allow_text_token_count` 設為 `true`。兩條路徑均透過 Cohere 斷詞器計算單條非空使用者文字，並回傳 `Token-Count-Scope: text-only`。

使用火山方舟時，為採用 `ark` 連線的公開模型設定 `allow_text_token_count: true`。兩條路徑都將單條使用者文字交給原生 `tokenization` API，並回傳 `Token-Count-Scope: text-only`。自訂 OpenAI 相容的方舟連線可在供應商設定中啟用 `ark_tokenization`。[方舟斷詞 API](https://docs.volcengine.com/docs/ark/tokenization-api)

Kimi 使用 `kimi` 連線和 `MOONSHOT_API_KEY`，並在公開模型上啟用 `allow_text_token_count`。兩個入口都向 Kimi 的 `tokenizers/estimate-token-count` 傳送系統指令及依原順序排列的文字訊息，並透過 `Token-Count-Scope: text-only` 標示估算範圍。可用 `KIMI_URL` 覆寫連線基礎網址。[Kimi Token 估算](https://platform.kimi.ai/docs/api/estimate)

啟用同一開關後，使用者訊息也可包含內嵌 PNG 或 JPEG。含圖片的請求回傳 `Token-Count-Scope: text-and-images`。Responses 使用 Base64 資料網址，Messages 使用 Base64 圖片來源。

Kimi 也可估算已完成的用戶端函式歷史。傳入每次呼叫及其結果，並使用相符的呼叫 ID。

使用 MiniMax 估算對話 Token 時，將具名連線設為 `driver: "openai"`、`url: "https://api.minimax.io/v1"` 和 `key_env: "MINIMAX_API_KEY"`。將公開模型對應至 `MiniMax-M3.1-Flash`，並啟用 `responses/input_tokens` 和 `messages/count_tokens`。兩個入口都將對話歷史和系統指令交給 MiniMax 的 Responses 計數端點。[MiniMax 輸入 Token 估算](https://platform.minimax.io/docs/api-reference/responses-input-tokens)

GLM 計數使用 `glm` 連線與 `ZAI_API_KEY`，並在公開模型上啟用 `allow_text_token_count`。兩個計數入口都將依序排列的對話訊息傳送至 GLM 的 `tokenizer` 端點，並回傳 `usage.total_tokens`。可透過 `ZAI_URL` 覆寫基礎網址。[GLM 文字斷詞器](https://docs.bigmodel.cn/api-reference/模型-api/文本分词器)

Qwen 計數使用 `DASHSCOPE_TOKENIZER_URL` 指定工作空間的 DashScope 原生 API 基礎網址，以 `/api/v1` 結尾，並在公開模型上啟用 `allow_text_token_count`。兩個計數入口都將依序排列的文字訊息傳送到 `/tokenizer` 並回傳 `usage.input_tokens`。Chat Completions 基礎網址透過 `QWEN_URL` 另行設定。[DashScope 斷詞 SDK](https://dashscope.github.io/dashscope-sdk-python/reference/resources/#tokenization)

GLM 計數也接受以 JSON 物件定義參數的用戶端函式。Responses 使用 `parameters`，Messages 使用 `input_schema`。閘道拒絕明確啟用嚴格模式。

在 `config/ai_gateway.rs` 將 `unversioned_paths` 設為 `true` 即可啟用下列別名。別名與對應的 `/v1` 路由共用授權、限流、模型別名和用量記錄。修改後請重新產生路由快取。

| 能力 | 無版本路徑 |
| --- | --- |
| 目錄與推論 | `GET /models`、`GET /models/{model}`、`POST /chat/completions`、`POST /responses`、`GET /responses`（WebSocket）、`POST /responses/input_tokens`、`POST /responses/compact`、`POST /responses/{response_id}/cancel`、`POST /embeddings`、`POST /messages/count_tokens` |
| 圖片 | `POST /images/generations`、`POST /images/edits`、`POST /images/generations/async`、`POST /images/edits/async`、`GET /images/tasks/{id}`、`GET /images/tasks/{id}/files/{index}` |
| 影片 | `POST /videos`、`POST /videos/generations`、`POST /videos/edits`、`POST /videos/extensions`、`GET /videos/{id}`、`GET /videos/{id}/content`、`GET /videos/{operation}/{id}`、`GET /videos/{operation}/{id}/content` |
| 方舟影片 | `POST /contents/generations/tasks`、`GET /contents/generations/tasks/{id}`、`DELETE /contents/generations/tasks/{id}` |
| xAI 語音 | `POST /tts`、`POST /stt`、`GET /realtime`（WebSocket）、`GET /custom-voices`、`POST /custom-voices`、`GET /custom-voices/{id}`、`PATCH /custom-voices/{id}`、`DELETE /custom-voices/{id}`、`GET /custom-voices/{id}/audio` |
| 搜尋 | `POST /web_search`、`POST /x_search`、`POST /alpha/search` |

兩個方向的轉換都支援一般 JSON 和 SSE，並向用戶端回傳公開模型名稱。上游回報快取讀寫用量時，閘道會依目標協定回傳相應的計數。

同一個 Anthropic 發佈模型可供 Messages、Responses 和 Chat Completions 用戶端呼叫。轉換支援文字、系統指示、基本取樣參數和用戶端函式工具，支援 JSON 和 SSE。工具呼叫 ID、串流參數增量與文字結果可雙向傳遞。結構化輸出和附件使用對應的原生端點。

Gemini 用戶端使用 `/v1beta` API，透過 `x-goog-api-key` 提交下游 Key。閘道列出已授權的 Gemini 模型，並支援 `/v1beta/models/{model}` 下的 `:generateContent`、`:streamGenerateContent` 和 `:countTokens`。在 SDK 或 Artisan 中選擇 `gemini` 連線，模型 ID 可以帶 `models/` 前綴。

`:streamGenerateContent` 預設以 JSON 陣列串流回傳。可用 `?alt=json` 明確選擇 JSON，或用 `?alt=sse` 選擇 SSE。陣列中的每一項是一個 Gemini 回應區塊。串流開始後若發生錯誤，陣列末尾會提供 Gemini 錯誤物件。

`:countTokens` 可以直接接收 `contents`，也可以在 `generateContentRequest` 中接收完整的提示設定，包括系統指令、用戶端函式、生成設定和選填的閘道 `cachedContent`。內層指定 `model` 時須與路徑中的公開模型一致。每次請求使用其中一種形式。回傳的 `totalTokens` 和選填的 `cachedContentTokenCount` 保留上游計數，並獨立於生成用量。

發佈 Gemini 上下文快取時，啟用閘道用量儲存，執行閘道遷移，並在 Gemini 生成模型上設定 `"gemini_cached_contents": true`。向 `POST /v1beta/cachedContents` 提交快取內容，`model` 填公開模型名稱，例如 `models/support-chat`，在 `x-goog-api-key` 中傳入閘道 Key。用 `GET /v1beta/cachedContents` 列出目前 Key 的快取，支援 `pageSize` 和 `pageToken`。透過 `/v1beta/{name}` 的 GET、PATCH 和 DELETE 管理單個快取，PATCH 可更新 `ttl` 或 `expireTime`。

在 `:generateContent` 或 `:streamGenerateContent` 中，將閘道回傳的 `name` 作為 `cachedContent`，沿用同一個 Key 和公開模型。閘道會將請求送到建立快取的連線。建立時可使用內嵌內容和用戶端函式定義。生成用量依設定的快取輸入費率結算，快取建立和儲存費用仍需供應商帳單證據。群組或帳號預算要求拒絕上限未知的費用時，閘道會在送出請求前拒絕建立和修改有效期。

閘道將建立、修改有效期限和刪除分別記為快取生命週期操作。`ai:gateway:usage:list --billing` 透過 `resource_id` 關聯生成紀錄，並顯示上游請求 ID 與上游回報的資源用量。建立和有效期限更新的上游費用在取得帳單證據前維持待確認，生命週期操作不產生下游應收。帳單包含請求 ID 時，可用 `ai:gateway:billing:import` 匯入對應證據。只有 SKU 彙總的儲存費用應單獨填寫 `category`。閘道保留彙總金額，不將其分攤給單次操作或加到生成 Token 的彙總中。

匯入 Gemini 儲存 SKU 彙總時，將該項的 `category` 設為 `gemini_context_cache_storage`。在模型的上游費率中設定 `cache_storage_per_million_token_hours`，單位為每百萬快取 Token 每小時的金額。對於已結束的帳期，閘道將已確認的快取有效區間裁切至報告期間，依建立和修改有效期限時的費率快照計算，彙總後只捨入一次。`storage.estimated` 是估算金額，`storage.estimated_difference` 是帳單金額減去估算金額。缺少時間、費率或生命週期證據時，受影響的資源維持待確認。估算僅供 SKU 彙總對照。

要發佈 Gemini 非同步批次工作，請啟用閘道用量儲存、發佈並執行 `ai-gateway-migrations`，再將 `batchGenerateContent` 或 `asyncBatchEmbedContent` 加入公開模型的 `endpoints`。將批次工作提交到 `POST /v1beta/models/{alias}:batchGenerateContent` 或 `POST /v1beta/models/{alias}:asyncBatchEmbedContent`。使用閘道回傳的 `batches/…` 名稱查詢、取消或刪除工作。`GET /v1beta/batches` 列出目前 Key 的工作，支援 `pageSize` 和 `pageToken`。各入口均使用 `x-goog-api-key`。

請依批次工作的價格設定具名連線與公開模型費率。閘道只登記一次提交，取得最終項目用量後結算。啟用硬預算時，為上游模型設定可信的單項輸入上限 `input_token_limit`，向量批次也依此上限預留。啟用硬預算或輸出配額的生成批次支援文字輸出。閘道採用最嚴格的設定上限，依每項的候選數換算 `maxOutputTokens`，保留呼叫端較小的上限和原有推理設定。候選輸出與推理 Token 均計入配額。用量無法確認時保留配額預留。Gemini 回傳結果檔案時，閘道在 `response.responsesFile` 中回傳目前 Key 有權存取的檔名。使用 `GeminiBatches::download`，或持同一 Key 請求 `GET /download/v1beta/{responsesFile}:download?alt=media`。結果以 JSONL 串流回傳，單行上限為 64 MiB。下載中斷後從頭重試。

不超過 8 MiB 的 JSONL 可用 `Files::put`，也可透過 `POST /upload/v1beta/files` 啟動工作階段後一次送出 `upload, finalize`。較大的檔案使用回傳的上傳 URL 逐片傳送 `upload`，以 `X-Goog-Upload-Offset` 指定位元組偏移。中斷後傳送 `query`，從 `X-Goog-Upload-Size-Received` 指示的位置繼續。最後一片可用 `upload, finalize`，也可在全部上傳後以檔案總位元組數為偏移傳送空的 `finalize`。閘道每個檔案最多接收 32 MiB，每次請求最多 8 MiB，每個檔案最多 256 片。分片保存在私有 `local` 磁碟，多程序部署時共用該磁碟。持同一 Key 將回傳的 `files/input-…` 填入 `batch.inputConfig.fileName`。透過 `/v1beta/{fileName}` 可讀取中繼資料或刪除暫存檔案。閘道驗證檔案並套用設定的限額，再將 JSONL 上傳至選定連線。批次工作受理後即可刪除暫存檔案。

上傳工作階段與暫存檔案各保留 48 小時，暫存檔案從上傳完成起計時。用 `./artisan ai:gateway:batch-files:prune --pretend` 預覽清理，移除 `--pretend` 即可分批清理到期檔案和中繼資料。在 `app/console/mod.rs` 登記同一命令即可定時清理。

```rust
Schedule::configure(|schedule| {
    schedule
        .command("ai:gateway:batch-files:prune", [])
        .cron("0 * * * *")?
        .without_overlapping();
    Ok(())
})?;
```

執行[工作排程器](../digging-deeper/scheduling.md)的程序應與閘道共用私有磁碟和用量資料庫。

公開模型對應可設定 `fallbacks`，依序嘗試備用連線。每項填寫 `provider` 和 `model`，例如 `[{"provider":"openai","model":"backup-model"}]`。無狀態請求遇到上游 429、5xx 等可重試錯誤時，閘道會嘗試備用連線。用戶端仍使用同一個公開名稱，每次嘗試使用同一個請求 ID 記錄。帶有工具、要求儲存輸出或已開始回傳的串流不會重送。

可觸發閘道切換的錯誤包括上游 HTTP 402、Groq Flex HTTP 498，以及明確回報餘額不足的 Anthropic Messages HTTP 400。若要允許憑證被拒後切換，請在 `accounts.<provider>` 下啟用 `fallback_on_unauthorized`。此設定涵蓋 HTTP 401 和明確回報金鑰無效的 xAI HTTP 400。帳號設有冷卻期時，憑證被拒會觸發冷卻。用量帳本記錄原始上游狀態。

可在 `config/ai_gateway.rs` 中設定 `accounts.deepseek.cooldown_seconds = 30`，讓具名上游連線在回傳 HTTP 429、503 或 529 後進入冷卻。上游有效的 `Retry-After` 優先，最長 24 小時。使用同一連線的所有公開模型共用冷卻狀態。可用連線都在冷卻時，閘道回傳 HTTP 503 及 `Retry-After`。多程序部署可將 `account_cache_store` 指向共用快取，例如 `redis`。

需要讓同一用戶端會話優先使用上一次成功的上游時，將 `account_session_ttl` 設為 1 至 86400 秒，並在每次請求傳送 `X-Session-ID`。會話依下游 Key 與公開模型隔離。首選連線仍須通過授權、冷卻與並行檢查。成功回應會更新有效期間。快取暫時無法使用時，閘道依設定順序選路。多副本可共用 `account_cache_store` 以維持會話黏性。

設定 `accounts.deepseek.max_concurrent_requests` 可限制該連線的並行請求數。使用同一快取的閘道程序共用槽位。串流請求會佔用槽位，直到結束或用戶端中斷連線。首選連線已滿時，閘道會在送出請求前檢查下一個可用連線。若所有可用連線的槽位都已滿，回傳 HTTP 503 和 `upstream_busy`。

多個 Key 共用權限時，可設定群組，並在 Key 中填寫 `group`。群組的 `models` 列出公開模型別名，選填的 `providers` 限制首選與備援時可以呼叫的上游連線。Key 也可再填寫 `models`，縮小群組授予的模型範圍。

```rust
"groups": {
    "support-team": {"models": ["support-chat"], "providers": ["deepseek", "openai"]},
},
"keys": {
    "support": {"key_env": "AI_GATEWAY_SUPPORT_KEY", "group": "support-team"},
},
```

將 `managed_keys.enabled` 設為 `true` 可啟用資料庫管理的 Key。選填的 `managed_keys.connection` 指定資料庫連線。先執行套件遷移，再為既有群組簽發 Key。

```shell
./artisan migrate
./artisan ai:gateway:key:create support-client support-team --expires-in=86400 --requests-per-minute=60
./artisan ai:gateway:key:list
./artisan ai:gateway:key:rotate KEY_ID
./artisan ai:gateway:key:revoke KEY_ID
```

簽發和輪替只回傳一次可用的 Bearer Token。資料庫儲存 SHA-256 摘要。輪替沿用 Key ID、群組、有效期限與請求額度。舊版、撤銷或過期的 Token 後續請求回傳 HTTP 401。需要自訂遷移時，執行 `./artisan vendor:publish --tag=ai-gateway-migrations`，重新編譯後執行遷移。發佈的檔案保留原始檔名，應用程式透過同名檔案覆寫套件遷移，並沿用既有的遷移記錄。

### Responses 工作階段壓縮 {#responses-compact}

發佈 OpenAI 協定模型時設定 `"endpoints": ["responses", "responses/compact"]`。向 `POST /v1/responses/compact` 傳送公開模型名稱和完整的內嵌會話 `input`。Codex 可使用 `/backend-api/codex/responses/compact`，啟用 `unversioned_paths` 後也可使用 `/responses/compact`。

保留回應的完整 `output` 陣列，作為下次 Responses 請求的輸入，並在後面附加新訊息。OpenRust 將加密壓縮項目綁定至簽發當時的閘道 Key、公開模型和上游連線。請完整保留壓縮項目，負責後續請求的閘道處理程序須設定相同的應用程式加密金鑰。

壓縮同步回傳並記錄上游回報的用量。該路由使用內嵌上下文，拒絕上游儲存的回應 ID、背景呼叫和共用上游資源參照。

一般 Responses 請求可設定 `"context_management": [{"type": "compaction", "compact_threshold": 200000}]`，也可在輸入末尾附加一個 `{"type": "compaction_trigger"}` 立即觸發壓縮。模型須同時發佈 Responses 與 Compact。閘道對 JSON、SSE 和 WebSocket 中完成的壓縮項目使用相同的歸屬保護。下次請求可內嵌傳回這些項目。

### Responses 持久回應 {#responses-state}

在使用原生 OpenAI Responses 連線的公開模型上設定 `"responses_state": true`，建立請求傳入 `"store": true`。JSON、SSE 和 WebSocket 均傳回不透明的 `resp_or_` 識別碼。使用同一閘道 Key 和公開模型，把此識別碼作為 `previous_response_id` 即可透過 HTTP 或 WebSocket 續接。需要儲存新回應時再次設定 `store`。

透過 `GET /v1/responses/{response_id}` 讀取已儲存的回應，透過 `DELETE /v1/responses/{response_id}` 刪除。讀取傳回 JSON，並隱藏上游的父回應識別碼。各閘道執行個體應使用同一應用程式加密金鑰和上游憑證。回應由上游連線儲存，保留期限由上游決定。此設定適用於一般生成時儲存回應。串流讀取及共用上游資源引用另行處理。

透過 `GET /v1/responses/{response_id}/input_items` 查看已儲存的輸入，支援 `limit`（1–100）、`order`（`asc` 或 `desc`）和 `include`。當 `has_more` 為真時，在相同回應的下一次查詢中把傳回的 `last_id` 傳給 `after`。閘道轉送前會驗證游標是否屬於該回應和 Key。

可將 `input_items` 傳回的已簽署條目識別碼作為頂層 `input` 陣列中明確 `item_reference` 的 `id`，並以同一已儲存回應作為 `previous_response_id`。閘道依父回應、Key、公開模型與上游連線驗證條目識別碼。檔案和圖片可使用內嵌附件。

### Responses 背景執行 {#responses-background}

用戶端停止查詢後，可執行 `artisan ai:gateway:responses:recover --limit=50` 派送已到輪詢時間的背景回應。Worker 使用原上游連線和憑證。上游傳回 404 時繼續輪詢。查詢收到 410 時，閘道將嘗試記為 `background_expired`，停止輪詢並釋放下游應收預留。未知的用量、輸出 Token 配額預留及上游成本預留會保留。匯入相符的供應商帳單後，可用 `ai:gateway:budget:reconcile` 核銷成本預留。

支援延時級別的 OpenAI Responses 上游可用 `background_options.completion_window` 選擇 `2h` 或 `8h`。請求須開啟 `background` 並省略 `stream` 或設為 `false`。閘道為延時級別明確傳送標準服務層級 `service_tier: "default"`，並依 Key、公開模型與上游連線限定 `continuation_id` 的範圍。預設的 `soonest` 時間窗支援串流回應。

在上下游費率中分別設定 `completion_windows`，例如 `{"2h":{"input":"0.70","output":"2.80"},"8h":{"input":"0.60","output":"2.40"}}`。金額為對應幣別的每百萬 Token 單價，可另填 `cache_read`、`cache_write` 與 `reasoning`。入帳時儲存選定的級別及費率，背景復原依原快照結算。缺少所選級別的一側金額待核對，設為拒絕未知費用的硬預算會攔截該請求。 [OpenAI 背景模式](https://developers.openai.com/api/docs/guides/background)

同時設定 `"background": true` 和 `"stream": true` 可接收 SSE。保存 `response.created` 傳回的閘道回應 ID 和最後一筆已儲存事件的 `sequence_number`。中斷後使用同一 Key 請求 `GET /v1/responses/{response_id}?stream=true&starting_after=<sequence_number>`。串流請求使用預設完成時限，續讀沿用原用量嘗試及費率快照。

開啟閘道用量持久化。對已啟用 `responses_state` 的模型，在 Responses JSON 請求中傳入 `"background": true`。上游狀態為 `queued` 或 `in_progress` 時，使用同一 Key 透過 `GET /v1/responses/{response_id}` 繼續查詢。透過 `POST /v1/responses/{response_id}/cancel` 取消。使用同一資料庫、應用程式加密金鑰及上游憑證的閘道執行個體可以接續查詢和取消。

閘道在讀到終態後結算原生成嘗試，查詢和取消不會另記生成嘗試。觀察到終態後可以刪除回應。上游決定保留期限，包括 `store: false` 時的暫時可用期限。背景串流、完成時間視窗選項及自動輪詢另行處理。

### Responses WebSocket {#responses-websocket}

在使用原生 OpenAI Responses 上游的公開模型上設定 `"responses_websocket": true`，可透過上游 WebSocket 轉送前台回合。同一通道且閘道 Key、公開模型和上游目標相符時，後續回合會重複使用連線。中斷後的下一個請求會重新連線。背景請求使用 HTTP。

啟用原生 WebSocket 的模型可在 `response.create` 中設定 `generate: false` 預熱上下文。下一輪在相同通道使用傳回的識別碼作為 `previous_response_id`。閘道依上游回報記錄用量，預熱失敗後捨棄該上游連線。

使用 HTTP 端點相同的 Bearer Key 連線到 `wss://your-app.example/v1/responses`。啟用 `unversioned_paths` 時也可使用 `/responses`。傳送 `response.create` JSON 文字訊框，讀取 Responses 事件直到 `response.completed` 或 `response.incomplete`。

```json
{
  "type": "response.create",
  "model": "support-chat",
  "input": "How do I return an item?"
}
```

為平行通道指定不同的 `stream_id`。每條連線最多四個活動通道，每個通道同時處理一個回應。事件攜帶所屬通道 ID。每輪沿用 HTTP 的身分驗證、路由、限額和用量記錄。關閉連線會取消所有正在生成的回應。

延續文字或用戶端函式對話時，將最近一次已完成回應的 ID 放入 `previous_response_id`，並在 `input` 中只提交新訊息或函式結果。沿用同一通道可續接，換一個 `stream_id` 可從仍在記憶體中的回應分叉。省略 `model` 時沿用原別名。`instructions` 僅用於當前輪次。每條連線保留最多四份歷史，每份上限為 512 KiB、256 項。重新連線、更換模型或收到 `previous_response_not_found` 時，重新傳送完整上下文。

文字訊框上限為 2 MiB，連線滿一小時後須重新連線。

### Codex 模型目錄 {#codex-model-catalog}

使用 Bearer 憑證請求 `/v1/models?client_version=0.170.0` 可取得 Codex 模型目錄。Codex 也可將基礎 URL 設為 `https://your-app.example/backend-api/codex`。此前綴提供 `/models`、HTTP 與 WebSocket 的 `/responses`，以及 `/responses/input_tokens`。目錄僅列出目前 Key 能透過 Responses 呼叫的公開模型。一般 OpenAI 和 Anthropic 模型端點沿用各自格式。

在公開模型對應中可選填 `codex` 物件，用來設定顯示名稱、說明、上下文視窗、輸入類型和推理選項。預設使用公開模型名稱作為顯示名稱，並宣告文字輸入。用戶端可帶上 `If-None-Match` 重複使用已授權的目錄。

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

在 Codex 中設定 Responses 連線，填入閘道基礎 URL（例如 `https://your-app.example/v1`）及下游 Key，並以公開別名作為模型。原生 Responses 上游支援用戶端工具命名空間。若要使用上游網頁搜尋，在公開模型設定 `"server_tools": ["web_search"]`。模型未啟用網頁搜尋時，在 Codex 用戶端設定使用 `web_search = "disabled"`。

使用 xAI 原生 Responses 時，在公開模型啟用所需工具。`code_interpreter` 使用 xAI 沙箱。`file_search` 只能搜尋 `file_search_collections` 授權的集合，請求中的每個集合 ID 必須完全相符。下游 Key 還須有權存取支援所有請求工具的原生連線。工具費用上限未知時沿用預算設定。啟用硬預算時預設拒絕這類請求，設定 `unknown: "monitor"` 可放行並保留計費觀察。

原生 OpenAI Responses 也支援 `file_search`，並使用公開模型的 `file_search_collections` 授權。呼叫端需要存取不同集合時，可發佈分別授權的模型別名。

```rust
"grok-tools": {
    "provider": "xai",
    "model": "grok-4.7",
    "endpoints": ["responses"],
    "server_tools": ["web_search", "code_interpreter", "file_search"],
    "file_search_collections": ["collection-id"],
},
```


### 閘道圖片生成與編輯 {#gateway-images}

在 `ai_gateway.models` 發布圖片模型時，明確列出 `images/generations` 與 `images/edits`。沿用 Key 或群組授權公開模型名稱。上游可用 OpenAI 連線，或在 `models.images` 設定圖片能力的 OpenAI 相容連線。

```json
{
  "catalog-image": {
    "provider": "openai",
    "model": "gpt-image-1",
    "endpoints": ["images/generations", "images/edits"]
  }
}
```

`POST /v1/images/generations` 接收 JSON，`POST /v1/images/edits` 接收 JSON 或 multipart。表單可傳單個 `image` 或有序 `image[]`，以及選用的 `mask`。JSON 參照可用連結或內嵌資料，共享閘道憑證下無法參照供應商檔案 ID。`stream: true` 透過 SSE 回傳局部及最終圖片。閘道記錄上游回報的用量，每個圖片呼叫只向上游傳送一次。設定了文字輸出 Token 配額的群組須透過另一個群組使用圖片模型。

發佈 Bedrock 文字生圖模型時，只列出 `images/generations`。回應透過 `data[].b64_json` 傳回 Base64 PNG。Titan Image Generator 單次 AWS 呼叫最多生成五張圖，直式和橫式分別對應 Bedrock 的 `768x1152` 和 `1152x768`。Stability Stable Image 使用長寬比和模型預設品質，每次生成一張。Bedrock 生成使用一般 JSON 回應。

啟用 Bedrock 圖片計費前，發佈並執行最新的 `ai-gateway-migrations`。在上游和下游費率中設定 `image`，用十進位字串表示對應幣別的每圖單價，例如 `"image": "0.04"`。依尺寸和品質分級時，設定 `image_tiers`，例如 `{"768x1152/premium": "0.08"}`。閘道依實際送往 Bedrock 的參數選擇費率，Stability 使用 `3:2/default` 這類鍵。未命中時使用 `image` 固定費率。兩項都缺少時，該方向金額保留待核對，硬預算也無法依該方向預留。帳本會儲存選中的 `image_tier` 和單價。只依圖片計費時將 `input` 和 `output` 設為 `"0"`。閘道依請求的 `n` 預留，再依實際傳回且通過驗證的圖片數結算。已知數量會顯示於用量帳本及 `/v1/usage` 的 `output_images`。未知供應商費用保留待核對，可用 AWS 帳單對帳。

### 閘道 Live 與 Sideband {#gateway-live}

設定 [Live 供應商連線](#live-webrtc)，在 `config/ai_gateway.rs` 以 `"endpoints": ["live"]` 發布模型。啟用 `ai_gateway.usage.enabled` 並執行 `ai-gateway-migrations`。將公開模型別名授權給呼叫端的閘道 Key。硬預算或輸出配額目前無法預占 Live 用量，相應請求會被攔截。

用 Bearer 閘道 Key 呼叫 `POST /v1/live`，在 JSON 或 multipart 中提交 `sdp` 和 `session`。用 `session.model` 選擇公開別名。Key 只有一個可用 Live 別名時可省略此欄位。回應本文是 SDP answer，`Location` 是閘道的 Sideband 路徑。Codex 用戶端可透過 `POST /backend-api/codex/realtime/calls` 呼叫 Codex Live 連線。

Codex 0.170.0 使用 WebRTC 時，將呼叫基礎 URL 設為閘道的 `/backend-api/codex` 前綴。V3 的 Sideband 也使用該前綴，V1 則附加 `/realtime`。閘道簽發帶 `rtc_` 前綴的本機呼叫 ID。V3 透過 `GET /backend-api/codex/{call_id}` 接入，V1 使用 `GET /backend-api/codex/realtime?call_id={call_id}`。兩者都須攜帶建立呼叫時的閘道 Key。

以同一個閘道 Key 連上 Sideband 路徑。每個工作階段同時只能有一個控制連線。原控制連線中斷並釋放後，可用同一個 Key 接回工作階段，包括從另一個閘道程序接回。工作階段固定繫結原上游連線及模型，一小時後到期。`ai-gateway-live` 執行器負責觀察無人控制的工作階段、向獲授權的用戶端讓出控制權，並在程序重啟後回收到期呼叫。至少在一個閘道程序啟用該執行器。每個程序最多並行觀察 32 個工作階段。更換上游連線或憑證前，應先結束現有工作階段，讓執行器可以使用原帳號完成回收。

從 `Location` 取得呼叫 ID，透過 `./artisan ai:gateway:usage:list --request-id=<call-id>` 查詢結果。閘道只記一次終態，閘道觀察到的工作階段時長保存在 `resource_usage.session_duration_ms`。供應商用量和金額仍可能未知。工作階段時長和轉錄音訊時長分別記錄。 查詢 Codex 呼叫的用量時，先移除 ID 的 `rtc_` 前綴。

### 閘道 xAI Realtime {#gateway-xai-realtime}

在 `config/ai_gateway.rs` 用 `"endpoints": ["realtime"]` 發布 `xai` 連線及上游語音模型，再向閘道 Key 授權公開別名。使用 Bearer Key 將 `GET /v1/realtime?model=<別名>` 升級為 WebSocket。Key 只有一個 Realtime 別名時可省略 `model`。啟用 `unversioned_paths` 後也可使用 `GET /realtime`。

連線內使用 xAI 原生 JSON 事件和音訊訊框，同一連線可完成多輪生成。送出 `response.cancel` 取消目前生成，收到對應的 `response.done` 後可開始下一輪。閘道固定該連線的模型和上游帳號，按授權驗證音色和工具，連線最長一小時。SDK 直連可用 `Ai::text_provider(...).xai_realtime_gateway().connect_xai_realtime(...)` 選擇具名 xAI 連線。

啟用持久化用量後，`ai:gateway:usage:list` 在 `resource_usage.billable_audio_duration_ms` 顯示供應商回報的最大累計計費時長。累計時長增加時即持久化，重複終幀不重複加時。這裡記錄觀察到的用量證據。設定硬預算或輸出配額而需要預占用量時，閘道會拒絕升級。

### 閘道語音合成 {#gateway-speech}

要開放 `POST /v1/tts`，為 `xai` 連線發布一個模型，並授權呼叫端的閘道 Key。可在 `config/ai_gateway.rs` 的 `models` 下加入以下範例。

```rust
"speech": {"provider": "xai", "model": "tts", "endpoints": ["tts"]}
```

使用 Bearer 閘道 Key，提交 xAI 的 `text` 和 `language` JSON 欄位。Key 恰好可存取一個語音合成別名時，閘道會自動選取它。有多個可用別名時，在請求的 `model` 欄位指定公開模型名稱。閘道向 xAI 發送原生請求，串流回傳 MP3、WAV、PCM、μ-law（`mulaw`）或 A-law（`alaw`）音訊。結算後結束 HTTP 回應，取消下載時關閉上游連線。設定 `with_timestamps: true` 會收到含 Base64 音訊及字元級 `audio_timestamps` 的 JSON 回應。可使用 xAI 內建音色或[目前 Key 名下的自訂音色](#gateway-custom-voices)。啟用 `unversioned_paths` 後也可呼叫 `POST /tts`。

啟用持久化用量後，Artisan 按嘗試顯示 `input_characters`。呼叫端的 `/v1/usage` 彙總已送出的字元數，包含失敗嘗試。閘道按原始 `text` 的 Unicode 純量值計數，包含空格和標記。發音替換及文字正規化不改變計數。

在上游與下游費率中分別設定 `speech_per_million_characters`，單位為所選幣別每百萬字元，使用十進位字串。僅供合成的費率可將 `input` 和 `output` 設為 `"0"`。硬預算依所選費率在送出前預占。失敗嘗試可能繼續占用上游預算，直到成本對帳完成。匯入供應商合成彙總帳單時使用 `category: "text_to_speech"`。

### 閘道自訂音色 {#gateway-custom-voices}

發布 xAI [語音合成別名](#gateway-speech)，啟用 `ai_gateway.usage.enabled`，發布並執行最新的 `ai-gateway-migrations`。音色管理與合成使用同一個 Bearer 閘道 Key。上游連線須有 xAI Custom Voices API 權限。xAI 目前要求 Enterprise 帳號開放 API 建立，並有地區限制。xAI 接收最長 120 秒的參考片段。

- `POST /v1/custom-voices` 接收 multipart 參考音訊 `file` 與 `name`、`language` 等選用的 xAI 中繼資料。Key 可用多個合成別名時，加入 `?model=<公開別名>`。閘道經私有暫存檔分塊上傳音訊，資料庫只保存歸屬及上游參照。
- `GET /v1/custom-voices` 列出目前 Key 名下的音色。`limit` 支援 1 至 1,000，預設為 100。使用回傳的 `pagination_token` 取得下一頁。
- `GET /v1/custom-voices/{id}` 讀取中繼資料，同一路徑的 `PATCH` 更新指定欄位。省略欄位會保留原值，傳 `null` 會清空該欄位。GET 路徑加 `/audio` 可串流下載原始樣本。`DELETE` 刪除音色並回傳 `{"deleted":true}`。
- 將回傳的 `voice_id` 與同一個合成別名傳入 `POST /v1/tts`。音色固定使用建立時的連線及上游帳號。更換連線憑證後，該目標無法存取原音色。其他 Key 即使共用上游憑證也無法存取這條音色。

啟用 `unversioned_paths` 後，也可透過 `/custom-voices` 呼叫上述操作。

### 閘道語音轉錄 {#gateway-transcription}

在 `config/ai_gateway.rs` 為 `xai` 連線設定上游轉錄模型與 `"endpoints": ["stt"]`，並向閘道 Key 授權公開別名。`POST /v1/stt` 接收 Bearer Key 和一個 multipart `file`。音訊檔案最大為 500 MB（500,000,000 位元組），multipart 本文總上限為 500 MB 加 256 KiB。支援宣告長度的請求和 HTTP 分塊上傳。錄音暫存在應用程式私人儲存空間，請求成功、失敗或斷線後關閉暫存檔。Key 只有一個轉錄別名時可以省略 `model`。有多個時，在 multipart 的 `model` 欄位指定公開別名。啟用 `unversioned_paths` 後也可呼叫 `POST /stt`。

閘道保留重複的 `keyterm` 和 `redact` 欄位，將音訊檔案放在最後上傳。原始 PCM、μ-law 和 A-law 須指定 `audio_format` 和受支援的 `sample_rate`。回應保留上游的時間戳記、說話者編號和音訊時長。啟用持久化用量後，Artisan 和呼叫端的 `/v1/usage` 可查詢上游回報的 `audio_duration_ms`。拒絕未知費用的硬預算會在送出前攔截請求。

在上游和下游費率中分別設定 `audio_per_hour`，即可按上游回報的音訊時長結算 xAI 轉錄。包含 `redact` 欄位時，兩側費率還需設定 `audio_redaction_per_hour`。明確填入 `"0"` 表示這項附加費用為零。費率使用十進位字串，單位為所選幣別每音訊小時。僅供轉錄的費率可把 `input` 和 `output` 設為 `"0"`。缺少費率或時長時，對應金額保留待核對。匯入供應商彙總帳單時使用 `category: "speech_to_text"`，即可按轉錄類別獨立對帳。

### xAI 獨立搜尋 {#gateway-xai-search}

將 xAI 連線發佈為閘道模型，在 `endpoints` 和 `server_tools` 中分別啟用要開放的搜尋操作。若該模型也提供一般推論，在 `endpoints` 中加入 `responses`。

```json
{
  "provider": "xai",
  "model": "<xAI model ID>",
  "endpoints": ["web_search", "x_search"],
  "server_tools": ["web_search", "x_search"]
}
```

攜帶閘道 Bearer Key 傳送 `POST /v1/web_search` 或 `POST /v1/x_search`，本文範例為 `{"query":"Rust release notes","max_results":5}`。`input` 也可用於提供查詢。若目前的 Key 可存取多個支援該操作的模型，須填入公開模型名稱 `model`。結果數量預設 5 筆，最多 20 筆。無版本別名須啟用 `unversioned_paths: true`。

X Search 可設定 `allowed_x_handles`、`excluded_x_handles`、`from_date`、`to_date`、`enable_image_understanding` 和 `enable_video_understanding`。兩個入口均回傳 `query`、`results`、`provider` 和 `max_results`。每筆結果包含有來源證據的 HTTP(S) `url`、`title` 和 `snippet`。

開啟閘道用量後，成功的搜尋記錄 `resource_usage.search_requests` 及上游回報的 Token 數和費用。要求確認費用上限的群組或帳號預算會在對上游送出前拒絕此類請求。

### TypeSafe System One 閘道 {#gateway-system-one}

透過現有 `typesafe` 連線發佈 `systemone` 模型。在閘道設定 `TYPESAFE_API_KEY`，用戶端攜帶閘道 Bearer Key 並使用公開模型名稱。

```json
{
  "public-jev": {
    "provider": "typesafe",
    "model": "jev-latest",
    "endpoints": ["systemone"]
  }
}
```

傳送 `POST /v1/systemone`，本文包含 `model`、字串或物件或陣列型別的 `state`，以及依問題名稱組織的非空 `questions` 物件。閘道支援同步 `noul`、`choice` 和 `score`。圖片資產可透過 SDK 直連 TypeSafe。

```json
{
  "model": "public-jev",
  "state": "I would like to return my order.",
  "questions": {
    "return": {"type": "noul", "instructions": "這是退貨請求嗎？"}
  }
}
```

應用透過 `Classification` 呼叫閘道時，使用 `system-one` 驅動，將連線 URL 設為以 `/v1` 結尾的閘道位址，設定閘道 Key 及公開分類模型名稱。要求確定輸出 Token 或費用上限的原則會在送出至上游前拒絕請求。

### Codex 獨立 Alpha Search {#gateway-alpha-search}

使用支援原生 Alpha Search 的 OpenAI 連線，將 URL 設為上游提供的基礎前綴，例如獲准使用的 `/v1` 或 `/backend-api/codex`。將公開模型的 `endpoints` 設定為包含 `alpha/search`，並在 `server_tools` 中允許 `web_search`。

```json
{
  "provider": "openai",
  "model": "<upstream model ID>",
  "endpoints": ["alpha/search"],
  "server_tools": ["web_search"]
}
```

攜帶閘道 Bearer Key 存取 `POST /v1/alpha/search` 或 `POST /backend-api/codex/alpha/search`。啟用 `unversioned_paths` 後可存取 `POST /alpha/search`。在 Codex 搜尋請求中填入公開模型名稱。

閘道保留上游搜尋結果及加密輸出。啟用用量持久化後，記錄成功的獨立搜尋請求及上游回報的 Token。此模式要求上游憑證具有 Alpha Search 權限。

已獲准透過 Responses 使用託管網頁搜尋的 Codex PAT，可在該連線的 `driver`、`url`、`key_env` 旁設定 `"alpha_search": "responses"`。用戶端仍使用原有的 Alpha Search 路徑與公開模型名稱。閘道存取連線的 `responses` 路徑，確認收到成功完成事件後將文字與引用轉成 Alpha Search JSON。連線模式預設為 `native`。

Codex 0.170.0 使用自訂 Responses 供應商時，將基礎 URL 設為以 `/backend-api/codex` 結尾，設定 `supports_standalone_web_search = true` 和參照閘道 Key 的 `env_key`。啟用 `features.standalone_web_search`，將 `web_search` 設為 `cached` 或 `live`。Codex 使用同一連線產生模型回應及執行 `web.run`，公開模型的 `endpoints` 也須包含 `responses`。

### Antigravity 閘道路徑 {#gateway-antigravity}

設定獲准存取 Antigravity 相容上游的 Anthropic 和 Gemini 協定連線，在 `config/ai_gateway.rs` 的 `accounts` 中為對應連線設定 `"platform": "antigravity"`，再發佈使用這些連線的模型別名。

專用路徑只調度已標記的帳號。帳號設定 `"mixed_scheduling": true` 後，也可供一般閘道路徑使用。兩種路徑都遵循 Key 和群組的模型及連線授權。

使用 `GET /antigravity/models` 或 `GET /antigravity/v1/models` 查詢獲准模型。Anthropic 呼叫使用 `POST /antigravity/v1/messages` 和 `POST /antigravity/v1/messages/count_tokens`。`GET /antigravity/v1/usage` 回傳目前閘道 Key 的用量。這些路徑使用 Anthropic 驗證標頭。

Google 用戶端以 `x-goog-api-key` 存取 `/antigravity/v1beta/models` 及單模型路徑。支援 `generateContent`、`streamGenerateContent` 及 `countTokens`。啟用專用路徑後重新產生路由快取。

### 接入 DeepSeek Harness {#dsh-model-connection}

在 DeepSeek Harness 中開啟 **設定 → 模型 → 新增模型供應商**，選擇 **自訂模型 API**。填入連線 ID、閘道下游 Key 以及對應協定的基礎 URL。

| DSH 協定 | 基礎 URL |
| --- | --- |
| OpenAI Chat Completions | `https://your-app.example/v1` |
| OpenAI Responses | `https://your-app.example/v1` |
| Anthropic Messages | `https://your-app.example` |
| Gemini API | `https://your-app.example/v1beta` |

使用 **取得可用模型** 選取模型，或透過 **新增模型** 手動輸入閘道發布的別名。儲存後，在對話輸入區選取該連線的模型。

### 閘道資料表 {#gateway-storage}

閘道依目前啟用的功能登記遷移。以下數量僅計算閘道資料表。

| 部署方式或功能 | 增加的資料表 |
| --- | --- |
| 使用環境 Key 純轉發 | 0 張 |
| 託管 Key | 1 張 Key 表，使用 `managed_keys.connection` |
| 持久化用量 | 1 張用量表，使用 `usage.connection` |
| 分組輸出配額 | 1 張配額表 |
| `billing.enabled` | 2 張表，儲存費用和調整記錄 |
| 設定分組或上游貨幣預算 | 2 張表，儲存預算窗口和結算記錄 |
| `billing.reconciliation = true` | 6 張表，儲存供應商報告、證據、彙總、分頁匯入和拉取斷點 |
| Gemini/Vertex 非同步批次端點 | 2 張表，儲存批次和批次檔案 |
| Gemini 上下文快取、xAI 語音合成或即時、Live、非同步圖片、xAI 影片、方舟影片 | 每項 1 張 |
| 全部啟用 | 21 張 |

計費、預算、輸出配額和持久化資源都需要啟用用量統計。供應商對帳還需要啟用計費。可以先關閉閘道路由，依已設定的功能開關執行遷移。啟用功能後，更新設定快取並執行 `./artisan migrate`。需要自訂遷移原始碼時，執行 `./artisan vendor:publish --tag=ai-gateway-migrations` 發佈目前功能的遷移，再重新建置。應用程式的同名檔案遵循相同的功能選擇。關閉功能會保留已建立的資料表及資料。處理在途工作前，保持對應資源和預算設定可用。

透過 `billing.reconciliation` 啟用供應商對帳後，可排程拉取 OpenAI 成本，也可執行匯入、讀報告、調整和預算核對。功能關閉時，相關命令會在存取資料表前回傳錯誤。即使關閉新請求計費，在途工作仍可依已儲存的價格快照結算。

從 5 檔案的閘道版本升級時，沿用應用程式原有的遷移帳本和具名連線，啟用所需功能後執行 `./artisan migrate`。新的逐表遷移會識別已記帳的合併遷移，保留其資料表、資料和帳本。如果舊資源遷移已執行而 Vertex 結果鍵遷移尚未執行，啟用 Gemini/Vertex 批次工作會補齊結果鍵欄位。此升級可安全重跑。

### 非同步圖片 Worker {#gateway-image-workers}

將 `image_tasks_disk` 指向 HTTP 和 Worker 程序皆可存取的私密磁碟。圖片任務使用應用程式的預設佇列連線，可透過 `image_tasks_queue_connection` 指定資料庫、Redis 等具名 Worker 連線。使用資料庫佇列時，執行應用程式內建的佇列遷移。

```shell
./artisan queue:work --queue=ai-gateway-images --memory=256
```

如果閘道設定了具名連線，將同一連線作為 `queue:work` 的第一個參數。佇列驅動有 `retry_after` 時，將其設為大於 310 秒，超過圖片任務的逾時時間。依圖片大小為該 Worker 設定記憶體上限。

將 `ai:gateway:images:dispatch` 加入排程，在派送中斷或佇列資料遺失後恢復待執行的任務。距離上次嘗試派送滿五分鐘的待執行任務可以重新入列。將 `ai:gateway:images:recover` 加入排程，使用已儲存的結果恢復中斷任務。已開始處理的任務不會由這兩個命令再次送往上游。

### 閘道資源輪詢 {#gateway-poll-queue}

執行 `./artisan queue:work --queue=ai-gateway-polls`，並每分鐘排程 `ai:gateway:poll:dispatch`，處理待核對的背景 Responses、xAI 影片及方舟影片。`ai:gateway:responses:recover` 和 `ai:gateway:videos:recover` 可以按資源類型派送。命令回傳派送數量。Worker 查詢既有的上游資源，並將結果寫入用量帳本。

透過 `ai_gateway.queue_connection` 覆寫應用程式預設佇列連線。圖片任務也可個別設定 `image_tasks_queue_connection`。輪詢去重使用應用程式的預設快取，快取驅動個別設定。佇列或快取資料遺失後，仍可從用量帳本重新派送。

AI SDK 的 OAuth 連線透過應用程式快取儲存加密的存取權杖。可在 OAuth 連線設定中使用 `cache_store`，選取支援鎖的具名快取。存取權杖快取使用應用程式加密金鑰。重新整理權杖的輪替和撤銷繼續使用持久憑證儲存。

### 持久化閘道用量 {#gateway-usage}

在 `config/ai_gateway.rs` 設定 `usage.enabled = true` 後執行遷移。多個執行個體共用用量資料庫時，可透過 `usage.connection` 指定連線。

```shell
./artisan migrate
./artisan ai:gateway:usage:list --limit=20
./artisan ai:gateway:usage:list --request-id=REQUEST_ID
```

啟用持久化用量後，閘道會先儲存上游回報的最終用量，再向用戶端傳送完成訊框。若串流在上游回報最終計數前結束，嘗試記錄會保留已收到的計數。

Artisan 嘗試清單的 `usage_state` 區分 `not_dispatched`（未送出）、`unknown`（未知）、`partial`（部分）、`final`（最終）與 `legacy`（歷史）。明確零值會保留。清單也會回傳可取得的送出時間、上游請求 ID 與回報模型。已記錄送出時間表示閘道已進入傳送步驟，中斷的嘗試仍可能需要對帳。

### Token 計費 {#text-billing}

將 `billing.enabled` 與 `usage.enabled` 設為 true。發布並執行閘道遷移。指定價格版本，按連線與上游模型設定成本費率，再按公開模型設定下游應收費率。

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

費率以十進位字串表示，單位為指定幣別每百萬 Token。分項定價時設定 `cache_read`、`cache_write` 或 `reasoning`。每筆費用使用請求時儲存的費率。缺少價格或用量證據時，金額可保留待核對。執行 `./artisan ai:gateway:usage:list --billing` 可查看成本、應收、價格版本與精確小數金額。每頁在同一條資料庫查詢中讀取用量和費用。啟用對帳後，該查詢也會讀取帳單證據。

`/v1/embeddings` 和 Gemini 的 `embedContent`、`batchEmbedContents` 只依輸入 Token 計算成本和應收。向量模型的費率可將 `output` 設為 `"0"`。上游明確回報零 Token 時金額為零，缺少輸入用量時金額保留待核對。

在 `groups.<群組>.rate_multiplier` 設定非負十進位字串，例如 `"0.5"`，可調整該群組的公開模型應收。倍率參與預留和結算，結算金額最後統一捨入。費率快照保留請求時使用的倍率。

每次上游嘗試各有一筆記錄。備援嘗試共用 `request_id`。記錄包含下游 Key 或群組、公開模型、連線、上游模型、回應狀態和供應商實際回報的 Token 數。缺少的用量保留為 `null`。帳本省略 Key 金鑰、請求本文和產生的文字。

在 `ai.providers` 中，為連線至自有閘道的 SDK 連線設定 `"forward_usage_context": true`。閘道為每次實際文字請求儲存 `consumer_invocation` 和從零開始的 `model_turn`。執行 `./artisan ai:gateway:usage:list --billing --invocation-id=<id>` 可查看相關嘗試，並用 `--invocation-scope=<scope>` 限定發起呼叫的 Key 範圍。各模型回合有獨立的閘道請求 ID。關聯識別碼不影響計費或請求去重。

SDK Agent 透過自有閘道使用 xAI 原生工具時，在 `ai.providers` 新增獨立連線並設定 `driver: "xai"`。URL 填寫以 `/v1` 結尾的閘道位址，憑證使用下游閘道 Key，`models.text.default` 填寫公開模型別名。設定 `store: false`，啟用 `forward_usage_context` 以關聯各模型回合。將 `ProviderTool::options` 傳給該 SDK 連線名稱。需要在回合間重播供應商工具結果或加密推理時，把公開模型固定到能讀取這些狀態的上游連線。

閘道先登記嘗試，再向上游送出請求。正常結束、出錯和取消都會結算。處理程序在結算前結束時，帳本可能留下 `pending` 記錄供核對。

使用發起模型呼叫的 Key，以 Bearer 或 `x-api-key` 驗證身分並請求 `GET /v1/usage?days=7`。回應包含該 Key 當日、累計與依 UTC 日期彙整的用量。`days` 可設為 1 至 90。遞補只算一次請求，並按實際向上游送出的次數統計嘗試。缺少的 Token 數維持 `null`。

`model_stats` 傳回目前 Key 最近 30 天依公開模型名稱彙整的用量。可用 `start_date` 與 `end_date` 指定 `YYYY-MM-DD` 格式的 UTC 日期，包含開始及結束當天。省略或無法解析的日期使用對應的預設值，此範圍僅影響 `model_stats`。

託管 Key 輪替後保留歷史。替換環境 Key 後，新憑證開始累積自己的歷史。維運人員可透過 Artisan 帳本查詢先前記錄及上游明細。

#### 拉取 OpenAI 組織每日成本 {#pull-openai-costs}

將 `OPENAI_ADMIN_API_KEY` 設定為具備組織成本讀取權限的憑證，再執行 `./artisan ai:gateway:billing:pull-openai <day> <project> <provider> --actor=operator`。日期使用已過去的 UTC 午夜 Unix 秒或 `yesterday`。指令依幣別匯入指定專案的每日金額。確認帳期資料完整後傳入 `--complete`。

使用相同參數重試可從已儲存的分頁繼續，或重試匯入已下載的報表。游標失效或需要重新取得尚未匯入的報表時，加 `--restart` 從首頁拉取。更正已成功匯入的報表時，使用較高的 `--revision`。

#### 匯入供應商成本證據 {#import-cost-evidence}

用 `./artisan ai:gateway:billing:import invoice.json --actor=operator` 匯入包含逐請求金額的供應商帳單。指令依 UTC 時間範圍、具名連線與上游請求 ID 比對。時間範圍包含起始時間，排除結束時間。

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

部分帳單使用 `complete: false`。更正時沿用來源、帳單 ID 和時間範圍並增加版本號。同版本同內容可重複匯入。用量清單的 `amount` 保留費率計算值，`actual` 顯示已有證據的供應商成本。幣別不符或報表衝突會保留供維運核對。

### 供應商彙總帳單 {#provider-cost-totals}

供應商依連線與幣別提供彙總時，透過同一匯入指令提交 `totals`。將供應商原始帳期換算為 UTC 時間戳記。Token 費用使用 `category: "tokens"`，其他費用分類保留原金額。

對帳 DeepSeek 時，從開放平台匯出用量。用成本 CSV 核對供應商金額，用用量 CSV 核對請求次數、快取命中、未命中及輸出 Token，並將原始帳期轉換為 UTC。尚未結束的帳期以 `complete: false` 匯入，帳期結束後重新匯出。彙總項目應與相同帳號、相同帳期的本機連線帳目比較。CSV 沒有請求 ID 時，保留報表原有的彙總粒度。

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

匯入時，閘道會將每個彙總項與對應連線、幣別和帳期的帳本比較。已確認的逐請求帳單證據優先於該筆的費率核算值。結果記錄供應商金額、本地記帳金額、帶正負號的差額，以及已定價和待確認的嘗試數。部分帳單、待確定成本與未對應的費用分類保留供核對。彙總差額保留在帳單層級。

使用匯入指令傳回的 `report_id` 執行 `./artisan ai:gateway:billing:report <report-id>`，可查看已儲存的明細、彙總差額與匯入記錄。

帳單分成多個檔案時，加入 `"page": {"number": 1, "total": 3}`，各檔案的來源、帳單 ID、版本、UTC 帳期與 `complete` 一致。用同一個指令依任意順序匯入各檔案。可透過 `billing:report` 的 `pagination.received_pages` 找出缺頁。閘道在收到全部頁面後合併帳單並記錄證據。所有分頁提交完畢且聲明 `complete: false` 時，仍按部分帳單處理。

### 借項與貸項調整 {#billing-adjustments}

執行 `./artisan ai:gateway:billing:adjust adjustment.json --actor=operator`，為已結算帳目追加借項或貸項。`direction: "cost"` 用於上游成本，`"receivable"` 用於下游應收。使用原帳目幣別，`reference` 填寫支持憑據或行號。若依據是已完整匯入的帳單，可附上該帳單的 `report_id`。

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

原始費率、金額與證據均保留。`usage:list --billing` 中的 `adjustments` 顯示借項、貸項、淨額及稽核明細。以同一次嘗試、相同方向與憑據編號提交相同內容可安全重試。原金額仍待確認時，淨額維持待核對。彙總帳單使用匯入時可確認的淨額。

### 分組每日貨幣預算 {#billing-budget}

在 `config/ai_gateway.rs` 啟用用量與計費，並執行閘道遷移。在 `groups.<群組>.budget` 設定預算。在 `billing.upstream.<連線>.<模型>` 中提供 `input_token_limit`，使用供應商確認的單次請求可計費輸入 Token 上限，包含快取 Token。下游費率使用與預算相同的幣別。同組所有 Key 及共用同一資料庫的閘道執行個體共享預算。

向量請求依整次上游呼叫的可計費輸入 Token 上限預留，不占用輸出額度。發佈批次向量入口時，需核對整批輸入的上限。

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

閘道限制對外生成的輸出 Token，並按應收上限預留。成功後按儲存的費率結算並釋放差額。未形成下游應收的失敗嘗試會釋放應收預留。缺少最終用量或請求送出後程序停止時，預留留在原 UTC 帳期。供應商實際回報導致應收超過聲明上限時，該群組在本帳期停止受理，實際費用仍可從帳本查看。

執行 `./artisan ai:gateway:budget:show team` 可查看目前 UTC 帳期的限額、預留、已在限額內入帳的金額及可用餘額。餘額不足時回傳 HTTP 429 和 `budget_exceeded`。無法確認上限的路由會回傳 `budget_unbounded`，也可透過 `unknown: "monitor"` 允許通過，並保留通常的用量與計費。

程序重新啟動後，可執行 `./artisan ai:gateway:budget:recover team` 釋放已逾時且未寫入對外送出標記的預留。預設等待 300 秒，可用 `--after=秒數` 和 `--limit=筆數` 調整掃描。復原會在同一交易中關閉嘗試及費用記錄並釋放預留。一般已對外送出的嘗試會繼續保留供對帳。

若 Titan 批次在最終結算前中斷，復原指令會在同一交易處理整批，即使筆數超過 `--limit`。復原會釋放下游應收預留，依已儲存的費率結算已確認的輸入用量，並保留已送出但用量未知的帳號預留。逾時檢查包含最近的送出時間。請在確認原請求已停止後執行復原。

### 上游帳號每日成本預算 {#upstream-cost-budget}

在 `accounts.<連線>.budget` 使用與分組預算相同的欄位，幣別須與上游費率一致。該帳號的預算涵蓋經過此連線的所有公開模型和群組。兩種預算同時適用時，閘道會在對外送出前用同一交易預留上游成本與下游應收。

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

帳號餘額不足時，閘道可選擇另一個有權限的上游。所有可用帳號的預算都不足時，回傳 HTTP 429 和 `upstream_budget_exceeded`。失敗嘗試的上游成本無法確認時，仍會保留成本預留。這次嘗試的下游應收可獨立記為零。

執行 `./artisan ai:gateway:budget:show openai --account` 查詢帳號餘額，用 `./artisan ai:gateway:budget:recover openai --account` 依連線復原逾時且未對外送出的嘗試。一筆嘗試同時預留兩種預算時，復原會一併釋放。

供應商帳單或借貸項確認費用後，執行 `./artisan ai:gateway:budget:reconcile <attempt-id> --direction=cost --reference=<憑據編號> --actor=operator`。核對下游應收時改用 `--direction=receivable`。指令在原預算帳期內結算已確認金額。重複提交相同憑據編號會傳回原記錄，更正金額時使用新的憑據編號。費用超出原預留上限時，本帳期停止新增呼叫，實際金額仍可核對。

執行 `./artisan help ai:gateway:budget:reconcile` 可依應用程式目前的語言查看閘道命令說明。應用程式可在 `lang/vendor/ai-gateway/<locale>/console.json` 中覆寫 `commands.<命令>.description` 或 `commands.<命令>.arguments.<參數>`。各語言共用相同的命令名稱、參數名稱與選項名稱。

### 群組輸出 Token 配額 {#gateway-output-quota}

啟用用量帳本並執行遷移後，可在群組設定輸出 Token 配額。同群組所有 Key 在各閘道執行個體共用每日額度，於 UTC 午夜重設。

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

閘道依 `max_output_tokens` 限制每次嘗試，送出請求前先預留額度。請求指定較小的輸出上限時，會減少預留。成功回應依供應商回報的輸出 Token 結算。失敗、取消或缺少最終用量時保留預留直到時段重設。每次備援都需要個別預留。

額度不足時傳回 HTTP 429 和 `Retry-After`。若供應商回報的輸出超過預留，該群組停止接收新的生成請求，直到下一個時段。配額支援 Chat Completions、Responses 和 Anthropic Messages 生成。Token 計數和 Embeddings 沿用請求次數限制。

## 持久對話 {#conversations}

讓 Agent 實作 `RemembersConversations` 即可把對話存到應用程式資料庫。先發佈遷移，重新編譯應用程式，再執行遷移。

```bash
cargo run --features ai -- artisan vendor:publish --tag=ai-migrations
cargo run --features ai -- artisan migrate
```

預發佈版本使用一份 SDK 遷移和四份閘道遷移。開發環境若已執行早期拆分遷移，請使用新的資料庫，並在重新發佈前清除應用程式中舊的 AI 遷移副本。

```rust
use openrust_ai::{ConversationParticipant, RemembersConversations};

impl RemembersConversations for SupportAgent {}

let participant = ConversationParticipant::new("customer", authenticated_id);
let first = agent.for_participant(participant.clone()).prompt("Hello").await?;
let next = agent.r#continue(first.conversation_id, participant).prompt("Continue").await?;
```

繼續對話時傳入已驗證參與者的類型和 ID。`for_user(&user)` 可直接為已驗證的使用者開啟對話。`continue_last_conversation(participant)` 查詢該參與者與同一 Agent 類型的上一段對話，沒有歷史時則開啟新對話。

SDK 將已完成的使用者訊息和助理訊息一起儲存。下一次提示依時間順序讀取最近 100 則訊息，可在 `config/ai.rs` 中調整 `conversations.max_messages`。資料庫預設沿用應用程式連線，也可用 `AI_CONVERSATIONS_CONNECTION` 指定具名連線。歷史頁面使用 `Ai::conversation_store()?.paginate_conversation_messages(id, &participant, 15, cursor)` 從最新訊息開始游標分頁。串流對話使用 `stream()`，將回傳的 `response` 交給 SSE 轉譯器。呼叫開始後即可讀取對話 ID。SDK 在傳送最終完成事件前儲存該輪訊息。工具步驟完成後如果上游請求出錯，SDK 會保留已完成的步驟並將助手訊息標記為 `failed`。首個工具步驟完成前發生的上游錯誤不會寫入新訊息。最終結構化輸出無效時，也依同樣規則儲存已完成的工具步驟。宣告了回應結構的 Agent 可使用 `prompt_structured()` 或 `stream_structured()`。

預設資料庫儲存使用成功連線的經濟型文字模型為新對話產生標題。標題 Agent 最多讀取第一條提示詞的 500 個顯示欄。可在 `config/ai.rs` 將 `conversations.generate_title` 設為 `false`，或設定 `AI_CONVERSATIONS_GENERATE_TITLE=false`，直接使用 50 個顯示欄的預覽。標題產生失敗時使用 100 個顯示欄的預覽。Agent Fake 可以透過 `ConversationTitleAgent::fake` 指定標題。

執行已發佈的遷移前，可在 `config/ai.rs` 中設定 `conversations.tables.conversations` 和 `conversations.tables.messages`，也可用環境變數 `AI_CONVERSATIONS_TABLE` 和 `AI_CONVERSATION_MESSAGES_TABLE`。預設表名為 `agent_conversations` 和 `agent_conversation_messages`。使用兩個不同的 SQL 識別碼，可含字母、數字和底線，也可使用資料庫支援的 Schema 前綴。遷移、應用程式執行和回復必須使用同一套設定。既有部署要變更表名時，先遷移現有資料表及資料，再切換設定。

已完成的 SDK 助手訊息會儲存模型、彙總用量，以及 `steps` 中各步驟的實際模型、用量、結束原因和工具結果。既有歷史可繼續讀取原有步驟資料。繼續對話時，SDK 依序將助手的工具呼叫及已記錄結果交給模型。`conversations.max_messages` 在展開前限制讀取的儲存列數，歷史分頁仍逐列傳回訊息及其 `steps`。手動建立歷史時，先呼叫 `Message::assistant_with_tool_calls`，再用 `Message::tool_results` 加入結果。

連線、驗證資料和請求模型相同時，工具步驟可以重播 Chat Completions 私人推理、Responses 加密推理、Anthropic 簽名區塊或 Gemini 思考簽名。供應商回報具體模型版本時，仍可用同一個請求別名重播。變更連線或模型時使用已記錄的工具呼叫與結果。公開歷史、回呼與串流事件沿用原有回應結構。

對話訊息和待審批快照在資料庫儲存檔案參照。附件預設寫入 `local` 磁碟，檔案可見性為私人。可在 `config/ai.rs` 設定 `conversations.attachments.disk`，或使用 `AI_CONVERSATION_ATTACHMENTS_DISK` 為多個應用程式程序設定共用的私人磁碟。變更設定時，須保留既有紀錄所參照的磁碟。

需要其他對話後端時，實作 `ConversationStore`，並在應用程式啟動時透過 `Ai::set_conversation_store(Arc::new(store))` 登錄。`Ai::conversation_store()` 回傳目前的儲存實作。實作負責檢查參與者歸屬，並以原子操作儲存使用者和助手訊息。需要持久工具審批時使用 `DatabaseConversationStore`。自訂儲存可實作 `supports_attachments` 和 `store_turn_with_message` 以支援附件。

匯入歷史記錄時，可透過 `Ai::conversation_store()` 依序呼叫 `store_conversation`、`store_user_message` 和 `store_assistant_message`。建立時可傳入既有 ID，傳入 `None` 會產生 UUIDv7。每次寫入都需要參與者，新增訊息時會核對會話歸屬。使用者附件由預設資料庫後端寫入設定的私有磁碟。儲存助手訊息時可傳入 `Some(&error)`，記錄會標示為 `failed` 並保存錯誤摘要。每次呼叫各自提交，普通 Agent 會話仍以整輪為單位進行不可分割的儲存。

## 文字生成選項 {#text-generation-options}

在 Agent 上設定輸出 Token 上限與取樣參數。匿名 Agent 用 `with_generation_options`，具名 Agent 實作 `Agent::generation_options`。這些選項也用於結構化輸出與串流工具續步。Agent 中介層可覆寫目前步驟的選項。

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

驅動會產生供應商協定所需的欄位。Anthropic 只向支援取樣的 Claude 模型傳送取樣參數。兩項都設定時，優先傳送 temperature。

### 供應商擴充選項 {#provider-options}

匿名 Agent 用 `with_provider_options` 為具名連線設定擴充欄位，具名 Agent 可實作 `Agent::provider_options`。只有所選連線的擴充欄位會隨請求傳送，並保留在該連線的工具續步中。模型、訊息、串流模式與結構化 Schema 等欄位透過 SDK 設定。Gemini 的 `generationConfig` 可以追加擴充欄位。

```rust
use openrust_ai::{Agent, ProviderOptions, agent};
use serde_json::json;

let options = ProviderOptions::from_iter([("reasoning".into(), json!({"effort": "low"}))]);
let assistant = agent("Keep the answer concise.")
    .with_provider_options("openai", options);
let response = assistant.prompt("Summarize our return policy.").await?;
```

## 文字摘要 {#text-summarization}

匯入擴充 trait 後，`Str` 與 `Stringable` 共用同一個摘要 Agent，預設要求不超過三句。`summarize_with` 可傳入句數，並用一般的 `PromptOptions` 指定連線、模型與逾時。

```rust
use openrust::support::Str;
use openrust_ai::{PromptOptions, Summarizes, SummarizesText};

let short = Str::summarize(article).await?;
let detailed = Str::of(article)
    .summarize_with(5, PromptOptions::default())
    .await?;
```

摘要使用所選連線的 `models.text.cheapest`。Agent 也可選擇 `TextModelTier::Smartest`，使用 `models.text.smartest`。OpenAI 預設可用 `OPENAI_MODEL_CHEAPEST` 與 `OPENAI_MODEL_SMARTEST` 設定，其他預設可在其模型變數上加相同後綴。未設定的檔位會改用連線的預設模型，明確指定的模型優先。

## 圖片附件 {#prompt-images}

```rust
use openrust_ai::{Agent, ImageAttachment, agent};

let photo = ImageAttachment::from_storage("photos/sample.png", None).await?;
let response = agent("Describe the scene.")
    .with_attachments([photo])
    .prompt("What can you see?")
    .await?;
```

上傳圖片用 `ImageAttachment::from_upload(&file)` 讀取，本機檔案用 `ImageAttachment::from_path(path).await`，位元組用 `ImageAttachment::from_bytes(bytes)`。具名 Agent 透過 `Agent::attachments` 提供附件，匿名 Agent 可用 `with_attachments`。

所選模型須支援圖片輸入。OpenAI Responses、Chat Completions、Anthropic Messages 與 Gemini 分別使用原生圖片格式。SDK 接收 PNG、JPEG 與 WebP，單次最多 16 張，原始圖片總量須小於 50 MB，同時受供應商限制。可只傳送圖片，也可附上文字。附件會隨本輪呼叫及工具續步。

### 文件附件 {#document-attachments}

使用 `DocumentAttachment` 讀取 PDF、UTF-8 文字文件或 Markdown。支援 `from_bytes(filename, bytes)`、`from_upload(&file)`、`from_path(path).await` 與 `from_storage(path, disk).await`。混合傳入圖片和文件時，用 `Attachment` 統一型別，保留傳入順序。

```rust
use openrust_ai::{Agent, Attachment, DocumentAttachment, ImageAttachment, agent};

let report = DocumentAttachment::from_storage("reports/quarterly.pdf", None).await?;
let chart = ImageAttachment::from_storage("reports/chart.png", None).await?;
let response = agent("Review the quarterly report.")
    .with_attachments([Attachment::from(report), Attachment::from(chart)])
    .prompt("Summarize the results.")
    .await?;
```

請選擇支援文件的模型。Responses、Anthropic Messages 與 Gemini 接收這三種格式。Chat Completions 僅接收 PDF。圖片與文件共用每次提示詞的附件數量及大小上限。

透過 `Message::user_with_attachments(text, attachments)` 和 `with_messages` 可為指定的歷史使用者訊息新增附件。歷史與本輪合計最多 16 個檔案，原始資料必須小於 50 MB。在 Rust 中透過 `Message::attachments` 讀取檔案。一般訊息的 JSON 表示包含角色和文字。

## Agent 工具 {#agent-tools}

實作 `Tool` 的名稱、描述、JSON Schema 和非同步 `handle`。用 `ToolRequest::validate` 執行框架驗證規則，或透過 `decode` 讀取 Rust 型別的參數。工具可以讀取上游呼叫 ID 和本次執行的獨立 ID。

```rust
let response = agent("回答前先查目錄。")
    .with_tools(vec![std::sync::Arc::new(LookupInventory)])
    .prompt("還有多少庫存？")
    .await?;
let answer = response.text;
```

工具呼叫支援 Chat Completions、Responses、Anthropic Messages 和 Gemini GenerateContent 的一般與串流請求。Claude 和 Gemini 會收到原始模型內容及工具結果，讓供應商核對簽章。SDK 即時送出文字，在下一次模型呼叫前送出完整的工具呼叫及結果。預設 SSE、Vercel UI 和 AG-UI 都提供對應的工具事件。Agent 用原呼叫 ID 把結果送回模型，並在回應中提供 `tool_calls` 和 `tool_results`。用 `with_max_steps(n)` 限制模型步驟數。最後一個步驟提出的工具呼叫會記錄為失敗結果，工具不會執行。

### 工具執行事件 {#tool-execution-events}

透過 `Event` 門面監聽 `InvokingTool`、`ToolInvoked` 和 `ToolFailed`。事件共用 Agent 呼叫 ID 和本次處理器執行的工具呼叫 ID。`event.invocation.call` 包含工具名稱、供應商呼叫 ID 和實際參數，其中包含審批時的編輯。終態事件提供結果或型別化錯誤及處理器耗時。等候審批、遭拒絕或略過的呼叫不會執行處理器或分派執行事件。

### 選擇工具 {#tool-choice}

匿名 Agent 使用 `with_tool_choice`，具名 Agent 實作 `Agent::tool_choice`。`Auto` 讓模型自行選擇，`None` 禁止呼叫，`Required` 要求至少呼叫一個工具。`ToolChoice::tool(name)` 指定已註冊的工具。強制呼叫與指定工具只套用於第一步，後續步驟可根據工具結果繼續回答。

```rust
use std::sync::Arc;
use openrust_ai::{Agent, ToolChoice, agent};

let response = agent("Check inventory before answering.")
    .with_tools(vec![Arc::new(LookupInventory)])
    .with_tool_choice(ToolChoice::tool("lookup_inventory"))
    .prompt("Is this item in stock?")
    .await?;
```

### 相似度搜尋工具 {#similarity-search}

`SimilaritySearch::using_model` 把工具收到的查詢文字轉成向量，再透過 Eloquent 查詢文件並回傳業務欄位。需要附加應用程式查詢條件時使用 `using_model_with`，也可用 `using` 提供非同步檢索函式。`rerank` 接收從每筆結果擷取文字的函式與選用的回傳筆數，並使用已設定的重排序連線。

產生 Schema 時，預設工具說明與 `query` 參數說明使用目前語言。可在 `lang/vendor/ai/<locale>/tools.json` 覆寫 `similarity_search.description` 與 `similarity_search.query`。明確呼叫 `with_description` 時，直接採用應用程式提供的說明。

```rust
use std::sync::Arc;
use openrust_ai::{Agent, SimilaritySearch, agent};

let search = SimilaritySearch::using_model::<PolicyDocument>("embedding", 0.6, 15)?;
let response = agent("Search the policy documents before answering.")
    .with_tools(vec![Arc::new(search)])
    .prompt("When can I return an order?")
    .await?;
```

### 將 Agent 作為工具 {#agent-as-tool}

用 `AgentTool::new(your_agent)` 包裝子 Agent，再和一般工具一樣傳給父 Agent。預設使用子 Agent 的型別名稱，工具要求提供 `task` 字串。實作 `CanActAsTool` 並呼叫 `into_tool()` 可明確指定名稱和說明。子 Agent 實作了 `HasStructuredOutput` 時，可透過 `with_structured_output()` 將其 JSON 字串作為工具結果。

子 Agent 使用自己的指令、模型和連線，父 Agent 只提交這項任務。即使父 Agent 正在串流輸出，子 Agent 完成後也會一次回傳工具結果。

預設工具說明與 `task` 參數說明會在產生 Schema 時，依目前應用程式語言及其後備設定解析。可在 `lang/vendor/ai/<locale>/tools.json` 覆寫 `agent.description` 或 `agent.task`。說明中的 `:agent` 會替換成工具名稱。

### MCP 用戶端工具 {#mcp-tools}

應用程式透過已連線的 `rmcp` 用戶端選擇要提供給 Agent 的工具，再將連線對端和工具定義傳給 `McpTool::new`。MCP 的連線、驗證與傳輸由應用程式管理。模型看到帶有 `mcp_tools_` 前綴的工具名稱，OpenRust 呼叫 MCP 時會送出原本的名稱與參數。參數 Schema 無法表示時，模型會看到空參數物件，MCP 服務仍會收到模型實際提供的參數。

```rust
use std::sync::Arc;
use openrust_ai::{McpTool, agent};

let tool = McpTool::new(client.peer().clone(), definition)?;
let assistant = agent("").with_tools(vec![Arc::new(tool)]);
```

可用 `with_approval` 為工具呼叫指定應用程式審批策略。`annotations()` 會傳回 MCP 服務公布的提示。

使用 Streamable HTTP 時，在應用程式的 `rmcp` 依賴啟用 `transport-streamable-http-client-reqwest`，透過 `StreamableHttpClientTransport` 建立連線。共用同一個 MCP 工作階段的 Agent 呼叫可重複使用該連線對端。

若要將應用程式自身的 MCP 服務工具直接提供給 Agent，可將工具定義和非同步處理函式傳給 `McpServerTool::new`。處理函式接收 `CallToolRequestParams` 並傳回 `AiResult<CallToolResult>`。Agent 使用工具原名，並可沿用應用程式審批策略。參數 Schema 無法表示時，建立配接器會傳回 `AiError::InvalidSchema`。

### Agent 技能 {#agent-skills}

用 `Skill::from_directory` 開啟含有 `SKILL.md` 的目錄。YAML 中繼資料宣告技能名稱與說明，Markdown 正文提供操作指引。也可用 `Skill::new` 在 Rust 中定義技能，透過 `files` 提供內嵌資源。

匿名 Agent 可用 `with_skills` 宣告技能，具名 Agent 可實作 `Agent::skills`。來源可為 `Skill`、包含多個技能的目錄或解析函式。實際呼叫準備工具時執行解析函式。Agent 同時註冊了 `LoadSkill` 時，OpenRust 會把宣告的技能合併至該工具。

模型呼叫 `load_skill` 時，傳入 `name` 讀取操作指引和檔案清單，另傳相對 `path` 讀取不超過 256 KiB 的 UTF-8 配套檔案。工具提示使用應用程式目前的語言。

使用 `LoadSkill::new` 可直接註冊已解析的技能。`LoadSkill::from_sources([])` 會從應用程式的 `resources/skills` 目錄尋找技能。

```rust
use openrust_ai::{Skill, agent};

let skill = Skill::from_directory("resources/skills/catalog")?;
let assistant = agent("").with_skills(skill);
```

### 工具審批策略 {#tool-approval}

實作 `Tool::should_request_approval` 可依工具參數要求審批。目前呼叫沒有可恢復的審批上下文時，SDK 在執行該步驟的任何工具前回傳 `AiError::ApprovalNotResumable`。一般回應的錯誤包含待審批的呼叫 ID、工具名稱、參數及原因。

```rust
use openrust_ai::{Approval, ToolRequest};

impl Tool for TransferFunds {
    fn should_request_approval(&self, request: &ToolRequest<'_>) -> Option<Approval> {
        let amount = request.get("amount")?.as_u64()?;
        (amount > 100).then(|| Approval::new(Some("Confirm this amount.".into())))
    }
}
```

### 工具審批後恢復對話 {#resume-tool-approval}

`SimilaritySearch`、`AgentTool`、`McpTool` 和 `McpServerTool` 支援用 `require_approval(Some(reason))` 在執行前暫停，並在待審批請求中附上原因。用 `require_approval(None)` 可以請求審批而不附原因。呼叫 `without_approval()` 可清除審批要求。

兩個 MCP 配接器都可透過 `with_approval` 根據目前的工具參數決定是否暫停。對同一個工具實例，每次設定審批都會取代先前的策略。

用 `./artisan vendor:publish --tag=ai-migrations` 發布 AI 遷移，重新建置應用程式以註冊遷移檔案，再執行 `./artisan migrate --force`。實作 `RemembersConversations` 的 Agent 可透過 `prompt_with_approvals` 在執行目前批次的任何工具前暫停。

```rust
use openrust_ai::{ApprovalResponse, Decision, RemembersConversations};

let result = agent
    .for_participant(participant.clone())
    .prompt_with_approvals(prompt, Default::default())
    .await?;

if let ApprovalResponse::Pending(pending) = result.response {
    let conversation_id = result.conversation_id;
    let approval_id = pending.id;
    // 已驗證的參與者提交決定後，再恢復執行。
    let _result = agent
        .r#continue(conversation_id, participant)
        .resume_approval(&approval_id, Decision::approve_all())
        .await?;
}
```

使用 `result.response.has_pending_approvals()` 可檢查非串流對話回應是否含有待審批的工具呼叫。核准完成後，`ApprovalResponse::Completed(response)` 包含 `Box<AgentResponse>`，可直接透過 `response.steps` 讀取模型步驟。

保留對話 ID 和審批 ID。在同一已驗證的參與者和 Agent 下，用 `pending_approvals_for` 重新讀取待審批項目，再顯示給使用者。使用 `resume_approval` 提交每筆請求的決定。`Decisions::new` 支援逐項核准、拒絕或編輯參數，也可為其餘項目套用預設決定。

使用 `Decision::reject(None)`、布林值 `false` 或空白結果直接拒絕時，本輪在儲存審批決定和已執行的工具結果後結束，後續模型用量為零。若希望模型依拒絕結果繼續，請傳入非空結果，例如 `Decision::reject(Some("使用者要求保留原金額".into()))`。同一批次中已明確核准的工具仍會執行。

`ToolResult.denied` 表示審批拒絕，`ToolResult.failed` 表示執行失敗。`successful()` 會同時檢查兩者，`error()` 會回傳未成功的結果文字。Vercel 串流以 `tool-output-denied` 表示拒絕，AG-UI 會在工具結果的 `metadata.denied` 回報拒絕。手動建立結果時可使用 `ToolResult::new(id, name, result)`，再依需要設定旗標。

`ToolResult.arguments` 保存呼叫使用的參數，包括審批通過的編輯。拒絕時保留原擬呼叫參數。舊記錄缺少該欄位時會以空映射讀取。

Responses 工具呼叫有獨立的項目 ID 與關聯 ID 時，`ToolCall.id` 保存項目 ID，`result_id` 保存協定關聯 ID。提交審批決定時使用審批請求回傳的 ID。上游結果和歷史重播優先使用 `result_id`。

審批暫停時，對話歷史會立即顯示本輪使用者訊息和狀態為 `paused` 的助手訊息。恢復後，工具結果會寫回同一則助手訊息。再次暫停或完成仍沿用該訊息的 ID，完成或失敗時更新狀態。附件參照隨原使用者訊息保留。

審批恢復會在下一次模型請求前儲存這一步的工具結果。應用程式可按同一參與者、Agent、對話和審批 ID 呼叫 `approval_results_for`，讀取已儲存且仍在處理中的結果。完成後可從對話歷史讀取結果。如果恢復程序在續跑途中結束，仍可查詢已儲存結果，重複提交同一審批會被拒絕，以防工具重複執行。

使用 `Decision::edit` 時，工具會以審批後的參數執行。審批快照會將變更後的參數和結果一起儲存，完成後的回應與對話歷史也會保留實際執行參數。重播到需要原生推理區塊的同一連線與模型時，SDK 依供應商協定保留原始區塊，並附上實際工具結果。通用協定重播會使用編輯後的參數。

SDK 在恢復前驗證參與者、Agent 和供應商連線，同一待審批批次只能由一個請求領取。目前審批有效期為 24 小時。領取後的請求失敗或中斷時，工具可能已執行，SDK 不會自動重播。工具執行後如果下一次模型請求失敗，SDK 會把已完成結果儲存到失敗的對話回合，並結清審批。審批快照透過私人檔案參照保留本輪與歷史中的圖片及文件。恢復時先驗證參與者、Agent 和連線，再讀取檔案。

需要串流輸出時，透過 `stream_with_approvals` 建立回應，並使用既有的 SSE 配接器。SDK 先儲存快照，再發出審批事件。預設的 `tool_approval_request` 事件包含 `conversation_id` 與 `approval_id`。Vercel 在 `data-tool-approval` 中交付批次 ID，並為每個呼叫傳送 `tool-approval-request`。AG-UI 在各中斷項目的中繼資料中交付 ID。用 `resume_approval` 提交決定，恢復對話並接收一般回應。

如需串流續跑，呼叫 `resume_approval_stream(&approval_id, decisions)` 並回傳現有 SSE 配接器產生的回應。工具結果儲存後會先送出，接著交付模型增量。下一步再次需要審批時，繼續使用同一個審批 ID。最終結束訊框會在對話寫入成功後送出，歷史保留暫停前與續跑後的步驟及累計用量。

應用程式顯示審批錯誤時，文字使用目前的語言。可在 `lang/vendor/ai/<locale>/errors.json` 的 `approval` 下覆寫個別訊息。選擇 HTTP 狀態或決定是否重試時，可比對 `AiError` 的個別變體。

監聽 `openrust_ai::events::ToolApprovalRequested::NAME` 取得已儲存的審批請求，監聽 `ToolApprovalResolved::NAME` 取得已儲存的處理結果。型別化事件攜帶對話、參與者、Agent 型別、呼叫和審批識別碼。處理完成事件提供該批審批的工具結果。

## Agent 排隊 {#queued-agents}

匿名 Agent 可用 `agent(...).queue(...)`，帶 Schema 時用 `agent(...).with_schema(schema).queue(...)`。在應用程式和 Worker 中透過 `AnonymousAgent::register_queue_then` 與 `AnonymousAgent::register_queue_catch` 註冊具名回呼。實作 `HasStructuredOutput` 的具名 Agent 使用 `queue_structured` 或 `queue_structured_with`。匿名工作保存可序列化設定與歷史。應用程式和 Worker 使用同一私有 `local` 磁碟還原目前及歷史附件。派送時會拒絕本機工具、技能和中介軟體。

讓具名 Agent 派生 `Serialize` 和 `Deserialize`，實作 `QueueableAgent` 並提供穩定的 `QUEUE_JOB` 名稱。在應用程式服務提供者的 `boot` 方法裡，從應用程式取得 `QueueManager`，呼叫 `TicketAgent::register_queue(queue.as_ref())` 註冊。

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

用 `queued_then` 和 `queued_catch` 將回呼名稱解析為具型別的函式。成功回呼接收還原後的 Agent 和 `AgentResponse`，失敗回呼接收 Agent 和工作終止錯誤。重試和退避沿用框架佇列。工作可能重複投遞，因此回呼中的寫入需要具備冪等性。上游金鑰由 Worker 的具名連線設定提供。

### 廣播串流事件 {#broadcast-agents}

`broadcast_now` 立即發布各事件，`broadcast` 透過框架佇列投遞事件。兩者都傳回串流，消費串流或傳回 `to_response()` 後才會開始傳送。使用者資料應透過私人頻道發布，並由應用程式的頻道規則授權訂閱。

```rust
use openrust::broadcasting::PrivateChannel;
use openrust_ai::Agent;

let channel = PrivateChannel { name: format!("tickets.{ticket_id}") };
let stream = agent.broadcast_now("Summarize this ticket", [channel.into()]).await?;
let response = stream.to_response();
```

`broadcast_on_queue` 在 Worker 內產生並發布串流。派發前可透過 `invocation_id()` 取得呼叫識別碼，用於關聯用戶端事件。成功回呼接收合併文字、所有模型步驟的彙總用量、工具結果和逐步中繼資料，終止失敗會傳送同一呼叫識別碼的 `stream_failed`。廣播工作預設只嘗試一次，因為訂閱者可能已收到部分事件。

Agent 可覆寫 `without_broadcasting` 排除部分廣播事件，同時在 HTTP 串流中保留這些事件。即時投遞失敗會寫入日誌。廣播服務本身的訊息大小限制仍有效。

## 產生 Agent 或工具 {#generators}

```shell
./artisan make:agent CatalogAgent
./artisan make:agent Products/StockAgent --structured
./artisan make:tool LookupInventory
./artisan make:agent-middleware CheckInventory
./artisan vendor:publish --tag=ai-stubs
```

Agent 和工具分別產生在 `app/ai/agents` 和 `app/ai/tools`。在父模組中宣告產生的 Rust 模組，再重新編譯。加 `--force` 可覆寫既有檔案。發布後可編輯 `stubs/` 下的檔案，自訂產生範本。

在 Agent 上透過 `Agent::middleware` 設定中介層，匿名 Agent 則使用 `with_middleware`。產生的每一步都會收到 `PendingStep`，其中包含目前模型、步驟編號、已完成步驟和用量。呼叫 `next.run(step)` 繼續執行。用 `with_model`、`with_instructions` 和 `only_tools` 修改目前步驟。

使用 `step.with_max_tokens(Some(512))` 設定目前步驟的輸出 Token 上限，或用 `step.with_max_tokens(None)` 恢復該步驟的供應商預設行為。

使用 `step.with_tools(tools)?` 替換目前步驟的應用程式工具。傳入 `Vec<Arc<dyn Tool>>`，傳入空向量可停用本步的所有應用程式工具。後續步驟仍從 Agent 宣告的工具開始。若本步因審批暫停，每個待執行工具都須來自 Agent 已註冊的工具，以便重新啟動後復原。

為整次呼叫選擇工具時，實作 `Agent::resolve_tools`，或在匿名 Agent 上使用 `with_tool_resolver`。解析器接收配置技能載入器後的宣告工具，其回傳值用於每個步驟，中介層可以再次替換本步工具。

非串流呼叫實作 `handle`，串流呼叫實作 `handle_stream`。產生的中介層範本包含兩個進入點。在 `handle_stream` 中，`NextStreamStep::run` 回傳持續讀取上游的 `StepResult`。用 `StepResult::then` 讀取終止訊框的回應，也可用 `StepResult::from_response` 由中介層直接回傳結果。只實作 `handle` 的中介層用於串流呼叫時會回傳 `StreamingMiddlewareNotSupported`。

可在回傳前用 `result.response().await` 讀取完整步驟。這會緩衝該步驟並將事件保留給呼叫方。若要結束串流，在呼叫 `next.run` 前回傳 `StepResult::stop()`，串流會以取消狀態結束，回應保留已產生的步驟和用量。

使用 `with_middleware(vec![Arc::new(Stop::when(|step: &PendingStep<'_>| !step.is_first_step()))])` 可以讓 Agent 在第一次模型請求後停止。從 `openrust_ai` 匯入 `Stop` 和 `PendingStep`。`Stop::new`、`Stop::when` 和 `Stop::unless` 都接受布林值或步驟條件函式。`unless` 會在條件為假時停止。

停止發生在送出模型請求前。首步停止時沒有步驟和用量，也不會建立會話記錄。後續步驟停止會保留已完成的工具結果和用量。串流結束訊框的原因為 `cancelled`。如果結構化產生因停止而沒有最終物件，非串流結果中的 `structured` 是空映射，仍可讀取已完成的步驟。自訂非串流中介層可在呼叫 `next.run` 前回傳 `StepResponse::stop()`。

### 測試 Agent {#agent-fake}

使用 `SupportAgent::fake` 提供有序字串，也可用 `SupportAgent::fake_with` 根據 `RecordedPrompt` 決定結果。回呼可用 `.into()` 回傳文字、JSON 物件或完整的 `AgentResponse`。Fake 為每次呼叫記錄一條提示，包括回呼回傳錯誤的呼叫，可透過 `assert_prompted` 和 `assert_prompted_times` 驗證。回呼在每個模型步驟執行，可看到中介層選定的模型及 `prompt.steps` 中先前的工具結果。模擬模型回應要求已註冊的工具時，會經過正常工具處理器。串流回應保留所提供的模型、用量、公開推理摘要、引文和工具結果。

使用 `SupportAgent::fake_responses` 可依序混合文字、JSON 物件、完整回應和 `ToolCall`。序列為空或耗盡時，結構化提示會依屬性、列舉、預設值、長度與數值範圍產生樣本。啟用 `prevent_stray_prompts(true)` 可要求每個模型步驟都有明確結果。

用 `SupportAgent::assert_queued`、`assert_not_queued` 和 `assert_never_queued` 驗證派發的提示。排隊提示和已執行提示分開記錄。獨立啟動的 Worker 使用所屬應用程式中登錄的 Fake。

## Embeddings {#embeddings}

設定 `AI_EMBEDDINGS_PROVIDER=openai`，並將供應商的模型 ID 填入 `OPENAI_EMBEDDING_MODEL`。SDK 批次傳送文字，並依輸入順序回傳向量。

```rust
use openrust_ai::Embeddings;

let response = Embeddings::r#for(["配送", "退貨"])?
    .generate()
    .await?;
let vectors = response.embeddings;
```

可用 `with_providers` 依序設定 `ProviderTarget`，在供應商發生可回退錯誤時嘗試備用向量連線。每條連線可指定自己的模型。向 `generate_with` 或 `queue_with` 明確傳入連線或模型時，該次呼叫使用單條連線。

用 `with_provider_options(connection, options)` 為文字向量的具名連線傳入附加欄位。OpenAI 相容請求支援 `user` 等欄位，Gemini 將欄位套用到批次的每一項，例如 `gemini-embedding-001` 的 `taskType`。模型、輸入、向量維度和回應編碼仍由 SDK 控制。整批和逐筆快取都區分選項值，佇列任務會還原各連線的選項。

混合文字和媒體時，可用 `Embeddings::generate_multimodal_with_options(provider, prompt, Some(&options))`。Gemini 將供應商欄位加入各批次項目。向量維度透過 `MultimodalEmbeddingsPrompt` 設定。

OpenAI 相容及 Gemini 文字向量可用 `with_headers(connection, headers)?`，請求標頭型別為 `BTreeMap<String, String>`。Gemini 多模態向量使用 `Embeddings::generate_multimodal_with_headers`。本次呼叫的請求標頭覆寫同名連線請求標頭，文字向量快取按值隔離。排隊文字任務將這些值儲存到任務酬載。驗證憑證透過具名連線設定。

對文字向量使用 `queue()` 或 `queue_with(provider, model)`，再呼叫 `dispatch().await`。任務保留輸入順序、維數、逾時及快取設定。在派發應用程式和 Worker 中使用 `Embeddings::register_queue_then` 與 `Embeddings::register_queue_catch` 註冊具名回呼。安裝 Embeddings Fake 後，可用 `assert_queued`、`assert_not_queued` 和 `assert_nothing_queued` 檢查派發。

可用 `response.len()` 取得向量數量，用 `response.first()` 借用第一個向量，或用 `for vector in &response` 依輸入順序走訪。按值走訪會移出回應中的向量。

所選模型支援指定維度時，可使用 `dimensions(n)`。使用 OpenAI 相容連線產生向量前，先設定該連線的 `models.embeddings`。透過 `POST /v1/embeddings` 發佈向量模型時，對應公開名稱並為該模型設定 `"endpoints": ["embeddings"]`，再把公開名稱授權給下游 Key。

已發佈的 Bedrock 向量模型也可透過 `/v1/embeddings` 呼叫。Cohere Embed 接受單筆或一批文字，採用模型原生維數。Titan Text Embeddings V2 接受單筆或最多 2048 筆文字，支援 256、512 或 1024 維。閘道在送出前預留整批預算，每筆輸入對應一次 AWS 請求，依輸入順序傳回向量。批內請求失敗時傳回錯誤，保留已確認的上游成本，整批不產生下游應收。兩者皆可傳回浮點陣列，或將小端序 float32 向量編碼為 Base64。所有呼叫均回報輸入 Token 時，閘道傳回合計 `usage`。

將 `AI_EMBEDDINGS_PROVIDER` 設為 `cohere`、`jina` 或 `voyageai`，即可使用對應連線產生文字向量。每條連線與重排序共用金鑰和基礎 URL。

| 連線 | 向量模型 |
| --- | --- |
| `cohere` | `COHERE_EMBEDDING_MODEL` |
| `jina` | `JINA_EMBEDDING_MODEL` |
| `voyageai` | `VOYAGE_EMBEDDING_MODEL` |

Cohere 讀取原生浮點向量和計費輸入 Token，Jina 使用 `retrieval.passage`。Voyage 預設走原生文字介面，選擇 `voyage-multimodal-3` 或 `voyage-multimodal-3.5` 時由多模態介面接收文字。原版 `voyage-multimodal-3` 固定傳回 1024 維。Cohere 的請求維度用於驗證模型輸出。

使用 Gemini 原生 API 時，設定 `AI_EMBEDDINGS_PROVIDER=gemini` 與 `GEMINI_EMBEDDING_MODEL`。SDK 透過 `batchEmbedContents` 傳送文字，單筆也使用同一入口。模型 ID 可帶或省略 `models/` 前綴。結果依輸入順序回傳，指定的維度會傳給上游，Token 數量以 Gemini 實際回報為準。

使用 Groq 時，設定 `GROQ_API_KEY`、`AI_PROVIDER=groq` 和 `GROQ_MODEL`，可用 `GROQ_URL` 覆寫預設位址 `https://api.groq.com/openai/v1`。驅動支援 Chat Completions、SSE、本機工具續步與支援模型上的圖片輸入。無工具的非串流結構化請求使用原生 JSON Schema。使用工具或串流時，SDK 將 Schema 放入提示詞，並檢查最終結果能否解析為 JSON 物件。轉錄設定 `AI_TRANSCRIPTION_PROVIDER=groq` 和 `GROQ_TRANSCRIPTION_MODEL`，傳回文字、時間戳記和上游回報的時長。需要區分說話者時，可選用其他轉錄連線。

使用 Amazon Bedrock Converse 時，設定 `AI_PROVIDER=bedrock` 和 `BEDROCK_MODEL`，並用 `AWS_REGION` 或 `AWS_DEFAULT_REGION` 指定 AWS 區域。可用 `BEDROCK_URL` 覆寫執行階段位址。憑證可使用 `AWS_BEARER_TOKEN_BEDROCK`、明確的 AWS 憑證及選用的 `AWS_SESSION_TOKEN`，或 AWS 憑證鏈。SDK 支援一般文字、會話歷程及內嵌 PNG、JPEG、WebP、PDF、純文字和 Markdown。用 `BEDROCK_MODEL_CHEAPEST` 或 `BEDROCK_MODEL_SMARTEST` 設定獨立模型級別。 如需代入 IAM 角色，在具名連線設定 `assume_role.arn`。可在 `assume_role` 中設定 `session_name`、`duration_seconds` 和 `external_id`，暫時憑證由 AWS SDK 取得和重新整理。

用 `Agent::stream` 呼叫 Bedrock ConverseStream。SDK 讀取 AWS 原生事件串流，並透過 SSE 傳回增量文字和可見推理。結束原因和 Token 用量隨最終中繼資料傳回。串流截斷或 AWS 事件無效會產生串流錯誤，請求逾時也適用於讀取事件。

要透過閘道發布 Bedrock 模型，在 `config/ai_gateway.rs` 的模型 `endpoints` 中加入 `chat/completions`。用戶端以公開模型名稱呼叫 `POST /v1/chat/completions`。一般 JSON 和 SSE 都支援前置 system 或 developer 指令、文字歷史、最大輸出 Token、temperature、top-p 和最多四個停止字串。將 `stream_options.include_usage` 設為 `true` 可收到末尾用量訊框。省略該訊框時閘道仍記錄用量。

此入口支援文字和用戶端函式工具。提交 `tools` 與選用的 `tool_choice`，下一輪保留工具定義，並用帶原始 `tool_call_id` 的 `tool` 訊息送回每個結果。平行結果會合併為一則 Bedrock 訊息。若 `parallel_tool_calls` 為 `false`，閘道會拒絕上游一次傳回多個呼叫的回應。串流工具呼叫在 Bedrock 送出完整參數及最終用量後交付。

Bedrock 已完成的回合含簽名推理時，Chat Completions 會在助理訊息或一筆 SSE 增量裡傳回 `reasoning_replay`。下一輪將該欄位保留在重建的助理訊息中，原樣提交先前訊息，再附加工具結果或新的使用者訊息。OpenRust SDK 在工具執行中自動處理該欄位。重播使用相同的閘道 Key、公開模型和 Bedrock 連線。明確設定的 Bearer 或 SigV4 憑證沿用原有繫結。使用 AWS 預設憑證鏈時，閘道透過 STS `GetCallerIdentity` 核對呼叫者。同一 IAM 角色更新臨時憑證並切換角色工作階段後，可以繼續原交談。加密狀態有效期一小時，可由共用應用程式密鑰的程序恢復。

使用 Responses 時，設定 `store: false`，依序提交原始輸入和上一回合的全部輸出項目，再附加新的使用者訊息或 `function_call_output`。原樣保留推理項目中的 `reasoning.encrypted_content`。一般 JSON 和 SSE 均傳回該推理項目，也可透過 `include: ["reasoning.encrypted_content"]` 明確請求。

使用者訊息可附帶內嵌 PNG、JPEG、WebP 圖片及 PDF、UTF-8 文字或 Markdown 文件。Chat Completions 在 `image_url.url` 傳 Base64 data URL，文件用 `file` 傳 `filename` 和 Base64 `file_data`。Responses 使用 `input_image` 和 `input_file`。帶文件的訊息需同時提供文字區塊，圖片的 `detail` 支援 `auto`。單次請求最多 16 個附件，其中最多 5 份文件。單張圖片上限 3.75 MB，每邊最多 8,000 像素。單份文件上限 4.5 MB。這兩個入口只接受內嵌資料。

需要結構化輸出時，將 `response_format.type` 設為 `json_schema`，並在 `response_format.json_schema` 中提供 `name`、物件 `schema` 和選用的 `description`。同時發布 `responses` 時，可將這些欄位與 `type: "json_schema"` 一起放在 `text.format`。一般 JSON 和 SSE 均使用 Bedrock 原生約束。請選擇支援結構化輸出的模型，並在 Schema 的每個物件上明確設定 `additionalProperties: false`。此入口需要明確的 Schema，Bedrock 會拒絕不支援的定義。閘道為此模式提供 120 秒，包含首次編譯 Schema 的時間。

Bedrock 的 Converse 和 ConverseStream 均可透過 `with_tools` 呼叫本機函式。SDK 保留原始工具 ID，在下一回合隨結果送回供應商簽名推理。僅在模型支援對應 Bedrock 工具選擇時使用 `ToolChoice::Required` 或 `ToolChoice::tool`。串流工具等到訊息結束和用量事件完整送達後才執行。

使用 AWS 預設憑證鏈時，SDK 透過 STS `GetCallerIdentity` 確認呼叫者。另一個應用程式程序可以用相同的 Bedrock 連線、模型和 IAM 角色核准待執行的工具，也可以在繼續對話時重播已儲存的簽名工具步驟。同一角色更新臨時憑證後仍可繼續。恢復待核准工具時，身分變更或無法確認會在執行工具前拒絕請求。簽名及遮蔽推理保留在內部重播狀態中。明確設定的 Bearer 或 SigV4 憑證繼續使用原有重播規則。

Bedrock 的一般及串流呼叫均支援 `with_schema`。SDK 透過專用工具定義傳送 Schema，並將該工具的參數作為最終 JSON 回應。與本機函式混用時，前面的回合可呼叫本機函式，最後一輪選擇結構化工具。對於拒絕強制選擇工具的模型，SDK 將 Schema 加入系統指令，並檢查最終文字能否解碼為 JSON 物件。

使用 Bedrock 文字向量時，設定 `AI_EMBEDDINGS_PROVIDER=bedrock` 和 `BEDROCK_EMBEDDING_MODEL=amazon.titan-embed-text-v2:0`，再呼叫 `Embeddings::r#for`。Titan 每次請求傳送一筆輸入，預設 1024 維。向量索引需要其他維數時，Titan V2 支援 `.dimensions(256)` 和 `.dimensions(512)`。Cohere Embed 模型用 `search_document` 一次傳送整批輸入，維數由模型決定。

使用 Bedrock 重新排序時，設定 `AI_RERANKING_PROVIDER=bedrock` 和 `BEDROCK_RERANKING_MODEL=cohere.rerank-v3-5:0`，再呼叫 `Reranking::of(documents)?.limit(3).rerank(query).await?`。結果依上游傳回的順序提供從零開始的原文索引與相關性分數。需要依排名傳回原始項目時，在 `Collection` 上使用 `Reranks`。

使用 Bedrock 文字生圖時，設定 `AI_IMAGE_PROVIDER=bedrock` 和 `BEDROCK_IMAGE_MODEL=stability.stable-image-core-v1:1`，再呼叫 `Image::of(prompt)?.portrait().generate().await?`。驅動支援 Titan Image Generator，以及使用 Bedrock `images` 回應的 Stability Stable Image 模型。AWS 已於 2026 年 9 月 30 日退役 Nova Canvas，驅動保留其相容後端的請求映射。透過 `square`、`portrait` 或 `landscape` 選擇長寬比，再用 `store` 或 `store_as` 存到已設定的磁碟。需要使用參考圖編輯時，請選擇支援圖片附件的驅動。

執行 `./artisan ai:models bedrock` 可探索目前區域的基礎模型與有效推論設定檔。目錄使用已設定的 Bedrock Bearer Key 或 AWS IAM 憑證鏈。憑證需允許 `bedrock:ListFoundationModels` 和 `bedrock:ListInferenceProfiles`。需要覆寫控制平面基礎位址時，設定 `BEDROCK_CATALOG_URL`。其中一個清單呼叫失敗時，指令仍顯示另一個清單的結果、已設定的文字模型 ID 與探索錯誤。預設模型仍由應用程式選擇。

使用 xAI 文字模型時，設定 `AI_PROVIDER=xai`、`XAI_API_KEY` 和 `XAI_MODEL`。用 `XAI_URL` 覆寫預設位址 `https://api.x.ai/v1`，用 `XAI_MODEL_CHEAPEST` 和 `XAI_MODEL_SMARTEST` 設定模型級別。連線使用原生 Responses，支援 SSE、結構化輸出、本機函式工具，以及受支援模型的影像輸入。上游傳回加密推理時，本機工具續步會將它隨請求送回。執行 `./artisan ai:models xai` 查看探索到的模型及已設定的模型。

使用 xAI 原生連線時，SDK 用量和閘道帳本將推理 Token 計入輸出總量一次，並另外記錄推理子項。上游同時回報總量時，依總量判斷輸出欄位是否已經包含推理。閘道原生轉發保留上游回應中的用量欄位。

xAI 原生回應以美元 ticks 回報實際費用。文字讀取 `response.usage.cost_in_usd_ticks`，影像讀取 `response.usage.tokens.cost_in_usd_ticks`，1 美元等於 10¹⁰ ticks。一般多步 Agent 回應在每一步都回報費用時傳回合計。啟用閘道計費後，`./artisan ai:gateway:usage:list --billing` 的 `reported_cost_usd` 顯示原生 Responses 最終回報的費用，費率估算及下游應收可分別查詢。帳單金額與回報不一致時，`actual.state` 為 `conflicting_evidence`。閘道計費遷移包含此欄位。

在一般回應、單一工具步驟或串流終態中，透過 `usage.xai_search_usage` 讀取 xAI Responses 回報的搜尋計數。每一步都回報同一欄位時，SDK 提供該欄位的合計。

在 xAI 使用供應商工具時，將 `ProviderTool::options` 的結果透過 `with_provider_options` 傳給對應連線。可選 `WebSearch`（最多指定五個允許的網域）、`CodeExecution`（供應商沙箱）和 `FileSearch`（搜尋既有 xAI 集合）。`vector_store_ids` 填寫 xAI 集合 ID。同一個 Agent 可透過 `with_tools` 加入本機函式。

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


使用 Gemini GenerateContent 連線時，將 `ProviderTool::options([ProviderTool::WebSearch { allowed_domains: vec![] }])` 傳給該連線的 `with_provider_options`，並選用支援 Google Search 的模型。SDK 會拒絕此工具的明確網域清單。一般回應透過 `Step::provider_tool_results` 提供上游回報的查詢和來源，串流回應透過 `ProviderToolResult` 事件提供。`server_tool_calls` 統計清單中的非空白查詢，實際費用以供應商帳單為準。

Gemini Interactions 連線使用相同選項。結果 ID 對應供應商的搜尋呼叫 ID，文字引文保留 Gemini 提供的位置。`search_results` 包含上游傳回的搜尋建議 HTML。實際計費查詢次數與費用以 Gemini 帳單為準。

使用 Mistral 原生 API 時，設定 `MISTRAL_API_KEY`、`AI_PROVIDER=mistral` 和 `MISTRAL_MODEL`。基礎 URL 預設為 `https://api.mistral.ai/v1`，可用 `MISTRAL_URL` 覆寫。執行 `./artisan ai:models mistral` 查看模型。原生聊天支援一般與 SSE 回應、結構化輸出、工具續步、圖片和文件。SDK 分別傳送推理區塊和答案文字。產生向量時設定 `AI_EMBEDDINGS_PROVIDER=mistral` 和 `MISTRAL_EMBEDDING_MODEL`。SDK 使用模型原生維度，並驗證呼叫端明確指定的維度。

選擇 Ollama 原生 SDK 連線時，設定 `AI_PROVIDER=ollama` 和 `OLLAMA_MODEL`。預設連線為 `http://127.0.0.1:11434`，可用 `OLLAMA_URL` 覆寫。使用需要驗證的代理時可設定 `OLLAMA_API_KEY`。模型目錄使用 `/api/tags`，一般聊天、結構化輸出與工具續步使用 `/api/chat`，支援非串流回應和原生 NDJSON 串流。SDK 逐步傳送文字和推理內容，收到上游步驟終止訊框後才執行該步驟的工具。向量入口使用 `AI_EMBEDDINGS_PROVIDER=ollama` 和 `OLLAMA_EMBEDDING_MODEL` 呼叫 `/api/embed`。

發布 Gemini 原生向量模型時，將模型映射指向 Gemini 連線，並明確設定 `"endpoints": ["embedContent", "batchEmbedContents"]`。已授權的模型會顯示在 `/v1beta/models`。透過 `x-goog-api-key` 呼叫 `POST /v1beta/models/{alias}:embedContent` 或 `POST /v1beta/models/{alias}:batchEmbedContents`，採用 Google 請求格式。正文中的模型名稱必須與發布別名相符。閘道會替換為上游模型，輸入可直接內嵌。

呼叫 `cache(Some(600), None)` 可將向量快取 600 秒。在 `ai.caching.embeddings` 設定預設有效期、快取存放位置，以及是否為所有 SDK 呼叫啟用快取。逐筆快取可跨批次重用向量，只將未命中的輸入送給供應商。第二個參數傳入 `Some(false)` 會依原順序快取整批。單次呼叫可使用 `cache(Some(0), None)` 略過快取。部分命中時，用量只記錄實際送往上游的輸入。

### 使用文字查詢向量 {#querying-embeddings}

匯入 `ToEmbeddings` 可從字串產生一個向量。查詢建構器與 Eloquent 也可透過設定好的 SDK 連線將搜尋文字轉成向量。使用 PostgreSQL 時，啟用 pgvector，並讓向量欄位的維度與嵌入模型一致。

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

兩條路徑都使用 `ai.caching.embeddings` 的快取設定。應用程式已註冊自己的資料庫 Embedding Provider 時，可以繼續使用該服務。

### 測試 Embeddings {#embeddings-fake}

用 `Embeddings::fake` 依預期呼叫順序提供向量批次，或用 `fake_with` 根據記錄的請求產生向量。空序列在指定維度時產生單位向量。啟用 `prevent_stray_embeddings(true)` 可要求每次呼叫都使用預設回應。

```rust
let fake = Embeddings::fake([vec![vec![0.5, 0.2]]])?;
fake.prevent_stray_embeddings(true);
let result = Embeddings::r#for(["配送"])?.dimensions(2).generate().await?;
Embeddings::assert_generated(|call| call.inputs == ["配送"]);
```

SDK 會記錄 Fake 呼叫。Fake 不聯絡模型供應商，也不讀寫設定的向量快取。

## 文件重新排序 {#reranking}

用 `AI_RERANKING_PROVIDER` 選擇預設連線，再填寫該連線的 API Key 和重新排序模型 ID。

| 連線 | Base URL | URL 覆寫 | API Key | Model ID |
| --- | --- | --- | --- | --- |
| `cohere` | `https://api.cohere.com/v2` | `COHERE_URL` | `COHERE_API_KEY` | `COHERE_RERANK_MODEL` |
| `jina` | `https://api.jina.ai/v1` | `JINA_URL` | `JINA_API_KEY` | `JINA_RERANK_MODEL` |
| `voyageai` | `https://api.voyageai.com/v1` | `VOYAGE_URL` | `VOYAGE_API_KEY` | `VOYAGE_RERANK_MODEL` |
| `openrouter` | `https://openrouter.ai/api/v1` | `OPENROUTER_URL` | `OPENROUTER_API_KEY` | `OPENROUTER_RERANK_MODEL` |

```rust
use openrust_ai::Reranking;

let result = Reranking::of(["配送", "換貨", "退貨"])?
    .limit(2)
    .rerank("如何退貨？")
    .await?;
```

可用 `with_providers` 依序設定 `ProviderTarget`，在供應商發生可回退錯誤時嘗試備用重新排序連線。每條連線可指定自己的模型。向 `rerank_with` 明確傳入連線或模型時，該次呼叫使用單條連線。

可用 `result.first()` 借用排名最高的結果，用 `result.len()` 取得結果數量，或用 `for ranked in &result` 依排名順序走訪。

結果保留供應商回傳的排序順序。各項的 `index` 都指向原始文件位置，可用來取得輸入集合中的原始紀錄。

匯入 `Reranks` 後，可呼叫 `collection.rerank(|item| item.title.clone(), query).await?`，依相關性回傳集合中的原始項目。需要覆寫回傳筆數、逾時、連線或模型時，使用 `rerank_with` 和 `RerankingOptions`。

用 `Reranking::fake([])?` 產生測試排名，呼叫不會連線到供應商。也可預設結果，或用 `Reranking::fake_with` 撰寫回呼。透過 `assert_reranked`、`assert_not_reranked` 和 `assert_nothing_reranked` 驗證呼叫。替身的 `prevent_stray_rerankings(true)` 會拒絕未設定回應的呼叫。

## Cohere、OpenRouter 與 Azure OpenAI 預設 {#additional-provider-presets}

上游 Messages 端點使用 Bearer 驗證時，在具名連線中將 `driver` 設為 `anthropic`，`auth` 設為 `bearer`。用 `key_env` 引用憑證變數，並設定包含版本的基礎 URL，例如 Kimi Messages 的 `https://api.moonshot.ai/anthropic/v1`。

Cohere 文字生成使用 `AI_PROVIDER=cohere-chat`、`COHERE_API_KEY` 和 `COHERE_CHAT_MODEL`。此預設透過 Cohere 的 Chat Completions 相容端點提供一般與串流文字。用 `COHERE_CHAT_URL` 覆寫端點。`cohere` 預設繼續使用原生向量和重新排序介面。

使用 OpenRouter 媒體功能時，設定 `OPENROUTER_API_KEY`，並為各項操作選用對應模型。

- 圖像生成使用 `AI_IMAGE_PROVIDER=openrouter` 和 `OPENROUTER_IMAGE_MODEL`。選擇支援 Image API 的模型。`Image` 呼叫 `/api/v1/images` 並讀取內嵌 Base64 結果，支援參考圖的模型可以接收內嵌圖片。
- 語音合成使用 `AI_AUDIO_PROVIDER=openrouter` 和 `OPENROUTER_AUDIO_MODEL`。音色與輸出格式由所選模型決定。
- 語音轉錄使用 `AI_TRANSCRIPTION_PROVIDER=openrouter` 和 `OPENROUTER_TRANSCRIPTION_MODEL`。SDK 透過 multipart 上傳音訊，並保留上游回報的時長和 Token 用量。要求區分說話者時傳回設定錯誤。

使用 Azure OpenAI 時，將 `AZURE_OPENAI_URL` 設定為資源位址或完整的 `/openai/v1` 位址，並設定 `AZURE_OPENAI_API_KEY`。向量生成使用 `AI_EMBEDDINGS_PROVIDER=azure` 和 `AZURE_OPENAI_EMBEDDING_DEPLOYMENT`，圖像生成和編輯使用 `AI_IMAGE_PROVIDER=azure` 和 `AZURE_OPENAI_IMAGE_DEPLOYMENT`。自訂向量維度和參考圖編輯取決於部署的模型。

## 圖像生成 {#images}

選擇圖像連線及模型。OpenAI 沿用 `OPENAI_API_KEY`，可用 `OPENAI_URL` 覆寫服務位址。

```dotenv
AI_IMAGE_PROVIDER=openai
OPENAI_IMAGE_MODEL=gpt-image-1.5
```

```rust
use openrust_ai::Image;

let response = Image::of("A watercolor pear")?.square().quality("high").generate().await?;
let path = response.store_as("generated", "pear.png", None).await?;
```

透過 `square()`、`portrait()` 或 `landscape()` 選擇標準尺寸，也可用 `size()`、`quality()` 或 `timeout()` 設定請求參數。編輯圖像時，用 `ImageAttachment::from_bytes` 或 `ImageAttachment::from_storage` 建立參考圖，呼叫 `attachments()` 後再生成。

支援 Images API 的 OpenAI 及 OpenAI 相容連線可回傳內嵌的 PNG、JPEG 或 WebP。相容連線透過 `models.images` 啟用圖像功能。用 `first_image()` 讀取 MIME 類型與位元組，或用 `store` 與 `store_as` 寫入磁碟。需要公開可見時，呼叫 `store_publicly` 或 `store_publicly_as`。

用 Gemini 產生和編輯影像時，設定 `AI_IMAGE_PROVIDER=gemini`，並用 `GEMINI_IMAGE_MODEL` 指定支援影像的模型。連線沿用 `GEMINI_API_KEY` 和可覆寫的 `GEMINI_URL`。SDK 呼叫 Interactions API。可用 `size("16:9")`、`square()`、`portrait()` 或 `landscape()` 指定長寬比。畫質 `low`、`medium` 和 `high` 分別對應 `1K`、`2K` 和 `4K`，以所選模型支援的規格為準。回應包含傳回的所有影像及上游回報的影像 Token。

使用 xAI 時，設定 `AI_IMAGE_PROVIDER=xai`、`XAI_API_KEY` 和 `XAI_IMAGE_MODEL`。可透過 `XAI_URL` 覆寫連線位址。產生和編輯共用 `Image` 入口，一次編輯最多可提供五張參考影像。用 `size("16:9")` 設定長寬比。畫質 `low`、`medium` 和 `high` 分別請求 `1k`、`2k` 和 `2k` 解析度。

用 `Image::fake([])?` 回傳佔位位元組。測試需要讀取或儲存有效影像時，可傳入含有效圖片的 `ImageResponse`。用 `Image::fake_with` 依記錄的提示詞、參考圖、尺寸、品質和連線建立回應。用 `assert_generated` 檢查產生，用 `assert_queued` 檢查派發。呼叫 `prevent_stray_images(true)` 後，回應序列用盡會回報錯誤。

影像產生或編輯可透過 `queue()` 或 `queue_with(provider, model)` 排入佇列。設定任務後呼叫 `dispatch().await`。透過 `ImageAttachment::from_storage` 或 `from_path` 載入排入佇列任務的參考圖，確保 Worker 能重新讀取。佇列依附件順序保存檔案參照。在應用程式啟動時用 `Image::register_queue_then` 和 `Image::register_queue_catch` 註冊具名回呼。

## 語音生成與轉錄 {#audio}

為兩項能力分別選擇連線與模型。OpenAI 沿用 `OPENAI_API_KEY`，也可用 `OPENAI_URL` 覆寫服務位址。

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

使用 `Audio::of(text)`，或匯入 `ToAudio` 在字串上呼叫 `to_audio()`。透過 `voice()`、`male()` 或 `female()` 選擇音色，支援 MP3、WAV、Opus、AAC、FLAC 和 PCM 輸出。用 `store` 或 `store_as` 將位元組寫入應用程式的 Storage 磁碟。

已儲存於磁碟的錄音用 `Transcription::from_storage` 載入，也可用 `from_path`、`from_upload` 或 `from_bytes` 讀取本機輸入。已知語言時設定 `language()`。需要說話者和分段時間時，使用 `diarize(true)` 並選擇支援此功能的模型。回應包含文字與上游實際回報的用量。OpenAI 相容連線可透過 `models.audio` 或 `models.transcription` 啟用相應能力。

Mistral 沿用 `Audio` 和 `Transcription` 入口。設定 `MISTRAL_API_KEY`，需要替換服務位址時設定 `MISTRAL_URL`。

```dotenv
AI_AUDIO_PROVIDER=mistral
MISTRAL_AUDIO_MODEL=voxtral-mini-tts-3-0
AI_TRANSCRIPTION_PROVIDER=mistral
MISTRAL_TRANSCRIPTION_MODEL=voxtral-mini-transcribe-3-0
```

語音預設回傳 MP3，也支援 WAV、Opus、FLAC 和 PCM。`male()` 使用 `en_paul_neutral`，預設音色和 `female()` 使用 `gb_jane_neutral`。可透過 `voice()` 指定 Mistral 音色 ID。朗讀風格透過輸入文字表達。`diarize(true)` 請求帶有說話者標記的分段，優先於 `language()`。

Gemini 透過原生 Interactions API 合成語音和轉錄音訊。合成設定 `AI_AUDIO_PROVIDER=gemini` 和 `GEMINI_AUDIO_MODEL`，轉錄設定 `AI_TRANSCRIPTION_PROVIDER=gemini` 和 `GEMINI_TRANSCRIPTION_MODEL`。兩者皆使用 `GEMINI_API_KEY`，可用 `GEMINI_URL` 覆寫連線位址。語音預設回傳 WAV，也可明確選擇 PCM。上游舊版回傳裸 PCM 時，SDK 可封裝為 WAV。專用轉錄模型依詞級時間戳記合併同一說話者的片段。通用 Gemini 模型透過相同入口回傳文字或含時間戳記的片段。

使用 ElevenLabs 時，設定 `ELEVENLABS_API_KEY`，透過 `AI_AUDIO_PROVIDER` 或 `AI_TRANSCRIPTION_PROVIDER` 選用 `eleven`，再用 `ELEVENLABS_AUDIO_MODEL` 或 `ELEVENLABS_TRANSCRIPTION_MODEL` 選擇模型。預設位址是 `https://api.elevenlabs.io/v1`，可用 `ELEVENLABS_URL` 覆寫。執行 `./artisan ai:models eleven` 查看模型。合成支援 MP3、WAV、Opus 和 PCM，可用 `voice()` 指定 ElevenLabs 音色 ID。啟用說話者區分後，轉錄回傳含時間戳記的詞及上游回報的說話者 ID。

使用 xAI 語音合成時，設定 `AI_AUDIO_PROVIDER=xai` 和 `XAI_API_KEY`，再呼叫 `Audio::of(text)?.generate().await?`。原生 `/v1/tts` 介面沒有模型參數，SDK 在 `AudioResponse::model` 中用 `tts` 標識這個操作。預設輸出 MP3，也支援 WAV 和 PCM。預設音色為 `eve`，`male()` 使用 `rex`，`female()` 使用 `ara`，可用 `voice()` 指定音色 ID。語言由上游自動偵測。表達風格可在正文中使用 `<whisper>…</whisper>` 等受支援的標籤。[xAI 語音合成](https://docs.x.ai/developers/model-capabilities/audio/text-to-speech)

使用 xAI 語音轉錄時，設定 `AI_TRANSCRIPTION_PROVIDER=xai` 和 `XAI_API_KEY`。SDK 呼叫原生 `/v1/stt`。設定 `XAI_TRANSCRIPTION_MODEL=grok-voice-transcribe-2.0`，或透過 `generate_with` 指定本次呼叫的模型。可用 `XAI_URL` 覆寫基礎位址。詞級時間戳位於 `segments`。啟用 `diarize(true)` 後，數字說話者編號以字串回傳，例如 `"0"`。供應商回報的音訊時長位於 `usage.seconds`。[xAI 語音轉錄](https://docs.x.ai/developers/model-capabilities/audio/speech-to-text)

在應用測試作用域內呼叫 `Audio::fake([])?` 或 `Transcription::fake(["測試轉錄".into()])?`。用 `fake_with` 依請求產生替身回應。預設語音替身傳回佔位位元組。測試需要播放或轉錄該音訊時，透過 `AudioResponse::from_bytes` 提供有效的音訊樣本。用 `assert_generated`、`assert_not_generated` 和 `assert_nothing_generated` 檢查呼叫。對傳回的替身呼叫 `prevent_stray_audio(true)` 或 `prevent_stray_transcriptions(true)`，可在回應序列耗盡時回報錯誤。

### 排入佇列處理媒體請求 {#queued-audio}

兩種 Builder 都提供 `queue()` 和 `queue_with(provider, model)`。設定佇列和重試選項後呼叫 `dispatch().await`。轉錄排入佇列時，用 `Transcription::from_storage` 或 `from_path` 選擇現有檔案，確保 Worker 能存取具名磁碟上的物件或同一本機路徑。佇列資料保存檔案參照，Worker 執行時解析供應商憑證。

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

在應用程式啟動時用 `Audio::register_queue_then`、`Audio::register_queue_catch` 或 `Transcription` 的同名方法註冊具名回呼，派發端和 Worker 使用相同註冊。重試用盡後執行失敗回呼。測試用 `assert_queued`、`assert_not_queued` 和 `assert_nothing_queued` 檢查派發記錄，可獨立驗證後續是否產生結果。

## 分類 {#classification}

將 `AI_CLASSIFICATION_PROVIDER` 設為連線名稱，並將該連線的預設模型設為支援對應 Decisions API 的模型 ID。

| 連線 | 預設模型環境變數 |
| --- | --- |
| `openai` | `OPENAI_CLASSIFICATION_MODEL` |
| `typesafe` | `TYPESAFE_CLASSIFICATION_MODEL` |
| `openrouter` | `OPENROUTER_CLASSIFICATION_MODEL` |
| `gemini` | `GEMINI_CLASSIFICATION_MODEL` |

各預設沿用自己的金鑰和 URL 設定。TypeSafe 使用 `TYPESAFE_API_KEY` 和 `TYPESAFE_URL`。自訂連線可用 `system-one` 驅動程式接入 TypeSafe 協定，或在 OpenAI 相容連線上設定 `models.classification.protocol = "openrouter-decisions"`，讓分類請求使用 OpenRouter 的 `/api/alpha/decisions`。支援 OpenAI Decisions 的相容連線可透過 `models.classification` 設定預設模型並啟用該協定。

```rust
use openrust_ai::{Classification, classification::{Boolean, Choice}};

let result = Classification::of("The item arrived damaged")?
    .question("eligible", Boolean::new("Is this a return request?"))
    .question("category", Choice::new("Choose a category", ["return", "other"]))
    .classify()
    .await?;

let category = result.answer("category");
```

分類輸入可為文字、JSON 物件或 JSON 陣列。為問題指定鍵，使用 `Boolean`、`Choice` 或 `Score` 宣告問題類型，也可用 `attachments()` 加入內嵌圖片。回應包含型別化答案、明確的拒答狀態，以及上游實際回報的 Token 數。

TypeSafe 支援 PNG 和 JPEG。狀態為 JSON 物件時，`images` 用於儲存附件參照。OpenRouter 和 Gemini 連線也接受 WebP。實際可用性取決於所選模型和帳號。

在字串或 `Stringable` 上匯入 `Decides` 即可做是非判斷，也可匯入 `DecidesText` 使用 `Str::decide`。匯入 `DecidesBetween` 可從集合選出原始項目。`decide_by` 接受標籤和描述產生函式，`decide_key` 可從鍵到描述的集合選出鍵。`DecideOptions` 可指定機率閾值、連線、模型和逾時。選項機率低於閾值時傳回 `None`。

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

測試時可用 `Classification::fake([])` 自動產生具型別的答案，也可提供答案對應或完整回應的序列，或使用 `fake_with` 根據請求產生答案。呼叫記錄支援 `assert_classified`、`assert_not_classified` 和 `assert_nothing_classified`。開啟 `prevent_stray_classifications(true)` 後，回應序列用完即會報錯。

## 供應商檔案 {#provider-files}

用 `AI_FILE_PROVIDER` 指定支援 Files API 的具名連線，也可以沿用 AI 預設連線。OpenAI、Azure OpenAI、Anthropic、Gemini 和 OpenRouter 全球端點原生支援。自訂 OpenAI 相容連線提供同一 Files API 時可設定 `files: true`。

```rust
use openrust_ai::{FileUpload, Files};

let document = FileUpload::from_path("policy.txt").await?
    .with_mime_type("text/plain")?;
let file = Files::put(document, None).await?;
let id = file.id();
let private_path = file.store_as("ai", "policy.txt", Some("local")).await?;
```

HTTP 上傳使用 `FileUpload::from_upload`，記憶體位元組使用 `from_bytes`，已設定磁碟上的檔案可使用 `Files::put_from_storage`。在 `FileUpload` 上可覆寫名稱、MIME 類型及上傳用途，預設用途是 `user_data`。Azure 預設使用 `assistants`。Anthropic 和 OpenRouter 在伺服器管理用途，上傳時使用預設設定。

`Files::get` 讀取中繼資料，`Files::list` 依游標分頁。傳回的檔案物件沿用原連線下載、重新整理和刪除。`store_as` 將內容存入私有磁碟路徑。使用者提供檔案 ID 時，先在應用程式中查驗檔案歸屬。 供應商傳回 `downloadable: false` 時，讀取或存檔會傳回 `AiError::FileNotDownloadable`。Anthropic 和 OpenRouter 對使用者上傳的檔案採用此限制。

Gemini 傳回類似 `files/policy` 的資源名稱。`Files::get` 和 `Files::delete` 也接受短 ID。上傳後用 `refresh()` 檢查狀態是否為 `ACTIVE`，分頁時原樣傳回權杖。Gemini 驅動支援上傳與中繼資料操作，應用程式後續需要讀取上傳原檔時，將原檔保存在 Storage。

透過共享閘道呼叫時，使用對應協定的原生格式提交內嵌附件。供應商帳號下的檔案 ID 可在 SDK 中透過建立檔案的連線使用。

使用 Anthropic Messages 時，可對 `Files::get` 或 `Files::put` 傳回的檔案呼叫 `attachment()`。SDK 將 PDF 和純文字作為文件區塊傳送，將 JPEG、PNG、GIF 和 WebP 作為圖片區塊傳送。提示和接續對話須使用同一具名 Anthropic 連線。

使用 xAI Responses 時，在具名 xAI 連線上呼叫 `Files::get` 或 `Files::put`，再對傳回的檔案呼叫 `attachment()`。一般請求和接續對話均透過 `input_file` 傳送檔案 ID。xAI 可為此類請求呼叫附件搜尋工具。

測試中用 `Files::fake([])?` 在記憶體中上傳、查詢與刪除檔案。可傳入位元組回應序列，也可用 `fake_with` 依請求 ID 產生內容。在替身上啟用 `prevent_stray_operations(true)`，拒絕未設定的查詢。可用 `assert_stored`、`assert_not_stored`、`assert_deleted` 及 `assert_not_deleted` 驗證操作。`Files::fake_id("policy.txt")` 傳回固定的測試 ID。

## Gemini 上下文快取 {#gemini-caches}

用 `GeminiCaches::for_connection("gemini")` 建立和管理 Gemini 顯式快取。向 `create` 傳入模型與原生快取欄位。範例中的 `reference` 是達到上游模型最低可快取輸入大小的文字。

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

用 `get` 讀取中繼資料，用 `list` 和回傳的分頁權杖瀏覽，用 `delete` 刪除。更新到期時間時，向 `update` 傳入 `GeminiCacheExpiration::Ttl("3600s")` 或 `GeminiCacheExpiration::ExpireTime(...)`。生成時沿用相同的具名連線與模型。將快取前綴的系統指令與工具定義放在快取中。一般和串流回應的快取輸入量由 `response.usage.cache_read_input_tokens` 回傳。快取操作使用 Gemini SDK 直接連線。

## Gemini 批次工作 {#gemini-batches}

使用 `GeminiBatches::for_connection("gemini")` 選擇具名 Gemini Developer API 連線。將模型 ID 和 Google 的 `batch` 物件內容傳給 `generate(model, &batch)` 或 `embed(model, &batch)`。批次工作支援內嵌請求和 Gemini 輸入檔案。

```rust
use openrust_ai::GeminiBatches;
use serde_json::json;

let batches = GeminiBatches::for_connection("gemini")?;
let job = batches.generate("your-model", &json!({
    "displayName": "inventory",
    "inputConfig": { "requests": { "requests": [{
        "request": { "contents": [{ "parts": [{ "text": "彙整庫存。" }] }] },
        "metadata": { "key": "inventory-1" }
    }] } }
})).await?;
let latest = batches.get(&job.name).await?;
```

儲存回傳的 `batches/…` 名稱，稍後可在 Worker 查詢。`state()`、`done`、`response` 和 `error` 提供 Google 回傳的狀態、結果和單項失敗。使用 `download(&job.name)` 串流讀取已完成工作的 JSONL 結果檔案。分頁時將 `list(limit, cursor)` 回傳的 `next_page_token` 原樣傳回。`cancel` 和 `delete` 採用所選 Gemini 帳號的權限。以上 SDK 呼叫直接連線至 Gemini。[Google Batch API](https://ai.google.dev/gemini-api/docs/batch-api)

## 向量儲存庫 {#vector-stores}

用 `AI_STORE_PROVIDER` 選擇向量儲存庫的具名連線，也可以沿用 AI 預設連線。OpenAI、Azure OpenAI 與 Gemini File Search 原生支援。自訂 OpenAI 相容端點可設定 `stores: true`，同一連線支援檔案上傳時再啟用 `files: true`。

```rust
use openrust_ai::{Files, Stores};

let store = Stores::create("Support policies", None).await?;
let file = Files::get("file-policy", Some(store.provider())).await?;
let member = store.add(&file, &Default::default()).await?;
let ready = store.refresh().await?.is_ready();
```

`StoreOptions` 可指定已查驗的初始檔案 ID。OpenAI 也接受描述和閒置到期天數。`refresh()` 可讀取索引進度及是否就緒。`Stores::list` 與 `Store::files` 支援游標分頁。

儲存庫與檔案須來自同一連線。`Store::remove(&member, false)` 移除成員並保留原檔案。傳入 `true` 會繼續刪除原檔案。移除後刪除失敗時，`DetachedFileDeletionFailed` 會傳回原檔案 ID 供個別處理。使用 `add_file_id` 前先在應用程式中查驗檔案 ID 的歸屬。

使用 Gemini 時，原檔 ID 可使用 `files/policy` 這類資源名稱。匯入會等待索引操作完成，並傳回獨立的文件 ID。已知原檔 ID 時，`StoreFile::file_id()` 傳回 `Some`。Gemini 文件清單省略原檔 ID，因此透過 `remove(&member, false)` 移除清單中的文件。若已建立儲存庫，但有初始檔案匯入失敗，`StorePopulationFailed` 會攜帶已建立的儲存庫 ID。

使用 `Stores::fake([])?` 在記憶體中測試儲存庫建立、成員管理與刪除。它也啟用檔案 Fake，便於上傳檔案、加入儲存庫並驗證是否刪除原檔。若要保留目前的檔案連線，可用 `Stores::fake_with_files([], false)?`。可傳入查詢名稱序列，或用 `fake_with` 設定回呼。可用 `assert_created`、`assert_not_created`、`assert_deleted` 和 `assert_not_deleted` 驗證儲存庫操作。
