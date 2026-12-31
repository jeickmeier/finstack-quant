# Regression pins

Each file records what the engine returned for one trade: a calibration
envelope, an instrument, the values and their tolerances. A pin detects a change
in behavior. It does not show that a value is right. Comparisons with outside
sources are [goldens](../../../../../goldens/README.md).

[`tests/pins/mod.rs`](../../pins/mod.rs) has one named test per file and fails when
a file has none. Run them with:

```bash
mise run rust-test-filter -- finstack-quant-valuations pins:: --integration valuations
```

A failing pin means the engine now returns something else. Find the cause first.
Change the recorded value only when the change is intended and its reason is in
the commit.

## Checking a pin by hand

Most of these values were also reproduced outside the engine. To repeat that, use
the trade, quotation units, date and parameter set in the JSON and calculate the
controls separately from the pricer. Never write a replayed price back as an
expectation. The recorded per-metric tolerances apply.

| Pin | Independent basis for the recorded values |
| --- | --- |
| `equity_option/bs_*`, `equity_future/spx_es_3m` | Black–Scholes–Merton and settlement carry, log-linear discount factors and interpolation of the supplied volatility grid. |
| `equity_option/aapl_*` | One-year SOFR bootstrap, vega-weighted lognormal SABR calibration and raw SVI fitted by Levenberg–Marquardt with a 300-iteration budget per slice. Use Black–Scholes–Merton for prices and Greeks. An exact smile interpolant gives a different result from the declared finite-iteration fit. |
| `fx_option/gk_*`, `fx_swap/eurusd_fx_swap_3m` | QuantLib 1.43 BlackCalculator and BlackDeltaCalculator with interpolated volatility, ACT/365F log-linear discount factors and signed spot-converted cashflows. Use the contractual strike even where the filename describes an approximate delta. |
| `ir_future/sofr_*`, `bond_future/ust_ty_10y_front_month` | ACT/360 forward carry, Treasury interim coupon and delivery cash, NYSE T+1 and 30/360 accrual. The conversion factor and zero convexity adjustments are inputs. |
| `irs/usd_5y_term_irs_self_test` | Independent USD OIS bootstrap and simultaneous eight-quote term fit. See the linked quote risk convention in the JSON. |
| `swaption/usd_swaption_normal_vol_self_test` | [QuantLib schedules, independent USD curve bootstrap and Decimal normal SABR fit](../../../../../goldens/generators/academic/swaption_sabr_reference.py). MODELS-ANALYTIC-14 requires the free fit here because the forward lies between observed strikes. The JSON records the former interpolated ATM constraint and its impact on the receiver wing. |
| `inflation_linked_bond/inflation_linked_bond_5y`, `inflation_swap/inflation_zc_swap_5y` | Lagged monthly CPI, log-linear CPI levels, ACT/365F discounting, semiannual real dirty yield, Fisher annual breakeven and symmetric one-basis-point risk. |
| `inflation_swap/usd_5y_zcis_self_test` | Twelve-quote OIS bootstrap with a one-business-day cutoff, then the five-year CPI quote against the fixed leg. This matched maturity does not exercise interpolation between CPI pillars. |
| `cds/usd_5y_cds_self_test`, `cds_tranche/cdx_ig_5y_3_7_mezz` | Clean CDS hazard bootstrap, two-business-day default settlement for the CDS, conditional binomial pool losses and Gaussian quadrature for the tranche. DV01 shifts OIS quotes for the calibrated CDS and continuous zero rates for the uncalibrated CDX. |
| `convertible/conv_bond_*`, `term_loan/term_loan_b_5y_floating` | USD OIS and three-month term bootstraps with dated debt and conversion cashflows or twenty quarterly loan coupons. Both conversion contracts specify ten shares for USD 1 million face. Neither tests at-the-money exercise despite the historical filename. |
| `structured_credit/abs_credit_card_senior`, `structured_credit/clo_mezzanine_base_case` | Independent two-curve bootstrap from the twenty original rate quotes, then scheduled collateral, recoveries, principal and interest in a 45-month ledger. Only the CLO can use principal for senior coupons. Check the dirty quote at a 10% spread and the signed credit and curve sensitivities. |

[generate_aapl_equity_vol.py](equity_option/generate_aapl_equity_vol.py) is the
separate calculation for `equity_option/aapl_equity_vol_self_test.json`.
