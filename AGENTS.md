# Hydrogen engineering rules

Read spec/accepted/language.md and spec/grammar/hydro.ebnf before modifying the frontend.
Never add user-facing Hydrogen grammar merely to make an example easier to implement.
Update accepted syntax only when the language owner has approved it. Proposals are not accepted syntax.
Keep parsing, semantics, mathematics, lowering, backend, runtime, and editor transport separate.
Invalid source must never execute. No AI, source eval, sentence lookup, or generated high-level-language execution.
Run cargo fmt --check, cargo clippy --all-targets -- -D warnings, cargo test, and scripts/acceptance.ps1.
Public installations must expose hydro.exe; Rust's internal crate/bin identifier is hydro.
Describe implemented, experimental, and planned capabilities honestly.

---

[Hydrogen](README.md) · [Verification instructions](docs/VERIFICATION.md)
