<!-- Generated from the built-in packs by crates/forge-packs/tests/spec_tables.rs; do not edit. Regenerate: FORGE_BLESS=1 cargo test -p forge-packs --test spec_tables -->

## 13. Packs and rules: `mcp`

### mcp

Model Context Protocol servers, in any language with an MCP SDK.

Detected by: a dependency on one of `@modelcontextprotocol/sdk` (npm), `@modelcontextprotocol/server` (npm), `mcp` (PyPI); or a line matching `"(mcp/sdk\|php-mcp/server\|logiscape/mcp-sdk-php)"\s*:` in a file matching `composer.json`; or a line matching `^[ \t]*(rmcp[ \t]*=\|\[(workspace\.)?dependencies\.rmcp\])` in a file matching `Cargo.toml`, `**/Cargo.toml`; or a line matching `modelcontextprotocol/swift-sdk` in a file matching `Package.swift`, `**/Package.swift`; or a line matching `io\.modelcontextprotocol(:\|\.)kotlin-sdk` in a file matching `**/build.gradle.kts`, `**/build.gradle`, `**/libs.versions.toml`.

No rules of its own.

| Capability (§20) | Description | Delivered | Relevant when | Active when |
|---|---|---|---|---|
| `mcp/inspect` | Calling an MCP server's tools, resources and prompts the way a client would, with the MCP Inspector's command-line mode, and reading its answers. | on-demand | The task adds, changes or debugs a tool, resource or prompt of the MCP server whose code is in this project.<br>The task needs to check what the MCP server whose code is in this project answers to a client. | wherever its pack is |
