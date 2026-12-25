#![cfg(test)]

use admin::{AdminContract, AdminContractClient, ContractError, PendingOwnership};
use soroban_sdk::{testutils::Address as _, Address, Env, Symbol};

fn setup(env: &Env) -> (AdminContractClient<'_>, Address) {
    env.mock_all_auths();
    let contract_id = env.register(AdminContract, ());
    let client = AdminContractClient::new(env, &contract_id);
    let admin = Address::generate(env);
    client.initialize(&admin);
    (client, admin)
}

/// Test successful ownership transfer proposal and acceptance
#[test]
fn ownership_transfer_success_path() {
    let env = Env::default();
    let (client, old_admin) = setup(&env);
    let new_admin = Address::generate(&env);

    // Propose ownership transfer
    let result = client.try_propose_ownership(&old_admin, &new_admin);
    assert_eq!(result, Ok(Ok(())), "proposal should succeed");

    // Verify pending ownership is stored
    let pending = client
        .pending_ownership()
        .expect("pending ownership should be stored");
    assert_eq!(pending.new_admin, new_admin);

    // Admin should still be the old one
    assert_eq!(client.admin(), Ok(old_admin.clone()));

    // Fast forward time past the timelock
    env.ledger()
        .with_mut(|ledger| ledger.timestamp = pending.accept_after);

    // Accept the transfer
    let result = client.try_accept_ownership(&new_admin);
    assert_eq!(result, Ok(Ok(())), "accept should succeed after timelock");

    // Admin should now be the new one
    assert_eq!(client.admin(), Ok(new_admin.clone()));

    // Pending ownership should be cleared
    assert!(
        client.pending_ownership().is_none(),
        "pending ownership should be cleared after acceptance"
    );
}

/// Test that proposing ownership transfer with self as new admin is rejected
#[test]
fn ownership_transfer_rejects_self_transfer_proposal() {
    let env = Env::default();
    let (client, admin) = setup(&env);

    let result = client.try_propose_ownership(&admin, &admin);
    assert_eq!(
        result,
        Err(Ok(ContractError::InvalidNewOwner)),
        "self-transfer should be rejected"
    );

    // Verify no pending ownership is stored
    assert!(
        client.pending_ownership().is_none(),
        "no pending ownership should exist after rejected proposal"
    );

    // Verify current admin is unchanged
    assert_eq!(client.admin(), Ok(admin));
}

/// Test that accepting ownership without a proposal fails and state remains unchanged
#[test]
fn ownership_transfer_rollback_on_accept_without_proposal() {
    let env = Env::default();
    let (client, admin) = setup(&env);
    let stranger = Address::generate(&env);

    // Try to accept without proposing
    let result = client.try_accept_ownership(&stranger);
    assert_eq!(
        result,
        Err(Ok(ContractError::OwnershipTransferNotProposed)),
        "accept without proposal should fail"
    );

    // Verify admin is still the original
    assert_eq!(client.admin(), Ok(admin));

    // Verify no pending ownership exists
    assert!(
        client.pending_ownership().is_none(),
        "no pending ownership should exist"
    );
}

/// Test that unauthorized caller cannot propose ownership transfer
#[test]
fn ownership_transfer_rollback_on_unauthorized_proposal() {
    let env = Env::default();
    let (client, admin) = setup(&env);
    let new_admin = Address::generate(&env);
    let unauthorized = Address::generate(&env);

    // Try to propose as unauthorized caller
    let result = client.try_propose_ownership(&unauthorized, &new_admin);
    assert_eq!(
        result,
        Err(Ok(ContractError::Unauthorized)),
        "unauthorized caller should be rejected"
    );

    // Verify admin is unchanged
    assert_eq!(client.admin(), Ok(admin));

    // Verify no pending ownership exists
    assert!(
        client.pending_ownership().is_none(),
        "no pending ownership should be staged after failed proposal"
    );
}

/// Test that accepting ownership before timelock expires fails and state rolls back
#[test]
fn ownership_transfer_rollback_on_premature_acceptance() {
    let env = Env::default();
    let (client, old_admin) = setup(&env);
    let new_admin = Address::generate(&env);

    // Propose ownership transfer
    client.propose_ownership(&old_admin, &new_admin);
    let pending = client
        .pending_ownership()
        .expect("pending ownership should be stored");

    // Try to accept before timelock expires
    let result = client.try_accept_ownership(&new_admin);
    assert_eq!(
        result,
        Err(Ok(ContractError::OwnershipTransferTimelocked)),
        "accept before timelock should fail"
    );

    // Verify admin is still the old one
    assert_eq!(
        client.admin(),
        Ok(old_admin.clone()),
        "admin should remain unchanged after premature acceptance attempt"
    );

    // Verify pending ownership is still stored and unchanged
    let still_pending = client
        .pending_ownership()
        .expect("pending ownership should still be stored");
    assert_eq!(
        still_pending.new_admin, new_admin,
        "pending new_admin should be unchanged"
    );
    assert_eq!(
        still_pending.proposed_at, pending.proposed_at,
        "proposed_at should be unchanged"
    );
    assert_eq!(
        still_pending.accept_after, pending.accept_after,
        "accept_after should be unchanged"
    );
}

/// Test that wrong candidate cannot accept the pending ownership transfer
#[test]
fn ownership_transfer_rollback_on_wrong_candidate_acceptance() {
    let env = Env::default();
    let (client, old_admin) = setup(&env);
    let new_admin = Address::generate(&env);
    let wrong_candidate = Address::generate(&env);

    // Propose ownership transfer
    client.propose_ownership(&old_admin, &new_admin);
    let pending = client
        .pending_ownership()
        .expect("pending ownership should be stored");

    // Fast forward past timelock
    env.ledger()
        .with_mut(|ledger| ledger.timestamp = pending.accept_after);

    // Try to accept as wrong candidate
    let result = client.try_accept_ownership(&wrong_candidate);
    assert_eq!(
        result,
        Err(Ok(ContractError::Unauthorized)),
        "wrong candidate should be rejected"
    );

    // Verify admin is still the old one
    assert_eq!(
        client.admin(),
        Ok(old_admin.clone()),
        "admin should remain unchanged"
    );

    // Verify pending ownership is still stored
    assert!(
        client.pending_ownership().is_some(),
        "pending ownership should still be stored"
    );
}

/// Test that canceling a proposed transfer removes the pending ownership
#[test]
fn ownership_transfer_cancel_clears_pending() {
    let env = Env::default();
    let (client, admin) = setup(&env);
    let new_admin = Address::generate(&env);

    // Propose ownership transfer
    client.propose_ownership(&admin, &new_admin);
    assert!(
        client.pending_ownership().is_some(),
        "pending ownership should exist"
    );

    // Cancel the transfer
    let result = client.try_cancel_ownership_transfer(&admin);
    assert_eq!(result, Ok(Ok(())), "cancellation should succeed");

    // Verify pending ownership is cleared
    assert!(
        client.pending_ownership().is_none(),
        "pending ownership should be cleared"
    );

    // Verify admin is unchanged
    assert_eq!(client.admin(), Ok(admin));
}

/// Test that unauthorized caller cannot cancel ownership transfer
#[test]
fn ownership_transfer_rollback_on_unauthorized_cancel() {
    let env = Env::default();
    let (client, admin) = setup(&env);
    let new_admin = Address::generate(&env);
    let unauthorized = Address::generate(&env);

    // Propose ownership transfer
    client.propose_ownership(&admin, &new_admin);
    let pending_before = client
        .pending_ownership()
        .expect("pending ownership should be stored");

    // Try to cancel as unauthorized
    let result = client.try_cancel_ownership_transfer(&unauthorized);
    assert_eq!(
        result,
        Err(Ok(ContractError::Unauthorized)),
        "unauthorized cancellation should fail"
    );

    // Verify pending ownership is unchanged
    let pending_after = client
        .pending_ownership()
        .expect("pending ownership should still be stored");
    assert_eq!(
        pending_before.new_admin, pending_after.new_admin,
        "pending new_admin should be unchanged"
    );
}

/// Test that canceling a non-existent transfer proposal fails
#[test]
fn ownership_transfer_rollback_on_cancel_without_proposal() {
    let env = Env::default();
    let (client, admin) = setup(&env);

    // Try to cancel when no transfer is pending
    let result = client.try_cancel_ownership_transfer(&admin);
    assert_eq!(
        result,
        Err(Ok(ContractError::OwnershipTransferNotProposed)),
        "cancel without proposal should fail"
    );

    // Verify admin is unchanged
    assert_eq!(client.admin(), Ok(admin));
}

/// Test boundary: multiple proposals overwrite previous proposals
#[test]
fn ownership_transfer_boundary_multiple_proposals() {
    let env = Env::default();
    let (client, admin) = setup(&env);
    let new_admin1 = Address::generate(&env);
    let new_admin2 = Address::generate(&env);

    // First proposal
    client.propose_ownership(&admin, &new_admin1);
    let pending1 = client
        .pending_ownership()
        .expect("first proposal should be stored");

    // Second proposal overwrites the first
    client.propose_ownership(&admin, &new_admin2);
    let pending2 = client
        .pending_ownership()
        .expect("second proposal should be stored");

    // Verify the new proposal replaced the old one
    assert_eq!(pending2.new_admin, new_admin2);
    assert_ne!(pending2.new_admin, new_admin1);

    // The timelock should be recalculated
    assert!(pending2.accept_after >= pending1.accept_after);

    // Fast forward to the new timelock
    env.ledger()
        .with_mut(|ledger| ledger.timestamp = pending2.accept_after);

    // Accept should work with the new admin
    let result = client.try_accept_ownership(&new_admin2);
    assert_eq!(result, Ok(Ok(())), "accept should succeed for new proposal");

    // Verify admin is now new_admin2
    assert_eq!(client.admin(), Ok(new_admin2));
}

/// Test that accepting past the first timelock still works (no second timelock)
#[test]
fn ownership_transfer_boundary_acceptance_at_exact_timelock() {
    let env = Env::default();
    let (client, old_admin) = setup(&env);
    let new_admin = Address::generate(&env);

    // Propose
    client.propose_ownership(&old_admin, &new_admin);
    let pending = client
        .pending_ownership()
        .expect("pending ownership should be stored");

    // Set time to exact timelock boundary
    env.ledger()
        .with_mut(|ledger| ledger.timestamp = pending.accept_after);

    // Accept should succeed at exact boundary
    let result = client.try_accept_ownership(&new_admin);
    assert_eq!(result, Ok(Ok(())), "accept should succeed at exact timelock");

    assert_eq!(client.admin(), Ok(new_admin));
}

/// Test that accepting one second before timelock fails
#[test]
fn ownership_transfer_boundary_acceptance_one_second_early() {
    let env = Env::default();
    let (client, old_admin) = setup(&env);
    let new_admin = Address::generate(&env);

    // Propose
    client.propose_ownership(&old_admin, &new_admin);
    let pending = client
        .pending_ownership()
        .expect("pending ownership should be stored");

    // Set time to one second before timelock
    env.ledger().with_mut(|ledger| {
        ledger.timestamp = pending.accept_after.saturating_sub(1);
    });

    // Accept should fail
    let result = client.try_accept_ownership(&new_admin);
    assert_eq!(
        result,
        Err(Ok(ContractError::OwnershipTransferTimelocked)),
        "accept one second before timelock should fail"
    );

    // Admin should remain unchanged
    assert_eq!(client.admin(), Ok(old_admin));
}

/// Test that transfer_ownership (compatibility entrypoint) behaves like propose_ownership
#[test]
fn ownership_transfer_compatibility_entrypoint() {
    let env = Env::default();
    let (client, admin) = setup(&env);
    let new_admin = Address::generate(&env);

    // Use transfer_ownership (compatibility wrapper)
    let result = client.try_transfer_ownership(&admin, &new_admin);
    assert_eq!(
        result,
        Ok(Ok(())),
        "transfer_ownership should behave like propose_ownership"
    );

    // Verify pending ownership is stored
    assert!(
        client.pending_ownership().is_some(),
        "pending ownership should be stored"
    );

    // Verify current admin is unchanged
    assert_eq!(client.admin(), Ok(admin));
}
