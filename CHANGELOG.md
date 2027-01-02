# Hydrogen changelog

## Unreleased · Hydrogen

### Project name and license

- The language and toolchain are now called **Hydrogen**. The [MIT license](LICENSE) names Hydrogen contributors. The license terms are unchanged.

### Breaking changes

- Source files now use `.hydro`. Run them with `hydro` and configure editors to use `hydro-lsp`.
- Update environment variables to use the `HYDRO_` prefix and VS Code settings to use `hydro.*`. Diagnostic codes now start with `H`, as in `H1001`.
- Rebuild native applications for ABI 4. Follow the [migration guide](docs/MIGRATION.md) to move named SQLite and PostgreSQL tables safely.

## 0.2.0-alpha.1 — 2026-12-17 (unreleased update)

- Added opt-in incremental incoming request streams and opaque byte chunks,
  with a compiled Hydrogen reference application and paused-client network test.
- Added explicit service and startup failure results with reverse-order
  resource cleanup, plus native Hydrogen tests for single and multi-listener
  startup rollback and HTTP 503.
- Added an [advanced implementation audit](docs/SWIFTAPI_ADVANCED_STATUS.md)
  that separates verified behavior from remaining production requirements.
- Added binary stream chunks and multipart bodies containing validated text and file fields.
- Added independent listeners, named route and dependency diagnostics, group middleware, predicate validators and opt-in scalar conversion.
- Added bounded binary uploads, custom headers, lazy text streams and cancellation callbacks.
- Added SQLite tables with foreign keys and an optional local PostgreSQL JSONB backend.
- Added responsive styles, configurable forms, reactive integer expressions, browser events, multi-page export and relocatable application bundles.
- Added [native, database and browser verification](docs/SWIFTAPI_PROGRESS.md), including the remaining limitations.

## 0.2.0-alpha.1 — 2026-12-16 (unreleased update)

### SwiftAPI development update

- Added typed query and form extraction, reusable validation rules, response contracts, route groups, application hooks and scoped dependencies.
- Added transactional SQLite migrations and batch inserts, cursor paging, live collection updates, tab-local state, responsive columns and interactive reports.
- Added development rebuilds, HTTP test plans, OpenAPI export, HTML export and editor assistance. See [verification and limitations](docs/SWIFTAPI_PROGRESS.md).

### Added

- **SwiftAPI** compiles Hydrogen route handlers into native callbacks. The optional Rust runtime serves HTTP requests, validates JSON against record prototypes and generates OpenAPI documentation at `/docs`, `/redoc` and `/openapi.json`.
- **SwiftUI** renders responsive pages with cards, grids, counters and forms. The browser updates interactive controls without reloading the page.
- **SQLite storage** supports creating, reading, updating and deleting records in a single-model store.
- **Developer tools** include `hydro new demo --template swiftapi`, VS Code snippets and an opt-in Linux x86-64 development linker.
- **Examples and tests** cover a greeting, catalog API, product storage, dashboard and persistent task board.

### Changed

- The compiler resolves SwiftAPI and SwiftUI imports using existing Hydrogen syntax. Web and database dependencies remain optional.
- The Windows acceptance script builds the SQLite-enabled runtime for native integration tests.
- The README now focuses on installation, essential commands and examples.

### Limitations

SwiftAPI is experimental and listens on loopback. Native HTTP and database tests passed on Linux x86-64. Windows validation remains pending. See the [implementation and test report](docs/SWIFTAPI_PROGRESS.md).
