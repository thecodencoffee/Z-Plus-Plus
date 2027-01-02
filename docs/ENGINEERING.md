# Hydrogen engineering notes

These results predate the Hydro command and file extension migration. Names in this report are normalized. For exact historical reproduction use the benchmark harness and source filenames at commit 66e5d46.

The base is the original repository main at
`1a69e8df7fcd51491b791c8143aff7386e54d6dc`. The reference below is
[Blood dev at 98fbaff](https://github.com/anomalyco/blood/tree/98fbaff2ec81bf4e3448f64cf2a6ee19dee3e4c8).
No Blood source or dependencies were imported. These are selected implementation
findings, not exhaustive coverage of Blood's compiler or performance claims.

## Decisions and boundaries

* Blood's `compiler/syntax/parse/lex.blood` uses two ASCII masks in
  `is_ascii_word`. Its `lex_skip` bounds an eight-space load by the input
  length. Hydrogen's `compiler/lexer.rs` records trivia and physical lines.
  A bulk skip would still have to preserve token boundaries, CRLF and source
  positions. The stock workload gave little reason to prioritize lexing.
* Blood's `compiler/syntax/parse.blood::take_token` can move heap-backed
  text on forward-only consumption. Hydrogen already retains source spans
  instead of owned token text. In `compiler/project.rs`, the equivalent
  single-consumer opportunity was the complete parsed module. Graph visitation
  consumes imports. Linking consumes bodies once in dependency order. The
  original exports must remain available to subsequent importers and to
  semantic bindings used by the LSP. A partial move keeps those exports and
  avoids both recursive Program clones, including on single-file checks.
* `std/arena.blood::Ordinal` separates dense indices by type. Blood's
  `compiler/query/intern.blood::InternSubject` includes observations, guards
  and specialized subjects, with exact comparison required after hash hints.
  `compiler/query/dag_wave.blood::run_frontier_dag` admits settled answers
  across immutable epochs and drains on gaps. Hydrogen's graph is per request,
  with filesystem overlays, canonical paths and negative import results.
  A pathname-only cache would reuse stale editor input. A shared cache would
  need invalidation of missing files, imports, diagnostics and export visibility.
  No persistent cache or task scheduler was introduced.
* Blood's `compiler/check/check/env.blood::unify` delegates to `unify_rel`
  with a read relation. Hydrogen's `semantic::analyze` resolves slots,
  arity and control flow while generic value operations remain dynamic.
  Blood's `compiler/link/link.blood::hash_rows` reserves capacity and
  preserves first occurrence. Hydrogen must retain deterministic dependency
  initialization and cannot reorder linked functions based on hash iteration.
* Blood's `compiler/llvm/ir.blood::inst_ir3` delegates to
  `compiler/llvm/llvm_rt_views.blood::emit_ir4`, appending template slices,
  substitutions and optional debug locations directly to a mutable output.
  Hydrogen now writes formatted instructions into its existing String using
  Rust's formatting machinery. Byte literals reserve three characters per
  byte and write uppercase hex digits, including for NUL and non-ASCII UTF-8.
  The earlier independent project experiment `abea8e7294747b772231fe17ed6b33294e3e6cb8`
  covers this same escaping optimization. Its CI measurements do not measure
  this branch. The output still contains the original ownership operations,
  native target selection, block order and precision-preserving numeric text.
* Blood's `compiler/llvm/buf.blood::buf_handle_load` treats 32-bit layout
  separately and explains why allocator reuse constrains alias metadata.
  Hydrogen passes reference-counted opaque pointers. Its `runtime/future.rs`
  owns child tasks and slots. `runtime/swiftapi/input.rs` uses bounded
  channels and abort handles. Replacing this with unique-buffer assumptions
  or relaxing drop ordering would risk lifetime and cancellation bugs.
  Blood's `std/tasks.blood` distinguishes live scheduling from inline
  deterministic execution. Work stealing would require a separate study of
  workload size and ordered diagnostics. Neither LLVM optimization flags nor
  parallelism were changed.
* The Blood development backend also has a standalone ELF64 writer
  (`compiler/dev_x64/elf.blood::standalone_emit_image`). Its provider path
  (`compiler/dev_x64/provider.blood::build_missing_modules`) groups missing
  LLVM modules by worker count, at most 16 jobs, and ordinarily 24 MiB per
  batch. Hydrogen emits one module per CLI build. There is no corresponding
  batch of independent modules and a native object writer would introduce
  platform-specific maintenance. The existing LLVM and system linker paths
  remain in place.

## Linux measurement protocol

Baseline as above, Hydrogen `9c875672bab39cfdec28b44372ce087f1c31ada3`.
Debian 13 x86-64, AMD EPYC 9V74, container quota 2 CPU equivalents and
8 GiB, CPU 1 affinity, Rust 1.101.0 (4fe83d837), Cargo 1.101.0, LLVM llc
19.1.7, GCC 14.2.0. Stock release LTO and stripping, no SwiftAPI features.
With both checkouts, run `cargo build --locked --release` and
`cargo bench --locked --bench frontend` in each. Use the benchmark executable
paths printed by Cargo, not Cargo's compile time. Keep each runtime in the
corresponding release directory. From the Hydrogen checkout run twice:

```sh
export HYDRO_LLC="$(command -v llc)"
# Set the baseline and measured compiler LLVM variables from their respective revisions.
export GNU_TIME=/usr/bin/time
taskset -c 1 python3 benchmarks/compare.py "$OLD_BENCH" "$NEW_BENCH" \
  "$BASE_DRIVER" "$MEASURED_DRIVER"
```

The Linux script alternates order each pair. One discarded warm-up pair and
12 measured pairs per trial. Each frontend process averages 20 iterations
of 1,000 assignments plus initialization, emitting Windows LLVM text only.
The benchmark skips the project graph. The separate CLI check uses 20,000
assignments with full graph and lowering. Build includes Linux llc and cc
link time. Native includes process startup and the small factorial sum in
main.hydro, validated against 153. GNU time samples peak RSS in separate runs.
The Blood build was suspended during paired measurements. Wall-clock outliers
from the shared host remain in the data. Raw observations, sample variances,
medians and deltas are in [trial one](../benchmarks/linux-x64.json) and
[trial two](../benchmarks/linux-x64-repeat.json), baseline first.

| Metric | First median pair | Change | Repeat median pair | Change |
|---|---:|---:|---:|---:|
| frontend wall ms | 52.389 → 46.075 | -12.05% | 48.093 → 43.209 | -10.16% |
| frontend peak kib | 4110.000 → 4524.000 | +10.07% | 4112.000 → 4500.000 | +9.44% |
| frontend lex us | 92.000 → 77.500 | -15.76% | 89.500 → 79.500 | -11.17% |
| frontend parse us | 264.000 → 253.000 | -4.17% | 242.000 → 229.000 | -5.37% |
| frontend semantic us | 360.000 → 411.000 | +14.17% | 380.000 → 398.000 | +4.74% |
| frontend solve/lower us | 262.000 → 223.000 | -14.89% | 238.000 → 197.500 | -17.02% |
| frontend LLVM emission us | 1080.000 → 895.000 | -17.13% | 1017.000 → 844.500 | -16.96% |
| check wall ms | 59.317 → 45.913 | -22.60% | 56.305 → 41.522 | -26.25% |
| check peak kib | 51220.000 → 40946.000 | -20.06% | 51348.000 → 40886.000 | -20.37% |
| build wall ms | 61.668 → 61.124 | -0.88% | 51.689 → 57.045 | +10.36% |
| build peak kib | 35814.000 → 35804.000 | -0.03% | 35786.000 → 35804.000 | +0.05% |
| native wall ms | 1.048 → 1.020 | -2.73% | 0.985 → 0.987 | +0.23% |
| native peak kib | 1220.000 → 1196.000 | -1.97% | 1220.000 → 1196.000 | -1.97% |

The initial post-rename trial showed slower tokenization. The final lexer
reserves roughly one token per two bytes up to 16,385 slots including EOF.
Large sparse titles cannot cause an unbounded initial reservation. Lowering
now locates lines without counting scalar columns, and UTF-16 lookup counts
only the requested column. The benchmark's semantic stage and frontend RSS
regressed in both final trials. No semantic pass changes were made beyond
renaming. These data do not isolate the cause. Large-file check RSS decreased
in both runs. Build and native timings changed direction between runs. No
inference about incremental builds, sustained throughput or other hosts follows.

Default release artifacts in bytes were 1,644,080 → 1,601,920 for the CLI,
1,109,776 → 1,095,632 for the LSP and 530,328 → 530,520 for the runtime.
The old and new drivers emitted equivalent LLVM text for main.hydro and 27
example sources after normalizing only the ABI comment, entry and symbol
prefix. This comparison used identical inputs for both drivers.

## Reference workload and limits

Blood's official GitHub release v0.0.30 (seed b47e811c, store 0a10e4f8)
accepted the [comparison package](../benchmarks/blood/main.blood) and its
recursion test. From that folder, run `blood check`, `blood test` and
`blood build -o /tmp/seed-comparison`. This compiler is distinct from the
pinned upstream checkout. Both programs sum factorials from 1 to 5 and
print 153. Blood uses fixed-width integers, while Hydrogen uses exact
rational operations and a shared runtime. Both are release builds with
their own default optimizers. The static input may allow constant folding.
The [seed samples](../benchmarks/blood/seed.json) measure launch through exit,
including stdout, with the Blood executable first. Medians were 0.896 and
1.325 ms. File sizes exclude the Hydrogen shared library. These measurements
do not establish compiler or arithmetic throughput.

## Validation scope

* Git object inventories covered all 206 baseline and 9,637 reference paths.
  Six and 82 respectively were binary or non-UTF-8. The baseline binaries
  were logo rasters and archived screenshots. Cargo and npm locks, third-party
  platform icons and license, archived owner material and generated Blood
  fixtures were included in the scan. This was a mechanical read of all
  objects and a selective manual review of source, not line-by-line coverage.
* The baseline default suite passed 55 tests with 34 ignored. Hydrogen passed
  59 with the same 34 ignored. The separate all-feature run passed 84 with
  34 ignored, then the SQLite native run passed all 34. These overlap the
  default suite. `scripts/swiftapi-verify.sh` also checked the project template,
  client regeneration, dev recovery, OpenAPI, Chromium interactions, static
  export and bundle relocation. `scripts/swiftapi-postgres.sh` passed three
  tests against PostgreSQL 17.12 and checked concurrent migration and drift.
* Formatting and Clippy with warnings denied passed for default and all
  features. The release CLI installed with `cargo install --locked --offline
  --path . --root /tmp/cargo-install --target-dir target` and the separately
  copied matching shared library ran main.hydro. Use HYDRO_LLC on Linux.
* The extension packaged with npm ci and npm run package. Its extension-host
  test passed on VS Code 1.151.1 under Xvfb with a fresh user directory and
  the host's Chromium sandbox disabled for this isolated test. This ran
  before the final lexer and line lookup changes. The final Rust LSP tests
  passed. Windows installer, registry, MSVC, PowerShell and macOS were not
  exercised on this Linux worker. Earlier Windows CI for the byte escape
  experiment does not cover the renamed artifacts.

## Pinned Blood follow-up

The default compiler self-build hit the 8 GiB cgroup limit (exit 137).
With the staged checkout, `BLOOD_JOBS=1 blood build --dev blood.drive.main
-o /tmp/blood-dev-new` succeeded at 98fbaff2ec81bf4e3448f64cf2a6ee19dee3e4c8
with 3,511,484 KiB peak RSS. Upstream dev subsequently moved to
08e7f618a019ba6ec29015acbf91a1658c72fb74, which was fetched but not built.

The resulting compiler identified as 2027.1.1. A separate workspace with
members std (pinned source) and app (comparison package) passed check and
one recursion test. The default release build of paired_example.main printed
153. With the same native comparison protocol, [pinned observations](../benchmarks/blood/pinned.json)
were 1.285 ms for Blood and 2.343 ms for Hydrogen. Hydrogen wall-time sample
variance was 93.64 ms². These noisy startup observations do not establish
a general speed ratio. Both programs were timed after compilation.

---

[Hydrogen language guide](../spec/accepted/language.md) · [Verification](VERIFICATION.md)
