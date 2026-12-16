# 上游品牌依赖脱钩验收

## 2026-12-17 交付依赖复核

main 已包含 7d79199cd。实现批次为 Vite c163772b2、Inertia 6bc09217b、Fortify 3311ce4b5、Cargo 工作区排除纯 npm 包 9e5c8bfcf、Reverb a3963df8d。以下命令由 tests/build_guard.py 的 deps17 或 deps17-web 工作流执行。

- 隔离源码 target/tmp/dec17-clean（9e5c8bfcf）及 target/tmp/dec17（6bc09217b 后叠加本批改动）运行 python -B -X utf8 tests/delivery_dependencies.py target/tmp/dec17-clean target/tmp/dec17，各 49 份清单及锁文件通过。检查包含默认及 --workspace --all-features 的 cargo tree --locked --offline、已安装 npm 包、嵌入资源、浏览器及 SSR 产物，另用三组别名和嵌套依赖反例验证拦截。npm ls --all 确认 React 和 Core 共用本地 openrust-precognition-client 2.1.1，四个派生包均有入口、许可及来源说明。
- Rust 1.99.0 隔离测试 openrust-framework --test precognition_http official_frontend_helper_works_in_chromium -- --exact --ignored --nocapture 通过。PRECOGNITION_APP_JS 指向隔离应用 resources/js，Chrome 159 使用 2.1.1 客户端访问真实 HTTP，覆盖 204、name 字段 422、正式提交 200、附件上传 204 与缺失 422。
- Rust 1.99.0 隔离测试 openrust-fortify --test install api_passkeys_publish_local_client_without_management_views_and_preserve_edits -- --exact 通过，核对生成项目的浏览器资源、许可和重复发布时保留已有编辑。
- f0a24c647 的 docs 执行 npm run build 通过，版本测试 4 项、三语各 117 章及 119 个文件、VitePress 构建通过。保留 main 和 0.x 菜单，check_fortify.mjs 在 / 与 /docs/ 三语均通过。构建有分块大小提示。
- 范围限于本机隔离验收。未覆盖全部 init:full 组合及跨平台发布快照。交付时须对实际生成目录复跑依赖检查。

## Reverb

三语示例共用 pusher-js 8.4.0。通过 tests/reverb_documented_client.mjs 从文档提取代码，在 Chrome 连接本地 ws 8.18.3 夹具，两次连接路径均为 /socket/app/your-public-app-key。私有和在线频道均带 CSRF 重新授权，公共频道两次收到事件。独立实测 cargo +1.99.0 test --locked --offline -p openrust-reverb --test transport serves_signed_http_and_websocket_with_reconnect_and_application_isolation -- --exact 通过。tests/reverb_echo.mjs 只在提供 REVERB_ECHO_MODULES 时用于外部 Echo 互操作，不进入应用依赖，本次未运行外部客户端。

## Fortify

接续 6bc09217b。移除原 @laravel/passkeys 0.4.1 浏览器包，重写同源请求逻辑，使用 @simplewebauthn/browser 13.3.0 和 esbuild 0.27.2。隔离包执行 npm install --offline、npm run build。Chrome 虚拟 CTAP2 认证器运行 tests/local_passkeys.mjs，真实生成注册和两次断言，模拟服务端检查 CSRF、登录、确认、取消和 403。三语文档构建及 check_fortify.mjs 的 / 和 /docs/ 通过。未验证实体密钥和实际 Rust 端密码学校验。

## Inertia 与预验证

接续 c163772b2。React、Core、Vite 3.8.0 与 Precognition 2.1.1 的 npm 发布包均为 MIT，具体来源和校验值见四个本地包 NOTICE.md。原 React 和 Core 的两条 laravel-precognition 路径均改由 openrust-precognition-client 提供。隔离目录 npm --prefix resources/js ci --offline、types:inertia、build:ssr、vite_delivery.mjs --inertia 均通过。tests/local_precognition.mjs 使用 Chrome 和隔离的 Playwright 1.57.0、esbuild 0.27.2，浏览器请求和模拟响应覆盖指定字段、204、422、AbortController 取消与普通表单提交。原 2.0.0 客户端仅供独立协议夹具。

起点 7d79199cd，Windows x64、Node 24.15.0。隔离目录 target/tmp/dec17，经 tests/build_guard.py --workflow deps17 运行。

## Vite

根与 resources/js 的清单、锁文件移除 laravel-vite-plugin 3.2.0。两处 npm install 后，npm run types:check、types:inertia、build、build:ssr 通过。分别在两次构建后运行 tests/vite_delivery.mjs 和带 --inertia 的同一脚本，实测热文件创建和清理、开发资源 HTTP、模板变化的 full-reload 消息、清单引用文件、开发及生产 SSR Welcome 渲染。首次开发 SSR 的 CommonJS 解析失败已通过预构建 React 依赖解决。上游 Inertia Vite 插件仍提示源映射可能不正确。
