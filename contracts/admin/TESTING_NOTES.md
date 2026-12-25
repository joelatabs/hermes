# Testing Notes for Admin Contract Improvements

## Running the Test Suite

### All Tests
```bash
cd /workspaces/hermes/contracts/admin
cargo test
```

### Individual Test Suites

**Event Assertions** (Issue #539)
```bash
cargo test --test event_assertions
```
Tests that all administrative state changes emit deterministic events with stable topics, nonce, and ledger timestamp.

**Cooldown Boundaries** (Issue #538)
```bash
cargo test --test cooldown_boundaries
```
Tests exact ledger timestamp validation for cooldown periods, including boundary conditions.

**Emergency Recovery** (Issue #537)
```bash
cargo test --test emergency_recovery
```
Tests the emergency role recovery procedure, ensuring no partial state changes occur and pending ownership is cleared.

**Timelock Integrity** (Issue #536)
```bash
cargo test --test timelock_integrity
```
Tests that ownership transfer timelocks cannot be bypassed through any entrypoint combination.

**Error Stability** (Existing)
```bash
cargo test --test err_stab
```
Verifies error codes remain stable and unchanged.

**Authorization Boundaries** (Existing)
```bash
cargo test --test auth_boundary
```
Tests authorization checks for all operations.

**Admin Lifecycle** (Existing)
```bash
cargo test --test admin_lifecycle
```
Tests core admin functionality and state transitions.

**Gas Snapshots** (Existing)
```bash
cargo test --test gas_snap
```
Verifies gas usage hasn't regressed beyond 5%.

## Test Coverage by Issue

### Issue #539: Event Assertions
- ✓ Initialization event has deterministic fields (nonce, timestamp)
- ✓ Cooldown set event includes seconds
- ✓ Cooldown disabled event is emitted
- ✓ Ownership transfer proposed event includes timelock info
- ✓ Ownership transfer accepted event records both admins
- ✓ Ownership transfer cancelled event records cancelled admin
- ✓ Events use monotonic nonce per topic
- ✓ Events include exact ledger timestamp
- ✓ Failed operations do not emit events
- ✓ Events persist across multiple state changes

### Issue #538: Cooldown Boundaries
- ✓ First action allowed immediately
- ✓ Second action blocked before period expires
- ✓ Second action allowed at exact boundary timestamp
- ✓ Second action allowed after boundary
- ✓ Failed cooldown checks don't update timestamp
- ✓ Different functions have independent cooldowns
- ✓ Ownership transfer validates at exact timestamp
- ✓ Rollback scenario with zero timestamp
- ✓ Disabled cooldown bypasses all checks

### Issue #537: Emergency Recovery
- ✓ Recovery initiation succeeds
- ✓ Code hash verification required for completion
- ✓ Correct code hash allows recovery
- ✓ New admin authorization required
- ✓ Emergency recovery clears pending ownership
- ✓ Prevents timelock bypass via recovery
- ✓ Recovery is atomic (all or nothing)
- ✓ Recovery code is cleared after use (not reusable)
- ✓ Multiple recovery sequences allowed
- ✓ Recovery with pending ownership sequence
- ✓ Recovery code override on re-initiation

### Issue #536: Timelock Bypass Prevention
- ✓ Re-proposal doesn't bypass timelock
- ✓ Cancel/re-propose starts fresh timelock
- ✓ Different new_admin doesn't bypass
- ✓ Exact boundary enforcement
- ✓ Multiple proposals (latest is active)
- ✓ Cooldown doesn't affect timelock
- ✓ Acceptance is one-time operation
- ✓ Accepting before exact boundary fails
- ✓ Every second before boundary rejected

## Specific Test Scenarios

### Boundary Testing
The implementation includes edge cases for exact timestamp boundaries:
- `1299` seconds: blocked (before `1300` boundary)
- `1300` seconds: allowed (at exact boundary)
- `1301` seconds: allowed (after boundary)

### Atomic Operations
Recovery operations test atomicity by:
1. Validating all conditions first
2. Updating storage only after validation
3. Verifying that failed recovery leaves storage unchanged

### Cooldown Independence
Tests verify that:
- Each function has its own cooldown counter
- Multiple functions can be called in sequence
- The cooldown for one function doesn't affect another

### Timelock Mechanics
Tests verify that:
- Proposing to a new admin doesn't bypass existing timelock
- Canceling and re-proposing starts a fresh timelock
- The latest proposal is the active one
- Timelocks are measured in exact seconds, not approximate periods

## Common Test Patterns

### Setting Ledger Timestamp
```rust
env.ledger().with_mut(|ledger| {
    ledger.timestamp = 1000;
});
```

### Testing Expected Errors
```rust
assert_eq!(
    client.try_some_operation(&arg),
    Err(Ok(ContractError::ExpectedError))
);
```

### Testing Success
```rust
assert!(client.some_operation(&arg).is_ok());
```

### Clearing Previous Events
```rust
env.events().all();  // Returns all events and implicitly clears state
```

## Test Execution Order

Tests can run in any order. Each test:
- Creates a fresh `Env::default()`
- Registers a new contract instance
- Sets up initial state as needed
- Is completely independent

## Debugging Failed Tests

If a test fails, check:

1. **Timestamp progression**: Is the ledger timestamp advancing correctly?
   ```rust
   env.ledger().with_mut(|ledger| {
       ledger.timestamp = new_time;
   });
   ```

2. **Authorization**: Are all required `require_auth()` calls satisfied?
   - Use `env.mock_all_auths()` to bypass auth in tests

3. **Storage state**: Is the state being updated correctly?
   - Use `client.pending_ownership()` to inspect state
   - Use `client.admin()` to check the current admin

4. **Event emission**: Are events being published?
   - Use `env.events().all()` to inspect events
   - Verify nonce is incrementing

## Performance Considerations

Gas snapshot tests are maintained in `tests/gas_snap.rs` with:
- Baseline CPU and memory measurements
- 5% regression tolerance
- Per-entrypoint isolation

Event emission overhead is minimal:
- Nonce increment: single storage operation
- Event publication: standard Soroban mechanism
- No additional validation required

## Future Improvements

Potential enhancements for consideration:
1. Add event filtering/querying utilities
2. Implement event replay/audit log
3. Add multi-signature support for recovery
4. Implement tiered recovery with multiple codes
