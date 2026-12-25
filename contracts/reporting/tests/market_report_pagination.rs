#![cfg(test)]

use reporting::{ReportingContract, ReportingContractClient, ReportingError};
use soroban_sdk::{
    testutils::{Address as _, Events, Ledger, LedgerInfo},
    Address, Env, String,
};

fn setup(env: &Env) -> (ReportingContractClient, Address) {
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

    let contract_id = env.register_contract(None, ReportingContract);
    let client = ReportingContractClient::new(env, &contract_id);
    let admin = Address::generate(env);
    client.initialize(&admin).unwrap();
    (client, Address::generate(env))
}

fn submit(client: &ReportingContractClient, env: &Env, reporter: &Address, market_id: u32) {
    client
        .submit_report(
            reporter,
            &market_id,
            &String::from_str(env, "report"),
            &String::from_str(env, "hash"),
        )
        .unwrap();
}

#[test]
fn pagination_returns_ordered_pages_and_empty_out_of_range() {
    let env = Env::default();
    let (client, reporter) = setup(&env);
    for _ in 0..3 {
        submit(&client, &env, &reporter, 42);
    }

    let first_page = client
        .get_reports_by_market_paginated(&42, &0, &2)
        .unwrap();
    assert_eq!(first_page.len(), 2);
    assert_eq!(first_page.get(0), Some(1));
    assert_eq!(first_page.get(1), Some(2));

    let second_page = client
        .get_reports_by_market_paginated(&42, &2, &2)
        .unwrap();
    assert_eq!(second_page.len(), 1);
    assert_eq!(second_page.get(0), Some(3));

    let beyond_end = client
        .get_reports_by_market_paginated(&42, &u32::MAX, &1)
        .unwrap();
    assert!(beyond_end.is_empty());
}

#[test]
fn pagination_rejects_zero_and_oversized_limits() {
    let env = Env::default();
    let (client, _) = setup(&env);

    for limit in [0, 101] {
        let result = client.try_get_reports_by_market_paginated(&42, &0, &limit);
        let error = result.unwrap_err().unwrap();
        assert_eq!(error, ReportingError::InvalidPagination.into());
    }
}

#[test]
fn submitting_report_emits_one_market_index_event() {
    let env = Env::default();
    let (client, reporter) = setup(&env);

    submit(&client, &env, &reporter, 42);

    let report_events: Vec<_> = env
        .events()
        .all()
        .into_iter()
        .filter(|event| format!("{:?}", event.0).contains("report_submitted"))
        .collect();
    assert_eq!(report_events.len(), 1);
}
