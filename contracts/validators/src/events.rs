//! Stable lifecycle events for validator state transitions.
//!
//! Each event uses `(topic, subject)` as its topic tuple and a
//! [`ValidatorEvent`] payload. Topic symbols are frozen for v1:
//!
//! | Topic | State transition |
//! |---|---|
//! | `vld_init` | Contract initialized |
//! | `vld_reg` / `vld_dereg` | Validator registered / removed |
//! | `vld_round` / `vld_unrnd` | Validator entered / left a resolution round |
//! | `vld_stake` / `vld_act` / `vld_score` | Validator record updated |
//! | `vld_lims` | Stake limits updated |
//! | `vld_pause` / `vld_resume` | Registry paused / resumed |
//! | `vld_owner` | Contract ownership transferred |

use soroban_sdk::{contracttype, symbol_short, Address, Env, Symbol};

use crate::{DataKey, ValidatorError};

pub const TOPIC_VALIDATOR_INITIALIZED: Symbol = symbol_short!("vld_init");
pub const TOPIC_VALIDATOR_REGISTERED: Symbol = symbol_short!("vld_reg");
pub const TOPIC_VALIDATOR_DEREGISTERED: Symbol = symbol_short!("vld_dereg");
pub const TOPIC_ROUND_STARTED: Symbol = symbol_short!("vld_round");
pub const TOPIC_ROUND_ENDED: Symbol = symbol_short!("vld_unrnd");
pub const TOPIC_STAKE_UPDATED: Symbol = symbol_short!("vld_stake");
pub const TOPIC_ACTIVE_UPDATED: Symbol = symbol_short!("vld_act");
pub const TOPIC_SCORE_UPDATED: Symbol = symbol_short!("vld_score");
pub const TOPIC_STAKE_LIMITS_UPDATED: Symbol = symbol_short!("vld_lims");
pub const TOPIC_PAUSED: Symbol = symbol_short!("vld_pause");
pub const TOPIC_UNPAUSED: Symbol = symbol_short!("vld_res");
pub const TOPIC_OWNERSHIP_TRANSFERRED: Symbol = symbol_short!("vld_owner");

/// Common payload for validator events. Fields and topic values are stable v1.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ValidatorEvent {
    /// Contract-wide, one-based sequence number for emitted events.
    pub nonce: u64,
    /// Ledger timestamp at the time the event was emitted.
    pub timestamp: u64,
    /// Operation-specific value (for example stake, score, or new count).
    pub value: i128,
    /// Optional related address, populated for ownership handoffs.
    pub related_address: Option<Address>,
}

pub(crate) fn next_nonce(env: &Env) -> Result<u64, ValidatorError> {
    env.storage()
        .persistent()
        .get::<_, u64>(&DataKey::EventNonce)
        .unwrap_or(0)
        .checked_add(1)
        .ok_or(ValidatorError::Overflow)
}

pub(crate) fn publish(
    env: &Env,
    topic: Symbol,
    subject: &Address,
    value: i128,
    related_address: Option<Address>,
    nonce: u64,
) {
    let event = ValidatorEvent {
        nonce,
        timestamp: env.ledger().timestamp(),
        value,
        related_address,
    };
    env.storage()
        .persistent()
        .set(&DataKey::EventNonce, &nonce);
    env.events()
        .publish((topic, subject.clone()), event);
}
