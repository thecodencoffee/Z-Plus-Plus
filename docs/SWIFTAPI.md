# SwiftAPI for Z++ · experimental

Start from [hello.z](../examples/swiftapi/hello.z). Use an existing Z++ checkout
with stable Rust. The development driver is named zpp-driver. Installed Windows
distributions use z++. Use the matching runtime built below. An older DLL
does not contain the versioned SwiftAPI symbols.

```sh
cargo build --workspace --locked --features zpp-runtime/sqlite
```

Use zpp-runtime/swiftapi instead for HTTP and UI without SQLite. Without
either feature the runtime omits the web stack. Cargo still builds the
compiler's project checks. On Windows x64 use a Visual Studio developer
shell with ZPP_CLANG pointing to clang.exe as in docs/BUILDING.md. On Linux
x86-64 opt into the experimental development linker with cc on PATH and

```sh
rustup component add llvm-tools-preview
export ZPP_LLC="$(rustc --print sysroot)/lib/rustlib/x86_64-unknown-linux-gnu/bin/llc"
```

Run one application at a time from a writable directory.

```sh
target/debug/zpp-driver new demo --template swiftapi
target/debug/zpp-driver check demo/main.z
target/debug/zpp-driver demo/main.z
```

Open /docs on the printed loopback address. Send requests from the explorer,
read /redoc for a simple reference or fetch /openapi.json. Stop with Ctrl+C.
Use build demo/main.z -o server.exe to keep an executable. Windows builds
stage zpp_runtime.dll with the executable. The Linux development link embeds
the absolute runtime directory and requires libzpp_runtime.so there.
Pages, styles and browser scripts are embedded in the runtime.

## Examples

Replace demo/main.z with any of these files. The examples use port 8000.

| Source under examples/swiftapi | What to try |
| --- | --- |
| hello.z | GET / returns a text greeting |
| catalog.z | GET /items/42, GET /items/profile and POST /items with {"name":"Desk","quantity":2} |
| products.z | POST the same object to /products. Use its id at /products/{id} with GET, PUT or DELETE. GET /products lists up to 100 rows |
| dashboard.z | Open / and use the two independent counters. Reload to clear them |
| contracts.z | Query /v1/search?page=2 or POST /v1/items with {"title":"Desk","quantity":2} |
| tasks.z | Open / to add tasks, change completion and delete tasks. Open a second tab to watch saved rows update |

The last two database examples use products.db and tasks.db relative to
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
  underscore, period and tilde in static segments. The documentation paths and /_swift/live are reserved. Direct list literals check duplicate method patterns
  during compilation. Composed lists are checked before binding.
- Read fields method, path, url (request target), params, headers, query,
  cookies, body and state with ordinary field expressions. Header keys are lowercase.
  Query values are text unless Endpoint declares a query model. Use `call lookup from web with field query of request, "page", "1"`
  for potentially absent fields. Empty strings stay empty. Direct reads of
  missing fields are fatal in ABI 2. Use lookup for untrusted optional input.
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
  parameters, JSON and URL-encoded form bodies. Use body models with POST, PUT or PATCH.
- openStore takes a filename and prototype. Pass the resulting handle as
  application state. insert takes store and value, fetch and remove take
  store and id, replace takes store, id and value. entries takes the store
  and lists the first 100 rows in id order. These calls return Response
  records with status and body. Stored entries contain id and value.
  SQLite uses parameter binding and a transactional schema check.
  A changed schema requires an explicit Migration.
- SwiftUI uses ordinary records from "std:SwiftUI". Page takes title and
  children. Card and Grid take children. Heading and Text take text. Link
  takes label and a local path. Counter takes label and integer. Collection
  takes a local endpoint and flat record prototype with Boolean, text or
  integer fields. It expects the entries, insert, replace and remove HTTP
  conventions demonstrated in tasks.z. The list loads in the browser.
  Only interactive pages include hydration scripts. Counters are page-local.
  A form submission updates the affected row after the server confirms it.
- X-Request-Id and Server-Timing are generated per response. Set ZPP_SWIFT_LOG
  to enable JSON request summaries on stderr. Up to 32 requests can enter
  extraction and dispatch per application. Excess work receives 503.
  One Z++ callback runs at a time on Tokio blocking workers. Dropping a
  queued request releases capacity. Running native code cannot be preempted.
  Network shutdown drains for up to 30 seconds by default. Runtime type errors can still
  terminate the whole process.

See [architecture](SWIFTAPI_ARCHITECTURE.md) and [progress](SWIFTAPI_PROGRESS.md).

## Development workflow

From a generated project directory, use the following commands. Each accepts
an optional source path and otherwise uses main.z. Each **executes the native
application**, including file operations and startup hooks. Use trusted
projects and disposable databases when testing. Only check is compile-only.

| Command | Behavior |
| --- | --- |
| `z++ run` | Run the entry point |
| `z++ dev` | Watch .z file timestamps under the entry directory. Rebuild before replacing the current server |
| `z++ test` | Start on an ephemeral loopback port and check GET paths, status and optional text in tests.json next to the source |
| `z++ docs` | Print the server's OpenAPI document as JSON |
| `z++ export` | Print HTML from GET /. Live collections are excluded. Linked pages and backend routes are separate |

Dev skips hidden directories, target, node_modules and symlinks. A build
error leaves the old process running. A failed launch after a successful build
leaves the watcher running. In-memory state resets after each restart. The
supervisor allows five seconds before forcibly stopping its child.

## Contracts and grouping

The [contracts example](../examples/swiftapi/contracts.z) binds actual
functions to the following records. Use `new Name from web with ...` with
the fields in the listed order.

| Record | Fields and behavior |
| --- | --- |
| Group | Prefix, documentation tag and routes. Prefixes start with / and omit the final slash |
| Endpoint | Route, query prototype or nothing, JSON response prototype or nothing, 2xx status and summary |
| With | Route or group and list of service names |
| Optional | Inner prototype. Missing and explicit null become nothing |
| Default | Inner prototype and validated fallback for missing fields |
| Bounds | Text, number or list prototype plus inclusive integer bounds. For text these count Unicode scalar values |
| Choice | Nonempty list of allowed text values |
| Dictionary | Value prototype for arbitrary JSON keys. Read with lookup |
| Form | Flat record prototype for URL-encoded or multipart bodies. Multipart reads UTF-8 fields and text uploads within the body limit |
| Html | Trusted HTML markup. Use SwiftUI components to escape user data |
| Redirect | Local absolute path. Returns 303 |
| Download | Single filename under ZPP_SWIFT_ASSETS. Streams a regular file as an attachment |

Query and form fields convert according to the declared scalar type. JSON
values use strict types. Unknown fields fail validation. Optional query fields
can distinguish absent from empty text. A bad request model yields 422 with
a location. A mismatched successful response yields a generic 500. Explicit
error responses bypass the success model. Avoid putting body models on GET or
HEAD because the browser fetch API cannot send those bodies.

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
- Middleware takes before and after callbacks or nothing. After extraction
  and dependency resolution, before receives the request in registration
  order. Return nothing to proceed or a response to stop. Entered layers
  receive the result in reverse order and must return the resulting value.
  Streaming bodies are sent later. Extraction failures bypass these callbacks.

The runtime checks the dependency graph before binding. Request resources
release in reverse creation order after response construction. Disconnects
cannot cancel running native code. Application release follows shutdown hooks.
Fatal ABI errors can terminate the process without cleanup.

| Variable | Effect |
| --- | --- |
| ZPP_SWIFT_PORT | Override the declared port, including zero for an ephemeral port |
| ZPP_SWIFT_DRAIN_SECONDS | Network drain deadline from 1 to 3600 seconds. Native workers still join before cleanup |
| ZPP_SWIFT_BODY_BYTES | Body limit from 1 byte to 16 MiB |
| ZPP_SWIFT_ORIGIN | Allow a single HTTP or HTTPS browser origin |
| ZPP_SWIFT_GZIP | Presence enables negotiated gzip compression |
| ZPP_SWIFT_LOG | Presence enables JSON method, status, timing and request ID logs |
| ZPP_SWIFT_ASSETS | Trusted directory for Download responses |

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

[dashboard.z](../examples/swiftapi/dashboard.z) demonstrates the display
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
  Clients refetch the collection and update changed rows only. This is shared
  data. External database edits do not send notifications. The built-in
  entries endpoint still returns the first 100 rows.

The editor uses the standard module registry for completion, hover and basic
signatures. Definition lookup navigates to a local function or structure.
