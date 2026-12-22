# CDX North America Series 47 on December 16, 2026

The four JSONs run through the shared Rust and Python `credit.cds_index`
pricing tests. Each uses Bloomberg CDSW's ISDA Standard Upfront Model (I)
screen for a USD 10 million protection buyer. Prices are points per 100
of face. Negative cash means the buyer receives cash at settlement.

| CDSW case | Trade input | Spread (bp) | Price | Principal (USD) | Cash (USD) | Prob |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| [IG CBBT Ask](screenshots/cdx_ig_47_cbbt_ask__main.png) | 61.85 bp | 61.8500 | 101.68877461 | −168,877 | −193,044 | 0.0508 |
| [IG manual](screenshots/cdx_ig_47_manual__main.png) | 65 bp | 65.0000 | 101.54737328 | −154,737 | −178,904 | 0.0533 |
| [HY CBBT Bid](screenshots/cdx_hy_47_cbbt_bid__main.png) | 104.6872 | 382.4057 | 104.68720000 | −468,720 | −589,553 | 0.2413 |
| [HY manual](screenshots/cdx_hy_47_manual__main.png) | 102 | 448.7133 | 102.00000000 | −200,000 | −320,833 | 0.2768 |

## Inputs and comparison basis

- Both series have factor 1, quarterly ACT/360 coupons, Following payments,
  September 21, 2026 first accrual and December 20, 2031 maturity. IG has a
  100 bp coupon and 40% recovery. HY has a 500 bp coupon and 30% recovery.
  Version 1 and the 125/100 name counts follow the index presets. These
  single-curve valuations use no individual constituent data.
- The credit calibration uses the single maturity row of each CDSW trade.
  The [IG](screenshots/cdx_ig_47__index_curve.png) and
  [HY](screenshots/cdx_hy_47__index_curve.png) CDSD views identify the series
  and quote units. They show different five-year quotes. Mixing them into
  the calibration would change the trade being checked.
- All cases bootstrap the 19 [S531 Mid rates](screenshots/usd_s531_mid_20261216.png)
  with `USD-ISDA-OIS`, ACT/360 deposits through six months and annual swaps,
  spot T+2, weekends only, no payment lag and log-linear discount factors.
  These conventions reconstruct the curve. The screen supplies the rates.
- The fixtures follow the [S&P Global CDX quoting conventions](https://www.spglobal.com/spdji/en/documents/methodologies/methodology-itraxx-cdx-tr-er-return-indices.pdf#page=10).
  IG supplies `cds_quoted_spread` in basis points and solves for price.
  HY supplies the clean price as `cds_upfront` with `upfront_basis = clean`
  and `plan.settings.hazard_curve.index_settlement = true`. The signed
  fraction is `1 − price / 100`, giving −0.046872 or −0.02. The spread
  displayed by CDSW is an expected output only.
- Calibration and pricing share the dated ISDA schedule with single-name
  CDS. Protection pays at default (`settlement_delay = 0`). Clean upfront
  and accrued rebate settle at T+3 business days on the regional calendar.
  The Python test rebuilds each trade with `CdsIndex.from_preset` without
  overrides or screen metadata.

## From settlement to valuation date

For face `N`, let `P = N × (1 − price / 100)` and
`A = −N × coupon_bp / 10000 × 87 / 360`. The 87 days include December 16.
CDSW shows principal `P`, accrued `A` and December 21 cash `P + A`, rounded
separately to whole dollars. Use the full price precision before rounding.
Whole-index default exposure is `N × (1 − recovery) − P`. Finstack's
`jump_to_default` measures one name. With `D` below, the manual cases give
`[N × (1 − recovery) + A − D × (P + A)] / names`: 49,237.066675 for one
of 125 IG names and 71,998.135055 for one of 100 HY names (`A` is negative
for the buyer).

The first deposit runs December 18 to January 18. The five-day discount
factor is `D = (1 + 0.04194 × 31 / 360)^(−5/31)`. Both the invoice and
the rebate settle on December 21. The clean `npv` target is
`D × (P + A) − D × A = D × P`, consistent with the
[ISDA converter specification, pp. 3–4](https://www.cdsmodel.com/assets/cds-model/docs/ISDA%20Standard%20CDS%20Contract%20Converter%20Specification%20-%20Sept%204%2C%202009.pdf#page=3).
No upfront is booked on the index. The `expected_loss` target is
`N × (1 − recovery) × Prob`.

## HY CBBT price reconciliation

The original comparison put the accrued rebate on the valuation date.
This overstated the clean target by USD 70.2382. The old model mark of
−468,309.4612 was USD 67.8422 above that target and USD 138.0804 above
the correctly discounted principal of −468,447.5417.

The old fit used a par CDS with delayed default payment. It also required
survival through intermediate coupon payment dates. The conventional
index schedule pays protection at default, measures intermediate coupon
survival through the preceding close, includes the final maturity day
and uses a half-day adjustment for ACT/360 accrual on default. Refitting
credit on that schedule changes both protection and premium.

| Series 47 | CDSW principal before rounding (USD) | Repriced principal (USD) | Difference (USD) |
| --- | ---: | ---: | ---: |
| IG CBBT Ask | −168,877.461 | −168,877.46095 | +0.00005 |
| IG manual | −154,737.328 | −154,737.32771 | +0.00029 |
| HY CBBT Bid | −468,720.000 | −468,720.00000 | 0.00000 |
| HY manual | −200,000.000 | −200,000.00001 | −0.00001 |

## Price and spread tolerances

All four clean PV checks allow USD 0.0005, half the last digit of the
eight-decimal price on USD 10 million. For HY this checks the fit and
discounting of the input price. The independent conversion check is the
implied spread. Using the rounded screen spreads as HY inputs previously
introduced USD 0.0574 and USD 0.1006 of PV error.

| Series 47 | Clean PV less discounted CDSW principal (USD) | Absolute PV limit (USD) |
| --- | ---: | ---: |
| IG CBBT Ask | +0.000049 | 0.0005 |
| IG manual | +0.000288 | 0.0005 |
| HY CBBT Bid | <0.000001 in magnitude | 0.0005 |
| HY manual | −0.000005 | 0.0005 |

Starting from the two HY prices gives 382.40571387 and 448.71327462 bp.
Both reproduce CDSW within 0.00005 bp. Refitting a supplied IG spread
has a numerical tolerance of 1e-8 bp. Expected loss keeps the half-tick bounds
of USD 300 for IG and USD 350 for HY implied by four-decimal probability.

## Independent checks and remaining differences

An independent reference run used QuantLib 1.43's ISDA engine with the
reconstructed S531 discount factors and a flat hazard fit. The JSONs
store the resulting central PV risk references. The settlement amounts
and one-sided risks remain archived screen observations. The runners
compare only the native valuation results and perform no conversions.

The Rust and Python goldens request the standard index metrics on the
original market. The preset test also prices an unlabelled index with
those same quotes. The credit calibration stores both the original
upfronts and the full-precision par spread for each pillar. For an index
curve containing upfronts, the pricer replays those spreads at the base
rates and recovery before shocking either input. This keeps the original
price fit intact and holds spreads fixed for DV01, bucketed DV01 and
recovery01. Spread-quoted IG curves retain their quoted spreads.

The reference run solved for the HY spread from price. The CDSW
spread measure uses the change in principal for +1 bp. Its IR measure
uses the central change in principal under ±1 bp S531 shocks. Native
CS01 and DV01 measure central PV changes. Each shocked principal carries
its own settlement discount factor in the PV comparison. Recovery risk
uses the central PV change under ±1 percentage point recovery shocks on
both sides. The JSONs check risk to USD 0.005.

| Series 47 | CDSW spread DV01 | PV CS01 | CDSW IR DV01 | PV DV01 | CDSW recovery (1%) | PV recovery01 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| IG CBBT Ask | 4,492.79 | 4,491.98 | 41.02 | 41.23 | 70.00 | 70.00 |
| IG manual | 4,481.48 | 4,480.67 | 37.57 | 37.76 | 67.37 | 67.37 |
| HY CBBT Bid | 4,139.88 | 4,138.83 | 109.03 | 109.62 | 848.21 | 848.21 |
| HY manual | 3,964.06 | 3,963.05 | 46.09 | 46.34 | 421.04 | 421.04 |

QuantLib's IG principals differed from CDSW by USD 0.00223 and USD 0.00191.
The native IG checks use the full price precision. No case uses an unresolved-metric exception.

## Reproduce

Run from the repository root with the Python extension built.

```sh
GOLDEN_FIXTURE_FILTER=bloomberg/cds_index mise run rust-test-filter -- finstack-quant-valuations golden_pricing_fixtures_bloomberg --integration valuations --slow
PYTEST_ADDOPTS='-k "bloomberg and cds_index"' mise run python-test-file -- finstack-quant-py/tests/golden/test_pricing.py
```
