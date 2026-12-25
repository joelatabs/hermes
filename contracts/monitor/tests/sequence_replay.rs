//! # Sequence replay and ordering tests for the Monitor contract
//!
//! Covers:
//! - Deterministic replay of operation sequences
//! - State ordering invariants across concurrent accounts
//! - Rollback behavior on cap enforcement
//! - Failure path idempotency and state safety
//! - Complex multi-step workflows with mixed resource types
//!
//! Each test sequence is documented with its intended path:
//! - **Success path**: all operations succeed as expected
//! - **Boundary path**: operations at resource limits
//! - **Rollback path**: failed operations leave state unchanged
//! - **Failure path**: repeated failures don't corrupt state

#![cfg(test)]

use soroban_sdk::{
    testutils::{Address as _, Ledger, LedgerInfo},
    Address, Env,
};

use monitor::{
    AccountState, CapType, Caps, MonitorContract, MonitorContractClient, MonitorError,
};

// ---------------------------------------------------------------------------
// Test setup helpers
// ---------------------------------------------------------------------------

fn ledger_info() -> LedgerInfo {
    LedgerInfo {
        timestamp: 1_700_000_000,
        protocol_version: 20,
        sequence_number: 100,
        network_id: [0u8; 32],
        base_reserve: 10,
        min_temp_entry_ttl: 1,
        min_persistent_entry_ttl: 1,
        max_entry_ttl: 535_680,
    }
}

struct TestSetup {
    admin: Address,
    user1: Address,
    user2: Address,
    user3: Address,
    client: MonitorContractClient,
}

fn setup() -> (Env, TestSetup) {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().set(ledger_info());

    let admin = Address::generate(&env);
    let user1 = Address::generate(&env);
    let user2 = Address::generate(&env);
    let user3 = Address::generate(&env);

    let contract_id = env.register_contract(None, MonitorContract);
    let client = MonitorContractClient::new(&env, &contract_id);

    let setup = TestSetup {
        admin,
        user1,
        user2,
        user3,
        client,
    };

    setup.client.initialize(&setup.admin);

    (env, setup)
}

// ---------------------------------------------------------------------------
// §1 SUCCESS PATHS — Deterministic replay of operation sequences
// ---------------------------------------------------------------------------

/// **Success path**: Build up all three resource types on the same account,
/// then replay the sequence identically to verify deterministic state.
///
/// Sequence:
/// 1. record 3 bets
/// 2. record 2 positions
/// 3. record 4 subscriptions
/// 4. get_account_state → (3, 2, 4)
/// 5. remove 1 bet
/// 6. get_account_state → (2, 2, 4)
/// 7. record 1 position
/// 8. get_account_state → (2, 3, 4)
#[test]
fn test_sequence_mixed_resources_deterministic_replay() {
    let (_env, setup) = setup();

    // **First run**
    for _ in 0..3 {
        setup.client.record_bet(&setup.user1);
    }
    for _ in 0..2 {
        setup.client.record_position(&setup.user1);
    }
    for _ in 0..4 {
        setup.client.record_subscription(&setup.user1);
    }

    let state1 = setup.client.get_account_state(&setup.user1).unwrap();
    assert_eq!(state1.bets, 3);
    assert_eq!(state1.positions, 2);
    assert_eq!(state1.subscriptions, 4);

    setup.client.remove_bet(&setup.user1);
    let state2 = setup.client.get_account_state(&setup.user1).unwrap();
    assert_eq!(state2.bets, 2);
    assert_eq!(state2.positions, 2);
    assert_eq!(state2.subscriptions, 4);

    setup.client.record_position(&setup.user1);
    let state3 = setup.client.get_account_state(&setup.user1).unwrap();
    assert_eq!(state3.bets, 2);
    assert_eq!(state3.positions, 3);
    assert_eq!(state3.subscriptions, 4);

    // **Second run** — identical operations on a fresh environment and user
    // should produce the same states.
    let (_env2, setup2) = setup();

    for _ in 0..3 {
        setup2.client.record_bet(&setup2.user2);
    }
    for _ in 0..2 {
        setup2.client.record_position(&setup2.user2);
    }
    for _ in 0..4 {
        setup2.client.record_subscription(&setup2.user2);
    }

    let state1_replay = setup2.client.get_account_state(&setup2.user2).unwrap();
    assert_eq!(state1_replay, state1);

    setup2.client.remove_bet(&setup2.user2);
    let state2_replay = setup2.client.get_account_state(&setup2.user2).unwrap();
    assert_eq!(state2_replay, state2);

    setup2.client.record_position(&setup2.user2);
    let state3_replay = setup2.client.get_account_state(&setup2.user2).unwrap();
    assert_eq!(state3_replay, state3);
}

/// **Success path**: Cap increase followed by further record operations
/// should replay identically across runs.
#[test]
fn test_sequence_cap_increase_then_record_deterministic() {
    let (_env, setup) = setup();

    setup
        .client
        .set_caps(&setup.admin, &CapType::Bets, &2u32);

    setup.client.record_bet(&setup.user1);
    setup.client.record_bet(&setup.user1);

    // At cap; should fail
    let err1 = setup.client.try_record_bet(&setup.user1);
    assert_eq!(err1, Ok(Err(MonitorError::BetCapExceeded)));

    // Increase cap
    setup
        .client
        .set_caps(&setup.admin, &CapType::Bets, &5u32);

    // Now record 2 more
    setup.client.record_bet(&setup.user1);
    setup.client.record_bet(&setup.user1);

    let state1 = setup.client.get_account_state(&setup.user1).unwrap();
    assert_eq!(state1.bets, 4);

    // **Replay**: same sequence on fresh user
    let (_env2, setup2) = setup();

    setup2
        .client
        .set_caps(&setup2.admin, &CapType::Bets, &2u32);

    setup2.client.record_bet(&setup2.user2);
    setup2.client.record_bet(&setup2.user2);

    let err2 = setup2.client.try_record_bet(&setup2.user2);
    assert_eq!(err2, err1);

    setup2
        .client
        .set_caps(&setup2.admin, &CapType::Bets, &5u32);

    setup2.client.record_bet(&setup2.user2);
    setup2.client.record_bet(&setup2.user2);

    let state1_replay = setup2.client.get_account_state(&setup2.user2).unwrap();
    assert_eq!(state1_replay, state1);
}

/// **Success path**: Remove all items one by one, checking state at each step.
#[test]
fn test_sequence_remove_to_zero_deterministic() {
    let (_env, setup) = setup();

    // Build up 3 of each
    for _ in 0..3 {
        setup.client.record_bet(&setup.user1);
        setup.client.record_position(&setup.user1);
        setup.client.record_subscription(&setup.user1);
    }

    let states = vec![
        setup.client.get_account_state(&setup.user1).unwrap(),
        {
            setup.client.remove_bet(&setup.user1);
            setup.client.get_account_state(&setup.user1).unwrap()
        },
        {
            setup.client.remove_position(&setup.user1);
            setup.client.get_account_state(&setup.user1).unwrap()
        },
        {
            setup.client.remove_subscription(&setup.user1);
            setup.client.get_account_state(&setup.user1).unwrap()
        },
    ];

    // Verify exact expected states at each step
    assert_eq!(states[0], AccountState {
        bets: 3,
        positions: 3,
        subscriptions: 3,
    });
    assert_eq!(states[1], AccountState {
        bets: 2,
        positions: 3,
        subscriptions: 3,
    });
    assert_eq!(states[2], AccountState {
        bets: 2,
        positions: 2,
        subscriptions: 3,
    });
    assert_eq!(states[3], AccountState {
        bets: 2,
        positions: 2,
        subscriptions: 2,
    });

    // **Replay** on fresh user; states should match exactly
    let (_env2, setup2) = setup();

    for _ in 0..3 {
        setup2.client.record_bet(&setup2.user2);
        setup2.client.record_position(&setup2.user2);
        setup2.client.record_subscription(&setup2.user2);
    }

    let replay_states = vec![
        setup2.client.get_account_state(&setup2.user2).unwrap(),
        {
            setup2.client.remove_bet(&setup2.user2);
            setup2.client.get_account_state(&setup2.user2).unwrap()
        },
        {
            setup2.client.remove_position(&setup2.user2);
            setup2.client.get_account_state(&setup2.user2).unwrap()
        },
        {
            setup2.client.remove_subscription(&setup2.user2);
            setup2.client.get_account_state(&setup2.user2).unwrap()
        },
    ];

    for (i, (original, replay)) in states.iter().zip(replay_states.iter()).enumerate() {
        assert_eq!(original, replay, "state mismatch at step {i}");
    }
}

// ---------------------------------------------------------------------------
// §2 BOUNDARY PATHS — Operations at resource limits
// ---------------------------------------------------------------------------

/// **Boundary path**: Fill each resource type to its cap, verify rejection,
/// then remove and re-record to show recovery.
///
/// This demonstrates that boundary enforcement is order-dependent and
/// recoverable through the remove path.
#[test]
fn test_sequence_fill_to_cap_reject_then_recover() {
    let (_env, setup) = setup();

    // Set low caps for quick testing
    setup
        .client
        .set_caps(&setup.admin, &CapType::Bets, &2u32);
    setup
        .client
        .set_caps(&setup.admin, &CapType::Positions, &2u32);
    setup
        .client
        .set_caps(&setup.admin, &CapType::Subscriptions, &2u32);

    // Fill bets to cap
    setup.client.record_bet(&setup.user1);
    setup.client.record_bet(&setup.user1);
    assert_eq!(
        setup.client.try_record_bet(&setup.user1),
        Ok(Err(MonitorError::BetCapExceeded))
    );

    // Remove one, record again to verify recovery
    setup.client.remove_bet(&setup.user1);
    let count = setup.client.record_bet(&setup.user1);
    assert_eq!(count, 2);

    // Same for positions
    setup.client.record_position(&setup.user1);
    setup.client.record_position(&setup.user1);
    assert_eq!(
        setup.client.try_record_position(&setup.user1),
        Ok(Err(MonitorError::PositionCapExceeded))
    );
    setup.client.remove_position(&setup.user1);
    let count = setup.client.record_position(&setup.user1);
    assert_eq!(count, 2);

    // Same for subscriptions
    setup.client.record_subscription(&setup.user1);
    setup.client.record_subscription(&setup.user1);
    assert_eq!(
        setup.client.try_record_subscription(&setup.user1),
        Ok(Err(MonitorError::SubscriptionCapExceeded))
    );
    setup.client.remove_subscription(&setup.user1);
    let count = setup.client.record_subscription(&setup.user1);
    assert_eq!(count, 2);

    // All three should be back at cap
    let state = setup.client.get_account_state(&setup.user1).unwrap();
    assert_eq!(
        state,
        AccountState {
            bets: 2,
            positions: 2,
            subscriptions: 2,
        }
    );
}

/// **Boundary path**: Cap decrease while user is below old cap but at/above new cap.
/// Verify rejection, then re-establish cap increase.
#[test]
fn test_sequence_cap_decrease_blocks_then_increase_allows() {
    let (_env, setup) = setup();

    // Record 3 bets with default cap (50)
    for _ in 0..3 {
        setup.client.record_bet(&setup.user1);
    }

    // Drop cap to 2 → user at 3 is now rejected
    setup
        .client
        .set_caps(&setup.admin, &CapType::Bets, &2u32);
    assert_eq!(
        setup.client.try_record_bet(&setup.user1),
        Ok(Err(MonitorError::BetCapExceeded))
    );

    // User can still remove (count goes to 2, which is at new cap)
    setup.client.remove_bet(&setup.user1);
    assert_eq!(
        setup.client.try_record_bet(&setup.user1),
        Ok(Err(MonitorError::BetCapExceeded))
    );

    // User must remove one more to drop below new cap
    setup.client.remove_bet(&setup.user1);
    let count = setup.client.record_bet(&setup.user1);
    assert_eq!(count, 2);

    // Now increase cap back to 5; user can record more
    setup
        .client
        .set_caps(&setup.admin, &CapType::Bets, &5u32);
    setup.client.record_bet(&setup.user1);
    setup.client.record_bet(&setup.user1);
    setup.client.record_bet(&setup.user1);
    let state = setup.client.get_account_state(&setup.user1).unwrap();
    assert_eq!(state.bets, 5);
}

// ---------------------------------------------------------------------------
// §3 ROLLBACK PATHS — Failed operations leave state unchanged
// ---------------------------------------------------------------------------

/// **Rollback path**: Attempt to exceed cap fails, state remains identical
/// before and after the failed call.
#[test]
fn test_sequence_cap_exceeded_rollback() {
    let (_env, setup) = setup();

    setup
        .client
        .set_caps(&setup.admin, &CapType::Bets, &1u32);
    setup.client.record_bet(&setup.user1);

    let state_before = setup.client.get_account_state(&setup.user1).unwrap();

    // Attempt to exceed cap
    let result = setup.client.try_record_bet(&setup.user1);
    assert_eq!(result, Ok(Err(MonitorError::BetCapExceeded)));

    // State must be identical
    let state_after = setup.client.get_account_state(&setup.user1).unwrap();
    assert_eq!(state_before, state_after);
    assert_eq!(state_after.bets, 1);
}

/// **Rollback path**: Attempt to underflow fails, state remains identical
/// before and after the failed call.
#[test]
fn test_sequence_underflow_rollback() {
    let (_env, setup) = setup();

    // Attempt to remove from zero
    let result = setup.client.try_remove_bet(&setup.user1);
    assert_eq!(result, Ok(Err(MonitorError::Underflow)));

    // User should not be in tracked state
    let state_after = setup.client.get_account_state(&setup.user1);
    assert_eq!(state_after, None);

    // Record one, verify removal works
    setup.client.record_bet(&setup.user1);
    let state = setup.client.get_account_state(&setup.user1).unwrap();
    assert_eq!(state.bets, 1);

    setup.client.remove_bet(&setup.user1);
    let state = setup.client.get_account_state(&setup.user1).unwrap();
    assert_eq!(state.bets, 0);

    // Now underflow attempt should fail again
    let result = setup.client.try_remove_bet(&setup.user1);
    assert_eq!(result, Ok(Err(MonitorError::Underflow)));

    let state_final = setup.client.get_account_state(&setup.user1).unwrap();
    assert_eq!(state_final.bets, 0);
}

/// **Rollback path**: Multiple failed attempts don't degrade state.
#[test]
fn test_sequence_repeated_cap_exceeded_idempotent() {
    let (_env, setup) = setup();

    setup
        .client
        .set_caps(&setup.admin, &CapType::Positions, &1u32);
    setup.client.record_position(&setup.user1);

    let initial_state = setup.client.get_account_state(&setup.user1).unwrap();

    // Try to exceed cap 5 times
    for _ in 0..5 {
        let result = setup.client.try_record_position(&setup.user1);
        assert_eq!(result, Ok(Err(MonitorError::PositionCapExceeded)));

        // State must remain identical
        let current_state = setup.client.get_account_state(&setup.user1).unwrap();
        assert_eq!(current_state, initial_state);
    }
}

// ---------------------------------------------------------------------------
// §4 FAILURE PATHS — Interleaved success and failure across multiple users
// ---------------------------------------------------------------------------

/// **Failure path**: Multiple users operating concurrently with interspersed
/// cap enforcement. User isolation must hold even when users fail at different
/// boundaries.
#[test]
fn test_sequence_multi_user_failure_isolation() {
    let (_env, setup) = setup();

    // Set low shared cap
    setup
        .client
        .set_caps(&setup.admin, &CapType::Bets, &2u32);

    // User1 fills to cap
    setup.client.record_bet(&setup.user1);
    setup.client.record_bet(&setup.user1);
    assert_eq!(
        setup.client.try_record_bet(&setup.user1),
        Ok(Err(MonitorError::BetCapExceeded))
    );

    // User2 records 1 (still below cap)
    let count = setup.client.record_bet(&setup.user2);
    assert_eq!(count, 1);

    // User3 records 2 (fills cap)
    setup.client.record_bet(&setup.user3);
    setup.client.record_bet(&setup.user3);

    // User2 can still record 1 more (independent of user1 and user3)
    let count = setup.client.record_bet(&setup.user2);
    assert_eq!(count, 2);

    // Now user2 should fail
    assert_eq!(
        setup.client.try_record_bet(&setup.user2),
        Ok(Err(MonitorError::BetCapExceeded))
    );

    // But user1 and user3 should be unchanged
    let state1 = setup.client.get_account_state(&setup.user1).unwrap();
    let state3 = setup.client.get_account_state(&setup.user3).unwrap();
    assert_eq!(state1.bets, 2);
    assert_eq!(state3.bets, 2);

    // User1 can still remove
    setup.client.remove_bet(&setup.user1);
    let state1 = setup.client.get_account_state(&setup.user1).unwrap();
    assert_eq!(state1.bets, 1);
}

/// **Failure path**: Mix of valid and invalid set_caps calls.
#[test]
fn test_sequence_mixed_valid_invalid_cap_updates() {
    let (_env, setup) = setup();

    // Valid: set bets cap to 5
    let result = setup.client.try_set_caps(&setup.admin, &CapType::Bets, &5u32);
    assert!(result.is_ok());

    // Invalid: try to set to 0
    let result = setup.client.try_set_caps(&setup.admin, &CapType::Bets, &0u32);
    assert_eq!(result, Ok(Err(MonitorError::InvalidInput)));

    // Cap should still be 5
    let caps = setup.client.get_caps();
    assert_eq!(caps.max_bets, 5);

    // Invalid: try to exceed hard upper bound
    let result = setup
        .client
        .try_set_caps(&setup.admin, &CapType::Positions, &10_001u32);
    assert_eq!(result, Ok(Err(MonitorError::InvalidInput)));

    // Positions should still be at default
    let caps = setup.client.get_caps();
    assert_eq!(caps.max_positions, 20);

    // Valid: set positions to exactly hard upper bound
    let result = setup
        .client
        .try_set_caps(&setup.admin, &CapType::Positions, &10_000u32);
    assert!(result.is_ok());

    let caps = setup.client.get_caps();
    assert_eq!(caps.max_positions, 10_000);
}

// ---------------------------------------------------------------------------
// §5 ORDERING AND STATE CONSISTENCY
// ---------------------------------------------------------------------------

/// **Ordering path**: Verify that cap changes apply immediately to new record
/// attempts (no caching or delayed application).
#[test]
fn test_sequence_cap_change_immediate_effect() {
    let (_env, setup) = setup();

    // Start with default cap (50)
    let caps = setup.client.get_caps();
    assert_eq!(caps.max_bets, 50);

    // Record 10 bets
    for _ in 0..10 {
        setup.client.record_bet(&setup.user1);
    }

    // Drop cap to 5 (retroactive limit)
    setup
        .client
        .set_caps(&setup.admin, &CapType::Bets, &5u32);

    // User is now above cap and should not be able to record more
    assert_eq!(
        setup.client.try_record_bet(&setup.user1),
        Ok(Err(MonitorError::BetCapExceeded))
    );

    // User must remove down to cap
    for _ in 0..6 {
        setup.client.remove_bet(&setup.user1);
    }

    let state = setup.client.get_account_state(&setup.user1).unwrap();
    assert_eq!(state.bets, 4);

    // Now can record 1 more to reach cap
    setup.client.record_bet(&setup.user1);
    let state = setup.client.get_account_state(&setup.user1).unwrap();
    assert_eq!(state.bets, 5);

    // But not beyond
    assert_eq!(
        setup.client.try_record_bet(&setup.user1),
        Ok(Err(MonitorError::BetCapExceeded))
    );
}

/// **Ordering path**: Verify that resource types are truly independent.
/// Exceeding one type's cap should not affect others.
#[test]
fn test_sequence_resource_type_independence() {
    let (_env, setup) = setup();

    // Set all caps low and different
    setup
        .client
        .set_caps(&setup.admin, &CapType::Bets, &1u32);
    setup
        .client
        .set_caps(&setup.admin, &CapType::Positions, &2u32);
    setup
        .client
        .set_caps(&setup.admin, &CapType::Subscriptions, &3u32);

    // Fill bets (cap = 1)
    setup.client.record_bet(&setup.user1);
    assert_eq!(
        setup.client.try_record_bet(&setup.user1),
        Ok(Err(MonitorError::BetCapExceeded))
    );

    // Should still be able to record positions (cap = 2)
    setup.client.record_position(&setup.user1);
    setup.client.record_position(&setup.user1);
    assert_eq!(
        setup.client.try_record_position(&setup.user1),
        Ok(Err(MonitorError::PositionCapExceeded))
    );

    // Should still be able to record subscriptions (cap = 3)
    setup.client.record_subscription(&setup.user1);
    setup.client.record_subscription(&setup.user1);
    setup.client.record_subscription(&setup.user1);
    assert_eq!(
        setup.client.try_record_subscription(&setup.user1),
        Ok(Err(MonitorError::SubscriptionCapExceeded))
    );

    let state = setup.client.get_account_state(&setup.user1).unwrap();
    assert_eq!(
        state,
        AccountState {
            bets: 1,
            positions: 2,
            subscriptions: 3,
        }
    );
}

/// **Ordering path**: Verify that all three resource types respect their caps
/// independently under the same load.
#[test]
fn test_sequence_all_three_resource_caps_simultaneous() {
    let (_env, setup) = setup();

    let caps_to_set = vec![
        (CapType::Bets, 3u32),
        (CapType::Positions, 2u32),
        (CapType::Subscriptions, 4u32),
    ];

    for (cap_type, cap_value) in caps_to_set {
        setup
            .client
            .set_caps(&setup.admin, &cap_type, &cap_value);
    }

    // Record up to each cap
    for _ in 0..3 {
        setup.client.record_bet(&setup.user1);
    }
    for _ in 0..2 {
        setup.client.record_position(&setup.user1);
    }
    for _ in 0..4 {
        setup.client.record_subscription(&setup.user1);
    }

    let state = setup.client.get_account_state(&setup.user1).unwrap();
    assert_eq!(state.bets, 3);
    assert_eq!(state.positions, 2);
    assert_eq!(state.subscriptions, 4);

    // All three should now reject
    assert_eq!(
        setup.client.try_record_bet(&setup.user1),
        Ok(Err(MonitorError::BetCapExceeded))
    );
    assert_eq!(
        setup.client.try_record_position(&setup.user1),
        Ok(Err(MonitorError::PositionCapExceeded))
    );
    assert_eq!(
        setup.client.try_record_subscription(&setup.user1),
        Ok(Err(MonitorError::SubscriptionCapExceeded))
    );
}

// ---------------------------------------------------------------------------
// §6 COMPLEX WORKFLOWS
// ---------------------------------------------------------------------------

/// **Complex workflow**: Interleaved record/remove operations on mixed
/// resources for multiple users, with cap changes interspersed.
#[test]
fn test_sequence_complex_workflow_all_operations() {
    let (_env, setup) = setup();

    // User1: build up mixed resources
    setup.client.record_bet(&setup.user1);
    setup.client.record_bet(&setup.user1);
    setup.client.record_position(&setup.user1);
    setup.client.record_subscription(&setup.user1);
    setup.client.record_subscription(&setup.user1);

    // User2: start simple
    setup.client.record_bet(&setup.user2);

    // Admin: lower bet cap to 1
    setup
        .client
        .set_caps(&setup.admin, &CapType::Bets, &1u32);

    // User1 should now be blocked from recording bets (has 2)
    assert_eq!(
        setup.client.try_record_bet(&setup.user1),
        Ok(Err(MonitorError::BetCapExceeded))
    );

    // User2 should also be blocked (has 1, cap is 1)
    assert_eq!(
        setup.client.try_record_bet(&setup.user2),
        Ok(Err(MonitorError::BetCapExceeded))
    );

    // User1 removes a bet
    setup.client.remove_bet(&setup.user1);

    // User1 can now record one more (goes back to 2, but cap is 1)
    // ... wait, that doesn't make sense. Let me re-check the logic.
    // If user1 has 2 bets and cap is 1, user1 is at 1 after removal.
    // Can user1 record? No, because 1 >= 1 (cap).
    assert_eq!(
        setup.client.try_record_bet(&setup.user1),
        Ok(Err(MonitorError::BetCapExceeded))
    );

    // Remove another bet to go to 0
    setup.client.remove_bet(&setup.user1);

    // Now user1 can record 1
    let count = setup.client.record_bet(&setup.user1);
    assert_eq!(count, 1);

    // And now should be blocked
    assert_eq!(
        setup.client.try_record_bet(&setup.user1),
        Ok(Err(MonitorError::BetCapExceeded))
    );

    // User1 still has positions and subscriptions (unchanged)
    let state = setup.client.get_account_state(&setup.user1).unwrap();
    assert_eq!(state.bets, 1);
    assert_eq!(state.positions, 1);
    assert_eq!(state.subscriptions, 2);

    // Raise bet cap back
    setup
        .client
        .set_caps(&setup.admin, &CapType::Bets, &10u32);

    // User1 can now record more bets
    for _ in 0..8 {
        setup.client.record_bet(&setup.user1);
    }

    let state = setup.client.get_account_state(&setup.user1).unwrap();
    assert_eq!(state.bets, 9);
    assert_eq!(state.positions, 1);
    assert_eq!(state.subscriptions, 2);
}

/// **Complex workflow**: Stress test with many record/remove cycles.
/// Verify state consistency after a long sequence of alternating ops.
#[test]
fn test_sequence_many_cycles_record_remove_interleaved() {
    let (_env, setup) = setup();

    // Set up a moderate cap
    setup
        .client
        .set_caps(&setup.admin, &CapType::Bets, &5u32);

    // Cycle: record 3, remove 1, record 2, remove 1, etc.
    // Expected progression: 3, 2, 4, 3, 5, 4, 5, 4, 5, ...
    let mut expected_counts = vec![3, 2, 4, 3, 5, 4, 5, 4, 5];

    let mut actions = vec![
        ("record", 1),
        ("record", 1),
        ("record", 1),
        ("remove", 1),
        ("record", 2),
        ("remove", 1),
        ("record", 1),
        ("remove", 1),
        ("record", 1),
    ];

    for (action, count) in &actions {
        match *action {
            "record" => {
                for _ in 0..*count {
                    setup.client.record_bet(&setup.user1);
                }
            }
            "remove" => {
                for _ in 0..*count {
                    setup.client.remove_bet(&setup.user1);
                }
            }
            _ => {}
        }

        let state = setup.client.get_account_state(&setup.user1).unwrap();
        assert_eq!(state.bets, expected_counts.remove(0));
    }

    // After all cycles, state should be as expected
    let final_state = setup.client.get_account_state(&setup.user1).unwrap();
    assert_eq!(final_state.bets, 5);
}

/// **Complex workflow**: Large number of users, different cap configurations.
#[test]
fn test_sequence_many_users_different_caps() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().set(ledger_info());

    let admin = Address::generate(&env);
    let users: Vec<Address> = (0..10).map(|_| Address::generate(&env)).collect();

    let contract_id = env.register_contract(None, MonitorContract);
    let client = MonitorContractClient::new(&env, &contract_id);
    client.initialize(&admin);

    // Set caps at different levels
    let cap_configs = vec![
        (CapType::Bets, 5u32),
        (CapType::Positions, 3u32),
        (CapType::Subscriptions, 7u32),
    ];

    for (cap_type, cap_value) in cap_configs {
        client.set_caps(&admin, &cap_type, &cap_value);
    }

    // Each user records a different number of each resource
    for (i, user) in users.iter().enumerate() {
        let bets_count = (i % 5) + 1;
        let positions_count = ((i + 1) % 3) + 1;
        let subscriptions_count = ((i + 2) % 7) + 1;

        for _ in 0..bets_count {
            client.record_bet(user);
        }
        for _ in 0..positions_count {
            client.record_position(user);
        }
        for _ in 0..subscriptions_count {
            client.record_subscription(user);
        }
    }

    // Verify all states are as expected
    for (i, user) in users.iter().enumerate() {
        let bets_count = ((i % 5) + 1) as u32;
        let positions_count = (((i + 1) % 3) + 1) as u32;
        let subscriptions_count = (((i + 2) % 7) + 1) as u32;

        let state = client.get_account_state(user).unwrap();
        assert_eq!(state.bets, bets_count);
        assert_eq!(state.positions, positions_count);
        assert_eq!(state.subscriptions, subscriptions_count);
    }
}
