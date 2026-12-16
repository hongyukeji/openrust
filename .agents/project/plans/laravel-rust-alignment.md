# Laravel Rust 对齐开发方案

2026-12-10 起优先处理 v0.3.0 框架、骨架及 0.x 固定修复点的差异。先推进 LR-02 的 HTTP、路由、会话与认证，同时盘点 LR-01／LR-03 的模块级迁移和统一数据库接口。随后核对 LR-04 的队列、工作流和模板，更新 LR-06 的 Upgrading 章节，沿各项依赖完成原范围与 REL-V01。 [固定版本](laravel-rebuild-baseline.md) · [逐提交账本](../audits/laravel-rust-v030-delta.md)

2026-12-02 核对 OpenRust `24b74d4c597f11bfeecfe14f04d91bbdf2815431`、Laravel Rust 应用骨架 v0.1.2 与框架 v0.1.3。具体提交与 PHP 补充版本见[固定上游版本](laravel-rebuild-baseline.md)。本轮核对了上游目录、公开模块与 feature、本地装配入口、根 Cargo feature 及最新交接。下表给出工程起点与已有证据。具体接口是否等价、哪些需要开发，由相应批次按所属类型、实际消费者和测试逐项裁决。

固定上游源码与当前 OpenRust 支持的最低 Rust 版本分别为 1.99 和 1.95。借鉴上游时按本仓 `rust-version` 验证。遇到依赖或语言能力差异，记录约束与可验证的 Rust 适配方案。参见[项目规范](../conventions.md#上游参考)和[验收清单](../conventions.md#验收清单)。

## 核心功能首轮核对

日常开发和首轮本机验收使用 macOS。生产验收使用 Linux 64 位，Windows 原生实测留到发布阶段。已有 Windows x64 结果按原快照保留。受影响的本地契约、消费者验收和后续装配差异见 [LR-01 健康检查路由](../audits/00-02/lr-01-health-routing.md)。

| 顺序 | 范围 | 上游入口与本地接手点 | 交付验收 |
| --- | --- | --- | --- |
| LR-01 | 骨架、配置、装配、容器、包发现、启动和 Console | 上游 `rust/src/app.rs` 与 `foundation::ApplicationBuilder` 的 `with_routing` 接收配置闭包，本地骨架使用 `with_routing_config`，构建器也支持按值传入 `Routing`。对照迁移／Schema 装配、Web／API／频道、Provider 注册、请求生命周期、Prelude 和 Console 命令注册。沿用现有 `install:init`／`install:full`、包发现和独立制品。 | 新建应用、默认关闭可选扩展、显式启用与发布资源，实测 HTTP `/up`、命令帮助与退出码、配置缓存、迁移和关停。对既有入口差异记录兼容裁决。 |
| LR-02 | HTTP、认证、验证与测试支持 | 对照上游 `routing`、`http`、`auth`、`validation`、`testing::TestResponse`。本地路由、控制器、请求响应、Cookie、Session、CSRF、URL、权限和测试入口已存在。优先逐项核对参数绑定与重定向、验证错误和 `TestResponse` 断言。上游 `assert_redirect_to_route` 使用 handler 与路由参数，应核对实际签名与行为差异。 | 用实际应用和独立消费者验证 HTTP 正反例、身份与会话隔离、验证／JSON／Cookie／重定向断言，与入门认证和控制器已有回归交叉验证。 |
| LR-03 | 数据库、Redis、模型和搜索 | 上游 `db`、`model`、`pagination`、`redis` 与模型宏对应本地 `database`、`pagination`、`redis`，以及应用模型、Repository 和 Service。优先核对 Query、Schema、事务、迁移、种子、模型关系／工厂／类型映射、分页。上游 `search` 走数据库模型索引并导出 `Document`，与 Scout 一并裁决。 | 从公开 Query、Schema 和模型入口验证 SQL、真实事务／锁、模型关系／持久化、分页、迁移回滚及搜索索引。按受影响驱动覆盖三库及 Redis，保留业务分层。 |
| LR-04 | 应用服务、异步执行和渲染 | 对照 `cache`、`storage`、`event`、`queue`、`schedule`、`broadcast`、邮件／通知／Slack／SMS、客户端／进程／任务、哈希／加密、日期／字符串／Lottery、错误／日志／Tracing、视图／模板。对上游有单独入口的 `context`、`task`、`workflow`、`inertia`、`head` 优先做职责与消费者映射。本地 Context 在日志和容器已有相关类型，工作流与前端入口仍需追踪对应实现。 | 实测缓存和存储驱动、事件事务边界、独立 Worker／Scheduler、重试与失败恢复、应用和任务上下文隔离、渲染与错误传播。工作流查持久化、暂停恢复和重复执行，前端查视图响应与协议。 |
| LR-05 | 可选扩展与上游能力交叉核对 | 按下表先处理 Reverb、搜索、功能开关、社交登录四组交叉入口，再收口已有专项。涉及框架公共接口时纳入对应核心批次。 | 每个包核对默认关闭、feature 单独及组合启用、包发现、配置／迁移资源和实际消费者，验证与核心入口共享的状态和配置。 |
| LR-06 | 三语入口与最终交付 | 以固定框架 `docs/documentation.md` 的 68 个章节入口逐章建立现有三语页面对应关系，补入 Upgrading，按已验证的契约更新教程和发布配置。 | 实际运行涉及的教程入口和生成模板，三语检查、站点构建及链接通过。核心和可选组合固定 SHA 后进入 REL-V01，外部条件按待办逐项记录。 |

## 可选扩展首轮核对

本地根清单共 29 个 feature，包含交付模式 `standalone` 和 28 个带功能的 feature。按根清单及工作区成员区分可选入口与内部实现。Sanctum 由框架 feature 启用，Passkeys 按 Fortify 消费链核对，Blade 编译器、包发现和路由宏随相应核心入口验收。

| 上游关系 | 本地范围 | 接手重点 |
| --- | --- | --- |
| 直接对照 Rust | Reverb、Scout、Pennant、Socialite | 上游 `reverb` feature、`search` feature、`feature` 模块、`auth::social` 模块分别对应起点。Reverb 复用签名频道和两节点 Redis 证据，核对启动、鉴权及协议。Scout 核对模型绑定、数据库引擎及索引更新。Pennant 核对作用域、默认值、缓存隔离和测试替身。Socialite 核对 redirect／callback、state、用户资料和 fake，保留各自驱动、授权协议与兼容边界。 |
| Rust 对照集成点，专项或协议补充业务契约 | Sanctum、Fortify、Passport、OIDC、Pail、Tinker、Horizon、Pulse、Telescope、Chat、New Relic | 认证从上游 `auth`、会话、授权及路由核对集成。Console、Tracing、队列、WebSocket 按对应 Rust 入口核对。Tinker 从最新已提交实现接续标准 Windows Release 和正式应用适配入口。观测按 Pulse Recorder／Livewire、Telescope Watcher 余项和 Horizon 发布复验接续。 |
| Rust 对照通用设施，保留已确认的专项 | Settings、Localization Database、Translate、AI、AI Gateway、Content Moderation、Pay、Web3、EVM Wallet Vanity、Webhook Client、Webhook Server、Cashier、Activitylog | 先核对 Rust 的包开发、配置、容器、HTTP、数据库／模型、事件和队列，再使用对应 PHP 补充、协议或供应商契约。优先收口 Webhook 可靠接收，再做内容审核回调联调。E07 沿现有账本收口 SDK 和网关；其余按既有本地证据及发布边界处理。 |

## 执行与关闭条件

1. 按 LR-01 至 LR-06 推进。依赖明确的公开接口先固定，其他互不冲突的批次可以推进。以[待办](../todo.md)认领，已有负责人按最新交接接续。接手时记录 OpenRust SHA、上游固定提交、目标 feature 与实际平台。
2. 从上游公开类型、宏、trait、文档及测试建立对应项，并从本地公开导入和实际调用链复核。每项写明上游路径、调用契约、实际本地入口、状态、影响及验收依据。使用已有主题账本。状态使用待核对、缺实现、待验收、已验收、Rust 适配、项目扩展、外部阻塞等明确结论。Rust 未定义的行为再核对 PHP 或已确认的独立契约。已有回归证据按其原提交复用，受影响行为重新验证。
3. 按功能簇冲刺。先完成该簇确认的缺口、回归用例和三语更新，在提交前集中运行相关测试与验收，包括适用的 HTTP、Artisan、Worker 或扩展消费者。使用项目构建守卫和项目内目录，按[验收清单](../conventions.md#验收清单)选取检查。核对改动归属并保留协作者的在途改动。验收通过后，按用户对本轮 Laravel Rust 对齐冲刺的授权，每簇单独提交并推送，随后推进下一簇。在对应账本、[待办](../todo.md)及[当前交接](../current.md)记录测试命令、结果、剩余项、提交号和推送结果。
4. 本地可处理的确认缺口和可执行的验收全部闭合后，逐簇核对所有承诺范围都有裁决与证据。遇到真实账号、目标设备、外部上游更新或兼容裁决等待，登记缺什么、由谁处理、何时恢复，然后继续所有可执行项。固定最终组合后按 REL-V01 复验。生产发布与部署按项目 Git 及发布授权执行。

## 旧方案归档

旧 PHP 优先的全仓对齐方案与候选数据已从工作树移除。两份原件固定在 Git 提交 `24b74d4c597f11bfeecfe14f04d91bbdf2815431`，可按以下命令读取。部分验收、用户已确认的扩展需求和复用线索仍可追溯。历史候选数量与状态只对应当时快照。

```sh
git show 24b74d4c597f11bfeecfe14f04d91bbdf2815431:.agents/project/plans/framework-parity-remediation-2026-11-22.md
git show 24b74d4c597f11bfeecfe14f04d91bbdf2815431:.agents/project/plans/framework-parity-data-2026-11-22.json
```

原[正式版分批计划](archive/laravel-php-delivery.md)和[PHP 文档交付对照](laravel-docs-delivery-map.md)作为历史交付索引，保留编号、已有专项契约和既有验收链接。独立专项仍按已确认目标维护，框架集成按本方案核对。
