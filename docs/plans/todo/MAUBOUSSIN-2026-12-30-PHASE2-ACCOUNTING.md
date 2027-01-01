# Phase 2 · Accounting reality, intangible capitalization and capital allocation

30 December 2026 · **Proposed** · [Roadmap and shared contracts](MAUBOUSSIN-2026-12-30.md)
· [Phase 1: Valuation and expectations](MAUBOUSSIN-2026-12-30-PHASE1-VALUATION.md)
· [Phase 3: Base rates and CBCV](MAUBOUSSIN-2026-12-30-PHASE3-ECON.md)

## Objective

Extend `statements` and `statements-analytics` beyond credit underwriting to
support Mauboussin's economic-earnings and capital-allocation toolkit:
standard equity/intangible/buyback taxonomy items, ROIC DuPont and ROIIC
metrics, intangible capitalization with FCF-invariance checks, Red Queen
maintenance-versus-growth capex splits, capital-allocation ledgers (EVA,
buyback wealth transfers, M&A SVAR) and TSR attribution bridges.

## Proposed public surface

| Capability | Rust | Python | WASM |
| --- | --- | --- | --- |
| Intangible capitalization | `templates::intangibles::add_intangible_capitalization` | `statements_analytics.add_intangible_capitalization` | `statements_analytics.addIntangibleCapitalization` |
| FCF invariance check | `analysis::IntangibleFcfInvarianceCheck` | `statements_analytics.IntangibleFcfInvarianceCheck` | `IntangibleFcfInvarianceCheck` |
| Red Queen capex split | `templates::red_queen::add_maintenance_growth_capex` | `statements_analytics.add_maintenance_growth_capex` | `statements_analytics.addMaintenanceGrowthCapex` |
| Capital allocation ledger | `analysis::capital_allocation_report` | `statements_analytics.capital_allocation_report` | `statements_analytics.capitalAllocationReport` |
| Buyback wealth transfer | `analysis::buyback_wealth_transfer` | `statements_analytics.buyback_wealth_transfer` | `statements_analytics.buybackWealthTransfer` |
| M&A SVAR | `analysis::ma_svar` | `statements_analytics.ma_svar` | `statements_analytics.maSvar` |
| TSR attribution bridge | `analysis::tsr_attribution` | `statements_analytics.tsr_attribution` | `statements_analytics.tsrAttribution` |

All names above are proposals. Every new wire type carries
`#[serde(deny_unknown_fields)]` and a registered JSON Schema.

## M2.1 · Corporate taxonomy and built-in value-creation metrics

### Taxonomy additions (`corporate.json`)

Extend
[`corporate.json`](../../../finstack-quant/statements/data/taxonomy/corporate.json)
while preserving the identity-only derivation rule and alias uniqueness
enforced by
[`taxonomy.rs`](../../../finstack-quant/statements/src/taxonomy.rs):

| Statement | Item ID | Kind | Normal sign | Derivation |
| --- | --- | --- | --- | --- |
| `income` | `rd_expense` | `flow` | `positive` | — |
| `income` | `sga_expense` | `flow` | `positive` | — |
| `income` | `stock_based_compensation` | `flow` | `positive` | — |
| `income` | `nopat` | `flow` | `either` | `ebit - operating_tax` |
| `balance` | `operating_cash` | `stock` | `positive` | — |
| `balance` | `excess_cash` | `stock` | `positive` | — |
| `balance` | `goodwill_and_intangibles` | `stock` | `positive` | — |
| `balance` | `lease_liabilities` | `stock` | `positive` | — |
| `balance` | `non_interest_bearing_current_liabilities` | `stock` | `positive` | — |
| `balance` | `basic_shares` | `stock` | `positive` | — |
| `balance` | `diluted_shares` | `stock` | `positive` | — |
| `cash_flow` | `maintenance_capex` | `flow` | `positive` | — |
| `cash_flow` | `growth_capex` | `flow` | `positive` | — |
| `cash_flow` | `acquisitions` | `flow` | `positive` | — |
| `cash_flow` | `share_repurchases` | `flow` | `positive` | — |
| `cash_flow` | `equity_issuance` | `flow` | `positive` | — |

> [!WARNING]
> **Alias collision gate (`opex` vs. `sga_expense`).** In the current
> `corporate.json`, `opex` owns `"sg&a"`, `"sga"`,
> `"selling general and administrative"` and
> `"selling general and administrative expenses"`. Adding `sga_expense` with
> any of those folded labels will fail `Taxonomy::validate`. Resolve ownership
> explicitly during Review Gate 2 — either move SG&A aliases from `opex` to
> `sga_expense` (updating
> [`taxonomy.rs`](../../../finstack-quant/statements/tests/statements/taxonomy.rs)
> and
> [`source_mapping.rs`](../../../finstack-quant/statements/tests/statements/source_mapping.rs)
> fixtures as needed) or keep `opex` aliases unchanged and assign distinct
> labels to `sga_expense`.

### Built-in metric additions (`fin.*`)

Add to
[`fin_returns.json`](../../../finstack-quant/statements/data/metrics/fin_returns.json),
[`fin_margins.json`](../../../finstack-quant/statements/data/metrics/fin_margins.json)
and
[`fin_credit.json`](../../../finstack-quant/statements/data/metrics/fin_credit.json):

| Metric ID | File | Formula | Rollup | Notes |
| --- | --- | --- | --- | --- |
| `fin.roic` (update) | `fin_returns.json` | `ratio(nopat, (lag(operating_invested_capital, 1) + operating_invested_capital) / 2)` | `formula` | Numerically identical via derived `nopat` |
| `fin.nopat_margin` | `fin_margins.json` | `ratio(nopat, revenue)` | `formula` | Same-period DuPont factor 1 |
| `fin.invested_capital_turnover` | `fin_returns.json` | `ratio(revenue, (lag(operating_invested_capital, 1) + operating_invested_capital) / 2)` | `formula` | Same-period DuPont factor 2; `margin * turnover == roic` |
| `fin.reinvestment_rate` | `fin_returns.json` | `ratio(diff(operating_invested_capital, 1), nopat)` | `formula` | Unavailable when `nopat <= 0` |
| `fin.roiic` | `fin_returns.json` | `ratio(diff(nopat, 1), diff(operating_invested_capital, 1))` | `formula` | Single-period incremental return; multi-year ROIIC lives in M2.3 |
| `fin.operating_leverage` | `fin_margins.json` | `ratio(pct_change(ebit, 1), pct_change(revenue, 1))` | `formula` | Unavailable when revenue change is non-positive |
| `fin.sbc_pct_revenue` | `fin_margins.json` | `ratio(stock_based_compensation, revenue)` | `formula` | Decimal share of revenue |
| `fin.fcf_ex_sbc` | `fin_credit.json` | `free_cash_flow - stock_based_compensation` | `sum` | Monetary; treats SBC as economic cost |
| `fin.net_share_repurchases` | `fin_credit.json` | `share_repurchases - equity_issuance` | `sum` | Monetary; positive indicates net retirement |

Keep single-period `fin.roiic` free of hardcoded lookback assumptions (such
as `ttm` vs. 3-year) so quarterly and annual models preserve exact semantics;
multi-horizon ROIIC is parameterized in `capital_allocation_report` (M2.3).

## M2.2 · Intangible capitalization and Red Queen templates

### Intangible capitalization (`templates::intangibles`)

Follow the build-time pattern of
[`templates/working_capital.rs`](../../../finstack-quant/statements-analytics/src/templates/working_capital.rs)
and
[`templates/cash_tax.rs`](../../../finstack-quant/statements-analytics/src/templates/cash_tax.rs).
Implement Peters–Taylor / Mauboussin capitalization via
`add_intangible_capitalization(builder, &IntangibleCapSpec)`:

- `streams: Vec<IntangibleStreamSpec>` — each stream specifies `name`,
  `expense_node`, `investment_fraction` in `(0, 1]` (e.g., `1.0` for R&D,
  `0.30` or sector-specific value for SG&A-ex-R&D), `useful_life_periods`
  (positive integer `L`), `amortization_method` (`StraightLine` |
  `DecliningBalance`), and `opening_cohorts: Vec<AmountOrScalar>` (seeded
  prior-period capitalized outlays in reverse chronological order so period 1
  amortization and opening stock are exact).
- `nopat_node`, `invested_capital_node`, optional `fcf_node`.
- `tax_treatment`: explicit enum `CashTaxUnchanged` (default recommendation
  matching Mauboussin / Peters–Taylor, where tax deductions remain expensed so
  `delta_nopat = investment - amortization` and FCF is invariant) or
  `MarginalTaxRate { tax_rate_node }`.
- Generated nodes:
  - Per stream: `{name}_capitalized`, `{name}_amortization` (lagged
    convolution over `L` periods, seeded from `opening_cohorts`),
    `{name}_stock` (roll-forward `prev + capitalized - amortization`).
  - Totals: `intangible_investment`, `intangible_amortization`,
    `intangible_stock`, `adjusted_nopat`, `adjusted_invested_capital`,
    `adjusted_roic` and `adjusted_fcf = adjusted_nopat -
    diff(adjusted_invested_capital, 1)`.
- Pair with `IntangibleFcfInvarianceCheck`, verifying
  `|adjusted_fcf - reported_fcf| <= tol` across every period where both are
  defined (exact identity under `CashTaxUnchanged`).

#### Worked reference pin (straight-line, `L = 3`)

Constant opening cohorts `[30, 30, 30]` yield opening stock
`30 * 1 + 30 * (2/3) + 30 * (1/3) = 60`. Given R&D outlays `[30, 36, 45]`
under `CashTaxUnchanged`:

| Period | R&D capitalized | Amortization | Ending stock | `delta_NOPAT` | `delta_IC` | `delta_FCF` |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 30 | 30 | 60 | 0 | 0 | 0 |
| 2 | 36 | 30 | 66 | +6 | +6 | 0 |
| 3 | 45 | 32 | 79 | +13 | +13 | 0 |

### Red Queen maintenance vs. growth capex (`templates::red_queen`)

Implement Greenwald's asset-intensity split from Mauboussin and Callahan's
*Underestimating the Red Queen* (2022) via
`add_maintenance_growth_capex(builder, &RedQueenCapexSpec)`:

$$
\text{growth\_capex}_t = \text{ppe\_to\_sales}_t \cdot \max(0, \Delta\text{revenue}_t),
\qquad
\text{maintenance\_capex}_t = \text{capex}_t - \text{growth\_capex}_t.
$$

Caller elects either an explicit `ppe_to_sales` scalar/node or a historical
rolling lookback window `window_periods`. An explicit flag
`allow_negative_growth_capex: bool` controls whether contracting revenue
releases growth capex or floors it at zero.

## M2.3 · Capital allocation ledger, buyback wealth transfer and M&A SVAR

### `capital_allocation_report(model, results, &CapitalAllocationSpec)`

- Reads an evaluated `StatementResult` plus explicit node mappings (defaulting
  to `corporate` taxonomy IDs) and an optional `wacc` (scalar or node).
- Emits per-period and cumulative sources (`cfo`, debt issuance,
  `equity_issuance`, asset sales) and uses (`capex`, `acquisitions`,
  `dividends`, gross `share_repurchases`, debt repayment) in exact `Money`
  with share-of-total fractions.
- `cfo` is reported cash from operations. Working-capital changes and
  expensed R&D are already deducted from it, so neither is a use by default.
  If the caller asks to show one as a use, add the same amount back to `cfo`
  and label the source as grossed up.
- Report the change in cash as its own line: sources minus uses equals
  `net_change_in_cash`. Report any remaining difference, such as FX on cash
  or an unmapped row, as unexplained. Never add it to another line.
- Show net share repurchases as a memo line. `equity_issuance` is already a
  source, so net repurchases must not also count as a use.
- Computes multi-horizon ROIIC (`diff(nopat_sum, h) / net_investment_sum`) for
  caller-supplied horizons `h` and **Economic Profit (EVA)**
  `EVA_t = NOPAT_t - WACC * AvgIC_t = AvgIC_t * (ROIC_t - WACC)`.
- Exports `to_table()` (`TableEnvelope`).

### `buyback_wealth_transfer(&BuybackTransferSpec)`

Inputs: `shares_before`, `intrinsic_value_per_share`, `repurchase_price`,
`repurchase_amount` (or `shares_repurchased`, mutually exclusive) and
`currency`. Exact identities:

$$
q = \frac{C}{P_{\text{rep}}}, \qquad
S_1 = S_0 - q, \qquad
V_1 = \frac{S_0 V_0 - C}{S_1}, \qquad
W_{\text{ongoing}} = q(V_0 - P_{\text{rep}}) = S_1(V_1 - V_0).
$$

Reject `q >= S_0` (full buyout / non-positive remaining shares) and
non-positive prices or values.

#### Worked reference pins

With `S_0 = 10`, `V_0 = USD 100`:

- Repurchase `C = USD 160` at `P_rep = USD 80`: `q = 2`, `S_1 = 8`,
  `V_1 = USD 105` (+5.0% accretion), wealth transfer to ongoing holders
  `= +USD 40`.
- Repurchase `C = USD 240` at `P_rep = USD 120`: `q = 2`, `S_1 = 8`,
  `V_1 = USD 95` (-5.0% dilution), wealth transfer to ongoing holders
  `= -USD 40`.

### `ma_svar(&MaSvarSpec)`

Implements Rappaport–Sirower / Mauboussin Shareholder Value at Risk (SVAR):
inputs `acquirer_market_cap` (`M_A`), `target_standalone_value` (`V_T`),
`offer_value` (`P_O`), `pv_synergies` (`S`) and `payment` (`Cash` |
`Stock { target_ownership_share }` | `Mixed { cash_fraction,
target_ownership_share }`).

- `premium = P_O - V_T`
- Cash deal: `svar = premium / M_A`, `acquirer_npv = S - premium`.
- Stock / mixed deal with target post-deal ownership share `alpha in [0, 1)`:
  `svar = (1 - alpha) * premium / M_A`,
  `acquirer_npv = (1 - alpha) * (V_T + S - cash_paid) - alpha * M_A`.
- Always report `breakeven_synergy_pv`.

#### Worked reference pins

`M_A = 1,000`, `V_T = 400`, `P_O = 500` (premium `100`), `S = 80`:

- All cash: `svar = 0.10` (10.0%), `acquirer_npv = -20.0`.
- All stock (`alpha = 500 / 1,500 = 1/3`): `svar = 0.0666666667` (6.67%),
  `acquirer_npv = -13.3333333333`.

## M2.4 · Total Shareholder Return (TSR) attribution bridge

Implement `tsr_attribution(&TsrAttributionSpec)` decomposing realized or
projected total return between start and end snapshots (supplied directly or
extracted from a `StatementResult` plus start/end market prices and dividends)
via the exact multiplicative identity:

$$
\frac{P_1}{P_0} =
\underbrace{\frac{R_1}{R_0}}_{\text{Sales}} \cdot
\underbrace{\frac{m_1}{m_0}}_{\text{Margin}} \cdot
\underbrace{\frac{\text{EV}_1 / \Pi_1}{\text{EV}_0 / \Pi_0}}_{\text{Multiple}} \cdot
\underbrace{\frac{E_1 / \text{EV}_1}{E_0 / \text{EV}_0}}_{\text{Leverage}} \cdot
\underbrace{\frac{S_0}{S_1}}_{\text{Share count}},
$$

where profit basis `Pi` is explicitly elected (`Ebit`, `Ebitda` or `Nopat`),
and dividend factor is `(P_1 + D) / P_1` (or caller-supplied total-return
reinvestment factor), so `prod_k F_k = 1 + TSR`.

Convert multiplicative factors to additive TSR contributions summing
identically to `TSR` using Carino linking:

$$
c_k = \frac{\ln F_k}{\ln(1 + \text{TSR})} \cdot \text{TSR},
$$

with exact limit `c_k = ln F_k` as `|TSR| -> 0`. Report multiplicative
factors, additive Carino contributions, total TSR and numerical residual.
Reject non-positive `R`, `Pi`, `EV`, `E`, `P` or `S` at either endpoint with a
structured error naming the invalid component.

### Worked reference pin

Start: `P_0 = 50`, `S_0 = 10`, `E_0 = 500`, `NetDebt_0 = 100`, `EV_0 = 600`,
`R_0 = 200`, `EBIT_0 = 40`. End: `P_1 = 75`, `S_1 = 9`, `E_1 = 675`,
`NetDebt_1 = 125`, `EV_1 = 800`, `R_1 = 240`, `EBIT_1 = 50`,
`Div = 2.50 / share`.

| Component | Factor `F_k` | Exact value |
| --- | --- | ---: |
| Sales | `240 / 200` | `1.2000000000` |
| Margin | `(50 / 240) / (40 / 200)` | `1.0416666667` |
| Multiple | `(800 / 50) / (600 / 40)` | `1.0666666667` |
| Leverage | `(675 / 800) / (500 / 600)` | `1.0125000000` |
| Share count | `10 / 9` | `1.1111111111` |
| Price return product | `75 / 50` | `1.5000000000` |
| Dividend | `(75 + 2.5) / 75` | `1.0333333333` |
| Total return (`1 + TSR`) | `77.5 / 50` | `1.5500000000` |

## File-level implementation plan

| Layer | Files |
| --- | --- |
| `statements` | `data/taxonomy/corporate.json`, `data/metrics/{fin_returns,fin_margins,fin_credit}.json`, `tests/statements/{taxonomy,source_mapping}.rs` |
| `statements-analytics` | `src/templates/{mod,intangibles,red_queen}.rs`, `src/analysis/checks/` (invariance check), new `src/analysis/capital_allocation/`, `src/analysis/valuation/tsr.rs`, `src/analysis/mod.rs`, `src/schema/{templates,analysis,valuation,registry}.rs` |
| Python bindings | `finstack-quant-py/src/bindings/statements_analytics/{templates,checks,mod}.rs`, new `capital_allocation.rs` / `tsr.rs`, matching `.pyi` stub fragments |
| WASM bindings | `finstack-quant-wasm/src/api/statements_analytics/{templates,checks,valuation}.rs`, new `capital_allocation.rs`, `exports/statements_analytics.js` |
| Parity & docs | `finstack-quant-py/parity_contract.toml`, `docs/REFERENCES.md` |

## Exit criteria

- `Taxonomy::validate` passes with zero alias collisions and every bundled
  metric input remains a `corporate` item.
- Compare `fin.nopat_margin`, `fin.invested_capital_turnover` and `fin.roic`
  separately to independently fixed values for each valid period. Check
  the identity during reference preparation, outside test execution.
- `IntangibleFcfInvarianceCheck` reports zero discrepancy under
  `CashTaxUnchanged` on the 3-year straight-line pin and on multi-stream
  R&D + SG&A fixtures.
- `capital_allocation_report` reconciles sources less uses to the change in
  cash in exact `Money`. Turning on the working-capital or R&D view changes
  both sides by the same amount and leaves the change in cash unchanged.
- `buyback_wealth_transfer`, `ma_svar` and `tsr_attribution` match every pin
  above in Rust, Python and WASM.
- `mise run rust-lint-crate` and `mise run rust-test-crate` pass for
  `finstack-quant-statements` and `finstack-quant-statements-analytics`, plus
  `mise run gen-write && mise run gen-check`, `mise run python-build`,
  focused pytest, `mise run python-lint`, `mise run wasm-test` and
  `mise run slice-gate`.
