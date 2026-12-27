# Econ integration audit of Finstack Quant

**Status:** Complete — audit delivered. This is a record of the reviewed
baseline; the [implementation plan](ECON-2026-12-13-IMPLEMENTATION-PLAN.md)
tracks the response to its findings.

13 December 2026 · `master` · `871654f7903a589d67c7170a11fad6653feccd55`

## Verdict

**Pass with changes.** Add a sibling domain crate depending on Core.
One reproduced defect blocks sharing the current least-squares implementation
unchanged. An independent packaging failure affects the baseline. Neither
requires changing pricing, feature or performance models in this project.

The audit covers capabilities needed by a researcher fitting a regression,
a fixed-effects panel, an instrumental-variable model, a staggered event study
or a discontinuity design. It also checks overlaps with the later macro
roadmap. Runtime checks below distinguish observed behaviour from source
inspection. No estimator was implemented or repaired during the audit.

## Findings in priority order

### A1 · Blocker for reuse · An underflowed coefficient can describe a perfect fit

**Reproduced in Python and Node WASM.** Pass a two-row, single-column design
`[2^600, −2^600]` and response `[2^−600, −2^−600]` without an intercept.
Both hosts report slope 0, residuals [0, 0] and R² of 1. The real slope
`2^−1200` is too small for binary64. Multiplying the published slope by X
and adding the residuals recovers zero for both observations. The maximum
reconstruction error divided by the largest absolute response is **1**.

[Core OLS](../../../finstack-quant/core/src/math/stats/ols.rs#L165-L210)
computes residuals from the scaled solution, restores slopes separately
and rejects only nonfinite restored results.
[Power-of-two rescaling](../../../finstack-quant/core/src/math/stats/numerics.rs#L51-L78)
can legitimately round to zero. That zero is finite. Copying the current
implementation into Econ would propagate this inconsistency into inference.

**Action.** Add the counterexample to Core and both host suites before the
refactor. Check representability of the published solution in scaled
coordinates, including the intercept, and consistency of the reconstructed
fit. Reject unresolved material loss with a computation error. Use a
scale-relative backward error check with no unit-sized absolute floor.
Include genuine zero coefficients, cancellation, subnormal but representable
coefficients and the reciprocal overflow case. A comparison against zero
alone would also reject valid fits. Preserve the general scaling routine.

### A2 · Major · The public OLS result cannot drive inference by itself

[Input checks and solve](../../../finstack-quant/core/src/math/stats/ols.rs#L120-L169)
require positive residual degrees of freedom, at least one predictor, full
column rank and positive total response variation. Both hosts reject
`X = [[1],[2],[3]], y = [0,0,0]` with an intercept. This is consistent
with Core’s R² contract. A perfectly valid side of a fuzzy cutoff can have
no recipients, so the fitted treatment mean there must still be estimable.

[OlsResult](../../../finstack-quant/core/src/math/stats/ols.rs#L10-L54) exposes slopes,
intercept, residuals and summaries. It discards the decomposition needed
for projection, covariance and leverages. Calling `ols` and solving again
would double the expensive work and risk inconsistent rank decisions.

**Action.** Share the checked design decomposition and solves in Core.
Keep R² eligibility and model-specific inference with their owners. Exercise
a constant first stage on one side, an exactly zero jump across sides,
a singular design and an intercept-only nuisance regression separately.

### A3 · Major · Observation time can silently change an event study

[Feature ordering](../../../finstack-quant/features/src/index.rs#L6-L15) sorts string keys,
using original position to resolve ties.
[The lag operation](../../../finstack-quant/features/src/timeseries/ops.rs#L319-L342)
advances on finite observations. This is intentional and covered by
[Python tests](../../../finstack-quant-py/tests/test_features_transforms.py#L201-L206).
The following examples each use one entity and a one-observation lag.
Python and WASM agreed in all three cases.

| Keys in input order | Values | Observed lag | Econ calendar policy |
| --- | --- | --- | --- |
| 1, 2, 3 | 10, missing, 13 | missing, missing, 10 | Period 3 lacks a valid period 2 baseline |
| 1, 2, 10 as strings | 1, 2, 10 | missing, 10, 1 | Use numeric periods. Period 10 has no period 9 |
| 1, 1, 2 | 1, 2, 3 | missing, 1, 2 | Reject ambiguous duplicate keys |

**Action.** Give Econ a single numeric unit-period index and a retained-row
map for every input. Preserve gaps. Features remains an explicit upstream
transform. [PerformancePanel](../../../finstack-quant/analytics/src/performance/panel.rs#L43-L68)
also has unsuitable return and calendar assumptions.

### A4 · Major · Inference needs additional checked probabilities

[Core statistics](../../../finstack-quant/core/src/math/stats/mod.rs#L59-L78) and
[special functions](../../../finstack-quant/core/src/math/special_functions/mod.rs#L76-L83)
cover moments and Student-t and normal probabilities. The
[distributions module](../../../finstack-quant/core/src/math/distributions/mod.rs#L84-L90)
exports a chi-squared quantile. The audit found no matching public
F or chi-squared upper-tail probability API for joint tests.

**Action.** When the first joint tests require them, qualify small checked
Core functions over the existing crate-private
[log beta](../../../finstack-quant/core/src/math/special_functions/beta.rs#L197-L240) and
[log gamma tails](../../../finstack-quant/core/src/math/distributions/incomplete_gamma.rs#L50-L63).
Test small and large degrees of freedom, endpoints, cancellation and
nonconvergence against R `pf` and `pchisq` with `lower.tail = FALSE`.
Preserve explicit computation failures. Defer any new statistics library
until these checks establish an unmet need.

### A5 · Major for release · Existing publish metadata fails validation

On the clean baseline, the metadata-only command below reported **145**
internal dependency versions across **25** manifests. The workspace version
is `0.11.0`. All reported requirements are `0.11.0-dev.202610210600`.
This affects release qualification independently of numerical work.

[The checker](../../../scripts/cargo_publish_checks.py#L103-L125)
compares the literal requirements. [The version stamper](../../../scripts/stamp_version.py#L47-L65)
only replaces requirements equal to the old workspace version. Reconcile the
existing drift separately and verify the checker again. Use the actual
workspace version for the new Core, umbrella and binding path dependencies.
The [publish dry run](../../../scripts/cargo_publish_checks.py#L183-L218)
covers the first package only. Verify Econ packaging explicitly before
claiming it is distributable. This audit did not change versions.

### A6 · Minor · Student-t threshold documentation has drifted

[The constant](../../../finstack-quant/core/src/math/special_functions/student_t.rs#L15)
sets the large-df threshold to 10,000. The module description and both public
functions say 100,000. A second ratio condition controls the approximation.
The [seam tests](../../../finstack-quant/core/src/math/special_functions/student_t.rs#L304-L339)
and independent checks below support correcting the text. The audit found
no reason to change the algorithm on this evidence.

## Reuse map

The [workspace dependency rules](../../../ARCHITECTURE.md) let the umbrella and
both binding crates depend on Econ. Nothing in Core or the pricing tree
needs a reverse dependency. Existing finance models retain their current
estimands. All locations below refer to the audited checkout.

### Numerical foundations

| Owner and evidence | Decision and limits |
| --- | --- |
| [Moments](../../../finstack-quant/core/src/math/stats/moments.rs), [online statistics](../../../finstack-quant/core/src/math/stats/online.rs), [summation](../../../finstack-quant/core/src/math/summation.rs) | Reuse checked scaling, means, compensated sums and mergeable diagnostics. Distinguish sample and population divisors. Regression residual degrees of freedom and uncentred cluster score products belong in Econ. |
| [Quantiles](../../../finstack-quant/core/src/math/stats/quantile.rs#L211-L294) | Reuse R-7 quantiles when specified. The unsorted routine mutates its input. Preserve replicate alignment before selecting separate quantiles. |
| [Linear algebra](../../../finstack-quant/core/src/math/linalg/mod.rs#L74-L83), [factorization](../../../finstack-quant/core/src/math/linalg/factor.rs#L363-L411) | Reuse symmetric eigensolves, checked positive-definite solves and covariance validation. Compute one covariance triangle and mirror it. Positive semidefinite can still mean singular. Check the rank of each tested restriction. Never repair an unidentified test with shrinkage or a nearest correlation matrix. |
| [Normal and Student-t](../../../finstack-quant/core/src/math/special_functions/mod.rs#L76-L83) | Use the small tail directly, for example twice the Student-t CDF at the negative absolute statistic. Verify levels and degrees of freedom separately from coefficient estimation. See A4 and A6. |
| [Brent](../../../finstack-quant/core/src/math/solver.rs#L191-L253), [Levenberg–Marquardt](../../../finstack-quant/core/src/math/solver_multi.rs#L164-L205) | Reuse bracketed roots and nonlinear least squares where mathematically applicable. Brent returns an error on exhaustion. A successful LM return can report exhaustion, a damping limit or a tiny step. Check termination and method-specific optimality. Reserve likelihood optimization for a separate evaluation. |
| [Quadrature](../../../finstack-quant/core/src/math/integration/mod.rs#L57-L62), [Hermite](../../../finstack-quant/core/src/math/integration/gauss_hermite.rs#L241-L289) | Reuse Simpson, Legendre and standard-normal Hermite expectations. Check normalization and supported order before using quadrature for random effects. |
| [PCG](../../../finstack-quant/core/src/math/random/pcg.rs#L53-L144), [ordered parallelism](../../../finstack-quant/core/src/parallel.rs#L65-L107) | For later resampling, assign a stream per replication, validate nonempty pools before `index` and reduce in order. Test serial WASM against native execution. Use [the workspace ceiling](../../../finstack-quant/core/src/math/limits.rs) for simultaneous scratch and result allocations. |
| [Core tables](../../../finstack-quant/core/src/table.rs#L97-L147), [Arrow conversion](../../../finstack-quant/arrow-interchange/src/lib.rs#L196) | Use as result exports. Shape checks allow nonfinite values and `nullable_finite_f64` can map them to missing. Validate original model inputs before any lossy conversion. |
| [Test utilities](../../../finstack-quant/test-utils/README.md) | Reuse the fixture envelope, provenance fields, loader and tolerances as a development dependency. Keep case-specific labelled matrix and error comparisons in Econ tests. |

### Similar fits with different responsibilities

| Existing path | Why it stays with its current owner |
| --- | --- |
| [Analytics SVD](../../../finstack-quant/analytics/src/regression/svd.rs#L588-L710), [multifactor returns](../../../finstack-quant/analytics/src/multi_factor.rs#L209-L336) | The normalized fit is private. Signed holdings impose a portfolio equality, whereas analytic weights change the regression loss. Benchmark and multifactor fits also own return alignment and residual risk. Preserve [the constraint contract](../../decisions/financial/analytics/14-svd-and-constrained-regression.md). |
| [Features](../../../finstack-quant/features/src/multi.rs#L388-L535) | Complete-row neutralization and rolling fits allow saturated samples, use a different singular-value cutoff and can turn roundoff into zero residuals. Window failure can mean absence. Preserve the [feature decision](../../decisions/financial/features/20-scaled-svd-neutralization.md) and keep raw Econ residuals. |
| [Diebold–Li VAR](../../../finstack-quant/models/src/rates/dtsm/var.rs#L90-L155), [yield PCA](../../../finstack-quant/models/src/rates/dtsm/pca.rs#L377-L465) | The private VAR(1) has three factors, strict stability and a T−5 covariance divisor. Yield PCA is tenor-specific. Later compare only matched designs and subspaces, with shock order and covariance divisors explicit. A pivoted PSD root cannot substitute for ordered Cholesky identification. |
| [Continuation fitting](../../../finstack-quant/models/src/monte_carlo/pricer/lsq.rs#L381-L411), [other regression policy](../../../finstack-quant/models/src/monte_carlo/pricer/lsmc/regression.rs#L113-L146) | One path permits truncated directions, another checks a configured rank ratio. The [swaption caller](../../../finstack-quant/valuations/rates/src/swaption/pricing/monte_carlo_lsmc.rs#L83-L104) needs a continuation estimate. Neither defines identified regression inference. |
| [Credit factor calibration](../../../finstack-quant/factor/src/credit/calibration/peel_fit.rs#L403-L436), [volatility choices](../../../finstack-quant/factor/src/credit/calibration/config.rs#L128-L147) | A centred beta followed by a zero-intercept subtraction serves attribution. Sample and EWMA risk estimators do not supply a GARCH likelihood. |
| [Statement trends](../../../finstack-quant/statements/src/forecast/timeseries.rs#L273-L310), [comparable-company statistics](../../../finstack-quant/statements-analytics/src/analysis/comps/stats.rs#L247-L319) | Slot trends, seasonal forecasts and peer scores have dedicated sample and output rules. Use overlapping small cases for comparison only. |

No general implementation of absorbed panel inference, 2SLS with FE,
group-time DiD, local-polynomial RD inference or their uncertainty estimates
surfaced in the reviewed production sources. The same applies to general
VAR(p), Kalman filtering, ARIMA and structural equilibrium solvers. This
is a scoped search of Rust implementations, public exports, decisions and
callers. It does not certify every calculation across the workspace.

## Binding parity findings

**No host-specific numerical divergence identified in the probes.** The
reported OLS defect is shared. New registration work has two material risks.

1. [Python](../../../finstack-quant-py/src/bindings/core/math/stats.rs#L17-L76) already exposes
   `finstack_quant.core.math.stats.ols`. [WASM](../../../finstack-quant-wasm/src/api/core/math.rs#L340-L371)
   has a flat `ols` export behind [`core.ols`](../../../finstack-quant-wasm/exports/core.js#L254).
   [Core publishes OlsResult](../../../finstack-quant/core/src/schema/artifacts.rs#L231-L238).
   Use distinct Econ names for the inference model. Check schema filenames
   as well as type names because [lookup](../../../finstack-quant/core/src/schema/registry.rs#L525-L538)
   accepts a trailing filename.
2. [Python’s extractor](../../../finstack-quant-py/src/bindings/matrix_input.rs#L14-L47) handles
   NumPy strides. [WASM conversion](../../../finstack-quant-wasm/src/utils/input.rs#L546-L690)
   accepts typed sequences, while the current OLS wrapper builds rows and
   then flattens them. Prefer a checked flat buffer and explicit shape for
   large designs. Apply the same sample and model validation in Rust.
   Compare original row labels and full covariance axes, including the
   intercept, in addition to checking names in the [ledger](../../../finstack-quant-py/parity_contract.toml).

## Verification record

The starting worktree was clean. The scoped Rust tests ran through `mise`.
Initial Python and Node checks used the pre-existing local builds. The table
lists successful runs separately. Filtered runs can overlap. The two ignored
Core tests were outside the default tier.

| Command after `mise run` | Result |
| --- | --- |
| `rust-test-crate -- finstack-quant-core` | 2,427 passed, 2 skipped |
| `rust-test-crate -- finstack-quant-analytics` | 278 passed |
| `rust-test-crate -- finstack-quant-features` | 39 passed |
| `rust-test-crate -- finstack-quant-factor` | 380 passed |
| `rust-test-filter -- finstack-quant-models dtsm` and `regression` | 53 and 17 passed |
| `rust-test-filter -- finstack-quant-statements forecast::timeseries` | 24 passed |
| `rust-test-filter -- finstack-quant-statements-analytics comps` | 63 passed |
| `rust-test-filter -- finstack-quant-test-utils golden --lib` | 20 passed. This package has no integration target for the crate-wide task |
| `python-test-file -- finstack-quant-py/tests/<file>` | `test_core_parity.py` 176, `test_features_transforms.py` 26, `test_features_wasm_parity.py` 5, `test_dataframe_polars_arrow_inputs.py` 30 and `parity/test_parity_ledger.py` 881 passed |
| `wasm-test-built` | 1,402 Node tests passed, declarations current and type checks passed |

The standard `mise run all` gate completed successfully, including the
binding builds, schema checks, 17,864 Rust tests (201 skipped), Python
tests and notebook runs. Repeating A1–A3 against the rebuilt bindings
gave the same results. The new Markdown documents passed targeted lint.

During the gate, `master` advanced to `5d6388c809`. Its 59 changed files
were confined to valuations and one WASM valuations test fixture. No source
file linked from either Econ document changed. The gate therefore records
a successful workspace run spanning the merge, without certifying a
single immutable commit.

The separate release preflight
`uv run --no-cache --no-sync python -B scripts/cargo_publish_checks.py --skip-dry-run`
failed as recorded in A5. It never attempted publication.

### Reproducing A1 and the independent checks

Run in the built Python environment with `uv run --no-sync python`.

```python
from finstack_quant.core.math.stats import ols

a, b = 2.0**600, 2.0**-600
fit = ols([[a], [-a]], [b, -b], add_intercept=False)
print(fit.coefficients, fit.residuals, fit.r_squared)
print(abs(fit.coefficients[0] * a + fit.residuals[0] - b) / b)
```

After initializing the WASM package as in the
[Node regression test](../../../finstack-quant-wasm/tests/facade/core_parity.test.mjs#L1044-L1059),
call `core.ols([[a], [-a]], [b, -b], false)` with the same powers of two.

Independent reference calculations used **R 4.6.1**, with no external data.
These are numerical spot checks of existing capabilities.

- For `j = 1…37`, use columns `s(j−20)`, `(j² mod 17)−8` and
  `(7j mod 11)−5` with `y = 2j + (13j mod 7) − 3(7j mod 11) + (j² mod 17)`.
  Test `s = 0.0001, 1, 10000` with and without a constant. Across slopes,
  intercepts and residuals of six fits per host versus `lm.fit` the largest
  absolute difference divided by `1 + abs(reference)` was below `6.3e−14`.
- Compare `pt` at 0, ±1.96, ±3 and ±12 and `qt` at 1e−8, 0.025, 0.5,
  0.975 and 1−1e−8 for df 1, 2, 5, 30, 9,999, 10,000, 10,001, 100,000 and
  1,000,000. In each host the largest absolute CDF error was below
  `2.82e−14`. Maximum relative quantile error over nonzero references
  was below `2.35e−13`. This grid does not qualify every possible tail.
- Base R separately confirmed the plan’s HC0 matrix, static TWFE slope,
  treated-cell mean, FE/IV example in within coordinates and discontinuity
  jumps. No Julia comparisons, new estimator tests, browser memory
  measurements or publication were performed in the audit.
