# Editor setup

Install the local VSIX from `editor/vscode` using `code --install-extension <vsix>`, or the Extensions UI's Install from VSIX command. Open a trusted workspace and a `.hydro` file. Its language mode is **Hydrogen**. The language contribution includes the red H icon; an active file-icon theme may override it.

Install the toolchain on PATH, or configure `hydro.compilerPath` and `hydro.serverPath` in User Settings. Restart VS Code after installing PATH entries. The extension launches `hydro-lsp`, which imports the same compiler library as `hydro`; diagnostics cannot diverge through an alternate parser.

`Hydrogen: Run Current File` saves and invokes the actual compiler using a process task with structured arguments. No shell interpolation of source or filenames. Compiler paths are machine-scoped settings; untrusted workspaces are unsupported.

The server accepts full replacements and ordered incremental UTF-16 edits.
It ignores stale versions and rejects invalid edit batches as a unit.
Diagnostics use unsaved documents and recheck affected importers. File
events invalidate cached projects. The server offers hover, signature help,
completion, definitions, references and rename. Reference indexing requires
a valid project. Completion can recover the scope of an incomplete line.
After field, the server offers fields from visible record constructors.
With an existing receiver it offers the field names alone. Before the
receiver is written it offers expressions such as name of person. The
server stops using the original shape after reassignment.

---

[Hydrogen language guide](../spec/accepted/language.md) · [Command line](CLI.md)
