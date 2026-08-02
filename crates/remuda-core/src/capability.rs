use std::collections::BTreeMap;

/// The isolation guarantee requested by a client and reported by a provider.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Isolation {
    /// Hardware-backed virtual machine isolation.
    Vm,
    /// Process/container isolation.
    Container,
}

/// How resilient the backing capacity must be to interruption.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Durability {
    /// Capacity must not be preempted.
    Durable,
    /// Capacity may be reclaimed with a provider event.
    Preemptible,
}

/// Declarative requirements used for fail-closed admission.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct CapabilitySet {
    facts: BTreeMap<String, String>,
    isolation: Option<Isolation>,
    durability: Option<Durability>,
}

impl CapabilitySet {
    /// Creates an empty set. Empty requirements match any provider.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds an exact capability fact, such as `os=darwin`.
    #[must_use]
    pub fn with_fact(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.facts.insert(key.into(), value.into());
        self
    }

    /// Requires a specific isolation boundary.
    #[must_use]
    pub fn with_isolation(mut self, isolation: Isolation) -> Self {
        self.isolation = Some(isolation);
        self
    }

    /// Requires a specific durability class.
    #[must_use]
    pub fn with_durability(mut self, durability: Durability) -> Self {
        self.durability = Some(durability);
        self
    }

    /// Tests exact compatibility. Missing facts never silently match.
    #[must_use]
    pub fn satisfies(&self, required: &Self) -> bool {
        required
            .facts
            .iter()
            .all(|(key, value)| self.facts.get(key) == Some(value))
            && (required.isolation.is_none() || self.isolation == required.isolation)
            && (required.durability.is_none() || self.durability == required.durability)
    }

    /// Returns a deterministic representation suitable for an immutable request fingerprint.
    #[must_use]
    pub fn canonical_description(&self) -> String {
        let facts = self
            .facts
            .iter()
            .map(|(key, value)| format!("{key}={value}"))
            .collect::<Vec<_>>()
            .join("\u{1f}");
        format!(
            "facts={facts}\nisolation={:?}\ndurability={:?}",
            self.isolation, self.durability
        )
    }
}
