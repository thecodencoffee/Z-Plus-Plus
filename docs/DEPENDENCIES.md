# Dependency policy

Rust dependencies are pinned by Cargo.lock. `num-bigint`/`num-rational`/`num-traits` provide exact arithmetic (MIT/Apache-2.0); `serde_json` provides editor and CLI JSON (MIT/Apache-2.0); `tempfile` provides collision-resistant temporary-directory ownership and cleanup (MIT/Apache-2.0). Transitive crates and versions are in Cargo.lock. No network client or model integration is linked into the compiler.

LLVM 20.1.8 clang and LLD provide Windows code generation/linking under Apache-2.0 with LLVM exceptions. The official portable archive used in local verification has SHA-256 `f229769f11d6a6edc8ada599c0cda964b7dee6ab1a08c6cf9dd7f513e85b107f`. The pinned binaries import Windows system DLLs only; libclang, LLDB, and OpenMP are unnecessary for this backend. A newer LLVM version needs the native gate rerun before support is claimed.

The Microsoft Windows SDK is needed to build the Rust workspace from source. Installed Hydrogen does not redistribute SDK files. Cargo produces the ABI 4 native runtime DLL and its import library. ABI 1's historical kernel32.def is no longer used by packaging or linking.

VS Code integration uses `vscode-languageclient` 9.0.1 (MIT); `@vscode/vsce` is development packaging tooling. package-lock.json pins the graph. The compiler does not depend on Node; VS Code supplies its extension host.

---

[Hydrogen language guide](../spec/accepted/language.md) · [Build instructions](BUILDING.md)
