# Phase 4 · Total Portfolio Approach (TPA), endowment modeling and balance-sheet risk

31 December 2026 · **Proposed** · [Master roadmap](PORTFOLIO-MANAGEMENT-2026-12-31.md)
· [Phase 1: Convex optimization](PORTFOLIO-MANAGEMENT-2026-12-31-PHASE1-CONVEX-OPTIMIZATION.md)
· [Phase 2: Factor models and alpha](PORTFOLIO-MANAGEMENT-2026-12-31-PHASE2-FACTOR-MODELS-AND-ALPHA.md)
· [Phase 3: Dynamic simulation and attribution](PORTFOLIO-MANAGEMENT-2026-12-31-PHASE3-DYNAMIC-SIMULATION-AND-ATTRIBUTION.md)

## Objective

Add the institutional asset-owner, endowment, and Total Portfolio Approach (TPA)
analytics layer required by Swensen (Ch. 3, 5–8) and Lee & Elkamhi
(Ch. 1–2, 6–7, 11):

- appraisal / illiquid return unsmoothing before covariance estimation,
- private-market commitment pacing and J-curve projection (Takahashi–Alexander),
- endowment spending rules and intergenerational purchasing-power simulation,
- liability-relative surplus optimization, Reference Portfolio benchmarking and
  multi-asset marginal capital competition,
- whole-balance-sheet liquidity and collateral stress (LCR across `margin`,
  capital calls, spending, and tiered liquidation haircuts),
- FX overlay and optimal currency hedge ratios, and
- dynamic rebalancing policies with illiquid-sleeve denominator effects.

## Proposed public surface

| Capability | Rust | Python | WASM |
| --- | --- | --- | --- |
| Appraisal return unsmoothing | `econ::unsmooth_returns` | `econ.unsmooth_returns` | `econ.unsmoothReturns` |
| PE commitment pacing | `portfolio::pace_commitments` | `portfolio.pace_commitments` | `portfolio.paceCommitments` |
| Endowment spending rules | `portfolio::simulate_spending` | `portfolio.simulate_spending` | `portfolio.simulateSpending` |
| Surplus / ALM optimization | `portfolio::surplus_optimize` | `portfolio.surplus_optimize` | `portfolio.surplusOptimize` |
| TPA capital competition | `portfolio::tpa_evaluate_allocation` | `portfolio.tpa_evaluate_allocation` | `portfolio.tpaEvaluateAllocation` |
| Balance-sheet liquidity stress | `portfolio::balance_sheet_liquidity` | `portfolio.balance_sheet_liquidity` | `portfolio.balanceSheetLiquidity` |
| FX overlay hedge ratios | `portfolio::fx_hedge_ratio` | `portfolio.fx_hedge_ratio` | `portfolio.fxHedgeRatio` |
| Dynamic rebalancing engine | `portfolio::simulate_rebalancing` | `portfolio.simulate_rebalancing` | `portfolio.simulateRebalancing` |

All new inbound wire structs carry `#[serde(deny_unknown_fields)]` and
`schemars::JsonSchema`.

## PM4.1 · Illiquid / appraisal return unsmoothing (`econ::unsmooth_returns`)

### Specification

New module under `finstack-quant/econ/src/` (Swensen Ch. 5 & 8, Lee & Elkamhi):

- Supports **Geltner (1991) AR(1)** desmoothing:
  $$r_t = \frac{r_t^* - \rho r_{t-1}^*}{1 - \rho}, \quad \rho \in [0, 1),$$
  and **Getmansky–Lo–Makarov (2004) MA($q$)** smoothing-profile MLE estimating
  weights $\theta_0, \dots, \theta_q$ ($\sum_{k=0}^q \theta_k = 1$, $\theta_k \ge 0$).
- Accepts either a single smoothed return series or a multi-asset panel
  (applying unsmoothing only to designated illiquid columns while leaving
  public mark-to-market columns unchanged).
- Returns recovered economic returns, estimated smoothing profile, volatility
  inflation multiplier (e.g., $\sqrt{(1 + \rho)/(1 - \rho)}$ for AR(1)),
  smoothing index $\xi = \sum \theta_k^2$, and the unsmoothed cross-asset
  covariance/correlation matrix ready for `portfolio` risk models and
  optimizers.

### Worked reference pin

- **Geltner AR(1) unsmoothing:**
  $\rho = 0.50$, $r_{t-1}^* = 0.02$, $r_t^* = 0.05$:
  - $r_t = (0.05 - 0.50 \times 0.02) / 0.50 = 0.080000$
  - Volatility inflation factor $= \sqrt{(1 + 0.50)/(1 - 0.50)} = \sqrt{3} = 1.7320508076$.

## PM4.2 · Private-market commitment pacing & J-curve engine (`portfolio::pace_commitments`)

### Specification

New module under `finstack-quant/portfolio/src/institutional/`, complementing
single-fund GP/LP waterfall modeling in
[`valuations/equity/src/private_markets_fund/mod.rs`](../../../finstack-quant/valuations/equity/src/private_markets_fund/mod.rs):

- **Takahashi–Alexander (Yale Endowment) pacing kernel** per vintage cohort:
  - Capital call $C_t = RC_t \cdot \text{Unfunded}_{t-1}$ from caller-supplied
    contribution-rate curve $RC_t \in [0, 1]$.
  - Distribution rate $RD_t = \max\left(Y, (t / L)^B\right)$ capped at $1.0$,
    with yield $Y$, fund life $L$, and bow factor $B > 0$.
  - Pre-distribution NAV: $\text{NAV}_t^{\text{pre}} = (\text{NAV}_{t-1} + C_t)(1 + g_t)$;
    distribution $D_t = RD_t \cdot \text{NAV}_t^{\text{pre}}$; ending
    $\text{NAV}_t = \text{NAV}_t^{\text{pre}} - D_t$.
- Aggregates existing + planned vintage cohorts into total annual/quarterly
  capital calls, distributions, net cashflow (J-curve), NAV, and unfunded
  commitments.
- Includes a **target-weight pacing solver** computing annual new commitments
  needed to reach and maintain a target illiquid allocation fraction of total
  fund NAV given expected total-fund growth and spending outflows.

### Worked reference pin

- **Takahashi–Alexander Year-1 cohort pin:**
  Commitment $C = 100.0$, $RC_1 = 0.25$, $g_1 = 0.12$, $L = 10$, $B = 2$,
  $Y = 0.0$ ($RD_1 = (1/10)^2 = 0.01$):
  - Capital call $= 25.00$, ending unfunded $= 75.00$
  - Pre-distribution NAV $= 25.00 \times 1.12 = 28.00$
  - Distribution $= 0.28$, ending NAV $= 27.72$.

## PM4.3 · Endowment spending rules & intergenerational equity simulator (`portfolio::simulate_spending`)

### Specification

Evaluates institutional spending policies (Swensen Ch. 3):

- `YaleHybrid { weight_prior, spending_rate }` —
  $S_t = w \cdot S_{t-1}(1 + \pi_t) + (1 - w) \cdot r_{\text{spend}} \cdot V_{t-1}$.
- `MovingAverage { window, spending_rate }` — fixed fraction of trailing
  $k$-period average corpus value.
- Optional effective-rate floor/cap collar (`min_rate`, `max_rate`) clamping
  $S_t / V_{t-1}$.
- Runs deterministic seeded Monte Carlo or historical block-bootstrap real
  return + inflation paths, reporting probability of preserving real corpus
  purchasing power at horizon $T$, real spending volatility, worst-decile budget
  drawdown, and percentile fans via `to_table()`.

### Worked reference pin

- **Yale hybrid Year-1 spending pin:**
  $S_0 = 4.00$, $\pi_1 = 0.03$, $w = 0.80$, $r_{\text{spend}} = 0.05$,
  $V_0 = 100.0$:
  - $S_1 = 0.80 \times 4.00 \times 1.03 + 0.20 \times 0.05 \times 100.0 = 3.296 + 1.000 = 4.296000$.

## PM4.4 · Surplus/ALM optimization & TPA capital competition (`surplus_optimize`, `tpa_evaluate_allocation`)

### Specification

1. **`surplus_optimize` (Lee & Elkamhi Ch. 2, 6–7):**
   - Given current funded ratio $F = A / L$, asset covariance $\Sigma_{AA}$,
     liability variance $\sigma_L^2$, asset-liability covariance $\Sigma_{AL}$,
     and expected surplus returns $\mu_S$, maximize surplus utility:
     $$\mu_S^\top w_A - \frac{\lambda}{2} \left(w_A^\top \Sigma_{AA} w_A - 2 \frac{L}{A} w_A^\top \Sigma_{AL} + \left(\frac{L}{A}\right)^2 \sigma_L^2\right)$$
     subject to linear/box/liquidity-tier constraints by reusing `PM1.1`'s
     `clarabel` QP/SOCP engine. Decomposes the resulting portfolio into
     Liability-Hedging Portfolio (LHP) and Return-Seeking Portfolio (RSP)
     sleeves.
2. **`tpa_evaluate_allocation` (Lee & Elkamhi Ch. 1–2):**
   - Benchmarks the total fund against a liquid **Reference Portfolio** (e.g.
     70/30 equity/bond), attributing total-fund active return into reference
     return, funding/leverage cost, active factor tilt, and implementation
     alpha.
   - Generalizes single-ticket
     [`portfolio::credit_decision`](../../../finstack-quant/portfolio/src/credit_decision/mod.rs)
     into a **multi-asset marginal capital competition** evaluator: scores each
     candidate allocation or private investment on its marginal contribution to
     total-fund Sharpe, surplus risk, active tracking error, and illiquidity
     budget consumption.

### Worked reference pin

- **Surplus variance and volatility pin:**
  $A = L = 100.0$ ($L/A = 1.0$), $\sigma_A = 0.10$, $\sigma_L = 0.08$,
  $\rho_{AL} = 0.50$:
  - $\sigma_S^2 = 0.10^2 - 2(0.50)(0.10)(0.08) + 0.08^2 = 0.008400$
  - $\sigma_S = 0.0916515139$.

## PM4.5 · Whole-balance-sheet liquidity & collateral stress (`portfolio::balance_sheet_liquidity`)

### Specification

Composes existing workspace primitives across horizons (1d, 5d, 30d, 90d, 1y):

- **Cash & liquid-asset capacity:** cash balances plus tiered asset pools
  discounted by fire-sale haircuts and capacity caps from
  [`models::liquidity::liquidation_table`](../../../finstack-quant/models/src/liquidity/types.rs).
- **Stressed outflows:** derivative VM/IM margin calls from
  [`portfolio::margin`](../../../finstack-quant/portfolio/src/margin/mod.rs),
  stressed private-market capital calls and distribution slowdowns from `PM4.2`,
  endowment/pension spending outflows, and maturing short-term funding/repo
  roll-offs.
- Outputs stressed **Liquidity Coverage Ratio (LCR)**, cash runway (days),
  funding surplus/shortfall, forced-liquidation haircut cost, and waterfall
  breakdown via `to_table()` (Lee & Elkamhi Ch. 2).

### Worked reference pin

- **Balance-sheet LCR pin:**
  Cash $= 50.0$, Tier-1 bonds $= 100.0$ at $10\%$ haircut (net liquidity
  $= 90.0$), total stressed outflows $= 60.0\text{ VM} + 30.0\text{ capital call} + 10.0\text{ spend} = 100.0$:
  - $\text{LCR} = (50.0 + 90.0) / 100.0 = 1.400000$
  - Liquidity surplus $= +40.00$.

## PM4.6 · FX overlay & optimal currency hedge ratio (`portfolio::fx_hedge_ratio`)

### Specification

Computes optimal currency hedge ratios for foreign-currency sleeves
(Lee & Elkamhi Ch. 2 & 11):

- **Single-currency minimum-variance:**
  $h_{\text{MV}}^* = 1 + \frac{\text{Cov}(r_{\text{local}}, e)}{\text{Var}(e)}$
  (using convention $r_{\text{unhedged}} \approx r_{\text{local}} + e$, where
  $h = 1$ is fully hedged and $h = 0$ is unhedged).
- **Multi-currency GLS / mean-variance:** jointly solves
  $n^* = \Sigma_{ee}^{-1}(\Sigma_{e,r_{\text{unhedged}}} - \frac{1}{\lambda} c_{\text{fwd}})$
  incorporating asset–FX covariances and forward carry / cross-currency basis.
  $n_k^*$ is the notional of currency $k$ sold forward, as a share of
  portfolio value. The hedge ratio is $h_k^* = n_k^* / x_k$, where $x_k$ is
  the portfolio's exposure to currency $k$ on the same base. Report both, and
  return no ratio when $x_k = 0$. Apply optional `[0, 1]` or box limits to
  $h_k$, converted to bounds on $n_k$, via `PM1.1`'s QP engine.

### Worked reference pin

- **Single-currency MV FX hedge pin:**
  $\sigma_r = 0.15$, $\sigma_e = 0.10$, $\rho_{r,e} = -0.30$:
  - $\text{Cov}(r, e) = -0.30 \times 0.15 \times 0.10 = -0.0045$
  - $h_{\text{MV}}^* = 1 + (-0.0045) / 0.0100 = 0.550000$.

## PM4.7 · Dynamic rebalancing engine & denominator-effect attribution (`portfolio::simulate_rebalancing`)

### Specification

Evaluates policy-portfolio rebalancing mechanics (Swensen Ch. 6, Lee & Elkamhi):

- **Simulator:** run on the `PM3.1` simulator. This slice adds rebalancing
  triggers and illiquid sleeves to it. It does not add a second NAV, cost or
  financing loop.
- **Policies:** `PM3.1`'s `PeriodicWeights` already covers calendar
  rebalancing. Add `Corridor { rel_band, abs_band }` and
  `TrackingErrorTrigger { max_te }` as further rebalancing policies.
- **Illiquid-sleeve lockups (denominator effect):** sleeves marked illiquid
  drift passively with market returns (and optional `PM4.2` calls/distributions);
  only liquid sleeves trade to absorb drift and stay inside mandate bounds.
- Decomposes net value added vs. buy-and-hold drift into **rebalancing bonus**,
  **transaction-cost drag**, and **cash/drift drag**, outputting trigger dates,
  turnover, and post-rebalance weights via `to_table()`.

## Binding, schema and verification checklist

- Register all new wire structs in `finstack-quant/econ/src/bin/gen_schemas.rs`
  and `finstack-quant/portfolio/src/bin/gen_schemas.rs`; run
  `mise run gen-write && mise run gen-check`.
- Update [`parity_contract.toml`](../../../finstack-quant-py/parity_contract.toml),
  PyO3 wrappers / `.pyi` stubs and WASM exports / JS facades in the same slice.
- Scoped verification:
  - `mise run rust-lint-crate -- finstack-quant-econ`
  - `mise run rust-lint-crate -- finstack-quant-portfolio`
  - Matching `mise run rust-test-crate` calls plus
    `mise run python-build && mise run python-lint && mise run wasm-test && mise run wasm-lint`
