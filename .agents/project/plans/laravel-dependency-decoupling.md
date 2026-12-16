# 上游品牌依赖脱钩计划

2026-12-17 已按下列基线完成四项替换。当前状态及保留的测试例外见[专项验收](../audits/dependency-decoupling.md)。以下清单描述改造前的依赖。

OpenRust 是独立开源项目，以固定版 Laravel Rust 的实现和行为为参考。构建、安装和交付使用 OpenRust 本地实现或中性依赖。当前以 `e19dcc43a` 的清单核查为起点。本计划记录决策及后续验收，现存依赖尚待处理。长期规则见[品牌表述](../conventions.md#品牌表述)。

## 本地派生要求

- 优先复用 OpenRust 已有能力和 Vite 原生配置。确需复用的上游源码，经许可和分发条件核对后拉取固定版本或提交，放入 `vendor/openrust-<职责>/`。
- 派生包的实际 `package.json` 或 `Cargo.toml` 名称、工作区目录、依赖声明和使用方导入统一为 `openrust-*`。锁文件必须解析到 OpenRust 维护的本地包。npm 别名、Cargo 依赖别名及仅修改导入变量无法满足此要求。
- 包内保留上游原名、版本、提交、链接、版权、许可和第三方声明，并记录调整及后续更新方式。外部协议字段与兼容性样例按原契约保留。用于验证真实客户端互操作的外部包只出现在独立夹具，不进入交付依赖树或默认构建。

## 优先处理项

| 优先级 | 当前依赖 | 建议与验收 |
|---|---|---|
| P0 | 默认 Blade 和可选 Inertia 共用 `laravel-vite-plugin` 3.2.0 | 先评估由 Vite 原生配置与现有框架集成提供所需行为。若仍需该插件的实现，采用本地 `openrust-vite-plugin`。验证默认和 Inertia 的开发服务器、热文件、视图刷新、构建清单、静态资源及 SSR。 [默认配置](../../../vite.config.ts) · [Inertia 配置](../../../resources/js/vite.config.ts) |
| P1 | Inertia React 和 Core 传递引入 `laravel-precognition` 2.1.1，另有独立协议夹具 | 核对 React 和 Core 的实际使用，评估复用现有验证机制或派生为 `openrust-precognition-client`。调整消费者的实际解析，核查两条传递路径和生产打包结果。实测表单、字段验证、取消、错误响应和禁用路径。 [锁文件](../../../resources/js/package-lock.json) · [测试夹具](../../../vendor/openrust-framework/tests/fixtures/precognition/frontend-package.json) |
| P1 | Fortify 发布由 `@laravel/passkeys` 0.4.1 构建的浏览器资源 | 评估复用中性 WebAuthn 库，确需复用上游源码时采用本地 `openrust-passkeys-client`，从固定源码重新生成发布资源。复验注册、登录、确认、取消及失败路径，并核对随包声明。 [来源声明](../../../vendor/openrust-fortify/stubs/starter/passkeys.NOTICE) · [发布入口](../../../vendor/openrust-fortify/src/starter/install.rs) |
| P2 | `laravel-echo` 出现在 Reverb 文档示例和浏览器互操作测试 | 优先提供基于现有协议的中性客户端示例。确需派生时使用 `openrust-*` 包名。外部客户端只在隔离互操作夹具中用于验证，并记录理由。实测订阅、鉴权、重连和路径前缀。 [文档示例](../../../docs/zh-Hans/packages/reverb.md) · [测试入口](../../../tests/reverb_echo.mjs) |

`openrust-inertia` 与 `openrust-inertia-macros` 已使用 OpenRust 包名。原始包名及上游链接继续作为派生来源保存。 [包清单](../../../vendor/openrust-inertia/Cargo.toml) · [来源说明](../../../vendor/openrust-inertia/README.md)

## 完成标准

1. 在干净源码验证 Cargo 及 npm 的直接和传递依赖，检查根应用、官方扩展、生成项目、锁文件、前端产物和内嵌资源。应用交付路径不解析上游品牌包坐标。必要的隔离夹具及归属声明逐项可查。
2. 验证默认构建、可选功能开关和实际消费者。涉及分发的派生包核对实际打包文件及归属材料。
3. 同步三语使用文档、依赖检查和验收账本。依赖检查应能发现重命名后仍指向上游的别名及传递依赖。
