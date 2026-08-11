/// Lifecycle state owned by one guest relay for one immutable session/attempt pair.
///
/// This state machine is intentionally narrower than [`crate::SessionPhase`]. It models the
/// guest-side process and endpoint only; durable host lifecycle, VM ownership, and capacity stay
/// with the daemon.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GuestRelayPhase {
    /// No owner-private directory, endpoint, or child exists for this identity.
    Absent,
    /// A validated private descriptor is being consumed before a child may exist.
    Bootstrapping,
    /// Exactly one child process group may be created for this identity.
    StartingChild,
    /// The child and owner-private endpoint are ready for one sequential attachment.
    Ready,
    /// One caller is bridged to the existing child; detach returns to `Ready`.
    Attached,
    /// Ordered terminal cleanup is in progress and remains retryable.
    Stopping,
    /// Child, endpoint, and private state have absence evidence.
    Stopped,
    /// The relay cannot safely expose or resume this identity.
    Failed,
}

impl GuestRelayPhase {
    /// Every stable relay state, for exhaustive transition tests and inspection clients.
    pub const ALL: [Self; 8] = [
        Self::Absent,
        Self::Bootstrapping,
        Self::StartingChild,
        Self::Ready,
        Self::Attached,
        Self::Stopping,
        Self::Stopped,
        Self::Failed,
    ];

    /// Returns whether one explicit state transition is permitted.
    #[must_use]
    pub const fn can_transition_to(self, next: Self) -> bool {
        match self {
            Self::Absent => matches!(next, Self::Bootstrapping),
            Self::Bootstrapping => {
                matches!(next, Self::StartingChild | Self::Stopping | Self::Failed)
            }
            Self::StartingChild => matches!(next, Self::Ready | Self::Stopping | Self::Failed),
            Self::Ready => matches!(next, Self::Attached | Self::Stopping | Self::Failed),
            Self::Attached => matches!(next, Self::Ready | Self::Stopping | Self::Failed),
            Self::Stopping => matches!(next, Self::Stopped | Self::Failed),
            Self::Stopped | Self::Failed => false,
        }
    }

    /// Returns whether no further relay transition may create or expose a child.
    #[must_use]
    pub const fn is_terminal(self) -> bool {
        matches!(self, Self::Stopped | Self::Failed)
    }

    /// Returns the stable state representation used by relay inspection.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Absent => "absent",
            Self::Bootstrapping => "bootstrapping",
            Self::StartingChild => "starting-child",
            Self::Ready => "ready",
            Self::Attached => "attached",
            Self::Stopping => "stopping",
            Self::Stopped => "stopped",
            Self::Failed => "failed",
        }
    }

    /// Parses one stable relay-inspection state representation.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "absent" => Some(Self::Absent),
            "bootstrapping" => Some(Self::Bootstrapping),
            "starting-child" => Some(Self::StartingChild),
            "ready" => Some(Self::Ready),
            "attached" => Some(Self::Attached),
            "stopping" => Some(Self::Stopping),
            "stopped" => Some(Self::Stopped),
            "failed" => Some(Self::Failed),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_allowed_relay_transition_matches_the_protocol_table() {
        let allowed = [
            (GuestRelayPhase::Absent, GuestRelayPhase::Bootstrapping),
            (
                GuestRelayPhase::Bootstrapping,
                GuestRelayPhase::StartingChild,
            ),
            (GuestRelayPhase::Bootstrapping, GuestRelayPhase::Stopping),
            (GuestRelayPhase::Bootstrapping, GuestRelayPhase::Failed),
            (GuestRelayPhase::StartingChild, GuestRelayPhase::Ready),
            (GuestRelayPhase::StartingChild, GuestRelayPhase::Stopping),
            (GuestRelayPhase::StartingChild, GuestRelayPhase::Failed),
            (GuestRelayPhase::Ready, GuestRelayPhase::Attached),
            (GuestRelayPhase::Ready, GuestRelayPhase::Stopping),
            (GuestRelayPhase::Ready, GuestRelayPhase::Failed),
            (GuestRelayPhase::Attached, GuestRelayPhase::Ready),
            (GuestRelayPhase::Attached, GuestRelayPhase::Stopping),
            (GuestRelayPhase::Attached, GuestRelayPhase::Failed),
            (GuestRelayPhase::Stopping, GuestRelayPhase::Stopped),
            (GuestRelayPhase::Stopping, GuestRelayPhase::Failed),
        ];
        for (from, to) in allowed {
            assert!(
                from.can_transition_to(to),
                "{} -> {}",
                from.as_str(),
                to.as_str()
            );
        }
    }

    #[test]
    fn every_undeclared_relay_transition_fails_closed() {
        let allowed = [
            (GuestRelayPhase::Absent, GuestRelayPhase::Bootstrapping),
            (
                GuestRelayPhase::Bootstrapping,
                GuestRelayPhase::StartingChild,
            ),
            (GuestRelayPhase::Bootstrapping, GuestRelayPhase::Stopping),
            (GuestRelayPhase::Bootstrapping, GuestRelayPhase::Failed),
            (GuestRelayPhase::StartingChild, GuestRelayPhase::Ready),
            (GuestRelayPhase::StartingChild, GuestRelayPhase::Stopping),
            (GuestRelayPhase::StartingChild, GuestRelayPhase::Failed),
            (GuestRelayPhase::Ready, GuestRelayPhase::Attached),
            (GuestRelayPhase::Ready, GuestRelayPhase::Stopping),
            (GuestRelayPhase::Ready, GuestRelayPhase::Failed),
            (GuestRelayPhase::Attached, GuestRelayPhase::Ready),
            (GuestRelayPhase::Attached, GuestRelayPhase::Stopping),
            (GuestRelayPhase::Attached, GuestRelayPhase::Failed),
            (GuestRelayPhase::Stopping, GuestRelayPhase::Stopped),
            (GuestRelayPhase::Stopping, GuestRelayPhase::Failed),
        ];
        for from in GuestRelayPhase::ALL {
            for to in GuestRelayPhase::ALL {
                let declared = allowed.contains(&(from, to));
                assert_eq!(
                    from.can_transition_to(to),
                    declared,
                    "{} -> {}",
                    from.as_str(),
                    to.as_str()
                );
            }
        }
        assert!(GuestRelayPhase::Stopped.is_terminal());
        assert!(GuestRelayPhase::Failed.is_terminal());
    }
}
