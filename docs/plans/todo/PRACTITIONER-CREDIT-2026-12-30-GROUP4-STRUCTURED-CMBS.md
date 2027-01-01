# Group 4 · Structured-credit rating grid and CRE/CMBS proceeds sizing

30 December 2026 · **Proposed** · [Roadmap and shared contracts](PRACTITIONER-CREDIT-2026-12-30.md)
· [Group 1: Valuation and forensic](PRACTITIONER-CREDIT-2026-12-30-GROUP1-VALUATION-FORENSIC.md)
· [Group 2: Scorecards](PRACTITIONER-CREDIT-2026-12-30-GROUP2-SCORECARDS.md)
· [Group 3: Notching and distressed](PRACTITIONER-CREDIT-2026-12-30-GROUP3-CREDIT-NOTCHING-DISTRESSED.md)
· [Group 5: Portfolio and tail risk](PRACTITIONER-CREDIT-2026-12-30-GROUP5-PORTFOLIO-QUANT-TAIL.md)
· [Group 6: Leveraged credit and distressed](PRACTITIONER-CREDIT-2026-12-30-GROUP6-LEVERAGED-CREDIT-DISTRESSED.md)

## Objective

Extend `valuations/structured-credit` and `statements-analytics/src/templates/real_estate`
with generic portfolio-credit rating diagnostics (two-tier risk-weighted
log-HHI diversity, timing × rate cashflow EL/TL grids and deterministic
covenant-stress pool synthesis) plus CRE underwriting metrics and CMBS
proceeds-tranching / pooling-CE engines.

All rating multipliers, idealized loss surfaces, default-timing curves, LTV
threshold grids and pooling credit schedules are strictly **caller-supplied**;
no proprietary agency tables are bundled.

## Proposed public surface

| Capability | Rust | Python | WASM |
| --- | --- | --- | --- |
| Risk-weighted log-HHI diversity | `AssetPool::risk_weighted_diversity` | `AssetPool.risk_weighted_diversity` | `structured_credit.riskWeightedDiversity` |
| Rating-scenario EL/TL grid | `tranche_rating_scenario_grid` | `structured_credit.tranche_rating_scenario_grid` | `structured_credit.trancheRatingScenarioGrid` |
| Stress-pool synthesizer | `synthesize_stress_pool` | `structured_credit.synthesize_stress_pool` | `structured_credit.synthesizeStressPool` |
| CRE underwriting metrics | `templates::real_estate::cre_underwriting_summary` | `statements_analytics.cre_underwriting_summary` | `statements_analytics.creUnderwritingSummary` |
| CMBS proceeds sizing | `cmbs_proceeds_sizing` | `structured_credit.cmbs_proceeds_sizing` | `structured_credit.cmbsProceedsSizing` |

All names above are proposals. Every inbound wire struct uses
`#[serde(deny_unknown_fields)]` and `schemars::JsonSchema`.

## G4.1 · Two-tier risk-weighted log-HHI diversity and rating multipliers

### Gap

[`pool/analytics.rs`](../../../finstack-quant/valuations/structured-credit/src/structured_credit/types/pool/analytics.rs)
computes only a single-level balance-weighted inverse-HHI
`AssetPool::diversity_score()`. Modern structured-credit portfolio models
weight concentration by **risk exposure** (`Notional * PD`), distinguish sector
vs. intra-sector obligor concentration, and log-normalize HHI onto `[0, 1]`.

### Specification

Add `risk_weighted_diversity(&self, spec: &RiskDiversitySpec)` alongside
`diversity_score()` (preserving HHI conventions with Mauboussin `M3.4`
`market_concentration`):

1. **Exposure weights:** `e_i = balance_i * pd_i` over performing assets (PDs
   supplied per asset or via caller-supplied rating -> PD map). Reject zero
   total risk exposure with `None`.
2. **Two-tier HHI and log-normalized diversity:**
   - Primary (sector) HHI: `HHI_sector = sum_s (E_s / E_total)^2`
   - Intra-sector (obligor) HHI: `HHI_obligor_s = sum_{i in s} (e_i / E_s)^2`
   - Log-compressed normalized diversity score (clamped to `[0, 1]`):

     $$
     \text{Div} = 1 - \frac{\log_{10}(\text{HHI}) - \log_{10}(\text{HHI}_{\min})}
     {\log_{10}(\text{HHI}_{\max}) - \log_{10}(\text{HHI}_{\min})}.
     $$

     Require `0 < hhi_min < hhi_max <= 1.0`.
3. **Effective tenor and rating multipliers:** Compute duration-adjusted
   effective tenor `T_eff = reinvestment_years^alpha + wal^beta` and apply a
   caller-supplied rating-multiplier surface `RM(pd, target_rating)` haircut
   by diversity weights.

### Worked reference pin

- `HHI = 0.25`, `HHI_min = 0.05`, `HHI_max = 1.0`:
  `Div = 1 - (log10(0.25) - log10(0.05)) / (0 - log10(0.05)) = 0.4627564263`.
- `reinvestment_years = 4.0`, `alpha = 0.6`, `wal = 5.0`, `beta = 0.8`:
  `T_eff = 4^0.6 + 5^0.8 = 5.9212950284`.

## G4.2 · Rating-scenario cashflow grid and EL vs. TL rating test

### Gap

[`tranche_scenario_table`](../../../finstack-quant/valuations/structured-credit/src/structured_credit/metrics/scenario.rs)
sweeps flat constant `CPR x CDR x Severity` and reports `price`, `wal` and
principal `writedown`. Rating cashflow runs sweep **time-varying default
timing vectors × interest-rate curve vectors** and compare tranche Expected
Loss (EL) against rating-target Threshold Loss (TL).

### Specification

Add `tranche_rating_scenario_grid(deal, market, as_of, spec)` after
[SC-S4.2](STRUCTURED-CREDIT-DESK-2026-12-30-PRIORITY4-DESK-WORKFLOWS.md).
Reuse its capped, ordered scenario execution and one projection per deal
and cell. Keep rating-specific axes and loss criteria in this caller.

1. **Grid axes (caller-supplied, capped against combinatorial explosion):**
   - `default_timing_vectors`: named annual/period default-distribution vectors
     (such as front/middle/back/even curves keyed to collateral WAL);
   - `rate_scenarios`: named discount/forward curve overrides (forward, flat,
     rising, falling);
   - `recovery_overrides`: rating-tiered recovery rate and lag schedules plus
     optional first-period interest and long-dated asset haircuts.
2. **Tranche Expected Loss per scenario:**

   $$
   \text{EL}_s = \frac{\text{Unpaid Principal}_s + \text{Unpaid Interest}_s}
   {\text{Total Principal Due}_s + \text{Total Interest Due}_s}.
   $$

   Aggregate mean and worst EL across scenarios (plus per-cell diagnostics via
   `to_table()`).
3. **Threshold Loss (TL) and passing rating:** Look up `TL(rating, wal_0)` on
   a caller-supplied `(rating, 0%-default WAL)` idealized loss surface with
   linear or log-linear WAL interpolation. Compute
   `el_cushion = tl - mean_el` (or `worst_el`, configurable) and report the
   highest rating level where `el <= tl`.

### Worked reference pin

`Unpaid Principal = USD 2.0`, `Unpaid Interest = USD 0.5`, `Total Due = USD 100.0`,
`TL = 0.04`: `EL = 0.025000`, `el_cushion = 0.015000` (pass).

## G4.3 · Deterministic covenant-stress collateral-pool synthesizer

**Deferred** until a caller asks for it. The
[delivery sequence](PRACTITIONER-CREDIT-2026-12-30.md#delivery-sequence) lists what starts first.

### Specification

Add `synthesize_stress_pool(spec)` returning a reproducible worst-case
covenant-compliant `AssetPool` from indenture limits:

- `target_par` (`Money`), `currency`, `reinvestment_end_date`,
  `maturity_extension_years`;
- Collateral-quality bounds: `max_warf`, `min_was_bp`, `min_warr`,
  `max_ccc_pct`, `max_obligor_pct`, `max_industry_pct`;
- Allowed rating/industry buckets with caller-supplied rating factors and
  recovery rates.

Specify a numerical linear objective and deterministic tie rule before
implementation. Use the workspace's [good_lp with microlp](../../../finstack-quant/portfolio/Cargo.toml#L32)
directly in the structured-credit owner. Keep the portfolio crate out of
the dependency graph. Verify residuals and every bound in production,
including on rounded pool amounts. Distinguish infeasibility from solver
failure. Require independent small cases with a binding optimum, tied
vertices and an infeasible pool.

## G4.4 · CRE underwriting and credit-metric layer

### Gap

[`templates/real_estate/mod.rs`](../../../finstack-quant/statements-analytics/src/templates/real_estate/mod.rs)
explicitly notes it generates gross-lease NOI/NCF schedules without cap-rate
value, Debt Yield, LTV or Term/Maturity DSCR helpers.

### Specification

Add `cre_underwriting_summary(spec)` in
`statements-analytics/src/templates/real_estate/`:

- **Underwritten NCF (`ncf_uw`):** Apply auditable line-item haircuts to
  issuer NCF (vacancy floor, management fee, replacement/TI-LC reserves) and
  emit a reconciliation bridge.
- **Direct-cap value:** `value_uw = ncf_uw / stressed_cap_rate` (reject
  `stressed_cap_rate <= 0.0`).
- **Credit metrics:**
  - `ltv = loan_balance / value_uw`
  - `debt_yield = ncf_uw / loan_balance`
  - `term_dscr`: `ncf_uw / term_debt_service`, where floating-rate debt
    service uses `loan_balance * min(cap_strike + margin, refi_constant)` (plus
    scheduled amortization if applicable);
  - `maturity_dscr`: `ncf_uw / (balloon_balance * refi_constant)`.

### Worked reference pin

`ncf_uw = USD 10,000,000`, `stressed_cap_rate = 0.08`,
`loan_balance = USD 75,000,000`, `refi_constant = 0.095`:

- `value_uw = USD 125,000,000.00`
- `ltv = 0.600000`
- `debt_yield = 0.133333`
- `maturity_dscr = 1.403509`

## G4.5 · Generic CMBS/CRE proceeds-tranching and pooling-CE engine

### Specification

Add `cmbs_proceeds_sizing(spec)` in `valuations/structured-credit` (reusing
`RealEstatePropertyType` from
[`real_estate/types.rs`](../../../finstack-quant/valuations/equity/src/real_estate/types.rs)
or a shared property-type enum):

1. **Baseline LTV threshold grid:** Caller-supplied
   `Rating Tier x Property Type -> base_ltv`.
2. **Bounded additive threshold adjustments** (every rule capped independently
   and in aggregate):
   - **Asset quality score adjustment:** uniform or tiered across IG vs. BIG
     rating bands;
   - **Scheduled amortization credit:** `alpha * (ltv_initial - ltv_maturity)`
     (non-negative, capped);
   - **Multi-dimension inverse-Herfindahl diversity credits:** for each
     dimension (property count, property type, MSA/geography), compute
     `eff_n = 1 / sum(w_i^2)` and map through a caller-supplied schedule with
     per-dimension and total caps;
   - **Additional-indebtedness penalty matrix:**
     `DebtLayer x TotalLeverageTier -> penalty` (taking the worst/maximum
     penalty across mezzanine, B-note and preferred equity layers).
3. **DSCR floor curtailment:** Compare each tranche's implied Term and
   Maturity DSCR against caller-supplied property-type floors and curtail
   ratable proceeds when breached.
4. **Multi-loan pooling CE reduction:** Aggregate loan-level ratable proceeds
   into base Credit Enhancement (`CE_base`), then subtract concave Herfindahl
   pooling credits (property count, type, sponsor, geography) interpolated
   monotonically by tranche seniority/thickness (maximum at top class, zero at
   most junior/rake classes).

### Worked reference pins

- **Inverse-Herfindahl diversity:** 2 properties with weights `0.60` and `0.40`
  → `eff_n = 1 / (0.36 + 0.16) = 1.9230769231`.
- **SASB threshold stack:** `base_ltv = 0.60`, quality `+0.02`, amortization
  `0.50 * (0.60 - 0.54) = +0.03`, diversity `+0.015`, additional debt `-0.025`
  → `adjusted_ltv = 0.640000`.

## Binding, schema and verification checklist

- Register all new request/report structs in `valuations/structured-credit`
  and `statements-analytics` schema generators; run
  `mise run gen-write && mise run gen-check`.
- Update [`parity_contract.toml`](../../../finstack-quant-py/parity_contract.toml),
  PyO3 wrappers (`.pyi` stubs) and WASM exports/JS facades in the same slice.
- Scoped verification:
  - `mise run rust-lint-crate -- finstack-quant-valuations-structured-credit`
  - `mise run rust-lint-crate -- finstack-quant-statements-analytics`
  - `mise run rust-test-crate -- finstack-quant-valuations-structured-credit`
  - `mise run rust-test-crate -- finstack-quant-statements-analytics`
  - `mise run python-build && mise run python-lint && mise run wasm-test && mise run wasm-lint`
