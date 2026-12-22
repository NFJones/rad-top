set positional-arguments

default: build-release

build:
    cargo build --locked --workspace --all-targets --all-features

build-release:
    cargo build --locked --workspace --all-targets --all-features --release

install:
    if [ -n "${CARGO_INSTALL_ROOT:-}" ] || [ -w "${CARGO_HOME:-$HOME/.cargo}" ]; then cargo install --path . --locked; else root="$(pwd)/target/rad-top-install"; echo "Installing under $root/bin"; CARGO_INSTALL_ROOT="$root" cargo install --path . --locked; fi

run *args:
    cargo run --locked --release -- "$@"

demo:
    cargo run --locked --release -- --demo

check:
    cargo check --locked --workspace --all-targets --all-features

fmt:
    cargo fmt --all

fmt-check:
    cargo fmt --all -- --check

clippy:
    cargo clippy --locked --workspace --all-targets --all-features -- -D warnings

test:
    timeout 300s cargo test --locked --workspace --all-targets --all-features --quiet

test-terminal: build
    timeout 120s python3 -B tests/terminal.py

ci: fmt-check check clippy test test-terminal

clean:
    cargo clean

help:
    just --list
