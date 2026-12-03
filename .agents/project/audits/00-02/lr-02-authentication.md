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

## 登录页、首页与访客回访

对照固定版 `docs/authentication.md#marking-pages`、`macros/http/src/auth_page.rs` 及认证 `pages.rs`、`middleware.rs`。通过 `#[auth::page(login)]` 和 `#[auth::page(home)]` 标记处理器，按应用装配后的路由表建立页面映射。同一应用重复标记时在路由启动阶段报错。应用显式启用 crate 发现时，该 crate 的标记须有 GET 路由。其他 crate 的未挂载页面不会污染当前应用。

普通浏览器未认证响应在异常渲染阶段使用已标记的登录页，真实 GET 请求有会话时写入原地址，`Redirect::intended` 消费后清除。JSON 请求、现有显式跳转、自定义异常渲染和未配置登录页的 401 保留原语义。`guest` 使用已注册的首页，未标记首页时仍按原有默认目标处理。密码重置和邮箱验证页及其通知消费者归下一批。

默认 27 项通过，含真实环回 TCP、实际页面回访、会话、HEAD、显式地址优先、重复页面拒绝、Artisan 路由清单和三语提取示例。MySQL 8.4.13 独占夹具复验浏览器回访通过。Sanctum 组合 12 项通过，PostgreSQL 专项按原标记忽略，MySQL 可选令牌分支本次未在该组合提供数据源。未知页面类型和同步处理器两个编译拒绝符合预期。首轮 TCP 夹具未启动内核而返回 503，补齐引导后复验通过。

宏严格 Clippy、启用 Sanctum 的框架目标 Clippy（沿用既有例外）、范围格式、三语锚点和 12 项浏览器检查通过。根应用实际 Artisan 列出 6 条路由，GET／HEAD `/up` 200，SIGINT 退出 0。独占 MySQL 夹具与文档构建产物已回收，日志保留于 `target/tmp/lr02-auth-pages/`。

## 邮件用途的认证页面

对照固定版 `passwords.md`、`verification.md` 与认证页面注册表。补齐 `reset_password`、`verification_notice`、`verify_email` 三种标记。启动时从 GET 路由核对重置令牌和签名验证参数。默认重置邮件和验证邮件通过已标记的处理器生成链接，沿用有效期、签名服务和现有用户能力。保留旧命名路由与自定义邮件／URL 回调。已登录的未验证用户在浏览器访问时可跳转到标记的提示页，有会话的 GET 保存原地址，JSON 请求仍为 403。显式提示路由继续优先。

默认测试 14 项通过，其中 MySQL／Redis 令牌库分支按缺省环境跳过。无标记时的旧命名路由和原有路径编码另经实际邮件回访验证。内核实测重置邮件发送到本地数组传输，邮件链接携带邮箱并回到标记的表单路由。实际 TCP 核对提示页、签名回访、模型主键、并发幂等、邮箱变化、到期、旧命名路由和 403。MySQL 8.4.13 与 PostgreSQL 18.7 各复验 2 项，Fortify 的命名路由消费者复验通过。临时数据库已回收。首轮 Fortify 构建触及 32 GB 停线，守卫释放 51,401,154,560 字节后以同一源码重新执行全部验收，首轮中断未计入通过。

范围格式、宏严格 Clippy、框架目标 Clippy（沿用既有基线例外）、三语文档与 12 项浏览器检查均通过。实际 Artisan 路由列表 6 条，根应用 GET／HEAD `/up` 200，SIGINT 退出 0。本站构建产物已回收，日志和隔离源码位于 `target/tmp/lr02-auth-mail-pages/`。
