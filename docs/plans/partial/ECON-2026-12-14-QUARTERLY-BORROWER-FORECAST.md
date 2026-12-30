# Quarterly borrower forecasts in Econ

**Historical design.** See the [engineering closeout](../complete/ECON-BORROWER-ENGINEERING-CLOSEOUT.md)
and [completed forecast work](../complete/ECON-CREDIT-AND-FORECAST-REMAINDER.md).

14 December 2026 · Proposed implementation · Seven increments

**Decision.** At each quarterly review, what revenue, profitability and free
cash flow should we expect from Juniper Packaging over the next year? How
does that compare with management, how far could cash flow fall, and which
new information changed the forecast?

Start with a reproducible comparison of management guidance and a seasonal
forecast. Each increment extends the same case through Rust, Python and
WebAssembly. The first independent borrower projection ships in increment 2.
The first release-driven downside scenario ships in 4. By 7 the analyst can
reproduce a forecast, challenge it, update it and account for a miss.

| Increment | Analyst question | Result in the quarterly review |
| --- | --- | --- |
| 1. Replay | What could we have known? | Dated management and seasonal forecasts, scores and exclusions |
| 2. Dynamic regression | What do we expect independently? | Forecasts for one, two and four quarters ahead |
| 3. Nowcasting | What changed this month? | Current-quarter estimates with release contributions |
| 4. Conditional paths | What if demand weakens or rates rise? | Base and downside forecasts using the same fitted equations |
| 5. Panel forecasts | Is this borrower lagging its peers? | Issuer, sector and comparable peer estimates |
| 6. Distributions | How far could cash flow fall? | Predictive percentiles, frequency of negative FCF and calibration |
| 7. Combination and attribution | Which forecast do we use and why did it miss? | Frozen weights, comparison to management and reconciled errors |

This is the forecasting subset of the [credit workflow](ECON-2026-12-14-CREDIT-80-20.md)
and the [empirical](ECON-2026-12-13-08-EMPIRICAL.md), [time-series](ECON-2026-12-13-09-TIME-SERIES.md)
and [latent-state](ECON-2026-12-13-10-LATENT.md) roadmaps. Implement the
methods independently from publications under the workspace license. Keep
estimation, simulation, validation and attribution in
[`finstack-quant/econ`](../../../finstack-quant/econ/). Accept prepared
financial observations, release histories, membership and guidance as inputs.
Statement construction, accounting adjustments, credit policy, covenant
testing, valuation and allocation remain with their owners.

## One case from first forecast to final review

Use the synthetic [Juniper inputs](../../../finstack-quant/tests/fixtures/credit_review.json)
and [credit review](../../../finstack-quant-py/examples/notebooks/10_capstone/credit_review.ipynb)
as reconciliation anchors.
Create a self-contained `finstack-quant/econ/examples/quarterly_borrower.json`
with a deterministic generator and independent expected values under
`econ/tests/golden/`. Cross-check the shared dates and amounts in a workspace
test. Econ must build and run without another business crate.

| Decision or release | What the analyst can use | Acceptance check |
| --- | --- | --- |
| 30 Sep 2025, using data through 29 Sep | Q2 is the latest reported borrower quarter. The January budget is available. | Nowcast Q3. Forecast 2025 Q4, 2026 Q1 and 2026 Q3 at +1, +2 and +4. Compute Q2 2026 on the way to +4. |
| 3 Oct 2025 | Management's 2 October update moves Q4 FCF from $10m to $8m. | The update belongs to a Q4 nowcast. The September forecast stays $10m. |
| 4 Nov and 30 Dec 2025 | The 3 November Q3 filing, revised indicators and new survey readings arrive. | Refresh the same Q4 target, retain each decision and explain the change. |
| 16 Jan 2026 | Q4 has ended, with no Q4 filing yet. | Keep a separate pre-release estimate. Never substitute a published actual. |
| 10 Feb and 6 Mar 2026 | First Q4 FCF is $4m, revised to $3m. Reported EBITDA changes from $30m to $28m. | Close forecasting at first publication. Re-score against each release without changing a forecast. |

Use unscaled USD for quarterly amounts. Show millions in the example only.
Keep reported and adjusted measures separate. The focal targets are quarterly
revenue growth and revenue, gross and EBITDA margins, cash interest paid
(positive expense), change in operating working capital (positive cash use)
and signed free cash flow (FCF). Fit FCF directly. Use decimal growth, margins
and annual interest rates. A 200 bp increase adds 0.02. Use arithmetic
quarter-on-quarter growth with a positive prior revenue and reconstruct
levels from the last visible base through every missing quarter. Score each
target in its own units. Keep missing observations distinct from zero.

**Proposed synthetic study.** Use 12 issuers across three sectors, quarterly
accounts with staggered filing dates, monthly economic releases, delayed
reports, revisions, peer changes and one unseen borrower. Use 2010–17 to
initialize, 2018–22 to develop and calibrate, 2023–25 for untouched decision
dates and outcomes through 2026 Q4 plus their publication dates. Include
2024 Q4 FCF of $12m for the seasonal check. Reserve a separate issuer holdout.
Freeze specifications and selection rules before replaying held-out decisions.
Later decisions can use newly matured outcomes according to those rules.
The long synthetic history tests mechanics. Business acceptance uses real
held-out tasks.

**Final analyst output.** One row per borrower, measure, target period,
decision, update slot, fiscal horizon, scenario and model. Show the last
reported quarter, source dates, forecast, gap to guidance, P10/P50/P90 where supported,
difference from base, and any missing-result reason. A second view joins
first and revised actuals, scores and explanations after publication.
Show the macro path and the issuer's peer comparison alongside the rows.
Keep assumption-driven scenarios distinct from the baseline accuracy table.

## Shared design

- Extend [sample](../../../finstack-quant/econ/src/panel/sample.rs) and
  [evaluate_forecasts](../../../finstack-quant/econ/src/evaluation/forecast.rs) where
  needed. Add `forecast(spec)` in `src/forecast.rs` for one decision or an
  ordered replay. Supply the schedule, releases and named model specifications.
  Given the same prior forecast archive, a single decision must equal that
  decision in the replay. Keep evaluation usable for external forecasts.
  Add `explain_forecast` in 7 for frozen reruns.
- Use explicit Rust records and model variants as the example needs them.
  Return fitted terms or fit references, actual input row IDs, training
  windows, cutoff, transforms, excluded rows, seed and diagnostic reasons.
  Keep the inputs and exact specifications with each run, following the
  [component contract](../../CONTRACTS.md#econometric-inputs-and-results).
  The example owns the borrower labels. No borrower-specific API or embedded
  data service is needed.
- Reject malformed dates, ambiguous revisions, duplicate keys, conflicting
  units, invalid dimensions and nonfinite values. Keep a valid scheduled
  case with insufficient history, unavailable guidance or a failed fit in
  the report with a reason. Never silently change models or fill a gap.
- Build 1 → 2 → 3 → 4. Work on 5 can start after 2. Integrate 4 and 5
  before 6. Develop point combination after 1 and finish 7 against all
  earlier outputs. Deliver and test the complete example at each step.

## 1 · Point-in-time rolling backtests

**Deliver.** Reproduce the September decision using the January management
budget and a seasonal forecast from the same fiscal quarter a year earlier.
Include the existing $6m supplied challenger as a third named benchmark.
Keep that value separate from all fitted predictions.

1. Define a complete schedule of expected decisions, subjects, measures,
   model names, target periods and recurring slots such as early quarter or
   post-close. Use fiscal ordinals for periods and whole days since 1970-01-01
   for period ends, cutoffs, decision dates, guidance issues and releases.
   Supply the issuer's period calendar. Map monthly data by actual dates.
   Derive forward horizon from target minus decision period. For a closed
   but unreleased period, keep the original period and a post-close slot.
   Preserve a distinct frequency for monthly studies.
2. Freeze observations with `available <= cutoff < decision`. Require the
   latest eligible version per source and period, respecting whole-row
   replacement. Sample each release schedule separately. Freeze membership,
   transformations, lag selection, training labels and prior guidance at
   that cutoff. A previously issued budget may cover a later target. Store its
   original issue day alongside the common information cutoff.
3. Run expanding or fixed-length rolling training windows. Fit afresh at
   each decision. For historical origin-based predictors, reconstruct what
   was available then. For evaluation, select either first publication or
   latest revision through an inclusive scoring day. Preserve both release
   IDs. Reject a proposed forecast dated on or after first publication.
4. Left-join outputs to the schedule. Report planned, attempted, missing,
   failed, pending, matched and excluded counts with reconciled totals.
   Allow an empty prediction list against a nonempty schedule. A day on
   which all models failed still appears. Compare any named pair,
   or use one shared matched sample for three or more. Require a common
   decision and information cutoff, allowing different source issue dates.
   Preserve prior complete vintages and diagnostics for superseded sets.
5. Group by target, fiscal horizon, scenario, release policy and update
   slot. Separate current-period estimates and post-close estimates from
   positive horizons. Keep duplicates of a single realization out of
   independent counts. Retain [existing paired tests](../../decisions/financial/econ/19-forecast-tests.md)
   for eligible ordinary horizons on the fiscal grid. Suppress inference
   with a reason for zero horizon, post-close or unsupported overlap from
   reporting delays. Never pass a zero horizon to
   [Bartlett HAC](../../../finstack-quant/econ/src/series/correlogram.rs).

**Check.** September management, seasonal and supplied challenger forecasts
of $10m, $12m and $6m have signed errors of +$6m, +$8m and +$2m on first
publication and +$7m, +$9m and +$3m after revision. Use forecast minus
actual consistently. The October management error on first publication
is +$4m. Perturb later data, reorder rows, omit every model on one date
and leave an internal quarter missing. Check frozen values, stable source
IDs, original row positions and the full schedule. Retain the independent
[positive-horizon checks](../../../finstack-quant/econ/tests/forecast/forecast_inference.rs).

Use [real-time vintages](https://www.philadelphiafed.org/surveys-and-data/real-time-data-research/real-time-data-set-for-macroeconomists)
and [rolling forecast origins](https://otexts.com/fpptr/tscv.html).

## 2 · Dynamic regression and distributed lags

**Deliver.** Generate an independent forecast for Juniper. In `src/forecast/ardl.rs`
build an autoregressive distributed lag design on exact fiscal periods,
using [linear](../../../finstack-quant/econ/src/regression/linear.rs) and the existing
regression helpers. Start with a constant, outcome lags, selected current
and lagged drivers, and optional quarter indicators. Fit a small
predeclared lag grid by BIC on the identical eligible rows for each
candidate. Record orders, rank, lost rows, diagnostics and coefficients.
Reject unidentified fits and flag unstable dynamics before recursion.

| Target | Candidate predictors for the example |
| --- | --- |
| Revenue growth | Output growth, orders, lagged issuer growth, seasonality |
| Gross and EBITDA margins | Input cost and wage growth, activity, own lag |
| Cash interest | Annual reference rate, last disclosed debt exposure |
| Change in operating working capital | Order growth, activity, lagged change |
| Free cash flow | Demand, costs, rates, last disclosed capital intensity, own lag |

Use only predictors supported by the training window. Specify each driver
as observed, separately forecast or a dated scenario assumption. Use
[ARIMA](../../../finstack-quant/econ/src/series/arima.rs) forecasts for missing
economic values in the first example. Use last-disclosed balance inputs
only under an explicit fixed-exposure assumption. Preserve that model
as a comparator when later stages add richer paths. Require every future
input the recursion consumes. Never use a subsequently realized driver.

Fit historical relationships on released data. Rebuild the ex-ante paths
inside each backtest. Recurse from the last available issuer target,
preserving actual intervening releases. Record recursion depth separately
from calendar horizon. For the September example, forecasting Q4 from Q2
takes two model steps. Return target units and intermediate driver values.

**Check.** With zero initial values, a permanent unit increase in x and
`y[t] = 0.5 y[t−1] + 0.3 x[t] + 0.1 x[t−1]`, expect 0.3, 0.55, 0.675 and
0.7375, converging to 0.8. Match an independently lagged R regression and
manual recursion. Reject a missing driver at +3 even when only +4 is
requested. Repeat the [cash-flow study](../../../finstack-quant/econ/examples/applied_research.rs)
with supplied versus flat sales growth. Keep the $1.67m versus $4.00m
median-model MAE sensitivity separate from an ex-ante performance claim.
See [lagged predictors](https://otexts.com/fpptr/lagged-predictors.html)
and [forecasting with future regressors](https://otexts.com/fpptr/forecasting-regression.html).

## 3 · Mixed-frequency economic nowcasts

**Deliver.** Refresh the current quarter when monthly orders, production,
costs, wages or rates arrive. In `src/forecast/nowcast.rs`, assign each observation
to its explicitly mapped period. Aggregate flows by sum, stocks by last
period and averages by the stated weighting. Apply growth transforms after
the appropriate level aggregation. Never treat an incomplete sum as a full
quarter or average published growth rates into a level.

Fit [bridge equations](https://www.ecb.europa.eu/pub/pdf/scpwps/ecbwp949.pdf)
for each release slot using matching historical information sets. Use
lagged quarterly outcomes and the months actually visible in that slot.
For each series report the observation mask, contributing IDs, unavailable
equations and the median of eligible equation forecasts. Require declared
minimum support. Estimate the joint current-quarter error covariance from
aligned, matured, prior out-of-sample bridge errors. Mark uncertainty
unavailable if that history is inadequate.

Recompute estimates on each release. Reconcile the change using a fixed
order of old-data revisions, new observations and refitting. Store the
intermediate estimates. Compare against the existing
[filtered-state study](../../../finstack-quant/econ/examples/vintage_forecast.rs)
as a separate benchmark with supplied parameters. Use filtered information
available at the decision. Report state and measurement uncertainty separately.

**Check.** Monthly levels 3, 6, 9 give last 9, sum 18 and equal-weight
average 6. Replay the [December example](../../../finstack-quant/econ/tests/golden/vintages.json)
on 3, 17 and 29 December as three slots for one month, reproducing 0.4920%,
0.5493% and 0.4230% to displayed precision. Test a missing month, a revision
without news and simultaneous releases. A surprise of 2 at weight 0.4,
revision −0.3 and refit +0.1 must reconcile to +0.6.

## 4 · Conditional macroeconomic paths

**Deliver.** Add `src/forecast/scenarios.rs` over [VAR](../../../finstack-quant/econ/src/series/var.rs).
Fit a small stable quarterly system on common released rows, using
`select_lags` within each origin. Forecast a base path, then condition
the same fit on named restrictions. For example, impose weaker quarterly
activity in +1 and +2, or a rate 200 bp above base in +1 with higher input
costs. Store exact restricted coordinates, values, units, dates and
uncertainty. Report unrestricted and conditioned paths, residuals against
constraints and borrower changes relative to base. These are sensitivities
under assumptions, without assigned recession probabilities.

- Initialize unreleased quarters through the current quarter once from 3.
  If the previous quarter is still pending, build both estimates from the
  same cutoff and use joint errors across the two slots. Give observed
  components zero variance. Propagate bridge uncertainty and independent
  future VAR innovations through the companion recursion. Keep the joint
  covariance across dates and drivers. Do not add another current-quarter
  shock or reuse the same survey as a second observation.
- For stacked path moments `m, C` and restrictions `R x + e = r`, use the
  Gaussian update with `S = R C R' + V`, `K S = C R'`,
  `m* = m + K(r − R m)`, `C* = C − K R C`. Zero observation variance
  fixes a coordinate. Positive variance represents noisy guidance. Use
  checked Core solves as in [state space](../../../finstack-quant/econ/src/series/state_space.rs).
  Check rank, symmetry, positive semidefiniteness, stability and feasibility.
  Reject inconsistent or redundant constraints and forbid changes to known
  observations. Record the fixed-parameter assumption.
- Feed each complete path through the same fitted borrower equations.
  Baseline accuracy uses the path available at the decision. Keep later
  realized paths for attribution only.

**Check.** An AR(1) with slope 0.5, initial variance 4 and innovation
variance 1 has next variance 2 and cross-date covariance 2. With a known
initial state and no restrictions recover the existing VAR means and
marginal covariance blocks. Compare the joint update to an independent
dense solve, verify hard constraints to numerical tolerance and verify
that weakening guidance approaches the base path. See
[Waggoner and Zha on conditional forecasts](https://fraser.stlouisfed.org/title/working-papers-federal-reserve-bank-atlanta-8586/conditional-forecasts-dynamic-multivariate-models-656664/fulltext).

## 5 · Issuer and sector panel forecasts

**Deliver.** In `src/forecast/peers.rs` reuse the dated lag design and fit
a pooled sector model with indicators and selected sector-by-driver
interactions. Apply the same macro path to every issuer. Use membership
and industry classifications known at the decision, including later exits.
Compute peer comparisons excluding the focal borrower. Compare Juniper's
forecast with its sector median, its own model and management. Report
peer counts, differences in target units, support and ranking direction.
Keep raw dollar comparisons within comparable groups. Rank across sizes
on growth or margin.

Support a separate static issuer-effects challenger for retained issuers.
Recover each intercept as the retained issuer mean of y less the retained
mean of X times the within slopes from [fixed_effects](../../../finstack-quant/econ/src/panel/fixed_effects.rs).
Keep the [ordinary prediction contract](../../../finstack-quant/econ/src/regression/report.rs)
intact. Exclude future time effects and lagged dependent variables from this
static fit. A new issuer in a represented sector can receive the explicitly
requested pooled model if its features are available. An unseen fixed effect,
unknown sector or unsupported interaction returns a reason.

Use issuer clustering or existing two-way issuer and quarter clustering
for coefficient inference. Report group counts and failed covariance
checks. Evaluate by issuer, sector and horizon on both later dates and
held-out names. Aggregate losses with explicit equal-issuer weighting
within a target and comparable scale. Do not treat borrowers in one
quarter as independent forecast dates.

**Check.** Match a small explicit-dummy regression after singleton removal.
Exercise an exiting peer, changed membership, missing features, an unseen
issuer and an unrepresented sector. Alter withheld issuers and future
classifications and verify that earlier fits and peer lists stay frozen.
See [panel prediction conventions](https://search.r-project.org/CRAN/refmans/plm/html/predict.plm.html).

## 6 · Predictive distributions and downside validation

**Deliver.** Report base and scenario P10, P50 and P90 FCF, central 80%
prediction intervals and the frequency of negative FCF in simulated paths.
Start with two independently testable forecasts.

1. **Direct quantiles.** Use [quantile](../../../finstack-quant/econ/src/regression/quantile.rs)
   and `predict_quantile` separately by horizon and update slot on historical
   as-of features paired with matured outcomes. Retain the existing
   independent-row and issuer-cluster bootstrap options for coefficient
   uncertainty. Flag crossings and withhold invalid intervals. Never
   recursively feed a P10 prediction into the next P10 equation.
2. **Joint simulation.** For the dynamic and pooled forecasts, draw a
   complete conditional macro path from 4, shared across issuers. Propagate
   centered borrower innovations through every missing quarter, using the
   same sampled dates across correlated targets and issuers. Start with
   four-quarter moving blocks of contiguous, aligned training residuals.
   Sample blocks until every intervening quarter is covered, trimming only
   the final block. Report support and refuse unsupported joint draws. Document
   independence of future residual shocks from the modeled macro innovations,
   check that assumption in the training sample and disclose fixed parameters.
   Preserve constraints on every draw. Compute R-7 quantiles after propagation.
   Keep model-based intervals separate from [mean confidence intervals](../../../finstack-quant/econ/src/regression/report.rs)
   and from coefficient bootstrap results.

Use Core's seeded streams and [quantiles](../../../finstack-quant/core/src/math/stats/quantile.rs).
Store the seed, replication count, successful draws and failure causes.
Use common draws for paired scenario differences. Require a complete set
of valid draws in the reference example. Surface failed simulations without
replacement or silent clipping. Keep full paths optional and bound their size.

**Score.** Extend `evaluate_forecasts` with quantile-specific comparisons
on common dates. With `u = actual − q`, use pinball loss
`u × (τ − 1[u < 0])`. Report strict lower-tail counts, ties, empirical
coverage, interval width and interval score by target, horizon, slot and
cohort. Include denominators. For dependent outcomes resample contiguous
blocks of forecast dates with all issuers together. Choose block length
on development data to cover the forecast overlap. Keep descriptive scores
when support cannot justify inference. Compare forecasts at like quantile levels.
Score a predicted distribution only where one was supplied.

**Check.** P10 of $6m against $4m gives a $1.8m loss and one lower-tail
breach. Test ties, crossings, negative FCF and zero process variance.
Compare Gaussian linear cases with analytic predictive variance. Run seeded
independent simulation replications with known distributions, predeclare
Monte Carlo tolerances for 10% lower-tail frequency and 80% interval
coverage and report realized errors. Use an intentionally narrow forecast
as a failing control. The short Juniper holdout alone cannot certify tails.
See [prediction intervals](https://otexts.com/fpptr/prediction-intervals.html)
and [distributional scoring](https://otexts.com/fpptr/distaccuracy.html).

## 7 · Forecast combinations and error attribution

**Deliver.** Add `src/forecast/combination.rs` and `src/forecast/attribution.rs`. Compare the
management, seasonal, dynamic, pooled and eligible issuer models against
equal-weight and inverse-MSE combinations. Freeze the component list and
loss by target, slot, horizon and release policy. Use the same historical
out-of-sample decisions for every component. Include only results already
published at the new cutoff. Start with the latest eight matched decisions
and require all eight for learned weights in this example.

- Normalize inverse MSEs to sum to one. Split across exact zero-error
  components if present. Missing current components or insufficient history
  leave that combination unavailable. Always show effective dates, losses,
  weights and excluded cases. Freeze the selection rule before holdout.
  Retain the incumbent if evidence is insufficient for a change.
- Combine comparable point forecasts. A distributional combination requires
  full predictive distributions with a common target and release convention.
  Form a weighted mixture and take its quantiles. Exclude point-only guidance
  from that specification. Never average reported percentile endpoints.
- Explain a **forecast update** by rerunning revisions, new data, changed
  assumptions or guidance, refitting and weight changes in a documented
  order. Hold everything else fixed at each step. For unchanged membership,
  `ΔF = Σ w_old × Δf + Σ Δw × f_new`. Show membership changes separately.
  Sequential contributions depend on ordering.
- Explain a **forecast miss** using the original model and weights. Let F
  be the frozen forecast, G the same projection using subsequently observed
  economic drivers, A the first actual and B its revision. Reconcile
  `F − B = (F − G) + (G − A) + (A − B)`. Label the terms driver error,
  remaining borrower error and revision. Hold the original borrower history
  fixed. Show opaque external forecasts as unattributed where a rerun is
  impossible. Keep every hindsight calculation out of model selection.

**Check.** Historical MSEs of 1 and 4 give weights 0.8 and 0.2. Applied to
the supplied $10m management and $6m challenger forecasts, the result is
$9.2m, missing by +$5.2m initially and +$6.2m after revision. This is a
hand check with prescribed losses. Estimate actual replay weights using
only earlier records. Test zero loss, missing members, changed membership,
exact contribution totals and late revisions. Perturb future outcomes and
verify earlier forecasts, selected models and weights remain unchanged.
See [forecast combinations](https://otexts.com/fpptr/combinations.html).

## Delivery and verification in every increment

**Rust and contracts.** Add the smallest usable model variant and calculation
with its first caller. Re-export public items from [lib.rs](../../../finstack-quant/econ/src/lib.rs).
Use typed serde and JsonSchema specifications, results and computed examples
in the [schema registry](../../../finstack-quant/econ/src/schema/registry.rs).
Replace the single-calendar forecast records in increment 1 and update all
consumers together. Cover `evaluation_example`, the Rust simulation and
inference fixtures, the three applied examples, the shared credit fixture,
its umbrella and host checks, the [capstone notebook](../../../finstack-quant-py/examples/notebooks/10_capstone/credit_review.ipynb)
and its date documentation. Keep the independent numerical reference values
for unaffected studies. Update [method records](../../decisions/financial/econ/README.md),
[contracts](../../CONTRACTS.md), [references](../../REFERENCES.md) and the
[Econ README](../../../finstack-quant/econ/README.md) in the same change.

**Host delivery.** Keep one Rust implementation. Mirror `forecast`,
`evaluate_forecasts` and `explain_forecast` as Python snake case and WASM
`forecast`, `evaluateForecasts` and `explainForecast`. Register PyO3 functions
in [bindings/econ](../../../finstack-quant-py/src/bindings/econ/), with
matching [stub fragments](../../../finstack-quant-py/finstack_quant/econ/),
doctests, explicit exports and the [parity ledger](../../../finstack-quant-py/parity_contract.toml).
Register WASM adapters in [api/econ](../../../finstack-quant-wasm/src/api/econ/),
typed JSDoc, [type exports](../../../finstack-quant-wasm/src/prelude.d.ts),
[facade](../../../finstack-quant-wasm/exports/econ.js) and TypeScript cases.
Regenerate derived artifacts. Preserve row order, nulls, diagnostics and
model keys in both hosts.

**One executable case.** Build `finstack-quant/econ/examples/quarterly_borrower.rs`,
`finstack-quant-py/examples/scripts/quarterly_borrower.py`, a notebook under
`07_advanced_quant/` and `finstack-quant-wasm/examples/quarterly-borrower.mjs`.
Each reads the same JSON and exercises the public calls. Add a browser worker
following the [vintage example](../../../finstack-quant-wasm/tests/browser/vintage-forecast.html).
Register test modules in [tests/main.rs](../../../finstack-quant/econ/tests/main.rs).
Record independent R or direct algebra references, source versions, seed,
axes and per-method tolerances in [golden evidence](../../../finstack-quant/econ/tests/golden/EVIDENCE.md).
Compare identifiers, dates, statuses, counts and masks exactly. Use the
[host checker](../../../finstack-quant/econ/tests/golden/host_check.py)
for numeric agreement. Test invalid inputs in each host.

**Resource checks.** Preflight checked dimensions for windows, model pairs,
covariance blocks, scenarios, outputs and host copies against the existing
[workspace limit](../../../finstack-quant/core/src/math/limits.rs). Bound
total replay work separately. Process one decision at a time and retain only
the draws needed for summaries. Benchmark a single review and the full panel
replay in [Criterion](../../../finstack-quant/econ/benches/econ.rs). Record
peak memory and elapsed time in native and browser runs before setting
operational limits.

Run the relevant checks from the workspace root as each increment lands.

```sh
mise run gen-write
mise run rust-lint-crate -- finstack-quant-econ
mise run rust-test-crate -- finstack-quant-econ
mise run python-build
mise run python-test-file -- finstack-quant-py/tests/test_econ.py
mise run python-test-file -- finstack-quant-py/tests/parity/test_parity_ledger.py
mise run wasm-test
node finstack-quant-wasm/tests/facade/econ_export.mjs | uv run --no-sync python finstack-quant/econ/tests/golden/host_check.py
```

Run the slow simulations with `mise run rust-test-crate -- finstack-quant-econ --slow`.
Execute the examples and notebook, then serve the repository over loopback
and check the borrower worker's `#results[data-status=passed]` following
the [browser protocol](../../../finstack-quant-wasm/tests/README.md).
Run `mise run slice-gate` before a slice commit and `mise run all` at plan
completion. Record executed gates separately from numerical validation.

## When the 80% target is met

Alongside implementation, sample four quarters of recurring **Econ forecasting**
work. Record unique task IDs, prior analyst minutes, required host, decision
dates, source snapshots, expected outputs and independent review criteria.
Include difficult and abandoned cases. Use the first three quarters for
prioritization. Hold the fourth back for blind replay, then shadow one live
cycle. Revisit publication-dependent checks when the outcomes mature.

For each evaluation period, divide baseline minutes for independently
accepted tasks by baseline minutes for **all** sampled tasks, including
failures. Count a shared task once. Require at least 80% in both periods,
show macro and borrower results separately and require an accepted case in
each. An accepted task must reproduce the decision in its required host,
reconcile the inputs and result, explain material exclusions and need no
unplanned spreadsheet correction. Unresolved look-ahead or material
reconciliation errors block acceptance.

Report forecast availability, errors versus the incumbent, downside
calibration and actual time saved separately. Freeze materiality thresholds
and the model-switch rule with the credit team before the blind replay.
The [existing time log](../../../scripts/tests/fixtures/credit-coverage.csv) is synthetic
and spans other business activities. It supplies no observed coverage
estimate for this work.
