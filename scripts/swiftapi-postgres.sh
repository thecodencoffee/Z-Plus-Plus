#!/usr/bin/env bash
# Linux, unprivileged account, PostgreSQL binaries on PATH. Private Unix socket only.
set -euo pipefail
export ZPP_LLC="${ZPP_LLC:-$(rustc --print sysroot)/lib/rustlib/x86_64-unknown-linux-gnu/bin/llc}"
dir=$(mktemp -d)
cleanup() {
    if [[ -f "$dir/db/postmaster.pid" ]]; then pg_ctl -D "$dir/db" -m fast -w stop; fi
    rm -rf -- "$dir"
}
trap cleanup EXIT
initdb --version
initdb -D "$dir/db" -A trust --locale=C --encoding=UTF8 >/dev/null
pg_ctl -D "$dir/db" -o "-k $dir -h ''" -l "$dir/server.log" -w start
export ZPP_SWIFT_POSTGRES="host=$dir dbname=postgres"
cargo build --workspace --locked --features zpp-runtime/postgres
ZPP_TEST_POSTGRES=1 cargo test --locked --test swiftapi_native persistent_products -- --ignored
psql -h "$dir" -d postgres -Atc "select name from swift_models where name='products'" | grep -x products
echo 'PASS real PostgreSQL product CRUD and persistence across process restart'
