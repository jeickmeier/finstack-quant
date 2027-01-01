# Group 5 · Systematic research, active portfolio construction and tail risk

30 December 2026 · **Proposed** · [Roadmap and shared contracts](PRACTITIONER-CREDIT-2026-12-30.md)
· [Group 1: Valuation and forensic](PRACTITIONER-CREDIT-2026-12-30-GROUP1-VALUATION-FORENSIC.md)
· [Group 2: Scorecards](PRACTITIONER-CREDIT-2026-12-30-GROUP2-SCORECARDS.md)
· [Group 3: Notching and distressed](PRACTITIONER-CREDIT-2026-12-30-GROUP3-CREDIT-NOTCHING-DISTRESSED.md)
· [Group 4: Structured and CMBS](PRACTITIONER-CREDIT-2026-12-30-GROUP4-STRUCTURED-CMBS.md)
· [Group 6: Leveraged credit and distressed](PRACTITIONER-CREDIT-2026-12-30-GROUP6-LEVERAGED-CREDIT-DISTRESSED.md)

## Objective

Extend `core`, `econ`, `features`, `portfolio`, `analytics` and
`valuations/equity` with quantitative research and portfolio-construction
methods from López de Prado (denoising, HRP/HERC, CPCV/PBO, triple-barrier and
meta-labeling), Grinold–Kahn (Fundamental Law diagnostics, Active Share),
Black–Litterman / Meucci (posterior views and Entropy Pooling), Ilmanen / Dalio
(CMA decompositions and macro-quadrant attribution), Thorp (multi-asset
fractional Kelly), Taleb (Peaks-Over-Threshold GPD EVT) and Sinclair (discrete
delta-hedging P&L variance and VRP).

Cross-reference with the [Mauboussin roadmap](MAUBOUSSIN-2026-12-30.md): `M3.4`
adds continuous Pareto `power_law` MLE; `G5.5` pairs it with Peaks-Over-Threshold
GPD tail VaR/ES. Existing launchpads (`ledoit_wolf_shrinkage`, purged `folds`,
`deflated_sharpe`, `reality_check`, `spa_test`, `allocate_weights`, `brinson`,
scalar `kelly_risk_fraction`) are extended directly without duplication.

## Proposed public surface

| Capability | Rust | Python | WASM |
| --- | --- | --- | --- |
| MP denoising / detoning | `linalg::denoise_covariance`, `linalg::detone_covariance` | `core.denoise_covariance`, `detone_covariance` | `core.denoiseCovariance`, `detoneCovariance` |
| HRP / HERC allocation | `AllocationScheme::{HierarchicalRiskParity, HierarchicalEqualRiskContribution}` | `AllocationScheme.*` | `"hierarchical_risk_parity" \| "hierarchical_equal_risk_contribution"` |
| CPCV splits | `econ::cpcv_folds` | `econ.cpcv_folds` | `econ.cpcvFolds` |
| Backtest overfitting | `econ::probability_of_backtest_overfitting` | `econ.probability_of_backtest_overfitting` | `econ.probabilityOfBacktestOverfitting` |
| Triple-barrier & meta-label | `features::triple_barrier_labels`, `features::meta_label` | `features.triple_barrier_labels`, `meta_label` | `features.tripleBarrierLabels`, `metaLabel` |
| Fundamental Law & Active Share | `portfolio::fundamental_law_diagnostics` | `portfolio.fundamental_law_diagnostics` | `portfolio.fundamentalLawDiagnostics` |
| Black–Litterman posterior | `portfolio::optimization::black_litterman` | `portfolio.black_litterman` | `portfolio.blackLitterman` |
| Entropy Pooling | `portfolio::entropy_pooling` | `portfolio.entropy_pooling` | `portfolio.entropyPooling` |
| CMA expected returns | `portfolio::cma_expected_returns` | `portfolio.cma_expected_returns` | `portfolio.cmaExpectedReturns` |
| Macro-quadrant attribution | `portfolio::macro_quadrant_attribution` | `portfolio.macro_quadrant_attribution` | `portfolio.macroQuadrantAttribution` |
| Multi-asset fractional Kelly | `portfolio::fractional_kelly` | `portfolio.fractional_kelly` | `portfolio.fractionalKelly` |
| POT GPD fit & EVT risk | `econ::pot_gpd_fit`, `analytics::evt_tail_risk` | `econ.pot_gpd_fit`, `analytics.evt_tail_risk` | `econ.potGpdFit`, `analytics.evtTailRisk` |
| Delta-hedge P&L sim | `valuations::equity::delta_hedge_pnl_sim` | `valuations.delta_hedge_pnl_sim` | `valuations.deltaHedgePnlSim` |
| Variance Risk Premium | `analytics::variance_risk_premium` | `analytics.variance_risk_premium` | `analytics.varianceRiskPremium` |

All names above are proposals. Every inbound wire struct uses
`#[serde(deny_unknown_fields)]` and `schemars::JsonSchema`.

## G5.1 · Marcenko–Pastur denoising/detoning and HRP/HERC

### Specification

1. **Covariance denoising and detoning (`core/src/math/linalg/`):**
   Alongside
   [`shrinkage.rs`](../../../finstack-quant/core/src/math/linalg/shrinkage.rs):
   - **`denoise_covariance(corr, n_obs, method)`:** Fit the Marcenko–Pastur
     noise band with upper edge

     $$
     \lambda_+ = \sigma^2 \left(1 + \sqrt{\frac{N}{T}}\right)^2,
     $$

     estimating noise variance `sigma^2` by minimizing the KDE / histogram
     distance on the empirical eigenvalue spectrum. Support
     `ConstantResidual` (replace eigenvalues `<= lambda_+` with their mean,
     preserving matrix trace) and `TargetedShrinkage` (`alpha` blend of noise
     eigenspace toward its diagonal). Rescale back to unit diagonal
     correlation and enforce PSD.
   - **`detone_covariance(corr, n_components)`:** Remove the leading
     `n_components` market-mode eigencomponents and rescale back to unit
     diagonal correlation (explicitly documenting rank deficiency for callers
     that follow with clustering rather than inversion).
2. **HRP and HERC (`portfolio/src/allocation/engine.rs`):**
   Add `HierarchicalRiskParity` and `HierarchicalEqualRiskContribution` to
   `AllocationScheme` in
   [`allocation/engine.rs`](../../../finstack-quant/portfolio/src/allocation/engine.rs):
   - Correlation distance `d_{ij} = sqrt(0.5 * (1 - rho_{ij}))` (with
     `clamp(1 - rho_{ij}, 0, 2)` for floating-point safety);
   - Agglomerative clustering (`Single` default or `Ward` linkage) with
     deterministic lexicographic tie-breaking on strategy id;
   - Quasi-diagonalization leaf ordering and recursive bisection using
     cluster inverse-variance weights (HRP) or equal-risk-contribution weights
     (HERC). Reuse existing exact capital-apportionment rounding.

### Worked reference pins

- **MP upper edge:** `sigma^2 = 1.0`, `N = 100`, `T = 400` (`q = 0.25`) →
  `lambda_+ = (1 + 0.5)^2 = 2.250000`.
- **3-asset HRP:** vols `[0.10, 0.10, 0.20]`,
  `corr = [[1, 0.8, 0], [0.8, 1, 0], [0, 0, 1]]`:
  - `d(0, 1) = sqrt(0.1) = 0.316228`, `d(0, 2) = d(1, 2) = sqrt(0.5) = 0.707107`
  - Quasi-diagonal order `[0, 1, 2]`; split `{0, 1}` vs. `{2}`
  - `var({0, 1}) = 0.009000`, `var({2}) = 0.040000`,
    `alpha = 0.04 / 0.049 = 0.8163265306`
  - Weights: `[0.4081632653, 0.4081632653, 0.1836734694]` (sum `= 1.0`).

## G5.2 · CPCV, PBO and triple-barrier / meta-labeling

**Deferred** until a caller asks for it. The
[delivery sequence](PRACTITIONER-CREDIT-2026-12-30.md#delivery-sequence) lists what starts first.

### Specification

1. **`cpcv_folds(spec)` (`econ/src/regularization.rs`):** Extend existing
   purged/embargoed `folds` to partition time into `N` contiguous blocks and
   choose `k` test blocks (`1 <= k < N`):
   - Emit `C(N, k)` purged/embargoed train/test splits;
   - Assemble `phi = (k / N) * C(N, k)` complete non-overlapping backtest
     paths with exact block-to-path index maps.
2. **`probability_of_backtest_overfitting(matrix, spec)` (`econ/src/selection.rs`):**
   Alongside `deflated_sharpe`, `reality_check` and `spa_test`:
   - Combinatorially Symmetric Cross-Validation (CSCV) over `S` even blocks;
   - For each split `c`, select the best in-sample strategy `n*`, compute its
     out-of-sample relative rank `omega_bar_c` in `(0, 1)`, logit
     `lambda_c = ln(omega_bar_c / (1 - omega_bar_c))`;
   - Return `pbo = P(lambda_c <= 0)`, logit distribution, degradation
     regression slope and stochastic dominance summary.
3. **`triple_barrier_labels` and `meta_label` (`features/src/`):**
   - Volatility-scaled upper profit-take (`+pt_mult * vol`), lower stop-loss
     (`-sl_mult * vol`) and vertical time-expiration barriers;
   - Deterministic tie-breaking (`ConservativeStopFirst` default) and strict
     point-in-time touch dates;
   - `meta_label` accepts primary-model side predictions `{-1, +1}`, filters
     returns along predicted direction, and emits binary `{0, 1}` meta-labels
     plus realized return and touch reason.

### Worked reference pin

`CPCV(N = 6, k = 2)`: `C(6, 2) = 15` splits and `phi = (2 / 6) * 15 = 5`
complete out-of-sample backtest paths.

## G5.3 · Fundamental Law, Black–Litterman and Entropy Pooling

### Specification

1. **`fundamental_law_diagnostics(spec)` (`portfolio`):**
   - **Transfer Coefficient (`TC`):** correlation between risk-adjusted
     forecasts and optimal active weights under covariance inner product
     (Grinold & Kahn);
   - **Effective Breadth (`BR_eff`):** `N / (1 + (N - 1) * avg_corr)`;
   - **Implied alphas:** `alpha_implied = risk_aversion * Sigma * w`;
   - **Active Share:** `0.5 * sum_i |w_i - w_{b,i}|` (Cremers & Petajisto),
     requiring aligned strategy ids and unit-sum checks or explicit gross mode.
2. **`black_litterman(spec)` (`portfolio/src/optimization/`):**
   - Equilibrium excess returns `Pi = risk_aversion * Sigma * w_mkt`;
   - Views `(P, Q)` with uncertainty `Omega`: `ExplicitDiagonal`,
     `HeLittermanProportional { tau }` (`Omega = diag(tau * P * Sigma * P^T)`),
     or `IdzorekConfidence { confidences }`;
   - Posterior mean and posterior predictive covariance:

     $$
     \mu_{\text{BL}} = \left[(\tau \Sigma)^{-1} + P^\top \Omega^{-1} P\right]^{-1}
     \left[(\tau \Sigma)^{-1} \Pi + P^\top \Omega^{-1} Q\right],
     $$

     $$
     \Sigma_{\text{BL}} = \Sigma +
     \left[(\tau \Sigma)^{-1} + P^\top \Omega^{-1} P\right]^{-1}.
     $$

3. **`entropy_pooling(spec)` (`portfolio`):**
   Meucci minimum relative entropy over `J` discrete scenarios with prior `q`:

   $$
   p^* = \arg\min_{p \ge 0,\;\mathbf{1}^\top p = 1}
   \sum_{j=1}^{J} p_j \ln\left(\frac{p_j}{q_j}\right)
   \quad \text{s.t.} \quad A p = b,\; G p \le h.
   $$

   Solve via smooth convex dual Newton / BFGS optimization, validating
   primal/dual feasibility residuals. Return posterior probabilities `p*`,
   KL divergence, Effective Number of Scenarios `ENS = exp(-sum(p_j * ln p_j))`
   and Lagrange-multiplier view sensitivities.

### Worked reference pins

- **Active Share:** `w = [0.6, 0.4, 0.0]`, `w_b = [0.5, 0.3, 0.2]` →
  `0.5 * (0.1 + 0.1 + 0.2) = 0.200000`.
- **Black–Litterman 1D:** `Sigma = 0.04`, `lambda = 2.5`, `w_mkt = 1.0`,
  `tau = 0.05`, `P = 1.0`, `Q = 0.14`, `Omega = 0.002` → `Pi = 0.100000`,
  `mu_BL = 0.120000`, `Sigma_BL = 0.041000`.
- **Entropy Pooling 2-state:** prior `q = [0.5, 0.5]`, view `E[X] = 0.7` with
  `X = [0, 1]` → `p* = [0.3, 0.7]`, `KL = 0.0822828785`,
  `ENS = 1.8420227750`.

## G5.4 · CMA expected returns and macro-quadrant regime attribution

### Specification

1. **`cma_expected_returns(spec)` (`portfolio`):** Structured additive (and
   optional geometric compounding) expected-return decomposition table:
   - **Equities:** `dividend_yield + net_buyback_yield + real_growth + inflation + valuation_drift`;
   - **Credit:** `oas - expected_default_loss - downgrade_drag`;
   - **Rates:** `carry + roll_down + expected_yield_change`.
   Return total expected return and per-component attribution rows via
   `to_table()`.
2. **`macro_quadrant_attribution(spec)` (`portfolio`):** Classify dated
   periods into the four growth × inflation surprise quadrants
   (`RisingGrowthFallingInflation`, `RisingGrowthRisingInflation`,
   `FallingGrowthRisingInflation`, `FallingGrowthFallingInflation`) using
   caller-supplied surprise series (or `econ::regimes` /
   `econ::forecast::nowcast` outputs), and report per-quadrant sample count,
   annualized return, volatility, Sharpe and max drawdown per sleeve.

### Worked reference pins

- **Equity CMA (additive):** `0.02 + 0.015 + 0.02 + 0.025 - 0.01 = 0.070000`.
- **Credit CMA:** `0.018 - 0.004 - 0.002 = 0.012000`.
- **Rates CMA:** `0.042 + 0.005 - 0.003 = 0.044000`.

## G5.5 · Multi-asset fractional Kelly and Peaks-Over-Threshold GPD EVT

### Specification

1. **`portfolio::fractional_kelly`:** maximize
   `c * mu^T w - 0.5 * w^T Sigma w` for `kelly_fraction` `c` in (0, 1].
   This proposed convention scales the expected-return term only. It extends the
   scalar `kelly_risk_fraction` in
   [`aggregation.rs`](../../../finstack-quant/analytics/src/aggregation.rs) to
   several assets.
   - Make it a separate entry point, not an `AllocationScheme`.
     [`allocate_weights`](../../../finstack-quant/portfolio/src/allocation/engine.rs)
     requires nonnegative weights that sum to one. Kelly weights are exposures
     as a share of capital and need do neither. The first pin below sums to
     1.33.
   - Report gross and net exposure and the cash or borrowing it implies.
   - For positive-definite unconstrained covariance the solution is
     `c * Sigma^-1 * mu`. Solve the system without forming an inverse.
   - For long-only, box and gross/net bounds solve the scaled objective
     directly with PM1.1 against the original constraints. Never scale or
     clip the solved weights. Apply PM1.1 singularity and failure policies.
   - Report shrinkage settings, active bounds, slacks and solver diagnostics.
     Review shrinkage and objective conventions independently at Gate 5.
2. **`pot_gpd_fit` (`econ/src/fit/`) and `evt_tail_risk` (`analytics/src/risk_metrics/tail_risk.rs`):**
   Pairs cleanly with Mauboussin `M3.4` `power_law`:
   - Fit Generalized Pareto Distribution `(xi, beta)` to exceedances `x - u`
     above threshold `u` via MLE (Grimshaw algorithm) or probability-weighted
     moments (PWM), plus mean-excess diagnostic plot data;
   - Closed-form parametric EVT VaR and Expected Shortfall (`xi < 1`):

     $$
     \text{VaR}_\alpha = u + \frac{\beta}{\xi}
     \left[\left(\frac{1 - \alpha}{p_u}\right)^{-\xi} - 1\right], \qquad
     \text{ES}_\alpha = \frac{\text{VaR}_\alpha + \beta - \xi u}{1 - \xi}.
     $$

     Handle the `xi -> 0` exponential limit cleanly without division by zero.

### Worked reference pins

- **Diagonal 2-asset Kelly (`c = 0.5`):** `mu = [0.08, 0.06]`,
  `diag(Sigma) = [0.04, 0.09]` → `f* = [1.000000, 0.333333]`.
- **Constrained scalar Kelly.** With `mu = 0.08`, variance `0.04`,
  `c = 0.5` and bounds `[0, 0.75]`, the proposed objective has its maximum
  at `0.75`. Scaling the capped full-Kelly allocation would produce `0.375`.
  Compare the returned weight and binding status to fixed references.
- **GPD VaR & ES:** `u = 0.02`, `p_u = 0.05`, `alpha = 0.99`, `xi = 0.25`,
  `beta = 0.01` → `VaR_0.99 = 0.0398139512`, `ES_0.99 = 0.0597519350`.

## G5.6 · Discrete delta-hedging P&L simulation and Variance Risk Premium

### Specification

1. **`delta_hedge_pnl_sim(spec)` (`valuations/equity`):** Seeded deterministic
   simulation (cross-target identical PCG stream per ADR 0021) rebalancing an
   option hedge at discrete intervals using existing `valuations/equity` Greeks
   (Black–Scholes or Heston). Decompose terminal P&L into Gamma–Theta carry,
   discrete hedge slippage, transaction-cost drag and funding, returning mean,
   std, skew and quantile summary table.
2. **`variance_risk_premium(spec)` (`analytics`):** Compare matched-window
   implied variance (`iv^2` from variance-swap or model-free surface) against
   realized variance (`rv^2` from aligned returns), reporting:
   - Variance spread `iv^2 - rv^2`;
   - Vol-point spread `iv - rv`;
   - Realized-to-implied ratio `rv / iv` (unavailable when `iv <= 0`);
   - Optional rolling z-score and non-overlapping window mode.

### Worked reference pin

`iv = 0.20` (`iv^2 = 0.04`), `rv = 0.15` (`rv^2 = 0.0225`) →
`vrp_var = 0.017500`, `vrp_vol = 0.050000`, `rv_iv_ratio = 0.750000`.

## Binding, schema and verification checklist

- Register all new wire structs in the owning crate schema generators (`core`,
  `econ`, `features`, `portfolio`, `analytics`, `valuations/equity`); run
  `mise run gen-write && mise run gen-check`.
- Update [`parity_contract.toml`](../../../finstack-quant-py/parity_contract.toml),
  PyO3 wrappers (`.pyi` stubs) and WASM exports/JS facades in the same slice.
- Scoped verification:
  - `mise run rust-lint-crate -- finstack-quant-core`
  - `mise run rust-lint-crate -- finstack-quant-econ`
  - `mise run rust-lint-crate -- finstack-quant-features`
  - `mise run rust-lint-crate -- finstack-quant-portfolio`
  - `mise run rust-lint-crate -- finstack-quant-analytics`
  - `mise run rust-lint-crate -- finstack-quant-valuations-equity`
  - Matching `mise run rust-test-crate` calls plus
    `mise run python-build && mise run python-lint && mise run wasm-test && mise run wasm-lint`
