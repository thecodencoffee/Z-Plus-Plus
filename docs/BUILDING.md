# Build from source

Verified development tools: Rust 1.94.1 MSVC x64, Visual Studio C++ build tools,
Windows SDK, and LLVM 20.1.8 clang/LLD. Run in Developer PowerShell:

```powershell
cargo build --workspace --locked
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
$env:HYDROGEN_CLANG = 'path\to\llvm\bin\clang.exe'
.\scripts\acceptance.ps1
cargo build --workspace --locked --release
.\scripts\package.ps1 -Output "$PWD\dist\hydrogen-0.2.0-alpha.1"
```

The workspace builds the compiler, language server, native runtime DLL, and its
import library together. Backend-free tests do not invoke LLVM. Native tests are
marked ignored for that command; acceptance.ps1 builds the runtime and explicitly
runs every ignored test. Do not count ignored tests as passed without this gate.

`scripts/dev.ps1` accepts `-MsvcRoot` and `-SdkRoot` for nonstandard layouts.
`HYDROGEN_CLANG` overrides backend discovery; `HYDROGEN_RUNTIME_DIR` overrides the directory
containing the DLL and import library. Installed defaults require neither.

Package tooling copies the release compiler as `hydrogen.exe`, LSP, runtime DLL/import
library, clang/LLD, license, examples, and documentation. Output must be a fresh
directory. Applications need their matching runtime DLL and Windows system
libraries; they do not need source files, Rust, LLVM, or an installed compiler.

Development dependency installation may use the network. Compilation and native
execution in the installed distribution are offline. Cargo.lock pins Rust
dependencies; cached builds can use Cargo's offline flag.
