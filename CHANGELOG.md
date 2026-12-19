# 更新日志

## 未发布

### 变更

- Admin 统一作为 `vendor/openrust-admin` 官方扩展交付。已有业务模块请按[升级说明](vendor/openrust-admin/README.md#从旧版升级)更新 Cargo 依赖，Rust 导入仍为 `openrust_admin`。

### 新增

- 框架和同步发布的官方包从根 `Cargo.toml` 统一继承版本，三语发布页直接引用该来源；业务应用仍可独立设置版本。

- 建立英文、简体中文和繁體中文文档站，支持本地搜索、切换语言时保留章节以及子目录部署。
- 提供最小 HTTP 应用，包含欢迎页、`/up` 健康检查、监听配置和优雅关停。
- 提供框架路由和中间件装配，支持路由参数及约束、命名中间件组、别名和优先级。
- 提供 macOS、Linux 和 Windows 的 Artisan 入口。命令列表支持命名空间筛选及文本、JSON、XML 和 Markdown 输出，`help` 提供命令级帮助。
- 收录 框架 和 Artisan 命令目录。标记为 `Planned` 的命令可以查看用途。
- 接入 SQLite 与 MySQL 的迁移、数据填充、查询构建器及 Eloquent 模型、关系和属性转换。
- 接入会话、认证、策略、验证、视图、翻译、本地文件系统及 S3 兼容磁盘。
- 接入缓存、队列、调度、事件、通知、HTTP 客户端及后台进程。
- 提供扩展包 Provider、可选 Reverb 广播及按需安装的 gRPC 监听。
- 提供 Activitylog、Horizon、Telescope、Pennant、Pulse 和 Scout 扩展；各包文档说明已支持的驱动、原生界面及适用边界。
- 补齐源码安装、独立部署、旧版迁移与贡献指南，发布说明列出已验收的平台和驱动。

### 修复

- Telescope 默认跳过 `init` 和 `init:resources` 的诊断采集，避免准备数据库前访问诊断存储；空采集不再在终止阶段初始化存储，存储失败也不会递归采集自身的错误。
