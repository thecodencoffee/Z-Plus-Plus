# Diagnostic registry

| Code | Meaning |
|---|---|
| Z0001 | Invalid character |
| Z0002 | Unterminated quoted text |
| Z0003 | Source/numeric resource limit |
| Z1001 | Missing statement period |
| Z1002 | Unexpected token or missing grammar token |
| Z1003 | Missing/malformed expression |
| Z1004 | Required whitespace/title text missing |
| Z1005 | Expression complexity limit |
| Z2001 | Multiple mathematical symbols |
| Z2002 | Invalid exact literal |
| Z2003 | Unsupported mathematical symbol |
| Z2004 | Undefined or unsupported affine operation |
| Z3001 | CLI input, filesystem, or backend failure |

Frontend diagnostics have byte spans with source IDs. Terminal positions use Unicode scalar columns; LSP ranges use UTF-16 code units. LSP and CLI use the same frontend records. Missing-period diagnostics include a deterministic help message. Recovery occurs at a physical newline. Text alignment with tabs/wide glyphs is not yet display-width aware.
