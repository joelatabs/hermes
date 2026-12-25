#![no_main]

use libfuzzer_sys::fuzz_target;
use soroban_sdk::{testutils::Address as _, Address, Env};
use validators::{ValidatorsContract, ValidatorsContractClient};

const MIN_STAKE: i128 = 100;
const MAX_STAKE: i128 = 10_000;
const VALIDATOR_POOL_SIZE: usize = 4;

fuzz_target!(|data: &[u8]| {
    let env = Env::default();
    env.mock_all_auths();
    let mut admin = Address::generate(&env);
    let validators: [Address; VALIDATOR_POOL_SIZE] =
        std::array::from_fn(|_| Address::generate(&env));
    let contract_id = env.register_contract(None, ValidatorsContract);
    let client = ValidatorsContractClient::new(&env, &contract_id);
    client.initialize(&admin, &MIN_STAKE, &MAX_STAKE);

    for action in data {
        let action = *action;
        let validator = &validators[usize::from((action >> 2) & 0b11)];
        match action % 5 {
            0 => {
                let stake = match (action >> 5) & 0b11 {
                    0 => MIN_STAKE - 1,
                    1 => MIN_STAKE,
                    2 => MAX_STAKE,
                    _ => MAX_STAKE + 1,
                };
                let _ = client.try_register_validator(validator, &stake);
            }
            1 => {
                let _ = client.try_deregister_validator(validator);
            }
            2 => {
                let replacement_admin = Address::generate(&env);
                let result = client.try_transfer_ownership(&admin, &replacement_admin);
                if matches!(result, Ok(Ok(()))) {
                    admin = replacement_admin;
                }
            }
            3 => {
                let stake = match (action >> 5) & 0b11 {
                    0 => MIN_STAKE - 1,
                    1 => MIN_STAKE,
                    2 => MAX_STAKE,
                    _ => MAX_STAKE + 1,
                };
                let _ = client.try_update_stake(validator, &stake);
            }
            _ => {
                let active = action & 0b1000_0000 != 0;
                let _ = client.try_set_validator_active(&admin, validator, &active);
            }
        }

        let listed = client.list_validators(&0, &(VALIDATOR_POOL_SIZE as u32));
        assert!(listed.len() <= VALIDATOR_POOL_SIZE as u32);
        assert_eq!(client.validator_count(), listed.len());
        let mut recorded_stake = 0i128;
        for index in 0..listed.len() {
            let address = listed.get(index).unwrap();
            assert!(
                !listed
                    .iter()
                    .skip(index as usize + 1)
                    .any(|other| other == address)
            );
            let info = client.get_validator(&address).unwrap();
            assert_eq!(info.address, address);
            assert!(info.stake >= MIN_STAKE && info.stake <= MAX_STAKE);
            recorded_stake = recorded_stake.checked_add(info.stake).unwrap();
        }
        assert!(recorded_stake <= MAX_STAKE * VALIDATOR_POOL_SIZE as i128);

        for address in &validators {
            assert_eq!(
                client.is_validator(address),
                listed.iter().any(|entry| entry == address)
            );
        }
    }
});
