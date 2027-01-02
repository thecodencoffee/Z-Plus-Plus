#!/usr/bin/env bash
# Run after building the SQLite runtime, with HYDRO_LLC configured.
set -euo pipefail
root=$PWD
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
sed '/^Let updated/,$d' examples/swiftapi/table_migration.hydro > "$tmp/base.hydro"
cat >> "$tmp/base.hydro" <<'EOF'
Let store be call openStore from web with "original.db", old.
Call insert from web with store, (new OldTask with "First").
EOF
target/debug/hydro build "$tmp/base.hydro" -o "$tmp/base"
target/debug/hydro build examples/swiftapi/table_migration.hydro -o "$tmp/update"
cd "$tmp"
./base
python3 - <<'PY'
import sqlite3
with sqlite3.connect('original.db') as db:
    db.execute('ALTER TABLE hydro_tasks RENAME TO previous_tasks')
    db.execute("UPDATE swift_table_history SET definition=replace(definition,'hydro_tasks','previous_tasks')")
PY
python3 "$root/scripts/migrate-sqlite.py" original.db tasks.db previous_
./update > result
grep -q First result
grep -q local result
python3 - <<'PY'
import sqlite3
with sqlite3.connect('original.db') as db:
    assert db.execute('select count(*) from previous_tasks').fetchone() == (1,)
PY
