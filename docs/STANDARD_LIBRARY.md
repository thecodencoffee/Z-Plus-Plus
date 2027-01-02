# Standard library, ABI 4

Use `call name with argument, argument` in an expression or `Call name ... .`
as a statement. Parenthesize nested calls and list/record constructors.

| Function | Arguments | Behavior |
|---|---|---|
| input | none | Read one UTF-8 console line; EOF is a fatal error |
| integer | value | Convert number or decimal text to an exact integer; reject fractions |
| number | value | Convert number or decimal text to an exact rational |
| text | value | Explicit deterministic display conversion |
| length | text or list | Unicode scalar count or element count |
| append | list, value | Return a list with a new final element |
| read | path | Read UTF-8 file; failure is fatal |
| write | path, text | Replace/write UTF-8 file; failure is fatal; return nothing |
| split | text, separator | Return text parts; separator must be nonempty |
| join | list of text, separator | Join text values; no implicit conversion |
| range | start, end | Lazy ascending integer range, end excluded |
| absolute | number | Exact absolute value |
| floor | number | Greatest integer no larger than input |
| contains | text/list, value | Substring or value membership |
| success | value | Create a successful result |
| failure | error | Create a failed result |
| succeeded | result | Read success Boolean |
| unwrap | result | Read payload: value on success, error on failure |
| error | code, message | Create a structured error from two text values |
| errorCode | error | Read error code |
| errorMessage | error | Read error message |
| readResult | path | Read text as a result; ReadError on OS/UTF-8/size failure |
| writeResult | path, text | Write as a result; WriteError on OS failure |
| numberResult | value | Convert as a result; NumberError on invalid conversion |

`unwrap` is payload extraction on either result variant, not an operation that
throws when a result failed. Check `succeeded` before interpreting the payload.
Propagate a result using ordinary `Return result.`; transform errors with
`error` and `failure`. No new sentence syntax is needed for each error kind.

```text
Let result be call numberResult with "not a number".
If call succeeded with result.
    Print call unwrap with result.
Else.
    Print call errorMessage with (call unwrap with result).
End if.
```

List and record updates replace a binding with a modified copy; other values
stay unchanged. Text indexing and iteration operate on Unicode scalar values,
not grapheme clusters. Runtime primitives implement values and OS operations;
sorting, graph search, scheduling, and other algorithms belong in Hydrogen libraries.

---

[Hydrogen language guide](../spec/accepted/language.md) · [Command line](CLI.md)
