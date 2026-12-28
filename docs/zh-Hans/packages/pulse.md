# Pulse

Pulse 收集应用性能指标，提供慢请求、慢 SQL、慢任务、外部 HTTP、异常、队列、缓存和用户用量面板。

## 安装 {#installation}

在应用 `Cargo.toml` 中启用 `pulse` feature。通过 `./artisan` 执行时，将 `"pulse"` 加入 `[features].default` 并保留已有功能。包发现自动加载 `PulseServiceProvider`；默认应用无需登记扩展 Provider。

```sh
./artisan migrate
./artisan vendor:publish --tag=pulse-config
```

支持 PostgreSQL、MySQL、MariaDB 与 SQLite。Provider 登记三张指标表的迁移，启动时不查询这些表。配置与模板归包；发布的 Rust 配置须接入应用编译型加载器并重新构建。已有文件默认保留，配置缓存命中后不重读包环境变量。

在 `testing` 环境停用 Pulse 后，会跳过不受支持的存储连接上的 Pulse 迁移。其他环境会报告该数据库不受支持。受支持的连接在停用采集时仍会迁移。

多个应用共用一个 MySQL 数据库且均安装 Pulse 和 Telescope 时，请在迁移前为各应用的存储连接设置不同的短 `prefix`，并启用 `prefix_indexes`。例如分别使用 `v_` 和 `l_`。前缀使 Telescope 的外键名称互不冲突。Pulse 生成的聚合索引名称已占用 61 个字符，MySQL 允许的索引名总长度为 64 个字符。 [MySQL 标识符长度限制](https://dev.mysql.com/doc/refman/8.4/en/identifier-length.html)

## 配置 {#configuration}

`PULSE_ENABLED` 控制采集。默认直接写入数据库；`PULSE_DB_CONNECTION` 选择指标连接，`PULSE_STORAGE_KEEP` 默认 `7 days`。`PULSE_INGEST_BUFFER` 默认 5000，超过时尝试入库；普通 HTTP、Artisan 和 Worker 生命周期结束时也会入库。进程被强制结束或任务取消不保证入库。

数据库存储在每次入库时重新读取 `pulse.storage.database.chunk`，在每次清理时重新读取 `pulse.storage.trim.keep`。常驻进程更新应用配置后，下一次操作使用新的批量大小或保留期。批量大小接受正整数及表示正整数的数字文本，例如 `"2"` 或 `"2e0"`。保留期设为 `null` 时使用七天默认值。

应用也可通过配置设置 `pulse.enabled`。`false`、`null`、`0` 和 `"0"` 等值会关闭采集。经过授权的仪表盘仍可显示已存储的指标。

需要异步写入指标时设置 `PULSE_INGEST_DRIVER=queue`，执行 `./artisan migrate` 和 `./artisan queue:work --queue=pulse`。`PULSE_QUEUE_CONNECTION` 选择具名 Worker 连接，留空时使用 `QUEUE_CONNECTION`。指定连接时，把连接名作为 `queue:work` 的第一个参数。`PULSE_QUEUE` 可以修改队列名称。面板缓存仍由 `PULSE_CACHE_DRIVER` 或应用默认缓存配置决定。按队列驱动的载荷大小限制设置 `PULSE_INGEST_BUFFER`。

批次 UUID 与指标在同一数据库事务中写入，重复消费只累计一次。批次入队七天后过期。切换前先用原版本处理完 Redis 流中尚未消费的数据，切换后由框架 Worker 消费已配置的队列。

`PULSE_CACHE_DRIVER` 选择原生缓存 store，用于服务器节流、检查锁和重启通知。多个进程应共享缓存连接与前缀；file 缓存仅在共享同一文件系统时跨进程生效。

每次检查缓冲区时，Pulse 读取当前的 `pulse.ingest.buffer` 配置。配置仓储接受非负整数及其数字文本，缺失或为空值时使用 5000。尝试写入非空批次后，读取当前的 `pulse.ingest.trim.lottery` 抽样配置，缺失或为空值时读取 `pulse.ingest.trim_lottery`。

## 面板与授权 {#dashboard}

默认访问 `/pulse`。`PULSE_PATH` 与 `PULSE_DOMAIN` 自定义入口。本地环境允许访问，其他环境需要原生 `viewPulse` Gate 授权；同时配置应用认证／会话中间件。分享面板链接时可用 `period=6_hours`、`24_hours` 或 `7_days`。省略周期时显示最近一小时。浏览器后退和前进会恢复对应周期。面板路径下的 JSON 指标入口 `/api/metrics` 使用相同授权，接受这些周期、`1_hour` 及短写 `1h`、`6h`、`24h`、`7d`。

卡片的排序和用量选项会更新当前网址。若打开页面时没有该参数，切回默认选项后会移除参数。链接原有的显式参数会保留。

卡片首次进入可视范围时独立加载。已打开的卡片每五秒一起刷新。后台标签页的各卡片独立跳过 95% 的轮询，离线时暂停自动刷新。JSON 指标可用 `cards=servers,queues` 查询指定卡片。时间范围、卡片选择或所请求卡片的参数为数组或对象时，指标入口返回 HTTP 400。

```rust
let gate = app.make::<openrust::auth::access::GateRegistry>().await?;
gate.define_guest("viewPulse", |user, _| Box::pin(async move {
    Ok(if user.is_some() {
        openrust::auth::access::Response::allow()
    } else {
        openrust::auth::access::Response::deny("Forbidden")
    })
}));
```

面板使用原生 HTML、JavaScript 和 JSON 接口。通过 `./artisan vendor:publish --tag=pulse-dashboard` 发布模板；自定义模板保留 `<!-- PULSE_STYLES -->` 和 `<!-- PULSE_SCRIPTS -->` 可注入包资源。`Pulse::with_css` 接受可信应用 CSS 路径或 HTML，去重并追加；`css` 与 `js` 返回资源 HTML。Rust 将上游重载的 CSS 设置入口表达为 `with_css`。

慢操作卡片默认按最慢耗时排列，可切换为按次数排序。异常默认按次数排列，可切换为按最近发生时间排序。用量显示请求、慢请求或任务的前十名用户。面板选择保存在页面 URL。指标入口接受 `slow-requests=count`、`slow-queries=count`、`slow-jobs=count`、`slow-outgoing-requests=count`、`exceptions=latest` 和 `usage=requests|slow_requests|jobs`。

慢操作、异常和缓存表格最多显示 100 行。指标含更多记录时，面板显示截断提示。

慢操作、异常、用量、缓存和队列卡片将查询结果在 `pulse.cache` 中缓存五秒。不同时间范围、排序方式或用量类型分别缓存。缓存总计和逐键明细使用独立缓存项。服务器心跳与历史曲线共用一个缓存项，按时间范围和服务器配置区分。 悬停在卡片标题上可查看查询耗时和执行时间。缓存卡片分别显示总计和逐键明细的查询时间。

队列卡片显示所选时间范围内各队列的峰值。采样率大于零且小于一时，峰值估算带 `~`，提示中可查看原始计数。卡片出现多个连接时，队列名称带连接前缀。采样率为零时显示已有的原始计数。悬停、轻触或聚焦图表后按方向键，可查看各时间点的计数。自动刷新会保留仍在图中的选中时间。

缓存卡片显示所选时段的命中、未命中和命中率，汇总包括 100 行明细以外的键。启用采样时，面板用 `~` 标记估算次数。JSON 指标的 `cache_totals` 返回原始总量和采样率。

慢操作、异常和应用用量在记录器采样率大于零且小于一时显示估算次数。提示中可查看采样率和原始计数。JSON 指标通过 `sample_rates` 返回当前采样率，卡片数据保留入库计数。

服务器卡片同时显示最近一次快照和所选时段内的 CPU、内存平均历史。距上报不足 30 秒时标为最近上报。可为 `pulse.dashboard.servers.ignore_after` 设置秒数或 `15 seconds`、`1 minute and 15 seconds` 等相对时长来隐藏过期快照，默认 `null` 会保留。默认按主机名升序。`sort_direction` 可设为 `asc` 或 `desc`。`sort_by` 支持 `name`、`cpu_current`、`memory_current`、`memory_total`、`updated_at`、`recently_reported`、`cpu`、`memory` 和 `storage`。用 `storage.0.used` 等嵌套路径可选择具体读数。数值主机名按数值排序。

## 记录器 {#recorders}

`pulse.recorders` 按类型名称配置 `CacheInteractions`、`Exceptions`、`Queues`、`SlowJobs`、`SlowOutgoingRequests`、`SlowQueries`、`SlowRequests`、`UserJobs`、`UserRequests` 和 `Servers`。将记录器设为 `false`，或将其 `enabled` 选项设为 `false`、`0`、`"0"` 或空字符串即可关闭。省略 `enabled` 或将其设为 `null` 时默认开启。`sample_rate` 接受 0 至 1 的数值或数字字符串。慢记录的 `threshold` 以毫秒为单位，可用数值或数字字符串。`ignore` 接受 PHP 分隔符形式的 PCRE 模式。

`Queues`、`UserJobs` 和 `SlowJobs` 按任务显示名匹配 `ignore`。例如，通过 `Artisan::queue` 派发的任务以命令名匹配。`SlowJobs` 也用任务显示名匹配阈值规则和汇总慢任务。每次尝试从 `JobProcessing` 开始计时，到首个成功、失败或异常后释放事件为止。`sync` 连接不计入。

对于路由名以 `livewire.update` 结尾的请求，`SlowRequests` 和 `UserRequests` 使用 `components[0].snapshot` 的 JSON 字符串中的 `memo.path`。数字和布尔路径按 PHP 规则转换为字符串。慢请求记录的 `via` 字段保留处理路由。快照为空、缺少 `memo.path` 或路径为 null 时，按更新路由采集。JSON 无效、快照为非空对象或数组、路径为对象或数组时，跳过该次采集。Pulse 使用 HTTP 内核已有的请求快照，保留不透明请求体的未读取状态。

这两个记录器在终止中间件和延后回调结束后读取采样率、忽略规则和阈值。在此期间修改已注册记录器的配置，对同一次请求生效。Pulse 通过错误处理器报告记录器的配置错误，其他记录器仍可处理同一次请求。

应用把 `Queues` 和 `UserJobs` 放在同一个 `Recorders` 实例时，Pulse 分别报告各自的配置错误，配置有效的记录器仍可采集同一条入队任务。

`SlowOutgoingRequests` 记录原生 HTTP 客户端的每次尝试，包括失败和重试。忽略与分组规则在移除 URL 用户凭据之后执行。自定义传输可向 `SlowOutgoingRequests::record_outgoing` 提供绝对 URL 和毫秒耗时，沿用相同规则。

慢请求耗时包含响应终止中间件及延后执行的工作，错误响应也会计入。Pulse 保留认证已解析的身份。采集时也可读取在本次请求的 Pulse 实例上通过 `remember_user` 保留的身份，包括延后工作提供的身份。会话守卫的登出事件为本次请求保留登出用户的身份，后续请求各自解析身份。

`groups` 和按模式设置的 `threshold` 用有序的 `[[pattern, value], ...]` 表达首次匹配规则。例如 `[["/^orders:\\d+$/", "orders:*"]]`；对象形式按 JSON 对象的键顺序匹配。任务采样以任务 UUID 保持生命周期一致。请求指标使用匹配路由，避免为每个动态 ID 创建指标键；外部 HTTP 去掉 URL 用户名和密码。`u` 启用 Unicode 字符类。`r` 修饰符需要 PCRE2 10.43 或更新版本。

缓存分组的字节模式可能产生非法 UTF-8。队列载荷和 SQLite 保留原始字节，Cache 卡片仅在显示时使用替换字符。PostgreSQL 和严格模式 MySQL 在存储时拒绝非法键，非严格模式 MySQL 按数据库的文本规则转换。

分组模式仅使用 `(*UTF)` 时，零宽匹配后若从 UTF-8 码点内部继续，会返回 PCRE2 起始偏移错误。可添加 `u` 修饰符，让替换按完整 Unicode 字符推进。

用 `Pulse::graph_bytes` 按原始字节读取图表序列，即使显示标签相同也能区分不同序列。文本版 `Pulse::graph` 要求键为有效 UTF-8。

用 `Pulse::set_bytes` 写入带原始字节键的仪表值，用 `Pulse::values_bytes` 按原始字节筛选。SQLite 保留无效 UTF-8 键并以数据库 `Value::Bytes` 返回。PostgreSQL 和 MySQL 依照列编码与 SQL 模式处理。穷举匹配 `Item` 的自定义过滤器与存储需要处理 `Item::ByteValue`。异步采集模式下，自定义存储需要原子实现 `Storage::store_batch`。

`SlowQueries` 和 `Exceptions` 的 `location` 显式按 PHP 规则判为假时，来源位置写入空值。`false`、`null`、`0` 和 `"0"` 都会关闭位置采集。

`SlowQueries.max_query_length` 接受正整数或等值的数字字符串。忽略规则匹配完整 SQL，之后记录器才截短入库的 SQL。设置为 `0` 可保留完整 SQL。

慢查询 `location` 使用数据库事件捕获的调用位置，Release 构建也可记录。没有可用位置时写入空字符串，关闭 `location` 时写入空值。`Exceptions` 采集框架异常处理器报告的异常（含报告的任务失败），也采集直接向 Pulse 报告的异常。调用 `Pulse::report_exception(error).await?` 可向 Pulse 提交 Rust 错误。在错误发生处使用 `SharedException::located(error)` 可捕获源码文件和行号。监听器可订阅 `NativeExceptionReported::NAME` 读取原始错误。已有类型名和位置时，可调用 `Pulse::report(class, location)`。仅将错误附加到应用日志不会向 Pulse 报告。

`Servers` 默认每实例 15 秒采样一次，保存 CPU、内存和磁盘快照；配置加载时默认读取操作系统主机名，构建配置缓存时会保存该值。`PULSE_SERVER_NAME` 可覆盖主机名。`PULSE_SERVER_DIRECTORIES` 在 Unix 上使用冒号分隔目录（`/data:/var/log`），在 Windows 上使用分号（`D:\data;E:\logs`）。`Servers::detect_cpu_using`、`detect_memory_using` 可替换检测器。

## 自定义指标 {#custom-metrics}

在已启动的请求、命令或任务中使用 Facade。指标在当前生命周期缓冲，设置和过滤器在应用内共享。

```rust
use openrust_pulse::facades::Pulse;

Pulse::record("orders", "completed", Some(120), None).await?
    .count().sum().max().avg();
Pulse::set("deployment", "version", "v1", None).await?;
Pulse::ingest().await?;
let totals = Pulse::aggregate_total(&["orders".into()], "sum", 3600).await?;
```

`record` 返回 Entry，可选择 `count`、`min`、`max`、`sum`、`avg`；`only_buckets` 仅写聚合。返回 Entry 与缓冲项共享聚合标志，其他字段遵循 Rust 值所有权，修改副本不会改写缓冲项。`set` 为同类型／键保留最后传入的值。四种窗口为 1 小时、6 小时、24 小时和 7 天，图表填充 60 个时间点。

`filter` 筛选入库项；`ignore(future)` 进入时暂停采集，回调内可用 `start_recording` 临时恢复，回调结束或取消时恢复进入前的状态；`lazy` 延迟生成指标；`handle_exceptions_using` 接收入库与记录器错误。`flush` 丢弃当前缓冲，`ingest` 立即提交。查询接口包括 `values`、`graph`、`aggregate`、`aggregate_types` 和 `aggregate_total`。后者接收类型切片并返回每类型结果，空集合结果为 `None`。

实现 `recorders::Recorder` 的 `name`、`listens` 与异步 `record`，在包启动后的应用 Provider 调用 `pulse.register(vec![recorder])`，即可监听原生事件。使用 `recorders()` 查看注册实例。Rust 通过编译型类型与显式事件名称替代 PHP 类反射；自定义 HTML 卡片通过发布模板实现。

要接入事件分发器以外的应用服务，可实现可选的 `Recorder::register(&Application)`。内置的 `SlowOutgoingRequests` 和 `Exceptions` 在显式注册或通过 Pulse 配置注册时，使用此入口接入 HTTP 客户端和异常处理器。每个 Recorder 使用构造时传入的配置仓储。

## 用户 {#users}

用量记录读取原生认证已经解析的用户。先运行认证中间件或 `Auth::user(request).await?`；队列投递可用 `remember_user` 明确关联操作者。用量卡片显示姓名和补充信息，头像按需加载。默认认证 Provider 提供姓名、邮箱和头像。找不到用户时显示 ID 和占位头像。有邮箱但没有头像时，Pulse 使用 Gravatar 哈希。`Pulse::user` 定制字段，或在扩展启动前绑定 `ResolvesUsers` 自定义用户键与加载行为。Eloquent 认证 Provider 根据主键一次查询多个用户资料，通用 Provider 继续按 ID 逐个加载。

## 命令 {#commands}

```sh
./artisan pulse:check
./artisan pulse:check --once
./artisan pulse:work
./artisan pulse:work --stop-when-empty
./artisan pulse:restart
./artisan pulse:clear --type=slow_request --type=slow_query --force
./artisan pulse:purge --force
```

`pulse:check` 将下一次检查安排在本次检查开始一秒后，服务器记录器按采样周期工作。`VAPOR_SSM_PATH` 启用 Vapor 时只检查一次，`SharedBeat.instance` 为 `vapor`。其他环境下，每次运行命令使用一个 16 位字母数字实例标识，可加 `--once` 只检查一次。`pulse:work` 定期清理过期指标，两轮之间等待一秒。异步写入由框架 Worker 执行。`pulse:restart` 通知长期运行的两类命令退出，由进程管理器重启。`pulse:clear` 与 `pulse:purge` 清理指定类型或全部指标，生产环境需要确认或 `--force`。部署后使用 `./main artisan`。
