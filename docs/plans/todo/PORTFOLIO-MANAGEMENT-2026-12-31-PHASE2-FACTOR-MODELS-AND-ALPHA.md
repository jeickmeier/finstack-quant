# Phase 2 · Factor risk model estimation, alpha engineering and PM risk controls

31 December 2026 · **Proposed** · [Master roadmap](PORTFOLIO-MANAGEMENT-2026-12-31.md)
· [Phase 1: Convex optimization](PORTFOLIO-MANAGEMENT-2026-12-31-PHASE1-CONVEX-OPTIMIZATION.md)
· [Phase 3: Dynamic simulation and attribution](PORTFOLIO-MANAGEMENT-2026-12-31-PHASE3-DYNAMIC-SIMULATION-AND-ATTRIBUTION.md)
· [Phase 4: TPA and endowment](PORTFOLIO-MANAGEMENT-2026-12-31-PHASE4-TPA-AND-ENDOWMENT.md)

## Objective

Extend `factor`, `features`, `econ`, and `portfolio` to close the input and
heuristic risk-control gaps across Paleologo (Ch. 4–6, 9–10), Isichenko
(Ch. 2–4), and Grinold–Kahn (Ch. 3, 10–13):

- cross-sectional (Barra-style) fundamental factor risk model calibration,
- statistical PCA factor risk models and crowding/deleveraging diagnostics,
- score-to-alpha conversion, orthogonal factor neutralization, IC-decay curves
  and turnover-adjusted effective breadth,
- multivariate cross-sectional signal combination (PLS, CCA, shrinkage MV), and
- Paleologo non-MVO sizing heuristics, stop-loss ladder evaluation and
  sustainable leverage sizing.

## Proposed public surface

| Capability | Rust | Python | WASM |
| --- | --- | --- | --- |
| Cross-sectional factor model | `factor::estimate_cross_sectional_model` | `models.factor.estimate_cross_sectional_model` | `models.factor.estimateCrossSectionalModel` |
| Statistical PCA factor model | `factor::estimate_statistical_model` | `models.factor.estimate_statistical_model` | `models.factor.estimateStatisticalModel` |
| Crowding diagnostics | `factor::crowding_diagnostics` | `models.factor.crowding_diagnostics` | `models.factor.crowdingDiagnostics` |
| Score-to-alpha conversion | `features::scores_to_alphas` | `features.scores_to_alphas` | `features.scoresToAlphas` |
| Signal decay & breadth | `econ::signal_decay_study` | `econ.signal_decay_study` | `econ.signalDecayStudy` |
| PLS regression | `econ::pls_regression` | `econ.pls_regression` | `econ.plsRegression` |
| Canonical correlation | `econ::cca` | `econ.cca` | `econ.cca` |
| Alpha signal combining | `econ::combine_alpha_signals` | `econ.combine_alpha_signals` | `econ.combineAlphaSignals` |
| Proportional idio sizing | `portfolio::proportional_sizing` | `portfolio.proportional_sizing` | `portfolio.proportionalSizing` |
| Stop-loss policy analysis | `portfolio::stop_loss_policy_analysis` | `portfolio.stop_loss_policy_analysis` | `portfolio.stopLossPolicyAnalysis` |
| Sustainable leverage solver | `portfolio::sustainable_leverage` | `portfolio.sustainable_leverage` | `portfolio.sustainableLeverage` |

All new inbound wire structs carry `#[serde(deny_unknown_fields)]` and
`schemars::JsonSchema`.

## PM2.1 · Cross-sectional (Barra-style) factor risk model calibrator (`factor`)

### Specification

New module under `finstack-quant/factor/src/cross_sectional/`, complementing
the existing hierarchical credit calibrator in
[`credit/calibration/calibrator.rs`](../../../finstack-quant/factor/src/credit/calibration/calibrator.rs):

1. **Per-date WLS cross-sectional regression:**
   For each date $t = 1, \dots, T$, fit:
   $$r_t = B_{t-1} f_t + \epsilon_t$$
   where $r_t$ is the return from $t-1$ to $t$ and $B_{t-1}$ holds the
   exposures known at $t-1$. Exposures dated $t$ already contain the return
   they are meant to explain. Take the weights below from $t-1$ as well, and
   reject a panel whose exposures are dated after the return period starts.
   Fit with caller-supplied positive regression weights $w_t$ (typically
   $\sqrt{\text{market cap}}$, winsorized/capped if configured). Enforce exact
   weighted sum-to-zero identifiability constraints across each declared
   industry/country dummy block ($\sum_{j \in G} W_{G,j} f_{j,t} = 0$) when an
   intercept/market factor is present, reusing Core's SVD/constrained LS
   primitives.
2. **Factor covariance $F$:**
   - Exponentially weighted moving average (EWMA) covariance over the estimated
     factor-return panel $\{f_t\}$ with caller-supplied `vol_half_life` and
     `corr_half_life` (or single `half_life`).
   - Optional Newey–West autocorrelation adjustment with explicit lag count
     $L_{\text{NW}} \ge 0$ for illiquid/asynchronous markets.
   - Optional Menchero–Orr–Wang Monte Carlo / analytic eigenfactor risk
     adjustment (seeded deterministic simulation) to correct small-sample bias
     in minimum-variance directions.
   - Validate covariance with the shared Core policy used by `PM1.1`.
     Review any projection separately. If approved, isolate zero-variance
     factors, scale the positive-variance block to correlation, apply
     [`nearest_correlation`](../../../finstack-quant/core/src/math/linalg/nearest_correlation.rs)
     and restore original volatilities. Report the adjustment and verify
     variances, PSD and rank against fixed external examples.
3. **Specific variance $D$:**
   EWMA variance of specific residuals $\epsilon_{i,t}$ with optional Bayesian
   shrinkage toward cap-decile/sector cross-sectional mean variance and
   cross-sectional volatility regime scaling.
4. **Output artifact:**
   Emits validated `FactorCovarianceMatrix` (annualized), latest loadings $B_T$,
   specific variances $D_T$, factor return history $\{f_t\}$, per-date
   $R^2$/adjusted-$R^2$ diagnostics, and `to_table()` exports — consumable
   directly by `PM1.1` (`optimize_quadratic`) and
   [`factor::risk::decompose_factors`](../../../finstack-quant/factor/src/risk/mod.rs).

### Worked reference pin

- **3-asset market + 2-industry WLS pin (equal weights):**
  $r = [0.04, 0.02, -0.03]$, assets `{0, 1}` in `I1`, asset `{2}` in `I2`,
  constraint $2 f_{I1} + f_{I2} = 0$:
  - $f_M = 0.010000$, $f_{I1} = +0.020000$, $f_{I2} = -0.040000$
  - $\epsilon = [+0.010000, -0.010000, 0.000000]$.

## PM2.2 · Statistical PCA factor risk model & crowding diagnostics (`factor`)

Require `PM2.1` and `PC-G5.1` first. Share the Core decomposition and
conditioning policy. Qualify repeated eigenvalues by subspace and risk
outputs using independent references, since individual axes can rotate.

### Specification

1. **`estimate_statistical_model` (`factor`):**
   - Decompose an aligned $N \times T$ return panel (optionally demeaned and
     standardized) into $(B, F, D)$ via asymptotic PCA (Connor–Korajczyk) using
     Core's SVD and [`stats/pca.rs`](../../../finstack-quant/core/src/math/stats/pca.rs).
   - Factor-count selection supports `Fixed(k)`, `VarianceThreshold(pct)`,
     `BaiNgIc2`, and `MarcenkoPastur` (reusing `G5.1` denoising when enabled).
   - Residual specific variance $D$ supports sample, Ledoit–Wolf/cross-sectional
     shrinkage and EWMA weighting. Outputs a validated `FactorCovarianceMatrix`
     plus scree/explained-variance diagnostics.
2. **`crowding_diagnostics` (`factor`):**
   - Accepts a cross-sectional panel of specific residuals, short interest
     (% of float / days to cover), and optional portfolio/peer holdings.
   - Reports pairwise residual correlation crowding index, days-to-cover
     concentration score, overlap similarity, and a synchronized deleveraging
     shock vector directly compatible with
     [`factor::risk::build_stress_attribution`](../../../finstack-quant/factor/src/risk/stress.rs)
     (Paleologo Ch. 5).

### Worked reference pin

- **Rank-1 exact synthetic panel:**
  $R = f b^\top$ with $b = [1.0, 2.0, 3.0]$ and $\text{Var}(f) = 1.0$:
  - Leading eigenvalue $\lambda_1 = 1^2 + 2^2 + 3^2 = 14.000000$
  - Explained variance share $= 1.000000$
  - Specific variances $D = [0.0, 0.0, 0.0]$.

## PM2.3 · Score-to-alpha conversion, neutralization & IC decay (`features`, `econ`)

### Specification

1. **`features::scores_to_alphas`:**
   Extends [`features/src/multi.rs`](../../../finstack-quant/features/src/multi.rs):
   - Grinold–Kahn conversion: $\alpha_i = \sigma_i \cdot IC_i \cdot z_i$ (scalar
     or per-asset $IC$ vector, cross-sectionally standardized scores $z$).
   - Optional covariance refinement when $\Sigma$ is supplied (transforming
     univariate score alphas into covariance-consistent expected returns).
   - Optional weighted projection orthogonal to risk-factor exposures $B$
     (preserving zero exposure to unwanted systematic factors).
2. **`econ::signal_decay_study`:**
   Extends [`econ/src/signal_evaluation.rs`](../../../finstack-quant/econ/src/signal_evaluation.rs):
   - Computes horizon IC decay curve $IC(h)$ across $h = 1, \dots, H$ (Pearson
     and Spearman rank IC with Newey–West / overlapping-horizon standard errors).
   - Estimates signal lag-1 autocorrelation $\rho_1$, implied exponential
     half-life $-\ln(2) / \ln(\rho_1)$ (when $0 < \rho_1 < 1$), and
     turnover-adjusted effective breadth:
     $$BR_{\text{adj}} = BR \cdot \frac{1 - \rho_1}{1 + \rho_1}.$$

### Worked reference pins

- **Score-to-alpha:**
  $IC = 0.05$, $\sigma = [0.20, 0.30]$, $z = [+1.0, -1.0]$
  $\Rightarrow \alpha = [+0.010000, -0.015000]$.
- **AR(1) breadth scaling:**
  At $\rho_1 = 0.50$, $\frac{1 - \rho_1}{1 + \rho_1} = 0.333333$.

## PM2.4 · Multivariate cross-sectional forecast combining (`econ`)

### Specification

Alongside [`econ/src/series/pca.rs`](../../../finstack-quant/econ/src/series/pca.rs)
and [`econ/src/forecast/combination.rs`](../../../finstack-quant/econ/src/forecast/combination.rs):

1. **`pls_regression`:** Partial Least Squares (SIMPLS / NIPALS) extracting
   $k$ latent components maximizing cross-covariance between feature matrix $X$
   and target matrix/vector $Y$, returning scores, loadings, regression
   coefficients, and $R^2_X / R^2_Y$ (Isichenko Ch. 3).
2. **`cca`:** Regularized Canonical Correlation Analysis between two aligned
   feature blocks $(X, Y)$ with ridge penalties $(\lambda_x, \lambda_y) \ge 0$,
   returning canonical correlations and weight vectors.
3. **`combine_alpha_signals`:** Mean-variance optimal combination of $M$
   correlated alpha signals:
   $$w^* \propto (\Sigma_{\text{sig}} + \gamma I)^{-1} \mu_{\text{IC}},$$
   supporting Ledoit–Wolf covariance shrinkage, optional non-negativity,
   unit-sum normalization, and turnover-penalized blending (Isichenko Ch. 3).

## PM2.5 · Paleologo sizing heuristics, stop-loss analytics & sustainable leverage (`portfolio`)

### Specification

1. **`proportional_sizing` (`Paleologo Ch. 6`):**
   - Non-MVO heuristic sizing rules for fundamental PMs:
     - `IdiosyncraticVariance`: $h_i \propto \alpha_i / \sigma_{\text{idio},i}^2$
       (equivalently $\text{Sharpe}_i / \sigma_{\text{idio},i}$).
     - `IdiosyncraticVol`: $h_i \propto \text{conviction}_i / \sigma_{\text{idio},i}$.
   - Rescales to caller-specified gross leverage, cash budget, or ex-ante
     idiosyncratic volatility target (with optional dynamic vol-targeting time
     series mode).
2. **`stop_loss_policy_analysis` (`Paleologo Ch. 9`):**
   - Evaluates position-level and book-level stop-loss / de-risking drawdown
     ladders (e.g., trim 50% at $-5\%$, flatten at $-10\%$, optional re-entry
     rule) over supplied return paths or seeded block-bootstrap simulations.
   - Reports realized Sharpe delta, max-drawdown quantiles, whipsaw drag, and
     time-under-water relative to the unstopped baseline. Complements
     `drawdown_base_rates` in [`MAUBOUSSIN-2026-12-30-PHASE3-ECON.md`](MAUBOUSSIN-2026-12-30-PHASE3-ECON.md)
     (`M3.6`).
3. **`sustainable_leverage` (`Paleologo Ch. 10`):**
   - Solves for the maximum sustainable gross leverage $L^*$ balancing a target
     annual return floor against a maximum drawdown ceiling $D_{\max}$ at
     allowable breach probability $p_{\max}$.
   - $D_{\max}$ limits the fall from the running peak over a stated horizon
     $T$. Use the maximum-drawdown distribution of Brownian motion with
     drift over $T$ (Magdon-Ismail et al., 2004) or seeded empirical
     block-bootstrap quantiles. Require $T$ as an input, because the
     probability of any drawdown tends to one as the horizon grows.
   - Report separately the probability of ever falling $D$ below the
     starting value. For Brownian motion with positive drift it is
     $$P\!\left(\inf_t X_t \le -D\right) = \exp\!\left(-\frac{2 \cdot SR \cdot D}{\sigma}\right).$$
     This has no horizon and does not measure a fall from a later peak, so
     it must not be used as the drawdown limit.

### Worked reference pins

- **Idiosyncratic variance sizing (gross-1 normalized):**
  $\alpha = [0.02, 0.02]$, $\sigma_{\text{idio}} = [0.10, 0.20]$:
  raw ratios $[2.0, 0.5]$ $\Rightarrow$ weights $[0.800000, 0.200000]$.
- **Probability of ever losing $D$ from the start:**
  $SR = 1.0$, $D = 0.10$, $\sigma = 0.05$
  $\Rightarrow P(\inf_t X_t \le -0.10) = e^{-4} = 0.0183156389$.
- **Maximum drawdown over a horizon:** freeze an independent value for the
  same inputs at a stated $T$ before implementation. Prepare it outside the
  test run from the published distribution and a separate simulation.

## Binding, schema and verification checklist

- Register all new wire structs in the owning crate schema generators
  (`factor`, `features`, `econ`, `portfolio`); run
  `mise run gen-write && mise run gen-check`.
- Update [`parity_contract.toml`](../../../finstack-quant-py/parity_contract.toml),
  PyO3 wrappers / `.pyi` stubs and WASM exports / JS facades in the same slice.
- Scoped verification:
  - `mise run rust-lint-crate -- finstack-quant-factor`
  - `mise run rust-lint-crate -- finstack-quant-features`
  - `mise run rust-lint-crate -- finstack-quant-econ`
  - `mise run rust-lint-crate -- finstack-quant-portfolio`
  - Matching `mise run rust-test-crate` calls plus
    `mise run python-build && mise run python-lint && mise run wasm-test && mise run wasm-lint`
