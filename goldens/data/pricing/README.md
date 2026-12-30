# Pricing goldens

These fixtures compare engine prices and risk with Bloomberg screens, QuantLib and
published values. They use the strict `finstack_quant.golden/1` schema. The
[Rust](../../rust/) and [Python](../../python/) suites run every file here and must
agree. The [WASM](../../wasm/) suite runs a selection.

```text
goldens/data/pricing/
├── bloomberg/   # Bloomberg screens
├── published/   # Published values and cited formulas
└── quantlib/    # QuantLib
```

The directory must agree with `metadata.source`: `quantlib` belongs under
`quantlib/`; `bloomberg-api` and `bloomberg-screen` under `bloomberg/`; `formula`,
`textbook` and `intex` under `published/`. Values recorded from the engine are
[regression pins](../../../finstack-quant/valuations/tests/data/pins/README.md), not
goldens. Each directory is split by instrument, such as `bond/`, `fra/` and
`swaption/`. Bloomberg screenshots stay beside their fixtures in `screenshots/`.

Closed-form SABR smile fixtures use the same schema. They are in
`finstack-quant/models/tests/data/market_data/sabr/`.

Fixtures with an envelope market calibrate their curves first, so they also
exercise calibration. There are no calibration-only fixtures.

## Running

```bash
# Discovery, schema and fast comparisons, then every fixture
mise run goldens --filter pricing
mise run goldens --slow

# Without the list of known discrepancies
GOLDEN_IGNORE_NON_EXECUTABLE=1 mise run goldens --slow

# One Rust fixture or subtree
GOLDEN_FIXTURE_FILTER=usd_sofr_5y \
  mise run rust-test-filter -- finstack-quant-goldens golden_pricing_fixtures_bloomberg --integration pricing --slow

# One Python fixture
uv run --no-sync pytest goldens/python/test_pricing.py -k usd_sofr_5y
```

`GOLDEN_FIXTURE_FILTER` is a plain substring match against each fixture's path.
Select a single shard when filtering; the test fails if the filter matches no
fixture in that shard.

The `golden_pricing_fixtures_*` tests in [shards.rs](../../rust/tests/pricing/shards.rs)
split the Rust run by source, with Bloomberg swaptions in their own shard. They run
only in the slow suite. The Python comparisons are slow tests too.

Every run writes `target/golden-reports/golden-comparisons.csv` with the actual and
expected values, absolute and relative differences, the tolerance used and its
reason. Look there first when a fixture fails.

The Python [runner](../../python/runner.py) picks the pricing or SABR module from
`metadata.domain`. An unknown domain is an error.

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
struct definitions are in [`schema.rs`](../../rust/src/schema.rs); the Python mirror is in
[`goldens/python/schema.py`](../../python/schema.py).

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
  same calibrated market.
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

### `expected` and `tolerances`

`expected` holds the reference values and is the single
source of truth — tests never rewrite it to match model output. `tolerances`
must cover every `expected` metric, each with an `abs` and/or `rel` bound; a
`tolerance_reason` is required for any expected risk metric that is exactly zero.

### SWPM FRA risk

The [FRA reconciliation](bloomberg/fra/RECONCILIATION.md)
lists the quote inputs and shock directions for each ticket. The five
complete markets compare `dv01` and `gamma` to SWPM. The four with a separate
term basis compare `pv01` to BR01. All six use `price_instrument` directly,
including the signed `forward_pv01` check. The [cashflow checks](../../python/test_pricing.py)
compare `instrument_cashflows` directly with the [screen rows](bloomberg/fra/cashflows.csv).
The calibration provider rebuilds shifted markets from the archived quotes.

### SWPM swaption risk

The [swaption reconciliation](bloomberg/swaption/RECONCILIATION.md)
compares six normal USD SOFR tickets. The later receiver includes parallel
DV01, the key-rate total and 28 individual sensitivities. Both runners pass
the quoted curve and swaption directly to the valuation engine. The
[underlying checks](../../python/test_bloomberg_swaption.py)
use the swap and cashflow APIs.

## Validation before pricing

Both runners reject a fixture before pricing it unless:

- its directory matches `metadata.source`, and the capture and review fields are filled in
- every screenshot exists and is tracked by git, and the sources that need one have one
- `expected` and `tolerances` have the same keys, and each tolerance sets `abs` or `rel`
- each expected zero in a risk metric has a `tolerance_reason`
- a rates, fixed-income or credit fixture includes `dv01`
- the market, the instrument envelope and the metric names pass production validation

The Python suite also compares the collected `golden_path` parameters with the files
on disk before `-k` or `-m` applies, so a fixture that no test runs is an error. Use
that parameter name only in tests that call `run_golden`.

## Acceptance of pricing results

Both runners require every requested value to be present and within the
fixture's recorded tolerance. Each runner writes comparison rows before
reporting numerical mismatches. The only exception is a metric listed in
the unresolved list described below, within its recorded bound.

The [discrepancy ledger](../../known_discrepancies.json) lists the outstanding
Bloomberg comparisons, including CDX options, BHCCN callable bond measures,
SOFR cap and swap measures, and 5% payer swaption vega. Retain the Bloomberg
targets and acceptance limits while reconciling market inputs and conventions.

## Metric-specific unresolved comparisons

A few metrics retain vendor or historical reference values that the executable
runner cannot reproduce. Both layers read one strict shared file,
[`known_discrepancies.json`](../../known_discrepancies.json), with paths relative
to `goldens/data/`:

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

The Rust pricing walk implements this in `known_discrepancies`,
`unresolved_metrics_for_path`, and `classify_fixture_run` in
[`shards.rs`](../../rust/tests/pricing/shards.rs). Python mirrors it in
`_parse_unresolved_allowlist`, `_known_unresolved_metrics`, and `run_golden` in
`goldens/python/runner.py`. Python does not use whole-test
`xfail` markers.

Strict mode is enabled only when `GOLDEN_IGNORE_NON_EXECUTABLE` is one of
`1`, `true`, `yes`, or `on` (case-insensitive, surrounding whitespace ignored).
Absent, empty, `0`, and `false` do not enable strict mode. Use
`GOLDEN_IGNORE_NON_EXECUTABLE=1` to surface
every unresolved metric as a normal failure.

## Native QuantLib fixtures

Deterministic native QuantLib generators live in
[`goldens/generators/quantlib/`](../../generators/quantlib/). The package
hosts two families with different schemas and consumers:

| Family | Output | Regenerate / check |
| --- | --- | --- |
| **pricing** | [`quantlib/`](quantlib/) (`finstack_quant.golden/1`) | `uv run python -m goldens.generators.quantlib.generate --family pricing --product all` (`--check` for drift) |
| **attribution** | [`quantlib_parity/`](../../../finstack-quant/valuations/tests/data/quantlib_parity/) (T0/T1 + `expected_attribution`) | `uv run python -m goldens.generators.quantlib.generate --family attribution --product all` (`--check` for drift) |

Attribution fixtures feed valuations external parity and attribution
decomposition tests; they are not interchangeable with pricing goldens.

### Pricing family

Regenerate the committed pricing set with
`uv run python -m goldens.generators.quantlib.generate --family pricing --product all`; add `--check` to verify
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
| Variance swap | Executable | [Two independent SPX controls](../../../docs/vendor-reconciliation/variance.md). QuantLib Black premiums integrated at every dated endpoint provide the 252/251 annualized squared returns. The original C++ strip reference checks continuous replication directly in [variance_strip.rs](../../rust/tests/pricing/variance_strip.rs). Both retain the original absolute tolerance. |
| FX variance swap | Executable | QuantLib C++ `ReplicatingVarianceSwapEngine` (zero foreign rate, optional `dk` argument in `variance_reference.cpp`) on a bounded skewed EUR/USD smile; `trading_days_per_year` matches the weekday return count `N` so `(trading_days_per_year / N) × T = 1`. Tolerance sums twice Finstack's strike-step halving change plus twice the discrete daily mean-squared drift residual `(r_d - 0.5 × fair_var)² / N` |
| Range accrual (equity) | Executable | `VanillaOption` + `CashOrNothingPayoff` + `AnalyticEuropeanEngine` (undiscounted per observation, discounted once at final payment date); NPV and parallel DV01 on flat volatility. Tolerance is derived from QuantLib's exact-digital vs. 1 bp finite-width call-spread difference |
| Bond future | Executable | `BondForward` over `FixedRateBond` with matched 30/360 BondBasis curves, distinct repo financing curve, zero settlement days, an interim coupon before delivery, and a fixed conversion factor; NPV, futures price, and combined parallel DV01 |
| Fixed-income index TRS | Executable | `IborLeg` (term SOFR 3M with published first fixing) against continuous-yield carry accrual `exp(y × dt) - 1` on flat Act/365F curves; NPV and combined parallel DV01 |
| CMS spread option | Executable | `CmsSpreadCoupon` + `LognormalCmsSpreadPricer` (64 points) over `AnalyticHaganPricer` marginals against Finstack `static_replication`; NPV and DV01 of a 10Y-2Y spread call. The libraries share the lognormal-marginal Gaussian-copula model and differ only in the marginal means (QuantLib's analytic Hagan rate against Finstack's first-order adjustment); the band is twice the gap an independent conditional-Black integral predicts, and the observed gap matches it to four digits |
| CMS caplet and CMS swap | Executable | `CmsCoupon` + `NumericHaganPricer` (`GFunctionFactory.Standard`, zero mean reversion) against Finstack `static_replication`; NPV and parallel DV01. Both libraries price the same reference swap (adjusted accrual); bands are twice the gap two conventions open, predicted by an independent integral in `goldens/generators/quantlib/cms.py`: Finstack normalizes the replication by `E[h(S)]` where QuantLib uses `h(F)`, and measures the payment-delay exponent as m x Act/365F years where QuantLib counts fixed-leg periods. Observed gaps match the prediction to about 1e-5 |
| CDS tranche | Executable | QuantLib C++ `RecursiveLossModel<GaussianCopulaPolicy>` on a `Basket`, through [`goldens/generators/quantlib/cpp/tranche_reference.cpp`](../../generators/quantlib/cpp/tranche_reference.cpp) (the Python bindings expose no synthetic CDO); 3-7% tranche of a 100-name homogeneous Gaussian pool: expected tranche loss at maturity at 1e-5 relative (QuantLib's 25-point factor quadrature error), and `MidPointCDOEngine` DV01 at 1% relative for the leg-convention gap (QuantLib's own two engines differ by 5%). Regenerating it needs the C++ library and a compiler (`brew install quantlib`) |
| Floating callable bond OAS | Unsupported | QuantLib 1.42 exposes callable fixed and zero-coupon bonds, but no callable floating-rate bond |

Hazard-bond references use zero recovery because QuantLib and Finstack place
recovery payments at different points within coupon intervals. Validation
targets are set independently of current residuals: vanilla prices must agree
within 0.01-0.02 per 100, vanilla DV01 and credit CS01 within 0.1-0.5%, and
callable OAS within 1.5bp with option-adjusted DV01 within 5%. Fixtures outside
those targets remain source-backed but are parked in
[`known_discrepancies.json`](../../known_discrepancies.json) until conventions or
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
