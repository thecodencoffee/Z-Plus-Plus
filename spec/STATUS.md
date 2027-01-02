# Language status

Current maturity: **0.2.0-alpha.1, general-purpose English computation core**.
The owner's 2026-09-11 directive authorizes foundational grammar and supersedes
the earlier unapproved proposals. Accepted semantics live in accepted/language.md.

| Capability | Current implementation |
|---|---|
| Runtime values | Exact rational numbers, Unicode text, Booleans, nothing |
| Bindings and scope | Lexical locals, assignment, shadowing, duplicate/unknown-name diagnostics |
| Control flow | If/Else, While, For, Break, Continue, Boolean short circuit |
| Iteration | One internal interface for lists, Unicode text, lazy ascending integer ranges |
| Functions | Arguments, forward calls, direct/mutual recursion, return, arity checking |
| Collections | Lists with value semantics, indexing, replacement, append; maps/sets planned |
| Modules | Relative .hydro imports, aliases, explicit exports, cycle detection, once-only initialization |
| User types | Named records, constructor arity, field access/replacement, nominal identity |
| Error handling | Explicit result/error values, propagation through returns, recoverable file/conversion APIs |
| Native execution | Windows x86-64 executable plus native ABI 4 runtime DLL |
| Tooling | CLI check/build/dumps, shared project diagnostics LSP, VS Code highlighting/run command |
| Compatibility | Original exact affine inequality subset, frozen |

Not implemented: first-class functions/closures, user-defined iterator protocols,
static type annotations, generics, interfaces, inheritance, exception unwinding,
maps/sets, byte buffers, public FFI, networking, async/concurrency, package manager,
dependency version resolution, persistent build cache, source debugger, completion,
rename, formatter, and Linux/macOS/ARM/WASM/mobile backends.

Runtime checks report type/bounds/arithmetic errors rather than performing
implicit conversions. These fatal programming errors are distinct from explicit
recoverable result values. Runtime diagnostics currently report a line number,
not a full source-file stack trace. Frontend diagnostics preserve file identity.

No parser-only experimental feature is advertised as executable. Future work
must maintain the native gates and extend general primitives rather than add
application-specific compiler commands. Production hardening, performance work,
long-running fuzzing, signed releases, and broad external use are still required.

---

[Hydrogen CLI](../docs/CLI.md) · [Accepted Hydrogen syntax](accepted/language.md)
