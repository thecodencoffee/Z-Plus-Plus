# SwiftAPI implementation progress

This is an experimental native integration. See [usage](SWIFTAPI.md) and
[design and ownership](SWIFTAPI_ARCHITECTURE.md). No production release
or performance comparison has been established.

## Working in the Linux x86-64 development build

- Compiler-resolved module operations, native function pointers, optional
  runtime features, CLI scaffolding and experimental Linux development link.
- Loopback HTTP/1, static and parameter routes, signed integer paths,
  query and header records, application state, strict JSON prototypes,
  record/list responses, explicit status, request IDs, timing and Ctrl+C.
- OpenAPI 3.1 path and body metadata, embedded explorer and reading view.
- Optional SQLite CRUD, prototype checks, transactional schema initialization
  and a product API tested across restarts.
- Server-rendered component trees, system theme, local counters and
  model-driven collection forms. The dashboard and task board are small
  examples. VS Code includes snippets, syntax scopes and shared diagnostics.

## Verification

On Debian x86-64, cargo fmt --check and Clippy with warnings denied passed
for the default workflow and Clippy passed across all targets and features.
Default tests passed 39 with 17 ignored. All-feature workspace tests passed
40 with 17 ignored. Two of those ignored tests were run separately and
passed in debug and release. The other 15 Windows-native tests were not
run. The VS Code package built successfully. No installed extension host
test was run.

After the Linux environment setup in SWIFTAPI.md, reproduce with

```sh
cargo fmt --check
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test --workspace --all-features --locked
cargo build --workspace --locked --features zpp-runtime/sqlite
cargo test --locked --test swiftapi_native -- --ignored
```

The native tests compile actual source files and use ephemeral loopback
ports. They check routing, validation, generated OpenAPI fields, HTTP
errors, storage and Unix signal shutdown. Windows CI uses an MSVC developer
shell with ZPP_CLANG set to clang.exe and scripts/acceptance.ps1. The script
now builds the SQLite-enabled runtime for the entire ignored suite.
Windows DLL linkage and shutdown behavior still require Windows validation.

With Playwright available to Node and Chromium installed, run from the
repository with port 8000 free. The database test needs an empty directory.

```sh
dir=$(mktemp -d)
target/debug/zpp-driver build examples/swiftapi/dashboard.z -o "$dir/dashboard"
target/debug/zpp-driver build examples/swiftapi/tasks.z -o "$dir/tasks"
export CHROMIUM=/usr/bin/chromium
script="$PWD/scripts/swiftui-browser.cjs"
node "$script" "$dir/dashboard"
(cd "$dir" && node "$script" "$dir/tasks" tasks)
```

Chromium passed the 375 and 1280 pixel layout checks, independent counters,
keyboard activation, docs navigation and interactive request. The task flow
passed create, completion, reload, text escaping and deletion.

## Initial local measurements

```sh
cargo build --release --workspace --locked --features zpp-runtime/sqlite
ZPP_SWIFT_BENCH=1 cargo test --release --locked --test swiftapi_native -- --ignored --nocapture
```

One release run on the shared cloud machine. Each endpoint received 1,000
sequential requests on fresh TCP connections. Times in microseconds cover
client connect, HTTP, response read and status check. These include client
costs and scheduler noise. They do not measure sustained concurrent throughput.

| GET | Median | p95 | p99 |
| --- | ---: | ---: | ---: |
| /items/profile | 170.891 | 441.962 | 667.332 |
| /items/42 | 153.300 | 400.764 | 827.633 |
| /openapi.json | 76.822 | 260.222 | 547.246 |

## Remaining work

1. Harden fatal runtime errors, bound shutdown and connection resources,
   add lifecycle callbacks, scoped dependency graphs, middleware composition,
   compression, cross-origin settings and cancellation semantics.
2. Extend typed query and body extraction, multipart and streaming, constraints,
   defaults, optional fields, response schemas, route groups, status inference
   and formal OpenAPI schema validation. Add richer source diagnostics.
3. Add relational mapping, migrations, paging, public transactions, structured
   storage errors and PostgreSQL. The current single-model document store
   returns up to 100 entries and has no upgrade path.
4. Add richer design controls, charts, navigation, session state, live
   multi-client updates, typed client generation and static export. The
   current browser runtime only updates the initiating page.
5. Add development watch/restart, full editor navigation, packaging options,
   Windows validation, concurrency and resource benchmarks and fair baseline
   comparisons. Native async Z++ still requires language and IR design.
