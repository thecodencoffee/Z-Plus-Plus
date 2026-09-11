# Editor setup

Install the local VSIX from `editor/vscode` using `code --install-extension <vsix>`, or the Extensions UI's Install from VSIX command. Open a trusted workspace and a `.z` file. Its language mode is **Z++**. The language contribution includes the red Z icon; an active file-icon theme may override it.

Install the toolchain on PATH, or configure `z-plus-plus.compilerPath` and `z-plus-plus.serverPath` in User Settings. Restart VS Code after installing PATH entries. The extension launches `zpp-lsp`, which imports the same compiler library as `z++`; diagnostics cannot diverge through an alternate parser.

`Z++: Run Current File` saves and invokes the actual compiler using a process task with structured arguments. No shell interpolation of source or filenames. Compiler paths are machine-scoped settings; untrusted workspaces are unsupported.

Implemented LSP capabilities: initialize/shutdown/exit, full document synchronization, diagnostics on open/change, clearing diagnostics on close, UTF-16 ranges. Hover, completion, definitions, rename, formatting, and incremental document edits are not advertised.
