//! Request-identity gate for paginated core ranges.
#![allow(dead_code)]
//!
//! Mirrors `app/src/models/pagination.rs`: every "load next page" intent is
//! keyed by the scope, the currently selected request, and the next-page
//! request. Repeated scroll/click events for the same identity dispatch once;
//! a filter change or a new next-page token rearms the gate.

use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock},
};

use serde::Serialize;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum PaginationScope {
    Board,
    Discover,
    Search,
    /// One search result catalog identified by its planned catalog index.
    SearchCatalog(usize),
    Library,
    ContinueWatching,
    Addons,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PaginationIdentity {
    scope: PaginationScope,
    selected: [u8; 32],
    next: [u8; 32],
}

impl PaginationIdentity {
    pub fn new<S, N>(scope: PaginationScope, selected: Option<&S>, next: &N) -> Option<Self>
    where
        S: Serialize + ?Sized,
        N: Serialize + ?Sized,
    {
        Some(Self {
            scope,
            selected: fingerprint(&selected)?,
            next: fingerprint(next)?,
        })
    }

    pub fn scope(&self) -> PaginationScope {
        self.scope
    }
}

#[derive(Clone, Copy, Debug)]
struct GateState {
    identity: PaginationIdentity,
    pending: bool,
}

#[derive(Default)]
pub struct PaginationGate {
    states: Mutex<HashMap<PaginationScope, GateState>>,
}

impl PaginationGate {
    pub fn observe(&self, scope: PaginationScope, identity: Option<PaginationIdentity>) {
        let mut states = self
            .states
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some(identity) = identity else {
            states.remove(&scope);
            return;
        };
        match states.get_mut(&scope) {
            Some(state) if state.identity == identity => {}
            Some(state) => {
                *state = GateState {
                    identity,
                    pending: false,
                }
            }
            None => {
                states.insert(
                    scope,
                    GateState {
                        identity,
                        pending: false,
                    },
                );
            }
        }
    }

    /// Marks a next-page dispatch for `identity` as in flight. Returns `false`
    /// when the same identity is already pending or the identity is missing.
    pub fn try_begin(&self, identity: Option<PaginationIdentity>) -> bool {
        let Some(identity) = identity else {
            return false;
        };
        let mut states = self
            .states
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let state = states.entry(identity.scope).or_insert(GateState {
            identity,
            pending: false,
        });
        if state.identity != identity {
            *state = GateState {
                identity,
                pending: false,
            };
        }
        if state.pending {
            return false;
        }
        state.pending = true;
        true
    }

    pub fn reset(&self, scope: PaginationScope) {
        self.states
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(&scope);
    }

    pub fn is_pending(&self, scope: PaginationScope) -> bool {
        self.states
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(&scope)
            .is_some_and(|state| state.pending)
    }
}

pub fn gate() -> &'static PaginationGate {
    static GATE: OnceLock<PaginationGate> = OnceLock::new();
    GATE.get_or_init(PaginationGate::default)
}

/// Deterministic, allocation-light 256-bit fingerprint. The gate only compares
/// identities from the same process, so a fast non-cryptographic hash is enough
/// and avoids adding another hashing dependency to the standalone workspace.
fn fingerprint(value: &(impl Serialize + ?Sized)) -> Option<[u8; 32]> {
    let encoded = serde_json::to_vec(value).ok()?;
    let mut output = [0u8; 32];
    for (index, chunk) in output.chunks_mut(8).enumerate() {
        let seed = 0xcbf2_9ce4_8422_2325u64 ^ ((index as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let mut state = seed;
        for byte in &encoded {
            state ^= u64::from(*byte);
            state = state.wrapping_mul(0x0000_0100_0000_01b3);
        }
        // Final avalanche so short prefixes do not share low bits.
        state ^= state >> 33;
        state = state.wrapping_mul(0xff51_afd7_ed55_8ccd);
        state ^= state >> 33;
        chunk.copy_from_slice(&state.to_le_bytes());
    }
    Some(output)
}

#[cfg(test)]
mod tests {
    use super::{PaginationGate, PaginationIdentity, PaginationScope};

    fn identity(selected: &str, next: usize) -> PaginationIdentity {
        PaginationIdentity::new(PaginationScope::Discover, Some(selected), &next)
            .expect("serializable pagination identity")
    }

    #[test]
    fn repeated_scroll_events_dispatch_only_once() {
        let gate = PaginationGate::default();
        let identity = identity("catalog-a", 2);

        assert!(gate.try_begin(Some(identity)));
        assert!(!gate.try_begin(Some(identity)));
        assert!(gate.is_pending(PaginationScope::Discover));
    }

    #[test]
    fn different_next_page_rearms_the_gate() {
        let gate = PaginationGate::default();
        assert!(gate.try_begin(Some(identity("catalog-a", 2))));

        gate.observe(PaginationScope::Discover, Some(identity("catalog-a", 3)));

        assert!(gate.try_begin(Some(identity("catalog-a", 3))));
    }

    #[test]
    fn selected_request_change_resets_pending_state() {
        let gate = PaginationGate::default();
        assert!(gate.try_begin(Some(identity("catalog-a", 2))));

        gate.observe(PaginationScope::Discover, Some(identity("catalog-b", 2)));

        assert!(gate.try_begin(Some(identity("catalog-b", 2))));
    }

    #[test]
    fn missing_next_page_cannot_dispatch() {
        let gate = PaginationGate::default();

        assert!(!gate.try_begin(None));
    }

    #[test]
    fn scopes_are_isolated_and_reset_clears_only_its_scope() {
        let gate = PaginationGate::default();
        let discover = identity("catalog-a", 2);
        let board = PaginationIdentity::new(PaginationScope::Board, Some("all"), &2usize)
            .expect("board identity");
        assert!(gate.try_begin(Some(discover)));
        assert!(gate.try_begin(Some(board)));
        assert!(!gate.try_begin(Some(discover)));
        gate.reset(PaginationScope::Discover);
        assert!(!gate.is_pending(PaginationScope::Discover));
        assert!(gate.is_pending(PaginationScope::Board));
        assert!(gate.try_begin(Some(discover)));
    }

    #[test]
    fn identical_json_payloads_produce_identical_identities() {
        let first = identity("same", 1);
        let second = identity("same", 1);
        let other = identity("same", 2);
        assert_eq!(first, second);
        assert_ne!(first, other);
    }
}
