# SwiftAPI integration plan

SourceFile tracks UTF-8 byte spans and editor positions. The lexer and
line-oriented parser already produce imports, named calls and Pratt argument
expressions. The project loader rewrites qualified names before semantic slot
and function resolution. Both CLI and LSP use this loader including overlays.
Reserve a virtual std:SwiftAPI path (illegal as a Windows filename), preserve
existing filesystem modules, and reuse Call nodes. Only route's final name
needs function resolution instead of local resolution. Ordinary modules can
return routes, assemble application lists and construct response records.

Resolve callbacks to numbered functions in HIR. Carry the target through
ownership IR Call, whose arguments are dropped after the call. LLVM passes
the function address directly. Add v1 C symbols alongside ABI 4 without
renumbering builtins. Keep application lists and route descriptors in opaque
Arc values. Requests are borrowed for one synchronous call, compiled function
entry retains parameters and return transfers one reference to the bridge.
Never pass Rust containers by value across the ABI. Null means nothing.
Keep exact arithmetic inside Hydrogen, with an explicit JSON conversion boundary.

Use an optional runtime feature. Axum 0.8 groups Hyper HTTP and Tower
services with routing and extraction. Tokio 1 supports Windows and Linux
sockets and signals. These MIT projects work with stable Rust and the existing
CDylib model. Reuse serde_json (MIT/Apache-2.0). Avoid a separate HTTP parser,
external service or client toolchain. Windows static CRT linking still needs CI.
Consider bundled rusqlite only with optional persistence to isolate C build
requirements. Defer WebSocket and template dependencies until event and
escaping contracts are tested.

First verify native loopback text and shutdown. Then extend extraction,
structured responses and shared OpenAPI metadata. Run synchronous callbacks on bounded blocking workers off the network executor. Arc counts are atomic, iterators use
mutexes and depth is thread-local, but I/O, fatal process exits and live
handle accounting are process-wide. Await splits ownership IR at a suspension. The LLVM backend emits an
entry, a poll switch and a destructor. The future ABI owns live slots,
temporary values and one child. Polling borrows a context for the duration
of the call. Pending saves the continuation and releases its worker.


## Implemented boundaries

The virtual std:SwiftAPI and std:SwiftUI imports resolve qualified operations
and nominal structures without adding reserved words. The semantic call
targets Route, Callback, Serve, Lookup and Store travel through ordinary IR Call nodes.
Only modules using the optional calls emit their external declarations.
All v1 operations use the ABI 4 ownership rule. Each except callback takes a final u32 source line.
Each returns one owned opaque value or null.

| Symbol | Borrowed arguments before line |
| --- | --- |
| hydro_swift_callback_v1 | unary C function pointer only |
| hydro_swift_route_v1 | method, path, C callback address, optional prototype |
| hydro_swift_serve_v1 | route list, Application or Cluster, port, optional shared state |
| hydro_swift_lookup_v1 | record, field name, fallback |
| hydro_swift_store_v1 | StoreOp u32 followed by three handles with unused slots null |

Only the compiler creates callback addresses. Each callback accepts one
borrowed request pointer and returns one owned pointer. The route retains its
prototype. Serve clones route metadata and shares the application state via
Arc. Dispatch retains admission through response delivery and cleanup.
A native poll holds a worker only while running. Async routes and callbacks
use distinct entry symbols. Errors in schema extraction return HTTP
responses before invoking user code. The server remains local-only.

runtime/swiftapi/mod.rs owns route registration. server.rs owns listener lifetime.
request.rs performs admission, instrumentation, extraction and dispatch.
model.rs handles JSON schema and value conversion. docs.rs installs the
embedded explorer and reference. ui.rs traverses nominal component records
with HTML escaping, local link checks and optional browser assets.
store.rs selects a backend. Each SQLite store has a bounded connection pool. The
bundled rusqlite feature (MIT, SQLite public domain) adds a C compiler
requirement to database-enabled runtime builds and avoids a separate
SQLite installation. Both document and typed table storage are available. The versioned
schema table guards incompatible reopens. Explicit upgrade callbacks rewrite rows inside the same transaction as the schema history update.

## Service and browser execution

compiler/swift.rs owns the constructor field lists and named signatures.
lsp/swift.rs reads parsed imports from unsaved documents. contract.rs resolves
nested route metadata before Axum registration. lifecycle.rs checks service
edges and builds application and request caches. Prototypes and factory
references remain immutable. Route descriptors and SQLite stores are boxed
so their metadata does not increase every primitive value to the size of a
router or database connection. Only admitted blocking workers execute per-request
native functions. Startup and shutdown run outside request dispatch.

Tower HTTP handles gzip, request limits and CORS. Tokio utilities stream files.
live.rs uses Axum WebSockets and a watch channel with a maximum of 128 live
connections. Refresh events carry no record data. The browser fetches the
current collection via HTTP. Browser state is scoped by DOM containment
and optionally session storage. The dev supervisor uses ctrlc and ureq
without TLS for loopback-only checks. These two dependencies belong to
the driver. No driver is required to run a built application.

## Expanded runtime boundaries

The compiler follows resolved HIR calls before IR generation.
compiler/swift/graph/effects.rs summarizes registration values per function
and argument context. The bounded worklist revisits callers when a result
changes. graph.rs checks the resulting registrations and uses AST source
spans for unconditional handler field reads. Unknown branches retain only
shared facts. Runtime registration remains authoritative for computed graphs. Each Cluster listener has a distinct registry, pipeline,
watch channel. All listeners bind before any startup hook runs. The shared
scheduler in scheduler.rs limits admission to 32, native execution to four
and incoming stream handlers to three. This reserves a slot for other
callbacks under slow uploads. Response producers also acquire a worker
permit. A blocking closure owns its permits even if the HTTP future drops.
Each compiled invocation has separate LLVM stack slots. Arc values are
immutable except for synchronized cursors, streams and storage handles.
Application caches are published after startup and request caches are local
to dispatch. File primitives synchronize individual calls. The process still
shares external effects and fatal ABI errors.
Network futures can be cancelled independently. Shutdown joins blocking work
before releasing application dependencies in reverse listener order.

input.rs uses the additive hydro_swift_input_v1 ABI and a one-slot channel.
multipart.rs uses bounded header parsing and verifies delimiter suffixes
before extracting each field. It creates no temporary files.
stream.rs uses futures-util (MIT or Apache-2.0) to request the next chunk
when polled. File uploads use base64 0.22 (MIT or Apache-2.0) to keep bytes
representable in the existing text ABI. The transfer adds a copy and
approximately one third to the raw byte count. No Rust layout crosses the ABI.
store/table.rs generates parameterized SQL and binds data separately from
validated identifiers. store/pg.rs uses the optional synchronous postgres
crate (MIT or Apache-2.0) on a dedicated worker with a bounded channel.
Only validated JSON and operation arguments cross the channel. A driver
thread owns its connection and joins on drop. No PostgreSQL client DLL or
server is embedded in the distribution.

layout.rs deduplicates responsive style rules. style.rs validates declarations
in the compiler and runtime. forms.rs and reactive.rs produce escaped markup
and attach their respective browser scripts only when used. Graph operands
refer to earlier definitions so evaluation order is explicit and acyclic.
The browser updates only affected bindings. Server events use ordinary HTTP
routes with separate Hydrogen body and response validation.

---

[Hydrogen language guide](../spec/accepted/language.md) · [SwiftAPI guide](SWIFTAPI.md)
