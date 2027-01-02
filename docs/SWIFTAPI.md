# SwiftAPI for Hydrogen · experimental

Start from [hello.hydro](../examples/swiftapi/hello.hydro). Use an existing Hydrogen checkout
with stable Rust. The development driver is named hydro. Installed Windows
distributions use hydro. Use the matching runtime built below. An older DLL
does not contain the versioned SwiftAPI symbols.

```sh
cargo build --workspace --locked --features hydro-runtime/sqlite
```

Use hydro-runtime/swiftapi instead for HTTP and UI without SQLite. Without
either feature the runtime omits the web stack. Cargo still builds the
compiler's project checks. On Windows x64 use a Visual Studio developer
shell with HYDRO_CLANG pointing to clang.exe as in docs/BUILDING.md. On Linux
x86-64 opt into the experimental development linker with cc on PATH and

```sh
rustup component add llvm-tools-preview
export HYDRO_LLC="$(rustc --print sysroot)/lib/rustlib/x86_64-unknown-linux-gnu/bin/llc"
```

Run from a writable directory. The listener example uses two ports.

```sh
target/debug/hydro new demo --template swiftapi
target/debug/hydro check demo/main.hydro
target/debug/hydro demo/main.hydro
```

Open /docs on the printed loopback address. Send requests from the explorer,
read /redoc for a simple reference or fetch /openapi.json. Stop with Ctrl+C.
Use build demo/main.hydro -o server.exe to keep an executable. Windows builds
stage hydro_runtime.dll with the executable. The Linux development link embeds
the absolute runtime directory and requires libhydro_runtime.so there.
Pages, styles and browser scripts are embedded in the runtime.

## Examples

Replace demo/main.hydro with any of these files. The examples use port 8000 except concurrent_streams.hydro, mixed_input.hydro, multipart.hydro and nested.hydro, which request ephemeral ports.

| Source under examples/swiftapi | What to try |
| --- | --- |
| multipart.hydro | POST multipart fields title, note and attachment to /submit |
| concurrent_streams.hydro | POST /upload with two bytes and GET /ready while the body is paused |
| mixed_input.hydro | Await the first byte and read the second in a synchronous helper |
| hello.hydro | GET / returns a text greeting |
| catalog.hydro | GET /items/42, GET /items/profile and POST /items with {"name":"Desk","quantity":2} |
| products.hydro | POST the same object to /products. Use its id at /products/{id} with GET, PUT or DELETE. GET /products lists up to 100 rows |
| dashboard.hydro | Open / and use the two independent counters. Reload to clear them |
| contracts.hydro | Query /v1/search?page=2 or POST /v1/items with {"title":"Desk","quantity":2} |
| tasks.hydro | Open / to add tasks, change completion and delete tasks. Open a second tab to watch saved rows update |
| contact.hydro | Customize a form. Enter "test" as the message to trigger server validation. The example does not deliver mail |
| nested.hydro | Submit nested profile fields and repeated tags, then preview a record |
| estimate.hydro | Change quantities and use Enter or Calculate delivery. Each quote has separate signals |
| relations.hydro | Create a project, then a task referencing its id. Deleting the project with a task attached returns 409 |
| listeners.hydro | Compare the response and documentation at ports 8000 and 8001 |
| site.hydro | Export two linked pages with a stylesheet using the command below |

The database examples use products.db, tasks.db and board.db relative to
the process working directory. Use a new, dedicated directory for each.
Each database is shared by all visitors. There is no authentication.
Only use trusted programs and local test data.

## Calling convention

The existing Use, Call and Structure syntax suffices. Import "std:SwiftAPI"
as web. Make a list of route values and pass it to serve with a port
(0 requests an ephemeral port). Alternatively pass an Application from web
with title, version, description and the route list. An optional third
serve argument becomes request.state for every handler. A module can export
a function that constructs a route to one of its local handlers.

- route takes uppercase literal method, literal path, bare local function
  name and optional body prototype. The handler takes one request. Supported
  methods are GET, POST, PUT, PATCH, DELETE, HEAD and OPTIONS. Axum gives
  static paths priority. Use /items/{name} for text and /items/{id:int}
  for signed 64-bit integers. Paths allow ASCII alphanumerics, hyphen,
  underscore, period and tilde in static segments. The documentation paths and /_swift/live are reserved. Static checks follow named routes, groups and service references through resolved helpers and imported modules.
  The compiler diagnoses duplicate patterns, missing services, dependency cycles
  and certain unconditional reads of absent path fields. Computed routes and
  unresolved registrations rely on startup validation.
- Read fields method, path, url (request target), params, headers, query,
  cookies, body and state with ordinary field expressions. Header keys are lowercase.
  Query values are text unless Endpoint declares a query model. Use `call lookup from web with field query of request, "page", "1"`
  for potentially absent fields. Empty strings stay empty. Direct reads of
  missing fields are fatal in ABI 4. Use lookup for untrusted optional input.
- A body prototype is a sample, not a default. Text, Boolean, integral
  numbers, fractional numbers, nested records and one-element lists describe
  the expected shape. Unwrapped properties are required. Extra properties fail.
  Integer JSON values use signed 64-bit range. Fractional values cross JSON
  through binary64 with possible rounding. No body prototype means no body
  extraction. Axum's JSON extractor enforces its 2 MiB default, JSON media
  type and one read. The body read times out after 15 seconds.
- Return text for plain text, nothing for 204, or records, lists, numeric
  and Boolean data for JSON. A Response from web accepts a numeric status
  and body. Unsupported output yields 500. Dynamic response shapes and
  custom statuses are not inferred in OpenAPI. The explorer supports path and query
  parameters, JSON, binary uploads and URL-encoded form bodies. Use body models with POST, PUT or PATCH.
- openStore takes a filename and prototype. Pass the resulting handle as
  application state. insert takes store and value, fetch and remove take
  store and id, replace takes store, id and value. entries takes the store
  and lists the first 100 rows in id order. These calls return Response
  records with status and body. Stored entries contain id and value.
  SQLite uses parameter binding and a transactional schema check.
  Use Migration for SQLite documents and named tables on either backend.
- SwiftUI uses ordinary records from "std:SwiftUI". Page takes title and
  children. Card and Grid take children. Heading and Text take text. Link
  takes label and a local path. Counter takes label and integer. Collection
  takes a local endpoint and flat record prototype with Boolean, text or
  integer fields. It expects the entries, insert, replace and remove HTTP
  conventions demonstrated in tasks.hydro. The list loads in the browser.
  Only interactive pages include hydration scripts. Counters are page-local.
  A form submission updates the affected row after the server confirms it.
- X-Request-Id and Server-Timing are generated per response. Set HYDRO_SWIFT_LOG
  to enable JSON request summaries on stderr. Across one server or cluster, up to 32 requests enter
  extraction and dispatch. Four callbacks or native polls can run concurrently
  on Tokio blocking workers. At most three synchronous incoming stream handlers
  can occupy these slots. Pending asynchronous reads retain admission and
  release their workers. Excess admission or synchronous stream demand receives 503.
  The server budgets 256 socket permits including pending accepts. Dropping
  queued work releases capacity. Running native code retains admission until
  it returns and cannot be preempted.
  Network shutdown drains for up to 30 seconds by default, then closes
  remaining connections. Runtime type errors can still
  terminate the whole process.

See [architecture](SWIFTAPI_ARCHITECTURE.md) and [progress](SWIFTAPI_PROGRESS.md).

## Development workflow

From a generated project directory, use the following commands. Each accepts
an optional source path and otherwise uses main.hydro. Each **executes the native
application**, including file operations and startup hooks. Use trusted
projects and disposable databases when testing. Only check is compile-only.

| Command | Behavior |
| --- | --- |
| `hydro run` | Run the entry point |
| `hydro dev` | Watch .hydro file timestamps under the entry directory. Rebuild before replacing the current server |
| `hydro test` | Start on an ephemeral loopback port and check GET paths, status and optional text in tests.json next to the source |
| `hydro client-types` | Print TypeScript declarations for the generated ES module |
| `hydro client` | Print a JavaScript module generated from the running server contract |
| `hydro docs` | Print the server's OpenAPI document as JSON |
| `hydro export` | Print HTML from GET /. Live collections, forms and event endpoints are excluded. Linked pages and backend routes are separate |

Dev skips hidden directories, target, node_modules and symlinks. A build
error leaves the old process running. A failed launch after a successful build
leaves the watcher running. In-memory state resets after each restart. The
supervisor allows five seconds before forcibly stopping its child.

## Generated HTTP client

Run `hydro client examples/swiftapi/contracts.hydro > client.mjs` to build the
application and retrieve its effective OpenAPI document. Generation executes
startup hooks. Use a trusted project. The generated ES module exports the
contract, createClient and SwiftAPIError. It requires a browser or a Node
runtime with fetch, Blob and FormData.

```js
import { createClient } from "./client.mjs"
const request = createClient("http://127.0.0.1:8000")
const result = await request("GET", "/v1/search", {query: {page: 2}})
```

Use the documented path template and supply params, query, body, contentType,
signal, timeoutMs and maxResponseBytes as needed. The client validates schema-visible input
and declared JSON output. It accepts safe JavaScript integers, JSON values,
URL-encoded scalar fields, multipart fields and binary Blob or Uint8Array
values. The default deadline is 12 seconds. HTTP errors include status and
decoded detail. Other error kinds include validation, cancelled, timeout,
decode and transport. Server-only predicates still run on the server.
Where an output prototype is absent, decoding follows the response media
type. The client buffers responses. Set maxResponseBytes to a positive
safe integer to cancel a response when the decoded bytes exceed that limit.
The limit covers error bodies too. Invalid JSON and output schema mismatches
raise decode errors with the HTTP status. Regenerate after contract changes.

For MultipartStream, use a record of named string, Blob or Uint8Array
parts. The client checks the UTF-8 or binary byte count against the
declared part and total limits. The server also counts multipart framing.
Null optional form fields are omitted from multipart and URL-encoded bodies.
Run `hydro client-types examples/swiftapi/contracts.hydro > client.d.mts` next to
client.mjs for TypeScript overloads. The declarations describe methods,
path and query parameters, required bodies, media types and known outputs.
Dynamic responses are typed as unknown.

## Contracts and grouping

The [contracts example](../examples/swiftapi/contracts.hydro) binds actual
functions to the following records. Use `new Name from web with ...` with
the fields in the listed order.

| Record | Fields and behavior |
| --- | --- |
| Cluster | Primary application or route list and a list of Listener records. Use as the first argument to serve |
| Listener | Secondary application or route list, port and independent state. All listeners bind before startup and share the callback and admission limits |
| Layer | Route, group or route list and a Middleware record. Application layers wrap route layers. Only entered layers unwind in reverse order |
| Group | Prefix, documentation tag and routes. Prefixes start with / and omit the final slash |
| Endpoint | Route, query prototype or nothing, JSON response prototype or nothing, 2xx status and summary |
| With | Route or group and list of service names |
| Optional | Inner prototype. Missing and explicit null become nothing |
| Default | Inner prototype and validated fallback for missing fields |
| Bounds | Text, number or list prototype plus inclusive integer bounds. For text these count Unicode scalar values |
| Choice | Nonempty list of allowed text values |
| Dictionary | Value prototype for arbitrary JSON keys. Read with lookup |
| Validate | Inner prototype, unary predicate callback and error message. A false result gives 422 for request data. Any other non-Boolean result is a server error |
| Coerce | Integer, decimal or Boolean prototype. Also accepts text containing a JSON number or Boolean. For example "7" becomes 7. Wrap it inside Bounds or Validate |
| Upload | Maximum bytes. Top-level request prototype for application/octet-stream or a single multipart file named file. Returns filename, contentType, size and base64. Raw bodies have an empty filename |
| IncomingStream | Chunk byte limit and total byte limit. Use as a route body prototype to pass an opaque, single-use incoming body to the handler without buffering the whole request |
| Form | Flat record prototype for URL-encoded or multipart bodies. Multipart accepts UTF-8 fields and Upload fields with their own byte limits |
| Html | Trusted HTML markup. Use SwiftUI components to escape user data |
| Redirect | Local absolute path. Returns 303 |
| Headers | Body and list of Header records, each with name and value. Set-Cookie appends. Other names replace. Invalid values and framing headers produce 500 |
| Stream | Content type and producer callback. A zero-based index requests each nonempty text or BinaryChunk value up to 16 MiB. Return nothing for EOF |
| BinaryChunk | Base64 text for one binary stream chunk. The runtime decodes it before sending bytes |
| OnStream | Route or group and callback receiving complete, cancelled or error. Tracks the producer lifecycle, without confirming remote receipt |
| Asset | Filename under HYDRO_SWIFT_ASSETS. Inline CSS, PNG, JPEG, WebP, AVIF, GIF, ICO or WOFF, WOFF2 and TTF. Shared cache lifetime is one hour |
| Download | Single filename under HYDRO_SWIFT_ASSETS. Streams a regular file as an attachment |

Query and form fields convert according to the declared scalar type. JSON
values use strict types unless a field opts into Coerce. Unknown fields fail validation. Optional query fields
can distinguish absent from empty text. A bad request model yields 422 with
a location. A mismatched successful response yields a generic 500. Explicit
error responses bypass the success model. Avoid putting body models on GET or
HEAD because the browser fetch API cannot send those bodies.

## Incoming request streams

[incoming_stream.hydro](../examples/swiftapi/incoming_stream.hydro) is a compiled Hydrogen
byte-count and checksum application. Declare `new IncomingStream from web with
chunkBytes, totalBytes` as the fourth argument to `call route from web`. The
handler receives the stream at `field body of request`. This is exclusive of
JSON, form and upload extraction for that route. Existing buffered routes keep
their previous extraction behavior and `HYDRO_SWIFT_BODY_BYTES` limit.

`call readChunk from web with stream` returns a Hydrogen result. A successful
result contains opaque bytes or `nothing` at normal end of body. A failed
result contains an error whose message identifies interruption, timeout or
size failure. `call byteLength from web with bytes` and `call byteAt from web
with bytes, index` also return results. Byte indexes start at zero and return
integers from 0 to 255. `call cancelStream from web with stream` aborts the
producer and returns success. Check results with `succeeded` before `unwrap`.
No implicit UTF-8 conversion occurs. Bytes have value equality and are
released through ordinary Hydrogen value ownership.

`call decodeUtf8 from web with bytes` returns a result containing strict UTF-8
text and leaves the bytes usable. `call readTextChunk from web with stream`
returns nonempty text, `nothing` at clean EOF or a `STREAM` error. It carries
up to three bytes across reads to complete a scalar. Both preserve a leading
BOM and embedded zero. Malformed or incomplete UTF-8 fails. The first read
selects binary or text mode for the handle. Mixing modes fails without consuming
input. These operations use `hydro_swift_input_v2`.

The additive `hydro_swift_input_v1` native symbol borrows its arguments and returns
one owned runtime value. The stream handle retains a one-slot channel and its
body producer. The producer splits received data into chunks no larger than
`chunkBytes`, up to 16 KiB. A blocked Hydrogen read runs on a blocking
callback worker; the Tokio network thread stays available. The producer waits
when the channel is full. The declared total limit may be up to 1 GiB. A 15
second interval waiting for body data fails the stream. A separate 60 second
deadline covers the entire body pump, including backpressure. These limits
apply to input delivery. The separate request deadline also covers waiting
for a worker and constructing the response. It wakes blocked input readers
and cancels pending jobs. Running synchronous computation retains capacity
until it returns. The deadline does not cover subsequent response streaming.
Dropping or cancelling the
handle aborts the producer. HTTP framing and transport may temporarily hold
an additional frame; no process-wide constant-memory claim is made.

The producer reserves the queue slot before polling another frame. Normal
EOF, cancellation and failure remain stable on repeated reads. The STREAM
error message distinguishes recognized disconnects, malformed framing, size
violations, transport failures, inactivity, deadline and shutdown. If the
transport does not supply a specific cause, the runtime reports a generic
transport failure. Shutdown closes admission and wakes blocked readers.

## Native asynchronous functions

[async_input.hydro](../examples/swiftapi/async_input.hydro) uses `Async function`
handlers and services. `await (call readChunkAsync from web with stream)`
returns the same result as readChunk for IncomingStream. An awaited call to
an async function returns its ordinary value, preserving result wrappers.
Await requires an immediate async call in an async body. The compiler rejects
unawaited calls and awaiting synchronous expressions. Ordinary functions
can still be called from async bodies and can block their current worker.
The mixed_input.hydro example awaits the first byte and calls a synchronous
helper for the second. Blocking input in an async route shares the three
reader slots with synchronous routes. A buffered read needs no slot.
If a read must wait and all slots are occupied, the stream ends with
a STREAM failure. The example maps that failure to HTTP 503.

The compiler emits an entry, poll and destruction routine for each async
function. A suspension saves its continuation, owned operands and live
locals. The runtime polls one child at a time. A pending read registers the
channel waker. A notification schedules a new poll on a bounded worker.
Cancellation drops the child before its parent and releases initialized
slots in reverse order. Running native code cooperates at poll boundaries.
The callback and route integrations use separate versioned imports.
Validators and migration callbacks require synchronous functions.

## Multipart extraction

Form and Upload parse multipart bodies incrementally before dispatch.
The parser distinguishes a complete boundary from a similar byte sequence
in a file. The configured total body limit still applies. Boundaries are
1–70 ASCII bytes. Each part has at most 8 KiB of headers and 32 header
entries. A request can have up to 64 text fields and 16 files. Text fields
share a 1 MiB limit. Upload fields enforce their own declared limits.
Invalid framing returns 400 and oversized input returns 413. File names
and media types are untrusted metadata. No temporary files are created.

The current records materialize completed fields and base64 file values
before calling the handler. This can retain the full validated form, with
additional allocations for encoding, validation and the response.

[stream_parts.hydro](../examples/swiftapi/stream_parts.hydro) uses `new MultipartStream
from web with chunkBytes, totalBytes, partBytes` as a route body prototype.
The chunk and total limits follow IncomingStream. Each part may contain up
to 16 MiB within the total limit. The framing, header, count and aggregate
text limits above also apply. The route advertises multipart/form-data and
the three limits in OpenAPI.

`call nextPart from web with stream` returns a result containing a record
with name, filename, contentType and part, or nothing at the end. Missing
filenames are nothing. Read the part with `readChunk` until it yields nothing
before calling nextPart again. An early call fails without advancing. Old
handles cannot consume a later part. An empty part has metadata and no chunks.
Cancelling either handle aborts the body. Framing and limit errors persist.
Already queued chunks precede a producer failure. Explicit cancellation
discards pending delivery.
The pump reserves one channel slot before reading more data. The request
uses the same reader admission and deadlines as IncomingStream.

## Lifecycle, services and middleware

Use `call callback from web with functionName` for a one-argument compiled
function. Add the following records to the top-level application list.

- Service takes name, scope, dependency names, factory callback and release
  callback or nothing. Use application for initialization before startup,
  request for one cached instance per request, or transient for one per
  resolution. Factories read their declared inputs from field services of
  their context. They also receive application state. Release receives the
  resource itself. Application services may use only application services.
- Override takes the name of an earlier service, replacement factory and
  replacement release callback. It retains the original scope and dependencies.
- Lifecycle takes startup and shutdown callbacks or nothing. Hooks receive
  application state and application services. Shutdown runs in reverse order.
  A startup callback may return `new Failure from web with "reason"` to abort
  startup. Completed startup hooks run their shutdown callbacks in reverse
  order and acquired application services are released.
- Middleware takes before and after callbacks or nothing. After extraction
  and dependency resolution, before receives the request in registration
  order. Return nothing to proceed or a response to stop. Entered layers
  receive the result in reverse order and must return the resulting value.
  Streaming bodies are sent later. Extraction failures bypass these callbacks.

The runtime checks the dependency graph before binding. Dependency paths
may have at most 32 services. Each startup or request resolution allows
1,024 lookups, including repeated transient dependencies and cache hits.
Exceeding this limit triggers the ordinary failure and rollback path. Request resources
release in reverse creation order after response construction or after the
response producer and its notification finish. Disconnects
can cancel input delivery. Independent requests may interleave. Each file
read or write is synchronized within the process. A sequence of operations
on a shared file is not atomic. Use database transactions for related writes.
Application release follows shutdown hooks.
Fatal ABI errors can terminate the process without cleanup.
Service factories may return `new Failure from web with "reason"`. A failed
factory is not cached. Application startup aborts and releases previously
acquired services. A request-scoped failure returns HTTP 503 without running
the route handler and releases previously acquired request services. This
explicit result is for service factories and startup callbacks; it is not a
general exception mechanism.

| Variable | Effect |
| --- | --- |
| HYDRO_SWIFT_PORT | Override the declared port, including zero for an ephemeral port |
| HYDRO_SWIFT_REQUEST_SECONDS | Admission through response construction, 1–3600 seconds, default 90. A queued or running request can return 504. Buffered extraction deadlines return 408 |
| HYDRO_SWIFT_DRAIN_SECONDS | Network drain deadline from 1 to 3600 seconds. Native workers still join before cleanup |
| HYDRO_SWIFT_BODY_BYTES | Body limit from 1 byte to 16 MiB |
| HYDRO_SWIFT_ORIGIN | Allow a single HTTP or HTTPS browser origin |
| HYDRO_SWIFT_GZIP | Presence enables negotiated gzip compression |
| HYDRO_SWIFT_LOG | Presence enables JSON method, status, timing and request ID logs |
| HYDRO_SWIFT_ASSETS | Trusted directory of regular files for Asset and Download responses |

The server buffers binary data up to the smaller of the route and application
limits. Base64 expands its size. Treat upload metadata as untrusted. The
stream producer receives only its index. The request cache stays alive while
the producer runs. A dropped stream stops future polls. Cleanup uses two
separate worker permits and reports release failures. Keep predicates deterministic and
side-effect free because they can also run on defaults and stored values.

## SQLite changes

Use insertBatch with a store and 1–1000 values for an atomic insert. Use
pageAfter with store, last ID and limit (1–1000) for ordered reads. To upgrade
a store, supply a Migration record instead of the prototype to openStore.
It takes the next integer version, previous prototype, new prototype and
a callback transforming each prior record. The version must advance by one.
Validation failure rolls back the row updates and schema change together.
Reopening an already applied version skips its callback. Back up real data
first and use one writer during migrations. Only database changes participate
in rollback. Keep upgrade functions free of external side effects.

## SwiftUI components

[dashboard.hydro](../examples/swiftapi/dashboard.hydro) demonstrates the display
records. Each accepts its children as a list where applicable.

- Row, Column and Navigation group controls. Columns takes desktop, tablet
  and mobile column counts (1–12), gap in pixels (0–128), then children.
- Progress takes a label and an integer percentage. Report takes a title
  and Metric records with label, category, unsigned integer value and details.
  Reports include a table, meters, debounced search, filter and modal dialog.
- ThemeSwitch cycles system, dark and light. State takes a session key, an
  initial integer and children. An empty key gives page-local state. Other
  keys use tab session storage scoped to the path. Display takes a label
  and reads the closest enclosing State. Adjust takes a button label, integer
  delta and one of primary, secondary, outlined, subtle, destructive or text.
- Collection derives basic input bounds, defaults and choices from a flat
  model. Server-side validation remains authoritative. Each browser subscribes
  to /_swift/live. Successful HTTP mutations trigger a coalesced notification.
  Clients refetch the collection, reconcile rows by ID and retain controls and focus across reordering. This is shared
  data. External database edits do not send notifications. The built-in
  entries endpoint still returns the first 100 rows.

The editor uses the standard module registry for completion, hover and basic
signatures. The language server uses compiler bindings for local variables, parameters,
functions and structures. Definition, references and rename follow imported
functions and exports. Rename rechecks affected projects for conflicts and
changed bindings. Completion includes visible variables, functions and
structures, with partial expression recovery. Workspace discovery is bounded
to 256 source paths and 8,192 directory entries per root. Invalid projects
can lack indexed references. File events invalidate cached projects.

## Conditional updates

The task board opens an SQLite document store with `new Versioned from web
with model`. This adds a revision column to an existing store in the schema
transaction. Each entry carries a quoted revision token. Pass `new Revision
from web with id, token` to replace or remove. The board sends that token
as If-Match. SQLite checks the ID and revision in the same write statement.
A missing token returns 428, malformed input returns 422 and a stale or
deleted record returns 412. The browser refreshes after a conflict. A
trigger invalidates tokens when a legacy client changes a record. The
versioned contract applies to SQLite documents. Other collections retain
their existing API. A repeated create request can insert another record.

## Named tables and PostgreSQL

[relations.hydro](../examples/swiftapi/relations.hydro) passes a Table to openStore.
Table takes a name, record prototype and list of Reference records. Each
Reference takes an integer field name and a target table name. Open the
target first in the same SQLite file. IDs are generated. Each table supports
1–50 scalar fields, including optional values. Names begin with an ASCII
letter and contain up to 63 letters, digits and underscores. SQLite table
names are prefixed with hydro_. Column names must be distinct ignoring case.
The id column is reserved. A constraint conflict returns 409. The ordinary
CRUD and batch operations work with these stores. Nested records belong in
document stores. Named tables require a matching schema on reopen.
The runtime checks SQLite's stored CREATE TABLE definition, referenced table
existence and unexpected indexes or triggers. An immediate transaction
records version one in swift_table_history after validating the schema.
Existing tables receive this baseline on their first successful reopen.
Use Migration with the previous Table, updated Table and a unary upgrade
callback to append nullable columns in schema order. Existing fields and
references must match. The callback receives the previous record and must
return a valid updated record preserving all prior values. The table must
exist and the version must advance by one. A successful replay verifies
both history entries and skips the callback. SQLite commits the schema,
rows and history together. See table_migration.hydro.

SQLite allows 32 live connections per process, including idle connections.
Each file-backed handle starts with one and can lease up to four under
contention. Private memory, temporary and URI databases keep a single
connection. Opening beyond the process limit fails through openStore.
Acquisition waits up to five seconds. SQLite has a separate five-second
busy timeout. Contention returns 503. A transaction retains its connection
through commit or rollback. The pool checks idle connections on checkout,
retires surplus connections idle for 30 seconds on the next acquisition,
and closes them when the store drops. Unix checks file identity and rejects
a replaced database. Reopen the store after replacing a database file.

### Structured queries

The relations.hydro example serves GET /tasks/by-title/{title}. It uses
`call query from web with store, search` where search is a Query record
with columns, filter, order, limit, offset and join. The operation returns
a Response containing projected Row records. It supports named tables on
both backends and PostgreSQL collections with flat scalar record models.
SQLite document stores return 422 for this operation.

- Columns are a nonempty list of distinct names including id if needed.
- Filter is nothing, a Compare with column, operation and value, or a
  Combine with and or or and a nonempty predicate list. Compare accepts
  equal, notEqual, less, atMost, greater and atLeast. Boolean comparisons
  use equality only. Comparing with nothing uses SQL null checks.
- Order is a list of Order records with column and ascending or descending.
  The primary ID breaks ties. Limit is 1–1000 and offset is 0–1,000,000.
- Named tables accept nothing, one Join or a list of up to eight Join records.
  Each step follows a declared reference from the preceding table. Use
  the field name for a parent and table.field for a reverse relationship.
  Each step takes left or inner. Prefix projected fields with parent_ or
  child_ for each step. A left join preserves missing rows as nothing.
  Reverse joins return one row per match. Ambiguous names fail validation.
  The relations.hydro example includes /projects/tasks and /tasks/1/siblings.

The runtime validates names against table metadata, binds values and
pagination separately, checks physical foreign keys and performs all
relationship loading in one SELECT. Metadata checks scale with the number
of edges. Joined IDs break ties after the base ID. Each list has
at most 64 items. Predicates are limited to 128 nodes and depth 16. Input
and result text each have an aggregate 16 MiB limit.

PostgreSQL JSONB collections use scalar extraction and typed comparisons
within the selected collection. Their join argument must be nothing. The id name is
reserved for the generated identifier. SQL null ordering and collation
follow the backend. The [offers example](../examples/swiftapi/postgres_query.hydro)
filters by title, stock and availability and projects an optional category.

For local PostgreSQL build with the optional feature.

```sh
cargo build --workspace --locked --features hydro-runtime/postgres
export HYDRO_SWIFT_POSTGRES="host=/var/run/postgresql dbname=swiftapp"
```

Use a database you control. In products.hydro replace "products.db" with
"postgres:products". Only a Unix socket or numeric loopback address is
supported. This driver uses no TLS. It creates swift_models, swift_documents
and a lookup index. Each named JSONB collection stores one schema and uses
the same operations as SQLite document stores. IDs share one sequence.
Each PostgreSQL collection starts with one worker and can grow to four.
The process limit is 32 workers. Each worker owns its connection and runs
one operation at a time. Pool waits are bounded to five seconds. Connections
are checked before dispatch and replaced after a disconnect. Reconnection
checks the stored schema. A failed operation is never replayed automatically.
The SQLite feature alone
does not link the PostgreSQL driver. Document migrations require SQLite.

For PostgreSQL named tables, pass a Table to openStore with a matching path
such as "postgres:projects" for "projects". Use lowercase table names up to
59 bytes and open references first. The runtime creates typed columns and
foreign keys, records the model in swift_relations and checks column types,
nullability and keys on reopen. Each table has its own ID sequence. Failed
inserts can consume IDs. Named tables use the same relationship paths as
SQLite. The PostgreSQL feature supports both storage models.

Named PostgreSQL tables accept the same additive Migration as SQLite.
Use "postgres:tasks" in table_migration.hydro after creating the original
table. A transaction-scoped advisory lock serializes startup. Existing
tables receive a version-one baseline on first validated open. Each
upgrade checks the prior model, reads one row at a time, validates the
callback result and writes only the new fields. The schema, values and
swift_relation_history commit together. Replay checks both versions.
Reopening checks keys, nullability, defaults and unexpected indexes,
triggers and constraints. Reopen existing handles after an upgrade.

## Responsive styles and static sites

Box takes lists of styles and children. Each Style takes a CSS property,
a single value and a screen name. Use all for the base rule, tablet at
60 rem and below, and mobile at 40 rem and below. Rules cascade in that
order. Identical declaration lists share one class. Use widths, heights,
padding, margins, gaps, grid tracks, flex alignment, positioning, colors,
gradients, shadows, transitions and transforms. The
[shared validator](../runtime/swiftapi/style.rs) lists accepted properties
and length units. The browser interprets complex values. Use a Stylesheet
with a local path for trusted custom CSS, including font declarations.
Image takes a local path and alternative text. Serve these files from
explicit routes using Asset. Assets are never directory listings.

```sh
export HYDRO_SWIFT_ASSETS="$PWD/examples/swiftapi/assets"
target/debug/hydro export-site examples/swiftapi/site.hydro examples/swiftapi/paths.json public
```

The output directory must be new. The JSON manifest lists every local GET
path to export, including /. Pages become index.html in their corresponding
directories unless the path ends in .html. Images, fonts and styles retain
their paths. Serve the directory at the root of a static host. The exporter
starts the native program and checks content types. It rejects dynamic forms,
collections and Event bindings. It does not crawl links or package API routes.

## Forms, expressions and event handlers

[contact.hydro](../examples/swiftapi/contact.hydro) uses SubmitForm with a local
POST endpoint, record prototype, ordered Field list, button text and
success message. Field takes the model key, label, placeholder, hint and
control. Use auto, email, tel, date, textarea or radio for a choice.
Use dotted keys for nested record leaves. Lists of scalar values render
repeatable controls, with up to 100 entries and the declared bounds.
The roster.hydro example uses repeated records with dotted field names such as
people.name. Each row has independent controls and validation feedback.
A list inside another repeated group is unsupported. Wrap an optional
scalar Field in When with a Boolean field name and the Field record.
The control is visible and submitted only when the Boolean is checked.
The server still validates the complete model. Errors
use the returned field path and list index. Controls reference their hints
and validation messages. The server must validate
the same prototype independently. A 422 field error preserves the inputs
and focuses the affected field. A successful submission resets the form.

[estimate.hydro](../examples/swiftapi/estimate.hydro) shows a reusable Reactive
component. Give it an ordered definition list and a child list. Signal takes
a name and an initial value. It supports integers, text, Booleans and
JSON-compatible records and lists. Read displays structured values as JSON.
Edit supports integer, text and Boolean signals. A structured event response
must match the initial shape, including list length. Nested numeric values
use browser JSON precision. Derived takes name, left name, operation
(plus, minus or times) and right name. Dependencies must precede their
consumers. Each instance owns its graph. Names use ASCII letters, digits
and underscores. Edit binds a label and input to a writable signal.
Read renders a labeled output. Both take signal name followed by label.
The server renders initial values. Browser changes recompute dependent
expressions using signed 64-bit range checks.

Read and Edit accept dotted paths such as profile.name and aliases.1.
List indices start at zero. Nested edits copy the containing value and
validate its shape before updating dependent outputs. Derived also accepts
choose with a Boolean left signal and a two-element list of signal names
for true and false. Both choices must have the same value shape. The
selected value follows the active branch. A graph accepts up to 256
definitions. The nested.hydro example demonstrates both operations.

Event takes source signal, button label, event, local POST path and target
signal. Click creates a button. Use lowercase click, enter, load, input,
change, focus or blur. Input waits 200 ms after editing. The browser sends
a JSON record with event and value. The response must match the target
signal. Integer events require safe integers. Bind
the server endpoint to an Interaction record and the expected output, as in
the example. Local source and target versions prevent a superseded response from
overwriting newer input. This does not coordinate writes between clients. Browser
requests time out after 12 seconds. A cancelled request may already have
executed on the server. Use idempotent handlers for frequent updates.

### Shared signals

[shared.hydro](../examples/swiftapi/shared.hydro) uses a versioned SQLite entry
for authoritative stock. Shared takes a name, the Entry and a local GET
endpoint for the same record. Read can display its fields. On connection,
reconnection and live invalidation, the browser fetches the current entry.
It checks identity, shape and revision before applying a newer snapshot.

Publish takes a writable draft signal, a button label and the Shared name.
Start the draft with the entry value. The button sends the draft as JSON
to the same endpoint with PUT and If-Match. The application must validate
the body, select the record and enforce the version with Revision. It
returns the updated Entry. A newer snapshot updates a clean draft. An
edited draft retains its original revision and values until the user
chooses Use current value. There is no automatic retry of a stale write.
The shared example requires one existing record and a fixed value shape.

## Relocatable application bundles

```sh
target/debug/hydro bundle examples/swiftapi/site.hydro site-bundle examples/swiftapi/assets
```

Choose a new directory. The bundle contains app on Linux or app.exe on
Windows and the matching runtime library. The optional third path supplies
a flat directory of regular, non-hidden assets. All files in that directory
are copied. Include only public files and distribute the complete folder.
Linux bundles use the executable directory as their runtime library path.
Ordinary Linux build outputs retain their development runtime path. Asset
and Download read from the assets folder beside the executable when
HYDRO_SWIFT_ASSETS is unset. The environment setting takes precedence.
Databases and other state are not copied. The target machine still needs
a compatible operating system, architecture and system libraries.

---

[Hydrogen language guide](../spec/accepted/language.md) · [SwiftAPI implementation status](SWIFTAPI_ADVANCED_STATUS.md)
