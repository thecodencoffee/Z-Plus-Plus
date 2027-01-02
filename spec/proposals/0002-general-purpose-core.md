# Proposal 0002: general-purpose computation

Status: **HISTORICAL PROPOSAL, SUPERSEDED by the owner's 2026-09-11 directive**.
The current implemented grammar and limitations are in ../accepted/language.md
and ../STATUS.md. Candidate forms below are retained as design history only.

This is a concrete response to the owner's requirement that programmers create
their own algorithms rather than select the operations already implemented by
the language author. It supersedes proposal 0001's illustrative candidates if
accepted. Approval does not imply that implementation or validation is complete.

## What changes

The current alpha accepts symbolic inequalities and lowers their compile-time
solutions into output instructions. It cannot yet express general computation.
That limitation is explicit: the present IR only contains `Write`.

This proposal adds runtime values, mutable bindings, branching, iteration,
user-defined functions, recursion, text, lists, and input/output. Programs will
compute from user inputs at runtime. The compiler must generate operations and
control flow, not precompute answers to examples or dispatch complete sentences.

"General-purpose" means users can compose these primitives into new algorithms.
It does not mean arbitrary English is executable, incorrect programs return an
intended answer, or every operating-system/application library already exists.

## Candidate source syntax

All statement lines, including block openers/closers, end with a full stop.
Indentation is cosmetic. Titles keep their existing optional-period behavior.

```text
# An algorithm written by the programmer
Print "Enter a nonnegative integer:".
Let limit be integer(input()).
Let result be 1.
Let counter be 1.
While counter <= limit.
    Set result to result * counter.
    Set counter to counter + 1.
End while.
Print result.
```

Input `5` yields `120`; input `7` yields `5040`. Those results must arise from
the generated loop, multiplication, input conversion, and output operations.
There must be no factorial builtin needed for this program.

Reusable functions and recursion:

```text
Function factorial(n as Integer) returns Integer.
    If n <= 1.
        Return 1.
    Else.
        Return n * factorial(n - 1).
    End if.
End function.

Print factorial(integer(input())).
```

Collections and runtime decisions:

```text
Let values be [13, 5, 21, 8].
Let index be 0.
Let largest be values[0].
While index < length(values).
    If values[index] > largest.
        Set largest to values[index].
    End if.
    Set index to index + 1.
End while.
Print largest.
```

These examples are candidates for approval, not valid programs in alpha 0.1.

## Grammar additions

The following productions describe the requested approval surface. Before
implementation is accepted, integrate them into the canonical grammar with
explicit whitespace and physical-newline terminals as in the existing spec.

```ebnf
declaration = "Let", name, ["as", type], "be", expression, "." ;
assignment = "Set", target, "to", expression, "." ;
target = name | target, "[", expression, "]" ;
print = "Print", expression, "." ;
call_statement = call, "." ;
conditional = "If", expression, ".", body,
              ["Else", ".", body], "End", "if", "." ;
loop = "While", expression, ".", body, "End", "while", "." ;
break = "Break", "." ;
continue = "Continue", "." ;
function = "Function", name, "(", [parameters], ")",
           "returns", type, ".", body, "End", "function", "." ;
parameters = parameter, {",", parameter} ;
parameter = name, "as", type ;
return = "Return", [expression], "." ;
call = name, "(", [arguments], ")" ;
arguments = expression, {",", expression} ;
list = "[", [arguments], "]" ;
index = primary, "[", expression, "]" ;
type = "Integer" | "Number" | "Boolean" | "Text" | "Nothing"
     | "List", "(", type, ")" ;
```

`body` is zero or more complete statements/titles with physical line boundaries;
function declarations are top-level only. Each block delimiter is a separate
line. Keywords require separation from adjacent names. Calls/indexes are postfix
expressions; call arguments and list elements use commas. Trailing commas are
not included in this proposal.

Runtime expressions include literals, declared names, calls, indexing,
parentheses, arithmetic `+ - * / %`, unary signs, comparisons
`== != > >= < <=`, and Boolean `not`, `and`, `or`.
Precedence from tightest to loosest: call/index, unary signs, multiplication/
division/remainder, addition/subtraction, one comparison, `not`, `and`, `or`.
Arithmetic is left-associative; `and` and `or` short-circuit left to right.
Comparisons cannot chain. Boolean literals are `true` and `false`.

Names use ASCII `[A-Za-hydro_][A-Za-z0-9_]*`, case-sensitive. Keywords, type names,
and builtin names are reserved at their specified spellings. Unicode is supported
in text, titles, paths, and input; broader identifier rules require a decision.

Quoted text gains escapes `\"`, `\\`, `\n`, `\r`, and `\t`. Unknown escapes
are diagnostics. Physical multiline literals are excluded initially. Periods
inside text never terminate statements. Unary signs remain separate tokens.

## Types, scope, and meaning

* Static types, inferred from a declaration initializer unless `as` is supplied.
  Function parameter and return types are explicit. No implicit text/Boolean
  conversions or truthiness. Integer-to-Number widening is allowed.
* Integer uses arbitrary precision; Number uses exact rational arithmetic.
  `/` produces Number. `%` requires Integers and uses a remainder with the
  dividend's sign. Zero divisors raise runtime errors. Arithmetic cannot wrap.
* `+` accepts numeric operands or two Text operands. Other arithmetic requires
  numbers. Ordering supports numbers; equality supports numbers, Boolean, and
  Text. Text equality compares Unicode scalar sequences without normalization.
  Collection equality is excluded initially.
* Bindings are mutable but retain their inferred/declared type. A declaration
  evaluates its initializer once. An assignment requires a previously declared
  binding. Scope is lexical; blocks create scopes; duplicate declarations in
  one scope fail. Nested shadowing is allowed; initializers resolve outside the
  newly declared binding.
* Function declarations are resolved before top-level execution, permitting
  forward calls and recursion. Arguments evaluate left to right and bind to
  fresh locals. Functions can call other functions and builtins but cannot
  capture mutable top-level bindings. Pass required data explicitly. All paths
  in a non-Nothing function must return a compatible value.
* Nothing is a no-result function type, not a null value that can be stored.
  `Return.` is valid only inside a Nothing function. `Return value.` requires
  a non-Nothing function. Bare return at top level is an error.
* If/While require Boolean conditions. A loop reevaluates its condition before
  each iteration. Break/Continue refer to the nearest enclosing loop in the
  same function. Else binds to its explicitly matched If.
* Lists are homogeneous and zero-indexed. Elements are evaluated left to right.
  Empty list declarations require a type, for example
  `Let values as List(Integer) be [].`. Indexes are Integers; negative and
  out-of-range indexes raise errors. Lists have value semantics with
  copy-on-write permitted internally; assigning one list must not unexpectedly
  mutate another binding. Indexed assignment requires a mutable list binding
  and matching element type. Cycles and first-class functions are excluded.
* Print writes a deterministic rendering and one newline. Integer and Number
  use exact decimal-integer/reduced-fraction formatting; Text writes its
  contents; Boolean uses `true`/`false`. List display uses bracketed elements
  with quoted/escaped Text elements. Nothing cannot be printed.

## Initial library functions (ordinary typed calls)

These are reusable APIs, not sentences or hardcoded application templates.

| Function | Contract |
|---|---|
| `input()` | Read one line from stdin as Text; strip its newline; EOF is an error |
| `integer(text)` | Strict signed base-10 integer conversion; invalid input is an error |
| `number(text)` | Strict signed integer/finite-decimal conversion to Number |
| `text(value)` | Deterministic rendering of a non-Nothing supported value |
| `length(text_or_list)` | Unicode scalar count for Text or element count for List |
| `append(list, value)` | Return a new List with a same-typed element appended |
| `read_text(path)` | Read a UTF-8 file; errors propagate with path/source context |
| `write_text(path, text)` | Replace/create a UTF-8 file; return Nothing; I/O errors propagate |

File APIs do only the filesystem operation requested by the running program.
They do not execute shell commands. User programs have the operating-system
permissions of their process; compilation itself does not perform these effects.
Recoverable exceptions/results need a separate approved design. Initially,
runtime errors stop execution with a nonzero status and source location.

## Compatibility with symbolic inequalities

`Find inequalities of` retains its existing exact symbolic grammar and semantics.
Its single-letter symbols remain mathematical unknowns, even if a runtime
binding has the same name. No runtime names, input calls, or new runtime
operators are accepted inside that construct without an explicit later design.
Coefficient adjacency `2x` remains exclusive to the symbolic-math grammar;
runtime multiplication uses `2*x` to avoid ambiguous variable names.
No existing valid alpha-0.1 program changes meaning.

## Compiler/runtime implementation required after approval

1. Extend tokens and AST; specify every production and diagnostic before tests.
2. Add lexical symbol resolution, typed expressions, signatures, and return checks.
3. Add function/basic-block IR with values, local storage, calls, conditional
   branches, backedges, returns, and source spans. Keep output as an effect.
4. Compile numeric/value operations and control flow through LLVM. Use a native
   runtime library for arbitrary-precision arithmetic, text, lists, and I/O.
   Runtime helpers must operate on values, never parse/evaluate source strings.
5. Define ownership at the runtime ABI: retain/release for immutable shared
   values, deterministic release of locals/temporaries, copy-on-write lists,
   cleanup on return/break/error, checked resource exhaustion. No cyclic values
   are introduced in this milestone. Publish an ABI version change.
6. Preserve native build/run, structured errors, shared LSP frontend, and
   installation packaging; extend them for new grammar and runtime linking.

Constant folding is allowed only for provably pure constant expressions. Reads,
writes, input-dependent expressions, loops, and calls must preserve runtime
behavior. No AST interpreter or host-language eval is a substitute for native IR.

## Acceptance criteria

* One compiled factorial executable handles several inputs without rebuilding.
* User-written Fibonacci, GCD, list search/sort, text processing, and file
  read/transform/write programs run without adding dedicated compiler handlers.
* Recursion, nested loops, branches, function calls, and independent scopes work.
* Different programs use the same parser productions and IR operations.
* Type errors, unknown names, wrong arity, missing returns, malformed block
  endings, missing periods, and invalid punctuation are compile-time diagnostics.
* Input conversion failures, zero divisors, out-of-bounds accesses, and I/O
  failures are tested runtime errors with nonzero exit status.
* The native program still executes with its `.hydro` source and compiler absent.
* Positive, negative, resource-lifetime, ABI, native-process, CLI, and editor
  tests pass; source/spec/docs stay synchronized.

## Subsequent work, not silently included in this approval

Modules/packages, records/custom types, recoverable error handling, public C FFI,
networking, GUI/graphics, concurrency, platform libraries, mobile/WASM targets,
and debugging require further implementation and any needed language decisions.
The core above permits arbitrary user algorithms within available resources;
it does not justify claiming all application categories are already supported.

---

[Hydrogen CLI](../../docs/CLI.md) · [Accepted Hydrogen syntax](../accepted/language.md)
