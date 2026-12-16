---
name: testing-openrust
description: 为 OpenRust 应用或框架编写回归、定位测试失败、选择隔离夹具与验收组合时使用。
---

# 回归测试与实机验收

1. 先确定可观测结果、原失败和最小复现，区分断言过时、环境问题与实现缺陷。用所属 `tests/` 下的回归保留证据。不要删除有效断言、关闭检查或用临时探针代替应保留的测试。
2. 经[构建守卫](../../project/conventions.md#构建产物管理)运行相应目标。例如 `cargo test --locked -p openrust --test welcome` 验证应用首页，包测试通过 `-p <包名> --test <目标>` 定位。检查实际执行数、过滤和跳过原因。
3. [HTTP 测试](../../../docs/zh-Hans/testing/http-tests.md)验证状态、响应体、头和持久化结果。用[替身](../../../docs/zh-Hans/testing/mocking.md)隔离外部副作用，单独验证作业或监听器。涉及进程退出、重启恢复、真实网络或跨副本共享时，补独立进程测试。
4. Rust 改动执行 `cargo fmt --all --check` 和 `cargo clippy --workspace --all-targets --locked -- -D warnings`，按影响补功能组合。记录平台、工具链、功能、夹具、命令及结果。发布前另按[最低版本要求](../../project/conventions.md#验收清单)验证。
