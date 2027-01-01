# Keep finstack-quant-core as one crate

**Status:** Revised 1 January 2027. No split is planned. One small extraction
stays open as a candidate and needs measured evidence and owner approval.
Facts were checked against `master` at `32c3b4bc90`.

[Master roadmap](MASTER-IMPLEMENTATION-ROADMAP-2026-12-31.md) ·
[Architecture](../../../ARCHITECTURE.md) ·
[Code standards](../../../.agents/rules/rust/code-standards.md) ·
[Econ crate plan](ECON-CRATE-SPLIT-2026-12-31.md)

## Decision

**Crate splits are minimal unless justified.** The first version of this plan
proposed four sub-crates behind an umbrella. It is withdrawn for these reasons:

- **The gain is small.** In October 2026, before `econ` existed, touching core
  cost about 15 s to check and 27 s to build across the workspace. Of the 25
  library crates, 19 use `market_data`, so they would still rebuild after a
  curve edit.
- **The build directory matters more.** In the same measurements one edit took
  163 s with a bloated `target/` and 16 s with a fresh one. Clean it before
  blaming the crate layout.
- **WASM does not benefit.** The release build optimizes the whole program, so
  more crates do not make it smaller or much faster.
- **`jsonschema` stays anyway.** The umbrella and `valuations` both use it at
  runtime. Moving it out of core removes it only from a few leaf builds.
- **Every new crate has a cost.** It adds a manifest, schema registration, test
  mapping, re-exports and an exception to the
  [single-path rule](../../../scripts/checks/check_single_path.py#L46).

## What other plans can rely on

- New core types go in `finstack-quant-core` at ordinary module paths.
- Schema code stays in
  [`core/src/schema`](../../../finstack-quant/core/src/schema). AI and UI work
  does not wait for a layout decision.
- No plan waits for this one.

## The one candidate

Move `market_data` and `cashflow` (about 32k lines) into one crate above the
rest of core. `econ`, `analytics`, `features`, `curve_fit`, `covenants` and
`arrow-interchange` use neither, so an edit to a curve would stop rebuilding
them. `econ` is about 176k lines and was not in the October measurements, so it
is the only reason to measure again.

Two parts of core refer upward in production code and must be resolved first:

- [`table_exports.rs`](../../../finstack-quant/core/src/table_exports.rs)
  holds table methods for both market-data and lower-level types;
- [`schema/artifacts.rs`](../../../finstack-quant/core/src/schema/artifacts.rs)
  registers market-data types.

Tests in `dates` and `wire` also build curves and would move.

Do not separate `math`, `schema` or a base crate. Nearly every crate uses
`math` and `dates`, so those boundaries would save almost nothing.

## Measurement and stop rule

Measure only if someone reports that curve edits are slow. Agree the threshold
before the first run.

1. Use a fresh target directory, a quiet machine and at least three matched
   trials for each layout.
2. Time one workload: touch a file in `market_data`, then build the workspace
   libraries and tests. Repeat with `mise run python-build`.
3. Record the revision, hardware, toolchain, build profile, median and range.
4. Proceed only if both medians fall by at least 25% and by at least 5 s, and
   the gain is larger than the spread between trials. These numbers are
   proposals for the owner to confirm.
5. Before the trial move, count the files and public paths that change. Results,
   schemas and host behaviour must stay the same.

If the gain falls short, delete the trial branch, record the numbers here and
close the candidate.

## Small items kept from the first version

- **BFGS and power-of-two scaling stay in `econ`.** Nothing else uses them.
  Move [`optimize.rs`](../../../finstack-quant/econ/src/optimize.rs) or
  [`scale.rs`](../../../finstack-quant/econ/src/scale.rs) into `core::math`
  when a second crate needs one, in the change that adds that use.
- **B-spline bases.**
  [`econ/src/smooth/spline.rs`](../../../finstack-quant/econ/src/smooth/spline.rs)
  and [`curve_fit/src/design.rs`](../../../finstack-quant/curve_fit/src/design.rs)
  each compute one. Compare their knot and boundary conventions. Share one
  version in `core::math` only if the conventions match exactly. This needs no
  crate change and can run at any time.

## Open decisions

| ID | Decision | Recommendation |
| --- | --- | --- |
| D1 | Threshold for the one candidate | 25% and 5 s on both workloads |
| D2 | Whether to measure now | Wait until curve edits are reported as slow |
