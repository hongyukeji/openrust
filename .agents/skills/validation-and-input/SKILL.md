---
name: validation-and-input
description: 调整 OpenRust 的表单、JSON、文件上传、输入解码、验证规则及字段错误响应时使用。
---

# 请求输入与验证

1. 查[请求](../../../docs/zh-Hans/the-basics/requests.md)和[验证](../../../docs/zh-Hans/the-basics/validation.md)，按输入来源确认提取方式。只解码时可用 `request.parse::<T>().await?`，它不执行授权和声明规则。需要这些检查的提交对照 `Valid<T>` 的相邻用法。
2. 区分字段缺失、空串、显式 null 和类型错误。使用外部字段名断言错误，特别检查 serde 重命名、嵌套数组和上传限制。仅把允许写入的字段交给模型。
3. 通过真实请求分别覆盖合法输入、解码失败、规则失败和拒绝授权。检查 Web 错误包、回跳与 JSON 字段路径，敏感值不得进入回填或日志。失败时核对无意外写入或派发。
