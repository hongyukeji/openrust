# LR-02 认证契约验收

固定 Laravel Rust v0.1.3，`7837d40d8508957fd0e48a25d0087c851095fcc9`。用户提供器、守卫、会话与令牌继续复用现有实现。

## 类型化用户提取

对照 `docs/authentication.md#retrieving-the-logged-in-user` 与 `crates/http/src/auth/guard.rs`。在 `auth` 和 `prelude` 导出 `Authenticated<U>(pub U)`，可和 `Params<T>`、`Json<T>` 等在正式路由中组合。它通过现有请求句柄与 `Request::user` 解析当前守卫，使用原有身份缓存和错误管线，只有访客返回未认证。类型不匹配在处理器执行前返回服务错误。直接读取可选身份使用 `Request::user_as::<U>(guard)`，保留原有未定类型的用户读取入口。未配置登录页面的访客走原有 401；现有中间件的显式跳转保持原语义。固定版的页面标注、浏览器的自动登录跳转、`Auth<U>` 管理方法和任意 Axum 提取器组合继续核对。

实际验收：

- 默认 25 项按测试框架结果通过。其中两个外部数据库分支在默认组合按条件跳过，另有实际 MySQL 8.4.13 两项及 PostgreSQL 18.7 一项通过。覆盖真实 TCP 自定义守卫的身份、访客和错误模型类型，Web 实际内核的会话、CSRF 与类型化 JSON，以及三语文档的提取示例。
- Sanctum 14 项按测试框架结果通过，其中三个外库分支按条件跳过，PostgreSQL 组合标记忽略。MySQL 8.4.13、PostgreSQL 18.7 的两条令牌与 SPA 专项另以独占数据库运行并通过。真实 Bearer 令牌可进入类型化处理器；隔离容器已回收。
- 初轮失败记录保留。补齐旧 Session 和 Sanctum 夹具中缺失的英语配置，按已发布的生成 API 路由核对结构化成功响应。Web CSRF 夹具改用实际表单形状的 JSON 对象，覆盖成功、无效字段 422 与无效 JSON 400。
- 范围格式、启用 Sanctum 的目标 Clippy（沿用既有基线例外）、三语站点锚点和 12 项浏览器检查通过。真实 Artisan 输出 6 条路由，根应用 GET 和 HEAD `/up` 返回 200，SIGINT 退出 0。

执行日志与隔离源码位于 `target/tmp/lr02-authenticated-extractor/`。
