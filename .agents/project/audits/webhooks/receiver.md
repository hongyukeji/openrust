# Webhook 手动接收与原文持久化批次

<a id="2026-12-22-business-snapshot-ordering"></a>
## 2026-12-22 业务快照顺序与事务回滚

从 `8f03ef874` 接续。固定 Spatie 的 [ProcessWebhookJob](https://github.com/spatie/laravel-webhook-client/blob/ff886d1bae33d35ad98b6c91403f280df158129d/src/Jobs/ProcessWebhookJob.php) 将业务处理交给调用方。单调快照版本门禁是本仓现有公开契约，按三语教程在同一个业务事务内验证 `WebhookVersionTable`、`advance_version` 和业务投影。

- 在隔离数据库实写订单投影，验证同版本的两条不同快照竞争时仅提交其中一条，旧版本不覆盖已经持久化的正文。同时提交不同版本后，最终业务内容与最高版本一致。
- 写入新版后以真实主键冲突触发业务错误，回滚后检查原快照仍在，随后可提交低于失败版本而高于已提交版本的快照。既有范围隔离、非法版本、回滚保护和清理检查继续执行。
- WSL2 Ubuntu 24.04、Rust 1.99.0。守卫 `project-webhooks` 下运行 `cargo test --locked -p openrust-webhook-client --test ordering`，SQLite 通过。使用同一测试制品及 `scripts/fixtures/mysql_acceptance.py`、`scripts/fixtures/postgres_acceptance.py`，MySQL 8.4.13 和 PostgreSQL 18.7 各通过 1 项。
- 同一候选使用独立清单 `--features webhook-tls --test webhook_protocol`，设置 `WEBHOOK_HINTS_ONLY=1` 并按 `--exact routes::sqlite routes::mysql routes::postgres` 运行接收端 3 项，406.59 秒全部通过。覆盖真实 HTTP、Artisan 和独立 Worker 的重复投递、处理超时、到期恢复、清理及范围隔离。第一次宽过滤在应用编译时停止，正式复测只包含列出的三项。
- 定向严格 Clippy 和守卫 `--final-checks` 通过。全仓格式耗时 64.34 秒，全仓严格 Clippy 耗时 705.13 秒。临时数据库夹具已回收。

守卫输出见 `target/tmp/t93l/project-webhook-{order,order-databases,hints,final}.log`。跨主机和托管后端的恢复条件在[真实服务待办](../../todo.md#external-acceptance)单独登记。

## 2026-12-18 请求快照拒绝观测

默认 `WebhookController` 在快照构造失败时派发一条脱敏 `WebhookReceiptObserved::Rejected`（已启用观测时），原 HTTP 状态保留；无需先构造验签、存储或派发适配器。回环 HTTP 用例验证嵌套挂载保留原始路径、查询大小写、重复参数和原始 POST，虽然路由通过覆盖头匹配 PUT。内核消费者覆盖 414、431、413、带流读取上限的 413 及有效请求，拒绝不验签、不存储、不派发；手动 Processor 的目标、请求方法及正文上限走相同分类。`openrust-webhook-client` 的 `contracts`、`factories`、`processor`、`provider` 合计 40 项通过（macOS，Rust 1.100.0）。

## 请求快照与读取失败

2026-12-17 `cargo test --locked -p openrust-webhook-client --test contracts` 六项通过，签名向量核对克隆快照共享原始正文，原请求释放后仍能独立验签。工作区格式和严格 Clippy 通过。

使用[拓扑验收](topology.md)的 Redis、S3 联合制品运行 `tests/webhooks_acceptance.py <binary>`。配置缓存前后手动入口与默认控制器均对未传完的正文返回 408。超限请求通过 `Expect: 100-continue` 预检得到 413，避免服务端提前拒绝导致写端断管。二进制、JSON、表单及 multipart 原文验签通过。另见[共享附件回放](topology.md)与[审核回调](../content-moderation/README.md)。

## 领取前的重复失败

2026-12-17 在 SQLite 复现相同提示回执被复制到另一队列，重复任务耗尽次数后抢先将 `pending` 改为 `failed`。失败回调现在只收尾 `running` 且领取摘要匹配的记录。未领取提示仍由有效投递领取，过期后由恢复命令收尾。

按下节命令构建联合应用，设置 `WEBHOOK_HINTS_ONLY=1` 运行 `tests/webhooks_routes_acceptance.py`。SQLite、MySQL 8.4.13、PostgreSQL 18.7 各通过 12 个真实 HTTP 请求、14 次 Worker。重复失败写入 `failed_jobs`，原任务仍可领取并完成。持有者超时、领取转移后迟到超时、已完成记录、恢复与清理并发均通过。工作区格式和严格 Clippy 通过。

## 2026-12-17 三库接收与提示任务

macOS 在 `330083369` 和 `26ec4ecdc` 上通过构建守卫编译 `cargo test --locked -p openrust --features webhook-client,webhook-server --test webhooks_app --no-run`，用输出的可执行文件运行 `python3 -B tests/webhooks_routes_acceptance.py <binary>`。SQLite 设置 `TEST_SMS_SQLITE=1`，MySQL 8.4.13 和 PostgreSQL 18.7 分别使用 `tests/mysql_acceptance.py` 和 `tests/postgres_acceptance.py` 隔离实例。三个完整流程均退出 0，公开路由部分各 148 个真实 HTTP 请求、89 次独立 Worker。另验签名去重、延期唤醒、进程终止及接管、私有附件、防篡改、保留期、跨数据库补派和授权重放。JSON 与二进制大正文通过 `Expect` 读取 413。

设置 `WEBHOOK_HINTS_ONLY=1` 可单独复跑提示任务。三库分别通过 12 个 HTTP 请求和 13 次 Worker。按实际 jobs 记录复算领取摘要，核对跨队列重复、登记后过期、撤销、核对异常、任务替换和终态保护。真实超时写入 failed_jobs，持有者收尾为 failed，转移领取后仍为 running，已完成记录保持 completed。Artisan 验证查单字段脱敏、跨范围隔离、宽限、预演、限批、幂等和清理。SQLite 完整流程后单独补跑三种超时。仍需独立核对提示恢复与清理并发、跨主机共享后端和托管存储。

`4e41f71dc` 在三库使用 `WEBHOOK_HINTS_ONLY=1` 补验两个恢复进程与两个清理进程同时处理八条提示。清理合计八条，恢复计数不超过八条，再执行均为零，运行宽限、未到期和其他范围记录保留。

## 早期开发记录

WH-00：HintJob 的 handle/failed 共用连接名、队列名、记录 ID、尝试次数的 JSON 元组摘要，消除分隔符歧义，Receipt 仍仅含 id 与 revision。tests/webhooks_routes_acceptance.py 按首次 jobs 记录独立计算预期 SHA-256；未运行。

新增 WebhookHint::expires_at() -> i64。PendingHint 仅供入队，Worker 从写库恢复原始 Unix 秒截止时间，队列 Receipt 仍只有 id 和 revision。消费者为 HiveLookupHint，待三库查单和队列载荷实测。

HintJob 在 is_registered 的全部分支后复核运行资格。领取回读限定 running，资格复查和结果写入共用包含 task_id 和 claim_key 的条件，只有实际写入 failed 的处理结果才触发队列失败。未编译，待三库真实 Worker 核对过期、任务替换与恢复命令并发。

WH-00 领取归属：新增 JobContext::job_id() 可选队列记录标识，普通 ReservedJob 和 Worker 失败回调提供，非保留任务不保证存在。未发布初始迁移 webhook_hints 新增可空 claim_key，已有开发库需重建该测试表或补列。领取绑定队列记录和尝试次数，运行中失败回调只收尾本次领取。待三库重复载荷、超时与恢复验证。

HintJob 在登记通过后复核写库中的范围、配置、修订、ID、任务、running 和有效期，过期只条件更新为 expired，不调用 handle_registered。tests/support/webhooks/app.rs 和 tests/webhooks_routes_acceptance.py 已加入登记期间改写过期时间的 Worker 场景，待 SQLite、MySQL、PostgreSQL 执行及并发终态验证，尚未编译。

DatabaseWebhookStore::inspect_lookup_hint 与 Artisan inspect --lookup-hint 从写库查询提示，按范围和 ID 精确匹配；仅返回 ID、配置、修订、状态、过期时间与收尾资格，未命中返回 null。tests/webhooks_routes_acceptance.py 已补脱敏与收尾前后断言，未编译、未执行。

webhook-client:recover --lookup-hints 复用清理的范围和数据库时间门槛，按过期时间与 ID 限批，写入时复核状态。仅将过期 pending 转为 expired、过期满 60 秒的 running 转为 failed，不派发或删除。tests/webhooks_routes_acceptance.py 已补预览、范围、幂等和清理场景，未编译运行；待三库实测及 Worker 并发终态保护。

接收控制器与手动 WebhookRequest::from_request 使用 body_bytes_with_limit 返回的 Bytes；克隆快照和 ReceiptPayload 重建解析请求时共享正文。附件回放直接移交 read_body 的 Vec，不改变持久化格式、公开 new 和 body 签名。未编译，待真实 HTTP、三库 Worker、内容审核回调核对原文字节、multipart、超时和大小限制。

HintJob 新增终态失败回调，复用领取载荷解析和范围、配置、修订、精确 ID 条件，仅更新 pending / running。新任务启用 fail_on_timeout。tests/webhooks_routes_acceptance.py 已补载荷断言，未执行；真实 Worker 超时、重复失败回调和终态保护仍待三库实测，强杀进程不保证触发回调。

ProcessWebhookHint 新增默认 handle_registered，原实现继续调用 handle，成功视为 Completed。Worker 保留 is_registered 前置复核并按 HintOutcome 区分 completed 与 ignored，错误仍失败。Hive 为实际覆盖方，待验收旧实现和新实现。

控制器和手动 Processor 共用请求目标预算。URL 超过 8192 字节返回 414，原始方法超过 32 字节返回 400，手动入口在验签、验证审计和未验证提示前拒绝。持久化仍独立兜底。未编译、未验收。

## LR-02 控制器请求快照

新增 Error::into_http_error，默认控制器和 tests/support/webhooks/app.rs 的 verify、receive 消费共享错误映射和快照入口；夹具仍单独处理签名无效的 403。tests/webhooks_receiver_acceptance.py 已补 414、431 及无收件、无派发断言。用例尚未运行，不能作为通过证据。

新增公开异步入口 WebhookRequest::from_request(&mut Request, &WebhookConfig)，默认控制器复用该入口，自定义处理器不再需要自行重组 URL 和方法。沿用现有 new / with_uri，不改变手动构造方式。未编译；待以真实 HTTP 比对默认控制器和自定义入口的快照及读取失败路径，包括正文超时传播。

控制器按 get_real_method 保存 HTTP 原始方法，涉及覆盖方法的验签、收件和身份指纹；路由仍按有效方法选择。控制器读取正文前复用 WebhookRequest 请求头预算和存储层完整 URL 上限，超限分别返回 431、414，正文超限映射 413。未编译、未验收。待真实 HTTP 覆盖请求头与表单方法覆盖、边界值、重复头、查询串编码、超限无收件和无派发；不承诺控制器之前的中间件未读正文。

## 范围和固定依据

持续目标中的 WH-00／WH-01／WH-02 局部实现，不关闭任一完整批次。沿用[首批固定来源与许可裁决](README.md#固定来源与采用理由)，Client 固定 `ff886d1bae33d35ad98b6c91403f280df158129d`，复核 `WebhookProcessor.php`、`Models/WebhookCall.php`、`WebhookConfig.php`、`Events/InvalidWebhookSignatureEvent.php`、`Jobs/ProcessWebhookJob.php` 与 Provider。未重新执行 PHP／Composer，Rust 参考行为按固定源码、实际消费者及既有字节向量验证。旧版无可复用的通用 Webhook 包，保留 Pay／Cashier 现有专用通知流程，不混用其事务或表。

源码归档基线 `be4cf61a0a81c62dfbf37682e229c58970f81741`。已用 Git blob 对比确认隔离归档中全部非本批跟踪文件符合该树；`artisan.bat` 只有既定 CRLF 导出差异。验收不包含其后其他对话的认证／Session／New Relic 改动，不宣称整个实时工作树已验。源码及原始日志在 `target/tmp/webhooks-receiver-20261125`，Rust 1.94.0，复用同一持续目标的独占 `target/tmp/driver-extensions/cargo-target`，经 build_guard、locked、增量与正常并发。

## 实现与明确适配

- `WebhookProcessor::new/process` 为公开无控制器入口，`WebhookRuntime` 显式注入 Store、任务派发器与当前应用原生事件 Dispatcher，并支持自定义 Validator／Profile／Response。保留验签→Profile→模型委托保存→清除旧异常→派发→响应顺序。验证返回 false 时先派发强类型 `InvalidWebhookSignatureEvent`；验证器错误不转成无效签名、Hint 或成功响应。Profile 忽略不保存／派发；任何前置错误阻断成功响应。清除旧异常失败也在派发步骤的异常处理范围中，未提前走成功分支。
- 事件保留请求与配置的 Arc 快照，供应用内可信监听器读取；事件没有自动序列化的诊断属性。包不建立跨应用全局事件容器。`VerifiedWebhook` 私有构造，仅由 Processor 在验证与 Profile 通过后创建；`models::WebhookCall` 是可由自定义适配器构造的数据记录，本身不是验证令牌。自定义验证器的可信政策仍由应用负责。
- 模型入口 `store_webhook`、`headers_to_store`、`header_bag`、`headers`、`find`、`save_exception`、`clear_exception` 委托独立 `storage.rs`；SQL、映射及驱动行为不放进模型，业务顺序由 Processor 协调。`WebhookStore` 是扩展接缝，默认 `DatabaseWebhookStore` 复用既有 Connection／Schema／Query；不另建数据库引擎、通用租约服务或全局注册表。
- Provider 注册内置 `CreateWebhookCallsTable`，三库通过真实 Artisan migrate。接收记录保存 UUID、稳定应用／租户 scope、scope 摘要键、配置名／修订、完整请求 URI、method、原文、选择的重复／非 UTF-8 请求头、unix seconds 创建时间及异常。Scope 最多128字节，读取和更新同时按范围与 ID 限定；SHA256 范围键避免 MySQL 默认大小写不敏感排序规则混同不同范围，读回再比较原始范围。Scope 从应用可信上下文取得，不把调用者任意传值当授权。UUID／unix seconds 是当前 Rust 存储表达，不冒充已实现 Eloquent 父类的所有契约或多节点租约时钟。
- 原文及原始头值用已有锁定 base64 0.22.1 编码到跨驱动 long_text，避免重编码正文与非 UTF-8 JSON 损失；base64 不是加密。数据库访问、保留及加密策略仍需后续运维门禁。原文沿用快照16MiB硬上限／配置默认1MiB，持久 URI 最多8192字节，method 最多32字节；还须由 HTTP 入口在读取流时限量。头预算沿用128值／64KiB。
- 头默认不保存；选择列表大小写不敏感，保留重复值，显式字符串 `*` 才表示全头保存。Rust Builder 的 `with_store_headers(&["*"])` 映射到该字符串；配置数组含 `*` 拒绝，避免错误扩大为保存全部敏感头，这是明确严格适配。配置类型／头名／数量错误均拒绝。
- 派发失败保存固定受限诊断，不落任意第三方错误文本／堆栈，诊断保存成功后原错误仍向调用者返回；若诊断保存也失败，则返回该存储错误，保持固定源码的先保存再重抛顺序。手动 save_exception 支持应用脱敏的 JSON，最多8192字节。内存异常字段只在持久更新成功后改变；MySQL 无变化更新返回0时按同 scope 查询存在性，不误报丢失记录。
- `WebhookJobDispatcher` 是明确命名的**派发接缝 trait**，没有占用上游 `Jobs::ProcessWebhookJob` 的名称，也不是该抽象 Queueable Job 的完整移植。实际夹具实现仅把记录 ID 与可信 scope 交给既有 Artisan Queue，独立 Worker 按 ID 读取原记录，不发送密钥／完整模型，不因当前接收密钥变化或旧时间窗过期重新验签。未自动执行任意供应商业务或写入领域状态。

## 实际验收

- Client：原有6项签名／配置契约、Provider1项与新增 Processor10项通过。覆盖成功调用顺序、原文／URI、强类型无效签名事件及请求／配置载荷、验证器错误、有效忽略、存储失败、派发失败持久诊断、清除异常失败、响应失败、重复／非 UTF-8 头选择及自定义验证器仍受正文预算约束。Provider 另覆盖 store_headers 类型／非法头／数量／数组星号拒绝及字符串星号／空列表允许。
- 三语六段文档实际编译消费者及骨架2项通过。三语接收示例真实编译公开 `DatabaseWebhookStore`、`WebhookRuntime`、`WebhookProcessor`，不把其他类型的同名入口算作已实现。
- `tests/webhooks_receiver_acceptance.py`：PostgreSQL 18.7（180007）、MySQL 8.4.13、SQLite 每库18个真实 HTTP 请求、6个独立 Artisan Worker，缓存前后验证无效签名403／有效忽略200／未知配置404／正文超限413均不落可信记录或任务；二进制／带空格 JSON／Unicode 原文、完整 URL 与百分号编码、method／修订、重复及非 UTF-8 头原样回读。Authorization／签名头未选中，不入库；任务只含 ID／scope，不含正文或密钥。不同 scope（包括只有大小写不同）读不到记录。Worker 用不同的当前密钥仍按接收记录工作，jobs／failed_jobs 最终均0。
- 真实临时改名 webhook_calls 使存储不可用，HTTP 返回500，不创建处理任务；恢复表名后继续验收。派发接缝主动失败时保留原记录、返回500并写固定诊断，不伪造确认。模型 save_exception／clear_exception 与重复清除真实执行，超限 JSON 失败后旧值不变。所有这些测试仅操作隔离数据库，不触及开发或正式数据库。
- 首批50个签名 HTTP 请求／Artisan／包发现／配置缓存／重复发布回归在当前二进制重跑通过。workspace／all-targets＋两 Webhook feature 严格 Clippy、全仓 fmt 检查通过；许可证固定检查通过。
- 三语内容检查和文档站构建通过；12个 Webhook 页面（根／子路径×三语×两包）浏览器检查增加接收章节及公开入口验证。保留已有500kB块大小提示，不调阈值掩盖。

首轮失败如实保留：夹具最初把原生 Request URI 误期望为相对路径，真实 HTTP 实为带 host 的完整 URI，修正预期并固定 APP_URL；PG CLI 的尾换行误作计数差异，读取结果规范化后复测；MySQL 无序 SELECT 选中了上一轮已清空异常的记录，改为按前后 ID 集定位本次记录，不依赖查询隐式顺序。另有初始 Rust insert 调用误传单个 Record、未传 &[Record]，编译器拒绝后按现有 Query 契约修复。相关失败日志保留，不以修正预期掩盖实际运行时问题。

## 未闭合与下一批

继续公开 Route::webhooks／Controller、配置依赖工厂和严格类型解析；不把测试手动 Route::post 当公开包路由宏已交付。源宏确实只接受小写 get／query／post／put／patch／delete；组、前缀、同名／多配置、唯一名称、缓存及专用 CSRF 边界还须实测。

模型的解析 payload／form／附件、get_attachments、prunable、Eloquent 父类／trait／覆写、完整发布迁移及正式可注册业务处理 Job 尚未完成；逐类型清单保持 partial／pending。源码复查发现初始声明扫描遗漏带空格 union 的 storeHeaders，已补清单，不以扫描结果代替逐项审计。

接收去重／冲突、持久信任分类、受限 Hint、Deferred、处理状态／租约／代次、提交与派发之间崩溃补偿、恢复扫描、业务事务幂等、清理／Gate／配额及同一实现的双拓扑仍待 WH-03／WH-06／WH-07。当前每个有效重复请求仍会形成独立接收记录，不宣称可靠处理或恰好一次。创建时间来自当前进程，不作为尚未实现的跨节点租约时钟。

发送 Builder、安全连接／SSRF／DNS固定／TLS／代理、持久投递与重试／重放等继续后续批次。远程多主机、交付平台、生产TLS、真实供应商／账号许可仍未验。最终记录见 accepted-public-entries.log、accepted-runtime.log、accepted-docs.log；本批临时应用／隔离数据库与站点生成物已清理，保留源码、日志及可复用 Cargo 缓存。不推送、不发布、不操作正式环境；持续目标保持进行中。


## Windows 原生接收复验

固定源码 f5935e555e7c3a2e151ccecc2638ad4e6511d1fd 在 Windows x64、Rust 1.95.0 下构建。隔离快照的 Cargo 清单登记夹具 example，使用 locked 和 webhook-client、webhook-server 两项特性。构建及验收通过 tests/build_guard.py。

SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 各通过 18 个真实 HTTP 请求和 6 个独立 Artisan Worker。覆盖缓存前后的原文、重复及非 UTF-8 头、拒绝、存储和派发失败、按范围隔离及按持久记录回读。首次 SQLite 运行缺少 OPENRUST_TEST_SMS_SQLITE，补上后重跑通过。构建和三库日志位于 target/tmp/webhook-recovery-win 的 receiver-build.log、receiver-sqlite-final.log、receiver-postgres.log 和 receiver-mysql.log。

本批验收覆盖本机 HTTP 和独立 Worker。跨主机和远端附件的门禁继续按拓扑账本跟踪。

Windows x64、Rust 1.95.0 补验自定义存储的双重失败路径。任务派发失败后，诊断保存也返回错误，处理器向调用方返回存储错误并保留已接收的原始字节。回归跟踪派发与诊断写入顺序，并验证成功响应处理未执行。processor 13 项、factories 16 项通过。日志为 target/tmp/moderation-win-02f9871d9/webhook-dispatch-diagnostic-double-failure.log。
