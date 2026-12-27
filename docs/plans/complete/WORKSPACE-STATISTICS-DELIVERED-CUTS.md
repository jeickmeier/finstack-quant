# Workspace statistics: delivered code and API cuts

**Status:** Complete for the implementation cuts identified here. The
[qualification queue](../todo/WORKSPACE-STATISTICS-QUALIFICATION.md)
owns the remaining evidence. This is not a sign-off for the 48-slice plan.

- `ccbfeac671` delivered the consolidated implementation across Rust and
  the host surfaces. Use the
  [original slice plan](../partial/WORKSPACE-STATISTICS-CONSOLIDATION.md)
  to locate its acceptance conditions, not as a second queue to implement.
- The public cuts in slice 47 are in place: the grouped
  `transform_cross_sectional` contract, the composable `transform_panel`
  rank/weight steps and the `neutralize` output selection replace three
  separate entry points. The [Features tests](../../../finstack-quant/features/tests/features/audit_regressions.rs)
  cover the canonical routes. Independent matrix evidence and wire admission
  are explicitly reopened; removal of duplicate public names does not
  discharge those checks.
- Shared dependency cuts are in place in the
  [Factor manifest](../../../finstack-quant/factor/Cargo.toml) and
  [Features manifest](../../../finstack-quant/features/Cargo.toml): Factor
  does not depend on Analytics, and Features does not depend on nalgebra.
  Retained estimator behavior, call-site cutoffs and resource limits still
  require the corresponding independent checks.

## Remediation implementation

`6303cf2aa3` landed the changes below after the reviewed revision in the
[remediation plan](../partial/WORKSPACE-STATISTICS-REMEDIATION.md). These are
implementation closeouts and pointers to committed cases, not a new test run.

| Slice | Delivered scope | Evidence |
| --- | --- | --- |
| 12 · Inverse-risk weights and robust transforms | Core owns scaled arithmetic. Features uses guarded proportional comparisons before centering and preserves the MAD score and Hampel cutoff through scaling. | [Core scaled arithmetic](../../../finstack-quant/core/src/math/scaled.rs), [signal cases](../../../finstack-quant/features/tests/features/signal_numerics.rs), [quotient guards](../../../finstack-quant/features/tests/features/panel_performance.rs) |
| 32 · Allocation | Allocation and checked restoration share effective scores and a retained source. Authored decimal risk budgets govern convergence; exact shares feed capital apportionment. | [Allocation engine](../../../finstack-quant/portfolio/src/allocation/engine.rs), [allocation tests](../../../finstack-quant/portfolio/tests/portfolio/weight_allocation.rs) |
| 09, 30 · Credit loadings and risk | Level decisions distinguish fitted, elected, folded and explicitly authorized unit proxies. Singleton structural risk has a separate disposition from a loading proxy; the wire carries the decisions. | [Loading fit](../../../finstack-quant/factor/src/credit/calibration/peel_fit.rs), [credit calibration tests](../../../finstack-quant/factor/tests/factor/credit_calibration.rs) |
| 44 · Variance observations | Shared preparation separates official publication, contract intervals and payment evidence. Equity and FX use it for live observations and settlement; a released first close is retained with zero completed returns. | [Shared schedule and tests](../../../finstack-quant/valuations/core/src/instruments/pricing/variance_observations/schedule.rs), [equity pricer](../../../finstack-quant/valuations/equity/src/variance_swap/pricer.rs), [FX engine](../../../finstack-quant/valuations/fx/src/fx_variance_swap/pricer/engine.rs) |
| 21 · Linked returns | Portfolio distinguishes an exact final loss from positive wealth whose return rounds to −1. Dated output and restoration carry the terminal flag separately. | [Linked return implementation and regressions](../../../finstack-quant/portfolio/src/performance.rs) |
| 20 · Rolling Sharpe | The scalar and rolling paths have cancellation and extreme-scale controls, with fixed cases for the first, shifted and rebuilt windows. | [Analytics tests](../../../finstack-quant/analytics/tests/analytics/rolling_qualification.rs), [Python cases](../../../finstack-quant-py/tests/test_rolling_qualification.py), [WASM cases](../../../finstack-quant-wasm/tests/facade/rolling_qualification.test.mjs) |
| 47 · Features admission and matrices | Committed references cover 102 admission documents, 1,536 grouped results, 256 rank compositions and the shared 484-case lag corpus. The fixed targets distinguish Features' finite-observation lag from Econ's exact-period sampler. | [Provenance](../../../finstack-quant/features/tests/data/README.md), [Features checks](../../../finstack-quant/features/tests/features/panel_contract.rs), [Econ sampler](../../../finstack-quant/econ/src/panel/sample.rs) |
