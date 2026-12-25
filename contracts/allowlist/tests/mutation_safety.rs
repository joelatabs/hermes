#![cfg(test)]

use allowlist::{AllowlistContract, AllowlistContractClient, AllowlistError};
use soroban_sdk::{
    testutils::{Address as _, Ledger, LedgerInfo},
    Address, Env, Symbol,
};

#[test]
fn duplicate_add_failure_preserves_membership() {
    let env = Env::default();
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

    let admin = Address::generate(&env);
    let member = Address::generate(&env);
    let contract_id = env.register_contract(None, AllowlistContract);
    let client = AllowlistContractClient::new(&env, &contract_id);
    let list_id = Symbol::new(&env, "members");

    client.initialize(&admin);
    client.create_allowlist(&admin, &list_id);
    client.add_address(&admin, &list_id, &member);

    assert_eq!(
        client.try_add_address(&admin, &list_id, &member),
        Ok(Err(AllowlistError::AddressAlreadyInAllowlist))
    );

    let members = client.get_allowlist(&list_id);
    assert_eq!(members.len(), 1);
    assert_eq!(members.get(0).unwrap(), member);
}
