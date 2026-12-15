# Instrument and metric reference

**14 December 2026** · 79 priced instrument types · 217 unique metric IDs ·
1,563 registered pairs. The [standard registry snapshot](../finstack-quant/valuations/tests/data/registry_snapshot.json)
defines the type-level menu. Present value is the result's `value` field.
It is separate from the requested metrics.

## Price and risk units

`clean_price` and `dirty_price` are settlement amounts in native currency.
`clean_price_pct` and `dirty_price_pct` quote those amounts per 100 of positive
qualified face. Bonds use original face and structured credit uses current
balance. A missing denominator makes the quote unavailable. The monetary
claim remains measurable. For a face of 80, a clean quote of 97.50 and
accrued cash of 1.50 give clean cash of 78, dirty cash of 79.50 and a dirty
quote of 99.375.

Bond `embedded_option_vega` is the signed change in option value in native
currency per +0.01 model sigma. `variance_vega` is a currency sensitivity
per 1.0 annualized variance. Futures marks use each contract's quote unit.
Use the producing instrument's metric convention for the normalization and
denominator. Quotes and ratios remain independent of holding size and FX.

## Reading the tables

The 79 [pricing cases](../finstack-quant/valuations/tests/instruments/pricing-cases.json)
were priced through Python `price_instrument` with the supplied model, market,
date, history and overrides. Each registered ID received a separate request.
Of 1,563 requests, 1,210 returned a finite scalar and 353 failed. The
[coverage review](../finstack-quant-py/finstack_quant/reporting/INSTRUMENTS.md#metric-coverage)
distinguishes those reference results from demonstrations on other inputs.

Each row includes the 12 shared IDs below plus the listed additional IDs.
The number in parentheses is the full count. A dagger (†) marks an additional
ID that failed on this case. The third column lists the failed shared time
and carry IDs. All 79 cases lacked a configured `breakeven` target. Only
the bond had history and returned `hvar` and `expected_shortfall` in the
reference run. These three shared IDs are omitted from the error column.

| Shared IDs | Conditions |
| --- | --- |
| `theta`, `theta_carry`, `theta_roll_down`, `theta_period_days` | Period P&L, its split and horizon in calendar days. Some specialized calculators omit companions. |
| `carry_total`, `coupon_income`, `pull_to_par`, `roll_down`, `funding_cost` | Require a valid roll and applicable cashflows. A missing yield can make the pull-to-par split degenerate. |
| `breakeven` | Requires a configured target, carry and a usable sensitivity. |
| `hvar`, `expected_shortfall` | Historical risk needs market history. The structured-credit deal overrides shortfall with a stochastic model output. |

**Credit spread risk.** The signed scalar `cs01` measures sensitivity to
a 1 bp widening. The applicable basis depends on the contract and model.

- Calibrated hazard curves use par CDS quote shocks and recalibration. A
  cash bond without a hazard curve can have parallel Z-spread or option-adjusted
  spread risk without any `bucketed_cs01` quotes.
- Deterministic structured deals and notes use projected waterfall payments
  from settlement. A supplied price sets the Z-spread. Without a quote the
  model mark uses zero incremental spread. The tenor bars allocate payment
  sensitivity over time. The reference cases settle at closing.
- For a credit-index TRS, set `underlying.spread_duration_id` to the unitless
  index spread duration observation. A receiver loses notional times that
  duration times 0.0001 for a 1 bp widening. The rate duration and funding
  spread are separate inputs. Without this ID, CS01 is inapplicable.

`hazard01` and `bucketed_hazard01` directly bump intensities. These
diagnostics have no portfolio total. `recovery01` holds quoted spreads
constant while recalibrating after a recovery change. See the
[spread risk examples](../finstack-quant-py/examples/notebooks/02_pricing/credit_spread_risk.ipynb).

A finite value alone does not validate the shock, units or position sizing.
The last column gives review priorities. Dynamic coordinates and measures
published only as side effects sit outside the static list.

## Rates and inflation

| Instrument (total) | Additional registered IDs | Shared time or carry errors | Practitioner review priority |
| --- | --- | --- | --- |
| `deposit` (20) | `bucketed_dv01`, `df_end`, `df_end_from_quote`, `df_start`, `dv01`, `par_rate`, `quote_rate`, `yf` | — | — |
| `forward_rate_agreement` (17) | `bucketed_dv01`, `dv01`, `forward_pv01`, `par_rate`, `pv01` | — | Use one projection-only sensitivity. The two names have different sizing rules. |
| `interest_rate_swap` (21) | `annuity`, `bucketed_dv01`, `dv01`, `ir_convexity`, `ir_cross_gamma`, `par_rate`, `pv01`, `pv_fixed`, `pv_float` | — | Keep discount, projection and market-quote shocks distinguishable. |
| `basis_swap` (20) | `annuity_primary`, `annuity_reference`, `basis_par_spread`, `bucketed_dv01`, `dv01`, `incremental_par_spread`, `pv_primary`, `pv_reference` | — | Separate joint DV01 from the sum of individual curve bumps. Add basis-spread risk. |
| `xccy_swap` (17) | `bucketed_dv01`, `cross_gamma_fx_rates`, `dv01`, `fx01`, `pv01` | — | Add basis-curve risk and FX risk by currency pair. |
| `interest_rate_future` (17) | `bucketed_dv01`, `convexity_adjustment`, `dv01`, `futures_price`, `implied_forward` | — | Show quote BPV even when a live mark is fixed. Distinguish modeled curve risk. |
| `interest_rate_future_option` (16) | `delta`, `dv01`, `gamma`, `vega` | — | Add key rates and volatility buckets by expiry and strike. |
| `cap_floor` (21) | `bucketed_dv01`, `delta`, `dv01`, `forward_pv01`, `gamma`, `hw_sigma_vega`†, `implied_vol`†, `rho`, `vega` | `theta_carry`, `theta_roll_down` | Repair theta around payments and report caplet volatility buckets. |
| `swaption` (20) | `bucketed_dv01`, `delta`, `dv01`, `gamma`, `hw_sigma_vega`†, `implied_vol`†, `rho`, `vega` | — | Add expiry, swap-tenor and strike vega buckets. |
| `bermudan_swaption` (17) | `delta`, `dv01`, `expected_exercise_time`, `gamma`, `hw_sigma_vega` | — | Add key rates and calibrated volatility risk alongside model sigma risk. |
| `cms_swap` (15) | `bucketed_dv01`, `convexity_adjustment_risk`, `dv01` | — | Expose the volatility risk of the convexity adjustment. |
| `cms_option` (20) | `bucketed_dv01`, `convexity_adjustment_risk`, `dv01`, `forward_pv01`, `rho`, `vanna`, `vega`, `volga` | — | Add gamma and surface buckets. |
| `cms_spread_option` (14) | `bucketed_dv01`, `dv01` | — | Add leg deltas, leg vegas, spread gamma and correlation risk. |
| `inflation_swap` (19) | `bucketed_dv01`, `dv01`, `inflation01`, `inflation_convexity`, `par_rate`, `pv_fixed`, `pv_inflation` | — | Add inflation tenor buckets. |
| `yoy_inflation_swap` (17) | `bucketed_dv01`, `dv01`, `inflation01`, `inflation_convexity`, `par_rate` | — | Add inflation tenor buckets and fixing exposure by observation month. |
| `inflation_cap_floor` (17) | `bucketed_dv01`, `dv01`, `inflation01`, `inflation_convexity`, `vega` | — | Add inflation and volatility buckets. |
| `inflation_linked_bond` (20) | `breakeven_inflation`†, `bucketed_dv01`, `dv01`, `index_ratio`, `inflation01`, `inflation_convexity`, `real_duration`†, `real_yield`† | — | Add real-yield DV01 and inflation tenor buckets. Separate floor volatility where active. |

## Bonds, loans and financing

| Instrument (total) | Additional registered IDs | Shared time or carry errors | Practitioner review priority |
| --- | --- | --- | --- |
| `bond` (48) | `accrued`, `asw_market`, `asw_par`, `bucketed_cs01`†, `bucketed_dv01`, `clean_price`, `clean_price_pct`, `convexity`, `cross_gamma_rates_credit`, `cs01`, `dirty_price`, `dirty_price_pct`, `discount_margin`†, `duration_mac`, `duration_mod`, `dv01`, `embedded_option_value`, `embedded_option_vega`, `expected_loss`†, `g_spread`†, `i_spread`, `japanese_simple_yield`, `jump_to_default`†, `moic`, `moic_to_worst`, `moosmuller_ytm`, `oas`†, `recovery01`†, `spread_duration`, `wal`, `xirr`, `xirr_to_worst`, `yield_dv01`, `ytm`, `ytw`, `z_spread` | — | Separate workout yield from curve DV01. Distinguish street and effective convexity. |
| `bond_future` (16) | `bucketed_dv01`, `conversion_factor`, `dv01`, `futures_price` | All five carry IDs | Add price-point delta, implied repo, basis and cheapest-to-deliver switch scenarios. |
| `convertible_bond` (34) | `accrued`, `bond_floor`, `bucketed_cs01`, `bucketed_dv01`, `clean_price`, `conversion01`, `conversion_premium`, `conversion_value`, `cross_gamma_credit_vol`, `cross_gamma_rates_credit`, `cross_gamma_spot_credit`, `cross_gamma_spot_vol`, `cs01`, `delta`, `dividend01`, `dv01`, `gamma`, `implied_vol`†, `oas`†, `parity`, `rho`, `vega` | — | Add default and recovery shocks when hazard-priced. Qualify issuer spread risk. |
| `term_loan` (30) | `all_in_rate`, `bucketed_cs01`, `bucketed_dv01`, `cs01`, `discount_margin`†, `dv01`, `embedded_option_value`, `jump_to_default`†, `oas`†, `oid_eir_amortization`, `oid_eir_rate`, `recovery01`†, `yt2y`, `yt3y`, `yt4y`, `ytc`, `ytm`, `ytw` | — | Add accrued, weighted average life and callable volatility risk where modeled. |
| `revolving_credit` (33) | `accrued`, `all_in_rate`, `available_capacity`, `bucketed_cs01`, `bucketed_dv01`, `bucketed_hazard01`†, `cs01`, `discount_margin`, `draw_option_cost`, `dv01`, `expected_loss`, `exposure_at_default`, `hazard01`†, `jump_to_default`†, `oid_eir_amortization`†, `oid_eir_rate`†, `price_from_dm`†, `recovery01`†, `utilization_rate`, `weighted_average_cost`, `ytm` | — | Add draw and utilization shocks. |
| `repo` (23) | `accrued`, `bucketed_dv01`, `collateral_coverage`†, `collateral_value`†, `dv01`, `effective_rate`, `funding_risk`, `implied_collateral_return`†, `repo_interest`, `required_collateral`, `time_to_maturity` | — | Separate funding spread BPV from market DV01. Add collateral and haircut stress. |
| `trs_fixed_income_index` (18) | `bucketed_dv01`, `cs01`, `duration_dv01`, `dv01`, `financing_annuity`, `par_spread` | — | Supply index spread duration for credit CS01. Keep rate duration and financing risk separate. |

## Credit derivatives

| Instrument (total) | Additional registered IDs | Shared time or carry errors | Practitioner review priority |
| --- | --- | --- | --- |
| `credit_default_swap` (27) | `bucketed_cs01`, `bucketed_dv01`, `cs01`, `default_exposure`, `dv01`, `expected_loss`, `jump_to_default`, `jump_to_default_lgd_only`, `par_spread`, `premium_leg_pv`, `protection_leg_pv`, `recovery01`, `risky_annuity`, `risky_pv01`, `spread_gamma` | — | Separate default settlement from mark-to-default P&L. Identify the loss discount basis. |
| `cds_index` (23) | `bucketed_cs01`, `bucketed_dv01`, `cs01`, `dv01`, `expected_loss`, `jump_to_default`, `par_spread`, `premium_leg_pv`, `protection_leg_pv`, `recovery01`, `risky_pv01` | — | Expose issuer CS01 and default P&L by name, with spread curvature. |
| `cds_option` (22) | `bucketed_cs01`, `bucketed_dv01`, `cs01`, `delta`, `dv01`, `gamma`, `implied_vol`†, `par_spread`, `recovery01`, `vega` | `theta_carry`, `theta_period_days`, `theta_roll_down` | Separate the hedge ratio from money risk. Repair theta components and add spread curvature. |
| `cds_tranche` (22) | `bucketed_cs01`, `bucketed_dv01`, `correlation01`, `cs01`, `dv01`, `expected_loss`, `jump_to_default`, `par_spread`, `recovery01`, `risky_pv01` | All five carry IDs | Add signed issuer-default P&L and correlation buckets by attachment and maturity. |

## Mortgages and structured credit

| Instrument (total) | Additional registered IDs | Shared time or carry errors | Practitioner review priority |
| --- | --- | --- | --- |
| `agency_cmo` (15) | `bucketed_dv01`, `dv01`, `z_spread`† | — | Add tranche life, prepayment, convexity and spread sensitivity for eligible classes. |
| `agency_mbs_passthrough` (18) | `bucketed_dv01`, `convexity`, `duration_mod`, `dv01`, `oas`†, `wal` | — | Add independent prepayment and option-adjusted spread shocks. |
| `agency_tba` (14) | `bucketed_dv01`, `dv01` | All five carry IDs, `theta`, `theta_carry`, `theta_period_days`, `theta_roll_down` | Support physical-delivery carry and forward mark, spread and prepayment risk. |
| `dollar_roll` (16) | `bucketed_dv01`, `dv01`, `implied_financing_rate`, `roll_specialness` | — | Add front and back price risk and a financing-rate shock. |
| `asset_backed_facility` (23) | `abf_advance_rate_utilization`, `abf_borrowing_base`, `abf_borrowing_base_cushion`, `abf_facility_irr`, `abf_residual_irr`, `bucketed_cs01`, `bucketed_dv01`, `bucketed_hazard01`†, `cs01`, `dv01`, `hazard01`† | — | Replace unusable hazard shocks with modeled default, recovery and prepayment risk. |
| `structured_credit` (44) | `abs_ce_level`, `abs_charge_off`, `abs_delinquency`, `abs_excess_spread`†, `abs_payment_rate`†, `accrued`, `bucketed_cs01`, `bucketed_dv01`, `cdr`, `clean_price`, `clean_price_pct`, `clo_warf`, `clo_was`, `cmbs_dscr`†, `convexity`, `cpr`, `cs01`, `default01`, `dirty_price`, `dirty_price_pct`, `duration_mac`, `duration_mod`, `dv01`, `expected_loss`†, `prepayment01`, `recovery01`, `severity01`, `spread_duration`†, `wal`, `wam`, `ytm`, `z_spread`† | — | Separate model loss tails from historical shortfall. Identify the deal in spread buckets. |
| `structured_credit_tranche` (43) | `abs_ce_level`, `abs_charge_off`, `abs_delinquency`, `abs_excess_spread`†, `abs_payment_rate`†, `accrued`, `bucketed_cs01`, `bucketed_dv01`, `cdr`, `clean_price`, `clean_price_pct`, `clo_warf`, `clo_was`, `cmbs_dscr`†, `convexity`, `cpr`, `cs01`, `default01`, `dirty_price`, `dirty_price_pct`, `duration_mac`, `duration_mod`, `dv01`, `prepayment01`, `recovery01`, `severity01`, `spread_duration`†, `wal`, `wam`, `ytm`, `z_spread`† | — | Keep pool statistics separate from the note’s projected payments. Check the settlement date and quote basis. |

## Equities and volatility

| Instrument (total) | Additional registered IDs | Shared time or carry errors | Practitioner review priority |
| --- | --- | --- | --- |
| `equity` (19) | `bucketed_dv01`, `delta`, `dv01`, `equity_dividend_yield`, `equity_forward_price`, `equity_price_per_share`, `equity_shares` | — | Keep share delta keyed by underlying so it can offset derivative hedges. |
| `equity_future` (17) | `basis`, `bucketed_dv01`, `delta`, `dv01`, `futures_price` | — | Add dividend risk and, for quanto contracts, FX volatility and correlation risk. |
| `equity_future_option` (15) | `delta`, `gamma`, `vega` | — | Size the Greeks and add discount DV01 for premium-paid contracts. |
| `equity_option` (27) | `bucketed_dv01`, `bucketed_vega`, `charm`, `color`, `cross_gamma_spot_vol`, `delta`, `dividend01`, `dv01`, `gamma`, `implied_vol`†, `rho`, `speed`, `vanna`, `vega`, `volga` | All five carry IDs | Publish underlying-qualified share delta alongside cash sensitivities. |
| `equity_total_return_future` (15) | `delta`, `futures_price`, `spread01` | — | Size financing spread risk and qualify the underlying delta. |
| `trs_equity` (18) | `bucketed_dv01`, `delta`, `dividend01`, `dv01`, `financing_annuity`, `par_spread` | — | Qualify delta by underlying and expose financing spread BPV. |
| `autocallable` (20) | `bucketed_dv01`, `delta`, `dv01`, `gamma`, `rho`, `vanna`, `vega`, `volga` | — | Add dividend and volatility buckets plus barrier and call-date stress. |
| `cliquet_option` (20) | `bucketed_dv01`, `delta`, `dv01`, `gamma`, `rho`, `vanna`, `vega`, `volga` | — | Add dividend and reset-period volatility risk. |
| `variance_swap` (21) | `bucketed_dv01`, `dv01`, `variance_expected`, `variance_notional`, `variance_realized`, `variance_strike_vol`, `variance_time_to_maturity`, `variance_vega`, `vega` | — | Separate forward-volatility sensitivity from market-surface vega. |
| `volatility_index_future` (13) | `delta_vol` | — | Size volatility-point risk and identify the futures expiry. |
| `volatility_index_future_option` (15) | `delta`, `gamma`, `vega` | — | Size the Greeks and add premium discount risk and expiry-specific vega. |

## Foreign exchange

| Instrument (total) | Additional registered IDs | Shared time or carry errors | Practitioner review priority |
| --- | --- | --- | --- |
| `fx_spot` (16) | `base_amount`, `fx01`, `inverse_rate`, `spot_rate` | — | Keep spot separate from its discounted value. Add rate risk when settlement is discounted. |
| `fx_forward` (15) | `bucketed_dv01`, `dv01`, `fx01` | — | Qualify FX risk by pair and orientation. Show forward points and curve contributions. |
| `ndf` (15) | `bucketed_dv01`, `dv01`, `fx01` | — | Separate fixing exposure from post-fixing settlement discount risk. |
| `fx_swap` (19) | `base_leg_pv`, `bucketed_dv01`, `dv01`, `dv01_domestic`, `dv01_foreign`, `forward_points`, `fx01` | — | Size both leg DV01s and identify pair, near and far dates. |
| `fx_future` (17) | `bucketed_dv01`, `delta`, `dv01`, `futures_price`, `fx01` | — | Zero point delta after settlement. Separate fixed marks from theoretical curve risk. |
| `fx_future_option` (15) | `delta`, `gamma`, `vega` | — | Size the Greeks and add premium discount risk and pair-specific exposure. |
| `fx_option` (27) | `bucketed_dv01`, `cross_gamma_fx_rates`, `cross_gamma_fx_vol`, `delta`, `delta_forward`, `delta_premium_adjusted_forward`, `delta_premium_adjusted_spot`, `dv01`, `foreign_rho`, `gamma`, `implied_vol`†, `rho`, `vanna`, `vega`, `volga` | — | Add pair FX01, expiry and smile buckets, and size alternative deltas consistently. |
| `fx_barrier_option` (21) | `bucketed_dv01`, `delta`, `dv01`, `foreign_rho`, `gamma`, `rho`, `vanna`, `vega`, `volga` | All five carry IDs | Add pair FX01, smile buckets and barrier-event stress. Carry needs path state. |
| `fx_digital_option` (19) | `bucketed_dv01`, `delta`, `dv01`, `foreign_rho`, `gamma`, `rho`, `vega` | — | Add pair FX01, smile risk and near-strike gap stress. |
| `fx_touch_option` (19) | `bucketed_dv01`, `delta`, `dv01`, `foreign_rho`, `gamma`, `rho`, `vega` | All five carry IDs | Add pair FX01 and barrier-event stress. Carry needs path state. |
| `fx_variance_swap` (21) | `bucketed_dv01`†, `dv01`, `variance_expected`, `variance_notional`, `variance_realized`, `variance_strike_vol`, `variance_time_to_maturity`, `variance_vega`, `vega` | — | Align market-surface and implied forward-volatility reporting across variance swaps. |
| `quanto_option` (24) | `bucketed_dv01`, `correlation01`, `delta`, `dv01`, `foreign_rho`, `fx01`, `fx_vega`, `gamma`, `rho`, `vanna`, `vega`, `volga` | — | Size FX vega and correlation risk and qualify each factor. |

## Path-dependent and hybrid products

| Instrument (total) | Additional registered IDs | Shared time or carry errors | Practitioner review priority |
| --- | --- | --- | --- |
| `asian_option` (19) | `bucketed_dv01`, `delta`, `dv01`, `gamma`, `vanna`, `vega`, `volga` | — | Add dividend and averaging-date risk. |
| `barrier_option` (19) | `bucketed_dv01`, `delta`, `dv01`, `gamma`, `vanna`, `vega`, `volga` | — | Add dividend, barrier and smile stress. |
| `lookback_option` (20) | `bucketed_dv01`, `delta`, `dv01`, `gamma`, `rho`, `vanna`, `vega`, `volga` | — | Expose dividend sensitivity and stress the observed extreme. |
| `range_accrual` (20) | `bucketed_dv01`, `delta`, `dv01`, `gamma`, `rho`, `vanna`†, `vega`, `volga`† | — | Supply expiry for higher Greeks. Freeze initial bounds and split quanto inputs. |
| `callable_range_accrual` (14) | `bucketed_dv01`†, `dv01`† | — | Restore curve discovery for DV01 and add model volatility and call risk. |
| `snowball` (14) | `bucketed_dv01`, `dv01` | — | Add model volatility and coupon reset sensitivities. |
| `tarn` (14) | `bucketed_dv01`, `dv01` | — | Add model volatility and target-redemption stress. |

## Commodities

| Instrument (total) | Additional registered IDs | Shared time or carry errors | Practitioner review priority |
| --- | --- | --- | --- |
| `commodity_forward` (15) | `bucketed_dv01`, `delta`, `dv01` | — | Identify the delivery node and expose basis risk where modeled. |
| `commodity_future` (14) | `delta`, `futures_price` | — | Identify delivery month and separate contract price from multiplier-scaled risk. |
| `commodity_future_option` (15) | `delta`, `gamma`, `vega` | — | Size the Greeks and add premium discount risk and delivery-month buckets. |
| `commodity_swap` (15) | `bucketed_dv01`, `delta`, `dv01` | — | Add price delta by delivery month and basis exposure. |
| `commodity_asian_option` (16) | `bucketed_dv01`, `delta`, `dv01`, `vega` | — | Add gamma and delta by averaging period. |
| `commodity_spot_option` (19) | `bucketed_dv01`, `delta`, `dv01`, `gamma`, `vanna`, `vega`, `volga` | — | Add expiry and strike volatility buckets. |
| `commodity_spread_option` (20) | `bucketed_dv01`, `delta`, `delta::leg1`, `delta::leg2`, `dv01`, `vega`, `vega::leg1`, `vega::leg2` | — | Size both leg risks. Add leg and cross gamma and correlation risk. |
| `commodity_swaption` (17) | `bucketed_dv01`, `delta`, `dv01`, `gamma`, `vega` | — | Add underlying delivery buckets and expiry-specific volatility exposure. |

## Multi-asset and private investments

| Instrument (total) | Additional registered IDs | Shared time or carry errors | Practitioner review priority |
| --- | --- | --- | --- |
| `basket` (15) | `basket_mark_shock`, `constituent_count`, `weight_risk` | — | Look through embedded holdings for underlying, curve, credit and volatility exposure. |
| `composite` (12) | — | All five carry IDs, `theta_carry`, `theta_period_days`, `theta_roll_down` | Query the actual legs for additive measures. The static type menu is incomplete. |
| `discounted_cash_flow` (18) | `dcf::wacc01`, `enterprise_value`, `equity_price_per_share`, `equity_shares`, `equity_value`, `terminal_value_pv` | — | Complement WACC risk with terminal-growth and operating-driver scenarios. |
| `private_markets_fund` (20) | `carry01`, `carry_accrued`, `dpi_lp`, `gp_carry_total`, `hurdle01`, `lp_irr`†, `nav01`, `tvpi_lp` | — | Stress distributions, calls and liquidity timing alongside NAV and waterfall risks. |
| `real_estate_asset` (19) | `real_estate::cap_rate01`, `real_estate::discount_rate01`, `real_estate::exit_cap_rate`, `real_estate::going_in_cap_rate`, `real_estate::unlevered_cash_on_cash_first`†, `real_estate::unlevered_irr`†, `real_estate::unlevered_multiple`† | — | Complement cap and discount rate shocks with rent, occupancy and exit scenarios. |
| `levered_real_estate_equity` (23) | `bucketed_dv01`, `dv01`, `real_estate::cap_rate01`, `real_estate::debt_payoff_at_exit`, `real_estate::discount_rate01`, `real_estate::dscr_min`†, `real_estate::dscr_min_interest_only`†, `real_estate::equity_multiple`†, `real_estate::levered_irr`†, `real_estate::ltv`, `real_estate::ltv_at_origination`† | All five carry IDs, `theta`, `theta_carry`, `theta_period_days`, `theta_roll_down` | Size both DV01s. Add debt spread and refinancing shocks when modeled. |
