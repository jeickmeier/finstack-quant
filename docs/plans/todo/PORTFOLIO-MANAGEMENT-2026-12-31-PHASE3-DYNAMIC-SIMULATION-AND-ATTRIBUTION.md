# Phase 3 · Dynamic strategy simulation, capacity and PM skill attribution

31 December 2026 · **Proposed** · [Master roadmap](PORTFOLIO-MANAGEMENT-2026-12-31.md)
· [Phase 1: Convex optimization](PORTFOLIO-MANAGEMENT-2026-12-31-PHASE1-CONVEX-OPTIMIZATION.md)
· [Phase 2: Factor models and alpha](PORTFOLIO-MANAGEMENT-2026-12-31-PHASE2-FACTOR-MODELS-AND-ALPHA.md)
· [Phase 4: TPA and endowment](PORTFOLIO-MANAGEMENT-2026-12-31-PHASE4-TPA-AND-ENDOWMENT.md)

## Objective

Close the loop from alpha generation and optimization to realized, net-of-cost
performance and behavioral skill attribution (Isichenko Ch. 7, Paleologo Ch. 8,
Grinold–Kahn Ch. 15 & 17). Currently
[`portfolio::replay`](../../../finstack-quant/portfolio/src/replay.rs) replays a
static portfolio with no trading, cash reinvestment, or financing costs, and
attribution covers Brinson, Factor-Brinson
([`factor_brinson.rs`](../../../finstack-quant/portfolio/src/factor_brinson.rs)),
fixed-income, and Taylor/waterfall attribution rather than fundamental-PM
decision skill.

## Proposed public surface

| Capability | Rust | Python | WASM |
| --- | --- | --- | --- |
| Dynamic strategy simulator | `portfolio::simulate_strategy` | `portfolio.simulate_strategy` | `portfolio.simulateStrategy` |
| Strategy capacity curve | `portfolio::capacity_curve` | `portfolio.capacity_curve` | `portfolio.capacityCurve` |
| PM skill attribution | `portfolio::attribute_pm_skill` | `portfolio.attribute_pm_skill` | `portfolio.attributePmSkill` |
| Effective Number of Bets | `portfolio::effective_number_of_bets` | `portfolio.effective_number_of_bets` | `portfolio.effectiveNumberOfBets` |

All new inbound wire structs carry `#[serde(deny_unknown_fields)]` and
`schemars::JsonSchema`.

## Relationship to the multi-instrument backtesting engine

Phase 3 works alongside the standalone multi-instrument backtesting engine plan
in [`BACKTESTING-ENGINE-2026-12-31.md`](BACKTESTING-ENGINE-2026-12-31.md)
(`finstack-quant-backtest`, slices `BT1`–`BT3`). The two engines are
complementary layers with a strict non-overlapping boundary:

| Dimension | `portfolio::simulate_strategy` (`PM3.1`) | `finstack-quant-backtest` (`BT1`–`BT3`) |
| --- | --- | --- |
| Primary input | Dated asset **return panel** + weight matrix | Dated **`MarketContext`** snapshots + `Instrument`s |
| Instruments & lifecycle | Abstract asset tickers; no pricing, coupons, or maturities | `BT0`-eligible instruments and supported lifecycle events |
| Cash ledger | Single-currency return-space accounting | Multi-currency `Decimal` `CashLedger` + explicit `FxSweepPolicy` |
| Stress tests & margin | Out of scope (return-panel only) | In-loop `ScenarioSpec` stress gates/monitors and `portfolio_margin` |
| Best fit | Fast alpha research, `PM3.2` AUM capacity sweeps, `PM3.3` PM skill attribution | Multi-asset desk strategies, rates/credit/FX/options books, risk-gated rebalancing, NautilusTrader migration seam |

### Shared contracts and anti-duplication boundary

- **No scope creep in `PM3.1`**: `portfolio::simulate_strategy` remains
  strictly return-panel-based and never grows `MarketContext`, `Instrument`
  pricing, contractual cashflow schedules, or `ScenarioSpec` evaluation.
- **Costs.** Share `models::liquidity` with `PM1.2` and `BT0`. Convert
  basis points once at entry. Pin notional, participation, impact horizon,
  annual decimal financing rates, accrual bases and rounding. Compare a
  common fixed trade and financing example across engines.
- **Results.** Share dated NAV, flows, returns and fills for performance.
  Define the shared row types (`NavStep`, `FillRecord`) in `portfolio`. The
  backtest crate sits above `portfolio` and imports them. `PM3.1` cannot
  import them from there.
  `PM3.2` also requires replayable decisions or a frozen trade schedule,
  liquidity inputs and cost assumptions. `PM3.3` needs dated holdings,
  returns, factor exposures, factor returns and counterfactual baselines.
  Reject missing inputs and report which replay mode was used.
- **Optimizer reuse**: `finstack-quant-backtest`'s `Size::Optimize` step
  delegates to `portfolio::optimization` and `PM1.1`/`PM1.2` convex optimizers
  rather than duplicating solver logic.

## PM3.1 · Dynamic multi-period rebalanced portfolio simulator (`simulate_strategy`)

### Specification

New module under `finstack-quant/portfolio/src/simulation/`:

1. **Inputs (`StrategySimulationSpec`):**
   - Strictly ascending dated asset return panel (with optional dividends,
     split/corporate-action adjustment flags, delisting terminal returns, ADV,
     volatility and borrow-rate columns).
   - Initial NAV $V_0 > 0$, optional starting holdings $h_0$, and strict
     point-in-time trade lag (`execution_lag >= 1` periods so signals
     at $t$ cannot trade on $t$'s close return).
   - Rebalancing policy (`RebalanceSource`):
     - `TargetWeights`: caller-supplied dated target weight matrix.
     - `PeriodicWeights`: rebalance on calendar/interval dates, drifting in
       between.
     - `OptimizerPolicy`: invoke `PM1.1` (`optimize_quadratic`) or `PM1.2`
       (`optimize_multi_period`) on each rebalance date using supplied alpha and
       risk inputs.
   - Explicit cost and financing schedule:
     - Linear half-spread $c_i \ge 0$ and optional power-law market impact
       consuming [`AlmgrenChrissModel`](../../../finstack-quant/models/src/liquidity/almgren_chriss.rs)
       parameters.
     - Daily short-borrow fee / rebate spread on short notional, cash yield on
       uninvested cash, and margin financing spread on net borrowing.
2. **Outputs (`StrategySimulationResult`):**
   - Dated gross and net NAV paths and TWRR series linked via
     [`portfolio::performance`](../../../finstack-quant/portfolio/src/performance.rs).
   - Exact implementation shortfall decomposition: spread cost, market impact
     cost, short-borrow fee, net financing/carry, and execution delay drag.
   - One-way and two-way turnover (per-period and annualized), average
     gross/net leverage, max drawdown, gross vs. net Sharpe and IR, and full
     `to_table()` exports (summary, time series, trade blotter).

### Worked reference pin

- **Proposed fully funded trade.** The signal is known one period before
  execution. At execution NAV is 100 in cash. Target 100% invested, permit
  fractional units and disallow borrowing. Charge 0.001 on executed
  notional. The asset earns 5% after execution, with no other flows.
  Under this proposal the trade and its fee exhaust cash. Expected
  notional is 99.9000999001, fee 0.0999000999, ending NAV 104.8951048951,
  net TWRR 0.0489510490 and shortfall 0.0010489510. Review the funding
  convention and freeze independent evidence before using these values.

## PM3.2 · Strategy capacity curve sweep (`capacity_curve`)

### Specification

Sweeps an ascending AUM grid $A_1 < A_2 < \dots < A_m$ through `PM3.1`'s exact
transaction-cost and market-impact model (holding gross trade schedule or
re-solving under ADV caps if configured):

- Outputs per-AUM net annualized return, net volatility, net Sharpe, net IR,
  annualized cost drag (bps/yr), and binding ADV-cap share.
- Solves/interpolates two headline capacity metrics (reporting `None` if not
  crossed on the supplied grid or when gross Sharpe $\le 0$):
  - **Half-Sharpe AUM:** $A$ where $SR_{\text{net}}(A) = \frac{1}{2} SR_{\text{gross}}$.
  - **Breakeven AUM:** $A$ where $SR_{\text{net}}(A) = 0$.

### Worked reference pin

- **Square-root impact capacity pin:**
  Gross excess return $= 0.20$, $\sigma = 0.10$ ($SR_0 = 2.0$), impact drag
  $= 0.05 \sqrt{A / 100\text{M}}$:
  - Half-Sharpe AUM ($SR_{\text{net}} = 1.0$, drag $= 0.10$) $= 400.0\text{M}$.
  - Breakeven AUM ($SR_{\text{net}} = 0.0$, drag $= 0.20$) $= 1{,}600.0\text{M}$.

## PM3.3 · Fundamental-PM skill attribution & Effective Number of Bets (`attribute_pm_skill`, `effective_number_of_bets`)

### Specification

1. **`attribute_pm_skill` (Paleologo Ch. 8, Grinold–Kahn Ch. 15):**
   - Decomposes realized multi-period portfolio P&L into **factor** vs.
     **idiosyncratic** contributions using caller-supplied (or `PM2.1`/`PM2.2`)
     factor loadings and factor returns.
   - Further decomposes idiosyncratic P&L into **selection**, **sizing**, and
     **timing** against explicit counterfactual weight baselines with exact
     zero-residual additive closure:
     - **Selection:** equal-weight (per side / active set) static idiosyncratic
       return.
     - **Sizing:** time-averaged absolute weight share minus equal-weight
       baseline applied to average idiosyncratic return.
     - **Timing:** residual from period-to-period weight variation around the
       time-averaged weight baseline.
   - Reports idiosyncratic **batting average (hit rate)**, **slugging ratio**
     (average winning idiosyncratic contribution / average absolute losing
     idiosyncratic contribution; `None` when no losers), **long-side vs.
     short-side alpha attribution**, and per-name attribution table via
     `to_table()`.
2. **`effective_number_of_bets` (Meucci principal portfolios):**
   - Given portfolio weights $w$ and PSD covariance $\Sigma$, diagonalizes
     $\Sigma = V \Lambda V^\top$, computes uncorrelated principal-portfolio risk
     shares $p_k = \frac{(V^\top w)_k^2 \lambda_k}{w^\top \Sigma w}$, and
     returns:
     $$\text{ENB} = \exp\!\left(-\sum_{k:\, p_k > 0} p_k \ln p_k\right),$$
     alongside weight-space HHI concentration and per-mode risk shares. Returns
     `None` (with explicit status) when total portfolio variance is zero.
   - **Return an error when equal eigenvalues carry the portfolio's risk.**
     Their directions are not unique, so the result would depend on the solver's
     choice. Name the equal eigenvalues in the error. Two tolerances decide the
     case: how close two eigenvalues must be, relative to the largest, and the
     smallest share of risk that counts. The second one lets a rank-deficient
     covariance through, because its near-zero eigenvalues carry only round-off.
     Agree both in Review gate 4.

### Worked reference pins

- **2-position selection/sizing pin (single period, zero timing):**
  $w = [0.75, 0.25]$, $w_{\text{eq}} = [0.50, 0.50]$,
  $r_{\text{idio}} = [+0.10, -0.02]$:
  - Total idiosyncratic return $= 0.070000$
  - Selection $= 0.50(0.10) + 0.50(-0.02) = 0.040000$
  - Sizing $= (0.25)(0.10) + (-0.25)(-0.02) = +0.030000$
  - Proposed contribution definition for review. Contributions are +0.075
    and −0.005. Hit rate is 0.500000 and slugging is 15.000000.
- **Effective Number of Bets:**
  - $\Sigma = \text{diag}(0.01, 0.04)$, $w = [2/3, 1/3]$: $p = [0.5, 0.5]$ and
    $\text{ENB} = 2.000000$.
  - Same $\Sigma$, $w = [0.8, 0.2]$: $p = [0.8, 0.2]$ and
    $\text{ENB} = 1.6493848885$.
  - $\Sigma = \text{diag}(0.04, 0, 0)$, $w = [0.5, 0.3, 0.2]$:
    $\text{ENB} = 1.000000$.
  - $\Sigma = \text{diag}(0.04, 0.04)$, $w = [0.6, 0.4]$: error. Two valid choices
    of direction would give 1.8538 and 1.1771.

## Binding, schema and verification checklist

- Register all new wire structs in `finstack-quant/portfolio/src/bin/gen_schemas.rs`;
  run `mise run gen-write && mise run gen-check`.
- Update [`parity_contract.toml`](../../../finstack-quant-py/parity_contract.toml),
  PyO3 wrappers / `.pyi` stubs and WASM exports / JS facades in the same slice.
- Scoped verification:
  - `mise run rust-lint-crate -- finstack-quant-portfolio`
  - `mise run rust-test-crate -- finstack-quant-portfolio`
  - `mise run python-build && mise run python-lint && mise run wasm-test && mise run wasm-lint`
