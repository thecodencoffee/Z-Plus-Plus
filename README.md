<div align="center">

# Hydrogen

**Write it in English. Run it as native code.**

[Get started](#get-started) · [Language guide](spec/accepted/language.md) · [Examples](#examples) · [Standard library](docs/STANDARD_LIBRARY.md) · [VS Code](docs/EDITOR.md)

</div>

> [!WARNING]
> Hydrogen is in **alpha**. Language features and the native runtime can change between releases. If you’re upgrading, read the [migration guide](docs/MIGRATION.md) before rebuilding applications or moving databases.

Hydrogen is a general-purpose programming language that compiles to native code through LLVM. You write statements in English, use familiar math operators and end each statement with a period.

- **Exact arithmetic.** Divide 1 by 3, multiply it by 3 and get exactly 1. Hydrogen represents numbers as arbitrary-precision fractions.
- **One loop for lists, text and ranges.** Iterate over a billion numbers without allocating a billion-element list.
- **Explicit modules.** Import a file by its relative path. Choose which functions and structures other files can use.
- **Compiler diagnostics in your editor.** The [language server](docs/EDITOR.md) checks unsaved edits with the same compiler that runs your program.
- **HTTP applications.** The experimental [SwiftAPI](docs/SWIFTAPI.md) runtime includes routing, request validation, OpenAPI generation and a development server.

## Get started

| Platform | Setup |
| --- | --- |
| Windows x64 | [Install the packaged toolchain](docs/INSTALLATION.md) or [build from source](docs/BUILDING.md#windows-x64) |
| Linux x86-64 | [Build from source](docs/BUILDING.md#linux-x86-64) with Rust, LLVM and a C compiler |

Save this as `hello.hydro`.

```text
Let name be "World".
Print "Hello, " + name + "!".
```

Run these commands from the same folder.

```sh
hydro check hello.hydro
hydro hello.hydro
```

The first command checks your program without running it. The second compiles it and prints `Hello, World!`.

To keep the executable, run `hydro build hello.hydro -o hello.exe` on Windows or `hydro build hello.hydro -o hello` on Linux. The executable needs the [matching native runtime](docs/RUNTIME_AND_FFI.md).

## Examples

### Split a bill exactly

```text
Let share be 10 / 3.
Print share * 3.
```

This prints `10`. The division keeps the full fraction until you use it.

### Find the largest value

```text
Function largest using values.
    Let best be item 0 of values.
    For each value in values.
        If value is greater than best.
            Set best to value.
        End if.
    End for.
    Return best.
End function.

Let scores be list of 17, 42, 8.
Print call largest with scores.
```

This prints `42`. The function expects a nonempty list and uses its first item as the starting value.

### Start an HTTP server

With a [SwiftAPI-enabled runtime](docs/SWIFTAPI.md), a single function can handle a request.

```text
Use "std:SwiftAPI" as web.

Function home using request.
    Return "Hello from Hydrogen".
End function.

Let app be list of (call route from web with "GET", "/", home).
Call serve from web with app, 8000.
```

Save this as `server.hydro` and run `hydro server.hydro`. A `GET /` request on port `8000` returns `Hello from Hydrogen`. Press Ctrl+C to stop the server.

For a project with routes and HTTP tests, start with the catalog template.

```sh
hydro new demo --template swiftapi
cd demo
hydro test
hydro dev
```

## Batteries included

| What you want to do | Where to start |
| --- | --- |
| Read files, work with text or handle errors | [Standard library](docs/STANDARD_LIBRARY.md) |
| Solve linear inequalities | [Mathematics example](examples/mathematics.hydro) |
| Validate incoming JSON | [Catalog API](examples/swiftapi/catalog.hydro) |
| Build a form with live calculations | [Estimate form](examples/swiftapi/estimate.hydro) |
| Store records in SQLite | [Task list](examples/swiftapi/tasks.hydro) |
| Read an incoming request in chunks | [Streaming example](examples/swiftapi/incoming_stream.hydro) |

## Repository

The [compiler](compiler/) parses source files, resolves modules and lowers programs to LLVM IR. The [runtime](runtime/) implements values, arithmetic, I/O and SwiftAPI. The [CLI](cli/) and [language server](lsp/) share the compiler.

- [Compiler architecture](docs/COMPILER_ARCHITECTURE.md) · [Language status](spec/STATUS.md) · [Diagnostic codes](spec/diagnostics/README.md)
- [Build instructions](docs/BUILDING.md) · [Run the tests](docs/VERIFICATION.md) · [CLI reference](docs/CLI.md)
- [Changelog](CHANGELOG.md) · [Contributor agreement](CLA.md) · [Security policy](SECURITY.md)

## License

Hydrogen is released under the [MIT License](LICENSE).
