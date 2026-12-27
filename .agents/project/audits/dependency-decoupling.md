# 上游品牌依赖脱钩验收

<a id="rel-v01-5af36abe7-delivery-dependencies"></a>

## 2026-12-27 冻结候选与生成项目复验

Windows x64、Rust 1.99.0、Node 24.15.0 和 npm 11.12.1，从 `5af36abe7` 的 Git 归档启动默认 Blade 检查，再叠加 [完整预设已验的 69 项安装产出](08-04/docker.md#rel-v01-5af36abe7-linux-full)。默认依赖仅安装在根目录，`types:check`、生产构建和 Vite HTTP 夹具通过。核对 IPv4、IPv6、通配监听、显式源地址、Blade 热重载和构建清单。完整预设安装可选前端依赖后通过 `types:inertia`、`build:ssr` 和 `node tests/frontend/vite_delivery.mjs --inertia`，实际开发及生产 SSR 渲染 Welcome，并核对客户端资产和 SSR 源映射。

两套预设分别运行 `py -3 -B scripts/delivery_dependencies.py`，各核对 50 份清单、默认及全功能 Cargo 图、已安装的 npm 包、实际浏览器产物和随附资源。完整预设的 React 和 Core 共用本地 `openrust-precognition-client` 2.1.1。npm 仍报告两项既有 Yuku 依赖弃用提示。

冻结快照的测试夹具因假定存在相对路径 `target/tmp`，在干净隔离源码上创建临时目录失败。夹具现在采用构建守卫设置的系统临时目录。从同一隔离源码重跑负例，通过缺失配置、清单、发布入口、许可、来源或类型声明等检验。脚本及报告通过差异空白检查。构建守卫为 `release-front5af`，日志见 `target/tmp/front5af/` 的 `default.log`、`default-dependencies-retry.log` 和 `inertia.log`。

Windows x64、Node 24.15.0 使用 `7884f7491` 的 Git 归档复验默认 Blade 与 Inertia 两套交付。先通过根 `npm ci`、`types:check`、生产构建及默认 `tests/vite_delivery.mjs`，再安装可选依赖，通过 `types:inertia`、`build:ssr` 和带 `--inertia` 的同一夹具。实测资产清单、Blade 模板热重载以及开发和生产 SSR Welcome 渲染，49 份交付依赖清单检查通过。日志见 `target/tmp/rel-front-7884f7491/{verify,delivery}.log`。npm 报告 `yuku-parser` 与 `yuku-core` 旧版停用提示。

Windows x64、Node 24.15.0 在 `b6292a2be` 的前端源码上，经守卫 `rel-v01-inertia-prod` 补验 `npm run types:inertia`、`npm run build:ssr` 和 `node tests/vite_delivery.mjs --inertia`。浏览器入口和 SSR 均完成生产构建。夹具核对资源清单与实际文件、开发及生产 SSR 的 Welcome 页面、Blade 视图热重载和 SSR 源映射。对生成的客户端与 SSR 产物再次执行 `tests/delivery_dependencies.py`，49 份清单及交付依赖检查通过。

在 `e8956c3b1` 上同步品牌保留清单，撤销前端依赖替换和三语示例更新后已失效的记录，核对并登记派生包的来源、维护者和外部对照标识。派生包说明及类型注释采用功能表述，Vite 继续识别外部上游插件的占位 origin。Windows x64、Node 24.15.0、Rust 1.99.0 的全仓品牌检查通过，共核对 65 行保留表述。守卫 `rel-v01-brand` 验证干净快照中的 Inertia 前端 `npm ci`、Chrome 预验证客户端、49 份交付清单和三语文档内容。最终候选的完整安装生成目录与制品继续复验。

## 2026-12-17 交付检查与 Vite 复验

在 macOS、Node 24.20.0 上，从 `112e6e6c1` 的独立源码副本叠加本次修改，通过 `tests/build_guard.py` 执行。下列结果更新了此前 Vite 源映射警告和生成项目的验收状态。

- `dep-review-check` 运行 `python3 -B tests/delivery_dependencies_test.py`，验证 `.npmrc` 缺失或配置被覆盖、派生包缺少清单、许可、来源、运行入口或导出类型时均会失败。`tests/delivery_dependencies.py` 检查四个派生包的本地坐标、版本、来源记录、`npm pack --dry-run --ignore-scripts --json` 实际文件及通行密钥资源。摘要只校验格式，未重新下载上游包。
- `dep-review-default` 在未安装 Inertia 依赖的骨架运行 `npm ci --offline`、`npm run types:check`、`npm run build`、`node tests/vite_delivery.mjs`，49 份清单及锁文件通过。实测 IPv4、IPv6、两种通配监听、显式 origin、热文件清理及视图刷新。
- `decouple-install` 运行 `cargo run --locked --quiet -- artisan install:init --extensions=inertia --no-interaction`，SQLite 三项迁移与应用重编译完成。设置 `INERTIA_HOME=true` 启动生成的应用，`GET /` 返回含构建资源的 HTML 200，带 `X-Inertia: true` 缺版本时返回 409，补上 `public/build/manifest.json` 的 MD5 作为 `X-Inertia-Version` 后返回 Welcome JSON 200。
- `dep-generated-web` 在默认功能已加入 `inertia` 的项目上运行根目录和 `resources/js` 的 `npm ci --offline`、`npm --prefix resources/js ls --all`、`npm run types:inertia`、`npm run build:ssr`、`node tests/vite_delivery.mjs --inertia` 及交付检查。49 份清单及锁文件、开发与生产 Welcome 渲染均通过。构建没有 `SOURCEMAP_BROKEN`，生成的 `serverHead` 映射到 `resources/js/app.tsx` 的原始行列。
- `dep-review-web` 使用 Chrome 及隔离工具目录复跑 `tests/local_passkeys.mjs`、`tests/local_precognition.mjs`、`tests/reverb_documented_client.mjs` 通过。`dep-review-doc` 运行 `node docs/tests/check_content.mjs`，三语各 117 章、119 个文件通过。范围限于默认和 Inertia 骨架以及上述浏览器夹具，未复跑跨平台完整安装、实体密钥或外部服务矩阵。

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
