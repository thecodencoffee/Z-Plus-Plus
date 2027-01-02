# Exact mathematics

Each AST expression normalizes to `a*x + b` with arbitrary-precision rational `a,b`. Symbol tracking is separate from coefficient cancellation. Both sides normalize independently. Subtract the right side to get `a*x+b comparator 0`. For nonzero `a`, solve `x comparator -b/a`, reversing the comparator when `a<0`. For zero `a`, compare `b` with zero to produce the universal or empty real set.

HIR retains normalized left/right forms, the comparator, optional symbol, and source span. Lowering computes a structured `Solution`. Rendering produces UTF-8 output bytes in the IR. This constant evaluation is valid because the accepted language has no runtime inputs, variable bindings, or effects inside expressions. There are no stored answers. Each source expression goes through parsing and algebra.

Future runtime-dependent statements must lower to actual value/control-flow operations; they must not be shoehorned into constant output. The current IR is intentionally small.

---

[Hydrogen CLI](../../docs/CLI.md) · [Accepted Hydrogen syntax](../accepted/language.md)
