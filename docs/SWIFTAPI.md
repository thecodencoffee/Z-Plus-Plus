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
| tasks.z | Open / to add tasks, change completion and delete tasks. Reload to read current saved rows |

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
  underscore, period and tilde in static segments. The three documentation
  paths are reserved. Direct list literals check duplicate method patterns
  during compilation. Composed lists are checked before binding.
- Read fields method, path, url (request target), params, headers, query,
  body and state with ordinary field expressions. Header keys are lowercase.
  Query values are text. Use `call lookup from web with field query of request, "page", "1"`
  for potentially absent fields. Empty strings stay empty. Direct reads of
  missing fields are fatal in ABI 2. Use lookup for untrusted optional input.
- A body prototype is a sample, not a default. Text, Boolean, integral
  numbers, fractional numbers, nested records and one-element lists describe
  the expected shape. All properties are required. Extra properties fail.
  Integer JSON values use signed 64-bit range. Fractional values cross JSON
  through binary64 with possible rounding. No body prototype means no body
  extraction. Axum's JSON extractor enforces its 2 MiB default, JSON media
  type and one read. The body read times out after 15 seconds.
- Return text for plain text, nothing for 204, or records, lists, numeric
  and Boolean data for JSON. A Response from web accepts a numeric status
  and body. Unsupported output yields 500. Dynamic response shapes and
  custom statuses are not inferred in OpenAPI. The explorer supports path
  parameters and JSON bodies. Use body models with POST, PUT or PATCH.
- openStore takes a filename and prototype. Pass the resulting handle as
  application state. insert takes store and value, fetch and remove take
  store and id, replace takes store, id and value. entries takes the store
  and lists the first 100 rows in id order. These calls return Response
  records with status and body. Stored entries contain id and value.
  SQLite uses parameter binding and a transactional schema check.
  A changed schema fails at startup. No automatic upgrade is attempted.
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
  Graceful shutdown has no hard deadline. Runtime type errors can still
  terminate the whole process.

See [architecture](SWIFTAPI_ARCHITECTURE.md) and [progress](SWIFTAPI_PROGRESS.md).
