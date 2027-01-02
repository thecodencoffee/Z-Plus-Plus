# Hydrogen English computation core — 0.2 alpha

Authority: the owner's general-purpose directive of 2026-09-11. Implement
user-written programs using English constructs and mathematical expressions.
This extends the 0.1 language and supersedes the old proposals. The latest
directive requires preserving working older source compatibility.

All statement lines, including block openers and closers, end with a full stop.
Indentation is cosmetic. Titles start with `# ` and may omit the final period.
Source, text, and paths use UTF-8. Names use ASCII letters, digits, underscores.

```text
Function factorial using n.
    If n is at most 1.
        Return 1.
    End if.
    Return n * (call factorial with n - 1).
End function.
Print "Enter a number:".
Let limit be call integer with (call input).
Print call factorial with limit.
```

Constructs: `Let name be expression.`, `Set name to expression.`,
`Print expression.`, `If condition. ... Else. ... End if.`,
`While condition. ... End while.`, `Break.`, `Continue.`,
`For each name in expression. ... End for.`,
`Function name using parameter, parameter. ... End function.`,
`Return expression.` or `Return.`, and `Call name with argument, argument.`.
Omit using/with for zero parameters/arguments. Expressions use lowercase `call`.
Group nested calls with parentheses to delimit their arguments.

Lists: `empty list`, `list of expression, expression`, `item index of collection`,
and `Set item index of name to expression.`. Indexes begin at zero. Composite
arguments can be grouped: `call append with values, (list of 1, 2)`.

Values are dynamically typed: arbitrary-precision exact rational numbers,
Unicode text, Booleans, lists, and `nothing`. Names and function arity are checked
at compile time. Runtime type, bounds, arithmetic, and I/O errors report a source
line and nonzero status. There is no implicit text conversion or truthiness.
`+` adds numbers or concatenates text. Mathematical `+ - * / % == != > >= < <=`
are supported. Remainder requires integers and takes the dividend's sign.
Division by zero is an error; arithmetic does not wrap at machine integer sizes.

English comparisons: `is equal to`, `is not equal to`, `is greater than`,
`is less than`, `is at least`, `is at most`. Boolean `and`/`or` short-circuit.
Precedence: primaries/call/index, unary signs, multiplication/division/remainder,
addition/subtraction, one comparison, `not`, `and`, `or`. Arithmetic associates
left; comparisons do not chain. Quoted text uses JSON escapes. Decimal points
require a following digit; periods in text are data, not statement terminators.

Scopes are lexical. Duplicate local declarations fail; Set requires an existing
binding. Nested scopes may shadow names. Functions have their own scopes, allow
forward/recursive calls, and do not capture top-level variables. Pass those as
arguments. Falling through returns nothing. Return requires a function;
Break/Continue require a loop in the current function. Functions are top-level
declarations, not first-class values. Lists have value semantics.

Builtins: input, integer, number, text, length, append, read, write, split, join,
range, absolute, floor, contains. They use the same English call grammar.
See docs/STANDARD_LIBRARY.md for contracts. Source is never evaluated by runtime.

Resource limits: 1 MiB source, 1024-byte literals, 64 nested blocks/expression
calls, 256 expression terms per statement, 256 nested runtime function calls.
Native target: Windows x86-64. Build produces a native executable plus its native
runtime DLL; distribute both without source/compiler/LLVM. No Python, Node, AI,
or network service is used by the installed toolchain.

Iteration uses one iterator interface for lists, Unicode text, and lazy ascending
integer ranges. `call range with start, end` excludes end, stores no expanded
list, and has no iteration-count cap. A For binding is local to its body.

Modules: `Use "relative.hydro" as helpers.` and `Export functionName.` are top-level
declarations. Call an exported function with `call name from helpers with args`.
Imports resolve relative to the importing file; cycles are errors. Dependencies
initialize once in depth-first source order before the entry module. Functions
are private unless exported. Module initializers have local variables; functions
receive state through arguments. A project is limited to 256 modules.

Records: `Structure Cargo with label, mass.` declares a programmer-defined type.
`new Cargo with "ore", 7` constructs it; `field mass of cargo` reads a field;
`Set field mass of cargo to 9.` updates the named binding with a modified copy.
Types may be exported and constructed with `new Cargo from models with args`.
Constructor arity and duplicate fields are checked before execution. Field
existence and operand types are checked at runtime. Records have value semantics
and nominal identity: records of different declared types never compare equal.
Methods, inheritance, static annotations, and generics are not implemented.

Errors: `call error with code, message` creates an error value. `success` and
`failure` wrap payloads in explicit result values. `succeeded` reads the variant;
`unwrap` extracts either the success payload or the failure error. Propagation
uses ordinary Return, and recovery uses If. `readResult`, `writeResult`, and
`numberResult` provide recoverable standard-library operations. `errorCode` and
`errorMessage` inspect errors. This is result-based handling, not exceptions.

Asynchronous functions approved on 2026-12-27 use `Async function name using
parameters.` and `End function.`. They can call ordinary functions and must
immediately await any asynchronous call. `await` binds to the next primary.
Use `await (call work from helpers with value)` to delimit arguments.
The result is the returned value, including any success or failure wrapper.
Await is legal only in an async body. Futures cannot escape into other values.
Ordinary names such as `call await` retain their meaning. See the
[execution contract](../proposals/0003-native-async.md).

SwiftAPI input operations approved on 2026-12-27 use ordinary qualified calls.
`decodeUtf8` strictly decodes bytes and `readTextChunk` selects incremental
text consumption for an IncomingStream. The first read fixes the mode.
`await (call readChunkAsync from web with stream)` uses the binary contract
and releases the worker while awaiting input.
`MultipartStream` and `nextPart` expose bounded request-local part handles.
See [input contracts](../proposals/0004-stream-operations.md).

Compatibility: `Find inequalities of expression.` remains supported for the
original single-variable exact affine subset. It uses the same expression AST
and parser, with numeric coefficient adjacency only in that specialized context.
Its symbols do not resolve runtime variables. No new variations are being added.

---

[Hydrogen CLI](../../docs/CLI.md) · [Hydrogen language status](../STATUS.md)
