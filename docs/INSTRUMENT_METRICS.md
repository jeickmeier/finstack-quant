# Instrument and metric reference

The [standard registry snapshot](../finstack-quant/valuations/tests/data/registry_snapshot.json)
lists the available metrics for each priced instrument type. Present value is the result's `value` field.
It is separate from the requested metrics.

## Price and risk units

`clean_price` and `dirty_price` are settlement amounts in native currency.
`clean_price_pct` and `dirty_price_pct` quote those amounts per 100 of positive
qualified face. Bonds use original face and structured credit uses current
balance. A missing denominator makes the quote unavailable. The monetary
claim remains measurable. For a face of 80, a clean quote of 97.50 and
accrued cash of 1.50 give clean cash of 78, dirty cash of 79.50 and a dirty
quote of 99.375.

Bond `ytm` and `option_free_ytm` are decimal street yields to maturity.
The first uses the bond's own price. The second uses the settlement price
without call, put or return-floor rights, holding the model and the bond's
option-adjusted spread fixed. As for `embedded_option_value`, a quoted
spread takes precedence, another price quote implies the spread, and an
unquoted bond uses zero spread. The yields coincide on a straight bond.

`oas` is the whole spread over the risk-free curve after the security's options,
with or without a credit curve. It already pays for default risk, so it does not
depend on the level of a hazard curve. A convertible's `oas` applies to its cash
claims; the shares carry no spread. It has the security's own
`quote_compounding`, as the Z-spread and discount margin do: semiannual on US
bonds, annual on most European ones and usually quarterly on loans.
`oas_quote_compounding` changes it for the OAS alone. A structured-credit deal has
one `quote_compounding` for every note's Z-spread, discount margin, OAS and CS01:
quarterly in the standard CLO profile, semiannual in the ABS, RMBS and CMBS ones,
and to be set to annual on most European deals. Agency MBS and CMOs are US securities, so their spreads are semiannual with
no such field.

Term-loan `yt2y`, `yt3y`, `yt4y`, `dm3y` and `dm4y` assume a par repayment that
many years after settlement and are unavailable when that is past maturity.
`call_probability`, `default_probability` and `maturity_probability` add to one.
They and `expected_call_time` and `expected_life`, in years, describe the model
price and are not forecasts. `expected_life` is not weighted by principal, so it
differs from a weighted average life on an amortizing loan. All five need a
credit curve and, on a callable loan, `hazard_sigma` or `hw1f_sigma`.

Bond `embedded_option_vega` is the signed change in option value in native
currency per +0.01 model sigma. `variance_vega` is a currency sensitivity
per 1.0 annualized variance. Futures marks use each contract's quote unit.
Use the producing instrument's metric convention for the normalization and
denominator. Quotes and ratios remain independent of holding size and FX.

## Reading the tables

The 14 December 2026 review covered **1,563 pairs**, before FRA gained
`gamma` and `term_loan` gained eight IDs. Each returned a finite result on a standalone request with
applicable inputs. The 79 [pricing cases](../finstack-quant/valuations/tests/instruments/pricing-cases.json)
returned 1,248 values with the supplied model, market, date, history and
overrides. The [coverage review](../finstack-quant-py/finstack_quant/reporting/INSTRUMENTS.md#metric-coverage)
describes the 315 additional results and links to the notebook examples.

Each row includes the 12 shared IDs below plus the additional IDs shown.
The number in parentheses is the full count. A dagger (†) marks an ID
requiring a different input in this run. The third column identifies
shared time and carry measures that needed another case. Every reference
case lacked a `breakeven` target and only the bond supplied historical
scenarios. These three shared measures are omitted from that column.

| Shared IDs | Conditions |
| --- | --- |
| `theta`, `theta_carry`, `theta_roll_down`, `theta_period_days` | Period P&L, its split and horizon in calendar days. Request any of the four individually. Analytical horizons may be fractional. |
| `carry_total`, `coupon_income`, `pull_to_par`, `roll_down`, `funding_cost` | Require a valid roll and applicable cashflows. A missing yield can make the pull-to-par split degenerate. A quoted bond or term loan holds the spread its quote implies. `theta` holds the quoted price. |
| `breakeven` | Set a [target](../finstack-quant/valuations/core/src/metrics/README.md#holding-size-and-aggregation) with nonzero exposure. The result includes the target unit. |
| `hvar`, `expected_shortfall` | Historical risk needs market history. The structured-credit deal overrides shortfall with a stochastic model output. |

**CDS premium risk.** On single names and indices, `risky_pv01` measures
one coupon basis point in notional currency. It includes accrual on
default and applies the clean rebate where required. `scheduled_pv01`
isolates the scheduled coupons. For a CDS option, pass the quoted cash
premium and an explicit cash tolerance to `CdsOption.implied_vol`.

**CDS option risk.** `spread_gamma` measures PV curvature under parallel
par quote shifts in currency per decimal spread squared. The CDX market
model also offers `gamma`, the change in delta across ±5 bp spot moves.
Native option repricings attach
`cds_option_allowance::absolute::<metric>` in the measure's units.
A value of one in `cds_option_allowance::unresolved::<metric>` means
the numerical allowance spans zero. The result keeps the estimated
value. A hedge with a reference span indistinguishable from zero
fails before division. For a bucket, the final component is the
encoded full metric key. These diagnostics do not enter bucket sums.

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
[spread risk examples](../finstack-quant-py/examples/notebooks/02_pricing/credit/credit_default_swaps.ipynb).

A finite value alone does not validate the shock, units or position sizing.
The last column gives review priorities. Dynamic coordinates and measures
published only as side effects sit outside the static list.

## Rates and inflation

For an FRA with `short_rate_quotes` on the projection curve, `dv01`
measures the gain per 1 bp decrease in primary quotes. Any dependent
term curve is rebuilt at unchanged cash and basis quotes. For a term
curve built from cash and basis quotes, `pv01` measures the gain per
1 bp decrease in those quotes at a fixed primary curve (BR01).
Without `short_rate_quotes`, `dv01` and `pv01` measure the gain per
1 bp increase in combined and projection curve rates respectively.
`forward_pv01` always measures a direct projection rate increase.
`gamma` reports PV curvature per bp² for the same shock as `dv01`.

| Instrument (total) | Additional registered IDs | Time or carry needing other inputs | Practitioner review priority |
| --- | --- | --- | --- |
| `deposit` (20) | `bucketed_dv01`, `df_end`, `df_end_from_quote`, `df_start`, `dv01`, `par_rate`, `quote_rate`, `yf` | — | — |
| `forward_rate_agreement` (18) | `bucketed_dv01`, `dv01`, `forward_pv01`, `gamma`, `par_rate`, `pv01` | — | Check the quote inputs and shock direction before comparing risk. |
| `interest_rate_swap` (21) | `annuity`, `bucketed_dv01`, `dv01`, `ir_convexity`, `ir_cross_gamma`, `par_rate`, `pv01`, `pv_fixed`, `pv_float` | — | Keep discount, projection and market-quote shocks distinguishable. |
| `basis_swap` (20) | `annuity_primary`, `annuity_reference`, `basis_par_spread`, `bucketed_dv01`, `dv01`, `incremental_par_spread`, `pv_primary`, `pv_reference` | — | Separate joint DV01 from the sum of individual curve bumps. Add basis-spread risk. |
| `xccy_swap` (17) | `bucketed_dv01`, `cross_gamma_fx_rates`, `dv01`, `fx01`, `pv01` | — | Add basis-curve risk and FX risk by currency pair. |
| `interest_rate_future` (17) | `bucketed_dv01`, `convexity_adjustment`, `dv01`, `futures_price`, `implied_forward` | — | Show quote BPV even when a live mark is fixed. Distinguish modeled curve risk. |
| `interest_rate_future_option` (16) | `delta`, `dv01`, `gamma`, `vega` | — | Add key rates and volatility buckets by expiry and strike. |
| `cap_floor` (21) | `bucketed_dv01`, `delta`, `dv01`, `forward_pv01`, `gamma`, `hw_sigma_vega`†, `implied_vol`†, `rho`, `vega` | — | Reconcile paid premium and caplet coupons with the change in the remaining mark. |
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

| Instrument (total) | Additional registered IDs | Time or carry needing other inputs | Practitioner review priority |
| --- | --- | --- | --- |
| `bond` (49) | `accrued`, `asw_market`, `asw_par`, `bucketed_cs01`†, `bucketed_dv01`, `clean_price`, `clean_price_pct`, `convexity`, `cross_gamma_rates_credit`, `cs01`, `dirty_price`, `dirty_price_pct`, `discount_margin`†, `duration_mac`, `duration_mod`, `dv01`, `embedded_option_value`, `embedded_option_vega`, `expected_loss`†, `g_spread`†, `i_spread`, `japanese_simple_yield`, `jump_to_default`†, `moic`, `moic_to_worst`, `moosmuller_ytm`, `oas`†, `option_free_ytm`, `recovery01`†, `spread_duration`, `wal`, `xirr`, `xirr_to_worst`, `yield_dv01`, `ytm`, `ytw`, `z_spread` | — | Separate workout yield from curve DV01. Distinguish street and effective convexity. |
| `bond_future` (19) | `bucketed_dv01`, `conversion_factor`, `dv01`, `futures_price`, `gross_basis`, `implied_repo`, `net_basis` | — | Reconcile the pre-delivery mark using CTD repo and conversion factor. Check for a deliverable switch. |
| `convertible_bond` (35) | `accrued`, `bond_floor`, `bucketed_cs01`, `bucketed_dv01`, `clean_price`, `conversion01`, `conversion_premium`, `conversion_value`, `cross_gamma_credit_vol`, `cross_gamma_rates_credit`, `cross_gamma_spot_credit`, `cross_gamma_spot_vol`, `cs01`, `delta`, `dividend01`, `dv01`, `gamma`, `implied_vol`†, `jump_to_default`†, `oas`†, `parity`, `rho`, `vega` | — | `jump_to_default` requires `tree`, issuer hazard and recovery. `tsiveriotis_fernandes` has no default event. `oas` is the whole spread on cash under either model. |
| `term_loan` (37) | `all_in_rate`, `bucketed_cs01`, `bucketed_dv01`, `call_probability`†, `cs01`, `default_probability`†, `discount_margin`†, `dm3y`†, `dm4y`†, `dv01`, `embedded_option_value`, `expected_call_time`†, `expected_life`†, `jump_to_default`†, `maturity_probability`†, `oas`†, `oid_eir_amortization`, `oid_eir_rate`, `recovery01`†, `yt2y`, `yt3y`, `yt4y`, `ytc`, `ytm`, `ytw` | — | Add accrued, weighted average life and callable volatility risk where modeled. |
| `revolving_credit` (33) | `accrued`, `all_in_rate`, `available_capacity`, `bucketed_cs01`, `bucketed_dv01`, `bucketed_hazard01`†, `cs01`, `discount_margin`, `draw_option_cost`, `dv01`, `expected_loss`, `exposure_at_default`, `hazard01`†, `jump_to_default`†, `oid_eir_amortization`†, `oid_eir_rate`†, `price_from_dm`†, `recovery01`†, `utilization_rate`, `weighted_average_cost`, `ytm` | — | Add draw and utilization shocks. |
| `repo` (23) | `accrued`, `bucketed_dv01`, `collateral_coverage`†, `collateral_value`†, `dv01`, `effective_rate`, `funding_risk`, `implied_collateral_return`†, `repo_interest`, `required_collateral`, `time_to_maturity` | — | Separate funding spread BPV from market DV01. Add collateral and haircut stress. |
| `trs_fixed_income_index` (18) | `bucketed_dv01`, `cs01`, `duration_dv01`, `dv01`, `financing_annuity`, `par_spread` | — | Supply index spread duration for credit CS01. Keep rate duration and financing risk separate. |

## Credit derivatives

| Instrument (total) | Additional registered IDs | Time or carry needing other inputs | Practitioner review priority |
| --- | --- | --- | --- |
| `credit_default_swap` (28) | `bucketed_cs01`, `bucketed_dv01`, `cs01`, `default_exposure`, `default_payout`, `dv01`, `expected_loss`, `jump_to_default`, `par_spread`, `premium_leg_pv`, `protection_leg_pv`, `recovery01`, `risky_annuity`, `risky_pv01`, `scheduled_pv01`, `spread_gamma` | — | Read `default_payout` as gross cash and `jump_to_default` as the economic P&L. Identify the loss discount basis. |
| `cds_index` (25) | `bucketed_cs01`, `bucketed_dv01`, `cs01`, `default_payout`, `dv01`, `expected_loss`, `jump_to_default`, `par_spread`, `premium_leg_pv`, `protection_leg_pv`, `recovery01`, `risky_pv01`, `scheduled_pv01` | — | Expose issuer CS01 and spread curvature. Read default P&L by constituent for a mixed pool. |
| `cds_option` (23) | `bucketed_cs01`, `bucketed_dv01`, `cs01`, `delta`, `dv01`, `gamma`†, `jump_to_default`, `par_spread`, `recovery01`, `spread_gamma`, `vega` | — | Read the analytical horizon before scaling theta. Keep the hedge ratio separate from money risk. |
| `cds_tranche` (24) | `bucketed_correlation01`, `bucketed_cs01`, `bucketed_dv01`, `correlation01`, `cs01`, `default_payout`, `dv01`, `expected_loss`, `jump_to_default`, `par_spread`, `recovery01`, `risky_pv01` | All five carry IDs | Read direct correlation risk by curve and original detachment knot in percent points. Read default P&L by issuer for a named pool. |

For CDS tranches, `correlation01` is a parallel shift of the base-correlation
source. `bucketed_correlation01::<curve>::<detachment_pct>` shifts one stored
knot. Both report holder currency per +0.01 absolute correlation. The
bucketed scalar adds the individual estimates. A whole-curve shock can
differ from this sum.

Native tranche risk results also report numerical allowances in the
measure's own units. The keys `tranche_allowance::lower::<measure>` and
`tranche_allowance::upper::<measure>` give distances below and above
the estimate. `tranche_allowance::unresolved::<measure>` is 1 when a
nonzero allowance spans zero, otherwise 0. Encode the entire qualified
measure key as a single component with `MetricId::composite`. Read these
as position diagnostics. Keep them separate from economic totals and
bucket series. External pricers that only supply scalar marks have no
native projection allowance.

## Mortgages and structured credit

| Instrument (total) | Additional registered IDs | Time or carry needing other inputs | Practitioner review priority |
| --- | --- | --- | --- |
| `agency_cmo` (15) | `bucketed_dv01`, `dv01`, `z_spread`† | — | Add tranche life, prepayment, convexity and spread sensitivity for eligible classes. |
| `agency_mbs_passthrough` (18) | `bucketed_dv01`, `convexity`, `duration_mod`, `dv01`, `oas`†, `wal` | — | Add independent prepayment and option-adjusted spread shocks. |
| `agency_tba` (14) | `bucketed_dv01`, `dv01` | — | Use a pre-settlement roll. Model the delivered pool separately across physical delivery. |
| `dollar_roll` (16) | `bucketed_dv01`, `dv01`, `implied_financing_rate`, `roll_specialness` | — | Add front and back price risk and a financing-rate shock. |
| `asset_backed_facility` (23) | `abf_advance_rate_utilization`, `abf_borrowing_base`, `abf_borrowing_base_cushion`, `abf_facility_irr`, `abf_residual_irr`, `bucketed_cs01`, `bucketed_dv01`, `bucketed_hazard01`†, `cs01`, `dv01`, `hazard01`† | — | Use borrower-linked collateral for intensity risk. Keep lender spread and collateral default shocks separate. |
| `structured_credit` (44) | `abs_ce_level`, `abs_charge_off`, `abs_delinquency`, `abs_excess_spread`†, `abs_payment_rate`†, `accrued`, `bucketed_cs01`, `bucketed_dv01`, `cdr`, `clean_price`, `clean_price_pct`, `clo_warf`, `clo_was`, `cmbs_dscr`†, `convexity`, `cpr`, `cs01`, `default01`, `dirty_price`, `dirty_price_pct`, `duration_mac`, `duration_mod`, `dv01`, `expected_loss`†, `prepayment01`, `recovery01`, `severity01`, `spread_duration`†, `wal`, `wam`, `ytm`, `z_spread`† | — | Separate model loss tails from historical shortfall. Identify the deal in spread buckets. |
| `structured_credit_tranche` (43) | `abs_ce_level`, `abs_charge_off`, `abs_delinquency`, `abs_excess_spread`†, `abs_payment_rate`†, `accrued`, `bucketed_cs01`, `bucketed_dv01`, `cdr`, `clean_price`, `clean_price_pct`, `clo_warf`, `clo_was`, `cmbs_dscr`†, `convexity`, `cpr`, `cs01`, `default01`, `dirty_price`, `dirty_price_pct`, `duration_mac`, `duration_mod`, `dv01`, `prepayment01`, `recovery01`, `severity01`, `spread_duration`†, `wal`, `wam`, `ytm`, `z_spread`† | — | Keep pool statistics separate from the note’s projected payments. Check the settlement date and quote basis. |

## Equities and volatility

| Instrument (total) | Additional registered IDs | Time or carry needing other inputs | Practitioner review priority |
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

| Instrument (total) | Additional registered IDs | Time or carry needing other inputs | Practitioner review priority |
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

| Instrument (total) | Additional registered IDs | Time or carry needing other inputs | Practitioner review priority |
| --- | --- | --- | --- |
| `asian_option` (19) | `bucketed_dv01`, `delta`, `dv01`, `gamma`, `vanna`, `vega`, `volga` | — | Add dividend and averaging-date risk. |
| `barrier_option` (19) | `bucketed_dv01`, `delta`, `dv01`, `gamma`, `vanna`, `vega`, `volga` | — | Add dividend, barrier and smile stress. |
| `lookback_option` (20) | `bucketed_dv01`, `delta`, `dv01`, `gamma`, `rho`, `vanna`, `vega`, `volga` | — | Expose dividend sensitivity and stress the observed extreme. |
| `range_accrual` (20) | `bucketed_dv01`, `delta`, `dv01`, `gamma`, `rho`, `vanna`, `vega`, `volga` | — | Keep initial bounds fixed and separate asset volatility from FX volatility. Discount to the payment date. |
| `callable_range_accrual` (14) | `bucketed_dv01`†, `dv01`† | — | Restore curve discovery for DV01 and add model volatility and call risk. |
| `snowball` (14) | `bucketed_dv01`, `dv01` | — | Add model volatility and coupon reset sensitivities. |
| `tarn` (14) | `bucketed_dv01`, `dv01` | — | Add model volatility and target-redemption stress. |

## Commodities

| Instrument (total) | Additional registered IDs | Time or carry needing other inputs | Practitioner review priority |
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

| Instrument (total) | Additional registered IDs | Time or carry needing other inputs | Practitioner review priority |
| --- | --- | --- | --- |
| `basket` (15) | `basket_mark_shock`, `constituent_count`, `weight_risk` | — | Look through embedded holdings for underlying, curve, credit and volatility exposure. |
| `composite` (12) | — | — | Use joint scenarios for tail risk and compatible net sensitivities for linear breakeven. Check leg horizons. |
| `discounted_cash_flow` (18) | `dcf::wacc01`, `enterprise_value`, `equity_price_per_share`, `equity_shares`, `equity_value`, `terminal_value_pv` | — | Complement WACC risk with terminal-growth and operating-driver scenarios. |
| `private_markets_fund` (20) | `carry01`, `carry_accrued`, `dpi_lp`, `gp_carry_total`, `hurdle01`, `lp_irr`†, `nav01`, `tvpi_lp` | — | Stress distributions, calls and liquidity timing alongside NAV and waterfall risks. |
| `real_estate_asset` (19) | `real_estate::cap_rate01`, `real_estate::discount_rate01`, `real_estate::exit_cap_rate`, `real_estate::going_in_cap_rate`, `real_estate::unlevered_cash_on_cash_first`†, `real_estate::unlevered_irr`†, `real_estate::unlevered_multiple`† | — | Complement cap and discount rate shocks with rent, occupancy and exit scenarios. |
| `levered_real_estate_equity` (23) | `bucketed_dv01`, `dv01`, `real_estate::cap_rate01`, `real_estate::debt_payoff_at_exit`, `real_estate::discount_rate01`, `real_estate::dscr_min`†, `real_estate::dscr_min_interest_only`†, `real_estate::equity_multiple`†, `real_estate::levered_irr`†, `real_estate::ltv`, `real_estate::ltv_at_origination`† | — | Separate ongoing property and financing cash from the acquisition outlay used to compute investment returns. |
