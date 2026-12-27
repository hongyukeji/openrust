# Laravel Rust v0.3.0 差异与验收账本

起始 OpenRust 为 `d7ba77facb8d994566bcaa7248d9d77884afb656`。提交清单通过三个官方固定比较的 GitHub API 逐项登记。待核对项须追踪固定源码、当前入口和实际消费者后更新状态。旧验收仍按当时快照追溯。 [固定基线](../plans/laravel-rebuild-baseline.md)

优先处理 HTTP、路由、会话与认证。并行盘点统一数据库接口对公开 SQLx、模块级迁移、Schema 和扩展的影响。随后处理队列、工作流、验证、MiniJinja、骨架和三语文档，最终复验 REL-V01。

## 2026-12-16 · 0.x 请求读取与模型创查

对照 v0.3.0 `e67594d1`、固定追踪点 `f5c6c9ed` 和 0.x 分支 `dc1a14e322835302f4fa1098fe239aebe925f661`。macOS arm64 候选使用 Rust 1.100.0，源码基线记录在 `target/tmp/laravel-upstream-p0/base-commit`。

| 上游 | OpenRust 决策 |
| --- | --- |
| [#1087](https://github.com/laravel/rust-framework/commit/576461030) | 正文等待时间跨帧累计，每收到 16 KiB 数据刷新预算。正文 60 秒、连接空闲 75 秒的默认值和设 0 关闭沿用现行配置。方法覆盖和 CSRF 仍有独立预读时限。 |
| [#1171](https://github.com/laravel/rust-framework/commit/f0950a1c4)、[#1166](https://github.com/laravel/rust-framework/commit/e36ee043f) multipart | 常规读取和原生读取由正文额度约束。框架解析器使用流式上传额度并沿用字段、文件数和大小限制。原始 multipart 只在普通正文额度内缓存。字段名、文本值和文件元数据合计计入普通额度，每部分头部限 16 KiB。 |
| [#1066](https://github.com/laravel/rust-framework/commit/f29550729) | 声明式模型在条件转换后拒绝空条件。普通和事务查询构建器允许已有查询条件或非空匹配属性，完全无条件时在查询之前返回错误。关系查询沿用关联键作为查找条件。 |

### 实测记录

2026-12-17 在 macOS 对照 `dc1a14e322835302f4fa1098fe239aebe925f661`，通过 `tests/build_guard.py` 的 `orm-dec17` 工作流执行定向测试及严格 Clippy。数据库夹具使用 SQLite、MySQL 8.4.13 和 PostgreSQL 18.7，另在 MariaDB 11.8.10 补验 #1067 和 #1248。未覆盖 SQL Server、Linux 原生和 Windows。

- `5c83845de` 通过 `python3 -B tests/mysql_acceptance.py --mariadb -- cargo test --locked -p openrust-framework --test database_query_writes --test pagination --test mariadb -- json_paths_initialize_null_documents_and_preserve_existing_values pagination_on_mariadb_and_http schema_and_query_over_mariadb` 分项验收。MariaDB 验证 SQL NULL 写入、HTTP 双向分页、复合游标 SQL、列重命名、文本与二进制转换。默认 MySQL 入口另验版本及清理。

- #1094 `70616eeca` 验证模型重新读取、更新值和预加载关联使用主库。#1246 `231dea2df` 在三库验证嵌套保存点、事务观察与提交回调失败，另验 PostgreSQL `40003` 未知结果。
- #1067 `446939875` 在三库验证 SQL NULL 按首个 JSON 路径段初始化对象或数组。#1248 `dd394fd2b` 在三库通过 HTTP 正反向翻页，补取缺失排序列。SQLite 和 PostgreSQL 检查索引范围，PostgreSQL 小夹具通过 `set local enable_seqscan = off` 验证索引可用性。
- #1036 `7e6f02a68` 通过真实 HTTP 和 Artisan 路由缓存验证 HEAD 与 GET 按路径具体程度决胜，同等路径优先显式 HEAD。#1172 `0a9736906` 通过 HTTP 验证嵌套挂载根、编码路径、重复斜杠与同名文件归属。
- #1064 `fcb03d30c` 在隔离 Redis 8.12.2 验证超时和空闲断开后连接 ID 更换及恢复后单次写入。#1124 `1288f8113` 验证类型化任务唯一锁、Queue Fake、链式交接、取消释放和独立 Worker。

- `cargo test --locked -p openrust-framework --test request_body_timeout --test request_route_limits --test request_timeout -- --test-threads=1` 退出 0，共 14 项。真实 TCP 验证零碎数据累计等待触发 408、收到 16 KiB 后刷新等待额度、关闭正文超时及既有路由超时。正常上传通过透明 Tower 中间件，原始读取和上传后原始读取均独立受限，超大头部、文本和文件的路由额度返回 413。见 `target/tmp/laravel-upstream-p0/p0-final-http.log`。
- `cargo test --locked -p openrust --test artisan_entry artisan_serve_applies_idle_timeout_before_and_between_requests -- --exact` 退出 0。实际 Artisan 服务验收空闲连接、半请求、用过的连接及关闭空闲超时。见 `target/tmp/laravel-upstream-p0/p0-targeted.log`。
- `database_typed_eager` 在临时 SQLite 通过。隔离 MySQL 8.4.13、PostgreSQL 18.7 分别经 `tests/mysql_acceptance.py`、`tests/postgres_acceptance.py` 以同一测试清单中的精确入口运行，各退出 0。无条件的模型宏、构建器和事务入口在查询前拒绝，已有记录不变。带条件查找、创建和更新继续通过，PostgreSQL 还运行开启和关闭语句缓存两组。见 `target/tmp/laravel-upstream-p0/post-cleanup-tests.log` 和 `p0-targeted.log`。
- 简中、繁中和英文的请求、部署与模型说明已更新。VitePress 构建退出 0，检查实际生成的正文和命令页面共 15 页。见 `target/tmp/release-ext-p0-docs/vitepress-after-cleanup.log`。Linux 和 Windows 仍按发布阶段验收。
- 在 `fa48483ff` 加本批源码的独立快照，`cargo fmt --all --check` 与 `cargo clippy --workspace --all-targets --locked -- -D warnings` 均退出 0。见 `target/tmp/laravel-upstream-p0/whole-workspace.log`。数据库夹具容器验收结束后已回收。

### 基线对照

未修改的 `81f2088bf` 独立快照运行以下两个 `request_input` 测试，各退出 101，与候选首次扩跑的失败一致。证据见 `target/tmp/laravel-upstream-p0-baseline/request-input-control.log`。

- `real_http_native_route_responses_run_through_response_preparation` 的 204／304 响应头断言失败。
- `real_http_normalizes_input_bags_and_keeps_application_exceptions_separate` 的字符串保留尾随 U+200B，与预期不符。

### #1166 其余入口源码核对

| 入口 | 已有保护与剩余工作 |
| --- | --- |
| JSON 解析与规范化 | `caa896acc` 的 `request_route_limits` 10 项通过。非空对象和数组分别计入 512 和 128 字节，512 字节限额路由验证正文未超限时的 413 与同数量空容器的 200。 |
| 表单验证回跳与会话 | `8dd4d3c57` 在复制前限制 256 KiB 和 4096 个分配单位。`validation_web` 等 6 项验证同名查询参数、命名错误包、密码过滤、重定向与闪存。数组在首个无法保留的元素处停止，避免按下标脱敏错位。`47b0358b0` 的 `session_http cookie_sessions` 验证明文超过 4096 字节时生产环境跳过会话并保留 XSRF，调试与测试环境返回 500，单独验证加密后超限及跨应用轮换。 |
| 集合规则与字段展示 | `6392f572d` 的 `validation_scalars` 和 `typed_nested_validation` 共 36 项通过。直接检查规范下标及对象键，按需生成意外键列表，`:unexpected` 限 4 KiB。覆盖重复下标、前导零和千元素数组。 |
| Precognition | `b7dc4dc5d` 共享原始请求头并直接匹配字段。MySQL 夹具下 23 项通过，浏览器辅助用例按配置忽略。 |
| Reverb | `a878578e2` 的 `cargo test --locked -p openrust-reverb --test transport subscription_` 两项通过。真实 WebSocket 在公开频道忽略无效 `channel_data`。presence 频道对相同无效数据先拒绝错误签名（4009），签名通过才报告成员格式错误（4200），同连接随后成功加入且人数为 1。 |

## 框架发布差异

| 提交 | 上游主题 | 状态 | 本地核对 |
| --- | --- | --- | --- |
| [`2fcf24b5`](https://github.com/laravel/rust-framework/commit/2fcf24b57d115a2013806e7cb8af133aa3cd33fc) | Bump cookie from 0.18.2 to 0.18.3 (#382) | WSL2 定向已验收 | [Cookie 依赖更新](#cookie-依赖更新)覆盖真实 HTTP、CSRF 和测试客户端。 |
| [`3f098590`](https://github.com/laravel/rust-framework/commit/3f098590b5ee45815644b232a6f54ab6e9d19c72) | Preserve URL fragments in pagination links (#384) | WSL2 定向已验收 | SQLite、MySQL 和 PostgreSQL 的真实 HTTP 响应已复验。[分页链接与模型游标](#分页链接与模型游标)。 |
| [`bc634f72`](https://github.com/laravel/rust-framework/commit/bc634f723988f7e07083d4f0e3a111576384d78a) | Add local PostgreSQL guidance to installation guide | 三语文档与应用入口已验收 | [本地 PostgreSQL 安装](#本地-postgresql-安装)记录 Docker Compose、Artisan 和 HTTP 实测。 |
| [`b57ebe43`](https://github.com/laravel/rust-framework/commit/b57ebe435e34592daf93c48ca04f88c30d5fc03c) | Fail fast on refused database connections (#394) | PostgreSQL、MySQL 实测通过 | [数据库连接遭拒时的快速失败](#数据库连接遭拒时的快速失败)。 |
| [`7e396036`](https://github.com/laravel/rust-framework/commit/7e396036dee0c5fb7b1fb8052b2e196407152ed4) | Set TCP_NODELAY on accepted connections (#391) | 真实套接字已验收 | [HTTP 接收连接的 TCP_NODELAY](#http-接收连接的-tcp_nodelay)。 |
| [`a1b542bf`](https://github.com/laravel/rust-framework/commit/a1b542bf6e3f31064646c273703040922f805aca) | Keep model values intact when an update fails (#395) | 三库 HTTP 定向已验收 | [声明式模型更新失败后的实例状态](#声明式模型更新失败后的实例状态)。 |
| [`3693a2dc`](https://github.com/laravel/rust-framework/commit/3693a2dc291f2c0508ca3209cac50f0087fa7f05) | Accept journal_mode, synchronous, and busy_timeout in SQLite URLs (#401) | WSL2 定向已验收 | [SQLite 连接配置](#sqlite-连接配置)。 |
| [`a748eb4f`](https://github.com/laravel/rust-framework/commit/a748eb4faf53635607e94fae70a7c8ba3c5cc66a) | Optimise builds by compiling drivers once (#549) | 已核对本项目驱动边界 | 数据库查询经共享连接和物理会话分发，队列经 `QueueFuture` 与驱动 trait 分发。见[原生驱动复核](#postgres-statement-lookup)。 |
| [`b012bad0`](https://github.com/laravel/rust-framework/commit/b012bad0dbd780eea28bb48a3fa18e1d6ab40b9f) | Rebuild SQLite tables whose definitions have comments (#603) | SQLite Schema Builder 已验收 | [SQLite 重建含 SQL 注释的表](#sqlite-重建含-sql-注释的表)。 |
| [`337a0881`](https://github.com/laravel/rust-framework/commit/337a0881bfc79e8b6c2588027274e5dd66e92d15) | Round elapsed times before choosing their unit (#600) | HTTP 与 Artisan 定向已验收 | [耗时单位舍入](#耗时单位舍入)覆盖毫秒、秒、分钟进位及日志消息。 |
| [`c495292f`](https://github.com/laravel/rust-framework/commit/c495292f1e114af7e9fffb2c38c64c99befdb42b) | Percent-encode redirect fragments so non-ASCII anchors don't fail (#599) | HTTP 已验收 | [路径和片段的百分号编码](#路径和片段的百分号编码)。 |
| [`43428a0d`](https://github.com/laravel/rust-framework/commit/43428a0d7cc1e92cf40fe3979568822218ea4703) | Keep Faker::between and Faker::future within their bounds (#598) | WSL2 定向已验收 | [Faker 时间区间](#faker-时间区间)覆盖 HTTP 时钟、负 Unix 时间和亚秒区间。 |
| [`79b28182`](https://github.com/laravel/rust-framework/commit/79b28182b09e0e64c883181cfb28ee8d0b200118) | Keep belongs_to_many from slowing compilation in relation cycles (#552) | 循环关系编译及三库已验收 | [循环多对多关系](#循环多对多关系)。 |
| [`a0dc51c5`](https://github.com/laravel/rust-framework/commit/a0dc51c56e2edc79411b04ff41a6d99d8e9a596c) | Send IS NULL and IS NOT NULL for null filters on Meilisearch (#539) | 已等价且实测 | [Meilisearch 空值筛选](#meilisearch-空值筛选)覆盖模型条件、HTTP 和实际索引。 |
| [`c3aa9e73`](https://github.com/laravel/rust-framework/commit/c3aa9e7399cd2fb52c007a8fe1ef2727ad1536ed) | Index handler names for route() in templates (#516) | WSL2 定向已验收 | 路由表按活动处理器建立完整路径和分段后缀索引。见 [MiniJinja 处理器索引](#minijinja-处理器索引)。 |
| [`caee03f5`](https://github.com/laravel/rust-framework/commit/caee03f56721e01976db8b5727d526d89f69edfe) | Write decimals without an exponent (#432) | HTTP 与三库已验收 | [Decimal 的十进制文本与零值小数位](#decimal-的十进制文本与零值小数位)。 |
| [`9c7cb180`](https://github.com/laravel/rust-framework/commit/9c7cb18009ed2a8fafc4b51c96bb70d45b15704c) | Refuse to truncate a query that chooses rows (#423) | 三库查询构建器已验收 | [限制行范围的查询拒绝 truncate](#限制行范围的查询拒绝-truncate)。 |
| [`20df5f7f`](https://github.com/laravel/rust-framework/commit/20df5f7f96c9ee43983e887d1261363924e1ddec) | Drop serde_json arbitrary_precision in favor of raw_value (#493) | HTTP、类型化数据库 JSON 与 MiniJinja 数值定向已验收 | [重复键下的精确 JSON 数值](#重复键下的精确-json-数值)、[原始 JSON 数字输入](#原始-json-数字输入)、[类型化数据库 JSON 数值](#类型化数据库-json-数值)、[MiniJinja 视图数据数值](#minijinja-视图数据数值)和[请求输入树的 JSON 数值](#请求输入树的-json-数值)。[自定义规则的精确数字](#自定义规则的精确数字)已通过真实 HTTP 验收。[声明式 DTO 的精确数字](#声明式-dto-的精确数字)已通过真实 HTTP 验收。 |
| [`4e35870b`](https://github.com/laravel/rust-framework/commit/4e35870b510064a0027b36390e2f11fc577f9cef) | Pick of-many rows with a grouped max or min join (#614) | 三库定向已验收 | [关系分组选行](#关系分组选行)覆盖直接、多态、穿透和原生 UUID。 |
| [`414adcfd`](https://github.com/laravel/rust-framework/commit/414adcfda84582721248254fdd5732a65d50867c) | Match percent-encoded paths in Request::resembles (#608) | HTTP 已验收 | [路径和片段的百分号编码](#路径和片段的百分号编码)。 |
| [`d8b968f1`](https://github.com/laravel/rust-framework/commit/d8b968f10ad6458eaba85518a6345f877099e10d) | Keep the lock on aggregates of locked queries (#615) | 三库查询构建器已验收 | [聚合查询的行锁](#聚合查询的行锁)记录双事务冲突与三库查询结果。 |
| [`52348ff3`](https://github.com/laravel/rust-framework/commit/52348ff3c66c20aed8e082886511d9b6e456c10f) | Create ULID columns as varchar(26) on PostgreSQL (#569) | 三库 Schema 定向验收通过 | [PostgreSQL ULID 列与索引](#postgresql-ulid-列与索引)记录列定义、绑定查询的执行计划和其他驱动回归。 |
| [`5052144d`](https://github.com/laravel/rust-framework/commit/5052144da8c2ac5f82e7d390dce1e54e129cfa74) | Optimize HTTP request hot path and eliminate unused tracing overhead (#443) | 请求跨度、生命周期快照和 CORS 来源时机已核对 | [HTTP 内核取消与请求跨度](00-02/lr-02-http-testing.md#cancelled-http-request-span) · [HTTP 生命周期快照](00-02/lr-02-http-testing.md#deferred-http-lifecycle) · [CORS 来源判定](00-02/lr-02-http-testing.md#cors-incoming-origin)。 |
| [`8e5cd9b7`](https://github.com/laravel/rust-framework/commit/8e5cd9b7918d1bc53e1bda85065f3d4a66903118) | Release 0.1.5 | 历史发行快照 | 变更限上游框架版本及锁文件。行为按对应提交登记。 |
| [`3d0c025b`](https://github.com/laravel/rust-framework/commit/3d0c025b14871085b1e098b354c0d29e1c98aa46) | Trust only the calling proxy for a wildcard or Laravel Cloud, so a client's own X-Forwarded-For entries can't pick its IP address. (#675) | WSL2 定向已验收 | [可信代理通配配置](#可信代理通配配置)。Laravel Cloud 自动检测属于上游平台集成。 |
| [`0ca4099a`](https://github.com/laravel/rust-framework/commit/0ca4099a12b0d63e9bfa692a973b26fda1c379c5) | Vary "such as" phrasing in the guides | 上游措辞调整 | 变更范围为 47 个指南的举例措辞。OpenRust 的三语章节和命令对照见[导航账本](laravel-rust-navigation.md)。 |
| [`9afec691`](https://github.com/laravel/rust-framework/commit/9afec691d8cb3c50b75312666addb5ee111a1e43) | Let a validated input struct also derive db::Json | WSL2 定向已验收 | [验证 DTO 与数据库 JSON 派生](#验证-dto-与数据库-json-派生)。 |
| [`16374f69`](https://github.com/laravel/rust-framework/commit/16374f69e781737d006cb83742766855ccb07669) | Copy request body chunks as they arrive so a body sent a byte at a time holds only its own bytes. (#619) | HTTP 和缓冲区生命周期已验收 | [请求正文分块缓冲](#请求正文分块缓冲)。 |
| [`3d7640d1`](https://github.com/laravel/rust-framework/commit/3d7640d162a0815e9d68db28e3555bea60f7635c) | Update multer to 4.0.0-rc.1 so a slowly sent multipart body is scanned once. (#616) | WSL2 定向已验收 | [multipart 流式边界](#multipart-流式边界)。 |
| [`c2e5fa1b`](https://github.com/laravel/rust-framework/commit/c2e5fa1b3c706b6a1a846fe9e40a5f541ee3737f) | Walk JSON input with one path buffer so a long key no longer makes TrimStrings and ConvertEmptyStringsToNull quadratic. (#638) | WSL2 定向已验收 | [JSON 转换路径和路由预算](#json-转换路径和路由预算)。 |
| [`8a64edbd`](https://github.com/laravel/rust-framework/commit/8a64edbd68605a60de031522f34c0ac6fd6a102e) | Implement Send and Sync for relation fields so proving a model Send no longer walks every model its relations reach. (#688) | Rust 1.95 定向已验收 | [单条和集合字段](#循环模型关系的-send-和-sync)及[多态所属字段](#循环多态所属字段)均通过实际消费者验收。 |
| [`7e1ad76a`](https://github.com/laravel/rust-framework/commit/7e1ad76a9cefbfe39f0fade31560c33253ab5c1b) | Release 0.1.6 | 历史发行快照 | 变更限上游框架版本及锁文件。行为按对应提交登记。 |
| [`5f884f0f`](https://github.com/laravel/rust-framework/commit/5f884f0f7664235008e75046fc16d2a8eb98cd33) | Make typed input decoding about 6x faster (#743) | 路径复用已验收 | [类型化请求的密码路径复用](#类型化请求的密码路径复用)记录 OpenRust 的对应实现和剩余测量。 |
| [`bafec364`](https://github.com/laravel/rust-framework/commit/bafec36470de8f2823bf9988886192edff41d09b) | Sort a list sent as an object keyed by index once per decode instead of once per reading. (#704) | WSL2 定向已验收 | [JSON 数字键列表与排序复用](#json-数字键列表与排序复用)。 |
| [`6e9fbe65`](https://github.com/laravel/rust-framework/commit/6e9fbe6530c6adac94f2f06605bfdece777a815f) | Offer a placeholder the text that first decoded its type so each later value of it costs no extra reading. (#707) | Rust 适配，真实 HTTP 已验收 | [重复序列字段的占位文本](#重复序列字段的占位文本)。 |
| [`ab97e272`](https://github.com/laravel/rust-framework/commit/ab97e27297bcc61aff83cf34a8501bda3bba340d) | Skip settled sequence items and bound retry work in typed decoder (#756) | WSL2 定向已验收 | [声明式序列诊断](#声明式序列诊断)、[类型化解码重读预算](#类型化解码重读预算)及 [Serde 序列跳读与回退](#serde-序列跳读与回退)。 |
| [`abdcdee3`](https://github.com/laravel/rust-framework/commit/abdcdee392f4ab827f102318965c7d58a727ff26) | Index jobs on (queue, id) for ordered PostgreSQL queue polling | WSL2 定向已验收 | [数据库队列按序领取](#数据库队列按序领取)。 |
| [`ac8c82a4`](https://github.com/laravel/rust-framework/commit/ac8c82a429f430254b21cc0119b1091a3a7dc809) | Scale JSON key budget with LimitBody, remove quadratic validation path walks, and cap error bytes | WSL2 定向已验收 | [JSON 键预算](#json-键预算)、[验证路径遍历](#验证路径遍历)及[验证错误报告上限](#验证错误报告上限)。 |
| [`ba5196da`](https://github.com/laravel/rust-framework/commit/ba5196daff1aad3073b2648e571af81d179fa083) | Keep a zero decimal's scale when displaying it | HTTP 与三库已验收 | [Decimal 的十进制文本与零值小数位](#decimal-的十进制文本与零值小数位)。 |
| [`213c0c6e`](https://github.com/laravel/rust-framework/commit/213c0c6eba5e92397db374d19fed2d7ede859e81) | Make connections sticky by default | WSL2 定向已验收 | 省略 `sticky` 时启用，显式关闭仍然生效。[读写路由与模型创查](#读写路由与模型创查)。 |
| [`9cfcd9c5`](https://github.com/laravel/rust-framework/commit/9cfcd9c5aa249a4bcd08ffd761a0c343ff4a6720) | Read from the writer in first_or_create and update_or_create | WSL2 定向已验收 | 模型 Builder、类型化模型和关系的首次查找使用写库。[读写路由与模型创查](#读写路由与模型创查)。 |
| [`22588738`](https://github.com/laravel/rust-framework/commit/22588738f1df868c71368b6df9c88958f67df816) | Merge pull request #781 from MElkmeshi/fix/decimal-zero-scale | 随零值小数位验收 | [Decimal 的十进制文本与零值小数位](#decimal-的十进制文本与零值小数位)。 |
| [`30566766`](https://github.com/laravel/rust-framework/commit/3056676606216513a1e74292c9f072ffb1e806d7) | Define migrations at module level with grouped path resolution | 定向已验收 | [根应用模块级迁移声明](#根应用模块级迁移声明)与[扩展 Provider 迁移声明](#扩展-provider-迁移声明)。统一连接签名待续。 |
| [`b235f0c8`](https://github.com/laravel/rust-framework/commit/b235f0c8ab8af4f204561cdb0a833ee027c25ba7) | Read SQLite decimals without float noise after SQL arithmetic | WSL2 定向已验收 | [SQLite 定点小数](#sqlite-定点小数)。 |
| [`fbd863b0`](https://github.com/laravel/rust-framework/commit/fbd863b0c7dd25ef61be660a3674617b1d196bb6) | Accept trailing zeros for %f in date_format (#568) | WSL2 定向已验收 | [小数秒格式验证](#小数秒格式验证)。 |
| [`0e7f8582`](https://github.com/laravel/rust-framework/commit/0e7f8582ed4e951d669e9457cb5b145099b57f89) | Keep the sender's display name with the SES transport (#791) | 本地协议已验收 | [SES v2 发件人显示名](#ses-v2-发件人显示名)覆盖实际 AWS SDK 和独立 Artisan。 |
| [`8e0b66ef`](https://github.com/laravel/rust-framework/commit/8e0b66eff231300042814bbc72b153f0ca1288fd) | Add internal upgrade guide for v0.2.0 | 历史升级指南 | 后续 v0.3.0 指南已按本项目的实际迁移和依赖入口交付。[三语升级指南和骨架技能](#三语升级指南和骨架技能)。 |
| [`9d3d535f`](https://github.com/laravel/rust-framework/commit/9d3d535fdf1b9b3a15ec7de65dffc001a37581f1) | Release 0.2.0 | 历史发行快照 | 变更限上游框架版本及锁文件。行为按对应提交登记。 |
| [`6156f0e7`](https://github.com/laravel/rust-framework/commit/6156f0e728fb6be768c8c095f7a5f5e57cead6b7) | Add Upgrading guide to documentation | 三语源码升级入口已验收 | [三语升级指南和骨架技能](#三语升级指南和骨架技能)。 |
| [`573bfd8e`](https://github.com/laravel/rust-framework/commit/573bfd8e50d021914628a42cde6bc776a261b28f) | Update docs-path script command to use Node | Windows 与 WSL2 已验收 | [三语升级指南和骨架技能](#三语升级指南和骨架技能)。 |
| [`2386c07e`](https://github.com/laravel/rust-framework/commit/2386c07eddd286b322e14160cfc50ecf9fe2c662) | Select a model's columns by name, so an added column doesn't break prepared statements (#886) | 三库定向已验收 | [声明式模型的默认投影](#声明式模型的默认投影)覆盖在线增加列、显式通配投影和分组查询。 |
| [`e46420be`](https://github.com/laravel/rust-framework/commit/e46420bec307ee62b08d01850a7557fdcf740a71) | Support Inertia DevTools in local applications (#892) | 服务端与 Chrome 扩展面板已定向验收 | [Inertia 本地 DevTools](#inertia-本地-devtools)。 |
| [`944251ef`](https://github.com/laravel/rust-framework/commit/944251efc7aa8bc86edf76efe6ee403fca2b5c82) | Run fallbacks only for GET and HEAD, and register the API fallback (#890) | WSL2 定向已验收 | [后备路由和 API 错误验收](#后备路由和-api-错误)。 |
| [`56caf1ae`](https://github.com/laravel/rust-framework/commit/56caf1ae636d54c9fe3435d52d225a66e9a998ce) | Shorten dependency error locations on Windows (#907) | Windows 路径与 HTTP 已验收 | [依赖错误位置](#依赖错误位置)覆盖 Cargo 注册表、Git 检出及 JSON／HTML 诊断。 |
| [`696ce0e3`](https://github.com/laravel/rust-framework/commit/696ce0e39e250101369b8f964267610471964355) | Reject URLs with empty host labels (#759) | HTTP 定向已验收 | [URL 域名空标签](#url-域名空标签)覆盖经典规则、声明式输入和字符串助手。 |
| [`acd419fc`](https://github.com/laravel/rust-framework/commit/acd419fc15a88666abf19b2eb6d954063c78cdbc) | Don't start an empty line when word wrapping a leading or repeated space (#515) | WSL2 定向已验收 | [原生字符串的缩写与换行](#原生字符串的缩写与换行)。 |
| [`e8d4bb19`](https://github.com/laravel/rust-framework/commit/e8d4bb19f2340a00d499ca5d8c3a4057b1a238f8) | Require sqlx 0.9.1, so a select * keeps working after a column is added | WSL2 定向已验收 | [PostgreSQL 迁移后的缓存查询](#postgresql-迁移后的缓存查询)。 |
| [`5e97599a`](https://github.com/laravel/rust-framework/commit/5e97599a08d77528d186f8e76cde5ffb931f58d0) | Import every row into the search index when indexed() orders the query (#912) | WSL2 三库定向已验收 | [搜索导入的主键分页](#搜索导入的主键分页)。 |
| [`cda4ae61`](https://github.com/laravel/rust-framework/commit/cda4ae61d473d0524794cf16771954af06d00f10) | Carry the request's CSP nonce on the built-in error pages | WSL2 定向已验收 | [内建错误页 CSP nonce](#内建错误页-csp-nonce)覆盖调试样式、属性转义、请求隔离和 JSON 响应。 |
| [`6585b2ae`](https://github.com/laravel/rust-framework/commit/6585b2ae3315c6645a87e2f8e282328859d618fc) | Use SKIP LOCKED in the database queue driver | WSL2 定向已验收 | [数据库队列按序领取](#数据库队列按序领取)。 |
| [`e84397a3`](https://github.com/laravel/rust-framework/commit/e84397a354a69cb85780476354c297c9c561f49f) | Use the PostgreSQL full-text index when mixing text and full_text search fields | WSL2 三库定向已验收 | [PostgreSQL 混合文本搜索](#postgresql-混合文本搜索)。 |
| [`e50393ef`](https://github.com/laravel/rust-framework/commit/e50393ef223370163a1182b1be3c16a99e8fca59) | Apply workflow:cancel's limit to unfinished runs only (#588) | WSL2 三库定向已验收 | `workflow:cancel` 按 ID 降序对未结束运行应用全局数量上限。见[工作流批量取消的筛选上限](#工作流批量取消的筛选上限)。 |
| [`e95c5c27`](https://github.com/laravel/rust-framework/commit/e95c5c2768fe0720cf6fc3d872114a3951f10648) | Use the chain's connection and queue for batches in a chain (#825) | WSL2 三库定向已验收 | `queue::batch` 分别继承外层类型化任务链的显式连接和队列，批次覆盖仅作用于当前批次。见[类型化链内批次路由](#类型化链内批次路由)。 |
| [`3a86fe7a`](https://github.com/laravel/rust-framework/commit/3a86fe7a98866496b723d68aab4cf6793e66d9da) | Unify PostgreSQL schema drops and preserve extension objects on migrate:fresh | WSL2 定向已验收 | [PostgreSQL 迁移清理](#postgresql-迁移清理)。 |
| [`706063e4`](https://github.com/laravel/rust-framework/commit/706063e482cc4711c0872f9c22099b2c7ca85eca) | Report inherited chain routing on faked chained batches and add worker tests | WSL2 三库定向已验收 | `QueueFake` 与 Worker 共用继承规则，首批次、后续批次和嵌套检查均可读取连接及队列。见[类型化链内批次路由](#类型化链内批次路由)。 |
| [`1aa4aadf`](https://github.com/laravel/rust-framework/commit/1aa4aadfe05ecb495b4b980a152622d4b6aec00a) | Drop channel response producers on disconnect and add Sender::closed() | 已定向验收 | [流式响应通道取消](#流式响应通道取消)覆盖断开、正文丢弃、背压、服务关停和强制截止。 |
| [`b8ed4bca`](https://github.com/laravel/rust-framework/commit/b8ed4bcabe1ff9c7cfb9b8f6760c39eb194c0f09) | Join grouped max or min directly for of_many without row_number() | 三库定向已验收 | [关系分组选行](#关系分组选行)以分组极值连接筛选候选，并保留外层关系的投影与写入入口。 |
| [`512142a3`](https://github.com/laravel/rust-framework/commit/512142a38d56bb38b58f08d9849696429bcfa57a) | Add PendingRequest::redact_url and redact Slack webhook URLs | HTTP 定向已验收 | [出站 HTTP URL 脱敏](#出站-http-url-脱敏)覆盖出站事件、请求记录和 Slack 投递。 |
| [`4c896dff`](https://github.com/laravel/rust-framework/commit/4c896dffdbdc54f56064eaf9bb067bbc2610336d) | Run a job the worker reserves as it stops | 本地 Worker 消费者已验收 | [数据库领取](#worker-关停时的数据库领取)、[Redis 领取](#worker-关停时的-redis-领取)、[SQS 与 Cloud Agent 领取](#worker-关停时的-sqs-与-cloud-agent-领取)、[Beanstalkd、故障转移和自定义领取](#worker-关停时的-beanstalkd故障转移和自定义领取)均有消费者证据。发布环境继续验收。 |
| [`e4fc068e`](https://github.com/laravel/rust-framework/commit/e4fc068eb7d8ba1f5e0b851acd5fad854f0b7927) | Inline correlated subqueries for with_exists, with_max, and with_min | WSL2 三库定向已验收 | [直接子关系的聚合投影](#直接子关系的聚合投影)与[连接表存在投影和独立加载](#连接表存在投影和独立加载)。 |
| [`d609a97c`](https://github.com/laravel/rust-framework/commit/d609a97cc6bb2977479cc0298a2c53b45630e61e) | Cleanliness and readability pass across the framework (#944) | CORS 来源与预检、流式通道已定向验收 | [CORS 预检响应](#cors-预检响应)与[流式通道及追踪上下文](#流式通道及追踪上下文)。其余模块继续核对。 |
| [`2c76f273`](https://github.com/laravel/rust-framework/commit/2c76f27360ce704e4f8b3064e70b8c52d8a9038e) | Replace sqlx with direct tokio-postgres, mysql_async, and rusqlite drivers (#956) | 部分实现 | PostgreSQL 默认走[原生驱动](#postgresql-默认原生驱动)，已验证具名、无名语句、[固定测试事务](#postgresql-原生固定测试事务)、[测试库管理](#postgresql-原生测试库管理)及 [Artisan 建库和快照](#postgresql-原生迁移建库和快照)。原生 SQLite、MySQL 及旧公开类型继续按[数据库接口迁移范围](#数据库接口迁移影响)处理。 |
| [`73866f46`](https://github.com/laravel/rust-framework/commit/73866f4691b22aa61cc416da8e9a5d6c9fc8a580) | Polish internal database driver layer (#960) | 原生执行边界已核对，PostgreSQL 查找已回归 | [原生驱动复核](#postgres-statement-lookup)记录借用 SQL、参数类型、缓存复用及失效。 |
| [`a8838a5a`](https://github.com/laravel/rust-framework/commit/a8838a5af5d54e794fc43c78376b9485e1f856b9) | Compile the PostgreSQL driver on Windows (#967) | Windows 原生消费者已实测 | Unix 套接字调用只在 Unix 编译。Windows 拒绝非空套接字配置，普通 TCP 已通过实测。见[最低工具链账本](rel-v01-msrv.md)的 `2c7259b4e` 与[当前 Windows 数据库 TLS](rel-v01-msrv.md#rel-v01-5af36abe7-database-tls)。 |
| [`3cfdf445`](https://github.com/laravel/rust-framework/commit/3cfdf445d309813c0ad27412a21fbec8bec2b908) | Read queued models again from the connection they were read from (#941) | WSL2 三库定向已验收 | [队列模型的来源连接](#队列模型的来源连接)。 |
| [`5abd67db`](https://github.com/laravel/rust-framework/commit/5abd67db023d37f96e52bf5189cee572e17be3e3) | Ignore cross-origin referrers in Redirect::back() (#617) | WSL2 定向已验收 | [同源回跳](#redirect-和-inertia-同源回跳)。 |
| [`312d4b4b`](https://github.com/laravel/rust-framework/commit/312d4b4bc873fc76f9d5646eec289dda15b98f9e) | Keep acronyms together in str plural and singular | WSL2 定向已验收 | [原生字符串的缩写与换行](#原生字符串的缩写与换行)。 |
| [`4e628c2e`](https://github.com/laravel/rust-framework/commit/4e628c2eb7d02316bbbf653c366f68b03345bc68) | Keep PostgreSQL OIDs for typed NULLs and Decimal, and detect pinned test transactions (#1009) | PostgreSQL 参数类型已定向验收 | [PostgreSQL 类型化参数与语句缓存](#postgresql-类型化参数与语句缓存)。固定测试事务通过[失效计划验收](#postgresql-固定测试事务的失效计划)。[PostgreSQL 多义绑定和 MariaDB 空向量](#postgresql-多义绑定和-mariadb-空向量)及 [UUID 和 INET 字符串绑定](#postgresql-uuid-和-inet-字符串绑定)已通过定向验收。 |
| [`e3798fb8`](https://github.com/laravel/rust-framework/commit/e3798fb8649ac3b934aecc65a6edd5057697620b) | Read only PostgreSQL text types as a String (#999) | 已定向验收 | PostgreSQL 原生与 SQLx 的托管查询使用相同的字符串列类型边界。[PostgreSQL 字符串列解码](#postgresql-字符串列解码)。 |
| [`6f0c7762`](https://github.com/laravel/rust-framework/commit/6f0c7762256583b611c2ad3949a8e709e4c32b2f) | Close connections that send no request (#437) | WSL2 定向已验收 | [HTTP 连接空闲超时](#http-连接空闲超时)。 |
| [`8ce69635`](https://github.com/laravel/rust-framework/commit/8ce69635d22eb8f60131923089b6b7aa475aec03) | Mint a fresh session ID when the store has no entry (#1010) | WSL2 定向已验收 | [会话记录缺失时轮换 ID](#会话记录缺失时轮换-id)。 |
| [`eb0a7abd`](https://github.com/laravel/rust-framework/commit/eb0a7abda9bb998232ab8f8dc0c409dfa711f904) | Return 403 TokenMismatch with X-CSRF-Error header instead of 419 | WSL2 定向已验收 | [CSRF 403 验收](#csrf-403)。专项和最终平台复验继续。 |
| [`bc754480`](https://github.com/laravel/rust-framework/commit/bc7544803dc5e9febf103a8125de768fa05aafab) | Don't upgrade the runner's MySQL when installing database clients | 上游 CI 专用 | 上游给安装命令增加 `--no-upgrade`。本项目通过隔离夹具使用固定客户端和服务器。[Windows 数据库 TLS 验收](rel-v01-msrv.md#rel-v01-5af36abe7-database-tls)。 |
| [`3d6f457d`](https://github.com/laravel/rust-framework/commit/3d6f457d90e0366313433dd85f8cc7da8fb99a52) | Prepare the upgrade guide for v0.3.0 | 三语交付已核对 | 本项目开发文档从源码和锁定依赖迁移。见[三语升级指南和骨架技能](#三语升级指南和骨架技能)。 |
| [`e67594d1`](https://github.com/laravel/rust-framework/commit/e67594d1f2f941b69cd873c1f20aee96cce907c7) | Release 0.3.0 | 当前固定框架基线 | 该提交更新上游框架版本及锁文件。项目发行版本与制品由本地交付矩阵管理。[固定基线](../plans/laravel-rebuild-baseline.md)。 |

### CSRF 403

框架通过 `openrust::http::middleware::TokenMismatch` 暴露固定基线的异常类型。现有 `HttpError::TokenMismatch` 以该类型作为错误来源。令牌失配返回 403 并附带 `X-CSRF-Error: token-mismatch`，API 错误代码仍为 `csrf_token_mismatch`。独立验证普通权限 403 与 origin-only 来源拒绝。显式的应用 419 使用通用状态族错误页。 [固定上游差异](https://github.com/laravel/rust-framework/commit/eb0a7abda9bb998232ab8f8dc0c409dfa711f904)

基于 `5b543205a` 及本批实现，WSL2 Linux x86_64 以 Rust 1.95.0 执行 `cargo test --locked --offline -p openrust-framework --test csrf --test error_page_tutorial --test routing_groups --test precognition_http --test broadcasting --test testing_request_builder --test test_response_auth -j 2`，45 项通过。需额外固定浏览器夹具的 Precognition 用例按测试声明跳过。真实 HTTP 核对缺失和错误令牌、伪造方法、过期 Inertia 表单的 303 与一次性会话闪存、自定义错误和普通 403。Artisan 验证错误页发布与路由缓存。修正错误页验收夹具的应用 Locale 和过时的错误页优先级断言。三语站点构建和两种部署路径的 24 项页面检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/csrf-v030-`。

同平台的 `cargo test --locked --offline -p openrust --test route_catalog_lifecycle --test router_groups --test welcome -j 2` 通过 45 项，覆盖偏好表单实际 TCP 和路由文件的 CSRF 边界。采用 Docker MySQL 8.4 的 `cargo test --locked --offline -p openrust-fortify -p openrust-passport -p openrust-socialite --test auth_http --test authorization_code --test local_login -j 2` 通过 68 项，3 项按测试声明跳过。另有 Passport 和 Fortify 断言及 Webhook／Passkeys 脚本已迁移，相应专项套件继续复验。

`cargo test --locked --offline -p openrust-framework --features inertia,sanctum --test csrf --test sanctum_authentication --test inertia_validation --test inertia_errors -j 2` 通过 17 项。默认跳过的 PostgreSQL 用例随后通过独占 Docker PostgreSQL 18 执行 `cargo test --locked --offline -p openrust-framework --features inertia,sanctum --test sanctum_authentication -j 2 bearer_and_spa_over_http_with_postgres -- --ignored --exact`，1 项通过，其中包含多组完整会话 HTTP 和 Artisan 修剪流程。

### 后备路由和 API 错误

基于 `c88b66885` 及本批实现，`Route::fallback`、`Route::fallback_with` 和 `Router::fallback` 通过 GET 注册并隐式支持 HEAD。未知的其他方法返回 404，跳过后备处理器、会话与 CSRF 等路由中间件。已知普通路由保留 405 方法集合与自动 OPTIONS。异常处理可读取匹配作用域中的路由信息，API 默认返回 JSON 404／405，应用仍可显式选择响应格式。

API 路由文件注册时自动加入前缀后备。应用可在同一组覆盖它。测试覆盖多段前缀、精确前缀及空前缀，并验证同一路径上 Web 和 API 方法并存时的 405。匹配精确前缀的可选参数限于带前缀的 API 后备。Web 分组继续沿用原有前缀根匹配。根应用的 Inertia 后备删除了专用 CSRF 排除。 [固定框架差异](https://github.com/laravel/rust-framework/commit/944251efc7aa8bc86edf76efe6ee403fca2b5c82) · [固定骨架差异](https://github.com/laravel/rust/commit/512cd521b257ad16b81d60acba84300e070cf78d)

WSL2 Linux x86_64 与 Rust 1.95.0 执行 `cargo test --locked --offline -p openrust-framework -p openrust --test api_prefix_boundary --test routing_shortcuts --test routing_groups --test routing_params --test routing_encoded_path --test routing_named --test routing_resolution --test route_catalog_lifecycle --test router_groups -j 2`，26 项通过。覆盖 TCP、应用测试请求、Artisan 路由清单及路由缓存重启。三语站点构建和两种部署路径的 12 项浏览器内容检查通过。`cargo fmt --all --check` 通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/fallback-v030-`。

同平台执行 `cargo test --locked --offline -p openrust-framework -p openrust --features inertia,sanctum --test api_prefix_boundary --test inertia_errors --test route_catalog_lifecycle --test starter_testing -j 2`，17 项通过。根应用复验 Inertia 的缺页、共享会话状态和错误组件。最终平台随 REL-V01 复验。

复核骨架 `af5a71e6`。固定 v0.3.0 骨架已由框架接管 API 默认后备和 Web 的方法分流。OpenRust 在 `490d0d561` 的默认根应用实际二进制上通过 12 个 TCP 请求。`GET`、`HEAD`、`POST`、`PUT`、`PATCH`、`DELETE` 请求未知 API 和 Web 路径均为 404。API 在 `Accept: text/html` 下仍返回 JSON 媒体类型，且未设置会话 Cookie。HEAD 正文为空，Web 缺页保持 HTML。复用上述 Inertia 和三语验收。日志为 `target/tmp/rel-v01-wsl/lr02-route-stack/skeleton-default-fallback-af5a71e6.log`。 [固定骨架差异](https://github.com/laravel/rust/commit/af5a71e6cc376e17101377af2498388d3012c1b6)

### 会话记录缺失时轮换 ID

基于 `b55ee690d` 及本批实现，HTTP 的 `StartSession` 只尝试恢复格式有效的来访 ID。存储返回缺失时生成新的随机 ID 并按新会话保存。有效空会话保留原 ID，驱动读取失败沿用错误响应。恢复尝试在来访 ID 的会话锁内读取，保留并发保存与失效的行为。Cookie 驱动缺失、篡改或过期的载荷也会使指针换成新 ID。Null 驱动总是启动新会话。独立 `Store::start` 沿用显式 ID 的加载契约。 [固定框架差异](https://github.com/laravel/rust-framework/commit/8ce69635d22eb8f60131923089b6b7aa475aec03)

WSL2 Linux x86_64 与 Rust 1.95.0 执行 `cargo test --locked --offline -p openrust-framework --test session_http --test session_database --test typed_session --test csrf --test session_devices --test session_authentication -j 2`。Docker MySQL、PostgreSQL 和 Redis 已连接，目标套件共报告 38 项通过。实际 HTTP 覆盖旧 ID 回访、文件清理、Cookie 载荷缺失、Redis 键过期与 MySQL 记录过期，基于 MySQL 存储及 Redis 锁复验并发和异常释放场景。独立存储处理器通过 SQLite、MySQL 和 PostgreSQL。三语站点构建、两种部署路径的 6 项浏览器内容检查和 `cargo fmt --all --check` 通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/session-id-v030-`。

启用 `inertia,sanctum` 后执行 `cargo test --locked --offline -p openrust-framework --features inertia,sanctum --test sanctum_authentication --test csrf --test session_authentication -j 2`，18 项通过，覆盖 SQLite 和 MySQL 的会话认证、SPA 和实际 Artisan 令牌清理。另用独占 Docker PostgreSQL 执行 `cargo test --locked --offline -p openrust-framework --features inertia,sanctum --test sanctum_authentication -j 2 bearer_and_spa_over_http_with_postgres -- --ignored --exact`，1 项通过。最终平台复验归 REL-V01。

### 数据库接口迁移影响

在 OpenRust `c88b66885` 上核对了根应用和框架公开入口。上游 v0.2 的模块声明形如 `db::migrations!(pub fn migrations = "database/migrations")`。v0.3 统一 `Connection`、`Transaction`、`Query`、`Row`、`QueryResult` 和 `ResultSet`，并提供框架自己的三库配置和错误类型。 [上游升级指南](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/upgrade.md)

| 公开契约 | 当前入口与影响 | 待执行的实际消费者 |
| --- | --- | --- |
| 模块级迁移声明与扩展交付 | `build.rs` 生成根应用的编译条目，经 `database::migrations::entries()` 交给 `ApplicationBuilder::with_migrations`。根用户迁移、生成器及 Webhook 服务端和内容审核包的迁移使用 `Transaction`。两个扩展通过 `compiled_migration_assets!` 共用编译与发布入口。 | 根应用 Artisan 创建、执行、回滚和 Schema dump。安装后的独立扩展重新发现并执行 Rust 迁移。 |
| 执行与结果类型 | `Connection::query`、`Transaction::query`、托管连接上的 `query!` 与 `into_query` 使用不带驱动参数的 `Query`。语句返回 `QueryResult`，结果集返回 `ResultSet`。普通查询、托管查询和模型装配统一使用 `Row`。 | [统一查询执行类型](#统一查询执行类型)及[统一数据库行](#统一数据库行)已通过三库。原生入口迁移后复验 `database_sql`、类型化游标和 eager load。 |
| 原生连接、选项与错误 | `database::sqlx`、`Db::connection_for`、`Connection::typed`、`TypedConnection::acquire` 和 `Transaction::native` 公开 SQLx 类型。框架连接池和测试库分配使用各驱动选项。钱包工具的独立 SQLx 依赖按该应用自己的接口核对。 | `database_testing`、`database_seeding`、原生连接租借和失败释放。用 SQLite 文件及 Docker PostgreSQL、MySQL 验证池与事务行为。 |
| 读写路由 | 连接工厂以 `true` 作为 `sticky` 省略值。`first_or_create` 和 `update_or_create` 在写库查找。 | [读写路由与模型创查](#读写路由与模型创查)已覆盖显式关闭 sticky、作用域切换、事务内外和副本滞后。 |

PostgreSQL ENUM、语句缓存、事务池、扩展对象和 SQLite 配置、Decimal 的驱动改动各自保留逐项验收状态。

### 迁移的 Connection 入口

以 OpenRust `9543286a65d8907404885bd0b2c97c7f24abe1a8` 对照固定框架 `e67594d1` 的迁移步骤。使用 `migration!(connection migrate)` 或 `migration!(connection migrate, rollback)` 注册接收 `&Connection` 的函数。迁移器使用选定数据库的写连接，执行成功后记录账本。Artisan 预演沿用连接的 SQL 日志。自定义 `Migration`、旧模板与已有扩展仍可使用 `MigrationContext`。统一 `Transaction` 回调、用户表迁移、生成器与扩展入口的迁移仍待验收。 [固定上游迁移执行器](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/migrations.rs)

WSL2 Linux x86_64 与 Rust 1.95.0 下，构建守卫运行 `cargo test --locked --offline -p openrust-framework --test database_migrations`。SQLite、Docker MySQL 和 PostgreSQL 的 Artisan 迁移、失败重试、回滚和双向预演均通过。PostgreSQL 实际执行 `CREATE INDEX CONCURRENTLY`。SQLite 独立读副本和 `sticky=false` 验证迁移仍从写库读取。旧 PostgreSQL 迁移事务仍能在错误时撤销 Schema 与数据。SQL Server 条目因缺少测试服务未实测。三语站点构建及两个部署路径的 6 项浏览器检查通过。日志在 `target/tmp/rel-v01-wsl/lr03-transaction-migrations/`。

实现提交 `718fe771fca330739f2e96b6da8938f447c38434` 已推送到 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### 迁移的 Transaction 回调

以 OpenRust `b8e196918f171c62e5fd14cd45009158d88a4f25` 核对固定框架的迁移入口和骨架 `43632260`。新增 `migration!(transaction migrate)` 和可选回滚函数，根用户迁移以 `&mut Transaction` 处理用户、密码重置和会话三张表。回调借用迁移器的事务，在相同连接上执行的查询共享该事务。预演复用连接 SQL 日志。MySQL 的迁移 Schema 入口保留隐式提交语义，并在迁移的最外层执行 DDL。 [固定上游迁移执行器](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/migrations.rs) · [上游骨架迁移](https://github.com/laravel/rust/commit/436322600d3171a138559a9b3f37b4893772dbb2)

WSL2 Linux x86_64 与 Rust 1.95.0，经构建守卫以 `--locked --offline` 运行框架 `database_migrations` 和根应用 `migrations` 的 `artisan_migrations_use_a_real`、`migration_and_ledger_commit_together`。根应用三库 Artisan 完成预演、执行及回滚。SQLite 与 Docker PostgreSQL 拒绝插入或删除账本记录时，用户迁移的三个表及对应账本状态均保持一致。Docker MySQL 通过完整迁移流程，SQL Server 条目因缺少测试服务未实测。三语文档构建及两个部署路径的 6 项浏览器检查通过。生成器与扩展的事务回调接入继续核对。日志在 `target/tmp/rel-v01-wsl/lr03-transaction-migrations/`。

实现提交 `354e9b99e6e4445cec991f6ddf15681bbfa58b96` 已推送到 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### 生成 Transaction 迁移

以 OpenRust `18a036aa25f54ede509e14f0f7b95f83a62d679c` 对照固定框架的 `make:migration`。内置空白、建表、改表和通知表生成入口使用 `&mut Transaction`。默认迁移仍只支持向前执行，通知表生成器提供事务回滚函数。已发布的旧自定义模板继续使用原有占位符。新事务模板用 `transaction_registration` 与 `transaction_rollback`。 [固定上游指南](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/migrations.md)

WSL2 Linux x86_64、Rust 1.95.0，经构建守卫运行 `cargo test --locked --offline -p openrust --test migrations artisan_generate`。3 项通过，实际生成的建表、改表、空白、通知表和旧自定义模板均编译。独立 SQLite 应用通过 `stub:publish`、重新构建、Artisan 预演及执行两份生成的迁移，通知表回滚后验证表和账本记录均已移除。三语文档构建及两个部署路径的 6 项浏览器检查通过。日志位于 `target/tmp/rel-v01-wsl/lr03-transaction-migrations/`。

实现提交 `2cd0e34e09715b09c907a901b4a915bb4f0f8b1a` 已推送到 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### PostgreSQL 语句缓存与事务池

基于 OpenRust `3c588e072`。Laravel Rust v0.3.0 在缓存容量为零时使用 `tokio-postgres` 的 `query_typed_raw`，同一批协议消息发送无名 Parse、Bind 与 Execute。现有 OpenRust 的托管 `Query` 和位置参数查询使用 SQLx。SQLx 的无缓存设置控制客户端缓存，`prepare_with` 仍创建命名语句，且准备与执行之间有协议同步边界。旧版实现未找到对应的无名执行路径。 [固定上游驱动](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/driver/postgres.rs) · [PgBouncer 命名语句配置](https://www.pgbouncer.org/config.html#max_prepared_statements)

WSL2 Linux x86_64、Rust 1.95.0、Docker PostgreSQL 18 与 PgBouncer 1.25.2 事务池。关闭命名语句跟踪后，`postgres_uncached_queries_share_pgbouncer_backend` 在两个框架连接复用一个服务端连接时复现 `prepared statement "sqlx_s_1" already exists`。`tokio-postgres` 0.7.18 的独立协议验证在同一配置下完成 48 次写入，并实测无命名语句、枚举和域文本绑定、可空枚举及非法标签 SQLSTATE `22P02`。日志在 `target/tmp/rel-v01-wsl/lr02-route-stack/postgres-pooler-v030-regression.log` 和 `postgres-native-probe/pgbouncer.log`。

工作区候选已把 `statement_cache_capacity=0` 接到原生协议。通过构建守卫运行 `cargo test --locked --offline -p openrust-framework --test database_scalar_derives --no-run`，原 PgBouncer 定向用例通过，覆盖两个框架连接复用同一后端、事务内枚举和域绑定及回滚。SQLite、Docker MySQL、直连 PostgreSQL 和独立 Artisan 的既有标量用例共 4 项通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/postgres-native-v030-`。WSL 构建卷空间不足时持锁回收旧路由测试二进制，卷内可用空间由 1.7 MiB 恢复至 1.7 GiB 后重编。

TLS 使用与固定上游相同的 `tokio-postgres-rustls`。本机 PgBouncer 在关闭命名语句跟踪时通过 `disable`、`prefer`、`require`、`verify-ca` 和 `verify-full` 五种事务查询。以仅带 `localhost` 的证书连接 IP，在 `verify-full` 时得到证书名称校验失败。三语站点构建和两种部署路径的 6 项浏览器检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/postgres-tls-v030-`。 [固定上游 TLS 实现](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/driver/tls.rs)

PgBouncer 实测通过类型化整数空值、精确小数、`bind_visible`、隐藏参数诊断和查询构建器。随后独立 Artisan 在复用同一后端时复现 `prepared statement "s0" already exists`，服务端日志指向驱动的自定义类型目录查询。使用本地固定的 [tokio-postgres 补丁](../../../vendor/tokio-postgres/OPENRUST.md) 将目录查询切到无名协议，并提供只描述投影的无名语句。两个独立的驱动探针复用同一 PostgreSQL 后端，均读回了自定义枚举类型、空结果投影和无执行的描述结果，并确认具名语句数量为零。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/postgres-catalog-v030-`。

修复后使用锁定依赖构建 `database_scalar_derives`，PgBouncer 功能、TLS 拒绝错误主机名及独立 Artisan 共 3 项通过。SQLite、Docker MySQL 和直连 PostgreSQL 的同套件共 4 项通过。三语站点构建、两种部署路径的 6 项浏览器检查、Rust 格式和 Git 差异检查通过。`TypedConnection<Postgres>` 继续使用缓存容量大于零的直连端点，默认缓存驱动及其他数据库的迁移仍作为后续功能簇。

本簇提交 `283501502a223dc8e21642889f5e6d438d77cac9` 已推送，经 `git ls-remote origin refs/heads/master` 核实。

### PostgreSQL 原生预备语句缓存

以 OpenRust `3881348301c2b246d1c2bf5b881e6a763d1428a0` 核对固定上游。PostgreSQL 连接可通过配置或 URL 显式启用 `native_driver=true`。正数容量在每个物理会话内按 SQL 和参数 OID 复用预备语句，达到容量后淘汰最近最少使用项。失效计划及服务端释放语句时，事务外在首次 Bind 失败后重试一次，显式事务内保留原始 SQLSTATE。Rust 地址类型及带类型的空地址按原有托管查询契约编码为 PostgreSQL `text`，有 SQL 类型上下文的字符串继续按上下文绑定。涉及 `TypedConnection<Postgres>`、模拟预备语句或固定测试事务的消费者继续使用 SQLx 连接。 [固定上游驱动](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/driver/postgres.rs)

WSL2 Linux x86_64、Rust 1.95.0，经构建守卫执行 `cargo test --locked --offline -p openrust-framework --test database_query_template --test database_neutral_identifiers --test testing_postgres_slots`。Docker PostgreSQL 18 的同一会话复用 `integer` 和 `bigint` 两个语句，在超过设定容量后保留最近使用的语句。原生及 SQLx 两条路径都通过增列改投影、`DEALLOCATE ALL`、事务错误及回滚恢复验证。独立 Artisan `db:neutral-identifiers` 以 URL 选择原生驱动，通过类型化 NULL、地址参数和真实查询。SQLite、Docker MySQL 及 PostgreSQL 测试槽回归通过。PgBouncer 模拟预备、pgvector 和 MariaDB 向量入口本轮未配置。三语文档构建及两种部署路径的 6 项浏览器检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/postgres-native-cache-v030-`。

实现提交 `aa75b10c1ddb362e1dade498e8f4986d630852c1` 已推送到 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### PostgreSQL 预备语句配置优先级

以 OpenRust `b9250eeb677947ffbaf92edf4d3a0a376295c55d` 核对固定上游的无名及具名预备语句路径。应用连接与 SQLx 测试库管理连接共用配置解析。启用原生驱动或使用零容量会优先于池化端点的默认模拟行为，显式 `emulate_prepares` 由 URL 或设定项读取。显式模拟与原生驱动冲突时返回配置错误。 [固定上游驱动](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/driver/postgres.rs)

WSL2 Linux x86_64、Rust 1.95.0。构建守卫运行 `cargo test --locked --offline -p openrust-framework --test database_query_template --test database_neutral_identifiers --test testing_postgres_slots`。通过实际 PostgreSQL 连接的公开查询和服务器目录核对六组 URL 配置的缓存和驱动选择，另验证冲突配置。SQLite、Docker MySQL、PostgreSQL 原生 Artisan 和测试槽回归通过。隔离 PgBouncer 1.25.2 关闭具名跟踪，通过模拟预备语句的上下文参数回归。MariaDB 向量与 pgvector 未配置。三语站点构建、两种部署路径共六项浏览器检查、Rust 格式和 Git 差异检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/postgres-preparation-v030-`。

实现提交 `7044de82a5af9754d899f96030edef1134d62979` 已推送到 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### PostgreSQL 原生固定测试事务

以 OpenRust `7442634a4ba0bd4f19a7a5e8d14e49b45ac659af` 核对固定 Laravel Rust 的测试事务入口。启用原生 PostgreSQL 的测试应用在创建会话时核对数据库名、OID 和所有权标记。释放测试槽前停止获取新连接，并等待原生连接任务退出。库的创建、删除和槽位管理继续使用 SQLx 管理连接。 [固定上游测试入口](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/src/testing/database.rs)

WSL2 Linux x86_64、Rust 1.95.0。以原生及 SQLx 两种配置在 Docker PostgreSQL 执行全部六项 `testing_postgres_slots`，覆盖早期连接解析后的回收、进程终止、槽位复用、并发占用和标记变化拒绝。实际 HTTP 及普通和类型化游标验证相继增列时返回原始 `0A000`，随后回滚保存点、清理缓存并继续查询。有除零错误的语句失败后，HTTP 测试仍能读取原数据。通过 `database_query_template`、`database_neutral_identifiers`、SQLite、Docker MySQL 及 PostgreSQL Artisan 定向回归。三语文档构建和六项浏览器检查通过。PgBouncer、MariaDB 向量及 pgvector 未在本批配置。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/postgres-native-test-v030-`。

实现提交 `27e03f404b6b33343487df68bf8bbdb31736e23c` 已推送到 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### PostgreSQL 原生测试库管理

以 OpenRust `0f36ce0a4a3b600d1dd3a42998e57e9ec6e61a88` 核对固定上游的 PostgreSQL 原生连接入口。测试库管理使用独立的 tokio-postgres 会话执行建库、身份核验、咨询锁、活动连接检查和回收。应用原生池与管理会话共用连接配置和 TLS 装配。可复用槽位在应用连接关闭后等待管理会话退出。 [固定上游驱动](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/driver/postgres.rs)

WSL2 Linux x86_64、Rust 1.95.0。构建守卫执行 `cargo test --locked --offline -p openrust-framework --test database_query_template --test database_neutral_identifiers --test testing_postgres_slots`。在 Docker PostgreSQL 18 上分别以原生和 SQLx 应用连接执行全部六项槽位测试，覆盖建库回收、咨询锁竞争、进程终止回滚、标记变化拒绝和固定事务恢复。SQLite、Docker MySQL 及独立 Artisan 回归通过。三语文档构建和两个部署路径的六项浏览器检查通过。隔离 PostgreSQL 启用 TLS 后，以测试 CA 和 `sslmode=verify-full` 连接证书中的 `localhost`，六项槽位测试再次通过。使用与证书不匹配的 IP 时，管理连接在测试应用启动时拒绝连接。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/postgres-native-admin-v030-`。

实现提交 `c223d5e7dd8ee13afa6a8a8bf34b170c2f5a83d4` 已推送到 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### PostgreSQL 原生迁移建库和快照

以 OpenRust `81db251d092c1e8c008dae33a791b8faf9a7b188` 为实现基点。固定上游以原生 PostgreSQL 驱动连接。OpenRust 的 Artisan 在原生连接报告 SQLSTATE `3D000` 时沿用迁移目标确认，获准后临时连接同一端点的 `postgres` 管理库。快照工具通过选定的写库配置获得端点和 TLS 参数，同时支持原生和 SQLx 连接。 [固定上游驱动](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/driver/postgres.rs)

WSL2 Linux x86_64、Rust 1.95.0，构建守卫执行 `cargo test --locked --offline -p openrust --test migrations --no-run`。七项定向实库验收通过。Docker PostgreSQL 18.7 分别通过原生和 SQLx 的独立 Artisan 验收，覆盖无确认和只读连接拒绝建库、授权后建库、导出、恢复账本、跳过已执行迁移与排除业务行。另将应用 URL 指向不可达端口，设定独立直连端口，实测 `schema:dump` 和 `migrate --schema-path` 经直连端点完成归档恢复。SQLite、Docker MySQL 及 PostgreSQL 的账本回归通过，SQLite 和独立 Docker MySQL 的快照恢复回归通过。三语文档构建和两个部署路径的六项浏览器检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/postgres-native-schema-v030-`。

实现提交 `f32eb3e8964d78330abb4ca3d77099d2d6b5d400` 已推送到 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### PostgreSQL 默认原生驱动

以 OpenRust `ad7d52ff8afea719140b9e54230331356d3d6be4` 为实现基点。固定 Laravel Rust 以 tokio-postgres 执行 PostgreSQL 查询，缓存容量为零时使用无名语句。OpenRust 默认连接切换到该驱动。普通连接默认缓存 100 条语句。带事务池配置的连接缺省使用无名语句，显式驱动及缓存配置可以选择其他模式。仍使用 `TypedConnection<Postgres>`、SQLx 连接借用和模拟预备语句的消费者通过配置显式选择 SQLx。Fortify、Passkeys、Passport、Pennant、Telescope 与 Eloquent 使用同一唯一约束判断。并行测试能识别原生驱动返回的库不存在错误。 [固定上游驱动](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/driver/postgres.rs)

WSL2 Linux x86_64、Rust 1.95.0，构建守卫编译 8 套框架测试并执行定向用例。实际 TCP HTTP 和独立 Artisan 在原生连接上以参数化游标读取 1002 行并交错写入。用例先提前丢弃一个游标，并从同一应用的具名 SQLx 连接实测数组和事务接口。Docker PostgreSQL 18.7 上核对模式选择、具名缓存、连接拒绝诊断、并行标识数据库及测试槽回收。在关闭预备语句跟踪的 PgBouncer 1.25.2 事务池上，实测两个连接共用后端和显式 SQLx 模拟模式。连接池健康及初始化回归覆盖 SQLite、Docker PostgreSQL 和 MySQL。Pennant 的并发竞争和 Telescope 的存储标签用例通过 Docker PostgreSQL 实测。Fortify（启用 Socialite）、Passkeys 和 Passport 通过组合编译。三语站点构建及双部署路径的 12 项浏览器检查通过。MariaDB、pgvector 及最终发布平台组合待专项复验。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/postgres-default-v030-`。

另以 Docker PostgreSQL 复验原生连接的聚合锁冲突、级联清表限制和中断约束事务后的外键 SQLSTATE，并验证 SQLx 的原有两种时间参数处理模式。

实现提交 `705e1039c189578d6ee972e43eb9198d5ee471e4` 已推送到 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### SQLite 共用底层库及 WAL 初始化

以 OpenRust `ff3536d849cc10a6fbe9277d7fa37732280028bf` 为实现基点。固定 Laravel Rust 使用 `rusqlite` 0.43.0。工作区将 SQLx SQLite 和框架的 `rusqlite` 测试消费者锁定到同一个 `libsqlite3-sys` 0.40.0，内置 SQLite 3.54.1。生产原生驱动接线继续推进。 [固定上游依赖](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/Cargo.toml)

并发重连在旧锁文件也能复现。新底层库候选在修复前的 20 次验证中有 5 次收到 `SQLITE_BUSY`。现有 SQLx 连接将 WAL 初始化语句单独执行，在配置的忙等待期限内重试该错误，并保持其他初始化 PRAGMA 的配置顺序。修复后的 20 次定向重连全部通过。

WSL2 Linux x86_64、Rust 1.95.0，构建守卫编译根应用的 `migrations` 和框架的 `database_sql` 测试。依赖树显示单一 SQLite 链接库。两种 Rust 封装写入同一个 SQLite 文件并互相读回，查询的版本一致。16 项框架测试以及 4 项实际 Artisan 迁移测试通过，覆盖 HTTP、建库授权、账本原子性、Schema 导出和恢复。三语站点构建及两种部署路径的 6 项浏览器检查通过。验收前持锁回收旧测试二进制，WSL 构建卷从 232440 KiB 可用升至 4089952 KiB。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/sqlite-engine-v030-`。

实现提交 `e4bbd5f4631339f8c03e0a4570b2ce48452b5507` 已推送到 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### SQLite 原生连接

以 OpenRust `a6527ed6798a57270de2d4a372c50c2ee102bfa8` 为基点。按固定上游以 `rusqlite` 连接和专用工作线程执行原生 SQLite 操作。应用可用 `DB_SQLITE_NATIVE_DRIVER=true`、SQLite URL 的 `native_driver=true` 或具名连接配置选择生产原生驱动。框架查询、参数诊断、事务、保存点、迁移和 SQLite 文件测试池清理走所选连接。原生 SQLite 的忙锁错误进入现有事务重试。SQLx 具名连接继续提供 `TypedConnection<Sqlite>`。 [固定上游实现](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/driver/sqlite.rs)

WSL2 Linux x86_64、Rust 1.95.0。构建守卫编译 `cargo test --locked --offline -p openrust-framework -p openrust --test database_sql --test migrations --no-run`。以原生配置执行六项定向验收，覆盖真实 HTTP、独立 Artisan、类型化查询模板、多结果集、游标、保存点和重复键、并发任务账本、缺库确认、Schema 转储恢复及失败迁移原子性。修复前并发任务账本失败，补齐原生忙锁分类后整套通过。SQLx 配置已执行兼容回归。三语站点构建和两个部署路径的六项浏览器检查通过。SQLite 默认驱动切换、原生测试槽生命周期和平台组合还有待专项验收。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/sqlite-native-v030-`。

实现提交 `61220c3f06586f2403284989c014b98933cbce3d` 已推送到 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### SQLite 测试槽与连接池生命周期

以 OpenRust `91c4c9761f3bceea79277c2c3507216a943e315c` 为基点。固定上游通过 SQLite 测试应用验证隔离和数据库断言。OpenRust 的测试槽、数据库刷新与连接池夹具加入显式驱动选择，槽位夹具用实际连接核实所选驱动。播种和测试体之间的验证标记使用应用单例，符合各自独立的执行作用域。 [固定上游测试](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/tests/testing_database.rs)

WSL2 Linux x86_64、Rust 1.95.0。构建守卫编译 `testing_sqlite_slots`、`testing_refresh_database` 和 `database_pool_health`。原生及 SQLx 各通过 14 项。覆盖槽位复用、按快照和迁移指纹重建、并发分槽、提前解析的独占连接、子进程终止后的回滚及回收。实际 HTTP 和 Artisan 覆盖独立数据库文件、默认与显式播种、失败和取消。连接池验证文件连接超期置换、内存数据保留及初始化顺序。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/sqlite-lifecycle-v030-`。

验收提交 `73f0f6f8380e507242058edd3d32cbec255cb86a` 已推送到 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### SQLite 游标取消与事务回收

以 OpenRust `42d52c81b9e4ddd244ac16fa07118fea0cfa16e7` 为基点。通过公开 `Connection::cursor` 读取一行后提前释放游标，原生驱动此前会丢弃整个物理连接，下一次查询无法访问原有的内存表。同一用例在 SQLx 路径通过。原生驱动现在保有连接槽，在工作线程上依次完成中止后的清理与未提交事务的回滚，再将健康会话归还连接池。验收用例同时核对已提交行续存和未提交写入回滚。

WSL2 Linux x86_64、Rust 1.95.0。通过构建守卫运行 `cargo test --locked --offline -p openrust-framework --test database_pool_health --test testing_sqlite_slots --test testing_refresh_database --no-run`。以 `DB_SQLITE_NATIVE_DRIVER=true` 和 `false` 分别运行四项 SQLite 连接池回归、五项文件测试槽回归和六项刷新数据库回归，各通过 15 项，覆盖真实 HTTP、Artisan、失败及取消路径。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/sqlite-cancel-v030-`。

修复提交 `c0e1d36d821924350366952450420bcc9ef2117a` 已推送到 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### SQLite 默认原生驱动

以 OpenRust `edecfcca3` 为基点。应用配置与框架连接工厂省略 `native_driver` 时均选用 `rusqlite`。通过环境、具名连接或 SQLite URL 可为直接使用 SQLx 的消费者显式选择兼容连接。默认驱动回归发现编号与匿名占位符混用时，查询结果和诊断 SQL 不一致。原生查询、游标和多结果集统一按框架原有的位置参数规则绑定。三语升级指南已登记 `TypedConnection<Sqlite>` 与 `DatabaseError::Sqlite` 的迁移方式。 [固定上游驱动](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/driver/sqlite.rs)

WSL2 Linux x86_64、Rust 1.95.0。构建守卫运行 `cargo test --locked --offline -p openrust-framework -p openrust --test database_sql --test migrations --test database_typed_query --test database_typed_cursor_observation --test database_seeding --test database_pool_health --no-run`。默认配置批次通过 31 项，显式 SQLx 批次通过 9 项。实际 HTTP 和独立 Artisan 覆盖读写路由、事务、迁移账本、快照恢复和失败回滚。直接 SQLx 消费者验证类型化查询、游标重入、事务租借失败及 URL 覆盖。三语站点构建和两个部署前缀的 12 项浏览器检查通过。源码快照抽取的 2,400 个应用、框架和 SQLite 相关路径与工作树一致。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/sqlite-default-v030-`。

实现提交 `2521e8c9a15dcef34c31ca400fd8ab726673bc39` 已推送到 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### MySQL 和 MariaDB 缺库创建

以 OpenRust `8fe08be67` 为基点。Artisan 在批准创建缺失的 MySQL 或 MariaDB 数据库后，按选定的写入配置建立无默认库的维护连接，再执行建库。TCP 的 `required` 与 `verify_identity` 路径使用固定基线采用的 `mysql_async 0.37.1`。该版本的 Rustls 实现依赖错误文本识别主机名不匹配，也会跳过 Unix 套接字的 TLS 升级。两种相关配置继续使用现有 SQLx 校验。一般查询、事务及测试槽的迁移纳入原生连接池批次。旧版 `origin/v0.x` 的数据库驱动仍采用 SQLx。 [固定上游驱动](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/driver/mysql.rs)

WSL2 Linux x86_64、Rust 1.95.0。构建守卫执行 `cargo test --locked --offline -p openrust --test migrations --no-run`。在强制 TLS 的 Docker MySQL 8.4.13 和 MariaDB 11.8.10 上各通过独立 Artisan 的缺库专项用例，覆盖显式授权、非交互拒绝、创建权限不足、迁移账本和已有库保留。MySQL 补验信任 CA、匹配服务器名及主机名不匹配时拒绝建库。SQLite 的四项迁移回归通过。三语站点构建及两个部署前缀的六项页面检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/mysql-native-v030-`。

实现提交 `1b1a24756c0c4c6d983dd45eff7ab3abeae1ccc0` 已推送到 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### MySQL 和 MariaDB 原生连接池

以 OpenRust `e17f4e790` 为基点。通过 `DB_MYSQL_NATIVE_DRIVER=true` 或具名连接的 `native_driver=true` 启用 TCP 原生连接。框架查询、SQL 模板、游标、存储过程、多结果集和事务保存点共用所选连接。原生池按获取期限探活并回收失效会话，保留二进制协议的无符号整数和文本形式的精确小数。普通 JSON 列按现有值契约解码，需要保留数字原文的读取保留原始 JSON。读写两侧可分别选择原生或 SQLx。默认切换、`verify_ca`、Unix 套接字、托管测试数据库和发布组合继续验收。

WSL2 Linux x86_64、Rust 1.95.0。构建守卫分别执行 `cargo test --locked --offline -p openrust-framework --test database_sql --no-run` 和 `cargo test --locked --offline -p openrust --test migrations --no-run`。强制 TLS 的 Docker MySQL 8.4.13 和 MariaDB 11.8.10 实测读写、保存点回滚、取消后重建会话、混合驱动读取，以及启用原生驱动后的独立 Artisan 建库、权限拒绝和迁移账本。MySQL 通过存储过程、具名参数、JSON、无符号整数和小数定向回归。SQLite 的 17 项数据库回归和三语文档的六项页面检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/mysql-native-v030-pool-`。

实现提交 `275aff63d285a2ae87b1f6ccf47e9924c2487f27` 已推送到 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### MySQL 原生测试槽连接

以 OpenRust `66d4e644a` 为基点。托管 MySQL 测试库按显式配置使用原生应用连接。新会话在交给应用前核对服务器 UUID、默认库、管理锁持有者和例程令牌。结束测试时先关停连接池，再等待租约归还。既有管理连接继续负责槽位的创建、重新认领和回收，并在删库前核对所有权及服务器会话。参照 PostgreSQL 已验的连接池登记和生命周期。

WSL2 Linux x86_64、Rust 1.95.0。构建守卫执行 `cargo test --locked --offline -p openrust-framework --test testing_mysql_slots --no-run`。强制 TLS 的 Docker MySQL 8.4.13 上，原生和 SQLx 最终各通过五项，实际 HTTP 使用测试数据库。覆盖所有权变更拒绝、并行隔离、外部连接占用、隐式提交及进程终止后的回滚与槽位复用。SQLx 首轮并行槽位用例曾报 Schema I/O 错误，同一增量构建在两次全量重跑中通过，首次错误原因未确认。三语站点构建和六项页面检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/mysql-native-v030-slots-`。

实现提交 `749c8bc24c0043f4456ad600eaad736f4a0e5ef9` 已推送到 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### MySQL 托管测试库管理连接

以 OpenRust `901117334` 为基点。托管 MySQL 测试库在显式启用原生驱动的 TCP 配置下，使用 `mysql_async` 执行创建、重新认领和回收。两种驱动共用服务器 UUID、连接 ID、咨询锁、例程令牌及服务器可见会话的校验逻辑。既有槽位记录格式沿用。直接传入管理 URL 的临时测试库和回收入口继续使用原有连接方式。

WSL2 Linux x86_64、Rust 1.95.0。构建守卫执行 `cargo test --locked --offline -p openrust-framework --test testing_mysql_slots --no-run`。强制 TLS 的 Docker MySQL 8.4.13 上，原生和 SQLx 管理连接各通过五项。实际 HTTP、并发槽位、外部连接占用、所有权标记篡改、进程终止回收和已有应用连接场景均通过。验收日志为 `target/tmp/rel-v01-wsl/lr02-route-stack/mysql-native-v030-slots-{true,false}.log`。

实现提交 `9b9d1c91682ffb7c8e6272fc8dd7eced6875b2f4` 已推送到 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### MySQL TestApp 管理 URL

以 OpenRust `ce7a6101e` 为基点。直接传给 `TestApp::mysql`、其回收变体及 `TestApp::recover_mysql` 的管理 URL 可用 `native_driver=true` 选择 TCP 原生连接。管理端和派生出的测试库连接共用该选项。恢复仍校验服务器和例程标记，持有租约或外部会话占用时保留数据库及回收记录。

WSL2 Linux x86_64、Rust 1.95.0。构建守卫执行 `cargo test --locked --offline -p openrust-framework --test database_testing --no-run`。强制 TLS 的 Docker MySQL 8.4.13 上，原生和 SQLx 各通过两项。测试经实际 Artisan 迁移和播种，覆盖并行夹具、篡改标记、其他服务器、权限不足、强制终止、忙库拒绝、成功回收和记录重放。三语站点构建及两个部署前缀的六项页面检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/mysql-native-v030-fixture-`。

实现提交 `3383c12d5999247a19b4aa2dd4222b873e3d0069` 已推送到 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### MySQL 和 MariaDB 原生证书验证

以 OpenRust `4ecd49f4a` 为基点。原生 TCP 连接加入 `verify_ca`，验证证书链并允许证书名称与连接地址不同。按当前固定依赖 `mysql_async 0.37.1` 回移 Rustls 证书名称错误的类型匹配。工作区仍显式选择原生驱动，Unix 套接字由 SQLx 握手，默认驱动切换需另行验收。 [上游修复](https://github.com/blackbeam/mysql_async/pull/408)

WSL2 Linux x86_64、Rust 1.95.0。构建守卫执行 `cargo test --locked --offline -p openrust-framework -p openrust --test database_sql --test migrations --no-run`。强制 TLS 的 Docker MySQL 8.4.13 和 MariaDB 11.8.10 各通过 `mysql_tls_distinguishes_ca_and_server_identity` 与 `native_mysql_queries_and_transactions_use_the_selected_pool`。覆盖匹配主机名、错误主机名、错误 CA、混用驱动读取、游标、保存点和取消后重连。实际 Artisan 在两种服务用可信 CA 和不同主机名创建缺失数据库并迁移，错误 CA 被拒且未创建数据库。SQLite 17 项数据库回归和 4 项迁移回归通过。三语站点构建和两个部署前缀的六项页面检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/mysql-native-v030-tls-`。

实现提交 `ac53f92d529d9a5e9a1917d5eebde53ae355acdd` 已推送到 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

在 `2e552d027` 补验 Unix 套接字。固定的 Laravel Rust v0.3.0 将显式套接字传给 `mysql_async`。该版本依赖绕过 Unix 流的 TLS 升级，因此 OpenRust 的此路径使用 SQLx 保留证书校验。WSL2 上由本地字节转发连接 MySQL 8.4.13 和 MariaDB 11.8.10，Artisan 配置 `DB_SOCKET` 并启用 `DB_MYSQL_NATIVE_DRIVER`。两种服务均通过匹配主机名和可信 CA 的实际建库与迁移，并拒绝错误 CA、核对目标库未创建。服务端使用 Docker TCP 监听，应用端使用 Unix 套接字。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/mysql-native-v030-socket-consumer-`。 [固定上游驱动](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/driver/mysql.rs)

### MySQL 和 MariaDB 默认原生驱动

以 OpenRust `ffaafec26` 为基点。框架具名 MySQL 和 MariaDB 连接、应用配置及 MySQL `TestApp` 的 TCP 管理 URL 默认使用 `mysql_async`。Artisan 缺库创建采用写连接选定的驱动。配置 `native_driver=false` 可用 SQLx 执行查询、类型化操作及管理测试库。Unix 套接字通过 SQLx 执行 TLS 握手。原生参数在 SQL 中显式标记二进制表达式，DECIMAL 查询结果按精确文本读取。 [固定上游驱动](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/driver/mysql.rs)

WSL2 Linux x86_64、Rust 1.95.0。构建守卫执行 `cargo test --locked --offline -p openrust-framework -p openrust --test database_sql --test database_testing --test testing_mysql_slots --test database_pool_health --test database_typed_query --test database_typed_cursor_observation --test migrations --no-run`。Docker MySQL 8.4.13 的 17 项 `database_sql` 回归通过，覆盖二进制绑定、聚合 DECIMAL、读写重连、游标中断及嵌套死锁。MySQL 和 MariaDB 11.8.10 分别通过原生连接、证书与具名过程参数回归，以及默认与显式 SQLx 模式的真实 Artisan 建库和迁移。MySQL 的两种模式均通过测试库管理、进程终止回收和各五项测试槽回归，并通过 SQLx 类型化查询、提前中断的游标及 HTTP 和 Artisan 共用测试事务。SQLite 21 项回归、连接拒绝专项、三语站点构建及两个前缀的 18 项页面检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/mysql-native-default-v030-`。

实现提交 `7409552bfa9c2284989f7fb3d5b0dbb99dd67d20` 已推送到 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### 数据库队列按序领取

基于 OpenRust `dfbf9cd36`。默认队列迁移按固定上游生成 `(queue, id)` 索引。PostgreSQL 与 SQLite 用单条 `UPDATE … RETURNING` 更新预约并读取新尝试次数。PostgreSQL 按 ID 选择首条可执行任务，并以 `FOR UPDATE SKIP LOCKED` 跳过锁定行。MySQL 与 MariaDB 保留锁内选择与更新路径。旧版 `origin/v0.x` 已有行锁跳过逻辑，当时使用独立的领取排序和字段。原子领取用写连接、保留修改标记，结果不明时交给租约过期与后续轮询。

WSL2 Linux x86_64 和 Rust 1.95.0。通过构建守卫执行 `cargo test --locked --offline -p openrust-framework --test queues --test console_artisan_queued_call --no-run`。SQLite、Docker MySQL、Docker PostgreSQL 的 HTTP 队列回归及独立 Artisan 进程均通过。读取实际迁移的数据库目录，三种驱动均存在非唯一 `(queue, id)` 索引。PostgreSQL 在外部事务锁住队首时，从 `queue:work --once` 领取后一条，释放锁后领取原队首，两条各执行一次。三语文档构建和六项浏览器检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/queue-reservation-v030-`。

本簇提交 `1c63d117add0b212fe3fff16188de12a0c69a1b5` 已推送，经 `git ls-remote origin refs/heads/master` 核实。

### PostgreSQL 原生枚举

基于 `b2282b8dc`，托管查询将 `#[derive(Enum)]` 的 Serde 标签交给 PostgreSQL 按上下文推断参数类型，支持直接写入和比较原生枚举列。中立行按列类型将原生枚举解码为标签，普通查询可读为 `String`，托管查询也可解码为 Rust 枚举。旧版 `origin/v0.x` 对原生枚举已有标签读取特判。上游使用原生驱动的文本绑定格式，支持普通字符串直接绑定到枚举及其他扩展类型。托管 SQL 的通用字符串绑定和原生域留在驱动迁移时复核。 [固定上游 PostgreSQL 驱动](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/driver/postgres.rs) · [固定上游查询测试](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/tests/database_queries.rs)

WSL2 Linux x86_64、Rust 1.95.0。通过构建守卫运行 `cargo test --locked --offline -p openrust-framework --test database_scalar_derives --no-run`，随后使用 SQLite、Docker MySQL 及 Docker PostgreSQL 执行该测试二进制，4 项通过。PostgreSQL 覆盖 `query!` 原生枚举的写入、比较、读取及空值，显式位置参数的文本写入，应用未知枚举标签和数据库拒绝非法标签，及独立 `db:neutral-scalars` Artisan 命令。SQLite 与 MySQL 保持普通文本枚举行为。三语站点构建、两种部署路径的 6 项浏览器检查及 Rust 格式检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/postgres-enum-v030-`。

本簇提交 `a6b657693a00afb94e161ec6b5efde3aafe425aa` 已推送，经 `git ls-remote origin refs/heads/master` 核实。

### SQLite 定点小数

基于 `22f000e23`，SQLite 的 `REAL` 在读取为 `Decimal` 时按 15 位有效数字舍入并规范尾随零。普通查询的 `Row` 和托管查询共用规则，`Option<Decimal>` 也会应用该规则。文本和整数使用原有精度。旧版 `origin/v0.x` 未找到对应的 SQLite 读取规则。[固定上游 SQLite 驱动](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/driver/sqlite.rs)

WSL2 Linux x86_64、Rust 1.95.0。`cargo test --locked --offline -p openrust-framework --test database_query_template -j 2 --no-run` 构建通过，SQLite、Docker MySQL 与 Docker PostgreSQL 共 7 项定向测试通过。SQLite 实测绑定、写入、SQL 算术后的普通查询、SQL 模板和查询构建器，覆盖负数、零、SQL NULL、精确文本及浮点读取。三语站点构建、两种部署路径的 6 项浏览器检查及 Rust 格式检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/sqlite-decimal-v030-`。

本簇提交 `8a95d48ba1ea53d495866c655923810ffc855719` 已推送，经 `git ls-remote origin refs/heads/master` 核实。

### PostgreSQL 迁移清理

基于 `ac9874617`，有迁移账本的 `migrate:fresh` 在有效写连接的 `search_path` 内清理应用表、视图、物化视图、外部表、例程、类型、域和独立序列。扩展对象由 PostgreSQL 目录的扩展成员依赖识别，表排除仍使用项目已有的 `dont_drop`。`db:wipe` 按现有命令选项选择视图及类型，同样使用扩展成员过滤。旧版 `origin/v0.x` 未找到对应的扩展成员过滤。[固定上游清理实现](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/migrations/database.rs)

WSL2 Linux x86_64、Rust 1.95.0。`cargo test --locked --offline -p openrust --test migrations -j 2 --no-run` 构建通过，真实 Artisan 共 4 项定向测试通过。Docker PostgreSQL 连续执行两次 `migrate:fresh`，复验保留 `pg_buffercache` 视图、扩展成员表、`hstore` 类型、`dont_drop` 表及其序列、搜索路径外的表，同时清除应用分区、视图、物化视图、函数、聚合、序列、类型和域，并重建用户表与迁移账本。SQLite、Docker MySQL 和 Docker PostgreSQL 的迁移账本回归通过。Rust 格式、三语站点构建及两种部署路径的 6 项浏览器检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/postgres-wipe-v030-`。

本簇提交 `f8fe37aea97036138937c535c757125736e2df4c` 已推送，经 `git ls-remote origin refs/heads/master` 核实。

### SQLite 连接配置

基于 `b5949dd80`，SQLite URL 支持 `journal_mode`、`synchronous`、以毫秒计的 `busy_timeout`、`foreign_keys` 和 `statement_cache_capacity`。已配置的 URL 参数先于同名连接设置。可写文件默认启用 WAL，连接默认使用 NORMAL、5 秒锁等待及外键约束。`mode=rwc` 可以创建文件，`mode=ro` 可打开现有文件。`origin/v0.x` 支持结构化 PRAGMA，但锁等待默认值为 60 秒。[固定上游连接测试](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/tests/database_options.rs)

WSL2 Linux x86_64、Rust 1.95.0。`cargo test --locked --offline -p openrust-framework --test database_sql --test database_typed_query -j 2 --no-run` 构建通过，按驱动执行共 20 项不同测试通过。SQLite 实际读取默认值、URL 覆盖、内存库、文件创建和只读连接，拒绝无效值和溢出超时。SQLite 与 Docker PostgreSQL 覆盖真实 HTTP／Artisan，Docker MySQL 覆盖类型化二进制绑定。Rust 格式、三语文档构建和两种部署路径的 6 项浏览器检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/sqlite-options-v030-`。

本簇提交 `6de0d8fb1d37202d2901afb450a410c96485a8ba` 已推送，经 `git ls-remote origin refs/heads/master` 核实。

### 统一数据库行

基于 `6e204d659`。`Query`、`ResultSet`、`FromRow`、模型及关联派生统一使用 `Row`。`try_get` 按列名或从零开始的位置读取，`column_names()` 保留原顺序与重复名称。托管查询逐列解码，整行读取的 `columns()` 可返回解码错误。Activitylog、Pulse 和 Passport 的整行消费者已迁移。普通查询沿用已有整行解码时机。旧版 `origin/v0.x` 使用 SeaORM 的 `QueryResult::try_get` 作为类型化读取入口。[固定上游行类型](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/row.rs)

WSL2 Linux x86_64、Rust 1.95.0。`cargo test --locked --offline -p openrust-framework --test database_query_template --test database_raw_expression --test pagination -j 2 --no-run` 构建后，SQLite、Docker MySQL、Docker PostgreSQL 共 21 项通过。三库覆盖普通查询和托管查询读取、重复列、SQL NULL、缺列及实际 HTTP 分页。PostgreSQL 另复验同一行中有无法解码的列时，其余列仍可读取。`cargo check --locked --offline -p openrust-pulse -p openrust-activitylog -p openrust-passport --tests -j 2`、三语站点构建、两种部署路径的 6 项浏览器检查及 Rust 格式检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/database-row-v030-`。

本簇提交 `00e65f572c6a9075eb9178fda511e2a4477d0e48` 已推送，经 `git ls-remote origin refs/heads/master` 核实。

### 统一查询执行类型

基于 `dad2dd407`。`Query<'_>` 将运行时选择的驱动封装在内部。`statement`、`insert`、`unprepared` 返回具体的 `QueryResult`，`select_result_sets` 返回 `ResultSet` 并保留空结果集，`each_as` 支持异步逐行消费。查询构建器、模型构建器和 `query!` 都使用同一托管入口。宏通过框架的 `AssertSqlSafe` 装配受信 SQL 模板。使用 SQLx 原生参数的事务调用迁移到 `Transaction::typed_query::<DB>`。`AnyRow` 与 `Row` 合并、移除公开 SQLx 和更换三库驱动仍待完成。旧版 `origin/v0.x` 的相关结果由 SeaORM 或 SQLx 提供。[固定上游查询源码](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/query.rs) · [固定升级指引](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/upgrade.md)

WSL2 Linux x86_64、Rust 1.95.0。`cargo test --locked --offline -p openrust-framework --test database_query_template --test database_sql --test database_typed_query -j 2 --no-run` 构建后，SQLite、Docker MySQL 和 Docker PostgreSQL 共 11 项定向测试通过。三库均复验托管事务中的插入、影响行数、空结果集、逐行解码和失败后回滚，并核对 SQLite／MySQL 返回的插入 ID 及 PostgreSQL 的 `None`。真实 HTTP 和 Artisan 覆盖 SQLite 查询和 PostgreSQL 事务游标及原生数组回归。三语站点构建及两种部署路径共 12 项浏览器检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/database-query-v030-`。

本簇提交 `248cd6bfb581c77cf1f7ae90c7a20be4a3b6b341` 已推送，经 `git ls-remote origin refs/heads/master` 核实。

### 统一数据库连接门面

以 OpenRust `858dd3b90` 为基点。`Db::default_connection()` 和 `Db::connection(Some(name))` 返回统一的 `Connection`。移除 `Db::default_connection_for`、`Db::connection_for` 和 `database::sqlx` 重导出。原生 SQLx 调用显式导入独立依赖，通过 `Connection::typed` 进入兼容连接。SQLite 与 MySQL 的托管 JSON 参数编码失败现在保留序列化错误，与 PostgreSQL 一致。公开连接选项和错误继续按驱动边界核对。 [固定升级指引](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/upgrade.md#unified-database-api-and-removal-of-laraveldbsqlx)

WSL2 Linux x86_64、Rust 1.95.0。构建守卫运行 `cargo test --locked --offline -p openrust-framework --test database_sql --test database_seeding --test database_testing --test database_typed_cursor_observation --test database_typed_eager --test testing_sqlite_slots --test database_neutral_json --test database_query_template --test database_typed_query --test database_raw_expression --no-run`。SQLite 15 项、Docker MySQL 8.4.13 五项、Docker PostgreSQL 18.7 六项实际通过，覆盖实际 HTTP、Artisan、连接作用域、显式租约、游标、查询模板以及 JSON 编码错误后的事务查询。`database_typed_eager` 完成编译。三语站点构建和两种部署前缀的 12 项页面检查通过。记录位于 `target/tmp/rel-v01-wsl/lr02-route-stack/database-facade-v030-`。

实现提交 `76d6138b8cbcb4f0ce1f79844c8cb6ca968f252a` 已推送到 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### SQLite 类型化连接选项

以 OpenRust `574bae6c4` 为基点。通过 `config::database` 的 `ConnectionConfig::sqlite` 和 `SqliteOptions` 构造连接。类型化值经应用配置仓库交给现有连接工厂，相对路径由应用根目录解析。读写标志、缓存、日志、同步、超时和外键复用现有选项校验与驱动入口；显式只读连接禁止缺库创建。SQLite 锁等待用整毫秒表达，配置转换拒绝超出范围和亚毫秒值。旧版 `origin/v0.x` 提供 SeaORM 驱动的 `DatabaseInstanceConfig`。通用池配置以及 PostgreSQL、MySQL 和 MariaDB 类型化选项分别继续核对。 [固定上游连接配置](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/core/src/config/database.rs)

WSL2 Linux x86_64、Rust 1.95.0。构建守卫执行 `cargo test --locked --offline -p openrust-framework --test database_sql --test testing_sqlite_slots --no-run`。SQLite 连接、URL 和查询套件 18 项通过，含带空格和井号的应用相对路径、禁用自动建库的失败、允许创建、只读拒绝、内存与连接参数。实际 HTTP 与独立 Artisan 在默认驱动和显式 SQLx 模式均通过，测试槽两种模式各通过五项。三语站点构建和两种部署前缀的 12 项页面检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/sqlite-typed-config-v030-`。

实现提交 `c05a5c08a4e20df5bd61ce5b04afe25168513f61` 已推送到 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### PostgreSQL 类型化连接选项

以 OpenRust `2232295e9` 为基点。新增 `ConnectionConfig::postgres`、`PostgresOptions` 和 `SslMode`。应用配置仓库将类型化选项传给原生和 SQLx 连接工厂。两种驱动支持读取基础路径下的信任根和客户端证书、设置应用名及追加启动选项。客户端证书与私钥成对配置。快照客户端命令采用所选的套接字或主机和客户端证书。旧版 `origin/v0.x` 使用通用 `DatabaseInstanceConfig`。 [固定上游连接配置](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/core/src/config/database.rs)

WSL2 Linux x86_64、Rust 1.95.0。通过守卫构建 `cargo test --locked --offline -p openrust-framework --test database_sql --test database_query_template --no-run`。Docker PostgreSQL 18.7 的应用配置消费者经原生和 SQLx 两种连接完成双向 TLS，实际读取应用名、语句超时、搜索路径和服务端记录的客户端证书。缺私钥、缺客户端证书和服务器名称不匹配均被拒绝。同版本独立实例通过 HTTP、Artisan、URL 预备选项及 SQLx 数组三项回归。SQLite 18 项通过。快照客户端参数单测通过，带客户端证书的实际快照及 Unix 套接字仍待验。三语站点构建和两个部署前缀的 12 项页面检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/postgres-typed-config-v030-`。

实现提交 `06b4a91c762d4ed839ff300200a75409de31171f` 已推送到 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

以 `a0ed26b7f` 为基点完成实地验收。WSL2 Linux x86_64、Rust 1.95.0 通过守卫执行 `cargo test --locked --offline -p openrust-framework --test database_sql --no-run`，将测试可执行文件置于隔离的 Docker PostgreSQL 18.7 容器内运行 `database_sql postgres_typed_options --nocapture`，3 项通过。原生和 SQLx 查询 `inet_client_addr() IS NULL` 确认两种连接使用显式 Unix 套接字。TCP 要求客户端证书，Artisan 通过 `pg_dump` 导出 SQL，清库后调用 `psql` 恢复表结构和迁移账本，再次清库后调用 `pg_restore` 恢复自定义归档记录。缺少客户端证书时 `pg_dump` 失败且没有生成快照。复跑需设置 `TEST_POSTGRES_TYPED_OPTIONS_URL`、`TEST_POSTGRES_TYPED_CA`、`TEST_POSTGRES_TYPED_CERT`、`TEST_POSTGRES_TYPED_KEY`、`TEST_POSTGRES_TYPED_SOCKET_DIR`，并将含 `snapshot_archive_probe` 表和 `id = 42` 记录的自定义归档路径传给 `TEST_POSTGRES_TYPED_SNAPSHOT_ARCHIVE`。`REQUIRE_POSTGRES_TYPED_OPTIONS=1`、`REQUIRE_POSTGRES_TYPED_SOCKET=1` 和 `REQUIRE_POSTGRES_TYPED_SNAPSHOT=1` 确保缺失夹具时失败。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/postgres-snapshot-v030-`。

三语文档站构建、内容检查及 `/` 和 `/docs/` 下的 12 项浏览器检查通过，内容包含 PostgreSQL 快照客户端的安装与凭据传递说明。

验收提交 `6892e19473858ae428700d996dd28e66a6b7ffb3` 已推送至 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。文档构建后触发 32 GB 停线，构建守卫在 Windows 和项目 WSL 验收卷分别持锁清理 Cargo 产物、文档产物及登记的测试输出。D 盘可用空间由 31.96 GB 增至 36.60 GB，净增 4.64 GB。WSL 验收卷由 1.19 GB 增至 21.97 GB，净增 20.77 GB。两次守卫记录均确认 Cargo 锁 inode 保留。

### MySQL 和 MariaDB 类型化连接选项

以 OpenRust `e05f64b70` 为基点。新增 `ConnectionConfig::mysql(MySqlOptions)`，并提供 `ConnectionConfig::mariadb(MySqlOptions)` 以选择 MariaDB 语法和快照客户端。连接池、Artisan 建库及快照采用所选端点的证书配置。类型化连接的 TLS 默认值和语句缓存容量遵循固定上游。Unix 套接字经 SQLx，既有键值配置保留其默认 TLS、语句缓存和驱动选择。旧版 `origin/v0.x` 使用通用 `DatabaseInstanceConfig`。 [固定上游连接配置](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/core/src/config/database.rs) · [固定上游驱动](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/driver/mysql.rs)

WSL2 Linux x86_64、Rust 1.95.0，通过守卫执行 `cargo test --locked --offline -p openrust-framework --test database_sql --no-run`。Docker MySQL 8.4.13 和 MariaDB 11.8.10 分别运行 `mysql_typed_options_reach_queries_and_artisan_over_mutual_tls`、`mysql_typed_tls_preference_falls_back_only_when_tls_is_unavailable`，共 4 项通过。实库核对了原生和 SQLx 的字符集、服务端预备计数、客户端证书成功与缺失拒绝、服务器名称校验、缺库批准和快照恢复。隔离无 TLS 实例验证 `Prefer` 回退、`Disable` 明文连接、`Require` 拒绝和显式 Unix 套接字。MySQL 8.4 用空 `tls_version` 禁用服务器 TLS。MariaDB 使用 `--skip-ssl`。快照使用 `VerifyFull`。MariaDB 快照仍按现有客户端规则要求 `Require`，或配置 CA 的 `VerifyFull`。 SQLite 18 项及 Docker PostgreSQL 18.7 的 3 项配置与快照回归通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/mysql-typed-v030-`。 [MySQL 8.4 TLS 配置](https://dev.mysql.com/doc/refman/8.4/en/using-encrypted-connections.html) · [MariaDB 服务端参数](https://mariadb.com/docs/server/server-management/starting-and-stopping-mariadb/mariadbd-options)

三语文档站构建与内容检查通过，`/` 和 `/docs/` 共六项数据库指南浏览器检查通过。

实现及验收提交 `9355d15b322c0dff59d488bb6b01f7ab83534c9f` 已推送至 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### 类型化连接池时长与会话初始化

以 OpenRust `dd36a559b` 为基点。为 `ConnectionConfig` 增加 `acquire_timeout`、`idle_timeout`、`max_lifetime` 及 `initialize`，沿用现有连接池配置和可信 SQL 接口。原有整数秒配置和 URL 参数继续生效，类型化配置保留亚秒值。调试输出隐藏初始化 SQL。Docker 验收发现 `mysql_async 0.37.1` 从末尾执行 setup 列表，适配器据此调整传入顺序，使实际执行符合配置顺序。SQL Server 的连接池和会话初始化属于 OpenRust 扩展范围。 [固定上游连接配置](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/core/src/config/database.rs)

WSL2 Linux x86_64、Rust 1.95.0。通过守卫构建 `cargo test --locked --offline -p openrust-framework --test database_pool_health --test database_sql --no-run`。SQLite 原生与 SQLx 各 4 项通过，验证连接获取超时、语句顺序和达到寿命后替换连接并重建会话状态。Docker PostgreSQL 18.7、MySQL 8.4.13 和 MariaDB 11.8.10 分别运行原生与 SQLx 初始化测试，共 6 次通过。数据库会话观察确认初始化实际执行并占用获取时限。SQLite 数据库消费回归 18 项通过，包含真实 HTTP 与 Artisan。三语文档构建、内容检查及六项浏览器检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/connection-config-v030-`。

实现及验收提交 `6024f84388b777168e3c0f6427cbc8c58b552f55` 已推送至 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### 类型化数据库配置段

以 OpenRust `a130bb6ba` 为基点。新增 `Database`、`from_env`、`add_connection` 和 `apply_env`，由现有 `config::section` 入口加载。采用本地配置段约定，通过 `Result<_, ConfigError>` 报告环境变量解析错误。配置段默认连接名为 `postgres`。环境变量在变更配置前集中校验，`DATABASE_URL` 可创建默认连接或替换其来源，`DB_MAX_CONNECTIONS`、`DB_STICKY` 更新默认连接的各自字段。旧版 `origin/v0.x` 使用 `DatabaseConfig` 和 `DatabaseInstanceConfig`。读写端点、时间精度、云服务 URL 规范化及骨架接入另行跟踪。 [固定上游连接配置](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/core/src/config/database.rs)

WSL2 Linux x86_64、Rust 1.95.0。守卫执行 `cargo test --locked --offline -p openrust-framework --test config_section_replacement`，3 项通过。实际 HTTP 路由查询默认 SQLite 和独立具名库，验证设置覆盖范围、URL 指定的文件和会话初始化。Artisan `config:show database` 读取同一配置段。失败路径验证默认连接缺失时仍校验环境变量，并核对配置未部分变更。另通过 `database_sql` 的 18 项 SQLite 回归，以及三语文档站构建、内容检查和六项浏览器检查。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/database-section-v030-`。

实现及验收提交 `ca1b33576c947b3d94f2098fb67d612e8508b6df` 已推送至 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### 类型化数据库读写端点

以 OpenRust `36f9f3bb5` 为基点。新增 `Endpoint`、`Host` 与 `ConnectionConfig::read/write`，并从默认连接的环境读取 `DB_READ_HOSTS` 和 `DB_WRITE_URL`。地址继承来源连接的配置，完整 URL 为同一 SQL 方言提供各自端点选项。候选连接在建立连接世代时随机排序，读库全部失败时返回读取错误。写入和事务使用写库候选组。Artisan 快照采用实际选中的写库端点凭据。原有键值覆盖保留其解析路径。旧版 `origin/v0.x` 使用 `read_replicas`。 [固定上游连接配置](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/core/src/config/database.rs)

WSL2 Linux x86_64、Rust 1.95.0。守卫执行 `cargo test --locked --offline -p openrust-framework --test config_section_replacement --test database_sql --no-run`。SQLite 配置段 4 项和数据库回归 18 项通过，通过真实 HTTP 获取两个角色的文件路径，并通过 Artisan 读取端点配置。Docker PostgreSQL 18.7、MySQL 8.4.13 和 MariaDB 11.8.10 分别通过端点集成测试，覆盖原生、SQLx、事务、不可达候选及仅读库失败时的行为。PostgreSQL 双向 TLS 快照套件 3 项通过，覆盖备选写库配置下的 SQL 和自定义归档恢复。三语文档构建及六项浏览器检查通过。SQL Server 独立验收继续跟踪。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/database-endpoint-v030-`。

实现及验收提交 `6232dbb7f02eb8e3138748b2128135154eeff7fb` 已推送至 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### 数据库连接时间精度

以 OpenRust `f8db3d257` 为基点。类型化连接默认保留六位小数秒，`DB_TIME_PRECISION` 可覆盖默认连接并校验 0 至 6。框架 `Query` 将类型化时间参数在编码前截断，模型自动时间戳在套用日期格式前截断。Schema 按显式列精度、连接精度、应用级 Schema 默认值的顺序选择。PostgreSQL `TIME` 生成显式精度。MySQL 与 MariaDB 的 SQLx 查询可解码驱动返回的单数字小时。旧版 `origin/v0.x` 连接配置无对应字段。驱动专用 SQLx 泛型参数、普通模型日期 cast 和骨架入口待后续验收。 [固定上游连接配置](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/core/src/config/database.rs) · [时间截断规则](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/temporal.rs)

WSL2 Linux x86_64、Rust 1.95.0。通过守卫执行 `cargo test --locked --offline -p openrust-framework --test config_section_replacement --test database_sql --no-run`。SQLite、Docker PostgreSQL 18.7、MySQL 8.4.13 和 MariaDB 11.8.10 均通过定向用例，每个引擎覆盖原生与 SQLx。验证事务写入将 `.987999999` 截断到 `.987`，并在三个服务端核实 Schema 的默认三位和显式六位列精度。配置段四项通过，包含实际 HTTP 写入 Eloquent 自动时间戳和 Artisan 配置读取。另有 18 项 SQLite 回归和六项三语文档浏览器检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/database-precision-v030-`。

实现及验收提交 `0daf628f03c2220ec3a99720732231638954a023` 已推送至 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### Eloquent 日期转换的连接精度

以 OpenRust `1f9381d1c` 为基点。普通 `Date`、`DateTime` 和带格式的日期转换使用连接精度，普通保存和批量插入在取得连接后也处理此前赋值的日期。脏值比较沿用写入精度。小数秒向所在秒的起点截断，覆盖 Unix 纪元前的时间。无法从自定义格式还原完整日期时保留已格式化的值，自定义设置器继续控制其输出。 [固定上游时间截断规则](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/temporal.rs)

WSL2 Linux x86_64、Rust 1.95.0。守卫执行 `cargo test --locked --offline -p openrust-framework --test config_section_replacement --test eloquent_models --no-run`。配置段四项通过，实际 SQLite HTTP 覆盖未绑定连接的模型保存纪元前时间、磁盘读取、批量插入和精度以下的脏值比较，Artisan 覆盖配置加载。Docker MySQL 8.4.13 和 MariaDB 11.8.10 的定向消费者均通过，各覆盖原生及 SQLx 驱动的模型保存、数据库读取及脏值比较。两项本地常规模型回归、三语文档构建和六项浏览器检查通过。MySQL 完整模型回归在 SQLx 下通过，原生驱动在无时间精度配置的回归用例中返回无符号生成主键，用例期望有符号整数，该项保持开放。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/model-precision-v030-`。

实现及验收提交 `f3f42b464d8db073194648277740a2e1dc07e667` 已推送至 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### MySQL 与 MariaDB 的生成主键

以 OpenRust `b9333c758` 为基点。固定上游的查询构造器 `insert_get_id` 返回 `i64`。OpenRust 保留现有 `Value` 返回类型，在 MySQL 系连接和事务上将 `i64` 范围内的生成主键表示为 `Value::Integer`，更大的值使用 `Value::Unsigned`。原生驱动返回空值或 SQLx 返回零时，模型保存保留显式提供的主键。连接级语句结果继续使用原有驱动表示。 [固定上游查询构造器](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/builder/execute.rs)

WSL2 Linux x86_64、Rust 1.95.0。守卫执行 `cargo test --locked --offline -p openrust-framework --test eloquent_models --no-run`。完整模型回归在 SQLite、Docker MySQL 8.4.13 和 MariaDB 11.8.10 上通过，两个服务端引擎均测试原生和 SQLx。实测连接自增主键、事务内生成 `9223372036854775808`、回滚后记录消失、显式主键，以及两种服务端各自的 `FOR UPDATE NOWAIT` 错误码与锁释放。三语站点构建及六项页面检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/model-generated-key-v030-`。

实现及验收提交 `c264b853b2bdd96f22dc1edd647af63873c719a4` 已推送至 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### 托管数据库 URL 凭据

以 OpenRust `11f620dd0` 为基点。类型化 `Database::apply_env` 识别托管服务环境变量 `LARAVEL_CLOUD=true`，将 `DATABASE_URL` 的 PostgreSQL、MySQL 和 MariaDB 凭据中原样出现的加号转换为 URL 编码的空格。测试覆盖已转义的加号、带加号的数据库名和查询参数，以及独立的写库 URL。保留托管平台环境变量的正式名称，六处使用位置均在品牌记录逐项列明。根应用骨架接入单独验收。 [固定上游配置](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/core/src/config/database.rs)

WSL2 Linux x86_64、Rust 1.95.0。守卫执行 `cargo test --locked --offline -p openrust-framework --test config_section_replacement --no-run`。Docker PostgreSQL 18.7 的配置段套件六项通过，Docker MySQL 8.4.13 和 MariaDB 11.8.10 各通过 HTTP 定向用例。每个服务端均以原生驱动和 SQLx 验证环境标记开启后认证成功、关闭后认证失败。三语站点构建及六项页面检查通过。品牌检查在变动文件中无发现，仓库其余文件仍有 64 处既有告警。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/database-cloud-v030-`。实际托管平台纳入 REL-V01。

实现及验收提交 `2c69de31d160c44741dff32266f7af3ce63d324a` 已推送至 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### 骨架数据库连接环境

以 OpenRust `5cc23032b` 为基点，根应用复用 `Database::apply_env`，`DATABASE_URL` 覆盖默认连接的地址，已有 `DB_URL` 继续为各声明连接提供基本 URL。默认连接读取池上限、时间精度、sticky 和读写端点，并保留骨架中的驱动配置。显式 `DB_CONNECTION` 优先，非空 `DATABASE_URL` 可按上游默认选择 `postgres`，未设置新地址的本地骨架仍默认 SQLite。安装器读取进程注入的 URL，并用框架连接预检写库。 [固定骨架环境样例](https://github.com/laravel/rust/blob/fbfe5334914f8dcb3808d6ca4233a80dc5bbc2a2/.env.example) · [固定框架配置](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/core/src/config/database.rs)

WSL2 Linux x86_64、Rust 1.95.0，根应用默认 feature，`Cargo.lock` SHA-256 为 `c3f53b0b1ad8e0e36c5b19886e720ef2a43f5f42058d714d41baa0260d6c2552`。构建守卫执行 `cargo test --locked --offline -p openrust --test configuration --test init` 的两个套件。配置四项通过。安装器 19 项通过，包含进程 URL 覆盖与失败时保留源文件。空 `API_PREFIX` 的启动路由冲突使一项原有预检回归失败，继续单独跟踪。SQLite、Docker PostgreSQL 18.7、MySQL 8.4.13 和 MariaDB 11.8.10 均使用独立程序通过 `route:list`、迁移、迁移状态、无效连接预检和 HTTP 数据库会话。三语站点构建和 12 项页面检查通过。品牌扫描涉及文件无发现，全仓仍报告 64 处既有告警。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/skeleton-database-v030-`。实际托管平台及完整发布组合归 REL-V01。

实现及验收提交 `48866c6d27b623780a35f8bfe65112ae8d941662` 已推送至 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### 安装器的 API 前缀预检

以 OpenRust `3b584b3ee` 为基点。固定上游 Console 在应用上下文内执行命令。OpenRust 的源代码安装器在路由装配前复用正常的 Artisan 参数、预设和环境文件解析，检查网页用户套件与通行密钥预设的空 `API_PREFIX`。发现空前缀时直接报告配置项并退出。正常命令继续进入完整应用启动。 [固定上游 Console](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/console.md)

WSL2 Linux x86_64、Rust 1.95.0。构建守卫执行 `cargo test --locked --offline -p openrust --test init --test configuration -- --test-threads=1`，安装器 21 项和配置 4 项均通过。独立 Artisan 进程覆盖环境变量注入、前置和后置 `--env`、网页完整预设及 API 通行密钥预设，核实退出码为 1 且原环境和用户配置文件保留。三语安装指南站点构建及六项页面检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/init-api-prefix-v030`。

实现及验收提交 `70c45272ada3f7668df90894ba32ff53094dc165` 已推送至 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### 框架日期时间参数

以 OpenRust `0df5d5067` 为基点。上游托管查询接收 Jiff 日历日期、时间、本地日期时间、时间戳和带时区时间。OpenRust 在现有 `QueryParameter` 入口接收同类框架类型，沿用连接精度，并将带时区值按 UTC 时刻写入。SQLite 的原生执行使用与 SQLx 一致的时间戳表示，MySQL 系原生执行按 UTC 日期时间写入。框架时间解码复用已有的单数字小时解析。 [固定上游参数](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/value.rs)

WSL2 Linux x86_64、Rust 1.95.0。守卫执行 `cargo test --locked --offline -p openrust-framework --test database_sql --test database_query_template --no-run`。SQLite、Docker PostgreSQL 18.7、MySQL 8.4.13 和 MariaDB 11.8.10 的实际事务 SQL 模板和读回定向用例全部通过，每种引擎覆盖原生及 SQLx。用例验证了跨日的 UTC 转换、三位小数秒和 PostgreSQL 类型化 NULL。原有连接时间精度回归在四种引擎通过，SQLite 查询模板三项通过。三语构建及六项页面检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/query-time-types-v030-`。

实现及验收提交 `911eca1510f94fda72d4ad1fdfdcac5ca80324c4` 已推送至 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### 托管查询的无符号整数参数

以 OpenRust `b0aa30af8` 为基点。托管查询将 `u8`、`u16`、`u32`、`u64` 和 `usize` 统一按无符号参数处理。PostgreSQL 使用 `bigint`，包括对应的 SQL NULL。PostgreSQL 和 SQLite 在执行前拒绝超过 `i64::MAX` 的参数，MySQL 和 MariaDB 使用完整的 `u64` 范围。旧版 `origin/v0.x` 的通用数据值已区分有符号和无符号整数。 [固定上游参数类型](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/value.rs) · [固定上游参数校验](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/query.rs)

WSL2 Linux x86_64、Rust 1.95.0。守卫执行 `cargo test --locked --offline -p openrust-framework --test database_sql --test database_query_template --no-run`。SQLite、Docker PostgreSQL 18.7、MySQL 8.4.13 和 MariaDB 11.8.10 的原生与 SQLx 均通过定向查询和事务消费者。实测 PostgreSQL 类型推断、SQLite 与 PostgreSQL 拒绝后继续同一事务、MySQL 和 MariaDB 读回 `u64::MAX`，以及 PostgreSQL 显式 SQLx 数组和 MySQL 系 SQLx 二进制模板回归。三语构建及六项页面检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/query-unsigned-v030-`。

实现及验收提交 `938bcd0bd6dc93da13b655ac450cf986a354f1fb` 已推送至 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### 托管查询日志的参数诊断

以 OpenRust `8b78257c4343b0bec01d84576fe31b0d6f580a87` 为基点。托管查询在驱动编码前统一记录调用者的 Rust 类型。普通 `bind` 只记录类型，`bind_visible` 同时记录输入的 `Debug` 文本。查询构造器已绑定的参数仍在前面，追加绑定时保留原来的参数顺序。自定义 `QueryParameter` 调用 `bind_visible` 需要实现 `Debug`，三语升级指南已记录迁移方式。上游执行错误也带有查询诊断，异常类型及错误呈现继续单独核对。 [固定上游 Query 契约](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/query.rs#L340)

WSL2 Linux x86_64、Rust 1.95.0，经构建守卫执行 `cargo test --locked --offline -p openrust-framework --test database_sql --test database_typed_query --test database_raw_expression --no-run`，随后分数据库运行 15 次测试。SQLite、Docker PostgreSQL 18.7、MySQL 8.4.13 和 MariaDB 11.8.10 的原生及 SQLx 路径均通过实际事务查询和日志核对。既有回归覆盖 PostgreSQL 数组及原生操作符、MySQL 和 MariaDB 二进制参数、查询构造器追加绑定及 SQLite 类型化查询。三语文档构建通过，数据库与升级指南在 `/` 和 `/docs/` 下通过 12 项浏览器检查。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/query-binding-diagnostics-v030-`。

实现及验收提交 `d9467e903705877cb5a271124a2c9a0e1ffe8bc8` 已推送至 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### 托管查询返回插入 ID

以 OpenRust `0ba3e40be4fb6cbfd5c19a53af8e64f952521318` 为基点。SQLite 和 PostgreSQL 的托管 `Query::insert_returning_id` 从单列 `RETURNING` 读取整数。语句返回零行时得到 `None`，结果含多列、空值或非整数时返回错误。MySQL 和 MariaDB 读取驱动提供的自增 ID。现有 SQLite 消费者已添加 `RETURNING id`，三语升级指南也记录了继续读取连接上一次插入行号的入口。 [固定上游 Query 契约](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/query.rs#L680)

WSL2 Linux x86_64、Rust 1.95.0。构建守卫执行 `cargo test --locked --offline -p openrust-framework --test database_sql --no-run`，随后运行 5 次定向测试。SQLite、Docker PostgreSQL 18.7、MySQL 8.4.13 和 MariaDB 11.8.10 均通过原生和 SQLx 事务验收。SQLite 与 PostgreSQL 验证返回表达式、跳过冲突、多列、NULL、文本和失败后的同一事务查询，MySQL 与 MariaDB 验证自增 ID。SQLite 原生事务和游标回归通过。三语文档构建及两个部署路径的 12 项浏览器检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/query-insert-id-v030-`。

实现及验收提交 `9ff13b46e1d974b0c059f23446cdea7d6e7a04ec` 已推送至 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### 托管查询执行失败的诊断

以 OpenRust `1ce21364e478a2799ea9348a4fab4e58c1fbf592` 为基点。固定上游的 `QueryError` 携带连接、驱动、SQL 与绑定诊断。OpenRust 的既有 `DatabaseResult` 保留四种驱动错误变体、底层 `source()` 及唯一约束判断，通过 `query_error()` 访问新增的查询诊断。错误文本保留执行摘要和带占位符的 SQL。驱动原文可从错误链读取，显式公开的值可从结构化绑定读取。原生与 SQLx 执行及游标使用同一套诊断表示。旧 `origin/v0.x` 的数据库会话使用 SeaORM 错误分类，未找到可复用的结构化查询诊断。三语升级指南记录了精确枚举模式需增加 `..`。统一成功查询与失败查询的完整观测元数据及非驱动错误上下文继续核对。 [固定上游故障诊断](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/diagnostics.rs)

WSL2 Linux x86_64、Rust 1.95.0。构建守卫执行 `cargo test --locked --offline -p openrust-framework --test database_sql --test database_typed_query --test database_query_template --test database_typed_eager --no-run`。15 次定向及模型回归通过。SQLite、Docker PostgreSQL 18.7、MySQL 8.4.13 和 MariaDB 11.8.10 各实测原生和 SQLx 的事务重复键、底层错误、绑定遮盖和游标失败。另通过 SQLite 真实 HTTP、SQLite／MySQL／PostgreSQL 的完整类型化模型回归及 PostgreSQL 缓存语句恢复。模型测试按原生驱动返回的唯一约束类型和 MariaDB 的 upsert 行数修正。MariaDB 扩展运行完整模型回归时仍在 `first_or_create` 并发冲突的共享锁回读失败。服务端日志已确认重复插入、保存点回滚和后续 `LOCK IN SHARE MODE` 查询，原始错误码及恢复条件继续核对。三语文档构建及 12 项浏览器检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/query-error-v030-`。

实现及验收提交 `89d1763ba281dcbd004e59687ae7953f633d1b36` 已推送至 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### MariaDB 模型创查的快照冲突

以 OpenRust `71e1d7f6bc5719d7313548123f9d52ca7010471f` 为基点。固定上游模型创查在插入冲突后执行写库共享锁回读。MariaDB 11.8 默认启用 InnoDB 快照隔离，锁定快照中不可见的行时会回滚整个事务。用 Docker MariaDB 的 `performance_schema.events_statements_history_long` 复现 `1062` 重复键后回读返回 `1020/HY000`。在 MariaDB 连接的原生和 SQLx 路径中，`1020` 现在和死锁一样使旧事务失效并执行回滚回调。外层连接有剩余尝试次数时开始新事务，保存点内无需重新执行原回调。MySQL 同名错误的分类沿用原规则。旧版未找到可复用的创查或错误分类。 [固定上游模型创查](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/model/write.rs#L692) · [MariaDB 快照隔离](https://mariadb.com/docs/server/server-usage/storage-engines/innodb/innodb-system-variables#innodb_snapshot_isolation)

WSL2 Linux x86_64、Rust 1.95.0。构建守卫运行 `cargo test --locked --offline -p openrust-framework --test database_sql --test database_typed_eager --no-run`，随后九次测试执行通过。Docker MariaDB 11.8.10 的原生与 SQLx 事务各实测单次尝试、保存点中的错误保留、事务失效、回滚回调只执行一次、失败写入撤销及第二次尝试提交。完整模型回归在 MariaDB 两条路径通过 `first_or_create` 和 `update_or_create` 的并发恢复。MySQL 8.4.13 的两条路径通过既有死锁测试，MySQL、PostgreSQL 18.7 和 SQLite 的完整模型回归通过，SQLite 另通过真实 HTTP。三语站点构建及六项浏览器检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/mariadb-find-create-v030-`。

实现及验收提交 `14b1b35c1fa13337199dcce3b51214902c52a5dc` 已推送至 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### 托管查询的执行信息

以 OpenRust `f3bf8ab1afe7cb1bf291549c4c1c7f52fac53730` 为基点。固定上游的 `QueryInfo` 同时服务成功事件及查询错误，包含查询构造位置、读取方法标记、隐式加入事务和驱动执行耗时。OpenRust 在 `QueryExecuted::query_info()` 及驱动错误的 `QueryError::query` 提供同一数据结构。读取方法即使指定写库仍记录为读取。计时排除连接池等待与应用处理游标的间隔。现有事件时长、读写连接角色和调用链继续供已有消费者使用。非驱动错误诊断、查询前回调的完整元数据及普通查询入口继续核对。旧 `origin/v0.x` 未找到对应的执行信息类型。 [固定上游查询信息](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/diagnostics.rs)

WSL2 Linux x86_64、Rust 1.95.0。构建守卫运行 `cargo test --locked --offline -p openrust-framework --test database_sql --test database_typed_query --test database_typed_cursor_observation --no-run`，随后 17 次实际测试通过。SQLite 两种驱动经应用的查询监听器验证构造行号、强制写库的读取、显式与隐式事务、单连接池等待以及游标释放。SQLite、Docker PostgreSQL 18.7、MySQL 8.4.13 和 MariaDB 11.8.10 的事务与失败游标都验证驱动错误上下文，三个容器另实测类型化游标与驱动专用绑定回归。三语站点构建及六项浏览器检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/query-info-v030-`。

实现及验收提交 `a365ba7cbdc87446f7b9f327f3b9e2415dbdd69b` 已推送至 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### 查询执行前的结构化信息

以 OpenRust `7168d8a70e01ba15e523d169b9903b64d6efbffc` 为基点。固定上游的 `DatabaseManager::before_executing` 与 `Connection::before_executing` 接收 `&QueryInfo`。管理器回调先运行，随后按顺序运行连接回调。OpenRust 已接入管理器、连接和门面入口，覆盖托管查询、普通 SQL、游标和 Schema 查询。原有四参数异步回调改用 `before_executing_with_transaction`，包括需要活动事务句柄的消费者。旧 `origin/v0.x` 未找到同类结构化回调。 [固定上游查询诊断](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/diagnostics.rs)

WSL2 Linux x86_64、Rust 1.95.0。构建守卫运行 `cargo test --locked --offline -p openrust-framework --test database_sql --test database_typed_query --test database_typed_cursor_observation --no-run`，随后 21 次实际测试通过。SQLite 原生及 SQLx 的应用入口验证管理器与具名连接回调、回调顺序、池已占满时拒绝执行、原始回调错误、无写入、构造位置、普通读取的隐式事务及游标首次轮询。Docker PostgreSQL 18.7、MySQL 8.4.13 和 MariaDB 11.8.10 验证事务、绑定和游标回归。三语站点构建和 12 项浏览器检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/query-guards-v030-`。

扩展组合通过构建守卫编译 `cargo test --locked --offline -p openrust-pulse -p openrust-telescope --test storage --test watchers --no-run`。Pulse 的 SQLite 聚合与保留窗口测试、Telescope 的嵌套查询来源测试通过。

实现及验收提交 `c3a1c100b5546fcebad67a74decf216793c7528f` 已推送至 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### 普通 SQL 的执行信息

以 OpenRust `612235bc70cb3c9eeff1fda08d303e540e057009` 为基点。连接、事务、游标与 Schema 会话中已进入成功事件的普通 SQL 使用 `QueryExecuted::query_info()` 提供调用位置、逻辑读写用途、隐式事务归属和驱动执行耗时。普通位置和命名绑定在结构化信息里隐藏值，现有日志仍可读取原始参数。旧 `origin/v0.x` 未发现对应的结构化执行信息。 [固定上游查询信息](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/diagnostics.rs)

本批保留了连接池普通游标在耗尽时触发事件的历史行为，首响应语义见[普通游标的首响应事件](#普通游标的首响应事件)，非驱动错误见[托管查询的非驱动错误定位](#托管查询的非驱动错误定位)。

WSL2 Linux x86_64、Rust 1.95.0。构建守卫执行 `cargo test --locked --offline -p openrust-framework --test database_sql --test database_typed_query --test database_typed_cursor_observation --no-run`，随后 SQLite 12 项、Docker PostgreSQL 18.7 四项、MySQL 8.4.13 五项、MariaDB 11.8.10 五项实际通过。应用监听器覆盖强制写库的读取、具名参数、单连接池等待、游标处理间隔、显式和隐式事务、Schema 读取。SQLite 的现有日志回归验证连接池角色和累计耗时。三语站点构建及两种部署路径的六项浏览器检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/ordinary-query-info-v030-`。

构建守卫分别执行 `cargo test --locked --offline -p openrust-pulse -p openrust-telescope --test storage --test watchers --no-run` 和同一扩展组合的 `--test provider --no-run`。Pulse 的 SQLite 聚合、慢查询位置与 SQL 筛选，以及 Telescope 的嵌套查询来源四项通过。

实现及验收提交 `b805cf746475c3a118c5951fb62eb426c52de598` 已推送至 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### 普通游标的首响应事件

以 OpenRust `53b50c52ebd9aa0dacb6653ee6d7db30ca6ff26c` 为基点。Laravel Rust v0.3.0 在首次成功读取或空结果时记录一次查询。连接池流式路径与事务流式路径使用首响应计时，PostgreSQL 声明游标在首次批次后派发。连接池游标提前释放后，已开始的监听任务可以拿到连接并完成。游标首响应之前的错误没有成功事件，首响应之后的错误继续由游标返回。旧 `origin/v0.x` 未发现可复用的首响应监听处理。 [固定上游游标执行](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/query.rs) · [固定上游数据库测试](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/tests/database_queries.rs)

本批曾实测原生 MySQL 和 MariaDB 在事务内提前丢弃游标后返回 `TransactionInterrupted`，两者覆盖了事务内读取完成。后续收口见[原生 MySQL 和 MariaDB 的事务游标释放](#原生-mysql-和-mariadb-的事务游标释放)。

WSL2 Linux x86_64、Rust 1.95.0。构建守卫执行 `cargo test --locked --offline -p openrust-framework --test database_sql --test database_typed_query --test database_typed_cursor_observation --no-run`。SQLite 两种驱动 12 项、Docker PostgreSQL 18.7 五项、MySQL 8.4.13 和 MariaDB 11.8.10 各六项实际通过。应用监听器验证首行之前登记事件、空结果、单连接池监听器在提前丢弃后完成、事务上下文和首响应之前的错误。SQLite 另验证已有首行后溢出错误仍从流返回且日志只有一条。构建守卫运行 `cargo test --locked --offline -p openrust-pulse -p openrust-telescope --test storage --test watchers --no-run`，Pulse 聚合及 Telescope 嵌套查询来源各一项通过。三语开发指南及升级页在两种部署路径完成 12 项浏览器检查。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/ordinary-cursor-v030-`。

实现及验收提交 `31eb98eb9a384919b4412be0fa00c1ae61056421` 已推送至 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### 原生 MySQL 和 MariaDB 的事务游标释放

以 OpenRust `df016e5b22d08c749dc25fd0e4a0b9c05281ec8d` 为基点。Laravel Rust v0.3.0 的 MySQL 用例在流式回调提前退出后继续使用原事务。OpenRust 原生驱动在事务游标完整读取一行后允许释放游标，下一命令通过现有 mysql_async 协议路径清理剩余结果。在等待行包及处理连接中断时继续标记租约为不可复用。旧 `origin/v0.x` 未找到可复用的原生事务游标处理。 [固定上游事务游标测试](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/tests/database_joining.rs)

WSL2 Linux x86_64、Rust 1.95.0。构建守卫执行 `cargo test --locked --offline -p openrust-framework --test database_sql --test database_typed_query --test database_typed_cursor_observation --no-run`。SQLite 两种驱动 12 项、Docker PostgreSQL 18.7 五项、MySQL 8.4.13 与 MariaDB 11.8.10 各八项实际通过。应用监听器验证事务游标提前释放后可以查询。两种服务器通过存储过程验证剩余结果集清理、连接 ID 一致、服务器错误 1644 及清理失败后继续并提交原事务。实际终止数据库连接验证首响应之前重试、首行之后返回原始断线且事件只记录一次，以及活动事务断线后禁止继续查询。三语文档构建及两种部署路径的六项浏览器检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/mysql-resume-cursor-v030-`。

实现及验收提交 `def2f44c7c00d58d81c41c4e7fb734579b63d6a3` 已推送至 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### 托管查询的非驱动错误定位

以 OpenRust `9825b03227dfc886e3fbed9f8e4dc852f5e07393` 为基点。Laravel Rust v0.3.0 将连接和事务获取等前置失败定位到查询构造处。OpenRust 在托管查询的前置错误上保存同一位置，`DatabaseError::original()` 可读取原始分类，`query_location()` 同样适用于附有 `QueryError` 的驱动执行错误。应用错误及 HTTP 调试诊断可读取查询位置。原始数据库错误的处理方式已写入三语升级说明。旧 `origin/v0.x` 未找到可复用的查询位置机制。 [固定上游执行路径](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/query.rs)

WSL2 Linux x86_64、Rust 1.95.0。通过构建守卫编译 `cargo test --locked --offline -p openrust-framework --test database_sql --test database_typed_query --test database_typed_cursor_observation --test error_conversions --test http_observation --no-run`。SQLite 两种驱动 12 项、Docker PostgreSQL 18.7 五项、MySQL 8.4.13 和 MariaDB 11.8.10 各八项通过。SQLite 覆盖前置回调拒绝、占满连接池超时、非法使用参数、原始错误与真实调用行号。29 项通用错误转换和一项真实 TCP HTTP 验证通过。HTTP 调试响应包含查询构造行号和源文件，并隐藏绑定值。三语站点构建及两个部署路径的 12 项浏览器检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/query-error-location-v030-`。

实现及验收提交 `c5dea2b3ad607cc8a5774b42f33b540d1079a8fc` 已推送至 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### 驱动专用的 SQLx 绑定

以 OpenRust `f9387e38e905a9678471103f1f3f12e0646e438c` 为基点。Laravel Rust v0.3.0 的 `Value` 规定中立参数的空值、二进制和 JSON 集合语义。OpenRust 的 SQLx 扩展通过 `TypedConnection::query` 和 `Transaction::typed_query::<DB>` 接受驱动的 `Encode` 与 `Type`，保留 SQLx 原生行。旧 `origin/v0.x` 未找到对应的查询级泛型绑定。 [固定上游参数类型](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/value.rs)

WSL2 Linux x86_64、Rust 1.95.0。构建守卫执行 `cargo test --locked --offline -p openrust-framework --test database_sql --test database_typed_query --test database_typed_cursor_observation --no-run`。SQLite 两种驱动 12 项、Docker PostgreSQL 18.7 六项、MySQL 8.4.13 和 MariaDB 11.8.10 各八项通过。PostgreSQL 直连及 PgBouncer 1.25.2 事务池验证同一 SQL 交替绑定 `PgInterval`、`PgRange<i32>` 及整数数组的带类型空值，覆盖事务写入回读和游标筛选。PgBouncer 配置 `max_prepared_statements=0`。MySQL 和 MariaDB 验证含非 UTF-8 字节的参数、结果和多结果集。SQLite 验证类型化查询的读写路由及事务。三语指南修正显式事务方法，站点在两种部署路径通过六项浏览器检查。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/driver-bindings-v030-`。

回归与验收提交 `7a68bb4e0c47a5cdea3ef61f38f727ea74154a61` 已推送至 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

## 框架发布后差异

| 提交 | 上游主题 | 状态 | 本地核对 |
| --- | --- | --- | --- |
| [`463d7c7c`](https://github.com/laravel/rust-framework/commit/463d7c7c89c3a5b5b49f8ed4e00b67b6271208a1) | Accept brackets in a URL's query, as Laravel does (#958) | HTTP 定向已验收 | [URL 校验的查询方括号](#url-校验的查询方括号)覆盖经典规则、声明式输入及字符串助手。 |
| [`c5f3f187`](https://github.com/laravel/rust-framework/commit/c5f3f187d67bc3ae7c72a6de720a04222b854aa0) | Use aws-lc-rs for TLS so connections prefer post-quantum key exchange (#1023) | WSL2 定向已验收 | [出站 TLS 密钥交换](#出站-tls-密钥交换)。托管 AWS、SQL Server 与最终制品仍待实测。 |
| [`036f0ce9`](https://github.com/laravel/rust-framework/commit/036f0ce912beb838be9a4eeb7cb818bcd80f89bb) | Read a JSON null at a MySQL path as NULL (#985) | 已定向验收 | [MySQL 与 MariaDB 的 JSON 路径空值](#mysql-与-mariadb-的-json-路径空值)。 |
| [`30cb7ff4`](https://github.com/laravel/rust-framework/commit/30cb7ff44291613bbb81ffa0123633b8927b9d00) | Ignore cross-origin referrers in Inertia::back() (#1012) | WSL2 定向已验收 | [同源回跳](#redirect-和-inertia-同源回跳)。 |
| [`0c56f955`](https://github.com/laravel/rust-framework/commit/0c56f9558006056585a39312b091346365095e14) | Log sent files with their status instead of 499 (#1014) | WSL2 定向已验收 | [响应传输访问日志](#响应传输访问日志)覆盖文件、范围、HEAD、分块、正文出错和提前取消。 |
| [`f8b23e62`](https://github.com/laravel/rust-framework/commit/f8b23e6275902024ee90f25537a376a94cf71c5e) | Match routes per HTTP method so static paths do not shadow parameters (#1000) | WSL2 定向已验收 | [按 HTTP 方法匹配路由](#按-http-方法匹配路由)。 |
| [`340dab7d`](https://github.com/laravel/rust-framework/commit/340dab7d9e8e06e2d409840d5422a42ec596bb4f) | Run the input middleware on a JSON body that is a list (#1007) | WSL2 定向已验收 | [JSON 输入中间件](#json-输入中间件)。 |
| [`7905307e`](https://github.com/laravel/rust-framework/commit/7905307e996532e1b2733238c35c08cbc5020a34) | Ping pooled connections that sat idle while the process was suspended (#1026) | 探活与连接寿命已定向验收 | [连接池寿命设置](#连接池寿命设置)。物理挂起待平台验收。 |
| [`788f4ace`](https://github.com/laravel/rust-framework/commit/788f4ace9ae85028df0be3f812fc5cd421a3a64d) | Reschedule early workflow wake-ups and round delayed queue timestamps up (#1029) | WSL2 本地已验收 | 已验[提前唤醒重新入队](#工作流提前唤醒重新入队)、[Redis 延迟取整](#redis-延迟取整)和 [SQS 多段延迟](#sqs-多段延迟)。真实 AWS 和托管平台复验归 REL-V01。 |
| [`5b215fcf`](https://github.com/laravel/rust-framework/commit/5b215fcf5c664b7e311fe6573d074460526aebf5) | Keep the idle connection ping inside the acquire timeout (#992) | 获取与初始化期限已定向验收 | [空闲连接探活](#空闲连接探活和获取超时)与[会话初始化期限](#会话初始化期限)。 |
| [`28df1f94`](https://github.com/laravel/rust-framework/commit/28df1f949c6ca7d745bc12a05b4c83d6d3f7ee2d) | Let the running step finish when its workflow run is cancelled (#1020) | WSL2 三库定向已验收 | Worker 允许已开始的步骤收尾，并在取消后停止推进工作流。见[工作流取消后的在途步骤](#工作流取消后的在途步骤)。 |
| [`cfe00530`](https://github.com/laravel/rust-framework/commit/cfe00530e11155e551309a8e0e6b5b750d28156d) | fix: ci failing on preflights testing (#1045) | 已等价，复用真实 TCP 验收 | 普通 `OPTIONS` 的 `Allow: GET, HEAD` 已由 [CORS 预检响应](#cors-预检响应)验收。 |
| [`fd92a5b7`](https://github.com/laravel/rust-framework/commit/fd92a5b76dab25a47380cf17b54190d990d608be) | Name spans for Sentry's tracing layer (#1049) | 邮件和短信、Redis、数据库、缓存、HTTP 客户端与服务端、队列、周期任务、工作流、Console、调度及输出字段已定向验收 | 见[出站 HTTP 流式正文跨度](#出站-http-流式正文跨度)、[HTTP 响应正文跨度](#http-响应正文跨度)、[日志与 OTLP 输出](#日志与-otlp-输出)、[邮件与短信跨度](#邮件与短信跨度)、[Redis 命令跨度](#redis-命令跨度)、[数据库查询跨度](#数据库查询跨度)、[缓存仓储跨度](#缓存仓储跨度)、[出站 HTTP 跨度](#出站-http-跨度)、[HTTP 请求跨度](#http-请求跨度)、[队列任务跨度](#队列任务跨度)、[周期任务和工作流跨度](#周期任务和工作流跨度)、[Artisan 与调度任务跨度](#artisan-与调度任务跨度)、[长驻 Artisan 命令跨度](#长驻-artisan-命令跨度)及[后台调度子进程跨度](#后台调度子进程跨度)。托管 Sentry 接收归发布复验。 |
| [`2983be09`](https://github.com/laravel/rust-framework/commit/2983be09528a5b19d29c7a71087d692d495c468b) | [0.x] Trust every routed host on Laravel Cloud in the default TrustHosts (#1047) | WSL2 真实 TCP 已验收 | [Laravel Cloud 默认主机策略](#laravel-cloud-默认主机策略)。托管平台实机归发布验收。 |
| [`54c44ad0`](https://github.com/laravel/rust-framework/commit/54c44ad0c7f23f3c76725eb8567f8a8c816a943e) | Add find_by_email to UserProvider for password reset lookups (#1057) | WSL2 定向已验收 | [密码重置邮箱查找](#密码重置邮箱查找)。 |
| [`f5c6c9ed`](https://github.com/laravel/rust-framework/commit/f5c6c9edf0805ebd09134b2e3dacf2d9d16ebab8) | fix: slow request body (#1044) | WSL2 定向已验收 | [请求正文读取超时](#请求正文读取超时)。 |

### 分页链接与模型游标

基于 `196b03cf1`，分页链接保留路径自带的 URL 片段，将追加参数和页码放在片段前。显式设置 `fragment` 时使用调用方给出的片段。模型别名查询的回归断言按固定上游游标使用排序名称的规则，读取 `scoped_items.id` 并使用返回的文本翻到下一页。显式按 `id` 排序仍使用 `id` 作为游标键。 [上游链接修复](https://github.com/laravel/rust-framework/commit/3f098590b5ee45815644b232a6f54ab6e9d19c72) · [固定游标源码](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/pagination/cursor.rs)

WSL2 Linux x86_64、Rust 1.95.0。`cargo test --locked --offline -p openrust-framework --test pagination --test eloquent_scopes -j 2 --no-run` 构建通过。共 18 项测试通过。SQLite、Docker MySQL 和 Docker PostgreSQL 的真实 HTTP 消费者覆盖无已有查询的片段、已有查询且片段含 `?`、显式覆盖片段。SQLite 和 PostgreSQL 的完整模型作用域用例验证别名游标向前翻页。三语站点构建、两种部署路径共 6 项浏览器检查和 `cargo fmt --all --check` 通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/pagination-v030-`。

本簇提交 `1f4ec66300e544a5f2923e17b24babbacd7c10eb` 已推送。`git ls-remote origin refs/heads/master` 确认该提交到达远端主分支。

### 读写路由与模型创查

基于 `a9204b623`，连接配置省略 `sticky` 时默认开启。在同一 HTTP 请求或 Artisan 执行中，修改后的读取会走写库。模型 Builder、类型化模型、`HasMany` 及其包装关系、`BelongsToMany` 和 `HasManyThrough` 的 `first_or_create`、`update_or_create` 在写库查找，即使显式关闭 `sticky` 也适用。普通查询及 `first_or_new` 继续按已有读写规则路由。 [默认 sticky](https://github.com/laravel/rust-framework/commit/213c0c6eba5e92397db374d19fed2d7ede859e81) · [写库查找](https://github.com/laravel/rust-framework/commit/9cfcd9c5aa249a4bcd08ffd761a0c343ff4a6720)

WSL2 Linux x86_64、Rust 1.95.0。`cargo test --locked --offline -p openrust-framework --test database_sql --test database_typed_query --test eloquent_relationships --test eloquent_scopes -j 2 --no-run` 构建通过。SQLite 的真实 HTTP／Artisan 和双文件读写库证实普通读取仍能访问副本、跨请求不继承修改状态、写库已有记录不会重复创建，以及新值等于副本旧值时仍会写入。类型化查询复验显式 `sticky: false` 和事务路由，关系测试在空副本上验证查找和更新。Docker MySQL 关系查询与查询计数通过。Docker PostgreSQL 的三个模型作用域用例、数组参数及真实 HTTP／Artisan 游标用例通过。三语站点构建、两种部署路径共 6 项浏览器检查和 `cargo fmt --all --check` 通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/database-routing-v030-`。

扩展回归中，SQLite 和 PostgreSQL 的 `model_scopes_query_replacement_and_eager_loads_follow_fixed_reference` 在读取别名查询游标的 `id` 参数时返回 `InvalidCursor`。改动前的 `a9204b623` 在 SQLite 同一断言复现，日志为 `database-routing-v030-prechange-cursor.log`。该用例已在[分页链接与模型游标](#分页链接与模型游标)中修正并复验。

本簇提交 `41ba0be05e9dacc65bc94e394082890539361c56` 已推送。`git ls-remote origin refs/heads/master` 确认该提交到达远端主分支。

### 扩展 Provider 迁移声明

基于 `c3c6504e1`，Webhook 服务端和内容审核用模块级声明读取各自的 `database/migrations`。同一目录生成编译迁移和发布源码，移除 Provider 的手工文件映射。发布保留文件名和账本标识，按包路径选择迁移时也能使用重新编译的同名应用覆盖。包的构建脚本跟踪目录的新增、修改和删除。`origin/v0.x` 未找到对应的两套 Provider 迁移目录。 [固定上游声明](https://github.com/laravel/rust-framework/commit/3056676606216513a1e74292c9f072ffb1e806d7)

WSL2 Linux x86_64、Rust 1.95.0。组合 `cargo test --locked --offline -p openrust --features webhook-client,webhook-server,content-moderation --test webhooks_app -j 2 --no-run` 通过。真实 Artisan 用 SQLite、Docker MySQL 和 PostgreSQL 验证 Webhook 8 份、内容审核 9 份迁移及按包隔离回滚。SQLite 的资源发布、重复发布保留修改和重新构建后的真实应用覆盖通过。组合夹具的接收回归另通过 18 个真实 HTTP 请求与 6 个独立 Artisan Worker。 使用 `cargo check --locked --offline -p openrust --bin main --no-default-features -j 2` 验证两个包均关闭，再分别追加 `--features webhook-server` 和 `--features content-moderation` 验证单独启用，三组均通过。三语站点构建、两种部署路径共 12 项浏览器检查及格式检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/package-migrations-v030-`。

### Webhook 服务端和内容审核的 Transaction 迁移

以 OpenRust `29babc79230c9b3dda4ac6ec7970ec0cad724876` 对照固定框架的事务迁移步骤。Webhook 服务端 8 份和内容审核 9 份迁移由 `MigrationDefinition::in_transaction` 注册。迁移函数使用 `&mut Transaction` 访问 Schema 和回滚前的数据检查。预演打印 DDL，实际回滚检查存量业务记录。两包的文件名继续作为发布和账本的标识。 [固定上游迁移执行器](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/migrations.rs)

WSL2 Linux x86_64 与 Rust 1.95.0。构建守卫执行 `cargo test --locked --offline -p openrust --features webhook-client,webhook-server,content-moderation --test webhooks_app --no-run`，用该程序在 SQLite、Docker MySQL 和 PostgreSQL 分别运行两包 Artisan 迁移、双向预演和按包回滚。实测 Webhook 限额与内容审核墓碑有记录时拒绝回滚，对应表和账本记录仍存在。SQLite 实测资源发布、重复发布保留编辑，以及重新编译后按包路径使用应用的同名迁移。Webhook 接收回归通过 18 个真实 HTTP 请求与 6 个独立 Artisan Worker。两包关闭与分别启用通过三组 `cargo check --locked --offline -p openrust --bin main --no-default-features` 检查。三语文档构建、两个部署路径的 12 项浏览器检查和差异检查通过。日志位于 `target/tmp/rel-v01-wsl/lr03-transaction-migrations/`，前缀为 `package-transaction-`。

实现提交 `92e75025fd72f8bc9743b1a5490436e2fab089c0` 已推送到 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### Webhook 客户端的 Transaction 迁移

以 OpenRust `c7dd35e150ccb00d9eef052d716082f0851fb387` 对照固定框架的事务迁移步骤。客户端九份迁移以 `MigrationDefinition::in_transaction` 注册，发布资源沿用相同文件名。实际回滚检查附件引用与暂存登记、待派发接收记录及重放审计。公开的 `CreateWebhookCallsTable` 仍可独立注册，并调用同一迁移定义。 [固定上游迁移执行器](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/migrations.rs)

WSL2 Linux x86_64、Rust 1.95.0，构建守卫执行 `cargo test --locked --offline -p openrust --features webhook-client,webhook-server,content-moderation --test webhooks_app --no-run`。使用该程序在 SQLite、Docker MySQL 和 PostgreSQL 上分别验证九份迁移的预演、执行、附件暂存记录阻止回滚及清空后的整包回滚。SQLite 上的真实应用通过资源发布、重复发布保留编辑，以及重新编译后运行同名应用迁移。接收套件通过 18 次 HTTP 请求与 6 个独立 Artisan Worker。三语文档构建和两个部署路径的 6 项浏览器检查通过。完整路由脚本仍停在[既有的模型批量清理问题](#请求正文读取超时)。日志位于 `target/tmp/rel-v01-wsl/lr03-transaction-migrations/`，前缀为 `webhook-client-transaction-`。

`cargo test --locked --offline -p openrust-webhook-client --test provider` 的 3 项测试通过。独立应用注册 `CreateWebhookCallsTable`，实际通过 Artisan 创建并回滚接收表。以 `cargo check --locked --offline -p openrust --bin main --no-default-features` 验证客户端关闭，追加 `--features webhook-client` 验证单独启用，两组均通过。

实现提交 `9c508101f689ea27b4ab1efe7f473d217092a846` 已推送到 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### 软删除模型批量清理

以 OpenRust `d768282ff95514606cd13fbfd4ffa54655097988` 核对。固定 Laravel Rust 源码未定义 `MassPrunable`，补充基线对软删除模型使用 `forceDelete()`。OpenRust 在取出执行永久删除的底层查询前绑定模型连接，保留显式筛选条件及原有的批次进度和预演行为。 [固定 Laravel PHP 源码](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Eloquent/MassPrunable.php)

WSL2 Linux x86_64 与 Rust 1.95.0，通过构建守卫执行 `cargo test --locked --offline -p openrust --features webhook-client,webhook-server,content-moderation --test webhooks_app --no-run`。从 `tests/webhooks_routes_acceptance.py` 调用实际 Artisan 的逐实例和批量清理验收，在 SQLite、隔离 Docker MySQL 8.4.13 与 PostgreSQL 18.7 上通过。覆盖预演、显式上限、默认分批、当前作用域行为、逐批进度、回调给出零上限时拒绝写入，以及直接调用 `MassPrunable::prune_all`。完整 SQLite Webhook 路由套件越过清理阶段，随后在 `route:list` 对公开回调的两个 `Closure` 中间件标签断言失败。三语 Eloquent 文档已描述本次恢复的行为。日志前缀为 `target/tmp/rel-v01-wsl/lr03-transaction-migrations/mass-prune-connection-`。

实现提交 `22edfe455839ac1d3df84c9206554650b1d34d8b` 已推送到 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### Webhook 路由和附件验收夹具

以 OpenRust `caa202926ff62075cce5c22f2eee4a30a3c7f60e` 核对。未加入路由组的 Webhook 回调保留包内的正文和上传限额中间件，`route:list --json` 将两者显示为 `Closure`。路由验收使用构建守卫提供的项目内临时目录，使 WSL2 附件测试在支持 Unix 文件权限的项目 ext4 卷上执行。

Rust 1.95.0 构建的 Webhook Client、Server 与内容审核组合，在 WSL2 上执行 `tests/webhooks_routes_acceptance.py`。SQLite、隔离 Docker MySQL 8.4.13 和 PostgreSQL 18.7 均完整通过。每库的路由与控制器阶段覆盖 148 个真实 HTTP 请求和 89 个独立 Artisan Worker，并实际验证私有附件文件权限、去重、篡改拒绝、崩溃补偿和回滚保护。日志前缀为 `target/tmp/rel-v01-wsl/lr03-transaction-migrations/mass-prune-connection-`。

验收夹具提交 `61aba48c15f953e36428e61477267c95ffd89450` 已推送到 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### 内容审核回调消费者复验

#### 内容审核恢复调度

2026-12-14，`master` 基点 `234aa0e0f38be29bf7eb0bf5e8dc249d13672f30`。按[调度命令与字面参数](#调度命令与字面参数)将 `tests/support/driver_extensions/moderation.rs` 中的 `moderation:recover` 登记迁移到 `command_args`。仅修正独立消费者，公开接口和三语用法不变。

WSL2 Linux，构建守卫下用 `tests/moderation_callback_association_acceptance.py <driver_extensions_app> --auto-wake` 验证 Sightengine、腾讯云、阿里云各自的 SQLite、MySQL、PostgreSQL 同库队列，以及 SQLite 加 `--redis-recovery`，共 12 组通过。实际 HTTP 接收模拟供应商签名通知，Artisan 执行补派与 `schedule:run`，Worker 消费恢复任务并检查原任务查单、重复通知隔离。未重新覆盖 MySQL／PostgreSQL 加 Redis 或 CM-04 外部服务。

阿里云 Redis 首轮在主动断连前的进度通知补派有一条待重试；独立复跑未复现，另在调试版默认栈触发 `schedule:run` 主线程栈溢出。以 `prlimit --stack=67108864:67108864`、`RUST_MIN_STACK=16777216`、Redis 8.10.3、SeaweedFS 4.53 连续两次通过，不能据此判定两个问题已修复。

#### 调度任务作用域栈占用

2026-12-14，基点 `e8d2b6c34`。WSL2 Linux x86_64，Rust 1.95.0，隔离快照通过构建守卫运行 `cargo test --locked --offline -p openrust --features content-moderation,webhook-client --test driver_extensions_app --no-run`（未优化，关闭调试符号）。阿里云 SQLite + Redis 8.10.3 的 `moderation_callback_association_acceptance.py --auto-wake --redis-recovery` 在默认 8192 KiB 主线程栈的 `schedule:run` 复现溢出。将事件 Future 在进入应用作用域前固定到堆上，保留原有并发集合与取消语义。相同命令不设 `RUST_MIN_STACK` 通过 HTTP、断连补派、恢复调度与 Worker 查单。对照 objdump，调度循环轮询函数序言的整页栈分配从 `0x91000` 降至 `0x31000` 字节。

同组合加入 `-p openrust-framework --test schedule_clock --test scheduling`，替换上述消费者测试和 `--no-run`，以 `RUST_MIN_STACK=16777216` 通过两套回归。默认测试线程仍在 `active_sub_minute_task_skips_repeats_and_finishes_after_the_deadline` 溢出，不能外推为所有栈大小通过。无公开用法变化。

#### 默认测试线程调度复验

2026-12-14，基点 `edc27dacf`。将 Artisan 命令 Future 在进入延迟回调作用域前装箱，前后台调度在追踪入口使用 `ConsoleFuture`，动作在捕获 panic 前装箱。减少嵌套轮询时的栈占用，不改变命令、追踪或钩子的公开契约。仅调整追踪层仍会在阻塞回调或嵌套命令溢出；同步队列混合场景也须覆盖。

WSL2 Linux x86_64，Rust 1.95.0，构建守卫、隔离源码、未优化且关闭调试符号，未设置 `RUST_MIN_STACK`。运行 `cargo test --locked --offline -p openrust -p openrust-framework --features content-moderation,webhook-client --test scheduling --test schedule_clock`，分别通过 20 和 14 项，另有 3 个由父测试启动的夹具。覆盖 `TestApp::artisan`、独立 Artisan、字面参数、追踪、失败后继续、任务钩子与跨分钟运行。本轮不计作外部 Redis 联测或其他平台验收。

#### 进度通知首次补派

2026-12-14，基点 `2ec8a17d4`。WSL2 Linux 默认栈，构建守卫重建 `driver_extensions_app`（Rust 1.95.0，`content-moderation,webhook-client`）。SQLite、独立 Redis 8.10.3、SeaweedFS 4.53，`moderation_callback_association_acceptance.py <binary> --auto-wake --redis-recovery --redis-server <redis-server>`，Sightengine、腾讯云、阿里云两轮并发均通过。第二轮包含新增进度记录处理断言，日志在 `target/tmp/callback-concurrent-*.log`。

腾讯云与阿里云各追加一次 `--interrupt-fragment`：实际签名 HTTP 接收后首次补派断连，Artisan 返回失败并保留原路由意图，恢复后租约内预演可派发零条。夹具令租约到期后补派一条，Worker 标记进度已处理，不提前查单或关联，随后终态通知仍能延期、唤醒与完成原任务查单。缺少 `--redis-recovery` 时参数校验拒绝。仅验证故障恢复，未复现先前非注入失败；现有 `recover_dispatches` 将授权、路由解码及入队错误合并计数，不能据此判定原因为 Redis。

#### 补派失败阶段诊断

2026-12-14，基点 `575c0df5d`。沿用 Webhook 客户端专项恢复租约契约，公开 `recover_dispatches` 和报告结构不变。真实补派失败时 Artisan 追加重放授权、路由解码、队列派发计数；预演、积压 JSON、退出码及租约不变。阶段不代表底层故障原因。

WSL2 Linux x86_64，Rust 1.95.0，构建守卫隔离运行 `cargo test --locked --offline -p openrust --features content-moderation,webhook-client,webhook-server --test driver_extensions_app --test webhooks_app --no-run`。SQLite 的 `tests/webhooks_routes_acceptance.py` 通过，含公开路由 148 个 HTTP、89 个 Worker，以及重放拒绝、损坏路由、独立队列故障和恢复；损坏路由的标记及接收 ID 未出现在命令输出。阿里云 `tests/moderation_callback_association_acceptance.py` 加 `--auto-wake --redis-recovery --redis-server <redis-server> --interrupt-fragment` 通过，Redis 8.10.3 断连只计队列派发失败。三语 `node docs/tests/check_content.mjs` 与定向 rustfmt 通过。本轮未重验 MySQL、PostgreSQL、文档浏览器或真实供应商；原非注入失败原因仍未知。

#### 补派诊断三库复验

2026-12-14，`master` 的 `a987f1715`，复用上一批 WSL2 Linux 的 `webhooks_app-5557fe9e85590ef2`。构建守卫分别运行 `python3 -B tests/postgres_acceptance.py -- python3 -B tests/webhooks_routes_acceptance.py <binary>` 和同参数的 `tests/mysql_acceptance.py`。本机 Docker 隔离 PostgreSQL 18.7（批次 `16a695a3ad4db87778d3a020089a2ddf`）与 MySQL 8.4.13（批次 `94f2b954c39387cba6e2a9828984a16f`），两者退出码均为 0，验收容器已移除。

每库公开路由与控制器 148 个真实 HTTP、89 个独立 Worker，另通过独立数据库队列的补派、路由损坏与恢复、重放拒绝、输出脱敏和租约竞争。与上批 SQLite 合计覆盖三库。未将独立数据库队列结果计为 Redis 组合验收。

#### 首轮验签与关联

以 OpenRust `628264bc0845c92e65fd50be3055393ce2d0a6bf` 为基准，修复独立驱动验收夹具的异步布局编译限制。验签和关联脚本使用构建守卫的项目内临时目录，WSL2 凭据夹具在 ext4 上实测文件权限。超过已配置的 2048 字节正文上限时，验收断言 HTTP 413。

WSL2 Linux x86_64、Rust 1.95.0。构建守卫执行 `cargo test --locked --offline -p openrust --features content-moderation,webhook-client --test driver_extensions_app --no-run`。在 SQLite、Docker MySQL 8.4.13 和 PostgreSQL 18.7 上分别运行 `tests/moderation_callback_acceptance.py` 与 `tests/moderation_callback_association_acceptance.py --auto-wake`，共六组通过。Sightengine 本地协议夹具覆盖真实 HTTP 验签、旧凭据轮换、去重、独立 Artisan Worker、提前回调、延期唤醒、范围隔离与原任务查单。关联测试使用锁定的 SeaweedFS 镜像、FFmpeg 7.0.2 和 ffprobe 6.0。真实供应商回调仍归 CM-04。日志前缀为 `target/tmp/rel-v01-wsl/lr03-transaction-migrations/moderation-callback-current-`。

验收提交 `0c4e1174374b5d58cbaf892c51759c03839c7ce5` 已推送到 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### 根应用模块级迁移声明

基于 `8aa08ab05`，根应用使用 `openrust::database::migrations!(pub(crate) fn entries = "database/migrations")`。宏按文件名排序并生成模块和静态迁移条目，跳过声明所在的 `mod.rs` 和隐藏文件，空目录生成空条目。现有 `Definition`、迁移构建标记及数据库账本保持原有契约。本批对齐模块级声明和根应用装配。扩展 Provider、独立发布消费以及上游 `Transaction`／`Connection` 迁移签名随数据库批次继续。对照 `origin/v0.x` 的 `database/migrations/accounts.rs`，该源码使用 SeaORM 的迁移 trait。 [固定宏源码](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/macros/database/src/migrations.rs) · [骨架提交](https://github.com/laravel/rust/commit/b18bf91fba93decc00511d3e89de3e9dc859964a)

WSL2 Linux x86_64、Rust 1.95.0。`cargo test --locked --offline -p openrust --test migrations -j 2 --no-run` 构建后，根应用 Artisan 在 SQLite、Docker MySQL 8.4 和 PostgreSQL 18 实测迁移账本和回滚。SQLite 和 MySQL Schema 导出及恢复通过。Artisan 生成的迁移与空目录经同一模块声明入口编译。 隔离源码重新构建后，Artisan 实测新生成迁移从 Pending 到 DONE，移除文件后增量构建也清除了条目。SQLite 并发验收使用项目内 WSL ext4 临时目录。MySQL Schema 导出单独使用关闭 binlog 的一次性容器，以允许测试账号创建触发器，验收后已回收容器与临时数据库。三语站点构建、两种部署路径共 6 项浏览器检查及格式检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/module-migrations-v030-`。

### HTTP 连接空闲超时

基于 `fa3f2fc1b`，新增 `SERVER_IDLE_TIMEOUT` 与 `server.idle_timeout`，默认 75 秒，设为 0 关闭。常规启动、Artisan 开发服务和预渲染维护页共用 HTTP/1 连接循环，以 Hyper 的请求头时限覆盖首次请求、不完整的请求头和连接复用间隔。现有关闭流程继续停止接收并等待在途请求。对照 `origin/v0.x` 的 `vendor/openrust/framework/src/config/server.rs`，该版本记录的是请求与关停时限。 [固定上游配置](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/core/src/config/server.rs) · [固定连接实现](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/src/foundation/connections.rs)

WSL2 Linux x86_64、Rust 1.95.0。`cargo test --locked --offline -p openrust --test artisan_entry --test maintenance_http -j 2` 通过 6 项。Artisan 真实连接覆盖 1 秒时限、关闭时限、未发送请求、未完成请求头和响应后的空闲状态，维护页消费者和开发服务关停通过。生产环境配置启动的调试构建实测 75.00 秒关闭空闲连接，随后探活与 SIGTERM 退出通过。Artisan 配置读取验证默认值和拒绝负数。三语构建、两种部署路径共 6 项浏览器检查及格式检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/idle-server-v030-`。最终生产构建与平台验收归 REL-V01。

### 可信代理通配配置

基于 `89597b849`，将 `trust_proxies` 和 `trustedproxy.proxies` 中的 `*`、`**` 定义为仅信任当前连接的代理。通配符优先于同时配置的地址及 CIDR，沿用现有 `REMOTE_ADDR` 的对端匹配机制。客户端地址取最近的非可信转发节点，无转发地址时使用传输对端。对照了 `origin/v0.x` 的 `vendor/openrust/framework/src/http/proxy.rs`。 [固定上游差异](https://github.com/laravel/rust-framework/commit/3d0c025b14871085b1e098b354c0d29e1c98aa46)

WSL2 Linux x86_64、Rust 1.95.0。`cargo test --locked --offline -p openrust -p openrust-framework --test trusted_proxies --test request_facade --test urls -j 2` 通过 25 项。根应用经真实 TCP 验证两种通配符、`Forwarded` 与 `X-Forwarded-For`、无转发头、显式配置优先级、异常响应和 URL 来源。三语站点构建、两种部署路径共 6 项浏览器检查及 Rust 格式检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/proxy-peer-v030-`。最终平台复验归 REL-V01。

### 出站 TLS 密钥交换

基点 `1b52333405b23a611102afc6cd731a92aa36871f`。框架启用 rustls `prefer-post-quantum`。HTTP 客户端、Redis 和原生 MySQL 使用统一的 AWS-LC 默认提供方，原生 PostgreSQL 和 SQLx 兼容连接同样启用 AWS-LC。gRPC 和 SQL Server 的 TLS 入口使用同一进程默认配置。进程级安装尊重应用已安装的提供方。旧 `origin/v0.x` 的 gRPC TLS 入口显式安装 `ring`。 [固定上游实现](https://github.com/laravel/rust-framework/blob/c5f3f187d67bc3ae7c72a6de720a04222b854aa0/crates/core/src/tls.rs)

锁定的 AWS SDK 通过 `aws-smithy-runtime 1.16.4` 的 `default-https-client` 启用 `aws-smithy-http-client 1.5.3` 的 `rustls-aws-lc`，连接器显式选择 `AwsLc`。S3、SQS、SES 和 DynamoDB 沿用该 SDK 连接器，锁定依赖保持一致。AWS SDK 路径的提供方依据锁定构建图及连接器源码确认，托管服务互操作随 REL-V01 核对。 [锁定 SDK 连接器](https://docs.rs/aws-smithy-http-client/1.5.3/src/aws_smithy_http_client/client.rs.html#89-116)

WSL2 Linux x86_64、Rust 1.95.0。构建守卫执行 `cargo test --locked --offline -p openrust -p openrust-framework --test http_client_options --test database_sql --test grpc --test redis --no-run`，按入口运行 32 项。真实 HTTPS 验证服务端协商 `X25519MLKEM768` 及仅支持经典组时协商 `X25519`。gRPC 覆盖实际 HTTP 和 Artisan 的双向 TLS、缺少客户端证书及错误证书拒绝。Docker PostgreSQL 18.7 验证原生与 SQLx 双向 TLS，MySQL 8.4.13 验证证书与主机校验并运行独立 Artisan 迁移，Redis 8.12.0 验证受信与不受信 CA 及跨节点重定向。SQLite 18 项通过，修正旧夹具对游标首个成功响应的事件计数。三语 HTTP 客户端页通过两种部署前缀的六项浏览器检查。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/aws-lc-tls-v030-`。

实现提交 `b797bf83950970a993f9f4bea98829d603efbb18` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### Laravel Cloud 默认主机策略

基点 `20037b9f4ba956dd95be28b28f74b42735754e92`。发布版的默认规则按应用 URL 校验有效主机，发布后在 Laravel Cloud 接受平台路由的域名。OpenRust 的既有 `trust_hosts` 和 `trust_hosts_with` 保留 PCRE、异步解析器及显式原始主机与有效主机双重校验。默认规则及代理请求级元数据由 HTTP Kernel 装配，读取应用环境快照中的平台变量。旧 `origin/v0.x` 的 `vendor/openrust/framework/src/http/proxy.rs` 可复用传输对端的语义。 [固定发布规则](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/http/src/http/middleware/hosts.rs) · [固定上游修正](https://github.com/laravel/rust-framework/commit/2983be09528a5b19d29c7a71087d692d495c468b)

迁移影响为默认 HTTP 入口的主机判定。部署使用 `APP_URL` 对应的公开主机，额外域名通过既有 `trust_hosts` 接口配置。健康探针也经过内核的来源校验。识别 Laravel Cloud 后默认信任直连代理，显式代理配置优先。三语请求页与升级指南写明配置方式。托管平台入口单列发布实机复验。

WSL2 Linux x86_64、Rust 1.95.0，经构建守卫执行 `cargo test --locked --offline -p openrust -p openrust-framework --test startup --test trusted_proxies --test middleware_lifecycle`，45 项通过。真实 TCP 覆盖生产域名与子域、Cloud 路由域名、空和非空转发主机、转发地址和协议、配置覆盖、异步规则与本地环境。骨架夹具按实际托管地址发送请求，URL 生成测试使用 `testing` 环境测试无主机行为。三语请求页及升级指南在两种部署前缀共 12 项浏览器检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/cloud-default-hosts-v030-`。

实现提交 `78d1c9e759024723e213a5ab05e4b687df995ceb` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### JSON 输入中间件

基于 `2b6078a9a`，原有异步 JSON 解码已转换数组，本批补齐同步 `Request::json` 的数组和顶层字符串，以及异步和已读取缓存的顶层字符串。字符串单值使用路径 `0`，数组路径使用零起始索引。新增 `ConvertEmptyStringsToNull::except`，通过现有中间件替换入口启用。中间件保留原始正文，`Request::transform_input` 仍接收对象的具名字段。对照 `origin/v0.x` 的 `vendor/openrust/framework/src/http/request/normalize.rs`，沿用当前框架已有的点路径、通配符和输入预算。 [固定上游差异](https://github.com/laravel/rust-framework/commit/340dab7d9e8e06e2d409840d5422a42ec596bb4f)

WSL2 Linux x86_64、Rust 1.95.0。`cargo test --locked --offline -p openrust-framework --test request_input --test request_body_timeout -j 2` 通过 47 项。真实 TCP 覆盖 `Json<T>`、`json_as`、缓冲 `json`、排除规则、空数组、对象闭包、原始正文和无效 JSON，既有表单、上传和正文超时回归通过。三语站点构建、两种部署路径共 6 项浏览器检查及 `cargo fmt --all --check` 通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/json-input-v030-`。最终平台复验归 REL-V01。

### 按 HTTP 方法匹配路由

旧基线先在同一域名组选择路径，再检查该路径登记的方法。发布后修复按请求方法分别选路，允许同一路径的 POST 字面路由和 GET 参数路由分别命中。域名组内继续逐段比较路径，显式 HEAD 优先于 GET 补充的 HEAD。普通路由均未命中请求方法时，从符合路径及域名的路由合并 `Allow` 方法集。自动 OPTIONS 和 405 使用相同分隔格式。API 405 使用匹配路由的 API 元数据，并继续尊重应用异常渲染配置。原生约束、扩展方法和路由缓存复用现有入口。 [固定路由差异](https://github.com/laravel/rust-framework/commit/f8b23e6275902024ee90f25537a376a94cf71c5e)

WSL2 Linux x86_64 使用 Rust 1.95.0 与锁定依赖。`cargo test --locked --offline -p openrust-framework --test routing_resolution --test routing_methods --test routing_groups --test sensitive_requests --test api_prefix_boundary --test routing_literal_patterns --test controller_resource_registration --test optional_route_conflicts -j 2` 通过 25 项。真实 TCP 与 Artisan 冷启动及缓存启动覆盖不同方法的字面和参数路由、同方法路径优先级、显式 HEAD、重叠域名、API JSON 405 和自动 OPTIONS。根应用 `cargo test --locked --offline -p openrust --test http real_http_requests_cover_optional_constraints_and_named_middleware_priority -j 2 -- --exact` 通过。Webhook Client、Server 与内容审核组合构建通过，SQLite 扩展夹具在 Artisan `route:cache` 前后均实测 Webhook 自动 OPTIONS 的 200 与完整 `Allow`。完整 Webhook 路由和模型清理专项继续按现有待办跟踪。三语站点构建、两种部署路径的 6 项浏览器检查及 `cargo fmt --all --check` 通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/method-routing-v030-`，最终平台复验归 REL-V01。

### 密码重置邮箱查找

基于 `b8e408e16`，类型化 `UserProvider`、擦除类型的 `Provider` 和现有动态适配器都提供 `find_by_email`。默认实现仅为邮箱登录复用登录查找。用户名登录的提供器须实现邮箱查找。派生宏暴露 `DerivedAuthenticatable::EMAIL`，模型提供器据此识别邮箱字段。密码代理的单一邮箱凭据进入这一入口，带其他筛选条件的凭据继续走完整查询。 [固定框架差异](https://github.com/laravel/rust-framework/commit/54c44ad0c7f23f3c76725eb8567f8a8c816a943e)

WSL2 Linux x86_64 与 Rust 1.95.0 执行 `cargo test --locked --offline -p openrust-framework --test derived_authenticatable --test native_user_provider --test password_reset --test password_user_bindings -j 2`，11 项通过，使用 SQLite、Docker MySQL 和 Redis。通过应用 HTTP 请求确认用户名提供器能按邮箱签发与消耗令牌，覆盖未知邮箱、令牌复用和提供器缺少查找实现。用 `cargo test --locked --offline -p openrust-fortify --test password_reset_http -j 2` 构建 Fortify 消费者，并在独占 Docker MySQL 夹具执行它，6 项真实 HTTP 测试通过。共享实例的测试账户缺少夹具所需权限，独占实例允许验证触发器模拟的保存失败。补充了 Fortify 夹具的英语区域设置。三语文档构建与 6 项浏览器检查、格式与差异检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/reset-email-v030-`。

### Redirect 和 Inertia 同源回跳

基于 `77b6757b7` 及本批实现，框架原有 `Redirect::back` 已依次选择同源 Referer、会话上一页与显式回退。补充相对路径的控制字符检查，并经实际 HTTP 复验会话回退与可信代理来源。Inertia 适配器把会话记录的上一页交给协议层。显式回跳、带错误回跳与空 200 自动回跳采用同源 Referer、会话上一页、`/` 的顺序。同源检查按协议、主机和端口比较，使用框架计算的有效来源。 [固定 Redirect 差异](https://github.com/laravel/rust-framework/commit/5abd67db023d37f96e52bf5189cee572e17be3e3) · [固定 Inertia 差异](https://github.com/laravel/rust-framework/commit/30cb7ff44291613bbb81ffa0123633b8927b9d00)

WSL2 Linux x86_64 与 Rust 1.95.0 执行 `cargo test --locked --offline -p openrust-framework --features inertia --test urls --test inertia_errors --test inertia_validation --test csrf -j 2`，19 项通过。场景包含不同主机、协议和端口、会话回退、带验证错误的回跳和空响应的 303。三语站点构建和两种部署路径的 6 项浏览器内容核对通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/same-origin-v030-`。

框架默认组合执行 `cargo test --locked --offline -p openrust-framework --test urls -j 2`，7 项通过。`cargo fmt --all --check` 与 `git diff --check` 通过。最终平台复验归 REL-V01。

### 请求正文读取超时

基于 `41d72f458` 及本批实现，`Kernel::handle_transport` 为正文读取设置惰性的空闲时限。根应用从 `SERVER_BODY_TIMEOUT` 读取秒数，默认 60，设为 0 关闭。方法覆盖与 CSRF 预读也以该时限限定整次读取。缓冲正文、multipart 解析、预读和本地签名上传保留 `BodyTimedOut`，异常管线渲染 408。处理器另有既有超时，先达到的时限生效。 [固定上游差异](https://github.com/laravel/rust-framework/commit/f5c6c9edf0805ebd09134b2e3dacf2d9d16ebab8)

WSL2 Linux x86_64 使用 Rust 1.95.0 执行 `cargo test --locked --offline -p openrust-framework --test request_body_timeout --test request_input --test csrf --test urls --test filesystem_local -j 2`，68 项通过。通过 HTTP 内核的内存正文流验证原始请求、multipart、方法覆盖、CSRF 与关闭超时。签名上传超时后读取原文件，核对已写入内容，并用真实 TCP 回归正常上传、413、会话和 CSRF。三语站点构建、两种部署路径的 12 项浏览器检查和 `cargo fmt --all --check` 通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/body-timeout-v030-`。

通过 `cargo test --locked --offline -p openrust --features webhook-client,webhook-server,content-moderation --test webhooks_app --no-run -j 2` 构建集成夹具。使用框架的 `full_url()` 修复公开控制器和手动接收夹具持久化回调绝对地址的回归。SQLite 上的 `tests/webhooks_receiver_acceptance.py` 通过 18 次真实 HTTP 与 6 个独立 Artisan Worker。另以包路由实际接收验证绝对 URL、原始查询编码和 200 响应。内容审核组合已有编译证据，完整回调专项继续核对。完整包路由脚本在进入路由阶段前停在模型批量清理的独立连接约束，日志为 `body-timeout-v030-webhook-routes.log`。保留该项供 LR-03 复核。最终平台复验归 REL-V01。

### 类型化链内批次路由

基于 OpenRust `16a7e0d13ee63ccc506bb438936c1fb0f4299282`，对照 `e95c5c27` 与 `706063e4`。在 `queue::chain(...).then(queue::batch(...))` 中，首批次、后续批次和运行时插入的类型化批次读取任务链显式连接和队列。批次按字段覆盖并在完成后按外层任务链继续派发。`QueueFake` 的 `batches()`、`Pushed::chain()`、`PushedBatch::jobs()` 和 `PushedBatch::chain()` 使用相同的继承规则。

WSL2 Linux x86_64、Rust 1.95.0 和框架默认 feature 使用 `cargo test --locked --offline -p openrust-framework --test typed_queue_job --no-run` 构建。SQLite 运行完整测试二进制，48 项通过，两个由父测试启动的进程夹具标记为忽略。Docker MySQL 8.4、PostgreSQL 18 分别联用 Redis 8 执行 `typed_chained_batches_inherit_routing_without_leaking_overrides`、`typed_queue_fake_records_batches_and_callback_snapshots` 和 `typed_chain_waits_for_chained_batches`，每库 3 项通过。`queue:work --once` 实际消费 Redis 继承队列、数据库覆盖队列及恢复后的 Redis 队列，并核对执行顺序和失败表。完整 SQLite 套件还覆盖批次失败、取消、运行时编辑和独立 Worker。三语内容检查 `node docs/tests/check_content.mjs` 与 `git diff --check` 通过，日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/queue-chain-routing-v030-`。最终组合和平台复验归 REL-V01。

实现提交 `8ad6540e2aa769bf2614f89dea2ed4da939c065c` 已通过 `git ls-remote origin refs/heads/master` 确认为远端 `master`。

### 工作流批量取消的筛选上限

基于 OpenRust `9527b7cbb4704483f3558ed7d54898cce9d52daa` 对照 `e50393ef`。`workflow:cancel` 对筛选结果按未结束状态查询，按运行 ID 降序合并、去重并应用全局 `--limit`。已有的状态筛选、确认和逐条取消契约沿用。实际 Artisan 在最新记录已经完成时仍取消最近的两条未结束记录，包含等待和运行状态，保留较旧的待运行记录，并拒绝显式筛选已完成状态。

WSL2 Linux x86_64 使用 Rust 1.95.0、框架默认 feature 及 `cargo test --locked --offline -p openrust-framework --test workflow_store --no-run` 构建。SQLite 运行完整测试二进制，18 项通过，1 个进程夹具由父测试启动。Docker MySQL 8.4 和 PostgreSQL 18 分别运行 `artisan_workflow_cancel_limits_unfinished_runs_across_statuses`，均通过。`node docs/tests/check_content.mjs` 三语检查及 `git diff --check` 通过，日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/workflow-cancel-limit-v030-`。最终组合和平台复验归 REL-V01。

实现提交 `d680905672979bcea5d46c7b601aeb0f354d9009` 已通过 `git ls-remote origin refs/heads/master` 确认为远端 `master`。

### 工作流取消后的在途步骤

基于 OpenRust `e0a870dbe829b7aec3dfc5ab06aac7a449bcd24b` 对照 `28df1f94`。续期发现租约消失时读取运行状态。已取消运行允许在途步骤结束，步骤边界停止推进，保持取消状态和日志。租约被接管时旧推进立即结束。实际 `queue:work --once` 执行两个并行步骤，其中一个在取消后运行超过续期周期。测试确认两个步骤均完成外部写入，从两个步骤返回后的代码和后续步骤均未运行，取消后的步骤日志为空。

WSL2 Linux x86_64 使用 Rust 1.95.0、框架默认 feature 与 `cargo test --locked --offline -p openrust-framework --test workflow_store --no-run`。SQLite 完整套件 19 项通过，1 个进程夹具由父测试启动。Docker MySQL 8.4 和 PostgreSQL 18 分别运行 `workflow_cancellation_lets_in_flight_steps_finish`，均通过。三语内容检查 `node docs/tests/check_content.mjs` 和 `git diff --check` 通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/workflow-active-cancellation-v030-`。最终组合和平台复验归 REL-V01。

实现提交 `1a5f42ce9349e0f514f28fdf94e891123abda056` 已通过 `git ls-remote origin refs/heads/master` 确认为远端 `master`。

### 工作流提前唤醒重新入队

基于 OpenRust `873c6fa839900eea0d220791e76e980736bd6a8e` 对照 `788f4ace` 的工作流路径。定时任务记录原定唤醒时间，并在租约冲突重试时携带该时间。提前领取原定唤醒任务时，Worker 以相同时间重新入队。立即任务继续使用现有运行 ID 载荷格式。测试使用真实 Artisan Worker，强制提前开放数据库中的延迟任务，确认工作流维持 `waiting`、仍有一条唤醒任务且原定唤醒时间不变。推进测试时钟后，Worker 消费重排任务并完成运行。

WSL2 Linux x86_64 使用 Rust 1.95.0 和框架默认 feature，执行 `cargo test --locked --offline -p openrust-framework --test workflow_store --no-run`。SQLite 完整套件 20 项通过，1 个进程夹具由父测试启动。Docker MySQL 8.4 和 PostgreSQL 18 各运行 `workflow_worker_reschedules_an_early_wakeup` 并通过。三语内容检查 `node docs/tests/check_content.mjs` 与 `git diff --check` 通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/workflow-early-wake-v030-`。Redis 和 SQS 的队列时钟路径继续验收，最终组合与平台复验归 REL-V01。

实现提交 `dd813ac74993bc3d581a8bf4548efd01e9a6dc81` 已通过 `git ls-remote origin refs/heads/master` 确认为远端 `master`。

### Redis 延迟取整

基于 OpenRust `63c83c2a9ebb3b65c0f01b663777ebaf7c34d23f` 对照 `788f4ace`。Redis 服务端时间继续作为领取和相对延迟的时钟。领取比较使用向下取整的毫秒时间。相对正延迟和预约期限向上取整到毫秒，绝对截止时间在发送前向上取整。入队、链式后继和释放共享规则。旧版 `origin/v0.x` 的 `vendor/openrust/framework/src/queue/redis.rs` 在 `6d1a8192` 使用 Redis `TIME` 并截断延迟，复用其服务端时钟思路。

扩展回归中发现 Worker 在运行时限处取消领取时，已写入 Redis 的任务有时仍处于预约状态。领取结果交给 Worker 之前，取消路径使用原预约凭据恢复任务和尝试次数。Artisan 退出会在应用关闭时限内等待该恢复。

WSL2 Linux x86_64 使用 Rust 1.95.0 和框架默认 feature 执行 `cargo test --locked --offline -p openrust-framework --test queues --no-run`，在 Docker Redis 8 上运行 `queues` 测试二进制的 `redis_` 筛选，3 项通过。真实 HTTP 和 Artisan 覆盖阻塞领取、释放与重试。回归读取 Redis 有序集合，核对绝对截止时间的 1 纳秒尾数向上取整，并验证首件和链后继在到期前不可领取。真实 Redis 执行 Lua 验证零延迟和 1 纳秒正延迟。三语内容检查和 `git diff --check` 通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/redis-deadline-v030-`。SQS 多段延迟和 REL-V01 最终组合继续验收。

实现提交 `cf1851d94472fb553b7213c73a9d725c8cf905e5` 已通过 `git ls-remote origin refs/heads/master` 核实。

### SQS 多段延迟

基于 OpenRust `f62b0db44deecea10d0da78b828401eab490f828` 对照 `788f4ace`。标准队列单次消息计时器最多 900 秒，较长延迟保存向上取整到秒的绝对时间。普通 Worker 和托管 Agent 路径在提前领取时先重新发送同一消息，再确认原消息。原定时间、消息组和缓存指针沿用同一份消息体。正的 FIFO 单消息延迟返回配置错误。`6d1a8192` 的旧版队列驱动未找到可复用的 SQS 多段延迟实现。

WSL2 Linux x86_64、Rust 1.95.0、框架默认 feature 执行 `cargo test --locked --offline -p openrust-framework --test cloud --test queues --no-run`。完整 `cloud` 套件 17 项通过。实际 SQS SDK HTTP 请求和 Artisan Worker 复验了 900 秒首段、61 秒余段、保持原消息体、到期后执行及 FIFO 拒绝。通过 Unix Socket Agent 复验提前领取后发送并确认原回执。ElasticMQ 1.6.15 上 `sqs_relative_retry_window_over_http` 通过，包括 HTTP 派发、Worker 重试和批次。验收夹具已补建 `retry-window-batch`。三语内容检查和 `git diff --check` 通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/sqs-deadline-v030-`。真实 AWS 与托管平台复验归 REL-V01。

实现提交 `132af99027121976c53d5f4e57a4f1ee55daf04e` 已通过 `git ls-remote origin refs/heads/master` 核实。

### MiniJinja 处理器索引

基于 OpenRust `dfa3c543831d6e3de372c96d589de2aa69a01b50` 对照 `c3aa9e73`。路由表装配时，按处理器类型登记完整路径和 `::` 边界上的后缀，同一处理器的多方法路由只在名称索引登记一次。模板命中唯一处理器直接生成 URL。歧义和相近路径按完整路径排序，仅列出对应名称的候选。旧版 `6d1a8192` 的 `vendor/openrust/framework/src/view.rs` 已使用 MiniJinja，未找到对应的处理器名称索引。

WSL2 Linux x86_64、Rust 1.95.0 执行 `cargo test --locked --offline -p openrust-framework --features minijinja --test handler_urls` 和 `cargo test --locked --offline -p openrust-framework --test handler_urls`，每组 4 项通过。真实 TCP 覆盖两种路由登记顺序、同路径多方法、完整路径、分段后缀、短名称、链接回访及四种失败诊断。Artisan 验证应用来源和类型化链接。关闭 feature 时普通 HTML 和 Blade 路径均经 HTTP 复验。三语内容检查与 `git diff --check` 通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/jinja-handler-index-v030-`。引擎公开配置与最终平台复验继续核对。

实现提交 `ddcca02df1ffa06a80c54521897c2f098e732f10` 已通过 `git ls-remote origin refs/heads/master` 核实。

### JSON 键预算

基于 OpenRust `7cb9dba0472cf5ba7d458ab185f97d8767240f4c` 对照 `ac8c82a4` 的请求输入部分。对象键、重复键及数组下标连同父路径累计计数，使用增量前缀长度。预算为有效 `LimitBody` 的十倍，超限返回 413。`LimitBody::none()` 关闭预算。普通输入、缓冲请求、类型化 JSON 和宽数值回退共用原始正文检查，较严的路由限额复核已缓存正文。旧版 `6d1a8192` 无对应键预算实现。

WSL2 Linux x86_64、Rust 1.95.0、框架默认 feature 执行 `cargo test --locked --offline -p openrust-framework --test request_route_limits --test request_input --no-run`，运行两个二进制共 56 项通过。真实 TCP 验证正文在字节限额内但键预算超限时返回 413，关闭限额后读取同一正文，以及普通输入成功。表单、上传和请求转换回归通过。补跑 `cargo test --locked --offline -p openrust-framework --test decimal_validation --test validation_json_projection`，另有 5 项精确小数和 JSON 投影测试通过。三语内容检查和 `git diff --check` 通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/json-key-budget-v030-`。验证错误体限制和路径遍历对齐继续核对。

实现提交 `6dd977e4607311c8fd69d433c630ad7ea1ba0502` 已通过 `git ls-remote origin refs/heads/master` 核实。

### 验证路径遍历

以 OpenRust `255470cb40ee9a0a2722a857007c64112575d40d` 为起点，对照 `ac8c82a4` 的验证遍历改动。通配规则展开、`for_each` 的数据展开及类型化上传投影逐层复用同一转义路径缓冲区，退出分支后恢复父路径。规则和展开结果共用 1,024 字节的路径上限，分隔符及转义字符均计入。

WSL2 Linux x86_64、Rust 1.95.0、框架默认 feature，在守卫下运行 `cargo test --locked --offline -p openrust-framework --test validation_paths --test validation_for_each --test validation_typed_uploads`，11 项通过。覆盖字面点号和星号、空子键的路径边界、缺失和 null 的区分、实际 TCP 的 `for_each` 与 SQLite 规则，以及实际 multipart 上传成功和失败路径。记录于 `target/tmp/rel-v01-wsl/lr02-route-stack/validation-path-buffer-v030.log`。三语验证文档同步。

实现提交 `fb35a2002d28d47ca30d87d139979dc3f48fc32f` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### 验证错误报告上限

基于 OpenRust `2a30a428e8a4368052e16bc23858b4b028938806` 对照 `ac8c82a4` 的错误收集。规则、请求解码和解码诊断合并使用 1,000 个失败字段和 256 KiB 的 UTF-8 字段键、消息阈值。达到或超过字节阈值的最后一条错误正常返回。已有后置排除语义的规则完成排除后再裁剪报告，保留原有判定。手动构造的 `InvalidInput` 和 `MessageBag` 可继续显式添加消息。旧版 `6d1a8192` 无对应的字段及错误字节预算。

WSL2 Linux x86_64、Rust 1.95.0、框架默认 feature，在守卫下运行 `cargo test --locked --offline -p openrust-framework --test request_input --test typed_nested_validation --test typed_request_validation`，61 项通过。真实 TCP 覆盖直接规则、`Valid`、`Request::parse`、长映射键的解码字节上限、超过阈值的首条多字节消息、后置排除和正常通过路径。验收日志为 `target/tmp/rel-v01-wsl/lr02-route-stack/validation-error-budget-v030-boundaries.log`。三语文档同步。

实现提交 `1eac573dcc1dad36ad19fdb455a4a03107764ea7` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### 声明式序列诊断

基于 OpenRust `c33a145b7ad3fc348b0a11028995c073b43b3215` 对照 `ab97e272`。声明式字段诊断使用 Serde 首次失败记录的序列下标，跳过此前已成功读取的元素。实际输入未截短，错误使用提交时的别名和原有下标。已有占位恢复仍按至多 256 次重读及输入粗略大小限制运行，通用重读中跳过已完成序列、区分诊断和恢复模式仍待对齐。

WSL2 Linux x86_64、Rust 1.95.0、框架默认 feature，在守卫下运行 `cargo test --locked --offline -p openrust-framework --test typed_request_validation --test typed_nested_validation`，16 项通过。真实 TCP 验收中，带别名的列表回报原有下标，可计数的自定义反序列化器验证前置元素未被诊断额外读取，合法列表原样返回。报告阈值、声明式嵌套请求、部分解码和预校验回归通过。日志为 `target/tmp/rel-v01-wsl/lr02-route-stack/validation-settled-sequences-v030.log`。三语文档同步。

实现提交 `3c83b7cd43577817ba154fae3bf6cdbc84dcd5f7` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### 类型化解码重读预算

基于 OpenRust `1e07066155d561b58a4a62ab2613c2236d70e99d` 对照 `ab97e272`。`Request::parse` 先探测声明字段，错误报告已满时结束重读。只报告错误的入口丢弃占位解码值，验证入口可用恢复值投影已解码的相邻字段。重读分别核算最多 256 个替换字段、包含首读的 512 次 Serde 调用，以及累计 32 MiB 的重读候选输入估算量。通用 Serde 重试保留完整序列，跳过已完成的序列项及自定义访问器回退仍待对齐。

WSL2 Linux x86_64、Rust 1.95.0、框架默认 feature，在守卫下执行 `cargo test --locked --offline -p openrust-framework --test typed_request_validation --test typed_nested_validation --test request_input`，62 项通过。真实 TCP 验收确认声明式报告满额时只读取一次已完成的元素，通用 `Request::json_as` 的案例计数为 512 次读，嵌套验证能使用已恢复相邻字段。日志为 `target/tmp/rel-v01-wsl/lr02-route-stack/validation-retry-work-v030.log`。三语文档同步。

实现提交 `57b11c1cf6d562172d7c92d673ce78c42a1c5996` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### Serde 序列跳读与回退

基于 OpenRust `a961f831a08a65f82872453de6365332ed032082` 对照 `ab97e272`。普通 JSON 的诊断重试可暂时省略已读取的序列前缀，候选错误下标恢复为提交时的下标。新增错误及恢复值由完整序列读取确认。出现不同错误路径时，该序列后续使用完整读取。密码跟踪、精确 JSON 数字和表单的重读使用完整输入，保持依赖原始路径的处理。

WSL2 Linux x86_64、Rust 1.95.0、框架默认 feature，在构建守卫下执行 `cargo test --locked --offline -p openrust-framework --test typed_request_validation --test typed_nested_validation --test request_input`，62 项通过。密集错误场景在 512 次总读取预算内返回 171 个错误，已读前缀仅解码 171 次。固定长度的自定义 Serde 访问器触发完整序列回退，原始下标和合法响应均获验证。三语文档同步。日志为 `target/tmp/rel-v01-wsl/lr02-route-stack/validation-serde-sequences-v030.log`。

实现提交 `ec7433a90334a88159ca6d774078baf73f4e7c75` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### 重复序列字段的占位文本

以 OpenRust `490d0d5610d10c2281f8e78be0dd3d3c6ed79ffd` 为基点。固定上游按 Serde 访问器的输出类型记住已接受的文本。OpenRust 的解码器以完整候选输入重读，按 Serde 标明的序列位置归一化字段路径。一次恢复内，同一序列字段优先尝试前一个元素完整解码时使用的文本，候选失败时继续尝试其他值。映射键和字段名参与匹配，诊断仍使用提交下标。旧 `origin/v0.x` 未找到对应恢复缓存。 [固定上游差异](https://github.com/laravel/rust-framework/commit/6e9fbe6530c6adac94f2f06605bfdece777a815f)

WSL2 Linux x86_64 与 Rust 1.95.0 在构建守卫下执行 `cargo test --locked --offline -p openrust-framework --test typed_request_validation --test typed_nested_validation --test request_input`，64 项通过。`Request::json_as` 通过真实 TCP 返回 250 个缺失 UUID 的原始字段路径，合法请求回传提交的 UUID。既有密集数字错误预算、固定序列回退、嵌套验证和请求输入回归通过。三语验证页在 `/` 和 `/docs/` 下通过六项浏览器检查。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/validation-placeholder-v030`。

实现提交 `c08999c98f7af3dc8969e02487596578b5cd5c72` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### JSON 转换路径和路由预算

基于 OpenRust `25657db10983f3e03a30d9de8956a6a0921d841b` 对照 `c2e5fa1b` 和 `ac8c82a4`。在既有共享路径缓冲区上直接写入数组下标，退出子节点时恢复父路径。去掉两个字符串转换中间件的固定路径预算，JSON 键预算由请求解析按有效的 `LimitBody` 检查。固定预算原先会在路由提高或关闭预算后拒绝输入。

WSL2 Linux x86_64、Rust 1.95.0、框架默认 feature，构建守卫下运行 `cargo test --locked --offline -p openrust-framework --test request_route_limits --test request_input`，56 项通过。真实 TCP 验证长父键下的 2,200 个数组元素在提高或关闭路由限额后仍成功去除空白及转换空字符串，默认预算超限仍返回 413。点路径例外、表单、上传和原始正文回归通过。三语文档同步。日志为 `target/tmp/rel-v01-wsl/lr02-route-stack/normalization-key-budget-v030.log`。

实现提交 `ace3f1893753a2bad6a89e76ff9d185c522ed874` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### multipart 流式边界

基于 OpenRust `19ec3c88a20b3448d95e9ee4cc76d899f38db4a6` 对照 `3d7640d1`。框架的完整 multipart 解析和方法覆盖、CSRF 预读共用锁定的 `multer 4.0.0-rc.1`。适配新版流错误包装，继续将正文时限映射到 408、限额映射到 413。锁文件保留 AI 网关单独使用的 `multer 3.1.0`。

WSL2 Linux x86_64、Rust 1.95.0、框架默认 feature，构建守卫下执行 `cargo test --locked --offline -p openrust-framework --test request_route_limits --test request_input --test request_body_timeout --test csrf`，61 项通过。真实 TCP 验证分块跨 multipart 边界的文件上传及 `_method` 预读。既有 CSRF、408、413、上传输入与临时文件回归均通过。本批以正确读取为验收依据。三语文档同步。日志为 `target/tmp/rel-v01-wsl/lr02-route-stack/multipart-stream-v030-boundaries.log`。

实现提交 `ca0040313deea85fd4ff77a3a5e8dc13ba4831a2` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### 小数秒格式验证

基于 OpenRust `855ae92187eb50260be90937042f726ca5513993` 对照 `fbd863b0`。原生 `Rule::date_format` 和 DTO 的 strftime `date_format` 使用 Jiff 解析及格式重建。变量精度的 `%f` 与 `%.f` 接受小数秒尾零，固定精度要求精确位数，转义的 `%%f` 保持字面量。

WSL2 Linux x86_64、Rust 1.95.0，构建守卫下运行 `cargo test --locked --offline -p openrust-framework --test typed_temporal_rules --test validation_scalars`，27 项通过。真实 TCP 验证尾零、全零及省略小数秒的成功路径，裸小数点和十位精度返回 422。独立验证器覆盖无小数点指令、固定精度、转义及 PHP 格式回归。三语文档同步。日志为 `target/tmp/rel-v01-wsl/lr02-route-stack/date-format-fraction-v030.log`。

实现提交 `fb3d2a8459c99b344a9fd9136cfb4552d543cb9c` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### 验证 DTO 与数据库 JSON 派生

基于 OpenRust `58eed15cafc435409a46b3d22c28ef6974135024` 对照 `9afec691`。同时具备声明式子字段与数据库 JSON 派生的类型，在 HTTP 验证中优先采用子字段投影。数据库绑定和读取使用 Serde 表示。仅派生数据库 JSON 的字段继续采用整体 JSON 投影。旧版 `origin/v0.x` 无对应 DTO 派生组合。

WSL2 Linux x86_64、Rust 1.95.0，在构建守卫下执行 `cargo test --locked --offline -p openrust-framework --test validation_json_projection --test database_neutral_json --test typed_nested_validation`。真实 TCP 消费者验证仅用于请求的嵌套字段失败时返回 422，合法请求写入并从 SQLite 读回 Serde 表示。另用隔离的本机 Docker MySQL、PostgreSQL 数据库重跑 JSON 绑定回归和独立 PostgreSQL Artisan，合计 16 项通过。Artisan 输出断言适配测试运行器在同一行输出用例名前缀。三语文档同步。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/validated-db-json-v030`。

实现提交 `870c5c59e2f99957b2f3f9c53c8eba6b10028a4d` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### 重复键下的精确 JSON 数值

基于 OpenRust `1b1c5db4dae4a2c5a62d2feeda7c6a1b99e7a563` 对照 `20df5f7f`。当前框架及旧版 `origin/v0.x` 的 Serde JSON 依赖均启用 `raw_value`。宽数字回退先记录原始数字，再按对象键的最后一次出现判定哪些值进入类型化输入。后一次出现的值覆盖同名键及其旧子树。用于解析的宽数字占位字符串仍保留原始数字文本。

WSL2 Linux x86_64、Rust 1.95.0，构建守卫下运行 `cargo test --locked --offline -p openrust-framework --test decimal_validation --test request_route_limits`，14 项通过。真实 TCP 覆盖 `Valid<T>`、借用和按值请求的 `Request::parse`，验证覆盖的宽数字及子树可读取，仍保留的非 Decimal 宽数字返回 400。精确数值、请求修改和路由键预算回归通过。三语文档已更新。日志为 `target/tmp/rel-v01-wsl/lr02-route-stack/decimal-shadowed-keys-v030.log`。

实现提交 `e58f54e776f811b5b1ab9a9bda584bdf4014effa` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### 原始 JSON 数字输入

基于 OpenRust `e82e1d55143a40ac47aee581a15f23092739eb6d` 对照 `20df5f7f`。公开 `validation::InputNumber` 复用现有类型化和缓冲 JSON 解码。小数尾零、指数写法和宽整数保留为原始数字，支持范围内的整数及有限浮点转换，Serde JSON 写出数字原文。现有 `Request::input` 仍返回 Serde JSON 值，上游完整输入树单独核对。

WSL2 Linux x86_64、Rust 1.95.0，构建守卫下运行 `cargo test --locked --offline -p openrust-framework --test decimal_validation --test request_route_limits`，14 项通过。真实 TCP 验证 `Json<InputNumber>` 和缓冲 `Request::json` 可读取尾零、负整数、`u64::MAX` 和 `1e400`，并拒绝 JSON 字符串。精确 Decimal 与路由键预算回归通过。三语文档同步。日志为 `target/tmp/rel-v01-wsl/lr02-route-stack/raw-input-number-v030-final.log`。

实现提交 `51a8dbac325c094a36594919868b6e4873a6267a` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### 类型化数据库 JSON 数值

基于 OpenRust `63656e37268a06560ea61772800111aea8d4342e` 对照 `20df5f7f`。类型化 `query!` 的 `database::Json<T>` 与 JSON 派生使用已验证的 JSON 原文绑定参数，读回时按目标类型解码数据库返回的 JSON。投影到 `serde_json::Value` 时仍遵循 Serde 的数值范围，数据库原生 JSON 列也有各自的数值表示。原生 PostgreSQL 的位置参数保留原始编码错误。完整请求输入树和视图消费者继续核对。

WSL2 Linux x86_64、Rust 1.95.0，构建守卫下运行 `cargo test --locked --offline -p openrust-framework --test database_neutral_json --test validation_json_projection`。实际 HTTP 投影测试通过。随后用 `REQUIRE_MYSQL=1` 和 `REQUIRE_POSTGRES=1` 对隔离 Docker 数据库重跑 4 项，全部通过。SQLite TEXT 和 PostgreSQL 18 JSONB 写读保留 `9007199254740993.2500`，MySQL 8.4 JSON 写读保留 `18446744073709551615`。独立 PostgreSQL Artisan 使用无名预备语句路径，验证 JSON 数值读写、SQL NULL 和序列化失败后事务仍可查询。三语内容检查和 `git diff --check` 通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/raw-database-json-v030`。

实现提交 `8bd1e704a6d597eacaf5afb23f588df7a4861d2b` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### MiniJinja 视图数据数值

基于 OpenRust `c0a0e41fe344a6afb57e5b890049cd1e52c34a36` 对照 `20df5f7f` 的视图变更。OpenRust 的 Serde JSON 已启用 `raw_value`，渲染器将视图数据的 JSON 投影直接传给 MiniJinja，框架已有该数值传递行为。固定公开的模板数值运算和处理器路由调用，补齐三语说明和消费者回归。

WSL2 Linux x86_64、Rust 1.95.0，构建守卫下各运行一次 `cargo test --locked --offline -p openrust-framework --test handler_urls`，其中一轮使用 `--features minijinja`。两轮各 4 项通过。实际 TCP 请求读取负整数、参与运算的小数和 `u64::MAX`，确认最大无符号整数在模板里仍属于数字，且进入处理器路由时保留全部十进制数位。关闭 feature 时返回 HTML 原文。现有 Artisan URL 和实际路由跳转回归通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/jinja-json-number-v030`。

验收提交 `535e78b384230089703c3efa785e337a671559fd` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### 请求输入树的 JSON 数值

基于 OpenRust `8d38395720702d3ec61e73729a47d78508c338ab` 对照 `20df5f7f`。旧版 `origin/v0.x` 未发现可复用的精确请求数字树。OpenRust 通过已公开的 `RequestValue` 保留有序键与上传文件，在 `Request::all`、`only` 和 `field` 的 JSON 正文字段返回 `RequestValue::Number(InputNumber)`。底层复用类型化 JSON 解码的原始数字追踪，依据最后出现的重复键及显式更新路径恢复字面量。添加枚举分支会影响下游穷尽匹配，三语升级指南给出迁移方式。常规 `Request::input` 仍提供 Serde JSON 投影，自定义验证规则的完整输入树继续核对。

WSL2 Linux x86_64、Rust 1.95.0，构建守卫下运行 `cargo test --locked --offline -p openrust-framework --test request_input --test decimal_validation --test validated_input_tutorial`，53 项通过。实际 TCP 请求验证嵌套数组、重复键覆盖、超范围 `1e400`、带引号数字、查询文本、显式字段更新与序列化回写。上传合并、请求限额、类型化 Decimal 与验证输入教程用例通过。三语请求页、升级指南的内容检查及 `git diff --check` 通过。日志为 `target/tmp/rel-v01-wsl/lr02-route-stack/exact-request-tree-v030.log`。

实现提交 `67ae3ce81e8b0c82dc858d79324bacb672ebcd0a` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### 自定义规则的精确数字

基于 OpenRust `60ea433d970a77d78e8a0c883c182994697bb6dc` 对照 `20df5f7f`。旧版字段规则仅借用 Serde JSON 值。当前规则保留借用输入的公开形状，在 `Field::value`、`RuleInput` 与提交快照中恢复数字拼写，并通过 `InputValue::as_exact_number` 读取。字段别名及子验证作用域重定位数值路径，替换或排除字段同步清理其当前数字记录。普通 Serde JSON 访问器继续提供其投影。三语升级指南记录穷尽匹配的新分支。

WSL2 Linux x86_64、Rust 1.95.0，构建守卫下运行 `cargo test --locked --offline -p openrust-framework --test native_custom_validation --test validation_aware_tutorial --test decimal_validation`，12 项通过。实际 HTTP 验证类型化规则读取带字面点的别名、小数尾零、嵌套指数，以及普通规则对 `1e400` 和带引号值的区分。提交快照、上传句柄保留、动态规则及 Decimal 回归通过。三语内容检查和 `git diff --check` 通过。日志为 `target/tmp/rel-v01-wsl/lr02-route-stack/exact-rule-input-v030.log`。

实现提交 `60d3e3bcc4a07393344f8f0470a166eeabaf62b8` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### 声明式 DTO 的精确数字

基于 OpenRust `47b9e500490824359713c50a7e7dae0d76df884f` 对照 `20df5f7f` 的原始 JSON 数字与类型化输入。旧版 `origin/v0.x` 未找到对应声明。DTO 派生通过实际字段声明、别名和容器查找 `InputNumber`，解码及错误诊断仅为该类型恢复原始数字字面量。混合请求中的 Decimal 继续使用自身的精确投影。类型化验证随后将 `InputNumber` 的 JSON 投影交给规则，并沿用已有输入来源记录。

WSL2 Linux x86_64 和 Rust 1.95.0 下，通过构建守卫运行 `cargo test --locked --offline -p openrust-framework --test decimal_validation --test typed_nested_validation --test typed_query`，17 项通过。真实 HTTP 覆盖 `Request::parse`、`Valid<T>`、嵌套数组和映射、Serde 字面点别名、`1e400` 与 Decimal 共存、自定义规则读取原文，以及字符串和另一错误字段同时返回 422。三语内容检查及 `git diff --check` 通过。日志为 `target/tmp/rel-v01-wsl/lr02-route-stack/declared-input-number-v030.log`。

实现提交 `7614625784027934bdde667968532aa51c44ba78` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### 自定义 Serde 解码的精确数字

基于 OpenRust `cdb932d8de95fb8c4c829ab3db49f34dcda1d8d7` 补齐 `20df5f7f` 数字契约在本地 DTO 自定义解码入口的覆盖。旧版 `origin/v0.x` 未找到对应的类型化字段诊断。派生生成的自定义字段诊断按实际提交路径复用原始数字记录。预验证和相邻字段失败后的重读可将数字原文交给同一个 Serde 解码器。表单与普通 JSON 投影的既有解码测试一同复验。

WSL2 Linux x86_64、Rust 1.95.0，构建守卫下执行 `cargo test --locked --offline -p openrust-framework --test decimal_validation --test typed_nested_validation --test typed_query`，17 项通过。真实 HTTP 验证 `deserialize_with` 的完整请求和 Precognition 都接受带尾零的 `12.000` 及指数 `1e400`，拒绝不符合规则的指数拼写，按带点别名返回 422。相邻字段失败时合法数字不产生额外错误。三语内容检查和 `git diff --check` 通过。日志为 `target/tmp/rel-v01-wsl/lr02-route-stack/custom-serde-number-v030.log`。

实现提交 `83b3b566e0fd95f342e1afcdb754a4be3f871b2a` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### 路径和片段的百分号编码

基于 OpenRust `31fc3ea0e3c7be5ccb0df86691baae64c99ff9af` 对照 `414adcfd` 和 `c495292f`。旧版 `origin/v0.x` 只有 URI 片段构造入口。请求匹配复用路由目标路径的编码规则，保留通配符和已有转义。两种重定向入口共用片段编码，保留路径、查询和已有转义，沿用对原始控制字符的拒绝。CORS 和 CSRF 的现有规则从解码后的应用路径匹配可读模式。

WSL2 Linux x86_64 和 Rust 1.95.0 下，构建守卫执行 `cargo test --locked --offline -p openrust-framework --test request_input --test urls --test middleware_lifecycle --test csrf`，63 项通过。实际 TCP 请求覆盖非 ASCII 路径、空格、编码后的斜杠、CORS 预检和配置的 CSRF 排除路径，以及重定向响应头与 HTML 链接的片段编码、已有转义和非法片段。三语内容检查及 `git diff --check` 通过。日志为 `target/tmp/rel-v01-wsl/lr02-route-stack/url-percent-encoding-v030-final.log`。

实现提交 `90950ace0bf148fe17746f0e211ad35caf20cf8a` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### HTTP 接收连接的 TCP_NODELAY

基于 OpenRust `ef13c05d6a7654a4faca26ff5bcfdd52e7cfa7c7` 对照 `7e396036`。旧版 `origin/v0.x` 未发现对应服务端设置。普通运行、开发服务和维护预渲染共用接收循环，在将套接字交给 Hyper 前启用 `TCP_NODELAY`。与上游一致，设置失败时继续处理已接收的连接。部署中的外部 TLS 由反向代理或负载均衡器终止。

WSL2 Linux x86_64 和 Rust 1.95.0 下，构建守卫执行 `cargo test --locked --offline -p openrust-framework --test middleware_lifecycle --test maintenance_prerender`，7 项通过。以 `strace -f -qq -yy -e trace=accept,accept4,setsockopt` 重跑正常服务关停及两个维护启动用例，按连接地址核对正常服务的 1 个连接和维护套件的 35 个连接均成功执行 `setsockopt(TCP_NODELAY, 1)`。三语站点构建和根路径及 `/docs/` 上的 6 项浏览器检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/tcp-nodelay-v030`。

实现提交 `a6e80d41f1f3ff07d99462bacd53dd12f8b49ca8` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### 请求正文分块缓冲

基于 OpenRust `41f722d7076aed7789ae3bbc32276f0bbe5e0cf1` 对照 `16374f69`。旧版 `origin/v0.x` 未发现可复用的请求分块缓冲实现。普通正文、multipart 正文与文件内容统一逐块复制。multipart 预读复制检查范围内的字节，读到上限横跨单帧时，将该帧余下的字节交给正式解析。

WSL2 Linux x86_64、Rust 1.95.0，构建守卫执行 `cargo test --locked --offline -p openrust-framework --test request_body_timeout --test request_input --test csrf`，53 项通过。用 HTTP 内核验证单个一字节帧在正文缓存存活时已释放其底层缓冲区。multipart 用例逐字节提交每帧占用 8 KiB 的正文，验证预读后碰到的缓冲区峰值低于 128 个，且方法覆盖、文件内容及原始正文重放正确。另用跨越 64 KiB 预读上限的单一帧验证末尾内容完整。真实 TCP 请求解析、超时和 CSRF 回归通过。三语站点构建和根路径及 `/docs/` 上的 6 项浏览器检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/body-chunk-buffer-v030`。

实现提交 `35087fe555a911fd6018d662049ea0c0b4589af2` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### 数据库连接遭拒时的快速失败

基于 OpenRust `39b7b1560c5f819b8036fe5c8e22237db71fcb8d` 对照 `b57ebe43`。旧版 `origin/v0.x` 未发现可复用的空池探测。PostgreSQL 和 MySQL 的 SQLx 池在开始取连接时为空，且连接超过 3 秒仍在进行时，直接向配置端点发起一次探测。仅在驱动明确返回连接被拒绝时提前结束，保留底层错误类型并在公开错误中显示连接地址。池已有连接时沿用获取超时配置。原生 PostgreSQL 和 SQL Server 的连接建立路径从源码确认未经过 SQLx 池的重试。

WSL2 Linux x86_64 和 Rust 1.95.0 下，构建守卫以 `cargo test --locked --offline -p openrust-framework --test database_sql refused_database_connections_report_the_endpoint_before_pool_timeout -- --exact` 验证绑定但未监听的 TCP 端点。PostgreSQL 统一查询以及 PostgreSQL、MySQL 类型化取连接均在约 3 秒返回，保留 `ConnectionRefused`，错误文本包含地址且不包含测试密码。Docker PostgreSQL 18 和 MySQL 8.4 的单连接池取出连接后，统一查询等待超过 3.5 秒，归还连接后查询成功。SQLite 与 PostgreSQL 的真实 HTTP、Artisan 回归通过。三语文档内容与根路径及 `/docs/` 的 6 项浏览器检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/database-refused-v030`。

实现提交 `ab6fe6d41e6cc5aec99433969f4f8b7cff962769` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### 声明式模型更新失败后的实例状态

基于 OpenRust `250fb255240ea95e5fe38d46ab65316b14c6ffcc` 对照 `a1b542bf`。旧版 `origin/v0.x` 未发现可复用的声明式更新构建器。模型的类型化实例构建器和 `update!` 在候选实例中应用赋值、钩子和算术变更。写入前的错误保留实例字段、原始快照与既有本地编辑。非事务更新确认写入后会保留已写入的实例值，即使监听器返回错误。算术更新由原有事务管理，事务回滚时保留更新前的实例。三语开发指南及生成方法说明已更新。

WSL2 Linux x86_64、Rust 1.95.0。构建守卫执行 `cargo test --locked --offline -p openrust-framework --test database_typed_eager --no-run`，用 `--exact declared_model_update_failures_through_http` 通过实际 TCP HTTP 路由复验 SQLite、Docker MySQL 8.4 和 Docker PostgreSQL 18。覆盖钩子拒绝、算术回滚、数据库唯一约束失败后用同一实例重试，以及监听器报错后的数据库与内存状态。三语站点构建和根路径、`/docs/` 的 6 项浏览器检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/model-update-v030`。

完整 `database_typed_eager` 曾运行 10 项，5 项通过，5 项在关系游标分页相关的后续路径失败。三库和 Artisan 报 `invalid pagination cursor or cursor column`，HTTP 的 `/api/declared-filter-defaults` 返回 500。关系分页及完整类型化 Eloquent 回归已在下一批修复并通过。[多对多关系游标分页](#多对多关系游标分页)。

实现提交 `6cc849a2d4e9197f90e8ae1de2a7faf07ef5186c` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### 多对多关系游标分页

基于 OpenRust `ea69447b5111a7937cb11aeaa6870406d5394868`。固定上游的链式分页游标使用排序名称。OpenRust 的 `cursor_paginate` 按限定排序列生成游标，`cursor_paginate_with` 也可接收同一关系生成的游标。显式分页先按自身原有键校验，再按链式分页的排序名称校验。识别出后一种格式时，后续页保留原有键名和数据库类型信息。三语关系文档补充了正向和反向翻页用法。 [固定上游游标源码](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/pagination/cursor.rs)

WSL2 Linux x86_64、Rust 1.95.0，构建守卫执行 `cargo test --locked --offline -p openrust-framework --test database_typed_eager --test pagination --no-run`，随后使用 SQLite、Docker MySQL 8.4、Docker PostgreSQL 18 运行两个测试程序。类型化 Eloquent 11 项、分页 15 项全部通过，包含 Pivot 排序的正向和反向翻页、真实 HTTP 和 PostgreSQL Artisan。同步调整了两个沿用旧契约的实例断言，分别验证唯一约束失败和算术回滚后内存与存储值一致。三语站点构建和根路径、`/docs/` 的 6 项浏览器检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/pivot-cursor-v030`。

实现提交 `a4adb5791e619e3f3ae56ebbcb69eea02fddce3b` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### SQLite 重建含 SQL 注释的表

基于 OpenRust `680f9821ae4547805a85f9c2d0820768902258db` 对照 `b012bad0`。历史 `origin/v0.x` 的重建器从原始建表 SQL 切分定义。本批复用现有目录解析器，按首尾有效标记提取列和约束定义，支持紧邻词元的行注释和块注释。列定义末尾的行注释不会吞掉重建时生成的逗号或后续列，定义内部的 SQL 仍按原文截取。

WSL2 Linux x86_64、Rust 1.95.0。构建守卫执行 `cargo test --locked --offline -p openrust-framework --test database_schema sqlite`，27 项通过。新增用例通过实际 SQLite Schema Builder 改列并添加带默认值的列，验证原数据、主键约束和列属性。现有用例覆盖重建取消、外键、生成列、约束及自增序列。三语站点构建和根路径、`/docs/` 的 6 项浏览器检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/sqlite-catalog-comments-v030`。

实现提交 `6e00024749ac6d8a65fc3dc7e6fde11c8d6af50d` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### 限制行范围的查询拒绝 truncate

基于 OpenRust `2d88e0c28ebfd9f4a6268a6d6dbcddbe1660c389` 对照 `9c7cb180`。旧版 `origin/v0.x` 未发现对应的查询构建器校验。公开 `truncate` 在发出清表语句前拒绝筛选、联结、分组、`having`、排序和分页。OpenRust 的分组限制和联合也会触发同一检查。错误提示用 `delete` 删除匹配行。

WSL2 Linux x86_64、Rust 1.95.0，构建守卫执行 `cargo test --locked --offline -p openrust-framework --test database_query_writes --no-run`，随后用 SQLite、Docker MySQL 8.4 和 Docker PostgreSQL 18 执行 4 项定向测试，全部通过。限定查询未执行 SQL 且保留两条原记录。整表清空、主键序列重置、SQLite 与 PostgreSQL 事务回滚及 PostgreSQL 级联实测通过。SQL Server 运行时不在本批覆盖范围内。三语站点构建及两个部署路径共 6 项浏览器检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/query-truncate-v030`。

实现提交 `7125f89980331f93595eafe114d1f7d8d7490a65` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### Decimal 的十进制文本与零值小数位

基于 OpenRust `59a5aa4f7437b110a98eb13bdfbce2743ca226e5` 对照 `caee03f5` 和 `ba5196da`，`22588738` 为后者的合并提交。旧版 `origin/v0.x` 的 Decimal 为验证内部类型。公开 Decimal 在解析位数上限内输出普通十进制文本并保留零的小数位。JSON 序列化沿用其文本表示。SQLite 模板绑定使用同一表示，PostgreSQL 的 SQLx 与原生路径共用 NUMERIC 二进制解码，SQLx 文本结果也保留小数位。

WSL2 Linux x86_64、Rust 1.95.0，构建守卫执行 `cargo test --locked --offline -p openrust-framework --test decimal_validation --test database_query_template --no-run`。数据库模板 8 项和小数验证 5 项均通过。通过 SQLite TEXT、Docker MySQL 8.4 和 Docker PostgreSQL 18 验证零、小数与尾随零在绑定、读回和 JSON 中的表示。PostgreSQL 覆盖 SQLx 缓存、模拟预处理和无缓存原生连接。真实 TCP HTTP 覆盖 JSON 中带尾随零的零和指数输入。三语站点构建、内容检查和两个部署路径的 6 项浏览器检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/decimal-scale-v030`。

实现提交 `b8ca528194d5c9513852decb6135921ce1ac44b4` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### PostgreSQL 类型化参数与语句缓存

基于 OpenRust `a907f66c0b76e13ea6d96d035d6129edf21f5da8` 核对 `4e628c2e` 的参数类型。既有 SQLx 执行路径按 SQL 和参数签名区分语句，原生路径向 PostgreSQL 提供明确参数类型。历史 `origin/v0.x` 无对应的类型化模板实现。新增消费者回归覆盖 `Option<i16>`、`Option<i32>`、`Option<i64>`、`Option<bool>` 和 `Option<Decimal>`，包含未提供类型上下文的 `IS NULL`。

WSL2 Linux x86_64、Rust 1.95.0。构建守卫执行 `cargo test --locked --offline -p openrust-framework --test database_query_template --no-run`，SQLite、Docker MySQL 8.4 和 PostgreSQL 18 的同一测试程序 9 项通过。PostgreSQL 在默认 SQLx 缓存与零容量原生连接的事务内外验证 `pg_typeof`。直接检查 `pg_prepared_statements`，相同类型的 `Some` 与 `None` 共用一个计划。同一 SQL 文本分别绑定 `i32` 和 `i64` 后，各有一个缓存条目。三语文档已补充类型化 NULL 与缓存复用说明。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/postgres-parameter-v030`。

固定测试事务的失效计划见[独立验收](#postgresql-固定测试事务的失效计划)。MariaDB 空向量及多义绑定见[PostgreSQL 多义绑定和 MariaDB 空向量](#postgresql-多义绑定和-mariadb-空向量)。

验收提交 `69464bd7fd42bd5730b1ddb6f57592ea0ab38891` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。三语站点构建与根路径和 `/docs/` 的 6 项浏览器检查通过。

### PostgreSQL 固定测试事务的失效计划

基于 OpenRust `4f508abee27f1790665579f645c39d7069f5ef0d` 核对 `4e628c2e`。固定 PostgreSQL 测试连接允许以预备语句执行 `ALTER TABLE`。框架用语句保存点隔离该连接上的查询错误。遇到失效计划时，在回滚保存点后清理该连接的语句缓存，向调用者保留原始 SQLSTATE。遇到取消或无法完成恢复时，固定连接退出使用，避免继续执行处于未知状态的事务。

WSL2 Linux x86_64、Rust 1.95.0、Docker PostgreSQL 18。构建守卫执行 `cargo test --locked --offline -p openrust-framework --test testing_postgres_slots --test database_query_template --no-run`。固定测试库 6 项、含 SQLite 和 Docker MySQL 8.4 的数据库模板 9 项通过。固定连接通过 `refresh_database()` 实际测试，覆盖类型化普通查询、普通查询游标和类型化游标在 `ALTER TABLE` 后保留 `0A000`，下一次查询读取新增列。三语站点构建、内容检查和两个部署路径的 6 项浏览器检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/postgres-stale-test-v030`。

实现提交 `da93dc6fa7abafb3985ac919e3c92d14ed94ca0a` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### 原生驱动与 PostgreSQL 预备语句查找 {#postgres-statement-lookup}

2026-12-28 核对固定 #549 的驱动编译边界和 #960 的缓存查找。OpenRust 把池、物理连接和事务的驱动选择放在框架共享层，公开队列通过 `Queue` 和 `QueueFuture` 进入已注册的驱动。Windows 的原生默认依赖及三库查询、游标、事务已有实际消费者记录。上游构建耗时和制品大小使用各自的测试环境。 [Windows 原生连接账本](rel-v01-msrv.md) · [本项目队列证据](06-04/lr-04-queue-dispatch.md)

本项目 PostgreSQL 参数值已通过 `Parameter<'_>` 借用传给驱动。旧缓存每次查找都会重建 SQL 和类型键。当前查找借用原始 SQL，最多 16 个 OID 使用栈空间，命中后沿用缓存原键。参数更多时使用已有的动态类型列表。容量、LRU 提升、失效重准备及事务内错误传播由既有执行路径处理。

Windows x64、Rust 1.99.0 经 `artisan-db-sqlsrv` 在隔离 PostgreSQL 18.7 实际通过 `database_query_template` 的 9 项适用消费者。`pg_prepared_statements` 确认 16 和 17 个参数各自复用同名语句，其他用例核对参数类型区分、LRU 淘汰、外部 DDL、服务端解除分配、事务、数组及 SQL 类型。框架库、`database_query_template` 与 `middleware_lifecycle` 的严格 Clippy、范围格式及差异检查通过。日志为 `target/tmp/fixed-delta-close/framework-fixed-literals.log`。

### PostgreSQL 迁移后的缓存查询

以 OpenRust `b3755684c6f0fd5c43a22449251dfced190ba1bc` 核对 `e8d4bb19`，SQLx 0.9.1 发布源码对应 `30f4eae0793ecaafbf6808623c84ff57e8001222`。本项目在固定 SQLx 0.9.0 上回移结果列结构变化的恢复行为。空闲连接在 Bind 阶段收到 `RevalidateCachedQuery` 的 `0A000` 时，重新描述并替换这一条缓存语句，复用绑定值重试一次。事务中的调用继续收到原始错误。 [上游发布差异](https://github.com/laravel/rust-framework/commit/e8d4bb19f2340a00d499ca5d8c3a4057b1a238f8) · [SQLx 源码](https://github.com/transact-rs/sqlx/blob/30f4eae0793ecaafbf6808623c84ff57e8001222/sqlx-postgres/src/connection/executor.rs)

WSL2 Linux x86_64、Rust 1.95.0，在构建守卫中执行 `cargo test --locked --offline -p openrust-framework --test database_query_template --test database_neutral_identifiers --test testing_postgres_slots`。Docker PostgreSQL 18 对照查询确认预备语句在新增列后返回 `0A000`。实际连接池使用另一连接执行 DDL，原连接的首次 `select_one` 与后续 `select` 均能读取新增列。固定测试事务的普通查询和游标保留 `0A000`，后续查询恢复。三套测试零失败，包含 SQLite、Docker MySQL 和 PostgreSQL Artisan，pgvector、MariaDB 向量和 PgBouncer 使用前序专项验收记录。三语站点构建和两种部署路径的 6 项浏览器检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/postgres-rolling-plan-v030`。

实现提交 `81d6be9ae00fcff29a0c698946ce14afbdf473e1` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### PostgreSQL 预备语句释放后的恢复

以 `e6aba244624463bf5ddcb71b20b1b4ba6d2b4343` 为基准，补齐 PostgreSQL 的 `26000` 恢复路径。SQLx 缓存命中且连接空闲时，Bind 首条回复中的 `FetchPreparedStatement` 错误会触发一次重新预备。驱动替换这一条缓存记录，原语句已由服务端释放。现有 `0A000` 结果结构变化恢复继续通过回归。 [固定上游驱动](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/driver/postgres.rs)

WSL2 Linux x86_64、Rust 1.95.0。构建守卫执行 `cargo test --locked --offline -p openrust-framework --test database_query_template --test database_neutral_identifiers --test testing_postgres_slots`。Docker PostgreSQL 18 上，`DEALLOCATE ALL` 后首次查询在原后端成功。事务内向调用方返回 `26000`，显式回滚后恢复查询。SQLite、Docker MySQL 和 PostgreSQL Artisan 回归通过，三语站点构建和两个部署路径的 6 项浏览器检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/postgres-deallocated-v030`。

实现提交 `8990cd625944a83ef44b4fad52c8228ef52f409f` 已推送到 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### PostgreSQL 多义绑定和 MariaDB 空向量

以 `7ac3d4a4b16d5ec20c00009c77282f8df6da9991` 为基准核对 `4e628c2e` 的参数推断和 MariaDB 缓存差异。历史 `origin/v0.x` 没有同类查询模板实现。SQLx 的文本、ULID、JSON 和向量参数由 SQL 上下文推断。原生 PostgreSQL 连线的 JSON 改用推断类型，向量结果共用已有的二进制解码。MariaDB 当前用相同语句和参数类型绑定具体向量和 NULL，服务端统计确认复用缓存。

WSL2 Linux x86_64、Rust 1.95.0，`cargo test --locked --offline -p openrust-framework --test database_query_template --test database_neutral_identifiers --no-run` 构建后执行两个测试程序，共 15 项通过。Docker PostgreSQL 18 与 pgvector 0.8.2 覆盖缓存和无缓存原生连接的枚举、citext、CHAR、JSON、JSONB 和向量实际读写，另跑 PostgreSQL Artisan、SQLite 与 Docker MySQL 回归。MariaDB 11.8.10 读取具体向量与 NULL，并实测 `Com_stmt_prepare` 不增加。三语内容和 6 项浏览器检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/polymorphic-db-v030`。SQLx 字符串推断到需要二进制编码的扩展类型仍待逐项核对，包括原始字符串的 inet 和 UUID 语境。

实现提交 `83f40dd0c624552011dd105eb0ec68279d2e57cf` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### PostgreSQL UUID 和 INET 字符串绑定

以 `abd28d98455b46ff3b0e82168aa70e4eaf7e9e3b` 为修改基准。在 Docker PostgreSQL 18 通过 `query!` 复现原始字符串写入 UUID 列时的 `22P03`。普通 SQLx 连接根据预备语句返回的参数类型选择 UUID 或 INET 编码，继续按参数类型签名复用缓存。实际消费者覆盖 `Connection::query`、`query!` 和事务游标，核对带前缀的 IPv4／IPv6、裸 IPv4、UUID 比较、NULL 和无效网络前缀。无缓存原生连接通过同一套场景。

WSL2 Linux x86_64 使用 Rust 1.95.0，执行 `cargo test --locked --offline -p openrust-framework --test database_neutral_identifiers --test database_query_template --no-run`，再使用 `tests/build_guard.py` 运行两个测试程序，16 项通过。范围包括 PostgreSQL 18、pgvector 0.8.2、MySQL、MariaDB 11.8.10、SQLite 与 PostgreSQL Artisan。三语内容检查、站点构建及 `/` 与 `/docs/` 下 6 项浏览器检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/postgres-context-v030`。

模拟预备模式继续使用无名语句。实测可通过 `::text` 转为文本再转换到目标类型，`pg_prepared_statements` 计数为零。原始字符串在该模式下的自动二进制编码、真实 PgBouncer 环境中的本批回归与其他推断二进制类型另行核对。

实现提交 `da6a8a7cd4ff71dd4bd68bc980696a1f0a1d9333` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

#### 模拟预备模式的 UUID 和 INET

基于 `41421174eb01c66ee4c6b3ba281d8f6ac3d2ddfe`，在固定的 SQLx PostgreSQL 0.9.0 源码上开放无名参数描述。框架在实际执行的同一连接上取得参数类型，再复用现有 UUID 和 INET 编码。固定 Laravel Rust v0.3.0 对照使用原生 PostgreSQL 驱动。旧 `origin/v0.x` 未找到可复用的模拟预备实现。 [发行基线驱动](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/driver/postgres.rs) · [SQLx 补丁说明](https://github.com/hongyukeji/openrust/blob/c82b43e0d22d2b66988052c19cdd1b82b5dded84/vendor/sqlx-postgres/OPENRUST.md)

WSL2 Linux x86_64、Rust 1.95.0，构建守卫执行 `cargo test --locked --offline -p openrust-framework --test database_query_template --test database_neutral_identifiers`。Docker PostgreSQL 18 直连和 PgBouncer 1.25.2 事务池均验证字符串 UUID、裸 IPv4、IPv4／IPv6 网络前缀、NULL、无效前缀及事务游标，事务池配置 `max_prepared_statements = 0`，查询确认具名语句数为零。SQLite、MySQL、PostgreSQL Artisan 的标识符回归通过。三语数据库页在 `/` 与 `/docs/` 通过 6 项浏览器检查。其他上下文二进制类型继续核对。

实现提交 `59e413bf70d89f404fc8014b72de9d79f3be970d` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

#### PostgreSQL 混合格式参数

基于 `bfc6a8d5107cff3a02822f8a7ef98768365d18d1` 对照发布版 `e67594d1` 的文本参数格式。SQLx 路径将需要 SQL 上下文解析的字符串以 PostgreSQL 文本格式绑定，允许在同一语句混用二进制类型化参数。移除单独的上下文参数描述，修正 Bind 参数与结果格式计数。 [固定上游驱动](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/driver/postgres.rs) · [驱动补丁说明](https://github.com/hongyukeji/openrust/blob/c82b43e0d22d2b66988052c19cdd1b82b5dded84/vendor/sqlx-postgres/OPENRUST.md)

WSL2 Linux x86_64、Rust 1.95.0，构建守卫执行 `cargo test --locked --offline -p openrust-framework --test database_query_template --test database_neutral_identifiers`。直连 PostgreSQL 18、无缓存原生路径和关闭具名语句跟踪的 PgBouncer 1.25.2 验证同一查询绑定 IPv6 CIDR、保留尾零的精确 NUMERIC 和二进制整数。UUID、INET、NULL、无效前缀及事务游标回归通过，事务池具名语句计数仍为零。SQLite、MySQL 和 PostgreSQL Artisan 标识符回归通过。三语数据库页通过两种部署路径的 6 项浏览器检查。

实现提交 `1c3d0d7f843b827b3399709ab96620670d80ebd8` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### PostgreSQL 字符串列解码

以 `a0acb73022ce7ed2718e07f67ad43080c358d1b2` 为修改基准，核对 `e3798fb8` 的原生驱动 `PgRow` 字符串解码及 `postgres_refuses_to_read_binary_types_as_strings`。本地托管查询的 `scalar::<String>`、`Row::try_get::<String>`、`Option<String>` 和派生 `String` 字段共享 `QueryDecode`，当前中立 `Value::Text` 同时承载 UUID、Decimal、时间和向量的规范化表示。对齐影响限于 PostgreSQL 托管查询的 `String` 目标。非文本列改用其公开 Rust 类型或 SQL `::text`，动态 `Value` 保持既有表示，SQLx 原生 `TypedQuery` 保持 SQLx 解码契约。历史 `origin/v0.x` 未找到可复用的同类托管查询结果解码。

WSL2 Linux x86_64、Rust 1.95.0，`cargo test --locked --offline -p openrust-framework --test database_neutral_identifiers --test database_query_template --no-run` 构建后，经 `tests/build_guard.py` 执行两个测试程序，17 项通过。Docker PostgreSQL 18.7 覆盖普通 SQLx 和无缓存原生连接。实际标量、行及派生 `FromRow` 读取验证文本、域、原生枚举、citext、XML、JSON／JSONB、NULL、显式转换和列错误，INET、数组、hstore、ltree、UUID 及 NUMERIC 的字符串读取失败。UUID 与 Decimal 的类型化读取和动态表示通过回归。MySQL、MariaDB、SQLite 与 PostgreSQL Artisan 通过。三语内容和文档构建通过，数据库与升级指南在 `/` 和 `/docs/` 下共 12 项浏览器检查通过。日志在 `target/tmp/rel-v01-wsl/lr02-route-stack/postgres-string-v030*`。

实现提交 `bc49c37d901fc6906ccba49af665a6ebe53c879e` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### MySQL 与 MariaDB 的 JSON 路径空值

以 `b4670de4329aad9fb2c063e4184623e678e0d938` 为修改基准，核对 `036f0ce9` 的 `json_read`、空值谓词、查询构建器用例和文档。历史 `origin/v0.x` 未找到可复用的同类 JSON 路径读取。Docker MySQL 8.4 的模型投影复现 JSON `null` 和字符串 `"null"` 都解码为 `Some("null")`。框架让 `col("column->key")` 和类型化模型 `.path()` 共用 JSON 类型比较，在投影、空值条件、等值和成员条件中区分两者。JSON 包含及键存在仍由对应的专用谓词处理。两处路径参数继续绑定，绑定顺序与 SQL 有关的位置一致。

在 WSL2 Linux x86_64 使用 Rust 1.95.0 执行 `cargo test --locked --offline -p openrust-framework --test database_model_json --no-run`，再由 `tests/build_guard.py` 执行测试程序。Docker MySQL 8.4、PostgreSQL 18、SQLite、独立 Artisan 和真实 HTTP 共 5 项通过，同一 MySQL 用例另在 Docker MariaDB 11.8.10 通过。测试覆盖 JSON `null`、字符串 `"null"`、缺失路径、SQL NULL 文档及键存在。Artisan 子测试允许 Rust 测试程序在消息前输出用例名称，并继续校验退出状态和标准错误。三语站点构建和 6 项浏览器检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/mysql-json-null-v030`。WSL 构建卷回收五份闲置的旧库归档，空闲空间从 426672 KiB 增至 2774384 KiB 后重跑通过。

实现提交 `c3f20b2b512def9e19aca796f7aac7044bf6378f` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### 空闲连接探活和获取超时

以 `92333375105195f894c53028cf6b35a895017520` 为修改基准，对照 `7905307e` 的挂起时间计算和 `5b215fcf` 的连接获取期限、五秒探活上限、连接初始化与失效连接关闭。历史 `origin/v0.x` 的 SeaORM 依赖提供 SQLx 探活回调思路，限时与状态管理由现有连接池负责。普通 SQLx MySQL、MariaDB 和 PostgreSQL 获取已归还连接时做限时探活，SQLx 外层 `acquire_timeout` 继续约束等待、探活和新连接。MySQL 失效连接直接释放传输套接字。原生 PostgreSQL 用系统时钟和单调时钟计算空闲时间，空闲满一分钟时探活，失败后在同一获取期限内继续取用健康连接。

WSL2 Linux x86_64 使用 Rust 1.95.0 执行 `cargo test --locked --offline -p openrust-framework --test database_pool_health --test database_sql --no-run`。经 `tests/build_guard.py` 运行公开查询消费者和既有回归，5 次测试执行通过。TCP 代理在连接归池后停止转发，Docker MySQL 8.4、MariaDB 11.8.10 与 PostgreSQL 18 验证限时探活、两秒获取期限、超时后恢复和替换连接。原生 PostgreSQL 另实测空闲 61 秒再借出。连接拒绝和满池等待回归通过。三语站点构建和 6 项浏览器检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/database-pool-health-v030`。

物理主机挂起、空闲过期和最大连接寿命的双时钟行为，以及只阻塞握手后会话初始化的场景继续核对。

实现提交 `4df7423ac3fb996e048020f4e12a7fc308ded4e2` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### 连接池寿命设置

以 `6c3b91e5dab5031b5ffd7eea3008372368d2e03f` 为修改基准。按 v0.3.0 `ConnectionConfig` 补齐 600 秒空闲超时与 1800 秒最大寿命，支持具名配置和 URL，具名配置用 `null` 停用单项限制。普通 SQLx 使用驱动连接池的到期处理。原生 PostgreSQL 在获取、归还和后台回收时判断寿命，用系统时钟和单调时钟的较大经过时间处理挂起及校时回拨。活动事务在归还连接前可以继续使用它。内存 SQLite 保留会话以维持数据库内容。

在 WSL2 Linux x86_64 使用 Rust 1.95.0 执行 `cargo test --locked --offline -p openrust-framework --test database_pool_health --no-run`，经构建守卫运行 8 次测试。Docker PostgreSQL 18 覆盖 SQLx 和原生连接的空闲回收、最大寿命及运行中事务。Docker MySQL 8.4 和 MariaDB 11.8.10 验证连接更换及事务存续。SQLite 覆盖文件库重连和内存库数据保留，旧的探活故障注入通过。从生产源码提取时钟计算并注入模拟时间，挂起与校时回拨分支均通过。三语文档构建和 6 项浏览器检查通过。工件前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/database-pool-lifetime-v030`。

物理主机挂起及 SQLx 驱动自身的挂起后寿命计算待平台验收。握手后会话初始化的故障注入仍待验证。

实现提交 `45a81e9f2f12ae4ab6b7f464e8acc5afc0013e04` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### 原生连接池的挂起时间计算

以 OpenRust `3878ec7456dcdac861f416fd83f491d2355fe0c6` 为基点，将 PostgreSQL 已有的系统时钟和单调时钟计算用于原生 MySQL、MariaDB 和文件型 SQLite 的连接获取及后台回收。单调时钟停走时计入系统时钟经过的时间，校时回拨时继续由单调时钟推进时限。活动事务持有租约直到结束，内存 SQLite 保留会话。旧 `origin/v0.x` 没有可复用的原生数据库双时钟。 [固定上游挂起修复](https://github.com/laravel/rust-framework/commit/7905307e996532e1b2733238c35c08cbc5020a34)

WSL2 Linux x86_64、Rust 1.95.0。构建守卫执行 `cargo test --locked --offline -p openrust-framework --test database_pool_health --no-run`，随后 14 次定向测试通过。Docker PostgreSQL 18.7、MySQL 8.4.13、MariaDB 11.8.10 分别通过原生与 SQLx 的连接回收、活动事务和初始化超时检验。服务端活动会话查询验证了后台回收。SQLite 两种驱动分别通过四项回归，包括纯内存会话保留和文件库连接更换。从生产源码提取的两项双时钟模拟覆盖停走、阈值边界与回拨。三语文档构建及两个部署路径的六项浏览器检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/native-pool-clock-v030-`。

实现及验收提交 `d34abd0577cc0cb477906338f1ea8437caa5be47` 已推送至 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

本批所用的 SQLx 驱动池仍以单调时钟记录连接创建时间及闲置起点。后续实现见 [SQLx 连接池的挂起时间计算](#sqlx-连接池的挂起时间计算)。

### SQLx 连接池的挂起时间计算

以 OpenRust `e5346f4361df503d3a67a3445c69886c635b2d92` 为基点。按固定上游的双时钟规则，为锁定的 SQLx 0.9.0 增补连接年龄和空闲时间计算。异步取用与 `try_acquire` 均剔除过期会话，正常后台巡检保留原空闲起点。活跃事务持有租约直到结束。应用根工作区和独立扩展夹具使用同一 vendored 核心 crate。旧 `origin/v0.x` 无可复用的 SQLx 双时钟计算。 [固定上游挂起修复](https://github.com/laravel/rust-framework/commit/7905307e996532e1b2733238c35c08cbc5020a34) · [SQLx 源码来源](../../../vendor/sqlx-core/OPENRUST.md)

WSL2 Linux x86_64、Rust 1.95.0。构建守卫执行 `cargo test --locked --offline -p openrust-framework --test database_pool_health --no-run` 后完成 16 次数据库定向测试。SQLite 在后台巡检尚未运行时验证异步和非阻塞入口均淘汰过期会话。PostgreSQL 18.7、MySQL 8.4.13 和 MariaDB 11.8.10 通过后台回收、活动事务、归还后更换及初始化时限回归。两项生产时钟计算模拟通过，覆盖单调时钟停走和系统时钟回拨。独立扩展夹具的 Linux Cargo 依赖解析确认同一 patched crate。三语站点构建及两个部署路径的六项浏览器检查通过。实际主机挂起与唤醒仍待验证。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/sqlx-pool-clock-v030-`。

实现及验收提交 `0ea0715a60dd828f77f9d80c279594fbc5ea90a9` 已推送至 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### 会话初始化期限

以 `225df2e48ec6489793e60bee553a65896d363b34` 为修改基准，对照 v0.3.0 `ConnectionConfig::initialize` 和 `5b215fcf` 的统一期限。OpenRust 的 PostgreSQL、MySQL、MariaDB 和 SQLite 连接可用 `init_sql` 配置有序的可信 SQL。SQLx 在 `after_connect` 内执行，原生 PostgreSQL 的获取任务在建立会话后执行。两条路径均在既有 `acquire_timeout` 内完成初始化后才交付连接。测试库所有权检查和 MySQL 默认会话模式先于自定义语句执行。

WSL2 Linux x86_64 使用 Rust 1.95.0 执行 `cargo test --locked --offline -p openrust-framework --test database_pool_health --no-run`，经构建守卫运行两轮共 12 次测试。PostgreSQL 的 `pg_stat_activity` 与 MySQL、MariaDB 的 `show full processlist` 确认真实连接进入八秒初始化语句后，查询按两秒获取期限返回 `PoolTimedOut`。普通初始化的执行顺序、SQLite 配置验证、连接寿命和故障恢复通过。三语文档构建和 6 项浏览器检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/database-pool-init-v030`。

实现提交 `44bc8d5a2121e108e88559e2bd1a730408e9a2e7` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### 流式响应通道取消

以 `de244447ee2a6c60adf209054863b238bd0942ee` 为修改基准，对照 `1aa4aadf` 的 `Streamed::channel`、`EventStream::channel` 和两种 `Sender::closed()`。历史 `origin/v0.x` 未找到可复用的发送端关闭等待实现。流式响应与 SSE 共用接收方关闭优先的生产者等待逻辑，沿用现有请求作用域、失败报告和提前结束行为。独立任务可等待关闭并异步清理资源，关闭后发送返回 `ClientGone`。

WSL2 Linux x86_64 使用 Rust 1.95.0 执行 `cargo test --locked --offline -p openrust-framework --test stream_response_scope --test native_streamed_response --test native_event_stream --no-run`，由构建守卫运行 8 项测试。两种响应都通过真实 HTTP/1.1 连接断开和框架传输入口丢弃未读取正文，覆盖正在等待的生产者被释放、独立发送端收到关闭信号和关闭后发送失败。正常传输、请求作用域、异常报告和 SSE 事件回归通过。三语文档构建和 6 项浏览器检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/stream-cancellation-v030`。服务关停、强制截止及饱和通道组合另行核对。

实现提交 `b2162196c754115c126794d6b0a7d462bf79f2f4` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

以 `1f0111baa5be472f6bfc2b5ae74bbdbfaa260161` 补验组合。使用 Rust 1.95.0 在 WSL2 Linux x86_64 执行 `cargo test --locked --offline -p openrust-framework --test stream_response_scope --test middleware_lifecycle --no-run`，经构建守卫运行 10 项测试。Streamed 和 SSE 均在未读取正文时填满 16 个槽位，确认第 17 次发送挂起，随后丢弃正文并观察生产者释放及发送端关闭。独立 HTTP 服务实测 SIGINT 优雅关停时的 SSE 结束和持续分块流超时截断，核对真实 HTTP/1.1 结束块，并在测试运行时退出前确认两个任务均已收到关闭。三语文档沿用本节实现批次的说明。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/stream-shutdown-v030`。

组合验收提交 `a91c944882fc7bdbf234b47e7d9d244fbb3d6847` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### 流式通道及追踪上下文

以 `2160b609d03dcf9851d556d9fe8fd9c9dcbbdba1` 为基准，对照 `d609a97c` 与发布版 `e67594d1`。Streamed 和 SSE 共用 16 项有界通道及接收流程。生产者在创建响应时活跃的 tracing span 下运行，并使用请求级应用作用域。以 `origin/v0.x` 的 `6d1a8192` 检索原生 `EventStream`，未发现可复用入口。 [固定上游 Streamed 源码](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/http/src/http/streamed.rs#L166)

WSL2 Linux x86_64、Rust 1.95.0，构建守卫运行 `cargo test --locked --offline -p openrust-framework --test native_streamed_response --test native_event_stream --test stream_response_scope --test middleware_lifecycle`，16 项通过。实际响应消费者从两种生产者在异步让出后读取 tracing span。既有 TCP、正文丢弃、异常报告、背压和关停回归通过。三语响应页在 `/` 和 `/docs/` 通过 6 项浏览器检查。日志位于 `target/tmp/rel-v01-wsl/lr02-route-stack/stream-producer-v030-{build,docs}.log`。

实现提交 `af11ba3add08c02056cc8bcb5880656ed0f48b86` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### 内建错误页 CSP nonce

以 `4d748303843385dcd1d0d79b9b08321f4dd39904` 为修改基准，对照 `cda4ae61` 的简版状态页与详细调试页。OpenRust 的简版状态页和内建 Blade 状态页只输出静态标记，调试页含内联样式表。调试页读取请求作用域内 Vite 已有的 nonce，并以 HTML 转义写入 `style` 元素属性。

WSL2 Linux x86_64 使用 Rust 1.95.0 执行 `cargo test --locked --offline -p openrust-framework --test exception_rendering --test vite_facade --no-run`，经构建守卫运行两套共 20 项测试。实际 HTTP 验证带引号和尖括号的 nonce 转义、后续请求省略 nonce、JSON 协商及应用状态模板优先级。Vite 回归也覆盖 Artisan 和并行 HTTP 请求状态。三语站点构建及根路径和 `/docs/` 下的 6 项浏览器页面检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/exception-csp-v030`。

实现提交 `777034e5d6d8755505b7a4b56c32434038651971` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### 响应传输访问日志

以 `4d748303843385dcd1d0d79b9b08321f4dd39904` 为核对基准。上游 `0c56f955` 在原有传输访问日志中优先采用正文的精确大小，再读取 `Content-Length`，累计正文帧字节数。HEAD、零字节、1xx、204 和 304 当即采用响应状态。已交付全部声明字节、正常到达 EOF 或服务端正文错误也采用响应状态，传输提前取消记为 499。

固定发布后源码的访问日志记录请求方法、路径、`status` 和 `duration_ms`，本地环境使用 info，其他环境使用 debug。核对时，OpenRust 的 `Kernel::request_handled` 在发送正文前分发 `RequestHandled`，Telescope 通过该事件读取响应状态。原生 `Kernel::handle_transport` 已有响应正文终止包装，`LogManager` 提供日志频道和结构化字段。

以 `d9ac8bca3f06bfe4495e692c3060756843b1cf11` 为实现基准。历史 `origin/v0.x` 的 `TraceLayer` 可用于比对请求方法的捕获位置。当前传输入口通过应用 `LogManager` 的默认渠道写入方法、不含查询字符串的路径、请求标识、状态和耗时字段，级别沿用上游的环境规则。正文包装委托既有大小提示和流结束信号，终止中间件继续在正文丢弃后执行。启动完成之前由维护预渲染直接返回的响应未覆盖。

WSL2 Linux x86_64 使用 Rust 1.95.0 执行 `cargo test --locked --offline -p openrust-framework --test http_access_log --test middleware_lifecycle --no-run`，经构建守卫运行 8 项测试。TCP 客户端读取完整文件、206 范围、HEAD、空文件、204 和未知长度的分块响应，随后核对应用 JSON 日志文件。流中断分别实测客户端关闭和服务端正文错误，核对单条日志、499 与原 202 状态；日志的本地与生产级别、查询字符串省略、终止中间件及实际服务关停也已验证。三语站点构建及根路径和 `/docs/` 下的 6 项浏览器页面检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/http-access-v030`。

实现提交 `2137c737d9f2333326eee990a1345792bdc7fdac` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

以 `ed0f0811d4cab800b4656ad4a57d94dc14f91252` 补验启动期间的维护预渲染。固定上游在 `respond` 的分支外创建请求标识及日志记录，再由同一正文状态契约收尾。OpenRust 的维护预渲染沿用该生命周期，在等待或转交正常内核时保留同一请求标识与日志记录。维护处理器识别到绕过密钥时将访问日志路径写为 `/[redacted]`。

WSL2 Linux x86_64 使用 Rust 1.95.0 执行 `cargo test --locked --offline -p openrust-framework --test http_access_log --test maintenance_prerender --no-run`，经构建守卫运行 4 项真实 TCP 测试。维护套件覆盖 503 HTML 和 HEAD、302 重定向、启动失败时返回 500、交回内核后的 200，以及维护绕过路径脱敏。使用响应的请求标识核对默认日志渠道中的状态及单条记录。三语站点构建和 6 项浏览器检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/prerender-access-v030`。

维护预渲染补验提交 `f043898480ea5720dcdf613373551ed3d7fefbb9` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### 耗时单位舍入

以 `fe4477a2a992627e847ca0a4528a99c2f9761b10` 为修改基准，对照固定框架 `console::theme::elapsed(Duration)` 及 HTTP 消费者。按纳秒整数计算显示舍入，处理毫秒进秒和秒进分钟，分钟以上取最大的两个相邻单位。HTTP 访问日志消息调用同一格式器，结构化 `duration_ms` 继续提供数值耗时。Artisan Task 的 `run_time_for_humans` 有独立的显示与覆盖契约。

WSL2 Linux x86_64 使用 Rust 1.95.0 执行 `cargo test --locked --offline -p openrust-framework --test http_access_log --test maintenance_prerender --no-run`，经构建守卫运行 5 项测试。Artisan 命令验收十个确定性输入，其中包括两个进位点及其前一微秒。真实 TCP 验证访问日志消息与数值耗时对应，并回归文件、断开、服务端正文失败及维护预渲染。三语站点构建及 6 项浏览器检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/elapsed-v030`。

实现提交 `2f92ec3ebeb7a6f5b043fbe59e47d943ce506c82` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### URL 校验的查询方括号

以 `a8959245fc740a030d27ccd85a2b050839a10e2f` 为修改基准，对照 `463d7c7c` 的 URL 解析和测试夹具。经典 `url`、`url:...`、流式规则构造器和 `Str::is_url` 经过字符串助手。声明式输入与 `Rule::url_schemes` 经过格式规则。两条调用链共用仅用于校验的方括号处理，支持查询字符串中的原始方括号，拒绝路径和片段中的原始方括号。IPv6 主机括号和百分号编码按各自的 URL 语法处理。

WSL2 Linux x86_64 使用 Rust 1.95.0 执行 `cargo test --locked --offline -p openrust-framework --test typed_format_rules --test validation_fluent_tutorial --no-run`，经构建守卫运行 5 项测试。真实 JSON 和表单请求核对验证后的查询值，失败请求检查路径及片段的字段错误。直接规则和字符串助手复验 IPv6、已有编码和无效转义。三语站点构建及 6 项浏览器检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/url-brackets-v030`。

实现提交 `944d811c9afb5184675825b391625abeb91832e0` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### 出站 HTTP URL 脱敏

以 `5cf5a75dd95a3b9ec5a9afe99d11e5882eaf88b6` 为修改基准。新增 `PendingRequest::redact_url()`，事件与请求记录保留源站，同时省略查询诊断字段。网络传输、重定向和 Fake 匹配读取实际目标。请求构建器的 Debug 只输出基地址源站。现有连接、状态和解码错误没有 URL 字段，传输观测已使用源站。Slack 通知的 Webhook 发送入口启用脱敏。

WSL2 Linux x86_64 使用 Rust 1.95.0 执行 `cargo test --locked --offline -p openrust-framework --test http_client --test mail_notifications --no-run`，经构建守卫运行完整 HTTP Client 套件的 26 项和 Slack 通知定向用例 1 项。回环服务覆盖重定向、4xx、连接失败和真实 Webhook 投递，记录同时复核 Fake 匹配。回归中补齐两个应用隔离夹具的 locale 与会话配置，复跑通过。三语站点构建及 6 项浏览器检查通过。Slack 用例使用本地回环服务。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/url-redact-v030`。

实现提交 `dd60a783b4002e17ceaad87f96ec28a97b4a7e8b` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### Worker 关停时的数据库领取

以 `e94e47b6c597dd0a2807c1d1635f6adf858f6e29` 为实现基准。上游 `4c896dff` 将关停检查放到驱动的领取边界。OpenRust 原先可从外层取消整个轮询，导致已修改任务所有权的数据库领取丢失结果。本批优先交付就绪的领取结果，并等待已开始的数据库领取返回。Worker 在检查下一条队列前重新核对关停与最大运行时间。Redis 阻塞等待、SQS、Cloud Agent 和其他驱动的领取边界继续逐项核对。

WSL2 Linux x86_64 使用 Rust 1.95.0 执行 `cargo test --locked --offline -p openrust-framework --test queue_worker --no-run`。构建守卫运行两项 SQLite 消费者测试。独立 `queue:work` 进程在 SQLite 写入领取状态后、返回任务前收到 SIGTERM，随后执行并删除首条任务，第二条仍待执行且没有残留预约。SQLite Worker 综合回归覆盖重试、事件与关停行为并通过。三语站点构建及 6 项浏览器检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/worker-claim-v030`。PostgreSQL、MySQL 及 Windows 的关停竞态复验仍开放。

实现提交 `13356eb1c51c109bf639d1f53a03122a00fb9a60` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

在 `e94ea3d643f1fd821116cc2f02a96ffa2b15ab1e` 上复用同一个关停夹具。Rust 1.95.0／WSL2 Linux x86_64 下，SQLite、Docker PostgreSQL 18.7 和 MySQL 8.4.13 的三个精准筛选用例均通过。执行 `cargo test --locked --offline -p openrust-framework --test queue_worker --no-run` 后，通过构建守卫及两库独立 Docker 验收夹具分别运行对应测试。每个用例确认实际驱动，暂停在数据库领取语句完成后，向独立 Artisan Worker 发送 SIGTERM，再恢复领取流程。三个用例均验证首条任务执行并结算、第二条保留且无残余预约。MySQL 的暂停点位于领取事务提交前。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/worker-claim-three-db-v030`。

三库补验提交 `486f80cfbed1faed910ed03d04ce6fd96b8e8e49` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### Worker 关停时的 Redis 领取

基于 `f5a6f192fef92547b7a0b3c85e1111d14b6c5fb6` 对照 `4c896dff`。Redis 已开始修改任务所有权时，Worker 等待领取结果并执行已领取任务。阻塞等待期间收到停止信号时，OpenRust 等待当前短轮询返回，以确认服务端是否已取走通知。正常单轮阻塞最多一秒，网络读取另有现存的超时余量。如果 Redis 已取走通知但 Worker 停止领取，驱动在待领队列缺少通知时补回一条。

Rust 1.95.0／WSL2 Linux x86_64 以默认 feature 执行 `cargo test --locked --offline -p openrust-framework --test queue_worker --no-run`。在 Docker Redis 8.12.0 通过 `artisan_worker_finishes_a_redis_claim_during_shutdown`。独立 Artisan Worker 在 Redis 完成领取后收到 SIGTERM，执行并删除第一条任务，第二条仍可领取且无残余预约。回环夹具另验证 Redis 已返回 `BLPOP` 通知、客户端尚未收到响应时关停。放行响应后 Worker 处理零条任务，Redis 保留一条通知，后续首次实际领取的尝试次数为 1。

Redis 与 SQLite 的独立 Worker 综合回归均通过。初跑出现计时波动，且独立采样发现 WSL 墙上时钟曾回拨约 445 毫秒。综合夹具用单调时钟观察 Worker 输出，并在有限期限内观察延迟任务实际可领取。SQLite、Docker PostgreSQL 18.7 和 MySQL 8.4.13 的信号竞态复验通过。三语文档构建及根路径和 `/docs/` 下共六项浏览器检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/worker-claim-redis-v030`。SQS、Cloud Agent 和发布平台复验继续开放。

实现提交 `6d6ef6aee6943cff7b71114ac9df5e7b2584fb0e` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### Worker 关停时的 SQS 与 Cloud Agent 领取

基于 `53a31dbf2d971198e90790d60caf84541aa81fa3` 对照 `4c896dff` 的 SQS SDK 等待、Cloud Agent 响应头和正文读取边界。SQS SDK 返回消息后，Worker 完成载荷装配或多段延迟的重投与原回执确认。Cloud Agent 仍在等待响应头时可以取消请求，收到成功响应头后会继续读取正文、装配任务并上报处理结果。Cloud 的 SQS 回退路径也保护已领取任务的处理登记。

Rust 1.95.0／WSL2 Linux x86_64 以框架默认 feature 执行 `cargo test --locked --offline -p openrust-framework --test queue_worker --test cloud --no-run`。独立 Artisan Worker 在 Unix Socket 的 `GET /next` 等待及收到 `200` 响应头但正文未送达时分别收到 SIGTERM，验证空轮询及时退出，以及已交付任务执行一次并携带原回执向 `POST /result` 确认。SQS 回环夹具通过实际 AWS SDK 请求在等待替代消息确认时发送 SIGTERM，验证重投完成、原回执仅删除一次且未再领取。SQLite 与 Docker Redis 的关停竞态复验通过。完整 `cloud` 套件 17 项通过，覆盖轮询重试、错误响应、事件与实际 SDK 路径。三语站点构建及根路径和 `/docs/` 下六项浏览器检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/worker-claim-cloud-v030`。真实 AWS、托管 Agent、其他驱动及发布平台继续验收。

实现提交 `eff49c49b3e6e40f14fd801afe206fd3ad2b1043` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### Worker 关停时的 Beanstalkd、故障转移和自定义领取

基于 `124953d4433429bd5c80206ae4e76c23de2135b8` 对照上游 `4c896dff` 和 [Beanstalkd 1.13 协议](https://github.com/beanstalkd/beanstalkd/blob/v1.13/doc/protocol.txt)。Beanstalkd 专用连接收到 `RESERVED` 响应行后继续读完任务，并保留同一条连接结算。故障转移连接沿用首选驱动的领取路径。自定义驱动已有 Worker 对同轮就绪结果优先交接、取消待完成操作的行为，本批补应用级验证。

Rust 1.95.0／WSL2 Linux x86_64、框架默认 feature，执行 `cargo test --locked --offline -p openrust-framework --test queue_worker --no-run`。真实 Beanstalkd 1.13 返回 `RESERVED` 响应行后，由回环夹具暂缓正文并向独立 Artisan Worker 发送 SIGTERM。直接连接和故障转移连接均执行并删除第一条任务，第二条保持待领且第一次领取计数为 1。经 `QueueManager::extend` 注册的两个自定义连接使用真实 `Worker::daemon`，同轮触发停止信号。就绪任务执行一次，挂起领取及时结束且执行零次。SQLite、Docker Redis 关停用例及三语文档六项浏览器检查通过。WSL 项目构建卷曾空间不足，释放前一批已验收的 Cloud 测试可执行文件后重新构建通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/worker-claim-beanstalk-v030`。实际 AWS、托管 Agent 与发布平台仍待最终验收。

实现提交 `090442afe30e788bac54ddb15ccc73d811d28808` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### 开发进程与迁移监听

基于 `43096ee90b1ecff59a9b27d3242f4d3831f6b313` 对照应用骨架 `fbfe5334914f8dcb3808d6ca4233a80dc5bbc2a2` 和 `2a5d2132`。`npm run dev` 启动 HTTP、Artisan Worker 和 Vite 三个进程。监视范围按本仓布局纳入应用源码、迁移和 Schema 转储。HTTP 子命令使用 `artisan serve --no-reload`，由 nodemon 统一重启，队列由 `artisan queue:work` 消费。Artisan 开发命令优先调用 `dev:vite` 脚本，原有只定义 `dev` 的项目继续使用原脚本。

Node 24.15.0、npm 11.12.1 和 Rust 1.95.0／WSL2 Linux x86_64，框架默认 feature。`npm ci`、`cargo test --locked --offline -p openrust --test dev_commands --no-run` 及该套件五项通过。`cargo build --locked --offline -p openrust --bin main` 通过。以隔离应用目录运行实际 `npm run dev`，Cargo 入口使用隔离源码快照的 manifest，SQLite 通过实际 Artisan 迁移初始化。HTTP `/up` 和 Vite `/@vite/client` 返回 200，逐次编辑监听目录下的 Rust 迁移和 SQL Schema 文件，两次均核实 HTTP 与 Worker PID 更换，Vite 保持同一端点，退出后两个 Rust 进程均回收。此用例验证文件事件和实际进程重启。WSL 的 Windows 挂载盘未传递默认文件事件，开启 `CHOKIDAR_USEPOLLING=1` 后通过。三语站点构建及六项浏览器检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/npm-dev-v030`。原生 macOS 和 Windows 随平台验收。

实现提交 `0a589359cf4892fb2091998d3ccceffa1c827a46` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### PostgreSQL ULID 列与索引

基于 `7983cafd1c35829d3fed7dffe480f398905cbf93` 对照 `52348ff3`。PostgreSQL 的 `ulid` 和 `foreign_ulid` 默认使用 `varchar(26)`，显式长度和多态键沿用各自声明的宽度。普通 `char` 仍可显式声明定长列，历史表可以通过应用迁移选择转换时机。

Rust 1.95.0／WSL2 Linux x86_64 以框架默认 feature 执行 `cargo test --locked --offline -p openrust-framework --test database_schema --no-run`。独立 Docker PostgreSQL 18.7 通过 `postgres_ulid_columns_support_text_index_lookups`，使用 Schema Builder 建表，核对普通、带宽度、外键和多态 ULID 的实际列类型，以及普通 `char`。实测主键读写、合法及无效外键，并用绑定为文本的 ULID 执行 `EXPLAIN`，主键和唯一索引均出现 `Index Cond`。Docker MySQL 8.4.13 的 `mysql_configures_ulid_and_foreign_ulid_lengths` 与 SQLite 的 `morph_columns_follow_the_current_app_and_keep_the_composite_index` 通过。三语站点构建及六项浏览器检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/schema-ulid-v030`。发布组合随 REL-V01 验收。

实现提交 `528dbe56016dd245da53900685a42d4e0fdb802f` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### 聚合查询的行锁

基于 `b43c4524a348cd4e31512b82973193c476d9d80a` 对照 `d8b968f1`。行数和标量聚合在 PostgreSQL 与 MySQL 上保留底层查询的锁。标量聚合从加锁行投影对应列或绑定表达式，避免先前的 `select` 干扰聚合目标。分组、去重、有 `HAVING` 的计数沿用各数据库的行锁支持范围，带锁联合聚合返回查询错误。

Rust 1.95.0／WSL2 Linux x86_64，框架默认 feature，执行 `cargo test --locked --offline -p openrust-framework --test database_query_writes --no-run`。SQLite、独立 Docker PostgreSQL 18.7 和 MySQL 8.4.13 的 `locked_aggregates_preserve_the_lock_and_their_source_rows` 均通过。实际测试验证带排序和限制的计数、限定名称与相同别名的投影隔离、共享锁和带绑定表达式的求和。第二个事务用 `NOWAIT` 验证 PostgreSQL `55P03` 和 MySQL `3572`，并验证未被选择的行和共享读可以访问。PostgreSQL 对分组、去重及 `HAVING` 保留原生 `0A000`，MySQL 完成上述聚合并持有行锁，SQLite 以自身的锁语义返回聚合结果。两库同时接入时 `database_query_writes` 套件 23 项通过，SQL Server 等可选环境留待发布复验。三语站点构建及六项浏览器检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/aggregate-lock-v030`。

实现提交 `ce8f5693f0e6690d90bdc8049d7bcc09c3608d90` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### 关系分组选行

基于 `9d05617dfb5550a5ae1bfd2dc1776a7f62cbd11b` 对照 `4e35870b` 和 `b8ed4bca`。直接、多态和穿透关系按父键分组。各排序列计算前序极值所限定候选的 `MIN` 或 `MAX`，存在查询用分组结果筛选关联行，以保留外层关系列投影。SQLite、MySQL 和 PostgreSQL 可聚合键使用分组极值。PostgreSQL 原生 UUID 主键复用分区行号，按 UUID 本身排序。保留显式多列优先级、软删除、先选候选再应用调用方筛选、空值及缺少候选行为。

Rust 1.95.0／WSL2 Linux x86_64，框架默认 feature，执行 `cargo test --locked --offline -p openrust-framework --test eloquent_relationships --no-run`。独立 Docker PostgreSQL 18.7 的 `one_of_many_postgres_groups_before_ranking_native_uuid_keys` 实测带表前缀的原生 UUID 延迟加载、批量预加载、`where_has`、`with_count_named`、跨列并列、最小 UUID、空候选和空排序值。独立 Docker MySQL 8.4.13 的 `relationship_keys_and_query_counts_on_mysql` 和 SQLite 的 `relationship_keys_and_eager_loading_on_sqlite` 通过，覆盖直接、多态、穿透、候选约束和软删除。三语站点及六项浏览器检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/one-of-many-v030`。MariaDB、SQL Server 和发布组合待对应环境复验。

实现提交 `deae99962bd900983689cc00cd12f1d4e2c3f057` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### Faker 时间区间

基于 `5aed41272ab7f1a5299bbb5db499798d54ecb91c` 对照 `43428a0d`。`between` 在闭区间内选取整秒，没有可选整秒时返回起点。`past` 和 `future` 沿用同一算法和应用 UTC 时钟。PHP 兼容入口 `date_time_between` 仍按其文档中声明的 Unix 秒端点取样。

Rust 1.95.0／WSL2 Linux x86_64，框架默认 feature，执行 `cargo test --locked --offline -p openrust-framework --test eloquent_factories --no-run`。`test_seed_keeps_http_fake_and_persisted_factory_values_reproducible` 通过，真实 TCP 请求覆盖小数秒时钟下的 `past`、`future` 和亚秒回退，另验负 Unix 时间、等端点、倒序失败与 SQLite 模型落库。SQLite、独立 Docker MySQL 8.4.13 各通过一项模型工厂回归。三语站点及六项浏览器检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/faker-bounds-v030`。

实现提交 `cc8abb5d9a5d1a6fffaa35b81d0a1da30802f601` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### 声明式模型的默认投影

基于 `2a2c4f103665547c08e28dcaa195dc2cc7b7134c` 对照 `2386c07e`。声明式模型默认按表或当前别名选择已声明列，关系加载、关联聚合和具名标量子查询使用该投影。显式投影按调用方指定的列执行。手写模型可继续从动态列读取属性。分组查询按其自身投影规则执行。声明式模型创建在支持 `RETURNING` 的驱动上已有显式列清单，在 MySQL 上按显式列回查新行。

Rust 1.95.0／WSL2 Linux x86_64，框架默认 feature，执行 `cargo test --locked --offline -p openrust-framework --test database_typed_eager --no-run`。SQLite、独立 Docker PostgreSQL 18.7 和 MySQL 8.4.13 通过现有模型套件，新增回归以表前缀和别名读取模型，经 `ALTER TABLE` 新增列后重复读取，再用显式通配投影验证新列可见。PostgreSQL 覆盖默认缓存和模拟预备两种配置。SQLite 真实 HTTP 和独立 PostgreSQL Artisan 复用该消费者，三语站点及六项浏览器检查通过。验收日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/model-projection-v030`。最终平台组合随 REL-V01 复验。

实现提交 `e9bdbb26634888f749e61237bd0069d60fd81d5f` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### Cookie 依赖更新

基于 `f4eea6ed81aa3fa224a26797a7b7974302b8e8cd` 对照 `2fcf24b5`。将 `cookie-wire` 固定到 `cookie` 0.18.3，核对发布包与 crates.io 索引的 SHA-256。隔离快照运行 `cargo update -p cookie --precise 0.18.3 --offline`，生成的锁文件与交付一致。两版发布包的 Rust 源码差异位于私有 Cookie jar。框架启用 `percent-encode` 处理 HTTP 报文，加解密由框架自身的 `EncryptCookies` 调用应用加密器。 [Cookie 0.18.3](https://docs.rs/crate/cookie/0.18.3)

Rust 1.95.0／WSL2 Linux x86_64，框架默认 feature，`cargo test --locked --offline -p openrust-framework --test cookies --test cookie_value_prefix --test csrf --test testing_request_cookies` 共 15 项通过。实际 TCP 覆盖编码、加密往返、篡改拒绝、密钥轮换、过期及重定向。测试客户端覆盖请求回放和 CSRF 保护。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/cookie-wire-v030`。

实现提交 `0b3003cac62ae57f544b70a65db05d21dadafc79` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### Meilisearch 空值筛选

基于 `369f0dd93230de7e792dc2b12300fac764379706` 对照 `a0dc51c5`。框架已有空值等值和不等值转换，分别生成 `IS NULL` 和 `IS NOT NULL`。新增应用 HTTP 回归，使用声明为可筛选的可空模型列和两次独立的 `filter` 调用，验证空值、非空值和被其他条件排除的记录。

Rust 1.95.0／WSL2 Linux x86_64，框架默认 feature。在本机回环 Meilisearch 1.15.2 和 SQLite 下运行 `cargo test --locked --offline -p openrust-framework --test search_meilisearch --no-run` 生成的测试程序，4 项通过。Artisan 建立并导入索引，实际 Meilisearch 查询返回 HTTP 断言中的两组主键。其余用例覆盖数据库 Worker、应用向量和 REST 嵌入。三语站点构建与六项浏览器检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/meili-null-v030`。

验收提交 `4ada0acee8356f691c8fc38fbd64e2be841285f4` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### 本地 PostgreSQL 安装

基于 `184c9b36aef95843184df2bba490af75e9599a90` 对照 `bc634f72`。三语安装指南补充本地 PostgreSQL 18，复用现有 Docker Compose 服务，按项目配置使用 `DB_CONNECTION=pgsql` 及匹配的回环端口。持久化目录沿用 Compose 的挂载。 [PostgreSQL 官方镜像](https://hub.docker.com/_/postgres)

Rust 1.95.0／WSL2 Linux x86_64，执行 `cargo build --locked --offline -p openrust --bin main`。隔离应用目录从 `.env.example` 初始化配置，以 Docker Compose 5.8.1 单独启动 PostgreSQL 服务并等待健康检查。实际应用的 Artisan 入口生成密钥、执行 3 项初始迁移并在 `migrate:status` 中确认结果。PostgreSQL 目录中确认 `users`、`sessions`、`cache` 和 `jobs` 表存在，启动应用后 `/up` 返回 HTTP 200。三语文档构建通过，根路径和 `/docs/` 下共 6 项浏览器检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/install-postgres-v030`。原生平台验收纳入 REL-V01。

交付提交 `f34100aeac45dd2ba6cf53027de5ddfe9005a81c` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### URL 域名空标签

基于 `ca9ad0b1aad1972f318e9593567146b93d2a972f` 对照 `696ce0e3`。经典 URL 规则、声明式输入和 `Str::is_url` 共用解析后的主机检查。域名允许单个末尾 DNS 根点，拒绝前导点、连续点和只包含根点的主机，IPv4 与 IPv6 继续通过解析器校验。

Rust 1.95.0／WSL2 Linux x86_64，执行 `cargo test --locked --offline -p openrust-framework --test typed_format_rules --test validation_fluent_tutorial --no-run` 后经构建守卫运行两套测试，共 5 项通过。真实 JSON 和表单请求验证末尾根点的接受，真实 JSON 请求验证空标签返回字段级 422，经典规则和字符串助手复验 IPv4、IPv6 和域名边界。三语站点构建和 6 项浏览器检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/url-domain-v030`。

实现提交 `4f2779720db1bb66c2a4a81b83442106a0a2837a` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### SES v2 发件人显示名

基于 `79f8fe1a7e3d63f9d64c23a933146d475efcaa0b` 对照 `0e7f8582`。SES v2 原始邮件请求由 MIME 的 `From` 头提供发件人地址和显示名。发送授权 ARN、退信地址和目标收件人继续通过各自的请求字段传递。 [AWS SES v2 SendEmail](https://docs.aws.amazon.com/ses/latest/APIReference-V2/API_SendEmail.html)

Rust 1.95.0／WSL2 Linux x86_64，框架默认 feature。运行 `cargo test --locked --offline -p openrust-framework --test mail_notifications --no-run` 后，经构建守卫执行三个邮件回归。独立 Artisan 使用实际 AWS SDK 向回环服务发出请求，断言 JSON 省略 `FromEmailAddress`、MIME 保留完整发件人头，并核对授权 ARN、退信地址、盲抄送及回执。SES v1、其他邮件适配器与 MIME 组合定向回归同时通过。三语站点构建和 6 项浏览器检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/ses-sender-v030`。AWS 托管服务的投递结果纳入发布验收。

实现提交 `069b5e76d09024b896c2ce43567beb8b35809d50` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### 依赖错误位置

基于 `584789b0db7c089d73bb5da4f131c25a7e1ef13c` 对照 `56caf1ae`。Cargo 注册表与 Git 检出的路径识别支持正斜杠和 Windows 反斜杠。panic 文本与调试响应的 JSON 和 HTML 源码位置共用显示规则。报告回调和源码读取保留原始位置。常规应用路径沿用原有显示规则。

Windows x86_64 和 WSL2 Linux x86_64 均用 Rust 1.95.0 运行路径解析测试，各 2 项通过。WSL2 执行 `cargo test --locked --offline -p openrust-framework --lib --test http_panic_boundary --test exception_rendering --no-run`，随后经构建守卫运行两套 HTTP 测试，共 12 项通过。应用路由在真实 Serde JSON 依赖中触发 panic，验证调试 JSON 的文件与消息，以及 HTML 的源码位置。三语站点构建与 6 项浏览器检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/source-path-v030`。Windows 端到端平台验收随 REL-V01 进行。

实现提交 `d85b1d009aec3bacd6bc4b3c2aa9a3529cca9f39` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### 类型化请求的密码路径复用

基于 `0d1095bba230e7fb5dee199c40e62f31d6598ec6` 对照 `5f884f0f`。JSON 密码追踪在遍历时以借用的键和序列下标保存父路径，实际解码到密码时才生成用于脱敏的字段路径。普通 Serde 解码、精确数字解码和诊断重读沿原有入口执行。上游加速倍数需要独立测量。数字键对象作为列表及排序缓存继续按 `bafec364` 跟踪。

Rust 1.95.0／WSL2 Linux x86_64，框架默认 feature，执行 `cargo test --locked --offline -p openrust-framework --test validation_password_input --test typed_request_validation --test typed_nested_validation`。共 19 项通过，覆盖真实 HTTP 密码脱敏、旧输入、动态规则、嵌套字段、序列下标和失败重读。日志位于 `target/tmp/rel-v01-wsl/lr02-route-stack/input-trace-v030.log`。

实现提交 `41ad732a0d2811c6aea501f7ad8e6984e1d65927` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### 表单和查询中的数字键列表

基于 `a6e8a338a0eb77922149fea4b79ace13b1fb37ff` 对照 `bafec364`。表单和查询解码在目标类型为列表或元组时接受规范的非负整数键，按数值排序。失败诊断、列表元素验证和 multipart 上传文件读取保留提交键。映射读取沿用原有键。JSON 数字键对象、精确数字与密码路径组合以及重读时的排序缓存继续跟踪。

Rust 1.95.0／WSL2 Linux x86_64，框架默认 feature，执行 `cargo test --locked --offline -p openrust-framework --test validation_password_input --test typed_request_validation --test typed_nested_validation --test typed_query`，共 21 项通过。实际 HTTP 覆盖表单和严格查询的稀疏列表排序、前导零拒绝、表单规则和查询解码的原始错误路径以及 multipart 文件顺序。三语内容检查、站点构建与 6 个浏览器页面均通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/input-indexed-v030`。

实现提交 `138d79d9dea2d1cbae30067f53e72d75d7d66829` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### JSON 数字键列表与排序复用

基于 `4b58fd6dcb3e724949b72cf1cf41981553c0a115` 对照 `bafec364`。`Json<T>`、`Request::json_as`、已缓冲正文的 `Request::json`、`Request::parse` 和 `Valid<T>` 共用数字键的排序规则。各读取入口按提交的键布局复用排序，类型诊断与失败重读保留提交键。需要保留原始数字拼写时，列表元素使用精确 JSON 数值，密码路径仍按提交键记录。表单与查询解码也复用同一次读取的排序。缓冲批量读取的回归夹具已按 `89597b849` 的输入转换规则校验修剪后的字符串。

Rust 1.95.0／WSL2 Linux x86_64，框架默认 feature，执行 `cargo test --no-fail-fast --locked --offline -p openrust-framework --test decimal_validation --test typed_json --test typed_nested_validation --test typed_query --test typed_request_validation --test validation_json_projection --test validation_password_input`。29 项通过，实际 HTTP 覆盖稀疏列表排序、多个错误的提交键、带别名的精确数字、自定义 Serde 字段在兄弟字段失败后的独立重读，以及同一份 JSON 中的 Decimal 保真和密码脱敏。三语内容检查、站点构建和 6 个浏览器页面通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/json-indexed-v030`。端到端性能测量继续跟踪。

实现提交 `6f3108e786dee82a9b424ddcf67b01e894072a66` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### 搜索导入的主键分页

基于 `08d1ebf8eb93d69f2fa14390495bec634b34c643` 对照 `5e97599a`。框架的 `search:import` 采用按主键递增的游标，进入分页前清除 `Searchable::indexed` 添加的排序，继续用该范围筛选记录。同步写入和派发 Worker 使用同一个分页入口。对照旧 `origin/v0.x` 的 `6d1a81924451e15f595f68c8dfb520ad6d6c44cf`，其树中无对应的搜索导入实现。

Rust 1.95.0／WSL2 Linux x86_64，执行 `cargo test --locked --offline -p openrust-framework --test search_write_sync`。基线 SQLite 重现只写入两批。修复后用 SQLite 和 Docker 提供的 PostgreSQL、MySQL 运行实际 Artisan 命令，三库均写入三批，并逐个核对所有 1,202 个主键的索引成员资格。其中 1,201 条符合筛选条件，排除项未写入。六项通过，包含既有 Worker、失败、重建和清空路径。三语站点构建及六个浏览器页面通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/search-import-v030`。

实现提交 `4effb505c055c16761213bd9bfe648b03c219b14` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### PostgreSQL 混合文本搜索

基于 `44de27c4b99e23a9ed504b14cef33be79186ea21` 对照 `e84397a3`。声明式和原有模型搜索在 PostgreSQL 上将普通文本与全文候选按主键合并，两个分支继承模型范围和筛选，再由外层处理排序、分页和行锁。已有 UNION、分组及分组限额的查询保留原有组合条件。旧 `origin/v0.x` 的 `6d1a81924451e15f595f68c8dfb520ad6d6c44cf` 无对应模型搜索实现。

Rust 1.95.0／WSL2 Linux x86_64，执行 `cargo test --locked --offline -p openrust-framework --test search`，提供 SQLite、本机 Docker PostgreSQL 与 MySQL 测试连接，17 项通过。通过模型公开入口生成带参数 SQL，经 PostgreSQL `EXPLAIN` 核对全文 GIN 的 `Bitmap Index Scan`。实际 TCP 响应覆盖同时命中去重、范围及筛选排除、排序与第二页；既有 MySQL 全文 HTTP 独立运行通过。三语内容检查、站点构建和 6 个浏览器页面通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/search-mixed-v030`。

实现提交 `11b4676709cb98f5b94a607b0b87f2cd0561a7c3` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### 队列模型的来源连接

基于 `be6c818f985eabac3262878be1d05c904b056f50` 对照 `3cfdf445`。派生 `Queueable` 的模型字段保存主键，来自模型默认连接以外的记录同时保存具名连接。恢复及队列替身按模型类型、连接、主键定位，读取继续使用写连接。向量按载荷顺序恢复并保留重复项，缺失的向量元素被省略。旧版标量及字节主键载荷沿默认模型连接恢复。旧 `origin/v0.x` 的 `6d1a81924451e15f595f68c8dfb520ad6d6c44cf` 已有数据库队列，未发现对应的派生模型字段恢复逻辑。

Rust 1.95.0／WSL2 Linux x86_64 执行 `cargo test --locked --offline -p openrust-framework --test typed_queue_job`，49 项通过，2 个进程夹具由消费者测试启动。SQLite、本机 Docker PostgreSQL 和 MySQL 均通过独立 Artisan Worker 用例，覆盖同号主键、任务作用域连接、具名读取、队列替身、列表顺序、重复项、删除后的缺失处理与队列事件监听。三语站点构建及 6 个浏览器页面通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/queued-connections-v030`。

实现提交 `0c5b1307821f6ccacf2c8ae7bb9154447d36a43f` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### 原生字符串的缩写与换行

基于 `9177a91f3b5c905745a87805f4e34fcb91db2c83` 对照 `312d4b4b` 和 `acd419fc`。应用 Prelude 的 `Str` trait 按完整缩写处理 `UserID`、`PhotoURLs` 等名称，原生 `word_wrap` 在行内已有内容时才因超宽换行。运行时用固定上游锁定的 `pluralizer` 0.6.0，路由宏的命名继续使用其独立的 0.5.0。旧 `origin/v0.x` 的 `6d1a81924451e15f595f68c8dfb520ad6d6c44cf` 字符串实现仅提供对应的转写基础。

Rust 1.95.0／WSL2 Linux x86_64，执行 `cargo test --locked --offline -p openrust-framework --test strings --test string_inflection --test string_editing --test string_scan --test string_comb --test string_slug`，19 项通过。应用 HTTP 处理器覆盖缩写、常规不规则词、缩进及重复空格，Doctrine 多语言和既有 PHP 夹具通过。三语构建和六个浏览器入口通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/str-native-v030`。

实现提交 `36aad668fd4ebb4a45b9ba92290f1c9255d05603` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### 直接子关系的聚合投影

基于 `4310dd51100135507f4aac265c1eb0477ae9e0e9` 对照 `e4fc068e`。同连接的普通直接子关系可在读取父模型的一条 SQL 内计算 `with_exists`、`with_min` 和 `with_max`，支持模型关系约束和显式投影。MySQL 兼容驱动为最值按外键及目标列排序并取一行，过滤空值。特殊查询形状和跨连接继续由批量聚合处理。下一批继续核对连接表存在投影，以及独立 `load_exists`、`load_min`、`load_max` 的相关子查询路径。旧 `origin/v0.x` 的关系聚合示例用于核对消费者，当前实现复用已迁移的关系键及水合层。

Rust 1.95.0／WSL2 Linux x86_64 执行 `cargo test --locked --offline -p openrust-framework --test database_typed_eager`。SQLite、本机 Docker PostgreSQL 与 MySQL 共 11 项通过，含实际 SQLite HTTP 及独立 PostgreSQL Artisan。查询日志确认显式父投影的三个聚合由单条 SQL 返回，MySQL 两个最值子查询使用 `LIMIT 1`，正常和缺失关联值均经模型读回。三语内容检查、站点构建和六个浏览器入口通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/rel-aggregate-v030`。

实现提交 `429abaebc8a11e44ae3b4c32fc8634c61352c18a` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### 连接表存在投影和独立加载

基于 `a5e22967876ce151875061f36006242fd35e6b64` 对照 `e4fc068e`。同连接的多对多和穿透关系可使用父查询内的相关 `EXISTS`，并保留中间表筛选和关系作用域。独立 `load_exists`、`load_min`、`load_max` 按一个有效关系键直接查询，多个键从父表分批关联查询。内存中的父键未在父表匹配时补充分组查询。跨连接、选行关系、连接表最值和其他需要分组的聚合继续使用分组加载。

Rust 1.95.0 下由构建守卫运行 `cargo test --locked --offline -p openrust-framework --test database_typed_eager`，11 项通过。SQLite、Docker MySQL 和 PostgreSQL 的查询日志证明连接表存在投影共用一条父查询、单键存在读取最多一行、多键最小值使用相关子查询，同时核对空关系结果。SQLite TCP HTTP 消费者核对多对多和穿透存在值，以及集合最小值。PostgreSQL 独立 Artisan 进程执行同一模型契约。英文、简体中文、繁体中文关系页在 `/` 和 `/docs/` 构建并通过浏览器核对。日志位于 `target/tmp/rel-v01-wsl/lr02-route-stack/rel-aggregate-load-v030-{build,docker,docs}.log`。

实现提交 `d53fc881a1ab08ae21db3ca57fc73cf149dd48b6` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### CORS 单条来源名单

基于 `9f5d542f518e7110337b83c03ab70a0ec69b4ab8`，对照框架发布基线 `e67594d1` 和整理提交 `d609a97c`。显式来源名单统一根据请求 `Origin` 匹配，单条名单同样添加 `Vary: Origin`。带凭据的响应从 `exposed_headers` 移除 `*`。本批沿用 OpenRust 的预检 `204` 契约，持续核对预检状态与允许头的发送时机。 [固定上游 CORS 源码](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/http/src/http/middleware/cors.rs)

WSL2 Linux x86_64、Rust 1.95.0，由构建守卫执行 `cargo test --locked --offline -p openrust-framework --test middleware_lifecycle`，7 项通过。真实 TCP GET 和 OPTIONS 验收匹配、拒绝、缺少来源、缓存区分及凭据暴露头。三语路由页在 `/` 和 `/docs/` 通过构建和浏览器核对。日志位于 `target/tmp/rel-v01-wsl/lr02-route-stack/cors-origin-v030-{build,docs}.log`。

实现提交 `0b9fca8c60a83955f1f19928bcd74094ca62ddca` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### CORS 预检响应

基于 `3262250fd365d71255c78744a4a271459ff5c873` 对照框架发布基线 `e67594d1` 和锁定的 `tower-http 0.7.1`。匹配路径且带 `Access-Control-Request-Method` 的 `OPTIONS` 预检返回空正文 `200`。按来源策略独立决定 `Access-Control-Allow-Origin`，方法、请求头、凭据和预检缓存字段按各自配置发送。通配允许值按请求原值回显，空允许列表及缺失的可回显请求头省略对应响应头。预检和普通响应按来源策略及回显配置设置 `Vary`，保留路由及语言的缓存维度。 [固定上游预检分支](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/http/src/http/middleware/cors.rs#L182) · [锁定依赖的响应构造](https://docs.rs/tower-http/0.7.1/src/tower_http/cors/mod.rs.html#805)

WSL2 Linux x86_64、Rust 1.95.0，通过构建守卫执行 `cargo test --locked --offline -p openrust-framework -p openrust --test middleware_lifecycle --test startup`，7 项框架测试和 28 项骨架测试通过。真实 TCP 覆盖允许及拒绝来源、空允许列表、通配请求头、主机和编码路径、普通 `OPTIONS` 的路由 `Allow` 头，以及跳过回调。骨架测试更新了已有空 API 前缀的 JSON 404 断言。三语路由页在 `/` 与 `/docs/` 的 6 项浏览器检查通过。日志位于 `target/tmp/rel-v01-wsl/lr02-route-stack/cors-preflight-v030-{build,docs}.log`。

实现提交 `586284e41658cb7fd8d5e21691001498556e0ba2` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

复核发布后 `cfe00530`。该提交只修正上游测试对普通 `OPTIONS` 的 `Allow` 枚举分隔格式。本地 `middleware_lifecycle` 在真实 TCP 请求上断言 `Allow: GET, HEAD`，同时核对普通请求直接进入路由、缺失资源由 CORS 预检分支响应。以 `1cdee086c` 核对断言和既有运行记录，复用上述 7 项框架验收和三语路由页。 [固定上游测试修正](https://github.com/laravel/rust-framework/commit/cfe00530e11155e551309a8e0e6b5b750d28156d)

### Inertia 已解析页面观察

基于 `23c558beca5fb40943ff8982541c566037a57395`，按 `e46420be` 的 DevTools 消费路径接入 `Config::observe_page`。观察器在页面属性解析成功后接收首访 HTML 和后续 Inertia JSON 实际使用的页面对象，通过框架 `Middleware::configure` 注册。旧 `origin/v0.x` 未找到同一接口。DevTools 应用装配、回环边界、浏览器发现、记录清理和读取继续跟踪。 [上游 DevTools 变更](https://github.com/laravel/rust-framework/commit/e46420bec307ee62b08d01850a7557fdcf740a71)

WSL2 Linux x86_64、Rust 1.95.0，构建守卫执行 `cargo test --locked --offline -p openrust-framework --features inertia --test inertia_http --test inertia_props --test inertia_navigation`，18 项通过。框架 HTTP 消费者核对首访 HTML、局部 JSON 的实际属性和普通响应不触发回调。三语前端文档构建和 `/`、`/docs/` 的 6 项浏览器检查通过。日志位于 `target/tmp/rel-v01-wsl/lr02-route-stack/inertia-page-observer-v030-{build,docs}.log`。

实现提交 `ac01033c1a140f180a0a3515772ac2a5baee3152` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### Inertia 本地 DevTools

基于 `a58d1504d652c86a753b3c11f347fdf883a96731`，对照 `e46420be` 与发布版 `e67594d1`。应用仅在启用 Inertia、环境为 `local` 且显式启用时装配记录器。直连对端、可信代理解析的客户端与请求主机均须为回环来源。首访嵌入发现标记，局部访问发送记录与父批次 ID，客户端通过同一应用的 GET 接口读取记录。页面记录上限 64 KiB，进程内最多保存 128 条，十分钟过期。记录省略请求正文、凭据头和页面 URL 查询参数，并递归脱敏敏感属性。 [固定上游实现](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/http/src/inertia/devtools.rs)

WSL2 Linux x86_64、Rust 1.95.0，构建守卫执行 `cargo test --locked --offline -p openrust-framework --features inertia --test inertia_devtools --test inertia_http --test inertia_navigation`，15 项通过。真实 TCP 覆盖首访发现、局部刷新、记录读取、配置关闭、生产环境、非回环主机及可信代理解析的非回环客户端。还核对了凭据与敏感属性脱敏、页面超限、重定向 URL 和非 GET 拒绝。三语文档构建与双部署路径的 6 项浏览器检查通过。日志位于 `target/tmp/rel-v01-wsl/lr02-route-stack/inertia-devtools-v030-{build,docs}.log`。

应用骨架执行 `cargo check --locked --offline -p openrust --bin main`，分别使用 `--features inertia` 和 `--no-default-features`，均通过。

实现提交 `8b2d8475b194e4428dc9957eb9e102b6f20a534e` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

以 `8b3c74a5455d9909f3c02311245e8f70336b6303` 验证浏览器消费者。Windows x64 的 Chrome for Testing `159.0.8154.59` 加载官方 Inertia DevTools v0.6.0 构建，使用隔离配置将扩展面板页绑定到实际应用标签页。面板展示首访属性、局部刷新解析出的延迟属性和具名路由。面板导出的 JSON 含局部刷新记录 ID、首访父批次 ID 和访问 ID，且敏感属性值保持脱敏。访问由浏览器发往 WSL2 的真实回环 HTTP 服务。验收脚本、输出和面板截图位于 `target/tmp/rel-v01-wsl/lr02-route-stack/inertia-devtools-browser/`。 [官方扩展构建](https://github.com/inertiajs/inertia-devtools/releases/tag/v0.6.0)

### 三语升级指南和骨架技能

基于 OpenRust `5197144dc367e19d55491e6fee5ac5ce0d9838c5`，对照框架 `e67594d1f2f941b69cd873c1f20aee96cce907c7`、应用骨架 `fbfe5334914f8dcb3808d6ca4233a80dc5bbc2a2` 和历史 `origin/v0.x`。固定索引的唯一差异是 Installation 后加入 Upgrading，三语导航在该位置复用既有升级页。上游从 Cargo 注册表安装框架，OpenRust 应用和框架由同一源码检出交付。应用技能按目标源码提交定位指南与 `CHANGELOG.md`，通过 Cargo 元数据核对应用的本地框架依赖。 [固定文档索引](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/documentation.md) · [固定骨架技能](https://github.com/laravel/rust/blob/fbfe5334914f8dcb3808d6ca4233a80dc5bbc2a2/.agents/skills/upgrading-laravel-rust/SKILL.md)

Windows 与 WSL2 均从实际应用运行 `node .agents/skills/upgrading-openrust/scripts/docs-path.mjs`，核对三语指南文件。独立样本覆盖应用名、依赖别名、带空格目录、应用子目录、未生成锁文件，以及文档缺失时返回错误。技能格式验证通过。WSL2 使用 Rust 1.95.0 在构建守卫内运行默认功能组合的 `./artisan route:list --json`，实际列出 8 条路由，包括 `GET|HEAD /up`。Windows 的三语站点构建通过，Chrome 在 `/` 和 `/docs/` 逐语从安装页导航至升级页，6 项通过。日志在 `target/tmp/rel-v01-wsl/lr06-upgrading-v030/`。发行间的升级和回滚验收归 REL-V01。

实现提交 `4c9113c701fc292f73244086c737d1d32449b284` 已推送到 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

## 应用骨架发布差异

| 提交 | 上游主题 | 状态 | 本地核对 |
| --- | --- | --- | --- |
| [`af5a71e6`](https://github.com/laravel/rust/commit/af5a71e6cc376e17101377af2498388d3012c1b6) | Return 404 for missing routes instead of 419 (#96) | 已等价，根应用真实 TCP 已验收 | [后备路由和 API 错误](#后备路由和-api-错误)。 |
| [`d70ae467`](https://github.com/laravel/rust/commit/d70ae46776432c30e4933d9b2eb38ae992a4cd23) | database id's should be an unsigned integer (#129) | 三库定向已验收 | [应用骨架用户主键](#应用骨架用户主键)。 |
| [`5cddf480`](https://github.com/laravel/rust/commit/5cddf480e045acc91d794481633e6a6551145753) | Check out text files with LF line endings (#126) | Windows Git 已验收 | [骨架检出与本地文件忽略](#骨架检出与本地文件忽略)。 |
| [`5e34c44c`](https://github.com/laravel/rust/commit/5e34c44c443fd4ffd2e69c4d0d56fe7ba090961b) | Fix latest call in agent skill example (#125) | 三库消费者已核对 | `Model::query_on` 的类型化 `latest` 显式接收排序列。另以 `latest`、`oldest` 的表达式与重置顺序核对真实数据。[排序消费者](rel-v01-msrv.md#rel-v01-16b3311bd-windows-consumers)。 |
| [`5d37e78c`](https://github.com/laravel/rust/commit/5d37e78cb282fb7617b5f41e691e01e066187bec) | Fix acting_as chaining order in testing-laravel-rust-apps skill (#118) | HTTP 消费者已核对 | 先构造 `TestRequest`，再链式调用 `acting_as`。`testing_request_identity` 覆盖原生和传统身份、重定向和独立请求。[当前 HTTP 消费者](rel-v01-msrv.md#rel-v01-16b3311bd-windows-consumers)。 |
| [`102518df`](https://github.com/laravel/rust/commit/102518df000ba2208077d7a97eb9369a894276a6) | Revise security vulnerability reporting process (#116) | 上游仓库专用 | 报告入口改为 Laravel Rust 仓库自己的安全政策。该提交只修改上游 README。 |
| [`2a5d2132`](https://github.com/laravel/rust/commit/2a5d2132cd7c325bf03c65df2d8365f98d4d6f3d) | Watch migrations and schema dumps in npm run dev (#111) | WSL2 开发进程已验收 | [开发进程与迁移监听](#开发进程与迁移监听)记录实际 npm、Artisan、HTTP 和 Vite 消费者。 |
| [`a34cc21e`](https://github.com/laravel/rust/commit/a34cc21edf8a6c8ddbebcad7e8aa8522d7e05c28) | Find the framework docs when the app is named laravel-rust (#108) | 应用及依赖别名已验收 | 从根应用的直接依赖定位框架。见[三语升级指南和骨架技能](#三语升级指南和骨架技能)。 |
| [`2a1c9028`](https://github.com/laravel/rust/commit/2a1c90281a04db562c24ebca8bfadf565c4dedbc) | Use a valid Tailwind shade for the documentation link (#106) | 浏览器已验收 | 开发文档链接的浅色和深色前景已核对。 |
| [`00a043a8`](https://github.com/laravel/rust/commit/00a043a8a1b213e648ad20d4b30cc67990c9af8e) | Fix agent skill examples that do not compile (#105) | 调度声明已验收 | 认证和 HTTP 测试示例仍待逐项复核。[声明式任务调度](#声明式任务调度)。 |
| [`53c0ea15`](https://github.com/laravel/rust/commit/53c0ea15446e62fa719844c8b0a7426e72fc8baa) | Guard Welcome WebGPU terrain against early unmount and init leaks (#107) | 不适用 | 固定发布骨架已移除 WebGPU 地形，本项目首页使用 CSS。 |
| [`b18bf91f`](https://github.com/laravel/rust/commit/b18bf91fba93decc00511d3e89de3e9dc859964a) | Declare migrations at module level in src/app.rs | 根应用定向已验收 | 根应用在 `database/migrations/mod.rs` 声明并由 `bootstrap/app.rs` 接入。[根应用模块级迁移声明](#根应用模块级迁移声明)。 |
| [`b44399df`](https://github.com/laravel/rust/commit/b44399dfe290d5cb36bc305a63a5e1b04ade07c6) | Add upgrading-laravel-rust agent skill | 源码升级技能已验收 | [三语升级指南和骨架技能](#三语升级指南和骨架技能)。 |
| [`46f28287`](https://github.com/laravel/rust/commit/46f28287150d7de2e8f39238d78473f697d6ed86) | Require laravel-rust 0.2 | 已核对依赖入口 | 上游应用更新注册表依赖。OpenRust 应用与框架同检出，Cargo 元数据已核对直接路径依赖。[骨架依赖核对](#三语升级指南和骨架技能)。 |
| [`3014aa6d`](https://github.com/laravel/rust/commit/3014aa6de24f4e9fdca2d032a42352b58302261c) | Use Node for docs-path skill script | Windows 与 WSL2 已验收 | [三语升级指南和骨架技能](#三语升级指南和骨架技能)。 |
| [`f2eaf784`](https://github.com/laravel/rust/commit/f2eaf7842a6619ba8df8a2d7d4795bf33aab0219) | Remove the Welcome card from the terrain shader's comment (#142) | 不适用 | 固定发布骨架已移除地形着色器。 |
| [`c0898899`](https://github.com/laravel/rust/commit/c089889973c7fb52d9c3579aac33d193c7dfece3) | Fix post creation in agent skill examples (#138) | 三库消费者已核对 | 当前示例采用模型字段、输入白名单与服务端显式字段。`validation_model_fill` 核对显式字段优先及数据库实际写入。[HTTP 填充消费者](rel-v01-msrv.md#rel-v01-16b3311bd-windows-consumers)。 |
| [`8ffff6ca`](https://github.com/laravel/rust/commit/8ffff6ca89ea592c4cc4afe086c0ae99715f9e10) | Ignore generated file-backed sessions (#135) | 现有规则已验收 | [骨架检出与本地文件忽略](#骨架检出与本地文件忽略)。 |
| [`1f0686d5`](https://github.com/laravel/rust/commit/1f0686d53a8ee50dceb6c6f858cf2a3d5909cd40) | Ignore .env variants, editor folders, and OS files | Windows Git 已验收 | [骨架检出与本地文件忽略](#骨架检出与本地文件忽略)。 |
| [`512cd521`](https://github.com/laravel/rust/commit/512cd521b257ad16b81d60acba84300e070cf78d) | Drop the fallback workarounds the framework now covers (#166) | WSL2 定向已验收 | Inertia 后备移除专用 CSRF 排除，根 API 使用框架的默认后备。见[后备路由和 API 错误验收](#后备路由和-api-错误)。 |
| [`bdd8da11`](https://github.com/laravel/rust/commit/bdd8da111d2c869d88f8a69e694fbeaa124cc75c) | Redesign welcome page with card layout and Rust hover animation | 已实现，HTTP 与浏览器验收通过 | [Inertia 欢迎页](#inertia-欢迎页)。 |
| [`43632260`](https://github.com/laravel/rust/commit/436322600d3171a138559a9b3f37b4893772dbb2) | Update users migration for unified db::Transaction (#178) | 三库 Artisan 已验收 | [迁移的 Transaction 回调](#迁移的-transaction-回调)。 |
| [`88696771`](https://github.com/laravel/rust/commit/886967714092eba5c145cb03e2dc47a7e132d901) | Give each checkout its own build directory (#176) | Windows 与 WSL2 已验收 | [分检出的 Cargo 构建目录](#分检出的-cargo-构建目录)。 |
| [`fbfe5334`](https://github.com/laravel/rust/commit/fbfe5334914f8dcb3808d6ca4233a80dc5bbc2a2) | Require laravel-rust 0.3 | 当前固定应用基线 | 上游应用更新注册表依赖。本项目使用同一检出的框架源码。[骨架依赖核对](#三语升级指南和骨架技能)。 |

### 声明式任务调度

基点 `4c91af2be377229de2c4259c04492f895db9f6c9`。`openrust::schedule::tasks` 注册已编译的同步定义函数，接收 `&mut Schedule` 和可选的 `&dyn Repository`。后者使用本地应用已装配的配置仓库。骨架复用已选的应用 crate 发现入口，Artisan 按所选 crate 顺序及函数路径收集，重复选择同一 crate 只登记一次。定义进入既有 Schedule 收集和验证流程，顺序位于路由显式注册之后、Builder 调度回调之前。继续核对 `Registrar::schedule`、跨子系统 `Registrar::discover`、携带配置的 Builder 签名及上游类型化回调。 [固定上游宏](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/macros/core/src/schedule.rs) · [固定上游消费者](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/tests/schedule.rs)

WSL2 Linux x86_64、Rust 1.95.0。守卫运行 `cargo test --locked --offline -p openrust-framework --test schedule_clock` 通过七项，另一个忽略项由追踪回归启动为子进程。测试覆盖两种签名、配置读取、重复发现、未选择 crate、显式回调顺序和实际运行。独立编译的根应用使用三语文档中的示例，`artisan schedule:list --json` 核对两条声明与频率，`artisan schedule:run` 执行读取最终配置的回调，`artisan schedule:test --name=inspire` 运行骨架命令。三语内容、站点构建和两种部署前缀的六项浏览器检查通过。日志在 `target/tmp/rel-v01-wsl/lr04-schedule-declarations/` 和 `target/tmp/rel-v01-wsl/lr02-route-stack/schedule-declarations-v030-docs.log`。

实现及验收提交 `1a08d105cf7a171eb20e5bb3558d289e1ec4aa5d` 已推送至 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### Provider 与 Builder 调度登记

基点 `caff70862cc49117ac3da7d929786287c88c3d60`。Provider 通过现有的 `Application::register_services` 调用 `Registrar::schedule`。启动时先收集 Provider 任务，再发现应用 crate 的调度声明，最后以已装配的配置仓库调用两参数 `ApplicationBuilder::with_schedule`。原先单参数、返回 `Result` 的调用迁移至 `with_schedule_fallible`，继续在 Artisan 命令登记时传播配置错误。各入口归入同一份应用调度，现有路由式登记继续经过 Artisan 验证。聚合 `Registrar::discover` 和类型化调度回调仍待验收。 [固定上游 Registrar](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/src/container/registrar.rs#L389) · [固定上游 Builder](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/src/foundation/mod.rs#L717)

WSL2 Linux x86_64、Rust 1.95.0。三个框架测试套件 `schedule_clock`、`alignment_services` 和 `workflow_store` 共通过 46 项，包括独立 SQLite Artisan Worker。独立骨架的 `artisan schedule:list --json` 与 `artisan schedule:run` 确认 Provider、发现、Builder 和可失败回调的顺序。可失败登记报错时，独立进程以非零状态退出并显示原因。三语调度和升级指南通过站点构建及两种部署前缀的 12 项浏览器检查。

最低工具链构建内容审核、Webhook 客户端与服务端、New Relic 的组合时，内容审核的异步布局触及编译查询深度上限。内容审核包将编译上限设为 256 后重建通过。三个独立扩展夹具均由 `artisan schedule:list --json` 列出任务。SQLite 配合数据库队列和 Docker Redis 队列，分别通过 Scheduler、HTTP、租约竞争和独立审核 Worker 验收。该 WSL2 调试进程在默认栈限制下溢出，`ulimit -s 16384` 复验通过，生产构建栈行为归 REL-V01。AI 网关的 `openai_cost_pull_retries_a_day_and_imports_corrections` 通过，覆盖迁移后的 Builder 登记和本地模拟账务请求。日志位于 `target/tmp/rel-v01-wsl/lr04-schedule-declarations/`。

实现及验收提交 `d5cb0999694a9eeca7d12f3131ed9107416ee313` 已推送至 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### 聚合 Registrar 发现

以 `d17feba353e6ac26501dcb61208b3e2e8dcca2dc` 为基点。`Registrar::discover` 按 crate 收集已链接的服务工厂、事件监听器、声明式 Artisan 命令和调度任务。Provider 发现与 Builder 提供的应用发现共用应用级登记记录。套件 Seeder 继续使用既有独立入口。Artisan 宏接收位置命令名和 Clap 的 `name = ...`，把声明式参数交给 Clap，并通过应用容器解析 `Inject<T>` 和 `Section<T>`。本批范围为异步命令函数，命令结构体 `impl` 属性、按类型调用及调度回调的类型化签名仍待核对。 [固定上游 Registrar](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/src/container/registrar.rs#L678) · [固定上游 Artisan](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/console.md)

WSL2 Linux x86_64、Rust 1.95.0。构建守卫执行 `cargo test --locked --offline -p openrust -p openrust-framework --test container_registrar --test service_discovery --test service_discovery_conflict --test schedule_clock`，13 项通过。通过应用 HTTP 内核派发事件并解析服务，通过 Artisan 验证 CLI 别名、类型校验、命令选项、退出状态和调度执行。覆盖同一应用重复发现、未启用 crate 的第二个应用和重复工厂的失败路径。一个调度追踪夹具由其上层测试启动为子进程。三语文档通过内容检查、站点构建及两个部署前缀共 12 项浏览器检查。Rust 改动通过定向 `rustfmt --check` 和 `git diff --check`。

独立骨架二进制编译三语文档中的命令示例，实际 Artisan 进程通过名称、选项、帮助、非法参数退出以及 `&Application` 和 `Section<T>` 注入验收。全仓品牌检查仍报告已有条目，涉及本批文件的三处报告与基点逐行一致。日志在 `target/tmp/rel-v01-wsl/lr04-schedule-declarations/discovery-*-verified.log` 与 `target/tmp/rel-v01-wsl/lr02-route-stack/registrar-discovery-v030-docs-verified.log`。原生 macOS 和发布组合归 REL-V01。

实现及验收提交 `5dd887497138d3d48a759f6f9bbeb380257011e4` 已推送至 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### 类型化调度回调

固定上游在 `Schedule::call` 接收可重复执行的异步函数和闭包，以 `Inject<T>` 和 `Section<T>` 注入参数。OpenRust 现有同名方法给闭包传入 `&Application` 和 `&mut Output`，已在框架、骨架和 Telescope 测试中使用。迁移把原有签名保留为 `call_with_output`，将类型化签名放到 `call`。现有 `container::Callback` 是 `Application::call` 的显式参数描述，可在认证、Webhook 和配置消费者中看到。类型化 trait 使用 `container::TypedCallback`，避免破坏这一独立契约。调度钩子、队列任务和类型化命令另有对应公开签名。 [固定上游调度](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/schedule/src/schedule/mod.rs#L179)

以 `9848f17e24655e5d030f5400e9c871c9cb2b87cc` 为基点，在 WSL2 Linux x86_64 用 Rust 1.95.0 通过构建守卫运行 `cargo test --locked --offline -p openrust -p openrust-framework --test container_registrar --test scheduling --test schedule_clock`，32 项通过。类型化用例覆盖异步闭包、函数路径、重复执行、服务与配置注入及缺少绑定时登记失败。两个事件顺序用例发现 Rust 测试运行器把夹具名称置于首行，改用简洁输出格式后通过。另用 Docker Redis 运行两项互斥及协调回归，Telescope 通过四项调度用例。

独立骨架二进制编译三语示例，通过 `artisan schedule:list --json` 与 `artisan schedule:test --name=typed-probe` 验证任务登记和配置注入。Worker 夹具的 Artisan 实际执行迁移后的 `call_with_output` 并写出完成标记。三语调度与升级文档通过内容检查、站点构建和两个部署前缀的 12 项浏览器检查。Rust 改动通过定向 `rustfmt --check`，差异通过 `git diff --check`。日志在 `target/tmp/rel-v01-wsl/lr04-schedule-declarations/typed-callback-*.log` 和 `target/tmp/rel-v01-wsl/lr02-route-stack/typed-schedule-callback-v030-docs.log`。原生 macOS 和最终发布组合归 REL-V01。

实现及验收提交 `eda6a02deff5d3c72d31267491c2607a73b8b656` 已推送至 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### 类型化调度钩子

以 `9f80d3af421098c17c9a4987ead27339b71a8e41` 为基点。固定上游的 `before` 接收类型化异步回调，`after`、`on_success` 和 `on_failure` 接收 `Event<TaskResult>` 监听器。现有钩子的应用及输出流签名迁移到对应的 `_io` 方法，三参数输出字节钩子维持 `*_with_output` 契约。任务结果以实际退出状态、错误、耗时和已配置输出文件构造。 [固定上游钩子](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/scheduling.md#task-hooks)

WSL2 Linux x86_64、Rust 1.95.0。构建守卫运行 `cargo test --locked --offline -p openrust -p openrust-framework -p openrust-telescope --test schedule_clock --test scheduling --test provider`，调度 30 项和 Telescope 38 项通过。Docker Redis 实际覆盖互斥、选举、清理与中断。新增回归覆盖注入、前置失败、任务 panic、非零退出、输出文件读取及完成钩子失败后的顺序。独立骨架编译三语示例，真实 `artisan schedule:test --name=inspire` 运行完成钩子并逐字节比对输出文件。嵌套 Artisan 初次在 WSL 默认进程栈上溢出，将被调命令的异步状态放在堆上后，同一默认栈复跑通过。

三语文档通过内容检查、站点构建及两种部署前缀的 12 项浏览器检查。已核对隔离快照与本批源码，定向 `rustfmt --check` 和 `git diff --check` 通过。日志在 `target/tmp/rel-v01-wsl/lr04-schedule-declarations/typed-hooks-final-*.log` 和 `target/tmp/rel-v01-wsl/lr02-route-stack/typed-schedule-hooks-v030-docs.log`。后台钩子的耗时按所在进程记录，最终平台和组合仍归 REL-V01。

实现及验收提交 `0c1ca75e736f69f51f59b9526ef1256067bcac72` 已推送至 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### 类型化调度队列任务

以 `b7b6b0d57ea5819bf5c09a05ea7a22459762766c` 为基点。固定上游的 `Schedule::job` 接收 `Job` 实例，每次运行重新派发，并通过 `on_queue` 和 `on_connection` 覆盖默认路由。现有三参数载荷入口改为 `job_payload`，已用的 Artisan 和 Telescope 夹具随调用方迁移。 [固定上游队列调度](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/scheduling.md#scheduling-queued-jobs)

WSL2 Linux x86_64、Rust 1.95.0。在构建守卫下运行 `cargo test --locked --offline -p openrust -p openrust-framework -p openrust-telescope --test typed_queue_job --test scheduling --test provider`，50 项类型化队列、21 项调度和 38 项 Telescope 回归通过。覆盖任务默认队列、显式路由、缺失连接、非队列任务拒绝路由覆盖及每次派发产生独立 ID。

使用独立骨架编译三语示例，SQLite、本机 Docker PostgreSQL、MySQL 和 Redis 各运行两次 `artisan schedule:run`，随后由独立 `artisan queue:work` 消费。四个后端均确认仅 Worker 执行处理器、实际连接和队列正确、任务数据一致且 ID 不重复。Docker 调度回归另覆盖 Redis 锁。三语内容、站点构建及两种前缀的 12 项浏览器检查通过。验收日志在 `target/tmp/rel-v01-wsl/lr04-schedule-declarations/typed-jobs-*.log` 与 `target/tmp/rel-v01-wsl/lr02-route-stack/typed-schedule-jobs-v030-docs.log`。最终平台和组合归 REL-V01。

实现及验收提交 `a74488d3723714278ed12473d70511fa77283fdb` 已推送至 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### 调度命令与字面参数

以 `2f369d7023e0910a92a2fcecc2de32fbdec68dcb` 为基点。固定上游的 `command` 解析命令行并校验命令登记，`exec` 接收可执行程序，`args` 逐项追加字面参数，`shell` 显式启用系统 Shell。OpenRust 旧有 `command(name, args)` 调用迁移至 `command_args` 或新入口，原有 `exec(program, args)` 调用迁移到 `exec(program).args(args)`。 [固定上游调度命令](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/scheduling.md#scheduling-commands-and-programs)

WSL2 Linux x86_64、Rust 1.95.0。构建守卫运行 `cargo test --locked --offline -p openrust -p openrust-framework -p openrust-telescope --test schedule_clock --test scheduling --test alignment_services --test workflow_store --test provider`，108 项通过，含 Docker Redis 调度锁和独立工作流 Worker。真实骨架的 `schedule:list --json` 与 `schedule:run` 确认 Artisan 子进程 PID 与调度进程不同，引号、字面 `$HOME` 和外部程序实参完整传入，显式 Shell 重定向成功。未闭合引号、未知命令、递归调度和给 Shell 追加参数的失败路径均已验收。三语站点内容、构建和两种部署前缀的 12 项浏览器检查通过。日志在 `target/tmp/rel-v01-wsl/lr04-schedule-declarations/schedule-command-*.log` 和 `target/tmp/rel-v01-wsl/lr02-route-stack/schedule-command-v030-docs.log`。

同时编译 New Relic、Webhook 客户端及服务端和 AI 网关消费者。New Relic 与 Webhook 通过实际 `artisan schedule:list --json` 验证迁移后的登记，AI 网关的 `openai_cost_pull_retries_a_day_and_imports_corrections` 通过本地模拟账务服务验收。首次扩展链接时 WSL 构建卷空间耗尽，锁定 Cargo 构建目录并移除已闲置的历史调试测试二进制后重试通过。定向 `rustfmt --check` 与 `git diff --check` 通过。原生 Windows Shell 与最终平台和组合归 REL-V01。

实现及验收提交 `b3a52345d2260419151b2e8acb52cdbb1a592579` 已推送至 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### 类型化调度过滤条件

以 `97b1384b5db5b22ae28a61b20fc4b2218912ba78` 为基点。固定上游的 `when`、`skip` 接收可注入的异步谓词，返回 `bool` 或应用 `Result<bool>`。现有接收 `&Application` 的同步谓词迁移至 `when_app`、`skip_app`。类型化条件沿用调度回调的依赖解析及启动校验。在窗口校验后先执行 `when`，再执行 `skip`。 [固定上游调度过滤条件](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/schedule/src/schedule/task.rs#L303)

WSL2 Linux x86_64、Rust 1.95.0。在构建守卫下运行 `cargo test --locked --offline -p openrust -p openrust-framework -p openrust-telescope --test schedule_clock --test scheduling --test provider`，70 项通过。回归覆盖任务和调度组的注入条件、时间窗口、条件短路、缺少服务时登记失败，以及条件报错或 panic 后继续运行其他任务。独立骨架的 `artisan schedule:list --json` 与 `artisan schedule:run` 验证配置注入、跳过动作和失败报告，后续任务写出完成标记。Docker Redis 调度协调和 Telescope 消费者、三语站点内容和两种部署前缀的 12 项浏览器检查均已通过。日志在 `target/tmp/rel-v01-wsl/lr04-schedule-declarations/schedule-filter-*.log` 与 `target/tmp/rel-v01-wsl/lr02-route-stack/schedule-filter-v030-docs.log`。

实现及验收提交 `5824334b376d81b8cfe0470f2dab3118545e3911` 已推送至 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### 调度并发与阻塞任务

以 `e92d362f8a76fa73d2c64455e42260a06c711810` 为基点。固定上游按登记顺序启动到期任务，默认允许并发。`blocking` 让后续任务等待该任务及钩子结束，已经启动的任务继续运行。同一项子分钟任务在上次运行结束前跳过到期的重复机会。原有顺序依赖可通过 `blocking` 显式表达。 [固定上游调度运行机制](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/schedule/src/schedule/commands.rs#L147)

WSL2 Linux x86_64、Rust 1.95.0。在构建守卫下运行 `cargo test --locked --offline --no-fail-fast -p openrust -p openrust-framework -p openrust-telescope --test schedule_clock --test scheduling --test provider`，72 项通过，4 项标记忽略，其中 3 项由独立进程夹具调用，1 项需要单独的 Telescope Redis 配置。实测覆盖调度组继承、子分钟任务跳过重复触发并在截止后完成、Docker Redis 多进程互斥和中断，以及 `schedule:work` 收到 SIGTERM 后等待在途任务。独立骨架执行 `main artisan schedule:list --json` 和 `main artisan schedule:run`，以任务标记确认登记顺序、并发、成功钩子结束后放行以及任务全部结束。三语站点构建和两种部署前缀的 12 项浏览器检查通过。日志在 `target/tmp/rel-v01-wsl/lr04-schedule-declarations/schedule-blocking-*.log` 和 `target/tmp/rel-v01-wsl/lr02-route-stack/schedule-blocking-v030-docs.log`。

退出状态与常驻进程见[调度退出状态与每分钟进程](#调度退出状态与每分钟进程)。macOS、Windows 原生和最终交付组合随 REL-V01 复验。

实现及验收提交 `17be063aabbb2a05bf26ef292f97992bc2d32341` 已推送至 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### 调度退出状态与每分钟进程

以 `51ca276202e2cba5e2c1de313865cdb6a3ac38cf` 为基点。`schedule:run` 处理仍到期的任务后汇总失败状态，失败返回 1，全部成功或正常跳过返回 0。新增 `--silent-when-idle`，既有 `--whisper` 作为别名。独立 `schedule:work` 在每个分钟边界启动新的 Artisan 子进程，允许前一轮尚未结束，收到终止信号后等待已启动的子进程。进程内的测试入口提示使用 `schedule:run`。应用统一运行器沿用现有同进程生命周期。同级旧版工作树不存在，`origin/v0.x` 的 `6d1a81924451e15f595f68c8dfb520ad6d6c44cf` 只有 Artisan 转发用例引用调度命令。 [固定上游失败退出码](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/schedule/src/schedule/commands.rs#L200-L256) · [固定上游常驻调度](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/schedule/src/schedule/commands.rs#L637-L692)

WSL2 Linux x86_64、Rust 1.95.0，在构建守卫下执行 `cargo test --locked --offline --no-fail-fast -p openrust -p openrust-framework -p openrust-telescope --test schedule_clock --test scheduling --test typed_queue_job --test provider`，修正 Telescope 的旧退出码断言后重跑 `--test provider`。四组共 122 项通过，5 项为子进程夹具，1 项单独的 Telescope Redis 命令测试未运行。真实 Artisan 模拟任务失败后确认退出码 1 和后续任务标记。连续三个分钟边界核对了独立子进程 PID，首轮失败后仍启动后两轮，发送 SIGTERM 后等待两轮完成。独立启动应用统一运行器，核对任务 PID 与应用相同，并在 SIGTERM 后确认在途任务完成、后续任务停止启动。Docker Redis 调度协调及三语站点构建与两种部署前缀的 12 项浏览器检查通过。日志在 `target/tmp/rel-v01-wsl/lr04-schedule-declarations/schedule-runtime-*.log` 与 `target/tmp/rel-v01-wsl/lr02-route-stack/schedule-runtime-v030-docs.log`。macOS、Windows 原生和最终发布平台组合列入 REL-V01。

实现及验收提交 `9ca7c8d7a05fc12992c28d58819a0fce1984d46e` 已推送至 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### Inertia 欢迎页

基点 `f9819094500d442c028eac7d31cf8f1d627b5e0a`。按固定 Laravel Rust v0.3.0 骨架核对 `GET /`、Inertia 属性和生产 SSR。OpenRust 在 `INERTIA_HOME=true` 时显示响应式卡片、框架版本及本地化的开发文档、源码和部署入口。文档链接使用已有语言映射，缺少对应译本时指向英文版。上游以晶格图案表现氧化动画，OpenRust 的 Rust 字样采用 CSS 悬停和键盘焦点反馈，并遵循减少动态效果设置。默认首页继续由 Blade 提供。 [固定骨架欢迎页](https://github.com/laravel/rust/blob/fbfe5334914f8dcb3808d6ca4233a80dc5bbc2a2/resources/js/pages/Welcome.tsx)

WSL2 Linux x86_64、Rust 1.95.0，构建守卫运行 `cargo test --locked --offline -p openrust --features inertia --test starter_testing --test welcome`，43 项通过。Blade 旧夹具按实际请求提供符合生产校验的 Host，HTTPS Cookie 夹具配置对应的应用域名。Node 24.15.0 的 `npm run types:check` 和 `npm run build:ssr` 通过。实际 TCP 和 Edge 核验英文桌面、两种中文移动布局和阿拉伯语从右到左布局，覆盖链接、版本、浅色和深色、减少动态效果、Inertia JSON 及 SSR 渲染器退出后的客户端回退。三语文档通过站点构建和两种部署前缀共六项浏览器检查。日志位于 `target/tmp/rel-v01-wsl/lr01-inertia-skeleton/`，文档日志为 `target/tmp/rel-v01-wsl/lr02-route-stack/inertia-welcome-v030-docs.log`。最终平台和交付组合归 REL-V01。

实现及验收提交 `c7ec7d3b7f23e043c0b6fc2ce6ad580955136af2` 已推送至 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### 应用骨架用户主键

基于 OpenRust `b91a866c9b007f8c8a98972dde7cec059c3af12f` 对照骨架 `d70ae467`。根应用 `User.id` 和派生的 `Model::Key` 采用 `u64`。上游改动涉及 Rust 模型和技能示例。OpenRust 的骨架没有对应的上游技能文件，现有用户表迁移继续使用 `table.id()`，认证及验证标识读取实际数据库值。三语升级指南说明采用骨架模型时引用主键的类型及有符号输入的转换。 [固定上游改动](https://github.com/laravel/rust/commit/d70ae46776432c30e4933d9b2eb38ae992a4cd23)

WSL2 Linux x86_64、Rust 1.95.0，在构建守卫下运行 `cargo test --locked --offline -p openrust --test email_verification_persistence --test starter_testing`，SQLite 四项通过。Docker PostgreSQL 18.7 和 MySQL 8.4.13 分别执行一项根模型用例。用例覆盖具名带前缀连接上的 `find(u64)`、不存在的主键、认证和验证标识一致、条件更新、过期邮箱、缺失记录与数据库错误。应用默认配置实测 HTTP 健康页和 Artisan 迁移状态。WSL2 的 `cargo fmt --all --check`、三语文档内容检查、Windows 站点构建及两种部署路径共六项浏览器检查通过。

同一命令加 `--features inertia,sanctum,fortify` 后五项通过，包括实际应用的 Inertia 首页和后备页。扩大回归时，`auth_models` 三项模型注册测试和 `password_reset_http` 两项 HTTP 测试失败。将隔离源码的模型恢复到基点的 `i64` 后，逐项复现相同失败。认证套件仍待排查。验收和基线复跑日志使用 `target/tmp/rel-v01-wsl/lr02-route-stack/skeleton-user-key-v030-` 前缀。

严格工作区 Clippy 在本批未改动的框架代码报出两项迭代器转换、一项枚举大小差异和一项迁移单元测试的 `PoolGroup` 类型错误。

实现及验收提交 `def6962cebfc8b49a5ce56be71f40e0f668b644b` 已推送至 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### Eloquent 令牌守卫读取存储列

以 OpenRust `37c83f8bada6ffc0b615c8fd17adc6c8b3b31f3e` 为基点。固定 Rust 文档通过 `RequestGuard` 示范令牌认证，固定 PHP 的内建令牌守卫通过配置列查询。OpenRust 在 Eloquent 的默认模型投影追加守卫所需的列，复用原来的常量时间比较，并在序列化该守卫返回的模型时隐藏令牌列。 [固定 Rust 认证文档](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/authentication.md#stateless-authentication) · [固定 PHP 令牌守卫](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Auth/TokenGuard.php)

WSL2 Linux x86_64、Rust 1.95.0，经构建守卫运行 `cargo test --locked --offline -p openrust --test password_reset_http --test email_verification_persistence`。SQLite 的模型持久化及两项实际 TCP 用例通过，覆盖密码重置、链接验证、邮箱修改、一次性事件和无效认证。Docker MySQL 8.4.13 以 `REQUIRE_VERIFY_MYSQL=1` 实跑邮箱修改与验证用例，一项通过。真实提供器的序列化断言通过。邮件在内存传输中验收。三语站点构建和六项浏览器检查通过。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/eloquent-token-projection-v030-`。模型类注册的三项失败仍开放。

实现及验收提交 `46ab91a8c4289389efc09a00cbac73c162d4e3ea` 已推送至 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### 应用认证模型的类注册

以 OpenRust `08d8cd942cbe5a6ec2ab9883998da5bc85c650a8` 为基点。诊断用例显示集成测试把源码模型和根应用的已编译模型都注册为 `app::models::User`。框架正确拒绝重名类。独立测试模型改用 `fixture::StockUser`，实际应用从 `app::testing::configure()` 验证正式类名。缓存绕过加载器、启动早期构建提供器、应用隔离和冲突拒绝均有回归覆盖。

WSL2 Linux x86_64、Rust 1.95.0，在构建守卫中执行 `cargo test --locked --offline -p openrust --test auth_models --test starter_testing`。四项 SQLite 认证、三项实际骨架测试通过。Docker PostgreSQL 18.7 与 MySQL 8.4.13 各实跑一项自定义模型认证。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/auth-model-registration-v030-`。

实现及验收提交 `fb412888b4423ab86de8d8d912ce6cbcbb92608e` 已推送至 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### 数据库驱动与迁移检查

以 OpenRust `cb8187be00766109b325292956ba8f7b77100ff0` 为基点。原生 SQLite 直接使用 rusqlite 0.43 返回的列迭代器。MySQL 测试槽的 SQLx 管理选项使用间接存储。PostgreSQL 迁移单元测试从写池组读取迁移实际选用的末尾端点，在默认原生驱动和显式 SQLx 模式分别验目标库、主机、端口、用户名和 TLS 设置。 [rusqlite 0.43 API](https://docs.rs/rusqlite/0.43.0/rusqlite/struct.Statement.html)

WSL2 Linux x86_64、Rust 和 Cargo 1.95.0。构建守卫执行 `cargo test --locked --offline -p openrust-framework --lib database::migrations::database_creation::tests`，两项通过。编译 `migrations`、`testing_mysql_slots` 和 `database_typed_query` 后，SQLite 三项、Docker PostgreSQL 18.7 两项和 MySQL 8.4.13 三项通过。PostgreSQL 两种驱动均实测 Artisan 建库和快照恢复。MySQL 实测缺库审批、受限用户的建库拒绝及双驱动的测试槽重用。首次 MySQL 运行缺少受限用户，补齐与既有验收相同的权限夹具后通过。格式和 Git 差异检查通过。

`cargo clippy --workspace --all-targets --locked --offline -- -D warnings` 已通过原先四项报错的位置，随后在 `openrust-ai` 的 `conversations` 和 `tools` 测试触及 Rust 1.95 的编译查询递归深度限制。全工作区严格 Clippy 仍开放。验收日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/database-checks-v030-`。

实现及验收提交 `ac4df9333d9014634326e7d342f49156d1e53f88` 已推送至 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### 骨架检出与本地文件忽略

以 OpenRust `d10bcf4fe8fe09db5e0edf15d9d0cf5b388a51a1` 核对骨架的文本属性、文件会话和本地环境规则。补齐 CSS、HTML、Rust diff 属性及缺少的本地工具目录。文件会话和 Vite 输出复用现有目录级规则，Windows 批处理使用既有 CRLF 例外。

Windows Git 以 `core.autocrlf=true` 实际检出五个文件，逐字节验证四个文本文件为 LF，`artisan.bat` 为 CRLF。`git check-ignore` 核对十七个应忽略和五个可跟踪路径，并以 `git check-attr` 验证四个 diff 属性。三语贡献指南通过站点构建和两种部署前缀的六项浏览器检查。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/skeleton-git-v030-`。

实现及验收提交 `bbcee2c9f27d23b206eefcc6fcb17d213d08d415` 已推送至 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### 循环模型关系的 Send 和 Sync

以 OpenRust `28142aeec095df788479e50f6bb8f980bd811fb0` 核对固定上游。声明式单条和集合关系字段直接使用关联负载已具备的 `Send + Sync` 约束，避免编译器逐个展开循环模型的字段。已有 `OneFieldRow` 和 `ManyFieldRows` 约束覆盖普通关联和类型化中间表负载，`FieldAggregates` 另作编译期断言。多态所属字段的深层类型图单独跟踪。 [固定上游实现](https://github.com/laravel/rust-framework/commit/8a64edbd68605a60de031522f34c0ac6fd6a102e)

WSL2 Linux x86_64、Rust 1.95.0，二十个模型形成含单条和集合字段的循环关系。以相同的 96 级递归限制执行 `cargo check --locked --offline -p openrust-framework --test model_relation_cycles`，基点复现 E0275，候选通过。最终测试使用默认递归限制执行 `cargo test --locked --offline -p openrust-framework --test model_relation_cycles --test database_typed_eager --no-run` 后运行用例。循环模型一项、SQLite 两项、Docker PostgreSQL 18.7 两项和 MySQL 8.4.13 一项通过，覆盖预加载、实际 HTTP 和独立 Artisan。三语指南完成站点构建与两种部署前缀的六项浏览器检查。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/model-relation-cycles-v030-`。

实现及验收提交 `0bfcadc8a3264c3bf4d47ee655927afc4811ecfa` 已推送至 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### 循环多态所属字段

以 OpenRust `11797486db767a09638c3c394b7523eb84afc1e0` 为基点。上游直接用多态值的约束推导字段的线程安全。OpenRust 直接在 `MorphTo<T>` 上使用与原结构推导等价的独立 `T: Send` 和 `T: Sync` 约束，减少嵌套存储的递归展开。声明宏中的 `#[morph]` 同时验证生成变量的作用域。 [固定上游改动](https://github.com/laravel/rust-framework/commit/8a64edbd68605a60de031522f34c0ac6fd6a102e)

WSL2 Linux x86_64、Rust 1.95.0。含十六个模型的环同时使用必填及可选 `MorphTo`。构建守卫执行 `cargo check --locked --offline -p openrust-framework --test model_morph_cycles`，基点出现 E0275 以及宏局部变量解析错误，候选通过。执行 `cargo test --locked --offline -p openrust-framework --test model_morph_cycles --test database_typed_eager --no-run` 后，循环模型一项、SQLite 两项、Docker PostgreSQL 18.7 两项和 MySQL 8.4.13 一项通过，覆盖真实 HTTP 和独立 Artisan。三语关系指南通过站点构建及两种前缀的六项浏览器检查。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/model-morph-cycles-v030-`。

实现及验收提交 `e26fa4365d1ac22499a04966aa0f1c3be3c656d9` 已推送至 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### 循环多对多关系

以 OpenRust `c5966b38ab8daf4040da02262f1f3e2075c67932` 为基点。固定上游先把线程安全约束移到关系填充位置，再以 `Model` 和关联负载的约束为依据实现关系字段的 `Send` 和 `Sync`。OpenRust 的 `ManyFieldRows<R>` 约束已通过 `Model`、`RelatedCollection` 与 `JoinedCollection` 覆盖普通和类型化中间表，字段的显式实现见[循环模型关系](#循环模型关系的-send-和-sync)。本轮加入同时含两种多对多字段及反向单条关系的八模型循环回归。 [固定上游变更](https://github.com/laravel/rust-framework/commit/79b28182b09e0e64c883181cfb28ee8d0b200118)

WSL2 Linux x86_64、Rust 1.95.0，构建守卫运行 `cargo test --locked --offline -p openrust-framework --test model_join_cycles --test database_typed_eager --no-run`。默认递归限制下八模型和两种多对多字段的线程安全断言通过。SQLite 两项、Docker PostgreSQL 18.7 两项、MySQL 8.4.13 一项通过，覆盖实际预加载、HTTP 及独立 Artisan。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/model-join-cycles-v030-`。

验收提交 `cea30f26cbb6a0d11c9b48c74a4b2edde2631c53` 已推送至 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### 周期任务和工作流跨度

以 OpenRust `e9307aad2ef5f21b6449e402f9a6391eb4d3a2e7` 为基点。对照固定上游的 Tick 执行、工作流推进和步骤尝试。周期任务沿用注册名称或回调类型。工作流推进使用注册名称，步骤尝试使用声明的步骤名称。实际执行期间开放 `sentry.name` 和 `sentry.op`，收集器可从 `tracing` 读取，命名无需启用扩展。 [固定上游改动](https://github.com/laravel/rust-framework/commit/fd92a5b76dab25a47380cf17b54190d990d608be)

WSL2 Linux x86_64、Rust 1.95.0，构建守卫运行 `cargo test --locked --offline -p openrust-framework --test workflow_store --test task_api`，SQLite 通过 28 项，四个独立进程夹具由消费者调用。Docker PostgreSQL 18.7 和 MySQL 8.4.13 分别通过同一个 `tick_and_artisan_workflow_spans_expose_sentry_names`。独立进程的订阅器捕获成功与失败周期任务、工作流推进、成功与失败步骤的跨度字段，实际 Artisan Worker 的等待与失败状态均符合断言。三语日志指南通过站点构建与两种部署前缀的六项浏览器检查。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/workflow-spans-v030-`。

同一上游提交中的其他进展见[数据库查询跨度](#数据库查询跨度)、[缓存仓储跨度](#缓存仓储跨度)、[出站 HTTP 跨度](#出站-http-跨度)、[HTTP 请求跨度](#http-请求跨度)、[队列任务跨度](#队列任务跨度)和[Artisan 与调度任务跨度](#artisan-与调度任务跨度)。Redis 原生命令、通知及日志和 OpenTelemetry 导出过滤仍待核对。验收范围为应用内 `tracing` 字段，外部 Sentry 接收随实际集成复验。

实现及验收提交 `37703fc5e3307d928f32e522032ed4c6081db071` 已推送至 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### HTTP 请求跨度

以 OpenRust `34cbef41fc64aaa954fa634142c6f0494f48c7b8` 为基点。HTTP Kernel 在处理请求时建立跨度，路由表直接更新该请求的跨度，兼容全局中间件创建的子跨度。名称使用生效的方法和配置路由模板，自定义方法折叠为 `HTTP`。已选中的后备路由使用后备模板，无实际匹配时使用方法名称。跨度携带响应状态，字段省略请求参数值和查询字符串。 [固定上游改动](https://github.com/laravel/rust-framework/commit/fd92a5b76dab25a47380cf17b54190d990d608be)

WSL2 Linux x86_64、Rust 1.95.0，经构建守卫运行 `cargo test --locked --offline -p openrust-framework --test api_prefix_boundary --test method_spoofing --test routing_methods`，共 10 项通过，订阅器夹具由独立进程执行。真实 TCP 覆盖正常路由、方法覆盖、自定义方法、405、命中后备的 404 及无路由匹配的 404。三语日志指南通过站点构建和两个部署前缀的六项浏览器检查。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/http-spans-v030-`。外部采集和导出过滤随实际集成复验。

实现及验收提交 `a8ed15c1934a866e43b8687cc848578ebdf602d2` 已推送至 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### 队列任务跨度

以 OpenRust `ae4d6aac3e5c1ed8cd85c8319fdfa174a9db4d9d` 为基点。固定上游在队列载荷执行时用任务注册名称和 `queue.process` 标记跨度。OpenRust 在同步派发、普通 Worker 和隔离子进程共用的处理器注册表入口创建跨度，记录连接、队列与尝试次数，返回错误时记录 `otel.status_code=ERROR`，省略任务参数和错误文本。旧版队列 Worker 测试提供持久化、失败与重试的消费者参考。 [固定上游改动](https://github.com/laravel/rust-framework/commit/fd92a5b76dab25a47380cf17b54190d990d608be)

WSL2 Linux x86_64、Rust 1.95.0，经构建守卫运行 `cargo test --locked --offline -p openrust-framework --test workflow_store --test task_api`，SQLite 通过 28 项，独立进程夹具由实际消费者调用。Docker PostgreSQL 18.7、MySQL 8.4.13 及 Redis 8.12.0 分别运行 `tick_queue_and_workflow_spans_expose_sentry_names`，覆盖同步派发和实际 Artisan Worker 中成功与失败任务的跨度字段。三语日志指南通过站点构建及两种部署前缀的六项浏览器检查。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/queue-spans-v030-`。独立硬超时子进程的导出和外部采集仍待验收。

实现及验收提交 `9599a19ffd7f2c4a57dfe4eaa8b659105f57b2f2` 已推送至 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### Artisan 与调度任务跨度

以 OpenRust `2527f823e514e65379090ec911579cf28c09cc58` 为基点。Artisan 在实际命令执行中使用注册名和 `console.command`，保留退出码并标记失败。调度使用任务配置的名称及 `schedule.task`。无名称的命令或可执行任务取首个参数作为名称，省略其余参数。旧版调度回归中的锁及独立进程边界沿用实际消费者核对。 [固定上游改动](https://github.com/laravel/rust-framework/commit/fd92a5b76dab25a47380cf17b54190d990d608be)

WSL2 Linux x86_64、Rust 1.95.0，经构建守卫运行 `cargo test --locked --offline -p openrust-framework --test console_artisan_exit_codes --test console_artisan_nested_call --test schedule_clock`，15 项通过，独立 Artisan 和追踪订阅器夹具由父测试执行。覆盖实际 HTTP 嵌套命令、三语错误、非零退出、失败回调、过滤跳过和 `schedule:test`。补齐两个旧 Artisan 夹具的应用语言配置。修复 `schedule:list` 对未开启互斥的任务查询锁，1970 年前时钟和亚分钟任务通过回归。另执行 `--test scheduling` 的 `artisan_runs_due_tasks_and_reports_failures_without_stopping_the_schedule` 及 `artisan_clears_redis_schedule_mutexes_for_registered_tasks`，独立 Artisan 和 Docker Redis 8.12.0 验收通过。三语日志指南通过站点构建和两种前缀的六项浏览器检查。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/console-spans-v030-`。

长驻命令及后台调度子进程见[长驻 Artisan 命令跨度](#长驻-artisan-命令跨度)和[后台调度子进程跨度](#后台调度子进程跨度)。

#### 长驻 Artisan 命令跨度

以 OpenRust `c6ab06ab5afd40c014f9c9bfb9d22dc2b38375c0` 为基点。固定上游的长驻标记使队列 Worker 和调度循环省略整次命令跨度。OpenRust 将标记放在现有命令定义与闭包注册入口，应用于 `queue:work`、`schedule:work` 和同为长驻循环的 `queue:listen`。队列作业和调度任务在各自入口建立跨度。旧分支没有等价的标记。 [固定上游命令派发](https://github.com/laravel/rust-framework/blob/fd92a5b76dab25a47380cf17b54190d990d608be/crates/console/src/console/mod.rs#L540-L560)

WSL2 Linux x86_64、Rust 1.95.0，通过构建守卫运行 `cargo test --locked --offline -p openrust --features new-relic --test new_relic_app --no-run` 及 `python3 -B tests/new_relic_acceptance.py <binary>`。SQLite 的实际 Artisan Worker 导出成功与失败作业、嵌套 Artisan 命令以及隔离执行跨度，收集器没有收到 `artisan queue:work`。实际 HTTP 与出站流、独立 Artisan、Worker 终止及恢复回归通过。三语日志指南通过站点构建和两种前缀的六项浏览器检查。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/long-command-spans-v030-`。

实现及验收提交 `cfa0121f6b22f0b19ba8bc1f47a09aa52c6f46fe` 已推送至 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

框架默认组合构建并运行 `schedule_clock`、`scheduling` 和 `console_artisan_exit_codes`，31 项通过。原生订阅器分别调用直接注册和门面注册的长驻闭包，核对命令实际输出且省略整程跨度。真实 `schedule:work` 在 SIGTERM 后完成在途任务并退出，普通 Artisan 的退出码和失败事件断言通过。

实现及验收提交 `625a067c931aa71d518d97bdcb901a52bd3bea0d` 已推送至 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

#### 后台调度子进程跨度

以 OpenRust `1e3f6f5dd391b76269ead216fa49a1a351060ea4` 为基点。终端 Artisan 命令从 `TRACEPARENT` 和 `TRACESTATE` 读取远程父上下文。调度器通过这两个变量向后台 `schedule:finish` 及外部可执行文件传递当前上下文。`schedule:run` 可以先结束，子进程在任务结束时分别记录调度跨度和命令退出码。观察器保留原有 `Operation::Command { name }`，新增携带远程父上下文的命令和调度任务操作。 [固定上游调度入口](https://github.com/laravel/rust-framework/blob/fd92a5b76dab25a47380cf17b54190d990d608be/crates/schedule/src/schedule/task.rs#L594-L622) · [固定上游进程上下文](https://github.com/laravel/rust-framework/blob/fd92a5b76dab25a47380cf17b54190d990d608be/crates/core/src/foundation/telemetry.rs#L61-L89)

WSL2 Linux x86_64、Rust 1.95.0。经构建守卫运行 `cargo test --locked --offline -p openrust --features new-relic --test new_relic_app --no-run` 和 `python3 -B tests/new_relic_acceptance.py <binary>`。实际 `schedule:run` 启动两个 `schedule:finish` 进程，释放测试门闩前收集器只收到父命令跨度，释放后核对同一追踪 ID、`TRACESTATE`、逐层父跨度和退出码 `0`／`7`。实际 HTTP、Artisan 和 SQLite Worker 的现有 OTLP 回归通过。框架默认组合的 `scheduling`、`schedule_clock`、`concurrency` 共 32 项通过，覆盖 Docker Redis 8.12.0 互斥和中断、sudo 切换用户、外部命令及独立工作进程。补齐并发 HTTP 夹具的应用语言后，该回归套件全部通过。Windows x86_64 的独立测试消费者直接调用 `CreateProcessW` 启动器，实测覆盖大小写不同的继承变量并传递 `APP_BASE_PATH`。三语日志指南通过站点构建及两种前缀的六项浏览器检查。Windows 完整发布制品与托管监控服务仍待发布复验。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/background-schedule-spans-v030-`。

实现提交 `dfed4d889c3d8f2da7c362bf1237606065585196` 已推送到 `origin/master`，并用 `git ls-remote origin refs/heads/master` 核实。

### 出站 HTTP 跨度

以 OpenRust `fc3c9ad7f4445d34d25438ca46f4c7f246fee72f` 为基点。固定上游在每次发送时以请求方法作为 Sentry 名称。OpenRust 复用入站方法的命名规则，在客户端传输入口记录 `http.client`、实际响应状态、失败标记及重发次序。沿用客户端按回调、重定向和重试实际发送的路径，字段省略 URL、请求头和正文。旧版客户端测试提供状态、重定向和重试的消费者参考。 [固定上游改动](https://github.com/laravel/rust-framework/commit/fd92a5b76dab25a47380cf17b54190d990d608be)

WSL2 Linux x86_64、Rust 1.95.0，经构建守卫运行 `cargo test --locked --offline -p openrust-framework --test http_client --test http_client_stream --test http_client_sink --test api_prefix_boundary`，47 项通过。独立进程订阅器通过实际 TCP 捕获 503 后重试、302 后跟随、204、自定义方法和断连，另覆盖 404 替身及敏感字段省略。三语日志指南通过站点构建和两种前缀的六项浏览器检查。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/client-spans-v030-`。流式响应的持续跨度、外部接收与导出过滤仍待验收。

实现及验收提交 `6edac2d898894e44948763520470e2d4a44aecb3` 已推送至 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### 缓存仓储跨度

以 OpenRust `2c9323c35eaa30a9775d8b74845a12c6bb5e5f96` 为基点。对照固定上游缓存仓储的五类操作名称，在仓储实际读写时记录 `sentry.name`、`sentry.op` 和存储名称。单键读记录命中，后端错误标记 `ERROR`，字段省略键和值。记忆化仓储命中跳过后端，缓存未命中和转交后端的写入由底层仓储记录。保留现有缓存事件、过期转换和写入流程。旧版记忆化消费者用于核对作用域边界。 [固定上游改动](https://github.com/laravel/rust-framework/commit/fd92a5b76dab25a47380cf17b54190d990d608be)

WSL2 Linux x86_64、Rust 1.95.0，经构建守卫运行 `cargo test --locked --offline -p openrust-framework --test cache_facade --test cache_memo`。默认文件存储运行环境执行 10 项门面测试与 1 项记忆化作用域测试。内存与 Docker Redis 8.12.0 分别运行 `cache_spans_describe_store_operations_without_keys_or_values`，验证后端操作、命中、错误和字段省略。另向 `redis_memoized_cache_expires_between_http_requests_and_worker_jobs` 注入独立 Redis 端口，验证实际 HTTP 和 Artisan Worker。补齐该 HTTP 夹具的默认语言。三语日志指南通过站点构建和两种前缀的六项浏览器检查。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/cache-spans-v030-`。

原生 Redis 命令、直接调用 Store 的内部路径、替换记忆化仓储底层 Store 后的埋点以及外部采集和导出过滤仍待核对。

实现及验收提交 `88e1c7a20872534c7f84e3286ce21032a36c0077` 已推送至 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### 数据库查询跨度

以 OpenRust `fe274144a251231000229c31ae84e5915efca393` 为基点。普通连接、类型化查询、事务和游标共用 SQL 观测入口。启用 DEBUG 级别数据库跨度时，以可识别的 SQL 操作和主表组成名称，识别失败时退回操作或数据库系统。字段省略 SQL 正文及绑定值。保留可选观测扩展的原有输入。旧版查询构建器消费者用于核对表名和实际执行差异。 [固定上游改动](https://github.com/laravel/rust-framework/commit/fd92a5b76dab25a47380cf17b54190d990d608be)

WSL2 Linux x86_64、Rust 1.95.0，经构建守卫运行 `cargo test --locked --offline -p openrust-framework --test database_typed_query`。SQLite 的跨度用例和两项类型化回归通过。Docker PostgreSQL 18.7 和 MySQL 8.4.13 分别执行同一跨度用例和各自的类型化回归。独立进程订阅器验证了建表、插入、带注释的 CTE 游标、事务写入及失败、无表读取、标识符引用和 PostgreSQL 美元引号正文省略。三语日志指南通过站点构建和两种前缀的六项浏览器检查。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/sql-spans-v030-`。

绕开框架查询入口的驱动调用、其他驱动和真实外部导出仍待核对。

实现及验收提交 `ec6700f7d2275d95a2265d386be2ba7b488ee3e9` 已推送至 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### Redis 命令跨度

以 OpenRust `cfe53f41372321e174956f6feb7832188fc3dfcf` 为基点。连接的普通命令、指定槽位命令、阻塞命令和管道共用跨度规则。在 DEBUG 级别将大写命令名或 `PIPELINE` 写入 `sentry.name`，操作为 `db.redis`。连接或命令失败标记为 `ERROR`，字段省略参数、回包及错误文本。应用的 Redis 命令事件沿用原有派发流程。 [固定上游改动](https://github.com/laravel/rust-framework/commit/fd92a5b76dab25a47380cf17b54190d990d608be)

WSL2 Linux x86_64、Rust 1.95.0，经构建守卫运行 `cargo test --locked --offline -p openrust-framework --test cache_facade`，默认环境 10 项通过。独立 Docker Redis 8.12.0 验证真实 `SET`、错误的 `INCR`、成功和失败的管道及原生命令的 HTTP 过期行为。三语日志指南通过站点构建和两种部署前缀的六项浏览器检查。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/redis-spans-v030-`。集群重定向、阻塞和订阅消费者的独立跨度及外部导出仍待复验。

实现及验收提交 `28cf321619ee6b3df126aeef64f72e528ce3f024` 已推送至 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

#### Redis 集群重定向与阻塞消费者

以 OpenRust `845968cbbe7e67bf4e290c8f1a751a14a5419147` 为基点。固定上游按逻辑命令建立跨度，订阅建立和读取走独立路径。OpenRust 的公开命令与内部阻塞传输使用同一个跨度入口。普通与模式订阅沿用独立连接。旧分支未发现可复用的跨度断言。 [固定上游命令](https://github.com/laravel/rust-framework/blob/fd92a5b76dab25a47380cf17b54190d990d608be/crates/redis/src/redis/connection.rs#L279-L364) · [固定上游订阅](https://github.com/laravel/rust-framework/blob/fd92a5b76dab25a47380cf17b54190d990d608be/crates/redis/src/redis/subscription.rs)

WSL2 Linux x86_64、Rust 1.95.0 经构建守卫执行 `cargo test --locked --offline -p openrust-framework --test cache_facade --no-run`，默认配置 10 项通过。启用 `CACHE_FACADE_DRIVER=redis` 后，`CACHE_FACADE_REDIS_URL` 指向独立单机，`CACHE_FACADE_REDIS_CLUSTER_NODES` 指向专用三主节点集群，节点按槽区间顺序提供。定向运行 `cache_spans_describe_store_operations_without_keys_or_values --exact` 通过。真实 Redis 8.12.0 验证槽迁移期间 `ASK` 写入和改归属后的 `MOVED` 读取各产生一个成功跨度。队列 `BLPOP` 在等待中保持开启，返回、取消及 Redis 类型错误均收尾。普通与模式订阅实收消息，只记录发布命令跨度。临时集群的总线限于专用容器网络，验收后回收容器和网络。三语日志指南通过站点构建与两种部署前缀的六项浏览器检查。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/redis-lifecycle-v030-`。外部接收按发布集成范围继续验收。

验收及文档提交 `fca293674cc19eefd4db9000105bbdea9ba5ceec` 已推送至 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### 邮件与短信跨度

以 OpenRust `7c2fef7c41089cfcfbdc006cdc353528a13eac02` 为基点。对照固定上游，在 DEBUG 级别为实际邮件预览和组装、邮件传输、短信发送记录 `mail.render`、`mail.send` 和 `sms.send`。每个操作同时写入 `sentry.name` 和 `sentry.op`，发送跨度记录配置名称，操作失败时标记 `ERROR`。跨度字段省略收件人、消息内容、凭据及错误文本。 [固定上游改动](https://github.com/laravel/rust-framework/commit/fd92a5b76dab25a47380cf17b54190d990d608be)

首次验收触及 32 GB 停线，两侧构建守卫持锁清理。Windows 可用空间由 32.00 GB（29.80 GiB，四舍五入）恢复至 36.40 GB（33.90 GiB），净释放 4.40 GB（4.10 GiB）。WSL 构建卷可用空间从 2.60 GB（2.42 GiB）恢复至 21.96 GB（20.46 GiB），增加 19.36 GB（18.03 GiB）。 [构建守卫约定](../conventions.md#构建产物管理)

WSL2 Linux x86_64、Rust 1.95.0 经构建守卫执行 `cargo test --locked --offline -p openrust-framework --test sms_manager --test mail_notifications`，邮件与短信分别通过 36 项和 12 项，零失败。独立订阅器验收实际预览和模板缺失、数组邮件发送和 SMTP `421` 拒绝、本地 Telnyx 协议的接受和拒绝，核对跨度级别、名称、状态及字段。短信回归启动独立 SQLite Worker。用 Mailpit 1.34.1 和 Docker MySQL 8.4.13、Redis 8.12.0 定向执行 `artisan_worker_uses_real_smtp_mysql_and_redis --exact`，Worker 消费、通知落库及实际 SMTP 邮件的 HTML 和纯文本断言通过。三语文档通过站点构建和两种部署前缀的六项浏览器检查。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/notification-spans-v030-`。实际外部 Sentry 接收及日志和 OpenTelemetry 导出过滤待验收。

实现及验收提交 `d563d57e06a0d6ec3497e4d0f73d0d1ed21a8170` 已推送至 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### 日志与 OTLP 输出

以 OpenRust `01180dcec4b44f6befcc750bc76833f73bce06f2` 为基点。固定上游从内置日志和 OpenTelemetry 导出中省略 `sentry.name` 与 `sentry.op`。OpenRust 内置日志渠道消费 `LogRecord`，New Relic 根据框架观测事件构建 OTLP 记录。应用自己的 `tracing` 订阅器直接读取框架跨度字段。现有输出路径通过消费者验收，沿用其字段来源。 [固定上游改动](https://github.com/laravel/rust-framework/commit/fd92a5b76dab25a47380cf17b54190d990d608be)

WSL2 Linux x86_64、Rust 1.95.0，固定源码快照经构建守卫执行 `cargo test --locked --offline --features new-relic --test new_relic_app --no-run`。以生成的程序运行 `python3 -B tests/new_relic_acceptance.py <binary>`，验证 SQLite 下真实 HTTP、独立 Artisan 与 Worker。实际写入的内置日志及本地收集器收到的 OTLP 请求均省略两个字段，路由模板、应用日志与链路关联、默认停用、启用和退出刷新断言通过。三语文档通过站点构建和两种部署前缀的六项浏览器检查。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/sentry-field-outputs-v030-`。外部 Sentry 服务接收和 New Relic 租户页面仍按相应实机验收范围追踪。

验收及文档提交 `aa9640e4436453083bbc94262111695d76b40e8f` 已推送至 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### HTTP 响应正文跨度

以 OpenRust `ac3e9abc8f2ffc4c9f5c768bc5d8549ebcf830aa` 为基点。固定上游让 HTTP 请求跨度随正文结束，并显式结束 OpenTelemetry 采集，防止后台任务延长响应时间。OpenRust 复用访问日志的传输正文包装，轮询正文时进入原请求跨度及扩展观测作用域，在正文完成、返回错误或提前丢弃时结束观测。正文出错及取消均保留响应状态码，错误只传递固定类别。直接调用 `Kernel::handle` 的框架消费者在获得响应时收尾。旧分支未找到等价的传输正文跨度实现。 [固定上游 Kernel](https://github.com/laravel/rust-framework/blob/fd92a5b76dab25a47380cf17b54190d990d608be/src/foundation/kernel.rs#L635-L687)

WSL2 Linux x86_64、Rust 1.95.0 经构建守卫执行 `cargo test --locked --offline -p openrust --features new-relic --test new_relic_app --no-run`，再用 `python3 -B tests/new_relic_acceptance.py <binary>` 本地收集实际 OTLP。客户端读取首块后通过独立请求强制刷新，收集器未提前收到对应请求跨度。正常完成、正文错误与客户端断开后各收到一次，并核对正文轮询能写入活动跨度、原始响应状态码和对应终态。独立 HTTP、Artisan 与 SQLite Worker 回归通过。三语日志指南通过站点构建和两种部署前缀的六项浏览器检查。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/stream-span-v030-`。

框架默认组合以 `cargo test --locked --offline -p openrust-framework --test stream_response_scope --test middleware_lifecycle --test native_streamed_response --test native_event_stream --no-run` 构建并经守卫运行，16 项通过，覆盖请求作用域、Streamed、SSE、客户端断开、终止中间件、正常关停和强制截止。

实现及验收提交 `2d8eeadf325b9840781b81ac385ce496f0eaebe5` 已推送至 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### 出站 HTTP 流式正文跨度

以 OpenRust `28d0badafe615f323cdf2a7dcab1eb9f6275ca4c` 为基点。固定上游将单次发送的跨度交给网络正文，在每次异步读取时进入。OpenRust 将原生跨度及扩展观测移交给实际网络流，正文结束、失败或丢弃时收尾一次。读取失败仍保留响应状态码，只向 OTLP 传递固定错误类别。模拟响应、重定向和缓冲响应沿用按发送完成收尾的路径。旧分支未找到等价的正文跨度移交。 [固定上游发送契约](https://github.com/laravel/rust-framework/blob/fd92a5b76dab25a47380cf17b54190d990d608be/crates/client/src/http/client/sending.rs#L130-L154) · [固定上游流式读取](https://github.com/laravel/rust-framework/blob/fd92a5b76dab25a47380cf17b54190d990d608be/crates/client/src/http/client/stream.rs#L104-L122)

WSL2 Linux x86_64、Rust 1.95.0，经构建守卫执行 `cargo test --locked --offline -p openrust --features new-relic --test new_relic_app --no-run`，再以 `python3 -B tests/new_relic_acceptance.py <binary>` 通过 SQLite 运行。实际 HTTP 转发消费等待中的网络流，本地 OTLP 收集器强制刷新时未收到早结束的出站跨度。读完、响应截断和下游断开后分别收到一个出站子跨度，观测到原始状态、固定错误类别或取消事件。三语日志指南通过站点构建和两种部署前缀的六项浏览器检查。日志前缀为 `target/tmp/rel-v01-wsl/lr02-route-stack/client-body-spans-v030-`。

框架默认组合以 `cargo test --locked --offline -p openrust-framework --test http_client --test http_client_stream --test http_client_sink --no-run` 构建并经守卫运行，42 项通过。独立原生订阅器核对 TCP 正文截断后原发送跨度仍有状态码 200 并标为错误。流式消费者实测正文上限、读取期限、流丢弃及主动关闭响应后的连接释放。最终编译和测试日志使用 `client-body-spans-v030-final-` 前缀。

实现及验收提交 `92a57c8a4d471957234f52f2981f8dae040df2f1` 已推送至 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

### 分检出的 Cargo 构建目录

以 OpenRust `90b72083782f9204ce0cd25b9cbbbf520f7888a4` 对照骨架 `88696771`。上游移除了跨检出的共享 `build-dir`。OpenRust 由 Cargo 默认将产物写入各检出自己的 `target/`。验收守卫将 `CARGO_TARGET_DIR` 和 `CARGO_BUILD_BUILD_DIR` 指向同一工作流目录，并在清理时识别 Cargo 1.95 的 `.cargo-lock` 和 Cargo 1.100 分开的中间产物锁与最终产物锁。 [上游差异](https://github.com/laravel/rust/commit/886967714092eba5c145cb03e2dc47a7e132d901) · [Cargo 构建缓存文档](https://doc.rust-lang.org/cargo/reference/build-cache.html)

Windows Cargo 1.100.0 与 WSL2 Cargo 1.95.0 交替运行两个同名应用，各自的二进制输出与源文件一致。实测继承的 `CARGO_BUILD_BUILD_DIR` 被守卫覆盖，编译器中间产物和应用二进制保存在同一工作流目录。对通过 Cargo 生成的隔离目录执行清理，核对两侧锁文件和 inode 均保留。两平台的 `python -B tests/build_guard_test.py` 零失败，Windows 14 项通过、9 项平台跳过，WSL2 21 项通过、2 项平台跳过。三语安装文档构建及两个部署路径的 6 项浏览器检查通过。日志位于 `target/tmp/lr01-cargo-checkout-v030/`。

实现提交 `2b2648b121f7af937ec41db33e202ef63b509739` 已推送到 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。
