# Native asynchronous functions in Hydrogen · approved proposal

Approved by the language owner on 2026-12-27. Existing ABI 4 imports remain supported.

## Syntax and checking

Add a top-level declaration and a primary expression. Keep existing statement
terminators, grouping, argument precedence and qualified module calls.

    async_function = "Async", "function", name, ["using", names], ".", body, "End", "function", "." ;
    await_expression = "await", primary ;

For example, an async function could use
`Let reply be await (call fetchLater from helpers with key).`
A nested await binds to its primary before arithmetic. Parenthesize a call
with arguments to delimit it from surrounding operators. Await is legal in
async function bodies only. Async declarations use ordinary exports, arity,
lexical scopes and recursion. An async function may call a synchronous one.
A synchronous caller cannot start an async call. Require an async call as
the immediate operand of await, including imported calls. Reject awaiting a
synchronous value, returning a future, storing one, passing it as an argument
or collecting it in a record or list. This first version has no detached
tasks, implicit spawning, shared futures or blocking wait. Keep ordinary
identifiers usable where the parser can disambiguate them. Existing calls,
including calls to a function named await, keep their meaning.

An async function returns an ordinary value or nothing on fallthrough.
The internal call result is a single-owner future of that value. Await
consumes it once and yields the payload. An async return of a Hydrogen result
preserves its success or failure variant. Await performs no implicit unwrap,
exception conversion or retry. Existing If, succeeded, unwrap and Return
remain the recovery and propagation mechanism. Runtime type errors retain
ABI 4 fatal behavior until separately approved. A cancellable operation
that reports an ordinary operational error returns a result with an error
code. Cancellation of the enclosing task ends its execution without running
additional user statements.

## Execution and ownership

Use the existing resolved function IDs and lexical slots. Record effect
and suspension sites in HIR. Split ownership IR at each await and retain
the continuation index, live locals, temporary operands, iterator position,
return destination and child future in an owned frame. Evaluate arguments
and expression operands left to right exactly once. Keep short-circuit
branches lazy. On resumption continue after the suspended operation, with
the same exact rational values, nominal records and copy-on-update lists.
Set, Set item and Set field update the binding only after the right-hand
side completes. Break, Continue, Return and fallthrough use existing scope
drops. Count suspended and running calls together against the depth limit.
Do not keep a pointer to a native stack slot or a borrowed ABI argument
across a suspension. No references to another task's mutable locals exist.

LLVM emits separate entry, poll and destruction functions for async bodies.
Synchronous function signatures stay unchanged. A new versioned ABI uses
opaque owned frames, a borrowed poll context and a single owned result on
Ready. Pending returns no value and registers a wake before checking
readiness again. A wake schedules at most one runnable entry and cannot
poll a frame concurrently. Poll and destruction are mutually exclusive.
The runtime owns the frame until completion or cancellation, invalidates
late wakes and drops each initialized slot once in reverse acquisition order.
An outstanding child is cancelled and joined before its parent releases
dependent values. Native callbacks must never unwind across the C boundary.

## SwiftAPI integration

Resolve async handlers, factories and hooks as distinct callback kinds.
Keep synchronous routes and existing service contracts. A request owns
its task, input and response lifetime, request cache and cleanup stack.
Application factories finish before publication. Request services remain
available through all consumers, including response producers. Transients
are owned per resolution. Reject application dependencies on shorter scopes.
A failed or cancelled factory publishes nothing. Unwind completed acquisitions
in reverse order and finish release before dropping the enclosing scope.
Shutdown stops admission, signals cancellation, waits for active consumers,
then runs shutdown hooks and releases application services. Pending tasks
must release admission. Running native code is cooperative and cannot be
forcibly stopped. A deadline signals cancellation and does not free live
frames. Cleanup has its own bounded execution capacity and must report
failure without replacing the original cause.

Use bounded runnable queues and a per-server cap on admitted and suspended
tasks. A pending read releases its execution slot while retaining admission.
The owner separately approved `await (call readChunkAsync from web with stream)`
on 2026-12-27. It awaits the existing bounded body channel without blocking a
worker and preserves the bytes, nothing and STREAM failure contract of readChunk. Ordinary
synchronous calls may block and must stay on bounded native workers.

## Acceptance

Require parser and semantic rejection tests, IR ownership checks for each
exit, LLVM linking and real native requests that suspend and resume across
module calls, nested loops, short-circuit expressions and partial arithmetic.
Exercise cancellation before first poll, during registration, after wake,
during dependency initialization, during stream delivery and during shutdown.
Verify exactly-once cleanup and bounded queues under load. Compare synchronous
baseline results and ABI exports on Linux and Windows before acceptance.

---

[Hydrogen CLI](../../docs/CLI.md) · [Accepted Hydrogen syntax](../accepted/language.md)
