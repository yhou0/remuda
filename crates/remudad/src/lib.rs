//! Host-local admission, lifecycle, persistence, and Unix-socket transport for `remudad`.

#![forbid(unsafe_code)]

mod daemon;
mod launch_descriptor;
mod local_relay;
mod mock;
mod relay_attach;
mod relay_bootstrap;
mod server;
mod store;
mod tart;
mod token;
mod workspace;

pub use daemon::{Daemon, WorkspaceAccessError};
pub use mock::MockProvider;
pub use server::{ServerError, handle_connection, serve};
pub use store::{FileSessionStore, MemoryStore, SessionStore, StoreError};
pub use tart::{TartConfig, TartProvider};
pub use workspace::{
    MAX_WORKSPACE_LIST_ENTRIES, MAX_WORKSPACE_READ_BYTES, WorkspaceEntry, WorkspaceEntryKind,
    WorkspaceError, WorkspaceMetadata, WorkspaceReader,
};

#[cfg(test)]
mod tests;
