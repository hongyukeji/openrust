# LR-02 HTTP 测试应用与响应

## 默认测试语言

固定 Laravel Rust v0.1.3 Testing 的实际应用消费者要求最小测试配置可直接分发 HTTP。本仓三语 HTTP 教程也直接使用 `TestApp::create`。此前测试应用只提供环境名，语言中间件及视图服务仍要求有效应用语言。默认夹具现提供 `en`，替换加载器的夹具继续明确配置语言。生产配置未改。

在父提交 `a7bf9e511` 的隔离源码复现 `alignment_http` 8 项和 `api_response` 2 项失败。应用语言修复后，其中 9 项恢复，包括真实 TCP 上的 API 对象和数据库模型序列化。已确认剩余 1 项实际收到 403，但显式 JSON 回调返回 false 仍得到 JSON，属于异常响应优先级。定向隔离重跑时只排除此项，其失败证据保留。TestResponse 的断言、捕获、元数据 47 项通过。

三语文档提取的健康路由示例 3 项均直接运行通过。独立 Artisan 路由列表、范围格式、目标 Clippy（既有基线例外）、三语文档构建和 12 项浏览器检查通过。临时应用目录独立创建并回收。验收文件为 `target/tmp/lr02-json-float-roundtrip/` 下 `baseline-tests.log` 和 `locale-*.log`。
