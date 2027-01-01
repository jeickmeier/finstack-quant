# Phase 3 · Base rates, Bayesian updating, calibration, heavy tails and CBCV

30 December 2026 · **Proposed** · [Roadmap and shared contracts](MAUBOUSSIN-2026-12-30.md)
· [Phase 1: Valuation and expectations](MAUBOUSSIN-2026-12-30-PHASE1-VALUATION.md)
· [Phase 2: Accounting and capital allocation](MAUBOUSSIN-2026-12-30-PHASE2-ACCOUNTING.md)

## Objective

Extend `econ` (plus one cross-crate template in `statements-analytics` and one
panel aggregator in `analytics`) to support Mauboussin's empirical and
decision-science frameworks: survival-aware cross-sectional base rates,
quantile transition matrices with Galton fade, conjugate Bayesian updating and
skill-vs-luck variance decomposition, Murphy Brier / BIN / crowd-diversity
diagnostics, power-law tail fitting, market-share instability, customer cohort
retention (sBG / BG-NBD) and panel drawdown recovery base rates.

## Proposed public surface

| Capability | Rust | Python | WASM |
| --- | --- | --- | --- |
| Cross-sectional base rates | `econ::base_rates` | `econ.base_rates` | `econ.baseRates` |
| Quantile transitions & fade | `econ::quantile_transitions` | `econ.quantile_transitions` | `econ.quantileTransitions` |
| Conjugate Bayesian update | `econ::bayesian_update` | `econ.bayesian_update` | `econ.bayesianUpdate` |
| James–Stein shrinkage | `econ::james_stein` | `econ.james_stein` | `econ.jamesStein` |
| Skill vs. luck / ICC | `econ::skill_luck` | `econ.skill_luck` | `econ.skillLuck` |
| Murphy Brier decomposition | `econ::brier_decomposition` | `econ.brier_decomposition` | `econ.brierDecomposition` |
| BIN decomposition | `econ::bin_decomposition` | `econ.bin_decomposition` | `econ.binDecomposition` |
| Crowd diversity theorem | `econ::diversity_prediction` | `econ.diversity_prediction` | `econ.diversityPrediction` |
| Power-law / Pareto tail fit | `econ::power_law` | `econ.power_law` | `econ.powerLaw` |
| Concentration & share instability | `econ::market_concentration` | `econ.market_concentration` | `econ.marketConcentration` |
| sBG cohort retention | `econ::sbg_retention` | `econ.sbg_retention` | `econ.sbgRetention` |
| BG/NBD repeat purchasing | `econ::bg_nbd` | `econ.bg_nbd` | `econ.bgNbd` |
| CBCV statement template | `templates::cbcv::add_cbcv_model` | `statements_analytics.add_cbcv_model` | `statements_analytics.addCbcvModel` |
| Panel drawdown base rates | `analytics::drawdown_base_rates` | `analytics.drawdown_base_rates` | `analytics.drawdownBaseRates` |

All names above are proposals. Every inbound spec uses
`#[serde(deny_unknown_fields)]` and registers its JSON Schema.

### Reference for each slice

Each new `econ` method needs an R or Python comparison and its own record
under the [econ validation rules](ECON-2026-12-31-VALIDATION.md#rules) before
release. A hand-derived pin below does not replace it. The packages are
candidates. Confirm the version, options and estimand before coding.

| Slice | Compare in R | Compare in Python |
| --- | --- | --- |
| M3.1 · Base rates | `survival` for survival rates, `stats::quantile` type 7 | `numpy` quantiles |
| M3.1 · Transitions and fade | `fixest` or `sandwich` for two-way clustered errors | `giddy` for the matrix and Shorrocks index |
| M3.2 · Updating and shrinkage | `lme4` and `performance` for variance shares | `scipy.stats` for conjugate posteriors. No package named yet for James–Stein. |
| M3.3 · Calibration | `verification` for the Brier parts, `BINtools` for BIN | None confirmed. Diversity needs a published example. |
| M3.4 · Tails and concentration | `poweRlaw`, `DescTools` or `ineq` | `powerlaw` |
| M3.5 · Retention | `foretell` for sBG, `CLVTools` for BG/NBD | `pymc-marketing`, `lifetimes` |

If neither language has a package, use a published table or worked example and
say so in the record.

## M3.1 · Cross-sectional base rates and quantile transitions

### `econ::base_rates(&BaseRatesSpec)`

- Inputs: panel rows `(entity, period, bucket, value, status)` where `status`
  is `Active` or `Exited { terminal_value: Option<f64>, cause: Option<String> }`;
  explicit `horizons: Vec<u32>` (in panel periods); `transform` (`Cagr`,
  `LevelChange`, `Level`); `quantiles` (default `[0.10, 0.25, 0.50, 0.75,
  0.90]`); optional `as_of` cutoff enforcing frozen membership under the
  [dated replay convention](../../decisions/financial/econ/23-forecast-replay.md).
- Outputs per `(bucket, horizon)`: starting count, survivor count, exit count
  and survival rate; **survivor-only** statistics (`mean`, `std`, `skewness`,
  R-7 quantiles via Core); and **survival-adjusted** statistics incorporating
  supplied terminal values (or reporting censoring bounds separately when
  terminal values are absent so survivorship bias is never hidden).
- Export `to_table()` (`TableEnvelope`).

### `econ::quantile_transitions(&QuantileTransitionsSpec)`

- Inputs: panel `(entity, period, value, exited: bool)`, quantile count `K`
  (e.g., `5` for ROIC quintiles), horizon `h`, `include_exit_state: bool`, and
  optional clustering flags for the Galton fade regression.
- Outputs:
  - `K x K` (or `K x (K + 1)` with an absorbing exit column) empirical count
    and row-normalized transition probability matrix (rows sum to 1 under
    compensated summation).
  - Diagonal persistence rates, Shorrocks mobility index
    `M = (K - trace(P)) / (K - 1)` and stationary distribution (when
    irreducible and `include_exit_state == false`).
  - Cross-sectional Galton fade fit reusing `econ::linear` with two-way
    entity/period CR1 clustered standard errors:

    $$
    y_{i,t+h} - \bar{y}_{t+h} =
    \beta_h (y_{i,t} - \bar{y}_t) + \varepsilon_{i,t}.
    $$

### Worked reference pin

For a 2-bucket symmetric transition matrix `[[0.75, 0.25], [0.25, 0.75]]`:
`trace(P) = 1.5`, Shorrocks mobility `M = (2 - 1.5) / 1 = 0.50`, and
stationary distribution `[0.50, 0.50]`.

## M3.2 · Bayesian updating and skill-vs-luck decomposition

### `econ::bayesian_update(&BayesianUpdateSpec)`

Closed-form conjugate updates selected by tagged enum `BayesianFamily`:

1. `NormalNormal { prior_mean, prior_std, obs_mean, obs_std, n_obs }`:
   precision `tau_0 = 1 / prior_std^2`, `tau_obs = n_obs / obs_std^2`,
   `tau_1 = tau_0 + tau_obs`, posterior mean
   `mu_1 = (tau_0 * mu_0 + tau_obs * x_bar) / tau_1`, posterior std
   `1 / sqrt(tau_1)` and inside-view weight `w = tau_obs / tau_1`.
2. `BetaBinomial { prior_alpha, prior_beta, successes, trials }`: posterior
   `Beta(alpha + k, beta + n - k)`, mean, variance and credible interval via
   Core beta special functions.
3. `BinaryOdds { prior_prob, likelihood_ratio }` (or `sensitivity`,
   `false_positive_rate`): update in log-odds space to avoid boundary
   cancellation.

Include `econ::james_stein(&JamesSteinSpec)` for positive-part shrinkage of
`m >= 4` group means toward the grand mean (or caller-supplied reference
class mean):

$$
\hat{\theta}_i = \bar{y} +
\max\!\left(0,\; 1 - \frac{(m-3)\sigma^2}{\sum_j (y_j - \bar{y})^2}\right)
(y_i - \bar{y}).
$$

### `econ::skill_luck(&SkillLuckSpec)`

Composes over
[`mixed_effects`](../../../finstack-quant/econ/src/hierarchical.rs), exposing:

- `skill_variance` (`issuer_variance`), `luck_variance` (`residual_variance`)
  and intraclass correlation (skill share)
  `rho = skill_var / (skill_var + luck_var)`.
- Per-entity Spearman–Brown reliability / shrinkage weight
  `r_n = (n * rho) / (1 + (n - 1) * rho)` and shrunken true-skill estimates.
- Minimum observations `n*` to reach target reliability `r*`:
  `n* = ceil(r* * (1 - rho) / (rho * (1 - r*)))` (absent when `rho == 0`).

### Worked reference pins

- `NormalNormal`: `mu_0 = 0.08`, `sigma_0 = 0.04`, `x = 0.16`,
  `sigma_obs = 0.04`, `n = 1` gives `mu_1 = 0.12`,
  `sigma_1 = 0.028284271247`, inside-view weight `0.50`.
- `skill_luck`: `skill_var = 1.0`, `luck_var = 3.0` gives `rho = 0.25`; for
  target reliability `r* = 0.75`, `n* = 9` periods.

## M3.3 · Forecast calibration, BIN and crowd diversity

### `econ::brier_decomposition(&BrierDecompositionSpec)`

Preserve the raw score on the mature sample from
[evaluate_events](../../../finstack-quant/econ/src/evaluation/events.rs#L402).
Use the three Murphy components below when grouping by distinct issued
probabilities. For arbitrary bins let `f_k` denote the bin mean forecast.

$$
\text{Brier} =
\underbrace{\frac{1}{N}\sum_k n_k(f_k - \bar{o}_k)^2}_{\text{Reliability}} -
\underbrace{\frac{1}{N}\sum_k n_k(\bar{o}_k - \bar{o})^2}_{\text{Resolution}} +
\underbrace{\bar{o}(1-\bar{o})}_{\text{Uncertainty}}.
$$

For mixed probabilities the expression above scores the bin means.
Return that grouped score separately. Recover raw Brier by adding the
count-weighted within-bin population variance of forecasts and subtracting
twice the count-weighted within-bin population covariance of forecasts
and outcomes. Use `n_k/N` weights and omit empty bins. Report both terms
separately from the numerical residual. See
[Stephenson et al. (2008)](https://journals.ametsoc.org/doi/10.1175/2007WAF2006116.1).

Report ECE, raw-score skill `1 - raw_brier / uncertainty` (unavailable
at zero uncertainty), the bin edges, boundary convention and diagram rows.

### `econ::bin_decomposition(&BinDecompositionSpec)`

Implements Satopää et al. (2021) / Mauboussin (*BIN There, Done That*, 2020)
Bias–Information–Noise decomposition comparing two forecasting processes (or
baseline vs. updated forecasts) on matched binary or continuous outcomes.
Report total variance difference alongside the three additive components
(`delta_bias`, `delta_information`, `delta_noise`) and residual.

### `econ::diversity_prediction(&DiversityPredictionSpec)`

Implements Scott Page's Diversity Prediction Theorem (Mauboussin and Callahan,
*The Wisdom of Crowds in Markets*, 2026) over a panel of `M` forecasters and
`T` targets, supporting optional weights compatible with
[`combine_forecasts`](../../../finstack-quant/econ/src/forecast/combination.rs):

$$
\underbrace{(\bar{f}_t - y_t)^2}_{\text{Collective error}} =
\underbrace{\frac{1}{M}\sum_{i=1}^M (f_{i,t} - y_t)^2}_{\text{Avg individual error}} -
\underbrace{\frac{1}{M}\sum_{i=1}^M (f_{i,t} - \bar{f}_t)^2}_{\text{Prediction diversity}}.
$$

With unequal weights use the same normalized nonnegative weights for the
mean and both second moments. Reject zero total weight and misaligned IDs.

### Worked reference pins

- Murphy Brier: `p = [0.2, 0.2, 0.8, 0.8]`, `y = [0, 1, 1, 1]` gives
  `brier = 0.19`, `reliability = 0.065`, `resolution = 0.0625`,
  `uncertainty = 0.1875`, residual `0.0`.
- Mixed bin with `p = [0.2, 0.8]` and `y = [0, 1]` gives raw Brier
  `0.04`, grouped Brier `0.25`, variance `0.09` and covariance `0.15`.
  Check the returned reconciliation against zero and verify that changing
  diagnostic bins preserves the raw score.
- Diversity Prediction: `y = 10`, `f = [8, 11, 14]` gives `mean = 11`,
  `collective_mse = 1.0`, `avg_individual_mse = 7.0`, `diversity = 6.0`,
  residual `0.0`.

## M3.4 · Power-law tails and market-structure concentration

### `econ::power_law(&PowerLawSpec)`

Extends marginal tail diagnostics alongside
[`fit/distribution.rs`](../../../finstack-quant/econ/src/fit/distribution.rs)
(which covers `Normal` and `StudentT`) with continuous Pareto MLE (Clauset,
Shalizi and Newman, 2009):

$$
\hat{\alpha} = 1 + n \left[\sum_{i=1}^n \ln\left(\frac{x_i}{x_{\min}}\right)\right]^{-1},
\qquad
\text{SE}(\hat{\alpha}) = \frac{\hat{\alpha} - 1}{\sqrt{n}}.
$$

- Accept either fixed `x_min > 0` or automatic KS-minimizing `x_min` over
  candidate order statistics subject to an explicit `min_tail_obs` floor.
- Report Hill tail-index path over requested `k`, seeded parametric-bootstrap
  KS goodness-of-fit p-value (using Core `Pcg64Rng`) and Vuong
  log-likelihood-ratio tests comparing power law against truncated lognormal
  and exponential tails on the identical `x >= x_min` subset.

#### Worked reference pin

`x = [1.0, 2.0, 4.0, 8.0]`, fixed `x_min = 1.0`:
`sum(ln(x_i / x_min)) = 6 * ln(2)`, giving `alpha_hat = 1.9617966939`.

### `econ::market_concentration(&MarketConcentrationSpec)`

Single-period or multi-period firm share / revenue panels:

- HHI in both decimal (`[0, 1]`) and standard `[0, 10000]` scales, effective
  competitors `1 / HHI`, top-`k` share `CR_k`, Shannon entropy and Gini
  coefficient.
- Mauboussin's **market-share instability index** across horizon `h`,
  evaluated over the union of firms present in either period (capturing
  entrants and exits):

  $$
  I_{t-h,t} = \frac{1}{2} \sum_i |s_{i,t} - s_{i,t-h}|.
  $$

## M3.5 · Cohort retention (sBG / BG-NBD) and CBCV template

### `econ::sbg_retention(&SbgRetentionSpec)`

Shifted Beta-Geometric (sBG) MLE (Fader and Hardie, 2007; Mauboussin and
Callahan, *The Economics of Customer Businesses*, 2021) for discrete
contractual cohorts `S(0) = 1, S(1), ..., S(T)`:

$$
r(t) = \frac{\beta + t - 1}{\alpha + \beta + t - 1},
\qquad
S(t) = S(t - 1) \cdot r(t).
$$

Fit `(alpha, beta) > 0` in `(ln alpha, ln beta)` space with deterministic
multi-start optimization. Return fitted parameters, log-likelihood, AIC/BIC,
projected `survival_curve` `S(0..=H)`, `retention_rates` `r(1..=H)` and
Discounted Expected Residual Lifetime (DERL) at a supplied periodic discount
rate `d`.

#### Worked reference pin

For `alpha = 1.0`, `beta = 3.0`:

- `S(0..=5) = [1.0, 0.75, 0.6, 0.5, 0.42857143, 0.375]`
- `r(1..=5) = [0.75, 0.8, 0.83333333, 0.85714286, 0.875]`

### `econ::bg_nbd(&BgNbdSpec)` (optional second increment)

Non-contractual repeat-purchase MLE `(r, alpha, a, b)` returning expected
period purchases and `P(alive | x, t_x, T)` per customer segment. Deliver
only after `sbg_retention` is qualified.

### `statements-analytics::templates::cbcv::add_cbcv_model`

Composes directly over
[`add_vintage_buildup`](../../../finstack-quant/statements-analytics/src/templates/vintage.rs):
takes `new_customers_node`, `retention_curve` (directly consuming
`sbg_retention` output), `arpu_node`, `gross_margin_node`, `cac_node` and
`discount_rate`. Generates `active_customers`, `customer_revenue`,
`customer_gross_profit`, `acquisition_spend`, `unit_clv`, `ltv_to_cac` and
`cac_payback_periods`.

## M3.6 · Panel drawdown and recovery base rates (`analytics`)

Lives in `finstack-quant-analytics` alongside
[`drawdown.rs`](../../../finstack-quant/analytics/src/drawdown.rs) so `econ`
does not duplicate `DrawdownEpisode` extraction.

- Input: panel of dated asset return series (with optional delisting /
  terminal outcome) and ordered depth thresholds (e.g., `[-0.20, -0.40, -0.60,
  -0.80]`), plus recovery horizons in calendar days/years.
- Output per depth bucket: episode count, median/mean peak-to-trough depth,
  median time to trough, recovery rate within each horizon and overall, median
  time-to-par among recoveries, annualized post-trough CAGR to par and
  permanent-impairment/delisting rate. Export `to_table()`.

## File-level implementation plan

| Layer | Files |
| --- | --- |
| `econ` | New `base_rates.rs`, `bayesian_update.rs`, `calibration_diag.rs`, `power_law.rs`, `concentration.rs`, `retention.rs` (plus `src/lib.rs`, `src/schema/mod.rs` and domain schema modules) |
| `analytics` | `src/drawdown.rs` (or new `src/drawdown_base_rates.rs`), `src/lib.rs`, `src/schema.rs` |
| `statements-analytics` | New `src/templates/cbcv.rs`, `src/templates/mod.rs`, `src/schema/templates.rs` |
| Python bindings | `finstack-quant-py/src/bindings/econ/`, `finstack-quant-py/src/bindings/analytics/`, `finstack-quant-py/src/bindings/statements_analytics/templates.rs`, matching `.pyi` stub fragments |
| WASM bindings | `finstack-quant-wasm/src/api/econ/`, `finstack-quant-wasm/src/api/analytics/`, `finstack-quant-wasm/src/api/statements_analytics/templates.rs`, JS facades |
| Parity & docs | `finstack-quant-py/parity_contract.toml`, `docs/REFERENCES.md` |

## Exit criteria

- Every worked reference pin above matches in Rust, Python and WASM within
  declared tolerances.
- Each `econ` method has a passing R or Python comparison, or a published
  example where no package exists, and a validation record.
- Transition matrix rows sum to 1 under compensated summation, Murphy Brier
  and Page diversity residuals are zero to machine tolerance, and seeded
  `power_law` KS bootstraps are reproducible across native and WASM.
- `sbg_retention` projected `survival_curve` feeds directly into
  `add_cbcv_model` with no manual reshaping.
- `mise run rust-lint-crate` and `mise run rust-test-crate` pass for
  `finstack-quant-econ`, `finstack-quant-analytics` and
  `finstack-quant-statements-analytics`, plus `mise run gen-write && mise run
  gen-check`, `mise run python-build`, focused pytest, `mise run python-lint`,
  `mise run wasm-test` and `mise run slice-gate`.
