# Local verification - 2026-09-11

Version 0.2.0-alpha.1. Windows x86-64, Rust 1.94.1, LLVM 20.1.8.
This report records local execution, not remote CI or production certification.
The historical 0.1 report is retained under history/.

Passed for the current compiler and statically linked CRT configuration:

- cargo fmt --check.
- cargo clippy --all-targets -- -D warnings.
- cargo test: 36 backend-free tests passed.
- scripts/acceptance.ps1: all 15 native tests passed, including the normally ignored tests.
- Runtime values and strict operations; lexical bindings and scope.
- Conditional branches, short circuit, nested While, Break, Continue, and Return.
- Common For iteration over lists, Unicode text, and lazy ranges.
- Direct/mutual recursion and generated programmer-chosen identifiers.
- User-written sorting and independent arithmetic oracle checks.
- Imports, private/exported symbols, cycles, once-only diamond initialization,
  imported diagnostics, and unsaved editor-module overlays.
- Programmer-defined records, field updates, and value-copy behavior.
- Explicit results: detect, propagate, transform, and recover from errors.
- File writing/reading and runtime console input.
- A 244-line review program across two .hydro files: native graph search, sorting,
  scheduling, prime generation, GCD, records, results, input, and report files.
- That review program was built ONCE, its source files removed, and the SAME
  executable run with inputs 1, 2, and invalid under an empty environment.
  Capacity 1 produced elapsed 18 / weighted delay 71; capacity 2 produced 9 / 10.
- Fatal errors: division by zero, invalid index/type/condition, recursion limit,
  and bounded rendering of a deeply shared exponentially large container.
- Previous native reproducibility, invalid-source nonexecution, Unicode paths,
  source-free executable, 11,400-case compatibility oracle, and 5,000-input fuzz smoke.
- VSIX 0.2.0 packaged; npm dependency audit reported zero known vulnerabilities
  during this run. Packaging warns about unbundled JavaScript; this is not a
  correctness test or proof that no vulnerabilities exist.

Release and installed-path checks also passed:

- Release workspace built successfully. PE dependency inspection confirms the
  compiler and runtime use Windows system DLLs; VCRUNTIME140.dll is no longer
  a dependency. CRT linkage is configured in .cargo/config.toml.
- Packaged compiler, runtime, LLVM tools, examples, licenses, and checksum manifest.
- Fresh installation, upgrade, uninstall, preservation of edited/source files,
  and unchanged user PATH/file registration in the isolated installer test.
- Upgrade while an older executable is actively running: old process survives,
  new image is installed, and the prior image is retained in the backup.
- Actual per-user upgrade to 0.2.0-alpha.1, retaining .hydro registration/red icon.
  The first attempt encountered VS Code restarting a locked LSP executable;
  verified restoration and added rename-based replacement with a live-process
  regression test before completing the upgrade.
- Installed hydro runs main.hydro (153) and the full review program with no backend
  environment overrides and only its installation/Windows directories on PATH.
- VSIX 0.2.0 successfully installed in the user's VS Code.
- Real VS Code extension host: .hydro language recognition, missing-period diagnostic
  at UTF-16 column 16, clearing after edit, red icon contribution, and Run Current
  File using installed compiler/LSP with process exit 0. Evidence on this machine:
  %TEMP%/hydro-editor-8e45e9817e1f4b4c9807528206e852fb/result.json.

The source remains an unsigned alpha. These checks validate concrete local
execution paths, not every possible program or deployment environment.

Known gaps: this is an alpha. See spec/STATUS.md. No external production workload,
long-running coverage-guided fuzz campaign, signed release, remote CI result,
cross-platform support, source debugger, or mature package/network ecosystem is claimed.
