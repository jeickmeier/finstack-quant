# Phase 1 · Expectations investing, value-driver DCF and warranted multiples

30 December 2026 · **Proposed** · [Roadmap and shared contracts](MAUBOUSSIN-2026-12-30.md)
· [Phase 2: Accounting and capital allocation](MAUBOUSSIN-2026-12-30-PHASE2-ACCOUNTING.md)
· [Phase 3: Base rates and CBCV](MAUBOUSSIN-2026-12-30-PHASE3-ECON.md)

## Objective

Close the expectations-investing gaps in `valuations/equity` and
`statements-analytics`. Today a caller can discount cash flows and invert
`wacc`, `terminal_growth` or `exit_multiple` in
[`dcf_goal_seek`](../../../finstack-quant/statements-analytics/src/analysis/valuation/corporate/goal_seek.rs),
but cannot link terminal growth to return on new invested capital (RONIC),
separate steady-state value from PVGO, solve statement operating drivers or
Competitive Advantage Period (CAP) against market price, pass SBC dilution
securities through `DcfOptions`, or compute fundamental warranted multiples.

## Proposed public surface

| Capability | Rust | Python | WASM |
| --- | --- | --- | --- |
| SBC dilution on `DcfOptions` | `DcfOptions::dilution_securities` | `DcfOptions(dilution_securities=...)` | `DcfOptions.dilution_securities` |
| Value-driver TV | `TerminalValueSpec::ValueDriver` | `TerminalValueSpec.value_driver(...)` | `type: "value_driver"` |
| PVGO decomposition | `analysis::expectations_decomposition` | `statements_analytics.expectations_decomposition` | `statements_analytics.expectationsDecomposition` |
| Operating reverse DCF | `analysis::reverse_dcf` | `statements_analytics.reverse_dcf` | `statements_analytics.reverseDcf` |
| Market-implied CAP | `analysis::market_implied_cap` | `statements_analytics.market_implied_cap` | `statements_analytics.marketImpliedCap` |
| Market-expected ROI | `analysis::meroi` | `statements_analytics.meroi` | `statements_analytics.meroi` |
| Warranted multiples | `analysis::warranted_multiples` | `statements_analytics.warranted_multiples` | `statements_analytics.warrantedMultiples` |
| Comps multiples | `Multiple::EvNopat`, `Multiple::EvInvestedCapital` | `"ev_nopat"`, `"ev_invested_capital"` | `"ev_nopat"`, `"ev_invested_capital"` |

All names above are proposals. Exact parameter shapes use
`#[serde(deny_unknown_fields)]` and registered JSON Schemas.

## M1.1 · Treasury-stock SBC dilution plumbing on `DcfOptions`

### Gap

[`DiscountedCashFlow`](../../../finstack-quant/valuations/equity/src/dcf_equity/types.rs)
already implements exact piecewise-linear treasury-stock dilution via
`dilution_securities: Vec<DilutionSecurity>` (`name`, `quantity`,
`exercise_price`), solving `B * p + sum(Q * max(p - K, 0)) = equity_value`
without iterative drift. However,
[`DcfOptions`](../../../finstack-quant/statements-analytics/src/analysis/valuation/corporate/types.rs)
does not expose it, blocking SBC option-overhang analysis from statement DCFs.

### Specification

1. Add to `DcfOptions`:

   ```rust
   #[serde(default, skip_serializing_if = "Vec::is_empty")]
   pub dilution_securities: Vec<DilutionSecurity>,
   ```

2. Forward `.dilution_securities(options.dilution_securities.clone())` to
   `DiscountedCashFlow::builder()` in `evaluate_dcf_from_results_impl` in
   [`dcf.rs`](../../../finstack-quant/statements-analytics/src/analysis/valuation/corporate/dcf.rs).
   Validation remains owned by `DiscountedCashFlow::validate()`.
3. Preserve existing behavior when `dilution_securities` is empty (`None`
   change to basic share counts or non-diluted results).
4. Expose `DilutionSecurity` and the optional `dilution_securities` field in
   PyO3
   ([`inputs.rs`](../../../finstack-quant-py/src/bindings/statements_analytics/valuation/inputs.rs))
   and WASM
   ([`valuation.rs`](../../../finstack-quant-wasm/src/api/statements_analytics/valuation.rs)),
   confirming exact reuse of the `valuations/equity` type rather than defining
   a duplicate struct.

### Worked reference pin

Equity value USD 1,200, 10 basic shares, 2 options with strike USD 60:
solving `10p + 2(p - 60) = 1200` gives `12p = 1320`, implied price
`p = 110.0`, diluted shares `10 + 2 - 120 / 110 = 10.9090909091`, and equity
value per diluted share `USD 110.0`.

## M1.2 · Value-driver terminal value and PVGO decomposition

### Mathematical specification

Add `TerminalValueSpec::ValueDriver { stable_growth_rate: f64, ronic: f64 }`
in
[`dcf_equity/types.rs`](../../../finstack-quant/valuations/equity/src/dcf_equity/types.rs),
with `normalized_annual_nopat: Option<Money>` on `DiscountedCashFlow` and
`TerminalNopatBasis` (`Authored { amount }` | `TrailingAdditive`) on
`DcfProjection`:

$$
\text{TV}_{\text{VD}} =
\frac{\text{NOPAT}_T\,(1 + g)\left(1 - \frac{g}{\text{RONIC}}\right)}
{\text{WACC} - g}.
$$

`normalized_annual_nopat` is $\text{NOPAT}_T$, the normalized annual amount at
the terminal date, like `normalized_annual_fcff`. The code grows it by
$1 + g$ to get $\text{NOPAT}_{T+1}$, as `GordonGrowth` already does for FCFF.
Passing next year's NOPAT in this field would count one year of growth twice.

Validation rules:

- `normalized_annual_nopat` is required for `ValueDriver` and rejected for
  `GordonGrowth`, `HModel` and `ExitMultiple`; `normalized_annual_fcff` is
  mutually exclusive with `ValueDriver`.
- Require finite `wacc > 0.0`, finite `ronic > 0.0`, finite
  `stable_growth_rate > -1.0` and `stable_growth_rate < wacc`.
- When `stable_growth_rate > 0.0`, require `stable_growth_rate < ronic` so the
  steady-state reinvestment rate `b = g / RONIC` lies in `(0, 1)`. Zero
  growth yields `b = 0` and `TV = NOPAT_T / WACC`. Negative growth
  releases capital (`b < 0`) and is permitted when finite.
- Preserve the value-neutral identity: when `RONIC == WACC`,
  `TV == NOPAT_{T+1} / WACC`. For a given `NOPAT_{T+1}`, growth after year
  `T+1` adds no value at any admissible `g < WACC`.

Add `expectations_decomposition(model, results, request, spec)` (and a
standalone `expectations_decomposition_from_values` helper or single
`ExpectationsSpec` struct) decomposing value into steady-state earnings power
and Present Value of Growth Opportunities (PVGO):

$$
\text{EV} = \underbrace{\frac{\text{NOPAT}_1}{\text{WACC}}}_{\text{SSV}}
+ \text{PVGO}, \qquad
\text{PVGO}\% = \frac{\text{PVGO}}{\text{EV}}.
$$

When optional `forward_earnings` and `cost_of_equity` are supplied alongside
a target share price `market_price`, also report equity-level
`equity_steady_state_value = E_1 / k_e`, `equity_pvgo = P_0 - SSV_eq` and
`equity_pvgo_pct = equity_pvgo / P_0` (supporting Mauboussin and Callahan's
2026 *Opportunities and Expectations* paper). Return `pvgo_pct = None` with
an explicit reason when `EV <= 0` or `P_0 <= 0`; never emit `NaN` or infinite
percentages.

Keeping `expectations_decomposition` as its own call leaves existing
`CorporateValuationResult` payloads unchanged with zero overhead for callers
that do not supply forward NOPAT.

### Worked reference pins

| Case | Inputs | Expected output |
| --- | --- | --- |
| Value-creating growth | `normalized_annual_nopat = USD 96.1538461538` (`NOPAT_{T+1} = USD 100`), `WACC = 0.10`, `g = 0.04`, `RONIC = 0.20` | `b = 0.20`, `TV = USD 1,333.3333333333` |
| Value-neutral growth | `normalized_annual_nopat = USD 96.1538461538` (`NOPAT_{T+1} = USD 100`), `WACC = 0.10`, `g = 0.04`, `RONIC = 0.10` | `b = 0.40`, `TV = USD 1,000.0000000000` |
| Enterprise PVGO | `EV = USD 1,600`, `NOPAT_1 = USD 100`, `WACC = 0.10` | `SSV = USD 1,000`, `PVGO = USD 600`, `PVGO% = 0.375` |
| Equity PVGO | `P_0 = USD 80`, `E_1 = USD 5`, `k_e = 0.10` | `SSV_eq = USD 50`, `PVGO_eq = USD 30`, `PVGO_eq% = 0.375` |

## M1.3 · Operating-driver reverse DCF, MICAP and MEROI

### Gap

[`dcf_goal_seek`](../../../finstack-quant/statements-analytics/src/analysis/valuation/corporate/goal_seek.rs)
evaluates the statement model once and solves only `DcfDriver::{Wacc,
TerminalGrowth, ExitMultiple}`.
[`goal_seek`](../../../finstack-quant/statements-analytics/src/analysis/goal_seek.rs)
solves statement drivers only against statement nodes, not DCF valuation
targets.

### Specifications

1. **`reverse_dcf(model, request, spec, market)`**
   - Reuses `Evaluator::prepare`, `apply_forecast_path_shock` from
     [`scenarios/sensitivity.rs`](../../../finstack-quant/statements-analytics/src/analysis/scenarios/sensitivity.rs),
     `evaluate_dcf_from_results` and `BrentSolver`.
   - Drivers (`ReverseDcfDriver`):
     - `ForecastPath { node, mode: PathShockMode }` — uniform absolute,
       additive or multiplicative-percentage shock across forecast periods
       (for example, operating margin shift or revenue haircut).
     - `GrowthRate { node }` — replaces the decimal `rate` of a node carrying
       `ForecastSpec::GrowthPct`, rejecting nodes with another forecast method.
   - Targets: reuse `DcfTarget::{EnterpriseValue, EquityValue,
     EquityValuePerShare}`.
   - Verify the solved root with a fresh `evaluate_dcf` call. Return
     `solved_value`, `achieved_value`, `residual`, `evaluations`,
     `original_run`, `solved_run` and `valuation`. Reject unreachable brackets
     by naming target output at both endpoints.

2. **`market_implied_cap(spec)`** (MICAP)
   - Under the finite-CAP Miller–Modigliani / Mauboussin model with
     reinvestment rate `b` and constant growth `g = b * RONIC` over `T` years
     followed by `RONIC = WACC`:

     $$
     \text{EV}(T) = \frac{\text{NOPAT}_1}{\text{WACC}} +
     \sum_{t=1}^{T}
     \frac{b\,\text{NOPAT}_1(1+g)^{t-1}(\text{RONIC}-\text{WACC})}
     {\text{WACC}(1+\text{WACC})^t}.
     $$

   - Continuous closed-form extension for `T in [0, max_cap_years]`:
     - If `g != WACC`:

       $$
       \text{PVGO}(T) =
       \frac{b\,\text{NOPAT}_1(\text{RONIC}-\text{WACC})}
       {\text{WACC}(\text{WACC}-g)}
       \left[1 - \left(\frac{1+g}{1+\text{WACC}}\right)^T\right].
       $$

     - If `g == WACC`:

       $$
       \text{PVGO}(T) = T \cdot
       \frac{b\,\text{NOPAT}_1(\text{RONIC}-\text{WACC})}
       {\text{WACC}(1+\text{WACC})}.
       $$

   - Solve for `T` using the closed form when monotonic and verify via
     `EV(T) - target_ev`. Handle outcomes explicitly with a status enum:
     `Solved { cap_years }`, `NegativePvgo`, `Unreachable { ev_at_zero,
     ev_at_max }` (for example when `RONIC <= WACC` and `PVGO > 0`).

3. **`meroi(spec)`** (Market-Expected Return on Investment)
   - Given `target_ev`, `nopat_1`, `wacc`, `reinvestment_rate` `b`, and
     horizon `cap_years`, solve for the implied return on incremental
     investment `RONIC*` such that `EV(RONIC*) == target_ev` (with
     `g = b * RONIC*` coupled by default, or fixed `g` toggle for the
     decoupled sensitivity check). Verify residual with a fresh forward
     evaluation.

### Worked reference pins

With `NOPAT_1 = USD 100`, `WACC = 0.10`, `b = 0.40`, `RONIC = 0.20`
(`g = 0.08`) and `T = 10` years:

- Explicit 10-year DCF with value-neutral terminal value
  `NOPAT_11 / WACC` gives `EV = USD 1,335.2819098396`.
- `SSV = USD 1,000.0000000000`, `PVGO = USD 335.2819098396`,
  `PVGO% = 0.2510944748`.
- `market_implied_cap` at `target_ev = USD 1,335.2819098396` returns
  `cap_years = 10.0000000000`.
- `meroi` at the same `target_ev` and `cap_years = 10.0` recovers
  `RONIC* = 0.2000000000`.

## M1.4 · Fundamental warranted multiples and comps extensions

### Specification

1. Extend `Multiple` in
   [`comps/types.rs`](../../../finstack-quant/statements-analytics/src/analysis/comps/types.rs)
   and
   [`comps/multiples.rs`](../../../finstack-quant/statements-analytics/src/analysis/comps/multiples.rs)
   with:
   - `Multiple::EvNopat` (wire form `"ev_nopat"`)
   - `Multiple::EvInvestedCapital` (wire form `"ev_invested_capital"`)
2. Add optional canonical fields `nopat: Option<f64>` and
   `invested_capital: Option<f64>` to `CompanyMetrics` and register them in
   `company_metric_accessors!`.
3. Add `warranted_multiples(spec)` under `analysis::comps::warranted` taking
   `WarrantedMultipleSpec { wacc, ronic, growth, cap_years: Option<f64>,
   tax_rate: Option<f64>, da_to_ebitda: Option<f64>, roic: Option<f64>,
   cost_of_equity: Option<f64>, roe: Option<f64> }`:
   - Infinite horizon (`cap_years: None`, requires `growth < wacc`):

     $$
     \frac{\text{EV}}{\text{NOPAT}_1} = \frac{1 - g/\text{RONIC}}{\text{WACC}-g},
     \qquad
     \frac{\text{EV}}{\text{EBITDA}_1} = (1 - t)(1 - d)
     \frac{\text{EV}}{\text{NOPAT}_1},
     \qquad
     \frac{\text{EV}}{\text{IC}_0} = \text{ROIC}_1 \cdot
     \frac{\text{EV}}{\text{NOPAT}_1},
     $$

     where `t = tax_rate` and `d = da_to_ebitda`. When `cost_of_equity` and
     `roe` are present, compute `pe = (1 - g / roe) / (cost_of_equity - g)`.
   - Finite CAP (`cap_years: Some(T)`): evaluate the closed-form
     Miller–Modigliani multiple `EV(T) / NOPAT_1` from M1.3 (valid even when
     `g >= wacc`).
   - Always return `steady_state_ev_nopat = 1 / wacc`, `reinvestment_rate`,
     `pvgo_share` and `ev_nopat`; optional fields stay `None` when their
     inputs are omitted.

### Worked reference pins

| Regime | Inputs | Expected multiples |
| --- | --- | --- |
| Infinite horizon | `WACC = 0.10`, `g = 0.04`, `RONIC = 0.20`, `t = 0.25`, `d = 0.20` | `EV/NOPAT_1 = 13.3333333333x`, `EV/EBITDA_1 = 8.0000000000x` |
| Finite CAP | `WACC = 0.10`, `b = 0.40`, `RONIC = 0.20`, `g = 0.08`, `T = 10` | `EV/NOPAT_1 = 13.3528190984x`, `PVGO% = 0.2510944748` |

## File-level implementation plan

| Layer | Files |
| --- | --- |
| `valuations/equity` | `src/dcf_equity/types.rs`, `src/dcf_equity/pricer.rs`, `src/dcf_equity/tests.rs` |
| `statements-analytics` | `src/analysis/valuation/corporate/{types,dcf,goal_seek,sensitivity}.rs`, new `expectations.rs`, `src/analysis/comps/{types,multiples}.rs`, new `warranted.rs`, `src/analysis/mod.rs`, `src/schema/{valuation,analysis,registry}.rs` |
| Python bindings | `finstack-quant-py/src/bindings/statements_analytics/valuation/{inputs,goal_seek,mod}.rs`, `comps/`, matching `.pyi` stub fragments |
| WASM bindings | `finstack-quant-wasm/src/api/statements_analytics/{valuation,comps}.rs`, `exports/statements_analytics.js` |
| Parity & docs | `finstack-quant-py/parity_contract.toml`, `docs/REFERENCES.md` |

## Exit criteria

- Every pin above passes in Rust unit/integration tests and Python/WASM
  behavioral parity checks within declared tolerances.
- Invalid inputs (`g >= RONIC` when `g > 0`, `g >= WACC` on infinite horizon,
  mutually exclusive `normalized_annual_fcff` + `normalized_annual_nopat`,
  unreachable reverse-DCF brackets) fail with contextual errors naming the
  violated bound.
- `mise run rust-lint-crate -- finstack-quant-valuations-equity`,
  `mise run rust-lint-crate -- finstack-quant-statements-analytics`,
  corresponding `mise run rust-test-crate`, `mise run gen-write && mise run
  gen-check`, `mise run python-build`, focused `mise run python-test-file`,
  `mise run python-lint`, `mise run wasm-test` and `mise run slice-gate` all
  pass.
