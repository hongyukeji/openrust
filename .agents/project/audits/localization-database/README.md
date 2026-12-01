# 数据库翻译扩展验收

2026-11-21。隔离基线 `db854be5b`；本批只实现 `openrust-translation-database`、本包测试与三语 localization 正文。不修改共享框架／API 站点／公共导航；认证 PostgreSQL 完整联测独立记录于 [init-auth 补验](../00-03/init-auth.md#2026-11-21-postgresql-18-完整认证补验)，不纳入此处通过结论。

## 上游调研与复用

联网读取官方 GitHub API、固定源码、许可证和测试，不以星数作为设计依据：

- [Spatie Laravel Translation Loader 2.8.3](https://github.com/spatie/laravel-translation-loader/tree/17fa7d211bca1423a0e424823e7fddd5c2bc4ab6)，提交 `17fa7d211bca1423a0e424823e7fddd5c2bc4ab6`，MIT。核对 README、LanguageLine、TranslationLoaders/Db、TranslationLoaderManager、migration、Feature/TransTest、JsonTransTest、LanguageLineTest、TranslationManagerTest 与 DbTest。采用 `language_lines` 的 `group`／`key`／`text` 多语言 JSON 结构、group `*` 的字面键、普通组点分键、数据库覆盖文件、包命名空间只走文件的行为。保留上游 MIT 许可于包内 `LICENSE.spatie.md`。
- [Barryvdh Laravel Translation Manager](https://github.com/barryvdh/laravel-translation-manager/tree/60b0ebdbf997dd55346cf6219d321876fb6eb03c)，提交 `60b0ebdbf997dd55346cf6219d321876fb6eb03c`。README 明确是文件导入／数据库编辑／导出管理，不直接替换运行时翻译系统，因此不引入管理 UI、扫描与导出工具。
- [Spatie Laravel Translatable](https://github.com/spatie/laravel-translatable/tree/bc0a5ffba85fcd207320e095dc0f23566d56d734)，提交 `bc0a5ffba85fcd207320e095dc0f23566d56d734`。用于业务模型字段多语言，职责不同，不将其当作界面词条 Loader。
- 固定 Laravel `1449bf241017087fbd38c118ecaabef3f6797fdc` 的 Loader／FileLoader／Translator 契约见 [03-10](../03-10/README.md#可插拔异步翻译源)。本包复用现有异步 Loader 与 `Lang::loadFrom`／`Translator::loadFrom`，不替换框架的查找系统。
- 核对旧版 `v0.x` `6d1a81924451e15f595f68c8dfb520ad6d6c44cf` 的包源码、README 与测试。保留精确语言来源合并、空字符串覆盖、失败保留已发布目录和应用隔离用例；不迁入旧 MVCC 修订、Mutation、事件、通知与后台刷新机制。现有 FileLoader 的递归组／列表索引合并规则在本包复用。

PHP 依赖不能直接链接 Rust；本包只增加对现有 framework、serde_json 的生产依赖，测试使用已有 tokio／tempfile／axum，锁文件不引入新 registry 版本。`DatabaseLoader` 保留主线已定公开类型名；显式 Connection 代替 PHP 全局模型／provider 解析，写入与迁移使用现有 Query Builder／Schema，无需增加新的仓储或管理框架。

## Rust 适配与支持边界

- 同一行 `text` 保存各精确规范语言的字符串；null／缺失保留文件值。语言回退由现有 Translator 统一执行，而非 Spatie 模型每行先回退，防止回退语言数据库词条覆盖所选语言文件。
- 加载异步、翻译查找同步，显式物化后一次发布；没有第二套缓存或自动刷新。
- 缺表、数据库／文件／解析故障均返回 Source，保留旧目录。与 Spatie 缺表自动回文件的行为不同，避免显式重载失败时丢失已发布数据库词条。
- 每组默认 10,000 行，上限加一检测超额且不截断；重复／父子冲突与超过 128 层点分键报错，避免数据库行顺序决定结果。SQL 参数绑定；再次精确比较 group 防止排序规则混入资源。
- 显式选择表和连接，支持连接自身前缀；包命名空间不查询数据库。发布原子性不承诺跨组 SQL 事务快照。
- 数据库行为最初只验证 PostgreSQL 18；后续 MySQL 8.4、SQLite 实测见下方补验。不新增翻译管理后台、安装命令或隐式迁移。

## 实际验证

隔离源码与证据：`/private/tmp/openrust-translation-database-20261121/final-source/`；专属 target 位于同批 `target/`。Rust 1.94.0，`CARGO_INCREMENTAL=0`，jobs=3，dev/test debug=0。未在活跃工作树构建，未连接开发数据库。

- `python3 -B tests/postgres_acceptance.py -- cargo +1.94.0 test --locked --offline -p openrust-translation-database`：PostgreSQL **180006**，8 项测试全部通过，4 个 rustdoc／README 示例全部通过。覆盖 native JSON 正式表、默认表名、多语言／null／点分与字面键、文件／列表索引／空串／回退与删除恢复、重复冲突／格式错误／行数与深度限制、批次失败不发布、独立连接／表／译器，以及两个真实 HTTP 应用 Provider 装配和 Lang 门面隔离；包命名空间无数据库表时仍能读取文件。
- `cargo +1.94.0 clippy --workspace --all-targets --all-features --locked --offline -- -D warnings` 与 `cargo +1.94.0 fmt --all --check` 通过。
- `node docs/tests/check_content.mjs`、三语 `npm --prefix docs run build`、`check_browser.mjs` 的根／子目录三语桌面与移动 12 项、`check_translation_database.mjs` 的两挂载三语 6 项全部通过。
- 初次正式表测试发现 Schema::string 要显式传 None 长度，修正实现夹具与所有使用示例后重跑；早期五字段方案仅保留隔离候选，未合入。

完整日志保留同批目录中的 `final-postgres-complete.log`、`final-clippy-complete.log`、`final-fmt-complete.log`、`final-docs-content.log`、`final-docs-build-verified.log`、`final-docs-browser.log` 与 `final-docs-translation-browser.log`。API 页面和快照由核心框架对话更新。

验收后清理自有闲置 target，保留源文件与日志；文档依赖为符号链接，只解除本批链接，未删除共享依赖。随后清理自有文档构建产物，第二遍 Available 从 56,660,884 KiB 到 56,786,064 KiB，实测差额 125,180 KiB；首遍 target 清理遇到符号链接保护后停止，未记录完整首遍前后差值。保留所有源码、失败夹具、固定上游源码、日志、数据库及数据卷。清单见同批 `cleanup-final.json`。


## 2026-11-21 三库补验

基于 `95e904727` archive，隔离源码 `/private/tmp/openrust-init-auth-20261121/source`，复用已无原构建进程的本批专属 target；Rust 1.94.0，2 jobs，增量关闭、dev debug=0。测试通过 `OPENRUST_TEST_TRANSLATION_DRIVER=pgsql|mysql|sqlite` 运行同一组行为，PostgreSQL／MySQL 强制要求隔离 wrapper 的 URL、REQUIRE 与容器标识，SQLite 创建独立临时文件，不访问应用数据库。

- PostgreSQL 18.6（180006）、MySQL 8.4.13、SQLite 各 **8 项行为测试 + 4 个 rustdoc／README 示例**全部通过。每库均覆盖多语言及点分／字面键、空串／null／文件覆盖／列表与语言回退、错误目录与限制的原子发布、重复冲突、独立连接和应用、Provider 真实 HTTP、原生 JSON 与默认 `language_lines` 表结构。
- 首轮 SQLite 夹具未显式创建文件而连接失败；按框架现有 `create_if_missing(false)` 契约创建专属临时文件后通过，没有放宽生产连接行为。
- 生产翻译 Loader 无需新增抽象、仓储、缓存或驱动特例；复用现有 Connection／Query Builder／Schema 即可完成三库。Spatie 2.8.3 `TranslationLoaders/Db.php` 固定源码再次联网核对，沿用前述契约。

证据在同批 `translation-postgres.log`、`translation-mysql.log`、`translation-sqlite.log`。文档中的支持范围同步更新为 PostgreSQL 18、MySQL 8.4 和 SQLite；其他数据库仍需独立行为验证。

## 2026-11-26 主分支命名统一

- 目录、Cargo package／feature、Rust crate 导入、完整初始化预设、验收脚本及三语文档统一使用 `localization-database` 对应的新名称；`language_lines` 和既有迁移 SQL 原样保留。
- Rust 1.94 格式及严格 Clippy 通过。SQLite、MySQL 8.4、PostgreSQL 18 各 9 项通过，三语站点构建及两挂载点共 6 项浏览器检查通过。证据见 `target/tmp/localization-rename-master/verify.log` 与 `docs.log`。

## Windows 全新安装端到端复验

Windows x64 MSVC、Rust 1.95.0 下，隔离 SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 均通过 `tests/localization_database_acceptance.py`。该流程核对迁移发布内容和重复发布、Artisan 建表和迁移状态、启用数据库源前的缺表错误、HTTP 刷新及失败后的词条保留、配置缓存和独立队列 Worker。

验收脚本显式设置测试语言和回退语言为 `en`，按 UTF-8 读取 Artisan 输出。默认测试栈曾在执行队列作业时溢出，重新链接消费者时使用正式主程序相同的 16 MiB PE 栈。隔离源码基线为 `2279795e5`，其中本地化扩展生产代码及迁移模板与当前提交一致。命令为 `cargo rustc --locked --features localization-database --test localization_database_app -- -C link-arg=/STACK:16777216`，日志见 `target/tmp/moderation-win-02f9871d9/localization-publish-*-msvc.log`。最终发行快照的组合验收见 REL-V01。

## Linux AMD64 与 ARM64 候选的迁移发布

Windows x64 Docker Desktop 使用 `d0608dddd` Linux AMD64 九扩展镜像及[含 Worker 自动恢复修复的 Linux ARM64 九扩展镜像](../extension-goal-gates.md#内嵌-worker-默认断连恢复修复)，两份镜像分别在禁用网络并绑定隔离应用根目录的容器中运行 `artisan vendor:publish --tag=localization-database-migrations`。首次发布均生成一份 `language_lines` 建表模板，SHA-256 与冻结源码一致。对文件加入定制后重复发布，文件哈希保留定制值。加 `--force` 再发布时恢复模板原始哈希，目录仍只有一份迁移。日志见 `target/tmp/worker-release-linux-amd64/localization-publish/`。最终 Linux 交付快照的数据库 Loader、HTTP 刷新及独立 Worker 仍按 REL-V01 验收。

从冻结提交 `d0608dddde243b624bb94bd012807b57fefe88bd` 用 Rust 1.95.0 和锁定依赖构建 Linux AMD64 `localization_database_app` Release 测试制品，启用与九扩展候选相同的 feature，ELF SHA-256 为 `b8a81ca81de42964ae11f3830ea4e7e94bda082488c8f6f4ce5ac64ac351a5b1`。Ubuntu 24.04 WSL2 直接运行该制品，SQLite、隔离 PostgreSQL 18.7 与 MySQL 8.4.13 均通过 `tests/localization_database_acceptance.py`。实际检查覆盖迁移发布及幂等、启用数据库 Loader 时缺表的启动错误、HTTP 刷新成功及失败后保留译文、独立 Artisan 读取、配置缓存下独立 Worker 的数据库译文读取。日志见 `target/tmp/localization-linux-release/{build,sqlite,pgsql,mysql}.log`。
