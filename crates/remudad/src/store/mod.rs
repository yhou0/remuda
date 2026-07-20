mod file;
mod memory;

pub use file::FileSessionStore;
pub use memory::MemoryStore;

use remuda_core::SessionRecord;
use std::fmt;

/// Persistence boundary for the daemon's authoritative session records.
pub trait SessionStore: Send + Sync {
    /// Returns every durable record.
    ///
    /// # Errors
    ///
    /// Returns an error when records cannot be read.
    fn all(&self) -> Result<Vec<SessionRecord>, StoreError>;
    /// Atomically inserts a new immutable session attempt.
    ///
    /// # Errors
    ///
    /// Returns an error when persistence fails or the ID exists.
    fn insert(&self, record: SessionRecord) -> Result<(), StoreError>;
    /// Atomically replaces a complete record by its immutable ID.
    ///
    /// # Errors
    ///
    /// Returns an error when persistence fails.
    fn save(&self, record: SessionRecord) -> Result<(), StoreError>;
}

/// Persistence failure that never includes credentials or payload data.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StoreError(pub String);

impl fmt::Display for StoreError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

impl std::error::Error for StoreError {}
