#![cfg(test)]

use admin::{AdminContract, AdminContractClient, ContractError};
use soroban_sdk::{testutils::Address as _, Address, Env, Symbol};

fn setup(env: &Env) -> (AdminContractClient<'_>, Address) {
    env.mock_all_auths();
    let contract_id = env.register(AdminContract, ());
    let client = AdminContractClient::new(env, &contract_id);
    let admin = Address::generate(env);
    client.initialize(&admin);
    (client, admin)
}

#[test]
fn timelock_cannot_be_bypassed_via_repropolse() {
    let env = Env::default();
    let (client, admin) = setup(&env);

    env.ledger().with_mut(|ledger| {
        ledger.timestamp = 1000;
    });

    let new_admin = Address::generate(&env);
    
    // First proposal
    client.propose_ownership(&admin, &new_admin);
    let pending1 = client.pending_ownership().expect("should have pending");
    
    // Try to re-propose to restart the timer
    let result = client.try_propose_ownership(&admin, &new_admin);
    assert!(result.is_ok(), "re-proposing same admin should be allowed");
    
    let pending2 = client.pending_ownership().expect("should still have pending");
    
    // The new proposal should have a fresh timelock
    // but still must wait the full period from the new timestamp
    assert_eq!(pending2.proposed_at, pending1.proposed_at,
        "re-proposal should update the timelock");

    // Even at the old boundary, should still be locked
    env.ledger().with_mut(|ledger| {
        ledger.timestamp = pending1.accept_after - 1;
    });
    assert_eq!(
        client.try_accept_ownership(&new_admin),
        Err(Ok(ContractError::OwnershipTransferTimelocked)),
        "should still be timelocked"
    );
}

#[test]
fn timelock_cannot_be_bypassed_via_cancel_and_reprosepose() {
    let env = Env::default();
    let (client, admin) = setup(&env);

    env.ledger().with_mut(|ledger| {
        ledger.timestamp = 1000;
    });

    let new_admin = Address::generate(&env);
    
    // Propose
    client.propose_ownership(&admin, &new_admin);
    let pending1 = client.pending_ownership().expect("should have pending");

    // Cancel at some point
    env.ledger().with_mut(|ledger| {
        ledger.timestamp = 1500;
    });
    client.cancel_ownership_transfer(&admin);
    assert!(client.pending_ownership().is_none(), "should be cancelled");

    // Immediately re-propose
    let result = client.propose_ownership(&admin, &new_admin);
    assert!(result.is_ok(), "re-proposal should succeed");

    let pending2 = client.pending_ownership().expect("should have new pending");
    
    // The new timelock should start from 1500
    assert_eq!(pending2.proposed_at, 1500, "new proposal should have current timestamp");
    assert_eq!(
        pending2.accept_after,
        1500 + admin::OWNERSHIP_TRANSFER_TIMELOCK_SECONDS,
        "new timelock should be from new proposed_at"
    );

    // Even though old timelock would have expired at 1000 + 86400,
    // new timelock is 1500 + 86400, so we still can't accept early
    env.ledger().with_mut(|ledger| {
        ledger.timestamp = pending1.accept_after - 1;
    });
    assert_eq!(
        client.try_accept_ownership(&new_admin),
        Err(Ok(ContractError::OwnershipTransferTimelocked)),
        "new timelock should not expire just because old one would have"
    );
}

#[test]
fn timelock_cannot_be_bypassed_via_different_new_admin() {
    let env = Env::default();
    let (client, admin) = setup(&env);

    env.ledger().with_mut(|ledger| {
        ledger.timestamp = 1000;
    });

    let admin_a = Address::generate(&env);
    let admin_b = Address::generate(&env);
    
    // Propose to admin_a
    client.propose_ownership(&admin, &admin_a);
    let pending_a = client.pending_ownership().expect("should have pending");

    // Try to propose to admin_b (replace proposal)
    client.propose_ownership(&admin, &admin_b);
    let pending_b = client.pending_ownership().expect("should have new pending");
    
    // Both should start from same timestamp
    assert_eq!(pending_a.proposed_at, pending_b.proposed_at, 
        "both proposals at same time");

    // admin_a cannot accept (pending now points to admin_b)
    env.ledger().with_mut(|ledger| {
        ledger.timestamp = pending_a.accept_after;
    });
    
    let result_a = client.try_accept_ownership(&admin_a);
    assert_eq!(result_a, Err(Ok(ContractError::Unauthorized)),
        "old proposed admin should not be able to accept when replaced");

    // admin_b can accept at the boundary
    let result_b = client.accept_ownership(&admin_b);
    assert!(result_b.is_ok(), "new proposed admin should accept at boundary");
}

#[test]
fn timelock_boundaries_enforce_exact_seconds() {
    let env = Env::default();
    let (client, admin) = setup(&env);

    env.ledger().with_mut(|ledger| {
        ledger.timestamp = 50_000;
    });

    let new_admin = Address::generate(&env);
    client.propose_ownership(&admin, &new_admin);
    let pending = client.pending_ownership().expect("should have pending");

    // The timelock is 86400 seconds
    let expected_accept_after = 50_000 + 86_400;
    assert_eq!(pending.accept_after, expected_accept_after, 
        "timelock should be exactly 86400 seconds");

    // Try at boundary - 1
    env.ledger().with_mut(|ledger| {
        ledger.timestamp = expected_accept_after - 1;
    });
    assert_eq!(
        client.try_accept_ownership(&new_admin),
        Err(Ok(ContractError::OwnershipTransferTimelocked))
    );

    // Try at boundary
    env.ledger().with_mut(|ledger| {
        ledger.timestamp = expected_accept_after;
    });
    assert!(client.accept_ownership(&new_admin).is_ok());
}

#[test]
fn multiple_proposals_latest_is_active() {
    let env = Env::default();
    let (client, admin) = setup(&env);

    env.ledger().with_mut(|ledger| {
        ledger.timestamp = 10_000;
    });

    let admin_a = Address::generate(&env);
    let admin_b = Address::generate(&env);
    let admin_c = Address::generate(&env);

    // First proposal to admin_a
    client.propose_ownership(&admin, &admin_a);
    env.ledger().with_mut(|ledger| {
        ledger.timestamp = 20_000;
    });

    // Replace with admin_b
    client.propose_ownership(&admin, &admin_b);
    env.ledger().with_mut(|ledger| {
        ledger.timestamp = 30_000;
    });

    // Replace with admin_c
    client.propose_ownership(&admin, &admin_c);

    let pending = client.pending_ownership().expect("should have pending");
    
    // Only admin_c should be in pending
    assert_eq!(pending.new_admin, admin_c);
    assert_eq!(pending.proposed_at, 30_000);
    
    // admin_c can accept after timelock from 30_000
    let accept_after = 30_000 + admin::OWNERSHIP_TRANSFER_TIMELOCK_SECONDS;
    env.ledger().with_mut(|ledger| {
        ledger.timestamp = accept_after;
    });
    
    assert!(client.accept_ownership(&admin_c).is_ok());
    assert_eq!(client.admin(), Ok(admin_c));
}

#[test]
fn cooldown_does_not_affect_ownership_timelock() {
    let env = Env::default();
    let (client, admin) = setup(&env);

    env.ledger().with_mut(|ledger| {
        ledger.timestamp = 1000;
    });

    // Set long cooldown
    client.set_admin_cooldown(&admin, &10_000);

    // Propose ownership (should succeed despite cooldown)
    let new_admin = Address::generate(&env);
    let result = client.try_propose_ownership(&admin, &new_admin);
    assert!(result.is_ok(), "propose_ownership should succeed despite cooldown");

    let pending = client.pending_ownership().expect("should have pending");

    // Ownership transfer should use its own timelock, not cooldown
    env.ledger().with_mut(|ledger| {
        ledger.timestamp = pending.accept_after;
    });

    // Should be able to accept even though cooldown would still be active
    assert!(client.accept_ownership(&new_admin).is_ok(),
        "ownership timelock is independent of cooldown");
}

#[test]
fn acceptance_is_one_time_operation() {
    let env = Env::default();
    let (client, admin) = setup(&env);

    env.ledger().with_mut(|ledger| {
        ledger.timestamp = 1000;
    });

    let new_admin = Address::generate(&env);
    client.propose_ownership(&admin, &new_admin);
    
    let pending = client.pending_ownership().expect("should have pending");
    env.ledger().with_mut(|ledger| {
        ledger.timestamp = pending.accept_after;
    });

    // First acceptance
    assert!(client.accept_ownership(&new_admin).is_ok());
    assert!(client.pending_ownership().is_none(), "pending should be cleared");

    // Try to accept again
    let result = client.try_accept_ownership(&new_admin);
    assert_eq!(result, Err(Ok(ContractError::OwnershipTransferNotProposed)),
        "cannot accept twice");
}

#[test]
fn accepting_before_exact_boundary_timestamp_fails() {
    let env = Env::default();
    let (client, admin) = setup(&env);

    env.ledger().with_mut(|ledger| {
        ledger.timestamp = 100_000;
    });

    let new_admin = Address::generate(&env);
    client.propose_ownership(&admin, &new_admin);
    let pending = client.pending_ownership().expect("should have pending");

    // Try at every millisecond... well, second before boundary
    for offset in 1..1000 {
        env.ledger().with_mut(|ledger| {
            ledger.timestamp = pending.accept_after - offset;
        });
        assert_eq!(
            client.try_accept_ownership(&new_admin),
            Err(Ok(ContractError::OwnershipTransferTimelocked)),
            "should fail at timestamp {}", pending.accept_after - offset
        );
    }

    // Now at exact boundary
    env.ledger().with_mut(|ledger| {
        ledger.timestamp = pending.accept_after;
    });
    assert!(client.accept_ownership(&new_admin).is_ok(),
        "should succeed at exact boundary");
}
