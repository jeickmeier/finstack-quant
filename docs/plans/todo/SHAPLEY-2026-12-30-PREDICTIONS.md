# SHAP prediction explanations

30 December 2026 · **Proposed** · [Shared mathematics and delivery order](SHAPLEY-2026-12-30.md)
· [Change attribution](SHAPLEY-2026-12-30-CHANGES.md)

## Prediction specification

Explain one named scalar output at a time. Freeze model parameters,
preprocessing, input units and information set. For row $x$, ordered
reference rows $z_b$ and normalized weights $w_b$, propose the empirical
interventional game

$$
v_x(S)=\sum_b w_b f(x_S,z_{b,\bar S}),\qquad
v_x(\varnothing)=\sum_b w_b f(z_b),\qquad v_x(N)=f(x).
$$

Take all absent features together from the **same** reference row before
averaging outputs. This preserves relationships within the absent block
but can break dependence across the two blocks. Use groups for joint
encodings, linked ratios and lag paths. Reject hybrids that violate the
production model's input domain. Independently drawing one reference row
per column, substituting zero or evaluating a nonlinear model once at the
column means changes the question.

For an additive model with fixed context and terms $g_j$,

$$
f(x)=a+\sum_j g_j(x_j),\qquad
\phi_j=g_j(x_j)-\sum_b w_b g_j(z_{bj}).
$$

For a linear predictor this gives $\phi_j=\beta_j(x_j-\mu_j)$ with
$\mu_j=\sum_b w_b z_{bj}$. The intercept stays in the baseline. Use the
mean of each **evaluated** nonlinear term, including any clamping. Combine
terms reading the same raw feature under one player. Fixed-context
features never receive an allocation.

### Proposed public contract

Use the existing fitted object and a typed request. Keep the module and
predictor naming conventions of each host. The following calls are proposed.

| Output | Rust | Python | WASM |
| --- | --- | --- | --- |
| Mean | `econ::shap(&fit, &spec)` | `econ.shap(fit, spec)` | `econ.shap(fit, spec)` |
| Log odds or probability | `econ::shap_logit(&fit, &spec)` | `econ.shap_logit(fit, spec)` | `econ.shapLogit(fit, spec)` |
| Quarterly forecast | `econ::shap_ardl(&fit, &spec)` | `econ.shap_ardl(fit, spec)` | `econ.shapArdl(fit, spec)` |

| Input | Contract |
| --- | --- |
| `names`, `x` | Unique slope names in training order, no implicit intercept column. Dense rows in original units, with the owning predictor's constant-only convention |
| `background` | Explicit nonempty reference data with the same named columns and units, source ID and eligible observation identities. One row is a fixed reference |
| `weights` | Omit for equal weighting. Otherwise supply one finite positive relative weight per background row. Normalize stably and record the effective weights. Training weights never implicitly select the comparison population |
| `output` | A typed selector for the response, fitted quantile, score, log odds, probability, tenor or horizon supported by this model. Require an explicit choice when several scales exist |
| `groups` | Optional partition of the named model inputs. Omission means one player per input. Store both raw column and player order |
| `method` | Analytical for a proved additive scale, exact for enumeration, or permutation with explicit pair count and seed. Reject incompatible choices |
| Dated context | For dated calls require origin, cutoff, model vintage, reference availability and target period. Restrict reference rows and preprocessing to information available by the cutoff |

Accept an undated matrix only as a caller-supplied comparison. A source
label alone cannot certify point-in-time eligibility. Never infer a
background from fitted coefficients, imputation statistics or the rows
being explained. Preserve the background actually used without silent
subsampling. If the input has missing cells, use only the predictor's
own admitted imputation and record which cells were imputed. A masked
feature and an observed missing cell have different semantics.

For $n$ explained rows and $p$ players return `names[p]`, ordered row
identities, `base_values[n]`, `predictions[n]`, `values[n][p]` and
`residuals[n]`. Sampled results include `std_errors[n][p]`. Attach the
selected output, units, method, reference evidence, group membership and
work counts from the shared contract. Retain effective feature values by
raw column for plots, with typed categorical values where applicable.
Use distinct results for different scales. Keep rows aligned through
tables and host conversion.

### Independent acceptance examples

- Linear response in target units, intercept 2, slopes 3 and −1,
  reference rows (0, 2) and (2, 4) equally weighted, query (4, 5).
  Expected baseline 2, contributions +9 and −2, endpoint 9 and residual
  zero by the closed form. At weights 3 and 1 the reference means are
  0.5 and 2.5, baseline 1, contributions +10.5 and −2.5.
- A two-feature logistic predictor has intercept 0 and both slopes
  ln(3). For reference (0, 0) and query (1, 1) the four event
  probabilities are 0.5, 0.75, 0.75 and 0.9. Symmetry gives +0.2
  per feature on the probability scale. On the log-odds scale each
  contributes ln(3). Keep unrounded constants in independently prepared
  reference data.
- Use these as specification examples. Qualify fitted APIs with real
  production fits and independently prepared predictions and allocations.
  Never manufacture a fit with invented inference fields to match them.

## Implementation plan

Apply the [common acceptance steps](SHAPLEY-2026-12-30.md#acceptance-for-every-public-slice)
to every slice. Deliver API, binding parity, references and reporting
together. Scope the first release to P1 before expanding coverage.

### P1 · Linear means and a borrower report

**Depends on A1.** In
[regression design](../../../finstack-quant/econ/src/regression/design.rs)
and [prediction reporting](../../../finstack-quant/econ/src/regression/report.rs)
share one validated point evaluator. Preserve the interval API's covariance,
inference and negligible-residual checks. Admit only full-rank ordinary
and weighted original designs for point explanations. Reject absorbed and
instrumented designs. Explicitly decide whether a validated point with
unavailable intervals is eligible before exposing that case.

Use [CenterScale](../../../finstack-quant/core/src/math/stats/moments.rs)
for stable unweighted centering and checked scaled sums for weighted
differences. Preserve offsets smaller than one unit in the last place of a
large level. Validate fitted dimensions and labels even on constant models.

Extend the [Python estimators](../../../finstack-quant-py/src/bindings/econ/estimators.rs)
and [WASM regressions](../../../finstack-quant-wasm/src/api/econ/regression.rs).
Add a signed contribution table and a waterfall to the
[borrower example](../../../finstack-quant-py/examples/notebooks/08_econometrics/financial_analysts/borrower_regression.ipynb).
Show the base borrower and full training population separately.
Use the production prediction for the endpoint marker.

**Exit.** Extend [linear cases](../../../finstack-quant/econ/tests/regression/linear.rs)
with independently sourced OLS and WLS references, unequal background
weights, reordered names, through-origin and intercept-only fits. Check
errors for empty backgrounds, bad groups and unavailable point estimates.
Run `mise run rust-test-integration -- finstack-quant-econ econ` while
that binary owns the cases. After a move, run the owning package's
integration suite. Benchmark prepared and cold calls on the same inputs.

### P2 · Robust, penalized and quantile regression

**Depends on P1.** Reuse the validated
[Huber](../../../finstack-quant/econ/src/regression/robust.rs),
[penalty](../../../finstack-quant/econ/src/regularization.rs) and
[quantile](../../../finstack-quant/econ/src/regression/quantile.rs)
prediction paths. Use fitted slopes in original units. Never rerun model
selection, regularization, standardization or bootstrap inference.
For quantiles require a fitted probability and preserve crossing diagnostics.
The baseline averages predicted conditional quantiles across reference rows.

**Exit.** Pin raw-unit predictions for a zero penalized coefficient,
missing inputs with and without fitted imputation, a robust fit with an
outlier and two distinct quantiles. Reject a missing quantile. Benchmark
the [wide holdout](../../../finstack-quant/econ/benches/econ/quantile_prediction.rs)
without materializing every quantile's allocations when only one is used.

### P3 · Curve Fit and raw credit scores

**Depends on A1 and P1.** Add two independently releasable adapters.

- [Curve Fit](../../../finstack-quant/curve_fit/src/fit.rs). Propose
  `FittedModel::shap` for a single fixed cohort. Evaluate the spline and
  categorical terms using the fitted design, supported range and unseen
  policy. Separate reference effects from training centering, including
  shared terms. Record the response unit. Observed minus fitted spread
  remains a separate rich/cheap residual. Qualify
  [published curve](../../../finstack-quant/curve_fit/src/publish.rs)
  serving separately against its own value path.
- [Credit scores](../../../finstack-quant/models/src/credit/scoring/report.rs).
  Explain the continuous Altman variants, Ohlson and Zmijewski scores on
  their native scale. Share the scoring coefficients and transformations
  with the production scorer. Freeze model variant, indicator rules and
  ratio definitions. Zone and grade remain categorical annotations.
  For [statement scoring](../../../finstack-quant/statements-analytics/src/analysis/credit/scoring_bridge.rs)
  keep derived ratios together with their source periods. Explain raw
  account changes through C1 when overlapping ratios share inputs.

**Exit.** Test a clamped duration, shared categorical effect, unseen
level under both policies, mixed-cohort rejection and nonconverged cohort.
Check score variants, invalid indicators and unavailable implied PD.
Run scoped checks on `finstack-quant-curve_fit` and `finstack-quant-models`.
Extend [serving tests](../../../finstack-quant/curve_fit/tests/curve_fit/serving.rs)
only when the published route is in scope.

### P4 · Probabilities and nonlinear predictions

**Depends on A2 and P1, then P3 for credit.** Share the checked
[logit](../../../finstack-quant/econ/src/regression/logit.rs) linear
predictor before the probability transform. For log odds use A1. For
probabilities apply the model's link inside each evaluation, then average.
Store decimal probabilities and decimal differences. Format differences
as percentage points only in reports. Never invert rounded probabilities
to recover scores.

Extend exact evaluation to native logistic and probit credit probabilities
and [Merton](../../../finstack-quant/models/src/credit/merton/default_probability.rs)
with an explicit horizon and drift convention. Exclude unsupported PD
targets. Keep observed equity inputs and derived asset state on one
consistent basis. Recompute derived state when primitives change.

**Exit.** Compare fixed external exact explanations on the same complete
background with [held-out logit cases](../../../finstack-quant/econ/tests/regression/logit.rs).
Pin background row count, identity link on probability outputs and software
version. Cover saturation, correlated inputs, different baselines for the
same query and both output scales. After A3 verify sampled results on the
same examples and a higher-order case.

### P5 · Linear factor scenarios and systematic credit moves

**Depends on A1.** Add a typed call under `models.factor.risk`. Consume
[weighted sensitivities](../../../finstack-quant/factor/src/sensitivity_matrix.rs)
and factor moves in multiples of each declared bump. Match factor IDs,
bump sizes, conventions and reporting currency. For each position use
the existing sensitivity as the coefficient. Aggregate weighted positions
once using the [exposure calculation](../../../finstack-quant/factor/src/risk/parametric.rs).
The result explains linear scenario P&L. C4 owns full repricing.

For [credit hierarchies](../../../finstack-quant/factor/src/credit/decomposition.rs)
hold model identity, issuer membership, proxy and folding policy fixed.
Explain the systematic move in basis points. Show the observed issuer
adder separately. Preserve structural exclusions. Keep Euler risk
decomposition and volatility forecasts on their existing contracts.

**Exit.** Verify signed long and short positions, nonzero expected moves,
offsetting positions, missing factors, basis-point versus relative bumps,
changed membership and proxy cases. Require independent position and
portfolio references and a labelled linear-versus-repriced comparison.

### P6 · Dated forecasts

**Depends on A1, P1 and qualified evidence for each forecast method.** Start with
[Diebold–Li](../../../finstack-quant/models/src/rates/dtsm/diebold_li.rs).
Hold dynamics and loadings fixed. Explain one tenor and horizon from the
starting level, slope and curvature relative to a reference state. Propagate
through the fitted transition for the full horizon. Report yield units and
keep prediction intervals separate.

Then extend [ARDL](../../../finstack-quant/econ/src/forecast/ardl.rs),
[VAR](../../../finstack-quant/econ/src/series/var.rs) and
[static factors](../../../finstack-quant/econ/src/factor_models/principal.rs).
For ARDL fix released history and calendar, replace each future driver
path as a group and regenerate all endogenous lags. For VAR use coherent
initial lag blocks. For PCA keep basis, orientation, means and scales
frozen. Label latent versus observed axes. Preserve
[forecast revisions and errors](../../../finstack-quant/econ/src/forecast/attribution.rs)
as a separate report.

**Exit.** Check one-step and recursive examples against independent
forecasts. Append future revisions and require unchanged earlier results.
Reject misaligned calendars, missing lags, unknown vintage or mismatched
factor basis. Use [release selection](../../../finstack-quant/econ/src/forecast/nowcast/releases.rs)
and review the [draft replay convention](../../decisions/financial/econ/23-forecast-replay.md).
Admit dynamic factors and nowcasts only after filtered-state replay
excludes future information. For mixed effects, survival and migration,
qualify the population or subject, horizon and event or destination before
adding a scalar adapter.

### P7 · Dependence, reporting and research extensions

For each candidate, document a user decision that existing explanations
cannot support. Set runtime and memory limits and an independent
reference before implementation. Keep extensions without evidence deferred.
**Depends on qualified earlier adapters.** Review conditional Gaussian
SHAP first for continuous linear models. Define the game by conditional
expectation given observed features. Use a checked covariance solve for
each conditioning block. Reject unsupported singular systems until a
support policy is approved. Test a correlated unused feature that can
receive conditional credit and an independent case that agrees with A1.

Add optional [Python plots](../../../finstack-quant-py/finstack_quant/reporting/plots/)
for mean absolute contribution, beeswarm, dependence and time series.
Calculate numerical summaries in Rust. Aggregate only comparable outputs,
units, horizons, games and reference populations. Declare aggregation
weights and sample counts. Keep signed effects available.

Review hierarchical Owen allocation and pairwise interactions separately.
Require a defined hierarchy or interaction index and independent examples
showing how totals reconcile. Admit Kernel SHAP only with measured benefit
over A3 at equal work and qualified solver conditioning. Defer TreeSHAP
until a supported predictive tree model exists. Pricing lattices alone do
not establish that use case.

## References

- [Linear SHAP](https://shap.readthedocs.io/en/latest/generated/shap.LinearExplainer.html)
  for analytical effects and comparison settings.
- [Exact SHAP](https://shap.readthedocs.io/en/latest/generated/shap.ExactExplainer.html)
  for small-model independent reference calculations.
- [Chen et al.](https://arxiv.org/abs/2006.16234) and
  [Aas et al.](https://arxiv.org/abs/1903.10464) for the distinction between
  model dependence and dependence among observed features.
