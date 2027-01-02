#!/usr/bin/env bash
# Linux development workflow including bad-edit recovery and process cleanup.
set -euo pipefail
driver="$(pwd)/target/debug/hydro"
project=$(mktemp -d)
"$driver" new "$project/demo" --template swiftapi
cd "$project/demo"
"$driver" test
"$driver" docs > openapi.json
"$driver" export > index.html
grep -q "Explore the catalog" index.html
grep -q '/items/{id}' openapi.json
HYDRO_SWIFT_PORT=0 "$driver" dev >dev.log 2>&1 &
supervisor=$!
trap 'kill -INT "$supervisor" 2>/dev/null || true' EXIT
wait_for_line() {
    for _ in {1..100}; do
        if [ "$(grep -c "$1" dev.log || true)" -ge "$2" ]; then return 0; fi
        sleep .1
    done
    cat dev.log
    exit 1
}
wait_for_line 'Docs at' 1
first=$(awk '/Docs at/{print $3}' dev.log)
test "$(curl -fsS "${first%/docs}/items/profile")" = Profile
cp main.hydro working.txt
echo 'Not a program.' >main.hydro
wait_for_line 'build failed' 1
test "$(curl -fsS "${first%/docs}/items/profile")" = Profile
sed 's/"Profile"/"Updated"/' working.txt > main.hydro
wait_for_line 'Docs at' 2
second=$(awk '/Docs at/{url=$3}END{print url}' dev.log)
test "$(curl -fsS "${second%/docs}/items/profile")" = Updated
kill -INT "$supervisor"
wait "$supervisor"
trap - EXIT
if curl -fsS --max-time 1 "$second" >/dev/null 2>&1; then exit 1; fi
echo 'PASS dev rebuild, failed-edit recovery, shutdown and port release'
