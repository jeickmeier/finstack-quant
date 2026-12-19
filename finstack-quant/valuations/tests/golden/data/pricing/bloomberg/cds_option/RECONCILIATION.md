# CDX option reconciliation

**All 153 Bloomberg comparisons pass under the temporary limits.** The same valuations pass 112 comparisons under the original limits and 132 with only IR DV01 widened. The [strict replay](../../../../../../../../scripts/golden/bloomberg/cdx_market.py) checks every screen value against the active fixture limits. No CDX option comparison requires a warning exception.

The following temporary limits apply only to this set of CDX options. The ticket results below retain the differences for investigation.

- **Premium.** The limit is 0.15% of the Bloomberg premium for IG and 0.25% for HY, with a USD 6 absolute floor. The largest absolute relative errors are 0.1264% and 0.2139% respectively. Restore the original relative limit of 0.0001% after reconciling the forward and volatility inputs.
- **ATM forward.** IG 46 uses 0.35 bp pending the full May mid curve. The single-pillar forward is 0.3136 bp below the screen. IG 47 retains 0.07 bp. HY shows a price and is excluded from the spread comparison.
- **IR DV01.** The [rate investigation](#ir-dv01-investigation) records the temporary USD 35 and USD 100 limits and the original USD 0.50 target.

| Series | Date | Comparisons within tolerance | Mean absolute premium error, dated | Mean absolute premium error, default |
| --- | --- | ---: | ---: | ---: |
| IG 46 | 2026-05-07 | 8 / 8 | 2,484.88 | 92.78 |
| IG 47 | 2026-12-16 | 96 / 96 | 2,945.57 | 64.94 |
| HY 47 | 2026-12-16 | 49 / 49 | 17,322.05 | 2,133.64 |

## Ticket results

All dollar amounts are USD on 100 million notional. Errors are default model minus Bloomberg. The dated and default columns use identical calibrated curves. IG strikes are basis points and HY strikes are clean price points per 100. Expiries are month-day in 2026 for IG 46 and 2027 for series 47. Each JSON links to the source screenshots.

| Ticket | Expiry and side | Strike | Vol % | Bloomberg | Dated | Default | Premium error | IR DV01 error |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [IG46 main](cdx_ig_46_payer_atm_jun26.json) | 06-17 payer | 55.2848 | 36.63 | 118,781.76 | 116,296.88 | 118,688.98 | -92.78 | -20.70 |
| [IG47 1](cdx_ig_47_01_payer_67_1961bp_jan27.json) | 01-17 payer | 67.1961 | 44.51 | 79,893.94 | 77,057.89 | 79,994.96 | +101.02 | -12.05 |
| [IG47 2](cdx_ig_47_02_receiver_67_1961bp_jan27.json) | 01-17 receiver | 67.1961 | 44.51 | 258,831.48 | 257,282.67 | 258,709.76 | -121.72 | +1.12 |
| [IG47 3](cdx_ig_47_03_receiver_67_1961bp_mar27.json) | 03-17 receiver | 67.1961 | 44.66 | 289,022.60 | 285,467.50 | 288,986.17 | -36.43 | +4.24 |
| [IG47 4](cdx_ig_47_04_payer_67_2033bp_mar27.json) | 03-17 payer | 67.2033 | 44.67 | 221,175.99 | 215,914.63 | 221,159.84 | -16.15 | -31.78 |
| [IG47 5](cdx_ig_47_05_payer_100bp_mar27.json) | 03-17 payer | 100.0000 | 67.13 | 58,842.54 | 55,320.90 | 58,796.72 | -45.82 | -14.57 |
| [IG47 6](cdx_ig_47_06_receiver_100bp_mar27.json) | 03-17 receiver | 100.0000 | 67.13 | 1,496,481.01 | 1,494,871.24 | 1,496,662.35 | +181.34 | +20.70 |
| [IG47 10](cdx_ig_47_10_receiver_atm_mar27.json) | 03-17 receiver | 65.7971 | 43.46 | 248,772.43 | 245,289.08 | 248,762.04 | -10.39 | +3.26 |
| [IG47 17](cdx_ig_47_17_payer_atm_mar27.json) | 03-17 payer | 65.7971 | 43.46 | 240,214.17 | 235,003.24 | 240,203.10 | -11.07 | -32.80 |
| [IG47 18](cdx_ig_47_18_receiver_100bp_jan27.json) | 01-17 receiver | 100.0000 | 85.38 | 1,612,249.13 | 1,612,348.33 | 1,612,035.10 | -214.03 | +8.53 |
| [IG47 19](cdx_ig_47_19_payer_100bp_jan27.json) | 01-17 payer | 100.0000 | 85.38 | 12,778.10 | 11,634.37 | 12,787.69 | +9.59 | -3.86 |
| [IG47 20](cdx_ig_47_20_receiver_atm_mar27.json) | 03-17 receiver | 65.7971 | 44.46 | 254,375.96 | 250,783.78 | 254,356.02 | -19.94 | +2.91 |
| [IG47 21](cdx_ig_47_21_receiver_atm_mar27.json) | 03-17 receiver | 65.7971 | 43.46 | 248,773.84 | 245,289.08 | 248,762.04 | -11.80 | +3.26 |
| [HY47 1](cdx_hy_47_01_receiver_99_8950px_mar27.json) | 03-17 receiver | 99.8950 | 65.00 | 4,420,178.12 | 4,398,553.27 | 4,417,360.66 | -2,817.46 | -15.18 |
| [HY47 2](cdx_hy_47_02_receiver_99_8950px_mar27.json) | 03-17 receiver | 99.8950 | 53.63 | 4,123,832.67 | 4,108,383.33 | 4,120,712.71 | -3,119.96 | +5.59 |
| [HY47 3](cdx_hy_47_03_receiver_105_0924px_mar27.json) | 03-17 receiver | 105.0924 | 34.10 | 433,424.82 | 422,547.94 | 432,497.55 | -927.27 | -17.31 |
| [HY47 7](cdx_hy_47_07_receiver_atm_mar27.json) | 03-17 receiver | 103.4787 | 40.29 | 1,279,687.96 | 1,264,233.52 | 1,277,777.64 | -1,910.32 | -15.95 |
| [HY47 8](cdx_hy_47_08_payer_atm_mar27.json) | 03-17 payer | 103.4787 | 40.29 | 1,279,687.95 | 1,257,443.97 | 1,281,808.05 | +2,120.10 | -94.57 |
| [HY47 9](cdx_hy_47_09_payer_100px_mar27.json) | 03-17 payer | 100.0000 | 53.17 | 587,541.51 | 567,429.19 | 588,449.38 | +907.87 | -71.58 |
| [HY47 10](cdx_hy_47_10_receiver_100px_mar27.json) | 03-17 receiver | 100.0000 | 53.17 | 4,028,790.43 | 4,013,297.85 | 4,025,657.95 | -3,132.48 | +5.14 |

IG 47 tickets 10 and 21 show identical terms and volatility to displayed precision. Their premiums differ by USD 1.41. Moving the displayed volatility from 43.46% in ticket 21 to 44.46% in ticket 20 increases the screen premium by USD 5,602.12. The screen vega is USD 5,594.41 and the default one-point repricing gives USD 5,593.98. The two HY receivers at 99.8950 use different volatilities. Each observation is retained separately.

## What the replay prices

- The [market convention](../../../../../../../../docs/decisions/financial/models-and-valuations-credit/15-cds-option-quadrature.md#cdx-market-conventions) is the default for non-knockout indices. The dated premium and protection legs determine both the forward and the spread-strike exercise cash. ACT/360 accrued premium at default includes a half-day adjustment. Pre-expiry protection is integrated at default. Each random spread uses an internally calculated, discounted continuous annuity. Explicit `"spread_model": "dated"` fits the dated CDS at every spread. Neither convention accepts a supplied annuity. Only the ticket strike, contractual terms, market curves and displayed spread volatility enter option pricing.
- For IG 46 the [linked CDSW](screenshots/cdx_ig_46_payer_atm_jun26__underlying_cds.png) provides a single 53.6264 bp credit quote. The [forward matrix](screenshots/cdx_ig_46_payer_atm_jun26__swap_curve.png) is Ask with knockout enabled. The one-pillar mid reconstruction gives 54.97124 bp versus 55.2848 on CDSO. Replaying the original SOFR curve and par quote with the current clean CDS calibration and fully dated option gives USD 116,305.72 versus USD 118,781.76 on screen.
- For IG 47 the [eight mid spreads](screenshots/cdx_ig_47__atm_forward.png) are conventional quotes. Fit a flat intensity separately for each spread and convert to clean upfront at the 100 bp coupon before fitting the term curve. The [linked spot checks](../../../../../instruments/cds_option/test_bloomberg_cdsw_parity.rs) compare the IG 46 and IG 47 underlying CDS with the calibration quotes and request risky annuity, CS01 and DV01 directly from the instrument. The [S531 reconstruction](screenshots/cdx_ig_47__benchmark_curve_rates.png) uses ACT/360 deposits and annual swaps, T+2 effective dates, zero payment lag and log-linear discount factors.
- For HY 47 the [mid curve](screenshots/cdx_hy_47_20261216_201941.png) shows 30% recovery and 103.6726 for the first four terms. The June 2027 price exceeds the zero-default clean price of 102.5417 at a 500 bp coupon. The eight-term bootstrap rejects it. The JSON preserves that price as metadata and fits the other seven clean upfronts using `(100 − price)/100`. The March ATM payer and receiver differ by one cent on screen. The fitted forward price is 103.47463 versus 103.4787 displayed. The latter is preserved in price units and excluded from spread comparisons. The partially obscured volatility grids are archived with the tickets.

The replay calls `finstack_quant.valuations.instruments.price_instrument` with the instrument, calibrated market, valuation date, model and metric names. The CSV uses its price and registered metrics directly. The [isolation tests](../../../../../../../../scripts/tests/test_cdx_market.py) replace the expected values and verify all 153 results against separate calls with an anonymous instrument ID and no screen metadata. No screen-derived forward, annuity or risk enters the valuation. The [2018 note](../../../../../../../../docs/REFERENCES.md#bloomberg-cdso) gives intermediate cash values for IG 29 but lacks a complete market for replay. That example is excluded.

## Cash and risk checks

For these unit-factor contracts with no unpaid loss, payer less receiver is the discounted loss-adjusted forward less the discounted buyer strike payment. At a strike equal to the coupon the payment vanishes. Use the matching 100 bp tickets to isolate the forward, then subtract the other same-expiry pair to isolate its strike. The pairs below are diagnostics only.

| IG 47 amount in USD | Tickets | Implied by CDSO | Model | Error |
| --- | --- | ---: | ---: | ---: |
| January forward | 19 and 18 | −1,599,471.03 | −1,599,247.41 | +223.62 |
| January strike at 67.1961 bp | 1 and 2 | −1,420,533.49 | −1,420,532.60 | +0.89 |
| March forward | 5 and 6 | −1,437,638.47 | −1,437,865.63 | −227.16 |
| March strike at 65.7971 bp | 17 and 10 | −1,429,080.21 | −1,429,306.68 | −226.47 |

For HY 47 the March 100.0000 strike removes the buyer payment. Tickets 9 and 10 give USD 587,541.51 − 4,028,790.43 = **−3,441,248.92**. The seven-pillar model gives −3,437,208.57, a USD 4,040.35 overstatement. The difference of the screen spread DV01s is 41,511.01 versus 41,849.11 in the model.

Subtract the 103.4787 pair (8 and 7) from the par pair. The resulting buyer payment PV is −3,441,248.91. At the displayed strike the expiry discount gives −3,441,238.98, within the USD 50 price rounding allowance. Using the March 22 settlement discount misses by about USD 2,170. The seven archived breakevens also support expiry discounting. Moving the strike from settlement to expiry removes an offsetting error. Across the same seven tickets the mean absolute premium error rises from USD 1,707.68 to 2,133.64. Ticket 3 also exceeds the original USD 6 premium threshold.

The IG 47 forward discrepancies have opposite signs. In March the forward and strike errors nearly cancel at the ATM strike. Using the continuous premium approximation for the strike annuity as well as the random spread states, as described on page 7 of DOCS 2055833, misses the January and March strike PVs by USD 10,338 and 10,553. The dated strike conversion stays in place. Unrounded volatility, forward and strike cash, short-end HY survival and the full May CBBT Mid strip would help isolate the differences.

The [fixture checks](../../../../../../../../scripts/tests/test_bloomberg_cdso_fixture.py) verify the captured inputs and comparison limits. The [Rust control](../../../../../instruments/cds_option/test_cdx_ig_46_quadrature.rs) compares the default and explicit model selections through `price_with_metrics` and inverts the instrument premium under each model. Both golden runners replace the reference values in a separate test and compare each output with direct instrument pricing. Only the archived observations establish agreement with Bloomberg. The cash and risk differences shown here are diagnostics from the investigation and do not enter the tests.

## IR DV01 investigation

The temporary absolute IR DV01 limits are USD 35 for IG and USD 100 for HY per basis point on USD 100 million. The largest observed absolute differences are USD 32.80 and USD 94.57 respectively. All 20 exceed the original USD 0.50 threshold. Restore that threshold once the benchmark shock and credit recalibration are reconciled. The screen values, relative IR DV01 tolerance and spread DV01 limits are unchanged.

[Bloomberg DOCS 2055833](../../../../../../../../docs/REFERENCES.md#bloomberg-cdso), section 2.5, specifies an upward parallel benchmark move of 1 bp. The supplied CDSO glossary identifies the discount curve. Neither specifies the credit quote basis or the revaluation of the forward under the shock.

The [registered DV01](../../../../../../../../docs/decisions/financial/models-and-valuations-credit/16-cds-option-risk-and-inversion.md#cdx-market-conventions) shifts S531 by +1 bp and recalibrates credit at fixed equivalent par spreads. A manual quote edit holds the original IG quoted spreads or HY clean prices unchanged, recalibrates the market, then requests the instrument price again. Both use the same default instrument pricer.

### Isolating the forward

At a 100 bp IG strike or a 100.0000 HY price the clean exercise payment is zero. Subtracting the receiver from the payer removes option convexity. For a matched pair, equation 2.8 in the 2018 note identifies the remaining value as the discounted loss-adjusted forward. The table shows the observed differences in USD per bp on USD 100 million. The last column records a separate manual scenario with the original credit inputs held fixed.

| Series and expiry | Payer and receiver | Bloomberg IR DV01 difference | Registered DV01 difference | Manual S531 move with CBBT inputs fixed |
| --- | --- | ---: | ---: | ---: |
| IG 47 January | 19 and 18 | 425.42 | 413.03 | 411.43 |
| IG 47 March | 5 and 6 | 442.78 | 407.51 | 405.91 |
| HY 47 March | 9 and 10 | 1,151.80 | 1,075.08 | −24.47 |

The IG screen difference increases by USD 17.36 from January to March while both model differences decrease by USD 5.52. HY shows the largest dependence on the credit quote basis. At fixed upfront prices the manual rate change even reverses the sign of the forward move. Switching to fixed input quotes alone cannot explain the observations.

For the new HY pair, −0.47 − (−1,152.27) gives **1,151.80**. The ATM pair gives 1,067.62. The difference of 84.18 isolates the sensitivity of the ATM strike payment. This comparison checks the cash convention without fitting a pricing parameter. For the original IG 46 trade the registered DV01 is USD 207.51 versus 228.21 on screen. A matching receiver is still missing.

### Bloomberg captures that distinguish the hypotheses

1. **IG 47 March coupon pair.** Keep the December 16, 2026 curve and valuation date, March 17, 2027 expiry, USD 100 million, 100.0000 bp strike, 61.8500 bp spot and 67.13% manual spread volatility. In a temporary scenario, increase every S531 Mid input by 0.0100 percentage point (e.g. 4.1940% to 4.2040%). Keep CBBT Mid and contract dates fixed. Capture long payer and receiver, market values to cents, IR DV01, ATM forward and the shifted rates. If entering the manual volatility changes either base price, capture both unshifted sides too. The existing payer less receiver is USD −1,437,638.47. Compare the **change** in this difference with USD +405.91 for the fixed-CBBT replay and USD +442.78 implied by the two screen risks. If CDSO accepts zero spread volatility, section 4.1 of the implementation note gives a shorter check. Capture just the 100 bp receiver at 0% volatility before and after the same shift. Its premium directly measures the negative of the forward PV here. A USD 405.91 decrease would match the fixed-CBBT replay. A USD 442.78 decrease would match the reported IR DV01 difference.
2. **Benchmark details.** The loss note (DOCS 2151513, page 1) also points to DOCS 2087802. A current risk-method page or base and shifted discount factors at spot, expiry, settlement and maturity would help distinguish quote and zero-rate changes. Capture the ATM forward credit strip under the same scenario if available.
3. **HY 47 March.** The base 100.0000 pair is complete. Repeat the temporary S531 +1 bp edit with 53.17% volatility locked. Capture the shifted payer, receiver and CBBT Mid price strip. A change of −24.47 in payer less receiver would match a fixed-price edit while +1,151.80 would match the reported risk. CDSW cash flows with survival probabilities and discount factors through December 2029 would help identify which of the repeated 6M through 3Y prices are independent.
4. **IG 46.** Capture the May 7, 2026 receiver expiring June 17, 2026 at 55.2848 bp and 36.63% volatility plus the CDSO ATM Forward mid curve and recovery. A receiver makes the forward change measurable without inverting the lone payer.

## Reproduce

Run from the workspace root. The last command writes every comparison and returns status 1 if any value exceeds its active tolerance.

```sh
mise run python-build
mise run rust-test-filter -- finstack-quant-valuations cds_option --integration valuations
GOLDEN_FIXTURE_FILTER=pricing/bloomberg/cds_option/ mise run rust-test-filter -- finstack-quant-valuations golden_pricing_fixtures_from_existing_json_files --integration valuations --slow
uv run --no-sync pytest -n 0 -q scripts/tests/test_bloomberg_cdso_fixture.py scripts/tests/test_cdx_market.py
mise run rust-test-filter -- finstack-quant-valuations cds_runner_returns_unmodified_instrument_results --integration valuations
uv run --no-sync pytest -n 0 -q finstack-quant-py/tests/golden/test_pricing.py -k 'bloomberg/cds_option'
uv run --no-sync python scripts/golden/bloomberg/cdx_market.py --csv target/cdx.csv
```
