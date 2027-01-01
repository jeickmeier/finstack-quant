# Phase 1 · Convex QP/SOCP optimization, trading costs and hedging

31 December 2026 · **Proposed** · [Master roadmap](PORTFOLIO-MANAGEMENT-2026-12-31.md)
· [Phase 2: Factor models and alpha](PORTFOLIO-MANAGEMENT-2026-12-31-PHASE2-FACTOR-MODELS-AND-ALPHA.md)
· [Phase 3: Dynamic simulation and attribution](PORTFOLIO-MANAGEMENT-2026-12-31-PHASE3-DYNAMIC-SIMULATION-AND-ATTRIBUTION.md)
· [Phase 4: TPA and endowment](PORTFOLIO-MANAGEMENT-2026-12-31-PHASE4-TPA-AND-ENDOWMENT.md)

## Objective

Lift [`portfolio::optimization`](../../../finstack-quant/portfolio/src/optimization/mod.rs)
beyond its LP-only ceiling (`good_lp` / `microlp`) by adding a `clarabel`-backed
convex QP/SOCP/power-cone engine supporting:

- factor-structured mean-variance and active-risk optimization (Grinold–Kahn
  Ch. 14, Lee–Elkamhi Ch. 6–7),
- transaction-cost-aware and multi-period alpha-decay optimization
  (Grinold–Kahn Ch. 16, Isichenko Ch. 5–6),
- factor-hedging completion baskets (Paleologo Ch. 7), and
- characteristic and factor-mimicking portfolios (Grinold–Kahn Ch. 2, 7, 14).

The existing LP optimizer ([`lp_solver.rs`](../../../finstack-quant/portfolio/src/optimization/lp_solver.rs))
remains unchanged for pure linear objectives and constraints.

## Dependency note

Add `clarabel = "0.11"` to
[`finstack-quant/portfolio/Cargo.toml`](../../../finstack-quant/portfolio/Cargo.toml).
`clarabel 0.11` is already present in `Cargo.lock` via
[`curve_fit/Cargo.toml`](../../../finstack-quant/curve_fit/Cargo.toml) and
[`econ/Cargo.toml`](../../../finstack-quant/econ/Cargo.toml) and accounted for
in [`deny.toml`](../../../deny.toml). It is pure Rust, WASM-compatible,
Apache-2.0, and natively supports zero, nonnegative, second-order and 3D power
cones.

This solver kernel is also the natural backend for box- and leverage-constrained
`portfolio::fractional_kelly` in
[`PRACTITIONER-CREDIT-2026-12-30-GROUP5-PORTFOLIO-QUANT-TAIL.md`](PRACTITIONER-CREDIT-2026-12-30-GROUP5-PORTFOLIO-QUANT-TAIL.md)
(`G5.5`) and `surplus_optimize` in [Phase 4](PORTFOLIO-MANAGEMENT-2026-12-31-PHASE4-TPA-AND-ENDOWMENT.md)
(`PM4.4`).

## Proposed public surface

| Capability | Rust | Python | WASM |
| --- | --- | --- | --- |
| Factor-structured QP/SOCP | `portfolio::optimization::optimize_quadratic` | `portfolio.optimize_quadratic` | `portfolio.optimizeQuadratic` |
| TC-aware & multi-period QP | `portfolio::optimization::optimize_multi_period` | `portfolio.optimize_multi_period` | `portfolio.optimizeMultiPeriod` |
| Factor-hedging basket | `portfolio::optimization::hedge_factors` | `portfolio.hedge_factors` | `portfolio.hedgeFactors` |
| Characteristic portfolio | `portfolio::optimization::characteristic_portfolio` | `portfolio.characteristic_portfolio` | `portfolio.characteristicPortfolio` |

All new inbound wire structs carry `#[serde(deny_unknown_fields)]` and
`schemars::JsonSchema`.

## PM1.1 · Factor-structured QP/SOCP optimizer (`optimize_quadratic`)

### Specification

New module under `finstack-quant/portfolio/src/optimization/conic/`:

1. **Covariance input (`CovarianceSpec`):**
   - `FullMatrix { covariance: Vec<Vec<f64>> }` — dense symmetric PSD matrix
     $\Sigma \in \mathbb{R}^{N \times N}$, validated via Core's
     `validate_covariance_matrix`.
   - `FactorModel { loadings: Vec<Vec<f64>>, factor_cov: Vec<Vec<f64>>, specific_var: Vec<f64> }`
     — $\Sigma = B F B^\top + D$ with $B \in \mathbb{R}^{N \times K}$,
     $F \in \mathbb{R}^{K \times K}$ PSD, and diagonal $D_i \ge 0$.
     Lower into Clarabel using auxiliary factor-exposure variables
     $f = B^\top (h - h_b)$ so the quadratic objective matrix $P$ is
     block-diagonal $(\lambda D, \lambda F)$ rather than dense $N \times N$.
     Benchmark dense and factor forms with identical constraints, tolerances
     and hardware. Record dimensions, nonzeros, peak memory, setup time,
     solve time and iterations before making a scaling claim.
   - Proposed PSD policy for both forms. Use a rank-revealing square root
     for singular inputs, retaining the null space. Agree on a scale-aware
     rank tolerance. Reject material negative eigenvalues and report rank
     and numerical adjustments. Never add silent jitter or repair inputs.
2. **Objective (`QuadraticObjective`):**
   - `MaxUtility { risk_aversion: f64 }` — maximize
     $\alpha^\top h - \frac{\lambda}{2} (h - h_b)^\top \Sigma (h - h_b) - \text{TC}(h - h_0)$.
   - `MinVariance { cost_weight: f64 }` — minimize
     $(h - h_b)^\top \Sigma (h - h_b) + \kappa \, \text{TC}(h - h_0)$ with optional
     `min_expected_return`. Variance and cost have different units, so
     $\kappa \ge 0$ says how much variance one unit of cost is worth. It is a
     required input with no default, and zero ignores costs. $\kappa = 2/\lambda$
     gives the same portfolio as `MaxUtility` with zero alpha.
   - `MinTrackingError { cost_weight: f64 }` — same as `MinVariance` with
     mandatory benchmark weights $h_b$.
3. **Constraints (`QuadraticConstraint`):**
   - Per-asset box bounds $l_i \le h_i \le u_i$ (supports long-only, 130/30, and
     dollar-neutral sleeves).
   - Net and gross leverage bounds: $l_{\text{net}} \le \mathbf{1}^\top h \le u_{\text{net}}$
     and $\|h\|_1 \le L_{\text{gross}}$ (via auxiliary epigraph variables
     $g_i \ge h_i$, $g_i \ge -h_i$).
   - Factor-exposure bands: $l_f \le B^\top (h - h_b) \le u_f$ (supports exact
     factor/sector/beta neutrality when $l_{f,k} = u_{f,k} = 0$).
   - Linear group/custom constraints $a^\top h \lesseqgtr b$.
   - Ex-ante volatility / tracking-error SOCP cap:
     $\|L^\top (h - h_b)\|_2 \le \sigma_{\max}$ (PSD square root or
     factor-space SOCP norm constraint $\| [D^{1/2}(h-h_b); L_F^\top f] \|_2 \le \sigma_{\max}$).
   - Turnover cap: $\sum_i |h_i - h_{0,i}| \le \tau_{\max}$.
   - ADV participation cap: $|h_i - h_{0,i}| \cdot V \le \kappa_i \cdot \text{ADV}_i$.
4. **Result & verification (`QuadraticOptimizationResult`):**
   - Proposed acceptance rule. Require `Solved` and verify unscaled primal
     and dual residuals, cone feasibility, slacks, complementarity and
     objective gap in production against predeclared absolute and relative
     tolerances. Return diagnostics without usable weights for all other
     statuses or failed checks. For nonunique solutions qualify feasibility
     and objective, reserving weight comparisons for unique optima.
   - Report optimal weights $h^*$, trades $\Delta h = h^* - h_0$, active
     factor exposures $f^*$, total/factor/specific ex-ante variance and
     volatility, expected alpha, estimated TC, leverage/turnover diagnostics,
     active constraint slacks, solver status/iterations, and `to_table()` /
     `to_trade_list()`.

### Worked reference pin

- **2-asset factor-model QP (unconstrained):**
  $B = [[1], [1]]$, $F = [[0.04]]$, $D = \text{diag}(0.01, 0.04)$,
  $\alpha = [0.08, 0.06]$, $\lambda = 2.0$, $h_b = [0, 0]$, zero TC:
  - Implied dense $\Sigma = [[0.05, 0.04], [0.04, 0.08]]$, $\det(\Sigma) = 0.0024$.
  - $h^* = [0.8333333333, -0.0416666667]$
  - $f^* = 0.7916666667$
  - $\sigma_p^2 = 0.0320833333$, $\sigma_p = 0.1791182105$.
- **Cost weight.** Minimize variance for one asset with variance 0.04, no
  benchmark, no budget constraint, a starting weight of 0.50 and a linear cost
  of 0.001. The optimal weight is 0.000 for $\kappa = 0$, 0.025 for
  $\kappa = 2$, 0.250 for $\kappa = 20$, and stays at 0.500 from $\kappa = 40$.
  `MaxUtility` with zero alpha and $\lambda = 1$ also gives 0.025.
- **Binding constraint.** Minimize variance with diagonal entries 0.01
  and 0.04, zero covariance, no benchmark exposure or costs, long-only,
  fully invested, first weight capped at 0.60. The unconstrained budget
  optimum exceeds the cap. The constrained weights are [0.60, 0.40],
  the first upper slack is zero and variance is 0.0100.
- Freeze independent solver results or analytic certificates for this case,
  a binding volatility cone, rank-one risk with zero specific variance,
  inconsistent bounds and an indefinite matrix. Include dense and factor
  representations and a failed convergence case. Tests consume fixed
  references and production diagnostics only.

## PM1.2 · Transaction-cost-aware & multi-period optimization (`optimize_multi_period`)

### Specification

1. **Transaction-cost model (`TradingCostSpec`):**
   Per-asset linear half-spread $c_i \ge 0$, quadratic impact coefficient
   $q_i \ge 0$, and optional power-law market impact
   $\eta_i |\Delta h_i|^{1 + \delta_i}$ with $\delta_i \in (0, 1]$ (default
   $\delta = 0.5$ square-root impact, lowered via Clarabel 3D power cones
   `(t, s, u) \in K_{pow}^{1/(1+\delta)}` enforcing $|u| \le t^{1/(1+\delta)} s^{\delta/(1+\delta)}$
   with $s = 1$). Directly accepts parameters exported from
   [`AlmgrenChrissModel`](../../../finstack-quant/models/src/liquidity/almgren_chriss.rs)
   plus portfolio AUM $V$ and ADV normalization.
   Use `models::liquidity` for cost conventions shared with `PM3.1` and
   `BT0`. Document participation, horizon, notional and currency scaling
   for each supported term. Reconcile optimizer estimates and realized
   costs against the same independent trade example. Identify omitted
   permanent impact or financing explicitly.
2. **Multi-period horizon problem ($t = 1, \dots, T$):**
   Jointly optimize trade path $\{h_1, \dots, h_T\}$ maximizing discounted
   expected alpha minus risk penalty minus trading costs:
   $$\sum_{t=1}^{T} \beta^{t-1} \left[ \alpha_t^\top h_t - \frac{\lambda}{2} (h_t - h_{b,t})^\top \Sigma_t (h_t - h_{b,t}) - \text{TC}(h_t - h_{t-1}) \right],$$
   where $\alpha_t$ may be supplied explicitly or generated from initial alphas
   via per-signal exponential decay rates $\phi_k \in [0, 1]$ (Grinold–Kahn
   Ch. 13/16, Isichenko Ch. 6). Return $h_1^*$ as the first target subject
   to the caller's execution lag. Emit the full planned trajectory $\{h_t^*\}$ for diagnostics.
3. **Gârleanu–Pedersen steady-state diagnostic:**
   For unconstrained quadratic-TC problems, also compute the closed-form
   infinite-horizon discrete Riccati value matrix $V$, trade-rate matrix
   $\tau$, and aim-portfolio trajectory for reconciliation against the
   finite-horizon conic solution.

### Worked reference pins

- **Linear-TC no-trade zone (scalar 1-period):**
  $\Sigma = 0.04$, $\lambda = 2.0$ ($\lambda\Sigma = 0.08$), $h_0 = 0.50$,
  $c = 0.01$:
  - At $\alpha = 0.05$: $|\alpha - \lambda\Sigma h_0| = 0.01 \le c \Rightarrow h^* = 0.500000$
    (upper edge of no-trade zone $[0.03, 0.05]$).
  - At $\alpha = 0.07$: $h^* = (0.07 - 0.01) / 0.08 = 0.750000$.
- **Gârleanu–Pedersen scalar quadratic-TC (infinite horizon, $\beta = 1$):**
  Objective per period $\frac{1}{2} A x_{t}^2 + \frac{1}{2} g u_t^2$ with
  $A = \lambda\sigma^2 = 0.08$ and $g = 0.02$:
  - Riccati positive root $v = \frac{-A + \sqrt{A^2 + 4 A g}}{2} = 0.0165685425$
  - Trade speed $\tau = \frac{A + v}{A + v + g} = 2\sqrt{2} - 2 = 0.8284271247$.

## PM1.3 · Factor-hedging completion basket solver (`hedge_factors`)

### Specification

Given a fundamental book's active/total factor exposures $f_p \in \mathbb{R}^K$
(or position weights + loadings), a liquid hedge universe (ETFs, futures,
sector baskets) with loadings $B_H \in \mathbb{R}^{M \times K}$, covariance
$\Sigma_H$, and linear/quadratic trading costs $c_H$, solve for the hedge
vector $h_H \in \mathbb{R}^M$ minimizing:
$$\frac{1}{2} (f_p + B_H^\top h_H)^\top W_f (f_p + B_H^\top h_H) + \frac{\lambda_{\text{id}}}{2} h_H^\top \Sigma_{\text{id},H} h_H + \text{TC}(h_H),$$
subject to optional box bounds, gross-notional cap, and hard residual factor
exposure bands $l_r \le f_p + B_H^\top h_H \le u_r$ (Paleologo Ch. 7). Report
pre- vs. post-hedge factor exposures, factor risk reduction ratio, residual
basis risk, and executable hedge trade list.

### Worked reference pin

- **Exact 2-factor identity hedge:**
  $f_p = [1.0, 0.5]$, $B_H = I_2$, zero residual band, zero cost penalty
  $\Rightarrow h_H^* = [-1.000000, -0.500000]$, residual exposure $[0.0, 0.0]$.

## PM1.4 · Characteristic & factor-mimicking portfolios (`characteristic_portfolio`)

### Specification

Construct minimum-variance portfolios with unit exposure to a target
characteristic or factor vector $a \in \mathbb{R}^N$ and zero exposure to
optional nuisance factors $C \in \mathbb{R}^{N \times M}$ (Grinold–Kahn
Ch. 2, 7, 14):
$$\min_{h} \; \frac{1}{2} h^\top \Sigma h \quad \text{s.t.} \quad a^\top h = 1,\; C^\top h = 0,$$
supporting both:

- **Closed-form KKT solve** when no inequality bounds are present (using
  factor-model Woodbury inversion or dense Cholesky/SVD), and
- **Box-/leverage-constrained QP mode** via `clarabel` when long-only, box or
  turnover bounds are supplied.

Return optimal weights $h_a^*$, portfolio variance $\sigma_a^2$, implied
characteristic Sharpe/vol metadata, and realized constraint residuals.

### Worked reference pin

- **2-asset diagonal characteristic portfolio:**
  $\Sigma = \text{diag}(0.04, 0.09)$, $a = [1.0, 1.0]$, no nuisance factors:
  - $h_a^* = [0.6923076923, 0.3076923077]$
  - $\sigma_a^2 = 0.0276923077$.

## Binding, schema and verification checklist

- Add `clarabel = "0.11"` to
  [`finstack-quant/portfolio/Cargo.toml`](../../../finstack-quant/portfolio/Cargo.toml).
- Register all new wire structs in `finstack-quant/portfolio/src/bin/gen_schemas.rs`;
  run `mise run gen-write && mise run gen-check`.
- Update [`parity_contract.toml`](../../../finstack-quant-py/parity_contract.toml),
  PyO3 wrappers and `.pyi` stubs under `finstack-quant-py/`, and WASM exports /
  JS facades under `finstack-quant-wasm/`.
- Scoped verification:
  - `mise run rust-lint-crate -- finstack-quant-portfolio`
  - `mise run rust-test-crate -- finstack-quant-portfolio`
  - `mise run python-build && mise run python-lint && mise run wasm-test && mise run wasm-lint`
