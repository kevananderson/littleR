# Task runner for littleR. Run `just` to list the available commands.

set windows-shell := ["powershell.exe", "-NoLogo", "-NoProfile", "-Command"]

# List the available commands
default:
    @just --list

# Run all the test cases in the workspace
test: rust-test lint-req

# Run all Rust tests in the workspace
[working-directory: 'rust']
rust-test:
    cargo test

# Format the Rust code, and the Markdown files with prettier if it is found
fmt:
    cargo fmt --manifest-path rust/Cargo.toml
    powershell.exe -NoProfile -ExecutionPolicy Bypass -File tools/prettier.ps1 --write "**/*.md"

# Start the user interface server and open it in the browser
[working-directory: 'rust']
gui:
    cargo run -p server --bin server-only

# Check the project's requirements: pass or fail
[working-directory: 'rust']
check:
    cargo run -q -p data-files --bin check-only

# Lint rust and the project requirements
lint: lint-rust lint-req

# Run clippy on the Rust code
lint-rust:
    cargo clippy --manifest-path rust/Cargo.toml --all-targets -- -D warnings

# Show every problem in the project's requirements
[working-directory: 'rust']
lint-req:
    cargo run -q -p data-files --bin lint-only

# Write the default files missing from the project's requirements folder
[working-directory: 'rust']
init:
    cargo run -q -p data-files --bin init-only

# Start the server on sandbox/scratchpad as the requirements folder
[working-directory: 'rust']
gui-sandbox:
    cargo run -p server --bin server-only -- ../sandbox

# Check the requirements in sandbox/scratchpad: pass or fail
[working-directory: 'rust']
check-sandbox:
    cargo run -q -p data-files --bin check-only -- ../sandbox

# Create the sandbox folder with sample requirements, if it does not exist
[working-directory: 'rust']
init-sandbox:
    cargo run -q -p data-files --bin init-only -- --sample ../sandbox

# Show every problem in the requirements in sandbox/scratchpad
[working-directory: 'rust']
lint-sandbox:
    cargo run -q -p data-files --bin lint-only -- ../sandbox
