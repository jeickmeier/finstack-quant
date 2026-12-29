# Valuations and bindings review, 29 December 2026

Scope follows the [remainder plan](VALUATIONS-BINDINGS-REMAINDER.md)
and the [financial follow-up register](../../decisions/financial/FOLLOW_UPS.md).
The conclusions below apply to the named cases. They do not qualify an entire
pricing model or change a financial convention.

## Confirmed changes

- [Historical risk](../../decisions/financial/valuations-framework/historical-risk.md).
  [MarketHistory](../../../finstack-quant/valuations/core/src/metrics/risk/market_history.rs)
  consumes all supplied scenarios with equal weight. Removed the unused
  window from construction, serialization, schemas, examples and both hosts.
  [Python](../../../finstack-quant-py/tests/test_valuations_results_pricing.py)
  and [WASM](../../../finstack-quant-wasm/tests/facade/valuations_instruments.test.mjs)
  reject a separate window on restoration or replay.
- [Metric orchestration, item 6](../../decisions/financial/valuations-framework/metric-orchestration.md).
  A non-finite measure could reach JSON as null.
  [ValuationResult](../../../finstack-quant/valuations/core/src/results/valuation_result.rs)
  owns the two maps. Single writes, replacement, restoration and registry
  batches go through the finite-value check. Replacing or deleting a measure
  removes its old convention. Model diagnostics retain precedence over
  requested metrics. [Restoration tests](../../../finstack-quant/valuations/tests/integration/serialization/result_roundtrip.rs)
  cover NaN, both infinities, a rejected overwrite and orphan conventions.
  [Portfolio aggregation, items 3–4](../../decisions/financial/portfolio-execution/10-metric-aggregation-and-reporting.md)
  requires invalid inputs to fail. The [aggregator](../../../finstack-quant/portfolio/src/metrics.rs)
  no longer reports skipped non-finite observations. It still distinguishes
  degraded positions, inapplicable requests and partial totals.
- [Cashflow export, item 10](../../decisions/financial/valuations-framework/cashflow-export.md).
  [Standalone export](../../../finstack-quant/valuations/core/src/instruments/cashflow_export.rs)
  propagates failure. Optional explanations preserve the price with an
  unavailable reason outside the row budget. Success gives the row count
  before truncation, including recovery intervals.
  [Cashflow tests](../../../finstack-quant/valuations/tests/core/cashflow_export.rs)
  exercise reconciled rows, zero entry caps, credit-risk revolvers and
  exercise-contingent cashflows.
- [Coverage and cures](../../decisions/financial/valuations-structured-credit/12-coverage-and-cures.md)
  and [borrowing base](../../decisions/financial/valuations-structured-credit/19-borrowing-base-facility.md).
  The binding already carried borrowing-base terms. Clarified percentage
  points versus decimal advance rates and added a
  [typed round trip](../../../finstack-quant-py/tests/test_typed_structured_credit_specs.py).

## Reproduction and reconciliation

| Owner | Disposition and production evidence |
| --- | --- |
| [Rate risk](../../decisions/financial/valuations-framework/finite-difference-rates.md) and [credit risk](../../decisions/financial/valuations-framework/credit-sensitivities.md) | [DV01 tests](../../../finstack-quant/valuations/tests/core/dv01.rs) cover missing projection with a valid discount curve, shared IDs and valuation-date anchoring. [CDS tests](../../../finstack-quant/valuations/tests/instruments/cds/test_cds_metrics.rs) exercise hazard replay and distinct off-grid CS01 pillars. [Bond tests](../../../finstack-quant/valuations/tests/instruments/bond/metrics/credit_quote_risk.rs) cover quoted OAS and hazard replay. Retain the separate quote and direct-curve routes. |
| [Payment boundaries](../../decisions/financial/valuations-framework/carry-theta-breakeven.md) and [CDS legs](../../decisions/financial/models-and-valuations-credit/12-cds-legs.md) | [Boundary tests](../../../finstack-quant/valuations/tests/valuations/payment_boundaries.rs) apply product elections to holder PV and period cash, including upfront and coupons. [Clean upfront](../../../finstack-quant/valuations/tests/instruments/cds/test_cds_market_validation.rs) changes net value without rewriting the legs. |
| [Overnight projection](../../decisions/financial/valuations-framework/overnight-projection.md) | [SOFR accrual](../../../finstack-quant/valuations/rates/tests/irs/integration/overnight.rs) covers Good Friday on both legs. [Fixing controls](../../../finstack-quant/valuations/rates/tests/irs/validation/ois_p3_regressions.rs) distinguish required preceding observations from first-business-day projection. |
| [Basket NAV](../../decisions/financial/valuations-equity-and-composition/22-basket-nav-and-risk.md) and [composites](../../decisions/financial/valuations-equity-and-composition/24-composite-valuation-history.md) | [Basket tests](../../../finstack-quant/valuations/tests/instruments/basket/test_basket_comprehensive.rs) retain separate marks for repeated tickers, charge elected accrual once, check one-percent moves and reject unfunded single-weight reallocations. [Composite tests](../../../finstack-quant/valuations/src/instruments/composite/tests.rs) cover reporting FX dependencies and rejection of non-additive parent metrics. |
| [Option sensitivities](../../decisions/financial/valuations-framework/option-sensitivities.md), [FX delta](../../decisions/financial/valuations-fx-and-exotics/fx-vanilla-delta.md) and [money precision](../../decisions/financial/core-conventions/012-money-decimal-precision.md) | [Finite differences](../../../finstack-quant/valuations/tests/core/fd_greeks.rs) preserve sub-cent exposure. Model Money conversion preserves sub-cent amounts. [FX pricing](../../../finstack-quant/valuations/fx/src/fx_option/pricer.rs) tests booked dates, local rho and live zero volatility. [Greek tests](../../../finstack-quant/valuations/fx/tests/fx_option/test_greeks.rs) reject a live option with zero 30/360 time. |
| [Historical risk](../../decisions/financial/valuations-framework/historical-risk.md) and [cross-factor risk](../../decisions/financial/valuations-framework/cross-factor-risk.md) | [Taylor tests](../../../finstack-quant/valuations/tests/core/var_calculator.rs) distinguish scenario grids and nonstandard tenors. [Historical discount shocks](../../../finstack-quant/valuations/tests/core/hvar.rs) require a policy for unchanged credit quotes. [Grid risk](../../../finstack-quant/valuations/core/src/market/volatility.rs) explicitly rejects cube and FX delta sources even with a like-named grid. |
| [Serialized contracts](../../decisions/standards/0012-serialized-contracts.md) and [host parity](../../decisions/standards/0005-python-wasm-parity.md) | Both [pricing paths](../../../finstack-quant-wasm/tests/facade/valuations_instruments.test.mjs) reject excessive JSON depth through the [bounded market loader](../../../finstack-quant-wasm/src/api/core/market_context.rs). The [ledger](../../../finstack-quant-py/parity_contract.toml) already maps tranche priority, non-deferrability, lender cashflows, net proceeds and tranche total size. Generated wire fields cover the history and portfolio changes. |

## Verification on 29 December

- The workspace Rust suite passed 19,268 tests with 204 skipped.
  Workspace lint, benchmark compilation and generated artifact checks passed.
- The WASM suite passed 247 Rust tests, 2,246 facade tests and the
  TypeScript declaration checks.
- The focused Python run passed 1,907 tests including runtime docs and
  parity. The full fast suite passed 9,231 tests. Ten notebook-runner
  tests failed because the sandbox denied kernel IPC socket binding.
  The same restriction blocked the standard notebook run. The three
  changed notebooks ran directly in IPython with inline plotting and
  empty stderr.
- Both `mise run slice-gate` and `mise run all` stopped at the dependency
  audit. The default Cargo advisory
  directory is read-only. With a writable copy, Cargo Deny passed but
  the OSV scanner could not resolve `api.osv.dev`.
