Historical proposal: superseded by the owner's 2026-09-11 directive. See spec/accepted/language.md for implemented syntax.

# Proposal 0001: next language-design decisions â€” NOT ACCEPTED

Purpose: permit runtime computation, reusable functions, and control flow.
Owner approval is required before these forms enter the grammar.

Possible candidate forms for discussion only:

```text
Let count be 10.
Set count to count + 1.
If count > 5 then
    ...
End if.
```

No compiler acceptance is implied. Alternatives could use explicit declarations or different English connectors.
Resolve block termination, title interaction, keyword case, mutable versus immutable bindings, shadowing, equality versus assignment, type inference, and overflow before acceptance.

Functions need a defined parameter/result model, recursion policy, call grammar, local scope, return behavior, and errors for arity/type mismatch. Decide whether comparisons are Boolean expressions separately from symbolic inequality solving. Mathematical symbols currently do not resolve runtime variables.

Loops require exact entry/exit and break/continue semantics. Define lexical scope and resource lifetime before concurrency or native handles. Imports need module identity, visibility, cycles, and duplicate-name rules before package resolution.

For each accepted proposal, require grammar productions, positive/negative examples, ambiguity analysis, semantic rules, diagnostic codes, compatibility notes, tests, and documentation. The next engineering step is typed runtime value/CFG design once the owner selects these rules.

---

[Hydrogen CLI](../../docs/CLI.md) · [Accepted Hydrogen syntax](../accepted/language.md)
