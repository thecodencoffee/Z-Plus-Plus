# Compiler architecture

Source files -> lexical tokens -> shared expression/statement AST -> project
symbol linking -> semantic HIR -> control-flow IR -> LLVM IR -> machine code.

`source.rs` owns byte spans and Unicode/UTF-16 positions. `lexer.rs` recognizes
tokens and trivia. `parser.rs` parses English constructs and Pratt mathematical
expressions; it never looks up whole sentences or application names.

`project.rs` resolves relative filesystem imports into a bounded source graph,
rejects cycles, checks exports, and links module-local names. Dependencies have
separate source identities; files are never concatenated as text. Initializers
run once in deterministic depth-first order. LSP unsaved buffers are filesystem
overlays passed into this same loader.

`semantic.rs` resolves lexical variables to numbered slots, user functions to
function IDs, checks arity and control-flow placement, and resolves record
constructors. Dynamically typed values have strict runtime operations. Fields
are checked at runtime. Record operations lower to generic internal ABI calls;
no programmer-defined record name is special to the runtime.

`ir.rs` constructs functions and basic blocks with jumps, conditional branches,
PHI values, calls, returns, iteration, loads/stores, and explicit ownership.
Boolean short circuit is actual branch control flow. The LLVM backend emits
native functions and calls native runtime primitives for values. Argument arrays
are allocated once in function entry, not repeatedly inside loop bodies.

`runtime/lib.rs` supplies exact arithmetic, strings, lists, records, result/error
values, console/files, and a common iterator interface. Handles are reference
counted, copy-on-write at the language level, and released at scope exit,
reassignment, break/continue, and return. A native exit check detects leaked
value handles in compiler-generated code. There is no AST or source evaluator.

`math.rs` is a frozen compatibility library over the shared expression AST.
Its compile-time exact affine transformation has no role in runtime variable
arithmetic. Legacy solve statements lower to ordinary text output.

`cli/main.rs` orchestrates source loading, diagnostics, linking, and execution.
`lsp/main.rs` transports diagnostics and unsaved source overlays; the extension
does not implement another parser. Invalid projects never reach native execution.

Current tradeoffs: dynamic value boxing, list copies on mutation, linear record
field lookup, full project rechecks, no persistent compilation cache, no static
type inference, and line-only runtime errors. These need measurement and future
work; they are not hidden behind production-readiness claims.

---

[Hydrogen language guide](../spec/accepted/language.md) · [Runtime ABI](RUNTIME_AND_FFI.md)
