# Hydrogen command line

Run `hydro --help` to see available commands. The compiler expects UTF-8 files ending in `.hydro`. Run the following from a directory containing `main.hydro`.

## Compile, inspect and run

```powershell
hydro main.hydro
hydro check main.hydro
hydro check main.hydro --json
hydro build main.hydro -o application.exe
hydro dump tokens main.hydro
hydro dump ast main.hydro
hydro dump hir main.hydro
hydro dump ir main.hydro
hydro dump llvm main.hydro
hydro --version
```

Run compiles and links the complete project into a temporary native application,
then executes it with inherited console input/output and working directory.
Relative imports resolve against the importing source file. Runtime file paths
resolve against the process working directory. Check never executes source.

On Windows, `hydro build` creates a new executable and places `hydro_runtime.dll` beside it. Existing
executables are not overwritten. A different runtime DLL at the destination
causes an error. Distribute both files. Programs currently read stdin; arbitrary
command-line arguments to the .hydro program are not implemented.

Exit codes: 0 success, 1 invalid source, 2 CLI/toolchain/I/O failure before native
execution, 3 fatal runtime error. ABI ownership corruption uses status 70.
Human frontend diagnostics include the source path. JSON uses LSP-compatible
diagnostic objects. Dumps expose compiler implementation details for review.

## Create a SwiftAPI project

Use a [SwiftAPI-enabled runtime](SWIFTAPI.md). Choose a new directory.

```sh
hydro new demo --template swiftapi
cd demo
hydro check main.hydro
hydro test
hydro dev
```

The test command runs the HTTP checks in `tests.json`. Development mode watches source changes until you press Ctrl+C. Both commands execute the project.
