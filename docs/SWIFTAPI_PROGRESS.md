# SwiftAPI progress · 2026-12-17

Experimental implementation for local development. The main target remains
Windows x86-64. This verification used the opt-in Linux x86-64 linker.
See the [guide](SWIFTAPI.md) and [architecture](SWIFTAPI_ARCHITECTURE.md).

## Evidence

- [Default tests](evidence/default-tests.txt) passed 44 with 20 ignored.
- [Linux all-feature and integration log](evidence/linux-verification.txt)
  shows 49 passed with 20 ignored, followed by all 20 executed and passed
  separately on Linux. These include 5 SwiftAPI tests and 15 existing
  compiler and runtime tests. The default suite overlaps. The same log
  verifies a relocated bundle with its own shared library and stylesheet.
  Windows execution remains unverified. Formatting and both default and
  all-feature Clippy checks passed.
- [Release benchmark and native tests](evidence/release-benchmark.txt)
  passed the 5 SwiftAPI native tests. The native tests compile real applications
  and verify HTTP, storage, validation and service lifetime behavior.
- [PostgreSQL 16.2](evidence/postgres.txt) passed product CRUD across a
  process restart on a temporary local server. This reruns the product test
  against the optional driver. The normal native tests exercise SQLite.
- [Custom form](evidence/contact.png) and [reactive quotes](evidence/estimate.png)
  passed Chromium checks for failed submission and retry, responsive styles,
  independent state, calculations and native event callbacks.
- [Generated OpenAPI 3.1 document](evidence/openapi.json) passed
  openapi-spec-validator 0.7.2. This validates the contracts example only.
- [Desktop](evidence/dashboard-1280.png) and [mobile](evidence/dashboard-375.png)
  screenshots came from Chromium running the compiled dashboard. Browser tests
  also cover keyboard activation, session reload, filter, dialog, theme,
  documentation requests and create/update/delete across two browser contexts.
- The VS Code package built. LSP tests check metadata, signatures, hover
  and definition lookup. See the advanced status for Linux extension-host tests.

## Reproduce

Use stable Rust with rustfmt, Clippy and llvm-tools-preview, cc, curl,
uvx, Node with Playwright resolvable and Chromium. These are verification
tools. Built Hydrogen applications require their matching native runtime.

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
export HYDRO_LLC="$(rustc --print sysroot)/lib/rustlib/x86_64-unknown-linux-gnu/bin/llc"
CHROMIUM=/usr/bin/chromium bash scripts/swiftapi-verify.sh
# Optional, with initdb, pg_ctl and psql on PATH as an unprivileged user
bash scripts/swiftapi-postgres.sh
cargo build --workspace --features hydro-runtime/sqlite --release --locked
HYDRO_SWIFT_BENCH=1 cargo test --locked --release --test swiftapi_native -- --ignored --nocapture --test-threads=1
```

The [verification script](../scripts/swiftapi-verify.sh) runs the all-feature
suite, native tests, CLI workflow, schema validator and browser tests.
Set HYDRO_EVIDENCE to an existing absolute directory to capture new screenshots.
The [dev test](../scripts/swiftapi-cli.sh) verifies the last valid application
survives failed compilation, successful edits restart it, and stopping the
supervisor releases its port.

On Windows, use an x64 MSVC developer shell and stable Rust with Clang and
LLD on PATH. Run the existing [Windows gate](../scripts/acceptance.ps1).

```powershell
$env:HYDRO_CLANG = (Get-Command clang.exe).Source
./scripts/acceptance.ps1
```

## Feature coverage estimate

**86 of 104 checkpoints (82.7%)** on the same feature breadth checklist.
The previous review counted 85. One additional checkpoint has a working
implementation. It covers binary response chunks. Mixed multipart forms
with text and validated file fields also work.
The other 18 remain open, including several with substantial partial work.
This measures feature breadth only. It does not measure production readiness,
test coverage, effort or the percentage of individual requirements met. There was no agreed weighting. I grouped
each implementation section 4–29 into four equally weighted outcomes.
Each item separated by a middle dot in the two right columns is one outcome.
A working initial capability earns one point. Gaps remain uncredited.
Sections 1–3 and 30–32 define goals, process and examples already represented
by the implementation areas. They receive no extra points. The earlier rough
estimate used no rubric and is not directly comparable.

| Prompt section | Points / 4 | Working outcomes | Remaining outcomes |
| --- | ---: | --- | --- |
| 4 Architecture | 3 | Rust HTTP stack · separate components · optional runtime features | Windows dependency and distribution qualification |
| 5 Compiler | 3 | virtual imports · native callback lowering · owned ABI handles | deep static route and type analysis |
| 6 Lifecycle | 4 | application metadata and state · ordered hooks · network drain deadline · multiple independent listeners | |
| 7 Routing | 3 | method dispatch · typed paths and conflict checks · grouped prefixes, tags and middleware | full static conflict checks across more control-flow patterns |
| 8 Requests | 3 | path and typed query · headers and cookies · JSON, mixed file forms and bounded binary uploads · incremental binary, text and multipart streams | broader pressure verification |
| 9 Models | 4 | nested records, lists and dictionaries · defaults and optional values · bounds and choices · custom validators and opt-in scalar coercion | |
| 10 Responses | 4 | automatic text and JSON · explicit status, HTML, redirect and download · response checks and custom headers · lazy text and binary stream chunks | |
| 11 Concurrency | 3 | async networking · bounded concurrent blocking callbacks · bounded admission · native await and suspended binary reads | cancellation race coverage and asynchronous database operations |
| 12 Dependencies | 3 | application, request and transient scopes · runtime and straight-line graph checks with cleanup · factory replacement | static analysis across control flow and helper calls |
| 13 Middleware | 4 | logging, IDs, timing and limits · gzip and CORS · ordered callback layers · producer completion and disconnect hooks | |
| 14 Documentation | 4 | OpenAPI generation · interactive explorer · alternate reference · external schema validation | |
| 15 Database | 3 | parameterized SQLite CRUD and paging · transactions and document migrations · PostgreSQL JSONB collections | broader ORM queries and migrations beyond additive nullable columns |
| 16 Frontend | 3 | Hydrogen page definitions · automatic browser assets · interactive pages | complete application widget catalog |
| 17 Components | 3 | structured records · nesting · reusable Hydrogen component functions | general lifecycle and property validation |
| 18 Design | 3 | theme controls · shared styles and button variants · keyboard and reduced-motion support | comprehensive design customization and accessibility audit |
| 19 Layout | 3 | nested rows and columns · responsive column counts and gaps · local custom stylesheets | complete sizing and positioning grammar |
| 20 State | 3 | scoped integer expression graphs · tab session persistence · shared database refresh | non-integer derived data and richer expressions |
| 21 Events | 3 | clicks, keyboard, focus, load and form events · debounced inputs · pending feedback and reconnect | general event payloads and component lifecycle hooks |
| 22 Rendering | 4 | server HTML · selective hydration · embedded assets and home-page export · cached local assets, fonts and multi-page export | |
| 23 Forms | 2 | customizable fields and field order · server validation and field feedback | fully customizable nested form layouts · general typed API client generation |
| 24 CLI | 4 | scaffold with page and tests · dev rebuild · run and build · test and docs commands | |
| 25 Editor | 3 | source diagnostics · completion, signatures and hover · resolved definitions, references and rename | full project navigation and contextual route editing |
| 26 Distribution | 3 | native code with matching runtime · feature selection and embedded assets · portable external asset bundles | verified Windows web distribution |
| 27 Performance | 4 | startup, size and memory · endpoint latency distributions · concurrent load measurements · one comparable JSON endpoint and browser update timings | |
| 28 QA | 3 | compiler and runtime tests · real native HTTP and storage · browser tests | Windows gates and extended reliability testing |
| 29 Examples | 4 | greeting · product CRUD · interactive dashboard · persistent task board | |

## Limits and benchmark interpretation

The server binds to loopback. It has no application authentication or TLS
termination. ABI 4 errors such as missing fields can exit the whole program.
Callbacks cannot be forcibly interrupted safely. The network deadline does
not bound a nonterminating native handler. Document migrations operate one version at a time. SQLite named tables
share a file and enforce foreign keys. Their schema must match on reopen.
PostgreSQL uses a local pool of up to four connections per collection without TLS.
The upload record buffers a single file and exposes base64. MultipartStream
delivers bounded parts. Only text streams
support arbitrary producer callbacks. Producer cancellation hooks are best
effort at runtime shutdown. Browser refreshes
refetch the collection and reconcile changed rows. Versioned SQLite documents reject stale replacements and deletions.
Other stores retain their existing write semantics. The reference view is an original
JSON-based reader. The explorer does not infer dynamic return types.

The release run used one shared Linux machine, fresh TCP connections and
1,000 requests per case. The client checks the status and reads the body.
The eight-client case distributes 1,000 requests across eight workers.
The executable size excludes the shared runtime. Startup measures time
through the listener announcement. Peak resident memory is Linux VmHWM.
These are single-run observations.

## Controlled comparison

[Separate run and dependency versions](evidence/comparison.txt). Reproduce with
`bash scripts/swiftapi-compare.sh` from the repository root. This optional
test needs uv, Python and the same build prerequisites as the Linux gate.
Only the baseline needs FastAPI. The Rust load generator checks every response
for status 200 and byte-identical JSON. Each server uses one event loop.
Each case lasts two seconds after 100 warmup requests per server. The
quantity of completed requests varies. Latencies include connection setup.

| GET /items/42 | Clients | Median | p95 | p99 |
| --- | ---: | ---: | ---: | ---: |
| SwiftAPI | 1 | 122 µs | 257 µs | 543 µs |
| Axum 0.8.9 | 1 | 50 µs | 96 µs | 185 µs |
| FastAPI 0.115.14 on Uvicorn h11 | 1 | 460 µs | 814 µs | 2,674 µs |
| SwiftAPI | 8 | 631 µs | 1,091 µs | 2,506 µs |
| Axum 0.8.9 | 8 | 212 µs | 355 µs | 607 µs |
| FastAPI 0.115.14 on Uvicorn h11 | 8 | 2,868 µs | 3,967 µs | 18,767 µs |

The bare Axum handler skips SwiftAPI's additional middleware and worker bridge.
FastAPI used asyncio and h11. This short run covers one route on a shared host.
It cannot establish general framework rankings or production capacity.

The Chromium measurement times input dispatch through verified updates of the
derived DOM output. It excludes paint and network time. Median batch mean was
14 µs per update across 100 batches of 100 changes, after ten warmup batches.

```sh
target/release/hydro build examples/swiftapi/estimate.hydro -o /tmp/estimate
CHROMIUM=/usr/bin/chromium HYDRO_SWIFT_BENCH=1 node scripts/swiftui-browser.cjs /tmp/estimate estimate
```

---

[Hydrogen language guide](../spec/accepted/language.md) · [SwiftAPI guide](SWIFTAPI.md)
