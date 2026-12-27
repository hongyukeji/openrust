# Webhook 收发扩展实施与验收

## 当前边界

2026-11-25 用户启用持续开发目标，按已核定[计划](../../plans/webhooks.md)实现两个独立可选包。此前“仅方案、不实现”的授权边界已被本次明确开发授权替代；不授权推送、正式部署、发布或付费操作。WH-01 原生装配门已通过，完整收发验收仍开放。

首批实现两包的配置／Provider、签名／退避及外部扩展基础；后续[接收记录批次](receiver.md)补入手动 Processor、存储及模型委托。[公开路由／控制器与具名工厂](routes.md)已补齐本批入口和真实消费者；[载荷快照与数据库附件读取](payload.md)已接入。[原生处理 Job](jobs.md)、[同库原子入队](atomic-enqueue.md)及[接收 Worker 租约](processing-lease.md)已接入。已补[签名事件 ID 去重](verified-event-deduplication.md)与[同库待关联延期](deferred-processing.md)，以及[领取尝试和旧 Worker 写回隔离](processing-attempts.md)、[关联就绪主动唤醒](deferred-wakeup.md)和[有限摘要窗口去重](body-deduplication.md)。[接收保留期清理](retention.md)与[无签名查单提示](unverified-hints.md)已接入。[有限验签判定依据](verification-evidence.md)已提供按分钟审计与范围清理。[私有 Storage 附件引用](attachment-storage.md)和[过期对象清理及暂存补偿](attachment-cleanup.md)已接入。已接入[接收记录提交后的持久派发恢复](dispatch-recovery.md)。已接入[入列后丢失任务的有界补派](processing-recovery.md)。已接入[跨队列后端的持久业务延期及唤醒](durable-deferred-recovery.md)。已接入[耗尽诊断与受控接收重放](manual-replay.md)。已接入[发送 Builder 快照与 HTTP 固定目的地](send-builder.md)。已接入[持久领取与首次安全投递](first-delivery.md)。已接入 [Builder 派发和发送事件](dispatch-events.md)。[出站定时恢复](outbound-recovery.md)已接入。[具名发送 Job 扩展](custom-job.md)已接入。[出站人工重放](outbound-replay.md)已接入。[端点当前版本许可](endpoints.md)已接入。[出站共享限额](delivery-limits.md)已接入。[订阅有界扇出](subscription-fanout.md)及[出站 TLS 与客户端身份](outbound-tls.md)已接入。[出站具名 SOCKS5](outbound-proxy.md)已接入，[出站诊断](outbound-diagnostics.md)及[出站快照与尝试留存](outbound-retention.md)已接入。[共享发布正文回收](publication-retention.md)及[出站业务保留](retention-hold.md)已接入。[幂等键与持久 ID](idempotency-identity.md)已分离。[幂等键到期释放](idempotency-expiry.md)已接入。[投递与发布历史回收](history-retention.md)已接入。[重放审计保留期](replay-retention.md)已接入。[固定地址 HTTP CONNECT](http-connect.md)已接入。[HTTPS CONNECT 独立信任](https-connect.md)已接入。外部代理仍待验收。[单机与双节点验收](topology.md)覆盖同主机的五个数据库和队列组合。**不以验签返回200冒充可靠接收，不以生成签名头冒充发送模块。**实际进度见[逐类型清单](contracts.json)；扫描清单包含固定源码直接声明及父类线索，另登记packageRegistered注册的Route::webhooks宏（方法白名单含query），不能证明所有继承契约已完成。后续必须补齐构造／字段／trait／模型继承裁决与实际消费者。

[出站代理映射与 IPv6](proxy-map.md)补齐具名协议选择、主机排除以及 CONNECT／SOCKS5 的 IP 字面目标证书校验。[受信 HTTP 收件端](connect-http-origin.md)也可走固定地址 CONNECT，代理认证只在握手发送。[自定义发送 Job 设置](job-options.md)可从已有尝试快照读取。[接收配置具名工厂](config-factory-names.md)与实际装配复用解析入口。[ARM64 Linux 和 Windows 原生验证](native-platforms.md)补齐对应平台的实际 HTTP、Artisan 及 Worker 证据。[出站传输统计与失败类别](transport-events.md)已在三库验证结果事件与自定义 Job 读取相同分类。[接收模型恢复旧版附件](legacy-attachments.md)补齐可信旧数据库导出的读取。[持久化尝试传输诊断](transport-diagnostics.md)支持 Worker 退出后的有界查询。[接收 Worker 显式终态失败](processing-terminal-control.md)已接通租约状态。[接收 Job 终态回调](processing-failed-hook.md)补齐失败后重新读取记录的应用观察入口。[接收诊断](receipt-diagnostics.md)补范围内状态摘要及尝试分页。[已验签接收的共享额度](verified-rate-limit.md)已用两节点共享数据库／Redis 验证。[原生处理限流和并发锁](processing-middleware.md)同样通过两节点测试。[出站在途上限](delivery-concurrency.md)另外验证两个节点同时申请、崩溃租约和速率预算回滚。[接收模型更新时间](receipt-update-time.md)保留旧行与自定义存储兼容。[接收结果观察](receipt-observation.md)记录通过、重复、冲突及失败等固定分类并提供耗时。[补派积压预览](dispatch-backlog.md)提供有界就绪计数和最早时间。[出站恢复积压](outbound-backlog.md)同样提供有界只读查询，并包括可收尾候选。

## 原生消费者证据索引 {#rust-contract-evidence}

2026-12-27 从 `48ee38960` 接续。逐类型账本的 54 条 Python 验收文件引用已对应到现行 Rust 消费者，覆盖安装、特性发现、三语示例、签名、HTTP、Worker 和发送事件。核对两组记录中的证据与 Rust 源码路径，保留固定上游、公开契约、状态及部分对齐结论。[逐类型账本](contracts.json) · [迁移验收证据](../testing-rust.md)

Windows x64、Rust 1.99.0 通过构建守卫执行独立清单的 `webhook_protocol`、`webhook_features`、`webhook_install` 和 `tutorials` 的 `--list`，确认各目标及对应测试可被 Cargo 发现。历史运行结果复用迁移验收账本，正式组合在集中验收时复跑。

## 固定来源与采用理由

- Spatie Client：`ff886d1bae33d35ad98b6c91403f280df158129d`，Server：`6da6be3a721190bcdedcdef32d31d5980b77eb0e`。固定源码17＋17个类型、配置与测试已下载至项目批次目录；MIT原文随包保留。参考其类职责、默认值与公开方法，不运行或分发PHP。
- 默认验证器／签名器采用原始正文的HMAC-SHA256小写十六进制；URL／时间戳不参与。直接复用项目已有aws-lc-rs原语与恒定时间验证，不另造加密库。默认签名器的头名称Getter保留`Signature`及自定义原大小写，HTTP HeaderMap按原生语义归一化。
- ConfigRepository按名称后值覆盖、未知返回None；Provider按源码使用scoped绑定，跨HTTP／命令生命周期不串运行时追加；已取得Arc保持原快照。并发应用互相隔离。源码中WebhookConfig构造校验和模型／Job等完整元数据尚待下一批连接，不能把本批部分配置入口算作该类型完整对齐。
- Standard Webhooks直接复用crates.io **standardwebhooks=1.3.0**，发布源码提交`daee8284cfe9d4e435ec16e3e68a8f30084d6aaf`，checksum `ca0476284408cba80764ef46b87a479225c97b4171b59e7eb89244c7f7cf8c9d`。该发布物与计划调研GitHub提交`4a8ee40c5bcb6157f856905cc8871040d41a78ce`不同，后者已有额外非对称代码，**不假称二者相同**。本批使用发布物已提供的对称签名／验证，不移植整个Svix服务。
- 锁文件只新增两个registry包：standardwebhooks1.3.0（MIT）与hmac-sha2561.1.15（ISC），其他依赖复用现有锁定版本。SDK不声明MSRV，实际Rust1.94.0编译、运行和严格Clippy通过；time0.3.55声明1.88，base640.23.1声明1.71。原文许可及来源位于两个包的`LICENSES`／`THIRD_PARTY_NOTICES.md`，版本、checksum与许可文件摘要见[依赖固定值](dependency-pins.json)，可执行`python3 -B tests/webhooks_licenses.py`。在 `21a5bcd79` 复跑依赖固定值及许可原文检查，并通过 `git archive 21a5bcd79 vendor/openrust-webhook-client vendor/openrust-webhook-server | tar -tf -` 确认两个源码包均包含项目 MIT、Spatie MIT、Standard Webhooks MIT、HMAC ISC 原文和第三方声明。[双包应用许可依赖图](artifact-licenses.md)已经核对五个目标。正式交付仍需按实际制品核对随包许可、原文和交付内容。
- 已查同机`openrust-v0.x/vendor/openrust`，没有可复用的独立通用Webhook包；现有Cashier专用验签及Pay同一事务通知仍归领域包，不拆散或强制迁移。复用核心Provider、包发现、配置、HTTP、Queue与队列化Artisan，不新增队列／HTTP引擎或共享crate。

固定源码入口：[Client ConfigRepository](https://github.com/spatie/laravel-webhook-client/blob/ff886d1bae33d35ad98b6c91403f280df158129d/src/WebhookConfigRepository.php)、[Client Provider](https://github.com/spatie/laravel-webhook-client/blob/ff886d1bae33d35ad98b6c91403f280df158129d/src/WebhookClientServiceProvider.php)、[Default Validator](https://github.com/spatie/laravel-webhook-client/blob/ff886d1bae33d35ad98b6c91403f280df158129d/src/SignatureValidator/DefaultSignatureValidator.php)、[Server Signer](https://github.com/spatie/laravel-webhook-server/blob/6da6be3a721190bcdedcdef32d31d5980b77eb0e/src/Signer/DefaultSigner.php)、[Backoff](https://github.com/spatie/laravel-webhook-server/blob/6da6be3a721190bcdedcdef32d31d5980b77eb0e/src/BackoffStrategy/ExponentialBackoffStrategy.php)、[SDK发布源码](https://github.com/standard-webhooks/standard-webhooks/tree/daee8284cfe9d4e435ec16e3e68a8f30084d6aaf/libraries/rust)。未执行上游PHP／Composer测试。

## Rust适配与安全边界

- 使用原生snake_case／UpperCamelCase。验证、Profile和响应返回Result；原请求变为保留原字节／方法／头与原始URI的`WebhookRequest`（`with_uri`保留查询编码），调用方先限制读取流，不能先无限收集再期待快照替其限内存。Signer使用不可序列化、无Debug的借用`SigningContext`，显式提供正文／URL／密钥／ID／时间，支持Standard协议附加头。
- 配置缓存只存`{"env":"变量名"}`引用，按应用的不可变 Environment 快照解析。运行时注入使用 `WebhookConfig::new`，密钥私有并使用 Zeroizing，Debug 脱敏。缺失引用返回明确错误。接收端已支持[从部署配置读取保留修订](manual-replay.md#retained-credential-revisions)，并可要求重放检查该修订。发送端继续由应用的 `DeliveryPolicy` 按投递记录的引用解析凭据。
- DefaultValidator保留缺签名与空密钥的判定顺序，包括PHP中字符串`0`的空值边界；配置错误先于非空坏签名格式拒绝。重复签名头按安全增强拒绝。轮换最多总共8个同配置密钥，不跨账号尝试。未签名Hint／可信类型与事件派发待WH-02／WH-03，不在本批新增放行旁路。
- SDK保留5分钟窗口与同一头中的多签名；拒绝重复协议头、过长／空ID。用i128先界定时间窗，并检查now加减300安全，避免发布库在i64极值时间运算溢出。发送headers拒绝无法稳定通过HTTP解析的ID（非ASCII、控制、首尾空白）及超过256字节。SDK原样要求UTF-8正文；Spatie默认算法支持原始二进制。
- 默认正文1MiB、可配置最多16MiB；头值最多128条／名称和值总计64KiB；配置来源最多128项、名字与revision最多128字节、单个密钥8192字节。预算及更低传输层限制已写三语；不为兼容去掉边界。
- 退避按固定源码：0→1，1→10，2→100，3→1000，4→10000，>4→100000秒。Rust使用非负整数；实际第一次尝试为1。它尚未接入投递预算／Queue重试，不把纯退避数值测通算成重试状态机通过。

## 首批代码与实际消费者

- 可选包路径`vendor/openrust-webhook-client`／`webhook-server`，根Cargo只增加显式feature／可选依赖；默认应用、Provider、路由和config目录没有预装扩展。发布模板分别是`config/webhook_client.rs`／`webhook_server.rs`，配置命名空间保留`webhook-client`／`webhook-server`；用户显式接入config/mod.rs后编译，重复发布保留定制。
- 外部crate测试实现Validator、Profile、Response、Signer及Backoff；默认Profile／响应与自定义结果均直接执行。配置仓库替换／旧快照、应用与生命周期隔离、具名重复配置、凭据引用、失败路径均有消费者。
- `tests/support/webhooks/app.rs`是**测试专用应用**：包发现正常装配，HTTP流有界收集后调用验证与响应；CLI签名命令、队列化命令和结果文件也只在夹具中。403／404／413是该夹具应用的决定，不冒充尚未实现的WebhookController默认错误契约。只证明公共基础组件可被HTTP／Artisan／Worker使用，不证明已持久接收、可靠发送或集群。
- `tests/application_skeleton.rs`补上kebab-case feature到snake_case配置文件／模块的检查，防止发布模板重新混进默认骨架。三语正文六段Rust示例由`tests/webhooks_docs.py`提取后真实编译，行为另由真实消费者验证。

## 首批验收

初始归档基线`4d45b5609d92b42303530869d319924ccb29a393`，集成归档基线`5b159fff7fb0a27d3dbfb16e9d426eda35553c98`，只覆盖本任务文件，不带入其他对话WIP。工作树另出现new-relic包及其Cargo清单与测试入口，属其他对话在途，本批仅按hunk提交Webhook清单，不覆盖或顺带提交。源码／日志`target/tmp/webhooks-20261125`。同一持续目标顺序复用已结束上一批的独占`target/tmp/driver-extensions/cargo-target`，不复制缓存。构建、测试及子进程均经build_guard，Rust1.94.0、locked，正常增量与并发。

- 包自身12项：Client契约6＋Provider1，Server契约4＋Provider1。包含8种原始字节向量的多组正反例、官方Standard向量／多签名／时间窗／极值、重复头、原始大小写、缺密钥／`0`／非ASCII签名头、轮换、外部实现和生命周期。
- 三语6项编译消费者＋骨架2项。workspace同名contracts／provider父消费者亦执行；其中Telescope专用Redis命令用例标记ignored，未提供其TELESCOPE_TEST_REDIS_URL，不能计为本批已验。未要求或宣称全workspace业务测试全通过。
- `tests/webhooks_features.py`从隔离源分别构建关闭、Client-only、Server-only、Both四种正式main。真实package:discover、config:show、显式发布通过；关闭的包无配置，未发布前无应用模板。
- `tests/webhooks_acceptance.py`：真实HTTP共50个请求，缓存前后分别覆盖原字节／改字节拒绝、JSON／form重复字段／multipart／二进制、重复协议头拒绝、两协议由独立Python HMAC核对Artisan签名、过期／无签名／未知名／超限；包发现、重复发布保留注释定制、缓存JSON及config:show无实际密钥、新进程按引用读取自己的轮换密钥。
- `tests/webhooks_worker_acceptance.py`：PostgreSQL18.7、MySQL8.4.13、SQLite分别实际迁移与config:cache，使用既有database队列化Artisan命令，独立Worker执行两协议签名；派发端假凭据不入队，Worker用自身凭据，jobs／failed_jobs均为0。本批未改Queue／Cache，不以此冒充完整重试、跨节点领取或Redis专项。
- workspace/all-targets＋两feature严格Clippy、全仓fmt、许可检查通过。三语内容／命令门禁与站点构建、12个Webhook页面、12个通用桌面／移动端、根／子目录全导航及21个明确支持范围页面检查通过。站点保留已有大块体积提示，不调整阈值隐藏。

失败与修正保留：首次HTTP脚本默认表单Content-Type却传非UTF-8二进制，得到400；改为相符的octet-stream并另加真正JSON／form／multipart用例后通过。新增外部Response测试最初把str当Body，按真实公开签名修正为into。文档曾误用工作区入口构建，该日志标记not-acceptance，交付以独立快照重建结果为准。相关原日志保留；不把首次失败抹掉。

## 下一批与仍缺能力

继续WH-00构造／字段／继承逐项裁决。[错误契约与持久序列化](errors.md)与[模型清理](retention.md#model-prune)已核对；其余类型仍按逐类型清单跟踪。[原生初始化](installation.md)和[迁移发布](migration-publication.md)已覆盖单包、双包、重复安装、稳定账本及同名应用迁移；注意默认签名不保护Webhook-Id、Timestamp或URL，不能直接把这些未签字段当可信事件身份；无ID摘要策略须覆盖真实业务输入并有窗口，不能误合并GET／query的不同请求。手动Processor、原文接收记录与模型委托storage已在[后续批次](receiver.md)验收，[公开控制器／路由及注册工厂](routes.md)已有实际验收，继续核对WH-02事件／异常契约，附件本地清理已验，远端及跨主机仍待验。随后WH-03补齐领域幂等消费者和双拓扑，再进入WH-04首次安全发送、WH-05持久发送、WH-06运维及WH-07全门禁。全新安装、重复安装和两种签名协议的正式应用往返均已有实测。正式制品许可收集和持久凭据修订仍按各自门禁跟踪。

WH-V01至WH-V27仍按计划逐项完成；本批只有部分基础证据。真实远程多主机、Linux／Windows、生产TLS／代理／mTLS及供应商／平台未验。同主机双节点验收及其剩余故障矩阵见[拓扑记录](topology.md)，共享主写库和 Redis 已补[断连与恢复](backend-interruption.md)，[共享 S3 附件](shared-object-storage.md)已验 ACL、跨节点读取及补偿，[双节点调度与授权故障](cluster-ownership.md)已补 Scheduler 退出、旧领取回归及端点和凭据失效。已补[两个实际版本的滚动升级](rolling-upgrade.md)。不推送／不发布／不操作正式环境，目标保持进行中。

## 签名、验签及退避的逐类型复核

在 Windows x64 MSVC、Rust 1.95.0 和隔离源码 `360bfcbd9776b2d1328654322b4f85a3f65a22e3` 上，通过构建守卫运行 `cargo test --locked -p openrust-webhook-client -p openrust-webhook-server --tests`。两个包共 46 项通过，覆盖签名、外部 trait 实现、具名工厂、处理器、发送 Builder 与 Provider。两个包的 `cargo clippy --all-targets -- -D warnings` 也通过。日志为 `target/tmp/webhook-recovery-win/contracts-windows-native.log` 和 `target/tmp/webhook-recovery-win/clippy-webhooks-windows-native.log`。正式应用及独立 Worker 的跨库覆盖见[安装验收](installation.md#windows-原生复验)。

- 固定默认签名使用配置头和原始正文的 HMAC-SHA256。Rust 原生签名上下文提供 URL、消息 ID、时间和正文，默认实现仅绑定正文。固定字节向量核对默认及自定义头、二进制正文和 URL 等额外输入变化。具名签名器的独立扩展已有实际 Artisan 消费。 [固定默认 Signer](https://github.com/spatie/laravel-webhook-server/blob/6da6be3a721190bcdedcdef32d31d5980b77eb0e/src/Signer/DefaultSigner.php)
- 固定默认验签先读取配置头，再处理密钥及签名比较。Rust 实测向量覆盖缺签名、空密钥、字符串 0、正文修改和签名大小写。重复头拒绝、正文上限和同配置密钥轮换为原生边界。现有路由验收验证具名验签器可消费当前原始请求。 [固定默认 Validator](https://github.com/spatie/laravel-webhook-client/blob/ff886d1bae33d35ad98b6c91403f280df158129d/src/SignatureValidator/DefaultSignatureValidator.php)
- 固定指数退避对零至四取 10 的编号次幂，后续固定 100000 秒。Rust 使用非负尝试编号，实际首次领取为一。已有契约测试覆盖两侧边界及最大编号，发送验收另核对已登记的具名退避和 Worker 行为。 [固定指数退避](https://github.com/spatie/laravel-webhook-server/blob/6da6be3a721190bcdedcdef32d31d5980b77eb0e/src/BackoffStrategy/ExponentialBackoffStrategy.php)

本次复核更新这三组接口及默认实现的判定，证据为固定源码、当前实现和既有实际消费者验收。接收处理及出站投递的终态、进程恢复、完整模型继承和外部拓扑仍按各自门禁跟踪。

## Windows 三语示例复验

在 Windows x64 MSVC、Rust 1.95.0 和隔离源码 `360bfcbd9776b2d1328654322b4f85a3f65a22e3` 上，`tests/webhooks_docs.py --source <隔离源码>` 提取英文、简体中文和繁体中文的收发 Rust 示例。通过构建守卫执行 `cargo test --locked --features webhook-client,webhook-server --test webhooks_docs_generated`，六组全部通过。日志为 `target/tmp/webhook-recovery-win/docs-contracts-windows-native.log`。

## Windows 双包契约复验

Windows x64 MSVC 使用 Rust 1.95.0 和固定源码 `21d3ada5516467d7a8d4e538ef7f0fd630b93ae6`，通过构建守卫运行 `cargo +1.95.0 test --locked -p openrust-webhook-client -p openrust-webhook-server --tests`。9 个目标共 46 项通过，覆盖两个包的签名、验签、退避、独立 trait 消费者及 Provider。此证据对应 WH-V01、WH-V02 与 WH-V16 的本次包级复验。最终交付组合及目标环境验收继续开放。日志为 `target/tmp/webhook-recovery-win/contracts-21d3ada55-windows.log`。

同一固定源码上，从项目根运行 `tests/webhooks_docs.py --source <隔离源码>`，生成英文、简体中文、繁体中文的 Client 和 Server 示例。使用 Windows x64 MSVC 与 Rust 1.95.0 执行 `cargo +1.95.0 test --locked --features webhook-client,webhook-server --test webhooks_docs_generated`，六组编译消费者全部通过。日志为 `target/tmp/webhook-recovery-win/docs-contracts-21d3ada55-windows.log`。

Windows x64、Rust 1.95.0 补验 WC-03。具名配置的路由读取方持有旧快照期间，另一线程替换同名登记。当前路由读取返回新修订，旧快照仍可读取，另一个账户未受影响，名称仍区分大小写。provider 2 项、factories 16 项、contracts 6 项通过。日志为 target/tmp/moderation-win-02f9871d9/webhook-config-repository-windows.log。[固定配置仓库](https://github.com/spatie/laravel-webhook-client/blob/ff886d1bae33d35ad98b6c91403f280df158129d/src/WebhookConfigRepository.php)

Windows x64 MSVC 与 Rust 1.95.0 在固定源码 `013360a62e671f3134c1f051fb468b9d42a3c857` 上复验收发包。通过构建守卫执行 `cargo test --locked --offline -p openrust-webhook-client -p openrust-webhook-server --tests`，9 个目标共 51 项通过。用 `tests/webhooks_docs.py` 从同一源码提取三语示例，再运行带 `webhook-client,webhook-server` 特性的 `webhooks_docs_generated`，6 组通过。示例首轮触及 32 GB 磁盘停线，构建守卫持锁清理项目产物后，在同一源码上重新构建成功。日志见 `target/tmp/webhook-recovery-win/contracts-013360a62/` 的 `packages.log`、`docs.log` 和 `docs-retry.log`。本批覆盖包级契约及应用示例，跨主机与正式交付矩阵继续开放。

## 2026-12-03 出站投递复用框架队列和缓存

固定 Spatie Worker 在可重试的响应后释放原任务。OpenRust 继续由投递记录计算重试资格、退避、`Retry-After` 和截止时间，正常重试交给 `JobContext::release`。队列任务丢失或派发失败时仍由持久投递扫描恢复，恢复窗口为下次可发送时间加 60 秒。终止失败保留原失败记录和回调。 [固定 Spatie Worker](https://github.com/spatie/laravel-webhook-server/blob/6da6be3a721190bcdedcdef32d31d5980b77eb0e/src/CallWebhookJob.php) · [固定 Laravel Rust 队列接口](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/docs/queues.md)

并发名额复用框架缓存 `funnel`，缓存仓储与队列连接分别配置。端点无空位时显式释放已获取的范围名额。发送结果提交数据库后释放名额，进程被杀时由 TTL 回收。投递历史、发送与人工重放的业务配额继续使用数据库事务。缓存状态丢失会影响短期并发名额，持久业务记录仍由数据库保存。 [固定 Laravel Rust 缓存接口](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/docs/cache.md)

macOS ARM64、Rust 1.95.0 使用独立 HTTP 接收器、Artisan、Worker 和两套应用配置验收。SQLite 配 database 或 Redis 队列均保留重试作业 UUID。收到 503 后按 `Retry-After` 等待，新 Worker 到期后完成第二次尝试，期间无需调度命令补派。丢失队列任务、并发 Scheduler、进程崩溃补派也分别通过。并发覆盖 SQLite 配 database、file 和 Redis 缓存，以及 PostgreSQL 18.7、MySQL 8.4.13 配 database 缓存。具名端点及投递范围的名额隔离、发送额度回滚与 Worker 强杀后的 TTL 回收均通过。SQLite 另通过发送和人工重放的持久配额复验。测试使用 Redis 8.10.3，证据见 `target/tmp/pulse-webhook-refactor/` 下的队列、缓存及限额专项日志。SQLite 完整发送回归也通过，见同目录 `webhook-sqlite-full-confirmed.log`。三语文档构建与桌面／移动检查见 `docs-final.log`。全仓格式检查和两个扩展的 Rust 1.95.0 严格 Clippy 通过。Rust 1.100.0 的同一 Clippy 命令遇到框架已有的 `byte_char_slices` 和 `chunks_exact_to_as_chunks` 诊断，见 `static.log`。本轮未复验独立物理主机或正式发布组合。
