<div align="center">

<picture>
  <source type="image/svg+xml" srcset="branding/red-h.svg" />
  <img src="branding/red-h.png" alt="Hydrogen red H logo" width="100" height="100" />
</picture>

# Hydrogen

<a href="docs/INSTALLATION.md"><img src="branding/platforms/windows11.svg" alt="Windows installation" width="32" height="32" /></a>&nbsp;&nbsp;&nbsp;
<a href="docs/EDITOR.md"><img src="branding/platforms/vscode.svg" alt="VS Code setup" width="32" height="32" /></a>&nbsp;&nbsp;&nbsp;
<a href="https://discord.gg/zTd5um68Js"><img src="branding/platforms/discord.svg" alt="Hydrogen Discord" width="40" height="32" /></a>

**Write programs in English and compile them to native code.**

**Project leader: thecodencoffee** · **Compiler: 0.2.0-alpha.1** · [MIT License](LICENSE)

[Migration](docs/MIGRATION.md) · [Install](docs/INSTALLATION.md) · [Language guide](spec/accepted/language.md) · [Changelog](CHANGELOG.md) · [Official Discord](https://discord.gg/zTd5um68Js)

</div>

## Getting started

Hydrogen supports functions, loops, records, modules and exact arithmetic. Install the [Windows x64 toolchain](docs/INSTALLATION.md) or [build from source](docs/BUILDING.md). Save this as `hello.z`.

```text
Let name be "World".
Print "Hello, " + name.
```

| Command | What it does |
| --- | --- |
| `hydrogen hello.z` | Compile and run the program |
| `hydrogen check hello.z` | Check for errors without running |
| `hydrogen build hello.z -o hello.exe` | Build a Windows executable with its runtime DLL |
| `hydrogen --version` | Show the compiler version |
| `hydrogen --help` | List commands |

## SwiftAPI · experimental

Build HTTP APIs and interactive pages in Hydrogen. With a [SwiftAPI-enabled runtime](docs/SWIFTAPI.md), create and run a sample API.

```sh
hydrogen new demo --template swiftapi
hydrogen demo/main.z
```

Open `http://127.0.0.1:8000/docs` to try the routes. Press Ctrl+C to stop.

[Examples](examples/) · [CLI reference](docs/CLI.md) · [Standard library](docs/STANDARD_LIBRARY.md) · [VS Code](docs/EDITOR.md) · [Testing](docs/VERIFICATION.md)
