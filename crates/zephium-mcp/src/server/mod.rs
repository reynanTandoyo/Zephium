//! Zephium as an MCP server for outside AI apps: per-app keys and the bridge
//! handshake. The design is in docs/fork-mcp-server.md.

pub mod handshake;
pub mod keys;

/// The same pinned `rmcp` the server code is built on, for the desktop to use.
pub use rmcp;
