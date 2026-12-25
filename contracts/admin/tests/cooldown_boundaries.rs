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
fn cooldown_allows_first_action_immediately() {
    let env = Env::default();
    let (client, admin) = setup(&env);

    env.ledger().with_mut(|ledger| {
        ledger.timestamp = 1000;
    });

    client.set_admin_cooldown(&admin, &300);

    let func_name = Symbol::new(&env, "first_action");
    env.ledger().with_mut(|ledger| {
        ledger.timestamp = 1000;
    });

    // First call should succeed
    assert!(client.check_admin_cooldown(&admin, &func_name).is_ok());
}

#[test]
fn cooldown_blocks_action_before_period_elapsed() {
    let env = Env::default();
    let (client, admin) = setup(&env);

    env.ledger().with_mut(|ledger| {
        ledger.timestamp = 1000;
    });

    client.set_admin_cooldown(&admin, &300);

    let func_name = Symbol::new(&env, "action");

    // First action at timestamp 1000
    env.ledger().with_mut(|ledger| {
        ledger.timestamp = 1000;
    });
    assert!(client.check_admin_cooldown(&admin, &func_name).is_ok());

    // Try again before cooldown expires (at 1200)
    env.ledger().with_mut(|ledger| {
        ledger.timestamp = 1200;
    });
    assert_eq!(
        client.try_check_admin_cooldown(&admin, &func_name),
        Err(Ok(ContractError::AdminActionTimelocked))
    );

    // Try at timestamp 1299 (still within cooldown)
    env.ledger().with_mut(|ledger| {
        ledger.timestamp = 1299;
    });
    assert_eq!(
        client.try_check_admin_cooldown(&admin, &func_name),
        Err(Ok(ContractError::AdminActionTimelocked))
    );
}

#[test]
fn cooldown_allows_action_at_exact_boundary() {
    let env = Env::default();
    let (client, admin) = setup(&env);

    env.ledger().with_mut(|ledger| {
        ledger.timestamp = 1000;
    });

    client.set_admin_cooldown(&admin, &300);

    let func_name = Symbol::new(&env, "boundary_action");

    // First action at timestamp 1000
    env.ledger().with_mut(|ledger| {
        ledger.timestamp = 1000;
    });
    assert!(client.check_admin_cooldown(&admin, &func_name).is_ok());

    // Try exactly at the boundary (1000 + 300 = 1300)
    env.ledger().with_mut(|ledger| {
        ledger.timestamp = 1300;
    });
    assert!(client.check_admin_cooldown(&admin, &func_name).is_ok(), 
        "action should succeed at exact boundary timestamp");
}

#[test]
fn cooldown_allows_action_after_boundary() {
    let env = Env::default();
    let (client, admin) = setup(&env);

    env.ledger().with_mut(|ledger| {
        ledger.timestamp = 1000;
    });

    client.set_admin_cooldown(&admin, &300);

    let func_name = Symbol::new(&env, "after_boundary");

    // First action at timestamp 1000
    env.ledger().with_mut(|ledger| {
        ledger.timestamp = 1000;
    });
    assert!(client.check_admin_cooldown(&admin, &func_name).is_ok());

    // Try after boundary (1000 + 300 + 1 = 1301)
    env.ledger().with_mut(|ledger| {
        ledger.timestamp = 1301;
    });
    assert!(client.check_admin_cooldown(&admin, &func_name).is_ok());
}

#[test]
fn failed_cooldown_check_does_not_update_timestamp() {
    let env = Env::default();
    let (client, admin) = setup(&env);

    env.ledger().with_mut(|ledger| {
        ledger.timestamp = 1000;
    });

    client.set_admin_cooldown(&admin, &300);

    let func_name = Symbol::new(&env, "resilient_action");

    // First action at timestamp 1000
    env.ledger().with_mut(|ledger| {
        ledger.timestamp = 1000;
    });
    assert!(client.check_admin_cooldown(&admin, &func_name).is_ok());

    // Try to call again at 1100 (should fail and not update timestamp)
    env.ledger().with_mut(|ledger| {
        ledger.timestamp = 1100;
    });
    assert_eq!(
        client.try_check_admin_cooldown(&admin, &func_name),
        Err(Ok(ContractError::AdminActionTimelocked))
    );

    // Now try at 1200 (before the original boundary at 1300)
    // Should still fail because timestamp was not updated
    env.ledger().with_mut(|ledger| {
        ledger.timestamp = 1200;
    });
    assert_eq!(
        client.try_check_admin_cooldown(&admin, &func_name),
        Err(Ok(ContractError::AdminActionTimelocked))
    );

    // Should succeed at boundary (1300)
    env.ledger().with_mut(|ledger| {
        ledger.timestamp = 1300;
    });
    assert!(client.check_admin_cooldown(&admin, &func_name).is_ok());
}

#[test]
fn different_functions_have_independent_cooldowns() {
    let env = Env::default();
    let (client, admin) = setup(&env);

    env.ledger().with_mut(|ledger| {
        ledger.timestamp = 1000;
    });

    client.set_admin_cooldown(&admin, &300);

    let func_a = Symbol::new(&env, "func_a");
    let func_b = Symbol::new(&env, "func_b");

    // First call to func_a at 1000
    env.ledger().with_mut(|ledger| {
        ledger.timestamp = 1000;
    });
    assert!(client.check_admin_cooldown(&admin, &func_a).is_ok());

    // Try func_b at 1000 (should succeed - independent cooldown)
    assert!(client.check_admin_cooldown(&admin, &func_b).is_ok());

    // Try func_a at 1100 (should fail)
    env.ledger().with_mut(|ledger| {
        ledger.timestamp = 1100;
    });
    assert_eq!(
        client.try_check_admin_cooldown(&admin, &func_a),
        Err(Ok(ContractError::AdminActionTimelocked))
    );

    // Try func_b at 1100 (should fail)
    assert_eq!(
        client.try_check_admin_cooldown(&admin, &func_b),
        Err(Ok(ContractError::AdminActionTimelocked))
    );

    // Both should succeed at their boundaries
    env.ledger().with_mut(|ledger| {
        ledger.timestamp = 1300;
    });
    assert!(client.check_admin_cooldown(&admin, &func_a).is_ok());
    assert!(client.check_admin_cooldown(&admin, &func_b).is_ok());
}

#[test]
fn ownership_transfer_validates_at_exact_timestamp() {
    let env = Env::default();
    let (client, admin) = setup(&env);
    let new_admin = Address::generate(&env);

    env.ledger().with_mut(|ledger| {
        ledger.timestamp = 2000;
    });

    client.propose_ownership(&admin, &new_admin);

    let pending = client.pending_ownership().expect("should have pending");
    
    // Try before timelock expires
    env.ledger().with_mut(|ledger| {
        ledger.timestamp = pending.accept_after - 1;
    });
    assert_eq!(
        client.try_accept_ownership(&new_admin),
        Err(Ok(ContractError::OwnershipTransferTimelocked))
    );

    // Try exactly at timelock boundary
    env.ledger().with_mut(|ledger| {
        ledger.timestamp = pending.accept_after;
    });
    assert!(client.accept_ownership(&new_admin).is_ok(), 
        "should accept ownership at exact timelock boundary");
}

#[test]
fn ownership_transfer_allows_acceptance_after_timelock() {
    let env = Env::default();
    let (client, admin) = setup(&env);
    let new_admin = Address::generate(&env);

    env.ledger().with_mut(|ledger| {
        ledger.timestamp = 3000;
    });

    client.propose_ownership(&admin, &new_admin);

    let pending = client.pending_ownership().expect("should have pending");

    // Accept after timelock (way after)
    env.ledger().with_mut(|ledger| {
        ledger.timestamp = pending.accept_after + 10000;
    });

    assert!(client.accept_ownership(&new_admin).is_ok());
    assert_eq!(client.admin(), Ok(new_admin));
}

#[test]
fn rollback_scenario_with_zero_timestamp() {
    let env = Env::default();
    let (client, admin) = setup(&env);

    env.ledger().with_mut(|ledger| {
        ledger.timestamp = 0;
    });

    client.set_admin_cooldown(&admin, &100);

    let func_name = Symbol::new(&env, "zero_action");

    // First action at timestamp 0
    env.ledger().with_mut(|ledger| {
        ledger.timestamp = 0;
    });
    assert!(client.check_admin_cooldown(&admin, &func_name).is_ok());

    // Try again at 50
    env.ledger().with_mut(|ledger| {
        ledger.timestamp = 50;
    });
    assert_eq!(
        client.try_check_admin_cooldown(&admin, &func_name),
        Err(Ok(ContractError::AdminActionTimelocked))
    );

    // Should succeed at 100 (0 + 100)
    env.ledger().with_mut(|ledger| {
        ledger.timestamp = 100;
    });
    assert!(client.check_admin_cooldown(&admin, &func_name).is_ok());
}

#[test]
fn cooldown_disabled_bypasses_timestamp_checks() {
    let env = Env::default();
    let (client, admin) = setup(&env);

    env.ledger().with_mut(|ledger| {
        ledger.timestamp = 4000;
    });

    client.set_admin_cooldown(&admin, &500);

    let func_name = Symbol::new(&env, "bypass_action");

    // First action
    env.ledger().with_mut(|ledger| {
        ledger.timestamp = 4000;
    });
    assert!(client.check_admin_cooldown(&admin, &func_name).is_ok());

    // Disable cooldown
    client.disable_admin_cooldown(&admin);

    // Should now succeed immediately regardless of timestamp
    env.ledger().with_mut(|ledger| {
        ledger.timestamp = 4001;
    });
    assert!(client.check_admin_cooldown(&admin, &func_name).is_ok());

    // Should continue to succeed
    env.ledger().with_mut(|ledger| {
        ledger.timestamp = 4002;
    });
    assert!(client.check_admin_cooldown(&admin, &func_name).is_ok());
}
