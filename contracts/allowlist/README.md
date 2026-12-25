# Allowlist Contract

## Storage and upgrade compatibility

The contract stores its initialization flag and admin address in persistent
storage and mirrors both values in instance storage. Reads prefer the persistent
value and fall back to instance storage when it is absent. This preserves access
to deployments whose initialization data exists only in instance storage.

The allowlist registry is stored persistently under `DataKey::AllowlistRegistry`.
Each allowlist's address vector is stored persistently under the composite key
`(Symbol("Allowlist"), allowlist_id)`. These key types and values are part of the
storage interface: upgrades must retain the same contract ID and must not rename
or change their encoding.

An in-place contract upgrade retains the contract's storage. Deploying a new
contract creates a different storage namespace and does **not** copy allowlists,
the registry, or admin state. This contract has no migration entrypoint; copying
state to a new contract must be performed by a separately reviewed migration
process. Do not initialize a legacy deployment again: initialization detects
the existing flag and returns `AlreadyInitialized`.

## Reentrancy boundary

Mutation entrypoints only authenticate the admin, read or write this contract's
storage, and publish events. They do not invoke other contracts or transfer
assets, so there is no external callback point through which a callee can
reenter a mutation. If an external interaction is added in the future, its
state-effects ordering and reentrancy behavior need dedicated tests.

## Error codes

`src/err.rs` is the canonical definition of the public numeric errors. Keep
these discriminants stable for deployed clients and error-stability tests.

| Code | Error | Meaning |
| ---: | --- | --- |
| 1 | `Unauthorized` | The authenticated address is not the admin. |
| 2 | `NotInitialized` | The contract has not been initialized. |
| 3 | `AlreadyInitialized` | Initialization was already completed. |
| 4 | `AllowlistNotFound` | The requested allowlist ID is not registered or stored. |
| 5 | `AllowlistAlreadyExists` | The requested allowlist ID already exists. |
| 6 | `AddressAlreadyInAllowlist` | The address is already present. |
| 7 | `AddressNotInAllowlist` | The address is not present. |
| 8 | `AllowlistEmpty` | Reserved error code; no current entrypoint returns it. |
| 9 | `InvalidInput` | An input is invalid, including an unchanged ownership transfer. |
| 10 | `Overflow` | Reserved error code; no current entrypoint returns it. |
| 11 | `AllowlistExpired` | The registry still names an allowlist whose storage entry expired. |

## Local verification

Run the allowlist lifecycle suite from the workspace root:

```sh
cargo test -p allowlist --test allowlist_lifecycle
```

The duplicate-mutation failure path is also covered by:

```sh
cargo test -p allowlist --test mutation_safety
```
