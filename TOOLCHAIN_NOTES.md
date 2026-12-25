# Rust Toolchain Configuration Notes

## Overview

This document describes the Rust toolchain configuration for Hermes and how it ensures deterministic, reproducible CI builds.

## Configuration: rust-toolchain.toml

The `rust-toolchain.toml` file at the workspace root pins both the Rust toolchain and WASM compilation targets to specific versions, ensuring:

1. **Deterministic CI**: Every CI run uses the exact same compiler version and components
2. **Reproducible Builds**: Failures are consistent and debugging is straightforward
3. **WASM Target Availability**: The `wasm32-unknown-unknown` target is explicitly available for Soroban smart contract compilation

### Current Configuration

```toml
[toolchain]
channel = "nightly-2024-12-17"
profile = "minimal"
components = ["rustfmt", "clippy"]
targets = ["wasm32-unknown-unknown"]
```

**Key details:**
- **channel**: Pinned to `nightly-2024-12-17` (a specific date snapshot, not generic "nightly")
- **profile**: Set to `minimal` for efficient CI setup and disk usage
- **components**: Includes `rustfmt` for formatting checks and `clippy` for linting
- **targets**: Explicitly includes `wasm32-unknown-unknown` for Soroban smart contracts

### Why Each Setting Matters

#### 1. Date-Pinned Channel
Using a specific date snapshot (`nightly-2024-12-17`) instead of the generic `nightly` channel prevents:
- **Unexpected compiler behavior changes** when the nightly toolchain updates daily
- **Inconsistent CI runs** where the same code passes or fails on different days
- **Difficult-to-debug failures** that cannot be reproduced locally without the exact same date

**Alternative channels:**
- `stable`: Recommended for production, updates ~6 weeks
- `beta`: Testing ground between nightly and stable
- `nightly`: NOT RECOMMENDED for CI (changes daily)
- Version-pinned (e.g., `1.75.0`): Not applicable for nightly work

#### 2. Minimal Profile
The `minimal` profile:
- Downloads only the essential Rust components
- Reduces CI setup time and storage footprint
- Still provides full functionality via `components` list

#### 3. Required Components
- **rustfmt**: Ensures code formatting compliance via `cargo fmt --check` in CI
- **clippy**: Provides linting and best-practice checks via `cargo clippy`

#### 4. WASM Target
The `wasm32-unknown-unknown` target is essential for building Soroban smart contracts used in this project. Without it explicitly listed, the target would need to be installed separately, adding latency to CI.

## Updating the Toolchain

When updating to a newer Rust snapshot:

1. **Choose a new date**: Check [forge.rust-lang.org](https://forge.rust-lang.org/infra/backups.html) for available snapshots
2. **Update the channel** in `rust-toolchain.toml`
3. **Local testing** (before committing):
   ```bash
   rustup update
   cargo test --workspace
   cargo build --lib --target wasm32-unknown-unknown
   ```
4. **Verify CI passes** on a branch before merging to main

### Why Test Both Targets?

Native builds (`cargo build --lib`) verify that the standard library and project dependencies work. WASM target builds (`cargo build --lib --target wasm32-unknown-unknown`) specifically verify that Soroban contracts can compile correctly with the new toolchain.

## CI Verification

The GitHub Actions CI workflow (`.github/workflows/ci.yml`) includes a verification step that:

1. Installs the Rust toolchain specified in `rust-toolchain.toml`
2. Checks that the active toolchain matches the configured channel
3. Runs all tests and linters
4. Audits dependencies for known vulnerabilities

If the toolchain verification fails, the error message will clearly surface the mismatch.

## Tests

The `crates/hermes-errors/tests/validate_rust_toolchain.rs` file contains integration tests that verify:

- ✓ The file exists and is valid TOML
- ✓ The channel is pinned (not generic "nightly")
- ✓ The `wasm32-unknown-unknown` target is configured
- ✓ Required components (rustfmt, clippy) are present
- ✓ The profile is set to `minimal`
- ✓ Documentation exists for updating the toolchain
- ✓ No unbounded collection growth or overflow
- ✓ Boundary cases are handled correctly

Run these tests with:
```bash
cargo test validate_rust_toolchain
```

## Troubleshooting

### "Rust toolchain mismatch" error in CI

This error means the installed toolchain doesn't match the configured channel. Possible causes:

1. **Configuration file not found**: Ensure `rust-toolchain.toml` is at the workspace root
2. **Stale rustup cache**: Try `rustup update`
3. **Network issue in CI**: The `actions-rust-lang/setup-rust-toolchain@v1` action failed to install the requested snapshot

### "wasm32-unknown-unknown" target unavailable locally

After updating `rust-toolchain.toml`, run:
```bash
rustup update
rustup target add wasm32-unknown-unknown
```

Then verify:
```bash
rustup target list | grep wasm32
cargo build --lib --target wasm32-unknown-unknown
```

## References

- [Rust by Example: Toolchains](https://rust-lang.github.io/rustup/overrides.html)
- [Forge: Rust Nightly Snapshots](https://forge.rust-lang.org/infra/backups.html)
- [Soroban: Building Smart Contracts](https://soroban.stellar.org/docs/learn/storing-data)
