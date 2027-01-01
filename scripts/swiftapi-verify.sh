#!/usr/bin/env bash
# Run at the repository root on Linux x86-64 with llvm-tools-preview installed.
set -euo pipefail
if [[ -z "${CHROMIUM:-}" ]] && command -v chromium >/dev/null; then export CHROMIUM="$(command -v chromium)"; fi
export ZPP_LLC="${ZPP_LLC:-$(rustc --print sysroot)/lib/rustlib/x86_64-unknown-linux-gnu/bin/llc}"
cargo fmt --check
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --workspace --all-features
cargo build --workspace --locked --features zpp-runtime/sqlite
cargo test --locked --workspace --features zpp-runtime/sqlite -- --ignored
bash scripts/swiftapi-cli.sh
node scripts/swiftapi-client.cjs
dir=$(mktemp -d)
trap 'rm -rf -- "$dir"' EXIT
target/debug/zpp-driver docs examples/swiftapi/contracts.z >"$dir/openapi.json"
uvx --from openapi-spec-validator==0.7.2 openapi-spec-validator "$dir/openapi.json"
target/debug/zpp-driver build examples/swiftapi/dashboard.z -o "$dir/dashboard"
target/debug/zpp-driver build examples/swiftapi/tasks.z -o "$dir/tasks"
script="$PWD/scripts/swiftui-browser.cjs"
node "$script" "$dir/dashboard"
echo 'PASS dashboard desktop and mobile interactions'
(cd "$dir" && node "$script" "$dir/tasks" tasks)
echo 'PASS two-browser task synchronization and persistence'
target/debug/zpp-driver build examples/swiftapi/contact.z -o "$dir/contact"
node "$script" "$dir/contact" contact
echo 'PASS responsive contact form, server rejection and successful retry'
target/debug/zpp-driver build examples/swiftapi/roster.z -o "$dir/roster"
node "$script" "$dir/roster" roster
echo 'PASS repeated records, indexed errors and conditional fields'
target/debug/zpp-driver build examples/swiftapi/shared.z -o "$dir/shared"
(cd "$dir" && node "$script" "$dir/shared" shared)
echo 'PASS shared signals, revision conflicts and reconnect'
export ZPP_SWIFT_ASSETS="$PWD/examples/swiftapi/assets"
target/debug/zpp-driver export-site examples/swiftapi/site.z examples/swiftapi/paths.json "$dir/site"
cmp "$ZPP_SWIFT_ASSETS/theme.css" "$dir/site/theme.css"
grep -q 'About Z++' "$dir/site/about/index.html"
grep -q 'Native websites' "$dir/site/index.html"
if target/debug/zpp-driver export-site examples/swiftapi/site.z examples/swiftapi/paths.json "$dir/site"; then exit 1; fi
echo 'PASS multi-page export, stylesheet copy and overwrite protection'
target/debug/zpp-driver build examples/swiftapi/nested.z -o "$dir/nested"
node "$script" "$dir/nested" nested
echo 'PASS nested forms and structured events'
target/debug/zpp-driver build examples/swiftapi/estimate.z -o "$dir/estimate"
node "$script" "$dir/estimate" estimate
echo 'PASS derived state, scope isolation, keyboard and click events, validation recovery'
target/debug/zpp-driver bundle examples/swiftapi/site.z "$dir/bundle" "$ZPP_SWIFT_ASSETS"
mv "$dir/bundle" "$dir/relocated"
(
    unset ZPP_SWIFT_ASSETS LD_LIBRARY_PATH
    cd "$dir"
    ldd "$dir/relocated/app" | grep -F "$dir/relocated/libzpp_runtime.so"
    ZPP_SWIFT_PORT=0 ZPP_SWIFT_CONTROL="$dir" ./relocated/app &
    child=$!
    trap 'touch stop; wait "$child" || true' EXIT
    for _ in {1..100}; do if [[ -s ready ]]; then break; fi; sleep .05; done
    curl -fsS "http://127.0.0.1:$(cat ready)/theme.css" | cmp - relocated/assets/theme.css
    touch stop
    wait "$child"
    trap - EXIT
)
echo 'PASS relocated application uses bundled runtime and external assets'
