//! Fork (T-986): Zephium's own multi-connection downloads. Pure rules here;
//! the engine owns admission, files and native fallback. Never logs or
//! returns a URL in an error.

#![forbid(unsafe_code)]

pub mod journal;
pub mod limit;
pub mod plan;
pub mod probe;
