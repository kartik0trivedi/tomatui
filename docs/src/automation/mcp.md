# MCP server for AI agents

`tomatui mcp` runs a [Model Context Protocol](https://modelcontextprotocol.io) server, so an AI assistant can check your timer, log sessions and read your stats.

## Connect it

**Claude Code**

```bash
claude mcp add tomatui -- tomatui mcp
```

**Claude Desktop and other clients**: add this to the client's MCP config:

```json
{ "mcpServers": { "tomatui": { "command": "tomatui", "args": ["mcp"] } } }
```

## What an agent can do

<!-- TODO: tool table grouped as live control / read data / change data; what it can't do (hooks, restores). -->

## Example prompts

<!-- TODO: "How much did I focus this week?", "Start a 50-minute session on thesis", "Am I on track for my goals?" -->
