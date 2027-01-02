# Review the actual language implementation

Give a reviewer `examples/review/main.hydro`, `examples/review/algorithms.hydro`,
`spec/accepted/language.md`, and the compiler/runtime source. The two .hydro files
form one program and should stay together.

```powershell
hydro examples\review\main.hydro
# Enter 1, 2, or invalid when asked for processing capacity.
```

It computes Dijkstra shortest paths and reconstructs vertices, handles unreachable
routes, changes a copied graph, stably sorts records, schedules jobs using exact
arithmetic, validates live input with structured results, writes/reads a report,
generates primes, and computes GCD recursively. It writes
`hydro-review-report.txt` in the current working directory for valid capacity.

Expected graph distance is 20 through [0, 2, 5, 4]; changing the copied graph gives
3 while the original remains 20. Capacity 1 gives elapsed 18, four late jobs,
weighted delay 71. Capacity 2 gives elapsed 9, one late job, weighted delay 10.
Invalid numeric input is recovered as NumberError. GCD is 21.

Suggested review request:

> Audit this native programming-language implementation. Trace my Hydrogen code from
> tokenization through parsing, semantics, control-flow lowering, machine-code
> generation, and native runtime calls. Invent new names, inputs, functions,
> algorithms, and malformed programs. Check scope, ownership, short circuit,
> recursion, module visibility, nominal records, error propagation, and whether
> invalid projects execute anything. Identify concrete defects and missing
> capabilities. Judge production readiness from evidence, not the README.

`tests/review.rs` builds this program once, removes its source files, and runs the
same executable with different stdin values and an empty environment. Native
acceptance also includes generated programmer-defined identifiers and independent
expected arithmetic results. These are useful evidence, not proof of maturity.

---

[Hydrogen language guide](../spec/accepted/language.md) · [Compiler architecture](COMPILER_ARCHITECTURE.md)
