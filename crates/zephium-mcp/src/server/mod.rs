//! Zephium as an MCP server for outside AI apps: per-app keys, the bridge
//! handshake and the private local pipe, the access rules, the approval broker
//! and the limits. The design is in docs/fork-mcp-server.md.

pub mod approvals;
pub mod endpoint;
pub mod handshake;
pub mod keys;
pub mod limits;
pub mod policy;

/// The same pinned `rmcp` the server code is built on, for the desktop to use.
pub use rmcp;
