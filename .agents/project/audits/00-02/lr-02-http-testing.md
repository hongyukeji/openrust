# LR-02 HTTP 测试应用与响应

## 默认测试语言

固定 Laravel Rust v0.1.3 Testing 的实际应用消费者要求最小测试配置可直接分发 HTTP。本仓三语 HTTP 教程也直接使用 `TestApp::create`。此前测试应用只提供环境名，语言中间件及视图服务仍要求有效应用语言。默认夹具现提供 `en`，替换加载器的夹具继续明确配置语言。生产配置未改。

在父提交 `a7bf9e511` 的隔离源码复现 `alignment_http` 8 项和 `api_response` 2 项失败。应用语言修复后，其中 9 项恢复，包括真实 TCP 上的 API 对象和数据库模型序列化。已确认剩余 1 项实际收到 403，但显式 JSON 回调返回 false 仍得到 JSON，属于异常响应优先级。定向隔离重跑时只排除此项，其失败证据保留。TestResponse 的断言、捕获、元数据 47 项通过。

三语文档提取的健康路由示例 3 项均直接运行通过。独立 Artisan 路由列表、范围格式、目标 Clippy（既有基线例外）、三语文档构建和 12 项浏览器检查通过。临时应用目录独立创建并回收。验收文件为 `target/tmp/lr02-json-float-roundtrip/` 下 `baseline-tests.log` 和 `locale-*.log`。

## 显式异常格式优先级

固定 Laravel Rust v0.1.3 的 Errors 文档使用请求协商作缺省处理，并允许回调选择实际响应。现有 `should_render_json_when` 的布尔回调按 PHP 补充基线执行，显式结果优先于默认格式。匹配 API 路由及生效前缀的默认 JSON 和 `ApiResult` 保留。根应用回调已使用 `is_api_request() || expects_json()`，无需改动。使用过仅检查路径的自定义回调时，应使用 `is_api_request()` 判断空前缀下的已匹配 API 路由。[固定 PHP Handler](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Foundation/Exceptions/Handler.php#L863)

27 项定向回归全部通过。真实 TCP 验证覆盖 API 匹配 401、API 未匹配 404、显式 HTML 与 JSON，以及带 Session 的验证失败按策略选择 302 或 422。父提交失败的异常格式测试恢复。恢复另外两组旧异常回归夹具的语言配置后，异常回调、报告、现成响应、重定向和默认渲染测试均通过。开启 Sanctum 后，API 前缀与 HTTP 对齐的 11 项复验通过。

实际根二进制使用多段 API 前缀，API 404 保留 JSON 包装，Web 404 根据 Accept 返回普通 JSON 或 HTML，SIGINT 退出 0。隔离 Artisan 路由列表、异常 Artisan 消费者、范围格式、目标 Clippy（既有基线例外）、三语内容及站点和 12 项浏览器检查通过。证据保存在 `target/tmp/lr02-exception-json-policy/`。
