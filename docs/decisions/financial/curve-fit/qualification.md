# Curve fit review, 2027-01-01

The baseline is `54cce58c9851d1eb25a100d695e210ac7b4084ae`.
The [inventory](README.md) maps ten accepted records to the [source ledger](coverage.json).
This review traces the sixteen entries from the [register](../FOLLOW_UPS.md#curve-fit)
in their original order. Classification describes the baseline. The evidence
below distinguishes operating choices, analytical checks and sampled behavior.

## Operating decisions

The owner approved the [USD spread profile](../../../../finstack-quant/curve_fit/examples/usd_spreads.json)
on 2027-01-01. It is ordinary model data for the same Rust, Python and WASM
fit. The penalty values are illustrative. The generic API has no hidden
profile selection, unit conversions or automatic contamination alarm.

| Original decision | Baseline | Disposition and control |
| --- | --- | --- |
| 1. Huber N3/N4 | Missing settings | [004](04-huber-scale-threshold-and-reweighting.md) and `solve/irls.rs`. Freeze after 20 adapting solves, multiple 1.345, floor 2 bp, relative tolerance `1e-8`, 400 reweighted solves across both stages. Inspect scale, threshold and convergence. Burn-in 3 left 149.43 bp on the historical 600,000 bp shock. Raw spread variation can also reflect slope. |
| 2. Rating ladder D9 | Missing operating choice | [009](09-comparisons-ladders-and-constrained-fits.md), `constraint/spec.rs` and `constraint/rows.rs`. Same USD level, adjacent ratings, gap zero, same point, 0.5 duration years over overlap plus knots and endpoints. Own mixes in the original ratings example moved 123.76 and 119.27 bp to 121.48 at 0.75 years despite like-for-like order. Skipped steps do not bridge missing support. |
| 3. Support N1 | Missing operating choice | [010](10-support-based-knots.md) and `terms/knots.rs`. At least five observations per midpoint cell on 0.5, 1, 2, 3, 5, 7, 10, 15, 20 and 30 years. At a midpoint rounded onto the lower candidate, advance the boundary one binary64 step so the candidate retains its own observations. The earlier seven-candidate experiment and the [bond sensitivity study](bond-sample.md) show the risk of losing a curve. |
| 4. Reference target D8 | Partial | Use [external mathematical controls](../../../../goldens/data/curve_fit/README.md) and separate [host parity](host-evidence.md). No legacy parity target. No version and matched inputs established one. The tied scale in 004 moved from 51.37 to 36.08 when summation order changed. |
| 5. Solver rules | Partial | [008](08-constrained-minimum-and-solver-choice.md), [009](09-comparisons-ladders-and-constrained-fits.md) and `solve/qp.rs`. Retain the pivot, certificate, scaling and original-unit tests described below. Replace the whole-row cancellation rule. See [parameter sweeps](solver-evidence.md). |
| 6. Specification | Partial | Preserve the [December proposal](../../../plans/partial/CURVE-FITTING-TOOLKIT-SPEC.md) unchanged as historical context. The dated decisions and [crate guide](../../../../finstack-quant/curve_fit/README.md) govern implementation. See the differences below. |

The [profile regression](../../../../finstack-quant/curve_fit/tests/curve_fit/fit.rs)
loads the JSON through the strict contract. It checks the settings separately
from a numerical fit. With equal mass on two straight lines crossing the
requested order by 2 bp, the constrained solution is their midpoint.
The 1 bp residuals are inside the quadratic region and the line has zero
curvature. The four off-knot values are 86, 86, 96 and 96 bp.
The [tutorial](../../../../finstack-quant-py/examples/notebooks/03_analytics/curve_fitting.ipynb)
continues to demonstrate a different sector model.

## Qualification and observations

| Original entry | Baseline | Evidence and affected consumers |
| --- | --- | --- |
| 7. Huber scale and Kish weights | Partial | [External scale study](scale-evidence.md), `weights.rs`, `solve/scale.rs`, `solve/irls.rs`. SciPy smoothing and replicated-frequency RLM with R order statistics check the frozen scales and fitted levels separately. |
| 8. Real data | Missing | [Market panel](real-data.md) and [USD bond samples](bond-sample.md). Observed cohorts exercise admissions, pivots, scale adaptation and budgets. Neither sample establishes a universal threshold. |
| 9. Serving | Partial | [006](06-tabulation-node-merge-and-serving.md), `publish.rs` and [observed market probes](real-data.md) include distant knots and both sides of the merge boundary. [Served diagnostics](../../../../finstack-quant/curve_fit/tests/curve_fit/served_violation.rs) distinguish the stored interpolant from the fitted coefficients. Identity is the sole supported response transform. |
| 10. Typed column access | Missing | [Core readers](../../../../finstack-quant/core/src/table.rs) for required columns, typed plain or nullable cells, and finite numbers. `data.rs` checks layout before row errors. [Analytics](../../../../finstack-quant/analytics/src/performance/scalar.rs) keeps plain storage and metric-specific missing values. Both [statement path readers](../../../../finstack-quant/statements/src/evaluator/monte_carlo.rs) keep their layout checks. Tests cover missing, wrong type, nulls, non-finite cells, row precedence and rejection of nullable storage in plain layouts. The borrowed reader is Rust infrastructure. Hosts keep the table wire contract. |
| 11. MAD reuse | Obsolete reuse proposal | The [two conventions](scale-evidence.md) are intentional. Core already supplies the features factor. Substituting it for 1.4826 or using interpolation fails the scale controls. |
| 12. Joint error bound | Conflict with historical proposal | [007](07-joint-fits-and-shared-terms.md) gives the conditional bound below. The current [joint regressions](../../../../finstack-quant/curve_fit/tests/curve_fit/joint.rs) compare fixed optima. Historical measured rates are illustrative. |
| 13. Shared fits | Partial | [Joint study](joint-evidence.md), `index.rs`, `terms/categorical.rs` and `solve/system.rs`. Four observed cohorts with a shared spline, separate scales, trace split and an 85-column, twelve-cohort pivot panel. Timings and peak heap are machine-specific. |
| 14. Constrained minimum | Partial | [Solver study](solver-evidence.md), [host probes](host-evidence.md), [external QP cases](../../../../goldens/data/curve_fit/qp_reference.md). Published isotonic example, independent infeasibility and dense pin checks, pivots, sensitivity and missing-clock behavior. The pinned library's invalid constructor settings and dimensions cannot be selected via public fit. That defensive error mapping remains unexecuted. |
| 15. Constrained fits | Partial | [Ladder study](ladder-evidence.md), `constraint/rows.rs`, `solve/irls.rs` and [constraint tests](../../../../finstack-quant/curve_fit/tests/curve_fit/constraints.rs). Independent five-cohort, shared-effect, explicit mix and level, stepped merge and redundant equality controls. Local contraction analysis and the clipped-score check below address Huber behavior. |
| 16. Support stability | Partial | [Independent support selection](../../../../goldens/data/curve_fit/real_cohorts.md) with four new sessions, pivot stress, and [pair deletions](bond-sample.md) on two bond dates. Row changes can change dimension and admission. |

## Solver and publication checks

- After whitening, select the equality with the largest remaining fraction
  of its normal, first in declared order on ties. Retain the `1e-5`
  conditioning screen. An unresolved miss is a stopped solve. A certificate
  names the first heaviest inequality reaching half the largest absolute
  weight or, failing that, the last selected equality reaching half.
  This identifies a participant in the conflict.
- Keep the common step scale of 100 and target
  `max(1e-4 * feasibility_tolerance / largest_miss, 1e-13)`.
  An almost solved result has a tenfold library allowance and still has
  to meet the original absolute tolerance. Almost infeasible stays stopped.
- A stepped grid counts distinct points after merging, including endpoints
  and off-step knots. The [boundary study](ladder-evidence.md) explains
  the one approved change to an existing success expectation. The original
  step 0.0002 on [0, 2] gives 10,001 points. The new tests also require
  success at 10,000 and preserve repeated rounded coordinates only once.
- Named levels require local support, including zero shares. Shared effects
  remain pooled for prediction and publication. Retain distinct rows.
  Only a mix versus its own categorical block's average can be rounded to
  zero, when every free coordinate cancels within four machine epsilons
  times its two absolute contributions combined. The [small-row regressions](solver-evidence.md)
  preserve positive gaps that the old `1e-12` cutoff discarded.
- For the new nine-observation Huber check, each knot has observations
  −1, 0, 1 bp. The unrestricted means are zero and their pooled MAD is 1.
  Moving just the first knot to its 10 bp floor would double a recomputed
  MAD. The frozen threshold stays 1.994097 bp and the active multiplier
  equals three clipped scores, 5.982291.
- Tiny positive weights require care before the final solve. Retain exponents
  through Kish normalization, pooled totals, diagonal scaling, whitening
  norms and recovery of dual variables. [Weight tests](../../../../finstack-quant/curve_fit/tests/curve_fit/fit.rs)
  include an unequal penalized example and a minimum-subnormal Huber case.
  For five equal masses of one binary64 quantum the median requires
  three quanta. Rounding the threshold down to two gives MAD zero for
  ordered deviations 0, 0, 1, 2, 3 instead of the correct 1. The median
  now compares cumulative sums to the first representable mass at least
  half the total, preserving row order and the accepted tie rule.
  The [constrained examples](../../../../finstack-quant/curve_fit/tests/curve_fit/extreme_weights.rs)
  require a floor and pin to move only the first knot from 1 to 2.
  Unrepresentable raw sums or positive normalized weights fail explicitly.
- The published result lists knots, shared degrees of freedom, constraint
  outcomes and binding counts. A numerical failure gives `solve_failed`.
  Solver slack uses the fitted coefficients. The largest violation uses
  served values at the original equality points or the finer inequality
  grid. Tabulation can make the two measurements differ.

## Previously decided behavior and historical proposal

The proposal's open D3–D9 labels and fixed-knot illustration predate the
accepted records. The implementation supports fixed and support knots,
the pivot gate and the public outcomes above. An uncoupled robust joint
fit and independent fits can stop on different steps. If the changes
after the earlier stop contract uniformly by at most `rho < 1`, sum
the geometric tail from the first subsequent step. The bound is
`rho / (1 - rho)` times the earlier step bound in coefficient units.
At 0.25 that multiple is one third and at 0.9 it is nine. A measured local
rate gives no uniform guarantee.

The review rechecked [range and serving](../../../../INVARIANTS.md#195-curve-fit-supported-range-and-served-curve),
strict loading and point reads in [006](06-tabulation-node-merge-and-serving.md),
per-cohort failure, dense equality handling, skipped levels and stored
outcomes. There is no prepared or batch serving API. The WASM facade
continues to reject non-finite query coordinates as a type error. The
shared-level comparison, served diagnostic and grid-limit discrepancies
found during this review are covered above.

## Verification

The scoped Rust suite passed 248 tests with no skips. The five Python
modules passed 100 tests. The three Node facade modules passed 42 tests,
including all four small-row controls. The tutorial ran on a copy with the repository runner.
The curve-fit golden suites passed 16 Rust, 21 Python and 20 WASM tests.
Their test counts differ because the runners group cases differently.
[Fixture methods and provenance](../../../../goldens/data/curve_fit/README.md)
are independent of the production engine.

Reviewers reproduced the new external controls and checked the test
changes against the baseline. The comparison-grid cap is the sole
change to a protected financial expectation. No numerical tolerance was
increased. Generation changed schema descriptions and corresponding
byte counts, with no change in wire shape. The [host study](host-evidence.md)
records separate target and interface checks. The [joint measurements](joint-evidence.md)
identify the builds used for costs and the effect of weak identification.
