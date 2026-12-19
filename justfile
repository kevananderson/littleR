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

# Check the project's requirements: pass or fail
[working-directory: 'rust']
check-only:
    cargo run -q -p data-files --bin check_only

# Show every problem in the project's requirements
[working-directory: 'rust']
lint-only:
    cargo run -q -p data-files --bin lint_only

# Start the server on sandbox/scratchpad as the requirements folder
[working-directory: 'rust']
server-scratch:
    cargo run -p server --bin server-only -- ../sandbox/scratchpad

# Check the requirements in sandbox/scratchpad: pass or fail
[working-directory: 'rust']
check-scratch:
    cargo run -q -p data-files --bin check_only -- ../sandbox/scratchpad

# Show every problem in the requirements in sandbox/scratchpad
[working-directory: 'rust']
lint-scratch:
    cargo run -q -p data-files --bin lint_only -- ../sandbox/scratchpad
