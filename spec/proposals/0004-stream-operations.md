# SwiftAPI input operations · approved proposal

Approved by the language owner on 2026-12-27. Use existing qualified calls and records. These proposed
operations would require new versioned runtime symbols. Keep existing
IncomingStream, Form, Upload and hydro_swift_input_v1 behavior.

## Explicit decoding

Propose `call decodeUtf8 from web with bytes` for a complete byte value.
Return a result containing text on strict UTF-8 success. Reject malformed
sequences, overlong encodings, surrogates, incomplete sequences and non-byte
arguments with an explicit error. Preserve embedded zero, Unicode scalars
and a leading byte order mark. Do not normalize or substitute characters.
The input remains usable. Enforce the existing text size ceiling.

Propose `call readTextChunk from web with stream` for incremental decoding.
On the first read, select either text or binary consumption for the handle.
Reject subsequent mixing. Text reads retain at most three trailing bytes
until another chunk completes the scalar. Continue reading if the current
fragment has no complete scalar. Return a successful nonempty string or
nothing only at clean EOF. An incomplete scalar at EOF is a decoding error.
Transport failure, cancellation and size errors take precedence over
incomplete text. Latch terminal results for subsequent reads. Preserve the
one-slot queue, deadlines and single-consumer ownership.

## Multipart delivery

Propose `new MultipartStream from web with chunkBytes, totalBytes, partBytes`
as an opt-in route body. Apply the same header, file and field limits as
Form. Parse a boundary from the request media type. Expose the body as
a request-local opaque handle. Propose `call nextPart from web with stream`
returning a result with a record containing name, filename, contentType
and a part handle, or nothing after the final delimiter. Use nothing for
a missing filename. Metadata is untrusted. No file is created.

Read the part with the existing readChunk operation. Return nothing only
at the validated end of this part. A second nextPart before that point
returns an error without consuming data. After exhaustion, old handles
cannot advance another part. Cancelling the parent or part aborts the whole
body. Failed framing, malformed headers, premature EOF and limit failures
are sticky. Deliver empty parts as normal metadata followed by EOF.
Use the same bounded scheduler admission as IncomingStream. Release
the producer on request teardown and never keep pointers into network frames.

Require native tests for split UTF-8, invalid input, interleaved consumers,
body and part cancellation, fragmented boundaries, partial uploads and
concurrent progress. The existing materialized endpoints remain available.

---

[Hydrogen CLI](../../docs/CLI.md) · [Accepted Hydrogen syntax](../accepted/language.md)
