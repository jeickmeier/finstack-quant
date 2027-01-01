# Econ evidence · 2026-12-13

Quant 0.11.0 development tree, based on `d7dd2bd6ed`. The
[inventory](../../../../docs/plans/complete/ECON-2026-12-13-COVERAGE.csv)
maps [MacroEconometricModels.jl v2.1.0](https://github.com/FriedmanJP/MacroEconometricModels.jl/tree/6df1a43128650bef96b84d5391a6262bd93b30b9)
manual pages (D) and export groups (E) to milestones (S). The IDs below
identify relevant scope. The [Julia comparisons](../../../../goldens/data/econ/julia/README.md) record
public calls, matching cases and observed differences. The [inventory
reconciliation](INVENTORY.md) accounts for all 338 source rows. All rows
remain partial against the [roadmap](../../../../docs/plans/complete/ECON-2026-12-13-PARITY.md).
The original controls use synthetic inputs. The [empirical extension](2026-12-29-empirical.md) also uses public reference data. The [time-series evidence](2026-12-29-stage9.md)
connects all nine milestones to independent controls and two held-out comparisons.
The [latent model evidence](2026-12-29-stage10.md) covers the state, volatility,
factor and nowcast controls and records the release-by-release growth comparison.
The [combined replay](2026-12-29-stage8-10.md) records expanded Julia,
R, Chrome, Node and Python results with reproduction commands.
The [production studies](2026-12-29-production.md) cover sector and
regional accounts, source files, network equilibrium and distortions.
The [structural studies](2026-12-30-structural.md) cover model declarations,
policy estimation, households, information and counterfactuals.
The [shared studies](2026-12-30-shared.md) cover preparation, reporting,
numerical controls, generators, references, replication and publication.
The [expanded replay](2026-12-30-replay.md) follows each new model workflow
through the supported hosts and distinguishes optional backend differences.
The [dispatch inventory](2026-12-30-coverage.md) separates source coverage
from measured comparisons.
See the [method records](../../../../docs/decisions/financial/econ/README.md)
and [published references](../../../../docs/REFERENCES.md#econometrics).

The [time-series extension](2026-12-29-time-series.md) records exact-date
covariance windows, two-sided HP decomposition and spectral estimates.

See the [remediation controls and measurements](REMEDIATION.md) for
the revised inference rules, quarterly forecast records, host tests and
benchmarks. The [Juniper verification record](INVESTMENT.md) covers the
31 investment research slices, including the dated credit replay, inference
checks and binding results. Earlier results below describe the versions
tested at the time.

## Initial development runs · 2026-12-13

| Surface | Passed | Scope |
| --- | ---: | --- |
| [Rust](../main.rs) | 130/130 | Numerical fixtures, hand examples, simulation, validation and wire tests |
| [Python](../../../../finstack-quant-py/tests/test_econ.py) | 30/30 | Development extension, including matrix layout, errors and result fields |
| [Node](../../../../finstack-quant-wasm/tests/facade/econ.test.mjs) | 18/18 | Shared facade groups with the development web package |
| [Chromium](../../../../finstack-quant-wasm/tests/browser/econ.html) | 18/18 | Same groups loaded over HTTP |

All 22 functions are implemented and exercised on these four surfaces.
The [shared groups](../../../../finstack-quant-wasm/tests/facade/econ_cases.mjs)
and Python tests check selected cases. The full numerical fixture comparisons
run in Rust. A packed development npm client installed in an isolated
project also passed all 18 shared groups and the three policy examples.
The pack used the release task's empty `.npmignore` files in both WASM
output directories. No publication or general release certification is implied.

The [WASM recorder](../../../../finstack-quant-wasm/tests/facade/econ_export.mjs)
passes every successful call to the [Python comparison](host_check.py).
It checks the complete return values, including nested field names,
dimensions, strings, nulls and integer results. Flat JS matrices are
restored to observation rows for Python. The comparison rejects a missing
operation. Invalid inputs remain in the separate language tests because
some of them cannot be represented in JSON.

The Python and Node suites also reload the [native example](../../schemas/econ/1/linear_fit.schema.json)
without a design matrix. They check the confidence level, conditional means,
standard errors, bounds and coefficient labels against the stored fit and
the hand example. Core publishes examples rounded to 12 significant digits.
The Rust test permits rounding of the standard error and variance up to
a relative difference of 1e−11 in the implied standard error, and rejects
a relative change of 1e−6. Prediction uses the covariance itself.

The [policy notebook](../../../../finstack-quant-py/examples/notebooks/08_econometrics/quantitative_researchers/policy_effects.ipynb)
covers three additional parts of the inventory. For S13.6 (D174) it
reloads the panel IV result from JSON, verifies it against the registered
schema and exports a CSV retaining fitted coefficient order. For S13.7
(D177) it checks the plotted points and interval endpoints against each
event-time record, labels the contributing cohorts and renders SVG, PDF
and PNG in memory. For S13.2 (D161) it round-trips full-precision CSV.
Portable study archives, interactive displays and equivalent examples
on every host remain open.

## Release builds · 2026-12-14

The workspace release checks passed in stages after fixes and resumed
runs. The main and slow Rust selections passed 18,225 and 201 tests.
Python passed 8,209 main and 412 slow tests, and all 107 notebooks ran.
The WASM facade passed 1,463 Node tests. The package task exercised
the publish order and a test-utils dry run. The semver tool treated the
change from 0.7.0 to 0.11.0 as major and skipped all 253 rules per
selected crate. That result makes no compatibility claim.

The [study guide](../../examples/README.md) covers notation, model choice,
a first workflow and local installation (S13.8 D188, D189, D191 and
D192). It uses a saved fit and predictions (S13.6 D174). Those are
plain Quant JSON documents. A third party needs the input data and
specification to reproduce estimation.

The two Rust examples ran offline from the extracted 0.11.0 crates with
the packaged Core and test utility dependencies. The Econ archive included
13 synthetic JSON fixtures. The external comparison environments and
reference programs were excluded.

Local installations on macOS arm64 passed the following checks.

- The CPython 3.14 wheel imported all 18 public packages and passed all
  30 Econ tests. With a fresh virtual environment, the two Econ notebooks
  and their unchanged runner also passed outside the checkout. The isolated
  kernel used pandas 3.1.2. The local environment used 3.0.5. Both
  reproduced the CSV values exactly.
- The npm tarball passed the facade and codec consumer check. A second
  offline installation ran all 18 shared groups, the three TypeScript
  policy examples and the forecast study. Chromium loaded its web binary
  from that installation for the checks below.
- The paired comparison matched 50 successful calls across all 22
  operations with maximum absolute difference below 2.67e−15. Deliberate
  changes to a coefficient, term order, retained row or covariance shape
  each failed the check. Omitting every IV call also failed.
- Running the study guide from the installed packages gave means of
  2 and 4.6. Rust recovered the two means, standard errors and interval
  endpoints from the Python fit and checked them against the WASM output
  within 1e−11. It also recovered variance 0.0864 at x = 2.

These were local builds. The three package formats include the workspace
licence notice. Digests identify the files tested, including packaging
metadata specific to this run.

| File | SHA-256 |
| --- | --- |
| `finstack_quant_py-0.11.0-cp314-cp314-macosx_11_0_arm64.whl` | `3964dc39f9815467f63bf89e379f4b0f5d9d41b9afc9171488775ee267cf942e` |
| `finstack-quant-wasm-0.11.0.tgz` | `534d6838ceea274636c45a10fdf32f6673942e3f0f306f42476f772dfc0ff334` |

The following byte counts compare the complete web binary on the same
macOS arm64 host. Both builds used the workspace web build script with
the `release-size` profile. Raw bytes are measured after wasm-bindgen.
The last two rows compress the optimized binary.

| Representation | Master at `d7dd2bd6ed` | With Econ | Change |
| --- | ---: | ---: | ---: |
| Raw | 50,417,512 | 51,194,825 | +777,313 |
| wasm-opt -Oz | 44,030,683 | 44,715,367 | +684,684 |
| gzip level 9 | 13,530,547 | 13,743,592 | +213,045 |
| Brotli quality 11 | 8,448,183 | 8,585,146 | +136,963 |

The optimized binary increased by 1.56%. Its SHA-256 was
`2e744b55208289595b2c353f3bce9ecac1194a7d09097fb4bf6e1114510c3a59`.
The two focused Node files passed all 20 cases against this binary.
Chromium 156 passed the 18 shared groups and the forecast worker. All
33 schema examples passed validation in both canonical and bundled form.
See [run times and memory use](../../README.md#reproducing-the-numerical-checks)
for the two large panel designs.

## Forecast vintages

The [Rust example](../../examples/vintage_forecast.rs),
[WASM example](../../../../finstack-quant-wasm/examples/vintage-forecast.mjs) and
[Python notebook](../../../../finstack-quant-py/examples/notebooks/08_econometrics/macro_strategists/vintage_forecast.ipynb)
use the same monthly study with three information sets and one subsequent
observation for scoring. The [golden](../../../../goldens/data/econ/vintages.json) holds its reference values. For S9.9 (D078) the first
vintage aligns AR(1), BIC-selected VAR and Kalman forecasts on December
output. Forecast errors are forecast minus actual in percentage points.
Each release defines the information cutoff for the following day's
decision. Score early, mid-month and late updates separately for the same
monthly target. These zero-horizon updates support descriptive errors only.
For S10.9 (D109) separate the effect of a November revision from the
December survey surprise at fixed parameters. The [R reference](../../../../goldens/data/econ/vintages.R)
uses joint Gaussian conditioning and QR. Native estimates, latent variances,
forecasts and recursive impulses agree to 1e−11 absolute. A separate
[hand check](../series/state_space.rs) reconciles a −0.3 revision, +0.8 survey
effect and +0.1 parameter effect. This monthly study fixes the Kalman
parameters and illustrates release updates, not rolling loss inference
or mixed-frequency estimation. The [quarterly replay](../../README.md#quarterly-borrower-forecasts)
uses dated release schedules and fitted monthly bridges.
Run `mise run goldens --wasm --filter econ` after building WASM. Serve the workspace root over HTTP to run the
[browser worker](../../../../goldens/wasm/browser/vintage-forecast.html)
with access to the same fixture.

## Credit capstone replay · 2026-12-14

The development checkout based on `d7dd2bd6ed` used synthetic data. The input
SHA-256 was `f7b68eb15cdc44f379cad70c41fe483860c5675daee4537cce901bb563a911b4`.
The workspace generated-artifact digest was
`114babfb20483b77ffe6689df7dcea207ad9dc7b24863915745e8eb7cbe0f3d7`.
Both refer to this replay only.

The installed development wheel and packed npm module matched on 57 calls
across all 25 Econ operations. The comparison checked keys, shapes, discrete
outcomes and nulls; the largest absolute numeric difference was `2.67e-15`
rounded up. Chromium ran the borrower case, 21 Econ test groups, 39 schema
examples in each profile (canonical and bundled), and the vintage forecast
worker. A separate Rust consumer verified a saved Python fit and its WASM
prediction using the packaged crates. Six operations ran on the shared study.
Live suitability, operational coverage and release approval were not tested.

## Quarterly borrower forecasts · 2026-12-14

The [Juniper generator](../data/investment/quarterly_borrower.py) uses independent Python
streams starting at seed 20261214. The [fixture](../../examples/quarterly_borrower.json)
has 68 quarters of FCF for 12 issuers and staggered coverage for other
measures. It requests 35 decisions for one focal issuer. The
[Rust](../../examples/quarterly_borrower/replay.rs),
[Python](../../../../finstack-quant-py/examples/scripts/quarterly_borrower.py) and
[JavaScript](../../../../finstack-quant-wasm/examples/quarterly-borrower.mjs)
examples replay them through the public functions, and the
[replay tests](../forecast/replay.rs) check when each release may enter. The
[workspace test](../../../tests/umbrella/credit_review.rs) checks shared
filings and guidance against the credit review. These synthetic examples
supply no observed measure of analyst time saved or workflow coverage.

| Independent check | Data and acceptance rule |
| --- | --- |
| [Distributed lags](ardl.R) | R stats 4.6.1, jsonlite 2.0.0, seed 418. Build lags before dropping gaps, compare four models on common dates, then predict four quarters recursively. Require the same order and dates, and error below `1e-10 × (1 + abs(reference))`. |
| [Conditional paths](../../../../goldens/data/econ/conditional.R) | R stats 4.6.1, jsonlite 2.0.0, seed 20001214. Dense stacked equations and a simultaneous solve for hard and noisy views, with a known or estimated current quarter. Stack by quarter then driver, matrices row-major. Tolerance `1e-10 + 1e-8 × abs(reference)`. |
| Issuer effects | Compare slopes and recovered intercepts 10, 20, 30 with explicit dummies after singleton removal. The two-way variance is 37/30 from issuer, quarter and cell score sums 8, 18 and 10. Same tolerance as conditional paths. |
| [Releases and mixtures](../../src/forecast/attribution.rs) | The September FCF estimates of 10, 12 and 6 in USD millions give errors +6, +8 and +2 on first publication and +7, +9 and +3 after revision. Prescribed losses 1 and 4 give a separate 80/20 mix of 9.2. Learned weights must replay exactly from earlier decisions. |

The [Gaussian control](../../src/forecast/simulation.rs) uses 120 seeds starting
at 20261214, each with 399 simulated forecasts and 250 independent outcomes
from stream 4 seeded at 962044. Variance was 5.005230 against 5. The
strict lower-tail rate differed from 0.1 by +0.001000 and interval coverage
differed from 0.8 by −0.004167. Halving the interval endpoints reduced
coverage to 0.475633. The predeclared bound for rate p was
`5 × sqrt(p × (1 − p) × (1/399 + 1/250) / 120) + 1/400`.
These checks apply to the Gaussian control only.

### Full replay · 2026-12-29

The 35 decisions make 131 cash-flow targets and 1,048 attempts, 8 per target.
Unavailable attempts stay in the record with their reason.

| Model | Issued | Unavailable |
| --- | ---: | --- |
| Dynamic, ARIMA | 131 each | None |
| Seasonal | 99 | 32, every target four quarters ahead, with no year-ago filing published by the cutoff |
| Management | 99 | 32 with no guidance published by the cutoff |
| Supplied challenger | 5 | 126 with no estimate published by the cutoff |
| Quantile | 130, of which 3 crossed | 1 with no comparable history, on 4 November 2025 |
| Equal weights | 91 | 40 without management guidance, the seasonal value or both |
| Inverse MSE | 62 | 40 without management guidance, the seasonal value or both, 29 with fewer than 8 matched decisions |

Errors use the latest published outcome at 6 March 2026 and the quarter-end
reviews that every model except the supplied challenger could forecast.
Amounts are USD millions. The seasonal benchmark is never available four
quarters ahead, so that horizon has no common sample.

| Mean absolute error | Current quarter | 1 ahead | 2 ahead |
| --- | ---: | ---: | ---: |
| Matched reviews | 24 | 22 | 14 |
| Management | 4.82 | 4.90 | 4.87 |
| Seasonal | 6.60 | 7.16 | 7.58 |
| Dynamic | 3.90 | 4.68 | 4.79 |
| ARIMA | 4.64 | 4.63 | 4.79 |
| Quantile (median) | 5.32 | 4.18 | 4.27 |
| Equal weights | 4.72 | 5.44 | 5.60 |
| Inverse MSE | 4.49 | 5.42 | 5.45 |

| Nominal 80% range | Quarters ahead | Covered | Below P10 | Above P90 | Mean width |
| --- | ---: | ---: | ---: | ---: | ---: |
| Dynamic | 0 | 17/24 | 3 | 4 | 9.56 |
| Dynamic | 1 | 12/22 | 4 | 6 | 10.50 |
| Dynamic | 2 | 7/14 | 3 | 4 | 10.47 |
| Quantile | 0 | 14/24 | 6 | 4 | 11.63 |
| Quantile | 1 | 14/22 | 3 | 5 | 10.91 |
| Quantile | 2 | 10/14 | 3 | 1 | 11.30 |

Every range covered fewer outcomes than its nominal 80%, so these ranges are
not calibrated. No model leads at every horizon, reporting depths differ and
the samples overlap, so the replay does not justify replacing management
guidance. Coverage of the macro bridge by available months and target lag is
in [ECON-025](../../../../docs/decisions/financial/econ/25-bridge-nowcasts.md#synthetic-replay).

For September 2025 the dynamic model predicts Q4 FCF of $6.16m in the base
case and $1.19m under the specified downside. FCF is negative in 16 and 98 of
the same 199 paired draws.

### Reproduction and resource measurements

Rust, Python and WASM return the same targets, attempts, nulls, reasons and
counts. Their values differ by at most `4e-13` relative to the larger of one
and the reference. The [cross-host check](host_check.py) compares every field
of each WASM call with Python, with numeric tolerance
`1e-10 + 1e-8 × abs(reference)`.

```sh
uv run --no-sync python finstack-quant/econ/tests/data/investment/quarterly_borrower.py --check
node finstack-quant-wasm/tests/facade/econ_export.mjs --full |
  uv run --no-sync python finstack-quant/econ/tests/reference/host_check.py
cargo run -p finstack-quant-econ --example quarterly_borrower -- --full --json
uv run --no-sync python finstack-quant-py/examples/scripts/quarterly_borrower.py --full
node finstack-quant-wasm/examples/quarterly-borrower.mjs --full
mise run rust-bench-crate -- finstack-quant-econ econ --filter quarterly
```

One full run per host on a 4-core Linux x86-64 container, all three at once,
with development builds and 199 simulations. Times include process start,
JSON parsing and scoring. The JavaScript run also produces the September study.

| Host | Elapsed | Peak process memory | JSON output |
| --- | ---: | ---: | ---: |
| Rust example | 1.5 s | 16 MB | 0.43 MB |
| Python script | 1.2 s | 125 MB | 0.35 MB |
| Node with WASM | 2.9 s | 523 MB | 0.53 MB |

WASM linear memory ended at 12,582,912 bytes. Re-measure on the deployment
host before setting service limits.

### Final gate · 2026-12-29

Run on a 4-core Linux x86-64 container with development builds. The compiled
code is that of `9686059e`; the later `fa0c53fd` adds only the pilot notebook,
its ledger, docs and tests, and is the commit the pull request checks passed on.

| Check | Result |
| --- | --- |
| Pull request checks: lint, supply chain, generated files, Rust, Python, WASM | Passed |
| Rust tests | 19,270 passed |
| Python tests | 9,243 passed |
| WASM tests and generated files | Passed |
| Example notebooks | 146 of 146 passed |
| Documentation checks | Passed |
| Python slow suite | 353 passed, 1 failed |
| Rust slow suite | 203 passed, 1 failed |
| Both replays with `--full`, in Rust, Python and WASM | Match |
| Browser pages: credit review, quarterly borrower, vintage forecast, Econ | Passed |
| Installed wheel and npm package, outside the checkout | Borrower case passed |

Both slow-suite failures were the same reference price,
`aapl_equity_vol_self_test`: NPV 1,865.0990 against 1,865.1133. The nightly run
on `master` at `84d6980d` failed on it with the same value. The reference was
out of date. `e3ea7142` replaces it with values from an
[independent calculation](../../../valuations/tests/data/pins/equity_option/generate_aapl_equity_vol.py),
and the case then passes in Rust and Python. The rest of the slow suites was
not run again.

`e3ea7142` also merges `master` and repairs the other failures of that nightly
run. The doctests of `finstack-quant-cashflows` and
`finstack-quant-statements-analytics` pass (54 and 36), including
`CreditAssessment`. The barrier boundary tests, now one per barrier type, take
at most 271 s with coverage instrumentation, against a 600 s limit.

Not tested or not supported:

- Doctests of the other crates, Python and WASM were left to the nightly run at
  the owner's request.
- The npm check used a development build, not the optimized release build.
- The local audit tools were not installed; the supply chain check covers them.
- Forecast ranges are not calibrated, as the table above shows.
- The watchlist has no seasonal adjustment, so a seasonal borrower can raise a
  false alarm. Waivers and amendments still need a specialist.
- The [credit pilot](../../../../finstack-quant-py/examples/notebooks/10_capstone/credit_pilot.ipynb)
  uses invented borrowers. It is not evidence of performance on a real desk.

## Case map

Links on functions lead to Rust tests. A JSON filename identifies a
provisional reference suite in this directory. Rows specify the tested
variant and an outstanding comparison. Matrices use observation rows
unless named axes are shown. Row IDs are zero-based, coefficients retain
input units and confidence levels are fractions. Invalid shapes and
nonfinite present values fail. Regression results warn below 30 clusters
and omit undefined coefficient tests with a warning. Fuzzy RD flags a
first-stage interval containing zero.

| Stage and inventory | Operation | Checked method and evidence | Open comparison |
| --- | --- | --- | --- |
| S8.1 D001 E077 E107 E117 | [`linear`](../regression/linear.rs) | OLS when weights absent, otherwise analytic WLS. Hand HC0 slope 1.3. R weighted QR in `linear.json` covers classical, HC0–3, CR0–1, leverage and Cook’s distance. Unit leverage rejects HC2/3. | Few-cluster coverage and extreme weights |
| S8.1 D001 E110 | [`wild_cluster`](../regression/wild.rs) | [R offset refits and NumPy schedules](2026-12-29-inference.md) check CR1 restricted and unrestricted signs and Webb tests, including four-cluster enumeration and seeded grid inversion. | Continuous endpoints and alternative studentization |
| S8.4 D010 E083 | [`fixed_effects`](../panel/panel.rs) | R indicator QR in `panel.json` checks entity and two-way fits, singleton rows, disconnected rank and entity clustering. | Poorly connected panels |
| S8.2 D006 E107 | [`iv`](../causal/iv.rs) | One treatment, two excluded instruments, classical or HC1. Python 2SLS in `iv.json` checks structural errors and relevance. Panel fits use the same data with entity and time indicators, no extra intercept, CR0/CR1 by entity. [Panel inversion](instruments.md) checks zero first-stage rank after singleton removal. | Finite-cluster critical values |
| S8.2 D006 E107 | [`k_class`](../instruments.rs) | [R reference](instruments.md) checks two treatments, three instruments, OLS, 2SLS, fractional weights, LIML, Fuller, partial strength, joint rank, Cragg–Donald and Sargan. | Weak-instrument critical values depend on the design |
| S8.2 D006 E111 | [`anderson_rubin`](../causal/iv.rs), [`anderson_rubin_set`](../instruments.rs) | `iv.json` checks F and robust chi-square tails. [Orthogonal contrasts](instruments.md) check empty and disconnected analytic sets, finite-grid truncation and clustered tests after singleton removal. | Robust and panel inversion uses a finite grid |
| S8.3 D008 E040 E081 | [`gmm`](../causal/gmm.rs) | Python IVGMM in `gmm.json` checks identity, two-stage and two-step weights, HC0 and J only for overidentified two-step fits. | Dependent moments |
| S8.9 D031 E084 | [`did`](../causal/did.rs) | Balanced staggered adoption, never-treated controls, g−1 baseline. R interactions and case-weight derivatives in `did.json` check joint covariance. Reversals fail. | Alternative comparison groups |
| S8.8 D030 E109 | [`rd`](../causal/rd.rs) | Sharp without receipt, fuzzy with it. R weighted QR in `rd.json` and Python `rdrobust` check six triangular HC0 cases with linear and quadratic windows. Zero first stage fails. | Data-driven windows |
| S9.1 D037 E078 E097 | [`correlogram`](../series/correlogram.rs) | R ACF, PACF, CCF and Ljung–Box plus direct Bartlett and Parzen sums in `series.json`. Exact period pairs use divisor N. Gaps disable the test. | Alternative lag selection rules |
| S9.4 D054 E055 | [`select_lags`](../series/var.rs) | R QR scores in `var.json` compare orders 1 through P on T−P common rows. AIC, HQ and BIC prefer smaller orders on ties. | Near-tied systems |
| S9.4/9.6 D054 D059 D060 D061 E053 E055 E061 E062 | [`var`](../series/var.rs) | `var.json` uses QR, ANOVA and companion powers. ML divisor, Cholesky impact at 0, forecasts from 1, shares through h−1, reconstruction and exclusion tests. | Conditional forecasts and other shock orderings |
| S10.1 D082 E086 | [`kalman`](../series/state_space.rs) | R joint Gaussian conditioning in `kalman.json` checks fixed first-date prior, missing cells, an exact linear combination, likelihood, filtered and smoothed moments and forecasts. | Diffuse initialization |
| S10.2 D084 E085 | [`arima`](../series/arima.rs) | R CSS in `arima.json` conditions on p rows after differencing, earlier shocks zero. QR checks common-row AR selection. Level forecasts exclude parameter risk. | Exact likelihood |
| S11.1 D110 D111 D112 E001 E003 | [`leontief`](../macro_econ/input_output.rs) | Hand tables and `io.json` check demand and price systems, extraction and a fourth household account. Unbalanced accounts fail. | [National](national.md) and [Julia](../../../../goldens/data/econ/julia/io.md) controls distinguish household and concentration conventions. Other closures remain open. |
| S11.2 D113 E002 | [`balance`](../macro_econ/balance.rs) | Hand margins, structural zeros and the [independent R solver](../../../../goldens/data/econ/io.R) in `io.json`. Default RAS, tolerance 1e−10 and 1,000 sweeps. Signed flows require GRAS. | [Near-infeasible support](national.md) covered for single margins and disconnected blocks. General support feasibility remains iterative. |
| S11.2 D114 E002 | [`decompose`](../macro_econ/balance.rs) | Hand polar paths and [R four-factor identities](../../../../goldens/data/econ/io.R) in `io.json` with permuted sectors. Additive by default. Multiplicative paths require positive output and unsplit demand. | [Isolated destination switch](national.md) checked. Further switching orders remain open. |
| S11.3 D115 D116 E004 E006 | [regional](regional.md), [footprint](footprint.md), [sparse_io](sparse_io.md) | Bilateral trade, extraction, emissions, physical decomposition and selected demand and price solves. | Large integrated regional datasets |
| S11.4 D117 E005 | [value_chain](value_chain.md) | Nine terms, returning flows, sector reconciliation and absent ratios at zero exports. | Published trade tables |
| S11.5 D118 E009 X004 X005 | [read_io and inspect_io](io_reader.md), [io_catalogue](providers.md) | Original text, ZIP and workbook controls, vintage layouts and file integrity. | [Release coverage](official_io.md), [2020 ICIO](oecd_2020.md) and [WIOD](wiod.md) |
| S11.6 D119 E007 | [network_equilibrium](network_equilibrium.md) | CES price and wage clearing, two price solvers and independent R calculations. | Additional calibrations |
| S11.7 D120 D121 E008 | [incidence](incidence.md) | Directional and full curvature, distortion and [competitive benchmark](2026-12-29-production.md). | [Julia distortion convention](../../../../goldens/data/econ/julia/io.md) |
| S12.1/12.2 D124 E029 E031 | [`equilibrium`](../macro_econ/structural.rs) | Hand geometric response and R stacked solves in `structural.json`. Backward linear subset, steady-state start if omitted, unit impact counts in H. Unstable roots fail. | [Forward-looking systems](2026-12-30-structural.md) |
| S12.5 D130 E031 | [`bellman`](../macro_econ/bellman.rs) | Value and policy iteration checked against [R policy enumeration](../../../../goldens/data/econ/structural.R) in `structural.json`, including 12 policies with discount 0.995. First feasible maximizer wins ties. | Nearly tied policies |
| S13.1 D156 E102 | [`transform`](../series/transform.rs) | Hand definitions and R comparisons for codes 1–7 in `series.json`. Code 7 differences decimal growth. Codes 4–7 reject nonpositive levels. | Vintage-specific samples |
| S13.1 D156 E102 | [`inverse_transform`](../series/transform.rs) | Original-level anchors in chronological order, omitted from output. Counts 0, 1, 2, 0, 1, 2, 2. Wrong counts fail. | Long held-out paths |
| S13.2 D001 E101 | [`predict`](../regression/linear.rs) | R `predict.lm` and HC0 quadratic forms check ordered linear means and t intervals without observation noise. Wrong labels, FE and IV fail. | Independent clustered intervals |
| S13.2 D160 D161 E063 | [`coefficient_table`](../regression/linear.rs) | Stored estimates and intervals in coefficient order, nullable tests and exact Core column names. Malformed columns fail. | External reporting comparison |

## Numerical checks

For Core OLS, the existing `stats_operations` Criterion benchmark ran
in separate target directories for master and this change, in the order
master, changed, changed, master. Each run used 30 samples after one
second of warmup, with a three-second measurement target. After the
tests and both package builds finished, the central estimates in
microseconds were

| Design | Master 1 | Changed 1 | Changed 2 | Master 2 |
| --- | ---: | ---: | ---: | ---: |
| 252 × 10 | 35.67 | 35.29 | 35.51 | 34.30 |
| 1,000 × 10 | 124.75 | 127.24 | 127.54 | 123.62 |

The mean of the two estimates per version rose by approximately 1.2%
and 2.6% respectively. Earlier runs during concurrent compilation and
testing ranged from 38 to 68 microseconds for the smaller design and
146 to 248 for the larger one. Keep those runs separate from the idle
comparison. A stable performance threshold remains open.

Match labels, support, shapes and decisions exactly. The shared facade uses
`1e−10 + 1e−8 × |expected|` for floating-point comparisons. Rust uses
suite-specific bounds in JSON metadata and the linked tests. Small linear
and Gaussian solves use approximately 1e−12 to 1e−10. DiD allows 5e−9 for
finite differences and mixed ARIMA allows 1e−6 scaled coefficient error for
separate optimizers. Small tails use relative checks.

The [coverage study](../coverage.rs) uses PCG64 seed 20261213, streams
0–999, 1,200 observations each, Gaussian noise and uniform draws for fuzzy
receipt. Targets are 2 for adoption, 3 for panel IV and 4 at the cutoff.
Check bias within five Monte Carlo standard errors, mean SE within 15% of
empirical SD and 95% coverage within four binomial standard errors plus
one percentage point. [Native results](../../README.md#reproducing-the-numerical-checks)
apply only to those populations.

## Reproduction

From the workspace root, regenerate only when refreshing provisional
references. R 4.6.1 uses jsonlite 2.0.0. The Python scripts declare separate
environments for linearmodels 7.0 and rdrobust 2.1.2. The latter checks
the R fixture. Neither runtime is required to consume the JSON in Rust.

The [direct DiD comparison](../../../../goldens/data/econ/did_check.R) used did 2.5.1 and DRDID 1.4.1.
It checks that each adoption cohort and the never-treated group include
at least two entities. Separate [Rust tests](../causal/did.rs) check
withheld intervals and retained raw covariance with singleton groups.
All 14 estimates and 196 covariance elements agreed within tolerance.
For three normalized baseline entries R returns missing standard errors.
The script verifies zero influences and zero estimates before interpreting
those entries as deterministic zeros, matching Econ.

The [panel and WLS comparisons](../../../../goldens/data/econ/panel_check.R) use fixest 0.14.2 and
sandwich 3.1-3. With explicit full-rank and cluster corrections,
all nine panel and seven weighted covariance cases passed.

```sh
golden=goldens/data/econ
for model in linear panel did rd var kalman arima io series structural vintages conditional
do
  Rscript --vanilla "$golden/$model.R"
done
Rscript --vanilla finstack-quant/econ/tests/reference/ardl.R
uv run --no-project --script "$golden/iv_gmm.py"
uv run --no-project --script "$golden/rd_check.py"
Rscript --vanilla "$golden/did_check.R"
Rscript --vanilla "$golden/panel_check.R"
```

Run the focused checks from the workspace root. With the local server
running, open [the Chromium page](http://127.0.0.1:8000/finstack-quant-wasm/tests/browser/econ.html)
and verify that `#results` reaches `data-status="passed"`.

```sh
mise run rust-test-crate -- finstack-quant-econ
cargo run -p finstack-quant-econ --example vintage_forecast
mise run python-build
mise run python-test-file -- finstack-quant-py/tests/test_econ.py
mise run wasm-build
node --test finstack-quant-wasm/tests/facade/econ.test.mjs
node finstack-quant-wasm/tests/facade/econ_export.mjs |
  uv run --no-sync python finstack-quant/econ/tests/reference/host_check.py
uv run --no-project python -m http.server 8000 --bind 127.0.0.1
```

## SHA-256 manifest

These are whole-file digests of the recorded generators, cross-checks and
fixtures. From this directory run
`grep -E '^[0-9a-f]{64}  ' EVIDENCE.md | shasum -a 256 -c -`.
After regeneration, reconcile environment or rounding differences with
the numerical checks before replacing a digest.

```text
cc06de8b113a32ae3e9967cbe08f07158dac80957bef54b3bc12aca68e6108c3  ardl.R
6699d07e53d78206b0c31266b017230fc1bf78e284cd31755a78145c9f262217  crossed_medians.json
22db60e8d3d5df6da52c788c140f5580778dc7b48df25f491da64edf21668d7e  host_rejections.json
e7dd8c3159881e1fd26c56270bbca3426597c8bc9de4efb3d920d813250002a2  bridge.R
e281ee922e268e85a3b8ce0d706dc45549f1e357423878ce7af651945904577e  conditional.R
2dae55890429f30bf081a9afc41bd2373dbded8e719f52427e12d88fbdfa6692  ardl.json
00272785dd955c00488212c996bc735750d2dcdc9d80f2a44c2ffd3dc16bb5b6  conditional.json
2e055e4c7b6c66214fbee23eb5dad0450876147978b92c4e4fc6c5654f5a5524  quarterly_borrower.py
ac29e7a9d9fe4535d69b78fd57d25efbc31e820c31f99fb0e203db427891c655  ../../examples/quarterly_borrower.json
b70513253e47a04366aa9fc04657e1eb29c2c222802199bae7ce4bdd19196f36  arima.R
2da22e875563c65612744a7f0e82446856165d62d16ee785b8a13b1e5a5160a0  did.R
f1254c3e34b57eba90cd8275c2e3cee3546d40ebbc2b7da138f1b66716144157  did_check.R
efa2d13472ec473d49b65a1cbea0caff99e95e0924b4fa2e7e44bb740fe8ca1e  host_check.py
4610c758046422773b7518371b84c99d2512c4a013f5a03ca1560d9e6800b9fe  io.R
750990e9f794a057fbae6e1ff5eee7205dcae9e35059db3f1c3712bbba620f05  kalman.R
bffb483359512588ca435cb41911f5a75d80e50caede6bbd649118f88e478bb5  linear.R
7d94092ecf9f85155278b8f4174aae3ce0b864d88ba955b66e6bf77919f0276b  panel.R
8f26900151d79433ca21b56d74553997e72e76615133c489b83857dd37c8e690  panel_check.R
2c32aec630e8c43a53677566fa176662f83727b0065ff9ee01c7634d010cc2c2  rd.R
16918f225affd9e8d57194dfbe212f7c77a511a51b618406221b56f1b23efeb3  series.R
a0a9bfb3b9b7dc2f7ef33ea8be86865401400b218aeeb9563ea252c719bd601c  structural.R
ad57ef694ec480ff59705aae8660f9f345871b10b2e77ff4e48bd5a3946da79f  var.R
5436b962b71182e9d0cb80aa8c89bffa1e1bf507e2f196390849f68e78713423  vintages.R
a5fd534466f8ca0e3a2bb35972eadfac7dba7e54c5bc2a3ced11bbbcb99b156b  iv_gmm.py
e5b92ede8b97e89a160a24f5798f9197cdf3b679cfde7e0073bee974345a1e0f  rd_check.py
8747ea8bcf5854879700210b25a052ea929ea2b12b36c9ead615c0179b8944e8  arima.json
d9e3bfd23af403bb7ab8a9ac3eac8e3ba1c208b0d000a26adbe974c0968baa47  did.json
3587ae430f43f31d8935ce66d532227bd8579170da5aba1c67623f3633377eae  gmm.json
e29460ff1a8596e047fba86de7015d08ac3aaa450841c194fa69454bd82b462a  io.json
289dcbd27d249b8a56bcb1913921dc7925d834451ad0f9440efd053b55396a23  iv.json
fa074dac70d9eddc60183a85ee22414bae460590dae792d3a74c5ba50488445f  kalman.json
0410f9481afeebc882c77b77aa5fc430cdd791a691e14ad5db4d53907af4472d  linear.json
68ea411af1fd9763571c5ec31c49238a5b4f386c541872d669c8cd2986501021  panel.json
6d4e7a6307d956f1cb2ae5b815479133ee865c620b22c255fa9d5572e487c9da  rd.json
f32b9f7141e8f346927438a64f34feb499c4a2a07c9715299a0c10e07b72f3f6  series.json
4fd36c63c41e59bdab825724761c9d754713e8ef28352eb4c62f21dcf68dcfa7  structural.json
f2c101583f6df52b679beb6cf45fdce2aae49baab09ab17dc70be988dbd82892  var.json
9041eb90845f38f1b4b100358bf88948f3ff90fd448315b0d8fa95a1893e1d10  vintages.json
304555f5d1b4c1cb98e06fbb13402073a66986d768481bf30baa5c9ed9dd325b  julia/Project.toml
18788f336972f757628230b3283c80eb5df3e9ea322764e9b1b05d700075eafe  julia/Manifest.toml
636fee4463d17fb43215eafa63224daf5f6fe6e19fc373e7d8a69895940847f5  julia/bellman_check.jl
4af78214527a7e7790f293b1931517eccc593923591bb78d6b480a57bd6d0bc2  julia/bellman_check.mjs
5a71a7b5092e081933ad137e4b6e641963b2105e3e0deec2074a25fdf03b1557  julia/correlogram_check.jl
01ce3dccefb537f863cdcb62256c6fb672c6aa8e1af6103dff3bca7e9a25636c  julia/did_check.jl
cf30a255e8c165e2a0cbf32b27a31b69161c156d4ce3bf730edd21734e8594eb  julia/gmm_check.jl
b1660551b8ab1ff4e7a9e9ee967a8da1ff5904527a02349bc1f8a0790e22e5f8  julia/inventory_check.jl
9835019dadc11c705668c4ab64afa43bf8a39794ca39b726e555216df52385b8  julia/io_check.jl
708ca3e76c4889cafb85166750cda080eb042c93d6b7eb195c4b53d379d8d68f  julia/latent_check.jl
0154f03d3c3b89ab0d7de83b6bee50efae1412b1502f41f7bbd96b68c152e09e  julia/linear_transform_check.jl
63e96ac9b87b0a9253871d259dc7045921eebd3e7e0d172e586d499a3dc4749e  julia/panel_check.jl
e1fee1350f43cc382cf2e6c98b481b7ed1d4ce925334b58444d9c08f626928a7  julia/rd_check.jl
e71979b92c7518903bab3e4c430f235769692937fc95773c370a2f9560da01f1  julia/structural_check.jl
14410e391ef961e347cfb052e4f3a3219d9a01a75079cff0fbcfc7c535e44384  julia/var_check.jl
```
