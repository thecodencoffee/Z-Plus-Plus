# SwiftAPI advanced implementation status · 2026-12-17

This records observable implementation boundaries for the advanced directive. A
working basic feature does not satisfy the corresponding advanced definition of
done. See [progress](SWIFTAPI_PROGRESS.md) for the earlier breadth checklist.
No advanced subsystem below is marked complete. The existing checklist's
86/104 score is unchanged by the lifecycle correction in this update.

| Subsystem | Current implementation and source | Missing acceptance conditions | State |
| --- | --- | --- | --- |
| Compiler and routes | `compiler/swift/graph.rs` follows straight-line registrations with bounded visits. `compiler/semantic.rs` checks literal paths. `runtime/swiftapi/mod.rs` checks conflicts on construction. | Call graph, fixed-point summaries, branch-sensitive route effects and module-spanning proof. Runtime validation remains required for dynamic paths. | Partial |
| Requests | `runtime/swiftapi/request.rs` extracts bounded JSON, forms, headers and binary uploads. `stream.rs` supports streamed responses. | Application-visible incremental request reads, backpressure through a native request stream ABI, cancellation and multipart streaming. | Partial |
| Dependencies | `runtime/swiftapi/lifecycle.rs` validates a graph, caches by scope and releases in reverse acquisition order. This update adds explicit failure propagation and rollback. | Interprocedural static analysis, asynchronous factories, broader failure/cancellation verification. | Partial |
| Native async/await | The server uses Tokio and serialized synchronous Z++ callbacks. | Approved language semantics, lexer through LLVM continuation lowering, future ABI, scheduling and cancellation. Existing synchronous callbacks are not native async Z++. | Pending; grammar approval required |
| Database | `runtime/swiftapi/store/table.rs` supports named SQLite tables, scalar columns and references; `store.rs` and `store/pg.rs` provide current storage backends. | Query AST, joins, relationship loading, named-table migration history and drift detection, bounded pooling and complete transaction lifetimes. | Partial |
| Frontend | `runtime/swiftapi/ui.rs`, `widgets.rs`, `layout.rs` and `ui.css` render structured components with browser assets. | Complete operational widget catalog, keyed reconciliation, lifecycle cleanup and audited accessibility. | Partial |
| Reactive state and events | `runtime/swiftapi/reactive.rs`, `live.rs` and browser assets support integer expressions and interactive updates. | Structured values, derived data dependency graph, generalized validated payloads, state versions and out-of-order handling. | Partial |
| Forms and clients | `runtime/swiftapi/forms.rs` and `forms.html` support current fields and validation feedback. | Nested form layout and state, schema-aware generated clients, cancellation and error contracts. | Partial |
| Editor | `lsp/main.rs`, `lsp/swift.rs` and `editor/vscode` support diagnostics and local assistance. | Workspace symbol index, resolved references and rename, contextual completion and extension-host verification. | Partial |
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

The focused native Z++ tests compile an application, execute it and check
startup rollback or an HTTP 503. Rust unit tests check partial service
initialization cleanup. `cargo fmt --check`, all-feature Clippy with
`-D warnings`, and `cargo test --locked --workspace --all-features` passed.
The latter skips native tests by design. With `ZPP_LLC` set to the installed
LLVM tool, `cargo test --locked --workspace --features zpp-runtime/sqlite
--test swiftapi_native -- --ignored --test-threads=1` passed all eight native
tests, including single-listener and multi-listener startup rollback and
request dependency failure. Windows execution has not occurred in this
session.

Next engineering operation: design a bounded, application-visible request
stream ABI against `runtime/abi.rs` ownership rules, then implement one
incremental Z++ request consumer and verify fragmented network input and
disconnect cleanup. This remains unfinished. Native async syntax must first
go through the accepted-language approval process in `AGENTS.md`.
