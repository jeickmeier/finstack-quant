# Instrument chart coverage

Use this table to choose an input for a chart. It records a run of the 79
[reference pricing cases](../../../finstack-quant/valuations/tests/instruments/pricing-cases.json)
against the [standard metric registry](../../../finstack-quant/valuations/tests/data/registry_snapshot.json).
It describes these inputs and models. The CDS option totals predate
the separate `spread_gamma` registration. Current dated options request
`spread_gamma` for parallel par-quote curvature. The CDX market model
retains `gamma` for a change in delta across spot shocks. A different trade, pricing model, market
history or override can produce a different set of results.

## Choosing the result

A result such as `flows` draws itself. For the functions, use
`from finstack_quant.reporting import plots`. The [chart index](README.md#chart-index)
lists both.

- [Valuation metrics](../../examples/notebooks/02_pricing/instrument_metrics.ipynb).
  Use `plots.metric_comparison([result])` for present value. Give it an exact metric
  key for a reported measure. Inspect `result.metric_units()` first.
  For a sensitivity slice, pass a series of marks and `metric=` to
  `reporting.PriceProfile`. Use `reporting.MetricGrid` for two independent scenario axes.
- [Priced cashflows](../../examples/notebooks/02_pricing/fixed_income/complex_cashflows.ipynb).
  Use `flows = instrument_cashflows(...)` and select one settlement currency in
  `flows.plot()`, `flows.plot.ladder()` or `flows.plot.buckets(periods)`. For
  reporting currency PV, use the [FX swap example](../../examples/notebooks/02_pricing/fx_commodity/fx_instruments.ipynb).
  Event rows include noncash changes. Only settlement rows represent cash.
- [Net schedules](../../examples/notebooks/09_reporting/portfolio_and_risk.ipynb).
  Use `flows = aggregate_full_cashflows(...)` on one position and draw
  `flows.plot(currency)`. This shows dated amounts by currency without
  per-payment discount factors or PV.
- [Exercise and continuation](../../examples/notebooks/02_pricing/equity/equity_options.ipynb).
  A contingent payoff may have no deterministic payment schedule. For models
  supporting capture, request the tree or [simulated states and events](../../examples/notebooks/07_advanced_quant/monte_carlo/stochastic_processes.ipynb)
  during pricing. Retained paths only describe the sample that was captured.

- [Spot and rate ladders](../../examples/notebooks/02_pricing/risk_ladders.ipynb).
  Call `ladder = risk_ladder(...)` once, then draw `ladder.plot.gamma()`,
  `ladder.plot.delta()` and `ladder.plot()`. Start each reprice from the original
  position and market. The callback chooses the risk factor.
- [Credit spread risk](../../examples/notebooks/02_pricing/credit/credit_default_swaps.ipynb).
  Use `cs01` for the signed parallel change and `bucketed_cs01` for tenor
  sensitivity. A single spread contribution is not a tenor curve.
- [Bond OAS](../../examples/notebooks/02_pricing/fixed_income/callable_bonds_and_oas.ipynb).
  Solve for the spread, reprice on the same tree with that spread fixed
  and reconcile the root to the dirty settlement value. Inspect the
  call decision with `tree.plot()` and `tree.plot.exercise_values(step=...)`,
  where `tree` is `result.capture.tree`.

## Metric coverage

**All 1,563 instrument–metric pairs in the reference run returned a finite
value on a direct request.** The tables record that run, which predates
FRA `gamma` and covered 79 instrument types with 217 distinct metric IDs.
The `bond_future`, `cds_index` and `cds_tranche` rows were counted again
after basis, implied repo and `default_payout` were added. The totals below
keep the counts of the run.
Each test requested a single key and checked
the height of its plotted bar against the native result. A value emitted
only as a by-product of another request would fail this check.

| Inputs | Pairs | What the test established |
|---|---:|---|
| Reference pricing cases | 1,248 / 1,563 (79.8%) | All 79 PVs and 1,248 measures plotted. The result supplied units for every returned measure. |
| Supplemental cases | 315 | Each additional pair returned a value and unit on an applicable contract, market, horizon or model. |
| Combined, counting each pair once | **1,563 / 1,563 (100%)** | **0 unresolved and 0 companion-only outputs.** |

A single trade cannot exercise the entire menu. A Treasury has no issuer
hazard curve, for example, and a fixed coupon does not produce a floating
discount margin. An omitted input or an undefined exposure can still
raise an exception. No missing observation was replaced by zero.

### How the 47 outstanding requests were resolved

The [direct-request regression tests](../../tests/test_instrument_metric_coverage.py)
cover the previous 45 unresolved pairs and two companion outputs by name.
Of those 47, 29 now work on the reference inputs. The remaining 18
need a breakeven target, historical scenarios or credit-sensitive collateral.
The [metric reference](../../../docs/INSTRUMENT_METRICS.md) identifies which
keys need different inputs from the reference cases.

| Pairs | What to request | Example and interpretation |
|---:|---|---|
| 14 | `breakeven` | [Choose the risk factor](../../examples/notebooks/02_pricing/breakeven.ipynb). Use `price` for equity, commodity futures and equity total return futures, `fx` for spot, FX futures and NDFs, and `vol_index` for a volatility future. Use `wacc`, `discount_rate`, `nav` and `basket_mark` for DCF, property, funds and baskets. Use `ytm` for TBA, bond futures and a bond composite. |
| 15 | `carry_total`, `coupon_income`, `pull_to_par`, `roll_down`, `funding_cost` | [Delivery contracts](../../examples/notebooks/02_pricing/structured/agency_mbs.ipynb) assign the pre-delivery mark change to roll-down. CTD financing already enters the futures mark. [Composite carry](../../examples/notebooks/02_pricing/composite_risk.ipynb) combines signed leg amounts in reporting currency over a matching horizon. |
| 10 | TBA theta and horizon, plus `theta_carry` and `theta_roll_down` for TBA, cap/floor, CDS option and composite | [Compare theta bridges](../../examples/notebooks/07_advanced_quant/monte_carlo_simulation.ipynb). A cap premium crossing the horizon contributes signed cash. The daily analytical CDS option roll ages the exercise clock. Keep delivery rolls before settlement. |
| 2 | Composite and CDS option `theta_period_days` | Request the horizon alone. The [spread trade](../../examples/notebooks/02_pricing/composite_risk.ipynb) has one common calendar horizon. Daily CDS option theta shortens the ACT/365F diffusion clock by one day while holding the dated cash flows fixed. In a joint request the horizon belongs to theta. |
| 2 | Composite `hvar` and `expected_shortfall` | [Reprice the holdings jointly](../../examples/notebooks/02_pricing/composite_risk.ipynb) for every historical shock. Taking the tail after combining scenario P&L preserves the hedge. |
| 2 | Facility `hazard01` and `bucketed_hazard01` | [Inspect lender exposure](../../examples/notebooks/02_pricing/structured/abs_and_rmbs.ipynb) with collateral tied to issuer curves. Bump each distinct hazard curve and read the tenor labels. A pool with only fixed default assumptions lacks this exposure. |
| 2 | Range accrual `vanna` and `volga` | [Sweep spot and volatility](../../examples/notebooks/07_advanced_quant/monte_carlo_simulation.ipynb) at fixed corridor bounds. Use the last observation as expiry and retain the separate payment date for discounting. |

### Choosing supplemental inputs

- **156 tail measures.** Five illustrative shocks supplement the 78 cases
  without history. They produced 155 historical VaR or expected shortfall
  results and one stochastic CLO loss shortfall. The latter measures deal
  losses. Twenty historical results were flat, including cases with fixed
  marks or a shock missing the relevant risk factor. Use representative
  market history for risk estimation.
- **79 linear breakevens.** Request `breakeven` with an explicit target.
  The signed move is `-carry_total / sensitivity`. Read `metric_units()`
  and check `carry_decomposition_degenerate` before interpreting the split.
  Zero carry can give a zero move. Zero sensitivity leaves the answer
  undefined. Some examples also require barrier state, a projection curve
  or another horizon. The CDS tranche used a one-year roll to maturity.
- **80 other measures.** These include issuer risk on corporate bonds,
  discount margin on floating-rate debt, card and CMBS pool metrics,
  implied volatility on a single caplet and LP IRR after capital calls.
  Some runs used illustrative quotes, proxy curves or model prices.
  The revolving facility’s `price_from_dm` is a clean price per 100 of
  drawn principal at settlement. The [financed-property example](../../examples/notebooks/02_pricing/private/private_markets.ipynb)
  separates the purchase outlay used for investment returns from cash
  earned while holding the property.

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
| `cap_floor` | 16/21 | 21/21 | No events | DV01 | Rates · bp |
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
| `bond_future` | 16/19 | 19/19 | Physical delivery | DV01 | Rates · bp |
| `convertible_bond` | 29/34 | 34/34 | Net · USD | CS01 + tenors, DV01 | Rates · bp¹ |
| `term_loan` | 23/30 | 30/30 | Priced · USD | CS01 + tenors, DV01 | Rates · bp |
| `revolving_credit` | 23/33 | 33/33 | Priced · USD | CS01 + tenors, DV01 | Rates · bp |
| `repo` | 17/23 | 23/23 | Priced · USD | DV01 | Rates · bp |
| `trs_fixed_income_index` | 15/18 | 18/18 | Priced · USD | CS01, DV01 | Rates · bp |

## Credit derivatives

| Instrument | Reference | With variants | Cashflows | Risk panels | Gamma ladder |
|---|---:|---:|---|---|---|
| `credit_default_swap` | 24/27 | 27/27 | Net · USD | CS01 + tenors, DV01 | Par CDS · bp |
| `cds_index` | 21/24 | 24/24 | Net · USD | CS01 + tenors, DV01 | Par CDS · bp |
| `cds_option` | 18/22 | 22/22 | No events | CS01 + tenors, DV01 | Par CDS · bp |
| `cds_tranche` | 20/23 | 23/23 | Net · USD | CS01 + tenors, DV01 | Par CDS · bp |

## Mortgages and structured credit

| Instrument | Reference | With variants | Cashflows | Risk panels | Gamma ladder |
|---|---:|---:|---|---|---|
| `agency_cmo` | 11/15 | 15/15 | Priced · USD | DV01 | Rates · bp |
| `agency_mbs_passthrough` | 14/18 | 18/18 | Priced · USD | DV01 | Rates · bp |
| `agency_tba` | 11/14 | 14/14 | Physical delivery | DV01 | Rates · bp |
| `dollar_roll` | 13/16 | 16/16 | Net · USD | DV01 | Rates · bp |
| `asset_backed_facility` | 18/23 | 23/23 | Priced · USD | CS01 + tenors, DV01 | Rates · bp |
| `structured_credit` | 35/44 | 44/44 | Priced · USD | CS01 + tenors, DV01 | Rates · bp |
| `structured_credit_tranche` | 35/43 | 43/43 | Priced · USD | CS01 + tenors, DV01 | Rates · bp |

## Equities and volatility

| Instrument | Reference | With variants | Cashflows | Risk panels | Gamma ladder |
|---|---:|---:|---|---|---|
| `equity` | 16/19 | 19/19 | No events | DV01 | Equity spot · % |
| `equity_future` | 14/17 | 17/17 | No events | DV01 | Equity spot · % |
| `equity_future_option` | 12/15 | 15/15 | No events | — | Futures quote · % |
| `equity_option` | 18/27 | 27/27 | No events | DV01, Vega | Equity spot · % |
| `equity_total_return_future` | 12/15 | 15/15 | No events | — | Equity spot · % |
| `trs_equity` | 15/18 | 18/18 | Priced · USD | DV01 | Rates · bp³ |
| `autocallable` | 17/20 | 20/20 | No events | DV01 | Fixed reference spot · % |
| `cliquet_option` | 17/20 | 20/20 | No events | DV01 | Fixed reference spot · % |
| `variance_swap` | 18/21 | 21/21 | No events | DV01 | Equity spot · %² |
| `volatility_index_future` | 10/13 | 13/13 | No events | — | Volatility index · % |
| `volatility_index_future_option` | 12/15 | 15/15 | No events | — | Futures quote · % |

## Foreign exchange

| Instrument | Reference | With variants | Cashflows | Risk panels | Gamma ladder |
|---|---:|---:|---|---|---|
| `fx_spot` | 13/16 | 16/16 | Net · USD | — | Quoted spot · % |
| `fx_forward` | 12/15 | 15/15 | Priced · EUR, USD | DV01 | FX · % |
| `ndf` | 12/15 | 15/15 | Priced · USD | DV01 | Forward quote · % |
| `fx_swap` | 16/19 | 19/19 | Priced · EUR, USD | DV01 | FX · % |
| `fx_future` | 14/17 | 17/17 | No events | DV01 | FX · % |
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
| `range_accrual` | 17/20 | 20/20 | No events | DV01 | Fixed reference spot · % |
| `callable_range_accrual` | 9/14 | 14/14 | No events | — | Rates · bp |
| `snowball` | 11/14 | 14/14 | No events | DV01 | Rates · bp |
| `tarn` | 11/14 | 14/14 | No events | DV01 | Rates · bp |

## Commodities

| Instrument | Reference | With variants | Cashflows | Risk panels | Gamma ladder |
|---|---:|---:|---|---|---|
| `commodity_forward` | 12/15 | 15/15 | Priced · USD | DV01 | Commodity curve · % |
| `commodity_future` | 11/14 | 14/14 | No events | — | Commodity curve · % |
| `commodity_future_option` | 12/15 | 15/15 | No events | — | Futures quote · % |
| `commodity_swap` | 12/15 | 15/15 | Priced · USD | DV01 | Commodity curve · % |
| `commodity_asian_option` | 13/16 | 16/16 | No events | DV01 | Commodity curve · % |
| `commodity_spot_option` | 16/19 | 19/19 | No events | DV01 | Commodity curve · % |
| `commodity_spread_option` | 17/20 | 20/20 | No events | DV01 | RBOB leg · % |
| `commodity_swaption` | 14/17 | 17/17 | No events | DV01 | Commodity curve · % |

## Multi-asset and private investments

| Instrument | Reference | With variants | Cashflows | Risk panels | Gamma ladder |
|---|---:|---:|---|---|---|
| `basket` | 12/15 | 15/15 | No events | — | AAPL spot · % |
| `composite` | 9/12 | 12/12 | No events | — | First leg spot · % |
| `discounted_cash_flow` | 15/18 | 18/18 | Net · USD | — | WACC · bp |
| `private_markets_fund` | 16/20 | 20/20 | Priced · USD | — | Rates · bp |
| `real_estate_asset` | 13/19 | 19/19 | Net · USD | — | Discount rate · bp |
| `levered_real_estate_equity` | 15/23 | 23/23 | Missing purchase price | — | Discount rate · bp |
