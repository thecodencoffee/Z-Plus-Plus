# Changelog

## 0.2.0-alpha.1 — 2026-12-16 (unreleased update)

### Added

- **SwiftAPI** compiles Z++ route handlers into native callbacks. The optional Rust runtime serves HTTP requests, validates JSON against record prototypes and generates OpenAPI documentation at `/docs`, `/redoc` and `/openapi.json`.
- **SwiftUI** renders responsive pages with cards, grids, counters and forms. The browser updates interactive controls without reloading the page.
- **SQLite storage** supports creating, reading, updating and deleting records in a single-model store.
- **Developer tools** include `z++ new demo --template swiftapi`, VS Code snippets and an opt-in Linux x86-64 development linker.
- **Examples and tests** cover a greeting, catalog API, product storage, dashboard and persistent task board.

### Changed

- The compiler resolves SwiftAPI and SwiftUI imports using existing Z++ syntax. Web and database dependencies remain optional.
- The Windows acceptance script builds the SQLite-enabled runtime for native integration tests.
- The README now focuses on installation, essential commands and examples.

### Limitations

SwiftAPI is experimental and listens on loopback. Native HTTP and database tests passed on Linux x86-64. Windows validation remains pending. See the [implementation and test report](docs/SWIFTAPI_PROGRESS.md).
