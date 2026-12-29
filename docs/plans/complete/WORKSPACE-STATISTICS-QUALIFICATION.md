# Workspace statistics qualification

**Status:** Complete · 2026-12-29

The qualification review covered all 48 slices and corrected inverse-risk
centering, cap feasibility and drawdown recovery. The
[evidence matrix](../../qualification/workspace-statistics/README.md),
[benchmark comparisons](../../qualification/workspace-statistics/measurements.md)
and [verification record](../../qualification/workspace-statistics/checks.md)
document the results. Release sign-off remains open for blocked checks,
unresolved performance regressions and outstanding resource measurements.

## Original review scope · 2026-12-27

The [delivered cuts](WORKSPACE-STATISTICS-DELIVERED-CUTS.md) record the
initial consolidation and subsequent implementation in `6303cf2aa3`. The
[original acceptance sections](../partial/WORKSPACE-STATISTICS-CONSOLIDATION.md)
and [reopened requirements](../partial/WORKSPACE-STATISTICS-REMEDIATION.md)
provided the baseline for reviewing the following changes.

- **Slice 20 · `fc81f9048d`.** Removed the scalar volatility and Sharpe
  kernel. Last digits move in `volatility`, `sharpe` and `summary`; a ten-year
  volatility takes about 20 µs instead of 2.
- **Slice 19 · `d56c4f3afe`.** Drawdown compounds only in compensated log
  wealth. Some loss-then-recovery episodes now stay open, and a ten-year path
  takes about 34 µs instead of 10.
- **Slices 12 and 47 · #255.** `cap_weights` accepts a cap that a side can
  just fill. Pipelines validate every operation before running any.
  Out-of-range results are validation errors. Timestamp keys are checked.
- **Slices 23 and 24 · `717508769a` and `08c8780c3d`.** Perfect multi-factor
  and constrained fits always refine.
- **Portfolio and scenarios.** The portfolio follow-ups in #252 and
  #253 (slices 21, 31 and 32) and the scenarios simplification in #256.

## Review requirements for the reopened slices

| Slice | Evidence requested |
| --- | --- |
| 12 · Signal weights and MAD | Match independent inverse-risk, capped, translated-MAD, and overflow cases to the public host calls. Check permuted and excluded rows, final normalization and exact-path limits. Confirm whether Huber clipping shares only the checked arithmetic while preserving both estimators' distinct scales. |
| 32 · Allocation | Qualify all four schemes, replay and restored fields, exact authored budgets, capital at decimal limits, and successful and rejected native/wasm32 resource boundaries. Confirm final validation costs under matched solve and restore workloads. |
| 09, 30 · Credit loadings and risk | Reconcile explicit loading and proxy decisions, eligible peer pools, tiny positive versus structural zero risk, anchors and covariance under independent inputs. Verify persisted provenance and reject contradiction and mutation cases through calibration, portfolio, attribution and both hosts. |
| 44 · Publication-qualified variance | Verify matched equity and FX inputs for first close, publication phases, pending intervals, scenario isolation, cashflow export and settlement. Check independent intermediate and final values, obligation state and work bounds; distinguish model evidence from unresolved vendor targets. |
| 21 · Linked returns | Match native, Python and WASM exports and restored state for an exact final wipeout versus positive wealth displayed as −1. Validate anniversary and ACT/365F cases and preserve the scalar-only and Modified Dietz controls. |
| 20 · Rolling Sharpe | Reconcile reference provenance and tolerances for scalar, first-window, sliding and rebuilt results. Compare cancellation and subnormal cases on all hosts, and verify the effective rebuild cadence against the accepted accuracy and work requirements. |
| 47 · Features contracts | Use the landed fixed matrices and lag corpus. Verify final registered/bundled schema and runtime behavior for raw and typed admission, error categories and missing values. Reconcile independent neutralization, boundary cases and canonical host examples against the original acceptance list. |

## Slice 48 sign-off criteria

1. **Build the evidence matrix on one final revision.** Record the revision,
   build and generated artifact identities, production route, fixed targets,
   source and tolerances, observed results, host coverage and omissions.
   Separate independent numerics, serialization and replay, error behavior,
   host agreement and performance. Audit expectations under
   [ADR 0039](../../decisions/standards/0039-behavior-and-invariant-tests.md#tests-use-production-code).
   Reconcile every original slice, not just the nine reopened ones.
2. **Measure comparable work.** Run the package and host benchmarks listed in
   the [remediation baseline](../partial/WORKSPACE-STATISTICS-REMEDIATION.md#benchmark-comparisons).
   Preserve the original comparisons: `2c9163ca83` to `ccbfeac671`,
   `4c17dc0f90` to the final candidate, and `2c9163ca83` to the final
   candidate. Keep workload IDs, artifact and input identities, seeds,
   profiles and settings comparable. Separate changed semantics, time, memory
   and work counts; include exact paths, rejected workloads and near-limit
   native and wasm32 cases. Existing benchmark code is not a measurement.
3. **Run the applicable gates on that candidate.** Reuse the original
   [scoped gate list](../partial/WORKSPACE-STATISTICS-REMEDIATION.md#public-surfaces-and-scoped-checks)
   for native and rebuilt installed hosts, then the complete workspace gate.
   Record failures, skips and unsupported routes. Close only when the
   [sign-off conditions](../partial/WORKSPACE-STATISTICS-REMEDIATION.md#closure)
   are met and material regressions have a fix or an approved disposition.
