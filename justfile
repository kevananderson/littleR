# Task runner for littleR. Run `just` to list the available commands.

set windows-shell := ["powershell.exe", "-NoLogo", "-NoProfile", "-Command"]

# List the available commands
default:
    @just --list

# Run all the test cases in the workspace
run-tests: rust-tests


# Run all Rust tests in the workspace
[working-directory: 'rust']
rust-tests:
    cargo test

# Start the user interface server and open it in the browser
[working-directory: 'rust']
server-only:
    cargo run -p server --bin server-only
