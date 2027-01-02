# Native runtime ABI 4

Native programs call the Rust-built `hydro_runtime.dll`. `runtime/declarations.ll`
declares the C ABI used by LLVM; `runtime/abi.rs` defines stable primitive IDs.
ABI 1 files are historical and are not used by the current backend.

Handles are pointers to reference-counted Value objects. Null represents
`nothing`. Operations borrow their arguments and return one owned reference.
Loads retain; stores transfer ownership; clear/drop consume ownership. Control
flow releases scopes, and function returns clear every local slot. The runtime
checks that all value objects have been released at normal program exit.

Values include exact rational numbers, text, Booleans, lists, records, ranges,
internal iterators, error values, and result values. Containers have value
semantics. Records carry nominal type identity and named fields. Iterators are
internal handles, not public mutable objects.

Limits: 16 MiB text/input/file/rendered output, one million list elements,
one million bits per numeric numerator/denominator, 128 container nesting levels,
and 256 nested native function calls including the entry function. Ranges are
lazy and loops have no iteration-count cap. Limits diagnose errors; there is no
claim that arbitrary resource consumption is safe or bounded by a sandbox.

`readResult`, `writeResult`, and `numberResult` return explicit success/failure
values. Programmer-created errors have code and message strings. Type misuse,
out-of-bounds indexing, division by zero, and exceeded limits are fatal runtime
diagnostics with exit status 3. Results do not imply exception unwinding.

The internal ABI is not yet a supported user FFI or stable third-party binary
contract. Distribute applications with the runtime DLL produced by their build.
They execute machine code and contain no program-source interpreter.

---

[Hydrogen language guide](../spec/accepted/language.md) · [Migration guide](MIGRATION.md)
