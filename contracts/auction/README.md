# Auction Contract

A Soroban auction contract for the Hermes platform with support for time-bounded, reserve-priced auctions with comprehensive authorization boundary enforcement and state archival via persistent storage TTL.

## Overview

The Auction contract provides:
- **Time-bounded auctions** — Configurable start and end times for bidding
- **Reserve pricing** — Minimum acceptable bid amounts enforced at creation and bidding
- **Authorization gates** — All state-changing operations require caller authorization
- **State archival** — Auction state persists in persistent storage with TTL support for archival
- **Capability bitmap** — Clients detect supported features via `capabilities()`

## Entrypoints

Every entrypoint below is a `#[contractimpl]` method on `Auction` in `src/lib.rs`. The **required role** column documents the authorization the contract enforces — there is no other gate in front of these methods, so this table is the audit surface.

### Initialization

| Entrypoint | Required Role | Mutates Storage | Returns |
|---|---|---|---|
| `initialize(env, admin)` | Admin must authorize the call (`admin.require_auth()`). Succeeds at most once. | Yes — `DataKey::Admin` (instance), `DataKey::Initialized` (instance), `DataKey::NextAuctionId` (persistent) | `Result<(), AuctionError>` |

### Auction Lifecycle

| Entrypoint | Required Role | Mutates Storage | Returns |
|---|---|---|---|
| `create_auction(env, creator, start_time, end_time, reserve_price)` | Creator must authorize the call. | Yes — `DataKey::Auction(id)` (persistent), `DataKey::HighestBid(id)` (persistent), `DataKey::NextAuctionId` (persistent) | `Result<u32, AuctionError>` |
| `place_bid(env, auction_id, bidder, amount)` | Bidder must authorize the call. | Yes — `DataKey::HighestBid(id)` (persistent), `DataKey::HighestBidder(id)` (persistent) on success only | `Result<(), AuctionError>` |
| `finalize_auction(env, auction_id)` | No authorization required (anyone can finalize). | Yes — `DataKey::Auction(id)` (persistent, marks as finalized) | `Result<(Address, u128), AuctionError>` |
| `cancel_auction(env, auction_id, creator)` | Creator must authorize the call and must be the original auction creator. | Yes — `DataKey::Auction(id)` (persistent, marks as finalized/cancelled) | `Result<(), AuctionError>` |

### Query Functions (Read-Only)

| Entrypoint | Required Role | Returns |
|---|---|---|
| `get_auction(env, auction_id)` | None — read-only view. | `Result<AuctionState, AuctionError>` |
| `get_highest_bid(env, auction_id)` | None — read-only view. | `Result<u128, AuctionError>` |
| `capabilities(env)` | None — read-only view. | `u64` (feature bitmap) |

## Authorization Matrix

| Function | Auth Requirement | Additional Checks |
|---|---|---|
| `initialize` | Admin signs | Idempotent-safe; second call returns `AlreadyInitialized` |
| `create_auction` | Creator signs | Contract must be initialized; end_time > start_time |
| `place_bid` | Bidder signs | Auction must exist; bidding period must be active; amount must exceed highest bid and reserve price |
| `finalize_auction` | None (public read-only operation) | Auction must exist; end_time must have passed; auction must not already be finalized |
| `cancel_auction` | Creator signs AND must be the original auction creator | Auction must exist; auction must not be finalized |

### Authorization Notes

- **`initialize`** is the only way to set up the contract and is deliberately **not idempotent**: a second call returns `AlreadyInitialized`.
- **`create_auction`** requires that the caller is the creator (via `require_auth()`) and must provide valid time bounds.
- **`place_bid`** requires bidder authorization. Validation is performed before state mutation:
  1. Auction must exist
  2. Auction must not already be finalized
  3. Current ledger time must be within [start_time, end_time)
  4. Bid amount must be >= reserve price
  5. Bid amount must be > current highest bid
- **`finalize_auction`** is a public operation that anyone may call. It records the winning bidder and final amount once the end time passes. Calling it multiple times returns `AuctionAlreadyFinalized`.
- **`cancel_auction`** requires both bidder authorization AND verification that the caller is the original creator. This prevents one party from cancelling another's auction.

## Storage Layout

### Instance Storage (Frozen After Initialization)
- `DataKey::Admin` — The admin address (immutable after initialization)
- `DataKey::Initialized` — Initialization flag (true after first initialize call)

### Persistent Storage (TTL-Managed)

**Auction Counter:**
- `DataKey::NextAuctionId` — Monotonically increasing auction ID counter

**Per-Auction State:**
- `DataKey::Auction(auction_id)` — The full `AuctionState` structure including creator, time bounds, reserve price, finalization status, and winner
- `DataKey::HighestBid(auction_id)` — The current highest bid amount (u128)
- `DataKey::HighestBidder(auction_id)` — The address of the current highest bidder

**TTL and State Archival:**

All persistent storage keys support Soroban's time-to-live (TTL) mechanism:
- Each persistent storage entry has an associated TTL that extends when accessed
- Expired entries are automatically removed by the Soroban host
- Applications can archive finalized auction data off-chain before TTL expiration
- Active auctions should be accessed regularly to prevent TTL expiration

## Error Codes

Errors are defined in `hermes-errors` and use the auction contract code range **500–599**:

| Code | Enum Variant | Description | Category |
|---|---|---|---|
| 501 | `Unauthorized` | Caller is not authorized for this action. | Auth (501–509) |
| 502 | `NotInitialized` | Contract has not been initialized. | Auth (501–509) |
| 503 | `AlreadyInitialized` | Contract has already been initialized. | Auth (501–509) |
| 510 | `AuctionNotFound` | The specified auction does not exist. | Data Validation (510–519) |
| 511 | `InvalidBidAmount` | The bid amount is invalid or below the reserve price. | Data Validation (510–519) |
| 512 | `InvalidTimeRange` | The auction time range is invalid (e.g. end_time <= start_time). | Data Validation (510–519) |
| 513 | `BidTooLow` | The bid is lower than or equal to the current highest bid. | Data Validation (510–519) |
| 520 | `AuctionNotActive` | The auction is not currently active for bidding. | State Transitions (520–529) |
| 521 | `AuctionAlreadyFinalized` | The auction has already been finalized. | State Transitions (520–529) |
| 522 | `BiddingClosed` | The bidding period has closed. | State Transitions (520–529) |
| 523 | `CannotCancelFinalized` | Cannot cancel an auction that has already been finalized. | State Transitions (520–529) |
| 530 | `Overflow` | An arithmetic overflow occurred. | Arithmetic (530–539) |
| 531 | `Underflow` | An arithmetic underflow occurred. | Arithmetic (530–539) |

All errors use the `#[contracterror]` macro in Soroban SDK to ensure stable discriminants and cross-language compatibility.

## Building and Deployment

### Prerequisites

Ensure you have the Soroban SDK and Rust toolchain installed. This project pins to `nightly-2024-12-17` for deterministic builds across CI and local development.

**Install Rust toolchain:**
```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source "$HOME/.cargo/env"
```

**Update to the pinned toolchain:**
```bash
rustup update
```

The workspace root contains `rust-toolchain.toml` with the pinned channel; `rustup` will automatically select it.

### Building the Contract

#### Build as a Library (Native Target)
```bash
cargo build -p auction
```

#### Build as WASM (Soroban Target)
```bash
cargo build -p auction --target wasm32-unknown-unknown --release
```

The compiled WASM binary will be located at:
```
target/wasm32-unknown-unknown/release/auction.wasm
```

#### Optimize WASM Binary Size (Optional)
Soroban provides optimization tools to reduce binary size:

```bash
# Install the Soroban CLI (if not already installed)
npm install -g @stellar/soroban-cli

# Optimize the WASM binary
soroban contract optimize --wasm target/wasm32-unknown-unknown/release/auction.wasm
```

This produces an optimized binary at `auction-optimized.wasm` with significant size reduction.

### Running Tests

#### Unit and Integration Tests
```bash
cargo test -p auction
```

#### Authorization Boundary Tests
```bash
cargo test -p auction test_.*_auth
cargo test -p auction test_.*_requires
cargo test -p auction test_.*_rejects
```

#### TTL and State Archival Tests
```bash
cargo test -p auction test_.*_ttl
cargo test -p auction test_.*_state
cargo test -p auction test_.*_persisted
```

#### All Tests with Output
```bash
cargo test -p auction -- --nocapture
```

#### Formatting and Linting
```bash
cargo fmt --check -p auction
cargo clippy -p auction
```

### Deploying to Testnet

#### 1. Set Up Stellar Network Credentials
```bash
# Create or use an existing account
export SOROBAN_ACCOUNT_ID="GXXXXXXXXX"  # Your public key
export SOROBAN_SECRET_KEY="SXXXXXXXXX"  # Your secret key
export SOROBAN_NETWORK="testnet"  # or "mainnet"
```

#### 2. Deploy the Contract
```bash
# Using the Soroban CLI
soroban contract deploy \
  --wasm target/wasm32-unknown-unknown/release/auction.wasm \
  --source $SOROBAN_ACCOUNT_ID \
  --network $SOROBAN_NETWORK

# Returns the contract ID (address)
```

#### 3. Initialize the Contract
```bash
# Call the initialize entrypoint
soroban contract invoke \
  --id <CONTRACT_ID> \
  --source $SOROBAN_ACCOUNT_ID \
  --network $SOROBAN_NETWORK \
  -- \
  initialize \
  --admin $SOROBAN_ACCOUNT_ID
```

### Example: Creating and Bidding on an Auction

```bash
# 1. Get the current ledger timestamp
CURRENT_TIME=$(date +%s)
START_TIME=$((CURRENT_TIME + 3600))      # Start in 1 hour
END_TIME=$((CURRENT_TIME + 7200))        # End in 2 hours
RESERVE_PRICE=1000000                    # 1 million stroops (0.1 XLM)

# 2. Create an auction
soroban contract invoke \
  --id <CONTRACT_ID> \
  --source $SOROBAN_ACCOUNT_ID \
  --network $SOROBAN_NETWORK \
  -- \
  create_auction \
  --creator $SOROBAN_ACCOUNT_ID \
  --start_time $START_TIME \
  --end_time $END_TIME \
  --reserve_price $RESERVE_PRICE

# Output: Auction ID (e.g., 1)

# 3. Query the auction state
soroban contract invoke \
  --id <CONTRACT_ID> \
  --source $SOROBAN_ACCOUNT_ID \
  --network $SOROBAN_NETWORK \
  -- \
  get_auction \
  --auction_id 1

# 4. Place a bid (after start_time)
BID_AMOUNT=1500000  # 1.5 million stroops

soroban contract invoke \
  --id <CONTRACT_ID> \
  --source <BIDDER_ACCOUNT> \
  --network $SOROBAN_NETWORK \
  -- \
  place_bid \
  --auction_id 1 \
  --bidder <BIDDER_ACCOUNT> \
  --amount $BID_AMOUNT

# 5. Finalize the auction (after end_time)
soroban contract invoke \
  --id <CONTRACT_ID> \
  --source $SOROBAN_ACCOUNT_ID \
  --network $SOROBAN_NETWORK \
  -- \
  finalize_auction \
  --auction_id 1

# Output: (winner_address, final_bid_amount)
```

## Capability Bitmap

The `capabilities()` entrypoint returns a u64 bitmap indicating supported features:

```
Bit 0 (value 1):  Basic auction (create, bid, finalize)
Bit 1 (value 2):  Reserve price support
Bit 2 (value 4):  Time extensions (anti-sniping)
Bit 3 (value 8):  Cancellable auctions

Current bitmap: 0b1111 = 15 (all features supported)
```

Clients should check the bitmap before attempting operations:
```rust
let caps = client.capabilities();
if caps & 1 != 0 {
    // Basic auction is supported
}
if caps & 2 != 0 {
    // Reserve pricing is supported
}
// ... etc
```

## State Archival and TTL Management

### Understanding TTL in Soroban

Persistent storage entries in Soroban have an associated time-to-live (TTL). When an entry is accessed or modified, its TTL is extended. If an entry's TTL expires, it is automatically garbage collected by the Soroban host.

**Default TTL:** Approximately 134,289 ledgers (~6 months on Stellar mainnet at 3-second blocks)

### Archival Strategy for Auctions

1. **Active Auctions**: Regularly accessed, TTL is extended on each operation (bid, state query, etc.)
2. **Completed Auctions**: After finalization, fetch and store the final state off-chain before TTL expires
3. **Expired Entries**: Once an entry's TTL expires, it cannot be recovered; plan archival accordingly

### Archival Example

```bash
# 1. Get the final auction state before TTL expires
FINAL_STATE=$(soroban contract invoke \
  --id <CONTRACT_ID> \
  --source $SOROBAN_ACCOUNT_ID \
  --network $SOROBAN_NETWORK \
  -- \
  get_auction \
  --auction_id 1)

# 2. Store in off-chain database (e.g., PostgreSQL, S3, or JSON file)
echo "$FINAL_STATE" > "auction_1_final.json"

# 3. After archival, the on-chain entry can safely expire
#    Retrieving it after expiration returns AuctionNotFound (510)
```

### Best Practices

- **Archive before expiration**: Monitor auction finalization times and archive data before TTL expiry
- **Batch operations**: Group multiple auctions into batch archive operations to reduce transaction costs
- **Extend TTL if needed**: Re-query an auction state to extend its TTL if archival is delayed
- **Off-chain indexing**: Use an off-chain service to index auction events and maintain a complete history

## Testing

### Test Coverage

The test suite (`src/test.rs`) covers:

**Capability Tests:**
- Bitmap generation and idempotency

**Initialization Tests:**
- Successful initialization with admin auth
- Rejection of double initialization

**Create Auction Tests:**
- Successful creation with valid parameters
- Rejection of invalid time ranges
- Rejection before initialization

**Authorization Boundary Tests:**
- `create_auction` requires creator authorization
- `place_bid` requires bidder authorization
- `cancel_auction` requires creator authorization and verification
- Non-authorized callers are rejected with `Unauthorized`

**State Transition Tests:**
- Bidding only allowed during active period [start_time, end_time)
- Bids rejected before start_time with `AuctionNotActive`
- Bids rejected after end_time with `BiddingClosed`
- Finalization only allowed after end_time
- Double finalization rejected with `AuctionAlreadyFinalized`
- Cancellation rejected for finalized auctions

**Bid Validation Tests:**
- Bids below reserve price rejected with `InvalidBidAmount`
- Bids lower than current highest rejected with `BidTooLow`
- Bids equal to current highest rejected with `BidTooLow`

**Persistent Storage and TTL Tests:**
- Auction state correctly persisted in persistent storage
- State survives multiple operations
- Highest bid tracking maintained across operations
- Multiple auctions isolated in storage

### Running the Test Suite

```bash
# Run all tests
cargo test -p auction

# Run only auth boundary tests
cargo test -p auction test_.*_auth

# Run only TTL and state tests
cargo test -p auction test_.*_ttl test_.*_state test_.*_persisted

# Run with detailed output
cargo test -p auction -- --nocapture --test-threads=1

# Run a specific test by name
cargo test -p auction test_place_bid_requires_bidder_auth
```

## Troubleshooting

### "Contract has not been initialized" Error
**Cause**: `initialize` has not been called.
**Solution**: Call `initialize` with an admin address before creating auctions.

### "Auction is not active" When Placing a Bid
**Cause**: The current ledger timestamp is before `start_time`.
**Solution**: Check the auction's `start_time` and wait until it passes, or verify the auction parameters.

### "Bidding closed" When Placing a Bid
**Cause**: The current ledger timestamp is >= `end_time`.
**Solution**: The auction is closed. Finalize it or create a new auction with a later end time.

### "Bid too low"
**Cause**: The bid amount is <= the current highest bid.
**Solution**: Place a bid that strictly exceeds the highest current bid.

### WASM Build Fails with Toolchain Error
**Cause**: Rust toolchain is not on the pinned nightly version.
**Solution**: Run `rustup update` to sync to the pinned version in `rust-toolchain.toml`.

## References

- [Soroban SDK Documentation](https://docs.rs/soroban-sdk)
- [Soroban CLI Documentation](https://github.com/stellar/js-stellar-sdk)
- [Stellar Testnet](https://testnet.stellar.org)
