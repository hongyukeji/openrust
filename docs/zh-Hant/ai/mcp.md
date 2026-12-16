# MCP

## 支援狀態 {#support-status}

啟用選用的 `ai` 功能後，Agent 可透過已連線的 `rmcp` 用戶端呼叫工具。

## 可用入口 {#available-entry-points}

將連線對端和選定的工具定義傳給 `McpTool::new`，詳見 [MCP 用戶端工具](ai-sdk.md#mcp-tools)。

## 範圍 {#scope}

應用程式負責連線、驗證與工具探索。配接器不會啟動 MCP 伺服器。
