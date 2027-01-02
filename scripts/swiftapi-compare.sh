#!/usr/bin/env bash
# Optional local baseline comparison. Requires uv, rustc and LLVM tools.
set -euo pipefail
export HYDROGEN_LLC="${HYDROGEN_LLC:-$(rustc --print sysroot)/lib/rustlib/x86_64-unknown-linux-gnu/bin/llc}"
dir=$(mktemp -d)
child=
cleanup() {
    if [[ -n "$child" ]]; then kill "$child" 2>/dev/null || true; wait "$child" || true; fi
    rm -rf -- "$dir"
}
trap cleanup EXIT
cargo build --release --workspace --locked --features hydrogen-runtime/sqlite
cargo build --release --locked -p hydrogen-runtime --features sqlite --example axum-baseline
target/release/hydrogen build examples/swiftapi/catalog.z -o "$dir/catalog"
rustc --edition=2024 -O benchmarks/swiftapi/measure.rs -o "$dir/measure"
uv venv "$dir/venv"
uv pip install --python "$dir/venv/bin/python" fastapi==0.115.14 uvicorn==0.34.3
rustc --version
"$dir/venv/bin/python" --version
echo 'GET /items/42, fresh TCP, 100 warmup requests then 2 seconds per concurrency level'
measure() {
    echo "$1"
    shift
    : >"$dir/banner"
    "$@" 2>"$dir/banner" &
    child=$!
    for _ in {1..150}; do
        if grep -q 'http://127.0.0.1:' "$dir/banner"; then break; fi
        sleep .05
    done
    addr=$(sed -n 's|.*http://\(127.0.0.1:[0-9]*\).*|\1|p' "$dir/banner" | head -1)
    if [[ -z "$addr" ]]; then cat "$dir/banner"; exit 1; fi
    "$dir/measure" "$addr"
    kill "$child"
    wait "$child" || true
    child=
}
export HYDROGEN_SWIFT_PORT=0
unset HYDROGEN_SWIFT_LOG HYDROGEN_SWIFT_GZIP HYDROGEN_SWIFT_ORIGIN
measure SwiftAPI "$dir/catalog"
measure Axum target/release/examples/axum-baseline
measure FastAPI "$dir/venv/bin/python" benchmarks/swiftapi/baseline.py
