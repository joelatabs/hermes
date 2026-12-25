# Auction Contract Deployment Guide

This guide covers building, optimizing, and deploying the Auction contract to Stellar Soroban networks.

## Prerequisites

### System Requirements
- **OS:** Linux, macOS, or Windows (with WSL2)
- **RAM:** 2GB minimum (4GB recommended)
- **Disk:** 2GB free space for toolchain and builds
- **Network:** Internet access for downloading dependencies

### Required Tools

#### 1. Rust Toolchain
Install Rust with the pinned nightly version and WASM target:

```bash
# Install Rust
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source "$HOME/.cargo/env"

# Update to pinned version (automatically uses rust-toolchain.toml)
rustup update

# Verify installation
rustc --version
cargo --version
```

**Output should show:**
```
rustc 1.84.0-nightly (xxxx-xx-xx xxxxxxx)
cargo 1.84.0-nightly (xxxx-xx-xx xxxxxxx)
```

#### 2. Soroban CLI
Install the Soroban CLI for contract deployment and invocation:

```bash
# Using npm (recommended)
npm install -g @stellar/soroban-cli

# Or using cargo
cargo install soroban-cli

# Verify installation
soroban --version
```

#### 3. Node.js (Optional, for Soroban CLI)
If using npm to install Soroban CLI:

```bash
# macOS
brew install node

# Ubuntu/Debian
sudo apt-get install nodejs npm

# or visit https://nodejs.org
```

## Building the Contract

### Native Build (Testing)

Build for the native target to run unit tests:

```bash
cd /workspaces/hermes

# Build the contract library
cargo build -p auction

# Run tests
cargo test -p auction

# Check formatting and linting
cargo fmt --check -p auction
cargo clippy -p auction
```

### WASM Build (Deployment)

Build the contract as WebAssembly for Soroban:

```bash
cd /workspaces/hermes

# Build WASM binary with release optimizations
cargo build -p auction --target wasm32-unknown-unknown --release

# Output binary location:
# target/wasm32-unknown-unknown/release/auction.wasm
```

**Build artifact details:**
- **Size:** ~150–200 KB (before optimization)
- **Optimization:** Release profile with LTO and size optimization
- **Target:** `wasm32-unknown-unknown` (Soroban standard)

### WASM Optimization (Recommended)

Reduce binary size by 30–50% using the `soroban contract optimize` tool:

```bash
# Optimize the WASM binary
soroban contract optimize \
  --wasm target/wasm32-unknown-unknown/release/auction.wasm

# Output: auction.optimized.wasm (in the current directory)
```

**Optimization details:**
- Removes debug symbols and unused code
- Applies WebAssembly-specific optimizations
- Maintains identical functionality
- Reduces deployment cost and storage usage

**Before optimization:** ~180 KB
**After optimization:** ~90–110 KB (varies)

### Verification

Verify the build output:

```bash
# Check WASM binary exists and is executable
file target/wasm32-unknown-unknown/release/auction.wasm

# Output should indicate: data (WebAssembly binary)

# Check file size
ls -lh target/wasm32-unknown-unknown/release/auction.wasm
```

## Network Configuration

### Testnet Setup

Configure credentials for Soroban Testnet:

```bash
# Set environment variables
export SOROBAN_ACCOUNT_ID="GXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXX"
export SOROBAN_SECRET_KEY="SXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXX"
export SOROBAN_NETWORK="testnet"
export SOROBAN_RPC_HOST="https://soroban-testnet.stellar.org"

# Or use Soroban CLI to manage accounts
soroban config identity create testnet-admin \
  --secret-key "$SOROBAN_SECRET_KEY"

# Set the active identity
soroban config identity default testnet-admin
```

**Testnet RPC Endpoint:** `https://soroban-testnet.stellar.org`

### Futurenet Setup

For early testing:

```bash
export SOROBAN_NETWORK="futurenet"
export SOROBAN_RPC_HOST="https://rpc-futurenet.stellar.org"
```

**Futurenet RPC Endpoint:** `https://rpc-futurenet.stellar.org`

### Mainnet Setup (Production)

```bash
export SOROBAN_NETWORK="mainnet"
export SOROBAN_RPC_HOST="https://soroban-mainnet.stellar.org"
```

**Mainnet RPC Endpoint:** `https://soroban-mainnet.stellar.org`

**Warning:** Mainnet deployments use real XLM and cannot be undone. Test thoroughly on testnet first.

## Deployment Process

### Step 1: Obtain Testnet Credentials

Fund your Soroban account with testnet XLM:

```bash
# Create a keypair
soroban config identity create testnet-admin --no-fund

# Get the public key
soroban config identity show testnet-admin

# Fund it using the Stellar Testnet Friendbot
# Visit: https://friendbot.stellar.org/?addr=GXXXXXXXXX
# or use curl:
curl "https://friendbot.stellar.org/?addr=$(soroban config identity show testnet-admin)"

# Verify funding (wait ~10 seconds)
soroban account balance testnet-admin
```

**Expected output:** Balance should be > 0 XLM

### Step 2: Upload Contract Code

Deploy the WASM binary to the Soroban network:

```bash
# Using the optimized binary (recommended)
WASM_FILE="auction.optimized.wasm"

# If you don't have an optimized binary, use:
# WASM_FILE="target/wasm32-unknown-unknown/release/auction.wasm"

# Deploy the contract
CONTRACT_ID=$(soroban contract deploy \
  --wasm "$WASM_FILE" \
  --source testnet-admin \
  --network testnet)

echo "Deployed contract ID: $CONTRACT_ID"

# Save for later use
echo "export AUCTION_CONTRACT_ID=$CONTRACT_ID" >> ~/.bash_profile
source ~/.bash_profile
```

**Output example:**
```
Deployed contract ID: CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAABSC4
```

This contract ID is your deployment address on Soroban. All interactions use this ID.

### Step 3: Initialize the Contract

Call the `initialize` entrypoint with your admin account:

```bash
ADMIN_ID=$(soroban config identity show testnet-admin)

soroban contract invoke \
  --id "$CONTRACT_ID" \
  --source testnet-admin \
  --network testnet \
  -- \
  initialize \
  --admin "$ADMIN_ID"

# Expected output: success (no error means success)
```

The contract is now initialized and ready for auction creation.

### Step 4: Verify Deployment

Check that the contract responds to queries:

```bash
# Query the capabilities bitmap
soroban contract invoke \
  --id "$CONTRACT_ID" \
  --source testnet-admin \
  --network testnet \
  -- \
  capabilities

# Expected output: 15 (0b1111 — all capabilities enabled)
```

## Usage Examples

### Create an Auction

```bash
# Calculate time bounds (in Unix seconds)
CURRENT_TIME=$(date +%s)
START_TIME=$((CURRENT_TIME + 3600))      # Start in 1 hour
END_TIME=$((CURRENT_TIME + 7200))        # End in 2 hours
RESERVE_PRICE=1000000                    # 1 million stroops (0.1 XLM)

# Get the creator address (using the same account for testing)
CREATOR=$(soroban config identity show testnet-admin)

# Create the auction
AUCTION_ID=$(soroban contract invoke \
  --id "$CONTRACT_ID" \
  --source testnet-admin \
  --network testnet \
  -- \
  create_auction \
  --creator "$CREATOR" \
  --start_time "$START_TIME" \
  --end_time "$END_TIME" \
  --reserve_price "$RESERVE_PRICE" | tr -d '\n')

echo "Created auction ID: $AUCTION_ID"
export AUCTION_ID
```

### Query Auction State

```bash
soroban contract invoke \
  --id "$CONTRACT_ID" \
  --source testnet-admin \
  --network testnet \
  -- \
  get_auction \
  --auction_id "$AUCTION_ID"

# Expected output:
# {
#   "id": 1,
#   "creator": "GXXXX...",
#   "start_time": 1234567890,
#   "end_time": 1234571490,
#   "reserve_price": 1000000,
#   "finalized": false,
#   "winner": null,
#   "final_bid": null
# }
```

### Place a Bid

```bash
# Wait for the auction to become active (after start_time)
sleep 3610  # Wait 1 hour + 10 seconds

# Get the bidder account (create a separate one for testing)
soroban config identity create testnet-bidder --no-fund
BIDDER=$(soroban config identity show testnet-bidder)

# Fund the bidder (use Friendbot)
curl "https://friendbot.stellar.org/?addr=$BIDDER"
sleep 5

# Place a bid
BID_AMOUNT=1500000  # 1.5 million stroops

soroban contract invoke \
  --id "$CONTRACT_ID" \
  --source testnet-bidder \
  --network testnet \
  -- \
  place_bid \
  --auction_id "$AUCTION_ID" \
  --bidder "$BIDDER" \
  --amount "$BID_AMOUNT"

# Expected output: success (no error)
```

### Finalize the Auction

```bash
# Wait for the auction to end (after end_time)
sleep 7210  # Wait 2 hours + 10 seconds

# Finalize the auction (anyone can call this)
RESULT=$(soroban contract invoke \
  --id "$CONTRACT_ID" \
  --source testnet-admin \
  --network testnet \
  -- \
  finalize_auction \
  --auction_id "$AUCTION_ID")

echo "Finalization result: $RESULT"

# Expected output:
# [winner_address, final_bid_amount]
# Example: ["GXXXX...", 1500000]
```

## Cost Estimation

Soroban contract operations incur costs in stroops (1 stroop = 0.0000001 XLM):

| Operation | Cost Range | Notes |
|-----------|-----------|-------|
| Deploy contract | 100,000–300,000 stroops (~0.01–0.03 XLM) | One-time cost; depends on binary size |
| Initialize contract | 10,000–50,000 stroops | One-time cost |
| Create auction | 20,000–100,000 stroops | Per auction |
| Place bid | 20,000–80,000 stroops | Per bid |
| Finalize auction | 10,000–50,000 stroops | Per finalization |
| Query (read-only) | 0 stroops | No cost |

**Example deployment cost (testnet):**
- Deploy WASM: 200,000 stroops = 0.02 XLM
- Initialize: 30,000 stroops = 0.003 XLM
- **Total:** ~230,000 stroops = 0.023 XLM

**Actual costs depend on:**
- Current network load
- Operation complexity and storage usage
- Size of the compiled WASM binary

## Monitoring and Debugging

### View Transaction Details

```bash
# Get the last transaction hash
HASH=$(soroban contract invoke ... 2>&1 | grep "Transaction ID")

# View transaction on Stellar Expert (testnet)
echo "https://stellar.expert/explorer/testnet/tx/$HASH"
```

### Check Contract Storage

```bash
# View all storage entries (if supported by RPC)
soroban contract inspect \
  --id "$CONTRACT_ID" \
  --source testnet-admin \
  --network testnet
```

### Error Troubleshooting

| Error | Cause | Solution |
|-------|-------|----------|
| `Unauthorized (501)` | Missing or incorrect auth | Verify `--source` account has sufficient XLM and is authorized |
| `NotInitialized (502)` | `initialize` not called | Call `initialize` before other operations |
| `InvalidTimeRange (512)` | End time <= start time | Verify `end_time > start_time` in creation parameters |
| `AuctionNotFound (510)` | Invalid auction ID | Verify `auction_id` matches created auction |
| `Insufficient balance` | Not enough XLM for fees | Use Friendbot to fund account |
| `Connection refused` | Invalid RPC endpoint | Verify `SOROBAN_RPC_HOST` environment variable |

## Upgrading Contracts

Soroban contracts are immutable once deployed. To deploy a newer version:

1. Build the new WASM binary
2. Deploy as a new contract (get a new contract ID)
3. Update clients to use the new contract ID
4. Plan data migration or state transfer if needed

Alternatively, design contracts with upgrade paths using an admin-controlled router or proxy pattern.

## Production Deployment Checklist

Before deploying to mainnet:

- [ ] All tests pass on testnet (`cargo test -p auction`)
- [ ] Code reviewed for security and correctness
- [ ] Contract deployed and initialized on testnet
- [ ] Multiple auctions created and finalized on testnet
- [ ] Bidding functionality tested end-to-end
- [ ] TTL and state archival tested (if applicable)
- [ ] Gas costs estimated and acceptable
- [ ] Team reviewed deployment plan and rollback procedures
- [ ] Contract audit completed (if applicable for production)
- [ ] Error handling and edge cases tested
- [ ] Documentation updated for supported features
- [ ] Monitoring and alerting configured
- [ ] Backup procedures in place for critical state

## Rollback Procedures

### If Contract Deployment Fails

1. Identify the error from CLI output
2. Fix the issue in the contract code
3. Rebuild the WASM binary
4. Deploy a new version (gets a new contract ID)
5. Update all client references to the new contract ID

### If Contract Initialization Fails

1. Redeploy the contract (new contract ID)
2. Initialize with correct parameters
3. Resume normal operations

### If Critical Bug Is Discovered Post-Deployment

1. Create a patched version of the contract
2. Deploy the new version (new contract ID)
3. Notify users and migrate to the new contract
4. Plan data archival from the old contract before TTL expiry

## Additional Resources

- [Soroban Documentation](https://developers.stellar.org/docs/learn/soroban)
- [Soroban CLI Reference](https://github.com/stellar/stellar-cli)
- [Stellar Testnet Faucet](https://friendbot.stellar.org)
- [Stellar Expert (Explorer)](https://stellar.expert/explorer/testnet)
- [Rust Soroban SDK](https://docs.rs/soroban-sdk/latest/soroban_sdk/)

## Support

For deployment issues or questions:
1. Check the [Soroban documentation](https://developers.stellar.org/docs/learn/soroban)
2. Review this deployment guide for common issues
3. Check contract error codes in `contracts/auction/README.md`
4. Consult the test suite (`src/test.rs`) for usage examples
