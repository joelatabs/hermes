# Validator trust and reward assumptions

The validators contract is a registry and policy component, not a token vault
or a reward distributor. Treat the values stored here as coordination data,
not proof that an equivalent balance was deposited or locked.

## Trust boundaries

- A validator must authorize its own registration, deregistration, and stake
  updates. The contract stores the declared stake amount but does not transfer,
  escrow, or verify tokens.
- The admin controls stake limits, active status, scores, pause state, and
  ownership. An admin can therefore influence which registered validators are
  eligible for resolution. Ownership is transferred immediately by
  `transfer_ownership`; there is no acceptance or timelock step.
- Consumers must check that a validator is registered and active when
  calculating a quorum. Registration alone does not make an inactive validator
  eligible.
- Admin-managed `score` is application-defined metadata. It is not calculated
  by this contract and is not an entitlement to a payment.
- The active-round flag prevents deregistration until the admin ends the
  resolution round. The round orchestrator and admin are trusted to clear that
  flag when the round has completed.

## Reward assumptions

This contract contains no reward accrual, payout, slashing, or token-balance
accounting. Stake and score changes only update registry records. Any
application that pays rewards must implement and document its own funding,
eligibility, calculation, and withdrawal rules, and must not interpret the
stored stake as tokens held by this contract.

## Example commands

From the repository root, inspect this contract's behavior with:

```sh
cargo test -p validators --test events_rotation
```

Run the stateful registration/rotation fuzz target with nightly Rust and
`cargo-fuzz` installed:

```sh
cargo +nightly fuzz run --fuzz-dir contracts/validators/fuzz registration_rotation
```

The target checks that the registered list and count agree after arbitrary
registration, deregistration, stake-boundary, and ownership-handoff sequences.
It also verifies that each recorded stake remains within configured bounds.
