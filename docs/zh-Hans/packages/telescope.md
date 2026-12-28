# Telescope 应用调试

## 安装与配置 {#configuration}

Telescope 将应用诊断信息写入独立数据库表，并提供需要授权的诊断面板。在应用 `Cargo.toml` 的 `[features].default` 中加入 `telescope`，保留已有功能，然后执行：

```sh
./artisan telescope:install
# 重新构建应用，加载发布的配置和 Provider。
./artisan migrate
```

安装器发布 `config/telescope.rs`、`app/providers/telescope_service_provider.rs`，登记模块和 Provider。重复安装保留现有文件。包发现负责注册包服务和迁移；Provider 启动不会查询 Telescope 表。

`TELESCOPE_ENABLED` 默认为 true；`TELESCOPE_PATH` 默认为 `telescope`；`TELESCOPE_DOMAIN` 可限制路由域名。`TELESCOPE_DRIVER` 默认为 `database`。存储使用 `storage.database.connection` 和 `storage.database.chunk`（默认 1000）。包迁移登记在默认连接；使用其他存储连接时，须先在该连接登记 `TelescopeServiceProvider::migrations()` 再迁移。配置缓存使用保存的快照；修改配置后重启常驻进程。

`TELESCOPE_DOMAIN` 使用小写主机名。Telescope 排除该主机的请求，受信任代理提供的主机名也参与匹配。比较时忽略端口。

每个 `watchers.<Name>Watcher.enabled` 开关对应 `TELESCOPE_<NAME>_WATCHER` 环境变量；复合名称用下划线，如 `TELESCOPE_CLIENT_REQUEST_WATCHER`。发布的配置包含各 Watcher 选项。`only_paths`、`ignore_paths`、`ignore_commands` 限制采集范围。路径匹配先移除应用路径两端的斜杠，再进行一次百分号解码。根路径用 `/` 匹配。非空的 `only_paths` 优先于 `ignore_paths`。暂停状态与监控标签使用应用配置的缓存。

配置仓储中的 `false`、`0`、`"0"` 和空字符串可关闭全局采集或单个 Watcher 的 `enabled` 选项。全局值为 `null` 时关闭采集。Watcher 的 `enabled` 省略或为 `null` 时沿用默认开启行为。

`install:init`、`install:full` 及其内部命令 `install:resources` 默认不采集，避免在数据库和包资源准备完成前访问诊断存储。

## 授权与过滤 {#authorization}

访问 `/telescope` 或自定义路径。安装的应用 Provider 默认允许本地环境，其他环境在自定义授权回调前拒绝访问。回调应使用应用已认证身份和权限。面板及所有 API 路由保留 `web` 和 Telescope `Authorize` 中间件；写操作使用框架请求伪造防护，接受同源 Fetch 元数据或有效会话 CSRF 令牌。

安装的 Provider 在本地记录全部诊断，其他环境默认保留可报告异常、失败请求和任务、定时任务，以及包含监控标签的记录。在应用 Provider 中使用 `Telescope::filter`、`filter_batch`、`tag` 定制策略。回调配置跨执行作用域共享；待写记录按 HTTP 请求、Artisan 命令和队列尝试隔离。`without_recording(future).await` 抑制嵌套记录，并在正常完成或取消后恢复原状态。

请求密码与授权头默认脱敏；安装的 Provider 在非本地环境额外隐藏 CSRF 与 Cookie。`hide_request_parameters`、`hide_request_headers`、`hide_response_parameters` 可增加名称，嵌套参数使用点路径。启用敏感业务采集前，应审查事件载荷、邮件和日志的内容。

请求参数的脱敏规则也适用于诊断记录中的请求 URL、重定向目标以及 `Location` 和 `Referer` 头。数组查询字段省略下标时，命中的带下标规则会遮盖该字段路径下的所有追加值。其他查询值保留原有编码和顺序。

## Watcher 与记录 {#watchers}

Watcher 覆盖请求、查询、异常、日志、任务、批次、缓存、HTTP 客户端、命令、定时任务、邮件、通知、模型、事件、Gate、视图、Redis 命令及 Dump。原生生命周期事件提供实际数据，待写记录通过框架延迟回调持久化；进程被强制终止时无法保证写入。

请求记录包含框架根据可信代理配置解析的客户端 IP，以及已加载的会话数据。可用 `hide_request_parameters` 脱敏请求输入和会话中的敏感字段。请求耗时以整毫秒记录。PHP 分配器峰值没有对应的原生单请求读数。

可用 `ignore_http_methods` 按方法名排除请求，匹配时忽略大小写。也可用 `ignore_status_codes` 按响应状态码排除。用 `TELESCOPE_RESPONSE_SIZE_LIMIT` 设置入站请求观察器的 `size_limit`。它接受 `1.5` 等有限非负数，默认值为 `64`。观察器将缓冲文本或 JSON 的字符数除以 1,000，取整数后与上限比较。设置为 `1.5` 时最多保留 1,999 个字符。

直接在任一 HTTP 观察器的选项中设置 `size_limit` 时，`false` 使用零上限，`true` 允许记录任意长度的缓冲文本或 JSON。入站按完整千字符向下取整，出站保留小数。选项缺省或设为 `null` 时使用默认值。

两个 HTTP 观察器都忽略字母大小写识别 `text/plain`，也适用于 `Content-Type` 的引号参数含非 ASCII 字节的情形。

Blade 响应的请求记录包含实际模板路径和显式绑定数据，包括组合器写入的值。视图对象使用只读投影。可用 `data.token` 等响应参数路径脱敏绑定数据。

请求诊断还记录已读取的纯文本和已解析的 multipart 上传信息。上传信息包含客户端文件名和十进制 KB 大小。

`openrust_telescope::watchers` 下的 18 类公开结构均实现 `Watcher`。应用 Provider 可使用 `new(options)` 构造并调用 `register(app).await?`；独立注册前先关闭对应默认配置项，避免重复监听。包 Provider 也使用同一入口。`QueryWatcher` 支持 `slow`，`EventWatcher` 支持 `ignore` 模式。默认忽略框架事件；在解析的服务上调用 `telescope.ignore_framework_events.store(false, std::sync::atomic::Ordering::Release)` 可开启，设置仅在当前应用内共享。

`QueryWatcher` 的 `slow` 阈值以毫秒计，接受 `"100"` 等数字文本。设为 `null` 时关闭自动 `slow` 标记。

应用事件实现 `Event::properties()` 提供 JSON 诊断快照；Rust 不会反射任意结构体字段。监听器名称来自实际调度器注册。模型水合计数来自原生 Eloquent 生命周期。邮件保留原始 mailable 类型和排队标记。地址字段记录电子邮件地址到名称的映射，缺少地址时记录空 JSON 数组。预览使用浏览器沙箱，下载包含捕获的 MIME 邮件。

调度任务详情优先显示任务显式时区，其次显示 `app.schedule_timezone`，缺少该配置时显示应用时区。显式设为 `null` 时，未指定时区的任务在诊断中留空。通过 `schedule:run` 或 `schedule:finish` 执行的任务出现在调度记录中。手动 `schedule:test` 由 CommandWatcher 记录。

调度任务载荷包含通过 `user("account")` 配置的账户。未配置账户时，JSON 值为 `null`。账户的执行方式见[任务调度](../digging-deeper/scheduling.md#background-tasks)。

使用 `openrust::support::dump(&value).await?` 记录 Debug 内容；需要面板 Dump Watcher 活跃，或设置 `TELESCOPE_DUMP_WATCHER_ALWAYS=true`。该辅助方法不拦截 `dbg!`、`println!` 或同步集合 dump。请求载荷仅使用已解码数据，不读取尚未消费的请求体流。Redis 观察覆盖 `Connection::query_command` 成功执行的命令，不包含流水线和专用阻塞传输。

Dumps 面板打开期间每两秒检查新记录。需要从其他进程采集时，请选择可共享的缓存仓储。

其他列表打开时也会检查新记录。发现新记录后可点击 **Load new entries**，或启用 **Auto load entries** 自动刷新。浏览器会记住该设置。

普通列表在每页中按族哈希合并记录。指定族哈希筛选后会逐条显示匹配记录。任务列表始终逐条显示，并在原行刷新待处理任务的状态。

QueryWatcher 可记录 `Connection::server_version()` 和 `Connection::thread_count()` 所执行 SQL 的应用调用位置。模型工厂直接插入、单条与批量创建的 SQL 也可记录调用位置，包括传入父模型、使用自定义状态及静默创建的入口。延迟写入使用 `lazy` 或 `lazy_with_parent` 创建回调时的调用位置。

Eloquent 的 `value`、`sole_value`、`value_or_fail` 以及声明式查询的 `value_column` 将实际执行的 SQL 归到创建 Future 的调用行。

集合的 `fresh_with`、借用模型的 `related_model_at` 与 `morph_model`，以及构建器的 `eager_load_relations`，同样在实际查询时记录对应的应用调用位置。

通配关联筛选查询已存储的多态类型时，Telescope 记录调用发现入口的应用代码行，例如 `where_has_morph_all` 或 `with_where_relation_path_all`。

`exists_or`、`doesnt_exist_or` 和 `update_or_insert` 系列的条件检查及写入归到外层调用行。回调中发起的新查询保留其自身位置。

低层查询构建器的生成主键、按子查询插入、冲突更新和批量增减也可记录调用位置。支持的数据库上，带返回列的插入及 PostgreSQL 的 `UPDATE FROM` 使用同样的来源。

运行时未提供可靠来源时，源码位置和调用栈为空。Gate 条目使用 Rust 授权入口捕获的最近合格调用位置。同一应用内嵌套授权时，可回退到外层授权调用位置。`ignore_packages` 排除依赖包来源，包括自定义 `CARGO_HOME` 下的 Cargo 注册表和 Git checkout。`ignore_paths` 按编译器实际记录的路径子串过滤。如果发布重映射移除了依赖包目录结构，可用 `ignore_paths` 配置单独的重映射依赖前缀。没有通过过滤的来源时，仍会记录授权结果，文件和行号留空。Query 条目使用已捕获的最近一处合格数据库调用位置。一次分页调用触发的计数、页面数据和预加载查询都可指向同一行应用代码。Eloquent 写入也可记录应用的调用位置，包括静默写入和事务内写入。直接关系查找、批量读取和游标也可记录应用调用位置。首次懒加载、模型与集合的显式关系加载和关系计数可记录应用调用位置。关联创建、静默保存、批量写入和读后写操作产生的 SQL 可归到应用调用行。一次多对多中间表操作产生的读取和写入可归到同一行。Schema 的建表、改表及目录查询也可归到应用调用位置。通过外键约束包装器执行的回调查询保留回调内的调用行。已捕获的应用调用位置全部被过滤时，查询不写入。入口尚未提供应用调用位置的查询仍可记录，文件和行号留空。视图回调不提供 composer 名称。服务端记录已缓冲的 JSON／文本响应，应用响应参数脱敏及字符长度限制；不读取不透明正文或流，标记为 `Not Captured`。处理器／控制器名称和实际路由中间件类型来自路由器。HTTP 客户端记录传给 `as_multipart()` 的字段，以及通过 `attach_body()` 或 `attach_file()` 附加的文件名、十进制 KB 大小和头部。`attach()` 将原生 `Part::text` 和可解码为 UTF-8 的 `Part::bytes` 记录为字段值。其余字节及流部件记录文件名、已知大小和配置头部。附件流由传输层读取，未知长度显示为 `null`。同名字段保留首次出现的位置，值取最后一个部件。字段名从 `0` 开始按顺序连续编号时，诊断记录为 JSON 数组。面板提供列表、过滤、详情、监控标签和采集控制，不复刻上游 Vue 界面或头像。

需要重复名称或为部件单独设置头部时，可向 `as_multipart().post()` 传入有序的描述项列表。每项包含 `name` 和 `contents`，内容支持字符串、数字或布尔值，且不能为 `null`。部件还可指定 `filename` 和 `headers`。multipart 对象可以混用普通字段和描述项。通过 `attach()` 登记的部件在传入的数据之后发送。 发送浮点字段时采用上游默认的 14 位有效数字，诊断中保留原始数值。非空字段默认带有部件级 `Content-Length`，调用方可以显式指定。

请求中间件把 multipart 改为其他媒体类型时，成功诊断使用原部件描述，并遮盖配置的敏感部件头。原列表为空时，改写后的 JSON 或表单可以被解码。连接失败时，诊断依据实际发送的媒体类型和缓冲正文。

`Collection::related_models` 或 `Collection::morph_models` 加载缺失关系时，查询可归到打开批次的调用行。复用已加载关系时不会新增查询。

应用从异步包装器发起查询或授权时，可使用 `Db::with_caller(run_queries()).await` 或 `gate.with_caller(run_checks()).await` 登记调用行作为备选来源。其中 `gate` 是当前应用的授权实例。包装器内较近的合格位置仍优先。范围仅覆盖该 Future 的轮询，独立启动的任务需在自己的入口登记。

显式路由解析器调用 `HasMany::resolve_route_binding` 时，Query Watcher 可将查询归到该行。一对一、多态一对一和穿越一对一关系的 `is` 与 `is_not` 若执行 SQL，也记录应用调用行。

通过 `with_join_row` 使用类型化多对多关系时，Query Watcher 将 `sync` 和 `toggle` 执行的 SQL 归到各自的应用调用行。

导入 `openrust::database::DatabaseCursorExt` 后，调用 `cursor.try_next_with_source().await?` 可将 SQL 归到读取下一项的调用行。使用标准流接口消费时，记录可用的游标创建位置。

出站诊断记录 JSON 或表单字段，也可记录 GET 地址中传入的查询参数。表单字段保留原始标量类型，同名字段在诊断中显示最后一项。构建器的查询选项仍用于实际发送的 URL。原始参数为空时，诊断可按请求中间件改写后的内容类型解码已缓冲的 JSON 或表单正文。重试回调改变实际发送的正文时，诊断仍保留非空的原始参数。从原始 JSON 正文解码时，空对象和键名从 `0` 开始按顺序连续的对象显示为数组。通过客户端传入的结构化 JSON 保留嵌套对象的形状。

发生重定向后，响应诊断显示最终地址，并保留首次调用的 GET、JSON 或表单输入。后续请求的 `Host` 由目标地址重新生成，诊断显示记录时的主机和端口。连接失败使用异常携带的请求，仅解码媒体类型受支持的缓冲正文。

## 查询与命令 {#commands}

```sh
./artisan telescope:list request --limit=20
./artisan telescope:list exception --tag=production --json
./artisan telescope:show latest:exception --full
./artisan telescope:show latest --type=query,log --json
./artisan telescope:pause
./artisan telescope:resume
./artisan telescope:prune --hours=48 --keep-exceptions
./artisan telescope:clear
```

`list` 支持 `--tag`、`--batch`、`--family` 和 `--before` 序列游标。`show` 接受 UUID、无歧义 UUID 前缀、`latest`、`latest:<type>`，可用 `--type` 过滤同批次记录。批次摘要显示查询总耗时、慢查询、重复查询组和缓存命中率。请求详情显示已记录的控制器、中间件和用户信息。异常与失败任务详情显示已记录的错误消息和调用栈。详情按条目类型展示字段，查询 SQL 和日志消息完整显示。正文区块和批次列按显示宽度截断，`--full` 可展开。JSON 始终保留捕获内容。列表显示每条记录的相对时间。详情同时显示相对时间和记录的 UTC 时间戳。启用 ANSI 输出时，列表和详情用颜色区分状态、严重级别和查询标记。

`--before` 使用十进制序列号，`--batch` 使用界面显示的 UUID。两个筛选条件均由存储数据库按自身规则比较。

列表将空筛选值或单独的 `0` 视为未指定。逗号分隔的标签列表仍可包含 `0`。游标文本 `00` 会筛选序号小于零的条目。超过有符号 64 位整数上限的纯数字 `--limit` 使用该上限。

`prune` 以应用时钟计算截止时间，默认保留 24 小时。`--hours=0.5` 将截止时间设在当前时间之前 30 分钟。负数将截止时间移到未来。`--keep-exceptions` 保留异常记录。`clear` 删除所有 Telescope 记录、标签及监控行。保留策略由应用调度器执行。`telescope:publish` 发布配置，`--force` 覆盖该文件。独立代码可用 `EntriesRepository` 实现构造 `Telescope` 并显式调用 `store().await`；应用 Provider 可在首次解析 Telescope 前替换此契约。Provider 可为 `telescope:clear` 单独绑定 `ClearableRepository`，并为 `telescope:prune` 单独绑定 `PrunableRepository`。两个命令默认使用配置的 `EntriesRepository`。
