---
name: inertia-frontend
description: 开发 OpenRust 的可选 Inertia 页面、React 表单、共享属性、Vite 资产或 SSR 时使用。
---

# Inertia 页面与前端构建

1. 对照[前端指南](../../../docs/zh-Hans/getting-started/frontend.md)、[根清单](../../../package.json)和[可选清单](../../../resources/js/package.json)。在独立源码中验证两种模式，避免已安装的前端依赖掩盖默认模式缺失。
2. 默认 Blade 与 API 应可独立运行。验证基础资产时在根目录运行 `npm ci`、`npm run types:check`、`npm run build`，检查清单与应用实际公共目录。
3. 启用 Rust 的 `inertia` 功能后，在根依赖基础上运行 `npm --prefix resources/js ci`、`npm run types:inertia`、`npm run build:inertia`。对照[入口](../../../resources/js/app.tsx)检查页面名和属性。测试欢迎页时按配置设置 `INERTIA_HOME=true`。
4. 比较首次 HTML 和带 `X-Inertia` 的访问，检查组件、共享属性、重定向、错误包和 API JSON。自定义中间件应能覆盖默认装配。SSR 改动另跑 `npm run build:ssr` 和 `npm run ssr`，验证实际渲染与不可用时的回退，再停止本次启动的服务。
