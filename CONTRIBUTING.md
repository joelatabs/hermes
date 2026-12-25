# Contributing to Hermes

Thank you for contributing! This document covers the development workflow,
testing requirements, and operational scripts you need to know about.

## Prerequisites

- [Rust](https://rustup.rs/) (stable toolchain, `wasm32v1-none` target)
- [Stellar CLI](https://developers.stellar.org/docs/tools/developer-tools/cli/install-stellar-cli)
- `sha256sum` (standard on Linux; `brew install coreutils` on macOS)

## Adding a new contract

Use this checklist for a new deployable contract:

1. **Create the crate.** Add `contracts/<name>/Cargo.toml` and the contract
   implementation and tests. Use the directory name as the lowercase kebab-case
   Cargo package name.
2. **Register workspace membership.** The root `Cargo.toml` member glob
   (`contracts/*`) includes a normal contract crate. Confirm it appears in
   `cargo metadata --no-deps --format-version 1`. Nested packages such as
   `contracts/<name>/fuzz` are not covered by the glob; add each to
   `[workspace].members` explicitly.
3. **Register errors and docs.** Add new public error codes and descriptions to
   the canonical registry in `crates/hermes-errors/src/lib.rs`. Keep codes
   unique and stable, then update the contract's error documentation and
   stability tests. Follow the existing contract build/code-generation pattern.
4. **Add focused tests.** Cover successful state changes, authorization,
   invalid input, boundaries, and failure behavior. Ensure the tests are
   discovered by `cargo test --workspace`.
5. **Add a benchmark baseline when applicable.** Put Criterion benchmarks and
   per-contract thresholds under `contracts/<name>/benches/`, add the contract's
   measurements to `benchmarks/baseline.json`, and register or extend its job in
   `.github/workflows/benchmarks.yml`. Do not claim a baseline until it is
   measured from the new contract.
6. **Add a runnable fuzz target when applicable.** Create a nested
   `contracts/<name>/fuzz` package and at least one target that exercises a
   meaningful input/state path. Add the fuzz package to the root workspace and
   its target to the fuzz manifest; a placeholder without a `fuzz_target!`
   entry point does not provide coverage.
7. **Verify CI coverage.** Confirm the root CI workflow builds, lints, and tests
   the new crate. Update `.github/workflows/ci.yml` or
   `.github/workflows/benchmarks.yml` if the new tests, fuzzing, or benchmarks
   need explicit job registration.
8. **Build and format.** Run the checks below, plus any contract-specific test,
   benchmark, or fuzz commands added for this crate.

Create a crate directly under `contracts/`, with its Cargo package name matching
the directory name (use lowercase kebab-case). The workspace's `contracts/*`
member glob automatically registers normal contract crates. Nested packages,
including fuzz targets, must be added explicitly to the workspace in
`Cargo.toml`.

A contract crate should expose both a Rust library and a deployable WASM
library. For example, `contracts/my-contract/Cargo.toml` can start with:

```toml
[package]
name = "my-contract"
version = "0.0.0"
edition = "2021"
publish = false

[lib]
crate-type = ["lib", "cdylib"]
doctest = false

[dependencies]
soroban-sdk = { workspace = true }

[dev-dependencies]
soroban-sdk = { workspace = true, features = ["testutils"] }
```

Add the implementation under `src/` and focused integration tests under
`tests/`. Cargo discovers standard `tests/*.rs` files automatically; follow
nearby contracts' existing test organization (commonly lifecycle,
authorization-boundary, and error-stability tests). Keep public entrypoint
names and storage keys/types compatible with existing clients unless the
change includes an explicit migration.

For each state-changing entrypoint, test a successful call and its resulting
storage state. Test invalid inputs, missing/incorrect authorization, relevant
numeric and collection boundaries, and failure paths; assert the contract's
existing typed error rather than accepting a fallback success result. Check
that a successful operation commits its state once and emits the documented
event exactly when applicable. Use checked arithmetic and explicit limits for
growing collections so boundary inputs cannot overflow, underflow, or grow
state without bound.

### Verify the crate

The Cargo package name is the contract name used by project scripts. Verify
Cargo discovers the new package, run its tests and formatting check, then build
the WASM artifact:

```bash
cargo metadata --no-deps --format-version 1
cargo test -p my-contract
cargo fmt --all -- --check
cargo build -p my-contract --release --target wasm32-unknown-unknown
```

In the `cargo metadata` output, confirm that the package appears with the
expected name. The build artifact is
`target/wasm32-unknown-unknown/release/my_contract.wasm` (Cargo replaces
hyphens in the package name with underscores for the artifact filename).

The deployment and contract-sync scripts accept the Cargo package name through
`CONTRACT`. Register any contract-specific benchmark, fuzz target, or workflow
in the corresponding manifest and `.github/workflows/` file as described in
the checklist.

## Running Tests

```bash
cargo test --workspace
```

Run a single contract's integration tests with:

```bash
cargo test -p my-contract
```

For a specific integration-test target, use
`cargo test -p my-contract --test auth_boundary -- --nocapture` (replace
`auth_boundary` with the test target's filename without `.rs`).

## Verifying Contract Sync

`scripts/verify_contract_sync.sh` checks that a locally-built WASM artifact
matches the bytecode currently deployed on staging and production. Run it after
any deployment, or before merging a release branch, to detect contract drift.

```bash
CONTRACT=markets \
STAGING_CONTRACT_ID=<staging-contract-id> \
PRODUCTION_CONTRACT_ID=<production-contract-id> \
./scripts/verify_contract_sync.sh
```

Pass `--help` for the full list of options:

```bash
./scripts/verify_contract_sync.sh --help
```

The script requires `cargo`, `stellar`, and `sha256sum` to be available on
your `PATH`. It builds the contract in release mode, fetches the deployed
bytecode via the Stellar CLI, and compares SHA-256 hashes. A non-zero exit
code means the deployed contract does not match the local build.

## Pull Request Guidelines

- Keep PRs focused on a single concern.
- All CI checks (tests + snapshot goldens) must pass before merge.
- Do not push directly to `main`; open a pull request instead.
- **For contract or core code changes, update CHANGELOG.md** in the `[Unreleased]` section describing your changes
- For contract changes, run `verify_contract_sync.sh` post-deploy and attach
  the output to your PR description.

## Updating the Changelog

If your PR modifies code in `contracts/` or `crates/`, you must update `CHANGELOG.md`:

1. Open `CHANGELOG.md` and locate the `[Unreleased]` section
2. Add your changes under the appropriate subsection:
   - **Added**: New features or contracts
   - **Changed**: Changes to existing functionality
   - **Deprecated**: Features being phased out
   - **Removed**: Removed features
   - **Fixed**: Bug fixes
   - **Security**: Security-related changes
3. Be descriptive and indicate which contract(s) are affected

Example:
```markdown
### Fixed
- **markets**: Corrected fee calculation in `place_bet` (#1234)
- **disputes**: Fixed race condition in dispute resolution

### Added
- **validators**: New validator eligibility check in initialization
```

See [Keep a Changelog](https://keepachangelog.com/) for detailed guidelines on formatting.
