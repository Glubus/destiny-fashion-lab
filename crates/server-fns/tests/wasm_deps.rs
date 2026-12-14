//! The browser bundle must not link what only the server needs. The server
//! functions name `Backend` and the bodies are compiled only for the server,
//! so nothing of the database, loco or axum may be in the wasm dependency
//! tree of the app: this is the check that a new `use` did not break that.

use std::process::Command;

/// Crates that only the server uses.
const SERVER_ONLY: [&str; 8] = [
    "sea-orm",
    "sqlx",
    "loco-rs",
    "axum",
    "leptos_axum",
    "tower-http",
    "hyper",
    "tokio",
];

#[test]
fn the_wasm_bundle_links_no_server_crate() {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned());
    let output = Command::new(cargo)
        .args([
            "tree",
            "--offline",
            "-p",
            "frontend",
            "--target",
            "wasm32-unknown-unknown",
            "-e",
            "normal",
            "--prefix",
            "none",
        ])
        .output()
        .expect("cargo runs");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let tree = String::from_utf8(output.stdout).expect("UTF-8");
    let found: Vec<&str> = tree
        .lines()
        .filter_map(|line| line.split_whitespace().next())
        .filter(|name| SERVER_ONLY.contains(name) || name.starts_with("sqlx-"))
        .collect();
    assert!(found.is_empty(), "in the wasm build: {found:?}");
}
