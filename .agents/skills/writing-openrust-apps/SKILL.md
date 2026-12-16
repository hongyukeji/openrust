---
name: writing-openrust-apps
description: 在 OpenRust 应用中新增或调整 HTTP 资源、业务服务、Blade 页面或应用命令时使用。
---

# 应用路由、控制器与业务流程

1. 从[应用装配](../../../bootstrap/app.rs)追踪请求进入的路由组、认证和中间件，查同类控制器与[路由文档](../../../docs/zh-Hans/the-basics/routing.md)。先确定路径、方法、响应类型和路由名，保留现有 URL 契约。
2. 在 [Web](../../../routes/web.rs) 或 [API](../../../routes/api.rs) 入口注册处理器。优先采用资源动作 index、show、create、store、edit、update、destroy。独立生命周期的操作可抽成子资源。应用命令优先用 `make:command` 在 `app/console/commands/` 生成可自动发现的 `#[command]` 函数。结构体命令用 `with_commands` 显式注册。调度在 `app/console/mod.rs` 用 `#[schedule::tasks]` 声明。
3. 控制器负责接收已校验输入和生成响应。跨对象事务放在服务中，具体查询按需归入仓储，避免只转发调用的空层。新增模块确认已进入实际编译和注册路径。
4. 用路由清单和请求验证成功、拒绝及缺失资源，检查 Web 回跳与 API JSON。命令验证输出、退出码和实际副作用。
