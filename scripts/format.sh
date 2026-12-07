#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/.."
test -f Cargo.toml && test -f rust-format.yml && test -d crates

cargo_home="${CARGO_HOME:-$HOME/.cargo}"
export PATH="$cargo_home/bin:$PATH"

if ! command -v rustup >/dev/null 2>&1; then
    installer="$(mktemp)"
    trap 'rm -f "$installer"' EXIT
    curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs -o "$installer"
    sh "$installer" -y
fi

if ! rustup toolchain list | grep -Eq '^nightly(-| |$)'; then
    rustup toolchain install nightly --profile minimal
fi

rustup component add rustfmt --toolchain nightly

if ! command -v ast-grep >/dev/null 2>&1; then
    cargo +nightly install ast-grep --locked --root "$cargo_home"
fi

cargo +nightly fmt
ast-grep scan --rule rust-format.yml --interactive crates/