#![cfg(test)]

use soroban_sdk::{
    testutils::{Address as _, Ledger, LedgerInfo},
    Address, Env,
};
use validators::{
    ValidatorEvent, ValidatorError, ValidatorsContract, ValidatorsContractClient,
    TOPIC_OWNERSHIP_TRANSFERRED, TOPIC_VALIDATOR_REGISTERED,
};

const MIN_STAKE: i128 = 100;
const MAX_STAKE: i128 = 1_000;

struct Setup {
    admin: Address,
    validator: Address,
    client: ValidatorsContractClient,
}

fn setup(env: &Env) -> Setup {
    env.mock_all_auths();
    env.ledger().set(LedgerInfo {
        timestamp: 1_735_689_600,
        protocol_version: 20,
        sequence_number: 1,
        network_id: [0; 32],
        base_reserve: 10,
        min_temp_entry_ttl: 1,
        min_persistent_entry_ttl: 1,
        max_entry_ttl: 518_400,
    });

    let admin = Address::generate(env);
    let validator = Address::generate(env);
    let contract_id = env.register_contract(None, ValidatorsContract);
    let client = ValidatorsContractClient::new(env, &contract_id);
    client.initialize(&admin, &MIN_STAKE, &MAX_STAKE);

    Setup {
        admin,
        validator,
        client,
    }
}

#[test]
fn registration_event_has_stable_topic_nonce_and_ledger_timestamp() {
    let env = Env::default();
    let setup = setup(&env);

    setup.client.register_validator(&setup.validator, &200);

    let events = env.events().all();
    assert_eq!(events.len(), 2);
    let (_, topics, payload) = events.get(1).unwrap();
    assert_eq!(topics.len(), 2);
    assert_eq!(topics.get(0).unwrap(), TOPIC_VALIDATOR_REGISTERED);
    assert_eq!(topics.get(1).unwrap(), setup.validator);

    let event: ValidatorEvent = payload.try_into_val().unwrap();
    assert_eq!(event.nonce, 2);
    assert_eq!(event.timestamp, env.ledger().timestamp());
    assert_eq!(event.value, 200);
    assert_eq!(event.related_address, None);
}

#[test]
fn rotation_rejects_active_validator_without_mutating_then_hands_off_slot() {
    let env = Env::default();
    let setup = setup(&env);
    setup.client.register_validator(&setup.validator, &200);
    setup
        .client
        .start_resolution_round(&setup.admin, &setup.validator);
    let before_failed_deregister = env.events().all().len();

    assert_eq!(
        setup.client.try_deregister_validator(&setup.validator),
        Ok(Err(ValidatorError::ValidatorInActiveRound))
    );
    assert!(setup.client.is_validator(&setup.validator));
    assert_eq!(setup.client.validator_count(), 1);
    assert_eq!(env.events().all().len(), before_failed_deregister);

    setup
        .client
        .end_resolution_round(&setup.admin, &setup.validator);
    setup.client.deregister_validator(&setup.validator);
    let replacement = Address::generate(&env);
    setup.client.register_validator(&replacement, &300);

    assert!(!setup.client.is_validator(&setup.validator));
    assert!(setup.client.is_validator(&replacement));
    assert_eq!(setup.client.validator_count(), 1);
    assert_eq!(setup.client.list_validators(&0, &2).get(0), Some(replacement));
}

#[test]
fn ownership_handoff_emits_event_and_only_new_owner_can_administer() {
    let env = Env::default();
    let setup = setup(&env);
    let new_owner = Address::generate(&env);

    setup
        .client
        .transfer_ownership(&setup.admin, &new_owner);

    let events = env.events().all();
    let (_, topics, payload) = events.get(1).unwrap();
    assert_eq!(topics.get(0).unwrap(), TOPIC_OWNERSHIP_TRANSFERRED);
    assert_eq!(topics.get(1).unwrap(), setup.admin);
    let event: ValidatorEvent = payload.try_into_val().unwrap();
    assert_eq!(event.nonce, 2);
    assert_eq!(event.timestamp, env.ledger().timestamp());
    assert_eq!(event.related_address, Some(new_owner.clone()));
    assert_eq!(setup.client.admin(), new_owner);

    assert!(!matches!(
        setup.client.try_pause_validators(&setup.admin),
        Ok(Ok(()))
    ));
    assert!(matches!(
        setup.client.try_pause_validators(&new_owner),
        Ok(Ok(()))
    ));
}
