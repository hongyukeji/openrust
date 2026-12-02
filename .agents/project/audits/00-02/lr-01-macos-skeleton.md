# LR-01 P2 macOS 默认骨架验收

固定对照为 Laravel Rust 应用 `d72b9cec3a1ee5917950983e35148fff3f471321` 与框架 `7837d40d8508957fd0e48a25d0087c851095fcc9`。应用快照使用 `911071d86` 干净归档，叠加与 `e42f580af` 一致的容器源码及本批源码。验收平台为 macOS ARM64、Rust 1.95.0。

## HTTP 与 Artisan 共用路由

先用 Prelude 消费者复现，实际 HTTP 请求已能命中 `/hello`，随后同一应用的 `route:list --json` 退出 0 并返回空数组。原因为 HTTP Kernel 转移了应用中的路由表，Artisan 仍从转移前的位置读取。现在由应用持有待装配或活动的路由表，HTTP 内核复用活动表。中间件配置成功后再切换；失败保留待装配表供既有错误路径处理。

`route_catalog_lifecycle` 经真实 HTTP 与 Artisan 内核验收。HTTP 启动前后 `route:list --json -vv` 的内容一致，第二个 HTTP Kernel 可引导同一应用。随后 `route:cache` 实际写入索引，`route:clear` 删除索引。原始反例为 `target/tmp/lr01-p2-skeleton/application.log`，修正验收为 `application-v3.log`。三语路由指南说明从集成测试调用的方式。
