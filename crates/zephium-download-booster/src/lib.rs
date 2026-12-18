//! Fork (T-986): Zephium's own multi-connection downloads. Pure rules here;
//! the engine owns admission, files and native fallback. Never logs or
//! returns a URL in an error.

#![forbid(unsafe_code)]

mod client;
pub mod cookie;
mod diagnostics;
mod fetch;
pub mod journal;
pub mod limit;
pub mod plan;
pub mod probe;
mod runtime;

pub use diagnostics::set_diagnostics_sink;
pub use runtime::{BoostRequest, Booster, JobEvent, JobHandle, PauseReason};
