# Z++ for Visual Studio Code

Recognizes `.z` files as **Z++**, contributes the red Z language icon, highlights accepted tokens, and starts the Z++ language server for compiler diagnostics.

Install the Z++ toolchain first. If it is not on PATH, configure `z-plus-plus.compilerPath` and `z-plus-plus.serverPath` in User Settings. Use **Z++: Run Current File** to run the actual native toolchain. Requires a trusted workspace.

Version 0.2 supports English variables, loops, functions, lists, modules, records,
and explicit results. Diagnostics use the compiler's project loader, including
unsaved open module buffers. The extension does not parse or execute source
itself. The active file-icon theme may override language icons. Completion, definitions,
references and rename use the language server. Rename checks the affected
compilable projects before returning edits. Formatting and debugging are
not implemented.
