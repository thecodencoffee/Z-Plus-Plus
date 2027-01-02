# SwiftAPI advanced implementation status · 2026-12-28

This records observable implementation boundaries for the advanced directive. A
working basic feature does not satisfy the corresponding advanced definition of
done. See [progress](SWIFTAPI_PROGRESS.md) for the earlier breadth checklist.
No advanced subsystem below is marked complete. The existing checklist's
86/104 score is unchanged by the lifecycle correction in this update.

| Subsystem | Current implementation and source | Missing acceptance conditions | State |
| --- | --- | --- | --- |
| Compiler and routes | `compiler/swift/graph.rs` and `compiler/swift/graph/effects.rs` evaluate resolved calls and registration summaries. `compiler/semantic.rs` checks literal paths. `runtime/swiftapi/mod.rs` checks conflicts on construction. | Broader conditional proofs, data-dependent loops and dynamic route effects. Runtime validation remains required for dynamic paths. | Partial |
| Requests | `runtime/swiftapi/request.rs` extracts buffered JSON and forms; `input.rs` now exposes an opt-in incremental binary stream through a one-slot channel and versioned native operation. `stream.rs` supports streamed responses. A compiled Hydrogen test processes a chunk before the body is complete. Strict UTF-8 conversion and incremental text reads use `hydro_swift_input_v2`. | Broader resource-pressure verification. | Partial |
| Dependencies | `runtime/swiftapi/lifecycle.rs` validates a graph, caches by scope and releases in reverse acquisition order. This update adds explicit failure propagation and rollback. | Factory type and retention analysis, broader failure/cancellation verification. | Partial |
| Native async/await | [Approved syntax](../spec/proposals/0003-native-async.md) lowers through HIR and suspension blocks to LLVM entry, poll and destroy routines. The native future ABI supports awaited calls and readChunkAsync. | Full cancellation race coverage, asynchronous database operations, mixed CPU and database workloads and Windows ABI verification. | Partial |
| Database | `runtime/swiftapi/store/table.rs` supports named tables, scalar columns and references; `store.rs` and `store/pg.rs` provide current storage backends. | Migrations beyond additive nullable columns on both backends, SQLite failure recovery and complete transaction lifetimes. | Partial |
| Frontend | `runtime/swiftapi/ui.rs`, `widgets.rs`, `layout.rs` and `ui.css` render structured components with browser assets. | General component tree reconciliation, complete widget catalog and accessibility audit. | Partial |
| Reactive state and events | `runtime/swiftapi/reactive.rs`, `live.rs` and browser assets support integer expressions and interactive updates. | Authoritative ordering beyond versioned SQLite documents, more dynamic dependencies and event contracts. | Partial |
| Forms and clients | `runtime/swiftapi/forms.rs` and `forms.html` support current fields and validation feedback. | Nested repeated lists, more conditional expressions, streaming client responses and richer error contracts. | Partial |
| Editor | `lsp/main.rs`, `lsp/swift.rs` and `editor/vscode` support diagnostics and local assistance. | Complete workspace coverage, richer type-directed completion and indexing during syntax errors. | Partial |
| Distribution | `scripts/acceptance.ps1` is the Windows gate; Linux native and bundle tests exist. | Actual Windows MSVC execution, clean-machine package test and installation-path coverage. PowerShell is unavailable in this Linux environment. | Externally unverified |

## Engineering change in this update

`!swift:Failure` is an explicit one-field callback result for dependency
factories and startup hooks. A factory failure aborts service resolution
without caching the error. Startup failure releases previously acquired
application services and invokes shutdown callbacks for completed startup
hooks. A request dependency failure releases acquired request services and
returns HTTP 503 without calling the route handler. This is additive to the
runtime value ABI. It does not change existing route or callback signatures.

## Verification and continuation

The focused native Hydrogen tests compile an application, execute it and check
startup rollback or an HTTP 503. Rust unit tests check partial service
initialization cleanup. `cargo fmt --check`, all-feature Clippy with
`-D warnings`, and `cargo test --locked --workspace --all-features` passed.
The latter skips native tests by design. With `HYDRO_LLC` set to the installed
LLVM tool, `cargo test --locked --workspace --features hydro-runtime/sqlite
--test swiftapi_native -- --ignored --test-threads=1` passed all eight native
tests, including single-listener and multi-listener startup rollback and
request dependency failure. Windows execution has not occurred in this
session.

The previously recorded request-stream operation was implemented in `runtime/swiftapi/input.rs`,
`runtime/swiftapi/request.rs`, `compiler/semantic.rs`, and `compiler/codegen.rs`,
with `examples/swiftapi/incoming_stream.hydro` and a native HTTP test. The test
uses a paused client and observes compiled Hydrogen process a chunk before the
client sends the rest. It also covers binary data, chunked transfer encoding,
empty input, size rejection, and premature disconnect. The stream has a
one-slot queue and 16 KiB maximum application chunk. Transport framing can
retain additional memory. The original implementation used one worker. See the concurrency update below.

For this change, `cargo fmt --check`,
`cargo clippy --locked --workspace --all-targets --all-features -- -D warnings`,
and `cargo test --locked --workspace --all-features` passed. After building
the SQLite-enabled runtime, all nine native SwiftAPI tests passed with
`HYDRO_LLC` set to the installed LLVM tool and
`cargo test --locked --workspace --features hydro-runtime/sqlite --test
swiftapi_native -- --ignored --test-threads=1`. These are Linux results.
Windows acceptance and allocation-pressure measurement were not performed.

## Bounded callback execution

The original runtime timed out waiting for a second paused upload in
`concurrent_streams_are_bounded_and_shutdown_releases_readers`. With
`scheduler.rs`, three paused uploads reached compiled handlers, a fourth
received 503, and an independent GET resolved an application dependency.
The test reuses a released slot and verifies that shutdown wakes all three
readers before the application release callback. It also exercises invalid
chunk framing and an oversized chunked request. Runtime tests check repeated
terminal reads and cancellation while blocked.

On Linux x86-64 with LLVM 22, the native suite passed all ten tests including
the original nine. Run the native command above with `--nocapture` for the
pressure sample. One debug run measured 8,680 KiB RSS and two threads at idle,
8,832 KiB and five threads with three paused uploads, and 9,156 KiB and five
threads after 128 GETs across eight clients in 107 ms. These are whole-process
samples including transport and allocator effects. They do not establish
per-request memory or a throughput guarantee. Additional pressure, timeout,
database contention and cancellation coverage remains open. Running native
code cannot be forcibly interrupted. Windows MSVC and PowerShell acceptance
remain unverified on this Linux system.

## Resolved registration analysis

The compiler worklist follows HIR user calls by function ID and argument
facts. Callee summaries reschedule callers when results change. Literal
Booleans select a branch. Unknown branches merge only matching facts.
Routes, groups, listeners, services and dependency lists pass through helper
returns and local slots. Registration checks retain source spans and separate
listener registries. Unknown results, unresolved recursion and the bounded
analysis budget leave dynamic validation to startup. The pass does not prove
arbitrary loop effects, user-defined predicates or service resource types.

`cargo test --locked --test swiftapi` passed ten tests on Linux. New cases
exercise imported nested helpers, distinct branches, a missing service,
mutual recursion and a cycle alongside an independent duplicate route.
The VS Code Linux extension host also ran `editor/vscode/test` with the
debug LSP and driver. The missing-period diagnostic cleared after correction
and the native run task exited zero. This exercises the existing extension
workflow. Workspace references, rename and contextual completion remain open.

## SQLite admission and physical schema checks

Named tables now compare the generated DDL against sqlite_schema and reject
unexpected indexes or triggers and missing referenced tables. An immediate
transaction coordinates initialization and stores the first schema version
in swift_table_history. A prior reopen accepted an externally added column.
The new regression also checks a dropped table and an added unique index.
This uses exact generated SQL, so externally reformatted definitions can
also fail. No destructive correction runs.

At this checkpoint SQLite used one connection per handle and a process
cap of 32. Later updates introduced the pools described below. User-controlled
transaction scopes remain open. The Linux SQLite store
tests passed, including concurrent initialization and rollback. The native
relations.hydro test checked eight concurrent inserts, distinct IDs and foreign
key enforcement after reopening. The Chromium browser script passed for
dashboard.hydro, tasks.hydro, contact.hydro and estimate.hydro with compiled Linux servers.

## Multipart framing

The previous extractor returned 400 for a file containing a delimiter
prefix followed by an ordinary byte. multipart.rs checks the suffix before
consuming a delimiter and keeps incomplete prefixes across frames. The
existing Form and Upload contracts now use this parser. The Linux native
multipart.hydro test sent one-byte fragments, empty parts, three simultaneous
196,608-byte binary uploads, oversized content, malformed headers and an
interrupted body. It compared the complete base64 payloads, checked size
and verified that no upload files appeared in the working directory.
Runtime tests split a binary message at every byte offset and check limits.
The materialized contracts remain available. The owner approved streaming
parts and explicit conversion on 2026-12-27. The native text_stream.hydro test
checks one-byte reads, split scalars, embedded zero, a BOM, invalid input,
mixed modes, repeated terminal reads and continued use of decoded bytes. The native stream_parts.hydro test checks early
delivery before the closing boundary, an independent request, metadata,
empty parts, interleaved reads, parent and part cancellation, sticky
framing and size failures and the OpenAPI limits. The shared scanner is
also tested with every split point and three-byte streaming chunks.

## Editor bindings

Semantic resolution records declaration and use spans for lexical slots,
function calls, handler references and structures. The project loader adds
export occurrences. The language server caches compiled project indexes,
invalidates affected projects on document changes and listens for file events.
Rename recompiles candidate overlays and rejects changes in binding identity.
Completion uses visible declarations and can recover a partially written
expression by checking the surrounding scope with a substitute statement.

The LSP subprocess test checks imported definitions, references, rename,
shadowing and incomplete expressions. The Linux VS Code extension host
passed diagnostics, references, rename, completion and native task execution.
Discovery is capped and requires compilable projects for reference indexing.
Field and alias rename, comprehensive expected-type completion and full
coverage of invalid workspaces remain open.

## Generated clients

The driver client command compiles and launches the source, reads its
OpenAPI document and emits an ES module with schema validation, request
encoding, response decoding, cancellation and deadlines. Server-only
predicates and dynamically shaped responses remain runtime decisions.
The module uses JavaScript safe integers and buffers responses.

With the SQLite runtime and HYDRO_LLC configured, `node scripts/swiftapi-client.cjs`
passed on Linux with Node 24. It exercised contracts.hydro, renamed the search
route in a temporary copy and regenerated the client, then tested the new
route against the recompiled server. It also tested catalog.hydro typed paths.
The script covers JSON, multipart, binary uploads, local validation, server
422 responses and pre-aborted calls. Broader
deadline and transport failure tests remain open.

## Browser state and nested forms

Collection refreshes reuse keyed rows and controls, apply property changes
in place and restore focus after moves. Detached collections stop their
subscription, reconnect timer and active request. Reactive graphs track
dependencies and recompute affected integer expressions in declaration order.
Local source and target versions reject stale event responses. Structured
signals support JSON values with fixed response shapes. The server still
owns validation. Cross-client write conflicts are unresolved.

SubmitForm now accepts nested fields and repeatable scalar lists. It maps
server errors to dotted field paths and item indices, preserves failed input
and associates errors and hints with controls. Chromium passed the browser
script against nested.hydro, dashboard.hydro, tasks.hydro, contact.hydro and estimate.hydro.
The tests checked preserved focus on a reordered server snapshot, safe text
rendering, stale preview cancellation, nested submission and retry. This
does not cover arbitrary keyed component trees or a complete accessibility
audit.

## Structured SQLite queries and stream regression

The new Query operation uses the existing Store ABI with discriminant 8.
It compiles projection, typed predicates, logical groups, ordering,
pagination and a single declared relationship into parameterized SQLite
SQL. The native relations.hydro test joined a task to its project, matched a
title containing an apostrophe and treated a SQL-like path value as text.
A runtime test covered nullable left and inner joins and invalid identifiers.
At that checkpoint only named SQLite tables supported queries.

An all-feature run exposed a race between dequeuing the last input chunk
and checking EOF. The reader now preserves that chunk when the producer
publishes clean EOF in the interval. A deterministic regression waits for
that ordering. The three stream tests passed 100 consecutive Linux runs.

## Dependency expansion limits

The compiler and runtime now memoize each validated service's remaining
depth. Previously a 33-service chain could pass if its leaves were visited
first. Request and startup resolution each allow 1,024 lookups. This prevents
a short graph of repeated transient edges from expanding without bound.
The native budget test checks HTTP 503, equal acquisition and release counts
and that the handler never ran. Factory deadlines and broader native async cleanup tests
remain pending.

## PostgreSQL projections

The PostgreSQL worker now executes the shared query plan against the
collection's validated JSONB schema. Its parameters include the collection,
typed filter operands, limit and offset. It returns native Row values.
The Linux PostgreSQL 17.12 run used a temporary private Unix socket and
the existing persistent_products native test with HYDRO_TEST_POSTGRES=1.
The test also compiled postgres_query.hydro and checked typed filters, sorting,
a two-row limit, nullable output and SQL-like text. PostgreSQL joins and
nested document queries remain open.

## Request deadlines

HYDRO_SWIFT_REQUEST_SECONDS controls time from admission through response
construction. Pending jobs are aborted on timeout or future destruction.
Running native work holds its permits until it finishes. Shutdown also
interrupts buffered extraction. The native deadline regression sets one
second, pauses a two-byte request after one byte, checks HTTP 504 and the
compiled handler's deadline error, then verifies a fresh upload, readiness
and service release. A paused Tokio clock verifies 15-second network
inactivity and the separate 60-second pump deadline under backpressure.
Response streaming and arbitrary synchronous computation have no forced
interruption guarantee.

## Finite registration loops

Resolved HIR analysis now evaluates literal scalar comparisons, Boolean
short-circuiting, known list indexing and up to 64 iterations of a known
list with a non-escaping loop body. A regression builds groups through
append and verifies that a duplicate path is diagnosed only on the known
conflicting branch. Dynamic or escaping loops still require startup checks.

## TypeScript client declarations

The client-types command emits declarations from the same native OpenAPI
contract as client. TypeScript 6.0.3 strict checking accepted the generated
contracts.hydro module's JSON, query and binary calls. It rejected an omitted
body, an invalid choice, a string in an integer query and an unknown route.
Undeclared response shapes remain unknown.

## Linux verification · 2026-12-27

With 32 incomplete JSON requests to catalog.hydro the next GET received 503.
After 16 clients disconnected, GET succeeded. Shutdown with the remaining
requests completed without reaching the two-second network drain deadline.
A separate debug run measured 8,616 KiB RSS at idle, 9,784 KiB at saturation
and 10,004 KiB after recovery. These figures cover the whole process.
The runtime still needs broader allocation, contention and shutdown testing.

The native suite at that checkpoint passed all 14 tests. The earlier workspace run
passed 50 default and 67 all-feature tests, with 28 ignored tests executed
separately before adding the admission regression. Both strict Clippy
checks and formatting passed. Linux used Rust 1.98.1, LLVM 22 and the
SQLite feature. The PostgreSQL run used a separate build. The VS Code
extension host passed with vscode-languageclient 12.0.0.

## Named table migrations

The existing Migration record now accepts previous and next Table models.
An immediate SQLite transaction validates the prior physical schema and
history, appends nullable columns, validates each upgraded row and preserves
existing values and IDs. Replaying an applied version checks the preceding
history entry. The compiled table_migration.hydro test forces a failure on the
second row, reopens the original schema, upgrades both rows and confirms
that replay skips the failing callback. The drift check accounts for
SQLite's comma spacing when it appends columns. Destructive changes and
changes to existing columns remain unsupported.

## Native continuation and request ownership

The approved async syntax resolves immediate calls in compiler/semantic.rs.
The IR splits at await and computes live lexical slots backwards across
branches and loops. compiler/codegen/future.rs emits a continuation switch.
runtime/future.rs owns the frame, child and temporary values. The scheduler
joins each blocking poll before another poll or cleanup. A pending channel
read returns its worker permit and waits for a coalesced notification.
Request admission spans the entire job and response producer. Cleanup has
two separate permits. Synchronous work can still block a worker.

The Linux async_input.hydro test pauses eight uploads, checks an independent
request, disconnects one client, then resumes seven uploads across module
calls, loop exits and exact rational arithmetic. It checks that the skipped
Boolean branch never runs, that each request releases its service once and
that shutdown cancels a suspended read. The example uses one-byte chunks.

## SQLite connection ownership

File-backed stores now lease up to four connections under a process limit of
32. The lease spans the transaction, including result validation. The pool
checks idle connections and rejects Unix file replacement. Private memory
stores keep one connection. Tests cover lease exhaustion, reuse, abandoned
writes, foreign-key configuration, file replacement and 160 inserts from
eight threads with a readback by generated ID after each insert.
A separate Linux products.hydro run used eight HTTP clients and verified 160
unique IDs against the SQLite file. An exclusive lock exposed a checkout
error incorrectly mapped to 500. The pool now maps busy and locked errors
to 503 and retains the connection for reuse after the lock clears.

## Linux verification on 2026-12-28

Rust 1.98.1 and LLVM 22.1.8 on x86-64 Linux. The default run passed 52
tests and the all-feature run passed 76. The separate ignored run passed
33 tests, including all 18 native SwiftAPI tests. The native suite runs
separately to ensure that the installed SQLite runtime is linked. The
counts overlap. The Windows PowerShell acceptance script remains unverified.

```text
cargo fmt --check
git diff --check origin/main
cargo clippy --locked --all-targets -- -D warnings
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --workspace
cargo test --locked --workspace --all-features
cargo build --locked --workspace --features hydro-runtime/sqlite
HYDRO_LLC=/usr/lib/llvm/22/bin/llc cargo test --locked --workspace --features hydro-runtime/sqlite --test swiftapi_native -- --ignored --test-threads=1
HYDRO_LLC=/usr/lib/llvm/22/bin/llc cargo test --locked --workspace --features hydro-runtime/sqlite -- --ignored --test-threads=1
```

## PostgreSQL connection recovery

The two backends now share bounded lease management. PostgreSQL retains
separate worker threads because the synchronous driver owns an executor.
Each collection can lease four workers within its process limit of 32.
A checkout checks connectivity and reconnects before dispatch if needed.
Reconnection validates the existing collection schema. A failed operation
is never replayed. The native products.hydro and postgres_query.hydro tests used a
private PostgreSQL 17.12 Unix socket. The restart exercise verified 80
distinct inserts from eight clients, then read back their IDs and payloads
on the first query after a database restart with the application still
running. The original persistence test assumed ID one. It now uses the
inserted ID because PostgreSQL shares a sequence across collections.

## SQLite relationship paths

The existing Join record supports forward fields and reverse table.field
references. Query accepts a list of up to eight edges. The compiler of SQL
checks declared names and physical foreign keys, creates a distinct alias
for each edge and orders ties by joined IDs. The native relations.hydro test
checks an empty project, a reverse join, a two-edge path through a project
and nine tasks ordered by ID after concurrent inserts.

## Stream error ordering

A malformed frame could race with the previous dequeue. The reader now
delivers valid bytes already received before reporting the later transport
failure. Explicit cancellation still interrupts delivery. The regression
waits for the producer to record the error between dequeue and inspection.

## PostgreSQL named tables

The PostgreSQL feature supports Table through a matching postgres: path.
It shares the validated relationship plan with SQLite and checks the table
metadata, column types, nullability, primary key and foreign keys on open.
The native relational_storage test used PostgreSQL 17.12 to verify referenced
row rejection, reopen, nullable reverse joins and a two-step query after
concurrent inserts. PostgreSQL sequences can advance on rejected inserts.
The test follows the returned ID and retains its exact SQLite ID check.
The PostgreSQL checks use the following commands with HYDRO_SWIFT_POSTGRES
set to the private Unix socket configuration.

```text
cargo build --locked --workspace --features hydro-runtime/postgres
HYDRO_TEST_POSTGRES=1 HYDRO_LLC=/usr/lib/llvm/22/bin/llc cargo test --locked --test swiftapi_native persistent_products -- --ignored
HYDRO_TEST_POSTGRES=1 HYDRO_LLC=/usr/lib/llvm/22/bin/llc cargo test --locked --test swiftapi_native relational_storage -- --ignored
```

## Conditional signals and nested edits

The Reactive graph supports dotted fields and list indices. A choose
expression selects between two compatible values using a Boolean signal.
The renderer rejects unknown or forward dependencies and mismatched branch
shapes. Browser updates copy the edited value, validate its shape and
propagate only through affected expressions. The nested.hydro Chromium test
checks inactive branch edits, switching both directions and local list
updates. The estimate, tasks, dashboard and contact browser flows also ran.

## Versioned task board

Versioned SQLite documents carry a persistent per-record revision. The
task board uses If-Match for updates and deletes. SQLite compares and
increments the revision in one write. A stale request gets 412 and the
browser refreshes. The store test verifies a legacy write, competing
updates, reopen and stale deletion. The Chromium test delays one PUT while
a second browser changes the same record twice. The first PUT fails and
the final value survives a page reload. Creation is still unconditional.

## Repeated records and conditional fields

The roster.hydro form supports one level of repeated records. When wraps an
optional scalar field controlled by a Boolean outside a repeated group.
Chromium verified that a rejected second row receives focus and retains
its values, a corrected submission sends both records, and reset hides
and omits the conditional field. The nested, contact and tasks browser
flows also passed.

## Incremental editor synchronization

The language server applies UTF-16 changes in sequence and accepts a new
version only after the entire edit batch succeeds. It caches successful
project checks by their resolved source paths. Edits invalidate dependent
projects. Failed projects are checked again because missing imports may
become available. File events clear the cache. Analysis is synchronous.

The Linux checks listed above passed with 54 default tests, 78 all-feature
tests and 33 separately executed ignored tests. The focused command
`cargo test --locked --test lsp --bin hydro-lsp` passed six tests covering
diagnostics, UTF-16 boundaries, stale versions, unsaved imports and symbol
resolution. The VS Code Linux extension host ran editor/vscode/test with
the debug binaries and cleared the diagnostic before saving. References,
rename, completion and the native run task passed.

## PostgreSQL named-table migrations

The PostgreSQL worker takes a transaction-scoped advisory lock, checks
swift_relations against swift_relation_history and validates the physical
table. A migration can append nullable fields. The callback runs on the
startup worker and shares SQLite's previous-value and target-model checks.
The worker writes only added fields. Reconnection checks the schema
without rerunning the callback. Existing handles require reopening after
a schema change. Document migrations remain SQLite-only.

On Linux with PostgreSQL 17.12, the following script started a private
Unix socket server and passed product persistence, relational queries,
rollback after an invalid second row, skipped-version rejection, upgrade
and replay. Two native processes applied table_migration.hydro concurrently.
Both produced the same output, history contained versions one and two,
and adding an unexpected index caused the next open to fail.

```sh
HYDRO_LLC=/usr/lib/llvm/22/bin/llc bash scripts/swiftapi-postgres.sh
HYDRO_LLC=/usr/lib/llvm/22/bin/llc node scripts/swiftapi-client.cjs
```

The Linux workspace gates above passed with 54 default and 78 all-feature
tests. The separate SQLite run passed all 18 native SwiftAPI tests. The
generated client communicated with the native server before and after
a route change. The PostgreSQL script requires its binaries on PATH.

## Mixed stream scheduling

The native mixed_input.hydro test reproduced a five-second GET timeout when
four async handlers entered a synchronous helper reading their second
byte. The scheduler now shares three blocking reader permits across
synchronous routes and synchronous input calls inside async routes.
The latter acquire a permit only when a binary, text or multipart read
would block. A saturated read aborts its stream with a STREAM failure.
The example returns HTTP 503. The independent GET completes, the first
three uploads finish, and a subsequent upload reuses the released slot.

The Linux gates above passed with 54 default and 78 all-feature tests.
The separate ignored run passed all 34 tests including 19 native SwiftAPI
tests. Each command below passed ten consecutive runs. The async test
also races final-byte delivery with disconnect 24 times per run and
checks one release per request.

```sh
HYDRO_LLC=/usr/lib/llvm/22/bin/llc cargo test --locked --test swiftapi_native mixed_input -- --ignored
HYDRO_LLC=/usr/lib/llvm/22/bin/llc cargo test --locked --test swiftapi_native async_input -- --ignored
```

## Client contracts and Linux verification

The generated JavaScript client uses the MultipartStream part and total
byte limits for dynamic field names. The server checks the full wire
size. TypeScript declarations describe text and binary parts. The optional
maxResponseBytes limit counts decoded response bytes, including error
bodies. A schema mismatch reports a decode error with the response status.

The Node 24.22.2 test used native contracts.hydro, catalog.hydro and stream_parts.hydro.
It checked URL-encoded, multipart and binary exchanges, response size
boundaries, a changed route and a changed output type. The old client
rejected the changed output and the regenerated client accepted it.
TypeScript 6.0.3 passed strict checks against the generated declarations.

```sh
HYDRO_LLC=/usr/lib/llvm/22/bin/llc node scripts/swiftapi-client.cjs
HYDRO_LLC=/usr/lib/llvm/22/bin/llc CHROMIUM=/path/to/chromium bash scripts/swiftapi-verify.sh
```

The full Linux script passed with Playwright 1.60.0, Chromium, uvx and
openapi-spec-validator 0.7.2. It exercised the CLI rebuild workflow,
OpenAPI, dashboard, tasks, contact, roster, nested and estimate pages,
site export and a relocated bundle with its own runtime and assets.

## Authoritative shared signals

Shared reads a versioned Entry from a fixed local endpoint. Publish sends
a separate draft with its original If-Match token. The native shared.hydro
handler validates the body and applies a conditional SQLite write. Live
notifications and reconnects refresh the snapshot. The browser ignores
older revisions and preserves an edited draft until the user resets it.

The Linux verification script passed with seven Chromium applications.
In shared.hydro the second tab committed while the first PUT was held. The
first tab displayed the new snapshot, retained its draft and received
412 on release. Reset and retry succeeded. Reload and a forced socket
disconnect verified persistence and resynchronization. The native server
also rejected a missing version with 428 and a count outside the model
bounds with 422. The example uses one fixed record and shape.

## Record completion

The editor reads constructor field lists from resolved HIR. It tracks
local slots within their lexical scopes and stops suggesting a constructor's
fields after reassignment. The LSP test covers shadowed user and SwiftUI
records, an incomplete field expression and reassignment. The Linux VS Code
host requested completion for a Person record and received name and age.
Computed receiver types and cross-module field rename remain open.

On x86-64 Linux with Rust 1.98.1 and LLVM 22.1.8, the commands under
Linux verification passed with 55 default tests and 79 all-feature tests.
The separate ignored suite passed all 34 tests, including 19 native
SwiftAPI tests. The counts overlap. The Linux script and PostgreSQL
commands above exercise the browser, client, CLI, bundle and database
paths. Windows MSVC and scripts/acceptance.ps1 require a Windows host.

## Multipart delivery order

A paused-clock regression reproduced loss of a queued part chunk when
the 60-second producer deadline expired. The active reader now consumes
the event through the same ordered pipe as binary input. The test receives
the five bytes first and the deadline error on its next read. Explicit
cancellation still aborts delivery.

`cargo test --locked -p hydro-runtime --features swiftapi multipart`
passed three tests. The Linux gates passed with 55 default tests,
80 all-feature tests and 34 separately run tests including 19 native
SwiftAPI tests. Both strict Clippy checks and formatting passed.

---

[Hydrogen language guide](../spec/accepted/language.md) · [SwiftAPI guide](SWIFTAPI.md)
