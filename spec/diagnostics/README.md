# Diagnostic registry

| Code | Meaning |
|---|---|
| H0001 | Invalid character |
| H0002 | Unterminated quoted text |
| H0003 | Source/numeric resource limit |
| H1001 | Missing statement period |
| H1002 | Unexpected token or missing grammar token |
| H1003 | Missing/malformed expression |
| H1004 | Required whitespace/title text missing |
| H1005 | Expression complexity limit |
| H2001 | Multiple mathematical symbols |
| H2002 | Invalid exact literal |
| H2003 | Unsupported mathematical symbol |
| H2004 | Undefined or unsupported affine operation |
| H3001 | CLI input, filesystem, or backend failure |

Frontend diagnostics have byte spans with source IDs. Terminal positions use Unicode scalar columns; LSP ranges use UTF-16 code units. LSP and CLI use the same frontend records. Missing-period diagnostics include a deterministic help message. Recovery occurs at a physical newline. Text alignment with tabs/wide glyphs is not yet display-width aware.

---

[Hydrogen CLI](../../docs/CLI.md) · [Accepted Hydrogen syntax](../accepted/language.md)
