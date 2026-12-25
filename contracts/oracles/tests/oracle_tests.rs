#![cfg(test)]

use soroban_sdk::{
    contract, contractimpl, Address, Env, String,
    testutils::{Address as _, Ledger as _},
};
use oracles::{CapabilityFlag, OraclesContract, OraclesContractClient, Error, OraclePriceData};

#[contract]
pub struct MockOracle;

#[contractimpl]
impl MockOracle {
    pub fn capabilities(_env: Env) -> u64 {
        CapabilityFlag::GET_PRICE
    }

    pub fn get_price(_env: Env, _feed_id: String) -> i128 {
        12345
    }
    pub fn get_pdata(_env: Env, _feed_id: String) -> OraclePriceData {
        OraclePriceData {
            price: 12345,
            publish_time: 1000,
            confidence: Some(10),
            exponent: -8,
        }
    }
    pub fn is_live(_env: Env) -> bool {
        true
    }
}

#[contract]
pub struct MockOraclePriceOnly;

#[contractimpl]
impl MockOraclePriceOnly {
    pub fn capabilities(_env: Env) -> u64 {
        CapabilityFlag::GET_PRICE
    }

    pub fn get_price(_env: Env, _feed_id: String) -> i128 {
        54321
    }
    pub fn is_live(_env: Env) -> bool {
        true
    }
}

#[contract]
pub struct MockOracleHighPrice;

#[contractimpl]
impl MockOracleHighPrice {
    pub fn get_price(_env: Env, _feed_id: String) -> i128 {
        50000
    }
}

#[contract]
pub struct MockOracleMaxPrice;

#[contractimpl]
impl MockOracleMaxPrice {
    pub fn get_price(_env: Env, _feed_id: String) -> i128 {
        i128::MAX
    }
}

#[contract]
pub struct MockOracleMinPrice;

#[contractimpl]
impl MockOracleMinPrice {
    pub fn get_price(_env: Env, _feed_id: String) -> i128 {
        i128::MIN
    }
}

#[contract]
pub struct MockOracleUnhealthy;

#[contractimpl]
impl MockOracleUnhealthy {
    pub fn capabilities(_env: Env) -> u64 {
        CapabilityFlag::GET_PRICE
    }

    pub fn get_price(_env: Env, _feed_id: String) -> i128 {
        0
    }
    pub fn is_live(_env: Env) -> bool {
        false
    }
}

#[contract]
pub struct MockOracleFailing;

#[contractimpl]
impl MockOracleFailing {
    pub fn capabilities(_env: Env) -> u64 {
        CapabilityFlag::GET_PRICE
    }
}

#[contract]
pub struct MockOracleWithoutGetPrice;

#[contractimpl]
impl MockOracleWithoutGetPrice {
    pub fn capabilities(_env: Env) -> u64 {
        0
    }
}

#[test]
fn test_add_oracle_rejects_addresses_without_get_price_capability() {
    let env = Env::default();
    env.mock_all_auths();

    let admin = Address::generate(&env);
    let contract_id = env.register(OraclesContract, ());
    let client = OraclesContractClient::new(&env, &contract_id);
    let eoa = Address::generate(&env);
    let unsupported_contract = env.register(MockOracleWithoutGetPrice, ());

    assert_eq!(
        client.try_add_oracle(&admin, &eoa),
        Err(Ok(Error::OracleUnavailable))
    );
    assert_eq!(
        client.try_add_oracle(&admin, &unsupported_contract),
        Err(Ok(Error::OracleUnavailable))
    );
    assert!(client.list_oracles().is_empty());
}

#[test]
fn test_oracle_lifecycle_and_queries() {
    let env = Env::default();
    env.mock_all_auths();

    let admin = Address::generate(&env);
    let contract_id = env.register(OraclesContract, ());
    let client = OraclesContractClient::new(&env, &contract_id);

    // 1. Initial list should be empty
    assert_eq!(client.list_oracles().len(), 0);

    // Register a valid mock oracle
    let oracle_addr = env.register(MockOracle, ());
    client.add_oracle(&admin, &oracle_addr).unwrap();

    // Verify it is registered
    let list = client.list_oracles();
    assert_eq!(list.len(), 1);
    assert_eq!(list.get(0).unwrap(), oracle_addr);

    // Test duplicate registration (should be a no-op)
    client.add_oracle(&admin, &oracle_addr).unwrap();
    assert_eq!(client.list_oracles().len(), 1);

    // 2. Query price
    let feed = String::from_str(&env, "BTC/USD");
    let price = client.get_price(&oracle_addr, &feed);
    assert_eq!(price, 12345);

    // 3. Query price data (using get_pdata)
    let pdata = client.get_price_data(&oracle_addr, &feed);
    assert_eq!(pdata.price, 12345);
    assert_eq!(pdata.publish_time, 1000);
    assert_eq!(pdata.confidence, Some(10));
    assert_eq!(pdata.exponent, -8);

    // 4. Check health
    assert!(client.is_oracle_healthy(&oracle_addr, &feed));
    client.check_oracle_health(&oracle_addr, &feed);

    // 5. Register Price-only oracle
    let price_only_addr = env.register(MockOraclePriceOnly, ());
    client.add_oracle(&admin, &price_only_addr).unwrap();

    // Verify list contains both
    let list = client.list_oracles();
    assert_eq!(list.len(), 2);
    assert_eq!(list.get(1).unwrap(), price_only_addr);

    // Query price from price-only oracle
    assert_eq!(client.get_price(&price_only_addr, &feed), 54321);

    // Query price data from price-only oracle (should fallback)
    let fallback_pdata = client.get_price_data(&price_only_addr, &feed);
    assert_eq!(fallback_pdata.price, 54321);
    assert_eq!(fallback_pdata.publish_time, env.ledger().timestamp());
    assert_eq!(fallback_pdata.confidence, None);
    assert_eq!(fallback_pdata.exponent, 0);
    assert!(!client.is_oracle_healthy(&price_only_addr, &feed));

    // 6. Register Unhealthy oracle
    let unhealthy_addr = env.register(MockOracleUnhealthy, ());
    client.add_oracle(&admin, &unhealthy_addr);
    assert!(!client.is_oracle_healthy(&unhealthy_addr, &feed));
    assert_eq!(
        client.try_check_oracle_health(&unhealthy_addr, &feed),
        Err(Ok(Error::OracleUnavailable))
    );

    // 7. Register Failing oracle
    let failing_addr = env.register(MockOracleFailing, ());
    client.add_oracle(&admin, &failing_addr).unwrap();

    // Failing oracle is not healthy
    assert!(!client.is_oracle_healthy(&failing_addr, &feed));

    // Failing oracle get_price returns error
    let price_res = client.try_get_price(&failing_addr, &feed);
    assert_eq!(price_res, Err(Ok(Error::OracleUnavailable)));

    // Failing oracle get_price_data returns error
    let pdata_res = client.try_get_price_data(&failing_addr, &feed);
    assert_eq!(pdata_res, Err(Ok(Error::OracleUnavailable)));

    // 8. Query unregistered oracle
    let unregistered_addr = Address::generate(&env);
    assert_eq!(
        client.try_get_price(&unregistered_addr, &feed),
        Err(Ok(Error::InvalidOracleConfig))
    );
    assert_eq!(
        client.try_get_price_data(&unregistered_addr, &feed),
        Err(Ok(Error::InvalidOracleConfig))
    );
    assert_eq!(
        client.try_is_oracle_healthy(&unregistered_addr, &feed),
        Err(Ok(Error::InvalidOracleConfig))
    );
    assert_eq!(
        client.try_check_oracle_health(&unregistered_addr, &feed),
        Err(Ok(Error::InvalidOracleConfig))
    );

    // 9. Remove oracle
    client.remove_oracle(&admin, &oracle_addr);
    let list = client.list_oracles();
    assert_eq!(list.len(), 3);
    assert!(!list.iter().any(|x| x == oracle_addr));

    // Remove nonexistent oracle (should be a no-op)
    client.remove_oracle(&admin, &oracle_addr);
    assert_eq!(client.list_oracles().len(), 3);
}

#[test]
fn test_median_price_counts_duplicate_reporter_values() {
    let env = Env::default();
    env.mock_all_auths();

    let admin = Address::generate(&env);
    let contract_id = env.register(OraclesContract, ());
    let client = OraclesContractClient::new(&env, &contract_id);
    let repeated_price = env.register(MockOracle, ());
    let repeated_price_again = env.register(MockOracle, ());
    let high_price = env.register(MockOracleHighPrice, ());

    client.add_oracle(&admin, &repeated_price);
    client.add_oracle(&admin, &repeated_price);
    client.add_oracle(&admin, &repeated_price_again);
    client.add_oracle(&admin, &high_price);

    let feed = String::from_str(&env, "BTC/USD");
    assert_eq!(client.list_oracles().len(), 3);
    assert_eq!(client.get_median_price(&feed), 12345);
}

#[test]
fn test_median_price_handles_duplicate_i128_max_values() {
    let env = Env::default();
    env.mock_all_auths();

    let admin = Address::generate(&env);
    let contract_id = env.register(OraclesContract, ());
    let client = OraclesContractClient::new(&env, &contract_id);
    let max_price = env.register(MockOracleMaxPrice, ());
    let max_price_again = env.register(MockOracleMaxPrice, ());

    client.add_oracle(&admin, &max_price);
    client.add_oracle(&admin, &max_price_again);

    let feed = String::from_str(&env, "BTC/USD");
    assert_eq!(client.get_median_price(&feed), i128::MAX);
}

#[test]
fn test_median_price_handles_opposite_i128_boundaries() {
    let env = Env::default();
    env.mock_all_auths();

    let admin = Address::generate(&env);
    let contract_id = env.register(OraclesContract, ());
    let client = OraclesContractClient::new(&env, &contract_id);
    let min_price = env.register(MockOracleMinPrice, ());
    let max_price = env.register(MockOracleMaxPrice, ());

    client.add_oracle(&admin, &min_price);
    client.add_oracle(&admin, &max_price);

    let feed = String::from_str(&env, "BTC/USD");
    assert_eq!(client.get_median_price(&feed), 0);
}

#[test]
fn test_median_price_rejects_empty_registry() {
    let env = Env::default();
    let contract_id = env.register(OraclesContract, ());
    let client = OraclesContractClient::new(&env, &contract_id);
    let feed = String::from_str(&env, "BTC/USD");

    assert_eq!(
        client.try_get_median_price(&feed),
        Err(Ok(Error::OracleNoConsensus))
    );
}

#[test]
fn test_median_price_failure_does_not_change_registry() {
    let env = Env::default();
    env.mock_all_auths();

    let admin = Address::generate(&env);
    let contract_id = env.register(OraclesContract, ());
    let client = OraclesContractClient::new(&env, &contract_id);
    let valid_oracle = env.register(MockOracle, ());
    let failing_oracle = env.register(MockOracleFailing, ());

    client.add_oracle(&admin, &valid_oracle);
    client.add_oracle(&admin, &failing_oracle);
    let registry_before = client.list_oracles();

    let feed = String::from_str(&env, "BTC/USD");
    assert_eq!(
        client.try_get_median_price(&feed),
        Err(Ok(Error::OracleUnavailable))
    );
    assert_eq!(client.list_oracles(), registry_before);
}

#[test]
#[should_panic]
fn test_add_oracle_requires_auth() {
    let env = Env::default();
    // Do not call mock_all_auths
    let admin = Address::generate(&env);
    let oracle = Address::generate(&env);
    let contract_id = env.register(OraclesContract, ());
    let client = OraclesContractClient::new(&env, &contract_id);
    
    // This should panic due to missing authentication/authorization
    client.add_oracle(&admin, &oracle).unwrap();
}

#[test]
#[should_panic]
fn test_remove_oracle_requires_auth() {
    let env = Env::default();
    // Do not call mock_all_auths
    let admin = Address::generate(&env);
    let oracle = Address::generate(&env);
    let contract_id = env.register(OraclesContract, ());
    let client = OraclesContractClient::new(&env, &contract_id);

    // This should panic due to missing authentication/authorization
    client.remove_oracle(&admin, &oracle);
}
