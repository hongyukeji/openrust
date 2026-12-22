# 内容审核工程核对

<a id="2026-12-23-hive-lookup-write-race"></a>
## 2026-12-23 Hive 提示与真实查单写回竞争

从 `9bf0769e6` 接续，覆盖两种写入顺序。第一种让独立查单 Worker 收到回环 Hive 请求后等待响应，HTTP 接收两条提示，独立提示 Worker 只关联第一条。查单返回处理中后，调度只派发一次新的认证查询。再收到处理中和重复提示时保留正常轮询时间，无额外查单及审核裁决。

第二种暂停提示 Worker 的首次写入，由独立查单 Worker 先持久化真实 `429` 和 `Retry-After`。提示只即时补写一次，供应商退避、下次查询时间和失败诊断保持。补写前新增同账号重号或清理标记时忽略提示。跨账号同号仍可关联原审核，新审核保持未关联。既有版本重试到期对照和持久写入失败对照也在三库复跑。

沿用 WSL2、Rust 1.99.0、SQLite、MySQL 8.4.13 与 PostgreSQL 18.7。`moderation_protocol` 精确发现 `review::hive::hint::lookup_`、`retry_expiry`、`failed_write` 共 21 项。首轮 19 项通过，两个 SQL 夹具执行刻意等待的反向顺序时超过原有 1 秒 HTTP 等待，供应商响应写入收到断开。只为新反向顺序用例配置 18 秒等待后，三库定向复跑通过。日志见 `target/tmp/t93l/races-hive-*.log`。

原验收矩阵 21 项逐项通过。另在 SQLite 通过既有 Hive 点播协议套件，保留原 1 秒配置下的超时覆盖。

独立验收套件和工作区的格式及严格 Clippy 均通过，`driver_extensions_app` 联合功能组合的定向严格 Clippy 亦通过。

<a id="2026-12-23-signed-deferral-race"></a>
## 2026-12-23 签名视频回调二次延期

从 `e605d8f19` 接续。通过真实 Sightengine 签名 HTTP 入口接收同一回执。首次 Worker 在远端任务落库前延期。第二次 Worker 的首次确认写入和即时补写均由独立 Artisan 查单先写回新版本。核对第二次延期仍为 10 秒，回执和唯一的待处理队列任务保留，审核保持待查状态。第三次独立 Worker 正常关联原回执，不产生重复任务、错误决定或迟到诊断。

在 Worker 已读取任务、尚未写入确认时分别取消审核、移走任务号、加入清理标记、制造同账号重号及把旧任务号转给另一审核。核对取消只记录一次迟到诊断，消失和清理正常结算，重号和转绑永久终止。原审核、其他审核和待查状态均保留各自归属。

沿用 WSL2、Rust 1.99.0、SQLite、MySQL 8.4.13 和 PostgreSQL 18.7。联合宿主功能为 `sms,pay,s3,content-moderation,webhook-client,redis`，供应商、入口和私有桶均为隔离夹具。使用 `moderation_protocol` 精确发现并运行 `association::repeated_deferral::`、`association::confirm_`、在途查询／取消／清理对照和 Hive 版本竞争对照。

首轮定向验收 6 项通过。扩展矩阵 30 项中 29 项首次通过，新签名场景 18 项全部通过。并行 Windows 构建期间，Hive 旧对照的 SQLite 子进程超时。暂停该构建后沿用同一隔离源码和缓存精确复跑，SQLite 通过，30 个场景逐项有通过记录。日志见 `target/tmp/t93l/races-signed-*.log`。

独立验收套件和工作区的格式及严格 Clippy 均通过。另以联合功能运行 `cargo clippy --locked -p openrust --test driver_extensions_app --features sms,pay,s3,content-moderation,webhook-client,redis -- -D warnings`，退出 0。

<a id="2026-12-22-hive-write-failure"></a>
## 2026-12-22 Hive 提示写入失败与恢复

从 `f7d71925d` 接续。有效 Hive 提示经真实 HTTP 入队，在隔离数据库中仅拒绝审核行的 `lookup_hint_id` 写入。独立 Worker 将回执结算为 `failed`，失败队列记录脱敏错误，审核状态与供应商退避时间保持原值。解除故障后消费同一队列载荷，原回执仍为失败且没有第二条失败记录。新提示正常关联，退避、查单次数和其他租户均保持，供应商没有收到查单请求。

SQLite、MySQL 8.4.13 与 PostgreSQL 18.7 均由 Cargo 发现并通过 `moderation_protocol` 的 `review::hive::hint::failed_write::`，合计 3 项，运行 162.11 秒。沿用 WSL2、Rust 1.99.0、联合宿主和隔离私有桶。日志保存在 `target/tmp/t93l/project-moderation-hive-failure-*.log`。

独立验收套件和工作区的格式检查、严格 Clippy 均通过。构建守卫工作区两步耗时 63.89 秒与 709.02 秒。

<a id="2026-12-22-terminal-replacement-local"></a>
## 2026-12-22 在途终态查单与替换任务

从 `2e7394246` 接续，复用 `driver_extensions_app` 联合宿主和独立 `moderation_protocol`。在真实查单已到达回环 Sightengine 夹具时替换隔离库中的远端任务号，再放行返回原任务的终态响应。核对整笔回滚后父审核版本和状态、检查记录、查询租约、业务裁决及远端租约都保留。原任务的后续签名回调由独立 Worker 延期，保留待关联回执，不向替换后的任务写入迟到诊断。

- WSL2 Ubuntu 24.04、Rust 1.99.0，SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 使用隔离数据库。联合宿主功能组合为 `sms,pay,s3,content-moderation,webhook-client,redis`，存储使用固定摘要的 SeaweedFS 私有桶。媒体由项目临时目录中的 FFmpeg 与 ffprobe 生成和核对流类型，供应商和回调均为回环入口。
- 初轮现有 `during_query` 和新增 `replaced_terminal` 均在送审时收到零个上游请求。实际凭据文件在默认 DrvFs 下为 `0555`，内容审核的 Unix 凭据校验拒绝读取。只为守卫的项目内测试输出目录启用 DrvFs `metadata`，确认权限 `0400` 后，以同一制品复跑，SQLite 新用例退出 0。
- `review::hive::hint::` 三库 27 项通过，包含默认处理、入队后重号和过期、清理标记、写入前到期和任务替换、版本竞争补写及保留供应商退避。各项使用独立 HTTP、Artisan 与 Worker 夹具。
- `association::during_query::`、`association::late_notice::`、`association::purged::` 和 `association::replaced_terminal::` 三库 12 项通过。覆盖在途查单仅一次提前调度、取消后的迟到诊断、清理和重复回调，以及替换任务后的终态写回回滚。
- Sightengine 两种退避的首轮 SQLite 通过，MySQL 与 PostgreSQL 的手动提前唤醒均返回 `false`。读取仍在运行的 PostgreSQL 隔离库，记录的回执延期为写入后 10 秒，数据库时钟已到期。旧夹具先构建 18 个干扰审核，再请求提前唤醒。修正后在送审落库后立即核对手动或自动唤醒、排期提前及重复调用，再准备干扰审核、执行限流退避并运行 Worker。增加真实延期为 10 秒的断言。
- 修正后 `early::sightengine::` 和 `early::sightengine_local::` 三库 6 项通过，分别覆盖供应商的 `Retry-After` 与无该头时的本地退避。首轮 41 项通过，结合六项定向复跑，原矩阵 45 个场景均有通过记录。
- 通过 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --test moderation_protocol` 精确列出并补跑 18 项。三库均验证 Sightengine 自动唤醒、Redis 手动与自动补派及两种退避的组合，以及阿里云和腾讯云的提前回调。内容审核本地批次累计通过 63 个不同场景。
- 构建守卫下的独立验收套件格式检查、`moderation_protocol` 严格 Clippy、全仓格式及工作区全目标严格 Clippy 均通过。工作区两步分别用时 62.68 秒与 710.70 秒。

本地输出见 `target/tmp/t93l/project-moderation-*.log`。四家真实供应商所需账号、回调、样本和预算按[真实服务待办](../../todo.md#external-acceptance)跟踪。

## 复合审核清理回滚

2026-12-17 macOS 联合应用运行 `tests/moderation_review_group_acceptance.py <binary>`，SQLite、MySQL 8.4.13、PostgreSQL 18.7 均通过。删除第二个子项时注入数据库错误，确认整组回滚。移除故障后八个并发清理请求只有一个删除两个子项，其余均返回零。独立 Worker、并发取消与裁决、修订撤回和迁移回滚保护均通过。

## 送审和查单期间替换配置

2026-12-17 使用联合应用执行 `tests/moderation_submission_acceptance.py <binary> --replace-profile`，SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 通过。模拟 Sightengine 在送审或查单响应前暂停，写库替换审核快照中的账号后再放行。逐项比较原审核版本、状态、任务号、领取期限、查单次数、排期和结论，核对在途租约仍保留且没有迟到通知。每库两次送审和一次查单。

## 远端租约升级与取消确认

2026-12-17 SQLite 复现迁移 `000013` 允许尚有活跃旧任务时创建空租约表。对照 `fdb7e41f4` 前的实现恢复建表前检查。默认取消场景新增的账号替换产生第二条未确认记录，回滚后改为分类核对全部九条取消记录。

使用下节联合应用，在 SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 上分别运行 `tests/moderation_cancellation_acceptance.py <binary>` 及 `MODERATION_TEST_IN_FLIGHT=1`，六组通过。覆盖七路并发取消、配置替换后拒绝旧确认、送审和查单迟到结果、在途名额竞争、失联任务、过期回收、升级和回滚保护。供应商使用 HTTP 替身，存储使用独立 SeaweedFS。工作区格式与严格 Clippy 通过。

## Hive 提示写入前竞争

`bebcc7220` 后增加 `--before-write retry-expiry` 和 `--before-write retry-backoff`。同一三库六组通过。首次写入前推进审核版本，第二次写入前分别在数据库到期秒放行、设置新的供应商退避时间。到期的提示被忽略，查单时间不变。退避中的有效提示完成关联并保留更新后的查单时间。两组均仅尝试两次写入，未触发额外查单。

2026-12-17 在 macOS 通过守卫编译 `cargo test --locked -p openrust --features sms,s3,content-moderation,webhook-client --test driver_extensions_app --no-run`。使用 `tests/moderation_hive_hint_acceptance.py <binary> --before-write` 分别传入 `expiry`、`version`、`replacement`。SQLite、MySQL 8.4.13、PostgreSQL 18.7 九组通过。隔离 SeaweedFS 与模拟 Hive 接收实际请求，独立 Worker 在更新 `lookup_hint_id` 前暂停。提示到期或任务号替换时忽略提示，保留原查单时间。仅推进审核版本后重新核对并补写一次。三个场景均检查其他租户、失败队列和供应商查单次数。工作区格式、严格 Clippy 及联合功能组合严格 Clippy 通过。

## 2026-12-17 视频回调与查单

SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 分别用 `MODERATION_TEST_LATE_CALLBACK=1` 和 `MODERATION_TEST_PURGE_CALLBACK=1` 运行 `tests/moderation_callback_association_acceptance.py`。Sightengine 模拟服务经 HTTP、Artisan 和独立 Worker 验证取消确认、无效签名零诊断、迟到签名回调去重、终态隔离、删除后的任务清理标记、到期清理与陈旧任务隔离。

`tests/moderation_hive_hint_acceptance.py --tombstone-after-enqueue` 在下列三库通过。两个提示入队后按审核范围、供应商、账号和任务号生成清理标记。标记有效时第一条提示被忽略，查单时间不变。将标记设为过期后第二条提示提前查单，供应商仅接到一次认证查询。Sightengine `tests/moderation_callback_association_acceptance.py --local-backoff` 也在三库通过，无 Retry-After 时保留本地退避。

macOS 经构建守卫执行 `cargo test --locked -p openrust --features sms,s3,content-moderation,webhook-client --test driver_extensions_app --no-run`。联合应用需要短信配置和 S3 磁盘。使用本地供应商夹具与隔离的 SeaweedFS，分别在 SQLite、MySQL 8.4.13、PostgreSQL 18.7 运行下列脚本，参数中的二进制取自构建输出。

- `40bc839d1` 的 `tests/moderation_hive_hint_acceptance.py` 默认、`--expire-after-enqueue` 和 `--duplicate-after-enqueue` 三组分别通过。正常通知提前查单，审核过期或同账号新增重号后独立 Worker 忽略提示，原查单时间保持不变。仍需覆盖清理标记和写入前过期。
- `a16c409c0` 的 `tests/moderation_callback_association_acceptance.py` 设置 `MODERATION_TEST_CALLBACK_PROVIDER=aliyun` 后通过。重复 Content-Type、无效转义和无效 UTF-8 均无回调记录，合法加号可验签。默认 Sightengine 使用 `--during-query` 通过查单期间通知仅提前一次、重复通知隔离与任务替换检查。

## 早期开发记录

CM-00：VideoReview 内部保留读取时的原始 profile_revision，条件写入精确比对，取消及清理还需匹配原提交状态与任务号。moderation_cancellation_acceptance.py 新增暂停取消响应后替换账号的用例，未编译或运行。

CM-00：query_is_live 和 transition_query 增加远端任务号精确匹配。note_late 复核配置，查单及签名通知还需同一已提交任务。moderation_callback_association_acceptance.py --during-query 新增查单中途替换任务，核对版本、状态和租约，未运行。

阿里云、腾讯云和 Sightengine 共用 CallbackConfirmation::confirm。确认排期未写入时重新查询原账号任务；仅审核 ID、检查项和固定配置一致且版本推进、仍在运行并未登记时立即重试一次。再次竞争后复核终态，仍未登记才延期 10 秒。未编译，待三库真实回调与 Worker 并发、取消诊断、重复任务和退避验证。

HiveLookupHint 首次及版本冲突重试均将原 WebhookHint::expires_at 传至 prioritize_lookup，审核库更新条件要求语句时间严格早于提示截止时间。已验证签名的确认回调不附加提示期限。尚未编译，待三库真实 Worker 在截止前、等于和晚于截止时核对提示引用、查单排期及退避。

HiveLookupHint 首次条件写入未命中后按原供应商任务重新解析，限同审核、同检查、版本递增补写一次。复用原有账号、修订、清理标记、重复任务及截止时间约束。尚未编译，待 SQLite、MySQL、PostgreSQL 实测查单并发推进、重复提示、任务重用、退避和终态竞争。

HiveLookupHint 按最终关联写入结果报告 HintOutcome，过期、关联落空不再误记 completed。tests/moderation_hive_hint_acceptance.py --expire-after-enqueue 验证 HTTP 入队后审核过期、数据库 Worker 忽略且不查单；未编译、未执行。

tests/moderation_callback_association_acceptance.py 新增独立 --during-query 场景。Sightengine 夹具暂停首次查单响应，实际 HTTP 发出签名通知并由数据库 Worker 关联后再返回处理中。只在首次查单前调整到期时间，随后要求 schedule:run 派发一次恢复任务，第二次处理中响应后重复通知不得提前轮询。尚未运行，待 SQLite、MySQL、PostgreSQL 逐库记录结果。

签名回调和 Hive 提示写入引用时保留失败退避及已到期的 available_at。tests/moderation_callback_association_acceptance.py 新增 --local-backoff：Sightengine 夹具返回无 Retry-After 的限流响应，核对 provider_retry_at 为空，延长本地退避窗口后验证回调关联、调度和到期恢复。默认场景继续覆盖供应商指定等待时间。两种场景均待三库实测。

查单领取事务锁定检查行并读取签名回调和 Hive 提示引用。供应商返回 Waiting 后，在版本更新成功的事务内比较引用，只有查单期间新增的通知才提前下一次正常轮询，不覆盖 Retry、终态或预算耗尽。未编译、未验收；待 SQLite、MySQL、PostgreSQL 实测 Worker 阻塞期间插入通知、领取前通知、重复通知、失败退避及取消竞争。

签名视频回调更新未命中后，按供应商、账号和任务号复查，清理或消失结束，重号或归属变化永久失败，原任务仍待确认才延期。读取数据库时间时记录已消失也进入该分支。Hive 提示共用清理标记判断。未编译、未验收。

查单优先级更新补充写入时条件：签名回调和 Hive 提示均精确匹配远端任务号，排除语句可见的同范围同账号重号及有效清理标记。复用供应商匹配与清理查询，限制派生表一行。未编译，三库并发及 MySQL 更新目标表限制待验；不保证阻止语句快照外的并发插入。

HiveLookupHint 的 HTTP 策略和 Worker 共用供应商任务解析。Worker 根据本地审核标识重新取得已提交任务，复查同账号任务唯一性、清理标记、配置修订及审核和检查标识，再沿用既有版本条件更新。查询与更新不是单个原子操作。未编译、未验收。

[四家协议复验及真实验收前置](four-provider-recheck.md)记录了 12 条文本、图片、点播路径，三库点播与审核状态回归，以及四家测试资源。

范围以[已确认开发计划](../../plans/content-moderation.md)为准。CM-00 起步核对公开契约与四家协议。下表为开发依据，运行验收随对应批次记录。

## CM-00 协议依据 {#protocols}

| 驱动 | 即时入口 | 异步入口与覆盖 |
| --- | --- | --- |
| 阿里云 | 国内站增强内容安全 `Green/2022-03-02`。`TextModeration` 以 `ServiceParameters` 中的原文调用，适用文档限定 600 字符，按实际服务代码和结果形态映射。`ImageModeration` 明确绑定 `Service`，用经授权的图片 URL 或 OSS 参数。两个入口分别核对响应字段，HTTP 成功后仍检查业务 `Code`。 [文本](https://help.aliyun.com/zh/document_detail/434034.html) · [图片](https://help.aliyun.com/zh/document_detail/2528742.html) | `VideoModeration` 提交，`VideoModerationResult` 以 `taskId` 查询。场景参数与帧、音频、OCR 的证据应逐项验收。查询的推荐间隔与 24 小时保留期用于确定轮询预算；到期或字段缺失无法产生 Allow。 [API 列表](https://help.aliyun.com/zh/document_detail/2528737.html) · [查询](https://next.api.aliyun.com/document/Green/2022-03-02/VideoModerationResult) |
| 腾讯云 | `2020-12-29` 标准内容安全，`tms.tencentcloudapi.com` 的 `TextModeration` 使用 UTF-8 Base64，官方限制 10,000 Unicode 字符，覆盖中文和英文。`ims.tencentcloudapi.com` 的 `ImageModeration` 使用标准场景，图片 OCR 单独核对。 [文本](https://cloud.tencent.com.cn/document/api/1124/51860) · [图片](https://cloud.tencent.cn/document/product/1124/137268) | 标准点播视频的 `CreateVideoModerationTask`／`DescribeTaskDetail`，按 `VIDEO` 与配置的 `BizType` 请求。视频 Agent 和生成内容识别使用同名 Action 但属于不同能力。以标准 API 查询补足回调中未覆盖的片段，并分别保留语音和画面结果。 [标准视频](https://cloud.tencent.com/document/product/1124/137270) · [API 列表](https://cloud.tencent.com/document/api/1265/80029) |
| Sightengine | `text/check.json`、`check.json`，分别选择文本规则／模型和图像模型。动图结果以采样覆盖记录。图片 OCR 与纯文本模型分别配置。 [API](https://sightengine.com/docs/reference) · [OCR](https://sightengine.com/docs/ocr-text-moderation-in-images-2.0) | `video/check.json` 提交、`video/byid.json` 查询／取消。账号级回调可使用 `Sightengine-Signature`，只对启用且实际签名的来源使用验签处理器。官方将语音内容审核示例接到 `video/check-sync.json`，长视频语音覆盖须另外落实及验收，缺少结果时保留覆盖缺口。 [签名](https://sightengine.com/docs/callback-signature) · [视频与语音端点](https://sightengine.com/docs/reference) |
| Hive | Hive Model API `https://api.thehive.ai/api/v2/task/sync`，各项目用自己的 token。文本使用 `text_data`，视觉用 `media` 或 URL。语音、OCR 与视觉模型按项目能力配置。 [认证](https://docs.thehive.ai/reference/authentication) · [媒体参数](https://docs.thehive.ai/reference/submitting-via-task-api) | V2 `/api/v2/task/async` 生成项目内任务 ID。公开查询参考仍列 V1 `/api/v1/task`、`task_id` 与长视频／音频分页。V2 ID 是否能经该读入口查询、项目权限和回调签名需要供应商文档或授权项目确认；目前不假定 V2 查询路径，也不将未验签回调作为最终结果。Hive Moderation Dashboard 路径归另一产品。 [V2](https://docs.thehive.ai/reference/api-reference-introduction) · [公开查询参考](https://docs.thehive.ai/reference/get-task-summary) |

## 公共接缝 {#contracts}

- `openrust-content-moderation` 作为可选包。应用通过 Provider、`ModerationManager::extend`、具名 profile 与 `Moderation` 门面装配，复用既有短信／翻译的每应用工厂和实例缓存。替换工厂或配置后显式清除实例，手中句柄继续使用原快照。任一 HTTP、Artisan 或 Worker 进程均独立注册工厂。
- 对外使用 `TextInput`、`ImageInput`、`VideoInput`、`TaskId` 和 `Assessment` 等类型。小的内嵌图片有固定入口上限，私有图片／视频以具名 Storage 磁盘、对象键和内容版本标识。授权下载链接在供应商传输阶段生成，任务中保留私有对象引用与期望版本。文本字符上限、图片 MIME／格式、帧和音频预算由各驱动按协议缩紧。
- `ModerationDriver` 的文本、图片、视频提交、查询与可选取消可独立实现，未提供的入口返回指定能力的错误。视频提交只返回供应商任务身份；持久层保存父审核、子检查、期限、凭据版本及领取信息。每次查询使用原 profile、项目和凭据修订，回调路径复用 `webhook-client`。未获独立验签的回调通过已有提示入口记录，经认证查单复核后才推进完成状态。
- `Assessment` 保留原始供应商标签、归一化结论和已完成／部分／缺失的模态覆盖。调用方必须给出必检模态集合；缺任何一项时无法得到有效 Allow。取样、截断、Unknown、失败和取消分别记录，风险证据仍可提示拦截。持久父任务以子检查的完整终态和内容修订决定发布资格，人工或旧修订裁决遵循原先计划。
- 阿里云适配复用框架 `AliyunRpcSigner`。腾讯 SMS 签名中固定了 `sms` 服务作用域，内容审核需要按 `tms`／`ims`／`vm` 的实际规范校验；共享签名应保留已有短信测试。四家均复用框架 HTTP Client，给响应、重定向、文件读取和 HTTP 诊断脱敏设置明确边界。测试以本地协议替身验证，真实业务准确率、授权和费用按 CM-04 分别记录。

## CM-01 可选包和外部消费者 {#external-drivers}

`content-moderation` 功能启用可选的 `openrust-content-moderation`。包 Provider 发布 `config/moderation.rs`，默认配置名来自 `MODERATION_DRIVER`。公开文本／媒体输入保持原文与私有对象版本，任务 ID 的反序列化复用构造校验。覆盖结果用 `Assessment::decision` 检查调用方明确要求的模态。未知或部分覆盖没有隐式的有效 Allow。查任务需要调用应用选定的原具名驱动，默认驱动不会隐式接管任务。

包的外部消费测试覆盖输入、任务 ID 序列化、Allow 的覆盖约束、工厂失败重试、应用隔离、具名实例复用和清除后的旧句柄。独立应用登记仅文本驱动及媒体驱动，使用默认和具名入口。SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 各通过隔离迁移、配置发布及重复发布、两次真实 HTTP、两次独立 Artisan 读取、两次 Artisan 提交与两次独立 Worker。配置和路由缓存生成后，再改进程环境的媒体配置标记，原任务仍可解析。原生队列仅保存任务 ID；Worker 核对缺语音完整覆盖无法给出 Allow。HTTP 流程模拟驱动结果，视频持久状态、媒体读取、网络协议及回调仍由后续批次完成。

编译后的正式 `main` 另通过自动发现、`config:show moderation`、`vendor:publish`、`config:cache` 和实际 `/up`。首轮夹具引用了不存在的迁移常量，改为实际迁移类型。随后删除过时的根应用语言文件复制步骤，使用框架已内置的迁移语言资源。

冻结提交 `b9a751e80` 上叠加本批文件，Rust 1.94.0。3 项包测试、全工作区 `fmt`、包所有目标及应用验收目标的严格 Clippy 通过。三语用法的 Provider 与调用片段拼接为独立消费者编译，三语文档站内容检查和构建通过。日志位于 `target/tmp/content-moderation`。本批验毕外部驱动底座，四家协议、持久视频恢复、内容安全效果和服务开通仍按后续门禁验收。

## CM-02A 阿里云通用文本 {#aliyun-text}

固定 Alibaba Cloud Go SDK `v3.2.4` 的 `TextModerationWithOptions` 使用 HTTPS POST、RPC formData 和 `Green/2022-03-02`。Rust 复用现有 `AliyunRpcSigner` 和 HTTP Client。环境引用随配置缓存保存，真实密钥和可选 STS token 由各进程读取。出站请求不跟随重定向，限制连接和响应，并对 HTTP 观测启用原文／响应脱敏。业务码与 HTTP 状态分别映射。 [固定 Go SDK](https://github.com/alibabacloud-go/green-20220302/blob/v3.2.4/client/client.go#L1233) · [通用文本协议](https://help.aliyun.com/zh/document_detail/434034.html)

请求逐字保留 UTF-8 文本，最多 600 Unicode 字符。各业务场景的语言能力由 profile 的 `text_languages` 显式声明；不匹配的提示在请求前拒绝。高风险映射为 Block，低／中风险及缺少明确等级的非空证据交 Review；只有明确空标签且没有风险提示的组合可给出文本 Allow。保留供应商标签与请求 ID，原始风险词不进入公开结果。 [供应商场景与语言](https://help.aliyun.com/zh/document_detail/464388.html)

基线 `967a83a5`，Rust 1.94.0。`tests/moderation_aliyun_acceptance.py` 的本机 HTTP 替身独立计算 20 个请求的 ACS3 签名、正文哈希、nonce、STS 和 form 字段。验证真实应用 HTTP、独立 Artisan、配置／路由缓存和凭据轮换。轮换后以新的进程凭据签名，缓存中只有环境名。覆盖 600／601 字符、语言配置、未知标签、无明确风险等级、缺字段、非法与超大响应、拒绝重定向、HTTP 与业务限流、超时及服务错误。补语言提示门禁后整批重测通过。外部驱动 SQLite 的 HTTP／Artisan／Worker 和 3 项公开契约一并复跑。全工作区格式、包所有目标与验收应用严格 Clippy、三语内容检查通过。

本机协议替身使用回环 HTTP，正式端点使用 HTTPS。真实阿里云站点、账号权限、实际检测效果及费用仍待授权环境。图片、视频、语音／OCR 和其他三家适配仍按 CM-02／CM-03 推进。

## CM-02A 阿里云私有图片 {#aliyun-image}

按 `Green/2022-03-02` 的 `ImageModeration` 发送 `ServiceParameters.imageUrl`。具名 profile 约束私有 S3 磁盘及单一 HTTPS 下载来源，复用 Storage 的 `temporary_url_with` 生成五分钟的签名 URL，检查签名和唯一版本参数。拒绝磁盘不符、没有不可变版本及来源不匹配。原始临时 URL 留在单次请求中，错误和 HTTP 观测使用脱敏路径。 [固定 SDK](https://github.com/alibabacloud-go/green-20220302/blob/v3.2.4/client/client.go#L647) · [图片协议](https://help.aliyun.com/zh/document_detail/2528742.html)

保留原始标签、0–100 置信分、请求 ID 和高风险处置。采样帧信息只计部分覆盖。`nonLabel` 有检测项全关闭的歧义，计为部分覆盖，从而阻止有效 Allow。当前结果只声明视觉覆盖。 [覆盖歧义依据](https://help.aliyun.com/zh/document_detail/2857796.html)

基线 `c774e1e2`，Rust 1.94.0。`tests/moderation_aliyun_image_acceptance.py` 使用固定 SeaweedFS 4.53 镜像和阿里云 HTTP 协议替身。在同一个私有 S3 对象写入两个不同 PNG 版本，匿名下载返回 403。真实 Artisan 和应用 HTTP 发送签名请求，替身独立复算 ACS3 并把已签名路径转发到实际 SeaweedFS，分别读取和核对原、最新版本的像素原文。另验无效置信分、欠缺结果、采样与 `nonLabel`、不存在的版本、配置／路由缓存、跨磁盘和来源拒绝。复跑阿里云文本及 SQLite 外部驱动 HTTP／Artisan／Worker。首次本机无固定镜像，拉取该摘要后完成验收。

全工作区格式、内容审核包和验收应用的严格 Clippy、三语文档内容检查与 Python 语法通过。协议替身将 HTTPS 下载入口的签名路径转发到隔离回环 S3，生产 HTTPS 和真实阿里云下载、图片效果、OCR 以及托管存储仍待各自验收。

## CM-02B 腾讯云标准文本 {#tencent-text}

固定产品版本 `2020-12-29`，在 `tms` 服务作用域调用 `TextModeration`。从短信已有 TC3 代码提取 `TencentRpcSigner`，保留 `content-type;host` 及短信的 `sms`、`SendSms`、`2021-01-11`。审核新增具名区域／策略和临时令牌，凭据由各进程从配置引用解析。 [TC3 签名](https://intl.cloud.tencent.com/document/product/1145/50458) · [标准文本动作](https://cloud.tencent.com.cn/document/api/1124/51860)

请求发送原文的 UTF-8 Base64，按 10,000 Unicode 字符限长，明确 `Type=TEXT`。中文提示映射 `zh`，英文提示要求具名配置显式启用；正式开通按腾讯云业务要求核对。结果与原 `BizType` 匹配，合并总体及明细建议时保留风险较高的裁决，保留原始标签／子标签和 0–100 原始分。未知标签不会给出 Allow，缺字段及未知建议按协议错误处理。原始关键词和厂商错误消息不进入返回和日志。

基线 `950f5bbb`，Rust 1.94.0。`tests/moderation_tencent_text_acceptance.py` 的独立 HTTP 替身复算 19 个请求的 TC3 签名，核对时间、作用域、Action、版本、Token、策略、源语言和原始字节。运行真实应用 HTTP 与独立 Artisan，覆盖配置／路由缓存、凭据轮换、语言及 10,000／10,001 字符门禁、风险明细、未知标签、跨策略结果、限流、超时、重定向、权限及脱敏。复跑阿里云文本及私有 S3 图片 HTTP／Artisan。真实腾讯云账号、英文授权、检测效果和费用仍待供应商验收。独立的短信供应商 TCP 协议回归、审核包 3 个契约测试、全工作区格式检查、框架短信／审核包／生成应用严格 Clippy 和三语文档检查通过。

## CM-02B 腾讯云标准图片 {#tencent-image}

固定 IMS `2020-12-29` 的 `ImageModeration`，使用共享 TC3 及独立 `ims` 作用域，显式发送 `Type=IMAGE`。具名 `image_biz_type` 可以和文本策略同用，也可以单独启用。内联内容使用 `FileContent`，拒绝不足 16 字节和 Base64 编码达到 10 MB 的数据。私有对象仅经具名 S3 磁盘和受限 HTTPS 来源生成版本绑定的短期 `FileUrl`。供应商另检查图像格式、尺寸及出站下载限制。 [图片 API](https://cloud.tencent.com/document/product/1125/53273) · [响应结构](https://cloud.tencent.com/document/api/1125/53274)

分类、物体、风险库及 OCR 明细可提高总体风险级别。保留原始标签／子标签和 0–100 分，舍弃 OCR 原文、识别内容、坐标和链接。同步响应无完整性证明，视觉标为部分覆盖。有 OCR 结果时也只标部分覆盖，因此 `Pass` 无法授权放行；仍可提交已发现的风险证据给应用。

基线 `355ea0854`，Rust 1.94.0。真实应用 HTTP／Artisan 在配置及路由缓存前后调用独立协议替身。替身复算 7 个 IMS 请求的签名，使用固定 SeaweedFS 4.53 下载同一私有 S3 对象的两个版本，核对版本、有效期、原始字节及匿名下载 403。覆盖内联、跨盘和来源拒绝、null 版本、不存在版本、部分覆盖、OCR 拦截、置信分范围、策略不符和敏感数据脱敏。腾讯文本 TCP 回归和阿里云私有图片 HTTP／Artisan 回归重新通过，三语文档内容检查通过。首次复跑阿里云夹具时项目磁盘守卫清除了构建目录，重新构建后先将应用二进制复制到本批验收目录再通过。 3 个包契约测试、全工作区格式及审核包和应用验收目标严格 Clippy 一并通过。真实腾讯云账号、图片及 OCR 策略开通、产品效果和费用继续按 CM-04 验收。

## CM-02C Sightengine 文本 {#sightengine-text}

使用 Sightengine API `/1.0/text/check.json` 的表单 POST，凭据以环境名引用，单次请求在正文发送 `api_user` 与 `api_secret`。具名配置选择规则或 ML，声明允许的语言和规则类别／模型。提供语言提示时按 ISO 639-1 主子标签核对。规则支持中文、英文等文档列出的语言；ML 支持各模型自身的语言范围，`self-harm` 只接受单项 `en`。 [API](https://sightengine.com/docs/reference) · [规则](https://sightengine.com/docs/text-moderation-rule-based) · [ML](https://sightengine.com/docs/text-moderation-ml-models)

规则保留命中类型和类别，ML 保留达到阈值的原始 0–1 分。出现命中时交由人工复审。缺少配置类别或 ML 类别、响应包含尚未识别的 ML 类别时，不能从清洁结果得出完整文本放行结论。词条原文、PII、凭据和供应商错误说明不进入公开结果或日志。

基线 `7767420c1`，Rust 1.94.0，`tests/moderation_sightengine_text_acceptance.py` 通过真实 HTTP、独立 Artisan、配置及路由缓存和凭据轮换验收。替身核对 19 个表单请求的编码、原始 UTF-8、能力字段、语言与凭据。覆盖 10,000／10,001 字符、未启用语言、缺类别、词条脱敏、ML 临界分、未知类别、模型分数无效、限流、超时、权限、3xx 和伪成功。复跑阿里云与腾讯云文本真实 HTTP／Artisan。 审核包 3 个契约测试、全工作区格式、审核包及应用验收目标的严格 Clippy 和三语文档内容检查通过。实际授权账号、扩展语言、模型效果和费用继续按 CM-04 验收。

## CM-02D Hive V2 文本 {#hive-text}

选用 Hive V2 Enterprise 文本项目的 `POST /api/v2/task/sync`，每个具名驱动绑定独立的项目数字 ID 与环境令牌。请求使用 `Authorization: Token`、表单 `text_data`，显式语言以 `options.input_language` 传入。按 UTF-16 码元限制 1,024，补充平面的字符占两个码元。应用核对内外项目 ID、任务 ID、`TEXT_CLASSIFICATION` 及 HTTP／业务状态。 [认证](https://docs.thehive.ai/reference/authentication) · [V2 请求](https://docs.thehive.ai/docs/classification-text) · [文本响应](https://docs.thehive.ai/reference/text-moderation)

必检类别在各段合并最高 0–3 严重度。分数为 -1、缺少类别或响应语言与提示不一致时保留部分覆盖；达到配置阈值仍保留复审证据。词表、PII 和自定义模式仅保留命中类别，去除原文、匹配值和供应商错误消息。

基线 `004db8a9d`，Rust 1.94.0。真实 HTTP 与独立 Artisan 对接验证 18 个回环协议请求。覆盖配置及路由缓存、令牌轮换、显式语言、UTF-16 边界、跨项目／任务／模型拒绝、多段取最高分、未知覆盖、无效或重复分项及拒绝重定向。 Sightengine 文本实际 HTTP／Artisan 回归、审核包 3 个契约测试、全工作区格式、审核包及应用验收目标严格 Clippy、三语文档内容检查通过。V2 Enterprise 项目和各模型实际许可、业务效果、样本保留与费用仍需供应商验收；V2 异步查单协议继续单独核对。

## CM-02C Sightengine 图片 {#sightengine-image}

使用 `/1.0/check.json` 的 POST 表单。内联走框架既有 multipart，版本化私有图片复用短时 HTTPS S3 下载链接。具名 profile 选择 `nudity-2.1`、`violence`、`gore-2.0` 和 `text-content-2.0`，OCR 类别显式配置。HTTP 请求共用响应上限、无重定向和脱敏设置。 [API](https://sightengine.com/docs/reference) · [视觉模型](https://sightengine.com/docs/models) · [OCR](https://sightengine.com/docs/ocr-text-moderation-in-images-2.0)

对返回的单图或采样帧提取风险标签及各标签最高 0–1 分。OCR 按类别给出证据，丢弃正文、邮箱和命中详情。响应不能证明原件的完整帧覆盖，已有视觉／OCR 结果标记为部分覆盖，未返回的模态保持缺失，已发现的风险仍可进入复审。

基线 `7ff196e9c`，Rust 1.94.0。真实 HTTP 和 Artisan 向替身发出 7 个请求，替身解析 multipart 内联 PNG／双帧 GIF，另经固定 SeaweedFS 4.53 读取同一私有对象的两个版本并核对字节。确认匿名 403、拒绝跨盘／null 版本／越权来源、无效分数、缺模型、缓存及敏感数据脱敏。替身构造选定帧及其 OCR 响应以复核最高分及部分覆盖。初次构建夹具的借用声明不完整，且 Artisan 位置参数与自动 `--version` 重名，均修正后重测。Sightengine／Hive 文本和腾讯云／阿里云图片回归、3 个包契约、全工作区格式、包和验收应用严格 Clippy、三语文档检查通过。真实 Sightengine 项目、支持的模型与 OCR 语言、动画采样质量和实际费用仍待 CM-04 验收。

## CM-02D Hive V2 视觉图片 {#hive-image}

具名 profile 的 V2 Enterprise 视觉项目单独绑定项目 ID、令牌环境名和响应模型类型。复用文本驱动的 V2 认证和响应身份校验。分类参考示例使用对象及数字状态，文本示例使用列表及字符串状态，两种已文档化的形态均只接受一项结果。内联图片用 multipart 的 `media`，存储图通过限定来源和固定版本的 HTTPS `url` 发送。 [视觉概览](https://docs.thehive.ai/docs/visual-content-moderation) · [媒体字段](https://docs.thehive.ai/reference/submitting-via-task-api) · [分类响应](https://docs.thehive.ai/reference/classification)

按配置的风险类别提取采样帧里最高 0–1 分，命中阈值时复审。缺少任何可用类别时视觉覆盖缺失，有采样证据时保持部分。OCR 的项目协议单独验收。省略临时 URL、源媒体 URI 和供应商错误说明。

基线 `e3f6ebc78`，Rust 1.94.0。真实 HTTP／Artisan 的 V2 回环替身有 10 次视觉请求与 1 次同 profile 文本请求。对内联 PNG、双帧 GIF、真实 SeaweedFS 中两个私有 S3 版本分别核对授权、请求数据、过期时间和读取字节。覆盖具名项目令牌隔离、配置及路由缓存、403 匿名下载、拒绝不符的对象来源、跨盘、缺版本、分数和响应身份异常。首次夹具的请求助手名称遮蔽 Python HTTP 模块，改名后复测。 Hive 文本与 Sightengine 图片的 HTTP／Artisan 回归、3 个包契约、全工作区格式、审核包及验收应用严格 Clippy、三语内容检查同时通过。真实 Hive Enterprise 视觉项目、模型版本、区域授权、效果与费用仍待 CM-04 验收。

## CM-02D Hive V2 OCR {#hive-ocr}

独立 `OCR_MODERATION` 项目复用 Hive V2 的认证、响应身份和媒体传输。具名项目分别绑定词类、0–3 严重度和指向凭据的名称。同一素材可对视觉和 OCR 两个具名项目分别调用 `image()`，每个结果报告自己的请求 ID 和模态。OCR 按识别块合并最高级别以及模式命中类型，省略原文、匹配值、词表和坐标。 [OCR 响应](https://docs.thehive.ai/reference/ocr-moderation)

明确 `PHOTO`、原件一帧、时长与输出时间均为零时，配合已返回的帧和已配置类别建立静态结果覆盖。OCR 无识别块的同一静态帧可报告完整。动图、缺少帧数、类别不可用或证据不全保持部分，完全缺少输出时记录无覆盖。Hive 视觉项目使用同样的静态元数据规则。

基线 `f74bbcb9a`，Rust 1.94.0。10 次本机协议请求由真实 HTTP／Artisan 触发，核对独立令牌、同一私有 S3 对象的两个版本、匿名 403、配置和路由缓存、双帧 GIF 采样、静态图完整与空识别、不可用类别和缺字段、模型错配、超分以及隐私截断。复跑 Hive 视觉／文本 HTTP 和 Artisan，视觉增验静态完整条件。3 个包契约、全工作区格式、审核包与应用验收目标严格 Clippy、三语文档检查通过。真实 OCR 项目许可、识别质量与地区费用继续按 CM-04 验收。

## CM-03A 阿里云点播提交与查单 {#aliyun-video}

对照 `Green/2022-03-02` 与固定 Go SDK `v2.23.0`，复用 ACS3 HTTPS RPC formData。提交使用 `VideoModeration` 的 `ServiceParameters.url`，查单用同一服务的 `VideoModerationResult` 与 `taskId`。中国内地 `videoDetection` 对应上海、北京和杭州，`videoDetectionByVL` 对应上海和北京。点播取消能力返回 Unsupported，直播取消是另一契约。 [提交源码](https://github.com/alibabacloud-go/green-20220302/blob/v2.23.0/client/client.go#L1265) · [查单源码](https://github.com/alibabacloud-go/green-20220302/blob/v2.23.0/client/client.go#L1389) · [点播 API](https://help.aliyun.com/zh/document_detail/2505810.html)

回传 288／280 区分排队及运行，200 完成结果必须匹配原 ID。视频下载和格式失败映射 Failed，409 表示结果不可再查并映射 Expired，403／480 单独报告限流。提交响应丢失、远端失败或成功响应缺少合法 ID 时报告 `SubmissionUnknown`，没有盲目重试。供应商建议首次查询至少等 30 秒，有效结果保留 24 小时。私有视频沿用来源和不可变对象版本校验。画面、语音、OCR 分开记录覆盖，允许在部分覆盖时保留复审或拦截证据。帧和语音时间按原素材时间轴转换为毫秒，省略识别原文、供应商解释和证据下载链接。

基线 `11a2220e0`，Rust 1.94.0。真实 HTTP、Artisan 及独立 SQLite 数据库 Worker 经替身复算 ACS3 签名。5 次提交和 15 次查询覆盖配置及路由缓存、服务／区域门禁、两个真实 MP4 私有对象版本、未接受／近线待定／运行／到期／失败、响应丢失、结果任务错配、非法片段及敏感数据过滤。测试使用 FFmpeg／FFprobe 生成并核对有声和无声样本，替身读取固定 SeaweedFS 4.53 上的对应版本。框架 Worker 的任务载荷仅含子任务 ID，独立查询证据与 HTTP 结果相同，退出后两张队列表为空。阿里云文本／图片 HTTP／Artisan 回归、3 个契约、全工作区格式、审核包和应用验收目标严格 Clippy、三语文档检查通过。

本批验证点播协议和跨进程查单。父子任务持久化、审核配置修订、回调验签与提前到达补偿、其他供应商以及实际阿里云账号的下载时限、采样质量、费用和保留设置继续跟踪。

## CM-03B 腾讯云标准点播提交、查单与取消 {#tencent-video}

标准 VM `2021-09-22` 复用 TC3，使用 `vm` 独立签名作用域。提交 `CreateVideoModerationTask` 带 `Type=VIDEO` 和具名 `BizType`，每次发送一个固定版本的媒体 URL。生成单次数据 UUID 并校验返回关联，缺失可确认的任务 ID 时报告 `SubmissionUnknown`。查单要求返回匹配 ID、点播类型和策略，分别处理待执行、进行中、失败、取消、完成。取消只发送给通过这些核对的等待中任务，供应商仍负责检查状态竞态。 [标准提交](https://cloud.tencent.com/document/api/1265/80017) · [查单](https://cloud.tencent.com/document/product/1265/80016) · [取消](https://cloud.tencent.com/document/api/1265/80018)

查单请求 `ShowAllSegments`。从回传结果提取画面、OCR、语音分数及原件时间轴，画面偏移按秒转换，音频分片时长和内部起止时间按毫秒叠加。总建议及明细只会提高风险，已收到的片段仍为部分覆盖。响应中的结果文件链接、原文及账号凭据均不进入结果或日志；远端片段明细文件与签名回调另行核对。 [数据结构](https://cloud.tencent.com/document/api/1265/80019)

基线 `e6f216055`，Rust 1.94.0。真实 HTTP、Artisan 与独立 SQLite 数据库 Worker 触发 5 次提交、21 次查单及 2 次取消，回环替身逐次独立验证 TC3。SeaweedFS 4.53 真实读取同键有声／无声两个 MP4 版本并核对 bytes。验证配置／路由缓存、关联 UUID、待处理取消／重复取消／运行竞态、错任务和错策略、覆盖、毫秒证据、限流与脱敏。队列表消费完成，Worker 与 HTTP 输出一致。腾讯文本、图片和阿里云点播的消费者回归、3 个包契约、全工作区格式、应用与审核包严格 Clippy、三语文档检查均通过。真实腾讯云策略、下载行为、结果明细、回调、质量及费用继续按 CM-03／CM-04 验收。

## CM-03C Sightengine 点播提交、查单与停止 {#sightengine-video}

使用 `/1.0/video/check.json` 的表单 POST 送审私有 S3 版本，返回 `med_` 媒体 ID。查单用 `GET /1.0/video/byid.json`，停止使用 DELETE 的表单体，均按公开协议发送账号凭据。复用 HTTP Client 的出站快照脱敏，事件不含实际查询串或正文。结果核对媒体身份与进度。视频与图片共用视觉、OCR 模型契约；帧位置转换为原件毫秒，不输出 OCR 原文。异步响应可能因时长限制提前完成，也可能只覆盖抽样帧，画面和 OCR 保持部分，语音保持缺失。官方语音审核另有同步入口。 [异步点播](https://sightengine.com/docs/moderate-stored-video-asynchronously) · [查单和停止](https://sightengine.com/docs/interact-with-video-moderation-jobs) · [语音](https://sightengine.com/docs/audio-moderation-model)

基线 `a8d0e2206`，Rust 1.94.0。本地协议替身通过真实 HTTP、Artisan、独立 SQLite Worker 收到 4 次提交、12 次查单、1 次停止。读取有声、无声两个真实 MP4 的私有版本，核对文件原文、模型和限时参数。覆盖了坏 ID、身份不符、未知进度／状态、限流、拒绝访问、跨版本及无完整覆盖时的门禁。真实 `RequestSending` 事件监听逐次验证 GET 查询串和 DELETE 请求体已脱敏。Sightengine 文本／图片、腾讯云点播消费者回归、3 个包契约、全工作区格式、包及验收应用严格 Clippy 与三语检查均通过。账号级回调密钥、真实视频语音路径、套餐和供应商效果继续按计划验收。

## CM-03D 供应商凭据的只读挂载与修订 {#credential-revisions}

四家内置工厂读取具名配置的 `credential_ref` 与 `credential_revision`，容器默认从受控绝对目录打开单份 JSON。加载时检查实际打开的文件、16 KiB 上限、链接和 Unix 权限。引用和修订限 ASCII 标识符，缺失或不合法立即失败。同一修订内的字段一次读取，支持令牌及同一 Hive 配置内的独立项目。应用可绑定 `ModerationCredentialProvider` 接入已有密钥服务。显式 `*_env` 配置保留，两种来源混用拒绝。生产目录和同一修订的内容由部署方保持只读和一致；撤销后应重启持有旧驱动的进程。

基线 `464432dcf`（当批其他提交无此包变更），Rust 1.94.0。Sightengine 使用挂载凭据完整执行两版本私有 MP4 的真实 HTTP、Artisan 和独立 SQLite Worker，共 4 次提交、13 次查单、1 次停止。配置缓存保留原修订，即使运行环境指定新修订或缺失的挂载路径，HTTP／Artisan／Worker 仍请求原供应商地址并使用原凭据。旧文件撤销、符号链接、FIFO、超长、过宽 Unix 权限及路径穿越在请求前失败。清理配置缓存并显式选择新修订后，独立替身核对新凭据。唯一哨兵扫描覆盖配置缓存、`config:show moderation`、HTTP 日志、公开结果、Artisan 输出、实际数据库队列载荷和出站观察事件。显式环境注入模式复跑完整点播协议，另复跑阿里云文本、腾讯云文本、Sightengine 文本和 Hive OCR。3 个包契约、修改范围格式及包／应用严格 Clippy 通过。三语站点构建通过，Chrome 实测两个挂载点的桌面／移动导航及全量章节。

这批记录属于 D-05 的供应商出站凭据。恢复时固定原审核配置及凭据修订、失败任务诊断、供应商回调签名密钥、Windows 挂载 ACL 和真实供应商轮换仍须独立验收。

## CM-03E 固定查单的配置修订 {#profile-revisions}

具名驱动的即时解析保持原入口。延后任务可用 `pin_profile` 固定独立修订表中的驱动、账号别名、策略、必检模态和凭据引用。定位符只包含受限元数据和规范化配置的 SHA-256 摘要。配置的实际值随部署保留；恢复以摘要对照原修订，每次重新解析工厂和凭据。配置被改写、被移除、定位符格式不受支持、缺凭据时在出站前失败。使用新账号、策略或凭据的任务应建立新修订。账号别名由部署确立，供应商协议有实际归属字段时仍按协议核对。

基线 `fd533ec1a`，Rust 1.94.0。SQLite 队列先持久写入旧修订定位符和原任务 ID，再重建配置缓存，将默认配置改为其他驱动，将同名即时配置改到新地址和凭据。独立 Worker、Artisan 和新 HTTP 进程均通过旧修订访问原替身，3 次查单结果一致，加上挂载回归共 16 次查单。恢复同名旧修订时分别变更账号、策略、地址、凭据引用，另验移除旧修订、缺失旧凭据和不支持的定位符版本，未增加供应商调用。数据库队列载荷只含定位符和任务标识，无供应商地址或秘钥哨兵。3 个包契约、修改范围格式及包／应用严格 Clippy 通过。显式环境模式与 SQLite 外部驱动消费者回归通过，三语站点构建与两挂载点 Chrome 验收通过。

本批补齐 D-01 的配置解析接缝。应用审核记录与对象版本的同库写入、租约与重新派发、多租户／跨库复验、人工凭据迁移和四家真实账号仍按 CM-03／CM-04 跟踪。

## CM-03F 父审核与子检查同库落单 {#review-storage}

包迁移注册及发布两个领域表。存储适配使用共享数据库时钟记录创建、截止及子检查可执行时间，短事务写入待处理的父审核及待提交的点播检查。父表在应用／租户范围内唯一约束幂等键，子表以父记录外键绑定。相同请求重试返回原审核和检查 ID，修改输入复用同一键报冲突。应用、租户按稳定标识隔离，物理排序规则不会合并大小写不同的标识。领域对象保留业务内容修订、原对象版本和固定配置定位符。

基线 `38836b1ec`，Rust 1.94.0。本机 SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 分别执行实际 Artisan 迁移、空表回滚重建、迁移发布和重复发布。通过独立 SQL 测试守卫使子表插入失败，三种数据库都回滚父记录。配置和路由缓存后，各库由 8 个实际并发 HTTP 请求争同一幂等键，返回同一对记录，换对象版本返回 409。通过独立 Artisan 验证应用／租户隔离与原记录查找，独立 Worker 仅凭数据库队列中的审核 ID 和作用域读取原持久记录，内容修订、对象版本、配置修订与 HTTP 相同。存在审核时迁移回滚被拒。复跑固定配置修订和外部驱动消费者；3 个包契约、修改范围格式、包及应用严格 Clippy 通过。三语站点构建与双挂载点 Chrome 检查通过。

本批完成数据库意图与读回，状态推进、查询预算、远端接受后恢复、回调及父子多模态终态留在 CM-03 后续批次。

## CM-03G 点播领取、确定回执与提交未知 {#submission-lease}

应用或 Worker 通过 `VideoReviewService::submit` 推进已落单检查。数据库时钟和父审核版本控制短事务领取，同一父记录只产生一次远端提交尝试。出站使用原配置、凭据和对象版本，在事务外等待；成功记录远端任务号。明确的配置、输入、授权、限流和拒绝保留稳定原因。远端响应不确定或进程在领取后失联时，状态为 Unknown，后续调用可以在租约到期时进行补偿标记。截止时间关闭审核。过时版本的迟到响应不能写回当前状态。

基线 `6c25eed10`，Rust 1.94.0。真实 SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 各经 HTTP、Artisan 与独立 Worker 调用独立供应商替身，共各 6 次送审请求。替身从真实 SeaweedFS 读取固定键的两个 MP4 版本并比较文件原文。HTTP 持有出站请求时，另一 Artisan 看到正在提交并可建立其他审核，证明请求期间父记录事务已释放。另测重复调用、404 跨边界读取、实际终止提交进程、数据库控制租约到期、旧进程恢复后迟到回执、明确限流、远端无可确认 ID、提交前截止及已知任务截止后保留 ID、旧配置不存在。各库 Worker 的负载仅含范围和审核 ID。数据库队列表消费干净。SQLite 存储、外部驱动和固定修订回归、3 个契约、修改范围格式及包／应用严格 Clippy 通过。磁盘停线清理期间中断的文档全路由检查重建后通过，三语桌面及移动导航均实测。

本批以应用／Worker 公共入口推进送审。定时补派、查询租约和预算、任务 ID 关联回调及跨模态终态为独立验收项。

## CM-03H 持久查单预算和覆盖决定 {#query-budget}

`VideoReviewService::query` 按原配置修订读取已确认的供应商任务。数据库保存查单时间、累计次数和有期限的领取，正常待定按配置时间查询，临时错误按有上限的退避延后。领取时扣减预算，进程中止后继续使用累计计数。父审核版本保护截止后的状态和证据。结果保存归一化模态、分类、置信度和时间轴。全部必检覆盖时才提供审核决定，缺项保留已有证据和失败原因。

基线 `0e0173250`，Rust 1.94.0。SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 均跑通真实 HTTP、Artisan 和数据库 Worker。各库经替身发出 7 次确认查询，覆盖提前调用、并发请求共用查单租约、待定间隔、限流退避、预算耗尽、实际终止进程后继续累计、截止后迟到结果及 Unknown 不查。独立 Worker 按审核 ID 恢复证据，核对 Sightengine 帧时间和风险量程，库内不含 OCR 原文。外部驱动提供完整视觉时产出 Allow，视觉／语音／OCR 必检而只得到部分证据时保留失败。以控制数据库时间字段的办法复现到期，无须等待整个租约与退避窗口。现有挂载修订、SQLite 存储与外部驱动消费者回归，修改范围格式、包和应用严格 Clippy、3 个契约通过。三语文档构建和 Chrome 双挂载点桌面／移动验收通过。

本批预算针对单项审核。Scheduler 持久补派、供应商 `Retry-After`、账号／租户共享在途上限和回调联验继续按 D-02／D-06 推进。

## CM-03I 由 Scheduler 恢复持久审核 {#review-recovery}

原生 `moderation:recover` 按应用和租户限量扫描。共享数据库短租约保护派发，队列消息只含定位信息和父审核版本。对应 Worker 从原数据库键读取，按持久记录推进提交或查单。已入列消息丢失后，可在派发租约到期后补发。领域处理进度与收件独立，旧消息按版本消除。

基线 `2df0cb8d2`，Rust 1.94.0。本机 SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 各配 Database 队列，另以 SQLite／PostgreSQL 配 Redis 8 队列。真实 HTTP 建立意图，Artisan `schedule:run` 通过原生命令派发，独立 Worker 实际消费。五组均验证单轮上限、租户隔离、删除已入列消息、等待租约、两个独立命令竞争、重复投递、查询未到期不派发，以及到期补查后完整视觉给出 Allow。通过修改本地数据库时刻字段加速测试窗口。Redis 夹具经修正无认证配置及读取原生消息封套后复跑通过。SQLite 持久化、送审／查单和外部驱动消费者回归、3 个包契约、修改范围格式、包和应用严格 Clippy、三语站点构建及 Chrome 双挂载点验收通过。

本批使用本机共享后端和外部驱动测试实现。不同主机、托管队列、审核接收回调及账户共享使用量上限仍待独立验收。

Windows x64 MSVC 和 Rust 1.95.0 补验 SQLite、PostgreSQL 18.7、MySQL 8.4.13 分别配 Database 与 Redis 8 队列的六种组合。全部通过真实 HTTP 建单、Artisan Scheduler 补派、两个恢复进程竞争、租约到期、重复消息和独立 Worker 处理。MySQL 配 Redis 也通过。隔离源码基于 `2279795e5`，被测审核包和该验收夹具与主工作区一致。验收消费者沿用正式 Windows 主程序的 16 MiB 栈预留，并使用 `cargo rustc --locked --features content-moderation,webhook-client --test driver_extensions_app -- -C link-arg=/STACK:16777216` 构建。日志见 `target/tmp/moderation-win-02f9871d9/moderation-recovery-current-*.log`。多主机和托管后端继续按项目总账验收。

## CM-03J Sightengine 账户级回调验签 {#sightengine-callback-signature}

固定 Sightengine 视频回调的 `Sightengine-Signature` 协议。按秒时间戳、点号和原始 JSON 字节计算 HMAC-SHA256，窗口为五分钟。验证当前挂载密钥和最多三个前序修订；同一请求可携带多个有效格式候选。数字时间戳、重复头、长度和签名方案分别检查，缺字段和无效签名由已有 Webhook Client 判拒。账户级 URL 路由使用自己的凭据，逐请求 URL 的无签名通知留给后续提示路径。仅同时启用内容审核和 Webhook Client 时注册工厂，接收记录、原文去重和队列交付沿用 Webhook Client。 [官方签名](https://sightengine.com/docs/callback-signature) · [视频回调](https://sightengine.com/docs/receive-video-moderation-callbacks)

基线 `f936bd043`，Rust 1.94.0。SQLite、PostgreSQL 18.7、MySQL 8.4.13 均经过真实 HTTP、Artisan 和独立 Webhook Worker。各库验明在缓存后按文件引用核验旧／新密钥、同正文跨签名去重、账户隔离、错误签名、缺头、重复时间戳或头、过期及未来时间、错误版本、改动原始字节、正文限制及撤销旧修订。Worker 从 4 份通用记录恢复与 HTTP 对应的媒体 ID，队列不含凭据、签名或回调正文。配置命令、缓存文件及输出通过哨兵检查。通用接收路由保留现有错误状态映射。内容审核或 Webhook Client 单独启用的构建、外部驱动／调度回归、3 个包契约、修改范围格式及包／应用严格 Clippy 通过。三语站点构建和 Chrome 双挂载点验收通过。

本批验证通用接收及验签工厂接线。测试 Worker 只读取回调媒体 ID。审核任务归属、提前到达的延期和唤醒、对生产回调证据的保留控制及真实 Sightengine 账户继续验收。

Windows x64 MSVC 使用 Rust 1.95.0 和隔离源码 `02f9871d9`，通过 `cargo rustc --locked --features content-moderation,webhook-client --test driver_extensions_app -- -C link-arg=/STACK:16777216` 构建消费者。`tests/moderation_callback_acceptance.py` 在 SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 均通过 HTTP 验签、缓存、撤销旧凭据和独立 Worker。Windows 文件的只读属性仅在删除已撤销的夹具文件前清除。日志位于 `target/tmp/moderation-win-02f9871d9/callback-*.log`。

同一 Windows 制品通过阿里云、腾讯云、Sightengine 和 Hive 的四组文本、四组图片以及 Hive 独立 OCR 协议夹具。图片与 OCR 夹具通过 `OPENRUST_TEST_WEBHOOK_SEAWEEDFS_BINARY` 使用本机 SeaweedFS 4.53，覆盖私有对象版本和实际 HTTP／Artisan。在本地供应商夹具上检查签名或项目凭据、结果映射及覆盖边界。九组日志位于 `target/tmp/moderation-win-02f9871d9/supplier-*.log`。真实供应商账号与样本验收仍开放。

SQLite 下继续通过四家点播、Sightengine 短视频语音及 Hive 无签名查单提示共六组。使用同一 Windows 制品、FFmpeg 9.1 和 SeaweedFS 4.53，覆盖实际 HTTP、Artisan、独立 Worker、私有视频版本、时间证据和覆盖判定。六个夹具显式关闭 SQLite 连接后可清理临时库。日志为 `target/tmp/moderation-win-02f9871d9/supplier-*-sqlite-native-video-retry.log`。

PostgreSQL 18.7 和 MySQL 8.4.13 随后复验同样六组，12 次执行均退出 0。每组通过数据库验收脚本使用独立容器，经构建守卫运行。日志位于同一目录，文件名为 `supplier-*-postgres-native-video.log` 和 `supplier-*-mysql-native-video.log`。

同一 Windows 消费者的 SQLite 生命周期复验通过外部驱动装配、审核存储、送审与查单预算、数据库队列 Scheduler 补派、取消、复合审核及账户速率共七组。复合审核覆盖 30 个独立 Worker、修订撤回及显式清理。六个生命周期夹具显式关闭 SQLite 查询连接，Windows 临时库清理随各组通过。使用项目构建守卫执行 `tests/moderation_*_acceptance.py`，日志为 `target/tmp/moderation-win-02f9871d9/lifecycle-driver-sqlite.log` 和同目录的 `lifecycle-*-sqlite-retry.log`。

继续执行 30 组 Windows 生命周期矩阵，全部退出 0。SQLite 补齐 Redis 补派、在途名额、腾讯云和阿里云提前回调、Sightengine 迟到回调和撤回后清理六组。PostgreSQL 18.7 与 MySQL 8.4.13 各执行这六组以及存储、送审预算、数据库队列补派、取消、复合审核和账户速率。日志为 `target/tmp/moderation-win-02f9871d9/lifecycle-*-matrix.log`。同一隔离源码在 Rust 1.95.0 下执行 `cargo test --locked -p openrust-content-moderation --features webhooks --tests`，3 项通过。该包同特性的 `cargo clippy --locked --all-targets -- -D warnings` 通过。日志分别为 `contracts-windows.log` 和 `clippy-windows.log`。

## 签名视频回调的接收与延期装配 {#signed-callback-wiring}

在 `58e6cf22beea92f6e2566aa72998a7541be67c65` 核对三个 `ProcessWebhookJob` 实现。`AliyunCallbackProcessor`、`TencentCallbackProcessor` 和 `SightengineCallbackProcessor` 从 `handle_outcome` 返回可持久化的 `Deferred`。普通 `handle` 遇到尚未关联的任务会返回配置错误。实际 `tests/support/driver_extensions/moderation_callbacks.rs` 通过同名数据库队列和 `register_with_database_deferred_processing` 安装三家处理器，回调配置启用 `atomic_database_queue`。三语教程现将三家入口统一链接到对应注册、接收事务、延期限制和主动唤醒说明。复用各自原快照的三库 HTTP、Artisan 和 Worker 证据。 [Sightengine](#sightengine-callback-association) · [腾讯云](#tencent-video-callback) · [阿里云](#aliyun-video-callback)

独立队列使用 Webhook Client 的 `register_with_database_recovery_and_deferred_processing`、具名连接和队列以及 `webhook-client:recover --scope`。CM-04 的真实供应商回调还需相应账户和公开 HTTPS 入口。 [通用恢复验收](../webhooks/durable-deferred-recovery.md) · [简体中文](../../../../docs/zh-Hans/packages/content-moderation.md#deferred-video-callbacks) · [繁體中文](../../../../docs/zh-Hant/packages/content-moderation.md#deferred-video-callbacks) · [English](../../../../docs/en/packages/content-moderation.md#deferred-video-callbacks)

Windows／Node 24.15.0 执行 `npm --prefix docs run build`，命令入口、版本来源、三语内容和 VitePress 站点构建通过。Chrome 158 在 `/` 和 `/docs/` 分别验证三语从三家章节跳转到公共说明，再打开 Webhook Client 的原子派发、延期和派发恢复锚点，共六组通过。首轮浏览器探针在页面切换完成前读取锚点，等待锚点挂载后复跑通过。此次执行文档验收，Rust 消费者复用各原快照记录。日志位于 `target/tmp/moderation-callback-docs/`。

独立队列消费者准备时发现通用 Webhook HTTP 和路由夹具在被 `runpy.run_path` 导入时会读取调用方的命令行，导致带独立队列选项的上层脚本在运行前退出。`33954595a` 令各 CLI 入口显式读取原有 `binary` 参数。直接运行 Webhook HTTP、路由、发送、限流、拓扑、接收及内容审核回调关联的 `--help` 均通过；同一进程无位置参数导入四个共享入口通过。

### 独立 Redis 队列恢复联合验收 {#signed-callback-redis-recovery}

在 `33954595a` 的隔离源码上，经构建守卫使用 WSL2 Linux x86_64／Rust 1.95.0 执行 `cargo test --locked --offline -p openrust --features content-moderation,webhook-client --test driver_extensions_app --no-run`。验收脚本 `tests/moderation_callback_association_acceptance.py` 提供 `--redis-recovery`，可通过 `--redis-server` 和 `--sql-client` 连接项目内启动的环回夹具。运行环境为 Redis 8.10.3、PostgreSQL 18.7、MySQL 8.4.13、SeaweedFS 4.53 和 Ubuntu FFmpeg 6.1.1。SQLite 使用每轮独立的数据库文件。

Sightengine、腾讯云和阿里云分别搭配 SQLite、PostgreSQL 与 MySQL，最终串行矩阵 9 组全部通过。真实 HTTP 在 Redis 中断时仍保存已验签收件和派发意图。`webhook-client:recover` 报告待重试并保留记录；恢复连接后由 Artisan 补派，再由独立 Worker 延期或关联。提前唤醒可在断连时写入同一意图，恢复后完成关联并按预算确认原任务。三家另在 SQLite 上通过默认同库队列回归。首次 MySQL／Sightengine 的恢复链通过，后续重复送审断言缺少任务 ID；单独复跑及串行矩阵均通过，原因尚未确认。日志保留于 `target/tmp/rel-v01-wsl/moderation-independent-queue/`，最终矩阵见 `final-matrix.log`。

三语教程补录失败派发的保留条件和恢复命令。站点构建通过，Chrome 在 `/` 与 `/docs/` 的 6 组检查均能从回调延期章节进入派发恢复说明。真实供应商回调、跨主机拓扑和 REL-V01 保持开放。

## CM-03K 关联 Sightengine 回调并确认原任务 {#sightengine-callback-association}

`SightengineCallbackProcessor` 复用 Webhook Client 的已验证接收记录和延期预算。按接收范围、路由配置及修订核对可信入口，再按审核应用／租户、驱动、账户别名和供应商任务 ID 匹配原检查。确认字段只保留一份接收记录 ID。终态通知使一次原任务查单到期，仍由审核 Scheduler 和原凭据进行带认证确认；查单预算与完整覆盖门禁保持生效。收到通知时回执尚未写入则由通用接收记录延期，已知接收 ID 时可主动唤醒。跨配置、任务号歧义和非法载荷走确定失败。

Windows x64 MSVC 使用 `02f9871d9` 的消费者、Rust 1.95.0、SeaweedFS 4.53 和经发布摘要校验的 FFmpeg 9.1。`tests/moderation_callback_association_acceptance.py` 在 SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 均通过 HTTP 早到回调、Worker 延期、Artisan 唤醒、原任务查单和覆盖检查。SQLite 复验显式关闭查询连接，临时库清理通过。日志位于 `target/tmp/moderation-win-02f9871d9/callback_association-*-native-video*.log`。 [FFmpeg Windows 制品](https://github.com/GyanD/codexffmpeg/releases/tag/9.1)

基线 `316f9cbf7`，Rust 1.94.0。SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 中以固定私有 S3 版本进行真实送审，将供应商应答暂停。实际 HTTP 先收到已签名终态，独立 Worker 将记录延期，重复原文去重。恢复原应答后用 Artisan 主动唤醒接收记录，独立 Worker 关联原审核一次，旧延时消息再次消费不改变进度。原生 Scheduler 派发并由另一 Worker 进行唯一一次签名凭据确认，部分覆盖保留失败，不产生 Allow。核对迟到通知、其它账户路由以及重复供应商 ID，不修改原审核状态也不再查单。每库两次实际送审、一次确认，两个故障处理记录来自明确的作用域和歧义反例。SQLite 回调验签、调度和存储回归，3 个契约、修改范围格式与两个严格 Clippy 入口通过。三语文档构建和 Chrome 双挂载点验收通过。

本批测试从已知回执 ID 唤醒。仅知道远端任务号时，提前通知仍按通用延期扫描恢复。对自动 wake 的定位、生产原文保留、无签名提示、其它三家协议和真实供应商继续跟踪。

### 回调关联的账号与任务隔离 {#callback-account-isolation}

从 `master` 的 `7741dbf486ad3efaab0521a9aba647dceaf5bd1d` 接续。按 D-02，使用原审核快照中的供应商和账号确认回调归属。旧查询先按任务号截取 17 行，再核对归属，其他账号的同号任务数量足以触发误判。现在在原应用与租户的写库查询中使用现有 Query Builder 的精确文本和 JSON 谓词，再截取两条结果来识别同账号歧义。沿用原远端任务号索引、存量审核快照和通用 Webhook 持久恢复。固定 Spatie 实现提供验签、持久接收与派发职责，归属匹配由内容审核定义。 [固定接收实现](https://github.com/spatie/laravel-webhook-client/blob/ff886d1bae33d35ad98b6c91403f280df158129d/src/WebhookProcessor.php) · [项目 D-02](../../plans/content-moderation.md#83-d-02可靠接收提前回调及提交补偿)

WSL2 Linux x86_64／Rust 1.95.0 在隔离源码运行 `cargo test --locked --offline -p openrust --features content-moderation,webhook-client --test driver_extensions_app --no-run` 构建实际消费者。`tests/moderation_callback_association_acceptance.py` 通过真实 HTTP、Artisan 和 Worker 验证提前通知、延期、超过原候选上限的跨账号任务号碰撞、大小写差异、同账号重复及原任务认证查单。Sightengine 在 SQLite、PostgreSQL 18.7、MySQL 8.4.13 通过。腾讯云与阿里云在 SQLite 通过，Sightengine 另在 SQLite 与独立 Redis 8.10.3 验证断连后的接收及补派。SQLite 的 Hive 无签名提示和认证查单回归一并通过。

首轮从 Windows 挂载路径启动夹具导致 Unix 凭据权限检查拒绝提交。改在同一项目内的 WSL2 原生文件系统快照启动夹具后通过。三语站点构建及 `/`、`/docs/` 六组浏览器检查通过。日志位于 `target/tmp/rel-v01-wsl/moderation-callback-scope/`。SQL Server 运行验证归发布矩阵，真实供应商回调仍需获授权的项目及公开 HTTPS 入口。

### 送审落库后自动唤醒延期回调 {#automatic-callback-wakeup}

从 `master` 的 `4bd372e9c9ce0906e2d93b1867cfc8ad939a72b7` 接续。三家签名处理器在延期时交给 Webhook Worker 一个摘要，覆盖原审核的应用、租户、供应商、账号及远端任务 ID。Webhook 将摘要与延期状态一同持久化。应用在固定供应商配置修订中设置 `video_callback_inbox_scope` 后，`VideoReviewService` 在提交事务完成后使用同一摘要和接收范围查找延期记录，并复用原来的队列地址。有多个匹配时每次最多唤醒 32 条。提交和延期并发、唤醒失败或已有不带摘要的旧接收记录继续由原延期与恢复路径处理。 [Webhook 唤醒契约](../webhooks/deferred-wakeup.md)

WSL2 Linux x86_64 和 Rust 1.95.0 下使用 `cargo test --locked --offline -p openrust --features content-moderation,webhook-client --test driver_extensions_app --no-run` 构建消费者。独立 HTTP、Artisan 和 Worker 运行 `tests/moderation_callback_association_acceptance.py --auto-wake`，确认保存远端任务号后、手动唤醒前，记录已提前到期，随后只关联并认证查单一次。Sightengine 在 SQLite、MySQL 8.4.13、PostgreSQL 18.7 通过。腾讯云和阿里云在 SQLite 通过。SQLite 配 Redis 8.10.3 期间断连仍可保留唤醒意图，恢复后由原队列 Worker 处理。SQLite 的 Hive 提示回归通过。

未配置自动唤醒的 SQLite 夹具通过按接收 ID 手动唤醒回归。SQLite 通过新增迁移的 Artisan 应用、定向回滚与重新应用，实际核对列及索引。三语教程在 `/` 和 `/docs/` 下共六组浏览器检查通过。日志位于 `target/tmp/rel-v01-wsl/moderation-callback-wake/`。当前自动唤醒要求接收记录和审核共用数据库连接。公开 HTTPS 真实供应商、独立物理节点和发布组合继续在对应门禁验收。

### 腾讯云和阿里云回调的数据库与队列复验

在固定源码 `c523774777f94fe866454f39852c9c455847faab` 上，用 WSL2 Linux x86_64、Rust 1.95.0 和锁定依赖构建 `cargo test --locked --offline -p openrust --features content-moderation,webhook-client --test driver_extensions_app --no-run`。对腾讯云和阿里云各执行 `tests/moderation_callback_association_acceptance.py --auto-wake`，覆盖 MySQL 8.4.13 和 PostgreSQL 18.7 的数据库队列，以及 SQLite 配独立 Redis 8.10.3 的 `--redis-recovery`，共通过六组。

每组使用真实 HTTP、Artisan、独立 Worker 和协议供应商夹具。数据库队列验证签名接收、早到延期、提交后自动唤醒、跨账号同号隔离以及按原任务查单。Redis 组分别在回调入库及延期唤醒时断开队列，确认派发意图保留，恢复后沿原连接补派。日志位于 `target/tmp/rel-v01-wsl/lr05-moderation-callback-matrix/`。首轮编译遇到 WSL 镜像空间耗尽，取得 Cargo 锁并回收旧构建产物后通过。CM-V07 和 WH-V14 获得上述本地证据，供应商账号上的公开 HTTPS 及跨主机验收继续开放。

## CM-03L Hive V2 点播提交 {#hive-video-submission}

标准 Hive Enterprise 视频项目使用 `api.thehive.ai/api/v2/task/async`、独立项目 Token、`url` 和配置中固定的 HTTPS `callback_url`。取回执核对项目，校验供应商任务 UUID，若服务回显回调地址则核对实际地址。保留只读挂载的 `video_token` 和显式变量引用。对象必须来自已配置私有盘的原版本，正文、临时签名和 Token 沿用 HTTP Client 的出站脱敏。超时、含糊回执、项目错配或服务端故障归为 Unknown，明确拒绝与限流保留独立分类。 [Hive V2 建立任务](https://docs.thehive.ai/reference/submitting-via-task-api) · [视频输入](https://docs.thehive.ai/reference/video)

基线 `18c566c8e`，Rust 1.94.0。SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 各由真实 HTTP、Artisan 和独立数据库 Worker 触发 12 次 V2 协议请求。替身验证精确方法／路径、Token、回调地址和版本签名，并从真实 SeaweedFS 读取同一键的两个不同 MP4。测试覆盖配置缓存后原地址、作用域匹配、空回执、无效 UUID、回调地址错配、拒绝、限流、超时、故障、原对象版本和外部凭据哨兵。按固定配置提交的独立 Worker 保存原任务 ID，审核保持 Running。文本、图片、OCR 和定时恢复回归、3 个包契约、修改范围格式、包及应用严格 Clippy 通过。三语文档构建和 Chrome 双挂载点验收通过。

Hive V2 建立任务页面的异步例子指向 V1 路径，公开带认证查单页也声明 `GET /api/v1/task`。本批未验证 V2 项目凭据和任务 ID 是否获准使用该查询契约，也未验证正式回调、音轨／OCR 项目、配额和真实覆盖。继续按 CM-03／CM-04 独立验收。 [官方例子](https://docs.thehive.ai/reference/submit-a-task-asynchronously) · [公开查单](https://docs.thehive.ai/reference/get-task-summary)

## CM-03M Hive 账户显式启用的 V1 查单 {#hive-video-summary}

在已有 V2 送审基础上增加显式 `video_query_api = "v1-task-summary"`。公开 V1 Task Summary 使用原项目凭据、任务 ID、frame_offset 和 frame_limit。核对外层 ID、项目、内层模型和项目。明确标记来自缓存时，允许同项目的合法原推理 UUID，主任务身份仍按外层匹配。每次最多四页、每页 64 帧，各页最多 30 秒。按类别保留峰值及原件毫秒，采样覆盖为部分，空结果为无覆盖。配置不启用查单时保留已有 V2 提交通道。 [公开查单](https://docs.thehive.ai/reference/get-task-summary) · [缓存响应示例](https://docs.thehive.ai/reference/submit-a-task-asynchronously) · [视频输出](https://docs.thehive.ai/reference/video)

基线 `501fc1c21`，Rust 1.94.0。SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 上，真实 HTTP、Artisan 和独立 Worker 经替身各发出 23 次查单 HTTP 请求。验证空任务列表和 HTTP 202、双页与四页上限、原项目外层身份、缓存／非缓存内层身份、模型/项目错配、数学边界、限流和禁用情况下的拦截。认证查询跨进程保留原配置和任务，第二页峰值出现在 64500 毫秒，部分覆盖保留证据且无 Allow。现有 V2 送审和私有媒体、Hive 文本／图片／OCR 回归，包及应用严格 Clippy、修改范围格式和 3 个契约通过。三语文档构建和 Chrome 双挂载点验收通过。

该选项的本地协议模拟已验收。Hive 正式项目开通 V1 查询、实际等待／缓存响应的形状、视频 OCR／语音及供应商回调继续独立核对。

## CM-03N Hive 点播 OCR 与语音严重级别 {#hive-video-modalities}

具名配置用 `video_model_type` 选择独立 `OCR_MODERATION` 或 `TRANSCRIPTION` 项目，默认仍是 `CATEGORIZATION`。原版本配置绑定项目、凭据和模型。认证查询复用有界分页、任务及缓存身份检查。OCR 按原帧时间保留每类别峰值，语音保留句子分类中原始 0–3 严重级别。语音分类仅有字符偏移时省略媒体时间。两种模式均省略完整原文、匹配原文、转录和词元，且采样结果只作为部分覆盖。 [Hive OCR](https://docs.thehive.ai/reference/ocr-moderation) · [Hive 语音](https://docs.thehive.ai/reference/speech-moderation)

基线 `0643922a8`，Rust 1.94.0。SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 均通过真实 HTTP、Artisan、独立 Worker 和私有 S3 MP4 验证，在隔离供应商替身每库实发 34 次查单（视觉 23、OCR 6、语音 5）。覆盖项目／Token 隔离、模型错配、无效严重级别和时间戳、部分及空覆盖、跨页峰值和敏感原文脱敏。Hive 文本、图片、静态 OCR 回归、3 个包契约、修改范围格式与包和应用严格 Clippy 通过。三语文档构建及 Chrome 导航检查通过。Hive 正式项目权限、供应商回调以及同一父审核的多模态完整性仍待验收。

## CM-03O 腾讯云 VM 点播终态通知 {#tencent-video-callback}

固定腾讯云 VM `2021-09-22` 标准点播。在具名配置显式指定可信 HTTPS 地址及 Seed 时，`CreateVideoModerationTask` 在原 TC3 签名请求中附上 `CallbackUrl` 和 `Seed`。复用 Webhook Client 的独立具名入口及原文保存、去重、队列处理。按官方 `X-Signature` 对原始正文校验，支持版本挂载及有限旧种子。处理器固定路由、修订、账户、业务策略和 `VIDEO` 类型。片段通知无需立即查单，终态按原任务 ID 去重并提前触发一次带认证的查询。结果仍受原账户、模态和查询预算约束。腾讯云校验和不含时间戳，采用有限正文摘要去重、任务级单次确认和原任务查询。 [VM 创建任务](https://cloud.tencent.com/document/api/1265/80017) · [回调与验签](https://cloud.tencent.com/document/product/1265/104001) · [终态样本](https://cloud.tencent.com/document/product/1124/136574)

隔离源码基线 `d31032e98`，叠加本轮审核改动，Rust 1.94.0。SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 各通过两次实际 TC3 提交、一次认证查单以及实际 HTTP、Artisan、独立 Worker 和私有 SeaweedFS 版本化 MP4。通过当前和上一版 Seed 检查提前终态、重复通知及延期唤醒。覆盖缺签名、重复头、正文变更、片段、其它账户／业务策略／直播类型、任务号歧义、迟到、样本敏感正文和配置缓存。查单返回部分覆盖，不产生放行。Sightengine 验签和关联、腾讯云仅轮询路径及 Hive 点播回归通过。修改范围格式、包及应用严格 Clippy、3 个契约和三语站点验收通过。验收脚本先修复导入时的参数解析冲突，再限定延期查询统计未处理记录，完成三库复验。

生产腾讯云项目启用、公开 HTTPS 及真实样本回调仍待 CM-04。回调原文按接收包保留策略处理，测试不把已签通知本身视为审核结果。

## CM-03P 阿里云增强版点播终态通知 {#aliyun-video-callback}

新增严格解析：签名验证拒绝重复 Content-Type，接收、延期关联及 Worker 共用 CallbackForm，拒绝损坏的百分号转义和无效 UTF-8，不用替换字符参与签名校验。此增量未编译、未验收，原三库记录不覆盖。待实测原始无效字节、编码无效字节、截断转义、重复请求头、合法 %2B 与空格的签名及处理结果。

阿里云 Green `2022-03-02` 点播提交可选固定 HTTPS 地址和版本化 Seed，发送原 ACS3 签名下的 `callback`、`seed` 和 `cryptType=SHA256`。Webhook Client 处理 UTF-8 表单的 `checksum`、`content`，按主账户 UID、Seed 和原始解码内容比较校验和。原任务查询仍使用已固定的审核配置。处理中或排队通知不提前查单，带任务 ID 的终态可延期关联并提前触发一次查询。相同表单正文复用摘要去重；轮换 Seed 产生不同校验和时会有独立收件记录，任务级确认仍只触发一次。 [增强版视频 API](https://www.alibabacloud.com/help/en/content-moderation/latest/video-moderation-enhanced-api) · [表单及校验和示例](https://www.alibabacloud.com/help/en/content-moderation/latest/enable-callback-notification)

基线为 `d31032e98` 的隔离源码叠加至 `25a960a90` 的审核改动，Rust 1.94.0。SQLite、PostgreSQL 18.7、MySQL 8.4.13 各实发两次原版 MP4 的 ACS3 提交和一次认证查单。真实 HTTP、Artisan 和独立 Worker 回归提前回调、旧 Seed、新 Seed 重签、Unicode／加号和分隔符、缺值及重复值、错误主账户 UID、错媒体类型、拒绝篡改、不同账户、迟到和重复任务号。被截获的未经确认的通知未影响审核，认证流程仍判定部分覆盖。原仅查询路径、腾讯云与 Sightengine 回调、包 3 个契约与仅独立特性编译、两项严格 Clippy、修改范围格式及三语站点验收通过。

生产账号的增强版服务、公开 HTTPS 通知和真实原文结构继续按 CM-04 验收。首轮修正了替身的 nonce 记录、媒体类型反例及轮换后的表单摘要预期。

## CM-03Q Hive 无签名查单提示 {#hive-lookup-hint}

Hive 的公开模型任务 API 提供任务号与项目编号的完成通知。按 Webhook Client 无签名提示流程接收。具名入口使用 `moderation-hive-hint` 与 `HiveLookupHint`，固定应用、租户、项目和完整配置修订，要求该修订启用认证 V1 查询。接收时验证项目和任务归属，仅在原任务已确认且唯一时登记最小提示。独立 Worker 再验证同一范围及修订，在共享审核库写一次提示引用并使原查单到期。经认证的查询沿用原预算和覆盖门禁。新增迁移将提示和已签确认引用分别存放，收件库、队列和验证记录只保存必要元数据。 [Hive 异步回调](https://docs.thehive.ai/reference/submit-a-task-asynchronously) · [认证查单](https://docs.thehive.ai/reference/get-task-summary) · [通用提示接口](../webhooks/unverified-hints.md)

基线为 `d31032e98` 的隔离源码叠加审核变更至 `987e139a9`，Rust 1.94.0。SQLite、PostgreSQL 18.7、MySQL 8.4.13 各实际送审两次私有 S3 MP4，原任务 ID 在两租户重复。各库通过 19 次真实通知 HTTP、两个独立提示 Worker 和一个认证查询 Worker，验证早到、未知项目及任务、数组、假签名、413、限额、重复提示和终态。只登记原租户已确认任务，关联归属及查询时机复验通过，记录和队列无原文、转录和远端任务号。认证查单仍为部分覆盖，无放行结论。已跑阿里云、腾讯云、Sightengine 带签回调和 Hive 点播回归，修改范围格式、包与应用严格 Clippy、包契约、仅独立包编译及三语站点验收通过。首轮过大正文的夹具改按实际 413 复验。

正式 Hive 项目的跨版本授权、公开网络和跨物理主机仍待实机核验。早到且收件时尚未登记的无签名提示直接确认接收，由原定时查询继续覆盖。

## CM-03R 固定多项必检的复合审核 {#review-groups}

新增 `VideoReviewGroupRequest` 与 `ModerationStore::stage_video_group`。同一应用／租户、意图、内容修订和对象版本显式绑定 2–8 个不同的配置修订。父记录只保存有界、有序的检查引用，父记录与所有独立审核及点播检查使用同一短事务写入和同一数据库时钟。检查沿用原租约、队列、查单和证据保存。重复相同请求重用原组，改变检查顺序、修订或素材返回冲突。读取时核对整组引用、归属、对象和时间。状态和结论从持久子结果推导，只在所有必检均成功且覆盖完整时给出结论，优先级为 Block、Review、Allow。应用继续负责绑定当前内容修订的发布授权。

参考固定 Laravel 的批次成员、数据库事务与领取边界。审核工作可沿用原调度，领域完成以供应商检查及覆盖为准。 [固定 Batch](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Bus/Batch.php) · [固定数据库批次存储](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Bus/DatabaseBatchRepository.php)

隔离源码基线 `d31032e98`，叠加审核改动至 `7bb3ac626`，Rust 1.94.0。SQLite、PostgreSQL 18.7、MySQL 8.4.13 各用真实 HTTP、Artisan、16 次独立 Worker 检查四类结果，提供视觉、语音和 OCR 的自定义模拟驱动。每库八个并发 HTTP 重用同组，强制第二项数据库写入拒绝确认父及第一项均回滚。覆盖数据顺序／素材冲突、跨租户及应用、迁移回滚保护、部分结果、只完成第一项以及 Allow／Review／Block。单检查旧契约三库回归，Hive 提示、3 项包契约、格式、包和应用严格 Clippy、关闭 Webhook 特性及三语构建和 Chrome 通过。夹具按框架的原生查单时间等待最短配置间隔后复验。

复合状态采用现有单项记录的汇总。父级取消或人工决定的持久写回、迟到诊断、共享账户预算及真实供应商对同一内容的完整模态覆盖继续验收。

## CM-03S 点播检查本地取消及远端回执 {#review-cancellation}

`VideoReviewService::cancel` 使用数据库时间和版本在短事务冻结一项待处理或进行中的审核。截止时间已到则标记过期。取消后停止自动提交和查单；事务外仅用原配置对已确认的任务发起一次远端停止。新增 `provider_cancellation()` 保存尚未确认、任务号未知、不支持、原配置不可用、拒绝或确认等结果。进程中断保留本地终态和未确认结果。复用[原点播停止协议](#sightengine-video)及既有账号隔离。回归发现此前领取仅看子检查的 Ready 状态，现同时要求父审核处于可运行状态，过期、取消及其它已结束状态均不能再次送审。

隔离源码基线 `d31032e98`，叠加审核变更至 `52082f4f0`，Rust 1.94.0。SQLite、PostgreSQL 18.7、MySQL 8.4.13 各有真实 HTTP、Artisan 及独立 Worker，访问真实私有 S3 版本并向隔离替身发出五次送审、一次查单和三次停止请求。七个并发取消只发一次停止。暂扣送审／查单响应再取消，后续到达的响应不改变本地状态。覆盖未发任务、无停止能力、配置缺失、供应商拒绝、截止时间、进程中断、跨租户、定时恢复跳过及迁移回滚保护。送审、查单预算、单项存储及复合审核回归、3 项契约、包及应用严格 Clippy、关闭 Webhook 特性、格式与三语 Chrome 通过。

本轮冻结单项点播检查。父级原子取消、人工决定、迟到供应商结果的单独诊断和实机停止继续核对。

## CM-03T 同一事务取消复合审核 {#group-cancellation}

沿用 CM-03S 的单项冻结、数据库时钟及远端停止回执。服务在同一短事务内按版本冻结全部尚未结束的必检项。任一项被其他进程改写时整个事务回滚并重新读取，竞争持续时明确返回冲突。已完成的必检项保留其证据。只有成功提交冻结的进程可尝试远端停止，已取消的复合审核无自动发布结论。

在 `d31032e98` 隔离快照上叠加已验收审核实现及本批改动。SQLite、PostgreSQL 18.7、MySQL 8.4.13 分别用真实 HTTP、Artisan 和 21 个独立 Worker 验证 8 个请求并发落单和 8 个请求并发取消。用数据库约束注入第二个子项写入失败，确认第一个子项也回滚；验证原成功证据保留、完成组重复取消无副作用及旧队列任务无法重开。SQLite 再跑单项存储和远端取消回归。包及应用严格 Clippy、包契约测试、关闭回调 feature 的编译、三语文档构建与 Chrome 检查通过。

本批在隔离应用内验证复合审核，无真实供应商的多项远端停止凭据。人工决定、发布授权与迟到诊断继续验收。

## CM-03U 人工裁决与内容修订发布门禁 {#review-decision}

单项及复合审核共用追加式人工裁决记录。修订 0 为完整必检覆盖所得的自动结论，持久记录从修订 1 开始。应用鉴权后提交预期的决定修订，数据库唯一索引仲裁并发写入。操作者、理由和数据库时间单独保存，自动评估及其证据保留。有效决定绑定应用、租户、审核单元及内容 ID／修订，发布接缝由应用结合当前内容、状态和决定修订使用。

在 `d31032e98` 隔离快照上叠加已验收审核实现及本批改动。SQLite、PostgreSQL 18.7、MySQL 8.4.13 用真实 HTTP、Artisan 与 22 个独立 Worker 验证 8 个并发人工裁决只有 1 个提交，旧裁决返回冲突，未授权请求被拒绝。人工允许改判阻止后，旧决定及旧内容修订的发布请求返回 403。验证审核组与单项决定隔离，未完成或覆盖不足时无决定，旧任务重跑不覆盖人工裁决，迁移拒绝移除已有裁决。SQLite 复验存储和单项取消。包和应用严格 Clippy、契约测试、关闭回调 feature 的编译以及三语文档构建和 Chrome 检查通过。

HTTP 发布入口是隔离应用消费者。生产应用持有内容、删除状态及审核对象的选择，并在自己的写入边界协调内容与裁决变更。迟到供应商结果的单独诊断和真实供应商验收继续推进。

## CM-03V 按供应商 Retry-After 延后查单 {#query-retry-after}

按 [RFC 9110 §10.2.3](https://www.rfc-editor.org/rfc/rfc9110.html#section-10.2.3) 与 [RFC 6585 §4](https://www.rfc-editor.org/rfc/rfc6585.html#section-4)，在 HTTP 429／503 查单响应上读取等待秒数或 HTTP 日期。复用 Webhook 出站原有解析与时钟计算，提到 HTTP Client 供两个包调用。四家内置视频驱动沿用原错误分类，扩展驱动可实现可选的 `query_video_with_retry` 提供时间提示。异常或多值响应头走原退避。数据库持久期限与尝试次数仍优先，供应商等待时间只延后本地计划。签名回调和无签名查单提示共用的存储更新可保存接收引用，保留未来的供应商等待时间。

在 `d31032e98` 隔离快照叠加已验收实现及本批改动。SQLite、PostgreSQL 18.7、MySQL 8.4.13 用真实 HTTP、Artisan 与独立 Worker 验证秒数、日期、畸形值、重复响应头、审核截止、独立进程重读以及 Sightengine 签名回调前后等待时间和 Scheduler 门禁。SQLite 另通过三家点播、两家国内回调、Hive 查单提示、存储迁移、取消、复合裁决和 Webhook 出站重试回归。HTTP Client 解析测试、两个包及隔离应用严格 Clippy、12 个包测试、关闭回调 feature 的编译、三语文档构建及 Chrome 检查通过。

本批等待时间由隔离 HTTP 供应商返回。真实供应商节流、共享账户速率及远端在途上限仍有独立验收项。

## CM-03W 跨进程共享点播账户速率 {#account-rates}

沿用 [固定 Laravel RateLimited](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Queue/Middleware/RateLimited.php) 的限额与延迟职责，以及 [Webhook 出站数据库额度](../../../../vendor/openrust-webhook-server/src/limits.rs) 的短事务和固定窗口。审核必须覆盖直接服务调用和队列入口，速率额度放在同一数据库领取事务。以应用、驱动、账号和操作区分计数，租户及配置修订共享账号额度。当前窗口耗尽时持久化下一次可领取时间，保留原截止时间和查单次数。竞争输掉领取或同一事务失败时撤销本次扣额，数据库不可用和非法限额明确报错。

在 `d31032e98` 隔离快照叠加已验收实现及本批改动。SQLite、PostgreSQL 18.7、MySQL 8.4.13 分别实测 HTTP、Artisan、独立 Worker 与隔离供应商 HTTP。8 并发请求只为同一检查占一次额度；两个租户、两配置修订竞争共享提交和查询窗口。隔离应用及独立账号仍获各自额度。验证窗口重开、限额查询不消耗任务查询次数、缺共享表禁止发送、非法配置、注入第二次数据库写入失败撤销全部变化。每库实际 6 次供应商提交、2 次查询。SQLite 的既有存储、取消、复合裁决、Retry-After、数据库和 Redis Scheduler 回归通过。包及应用严格 Clippy、3 项包契约、关闭回调 feature 的编译、三语文档构建和 Chrome 检查通过。

本批为持久点播账户计速。直接驱动调用、实际供应商账号额度、账户远端在途租约及独立物理主机验收各有自己的边界。

## CM-03X 按远端任务生命周期保留在途名额 {#account-in-flight}

沿用 [固定 Laravel WithoutOverlapping](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Queue/Middleware/WithoutOverlapping.php) 的共享租约与到期思路。此处按账号维护有限个远端任务名额，复用送审速率记录的事务锁。领取、计速与登记名额同提交；容量已满时只保存下次领取时间。已受理和失联未知都持续占用。远端确认结束、拒绝受理或确认停止时释放；无法确认则等原截止时间。旧版任务未保存可跨租户核对的在途账号键，迁移拒绝接管仍可能活跃且未到期的旧记录。

在 `d31032e98` 隔离快照上叠加既有实现及本批改动。SQLite、PostgreSQL 18.7、MySQL 8.4.13 分别用真实 HTTP、Artisan、独立 Worker 及保留私有版本的隔离供应商，竞争 2 个名额。验证提交响应后的持续占用、查单进行中、查单确认结束、停止确认、远端拒绝停止、派发后进程中断并从旧提交租约转 Unknown、原期限到达后回收、拒绝受理释放、活跃旧记录禁止迁移和禁止回滚。每库实际 6 次提交、2 次查单及 3 次停止请求。SQLite 另通过既有取消、账户限速、存储、复合裁决、查单退避和回调关联回归。包及隔离应用严格 Clippy、3 个包契约、关闭回调 feature 的编译、三语文档与 Chrome 检查通过。

租约是本地有期限的供应商任务占用记录。真实供应商承诺的远端活动上限、真实停止结果与物理集群部署仍需独立验收。

## CM-03Y Sightengine 短视频语音 {#sightengine-short-speech}

固定 [官方语音模型](https://sightengine.com/docs/audio-moderation-model) 与 [短视频 API](https://sightengine.com/docs/moderate-stored-video) 所列 `audio-moderation`、`audio_categories` 和 `video/check-sync.json`。复用版本化私有 URL、固定凭据、送审领取、账号速率和在途租约。应用把核实的时长与确切对象版本一起落库，缺少时长或达到 60 秒时拒绝送审。具名语音检查由 Worker 保存一次请求的终态。保留输出类别、严重程度与毫秒证据，识别匹配原文与供应商 URI 均省略。无音轨覆盖、无效证据和其他必检模态尚无结果时均无发布许可。

在 `d31032e98` 隔离快照叠加既有实现及本批改动。SQLite、PostgreSQL 18.7、MySQL 8.4.13 分别用真实 HTTP、Artisan 与独立 Worker，实际访问私有 SeaweedFS 的两个固定对象版本。各库供应商协议替身收到 8 次 POST，未出现查单 GET。覆盖静音素材、干净结果、有风险的毫秒证据、重复类别、越界时间、同意图时长变更、复合必检、提前取消后迟到的成功响应及 HTTP Client 事件脱敏。现有 Sightengine 异步视频、存储、复合审核、退避和远端租约回归通过。包及应用严格 Clippy、3 项包契约、关闭回调 feature 的编译、三语文档构建和 Chrome 检查通过。

本批验证短视频语音协议和应用消费者。长视频分段、同一实际素材的画面／OCR 完整性、账号开通和效果仍需验收。

## CM-03Z 已隔离的迟到供应商结果诊断 {#late-video-notices}

送审接收成功、已确认的查单终态以及验签回调在迟到时可写入独立诊断。按应用、租户、审核及来源保留首次观察，单审核最多三条。只记录当时状态、数据库时间，以及可选的 Webhook Client 接收引用。以固定审核与检查身份关联，原始供应商响应、媒体地址、任务标识和密码均省略。诊断不改变审核、裁决或发布许可。

在 `d31032e98` 隔离快照叠加既有实现及本批改动。SQLite、PostgreSQL 18.7、MySQL 8.4.13 用真实 HTTP、Artisan 和独立 Worker 验证取消后的迟到送审和查单、跨租户及跨应用读隔离、已验签迟到回调、无效签名拒绝、独立重复回调只保存首次引用及迁移回滚保护。SQLite 另验提交失联转 Unknown 之后返回、短视频迟到终态、正常签名回调提前关联和 Hive 未验签提示。包及应用严格 Clippy、3 个包契约、关闭回调 feature 的编译、三语文档构建和 Chrome 检查通过。

删除后保留短期关联和生产接收、清理边界继续验收。

## CM-03AA Sightengine 长视频的语音分段覆盖 {#sightengine-speech-segments}

沿用 [官方短视频语音接口](https://sightengine.com/docs/audio-moderation-model) 和已有审核组。接受应用已核实的原素材版本和 2–64 个固定片段版本。按原时间线校验完整覆盖，允许有上下文重叠，拒绝间隙、不可确认版本、重复素材、失序和达到 60 秒的片段。已选语音配置、片段和顺序随原审核运行。存储复用现有主子事务，原有复合审核读写保持兼容。所有片段具备必检证据后，应用才可使用绑定原内容修订的审核组决定。片段证据通过原时间窗口定位。

在 `d31032e98` 隔离快照叠加既有实现及本批改动。SQLite、PostgreSQL 18.7、MySQL 8.4.13 以真实 HTTP、Artisan 与 Worker 分别验收 70 秒音视频、两个有重叠的实际私有对象版本和原素材。使用 FFmpeg 工具生成验收素材，按 ffprobe 实测时长落单。每库四次请求只发送片段，验证证据绝对时间、缺音轨、失败发布、人工裁决、隔离、计划损坏、幂等冲突，以及 64 项登记和 65 项拒绝。SQLite 另通过短视频、存储迁移、复合审核及远端租约回归。包及应用严格 Clippy、3 个包契约、关闭回调 feature 的编译、三语文档和 Chrome 检查通过。

本批消费应用生成的可信片段。应用侧自动切片、真实 Sightengine 账号及语言效果、长视频画面／OCR 的全覆盖仍需各自验收。

### Sightengine 音轨证据与发布门禁 {#sightengine-audio-track-coverage}

Sightengine 语音响应报告类别与时间证据，公开协议未提供可核对每条音轨覆盖的标识。基线夹具用 FFmpeg 生成含两条 AAC 音轨的 MP4，ffprobe 确认轨数为 2。旧版在真实 HTTP、Artisan 与私有 SeaweedFS 上收到模拟的干净语音结果后，错误标为完整覆盖并给出 `Allow`。复现结果见 `target/tmp/moderation-speech-track-coverage/reproduction.log`。[Sightengine 语音模型](https://sightengine.com/docs/audio-moderation-model) · [固定素材时长与异步审核](#sightengine-short-speech)

复用应用核实素材时长的方式，由 `StoredMedia::with_video_audio_track_count` 将已核实的轨数绑定到确切对象版本。迁移加入可空的音轨数字段，分段计划同时保存原素材的轨数。确认单轨且收到音频结果时可提供完整语音覆盖。轨数未知或多轨时保留返回的风险证据，覆盖降为部分。已核实无音轨或供应商未返回音频结果时，覆盖为不可用。Sightengine 分段即使每段都已成功，原素材也须具有单轨证据。历史结论在读取时按证据重新判定，保留原始记录和风险证据。

在 `cab874036` 隔离快照上使用 Rust 1.94.0 的 macOS ARM64 应用。SQLite、PostgreSQL 18.7 与 MySQL 8.4.13 分别通过短片、长片及存储三组测试，实际运行 HTTP、Artisan 和独立数据库队列 Worker。覆盖双轨拒绝放行、未知轨数、无音轨、单轨兼容、双轨风险证据、音轨数幂等冲突、旧结果和旧分段计划的发布门禁。三库复验迁移、空库回滚再迁移、保留已发布的自定义迁移，以及有音轨证据时拒绝删除字段。

素材由隔离的 SeaweedFS 私有桶提供，音轨和生成时长由 FFmpeg 与 ffprobe 验证。包的三项公开契约测试、包与应用严格 Clippy、全工作区格式、三语构建及根路径与 `/docs/` 下的浏览器复验通过。临时实例及源码快照已清理。厂商响应由本地协议夹具提供，实际厂商的多轨处理、字幕和语言效果仍须用授权账号与样本验证。

## CM-03AB 内容修订撤回发布授权 {#revision-withdrawal}

应用鉴权后按准确的应用、租户、内容 ID 和修订撤回发布授权。数据库只保存加范围的登记摘要和首次撤回时间。人工裁决追加和撤回争用同一短事务锁。撤回后，无论原结论来自哪一个单项、审核组或人工修订，发布接缝都返回无有效决定。原评估保留供审计，新内容修订使用独立门禁。

在 `d31032e98` 隔离快照叠加既有实现及本批改动。SQLite、PostgreSQL 18.7、MySQL 8.4.13 用真实 HTTP、Artisan 和 30 个独立 Worker 分别验收 8 次并发撤回、撤回与人工裁决竞争、跨租户隔离、旧发布决策 403、撤回后旧检查完成仍拒绝发布，以及新修订完整覆盖后独立允许发布。已保存裁决及原评估继续可读，带撤回记录的迁移拒绝回滚。SQLite 另验存储、取消、迟到诊断与长视频分段。包及隔离应用严格 Clippy、3 个包契约、关闭回调 feature 的编译、三语文档构建和 Chrome 检查通过。

撤回控制持久化发布权限，业务删除和数据保留由应用协调。物理清理、保留短期回调关联、到期清除及真实供应商边界继续验收。

## CM-03AC 清理已撤回审核及短期回调关联 {#withdrawn-review-purge}

参考 [固定 Laravel pruning 文档](https://github.com/laravel/docs/blob/960eedf0911155ad16326ade49c0ea5d18eda0b8/eloquent.md#pruning-models) 的显式清理入口。已撤回、终态的单项或复合审核可在同一事务清除证据、人工决定与诊断。子项随所属审核组处理。保留 60–604,800 秒的范围化供应商任务摘要，验签后的迟到回调在保留期内可确认并结束，未验签提示不推进任务。到期摘要由 `moderation:prune-tombstones` 分批删除。内容修订保持撤回，新建旧修订审核被同一事务锁阻止。

在 `d31032e98` 隔离快照叠加既有实现及本批改动。SQLite、PostgreSQL 18.7、MySQL 8.4.13 用真实 HTTP、Artisan 和独立 Worker 分别验收 8 并发清理、第二子项注入失败时全组回滚、单项直删防止孤儿、既有裁决清除、跨租户隔离、旧排队任务消费、签名回调保留期及过期后延后。核对清理上限、过期前保留、迁移回滚门禁和旧修订禁发布。SQLite 另验时长／分段、原接收、回调与取消。包及隔离应用严格 Clippy、3 项包契约、关闭回调 feature 的编译、三语文档构建和 Chrome 检查通过。

原素材和业务数据由应用保留策略处理。Webhook Client 接收载荷使用其自己的清理命令。真实供应商重试时段、跨物理主机与部署保留政策继续验收。

Windows x64、Rust 1.95.0 补验 Hive 点播 V1 查单的跨页状态不一致。第一页返回完整 64 条，第二页转为处理中，应用在真实 HTTP 入口返回 502 Protocol，两个请求偏移分别为 0 和 64。使用本地 Hive 协议夹具、FFmpeg 9.1、SeaweedFS 4.53、HTTP、Artisan 和独立 Worker。PostgreSQL 18.7 与 MySQL 8.4.13 首轮通过。SQLite 首轮在送审阶段返回提交结果未知，独立重跑整组通过。日志位于 target/tmp/moderation-win-02f9871d9/moderation-hive-later-page-*.log。

Windows x64、Rust 1.95.0 补验 Hive 分页异常的持久审核结算。独立 Worker 查询偏移 0 和 64，后续页返回处理中时，审核终态为 Failed，诊断为 protocol。本次计为一次查单，无下次查询时间、审核决定或评估。独立 Artisan 进程重新读取的结果一致。SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 的本地协议夹具均通过，日志位于 target/tmp/moderation-win-02f9871d9/moderation-hive-worker-page-*.log。

Windows x64、Rust 1.95.0 补验复合审核必检子项的完成顺序。覆盖不足的子项先失败时，父审核立即进入 Failed，另一必检项仍为 Pending。发布门禁不给出裁决，人工写入 Allow 返回 409。另一项随后通过时，父审核继续保持失败且无决定。SQLite、PostgreSQL 18.7、MySQL 8.4.13 的复合审核 HTTP、Artisan、独立 Worker 夹具均通过。日志位于 target/tmp/moderation-win-02f9871d9/moderation-group-failure-order-*.log。

Windows x64、Rust 1.95.0 补齐复合审核的显式取消。父审核因必检项失败已进入 Failed 时，仍可在同一事务冻结其他处于 Pending 或 Running 的检查。三库 HTTP、Artisan 和独立 Worker 验证运行中的子项被取消，原失败证据保留，旧查询任务无法重开，重复取消返回相同结果。SQLite、PostgreSQL 18.7、MySQL 8.4.13 的复合审核夹具及三语文档内容检查通过。日志位于 target/tmp/moderation-win-02f9871d9/moderation-cancel-failed-group-*.log。

Windows x64、Rust 1.95.0 补验已撤回修订的复合审核清理。一个子项仍在运行，另一个仍待处理时，清理请求返回 HTTP 409 ReviewConflict。重新读取的审核记录保持一致，任务关联摘要数量没有变化。两个子项随后仍可由独立 Worker 处理，已撤回修订的发布门禁继续拒绝。SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 的整组验收均通过。日志位于 target/tmp/moderation-win-02f9871d9/moderation-purge-active-*.log。

Windows x64 九扩展 Release 候选 `d50065ec2` 在独立 SQLite 副本通过 `moderation:prune-tombstones` 验收。指定租户以每批两条运行三轮，按到期时间从早到晚清理 2、1、0 条，保留未到期和其他租户的记录。上限 0 和 1001 均被拒绝，相关记录保持原样。首轮夹具使用了短 ID，改用符合存储契约的 64 字符摘要后通过。证据见 `target/tmp/native-win-d50065ec2/tombstone/verify.log`。

同一 Windows x64 制品连接隔离的 PostgreSQL 18.7 和 MySQL 8.4.13，以独立 Artisan 进程执行迁移及 `moderation:prune-tombstones`。两库均拒绝上限 0 和 1001，三轮按到期顺序清理 2、1、0 条。直接查询两库核对每轮保留的记录，包括未到期摘要及其他租户的到期摘要。两个夹具均已清理。证据见 `target/tmp/native-win-d50065ec2/tombstone/verify-{pg,mysql}.log`。

同一 `d50065ec2` Windows x64 制品在 SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 上复验并发清理。每轮四个独立 Artisan 进程在同一应用和租户下运行 `moderation:prune-tombstones --limit=2`。每个进程报告 0 至 2 条，逐轮报告合计与实际删除量一致，11 条到期记录均按到期顺序移除。清空后并发重跑均报告 0，未到期记录、其他租户及其他应用的到期记录均保留。脚本及 `concurrent-{sqlite,pg,mysql}.log` 位于同目录。验收使用同主机进程和隔离数据库，供应商真实回调仍按 CM-04 验收。

原生 Windows x64 九扩展候选 `d50065ec2` 在隔离 PostgreSQL 18.7 和 MySQL 8.4.13 上通过内容审核回调关联墓碑的迁移验收。未到期墓碑使清理报告 0，并阻止指定迁移回滚。两库逐项核对墓碑及迁移账本。夹具回拨到期时间后，Artisan 清理一条墓碑，随后回滚只移除墓碑表及对应迁移记录。重新迁移建成空表并恢复原账本，复跑报告无待迁移项。日志位于 `target/tmp/native-win-d50065ec2/tombstone/verify-rollback-*.log`。

同一 Windows x64 候选在独立 SQLite 实例补验两个租户的到期墓碑。两个墓碑均到期时，Artisan 仍拒绝回滚。清理第一个租户后，第二个租户的墓碑继续阻止回滚，两次拒绝均保留原迁移账本。两个租户分别清理后，指定迁移成功回滚并重建空表，原账本恢复，复跑无待迁移项，SQLite 完整性检查通过。日志见 `target/tmp/native-win-d50065ec2/tombstone/verify-rollback-sqlite.log`。

复用冻结提交 `6a7874a3c` 的九扩展 Release 镜像，在 Windows x64 Docker Desktop 的 Linux ARM64 仿真环境中补验并发清理。从空 SQLite 执行 58 项迁移。每轮四个独立 Artisan 容器各最多清理两条，三轮按到期顺序共移除 11 条到期墓碑，命令报告合计与数据库删除量一致。未到期墓碑及其他租户、其他应用的到期墓碑均保留，清空后并发重跑全部报告零条。日志见 `target/tmp/goal-extension-linux-current-release/moderation-tombstone-arm64.log`。真实供应商回调和跨物理主机验收仍按 CM-04 跟踪。

同一 Linux ARM64 候选在独立 SQLite 库补验迁移回滚门禁。两个租户均有到期墓碑时，回滚被拒绝。仅清理第一个租户后仍拒绝，两次均保留墓碑和迁移账本。分别清理两个租户后，指定回滚只移除墓碑表及对应迁移记录。重新迁移恢复空表和原有 58 项账本，重跑无待迁移项，SQLite 完整性检查通过。首轮夹具沿用了后来调整过的 Windows 包路径，导致迁移被跳过。改用冻结镜像登记的路径后全轮通过。日志见 `target/tmp/goal-extension-linux-current-release/moderation-tombstone-rollback-arm64.log`。

同一 ARM64 仿真候选在隔离 PostgreSQL 18.7 和 MySQL 8.4.13 上各完成 58 项迁移。先清理第二个租户的到期墓碑。第一个租户未到期的墓碑仍保留，清理返回零，指定回滚失败且保留原迁移账本。夹具将剩余墓碑设为到期后，清理返回一条，指定回滚只移除墓碑表及相应记录。重新迁移在两库都恢复了空表和完整账本，重复执行无待迁移项。两套数据库容器和隔离网络均已回收。日志见 `target/tmp/goal-extension-linux-current-release/moderation-tombstone-rollback-arm64-{pgsql,mysql}.log`。

在 Windows x64 Docker Desktop 上，用 `d0608dddd` Linux AMD64 九扩展 Release 镜像和两份独立 SQLite 库复验墓碑清理与回滚。四个并发 Artisan 进程每轮各最多清理两条，三轮按到期顺序共移除 11 条，未到期墓碑及其他租户、其他应用的墓碑均保留。再次并发执行全部报告零条。另一个库的指定迁移在任一租户仍有墓碑时拒绝回滚，并保留迁移记录与数据。分别清理两个租户后，指定回滚成功，重新迁移建成空表并恢复全部 58 项记录。重跑无待迁移项，SQLite 完整性检查通过。脚本及日志见 `target/tmp/worker-release-linux-amd64/tombstones/`。
