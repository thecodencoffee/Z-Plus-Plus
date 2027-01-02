<div align="center">

<picture>
  <source type="image/svg+xml" srcset="branding/red-h.svg" />
  <img src="branding/red-h.png" alt="Hydrogen red H logo" width="100" height="100" />
</picture>

# Hydrogen

<a href="docs/INSTALLATION.md"><img src="branding/platforms/windows11.svg" alt="Windows installation" width="32" height="32" /></a>&nbsp;&nbsp;&nbsp;
<a href="docs/EDITOR.md"><img src="branding/platforms/vscode.svg" alt="VS Code setup" width="32" height="32" /></a>&nbsp;&nbsp;&nbsp;
<a href="https://discord.gg/zTd5um68Js"><img src="branding/platforms/discord.svg" alt="Hydrogen Discord" width="40" height="32" /></a>

**Hydrogen compiles English-like statements into native programs.**

Use the `hydro` command with `.hydro` source files.

**Project leader: thecodencoffee** · **Compiler: 0.2.0-alpha.1** · [MIT License](LICENSE)

[Migration](docs/MIGRATION.md) · [Install](docs/INSTALLATION.md) · [Language guide](spec/accepted/language.md) · [Changelog](CHANGELOG.md) · [Official Discord](https://discord.gg/zTd5um68Js)

</div>

## Run your first program

If you are upgrading, follow the [migration guide](docs/MIGRATION.md) before opening an existing database or deploying a rebuilt program. This alpha uses **runtime ABI 4**.

Hydrogen supports functions, loops, records, modules and exact arithmetic. Install the [Windows x64 toolchain](docs/INSTALLATION.md) or [build from source](docs/BUILDING.md). Save this as `hello.hydro`.

```text
Let name be "World".
Print "Hello, " + name.
```

From the folder containing the file, run:

```sh
hydro check hello.hydro
hydro hello.hydro
```

The check succeeds silently. The second command prints `Hello, World`. Each statement ends with a period.

## Compiler commands

| Command | What it does |
| --- | --- |
| `hydro hello.hydro` | Compile and run the program |
| `hydro check hello.hydro` | Check for errors without running |
| `hydro build hello.hydro -o hello.exe` | Build a Windows executable with its runtime DLL |
| `hydro --version` | Show the compiler version |
| `hydro --help` | List commands |

## Explore the language

- [Accepted syntax](spec/accepted/language.md) covers functions, modules and control flow.
- [Exact arithmetic](spec/semantics/mathematics.md) explains how numbers and inequalities work.
- [Diagnostic codes](spec/diagnostics/README.md) explain compiler errors such as `H1001`, a missing period.
- [Compiler architecture](docs/COMPILER_ARCHITECTURE.md) follows a source file through native code generation.

## SwiftAPI · experimental

Build HTTP APIs and interactive pages in Hydrogen. With a [SwiftAPI-enabled runtime](docs/SWIFTAPI.md), create and run a sample API.

```sh
hydro new demo --template swiftapi
hydro demo/main.hydro
```

Open `http://127.0.0.1:8000/docs` to try the routes. Press Ctrl+C to stop.

[Examples](examples/) · [CLI reference](docs/CLI.md) · [Standard library](docs/STANDARD_LIBRARY.md) · [VS Code](docs/EDITOR.md) · [Testing](docs/VERIFICATION.md)
