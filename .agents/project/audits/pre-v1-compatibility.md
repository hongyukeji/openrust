# v1.0.0 前兼容清理

2026-12-03。按[版本兼容规范](../conventions.md#版本兼容)，OpenRust 自 v1.0.0 发布后维护已发布的公开契约。首次发布前直接交付当前接口、数据模型、任务载荷和初始迁移。

## 本批裁决

- AI SDK 的库内附件只读 Storage 引用，删除旧 Base64 持久记录解码和批量迁移命令。仍支持现行消息输入协议及审批快照恢复。AI Gateway 的 Gemini 存储费用依据生命周期事件，图片下载统一使用公开批次结果的自定义 ID，初始用量表要求写入明确状态。
- Webhook Client 的新安装直接创建完整的接收表，更新时间由当前记录提供。删除用于读取历史导出文件的附件恢复入口和相应夹具。Webhook Server 通过当前幂等映射表保证事务和并发语义，移除旧记录 ID 回查。
- Horizon 统一使用结构化 Supervisor 命令、当前任务键和包含主机名及 basename 的心跳。保留 Master 所有权、当前任务重试和 Redis 延迟任务迁移。
- Passport 使用发布迁移中的 `owner_id`、`owner_type`、`redirect_uris`、`grant_types`，保留自定义模型、连接及 OAuth 协议。相对于固定 Passport PHP 版本，本批明确省略其旧列探测。
- Pulse 使用 `user()` 或 `ResolvesUsers`。Paddle 使用 `PADDLE_AUTH_CODE` 和 `PADDLE_SANDBOX`，具名配置仍可选择环境。Stripe 继续使用其现有模式配置。
- URL 生成器使用 `app.prefer_app_url`。模型字段生成和 Fortify 安装按当前模板工作，继续保护现有应用手写代码。删除短信建表遗留的语言条目。

## 当前契约

`resources/lang` 目录匹配和 `queue:work` 的参数集合在固定 Laravel PHP 基线中仍有实现。对象安全认证契约继续为当前 Guard、测试客户端和扩展提供服务。供应商协议、密钥轮换、在途任务恢复、同版本多副本和当前迁移回滚保护继续按各自的现行行为验收。

## 验收

- 用隔离源码在 macOS 和 Rust 1.95.0 上编译九个受影响扩展的全目标，根应用的 Webhook 和 Cashier 测试入口也通过编译。最新源码再次构建相关测试制品，基线为 `94fa62042`。
- SQLite、MySQL 8.4.13、PostgreSQL 18.7 各通过 Webhook 新库安装、真实 HTTP 和独立 Worker 验收。每种数据库分别验证 148 个路由 HTTP 请求、89 次独立 Worker 执行，以及当前幂等键并发首写、冲突、超期和事务回滚。
- Passport 11 项隔离 MySQL 用例和 9 项客户端单测通过。Horizon 使用独立 Redis 8 执行三个针对性用例，覆盖 Master 所有权、Supervisor 控制和任务仓储。AI 会话及 Gemini、Cashier、Pulse、Fortify、URL 相关测试通过。
- `model:fields` 在 SQLite、MySQL、PostgreSQL 均通过真实 Artisan 生成、刷新、查询、编译正反例和损坏源码保护。
- 三语 VitePress 内容检查和站点构建通过，任务文件的 Rust 格式、Python／JSON 语法及 Git 差异检查通过。仓库全量格式检查仍报告 35 个本批之外的已有格式差异。未运行真实云供应商及发布平台矩阵。
- 日志位于 `target/tmp/pre-v1-compat-cleanup/`。

## 后续清理

- 35 个既有格式差异已使用 Rust 1.95.0 的 rustfmt 单独整理，见 `7ec449cbb`。全工作区格式检查通过。
- 删除 Webhook 开发版本混合部署脚本和出站夹具中的旧 Worker 分支。WH-V27 保留同版本多副本、故障恢复及初始迁移要求，历史实测见[滚动升级验收](webhooks/rolling-upgrade.md)。
- 从 `7ec449cbb` 的隔离源码构建 `webhooks_app`，用更新后的出站脚本分别在 SQLite、MySQL 8.4.13、PostgreSQL 18.7 上实测通过。覆盖 HTTP 签名、独立 Artisan Worker、重复领取、重试预算及崩溃恢复。日志位于 `target/tmp/fmt-webhook-cleanup/`。
