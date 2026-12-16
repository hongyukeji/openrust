# 注册清单入口的 IDE 可见性

## 2026-12-17 RustRover 2026.3.2 复验与旧版绕行清理

macOS 上用 RR-263.8311.220 的 `inspect.sh`、Project Default 和独立索引分别扫描 OpenRust `e234c6cad` 与 Laravel Rust v0.3.0 `e67594d1f` 的核心 `config` 目录。日志均覆盖 `config/mod.rs`，两份 XML 报告均未在该文件报 ERROR。保留 `Section<T>(Arc<T>)` 和同名派生宏。此次 IDE 复验范围仅限配置目录。

复核 `8b5e70485` 后移除 `Model::Key` 重复的 `Sized` 约束，联结测试通过 `MorphKey` 的 `PartialEq` 直接比较并保留模型类型断言。恢复下表已验证等价的 Unicode 正则简写。保留固定词库的重试策略及耗尽断言。

Rust 1.100.0 通过构建守卫执行 `cargo fmt --all --check` 和 `cargo clippy --workspace --all-targets --locked -- -D warnings`。使用 `RUST_MIN_STACK=33554432` 执行 `cargo test --locked -p openrust-framework --test faker_text --test faker_identity --test database_typed_eager --test config_section_env --test middleware_functions -- --skip mysql --skip postgres`，128 项通过，覆盖 SQLite 内存库和 HTTP，过滤 3 项外部数据库测试。

## 2026-12-16 Rust 文件的 48 条 ERROR 逐项复核

从 `484a390d4` 快进到 `36cb7c1b0`，包含 `c1bf0631d` 和后续原生数据库改动。RustRover 2026.2.4 使用独立索引、Project Default 和原有 37 个 Cargo 成员配置。全仓扫描前对比全部 6,938 个跟踪文件，按 XML 中实际标记 ERROR 的 Rust 文件统计。同组行号沿用上次报告以便复查，新增诊断另算。没有改检查配置、依赖或公开名称。

全仓扫描覆盖 4,304 / 4,304 个 Rust 文件，包括从 `c1bf0631d^` 到 `36cb7c1b0` 仍在仓库的 103 个变化文件，48 条降到 40 条。修正最后一处多态断言和公司名用例后，用同一配置复扫框架 tests 全部 567 个 Rust 文件，1 条降为 0。合并统计剩余 39 条，未出现新类别或新位置。全仓扫描后 faker_text.rs 仅 rustfmt 换行。两次扫描均非逐个打开实时窗口。RustRover 内置临时 registry 更新项目与父工作区归属冲突，实际工程的 Cargo 检查使用本地依赖。

| 上次报告的文件及行号 | 条数 | 核对依据与处理 |
| --- | ---: | --- |
| 框架 `faker_text.rs:123`、`tests/faker_identity.rs:851,1551,1553,4890,4891,4940` | 1 + 6 | 把 5 种 Unicode 文字属性写成显式 `Script=…`。用锁定的 regex-syntax 0.8.11 比较前后解析树，Arabic、Hangul、Thai、Cyrillic、Latin 完全相同。 |
| 框架 `morph_type.rs:222` | 1 | 关联类型 `Model::Key` 原本隐含 Sized，显式写入 MorphModel 的关联类型约束，保持按值传参。 |
| 框架 `tests/database_typed_eager.rs:8008` | 1 | 上次误定位到下一行 clip.id。XML 实际指向故事的联结记录，当前基线在 8001 行。按 join_row.rs 的 MorphKey::eq 分别断言 morph() 与 key()，额外检查反向联结的模型类型。保留相邻 clip.id 断言。 |
| 框架 `lib.rs:19,82`、`event.rs:23,289`、`config/mod.rs:62,69`、`database/mod.rs:72,196` | 8 | 分别是 once、Event、Section、Json 的宏与函数或类型。Rust 的宏命名空间独立，保留既有双入口，不用别名或通配重导出规避检查。 |
| Fortify `tests/support/application_user.rs:6,7` | 4 | 两个扩展 trait 各报一次孤儿规则和一次 Model 上界。测试用路径模块将真实 User 编入本地 crate，IDE 把它关联到应用 crate。试用 include! 后仍报孤儿规则且消费者新增诊断，已撤回。 |
| `sqlx-mysql/src/migrate.rs:98,213,231–233,285–287,321` | 9 | 5 条模板语法错误及 4 条 success、version 列解析错误。当前根锁文件已无该驱动，仍检查保留源码。 |
| `sqlx-sqlite/src/migrate.rs:93,116,132,187,234,262,288` | 9 | 7 处动态表名，两个 INSERT 各多报一次 VALUES 语法错误。SQLite 驱动仍由 EVM 钱包包引入。 |
| crypto-glue `src/test_ca.rs:132,327,498,503`、`src/x509/chain.rs:335,352,364` | 7 | DER 签名与验签 trait 的多种实现推断不一致。独立包 17 项库测试通过，覆盖证书链、CA、双向 TLS，保留上游验签代码。 |
| rav1e `src/api/config/speedsettings.rs:234,267` | 2 | BlockSize 与 PredictionModesSetting 的 Default 和枚举默认项均在测试配置派生。无默认功能的库测试编译通过，实际运行分区映射测试 1 项通过，未跑全部编码测试。 |

从两个驱动抽取含动态表名的模板并替换为独占测试表名，SQLite 3.54.0 内存库执行 7 条，MySQL 8.4.13 隔离容器执行 9 条。核对迁移建表、成功标识、版本、执行时间、校验和和删除。这里验证生成 SQL，不声称跑过两个 SQLx 驱动的完整迁移流程。

复验中 Faker 原始词库穷举出现 6 个失败。默认去重连续碰撞后允许编号，固定词库用例改用只重试的接口，保留原有成员、数量及耗尽断言，另断言孟加拉公司名耗尽后默认模式复用历史并添加编号。没有改生成器的去重行为。

验证用隔离源码及 32 MiB 测试线程栈。Faker 身份套件 116 项连续 10 轮通过，文本 2 项通过。Fortify 安装与界面 14 项通过。once、Event、Section、Json 的 6 个调用方回归通过。SQLite、独立 MySQL 8.4.13 和 PostgreSQL 18.7 约束分类、预加载及 SQLite HTTP、PostgreSQL Artisan 通过。全仓格式检查、37 包命名检查通过。第三方独立验收不等于所有功能组合。详见[依赖源码差异](../dependency-security/README.md)。

## 2026-12-16 项目默认检查与独立索引

在 macOS 用 RustRover 2026.2.4 的 `inspect.sh` 对隔离源码执行整仓检查。使用现有 Project Default 配置、根 Cargo 项目和 37 个成员的 feature 设置，每轮指定新的 IDE system 目录，保留用户窗口索引。对照检查日志和 Git 文件列表，未用检查进程的退出码代替 XML 错误统计。与此前记录相比，这次包含语法注解、Markdown 代码块、HTML、SQL 和其他默认检查。未逐一打开所有编辑器。隔离目录内 IDE 自建的 crates.io 索引更新小项目遇到父工作区归属提示，实际项目使用已下载依赖完成解析。

首轮已含初步修正，基于 `da1733c03`，覆盖 4,300 个 Rust 文件。复扫基于 `05db1836d` 和本批修正，覆盖 4,301 / 4,301 个 Rust 文件。两次报告的 ERROR 从 13,581 降至 13,556，净减 25 条。Markdown 13,475 条、CSS 3 条均未变，HTML 从 51 降至 30，Rust 文件从 52 降至 48。复扫的路径解析、私有访问、借用检查错误均为零。复扫后快进的 `3cc9663c7` 数据库改动未包含在该索引内。

剩余项按文件归类，不能将检查器条数直接解释为编译错误数或实时编辑器红线数。

- 文档 13,419 条落在三语共 993 个 Rust 示例块中，含函数体语句和链式调用片段。mysql_async 的 README 另有 56 条。文档站构建不会验证 Rust 语义，未证明所有片段都正确。保留语言标识，后续按示例上下文逐组验证。
- HTML 的 20 条未绑定命名空间涉及 Blade 组件和插槽，另 10 条涉及模板指令、内嵌 Rust 和测试字面量。第三方 crypto-glue 的 CSS 还有 3 条变量解析提示。
- 14 个 Rust 文件的 48 条中，SQLx 动态 SQL 与方言 18 条、正则表达式 7 条、宏与同名类型或函数 8 条、Fortify 跨测试入口加载 User 的 trait 判断 4 条、关联键大小和类型化预加载各 1 条。共享测试装配将重复位置集中到同一处，仍计入这 4 条。未扩大可见性或改变模型契约。
- 其余 9 条 Rust 诊断涉及 crypto-glue 的签名类型推断和 rav1e 的测试默认值。隔离验证前者 17 项通过，后者关闭默认功能的库测试编译通过，未覆盖所有目标和功能组合。未修改第三方实现或检查规则。

本批验证记录

- 修复三语认证文档中误入代码块的正文，给方法示例补上所属实现。Fortify 的登录、确认密码和 Passkey 管理模板通过 HTML 数据属性传入翻译，验证登录页面双因素挑战 URL 仅在配置开启时提供。三个模块脚本通过 Node 语法检查。
- Fortify 的两个消费入口复用同一份应用模型测试装配，其他测试通过模块路径引入真实 User。启用 Sanctum 时，设备测试先检查 Row::columns() 的返回结果再收集会话列。邮件和通知模拟器、控制器、Pulse、查询绑定及 OAuth1 测试改用具体的业务名称，避免 assert_eq! 诊断混淆同名 kind。队列使用一个 Tokio 入口。Passport 实体表成为独立模块，252 个名称、顺序均相同。
- 在 `05db1836d` 加本批修改的快照上，59 项 Cargo 测试通过，另有 SQLite 队列硬超时进程验收、原生 Blade 29 阶段、三语文档构建、全仓格式和 37 包命名检查通过。Passport 实体测试独立编译通过。SQLite 类型化预加载默认测试栈溢出，原二进制设置 `RUST_MIN_STACK=33554432` 后 SQLite 与 HTTP 两项通过。显式标注 LinkedClip 和完全限定关联主键类型均未消除 IDE 提示，已撤回这两处尝试。最终格式化还移除了 installed_actions.rs 的一个空行。
- 快进合入 `3cc9663c7` 后，在隔离源码中比对待提交文件并以 `RUST_MIN_STACK=33554432` 重跑，62 项针对性测试通过，含 SQLite 预加载及 HTTP、邮件模拟器和 Passport 实体测试。SQLite 队列硬超时进程另行成功退出。未修改项目默认线程栈。
- 扩大验收时以 `da1733c03` 核对，邮件完整测试 28 通过、8 失败、3 忽略。默认邮件器、密钥、附件配置及内容断言等问题在未改动框架代码时同样复现。Sanctum 的 starter_ui 原来无法编译，仅修复 columns() 调用后 13 通过、90 失败，加入本批修改及开关回归后 14 通过、90 失败，失败用例名称集合一致。注册失败样本中 users 表有 credential_version，真实 User 未声明该列，refresh_created 刷新后读到 None。未放宽凭据版本校验，未给应用基础模型强加可选列。后续单独核对安装器、模型默认投影及迁移的组合，并复跑完整套件。上述两套扩展回归未全绿。

## 2026-12-16 数据库补扫与实时编辑器复核

以 `b4f297bdf` 为基线。RustRover 2026.2.4 在隔离快照检查 `RsUnresolvedPath` 和 `RsReferenceIsNotPublic`，逐字节核对受检文件。本轮为定向复扫，未重跑全仓所有检查。

- 框架 `src/database/typed_query.rs` 和 `tests/database_typed_query.rs` 最终均为 0 条。合入 PostgreSQL 文本数组后，测试文件在原扫描索引连续两次报 11 条 PgTextArray 引用错误，保持源码和检查配置不变，换独立系统目录重建索引后为 0。实时窗口曾误报同文件 ProbeId，合入事务入口调整后又标记已删除的 typed_query 调用，刷新 Cargo 和重新解析后消失。数据库源码和测试均未修改。
- 实时窗口另发现应用模型在 Seeder 中的可见性诊断和 Passkeys 测试跨 crate 引入同一模型产生的类型诊断。User 在私有模块内声明为 pub，模块及重导出边界不变。外部 rustc 探针可访问 app::create_application，直接访问 app::app::models 下的 User 和 user::User 均按预期返回 E0603。
- Passkeys 契约用包内 users 测试模型替代直接包含应用源码，保留 48 组向量和断言。该测试不再直接覆盖应用 User，真实模型通过应用默认 Seeder 验证。模型、Seeder、Passkeys 契约文件定向复扫均为 0 条，重启后复查已打开的编辑器及项目错误面板，未见剩余 Rust 红色错误。保留 SQL 数据源、风格和英文语法等提示。本机 IDE 堆上限从 2048 调至 4096 MiB，未更改检查配置。
- 隔离 SQLite、MySQL 8.4.13、PostgreSQL 18.7 实跑类型化查询相关 7 项，SQLite 和 MySQL 默认 Seeder 2 项，Passkeys 契约 4 项，均通过。全仓格式和 Rust 命名检查通过。

## 2026-12-16 根工作区的测试依赖和命名检查

基线为 `075b46e54` 的 76 条路径提示。对照根清单及各补丁包自己的开发依赖，继续使用单个 Cargo 项目。直接把 rav1e 作为成员试跑，Cargo 确认 `image → ravif → rav1e → image` 成环，未采用。根工作区仍为 37 个成员。

| 范围 | 原提示 | 处理及证据 |
| --- | ---: | --- |
| rav1e 和框架 HEIF | 55 + 1 | 仅在 wasm32 且启用 wasm 时展开绑定宏，原生目标直接声明三个枚举。框架的开发依赖启用补丁包的 `test-support`，解析随机数、插值测试、解析器和属性测试。隔离运行 84 项测试，框架的 AVIF、HEIC、JPEG XL 和 HEIF 元数据用例通过 |
| crypto-glue | 17 | Passkeys 的开发依赖启用原生 Rustls 和日志格式化支持。独立副本运行 17 项测试，含双向 TLS。保留仓内原始上游锁文件 |
| sqlx-postgres | 3 | 按同包 Execute、Describe 的组织方式将编码测试放入测试模块，与 `TEST_VAL` 使用相同的编译条件。保留原字节断言，隔离副本用本地 sqlx-core 通过 3 项测试 |

测试依赖只进入开发图。初版使用 tracing-subscriber 的默认功能，特性合并导致日志枚举触发 Clippy 的大小检查。改用 fmt，并移除工作区中 quickcheck 的默认日志功能。与 `81d3001a5` 比较，`cargo tree --locked --offline --prefix none -e normal,build,features` 归一源码路径后，应用、框架和 Passkeys 的 5,206、5,145 和 6,083 行分别一致。锁文件仅新增 quickcheck 1.1.0，已有包版本、来源和校验和不变。

命名检查保留原脚本。队列批次、任务链、中间件和 Slack 元组使用位置索引，函数式宏用驼峰类型及原函数名重导出构造器。注册名继续取声明名，反射取得的底层生成类型名会变化。模型生成大写列常量和字段访问器，访问器单独校验 snake_case，支持原始标识符。AVIF 的 C 类型使用具名类型重导出，第三方枚举项更名见包内 README.openrust.md。


运行时验证和注册路径复核还发现以下问题。

- macOS ARM64 调试构建中，`typed_chain_waits_for_chained_batches` 经空批次嵌套两次进入 `dispatch_batch_continuation`，在后续数据库调用中栈溢出。增大测试栈仅用于定位。将普通派发和防抖派发的 Future 分支移到独立函数构造并装箱，保留原路由、顺序和失败处理。原用例在默认测试栈复验。
- `isolated_attempts_do_not_resolve_a_delivery_driver` 原先缺少默认连接配置，应用启动时已失败。先用有效空驱动启动，再注册有计数的失败工厂。隔离执行不解析驱动，主动解析恰好调用一次。
- Pennant 的重复声明诊断一度输出内部类型名。注册时记录原模块与函数路径，继续使用 `duplicate_flags` 的原有断言。
- Pennant 的 `Team` 已注册第三个特性 `sampled_preview`，原批量读取夹具只写入两个，首次抽样会再写库一次。补齐第三项并断言其值，仍严格要求一次 SQL，绑定由两个特性加一个作用域改为三个特性加一个作用域。
- 事件发现以注册路径排序，函数式队列监听器使用声明路径，固有 impl 仍使用类型路径。独立 Worker 用例增加原路径断言，队列的自定义任务名独立保留。

macOS、Rust 1.100.0。应用入口 5 项、资源路由 9 项、中间件与模型各 1 项、Pennant 24 项、路由宏 14 项、AVIF 单元测试 9 项通过，另跑 Slack 5 项和图片 2 项。队列使用隔离 SQLite，未接外部 Redis、MySQL 或 PostgreSQL 服务，未测 wasm32、Windows 或 Linux。独立测试中 crypto-glue 提示主页和仓库地址重复，rav1e 的 logexp.rs 有 6 条旧整型常量弃用警告。未修改上游这些无关项目。

队列 `typed_queue_job` 在默认测试栈通过 54 项，2 个标记 ignored 的子进程入口由消费者按需启动。快进到 `415d41d54` 后，严格检查发现数据库模板测试仍在按 SQLx Row 传两个泛型参数。按框架 Row 的单泛型入口读取，保留数组及重复参数的值断言。通过 `tests/postgres_acceptance.py` 提供独立 PostgreSQL 18.7 运行 `postgres_template_numbering_retains_native_arrays_and_joins_transactions`，1 项通过。未运行其他数据库服务矩阵。

RustRover 2026.2.4 在 `415d41d54` 加本地修改的快照完成 4,300/4,300 个 Rust 文件的命令行检查，`RsUnresolvedPath` 从 76 降为 0，`RsReferenceIsNotPublic` 保持 0。隔离副本故意加入未解析路径和私有访问，分别命中两项检查。最后修改的 event.rs、typed_queue_job.rs 和 database_query_template.rs 单文件复扫也为 0。本地和快照均只登记根 Cargo.toml。未检查全部 IDE 规则或逐页查看实时窗口。后续快进 `4bd0fe1e0` 的两个外部数据库文件未重扫 IDE。最终工作区通过 `cargo fmt --all --check`、`python3 -B tests/rust_naming.py` 和 `cargo clippy --workspace --all-targets --locked -- -D warnings`，三组版本探针通过。

## 2026-12-16 单根 Cargo 工作区

RustRover 只需打开根 `Cargo.toml`。如果以前单独附加过这几个包，在 Cargo 窗口选中各自的顶层入口，点击「分离 Cargo 项目」，再刷新根项目。不要分离 `openrust` 或删除包目录。下节的单包附加和复制锁文件步骤只用于复现历史基线。

根项目共 37 个成员，默认成员只有应用。四个包共用根锁文件与构建目录。保留各自的上游版本、许可及来源说明，工作区版本探针分别验证了默认版本、框架单点升级、业务应用独立版本。根锁文件增加 42 个包，原有包的版本、来源和校验和不变。应用的普通依赖和功能树按项目路径归一后，变更前后 5,026 行一致。

| 成员 | 上游版本 | 配置及验证 |
| --- | --- | --- |
| `openrust-inertia` | 0.1.1 | 根应用显式启用，框架保留可选 feature。通过 `openrust::inertia` 与 `props!` 使用 |
| `openrust-inertia-macros` | 0.1.0 | 由运行库重导出。框架单包的普通依赖树仅在启用 `inertia` 时包含两包 |
| `imgalifier-avif` | 0.1.0 | 保留上游 Clippy 规则，包内 Rust lint 与工作区逐项比较。使用与源文件一致的 120 列格式。按命名规则调整私有模块的九个静态表及引用，不改表值 |
| `mysql_async` | 0.37.1 | 保留根路径补丁和应用选定的 Rustls 功能组合。将包内 bench 调试配置移至根清单的包级设置，私有连接枚举用 Box 存放 Rustls 流，保持证书校验逻辑 |

AVIF 默认测试通过 9 项单元测试和 2 项异常输入回归。为 `image_hooks` 另行提供 256×192 生成的 AVIF 测试图，实际运行图片解码和内存限制断言。MySQL 连接选项 14 项通过。`tests/mysql_acceptance.py` 启动隔离的 MySQL 8.4.13，普通和 TLS 各通过连接、复用测试，泛型查询也通过。驱动的 TLS 测试使用上游测试选项，不覆盖生产证书信任校验。

Inertia 的 84 项运行库测试、3 项宏测试和 32 项文档测试通过。框架的回退跳转测试最初收到 400，因为请求使用了与应用配置 `example.test` 无关的 `app.test`。测试改用子域 `app.example.test:8080`，仍检查外站、协议和端口不匹配、同源跳转与会话历史。未改生产主机校验。在 `9685244eb` 上复跑，关闭默认功能时 CSRF 和响应头测试共 6 项通过，启用 `inertia` 后 10 组框架测试共 35 项通过，应用的两项启动页测试与默认构建通过。

以 `d303a76de` 为基线的工作区改动通过 `cargo clippy --workspace --all-targets --locked -- -D warnings`。修正测试域名并同步远端后，复核全仓格式及应用和框架启用 Inertia 的严格 Clippy 检查，均通过。额外的 `tests/rust_naming.py` 在改动前的 `d303a76de` 和本轮都因 `vendor/openrust-framework/src/queue/typed_batch.rs` 的 `#[allow(non_snake_case)]` 停止。此脚本未全量通过，不调整无关的队列宏。AVIF 上游已有的 C 类型及 SMPTE 名称豁免仍在，未新增豁免。

macOS 上用 RustRover 2026.2.4 复扫。最终隔离扫描覆盖 4,300 / 4,300 个 Rust 文件。扫描副本中的 Rust 源码、Cargo 清单、根锁文件和 AVIF 格式配置已与同步 `0032162e6` 后的待提交版本逐文件比对一致。按文件、行号和诊断文本对照上一轮，`RsUnresolvedPath` 仍为 76 条，新增 0 条。`RsReferenceIsNotPublic` 仍为 0 条。剩余路径提示为 rav1e 55 条、crypto-glue 17 条、sqlx-postgres 3 条及框架 HEIF 1 条。中间复用旧索引时数据库测试出现的 8 条 Pool 和 PoolError 提示，在独立索引未复现。

实际窗口只登记根清单。抽查 Inertia 的 `core.rs`、`axum.rs`、`testing.rs`、宏库入口、AVIF 的 `compare_avif.rs`、MySQL 的连接池和 Rustls 入口，以及框架的连接池健康检查和回退跳转测试，未见红色错误。部分文件仍有黄色提示。结果不覆盖其他 IDE 检查、版本或平台。

## 2026-12-15 独立 Cargo 项目的路径解析（历史基线）

基线 `6d7816a77`，macOS，RustRover 2026.2.4。只加载根清单时，IDE 按普通依赖分析被排除的包，缺少包自身测试和示例的开发依赖。根工作区保持 33 个成员，默认成员仍只有根应用。没有改动根锁文件、应用 feature、第三方源码或检查级别。

### 复现当时的独立附加方案

1. 保留根项目。对下表中前三个包，在首次单独加载前，用根 `Cargo.lock` 的副本作为各包的初始锁文件，仅在包内没有锁文件时操作。按构建保护规范分别运行 `cargo check --manifest-path vendor/<包名>/Cargo.toml --all-targets` 让 Cargo 补齐独立依赖，再加 `--locked` 复验。不要覆盖已有锁文件。
2. 在 RustRover 的 Cargo 窗口点加号，依次附加这三个包的 `Cargo.toml`。等待同步完成。附加清单保存在本机的 `.idea/workspace.xml`，无需把包加入根工作区。单包构建目录和自动生成的锁文件不提交。
3. 若单独解析依赖后出现 `Serialize` 的 E0277，先比对两份锁文件。本机独立解析得到 Serde 1.0.230 和 serde_json 1.0.157，`core.rs` 显示 10 条 E0277。用根锁文件作为起点重新解析后，共享版本为 1.0.229 和 1.0.154，重载后这 10 条消失。两种解析下单包测试均通过。

| 路径 | 原提示 | 附加后 | 证据或限制 |
| --- | ---: | ---: | --- |
| `vendor/openrust-inertia` | 59 | 0 | `tests/core.rs` 37、`tests/axum.rs` 18、`src/testing.rs` 4。涉及 Tokio、Tower、会话及 HTTP 测试依赖 |
| `vendor/imgalifier-avif` | 11 | 0 | 两个示例的 `png` |
| `vendor/mysql_async` | 4 | 0 | 连接和连接池测试的 `tempfile`、`waker_fn` |
| `vendor/rav1e` | 55 | 55 | 开发依赖、宏和重导出。隔离附加触发 RustRover 的 `image → ravif → rav1e → image` 循环，未采用 |
| `vendor/crypto-glue` | 17 | 17 | 独立解析会改写跟踪中的第三方锁文件，包括升级 crypto-bigint，未采用 |
| `vendor/sqlx-postgres` | 3 | 3 | 测试常量 `TEST_VAL`。单独加载会解析到注册表的 sqlx-core，脱离根清单的路径补丁。隔离对照在该包检出 203 条路径提示，且框架出现额外路径和可见性错误，未采用 |
| `vendor/openrust-framework/src/image/heif_encoder.rs` | 1 | 1 | `ravif::PixelRange` 经 rav1e 间接重导出 |

三个独立包的 `cargo check --locked --all-targets` 通过。Inertia 的 `cargo test --locked --lib --tests` 通过 29 项单元测试、15 项 Axum 测试及 40 项核心测试。单独查看框架的普通依赖树，默认不含 Inertia，启用 `inertia` 后包含运行库和宏。根应用本身显式启用了该功能。

当前窗口检查了 Inertia 上述三个文件、`compare_avif.rs` 和 MySQL 连接池的 `mod.rs`，均无红色错误。部分文件仍有黄色提示。隔离复扫时仅在副本给三个清单添加空 `[workspace]`，避免嵌套副本向上找到真实项目。三份单包锁文件均与实际窗口所用文件逐字节相同。

隔离复扫覆盖 Git 跟踪的 4,300 / 4,300 个 Rust 文件。排除基线副本的人工对照后，按文件、行号及诊断内容比较，`RsUnresolvedPath` 从 150 条降到 76 条，消除 74 条，新增 0 条。`RsReferenceIsNotPublic` 为 0 条。结果仅覆盖这两项检查和本机项目模型。没有重启 IDE 或在其他平台复测。

## 2026-12-15 迁移宏接入后复核

基线 `e738c08bd`。迁移清单已从早期的 `include!` 改为过程宏。宏解析可见性并生成 `pub(crate) const fn entries()`，`application.rs` 在同一 crate 声明 `bootstrap` 与 `database`。修改前，同级模块以常量及运行时方式调用的测试和工作区检查均通过。用户在 `bootstrap/app.rs:23` 看到的 E0603 属于编辑器诊断。隔离扫描未在该行复现，无法把成因唯一归到宏展开或本地索引。

按[项目规范](../../conventions.md#代码与测试目录)，在 [database/migrations/mod.rs](../../../../database/migrations/mod.rs) 直接声明同签名入口，由私有的 `discovered()` 提供宏发现、排序的迁移清单。未改变调用方或对外可见性。当前 RustRover 窗口中 `app.rs` 显示绿色检查，从 `entries` 跳转到该模块第 6 行。未改 IDE 配置或清理索引。

### 项目模型及验证

- RustRover 2026.2.4 与 Cargo 均使用根清单的 33 个成员，stable Rust/Cargo 1.100.0，macOS `aarch64-apple-darwin`。IDE 运行配置为 `run -p openrust --bin main`，应用库入口为 `application.rs`。导入元数据使用的 `--all-features` 与检查参数分开核对。IDE 的 Cargo Check 即时分析为关闭状态。
- 按 IDE 日志重跑 `cargo check --locked --workspace --all-targets --features openrust-blade-compiler/build,openrust-evm-wallet-vanity/default,openrust-evm-wallet-vanity/framework,openrust-framework/inertia,openrust-web3/default,openrust-web3/framework --keep-going`，使用 Cargo 自身的编译器调用，不加载 IDE 的 wrapper。修改前后均通过，覆盖 823 个目标。此组合另有 `Cargo.toml:115` 的可选依赖 `openrust-evm-wallet-vanity` 未使用提示，与访问权限无关。
- 补查默认应用库与 `main`、应用的 `localization-database,new-relic,translate,webhook-client,webhook-server` 组合以及 `openrust-evm-wallet-vanity` 的 `standalone` 二进制。四组检查按 Cargo 元数据中的目标源码路径去重，覆盖 828 / 828 个目标。`database_registries` 两项通过，`artisan_migrations_use_a_real_sqlite_ledger` 通过。三语文档构建、全仓格式检查及 `cargo clippy --workspace --all-targets --locked -- -D warnings` 通过。
- 使用 [RustRover 命令行检查](https://www.jetbrains.com/help/rust/command-line-code-inspector.html) 在隔离副本中运行 `RsReferenceIsNotPublic`。改动前后均逐路径对上 Git 跟踪的 4,297 个 Rust 文件。另设一个仅存在于隔离副本中的私有函数越权调用，两轮均检出，该对照不计入下表。

| 检查范围 | E0603 | E0616 | E0624 |
| --- | ---: | ---: | ---: |
| 15 个测试及测试辅助文件 | 51 | 47 | 5 |
| 5 个 Fortify 模板文件 | 13 | 0 | 0 |

两轮 116 处位置相同。E0603 涉及 `User` 51 处、迁移 `entries` 12 处、`new` 1 处。迁移提示位于 `tests/database_registries.rs`、`tests/job_batches.rs`、`tests/migrations.rs`、`tests/schema_comments.rs`、`tests/support/sms/worker_app.rs`。这些测试用 `#[path]` 将应用源码纳入各自的 crate。Fortify 测试还用 `include!` 在同一模块引入私有字段。编译器依赖文件可追到全部 20 个文件，所验组合没有对应编译错误。保留这些诊断供后续 IDE 版本复核，不扩大权限或关闭检查。

本机日志和逐行清单在 `target/tmp/rr-*.log`、`target/tmp/rr-remaining.tsv`。文件遍历不代表覆盖全部条件编译分支、所有模板安装后的项目、其他平台或全部 IDE 检查项。

## 2026-11-23 问题与修复

用户截图中，RustRover 将 `database::migrations::entries()` 标为私有，但生成文件已声明 `pub(crate)`。现场复现该红线；原生成入口在 Rust 编译器下可以跨同级模块调用，问题出在 IDE 对 `include!` 生成函数的可见性解析。

迁移和 Seeder 的 `pub(crate) const fn entries()` 固定声明在各自正式 `mod.rs` 中；`build.rs` 继续生成原模块声明，清单数据分别放入 `migration_entries.rs` 与 `seeder_entries.rs`，由入口按表达式包含。模块层级、导入路径、const 调用、清单内容与排序均沿用现有机制。没有扩大为 `pub`，没有关闭检查或编辑 target 中的生成文件。

参考 [Cargo 构建脚本代码生成](https://doc.rust-lang.org/cargo/reference/build-script-examples.html#code-generation)和 [`include!` 表达式／条目规则](https://doc.rust-lang.org/std/macro.include.html)。沿用现有 OUT_DIR 机制，未引入新依赖或额外注册流程。

### 2026-11-23 验收

隔离源码与日志：`target/tmp/database-registry-ide-20261123/`；构建缓存复用 `target/tmp/model-fields-sync-20261123/cargo-target`。所有 Cargo 命令使用 Rust 1.94.0，经 `tests/build_guard.py` 设置项目内 TMPDIR 和独占目标目录。

- `build-main.log`：真实主应用 `cargo build --bin main` 成功。
- `test-final.log`：2项消费者测试通过，从同级模块在 const 和运行时上下文调用两个入口，核对迁移文件和注册内容。
- `discovery-add.log`、`discovery-remove.log`：只在隔离源码添加、删除探测迁移，两轮各2项通过；生成清单随文件变化更新，无需手工注册。两轮生成内容分别保留为 `discovery-add-generated.rs`、`discovery-remove-generated.rs`。
- `list-final.log`、`migration-help-final.log`：真实二进制执行 `artisan list --raw` 与 `artisan help migrate`，均以0退出。未执行数据库迁移或Seeder，不触碰现有数据库。
- RustRover现场确认启动文件由红色1项错误变为绿色检查；跳转直接定位到正式 `database/migrations/mod.rs` 中的函数声明。截图为 `rustrover-bootstrap.jpeg`。未关闭检查、清空IDE缓存或重启IDE。
- `accepted-inputs.json`：4份本批Rust源码／测试与验收快照一致；Rustfmt及差异检查通过。

探索性测试曾额外要求 const 引用与运行时引用的指针身份相同；新旧实现均未满足此断言，见 `test.log`、`baseline-pointer-check.log`。指针身份不是原接口承诺，最终测试核对可见性、const签名、清单内容与文件发现行为；未将探索性失败计为通过。原实现的编译成功也确认此问题不是缺少Rust访问权限。

生成文件的“不要编辑”黄色提示属于正常提示，不需要移除。以后修改生成逻辑应修改 `build.rs`；装配入口的可见性固定在正式源码。对应原则已补入项目规范的“代码与测试目录”。

此前验收结束时未暂存、提交或推送；用户随后授权单独本地提交本批修复，未授权推送。没有启动服务或临时Docker资源；隔离探测文件已直接删除，保留源码快照、验收记录及可复用缓存。结束可用空间约72.3 GiB。未扩展到Windows／Linux原生IDE或生产数据库验收。
