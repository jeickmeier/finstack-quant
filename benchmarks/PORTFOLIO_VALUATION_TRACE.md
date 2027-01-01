# Portfolio valuation and risk trace

The workload is a USD book on 1 January 2025 with five funds and 250 holdings across
17 instrument types. It includes 164 deposits, 12 bonds, 12 swaps, 12 single-name
CDS, 12 equities, 12 equity options and two index tranches. The remaining positions
exercise FX, inflation, optional and structured products. See the
[fixture](../finstack-quant/portfolio/benches/bench_common.rs) and
[trace cases](../finstack-quant/portfolio/benches/portfolio_valuation.rs).

After the workspace checks finished, the four-worker median for PV plus
DV01 fell from **33.57 ms to 13.27 ms** against the intermediate correctness
build. PV alone was effectively unchanged at 11.19 ms and 11.14 ms.
The full book retained USD 222,610,776.75 of NAV and 247 DV01-bearing rows.
The [final controls](#final-controls) separate these measurements from runs
that overlapped compilation. See the [test results](#final-workspace-checks)
for the verified scope.

## Numerical acceptance

| Case | Required outcome | Regression owner |
| --- | --- | --- |
| Overnight projection with independent collateral | A 10 bp source move produces USD 45,473.487730 of P&L under selective, scenario and fresh pricing. | [Portfolio](../finstack-quant/portfolio/tests/portfolio/overnight_alias.rs) |
| Cross-currency composite and changed settings | Internal EUR conversion moves the USD mark from 210 to 220. The replacement grid contains only 4Y and 6Y. | [Selective repricing](../finstack-quant/portfolio/tests/portfolio/selective_repricing.rs) |
| Exercised physical FX option pending delivery | A long EUR 1m call at 1.10 with spot 1.20 and zero rates has USD 100,000 PV and USD 100 per pip. | [Portfolio delivery and curve risk](../finstack-quant/portfolio/tests/portfolio/delivery_and_curve_risk.rs) |
| Swap cross-gamma | Four independent PV corners give −1.17652466 USD/bp² on both nodal and parametric discount curves. Convert the stored decimal-rate derivative by 1e−8 once. | [Swap risk](../finstack-quant/valuations/rates/tests/irs/metrics/ir_convexity.rs) |
| Signed exposure, frozen FX and basis | Direct and wrapped stock each give one share. EUR 10 of monetary risk at 1.25 gives USD 12.50 even at zero PV. Separate workout and curve DV01 remain visible as distinct subtotals. | [Aggregation](../finstack-quant/portfolio/tests/portfolio/aggregation_metrics.rs) |
| Structural eligibility | An FRN and a fixed bullet both report DV01. Only the FRN reports discount margin. Flat and nested holdings give the same qualified stock delta. | [Coupons](../finstack-quant/portfolio/tests/portfolio/mixed_coupon_eligibility.rs) and [composites](../finstack-quant/portfolio/tests/portfolio/composite_valuation.rs) |
| Failed metric batch | Best effort retains the admitted base and details, identifies the failure and withholds its batch. Strict requests and all base failures return errors. | [Pricing policy](../finstack-quant/portfolio/tests/portfolio/valuation_fallback.rs) |
| Replacement Gamma | Both request orders respect the selected calculator returning 123. Delta alone requests no Gamma. | [Option pricing](../finstack-quant/valuations/equity/src/equity_option/pricing/tests.rs) |

The historical portfolio reference is USD 222,610,776.75 with 247 DV01-bearing
rows. The three FX spots are excluded by an explicit fixture assertion. Both
exercise styles also have independent reference PV, Delta and Theta checks
in both request orders. The historical scalar DV01 of −79,700.28 mixed shock conventions. Compare
positions, signed contributions and each separately qualified group using the
[aggregation preflight](../finstack-quant/portfolio/benches/portfolio_metrics.rs).
The reporting API accepts a single valuation and uses the FX stamped on it.
For instance, the callable pair used to add −432.662567 and +346.027595
across two different shocks. The result now exposes each group separately.
The same opposing positions net to zero under one direct parallel shock.

Linear extrapolation from 0.78 at 5Y and 0.60 at 10Y gave −0.12 at 30Y.
The [discount curve regression](../finstack-quant/core/tests/market_data/curves/discount.rs)
retains the invalid target and neighbour. Positive 30Y knots in the benchmark
allow the production default grid to run. The separate bounded grid ends at
10Y. Compare only identical grids. Each bucket is independently checked against
two fresh PV-only valuations on shocked markets.

## Work counts

These are assertions at the calculation owners. A second position, a
permuted menu and an independently shocked market exercise different reuse
boundaries. Wall-clock thresholds do not appear in the regressions.

| Operation | Earlier work | Verified work |
| --- | --- | --- |
| Direct-hazard tranche PV, parallel DV01, parallel plus 11 buckets | 1, 3, 25 loss projections | 1 in each case. The 125-name fixture uses 15,992 probability evaluations even with the full menu, down from 399,800. |
| American option PV, Delta, daily Theta, Delta then Theta, Theta then Delta | 1, 10, 11, 20, 11 tree prices | 1, 3, 2, 4, 4. The full bundle requires 10. |
| CDS hazard replay across 24 distinct discount shocks | 48 independent par solves or 72 upfront solves | 25 or 26 with a shared request provider, and zero extra solves for the next identical position. Every hazard node matches the independent fit. |
| Term swap PV plus par rate, annuity and both leg PVs | Repeated leg construction | One fixed and one floating schedule. OIS PV builds zero observation-exposure buffers. All 29 frozen diagnostic records match byte for byte. |
| Physical European swaption PV plus Delta, Gamma and Vega | 4 floating projections and 8 fixed schedules | 1 of each and 1 analytical bundle. PV-only skips Greek calculation. |
| Bermudan swaption PV plus Delta and DV01 | 5 tree prices | 3 in either order. A distinct Gamma stencil raises the count to 5. |
| Fixed and floating bonds over 44 bucket endpoints | Repeated schedule construction | One fixed compile and projection. One FRN compile and 23 projections, including base. A callable builds one schedule per scenario. |
| Quoted bond plus recovery, buckets and parallel DV01 | Repeated OAS fits | One compatible pin in either order, zero solves for a supplied OAS. PIK and Merton equivalents remain distinct. |
| Concrete instrument copies | Portfolio dispatch copied the object to obtain a borrow and again for native risk | Zero for portfolio PV and native risk. PV adds no Arc owners. Risk adds one during pricing and a second during seeding. Standalone borrowed risk makes one copy. |
| Depth-eight composite validation | 510 visits and 510 definition hashes | 16 visits and zero hashes with unique IDs. A recurring ID triggers definition comparison. |
| Depth-eight chain, nine primitive children | 44 registered child prices | 9 for PV or the qualified Delta menu. Leg quantities and translated child values remain path-specific. |

The [selective preflight](../finstack-quant/portfolio/benches/portfolio_valuation.rs)
checks native mark identity for 0, 90, 750, 1,500 and 3,000 dirty deposits.
An FX-only refresh changes the reporting value of 1,500 EUR deposits without
a new native price. The shared-lot control requires 50 distinct marks for
250 holdings and compares each holding against independently owned lots.
The [scenario workflow](../finstack-quant/portfolio/benches/portfolio_workflows.rs)
starts with 120 positions and removes six CDS, two CDS options and two tranches.
The initial runs used the input count in the `single/120pos` label. The
maintained case uses `single/110pos` for the same positions. Its preflight
checks every ordered P&L against fresh opening and stressed marks for one,
ten and one hundred scenarios, both singly and in batches.

## Measurement method

The implementation started on `master` at `6ec21e5813`. The audit used
`976754b803`. The working tree also contained a shared-lot executor and
independent VaR work. The linked-projection, FX, sizing, declaration, vega and
coverage changes were reconciled from `cd7f95db0d`, `1b95bbd275`, `b70ffae250`,
`bf6dcd44cd`, `ab5f4fd07b` and `87e66bf478`. Timing controls use independent
build directories for the archived source, the intermediate correctness
snapshot and the candidate. The intermediate snapshot predates the product
optimizations and continued to evolve on the reporting side. Use qualified
outputs and operation counts to distinguish a changed contract from a cost
change.

The working tree was tested without committing it. During the run the
independent VaR work landed at `db6b7ea6ac`. The comparison anchors are
the archived `6ec21e5813` source with the compatible benchmark harness
(`original`), the intermediate working copy (`corrected`) and the combined
working tree (`candidate`). The lockfile SHA-256 was
`f98a66dcb69c67bd0a26d2429d5a8b9f41943f654ca14c9349bcbf2038fd6f2c`
in all three. Product work proceeded concurrently. There is no separate
parent build for each optimization or isolated P1-only and P2-only portfolio
result. The book timings measure the combined changes. Owner-level work
counts and full repricing tests isolate individual changes.

Run the same Criterion filter on each build and use a distinct baseline name
for each source and worker count. Rust 1.97.1 targets aarch64-apple-darwin.
The optimized runs use the workspace lockfile with LTO off and 16 codegen units.
The following example exercises the tranche component. Repeat at one worker
and use the [portfolio commands](../finstack-quant/portfolio/benches/README.md#valuation-trace)
for the end-to-end cases.

```sh
export CARGO_PROFILE_BENCH_LTO=off CARGO_PROFILE_BENCH_CODEGEN_UNITS=16
export FQ_BENCH_SAMPLE_SIZE=15 FQ_BENCH_WARM_UP_TIME=1
export FQ_BENCH_MEASUREMENT_TIME=2 FQ_BENCH_NRESAMPLES=10000
export RAYON_NUM_THREADS=4
mise run rust-bench-crate -- finstack-quant-valuations-credit cds_tranche_pricing \
  --filter '^cds_tranche_direct_dv01/' --save-baseline corrected4
# On the candidate, with the same CRITERION_HOME
mise run rust-bench-crate -- finstack-quant-valuations-credit cds_tranche_pricing \
  --filter '^cds_tranche_direct_dv01/' --baseline corrected4
```

The 248-row case removes the two tranches and changes the scheduling workload.
The difference from the full book cannot establish a CPU share. Aggregation
timings cover only a precomputed valuation. Smoke mode exercises preflight
assertions and supplies no elapsed-time evidence.

The [Criterion results](portfolio-valuation-trace-results.json) give sample
counts, medians, the lower and upper 95% confidence limits in nanoseconds,
and absolute and percentage differences for matched runs. The final digit
of a run name is the Rayon worker count. The unprefixed measurements include
heavy concurrent compilation. The original credit tranche run used 20
samples over a four-second target. Most other cases used 15 samples over two
seconds. Individual groups such as scenario P&L set their own count of ten.
The `repeat`, `check` and `confirm` series pair the builds by target.
An interval describes a single run and excludes variation between runs.
Use the repeated comparisons to judge direction. The fastest observed
sample is a poor estimate of the production cost.

## Measured timings

The values are medians in milliseconds with 95% confidence limits in brackets.
For example, `confirm4, 15` denotes the four-worker confirmation with 15 samples
in each build. Differences use the unrounded medians.

| Operation | Run, samples | Corrected (ms) | Candidate (ms) | Change (ms) | Change |
| --- | --- | ---: | ---: | ---: | ---: |
| 250 holdings, PV | confirm4, 15 | 11.53 [11.47, 11.59] | 11.33 [11.28, 11.39] | -0.1914 | -1.7% |
| 250 holdings, PV and DV01 | confirm4, 15 | 33.75 [33.67, 35.21] | 15.64 [14.03, 17.18] | -18.11 | -53.7% |
| 250 holdings, PV and DV01 | repeat4, 15 | 50.33 [48.8, 51.49] | 23.87 [21.72, 26.39] | -26.47 | -52.6% |
| 250 holdings, PV and DV01 | confirm1, 15 | 86.5 [86.07, 87.94] | 39.93 [38.54, 43.78] | -46.57 | -53.8% |
| 250 holdings, aggregation only | confirm4, 15 | 0.0391 [0.03764, 0.04038] | 0.03387 [0.03374, 0.03437] | -0.005233 | -13.4% |
| 248 holdings, PV | confirm4, 15 | 1.62 [1.61, 1.651] | 1.97 [1.917, 2.036] | +0.3506 | +21.6% |
| 248 holdings, PV and DV01 | confirm4, 15 | 5.065 [5.001, 5.142] | 5.397 [5.36, 5.439] | +0.3316 | +6.5% |
| 248 holdings, PV | confirm1, 15 | 5.066 [5.031, 5.102] | 5.761 [5.725, 5.931] | +0.6953 | +13.7% |
| 248 holdings, PV and DV01 | confirm1, 15 | 14.87 [14.49, 15.22] | 16.18 [15.78, 17.37] | +1.318 | +8.9% |
| Separated tranches, PV and DV01 | confirm4, 15 | 30.72 [30.69, 30.97] | 12.22 [12.02, 13.23] | -18.49 | -60.2% |
| Tranche PV | confirm4, 15 | 11.24 [11.09, 11.4] | 10.91 [10.85, 11.05] | -0.3244 | -2.9% |
| Tranche DV01 and 11 buckets | confirm4, 15 | 280.3 [279.7, 282.3] | 11.08 [11.04, 11.11] | -269.3 | -96.0% |
| American option PV | confirm4, 15 | 0.2469 [0.2462, 0.2481] | 0.2466 [0.2451, 0.2496] | -0.0003085 | -0.1% |
| American Delta then Theta | confirm4, 15 | 4.918 [4.9, 4.966] | 0.9955 [0.988, 1.034] | -3.923 | -79.8% |
| American Theta then Delta | confirm4, 15 | 2.748 [2.716, 2.826] | 1.02 [1.002, 1.08] | -1.728 | -62.9% |
| CDS replay, shared recipe | check4, 15 | 797 [691.3, 1052] | 175.8 [170.9, 180.7] | -621.2 | -77.9% |
| Term swap leg metrics | check4, 15 | 0.09815 [0.09616, 0.1001] | 0.03064 [0.03044, 0.03109] | -0.06751 | -68.8% |
| Overnight swap leg metrics | check4, 15 | 0.3759 [0.3733, 0.3793] | 0.1091 [0.1076, 0.1119] | -0.2668 | -71.0% |
| Physical swaption Greeks | repeat4, 15 | 0.2105 [0.1993, 0.2335] | 0.04398 [0.04358, 0.04435] | -0.1665 | -79.1% |
| Bermudan Delta and DV01 | repeat4, 15 | 15.96 [14.67, 28.08] | 6.929 [5.831, 6.976] | -9.03 | -56.6% |
| Fixed bond, 11 buckets | check4, 15 | 0.05007 [0.04936, 0.0519] | 0.04793 [0.0475, 0.04855] | -0.002132 | -4.3% |
| FRN, 22 buckets | check4, 15 | 1.869 [1.684, 2.179] | 0.8524 [0.8381, 0.8777] | -1.016 | -54.4% |
| Implicit spread pin | check4, 15 | 5.081 [5.052, 5.13] | 4.678 [4.641, 4.705] | -0.4028 | -7.9% |
| Yield risk, 360 payments | repeat4, 15 | 7.356 [6.743, 7.732] | 2.147 [2.106, 2.229] | -5.209 | -70.8% |
| Nested composite PV, depth 8 | repeat4, 15 | 10.8 [10.11, 12.66] | 0.0484 [0.04329, 0.05068] | -10.75 | -99.6% |
| Aggregation, 3,000 unique keys | check4, 15 | 2.051 [1.951, 2.206] | 1.123 [1.114, 1.139] | -0.928 | -45.2% |
| Scenario P&L, 110 positions | confirm4, 10 | 2.75 [2.72, 2.832] | 2.669 [2.624, 2.682] | -0.08045 | -2.9% |
| Scenario P&L, 100 in batches | check4, 10 | 145.3 [141.2, 148.4] | 147.7 [147, 148.7] | +2.431 | +1.7% |

The two four-worker comparisons above each put the reduction in mixed-book PV
plus DV01 above 50%. The single-worker confirmation gave a similar reduction.
The largest independently verified saving comes from valuing the same
tranche loss rows under different discount curves. PV alone showed a much
smaller difference. The two American request orders now perform identical
tree work and their confirmation intervals overlap.

The first scenario run mixed heavy compilation with short measurements.
The apparent fourfold slowdown disappeared in both reruns. The measured
100-scenario batch changed by 1.7% in the paired check. No scenario speedup
is inferred. The quote-pin and fixed-bond rows show why work counts are
useful even when elapsed-time changes are small.

### Selective pricing

This four-worker series uses 3,000 independently held deposits. The first
column counts new native marks, checked by comparing each result's identity
with the opening mark and its value with a full reprice. Each dirty deposit
uses one base call. The FX refresh row reuses all marks while translating
the EUR half of the book again. The separate linked swap fixture verifies
one dirty row for a source bump, two for a grid change and zero for an
unchanged request.

| New marks | Run, samples | Corrected (ms) | Candidate (ms) | Change (ms) | Change |
| --- | --- | ---: | ---: | ---: | ---: |
| 0 | confirm4, 15 | 0.5285 [0.5259, 0.5299] | 0.5306 [0.5189, 0.5437] | +0.002185 | +0.4% |
| 90 | confirm4, 15 | 0.6272 [0.6252, 0.6293] | 0.621 [0.6078, 0.6239] | -0.006135 | -1.0% |
| 750 | confirm4, 15 | 1.152 [1.148, 1.161] | 1.174 [1.158, 1.228] | +0.02145 | +1.9% |
| 1,500 | confirm4, 15 | 1.757 [1.749, 1.766] | 2.067 [1.964, 2.18] | +0.3092 | +17.6% |
| 3,000 | confirm4, 15 | 2.849 [2.842, 2.857] | 2.612 [2.593, 2.986] | -0.2368 | -8.3% |
| 0 + 1,500 FX | confirm4, 15 | 0.5161 [0.5112, 0.5357] | 0.5167 [0.509, 0.528] | +0.000567 | +0.1% |
| 3,000 fresh | confirm4, 15 | 2.806 [2.8, 2.811] | 3.104 [3.091, 3.112] | +0.2982 | +10.6% |

### Final controls

These runs followed the successful workspace gate with no overlapping
builds or other benchmark runs from this review. The `quiet` series ran
the corrected build first. The `reverse` series ran the candidate first.
Each used 15 samples per build, one second of warmup and a two-second
measurement target. All values below are in milliseconds.

| Operation | Run, samples | Corrected (ms) | Candidate (ms) | Change (ms) | Change |
| --- | --- | ---: | ---: | ---: | ---: |
| 250 PV | quiet4, 15 | 11.19 [11.16, 11.22] | 11.14 [11.11, 11.18] | -0.04795 | -0.4% |
| 250 PV and DV01 | quiet4, 15 | 33.57 [33.46, 33.68] | 13.27 [13.18, 13.43] | -20.31 | -60.5% |
| 248 PV | quiet4, 15 | 1.488 [1.481, 1.49] | 1.471 [1.465, 1.476] | -0.01726 | -1.2% |
| 248 PV and DV01 | quiet4, 15 | 4.401 [4.392, 4.458] | 4.377 [4.353, 4.412] | -0.02362 | -0.5% |
| 164 deposits | quiet4, 15 | 0.1732 [0.1727, 0.1737] | 0.1549 [0.1548, 0.1551] | -0.01829 | -10.6% |
| 1,500 dirty deposits | quiet4, 15 | 1.838 [1.832, 1.848] | 1.697 [1.693, 1.723] | -0.1413 | -7.7% |
| 3,000 fresh deposits | quiet4, 15 | 2.946 [2.937, 2.962] | 2.76 [2.759, 2.766] | -0.186 | -6.3% |
| OIS export | quiet4, 15 | 0.1351 [0.1348, 0.1357] | 0.1402 [0.1399, 0.141] | +0.005069 | +3.8% |
| 248 PV | reverse4, 15 | 1.497 [1.494, 1.515] | 1.483 [1.476, 1.492] | -0.01396 | -0.9% |
| 248 PV and DV01 | reverse4, 15 | 4.395 [4.356, 4.469] | 4.377 [4.358, 4.41] | -0.01787 | -0.4% |
| 1,500 dirty deposits | reverse4, 15 | 1.829 [1.823, 1.832] | 1.606 [1.603, 1.615] | -0.2228 | -12.2% |
| 3,000 fresh deposits | reverse4, 15 | 2.939 [2.932, 2.941] | 2.672 [2.666, 2.675] | -0.2677 | -9.1% |
| OIS export | reverse4, 15 | 0.1376 [0.1372, 0.1384] | 0.1408 [0.1407, 0.1414] | +0.003212 | +2.3% |
| 248 PV | quiet1, 15 | 3.795 [3.784, 3.803] | 3.768 [3.754, 3.773] | -0.02691 | -0.7% |
| 248 PV and DV01 | quiet1, 15 | 11.21 [11.19, 11.23] | 10.97 [10.96, 10.99] | -0.2438 | -2.2% |
| 164 deposits | quiet1, 15 | 0.2822 [0.2819, 0.2829] | 0.2683 [0.2677, 0.2686] | -0.01395 | -4.9% |
| 248 PV | reverse1, 15 | 3.802 [3.788, 3.817] | 3.77 [3.761, 3.772] | -0.03221 | -0.8% |
| 248 PV and DV01 | reverse1, 15 | 11.16 [11.15, 11.19] | 10.99 [10.97, 11] | -0.1733 | -1.6% |
| 164 deposits | reverse1, 15 | 0.2796 [0.2794, 0.2798] | 0.2686 [0.2683, 0.2687] | -0.01101 | -3.9% |

The 248-position PV slowdown seen during compilation did not repeat in
either order at one or four workers. A separate `isolate1` diagnostic
used ten samples and a one-second measurement target for each product
group. Individual medians moved in both directions under load. In the
final controls, the 164 deposits and the large selective cases no longer
showed a slowdown. The initial OIS schedule export retained a cost increase
of 3–5 microseconds. The [export follow-up](#overnight-schedule-export)
revisited the daily calculation and the cost of retaining fixings.

### Overnight schedule export

On 9 December 2026, a four-second macOS `sample` profile of the optimized
`ois_cashflow_schedule/5Y` case at `2c2cf48d2a` placed date addition and
business-day checks at the top of the stack in 356 of 3,238 main-thread
samples. The loop found the next business day twice per observation
without lookback. Export also built daily risk loadings only to read each
observation's date and raw rate. These costs were present in the earlier
reference too. The profile cannot attribute the original small difference
to a single change.

The [daily projector](../finstack-quant/valuations/core/src/instruments/pricing/overnight/projection.rs)
now appends raw fixings directly to the schedule buffer. It reuses the
next business day for the quoted interval, even if the coupon stops midway
through a weekend. Lookback still uses a separate observation interval.
The five annual coupons avoid five sets of factor, prefix, suffix and
exposure vectors. Callers requesting individual risk loadings retain the
product-rule calculation.

The [projection tests](../finstack-quant/valuations/core/src/instruments/pricing/overnight/tests.rs)
check that the no-lookback walk visits each calendar date at most once
per coupon, builds zero exposure vectors and returns the full calculation's
fixings in order. A missing historical fixing rolls back only the failing
coupon. The [swap benchmark](../finstack-quant/valuations/rates/benches/swap_pricing.rs)
requires ten cashflows and 1,254 dated USD-OIS observations from 2 January
2025 through 31 December 2029. All 19 overnight benchmark captures matched
byte for byte across the archived correctness build, the opening checkout
and the fix. All 29 diagnostic records from the 12 OIS regression tests
matched the archived reference by case.

For a matched comparison, build the opening checkout and the fix with the
same lockfile, LTO off and 16 codegen units. Run the following on each.

```sh
RAYON_NUM_THREADS=4 FQ_BENCH_SAMPLE_SIZE=15 FQ_BENCH_WARM_UP_TIME=1 \
FQ_BENCH_MEASUREMENT_TIME=2 FQ_BENCH_NRESAMPLES=10000 \
CARGO_PROFILE_BENCH_LTO=off CARGO_PROFILE_BENCH_CODEGEN_UNITS=16 \
mise run rust-bench-crate -- finstack-quant-valuations-rates swap_pricing \
  --filter '^ois_cashflow_schedule/5Y$'
```

Four rotating rounds each ran all three optimized binaries, with the
second and fourth rounds reversing the previous order. The table shows
Criterion medians in microseconds. The archived reference predates the
current lockfile and serves as a historical control.

| Build | Round 1 | Round 2 | Round 3 | Round 4 | Median of runs |
| --- | ---: | ---: | ---: | ---: | ---: |
| Archived correctness build | 268.66 | 277.61 | 213.36 | 206.84 | 241.01 |
| Opening checkout | 225.07 | 241.39 | 219.38 | 251.48 | 233.23 |
| Direct export | 165.88 | 173.72 | 170.07 | 169.85 | 169.96 |

Direct export was faster in every round and reduced the median of runs
by 27.1% against the opening checkout. Concurrent builds affected the
absolute times. Compare within rounds and avoid comparing these times
directly to the earlier quiet runs.

After the workspace gate passed, two lower-load runs used 25 samples
and a three-second measurement target. Each cell gives the median and
its 95% confidence interval in microseconds. The first run measured the
archived build, opening checkout and direct export in that order. The
second reversed the order.

| Order | Archived correctness build | Opening checkout | Direct export | Change from opening |
| --- | ---: | ---: | ---: | ---: |
| Forward | 167.08 [166.23, 169.22] | 168.03 [165.42, 174.18] | 120.82 [119.13, 121.87] | −28.1% |
| Reverse | 166.07 [164.05, 168.97] | 171.79 [169.73, 172.92] | 121.39 [119.92, 123.07] | −29.3% |

### Regression evidence

The initial direct-hazard counter test observed 47,976 probability evaluations
for parallel DV01 and 399,800 for the full menu. The spread regression caught
two solves when OAS followed the other risks. The tests now require one
projection and one compatible solve, respectively. The historical nested
composite and swaption counts were verified on the saved intermediate source.

The first workspace run flagged an extra skipped field in the serialized
composite result. The matching Python and WASM tests reproduced loss of
the metric basis while the signed amounts themselves survived. The required
map now survives both standalone and portfolio round trips. Two EUR 100
shares at 1.20 USD per EUR less a USD 90 share give USD 150 and deltas
of +2 and −1 shares. The host tests also reject a payload missing that map.
The parity reference changes only the schema definitions. Historical
financial reference values remain in place.

### Final workspace checks

`mise run gen-write` refreshed the schemas, bindings and UI fixtures.
`mise run all --from pre-commit-run` then passed from the first stage through
the examples, including the artifact idempotence check. The generated-file
digest was `30cdc580a0849dd28696d7381d2d09997b318f3a5626efceeda39d22e5259af8`.

| Suite | Passed |
| --- | ---: |
| Rust workspace, default nextest profile | 17,269 |
| WASM unit and integration | 232 |
| Node facade | 1,276 |
| UI | 1,553 |
| Python | 7,776 |
| Example notebooks | 102 |

The Rust profile skipped 201 tests. The nightly and release tiers were
outside this run. All 16 Criterion targets had successful selected cases.
The final portfolio smoke filter passed 85 cases, including the original
39 trace workloads, two restored default-grid cases and 16 additional
isolated PV groups. The timed product cases and most combined runs predate
the final composite serialization fix. The final mixed-book control contains
no composite positions. Composite timings measure in-memory pricing and
exclude serialization.
