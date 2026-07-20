//! Host-local admission, lifecycle, persistence, and Unix-socket transport for `remudad`.

#![forbid(unsafe_code)]

mod daemon;
mod mock;
mod server;
mod store;
mod tart;

pub use daemon::Daemon;
pub use mock::MockProvider;
pub use server::{ServerError, serve};
pub use store::{FileSessionStore, MemoryStore, SessionStore, StoreError};
pub use tart::{TartConfig, TartProvider};

#[cfg(test)]
mod tests;
