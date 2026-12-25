# Vendor reconciliation on December 20, 2026

**One comparison closed. Four Bloomberg comparisons remain open.** The user approved the V1 reference correction and retirement after strict verification. No other input, reference, numerical allowance or warning ceiling changed. The [warning ledger](../../finstack-quant/valuations/tests/golden/known_benchmark_discrepancies.json) still fails on a missing metric, stale entry, nonfinite result or larger mismatch.

The [comparison record](comparisons.csv) contains before and after fixture hashes, dated models, original and current targets, unrounded host observations, allowances, warning ceilings and strict verdicts. The pricing outputs below are from the Rust engine through the installed Python extension. The native CSV rounds actuals to 12 decimal places for display. Both runners test the original floating-point values. All amounts are USD unless stated otherwise.

| ID | Observed production result | Reference | Unchanged acceptance | Disposition |
| --- | ---: | ---: | --- | --- |
| [V1](variance.md) · annual decimal SPX variance | 0.05093521255774943 | 0.05091971890924 | absolute 0.000023149141326173073 | Pass. Retired after both strict checks. |
| [B1](bond.md) · BHCCN holder option | −19533.7134231003 | −19800 | absolute 10 | Blocked. The settlement screen's half-tick alone is 50. |
| [B2](bond.md) · option-free decimal yield | 0.08821598780189072 | 0.08815 | absolute 0.000005 | Blocked. The independently verified inversion needs a different straight price. |
| [C1](cap.md) · SOFR cap PV | 257834.9977767681 | 258327.94 | absolute 1 or relative 0.00001 | Blocked. Calibration provenance is incomplete. All 20 payment comparisons miss. |
| [S1](swaption.md) · payer vega per 0.01 absolute Normal volatility | 144483.74032970396 | 144508 | absolute 5 | Blocked. The exact screen shock and units of normalization are unverified. |

## Interpretation

- **V1.** The old reference 0.050716547628677736 still checks continuous replication directly. QuantLib Black premiums at the 252 scheduled closes supply the independent 251 squared-return moments. The approved update applies only to the discrete metric. Both comparisons use the same absolute allowance.
- **B1 and B2.** QuantLib independently verifies the settlement yield calculation. Neither the May 1 information set nor the displayed May 5 prices establish an exact common straight value. The [bond experiment](bond-grid.md) also isolates a numerical exercise issue. Matching the two grids alone exceeded both existing warning ceilings. Strict dated placement rejects the requested 200 steps and 14 existing bond cases. These changes remain isolated from production. The exact tree control and the original market comparisons remain active.
- **C1.** The [Hull–White model](../../finstack-quant/models/src/rates/hull_white.rs) groups repeated fixing exposures and accumulates independent state innovations with scaled arithmetic. The [cap pricer](../../finstack-quant/valuations/rates/src/cap_floor/hw_pricer/pricer.rs) validates the fixing horizon and parameter source. A scalar override cannot obscure a fitted schedule for that strip. The [theta calculation](../../finstack-quant/valuations/rates/src/cap_floor/metrics/theta.rs) realizes opening forwards privately through the rolled value date, leaving the actual publication clock in force for ordinary pricing. Independent conditional Gaussian integration moves the price 35.76 farther from SWPM at the recorded sigma. The historical sigma was retained without fitting to the acceptance data.
- **S1.** An independent 25-quote Curve 490 calibration and Bachelier calculation support the existing analytic Greek. A one-sided shift is a possible explanation of the screen observation. The calculation retains the analytic definition until the actual scenario is established.

## Reproduction and limits

The starting checkout was Finstack Quant 0.11.0 at `7d7c640a6f69e963651156e4022c9be5b3225c97` with prior uncommitted work. Local evidence under `target/vendor-reconciliation/` includes the original diff and file hashes, source screenshots and companion file hashes in `fixtures.sha`, package hashes, normal and strict logs and archived CSVs. These local build artifacts are outside version control. The [isolated bond candidate](bond-candidate.patch) and its [before and after file hashes](bond-sources.json) are archived separately.

[Python](../../finstack-quant-py/tests/test_vendor_reconciliation.py) and [WASM](../../finstack-quant-wasm/tests/facade/vendor_reconciliation.test.mjs) exercise the public pricing entry points against independent controls. Each host also ran 35 requests covering original and reversed bundles, omitted metrics and individual metrics. Native and Python have strict golden runners. WASM uses the public facade and shares the independent controls. Small floating-point differences between host captures are visible in the CSV. Host agreement alone cannot establish a vendor target.

Run the [independent SPX generator](variance.md), [swaption generator](swaption.md), and the following checks from the repository root. The first command runs the normal gate, including the slow suites. The last two commands deliberately expose the unresolved differences. Archive `target/golden-reports/golden-comparisons.csv` after each run because a later run replaces rows.

```sh
mise run all --full
GOLDEN_IGNORE_NON_EXECUTABLE=1 mise run rust-test-filter -- finstack-quant-valuations golden_pricing_fixtures_ --integration valuations --slow
GOLDEN_IGNORE_NON_EXECUTABLE=1 uv run --no-sync pytest -q finstack-quant-py/tests/golden/test_pricing.py scripts/tests/test_bloomberg_rates_fixtures.py scripts/tests/test_bloomberg_swaption.py
```

## Qualification results

The original four fixtures contributed 23 metrics per runner. Normal and strict replay preserved all 23 identities. Baseline strict replay failed five comparisons. With the approved V1 change, all-source strict replay in each runner executed 715 pricing metrics from 186 files. Exactly B1, B2, C1 and S1 failed. The other **711 passed**. In Rust, the QuantLib and regression suites passed and the Bloomberg suite reported all four failures. Python reported three failing pricing fixtures plus the separate 20-payment cap test, with 241 tests passing. All 17 companion tests passed in normal mode.

All 16 focused Python tests and 15 WASM facade tests passed on the rebuilt packages. The Python extension SHA-256 was `9dbc2d199eacc9d9d779bca7c7b21cf261f52c2ff2e5dc8266217a3e10fccffa` and the WASM module SHA-256 was `b003ab185853866e47205f08c91a74eb2c8533488dbdc722ae7ca41ae222c873`. Reversing bundles, requesting a single metric and omitting optional metrics preserved the corresponding results within each host.

The normal workspace gate `mise run all --full` exited successfully. The regular suites passed 18,345 Rust and 9,092 Python tests. WASM passed 247 module tests and 2,116 facade tests. All 139 notebooks, documentation checks and doctests passed. The slow suites passed 192 Rust and 351 Python tests, with four expected Python warnings. The normal and strict reports matched on every pricing key, reported actual, reference and tolerance on each host. Strict mode still fails the four unresolved metrics.

All 45 scoped release checks passed. They covered the strict SPX golden, four independent variance controls, five bond and swaption controls, three weighted-state tests, 19 Hull–White cap pricing tests and 13 theta tests. This release selection exercised the independent model checks. The unfiltered strict results above are from the workspace development builds.
