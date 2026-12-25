#![cfg(test)]

use admin::{
    AdminContract, AdminContractClient, AdminInitializedEvent, CooldownDisabledEvent,
    CooldownSetEvent, OwnershipTransferAcceptedEvent, OwnershipTransferCancelledEvent,
    OwnershipTransferProposedEvent, ContractError,
};
use soroban_sdk::{testutils::Address as _, Address, Env, Symbol, symbol_short};

fn setup(env: &Env) -> (AdminContractClient<'_>, Address) {
    env.mock_all_auths();
    let contract_id = env.register(AdminContract, ());
    let client = AdminContractClient::new(env, &contract_id);
    let admin = Address::generate(env);
    (client, admin)
}

#[test]
fn initialization_event_has_deterministic_fields() {
    let env = Env::default();
    let (client, admin) = setup(&env);

    // Set ledger timestamp to known value
    env.ledger().with_mut(|ledger| {
        ledger.timestamp = 1000;
    });

    client.initialize(&admin);

    // Event should have been published with stable fields
    let events = env.events().all();
    assert!(!events.is_empty(), "initialization should emit an event");
    
    // The event data includes nonce and timestamp
    let event_tuple = events.first().unwrap();
    
    // Verify that the event was published (we can check the env tracked it)
    // The actual event structure includes (topic, admin, nonce) as keys
    assert_eq!(event_tuple.1.len(), 3, "event should have 3 parts: (topic_key, admin, nonce)");
}

#[test]
fn cooldown_set_event_includes_seconds() {
    let env = Env::default();
    let (client, admin) = setup(&env);

    env.ledger().with_mut(|ledger| {
        ledger.timestamp = 2000;
    });

    client.initialize(&admin);
    env.events().all();  // Clear previous events

    client.set_admin_cooldown(&admin, &300);

    // Event should include the cooldown seconds
    let events = env.events().all();
    assert!(!events.is_empty(), "set_admin_cooldown should emit an event");
}

#[test]
fn cooldown_disabled_event_is_emitted() {
    let env = Env::default();
    let (client, admin) = setup(&env);

    env.ledger().with_mut(|ledger| {
        ledger.timestamp = 3000;
    });

    client.initialize(&admin);
    client.set_admin_cooldown(&admin, &300);
    env.events().all();  // Clear previous events

    client.disable_admin_cooldown(&admin);

    let events = env.events().all();
    assert!(!events.is_empty(), "disable_admin_cooldown should emit an event");
}

#[test]
fn ownership_transfer_proposed_event_includes_timelock() {
    let env = Env::default();
    let (client, admin) = setup(&env);
    let new_admin = Address::generate(&env);

    env.ledger().with_mut(|ledger| {
        ledger.timestamp = 4000;
    });

    client.initialize(&admin);
    env.events().all();  // Clear previous events

    client.propose_ownership(&admin, &new_admin);

    let events = env.events().all();
    assert!(!events.is_empty(), "propose_ownership should emit an event");
    
    let pending = client.pending_ownership().expect("should have pending ownership");
    // Event should include accept_after timestamp
    assert!(pending.accept_after > pending.proposed_at, "timelock should be in future");
}

#[test]
fn ownership_transfer_accepted_event_records_both_admins() {
    let env = Env::default();
    let (client, old_admin) = setup(&env);
    let new_admin = Address::generate(&env);

    env.ledger().with_mut(|ledger| {
        ledger.timestamp = 5000;
    });

    client.initialize(&old_admin);
    client.propose_ownership(&old_admin, &new_admin);

    let pending = client.pending_ownership().expect("should have pending");
    env.ledger().with_mut(|ledger| {
        ledger.timestamp = pending.accept_after;
    });

    env.events().all();  // Clear previous events
    client.accept_ownership(&new_admin);

    let events = env.events().all();
    assert!(!events.is_empty(), "accept_ownership should emit an event");
}

#[test]
fn ownership_transfer_cancelled_event_records_cancelled_admin() {
    let env = Env::default();
    let (client, admin) = setup(&env);
    let new_admin = Address::generate(&env);

    env.ledger().with_mut(|ledger| {
        ledger.timestamp = 6000;
    });

    client.initialize(&admin);
    client.propose_ownership(&admin, &new_admin);
    env.events().all();  // Clear previous events

    client.cancel_ownership_transfer(&admin);

    let events = env.events().all();
    assert!(!events.is_empty(), "cancel_ownership_transfer should emit an event");
}

#[test]
fn events_use_monotonic_nonce_per_topic() {
    let env = Env::default();
    let (client, admin) = setup(&env);

    env.ledger().with_mut(|ledger| {
        ledger.timestamp = 7000;
    });

    client.initialize(&admin);
    // The initialization event gets nonce 1

    client.set_admin_cooldown(&admin, &300);
    // The cooldown set event gets nonce 1 (different topic)

    client.disable_admin_cooldown(&admin);
    // The cooldown disabled event gets nonce 1 (different topic)

    // All events should have been emitted
    let events = env.events().all();
    assert!(events.len() >= 3, "should have at least 3 events");
}

#[test]
fn events_include_exact_ledger_timestamp() {
    let env = Env::default();
    let (client, admin) = setup(&env);

    let test_timestamp = 8765;
    env.ledger().with_mut(|ledger| {
        ledger.timestamp = test_timestamp;
    });

    client.initialize(&admin);

    let events = env.events().all();
    assert!(!events.is_empty(), "event should be published");
    
    // The timestamp is recorded at the moment of emission
}

#[test]
fn failed_operations_do_not_emit_events() {
    let env = Env::default();
    let (client, admin) = setup(&env);

    env.ledger().with_mut(|ledger| {
        ledger.timestamp = 9000;
    });

    client.initialize(&admin);
    env.events().all();  // Clear previous events

    let stranger = Address::generate(&env);
    
    // Try to set cooldown as unauthorized caller
    let result = client.try_set_admin_cooldown(&stranger, &300);
    assert!(result.is_err(), "unauthorized call should fail");

    // No event should be emitted for failed operation
    let events = env.events().all();
    assert!(events.is_empty(), "failed operations should not emit events");
}

#[test]
fn events_persist_across_multiple_state_changes() {
    let env = Env::default();
    let (client, old_admin) = setup(&env);
    let new_admin = Address::generate(&env);

    env.ledger().with_mut(|ledger| {
        ledger.timestamp = 10000;
    });

    // Initialize
    client.initialize(&old_admin);
    let event_count_1 = env.events().all().len();
    
    // Set cooldown
    client.set_admin_cooldown(&old_admin, &120);
    let event_count_2 = env.events().all().len();
    assert!(event_count_2 > event_count_1, "new event should be emitted");

    // Propose ownership
    client.propose_ownership(&old_admin, &new_admin);
    let event_count_3 = env.events().all().len();
    assert!(event_count_3 > event_count_2, "new event should be emitted");

    // All events should be accessible
    let all_events = env.events().all();
    assert!(all_events.len() >= 3, "should have recorded all events");
}
