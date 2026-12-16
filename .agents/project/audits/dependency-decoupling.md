# 上游品牌依赖脱钩验收

起点 7d79199cd，Windows x64、Node 24.15.0。隔离目录 target/tmp/dec17，经 tests/build_guard.py --workflow deps17 运行。

## Vite

根与 resources/js 的清单、锁文件移除 laravel-vite-plugin 3.2.0。两处 npm install 后，npm run types:check、types:inertia、build、build:ssr 通过。分别在两次构建后运行 tests/vite_delivery.mjs 和带 --inertia 的同一脚本，实测热文件创建和清理、开发资源 HTTP、模板变化的 full-reload 消息、清单引用文件、开发及生产 SSR Welcome 渲染。首次开发 SSR 的 CommonJS 解析失败已通过预构建 React 依赖解决。上游 Inertia Vite 插件仍提示源映射可能不正确。
