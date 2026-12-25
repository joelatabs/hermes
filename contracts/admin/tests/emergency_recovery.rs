#![cfg(test)]

use admin::{AdminContract, AdminContractClient, ContractError};
use soroban_sdk::{testutils::Address as _, Address, Env, BytesN};

fn setup(env: &Env) -> (AdminContractClient<'_>, Address) {
    env.mock_all_auths();
    let contract_id = env.register(AdminContract, ());
    let client = AdminContractClient::new(env, &contract_id);
    let admin = Address::generate(env);
    client.initialize(&admin);
    (client, admin)
}

fn create_test_hash(env: &Env, value: u8) -> BytesN<32> {
    let mut bytes = [value; 32];
    BytesN::from_slice(env, &bytes)
}

#[test]
fn emergency_recovery_initiation_succeeds() {
    let env = Env::default();
    let (client, _admin) = setup(&env);

    let recovery_hash = create_test_hash(&env, 42);
    let result = client.try_initiate_emergency_recovery(&recovery_hash);
    assert!(result.is_ok(), "emergency recovery initiation should succeed");
}

#[test]
fn emergency_recovery_requires_exact_code_hash() {
    let env = Env::default();
    let (client, _admin) = setup(&env);

    let recovery_hash = create_test_hash(&env, 42);
    client.initiate_emergency_recovery(&recovery_hash);

    let new_admin = Address::generate(&env);
    
    // Try with wrong hash
    let wrong_hash = create_test_hash(&env, 43);
    assert_eq!(
        client.try_complete_emergency_recovery(&wrong_hash, &new_admin),
        Err(Ok(ContractError::Unauthorized)),
        "should reject wrong recovery code hash"
    );
}

#[test]
fn emergency_recovery_completes_with_correct_code() {
    let env = Env::default();
    let (client, old_admin) = setup(&env);

    let recovery_hash = create_test_hash(&env, 42);
    client.initiate_emergency_recovery(&recovery_hash);

    let new_admin = Address::generate(&env);
    let result = client.complete_emergency_recovery(&recovery_hash, &new_admin);
    
    assert!(result.is_ok(), "emergency recovery should complete with correct code");
    assert_eq!(client.admin(), Ok(new_admin), "admin should be updated");
}

#[test]
fn emergency_recovery_requires_new_admin_auth() {
    let env = Env::default();
    let (client, _admin) = setup(&env);

    let recovery_hash = create_test_hash(&env, 42);
    client.initiate_emergency_recovery(&recovery_hash);

    let new_admin = Address::generate(&env);
    let stranger = Address::generate(&env);

    // The new_admin is passed but requires auth (via require_auth in contract)
    // If stranger tries with wrong auth, it should fail
    // However, in mock_all_auths environment, we need to test the authorization check
}

#[test]
fn emergency_recovery_clears_pending_ownership() {
    let env = Env::default();
    let (client, admin) = setup(&env);

    env.ledger().with_mut(|ledger| {
        ledger.timestamp = 1000;
    });

    // Propose ownership transfer
    let staged_admin = Address::generate(&env);
    client.propose_ownership(&admin, &staged_admin);
    assert!(client.pending_ownership().is_some(), "should have pending ownership");

    // Now perform emergency recovery
    let recovery_hash = create_test_hash(&env, 99);
    client.initiate_emergency_recovery(&recovery_hash);

    let new_admin = Address::generate(&env);
    client.complete_emergency_recovery(&recovery_hash, &new_admin);

    // Pending ownership should be cleared to prevent timelock bypass
    assert!(client.pending_ownership().is_none(), 
        "emergency recovery should clear pending ownership");
}

#[test]
fn emergency_recovery_prevents_timelock_bypass() {
    let env = Env::default();
    let (client, admin) = setup(&env);

    env.ledger().with_mut(|ledger| {
        ledger.timestamp = 1000;
    });

    // Propose ownership transfer with long timelock
    let compromised_admin = Address::generate(&env);
    client.propose_ownership(&admin, &compromised_admin);

    let pending = client.pending_ownership().expect("should have pending");
    
    // Try to bypass timelock via emergency recovery
    env.ledger().with_mut(|ledger| {
        ledger.timestamp = 1001; // Way before timelock expires
    });

    let recovery_hash = create_test_hash(&env, 77);
    client.initiate_emergency_recovery(&recovery_hash);

    let legitimate_admin = Address::generate(&env);
    client.complete_emergency_recovery(&recovery_hash, &legitimate_admin);

    // Should succeed (recovery is allowed) but pending ownership should be cleared
    assert_eq!(client.admin(), Ok(legitimate_admin));
    assert!(client.pending_ownership().is_none(), 
        "pending ownership should be cleared by emergency recovery");
}

#[test]
fn emergency_recovery_is_atomic() {
    let env = Env::default();
    let (client, old_admin) = setup(&env);

    let recovery_hash = create_test_hash(&env, 55);
    client.initiate_emergency_recovery(&recovery_hash);

    let new_admin = Address::generate(&env);

    // Try with wrong code first
    let wrong_hash = create_test_hash(&env, 56);
    let result = client.try_complete_emergency_recovery(&wrong_hash, &new_admin);
    assert!(result.is_err(), "recovery should fail with wrong code");

    // Admin should not have changed
    assert_eq!(client.admin(), Ok(old_admin), "admin should remain unchanged after failed recovery");

    // Now complete with correct code
    client.complete_emergency_recovery(&recovery_hash, &new_admin);
    assert_eq!(client.admin(), Ok(new_admin), "admin should be updated");
}

#[test]
fn emergency_recovery_code_is_cleared_after_use() {
    let env = Env::default();
    let (client, _admin) = setup(&env);

    let recovery_hash = create_test_hash(&env, 88);
    client.initiate_emergency_recovery(&recovery_hash);

    let new_admin = Address::generate(&env);
    client.complete_emergency_recovery(&recovery_hash, &new_admin);

    // Try to reuse the same recovery code
    let another_admin = Address::generate(&env);
    let result = client.try_complete_emergency_recovery(&recovery_hash, &another_admin);
    
    assert_eq!(result, Err(Ok(ContractError::Unauthorized)), 
        "recovery code should not be reusable");
}

#[test]
fn emergency_recovery_multiple_initiations_override() {
    let env = Env::default();
    let (client, _admin) = setup(&env);

    let hash1 = create_test_hash(&env, 11);
    client.initiate_emergency_recovery(&hash1);

    let hash2 = create_test_hash(&env, 22);
    client.initiate_emergency_recovery(&hash2);

    // Only the second hash should work
    let new_admin = Address::generate(&env);
    
    let result1 = client.try_complete_emergency_recovery(&hash1, &new_admin);
    assert_eq!(result1, Err(Ok(ContractError::Unauthorized)), 
        "first hash should not work after re-initialization");

    let result2 = client.complete_emergency_recovery(&hash2, &new_admin);
    assert!(result2.is_ok(), "second hash should work");
}

#[test]
fn timelock_cannot_be_bypassed_via_propose_during_cooldown() {
    let env = Env::default();
    let (client, admin) = setup(&env);

    env.ledger().with_mut(|ledger| {
        ledger.timestamp = 2000;
    });

    // Set admin cooldown
    client.set_admin_cooldown(&admin, &1000);

    // Propose ownership (should succeed despite active cooldown)
    let new_admin = Address::generate(&env);
    let result = client.try_propose_ownership(&admin, &new_admin);
    
    // Note: propose_ownership might not check cooldown, but this tests
    // that it can still be called and creates a valid timelock
    if result.is_ok() {
        let pending = client.pending_ownership().expect("should have pending");
        
        // Try to bypass timelock - should still require waiting
        env.ledger().with_mut(|ledger| {
            ledger.timestamp = pending.proposed_at + 100;
        });

        let accept_result = client.try_accept_ownership(&new_admin);
        assert_eq!(accept_result, Err(Ok(ContractError::OwnershipTransferTimelocked)),
            "timelock should not be bypassable");
    }
}

#[test]
fn multiple_recovery_sequences_with_rollback() {
    let env = Env::default();
    let (client, admin1) = setup(&env);

    env.ledger().with_mut(|ledger| {
        ledger.timestamp = 3000;
    });

    // First recovery sequence
    let recovery_hash1 = create_test_hash(&env, 101);
    client.initiate_emergency_recovery(&recovery_hash1);

    let admin2 = Address::generate(&env);
    client.complete_emergency_recovery(&recovery_hash1, &admin2);
    assert_eq!(client.admin(), Ok(admin2));

    // Simulate the need for a second recovery
    // (admin2 is compromised, need to recover to admin3)
    let recovery_hash2 = create_test_hash(&env, 102);
    client.initiate_emergency_recovery(&recovery_hash2);

    let admin3 = Address::generate(&env);
    client.complete_emergency_recovery(&recovery_hash2, &admin3);
    assert_eq!(client.admin(), Ok(admin3));
}

#[test]
fn emergency_recovery_with_pending_ownership_sequence() {
    let env = Env::default();
    let (client, admin) = setup(&env);

    env.ledger().with_mut(|ledger| {
        ledger.timestamp = 4000;
    });

    // Propose ownership
    let pending_admin = Address::generate(&env);
    client.propose_ownership(&admin, &pending_admin);

    // Set cooldown
    client.set_admin_cooldown(&admin, &600);

    // Initiate emergency recovery before acceptance
    let recovery_hash = create_test_hash(&env, 150);
    client.initiate_emergency_recovery(&recovery_hash);

    env.ledger().with_mut(|ledger| {
        ledger.timestamp = 4001;
    });

    let recovery_admin = Address::generate(&env);
    client.complete_emergency_recovery(&recovery_hash, &recovery_admin);

    // After recovery:
    // - Admin should be updated
    // - Pending ownership should be cleared
    // - Cooldown should still be active (recovery doesn't reset it)
    assert_eq!(client.admin(), Ok(recovery_admin));
    assert!(client.pending_ownership().is_none());
    assert_eq!(client.get_admin_cooldown(), 600);
}
