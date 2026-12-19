# Golden Tests

Golden fixtures compare Finstack Quant outputs with Bloomberg screens,
QuantLib, independent calculations and historical regression values. Fixtures
live under `data/` and use the strict `finstack_quant.golden/1` schema. Both the Rust
runner (`tests/golden/`) and the Python bindings layer
(`finstack-quant-py/tests/golden/`) load the same JSON files and must agree.

Pricing fixtures are grouped first by golden type, then by instrument:

```text
data/pricing/
├── regression_goldens/  # Locks Finstack pricing behavior
├── quantlib/             # Compares Finstack with QuantLib
└── bloomberg/            # Compares Finstack with Bloomberg references
```

The directory must agree with `metadata.source`: `quantlib` belongs under
`quantlib/`; `bloomberg-api` and `bloomberg-screen` belong under `bloomberg/`;
formula, textbook, and Intex fixtures belong under `regression_goldens/`.
Instrument directories such as `bond/`, `fra/`, and `swaption/` live beneath
each golden type. Bloomberg screenshot evidence stays beside its fixture in an
instrument-level `screenshots/` directory. Closed-form SABR smile fixtures sit
outside the pricing tree, under `data/market_data/sabr/`.

## Running

```bash
# Rust layer, including the complete fixture walk
mise run rust-test-filter -- finstack-quant-valuations golden
mise run rust-test-filter -- finstack-quant-valuations golden --slow

# Either layer with the unresolved-metric allowlist disabled
GOLDEN_IGNORE_NON_EXECUTABLE=1 mise run rust-test-filter -- finstack-quant-valuations golden --slow

# Python layer
mise run python-build && uv run --no-sync pytest finstack-quant-py/tests/golden

# One fixture or one subtree
GOLDEN_FIXTURE_FILTER=usd_sofr_5y \
  mise run rust-test-filter -- finstack-quant-valuations golden_pricing_fixtures_bloomberg --integration valuations --slow
```

`GOLDEN_FIXTURE_FILTER` is a plain substring match against each fixture's path.
Select a single shard when filtering; the test fails if the filter matches no
fixture in that shard.

The `golden_pricing_fixtures_*` tests split the fixture walk by source, with
Bloomberg swaptions in a separate shard from the other Bloomberg fixtures.
Nextest schedules and times each group independently. They run only in
the slow suite, as does the
structured-credit DV01 repricing check in [`pricing_common.rs`](pricing_common.rs);
the schema and discovery tests in [`walk.rs`](walk.rs) and the SABR entry point
in [`sabr.rs`](sabr.rs) run on the default path. Every run writes a per-metric CSV
to `target/golden-reports/golden-comparisons.csv` with actual, expected,
absolute and relative differences, the tolerance used, and its reason — the
first place to look when a fixture fails.

Domain routing lives in [`runner.rs`](runner.rs): `volatility.sabr` goes to the
SABR runner, the dotted instrument domains listed in `is_pricing_domain` go to
the pricing runner, and any other `metadata.domain` is a hard error rather than
a silent skip.

## Schema (`finstack_quant.golden/1`)

Each fixture is one JSON object with exactly these top-level sections:

```jsonc
{
  "schema": "finstack_quant.golden/1",
  "metadata": { /* identity, provenance, valuation date, screenshots */ },
  "kind": "pricing",            // or "sabr_smile"
  /* ...kind-specific body fields (see below)... */
  "expected":   { "npv": 1039530.56, "dv01": -333.0 },
  "tolerances": { "npv": { "abs": 0.01, "tolerance_reason": "..." }, "dv01": { "abs": 1.0 } }
}
```

Unknown top-level keys and unknown `metadata` keys are rejected. The canonical
struct definitions are in [`schema.rs`](schema.rs); the Python mirror is in
[`finstack-quant-py/tests/golden/schema.py`](../../../../finstack-quant-py/tests/golden/schema.py).

### `metadata`

`name`, `domain`, `description`, `valuation_date` (YYYY-MM-DD), `source`
(`quantlib` | `bloomberg-api` | `bloomberg-screen` | `intex` | `formula` |
`textbook`), `source_detail`, `captured_by`, `captured_on`, `last_reviewed_by`,
`last_reviewed_on`, `review_interval_months`, `regen_command`, and optional
`screenshots`. `bloomberg-screen` and `intex` sources require at least one
screenshot under a `screenshots/` directory next to the fixture.

### `kind: "pricing"`

Instrument-pricing body:

- `model` — pricing model for NPV and all metrics without an explicit selector.
- `metric_models` — optional map from exact non-NPV keys in `expected` to
  concrete model names. Both runners group requests by model and reuse the
  same calibrated market. For example, the ABS and CLO fixtures request
  `cs01` and `z_spread` under `discounting`, while NPV, DV01 and
  `expected_loss` use `structured_credit_stochastic`.
- `market` — a tagged union, exactly one of:
  - `{ "kind": "snapshot", "data": { /* MarketContext */ } }`
  - `{ "kind": "envelope", "envelope": { /* CalibrationEnvelope */ } }`
- `instrument` — a `finstack_quant.instrument/1` envelope.

The requested metric list is **derived** from the `expected` keys (each key's
base name before `::`, excluding `npv`); there is no separate `metrics` field.

### `kind: "sabr_smile"`

The SABR body contains `alpha`, `beta`, `nu`, `rho`, optional `shift`,
`forward`, `time_to_expiry`, `quote_type` and `strikes` (`[{ "key": "...", "strike": ... }]`).
Use `normal` for absolute volatility in forward units, or `black_lognormal`
or `shifted_black_lognormal` for relative volatility. The shifted convention
requires an explicit displacement. Strike keys must match `expected` exactly.
The models crate owns `tests/data/market_data/sabr/` and `tests/models/sabr_golden.rs`.

### `expected` and `tolerances`

`expected` holds the reference values and is the single
source of truth — tests never rewrite it to match model output. `tolerances`
must cover every `expected` metric, each with an `abs` and/or `rel` bound; a
`tolerance_reason` is required for any expected risk metric that is exactly zero.

### SWPM FRA risk

The [FRA reconciliation](data/pricing/bloomberg/fra/RECONCILIATION.md)
lists the quote inputs and shock directions for each ticket. The five
complete markets compare `dv01` and `gamma` to SWPM. The four with a separate
term basis compare `pv01` to BR01. All six use `price_instrument` directly,
including the signed `forward_pv01` check. The [cashflow checks](../../../../finstack-quant-py/tests/golden/test_pricing.py)
compare `instrument_cashflows` directly with the [screen rows](data/pricing/bloomberg/fra/cashflows.csv).
The calibration provider rebuilds shifted markets from the archived quotes.

### SWPM swaption risk

The [swaption reconciliation](data/pricing/bloomberg/swaption/RECONCILIATION.md)
compares six normal USD SOFR tickets. The later receiver includes parallel
DV01, the key-rate total and 28 individual sensitivities. Both runners pass
the quoted curve and swaption directly to the valuation engine. The
[underlying checks](../../../../scripts/tests/test_bloomberg_swaption.py)
use the swap and cashflow APIs.

## Acceptance of pricing results

Both runners require every requested value to be present and within the
fixture's recorded tolerance. Each runner writes comparison rows before
reporting numerical mismatches. The only exception is a metric listed in
the unresolved list described below, within its recorded bound.

The outstanding Bloomberg comparisons are the [BHCCN option value and
option-free yield](data/pricing/bloomberg/bond/RECONCILIATION.md), the
[SOFR cap NPV](data/pricing/bloomberg/cap_floor/RECONCILIATION.md)
and [5% payer swaption vega](data/pricing/bloomberg/swaption/RECONCILIATION.md).
Retain the original targets while reconciling market inputs and conventions.

## Metric-specific unresolved comparisons

A few metrics retain vendor or historical reference values that the executable
runner cannot reproduce. Both layers read one strict shared file,
[`known_non_executable.json`](known_non_executable.json), with paths relative
to `data/`:

```jsonc
{
  "description": "why this allowlist exists",
  "fixtures": [
    {
      "path": "pricing/example/vendor_fixture.json",
      "description": "fixture-level benchmark summary",
      "metrics": [
        {
          "metric": "dv01",
          "reason": "why the vendor target must remain authoritative",
          "evidence": "Reference USD 100.00 versus USD 99.25 on the reconstructed curve",
          "max_abs_diff": 0.75
        }
      ]
    }
  ]
}
```

The schema is closed at the root, fixture, and metric levels. Unknown fields,
invalid types, blank required strings, duplicate fixture paths, and duplicate
metric keys are fatal. Every path must resolve to a valid fixture and every
listed metric must exist in that fixture's `expected` map.

Each `max_abs_diff` is the recorded absolute gap rounded up to the next
display unit (one cent for cash, 0.0001 bp for the forward spread, 0.0001 for
unitless delta). It limits the discrepancy eligible for a warning. The original
fixture tolerances still determine the comparison and the CSV pass flag.

- A larger or non-finite discrepancy fails the test.
- A listed metric that passes or disappears fails as a stale entry.
- Unlisted mismatches, missing fixtures and execution errors always fail.

The Rust pricing walk implements this in `known_non_executable`,
`unresolved_metrics_for_path`, and `classify_fixture_run` in
[`pricing.rs`](pricing.rs). Python mirrors it in
`_parse_unresolved_allowlist`, `_known_unresolved_metrics`, and `run_golden` in
`finstack-quant-py/tests/golden/conftest.py`. Python does not use whole-test
`xfail` markers.

Strict mode is enabled only when `GOLDEN_IGNORE_NON_EXECUTABLE` is one of
`1`, `true`, `yes`, or `on` (case-insensitive, surrounding whitespace ignored).
Absent, empty, `0`, and `false` do not enable strict mode. Use
`GOLDEN_IGNORE_NON_EXECUTABLE=1` to surface
every unresolved metric as a normal failure.

### Checking historical runner captures

Some files in `regression_goldens/` retain the original runner in their
capture history. A replay can detect drift. For a numerical check, use the
trade, quotation units, date and parameter set in the named JSON and reproduce
the controls separately from the pricer. Never write a replayed price back as
an expectation. The following methods apply to the 27 synthetic cases
identified below. All use the fixture's existing per-metric acceptance bounds.
The calculation of a reference belongs outside the test suite.

| Case under `regression_goldens/` | Independent basis for the recorded values |
| --- | --- |
| `equity_option/bs_*`, `equity_future/spx_es_3m` | Black–Scholes–Merton and settlement carry, log-linear discount factors and interpolation of the supplied volatility grid. |
| `equity_option/aapl_*` | One-year SOFR bootstrap, vega-weighted lognormal SABR calibration and raw SVI fitted by Levenberg–Marquardt with a 300-iteration budget per slice. Use Black–Scholes–Merton for prices and Greeks. An exact smile interpolant gives a different result from the declared finite-iteration fit. |
| `fx_option/gk_*`, `fx_swap/eurusd_fx_swap_3m` | QuantLib 1.43 BlackCalculator and BlackDeltaCalculator with interpolated volatility, ACT/365F log-linear discount factors and signed spot-converted cashflows. Use the contractual strike even where the filename describes an approximate delta. |
| `ir_future/sofr_*`, `bond_future/ust_ty_10y_front_month` | ACT/360 forward carry, Treasury interim coupon and delivery cash, NYSE T+1 and 30/360 accrual. The conversion factor and zero convexity adjustments are inputs. |
| `irs/usd_5y_term_irs_self_test` | Independent USD OIS bootstrap and simultaneous eight-quote term fit. See the linked quote risk convention in the JSON. |
| `inflation_linked_bond/inflation_linked_bond_5y`, `inflation_swap/inflation_zc_swap_5y` | Lagged monthly CPI, log-linear CPI levels, ACT/365F discounting, semiannual real dirty yield, Fisher annual breakeven and symmetric one-basis-point risk. |
| `inflation_swap/usd_5y_zcis_self_test` | Twelve-quote OIS bootstrap with a one-business-day cutoff, then the five-year CPI quote against the fixed leg. This matched maturity does not exercise interpolation between CPI pillars. |
| `cds/usd_5y_cds_self_test`, `cds_tranche/cdx_ig_5y_3_7_mezz` | Clean CDS hazard bootstrap, two-business-day default settlement for the CDS, conditional binomial pool losses and Gaussian quadrature for the tranche. DV01 shifts OIS quotes for the calibrated CDS and continuous zero rates for the uncalibrated CDX. |
| `convertible/conv_bond_*`, `term_loan/term_loan_b_5y_floating` | USD OIS and three-month term bootstraps with dated debt and conversion cashflows or twenty quarterly loan coupons. Both conversion contracts specify ten shares for USD 1 million face. Neither tests at-the-money exercise despite the historical filename. |
| `structured_credit/abs_credit_card_senior`, `structured_credit/clo_mezzanine_base_case` | Independent two-curve bootstrap from the twenty original rate quotes, then scheduled collateral, recoveries, principal and interest in a 45-month ledger. Only the CLO can use principal for senior coupons. Check the dirty quote at a 10% spread and the signed credit and curve sensitivities. |

## Native QuantLib fixtures

Deterministic native QuantLib generators live in
[`scripts/golden/quantlib/`](../../../../scripts/golden/quantlib/). The package
hosts two families with different schemas and consumers:

| Family | Output | Regenerate / check |
| --- | --- | --- |
| **pricing** | [`data/pricing/quantlib/`](data/pricing/quantlib/) (`finstack_quant.golden/1`) | `uv run python -m scripts.golden.quantlib.generate --family pricing --product all` (`--check` for drift) |
| **attribution** | [`../data/quantlib_parity/`](../data/quantlib_parity/) (T0/T1 + `expected_attribution`) | `uv run python -m scripts.golden.quantlib.generate --family attribution --product all` (`--check` for drift) |

Attribution fixtures feed valuations external parity and attribution
decomposition tests; they are not interchangeable with pricing goldens.

### Pricing family

Regenerate the committed pricing set with
`uv run python -m scripts.golden.quantlib.generate --family pricing --product all`; add `--check` to verify
committed fixtures have not drifted.

| Product | Status | Native QuantLib API |
| --- | --- | --- |
| FRA | Executable | `ForwardRateAgreement` |
| SOFR future helper | Executable | `SofrFutureRateHelper` |
| Fixed risk-free bond | Executable | `FixedRateBond` |
| Fixed zero-recovery hazard bond | Executable | `RiskyBondEngine` |
| Bond analytics (seasoned bullet, zero coupon, amortizing) | Executable | `BondFunctions` yield, Macaulay and modified duration, convexity (divided by 100, Finstack's Bloomberg convention) and accrued at a quoted clean price; DV01 is Finstack's documented yield-basis `-dirty x modified duration x 1bp` (QuantLib's `basisPointValue` is not that product). The bullet and zero pay on unadjusted dates, since Finstack's street yield counts unadjusted coupon periods while QuantLib times each cashflow to its payment date. Every metric agrees to about 1e-13 |
| Floating risk-free bond | Parity deferred | `FloatingRateBond`; price and parallel DV01 exceed validation targets |
| Floating zero-recovery hazard bond | Parity deferred | `FloatingRateBond` + `RiskyBondEngine`; CS01 passes, price and parallel DV01 do not |
| Fixed callable bond OAS | Parity deferred | `CallableFixedRateBond` + Hull-White tree; OAS passes, option-adjusted DV01 does not |
| European equity option | Executable | `VanillaOption` + `AnalyticEuropeanEngine`; NPV, delta, gamma, vega, and rho |
| European FX option | Executable | `GarmanKohlagenProcess` + `AnalyticEuropeanEngine`; NPV, three delta conventions, gamma, vega, and domestic/foreign rho |
| EUR/USD cash digital option | Executable | `CashOrNothingPayoff` + `AnalyticEuropeanEngine`; Garman-Kohlhagen NPV |
| EUR/USD barrier option | Executable | `BarrierOption` + `AnalyticBarrierEngine`; continuous zero-rebate up-and-out call NPV |
| Nikkei USD quanto option | Executable | `QuantoVanillaOption` + `QuantoEuropeanEngine`; fixed-conversion call NPV |
| Black caplet | Executable | `Cap` + `BlackCapFloorEngine`; NPV, vega, and parallel DV01 |
| Four-period Black cap | Executable | `Cap` + `BlackCapFloorEngine`; quarterly NPV, vega, and parallel DV01 |
| Bachelier floorlet | Executable | `Floor` + `BachelierCapFloorEngine`; negative-rate NPV, vega, and parallel DV01 |
| Black European swaption | Executable | `Swaption` + `BlackSwaptionEngine`; NPV, vega, and parallel DV01 |
| Bachelier European swaption | Executable | `Swaption` + `BachelierSwaptionEngine`; NPV, vega, and parallel DV01 |
| EUR/USD forward | Executable | `FxForward` + `DiscountingFxForwardEngine`; USD NPV, FX01, and parallel DV01 |
| Continuous barrier option | Executable | `BarrierOption` + `AnalyticBarrierEngine`; non-degenerate down-and-out call NPV |
| Discrete geometric Asian option | Executable | `DiscreteAveragingAsianOption` + `AnalyticDiscreteGeometricAveragePriceAsianEngine`; actual-fixing-time NPV |
| Discrete arithmetic Asian option | Executable | `DiscreteAveragingAsianOption` + `TurnbullWakemanAsianEngine`; future-fixing NPV |
| Continuous fixed-strike lookback option | Executable | `ContinuousFixedLookbackOption` + `AnalyticContinuousFixedLookbackEngine`; OTM direct-formula NPV |
| Continuous floating-strike lookback option | Executable | `ContinuousFloatingLookbackOption` + `AnalyticContinuousFloatingLookbackEngine`; fresh-trade NPV |
| Single-name CDS | Executable | `CreditDefaultSwap` + `IsdaCdsEngine`; decomposition, par spread, DV01, and direct-hazard CS01 |
| USD deposit | Executable | `LogLinearInterpolation` and QuantLib day counts; holder-view NPV, par rate, and parallel DV01 |
| Term-SOFR IRS | Executable | `VanillaSwap` + `DiscountingSwapEngine`; NPV, par rate, and parallel DV01. QuantLib's `Schedule` accrues on adjusted dates, so the fixture sets `adjust_fixed_accrual_dates` and `adjust_float_accrual_dates` (Finstack's default is unadjusted) |
| SOFR OIS | Executable | `OvernightIndexedSwap` + `DiscountingSwapEngine`; daily compounding in arrears, two-day payment lag; NPV, par rate, and parallel DV01 at 1e-6 for the compounding residual |
| American equity option (tree) | Executable | `BinomialVanillaEngine('lr', 201)`, the same Leisen-Reimer tree Finstack's `black76` model uses for American exercise; NPV and Greeks at Finstack's bump-and-reprice stencils, put and high-dividend call |
| Bermudan equity option (tree) | Executable | `BinomialVanillaEngine('lr', 201)` with `BermudanExercise` on quarterly dates, the same tree Finstack's `black76` model uses for Bermudan exercise; NPV and Greeks at Finstack's bump-and-reprice stencils |
| Equity option with cash dividends | Executable | `AnalyticDividendEuropeanEngine`, the escrowed-dividend Black-Scholes model Finstack applies to `discrete_dividends`; NPV, delta, gamma, vega and rho |
| American equity option (PDE) | Executable | `QdFpAmericanEngine` high-precision reference for the 1D PDE; BDF2 with an implicit penalty on square-root-graded time levels converges at second order, 0.4bp of price off on the production grid (QuantLib's own FD engine on the same grid is first order, at about 4.5bp) |
| Variance swap | Executable | QuantLib C++ `ReplicatingVarianceSwapEngine` through [`scripts/golden/quantlib/cpp/variance_reference.cpp`](../../../../scripts/golden/quantlib/cpp/variance_reference.cpp) (the Python bindings have no variance swap), on a strike grid sixteen times finer than the fixture surface; Finstack's trapezoidal Carr-Madan replication on the surface grid converges to it at second order, and the band is twice the change when Finstack's strike step halves. No dividend yield: QuantLib's strip takes the forward as spot over the discount factor |
| FX variance swap | Executable | QuantLib C++ `ReplicatingVarianceSwapEngine` (zero foreign rate, optional `dk` argument in `variance_reference.cpp`) on a bounded skewed EUR/USD smile; `trading_days_per_year` matches the weekday return count `N` so `(trading_days_per_year / N) × T = 1`. Tolerance sums twice Finstack's strike-step halving change plus twice the discrete daily mean-squared drift residual `(r_d - 0.5 × fair_var)² / N` |
| Range accrual (equity) | Executable | `VanillaOption` + `CashOrNothingPayoff` + `AnalyticEuropeanEngine` (undiscounted per observation, discounted once at final payment date); NPV and parallel DV01 on flat volatility. Tolerance is derived from QuantLib's exact-digital vs. 1 bp finite-width call-spread difference |
| Bond future | Executable | `BondForward` over `FixedRateBond` with matched 30/360 BondBasis curves, distinct repo financing curve, zero settlement days, an interim coupon before delivery, and a fixed conversion factor; NPV, futures price, and combined parallel DV01 |
| Fixed-income index TRS | Executable | `IborLeg` (term SOFR 3M with published first fixing) against continuous-yield carry accrual `exp(y × dt) - 1` on flat Act/365F curves; NPV and combined parallel DV01 |
| CMS spread option | Executable | `CmsSpreadCoupon` + `LognormalCmsSpreadPricer` (64 points) over `AnalyticHaganPricer` marginals against Finstack `static_replication`; NPV and DV01 of a 10Y-2Y spread call. The libraries share the lognormal-marginal Gaussian-copula model and differ only in the marginal means (QuantLib's analytic Hagan rate against Finstack's first-order adjustment); the band is twice the gap an independent conditional-Black integral predicts, and the observed gap matches it to four digits |
| CMS caplet and CMS swap | Executable | `CmsCoupon` + `NumericHaganPricer` (`GFunctionFactory.Standard`, zero mean reversion) against Finstack `static_replication`; NPV and parallel DV01. Both libraries price the same reference swap (adjusted accrual); bands are twice the gap two conventions open, predicted by an independent integral in `scripts/golden/quantlib/cms.py`: Finstack normalizes the replication by `E[h(S)]` where QuantLib uses `h(F)`, and measures the payment-delay exponent as m x Act/365F years where QuantLib counts fixed-leg periods. Observed gaps match the prediction to about 1e-5 |
| CDS tranche | Executable | QuantLib C++ `RecursiveLossModel<GaussianCopulaPolicy>` on a `Basket`, through [`scripts/golden/quantlib/cpp/tranche_reference.cpp`](../../../../scripts/golden/quantlib/cpp/tranche_reference.cpp) (the Python bindings expose no synthetic CDO); 3-7% tranche of a 100-name homogeneous Gaussian pool: expected tranche loss at maturity at 1e-5 relative (QuantLib's 25-point factor quadrature error), and `MidPointCDOEngine` DV01 at 1% relative for the leg-convention gap (QuantLib's own two engines differ by 5%). Regenerating it needs the C++ library and a compiler (`brew install quantlib`) |
| Floating callable bond OAS | Unsupported | QuantLib 1.42 exposes callable fixed and zero-coupon bonds, but no callable floating-rate bond |

Hazard-bond references use zero recovery because QuantLib and Finstack place
recovery payments at different points within coupon intervals. Validation
targets are set independently of current residuals: vanilla prices must agree
within 0.01-0.02 per 100, vanilla DV01 and credit CS01 within 0.1-0.5%, and
callable OAS within 1.5bp with option-adjusted DV01 within 5%. Fixtures outside
those targets remain source-backed but are parked in
[`known_non_executable.json`](known_non_executable.json) until conventions or
model risk are aligned; strict golden runs continue to fail on those gaps.

The analytical option fixtures use absolute tolerances of 1e-7 for equity, FX,
cap/floor, and swaption outputs. FX-forward NPV and risk retain one-cent
financial tolerances. Equity theta is intentionally excluded because QuantLib's
analytic `thetaPerDay` and Finstack's one-calendar-day market roll are different
contracts. Cap/floor and swaption implied volatility are excluded because the
metric requires an externally supplied market price; feeding the generated NPV
back into the fixture would be circular.

The second-wave exotic fixtures compare closed-form NPV at `1e-7` absolute
tolerance. The fixed-strike lookback case is deliberately out of the money so
it exercises the direct Conze-Viswanathan formula. The separate
`observed_max >= strike` decomposition currently differs materially from
QuantLib and is not hidden by a broader tolerance.

Third-wave analytical FX and exotic fixtures also use `1e-7` absolute NPV
tolerance. The full cap uses the same strict numerical-parity tolerance for its
four-period aggregate and risk outputs. The single-name CDS and deposit are
registered in the same unified generator while preserving their original
valuation dates, committed market curves, holder-view deposit treatment, and
canonical Finstack risky-annuity definitions.
