#!/usr/bin/env bash
# Linux, unprivileged account, PostgreSQL binaries on PATH. Private Unix socket only.
set -euo pipefail
export HYDRO_LLC="${HYDRO_LLC:-$(rustc --print sysroot)/lib/rustlib/x86_64-unknown-linux-gnu/bin/llc}"
dir=$(mktemp -d)
cleanup() {
    if [[ -f "$dir/db/postmaster.pid" ]]; then pg_ctl -D "$dir/db" -m fast -w stop; fi
    rm -rf -- "$dir"
}
trap cleanup EXIT
initdb --version
initdb -D "$dir/db" -A trust --locale=C --encoding=UTF8 >/dev/null
pg_ctl -D "$dir/db" -o "-k $dir -h ''" -l "$dir/server.log" -w start
export HYDRO_SWIFT_POSTGRES="host=$dir dbname=postgres"
cargo build --workspace --locked --features hydro-runtime/postgres
for test in persistent_products relational_storage named_table_migration_is_transactional_and_idempotent; do
    HYDRO_TEST_POSTGRES=1 cargo test --locked --test swiftapi_native "$test" -- --ignored
done
psql -h "$dir" -d postgres -Atc "select version from swift_relation_history where name in (select name from swift_relation_history where version=2) order by version" | diff - <(printf '1\n2\n')
psql -h "$dir" -d postgres -Atc "select name from swift_models where name='products'" | grep -x products
echo 'PASS real PostgreSQL product CRUD and persistence across process restart'
sed 's/tasks.db/postgres:tasks/' examples/swiftapi/table_migration.hydro > "$dir/migration.hydro"
sed '/^Let updated/,$d' "$dir/migration.hydro" > "$dir/baseline.hydro"
cat >> "$dir/baseline.hydro" <<'HYDRO'
Let store be call openStore from web with "postgres:tasks", old.
Call insert from web with store, (new OldTask with "First").
HYDRO
target/debug/hydro build "$dir/baseline.hydro" -o "$dir/baseline"
target/debug/hydro build "$dir/migration.hydro" -o "$dir/migration"
"$dir/baseline"
"$dir/migration" > "$dir/first" &
first=$!
"$dir/migration" > "$dir/second"
wait "$first"
cmp "$dir/first" "$dir/second"
grep -q local "$dir/first"
psql -h "$dir" -d postgres -Atc "select version from swift_relation_history where name='tasks' order by version" | diff - <(printf '1\n2\n')
psql -h "$dir" -d postgres -c 'create index drift on hydro_tasks(title)'
if "$dir/migration" > "$dir/out" 2> "$dir/error"; then exit 1; fi
grep -q 'constraint or index drift' "$dir/error"
echo 'PASS concurrent PostgreSQL migration, replay and index drift rejection'
