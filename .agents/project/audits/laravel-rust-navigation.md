# 固定 Laravel Rust 文档入口初步对照

## 2027-01-02 三语数据库测试与替身全章 {#lr06-database-testing-and-mocking}

从三语 `testing/database-testing.md` 核对全部 54 个 Rust 片段。15 个 SQLite 片段按逐字摘要复用原骨架、文件库、事务播种和模型断言的运行证据。其余 39 个原样片段以 `d86bfbae5` 的 Windows x64／Rust 1.99.0 候选实测，SQLite 九项、MySQL 8.4.13 二十七项及 PostgreSQL 18.7 三项均通过。覆盖 SQLite 播种、软删除及查询计数，MySQL 托管库、独立子进程退出后的恢复、持有租约时拒绝恢复、迁移回滚、截断播种、事务和多连接隔离，以及 PostgreSQL 应用骨架迁移与 HTTP。每个后端按适用目标执行，零失败及忽略。

三语 `testing/mocking.md` 的九个片段逐字比对已通过的替换服务、Facade spy 和测试时钟消费者。数据库与替身两章复用经过正文摘要核对的三语站点和冻结 Rustdoc，在 `/`、`/docs/` 共通过六项 Chrome 检查。守卫 `lr03-connection-lifecycle` 的新日志为 `target/tmp/lr03-connection-lifecycle/testing-database-complete-second.log`，浏览器日志为 `target/tmp/lr06-contracts/testing-database-mocking-site.log`。 [原 SQLite 骨架证据](#lr06-application-test-examples) · [替身实测](#lr06-utilities-examples)

## 2027-01-02 三语 HTTP 测试全章 {#lr06-http-testing-guide-examples}

以 `d86bfbae5` 的 `testing/http-tests.md` 为输入，逐语运行第 1、2、3、5、6、7、8、9、13、16、19 段，三语共 33 个实际 HTTP 测试通过，零失败及忽略。Windows x64／Rust 1.99.0 复用配套框架及骨架。应用内核核对健康检查、请求复制、重定向后的 Cookie 回放及手动覆盖、真实 multipart 的 PNG 尺寸与普通字段、Unicode 下载名、HTML 断言、JSON 结构、失败流保留的正文及捕获容量。健康和复制示例复用原骨架装配。 [既有 HTTP 测试回归](00-02/lr-02-http-testing.md#rel-v01-response-redirect-report)

从 `d86bfbae5` 的干净快照以 `--no-default-features --features inertia` 构建骨架与框架。三语全部 57 个 Rust 片段原样执行，零失败及忽略。追加核对 `acting_as` 与嵌套会话、错误袋、真实报告、Blade 片段与视图数据、会话登录、具名处理器及签名重定向、Inertia 初始页面与 `reload_only`。三语 Chrome 在 `/`、`/docs/` 通过，浏览器继续使用冻结的 39 库 Rustdoc。 [固定上游测试章节](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/testing.md)

构建守卫 `lr03-connection-lifecycle`。日志 `target/tmp/lr03-connection-lifecycle/{testing-http-guide-first,guide-consumer-cargo,testing-http-guide-complete-second}.log` 和 `target/tmp/lr06-contracts/http-testing-guide-site.log`。

## 2027-01-02 三语前端章节的 Inertia 示例 {#lr06-inertia-guide-examples}

以 `054215bd6` 的隔离源码、Windows x64 和 Rust 1.99.0 锁定构建启用 `inertia`。从三语前端正文逐段提取源码并记录 SHA-256，三个语言各 11 段，发现并运行 33 项，全部通过。框架 HTTP 内核验证首屏 Blade 与协议 JSON、GET／HEAD、常驻与合并属性、202 组合响应、分页元数据、私有频道监听、表单错误、404 协商、410 属性异常、303 回跳及闪存、分页断言与分组延迟重载。类型化广播同时验证有值和空的 `broadcast_props`。组合响应的 Web 会话保留 `no-store` 并追加 `private`，过期回跳保持同源绝对地址。例子通过实际异常渲染器注入 `TokenMismatch`，原生缺失令牌、真实 Reverb 与 SSR 故障回退复用原有专项。 [固定上游 Inertia](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/inertia.md) · [真实令牌与回跳](00-02/lr-02-http-testing.md#inertia-导航历史与过期回跳) · [真实 Reverb](00-02/lr-02-http-testing.md#inertia-广播推送属性) · [SSR](00-02/lr-02-http-testing.md#inertia-服务端渲染与回退)

三语内容检查各覆盖 122 个导航章节与 124 份 Markdown，VitePress 构建和 Chrome 在 `/` 与 `/docs/` 的六项页面检查通过，复用 `6cc46be7d` 的 39 库 Rustdoc。守卫消费者回执 `target/tmp/lr06-contracts/frontend-current-examples-final.log`，站点回执 `target/tmp/lr06-contracts/frontend-guide-site.log`。正式平台组合按发布矩阵继续验收。 [正式环境条件](rel-v01-distribution.md#rel-v01-p0-12-approval)

## 2027-01-02 三语 Vite 资源示例 {#lr06-vite-guide-examples}

在 `054215bd6` 的 Windows x64 锁定构建上用 Rust 1.99.0 运行实际 Vite 服务和 Blade 引擎。逐段取出三语 Vite 正文的 15 个 Rust 和六个 Blade 片段并记录 SHA-256，15 项独立消费者全部通过。验证公开门面配置、默认入口、生产和热模式的 Blade 资源与 CSP nonce、按别名顺序生成 CSS 与按清单顺序预加载字体、空或未知别名、启停动态预取、类型化宏形参与返回值错误、Blade 宏的英文与中文输出及 HTML 转义。预取的浏览器调度、HTTP、Artisan 与独立 Worker 的生命周期沿用先前实测。 [Vite 服务与消费者](facade-alignment/README.md#vite清单资源标签与真实渲染接线2026-11-24仍-partial) · [浏览器预取消费者](facade-alignment/README.md#vite预取策略与真实浏览器调度2026-11-24仍-partial)

站点复用本轮 VitePress 制品，三语正文先与构建输入逐字节比对。Chrome 在 `/` 与 `/docs/` 的六项页面及冻结 Rustdoc 检查通过。守卫回执 `target/tmp/lr06-contracts/vite-current-examples-final.log` 和 `target/tmp/lr06-contracts/vite-guide-site.log`。共享 Facade 模拟与监听仍按专项账本跟踪。 [Facade 账本](facade-alignment/README.md)

## 2027-01-02 三语安装与部署命令 {#lr06-installation-deployment-examples}

对照冻结候选 `968058847`，三语安装与部署正文及 Compose 配置相同。逐段核对三语 57 段 Shell、PowerShell 及环境配置，并记录摘要。沿用对应候选的完整安装预检与原位重装、Windows 轻量制品三库安装、Linux Compose 迁移和 Worker 恢复，以及 SQLite、PostgreSQL 与 MySQL 的适用升级回滚。 [完整安装预检](00-03/init-full.md#rel-v01-968058847-windows-install-plan) · [实装与重装](00-03/init-full.md#rel-v01-8e97c-windows-install) · [Windows 三库](rel-v01-windows-hosting.md#rel-v01-968058847-windows-default-hosting) · [Linux Compose](08-04/docker.md#rel-v01-968058847-linux-default) · [升级与回滚](rel-v01-distribution.md#rel-v01-968058847-rollback)

验证冻结轻量 ZIP 和解包程序的 SHA-256 后，从独立工作目录用系统目录 `PATH` 启动 Windows 程序。隔离 SQLite 通过生成密钥、帮助、迁移、`schedule:list --json`、`reload` 与排除项、`optimize`、`optimize:clear --except=cache` 保留数据、独立 Worker、实际 HTTP 与 Ctrl+C 退出 0。当前三语 Compose 示例另用 `docker compose config --format json` 核对五个服务、指定镜像、数据库和 Redis 主机、三条端口映射及 PostgreSQL 18 的挂载。镜像启动及真实服务继续复用对应候选的通过回执。

三语正文与站点构建输入逐字节相符，Chrome 在 `/` 和 `/docs/` 下检查两个页面共 12 项通过，复用冻结 Rustdoc。守卫回执 `target/tmp/lr06-contracts/deployment-current-examples.log` 和 `target/tmp/lr06-contracts/deployment-guide-site.log`。原生 ARM64、独立无工具链主机、正式 TLS 与平台权限仍按发布矩阵验收。 [实机与分发条件](rel-v01-distribution.md#rel-v01-p0-12-approval)

## 2027-01-02 三语本地化示例 {#lr06-localization-guide-examples}

以 `8acdeaddb` 的隔离源码在 Windows x64 用 Rust 1.99.0 和锁定依赖验证三语本地化正文。逐段提取并记录 SHA-256，57 个 Rust 片段全部通过，三个 Blade 和九个 JSON 片段进入真实模板及翻译加载器测试，合计发现并执行 60 项。首轮三个语言的路由注册均未通过编译，原因是 `Route::get` 返回 `RegisteredRoute`。三语注册示例使用 `?` 传播注册失败，再返回 `Ok(())`。实际 HTTP 核对语言白名单、配置默认值、自定义查询与表单字段、私有 Cookie 持久化、外部回跳拒绝、应用回调与 Session 优先顺序。翻译服务另验已加载组的保留、文件扩展、字面 JSON、分组、区域回退、缺键、转义、复数及自定义语言目录。

数据库示例在 SQLite 执行建表、带文件覆盖的显式加载、`lang.loader` Provider、启动声明、刷新及查表失败保留快照。MySQL 与 PostgreSQL 沿用实际 HTTP、Artisan、迁移和独立 Worker 成功回执。独立 Windows ZIP 用正文环境设置复验英文和繁中文帮助、简中命令分组及 `lang:publish` 保留自定义文件。 [三库及实际制品](03-07/locale-bcp47-2026-11-22.md#未发布扩展的全新数据库复验) · [语言目录与发布](language-paths/README.md)

三语 VitePress 内容检查与 Chrome 双前缀六项通过，复用冻结的 39 库 Rustdoc。守卫回执 `target/tmp/lr06-contracts/` 下的 `localization-current-examples-second.log`、`localization-current-boundaries-second.log`、`localization-artisan.log` 和 `localization-guide-site.log`。母语审校与真实外部提供商仍由各专项跟踪。 [目标条件](rel-v01-distribution.md#rel-v01-p0-12-approval)

## 2027-01-02 三语升级与目录结构契约 {#lr06-upgrade-structure-contracts}

从 `bc69e6fbb` 接续。三语升级正文的 `node .agents/skills/upgrading-openrust/scripts/docs-path.mjs` 均从目标应用根定位随附框架及当前三语文档。两个独立 Cargo 夹具分别确认缺少指南和使用仓内预期路径以外的框架时退出 1。旧指南的标量段落在类型迁移时被截断，三语恢复当前 `Query::scalar::<T>()`、`QueryDecode`、无记录、SQL NULL 和多列错误的说明。Windows x64、Rust 1.99.0 通过实际 SQLite Query 及自定义类型解码，并核对原生 `Row` 读取。制品切版和数据库恢复继续复用冻结候选证据。 [SQLite 回滚](rel-v01-distribution.md#rel-v01-968058847-windows-sqlite-rollback) · [PostgreSQL 回滚](rel-v01-distribution.md#rel-v01-968058847-linux-postgres-rollback) · [完整镜像回滚](rel-v01-distribution.md#rel-v01-968058847-rollback)

目录结构指南明确 `with_schedule` 在启动阶段读取最终配置，由调度器执行任务。消费者区分应用构建、成功 boot、`schedule:list --json` 与 `schedule:run`，确认启动及列出命令均不执行任务，执行命令触发一次。构建器回归同时核对瞬态、单例和请求作用域绑定，启动钩子的顺序及失败停止。实际 TCP 的失败诊断和业务定制保留复用现有证据。 [启动诊断](00-02/lr-01-macos-skeleton.md#startup-hook-panic-diagnostics) · [Windows 完整安装](00-03/init-full.md#rel-v01-8e97c-windows-install)

三语 VitePress 内容和 Chrome 双前缀的两个页面共 12 项通过，继续采用冻结 Rustdoc。首轮站点构建触及 32 GB 停线，守卫退出 75 并持锁回收 34,255,978,496 字节，释放后可用 73.38 GB。首轮保留为停线回执，验收采用恢复后的复跑结果。回执在 `target/tmp/lr06-contracts/` 下的 `upgrade-current-examples-verified.log`、`upgrade-structure-contracts-final.log`、`upgrade-structure-guide-site.log` 和 `upgrade-structure-guide-site-final.log`。

## 2027-01-02 三语 Redis 与 Artisan 测试示例 {#lr06-redis-and-console-testing-examples}

逐字核对三语 `database/redis.md` 的 15 个 Rust 片段与三个集群 JSON 片段。Windows x64／Rust 1.99.0 以含 `125eb655c` 的已验框架源码启用 `redis` 构建，Docker 中的 Redis 8.12.0 启动一个单机和三个主节点，覆盖全部 16384 个槽。五项实际消费者验证运行时具名连接及旧句柄、逻辑库隔离、原始命令与原子事务、同槽键、带前缀的门面读写、三种 TTL 返回及独占订阅。容器内额外核对原始计数和具名库写入，结束回收容器与私有网络。三语指南明确门面 `key` 和类型化连接订阅的不同调用入口。 [固定上游 Redis](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/redis.md) · [断连及脚本原回归](02-04/README.md#redis-native-consumer-recovery) · [集群重定向与恢复](06-04/lr-04-cache-native.md#2026-12-18-redis-连接与集群)

三语 `testing/console-tests.md` 的六个 Rust 片段通过实际 Artisan 内核。验证帮助、缺失命令、交互脚本、显式默认值与返回码、quiet 帮助、参数错误诊断和冲突选项。直接运行八项，零失败及忽略。原 WSL2 Artisan 参数、终端问答和信号现场复用专项证据。 [原生参数与问答](00-02/lr-01-macos-skeleton.md#测试-prelude-的-artisan-调用)

守卫 `lr03-connection-lifecycle` 日志位于 `target/tmp/lr03-connection-lifecycle/{redis-guide-cargo,redis-guide-first,testing-console-guide-third}.log`。三语站点与冻结 Rustdoc 在 `/`、`/docs/` 六项 Chrome 检查通过，日志 `target/tmp/lr06-contracts/redis-console-site.log`。已对照三语 HTTP 客户端全部 27 个正文摘要，复用原实测。 [HTTP 客户端正文](#lr06-http-client-examples) · [跨主机 Redis 与正式部署条件](rel-v01-distribution.md#rel-v01-p0-12-approval)

## 2027-01-02 三语测试入门与原生并行入口 {#lr06-testing-getting-started-examples}

以 `6f919147d` 的三语 `testing/getting-started.md` 为起点，核对每语六段 Rust 和十一条命令的正文一致性。Windows x64／Rust 1.99.0 复用同一构建产出的应用与框架库。Rust 消费者发现并运行九项，包含实测启动钩子收到调用方解析的令牌、所有测试宏示例、应用工厂、HTTP `/up` 和 Faker 回放。

实际 Artisan 启动 Cargo 子进程并转交参数。普通模式透传测试环境，原生并行模式验证列举不运行、精确匹配、两个独立子令牌、失败返回 1 和未知选项拒绝。执行正文各并行选项，三库复用、重建、删除及禁用的实际语义复用 [ParallelTesting 专项](facade-alignment/upstream-entries.json)。两条 `make:test` 实际生成源文件，复验重名拒绝及强制覆盖。把生成源按正文声明为独立 feature／unit 模块，由实际 Cargo 列举，再跑正文三个 Cargo 命令。工作区命令针对隔离消费者工作区执行。

构建守卫 `lr03-connection-lifecycle`，日志 `target/tmp/lr03-connection-lifecycle/testing-getting-started-final.log`。三语站点与 Rustdoc 在 `/`、`/docs/` 六项 Chrome 检查通过，日志 `target/tmp/lr06-contracts/testing-guide-site.log`。原生 Linux、数据库测试策略的自动装配及取消时的异步清理继续跟踪。

## 2027-01-02 三语 Eloquent 工厂完整复验 {#lr06-eloquent-factories-guide-examples}

以 `a49537e42` 加本批文档为输入，逐字核对三语 `eloquent/factories.md` 的 154 段 Rust 示例，每语正文代码一致。Windows x64／Rust 1.99.0 复用已验框架库，SQLite 3.54.1、MySQL 8.4.13 与 PostgreSQL 18.7 各跑 17 项实际消费者，合计 462 个原样片段、51 项通过，零失败及忽略。

覆盖批量状态、预览、回调持久化、关联父对象复用、具名和类型化多态、类型化中间表、JSON 和空值、区域提供器及种子重放。三库实际 `db:seed --class=GuideFactory --database=review --no-interaction` 核对生成记录、软删除和具名关系。三处类型化批量 `create()` 的返回签名改为 `Vec`。初测在未登记多态别名时 Artisan 回报 `unknown morph type`，补明具名 `MorphTo` 所依赖的应用 `MorphMap` 后三库通过。文件复制与其他工厂消费者沿用 [首批证据](#lr06-eloquent-factory-definitions-and-formatters) 和 [工厂专项](05-04/README.md)。

实际运行使用构建守卫 `lr03-connection-lifecycle` 与 Rust 测试宿主，日志 `target/tmp/lr03-connection-lifecycle/factory-guide-complete-fourth.log`。三语站点和冻结 Rustdoc 在 Chrome 的 `/`、`/docs/` 两个前缀，核对工厂返回类型、具名多态和关系示例，日志 `target/tmp/lr06-contracts/factory-full-site.log`。

## 2027-01-02 三语 Eloquent 工厂定义、种子和区域格式化 {#lr06-eloquent-factory-definitions-and-formatters}

三语 `eloquent/factories.md` 第 1 至 46 段共 138 个 Rust 片段。Windows x64／Rust 1.99.0 在 SQLite 3.54.1、MySQL 8.4.13 与 PostgreSQL 18.7 各通过九项，共 27 项，零失败、零忽略。通过实际持久化核对类型化工厂、数组创建共用父模型、显式值覆盖、回收现有所有者、`FactoryDefinition` 快捷入口和生成属性。另核对种子重放、应用时区、格式扩展、日期范围、集合、尼泊尔 URL、乌克兰公司标签、地区电话与条码校验、本机文件复制及失败路径、占位图片地址、合成测试数据及浏览器标识。`make:factory` 与播种命令沿用既有实际入口证据。 [工厂专项](05-04/README.md) · [播种示例](#lr06-seeding-guide-examples)

三语页面 Chrome `/`、`/docs/` 检查均通过，沿用 `6cc46be7d` Rustdoc。消费者回执 `target/tmp/lr03-connection-lifecycle/factory-guide-files-first.log`，站点回执 `target/tmp/lr06-contracts/factory-formatters-site.log`。

## 2027-01-02 三语 Eloquent 关系完整复验 {#lr06-eloquent-relationships-guide-examples}

三语 `eloquent/relationships.md` 各 108 个 Rust 片段，共 324 个。Windows x64／Rust 1.99.0 使用守卫停线后重建并核对摘要的框架库，在 SQLite 3.54.1、MySQL 8.4.13 和 PostgreSQL 18.7 各运行 27 项，共 81 项通过，零失败、零忽略。补验第 53 至 108 段的关系链自动加载、禁止隐式加载、普通与多态中间表、类型化键和游标页、关系创建与恢复、缺失键、批处理及触碰时间戳。事务回归核对关联写入失败回滚和未知别名拒绝，分别用 SQLite、MySQL 和 PostgreSQL 的隔离库运行。

三语内容检查、VitePress 和 Chrome `/`、`/docs/` 六项通过，沿用 `6cc46be7d` Rustdoc。消费者及站点回执 `target/tmp/lr03-connection-lifecycle/relation-guide-full-fourth.log`、`target/tmp/lr06-contracts/relation-factory-full-site.log`。 [绑定查询](#lr06-eloquent-relationships-bound-eager) · [嵌套投影](#lr06-eloquent-relationships-nested-projections)

## 2027-01-02 三语 Eloquent 嵌套预加载与列投影 {#lr06-eloquent-relationships-nested-projections}

三语 `eloquent/relationships.md` 第 42 至 52 段共 33 个 Rust 片段在 Windows x64／Rust 1.99.0 核对。SQLite 3.54.1、MySQL 8.4.13 和 PostgreSQL 18.7 各新增两项实际消费者，整段合计每库 15 项，共 45 项通过，零失败、零忽略。核对类型化聚合、默认预加载、已加载数据补齐、限定列查询、显式筛选和模型集合自动加载。

路径 `posts.comments` 以 `post_id` 匹配父记录。原示例投影 `subject_id` 时，实际存在的相关行未能回填。改为选出 `post_id` 后，三库均验证筛选命中的评论和空集合分支。三语内容、VitePress 及 Chrome `/`、`/docs/` 六项通过。消费者和站点回执为 `target/tmp/lr03-connection-lifecycle/relation-guide-nested-third.log`、`target/tmp/lr06-contracts/relation-guide-nested-site.log`。 [绑定查询与预加载](#lr06-eloquent-relationships-bound-eager)

## 2027-01-02 三语 Eloquent 绑定查询与预加载 {#lr06-eloquent-relationships-bound-eager}

从三语 `eloquent/relationships.md` 核对第 25 至 41 段共 51 个 Rust 片段。Windows x64／Rust 1.99.0 在 SQLite 3.54.1、MySQL 8.4.13 和 PostgreSQL 18.7 各新增五项消费者，连同前批每库 13 项，共 39 项通过，零失败、零忽略。核对默认计数和显式投影、多态目标的软删除、分组加载和缓存写回、方法注册与嵌套预加载合并、绑定父键筛选和更新、空与多行拒绝、限定中间表、嵌套存在性及每组限额。修正声明式穿透示例，`get()` 返回 `Vec<Deployment>`，沿用本来的查询调用。

三语内容检查、VitePress 和 Chrome `/`、`/docs/` 六项通过，沿用 `6cc46be7d` Rustdoc。消费者及站点日志分别为 `target/tmp/lr03-connection-lifecycle/relation-guide-bound-second.log` 和 `target/tmp/lr06-contracts/relation-guide-bound-final-site.log`。 [多态与筛选](#lr06-eloquent-relationships-morph-filters)

## 2027-01-02 三语 Eloquent 多态关系、路径和聚合 {#lr06-eloquent-relationships-morph-filters}

Windows x64／Rust 1.99.0 从 `eloquent/relationships.md` 核对第 11 至 24 段共 42 个三语 Rust 片段。SQLite 3.54.1、MySQL 8.4.13 与 PostgreSQL 18.7 各新增五项消费者，连同前十段每库八项通过，零失败、零忽略。实测类型化多态的创建、重新关联、工厂、未知别名拒绝，动态关系的继承和存在查询，关联列及具名路径筛选、通配别名、记录身份、加载及延迟聚合。在实际联结结果中确认匹配与空值。SQLite 读取整数求和，MySQL 与 PostgreSQL 返回精确十进制文本；延迟聚合保留无关的待保存字段。

Chrome 在 `/` 与 `/docs/` 核对三语正文六项，沿用 `6cc46be7d` Rustdoc。消费者回执 `target/tmp/lr03-connection-lifecycle/relation-guide-filter-third.log`，站点回执 `target/tmp/lr06-contracts/relation-guide-queries-site.log`。 [关系声明与穿透读取](#lr06-eloquent-relationships-intro-examples)

## 2027-01-02 三语 Eloquent 关系声明与穿透读取 {#lr06-eloquent-relationships-intro-examples}

Windows x64／Rust 1.99.0 从三语 `eloquent/relationships.md` 核对第 1 至 10 段共 30 个 Rust 片段，SQLite 3.54.1、MySQL 8.4.13 和 PostgreSQL 18.7 各通过三项，共九项，零失败、零忽略。核对自动水合反向父模型、关系默认过滤与创建值、父键改写和身份比较、无父记录时的未保存默认模型、多态别名拒绝、相同分值按键择一及穿透关系的组合和空结果。

Chrome 在 `/` 与 `/docs/` 核对三语正文六项，沿用 `6cc46be7d` Rustdoc。消费者回执 `target/tmp/lr03-connection-lifecycle/relation-guide-intro-third.log`，站点回执 `target/tmp/lr06-contracts/relation-guide-intro-site.log`。 [关系专项](05-02/README.md)

## 2027-01-02 三语 Eloquent 入门完整复验 {#lr06-eloquent-getting-started-guide-examples}

三语 `eloquent/getting-started.md` 各核对 48 个 Rust 片段，共 144 个。Windows x64／Rust 1.99.0 以隔离 SQLite 3.54.1、MySQL 8.4.13 和 PostgreSQL 18.7 各执行 18 项，共 54 项通过，零失败、零忽略。除已验收的读取与实例写入，补齐关联创建及失败回滚、Pivot 默认值和定制值、批量 upsert、JSON 更新、联结筛选、计数器、删除取消、复制、主键条件、事件映射和事务观察者。`Updated<M>` 通过正文的注册函数进入数据库队列，实际 Worker 重新读取模型并投递，核对同步快照、队列列名及消费后的任务表。

联结更新示例现复用上文声明式 `Document` 对应的 `documents` 表，直接使用声明式查询及列对列条件。模型作用域示例补入 `Model` trait，独立消费者可调用手写模型方法。三语内容检查、VitePress 和 Chrome `/`、`/docs/` 六项通过，沿用 `6cc46be7d` Rustdoc。三库回执 `target/tmp/lr03-connection-lifecycle/model-getting-started-guide-events-fifth.log`，站点回执 `target/tmp/lr06-contracts/model-started-final-site.log`。 [模型声明与读取](#lr06-eloquent-getting-started-reads) · [实例写入与钩子](#lr06-eloquent-getting-started-model-writes)

## 2027-01-02 三语 Eloquent 入门的实例写入与钩子 {#lr06-eloquent-getting-started-model-writes}

Windows x64／Rust 1.99.0 从 `eloquent/getting-started.md` 执行第 20 至 25、27、28 段的三语 24 个 Rust 片段。SQLite 3.54.1、MySQL 8.4.13 与 PostgreSQL 18.7 新增各四项消费者，连同读取组每库 11 项全部通过，零失败、零忽略。核对数据库默认值、创建和更新的返回分支、三语工厂输入与钩子拒绝、字段算术与清空、批量写入、模型更新保留此前的脏字段及额外保存。回执 `target/tmp/lr03-connection-lifecycle/model-getting-started-guide-write-second.log`。 [模型声明与读取](#lr06-eloquent-getting-started-reads)

## 2027-01-02 三语 Eloquent 入门的模型声明与读取 {#lr06-eloquent-getting-started-reads}

Windows x64／Rust 1.99.0 从三语 `eloquent/getting-started.md` 核对第 1 至 19 段共 57 个 Rust 片段，字段名称示例分别执行三语数据。SQLite 3.54.1、MySQL 8.4.13 与 PostgreSQL 18.7 各通过七项，零失败、零忽略。具名连接在独立的表前缀读取不同数据，核对连接选择、缺失主键、软删除、UUIDv7 与数据库生成列、可重用查询、分组与联集、JSON 路径和空值。验证 `fresh` 脱离原实例、`refresh` 的缺失错误、锁定回读、关系汇总、跨连接事务拒绝及空游标。

`make:model`、`model:show` 和 `model:fields` 沿用已通过的 Artisan 证据。Chrome 在 `/` 与 `/docs/` 检查三语页面共六项，沿用 `6cc46be7d` Rustdoc。消费者日志 `target/tmp/lr03-connection-lifecycle/model-getting-started-guide-retrieval-third.log`，站点日志 `target/tmp/lr06-contracts/model-started-guide-site.log`。模型写入及事件示例继续按本账本跟踪。 [模型生成](05-01/README.md#验收) · [模型概要](00-03/README.md) · [字段生成](model-fields/README.md)

## 2027-01-02 三语 Eloquent 属性转换示例 {#lr06-eloquent-attribute-casts-guide-examples}

Windows x64／Rust 1.99.0 从三语 `eloquent/mutators.md` 各提取 22 个 Rust 片段，按内容核对 66 个片段。隔离 SQLite 3.54.1、MySQL 8.4.13 与 PostgreSQL 18.7 各通过七项，共 21 项实际消费者，零失败、零忽略。核对访问器、时间和小数、枚举、仅入站转换、多列值对象、加密 JSON、自定义编解码、集合与工厂、二进制 UUID、向量文本、字符串对象和类型化凭据。认证字段使用临时测试值，验证正常写入、异步更新和不合法输入拒绝。

三语内容、VitePress 和 Chrome 的 `/`、`/docs/` 共六项通过，沿用 `6cc46be7d` Rustdoc。消费者日志 `target/tmp/lr03-connection-lifecycle/{model-cast-guide-third,model-cast-advanced-final}.log`，站点日志 `target/tmp/lr06-contracts/cast-guide-site.log`。 [属性与转换专项](05-03/README.md)

## 2027-01-02 三语 Eloquent 集合示例 {#lr06-eloquent-collection-guide-examples}

Windows x64／Rust 1.99.0 从三语 `eloquent/collections.md` 提取并核对全部 42 个 Rust 片段。SQLite 3.54.1、MySQL 8.4.13 与 PostgreSQL 18.7 各通过四项消费者，共十二项，零失败、零忽略。验证主键顺序及缺失拒绝、原始字节字典访问、重新查询、嵌套关系刷新、聚合、集合键与保留位置、合并和补空填充、队列标识及混用连接拒绝。 [延迟聚合修复](05-02/README.md#rel-v01-deferred-aggregate-attributes)

三语正文明确聚合属性写回现有模型，保留其他已加载属性。VitePress 构建、三语内容检查和 Chrome 的 `/`、`/docs/` 六项通过，站点复用 `6cc46be7d` Rustdoc。消费者日志 `target/tmp/lr03-connection-lifecycle/model-collection-guide-final.log`，站点日志 `target/tmp/lr06-contracts/collection-guide-site.log`。

## 2027-01-02 三语 API Resource 与 JSON:API 示例 {#lr06-eloquent-resource-response-examples}

Windows x64／Rust 1.99.0 从三语 `eloquent/resources.md` 提取并核对全部 39 个 Rust 片段。SQLite 与 MySQL 8.4.13 的回环 HTTP 实测条件字段、JSON 选项、模型资源和集合推断、分页参数保留、自定义键、隐藏字段及已加载 Pivot。JSON:API 使用实际模型与映射数据源，核对 ID、延迟属性、单条与集合关系、嵌套路径映射和类型化模型变更。独立应用验证普通 Web 包装及 JSON:API 1.1 的容器配置。三项测试通过，零失败、零忽略。日志 `target/tmp/lr03-connection-lifecycle/resource-guide-complete.log`。Artisan 生成与模板发布沿用既有实测。 [资源专项](05-07/README.md)

## 2027-01-01 三语查询构建器的检索、写入和锁 {#lr06-query-builder-write-examples}

Windows x64／Rust 1.99.0 补验 `database/queries.md` 第 21 至 47 段，三语 81 个 Rust 片段逐项一致。MySQL 跨模式查询、全文、向量和本机 HTTP 嵌入共九项通过，SQLite、MySQL 与 PostgreSQL 的写入和调试共 27 项通过，SQL Server 经证书校验的 IPv6 连接通过三项。合计新增 39 项消费者，整章 141 个三语片段、85 项消费者均有证据。

- MySQL 跨模式子查询实测使用外层连接读取另一模式。MySQL、PostgreSQL 与 MariaDB 核对全文排序及无命中，SQLite 验证明确拒绝。pgvector 与 MariaDB 执行原生向量写入、排序、模型嵌套条件及维度错误。回环嵌入服务实际验证请求字段、应用缓存和服务拒绝，供应商账户沿用独立验收范围。
- 实测 JSON 键及重叠的方言边界、按值排序、分组限额、冲突返回、事务 upsert、关联写入、有限更新、清表并重置编号、并发跳过已锁行、回调、绑定重排及原生读取。SQL Server 在真实目录和数据上核对 JSON 查询与不支持的局部更新、有限更新、清表以及 `READPAST`。
- 基线 `where_in_sub` 和 `UpdateValue::Subquery` 的示例传入不可变借用，PostgreSQL `update_from` 示例调用了旧的 `join` 参数形式，实际编译失败。三语正文分别改用 `&mut` 和 `col(...).eq(...)`，并用真实数据库验证匹配和未匹配行。三语内容、VitePress、Chrome 在 `/` 与 `/docs/` 的六项检查均通过，沿用 `6cc46be7d` 的 Rustdoc。

消费者回执为 `target/tmp/lr03-connection-lifecycle/{query-guide-search-final,query-guide-writes-third,query-guide-sqlserver-final}.log`，站点回执为 `target/tmp/lr06-contracts/query-guide-site.log`。 [读取与条件示例](#lr06-query-builder-read-examples)

## 2027-01-01 三语查询构建器的读取与条件示例 {#lr06-query-builder-read-examples}

Windows x64／Rust 1.99.0 从三语 `database/queries.md` 提取第 1 至 20 段，逐项核对 60 个 Rust 片段。SQLite 3.54.1、MySQL 8.4.13 与 PostgreSQL 18.7 的独立消费者合计 46 项通过，零失败、零忽略。读取组依次为 7、10、8 项，条件组各七项。测试复用已构建的 `redis` 框架制品和隔离数据库。

- 核对借用读取、可空别名值、空游标和首行、降序分块的 `200/200/1` 批次及删表后的流错误。执行真实聚合、混合投影、子查询、强制索引、MySQL 联结和 MySQL／PostgreSQL 的 LATERAL 联结，核对行、参数、顺序及空关联。
- 核对布尔嵌套条件、文本匹配中的字面 `%`、应用作用域的 UTC 时钟、标量子查询、值区间和空成员列表。在匹配与拒绝的实际行上验证组合存在条件。回执 `target/tmp/lr03-connection-lifecycle/{query-guide-core-second,query-guide-predicates-final}.log`。 [查询构建器专项](02-04/README.md#native-sql-preview) · [其余三语示例](#lr06-query-builder-write-examples)

## 2027-01-01 三语迁移 Schema 与列示例 {#lr06-migration-schema-guide-examples}

三语迁移指南第 8 至 32 段共 75 个 Rust 片段逐项核对。Windows x64／Rust 1.99.0 的独立消费者通过 49 项，其中基本列与会话 31 项，空间列、修饰符和复合主键一组 15 项，PostgreSQL／pgvector 与 MariaDB 的向量扩展和 1536 维读写索引三项。各方言运行适用片段，零失败、零忽略。

- SQLite、MySQL 8.4.13 与 PostgreSQL 18.7 验证临时表会话、ULID 外键、Blueprint 回调及连接前缀。SQLite 的导入键实际为不带长度的 `varchar`，MySQL 和 PostgreSQL 的声明包含宽度。三库均写入 32 字符标识符，并拒绝缺少父记录的外键。
- MySQL 与 PostgreSQL 实际读回本地化表、列注释。MySQL 复验排序规则、空间类型与 SRID 拒绝、不可见列、JSON 默认值、在线加列及自动编号。SQLite、MySQL 和 PostgreSQL 核对新增、修改及删除的列和元数据。PostgreSQL 的 GIN 搜索向量能读取已生成内容，pgvector 与 MariaDB 分别验证实际列、索引和类型化绑定。
- SQLite、MySQL 与 PostgreSQL 复跑正文临时表的创建、写入、读取和关闭。PostgreSQL 修正了误用 MySQL 设置及临时模式处理，实际永久表保护和目录查询见专项。三语正文、VitePress 及 Chrome 双前缀通过，日志为 `target/tmp/lr06-contracts/migration-guide-site.log`。 [会话修复与回归](02-05/README.md#rel-v01-postgres-temporary-schema)

消费者日志为 `target/tmp/lr03-connection-lifecycle/{migration-schema-guide-confirmed,migration-schema-later,migration-vector-guide}.log`。

第 33 至 45 段补验三语 39 个 Rust 片段。SQLite 八项、MySQL 十一项、PostgreSQL 七项，共 26 项通过。涵盖数据库创建与重复拒绝、计入指定连接的表与视图清理、目录、无效限定名拒绝、列改名与类型修改、主键替换和按列删除索引。清理操作只在独占数据库中运行。三语正文片段逐项相同，日志为 `target/tmp/lr03-connection-lifecycle/migration-schema-catalog.log`。

第 46 至 65 段补验三语 60 个 Rust 片段。SQLite 七项、MySQL 七项、PostgreSQL 十一项、PostgreSQL／pgvector 在线索引一项、SQL Server 五项，共 31 项通过。三库核对表达式索引、具名和默认外键、迁移事件收到 `Up` 和实际迁移名。MySQL 核对在线索引及即时删列，SQLite 核对启停外键限制与约束恢复。PostgreSQL 核对类型转换、标识列、JSON 生成列、BRIN 改名和可延迟约束在提交期拒绝重复值。SQL Server 16.0.4335.5 经证书校验的 IPv6 连接执行列与索引重命名、计算列持久化、主外键删除及在线索引，并通过目录及数据读回验证结果。

第 46 至 65 段沿用共享的 `redis` 测试制品。锁文件和框架源码与临时表候选一致，Schema 会话修复的两个源码文件由独立候选验证。通过回执见 `target/tmp/lr03-connection-lifecycle/{migration-schema-columns-redis,migration-schema-columns-pg,migration-vector-sqlserver-final,migration-sqlserver-and-providers}.log`。跨批合计整章 195 个三语 Rust 片段及 116 项实际消费者，重复运行的向量扩展用例只计一次。 [迁移注册与 Artisan](#lr06-migration-registration-and-execution)

## 2027-01-01 三语迁移注册、快照和运行契约 {#lr06-migration-registration-and-execution}

从三语迁移指南提取并核对迁移注册至建表一节的 21 个 Rust 片段。Windows x64／Rust 1.99.0 使用同一候选框架，SQLite 3.54.1 五项、MySQL 8.4.13 两项、PostgreSQL 18.7 三项，共十项通过，零失败、零忽略。日志为 `target/tmp/lr03-connection-lifecycle/migration-guide.log`。

- 实际 Artisan 验证宏发现迁移、`--pretend` 不应用业务表、`migrate:status --pending=17` 在迁移前后分别返回 17 和 0，以及前向迁移拒绝回滚并保留账本。三库均核对目录示例的表、列、索引与外键。
- SQLite 验证编译快照优先于磁盘默认快照，排除指定迁移后账本保持空，清除排除后可再次迁移。模拟 production 的独立应用拒绝五条破坏性命令，全部退出 1 且未创建 SQLite 文件。
- PostgreSQL 非事务迁移创建并检查真实并发索引，重复调用成功。生成器、服务端快照、Redis 互斥及建库权限复用各自的实际命令证据。列定义与其他 Schema 示例继续分项核对。 [迁移实测](02-06/README.md#验收)

## 2027-01-01 三语扩展资源示例 {#lr06-compiled-package-assets}

Windows x64／Rust 1.99.0 从三语 Package Development 正文直接编译并执行全部三个 Rust 片段。用临时包目录运行 `embed!("resources/assets")` 和 `Routing::assets`，实际 HTTP 内核验证 GET 响应字节、HEAD 空正文与 ETag、显式路由优先、缺文件 404，以及应用 `public/vendor` 覆盖。三项通过，零失败、零忽略。日志 `target/tmp/lr03-connection-lifecycle/package-guide.log`。官方扩展的发现、安装、停用与发布资源复用实际 Artisan 验收。 [扩展生命周期证据](testing-rust.md#testing-rust-batch-95)

## 2027-01-01 三语模型序列化与门面示例 {#lr06-model-serialization-and-facades}

Windows x64／Rust 1.99.0 使用包含 `957fc3234` 数据库修复的同一测试库。模型序列化三语的十二个 Rust 片段按摘要逐项核对，四个不同片段均通过实际消费者。门面三语共九个 Rust 示例直接运行通过。两个套件均为零失败、零忽略。

- 模型路由示例显式约束 `Model::Key = i64`，登记两条路由后返回 `Ok(())`。原片段分别因泛型主键与整数不匹配、末条登记返回 `RegisteredRoute` 而编译失败。SQLite 与实际 HTTP 内核核对无记录 404、空集合 200、创建 201、现有记录 200，以及集合和单记录 JSON 的隐藏字段。其他片段验证附加访问器、条件可见、批量隐藏和清除附加字段。
- 自定义 `Facade` 的具名服务在两个 HTTP 应用间相互隔离，应用外调用返回 `FacadeNotSet`。解析回调通过实际配置服务执行，内层应用退出后恢复外层配置。重复 `App::make` 保留同一单例。原有异步缓存、回调的失败与取消、假对象边界沿用门面专项。 [门面专项](facade-alignment/README.md)

运行日志位于 `target/tmp/lr03-connection-lifecycle/{serialization-guide-baseline,serialization-guide,facade-guide}.log`。三语 VitePress 构建和内容检查通过，Chrome 在 `/` 与 `/docs/` 共六项通过。日志 `target/tmp/lr06-contracts/model-facade-site.log`。

## 2027-01-01 三语数据库入门示例 {#lr06-database-guide-examples}

三语数据库入门共 72 个 Rust 片段，按正文提取并逐项核对摘要。24 个不同片段加一组实际 Artisan 命令，经 Windows x64、Rust 1.99.0 在 SQLite 3.54.1、隔离 MySQL 8.4.13、PostgreSQL 18.7 分别通过 19、16、18 项，共 53 项，零失败、零忽略。每库运行本方言适用的片段。源码使用包含 `957fc3234` 的框架库。

- 独立 SQLite 示例原先只有空配置仓库，实际连接失败。三语正文改用显式的内存数据库配置，实测建表、绑定写及绑定查询。补验具名绑定、作用域与执行时连接、配置转值、断开再连、预演无持久写入、查询回调和日志。
- MySQL 的预备存储过程返回两个结果集及最后一个空状态集，两个布尔参数分别读回。PostgreSQL 指南的事务游标明确用 `cursor_rows()` 读取原始行，解决原示例无法推断类型的问题。实测在一个事务内跨 1000 行批次复制，后续遇到唯一键冲突时撤销此前的复制，仅保留既有行。
- 绑定与读取覆盖文本、UUID、ULID、JSON 别名、枚举、可空列、声明式模型和 PostgreSQL 数组。测试连接接口与事务提交、回滚回调。Artisan 按三语正文执行 `db:show`、具名 `db:table`、带模式名的 JSON 输出，验证未知连接与缺表均退出 1。MySQL 5.7 派生镜像构建与 TLS 沿用原有制品证据。 [旧驱动验收](08-04/README.md#oracle-linux-7-的-mysql-5744-ecdhe)

三语正文、VitePress 和 Chrome 双前缀检查通过。日志 `target/tmp/lr03-connection-lifecycle/{database-guide-baseline,database-guide-empty-config,database-guide}.log` 和 `target/tmp/lr06-contracts/database-guide-site.log`。

## 2027-01-01 三语数据库连接生命周期 {#lr06-database-connection-lifecycle}

三语数据库入门指南的连接管理一节说明，同名连接配置跨驱动替换后，活动事务内构造的查询仍以原连接的方言与绑定选项运行。隔离 SQLite、MySQL 和 PostgreSQL 通过十二项消费者验证，覆盖 `DatabaseManager::configuration`、运行时替换与移除、读写角色、按需连接及管理器关闭。真实 Artisan 迁移读取具名连接设置。 [查询与 Artisan 证据](02-04/README.md#rel-v01-cross-driver-connection-replacement)

三语 VitePress 构建与内容检查通过，Chrome 在 `/` 和 `/docs/` 共六项通过，核对连接管理及同批播种章节的更新内容。使用既有 `6cc46be7d` Rustdoc，日志为 `target/tmp/lr06-contracts/database-lifecycle-site.log`。

## 2027-01-01 三语数据库播种示例 {#lr06-seeding-guide-examples}

Windows x64／Rust 1.99.0 从三语正文提取全部 18 个 Rust 片段，逐项核对摘要。三语代码相同，同一份 Rust 消费者分别在 SQLite 3.54.1、独占 MySQL 8.4.13 和 PostgreSQL 18.7 运行，每库三项，共九项通过。日志为 `target/tmp/lr06-contracts/seeding-guide-second.log`，零失败、零忽略。生成、默认及具名 Artisan 命令沿用既有实际消费者证据。 [播种命令与生成验收](02-07/README.md#验收)

实际 `db:seed --database=reporting` 核对类式播种的参数、重复执行和未知类拒绝，及编译期发现选择的默认函数、重复写入回滚和连接恢复。工厂通过所在连接写入三个序列值，静默播种期间创建事件为零，随后普通工厂写入恢复事件。默认库均未出现播种表。

## 2027-01-01 三语控制器章节 {#lr06-controller-guide-examples}

Windows x64、Rust 1.99.0 从三语控制器章节提取并运行四个 Rust 示例，三语共十二项通过。基础控制器按当前 `Route::post` 签名处理 `RegisteredRoute` 并返回 `Ok(())`，Web 请求验证容器分发和嵌套输入。单动作控制器验证 POST 202、GET 405；浅层嵌套核对集合、成员及旧嵌套成员 404；SQLite 作用域注册核对所属记录、跨父级和缺父级。基线三语均因错误的返回类型编译失败，修正后零失败、零忽略。

三语共 48 个其他 Rust 示例和九条 Artisan 命令按原片段摘要核对，复用已有控制器教程及 LR-02 的运行证据。全章 60 个 Rust 示例均有消费者记录。批量登记、软删除与缺失回跳、注册期错误、依赖缺失、中间件属性和执行顺序沿用专项。固定 Laravel Rust 的普通处理器和模块资源入口按 LR-02 实测，控制器类型与 Artisan 生成器按本项目契约核对。 [控制器专项](controllers-tutorial/README.md) · [路由与中间件验收](00-02/lr-02-routing.md) · [固定处理器章节](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/handlers.md)

三语 VitePress 构建和内容检查通过，Chrome 在 `/` 与 `/docs/` 通过六项检查，覆盖基础控制器、处理器资源、嵌套范围和动作注入锚点。API 继续使用已验的 `6cc46be7d` Rustdoc。日志位于 `target/tmp/lr06-contracts/`，分别为 `controllers-baseline.log`、`controllers-consumers-second.log`、`controllers-evidence-sha.log` 和 `controllers-docs-site.log`。

## 2027-01-01 三语 URL 生成示例 {#lr06-url-guide-examples}

Windows x64、Rust 1.99.0 从三语 URL 章节提取剩余每语八个 Rust 示例和一个 Blade 示例。27 项通过，零失败、零忽略。复用已通过的路径编码、资产回退和具名 `Uri` 九项，三语全部 33 个 Rust 示例及三个 Blade 示例均有实际证据。正文位置、Rust 例子的摘要和结果见 `target/tmp/lr06-contracts/url-guide-consumers-final.log`。 [此前九项](#lr06-container-and-entry-examples)

HTTP 消费者回访按名模型 slug、处理器可选参数、域名路由、签名和临时链接，验证缺少模型字段、无签名和修改受签数据时的结果。请求内的语言默认值未泄漏到应用作用域。动作地址实际访问返回 204，验签谓词仅忽略已声明的查询项，错误渲染返回 403。绑定消费者验证显式优先级之后仍先执行 URL 默认值中间件。Blade 使用与 Rust 相同的嵌入资产版本 URL，实际请求返回 CSS。 [路由及签名专项](00-02/lr-02-routing.md#rel-v01-handler-links) · [固定 URL 章节](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/urls.md)

## 2027-01-01 三语验证规则目录 {#lr06-validation-rule-catalog}

Windows x64、Rust 1.99.0。逐语从 `the-basics/validation.md` 提取尚未验收的 65 个 Rust 代码块，在真实 HTTP 内核、隔离 SQLite 和公开验证入口运行 195 项，零失败、零忽略。复用此前每语 17 项的证据，本章每语 82 个 Rust 代码块均已有消费者记录，三语共 246 项。相同代码在三语分别提取，日志记录各自正文位置和摘要。支持平台和驱动组合沿用专项账本。

| 批次 | 本轮通过 | 本机消费者 |
| --- | ---: | --- |
| 类型、文本、数值、时间、标识符、存在和条件 | 72 | 构造值、`Valid`、原请求保留、三态字段、变换、严格未知键、密码与原生邮箱 |
| 程序化和自定义规则 | 51 | Fluent builder、规则工厂、数组位置、复合规则、请求感知、扩展、错误消息、邮箱及密码模式 |
| 数据库规则与表单入口 | 39 | 模型列命名连接、表规则、模型写入、拒绝后零新增行、路由模型隔离、当前用户排除、授权和表单注册 |
| 上传、编码、错误与回跳 | 33 | MIME 与图片尺寸、multipart 别名、文件数据、Base64、UTF-7、错误翻译、敏感旧输入、错误袋和命名路由 |

设备示例发现类型化 ULID 在归一化后漏验溢出，已修复并回归。表单请求注册示例改为处理返回的 `RegisteredRoute`，并验证注册后的 HTTP 入口。可复跑日志在 `target/tmp/lr06-contracts/`，依次为 `validation-catalog-assembled.log`、`validation-rule-objects-assembled.log`、`validation-db-examples-integrated.log` 和 `validation-remaining-cases-final.log`。 [ULID 修复](00-02/lr-02-validation.md#typed-ulid-submitted-text) · [此前 51 项](#lr06-cache-and-validation)

修订正文通过 VitePress 构建、三语内容检查及 Chrome 的 `/`、`/docs/` 六项检查。两个前缀均检查类型化格式与表单请求锚点，站点 API 沿用 `6cc46be7d` 的既有导出。日志为 `validation-current-site.log` 的构建步骤和 `validation-current-browser.log`。生成表单请求和规则、发布模板以及生成后 HTTP 消费沿用 29 次 Artisan 实测。 [生成器证据](testing-rust.md#windows-artisan-tutorials)

另从三语正文直接提取六份 Blade 模板和三份 `validation.json`，共六项消费者实测通过。Web 内核验证空态、默认及具名错误袋隔离、旧输入回填与 HTML 转义。JSON 验证通过实际 422 响应核对通配字段名、位置及最小长度占位符。日志为 `target/tmp/lr06-contracts/validation-guide-assets-final.log`。

## 2027-01-01 REL-V01 文档候选 6cc46be7d {#rel-v01-6cc46be7d-docs}

从 `6cc46be7d88e978c973352eb0c507a910e773d7e` 的 Git 归档冻结源码。源码归档 SHA-256 为 `1e3e1f04a9a5973fdb6381867645ab255d289ec5121557ce9528aee9e98d9a80`，锁文件为 `1ef462d4fd246cdc3e8273878dfffe7d6fa00e939ae2974912184dd175477a9e`。用 Windows x64、Rust 1.99.0 从锁定工作区全特性导出，MySQL 用框架 feature 单独生成。39 个库、4,378 个源码指纹和 14,561 个 API 文件通过导出。API `build-info.json` SHA-256 为 `fd55cd8cc36105f6761ddfae25187d5bc9b82a6bf0a870d15b57d35a7c36e7ad`。

VitePress 构建及四项入口与版本测试通过，每语检查 122 个导航章节、124 份 Markdown。Chrome 在 `/` 与 `/docs/` 通过认证、配置、URL、视图和验证五页的三语联合检查，另通过 12 组桌面与移动 API 导航和 12 组普通导航。每个前缀核对 39 库的源码链接、搜索及 7,338 条导航锚点，每语通过 21 个显式支持页。三份分页修订另用同一 API 导出在双前缀通过。VitePress 保留既有分块大小提示。

源码回执、导出和站点验收日志位于 `target/tmp/lr06-release/6cc46be7d/`。本机归档、匹配许可及下载沿用 `968058847` 的独立结果。正式托管地址、独立 `0.x` 版本来源和分发批准继续按外部条件验收。 [历史归档与站点](#rel-v01-968058847-docs) · [正式发布条件](rel-v01-distribution.md#rel-v01-p0-12-approval)

## 2027-01-01 三语分页和服务提供者示例 {#lr06-pagination-and-providers}

Windows x64、Rust 1.99.0，分页章节三语全部 45 个 Rust 示例通过。隔离 SQLite 和 HTTP 核对无效页码回到第一页、预计算总数与动态页大小、Eloquent 自定义集合键、多态和中间关联、软删除与中间表字段。另验手动游标、保留筛选条件的 JSON、链接窗口与片段、Provider 配置 Bootstrap 5 和默认 Blade 导航。修正三语分页导航函数的返回类型为公开的 `ViewResult<Html>`。以 `6cc46be7d` 的 Rustdoc 接入这三份修订正文，VitePress 构建和 Chrome 双前缀六项通过，日志为 `target/tmp/lr06-release/pagination-guides/docs-integration.log`。MySQL、PostgreSQL 的分页证据沿用专项。 [三库分页消费者](02-04/README.md#lr-03-链式选页与类型化查询) · [分页整单元](05-06/README.md#05-06-整单元验收)

服务提供者章节三语全部六个 Rust 示例通过。HTTP 消费者核对 Builder 追加 Provider、启动前的类型清单、首个请求后标记已加载。事件驱动示例核对声明的服务在启动时仍延迟加载、具名事件触发注册，以及重复异步查找返回同一单例。Provider 生成、重编、独立 Artisan 与 HTTP 启动沿用已有实测。日志 `target/tmp/lr06-contracts/{pagination-complete3,providers-http}.log` 含原始代码块位置和摘要，51 项零失败、零忽略。 [Provider 生成与运行](00-03/README.md#provider-注册与-stub-发布的整合回归)

## 2027-01-01 三语应用生命周期和限流示例 {#lr06-lifecycle-rate-limiting}

Windows x64、Rust 1.99.0。三语各提取生命周期与限流章节唯一的 Rust 示例，共六项通过，零失败和忽略。Axum 示例将监听端口交给操作系统，通过真实 TCP 核对按需启动、正常业务响应、Provider 启动失败后的 GET／HEAD 健康状态 503，以及其他路由 500。限流示例核对成功回调返回、额度耗尽跳过、可用额度读取及应用时钟走过窗口后的恢复。 [实际应用启动](rel-v01-msrv.md#rel-v01-5af36abe7-startup-auth) · [渐进限流专项](06-04/lr-04-cache-native.md)

守卫证据为 `target/tmp/lr06-contracts/lifecycle-limiter-second.log`，包含逐语源文件位置和原示例摘要。启动夹具使用回环临时端口，限流示例使用隔离数组仓库。Worker、缓存后端和发布平台沿用各自专项范围。

## 2026-12-31 三语配置与处理器 URL 契约 {#lr06-configuration-and-handler-urls}

在 Windows x64、Rust 1.99.0 上运行三语配置章节的 36 个 Rust 示例，零失败和忽略。实际应用核对框架版本、当前仓库、类型化默认值与错误、宏和环境名选择。对隔离环境文件核对 BOM、CRLF、字面量与表达式、过期编辑器冲突、通配符插入与重复操作。实际 HTTP 和 Artisan 核对维护开关、排除路径、默认文件驱动和 facade。配置缓存和无效快照恢复复用原候选证据。 [文件驱动的并发更新回归](00-02/lr-01-macos-skeleton.md#rel-v01-windows-maintenance-file)

三语配置补齐独立示例的导入，URL 指南记录两种路由入口的尾斜杠规则。正文与冻结 `968058847` 的 39 库 Rustdoc 联合构建，Chrome 在 `/` 与 `/docs/` 的三语页面各通过。消费者源码与冻结候选的配置、维护模式及路由源码一致。证据为 `target/tmp/lr06-contracts/{configuration-final,configuration-url-site}.log`。 [配置缓存与恢复](rel-v01-msrv.md#rel-v01-5af36abe7-http) · [路由和签名 HTTP 消费者](00-02/lr-02-routing.md#rel-v01-handler-links)

## 2026-12-31 三语视图示例与启动共享数据 {#lr06-view-examples}

从三语 `the-basics/views.md` 各提取六个 Rust 示例，在 Windows x64、Rust 1.99.0 上使用与 `968058847` 同锁并含视图修复的源码运行。18 项通过，零失败和忽略。实际 Blade 与 HTTP 验证选取片段、变量转义、注册路由、包名前缀、编排器及应用默认数据。将三语路由示例以 `?` 传播注册失败，配合函数的 `Result<(), RoutingError>` 签名。

三语示例复现 `ServiceProvider::boot` 调用 `View::share` 后首个实际页面返回 500。Provider 的启动作用域此前把共享数据写入随启动结束而销毁的作用域存储。视图工厂现在在启动时保留应用默认数据，普通请求仍按生命周期隔离。回归覆盖独立应用各自启动、请求级覆盖及下次请求恢复，各用实际 Blade HTTP 响应验证。`alignment_http`、`cache_facade` 与 `routing_shortcuts` 共直接通过 21 项，根缓存的子进程探针由其外层测试实际执行。固定 Laravel Rust 用应用视图配置声明共享数据，Laravel PHP 用 Provider 的 `boot` 注册 facade 共享值。 [固定 Laravel Rust 视图配置](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/views.md#sharing-data-with-all-views) · [Laravel PHP 视图](https://laravel.com/php/docs/13.x/views#sharing-data-with-all-views)

视图修订与冻结的 39 库 Rustdoc 集成，在 `/` 和 `/docs/` 通过 Chrome。`rel-v01-api` 的 `--final-checks` 校验 879 个 Cargo 目标的格式，全工作区 `cargo clippy --workspace --all-targets --locked -- -D warnings` 退出 0。日志位于 `target/tmp/lr06-contracts/{views-fixed,views-site}.log` 及 `target/tmp/lr06-view/{provider-view-baseline,provider-view-fixed,provider-view-final-checks}.log`。`968058847` 的归档仍按原源码和摘要登记，包含该修复的下一候选需重新冻结并核对适用的视图行为。 [冻结文档制品](#rel-v01-968058847-docs)

## 2026-12-31 三语事件示例与生成清单 {#lr06-event-examples}

使用冻结 `968058847` 的原生 Windows x64 程序生成三语教程中的事件和四个监听器，带 `--test` 的入口另外生成测试源。使用 Rust 1.99.0 从三语正文抽取全部 18 个 Rust 示例，编译实际生成源，实测 Artisan `event:list --json` 列出四种监听器。用 HTTP 核对具名私有广播消息、载荷、请求 Socket 排除和队列标记。类型化发现分别验证生产注册、其他环境排除、原生事件记录和谓词选择。运行使用含视图启动修复的同锁源码，事件和生成器源码与冻结候选一致。

生成器和正文独立消费者分别见 `target/tmp/lr06-contracts/events-generation.log` 和 `events-fixed.log`，正文零失败和忽略。真实跨进程投递和 Worker 事务／重试继续复用各自专项。 [事件和 Worker 契约](06-04/lr-04-workflows.md)

## 2026-12-31 三语日志示例 {#lr06-logging-examples}

从三语 `the-basics/logging.md` 各提取 12 个适用于默认 Windows x64 框架的 Rust 示例，使用 Rust 1.99.0 和冻结 `968058847` 执行。36 项通过，零失败和忽略。验证文件写入、上下文占位替换、自定义渠道和栈、缓冲后触发、JSON 异常原因、请求标识、请求日志、原生句柄、容器工厂与自定义格式器。使用临时回环 UDP 端口检查实际 Syslog 报文标识和文本，另核对自注册处理器的标准错误输出。

构建守卫日志为 `target/tmp/lr06-contracts/logging-real-second.log`。Unix Datagram 和 Pail 章节继续复用各自已有消费者证据，本批运行数仅包含以上 Windows 示例。 [日志专项](logging-tutorial/README.md) · [外部供应商范围](rel-v01-distribution.md#rel-v01-p0-12-approval)

## 2026-12-31 三语缓存、类型化验证与 LR-02 回归 {#lr06-cache-and-validation}

在 Windows x64、Rust 1.99.0 和冻结 `968058847` 的默认框架上执行三语缓存全部 60 个 Rust 示例。实际应用容器及 Provider 验证类型化读写、缺失项、缓存温度、本机锁和限并发、标签、故障切换仓库配置、宏、命中事件及自定义驱动。名为 `redis` 的两个示例使用隔离数组仓库核对方法；真实 Redis 行为沿用专项账本。 [真实缓存驱动记录](06-04/lr-04-cache-native.md)

三语验证选取 17 组 Rust 示例，共 51 项。HTTP 同时验证成功响应和 422 错误路径，覆盖 Serde 别名、自定义解码、嵌套输入、集合键和成员、数据库存在规则、精确 Decimal、日期时间条件和错误袋。另在同候选对 LR-02 的 17 个 Cargo 目标执行 110 项回归，包含真实 TCP、Artisan 路由缓存、表单错误、应用时钟下的签名 URL、原生 JSON 和密码诊断，零失败和忽略。

日志在 `target/tmp/lr06-contracts/`。原生回归为 `lr02-regression-lean.log`、`lr02-routing-regression.log`、`lr02-focused-regression.log`，守卫用时 526.09、36.67、31.48 秒并退出 0。三语示例为 `cache-real-fifth.log` 和 `validation-real-third.log`。首次编译触及 32 GB 硬停线，守卫退出 75 并持锁释放 40,313,237,504 字节。重跑沿用原工作流并精简调试信息。 [验证细项](00-02/lr-02-validation.md#rel-v01-lr02-validation-consumers) · [实机与正式部署](rel-v01-distribution.md#rel-v01-p0-12-approval)

## 2026-12-31 三语 HTTP 请求与路由示例 {#lr06-requests-and-routing}

用 Windows x64、Rust 1.99.0 和冻结候选 `968058847` 的默认框架运行 `the-basics/requests.md` 全部三语 54 个 Rust 示例，另验一项主机契约。HTTP 内核覆盖查询默认值、语言协商、原生 Axum 往返、精确 Decimal、未信任及信任代理的地址顺序、主机限制、输入变换、真实 multipart 上传和本机两磁盘落盘。主机契约检查原始大小写与端口、标准化名、IPv6 方括号和缺失地址回退。原三语请求头代码块误包含主机名正文，Rust 1.99.0 解析拒绝；将原段落移到代码块外，保留其说明和处理器行为。

同候选实际运行 `the-basics/routing.md` 每语 30 个 Rust 示例。覆盖 HTTP 方法选择、独立 HEAD 与 405、路径可选段、通配符、命名和领域约束、容器与 Axum 提取、会话防护排除、具名限流、SQLite 默认键和 slug 绑定、父子模型作用域、按处理器生成链接及重定向。原 HEAD 示例在返回 `&mut Route` 的 `Router::on` 上使用 `?`，三语实测复现 E0277。改用公开 `Router::try_on`，GET、显式 HEAD 与同路径 POST 均通过。

两组共 145 项，零失败和忽略。构建守卫的日志位于 `target/tmp/lr06-contracts/{requests, routing}-real-final.log`，三语旧代码块解析拒绝见 `requests-syntax-baseline.log`。原 Rustdoc 制品复用，三语 VitePress 构建及 `/`、`/docs/` 的请求、路由、异常页面示例通过 Chromium，日志 `target/tmp/lr06-contracts/request-routing-site.log`。独立原生主机、正式代理部署和最终渠道继续按 [发布条件](rel-v01-distribution.md#rel-v01-p0-12-approval) 跟踪。

## 2026-12-31 三语中间件与异常处理示例 {#lr06-middleware-and-errors}

在冻结候选 `968058847` 的 Windows x64 默认框架与 Rust 1.99.0 上从正文提取每语八个中间件示例，执行 24 项。HTTP 用例覆盖函数中间件继续分发、参数拒绝、同一配额耗尽、在现有 Web 组追加认证会话项、输入规范化例外、路由及全局 Tower 层、10 MiB 正文边界与拒绝。两分钟处理器截止示例实际用于正常返回；截止触发及取消复用原专项。生产可信代理和目标拓扑按部署账本接续。

同一工具链执行三语异常章节全部 63 个 Rust 示例。实际 HTTP 与应用报告消费者核对状态覆盖、非调试错误脱敏、显式错误及重试头、应用异常映射、去重、报告预算、异步 Blade 渲染、异常替身和会话重定向。三语替身原例在断言中查找 `HttpError::Internal` 的外层显示文本，实际外层只显示 HTTP 状态。改为匹配类型并检查原始错误来源，补验 HTTP 500、报告次数和恢复行为。

守卫 `rel-v01-api` 两组共 87 项，零失败和忽略，日志及示例行号在 `target/tmp/lr06-contracts/middleware-third.log`、`errors-final.log`。三语站点继续接入原冻结 Rustdoc，内容与锁定构建、双前缀 Chromium 桌面和移动检查均通过，日志 `target/tmp/lr06-contracts/errors-site.log`。 [原处理器截止证据](00-02/lr-02-routing.md#处理器超时及异常报告)

## 2026-12-31 三语响应、会话与请求伪造防护示例 {#lr06-response-and-session-followup}

同步 `26bf89cc4` 后复用 `968058847` 的默认框架、原始锁文件和 Windows x64 Rust 1.99.0。三语 `the-basics/responses.md` 剩余 25 个 Rust 代码块各自通过 HTTP 内核，共 75 项。覆盖两种缓存中间件及条件 304、JSON 业务信封和定制字段、Cookie 密文回传与按路径到期、下一请求闪存、具名处理器重定向、文件字节范围及 416、下载后删除和 HEAD 保留、Blade SSE 片段、下载流与响应宏错误。此前 48 项响应示例复用，本章三语全部 123 个 Rust 示例已有运行证据。

三语 `session.md` 六个 Rust 示例和 `csrf.md` 的配置示例共 21 项通过。通过同一会话 Cookie 验证普通属性持久化、闪存到期、类型化抽取失败、阻塞请求逐次提交、自定义驱动注册和跨会话缓存隔离。精简配置缺少命名 `session` 缓存仓库时实测返回 500；保留该配置后读写通过，已在三语指南补明前提。当前候选的默认 CSRF 后备在缺令牌或令牌错配时返回 403，正确表单字段和请求头、排除目录及加密 XSRF Cookie 的属性通过。历史部署和其他会话后端的证据仍按原账本追溯。

守卫 `rel-v01-api` 的两组独立消费者零失败、零忽略，日志和提取清单位于 `target/tmp/lr06-contracts/followup-final.log`、`session-passed.log`。修订指南接入冻结的 Rustdoc，经同一锁定依赖构建，三语各 122 个导航章节和 124 份 Markdown 通过。Chromium 的 `/` 与 `/docs/` 桌面和移动导航通过，每前缀复查 7,338 条章节锚点。守卫 `todo-development-docs` 三步均退出 0，日志 `target/tmp/lr06-contracts/followup-site-final.log`。 [上一批响应示例](#lr06-http-response-examples) · [正式托管条件](rel-v01-distribution.md#rel-v01-p0-12-approval)

## 2026-12-30 三语进程生命周期与修订指南集成 {#lr06-process-lifecycle-and-rustdoc}

从每语 `digging-deeper/processes.md` 提取四个 Unix 专用示例，通过 Docker Desktop 的 Linux x86_64 Bookworm 环境用 Rust 1.99.0 编译。锁定 `968058847` 的原始依赖，执行 `cargo test --locked --offline -p openrust-framework --test lr06_process_docs -- --test-threads=1 --nocapture`。真实 `/bin/sh` 核对环境与输出、等待标准错误标记、伪终端的三个标准流和附着时不留缓冲，以及 SIGUSR1 触发的退出码和终止前输出。共 12 项通过，零忽略。守卫 `lr06-linux-examples` 用时 984.06 秒，退出 0，日志 `target/tmp/lr06-contracts/unix-examples.log`。独立原生 Linux 发布主机按平台账本继续验收。

Windows x64 另执行 `helpers.md` 的延迟回调和 `testing/console-tests.md` 的交互命令，各语言均通过。HTTP 例使用临时目录内的输出文件，成功请求结束后产生文件，400 请求跳过普通回调。Artisan 实际读取问题及确认脚本。守卫 `rel-v01-api` 六项通过，8.64 秒退出 0。日志 `target/tmp/lr06-contracts/lifecycle-first.log`。

将截至 `1e248b7ee` 的九份修订指南接入 `968058847` 已验的 Rustdoc 导出。锁定依赖的 VitePress 构建通过。在 `/` 和 `/docs/` 用 Chrome 逐语检查三个修订页面的示例和 API 清单，并验证桌面及移动导航、39 库的源码链接与真实搜索。守卫 `todo-development-docs` 的构建、指南与 API 集成命令分别为 111.94、10.08、39.53 秒，全部退出 0。日志 `target/tmp/lr06-contracts/site-integrated.log`。 [正式托管与发布条件](rel-v01-distribution.md#rel-v01-p0-12-approval)

## 2026-12-30 三语 HTTP 响应示例 {#lr06-http-response-examples}

从三语 `the-basics/responses.md` 提取响应构造和流式响应各节的 16 个代码块，链接 `968058847` 默认框架，以 Windows x64、Rust 1.99.0 在独立 HTTP 应用中注册并请求示例处理器。验证文本、二进制、JSON、201／202／204、HEAD 无正文、原生 `http::Response` 和读取请求参数的 `Responsable`。自定义响应的非法路由参数返回 404。Blade 验证普通值转义、受信 HTML 和响应头，流式消费者验了文本顺序、JSON 数组／对象以及 SSE 的默认和关闭结束事件。

每语 16 项通过，共 48 项，零失败和忽略。守卫 `rel-v01-api` 用时 11.69 秒，日志 `target/tmp/lr06-contracts/responses-retry.log`。文件下载、Cookie 和会话闪存的其余示例继续沿各节已有消费者及后续验收记录。 [冻结候选 HTTP 基线](rel-v01-msrv.md#rel-v01-968058847-workspace)

## 2026-12-30 三语应用测试与 Faker 示例 {#lr06-application-test-examples}

用 `cargo build --locked --offline --lib -p openrust --no-default-features` 取得 `968058847` 实际应用骨架和对应框架库。Windows x64、Rust 1.99.0 从三语 `testing/getting-started.md`、`testing/database-testing.md` 和 `testing/http-tests.md` 提取用例，直接编译 `#[openrust::test]`、`#[tokio::test]`、`#[seeder]` 原写法。每语 15 项通过，在实际骨架上验证默认 SQLite 迁移、文件夹具、事务播种、重复播种去重、HTTP GET／HEAD、测试环境以及可重复的 Faker 序列。未在本批重跑 MySQL 与 PostgreSQL 的独立教程组合。

三语原例对 `Arc<Faker>` 调用关联函数 `seed`，复现 `E0599`。改用实例方法 `reseed` 后，使用同一实例和种子两次生成相同的 UUID，公开 API 保持原样。守卫 `rel-v01-api` 运行 45 项，零失败和忽略，用时 13.75 秒。锁定站点构建和双前缀三语桌面、移动浏览器通过。日志 `target/tmp/lr06-contracts/app-tests-fixed.log` 和 `site-faker.log`。

## 2026-12-30 三语 HTTP 客户端示例 {#lr06-http-client-examples}

从三语 `digging-deeper/http-client.md` 提取全部 9 个 Rust 示例，在 Windows x64、Rust 1.99.0 与锁定依赖的冻结框架 `968058847` 上运行，共 27 项通过。实际回环服务覆盖 Digest 成功挑战、带编码路径的模板参数、401 后修改重放请求、拒绝未允许地址、批处理的 404、重定向及拒连事件、网络统计和分块流。替身使用 503 后重试成功并核对实际调用计数。

用临时自签名回环 HTTPS 实测默认拒绝，只允许该请求显式关闭验证，并确认后续默认请求仍拒绝。WebSocket 将示例地址换成本机 `ws://` 后实测 Bearer 握手、101 和接收文本帧，正式 `wss://` 服务继续按目标部署验收。守卫 `rel-v01-docs-http` 用时 18.08 秒，退出 0，日志 `target/tmp/lr06-contracts/http-cargo.log`。 [现有正式目标条件](rel-v01-distribution.md#rel-v01-p0-12-approval)

## 2026-12-30 三语容器、上下文与实际入口示例 {#lr06-container-and-entry-examples}

与冻结候选 `968058847` 相同的 Windows x64 默认框架和 Rust 1.99.0。从三语正文提取 `architecture-concepts/container.md` 的全部 29 个 Rust 代码块，执行 87 项。验证绑定、作用域、异步工厂、构造注入、接口投影、参数与上下文属性。Storage 和 CurrentUser 的两个示例构造了公开参数定义；真实磁盘与守卫注入行为继续复用各自专项证据。守卫 `rel-v01-api` 用时 18.02 秒，退出 0，日志 `target/tmp/lr06-contracts/wiring-first.log`。

另执行 51 项三语示例。Context 跨任务、隔离和缓存正常，队列钩子通过应用作用域的注册，传输行为沿用已有 Worker 证据。Prelude 的真实 HTTP 处理器及 `data!` 渲染、Artisan 有效和未知命令、固定额度耗尽与清空、URL 路径编码、包资产回退及具名 `Uri` 通过。实际 Windows Git 子进程在临时仓中回报分支，三个进程替身示例核对结果、输出和信号记录。每语四个 Unix Shell、TTY 和信号示例通过 Rust 类型检查；本批的运行计数只统计上述 Windows 消费者。守卫用时 11.28 秒，退出 0，日志 `target/tmp/lr06-contracts/chapters-final.log`。 [固定上游容器](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/container.md) · [固定上游进程](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/processes.md)

## 2027-01-02 三语容器、进程及限流示例对账 {#lr06-container-process-and-limiter-coverage}

以 `822417251` 的三语正文逐段核对容器、进程及限流章节，共 114 个 Rust 片段。两套工作树的正文一致，片段摘要匹配原运行记录。容器 87 个片段复用 Windows x64／Rust 1.99.0 的实际依赖解析、作用域、构造注入和异步工厂证据。存储与当前用户参数示例的定义由相同测试验证，其实际解析复用对应磁盘与认证消费者。 [原容器消费者](#lr06-container-and-entry-examples)

进程 24 个片段按运行平台核对。Windows x64 通过 Git 子进程和三个替身片段，Docker Desktop 的 Linux x86_64 通过 Shell 环境、stderr 等待、TTY 和 SIGUSR1 轮询。限流三个片段通过回调执行、耗尽、清除及额度恢复。原生 Linux 发布主机和正式部署继续执行平台矩阵。回执位于 `target/tmp/lr06-contracts/{wiring-first,chapters-final,unix-examples,lifecycle-limiter-second}.log`。 [Unix 进程消费者](#lr06-process-lifecycle-and-rustdoc) · [限流消费者](#lr06-lifecycle-rate-limiting) · [目标平台条件](rel-v01-distribution.md#rel-v01-p0-12-approval)

## 2026-12-30 三语字符串、日期和测试替身示例 {#lr06-utilities-examples}

主线 `f2cb31d0f` 同步后，复用冻结候选 `968058847` 的 Windows x64 默认框架制品和锁定依赖。对照固定 v0.3.0 字符串、时间与任务入口，直接从三语 `strings.md`、`helpers.md`、`concurrency.md` 和 `testing/mocking.md` 提取正文 Rust 示例，交给 Rust 1.99.0 `rustc --test --edition=2024` 编译并运行。每语 36 项通过，覆盖字符计数、Markdown、正则、类型化数组、日期与时区、计时、重试、JSON Schema、同步任务、Facade spy 和测试时钟。需要应用状态的示例在独立消费者中执行；延迟回调的文件写入示例另验。

两处字符串示例原先把 `Stringable::to_string()` 对临时值的借用保存到下一条语句，三语各两处复现 `E0716`。改用返回有所有权的 `String` 的 `into_string()`，已有公开签名不变。另用配置为 `Asia/Taipei` 的应用核对隐式时区和作用域外的显式 UTC。HTTP 会话测试使用可区分顺序的固定抽样，验证处理器先抽样，随后会话保存和清理，并纠正三语正文的原顺序。包含两个补充消费者在内共 110 项通过，零忽略。守卫 `rel-v01-api` 用时 10.98 秒，日志 `target/tmp/lr06-contracts/utilities-final.log`。

同一三语改动通过锁定 npm 依赖、站点构建及 Chrome 在 `/` 和 `/docs/` 的桌面与移动导航。每语 122 章导航和 124 份 Markdown 通过内容检查，两个前缀各核对 7,338 条章节锚点。继续沿用冻结候选既有 Rustdoc 与制品证据。记录位于 `target/tmp/lr06-contracts/site-utilities.log`。 [固定上游字符串](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/strings.md) · [冻结文档制品](#rel-v01-968058847-docs)

## 2026-12-30 独立归档版本切换 {#rel-v01-968058847-independent-versions}

在 Windows x64 用 `968058847` 的站点源码和 Rustdoc 构建 `main`，经 `DOCS_SNAPSHOTS` 接入 `fa485da85` 已归档的三语站点作为本机 `0.x` 输入。旧站点 ZIP 的 SHA-256 为 `d09ba740d8ee1728c9928645aed667a422d75701c0a291fbce1bbf96446e19e0`。两版 API 清单绑定不同源码 SHA，各包含 39 个库。

Chrome 在 `/` 和 `/docs/` 下分别对英语、简体中文、繁体中文逐一切换 `main` → `0.x` → `main`，核对章节、查询参数和锚点保留。两个前缀均实测 API 搜索、对应版本源码链接和缺失页面的 HTTP 404。站点命令入口和版本的 4 项测试通过，三语各 122 章导航和 124 份 Markdown 通过内容检查。VitePress 用时 144.55 秒，保留包分块大小提示。守卫 `todo-development-docs` 用时 187.88 秒，退出 0。日志为 `target/tmp/artisan-db-sqlsrv/rc-968058847/exact-versions.log`。 [正式站点条件](rel-v01-distribution.md#rel-v01-p0-12-approval)

## 2026-12-28 候选 968058847 的文档 {#rel-v01-968058847-docs}

Windows x64 使用 Rust 1.99.0 从冻结候选 `968058847b995da88062e842cf2fd66313906ec8` 导出 39 个库并核对 4,378 个源码输入指纹。Rustdoc 私有链接和失效链接检查通过。站点接入接受同源导出，拒绝错误目标、过期锁文件和库、越界路径、缺失 crate、错误 feature、变更的 README、模板、配置与新源码。站点的 4 项入口和版本测试通过，每语检查 122 个导航章节和 124 份 Markdown。

Chrome 在 `/` 和 `/docs/` 下分别实测三语桌面、移动端的站点与 API 导航、源码链接和搜索。每个前缀检查 7,338 条章节锚点链接，并在每语核对 21 个支持说明页。根版和本地 `0.x` API 与独立 Rustdoc 逐文件一致。独立 Rustdoc 与站点 ZIP 分别包含 14,561 和 31,396 个文件，两组许可随附与本机收件通过。记录位于 `target/tmp/artisan-db-sqlsrv/rc-968058847/` 的 `rustdoc.log`、`rustdoc-site.log`、`doc-packages.log` 和 `doc-download-receipt.json`。 [分发与摘要](rel-v01-distribution.md#rel-v01-968058847-doc-downloads)

## 2026-12-28 候选 fa485da85 的文档 {#rel-v01-fa485da85-docs}

Windows x64 使用 Rust 1.99.0 从冻结候选 `fa485da8519744adf507c3b5217795a43a602a3a` 导出 39 个库并核对 4,378 个源码输入指纹。Rustdoc 的私有链接和失效链接检查通过。站点入口与版本的 4 项测试通过，每语核对 122 个导航章节和 124 份 Markdown。 [冻结源码](rel-v01-msrv.md#rel-v01-fa485da85-workspace)

Chrome 在根路径与 `/docs/` 分别通过三语桌面和移动端的站点及 API 导航，实测 API 索引、源码链接和搜索。每个前缀逐章验证 7,338 条导航锚点，每语逐一访问 21 个支持状态说明页。VitePress 构建耗时 99.74 秒，保留原有分块大小提示。下载的独立 Rustdoc 和站点 ZIP 分别核对 14,561 与 31,396 个文件。站点根版和本地 `0.x` 入口中的 API 文件均与独立 Rustdoc 匹配。

原始记录位于 `target/tmp/artisan-db-sqlsrv/rc-fa485da85/` 的 `rustdoc.log`、`rustdoc-site.log`、`doc-packages.log` 和 `documentation-candidate-resume.log`。正式 `0.x` 快照来源、目标托管、TLS 和剩余章节契约继续由 P0-11 跟踪。 [随附许可与收件验收](rel-v01-distribution.md#rel-v01-fa485da85-doc-downloads)

## 2026-12-28 候选 16b3311bd 的文档 {#rel-v01-16b3311bd-docs}

Windows x64 以 Rust 1.99.0 和候选 `16b3311bd211037020c4fd1ffbbf6c87b1531d33` 导出 39 个库、4,378 个源码输入指纹。Rustdoc 私有链接及失效链接的严格检查通过。MySQL 驱动使用框架实际选择的配套 feature。归档清单以工作区冻结证据为准。 [源码及工具链](rel-v01-msrv.md#rel-v01-16b3311bd-workspace)

守卫清理后复用同一 Rustdoc，站点通过入口与版本 4 项测试，各语核对 122 个导航章节及 124 份 Markdown。Chrome 在 `/` 与 `/docs/` 通过 12 组 API 导航及 12 组普通导航，每个前缀核对 39 库索引、源码和搜索，逐章渲染并实际验证 7,338 条导航锚点。每语每前缀核对 21 个明确支持状态页面。VitePress 保留超过 500 kB 的分块提示。

Rustdoc ZIP 核对 14,561 个文件，三语站点 ZIP 核对 31,396 个文件。站点根和本机 `0.x` 的 API 文件均与独立导出逐字节匹配。产物、日志和摘要位于 `target/tmp/artisan-db-sqlsrv/rc-16b3311bd/`。 [随附许可与收件检查](rel-v01-distribution.md#rel-v01-16b3311bd-doc-downloads)

<a id="rel-v01-5af36abe7-docs"></a>

## 2026-12-27 冻结候选 5af36abe7 的文档

在原生 Windows x64 用 Rust 1.99.0 为 `5af36abe76733f0b9448770d2e0fbc41e2f03be9` 导出全特性 Rustdoc。导出过程关闭 Python UTF-8 模式，输出 39 个库和 4,378 个源码指纹。MySQL 使用框架配套 feature 单独导出。失效链接及私有链接检查通过，站点接受匹配导出并拒绝 14 项失效输入。 [冻结快照](rel-v01-msrv.md#rel-v01-5af36abe7-windows)

三语站点通过 4 项入口和版本测试，各语 122 个导航章节、124 份 Markdown。真实 Chrome 在 `/` 与 `/docs/` 共通过 12 组 API 导航和 12 组普通导航，核对 39 个库的源码和搜索。每个前缀逐章渲染并核对 7,338 条锚点链接，每语检查 21 个支持状态页。VitePress 仍报告超过 500 kB 的分块提示。

独立 Rustdoc ZIP 逐文件核对 14,561 项，SHA-256 为 `e33b436e08b9b566d6c531d96498b635b957365a4db123b3040f7ad9eadb8020`。三语站点 ZIP 核对 31,396 项，SHA-256 为 `76171f6f2b99a9990c7e5d8d585e912edc4b0f801e66ca719b5fa0efe25caa0b`。站点根和本机 `0.x` 目录的 API 文件逐字节匹配独立导出。正式托管、独立 `0.x` 来源和余下逐章契约继续按 P0-11 跟踪。原始日志为 `target/tmp/artisan-db-sqlsrv/rc-5af36abe7/{rustdoc,rustdoc-site,doc-packages}.log`。 [随附许可与收件验收](rel-v01-distribution.md#rel-v01-5af36abe7-doc-licenses)

## 2026-12-27 REL-V01 文档候选 {#rel-v01-c0f3ffe41-docs}

固定 `c0f3ffe41a51f23111d307c2f3e6b73cc9910adc` 的 Git 归档，隔离源码逐字节核对 8,128 个文件。Windows x64、Rust 1.99.0、Python 3.11 使用锁定的工作区全特性导出 39 个库和 4,378 个源码指纹。MySQL 单独使用框架既有的 `aws-lc-rs`、`minimal-rust`、`rustls-tls`。失效与私有链接检查通过。导出过程关闭 Python UTF-8 模式。 [清单编码验收](#rustdoc-cargo-manifest-utf8)

同一快照接入 `DOCS_API_DIR` 后，导出校验接受匹配的清单并拒绝 14 项失效输入。三语站点通过 4 项入口和版本测试，每语 122 个导航章节和 124 份 Markdown 通过内容检查。真实 Chrome 在 `/` 和 `/docs/` 通过 12 组 API 导航与 12 组普通导航，每一前缀实测 39 库索引、源码链接、搜索和 7,338 条导航锚点。每语每个前缀通过 21 个支持状态页。VitePress 的分块大小提示仍存在。

独立 Rustdoc ZIP 有 14,561 个文件，SHA-256 为 `532d0cbdffa385cf5212c8218ad3c85ed9e64f65ec9ed7c95d36c3905c6112a4`。三语站点 ZIP 有 31,396 个文件，SHA-256 为 `f8fe7219ee4cefdcfeb9a1d39ae3aad79d908acfac33563c5edbc6b22bed35fc`。两份归档逐文件摘要匹配，站点根与本机 `0.x` 镜像中的 API 文件均匹配独立导出。原始记录在 `target/tmp/artisan-db-sqlsrv/rc-c0f3ffe41/{rustdoc,rustdoc-site,doc-archives}.log`。正式托管及独立 `0.x` 来源继续按平台与分发条件跟踪。 [许可及下载结果](rel-v01-distribution.md#rel-v01-c0f3ffe41-doc-licenses)

## Rustdoc 导出器读取 UTF-8 清单 {#rustdoc-cargo-manifest-utf8}

2026-12-27 Windows x64 的系统代码页为 936。候选 `549901997` 在 Python 的 UTF-8 模式关闭时，导出器按照系统编码读取含中文注释的 `Cargo.toml`，导出在 Cargo doc 前以 `UnicodeDecodeError` 退出。用同一系统编码在独立 `api_cli` 的实际导出正例中复现，错误来自读取根清单。导出器现将二进制流交给 `tomllib` 按 TOML 规范读取。

经构建守卫 `rel-v01-api` 使用 Windows x64 Rust 1.99.0 和 Python 3.11。Cargo 发现 `api_cli` 八项，测试执行八项通过。正例在关闭 Python UTF-8 模式后仍生成三库 Rustdoc，保留可选 API 和 MySQL feature 检查。独立验收清单格式和此目标的严格 Clippy 均退出 0。基线与修复日志为 `target/tmp/artisan-db-sqlsrv/rc-549901997/api-cli-locale-{baseline,fixed}.log`。

<a id="rel-v01-p0-11-rustdoc-site"></a>

## 2026-12-23 REL-V01 Rustdoc 发布快照与三语站点

从远程 `main` 的 `22355fe52` 接续。修复批次 `b833244414beed7b4f6551bf7bd211f64e24e228` 已推送。用该提交的 Git 归档逐字节核对隔离源码中的 8,107 个普通文件。平台为原生 Windows x64 MSVC，使用 Rust 1.99.0、Node 24.15.0、VitePress 2.0.0-alpha.21、Playwright 1.66.0 和 Chrome 159.0.8154.113。根 `Cargo.lock` SHA-256 为 `55dc8f4d4458fcb3cc060c1f285272ca47b98d3735bcc62c65ab3711dc373ab7`，文档 `package-lock.json` SHA-256 为 `582609c9a6114d1786d33c368b4efbe452cee0be6c56a13f5e2df9eaa56eff3f`。

- 守卫 `rel-v01-api` 执行 `scripts/docs/build_api.py --output … --target-dir … --revision …`。工作区公开库以锁定依赖构建，内置 MySQL 驱动使用框架选定的 `aws-lc-rs`、`minimal-rust`、`rustls-tls`。失效及私有文档链接的严格检查保持启用。冻结提交的导出包含 39 个库、4,368 个源码指纹、本地搜索和源码页。库清单与 Rustdoc 搜索目录一致。
- 本轮修复了 AVIF、MySQL 和 Admin 文档中的失效引用、私有链接或误解析的泛型。导出器通过 `rustup run` 固定工具链，避免 Cargo 子进程把 `+1.99.0` 误当作命令。源码指纹统一以正斜杠表示相对路径。Windows 站点验收夹具复制所需页面，保留原有失效和越界输入断言。
- Rust 独立验收目标 `api_cli` 发现并执行 8 项，全部通过。正向夹具实测文档目录不包含二进制目标、框架可选 API 可见、MySQL 只按框架配套 feature 导出。全工作区格式和严格 Clippy、独立验收包格式及 `api_cli` 的严格 Clippy 均通过。Windows 全仓格式命令遇到 206 长度限制后，按锁定 Cargo 元数据分批复验 42 个成员的 876 个 edition／目标路径组合。
- 以该快照设置 `DOCS_API_DIR` 后，经守卫运行 `check_api_export.mjs`、`npm --prefix docs run build`、`check_api_snapshot.mjs`、`check_browser.mjs` 和 `check_scope.mjs`，均退出 0。快照校验接受匹配输入，拒绝 14 项失效输入。站点构建通过 4 项命令入口和版本测试，每语 122 个导航章节和 124 份 Markdown 通过正文检查。
- 冻结提交的实际站点在 `/` 与 `/docs/` 分别通过三语桌面和移动视口，API 导航 12 组和常规导航 12 组均通过。每个前缀验证 39 个库的源码链接、公开 API 锚点和实际 Rustdoc 搜索。每个前缀另验证 7,332 条正文导航锚点，每语确认 21 个支持状态页面。

站点根和本地 `0.x` 目录中的 API 文件均与独立 Rustdoc 快照逐字节相符。两个 ZIP 已逐项复核路径和内容摘要。VitePress 保留超过 500 kB 的分块提示。原始日志、清单、归档及 `SHA256SUMS` 位于 `target/tmp/rel-v01-api/`。

| 本机制品 | 文件数 | SHA-256 |
| --- | ---: | --- |
| `openrust-rustdoc-b83324441.zip` | 14,498 | `df0f4dfb33a66b6e59afb628e634b704021c98ee1696d8c6a146fce284fdbd58` |
| `openrust-site-b83324441.zip` | 31,270 | `8301b04d5c2c484b07dee2c85fce9f16fad2a9461b1873a787c794b1f82c989a` |

此批 Windows x64 应用制品沿用 R7-10.01 已实测的候选结果。正式托管地址、部署权限、用于分发的独立 `0.x` 版本来源和其余目标实机单独跟踪。[应用制品证据](extension-release-licenses.md#rel-v01-8e97c-windows-full-zip)

<a id="2026-12-22-main-docs"></a>
## 2026-12-22 主线普通站点复验

P0-11，源码 `0445beef8c67d11234bc2ab58b938b04ef7f8507`。在原生 Windows x64 从 Git 归档提取 `docs/` 与同提交的 `Cargo.toml`，使用 Node 24.15.0、VitePress 2.0.0-alpha.21 和 Chrome 159.0.8154.113。`docs/package-lock.json` 的 SHA-256 为 `582609c9a6114d1786d33c368b4efbe452cee0be6c56a13f5e2df9eaa56eff3f`，复用同一锁文件下已安装的文档依赖。

- 守卫 `project-docs` 依次执行 `npm --prefix docs run build`、`node docs/tests/check_api_snapshot.mjs --without-export`、`node docs/tests/check_browser.mjs`、`node docs/tests/check_scope.mjs`，均退出 0。命令入口和版本配置 4 项通过，每语 122 个导航章节及 124 份 Markdown 通过内容检查。
- 普通站点在 `/` 与 `/docs/` 的三语桌面和移动端共通过 12 组浏览器检查，每个前缀各通过 7,332 条导航锚点检查。两前缀的三语 API 指南在普通构建中可用。独立 Rustdoc 快照、最终交付组合与正式托管地址仍按 P0-11 验收。
- 日志见 `target/tmp/project-docs/verification.log`。Vite 保留大于 500 kB 的分块提示。

## 早期发布快照复验

P0-11 从 `0c66fb9cc` 的 Git 归档使用 Node 24.15.0 和锁定依赖构建三语站点。命令入口与版本配置 4 项测试通过，每语 117 个导航章节及 119 份 Markdown 通过内容检查。VitePress 71.67 秒完成构建，保留分块大小提示。Chrome 在 `/` 与 `/docs/` 各验证 6,714 条导航锚点及每语 21 个支持说明页。版本菜单和 Artisan 教程各通过 12 组桌面与移动检查，教程检查包含帮助成功、命令不存在和参数解析失败的三语退出码。日志位于 `target/tmp/rel-v01-docs-0c66fb9cc/`。本轮构建使用当前内容生成 `main` 和 `0.x` 入口，正式发布快照及最终托管地址仍待验收。

同一拼装制品通过两种前缀的主线全导航检查，每个前缀验证 6,714 条导航章节锚点链接，三语各验证 21 个支持说明页。

P0-11 在 Windows x64 将 `005c6b5c8` 的文档与 `db25d219e` 的既有三语构建拼装。后者用于本地 `0.x` 快照验收。通过 `DOCS_SNAPSHOTS` 注入后，归档的三语 Artisan 页面与输入快照逐字节一致，内容与 `main` 有可验证差异。Chrome 在 `/` 和 `/docs/` 下逐语来回切换版本，保留章节、查询参数和锚点，并验证 Shell 补全章节随版本正确显示。6 组正文检查及 12 组桌面和移动导航检查通过。锁定依赖构建通过，保留 Vite 分块大小提示。构建输入须包含与文档同提交的根 `Cargo.toml`，供三语发布页引用版本片段。日志和定向浏览器探针位于 `target/tmp/rel-v01-docs-versions-005c6b5c8/`。正式 `0.x` 快照来源、最终候选和托管地址仍待验。

Windows x64 使用 `db25d219e` 的 Git 归档、Node 24.15.0 与锁定依赖，经守卫 `rel-v01-docs-db25d219e` 执行 `npm ci` 和 `npm run build`。4 项命令入口和版本配置测试通过，三个语言各 117 个导航章节及 119 份 Markdown 通过，站点在 77.72 秒完成构建，保留 Vite 分块大小提示。经守卫 `rel-v01-docs-browser-db25d219e` 运行 `check_browser.mjs` 和 `check_scope.mjs`，Chrome 在 `/` 和 `/docs/` 共通过 12 组三语桌面和移动用例，每个前缀通过 6,705 个导航锚点检查。日志 `target/tmp/rel-v01-docs-db25d219e/{build,browser,scope}.log`。本轮使用普通本地构建的 `main` 和 `0.x` 入口，独立发布快照和最终托管地址继续验收。

Windows x64 在 `fa32fd363` 补验独立文档快照的发布预检。快照缺少根入口、资源目录或任何语言入口时，构建在复制版本目录前失败。完整夹具保留各版本的页面、静态资源及共同菜单。经守卫 `rel-v01-docs-snapshot` 运行站点构建和浏览器验证，`/` 与 `/docs/` 的三语桌面及移动端共 12 组通过。实际独立发布快照和最终托管地址仍随 REL-V01 验收。

## 2026-12-17 三语发布文档复验

主线 `dccf6c688` 的文档源码与本机 VitePress 构建所用源码一致。Windows x64、Node 24.15.0、Chrome 159.0.8154.59，经 `tests/build_guard.py` 执行 `npm --prefix docs run build`、`node docs/tests/check_browser.mjs`、`node docs/tests/check_scope.mjs` 和 `node docs/tests/check_artisan_tutorial.mjs` 均通过。三语各 117 个导航章节和 119 份 Markdown 通过内容检查。Chrome 在 `/` 与 `/docs/` 各复核 6,705 个指向导航章节的锚点链接及每语 21 个支持说明页。两个前缀下三语桌面和移动各通过版本菜单、带查询参数及片段的章节切换，并复核 Artisan 教程签名和依赖注入示例。

日志位于 `target/tmp/rel-v01-docs-dccf6c688/`。本地构建使用默认 `main`、`0.x` 两个入口。独立版本快照的拼装由 `version_source.test.mjs` 夹具覆盖。独立发布快照、最终托管网址和 68 个上游入口的实际契约仍按 REL-V01 及章节对照逐项核对。

## 2026-12-15 三语站点回归

以 `9e9fad624` 为起点，在独立快照中修复缓存章节重复锚点、两种中文数据库配置链接及容器章节的过期工具链说明。浏览器按现行顺序从安装页进入升级指南、再进入配置页，并检查调度器的类型化任务完成钩子。

`npm run build` 通过，每语 117 个导航章节、119 份 Markdown。[浏览器检查](../../../docs/tests/check_browser.mjs) 和[全导航检查](../../../docs/tests/check_scope.mjs) 在 `/`、`/docs/` 前缀均通过，覆盖三语桌面端与移动端、每语 21 个辅助页及每前缀 6,690 个章节锚点链接。此项只验证站点与导航，文档中各 API 的行为按所属模块验收。

`be4800b91` 同步了默认骨架的 API 注册、`with_routing_config` 与 `with_providers_config`，以及 Artisan 的退出码。三语站点重建、上述导航与浏览器检查再次通过。[Artisan 教程检查](../../../docs/tests/check_artisan_tutorial.mjs) 在两个前缀、三种语言及 375 和 1440 像素宽度共 12 组通过。默认命令列表和 HTTP 进程结果见[首发编译账本](rel-v01-msrv.md)。

## v0.1.3 初次核对

对照[框架 v0.1.3 的固定章节索引](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/docs/documentation.md)，首次核对 67 个入口及 OpenRust 三语导航。此表登记页面和已复核的契约，后续证据沿用 LR-01 至 LR-06 各批实际消费者记录。部分对应涵盖合并章节、原生适配和可选包。

初次核对时，对应页待逐项验收 49 项、部分对应 15 项、待定位对应页 2 项、记录缺口 1 项。初次重排保持原有页面链接和引用次数。VitePress 构建、两种站点前缀下的三语桌面／移动浏览器和全部导航页面检查通过，见 `target/tmp/lr01-p0-macos/nav-check/verification.log`。Prelude 的后续验收见[默认骨架](00-02/lr-01-macos-skeleton.md)。

在 OpenRust `f3ac24f2e` 对照固定 Laravel Rust `7837d40d8508957fd0e48a25d0087c851095fcc9` 的索引顺序和实际 HTML。67 个上游章节对应每语 71 个页面或锚点，三语均可到达。对正文链接扩大检查后，复现繁中配置页使用 `#配置語言`，目标页面实际标题生成 `#設定語言`。三语正文统一使用显式 `#configuring-the-locale`，保存两种中文既有片段。浏览器 scope 检查新增正文导航章节片段验证，旧站点实际失败并报告来源与目标。 [繁中配置页](../../../docs/zh-Hant/getting-started/configuration.md) · [浏览器验收脚本](../../../docs/tests/check_scope.mjs)

Windows／Node 24.15.0 的 `npm --prefix docs run build` 通过。静态 HTML 扫描在 354 份页面中验证 6,522 条站内片段引用，缺失目标为零。Chrome 158 在 `/` 与 `/docs/` 运行 `node docs/tests/check_scope.mjs`，三语各 117 章实际渲染，每个前缀验证 6,156 条正文片段引用。定向浏览器探针另行点击三语配置页链接，验证标题及两个中文兼容片段。日志和文档快照位于 `target/tmp/lr06-navigation/`。

框架 v0.3.0 在 67 个历史入口之外新增 Upgrading，共 68 个入口。三语在 Installation 后展示升级指南，继续使用原有页面地址。新增入口通过 Windows Chrome 定向验收，原章节的契约继续逐批核对。 [固定章节索引](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/documentation.md)

| 固定上游分组 | 固定上游入口 | 三语对应页面 | 当前状态 |
| --- | --- | --- | --- |
| Getting Started | `installation.md` | `getting-started/installation.md` | 三语 15 段正文命令及配置已与冻结候选逐段对照，Windows x64 独立程序验证安装后运行。完整安装预检、故障恢复和原位重装复用已有证据。 [三语安装与部署](#lr06-installation-deployment-examples) · [Windows 完整安装](00-03/init-full.md#rel-v01-8e97c-windows-install) |
| Getting Started | `upgrading.md` | `prologue/upgrade.md` | 三语文档定位命令通过目标源码，并验证缺文档和不匹配框架的失败。SQLite 实测原生标量查询，升级和回滚沿用冻结制品证据。 [升级契约](#lr06-upgrade-structure-contracts) · [固定版对照](laravel-rust-v030-delta.md#三语升级指南和骨架技能) |
| Getting Started | `development.md` | `digging-deeper/artisan.md#the-dev-command` | 实际 `artisan dev` 已验 Web、SQLite 队列、Vite 子进程的重试和失败退出，Unix 伪终端与 Windows ARM64 已验控制台关停。构建守卫和隔离源码按项目规范执行，最终平台组合继续复验。 [进程启动和关停](06-08/README.md#artisan-dev-并发执行与关停) · [原生 Windows](06-08/README.md#artisan-dev-windows-进程树与-ctrlc) |
| Getting Started | `configuration.md` | `getting-started/configuration.md` | 三语全部 36 个 Rust 示例通过。环境选择、启动配置错误和 Artisan 配置缓存生成、清除、损坏恢复均有实测。生产注入按发布目标复验。 [三语配置消费者](#lr06-configuration-and-handler-urls) · [配置与启动](rel-v01-msrv.md#rel-v01-5af36abe7-http) |
| Getting Started | `structure.md` | `getting-started/structure.md` | 应用启动顺序、容器绑定、钩子失败及调度登记由本机消费者验证。Windows 首装和原位重装复用生成清单、Provider、迁移及应用定制证据。 [结构契约](#lr06-upgrade-structure-contracts) · [独立安装消费者](00-03/init-full.md#rel-v01-8e97c-windows-install) |
| Getting Started | `prelude.md` | `getting-started/prelude.md` | 实际 HTTP 验证 Prelude 与原生 `http::Query` 导入、无效字段拒绝及其他提取器继续工作。测试 Prelude 通过独立 Artisan 参数、返回状态和数据库断言。其余导出按领域消费者核对。 [类型化请求导入](00-02/lr-01-macos-skeleton.md#prelude-的类型化查询) · [Artisan 导入](00-02/lr-01-macos-skeleton.md#测试-prelude-的-artisan-调用) |
| Getting Started | `deployment.md` | `getting-started/deployment.md` | 三语 42 段部署命令已有候选对账。Windows 独立程序补测服务重载、优化缓存与启动，Linux 镜像及 Compose 的 HTTP、迁移、队列与关停继续复用专项。 [三语安装与部署](#lr06-installation-deployment-examples) · [Linux 部署](08-04/docker.md#rel-v01-968058847-linux-default) |
| Architecture Concepts | `lifecycle.md` | `architecture-concepts/lifecycle.md` | 三语 Axum 启动示例通过真实 TCP，含按需启动、健康检查及 Provider 失败状态。三语服务提供者示例补验 Builder 注册、事件触发和单例。启动顺序、重复启动和完整安装沿用各制品消费者证据。 [三语生命周期示例](#lr06-lifecycle-rate-limiting) · [服务提供者示例](#lr06-pagination-and-providers) · [同步回调与启动](rel-v01-msrv.md#rel-v01-5af36abe7-startup-auth) |
| Architecture Concepts | `container.md` | `architecture-concepts/container.md` | 三语全部 87 个 Rust 片段有消费者证据。实际应用另验类型与 trait 服务替换、跨应用隔离、延迟 Provider 和恢复。 [三语正文](#lr06-container-process-and-limiter-coverage) · [应用服务消费者](rel-v01-msrv.md#rel-v01-5af36abe7-http) |
| Architecture Concepts | `context.md` | `digging-deeper/context.md` | 实际 HTTP 已验类型化公开与隐藏值、序列化失败、并发请求隔离和任务传递。`once` 与 `once_for` 已验共享计算、错误、取消及 panic 后重试。独立进程组合按原账本接续。 [原生作用域](06-04/lr-04-workflows.md#原生-context-数据与作用域) · [记忆化消费者](06-04/lr-04-workflows.md#原生-context-记忆化函数) |
| The Basics | `routing.md` | `the-basics/routing.md` | 三语全部 90 个 Rust 示例已有实际 HTTP 和 SQLite 运行证据。冷启动与路由缓存的入口继续复用专项证据。 [细分消费者](#lr06-requests-and-routing) · [路径分派及缓存](00-02/lr-02-routing.md) |
| The Basics | `handlers.md` | `the-basics/controllers.md` | 三语全部 60 个 Rust 示例及 Artisan 生成命令有消费者记录。HTTP 覆盖控制器容器分发、单动作、浅层路径、作用域绑定与处理器参数。第三方提取器经 `AxumParts`、`AxumBody` 接入，上游直接签名继续跟踪。 [三语控制器示例](#lr06-controller-guide-examples) · [参数与服务](00-02/lr-02-routing.md#路由参数与服务抽取组合) · [第三方提取器](00-02/lr-02-routing.md#第三方-axum-抽取器适配) |
| The Basics | `middleware.md` | `the-basics/middleware.md` | 三语全 24 个 Rust 示例通过 HTTP，含路由抽取、命名限流、组追加、输入规范化、Tower 层与正文边界。提前关停及在线部署按原账本。 [中间件正文实测](#lr06-middleware-and-errors) · [HTTP 中间件回归](rel-v01-msrv.md#rel-v01-5af36abe7-http) |
| The Basics | `requests.md` | `the-basics/requests.md` | 三语全部 54 个 Rust 示例和补充主机契约通过。覆盖原生 Axum 往返、查询、精确 JSON、代理和主机限制及真实 multipart 和文件落盘。 [请求示例与主机契约](#lr06-requests-and-routing) |
| The Basics | `validation.md` | `the-basics/validation.md` | 三语 246 个 Rust 示例均有实际消费者证据。声明式和程序化规则、数据库、multipart、错误袋、回跳及本地化均已验证。其他数据库和目标平台按专项验收。 [三语规则目录](#lr06-validation-rule-catalog) · [稀疏列表](00-02/lr-02-validation.md#rel-v01-sparse-set-members) |
| The Basics | `responses.md` | `the-basics/responses.md` | 三语全部 123 个 Rust 示例已有 HTTP 内核运行证据，覆盖 JSON、流式正文、条件缓存、Cookie、文件、视图及重定向。 [本章示例及消费者](#lr06-response-and-session-followup) · [此前响应构造与流式示例](#lr06-http-response-examples) |
| The Basics | `urls.md` | `the-basics/urls.md` | 三语全部 33 个 Rust 与三个 Blade 示例已有实际消费者证据。HTTP 与 Artisan 补验类型化处理器链接、通配符、有序重复查询及到期拒绝。 [三语 URL 示例](#lr06-url-guide-examples) · [处理器链接补验](00-02/lr-02-routing.md#rel-v01-handler-links) · [三语浏览器](#lr06-configuration-and-handler-urls) |
| The Basics | `session.md` | `the-basics/session.md` | 三语正文 18 个 Rust 示例在当前候选通过 HTTP，会话缓存、按会话阻塞和自定义驱动均有实际消费者。真实三库会话到期、并发和加密沿用专项证据。 [三语会话示例](#lr06-response-and-session-followup) · [会话到期与清理](00-02/lr-02-authentication.md#2026-12-18-常驻内核会话标识与到期边界) |
| The Basics | `cookies.md` | `the-basics/requests.md#cookies` | 真实 HTTP、Artisan 教程和测试客户端已验设置、加密回传、指定路径删除、重定向 Cookie 和无效 Cookie 响应。应用密钥轮换及旧值撤销另有会话消费者。 [Cookie 设置与回传](00-02/lr-02-routing.md#响应-cookie-构造与回传) · [会话密钥轮换](00-02/lr-02-authentication.md#2026-12-18-密钥轮换与凭据撤销) |
| The Basics | `csrf.md` | `the-basics/csrf.md` | 当前候选的三语配置示例通过，默认 Web 缺令牌或令牌错配返回 403，正确令牌和排除路径通过。历史路由缓存、子域和代理继续按各自账本与源码版本跟踪。 [当前三语 CSRF 实测](#lr06-response-and-session-followup) · [中间件排除](00-02/lr-02-routing.md#按类型排除路由中间件) |
| The Basics | `errors.md` | `the-basics/errors.md` | 三语全 63 个 Rust 示例已验 HTTP 异常、应用报告、映射、替身、异步渲染与会话回写。其他错误页与正式日志后端按专项复核。 [异常正文实测](#lr06-middleware-and-errors) · [响应头与应用异常](00-02/lr-02-routing.md#响应头构造与应用异常) |
| The Basics | `logging.md` | `the-basics/logging.md` | 三语 36 项 Windows 示例通过，覆盖文件、状态与请求上下文、异常来源、实际 UDP Syslog 和容器注册。Unix Datagram、Pail 及其他专项沿用已有证据。正式供应商按目标验收。 [三语消费者](#lr06-logging-examples) · [日志教程各批](logging-tutorial/README.md) |
| The Basics | `tracing.md` | `the-basics/logging.md` | 实际 HTTP、数据库、队列和 Artisan 已验框架跨度、错误及结束阶段。OTLP 本地消费者覆盖记录及跨进程任务关联，托管收集器和其他目标制品按各自条件核对。 [跨度与 OTLP](laravel-rust-v030-delta.md#日志与-otlp-输出) · [独立 Worker 观测](06-04/lr-04-queue-dispatch.md) |
| Frontend | `inertia.md` | `getting-started/frontend.md#inertia-pages` | 三语全部 33 个 Rust 片段有内核或广播消费者。默认 Blade、欢迎页、真实 Reverb 和 SSR 回退复用专项，最终平台组合随发布验收。 [前端示例](#lr06-inertia-guide-examples) · [Inertia 欢迎页](laravel-rust-v030-delta.md#inertia-欢迎页) |
| Frontend | `views.md` | `the-basics/views.md` | 三语全部 18 个 Rust 示例通过，真实 Blade HTTP 核对启动共享数据、请求覆盖与多应用隔离。具名片段、缺失和条件回退、子视图复用已有消费者。包视图和可选模板引擎的装配按路由账本核对。 [三语视图示例](#lr06-view-examples) · [视图片段](03-08/README.md#blade-片段) · [套件视图配置](00-02/lr-02-routing.md#应用与套件的视图配置) |
| Frontend | `templates.md` | `the-basics/blade.md` | OpenRust 默认使用 Blade。实际 HTTP 与 Artisan 已验布局、子视图、组件属性、默认转义、算术、模板错误和缓存。固定章节中的 MiniJinja 宏和过滤器按可选引擎及具体示例继续对照。 [布局栈](03-08/README.md#布局栈和单次渲染) · [Blade 算术与启动器](testing-rust.md#windows-rust-naming-encoding) |
| Frontend | `head.md` | `packages/head.md` | 实际 HTTP 在路由缓存前后渲染标题、描述和 canonical 链接。三语 Artisan 示例和 HTML 断言已验，Inertia 首屏、局部重载和标签去重有独立证据。 [路由与 Blade Head](00-02/lr-02-http-testing.md#路由配置与-blade-页面头部) · [Inertia 局部重载](00-02/lr-02-http-testing.md#inertia-head-标签与局部重载) |
| Digging Deeper | `broadcasting.md` | `digging-deeper/broadcasting.md` | 本机 Reverb 和 Pusher 协议消费者已验私有频道授权、无效订阅拒绝及 HTTP 批量发布。类型化事件验证路由键及驱动失败，SQLite Artisan Worker 验证发布重试。正式托管集群和组合制品按专项核对。 [频道授权](06-04/README.md#lr-0205-reverb-授权边界) · [发布批次](06-04/README.md#lr-0405-广播消息与发布批次) · [广播失败](06-04/lr-04-workflows.md#类型化广播条件及失败路径) |
| Digging Deeper | `cache.md` | `digging-deeper/cache.md` | 三语全部 60 个 Rust 示例通过。隔离 Redis 已验命令互斥，三库已验批量清理，三库和 Redis 通过 `flexible` 刷新。默认存储启动拒绝和故障切换分开记账。 [三语示例](#lr06-cache-and-validation) · [默认存储与真实驱动](06-04/lr-04-cache-native.md#default-cache-startup-check) |
| Digging Deeper | `tasks.md` | `digging-deeper/concurrency.md` | 实际 HTTP 已验并发上限、超时 504、错误取消、后台异常及关停拒绝。HTTP、Worker 和独立 Artisan 进程覆盖 Ticks 登记、运行和关停回调。阻塞任务与剩余平台继续按专项核对。 [并发与超时](06-04/lr-04-workflows.md#task-进程内并发与超时) · [后台任务](06-04/lr-04-workflows.md#task-后台任务) · [独立进程 Ticks](06-04/lr-04-workflows.md#worker-与长运行命令的-ticks) |
| Digging Deeper | `console.md` | `digging-deeper/artisan.md` | 独立 Artisan 已验命令注册、参数、交互、信号和退出状态，Windows 标准 Release 已验可选 Tinker。固定 Rust 章节的其余适用示例继续逐项核对。 [Artisan 教程消费者](artisan-tutorial/README.md) · [Windows Tinker](../plans/tinker-native-repl.md#windows-standard-release-lockfile) |
| Digging Deeper | `events.md` | `digging-deeper/events.md` | 三语全部 18 个 Rust 示例在框架容器、HTTP 和 Artisan 通过。生成源实际装配并注册，独立 Worker 和事务路径复用专项证据。 [事件正文实测](#lr06-event-examples) · [跨进程事件](06-04/lr-04-workflows.md) |
| Digging Deeper | `feature-flags.md` | `packages/pennant.md` | 实际 HTTP、Blade 与独立 Worker 已验类型化特性、作用域缓存和应用隔离。三库验证持久化及并发，外部存储验证排序去重的批量读取和缺值停用。最终功能组合按包账本接续。 [批量读取](pennant/README.md#external-feature-batch) · [包消费者](pennant/README.md#最终单包验收2026-11-21) |
| Digging Deeper | `filesystem.md` | `digging-deeper/filesystem.md` | 两个实际应用已验默认与具名盘的隔离、并发解析、旧句柄拒绝、签名上传及下载。Windows 实测本地盘和外部驱动边界，WSL2 实测自定义／读穿盘及失败报告。托管 S3 和最终部署按实际凭据与范围核对。 [磁盘归属与签名](03-01/README.md#storage-signed-disk-owner) · [自定义与读穿盘](06-04/lr-04-storage.md) |
| Digging Deeper | `http-client.md` | `digging-deeper/http-client.md` | 三语 27 个 Rust 片段的正文摘要与实际消费者记录一致。复用回环 HTTP、TLS、WebSocket，以及重试、文件上传和正文重放证据。正式 `wss://` 和扩展组合按部署范围验收。 [三语客户端正文](#lr06-http-client-examples) · [HTTP 开发回归](06-04/README.md#http-retry-condition-budget) |
| Digging Deeper | `packages.md` | `digging-deeper/packages.md` | 实际安装及 Artisan 已验按需启用、包发现、配置缓存、资源发布、重复安装和定制保留。单开与组合的驱动、Provider 和独立调用方按官方扩展记录复验。 [安装与扩展管理](00-03/init-full.md) · [生成项目的依赖边界](dependency-decoupling.md#rel-v01-5af36abe7-delivery-dependencies) |
| Digging Deeper | `processes.md` | `digging-deeper/processes.md` | 三语全部 24 个 Rust 片段在 Windows 与 Docker Linux 的适用环境运行。字面参数、PID、退出状态、空闲时限及 Artisan、HTTP 调用沿用专项，最终制品按平台复验。 [三语正文](#lr06-container-process-and-limiter-coverage) · [运行中进程](06-04/lr-04-workflows.md#原生-runningprocess-与-chunks) · [错误与时限](06-04/lr-04-workflows.md#原生-processresult-与错误类型) · [进程替身](06-04/lr-04-workflows.md#原生-processfake) |
| Digging Deeper | `queues.md` | `digging-deeper/queues.md` | 冻结候选 `5af36abe7` 两套 Linux 制品已验独立和常驻 Worker 消费、关停和恢复，轻量版另验 PostgreSQL 在途作业正常完成。各类型化派发、批次、重试及外部驱动按队列账本逐项核对。 [轻量制品](08-04/docker.md#rel-v01-5af36abe7-linux-default) · [完整制品](08-04/docker.md#rel-v01-5af36abe7-linux-full) |
| Digging Deeper | `rate-limiting.md` | `digging-deeper/rate-limiting.md` | 三语全部三个 Rust 片段通过回调、耗尽和恢复。真实 HTTP 及独立进程保留状态、响应头、命名策略及 Redis 并发配额证据。 [三语限流示例](#lr06-container-process-and-limiter-coverage) · [HTTP 验收](04-07/README.md#验收) · [认证属性额度](04-07/README.md#认证模型属性配额) · [Redis Cluster](04-07/README.md#redis-cluster-多额度与-04-07-整单元验收) |
| Digging Deeper | `scheduling.md` | `digging-deeper/scheduling.md` | 独立 Artisan 已验时区、频率、过滤、错误和继续执行。真实 Redis 跨进程通过同分钟选举、重叠锁、共享中断和关停，三语共同示例经编译并用 `schedule:list` 执行。类型化事件和包注册继续核对。 [调度消费者](06-05/README.md#验收) |
| Digging Deeper | `websockets.md` | `packages/reverb.md` | 实际 Artisan、WebSocket 和 Chrome 已验订阅、私有授权、定向投递与重连。两种本机 HTTPS/WSS 代理组合验证信任和拒绝，独立 Redis 验证双进程分发。正式证书和物理跨主机按部署条件验收。 [用户与定向投递](08-02/README.md#user-sign-in) · [HTTPS 和 WSS](08-02/README.md#nginx-tls-acceptance) |
| Digging Deeper | `workflows.md` | `digging-deeper/queues.md#workflow-orchestration` | 原生持久化工作流已实现。三库通过实际存储、独立 Worker 定时推进、唤醒确认丢失补派和重复通知回归。跨主机及最终交付组合待验。 [工作流恢复验收](06-04/lr-04-workflows.md#workflow-wakeup-acknowledgement) |
| Database | `database.md` | `database/getting-started.md` | 三语全部 Rust 片段通过三库及 Artisan。Windows 候选已用实际服务验收 MySQL 与 PostgreSQL 的连接、TLS、Artisan 建库和快照。SQL Server 通过 Windows 和 Linux 的 IPv6 TLS 登录、迁移账本读取及错误 CA 拒绝。生产拓扑按数据库账本核对。 [三语数据库入门](#lr06-database-guide-examples) · [两库消费者](rel-v01-msrv.md#rel-v01-5af36abe7-database-tls) · [SQL Server](rel-v01-msrv.md#rel-v01-5af36abe7-sqlsrv-tls) |
| Database | `queries.md` | `database/queries.md` | 三语全部 141 个 Rust 片段有消费者证据。五库通过适用的读取、绑定、条件、检索、写入和锁，SQL Server 另验绑定脱敏、普通查询、事务回滚及后续写入。 [三语读取与条件](#lr06-query-builder-read-examples) · [三语检索与写入](#lr06-query-builder-write-examples) · [SQL Server 查询与事务](02-04/README.md#schema-session-query-errors) |
| Database | `pagination.md` | `database/pagination.md` | 三语全部 45 个 Rust 示例已用 SQLite、HTTP 与 Blade 实测。三库链式普通、简易与游标分页沿用专项。 [三语分页示例](#lr06-pagination-and-providers) · [链式选页](02-04/README.md#lr-03-链式选页与类型化查询) · [分页整单元](05-06/README.md#05-06-整单元验收) |
| Database | `schema.md` | `database/migrations.md` | 三语 Schema、列及索引示例由 SQLite、MySQL、PostgreSQL、MariaDB 和 SQL Server 的适用方言执行。四库通过会话 SQL 错误诊断、脱敏及失败后继续使用。PostgreSQL 另验临时会话目录、永久表保护及在线索引。 [三语 Schema 示例](#lr06-migration-schema-guide-examples) · [Schema Builder](02-05/README.md#验收) · [四库会话](02-04/README.md#schema-session-query-errors) |
| Database | `migrations.md` | `database/migrations.md` | 三语迁移注册、快照、生产禁令和实际 Artisan 均有消费者。默认 Linux 制品验收 SQLite、MySQL、PostgreSQL 的迁移和应用关停恢复，完整 Windows 制品复验 94 条 MySQL 迁移。 [三语迁移运行](#lr06-migration-registration-and-execution) · [迁移命令](02-06/README.md#验收) · [轻量 Linux](08-04/docker.md#rel-v01-5af36abe7-linux-default) · [完整 Windows](extension-release-licenses.md#rel-v01-5af36abe7-windows-full-zip) |
| Database | `seeding.md` | `database/seeding.md` | 三语全部 18 个 Rust 片段有三库 Artisan 消费者证据，覆盖类式、编译期发现、具名连接、工厂和事件抑制。生成与运行命令沿用原证据。 [三语播种示例](#lr06-seeding-guide-examples) · [数据库填充](02-07/README.md#验收) |
| Database | `redis.md` | `database/redis.md` | 三语全部 15 个 Rust 与三个集群 JSON 片段有单机及三节点实际消费者。运行时连接、TTL、原始命令、事务、同槽键和独占订阅已验。脚本缓存、断连及实际回读证据继续复用；跨主机和正式部署按目标矩阵复验。 [三语 Redis 正文](#lr06-redis-and-console-testing-examples) · [原生消费者](02-04/README.md#redis-native-consumer-recovery) · [连接恢复](06-04/lr-04-cache-native.md#2026-12-18-redis-连接与集群) |
| Models | `models.md` | `eloquent/getting-started.md` | 三语全部 144 个 Rust 片段有实际消费者证据。三库覆盖模型声明、查询、写入、观察者与数据库 Worker。实际 HTTP 的单值读取和 SQL NULL、可重复排序的模型游标沿用专项证据。 [三语模型入门](#lr06-eloquent-getting-started-guide-examples) · [单值读取](telescope/README.md#model-value-callers) · [模型游标](02-04/README.md#model-cursor-order-fallback) |
| Models | `model-relationships.md` | `eloquent/relationships.md` | 三语全部 324 个 Rust 片段已通过三库消费者。覆盖具名及类型化关系、预加载、穿透和多态筛选、中间表写入与读取、关系游标、批处理和时间戳触碰。 [三语关系全章](#lr06-eloquent-relationships-guide-examples) · [中间表调用位置](telescope/README.md#typed-join-write-callers) |
| Models | `factories.md` | `eloquent/factories.md` | 三语全部 462 个 Rust 片段有三库消费者，覆盖定义、批量状态、具名和类型化多态、中间表、种子重放和区域格式。实际 Artisan 验证具名连接播种。三库实际 HTTP 的静默创建和异步延迟写入沿用专项。 [三语工厂全章](#lr06-eloquent-factories-guide-examples) · [工厂状态](telescope/README.md#factory-state-callers) · [延迟写入](telescope/README.md#factory-lazy-callers) |
| Models | `search.md` | `digging-deeper/search.md` | 实际 Meilisearch 和应用入口已验 Artisan 索引、导入、应用向量、Hugging Face 真模型语义分页、索引删除和 Worker。Typesense 与 Turbopuffer 按各自账本跟踪，OpenAI 与托管向量服务待授权。 [真实 Meilisearch](02-04/README.md#meilisearch-hugging-face-consumer) · [模型向量及同步](02-04/README.md#lr-03-数据库向量存储与排名) |
| Security | `authentication.md` | `security/authentication.md` | 已实测原生请求守卫、跨请求隔离、类型化提供器、密码从写库读取、当前设备保留及其他设备回收。真实外部登录仍按供应商范围验收。 [类型化用户与会话](rel-v01-msrv.md#rel-v01-5af36abe7-http) · [改密后主动回收](00-02/lr-02-authentication.md#密码更新后的会话主动回收) |
| Security | `authorization.md` | `security/authorization.md` | 真实 TCP、SQLite 和三语 Artisan 示例已验类型化策略、前置允许与拒绝、访客分派和动作回退。编译拒绝错误签名，Inertia 与 Sanctum 组合有独立消费者。更多能力组合按认证账本接续。 [策略与授权验证](00-02/lr-02-authentication.md#类型化策略属性与授权前置钩子) |
| Security | `verification.md` | `security/verification.md` | SQLite、MySQL 和隔离 SMTP 已实测实际链接、邮箱变更后旧签名拒绝、重复验证只发一次事件及验证后的身份。正式邮件供应商按部署条件继续核对。 [真实邮件与数据库](rel-v01-msrv.md#rel-v01-5af36abe7-startup-auth) |
| Security | `encryption.md` | `security/encryption.md` | 实际 HTTP 与 Artisan 已验请求加密器、跨应用隔离、无密钥错误和历史密钥轮换。SQLite 会话及 OAuth 回调的三库加密持久化有独立证据，模型列的其余组合按实现核对。 [请求加密器](00-02/lr-02-routing.md#请求级加密器) · [令牌持久化](02-04/README.md#lr-05-socialite-令牌加密持久化) |
| Security | `hashing.md` | `security/hashing.md` | 实际 HTTP 和 Artisan 验证哈希生成、校验、内置及自定义驱动，以及无效默认配置的启动拒绝。框架和应用消费者核对配置缓存，凭据迁移场景按认证账本接续。 [默认驱动和配置缓存](00-02/lr-01-macos-skeleton.md#hashing-default-driver-startup) |
| Security | `passwords.md` | `security/passwords.md` | 已实测 SMTP 收件回访、重置限流、并发令牌单次消费、自定义邮件，以及未登记账户的失败路径。其他后端和生产邮件按认证账本验收。 [真实邮件与数据库](rel-v01-msrv.md#rel-v01-5af36abe7-startup-auth) |
| Security | `social-login.md` | `packages/socialite.md` | 部分对应。原生授权、OIDC、测试替身及令牌加密已用 HTTP 消费者验收。 [LR-05 验收](02-04/README.md#lr-05-socialite-原生-oauth2-授权与回调) |
| Communication | `mail.md` | `digging-deeper/mail.md` | Mailpit、真实 Sendmail、HTTP 和 Artisan 已验传输、Blade 与 Markdown、附件、密送、双 MIME、发送事件和替身。正式账户与类型化工厂的其他入口继续核对。 [邮件与通知整单元](06-06/README.md#06-06-整单元验收) |
| Communication | `notifications.md` | `digging-deeper/notifications.md` | HTTP、MySQL 和独立 Artisan Worker 已验按需发送、数据库通知、本地化、广播、跳过和失败。MySQL 与 Redis 已验队列提交、回滚、重试，HTTP 和 Artisan 已验替身隔离。剩余类型化渠道和逐收件人选择按各自记录核对。 [邮件与通知整单元](06-06/README.md#06-06-整单元验收) |
| Communication | `slack.md` | `digging-deeper/notifications.md#slack-notifications` | 部分对应。实际 HTTP 协议夹具及 MySQL、Redis 独立 Worker 已验路由优先级、加密令牌和重试。按钮、确认框与选择器按专项测试记录核对；安装授权和真实工作区验收待外部条件。 [Slack 消费者](06-06/README.md#slack-bot-api-通知与-block-kit) |
| Communication | `sms.md` | `digging-deeper/sms.md` | 实际 HTTP、独立 SQLite Worker 和本机供应商协议夹具已验发送方优先级、非法号码、替身隔离、加密入队与失败重投。真实供应商账户待验。 [短信消费者](06-06/README.md#lr-04-原生短信发送方默认值与应用上下文) |
| Utilities | `time.md` | `digging-deeper/helpers.md#dates-and-intervals`、`the-basics/blade.md#date-helpers` | Rust 适配。原生 UTC 时钟、Jiff 导出、Prelude 的 `ToSpan`、`Dates`、`ExactDuration`、`Moment`、应用时间位移及模板日期辅助入口已通过 HTTP、旧测试时钟回归和三语检查。原生队列延迟通过三库，其余时间参数待核对。 [时钟验收](07-01/README.md#lr-04-原生-utc-时钟) |
| Utilities | `lottery.md` | `digging-deeper/helpers.md#lottery`、`packages/pennant.md#typed-flags` | 原生布尔抽样、应用级测试控制和固定 feature flag 消费者通过 HTTP、三库与三语验收，macOS 本机复验待执行。 [LR-04 抽样验收](07-01/README.md#lr-04-应用级概率抽样) |
| Utilities | `strings.md` | `digging-deeper/strings.md` | 实际 HTTP 处理器和六组 Cargo 目标已验 Prelude 的转写、缩写、词形与换行，包含多语、重复空白及边界。所有辅助方法和标识符入口按各自示例继续核对。 [原生字符串消费者](laravel-rust-v030-delta.md#原生字符串的缩写与换行) |
| Testing | `testing.md` | `testing/getting-started.md`、`testing/http-tests.md`、`testing/console-tests.md`、`testing/database-testing.md`、`testing/mocking.md` | 三语五个测试章节合计 144 个 Rust 片段有实际消费者证据。覆盖原生并行、生成测试、Artisan 交互、HTTP、Inertia、隔离三库、托管库恢复、替换服务与测试时钟。各平台组合按专项复验。 [测试入门](#lr06-testing-getting-started-examples) · [控制台](#lr06-redis-and-console-testing-examples) · [HTTP 测试](#lr06-http-testing-guide-examples) · [数据库与替身](#lr06-database-testing-and-mocking) |

2026-12-27 对照固定 v0.3.0 的安装、部署、Console、分页、Schema、迁移和填充章节，将已有的实际消费者证据补入对应行。配置、生命周期、容器、中间件、请求、验证、响应、URL 和认证的已验范围来自 `5af36abe7` 的 Windows 启动与 HTTP 回归。各记录保留实际源码、工具链及数据库范围，固定章节的其余适用示例和发布组合继续核对。 [候选 HTTP 消费者](rel-v01-msrv.md#rel-v01-5af36abe7-http) · [固定文档目录](https://github.com/laravel/rust-framework/tree/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs)

2026-12-27 从固定 v0.3.0 源码核对 Cache、Events、Queues、Task Scheduling、Redis、Mail、Notifications、Slack 和 SMS 九章的内容范围，并补入已通过的实际消费者。Linux 队列制品证据来自 `5af36abe7`，其他条目使用各自账本的源码与环境。逐章剩余示例、类型化入口及正式供应商范围继续核对。 [固定文档目录](https://github.com/laravel/rust-framework/tree/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs)

2026-12-27 核对固定 v0.3.0 的 Database、Query Builder、Schema Builder、Migrations、Models、Model Relationships、Factories 和 Search 八章，将实际消费者写入三语映射。新证据来自 Schema 会话修复 `afe097d2c` 和 Meilisearch 真模型 `f9a6747bd`，其余引用保留各自已验证的源码与平台范围。 [固定文档目录](https://github.com/laravel/rust-framework/tree/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs)

2026-12-28 核对固定 v0.3.0 的 Routing、Handlers、Session、Cookies、CSRF Protection 和 Error Handling 六章。按实际 HTTP、独立 Artisan、数据库会话与测试客户端的已验范围记录对应行为，保留各消费者原有源码和平台范围。剩余参数和部署行为按各专项接续。 [固定文档目录](https://github.com/laravel/rust-framework/tree/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs)

2026-12-28 核对固定 v0.3.0 的 Context、Views、Templates、Head Metadata、Broadcasting、Concurrency and Tasks、File Storage、Processes 八章。按实际 App、HTTP、Artisan、Worker 或子进程记录已验证契约，保留模板引擎、托管广播、对象存储和目标制品的各自条件。 [固定文档目录](https://github.com/laravel/rust-framework/tree/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs)

2026-12-28 核对 Development、Directory Structure、Logging、Tracing、Feature Flags、Package Development、Rate Limiting、WebSockets、Authorization、Encryption、Hashing 和 Strings 十二章。记录安装器、HTTP、Artisan、Redis、Worker 和部署夹具的适用证据，逐项保留独立平台、外部权限和未核示例的边界。 [固定文档目录](https://github.com/laravel/rust-framework/tree/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs)

2026-12-28 从固定索引重新读取 68 个章节，逐项核对顺序、三语文档路径、正文锚点及本地消费者证据。222 个三语目标和 113 条证据链接通过。此次核查复用各批实际运行结果，剩余示例和目标部署按各行的消费者范围接续。日志 `target/tmp/lr06-remaining-chapters/index-final.log`。 [固定章节索引](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/documentation.md)

## 首发三语站点复验

2026-12-17，在 `304778dff` 上通过构建守卫 `rel-v01-docs-main` 运行文档构建、`check_browser.mjs` 与 `check_scope.mjs`。三语各 117 个导航章节及 119 个 Markdown 文件通过内容检查。`/` 和 `/docs/` 下的桌面与移动端共 12 组通过，每个挂载路径均逐章渲染并验证 6,705 个正文到导航章节的锚点链接。此批覆盖最新的完整预设部署说明。最终候选及逐章消费者证据继续按 P0-11 验收。
