# MCP

## Support status {#support-status}

With the optional `ai` feature, an Agent can call tools through an existing `rmcp` client connection.

## Available entry points {#available-entry-points}

Pass the connected peer and selected tool definition to `McpTool::new`. See [MCP client tools](ai-sdk.md#mcp-tools).

## Scope {#scope}

Your application manages transport, authentication and tool discovery. The adapter does not start an MCP server.
