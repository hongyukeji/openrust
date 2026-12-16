# Agent 开发

## 支持状态 {#support-status}

在应用的 `Cargo.toml` 中，将 `ai` 加入 `[features]` 下的 `default` 列表，保留已有条目。重新编译后即可使用 `Agent` 接口和 `agent()` 辅助函数。

## 可用入口 {#available-entry-points}

参阅 [AI SDK](../ai/ai-sdk.md)，配置供应商并发送第一条提示。

## 范围 {#scope}

编辑器或命令行中的编程助手需要单独配置。启用 SDK 不会安装开发工具。
