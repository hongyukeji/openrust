# 固定 Laravel Rust 文档入口初步对照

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

对照[框架 v0.1.3 的固定章节索引](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/docs/documentation.md)，核对 67 个入口及 OpenRust 三语导航。此表登记页面，契约由 LR-01 至 LR-06 按实际消费者验收。部分对应涵盖合并章节、原生适配和可选包。Inertia 与 Workflows 现有页面记录支持缺口。Prelude 已新增部分对应页。

初次核对时，对应页待逐项验收 49 项、部分对应 15 项、待定位对应页 2 项、记录缺口 1 项。初次重排保持原有页面链接和引用次数。VitePress 构建、两种站点前缀下的三语桌面／移动浏览器和全部导航页面检查通过，见 `target/tmp/lr01-p0-macos/nav-check/verification.log`。Prelude 的后续验收见[默认骨架](00-02/lr-01-macos-skeleton.md)。

在 OpenRust `f3ac24f2e` 对照固定 Laravel Rust `7837d40d8508957fd0e48a25d0087c851095fcc9` 的索引顺序和实际 HTML。67 个上游章节对应每语 71 个页面或锚点，三语均可到达。对正文链接扩大检查后，复现繁中配置页使用 `#配置語言`，目标页面实际标题生成 `#設定語言`。三语正文统一使用显式 `#configuring-the-locale`，保存两种中文既有片段。浏览器 scope 检查新增正文导航章节片段验证，旧站点实际失败并报告来源与目标。 [繁中配置页](../../../docs/zh-Hant/getting-started/configuration.md) · [浏览器验收脚本](../../../docs/tests/check_scope.mjs)

Windows／Node 24.15.0 的 `npm --prefix docs run build` 通过。静态 HTML 扫描在 354 份页面中验证 6,522 条站内片段引用，缺失目标为零。Chrome 158 在 `/` 与 `/docs/` 运行 `node docs/tests/check_scope.mjs`，三语各 117 章实际渲染，每个前缀验证 6,156 条正文片段引用。定向浏览器探针另行点击三语配置页链接，验证标题及两个中文兼容片段。日志和文档快照位于 `target/tmp/lr06-navigation/`。

框架 v0.3.0 在 67 个历史入口之外新增 Upgrading，共 68 个入口。三语在 Installation 后展示升级指南，继续使用原有页面地址。新增入口通过 Windows Chrome 定向验收，原章节的契约继续逐批核对。 [固定章节索引](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/documentation.md)

| 固定上游分组 | 固定上游入口 | 三语对应页面 | 当前状态 |
| --- | --- | --- | --- |
| Getting Started | `installation.md` | `getting-started/installation.md` | 对应页待逐项验收 |
| Getting Started | `upgrading.md` | `prologue/upgrade.md` | v0.3.0 新增入口，[三语升级指南和骨架技能](laravel-rust-v030-delta.md#三语升级指南和骨架技能) |
| Getting Started | `development.md` | `digging-deeper/artisan.md#the-dev-command` | 部分对应 |
| Getting Started | `configuration.md` | `getting-started/configuration.md` | 对应页待逐项验收 |
| Getting Started | `structure.md` | `getting-started/structure.md` | 对应页待逐项验收 |
| Getting Started | `prelude.md` | `getting-started/prelude.md` | 部分对应，应用和测试导入已实际验收 |
| Getting Started | `deployment.md` | `getting-started/deployment.md` | 对应页待逐项验收 |
| Architecture Concepts | `lifecycle.md` | `architecture-concepts/lifecycle.md` | 对应页待逐项验收 |
| Architecture Concepts | `container.md` | `architecture-concepts/container.md` | 对应页待逐项验收 |
| Architecture Concepts | `context.md` | `digging-deeper/context.md` | 对应页待逐项验收 |
| The Basics | `routing.md` | `the-basics/routing.md` | 对应页待逐项验收 |
| The Basics | `handlers.md` | `the-basics/controllers.md` | 部分对应 |
| The Basics | `middleware.md` | `the-basics/middleware.md` | 对应页待逐项验收 |
| The Basics | `requests.md` | `the-basics/requests.md` | 对应页待逐项验收 |
| The Basics | `validation.md` | `the-basics/validation.md` | 对应页待逐项验收 |
| The Basics | `responses.md` | `the-basics/responses.md` | 对应页待逐项验收 |
| The Basics | `urls.md` | `the-basics/urls.md` | 对应页待逐项验收 |
| The Basics | `session.md` | `the-basics/session.md` | 对应页待逐项验收 |
| The Basics | `cookies.md` | `the-basics/requests.md#cookies` | 部分对应 |
| The Basics | `csrf.md` | `the-basics/csrf.md` | 对应页待逐项验收 |
| The Basics | `errors.md` | `the-basics/errors.md` | 对应页待逐项验收 |
| The Basics | `logging.md` | `the-basics/logging.md` | 对应页待逐项验收 |
| The Basics | `tracing.md` | `the-basics/logging.md` | 部分对应 |
| Frontend | `inertia.md` | `getting-started/frontend.md` | 记录缺口 |
| Frontend | `views.md` | `the-basics/views.md` | 对应页待逐项验收 |
| Frontend | `templates.md` | `the-basics/blade.md` | 部分对应 |
| Frontend | `head.md` | `packages/head.md` | 部分对应 |
| Digging Deeper | `broadcasting.md` | `digging-deeper/broadcasting.md` | 对应页待逐项验收 |
| Digging Deeper | `cache.md` | `digging-deeper/cache.md` | 对应页待逐项验收 |
| Digging Deeper | `tasks.md` | `digging-deeper/concurrency.md` | 部分对应 |
| Digging Deeper | `console.md` | `digging-deeper/artisan.md` | 对应页待逐项验收 |
| Digging Deeper | `events.md` | `digging-deeper/events.md` | 对应页待逐项验收 |
| Digging Deeper | `feature-flags.md` | `packages/pennant.md` | 部分对应 |
| Digging Deeper | `filesystem.md` | `digging-deeper/filesystem.md` | 对应页待逐项验收 |
| Digging Deeper | `http-client.md` | `digging-deeper/http-client.md` | 对应页待逐项验收 |
| Digging Deeper | `packages.md` | `digging-deeper/packages.md` | 对应页待逐项验收 |
| Digging Deeper | `processes.md` | `digging-deeper/processes.md` | 对应页待逐项验收 |
| Digging Deeper | `queues.md` | `digging-deeper/queues.md` | 对应页待逐项验收 |
| Digging Deeper | `rate-limiting.md` | `digging-deeper/rate-limiting.md` | 对应页待逐项验收 |
| Digging Deeper | `scheduling.md` | `digging-deeper/scheduling.md` | 对应页待逐项验收 |
| Digging Deeper | `websockets.md` | `packages/reverb.md` | 部分对应 |
| Digging Deeper | `workflows.md` | `digging-deeper/queues.md#workflow-orchestration` | 记录缺口。可复用任务链、批次及 Scheduler，持久化 Workflow 契约待实现。 [LR-04 账本](06-04/lr-04-workflows.md) |
| Database | `database.md` | `database/getting-started.md` | 对应页待逐项验收 |
| Database | `queries.md` | `database/queries.md` | 对应页待逐项验收 |
| Database | `pagination.md` | `database/pagination.md` | 对应页待逐项验收 |
| Database | `schema.md` | `database/migrations.md` | 部分对应 |
| Database | `migrations.md` | `database/migrations.md` | 对应页待逐项验收 |
| Database | `seeding.md` | `database/seeding.md` | 对应页待逐项验收 |
| Database | `redis.md` | `database/redis.md` | 对应页待逐项验收 |
| Models | `models.md` | `eloquent/getting-started.md` | 对应页待逐项验收 |
| Models | `model-relationships.md` | `eloquent/relationships.md` | 对应页待逐项验收 |
| Models | `factories.md` | `eloquent/factories.md` | 对应页待逐项验收 |
| Models | `search.md` | `digging-deeper/search.md` | 部分对应 |
| Security | `authentication.md` | `security/authentication.md` | 对应页待逐项验收 |
| Security | `authorization.md` | `security/authorization.md` | 对应页待逐项验收 |
| Security | `verification.md` | `security/verification.md` | 对应页待逐项验收 |
| Security | `encryption.md` | `security/encryption.md` | 对应页待逐项验收 |
| Security | `hashing.md` | `security/hashing.md` | 对应页待逐项验收 |
| Security | `passwords.md` | `security/passwords.md` | 对应页待逐项验收 |
| Security | `social-login.md` | `packages/socialite.md` | 部分对应。原生授权、OIDC、测试替身及令牌加密已用 HTTP 消费者验收。 [LR-05 验收](02-04/README.md#lr-05-socialite-原生-oauth2-授权与回调) |
| Communication | `mail.md` | `digging-deeper/mail.md` | 对应页待逐项验收 |
| Communication | `notifications.md` | `digging-deeper/notifications.md` | 对应页待逐项验收 |
| Communication | `slack.md` | `digging-deeper/notifications.md#slack-notifications` | 部分对应 |
| Communication | `sms.md` | `digging-deeper/sms.md` | 对应页待逐项验收 |
| Utilities | `time.md` | `digging-deeper/helpers.md#dates-and-intervals`、`the-basics/blade.md#date-helpers` | Rust 适配。原生 UTC 时钟、Jiff 导出、Prelude 的 `ToSpan`、`Dates`、`ExactDuration`、`Moment`、应用时间位移及模板日期辅助入口已通过 HTTP、旧测试时钟回归和三语检查。原生队列延迟通过三库，其余时间参数待核对。 [时钟验收](07-01/README.md#lr-04-原生-utc-时钟) |
| Utilities | `lottery.md` | `digging-deeper/helpers.md#lottery`、`packages/pennant.md#typed-flags` | 原生布尔抽样、应用级测试控制和固定 feature flag 消费者通过 HTTP、三库与三语验收，macOS 本机复验待执行。 [LR-04 抽样验收](07-01/README.md#lr-04-应用级概率抽样) |
| Utilities | `strings.md` | `digging-deeper/strings.md` | 对应页待逐项验收 |
| Testing | `testing.md` | `testing/getting-started.md`、`testing/http-tests.md`、`testing/console-tests.md`、`testing/database-testing.md`、`testing/mocking.md` | 部分对应。服务替换启动顺序和测试时钟仍有差异。 [LR-02 账本](00-02/lr-02-http-testing.md#测试服务替换与应用时钟) |

## 首发三语站点复验

2026-12-17，在 `304778dff` 上通过构建守卫 `rel-v01-docs-main` 运行文档构建、`check_browser.mjs` 与 `check_scope.mjs`。三语各 117 个导航章节及 119 个 Markdown 文件通过内容检查。`/` 和 `/docs/` 下的桌面与移动端共 12 组通过，每个挂载路径均逐章渲染并验证 6,705 个正文到导航章节的锚点链接。此批覆盖最新的完整预设部署说明。最终候选及逐章消费者证据继续按 P0-11 验收。
