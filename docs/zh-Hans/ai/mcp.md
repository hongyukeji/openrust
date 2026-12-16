# MCP

## 支持状态 {#support-status}

启用可选的 `ai` 功能后，Agent 可通过已连接的 `rmcp` 客户端调用工具。

## 可用入口 {#available-entry-points}

将连接对端和选定的工具定义传给 `McpTool::new`，详见 [MCP 客户端工具](ai-sdk.md#mcp-tools)。

## 范围 {#scope}

应用负责连接、认证和工具发现。适配器不会启动 MCP 服务端。
