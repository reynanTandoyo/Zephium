//! Zephium as an MCP server for outside AI apps: per-app keys, the bridge
//! handshake and the private local pipe. The design is in docs/fork-mcp-server.md.

pub mod endpoint;
pub mod handshake;
pub mod keys;

/// The same pinned `rmcp` the server code is built on, for the desktop to use.
pub use rmcp;
