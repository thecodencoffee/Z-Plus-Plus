#!/usr/bin/env bash
# Run at the repository root on Linux x86-64 with llvm-tools-preview installed.
set -euo pipefail
export ZPP_LLC="${ZPP_LLC:-$(rustc --print sysroot)/lib/rustlib/x86_64-unknown-linux-gnu/bin/llc}"
cargo fmt --check
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --workspace --all-features
cargo build --workspace --locked --features zpp-runtime/sqlite
cargo test --locked --test swiftapi_native -- --ignored
bash scripts/swiftapi-cli.sh
dir=$(mktemp -d)
target/debug/zpp-driver docs examples/swiftapi/contracts.z >"$dir/openapi.json"
uvx --from openapi-spec-validator==0.7.2 openapi-spec-validator "$dir/openapi.json"
target/debug/zpp-driver build examples/swiftapi/dashboard.z -o "$dir/dashboard"
target/debug/zpp-driver build examples/swiftapi/tasks.z -o "$dir/tasks"
script="$PWD/scripts/swiftui-browser.cjs"
node "$script" "$dir/dashboard"
echo 'PASS dashboard desktop and mobile interactions'
(cd "$dir" && node "$script" "$dir/tasks" tasks)
echo 'PASS two-browser task synchronization and persistence'
