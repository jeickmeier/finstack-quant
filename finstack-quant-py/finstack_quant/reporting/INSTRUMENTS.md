# Instrument chart coverage

Use this table to choose an input for a chart. It records a run of the 79
[reference pricing cases](../../../finstack-quant/valuations/tests/instruments/pricing-cases.json)
against the [standard metric registry](../../../finstack-quant/valuations/tests/data/registry_snapshot.json).
It describes these inputs and models. A different trade, pricing model, market
history or override can produce a different set of results.

## Choosing the result

- [Valuation metrics](../../examples/notebooks/02_pricing/instrument_metrics.ipynb).
  Use `metric_comparison([result])` for present value. Give it an exact metric
  key for a reported measure. Inspect `result.metric_units()` first.
  For a sensitivity slice, pass a series of marks and `metric=` to
  `price_profile`. Use `metric_grid` for two independent scenario axes.
- [Priced cashflows](../../examples/notebooks/02_pricing/payment_diagnostics.ipynb).
  Use `instrument_cashflows` and select one settlement currency in
  `cashflow_profile`, `cashflow_ladder` or `cashflow_buckets`. For reporting
  currency PV, use the [leg reconciliation example](../../examples/notebooks/02_pricing/rates_diagnostics.ipynb).
  Event rows include noncash changes. Only settlement rows represent cash.
- [Net schedules](../../examples/notebooks/09_reporting/portfolio_and_risk.ipynb).
  Use `aggregate_full_cashflows` on one position and pass the result to
  `portfolio_cashflows`. This shows dated amounts by currency without
  per-payment discount factors or PV.
- [Exercise and continuation](../../examples/notebooks/02_pricing/option_diagnostics.ipynb).
  A contingent payoff may have no deterministic payment schedule. For models
  supporting capture, request the tree or [simulated states and events](../../examples/notebooks/02_pricing/model_dynamics.ipynb)
  during pricing. Retained paths only describe the sample that was captured.

- [Spot and rate ladders](../../examples/notebooks/02_pricing/risk_ladders.ipynb).
  Call `risk_ladder` once and pass the same table to `gamma_ladder`,
  `delta_ladder` and `pnl_ladder`. Start each reprice from the original
  position and market. The callback chooses the risk factor.
- [Credit spread risk](../../examples/notebooks/02_pricing/credit_spread_risk.ipynb).
  Use `cs01` for the signed parallel change and `bucketed_cs01` for tenor
  sensitivity. A single spread contribution is not a tenor curve.
- [Bond OAS](../../examples/notebooks/02_pricing/bond_oas_tree.ipynb).
  Solve for the spread, reprice on the same tree with that spread fixed
  and reconcile the root to the dirty settlement value. Inspect the
  call decision with `pricing_tree` and `exercise_values`.

## Metric coverage

**All 217 metric IDs returned and plotted at least once.** The type-level
registry lists measures for different trades, markets and models. One
configuration cannot produce every measure on that menu. For example, the
same coupon cannot be fixed for the reference bond and floating for a
discount margin calculation.

| Test | Pairs | How to read the result |
|---|---:|---|
| Reference | 1,210 / 1,563 (77.4%) | Each metric requested separately with the case’s model, market, history and overrides. All 79 PVs and every returned value matched the chart. |
| With variants | 1,516 / 1,563 (97.0%) | Union of the reference run and successful direct requests on supplemental examples. A pair counts once, even when several models returned it. |
| Companion output only | 2 | The composite emits `theta_period_days` with `theta`. The CDS option emits the carry horizon with `carry_total`. The latter is unsuitable for rescaling option theta. Both are excluded from direct coverage. |
| No value demonstrated | 45 | See the remaining gaps below. No missing value was converted to zero. |

The earlier 1,175 / 1,562 result used pre-closing valuation dates without
settlement instructions on two CLO examples. Both now settle at contractual
closing on 1 January 2024. Both original PVs were preserved. The updated
run also includes the corrected standalone note metrics and a new credit
index swap CS01. Seventeen reference values had an unknown unit. Supply
a verified common unit before comparing such results.

### What changed in the supplemental runs

- **154 additional risk results.** A five-observation synthetic history
  exercised equity, FX and rate shocks, freezing calibrated hazard intensities
  on rate moves. It produced 153 additional historical VaR or expected
  shortfall values. Eighteen were flat, including cases where a shock missed
  an embedded input. These are interface checks. Economic risk estimates
  need representative history and relevant factors. The remaining result
  was stochastic CLO loss shortfall, distinct from historical mark-to-market
  shortfall.
- **65 breakevens.** Select a linear target with a nonzero sensitivity
  such as yield, spread, implied volatility or tranche correlation. Some
  cases also needed observed barrier state, a projection curve or a different
  horizon. The CDS tranche used a one-year roll to maturity. Many results
  flagged an incomplete carry split. Check `carry_decomposition_degenerate`
  and the target’s units before interpreting the number.
- **87 other results.** These used inputs such as quotes, model choices,
  collateral prices, reset history and financing. Examples include corporate
  credit curves for issuer risk, floating-rate terms for discount margin,
  cards and CMBS for sector metrics, a single-period caplet for implied
  volatility and a fund date after capital calls for LP IRR. Some experiments
  used model-derived prices, illustrative par quotes or a proxy issuer
  curve. They demonstrate availability and may change PV.

### Remaining gaps

These 45 requests across 18 types did not produce a value in the tests.
They are separate from the two companion outputs above.

| Pairs | Measures and next step |
|---:|---|
| 14 | `breakeven` on agency TBA, basket, bond future, commodity future, composite, DCF, equity, equity total return future, FX future, FX spot, NDF, private fund, unlevered property and volatility index future. Check carry and whether the target has a nonzero sensitivity. A spot position may need an explicit price target. |
| 15 | All five carry IDs on TBA, bond future and composite. The first two hit standalone schedule restrictions, including a cash-settled bond future. A composite needs an explicit aggregation basis. |
| 10 | TBA lacks all four theta IDs. The cap/floor, CDS option and composite lack `theta_carry` and `theta_roll_down`. These need settlement or product-specific decomposition support. |
| 2 | Composite `hvar` and `expected_shortfall` reject legwise addition. Reprice the combined position with `calculate_var` for portfolio risk. |
| 2 | Asset-backed facility `hazard01` and `bucketed_hazard01` have no declared credit curve dependency. Supplying a curve alone has no effect. |
| 2 | Range accrual `vanna` and `volga` lack an expiry in the finite-difference calculation. Define the correct observation horizon before using these Greeks. |

A useful target for full coverage is every **applicable** pair with explicit
prerequisites and a verified unit. Keep unavailable results visible, document
inapplicable cases, and fix the supported calculations that currently fail.

## Reading the instrument tables

**Cashflows** shows the most detailed reference schedule. Priced rows were
available for 25 cases and a further nine supplied net schedules only.
“No events” means neither output was present. Product-specific examples
also cover projected draws, fund flows, property income and waterfalls.

**Risk panels** lists parallel CS01, tenor DV01 and volatility grids from
the reference run. “CS01 + tenors” includes both parallel and bucketed
results. A calibrated corporate bond can also return tenor CS01. The
Treasury case has only parallel spread risk. The credit-index TRS uses a
separate spread duration. The CLO tenor bars allocate projected cashflow
risk. These conventions are not interchangeable.

**Gamma ladder** names one tested coordinate per instrument. Every case
returned PV, P&L, delta and gamma at zero and ±5, ±10, ±25 and ±50.
Percentage shocks are relative to the original spot or quote. Basis-point
shocks are additive. Local curvature uses a separate central step of 0.1
percentage point or 1 bp. An embedded quote or discount assumption is
varied by rebuilding the terms. For path-dependent contracts, preserve
initial fixings and use the same random draws at every shock.

1. The convertible is callable at par on the valuation date. Its standard
   grid was flat. A separate stress first moved PV at +500 bp.
2. The variance swap spot grid required a 0.01 percentage point local step
   to keep forward variance valid. Rate shocks also worked.
3. The forward-starting equity TRS had flat spot exposure on this case.
   Its financing curves moved PV. A flat ladder can be informative.

The stored Hull–White Monte Carlo PVs for `callable_range_accrual`,
`snowball` and `tarn` differed from current marks. All three were within
the current 95% simulation intervals. The charts use live engine values.
See the [metric reference](../../../docs/INSTRUMENT_METRICS.md) for the
exact IDs and the [chart index](README.md#chart-index) for examples.

## Rates and inflation

| Instrument | Reference | With variants | Cashflows | Risk panels | Gamma ladder |
|---|---:|---:|---|---|---|
| `deposit` | 17/20 | 20/20 | Priced · USD | DV01 | Rates · bp |
| `forward_rate_agreement` | 14/17 | 17/17 | Priced · USD | DV01 | Rates · bp |
| `interest_rate_swap` | 18/21 | 21/21 | Priced · USD | DV01 | Rates · bp |
| `basis_swap` | 17/20 | 20/20 | Priced · USD | DV01 | Rates · bp |
| `xccy_swap` | 14/17 | 17/17 | Priced · EUR, USD | DV01 | FX · % |
| `interest_rate_future` | 14/17 | 17/17 | No events | DV01 | Rates · bp |
| `interest_rate_future_option` | 13/16 | 16/16 | No events | — | Futures rate · bp |
| `cap_floor` | 14/21 | 19/21 | No events | DV01 | Rates · bp |
| `swaption` | 15/20 | 20/20 | No events | DV01 | Rates · bp |
| `bermudan_swaption` | 14/17 | 17/17 | No events | — | Rates · bp |
| `cms_swap` | 12/15 | 15/15 | Net · USD | DV01 | Rates · bp |
| `cms_option` | 17/20 | 20/20 | No events | DV01 | Rates · bp |
| `cms_spread_option` | 11/14 | 14/14 | No events | DV01 | Rates · bp |
| `inflation_swap` | 16/19 | 19/19 | Priced · USD | DV01 | Inflation · bp |
| `yoy_inflation_swap` | 14/17 | 17/17 | Priced · USD | DV01 | Inflation · bp |
| `inflation_cap_floor` | 14/17 | 17/17 | No events | DV01 | Inflation · bp |
| `inflation_linked_bond` | 14/20 | 20/20 | Priced · USD | DV01 | Inflation · bp |

## Bonds, loans and financing

| Instrument | Reference | With variants | Cashflows | Risk panels | Gamma ladder |
|---|---:|---:|---|---|---|
| `bond` | 40/48 | 48/48 | Priced · USD | CS01, DV01 | Rates · bp |
| `bond_future` | 8/16 | 10/16 | Physical delivery | DV01 | Rates · bp |
| `convertible_bond` | 29/34 | 34/34 | Net · USD | CS01 + tenors, DV01 | Rates · bp¹ |
| `term_loan` | 23/30 | 30/30 | Priced · USD | CS01 + tenors, DV01 | Rates · bp |
| `revolving_credit` | 23/33 | 33/33 | Priced · USD | CS01 + tenors, DV01 | Rates · bp |
| `repo` | 17/23 | 23/23 | Priced · USD | DV01 | Rates · bp |
| `trs_fixed_income_index` | 15/18 | 18/18 | Priced · USD | CS01, DV01 | Rates · bp |

## Credit derivatives

| Instrument | Reference | With variants | Cashflows | Risk panels | Gamma ladder |
|---|---:|---:|---|---|---|
| `credit_default_swap` | 24/27 | 27/27 | Net · USD | CS01 + tenors, DV01 | Par CDS · bp |
| `cds_index` | 20/23 | 23/23 | Net · USD | CS01 + tenors, DV01 | Par CDS · bp |
| `cds_option` | 15/22 | 19/22 | No events | CS01 + tenors, DV01 | Par CDS · bp |
| `cds_tranche` | 14/22 | 22/22 | Net · USD | CS01 + tenors, DV01 | Par CDS · bp |

## Mortgages and structured credit

| Instrument | Reference | With variants | Cashflows | Risk panels | Gamma ladder |
|---|---:|---:|---|---|---|
| `agency_cmo` | 11/15 | 15/15 | Priced · USD | DV01 | Rates · bp |
| `agency_mbs_passthrough` | 14/18 | 18/18 | Priced · USD | DV01 | Rates · bp |
| `agency_tba` | 2/14 | 4/14 | Physical delivery | DV01 | Rates · bp |
| `dollar_roll` | 13/16 | 16/16 | Net · USD | DV01 | Rates · bp |
| `asset_backed_facility` | 18/23 | 21/23 | Priced · USD | CS01 + tenors, DV01 | Rates · bp |
| `structured_credit` | 35/44 | 44/44 | Priced · USD | CS01 + tenors, DV01 | Rates · bp |
| `structured_credit_tranche` | 35/43 | 43/43 | Priced · USD | CS01 + tenors, DV01 | Rates · bp |

## Equities and volatility

| Instrument | Reference | With variants | Cashflows | Risk panels | Gamma ladder |
|---|---:|---:|---|---|---|
| `equity` | 16/19 | 18/19 | No events | DV01 | Equity spot · % |
| `equity_future` | 14/17 | 17/17 | No events | DV01 | Equity spot · % |
| `equity_future_option` | 12/15 | 15/15 | No events | — | Futures quote · % |
| `equity_option` | 18/27 | 27/27 | No events | DV01, Vega | Equity spot · % |
| `equity_total_return_future` | 12/15 | 14/15 | No events | — | Equity spot · % |
| `trs_equity` | 15/18 | 18/18 | Priced · USD | DV01 | Rates · bp³ |
| `autocallable` | 17/20 | 20/20 | No events | DV01 | Fixed reference spot · % |
| `cliquet_option` | 17/20 | 20/20 | No events | DV01 | Fixed reference spot · % |
| `variance_swap` | 18/21 | 21/21 | No events | DV01 | Equity spot · %² |
| `volatility_index_future` | 10/13 | 12/13 | No events | — | Volatility index · % |
| `volatility_index_future_option` | 12/15 | 15/15 | No events | — | Futures quote · % |

## Foreign exchange

| Instrument | Reference | With variants | Cashflows | Risk panels | Gamma ladder |
|---|---:|---:|---|---|---|
| `fx_spot` | 13/16 | 15/16 | Net · USD | — | Quoted spot · % |
| `fx_forward` | 12/15 | 15/15 | Priced · EUR, USD | DV01 | FX · % |
| `ndf` | 12/15 | 14/15 | Priced · USD | DV01 | Forward quote · % |
| `fx_swap` | 16/19 | 19/19 | Priced · EUR, USD | DV01 | FX · % |
| `fx_future` | 14/17 | 16/17 | No events | DV01 | FX · % |
| `fx_future_option` | 12/15 | 15/15 | No events | — | Futures quote · % |
| `fx_option` | 23/27 | 27/27 | No events | DV01 | FX · % |
| `fx_barrier_option` | 13/21 | 21/21 | No events | DV01 | FX spot · % |
| `fx_digital_option` | 16/19 | 19/19 | No events | DV01 | FX · % |
| `fx_touch_option` | 11/19 | 19/19 | No events | DV01 | FX · % |
| `fx_variance_swap` | 17/21 | 21/21 | No events | — | FX · % |
| `quanto_option` | 21/24 | 24/24 | No events | DV01 | Equity spot · % |

## Path-dependent and hybrid products

| Instrument | Reference | With variants | Cashflows | Risk panels | Gamma ladder |
|---|---:|---:|---|---|---|
| `asian_option` | 16/19 | 19/19 | No events | DV01 | Equity spot · % |
| `barrier_option` | 16/19 | 19/19 | No events | DV01 | Equity spot · % |
| `lookback_option` | 17/20 | 20/20 | No events | DV01 | Equity spot · % |
| `range_accrual` | 15/20 | 18/20 | No events | DV01 | Fixed reference spot · % |
| `callable_range_accrual` | 9/14 | 14/14 | No events | — | Rates · bp |
| `snowball` | 11/14 | 14/14 | No events | DV01 | Rates · bp |
| `tarn` | 11/14 | 14/14 | No events | DV01 | Rates · bp |

## Commodities

| Instrument | Reference | With variants | Cashflows | Risk panels | Gamma ladder |
|---|---:|---:|---|---|---|
| `commodity_forward` | 12/15 | 15/15 | Priced · USD | DV01 | Commodity curve · % |
| `commodity_future` | 11/14 | 13/14 | No events | — | Commodity curve · % |
| `commodity_future_option` | 12/15 | 15/15 | No events | — | Futures quote · % |
| `commodity_swap` | 12/15 | 15/15 | Priced · USD | DV01 | Commodity curve · % |
| `commodity_asian_option` | 13/16 | 16/16 | No events | DV01 | Commodity curve · % |
| `commodity_spot_option` | 16/19 | 19/19 | No events | DV01 | Commodity curve · % |
| `commodity_spread_option` | 17/20 | 20/20 | No events | DV01 | RBOB leg · % |
| `commodity_swaption` | 14/17 | 17/17 | No events | DV01 | Commodity curve · % |

## Multi-asset and private investments

| Instrument | Reference | With variants | Cashflows | Risk panels | Gamma ladder |
|---|---:|---:|---|---|---|
| `basket` | 12/15 | 14/15 | No events | — | AAPL spot · % |
| `composite` | 1/12 | 1/12 | No events | — | First leg spot · % |
| `discounted_cash_flow` | 15/18 | 17/18 | Net · USD | — | WACC · bp |
| `private_markets_fund` | 16/20 | 19/20 | Priced · USD | — | Rates · bp |
| `real_estate_asset` | 13/19 | 18/19 | Net · USD | — | Discount rate · bp |
| `levered_real_estate_equity` | 6/23 | 23/23 | Missing purchase price | — | Discount rate · bp |
