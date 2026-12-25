//! Fuzz oracle registration and quote-read sequences.
//!
//! Run with `cargo +nightly fuzz run --fuzz-dir contracts/oracles/fuzz main`.
//! Each input is a sequence of actions: register, deregister, configure a mock
//! quote, query a price, query price data, or check health. The contract has no
//! token/balance entrypoints; the target checks registry and quote invariants.

#![no_main]

use libfuzzer_sys::fuzz_target;
use oracles::{Error, OraclePriceData, OraclesContract, OraclesContractClient};
use soroban_sdk::{
    contract, contractimpl, testutils::Address as _, Address, Env,
    String as SorobanString, Vec as SorobanVec,
};

#[derive(Clone, Copy)]
struct QuoteConfig {
    price: i128,
    publish_time: u64,
    fail_price: bool,
    fail_data: bool,
    live: bool,
    fail_health: bool,
    has_confidence: bool,
}

impl Default for QuoteConfig {
    fn default() -> Self {
        Self {
            price: 0,
            publish_time: 0,
            fail_price: false,
            fail_data: false,
            live: true,
            fail_health: false,
            has_confidence: false,
        }
    }
}

#[contract]
pub struct FuzzMockOracle;

#[contractimpl]
impl FuzzMockOracle {
    pub fn get_price(env: Env, _feed_id: SorobanString) -> i128 {
        if env
            .storage()
            .instance()
            .get(&soroban_sdk::symbol_short!("fail_px"))
            .unwrap_or(false)
        {
            panic!("configured quote failure");
        }
        env.storage()
            .instance()
            .get(&soroban_sdk::symbol_short!("price"))
            .unwrap_or(0i128)
    }

    pub fn get_pdata(env: Env, _feed_id: SorobanString) -> OraclePriceData {
        if env
            .storage()
            .instance()
            .get(&soroban_sdk::symbol_short!("fail_dt"))
            .unwrap_or(false)
        {
            panic!("configured quote-data failure");
        }
        let price = env
            .storage()
            .instance()
            .get(&soroban_sdk::symbol_short!("price"))
            .unwrap_or(0i128);
        let publish_time = env
            .storage()
            .instance()
            .get(&soroban_sdk::symbol_short!("time"))
            .unwrap_or(0u64);
        let has_confidence = env
            .storage()
            .instance()
            .get(&soroban_sdk::symbol_short!("has_conf"))
            .unwrap_or(false);

        OraclePriceData {
            price,
            publish_time,
            confidence: if has_confidence {
                Some(price / 10)
            } else {
                None
            },
            exponent: (price % 10) as i32,
        }
    }

    pub fn is_live(env: Env) -> bool {
        if env
            .storage()
            .instance()
            .get(&soroban_sdk::symbol_short!("fail_hl"))
            .unwrap_or(false)
        {
            panic!("configured health-check failure");
        }
        env.storage()
            .instance()
            .get(&soroban_sdk::symbol_short!("live"))
            .unwrap_or(true)
    }
}

fn configure_oracle(env: &Env, address: &Address, config: QuoteConfig) {
    env.as_contract(address, || {
        env.storage()
            .instance()
            .set(&soroban_sdk::symbol_short!("price"), &config.price);
        env.storage()
            .instance()
            .set(&soroban_sdk::symbol_short!("time"), &config.publish_time);
        env.storage()
            .instance()
            .set(&soroban_sdk::symbol_short!("fail_px"), &config.fail_price);
        env.storage()
            .instance()
            .set(&soroban_sdk::symbol_short!("fail_dt"), &config.fail_data);
        env.storage()
            .instance()
            .set(&soroban_sdk::symbol_short!("live"), &config.live);
        env.storage()
            .instance()
            .set(&soroban_sdk::symbol_short!("fail_hl"), &config.fail_health);
        env.storage()
            .instance()
            .set(&soroban_sdk::symbol_short!("has_conf"), &config.has_confidence);
    });
}

fn assert_registry<'a>(
    client: &OraclesContractClient<'a>,
    addresses: &SorobanVec<Address>,
    expected: &[usize],
) {
    let actual = client.list_oracles();
    assert_eq!(actual.len() as usize, expected.len());

    for (position, expected_index) in expected.iter().enumerate() {
        assert_eq!(
            actual.get(position as u32).unwrap(),
            addresses.get(*expected_index as u32).unwrap(),
            "registry order or contents changed"
        );
    }
}

fuzz_target!(|data: &[u8]| {
    if data.is_empty() {
        return;
    }

    let env = Env::default();
    env.mock_all_auths();

    let admin = Address::generate(&env);
    let contract_id = env.register_contract(None, OraclesContract);
    let client = OraclesContractClient::new(&env, &contract_id);

    let mut addresses = SorobanVec::new(&env);
    let mut configs = [QuoteConfig::default(); 5];
    for _ in 0..5 {
        addresses.push_back(env.register_contract(None, FuzzMockOracle));
    }
    let unregistered = Address::generate(&env);
    let mut expected_registry: std::vec::Vec<usize> = std::vec::Vec::new();

    let mut index = 0;
    while index < data.len() {
        let action = data[index] % 6;
        index += 1;

        match action {
            0 => {
                if index == data.len() {
                    break;
                }
                let oracle_index = (data[index] % 5) as usize;
                index += 1;
                let oracle = addresses.get(oracle_index as u32).unwrap();
                client.add_oracle(&admin, &oracle);
                if !expected_registry.contains(&oracle_index) {
                    expected_registry.push(oracle_index);
                }
            }
            1 => {
                if index == data.len() {
                    break;
                }
                let oracle_index = (data[index] % 5) as usize;
                index += 1;
                let oracle = addresses.get(oracle_index as u32).unwrap();
                client.remove_oracle(&admin, &oracle);
                expected_registry.retain(|registered| *registered != oracle_index);
            }
            2 => {
                if index + 26 > data.len() {
                    break;
                }
                let oracle_index = (data[index] % 5) as usize;
                let price = i128::from_be_bytes(data[index + 1..index + 17].try_into().unwrap());
                let publish_time =
                    u64::from_be_bytes(data[index + 17..index + 25].try_into().unwrap());
                let flags = data[index + 25];
                index += 26;

                let config = QuoteConfig {
                    price,
                    publish_time,
                    fail_price: flags & 1 != 0,
                    fail_data: flags & 2 != 0,
                    live: flags & 4 != 0,
                    fail_health: flags & 8 != 0,
                    has_confidence: flags & 16 != 0,
                };
                configs[oracle_index] = config;
                configure_oracle(
                    &env,
                    &addresses.get(oracle_index as u32).unwrap(),
                    config,
                );
            }
            3 | 4 => {
                if index + 9 > data.len() {
                    break;
                }
                let oracle_index = (data[index] % 6) as usize;
                let feed_bytes: [u8; 8] = data[index + 1..index + 9].try_into().unwrap();
                index += 9;
                let feed_id = match std::str::from_utf8(&feed_bytes) {
                    Ok(feed) => SorobanString::from_str(&env, feed),
                    Err(_) => SorobanString::from_str(&env, "BTC/USD"),
                };
                let oracle = if oracle_index < 5 {
                    addresses.get(oracle_index as u32).unwrap()
                } else {
                    unregistered.clone()
                };
                let registered = expected_registry.contains(&oracle_index);

                if action == 3 {
                    let result = client.try_get_price(&oracle, &feed_id);
                    if !registered {
                        assert_eq!(result, Err(Ok(Error::InvalidOracleConfig)));
                    } else if configs[oracle_index].fail_price {
                        assert_eq!(result, Err(Ok(Error::OracleUnavailable)));
                    } else {
                        assert_eq!(result, Ok(Ok(configs[oracle_index].price)));
                    }
                } else {
                    let result = client.try_get_price_data(&oracle, &feed_id);
                    if !registered {
                        assert_eq!(result, Err(Ok(Error::InvalidOracleConfig)));
                    } else {
                        let config = configs[oracle_index];
                        if config.fail_data && config.fail_price {
                            assert_eq!(result, Err(Ok(Error::OracleUnavailable)));
                        } else if config.fail_data {
                            let expected = OraclePriceData {
                                price: config.price,
                                publish_time: env.ledger().timestamp(),
                                confidence: None,
                                exponent: 0,
                            };
                            assert_eq!(result, Ok(Ok(expected)));
                        } else {
                            let expected = OraclePriceData {
                                price: config.price,
                                publish_time: config.publish_time,
                                confidence: if config.has_confidence {
                                    Some(config.price / 10)
                                } else {
                                    None
                                },
                                exponent: (config.price % 10) as i32,
                            };
                            assert_eq!(result, Ok(Ok(expected)));
                        }
                    }
                }
            }
            5 => {
                if index == data.len() {
                    break;
                }
                let oracle_index = (data[index] % 6) as usize;
                index += 1;
                let oracle = if oracle_index < 5 {
                    addresses.get(oracle_index as u32).unwrap()
                } else {
                    unregistered.clone()
                };
                let result = client.try_is_oracle_healthy(&oracle);
                if !expected_registry.contains(&oracle_index) {
                    assert_eq!(result, Err(Ok(Error::InvalidOracleConfig)));
                } else {
                    let config = configs[oracle_index];
                    assert_eq!(result, Ok(Ok(config.live && !config.fail_health)));
                }
            }
            _ => unreachable!(),
        }

        assert_registry(&client, &addresses, &expected_registry);
    }
});
