# Windows installation

The locally packaged toolchain contains `hydro.exe`, `hydro-lsp.exe`, `hydro_runtime.dll`, its import library, LLVM/LLD, examples, docs, and the red H icon. No Python, Node, Rust, SDK, AI account, or network connection is needed by users. Built applications require their matching runtime DLL beside the executable.

```powershell
.\install.ps1 -AddToPath -RegisterFiles -MakeDefault
```

Default destination: `%LOCALAPPDATA%\Programs\Hydrogen`. Installation refuses existing destinations and verifies package checksums. `-RegisterFiles` adds a Hydrogen file identity without replacing an existing default. `-MakeDefault` explicitly selects Hydrogen for `.hydro`, saving the previous per-user default for uninstall. Windows protected UserChoice settings may still take precedence; the installer does not edit their hashes. Double-click opens source in Notepad rather than executing it.

Open a new terminal and run `hydro main.hydro`. Install the local VSIX with `code --install-extension <path-to-vsix>`. The extension also discovers the standard per-user install location, so it does not rely solely on an already-running editor's PATH.

For an existing managed installation, run the new package's `upgrade.ps1`.
It verifies checksums before replacement, preserves edited .hydro source files,
refuses collisions with other edited files, and retains previous files under
`.upgrade-backups` inside the installation. PATH and registration ownership stay
unchanged. Loaded executables are renamed into the backup before replacement,
so an active language server can finish without blocking the upgrade. Reload
VS Code afterward to start the updated language server.

Run the installed `uninstall.ps1` to remove unchanged managed files and owned registration, and remove the PATH entry it added. All `.hydro` files and modified files are retained. Empty directories may remain. Windows installation is tested locally; Linux/macOS installers are not provided as fake placeholders.
