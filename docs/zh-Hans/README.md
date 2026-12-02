# 文档

[概览](index.md)

OpenRust 提供应用骨架和框架源码，两者均优先对齐官方 Laravel Rust。Laravel PHP 用于补充 Rust 上游未覆盖或未明确定义的部分。 [Laravel Rust](https://laravel.com/rust/docs) · [Laravel PHP](https://laravel.com/docs)

<!-- Laravel Rust v0.1.3 navigation baseline 7837d40d8508957fd0e48a25d0087c851095fcc9 -->

## 入门指南

- [安装](getting-started/installation.md)
- [配置](getting-started/configuration.md)
- [目录结构](getting-started/structure.md)
- [常用导入](getting-started/prelude.md)
- [部署](getting-started/deployment.md)
- [智能体辅助开发](getting-started/ai.md)
- [入门套件](getting-started/starter-kits.md)

## 核心架构

- [请求生命周期](architecture-concepts/lifecycle.md)
- [服务容器](architecture-concepts/container.md)
- [上下文](digging-deeper/context.md)
- [服务提供者](architecture-concepts/providers.md)
- [门面（Facades）](architecture-concepts/facades.md)

## 基础功能

- [路由](the-basics/routing.md)
- [控制器](the-basics/controllers.md)
- [中间件](the-basics/middleware.md)
- [请求](the-basics/requests.md)
- [数据验证](the-basics/validation.md)
- [响应](the-basics/responses.md)
- [URL 生成](the-basics/urls.md)
- [会话](the-basics/session.md)
- [CSRF 保护](the-basics/csrf.md)
- [错误处理](the-basics/errors.md)
- [日志](the-basics/logging.md)

## 前端

- [前端](getting-started/frontend.md)
- [视图](the-basics/views.md)
- [模板（Blade）](the-basics/blade.md)
- [页面元数据](packages/head.md)
- [资源打包](the-basics/vite.md)

## 进阶功能

- [事件广播](digging-deeper/broadcasting.md)
- [缓存系统](digging-deeper/cache.md)
- [并发与任务](digging-deeper/concurrency.md)
- [Artisan 命令行](digging-deeper/artisan.md)
- [事件系统](digging-deeper/events.md)
- [功能开关（Pennant）](packages/pennant.md)
- [文件存储](digging-deeper/filesystem.md)
- [HTTP 客户端](digging-deeper/http-client.md)
- [扩展包开发](digging-deeper/packages.md)
- [进程管理](digging-deeper/processes.md)
- [队列](digging-deeper/queues.md)
- [请求限流](digging-deeper/rate-limiting.md)
- [任务调度](digging-deeper/scheduling.md)
- [WebSocket（Reverb）](packages/reverb.md)
- [契约](digging-deeper/contracts.md)
- [图像](digging-deeper/images.md)
- [本地化](digging-deeper/localization.md)
- [gRPC 服务（扩展）](digging-deeper/grpc.md)

## 数据库

- [数据库入门](database/getting-started.md)
- [查询构造器](database/queries.md)
- [分页](database/pagination.md)
- [数据库迁移](database/migrations.md)
- [数据填充](database/seeding.md)
- [Redis 连接](database/redis.md)
- [MongoDB 集成](database/mongodb.md)

## 模型

- [Eloquent 快速入门](eloquent/getting-started.md)
- [模型关联](eloquent/relationships.md)
- [模型工厂](eloquent/factories.md)
- [全文搜索](digging-deeper/search.md)
- [Eloquent 集合](eloquent/collections.md)
- [属性修改器与类型转换](eloquent/mutators.md)
- [API 资源](eloquent/resources.md)
- [序列化](eloquent/serialization.md)

## 安全

- [用户认证](security/authentication.md)
- [用户授权](security/authorization.md)
- [邮箱验证](security/verification.md)
- [加密](security/encryption.md)
- [哈希](security/hashing.md)
- [密码重置](security/passwords.md)
- [社交登录（Socialite）](packages/socialite.md)

## 通信

- [发送邮件](digging-deeper/mail.md)
- [消息通知](digging-deeper/notifications.md)
- [短信](digging-deeper/sms.md)

## 工具函数

- [辅助函数](digging-deeper/helpers.md)
- [字符串操作](digging-deeper/strings.md)
- [集合](digging-deeper/collections.md)

## 测试

- [测试入门](testing/getting-started.md)
- [HTTP 测试](testing/http-tests.md)
- [命令行测试](testing/console-tests.md)
- [浏览器测试](packages/dusk.md)
- [数据库测试](testing/database-testing.md)
- [测试替身](testing/mocking.md)

## AI

- [AI 软件开发工具包（SDK）](ai/ai-sdk.md)
- [模型上下文协议（MCP）](ai/mcp.md)
- [Boost 智能体开发工具](ai/boost.md)

## 软件包与扩展

- [Cashier（Stripe）](packages/billing.md)
- [Cashier（Paddle）](packages/cashier-paddle.md)
- [Dusk 浏览器自动化测试](packages/dusk.md)
- [Envoy 远程任务执行](packages/envoy.md)
- [Fortify 身份认证](packages/fortify.md)
- [Folio 基于文件的页面路由](packages/folio.md)
- [Homestead 虚拟机开发环境](packages/homestead.md)
- [Horizon Redis 队列监控](packages/horizon.md)
- [Mix 前端资源打包](packages/mix.md)
- [Octane 应用性能加速](packages/octane.md)
- [Passport OAuth 2.0 授权](packages/passport.md)
- [Pint 代码格式化](packages/pint.md)
- [Precognition 实时表单验证](packages/precognition.md)
- [Prompts 交互式输入](packages/prompts.md)
- [Pulse 应用性能监控](packages/pulse.md)
- [Sail Docker 开发环境](packages/sail.md)
- [Sanctum API 认证](packages/sanctum.md)
- [Scout 全文搜索](packages/scout.md)
- [OpenID Connect（扩展）](packages/oidc.md)
- [数据库设置（扩展）](packages/settings.md)
- [文本机器翻译（扩展）](packages/translate.md)
- [内容审核（扩展）](packages/content-moderation.md)
- [New Relic APM（扩展）](packages/new-relic.md)
- [支付（扩展）](packages/pay.md)
- [Web3（扩展）](packages/web3.md)
- [钱包靓号生成](packages/evm-wallet-vanity.md)
- [Webhook 接收（扩展）](packages/webhook-client.md)
- [Webhook 发送（扩展）](packages/webhook-server.md)
- [Telescope 应用调试](packages/telescope.md)
- [Valet macOS 本地开发环境](packages/valet.md)
- [操作审计（扩展）](packages/activitylog.md)

## 前言

- [发行说明](prologue/releases.md)
- [升级指南](prologue/upgrade.md)
- [贡献指南](prologue/contributions.md)
