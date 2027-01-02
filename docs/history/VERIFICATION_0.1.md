Names and file extensions normalized for Hydrogen. Original preserved in Git at 66e5d46.

# Local verification — 2026-09-10

Environment: Windows x86-64, Rust 1.94.1, LLVM/Clang/LLD 20.1.8. Compiler version 0.1.0-alpha.1. This is local evidence; GitHub CI is configured but has not been run remotely.

## Passed

* `cargo fmt --check`.
* `cargo clippy --locked --all-targets -- -D warnings`.
* `cargo test --locked`: 21 frontend tests, 5 CLI process tests, 1 LSP process test.
* `scripts/acceptance.ps1`: 2 additional native backend tests. These are deliberately ignored by the backend-free test command and explicitly executed by this gate.
* `cargo build --locked --release`.
* Exact algebra oracle: 11,400 nonzero-coefficient generated cases with independent boundary substitution and comparison-direction checks.
* 5,000 deterministic malformed-input fuzz smoke cases. This is bounded smoke testing, not a long-running coverage-guided fuzz campaign.
* 40 generated previously unseen inequalities compiled and executed in a native program, plus approved arithmetic/precedence cases.
* Standalone executable runs with a cleared environment after deleting its original source.
* Identical native output bytes across two builds with different temporary directories.
* Titles with optional periods; integer/decimal terminators; quoted periods; Unicode offsets; invalid UTF-8; parser recovery; division by zero; nonlinear/multivariable rejection; no partial output from invalid programs.
* Installer/uninstaller: installed compiler works; PATH and previous association restored; supplied and user-created `.hydro` files retained; managed compiler removed.
* VS Code extension host: actual `.hydro` language recognition, H1001 at UTF-16 column 29, diagnostics cleared after adding the period, and registered red H language icon contribution. The earlier VS Code update lock was resolved by the owner updating the editor.
* VS Code **Run Current File** command: task invokes the installed native compiler and exits 0. Final editor-test evidence is in `%TEMP%/hydro-editor-0447448d2e4f4428ba8947e1b2e03967/result.json` on the verification machine.
* VSIX packaging and dependency audit: package produced; npm reported zero known vulnerabilities at installation time.
* Final per-user installation: `%LOCALAPPDATA%/Programs/Hydrogen`; `hydro.exe` works with only its install directory and Windows directories on PATH, and with backend environment variables absent. The VSIX was successfully installed into the user's VS Code.
* `hydro main.hydro` prints `x > -1/2`; `hydro build main.hydro -o dist/answer.exe` produces a working native executable. Its SHA-256 in this build is `D34DF9905B59BE6EC58566580D93B5851270F6243C246D018B0ED02CACC5D182`.
* Windows per-user `.hydro` default is `Hydrogen.Source.Alpha`, with the installed red H ICO registered. The prior association is recorded for uninstall.
* Windows Shell `SHGetFileInfo` identifies main.hydro as `Hydrogen Source File` and successfully loads its associated icon after an association-change notification.

## Measurements

Release-mode frontend benchmark: 1,000 statements, 20 iterations. Average per iteration: lexer 1,313 us; parser 2,468 us; semantics 15,731 us; solve/lower 3,802 us; LLVM text emission 4,897 us. These are one-machine observations, not cross-language performance claims. Link time, peak memory, incremental compilation, and representative general-purpose runtime benchmarks remain unmeasured/unimplemented.

## Limits

Only the accepted exact affine mathematics subset is implemented. Closed symbolic expressions are solved during compilation; native programs perform output through runtime ABI 1. No runtime variables, functions, loops, modules, public FFI, application libraries, or other native targets. No persistent compilation cache, source-level debugger, language formatter, or public signed release. File-icon themes can override the VS Code language icon. Further language grammar requires owner approval.

---

[Hydrogen language guide](../../spec/accepted/language.md) · [Verification](../VERIFICATION.md)
