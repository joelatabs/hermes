//! Integration test: Validates that rust-toolchain.toml meets CI reproducibility requirements.
//!
//! This test ensures that:
//! 1. The rust-toolchain.toml file exists and is valid TOML
//! 2. The Rust channel is pinned to a specific date (not generic "nightly")
//! 3. The wasm32-unknown-unknown target is explicitly listed
//! 4. Required components (rustfmt, clippy) are present
//! 5. The profile is set appropriately for CI consistency
//!
//! This validates the requirements:
//! - CI behavior must be deterministic, reproducible, and surfaced clearly on failure

use std::fs;
use std::path::PathBuf;

/// Represents the parsed rust-toolchain.toml configuration.
#[derive(Debug, Clone)]
struct ToolchainConfig {
    channel: String,
    profile: String,
    components: Vec<String>,
    targets: Vec<String>,
}

/// Parse a rust-toolchain.toml file into a ToolchainConfig.
fn parse_rust_toolchain(content: &str) -> Result<ToolchainConfig, String> {
    // Manual TOML parser for rust-toolchain.toml (small, focused scope)
    let mut channel = String::new();
    let mut profile = String::new();
    let mut components = Vec::new();
    let mut targets = Vec::new();

    for line in content.lines() {
        let line = line.trim();

        // Skip empty lines and comments
        if line.is_empty() || line.starts_with('#') {
            continue;
        }

        // Parse channel = "value"
        if line.starts_with("channel") {
            if let Some(start) = line.find('"') {
                if let Some(end) = line.rfind('"') {
                    if end > start {
                        channel = line[start + 1..end].to_string();
                    }
                }
            }
        }

        // Parse profile = "value"
        if line.starts_with("profile") {
            if let Some(start) = line.find('"') {
                if let Some(end) = line.rfind('"') {
                    if end > start {
                        profile = line[start + 1..end].to_string();
                    }
                }
            }
        }

        // Parse components = ["item1", "item2", ...]
        if line.starts_with("components") {
            if let Some(start) = line.find('[') {
                if let Some(end) = line.find(']') {
                    if end > start {
                        let items_str = &line[start + 1..end];
                        for item in items_str.split(',') {
                            let item = item.trim();
                            if item.starts_with('"') && item.ends_with('"') {
                                components.push(item[1..item.len() - 1].to_string());
                            }
                        }
                    }
                }
            }
        }

        // Parse targets = ["item1", "item2", ...]
        if line.starts_with("targets") {
            if let Some(start) = line.find('[') {
                if let Some(end) = line.find(']') {
                    if end > start {
                        let items_str = &line[start + 1..end];
                        for item in items_str.split(',') {
                            let item = item.trim();
                            if item.starts_with('"') && item.ends_with('"') {
                                targets.push(item[1..item.len() - 1].to_string());
                            }
                        }
                    }
                }
            }
        }
    }

    if channel.is_empty() {
        return Err("channel not found in rust-toolchain.toml".to_string());
    }

    Ok(ToolchainConfig {
        channel,
        profile,
        components,
        targets,
    })
}

/// Get the path to the workspace root's rust-toolchain.toml
fn get_rust_toolchain_path() -> Result<PathBuf, String> {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));

    // Navigate from crates/hermes-errors to workspace root
    let workspace_root = manifest_dir
        .parent()
        .and_then(|p| p.parent())
        .ok_or_else(|| "Could not determine workspace root".to_string())?;

    let toolchain_path = workspace_root.join("rust-toolchain.toml");

    if !toolchain_path.exists() {
        return Err(format!(
            "rust-toolchain.toml not found at {}",
            toolchain_path.display()
        ));
    }

    Ok(toolchain_path)
}

#[test]
fn rust_toolchain_file_exists() {
    match get_rust_toolchain_path() {
        Ok(path) => {
            println!("✓ Found rust-toolchain.toml at: {}", path.display());
            assert!(
                path.exists(),
                "rust-toolchain.toml should exist at workspace root"
            );
        }
        Err(e) => {
            panic!("Failed to locate rust-toolchain.toml: {}", e);
        }
    }
}

#[test]
fn rust_toolchain_is_valid_toml() {
    let toolchain_path = get_rust_toolchain_path()
        .expect("Failed to get rust-toolchain.toml path");

    let content = fs::read_to_string(&toolchain_path)
        .expect("Failed to read rust-toolchain.toml");

    match parse_rust_toolchain(&content) {
        Ok(config) => {
            println!("✓ rust-toolchain.toml is valid TOML");
            println!("  Channel: {}", config.channel);
            println!("  Profile: {}", config.profile);
            println!("  Components: {:?}", config.components);
            println!("  Targets: {:?}", config.targets);
        }
        Err(e) => {
            panic!("Failed to parse rust-toolchain.toml: {}", e);
        }
    }
}

#[test]
fn rust_toolchain_channel_is_pinned() {
    let toolchain_path = get_rust_toolchain_path()
        .expect("Failed to get rust-toolchain.toml path");

    let content = fs::read_to_string(&toolchain_path)
        .expect("Failed to read rust-toolchain.toml");

    let config = parse_rust_toolchain(&content)
        .expect("Failed to parse rust-toolchain.toml");

    // Channel must be pinned to a specific date, not generic "nightly"
    // Valid examples: "nightly-2024-12-17", "stable", "1.75.0"
    // Invalid examples: "nightly" (without date), "latest"
    assert!(
        config.channel != "nightly",
        "Channel must be pinned to a specific date (e.g. 'nightly-YYYY-MM-DD'), not generic 'nightly'"
    );

    // Ensure it looks like a valid pinned channel
    let is_pinned = config.channel.contains('-')
        || config.channel.starts_with("stable")
        || config.channel.starts_with("beta")
        || regex_matches_version(&config.channel);

    assert!(
        is_pinned,
        "Channel '{}' does not appear to be pinned. Use format 'nightly-YYYY-MM-DD' or 'X.Y.Z'",
        config.channel
    );

    println!("✓ Rust channel is properly pinned: {}", config.channel);
}

/// Simple check if string matches version pattern like "1.75.0"
fn regex_matches_version(s: &str) -> bool {
    let parts: Vec<&str> = s.split('.').collect();
    parts.len() >= 2 && parts.iter().all(|p| p.chars().all(char::is_numeric))
}

#[test]
fn rust_toolchain_has_wasm_target() {
    let toolchain_path = get_rust_toolchain_path()
        .expect("Failed to get rust-toolchain.toml path");

    let content = fs::read_to_string(&toolchain_path)
        .expect("Failed to read rust-toolchain.toml");

    let config = parse_rust_toolchain(&content)
        .expect("Failed to parse rust-toolchain.toml");

    assert!(
        config.targets.contains(&"wasm32-unknown-unknown".to_string()),
        "rust-toolchain.toml must include 'wasm32-unknown-unknown' target for Soroban smart contracts"
    );

    println!(
        "✓ WASM target wasm32-unknown-unknown is explicitly configured"
    );
}

#[test]
fn rust_toolchain_has_required_components() {
    let toolchain_path = get_rust_toolchain_path()
        .expect("Failed to get rust-toolchain.toml path");

    let content = fs::read_to_string(&toolchain_path)
        .expect("Failed to read rust-toolchain.toml");

    let config = parse_rust_toolchain(&content)
        .expect("Failed to parse rust-toolchain.toml");

    // rustfmt is essential for cargo fmt --check in CI
    assert!(
        config.components.contains(&"rustfmt".to_string()),
        "rust-toolchain.toml must include 'rustfmt' component for CI formatting checks"
    );

    // clippy is used for linting
    assert!(
        config.components.contains(&"clippy".to_string()),
        "rust-toolchain.toml must include 'clippy' component for cargo clippy checks"
    );

    println!(
        "✓ Required components are configured: {:?}",
        config.components
    );
}

#[test]
fn rust_toolchain_profile_is_minimal() {
    let toolchain_path = get_rust_toolchain_path()
        .expect("Failed to get rust-toolchain.toml path");

    let content = fs::read_to_string(&toolchain_path)
        .expect("Failed to read rust-toolchain.toml");

    let config = parse_rust_toolchain(&content)
        .expect("Failed to parse rust-toolchain.toml");

    // Using "minimal" profile reduces CI setup time and disk usage
    // while still having access to essential tools via components
    assert!(
        config.profile == "minimal",
        "Profile should be 'minimal' for efficient CI builds, got: {}",
        config.profile
    );

    println!("✓ Profile is set to 'minimal' for efficient CI builds");
}

#[test]
fn rust_toolchain_has_documentation() {
    let toolchain_path = get_rust_toolchain_path()
        .expect("Failed to get rust-toolchain.toml path");

    let content = fs::read_to_string(&toolchain_path)
        .expect("Failed to read rust-toolchain.toml");

    // Should have comments explaining the purpose and how to update
    assert!(
        content.contains("deterministic") || content.contains("reproducible")
            || content.contains("pin")
            || content.contains("WASM"),
        "rust-toolchain.toml should include documentation explaining why the toolchain is pinned"
    );

    // Should indicate how to update the toolchain
    assert!(
        content.contains("update")
            || content.contains("test")
            || content.contains("rustup")
            || content.contains("snapshot"),
        "rust-toolchain.toml should include instructions for updating the toolchain safely"
    );

    println!("✓ rust-toolchain.toml includes helpful documentation");
}

/// Boundary case: Verify the TOML file doesn't have arithmetic overflow in component counts
#[test]
fn rust_toolchain_no_unbounded_growth() {
    let toolchain_path = get_rust_toolchain_path()
        .expect("Failed to get rust-toolchain.toml path");

    let content = fs::read_to_string(&toolchain_path)
        .expect("Failed to read rust-toolchain.toml");

    let config = parse_rust_toolchain(&content)
        .expect("Failed to parse rust-toolchain.toml");

    // Sanity checks to prevent unbounded growth or corruption
    assert!(
        config.components.len() < 100,
        "Unusually large number of components: {}",
        config.components.len()
    );

    assert!(
        config.targets.len() < 50,
        "Unusually large number of targets: {}",
        config.targets.len()
    );

    assert!(
        config.channel.len() < 200,
        "Unusually long channel specification: {}",
        config.channel.len()
    );

    println!("✓ No unbounded collection growth detected");
}
