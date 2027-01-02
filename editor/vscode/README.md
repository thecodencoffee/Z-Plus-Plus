# Hydrogen for Visual Studio Code

Open a trusted folder containing `main.hydro`. Confirm that the status bar shows **Hydrogen**. Save the file and choose **Hydrogen: Run Current File** from the Command Palette.

The extension recognizes `.hydro` files as **Hydrogen**, contributes the red H language icon, highlights accepted tokens, and starts the Hydrogen language server for compiler diagnostics.

Install the Hydrogen toolchain first. If it is not on PATH, configure `hydro.compilerPath` and `hydro.serverPath` in User Settings. Use **Hydrogen: Run Current File** to run the actual native toolchain. Requires a trusted workspace.

Version 0.2 supports English variables, loops, functions, lists, modules, records,
and explicit results. Diagnostics use the compiler's project loader, including
unsaved open module buffers. The extension does not parse or execute source
itself. The active file-icon theme may override language icons. Completion, definitions,
references and rename use the language server. Rename checks the affected
compilable projects before returning edits. Formatting and debugging are
not implemented.
