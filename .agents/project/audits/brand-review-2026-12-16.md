# 品牌与托管环境复核

基线为 `918dcb312`。按[品牌表述](../conventions.md#品牌表述)复核原检查的 90 个文件、137 项提示（128 行未裁决内容、8 个文件名、1 个退役标识）。[当前裁决清单](brand-retentions.json)单独记录具体文件、行、次数和用途，历史快照只作证据。

| 原提示 | 决策 | 验证依据 |
|---|---|---|
| 98 项来源和外部契约 | 88 行原样保留，8 个路径单独保留，2 行 Vite 导入只改本地变量，保留真实包名 | 分发许可、源码出处、导航基线、固定消费者、前端依赖和平台变量。对照固定消费者入口及两套前端构建 |
| 30 项自有表述 | 6 处文档首页和命令说明、2 处 Vite 调用、2 处命令注释、11 处私有托管环境标识、9 处 Inertia 说明和样本按职责改写 | 同步根 README。插件、外部键、公开 API 和错误断言保留 |
| 8 项派生包维护信息 | 两个包的仓库、文档、社区与安全报告指引改指本项目，另列原始仓库 | 原始包名、版本、来源、MIT 许可和第三方声明随包保留 |
| 1 项构建互斥标识 | 验收输出锁改为 `.test-artifacts.lock`，创建和清理复用同一常量 | 同一目录二次获取被拒绝，释放后复用相同文件，未登记非空目录仍拒绝接管 |

## 检查边界

- 通过 Git 枚举已跟踪和未忽略的新文件。只在 Git 依赖目录规则中补齐前端单独安装生成的 `resources/js/node_modules/`，已跟踪文件、两份包清单和锁文件仍受检。第一次带依赖扫描暴露此遗漏，保留已安装依赖复验。
- 不再合并四份历史快照作为许可。仅按相对路径和完整规范化行计数，换行位置和缩进不影响裁决。文件名不授权正文。重复、改写、缺失、无理由及过期登记报错。退役标识检查独立于清单，也检查文件名。
- 其他工作区升级时，先停止使用该临时目录，在清理协调锁和输出锁下将 test-output 中的 `.openrust-test-artifacts.lock` 原位改名为 `.test-artifacts.lock`，保留内容。无法确认归属或锁仍在使用时改用新的独占工作流，不删除已有输出。本机另用两进程实测 macOS 原位改名保持 inode 及排他性，持锁时新版守卫拒绝进入，释放后可复用。在清理协调锁下对本机 80 个工作流标记逐一验证文件身份，含 3 个持有中的标记，未中断任务或重建锁。

## 托管环境

固定框架 [env.rs](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/core/src/config/env.rs) 的 `unquote`、`is_blank` 和 `boolean` 同时服务于同目录的 app 与 database。原 HTTP 只认 `1` 和 `true`，数据库只认 `true`。现统一读取平台变量 `LARAVEL_CLOUD`，无值默认关闭，非法值报配置错误。HTTP 默认信任边界随开关变化，显式策略优先。数据库只转换目标驱动默认连接 URL 凭据中的裸加号，保留编码加号、库名、查询串与独立写连接。

## 隔离验收

从仓库根经 `tests/build_guard.py` 使用独占工作流，源码基于上述提交叠加本次变更。未使用用户数据库或外部托管平台。

- `cargo test --locked -p openrust --test trusted_proxies` 通过 11 项，含 TCP 请求的多种真值、假值、主机及显式代理策略。框架 `config_section_replacement` 的 `typed_database_normalizes_only_cloud_url_credentials` 覆盖五种 URL scheme、大小写、引号、空值与非法值。
- SQLite 的 `typed_database_endpoint_environment_drives_http_and_artisan` 通过。通过 `tests/mysql_acceptance.py` 和 `tests/postgres_acceptance.py` 分别启动 MySQL 8.4、PostgreSQL 18 临时实例，创建 `fixture+cloud` 数据库、含空格的用户名和含加号及空格的随机密码。设置 `REQUIRE_DATABASE_CLOUD=1` 和夹具 URL，运行同一测试目标的 `typed_database_cloud_url_authenticates_over_http`，默认及原生驱动均验证启用后连接成功、关闭时拒绝错误凭据。未连接真实 MariaDB 或 SQL Server。
- `cargo test --locked -p openrust-inertia -p openrust-inertia-macros` 通过 119 项（含 32 项文档测试）。根与 `resources/js` 分别安装锁定依赖，`types:check`、`build`、`types:inertia`、`build:inertia` 通过。文档站 `npm run build` 通过 3 项脚本测试、每语种 117 个导航章节和 119 个 Markdown 文件检查及静态渲染，仍有大于 500 kB 的分块提示。
- `cargo test --locked -p openrust --features inertia --test laravel_rust` 的固定应用和路由消费者通过。用同批构建的应用入口分别设置 `1`、`0`，独立 SQLite 文件各执行三项迁移，HTTP `GET /up` 均为 200，`artisan list` 均退出 0。首次用空内存库无法提供独立队列所需的表，改用已迁移文件后保留队列运行。`bogus` 启动失败，退出 1 并指出开关必须为布尔值。
- `python3 -B .agents/project/tools/test_check_branding.py` 通过 6 项。`python3 -B tests/build_guard_test.py` 通过 25 项，macOS 跳过 Windows Job 专项。`python3 -B .agents/project/tools/check_branding.py` 核对 8 个路径、151 行（含此前已裁决内容与新增测试），无未裁决项。
- 隔离源码的 `cargo fmt --all --check` 和 `cargo clippy --workspace --all-targets --locked -- -D warnings` 通过。磁盘接近停线时主动暂停本批首次 Clippy，持锁清理本工作流的增量构建产物后完整重跑。共享工作区另复跑品牌检查和两组 Python 回归。
