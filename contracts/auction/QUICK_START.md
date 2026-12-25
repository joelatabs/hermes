# Auction Contract Quick Start

Fast reference guide for building, testing, and deploying the auction contract.

## Quick Links

- 📖 [Main Documentation](README.md)
- 🚀 [Deployment Guide](DEPLOYMENT.md)
- ✅ [Testing Guide](TESTING.md)
- 📊 [Implementation Summary](IMPLEMENTATION_SUMMARY.md)

## Build Commands

### Test
```bash
cd /workspaces/hermes
cargo test -p auction
```

### Format Check
```bash
cargo fmt --check -p auction
```

### WASM Build
```bash
cargo build -p auction --target wasm32-unknown-unknown --release
# Output: target/wasm32-unknown-unknown/release/auction.wasm
```

### WASM Optimization
```bash
soroban contract optimize --wasm target/wasm32-unknown-unknown/release/auction.wasm
# Output: auction.optimized.wasm
```

## Deployment (Testnet)

### 1. Setup
```bash
# Create account
soroban config identity create testnet-admin --no-fund

# Fund with Friendbot
curl "https://friendbot.stellar.org/?addr=$(soroban config identity show testnet-admin)"
```

### 2. Deploy
```bash
CONTRACT_ID=$(soroban contract deploy \
  --wasm target/wasm32-unknown-unknown/release/auction.wasm \
  --source testnet-admin \
  --network testnet)
echo "Contract: $CONTRACT_ID"
```

### 3. Initialize
```bash
soroban contract invoke \
  --id "$CONTRACT_ID" \
  --source testnet-admin \
  --network testnet \
  -- \
  initialize \
  --admin $(soroban config identity show testnet-admin)
```

## Usage Examples

### Create Auction
```bash
START=$(($(date +%s) + 3600))
END=$(($(date +%s) + 7200))

soroban contract invoke \
  --id "$CONTRACT_ID" \
  --source testnet-admin \
  --network testnet \
  -- \
  create_auction \
  --creator $(soroban config identity show testnet-admin) \
  --start_time "$START" \
  --end_time "$END" \
  --reserve_price 1000000
# Returns: Auction ID (e.g., 1)
```

### Place Bid
```bash
soroban contract invoke \
  --id "$CONTRACT_ID" \
  --source testnet-bidder \
  --network testnet \
  -- \
  place_bid \
  --auction_id 1 \
  --bidder $(soroban config identity show testnet-bidder) \
  --amount 1500000
```

### Finalize
```bash
soroban contract invoke \
  --id "$CONTRACT_ID" \
  --source testnet-admin \
  --network testnet \
  -- \
  finalize_auction \
  --auction_id 1
# Returns: (winner_address, final_bid_amount)
```

### Query
```bash
soroban contract invoke \
  --id "$CONTRACT_ID" \
  --source testnet-admin \
  --network testnet \
  -- \
  get_auction \
  --auction_id 1
```

## Error Codes

| Code | Error | Meaning |
|------|-------|---------|
| 501 | Unauthorized | Caller not authorized |
| 502 | NotInitialized | Contract not initialized |
| 503 | AlreadyInitialized | Contract already initialized |
| 510 | AuctionNotFound | Auction doesn't exist |
| 511 | InvalidBidAmount | Bid below reserve price |
| 512 | InvalidTimeRange | End time ≤ start time |
| 513 | BidTooLow | Bid not higher than current |
| 520 | AuctionNotActive | Before start or after end |
| 521 | AuctionAlreadyFinalized | Auction already finalized |
| 522 | BiddingClosed | After end time |
| 523 | CannotCancelFinalized | Finalized auction can't cancel |
| 530 | Overflow | Arithmetic overflow |
| 531 | Underflow | Arithmetic underflow |

## Tests

### Run All Tests
```bash
cargo test -p auction
```

### Auth Boundary Tests
```bash
cargo test -p auction test_.*_auth
cargo test -p auction test_.*_requires
cargo test -p auction test_.*_rejects
```

### Storage Tests
```bash
cargo test -p auction test_.*_state
cargo test -p auction test_.*_ttl
cargo test -p auction test_.*_persisted
```

### Specific Test
```bash
cargo test -p auction test_place_bid_requires_bidder_auth -- --exact
```

## Features

- ✅ Time-bounded auctions
- ✅ Reserve pricing
- ✅ Highest bid tracking
- ✅ Finalization with winner recording
- ✅ Auction cancellation
- ✅ Authorization enforcement
- ✅ Persistent storage with TTL
- ✅ Comprehensive error handling

## Resources

- [Soroban Documentation](https://developers.stellar.org/docs/learn/soroban)
- [Stellar Testnet Faucet](https://friendbot.stellar.org)
- [Stellar Expert (Explorer)](https://stellar.expert/explorer/testnet)
- [Contract README](README.md)
- [Deployment Guide](DEPLOYMENT.md)

## Troubleshooting

### "Command not found: cargo"
Install Rust: https://rustup.rs

### "Command not found: soroban"
Install Soroban CLI: `npm install -g @stellar/soroban-cli`

### "Unauthorized" Error
Ensure the account is funded and you're using the correct `--source` account.

### "Insufficient balance"
Use Friendbot to fund your testnet account: https://friendbot.stellar.org

### "Contract not found"
Deploy the contract first (see Deployment section above).

## Support

Detailed documentation:
- [README.md](README.md) — Complete contract reference
- [DEPLOYMENT.md](DEPLOYMENT.md) — Build and deployment guide
- [TESTING.md](TESTING.md) — Test documentation
- [IMPLEMENTATION_SUMMARY.md](IMPLEMENTATION_SUMMARY.md) — Status and coverage
