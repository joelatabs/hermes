# Ownership Transfer Rollback Scenarios

This document details the rollback scenarios tested in `ownership_transfer_rollback.rs`. Each scenario validates that invalid inputs do not cause partial state changes.

## Scenario Categories

### 1. Invalid Input Rejection

| Scenario | Test | Error | State Verification |
|----------|------|-------|-------------------|
| Self-transfer | `ownership_transfer_rejects_self_transfer_proposal` | `InvalidNewOwner` | No pending ownership created |
| Non-admin proposes | `ownership_transfer_rollback_on_unauthorized_proposal` | `Unauthorized` | No pending ownership created |
| Accept without proposal | `ownership_transfer_rollback_on_accept_without_proposal` | `OwnershipTransferNotProposed` | Current admin unchanged |
| Wrong candidate accepts | `ownership_transfer_rollback_on_wrong_candidate_acceptance` | `Unauthorized` | Pending ownership unchanged |
| Cancel without proposal | `ownership_transfer_rollback_on_cancel_without_proposal` | `OwnershipTransferNotProposed` | Current admin unchanged |
| Non-admin cancels | `ownership_transfer_rollback_on_unauthorized_cancel` | `Unauthorized` | Pending ownership unchanged |

### 2. Timelock Violations

| Scenario | Test | Error | State Verification |
|----------|------|-------|-------------------|
| Accept before timelock | `ownership_transfer_rollback_on_premature_acceptance` | `OwnershipTransferTimelocked` | Pending ownership unchanged |
| Accept 1 sec early | `ownership_transfer_boundary_acceptance_one_second_early` | `OwnershipTransferTimelocked` | Current admin unchanged |
| Accept at boundary (SUCCESS) | `ownership_transfer_boundary_acceptance_at_exact_timelock` | None | Admin updated, pending cleared |

### 3. State Transitions

| Scenario | Test | Expected Behavior | Verification |
|----------|------|-------------------|--------------|
| Multiple proposals | `ownership_transfer_boundary_multiple_proposals` | Second overwrites first | New pending captures latest state |
| Cancel then re-propose | Implicit in other tests | Can re-propose after cancel | No corruption of state |
| Successful acceptance | `ownership_transfer_success_path` | Complete state transition | Admin updated, pending cleared |

## Rollback Guarantees

### Atomicity
Each test verifies that **either all state changes commit or none do**:

```rust
// Invalid proposal: State unchanged
assert!(pending_ownership_before == pending_ownership_after);
assert!(admin_before == admin_after);

// Failed acceptance: State unchanged  
assert!(admin_before == admin_after);
assert!(pending_before == pending_after);

// Successful acceptance: All changes commit
assert!(admin_changed);
assert!(pending_cleared);
```

### No Partial Updates
The admin contract prevents partial state updates by:
1. Checking authorization first (before any storage write)
2. Validating timelock before any storage write
3. Atomic removal of pending ownership on success (single storage operation)
4. No intermediate states that could leak to callers

### Error Signals
All rollback scenarios:
- Return the specific error that caused the rollback
- Do not suppress or mask failures
- Preserve all state for caller investigation

## Failure Paths Tested

### Authorization Failures
- Caller is not the current admin (3 scenarios)
- Caller is not the proposed new admin (1 scenario)
- Result: No state change, `Unauthorized` error

### Validity Failures  
- New admin equals current admin (1 scenario)
- Result: No state change, `InvalidNewOwner` error

### Sequencing Failures
- No pending proposal exists (2 scenarios)
- Result: No state change, `OwnershipTransferNotProposed` error
- Timelock not yet expired (2 scenarios)
- Result: No state change, `OwnershipTransferTimelocked` error

## State Snapshots

### Before Each Failure Test
```rust
let admin_before = client.admin();
let pending_before = client.pending_ownership();
```

### After Each Failure Test
```rust
let admin_after = client.admin();
let pending_after = client.pending_ownership();

// Verify no changes
assert_eq!(admin_before, admin_after);
assert_eq!(pending_before, pending_after);
```

## Success Path Validation

The `ownership_transfer_success_path` test verifies the inverse:
- Admin DOES change after successful acceptance
- Pending ownership IS cleared after successful acceptance
- Changes happen exactly once (no race condition simulation)

## Integration Notes

### With Cooldown System
The admin contract has separate cooldown enforcement. These tests do not cover cooldown in ownership transfer, as:
- `propose_ownership` and `accept_ownership` bypass cooldown
- Cooldown only applies to other admin actions (like `set_admin_cooldown`)
- Cooldown is tested separately in other test modules

### With Existing Admin Contract State
Tests assume a fresh contract per test via `setup()`:
- Each test starts with a clean `Env`
- Contract is initialized once per test
- No cross-test state pollution

### Atomicity Across Storage Layers
The Soroban SDK storage is single-threaded in tests, ensuring:
- No concurrent modification during transaction
- Either all storage operations complete or none do
- Tests accurately reflect production safety

## Edge Cases Not Covered (By Design)

The following are out of scope for this module:
- **Storage errors** - Soroban SDK handles store exhaustion
- **Cryptographic failures** - `require_auth()` is tested separately
- **Ledger timestamp anomalies** - Soroban ledger provides monotonic timestamps
- **Contract execution limits** - Runtime enforces gas limits
- **Environment edge cases** - Framework tests cover `Env::default()` behavior

## Test Maintenance

When updating ownership transfer logic:
1. Run all 13 tests
2. Verify no tests change from failure to success (new feature should add new tests)
3. Verify no tests change error codes
4. Add new tests for new error paths or behavior
5. Update this documentation

## Verification Script

```bash
#!/bin/bash
set -e

cd contracts/admin

echo "Running ownership transfer rollback tests..."
cargo test --test ownership_transfer_rollback -- --nocapture

echo "Running all admin contract tests..."
cargo test -p admin

echo "Checking code formatting..."
cargo fmt --check

echo "✅ All rollback scenarios verified!"
```
