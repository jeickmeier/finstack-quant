# Econ investment research remediation

**Status:** Complete for engineering — the
[Juniper verification record](../../../finstack-quant/econ/tests/golden/INVESTMENT.md)
documents the 31 slices, independent controls and cross-host replay delivered
in `5f1d52f7ca`. Validation on held-out real data remains a prerequisite for
business use.

The original plan covered the eight-stage Juniper expansion on the working
tree at `9e8236fafb`. Its IDs belong to the investment research review, not
the [earlier quarterly borrower remediation](../partial/ECON-2026-12-14-REMEDIATION.md).
Slices 02–04 were release blockers for the affected estimates; slice 31
qualified the linked borrower, facility, issuer selection and asset rotation
workflows across Rust, Python and WebAssembly.

## Delivery order

The numbered order is safe for serial delivery. “After” lists required predecessors for parallel work. Start 02 and 04 immediately after 01. While those run, 05–06, 09, 11–12, 14–15, 17 and 20 have independent starting points. Serialize edits to common files and regenerate from the merged source before accepting each public change.

| Stage and [decision records](../../decisions/financial/econ/README.md) | Slice → review item | Observable result |
| --- | --- | --- |
| [1 · Forecast selection](../../decisions/financial/econ/expansion-1.md) | 12 → S02, 13 → Q08, 14 → Q09 | Shared comparison sample and unit-invariant decisions |
| [2 · Selection and rotation](../../decisions/financial/econ/expansion-2.md) | 09 → Q03, 10 → S01, 11 → Q10 | Calibrated uncertainty and one compounding pass per benchmark window |
| [3 · Statement forecasts](../../decisions/financial/econ/expansion-3.md) | 15 → Q04, 16 → B03, 17 → Q11, 18 → C01, 19 → S04 | Reusable fits, supported panel inference and only required drivers |
| [4 · Credit outcomes](../../decisions/financial/econ/expansion-4.md) | 07 → Q05, 20 → Q06, 21 → Q17, 22 → Q07, 23 → S05 | One information set, coherent default paths and bounded evaluation |
| [5 · Shock analysis](../../decisions/financial/econ/expansion-5.md) | 04 → Q02, 24 → S06 | Date-supported inference and one projection result |
| [6 · Macro nowcasts](../../decisions/financial/econ/expansion-6.md) | 26 → Q12, 27 → C02 | Auditable vintage failures and reconciled news |
| [7 · Regimes and exposures](../../decisions/financial/econ/expansion-7.md) | 02 → Q14, 03 → Q01 + B02, 25 → S03 (also stage 6), 28 → Q13 | Consistent Kalman updates, variance estimates and identified states |
| [8 · Conditional risk](../../decisions/financial/econ/expansion-8.md) | 08 → Q15, 29 → Q16 | Feasible volatility optimum and supported predictive means |
| Shared evidence and hosts | 01, 05 → B01, 06 → B04, 30 → S07, 31 | Mask-safe input, complete cases and tested serialization |

### Decisions that affect interpretation

The timing in 21, event order in 22, overlap inference in 09 and multivariate moment rule in 29 are proposed methods. Record each decision and its validation separately in the relevant stage record before treating the output as qualified. Keep the established common-sample and verified-depth rules for forecast comparisons, matched month and lag availability for nowcast uncertainty, and separate issuer and facility identities.

### Rules for every slice

- Paths below start in [Econ source](../../../finstack-quant/econ/src/) unless qualified. `examples/` and `benches/` start in the Econ crate root. `golden/` means [the numerical references](../../../finstack-quant/econ/tests/golden/). `Py/` and `Wasm/` mean [the Python package](../../../finstack-quant-py/) and [the WASM package](../../../finstack-quant-wasm/). Each slice includes its tests and the relevant decision record, examples and host changes. The size bands estimate absolute net change in handwritten production lines only. XS is under 25, S is 25–75, M is 76–175, L is over 175. Deletions count as a reduction. Tier 2 is internal consolidation, 3 changes a public contract and 4 affects numerical, timing or serialization guarantees.
- Demonstrate the failure on the reviewed code, then land the regression and fix together. Add a valid neighboring case that must still work. For repeatable stochastic checks, freeze seeds, input ordering, draw counts and the reference implementation version. Keep one canonical implementation in Rust. Reuse rank solvers, compensated sums, validation, workspace guards and dated views already present. No parallel formats, compatibility shims, new estimator framework or blanket tolerance change.
- Distinguish invalid input, unidentifiable fit and unavailable uncertainty. Reject invalid estimates. Where a point is identified, retain it, the sample and meaningful raw diagnostics. Use typed nulls and an actionable reason for unsupported tests, ratios or bands. Propagate this through downstream scores, rankings, simulation, examples and both hosts. Never substitute zero, NaN or an unqualified success.
- Roll back a failed slice as a whole, including generated contracts, in reverse dependency order. Preserve the independent reproducer and reopen the corresponding release check. Keep unrelated working-tree changes intact.

### Atomic host contract

For each affected operation, trace `lib.rs` → [registry](../../../finstack-quant/econ/src/schema/registry.rs) → both public facades → examples and generated consumers in the same change. Keep Rust and Python names identical and WASM names camelCase. Tests must call the public interfaces.

| Surface | Required work whenever affected |
| --- | --- |
| Rust and schemas | Update input and fit types, validation, exports, registered selectors, composable examples, schema inventory and snapshots. Document exact arguments, dates, units, missing values and diagnostics. Check other consumers of a changed shared kernel. |
| Python | Update `Py/src/bindings/econ/`, registration and `__all__`, `Py/finstack_quant/econ/` mirrored stub fragments, `__init__.pyi`, `pydoc!`, doctests and exception contracts using `src/errors.rs`. Regenerate `Py/finstack_quant/_wire/econ.pyi`. Check the [parity ledger](../../../finstack-quant-py/parity_contract.toml) against the live API. |
| WASM | Update `Wasm/src/api/econ/`, typed wasm-bindgen arguments and returns, Rustdoc with JSDoc and runnable examples, `exports/econ.js` and the public facade. Regenerate `index.d.ts`, `types/generated/econ/econ.ts` and `facade-surface.json`. Check actual nullable cells, omitted keys, array order and thrown errors. |
| Both hosts | Check the relevant `validation`, `markets`, `fundamentals`, `credit`, `dynamics`, `risk` and `evaluation` modules. Match exact keys, order of arrays, masks, reasons, IDs, integers and iterations. For finite continuous values retain `abs(delta) ≤ 1e-10 + 1e-8 × abs(reference)` from [host_check.py](../../../finstack-quant/econ/tests/golden/host_check.py). Independent numerical references have their own justified, locked tolerances. |

## Evidence and release blockers

### 01 · Freeze the evidence

**After** none · Tier 2 · XS

Extend `golden/EVIDENCE.md`, the existing per-method R and Python references, focused Rust tests, `Py/tests/test_econ_investment.py` and `Wasm/tests/facade/econ_investment.mjs`. Port the controls described below into the repository. Record revision plus working-tree diff identity, tool versions, inputs, seeds, conventions, expected values or error categories and tolerances. Keep independent calculations separate from outputs generated by Econ. Build all hosts from that same tree.

**Accept when** the controls distinguish the two blockers on the old tree, independently checked positive cases pass, and both [compact and expanded replays](../../../finstack-quant/econ/examples/investment/README.md) can be recreated without private audit files. Capture elapsed time, work counts, allocations where available and compact payload sizes using `benches/econ/research.rs` and `Wasm/benchmarks/econ.mjs`. Save baselines outside versioned generated outputs.

### 02 · Use one observation projection · Q14

**After** 01 · Tier 4 · M

In `series/state_space.rs` and `switching/dynamic.rs` derive the predicted variance, state–observation covariance, gain and likelihood from the same projected covariance factor. Reuse the existing positive semidefinite factorization and compensated accumulation. Preserve valid rank-deficient priors, missing measurements and deterministic observations. Return a diagnostic if a projection cannot be resolved reliably. Remove the independent variance reconstruction.

**Accept when** the rank-one prior with all entries one, zero mean, loading `[16777216, −16777215]`, observation 1 and noise variance 0.01 matches its one-state equivalent. Innovation variance is 1.01, both posterior means are 1/1.01 and log likelihood is about −1.41896. Compare posterior covariance, subsequent updates and smoothing against `golden/kalman.R`, including missing dates and a genuinely singular observation.

### 03 · Certify dynamic variance fits on all hosts · Q01 + B02

**After** 02 · Tier 4 · M

In `switching/dynamic.rs` and `optimize.rs` scale from observed training rows only. Transform response, state means, prior and innovation covariances, observation variance and reported likelihood consistently. Preserve fixed zeros. Initialize free variance scales from training residuals with a second, independently scaled start and verify the per-observation score independently of the starting objective, nearby feasible likelihood values and alternate starts. Reject unbounded or unresolved fits. If shared optimizer behavior changes, test all seven consumers in this slice, including `fit/regime.rs`, `switching/regime.rs`, `migration/ordered.rs`, `survival/hazards.rs`, `volatility.rs` and `correlation.rs`.

Trace identical parameter evaluations, gradients and stopping decisions on native and WASM builds before replacing divergent math. Add the registered `dynamic_regression` case with `train_rows=10`, `x=[−2,2,1,0,−1,−2,2,1,0,−1,−2,2]` and `y=[−2,6,−5,4,−6,4,−5,6,−2,−3,3,3]` to full host comparison. Retain the fixed-parameter example.

**Accept when** a fixed zero state with ten alternating ±1,000,000 observations yields measurement variance 10¹² from starts 1 and 10¹², including after conversion to millions. Ten identical twos with an uncertain constant and zero process variance must fail the unbounded fit. Changing held-out responses leaves fitted parameters, iterations and earlier filtered states unchanged. Both fitted and fixed examples agree across hosts, including iterations.

### 04 · Establish independent shock support · Q02

**After** 01 · Tier 4 · L

In `projection.rs` check shock and instrument support per horizon and state after eligibility, lags, controls, fixed effects and singleton removal. Delete whole dates from that design, reabsorb effects and test conditional rank and first-stage relevance without rebuilding lags across gaps. Apply the same test to the common sample used for simultaneous bands. Use [cluster influence](https://arxiv.org/abs/2205.03288) as a diagnostic and the source-scale checks in `regression/covariance.rs` and `regression/linear.rs` for scores. Bound work before resampling. Suppress affected standard errors, pointwise and simultaneous bands, Wald and Anderson–Rubin tests. Preserve estimable responses and explain each omission.

**Accept when** 101 dates with `shock=1[t=0]`, alternating ±1 responses and zero horizon, lags and bandwidth yield no unsupported interval. Use the same indicator as instrument for `(−1)^floor(t/2)` and duplicate the panel across issuers. Neither creates independent shock dates. Repeat `x=[−1,0,1,0]` and `y=[−3,1,3,−1]` 25 times and retain slope 3 without false precision. Reproduce seed 6 over 2,000 Gaussian trials as an availability test for the singleton. Separately check coverage for diffuse shocks, strong instruments and joint bands against `golden/projection.R` and the simulation protocol in 09. Define that protocol in 01 so 04 can run independently of the signal implementation.

## Host coverage and estimation

### 05 · Reject masked nested Python inputs · B01

**After** 01 · Tier 4 · XS

Use the existing `check_mask` at the recursive conversion boundary for `Py/src/bindings/econ/input.rs` and `Py/src/bindings/json_bridge.rs`, before any `tolist()`. Limit the behavior change to the promised Econ contract. Avoid walking an already materialized Python object tree a second time.

**Accept when** active masks in measurements, nested dictionaries, lists of array rows and penalized imputation inputs raise the documented `ValueError` before fitting. All-false masks match plain arrays. Explicit `None` in optional positions matches Rust missing values and JS `null`. Preserve rank, dtype and nonfinite errors. Test other bridge callers if shared code changes.

### 06 · Make replay omissions detectable · B04

**After** 01 · Tier 3 · S

Give `examples/investment.rs` and its `credit.rs` and `markets.rs` calls semantic IDs by panel, operation, purpose, origin or cutoff, issuer, facility, scenario and asset where applicable. Define expected identities and multiplicities independently under `golden/` from the experiment design and eligibility rules. Validate case identity against arguments. Keep this separate from the [operation inventory](../../../finstack-quant/econ/tests/golden/investment_methods.json). Both `Py/examples/scripts/investment.py` and `Wasm/examples/investment.mjs` must check exact coverage and select displayed cases by ID.

**Accept when** both scripts pass fresh compact and expanded traces and reject the 18-of-60 reduction, a duplicate replacing a missing call, an unexpected ID, an earlier cutoff, swapped scenarios and a missing rotation date. Test these mutations automatically. Update expectations deliberately when 21–22 and 29 change eligibility. Never derive the expected set from the trace being checked.

### 07 · Make facility hazards translation invariant · Q05

**After** 03 · Tier 4 · S

In `survival/hazards.rs` anchor, center and scale nonconstant predictors, including duration where active. Preserve the unpenalized intercept and summed objective with ridge on raw slopes by transforming each penalty with its column scale. Back-transform intercepts and slopes together. Verify fitted probabilities and the penalized score in original units. Retain separation, cause ordering, deterministic maturity and binary-logit behavior.

**Accept when** two groups at x = 0 and 1 with stay/default/refinance counts (6,1,3) and (2,6,2), ridge 0.01, retain default probabilities near 0.1028 and 0.5972 after adding 10⁷. Match likelihood, slopes, adjusted intercepts and multistep incidence against independent penalized calculations in `golden/survival.R`. Repeat for zero penalty, alternate units with adjusted penalty, and the one-cause path.

### 08 · Verify GJR and DCC constraints in model units · Q15

**After** 03 · Tier 4 · M

In `volatility.rs` check one-sided feasible derivatives in variance units for the intercept, positive and negative shock slopes `alpha` and `alpha + gamma`, and persistence `beta`. Check coupled stationarity directions too. Fit relevant constrained faces and compare accepted candidates from multiple starts. Reject a remaining feasible improvement. Withhold unsupported Hessian errors at active constraints. Apply the same acceptance principle to `correlation.rs`, testing DCC weights separately from the fitted margins.

**Accept when** `golden/volatility.py` independently evaluates the following decimal returns with initial variance equal to their mean square.

```text
0.001 × [3,−2,9,9,−8,−2,2,0,5,9,−7,0,−7,−5,−7,1,7,8,−8,−3,−3,8,−5,7]
```

The candidate must match or improve on the feasible log likelihood near 89.50118 from `(omega, beta, positive slope, negative slope) = (27.6946959281517e−6, 0, 0.4693047242013, 0)`. Reconcile next variance near 5.0691×10⁻⁵ against the independently constrained optimum. Confirm the old 10⁻⁶ feasible step now yields no resolved gain. Test interior, boundary and symmetric cases, then DCC covariance and positive semidefiniteness against `golden/correlation.R`.

## Signals and forecast selection

### 09 · Calibrate inference for overlapping windows · Q03

**After** 01 · Tier 4 · L

In `signal_evaluation.rs` and `signals/study.rs` separate holding length, actual retained dates and dependence estimation. Preserve all eligible arithmetic means and counts. For automatic inference, first evaluate a studentized moving-block procedure on common calendar dates, sharing draws across assets and retaining gaps. Reuse the existing block and workspace checks in `evaluation/cohorts.rs` where applicable. Benchmark against the current `h−1` Bartlett rule and [data-dependent HAC bandwidth selection](https://www.nber.org/papers/t0144). Select one calibrated automatic method. Keep explicitly requested bandwidths in direct studies visible and subject to support checks.

For each delay, horizon and statistic, report method, actual bandwidth or block length, available dates, disjoint holding windows and any withholding reason. Predefine a minimum support rule using calibration data. Keep unsupported short studies descriptive. Check information coefficients, bucket spreads and Fama–MacBeth premia separately for selection and rotation.

**Accept when** the following statistical protocol passes and is documented in `golden/signal_evaluation.R` and the slow tests.

- Reproduce the audit with Python `random.Random(7)`, 512 trials, 240 origins starting at 0, four equally weighted assets ranked 1–4, two buckets, zero benchmark, no delay and independent Gaussian simple returns of 1% standard deviation generated by period then asset over periods 1–251. Record the old 26 and 76 rejections at 1 and 12 months. These are diagnostics, never acceptance targets.
- Lock the method, support rule, work limits, held-out seeds, trial count and tests before final simulation. Proposed qualification uses at least 2,000 independent trials per supported design, nominal 5% tests and simultaneous 99% exact binomial acceptance bands with multiplicity adjustment. Report inference availability separately. Require valid inference on the prespecified well-supported designs and increased rejection under a planted signal. No tuning on qualification seeds.
- Use actual compounded returns at 1, 3, 6 and 12 months, irregular gaps, persistent shocks, delayed entry and the 12-date Juniper example. Verify supported estimates against independent calculations. For 04 test marginal and familywise coverage on their own supported designs. If calibration fails, keep the affected automatic inference unavailable and the qualification open.

### 10 · Compound each benchmark window once · S01

**After** 09 · Tier 2 · S reduction

In `signal_evaluation.rs` and `signals/{forward,study}.rs` replace the dummy mutable security row with one benchmark outcome and missing reason per benchmark, period, delay and horizon inside the call. Reuse the sorted date groups in both summaries. Keep security exits, terminal proceeds, cash reinvestment, complete loss and exclusions security-specific.

**Accept when** each reviewed expanded credit and equity case reduces 10,060 benchmark evaluations to 48 distinct windows. Confirm counts against the actual unique keys if eligibility changes. Compare every ordered row, tie, date, missing reason and statistic with the uncached reference for benchmark equal to cash, missing benchmarks and exits before and after entry. Measure time and peak memory.

### 11 · Handle perfect forecasts and market trackers · Q10

**After** 01 · Tier 4 · S

In `returns/predictive.rs` anchor historical means and propagate arithmetic uncertainty into benchmark squared errors before dividing. In `returns/events.rs` carry market and security operand scales through expected returns, residuals and cumulative abnormal returns. Keep event counts, warnings and descriptive returns. Explain undefined relative scores and unresolved tests.

**Accept when** 48 identical 1% returns yield 22 three-period forecasts and unavailable relative R². Replicate `(t mod 9 − 4) × 0.01` across 100 securities and 300 sessions with events `62+i` and 60-session estimation windows. The exact tracker must give no spurious significance or one-sided interval. A resolved perturbation and a variable benchmark must still yield results consistent with `golden/returns.R`.

### 12 · Align forecast groups once · S02

**After** 01 · Tier 4 · S reduction

In `evaluation/{forecast,scoring}.rs` expose an internal validated group view with retained schedule, submissions, actual IDs, exclusions and verified recursion depth. Consume it directly from `calibration/{comparison,range}.rs`. Remove reconstruction from summary counts and discarded paired, cohort and bootstrap work. Preserve existing bounds, supersession, first-release and vintage policies.

**Accept when** any two named models and three or more on common support give identical aligned IDs, counts, weights, reasons and draws before and after extraction. Exercise delayed filings, revised actuals, mixed or unverified depth, missing peers and workspace limits. Check that calibration alone performs no unrelated bootstrap. Keep verified common depth distinct from reported fiscal horizon.

### 13 · Preserve forecast ties through unit conversions · Q08

**After** 12 · Tier 4 · S

In `evaluation/scoring.rs` and `calibration/{comparison,range}.rs` derive absolute rounding bounds from the original operands through subtraction, chosen loss and paired differences before normalization. Use those bounds for regressor rank and tie decisions in encompassing, model confidence sets and pairwise tests. Avoid fixed monetary cutoffs.

**Accept when** ten rows indexed 0–9 with actual `40+3i` and forecasts `45+i` and `46+i` lack a varying contrast. With actual `10+3i` and forecasts one cent either side, both tied models survive with p = 1. Repeat in cents, dollars and scaled units. Check small resolved differences and three-model elimination against independent high-precision losses and fixed resampling draws in `golden/calibration.py`.

### 14 · Verify the exported penalized model · Q09

**After** 01 · Tier 4 · S

In `regularization.rs` center on a training anchor, handle columns unresolved at source precision as constants, and preserve training-fold imputation. Check the free intercept stationarity condition and slope optimality along the path. Reconcile standardized training fits with predictions from the exported raw model. Reject unresolved transformations.

**Accept when** four copies each of `0.1+0.2` and `0.3` with responses 0 then 1 at λ = 0.01 produce zero slope and mean prediction 0.5. Test a small resolved predictor, true constants, missing rows, penalties and future-data perturbations against `golden/regularization.R`. Validate actual `penalized` → `predict_penalized` on both hosts.

## Fundamentals and borrower forecasts

### 15 · Search the full mixed-model profile · Q04

**After** 01 · Tier 4 · M

In `hierarchical.rs` evaluate the [profiled REML criterion](https://www.jstatsoft.org/article/view/v067i01) at zero, across the existing broad grid and around reciprocal group sizes. Bracket and refine each plausible minimum with bounded work. Compare the actual criteria before choosing a fit. Reject flat or runaway profiles. Report competing minima and the implied change in shrinkage when statistically similar fits give materially different offsets. Document the threshold and deterministic tie rule.

**Accept when** `golden/hierarchical.R` independently evaluates dense covariance likelihoods for four singletons at ±2.13 twice and three 60-row names at means −0.16, 0, 0.16 with alternating ±√(59/60). Under the audit's additive constant the winning objective is about 972.9269, ratio 0.0116894 and positive singleton offset 0.0246. Check reordered, balanced, pooled-at-zero and unresolved panels. Verify offsets in the linked forecast.

### 16 · Make mixed fits reusable after serialization · B03

**After** 15 · Tier 3 · S

In `hierarchical.rs` and `schema/registry.rs` build the prediction example from the registered estimate. Retain issuer weights as analyst diagnostics and validate their consistency against variance components and counts using the propagated precision of the published 12-digit data. Keep validation local to that identity. Do not relax the general comparison tolerance.

**Accept when** live fits and published `mixed_effects_fit` examples pass schema validation, JSON save/load and `predict_mixed` for known issuers and an unseen issuer in a known sector in all hosts. Reject a materially altered weight, inconsistent counts, changed issuer sector, invalid terms and unknown sector.

### 17 · Check dynamic panel support by coefficient · Q11

**After** 01 · Tier 4 · M

In `dynamic_panel.rs` reuse issuer groups, transformed instrument–regressor moments and the scaled rank tolerance in `weight_map`. For each issuer deletion check remaining instrument support and which coefficients are estimable from the remaining moment Jacobian. Verify optimized checks against literal deletion. Handle one-step and corrected two-step weighting separately. Keep meaningful raw covariance, identified coefficients and supported peer errors. Name the affected terms in the unavailable reason.

**Accept when** the registered panel with `max_lag=2`, `x=1[issuer=1 and period≥3]` and `y[1]=y[0]` retains its identified one-step coefficient 0.3125 but no near-zero singleton error. Exercise the two-step case, a replicated issuer, loss of an instrument and genuinely distributed controls against `golden/dynamic_panel.R`. Check unaffected coefficients and serial tests separately.

### 18 · Request drivers from the equation · C01

**After** 15 · Tier 4 · M

In `forecast/{engine,projection,replay,validation}.rs` resolve dependencies from the target, actual terms, interactions, lags, issuer, horizon and requested scenario. Use that same requirement set for validation, history selection and projection. A local baseline must not force macro estimation. Keep dated availability and dynamic stability rules. Scope a missing required driver to dependent equations, including explicitly conditioned scenarios.

**Accept when** the penultimate Juniper decision with FCF, debt only, lag order (1,0), no interactions and models `mixed` and `nardl` yields identical horizon-zero estimates with and without the macro archive. Compare the audit's roughly $8.75m and $10.34m with any independently justified changes from 15. Exercise a genuinely required macro term, local and macro targets together, downside paths and missing borrower debt.

### 19 · Store each fitted equation once · S04

**After** 16, 18 · Tier 3 · M reduction

In `forecast/{engine,projection,replay}.rs` keep common forecast metadata plus one authoritative model-specific payload. Dynamic and asymmetric evidence uses `ArdlFit` for terms, coefficients, exclusions, lag scores and spectral radius. Preserve panel intercept maps, mixed effects, direct quantile lineage, warnings and uncertainty. In `structural_change/asymmetric.rs` share signed-lag selection, calculating multipliers and Wald diagnostics only for callers that consume them. Migrate `forecast/attribution.rs`, exports, `examples/quarterly_borrower.rs`, `Py/examples/scripts/quarterly_borrower.py` and `Wasm/examples/quarterly-borrower.mjs` in the same slice.

**Accept when** schema, round-trip and replay tests preserve predictions, attribution contributions, selected orders and provenance. Compare the public NARDL report to `golden/structural_change.R`. Count duplicate fields and bytes on identical inputs. The reviewed trace had 2,604 duplicate fits and a measured 1,376,871-byte opportunity. Require no duplication and a smaller payload. Measure runtime separately.

## Linked credit study

### 20 · Reconcile borrower states at common dates · Q06

**After** 01 · Tier 4 · S

In `migration/{mod,ordered,evaluation}.rs` build one cutoff-aware consistency check keyed by issuer and economic quarter. Match each visible start with all visible endpoints at that date, using checked horizon arithmetic. Enforce absorbing borrower default chronologically. Preserve valid overlapping histories, publication delays, missing labels, issuer independence and existing duplicate-decision rejection. A facility refinancing changes only the loan history.

**Accept when** the evaluation case with issuer X defaulting in quarter 4 then starting quarter 4 in grade A fails, as do conflicting performing grades and a later resurrection. Test the fit path too. Consistent overlaps and shuffled rows must pass. An unpublished endpoint cannot change the current scores or expose its state through an error. Recheck probabilities and losses against `golden/migration.R`.

### 21 · Freeze the credit, financial and market information set · Q17

**After** 06, 20 · Tier 4 · L

**Timing assumption for the plan** — Use the September 30, 2025 Juniper decision and inclusive September 29 cutoff across the linked review. Date grade releases, loan starts and exits, observation status, filings and revisions independently in `golden/investment.py` and `examples/investment.rs`. In `examples/investment/credit.rs` filter by availability day before converting to model quarters. Keep subsequent market returns and credit outcomes on their separate scoring clock. Apply the corresponding origin-specific cutoff in every historical replay.

In `examples/investment/markets.rs` select the latest visible grade, spread, characteristics and membership for each decision. Remove reliance on future listing length to set membership. Keep a later exit in outcome processing. Train rotation only on published month-end returns. Compute the forecast depth from the last released month to the first investable month, then select the correct forecast row. For a September 29 cutoff with August as the latest released month, October requires the second step. Update 29 and both replay consumers accordingly.

With Q2 as the last verified common close, start from Q2 grades and facilities with verified opening exposure. Handle dated intervening openings and exits explicitly. Exclude unresolved opening states with reasons. Include Q3 as the first projected credit interval, using the same lagged FCF convention as training. Label the origin, first interval, endpoint and conditioning event in every report. Calculate four-quarter risk and its realized outcome from the same origin. If showing Q4-forward conditional risk, propagate possible Q3 states and condition on survival or continued exposure explicitly. Never use realized Q3 status to select cases. Recompute ages, maturities, follow-up, exposure paths, manifest and denominators together.

**Accept when** shifting a close across the cutoff by one day changes exactly the eligible records. Mutating all post-cutoff labels, filings, exits, replacement loans, market data and grades leaves frozen training IDs, open loans, forecasts and ranks unchanged. Show eligible, excluded, forecast, censored, pending and scored counts per population, cause and horizon for both panels. Verify Spruce stays held out, Pulp's follow-up is handled by actual maturity, and BoxCo and Firm-012 are traced across exits. Recompute reported PDs from the complete freeze.

### 22 · Produce coherent borrower, grade and facility paths · Q07

**After** 07, 21 · Tier 4 · L

Proposed event order for the linked fixture in `examples/investment/credit.rs` and `survival/{curves,hazards}.rs` follows `golden/investment.py`. Keep the independent marginal APIs available for standalone research. Fit borrower default once. Estimate refinancing and prepayment conditional on surviving borrower quarters while still open and before contractual maturity. Exclude default and deterministic terminal intervals from that conditional likelihood, retaining all earlier at-risk intervals. Use the borrower hazard for grades and every open loan on that scenario. Preserve the fixed 12-name peer comparison and run the loan feasibility checks for every additional eligible issuer in the expanded panel. Keep the composition in Rust, with joint results covered by replay. Never clip independent marginal forecasts.

For opening loan survival `S` and conditional borrower hazard `d`, allocate `S × d` to default. At age 16 allocate the surviving balance to maturity. Earlier, multiply the conditional refinance, prepayment and stay probabilities by `S × (1 − d)`. Carry only stay mass to the next age. A replacement facility starts a new spell and borrower history continues. Check cause order, dates, identifiers, ages and scenario alignment. Expose one typed Rust function, `facility_path` / `facilityPath`, from both `credit` adapters on the public Econ namespace and add it to the inventory. Feed it the dated borrower path and conditional exit probabilities so the hosts replay the actual joint calculation.

**Accept when** every eligible issuer, open loan, scenario and horizon combination satisfies nonnegative increments, absorbing exits, total mass one, grade default equal to borrower PD and cumulative facility default no higher than borrower PD. Check equal first-quarter default conditional on opening exposure. Recreate the earlier BoxCo age-two contradiction as a separate frozen control, then test the corrected common cutoff. Cover same-quarter default at maturity, refinancing followed by borrower default, prepayment, multiple loans and censoring. Independently multiply hazards and transition matrices.

### 23 · Bound delete-issuer survival scoring · S05

**After** 07 · Tier 4 · M

In `survival/evaluation.rs` use issuer totals for complete-outcome means and Brier scores. Compute concordance with one sorted tie-block sweep, subtracting pairs touching a deleted issuer exactly once, including pairs within that issuer. Preserve half-credit ties and competing events. With censoring, refit inverse censoring weights for every deletion. Estimate work and memory before the expensive step. If unsupported, keep valid scores and explain missing jackknife uncertainty. Keep literal deletion as a test oracle.

**Accept when** point scores, deletion replicates and standard errors agree with brute force for repeated issuers, ties, multiple causes, censored rows, singleton cases and loss of a class. Time 500, 1,000, 2,000 and 4,000 complete issuers with matched warm runs. Verify a single sort plus grouped passes in place of quadratic rescans and test the censoring work limit.

## Projections, nowcasts and conditional risk

### 24 · Consolidate projection results and IV estimation · S06

**After** 04, 06 · Tier 3 · M reduction

In `projection.rs` and `causal/iv.rs` extract the rank-checked solve, first stage and structural residuals so projections skip the discarded HC1 fit. Keep date aggregation, weak-instrument handling, HAC and block inference specific to projections. Preserve ordinary IV inference and distinct local and panel specifications.

Prove registry support with a test for `projection_fit.schema.json` containing both result examples. Use one `ProjectionFit` for both entry points. Replace both old result registrations and update `lib.rs`, `_dynamics.pyi`, WASM `dynamics.rs` and all generated consumers. Make `golden/investment_methods.json` specify input and result selectors and example indices. Remove the assumption that every operation owns a `<name>_fit` at index zero. Compare actual values in Node alongside schema validation.

**Accept when** every registered operation resolves to the intended input and expected output in both hosts. The two projection examples must exercise different samples. Compare full OLS and IV results, nulls, row IDs, first stages, weak cases and bootstrap draws to the corrected 04 baseline. Recheck ordinary IV against `golden/iv_gmm.py`. Verify the estimation path does not repeat the same first-stage solve for a given sample. Keep independent support checks and bootstrap refits.

### 25 · Share filtering and skip unused reports · S03

**After** 03 · Tier 4 · M

Split `series/state_space.rs` into a common forward update with only the outputs the caller needs. Use likelihood-only evaluation for optimizer trials in `switching/dynamic.rs` and keep the full path for the accepted model. Separate estimation from report assembly in `factors/{model,em}.rs` and `forecast/nowcast/factor.rs`. Historical refits need quarterly estimates and status. Preserve smoothing for EM, historical estimates that require it and final reports.

**Accept when** full and lean evaluations agree on likelihood and overlapping state outputs for complete, missing, singular and time-varying cases, including 02–03. Match factor means, convergence status, fitted parameters and current report fields against `golden/factors.R`. Instrument history allocations and report counts. Require zero unnecessary smoothers in likelihood trials and zero discarded historical reports. Measure both runtimes.

### 26 · Account for every historical nowcast attempt · Q12

**After** 18, 25 · Tier 4 · M

Replace error-to-absence conversion in `forecast/nowcast/factor.rs`. In `forecast/nowcast/bridge.rs` classify candidate vintages by cutoff, availability of outcomes, current monthly mask and lag match, insufficient history, convergence or numerical failure, and acceptance. Keep IDs, periods, cause and counts. Propagate invalid specifications. If an otherwise comparable refit fails, keep the valid current point and explicitly withhold affected covariance and dependent bands or simulations in `forecast/simulation.rs`. Continue enforcing minimum matched support.

**Accept when** Juniper origin 8102 close, one factor, monthly orders/inputs/fixing, quarterly averages output/cost/rate and tolerance 0.001 explains the historical 80-versus-24 iteration discrepancy (50 versus 31 aligned dates). Test forced nonconvergence even if both budgets now converge. Two converged runs must agree on selected dates, covariance and current points. Reconcile all exclusions and distinguish simple missing releases from failed fits in both hosts.

### 27 · Honor earlier cutoffs for factor attribution · C02

**After** 26 · Tier 4 · M

Pass `previous_cutoff` through `forecast/nowcast/{bridge,factor}.rs`. Reuse `factors/updates.rs` for the same target on a common grid. Freeze prior parameters and scaling while applying revisions then joint new observations. Attribute the remaining change to refitting. Populate the existing update fields in quarterly units. Return a specific update reason when the earlier estimate or decomposition lacks support. Keep ordinary bridge behavior.

**Accept when** origin 8102 with previous cutoff 20320 yields an update or explicit reason on every requested row. Verify `prior + revision + news + refit = current` and both intermediate totals against independent fixed-parameter filtering. Test revisions alone, news alone, both, unchanged releases, missing prior history and absent request. Ensure attribution cannot change current forecasts.

### 28 · Verify within-state identification · Q13

**After** 03 · Tier 4 · S

In `switching/regime.rs` require resolved rank and conditioning of each candidate state's training design weighted by square-root smoothed probabilities, including intercept and lags. Use the existing scaled rank solver, retain original term order and select among supported candidates only. Reject the fit clearly if none qualifies. Keep out-of-sample classifications based on filtered information.

**Accept when** no unsupported low-state slope survives the 100-row control. Use x = 0 for 50 observations, then alternating ±1 for 50. Set the two levels to −3 and `3+0.5x`, adding jitter `0.03 × (i mod 7 − 3)` throughout. Check nearly separated states, reordered terms, lagged outcomes, and a full-rank positive control against `golden/switching.R`. Verify later outcomes cannot change earlier filtered classifications.

### 29 · Gate Bayesian VAR means by horizon · Q16

**After** 21 · Tier 4 · M

In `bayesian.rs` determine support before aggregating draws. For the current unconstrained conjugate model, propose the conservative condition `h < posterior_df − series_count + 1`, with h starting at 1. Document its derivation using the [Student absolute-moment condition](https://www.stat.umn.edu/geyer/f14/5101/notes/n1.pdf#page=209) and verify the multivariate sufficient bound independently. Distinguish a proven nonexistent mean from one outside the verified range.

Make aggregate `BvarFit.forecasts` nullable by cell with horizon-specific reasons. Keep `bvar_fit.schema.json`, horizon-major order, finite draw paths, instability counts, P10/P50/P90, supported coverage and log scores. Do not trim unstable draws. Update `examples/investment/markets.rs` to pass missing signals through directly for the forecast row selected in 21, preserving exclusions and rotation coverage. Check nullable array elements in both host type systems and all benchmark consumers.

**Accept when** scalar no-intercept AR(1), observations [1,1], own lag prior 0, unit tightness and scale, posterior df 4, 2,048 draws and seeds 1 and 2 retain means through horizon 3 and withhold them at 4–6. Confirm quantiles remain available. Validate multivariate boundaries, unchanged earlier draws after extending the horizon and longer-history rotation with both immediate and delayed publication against `golden/bayesian.R`.

## Cross-host closure

### 30 · Limit special serialization to keyed results · S07

**After** 02–29 · Tier 4 · S reduction

Audit the transitive output schemas of all 33 reviewed methods and any new operation after regeneration. In `Wasm/src/api/econ/` test the existing `src/utils/serialize.rs` plain-object converter against `evaluation.rs`'s JSON round trip. Keep `keyed_result` for caller-owned maps, including forecast issuer intercepts. Switch proven plain records directly at their adapters only when the result is equivalent and measurements justify it. If a case fails equivalence, retain its safe converter and document the specific failing control. Avoid a runtime dispatcher.

**Accept when** the fit suite passes full comparison for explicit null versus omission, nested arrays, finite and rejected nonfinite inputs, numeric-looking keys, `__proto__`, `constructor` and `prototype`. Assert own properties and an unchanged object prototype for keyed results. Measure warm throughput, payload and memory for retained BVAR draws, factor reports and quarterly replay. Record the decision even if there is no speedup.

### 31 · Qualify the complete linked workflow

**After** 30 · Tier 4 · XS

Rebuild matching packages. Run compact and expanded Juniper studies from fresh inputs. Trace the focal dated FCF path into borrower credit and each issuer’s dynamic-minus-seasonal FCF gap into the bond and equity selection studies. Trace the distinct BVAR forecast of the next investable month into cross-asset rotation against cash. Compare exact cases, forecast and release IDs, available estimates, exclusions, grade and loan mass, uncertainty reasons and final outputs across hosts. Keep the independent R and Python references separate from parity comparisons. Update the [replay guide](../../../finstack-quant/econ/examples/investment/README.md), [evidence register](../../../finstack-quant/econ/tests/golden/EVIDENCE.md), Econ README and all eight decision records with actual results.

**Accept when** all 30 review IDs have a recorded result, pre-fix reproducer, post-fix check and positive control or measured simplification decision. No unexplained baseline shifts, new unbounded work, stale snapshots or missing host cases. Report failures and unrun checks explicitly. An unresolved correctness case keeps that operation unqualified.

### Verification commands for implementation

Run scoped tests for each slice. Include the negative cases in the common rejection fixtures where they apply to both hosts. Run the Python-only mask cases separately. After changing wire types, generators, bindings or the facade, run `mise run gen-write` before checking generated consumers. Review the generated diff. For individual commits run `mise run slice-gate` before each commit. For an uncommitted batch use scoped checks and run `mise run all` once at the end.

```sh
mise run rust-lint-crate -- finstack-quant-econ
mise run rust-test-crate -- finstack-quant-econ
mise run rust-test-crate -- finstack-quant-econ --slow
mise run rust-doc
mise run python-lint
mise run python-build
uv run --no-sync pytest -q finstack-quant-py/tests/test_econ*.py finstack-quant-py/tests/parity/test_parity_ledger.py finstack-quant-py/tests/test_runtime_docs.py
mise run python-test --doctest
mise run wasm-test
mise run wasm-doc
mise run wasm-test --doctest
node finstack-quant-wasm/tests/facade/econ_export.mjs --full | uv run --no-sync python finstack-quant/econ/tests/golden/host_check.py
```

For the replay and measurement slices, use the same machine, build profile and fixed workloads before and after. Run the numerical reference scripts for changed estimators in their documented environments. Keep measured changes distinct from intended reductions.

```sh
uv run --no-sync python finstack-quant/econ/tests/golden/investment.py --check
uv run --no-sync python finstack-quant/econ/tests/golden/investment.py --full
uv run --no-sync python finstack-quant/econ/tests/golden/investment.py --full --check
cargo run -p finstack-quant-econ --example investment -- --export > target/investment-replay.json
cargo run -p finstack-quant-econ --example investment -- --full --export > target/investment-full-replay.json
for trace in target/investment-replay.json target/investment-full-replay.json
do
  uv run --no-sync python finstack-quant-py/examples/scripts/investment.py "$trace"
  node finstack-quant-wasm/examples/investment.mjs "$trace"
done
mise run rust-bench-crate -- finstack-quant-econ econ --filter research/
node finstack-quant-wasm/benchmarks/econ.mjs bvar
node finstack-quant-wasm/benchmarks/econ.mjs dynamic_factor
node finstack-quant-wasm/benchmarks/econ.mjs quarterly_replay
mise run all
```

### Evidence required before business use

Engineering completion requires reproducible synthetic cases, independent numerical checks, calibrated inference on held-out simulations and the host gates above. Before analyst use, freeze the model, horizons, comparison cohorts and acceptance criteria, then replay real held-out filing vintages, loan exits, ratings, security returns and cross-asset benchmarks. Keep unseen issuers and future dates separate from tuning. Report forecast errors, credit calibration and discrimination by horizon including censoring, interval coverage and availability, and selection and rotation performance with realistic entry delays and terminal proceeds. Record limitations and the permitted uses for each stage. A passing synthetic replay establishes no claim of investment performance.
