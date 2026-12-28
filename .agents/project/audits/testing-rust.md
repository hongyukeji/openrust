# 测试迁移与工程脚本

## 并行示例应用的监听端口 {#example-host-ports}

从 `2ca2055a6` 接续。实际 Pulse 示例用 `artisan serve --port=0` 落到 8000，第二个同时启动的夹具因此退出。固定 Laravel PHP 的 `ServeCommand::port` 同样将零解析为默认端口。独立验收的示例启动器改用 Artisan 的回环地址和默认端口重试，隔离子进程继承的 `SERVER_PORT`。两个应用同时监听不同端口并各自返回经授权的 Pulse 页面。 [固定 ServeCommand](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Foundation/Console/ServeCommand.php)

Windows 上的 Docker Desktop Linux x86_64、Rust 1.99.0 用 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --test pulse` 构建独立目标，复用已验的 `pulse-acceptance` 示例制品。新增端口用例在基线复现失败，修复后端口、配置缓存和请求断开三项依次执行及三线程执行均通过。Windows x64 同目标严格 Clippy 和 Rust 格式通过。证据位于 `target/tmp/artisan-db-sqlsrv/example-ports/`。

## Windows 命名检查与测试夹具发现 {#windows-rust-naming-encoding}

2026-12-28 接续 `71006f3a9`。Windows x64 系统代码页 936 且关闭 Python UTF-8 模式时，命名检查按系统编码读取 Rust 源码和 Cargo 清单并发生解码错误。指定 UTF-8 后，检查定位两份用途明确的辅助源码。Unix 终端模块移到 Artisan 测试目标内，Blade 算术 HTTP 源码移到独立验收生成器使用的 `tests/fixtures/`。命名检查通过 42 个成员、三类编译拒绝和符合规则的 Rust 命名。向隔离快照新增未登记的测试时，检查返回失败并准确报告其路径。

Linux x86_64 Rust 1.99.0 的独立测试宿主发现 Artisan 目标七项。以候选真实应用二进制定向运行脚本参数、工作目录和退出码，以及邮件与通知生成器的真实 PTY，共两项通过。证据保存在 `target/tmp/tooling-encoding/`。

Windows x64、Rust 1.99.0 的独立 Cargo 套件发现 Blade 算术和原生块两项。算术的首轮冷编译和并行 Clippy 等待触发启动器超时。串行诊断定位实际失败，运行中的 HTTP 进程占用 `debug/main.exe`，Artisan 启动器替换制品时收到 Windows 错误 5。算术夹具改为运行测试目录中的二进制副本。`cargo test --locked --offline --manifest-path tests/acceptance/Cargo.toml --test blade -- arithmetic --exact --nocapture` 通过，生成的独立消费者实际验证算术、HTML 与 JSON 错误、缓存、Artisan 启动脚本、关停和端口释放。 [运行入口](../../../tests/README.md#blade-的真实应用与原生块)

候选 `16b3311bd` 的原生块夹具初次运行把 rustup 的工具链参数传给了实际的 Cargo 二进制。改用独立验收包的 Cargo 入口后，锁定依赖和编译通过，随后 `view:cache` 暴露了 MSVC 主线程 1 MiB 栈溢出。独立消费者使用与应用骨架一致的 16 MiB 链接选项后，`--test blade -- native_consumer --exact --nocapture` 和该目标的严格 Clippy 均通过。覆盖真实 HTTP 原生块渲染、缓存、启动副作用检查和失败模板。原始日志见候选目录的 `windows-standalone-and-tutorials.log`。

2026-12-20，macOS arm64。按[固定框架与骨架](../plans/laravel-rebuild-baseline.md)的 Rust 测试组织方式，普通行为回归由 Cargo 发现。涉及重编应用和生成消费者的专项用独立测试清单，避免每次普通测试都重编多个特性组合。复跑见[测试入口](../../../tests/README.md)和[工程脚本](../../../scripts/README.md)。

## Windows 三语 Artisan 和验证器教程 {#windows-artisan-tutorials}

在冻结候选 `16b3311bd` 上通过构建守卫以 Windows x64、Rust 1.99.0 执行。教程的 `rustfmt` 子进程继承选定的工具链。Artisan 夹具集中处理 Windows 临时目录名，生成器用规范化的源码根核对报告落点，保留目录边界与摘要断言。

三语 Artisan 各提取 85 个正式文档示例，255 项全部通过。用 Windows PHP 8.2.9 与固定 Symfony Console v7.4.0 采集三类样式的普通和 ANSI 输出。参考终端宽度为 80，Windows 样式块有效宽度为 79。最终复验从外层注入 103 列，由临时 Cargo 消费者固定为 80 列。采集时将 PHP 的 CRLF 转为框架输出使用的 LF。Windows 和其他平台的夹具各自逐字节核对输出，静默和禁声继续检查空输出。Windows 参考摘要为 `d458455e7c61b1c06cb46439d0c92f9559632df95590f7a464faf09b8a5979e6`。 [固定宽度规则](https://github.com/symfony/console/blob/0bc0f45254b99c58d45a8fbf9fb955d46cbd1bb8/Style/SymfonyStyle.php#L47-L55) · [Windows 参考输出](artisan-tutorial/windows-style-docs-oracle.json)

表单请求与验证规则教程通过 29 次实际 Artisan 生成和发布调用。18 个生成文件保持预期摘要。独立生成测试覆盖真实 HTTP 请求的授权和验证失败，以及自定义规则的执行。证据位于候选目录的 `windows-tutorials-final.log` 和两份 `*-generator-commands-28636.json`。

## Windows 驱动验收宿主与凭据目录 {#windows-driver-fixtures}

2026-12-27 从 `1aeeeeaa5` 接续。Windows x64 上的 `driver_extensions_app` 在三库首次启动 Artisan 时均以 `0xc00000fd` 退出。验收宿主复用 Webhook 夹具的 MSVC 入口，在 16 MiB 线程中运行相同的当前线程 Tokio 应用。内容审核和 SMTP 按平台创建夹具目录，Unix 保留 0700；审核撤回凭据时恢复文件创建时的权限，再移除对应文件。

Rust 1.99.0 经 `artisan-db-sqlsrv` 跑通 `moderation_protocol` 的 `callback::sqlite`、`callback::mysql` 与 `callback::postgres`，覆盖真实 HTTP、Artisan、独立 Worker、文件挂载和密钥撤回。独立验收的 `moderation_protocol` 和 `driver_runtime` 通过严格 Clippy。阿里云图片和点播的现行 Rust 入口已通过 Cargo 发现。[私有素材入口](content-moderation/four-provider-recheck.md#private-media-https)

现场日志使用 `target/tmp/artisan-db-sqlsrv/moderation-credential-directory-{matrix,windows,final}.log`。本批 SMTP 夹具只做严格编译检查，完整 SMTP 路径和最终制品随集中验收执行。

## 已迁移的十个 Python 入口

以下旧路径相对原仓库的 `tests/`。实测候选为 `b4355ad2e` 叠加本批修改，用独占的 `testrs20` 工作流和干净源码，Rust 1.100.0。三语消费者从 Markdown 提取实际示例，测试代码在隔离源码中创建独立目标，退出时移除。框架及扩展的生产代码未改。

| 原入口 | Rust 入口 | 验收依据 |
|---|---|---|
| `localization/localization_standard_resources.py` | `localization_resources::catalogs` | 18 语种的键、占位符、方向、空分组、资源索引和来源。另测重复键、空文本与参数识别 |
| `localization/localization_bundled_http.py` | `localization_resources::bundled_http` | 真实应用 4 次启动，每次探测健康页并请求法语、瑞典语、日语。覆盖默认、通配符、候选列表、关闭协商、应用覆盖和内置回退 |
| `extensions/optional_features.py` | `optional_features` | 普通依赖树逐特性、预设、组合及完整模式，反查 22 条消费者关系，保留 Search 和 Scout 的区分 |
| `webhooks/features.py` | `webhook_features` | 分别构建关闭、客户端、服务端和双包。真实 Artisan 包发现、配置可见性、显式发布均通过 |
| `extensions/driver_extensions_docs.py` | `tutorials::filesystem_and_sms_custom_providers` | 提取三语 12 段示例，6 个编译消费者 |
| `webhooks/docs.py` | `tutorials::webhook_client_and_server` | 三语 6 个编译消费者，保留客户端、服务端全部指定公开入口 |
| `auth/password_tutorial_docs.py` | `tutorials::validation_and_exceptions` | 3 个 HTTP Kernel 消费者验证密码规则的成功、缺大写、缺符号分支 |
| `http/validation_entries_docs.py` | 同上 | 3 个消费者验证直接校验、条件字段、重定向、错误和旧输入 |
| `http/error_tutorial_docs.py` | 同上 | 12 个真实 HTTP 消费者验证报告、异常类型、异步页面和会话响应 |
| `http/request_tutorial_docs.py` | `tutorials::request_kernel_and_database_validation` | 3 个请求消费者和 3 个隔离 MySQL 消费者，覆盖签名、输入、规则和数据库校验。缺少独立容器时直接失败 |

## 对照与实测

- 对照旧资源、依赖树和 HTTP 脚本。生产环境必须将随机监听地址设为 `APP_URL`。语言协商关闭时使用明确的 `APP_LOCALE=en`，消除宿主机语言差异。原 HTTP 脚本加上这两个夹具前提后四组均通过。
- 旧生成消费者对路由注册返回值、签名 URL 和 DNS 配置结果的处理已过时。保留错误传播，按三语教程和当前实现断言无效签名精确返回 403。验证器提供明确语言配置。异常日志分别核对错误消息、条数、每次请求的访问日志及状态，避免漏掉重复报告。修复三语 Webhook 示例的调度签名，保留 `--scope=billing`。
- 根清单 `cargo metadata --no-deps --locked` 对照原始 `09316fe4f` 的测试目标。以包、名称、源码路径和必需特性为键，810 个全部保留，新增 `optional_features`。这项对照不包含动态生成目标和独立验收清单。
- 根应用 `init` 31、`localization_resources` 10、`maintenance_http` 3、`optional_features` 2、`welcome` 38，共 84 项通过。独立清单 5 个测试通过，其中三语示例生成的 36 个测试全部通过。MySQL 使用 `mysql:8.4` 临时容器，未连接开发库。Rust 1.99.0 仅验证独立套件 `--no-run`。
- 构建守卫等 8 个工程文件移到 `scripts/`。`scripts/check` 与 `scripts/check.bat` 同目录。原守卫 44 项通过，新增跨目录、带空格参数和退出码 37 的回归后 45 项通过，Windows Job Object 测试按原平台条件跳过。交付依赖测试 1 项及 41 个包的命名检查通过。
- 三语站点构建通过，Vite 提示部分分块压缩后超过 500 kB。Chrome 对 Webhook、驱动扩展、HTTP 异常的三语检查覆盖根路径和 `/docs/`，共 30 项通过。根工作区和独立套件均通过格式检查和全目标严格 Clippy。

## 后续批次

迁移收口见[第 95 批验收](#testing-rust-batch-95)，候选恢复过程见[第 93 批停点与恢复](#testing-rust-resume)。下表为早期盘点，保留用于追溯。

按 `git ls-files '*tests/*.py'` 复核每批清单。验收快照尚有 164 个 Python 文件，含共享夹具、浏览器和平台编排，不等于 164 项测试。并行开发新增的 `tests/admin/identifiers.py` 已计入。后续并行提交 `aba84f042` 增加 `tests/admin/role_contract.py`，下表以合并后的 165 个文件为准。尚未完成的入口继续执行原脚本，不能由上面的结果推断通过。

| 顺序 | 范围 | 退出条件 |
|---|---|---|
| 1 | 根应用配置、安装、命令行、认证、生成器、日志、语言、通知、广播和前端，共 35 个 | 原样编译消费者，复验安装重跑、终端输入与取消、跨进程和三语示例。保留原生 Windows 覆盖 |
| 2 | 数据库、缓存、队列、存储、共享助手及扩展组合，共 36 个 | 先拆出 Rust 业务断言，保留三库、Redis、Worker、服务进程与故障注入的隔离条件，逐一核对调用入口 |
| 3 | 后台、内容审核和 Webhook 共 64 个，另有 2 个业务模块入口 | 保留真实浏览器、二进制、回调、重放、故障恢复、租户和权限边界 |
| 4 | 框架及官方扩展共 27 个，文档 CLI 1 个 | 按包迁移并复验独立消费者和组合模式。仅平台与工程工具可在职责明确后独立管理 |

本批未实测原生 Windows、Linux 和其余专项，未执行全仓全部测试。旧版本的账本命令按其对应提交保留。

## 第二轮分批迁移

本轮从 165 个 Python 文件起算，按各批实际删除或新增单列。上表保留首轮交接基线。

- 环境文件（2 个）。macOS 隔离快照上对照旧入口和 `--test environment`，独立消费者均通过原 30 项，含多进程锁测试。两版均实跑 `install:init --extensions=grpc --without-migration --no-interaction`，核对原始变量引用、注释、单个应用密钥和锁文件。新入口每次另建应用副本。对比 `--prepare-only` 生成的清单、4 个正式模块及测试文件一致。独立清单格式、严格 Clippy 通过，Rust 1.99.0 编译该测试通过，未复验原生 Windows。参见[跨平台入口](environment-file/README.md)。
- Settings（2 个 Rust 迁移、1 个工程夹具归位）。旧版安装开关、SQLite 教程基线通过。新版应用两种构建验证包发现、按需建表、字段、回滚和数据保留，缓存配置后实测 HTTP 健康检查及关停。共 2 次应用测试与关联的 13 项 HTTP 回归通过。直接从三语教程提取的消费者分别通过 SQLite、隔离 MySQL 8.4 和 PostgreSQL 18，共 9 项。MySQL 路径同时实测 Redis 8 的创建、就绪与回收，不据此推断全部 Redis 协调场景已复验。容器和信号编排保留在 `scripts/fixtures/settings_coordination.py`，参见 [Settings 入口](../../../tests/README.md#settings)。
- 数据库隔离（2 个 Rust 迁移、2 个工程夹具归位）。原两套 Python 生命周期测试通过，现由 [Rust 入口](../../../tests/acceptance/tests/database_fixtures.rs) 启动独立探针。macOS 实测 Rust 1.99.0、MySQL 8.4.13 和 PostgreSQL 18.7，成功、返回 37、SIGTERM 取消后均检查标签容器、卷及并存实例的 `SELECT 42`。两个夹具实现原样移入 `scripts/fixtures/`。新路径的 MySQL 表目录和限定范围清理、Settings 的 PostgreSQL 与 Redis 组合通过。主备脚本仅检查加载和命令行，未复验主备切换及 Windows CTRL_BREAK。
  Passport 首次编译接近磁盘停线时主动取消，仅回收本工作流已结束的增量会话。新建隔离 MySQL 后从头重跑 `--test passport_install` 通过（341 秒），覆盖初次安装、重编译、失败恢复、终端交互、前缀和 Passport／Sanctum 独立撤销。
- 三语日志、表单请求和校验规则（3 个 Rust 迁移）。旧日志提取器遇到新增的 RequestId 示例就报错。新入口通过实际提取器验证请求 ID，调整路由注册返回值和响应构造，让浏览器日志夹具返回明确的 HTML 类型。实跑含 Pail 的三语 Rust 和 JSON 示例共 48 项，全部通过。生成器实跑 14 条表单请求命令、15 条规则命令，核对三语生成结果、同名类型、发布与定制模板，18 个文件在 Rust 1.99.0 格式化前后摘要一致。两套生成源码的真实 HTTP 消费者通过，覆盖默认拒绝、授权、字段过滤、隐式校验和 nullable。见[复验命令](../../../tests/README.md#日志、表单请求和规则)。本次生成器验收使用独立临时工具链中的 rustfmt 组件。

- API 导出工具原样移至 `scripts/docs/build_api.py`。原 Python CLI 七项拒绝路径对照通过，Rust 1.99 的 `api_cli` 通过 8 项，新增临时 Git 工作区真实导出、提交及源文件清单、Rustdoc 类型页校验。独立套件格式和严格 Clippy、三语内容及 VitePress 普通构建、Chrome 桌面及移动布局在根路径和 `/docs/` 的 API 导航通过。未重建全工作区 Rustdoc。另将生成器和日志复验命令分开，每次仅传一个 Cargo 测试过滤词。

- Blade 的两个 Python 入口现由 [独立套件](../../../tests/README.md#blade-的真实应用与原生块)运行。原生消费者迁移前后通过相同的 29 个构建和部署阶段与三语 24 次并发请求，含七类应失败的编译、无工具链部署、模板增删改与业务副作用。原算术脚本只设置随机端口时生产模式返回 400。在隔离对照中只将 APP_URL 设为同一地址即通过，Rust 用现有 HTTP 助手统一设置两者。实测算术与边界模板、弃用日志、JSON 与 HTML 500、恢复、HEAD、健康检查、缓存、Artisan 启动脚本、SIGINT 退出 0 和端口释放。共用助手关联的本地化 10 项、维护模式 3 项及 Settings 关闭与启用各 1 项均通过。独立套件格式、严格 Clippy 与 Rust 1.99 编译通过。

- Artisan 终端的树形、进度、分区编辑器和样式问答四个 Python 入口迁入对应的六个框架测试。复用已有 libc 和 rustix，不新增应用依赖。原编辑器的 33 项里 4 项失败，独立框架应用没有读取骨架的 APP_LOCALE。CLI 和 HTTP 夹具在启动阶段固定英语，原向量不变。旧入口复跑 33/33 和取消退出 130 通过。Rust 版共通过 44 个测试，测试报告另列 15 项 ignored，含按需显式调起的子进程入口，不计入通过数。树形 6 例、样式 5+2+2 例、分区 33 例及中断恢复的五份 JSON 报告逐份一致，进度与颜色等 10 组两侧通过。覆盖隐藏输入、错误流、恢复终端属性与真实退出码。见[复验命令](../../../tests/README.md#artisan-真实终端)。

- 工程脚本补查。框架目录中的两个时区生成器移至 `scripts/calendar/`，保留来源、许可、输入校验与输出位置。使用四个 SHA-256 与项目固定值一致的输入（IANA 2025b 的数据和代码包、PHP 8.5.0 的两个头文件），独立重建时区规则、标识符、缩写、TZif 索引和数据共五个文件，逐字节一致。两个错误输入均被拒绝。时区生成器与文档导出器均在 165 个测试目录 Python 文件的统计范围外。

### 第二轮检查点（2026-12-20）

以 `b57d773d3` 的 165 个文件为基准，至 `ae8b638ec` 已迁移 16 个测试入口、归集 3 个工程夹具，剩余 146 个。按上表顺序分别为 21 个应用入口、32 个基础设施及组合入口、66 个后台与专项入口、27 个包内入口。未迁移项仍须按原要求逐项执行。应用从安装交互、命令行和语言开始继续。时区生成器不计入测试迁移数。

macOS 隔离源码使用守卫 `--final-checks` 通过工作区格式及 `cargo clippy --workspace --all-targets --locked -- -D warnings`。独立清单另查格式、严格 Clippy、Rust 1.99 锁定编译和上述专项。不表示工作区全部测试、Windows、Linux 或发布矩阵通过。

### 应用终端与语言发布（2026-12-20）

- 将安装取消、邮件与通知生成器、18 语控制台及发布保护三个入口移入 [artisan_entry](../../../tests/console/artisan_entry/terminal.rs)。应用和框架共享伪终端助手。仅为 Unix 测试添加锁文件中已有的两个依赖，普通应用依赖树逐字节一致。
- 旧取消测试通过。原生成器将参数解析失败也视为退出 1，且将法语内置提示当作英语。按仓内命令契约区分解析错误 2、取消 1，验证法语提示并单测无内置资源时的英语回退。修正上述预期后，原 26 组对话通过。原语言测试强制复制不存在的可选应用目录，改为按实际存在情况复制后通过。新入口逐一检查 18 语帮助、未知命令、36 组交互、发布与强制覆盖、应用自定义内容保护、许可和终端恢复。
- macOS 隔离源码实跑应用两个测试目标共 17 项通过，框架六个终端测试目标共 44 项通过。五份终端 JSON 与原报告一致。未在 Windows 或 Linux 复测。
- 以 `484e3118f` 加本批变更运行守卫全工作区格式及严格 Clippy 通过。首轮 165 个文件中已迁移 19 个测试入口、归集 3 个工程夹具，余 143 个。

### Search 数据库组合（2026-12-20）

- 将 `extensions/search_database_acceptance.py` 改为 [search_database](../../../tests/README.md#search-和-scout)，复用现有数据库夹具。以 `0b2ec108f` 加本批改动在 macOS 验收，真实 HTTP 搜索、索引和排序、模型写入、提交与回滚、软删除、队列重载和分块导入均通过。保留框架、写入及 Scout 各组数量断言、执行时限和串行约束。
- 旧入口、新入口和移除原文件后的复测均在各自新建的 MySQL 与 PostgreSQL 中通过，逐名对照分别为 7 项和 10 项。独立清单格式、全目标严格 Clippy 和 Rust 1.99 锁定编译通过。未复验 Windows 和 Linux。
- 按本轮 165 个文件起算，20 个测试入口已迁移、3 个工程夹具归位，余 142 个。应用 18 个，基础设施与组合 31 个，后台及专项含模块 66 个，包内 27 个。

### 迁移后的品牌与交付检查（2026-12-20）

全仓品牌检查额外检出 23 条问题。修复独立测试库的引入名称和 Search 夹具标识，保留独立包名及锁文件。六行依赖或协议样例的登记路径跟随交付、广播和浏览器测试迁移，逐行内容、次数及检查逻辑不变。复验正式文件通过，来源与外部契约共 65 行。品牌检查的正反例 16 项、交付依赖 1 项通过。

以 `2906fc758` 加本批修改复验独立套件格式、全特性全目标严格 Clippy 和 Rust 1.99 全特性锁定编译，包含 Admin SPA。复跑 API 8 项、数据库生命周期 2 项、Search 和 Scout 的 7 + 10 项通过。未在本批执行 Admin 浏览器矩阵。

### 内部工程脚本归位（2026-12-20）

原 `.agents/project/tools/` 的 6 个共用入口已迁至 [scripts/audit](../../../scripts/README.md#审计与固定来源)，不计入 165 个测试文件。历史验收快照中的专项复现夹具和原始命令保留。禁用标识及分类数据、负例样本独立保存。迁移前后来源、示例、文案与禁用标识四组表达式及标志相同，未增加跳过路径。对检查器自身的拼写样例、来源链接和固定检出目录逐项登记了 16 行。

- 正式扫描 81 行通过，16 个正反例通过。隔离 Git 样例中的分类输出与命名盘点逐项相同，两个工具均拒绝越界输出。未重跑全仓语法树盘点。
- 固定清单的 14 份来源均经摘要校验，迁移前后文件逐字节一致。扩展参考脚本核对了命令行帮助和缺参拒绝。仓库未跟踪历史 PHP 脚本，本批未复验 PHP 对照及篡改矩阵。

### Horizon 进程与安装（2026-12-20）

以 `b10efcfa0` 和本批改动在隔离源码中预构建一次应用。包内 `{install,monitor_cadence,command_handler,output,work,purge}_acceptance.py` 对应独立清单的 `horizon` 目标六项。旧用例实跑暴露了独立 Supervisor 身份缺失和无效参数退出码预期过时，见 [Horizon 账本](horizon/README.md)。修复后对照通过，旧 work 只在临时副本调整了参数错误码，Rust 还验证了出错选项与输入。删除脚本后 Redis 8.12.2 再跑六项通过（42.70 秒），包含实际进程信号与孤儿回收。

- 包 configuration、installation、options 常规 20 项及隔离 Redis 配置和 runtime 同机控制各 1 项通过。包及独立清单严格 Clippy、工作区及独立清单格式、三语站点构建和正式标识检查通过。最低版本 Rust 1.99.0 编译独立清单全部特性测试，运行平台为 macOS arm64，未在 Linux 和 Windows 实测。
- 原 142 个中余 136 个。并行新增的 `tests/admin/blog_tokens.py` 另计，当前共 137 个。Redis 容器启动器仍是下一批待迁移入口。

### Redis 进程夹具（2026-12-20）

`55ad58d9a` 加本批变更。包内 `redis_acceptance.py` 迁至 [horizon-redis](../../../scripts/README.md#horizon-专用-redis)，六组 Horizon 验收通过 Cargo 直接启动该二进制，移除 Python 启动器后复跑 6/6（42.30 秒）。每轮按随机标签核对所有权、按 ID 回收，临时目录继承守卫。独立清单格式、严格 Clippy 及 Rust 1.99.0 全特性测试编译通过。

- macOS 上 Redis 8.12.2、MySQL 8.4.13、PostgreSQL 18.7 生命周期 3/3 通过。逐组保留一个实例，逐轮检查另一实例的临时挂载、返回 0、返回 37、定向取消、容器和卷回收，再查询保留实例得到 42。
- 直接启动器执行包内隔离配置测试 1/1 通过。无命令、不可执行子命令均失败，后者核对本轮容器已删除。Windows 控制台事件与 Linux 未实测。原 142 个余 135 个，另有并行新增 1 个。

### Horizon Master、Supervisor 和所有权（2026-12-20）

基于 `ca3da47df` 的 macOS 隔离应用、Redis 8.12.2。旧脚本六次执行后，逐组核对 [Horizon 入口](../../../tests/README.md#horizon-进程验收)。移除四个脚本后 12 项全部通过（206.60 秒），包含此前六项。独立清单格式、严格 Clippy 和 Rust 1.99.0 全特性测试编译通过。

| 包内原脚本 | 独立清单中的测试组 | 实测范围 |
|---|---|---|
| `master_command_acceptance.py` | `master` | 并发读 FIFO、暂停部署、工作目录失败和恢复、父子 PID 更换、正常与快速重启相反的完成顺序和各一次完成、输出与退出策略 |
| `ownership_acceptance.py` | `ownership` | 同时暂停两级父进程、原子替换令牌、轮询和 BLPOP、零领取、唯一通知、旧进程拒绝、新进程消费、普通 Worker、继任者命令与心跳 |
| `custom_command_queue_acceptance.py` | `custom` | Redis 和文件传输、作用域、重新部署、同名接管时仅保留继任者命令 |
| `supervisor_commands_acceptance.py` | `supervisor` | 暂停、恢复、重启、扩缩容、排空和退出码、启动失败事件及在途进程计数上限 |

Redis 直连分支使用同一启动器新建的独占实例，单独复跑轮询接管通过。未在 Linux 容器及 Windows 原生执行。原 142 个余 131 个，新增 1 个另计。

补验记录。以上两批 `55ad58d9a` 与 `ca3da47df` 在推送前只跑了相关严格检查，推送后按各自 Git 源码分别完成守卫 `--final-checks`，全仓格式、工作区全部目标严格 Clippy 均通过。前者首次全仓检查在接近 32 GB 停线时主动中断，取得锁后只清理本工作流已结束的增量会话，保留依赖和应用，重跑通过。三语站点重建后 `/` 与 `/docs/` 在桌面和移动端共 12 项浏览器检查通过。

在并行合入 CMS 和后台资源后的 `c318f0e82` 叠加本批改动，守卫 `--final-checks` 全仓格式和工作区严格 Clippy 通过。运行时对照的候选仍为本节开头记录的版本。

### Horizon 进程树和故障切换（2026-12-20）

基于 `6b79c093c` 加本批修改。旧 `process_acceptance.py` 和 `metadata_recovery_acceptance.py` 分别完成真实浏览器与进程验收、四组主从故障验收。删除两份脚本，在独立清单运行 [Horizon 全套](../../../tests/README.md#horizon-进程验收) 17 项通过。新入口为 `process::lifecycle` 和 `promotion::{short,missing_owner,replacement_owner,prolonged}`。

- macOS arm64、Redis 8.12.2、Chrome 桌面和移动视口。验证真实 Master、Supervisor、Worker、授权及监控写入、维护模式、信号、队列拆分顺序和前导空格、内存、60 秒冷却、重启及断连后进程树回收。使用有序 JSON 映射以免客户端重排实际队列键。
- 两个一次性 Redis 节点、真实复制、可断开的 TCP 代理和实际提升。短断连保留有效所有权。令牌缺失、被替换或持续失联时拒绝过期进程，核对任务未被提前领取、继任者完成、无遗留子进程。未执行 Linux 和 Windows 分支。
- 独立清单格式、全目标全特性严格 Clippy、Rust 1.99 锁定编译、项目守卫 `--final-checks` 均通过。初次全套复跑触及 32 GB 停线，按锁协调清理后复查可用约 87 GB。未把中断当作通过。重跑时合并构建 Horizon、Pulse 和 Telescope 的示例，Horizon 测试在本批独立源码运行。

### Pulse 与 Telescope（2026-12-20）

macOS arm64，在 `6b79c093c` 的隔离源码中叠加 Horizon 进程批和本批变更。原六个 Python 文件逐组对照后删除。[复跑命令](../../../tests/README.md#pulse-与-telescope) 使用独立清单，真实应用示例在外层同次构建。Pulse 2/2、Telescope 7/7，旧版测试的 SQLite 和 MySQL 两种存储、两种队列各跑一次，共四组 Worker。独立清单格式、严格 Clippy、最低工具链 1.99 全特性锁定编译、守卫全仓格式与工作区严格 Clippy 通过。

| 包内原入口 | 当前测试 | 结果与修正 |
|---|---|---|
| Pulse 的 configuration、transport | `server_name_in_configuration_cache`、`disconnect_ends_request_once` | 补齐示例缺失的应用语言。Provider 与已发布配置的主机名、覆盖和清缓存。客户端断流前无写入，之后仅一次慢请求且至少 150 ms，两项用户计数各一次 |
| Telescope 的 install、http | `install_and_publish_preserve_overrides`、`dashboard_and_disabled_recording` | 重复安装、发布和应用定制。自定义域名、路径、禁用零写入。Chrome 桌面与移动视口验证授权、监控、轮询、暂停、任务和页面安全。按当前 `HttpError::TokenMismatch` 核对 403 与 `x-csrf-error: token-mismatch`，旧断言为 419 |
| sensitive_http | `redact_sensitive_requests_only` | 实际 HTTP 200、403、响应令牌不变，存储只留安全元数据。普通路由继续记录请求、SQL、邮件。补验缺失视图入队前失败且两张队列表均为空 |
| sensitive_worker | `worker::{database,redis,mysql_database,mysql_redis}` | 注册以前未编译的验收示例，读取队列表改用 `get_rows()`。当前邮件在入队前渲染，用单独的回环 SMTP 554 拒收验证解密后失败。按通知作业高于 Worker 选项的策略显式设置一次尝试。每组 3 个作业中两个加密、一个失败，Mailpit 各收到两封。核对上下文、无敏感记录、后一普通任务正常记录、无遗留任务 |

本批未访问外部邮件服务，未执行 Linux、Windows 和跨主机环境。

包内现有单元和集成测试 130 项通过。默认忽略的原生 Redis 监听测试在独立 Redis 8.12.2 运行，1/1 通过。首次无旧脚本复跑误用另一快照的旧验收库，刷新隔离源码中的验收库输入后重编并复跑。原 142 个文件余 123 个，并行新增入口另计。

### Redis 连接恢复与 Sentinel（2026-12-20）

在 macOS arm64 的隔离快照对照旧 redis_recovery_acceptance 和 redis_sentinel_acceptance 两个入口。旧版 7 项读写恢复、单哨兵和三哨兵各 1 项通过。移除脚本后按[复跑步骤](../../../tests/README.md#redis-恢复与-sentinel)连续三轮各 3/3 通过。逐项核对底层七个用例，显式执行两次隔离的 sentinel_takeover。验证复制就绪、单哨兵与多数派切换、少数派禁止写入和数据库 4 隔离。未使用已有 Redis、Linux 或 Windows 主机。

- 两个目标用一次 Cargo 调用生成。内层命令清除外层传入的五项包元数据，保留守卫目录、工具链和锁文件。切换到全仓 Clippy 再返回仍观察到 ring 重编。相同测试直接复用时，第三轮内层构建耗时 0.22 秒，三项实测 20.11 秒，外层等构建锁等耗时约 93 秒，合计 113.14 秒。
- 独立清单格式、全目标全特性严格 Clippy 和 Rust 1.99 锁定编译通过。首次全仓严格检查临近磁盘停线主动中断，取得锁后清理本工作流空闲增量目录，保留产物和日志。
- 两轮全仓检查在磁盘余量不足时提前中止。复用已完成的构建，纳入并行 CMS 提交 `6c6634ac0` 后，守卫 `--final-checks` 全仓格式和严格 Clippy 通过。共享 Docker 夹具另复跑 Telescope 的 SQLite/MySQL × database/Redis 四个 Worker 场景，4/4 通过。原 142 个文件余 121 个，另有并行新增的一个入口。

### 监听器、队列防抖与断连（2026-12-20）

[独立清单的 queue 入口](../../../tests/README.md#队列监听器防抖恢复和-redis-断连)在 macOS arm64 运行。原三个 Python 入口替换为以下三项。两个生成同名 main 的场景在进程内互斥。使用 Cargo 的 JSON 产物记录选择当前可执行文件，避免从缓存中任取旧文件。

- `listener_consumer`。守卫关闭调试信息后，旧代码按 profile 匹配到两份 Serde。按框架清单同时匹配 derive、rc 和 profile，断言只有一个候选。旧脚本在隔离快照修正筛选后复跑，Rust 版生成事件、通用和指定事件两种监听器，以 `rustc -Dwarnings` 编译外部应用并实际注册。
- `debounce_recovery`。旧脚本和新入口均覆盖两组真实 SQLite 任务与文件缓存。缓存缺失时两次释放，任务数保持 2。恢复后依次 debounced 和 deleted，任务和失败表均为 0。
- `worker_disconnect`。旧脚本两次单独 CLIENT KILL，20 秒内 Worker 未停，日志显示 GET 继续成功。当前读操作会重试。核对独占 Docker 标签、地址及容器后，临时将监听移到容器内未发布端口并断开其他连接。旧入口在隔离夹具补足故障时长后与 Rust 版都观察到存储错误。保留 20 秒等待、唯一 stopped 事件、退出码 0 和零任务断言。停止模式报告 lost_connection，继续模式恢复监听并执行 queue:restart 后报告 restart_signal。
- 第一轮 Rust 实测 3/3，383.79 秒。移除旧脚本，在 `cf446b0ad` 上叠加本批后复跑 3/3，8.95 秒，三次内层构建各 0.19 至 0.20 秒。Rust 1.99 独立锁定编译、独立清单格式及严格 Clippy 通过。未验证 Linux 和 Windows。原 142 个文件余 118 个，并行新增另计。
- 全仓检查首次接近停线时主动中止，取得锁后回收约 5 GiB 空闲增量。本批重跑通过守卫 `--final-checks` 的全仓格式与所有目标严格 Clippy。

### Artisan 三语教程消费者（2026-12-20）

[复跑步骤](../../../tests/README.md#artisan-三语示例)。原 artisan_tutorial_docs.py 只生成源文件。新入口逐章节从当前文档提取示例，在隔离应用中同时编译并执行断言。覆盖三种语言各 85 个示例，保留三个交互模式入口。

- 修复前，新旧生成器各生成 255 组消费者。按项目 Rust 1.99.0 的工具链清单校验临时 rustfmt 组件，格式化后两个源文件均为 19,211 行，SHA-256 均为 `eafe0899670bbd35402e8c77038d8a20800a29a6d369629624ee7bbda97cf360`。实际编译暴露 24 条错误，修复三个对 line 返回值的错误用法并将事件示例的动态命令改为实现 ArtisanCommand。
- 首轮运行 237 通过、18 失败。按 CommandIo 实际输出检查 info 写入 stderr 且 stdout 不重复，保留进度、格式和输出断言。非交互 confirm 需要明确默认值，三语示例均显式默认拒绝。未调整框架行为。
- macOS arm64，在 `7dd97dd1e` 上叠加本批，实际根应用消费者 255/255，无忽略。独立清单格式、模板格式、严格 Clippy 和 Rust 1.99 锁定编译通过。切换前清理嵌套 Cargo 传入的空 CARGO_PKG_VERSION_PRE 后，项目守卫全仓格式及严格 Clippy（12.56 秒）和随后消费者复跑（7.70 秒）均未见 ring 重编。首次切换仍有重编，未将本机时间视作通用指标。
- 三语内容、站点构建、Artisan 专项和通用浏览器检查各 12 个视口组合，以及根路径和子路径的导航、锚点检查通过。站点存在大于 500 kB 的分块提示。未实测三个可选交互输入模式、Linux 或 Windows。本轮原清单余 117 个 Python 文件，另计并行新增。

### Redis 集群确认丢失（2026-12-20）

[复跑步骤](../../../tests/README.md#redis-集群写入确认)。Rust 回环代理取代 redis_cluster_proxy.py 和启动脚本内联的 Python，保留十个回环端口、独立网络、内存数据目录、就绪与丢包标记。每个筛选要求实际通过一项测试，避免改名后执行零项。

- macOS arm64，Docker Redis 8.12.2。原代理 7/7（21.89 秒），新代理 7/7（22.93 秒），对比通过的用例名完全一致。实测 Horizon 元数据和队列、跨分片命令与锁、独立锁库清理、标签、原子限流、迁移和丢确认后不重放写入、真实 Worker 限流。回收后无本批容器或网络残留。分段请求与确认的独立回归 1/1，第二条连接的确认正常返回。
- 在 `9623178e3` 上叠加本批通过独立清单格式、全功能严格 Clippy、Rust 1.99 锁定测试编译和守卫全仓格式、所有目标严格 Clippy。仅在取得锁后回收本工作流空闲增量，保留依赖和目标程序。未复测 TLS 专项、Linux 和 Windows。原 142 个中剩余 116 个，并行新增另计。

### 独立包发现与配置缓存（2026-12-20）

[复跑步骤](../../../tests/README.md#独立包宿主)。合并 verify.py、verify_config_section.py 到独立工作区旁的 verify.rs，由独立验收清单编译。仅限隔离应用，要求 MySQL 容器标识和回环映射与验收 URL 相符，禁用外部开发数据库。

- macOS arm64，基于 `0c1e6d594`，Rust 1.99，原两套脚本通过。新入口实测无锁首次解析、持锁重跑和额外未启用宿主，独立锁文件均与原流程逐字节一致。重跑两个宿主构建各 0.16 秒。启用与关闭模式共用缓存，工作区别名和应用隔离 2/2。
- 真实 HTTP 与 Artisan 验证包外资源、翻译和组件覆盖、空 PATH、清单缺失、破损、重建、清除和自定义位置，旧清单未让关闭模式恢复包路由、命令或资源。配置缓存和清除前后验证 v2、v3 的 200 和 404。SQLite 插入、计数和回滚删表，独立 MySQL 8.4.13 迁移及回滚通过。
- 独立清单格式、全功能严格 Clippy、最低工具链锁定测试编译和全仓守卫最终检查通过。宿主未启用 crypto-glue、imgalifier-avif、rav1e 的补丁，Cargo 提示未使用。未实测其他系统。原 142 个文件剩 114 个，另计并行新增。

### 真实数据库 TLS 与快照（2026-12-20）

[复跑步骤](../../../tests/README.md#数据库-tls-与快照)。两个 tls_smoke.py 合并为 database_tls，复用隔离 Docker 服务、守卫和 Cargo 产物定位。锁文件只新增已有的 socket2、form_urlencoded 两条直接引用。一次构建 database_sql，所有子用例都要实际执行且只通过一项。

- macOS arm64，Rust 1.99，本地 Docker MySQL 8.4.13、PostgreSQL 18.7，客户端 MySQL 8.4.13、PostgreSQL 18.6。MariaDB 的同名工具不参与 MySQL 验证。MySQL 客户端来自按 Homebrew 清单校验 SHA-256 的临时安装包，仅在工作流中指定库目录。
- 旧入口 5/5。Rust 初跑和移除旧入口后的复验均为 5/5，逐项比对通过名称一致。MySQL 证书链、服务器身份、双向认证、查询与 Artisan 快照，PostgreSQL 传输模式、双向认证、启动参数、不可用写端、SQL 与含 42 的归档恢复。拒连测试保留不监听的回环端口，最后一轮 PostgreSQL 快照耗时 119.85 秒。
- 共用服务回归包括真实 Telescope Worker 4/4、Redis 恢复和哨兵 3/3。以 `01d947789` 叠加本批通过守卫全仓最终检查、独立清单格式、严格 Clippy 与 Rust 1.99 锁定测试编译。未实测其他系统。原清单余 112 个文件，另计并行新增。

### HTTP 会话与迁移跨主备切换（2026-12-20）

[复跑步骤](../../../tests/README.md#数据库主备切换)。原 postgres_promotion_acceptance.py 的两种驱动均迁为 Rust。抽出 Horizon 的回环连接切换代理，按网络 ID、容器标识与各自随机标签回收资源。Webhook 和 Reverb 仍在使用 Python backend_gate，待两个消费者迁移后再删除。

- macOS arm64，Rust 1.99 默认应用。原 PostgreSQL 与 MySQL 脚本通过，新入口及删除旧入口后重跑均为 2/2。MySQL 8.4.13 追平 GTID、提升只读备库，PostgreSQL 18.7 等待 WAL 回放、执行 pg_promote。先确认迁移账本、会话和探针 7 均已复制，断开现有连接并停止原主。同一 HTTP 进程与 Cookie 经原地址更新原会话，迁移状态、单步回滚减一、重跑恢复原数量、探针保留均通过。
- 同一代理的 Horizon 接管回归 4/4，容器扩展后的数据库 TLS 完整五项通过。以 `a7ebbda23` 叠加本批通过独立清单格式、严格 Clippy、Rust 1.99 锁定测试编译和守卫全仓最终检查。未实测其他系统或跨主机。原清单余 111 个。

### 数据库词条和文本翻译（2026-12-20）

[复跑步骤](../../../tests/README.md#数据库词条与文本翻译)。localization_database_acceptance.py 和 translate_acceptance.py 合并为独立 Rust 目标，共用两个真实宿主的构建结果。三库分别使用临时 SQLite、标记过的 Docker MySQL 8.4.13 和 PostgreSQL 18.7。

- 旧入口把 HTTP 400 误报为等待监听超时。实测同一接口收到 127.0.0.1 的 Host 返回 400，localhost 返回 200。生产配置在回环地址默认派生 localhost，给旧脚本显式指定 APP_URL=http://127.0.0.1 后三库及翻译均通过。Rust 复用真实监听地址配置 APP_URL，未修改框架主机校验。
- macOS arm64，Rust 1.99，在 `57fc6893c` 叠加本批。新入口 4/4，删除旧脚本后复跑 4/4。覆盖缺表启动失败、重复发布、迁移、文件回退、刷新失败不替换有效值、空字符串和 JSON 词条、三应用隔离、无默认服务、配置缓存与清除、队列 Worker 回执。预构建 118.33 秒，最终复跑 12.12 秒，各进程复用相同缓存。
- 守卫全仓最终检查、独立格式、全功能严格 Clippy、Rust 1.99 锁定测试编译通过。供应商协议和 Linux 运行镜像为独立专项，未访问付费服务。原清单余 109 个。

### 七家翻译协议（2026-12-20）

[复跑步骤](../../../tests/README.md#数据库词条与文本翻译)。`translate_protocol_acceptance.py` 迁入 `localization::protocol`，复用上批两个宿主。仅独立验收清单增加请求解析和验签依赖。

- macOS arm64，在 `f61ab4e43` 叠加本批。原脚本 a/b/c 逐组通过，Rust 独立 3/3，删除原脚本后连同 SQLite、MySQL、PostgreSQL 和翻译 Worker 复跑 7/7，耗时 27.06 秒。逐次核对 Artisan 退出码、请求数量、事件顺序和错误脱敏，并比对旧入口 40、70、46 行完整事件日志的 SHA-256。
- DeepL、LibreTranslate、腾讯、阿里云、百度、Azure、Google 使用本机回环夹具。覆盖语言映射、表单、签名、业务错误、307、超时、凭据不写入配置缓存、OAuth 失败、刷新与复用。没有向供应商发请求，未实测外部账户或其他平台。
- 独立格式、全功能严格 Clippy、Rust 1.99 锁定全目标测试编译及守卫全仓最终检查通过。原清单余 108 个，另有新增的 Admin 用例。

### 扩展停用、自定义驱动和短信跨进程验收（2026-12-20）

[复跑步骤](../../../tests/README.md#自定义驱动与扩展停用)。macOS arm64，Rust 1.99，锁文件构建。旧的三个 Python 入口均使用同一隔离源码和本机 Docker 夹具对照。未向真实短信服务发请求。

- `extensions/extension_queue_redis.py` → `extension_queue`。先独立构建 main，再用 Cargo 测试清单产出的 main 复跑。三种未完任务都阻止 `uninstall:sms`，任务内容与分值、SQLite 业务行、清单和环境配置不变。只剩通知令牌时进入故障注入的依赖树预检，令牌仍在。
- `extensions/driver_extensions_acceptance.py` → `custom_providers`。四次独立进程在配置缓存前后各走 HTTP 和 Artisan，存储计数连续、URL 与短信单次收据一致，缓存后的错误端点未生效。
- `extensions/driver_extensions_workers.py` → `provider_workers`。SQLite 文件缓存、MySQL 8.4.13 Redis 缓存、PostgreSQL 18.7 数据库缓存，分别走 database 和 Redis 8 队列。每组两次即时发送、四次派发和四个独立 Worker，核对消息 UUIDv7、凭据隔离、队列清空、没有短信专用表。共享的 sms_worker.py 和 mock.py 仍有其他调用方，未计入本批。
- 在 `a9728fc48` 叠加本批，移除原调用入口后 5/5 通过，复用缓存 22.00 秒。独立格式、全功能严格 Clippy、最低工具链锁定测试编译和守卫全仓最终检查通过。并发构建期间触及 32 GB，守卫清理后重新构建。未实测其他平台。原清单余 105 个。

### Webhook 交付许可（2026-12-20）

[复跑步骤](../../../scripts/README.md#webhook-制品许可)。原 `webhooks/licenses.py` 的依赖锁定、原文与制品比对迁至独立验收清单的 `webhook-licenses`，工程入口位于 scripts，依赖仅在验收套件的 delivery 功能中启用。根 Cargo 清单和锁文件未改。

- 在 `c741f0e69` 叠加本批，macOS arm64，Rust 1.99。用同一批 ZIP 和四个临时 Docker 夹具对照旧入口。未选包、只选客户端、只选服务端、双包均通过，对照工具链版权文件在内分别核对 3、7、7、11 份文件。容器使用只读根目录、非特权用户、关闭网络。夹具仅含测试文件，不代表正式发行物通过。
- ZIP 缺失、额外许可、等长内容变更、重名条目均失败，双包镜像少声明一个包失败。删除旧脚本后复验四组 ZIP 和镜像、ZIP 失败路径、工具测试 2/2。独立套件格式、严格 Clippy、Rust 1.99 锁定测试编译、守卫全仓最终检查通过。未验原生 Windows。原清单余 104 个。

### 模型分层、源码保护与生成应用（2026-12-20）

[执行说明](../../../tests/README.md#生成模型和安装器)。`database/generated_model_layering_contract.py` 和 `_contract_test.py` 的规则、正反例迁至 [contract](../../../tests/acceptance/tests/model_layering/contract.rs) 和 [cases](../../../tests/acceptance/tests/model_layering/cases.rs)。`database/generated_model_layering.py` 迁至 [model_layering](../../../tests/acceptance/tests/model_layering.rs)。框架测试与独立验收共用原 proc_macro2 和 syn 解析逻辑，去掉已没有调用方的标准输入桥接。解析和正则依赖仅在独立测试清单内增加，未改变应用依赖。

- 旧版 13/13。旧安装对照先在 Sanctum 处失败，查明安装器已采用 `#[openrust::extension(...)]`，Fortify 还会在声明式 User 开头写入三个带 `#[serde(skip)]` 的可空字段。密码更新现委托给 Fortify 的 `starter::save_password`。仅在隔离对照中校正上述预期。磁盘接近停线时中止了首轮重编，保留已验证的 Passport 产物，后续分段使用新 MySQL 夹具完成 Fortify、无效源码拒绝、真实入口、严格 Clippy 与回滚。
- Rust 版在 `61bc2507f` 叠加本批，macOS arm64、Rust 1.99.0、Docker MySQL 8.4.13。一次从全新应用运行 15/15，494.52 秒。原 13 组断言外增加对字段暴露、改名和类型变化的拒绝。生成应用验证默认首页、生成器表字段及自定义模板、三种安装器首装和重跑、定制保留、错误后无部分写入、Action 与共享密码实现、匿名 401、真实 HTTP 和 Artisan 邮箱验证及敏感字段序列化、SIGINT 零退出、迁移与回滚。构建中间态的定制标记在接入探针前有未使用警告，最终应用调用该标记，stable 的格式化和严格 Clippy 通过。
- 更新到 `57f535270` 的隔离源码后移除三份 Python，框架解析器 2/2、独立契约 14/14、独立清单格式和全功能严格 Clippy、1.99.0 锁定测试编译、守卫全仓格式和严格 Clippy 通过。磁盘接近 32 GB 时暂停，锁定后回收已结束的增量会话再复验。未验证 Windows、Linux 和可选的已安装副本复验模式。原清单余 101 个，另有并行新增的 Admin 用例。

### Linux 运行镜像语言资源（2026-12-20）

[复跑说明](../../../tests/README.md#linux-镜像中的语言资源)。`localization/localization_18_docker.py` 迁至 [localization_image](../../../tests/acceptance/tests/localization_image.rs)。输入仍是 `LOCALE_DOCKER_BASE` 指定的本地运行镜像。资源镜像使用随机标签并在测试后移除，保留两份镜像 ID 记录。

- macOS arm64、Docker Linux arm64、Rust 1.99.0。旧版仅在隔离副本校正语言目录、回环 APP_URL 和专用镜像名，18 个首页与 162 个 JSON 和 NOTICE 字节比对通过。Rust 在 `c4fc0c6a5` 叠加本批，使用同一基础镜像 `sha256:3acf3eb7259c8fa2c8cccadf5891bf6dd7cdc9a84a7549fa811d13491c6a5d99`，删除旧入口前后各 1/1 通过。检查未挂载 lang 时的真实 HTTP、语种响应头、首页标题和文档链接，执行 Artisan 发布并精确比对全部 180 个 JSON 和 NOTICE，补验旧版遗漏的 18 个 response.json。独立清单格式、严格 Clippy、全功能锁定编译和全仓最终检查通过。
- 本项验证运行镜像行为。约 8 GB Docker 环境使用默认 Dockerfile 构建以及单任务重试均遭内存不足并被终止。验证用镜像在隔离 Dockerfile 副本中仅调整框架包的 Release 编译参数（opt-level=1、codegen-units=256），APP_BUILD_JOBS=1。未改仓库构建参数，未验证标准优化级别的交付制品、其他架构或平台。原清单余 100 个。

### 十种可选驱动的组合验收（2026-12-20）

[执行说明](../../../tests/README.md#可选驱动组合)。迁移 `extensions/optional_driver_runtime.py`、`cache/dynamodb_acceptance.py`、`storage/s3_acceptance.py`、`queues/sqs_acceptance.py` 和 `cache/redis_cache_acceptance.py` 的六项用例。后者仍为 Admin 的 databases、sms、typed 提供临时 Redis 生命周期，单独验证了导入、分配及释放，文件暂不删除。Rust 直接读取 Cargo 产物清单，六个验收入口通过 LazyLock 共用一次构建。

- Rust 1.99.0、macOS arm64。原入口 16 组 76 项全部通过。Rust 首跑暴露 gRPC 进程夹具统计和 S3 写入 HTTP 500。改为精确核对唯一由父测试启动的 gRPC 子进程夹具，恢复 SeaweedFS 自己的 /data 临时挂载。三次 6/6，逐项比较原有 76 项用例名称和出现次数，无差异。通过双 Redis 6、DynamoDB Local 2 和部分批次 1、SeaweedFS 8、ElasticMQ 1，其余配置、gRPC、图片、SES、队列与 Search/Scout 58。外部云服务未连接。
- 在 `1491a8665` 叠加本批，移除四个 Python 入口后复跑 22.13 秒。独立套件格式、全功能严格 Clippy、最低工具链锁定编译及守卫全仓最终检查通过。临近 32 GB 时暂停、回收本工作流的已结束会话后复用原二进制。未验证可选的原生 SeaweedFS 进程、其他平台或 Admin 完整矩阵。原清单余 96 个。

### SMTP 传输与收件箱（2026-12-20）

迁移 `notifications/smtp_acceptance.py` 到 [driver_runtime 的 smtp 模块](../../../tests/acceptance/tests/driver_runtime/smtp.rs)。macOS arm64 在 `1f6cd6a80` 上复用 Rust 1.99.0 的 mail_notifications，固定本地 Mailpit 镜像、临时证书与隔离收件箱。两轮新旧 results.json 的 14 项完全一致，覆盖 TLS 1.2/1.3、STARTTLS、SMTPS、错误密码与证书、发件人覆盖、明文及收件策略拒收。逐封检查原文、收件地址、主题和凭据泄漏，核对既有卷仍存在。未对外投递。

删除 Python 入口后，driver_runtime 7/7（25.38 秒），保留原 76 项用例名称和次数。品牌扫描回归 16/16，独立套件格式、全功能严格 Clippy、锁定最低工具链编译及守卫全仓最终检查通过。原清单余 95 个。

### Artisan 开发终端与 Pail（2026-12-20）

[执行入口](../../../tests/README.md#artisan-开发终端与-pail)。在 `b0e97b959` 上用 Rust 1.99.0 编译同一份启用 Pail 的 main。macOS arm64 下原 `console/artisan_dev_terminal.py` 在 SQLite 和 MySQL 8.4.13 各三组通过。原访客脚本的生产 Host 校验先得到 400，补回匹配本机端口的 APP_URL 后两库均验证 500、匿名来源、恢复 200、退出和超时清理。原 Linux Pail 开发脚本在隔离副本中仅拓宽平台入口并用 ps 替换 /proc，JSON、标签、流式、独立命令全部通过。

Rust 复用 pty、数据库夹具与 Cargo 产物清单，验证原按键、过滤、重启、回放、窗口尺寸、终端属性和端口归还，增加默认启动及显式标签页。MySQL 队列的 TLS DEBUG 消息可能在首次渲染前挤出 HTTP 异常，保留 24 行起始窗口与全部日志，必要时扩大窗口查找同一请求。改后进程树连续 4/4，通过双管道读取和子进程退出验证，移除 Unix 终端 Python 后全组 5/5。独立套件全功能严格 Clippy、锁定编译、守卫全仓格式与严格 Clippy 通过。合入并行提交 `ee8bc8bc7` 后复验五组及全部静态门槛通过。

本轮只从原 142 个文件扣除 1 个，累计移除 48 个。Linux 原生、Windows 独立控制台尚未复测。保留 `artisan_dev_windows.py`、`artisan_pail_dev.py` 的 Windows 验收和 `pail_auth_http.py`，等待 Windows 原生对照。

### 外部支付与内容审核驱动（2026-12-20）

[复跑说明](../../../tests/README.md#外部支付与内容审核驱动)。在 macOS arm64 上迁移 `extensions/pay_driver_acceptance.py` 和 `moderation/driver_acceptance.py`。两驱动同时启用首次实测在 migrate 时报 duplicate file name，原因是 Pay 应用入口和审核 Provider 同时注册 jobs。改由测试应用统一登记，Pay 单独声明订单迁移。框架和业务表未改，未放宽重名检查。两驱动分别独立启用时均以原入口验 SQLite。共同启用时沿用同一份 Rust 1.99.0 的 driver_extensions_app，原版和迁移版在 SQLite、MySQL 8.4.13、PostgreSQL 18.7 分别通过 6/6。

- Pay 实测错误签名、篡改、回滚、商户配置缓存、处理与重复回执，以及独立 Worker。两服务端数据库额外在写入未提交时强杀进程，验证未回执和零写入，再双节点并发，验签后 200 ms 内不得抢先完成，提交后订单与通知均仅一条。共享 HTTP 请求保留原 5 秒默认值，新增按请求指定超时和区分空响应、连接重置的能力。
- 审核实测两次发布保留定制、缓存前后 CLI 与 HTTP 结果、任务载荷和独立 Worker 回执，核对 jobs 与 failed_jobs 均清空。仅用本地协议和数据库，未访问真实支付或审核服务。
- 在 `352c5c74e` 上移除原入口后重新验证 6/6，独立套件全功能严格 Clippy、锁定编译与全仓最终检查通过。原 142 个文件余 92 个，另有并行新增的 Admin 用例。

### 审核任务恢复（2026-12-20）

将 `moderation/recovery_acceptance.py` 迁至 [external_drivers/recovery.rs](../../../tests/acceptance/tests/external_drivers/recovery.rs)。macOS arm64、Rust 1.99.0，复用上批应用，SQLite、独占 MySQL 8.4.13 和 PostgreSQL 18.7 分别配数据库队列和临时 Redis 8。新旧各通过 6/6。真实 schedule:run、两个并发 Artisan 和独立 Worker 验证非法上限、截止排序、丢消息、租约、竞争结果 [0,1]、任务 UUID 和数据、旧消息重放、一次查询、跨租户隔离及 failed_jobs 为空。只在夹具内修改时间和队列，无真实供应商调用。

`4b78d5fc6` 上移除旧入口后完整目标 13/13（6 组恢复、6 组支付与审核、1 项拒绝多语句写入）。共享写入保护在四个测试目标中分别通过。独立套件全功能严格 Clippy、锁定最低工具链编译和守卫全仓最终检查通过。原清单以 `2906fc758` 为准，余 91 个，另有并行新增的 Admin 文件。

### 父审核与复合审核（2026-12-20）

将 `moderation/review_{storage,group}_acceptance.py` 迁至 [reviews.rs](../../../tests/acceptance/tests/external_drivers/reviews.rs) 及其 group 子模块。以 `c4d34f8bd` 为基线，macOS arm64、Rust 1.99.0，SQLite、独占 MySQL 8.4.13、PostgreSQL 18.7 同一应用，新旧各通过 6/6。覆盖九项迁移与两步回滚重跑、并发创建与记录、裁决冲突、撤回竞争、清理幂等、版本与隐私检查。通过临时触发器、约束或外键阻断写入，核对真实回滚后状态。未调用外部服务。

删除旧入口后完整 external_drivers 20/20（156.01 秒），四个目标分别通过两项数据库夹具拒绝非法写入和结构变更回归。独立套件格式、全功能严格 Clippy、最低工具链锁定编译和全仓最终检查通过。原清单余 89 个，另有新增 Admin 文件。

### Hive 和 Sightengine 文本审核（2026-12-20）

基线 `fc4b1af1d`，两份文本脚本迁至 [moderation_protocol](../../../tests/acceptance/tests/moderation_protocol.rs)。macOS arm64、Rust 1.99.0，固定同一份含 S3 的 driver_extensions_app，新旧 2/2，删除旧入口后 2/2。真实 Artisan 和 HTTP 核对 Hive 18 次、Sightengine 19 次本机请求的表单、身份、轮换、规则和 ML、语言、UTF-16 与 Unicode 边界、风险标签和部分覆盖、拒绝跳转、限流、超时、空密钥和日志隐私。Sightengine 置信度最大值以实际返回的整数 1 做整份 JSON 比较。

两个仍使用共享常量的图片脚本从 text.json 读取夹具，删除文本脚本前后分别 2/2，含隔离 SeaweedFS 的私有对象和版本，未启用外接私有 CA 或真实审核服务。独立套件格式、严格 Clippy、全功能锁定编译和全仓最终检查通过。并行构建曾触发 32 GB 停线，守卫清理后恢复并复用统一功能组合。原清单余 87 个，另有新增 Admin 文件。

### 私有图片和 OCR（2026-12-20）

基线 `78e8e1cd8`，原 Hive 图片、Hive OCR 和 Sightengine 图片三份脚本迁入 [media](../../../tests/acceptance/tests/moderation_protocol/media/mod.rs)，保留原 PNG 和 GIF 字节。复用驱动回归的 SeaweedFS 生命周期，使用 multer 解析实际 multipart、quick-xml 读取存储版本，新增依赖仅在独立验收套件。macOS arm64、Rust 1.99.0，同一应用旧版 3/3，新版连同文本 5/5，删除旧入口后复跑 5/5。核对图片版本和正文、匿名拒绝、项目令牌隔离、GIF 取样和最高风险、覆盖不完整、OCR 原文脱敏、错误返回和请求次数。共享存储的 driver_runtime::seaweedfs 通过，原 S3 8/8。

使用回环 HTTPS 代理、私有自签证书、独占临时桶和同一真实 SeaweedFS，Hive 与 Sightengine 分别验收 1/1。未信任证书拒绝，匿名、篡改版本、伪造签名各 403，正确版本 200、Range 206 读 16 字节、未知版本 404。无外部供应商、生产对象存储或正式 DNS 验收。独立套件格式、严格 Clippy、全功能锁定编译与全仓最终检查通过。原清单余 84 个，另有新增 Admin 文件。

### 腾讯云与阿里云文本及图片（2026-12-20）

基线 `913a84004`，macOS arm64、Rust 1.99.0，旧版文本与图片 4/4，新版 4/4。 [moderation_protocol](../../../tests/acceptance/tests/moderation_protocol.rs) 用同一应用与真实 HTTP、Artisan、独立临时 SeaweedFS 逐次核对签名、表单、正文、凭据轮换、无效请求不上游、长度边界、不同对象版本、Base64 内联图片、风险与置信度、畸形或超限响应、超时及日志。删除已替换入口后 9/9，四组图片分别使用独占桶、回环代理与私有 CA 通过 TLS 4/4。未调用真实供应商。

两家点播仍使用 Python 供应商签名和对象存储辅助函数，移除对应文本、图片测试主体后，点播在同一二进制、独立 Worker 和真实 FFmpeg 素材上复跑 2/2。仅删除独立的 tencent_image_acceptance.py，其余三份仍计入未清零文件。独立套件锁定编译、格式、全功能严格 Clippy 及全仓最终检查通过。原清单余 83 个，另有新增 Admin 文件。

### 两家点播供应商（2026-12-20）

在 `9bc3fe6dd` 和包含并行队列变更 `af5b6aa8c` 的 `3dbe94cb1` 上复验，macOS arm64、Rust 1.99.0。两份独立点播脚本的用例迁入 [media/video](../../../tests/acceptance/tests/moderation_protocol/media/video/mod.rs)。同一份应用的旧入口在整合后复跑 2/2，新入口 2/2，完整审核协议目标 11/11。复用临时私有 S3 和真实 FFmpeg、ffprobe。核对每次请求的素材版本、签名、提交关系、关联 ID、结果不明、拒绝越权、任务状态、取消竞争、覆盖和毫秒证据。独立 Artisan 和 SQLite Worker 的置信度以浮点数输出，按相同数值转换 HTTP 期望中的分值后，仍比较完整 JSON，另核对载荷隐私和两张队列表清空。

回环 HTTPS 私有 CA 两家各 1/1（未信任、无签名、改版本、伪造签名、Range）。修正回调关联脚本中两家夹具的旧目录引用，两家 SQLite 提前回调、唤醒和查单各通过 1/1。仍需回调测试使用的供应商辅助函数及其他点播入口共享的素材生成代码保留，两份文件仍计入原清单 83 个。独立套件格式、严格 Clippy、最低工具链全功能锁定编译及全仓最终检查通过。并发构建使磁盘逼近 32 GB 停线，回收本工作流已结束的检查增量后，仅对全仓 `--final-checks` 设置 `CARGO_INCREMENTAL=0` 控制写入，其他构建继续复用增量。未验真实供应商或生产存储。

### 回调验签和凭据退役（2026-12-20）

在 `845837f15` 上沿用同一份 Rust 1.99.0 应用。旧脚本和 [callback](../../../tests/acceptance/tests/moderation_protocol/callback.rs) 各自通过 SQLite、MySQL 8.4.13、PostgreSQL 18.7 三组，精简原脚本后重跑 Rust 3/3。核对真实 HTTP 的原始正文、重复和错误签名、超时、未来时间、请求体上限、轮换、跨账户隔离、配置缓存、四次独立队列消费以及响应、日志、数据表和队列隐私。旧脚本仅保留回调关联会引用的辅助代码，SQLite 下腾讯云、阿里云和 Sightengine 关联各通过一次。原清单仍计 83 个。独立套件格式、全功能严格 Clippy、最低工具链锁定编译和全仓最终检查通过。并行合入后台页面 `d8b923bb1` 后复验 Rust 三库和最终检查。macOS arm64 测试，未验 Windows 只读文件分支及真实外部服务。

### 共享审核账户速率（2026-12-20）

三库旧入口在 `3dbe94cb1` 上通过，复用相同的隔离应用、测试凭据、私有对象存储和测试环境。Rust [rate](../../../tests/acceptance/tests/moderation_protocol/media/video/review/rate.rs) 分别通过 SQLite、MySQL 8.4.13、PostgreSQL 18.7。八路 HTTP 并发同单只发送一次，不同租户和配置版本用同一账户争用提交与查询窗口。独立 Worker 和 HTTP 竞争最后一个额度，比较等待时间、重复投递、窗口重置、不同账户和应用的独立计数。按次验证六次提交和两次查单的真实协议、素材版本与字节。无效策略、表临时不可用及预留写入失败均未出站，回滚后额度不变且可继续提交。专用 SQLite 夹具只新增速率表更名和还原两条确定语句。

首次 Rust 运行发现无正文 GET 可能没有 Content-Length。修正回环测试夹具并验证无长度 GET、缺长度 POST 和分块 GET。删除独立 Python 脚本后审核协议目标 22/22，整理查询和故障 SQL 后定向三库再跑 3/3。macOS arm64 独立套件格式、严格 Clippy、Rust 1.99.0 锁定全功能测试编译及全仓最终检查通过。原 142 个文件还剩 82 个，另有并行增加的后台用例。未连接真实供应商。

### Sightengine 语音与片段审核（2026-12-20）

将独立脚本迁入 [speech](../../../tests/acceptance/tests/moderation_protocol/media/video/review/speech/mod.rs)。同一份应用，旧版 6/6，Rust 版在删除旧脚本前后各 6/6。短视频、长视频两种模式均经过隔离 SQLite、MySQL 8.4.13、PostgreSQL 18.7。FFmpeg 生成素材，ffprobe 读取时长与音轨，签名下载逐次比较原始字节。短视频覆盖无声、双音轨、缺失元数据、重复类别、无效时间、并发取消、视觉组合、敏感信息与即时终态。长视频覆盖 70 秒源片、重叠分段、原片 33980 毫秒证据、计划损坏和恢复、64 与 65 段边界、账户范围、复核与发布权限。分别核对 Artisan、实际 HTTP、独立 Worker 及拒绝破坏性回滚。三库均无付费请求。macOS arm64、Rust 1.99.0 锁定独立套件全功能测试编译、格式、严格 Clippy 及全仓最终检查通过，原清单剩 81 个。

### 送审和查单的多进程恢复（2026-12-20）

[submit](../../../tests/acceptance/tests/moderation_protocol/media/video/review/remote/submit.rs) 与旧入口分别通过 SQLite、MySQL 8.4.13、PostgreSQL 18.7 的普通模式和配置替换模式各 6/6。保留真实的 HTTP、Artisan、独立 Worker 和 S3 私有素材版本，接收完整请求后才强杀提交及查单进程。逐次核对脱敏、提交不明、迟到通知、超期租约、查询预算、窗口退避、重复和无效 Retry-After、日期及截止时间截断。两种操作在收到响应之前替换持久化账户标识，比较前后十列和远端租约，旧结果不能覆盖新版本。取消和回调仍引用的闸门保留，原清单仍计 81。精简后 Rust 再跑 6/6，并复跑 SQLite 取消、在途限制和提前回调三组。

并行构建触及停线，首次中断未计入。守卫持锁清理前后 31.65 GB（29.47 GiB）与 80.31 GB（74.80 GiB），净释放 48.67 GB，保留锁文件 inode。重建后才计入上述结果。macOS arm64、Rust 1.99.0 独立套件全功能锁定测试编译、格式、严格 Clippy 及全仓最终检查均通过。受磁盘压力影响，全仓最终检查单独减少增量写入，其他工作流配置未调整。未验真实供应商。

### 视频取消与在途限制（2026-12-20）

[cancel](../../../tests/acceptance/tests/moderation_protocol/media/video/review/remote/cancel/mod.rs) 复用提交闸门和版本化私有桶，使用真实 HTTP、Artisan 与独立 Worker。每个回环请求都先读取完整内容，按接收顺序分配响应，阻塞查单时允许并发取消，验证方法、路径、关联 ID、次数和落库结果。保留进程中断、迟到通知、供应商确认、配置更换、在途额度占用与释放、租约及迁移回滚断言。仅移除 cancellation_acceptance.py，原清单余 80 个，另有协作期间新增的后台脚本。

SQLite、MySQL 8.4.13、PostgreSQL 18.7 旧入口与 Rust 分别 6/6。移除旧入口后重跑整个 moderation_protocol 40/40，无忽略。macOS arm64、Rust 1.99.0 独立套件全功能锁定测试编译、格式和严格 Clippy、全仓最终格式及严格 Clippy 通过。复用上批应用制品与缓存，未访问实际供应商。

### Sightengine 点播及凭据轮换（2026-12-20）

[direct](../../../tests/acceptance/tests/moderation_protocol/media/video/review/remote/direct.rs) 比较实际 HTTP、Artisan、SQLite 队列与独立 Worker 的审核证据。保留私有版本下载、无效输入、完整 GET 和 DELETE 请求次数、观察事件脱敏、文件缺失、符号链接、命名管道、超长内容和过宽权限、目录越界、凭据轮换及入队配置修订。macOS 下以系统 mkfifo 创建真实管道。挂载异常和配置变更路径不得向供应商发起请求。

旧入口 2/2，Rust 普通私有存储和临时私有 CA 各 2/2，含错误信任链、替换版本与签名、字节范围。删去独立 Python 用例后，SQLite 回调关联及 Hive 入口各 1/1，Rust 再跑 2/2。仍由它们使用的协议辅助代码暂留，原清单余 80 个。macOS arm64、Rust 1.99.0 锁定全功能独立套件编译、格式、严格 Clippy、全仓最终检查通过。未调用真实供应商，未在其他操作系统运行。

### Hive 点播与分页（2026-12-20）

[Hive 点播](../../../tests/acceptance/tests/moderation_protocol/media/video/review/hive/mod.rs) 和 [协议响应](../../../tests/acceptance/tests/moderation_protocol/media/video/review/hive/protocol.rs) 通过真实应用、独立 Worker 及私有对象验证 HTTP 与命令行提交、配置缓存、错误码、超时、可见性、版本隔离、旧配置修订以及视觉、OCR、语音证据。逐页比较任务、令牌、分页偏移及每个场景合计 38 次查单。初测三库都发现 HTTP 置信度上限写为整数 1、命令行写为浮点 1.0。两家点播复用只针对置信度的数值类型转换，再比较完整 JSON，覆盖、跨度、标签、分数及数量要求不变。

SQLite、MySQL 8.4.13、PostgreSQL 18.7 旧入口 3/3，Rust 普通桶 3/3、HTTPS 私有 CA 3/3。仅暂留无签名提示所需 Python 协议，原清单余 80 个。精简后 SQLite 提示 1/1，三库再跑 3/3，同时复跑 Sightengine 两种凭据 2/2。macOS arm64、Rust 1.99.0 全功能独立套件锁定编译、格式与严格 Clippy、全仓最终检查通过。供应商为本机协议夹具。

### Hive 无签名提示和写入闸门（2026-12-20）

[hint](../../../tests/acceptance/tests/moderation_protocol/media/video/review/hive/hint/mod.rs)、[race](../../../tests/acceptance/tests/moderation_protocol/media/video/review/hive/hint/race.rs) 和 [回调入口](../../../tests/acceptance/tests/moderation_protocol/media/video/review/ingress.rs) 在 SQLite、MySQL 8.4.13、PostgreSQL 18.7 逐库验证 9 种场景。包含重复与无效提示、未关联任务、限流和账户隔离、独立 Worker 和调度器、到期、任务重号、墓碑、写入前替换、版本重试、重试时过期及上游退避。核对真实私有版本、请求次数和签名，不接受提示正文作为审核结论。以数据库时钟命中到期秒，检查实际闸门次数、状态、凭据和原文脱敏。

旧入口 27/27，Rust 27/27。隔离 Nginx 1.31.11、回环端口和临时私有 CA，失败信任校验和正常 TLS，旧 SQLite 1/1，Rust 三库 3/3。移除 hive_hint_acceptance.py 与 hive_video_acceptance.py 后并行重跑 27/27。原清单余 78 个。macOS arm64、Rust 1.99.0 独立套件锁定全功能编译、格式与严格 Clippy、全仓最终检查通过。只访问隔离服务，未验真实供应商。

### 迟到回调、在途查单和清理（2026-12-20）

[association](../../../tests/acceptance/tests/moderation_protocol/media/video/review/remote/association/mod.rs) 与 [purge](../../../tests/acceptance/tests/moderation_protocol/media/video/review/remote/association/purge.rs) 验证独立 Worker 处理有签名的真实 HTTP 回调。查单响应暂停时关联通知，只提前一次调度，旧响应不能改写替换后的任务与租约。核对错误签名、迟到诊断和终态、清理权限、范围大小写、旧作业、墓碑阻止回滚、过期及限量清理。

SQLite、MySQL 8.4.13、PostgreSQL 18.7 旧、新各 9/9。私有 CA 的 Nginx 查单竞争旧入口用本机 mysql 和 psql 2/2，新入口含 SQLite 3/3；本机 SQL 客户端仅访问经标签、tmpfs、独立回环端口和 URL 核对的隔离容器。精简后再跑 9/9 和 SQLite 提前回调 1/1。原清单仍余 78 个，提前回调依赖的 Python 代码暂留。macOS arm64、Rust 1.99.0 独立套件全功能锁定编译、格式、严格 Clippy 与全仓最终检查通过。未验远程数据库与真实供应商。

### 提前回调、延期唤醒与 Redis 恢复（2026-12-20 至 21）

[early](../../../tests/acceptance/tests/moderation_protocol/media/video/review/remote/association/early/mod.rs)、[wire](../../../tests/acceptance/tests/moderation_protocol/media/video/review/remote/association/early/wire.rs) 和 [dispatch](../../../tests/acceptance/tests/moderation_protocol/media/video/review/remote/association/early/dispatch.rs) 用实际 HTTP、Artisan 和独立 Worker 核对签名、重复与错误关联、任务提交前回调、手动补派和自动唤醒、限流退避、片段进度中断及终态。阿里云单独校验 cryptType=SHA256。SQLite、MySQL 8.4.13、PostgreSQL 18.7 分别运行 Sightengine 8 组、腾讯云和阿里云各 6 组，覆盖旧脚本的全部有效业务开关组合。供应商为本机协议夹具，未访问真实账户。

旧、新入口各 39/39，追加组合各 21/21。Nginx 私有 CA 与本机 Redis 8.12.2 的 SQLite 对照各 1/1。移除 tests/moderation 下剩余 9 个 Python 文件和 support/moderation_callback_ingress.py。完整 moderation_protocol 120/120 后仅增加 21 项并实测 21/21，按测试全名核对最终 Cargo 清单 141/141。macOS arm64，Rust 1.99.0 锁定全功能编译、独立套件格式、严格 Clippy 与全仓最终检查通过。原清单余 68 个，另有后续新增的 Admin 用例。

### Webhook 收发签名与独立队列处理（2026-12-21）

[webhook_protocol](../../../tests/acceptance/tests/webhook_protocol.rs)、[primitive](../../../tests/acceptance/tests/webhook_protocol/primitive.rs) 和 [receiver](../../../tests/acceptance/tests/webhook_protocol/receiver.rs) 复用同一份 webhooks_app（webhook-client、webhook-server、redis、s3）。检查重复发布保留定制、缓存不含密钥、轮换、原始字节验签、重复头、超时及超限、独立 Worker 凭据。三库各 28 个真实 HTTP 请求、6 个接收 Worker，覆盖非 UTF-8 头、派发和存储错误、异常记录和范围隔离。故障注入仅允许本次临时库内 webhook_calls 和指定故障表互换名称。

macOS arm64，SQLite、MySQL 8.4.13、PostgreSQL 18.7。旧入口 7/7，Rust 含数据库夹具两条拒绝回归 9/9，删去 worker_acceptance.py、receiver_acceptance.py 后复跑 9/9。acceptance.py 仅保留其他入口依赖的参数解析和服务器启停。精简后 SQLite routes_acceptance.py 通过，其中公开路由及控制器执行 148 个真实 HTTP 请求和 89 个独立 Worker。原清单余 66 个。独立套件 Rust 1.99.0 全功能锁定编译、格式、严格 Clippy 与全仓最终检查通过。未向外部目标投递。

### Webhook 跨进程配额与队列互斥（2026-12-21）

[verified](../../../tests/acceptance/tests/webhook_protocol/verified.rs) 使用四个独立 HTTP 进程与相同的临时数据库，验证配置修订共享配额、范围和接收配置隔离、未通过验签和忽略请求不占用额度，以及缓存不可用时的失败路径。并发 9 次有效请求，初始请求已占 1 个名额，余 2 个成功、7 个返回 429，核对 Retry-After、23 个观测结果和 5 条收件记录。每组通过 5 次接收 Worker 和 6 次限流及互斥 Worker，检查释放后的尝试次数、可用时间、处理租约和唤醒收尾。

SQLite、MySQL 8.4.13、PostgreSQL 18.7 的数据库队列分别组合数据库缓存与 Redis 8。原 verified_rate_acceptance.py 6/6，Rust 6/6，移除旧入口后 webhook_protocol 全部 15/15。macOS arm64，Rust 1.99.0 独立锁定全功能编译、格式、严格 Clippy、全仓最终检查通过。原清单余 65 个。多进程均在本机，不含跨主机部署。

### Webhook 跨进程接管与私有附件（2026-12-21）

[peer](../../../tests/acceptance/tests/webhook_protocol/peer.rs) 使用不同应用目录与独立进程。收到附件后，第二个请求在事务提交后强制退出，断言连接中断、退出码 80、接管后精确补派一次，数据库与 Redis Worker 回读原始字节，匿名访问私有对象返回 403，预演积压为零且无本地 multipart 残留。保留分主机 produce / takeover 和一次性环境保护，解析器复用原锁文件内 url 2.5.9。

MySQL 8.4.13 与 PostgreSQL 18.7 分别搭配独立 Redis 8、私有 S3 兼容临时桶。两阶段旧入口及 Rust 各 2/2，另验拒绝不安全的对象存储入口。移除 peer_acceptance.py 后 webhook_protocol 18/18，Rust 1.99.0 独立套件全功能锁定编译、格式、严格 Clippy 与全仓最终检查通过。原清单余 64 个。macOS arm64 本机多进程，保留分主机入口，未连接第二台物理主机或外部存储。

### Webhook 积压、预演与具名连接（2026-12-21）

[webhook_backlog](../../../tests/acceptance/tests/webhook_backlog.rs) 分别构建仅发送与收发两种应用。通过真实 Artisan 检查投递、入站摘要、作用域、敏感信息、预演与缺少投递策略的失败路径。比较操作前后完整快照，验证具名连接且默认库不被修改。

macOS arm64 上 SQLite、临时 MySQL 和 PostgreSQL 的旧入口 6/6，两轮 Rust 各 8/8（含共享夹具保护），第二轮已移除 backlog_acceptance.py。Rust 1.99.0 独立套件锁定编译、格式和严格 Clippy、全仓最终检查通过。原清单余 63 个。

并行构建期间两次临近磁盘停线，已中止本工作流并在锁保护下回收闲置产物。守卫记录 00:15 释放 47,392,079,872 字节，恢复后沿用同一工作流。首次 Rust 验收 195.31 秒，复验使用本机数据库客户端与热缓存 46.77 秒。

### Tinker 真实引擎、终端与模型事务（2026-12-21）

四个 Python 入口迁到 [tinker_runtime](../../../vendor/openrust-tinker/tests/README.md)。macOS arm64、Rust 1.99.0、Evcxr 0.21.1（ace31b6c5）按[兼容补丁](../../../vendor/openrust-tinker/patches/README.md)构建。新 Cargo 将动态库放在上一级目录，原引擎在 1.99 与本机稳定版均无法重命名文件。按 compiler-artifact 记录定位产物，验证补丁正反向、重新应用和编译源码一致。动态库搜索路径仅在子进程补充。测试套件共用的应用构建函数也复用已有 cargo() 清理外层包变量，避免环境变化反复重编原生依赖。

- 单次执行分别用真实引擎和 Artisan 跑旧入口各 10/10，Rust 各 10/10。核对编译错误、panic、启动失败、错误传播、子进程退出、标准输出干扰和只写一次。默认工作区两轮预载、历史和缺失引擎清理通过。
- 原 Linux 脚本在 macOS 退出前未继续排空终端，超时。仅在比对副本修正等待方式，验证 Ctrl+C、后续求值、退出码和历史各一次，Rust 用独立控制终端复现。macOS 会撤销会话从端，通过主端核对退出括号粘贴模式。
- 模型旧脚本要求没有库入口，比对时仅从一次性快照移除原 [lib] 让脚本写入。Rust 直接替换副本入口。Evcxr 重算依赖后 mago-text-edit 的序列化契约变化，在预载中固定应用锁定的 1.23.0。macOS 关闭该求值进程的调试符号剥离以处理 rust-objcopy 异常。原静态适配器在第二条事务输入崩溃，两套入口均改为共用动态适配库，保留内置 SQLite。比对脚本和 Rust 均验证单例、命令白名单、分次输入的开始、插入、提交与回读，另以只读连接核对完整性、唯一记录及触发器。

Rust 分组 4/4 与 1/1，移除旧入口后无过滤 5/5。独立清单全功能锁定编译、格式、严格 Clippy 与全仓最终检查通过。原清单余 59 个。未验 Linux、原生 Windows，本轮未发布引擎。第三方引擎构建另有 ra_ap_hir_def 的 future-incompatibility 提示。

### Passport 安装、密钥与固定重定向语料（2026-12-21）

[安装验收](../../../tests/acceptance/tests/passport_install.rs) 运行真实应用与 Artisan。旧脚本在 production 用 127.0.0.1 请求默认 localhost，/up 返回 400。在隔离副本对齐 APP_URL 后返回 200。当前 Passport 已注册 POST /oauth/token，GET 实测 405、Allow 为 POST。旧入口改用现行契约并另查缺失路径 JSON 404，通过全部阶段。Rust 额外核对默认关闭时原地址 JSON 404、重新启用后恢复 405，同时检查 HTML 404、SIGINT 停机和端口释放。

- macOS arm64、Rust 1.99.0、独占临时 MySQL 8.4.13。两轮 3/3（含两项共享夹具保护），覆盖密钥权限和覆盖保护、自定义目录、迁移及配置发布与重编、五表、重跑、配置缓存、回滚、重建、按需安装。首次尝试临近磁盘停线时主动停止，核对 MySQL 标签并在独占锁下清理。仅对该批临时应用重编和消费者命令设置 CARGO_INCREMENTAL=0，复用同一目标目录，完整两轮 228.60 秒和 26.48 秒。
- [固定参考生成器](../../../scripts/fixtures/passport_redirect.rs) 通过独立清单的 delivery 功能编译。原脚本遗漏的本地 oracle.php 已作为无凭据的测试模板纳入版本控制。旧入口和 Rust 从同一组五份 League 源码、三个包归档生成的 73 个文件逐个一致。断网容器 PHP 8.5.12 输出与仓库语料逐字节相同，共 1,369 行，含 46 条异常。篡改参考文件时无结果输出且校验失败，拒绝非空目录。工具测试 3/3，openrust-passport 的 redirect_uri 2/2。
- 移除两个 Python 入口后独立套件全功能锁定编译、格式和严格 Clippy、全仓最终检查通过。原清单余 57 个。未验 Windows、Linux 原生应用或外部 OAuth 服务。

### 可选扩展配置与认证缓存（2026-12-21）

- `extension_configuration` 取代 `tests/extensions/extension_configuration.py`。同一份隔离源码、同一 1.99.0 工具链，新旧分别实跑关闭、OIDC / Reverb / Settings / Pay 开启、安装 Fortify 并配合 Passport 三组。Passkeys 随 Fortify 启用。核对包发现、定向发布、保留自定义、缓存命中和清理后无效端口失败。认证三项用非法环境字符复核缓存逐字节不变。
- 旧入口三组通过。Rust 自动安装三组 3/3，另传已安装应用 1/1。移除旧文件后复跑 3/3，复用缓存从 225.20 秒降至 12.11 秒，同步 main 的 Admin 更新 54fc88e7b 后在新快照再次 3/3（12.06 秒）。独立清单格式、全目标全功能严格 Clippy、最低工具链全功能测试编译及工作区最终检查通过。macOS 本机，未验 Windows 非法宽字符。
- 认证组中途并行工作流触及 32 GB 停线，停止本批，项目守卫持锁回收 44.71 GB，可用空间恢复至 76.63 GB。保留日志和源码，从认证组继续。多组一次性应用变体仅在本次子构建停用增量，复用同一目标目录。原清单余 56 个。

### Webhook 安装、发布与关停排空（2026-12-21）

- `webhook_install` 取代 `tests/webhooks/install_acceptance.py`。独立清单复用已锁定的 toml_edit 解析默认功能，不修改应用依赖。用同一目录的 Rust 1.99.0 编译缓存串行处理隔离应用，分别在 SQLite、MySQL 8.4.13、PostgreSQL 18.7 实跑接收、发送、两个包的迁移发布、完整安装后收发。
- 旧夹具引用未定义的 command_entry，迁移定位依赖过期缩进，路由回调又在无 Facade 上下文时注册，复现 no active route registration scope。隔离副本移除失效的格式化路径、修正定位，使用稳定版 rustfmt。共享夹具改用传入的 Router 和 WebhookRouter，新旧均跑原断言。旧 12/12，Rust 含两项夹具保护 14/14（227.44 秒），删除旧脚本后 14/14（215.50 秒）。
- 覆盖 install:init 预演与重跑、配置和路由缓存、保留用户定制、17 条迁移原账本不重跑、包路径回滚和应用覆盖重建。真实 Artisan、HTTP、独立数据库 Worker 验证 Spatie / Standard 缓存前后收发，拒绝无效签名、敏感凭据不落库、回调排空、空闲连接关闭与收据一致。仅回环夹具，未验原生 Windows。独立清单格式、严格 Clippy、全功能测试编译与全仓最终检查通过。原清单余 55 个。
- 修整模板尾部空白后，单独复验依赖模板的三库收发 3/3，再次通过独立清单和全仓最终检查。

### install:init 与启动时的 Reverb 凭据（2026-12-21）

- macOS、Rust 1.99.0、MySQL 8.4.13，旧 `tests/installation/init_acceptance.py` 在独立源码实跑 API 单选和 Redis 8、交互、SMTP、Reverb 组合。重现缺少驱动及已编译驱动却在凭据生成前校验失败。仅用于定位的 log 广播分步试验不计验收。修复后恢复原脚本，预编译 Redis、Reverb 的初始程序直接用 reverb 连接完成单步安装，WebSocket 101、connection_established、SMTP 探测通过。
- 迁至 [install_init](../../../tests/acceptance/tests/install_init.rs)，按原环境在独立数据库分别验证默认及自定义 API 前缀、令牌和访客、首页三语、真实 cargo run 与 SIGINT、重跑不换密钥或迁移、迁移失败保留文件、指定生产环境、Redis Worker 和伪终端。新增缺凭据时普通命令拒绝、预演和数据库失败不写入。仅对本应用启动补齐缺失的 Reverb 凭据，仍由真实驱动校验，不自动启用未编译驱动。详见[安装记录](00-03/init.md)。
- 纠正 macOS 连接继承非阻塞模式的 SMTP 夹具后，独立组合通过，移除旧入口前后 Cargo 5/5（53.85、54.40 秒）。另跑 init 31、local_startup_callbacks 3、startup 27，全部通过。独立清单格式、严格 Clippy、1.99 全功能锁定测试编译和全仓最终检查通过。保留完整安装仍在用的 Python 辅助函数。未验原生 Windows 及真实邮件服务。
- 期间并行工作流触及 32 GB 停线，守卫持锁回收 43.52 GB（31.93 → 75.45 GB），保留源码与日志。复用同一工作流，另持锁回收已验的一次性编译组合和测试产物约 4.14 GB。初始 142 个文件余 54 个，另有并行新增的 Admin 用例。

### 完整安装与进程回收（2026-12-21）

- 在独立 MySQL 和 Redis 上对照旧入口，旧版完整流程 641.05 秒。新 [install_full](../../../tests/acceptance/tests/install_full.rs) 6/6 通过（966.59 秒，含两次预检及进程树超时测试）。实际安装和重跑的子测试 741.46 秒。两次构建的缓存状态不同，耗时不作性能对比。44 项默认预设、功能关闭、双副本、数据库锁竞争和异常恢复见[详细证据](00-03/init-full.md)。
- 两个安装辅助脚本已移除，原安装脚本只剩 Admin 仍引用的口令函数。构建守卫直接验收其进程接口，46 项中 macOS 通过 45 项，Windows Job 专项按平台跳过。合并至 `2ff4f928b` 后，独立验收清单格式、严格 Clippy、Rust 1.99 锁定全功能测试编译和全仓最终检查通过。未验原生 Windows、Linux 及真实付费服务。
- 守卫在本轮完整安装前触发过 32 GB 停线，持锁清理后可用空间由 30.77 GB 恢复至 70.50 GB，继续使用同一工作流。初始 142 个文件余 52 个，另有并行新增的 Admin 用例。

### 模型字段生成与编译（2026-12-21）

- `a95706ff9` 基础上的旧入口先重现共享缓存误选 Tokio 和两处查询行类型不明。在隔离对照副本按当前 Cargo 产物和原始行查询 API 修正后，全部断言在 SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 上通过。未修改框架查询 API。
- [model_fields](../../../tests/acceptance/tests/model_fields.rs) 首轮发现荷兰语切换法语时夹具同时改变了表名，已恢复只改标题的场景并检查表名未变。三库与两项夹具拒绝用例 5/5，88.81 秒。逐项覆盖见[模型账本](model-fields/README.md)。在同一副本上构建应用和调用 Artisan，验证编译成功及必须因字段缺失失败的消费者。移除旧文件后独立测试清单格式、严格 Clippy、Rust 1.99 锁定全功能测试编译和全仓最终检查通过。初始清单余 51 个，另有并行新增的 Admin 用例。

### Reverb 真实进程与客户端（2026-12-21）

- 将广播进程和 TLS 两个 Python 入口迁至独立 Cargo 验收包。[逐项证据](08-02/README.md#2026-12-21--reverb-验收入口迁至-cargo)包括对照修正、三节点分区与恢复、Redis 真重启以及并行重绑的未决系统原因。
- 合入至 `912938b5a` 后独立进程回归 4/4（50.54 秒）。隔离各 transport 测试的外部进程，保留测试内的客户端并发，连续 4 轮本地 TLS 与 Nginx 各 11/11，包含两种浏览器驱动和 CA 反例。复跑 Mailpit 通过。移除旧入口后独立验收包格式、严格 Clippy、Rust 1.99 全功能锁定测试编译和全仓最终检查通过。初始 142 个文件余 49 个，另有并行新增的 Admin 测试。

### Admin 发布与资源生成（2026-12-21）

- 基于 `eccba237c`，对照旧 publish、generator_keys 和 resource_preview。[运行方法](../../../tests/README.md#admin-资源发布与生成器)。在无配置宿主、完整 UI、纯 API 和真实缓存自定义配置下验证发布目录、逐字节内容、重复发布保留宿主改动、翻译与标题转义、静态文件、页面和会话。应用覆盖从实际发布产物装配，复用同一工作流的框架缓存。Rust 发布 1/1，33.92 秒。
- SQLite、隔离 MySQL 8.4.13、PostgreSQL 18.7 新旧均通过。复合、字符串及手动主键拒绝生成，自然和组合外键只读，审核搜索列、敏感字段、可空长度和注释、预览 JSON 与冲突、无写入及已有数据。Rust 8/8 含两项夹具拒绝测试。共享数据库助手使用封闭枚举描述可构造的表结构。仅在独立测试目标内统一共享模块声明，未更改框架可见性。复跑 provider_workers 三库和夹具拒绝用例 5/5。同步至 `f485ecf02` 的 Admin 验证码改动后，再次实跑 Rust 生成器 8/8、发布 1/1（171.13、32.90 秒）。
- 移除三个 Python 文件后独立清单格式、全功能严格 Clippy、Rust 1.99 锁定测试编译及全仓最终检查通过。并行构建期间触发 32 GB 停线，守卫记录可用空间由 29.77 GB 恢复至 72.11 GB，重新构建后复验。当前初始清单剩 46 个，另有新增的 Admin 测试。

### Windows 控制台与跨平台 Pail（2026-12-21）

- 基于 `83b6a8c62`，用 [artisan_dev](../../../tests/README.md#artisan-开发终端与-pail) 替代 artisan_dev_windows、artisan_pail_dev、pail_auth_http 三个 Python 入口。原有 Windows Job 和信号用例通过。旧 Pail 在守卫启动的新进程组下继承了忽略 Ctrl+C 的标记，首次关停超时。在隔离启动器中恢复 Ctrl+C 后，原 SQLite、MySQL 访客异常与 MySQL dev 均通过。Rust 使用独立控制台与信号发送进程，沿用原超时。首轮 Worker 未暂停，改用原场景的数据库缓存跨进程共享暂停标记后通过。
- 原生 Windows 11 x64、Rust 1.99、SQLite 与隔离 MySQL 8.4.13。核对增量同步的 SHA-256 和移除清单并刷新测试源码，重新编译后 7/7（46.99 秒，含两个夹具拒绝测试）。覆盖 Ctrl+C、Ctrl+Break、独立控制台后代回收、禁止重启退出码 9、真实 HTTP、队列、日志和恢复。Windows 严格 Clippy 通过。发布脚本不再加载测试源码，实测其 verify_http 在调试应用下静态探针、维护恢复、Ctrl+C 后退出码 0。未重新打包独立发行物，未跑 Windows ARM64 或 Linux。
- macOS ARM64 同目标 7/7（142.02 秒，含首次编译）。独立验收包格式、严格 Clippy、Rust 1.99 全功能锁定测试编译和全仓最终检查通过。原 142 个测试文件余 43 个，另有并行新增的 Admin 测试。

### Admin 管理员凭据恢复（2026-12-21）

- [运行方法](../../../tests/README.md#admin-凭据恢复)。在 `7a0492a42` 下，旧 password.py 的 SQLite、隔离 MySQL 8.4.13、PostgreSQL 18.7 和外部认证接管均通过。Rust 在控制会话退出后首次通过从端读取属性遇到 macOS ENOTTY，恢复原先从主端比对完整属性的检查。输入前仍检查从端 ECHO，逐段检查凭据未泄露。
- Rust 1.99 实测 6/6（含两个数据库夹具拒绝测试）。覆盖无交互与管道拒绝、取消、非管理员和停用、令牌占用、更新触发器故障下事务回滚、同时确认导致旧操作失效、两实例会话撤销、新旧密码登录与审计。在 pail 组合复跑 artisan_entry 的四项终端测试，artisan_dev 7/7。同步 `fec16149c` 团队任务与新迁移后再次实测 6/6。独立验收包格式、全功能严格 Clippy、Rust 1.99 锁定测试编译及全仓最终检查通过。本批 PTY 仅实测 macOS ARM64。原清单余 42 个，另有并行新增的 Admin 测试。

### Admin 多标识登录（2026-12-21）

- [运行方法](../../../tests/README.md#admin-多标识登录)。原 identifiers.py 与 Rust admin_identifiers 在 SQLite、隔离 MySQL 8.4.13、PostgreSQL 18.7 下均通过。Rust 按宿主配置编译两种附加字段，多实例之间共享策略。Node 仅执行浏览器操作，Rust 在提交前后直接断言数据库与 HTTP，检查字段错误、策略收紧后旧表单拒绝、移动端创建与登录、切回配置后允许的标识、唯一索引冲突和账号数。
- 初轮 Node 的 Playwright 1.60.0 找不到对应浏览器。改用本机与 Chromium 1243 对应的 1.63.0 后，macOS ARM64 下 5/5（含两个夹具拒绝检查），同步至 `d734b8b3d` 后 5/5（62.13 秒）。共享会话同时保留完整响应和 data，验证登录授权与 CSRF。首次回归在审核阶段因磁盘预警中断，回收仅本工作流的过期制品并重跑。 Admin 投递、菜单、密码、审核四个目标分别 3/3、3/3、6/6、1/1，含夹具自检。按 Clippy 要求为 HTTP 夹具提供相同的默认构造，重跑登录 5/5（48.40 秒），独立包格式、全功能严格 Clippy、Rust 1.99 锁定测试编译及全仓最终检查通过。原清单余 41 个，另有并行新增的 Admin 测试。

### Admin 媒体存储（2026-12-21）

- 基于 `fa9518e54` 的 admin-api 制品，在 macOS ARM64 复用私有 SeaweedFS、临时 SQLite、三个 HTTP 进程和实际 Artisan。旧 storage.py 通过（7.05 秒），[admin_storage](../../../tests/README.md#admin-私有媒体与存储切换) 3/3（7.77 秒，含两项数据库夹具拒绝测试）。验证本地文件补列与回滚、草稿探测不落库、无桶节点 503、匿名读取 403、不同节点的缩略图和头像、品牌公开及撤销、切回本地裁剪、混合删除、清理重试期间禁止回滚、原桶对象消失以及响应不含凭据或端点。
- 独立包格式、严格 Clippy、Rust 1.99 全功能锁定测试编译与全仓最终检查通过。使用本地 S3 协议服务，未请求真实 AWS。初始 142 个文件余 40 个，另有并行新增的 Admin 测试。

### Admin 请求查询计数（2026-12-21）

- [运行方法](../../../tests/README.md#admin-请求查询与浏览器耗时)。对照 `df2698ba9` 的 account_profile.py 和历史账本的临时查询探针。SQLite、admin + blog + forum、100 条样本、Chromium 153.0.8010.12 的 5 轮登录和切页。Rust 首轮使用连接级日志时页面查询数从 8 变成 9，诊断记录捕获了后台写入 pulse_aggregates。持有请求所有权的中间件的 Next 通过通道转发，直接包装该 Future 的任务计数为零，被原正数断言拒绝。
- 隔离宿主在默认中间件后追加借用式中间件，以请求任务作用域和 Db::listen 统计实际执行的 SQL。保留 Pulse 与全部采样，不按表名或结果过滤。对照原测试 5 组列表 × 3 种页长 × 6 次及 2 组明细 × 6 次，每轮 102 个计数逐一相等。文章、帖子、成员、分类、标签分别 8、6、20、5、5 条。标签 1→12、参考资料 1→20，详情均为 13 条。浏览器端使用 Node Playwright 测量，计时等待机制不同，耗时不用于性能对比。
- macOS ARM64 两轮各 3/3（含两项夹具检查，27.17 秒和 26.32 秒）。恢复隔离入口并比对原始内容，重编普通应用通过。独立包格式、严格 Clippy、Rust 1.99 全功能锁定测试编译及全仓最终检查通过。初始清单余 39 个，另有并行新增的 Admin 测试。

### Admin 资料与查询入口隔离（2026-12-21）

- `cd10135cb` 的查询验收占用了已有的 admin_profile 目标。恢复 `df2698ba9` 的 [Fortify 资料测试](../../../tests/acceptance/tests/admin_profile.rs)，保持原有默认发现方式。查询测试原样移至 [admin_query_profile](../../../tests/acceptance/tests/admin_query_profile.rs)，仅该目标要求 admin-spa。两份源码分别与对应 Git 版本逐字节核对。
- 实测 Rust 1.99 下原入口 1/1（123.48 秒，隔离宿主关闭 activitylog 时 team_tasks.rs:317 报已有的 action 未使用警告），包含隔离宿主内 openrust-fortify starter_ui 的真实 admin_profile_verification 测试及完成标记。新入口 3/3，102 次查询计数再次逐项对照通过。独立验收包格式、全功能严格 Clippy、锁定测试编译及全仓最终检查通过。复核本轮涉及的既有 Rust 测试名，另一处 parse_request 是已迁移的模型解析命令入口，实际语法断言保留在 comments_and_quoted_chars 及分层验收中。

### 第 70 批 · Admin 双节点角色与客户端（2026-12-21）

- 原 `tests/admin/role_contract.py` 在隔离 SQLite、MySQL、PostgreSQL 逐库通过。Rust 1.99 锁定依赖复跑 `admin_roles` 5/5、`admin_reviews` 1/1。两节点实际验证授权与撤销、成员、停用、导出、最后管理员保护、Blog / Forum 署名保留。基于真实 OpenAPI 的四组 TypeScript 客户端执行类型检查和请求，审核入口共用工具链。
- 命令见 `tests/README.md`。独立验收包格式、全功能严格 Clippy 和全目标测试编译、工作区守卫 `--final-checks` 通过。

### 第 71 批 · Admin 导航（2026-12-21）

- 合入最新 Blog 与后台资源的隔离快照 `ec553d266`，原 `tests/admin/navigation.py` 与 Rust 1.99 `admin_navigation` 各跑一次真实 Chromium。桌面 1440 像素站内切换和窄屏 390 像素直达各 41 项，82 行宽度、地址、标题与结果逐行相同。同步 `21b13129d` 后重跑 Rust 入口并再次核对上述 82 行。校验错误响应、页面异常、水平溢出、抽屉和浏览器后退、过滤参数、滚动恢复和关闭标签。
- Rust 管理隔离 SQLite、生成记录和真实应用，Playwright 使用 Node 驱动。目标 3/3（含夹具拒绝用例），命令见 `tests/README.md`。独立包格式、严格 Clippy、全功能测试编译与根 `--final-checks` 通过。

### 第 72 批 · 模块开关与交付模式（2026-12-21）

- 原 `tests/admin/modes.py` 19 次构建与启动通过。Rust 首轮 5/6，误在无源码的临时站点读取 `module:list`。改从本次编译的隔离源码读取模块清单，保留运行站点的独立性，重跑 19 次通过。覆盖默认关闭、纯 API、Blog/CMS/Forum 各组合和同站停用再启用。余下浏览器与类型验收还引用 `modes.py` 的宿主准备和检查函数，暂时保留这部分。
- 原 `consumer_modes.py` 与 Rust 1.99 `admin_modes` 分别在 SQLite、MySQL、PostgreSQL 执行完整界面与纯 API 进程对照。校验验证错误、分页、数据范围、编辑、恢复、审计记录、撤权和可选界面 Schema。Rust 目标 6/6（含数据库夹具保护），独立包格式、严格 Clippy、全功能测试编译、根 `--final-checks` 通过。命令见 `tests/README.md`。

### 第 73 批 · Forum 双节点审核与回帖（2026-12-21）

- 原 `modules/forum/tests/moderation.py --browser` 与 Rust 1.99 `forum_moderation` 在隔离 SQLite、MySQL 8.4.13、PostgreSQL 18.7 均通过，Rust 5/5（含两条夹具保护）。同步 `5131e0988` 后在相同三库再次执行 Rust 目标。两应用进程验证跨版隔离、授权与撤权、转移与锁定、真实 XLSX 导出、窄屏 Chromium、CSRF、并发楼层、重复请求、引用和隐藏。SQLite 注入统计更新故障验证事务回滚。
- 复用 Admin 测试宿主。真实下载用 curl，请求头在独占临时目录，Rust 读回工作簿并校验授权范围。命令见 `tests/README.md`。验收包格式、严格 Clippy、全功能测试编译和根 `--final-checks` 通过。

### 第 74 批 · Admin 文章生成器（2026-12-21）

- 原 `tests/admin/generate.py` 带浏览器和 TypeScript 完整通过。独立 Rust 目标 `admin_generate` 在 1.99 锁定依赖下 3/3，含两条数据库夹具保护。SQLite 只允许创建固定文章和商品结构。在临时应用实际生成、定制并重新编译，纯 API、内置 UI 各验证定制前后，检查非法输入、重复写入、隐藏列、预览与撤权、下载、文章数据范围、审核和关闭后台。
- 生产环境的生成客户端跟随测试服务使用 127.0.0.1，浏览器预览仍走 localhost。两份实际 OpenAPI 导出都通过严格 TypeScript 编译与真实请求。浏览器使用本地 Chromium，不覆盖其他浏览器。独立验收包全特性格式、严格 Clippy、1.99 测试编译和根工作区最终检查通过。

### 第 75 批 · Admin 批量发布与移动表单（2026-12-21）

- 原 `tests/admin/bulk_browser.py` 在 SQLite 首次失败。前端 `usePreference` 在删除最后一条筛选后移除恢复默认值的键。旧脚本此时才查询键名。仅在隔离副本修正先后顺序，删除前捕获真实键名，删除后断言键不存在，再写入伪造筛选进行拒绝和删除验证。旧脚本修正后三库通过，Rust 浏览器夹具保留新增断言。
- `admin_bulk` 1.99 锁文件 3/3（含两项数据库保护），实际生成定制宿主，复用同一制品实测 SQLite、MySQL 8.4.13、PostgreSQL 18.7 和 Chromium。覆盖非法状态回滚、跨页选择、筛选恢复与篡改、移动分步编辑、错误定位、详情与尾页操作、反序双进程发布恰好一个 200 和一个 404。共享夹具显式选择生成模式，批量验收不再额外编译纯 API 宿主。两轮同一测试目标用时 352.22 秒和 113.30 秒（缓存情况不同），生成器另跑 3/3。独立验收包格式、全特性严格 Clippy、最低工具链测试编译和根工作区最终检查通过。未实测其他浏览器与平台。

### 第 76 批 · Blog 审核、定时发布与通知（2026-12-21）

- 原 `modules/blog/tests/reviews.py` 启用浏览器和 TypeScript，SQLite、MySQL、PostgreSQL 三库均通过。Rust 1.99 目标 `blog_reviews` 首轮、同步评论举报及订阅通知改动后三轮各 5/5，包含两条数据库夹具保护。每库实测双节点、移动投稿和桌面复审、访客页面和 API、配置缓存、拒绝自审、版本冲突与批次事务回滚、撤权和每作者一份通知。显式覆盖权限被撤销时定时任务失败，复测 UTC 改期、取消及并发调度。
- 使用真实 OpenAPI 导出、严格 TypeScript 消费者及 Chromium。独立验收包全特性格式、严格 Clippy、1.99 测试编译和工作区最终检查通过。未覆盖多物理主机和其他浏览器。

### 第 77 批 · Shop 生成与文章令牌（2026-12-21）

- `tests/admin/{modules,blog_tokens}.py` → `admin_modules::shop`，浏览器步骤用 `tests/admin/blog_tokens.mjs`，复用现有 TypeScript 消费者。隔离 SQLite、真实 Artisan、两个应用进程，覆盖安装预检及重跑、独立迁移、生成冲突、嵌套资源、作用域、附件、软删除与彻底删除、令牌限制、撤销与移动 Chromium。
- macOS Rust 1.99，原脚本 `--compile --typescript` 全流程通过。Rust 首轮发现应用已生成 storage 目录，改为合并目录、校验重名文件内容，复跑 1/1（175.06 秒），核对临时应用和预检缓存已回收。同步 `f21ca4cbc` 的 Blog、锁文件后再跑 1/1。独立验收包格式、全目标全功能严格 Clippy、最低工具链全功能测试编译和全仓 `--final-checks` 通过。未在 Windows 上运行本批。

### 第 78 批 · Admin 预览、表格与浏览器（2026-12-21）

- `admin_preview` 承接 `tests/admin/{articles,browser,excel}.py`，仅保留余下 Python 消费者复用的 Client。Rust 验证独立预览服务、审核、分页、导入固定 openpyxl 工作簿、用 calamine 核对框架导出及权限回收。独立预览复核三浏览器、页面历史、表单、语言、移动布局、错误提示和成员撤权。生成器与预览复用审核断言。
- 旧脚本 HTTP、Excel 通过。浏览器原脚本未匹配带 locale 的 503 请求、把 Schema 误认成列表，且沿用单页编辑器。隔离对照和新入口均按实际 API 等待列表正文，经过标题步骤再检查 Markdown 预览，保留页面异常断言。实测相同回环地址用 IP Host 返回 400、localhost 返回 200，夹具只设置一个 Host。WebKit 26.6（iPhone 13）、Chromium 153（Pixel 5）及 Firefox 155（桌面）对照与迁移后均通过。
- macOS Rust 1.99，`0c33cd1c7` 隔离快照 `admin_preview` 1/1，论坛审核 5/5（含三库）、文章生成 3/3。合入 `1d46112ad` 论坛变更后再次验证论坛审核 5/5。验收包格式、全目标全功能严格 Clippy、最低工具链全功能测试编译和全仓 `--final-checks` 通过。未验原生 Windows。

### 第 79 批 · Admin 短信设置（2026-12-21）

- `admin_sms` 替代 `tests/admin/sms.py`。会话夹具拆出保留原始响应的请求方法，供并发请求核对互斥结果。独立 SQLite、两个真实进程，分别使用文件、数据库、隔离 Redis 缓存。登录策略与渠道设置争用时仅一方成功，最终开关一致。检查试发成功、失败、限流、撤权、重复手机号、重置、跨进程读取及审计脱敏。仅访问本地 Telnyx 协议夹具。
- macOS Rust 1.99，基于 `fedec6b0f`。原脚本含 Redis 通过，Rust 3/3（完整业务验收 1、数据库夹具拒绝用例 2），验收包格式、全功能全目标严格 Clippy、最低工具链全功能测试编译和全仓 `--final-checks` 通过。未连接真实短信平台。

### 第 80 批 · Admin OAuth（2026-12-21）

- `admin_socialite` 替代 `tests/admin/socialite.py`。临时 Fortify 宿主组装 Admin、活动日志、设置 Provider，复用 SQLite、本地 OAuth 和真实 Chromium。核对回调、会话令牌更新、非管理员拒绝、管理员授权、关闭注册与关联账号登录。精确选择注入的测试并要求实际运行 1 项。
- macOS Rust 1.99，基于 `b7f46c11d`。原脚本和新入口的 `socialite::admin_browser_socialite` 各 1/1，外层 Cargo 1/1。Node 语法、验收包格式、全功能全目标严格 Clippy、最低工具链全功能测试编译和全仓 `--final-checks` 通过。未访问真实 OAuth 服务。

### 第 81 批 · Admin 工作台布局（2026-12-21）

- `admin_preview::layout::dashboard` 替代 `tests/admin/layout.py`。四种宽度的工作台、成员筛选和分步文章表单均核对实际布局，保存按钮完整可见。两个独立 SQLite 宿主分别验证外观按账号隔离、新站、作者与只读权限、撤权、品牌、改密、任务、审计脱敏及换端口重启。重跑迁移时账本完全一致。
- 原预览脚本直接查找正文超时。在隔离对照与新入口均先填写标题再切换正文，原脚本 1440/390/1024/768 和全新安装通过。macOS Rust 1.99，`b30feb316` 完整预览 4/4（含数据库夹具两项及三浏览器文章回归），合入至 `91eb23ec4` 后重跑布局 1/1。验收包格式、全功能全目标严格 Clippy、最低工具链全功能测试编译和全仓 `--final-checks` 通过。布局专项使用 Chromium。

### 第 82 批 · Admin 类型表单、级联和批量操作（2026-12-21）

- `admin_typed` 替代 `tests/admin/typed.py`。隔离副本中注入字段、权限、工具页与模型，仅构建一次。对照夹具更新公开资源类型，原有批量动作追加而非覆盖，包含密码字段的测试资源明确禁用冲突的两种导入，保留导出、密码策略和队列校验。通知等待同时匹配实际未读过滤及语言参数。未修改生产资源或验证器。
- macOS，Rust 1.99，原入口在 `5bfff41bf` 的隔离副本完成 SQLite、MySQL、PostgreSQL × 级联、批量、类型表单 9 组。Rust 在 `c9bc9f086` 完成相同 9 组，包含 Chromium、三时区、OpenAPI TypeScript 消费、ACL、文件导出和通知故障。首轮修正 JSON Schema 字符串类型名，PostgreSQL 复现 HTTP 内置 Worker 与显式 Worker 竞争。只在批量夹具的 HTTP 进程禁用内置队列，显式 Worker 验证撤权、过期、回滚、首批成功和重复失败。
- 同一基线分次通过 5/5（含数据库夹具拒绝两项），批量专项连续两轮覆盖三库、同步拒绝、数据库和 Redis 实队列。验收包格式、全功能全目标严格 Clippy、最低工具链全功能测试编译与全仓 `--final-checks` 通过。

### 第 83 批 · Admin 关系编辑器与独立客户端（2026-12-21）

- `admin_relations` 取代 `tests/admin/{relations,modes,typescript}.py`。Rust 准备应用、三库数据和两种制品，Chromium 直接使用 Playwright 执行表格、选择、拖动、条件必填、权限、私有图片、详情和响应式断言。对外客户端从纯 API 进程生成 OpenAPI 和 TypeScript，执行跨进程写入与浏览器回读。
- 旧客户端在 Blog 标签只给 name 时触发 TS2322。创建请求的 `sometimes|required` 允许省略字段，提交时仍校验。修正 Admin OpenAPI 的必填集合，并检查标签 status 的枚举与 null、空串、无效值均返回 422。联动排序改用数组内容和顺序比较。
- macOS Rust 1.99 锁文件。旧版标准、联动、条件三组在 cc7ae1a9d 上三库通过，修正后独立客户端在 fd4d00c9d 对应候选上三库通过。Rust 四组 × SQLite / MySQL / PostgreSQL 全部通过，含两项数据库夹具拒绝用例。标准组沿用完整成功日志，其余三组在修正排序断言后重跑。Admin access 30、session 38 通过，另有三个原有手工预览入口未运行。
- 合入 91b0098aa 的版块树筛选和 11069c42b 论坛变更后，在同一快照重跑四组共 12 个真实场景和两项夹具保护。停线曾中断复验，守卫持锁清理约 40.4 GB 后全组重跑，未计入中断结果。纯 API 硬链接纳入受管 debug 目录，重跑回收专用旧链接。独立验收包格式、全目标全功能严格 Clippy、Rust 1.99 全功能测试编译和根工作区 `--final-checks` 通过。合入 600fa1b0c 论坛私信改动，更新 CMS 计划的两项测试链接后再跑严格检查。Windows 未复跑。

### 第 84 批 · Admin 独立宿主升级（2026-12-21）

- [admin_upgrade](../../../tests/acceptance/tests/admin_upgrade.rs) 与共用的 [指南提取器](../../../tests/acceptance/tests/admin/guide.rs) 接替 `tests/admin/upgrade.py`。从 Git 分别解出页面定制版 `a431df246` 和旧业务模块 `363862bfc`。升级时只取目标 `9af918a77` 的清单、锁文件、框架和模块，沿用宿主的页面、主题、SQLite、文件会话和公开组件。
- macOS arm64、Rust 1.99.0、锁定版本。两种旧 Python 对照均通过。模块路径在磁盘停线前主动中断过，随后项目守卫持锁回收约 40.94 GB，本次仅计完整重跑。Rust 3/3（554.20 秒），含两项夹具拒绝。独立构建和真实 HTTP／Artisan 验证路由、扩展唯一发现、迁移前缀与去重、会话复用、主职标志、菜单、组件、脚本逐字节一致，以及撤销角色后原会话访问 403。
- 合入 `f1c9d7f23` 的论坛验收后再跑独立套件格式、全功能全目标严格 Clippy、最低工具链锁文件测试编译及根工作区 `--final-checks`。本批不涉及真实用户数据库，未复验 Windows 或 Linux。

### 第 85 批 · 后台三库事务、授权和维护模式（2026-12-21）

- [admin_databases](../../../tests/acceptance/tests/admin_databases.rs) 及其 [分组用例](../../../tests/acceptance/tests/admin/databases/) 接替 `tests/admin/{databases,articles}.py` 和 `tests/cache/redis_cache_acceptance.py`。复用独立数据库会话、双进程 HTTP、导出、媒体和登录夹具。覆盖跨副本权限刷新、组织调动及会话时限、重复写入竞争、版本冲突、约束失败回滚、私有文件、CSV/XLSX 和文件、缓存、Redis 维护模式。两组文章摘要变体在隔离源码中构建，结束恢复源码。
- macOS arm64、Rust 1.99.0、锁定依赖。以 `74bee5289` 为起点，旧 Python 对照四组 × SQLite、MySQL、PostgreSQL 共 12/12。修正自定义权限范围的对象断言、PostgreSQL 触发器和登录设备的请求头后，合入截至 `87efb9d34` 的并行改动，Rust 重跑 `core`、`complete`、`linked_summary`、`protected_summary` 三库 12/12。使用隔离库与 Redis，不连接开发者业务库。
- 同快照复验 `admin_links` 34/34（磁盘保护中断前 30 项独立成功，重跑中断项和余下三项 4/4，含真实浏览器 1440、390 两种宽度各 45 页）和 `admin_storage` 3/3。仅计完成的用例。项目守卫回收约 34.66 GB 后复用新缓存，另在持锁确认空闲后回收本批两种已验证的应用制品。同步 `56fb6b6fa` 的公告改动并保留新增的两个独立测试，新增两项单独编译，未计入前述 34 项实跑。两份快照的独立验收包格式、全目标全功能严格 Clippy、最低工具链全功能测试编译和根工作区 `--final-checks` 通过。未复验其他平台。

### 第 86 批 · 钱包命令行（2026-12-21）

- [wallet_cli](../../../vendor/openrust-evm-wallet-vanity/tests/acceptance/cli.rs) 替代同包 `tests/cli_acceptance.py`。实际运行 Artisan 与独立程序，验证配置覆盖、参数校验、交互输入、SQLite 断点与恢复、并发互斥、保存失败、重复导出和 CSV 内容。只用一次性测试账号，在断网且不挂载宿主目录的固定 Foundry 容器内核对地址。
- `58cf482bf` 上旧对照首次遇到未知选项实际退出 2。分别探测两个入口的两条无效选项及一组互斥参数，6/6 返回 2。依照 [Artisan 退出码](../../../docs/zh-Hans/digging-deeper/artisan.md) 将这三处过期的 1 修正为 2 并额外断言原因，其余运行失败仍要求 1。修正后的隔离 Python 对照两入口 2/2。Rust 两入口合并用例 1/1，修正目录列表断言的冗余克隆后再次通过。
- macOS arm64、Rust 1.99.0、锁定依赖。独立验收包格式、全部目标与功能严格 Clippy、最低工具链测试编译和工作区 `--final-checks` 通过。构建和全仓检查期间两次触及磁盘保护，项目守卫分别回收约 31.99 GB、26.61 GB。中断检查均在恢复空间后重跑。未在其他平台复验。

### 第 87 批 · 短信投递和 Worker 故障恢复（2026-12-21）

- [sms_delivery](../../../tests/acceptance/tests/sms_delivery.rs) 与[分组用例](../../../tests/acceptance/tests/sms_delivery/) 接替短信 Worker 和 Python 协议模拟。原 `tests/notifications/sms_worker.py` 暂留 Webhook 路由仍在调用的库访问函数，已用临时 SQLite 核对读写，待该消费者迁走后一并移除。
- `93ca7614a` 的旧对照在三组供应商载荷中遗漏 `message.id`。隔离副本先验证 UUID v7、规范文本和同批唯一性，再逐字段比较，四种配置全部通过。Rust 为所有普通消息共享该校验。阿里云查询参数 POST 允许空正文省略长度，仍校验请求路径、空正文与签名。其他调用方保留原始长度与传输编码检查。
- macOS arm64、Rust 1.99.0、锁定依赖。同步至 `fff14b946` 后分段实测 6/6。首次完成两项 SQL 保护、MySQL 配 Redis 缓存、无 Redis 的 SQLite 数据库队列，磁盘保护中断后补跑 PostgreSQL 配数据库缓存和 SQLite 配文件缓存 2/2。真实 Artisan 和独立 Worker 分别消费数据库、Redis 队列。核对分区凭据、密文与日志、显式拒绝重试、并发重放、受理结果写入前后强杀、人工重试、状态缺失、旧副本提升和空 Redis 重放。结果不明时未追加供应商请求。协议服务仅在本机运行，未发付费短信。
- 合入 `10a20bd18` 的后台消息派发后复验独立验收包格式、全功能全目标严格 Clippy、最低工具链全功能测试编译和根工作区 `--final-checks`。多次触及磁盘保护，守卫清理后按用例或检查步骤复跑，不把中断记录计入通过数。

### 第 88 批 · 遥测导出与隔离 TLS（2026-12-21）

- [telemetry](../../../tests/acceptance/tests/telemetry.rs) 与[信号、队列及 TLS 用例](../../../tests/acceptance/tests/telemetry/) 替代 `new_relic_acceptance.py` 和 `new_relic_tls_acceptance.py`。只更新独立验收包依赖。使用 [证书夹具](../../../scripts/fixtures/telemetry_tls.sh) 临时创建信任根，测试和协议解码由 Rust 负责。
- `470eb15bf`、macOS arm64、Rust 1.99.0、锁文件。Python 六组对照通过（211.74 秒），Rust 8/8（69.21 秒，含两项 SQL 夹具保护）。覆盖 SQLite、MySQL、PostgreSQL 数据库队列和 Redis 8、Beanstalkd 1.13、ElasticMQ SQS。实际 Artisan、HTTP、Worker、调度子进程验证 W3C 父链路、异常与敏感值、出站与 SQL、Delta 指标、批次与失败路径、重试和超时，解码三种 OTLP 信号。
- Linux arm64 Rust 1.99.0 容器禁用外部网络，域名只指回环。改用容器内 Linux 文件系统编译以排除 macOS 共享目录 E0463，检查非回环接口未启用且无外部路由。Python 和 Rust `isolated_tls` 1/1，覆盖美、欧、日、美政府区 SNI、配置缓存、凭据隔离、自有收集器、拒绝重定向及无效证书和域名。未访问线上供应商。容器与临时证书已移除。
- 磁盘保护中断项均重跑。独立验收包格式、全功能全目标严格 Clippy、最低工具链测试编译及根工作区 `--final-checks` 通过。Cargo 清单另提示可选普通依赖 calamine 和 rustls 仅在测试使用，已确认分别由 admin_preview、telemetry 的真实运行路径消费。

### 第 89 批 · Webhook 跨进程拓扑（2026-12-21）

- [topology](../../../tests/acceptance/tests/webhook_protocol/topology/mod.rs) 接替 `tests/webhooks/topology_acceptance.py`，移除其最后引用的 `backend_gate.py`，沿用 Rust 连接代理和 Docker 临时盘。数据库会话增加隔离库多列文本查询，本地 HTTP 客户端向上返回连接失败。S3 请求路径明确分隔桶和键。Redis 按临时实例启动并检查就绪，再通过独立 Docker 网络复制，保留数据库节点的卷声明检查。
- macOS arm64、Rust 1.99.0、锁文件。旧对照在 `bd1765bd7` 六组全部通过。同步后台独立改动后 Rust 六组通过，`45fe49126` 上 SQLite 默认与文件缓存、MySQL 数据库缓存，`99397a365` 上 MySQL Redis、PostgreSQL 数据库与 Redis 缓存。逐项使用同一功能组合的真实应用入口。仅计完整用例，磁盘停线后重建制品、重跑中断项。四组无效参数均在预期检查点拒绝，含错前缀、非法布尔值、缺切换依赖及单机误开扩缩容。
- 实测 SeaweedFS 私有附件、断连与篡改、过期清理、写库失联、调度进程退出、节点分区、Redis 旧副本提升及迟到任务、双节点恢复、2→3→1 节点变更和验签。均为本机隔离多进程和服务，未作跨物理机验证。合入后台安全事件及试发改动至 `b675f32b4` 后，独立验收包格式、全目标全功能严格 Clippy、最低工具链测试编译与工作区 `--final-checks` 通过。

### 第 90 批 · Webhook 出站（2026-12-21）

- [send](../../../tests/acceptance/tests/webhook_protocol/send/mod.rs) 接替 `tests/webhooks/send_acceptance.py`。对照基于 `28f7967ca`，仅在隔离副本修正数据库锁检查。原脚本将 Unix 毫秒当作秒，并把自动清理器的一小时租约算成发送锁。对照和 Rust 均仅按 `cache:prune:cache` 的 SHA-256 键排除该租约，核对强杀后仍有两把发送锁、等待真实过期、重试后无活跃发送锁。Redis 子进程移除外部认证环境变量，独占 MySQL 与 PostgreSQL 夹具在场景间清空临时表并重跑迁移。
- macOS arm64、Rust 1.99.0、锁文件与真实应用。旧脚本和 `webhook_protocol` 启用 `webhook-tls` 各通过 144 个场景，SQLite、MySQL 8.4 与 PostgreSQL 18 各 48 个。覆盖签名原文、订阅扇出、投递事件、轮换、限流与保留、重放、Worker 强杀、数据库与 Redis 8 并发控制和调度、IPv4/IPv6 的 SOCKS5、CONNECT、TLS 代理及双向 TLS 和拒绝路径。Rust 三库并发运行，全部通过。均为隔离本地服务。
- [共享 TLS 夹具](../../../tests/acceptance/src/tls.rs) 复跑无外网 Linux ARM64 容器 `telemetry::isolated_tls`，首次测试通过但命令中断，复跑测试和外层命令均成功。磁盘停线后复用核对过输入与日志的对照结果，受中断场景均重跑。同步后台改动至 `4470c1abf` 后，独立验收包格式、全目标全功能严格 Clippy、最低工具链编译和根工作区 `--final-checks` 通过。Cargo 不再提示 rustls，仅剩 admin_preview 的 calamine 清单提示。

### 第 91 批 · Webhook 入站路由与派发恢复（2026-12-21）

- [routes](../../../tests/acceptance/tests/webhook_protocol/routes/mod.rs) 接替 `tests/webhooks/routes_acceptance.py`，移除最后两处 Python 共用夹具 `tests/webhooks/acceptance.py` 和 `tests/notifications/sms_worker.py`。沿用真实应用、进程管理与独占数据库会话，仅为模型清理夹具新增明确的建表语句。
- 在 `db8789c12` 上用 Rust 1.99.0、锁文件、macOS arm64 和三库隔离夹具。旧脚本每库 5 组共 15 组通过。Rust 完整模式含数据库恢复，另跑 Redis 8 恢复、批量清理和无签名查单提示，共 4 × 3 通过。完整模式 SQLite、MySQL 8.4 与 PostgreSQL 18 各 148 次 HTTP、89 次独立 Worker，和旧对照相同。实测 HEAD/Allow、局部 CSRF、验签与附件事务、处理租约、派发进程中断、迟到确认和重放代次竞争、授权与预算、跨队列和终态保护，均为本机隔离进程。
- 磁盘停线后补跑未完成项。同步后台改动至 `e2066d11c`，独立验收包格式、全功能全目标严格 Clippy、最低工具链测试编译和工作区 `--final-checks` 通过。

### 第 92 批 · 迁移 Fortify 安装测试时复现的会话错误（2026-12-21）

- 原安装对照使用 Rust 1.99.0 和锁文件。独立安装前启用 Fortify，在隔离副本更新路由写法和响应包结构，仍检查成功标志、业务数据、状态码、严格 Clippy 和关闭特性后的构建。临时诊断只用于定位，未带入提交。
- 复现 MySQL 注册成功落库后登录 401。新建模型主键为 `Integer(1)`，重新加载为 `UnsignedInteger(1)`。登录交叉核对改用提供器已有的 `same_identity`，继续核对凭据指纹。[session_devices](../../../vendor/openrust-framework/tests/session_devices.rs) 在 SQLite、临时 MySQL 8.4 与 PostgreSQL 18 各 4/4 通过。覆盖两种整数表示，以及过期密码、文本前导零和错误用户不能建立登录态。
- 注册修复后，改密后的首次确认仍返回 401。密码更新路由沿用 `auth.session` 中间件，成功后用已更新的用户刷新当前会话指纹。MySQL [accounts_http](../../../vendor/openrust-fortify/tests/accounts_http.rs) 5/5 通过。MySQL 与 PostgreSQL 的独立应用对照都已实际走通注册 201、密码更新后确认 201、双因素认证、恢复码、邮件、重置、限流、重复安装、重编译和关停。生成应用格式与严格 Clippy 用本机 stable，编译用 1.99.0。同步后台变更至 `6b42632ba` 后根工作区 `--final-checks` 通过。本批仅处理运行时问题，不计入已迁移文件。

<a id="testing-rust-resume"></a>
## 第 93 批停点与恢复（2026-12-21 历史记录）

[第 93 批实测结果](#testing-rust-batch-93)、[第 94 批认证安装](#testing-rust-batch-94)及[第 95 批扩展生命周期](#testing-rust-batch-95)见下文。此节保留停点时的现场和候选恢复方法。

以 `2906fc758` 的 142 个 Python 测试文件为起点，至 `4b5acac0d` 已移出 134 个，余 8 个含共享夹具。用 `git ls-tree -r --name-only 2906fc758 | grep -E '(^|/)tests/.*\.py$'` 和 `git ls-files '*tests/*.py'` 复核。第 92 批修复已在 `c52af6107` 单独提交。后续 `4b5acac0d` 更新了五份项目文档，含后台计划，不能从隔离副本整份回写。[剩余文件及验收条件](../todo.md#testing-rust-remaining)按批次维护。

### 本次停在何处

- macOS arm64、Rust 1.99.0、锁文件。第 93 批旧对照 `api`、`ui` 通过。Rust 的 `admin_install` 和 `admin_password` 仅通过测试编译。隔离副本将固定 7 组菜单改为匹配完整名称和顺序，未启用内容模块时为 6 组。浏览器脚本修正空模块数组判断和管道断言导入。管道已测正常应答和提前关闭。
- 旧对照 `sync` 已通过菜单、成员组织树和消息页面。访问 `/admin?tab=page-Z99` 后找不到应含 `Access denied` 的 `.ant-alert-warning`，进程退出 1。同次排队的 `create`、`queue` 未执行。定位隔离副本 `tests/admin/install.py` 第 1909 行、候选 `tests/admin/install.mjs` 第 660 行。先对照后台页面清单、路由解析和授权，分别核对未知页面与已知但无权限的页面，保留拒绝访问及无越权内容的断言。故障归因尚未完成。
- 第 94 批普通安装旧对照见上方第 92 批。其余组合和第 95 批完整生命周期无通过结论。第 93 至 95 批候选均未交付，暂停时本任务的验收进程已退出。

### 恢复候选源码

1. 先核对分支、远端、工作区和暂存区。原隔离源码为 `target/tmp/testrs20/src17`，原现场目录为 `target/tmp/testrs20/p3`。第 93 批按现场的 `scope` 从隔离源码取最新版本，避免用 `admin-install/` 下较早草稿覆盖。失败日志为 `admin-install/old-sync`。第 94、95 批分别取 `auth/` 和 `extensions/` 的清单和候选。原始复跑笔记为 `HANDOFF-93.md`。
2. 若上述目录已清理，从本机 `target/tmp/testing-rust-93.local.tar.gz` 恢复。已核对恢复包 SHA-256 `2c957986b5e69d4704ebace3629d366993cc3bad86d8d3f504f0265a290c7bab` 及包内 36 项校验记录。下列命令从仓库根解到新目录。包中含基线、复跑笔记、三份清单和 31 份源码及夹具。换机须另行获取本机归档，缺包时可按对应基线中的原入口重建并重新验收。

```sh
archive=target/tmp/testing-rust-93.local.tar.gz
shasum -a 256 "$archive"
# 核对上方摘要一致后再解包
mkdir -p target/tmp
recovery=$(mktemp -d target/tmp/testing-rust-93.XXXXXX) &&
  tar -xzf "$archive" -C "$recovery" &&
  (cd "$recovery" && shasum -a 256 -c SHA256SUMS)
```

3. 用最新已核对源码建立隔离副本。按 `93/`、`94/`、`95/` 各自的 `scope` 逐文件比较同批 `tests/` 下的候选与基线、当前主线。清单也包含待删除和待更新的路径。缺文件不表示可以删除。第 93 批的 `tests/admin/install.py` 仅用于修正旧对照。不要把整个恢复包或隔离副本加入 Git。

### 复跑入口

沿用 [构建守卫](../conventions.md#构建产物管理)工作流 `testrs-tools20` 和独占缓存。清理现场后先重建隔离源码和本地夹具，再调整笔记中的路径。保留 32 GB 硬停线，上轮精简符号和限制增量只用于空间吃紧的命令。以下示例在已装配第 93 批候选、已准备真实浏览器和前端资源后运行。

```sh
./scripts/check --workflow testrs-tools20 --source target/tmp/testrs20/src17 -- \
  env RUSTUP_TOOLCHAIN=1.99.0 cargo test --locked --manifest-path tests/acceptance/Cargo.toml \
  --features admin-spa,admin-excel --test admin_install --test admin_password -- --test-threads=1 --nocapture
```

- **93** 在隔离前端副本执行 `npm ci`、`npm --prefix resources/js ci` 和 `npm run build:inertia`。设置 `TEST_ADMIN_INERTIA_BUILD` 指向生成的 `public/build` 绝对路径，`ADMIN_PLAYWRIGHT_TEST` 指向 Playwright 测试模块。准备 Chromium 和隔离邮件夹具。先定位 `variants::browser_sync`，再跑完整组合。
- **94** 同一独立清单选择 `--test auth_install`，准备 `PASSKEYS_CLIENT_BUNDLE`、`PLAYWRIGHT_MODULE` 和 `BROWSER_PATH`。上轮使用 `@laravel/passkeys` 0.4.1 与 esbuild 0.27.2。核实生成应用编译仍用最低工具链。仅格式和 Clippy 可通过 `TEST_AUTH_TOOLS_TOOLCHAIN=stable` 单独选择工具链。
- **95** 旧脚本用 `--all`，新入口用 `TEST_EXTENSIONS=all` 和 `--test extension_management`。分组可用逗号分隔扩展名。核对隔离数据库和 Redis 夹具，避免访问业务服务。
- **每批** 对独立清单做格式检查、全目标全功能严格 Clippy 和最低工具链全功能测试编译，实际运行受影响目标及新旧对照。最终在同一源码上执行守卫 `--final-checks`，按批记录失败、未验项和通过证据。

<a id="testing-rust-admin-catalog-bookmarks"></a>
### Admin 编号页拒绝访问回归

- 恢复后的测试结构核对了 Laravel Rust v0.3.0 的 Cargo 特性测试、隔离应用与数据库、可观察的 HTTP 成败路径和服务矩阵。本专项另外保留原有 Artisan、Worker 与 Chromium 的进程级边界。[应用测试指南](https://github.com/laravel/rust/blob/fbfe5334914f8dcb3808d6ca4233a80dc5bbc2a2/.agents/skills/testing-laravel-rust-apps/SKILL.md) · [框架测试文档](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/testing.md) · [框架验收工作流](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/.github/workflows/ci.yml)
- 前端曾在检查目录权限前丢弃未知编号，将 `/admin?tab=page-Z99` 渲染成首页。修复后，后台根路径将编号页交给现有目录权限检查，可打开的书签继续跳转到获准页面。未知编号和撤权后的编号显示 `Access denied`，不会渲染首页、受限页面或预留内容。
- Windows x64、Rust 1.99.0、Chromium 161.0.8219.4、临时 SQLite。`e22f260ca` 的内嵌资源用同一 Cargo 回归复现拒绝提示超时。基于 `148de8c8a` 重新生成并内嵌资源后，守卫下的 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa --test admin_menus -- catalog_bookmarks_require_visible_authorized_pages --exact --nocapture` 通过 1 项，叠加 `846aa4033` 后复跑通过（98.44 秒）。回归另核对允许访问的 `page-U01` 和授权撤销后浏览器拒绝、直接 API 403。发布路径覆盖内嵌资源的方式也通过同一浏览器断言。
- 在真实 Admin 宿主上发布基于 `16fdfd568` 重新生成的资源。响应字节与发布制品一致，Chromium 复跑未知编号拒绝、有效编号可访问、撤权拒绝及 API 403，外层守卫退出 0。
- `e3804d06b` 加本批变更在 WSL2、Rust 1.99.0 与真实 Chromium 上通过 `admin_menus::catalog_bookmarks_require_visible_authorized_pages`（300.97 秒，含测试内构建）。隔离宿主启用 `admin,blog,forum`，守卫的定向测试步骤退出 0。
- 第 93 批原 `tests/admin/install.py --binary <制品> --browser` 在同一修复上的 Admin 单独启用组合通过，`846aa4033` 上复跑退出 0（499.48 秒）。隔离对照沿用已核对的菜单分组修正，原拒绝提示和无越权内容断言均执行。其余安装场景和对照继续验收，原 Python 入口保留。
- Windows 上恢复的 `admin_install::variants::browser_sync` 在 Rust 1.99.0、临时 SQLite、独立 Mailpit 与真实 Chromium 中通过 1 项。Windows Docker 绑定统一使用普通路径，隔离夹具归属仍按规范化路径校验。`department_tree` 按接口定义和原对照断言为 `true`，组织记录仍按数组逐项核对。Cargo 在 Windows 发现 12 个 Admin 安装用例，在 WSL 发现 13 个安装用例及 6 个密码重置与数据库夹具用例。
- 基于 `846aa4033`，原 `--module blog --module forum --api-only` 对照退出 0，核对两个模块的本地化菜单与资源 Schema。恢复的 `admin_install::variants::api_modules` 同样通过实际 HTTP。
- 同一基线的原 `--fortify --passkey` 退出 0，经 Chromium 实测通行密钥注册、登录、审计及停权，另核对双因素设置、恢复码轮换和停用。原 `--fortify --browser` 和恢复的 Rust 浏览器入口均在 `Verify` 页重现超时。夹具在前置 HTTP 测试中启用了双因素，新的浏览器会话须提交未使用的恢复码。候选补上真实挑战请求，断言认证前工作台不可见、成功返回 204、随后工作台可见。旧浏览器对照完成全部场景并退出 0（426.84 秒），Rust 的 `browser_fortify` 复跑通过。同一次 Windows 矩阵的 Rust `passkeys` 也通过。
- 原双模块浏览器对照在同一制品上完成保护字段、数据库会话及队列、Blog 草稿恢复和历史、Blog 导入及 Forum 版本编辑，退出 0（645.34 秒）。Rust 入口曾在恢复后的删除请求得到 409。候选脚本的块内变量遮蔽了外层版本，修正后沿用旧脚本在恢复后提交版本 3 的行为。陈旧版本拒绝、成功删除后返回 404 和数据库归档版本的断言均保留。`browser_modules` 随后用真实 Chromium 和数据库 Worker 复跑通过，输出 Blog 草稿恢复、两模块版本编辑和 CSV 导入三组结果。
- 纯 API 与 Inertia 组合的 Rust 入口均在 Windows 通过，原 `--inertia-build` 使用同一制品与真实前端构建退出 0（93.26 秒）。通知用例发现新生成的宿主迁移排在待回滚的 Admin 迁移之后。候选把独立宿主的生成迁移放到基础迁移中，再核对 Admin 回滚升级后保留原通知以及 Worker 失败重试。Rust `notifications` 和原 `--inbox --api-only` 使用同一真实宿主通过，日志均记录通知任务重试并完成，旧对照耗时 81.47 秒。
- 页面指南的纯 API 场景复现了重复使用配置缓存的问题，旧库的回滚命令读取到已缓存的主夹具 SQLite 路径。新旧隔离对照为旧库指定独立缓存路径，真实指南页面仍使用原宿主的缓存。Rust `page_guide` 在完整界面和纯 API 均通过，原 `--page` 对照对应耗时 73.95 秒和 66.80 秒，均退出 0。
- 设置指南在完整界面和纯 API 下均编译实际文档示例，Rust `settings_guide` 通过。原入口的 `--site-settings` 对照分别使用两个指南制品，完整界面（60.83 秒）和纯 API（66.14 秒）均退出 0。

<a id="testing-rust-admin-database-queue"></a>
### Admin 数据库队列重试时限

- 原 `tests/admin/install.py --binary <制品> --database-queue` 在重试两个失败任务时超过原有 5 秒请求时限。独立 SQLite 宿主复现约 10.6 秒，日志显示 Horizon 对每条数据库队列事件尝试一次 Redis `SMEMBERS`。Horizon 现根据连接的实际驱动筛选 `JobQueued`，只有 Redis 驱动进入监控链。
- `846aa4033` 上叠加修复，以 Windows x64、Rust 1.99.0、临时 SQLite 和实际 Admin HTTP 复测，两条任务都成功入队，请求约 0.36 秒。原 `--database-queue` 对照完整退出 0，保持请求时限，并核对并发重试、批次取消、Worker 实际处理、失败留存和撤权。Rust `admin_install::variants::database_queue` 全场景通过（97.42 秒）。Horizon 包 `configuration::non_redis_queue_dispatch_does_not_resolve_horizon_storage` 通过，实际派发使用自定义名称的数据库连接事件，测试宿主无需可用的 Horizon Redis。
- 同基线的实际应用通过 `horizon-redis` 夹具连接独立 Redis 8.12.0。调用 `artisan queue:retry` 后，Redis 目标队列出现 1 条任务、Horizon 的监控集合出现该标签任务，SQLite 原失败记录移除。Redis 连接仍进入监控链。
- 另起的 Horizon 延迟事务用例在编译阶段终止，以便同一缓存继续第 93 批的全功能验收。守卫回收这次独立 Redis 容器。Redis 正向证据采用上面的实际 Artisan 与 Redis 状态检查。
- 在叠加两处运行时修复的 `16fdfd568` 隔离快照上，Rust 1.99.0、WSL2 Ubuntu 24.04 的构建守卫 `--final-checks` 通过。首次严格 Clippy 揭示共享伪终端夹具的 Linux 与 BSD 指针签名差异，修正该夹具后完整复跑通过。

<a id="testing-rust-batch-93"></a>
### 第 93 批 · Admin 安装与指南

- [admin_install](../../../tests/acceptance/tests/admin_install.rs) 负责配置、数据库、Artisan、HTTP、Worker 和宿主生命周期。Playwright 负责真实浏览器操作，Rust 通过进程管道向脚本传递本轮夹具状态。Unix 交互建号与 [admin_password](../../../tests/acceptance/tests/admin_password.rs) 复用伪终端和操作员夹具。
- 原 `installation/init_full_acceptance.py` 经前批迁移后只保留 Admin 使用的一次性口令辅助函数。本批由 [Rust 夹具](../../../tests/support/otp.rs) 接手这个调用，完整安装的 [install_full](../../../tests/acceptance/tests/install_full.rs) 保留既有六项验收入口。
- `846aa4033` 隔离快照叠加本批运行时修复与测试，Rust 1.99.0、Windows x64 运行 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features admin-spa,admin-excel --test admin_install -- --test-threads=1 --nocapture`。首轮有 6 项通过，另 6 项修正夹具或串行复跑后全部通过（2334.51 秒）。`browser_sync` 和 `bundled_ui` 保持原请求时限和浏览器断言。在 WSL 另执行仅 Unix 支持的交互建号，合计覆盖 `admin_install` 的 13 个 Cargo 用例。
- WSL2 Ubuntu 24.04、Rust 1.99.0，先在同一守卫缓存编译 `admin,blog,forum` 宿主，再执行 Cargo 生成的 `admin_password`。6/6 通过（390.11 秒），包括 SQLite、MySQL 8.4.13、PostgreSQL 18.7 的交互式密码操作、外部认证入口及两项数据库夹具拒绝用例。首次在同一缓存并行编译导致嵌套构建超过 300 秒，改为顺序预编译后通过，保留原时限。
- 在同一 WSL 快照切换到仅启用 Admin 的宿主，`variants::create_admin` 通过（284.77 秒，包含应用编译）。原 `--create-admin` 对照用该宿主的独立制品通过同样的终端输入和 HTTP 流程（126.77 秒）。守卫随后回收冷增量会话约 10.11 GB，另清理已验证的临时制品副本，保留构建缓存、候选源码及验收日志。
- 包含协作者独立浏览器验收的 `e3804d06b` 快照叠加本批测试，WSL2、Rust 1.99.0 在守卫下完成全仓 `--final-checks`。格式检查（70.01 秒）与 `cargo clippy --workspace --all-targets --locked -- -D warnings`（650.66 秒）均退出 0。
- Windows、Rust 1.99.0 对独立清单启用 `admin-spa,admin-excel`，两个测试目标的锁定严格 Clippy 通过（17.80 秒）。
- WSL2、Rust 1.99.0 在 `60c704b0c` 叠加第 93 批并移除五个旧入口的快照上，通过独立清单 `cargo fmt --all --check`（7.15 秒）、锁定全功能全目标严格 Clippy（77.15 秒）和 `cargo test --locked --all-features --no-run`（141.78 秒）。Cargo 产出 78 个可执行文件，包含 `admin_install` 和 `admin_password`。
- 同一交付快照的根工作区守卫 `--final-checks` 通过，格式检查耗时 78.78 秒，严格 Clippy 耗时 527.42 秒。推送前主分支已快进至含协作者 CMS 变更的 `52e57b7b7`，复核了本批暂存范围。
- Windows 以 `TEST_ADMIN_PREVIEW_PORT` 定向运行 `variants::bundled_ui`，请求打印出的后台入口获得 HTTP 200，页面引用实际 Admin 脚本。180 秒预览结束后继续撤权断言，测试退出 0（301.79 秒）。
- 全仓品牌检查报告 20 处，已和 `60c704b0c` 逐行、逐次数对照，均为该基线已有内容。第 93 批的新测试和改动行通过本次核对。

<a id="testing-rust-batch-94"></a>
### 第 94 批 · 认证安装

- 从 `eb47cf6c7` 恢复 [auth_install](../../../tests/acceptance/tests/auth_install.rs) 候选，隔离源码和编译缓存复用第 93 批的工作流。WSL2 Ubuntu 24.04、Rust 1.99.0 下，Cargo 发现 10 项，其中两项数据库夹具拒绝用例实际通过。其余 8 项覆盖 MySQL、PostgreSQL 各自的 Fortify、通行密钥、自定义模型与 `install:init`。
- 浏览器场景使用 Node 24.15、Playwright 1.66.1 和 Chromium 161.0.8219.4。客户端锁定 `@laravel/passkeys` 0.4.1，用 esbuild 0.27.2 打包，沿用 [API-F02 的固定来源](api-f02/README.md)。
- 首次生成 MySQL 自定义通行密钥宿主时，级联删除夹具把通用 `Value` 传给 `User::find`，与生成的 `u64` 主键签名不符。测试先从已认证的宿主模型取得类型化主键，再用公开 `User::find` 读取该用户。公开 `delete(self)` 消耗实例，夹具使用该用户的副本执行删除，然后用原实例检查关联记录已级联删除。旧对照的隔离副本同步调整这两处调用。
- Rust 1.99.0 在临时 MySQL 上由真实 Artisan 生成自定义通行密钥宿主，随后运行 `cargo check --locked --offline --features fortify --bin main` 通过。临时编译探针已移出 Cargo 发现目录，运行验收继续使用 `auth_install`。
- 首轮 MySQL `init_mysql` 已完成首装、原始应用的 HTTP 检查、重复安装、守卫冲突和缺半套密钥拒绝。生成应用 `GET /api/init-auth-tokens` 的 500 定位在 Passport 读取密钥。WSL 的默认 DrvFs 挂载将私钥和公钥都呈现为 `0777`，触发原有的权限拒绝。只对同一项目 `target/tmp/` 下的隔离验收目录启用 DrvFs `metadata` 后，同一应用制品在独立临时 MySQL 上以私钥 `0600`、公钥 `0660` 完成注册及两种令牌签发，HTTP 返回 200。认证夹具现在在写入临时环境变量前检查 Unix 文件权限，并检查安装器生成的密钥模式。原权限校验及后续守卫断言均继续执行。
- 首轮 PostgreSQL 的初始宿主已绑定端口，随后原始 HTTP 检查在读取响应时超时。恢复旧入口的 HTTP 就绪检查，最多等待 30 秒并用 1 秒单次请求轮询 `/up` 至 200。首页和匿名 API 继续分别使用原有 3 秒、5 秒时限，断言 HTTP 200、401。
- MySQL 冷首页曾在原时限下超时，独立复测首次响应为 3.13 秒，使用缓冲写入后为 0.16 秒。两次 `view:cache` 均原子发布两个模板产物，模板临时文件的写系统调用由 7,668 次降至 6 次。`init_mysql` 复跑通过冷启动 HTTP 断言并进入重复安装，保持原时限及响应码要求。
- 原生 Windows、Rust 1.99.0 的框架 `blade_app`、`blade_facade` 和 `routing_shortcuts` 分别通过 12、7、3 项。Blade 容器用例以规范化的应用根路径核对完整渲染结果，路由验收的环回 HTTP 客户端直连隔离宿主，保留原路由、状态码、错误路径和缓存断言。
- 在 `96f65404b` 叠加 Blade 修复及其回归夹具的同一快照，Windows 严格工作区 Clippy 通过。Windows 全仓格式进程启动返回 206，改在 WSL2 用 Rust 1.99.0 对同一源码执行 `cargo fmt --all --check`，结果通过。品牌报告对比路径与原文均对应相同的 20 处基线记录。
- 启用 DrvFs `metadata` 后，MySQL 完整复测的首次构建在旧脚本已有的 900 秒时限内未完成链接。PostgreSQL 完成首装、检查到密钥 `0600`／`0660`，通过冷首页和匿名 API 断言并进入重复安装。MySQL 在本轮 PostgreSQL 结束后独占 WSL 构建缓存复跑，继续沿用 900 秒时限。
- PostgreSQL 18.7 的 `init_postgres` 退出 0（2195.72 秒）。通过实际首装、重复和强制安装、守卫冲突和缺半套密钥拒绝、四项 Passport／Sanctum 守卫断言，以及 Fortify 注册、邮件、改密、双因素、限流和关停。生成应用完成回滚重迁、严格 Clippy 和关闭默认特性的构建。第一次两项合跑的总退出码为 101，失败项为上面记录的 MySQL 首次构建超时。
- MySQL 8.4.13 的 `init_mysql` 串行复跑退出 0（1990.82 秒）。在原 900 秒单次安装时限内完成安装器重建，并复验原始 HTTP、安装冲突、密钥保护、四项 Passport／Sanctum 守卫断言和完整 Fortify 流程。迁移回滚重迁、严格 Clippy 及关闭默认特性的生成应用构建通过。
- MySQL 8.4.13 的 `custom_mysql` 和 PostgreSQL 18.7 的 `custom_postgres` 退出 0（1499.99 秒、1616.35 秒）。两个生成宿主均通过真实 Chromium 与固定 Passkeys JS 验收，覆盖跨会话拒绝、单次挑战、并发计数器、跨账号确认和删除拒绝、可发现登录、挑战过期、删除、10／11 限流、用户删除级联及自定义 Eloquent 字段、关系与事件。生成应用的迁移回滚重建、严格 Clippy 和关闭默认特性的构建通过。
- 2026-12-22 Codex 更新中断了进行中的 `fortify_mysql`，守卫记录退出码 129。保留原日志和制品，核对标签、挂载路径后清理了残留的临时 Mailpit 容器。复跑复用同一缓存，范围为 `fortify_mysql`、`fortify_postgres`、`passkeys_mysql`、`passkeys_postgres`，已通过的自定义场景沿用原结果。
- MySQL 8.4.13 的 `fortify_mysql` 复跑退出 0（1725.49 秒）。普通生成应用通过安装和重复安装、真实 HTTP 与回环邮件、双因素和恢复、密码重置、限流、迁移回滚重建、严格 Clippy 及关闭默认特性的构建。
- PostgreSQL 18.7 的 `fortify_postgres` 复跑退出 0（1622.74 秒）。隔离库上的普通安装通过同组 HTTP、回环邮件、迁移、严格 Clippy 及关闭默认特性的检查。
- MySQL 8.4.13 的 `passkeys_mysql` 退出 0（1582.89 秒）。默认模型在真实 Chromium 上通过注册、确认、可发现登录、会话隔离、重放、并发计数、挑战过期、限流、删除及级联检查，生成应用完成迁移重建、严格 Clippy 和关闭默认特性的构建。
- PostgreSQL 18.7 的 `passkeys_postgres` 退出 0（1566.48 秒），通过相同的默认模型、Chromium、数据库及生成应用检查。应用更新后重跑的四项合计 4/4（6528.20 秒）。连同此前的初始化与自定义模型，八项安装场景均通过。
- `1c5cb33c1` 叠加本批改动并移除两个 Python 入口的 WSL2 快照，通过独立清单格式、全功能全目标严格 Clippy 和锁定全功能编译，产生 91 个测试制品。`auth_install -- --list` 发现 10 项，两个数据库夹具拒绝用例在交付快照复跑通过。
- 同一快照的守卫 `--final-checks` 通过。全仓格式耗时 66.09 秒，工作区全目标严格 Clippy 耗时 1210.73 秒。提交前快进合入并行工作线的 `870804a3c`，九份 Rust 与生成模板源码同验收快照逐字节一致。迁移后原清单只剩扩展生命周期的一个 Python 文件。
- 守卫曾回收 897 个冷增量会话，释放约 20.76 GB。后续认证复跑在约 108 GB 可用空间下使用同一缓存，并将本工作流的冷增量软预算设为 24 GiB。守卫仍执行项目的 32 GB 磁盘停线。

<a id="testing-rust-batch-95"></a>
### 第 95 批 · 扩展生命周期

- 从本机交接包恢复候选，运行快照以 `2bdb5a213` 为基线。[Rust 入口](../../../tests/acceptance/tests/extension_management.rs)逐项比对真实 Artisan `install:list` 的 48 个可独立安装入口，使用临时 SQLite，覆盖重复安装、预检与依赖拒绝、停用和重装、真实 HTTP、适用的包发现、定制文件、迁移账本及业务数据保留。
- gRPC 核对启用时的实际监听、停用时端口不可达和已有路由保留。Inertia 核对实际首页的 JSON 响应和组件、停用后 Blade HTML、重装后恢复。AI Gateway 实测依赖和宿主代码引用均阻止停用，停用网关仍保留显式启用的 AI。SMS 的数据库 Worker 实际领取并完成夹具任务，领取前及领取中均拒绝停用并保持队列行与清单不变。
- WSL2 运行对照修正 Artisan 输出的 `INFO` 前缀后，gRPC 首轮在嵌套全目标编译达到原有 1200 秒时限。Windows x64 复用 Rust 1.99.0 与同一原生缓存，保留时限。测试宿主保留必要的系统工具链环境并正确转义 SQLite 路径。隔离源码的 Windows 扩展路径可复现 MSVC `LNK1181`，Rust 自带的 `rust-lld.exe` 在相同路径及实际安装矩阵均可链接。
- 测试将固定宿主放在守卫测试输出目录之外，安装器在宿主内复用 Cargo 预检缓存。应用运行数据仍由守卫分配，SMS 在两种夹具布局均实测通过。Scout 首轮触发 32 GB 停线，修复 `40ae65b8c` 令守卫待 Windows 子进程退出后统一持锁清理，实际项目级回收 143,663,869,952 字节。保留候选源码、日志和业务数据，原断言继续执行。
- 在 `40ae65b8c` 上对同一隔离快照运行移动 Rust 入口前后的 `cargo metadata --locked --no-deps`。独立清单由 92 个目标变为 93 个，唯一新增项为 `extension_management`。同一快照定向严格 Clippy 通过，Cargo 的 `--list` 正常发现 `lifecycle`。
- Windows x64、Rust 1.99.0 以 `TEST_EXTENSIONS` 分组执行 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --test extension_management -- --exact lifecycle --test-threads=1 --nocapture`，监控汇总的通过集合与原定 43 项完全一致。最后一组 Tinker、Translate、Web3、Webhook Client 和 Webhook Server 的 Cargo 进程退出 0（2497.98 秒）。运行明细见 `target/tmp/t93l/extensions95/native-*.stdout.log`，监控汇总见同目录 `native-supervisor.stdout.log`。
- `admin,admin-api,cms,blog,forum` 的原场景和断言保留在默认的 48 项矩阵，按交接由对应工作线复跑。这五项本轮已核对 Artisan 注册及未启用状态，逐项安装往返沿用各模块账本的历史证据。复跑可按[官方扩展生命周期](../../../tests/README.md#官方扩展生命周期)设置 `TEST_EXTENSIONS=admin,admin-api,cms,blog,forum`。
- 移除旧 `tests/extensions/extension_management_acceptance.py`，复跑说明和完整安装账本改用 Cargo 入口。外部供应商、业务数据库和持久卷不在本次本地生命周期矩阵中。
- WSL2 Ubuntu 24.04、Rust 1.99.0，在 `40ae65b8c` 叠加新测试并移除旧入口的快照上，独立清单格式检查（7.40 秒）、全功能全目标严格 Clippy（68.37 秒）和锁定全功能测试编译（154.70 秒）均通过，产生 93 个测试制品。Windows 运行快照、WSL2 验收快照与提交候选的三份 Rust 文件逐字节一致。Windows 结束后核对宿主的清单、锁文件及装配与路由文件均还原，且已移除临时 `.env`。
- 同一交付快照的守卫 `--final-checks` 通过，根工作区格式检查耗时 68.25 秒，`cargo clippy --workspace --all-targets --locked -- -D warnings` 耗时 1351.17 秒。独立套件与根工作区的完整输出见 `target/tmp/t93l/extensions95/final-95-wsl.log`。
- 以 `2906fc758` 盘点 `(^|/)tests/.*\.py$`，142 个 Python 测试路径在应用及各包的交付树中均已清除。工程守卫、工具及隔离服务夹具仍在 `scripts/`。本批品牌检查复核 24 条基线报告，均可按文件、原文和次数在 `40ae65b8c` 对应，没有新增项。

<a id="testing-rust-admin-extension-lifecycle"></a>
### 2026-12-23 后台及内容模块生命周期补验

- 隔离源码 `e605d8f19`，Windows x64、Rust 1.99.0、独立 SQLite。构建守卫下设置 `TEST_EXTENSIONS=admin,admin-api,cms,blog,forum`，运行 `cargo test --locked --manifest-path tests/acceptance/Cargo.toml --test extension_management -- --exact lifecycle --test-threads=1 --nocapture`。Cargo 发现 `lifecycle`，五个实际安装往返均通过，退出 0，耗时 2803.08 秒。日志见 `target/tmp/r7native/lifecycle.log`。
- 核对真实 Artisan、适用的依赖阻断、停用入口、原位重装、定制文件、迁移账本和业务数据保留。验收退出后对比宿主清单、装配、路由和四份迁移，确认原文件恢复且临时 `.env`、配置和静态文件已清理。与第 95 批已有的 43 项合计覆盖 48 个扩展入口，结果保留各自源码快照和平台。三库模块联验见[Windows 四模块实测](admin-r7-pages.md#r7-windows-module-consumers)。
