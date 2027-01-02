# CLI

```powershell
hydrogen main.z
hydrogen check main.z
hydrogen check main.z --json
hydrogen build main.z -o application.exe
hydrogen dump tokens main.z
hydrogen dump ast main.z
hydrogen dump hir main.z
hydrogen dump ir main.z
hydrogen dump llvm main.z
hydrogen --version
```

Run compiles and links the complete project into a temporary native application,
then executes it with inherited console input/output and working directory.
Relative imports resolve against the importing source file. Runtime file paths
resolve against the process working directory. Check never executes source.

Build creates a new executable and places `hydrogen_runtime.dll` beside it. Existing
executables are not overwritten. A different runtime DLL at the destination
causes an error. Distribute both files. Programs currently read stdin; arbitrary
command-line arguments to the .z program are not implemented.

Exit codes: 0 success, 1 invalid source, 2 CLI/toolchain/I/O failure before native
execution, 3 fatal runtime error. ABI ownership corruption uses status 70.
Human frontend diagnostics include the source path. JSON uses LSP-compatible
diagnostic objects. Dumps expose compiler implementation details for review.
