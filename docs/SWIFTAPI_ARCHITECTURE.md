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
the function address directly. Add v1 C symbols alongside ABI 2 without
renumbering builtins. Keep application lists and route descriptors in opaque
Arc values. Requests are borrowed for one synchronous call, compiled function
entry retains parameters and return transfers one reference to the bridge.
Never pass Rust containers by value across the ABI. Null means nothing.
Keep exact arithmetic inside Z++, with an explicit JSON conversion boundary.

Use an optional runtime feature. Axum 0.8 groups Hyper HTTP and Tower
services with routing and extraction. Tokio 1 supports Windows and Linux
sockets and signals. These MIT projects work with stable Rust and the existing
CDylib model. Reuse serde_json (MIT/Apache-2.0). Avoid a separate HTTP parser,
external service or client toolchain. Windows static CRT linking still needs CI.
Consider bundled rusqlite only with optional persistence to isolate C build
requirements. Defer WebSocket and template dependencies until event and
escaping contracts are tested.

First verify native loopback text and shutdown. Then extend extraction,
structured responses and shared OpenAPI metadata. Keep synchronous callbacks
serialized off the network executor. Arc counts are atomic, iterators use
mutexes and depth is thread-local, but I/O, fatal process exits and live
handle accounting are process-wide. Future await requires resumable IR with
owned live slots, cancellation cleanup and explicit error transitions.
Next address model schemas, scopes, middleware and storage before browser
components, state, tooling, packaging and benchmarks.

## Implemented boundaries

The virtual std:SwiftAPI and std:SwiftUI imports resolve qualified operations
and nominal structures without adding reserved words. The semantic call
targets Route, Serve, Lookup and Store travel through ordinary IR Call nodes.
Only modules using the optional calls emit their external declarations.
All v1 operations use the ABI 2 ownership rule and a final u32 source line.
Each returns one owned opaque value or null.

| Symbol | Borrowed arguments before line |
| --- | --- |
| z_swift_route_v1 | method, path, C callback address, optional prototype |
| z_swift_serve_v1 | route list or Application, port, optional shared state |
| z_swift_lookup_v1 | record, field name, fallback |
| z_swift_store_v1 | StoreOp u32 followed by three handles with unused slots null |

Only the compiler creates callback addresses. Each callback accepts one
borrowed request pointer and returns one owned pointer. The route retains its
prototype. Serve clones route metadata and shares the application state via
Arc. Dispatch owns its slot and worker permits through callback completion.
No native suspend points exist. Errors in schema extraction return HTTP
responses before invoking user code. The server remains local-only.

runtime/swiftapi/mod.rs owns route registration and listener lifetime.
request.rs performs admission, instrumentation, extraction and dispatch.
model.rs handles JSON schema and value conversion. docs.rs installs the
embedded explorer and reference. ui.rs traverses nominal component records
with HTML escaping, local link checks and optional browser assets.
store.rs holds one mutex-protected connection per openStore call. The
bundled rusqlite feature (MIT, SQLite public domain) adds a C compiler
requirement to database-enabled runtime builds and avoids a separate
SQLite installation. It is an optional document store. The versioned
schema table guards incompatible reopens but cannot migrate records yet.
