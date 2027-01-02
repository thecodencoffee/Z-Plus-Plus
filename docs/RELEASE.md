# Release procedure

Run formatting, Clippy with warnings denied, cargo test, and the native acceptance
script. Build the entire release workspace. Package to a fresh output directory.
Run scripts/install-test.ps1 against that package and scripts/editor-test.ps1
against the packaged or installed binaries. Build the VSIX from editor/vscode.

Native distribution contains the matching compiler, LSP, ABI 4 runtime DLL/import
library, pinned clang/LLD, licenses, examples, docs, icon, installer, upgrader,
uninstaller, and SHA-256 manifest. The public compiler name is hydro.exe.

Use install.ps1 for a new destination and upgrade.ps1 for a managed installation.
The upgrader verifies all inputs, preserves edited source, refuses other modified
file collisions, backs up replacements, and retains registry/PATH ownership.
Releases are local unsigned alpha artifacts. Remote CI and signing must not be
claimed without actual evidence.

---

[Hydrogen language guide](../spec/accepted/language.md) · [Verification](VERIFICATION.md)
