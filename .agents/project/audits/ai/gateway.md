# GW-00 网关端点账本

## Windows 默认测试栈下的后台响应和流式续读 {#rel-v01-windows-background-stack}

首轮 `six-{sqlite,mysql,postgres}-http.log` 在测试线程中溢栈。`gw-where.log` 定位到迁移夹具启动应用时。SQLite 对照组用 8 MiB 测试栈通过 5 项，单独装箱外层 future 仍失败。改为迁移完成后才构造并装箱 `verify_background_response`，账单路径仍在同一临时目录。未调整进程入口、网关业务或测试栈环境。独立 Worker 子进程保留既有 8 MiB 设置。

回环供应商下实测创建流中断，按原响应标识和 `starting_after` 续读，重启及重复终帧后只结算原尝试一次。另覆盖重复查询、跨凭据拒绝、取消、无人轮询、暂时 404 和明确 410 过期。核对原计费快照和对账状态。未把暂时 404 视作永久过期证明。生产账户、报价和账单须取得授权后另验。

2027-01-01 Windows x64、Rust 1.99.0、守卫 `rel-v01-api`，日志均位于 `target/tmp/lr06-view/`。`six-search-final.log` 全仓 879 个 Cargo 目标格式与严格 Clippy 通过。`seven-{sqlite,mysql,postgres}-http.log` 各 5 项通过，使用 SQLite、MySQL 8.4.13 和 PostgreSQL 18.7。`resource-all.log` 另通过资源归属、WebSocket、流式桥接等 10 项。

[复验环境与全仓检查](../00-02/lr-02-http-testing.md#rel-v01-jan-windows-gate)

`727d9a744` 修复 Responses 完成事件携带嵌套错误时泄露上游诊断的问题。`gateway_localizes_native_and_bridged_sse_errors` 在 18 语及瑞典语回退下验证原生和桥接流。`responses_websocket_reuses_upstream_and_discards_interrupted_connections` 在 SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 各核对 39 条用量。两次冲突帧均返回脱敏错误，分别记录 73 个输入和 2 个输出 Token，下一次调用重新连接。使用本机回环上游，真实 OpenAI 项目与账单待验。

`6cf2aca6f` 在 SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 运行 `http` 的 `xai_standalone_search_uses_request_rate_and_reported_cost`。Responses 搜索桥接遇到 SSE 错误事件、顶层错误或嵌套响应错误与完成帧冲突时，均返回 502，登记 `incomplete_stream`，应收为零。每库核对 13 条用量和 26 条费用记录。上游使用 HTTP 夹具，未核对供应商账单。

基线为 Sub2API [`0f6671457132425d1b84f3d80536b53e02942424` 的路由与中间件装配](https://github.com/Wei-Shaw/sub2api/blob/0f6671457132425d1b84f3d80536b53e02942424/backend/internal/server/routes/gateway.go)。固定源码用于确定可访问的路径及准入方式。下表中「待验收」表示 OpenRust 尚无对应的端到端证据。

## 2026-12-17 网关计量与图片批次回归

macOS 经构建守卫运行 `cargo test --locked -p openrust-ai-gateway --test <目标>`。三库使用 SQLite、`tests/mysql_acceptance.py` 的 MySQL 8.4.13 和 `tests/postgres_acceptance.py` 的 PostgreSQL 18.7。供应商响应由本地服务提供，真实项目账单仍需另行核对。

| 目标与修订 | 实测结果 |
|---|---|
| `token_counts` · `97ae4d9e7` | 默认 18 项，启用 `bedrock` 后 19 项。Bedrock 模型、密钥与预算只在对应场景注册。 |
| `http` · `28b02ae31`、`c60f45d46` | 三库各 29 项。七种未获授权的托管资源在生成、压缩和计量入口共拒绝 21 次，未访问上游。PostgreSQL 用独立 schema 隔离显式索引，子进程复用对应 schema。 |
| `fallback` · `fa494cea2` | 三库各 11 项。402 与 503 回退按 `ai_gateway.call` 核对四次调用，并独立核对数据库用量和八条费用记录。 |
| `migrations` · `bced6f0bc` | SQLite 3 项，MySQL 与 PostgreSQL 各 2 项。命令结束后重建应用检查配置缓存和数据库，MySQL 使用独立表前缀。 |
| `gemini`、`vertex_batches` · `9ba19a1de` | 三库默认线程栈下分别通过 6 和 2 项，含独立进程读取。图片批次管理对读取、删除与取消后复查分支使用 `Box::pin`，修复删除结果时查询上游导致的栈溢出。 |

## 主协议

| 固定基线路由 | 鉴权和行为 | OpenRust 裁决 |
|---|---|---|
| `POST /v1/chat/completions` | 网关 Key 与分组模型白名单，依上游平台派发，普通与 SSE | 已验收 OpenAI 同协议和 Anthropic 转换的 JSON、SSE、下游取消与客户端函数工具。上游选择覆盖配置回退、组授权、冷却、并发及会话黏性。 |
| `POST /v1/responses` | 网关 Key 与分组，原生 Responses 或替代上游 | 已验收原生 Responses、转换到 Messages 和 Chat Completions 的普通及 SSE 文本与客户端函数工具。Chat 转换另覆盖 JSON 对象模式。结构化 Schema、附件、推理及其他高级字段仍待核对。 |
| `POST /v1/responses/input_tokens`、`POST /v1/responses/compact`、`POST /v1/responses/{response_id}/cancel` | 网关 Key，按操作授权。取消校验响应归属 | 输入计数可使用 OpenAI 原生计数或映射到 Anthropic 和 Bedrock。独立压缩验收已覆盖结果签名与归属。取消已在 Windows Release 验证三个入口及重复终态结算。[Responses 独立压缩](#responses-独立压缩与归属校验)、[F02 和 F09](todo.md#ai-07gw-05-最终验收) |
| `GET/DELETE /v1/responses/{response_id}`、`GET /v1/responses/{response_id}/input_items` | 网关 Key，公开响应 ID 关联原 Key、公开模型和上游连接 | Windows Release 已验证详情、签名游标分页、删除及跨 Key 拒绝。可按具名模型显式启用持久状态，后台续读沿用原尝试。[Responses 持久响应](#responses-持久响应与归属续接)、[后台流式提交与续读](#responses-后台流式提交与续读) |
| `GET /v1/responses` | 网关 Key，升级 WebSocket 并走专用 Responses handler | 已实测下游 WebSocket 串行生成、首段、断开取消、权限撤销、关闭码、HTTP 上游转换、客户端函数续接、并行及分叉。原生上游 WebSocket 和预热各有独立证据。[原生上游 WebSocket](#responses-原生上游-websocket)、[WebSocket 预热](#responses-websocket-预热) |
| `POST /v1/messages` | 网关 Key 与分组，按上游平台在 Messages 与 OpenAI 网关间派发 | 已验收 Anthropic 同协议、独立凭证和原生错误。到 Responses 与 Chat Completions 的普通、SSE 文本及客户端函数工具均已通过真实 HTTP 协议模拟。原生资源和签名推理块仍待核对。 |
| `POST /v1/messages/count_tokens` | 网关 Key，按公开模型选择原生或跨协议计数 | Anthropic、OpenAI、Bedrock、Gemini、Mistral 与显式启用的 xAI 裸文本计数已通过本地协议验收。生成用量单独记录。供应商实机范围见本节。 |
| `GET /v1/models`、`GET /v1/models/{model}` | 网关 Key，按授权返回目录或单模型；列表中 `client_version` 有 Codex 模型清单分支 | GW-02 OpenAI 列表，GW-03 单模型及 Anthropic 格式。GW-05 的 `client_version` 清单、鉴权、别名及 ETag 已通过 HTTP 和 Artisan，固定版 Codex 已通过真实进程验收。 |
| `GET /v1beta/models`、`GET /v1beta/models/{model}`、`POST /v1beta/models/{model}:{action}` | Google 协议 Key 与分组，原生模型目录及动作派发 | GW-03 已验收目录、单模型、`generateContent`、`streamGenerateContent` 的 JSON 数组与 SSE、`countTokens`、`x-goog-api-key` 及 Google 认证错误。另已验收原生 `embedContent`、`batchEmbedContents`、目录能力、同一公开模型重写及共享文件隔离。内联异步批任务见下文。 |
| `POST /v1beta/models/{model}:{batchGenerateContent,asyncBatchEmbedContent}`、`GET /v1beta/batches[/{id}]`、`POST /v1beta/batches/{id}:cancel`、`DELETE /v1beta/batches/{id}` | Google Batch API 原生生命周期，资源归属及单项计量 | GW-03／04 已验收内联任务及文本生成批次硬预算和输出配额。结果下载和文件型任务提交见下文。 |
| `POST /upload/v1beta/files`、`GET/DELETE /v1beta/files/{id}`、`GET /download/v1beta/files/{id}:download` | Google 协议 Key，可续传会话、输入文件及结果文件均校验归属 | Windows Release 验证可续传上传、文件型向量任务、结果下载及跨 Key 拒绝。[Gemini 批文件分片续传](#gemini-批文件分片续传)、[F02](todo.md#ai-07gw-05-最终验收) |
| `POST/GET /v1beta/cachedContents`、`GET/PATCH/DELETE /v1beta/cachedContents/{id}` | Google 协议 Key 与分组，网关资源 ID 绑定上游账号 | GW-03 已验收创建、分页、读取、过期更新、删除及普通／SSE 生成引用。GW-04 已验收生成缓存命中计费、生命周期费用证据导入及存储 SKU 本地估算。正式账单和单资源供应商费用待验。 |
| `POST /v1/embeddings` | 网关 Key 与分组，固定版本限制 OpenAI 平台 | AI-05／GW-03 已验收 OpenAI 协议 JSON、维数、批量、公开模型与真实 Token。其他原生协议待核对。 |

## 媒体、实时与运维

| 固定基线路由 | 鉴权和行为 | OpenRust 裁决 |
|---|---|---|
| `POST /v1/images/generations`、`POST /v1/images/edits` | 网关 Key，平台适配生成／编辑、JSON 或 multipart | GW-03 已验收 OpenAI 同协议的 JSON 生成与编辑、multipart 编辑、SSE、模型映射、分组及用量，以及 Bedrock 普通 JSON 文生图。其他原生上游及任务接口分别验收。 |
| `POST /v1/images/{generations,edits}/async`、`GET /v1/images/tasks/{id}`、`GET /v1/images/tasks/{id}/files/{index}` | 网关 Key，任务写入、状态和私有文件读取 | Windows Release 验证创建、跨 Key 拒绝、文件下载、过期清理及 Worker 恢复。[异步图片任务轮询](#异步图片任务轮询)、[F02 和 F09](todo.md#ai-07gw-05-最终验收) |
| `GET/POST /v1/images/batches`、`GET /v1/images/batches/models`、`GET/DELETE /v1/images/batches/{id}` | 网关 Key，批量任务增删查与模型目录 | G11 的 Gemini Developer API 和 Vertex 生命周期及费用估算已有 [Windows 三库证据](#图片批次固定基线)。供应商真实项目待验。 |
| `GET /v1/images/batches/{id}/items`、`GET /v1/images/batches/{id}/items/{custom_id}/content`、`GET /v1/images/batches/{id}/download`、`POST /v1/images/batches/{id}/cancel`、`DELETE /v1/images/batches/{id}/outputs` | 网关 Key，任务项、结果、取消与删除 | Gemini 批次结果和重试及 Vertex 单图、导出与清理已有 [Windows 三库证据](#图片批次固定基线)。供应商真实项目待验。 |
| `POST /v1/videos`、`POST /v1/videos/{generations,edits,extensions}`、`GET /v1/videos/{id}[/content]`、`GET /v1/videos/{generations,edits,extensions}/{id}[/content]` | 网关 Key，创建、编辑、扩展、状态与二进制读取 | Windows Release 用回环 xAI 上游验证三种操作、跨 Key 拒绝、HTTPS MP4 下载和来源校验。正式 xAI 环境见 E09。[通用视频任务](#通用视频任务固定基线)、[F09](todo.md#ai-07gw-05-最终验收) |
| `POST /{api/v3,v3,v1}/contents/generations/tasks`、`GET/DELETE /{api/v3,v3,v1}/contents/generations/tasks/{id}` 及无版本同路径 | 网关 Key，Seedance 任务创建、查询、删除及草稿引用 | Windows Release 用回环方舟上游验证四套路径及跨 Key 拒绝。正式方舟项目见 E07。[Seedance／方舟视频任务](#seedance方舟视频任务)、[F02](todo.md#ai-07gw-05-最终验收) |
| `POST /v1/tts`、`POST /v1/stt`、`GET/POST /v1/custom-voices`、`GET/PATCH/DELETE /v1/custom-voices/{id}`、`GET /v1/custom-voices/{id}/audio` | 网关 Key，固定版本依平台开放；文本、上传、下载或资源管理 | AI-06 已验收 xAI SDK [原生语音合成](README.md#xai-原生语音合成)与[原生转录](README.md#xai-原生转录)。GW-03 已验收 `POST /v1/tts` 的 HTTP 音频流和时间戳响应、multipart `POST /v1/stt` 和两条可选无版本别名。自定义音色六个操作和合成引用已通过本地三库验收。双向实时语音及供应商实机仍待验收。 |
| `POST /v1/live`、`GET /v1/live/{call_id}`、`GET /v1/realtime` | 网关 Key，Live 与 Sideband 或实时协议升级 | G18 的 Live 与 Sideband 创建、归属、双向帧、观察接管、到期回收和用量终态已通过本地三库。G19 的 xAI Realtime 升级、双向事件、取消和同连接多轮也已完成本地三库。 |
| `POST /v1/{web_search,x_search}` 和可选无版本别名 | 网关 Key、公开模型和搜索工具授权，转换为 xAI 原生 Responses | G20 已完成[独立搜索的本地三库验收](#xai-独立搜索)。供应商实机见 E09，工具计费见 B05。 |
| `POST /v1/systemone` | 网关 Key 与已发布的 TypeSafe 模型，原生同步分类 | G20 已通过 [System One 本地三库验收](#typesafe-system-one)。TypeSafe 正式账号和账单见 E11。 |
| `POST /v1/alpha/search`、`POST /backend-api/codex/alpha/search` 和可选 `POST /alpha/search` | 网关 Key、模型与网页搜索授权，管理端配置具名原生连接 | G20 [原生独立搜索](#codex-原生-alpha-search)和 [PAT 经 Responses](#codex-pat-经-responses-执行-alpha-search)已通过本地三库。工具费用见 B05，正式客户端见 G21。 |
| `GET /v1/usage` | 网关 Key，调用方用量 | GW-04 已实测按 Key 聚合、UTC 日序列及按公开模型分日期范围统计。旧 Sub2API 专用计费入口的历史联调和移除结果见本账本末节。 |

## 兼容路径与账号类型

| 基线入口 | 裁决 |
|---|---|
| 无版本 `/models[/{model}]`、`/messages/count_tokens`、`/responses[/*subpath]`（POST、升级 GET）、`/chat/completions`、`/embeddings`、图片／视频／语音／实时／搜索部分路径 | 已通过 [22 条既有别名的三库核对](#现有无版本路径核对)，后续[新增 Responses Compact 别名](#responses-独立压缩与归属校验)也已独立验收。其余待开放子路径和媒体别名见同节。 |
| `/backend-api/codex` 下的 `GET /models`、`POST /responses[/*subpath]`、`GET /responses`、`POST /alpha/search`、`POST /realtime/calls`、`GET /{call_id}`、`GET /realtime?call_id=…` | 已实测专用模型目录、Responses 生成与输入计数、WebSocket。Windows Release 回环验收覆盖独立搜索、实时会话创建及两种控制地址归属。固定客户端的实时会话、正式凭据及真实媒体见 G21／E11。[F02](todo.md#ai-07gw-05-最终验收) |
| `GET /antigravity/models`、`/antigravity/v1` 下的目录、Messages、计数和用量、`/antigravity/v1beta` 下的 Gemini 目录与动作 | G22 的[专用路径与账号隔离](#antigravity-专用路径与账号隔离)已通过本地三库。实际上游账号与原生凭证生命周期见 B01、E11。 |
| 上游 API Key、OAuth／订阅、平台专用连接与组合分组 | API Key 已通过 SDK 与自托管网关验证。同名模型按端点、原生／转换支持和账号可用性选路。OAuth 刷新、订阅限制、会话黏性、分组模型白名单和跨账号失败回退归 GW-04；管理与发布入口验收归 GW-05。 |

## F02 端点证据索引

Windows x64 Release 候选 `ac3e31b41` 启用根路径和 Antigravity 时，Artisan 注册 136 条记录，对应 193 个方法与路径组合。逐条索引位于 `target/tmp/ai-f09-ac3e31b41/capabilities/f02-route-evidence.json`，包含处理器、正向响应及有无路由缓存时的两份鉴权证据。复核了 64 个 `POST`、三项 `PATCH`、12 个 `DELETE`、57 个 `GET` 和 57 个 `HEAD` 的原始记录。八个升级入口的正向 `GET` 由 WebSocket 会话证明，普通 `HEAD` 返回 426。

| 协议入口 | 授权、归属与支持范围的复核位置 |
| --- | --- |
| 模型目录、详情和用量 | Key 与模型许可、按协议筛选、Codex ETag 及 Key 用量归属见 F02 的模型别名和用量用例。 |
| Chat Completions、Messages、Embeddings、Responses | F02 验证获准模型、错误端点、原生响应和适用的 SSE。持久响应的读写、游标、取消和签名压缩按原 Key 或模型绑定，进一步的状态限制见 G04。 |
| Gemini 原生及 Antigravity | F02 验证 Key、具名连接和动作限制，覆盖缓存、上传会话、文件、批次和结果归属。Antigravity 专用路由限定标记账号，普通路由参与由 `mixed_scheduling` 控制。 |
| 同步图片、异步图片和图片批次 | F02 验证公开模型授权、编辑格式、任务和私有结果归属。Worker、部分成功及清理分别见 G09 至 G12 和 B06。 |
| 方舟和 xAI 视频 | F02 验证路径别名、任务归属、草稿引用和 HTTPS 媒体来源限制。正式账号及账务见 E07、E09、G13 和 B07。 |
| xAI 音频、Live、Realtime 和 Sideband | F02 验证模型许可、音色所有权、会话归属和升级边界。固定客户端与真实媒体继续见 G21、E09 和 E11。 |
| 独立搜索和 System One | F02 验证模型与工具授权、输入限制和原生派发。实际账号和费用见 G21、B05、E09 和 E11。 |

F02 的 HTTP 结果主要使用回环上游。各动作的边界和真实项目仍以对应条目的实测为准。详见 [F02 验收记录](todo.md#ai-07gw-05-最终验收)。

## GW-04 上游 OAuth 客户端凭据

支持客户端凭据模式的具名 Bearer 连接可在 `ai.providers.<name>.oauth_client_credentials` 配置 `token_url`、`client_id`、`client_secret_env` 及可选 `scope`。连接只能选择 OAuth 或静态 `key_env` 中的一种凭据来源。授权端点和上游使用 HTTPS，本地回环夹具可使用 HTTP。令牌按连接保存在内存，按有效期续取。上游返回 401 时使该令牌失效，下一次请求再取令牌。连接资源范围按配置的主体和凭据派生，令牌续取时保持一致。

Windows SDK 原生 HTTP 回环通过一项测试，验证 Basic 客户端认证、表单授权、两连接隔离、缓存命中、过期续取、上游 401、授权服务器拒绝和应用重建后的重新取令牌。方舟和 xAI 静态 Bearer 各一项回归通过。日志为 `upstream-oauth-client-credentials.log` 与 `upstream-oauth-static-regression.log`。供应商原生用户授权、刷新令牌轮换及撤销继续按 B01 核对。 [OAuth 2.0 客户端凭据规范](https://www.rfc-editor.org/rfc/rfc6749.html#section-4.4)

## GW-04 上游 OAuth 刷新令牌

具名 Bearer 连接可通过 `oauth_refresh_token` 使用已授权的初始刷新令牌。配置 `token_url`、`client_id`、`client_secret_env`、可选 `scope`，以及 `refresh.initial_token_env` 和 `refresh.state_directory`。状态目录由应用部署方创建并提供一个绝对路径，应用加密密钥在重启时保持可用。轮换状态由应用加密后按连接写入该目录，刷新期间持有文件锁。明确收到 `invalid_grant` 或无法判断刷新是否提交时，保留失效状态，等待新的授权。客户端收到 401 时仍沿用原先的行为，令牌失效后由下一次调用触发刷新。

Windows 原生回环三项通过，覆盖原客户端凭据回归、两个连接分别轮换、应用重建后复用已轮换的刷新令牌，以及 `invalid_grant` 在重建后继续阻止请求。日志为 `upstream-oauth-refresh.log`。配置采用已获授权的刷新令牌作为启动凭据。供应商原生授权交互、主动撤销和真实服务重启继续按 B01 验收。 [OAuth 2.0 刷新授权](https://www.rfc-editor.org/rfc/rfc6749.html#section-6)

Windows x64 回环夹具同时启动同一连接的两次资源请求。客户端凭据和刷新授权两种模式均只发出一次令牌请求，两次资源请求使用同一令牌，另一连接使用各自的凭据独立取令牌。包含应用重建与撤销的四项回归通过，证据位于 target/tmp/ai-f03-1d24ab7ba/b01-oauth-concurrent.log。供应商原生授权和真实服务环境仍待验收。

配置 `refresh.revoke_url` 后，应用可通过具名连接的 `TextProvider::revoke_oauth_refresh_token` 撤销当前刷新授权。连接读取已轮换的刷新令牌，按 RFC 7009 提交撤销请求，收到 HTTP 200 后清除本连接缓存并持久化失效。重复撤销直接返回成功。其他进程已缓存的访问令牌仍由授权服务器的撤销语义与有效期决定。Windows 回环四项通过，覆盖轮换、撤销表单、只出站一次及应用重建后的失效。日志为 `upstream-oauth-revocation.log`。 [OAuth 2.0 撤销规范](https://www.rfc-editor.org/rfc/rfc7009.html#section-2.1)

## GW-04 上游账号冷却

`accounts.<provider>.cooldown_seconds` 以命名连接标识账号。收到 429、503 或 529 后，优先使用标准 `Retry-After`，缺少有效值时按配置冷却。所有引用该连接的模型共用状态。复用项目 Cache 和所有者锁，多个并发失败保留更晚的截止时间。冷却账号在发送前退出候选，依序选可用目标。无可用且有冷却候选时返回协议 HTTP 503 和最早重试时间。没有配置冷却的连接沿用原行为。

包测试与本地上游验证跨模型别名、原有限流及重放边界。独立 Artisan 验证配置，两个独立 HTTP 网关进程使用同一隔离 Redis 8，验证从一个进程触发到另一个进程路由、过期自动恢复、标准 HTTP 日期、并发更新时间及凭证脱敏。账号容量、粘性、分组和持久化管理归后续批次。

账号可通过 `accounts.<provider>.models` 限制允许派发的上游模型 ID。网关建立目标集时应用此清单。同一个公开模型仍可使用获准的备用目标。启用 `fallback_on_unauthorized` 后，401 可在现有回退条件内切换账号，并应用该账号配置的冷却期。

Windows SQLite、PostgreSQL 和 MySQL 验证未授权的上游模型从候选排除、401 后切换和冷却，以及账本按实际连接登记一条失败和三条成功。SQLite 另外运行黏性、分组授权及不可重放边界等四项回归。日志为 `gateway-account-model-grants*.log`。真实订阅权限的变化见 B02。

## GW-04 上游账号并发容量

在同一个账号配置中增加 `max_concurrent_requests`。参考固定 Sub2API 的 [ConcurrencyService](https://github.com/Wei-Shaw/sub2api/blob/0f6671457132425d1b84f3d80536b53e02942424/backend/internal/service/concurrency_service.go) 保留独占账号槽位和所有者语义。OpenRust 复用 Cache 的并发限流器，当前按候选顺序探测有空位的连接。响应流持有槽位，完成或断开时释放。进程异常退出由缓存租约到期恢复，内置协议请求的超时短于租约。全部候选无可用槽位时返回协议 503。

独立 Artisan 验证配置。两个网关进程共享 Redis 8，经本地上游验证相同账号跨别名和进程的忙碌状态、切换备用账号、原生 SSE 完成以及客户端断开导致的回收。框架 Cache 回归覆盖直接获取槽位、主动释放和丢弃后的复用。

## GW-04 下游分组授权

按固定 [Sub2API 组合路由](https://github.com/Wei-Shaw/sub2api/blob/0f6671457132425d1b84f3d80536b53e02942424/docs/COMPOSITE_GROUPS.md) 核对账号候选与分组归属。OpenRust 在现有模型映射上增加 `groups.<name>.models` 和可选的 `providers`。环境 Key 使用 `group` 继承分组范围，自身 `models` 可进一步收窄。模型发现、单模型读取、首选账号与备用账号均使用同一个分组权限，调用日志记录分组名称。

HTTP Kernel 和独立网关进程验证分组 Key 的列表、模型交集、不同账号选择，以及主账号 429 时未授权备用账号无请求。Artisan 检查配置和凭证脱敏。持久化 Key 生命周期、账号黏性和分组额度仍在后续批次。

## GW-04 数据库托管 Key

`managed_keys` 独立启用，通过 Artisan 签发、列出、轮换及撤销。复用 Laravel Sanctum 的摘要存储原则和框架安全随机源，明文仅在签发／轮换命令输出。组授权沿用网关配置，按 Key ID 计限流，轮换不会重置限额。认证走写库连接且实时核对到期与撤销，轮换用旧摘要条件更新，撤销移除摘要。使用专用迁移表，不混用应用用户的访问令牌。迁移、发布与自定义连接由原生 Artisan 提供。

本地 SQLite、MySQL 8.4.13 与 PostgreSQL 18.7 的独立运行验证迁移发布／回滚、摘要读回、立即轮换与撤销、过期、授权模型隔离和模型调用。数据库表不可用时托管 Key 返回脱敏 503，配置中的环境 Key 仍可鉴权。管理操作历史、按用量额度扣减和控制台页面待对应批次。

## GW-03 Responses 与 Anthropic Messages 的非流式工具转换

参考固定 Sub2API 的 [Anthropic 到 Responses](https://github.com/Wei-Shaw/sub2api/blob/0f6671457132425d1b84f3d80536b53e02942424/backend/internal/pkg/apicompat/anthropic_to_responses.go) 和 [Responses 到 Anthropic](https://github.com/Wei-Shaw/sub2api/blob/0f6671457132425d1b84f3d80536b53e02942424/backend/internal/pkg/apicompat/responses_to_anthropic.go)。转换标准客户端函数定义、工具选择、对象参数、文本结果和调用 ID。Anthropic 错误结果转为带错误标记的文本。拒绝重复、缺失或不匹配的工具历史，包含工具历史的上游调用不自动重放。

HTTP Kernel 及独立网关验证两个方向的工具调用、上游鉴权、结果回送和普通生成。测试覆盖并行 ID、无效历史、流式工具拒绝以及原有文本 SSE。Artisan 检查两个协议路由。流式工具转换、非文本结果和服务端工具另列待办。

## GW-03 Responses 与 Messages 流式工具转换

两端工具声明与完整历史沿用非流式转换。Anthropic 的 `input_json_delta` 和 OpenAI 的 `response.function_call_arguments.delta` 实时双向转换，保留调用 ID、事件索引和终止用量。最终参数须是合法 JSON 对象，且与之前实际发送的增量一致。缺失或矛盾的完成帧终止为协议错误，已开始的流不重放。

包测试覆盖调用开始、分段参数、工具结束、终止用量和错误；独立进程的两条 HTTP 路径均在上游等待信号期间收到第一段参数，Artisan 核对路由。服务端工具、附件及特殊工具协议仍待后续批次。

## GW-03 Responses 与 Messages 高级字段

两个方向的普通和 SSE 请求均转换用户消息内的 PNG 与 PDF，保持附件字节以及文本与附件的顺序。Responses 文件名映射为 Messages 文档标题，反向转换使用标题生成 PDF 文件名。测试中的远程图片在出站前返回各协议的 400。

签名推理历史和服务端网页搜索声明使用供应商原生协议。G02 经两种公开路径各提交四次普通或流式请求，核对跨协议转换的 400 响应及签名脱敏。客户端函数工具仍可双向转换。验收见 [G02](todo.md#gw-03-网关协议与资源)。

## GW-04 会话黏性

可选的 `account_session_ttl` 使用现有 `account_cache_store`，请求带上 `X-Session-ID` 后优先选择同一个下游 Key 和公开模型最近成功的具名连接与上游模型。缓存键为长度分隔后计算的摘要。候选仍须通过端点能力、组授权、冷却及并发检查。成功的 JSON 及已确认终止的 SSE 刷新记录，失败与截断不写入。缓存出错按正常路由顺序处理请求。

HTTP Kernel 验证非法和重复 ID、Key／模型别名隔离、首选失败后将可用连接写回。独立 Artisan 确认配置，两个 HTTP 进程共享 Redis 8，实测先回退并完成 SSE、跨副本命中、截断不黏连以及有效期结束回到主连接。协议上游使用真实 TCP 模拟。

- [Sub2API 固定 Responses 账号选择](https://github.com/Wei-Shaw/sub2api/blob/0f6671457132425d1b84f3d80536b53e02942424/backend/internal/handler/gateway_handler_responses.go) · [Bifrost 固定路由设计](https://github.com/maximhq/bifrost/blob/53c2fcc22acd5ec4a02b4bd03da9bcb34856c055/docs/providers/provider-routing.mdx)

## GW-03 Responses 到 Chat Completions

公开模型在授权和端点策略允许的情况下，Responses 优先使用原生连接，其次可选 Messages 或 Chat Completions。Chat 转换支持文本历史、系统指令、基础生成设置和 JSON 对象模式。共用 Responses 的输出与事件构造。用量中的提示 Token、缓存子集、生成 Token 与已报告的推理 Token 按 Chat 口径转换，缓存不重复计费。SSE 实时转发文本，确认 Chat 停止原因及 `[DONE]` 后发送终止事件。

包测试覆盖协议字段、JSON 格式、用量、显式端点限制及无完成状态时的错误。独立应用通过 HTTP 处理普通响应和实时 SSE，独立 Artisan 通过 SDK Responses 客户端调用网关后接入模拟的 Chat-only 上游。已确认首段文本早于上游结束。此批函数工具、附件、JSON Schema 以及反向 Chat 协议转换仍留待后续。

- [DeepSeek Chat Completions](https://api-docs.deepseek.com/api/create-chat-completion/) · [OpenAI Responses](https://developers.openai.com/api/reference/resources/responses/methods/create)

后续 Windows x64 回环验证严格 JSON Schema 和内联图片及文档的请求映射，远程图片在出站前被拒绝。Chat 的 `length` 和 `content_filter` 映射为 Responses 的不完整终态。Chat 成功状态的错误正文返回脱敏 502，流转换在发现错误选项时终止。证据见 [G01](todo.md#gw-03-网关协议与资源)。[Chat Completions 请求契约](https://developers.openai.com/api/reference/resources/chat/subresources/completions/methods/create)

## GW-03 Responses 到 Chat Completions 的客户端工具

带函数 Schema 的 Responses 工具转换为 Chat 的具名函数。支持工具选择、并行选项、历史调用和匹配的文本结果。缺失、重复或未配对的结果在出站前拒绝。普通响应与 SSE 提供原始调用 ID，SSE 可同时转发多个工具的参数增量。只有确认结束且每个工具参数是完整 JSON 对象后才交付最终事件，错误流不产生假的完成帧。

包测试验证多工具交错、无结果的调用历史、参数截断和 JSON 响应。独立 Artisan 调用 SDK，经 Responses 网关和 Chat 上游获得函数调用，使用框架参数验证执行后回传结果，最后得到文本。独立 HTTP 进程确认参数增量先于上游终止到达，随后验证完整参数、调用 ID 与用量。

## GW-03 Chat Completions 到 Anthropic Messages

同一 Anthropic 公开模型可接 Chat Completions。原生 Chat 仍优先，缺少原生支持时才转换。参考固定 Sub2API 的 Responses 中间映射，共用现有的文本、函数历史和 Anthropic 事件解析，再生成 Chat Completion JSON 或 SSE。转换覆盖停止词、生成 Token 参数、工具选择、调用 ID、参数片段、工具结果及可选的末尾用量帧。分段重放及跨协议工具结果必须完整且配对。

包测试验证原生上游认证、正常 JSON、工具回送、真实 SSE 和截断错误。独立 Chat SDK Artisan 调用网关并经 Anthropic 上游执行业务工具；独立 HTTP 验证首段工具参数早于终止到达，且最终用量准确合并缓存 Token。文本与客户端函数以本地真实 TCP 上游验收，附件、签名推理块和供应商实机另列。

- [Sub2API 固定 Chat Completions handler](https://github.com/Wei-Shaw/sub2api/blob/0f6671457132425d1b84f3d80536b53e02942424/backend/internal/handler/gateway_handler_chat_completions.go) · [Anthropic Messages SSE](https://platform.claude.com/docs/en/build-with-claude/streaming)

## GW-03 Anthropic Messages 到 Chat Completions

Messages 现在可在保留原生优先级的情况下选择 Responses 或 Chat-only 上游。复用既有协议映射处理文本、停止序列、客户端工具、调用 ID 和结果，转换上游缓存与生成用量。Chat 参数流可以交错，Messages 的首个工具块即时发送，其余工具按内容块次序缓冲，前一块关闭后才开始下一块。

独立 Artisan 使用 Anthropic SDK 通过网关调用 Chat-only 上游，验证框架工具执行和同一调用 ID 的回送。独立 HTTP 测试确认首个参数片段早于上游完成，且两组交错参数在下游依次成为完整的 Messages 内容块。包测试验证内容块次序与终止。附件、签名推理和服务端工具待对应协议批次。

## GW-03／GW-05 输入 Token 计数与无版本路径

GLM 两条公开计数入口可将客户端函数的名称、描述与对象 Schema 转换为原生 `tools[].function`。Windows x64 Release 回环确认供应商计数原样返回，显式严格模式在出站前拒绝。证据见 `target/tmp/ai-s20-cost-upstream/windows-release-glm-tools.log`。[GLM 文本分词器](https://docs.bigmodel.cn/api-reference/模型-api/文本分词器)

GLM 连接通过 `allow_text_token_count` 开放原生对话分词。两条公开计数入口将文本历史或用户消息中的内联图片转为原生 `messages`，读取 `usage.total_tokens`。Windows x64 Release 回环验证两种协议的模型、鉴权、文本空白、图文顺序、明确零与无效计数。正式项目需获准的 `ZAI_API_KEY` 和模型权限。[GLM 文本分词器](https://docs.bigmodel.cn/api-reference/模型-api/文本分词器)

MiniMax 通过具名 `openai` 驱动连接复用 Responses 原生计数转发。将公开模型的端点限定为 `responses/input_tokens` 和 `messages/count_tokens`。Windows x64 Release 回环验收验证 Bearer 凭据、实际模型、系统指令与原样有序历史，保留明确零并拒绝缺失计数，计数尝试的生成用量字段为空。正式项目实机见 E12。[MiniMax 输入 Token 估算](https://platform.minimax.io/docs/api-reference/responses-input-tokens)

Kimi 连接通过 `allow_text_token_count` 对公开模型开放文本估算。Responses 和 Messages 两种协议将系统指令和按原顺序排列的文本消息转换为原生 `messages`，读取 `data.total_tokens`，并返回 `Token-Count-Scope: text-only`。Windows x64 Release 回环覆盖系统指令、用户和助手历史、空白保留、明确零、负数、字段缺失及未启用估算。账本记录上游计数端点，生成 Token 字段为空。内联图片证据见下段，真实项目留待 E12 验收。证据见 `target/tmp/ai-s20-cost-upstream/windows-release-kimi-conversation.log`。[Kimi Token 估算](https://platform.kimi.ai/docs/api/estimate)

Kimi 图文估算沿用同一公开模型开关。用户消息内联 PNG 或 JPEG 会在出站前核对声明和内容，并按原顺序转换为原生 `image_url` 和 `text`，返回 `Token-Count-Scope: text-and-images`。两种协议均通过内联 PNG 的回环验收。日志见 `target/tmp/ai-s20-cost-upstream/windows-release-kimi-image-j3.log`。[Kimi Token 估算](https://platform.kimi.ai/docs/api/estimate)

### 近期计数与批次复验

下表记录 Windows 开发构建的增量验收。日志位于 `target/tmp/ai-s01-chat/`。正式候选和供应商项目的验收条件见 [F10](README.md#f10-候选关闭复核)。

| 契约 | 源码与 HTTP 夹具 | 已核实的证据 |
| --- | --- | --- |
| G08 原生媒体计数及兼容预设 | `src/protocol.rs` 依据供应商计数能力选路，`openrust-ai/src/text.rs`、`anthropic.rs` 及 `bedrock.rs` 声明驱动能力，`tests/token_counts.rs` 验证公开入口。 | OpenAI、Anthropic 和 Bedrock 的媒体转换见 `g08-{openai-pdf,anthropic-media,bedrock-media}-count-windows.log`。方舟分词及非计数预设的拒绝边界见 `g08-ark-tokenization-windows.log` 和 `g08-compatible-count-boundaries-windows.log`，计数套件 13 项通过。方舟三语页面构建见 `g08-ark-docs-build.log`。 |
| G11／G12 图片批次记录、结果关联与清理 | `src/protocol/image_batches.rs`、`gemini_batches.rs` 及 `gemini_batches/download.rs` 管理批次，`tests/gemini.rs` 和 `tests/vertex_batches.rs` 验证公开入口。 | SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 复验 Gemini 记录和输出的结算保护、Vertex 按顶层键关联及结果状态校验。见 `g11-gemini-record-delete-*.log`、`g12-gemini-cleanup-settled-*.log` 和 `g12-vertex-{key-origin,result-status}-*.log`。 |
| B06 原生 Gemini 批次删除、取消与并发结算 | `src/protocol/gemini_batches.rs` 处理原生操作，`src/usage/gemini_batches.rs` 保存单次结算，`tests/gemini.rs` 核对响应与 Artisan 账务。 | 三库均通过。已成功但缺少结果的批次保留删除前证据，终态后的取消跳过上游取消。两个网关实例并发下载均成功，账本仅登记一次 12 个输入 Token，成本和应收各 0.012 USD。见 `b06-gemini-{native-cancel,native-delete,concurrent-results}-*.log`。 |

新增 Responses 输入计数的原生出站和网关入口。Responses 和 Anthropic Messages 两种计数可双向映射，遵循路由目标及 Key 的模型授权，由上游计数。计数请求共用请求限额和账号选择，生成用量字段保持为空。Responses 计数允许内联文本及函数上下文，具备媒体计数能力的上游还可接收内联图片和 PDF。入口拒绝旧会话和上游资源引用。无版本路径由 `unversioned_paths` 显式开启，并继续使用原有 HTTP handler。

包测试验证根路径默认关闭、授权目录、跨协议认证及计数、共享限流、外部资源拒绝和用量日志。独立 Artisan 的 SDK 用根地址调用计数，独立 HTTP 验证 OpenAI／Anthropic 的真实协议映射和同一 Key 的限流。本地上游使用真实 TCP 协议模拟。Codex 专用模型目录、自托管状态和 WebSocket 仍待后续。

- [OpenAI Responses 输入计数](https://developers.openai.com/api/reference/resources/responses/subresources/input_tokens/methods/count) · [Sub2API 固定路由](https://github.com/Wei-Shaw/sub2api/blob/0f6671457132425d1b84f3d80536b53e02942424/backend/internal/server/routes/gateway.go)

### xAI 裸文本计数

公开模型设置 `allow_text_token_count` 后，两条计数入口可调用 xAI `tokenize-text`。单条用户消息可用字符串或单个纯文本块表达，成功时返回 `Token-Count-Scope: text-only`。供应商生成请求还包含协议包装和额外 Token。Windows 回环核对两条入口的原始文本及其首尾空白、范围头、模型启用开关、系统指令和多块输入拒绝、生成用量隔离。Messages 在协议转换合并文本块前拒绝多块输入。Windows x64 验收日志为 `target/tmp/moderation-win-02f9871d9/g08-xai-literal-final.log`。实际供应商验收需要启用 `tokenize-text` 的账号凭证和模型，还需用同一模型对照生成用量。

- [xAI 文本分词](https://docs.x.ai/developers/rest-api-reference/inference/other)
- [xAI 生成用量说明](https://docs.x.ai/developers/faq/billing)
- [Responses 计数请求格式](https://developers.openai.com/api/reference/resources/responses/subresources/input_tokens/methods/count) · [Messages 计数请求格式](https://platform.claude.com/docs/en/api/http/messages/count_tokens)

已安装的 Chat Completions 兼容驱动走能力判定。当前 DeepSeek、OpenRouter 和 Groq 预设没有接入专用计数路径。DeepSeek 提供离线分词样例，实际用量依赖对应模型和返回的生成计数。后续接入离线分词时须核对版本、模型与序列化范围，并在响应标明估算口径。

- [DeepSeek Token 与用量](https://api-docs.deepseek.com/quick_start/token_usage/)

G08 使用回环服务复验现有 DeepSeek、Groq 和 OpenRouter 生成预设。两种公开协议均返回 400，回环只收到具备计数能力的模型所发请求，拒绝分支没有生成用量。Windows x64 计数套件 10 项通过，见 target/tmp/ai-f03-1d24ab7ba/g08-count-provider-matrix.log。DeepSeek 文档给出离线估算示例，Groq 公开参考和 OpenRouter 的生成用量查询用于核对现有映射边界。[Groq API 参考](https://console.groq.com/docs/api-reference) · [OpenRouter 生成用量查询](https://openrouter.ai/docs/api/api-reference/generations/get-generation)

### Mistral 原生输入计数

Responses 计数直接调用 Mistral 原生 `/v1/responses/input_tokens`。Messages 计数沿用现有的 Responses 请求转换。Windows 回环验证公开模型重写、上游鉴权、明确零、无版本入口、负数返回 502 和生成用量留空。两套计数与 Gemini 回归共八项通过，两个 AI 包库级严格 Clippy 通过。日志为 `gateway-mistral-count*.log`。实际 Mistral 账号待验。

- [Mistral Responses 计数](https://docs.mistral.ai/api/endpoint/responses)

计数请求被上游拒绝时，网关保留 HTTP 状态和尝试记录。Windows 回环验证 Mistral 返回 403 且正文含 `usage` 时，账本日志仍将生成 Token 保持为空。计数和 Gemini 路由九项回归通过，日志为 `gateway-count-error-isolation.log`。

### Gemini 跨协议输入计数

公开 Gemini 模型可在 `endpoints` 发布 `responses/input_tokens` 和 `messages/count_tokens`。两条入口将内联文本、图片、PDF 与系统指令转换为原生 `countTokens`，保留上游返回的总数和明确零。附件沿用 SDK 的类型校验。远程附件、供应商文件 ID 和无法转换的工具在出站前拒绝。

Windows 回环验证了两种出站格式、上游鉴权、系统指令、助手消息、明确零和无效缓存计数。两条计数入口另核对 PDF 和 PNG 的原始编码及文本间顺序，并拒绝远程图片地址。计数与 Gemini 原生路由共七项回归通过，网关库级严格 Clippy 通过。日志文件名匹配 `gateway-gemini-count-bridge*.log` 和 `gateway-gemini-count-media*.log`。函数历史和供应商实机待验。

- [Gemini Token 计数](https://ai.google.dev/api/tokens)

两条入口也可转换客户端函数定义和调用历史。回环 HTTP 核对 Gemini 实际收到同批次的两个调用及对应结果，保留名称、调用 ID、参数与结果文本。孤立结果在出站前拒绝。Windows 七项回归和网关库级严格 Clippy 通过，日志为 `gateway-gemini-count-tools*.log`。实机计数及账单待核对。

- [Gemini 函数调用契约](https://ai.google.dev/gemini-api/docs/function-calling)

### Bedrock 原生输入计数

原生 Anthropic `messages/count_tokens` 校验上游的非负整数计数。明确零及上游扩展字段正常返回，缺失或负数返回 502，生成用量留空。Windows 回环 HTTP 和计数共 19 项回归通过，日志为 `gateway-anthropic-count-validation.log`。

- [Anthropic 输入 Token 计数](https://platform.claude.com/docs/en/api/messages/count_tokens)

SDK 复用 Bedrock Runtime 客户端，通过 `CountTokens(Converse)` 转换 Messages 的系统块、文本、函数定义与历史，以及内联图片和文档。Responses 计数复用到 Messages 的无状态文本和函数转换。网关沿用分组、模型、Key 限额和供应商选择。按固定 Sub2API 的计数入口区分计数与生成用量。OpenRust 保留出站尝试及 AWS 请求 ID。Bedrock 明确免费，跳过组和账号货币预算预占。

SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 经独立 HTTP 和 Artisan 读取路由、尝试及预算，核对两条协议、无版本路径、Bearer 和 SigV4 签名、原始系统和工具内容、内联文件、无权限及非法输入拒绝。协议服务返回 81、43、55 和明确 0。缺失或负数返回 502，AWS 403 与 429 保留状态并使用脱敏响应。八次实际出站均无生成 Token 和费用，双预算余额各为原有的 0.01 USD。新增回归锁定显式零和缺失区分。17 项网关回归、严格 Clippy 和三语文档通过。正式 AWS 账户及模型区域支持范围待实机验收，依赖 Mantle 的模型由相应入口另行覆盖。

- [AWS Bedrock CountTokens](https://docs.aws.amazon.com/bedrock/latest/APIReference/API_runtime_CountTokens.html) · [AWS 计数权限及支持范围](https://docs.aws.amazon.com/bedrock/latest/userguide/count-tokens.html) · [Sub2API 固定计数 handler](https://github.com/Wei-Shaw/sub2api/blob/0f6671457132425d1b84f3d80536b53e02942424/backend/internal/handler/gateway_handler.go#L2160-L2271)

## GW-04 持久化用量

可选用量账本覆盖实际发起的上游尝试。回退、SSE 正常终止、异常截断和下游取消均有独立进程验收。记录关联请求 ID、密钥标识、分组、入站和上游协议以及供应商实际用量。网关未尝试发送给上游的鉴权、模型和限流拒绝走原有 HTTP 路径。独立 Artisan 支持按请求或托管 Key 分页查询，详见[AI 验收账本](README.md#gw-04-持久化上游用量)。

## GW-04 分组输出配额

在用量账本上通过数据库事务提供共享的输出 Token 日窗口。按上游协议注入生成上限，对回退逐次预留。过量回报停止该分组当日生成。验证了两个实例并发、真实结算、取消、异常、额度不足和数据库恢复三库行为，详见[AI 验收账本](README.md#gw-04-分组输出-token-配额)。待核对金额、其他协议及未结算记录的管理入口。

## GW-03 Responses WebSocket

网关使用相同的 Bearer Key 处理升级，每次 `response.create` 重新鉴权并走同一模型路由和上游协议转换。SSE 事件转换为 WebSocket JSON 帧，单连接当前允许一条活动请求，可传入 `stream_id` 作为事件关联标识。断开时取消上游请求。原生 HTTP Responses 缺失已知终止事件时记作截断，包括只有 `[DONE]` 的响应。

独立 WebSocket 客户端使用实际网关进程，并通过独立 Artisan 撤销 Key。实测未鉴权、别名、首段早于完成、Chat 上游回退、权限撤销、取消、关闭码及 SQLite 用量入账。上游使用本地 TCP 服务。包测试、严格 Clippy、三语构建、两种部署路径的十二组浏览器及完整导航通过。上游 WebSocket、同连接历史续接和并行通道继续单列。

- [OpenAI Responses WebSocket](https://developers.openai.com/api/docs/guides/websocket-mode) · [Sub2API 固定路由](https://github.com/Wei-Shaw/sub2api/blob/0f6671457132425d1b84f3d80536b53e02942424/backend/internal/server/routes/gateway.go)

## GW-04 调用方用量

`GET /v1/usage` 接受 Bearer 或 `x-api-key`，在同一数据库查询内汇总当日、累计和最多 90 天的 UTC 日数据。仅使用当前凭证对应的托管 Key ID 或环境 Key 的私有作用域筛选记录。托管 Key 轮换保留历史。环境 Key 换凭证后新建统计范围，迁移前无法确定归属的环境 Key 记录仍可由运维通过 Artisan 查询。调用方响应省略上游名称、请求明细与凭证。

SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 的独立 HTTP 与 Artisan 验证了迁移发布、回退的请求／尝试去重、真实与缺失用量、UTC 日序列、两种鉴权头、仅大小写不同的 Key 名称隔离、凭证轮换、撤销及同名更换。两个包测试、严格 Clippy 与三语页面验收通过。依供应商价格计量、私有账单接口和固定基线的模型区间聚合继续单列。

- [Sub2API 固定 Usage handler](https://github.com/Wei-Shaw/sub2api/blob/0f6671457132425d1b84f3d80536b53e02942424/backend/internal/handler/gateway_handler.go)

## GW-05 官方 Codex 客户端

固定版 Codex 0.170.0 的已校验发布资产在隔离 Linux ARM64 容器运行。独立的 `codex debug models` 加载 OpenRust 目录，并保留 Codex 自带目录，验证授权别名、显示名称、上下文窗口及排除其他分组的模型。`codex exec` 使用公开别名，经过真实网关和本地 Responses 模拟上游完成流式回复。独立 HTTP 与 Artisan 验证模型目录格式、条件请求与协议路由。

原生 Responses 接受只包含客户端函数或自定义工具的命名空间。公开模型可用 `server_tools: ["web_search"]` 启用上游网页搜索；原生目标仍须通过当前 Key 的分组授权。需要原生 Responses 的工具不进入协议桥接，也不自动重放。HTTP 和包测试验证未开启的搜索、通过命名空间声明供应商资源工具，以及 Chat-only 模型处理原生工具的拒绝。两个包测试、严格 Clippy、三语构建、十二组浏览器及导航通过。该轮覆盖工具声明与文本回复，搜索执行、工具回送及供应商真实账号仍分列。

- [Codex 0.170.0 发布资产](https://github.com/openai/codex/releases/tag/rust-v0.170.0) · [Codex 配置参考](https://developers.openai.com/codex/config-reference)

## GW-03 Responses WebSocket 续接

在同一连接及 `stream_id` 下，可用最新的已完成响应继续文本与客户端函数对话。内存保留最多 512 KiB 和 256 项。续接时将历史转换为内联输入，保留函数的调用 ID 和结果，去除供应商消息条目的资源 ID。只使用当前轮的 `instructions`。每轮仍走既有 HTTP 准入、用量和上游协议适配。

独立 WebSocket、HTTP 和 Artisan 验证原生 Responses 与 Chat-only 上游的续接、同轮工具结果、过期响应 ID、不同连接／模型／通道、超长或不支持的续接输入、权限撤销、断流及记录。两个包测试、严格 Clippy、三语构建、十二组浏览器及导航通过。当前验证串行文本和客户端函数。上游 WebSocket、预热、并行通道、分叉、推理与附件续接单列。

- [Responses WebSocket 续接](https://developers.openai.com/api/docs/guides/websocket-mode#continue-with-incremental-inputs)

## GW-03 共享凭证的附件与音频资源

保留原生 OpenAI、Anthropic 的内联附件线路。请求引用由上游账号持有的文件、持久音频、消息或容器时，在出站前返回协议错误。覆盖 Responses 请求和函数结果的嵌套附件、Chat Completions 文件及续接音频、Messages 文件和容器。Responses 输入计数沿用原有的错误类型。

独立 HTTP 与本地 TCP 上游验证另一个账号的文件 ID 拒绝、OpenAI 两种协议和 Anthropic 内联附件的字节继续出站。两个包测试及严格 Clippy、三语构建、十二组浏览器与完整导航通过。带租户授权的网关资源分配和 Gemini 远程文件引用留待后续验收。

## GW-05 固定 DSH 客户端

使用与固定提交对应的官方 npm 包 `@deepseek-ai/dsh@0.2.3-alpha.2`，在隔离 Linux ARM64 容器和 Node.js 24.22.3 中运行。用不同具名连接分别配置 Chat Completions、Responses、Anthropic Messages 与 Gemini 原生协议。四次独立 headless 调用都通过实际网关获取流式响应，真实 HTTP 协议模拟服务核实原生鉴权、模型映射和用量。

实际 DSH Web 与 Chrome 验证从公开模型目录发现授权别名、排除未授权别名、在自定义连接中保存发现的 Chat 模型、手填 Responses 别名、用模型选择器选择后调用并显示本轮独立回复。运行时使用合成业务输入和隔离凭证。三语文档分别列出四种协议的 URL。供应商实机及其他 GW-05 入口继续验收。

- [固定 DSH 自定义模型说明](https://github.com/deepseek-ai/deepseek-harness/blob/4b399c39a6d1479cd84ca591b4d7c88e24d38a96/docs/user/guide/providers.md) · [DSH 固定版本发布](https://github.com/deepseek-ai/deepseek-harness/releases/tag/dsh-v0.2.3-alpha.2)

## GW-03 Responses WebSocket 并行通道和分叉

一个连接最多运行四个通道，每个活动通道使用独立的 `stream_id`。事件按所属通道返回。同一连接可从仍在内存中的响应分出新通道，来源通道可继续。每条连接最多保存四份有界历史，关闭时取消全部活动响应。继续沿用普通 HTTP 的授权、路由、配额及用量。

独立 WebSocket 与 Artisan 实测原生慢流尚未结束时另一 Chat 通道先完成、同通道重复请求拒绝、分叉后来源继续、函数结果、第五个活动通道拒绝、关闭连接后四个上游尝试全部取消入账。包测试、严格 Clippy、三语构建、十二组浏览器及导航通过。上游 WebSocket、预热、实时转向和其他类型的续接单列。

- [Responses WebSocket 并行与分叉](https://developers.openai.com/api/docs/guides/websocket-mode#fork-a-conversation-onto-a-new-stream)

## GW-03 xAI 原生工具授权

公开模型可在 `server_tools` 启用 `web_search`、`code_interpreter` 与 `file_search`。集合搜索需要配置 `file_search_collections`，逐项精确匹配请求的集合 ID。代码执行只允许新沙箱。选路同时验证下游 Key、分组可用连接和供应商支持的工具。相关工具请求及工具续步沿用已有防重放约束。货币费用上界未知时沿用硬预算的拒绝或监测设置。

真实 HTTP、独立 Artisan 和本地原生协议服务验证默认关闭、非法静态配置、未授权集合及旧容器、分组隔离、兼容连接选择、原生 JSON 与 SSE、OpenAI 搜索兼容及 SQLite 计费。拒绝请求均未出站。监测模式保留上游实际费用。网关和 SDK 共 24 项回归、两包严格 Clippy 及三语站点检查通过。供应商官方账户的实际工具执行仍待验收。

- [xAI 集合搜索](https://docs.x.ai/developers/tools/collections-search) · [xAI 工具费用](https://docs.x.ai/developers/pricing)

## GW-05 Codex 专用前缀

`/backend-api/codex` 复用主 Responses 路由的鉴权、模型授权和用量记账。同一个网关 Key 可以读取专用模型目录、创建 Responses、读取输入 Token 数量和建立 Responses WebSocket。官方 Codex 0.170.0 的 `debug models` 和 `exec` 分别在隔离容器中重新加载该目录和完成流式生成。独立 HTTP、WebSocket 和 Artisan 覆盖计数、鉴权、分组范围与路径边界。固定版 Realtime Calls 与独立搜索分别见[原版 Codex WebRTC 信令](#原版-codex-webrtc-信令)和[原版 Codex 独立搜索](#原版-codex-独立搜索)。

- [Sub2API 固定基线路由](https://github.com/Wei-Shaw/sub2api/blob/0f6671457132425d1b84f3d80536b53e02942424/backend/internal/server/routes/gateway.go#L408)

## GW-04 每个 Key 的模型用量

`GET /v1/usage` 的 `model_stats` 汇总当前 Key 最近 30 天的公开模型用量。`start_date` 和 `end_date` 以 UTC 日期指定包含首尾两天的范围。缺失或不可解析的日期使用相应默认值。`days` 仍控制日序列，累计字段仍覆盖完整账本。累计、日序列和模型汇总共用一次数据库语句快照。模型名按精确大小写区分。

SQLite、MySQL 8.4.13 及 PostgreSQL 18.7 均通过真实 HTTP、Artisan 和本地协议上游验证。用例涵盖未报告用量、一次请求两次尝试、起止同日、旧时段无结果、大小写别名、其他 Key 隔离、轮换后历史归属、撤销和同名静态 Key 换凭证。三语文档构建与根路径及 `/docs/` 导航验收通过。

- [固定 Sub2API Usage 与日期范围实现](https://github.com/Wei-Shaw/sub2api/blob/0f6671457132425d1b84f3d80536b53e02942424/backend/internal/handler/gateway_handler.go#L1616)

## GW-03 同步图片生成与编辑

`/v1/images/generations` 与 `/v1/images/edits` 复用公开模型映射、Key 分组、账号容量和持久用量。图片端点需在模型发布时显式配置，同时支持可选的无版本路径。生成接收 JSON，编辑接收 JSON 或 multipart 多图和遮罩。解析表单时保留提示词原始空格，向上游转发实际识别的图片 MIME。JSON 文件 ID 在出站前拒绝，以免跨 Key 引用共享资源。图片请求只派发一次，文本输出 Token 配额仍按支持的端点计量。

实际 Artisan 用 SDK 经 OpenRust 网关完成生成与编辑。独立 HTTP 验证相同图片原始字节、多图顺序、遮罩、SSE 完成与截断、否定鉴权、共享文件引用、公开模型名、503 后不自动重放及 SQLite 用量。异步图片任务、批量任务、其他媒体与供应商实机仍待对应批次。

- [固定 Sub2API 图片处理器](https://github.com/Wei-Shaw/sub2api/blob/0f6671457132425d1b84f3d80536b53e02942424/backend/internal/handler/openai_images.go) · [OpenAI 图片生成](https://developers.openai.com/api/reference/resources/images/methods/generate) · [OpenAI 图片编辑](https://developers.openai.com/api/reference/resources/images/methods/edit)

## GW-03 Bedrock Chat Completions

`chat/completions` 发布端点将普通文本映射到 AWS Converse，SSE 映射到 ConverseStream。复用 SDK 的 AWS 凭证链、原生事件解码及用量换算。保留前置 system／developer 和消息内的文本顺序，映射最大输出 Token、temperature、top-p 与停止字符串。返回公开模型名及可见推理。跳过供应商签名与不透明推理。网关在用量帧及 `[DONE]` 发出前保存最终用量。明确请求 `stream_options.include_usage` 时输出末尾用量帧，并在此前各数据帧中将 `usage` 设为 null。

独立 Artisan 实测 SDK 直连与 SDK 经网关。外部 HTTP 通过本地 AWS 原生协议服务验证 JSON、首段文本早于终帧、流式结束原因、三种用量选项、身份隔离、结构化及工具请求出站前拒绝、AWS 403 和截断无 `[DONE]`。SQLite 核对七次网关尝试的原生操作与 AWS 请求 ID。成功样例按 12 个基础输入、2 个缓存读取、3 个缓存写入和 4 个输出 Token 记录，隐藏用量帧时仍保存最终状态。以独立缓存费率复算，每个成功样例的上游成本为 0.03 USD、下游应收为 0.06 USD。截断和 403 的成本待核对，应收为零。31 项 SDK 与网关回归、严格 Clippy、三语站点和根路径及 /docs/ 导航通过。客户端函数、原生 JSON Schema 和内联媒体见下文。真实 AWS 账户验收继续单列。

- [AWS Converse 与 ConverseStream](https://docs.aws.amazon.com/bedrock/latest/userguide/conversation-inference.html) · [AWS 推理参数](https://docs.aws.amazon.com/bedrock/latest/APIReference/API_runtime_InferenceConfiguration.html) · [OpenAI Chat Completions](https://developers.openai.com/api/reference/resources/chat)

## GW-03 Bedrock Chat 客户端函数

Chat 函数定义、对象 Schema、`strict` 和工具选择复用 SDK 的 Converse 工具构造。模型支持相应选项时可用自动、必选及指定工具。在后续请求保留启用的工具配置，用原调用 ID 回送结果。同一助手轮的多个结果合并为一条 AWS user 消息。缺失、重复或不匹配的结果在出站前拒绝。网关核对返回的工具名称、调用 ID、选择策略及并行限制。SSE 在原生终帧验证参数和用量后交付工具。Chat Completions 签名或不透明推理的工具回放见下节。

本地 AWS 协议服务通过独立 Artisan 验证 SDK 直连与 SDK 经网关，两轮均保留 `stock:one`，总量为 34 输入和 8 输出 Token。外部 HTTP 验证 JSON 和 SSE 两轮、两个并行结果逆序回送、指定工具、必选、禁用、非法历史和签名不外泄。模拟工具调用的九次成功均各结算成本 0.03 USD、应收 0.06 USD。四次本地转换失败仍按 AWS 最终用量各记成本 0.03 USD，应收为零。缺最终元数据的截断流不发工具或 `[DONE]`，成本待核对。SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 均通过这组 HTTP 与 Artisan 验收。31 项回归、严格 Clippy 和三语站点通过。

- [AWS 客户端工具调用](https://docs.aws.amazon.com/bedrock/latest/userguide/tool-use-client-side.html) · [AWS ToolUseBlock](https://docs.aws.amazon.com/bedrock/latest/APIReference/API_runtime_ToolUseBlock.html) · [固定 Laravel BedrockTextGateway](https://github.com/laravel/ai/blob/1d269f2359aa166aaf10b212151bf556dd86a02e/src/Gateway/Bedrock/BedrockTextGateway.php)

## GW-03 Bedrock Chat 签名工具回放

普通助手消息及 SSE 增量可携带 `openrust_reasoning_replay`。使用应用加密服务保存原始 AWS 助手内容块，可见推理仍通过 `reasoning_content` 发出。状态绑定实际下游凭证、公开名、上游目标和显式 AWS 凭证，校验原始历史和助手文本及工具调用，有效期一小时。回放在预占和出站前验证，随后按原顺序恢复签名推理、脱敏块和工具调用。SDK 工具步骤自动保留此字段，跨进程共享应用密钥即可恢复。该批覆盖显式凭证的直接 Chat Completions 工具回放。Responses、纯文本轮次及默认凭证链见下文。

独立 Artisan 验证 SDK 原生直连，以及 SDK 经网关的普通和流式两轮工具调用。外部 HTTP 通过本地 AWS 协议服务验证原始签名和脱敏字节回送，两轮运用原始调用 ID。SSE 取回的状态可由另一工作进程接续。过期状态、修改密文、历史、助手文本、换下游 Key、轮换 Key、换公开别名或换 AWS 凭证均在出站前拒绝。SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 各核对八次签名网关尝试的用量及成本。31 项回归、严格 Clippy 和三语站点通过。正式 AWS 账户验收继续单列。

- [AWS 签名推理回放](https://docs.aws.amazon.com/bedrock/latest/APIReference/API_runtime_ReasoningTextBlock.html) · [Converse 会话要求](https://docs.aws.amazon.com/bedrock/latest/userguide/conversation-inference.html)

## GW-03 Bedrock Responses 签名回放

无状态 Responses 使用标准 `reasoning.encrypted_content` 保存已完成轮次的加密状态，普通响应和 SSE 输出推理条目。SSE 维持消息、推理项与函数项的索引和完成顺序。支持携带 `include: ["reasoning.encrypted_content"]`。客户端依次回送此前输入、输出、工具结果或下一条用户消息。Chat Completions 也可为正常结束的纯文本签名轮次返回原有加密字段。复用应用加密、时效、历史摘要和凭证绑定，加上入站协议隔离。包含 Bedrock 加密状态的 Responses 请求只会匹配支持该状态的 Bedrock 目标，携带状态的续轮不触发故障重放。

用本地 AWS 协议服务、独立 Artisan 和真实 HTTP 验证 Responses SDK 与外部客户端的普通及流式工具续轮，覆盖带可见文本的工具步骤、原始 `stock:one` 调用 ID、原始签名及脱敏块、纯文本续聊和跨进程恢复。更换 Key、别名、供应商或入站协议在出站前被拒绝。SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 各核对新增的八次工具及四次文本尝试。模拟费率下每笔用量为 17 输入和 4 输出 Token，成本 0.03 USD，应收 0.06 USD。31 项回归、严格 Clippy 和三语站点通过。默认凭证链见下节，正式 AWS 账户实测仍待验收。

- [OpenAI 无状态推理回放](https://developers.openai.com/api/docs/guides/reasoning#preserve-reasoning-without-stored-responses) · [AWS Converse 签名要求](https://docs.aws.amazon.com/bedrock/latest/userguide/conversation-inference.html)

## GW-03 Bedrock 默认凭证链签名回放

默认凭证链用同一份 SigV4 凭证快照执行 STS `GetCallerIdentity` 和 Bedrock 推理。凭证指纹相同时复用连接内的身份结果。角色范围包含 AWS 分区、账户、角色名和 IAM 角色唯一 ID，临时会话名变化不改变作用域。身份不可核实时拒绝带签名状态的续轮，普通无状态文本继续按该凭证发出。显式 Bearer 与 SigV4 沿用已有回放范围。配置为空的 Bearer 环境变量时，IAM 路径优先使用 SigV4，推理和目录采用相同选择规则。

真实 HTTP 与本地 STS／Bedrock 协议服务核对两次 AWS 签名使用的凭证。模拟共享 AWS 配置的 `credential_process`，在同一网关进程内换发临时凭证。Responses 签名工具回放和 Chat 纯文本回放均接续同一角色的新会话。同名但唯一 ID 不同的角色、其他账户及 STS 故障在 Bedrock 出站前拒绝续轮。独立 Artisan 验证两个目录调用使用 SigV4。SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 各核对五次新增推理尝试的用量和账务。模拟费率下每笔 17 输入、4 输出 Token，成本 0.03 USD，应收 0.06 USD。31 项回归、严格 Clippy 与三语站点通过。正式 AWS 账户仍待验。SDK 独立进程的审批与历史回放见[默认凭证链的审批与历史回放](README.md#默认凭证链的审批与历史回放)。

- [AWS STS GetCallerIdentity](https://docs.aws.amazon.com/STS/latest/APIReference/API_GetCallerIdentity.html) · [AWS IAM 角色唯一 ID](https://docs.aws.amazon.com/IAM/latest/UserGuide/reference_identifiers.html) · [AWS Rust 凭证链](https://docs.aws.amazon.com/sdk-for-rust/latest/dg/credproviders.html)

## GW-03 Bedrock 网关结构化输出

Chat Completions 的 `response_format.json_schema` 与 Responses 的 `text.format` 映射到 AWS `outputConfig.textFormat`。原样交付对象 Schema、名称与说明，供应商按其支持的 Schema 子集执行约束。网关为首次编译和生成提供 120 秒，支持同一请求声明客户端函数。格式为 `json_object` 且缺少明确 Schema 时拒绝。JSON 与 SSE 的正常停止需要产出可解析的对象，输出达到 Token 上限时保留部分文本及原停止原因。Responses 保留请求的格式元数据及缓存读取和写入用量。

本地 AWS 协议服务以独立 Artisan 验证 SDK 原生 `with_schema` 和 SDK 经网关，独立 HTTP 覆盖 Chat Completions／Responses 的 JSON 与 SSE、嵌套对象、与工具并用、首段 JSON 早于 AWS 终帧、预检、上游 400、达到 Token 上限，以及格式错误时不发成功终帧。SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 各核对 12 次网关尝试。AWS 报告 17 输入和 4 输出 Token 的成功样例按模拟费率成本 0.03 USD、应收 0.06 USD。四次格式错误仍按已确认用量入账，应收为零。31 项回归、严格 Clippy 和三语站点检查通过。原生 SDK 继续按固定 Laravel 的工具或 JSON 指令策略处理 `with_schema`。正式 AWS 账户及模型验收仍待执行。

- [AWS 原生结构化输出](https://docs.aws.amazon.com/bedrock/latest/userguide/structured-output.html) · [AWS JsonSchemaDefinition](https://docs.aws.amazon.com/bedrock/latest/APIReference/API_runtime_JsonSchemaDefinition.html) · [OpenAI 结构化输出](https://developers.openai.com/api/docs/guides/structured-outputs)

## GW-03 Bedrock 网关内联媒体

Chat Completions 的 `image_url`、`file` 和 Responses 的 `input_image`、`input_file` 保留文本和媒体块顺序。复用 SDK 的附件 MIME 校验与 Converse 内容块转换。支持 PNG、JPEG、WebP、PDF、UTF-8 文本和 Markdown，文档接受文件名加原始 Base64 或 Base64 data URL。每条文档消息需要文本提示，允许仅含图片的消息。按 AWS 限制和 SDK 附件预算检查大小、宽高、总数量和文档数量。远程地址、共享文件 ID、未支持的细节档位及 MIME 不一致在出站前拒绝。

用独立 Artisan、真实 HTTP 和本地 AWS 协议服务验收 SDK 直连、SDK 经网关及外部访问。Chat Completions／Responses 分别验证 JSON 与 SSE、图片文档原始字节、文本间隔、单图输入及非法输入；另验证带图片和 PDF 的两轮工具调用回送同样的原始附件。SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 各核对八次媒体网关尝试。每笔记录 17 输入和 4 输出 Token，按模拟费率结算成本 0.03 USD、应收 0.06 USD。账本没有保存附件数据。31 项 SDK 与网关回归、严格 Clippy 和三语站点通过。AWS 实机的模型媒体能力待验。

- [AWS Converse 消息约束](https://docs.aws.amazon.com/bedrock/latest/APIReference/API_runtime_Message.html) · [AWS 文档块](https://docs.aws.amazon.com/bedrock/latest/APIReference/API_runtime_DocumentBlock.html) · [OpenAI Chat Completions](https://developers.openai.com/api/reference/resources/chat)

## GW-03 Bedrock 文生图兼容入口

通过 `images/generations` 发布 Bedrock 文生图模型。Nova Canvas 和 Titan 的尺寸、质量复用 SDK 映射，在一次 AWS `InvokeModel` 中请求一至五张图片。Stability 按比例调用单图。入口返回 Base64 PNG，出站前拒绝 SSE、编辑、URL 或其他无等价映射的参数。网关账本保留实际上游模型、操作及 AWS 请求 ID。Token 缺失时保持未知，按图计费见下节。

本地 AWS 协议服务通过 SDK 直连和独立 Artisan 经网关生成同一 PNG 并从私有 Storage 逐字节回读。外部 HTTP 验证 Nova 的公开模型授权、Titan 双图与对应尺寸、Stability 模型 ARN 路径编码、无效响应、返回图片超出请求数量及供应商拒绝。SQLite 核对六次网关尝试的请求 ID 和状态，前置拒绝未出站。SDK 图片与八项网关回归、严格 Clippy 和三语站点通过。

- [OpenAI 图片生成](https://developers.openai.com/api/reference/resources/images/methods/generate) · [Nova Canvas 参数](https://docs.aws.amazon.com/nova/latest/userguide/image-gen-req-resp-structure.html) · [Titan Image Generator 参数](https://docs.aws.amazon.com/bedrock/latest/userguide/model-parameters-titan-image.html)

## GW-04 Bedrock 图片计费

迁移新增可空的 `output_images`，普通 Bedrock 图片响应只登记上游返回且通过驱动验证的图片数。Artisan 计费页和当前 Key 的 `/v1/usage` 显示已知图片数量，历史行及未确认数量保留未知。每图费率由部署者按模型配置并保存快照，使用现有分组倍率、账务精度及预算事务。预占按请求 `n`，结算按实际数量。失败尝试不产生下游应收，已出站但无可信数量的上游成本仍待核对。

SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 通过实际 HTTP、独立 Artisan 和本地 AWS 协议服务验收迁移发布、图片数量、费率快照、并发预占及 Key 用量汇总。模拟费率下，Titan 双图成本 0.06 USD、应收 0.14 USD。分组倍率 0.5 的样例请求两张并先预占 0.12 USD，实际返回一张后应收 0.06 USD。无效或被拒响应保留成本待核对。复验 Titan 批量向量、网关进程强制终止后的资金恢复、SDK 图片及网关回归。

图片费率按实际 Bedrock 参数查找 `image_tiers`。Nova Canvas／Titan 使用尺寸和质量，Stability 使用宽高比与默认质量。预占和结算共用选定的费率，持久保存价格版本、`image_tier` 和每图单价。没有匹配档位时回退至 `image`，无回退时保留待定金额，无法按该方向预占的硬预算拒绝出站。

SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 的本地协议样例验证 OpenAI 竖图请求使用 `768x1152/premium`，Titan 横图使用 `1152x768/standard`，Stability 使用 `3:2/default`。模拟费率下，Titan 双图上游成本为 0.07 USD。分组倍率样例预占 0.10 USD，实际返回一张后扣减 0.05 USD。还复验了 SDK 图片、向量批量、并发预算、中断恢复、网关回归、严格 Clippy 和三语站点。真实 AWS 账户的账单对账待验。Nova Canvas 的历史协议样例来自本地服务，现行 AWS 模型卡标记其已退役，公开示例改用 Stable Image Core。

- [AWS Titan 输出计价档位](https://docs.aws.amazon.com/bedrock/latest/userguide/titan-image-models.html) · [Nova Canvas 生命周期](https://docs.aws.amazon.com/bedrock/latest/userguide/model-card-amazon-nova-canvas.html) · [Stable Image Core 模型卡](https://docs.aws.amazon.com/bedrock/latest/userguide/model-card-stability-ai-stable-image-core-1-0.html)

## GW-03／GW-04 Gemini 异步批任务

内联批量生成和异步向量通过显式模型端点启用，复用 [Gemini 异步批任务 SDK](README.md#gemini-异步批任务-sdk)。提交登记一次出站尝试，保存下游 Key 归属、公开模型、原上游连接范围和实际任务名，客户端收到本地 ID。列表先按本地归属分页，再到对应连接读取状态。读取、取消和删除要求当前 Key 仍获准使用原模型和原上游范围。创建结果不确定时保留原尝试并停止选号。删除前先读取可用结果，成功删除后保留账务及本地删除标记。

结算复用提交时的费率快照。终态结果或必需计数迟到时保留待结算；证据齐全后用同一个数据库事务更新用量、两侧费用和预占，并发查询只结算一次。成功项形成应收，失败项的上游成本保留待核对。向量和文本生成批次按每项配置的输入上界预占货币预算。文本生成取分组预算、账号预算及分组配额的最严格单项限制，按候选数换算每个候选的输出上限，再汇总全批次。推理配置随原请求转发。文件型输入继续依赖私有 Storage 与网关文件归属。

SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 经真实 HTTP、独立 Artisan 和本地 Gemini 协议服务验证迁移发布、同名上游任务的账号隔离、公开模型重写、重启续查、托管 Key 轮换与撤销、上游凭证变更、分页、取消、删除、共享文件与文件搜索拒绝，以及备用连接存在时不重发提交。验证 SDK 经网关读取结果、终态先到及并发结算。生成样本一项成功一项失败，共确认 8 输入、3 候选输出和 2 推理 Token，应收 0.036 USD，成本待核对。向量批次预占 0.02 USD 成本和 0.04 USD 应收，结算 0.007 和 0.014 USD。`/v1/usage` 验证总量包含 Gemini 推理 Token。15 项回归、严格 Clippy 及三语文档通过。正式 Gemini 账号待实测。

同三库的独立 HTTP 与 Artisan 核对两条并发提交只放行一条。两项分别按两候选各 6 Token 和单候选 3 Token 预占，共 15 Token，预占成本 0.05 USD 和应收 0.10 USD。结果确认 13 输入、5 候选输出和 2 推理 Token，分别结算 0.027 USD 和 0.054 USD，配额计入 7 Token。取消且数据不足时保留输出配额和待核成本预占，释放应收预占。模拟上游超报 16 Token 时记录实际用量，停止该窗口继续准入。无效候选数、冲突字段和多模态输出在受限线路出站前拒绝。

- [Gemini GenerationConfig](https://ai.google.dev/api/generate-content#GenerationConfig) · [Gemini 推理 Token](https://aistudio.google.com/docs/thinking#token-limits)

### Gemini 批任务结果下载

上游提供 JSONL 结果时，网关在 `response.responsesFile` 公开绑定本地批任务的文件名。下载先按当前 Key 查任务，再验证当前模型授权和原上游账号范围，由已授权的上游任务响应解析真实文件名。上游文件标识、错误详情和响应头不随下载转发。逐行解析、保留条目 Key、重写模型名，并在最后一条发出前登记已确认的用量。截断或条目数不符时中断下载，原账目继续待结算。删除带结果文件的批任务前先读取结果证据。单行限制 64 MiB。

SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 使用独立 HTTP、Artisan 和本地 Gemini 协议服务验收网关下载。模拟内联批次返回文件结果，验证按分组隔离、原始文件名拒绝、JSONL 分块、没有换行符的最终行、截断重试、两进程并发下载和 SDK 下载。样本一项成功、一项状态错误，成功项仍结算 8 输入、3 候选、2 推理 Token，应收 0.036 USD，上游成本待核对。删除后原本地文件名不可再下载。正式账号验收仍待完成。

- [Gemini 批任务结果与 REST 下载](https://aistudio.google.com/docs/batch-api#batch-job-status)

### Gemini 文件型批任务提交

新增 Gemini JSONL 暂存上传，支持原生 resumable 会话启动、状态查询和单次完整文件提交。输入字节保存到私有 `local` 磁盘，数据库持有 Key 归属、对象路径、字节长度及 SHA-256。提交按同一 Key 查找本地文件，校验内容和每行的模型与资源，沿用内联批次的预算及输出配额处理，再将改写的 JSONL 上传到实际连接。客户端收到的任务、文件和上游凭证范围继续隔离。重复提交相同上传内容返回原文件，不同内容返回冲突。删除先标记本地文件不可再用，再清理文件对象，清理失败可重试。

SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 通过独立 Artisan SDK 上传、HTTP 文件型提交和本地 Gemini 协议服务验证文件仅存私有磁盘、跨 Key 拒绝、跨进程提交、上传重试和冲突、摘要不符拒绝、文件删除以及结果下载与结算。带硬预算和输出配额的两项样例在原生上传的 JSONL 中各限制 10 个输出 Token，应收预占 0.12 USD。首批采用单次 `upload, finalize`。续传和文件上限见下文，正式 Gemini 账号待实测。

- [Gemini 批任务 JSONL 文件上传](https://aistudio.google.com/docs/batch-api#input-file)

### Gemini 批文件分片续传

沿用 Gemini 的 `upload`、`query`、`upload, finalize` 和空正文 `finalize`。每次写入创建独立私有对象，数据库在同一次条件更新登记分片位置、对象引用、SHA-256 和已确认偏移。相同分片并发重发只登记一次，不同内容或不连续偏移返回当前进度与冲突。任务只能引用已经完成的文件，读取时按顺序验证每片长度和摘要。兼容已经发布的单对象记录。单次请求上限 8 MiB，每个文件上限 32 MiB、最多 256 片。

SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 以独立进程和本地 Gemini 协议服务验证 9 MiB JSONL 跨进程续传、同片并发重发、跨 Key 与错误偏移拒绝、空正文完成及其重试、旧单对象读取、分片损坏拒绝、目录删除和结果结算。带硬预算的样本验证重写后的文件仍发往同一上游连接，并预占 0.12 USD 应收。更大的文件和正式 Gemini 账号仍待验。

- [Google Go SDK 的 Gemini 分片上传实现](https://github.com/googleapis/go-genai/blob/main/api_client.go)

### Gemini 暂存批文件清理

上传会话自启动起保留 48 小时，已完成文件自首次确认上传起重新计时。到期后禁止查询、完成上传及提交批任务，升级前存在的文件从迁移起保留一个完整窗口。沿用网关用量连接的 Artisan 命令 `ai:gateway:batch-files:prune` 按过期索引有界选取候选，额外留 5 分钟收尾。该命令清理所属私有目录后删除对应记录，同一目录内未发布的文件一并清理。存储清理失败保留记录并返回非零退出码，`--pretend` 只统计。部署者可将命令登记到现有调度器。

SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 验收迁移回滚再升级、旧数据、过期拒绝、活跃文件保留、已完成和未完成会话清理、孤立暂存对象、清理失败重试及实际 `schedule:run`。Artisan 帮助通过现有语言资源覆盖 18 种运行时语言。三语开发文档给出调度用法。

- [Gemini 文件保留时限](https://aistudio.google.com/docs/files) · [Laravel 调度 Artisan 命令](https://laravel.com/framework/docs/12.x/scheduling#scheduling-artisan-commands)

## GW-03 xAI 网关语音合成

依据固定 Sub2API 的 Grok 语音入口开放 `POST /v1/tts` 及可选无版本别名。通过 `models.<name>.endpoints = ["tts"]` 向授权调用方发布。原生请求未指定模型时只选调用方唯一获准的合成模型，多模型需显式选择。公开别名和网关 Key 均不发往上游。共享连接允许 xAI 内置音色，合成输出支持二进制 MP3、WAV 和 PCM。上游结果须通过音频校验，并在持久化结算后交付。已经发往上游的合成请求失败后不自动重放。

本地 xAI 协议服务实测 SDK 直连、SDK 经网关、外部 HTTP、Artisan 路由和 SQLite 用量。校验上游身份、无版本别名、跨授权、多个模型、未知费用硬预算、请求限流、音色资源隔离、无 Token 误计、无备用重放、上游错误脱敏、二进制字节及结果类型。七次网关出站尝试含五次成功、一次上游 503 和一次无效音频，其 Token 与计费明细保持空值。13 项 SDK 和网关回归、严格 Clippy 及三语文档站点通过。字符计费与对账见下一节。HTTP 流式音频、电话编码和时间戳结果见下文。xAI 正式账户仍待验收。

- [固定 Sub2API Grok 语音路由](https://github.com/Wei-Shaw/sub2api/blob/0f6671457132425d1b84f3d80536b53e02942424/backend/internal/server/routes/gateway.go#L296-L309) · [xAI Text to Speech](https://docs.x.ai/developers/model-capabilities/audio/text-to-speech)

### xAI HTTP 流式语音合成

`POST /v1/tts` 的原生二进制响应使用框架的出站字节流。通过 MIME 和最短格式前缀校验后，服务器立即交付音频。支持 MP3、WAV、PCM、μ-law 和 A-law。上游传输错误、声明长度未达到的 WAV 和奇数字节的 PCM 终止下载并保留未完成账目。客户端取消会关闭上游流，已经发送的合成不自动重放。正常 EOF 在用量与字符费用结算后交付。

`with_timestamps: true` 使用 xAI 的 JSON 形状，核对 Base64 音频及编码、时长、字符与时间区间数组，保留识别的公开字段。xAI 语音对话 WebSocket 见 [G19 xAI Realtime](#xai-realtime-双向会话)。网关沿用连接的 HTTP 请求时限，正式 xAI 账号待 E09 验证。

SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 通过本地协议服务及独立 HTTP 和 Artisan，复验 SDK 直连、SDK 经网关、外部 HTTP、五种编码、被切分的 WAV 头、首个音频块早于上游结束、结算早于正常 HTTP 结束、字符时间戳、截断及客户端断开后上游连接关闭。三库各有 14 次网关出站尝试，其中七次正常结算、三次无效上游响应、三次流未完成、一次取消。失败和取消的供应商成本待证，不产生下游应收。13 项 SDK 和网关回归、严格 Clippy 和三语站点检查通过，并复验 SQLite 字符计费。

- [xAI HTTP 音频、时间戳与流模式](https://docs.x.ai/developers/model-capabilities/audio/text-to-speech)

## GW-04 xAI 合成字符计量、计费与对账

按上游原始 `text` 的输入字符计费，网关以 Unicode 标量值计数，保留空格、标点和语音标签。发音替换和文本规范化维持原计数。只在账本保存整数 `input_characters`，请求原文不入账。尝试级记录保留计数，调用方 `/v1/usage` 汇总已出站尝试，失败尝试保留计数。历史行的未知值不回填。

以 `speech_per_million_characters` 分别配置上游和下游费率，沿用价格快照、分组倍率以及现有的预算事务。硬预算在出站前按所选费率预占，成功后按实际账目结算。已出站且供应商费用未知的失败尝试保留上游预占，供正式证据核销。失败不形成下游应收。供应商合成费用以 `text_to_speech` 分类对账。

本地协议样本混合汉字、表情、组合字符及前后空格，共 7 个 Unicode 标量值。按样本上游费率 15 USD／百万字符计算为 0.000105 USD，应收按 20 USD／百万字符和 1.25 分组倍率计算为 0.000175 USD。并发下先到请求预占 0.0001 USD，第二次拦截在出站前。两笔失败先保留 0.00006 USD 上游预占，导入 0.00002 USD 与明确零后，合成汇总匹配 0.000275 USD，预占释放，Token 与转录汇总独立。SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 经独立 HTTP 和 Artisan 验收三条调用路径、分组与账号预算、并发预占、费率换版后旧快照、迁移发布及重跑保留历史行。12 项网关回归、严格 Clippy 和三语文档站点通过，并复验了 SQLite 转录账目。正式 xAI 账户的 Unicode 口径、实价及账单待 E09 实测。

- [xAI 语音合成入参和发音替换](https://docs.x.ai/developers/model-capabilities/audio/text-to-speech) · [xAI 按字符报价](https://docs.x.ai/developers/models/text-to-speech)

## GW-03 xAI 网关语音转录

通过 `models.<name>.endpoints = ["stt"]` 开放 `POST /v1/stt` 和可选的 `POST /stt`。调用方只有一个可用别名时可省略模型，网关将公开模型替换为上游模型。共享网关仅接受本次上传的单文件，初版含 multipart 头在内的请求体沿用框架的 8 MiB 上限，现行大文件入口见下文。拒绝远程 URL、重复单值字段及多文件。保留重复的 `keyterm` 与 `redact` 并将文件放在最后。容器音频按内容识别，原始 PCM、μ-law 和 A-law 按显式格式和采样率转发。响应保留转录、词级时间、说话人和音频时长，并屏蔽上游内部字段。

网关复用现有分组、上游账号、预算和用量登记。拒绝未知费用的硬预算在出站前拦截，已出站失败不自动重放。转录尝试的 Token 保持未知，按时长计费与对账见下一节。

本地 xAI 协议服务验证独立 Artisan SDK 直连、SDK 经网关和独立 HTTP。核对 WAV、原始 PCM、μ-law、A-law、原始字节与 MIME、重复字段、文件最后上传、模型和账号切换、跨 Key 拒绝、大小超限 413、恶意上游错误脱敏、无自动重放、异常时间戳及 SQLite 持久化。八次网关出站尝试含六次成功、一次上游 503 和一次无效时间戳，所有尝试的 Token 留空，结算未产生计费行。13 项 SDK 和网关回归、严格 Clippy 与三语文档站点通过。大文件流式接收见下文，正式 xAI 账户仍待验收。

- [固定 Sub2API Grok 语音路由](https://github.com/Wei-Shaw/sub2api/blob/0f6671457132425d1b84f3d80536b53e02942424/backend/internal/server/routes/gateway.go#L296-L309) · [xAI Speech to Text](https://docs.x.ai/developers/model-capabilities/audio/speech-to-text)

### Live／Sideband 出站传输

固定 Sub2API 基线的 `POST /v1/live` 与 `POST /backend-api/codex/realtime/calls` 接收 JSON 或 multipart 的 `sdp` 和 `session`。上游是 Codex Live 的 JSON 创建请求，使用对应账号授权、身份头和 attestation；返回 SDP 和指向网关 Sideband 的 `Location`。控制通道使用同一账号，支持客户端断开后的接管与会话回收。固定版没有无版本 `/live` 别名，旧版 OpenRust 没有对应 Rust 实现。

OpenAI 公开 Live 使用 `POST /v1/live/sessions` 的 WebRTC JSON 封装及 `/v1/live/sessions/{id}/attach`。公开 Realtime 使用 multipart `POST /v1/realtime/calls` 和 WebSocket `/v1/realtime?call_id=...`。供应商适配须分别核对其协议、账号授权和生命周期。固定 Codex 通道要求部署者具备实际账号和服务端 attestation 条件。

本批实现共用出站握手。它复用现有 Rust HTTP 客户端的鉴权、目标规则、TLS、中间件及诊断管道，使用已有 tungstenite 协议实现交换帧。成功升级前验证 HTTP 101 握手，禁止重定向与重试；HTTP Fake 不能生成实际升级连接。真实 TCP 测试通过文本与二进制双向交换、关闭帧、伪造握手拒绝、302 不跟随及 Fake 放行规则。框架 HTTP 客户端 47 项回归、两 AI 包库级严格 Clippy 和三语文档构建均通过。启用 AI 网关的应用构建完成，SQLite 音色 HTTP 与 Artisan 发布、迁移、路由缓存回归通过。SDK 已完成[两种上游的 SDP 创建与 Sideband](README.md#ai-06-live-webrtc-与-sideband)。网关实现与证据见 [Live 会话与控制入口](#live-会话与控制入口)。G19 的 Realtime 双向业务事件继续单独验收。

- [Sub2API 固定版路由](https://github.com/Wei-Shaw/sub2api/blob/0f6671457132425d1b84f3d80536b53e02942424/backend/internal/server/routes/gateway.go#L231)
- [Sub2API 固定版 Live 服务](https://github.com/Wei-Shaw/sub2api/blob/0f6671457132425d1b84f3d80536b53e02942424/backend/internal/service/openai_live.go#L261)
- [OpenAI 公开 Live 会话](https://developers.openai.com/api/reference/resources/live/methods/create/)
- [OpenAI 公开 Realtime 呼叫](https://developers.openai.com/api/reference/resources/realtime/subresources/calls/methods/create/)
- [OpenAI Sideband 控制](https://developers.openai.com/api/docs/guides/voice-server-controls)

### Live 会话与控制入口

`POST /v1/live` 和 `POST /backend-api/codex/realtime/calls` 接收 JSON 或 multipart 的 SDP 和会话，按照显式发布的 `live` 模型别名选路。Codex 路由只选 Codex Live 连接。响应返回 SDP 和网关生成的 Sideband 路径。固定基线未注册无版本 Live 路径。需要持久化用量配置以安装会话表。硬预算和输出配额当前缺少可用预占口径，因此在出站前拦截。

数据库保存本地 ID、Key 归属、路由族及上游账号的绑定、上游 ID 和控制租约。SDP、事件、音频、凭证和证明头保持在请求链路。每次升级重新校验 Key、路由和账号绑定，跨调用方使用 404 隐藏会话。原子租约跨进程排除并行控制连接，断开可重接。终态或可确认的上游资源消失会释放映射。超过一小时上限时向上游请求结束。观察进程和会话用量见[后台接管与终态归集](#live-后台接管与终态归集)。

SQLite、PostgreSQL 18.7、MySQL 8.4.13 使用独立本地网关进程和上游协议夹具验收。覆盖迁移发布、路由列表与缓存、两种创建、无版本路由拒绝、硬配额拦截、跨 Key 和凭证更换、同一会话双向帧与模型覆写、并行接管拒绝、断开后跨进程重接、终态回收和在线控制到期时主动请求挂断。SQLite 音色回归、12 项 SDK 和网关用例、两 AI 包严格库级 Clippy 及三语文档检查通过。真实供应商账号和 WebRTC 媒体平面留待实机验收。

### 原版 Codex WebRTC 信令

Codex 0.170.0 从 `Location` 提取 `rtc_…` 或 UUID，原网关返回的裸 ULID 无法被客户端使用。Codex 建立呼叫时签发 `rtc_` 前缀，存储和用量仍使用原始 ULID。V1 通过 `GET /backend-api/codex/realtime?call_id={call_id}` 接入，V3 使用 `GET /backend-api/codex/{call_id}`。已有裸 ULID 的 Codex 路径仍可重连。所有接入方式复用原 Key、账号指纹、模型状态和控制租约，外部 ID 映射到已有用量记录。

GitHub 发布资产的 macOS ARM64 二进制经 SHA-256 核对，为原版 Codex 0.170.0。在临时独立客户端目录通过 `app-server` 调用 `thread/realtime/start` 和 `stop`。SQLite、PostgreSQL 18.7、MySQL 8.4.13 对接本地上游夹具，验证 V1 和 V3 的真实 HTTP 呼叫、SDP 通知与 WebSocket 握手，V1 的 `session.update`、V3 直接接入、另一获准 Key 的 404、重复控制的 409、上游凭证和 attestation、路由缓存及正常停止。SQLite 后台观察与到期回收回归、11 项网关回归、严格库级 Clippy 和三语文档通过。正式供应商账号、服务端 attestation 和媒体平面仍需实机验收。

- [Codex 0.170.0 发布资产](https://github.com/openai/codex/releases/tag/rust-v0.170.0)
- [固定 Codex Realtime Call 的 ID 解析](https://github.com/openai/codex/blob/rust-v0.170.0/codex-rs/codex-api/src/endpoint/realtime_call.rs#L259)
- [固定 Codex 官方 app-server 信令测试](https://github.com/openai/codex/blob/rust-v0.170.0/codex-rs/app-server/tests/suite/v2/realtime_conversation.rs)

### Live 后台接管与终态归集

网关配置 Live 模型后，应用运行器 `ai-gateway-live` 按会话从持久存储认领无人控制的呼叫，每个进程最多保持 32 个后台观察通道。授权客户端连接时，观察者先关闭自己的上游通道再让出租约。前台断开后观察者可重新接管。进程退出时释放租约，异常退出由租约过期接管。未确定上游结束的记录保留，运行器稍后按原账号重试。

一个 Live 呼叫关联一条用量记录。后台或前台在同一个数据库事务内终结用量并移除映射。`resource_usage.session_duration_ms` 保存网关观察时长，供应商未报告的 Token、转录时长和费用保持未知。通过 `ai:gateway:usage:list --request-id=<id>` 查询。更换上游配置前应先结束使用该连接的现有呼叫，保留其原账号作为全生命周期的控制目标。

SQLite、PostgreSQL 18.7、MySQL 8.4.13 验证两进程抢占、观察者让权、客户端断开后再接管、模拟进程崩溃与租约到期、无人控制时的 Codex 关闭事件及公开 Live 挂断、暂时性 503 后重试和同期单条终态。另验证旧迁移回退再升级、旧无用量记录回收、Artisan 发布与查询及路由缓存。12 项 Rust 回归、两 AI 包严格库级 Clippy、SQLite 音色 HTTP 回归和三语文档构建通过。正式 Codex DeviceCheck、公开 OpenAI Live 模型权限及真实 WebRTC 媒体仍在 E11。

### xAI Realtime 双向会话

固定基线的 `GET /v1/realtime` 及可选无版本 `GET /realtime` 对接 Grok 语音对话。OpenRust 通过 `endpoints: ["realtime"]` 发布 xAI 模型，复用现有出站 WebSocket 和 Key、模型、账号并发授权。一次连接固定授权模型和目标。握手收到明确拒绝时可尝试获准备援，已经升级的连接保留原账号。JSON 控制、文本与音频事件、原始二进制音频和取消帧按原生方向转发。调用方收到公开模型名。服务端工具按已有允许配置，网关拦截未授权音色、MCP 地址、供应商会话恢复及外部呼叫 ID。单连接上限为一小时。

`response.done` 的 `billable_audio_seconds` 是会话累计值，换算为毫秒后存入 `resource_usage.billable_audio_duration_ms`。新的累计值先保存再交付终帧，重复值与回退值不重复累计。网关保留握手和断开证据。xAI 另有专用文本转语音 WebSocket，固定基线的 `/tts` 路由使用 HTTP POST。

xAI 的现行计价将音频和文本输入分开。默认服务端 VAD 按会话时长计费，按键通话按收发音频时长计费。文本按 `conversation.item.create` 事件计费，音频内容和 `function_call_output` 除外。终帧累计音频只覆盖已经报告的时长。 [xAI 实时语音计价](https://docs.x.ai/developers/models/speech-to-speech)

Windows 三库通过真实回环 WebSocket 验证同一会话同时保存 `forwarded_text_input_events: 2` 和累计音频 2,000 毫秒，重复及回退终帧和客户端断开后仍为同一条记录。文本计数以网关转发成功为依据，供应商实际接受数量与末次终帧后的用量仍待正式证据。日志为 `gateway-xai-realtime-usage-evidence*.log`。

已出站会话有音频或文本证据而缺少最终用量时，账本状态为 `partial`。Windows 三库验证客户端断开后仍保留该状态，日志为 `gateway-xai-realtime-partial-state*.log`。

配置下游模型的 `audio_per_hour` 和 `realtime_text_per_event` 后，每个 Realtime 握手保存费率快照。会话结束时按已报告音频和已转发文本计价，供应商成本等待账单。Windows 三库验证客户端断开后，2 秒音频和 2 个文本事件按夹具费率合计应收 0.028 USD，上游金额为空，重复与回退终帧未增加应收。日志为 `gateway-xai-realtime-receivable*.log`。

下游费率配置 `realtime_max_text_events` 后，网关限制每个会话转发的计费文本事件数，并将应收音频上限设为一小时。账本保留原始音频报告值。分组硬预算按上述两个上限在握手前预占。Windows 三库验证会话预占 36.008 USD、并发握手因预算不足收到 429、第三个文本事件在转发前被拦截、断线后预占归零并应收 0.028 USD。上游账户硬预算和输出 Token 配额仍缺少 Realtime 上限证据。日志为 `gateway-xai-realtime-group-budget*.log`。

Windows 三库复验已获预算的握手被上游 429 拒绝时，网关释放该握手的分组预占，已结算会话累计应收仍为 0.028 USD。日志为 `gateway-xai-realtime-handshake-release*.log`。

SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 使用本地供应商夹具实测 SDK 直连、SDK 经网关和独立客户端。覆盖路由缓存、Key 和模型授权、配额拒绝、双向文本和二进制、允许的搜索工具、音色校验、多轮取消与完成、上游错误脱敏、429 备援和握手关联。Artisan 在第一轮终帧后已读到 1,234 毫秒，第二轮及其重复帧后只记录 2,345 毫秒。14 项 Rust 回归、两 AI 包库级严格 Clippy、SQLite Live 和自定义音色 HTTP 回归及三语文档通过。真实 xAI 账号、模型和正式对账见 E09。

- [Sub2API 固定版 Realtime 路由](https://github.com/Wei-Shaw/sub2api/blob/0f6671457132425d1b84f3d80536b53e02942424/backend/internal/server/routes/gateway.go#L331)
- [xAI Speech to Speech 原生协议](https://docs.x.ai/developers/model-capabilities/audio/speech-to-speech)
- [xAI 累计计费用量示例](https://docs.x.ai/cookbook/examples/live-interpreter)

### xAI 独立搜索

固定 Sub2API 基线将两个独立搜索请求转换成 xAI Responses 服务端工具调用。OpenRust 沿用该协议形状，以 `endpoints`、`server_tools`、Key 和模型授权发布两个入口。无版本别名受 `unversioned_paths` 控制。支持 `query` 或 `input`、5 条默认和 20 条上限、X 用户与日期过滤和媒体理解开关。只有获准的 xAI 连接接收请求，模型由公开别名映射。输出限于供应商返回的工具来源或引用，过滤非 HTTP(S)、带用户信息及重复 URL。JSON 中的摘要只能补充已引用的 URL。

每次请求生成独立用量 ID，并区分入站搜索路由与出站 `responses`。成功终态持久化 `resource_usage.search_requests: 1`、上游请求 ID、报告的 Token 和费用。搜索次数表示独立请求次数。供应商工具调用、页面与帖子等单位计费归 B05。网关向上游应用输出 Token 配额，要求明确成本上限的预算在出站前拒绝。出站错误保留关联证据并脱敏，系统不会自动重放搜索调用。

SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 通过独立 HTTP 进程和 xAI 协议夹具验收。覆盖 Key、路由和缓存、公开与上游模型映射、参数、来源去重及伪造引用、预算与配额、重复查询独立计量、429 后无重放、未完成响应证据及 Artisan 查询。在三库分别核对五条成功用量，供应商模拟回报的 123456 ticks 均存为 0.0000123456 USD。两个 AI 包严格库级 Clippy、11 项 HTTP 和回退回归、三语文档通过。正式 xAI 连接、模型与费用留在 E09。

- [Sub2API 固定版独立搜索路由](https://github.com/Wei-Shaw/sub2api/blob/0f6671457132425d1b84f3d80536b53e02942424/backend/internal/server/routes/gateway.go#L339)
- [Sub2API 固定版 Web Search 转换](https://github.com/Wei-Shaw/sub2api/blob/0f6671457132425d1b84f3d80536b53e02942424/backend/internal/handler/gateway_web_search.go#L335)
- [Sub2API 固定版 X Search 字段](https://github.com/Wei-Shaw/sub2api/blob/0f6671457132425d1b84f3d80536b53e02942424/backend/internal/handler/openai_x_search.go#L12)
- [xAI Web Search](https://docs.x.ai/developers/tools/web-search)
- [xAI X Search](https://docs.x.ai/developers/tools/x-search)

### TypeSafe System One

`POST /v1/systemone` 复用 SDK 已有 `system-one` 驱动和 TypeSafe Bearer 连接。只对显式配置 `endpoints: ["systemone"]` 的公开模型授权，网关将公开别名映射到具名连接上的原生模型，并把响应模型映射回公开别名。固定基线只注册版本化入口。旧版 OpenRust 仅列过计划，当前 SDK 已按固定 Laravel 分类实现提供直连。

同步 JSON 接收字符串、对象或数组状态，允许同一次请求包含具名 `noul`、`choice` 和 `score` 问题。网关验证问题名、字段及分级类型，再用结构化 JSON 出站。固定基线范围为文本题型，网关拒绝图片资产、`box`、multipart 及流式调用。供应商现行 OpenAPI 另提供图像能力，SDK 直连的内联图片按原有契约运行。要求确定费用或输出 Token 上限的策略在出站前拦截。已派发的请求不自动重放。

成功响应保留具名答案与原始用量。独立用量记录接受上游数字及数字字符串，将报告数值归整后参与结算，供应商没有提供的字段保留未知。响应按固定 4 MiB 上限读取，超限和不可解析时保留已收到的上游状态及请求 ID 供对账。网关按实际映射模型与配置费率分别记录成本和下游应收。

SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 通过 TypeSafe 协议夹具的 SDK 直连、SDK 经网关和独立 HTTP。验证路由缓存、无版本路径拒绝、Key 和公开模型访问、三种题型、无权或无效请求、重复问题名、429 无重放、响应超限及错误证据。Artisan 和数据库均核对 12／4 Token、模拟成本 0.0002 USD 和下游应收 0.0004 USD。两 AI 包严格库级 Clippy、13 项 SDK 分类和网关回归、三语文档通过。正式 TypeSafe 账号与账单见 E11。

- [固定 Sub2API 网关实现](https://github.com/Wei-Shaw/sub2api/blob/0f6671457132425d1b84f3d80536b53e02942424/backend/internal/handler/gateway_systemone.go)
- [固定 Sub2API 校验与响应边界](https://github.com/Wei-Shaw/sub2api/tree/0f6671457132425d1b84f3d80536b53e02942424/backend/internal/pkg/typesafe)
- [固定 Laravel TypeSafe Gateway](https://github.com/laravel/ai/blob/1d269f2359aa166aaf10b212151bf556dd86a02e/src/Gateway/TypeSafeGateway.php)
- [TypeSafe 官方 OpenAPI](https://api.typesafe.ai/openapi.json)

### Codex 原生 Alpha Search

固定基线在 `/v1/alpha/search`、`/backend-api/codex/alpha/search` 及可选无前缀路径注册独立搜索。OpenRust 复用现有 OpenAI 连接、Bearer Key、公开模型与工具授权、并发和用量登记。配置 `endpoints: ["alpha/search"]` 和 `server_tools: ["web_search"]` 后，以具名连接 URL 为前缀请求上游。配置的凭证和身份头用于出站鉴权，转发可用的 Codex turn metadata 与原始查询参数。移除 Responses 专用状态字段及连接头，拒绝共享资源 ID 和流式请求，防止授权模型被用来访问其他租户资源。

返回 Codex 可读的 `output`、可选加密输出与结构化结果，保留结果 DTO 中的扩展字段，公开模型名覆盖出站模型。限制成功响应为 4 MiB，验证形状后才记录 `resource_usage.search_requests: 1`。有报告的 Token 写入独立用量。429、无效正文和超限响应保留上游请求 ID 和终态，异常不会重放到备用连接或计为成功搜索。要求已知费用上限的预算在出站前拒绝当前原生搜索。

SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 使用隔离原生搜索夹具通过独立 HTTP 和 Artisan。验证三条路径、无版本开关及路由缓存、Key、工具和模型权限、出站鉴权与剔除的连接头、重复查询参数、加密输出及扩展结果、429、超限响应和 14／5 Token。11 项 HTTP 与回退回归、两个 AI 包的严格库级 Clippy 和三语构建通过。PAT 连接行为见下节。官方客户端本地证据见[原版 Codex 独立搜索](#原版-codex-独立搜索)。正式上游权限在 G21，按次及供应商工具单位的计费在 B05。

- [固定 Sub2API Alpha Search 出站处理](https://github.com/Wei-Shaw/sub2api/blob/0f6671457132425d1b84f3d80536b53e02942424/backend/internal/service/openai_alpha_search.go)
- [固定 Codex SearchClient](https://github.com/openai/codex/blob/rust-v0.170.0/codex-rs/codex-api/src/endpoint/search.rs)
- [OpenAI Responses 网页搜索文档](https://developers.openai.com/api/docs/guides/tools-web-search)

### xAI 搜索计费与工具用量

独立搜索可通过 `ai_gateway.billing.downstream.<model>.search_per_request` 按成功请求计下游应收。上游 USD 成本采用供应商报告的 USD ticks。缺少这一金额时，账本保留待对账状态，因为模型 Token 数无法覆盖托管工具费用。Windows SQLite、PostgreSQL 和 MySQL 均验证两次成功搜索各应收 0.03 USD、已报告的成本为 0.02 USD、缺少成本时进入待对账，以及失败请求应收为零。上游使用 HTTP 客户端桩，日志为 `gateway-standalone-search-billing*.log`。 [xAI 工具计价单位](https://docs.x.ai/developers/pricing#tool-invocation-costs)

账本同时保存 xAI 响应提供的 `num_server_side_tools_used`、`x_posts_fetched` 和 `x_users_fetched`，供核查供应商工具用量。Windows 三库验证独立搜索请求计数与这三项供应商证据可共存，零计数也会保留。日志为 `gateway-search-tool-evidence*.log`。 [xAI 工具用量字段](https://docs.x.ai/developers/tools/tool-usage-details)

原生 Alpha Search 和经 Responses 转换的 Alpha Search 共用 `search_per_request`。成功请求需要为公开模型配置该费率。缺少费率时应收待补价，缺少供应商报告金额时上游成本待对账。Windows SQLite、PostgreSQL 18.7、MySQL 8.4.13 验证两条路径各应收 0.05 USD，原生结果缺少必要字段时应收为零。日志为 `target/tmp/moderation-win-02f9871d9/b05-alpha-search-*.log`。供应商正式计费仍待账单对照。 [OpenAI 网页搜索工具价格](https://developers.openai.com/api/docs/pricing)

Windows 三库发送两次相同的 Responses SSE 终态，确认一条用量记录保留两次工具调用的供应商总计及 0.02 USD 成本。日志为 `gateway-search-tool-terminal*.log`。

在同一调用标识下发送两个携带独立回合编号的 Responses 请求，每轮重复发送终态。Windows 三库验证第一轮的两次工具调用和 0.02 USD 成本、第二轮的三次工具调用和 0.03 USD 成本分别入账。上游请求未携带调用关联头。日志为 `gateway-search-tool-turns*.log`。

### Codex PAT 经 Responses 执行 Alpha Search

固定 Sub2API 对 Codex PAT 使用原生 Responses 托管网页搜索。OpenRust 在具名 OpenAI 连接通过 `alpha_search: "responses"` 显式选择该模式，默认继续使用原生 Alpha Search。部署方按获准连接配置 URL、凭证和身份头，客户端使用相同的三条路径、Key 和公开模型。网关将搜索命令和上下文转为 Responses 输入，传递网页搜索的上下文大小、地点、域名过滤、联网模式和输出 Token 上限。会话标识按下游 Key、模型、出站连接和原请求 ID 隔离。整个调用只派发一次。

SSE 的 `response.completed` 是成功依据。成功后返回文本和去重引用，引用保留可读标题和对应 `ref_id`。未完成、错误或超限时回传脱敏错误，已经观察到的用量可供核对。只有完整终态才记录成功搜索次数。用量标识保留入站 `alpha/search` 和实际出站 `responses`，以及上游报告的 Token 与请求 ID。工具调用费用见 B05。

SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 用协议夹具通过三条 HTTP 路径、路由缓存、工具和模型授权、上游鉴权、同一 ID 跨 Key 隔离、分段 SSE、文本增量及终帧、重复和无效引用、失败限流和半截用量、4 MiB 正文上限及 Artisan 查询。另通过 SQLite 原生 Alpha Search 回归、11 项 Rust HTTP 与回退测试、两个 AI 包严格库级 Clippy 和三语文档构建。固定客户端本地证据见下节。正式 PAT 凭证和上游权限在 G21。

- [固定 Sub2API 的 PAT 转换](https://github.com/Wei-Shaw/sub2api/blob/0f6671457132425d1b84f3d80536b53e02942424/backend/internal/service/openai_alpha_search.go#L140)
- [OpenAI Responses 网页搜索](https://developers.openai.com/api/docs/guides/tools-web-search)

### 原版 Codex 独立搜索

使用 SHA-256 核对后的 macOS ARM64 原版 Codex 0.170.0，在隔离客户端目录运行 `codex exec --json`。自定义 Responses 连接指向 OpenRust 的 `/backend-api/codex`，使用环境变量中的测试网关 Key。启用固定版的独立搜索 feature 与提供商能力开关，通过真实 HTTP 调用普通 Responses、`alpha/search` 与后续 Responses。

SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 各执行原生 Alpha Search、PAT 转 Responses 和 Key 授权反例。模拟模型先发出命名空间 `web` 下的 `run`，原版客户端发出独立搜索，输出包含 URL、标题与 `ref_id` 的 `web_search` 完成事件，再将结果文本以同一 `call_id` 的 `function_call_output` 回送并完成回合。只有普通 Responses 模型权限的客户端收到 `unsupported_endpoint`，上游没有收到独立搜索。三库均按搜索路径分别查得一条成功记录，PAT 转换记录 18／4 Token。Artisan 路由缓存和逐请求用量查询通过。三语文档记录固定版配置。正式 Codex PAT、账号权限、Realtime attestation 和媒体链路继续保留为 G21 实机项。

- [固定 Codex 独立搜索与工具回送测试](https://github.com/openai/codex/blob/rust-v0.170.0/codex-rs/app-server/tests/suite/v2/web_search.rs)
- [Codex 0.170.0 发布资产](https://github.com/openai/codex/releases/tag/rust-v0.170.0)

### Antigravity 专用路径与账号隔离

固定 Sub2API 路由将已授权的 Antigravity 账号用于专用路径，并支持账号显式参与普通调度。OpenRust 在 `ai_gateway.accounts` 的具名连接上配置 `platform: "antigravity"` 才注册该路径族。默认把该账号从普通路由的候选集中排除，`mixed_scheduling: true` 允许它参与普通调度。专用路径的候选与备援均限于标记账号，并继续校验 Key、模型及分组连接权限。不存在获准的候选时不出站。目录只展示获准的已发布别名。按固定基线，专用用量入口返回该 Key 的聚合结果。

复用现有 Anthropic Messages 和 Gemini 协议连接，连接 URL 指向部署者获准使用的 Antigravity 兼容上游。Gemini 专用动作按固定原生分支开放 `generateContent`、`streamGenerateContent` 和 `countTokens`。账户原生 OAuth 生命周期归 B01，正式账号和上游权限归 E11。

SQLite、PostgreSQL 18.7、MySQL 8.4.13 使用独立本地网关和上游协议夹具，完成 `route:list`、路由缓存、未配置账号时路径关闭、目录和单模型、Anthropic 消息与计数、Gemini 普通及 SSE 生成与计数、独立上游凭证、Key 归属、混合调度开关、503 备援隔离和用量核对。12 项 Rust 回归含新增目录与账号隔离测试，两个 AI 包严格库级 Clippy 及三语文档构建通过。

- [固定 Sub2API Antigravity 路由](https://github.com/Wei-Shaw/sub2api/blob/0f6671457132425d1b84f3d80536b53e02942424/backend/internal/server/routes/gateway.go#L511)
- [固定 Sub2API 原生 Gemini 动作](https://github.com/Wei-Shaw/sub2api/blob/0f6671457132425d1b84f3d80536b53e02942424/backend/internal/service/antigravity_gateway_gemini.go)
- [Google Antigravity 官方认证方式](https://antigravity.google/docs/install/)

### 现有无版本路径核对

`unversioned_paths` 默认为关闭。本轮基线范围有 22 条 GET／POST／PATCH／DELETE 路由（另有 GET 自动提供的 HEAD），与 `/v1` 共用 handler、Key、模型授权、账号选择及用量。包括目录和单模型、Chat、HTTP 与 WebSocket Responses、输入计数、Embeddings、Messages 计数、图片生成与编辑、TTS、STT、自定义音色六个操作、xAI 实时及三个独立搜索入口。[独立压缩验收](#responses-独立压缩与归属校验)增加第 23 条。固定基线没有根路径 Messages、System One、Live 或用量入口。

SQLite、PostgreSQL 18.7、MySQL 8.4.13 通过独立网关进程比较开关前后的 `route:list` 精确增量，重建两套缓存后逐路由发送 HTTP 请求。验证关闭时根路径 404、对应版本化路径继续要求认证，开启后两条路径均返回相同的未认证响应。另验收目录和单模型、Responses、原生计数和 Alpha Search 的授权、越权拒绝、相同上游路径及同一账目口径。新增 Rust 回归覆盖全部 22 条路径，四项计数测试与 12 项 HTTP／回退回归通过。计数测试的严格 Clippy 及三语文档通过。其他端点的成功请求及协议限制保留各节证据。

| 固定基线路由族 | 关联任务 |
|---|---|
| 其余适用的 Responses 状态与资源子路径 | G04 按固定基线逐条裁决。已验收 [`/v1` 持久响应读取和删除](#responses-持久响应与归属续接)及[输入条目分页](#responses-输入条目分页)，后台 JSON 执行和取消见[终态结算](#responses-后台执行与终态结算)，流式读取和剩余资源子路径仍待验。 |
| `POST /images/{generations,edits}/async` 和 `GET /images/tasks/{id}` | G09 与 G10 的任务归属与读取 |
| `/videos`、`/videos/{generations,edits,extensions}` 及其状态和内容路由 | G13 的视频任务与下载 |
| `/contents/generations/tasks` 及任务查询和删除 | G14 的 Seedance 路径族及所有权 |

Windows 通过 `route:list --json` 与测试应用 HTTP 请求核对已登记的 19 条新增媒体别名，覆盖异步图片提交、状态和文件、xAI 视频提交、状态和内容，以及方舟视频任务创建、查询和删除。开关开启时根路径要求认证，关闭时根路径返回 404，版本化路径继续要求认证。日志为 `gateway-media-aliases.log`。Responses 取消别名与其余状态操作的路径见[后台执行与终态结算](#responses-后台执行与终态结算)。

- [固定 Sub2API 无版本路由注册](https://github.com/Wei-Shaw/sub2api/blob/0f6671457132425d1b84f3d80536b53e02942424/backend/internal/server/routes/gateway.go#L381)
- [OpenAI Responses Compact 公开契约](https://developers.openai.com/api/reference/resources/responses/methods/compact)

### Responses 独立压缩与归属校验

根据固定基线与 OpenAI 原生契约，发布模型显式添加 `responses/compact` 即可使用 `POST /v1/responses/compact`、Codex 同名子路径和可选无版本别名。网关保留 `response.compaction` 形状、完整 `output`、上下文中保留的消息及上游使用量。同步压缩复用原生具名连接。上游状态型引用继续按现有规则拒绝。

压缩项由应用 Encrypter 封装，并验证下游 Key、公开模型、上游连接身份与凭证指纹及原上游压缩项 ID。后续 HTTP 或 WebSocket Responses 和二次压缩只会把校验通过的原始项送回同一连接。网关无需为这些压缩项另建数据库表。同一应用密钥的进程可继续回放，跨 Key、公开别名、凭证变更和篡改均在出站前拒绝。压缩与携带压缩项的请求派发后均不自动跨账号重放。

SQLite、PostgreSQL 18.7、MySQL 8.4.13 使用独立 HTTP、WebSocket 及上游夹具验收版本化、Codex、无版本路径、路由缓存、进程重启、授权及篡改拒绝、24／6 Token、无效上游结果和 Artisan 按请求查询。另通过 SQLite 全部 23 条别名精确核对、16 项 Rust 回归、两 AI 包严格库级 Clippy 和三语文档构建。服务端自动压缩见下一节。上游正式模型权限和 Responses 持久状态继续按 G04 与实机矩阵核对。

- [固定 Sub2API Responses 路径](https://github.com/Wei-Shaw/sub2api/blob/0f6671457132425d1b84f3d80536b53e02942424/backend/internal/server/routes/gateway.go#L241)
- [OpenAI 独立压缩契约](https://developers.openai.com/api/reference/resources/responses/methods/compact)
- [OpenAI 压缩上下文回放](https://developers.openai.com/api/docs/guides/compaction)

### Responses 服务端压缩

普通 Responses 的发布模型同时允许 `responses` 和 `responses/compact` 时，可向原生 OpenAI 连接发送 `context_management` 的正整数压缩阈值，或在输入末尾声明一个 `compaction_trigger`。沿用 `store: false` 以及对共享资源引用的现有约束。输入内声明的新工具与顶层工具使用相同的审批条件和供应商能力判断。

缓冲 JSON 和流式终态均保护完整的压缩项。SSE 及转发到 WebSocket 的中间项去除未完成的密文，完成项和最终 `output` 对同一上游项复用同一个受保护的值。压缩事件、普通输出和最终用量共用原请求 ID。上游意外返回的压缩项或缺少完成所需密文时，返回脱敏错误并保留已观测用量。之后的内联回放复用独立压缩的 Key、模型和连接绑定。

SQLite、PostgreSQL 18.7、MySQL 8.4.13 通过独立进程和 OpenAI 协议夹具验收缓冲 JSON、SSE 中间及完成事件、WebSocket 显式触发、进程重启后的 HTTP 回放、跨 Key 拒绝、阈值和触发顺序错误、模型能力门控、嵌入工具授权、异常事件脱敏和 75／9 Token。通过 Artisan 检查路由缓存与请求用量。另通过 SQLite 独立 Compact 回归、16 项 Rust 回归、两 AI 包严格库级 Clippy 和三语文档构建。真实上游模型权限仍待验收。持久状态见下一节。

- [OpenAI 自动压缩与触发项](https://developers.openai.com/api/docs/guides/compaction)
- [OpenAI SSE 压缩事件契约](https://developers.openai.com/api/reference/resources/responses/streaming-events)

### Responses 持久响应与归属续接

公开模型以 `responses_state: true` 显式开放持久响应，需要原生 OpenAI Responses 连接。创建时传 `store: true`，在 JSON、SSE 和 WebSocket 中获得同一响应的受保护标识。标识绑定下游 Key、公开模型、实际连接和上游凭证指纹。续接仅回到原连接，派发后不自动换账号重试。历史输入无法从续接请求估算，硬预算沿用未知成本策略。上游保存响应，网关通过现有加密服务保护标识。

`GET /v1/responses/{response_id}` 读取 JSON，`DELETE /v1/responses/{response_id}` 删除。资源操作复用现有 Key 准入与账号并发限制，不创建生成用量记录。读取隐藏上游的父响应标识。固定 Sub2API 基线的根路径和 Codex 路由没有这两个资源操作。输入条目和后台执行见后续小节。流式读取及其他共享上游资源由 G04 继续审计。

SQLite、PostgreSQL 18.7 与 MySQL 8.4.13 通过独立 HTTP 服务和上游协议夹具核对路由缓存、缓冲创建、SSE 标识一致、重启后的 HTTP 读取及 HTTP／WebSocket 续接、删除后 404。跨 Key、跨模型、上游凭证变化、标识篡改和直接传入上游 ID 均在出站前拒绝。成功的四次生成分别记录 14／2 Token，读取和删除不产生生成记录。Artisan 按请求查询通过。另在 SQLite 验证硬预算在出站前拒绝无法预估的历史续接，和两种压缩的独立回归。16 项 Rust 回归、两个 AI 包的严格库级 Clippy 和三语文档构建通过。全仓格式检查仍报告 Fortify 和框架测试的既有差异，全仓 Clippy 仍报告核心框架的四项既有告警。生产上游的实际权限、保留周期和费用继续按实机矩阵核对。

- [OpenAI Responses 创建](https://developers.openai.com/api/reference/resources/responses/methods/create)
- [OpenAI Responses 读取](https://developers.openai.com/api/reference/resources/responses/methods/retrieve)
- [OpenAI Responses 删除](https://developers.openai.com/api/reference/resources/responses/methods/delete)
- [OpenAI 会话续接与历史用量](https://developers.openai.com/api/docs/guides/conversation-state)

G04 复核 OpenAI 截图文件引用。网关拒绝 `computer_call_output` 中通过 `file_id` 引用上游文件的截图。Windows x64 的 HTTP 夹具收到 400 `unsupported_state`，回环上游没有收到连接。同用例复验未绑定的 MCP 项与容器引用。HTTP 和计数套件共 40 项通过，公共 HTTPS 图片用例沿用 G09 证据。日志见 `target/tmp/ai-g04-screenshot/windows.log`。[OpenAI Responses 创建契约](https://developers.openai.com/api/reference/resources/responses/methods/create)

G04 补验 MCP 工具列表的归属边界。OpenAI 在请求上下文已有 `mcp_list_tools` 时会复用工具列表。网关在 `protocol/resources.rs` 将客户端直接提交的列表与 MCP 审批及调用一起视为未绑定条目。Windows x64 Release HTTP 用例 `openai_responses_rejects_unbound_hosted_resource_items` 验证客户端收到 400 `unsupported_state`，且回环上游未收到连接。日志见 `target/tmp/ai-s20-cost-upstream/windows-release-g04-mcp-discovery.log`。 [OpenAI MCP 工具发现](https://developers.openai.com/api/docs/guides/tools-connectors-mcp#step-1-listing-available-tools)

G04 补验工具搜索结果中的集合授权。Responses 创建契约允许 `tool_search_output.tools` 携带文件搜索等工具定义。`protocol.rs` 将该列表交给与顶层 `tools` 相同的校验，以当前公开模型核对集合，并要求候选上游支持对应原生工具。Windows x64 Release HTTP 用例 `openai_file_search_requires_the_public_models_collection_grant` 验证两个位置均拒绝跨模型、跨 Key 和混合集合。获准的嵌套定义由回环上游原样收到，模型名按配置重写。日志见 `target/tmp/ai-s20-cost-upstream/windows-release-g04-tool-search-grants.log`。 [OpenAI Responses 创建契约](https://developers.openai.com/api/reference/resources/responses/methods/create)

### xAI Responses 有状态续接

xAI 原生 Responses 模型也可通过 `responses_state: true` 开放持久响应。HTTP 创建传 `store: true` 后，网关为上游 UUID 签发与调用方、模型、连接及上游凭据指纹绑定的公开 ID。后继请求仅发送本轮输入并把公开父 ID 还原为上游 UUID。

Windows x64 的公开 HTTP 路由用例使用框架 HTTP 客户端替身，核对签发、读取及续接。跨 Key、原始上游 ID 和未存储的响应均在出站前拒绝。SDK 工具套件经本地协议上游验证加密推理和工具调用的无状态回放。两套共 41 项通过，日志见 [S04](todo.md#ai-sdk)。真实项目的续接、存储与模型能力见 E09。[xAI 续接与本地回放](https://docs.x.ai/developers/model-capabilities/text/best-practices#send-encrypted-reasoning-back-with-every-turn)

### Responses 输入条目分页

按 OpenAI 原生契约开放 `GET /v1/responses/{response_id}/input_items`，沿用持久响应的 Key、公开模型与实际连接绑定，以及请求频率和账号并发限制。支持 `limit`、`order`、官方 `include` 字段及 `after`，接收重复 `include` 和 `include[]` 两种数组写法。条目 ID、`first_id` 和 `last_id` 共用稳定签名，签名绑定原响应及其归属。校验通过后只把原游标转交原连接。输入条目中的压缩项沿用加密保护，回放时还原上游原 ID 与原密文。固定 Sub2API 基线的根路径和 Codex 路由未注册该操作。

SQLite、PostgreSQL 18.7 与 MySQL 8.4.13 通过实际网关 HTTP 与 OpenAI 协议夹具验证路由缓存、重复查询 ID 一致、两种 include 编码、跨进程分页、空页、压缩项回放、无效查询及损坏上游页。跨 Key、跨响应游标、伪造游标和上游凭证变更均在出站前拒绝。四次生成的 14／2 Token 照常持久化，分页没有生成用量记录。Artisan 按请求核对通过。另通过 SQLite 持久响应及两种压缩回归、16 项 Rust 回归、两个 AI 包严格库级 Clippy 和三语文档构建。生产上游权限继续按实机矩阵验证。

- [OpenAI Responses 输入条目列表](https://developers.openai.com/api/reference/resources/responses/subresources/input_items/methods/list)
- [OpenAI Python SDK 分页入口](https://github.com/openai/openai-python/blob/main/src/openai/resources/responses/input_items.py)
- [固定 Sub2API Responses 路由](https://github.com/Wei-Shaw/sub2api/blob/0f6671457132425d1b84f3d80536b53e02942424/backend/internal/server/routes/gateway.go#L241)

### 异步图片任务轮询

`GET /v1/images/tasks/{id}` 按任务 ID、创建 Key 和到期时间读取任务元数据。Windows SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 使用迁移后的任务记录夹具验证处理中、完成、失败、跨 Key 拒绝及到期拒绝。SQLite HTTP 回归 15 项及严格 Clippy 通过。日志为 `gateway-image-task-read*.log`。提交、执行和私有图片存储待接入。

- [固定 Sub2API 异步图片契约](https://github.com/Wei-Shaw/sub2api/blob/0f6671457132425d1b84f3d80536b53e02942424/docs/ASYNC_IMAGE_TASKS.md)

配置 `image_tasks_disk` 后，`POST /v1/images/generations/async` 接收非流式 JSON，返回 202 和轮询位置。Artisan 的 `ai:gateway:images:run` 认领待执行任务并沿用普通图片生成的授权和计费。任务请求加密写入私有磁盘，已验证的 Base64 图片转为同 Key 可下载的私有文件。Windows 三库验收提交、两次命令执行仅出站一次、逐字节下载、跨 Key 拒绝和一条用量尝试。SQLite 共 16 项 HTTP 回归通过，网关严格 Clippy 通过。日志为 `gateway-image-task-submit*.log`。中断恢复、到期清理、上游 URL 结果与实机待验。

到期后可运行 `ai:gateway:images:prune` 清理任务目录和元数据。命令先在数据库中关闭到期任务，再删除该任务的私有对象，删除失败的任务记录保留供下次清理。Windows SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 验证未到期对象继续可读、到期后下载返回 404、首次清理删除对象和记录、重复清理返回零。生成用量记录继续可查。SQLite 16 项 HTTP 回归和严格 Clippy 通过，日志为 `gateway-image-task-prune*.log`。

新增认领期限后，`ai:gateway:images:recover` 将过期认领标记为 `image_task_interrupted`，该任务退出待执行队列，已有用量仍可用于核对。旧版本已认领记录沿用原来的到期清理。Windows 三库用数据库认领状态夹具验证有效认领保留、过期认领关闭、加密请求删除和重复执行。后续运行器没有新增上游请求。SQLite HTTP 16 项回归和严格 Clippy 通过，日志为 `gateway-image-task-recover*.log`。此批以认领状态夹具模拟中断，独立进程强制退出及已生成结果恢复仍待验收。

独立进程验收补充了真实中断。模拟上游确认收到生成请求并等待，数据库已登记出站且用量尚未完成。此时终止独立工作进程，再模拟认领期限已到。SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 均验证任务关闭、暂存请求清理、原出站记录保留及重复执行不再出站。SQLite 16 项 HTTP 回归通过，日志为 `gateway-image-task-kill*.log`。已有生成结果的恢复仍待验收。

成功保存全部图片后，执行器在写入终态前登记结果和逐张图片的 SHA-256。恢复命令核验私有文件后发布原结果。Windows 三库使用已经由真实 HTTP 生成的图片模拟检查点已写入、终态未写入，核对恢复前后下载字节一致、上游出站次数未增加。SQLite 16 项 HTTP 回归和严格 Clippy 通过，日志为 `gateway-image-result-recovery*.log`。

Windows PostgreSQL 18.7 使用验收表触发器阻止写入完成状态。从独立数据库连接确认检查点已经写入且任务仍在处理中后，强制终止独立 Artisan 工作进程。撤销触发器并模拟认领到期后，恢复命令发布同一结果，私有下载的 SHA-256 与检查点一致，上游请求和用量记录均未重复。SQLite 17 项 HTTP 回归和 MySQL 8.4.13 异步生成定向回归也通过。日志为 `gateway-image-checkpoint-kill*.log`。真实供应商需有图片生成权限的测试项目及已授权模型。

Windows x64 已将写入检查点后的独立进程强制终止验收扩展至 MySQL 8.4.13，并复验 PostgreSQL 18.7。两库均恢复原结果、保留私有图片的 SHA-256，且无重复出站或生成用量。SQLite 复验异步生成及上游接收请求后的进程中断，检查点写入后的强制终止仍待覆盖。日志为 `target/tmp/moderation-win-02f9871d9/g09-checkpoint-*.log`。 [MySQL 触发器语法](https://dev.mysql.com/doc/refman/8.4/en/create-trigger.html)

`POST /v1/images/edits/async` 接收非流式 JSON 或 multipart。网关先检查公开模型权限，multipart 复用同步编辑的图片与遮罩校验。后台任务使用原编辑端点执行。Windows SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 回环分别验证 JSON 内联数据和 multipart 原图及遮罩、提示词空格、任务完成及跨 Key 下载拒绝。SQLite 17 项 HTTP 回归和严格 Clippy 通过，日志为 `gateway-image-task-edit*.log`。多图编辑、上游 URL 结果和供应商实机待验。

异步 multipart 多图编辑另用两张不同的 PNG 验证 `image[]` 的发送顺序、原图与遮罩字节及结果下载。Windows 三库回环通过，SQLite 共 17 项 HTTP 回归通过。日志为 `gateway-image-task-multi-edit*.log`。

异步图片任务可通过 `image_task_result_origins` 配置可信 HTTPS 来源。网关以完整源精确匹配，直接下载时保留签名查询参数，并沿用图片校验及私有文件存储。Windows 三库用回环编辑请求和 HTTP 客户端桩验证允许来源、拒绝未配置来源、下载请求无 Authorization 头及原始图片字节。SQLite 17 项 HTTP 回归和严格 Clippy 通过，日志为 `gateway-image-task-url*.log`。真实 HTTPS 与供应商实机继续验收。

Windows SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 另在独立验收用例中，从公共 HTTPS 图片夹具真实下载 PNG，核对任务转存后的私有下载与独立 HTTPS 请求逐字节一致。生成仍使用本地协议服务。日志为 `gateway-image-live-https*.log`。

- [公共 HTTPS 图片验收夹具](https://httpbin.org/image/png)

### 图片批次固定基线

固定基线的批次上游为 `gemini_api` 和 `vertex`。模型目录为 `object` 与 `data`，模型条目含 `id`、`object` 和 `provider`，受分组能力、供应商账号和模型授权约束。提交接受具名模型、供应商和含 `custom_id` 的 `items`，支持 `Idempotency-Key`，成功返回 200。列表支持 `status`、`task_name`、`downloaded`、`from`、`to`、`limit` 和 `cursor`。读取、取消和删除按创建用户及 Key 查询。删除仅适用于处理终态，隐藏用户侧记录并返回 204。已提交至供应商的活动批次由相应上游处理取消。

OpenRust 已有 Gemini 批任务的生命周期、归属与用量，以及异步图片的私有存储。接续 G11 时先核对 Gemini 与 Vertex 的实际图片批处理能力和公开模型映射，再接入这些机制。现有 Gemini 文本生成与 Embeddings 批任务的验收未覆盖图片批次。

- [固定路由](https://github.com/Wei-Shaw/sub2api/blob/0f6671457132425d1b84f3d80536b53e02942424/backend/internal/server/routes/gateway.go) · [HTTP handler](https://github.com/Wei-Shaw/sub2api/blob/0f6671457132425d1b84f3d80536b53e02942424/backend/internal/handler/batch_image_handler.go) · [公开契约与服务](https://github.com/Wei-Shaw/sub2api/blob/0f6671457132425d1b84f3d80536b53e02942424/backend/internal/service/batch_image_public.go) · [供应商与结果说明](https://github.com/Wei-Shaw/sub2api/blob/0f6671457132425d1b84f3d80536b53e02942424/docs/BATCH_IMAGE_MVP.md)

`GET /v1/images/batches/models` 返回经网关 Key、分组和上游连接授权筛选的公开模型别名。Gemini Developer API 图片模型通过 `gemini_image_batches: true` 和 `batchGenerateContent` 显式配置。Windows Gemini HTTP 共两项通过，验证未认证请求拒绝、分组及 Key 授权、普通文本批次排除和原生 Gemini 回归。日志为 `gateway-image-batch-catalog.log`。Vertex 目录及批次执行待验。

Gemini 原生 `POST /v1beta/models/{model}:batchGenerateContent` 对显式图片输出应用相同的模型授权，复用原生批次的归属持久化。Windows SQLite 回环验证普通文本批次别名与越权 Key 在出站前拒绝，授权提交保留提示词和单项键，响应使用网关批次 ID 和公开模型。另验证跨 Key 查询拒绝。Gemini HTTP 两项通过，日志为 `gateway-image-batch-native-submit.log`。

网关 `POST /v1/images/batches` 支持 Gemini Developer API 内联提交，`GET /v1/images/batches/{id}` 按创建 Key 和绑定供应商连接读取状态。Windows SQLite 回环验证请求展开、宽高比映射、原生与公开批次标识隔离、跨 Key 拒绝及状态从已提交更新为运行中，Gemini HTTP 共两项通过。日志为 `gateway-image-batch-public-submit.log`。持久化幂等键、完整公开字段、分页筛选、重启后查询、取消、删除及其他供应商仍待验收。

- [Gemini Developer API 图片批处理](https://ai.google.dev/gemini-api/docs/batch-api#image-generation)

`POST /v1/images/batches/{id}/cancel` 读取原批次状态，经绑定的 Gemini 连接发送取消请求并复查上游状态。Windows SQLite 回环验证跨 Key 取消在出站前拒绝，创建 Key 收到 `cancelled`，对已取消批次重复操作只读取当前状态。Gemini HTTP 两项通过，日志为 `gateway-image-batch-cancel.log`。

`DELETE /v1/images/batches/{id}` 按创建 Key 隐藏终态批次记录。Windows SQLite 回环验证跨 Key 返回 404，活动批次返回 409，终态记录删除返回 204。删除后查询和重复删除返回 404。供应商结果清理由 G12 跟踪。Gemini HTTP 两项通过，日志为 `gateway-image-batch-delete.log`。

成功或部分成功的图片批次等待结果用量结算期间，删除记录返回 409 `batch_usage_pending`。Gemini 文件型批次在 Windows SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 验证了终态先到、删除被拒绝、结果随后可导出及清理、最终删除返回 204。日志见 `target/tmp/ai-s01-chat/g11-gemini-record-delete-*.log`。

`GET /v1/images/batches` 按创建 Key 及批次 ID 倒序分页，并支持任务名称与状态筛选。筛选基于当前页读取的供应商状态，页内匹配量可能少于 `limit`，客户端可按 `next_cursor` 继续读取。Windows SQLite 回环验证两页连续读取、筛选、原生批次隔离及跨 Key 隔离。Gemini HTTP 两项通过，日志为 `gateway-image-batch-list.log`。时间及下载状态筛选待实现。

Windows SQLite 另用新启动的测试进程重新装配网关和数据库连接，通过 HTTP 读取原进程提交的批次，验证原 ID、任务名及供应商运行状态。独立进程用例及 Gemini HTTP 两项通过，日志为 `gateway-image-batch-process-read.log`。

图片批次的 `Idempotency-Key` 按创建 Key 和规范化请求摘要持久化，数据库唯一索引控制出站前的领取。相同请求复用批次并刷新状态，不同请求返回 409。提交结果尚未确认时返回 409，原记录已删除时返回 404。Windows SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 回环通过，核对复用时仅查询上游，冲突和删除后的重试均未发送新创建请求。日志为 `gateway-image-batch-idempotency*.log`。

图片批次从本地批次 ID 读取创建时间，在响应中返回 Unix 秒。列表支持 `from` 和 `to`，从当前页按创建时间筛选，超出范围的记录不会触发上游查询。Windows 三库回环验证 Unix 秒、RFC 3339、UTC 日期和无匹配时间区间。日志为 `gateway-image-batch-time*.log`。

Gemini 图片批次将供应商创建时间映射为 `submitted_at`，将批次请求统计映射为 `success_count` 和 `fail_count`。字段缺失或统计越界时相应值为 `null`。Windows 三库回环验证带小数秒的时间戳、字符串和整数计数以及显式零。日志为 `gateway-image-batch-public-fields*.log`。

- [Gemini 批任务资源字段](https://aistudio.google.com/api-reference/batch-api#data-models)

`GET /v1/images/batches/{id}/items/{custom_id}/content` 支持 Gemini 内联响应，按创建 Key、供应商绑定、返回的单项键和图片索引读取。Windows 三库验证 PNG 逐字节一致、禁止缓存、跨 Key 拒绝和同批失败项不可下载。重复输出暂按供应商返回的展开键索引。日志为 `gateway-image-batch-inline-content*.log`。

`GET /v1/images/batches/{id}/items` 按创建 Key 返回 Gemini 内联任务项，支持偏移游标和按状态筛选。Windows SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 验证成功项的 MIME 类型和图片数、失败项的公开错误、连续两页及跨 Key 拒绝。日志为 `gateway-image-batch-inline-items*.log`。

新提交的 Gemini 批次携带原始任务项标识，列表按原始 `custom_id` 聚合重复输出，内容接口按组内顺序寻址。早期响应通过展开键读取。Windows 三库验证同项两张图片、第二张图片的原始字节、独立失败项和跨 Key 拒绝。日志为 `gateway-image-batch-item-grouping*.log`。

`GET /v1/images/batches/{id}/download` 通过 `zip` 8.6.0 的 Stored 模式导出终态 Gemini 内联结果，包含图片、`manifest.json` 和 `errors.json`。当前导出限制为 200 个成功任务项及 128 MiB 图片内容。Windows 三库读取返回的 ZIP，核对两张 PNG 原始字节、原始任务项与图片索引、失败项记录和跨 Key 拒绝。日志为 `gateway-image-batch-zip*.log`。文件型结果、下载状态持久化和结果清理继续验收。

网关生成 ZIP 后、发送响应前记录首次 `downloaded_at`。列表在数据库分页前应用 `downloaded` 筛选。Windows 三库验证导出后的批次和未导出的批次分开筛选，返回相应时间，并核对单项页的 `has_more`。日志为 `gateway-image-batch-downloaded*.log`。

图片批次结果入口可使用 Gemini 终态返回的同源 JSONL 文件，复用原生下载的行数核查和用量归集。Windows 三库通过 HTTP 读取三行结果并导出 ZIP，验证两张图片的字节、失败项和跨 Key 拒绝。合并结果限制为 128 MiB。日志为 `gateway-image-batch-jsonl*.log`。

公开 Gemini 图片批次现通过同源可续传上传提交 JSONL，生成请求仅引用刚上传的文件。文件行键同时关联原 `custom_id` 和展开项，结果按原任务项归组，已有幂等摘要仍可重放。Windows 三库回环核对上传命令、文件正文、文件引用、ZIP 的图片与失败项，并确认同键重放只查询批次。日志为 `gateway-image-batch-file-submit*.log`。供应商真实项目、文件清理和重试仍待验收。

Windows 三库模拟文件上传返回 503，验证释放尚未提交的批次登记后，原幂等键可以重试。重试完成上传并向供应商创建一次批次。批次创建已发出而结果未知的场景仍保留原登记。日志为 `gateway-image-batch-upload-retry*.log`。

`DELETE /v1/images/batches/{id}/outputs` 清理终态批次的结果文件。网关通过绑定的 Gemini 连接读取 JSONL 用量证据，再删除由上游批次返回的同源结果文件。内联结果通过持久化标记停止向客户端提供。Windows 三库验证跨 Key 拒绝、同源文件删除、重复清理返回原时间及清理后拒绝导出。日志为 `gateway-image-batch-cleanup*.log`。

客户端可用 `parent_batch_id` 重提选定任务项。网关校验父批次归属并为新批次保存原始批次 ID。Windows 三库验证具有相同模型权限的其他 Key 无法引用该父批次，列表返回父批次 ID，重试只发送客户端重提的失败项，连续重试仍关联最初批次。日志为 `gateway-image-batch-parent*.log`。

图片批次列表使用与响应一致的公开状态筛选。Windows 三库验证 `status=output_deleted` 返回已清理的批次，并排除其他记录。日志为 `gateway-image-batch-cleaned-filter*.log`。

Vertex 图片批次使用项目与区域下的 `batchPredictionJobs`。提交引用 Cloud Storage JSONL 输入和结果前缀，状态读取使用返回的完整任务名。固定实现和 Google Cloud REST 文档均区分任务 API 与对象存储。当前 OpenRust 的 Gemini Developer API 文件上传与批次路由无法满足该协议。Vertex 实机验收需要启用 Vertex AI 批预测的隔离项目、支持图片批处理的模型和区域、用于输入及输出的隔离存储桶，以及具备任务操作和对象读写删除权限的凭据。

`openrust-ai` 的 `VertexBatchJobs` 已提供 Vertex 任务创建、查询、取消和删除。调用方传入已鉴权的请求以及 Cloud Storage 输入和输出路径。Windows HTTP 回环验证 Bearer 凭据、请求路径、JSONL 配置和跨项目任务名拒绝。日志为 `vertex-image-batch-jobs.log`。网关装配、Cloud Storage 对象操作和实机验收仍待完成。

`VertexBatchObjects` 已提供 Cloud Storage JSONL 上传、流式下载和删除，限制在配置的存储桶和对象前缀内。Windows HTTP 回环验证上传的世代条件和原始字节、下载、删除和重复删除，并拒绝前缀外对象。Vertex 任务与对象测试共两项通过，日志为 `vertex-image-batch-objects.log`。网关装配及实机验收仍待完成。

- [Cloud Storage 对象上传](https://docs.cloud.google.com/storage/docs/json_api/v1/objects/insert) · [对象下载](https://docs.cloud.google.com/storage/docs/json_api/v1/objects/get) · [对象删除](https://docs.cloud.google.com/storage/docs/json_api/v1/objects/delete)

`VertexBatchObjects::list` 已支持按任务目录分页发现结果文件。Windows HTTP 回环验证分页标记编码，并拒绝供应商响应中来自同一存储桶其他任务目录的对象。日志为 `vertex-image-batch-object-list.log`。[Cloud Storage 对象列表](https://docs.cloud.google.com/storage/docs/json_api/v1/objects/list)

AI Manager 可解析 `driver: vertex` 的具名连接，从环境变量读取 Bearer 凭据并绑定项目、区域和存储前缀。Windows HTTP 回环通过应用内的具名连接上传 JSONL、创建任务并查询状态，核对输入对象、输出目录及两种服务收到的凭据。Vertex 两项测试通过，日志为 `vertex-image-batch-named-submit.log`。网关路由待验收。

Vertex 已接入网关图片批次生命周期。公开模型显式启用图片批次，提交指定 `provider: vertex`，网关保存创建 Key、上游任务名与具名连接范围。Windows SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 回环验证目录、上传、提交、幂等重放、列表、跨 Key 拒绝、取消和终态记录删除。SQLite 另通过 Gemini HTTP 回归。日志为 `gateway-vertex-batch*.log`。

Vertex 提交以 `instanceConfig.keyField` 关联结果。网关从已绑定批次的 Cloud Storage 输出目录发现 JSONL，核对行数并复用图片结果解析和用量归集。Windows 三库回环验证按原始任务项读取 PNG 字节。日志为 `gateway-vertex-batch-results*.log`。

Vertex 批次现可将结果导出为 ZIP 并清理输出 JSONL。清理按创建 Key 和任务目录授权，成功批次仍有结果文件且尚未结算时先归集用量。Windows 三库回环验证 ZIP 内图片字节、跨 Key 拒绝、结果文件删除、重复清理及清理后拒绝导出。日志为 `gateway-vertex-batch-cleanup*.log`。

Vertex 具名连接可用 `credential_identity` 绑定稳定服务身份。变更同一身份的 Bearer 令牌后，重新装配的应用仍可查询、导出和清理此前以该身份创建的批次。Windows 三库同时验证更换身份标识后无法读取原批次。未配置该字段的批次继续绑定创建时的令牌摘要。日志为 `gateway-vertex-batch-rotation*.log`。

图片批次响应从网关用量账本读取 `settled_at`。Windows 三库验证活动批次返回空值，读完供应商结果并归集用量后返回实际结算时间，重复清理保留该时间。日志为 `gateway-image-batch-settlement-view*.log`。金额字段待补齐。

图片批次从账本读取 `hold_amount`、`actual_cost` 和 `currency`。`actual_cost` 对应调用方实际应收，金额沿用账本十进制字符串。Windows 三库曾按 Token 费率核对终态应收 `0.000004 USD`，并验证提交时应收为空及未启用预算时预占为空。日志为 `gateway-image-batch-billing-view*.log`。

`estimated_cost` 按展开后每个请求预期生成一张图计算，使用提交时的应收费率快照和分组倍率，金额沿用十进制字符串。缺少单图应收费率时返回空值。SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 验证 Vertex 两张图估算 `0.08 USD`、预占 `0.16 USD`、一张图结算 `0.04 USD`，并核对重新装配和幂等重放保留估算。Gemini Developer API 夹具验证未配置费率时返回空值。PostgreSQL 两个 Vertex 用例各用独立数据库夹具复跑通过。同库运行两用例时，第二套迁移会在创建用量作用域索引时失败。日志为 `target/tmp/moderation-win-02f9871d9/g11-estimate-*.log`。 [固定公开金额字段](https://github.com/Wei-Shaw/sub2api/blob/0f6671457132425d1b84f3d80536b53e02942424/backend/internal/service/batch_image_public.go)

图片批次可配置 `batch_image` 作为每图费率，按对应方向费率中声明的 `batch_image_max_outputs` 和展开后的请求数计算预算预占。供应商单个候选可能返回多张图片。超过声明上限时沿用预算超额处理。Windows SQLite、PostgreSQL、MySQL 的 Vertex 样例验证两项请求预占 0.16 USD、竞争提交返回 429、应用重建后一个成功项实扣 0.04 USD、失败项释放差额以及重复读取只结算一次。日志为 `gateway-image-batch-budget*.log`。Gemini 两个测试通过，另一个进程夹具由父测试单独运行并通过。 [Google Cloud 图片输出规格](https://docs.cloud.google.com/gemini-enterprise-agent-platform/models/gemini/3-1-flash-image)

Vertex 的 PostgreSQL 验收在同一个数据库中为提交和取消用例分别建立 schema，应用重新装配时继续使用该用例的 schema。两个用例同批并行通过，SQLite 和 MySQL 也各通过两项。日志为 `target/tmp/moderation-win-02f9871d9/g11-vertex-schema-*.log`。

G12 的 Vertex Cloud Storage JSONL 回环复验覆盖任务项列表。第一页返回成功项的 MIME 类型和张数，第二页返回独立失败项和公开错误码，失败状态筛选返回同一项。其他 Key 在发起上游读取前收到 404。Windows SQLite、PostgreSQL 18.7 与 MySQL 8.4.13 各通过两个 Vertex 用例。日志为 `target/tmp/moderation-win-02f9871d9/g12-vertex-items-*.log`。供应商实机仍需有 Vertex 批量预测及对应 Cloud Storage 权限的测试项目。

同一 Vertex 部分成功样例启用账户预算后，Windows 三库验证下游结算后仍保留 0.08 USD 的上游预占，等待失败项成本证据。日志为 `gateway-image-batch-account-hold*.log`。

OpenAI 兼容图片生成与编辑端点使用返回的图片数量计量，可配置双方的每图费率 `image`。异步工作进程复用同一计价路径。Windows 三库的异步生成回环各完成一项测试，核对一张图片的 0.02 USD 上游成本和 0.04 USD 下游应收，重复运行和恢复已保存结果后仍各只有一条入账。异步编辑在三库核对 JSON 和 Multipart 的结果计费以及重复运行。当前编辑样例中，供应商成功产图但交付因 URL 来源被拒绝的请求也入账，需继续核对下游应收。日志为 `gateway-async-image-charges*.log` 和 `gateway-async-image-edit-charges*.log`。

Windows 三库核对异步生成的硬预算时点。任务刚排队时分组预占为零，独立工作进程出站后，等待响应期间可查到 0.04 USD 的分组预占和 0.02 USD 的账户预占。此前完成的任务在两侧仅入账一次。日志为 `gateway-async-image-worker-budget*.log`。排队阶段预占待接入。

Windows 三库核对异步编辑用完 0.12 USD 分组预算后，下一项已排队任务由工作进程在出站前拒绝，任务返回 `budget_exceeded`，原有费用记录数量保持不变。日志为 `gateway-async-image-edit-budget*.log`。

异步图片在私有文件写入成功后，将结果检查点与用量、应收和预算结算写入同一事务。来源拒绝等交付失败保留已确认的上游产图成本，下游应收为零。Windows SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 验证三笔上游成本各为 0.02 USD、两笔成功应收各为 0.04 USD、一笔交付失败零应收，以及追加两张图时超预算拒绝。生成进程中断回归同时通过，PostgreSQL 和 MySQL 复验检查点提交后的进程终止与结果恢复。日志为 `target/tmp/moderation-win-02f9871d9/b06-image-delivery-*.log`。

Windows 三库复验异步编辑的 32 MiB 上游响应上限。夹具返回有效图片但正文超限时，任务失败，文件入口返回 404，已确认的产图成本为 0.02 USD，下游应收为零。日志为 `target/tmp/moderation-win-02f9871d9/b06-image-size-*.log`。

异步工作进程将图片任务 ID 去掉 `imgtask_` 前缀后得到的 ULID 用作账本请求 ID。Windows 三库终止已出站的工作进程并恢复任务后，通过 `ai:gateway:usage:list --request-id=<ULID>` 查到原尝试。分组和账户执行预算恢复均释放零笔，保留 0.04 USD 下游与 0.02 USD 上游预占等待证据。日志为 `gateway-async-image-worker-interruption*.log`。

Vertex 取消可能发生在部分请求完成之后，供应商会返回并计费已完成的工作。网关用终态计数和结果行核对用量。计数或结果尚未确认时保留预占并保护待结算记录和结果。Windows SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 回环验证两项任务取消时完成一张图片，结果延迟期间下游保留 0.16 USD 预占且删除记录返回 409，结果可读后下游应收 0.04 USD、上游成本入账 0.02 USD，返还剩余预占并保持重复取消幂等。日志为 `gateway-image-batch-cancel*.log`。实机取消和正式账单仍需隔离 Vertex 项目、批处理模型、存储桶权限及可核对账单。 [Google Cloud 批次取消计费](https://docs.cloud.google.com/gemini-enterprise-agent-platform/models/capabilities/batch-inference?hl=en)

### 通用视频任务固定基线

固定实现为 xAI 视频开放生成、编辑、延长、查询和内容读取。生成兼容入口 `POST /videos` 归一为供应商的 `/v1/videos/generations`。编辑与延长各自使用原生提交路径，三类任务均从同一 `GET /v1/videos/{request_id}` 查询状态。下游同时有通用路径和带操作名的状态与内容路径，并按网关配置开放无版本别名。

xAI 的完成响应提供托管视频 URL，网关内容入口将网关任务 ID 与创建 Key、模型及原连接绑定，校验状态后再取二进制。G13 的供应商实机需具有生成、编辑和延长权限的 xAI 测试项目与支持对应操作的模型。

- [固定路由](https://github.com/Wei-Shaw/sub2api/blob/0f6671457132425d1b84f3d80536b53e02942424/backend/internal/server/routes/gateway.go) · [xAI 视频 REST 契约](https://docs.x.ai/developers/rest-api-reference/inference/videos)

AI SDK 的具名 xAI 连接已提供视频生成、编辑、延长和状态查询。Windows HTTP 回环验证三条提交路径、统一查询路径、凭据、请求 ID 和非法 ID 拒绝。日志为 `xai-video-native.log`。

公开模型通过 `xai_video_tasks` 启用视频任务。网关将生成、编辑和延长映射到原生提交路径，并按创建 Key、公开模型、操作和上游连接保存任务。Windows SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 验证公开模型重写、网关任务 ID、状态查询、跨 Key 拒绝、操作不匹配和无版本别名。日志为 `gateway-xai-video-tasks*.log`。

在 `ai_gateway.video_task_result_origins` 配置可信 HTTPS 来源后，完成状态返回网关内容路径，下载支持 MP4 和 WebM，单个响应上限 128 MiB。Windows 三库使用回环任务上游和媒体 HTTP 客户端桩验证通用与操作专属下载入口、无版本入口、跨 Key 拒绝、拒绝未配置来源、签名保留、无 Authorization 头及实际返回字节。日志为 `gateway-xai-video-content*.log`。SQLite 图片编辑回归通过，日志为 `gateway-xai-video-image-regression.log`。

提交登记一次出站用量，状态查询或下载首次读到终态时结算。Windows SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 核对终态、任务归属、返回时长、供应商 USD ticks 和重复读取只保留一行。日志为 `gateway-xai-video-usage*.log`。SQLite 后台 Responses 三项回归通过，过期对账用例首轮回环超时后单测重跑通过，日志为 `gateway-xai-video-background-*.log`。

新任务在保存上游 ID 的同一事务登记后台轮询。`ai:gateway:videos:recover --limit=50` 从原上游连接读取已到期轮询的任务，使用数据库条件更新抢占，仍未完成的任务可在 60 秒后再查。Windows 三库验证无客户端查询时由命令完成结算、重复执行不再派发及后续状态和下载仍沿用原归属，日志为 `gateway-xai-video-recovery*.log`。此前登记的旧任务继续由状态或下载入口归集。

下游费率 `ai_gateway.billing.downstream.<model>.video_per_second` 按交付视频的总时长计应收。上游已配置 USD 币种时使用响应报告的 USD ticks 记成本。Windows 三库使用回环样例核对生成、编辑和延长的单条账本，验证 4 秒应收 0.3 USD 和供应商报告的成本 0.05 USD，日志为 `gateway-xai-video-rates*.log`。

分组预算按生成 15 秒、编辑 9 秒和延长后交付 25 秒预占。上游账户 USD 预算按 `ai_gateway.billing.upstream.<provider>.<model>.video_max_cost` 预占每次调用的成本上限。终态用量进入现有预算结算。Windows 三库验证四次提交完成后分别拒绝超出分组预算和账户预算的请求，账本仍为四行，日志为 `gateway-xai-video-budget*.log`。生成、编辑和延长的供应商实机仍待验收。

Windows 三库对四个视频任务逐次核对预算。创建后分组分别预占 1.125、0.675、1.875 和 1.125 USD，账户每次预占 0.1 USD。终态查询或后台恢复结算后两侧预占均归零，重复查询及下载后累计仍为 1.2 USD 应收和 0.2 USD 上游成本。日志为 `gateway-xai-video-budget-release*.log`。

- [固定 Vertex 批次实现](https://github.com/Wei-Shaw/sub2api/blob/0f6671457132425d1b84f3d80536b53e02942424/backend/internal/service/batch_image_provider_vertex.go) · [Google Cloud Storage 批推理契约](https://docs.cloud.google.com/gemini-enterprise-agent-platform/models/capabilities/batch-inference/new-job-from-cloud-storage) · [批预测任务 REST 资源](https://docs.cloud.google.com/gemini-enterprise-agent-platform/reference/rest/v1/projects.locations.batchPredictionJobs)

### Seedance／方舟视频任务

上游具名 `openai-compatible` 连接与网关公开模型均通过 `ark_video_tasks` 启用。创建、查询和删除支持 `/api/v3`、`/v3`、`/v1` 前缀。配置 `unversioned_paths` 后也支持无版本入口。网关按创建 Key、公开模型和原上游连接保存任务。查询返回网关任务 ID 和公开模型，任务状态和已授权的结果地址沿用供应商契约。样片引用使用同一 Key 与连接持有的网关 ID。客户端通过网关查询状态，提交时拒绝自带回调地址。

启用分组或账户货币预算时，使用对应币种的下游或上游价表 `video_max_cost` 预占单任务费用上限。下游上限随分组倍率调整。运营方应按模型允许的请求范围配置上限。终态按输出 Token 结算应收，确认排队取消时释放预占，上游成本待核销时保留账户预占。当前输出 Token 配额仍会拒绝方舟视频创建。

Windows SQLite、PostgreSQL 18.7、MySQL 8.4.13 回环验证四种前缀、上游 Bearer 凭据、公开模型重写、操作权限、跨 Key 查询与删除拒绝、样片引用隔离、删除后查询取消状态。日志为 `gateway-ark-videos*.log`。SQLite 复跑 xAI 路由通过，日志为 `gateway-ark-xai-regression.log`。真实方舟项目和权限见 E07。

- [方舟创建任务](https://docs.volcengine.com/docs/ark/create-video-generation-task-api) · [查询任务](https://docs.volcengine.com/docs/ark/get-video-generation-task-api) · [取消或删除任务](https://docs.volcengine.com/docs/ark/cancel-or-delete-video-generation-tasks-api)

### Responses 原生上游 WebSocket

公开模型设置 `responses_websocket` 后，前台 WebSocket 回合使用原生 OpenAI Responses 连接派发，并沿用网关账务准入。已读完整终态的上游连接可在同一通道、Key、模型和目标范围内复用。流中断或下游断开时丢弃本轮连接，下一次请求重新建连。后台响应继续使用 HTTP。

Windows x64 的 SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 回环验收覆盖四次请求和两次握手。连续两次完成后上游断开，原尝试记录 `incomplete_stream`。第四次请求重新握手并完成，账本共登记三次完成及一次中断。HTTP 和 Chat 桥接回归、两个 AI 包库级严格 Clippy 通过。日志文件名匹配 `gateway-native-websocket*.log`。原生续接、取消及供应商实机留待后续验收。

同通道命中原上游连接的最新响应时，续轮发送 `previous_response_id` 和本轮新增输入。连接已丢失时，网关可使用当前会话内的检查点重建受支持的文本或客户端函数历史。Windows 三库回环样例核对第二轮的单项增量及第四轮重连后的五项完整输入，原中断尝试保持独立。15 项网关回归及严格 Clippy 通过，日志文件名匹配 `gateway-websocket-continuation*.log`。

- [OpenAI WebSocket 续接协议](https://developers.openai.com/api/docs/guides/websocket-mode#how-continuation-works)

前台客户端在收到 `response.created` 后关闭 WebSocket，网关结束该次转发并释放上游连接。账本登记 `cancelled`，输出计数和上游成本保留未知，应收为零。Responses WebSocket 入口拒绝未定义的 `response.cancel` 帧，后台响应沿用 HTTP 取消端点。Windows SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 均验收，日志匹配 `gateway-websocket-client-close*.log`。实际供应商的取消状态及计费待实机核对。

- [Responses WebSocket 事件](https://developers.openai.com/api/reference/resources/responses/websocket-events)
- [后台 Responses 取消端点](https://developers.openai.com/api/reference/resources/responses/methods/cancel)

### Responses WebSocket 预热

启用原生上游 WebSocket 的前台公开模型接受 `generate: false`。预热返回的标识可在同通道续接，网关按实际报告的用量登记原 Key 和模型。未启用原生上游的路由在出站前拒绝预热。失败后丢弃上游连接。

Windows 上 SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 回环验证预热的实际出站参数、空输出终态、四个输入及零个输出 Token、同通道续接、未启用路由拒绝及失败后的下一轮重连。SQLite 串行执行 15 项回归通过，首次并行运行有四项后台 HTTP 夹具等待上游连接超时。两包严格 Clippy 通过，日志文件名匹配 `gateway-websocket-warmup*.log`。供应商实机及账单待验。

- [OpenAI WebSocket 预热协议](https://developers.openai.com/api/docs/guides/websocket-mode)

### Responses 文件搜索集合授权

原生 OpenAI Responses 复用公开模型的 `file_search_collections` 授权。网关同时检查当前 Key 的模型权限及请求中的每个集合 ID，再选择支持原生文件搜索的上游。不同集合可以授权给不同模型别名，即使这些别名使用同一上游连接。

Windows 回环 HTTP 验证同连接下两套模型授权。只有实际获准的集合出站，混合已授权及未授权集合、引用其他模型的集合及越权访问该模型均在出站前拒绝。样例验证 OpenAI 原生工具参数和 `file_search_call` 回传，复验 xAI 集合及沙箱校验、计数和 Chat 桥接。供应商实机需要含隔离集合的 OpenAI 测试项目及相应凭证。日志文件名匹配 `gateway-openai-file-search-*.log`。

- [OpenAI Responses 文件搜索请求](https://developers.openai.com/api/reference/resources/responses/methods/create)

### Responses 已签名输入条目引用

创建 Responses 续轮时，顶层 `input` 接受从该父响应的 `input_items` 取得的已签名 `item_reference`，请求同时携带父响应的 `previous_response_id`。网关按原响应、下游 Key、模型和上游连接验证签名，再向原生 Responses 转发供应商标识。无类型且携带原始 ID 的引用请求在准入时拒绝。

原生 Responses 的输入准入同时拒绝外部 MCP 审批与调用条目，以及带容器引用的代码解释器和 Shell 历史。Windows HTTP 回归验证这些条目返回 `unsupported_state`，已授权的文件搜索集合可继续使用。SQLite、PostgreSQL 和 MySQL 验收环境各通过两项，日志为 `gateway-responses-shared-resources*.log`。这些用例验证请求准入及上游转发边界。

- [OpenAI Responses 输入条目契约](https://developers.openai.com/api/reference/resources/responses/methods/create)

Windows x64 上的 SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 回环 HTTP 验证授权续轮、缺少父响应、原始及篡改标识与跨 Key 拒绝。SQLite 另外复验计数和 Chat 桥接，库级严格 Clippy 通过。日志文件名匹配 `gateway-responses-item-reference-*.log`。供应商实机及其他共享资源的准入仍待核对。

- [OpenAI Responses 创建契约](https://developers.openai.com/api/reference/resources/responses/methods/create)

### Responses 后台流式提交与续读

启用持久状态和用量存储的原生 OpenAI 模型支持后台 SSE 创建及 `GET /v1/responses/{response_id}?stream=true&starting_after=…`。网关在公开 `response.created` 前登记上游资源，续读绑定原 Key、上游账号和用量尝试。业务事件沿用上游序号，游标过滤跳过已读事件，保活事件独立转发。已登记的流中断后继续保留待结算状态，原生终态复用 JSON 路径的事务结算。旧响应标识仍可用于 JSON 读取，只有流式创建的后台响应可续读。 [OpenAI 后台流式指南](https://developers.openai.com/api/docs/guides/background#streaming-a-background-response)

Windows x64 MSVC、Rust 1.95.0。SQLite 的 `--test http --test chat_responses` 共 11 项通过。PostgreSQL 18.7 和 MySQL 8.4.13 在各自独立数据库重复执行新增 SSE 用例和原 JSON 结算用例，四项均通过。回环上游从创建流断开后，续读透传游标、跳过重复事件，响应 ID 保持一致，重复终态只保留一条用量记录。跨 Key、无效游标和 JSON 创建后要求续读均被拒绝。两个 AI 包库级严格 Clippy 与三语站点构建通过。日志位于 `target/tmp/moderation-win-02f9871d9/`，文件名匹配 `gateway-background-stream-*-verified.log`、`gateway-*-background_response*-verified.log` 和 `gateway-stream-docs.log`。无人查询及到期恢复、生产上游与完成时间窗费率仍待验。

同一 Windows 三库矩阵补验了跨进程续读。测试先在一个进程创建后台流并退出，再分别启动两个新进程续读和重读终态。各进程共享数据库、应用加密密钥和上游连接配置。续读保留原 ID，跳过已读事件，仍只结算一条 14／2 Token 的用量记录。日志为同目录的 `gateway-background-stream-process.log` 和 `gateway-*-background_response*-process.log`。

### Responses 后台执行与终态结算

在启用用量持久化的原生 OpenAI 模型上，`responses_state` 允许 JSON 请求传入 `background: true`。使用同一网关 Key 查询 `GET /v1/responses/{response_id}` 或通过 `POST /v1/responses/{response_id}/cancel` 取消。响应标识将原用量尝试和上游归属一起加密保存。网关在返回标识前登记上游资源，保留创建时的请求 ID、费用快照及预算预占。出站后不换账号重试。删除前需通过查询或取消观察终态。

固定 Sub2API 的根路径和 Codex 路由通过 POST 子路径转发覆盖取消请求。Windows SQLite、PostgreSQL 18.7、MySQL 8.4.13 验证 OpenRust 两个别名均拒绝跨 Key 取消，创建者由两个入口请求取消已完成的任务时，网关保留一个已结算的用量记录。日志为 `gateway-responses-cancel-http.log` 与 `gateway-responses-cancel-codex-*.log`。路由清单和 HTTP 检查验证无版本开关，读取、删除和输入条目由 `/v1` 提供，日志为 `gateway-responses-cancel-alias.log`。

`queued` 和 `in_progress` 保持待结算。并发观察终态时，原用量尝试只更新一次，费用及预算在同一事务结算。取消、失败和不完整响应按既有内部失败规则记录已知上游成本，无下游应收。缺失的用量不会当作零；费用和预算按既有未知证据规则处理。网关查询、取消和删除不另记生成尝试。

SQLite、PostgreSQL 18.7 与 MySQL 8.4.13 实测路由缓存、异步提交、重启后双进程并发查询、即时终态、待结算时拒绝删除、终态后删除、重复取消、跨 Key 和凭证变化拒绝。查询阶段更换费率配置后仍按创建快照结算 14／2 Token，上游成本 0.00018 USD、下游应收 0.00036 USD。仍在运行时保留预算和配额预占，终态后释放未使用部分。Artisan 用量和计费查询、16 项 Rust 回归、两个 AI 包库级严格 Clippy 和三语文档通过。后台流式案例见上一节。完成时间窗的供应商费率、无人查询时的恢复与生产上游仍待验收。

Windows x64 MSVC、Rust 1.95.0 使用隔离源码 `02f9871d9` 和本批 HTTP 回归。通过构建守卫执行 `cargo test --locked -p openrust-ai-gateway --test http --test chat_responses`，10 项通过。新增 SQLite 用例经原生 OpenAI 连接访问回环 HTTP，核对创建和三次状态读取共用一条用量记录、跨 Key 拒绝、外部 ID 重写，以及重复终态后保持 14／2 Token。日志为 `target/tmp/moderation-win-02f9871d9/gateway-responses-windows-retry.log`。

- [OpenAI 后台执行指南](https://developers.openai.com/api/docs/guides/background)
- [OpenAI Responses 取消契约](https://developers.openai.com/api/reference/resources/responses/methods/cancel)
- [固定 Sub2API Responses 路由](https://github.com/Wei-Shaw/sub2api/blob/0f6671457132425d1b84f3d80536b53e02942424/backend/internal/server/routes/gateway.go#L241)

### Responses 无人查询时的恢复

`ai:gateway:responses:recover --limit=50` 按到期时间扫描新增的后台响应。创建时保存原上游连接指纹。命令只有匹配到原模型、连接及凭据时才查询，并使用原费用快照结算。每条查询前原子推迟下次查询时间 60 秒，单次上游查询最长 20 秒。上游返回 404 时继续保留轮询及预占。早期记录缺少连接指纹，仍可由原响应标识查询。

Windows x64、Rust 1.95.0，SQLite 的 HTTP 和 Responses 回归 12 项通过。PostgreSQL 和 MySQL 各通过新增命令回归。夹具先模拟上游返回 404，再返回终态，验证首次查询保留预结算记录，后续只结算一次。网关库级严格 Clippy 通过。日志位于 `target/tmp/moderation-win-02f9871d9/`。

上游检索明确返回 410 时，恢复命令报告 `expired`，客户端 GET 返回 `response_gone`。网关以 `background_expired` 关闭原尝试，保留未知用量、输出配额和成本预占，释放下游应收预占。匹配的供应商账单可用于独立核销账号成本。SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 回环 HTTP 与 Artisan 用例覆盖先 404 后 410、重复执行、下游应收预占从 0.15 USD 释放，以及导入并重复核销 0.07 USD 成本。日志文件名为 `gateway-background-expiry-*.log`。仅返回 404 的生产上游仍需确认可区分的过期信号及实际账单。

- [RFC 9110 的 410 响应语义](https://www.rfc-editor.org/rfc/rfc9110.html#name-410-gone)

Windows 三库补验过期后的账单归属。DeepSeek 报表使用同一上游请求 ID 仍标记为 `unmatched`，核销失败并保留 OpenAI 账户预占 0.15 USD。正确的 OpenAI 报表重复核销后只记成本 0.07 USD。日志为 `gateway-background-expiry-invoice-ownership*.log`。

### 账期净额

Windows SQLite、PostgreSQL 18.7 与 MySQL 8.4.13 补验 UTC 两天合并窗口及期末秒归属。两个单日窗口合并后，同一费用的基数仍为 2 EUR，计入两笔调账后净应收为 2.25 EUR，另有 0.07 USD 净成本和一笔待定成本。结束秒的 0.4 EUR 调账完整归入下一窗口。日志为 `target/tmp/moderation-win-02f9871d9/b09-period-window-*.log`。

`ai:gateway:billing:period <start> <end>` 接收 UTC Unix 秒，包含起始秒且排除结束秒。基础费用按尝试完成时刻归集，调账按登记时刻归集，分别返回币种与费用方向对应的原额、增项、减项、净额和金额待定笔数。供应商报表和预算核销记录保留在各自账本。Windows 三库验收跨午夜调整、期初与期末边界、同一费用的多次调账、负净额、未知费用和分币种结果。日志为 `gateway-billing-period*.log`。本入口输出原币种金额，汇率折算未接入。

Windows 三库使用合成报表验证 Artisan 先登记第 2 页，独立命令读取断点后补齐第 1 页并生成完整报告。重复页去重，同一版本内容变化被拒绝。更正金额作为新版本导入，旧报告仍可按原 ID 查阅。日志为 `gateway-billing-paginated-correction*.log`。供应商 API 拉取和定时执行继续见 B10。

`ai:gateway:billing:pull-openai <day> <project> <provider> --actor=<actor>` 使用 `OPENAI_ADMIN_API_KEY` 读取已结束的 UTC 日。项目 ID 过滤供应商账单，`provider` 指定该项目对应的网关连接。金额按原币种以十二位小数精度归集。命令在收到该日全部分页后提交一份报表。确认该日数据完整时使用 `--complete`，更正时递增 `--revision`。每页通过数据库条件更新保存下一游标和累计金额。Windows 三库通过 HTTP 夹具验证第二页失败时无部分入账，重试使用原游标，导入后清除断点。同一版本重复导入保持幂等。日志为 `gateway-openai-cost-checkpoint*.log`。组织成本聚合报表按日核对。正式读取待验。 [OpenAI 组织用量接口](https://developers.openai.com/api/reference/resources/admin/subresources/organization/subresources/usage)

将日期参数设为 `yesterday` 可在应用的 Artisan 调度器登记日任务，命令按执行时刻选择上一 UTC 日。Windows 三库通过 `schedule:run` 和 HTTP 夹具验证窗口与报表登记。日志为 `gateway-openai-cost-schedule*.log`。

供应商拒绝已保存的游标，或已下载的内容在导入前需要重新获取时，使用相同日期、项目、连接、版本和完整性选项，加 `--restart` 从首页重拉。普通重试继续使用已保存的游标或已下载内容。只有显式传入 `--complete` 才会把报表标记为完整。Windows 三库验收游标失效、同版本导入冲突后的重拉和去重，以及调度默认登记未确认完整的报表。日志为 `gateway-openai-cost-restart*.log` 和 `b10-openai-cost-import-restart-release*.log`。

### Responses 后台完成时间窗

原生 OpenAI Responses 接收默认流式 `soonest` 与非流式 `2h`、`8h`。延时档的出站请求指定 Standard。续轮优先级标识按下游 Key、公开模型和上游连接派生。两侧费用分别从 `completion_windows` 选档并保存快照，后台恢复读取原档位和价格。缺档时该侧金额待核对，硬预算按未知费用配置处理。

Windows x64 MSVC 的 SQLite HTTP 回归通过 12 项，PostgreSQL 18.7 和 MySQL 8.4.13 各通过两项延时档测试。回环上游核对实际出站参数和有效组合。测试费率下，14 输入及 2 输出 Token 的 `2h` 样例预占 0.15 USD，首次 404 保留待结算，后续终态入账 0.09 USD 并释放剩余预占。`8h` 样例入账 0.036 USD。缺档请求被硬预算拦在出站前。三语站点构建通过。生产上游报价和实账仍待验。日志位于 `target/tmp/moderation-win-02f9871d9/`，文件名匹配 `gateway-background-window-*.log` 与 `gateway-window-*.log`。

- [OpenAI 后台时间窗](https://developers.openai.com/api/docs/guides/background#choose-a-completion-window)

### xAI 自定义音色

固定 Sub2API 基线在版本化前缀和可选无版本路径分别公开列表、上传、读取、更新、音频下载及删除。OpenRust 沿用已有 xAI 连接、语音合成别名和协议 HTTP 管道，兼用大文件转录的分段上传与私有暂存。Laravel AI 的合成契约沿用原有 SDK 源码，旧版 OpenRust 未找到音色管理实现。

网关按获准别名选出 xAI 连接，将调用方和目标账号指纹绑定到网关发放的八位小写字母数字 ID，数据库只保存该 ID、归属、分页位置和原生资源引用。管理请求和合成检查同一个绑定，拒绝跨 Key、跨账号或原生 ID 绕行。创建前登记请求，成功核验上游响应后才公开引用；出站结果不明时不自动跨账号重试，未确认记录不出现在列表。列表按当前 Key 与有效路由分页，实时读取上游元数据。音频下载在客户端取消时释放上游流。音色管理未生成语音合成用量；使用该音色合成时仍走已有字符费用链路。

SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 通过真实本地 HTTP 和 Artisan 验收，使用隔离 xAI 协议夹具覆盖迁移、路由缓存、六个操作、分页、二进制上传、下载首块与取消、请求鉴权、租户及账号隔离、凭证更换和重启恢复。核对数据库只保存引用、TTS 仍归集用量、上游权限拒绝和不明确的创建结果。已复跑 SDK 音频、网关 HTTP 及回退测试共 13 项、两个 AI 包严格库级 Clippy，以及小文件合成与 500 MB 分块转录 HTTP 回归。另在 SQLite 验证发布标签复制迁移。三语文档构建和音色章节锚点核对通过。正式 Enterprise 权限、地区和真实账号验收在 E09。

- [Sub2API 固定版音色路由](https://github.com/Wei-Shaw/sub2api/blob/0f6671457132425d1b84f3d80536b53e02942424/backend/internal/server/routes/gateway.go#L317)
- [xAI 自定义音色 API 契约](https://docs.x.ai/developers/model-capabilities/audio/custom-voices)

### xAI 大文件语音转录

`POST /v1/stt` 及其可选无版本别名显式启用路由字节流。按 xAI 公布的 500 MB 限制校验单文件，另限定 multipart 总量为 500 MB 加 256 KiB。框架在全局中间件前确认获准路由，保留默认路由的 8 MiB 上限、常规表单处理及方法覆写。网关先校验 Key，再用受限缓冲分块写入应用私有存储中的匿名临时文件。完整解析、授权和校验后通过同一文件句柄向上游发送。失败、取消及结束均通过文件句柄关闭释放暂存。文件内容不进数据库和日志，转录仍按上游报告的时长记账。

独立 HTTP 和 Artisan 验证路由缓存、声明长度和 HTTP 分块上传、上传中断未出站、超限 413、过长未解析区段、字节哈希和结算。SQLite 分块实测 500 MB 成功并拒绝超过单文件限制的样本，观察进程 RSS 比上传前高 448 KiB。PostgreSQL 18.7 与 MySQL 8.4.13 复验 10／12 MiB 文件、断流、用量和计费。另用 SQLite 复验 SDK 直连、SDK 经网关和外部 HTTP 的原有小文件链路。18 项框架和网关回归、网关严格 Clippy 及三语站点测试通过。框架完整 HTTP 测试的异常响应断言 `explicit_exception_policy_overrides_json_preference_after_middleware_replacement` 在改动前的 `9e2d4cb71` 复现，框架严格 Clippy 另有四处既有 lint。真实 xAI 账号留在 E09。

- [xAI 语音转录文件上限](https://docs.x.ai/developers/model-capabilities/audio/speech-to-text#limits)

## GW-04 xAI 转录时长计量、计费与对账

将上游转录响应的秒数按协议的三位小数转换为整数 `audio_duration_ms`。已验证的时长在成功响应前与尝试、价格快照及费用一并结算。零毫秒保持为零，字段缺失或响应无效的尝试保留未知。Artisan 以及当前 Key 的累计、按日和按模型汇总均可读取已确认时长。历史记录不回填。

上游成本与下游应收分别配置 `audio_per_hour`，有任意 `redact` 字段时只加一次 `audio_redaction_per_hour`。按配置币种和分组倍率计算，金额最后执行半偶舍入。缺费率的方向留待核对，失败尝试不形成下游应收。无法在出站前确认时长上限时，拒绝未知费用的硬预算仍阻断转录。供应商汇总账单用 `speech_to_text` 分类，Token 汇总单独比较。逐尝试正式成本证据仍可按上游请求 ID 导入。

本地模拟的 1.234 秒按 3.6 USD／小时计为 0.001234 USD，脱敏时配置同额附加费，成本为 0.002468 USD。下游费率 7.2 USD／小时乘分组倍率 1.25，应收 0.003085 USD。初次导入确认本地 0.00617 USD 和两次待补证尝试，追加 0.003 USD 与明确零的上游账单证据后，转录汇总匹配 0.00917 USD，Token 汇总无待定项。SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 已通过独立 HTTP 与 Artisan，复验用量隔离、零值、缺费率、失败后上游成本补证、迁移发布与重跑保留历史行。12 项网关回归、严格 Clippy 和三语文档站点通过。真实 xAI 价格、账号及正式账单仍待联调。

- [xAI 转录时长及脱敏收费说明](https://docs.x.ai/developers/model-capabilities/audio/speech-to-text)

## GW-03 Gemini 完整生成请求计数

`:countTokens` 同时支持直接 `contents` 及 `generateContentRequest` 完整请求形状。接受协议字段的两种拼写，验证内层公开模型与路径一致，转发前用真实模型重写内层资源名。完整请求复用生成入口的 Key、模型和原上游账号绑定，可计数内联内容、系统指令、客户端函数和获准的缓存。共享连接拒绝上游文件 ID 及文件搜索资源。计数结果校验非负总数及可选缓存子集，计数尝试与生成用量分别记录。

SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 使用独立 Artisan SDK 直连、SDK 经网关和外部 HTTP 验证平面及完整请求、两种字段拼写、工具定义原样转发、模型替换、跨 Key 和凭证变更拒绝、删除后拒绝、绑定目标 503 后不回退、无效计数 502 及未出站的非法请求。合成上游返回 3008 个总 Token 和 3000 个缓存 Token，网关账本登记计数尝试及资源关联，生成 Token 和应收账目不变。随后执行一次缓存生成，对账结果匹配模拟供应商生成费用 0.309 USD，待结算生成尝试为 0。14 项网关回归、19 项 SDK 回归、两包严格 Clippy 和三语站点校验通过。正式 Gemini 账号待实测。

- [Google Gemini v1beta CountTokens 协议](https://github.com/googleapis/googleapis/blob/master/google/ai/generativelanguage/v1beta/generative_service.proto#L1196)

## GW-03／GW-04 Gemini 网关显式上下文缓存

公开模型显式启用 `gemini_cached_contents` 后，网关先登记本地资源，再用获准的 Gemini 连接创建缓存。数据库保存归属、公开模型、上游范围及资源映射。未确认创建保留登记，外部列表和读取只返回已绑定资源。硬预算要求拒绝未知费用时，网关在出站前拦截创建和有效期更新。普通及流式生成在发送前校验当前 Key、公开模型、端点授权及原连接凭证。只在该连接内改写缓存名称，失败后不向备用账号提交同一请求。

SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 经真实 HTTP、独立 Artisan SDK 和本地 Gemini 协议服务验证迁移发布与回滚、迁移缺失时无上游请求、两个账号同名资源、分页、两种过期时间更新、跨 Key／模型阻断、凭证轮换失效、SDK 经网关创建、上游过期后的读取与删除、原账号出错不回退、普通／SSE 生成引用。各成功生成确认 3005 输入、3000 缓存输入和 2 输出 Token，模拟费率下成本为 0.309 USD、应收为 1.518 USD。缓存创建与持有费用见下文。

- [Gemini 缓存 REST 参考](https://aistudio.google.com/api-reference/caching) · [Gemini 显式缓存 SDK](README.md#gemini-显式上下文缓存-sdk)

### Gemini 缓存生命周期费用证据

创建、有效期修改和删除在出站前独立登记。通过 `resource_id` 关联缓存和生成请求，在 SQLite、PostgreSQL、MySQL 上回读上游请求 ID、实际缓存 Token 和上游时间字段。创建和续期的上游成本保留待证据状态，删除操作和生命周期下游应收为零。普通与流式生成按原价格快照和缓存命中数量独立核算。用于生成请求的 Token 账单汇总排除生命周期行。

三库经真实 HTTP、独立 Artisan 和合成供应商账单验证部分账单不立即确认、完整修订按上游请求 ID 确认创建 0.07 USD 与续期 0.02 USD、重复导入无重复确认。生成记录对照值 0.618 USD 保持独立，单独的存储 SKU 汇总 0.31 USD 保留为未映射类别。SQLite 同步复验原两轮三次尝试的 0.23 USD 成本和 0.25 USD 应收，以及更正与冲突证据。存储 SKU 本地估算见下文，正式 Gemini 账单尚待验证。

- [Google Cloud 按 SKU 核对 Gemini 用量费用](https://aistudio.google.com/docs/billing#evaluate-spend)

### Gemini 缓存存储 SKU 汇总对照

`gemini_context_cache_storage` 使用独立汇总结果。根据创建、更新时间和有效期等上游证据，把每个缓存的存续区间裁剪到报告账期，以生命周期操作的上游费率快照累加 Token 秒，再按每百万 Token 小时汇总舍入。报告保留供应商金额、局部估算及证据缺口。只有全部相关资源证据齐全时才计算估算差额。续期切换费率缺少时间、存储价格缺失、旧资源缺少生命周期账目和未结束的账期均保持待确认。估算金额不写进单次请求的成本或生成汇总。

SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 通过真实 HTTP 与独立 Artisan 导入合成账单。3000 个缓存 Token 在账期内按 4.5 USD 费率累计 300 秒，按 9 USD 费率累计 900 秒，估算总额为 0.007875 USD。报表金额 0.008 USD 时差额为 0.000125 USD。验证期外过期资源排除、部分和未结束账期、历史已保存报告复读、无费率及缺时间待确认、删除确认时间跨秒时保留待确认、旧资源缺证据，以及重复导入。实账和供应商资源级费用仍待核实。

- [Gemini API 的缓存读入和存储费率单位](https://aistudio.google.com/docs/pricing)

## GW-03 Gemini JSON 数组与 SSE

`streamGenerateContent` 使用 Google 的 `alt` 协商，缺省或 `json` 逐项返回 JSON 数组，`sse` 返回 SSE。复用原生 Gemini SSE 上游、模型授权、用量观察和结算。输出保留候选、函数调用及思考签名，将模型版本改为公开名。多候选流按索引确认全部结束或收到提示词拦截，待最终用量持久化后交付带终值的响应。缺少终态、传输中断或格式错误时按协商格式交付脱敏错误。

SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 经独立 HTTP、Artisan 和本地 Gemini 协议服务核对首段早于上游结束、UTF-8 跨数据块、`alt=json`、`alt=sse`、`$alt`、分组拒绝、截断、取消、伪终帧、错误响应及私有上游标识隔离。另一个 Artisan 进程在第一候选结束后读到未结算记录，并在最终响应块到达时即能从账本读到结算结果。每个成功样本报告 8 输入、3 候选输出、2 推理 Token，模拟单价下成本 0.018 USD、应收 0.036 USD。18 项网关回归、严格 Clippy 与三语文档通过。固定 DSH 0.2.3-alpha.2 的 Gemini SSE 实际调用通过，同步复验 Chat Completions、Responses 和 Anthropic Messages。正式 Gemini 账户仍待实测。

- [Google API 系统参数](https://cloud.google.com/apis/docs/system-parameters) · [Gemini 流式生成与候选](https://ai.google.dev/api/generate-content#method:-models.streamgeneratecontent) · [固定 Sub2API Gemini 路由](https://github.com/Wei-Shaw/sub2api/blob/0f6671457132425d1b84f3d80536b53e02942424/backend/internal/handler/gemini_v1beta_handler.go)

Gemini 原生连接通过 Google 生成入口保留函数调用 ID、思考签名、结构化 Schema 和推理用量。Windows x64 的 G03 回环验收覆盖带签名的 SSE 工具调用以及结构化续步。只发布该原生连接时，Chat Completions、Responses 和 Messages 的普通与 SSE 生成请求均在出站前返回对应协议的 400。跨协议计数使用独立的适配器。见 [G03](todo.md#gw-03-网关协议与资源)及 [Gemini 跨协议输入计数](#gemini-跨协议输入计数)。

## GW-03 Gemini 原生向量网关

配置模型的 `embedContent` 和 `batchEmbedContents` 后，`/v1beta/models` 仅向获准 Key 显示当前模型支持的动作。正文可省略模型，或与路径中的公开别名一致。网关替换单条和批量项的模型为真实上游资源名，保持向量结构及 Token 用量。Gemini 同协议入口拒绝共享凭证的 `fileData` 与缓存资源，函数参数中同名的普通应用字段仍可转发。

独立 Artisan 通过 SDK 和网关完成 Gemini 批量向量，真实 HTTP 核对单条、批量、维度、实际模型重写、鉴权、其他分组、空批次、别名冲突及资源隔离。SQLite 账本记录三个向量请求并保留上游报告的 Token。覆盖的是同步原生动作，异步批次与跨协议转换另行验收。

- [Gemini 原生向量接口](https://ai.google.dev/api/embeddings)

## GW-03 Bedrock 向量兼容入口

显式发布端点 `embeddings` 的 Bedrock 模型可通过 `POST /v1/embeddings` 调用。Cohere Embed 文本批次对应一次 AWS `InvokeModel`。Titan V2 每条输入对应一次 AWS 调用，网关以同一逻辑请求归集，按输入顺序返回索引和向量。支持浮点数组和小端 float32 的 Base64 表示，并由授权规则决定下游可见的公开名。Token 数组、非法维数和超出协议上限的批次在预占和出站前拒绝。

账本记录上游模型 ID、`model/{modelId}/invoke` 和 AWS 回报的请求 ID。用量来自 Titan 正文或 Cohere 响应头。缺少用量时响应省略 `usage`，账本保持未知。AWS 响应未报告实际模型时，账本保留选路目标，回报模型字段为空。

本地 AWS 协议服务覆盖 SDK 直连、独立 Artisan 经网关、外部真实 HTTP 三条链路。验证别名、目录授权、Key 隔离、出站前拒绝、浮点数组和 Base64、已知与未知用量、403 请求证据。SQLite 中单条样例的五条网关尝试都有协议服务回报的请求 ID，SDK 直连和前置拒绝不产生网关记录。Titan V2 批量验收见下节。正式 AWS 账户仍待验收。

- [OpenAI Embeddings 请求和返回](https://developers.openai.com/api/reference/python/resources/embeddings/methods/create) · [AWS 向量模型和维度](https://docs.aws.amazon.com/bedrock/latest/userguide/knowledge-base-supported.html) · [AWS InvokeModel](https://docs.aws.amazon.com/bedrock/latest/APIReference/API_runtime_InvokeModel.html)

## GW-04 向量输入计费与预算

`/v1/embeddings`、Gemini `embedContent` 和 `batchEmbedContents` 沿用现有费率快照、出站记录及预算事务。用量完整的向量尝试只按输入 Token 计价。明确零用量按零结算，缺用量保留待核对。配置预算时，预占上限按整次上游请求的 `input_token_limit` 和费率确定，无需为输出 Token 预留金额。无法得出上界时沿用拒绝或监测策略。

通过独立 HTTP、Artisan 和 SQLite 核对本地协议样例。按模拟费率，Bedrock Cohere 13 Token 结算成本 0.013 USD、应收 0.026 USD，Titan 7 Token 为 0.007 和 0.014 USD，Gemini 单条 9 Token 为 0.0045 和 0.0135 USD，批量 18 Token 为 0.009 和 0.027 USD。未知用量保留金额与预占待核对。缺上界时拒绝且未出站。并发时分组先预占 0.04 USD，再拒绝第二笔。首笔完成后扣减 0.026 USD，释放 0.014 USD，账号成本按独立费率结算。

13 项网关回归、SDK 与网关严格 Clippy、三语站点通过。另用独立 HTTP 和 Artisan 复验文本生成的分组与账号双重预占、跨币种选路、拒绝回滚、未知费用及资金恢复。

- [OpenAI Embeddings 用量字段](https://developers.openai.com/api/reference/python/resources/embeddings/methods/create) · [AWS Titan V2 输入上限与尺寸](https://docs.aws.amazon.com/bedrock/latest/userguide/titan-embedding-models.html)

Titan V2 批量在同一事务登记各条尝试与整批预占。每条调用保存 AWS 请求 ID 和用量证据，整批成功时原子结算所有应收。某条失败时停止后续调用，已确认用量的成功条目结算上游成本，所有条目的下游应收为零。尚未出站的条目释放预占，已出站的未知成本保持待核对。

SQLite 与本地 AWS 协议服务验证三条调用链、两条向量顺序和合计 18 Token、逐条金额 0.014 与 0.022 USD、部分失败保留 0.009 USD 成本且应收为零。校验第三条保持未出站，三条余额不足时整笔登记回滚。并发样例先预占整批 0.08 USD，拒绝另一笔后按实际应收扣减 0.018 USD。13 项网关回归、文本预算复验、两包严格 Clippy 和三语文档检查通过。

新登记的批次在尝试行保留批次待结算标记。强制停止网关后，用独立 Artisan 从分组和账号并发恢复同一批次。事务先认领整批，再核对最近出站时间，按原费率快照结算。SQLite、PostgreSQL 18.7 与 MySQL 8.4.13 的两次并发恢复均分别处理 3 条和 0 条。已确认条目结算 0.009 USD，上游结果未知条目保留 0.02 USD，未出站条目释放预占，整批释放 0.12 USD 下游预占且应收为零。重复执行均返回零。PostgreSQL 与 MySQL 使用仓库验收入口创建独立容器，并复验 SDK 直连、经网关 SDK、外部 HTTP、批量顺序、部分失败、并发预算和 Gemini 向量计费。旧版中断时未登记批次标记的历史记录仍沿用原对账流程。正式 AWS 账户仍待验收。

## GW-04 最终流用量先入账

启用持久化用量时，网关先合并同一次上游尝试已收到的计数，再持久化完成结果，最后向下游交付最终帧。普通响应、转换流与原生流共用该结算顺序。原生 Responses 完成或截断帧、Messages 的 `message_stop`、Chat 的末尾用量块及 Gemini 的终态和最终总量触发即时结算。流结束后会继续处理缺失终值的记录。持久化失败时交付协议错误，保留待完成记录；同一尝试只能更新一次既有结算记录。

独立 HTTP 网关通过本地 TCP 分别读取四种协议的最终帧，上游仍保持连接。独立 Artisan 立即读到已结算用量。杀掉并重启网关后 SQLite 与原生 PostgreSQL 18.7 的记录一致。SQLite 隔离故障样本在首帧后使账本不可用，网关返回协议错误。包测试、严格 Clippy 与三语文档验收通过。用量证据状态、晚到补录和冲突对账另行验收。

- [OpenAI Chat 流用量](https://developers.openai.com/api/reference/resources/chat/subresources/completions/streaming-events) · [OpenAI Responses 流式事件](https://developers.openai.com/api/reference/resources/responses/streaming-events) · [Anthropic Messages 流](https://platform.claude.com/docs/en/build-with-claude/streaming)

## GW-04 出站用量证据状态

尝试记录在网络调用前保存出站标记。该标记表示网关开始发送流程，上游是否收到或处理由后续证据确认。Artisan 用 `usage_state` 区分未出站、未知、部分、最终和旧记录，明确零值保留。响应头的上游请求 ID 和响应体报告的模型在有可信字段时写入；外部请求的同名字段不作为供应商证据。流式新计数在转发前保存，进程异常退出后保留最近逐字段合并的部分用量。最终结果仍在同一尝试内只结算一次。

独立 SQLite 与 PostgreSQL 18.7 上使用真实 HTTP 和 Artisan，检查出站记录、四协议的终值、零值、没有计数的完成响应、上游 ID 与报告模型、终帧前退出并重启，以及迁移保留的历史计数。SQLite 故障注入在出站标记失败时验证上游无请求。包测试、严格 Clippy 与三语文档通过。晚到或冲突证据的追加、价格快照和货币结算仍待验收。

## GW-04 文本成本与下游应收

启用 `billing` 及持久化用量后，文本尝试在出站前保存独立的成本和应收费率快照，包含价格版本、币种和每百万 Token 费率。已确认的用量拆分成互斥计价项，以定点十进制计算并在每笔最终金额处按 12 位小数半偶舍入。单笔尝试的用量完成、分类收费及原有输出 Token 配额共用事务。失败回退没有下游应收，可能产生的上游成本等待证据。价格缺失、报告模型不一致或用量不完整时保留待核对。Artisan `ai:gateway:usage:list --billing` 查询原始费率和金额，两类金额独立交付。

SQLite 和 PostgreSQL 18.7 的实际 HTTP 和 Artisan 验收费用拆项、人民币和美元的独立账目、微小金额半偶舍入、明确零、缺价、缺计数、模型变更、重复终帧及重启换价。SQLite 故障样本验证计费更新失败时同一用量结算回滚。两次成功回合和一次失败回退场景目前确认成本 0.20、应收 0.25，失败尝试金额待供应商账单补证。包测试、严格 Clippy 和三语文档通过。资金余额、硬预算、晚到调整及账单对账仍待验收。

- [固定 Sub2API 用量计费事务](https://github.com/Wei-Shaw/sub2api/blob/0f6671457132425d1b84f3d80536b53e02942424/backend/internal/repository/usage_billing_repo.go) · [固定 Laravel TextUsage](https://github.com/laravel/ai/blob/1d269f2359aa166aaf10b212151bf556dd86a02e/src/Responses/Data/TextUsage.php)

## GW-04 xAI 原生用量

网关用实际出站连接的 SDK 用量适配器归一化 xAI 输出及推理计数。原生 Responses 的下游 JSON 与 SSE 保留上游用量字段。账本统一以包含推理的输出总量结算，独立推理费率按现有机制从总输出中扣出对应子项。

通过 SQLite、本地 xAI 协议服务、真实 HTTP 及独立 Artisan 验证普通响应和 SSE。上游分别报告输出 3 加推理 4、输出 7 含推理 4，均报告输入 10、缓存读取 2、总量 17。两笔账本均记录输出 7、推理 4，按样例费率各结算成本 0.000053 USD、应收 0.000065 USD。上游响应费用见下节。真实账单对账和 xAI 官方账户仍待验收。

## GW-04 xAI 回报实际费用

原生 xAI Responses 的最终费用在用量结算事务中写入成本记录。整型 ticks 按 10¹⁰ ticks 每美元转换，`usage:list --billing` 保留 `reported_cost_usd`、本地费率估算和下游应收。USD 上游账号预算优先使用回报费用。账单证据沿用已有匹配和冲突规则，金额不一致时保留原回报并标记 `conflicting_evidence`。已有账本应用可空列迁移。

SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 通过独立 HTTP、Artisan 和本地协议模拟核对 31357 ticks 的精确成本 0.0000031357 USD、明确零、无终帧费用、重复终帧不重新结算。失败终帧回报按上游成本记入 USD 预算，下游应收保持不计费。导入一致账单确认实际费用，导入有差额的修订保留相互冲突的证据。21 项 SDK 回归、SDK 与网关严格 Clippy、三语文档站点通过。本批费用证据来自模拟，xAI 官方账户及正式账单仍待联调。

- [xAI 逐请求费用与 ticks](https://docs.x.ai/developers/cost-tracking)

## GW-04 逐请求供应商账单证据

`ai:gateway:billing:import` 接收带来源、账单 ID、版本、UTC 窗口和操作者的逐请求账单。按具名连接、实际出站窗口和上游请求 ID 精确匹配。源账单与明细追加保存，同版本同内容幂等，不同内容冲突。部分账单、未匹配项、歧义和币种不符保留证据。每个来源采用最新完整版本的同一请求金额，彼此冲突的完整来源保留待核对状态。`usage:list --billing` 保留配置价格结算值，通过 `actual` 提供可确认的供应商成本。

独立 HTTP 生成两次成功回合及一次失败回退，再由 Artisan 导入失败尝试的 0.03 成本。SQLite 与 PostgreSQL 18.7 均复算成本 0.23、下游应收 0.25，并验证同请求 ID 跨连接隔离、并发重复导入、部分账单、币种不符、旧版重送、更正及来源冲突。包测试、严格 Clippy 与三语文档通过。此样例从两个独立 HTTP 请求发出。单次 SDK 调用的组合验收见下节。汇总报表与资金预算见后续各节，追加调整仍待实现。

## GW-04 SDK 调用与模型回合关联

网关转发后提供 `x-should-retry: false`，SDK 收到该响应头时停止自动短重试。对于转发返回的 HTTP 错误，`Retry-After` 继续向调用方提供等待时间。Windows SDK 测试验证带此标记的 503 只出站一次。网关五项回归通过，覆盖工具请求在收到带等待时间的 429 时保留两个响应头及原回退边界。日志为 `sdk-retry-disposition.log` 和 `gateway-retry-disposition.log`。 [OpenAI SDK 的重试响应头](https://github.com/openai/openai-python/blob/main/src/openai/_base_client.py)

Windows 使用真实 HTTP 内核运行网关，让 SDK 经网关调用两个均返回 503 的连接，备用连接同时返回 `Retry-After: 0`。调用返回错误，日志记录同一请求的两次尝试，分别归属主账号和备用账号。网关回退测试共六项通过，日志为 `gateway-sdk-retry-e2e.log`。

Windows SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 复验两种 SDK 调用。第一笔在主备均返回 503 后结束，第二笔在主连接失败后由备用连接完成。账本按请求 ID 找到每笔一主一备的两次尝试。三次失败均为零应收，备用成功一笔应收 0.000016 USD。SQLite 完整回退套件六项通过，另外两库各通过定向用例。日志为 `target/tmp/moderation-win-02f9871d9/b03-sdk-ledger-*.log`。

在具名 SDK 连接上启用 `forward_usage_context`。网关按通过鉴权的 Key 范围保存 SDK 调用 ID 和回合编号。每个回合有独立的网关请求 ID，每次出站有独立的尝试 ID。调用 ID 仅用于查询与归集，回退沿用同一回合的网关请求 ID。

SQLite、PostgreSQL 18.7 与 MySQL 8.4.13 均以实际 Artisan 缓冲调用与 HTTP 流完成两回合工具调用，并核对 ID、两种 Key 隔离、默认关闭、异常头忽略及成本 0.20、应收 0.25。两包测试及严格 Clippy 通过。

同一 SDK 调用的组合样例也在 SQLite 与 PostgreSQL 18.7 上通过。首轮由真实 Artisan 驱动，执行一次客户端工具。应用用 SDK 步骤中间件将工具结果作为第二轮独立文本输入，去除上游工具历史和声明。两个真实网关请求共三次出站，第二轮收到 503 后切换连接与模型。Artisan 按第二轮失败尝试的上游请求 ID 补录 0.03，按单次 SDK 调用核对成本 0.23、应收 0.25 和全部尝试归属。所用合成上游经 HTTP 返回。原有工具历史和已开始串流的重放限制继续适用。

现行代码和迁移在 SQLite、PostgreSQL 18.7 与 MySQL 8.4.13 重跑两回合三次出站样例，迟到证据入账后仍为成本 0.23 USD、应收 0.25 USD。

### xAI 原生 Responses 三条链路

在独立 Artisan、真实 HTTP 和本地 xAI 协议服务之间验证三条链路。SDK 直连完成两轮且不产生网关记录。外部 HTTP 客户端使用公开别名完成原生 Responses。另一个具名 SDK 连接用 `driver: "xai"`、下游 Key、`store: false` 及 `forward_usage_context` 经网关调用同一公开模型。普通与 SSE 均混用三种供应商工具声明和一个本地工具。第二轮发送原始加密推理、集合搜索条目和原工具调用 ID。供应商侧未收到 SDK 关联头。

SQLite、PostgreSQL 18.7 与 MySQL 8.4.13 中，每次 SDK 调用有两个回合、两个网关请求 ID 与两个尝试 ID，同一关联范围。每组成功样例实际成本 0.20 USD、下游应收 0.25 USD。第二轮带工具历史收到 503 时，备用连接未收到调用。失败回合报告的 0.03 USD 连同首轮 0.12 USD 归入成本，只有首轮形成 0.15 USD 应收。三语站点检查通过。证据来自本地协议模拟，xAI 官方账户和 DSH 图形客户端的此项组合联调仍待验收。

## GW-04 用量与计费同页读取

`ai:gateway:usage:list --billing` 先限定用量页，在同一条数据库查询中读取用量、结算和完整账单证据。证据关联不会增加用量条数或改变游标。SQLite 与 PostgreSQL 18.7 实测 HTTP 请求暂停、结算与多个 Artisan 进程并发读取，分别确认未结算和已结算记录各自一致。逐条游标、空页、重复及更正证据、金额和事务回滚回归通过，网关包测试和严格 Clippy 通过。后续使用同一夹具在 MySQL 8.4.13 补跑通过。SQL Server 尚待发布矩阵验证。

## GW-04 分组应收货币预算

同组 Key 在共用数据库按币种和 UTC 日合并预占。配置上游模型已验证的可计费输入上限，网关对生成请求应用输出 Token 限制，按费率分项的最大值向上取整，先预占再出站。用量尝试、费率、输出配额与应收预算使用同一事务。已知终值按实际应收释放差额，缺少终值的预占保留。超过声明上界的实际应收继续保存在账本，本账期停止新增调用。支持可限额的 Responses、Chat Completions 和 Messages，以及按输入预占的向量请求。其他能力按分组策略拒绝或放入监测模式。通过 `ai:gateway:budget:show` 读取当前窗口的余额。

SQLite、PostgreSQL 18.7 与 MySQL 8.4.13 实测两个网关进程在同组跨 Key 竞争。确认余额不足时无上游请求，验证输出限制、隔离分组、正常结算、失败尝试释放、回退再预占、未知策略、上界被突破后停线及进程重启时保持预占。两包测试、严格 Clippy 和三语文档通过。此批控制下游应收，运维恢复和账号成本预算见后续批次。

## GW-04 恢复未出站预占

`ai:gateway:budget:recover <group>` 在数据库用与出站标记互斥的更新条件关闭超时未出站记录，并在同一事务将原快照标记为不计费、释放应收预占及同次预留的输出 Token。可按记录年龄和条数执行，重试及并发恢复只释放一次。已有出站标记的费用继续保留供对账。

SQLite、PostgreSQL 18.7 与 MySQL 8.4.13 在隔离库预置未出站记录，经 Artisan 验证回滚、分批、双进程重复恢复、费用快照保留和输出配额释放。HTTP 进程在真正向合成上游送出请求后被终止，重启后恢复指令保留该笔预占。本轮两包测试、严格 Clippy 和三语文档通过。


## GW-04 Sub2API Key 计费元数据

`GET /v1/sub2api/billing` 沿用固定 [Sub2API Key 计费处理器](https://github.com/Wei-Shaw/sub2api/blob/0f6671457132425d1b84f3d80536b53e02942424/backend/internal/handler/gateway_key_billing.go) 的对象标识、版本、当前倍率字段、UTC 观察时间和无缓存响应。仅已启用计费且通过鉴权的分组 Key 可查询。首批沿用公开模型费率及默认倍率 1，分组费率倍率见下节。高峰倍率关闭。重复或逗号分隔的 `include` 可请求该 Key 的分组名称，分组说明为空。此入口的回传范围限于计费元数据。

SQLite、PostgreSQL 18.7 与 MySQL 8.4.13 实测静态 Key、Bearer 与 `x-api-key`、无凭证和无分组的拒绝、同一查询无法指定其他分组。实际 Artisan 签发、轮换和撤销托管 Key 后分别验证 HTTP 行为。停用计费时已认证请求返回 404，验证该端点未触发上游。两包测试、严格 Clippy 和三语文档通过。用户级和高峰倍率属于后续计费策略。

## GW-04 分组费率倍率

`groups.<group>.rate_multiplier` 按十进制解析，作用于下游应收及其预占上界。费用快照保存倍率，并在最终金额按半偶规则舍入。兼容计费元数据同步返回实际分组倍率，默认值为 1。

SQLite、PostgreSQL 18.7 与 MySQL 8.4.13 实测 0.5 倍率预占 0.075、结算 0.00625、上游成本保持 0.01。精度样例验证先乘倍率再舍入。重启后应用新倍率 0.25 与新版本费率，既有账目仍可读回原始金额和快照。独立 HTTP 和 Artisan、两包测试、严格 Clippy 与三语文档通过。

## GW-04 上游账号每日成本预算

`accounts.<connection>.budget` 使用上游币种，在该连接的公开模型和下游分组间共享。账号成本与分组应收可在同一事务预占。若账号预算不足，网关可在出站前选择另一个获准连接。退回或切换时按各次出站分别结算，未知供应商成本继续挂账。余额与未出站恢复命令支持 `--account`，同笔未出站尝试的双重预占可一起恢复。

SQLite、PostgreSQL 18.7 与 MySQL 8.4.13 实测两个进程跨分组共享上游限额、拒绝回滚另一层预占、切换独立 CNY 账号、USD 应收、异常成本保留和双重恢复。通过插入上一 UTC 账期的账本记录验证余额按窗口隔离。两包测试、严格 Clippy 和三语文档通过。已出站的未知费用按后续账务调整流程核对。

## GW-04 供应商汇总账单与差额查看

`ai:gateway:billing:import` 可导入 `totals`。网关按具名连接、币种和账期比较 Token 费用，查询在一个数据库语句内合并估算与已确认逐请求证据。部分账单、冲突、缺失价格和未知分类保留现有记录和差异状态。汇总差额不分摊到尝试。每个修订版本保存当时快照，重送原内容可读回相同结果。`billing:report` 可按账单 ID 回看汇总差额、逐请求证据及操作者。

SQLite、PostgreSQL 18.7 与 MySQL 8.4.13 实际 HTTP 生成用量，Artisan 导入部分与完整账单、并发重复及修订。核对正负差额、未映射分类、USD 与 CNY 分开、逐请求成本晚到和冲突、历史快照及运维回读。两包测试、严格 Clippy 和三语文档通过。分批页暂存见下节，追加贷项及关联预算的结算调整列为后续项。

## GW-04 DeepSeek 正式用量与小时账单

2026-11-27 14:50（Asia/Shanghai），独立 `anthropic` 连接通过 DeepSeek 官方 `/anthropic/v1` 调用 `deepseek-flash`。真实网关 `/v1/messages`、路由缓存、SQLite、Artisan 用量与计费查询通过。工具验证按第一次返回的工具 ID 回传结果，第二轮收到预期文本。SSE 以最终 `message_delta.usage` 计量并收到 `message_stop`。Messages 输入字段只包含缓存未命中，缓存读另计，四笔缓存写均为 0。

| 调用 | 未命中输入 | 命中输入 | 输出 | 上游费率计算（CNY） | 本地测试应收（CNY） |
| --- | ---: | ---: | ---: | ---: | ---: |
| 普通 JSON | 494 | 0 | 1 | 0.000996 | 0.001494 |
| SSE | 238 | 256 | 1 | 0.00049424 | 0.0007516 |
| 工具调用 | 297 | 0 | 35 | 0.000874 | 0.001311 |
| 工具结果回传 | 218 | 128 | 16 | 0.00056912 | 0.0008588 |
| 合计 | 1247 | 384 | 53 | 0.00293336 | 0.0044154 |

DeepSeek 开放平台正式导出的 14:00–15:00（UTC+8）报表给出 4 次、1,684 Token，缓存未命中／命中／输出与 API 和网关逐列一致，实际付费钱包成本为 0.00293336 CNY。按报表列出的高峰费率复算，缓存未命中输入、缓存命中输入、输出每百万 Token 分别为 2、0.04、8 CNY。使用定点十进制逐次复算，成本差额为 0。下游应收来自验收连接中单独设定的测试费率，未向真实下游扣收。

平台导出按小时汇总，未包含可匹配的请求 ID。账期内导入版本 1 为 `partial_report`。15:00 后重新从平台导出同一账期，账单与用量未变化。版本 2 经 `billing:import` 及 `billing:report` 返回 `matched`，差额 0，已计算 4 笔、待确认 0 笔。两版均重复导入并核对报告 ID 不变，逐笔供应商费用证据表保持无记录。三语文档构建通过。空闲／高峰自动切换、节假日费率及正式报表调度仍待 B10 和计费矩阵核对。

- [DeepSeek Messages 的流式与用量](https://api-docs.deepseek.com/guides/anthropic_api/)
- [DeepSeek 人民币定价与时段](https://api-docs.deepseek.com/zh-cn/quick_start/pricing/)
- [DeepSeek 开放平台用量导出](https://platform.deepseek.com/usage)

## GW-04 分页账单导入与恢复

账单文件可携带 `page.number` 和 `page.total`。各页独立保存原数据、操作者和导入时间，版本的来源、账期、完整性声明及总页数一致。通过同一份账单版本的事务锁协调并发。合并前的分批账单可查看已收到的页号，账目仍等到全部分页持久化和校验后统一发布。已完成版本支持同页及整份账单的幂等重送。

SQLite、PostgreSQL 18.7 与 MySQL 8.4.13 实测乱序、缺页、进程重启、同页冲突、页数冲突、跨页重复、并发补最后一页和已组装的部分账单。真实 HTTP 生成三次上游尝试，导入账单后二次核对成本 0.23 与应收 0.25。两包测试、严格 Clippy 和三语文档通过。

## GW-05 Sub2API 专用计费入口移除

按更新后的 E07 计划移除旧专用计费路径、响应协议和对象标识。保留历史联调记录。实际 `route:list` 在启用网关和计费时确认旧路径已移除，真实 HTTP 验证持有有效或无效 Key 访问均为 404。`/v1/usage` 与 `/v1/models` 按原有 Key 鉴权和模型授权正常工作，其他外部协议路径继续注册。应用计量、费用、分组倍率、账单及预算能力沿用现有配置和 Artisan。

## GW-04 追加借项与贷项

`ai:gateway:billing:adjust` 以原尝试、费用方向和凭据编号去重。追加记录包括金额、币种、原因、操作者与可选完整报表 ID。保留原费率快照、结算金额和供应商证据。`usage:list --billing` 同一页读取借项、贷项及净额。汇总账单按导入时的净额形成独立快照。原费用待确认时净额也保留待确认。

SQLite、PostgreSQL 18.7 与 MySQL 8.4.13 实测 HTTP 入账后经 Artisan 重复与并发导入，验证同凭据冲突、币种错配、缺原尝试和缺关联账单的事务回滚。上游实际成本 0.03 追加 0.01 贷项后净额为 0.02。下游应收 0.15 追加 0.05 贷项和 0.02 借项后净额为 0.12。验证导入备份连接未受影响、汇总快照与重启后回读。两包测试、严格 Clippy 和三语文档通过。已出站的预算预占与晚到费用的结算调整见下节。

## GW-04 晚到费用结算与资金释放

`ai:gateway:budget:reconcile` 按尝试与费用方向核对当前证据和追加调整，留存操作者、凭据编号及预算变更。确认的净额应用到原预算窗口。同一凭据只生效一次，更正用独立凭据记录。费用超出声明的原上界时，保持原预算贡献并停止该账期新增准入，费用实值继续对账。已出站且未结束的上游流若先收到完整费用证明，可先结算成本，实际终帧仍持久化用量及费率计算值。

SQLite、PostgreSQL 18.7 与 MySQL 8.4.13 实测晚到账单将 0.12 预占降为 0.03 已扣，后续更正为 0.02，分别验证并发凭据重送、注入数据库故障后的事务回滚、证据冲突、下游贷项及供应商证明与流式终值竞态。两包测试、严格 Clippy 和三语文档通过。

## Responses WebSocket 实时转向审计

G04 的本地后台流式提交、游标续读、独立进程恢复和结算已有三库证据。此处核对 G07 的前台活动响应。官方事件参考规定，转向帧以当前连接内的父响应 ID 定位通道，帧字段仅含 type、previous_response_id 和 input。accepted 表示已排队，后继 response.created 才确认应用。父响应可正常完成或以 steered 原因进入 incomplete。等客户端工具结果或审批时，pending 提供所需输入，后续显式 response.create 继续引用同一父响应。 [官方事件参考](https://developers.openai.com/api/reference/resources/responses/websocket-events) [官方转向指南](https://developers.openai.com/api/docs/guides/steering)

当前 Turn 解析只接收 response.create。run 经 relay_request 为每个显式创建执行鉴权、路由和账务，在读到终态后回收活动通道。Upstream::send 在首个 completed 或 incomplete 帧后将 Socket 放回空闲池，因此无法接收同一轮的 pending 或自动后继。实施时需让同一活动通道继续持有二者之间的连接，父响应和后继各自拥有独立终态。父响应 ID 由当前 Key、连接和通道的状态解析，保持现有上游路由归属。向上游发送 steer 前锁定后继预算和尝试，在 created 时绑定后继 ID。等待工具或审批期间维持关联，显式创建应消费同一个后继尝试。拒绝、未生成后继、断开和重复终态分别核对预占释放或已发送的未知成本。

验收需复用 WebSocket 回环夹具，覆盖 accepted 后自动后继、父响应正常完成及 steered 两条路径、pending 后提交工具结果或审批、跨连接或通道拒绝、重复终态及客户端断开。SQLite、PostgreSQL 与 MySQL 各核对父轮和后继的预算、尝试与结算。此批完成协议和源码核对，G07 的实现、回环和实机验收仍开放。

G04 后台流式续读补验以 `fafd55a25` 为基线。Windows x64 和 Rust 1.95.0 上，SQLite、PostgreSQL 18.7、MySQL 8.4.13 均通过实际 HTTP 夹具。新增用例核对百分号编码后的重复游标、超过 u64 的游标以及关闭流式时仍提交游标，三种请求均返回 400。同一用例继续验证正常断流续读与终态只结算一次。日志为 `target/tmp/moderation-win-02f9871d9/gateway-g04-query-validation*.log`。

G04 在 Windows x64 和 Rust 1.95.0 上复用游标边界批次的回环制品，SQLite、PostgreSQL 18.7、MySQL 8.4.13 各通过无人查询时恢复结算及过期保留上游成本两项。每项服务库使用独立夹具。回环 404 的恢复流程与明确 410 的预占释放和账单核销均沿用原用例。生产上游的过期行为和正式账单仍待授权环境验收。日志为 target/tmp/moderation-win-02f9871d9/gateway-g04-recovery-*.log。

G05 与 G06 在 Windows x64、Rust 1.95.0 上复用 G04 游标批次的固定制品。SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 各通过原生 Responses WebSocket 回环用例。夹具核对同通道连接复用、断线后重连、原生父响应 ID 和完整输入重建、预热失败后的连接处置、客户端关闭时未知上游用量及零应收。日志为 target/tmp/moderation-win-02f9871d9/gateway-g05-g06-websocket-*.log。供应商原生 WebSocket 项目和账单仍待实机验收。

G04 后台流式续读在校验终态事件及完成标识改写后才结算，原始上游响应仍用于用量解析。回环 HTTP 夹具验证终态事件的两个响应标识不一致时返回流错误，原尝试保持待结算。后续独立进程收到有效终态后完成结算，重复续读仍只有一条尝试。Windows x64、Rust 1.95.0 在 SQLite、PostgreSQL 18.7、MySQL 8.4.13 各通过 1 项。日志位于 target/tmp/moderation-win-02f9871d9/gateway-g04-terminal-validation*.log。

G04 后台 JSON 创建、查询及取消在输出保护后才结算，保留原始上游数据供用量解析。回环 HTTP 夹具验证无法封装的压缩输出返回 502，原尝试保持待结算，有效终态到达后仍可正常结算。Windows x64、Rust 1.95.0 在 SQLite 通过四项后台响应测试，隔离 PostgreSQL 18.7 和 MySQL 8.4.13 各通过一项 JSON 专项。日志位于 target/tmp/moderation-win-02f9871d9/gateway-g04-json-settlement*.log。

G04 的回环 HTTP 回归在终态结算前分别调用查询和取消入口，确认两者收到无法封装的压缩输出时都返回 502，数据库仍只有一条待结算尝试。后续有效终态仍可完成原尝试。Windows x64、Rust 1.95.0 在 SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 各通过一项。日志位于 target/tmp/moderation-win-02f9871d9/gateway-g04-cancel-validation-*.log。

G04 的后台恢复命令在 404 后收到 HTTP 200 但响应对象类型错误时，报告 unavailable，保留待结算尝试。随后收到有效终态，仅结算一次，下一轮无待处理项。Windows x64 与 Rust 1.95.0 在 SQLite 通过 4 项后台响应回归，在 PostgreSQL 18.7、MySQL 8.4.13 各通过 1 项恢复专项。日志位于 target/tmp/moderation-win-02f9871d9/gateway-g04-recovery-invalid-json-*.log。

G04 的后台 JSON 创建在登记上游资源前检查响应对象类型。回环 HTTP 夹具返回有效 ID 和错误对象类型时，修复前留下 1 条待恢复尝试，修复后返回 502、记录 invalid_upstream_response，且资源 ID 为空。Windows x64 与 Rust 1.95.0 在 SQLite 通过 4 项后台响应回归，在 PostgreSQL 18.7、MySQL 8.4.13 各通过 1 项专项。日志位于 target/tmp/moderation-win-02f9871d9/gateway-g04-invalid-create-*.log。

原生 Responses WebSocket 在收到 response.created 后记录当前上游响应 ID。回环夹具随后发送属于另一响应的终态，网关关闭该上游连接、报告中断并丢弃错误终态携带的用量。下一轮建立新连接。Windows x64 与 Rust 1.95.0 在 SQLite、PostgreSQL 18.7、MySQL 8.4.13 各通过 1 项回归。日志位于 target/tmp/moderation-win-02f9871d9/gateway-websocket-terminal-id-*.log。G07 仍需接入转向帧及后继响应生命周期。

G07 的下游入口已按官方事件参考校验转向帧字段和用户消息结构，从连接中已发布的活动响应 ID 推导通道。Windows x64 与 Rust 1.95.0 在 SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 各通过 1 项回环验收，覆盖禁止提交 stream_id、拒绝非用户消息、拒绝未知父响应及识别同连接的活动父响应。同连接的有效转向当前仍返回 unsupported_event，后续接入上游发送、独立预算及后继生命周期。日志位于 target/tmp/moderation-win-02f9871d9/gateway-g07-steer-validation-*.log。

原生 Responses WebSocket 的上游连接在终态通过网关校验并结算后才进入空闲池。回环夹具发送归属匹配但包含无法封装的压缩输出的终态，网关返回错误、关闭上游，下一轮建立新连接。正常终态后的连接复用继续通过。Windows x64 与 Rust 1.95.0 在 SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 各通过 1 项。日志位于 target/tmp/moderation-win-02f9871d9/gateway-websocket-reuse-protection-*.log。

G07 已接入单次文本转向的自动后继。显式 store=false、无工具且启用持久用量的原生通道，在发帧前按原模型和账号登记后继用量尝试，复用限流、输出配额和预算规则。回环夹具核对上游转向帧使用当前父响应 ID，并在同连接上发送 accepted、父响应以 steered 原因结束、后继创建及完成。账本分别记录两次尝试的不同输入及输出 Token。Windows x64 与 Rust 1.95.0 在 SQLite、PostgreSQL 18.7、MySQL 8.4.13 各通过 1 项。日志位于 target/tmp/moderation-win-02f9871d9/gateway-g07-auto-steer-*.log。父响应正常完成、工具结果或审批续接、后继回放、多次转向、非文本输入及真实供应商仍待补验或实现。

G07 已补验父响应正常完成后触发自动后继。父响应正常完成和因 steered 结束两条路径均在后继创建后注入带不同用量的重复父终态，网关丢弃重复帧，父响应及后继各只结算一次。Windows x64 与 Rust 1.95.0 在 SQLite、PostgreSQL 18.7、MySQL 8.4.13 各通过 1 项。日志位于 target/tmp/moderation-win-02f9871d9/gateway-g07-normal-parent-*.log。

G07 的文本自动后继通过终态校验和结算后可续接。同通道在已有连接上发送后继原生 ID 和新增输入。另一通道无可复用连接时调用原检查点规则重建文本历史，顺序为父输入、父输出、转向输入、后继输出及新增输入。Windows x64 与 Rust 1.95.0 在 SQLite、PostgreSQL 18.7、MySQL 8.4.13 各通过 1 项回环验收，覆盖上述两种路径。日志位于 target/tmp/moderation-win-02f9871d9/gateway-g07-successor-replay-*.log。检查点仍受支持的输入输出类型与体积约束。

G07 的自动后继进入活动状态后可在原连接上再次转向。转向命令携带提交时绑定的父 ID，上游发送前再次核对。回环夹具验证原响应和两次后继分别结算，并从最终响应重建包含两次转向输入的文本历史。Windows SQLite、PostgreSQL 18.7、MySQL 8.4.13 各通过 1 项，日志位于 target/tmp/moderation-win-02f9871d9/gateway-g07-sequential-steers-*.log。同一活动响应同时有多条转向待处理的能力仍待接入。

G07 收到与活动父响应关联的上游转向拒绝时保留后继尝试的出站时间，记录 not_generated，按零用量释放输出预占，并对已配置的上下游费率结算零费用。回环夹具验证上游在签发转向 ID 前拒绝，父响应随后正常完成。Windows SQLite、PostgreSQL 18.7、MySQL 8.4.13 各通过 1 项，日志位于 target/tmp/moderation-win-02f9871d9/gateway-g07-steer-rejected-*.log。上游连接中断与接受后失败的完整矩阵仍待补验。

G07 已补验上游接受转向并正常完成父响应后，按同一转向 ID 报告后继创建失败。网关将后继尝试结算为零费用，并保留已完成父响应的检查点。新上游连接只重放原父输入、父输出和本次新增输入。Windows SQLite、PostgreSQL 18.7、MySQL 8.4.13 各通过 1 项，日志位于 target/tmp/moderation-win-02f9871d9/gateway-g07-late-steer-rejection-*.log。

G07 已补验上游接受转向、完成父响应后断线且未返回后继创建帧。网关报告 incomplete_stream，保留已完成父响应的检查点，已出站的后继尝试保留未知上游成本，下游应收为零。通过新连接续接父响应时，只重放父输入、父输出与新增输入。Windows SQLite、PostgreSQL 18.7、MySQL 8.4.13 各通过 1 项，日志位于 target/tmp/moderation-win-02f9871d9/gateway-g07-steer-disconnected-*.log。

G07 的回环夹具在原连接的父响应处于活动状态时，从另两条下游连接提交同一父 ID，分别使用相同 Key 和另一授权 Key。两次请求均返回 response_not_found，且响应未暴露通道 ID。原连接随后正常转向并结算。Windows SQLite、PostgreSQL 18.7、MySQL 8.4.13 各通过 1 项，日志位于 target/tmp/moderation-win-02f9871d9/gateway-g07-connection-isolation-*.log。

G07 已接入等待客户端函数结果的转向续接。上游 pending 事件将所需调用 ID 绑定到当前父响应及通道。客户端提交匹配的文本函数结果后，网关在原连接发送显式创建并沿用已登记的后继用量尝试。回环夹具覆盖无效调用 ID 拒绝、正确结果出站及父响应与后继各结算一次。Windows SQLite、PostgreSQL 18.7、MySQL 8.4.13 各通过 1 项，日志位于 target/tmp/moderation-win-02f9871d9/gateway-g07-tool-continuation-*.log。当前实现处理 pending 通知后的文本函数结果，审批、通知前送达的结果和显式续接时的其他请求设置仍待接入。

G07 在转向已获接受、父响应完成时从父输出登记需补结果的函数调用，允许客户端在 pending 通知前提交匹配的文本结果。后续通知须与已登记调用一致，已提交的结果只发送一次。回环夹具分别覆盖有通知和上游省略通知两条路径，均校验错误 ID 被拒绝及用量独立结算。Windows SQLite、PostgreSQL 18.7、MySQL 8.4.13 各通过 1 项，日志位于 target/tmp/moderation-win-02f9871d9/gateway-g07-early-tool-*.log。

G07 函数结果续接可提交显式 instructions 和 max_output_tokens。已登记输出上限时，显式续接可降低上限，超出原上限的请求在出站前拒绝。回环夹具验证父请求上限 96、续接尝试提高到 128 被拒绝、随后指令和上限 64 原样出站，并沿用已登记的后继尝试。Windows SQLite、PostgreSQL 18.7、MySQL 8.4.13 各通过 1 项，日志位于 target/tmp/moderation-win-02f9871d9/gateway-g07-tool-settings-*.log。

G07 函数结果续接可同时提交附加的用户文本消息，按客户端原顺序发送。回环确认未绑定的 MCP 审批决定在出站前被拒绝。原生 Responses 尚无 MCP 服务端工具配置和授权入口，审批续接仍缺经模型明确授权的 MCP 上游以及按父响应绑定的审批 ID。Windows SQLite、PostgreSQL 18.7、MySQL 8.4.13 各通过 1 项，日志位于 target/tmp/moderation-win-02f9871d9/gateway-g07-tool-user-message-*.log。

G07 原生 WebSocket 已接入模型级 MCP 工具授权。公开模型的 server_tools 启用 mcp，mcp_servers 配置服务标签到 HTTPS 地址的映射。请求必须精确匹配标签和地址并使用 require_approval=always。回环夹具验证授权声明出站，并拒绝替换标签、地址、审批模式及客户端附加请求头。Windows SQLite、PostgreSQL 18.7、MySQL 8.4.13 各通过 1 项，日志位于 target/tmp/moderation-win-02f9871d9/gateway-g07-mcp-model-grant-*.log。审批决定与父响应绑定、恢复及真实上游仍待验收。

G07 转向续接可在同一连接和通道提交父响应发出的 MCP 审批决定。网关核对父输出中的审批 ID 和原请求授权的服务标签，拒绝未知 ID，并在原连接转发已授权的 MCP 声明和客户端决定。Windows 回环验证函数结果与拒绝审批决定合并续接，父响应和后继分别结算。SQLite、PostgreSQL 18.7、MySQL 8.4.13 各通过 1 项，日志位于 target/tmp/moderation-win-02f9871d9/gateway-g07-mcp-approval-*.log。真实服务调用、允许执行分支和断线后的审批恢复仍待验收。

G07 补验 MCP 等待通知后的允许执行决定。回环夹具发送包含函数结果与 MCP 审批 ID 的 pending 通知，确认 approve=true 与已授权工具声明在原连接出站，并核对父响应和后继独立结算。Windows SQLite、PostgreSQL 18.7、MySQL 8.4.13 各通过 1 项，日志位于 target/tmp/moderation-win-02f9871d9/gateway-g07-mcp-approve-pending-*.log。

G07 转向帧的用户消息可携带经过 Base64、内容类型和附件校验的内联图片与 PDF。Windows 回环夹具确认 PNG 与 PDF 原样出站、拒绝外部 URL、文件 ID 和无效 PDF，并验证后继仍可在同通道续接。SQLite、PostgreSQL 18.7、MySQL 8.4.13 各通过 1 项，日志位于 target/tmp/moderation-win-02f9871d9/gateway-g07-inline-media-*.log。其他附件形式及真实上游仍待核对。

G07 已验证转向发送前的分组预算门禁。回环夹具将专用分组的日预算设为 0.40 USD，原响应占用 0.30 USD 后，后继预占失败并返回 budget_exceeded。上游未收到转向帧，原响应继续完成，该 Key 的账本只有原尝试。Windows SQLite、PostgreSQL 18.7、MySQL 8.4.13 各通过 1 项，日志位于 target/tmp/moderation-win-02f9871d9/gateway-g07-budget-denial-*.log。

G07 已补验等待 MCP 审批时上游断线。转向队列属于原上游连接。回环夹具发出 pending 后主动断线，网关报告 incomplete_stream，继续在原下游连接提交旧审批决定时返回 previous_response_not_found，没有新建上游连接或用量尝试。父响应用量正常结算，原后继成本继续等待证据，下游应收为零。Windows SQLite、PostgreSQL 18.7、MySQL 8.4.13 各通过 1 项，日志位于 target/tmp/moderation-win-02f9871d9/gateway-g07-mcp-disconnect-*.log。

G07 已补验同一客户端连接的两个并行通道。夹具等两个父响应都进入活动状态，再逆序提交转向。各上游连接收到对应父 ID 与输入，下游事件带正确通道，账本分别核对两条父响应和两条后继的用量。Windows SQLite、PostgreSQL 18.7、MySQL 8.4.13 各通过 1 项，日志位于 target/tmp/moderation-win-02f9871d9/gateway-g07-parallel-lanes-*.log。

G07 已覆盖父响应先完成、上游稍后接受转向的事件顺序。网关从已完成父响应登记所需函数结果和审批决定，可先接收客户端输入，在收到 accepted 后才通过原连接发送续接。回环夹具暂缓 accepted 以检查提前出站，并验证父响应和后继独立结算。Windows SQLite、PostgreSQL 18.7、MySQL 8.4.13 各通过 1 项，日志位于 target/tmp/moderation-win-02f9871d9/gateway-g07-late-acceptance-*.log。

G07 允许同一父响应同时保留至多四条已出站转向。网关按提交顺序记录输入和各自的确认 ID，所有已接受的输入共用一个后继用量尝试。回环夹具发送两条转向、收到独立确认并从最终响应重建包含两条输入的历史，账本验证父响应和后继各结算一次。Windows SQLite、PostgreSQL 18.7、MySQL 8.4.13 各通过 1 项，日志位于 target/tmp/moderation-win-02f9871d9/gateway-g07-multiple-steers-*.log。多条转向部分失败的组合仍待验收。

G07 已补验同一父响应的部分转向失败。三条转向各获确认，父响应完成后，中间一条按转向 ID 失败。其余两条共用一次后继结算，并按提交顺序进入历史回放。Windows SQLite、PostgreSQL 18.7、MySQL 8.4.13 各通过 1 项，日志位于 target/tmp/moderation-win-02f9871d9/gateway-g07-partial-steer-failure-*.log。

G08 补验 Bedrock 的两条公开输入 Token 计数入口。Windows 回环夹具验证 Responses instructions 与 Messages system 都出站为 CountTokens 的 Converse system，明确零按各自响应格式返回，缺失和负数返回 502。计数集成测试 8 项通过，日志位于 target/tmp/moderation-win-02f9871d9/gateway-g08-bedrock-count.log。真实模型、地区及 IAM 权限仍待实机验收。 [AWS CountTokens](https://docs.aws.amazon.com/bedrock/latest/APIReference/API_runtime_CountTokens.html)

G08 接入 Vertex 原生 CountTokens。Responses 和 Messages 计数复用 Gemini 输入转换，将请求内容展开为 Vertex 原生正文，通过已配置项目、地区、模型和 Bearer 连接调用 publisher 模型。Windows 回环验证系统指令、明确零及负数返回 502。计数集成测试 9 项和 Vertex 图片批次回归 2 项通过，日志位于 target/tmp/moderation-win-02f9871d9/gateway-g08-vertex-*.log。真实项目、模型权限与供应商计数仍待实测。 [Google Cloud CountTokens](https://docs.cloud.google.com/gemini-enterprise-agent-platform/models/capabilities/get-token-count)

G08 补验 Vertex 的 Gemini 兼容 countTokens 路由。Windows 回环验证内层公开模型与路径一致时展开生成配置并调用原生计数，内层改用上游模型 ID 时在转发前返回 400。零计数原样返回，负数返回 502。计数集成测试 9 项通过，日志位于 target/tmp/moderation-win-02f9871d9/gateway-g08-vertex-native-entry.log。

G08 接入 Cohere 的原生 v1 tokenize，两条公开入口均需按模型启用 allow_text_token_count。Windows 回环验证同一连接的 v2 基础地址可解析到 v1 tokenize，正确保留首尾空白，拒绝空文本和非法上游 Token ID，并在成功响应标记 text-only。计数集成测试 10 项通过，日志位于 target/tmp/moderation-win-02f9871d9/gateway-g08-cohere-count.log。真实 Cohere 账号和模型待验。 [Cohere Tokenize](https://docs.cohere.com/reference/tokenize)

G08 补验 Cohere 裸文本计数边界。Windows 回环确认两条入口均保留空 Token 数组对应的明确零，缺失及非法 Token ID 返回 502。Responses 系统指令和 Messages 多文本块在出站前返回 400。八次实际出站的计数日志均标记 tokenize 且生成用量字段留空。计数集成测试 10 项通过，日志位于 target/tmp/moderation-win-02f9871d9/gateway-g08-cohere-count-boundaries.log。DeepSeek 官方提供离线估算示例，DashScope 公开 Qwen 生成参考给出请求完成后的用量。两者的计数适配仍需按实际供应商协议或有明确模型映射的估算范围核对。 [DeepSeek Token 用量](https://api-docs.deepseek.com/quick_start/token_usage/) · [DashScope Qwen API](https://docs.modelstudio.console.alibabacloud.com/en/model-studio/qwen-api-via-dashscope)

G08 核对腾讯云 TokenHub 和百度千帆生成预设。TokenHub 以平台 API Key 调用地域端点，公开 API 指引未列出请求前计数路由。旧混元服务的 `GetTokenCount` 使用独立的服务地址，仅接受单个 `Prompt`，并已列入预下线接口。百度千帆公开的计算方式依赖具体模型提供的分词文件和聊天模板。当前两个生成预设的模型映射均不足以启用网关估算。复用 Windows x64 Release 的 `native_and_bridged_counts_share_keys_and_unversioned_limits` 回环结果。即使填入 `allow_text_token_count`，两条公开计数入口仍在出站前返回 400，测试同时核对了上游请求序列与生成用量。计数套件 19 项通过，日志位于 `target/tmp/ai-s20-cost-upstream/windows-release-dashscope-errors.log`。E05、E06 保留正式账号与模型的实机验收。 [TokenHub API 指引](https://cloud.tencent.com/document/product/1823/130078) · [混元 GetTokenCount](https://cloud.tencent.com/document/api/1729/101835) · [混元 API 更新历史](https://cloud.tencent.com/document/product/1729/101849) · [千帆模型 Token 计算](https://cloud.baidu.com/doc/qianfan/s/ymh4sv71t)

G08 补验 Bedrock 免费 CountTokens 的账本和预算边界。Windows SQLite 回环同时启用分组和账号货币预算及分组输出配额，两条公开入口均能调用原生计数。Artisan 验证六次出站均登记用量尝试，生成输入和输出字段留空且费用记录为空。计数集成测试 10 项通过，日志位于 target/tmp/moderation-win-02f9871d9/gateway-g08-bedrock-count-budget.log。

G08 补验计数能力参与上游选择。Windows 回环夹具将仅配置生成协议的 DeepSeek 设为首选，OpenAI 作为备选。Responses 与 Messages 两条计数入口均发往 OpenAI 原生计数路径，配置只有生成连接的模型时，两条入口在出站前返回协议对应的 400。计数集成测试 10 项通过，日志位于 target/tmp/moderation-win-02f9871d9/gateway-g08-count-fallback.log。

G08 补验备选计数连接的分组授权。同一公开模型的首选连接仅支持生成，备选连接支持原生计数。限定分组只能使用首选连接时，Responses 和 Messages 计数均在出站前返回 400，已授权密钥仍能调用备选连接。Windows 计数集成测试 10 项通过，日志位于 target/tmp/moderation-win-02f9871d9/gateway-g08-count-account-scope.log。

B06 补验异步图片在队列中到期。由公开入口创建任务后将其过期时间推进到当前时间之前。Worker 报告处理零项，查询返回 404，清理命令删除私有请求和任务行，重复清理返回零项。上游出站次数、用量及费用记录数均未增加。Windows SQLite、PostgreSQL 18.7、MySQL 8.4.13 各通过 1 项，日志位于 target/tmp/moderation-win-02f9871d9/gateway-b06-queued-expiry-*.log。排队期间的预算预占仍待实现。

异步图片生成和编辑入口现在在写入队列前校验密钥的模型授权。Windows 回环验证仅获准访问其他模型的密钥提交两个入口均返回 404，授权任务仍可完成。SQLite、PostgreSQL 18.7、MySQL 8.4.13 各通过 1 项，日志位于 target/tmp/moderation-win-02f9871d9/gateway-image-enqueue-auth-*.log。B06 排队预算预占仍待实现。

B06 在异步图片入队前核对可用连接的单任务费用上限。所有可用连接的报价都超过相应的每日预算时返回 429。Windows 三库验收覆盖五张图片编辑的入队拒绝及正常编辑继续完成，SQLite、PostgreSQL 18.7、MySQL 8.4.13 各通过 1 项。日志位于 target/tmp/moderation-win-02f9871d9/gateway-image-enqueue-budget-cap-*.log。排队期原子预算预占和 Worker 接续仍待实现。

B06 统一 multipart 图片编辑的数量校验。`n` 在解析时转成正整数，入队前按同一个数量计算费用上限，Worker 重新解析原始请求后向上游发送该数量。Windows SQLite、PostgreSQL 18.7、MySQL 8.4.13 各通过 1 项，覆盖 n=5 入队返回 429、n=0 返回 400、n=1 完成交付及费用核对。日志位于 `target/tmp/moderation-win-02f9871d9/gateway-b06-multipart-count-*.log`。

B06 异步图片入队时在同一事务写任务并预占分组与上游账户预算。Worker 在用量尝试事务内接续预占，失败的尝试会回滚。排队到期、出站前中断恢复及任务失败会在任务状态事务内释放尚未接续的预占。回滚迁移前需处理或清理仍有预占的任务，以免丢失释放依据。Windows SQLite 异步图片筛选 3 项通过，公共 HTTPS 夹具 1 项按定义忽略。PostgreSQL 18.7 和 MySQL 8.4.13 各使用独立验收批次通过生成及编辑 2 项。日志位于 target/tmp/moderation-win-02f9871d9/gateway-b06-queue-hold-*.log。供应商实机取消和正式账单待有权限的账号和账单。

B07 方舟视频创建登记一次出站用量尝试，原任务 ID 与上游任务 ID 在同一事务登记。公开查询在已确认成功时使用 usage.completion_tokens 结算下游应收，重复查询仅入账一次，已取消任务无应收。上游成本保留待核对，因为实际资费取决于模型、输入素材和工具。Windows SQLite、PostgreSQL 18.7、MySQL 8.4.13 各通过 1 项方舟测试，SQLite 另通过 1 项 xAI 视频回归。日志位于 target/tmp/moderation-win-02f9871d9/gateway-b07-ark-token-*.log。硬预算、后台查账和正式上游成本仍待补齐。

B07 方舟视频使用 ai:gateway:videos:recover --ark 按批查询已登记任务，沿用原模型与上游连接归属。后台认领后延迟下一次查账，响应中的任务 ID 必须与登记值一致。终态与 HTTP 查询复用同一套原子结算。Windows SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 各通过方舟定向验收 1 项，覆盖错误任务 ID、认领后的重试窗口、终态恢复和后续重复查询。SQLite 的 xAI 视频回归也通过。日志位于 target/tmp/moderation-win-02f9871d9/gateway-b07-ark-recover-*.log。

B07 方舟视频货币硬预算使用上下游价表的 video_max_cost 预占单任务费用。SQLite、PostgreSQL 18.7、MySQL 8.4.13 各通过方舟预算定向验收 1 项，验证 USD 分组、CNY 账户各自耗尽拒绝，取消释放，成功任务应收实扣并保留待核销成本。SQLite 另通过 xAI 视频回归 1 项。日志位于 target/tmp/moderation-win-02f9871d9/gateway-b07-ark-budget-*.log。

B07 方舟视频模拟账单在 SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 各通过 1 项定向验收。相同上游任务 ID 的其他连接账单无法释放 CNY 0.8 账户预占。正确连接的账单按任务 ID 匹配，重复导入和重复核销只扣一次 CNY 0.5，账户预占归零。日志位于 target/tmp/moderation-win-02f9871d9/gateway-b07-ark-reconcile-*.log。真实账单仍需相应项目账单权限。

B07 方舟创建接口没有可执行的单任务输出 Token 上限。Windows SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 各通过 1 项定向验收，已配置输出 Token 硬配额的密钥提交方舟视频会在出站前返回 400，任务、用量及费用行数维持预期。日志位于 target/tmp/moderation-win-02f9871d9/gateway-b07-ark-quota-*.log。协议依据见[方舟创建任务](https://docs.volcengine.com/docs/ark/create-video-generation-task-api?lang=zh)及[方舟查询任务](https://docs.volcengine.com/docs/ark/get-video-generation-task-api?lang=zh)。

B08 后台 Responses 取消终态验收。两侧先各预占 USD 0.15，取消返回供应商用量后仅结算 USD 0.09 成本，分组应收为零，两侧预占均归零。重复取消保留一条用量和两条方向费用记录。Windows SQLite 的后台响应筛选 5 项通过，PostgreSQL 18.7 和 MySQL 8.4.13 各通过取消定向测试 1 项。日志位于 target/tmp/moderation-win-02f9871d9/gateway-b08-background-cancel-*.log。

B08 后台 Responses 已完成但尚未收到足以结算的 Token 用量时，恢复命令报告 pending，继续保留原尝试和预占。用量补报后按原费率快照结算一次。Windows SQLite 后台响应 5 项通过，PostgreSQL 18.7 和 MySQL 8.4.13 各通过恢复专项 1 项。日志位于 target/tmp/moderation-win-02f9871d9/gateway-b08-delayed-usage-*.log。

B08 后台 Responses 取消终态若只有部分用量且未报告费用，则保留原尝试和账户预算预占。Windows SQLite 后台响应 5 项通过，PostgreSQL 18.7 和 MySQL 8.4.13 各通过取消定向验收 1 项，覆盖仅收到输入 Token 后继续保留 USD 0.15 预占，补齐用量后仅实扣一次 USD 0.09，分组应收为零。日志位于 target/tmp/moderation-win-02f9871d9/gateway-b08-partial-cancel-*.log。

B08 后台 Responses 过期后的账单更正验收。模拟供应商账单第二版把原 USD 0.07 成本更正为 USD 0.05。重复核销后，账户累计实扣 USD 0.05，预占仍为零。Windows SQLite、PostgreSQL 18.7、MySQL 8.4.13 各通过 1 项。日志位于 target/tmp/moderation-win-02f9871d9/gateway-b08-revision-*.log。

B08 Gemini 原生异步向量批次验收。回环夹具沿用 Gemini v1beta Discovery 的内联向量响应结构，提交两项时预占 USD 0.04 并拒绝竞争提交。结果只返回各项输入 Token，网关合计 12 Token，成本和应收各 USD 0.012，重复读取保留一条尝试并释放剩余预占。SQLite、PostgreSQL 18.7、MySQL 8.4.13 各通过定向测试。SQLite Gemini 套件通过 3 项，进程夹具由调用方额外执行通过。日志位于 target/tmp/moderation-win-02f9871d9/gateway-b08-embed-*.log。

B08 Gemini 异步向量批次取消验收。重建应用后，其他密钥取消返回 404，原密钥可以取消。取消请求成功后继续保留 USD 0.04 分组预占，查询确认取消后释放预占，应收为零，上游成本待核对。重复查询保留原提交时的上游请求 ID 和一条用量尝试。Windows SQLite 向量批次 2 项通过，PostgreSQL 18.7 和 MySQL 8.4.13 各通过取消专项 1 项。日志位于 target/tmp/moderation-win-02f9871d9/gateway-b08-embed-cancel-*.log。

B08 Gemini 异步向量批次取消后保留 USD 0.04 账户成本预占。模拟账单使用原提交请求 ID 匹配用量尝试，重复核销后只实扣 USD 0.006，账户预占归零。Windows SQLite Gemini 套件通过 4 项，另有进程夹具经调用方执行通过。PostgreSQL 18.7、MySQL 8.4.13 各通过取消及核销专项 1 项。日志位于 target/tmp/moderation-win-02f9871d9/gateway-b08-embed-cost-*.log。正式 Gemini 账单见 E10。

B08 Gemini 异步向量批次部分成功验收。两项请求一项返回 5 个输入 Token，另一项返回逐项错误。应用重建后重复读回，记录一条用量尝试，应收 USD 0.005，分组预占归零，账户保留 USD 0.04 待成本核销。Windows SQLite Gemini 套件通过 5 项，进程夹具由调用方启动并通过。PostgreSQL 18.7、MySQL 8.4.13 各通过部分成功专项 1 项。日志位于 target/tmp/moderation-win-02f9871d9/gateway-b08-embed-partial-*.log。

B08 Gemini 异步向量批次 JSONL 结果下载验收。内联提交的回环任务返回文件型结果。网关改写结果文件 ID，其他密钥下载返回 404。原密钥重复下载两行向量结果后，账本保留一条 12 输入 Token 的用量尝试，上下游各结算 USD 0.012，两侧预算预占归零。Windows SQLite Gemini 套件通过 6 项，进程夹具由调用方启动并通过。PostgreSQL 18.7、MySQL 8.4.13 各通过文件下载专项 1 项。日志位于 target/tmp/moderation-win-02f9871d9/gateway-b08-embed-file-*.log。

B08 Gemini 异步向量批次完整文件链路验收。两项带键的 JSONL 请求按续传协议上传，网关校验并转交原连接，上游提交使用重写的文件 ID。结果重复下载只结算一次 12 个输入 Token，两侧预算归零。Windows SQLite 的 6 项 Gemini 测试通过，另有进程夹具由调用方启动通过。PostgreSQL 18.7、MySQL 8.4.13 各通过文件链路定向测试 1 项。日志位于 target/tmp/moderation-win-02f9871d9/gateway-b08-embed-upload-*.log。

B08 Gemini 向量结果下载重试验收。上游首次下载返回 503 时，分组和账户各保留 USD 0.04 预占。重试得到完整 JSONL 后，重复下载仍只结算 12 个输入 Token，两侧预占归零。Windows SQLite、PostgreSQL 18.7、MySQL 8.4.13 各通过 1 项文件链路测试。日志位于 target/tmp/moderation-win-02f9871d9/gateway-b08-embed-download-retry-*.log。

B08 Gemini 异步向量结果文件行数验收。上游返回成功 HTTP 状态但只交付一行时，网关中止下载流，两侧仍各预占 USD 0.04。随后两行完整结果到达，重复下载仅结算一次 12 个输入 Token，两侧预占归零。Windows SQLite、PostgreSQL 18.7、MySQL 8.4.13 各通过定向测试。日志位于 target/tmp/moderation-win-02f9871d9/gateway-b08-embed-truncated-*.log。

B10 OpenAI 组织成本报表分页循环验收。夹具在两页之间重复返回同一个游标，命令拒绝该页并保留上一页汇总和断点。上游修正后原游标续拉，仅导入有效页的合计 USD 0.7，并清除断点。Windows SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 各通过定向测试。日志位于 target/tmp/moderation-win-02f9871d9/gateway-b10-cost-cycle-*.log。正式报表仍需组织成本读取凭据及可核对项目账期。

B10 OpenAI 组织成本报表项目归属与负数验收。续页混入其他项目时，命令拒绝并保留最后有效断点。修正后从原游标继续，将 USD 0.35 和科学计数法表示的 USD -0.05 与上一页合并，导入准确净额 USD 0.70。Windows SQLite、PostgreSQL 18.7、MySQL 8.4.13 各通过定向测试。日志位于 target/tmp/moderation-win-02f9871d9/gateway-b10-cost-project-*.log。

F03 Windows x64 原生开发构建矩阵以 1d24ab7ba 固定源码和 Rust 1.95.0 验收。三个构建分别使用 --no-default-features、追加 --features ai、追加 --features ai-gateway。四种运行配置均在无供应商凭据时创建并加载配置和路由缓存，HTTP /up 返回 200，/v1/models 依次返回 404、404、404、401。网关关闭时路由不装配，网关包的 Artisan 命令仍可发现。探测禁用了 queue、schedule、reverb、grpc 运行器以隔离 HTTP 装配。构建及探测日志位于 target/tmp/ai-f03-1d24ab7ba/。正式发布候选仍需复验。

F04 Windows x64 开发构建的发布与生成验收使用 1d24ab7ba 固定源码。隔离应用根通过 Artisan 发布 SDK 和网关的 2 份配置、4 份生成模板及 40 份迁移，包含图片任务预算预占迁移。普通 Agent、结构化 Agent、工具和 Agent 中间件均生成源码。实测文件和计数位于 target/tmp/ai-f03-1d24ab7ba/publish-probe 和 publish-probe.log。生成产物的 Release 编译、HTTP、Artisan 和 Worker 验收仍待执行。

F04 Windows x64 独立消费者用 Rust 1.95.0 和固定源码快照 1d24ab7ba 的开发库产物编译、链接并运行四个生成类型。消费者读取普通和结构化 Agent 指令、工具名称，并将生成的中间件装配为 AgentMiddleware trait 对象。源码和可执行文件位于 target/tmp/ai-f03-1d24ab7ba/publish-probe，运行日志为 generated-consumer-run.log。Release HTTP、Artisan 和 Worker 验收仍开放。

F04 Windows x64 仅 SDK Release 制品通过 Artisan 发布 1 份 SDK 配置、4 份模板和 2 份迁移并生成 4 种类型。生成源码与独立优化消费者编译并加载的源码逐文件 SHA-256 一致。日志位于 target/tmp/ai-f03-1d24ab7ba/release-sdk-publish.log 和 generated-consumer-release-run.log。HTTP 和 Worker 的消费链路仍需验收。

F04 Windows x64 独立 HTTP 消费者使用 Rust 1.95.0 优化编译，链接仅 SDK Release 库，直接编译发布配置和四份生成源码。真实 HTTP 请求触发两次本地 Responses 调用。普通链路挂载生成工具和中间件，上游收到工具定义，返回 matrix text 和 8 个输入 Token。结构化 Agent 返回 value=matrix。工具执行和独立 Worker 仍待验收。证据位于 target/tmp/ai-f03-1d24ab7ba/f04-http-run.log。

F03 固定源码 1d24ab7ba 的 Windows x64 Release 矩阵完整通过。Rust 1.95.0 构建无 AI、仅 SDK、SDK 加网关三个制品，四种运行模式均通过无供应商凭据启动、配置与路由缓存及 Artisan 命令探测。关闭 AI、仅 SDK 和运行时关闭网关时 /v1/models 返回 404，无凭据启动网关时返回 401，四种模式的 /up 均返回 200。证据位于 target/tmp/ai-f03-1d24ab7ba/release-*-probe.log。

F04 独立优化 HTTP 消费者的回环 Responses 上游返回工具调用后，生成的 MatrixTool 执行并按原调用 ID 回传结果。两轮普通响应累计 16 个输入 Token，结构化响应返回预期结果。证据位于 target/tmp/ai-f03-1d24ab7ba/f04-http-tool.log。

F04 Windows x64 网关 Release 制品通过 Artisan 发布网关配置及 38 份迁移，与已发布的 2 份 SDK 迁移合计 40 份。独立优化媒体队列夹具链接同一快照的 SDK Release 库，通过 HTTP 入队，子进程执行 queue:work database --queue=media --once。回环上游收到图片生成请求，任务从 SQLite 队列删除，失败表为空。夹具显式设置 en-US 和回退语言。证据位于 target/tmp/ai-f03-1d24ab7ba/release-gateway-publish.log 和 f04-worker-run.log。发布迁移在重编译后的消费者中的应用仍待验收。

F04 应用编译器要求每份迁移公开 Definition。同名覆盖机制以文件名匹配包迁移，发布时重写时间戳会让消费者重复建表。修复 38 份网关迁移入口并保留其发布文件名后，在隔离 Windows x64 应用以 Rust 1.95.0 优化编译 40 份发布源码。启用网关管理与用量后，Artisan 首次在 SQLite 应用全部 40 份，账本逐文件核对一致并确认预算预占字段，第二次报告无迁移可执行。证据位于 target/tmp/ai-f03-1d24ab7ba/f04-migration-publish-fixed.log、f04-migration-fixed-run-1.log、f04-migration-fixed-run-2.log 和 f04-migration-ledger.log。

F05 在 Windows x64 独立 Release 应用固定 Matrix 合成任务。普通请求注册 matrix_tool，上游回环 Responses 服务先发出 call_matrix，客户端执行工具并带同一 ID 回传 matrix tool result，第二轮返回 matrix text。结构化分项返回 value=matrix。普通链路两轮合计输入 16 和输出 4 Token，结构化分项输入 8 和输出 2 Token。三次完整协议交互与应用结果保存在 target/tmp/ai-f03-1d24ab7ba/f05-sdk-direct-evidence.json。用量来自合成上游，F06 的授权实例和费用证据仍开放。

F07 固定 Windows curl 8.22.0 请求独立 Release 网关。无 Key 的发现请求返回 401，有效 Key 只发现准许的公开模型，拒绝未授权模型时上游没有收到请求。复用 F05 的 Matrix 请求、工具结果和结构化输出，公开别名转发到 matrix-private。结构化分项通过 SSE 收到文本增量及终帧，Anthropic Messages 分项转换为上游 Responses。四个成功请求分别有 8 输入和 2 输出 Token，Artisan 独立查询确认 4 条不同请求 ID。证据位于 target/tmp/ai-f03-1d24ab7ba/f07-gateway-0b95e9cb/evidence.json。

F08 复核了三条链路保存的 Matrix 证据。SDK 回环三轮均报告 `matrix` 和 8／2 Token。SDK 与 Sub2API 原始记录均保留前两轮的工具调用 ID 和第三轮的结构化输出配置。Sub2API 按 Key、两分钟窗口、模型、流式标记和输入／输出 Token 关联管理账本。保留的记录中，每轮各有一条匹配，HTTP 响应请求 ID 和账本请求 ID 三轮均不同。实际模型均为 `gpt-6.1-sol`，输入／输出 Token 分别为 72／20、106／6 和 49／12。按账本费用分项与倍率复算，实收合计 0.000834 USD。关联依据见 `target/tmp/ai-f03-1d24ab7ba/f08-correlation-audit.json`。

本地网关的四次尝试均使用 `matrix-private`，每笔 8 输入和 2 输出 Token 对应成本 0.012 USD、应收 0.024 USD。普通工具两轮、结构化 SSE 和 Anthropic 转换合计成本 0.048 USD、应收 0.096 USD，无待定金额，每次尝试各一笔成本和应收。SDK 真实直连记录及独立供应商账单仍待授权环境核对。复核脚本及日志见 `target/tmp/ai-f03-1d24ab7ba/` 下的 `f08_matrix_verify.py` 和 `f08-matrix-verify.log`。

复跑原始证据的协议和账务校验均通过。F08 按 Matrix 任务及其账期核对，保留以下证据边界。

| 路径 | 已能复算 | 关闭 F08 所需证据 |
| --- | --- | --- |
| F05 SDK 直连 | 合成 Responses 服务的三轮模型、工具调用 ID 与用量。 | 真实供应商的同一 Matrix 任务记录，包含实际模型、请求标识、各轮用量及账期。 |
| F06 授权 Sub2API | 三轮 `gpt-6.1-sol` 的组合字段关联及 0.000834 USD 下游实收。 | 对应上游账号或项目和账期的独立供应商成本记录。 |
| F07 本地网关 | 四次夹具路由尝试的应用价表、成本和应收。 | 保留夹具价表口径，真实上游金额按供应商账单口径核对。 |

DeepSeek 正式导出的四次请求与 0.00293336 CNY 成本用于该供应商的独立 [网关账单验收](#gw-04-deepseek-正式用量与小时账单)。该证据对应 `deepseek-flash` 的 Messages 小时报表，Matrix 实测使用 Sub2API 的 `gpt-6.1-sol` Responses。供应商报表只有汇总粒度时，保留实际账期与支持的关联粒度。复跑日志见 `target/tmp/ai-f03-1d24ab7ba/` 下的 `f08-current-evidence-matrix.log` 和 `f08-current-evidence-billing.log`。

F02 使用包含 949ddfad6 迁移修复的 Windows x64 Release 网关，实测网关开关和无版本路径开关的四种组合。Artisan 在缓存前后返回相同的方法、路径及处理器。启用网关时共有 89 条默认路由记录，开启无版本路径后额外注册 39 条根路径，每条与对应 /v1 路径共享处理器。关闭网关时两种无版本路径设置均为零。另核对 Responses 取消在根路径和 Codex 路径可用，读取和删除资源仅位于 /v1。完整机器清单位于 target/tmp/ai-f03-1d24ab7ba/f02-route-matrix/evidence.json。逐端点的运行授权、归属和支持限制仍开放。

预发布迁移沿用框架现有压缩迁移的建库思路，保留 Rust 源码和 Artisan 反向迁移。SDK 合并为会话、消息与审批一份迁移。网关按托管 Key、用量与配额、计费和资源分为四份，把后续加列和索引并入建表。逐表比对了 24 个表定义。Windows x64、Rust 1.95.0 和 SQLite 实测应用发布五份迁移、同名应用覆盖、三个独立数据库连接、二次运行及回滚。SDK 两条会话回归和三语站点与 Chrome 12 项通过。日志位于 target/tmp/ai-f03-1d24ab7ba/ai-squash-*.log。此前 40 份迁移的证据对应旧源码快照。曾应用拆分迁移的预发布开发库使用独立新库。

F02 在包含合并迁移的 Windows x64 开发构建中复验网关 HTTP 套件。共享夹具显式配置应用语言后通过 22 项。覆盖模型目录按 Key 过滤、私有模型隐藏、未授权模型和端点拒绝、原生及桥接请求、图片任务归属与过期、后台 Responses 状态与单次结算，以及公开模型的上游资源许可。公共 HTTPS 图片夹具和两个子进程入口按测试定义标记为忽略。证据位于 target/tmp/ai-f03-1d24ab7ba/f02-gateway-http.log。

同一 Windows x64 源码组合复验另外十个网关集成目标。夹具显式设置语言后通过 30 项，覆盖 Ark 和 xAI 视频归属、双向文本协议转换、向量和计数端点、托管 Key、回退及分组、Gemini 与 Vertex 批处理。Gemini 的独立进程夹具在主套件中标记为忽略，并由主测试调用通过。SDK 的 Ark 和 xAI 原生视频两个独立目标也通过。证据位于 target/tmp/ai-f03-1d24ab7ba/ai-gateway-rerun.log 和 ai-video-rerun.log。其余 SDK 套件首轮仍有应用语言缺失，待复验。

G04 在合并迁移后的 Windows x64 开发构建复验后台 Responses。SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 各通过 5 项，覆盖状态查询仅保留一次尝试、断流续读、无需客户端轮询的恢复、取消仅结算已知上游成本，以及过期保留对账依据。PostgreSQL 共享数据库首轮出现显式索引重名，复验对每个 PostgreSQL 和 MySQL 用例使用独立数据库。完整证据位于 target/tmp/ai-f03-1d24ab7ba/g04-squashed-sqlite.log、g04-isolated-summary.log 和各用例日志。

G05 与 G06 在合并迁移后的 Windows x64 开发构建复验原生 Responses WebSocket。SQLite、PostgreSQL 18.7、MySQL 8.4.13 各通过一次完整回环用例，核对同通道复用、断流后的完整输入重建、预热用量归属与预热失败后重连。证据位于 target/tmp/ai-f03-1d24ab7ba/g05-g06-squashed-sqlite.log、g05-g06-isolated-summary.log 及各数据库用例日志。供应商项目和账务证据仍待授权环境验证。

同一三库 WebSocket 用例也覆盖 G07。入口在当前连接的活动通道中定位父响应，协议层先登记后继尝试和预算，再发送首条转向。用例验证预算不足时上游未收到转向，父响应仍完成且只保留原尝试。工具结果和 MCP 审批分项沿用已登记的后继尝试，父响应和后继各自结算。代码入口为 `protocol/websocket.rs` 的 `steer_lane`、`protocol/websocket/steering.rs` 的 `SteeringAdmission::register` 与 `protocol/websocket/upstream.rs` 的发送循环。仍需授权 OpenAI 项目确认真实转向终态、续接和账务。

合并迁移后的 Windows x64 开发构建复验 G09 和 G10。SQLite、PostgreSQL 18.7、MySQL 8.4.13 各通过三项，覆盖图片任务归属和过期、生成只出站一次、检查点恢复、编辑原图和遮罩以及私有下载。MySQL 首轮检查点用例无法创建测试触发器，复验在一次性容器启用 `log_bin_trust_function_creators` 后通过。SQLite 筛选按用例定义跳过公共 HTTPS 图片。证据位于 target/tmp/ai-f03-1d24ab7ba/g09-g10-squashed-sqlite.log 和 g09-g10-isolated-retry.log。

G11 和 G12 在合并迁移后的 Windows x64 构建复验 Gemini 与 Vertex 图片批次。SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 各通过三项。Gemini 用例覆盖模型授权、批次重读、幂等冲突、结果导出和清理。Vertex 用例覆盖原 Key 归属和取消后结算已完成图片。服务库逐例隔离，证据位于 target/tmp/ai-f03-1d24ab7ba/g11-isolated-summary.log 与 ai-all-regression-bounded.log。供应商实机仍需相应的 Gemini 或 Vertex 测试项目和批处理权限。

G13 与 G14 在合并迁移后的 Windows x64 构建复验 xAI 和方舟视频用例。SQLite、PostgreSQL 18.7、MySQL 8.4.13 各通过两项。xAI 用例覆盖任务归属、下载、恢复原尝试、预占和终态实扣。方舟用例覆盖版本别名、查询及删除归属。服务库逐例隔离，证据位于 target/tmp/ai-f03-1d24ab7ba/g13-g14-isolated-summary.log 与 ai-all-regression-bounded.log。真实视频生成、编辑、延长及媒体下载仍需供应商测试项目。

G19 和 G20 在合并迁移后的 Windows x64 构建复验两项。SQLite、PostgreSQL 18.7、MySQL 8.4.13 均通过 Realtime 断开时累计音频用量，以及 xAI 独立搜索的按次费率与回报成本用例。证据位于 target/tmp/ai-f03-1d24ab7ba/g19-g20-isolated-summary.log 与 ai-all-regression-bounded.log。

B02 和 B03 在合并迁移后的 Windows x64 构建复验通过。SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 均验证账号模型清单、凭证失败回退与实际账号用量，以及 SDK 经网关的两种回退结果。每次 SDK 调用仅有两条关联尝试，两次调用共四条。仅备用成功的尝试收取 0.000016 USD，三笔失败尝试应收为零。结合已通过的工具和流式副作用用例，B03 的本地验收闭合。B02 的订阅授权变化仍待真实账号。证据位于 target/tmp/ai-f03-1d24ab7ba/b02-b03-isolated-summary.log 和 ai-all-regression-bounded.log。

B05 在 Windows x64 强化费用账本断言。xAI 独立搜索、原生及桥接 Alpha Search、两轮 Responses 重复终帧合计八次尝试，每次都恰有一条上游成本记录和一条下游应收记录。SQLite、PostgreSQL 18.7 与 MySQL 8.4.13 各通过一项。证据见 target/tmp/ai-f03-1d24ab7ba/b05-search-charge-sqlite.log 和 b05-isolated-summary.log。

B05 追加上游 429 与客户端显式重试的回归。上游返回 Retry-After 为零，网关仍只发送一次，账本保留 429 尝试，该次应收为零。客户端随后成功重试，新增一笔 0.03 USD 的搜索应收，两个尝试各保留一条成本和一条应收记录。SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 各通过一项。证据见 target/tmp/ai-f03-1d24ab7ba/b05-search-retry-sqlite.log 和 b05-retry-isolated-summary.log。

B08 在合并迁移后的 Windows x64 构建复验 Gemini 向量批次，SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 各通过四项。覆盖仅按输入 Token 计费、重启后取消、部分成功保留成本预占，以及文件下载失败后重试并只结算一次。同一构建的后台 Responses 已通过 G04 三库复验，包含取消、补报和过期后的账务恢复。向量批次证据见 target/tmp/ai-f03-1d24ab7ba/b08-isolated-summary.log 和 ai-all-regression-bounded.log。正式供应商账单按 B10 和 E10 继续验收。

B10 在合并迁移后的 Windows x64 构建复验 OpenAI 组织成本报表。SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 均通过单日重试、更正版本、分页断点恢复、错误项目拒绝和上一 UTC 日调度。证据见 target/tmp/ai-f03-1d24ab7ba/b10-isolated-summary.log 和 ai-all-regression-bounded.log。正式报表仍需组织成本读取权限与可核对的项目账期。

F04 在合并迁移后的 Windows x64 开发应用中通过 Artisan 发布 SDK 与网关的五份迁移。重新构建应用时由 build.rs 生成真实迁移清单。启用网关管理与用量后，SQLite 账本为每份发布文件登记一次，创建 24 张 AI 表并保留图片任务预算预占字段。第二次执行没有待迁移，回滚移除 AI 表和迁移记录，重新应用重建相同结构。证据位于 target/tmp/ai-f03-1d24ab7ba/f04-squashed-publish.log、f04-squashed-rebuild.log 和 f04-squashed-ledger.log。

## 网关存储按功能加载 {#gateway-storage-profiles}

以本地拆分提交 `fdb7e41f4` 和远端 `d46652177b7316b3c724606c97d5608aef167c` 为两条迁移起点。前者的 21 个初始迁移标识各建一张表，后者通过 5 个标识建立相同的 21 张表。历史账本和数据以现有连接为准。网关继续通过包 Provider 注册编译期迁移、保留应用同名覆盖和具名连接。 [Laravel Rust 固定包迁移](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/docs/migrations.md#package-migrations)

| 表名后缀（前缀 `ai_gateway_`） | 配置分组、实际消费者与保留理由 |
| --- | --- |
| `keys` | 托管 Key；HTTP 鉴权、签发、轮换、撤销；主键、摘要唯一和分组索引用于稳定身份与写库查询，独立连接。 |
| `usage` | 用量；HTTP、Worker、后台 Responses 和实时调用写入同一次尝试；请求、Key、作用域、SDK 调用和恢复时间索引保留。预算、资源领取与最终结算按现有事务更新此表。 |
| `output_quota` | 分组输出配额；以配额窗口主键预占、结算，随用量事务写入。普通 Token 统计不启用。 |
| `charges` | 费率计算；请求尝试与费用方向唯一，保存费率快照、请款金额和上游成本。恢复沿用已保存的快照。 |
| `charge_adjustments` | 计费审计；账期、用量账单视图独立读取，核对入口追加借贷，凭据身份去重，保留调整历史。 |
| `budgets` | 分组或上游货币预算；预算窗口独立主键，承载并发预占、回收和余额查询。 |
| `budget_settlements` | 预算修正记录；尝试、方向、序次唯一。核对、终态 Worker 和回收协调用同一事务的预算增减。 |
| `cost_reports` | 供应商对账；报告范围与版本索引，导入、拉取、读报告都从报告头追踪。 |
| `cost_evidence` | 单尝试回查证据；报告与明细唯一，尝试 ID 和证据范围索引，报表导入事务保持报告与证据一致。 |
| `cost_totals` | 汇总成本；报告与汇总行唯一，保留聚合粒度和未分摊金额。 |
| `cost_uploads` | 分页来账的排他暂存头；由上传标识协调多进程到齐和覆盖。 |
| `cost_pages` | 分页内容；同报告、页号唯一，允许乱序和重跑，不合并到正式证据。 |
| `cost_pull_checkpoints` | OpenAI 组织成本拉取及定时任务；分页游标按拉取范围固化，失败后按原范围续跑。 |
| `gemini_batches` | Gemini/Vertex 异步批次；公开 ID、上游身份、主体分页及幂等作用域索引，终态与用量及费用共同结算。 |
| `gemini_batch_files` | 上载续传、完成确认、批次文件解析及定时清理；主键隔离文件，过期和 ID 用于有界清理。 |
| `gemini_caches` | Gemini 缓存 CRUD、生成引用及生命周期计量；上游身份唯一、按所有人分页，资源寿命独立于批次。 |
| `xai_custom_voices` | xAI 音色的管理、TTS 和实时引用；作用域与上游音色 ID 唯一，所有人和游标用于分页。 |
| `live_calls` | Live 建立、Sideband Observer、控制租约及清理；独立会话 ID 与过期索引，保留多副本移交。 |
| `image_tasks` | 图片异步 HTTP、执行、恢复、私有结果及清理；状态和领取截止时间支持崩溃恢复，结果检查点与用量结算同事务。 |
| `xai_video_tasks` | xAI 生成、编辑、延长及恢复；保留 `operation` 与作用域内上游 ID 唯一约束。 |
| `ark_video_tasks` | 方舟任务 CRUD 及恢复；作用域内上游 ID 唯一，上游终态、计价与 xAI 不同。避免共表引入供应商鉴别、ID 跨协议冲突和恢复改写。 |

计费、对账和异步资源按其记录粒度独立，保留所有现行列、主键、索引及唯一约束。新库停用功能时无需建对应表；已有表和账本历史保留。新迁移按时间前缀正向注册，现行可逆迁移逆序撤销，旧合并迁移账本保留原身份。

### 功能与迁移边界

纯转发不创建网关表。仅托管 Key、仅持久化用量分别创建 1 张表。用量加分组输出配额为 2 张，用量加计费为 3 张，另启用货币预算为 5 张。对账在计费基础上增加 6 张表。仅用量和 Gemini/Vertex 异步批任务共 3 张。其余每项异步资源各增加 1 张，完整组合为 21 张。费用调整记录随计费保留，使账期和费用列表始终能读取该连接上的历史调整。对账关闭时，费用列表仍读取供应商随请求回报的成本，且跳过独立账单证据表。

源码迁移目录现有 22 个文件。21 个建表标识用于新库，另有 `2026_12_03_000001_complete_gateway_vertex_batch_result_keys` 用于旧资源账本。旧 5 文件已有远端源码与此前 Windows 应用发布和执行的验收证据，按已使用历史处理。旧合并标识覆盖对应逐表迁移，避免重复建表。旧 Vertex 已记账时无需执行新修复，漏记时按实际列状态补齐并新增一条账本记录。历史批次拒绝可能移除既有数据的回滚。新库以反向顺序撤销所登记的迁移，资源先撤销，随后撤销计费、配额、用量和托管 Key。托管 Key 沿用独立的 `managed_keys.connection`，其他网关表使用 `usage.connection`。

`vendor:publish --tag=ai-gateway-migrations` 只发布已启用的逐表迁移。同名、已编译的应用覆盖继承包的功能条件。旧合并文件即便仍在应用编译清单，亦保留原账本身份，守住新功能开关。配置缓存作为启动配置源，功能条件与运行期读写一致。关闭开关保留已建表和记录，HTTP、Artisan 和 Worker 先检查当前功能再访问可选表。下线资源前应继续启用相应配置使在途任务收尾，已经入账的定价快照可在关闭新计费后继续结算。

### 本轮验收证据

macOS、Rust 1.95.0 上使用项目内隔离源码及构建目录。MySQL 8.4.13 和 PostgreSQL 18.7 使用项目的一次性数据库容器，SQLite 3.54.1 使用独立库文件。迁移矩阵逐个核对纯转发、托管 Key、用量、配额、计费、预算、仅异步批任务和完整组合的发布文件、实际表和账本条数，重跑及逆序回滚。另核对 SDK、托管 Key、网关用量的分离连接，以及配置缓存优先于当前源码配置。运行矩阵实测 HTTP 透传、托管 Key 签发与鉴权、用量、计费和完整 21 表组合，并核对关闭功能的 HTTP 与 Artisan 入口。

历史验收夹具从固定远端提交提取 5 份原迁移，先用旧 Artisan 入口建库，再带已发布旧文件启动新 Provider。分开复验 Vertex 原迁移已执行、未执行和已建列但漏记账三种状态，比较原账本、样本 Key 和方舟任务数据，检查重复迁移与历史回滚预检。PostgreSQL 的历史夹具按独立 schema 隔离，SQLite 与 MySQL 按独立文件或表前缀隔离。

功能回归覆盖供应商计费、分页对账和定时拉取、Gemini 批任务与跨进程读取、Vertex 图片批次、xAI 与方舟视频任务归属与恢复、图片 Worker、后台 Responses 恢复与取消、Live 与 Realtime 计量。SQLite 网关 HTTP 共 29 项通过，公共 HTTPS 图片项按测试定义跳过，两个辅助进程入口由父测试调用。MySQL 和 PostgreSQL 均额外实测图片 Worker 在保存结果检查点后退出、通过 Artisan 恢复、保持单次上游调用与私有结果下载。框架迁移回归 SQLite 3 项、MySQL 4 项、PostgreSQL 1 项通过。文档构建、Chrome 12 组语言与路径组合及三个网关章节通过。供应商协议、金额和重试行为用受控夹具验证。此次未访问实际供应商账单、公共 HTTPS 图片样本或用户部署数据库，未执行 Windows 和 Linux 的应用端发布验收。证据位于 `target/tmp/gateway-storage/` 的 `matrix-*.log`、`runtime-*.log`、`http-sqlite-final.log`、`worker-*.log`、`framework-*.log` 与三语站点日志。

### 异步图片接入框架队列 {#gateway-image-queue}

图片提交在现有任务、预算写入提交后派发任务 ID，由 `queue:work --queue=ai-gateway-images` 执行。可选用应用默认队列或 `image_tasks_queue_connection` 指定具名连接。沿用 SDK 媒体任务的 `QueueManager::register`、`JobHandler` 和 `Payload` 模式。框架的队列驱动、Worker、重试与确认实现均未改动。新入口符合框架的具名队列和数据库事务边界。 [Laravel Rust 固定队列文档](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/docs/queues.md)

原 `ai:gateway:images:run` 的扫描执行由框架 Worker 接管。调度 `ai:gateway:images:dispatch` 重派未开始执行的任务，既有任务记录在派发失败或丢失时仍可使用。等待重新派发与执行时分别使用现有任务截止时间，并以任务状态区分。Worker 领取队列消息后，原有状态条件阻止重复出站。`ai:gateway:images:recover` 使用保存的检查点完成任务，缺少检查点的中断任务保留待核对结果。本次无迁移变更，异步视频、Gemini 批次和 Live 的执行方式维持既有契约。

macOS、Rust 1.95.0 下，SQLite 3.54.1、MySQL 8.4.13 和 PostgreSQL 18.7 的数据库队列通过独立 Artisan Worker 的图片生成和编辑验收，覆盖重复投递、既有预算及私有文件下载。MySQL 和 PostgreSQL 强杀保存检查点后的 Worker，恢复结果并核对上游仅执行一次。Redis 8.10.3 夹具清空本次专用队列，复验由持久任务记录重派及仅出站一次。SQLite HTTP 套件 29 项通过，网关迁移 3 项通过，框架原有 SQLite 队列回归通过，三语构建和 12 项浏览器检查通过。Debug 独立 Worker 夹具使用 8 MiB 测试线程栈并关闭该夹具的 Worker 内存退出阈值。公开 HTTPS 图片和实际供应商未验收。日志位于 `target/tmp/gateway-image-queue/`。

### AI 队列与缓存独立配置 {#ai-queue-cache}

后台 Responses、xAI 视频和方舟视频由 `ai:gateway:poll:dispatch` 将到期任务交给框架队列。原有两个恢复命令只选择各自资源，再走同一派发入口。Worker 处理 `ai-gateway-polls`，使用已登记的用量尝试 ID 和轮询版本回读任务，不接收客户凭据，也不重发生成请求。框架缓存锁用于减少重复投递，用量账本的条件更新在锁过期或缓存丢失后依然阻止同一轮询被重复执行。对需要持续远端连接的 Live 会话和由供应商执行的批次保留各自既有状态和恢复契约。图片沿用同一个队列连接解析入口。`ai_gateway.queue_connection` 独立于应用缓存配置。 [Laravel Rust 固定版队列](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/docs/queues.md) · [Laravel Rust 固定版缓存](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/docs/cache.md)

SDK 已有 Agent、媒体和 Embeddings 分别复用框架队列与缓存。OAuth 访问令牌移入框架缓存，凭证与精确有效期以应用密钥加密，默认使用应用缓存，也可单独配置具名存储。框架锁协调填充与失效，迟到的 401 不清理已更新令牌。刷新令牌轮换和撤销的持久凭据文件仍为权威来源。读取已缓存访问令牌时核对该持久状态，缓存丢失后也不会重放已标记不确定的刷新。未配置应用密钥的客户端凭证连接直接向供应商换取令牌。框架队列、缓存源码和迁移未改动。

macOS、Rust 1.95.0 下实测 SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 的数据库队列，以及 Redis 8.10.3 队列与文件缓存的组合。覆盖真实 Artisan 派发、Worker 执行、重复派发抑制、后台响应终态与保留预算、两家视频供应商任务恢复。SDK OAuth 命名文件缓存和默认数组缓存 5 项通过，覆盖隔离、过期、乱序 401、轮换、撤销以及跨进程不确定状态。SQLite 网关 HTTP 29 项通过，三库迁移矩阵复验，三语构建和 Chrome 12 项通过。供应商使用隔离协议夹具，其他队列驱动、真实供应商及发布平台未在本轮验收。证据位于 `target/tmp/gateway-poll-queue/`。
