# Moving from Z++ to Hydrogen

Keep your UTF-8 .z sources and project layout. Existing Z-prefixed diagnostic
codes and SwiftAPI's zpp_ SQLite and PostgreSQL table names are stable data
contracts. Do not rename tables or move databases. Run from the same project
directory and carry over database connection settings before starting services.

1. Install Hydrogen alongside the old toolchain in a new directory. On Windows
   use install.ps1, not upgrade.ps1, for this first transition. Keep the old
   installation for rollback. If switching the .z default, use the new
   Hydrogen.Source.Alpha registration and choose Hydrogen in Windows Settings.
2. Replace z++ or zpp-driver with hydrogen, zpp-lsp with hydrogen-lsp, and
   ZPP_ environment prefixes with HYDROGEN_ (including secrets and limits).
   Disable the old VS Code extension, install the new VSIX and migrate
   z-plus-plus.* settings and command bindings to hydrogen.*. The extension ID
   is hydrogen.hydrogen. Restart the editor.
3. Update Cargo dependencies from zpp-toolchain and zpp-runtime to
   hydrogen-toolchain and hydrogen-runtime. Rust crate names are hydrogen and
   hydrogen_runtime. Update feature selectors and regenerate dependent locks.
4. Run `hydrogen check main.z` and rebuild applications from source.
   Native ABI 3 changes z_ exports to hydrogen_ and the Windows entry point
   from zpp_entry to hydrogen_entry. Relink foreign callers against the new
   import library. Keep ABI 2 binaries with their original runtime. Renaming
   a DLL cannot migrate it. Deploy rebuilt applications with hydrogen_runtime.dll
   or libhydrogen_runtime.so as applicable.

Original owner directives, verification captures, copyright notices and the
GitHub repository address retain their historical names.
