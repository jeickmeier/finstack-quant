# Group 1 · Fundamental valuation, accounting reformulation and forensic quality

30 December 2026 · **Proposed** · [Roadmap and shared contracts](PRACTITIONER-CREDIT-2026-12-30.md)
· [Group 2: Scorecards](PRACTITIONER-CREDIT-2026-12-30-GROUP2-SCORECARDS.md)
· [Group 3: Notching and distressed](PRACTITIONER-CREDIT-2026-12-30-GROUP3-CREDIT-NOTCHING-DISTRESSED.md)
· [Group 4: Structured and CMBS](PRACTITIONER-CREDIT-2026-12-30-GROUP4-STRUCTURED-CMBS.md)
· [Group 5: Portfolio and tail risk](PRACTITIONER-CREDIT-2026-12-30-GROUP5-PORTFOLIO-QUANT-TAIL.md)
· [Group 6: Leveraged credit and distressed](PRACTITIONER-CREDIT-2026-12-30-GROUP6-LEVERAGED-CREDIT-DISTRESSED.md)

## Objective

Extend `statements`, `statements-analytics`, `valuations/equity` and `models`
with bottom-up cost-of-capital builders (Damodaran), distress-adjusted DCF and
SOTP valuation, Penman operating/financing reformulation and residual-income
models, forensic/fundamental quality scorers (Beneish, Montier, Piotroski,
Sloan, Novy-Marx, Greenwald), coupled multi-statement credit adjustment packs
and missing corporate-credit `fin.*` ratios.

Cross-reference with the [Mauboussin roadmap](MAUBOUSSIN-2026-12-30.md): `M1.1`
plumbs treasury-stock `DilutionSecurity`; `M1.2` delivers SSV/PVGO; `M2.1`
extends `corporate.json`. This spec builds alongside those slices with zero
duplication.

## Proposed public surface

| Capability | Rust | Python | WASM |
| --- | --- | --- | --- |
| Beta unlever / relever | `analysis::unlever_beta`, `analysis::relever_beta` | `statements_analytics.unlever_beta`, `relever_beta` | `statements_analytics.unleverBeta`, `releverBeta` |
| Synthetic cost of debt | `analysis::synthetic_cost_of_debt` | `statements_analytics.synthetic_cost_of_debt` | `statements_analytics.syntheticCostOfDebt` |
| Market-implied ERP | `analysis::implied_erp` | `statements_analytics.implied_erp` | `statements_analytics.impliedErp` |
| Country risk premium | `analysis::country_risk_premium` | `statements_analytics.country_risk_premium` | `statements_analytics.countryRiskPremium` |
| Distress-adjusted DCF | `analysis::distress_adjusted_dcf` | `statements_analytics.distress_adjusted_dcf` | `statements_analytics.distressAdjustedDcf` |
| Option-value SBC dilution | `OptionValueDilution` on `DcfOptions` | `OptionValueDilution` | `optionValueDilution` |
| Sum-of-the-Parts | `analysis::sotp_valuation` | `statements_analytics.sotp_valuation` | `statements_analytics.sotpValuation` |
| Residual Income (EBO) | `analysis::residual_income_valuation` | `statements_analytics.residual_income_valuation` | `statements_analytics.residualIncomeValuation` |
| Abnormal Earnings Growth | `analysis::abnormal_earnings_growth_valuation` | `statements_analytics.abnormal_earnings_growth_valuation` | `statements_analytics.abnormalEarningsGrowthValuation` |
| Reverse RI growth | `analysis::reverse_residual_income` | `statements_analytics.reverse_residual_income` | `statements_analytics.reverseResidualIncome` |
| Forensic / quality scorers | `CreditScoringModel::{BeneishM, MontierC, PiotroskiF}` | `CreditScoringModel.*` | `model: "beneish_m" \| "montier_c" \| "piotroski_f"` |
| Greenwald EPV check | `analysis::epv_reproduction_check` | `statements_analytics.epv_reproduction_check` | `statements_analytics.epvReproductionCheck` |
| Multi-statement adjustment pack | `adjustments::apply_adjustment_pack` | `statements.apply_adjustment_pack` | `statements.applyAdjustmentPack` |

All names above are proposals. Every inbound wire struct uses
`#[serde(deny_unknown_fields)]` and `schemars::JsonSchema`. Entry points with
more than six inputs accept a single params struct.

## G1.1 · Bottom-up cost of capital (Damodaran)

### Gap

[`wacc.rs`](../../../finstack-quant/statements-analytics/src/analysis/valuation/corporate/wacc.rs)
blends caller-supplied `cost_of_equity` and `cost_of_debt` but provides no
transparent builders for peer-derived beta, coverage-implied debt spread,
market-implied equity risk premium or country risk exposure.

### Specification

Extend `statements-analytics/src/analysis/valuation/corporate/wacc.rs` (or a
sibling `cost_of_capital.rs` re-exported from `analysis`):

1. **`unlever_beta` / `relever_beta`:** Hamada convention by default, with
   optional `cash_adjusted` (using net debt) and `debt_beta` parameters:

   $$
   \beta_L = \beta_U \left[1 + (1 - t)\frac{D}{E}\right]
   - \beta_D (1 - t)\frac{D}{E}, \qquad
   \beta_U = \frac{\beta_L + \beta_D (1 - t)(D/E)}{1 + (1 - t)(D/E)}.
   $$

   Validate finite `tax_rate` in `[0, 1]`, `debt_to_equity >= 0.0`, and finite
   betas. Reject negative equity ratios.
2. **`synthetic_cost_of_debt`:** Accept `risk_free_rate`, `interest_coverage`,
   and a **caller-supplied** ordered spread lookup table (sorted non-overlapping
   coverage bands mapped to decimal default spreads and synthetic labels; zero
   embedded agency tables). Return `cost_of_debt = risk_free_rate + spread`,
   `spread` and matched band label.
3. **`implied_erp`:** Solve for the scalar decimal `erp` satisfying

   $$
   P_0 = \sum_{t=1}^{T} \frac{\text{CF}_t}{(1 + r_f + \text{ERP})^t}
   + \frac{\text{CF}_T (1 + g)}{(r_f + \text{ERP} - g)(1 + r_f + \text{ERP})^T}
   $$

   over caller-supplied index price `P_0`, explicit cashflows, `risk_free_rate`
   and `terminal_growth` (`g < r_f + ERP`), reporting the bracketed residual and
   converged status. Reject non-monotone or unbracketed inputs instead of
   clamping.
4. **`country_risk_premium`:** Compute
   `crp = default_spread * (equity_vol / bond_vol)` and exposure-weighted
   contribution `lambda * crp` (supporting multi-country revenue/asset weight
   vectors). Validate `bond_vol > 0.0`, `equity_vol >= 0.0`, `lambda` in
   `[0, 1]`.

### Worked reference pins

| Case | Inputs | Expected output |
| --- | --- | --- |
| Hamada relever | `beta_u = 1.0`, `t = 0.25`, `D/E = 0.4`, `beta_d = 0.0` | `beta_l = 1.300000` |
| Hamada round-trip | `beta_l = 1.30`, `t = 0.25`, `D/E = 0.4`, `beta_d = 0.0` | `beta_u = 1.000000` |
| Country risk premium | `default_spread = 0.025`, `sigma_eq = 0.30`, `sigma_bond = 0.20`, `lambda = 0.60` | `crp = 0.037500`, `lambda_crp = 0.022500` |
| 1-stage implied ERP | `P_0 = 1000`, `CF_1 = 50`, `r_f = 0.04`, `g = 0.02` | `implied_erp = 0.030000` |

## G1.2 · Distress-adjusted DCF, option-value SBC deduction and SOTP

### Specification

1. **`distress_adjusted_dcf(spec)`:** Blend going-concern value with distress
   recovery proceeds:

   $$
   V = V_{\text{going\_concern}}(1 - p_d) + V_{\text{distress}} \cdot p_d.
   $$

   Accept either explicit `default_probability` and `distress_value` or wire
   them directly from `score_statement` (Ohlson O implied PD) /
   `models::credit::merton` and `recovery_waterfall` (exact `Money` currency
   match required). Validate `p_d` in `[0, 1]` and return the decomposition
   table showing going-concern, distress and probability-weighted components.
2. **`OptionValueDilution` on `DcfOptions`:** Extend
   [`types.rs`](../../../finstack-quant/statements-analytics/src/analysis/valuation/corporate/types.rs)
   with an optional fair-value SBC deduction alternative to `M1.1`'s
   treasury-stock `dilution_securities` (mutually exclusive: reject supplying
   both on the same request). Each grant specifies quantity, strike, maturity,
   volatility, risk-free rate and dividend yield; Black–Scholes fair value is
   summed using existing `valuations/equity` option math and deducted from
   equity value before dividing by basic shares.
3. **`sotp_valuation(spec)`:** Aggregate named operating segments (each valued
   via explicit `Money`, multiple × driver or attached DCF result in explicit
   currency), deduct capitalized corporate overhead drag, consolidated net debt,
   preferred stock and minority interest, and add non-operating assets to yield
   equity value and per-share value. Include `to_table()` segment bridge.

### Worked reference pins

| Case | Inputs | Expected output |
| --- | --- | --- |
| Distress-adjusted EV | `V_gc = USD 1,000`, `V_dist = USD 300`, `p_d = 0.20` | `V = USD 860.00` |
| Option-value SBC | `Equity = USD 1,200`, `opt_fv = USD 100`, `basic_shares = 10` | `value_per_share = USD 110.00` |
| SOTP equity bridge | `SegA = 600`, `SegB = 450`, `overhead = -50`, `net_debt = 200`, `minority = 50` (USD) | `equity = USD 750.00` |

## G1.3 · Penman reformulation, Residual Income (EBO) and AEG valuation

### Gap

UFCF-based DCF breaks down for banks, insurers and negative-FCF growth firms.
Finstack's `fin.*` metrics include `roe`, `roa`, `roic` and `roce`
([`fin_returns.json`](../../../finstack-quant/statements/data/metrics/fin_returns.json))
but lack Penman's clean operating/financing decomposition and equity residual-
income pricers.

### Specification

1. **Penman `fin.*` metrics (opt-in inputs in `corporate.json` / formulas):**
   - `net_operating_assets` (`noa = operating_assets - operating_liabilities`)
   - `net_financial_obligations` (`nfo = financial_liabilities - financial_assets`)
   - `return_on_net_operating_assets` (`rnoa = oi_after_tax / noa`)
   - `net_borrowing_cost` (`nbc = nfe_after_tax / nfo`, unavailable when `nfo == 0`)
   - `financial_leverage_penman` (`flev = nfo / (noa - nfo)`, unavailable when CSE `<= 0`)
   Report the production reconciliation residual for
   `roe = rnoa + flev * (rnoa - nbc)` when defined. Compare each returned
   field to independent fixed references, including unavailable cases.
2. **`residual_income_valuation(spec)` (Edwards–Bell–Ohlson):**

   $$
   V_0 = B_0 + \sum_{t=1}^{T} \frac{\text{NI}_t - k_e B_{t-1}}{(1 + k_e)^t}
   + \frac{\text{RI}_T \cdot \omega}{(1 + k_e - \omega)(1 + k_e)^T},
   $$

   with persistence parameter `omega` in `[0, 1]` (or perpetual growth `g < k_e`
   variant) and explicit clean-surplus validation checking
   `B_t == B_{t-1} + NI_t - D_t` (dirty-surplus gap reported explicitly when
   outside tolerance rather than silently absorbed).
3. **`abnormal_earnings_growth_valuation(spec)` (Ohlson–Juettner-Nauroth):**

   $$
   \text{AEG}_2 = E_2 + k_e D_1 - (1 + k_e) E_1, \qquad
   V_0 = \frac{E_1}{k_e} + \frac{\text{AEG}_2}{k_e (k_e - g_\infty)},
   $$

   requiring `k_e > g_infty` and `k_e > 0.0`.
4. **`reverse_residual_income(spec)`:** Invert observed market price `P_0` for
   the implied perpetual residual-income persistence `omega` or abnormal
   earnings growth `g_infty`, anchored on `B_0` and near-term forecasts.

### Worked reference pins

- **Penman identity:** `NOA = 1000`, `NFO = 400`, `CSE = 600`, `OI_at = 120`,
  `NFE_at = 20`, `NI = 100` → `RNOA = 0.120000`, `NBC = 0.050000`,
  `FLEV = 0.666667`, `ROE_direct = 0.1666666667`,
  `ROE_penman = 0.1666666667` (exact match).
- **EBO Residual Income:** `B_0 = 100`, `k_e = 0.10`, `NI_1 = 15`, `D_1 = 5`,
  `NI_2 = 16`, `D_2 = 6`, `omega = 0.80` → `B_1 = 110`, `RI_1 = 5`,
  `B_2 = 120`, `RI_2 = 5`, `TV_RI = 13.3333333333`,
  `V_0 = 119.6969696970`.
- **AEG (OJN):** `E_1 = 10`, `D_1 = 4`, `E_2 = 11.5`, `k_e = 0.10`,
  `g_infty = 0.03` → `AEG_2 = 0.900000`, `V_0 = 228.5714285714`.

## G1.4 · Forensic accounting and fundamental quality scorers

### Specification

1. **Extend [`models/src/credit/scoring`](../../../finstack-quant/models/src/credit/scoring/mod.rs)
   and [`scoring_bridge.rs`](../../../finstack-quant/statements-analytics/src/analysis/credit/scoring_bridge.rs):**
   - **Beneish M-Score (`BeneishM`):** Eight-factor model (`DSRI`, `GMI`, `AQI`,
     `SGI`, `DEPI`, `SGAI`, `LVGI`, `TATA`) requiring two consecutive complete
     annual/LTM windows:

     $$
     M_8 = -4.84 + 0.920\,\text{DSRI} + 0.528\,\text{GMI} + 0.404\,\text{AQI}
     + 0.892\,\text{SGI} + 0.115\,\text{DEPI} - 0.172\,\text{SGAI}
     + 4.679\,\text{TATA} - 0.327\,\text{LVGI}.
     $$

     Flag `ElevatedManipulationRisk` when `M_8 > -1.78`. Support the published
     five-factor variant via explicit enum flag. Return all eight component
     indices in the report for transparency.
   - **Montier C-Score (`MontierC`):** Six binary flags (0–6): growing gap
     between net income and CFO, rising DSO, rising DIO, rising other current
     assets/revenue, declining depreciation rate, high asset growth (> 10%).
     Unavailable if any required prior-window line is missing.
   - **Piotroski F-Score (`PiotroskiF`):** Nine binary signals (0–9): ROA > 0,
     CFO > 0, delta ROA > 0, CFO > NI, declining leverage ratio, rising current
     ratio, no equity dilution, rising gross margin, rising asset turnover.
2. **Add `fin.*` earnings-quality and profitability metrics:**
   - `sloan_accruals_cf`: `(ttm(net_income) - ttm(operating_cash_flow)) / avg_total_assets`
   - `sloan_accruals_bs`: `(delta_working_capital - ttm(depreciation_amortization)) / avg_total_assets`
   - `gross_profitability`: `ttm(gross_profit) / total_assets` (Novy-Marx)
3. **`epv_reproduction_check(spec)` (Greenwald):** Compute three-way comparison:
   - `reproduction_value`: adjusted tangible + intangible replacement asset value
     less non-interest-bearing liabilities;
   - `epv = normalized_maint_nopat / wacc` (zero-growth steady-state earnings
     power net of maintenance capex);
   - `franchise_value = epv - reproduction_value` and
     `growth_value = market_ev - epv` (pairs directly with `M1.2`
     `expectations_decomposition`).

### Worked reference pins

| Case | Inputs | Expected output |
| --- | --- | --- |
| Beneish M8 neutral | All 7 indices `= 1.0`, `TATA = 0.0` | `M_8 = -2.480000` (below `-1.78`) |
| Beneish M8 elevated | `DSRI = 1.2`, `GMI = 1.1`, `SGI = 1.3`, `TATA = 0.05`, others `= 1.0` | `M_8 = -1.741650` (above `-1.78`) |
| Sloan CF accruals | `NI = 100`, `CFO = 140`, `avg_assets = 1000` | `-0.040000` |
| Sloan BS accruals | `delta_wc = 30`, `da = 50`, `avg_assets = 1000` | `-0.020000` |
| Novy-Marx GP/TA | `GP = 400`, `TA = 1000` | `0.400000` |
| Greenwald 3-way | `repro = 1000`, `maint_nopat = 120`, `wacc = 0.08`, `market_ev = 2000` | `epv = 1500.00`, `franchise = 500.00`, `growth = 500.00` |

## G1.5 · Coupled multi-statement adjustment packs and corporate credit `fin.*` ratios

### Gap

[`NormalizationConfig`](../../../finstack-quant/statements/src/adjustments/types.rs)
adjusts one node at a time (such as `ebitda -> adjusted_ebitda`). Standard
credit and accounting adjustments move Balance Sheet, Income Statement and Cash
Flow lines together. In addition, several staple corporate-credit metrics are
missing from
[`fin_credit.json`](../../../finstack-quant/statements/data/metrics/fin_credit.json),
[`fin_leverage.json`](../../../finstack-quant/statements/data/metrics/fin_leverage.json)
and
[`fin_returns.json`](../../../finstack-quant/statements/data/metrics/fin_returns.json).

### Specification

1. **`StatementAdjustmentPack` / `apply_adjustment_pack`:** Atomic multi-node
   adjustment engine in `statements/src/adjustments/` writing separately named
   `adjusted_*` nodes without mutating reported observations, returning a full
   line-by-line audit bridge (`node_id`, `period`, `reported`, `delta`,
   `adjusted`, `rule_id`). Built-in pure-math rule constructors:
   - `operating_lease_capitalization` (PV of future lease commitments added to
     debt and ROU assets; rent reclassified to D&A + imputed interest);
   - `underfunded_pension` (net pension deficit added to debt; service vs.
     finance cost split);
   - `hybrid_equity_credit` (caller-supplied debt/equity split fraction `alpha`
     in `[0, 1]` applied to principal and coupon);
   - `csm_equity_credit` (post-tax fraction of IFRS 17 CSM added to equity);
   - `proportional_consolidation` (merge JV/minority lines at ownership share).
2. **Corporate-credit `fin.*` metric additions:**
   - `retained_cash_flow`: `funds_from_operations - dividends_paid`
   - `rcf_to_debt`: `ratio(ttm(retained_cash_flow), total_debt)`
   - `rcf_to_net_debt`: `ratio(ttm(retained_cash_flow), net_debt)`
   - `ebit_interest_coverage`: `ratio(ttm(ebit), ttm(interest_expense))`
   - `ebitda_less_capex_to_interest`: `ratio(ttm(ebitda - capex), ttm(interest_expense))`
     (total `interest_expense`, distinct from `cash_interest`)
   - `debt_to_book_capitalization`: `ratio(total_debt, total_debt + total_equity)`
   - `return_on_tangible_assets`: `ratio(ttm(ebit), tangible_assets)`

### Worked reference pins

With `FFO = 150`, `dividends_paid = 30`, `total_debt = 600`, `cash = 100`,
`ebit = 120`, `ebitda = 180`, `capex = 60`, `interest_expense = 40`,
`total_equity = 400`, `tangible_assets = 800`:

- `retained_cash_flow = 120.0`, `rcf_to_debt = 0.200000`,
  `rcf_to_net_debt = 0.240000`
- `ebit_interest_coverage = 3.000000`,
  `ebitda_less_capex_to_interest = 3.000000`
- `debt_to_book_capitalization = 0.600000`,
  `return_on_tangible_assets = 0.150000`

## Binding, schema and verification checklist

- Register all new request/report structs in the owning crate schema generators,
  run `mise run gen-write && mise run gen-check`, and update
  [`parity_contract.toml`](../../../finstack-quant-py/parity_contract.toml),
  PyO3 bindings (`.pyi` stubs), and WASM exports/JS facades in the same slice.
- Scoped verification:
  - `mise run rust-lint-crate -- finstack-quant-statements`
  - `mise run rust-lint-crate -- finstack-quant-statements-analytics`
  - `mise run rust-lint-crate -- finstack-quant-models`
  - `mise run rust-test-crate -- finstack-quant-statements`
  - `mise run rust-test-crate -- finstack-quant-statements-analytics`
  - `mise run rust-test-crate -- finstack-quant-models`
  - `mise run python-build && mise run python-lint && mise run wasm-test && mise run wasm-lint`
