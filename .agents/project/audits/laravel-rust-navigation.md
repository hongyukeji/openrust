# 固定 Laravel Rust 文档入口初步对照

对照[框架 v0.1.3 的固定章节索引](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/docs/documentation.md)，核对 67 个入口及 OpenRust 三语导航。此表登记页面，契约由 LR-01 至 LR-06 按实际消费者验收。部分对应涵盖合并章节、原生适配和可选包。Inertia 与 Workflows 现有页面记录支持缺口。Prelude 已新增部分对应页。

初次核对时，对应页待逐项验收 49 项、部分对应 15 项、待定位对应页 2 项、记录缺口 1 项。初次重排保持原有页面链接和引用次数。VitePress 构建、两种站点前缀下的三语桌面／移动浏览器和全部导航页面检查通过，见 `target/tmp/lr01-p0-macos/nav-check/verification.log`。Prelude 的后续验收见[默认骨架](00-02/lr-01-macos-skeleton.md)。

| 固定上游分组 | 固定上游入口 | 三语对应页面 | 当前状态 |
| --- | --- | --- | --- |
| Getting Started | `installation.md` | `getting-started/installation.md` | 对应页待逐项验收 |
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
| Security | `social-login.md` | `packages/socialite.md` | 部分对应 |
| Communication | `mail.md` | `digging-deeper/mail.md` | 对应页待逐项验收 |
| Communication | `notifications.md` | `digging-deeper/notifications.md` | 对应页待逐项验收 |
| Communication | `slack.md` | `digging-deeper/notifications.md#slack-notifications` | 部分对应 |
| Communication | `sms.md` | `digging-deeper/sms.md` | 对应页待逐项验收 |
| Utilities | `time.md` | `digging-deeper/helpers.md#dates-and-intervals` | 部分对应 |
| Utilities | `lottery.md` | `digging-deeper/helpers.md` | 部分对应 |
| Utilities | `strings.md` | `digging-deeper/strings.md` | 对应页待逐项验收 |
| Testing | `testing.md` | `testing/getting-started.md`、`testing/http-tests.md`、`testing/console-tests.md`、`testing/database-testing.md`、`testing/mocking.md` | 部分对应。服务替换启动顺序和测试时钟仍有差异。 [LR-02 账本](00-02/lr-02-http-testing.md#测试服务替换与应用时钟) |
