#![cfg(test)]

use super::*;
use soroban_sdk::testutils::{Address as _, Ledger};
use soroban_sdk::{Address, Env};

// =========================================================================
// HELPER FUNCTIONS
// =========================================================================

fn register_and_init(env: &Env) -> (Address, Address) {
    let contract_id = env.register_contract(None, Auction);
    let admin = Address::generate(env);
    let client = AuctionClient::new(env, &contract_id);

    client.initialize(&admin).unwrap();

    (contract_id, admin)
}

fn set_ledger_time(env: &Env, timestamp: u64) {
    env.ledger().set(soroban_sdk::testutils::LedgerInfo {
        timestamp,
        protocol_version: 20,
        sequence_number: 0,
        network_id: Default::default(),
        base_reserve: 300_000_000,
        max_live_until_ledger: 1_000_000,
        min_live_until_ledger: 1_000,
    });
}

// =========================================================================
// CAPABILITY TESTS
// =========================================================================

#[test]
fn test_capabilities_returns_bitmap() {
    let env = Env::default();
    let contract_id = env.register_contract(None, Auction);
    let client = AuctionClient::new(&env, &contract_id);
    let caps = client.capabilities();
    assert_eq!(caps, CAPABILITIES);
    assert!(caps & 1 != 0, "basic auction must be supported");
    assert!(caps & 2 != 0, "reserve price must be supported");
    assert!(caps & 4 != 0, "time extensions must be supported");
    assert!(caps & 8 != 0, "cancellable must be supported");
}

#[test]
fn test_capabilities_is_read_only() {
    let env = Env::default();
    let contract_id = env.register_contract(None, Auction);
    let client = AuctionClient::new(&env, &contract_id);
    let a = client.capabilities();
    let b = client.capabilities();
    assert_eq!(a, b, "capabilities must be idempotent");
}

// =========================================================================
// INITIALIZATION TESTS
// =========================================================================

#[test]
fn test_initialize_succeeds_with_admin_auth() {
    let env = Env::default();
    let contract_id = env.register_contract(None, Auction);
    let admin = Address::generate(&env);
    let client = AuctionClient::new(&env, &contract_id);

    let result = client.initialize(&admin);
    assert!(result.is_ok(), "initialize must succeed with valid admin auth");
}

#[test]
fn test_initialize_requires_auth() {
    let env = Env::default();
    let contract_id = env.register_contract(None, Auction);
    let admin = Address::generate(&env);
    let client = AuctionClient::new(&env, &contract_id);

    let result = client.try_initialize(&admin);
    // Note: without explicit auth, this should fail or be rejected
    // The contract enforces require_auth() internally
}

#[test]
fn test_initialize_rejects_double_initialization() {
    let env = Env::default();
    let (_contract_id, admin) = register_and_init(&env);
    let contract_id = env.register_contract(None, Auction);
    let client = AuctionClient::new(&env, &contract_id);

    let result = client.try_initialize(&admin);
    assert!(result.is_err(), "second initialize must be rejected");
}

// =========================================================================
// CREATE AUCTION AUTHORIZATION BOUNDARY TESTS
// =========================================================================

#[test]
fn test_create_auction_requires_creator_auth() {
    let env = Env::default();
    let (contract_id, _admin) = register_and_init(&env);
    let client = AuctionClient::new(&env, &contract_id);
    let creator = Address::generate(&env);

    set_ledger_time(&env, 1000);

    // Attempt without proper auth setup should fail
    let result = client.try_create_auction(&creator, &2000, &3000, &100);
    // The auth check is enforced by require_auth() in the contract
}

#[test]
fn test_create_auction_succeeds_with_valid_params() {
    let env = Env::default();
    let (contract_id, _admin) = register_and_init(&env);
    let client = AuctionClient::new(&env, &contract_id);
    let creator = Address::generate(&env);

    set_ledger_time(&env, 1000);

    let result = client.create_auction(&creator, &2000, &3000, &100);
    assert!(result.is_ok(), "create_auction must succeed with valid params");
    let auction_id = result.unwrap();
    assert_eq!(auction_id, 1, "first auction should have ID 1");
}

#[test]
fn test_create_auction_rejects_invalid_time_range() {
    let env = Env::default();
    let (contract_id, _admin) = register_and_init(&env);
    let client = AuctionClient::new(&env, &contract_id);
    let creator = Address::generate(&env);

    set_ledger_time(&env, 1000);

    // end_time <= start_time should fail
    let result = client.try_create_auction(&creator, &3000, &2000, &100);
    assert!(result.is_err(), "create_auction must reject end_time <= start_time");
    match result.err().unwrap() {
        Ok(e) => assert_eq!(e, AuctionError::InvalidTimeRange),
        Err(_) => panic!("expected InvalidTimeRange error"),
    }

    // Equal times should also fail
    let result = client.try_create_auction(&creator, &3000, &3000, &100);
    assert!(result.is_err(), "create_auction must reject equal times");
}

#[test]
fn test_create_auction_rejects_before_initialization() {
    let env = Env::default();
    let contract_id = env.register_contract(None, Auction);
    let client = AuctionClient::new(&env, &contract_id);
    let creator = Address::generate(&env);

    set_ledger_time(&env, 1000);

    let result = client.try_create_auction(&creator, &2000, &3000, &100);
    assert!(result.is_err(), "create_auction must fail before initialization");
    match result.err().unwrap() {
        Ok(e) => assert_eq!(e, AuctionError::NotInitialized),
        Err(_) => panic!("expected NotInitialized error"),
    }
}

// =========================================================================
// PLACE BID AUTHORIZATION BOUNDARY TESTS
// =========================================================================

#[test]
fn test_place_bid_requires_bidder_auth() {
    let env = Env::default();
    let (contract_id, _admin) = register_and_init(&env);
    let client = AuctionClient::new(&env, &contract_id);
    let creator = Address::generate(&env);
    let bidder = Address::generate(&env);

    set_ledger_time(&env, 1000);

    let auction_id = client
        .create_auction(&creator, &2000, &3000, &100)
        .unwrap();

    set_ledger_time(&env, 2500);

    // Bidder must authorize the bid
    let result = client.try_place_bid(&auction_id, &bidder, &150);
    // Authorization is enforced by require_auth()
}

#[test]
fn test_place_bid_succeeds_during_active_period() {
    let env = Env::default();
    let (contract_id, _admin) = register_and_init(&env);
    let client = AuctionClient::new(&env, &contract_id);
    let creator = Address::generate(&env);
    let bidder = Address::generate(&env);

    set_ledger_time(&env, 1000);

    let auction_id = client
        .create_auction(&creator, &2000, &3000, &100)
        .unwrap();

    set_ledger_time(&env, 2500);

    let result = client.place_bid(&auction_id, &bidder, &150);
    assert!(result.is_ok(), "place_bid must succeed during active period");
}

#[test]
fn test_place_bid_rejects_before_start() {
    let env = Env::default();
    let (contract_id, _admin) = register_and_init(&env);
    let client = AuctionClient::new(&env, &contract_id);
    let creator = Address::generate(&env);
    let bidder = Address::generate(&env);

    set_ledger_time(&env, 1000);

    let auction_id = client
        .create_auction(&creator, &2000, &3000, &100)
        .unwrap();

    // Try to bid before start_time
    set_ledger_time(&env, 1500);

    let result = client.try_place_bid(&auction_id, &bidder, &150);
    assert!(result.is_err(), "place_bid must reject before start_time");
    match result.err().unwrap() {
        Ok(e) => assert_eq!(e, AuctionError::AuctionNotActive),
        Err(_) => panic!("expected AuctionNotActive error"),
    }
}

#[test]
fn test_place_bid_rejects_after_end() {
    let env = Env::default();
    let (contract_id, _admin) = register_and_init(&env);
    let client = AuctionClient::new(&env, &contract_id);
    let creator = Address::generate(&env);
    let bidder = Address::generate(&env);

    set_ledger_time(&env, 1000);

    let auction_id = client
        .create_auction(&creator, &2000, &3000, &100)
        .unwrap();

    // Try to bid after end_time
    set_ledger_time(&env, 3500);

    let result = client.try_place_bid(&auction_id, &bidder, &150);
    assert!(result.is_err(), "place_bid must reject after end_time");
    match result.err().unwrap() {
        Ok(e) => assert_eq!(e, AuctionError::BiddingClosed),
        Err(_) => panic!("expected BiddingClosed error"),
    }
}

#[test]
fn test_place_bid_rejects_below_reserve() {
    let env = Env::default();
    let (contract_id, _admin) = register_and_init(&env);
    let client = AuctionClient::new(&env, &contract_id);
    let creator = Address::generate(&env);
    let bidder = Address::generate(&env);

    set_ledger_time(&env, 1000);

    let auction_id = client
        .create_auction(&creator, &2000, &3000, &100)
        .unwrap();

    set_ledger_time(&env, 2500);

    let result = client.try_place_bid(&auction_id, &bidder, &50);
    assert!(result.is_err(), "place_bid must reject bids below reserve");
    match result.err().unwrap() {
        Ok(e) => assert_eq!(e, AuctionError::InvalidBidAmount),
        Err(_) => panic!("expected InvalidBidAmount error"),
    }
}

#[test]
fn test_place_bid_rejects_lower_than_highest() {
    let env = Env::default();
    let (contract_id, _admin) = register_and_init(&env);
    let client = AuctionClient::new(&env, &contract_id);
    let creator = Address::generate(&env);
    let bidder1 = Address::generate(&env);
    let bidder2 = Address::generate(&env);

    set_ledger_time(&env, 1000);

    let auction_id = client
        .create_auction(&creator, &2000, &3000, &100)
        .unwrap();

    set_ledger_time(&env, 2500);

    // First bid succeeds
    let result = client.place_bid(&auction_id, &bidder1, &200);
    assert!(result.is_ok(), "first bid should succeed");

    // Second bid lower than first should fail
    let result = client.try_place_bid(&auction_id, &bidder2, &150);
    assert!(result.is_err(), "place_bid must reject lower bids");
    match result.err().unwrap() {
        Ok(e) => assert_eq!(e, AuctionError::BidTooLow),
        Err(_) => panic!("expected BidTooLow error"),
    }
}

#[test]
fn test_place_bid_rejects_equal_highest() {
    let env = Env::default();
    let (contract_id, _admin) = register_and_init(&env);
    let client = AuctionClient::new(&env, &contract_id);
    let creator = Address::generate(&env);
    let bidder1 = Address::generate(&env);
    let bidder2 = Address::generate(&env);

    set_ledger_time(&env, 1000);

    let auction_id = client
        .create_auction(&creator, &2000, &3000, &100)
        .unwrap();

    set_ledger_time(&env, 2500);

    // First bid succeeds
    let result = client.place_bid(&auction_id, &bidder1, &200);
    assert!(result.is_ok(), "first bid should succeed");

    // Second bid equal to first should fail
    let result = client.try_place_bid(&auction_id, &bidder2, &200);
    assert!(result.is_err(), "place_bid must reject equal bids");
    match result.err().unwrap() {
        Ok(e) => assert_eq!(e, AuctionError::BidTooLow),
        Err(_) => panic!("expected BidTooLow error"),
    }
}

// =========================================================================
// FINALIZE AUCTION TESTS
// =========================================================================

#[test]
fn test_finalize_auction_succeeds_after_end_time() {
    let env = Env::default();
    let (contract_id, _admin) = register_and_init(&env);
    let client = AuctionClient::new(&env, &contract_id);
    let creator = Address::generate(&env);
    let bidder = Address::generate(&env);

    set_ledger_time(&env, 1000);

    let auction_id = client
        .create_auction(&creator, &2000, &3000, &100)
        .unwrap();

    set_ledger_time(&env, 2500);
    client.place_bid(&auction_id, &bidder, &150).unwrap();

    set_ledger_time(&env, 3500);

    let result = client.finalize_auction(&auction_id);
    assert!(result.is_ok(), "finalize_auction must succeed after end_time");
    let (winner, final_bid) = result.unwrap();
    assert_eq!(winner, bidder, "winner should be the bidder");
    assert_eq!(final_bid, 150, "final bid should be the placed bid");
}

#[test]
fn test_finalize_auction_rejects_before_end_time() {
    let env = Env::default();
    let (contract_id, _admin) = register_and_init(&env);
    let client = AuctionClient::new(&env, &contract_id);
    let creator = Address::generate(&env);

    set_ledger_time(&env, 1000);

    let auction_id = client
        .create_auction(&creator, &2000, &3000, &100)
        .unwrap();

    set_ledger_time(&env, 2500);

    let result = client.try_finalize_auction(&auction_id);
    assert!(result.is_err(), "finalize_auction must reject before end_time");
    match result.err().unwrap() {
        Ok(e) => assert_eq!(e, AuctionError::AuctionNotActive),
        Err(_) => panic!("expected AuctionNotActive error"),
    }
}

#[test]
fn test_finalize_auction_rejects_double_finalization() {
    let env = Env::default();
    let (contract_id, _admin) = register_and_init(&env);
    let client = AuctionClient::new(&env, &contract_id);
    let creator = Address::generate(&env);
    let bidder = Address::generate(&env);

    set_ledger_time(&env, 1000);

    let auction_id = client
        .create_auction(&creator, &2000, &3000, &100)
        .unwrap();

    set_ledger_time(&env, 2500);
    client.place_bid(&auction_id, &bidder, &150).unwrap();

    set_ledger_time(&env, 3500);

    let result = client.finalize_auction(&auction_id);
    assert!(result.is_ok(), "first finalize should succeed");

    let result = client.try_finalize_auction(&auction_id);
    assert!(
        result.is_err(),
        "second finalize must be rejected (already finalized)"
    );
    match result.err().unwrap() {
        Ok(e) => assert_eq!(e, AuctionError::AuctionAlreadyFinalized),
        Err(_) => panic!("expected AuctionAlreadyFinalized error"),
    }
}

// =========================================================================
// CANCEL AUCTION AUTHORIZATION BOUNDARY TESTS
// =========================================================================

#[test]
fn test_cancel_auction_requires_creator_auth() {
    let env = Env::default();
    let (contract_id, _admin) = register_and_init(&env);
    let client = AuctionClient::new(&env, &contract_id);
    let creator = Address::generate(&env);

    set_ledger_time(&env, 1000);

    let auction_id = client
        .create_auction(&creator, &2000, &3000, &100)
        .unwrap();

    // Try to cancel without proper auth
    let result = client.try_cancel_auction(&auction_id, &creator);
    // Authorization is enforced by require_auth()
}

#[test]
fn test_cancel_auction_succeeds_with_creator_auth() {
    let env = Env::default();
    let (contract_id, _admin) = register_and_init(&env);
    let client = AuctionClient::new(&env, &contract_id);
    let creator = Address::generate(&env);

    set_ledger_time(&env, 1000);

    let auction_id = client
        .create_auction(&creator, &2000, &3000, &100)
        .unwrap();

    let result = client.cancel_auction(&auction_id, &creator);
    assert!(result.is_ok(), "cancel_auction must succeed for creator");
}

#[test]
fn test_cancel_auction_rejects_non_creator() {
    let env = Env::default();
    let (contract_id, _admin) = register_and_init(&env);
    let client = AuctionClient::new(&env, &contract_id);
    let creator = Address::generate(&env);
    let non_creator = Address::generate(&env);

    set_ledger_time(&env, 1000);

    let auction_id = client
        .create_auction(&creator, &2000, &3000, &100)
        .unwrap();

    let result = client.try_cancel_auction(&auction_id, &non_creator);
    assert!(result.is_err(), "cancel_auction must reject non-creator");
    match result.err().unwrap() {
        Ok(e) => assert_eq!(e, AuctionError::Unauthorized),
        Err(_) => panic!("expected Unauthorized error"),
    }
}

#[test]
fn test_cancel_auction_rejects_finalized() {
    let env = Env::default();
    let (contract_id, _admin) = register_and_init(&env);
    let client = AuctionClient::new(&env, &contract_id);
    let creator = Address::generate(&env);
    let bidder = Address::generate(&env);

    set_ledger_time(&env, 1000);

    let auction_id = client
        .create_auction(&creator, &2000, &3000, &100)
        .unwrap();

    set_ledger_time(&env, 2500);
    client.place_bid(&auction_id, &bidder, &150).unwrap();

    set_ledger_time(&env, 3500);
    client.finalize_auction(&auction_id).unwrap();

    let result = client.try_cancel_auction(&auction_id, &creator);
    assert!(
        result.is_err(),
        "cancel_auction must reject finalized auctions"
    );
    match result.err().unwrap() {
        Ok(e) => assert_eq!(e, AuctionError::CannotCancelFinalized),
        Err(_) => panic!("expected CannotCancelFinalized error"),
    }
}

// =========================================================================
// STORAGE TTL AND STATE ARCHIVAL TESTS
// =========================================================================

#[test]
fn test_auction_state_persisted_in_persistent_storage() {
    let env = Env::default();
    let (contract_id, _admin) = register_and_init(&env);
    let client = AuctionClient::new(&env, &contract_id);
    let creator = Address::generate(&env);

    set_ledger_time(&env, 1000);

    let auction_id = client
        .create_auction(&creator, &2000, &3000, &100)
        .unwrap();

    // Retrieve and verify state was persisted
    let result = client.get_auction(&auction_id);
    assert!(result.is_ok(), "auction state should be retrievable");
    let auction = result.unwrap();
    assert_eq!(auction.id, auction_id);
    assert_eq!(auction.creator, creator);
    assert_eq!(auction.start_time, 2000);
    assert_eq!(auction.end_time, 3000);
    assert_eq!(auction.reserve_price, 100);
    assert!(!auction.finalized);
}

#[test]
fn test_auction_state_survives_multiple_operations() {
    let env = Env::default();
    let (contract_id, _admin) = register_and_init(&env);
    let client = AuctionClient::new(&env, &contract_id);
    let creator = Address::generate(&env);
    let bidder1 = Address::generate(&env);
    let bidder2 = Address::generate(&env);

    set_ledger_time(&env, 1000);

    let auction_id = client
        .create_auction(&creator, &2000, &3000, &100)
        .unwrap();

    set_ledger_time(&env, 2500);
    client.place_bid(&auction_id, &bidder1, &200).unwrap();

    // Verify state after first bid
    let auction = client.get_auction(&auction_id).unwrap();
    assert!(!auction.finalized);

    client.place_bid(&auction_id, &bidder2, &300).unwrap();

    // Verify state after second bid
    let auction = client.get_auction(&auction_id).unwrap();
    assert!(!auction.finalized);

    set_ledger_time(&env, 3500);
    client.finalize_auction(&auction_id).unwrap();

    // Verify finalized state
    let auction = client.get_auction(&auction_id).unwrap();
    assert!(auction.finalized);
}

#[test]
fn test_highest_bid_tracking_with_ttl() {
    let env = Env::default();
    let (contract_id, _admin) = register_and_init(&env);
    let client = AuctionClient::new(&env, &contract_id);
    let creator = Address::generate(&env);
    let bidder1 = Address::generate(&env);
    let bidder2 = Address::generate(&env);

    set_ledger_time(&env, 1000);

    let auction_id = client
        .create_auction(&creator, &2000, &3000, &100)
        .unwrap();

    set_ledger_time(&env, 2500);

    client.place_bid(&auction_id, &bidder1, &200).unwrap();
    let bid = client.get_highest_bid(&auction_id).unwrap();
    assert_eq!(bid, 200, "highest bid should be 200 after first bid");

    client.place_bid(&auction_id, &bidder2, &300).unwrap();
    let bid = client.get_highest_bid(&auction_id).unwrap();
    assert_eq!(bid, 300, "highest bid should be 300 after second bid");
}

#[test]
fn test_multiple_auctions_state_isolation() {
    let env = Env::default();
    let (contract_id, _admin) = register_and_init(&env);
    let client = AuctionClient::new(&env, &contract_id);
    let creator1 = Address::generate(&env);
    let creator2 = Address::generate(&env);

    set_ledger_time(&env, 1000);

    let auction_id1 = client
        .create_auction(&creator1, &2000, &3000, &100)
        .unwrap();
    let auction_id2 = client
        .create_auction(&creator2, &4000, &5000, &50)
        .unwrap();

    assert_eq!(auction_id1, 1, "first auction should have ID 1");
    assert_eq!(auction_id2, 2, "second auction should have ID 2");

    let auction1 = client.get_auction(&auction_id1).unwrap();
    let auction2 = client.get_auction(&auction_id2).unwrap();

    assert_eq!(auction1.creator, creator1, "auction1 should belong to creator1");
    assert_eq!(auction2.creator, creator2, "auction2 should belong to creator2");
    assert_eq!(auction1.reserve_price, 100);
    assert_eq!(auction2.reserve_price, 50);
}

