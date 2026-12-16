# SwiftAPI progress · 2026-12-16

Experimental implementation for local development. The main target remains
Windows x86-64. This verification used the opt-in Linux x86-64 linker.
See the [guide](SWIFTAPI.md) and [architecture](SWIFTAPI_ARCHITECTURE.md).

## Evidence

- [Default tests](evidence/default-tests.txt) passed 41 with 18 ignored.
- [Linux all-feature and integration log](evidence/linux-verification.txt)
  shows 46 passed with 18 ignored, followed by 3 of those 18 executed and
  passed separately. The two suites overlap. Fifteen Windows gates remain
  unrun. Formatting and both default and all-feature Clippy checks passed.
- [Release benchmark and native tests](evidence/release-benchmark.txt)
  passed the same 3 native tests. The native tests compile real applications
  and verify HTTP, storage, validation and service lifetime behavior.
- [Generated OpenAPI 3.1 document](evidence/openapi.json) passed
  openapi-spec-validator 0.7.2. This validates the contracts example only.
- [Desktop](evidence/dashboard-1280.png) and [mobile](evidence/dashboard-375.png)
  screenshots came from Chromium running the compiled dashboard. Browser tests
  also cover keyboard activation, session reload, filter, dialog, theme,
  documentation requests and create/update/delete across two browser contexts.
- The VS Code package built. LSP tests check metadata, signatures, hover
  and definition lookup. An installed extension-host test was not run.

## Reproduce

Use stable Rust with rustfmt, Clippy and llvm-tools-preview, cc, curl,
uvx, Node with Playwright resolvable and Chromium. These are verification
tools. Built Z++ applications require their matching native runtime.

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
export ZPP_LLC="$(rustc --print sysroot)/lib/rustlib/x86_64-unknown-linux-gnu/bin/llc"
CHROMIUM=/usr/bin/chromium bash scripts/swiftapi-verify.sh
cargo build --workspace --features zpp-runtime/sqlite --release --locked
ZPP_SWIFT_BENCH=1 cargo test --locked --release --test swiftapi_native -- --ignored --nocapture --test-threads=1
```

The [verification script](../scripts/swiftapi-verify.sh) runs the all-feature
suite, native tests, CLI workflow, schema validator and browser tests.
Set ZPP_EVIDENCE to an existing absolute directory to capture new screenshots.
The [dev test](../scripts/swiftapi-cli.sh) verifies the last valid application
survives failed compilation, successful edits restart it, and stopping the
supervisor releases its port.

On Windows, use an x64 MSVC developer shell and stable Rust with Clang and
LLD on PATH. Run the existing [Windows gate](../scripts/acceptance.ps1).

```powershell
$env:ZPP_CLANG = (Get-Command clang.exe).Source
./scripts/acceptance.ps1
```

## Feature coverage estimate

**77 of 104 checkpoints, about 74%.** This is an engineering estimate of
breadth, not an automated test percentage, a percentage of engineering time
or a production readiness rating. There was no agreed weighting. I grouped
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
| 6 Lifecycle | 3 | application metadata and state · ordered hooks · network drain deadline | independently hosting multiple listeners in one program |
| 7 Routing | 3 | method dispatch · typed paths and conflict checks · grouped prefixes and tags | group-specific middleware and full compile-time conflict checks |
| 8 Requests | 3 | path and typed query · headers and cookies · JSON and text forms | general binary uploads and streaming input |
| 9 Models | 3 | nested records, lists and dictionaries · defaults and optional values · bounds and choices | custom validator callbacks and selectable coercion policies |
| 10 Responses | 3 | automatic text and JSON · explicit status, HTML, redirect and download · declared response checks | arbitrary response streams and custom headers |
| 11 Concurrency | 3 | async networking · serialized blocking callbacks · bounded admission | native suspension, cancellation and await |
| 12 Dependencies | 3 | application, request and transient scopes · graph checks and cleanup · factory replacement | full compile-time dependency graph |
| 13 Middleware | 3 | logging, IDs, timing and limits · gzip and CORS · ordered callback layers | streaming completion and disconnect hooks |
| 14 Documentation | 4 | OpenAPI generation · interactive explorer · alternate reference · external schema validation | |
| 15 Database | 2 | parameterized SQLite CRUD and paging · transactions and explicit migrations | relational ORM · PostgreSQL |
| 16 Frontend | 3 | Z++ page definitions · automatic browser assets · interactive pages | complete application widget catalog |
| 17 Components | 3 | structured records · nesting · reusable Z++ component functions | general lifecycle and property validation |
| 18 Design | 3 | theme controls · shared styles and button variants · keyboard and reduced-motion support | comprehensive design customization and accessibility audit |
| 19 Layout | 2 | nested rows and columns · responsive column counts and gaps | full sizing and positioning units · controlled custom stylesheet interface |
| 20 State | 3 | scoped updates · tab session persistence · shared database refresh | general reactive expression graph |
| 21 Events | 3 | clicks, submits and selections · debounced search · pending feedback and reconnect | arbitrary Z++ event and focus hooks |
| 22 Rendering | 3 | server HTML · selective hydration · embedded assets and home-page export | asset pipeline with caching, fonts and multi-page export |
| 23 Forms | 2 | schema-derived fields · server validation and field feedback | customizable form layouts · generated typed API client |
| 24 CLI | 4 | scaffold with page and tests · dev rebuild · run and build · test and docs commands | |
| 25 Editor | 3 | source diagnostics · completion, signatures and hover · local definitions | full project navigation and contextual route editing |
| 26 Distribution | 2 | native code with matching runtime · feature selection and embedded assets | portable external asset bundles · verified Windows web distribution |
| 27 Performance | 3 | startup, size and memory · endpoint latency distributions · concurrent load measurements | comparable framework baselines and browser performance analysis |
| 28 QA | 3 | compiler and runtime tests · real native HTTP and storage · browser tests | Windows gates and extended reliability testing |
| 29 Examples | 4 | greeting · product CRUD · interactive dashboard · persistent task board | |

## Limits and benchmark interpretation

The server binds to loopback. It has no application authentication or TLS
termination. ABI 2 errors such as missing fields can exit the whole program.
Callbacks cannot be forcibly interrupted safely. The network deadline does
not bound a nonterminating native handler. The store holds one record type
per database. Migrations operate one version at a time. Browser refreshes
refetch the collection and reconcile changed rows. There is no conflict
resolution for simultaneous edits. The reference view is an original
JSON-based reader. The explorer does not infer dynamic return types.

The release run used one shared Linux machine, fresh TCP connections and
1,000 requests per case. The client checks the status and reads the body.
The eight-client case distributes 1,000 requests across eight workers.
The executable size excludes the shared runtime. Startup measures time
through the listener announcement. Peak resident memory is Linux VmHWM.
These are single-run observations. No comparison with FastAPI is claimed.
