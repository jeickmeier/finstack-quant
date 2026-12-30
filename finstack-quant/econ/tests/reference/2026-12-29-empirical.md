# Empirical methods · 29 December 2026

Quant 0.11.0 development. The comparison target is
[MacroEconometricModels.jl 2.1.0](https://github.com/FriedmanJP/MacroEconometricModels.jl/tree/6df1a43128650bef96b84d5391a6262bd93b30b9).
The [inventory](INVENTORY.md) now links cases for all 57 stage 8 rows.
Each row remains partial. The new evidence covers 37 additional public
operations plus the [wild cluster extension](2026-12-29-inference.md).
The [Julia controls](../../../../goldens/data/econ/julia/empirical.md) and [comparison record](../../../../goldens/data/econ/julia/README.md)
apply only to their stated inputs and conventions.

## Evidence by milestone

The method records give the model settings, estimands, independent sources,
rejection cases, numerical limits and test names. The corresponding Rust
integration tests in the parent directory use fixed inputs and targets.
The [notebook](../../../../finstack-quant-py/examples/notebooks/08_econometrics/quantitative_researchers/empirical_methods.ipynb)
uses examples supplied by the request schemas.

| Milestone and inventory | Implemented operations and controls | Qualification limits and next comparison |
| --- | --- | --- |
| 8.1 · D001, E077, E107, E110 | [Pivoted omission and model search](model_search.md), [wild inference](2026-12-29-inference.md), [custom covariance](custom.md), [multiway and Conley](#multiway-and-conley) | Julia reproduces the R enumeration counts with a plus-one correction to tail probabilities. Check CR1 intersections separately. Wild inversion reports tested grid points only. |
| 8.1 · D002–D005, E048, E052, E087, E089, E117 | [Regression, distribution and normality tests](diagnostics.md), [comparisons](../../../../goldens/data/econ/comparisons.md). Aligned rows, fitted OLS and GARCH innovations, nested restrictions, fitted nulls, rank ties and reference laws. | Repeat the lmtest comparisons locally. Durbin–Watson is descriptive and fitted Lilliefors is limited to normal and exponential nulls. |
| 8.2 · D006–D007, E111, E115 | [Multiple endogenous columns, LIML, Fuller and confidence sets](instruments.md), [SUR, restrictions and 3SLS](systems.md). Includes empty and disconnected sets, singularity and nonconvergence. | Julia matches the 2SLS and HC1 k-class controls and six equation-system designs. Iterated affine restrictions differ. The systemfit source replay matched the selected SUR and 3SLS controls. Robust and panel intervals use explicit grids. Cragg–Donald and Sargan assume classical errors. |
| 8.3 · D008–D009, E040, E081 | [Generalized and simulated moments](moments.md), bounded parameters, rank and conditioning, common innovations, serial dependence and influence rows. The published 200-row linear example uses a consistent pilot and centered scores through the callback API. | Reproduce the live gmm fit with the same pilot. The dedicated linear API retains its three weight choices. The general API also admits supplied, optimal, iterated and continuously updated weights. |
| 8.4 · D010–D012, E083 | [Static fits and diagnostics](static_panel.md), [dependence, overlap and transformed IV](panel_errors.md). Compared the Grunfeld panel, time gaps, fixed effects, singleton removal and rank loss. | Julia matches within and between slopes and adds an intercept in differences. Categorical effects use a bounded direct SVD. Acceleration is inactive. |
| 8.5 · D013–D014, E042, E119 | [Difference and system GMM](system_gmm.md), [panel ARDL](../../../../goldens/data/econ/panel_ardl.md). Instruments, collapse and PCA, corrected covariance, serial tests, adjustment and pooling restrictions. | Julia matches difference GMM slopes and corrected errors, MG and DFE long-run slopes and variances. System instruments and Hansen weights differ. Julia PMG did not converge. Long-run ratios and Hausman inference require identification and usable covariance differences. |
| 8.6 · D015–D022, E105–E106, E113, E116 | [Pooled choice](../../../../goldens/data/econ/choice.md), [panel choice and rational inattention](panel_choice.md), [censoring, truncation, selection and counts](../../../../goldens/data/econ/limited.md). R MASS, nnet and survival controls plus a published sampleSelection example. | Repeat joint selection with the package. Julia matches conditional group removal, likelihood and symmetric attention policies. The conditional slope misses the 1e−6 limit. |
| 8.7 · D023–D025, E108, E112, E114 | [Quantile inference and M/S/MM](resistant.md), [penalty paths](model_search.md). Compare objectives in nonunique problems, training-only scaling, fold membership and convergence. | Repeat adaptive paths in glmnet and the new inference cases in quantreg. Information criteria count active coefficients, which can favor weak ridge penalties. |
| 8.8 · D026–D030, E096, E109 | [Smoothing and cutoff designs](../../../../goldens/data/econ/smooth.md). Fourteen controls include fixed-bandwidth rdrobust fits, automatic pilot selection, counts, retained rows and boundary points. | Compare automatic bandwidth selection separately. Fixed bandwidth agreement does not certify selectors or resolve earlier differences in bias correction. |
| 8.9 · D031–D032, E084 | [Adoption, switching, local projections and sensitivity](adoption.md). Compare support, clean controls, aggregation and joint covariance. Simultaneous bands covered 481 of 512 whole paths under the specified null, within the predeclared 465–503 range. | Repeat live did and HonestDiD comparisons. The conservative smoothness intervals use the last pre-period slope. Full optimization over pre-period weights remains outside this result. |

## Multiway and Conley

The [offline R worksheet](sandwich.R) fits eight rows by base R least
squares and forms a dense observation-pair matrix. The [Rust tests](../sandwich.rs)
compare each unique covariance entry within 2e−12 on this small full-rank
design. Expected labels, group counts and the number of clipped eigenvalues
are exact. The two independent constructions are as follows.

* [Multiway clustering](https://sandwich.r-forge.r-project.org/reference/vcovCL.html)
  sums odd-order and subtracts even-order cluster intersections. With no
  correction, give a pair weight one if it shares any label within the same
  dimension. Three identical dimensions reduce to one since 3 − 3 + 1 = 1.
  The corrected version multiplies each component by G/(G−1) × (n−1)/(n−k)
  with its own G. Exclude a single-group dimension.
* [Spatial HAC](https://cran.r-project.org/web/packages/conleyreg/conleyreg.pdf)
  uses caller distance units or a sphere of radius 6371.0088 km.
  Coordinates are latitude then longitude in degrees. The uniform kernel
  includes the boundary and the Bartlett kernel reaches zero there. At unique
  sites the half-unit radius recovers HC0. Time weights multiply spatial
  weights by max(0, 1 − |Δt|/(L+1)). At lag zero only contemporaneous
  observations remain. The equatorial distance per degree also holds on
  the test meridian.
* The uniform window and three-way example each produce one negative
  eigenvalue. Default evaluation rejects them. Projection explicitly
  truncates negative eigenvalues and rounds a rank-one off-diagonal within
  the Cauchy–Schwarz bound for the stored variances. Custom estimators must
  themselves supply a valid named covariance.

## Host checks

Rust passed 787 Econ tests with five skipped and 2,546 Core tests with one
skipped. The [Python controls](../../../../finstack-quant-py/tests/test_econ_empirical.py)
and [public facade controls](../../../../finstack-quant-wasm/tests/facade/econ_empirical.mjs)
include one request and one invalid variant per new operation.
The suite also exercises exception propagation, reentrancy and malformed
callbacks, large signed panel IDs and string group IDs beyond the exact
JavaScript integer range. The small cross-optimizer checks use 1e−8
absolute and relative tolerances. Stronger case-specific controls are in the
linked records.

* CPython 3.14.9 ran 1,410 Econ, runtime documentation and parity checks
  against an isolated development wheel. The Econ stub doctests and type checks passed.
  The new notebook ran in order in an IPython shell.
* Node 24.14.0 passed 199 Econ tests. The full WASM task ran 247 Rust
  tests and 2,356 facade tests. The TypeScript declaration tests passed. The packed
  npm consumer loaded both the facade and codec. [Replay](host_check.py) of the packed development web
  package against the installed wheel matched 1,938 calls over 147 operations.
  The largest absolute difference was 6.70552e−8. The comparison enforces
  identical keys, sequence lengths, integer and categorical results, with
  absolute tolerance 1e−10 plus 1e−8 times the magnitude for floating values.
* The [browser runner](../../../../finstack-quant-wasm/tests/browser/econ.html)
  passed the shared cases in Chrome with [bundled imports](2026-12-29-stage8-10.md#host-replay).
  Separate Node callback tests remain outside the browser suite.
* `mise run --tool julia@1.13.5 econ-julia-test --stage 8` ran eight
  [pinned studies](../../../../goldens/data/econ/julia/README.md#reproduction). The [empirical controls](../../../../goldens/data/econ/julia/empirical.md)
  distinguish matched estimates from the differences in estimands,
  instrument designs, convergence and stopping criteria. Requalify on
  installed release artifacts.

## Resource observations

The [Criterion studies](../../benches/econ/empirical.rs) and
[Node studies](../../../../finstack-quant-wasm/benchmarks/econ.mjs) share
independent fixed inputs. Run
`mise run rust-bench-crate -- finstack-quant-econ econ --filter 'empirical/|wild_cluster'`
and `node finstack-quant-wasm/benchmarks/econ.mjs NAME` for each name.
These measurements on arm64 macOS use the optimized Criterion profile and
development WASM. The two profiles and host overheads differ. Criterion
used ten samples. Node ran a preflight, one warmup and ten timed calls per
process, including conversion in both directions. Growth is the increase
in WASM linear memory capacity from before preflight to the last call.
Process RSS includes runtime and loading costs. These are observations,
not release budgets.

| Case | Rows or design | Criterion ms | Node median ms | Node p95 ms | Growth KiB | Peak RSS KiB | Input bytes |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `wild_cluster` | 144, 4096 sign vectors | 59.945 | 84.85102 | 86.16883 | 64 | 527712 | 3456 |
| `panel_iv` | 16, two-way panel IV | 0.012245 | 0.12456 | 0.15921 | 64 | 523040 | 415 |
| `two_step` | 16, linear GMM | 0.0075288 | 0.07606 | 0.10454 | 64 | 523040 | 305 |
| `grunfeld` | 200, random effects | 0.048448 | 0.72690 | 0.91246 | 64 | 525168 | 5370 |
| `pmg` | 240, two drivers | 1.7246 | 4.11181 | 4.84262 | 128 | 527776 | 12879 |
| `joint_selection` | 500, joint likelihood | 2.9582 | 6.88119 | 7.18417 | 192 | 525680 | 28653 |
| `three_quantiles` | 13, three quantiles | 0.0087717 | 0.08929 | 0.30721 | 64 | 524480 | 240 |
| `automatic_rd` | 17, fuzzy quadratic | 0.36225 | 0.71229 | 0.98333 | 64 | 524368 | 253 |
| `joint_bands` | 124, four horizons | 0.13133 | 0.58394 | 0.72704 | 64 | 525264 | 2072 |

Input bytes count serialized arguments except for the numeric buffers of
`wild_cluster`. The web binary was 195,696,197 bytes with SHA-256
`95413442e84f36aae4c1b2ec4ff091f38da868b33c0a49a6f8eeebcce8b0fcc5`.
Small designs measure call overhead and exercise the reference controls.
Peak scratch, retained storage, exact copy counts, serial versus parallel
workloads and per-estimator browser profiles still need separate instrumentation before
setting production limits.

## Reproduction inputs

SHA-256 of the stage 8 controls and offline reference scripts. Where a Rust
test declares constants inline, its file is the fixture. Calibration notes,
other source versions and method-specific tolerances appear in the linked
records.

| File | SHA-256 |
| --- | --- |
| [adoption.rs](../adoption.rs) | `8ca3e204665ea002c0b2b479450c384ec00c881a3336c8160168455ad24d7976` |
| [choice.rs](../choice.rs) | `6ec1be7c640a9d4f08a0deac65dd1f02e83be64ff8d3ccdb17510f66c58e0ed6` |
| [comparisons.rs](../comparisons.rs) | `bca1cade30e8752e19a243db9f3bdfa84f5a1fdc5b8dd8ecf5517bed56318d63` |
| [custom.rs](../custom.rs) | `cefb879567a86b0ece6eb362928dce31f23273fbf915fb3d8655cf11b41b7bc1` |
| [diagnostics.rs](../diagnostics.rs) | `ccd944ada7aa4038b67324dcd94652a501cd9f3a8011c444cabe732110fbdcc4` |
| [instruments.rs](../instruments.rs) | `fe0e4f18063324e87d9a41a5c1e28c4215d8c719f83545e144992e0be7a97957` |
| [limited.rs](../limited.rs) | `5b64097a36983a5e33c8e32f0d58d7ee7382a46773e1eb6f289d97965059b6d6` |
| [model_search.rs](../model_search.rs) | `ce55862e6f12d23179437902b98a9031216b3097679563fee10fa51ed2ec8e57` |
| [moments.rs](../moments.rs) | `779c3a220435b902ba9216f9984366478e58dc9e025c88ea961dc1717e97b013` |
| [panel_ardl.rs](../panel_ardl.rs) | `0ce5e3c5c96af2a3e2072fdc86bbde9fabfd9871287adb2ae22f6fdd7968dcbf` |
| [panel_choice.rs](../panel_choice.rs) | `1add8e2d805fce6cb25b08ac1bdd1054bbeb42a57bb6d8a830cdacf38d5a07ca` |
| [panel_errors.rs](../panel_errors.rs) | `8cb33f3927ee022d7c096a577c12969e337572177ad88192d8b8baaa43cb889e` |
| [resistant.rs](../resistant.rs) | `e0acf8bc6f373bf11683e29d5fc6841faaff62d1504ea0ebdb1252492cf70a71` |
| [sandwich.rs](../sandwich.rs) | `0400e49bbbdab44b9041d07ee374d6f0b9c0cbe3627b7140ba36f0fec2f83a5e` |
| [smooth.rs](../smooth.rs) | `2f003507e58c6a968b589daa41422a4aa62a65c93e607de53694f97018c4f53b` |
| [static_panel.rs](../static_panel.rs) | `96473de3473afb8c14f59bba0c436d76287ae4bbebcb7ccc5c067dca2038a979` |
| [system_gmm.rs](../system_gmm.rs) | `dcf86873331a331d620cbfbd63a804908656524d916c9d040e5338947501cf24` |
| [systems.rs](../systems.rs) | `ac364187ab775c7e8ea0f08606884a877c82827b32432a78f0d1e8a240f79eaa` |
| [goldens/data/econ/adoption.R](../../../../goldens/data/econ/adoption.R) | `165e44c78c885fa6fd96035a3c05c1b8dd8c6c18ac06813d3bfae9b33bd5177c` |
| [data/adoption_coverage.txt](../data/adoption_coverage.txt) | `15bf4e6316c3c7d630dd1fb2bc4d75d9c0ab10ad5bbb119358c1ea51bc15441b` |
| [goldens/data/econ/choice.R](../../../../goldens/data/econ/choice.R) | `a62721a9931f2b43c4b72198b4006feb9a2e43a4aced17f6d4c87cfe97ebcb4b` |
| [goldens/data/econ/choice.json](../../../../goldens/data/econ/choice.json) | `65df15ca43f89be7632f321c31cf57342dc4d5abdeedcf920406d24857350df0` |
| [goldens/data/econ/comparisons.R](../../../../goldens/data/econ/comparisons.R) | `d272a3ac99228206145f868a516d4d8e52bc6e2fa1e09b2cbcc165d0196b8518` |
| [goldens/data/econ/comparisons.json](../../../../goldens/data/econ/comparisons.json) | `d7fba860aa7067f78fe77b7761bf0f997291e651972ba8814b90dcc24a08fc2d` |
| [reference/instruments.R](instruments.R) | `2b861ead02d8549e8be053c34cb17d43375d7ded21615d81dcdc7ece1cc7b6d3` |
| [goldens/data/econ/limited.R](../../../../goldens/data/econ/limited.R) | `b30d76d270929cba6badb48458cbd4500401b0ce47bf6b3e52b8f5052eb75bea` |
| [goldens/data/econ/limited.json](../../../../goldens/data/econ/limited.json) | `fe087e44c2b98f0cd2f2da94faa3ac7f52d6753af10fa3fe3bdda29185505765` |
| [data/model_search.json](../data/model_search.json) | `61560709ac405b68e124273f5091ec5f773da6aff040da3d72a9af327262b136` |
| [data/moments.csv](../data/moments.csv) | `ecfb7bb90755586060dbd19d29b3d59d98051169a75e345f31fe8a511a851754` |
| [reference/moments_check.R](moments_check.R) | `0b5704cf1d369c943fe11b2572ace4b190c572623a3c4a2ed3fc3436b78f4d82` |
| [goldens/data/econ/panel_ardl.R](../../../../goldens/data/econ/panel_ardl.R) | `226d43c43abd466b6f3330e6aff6a35ecf4866b73fcc99abe232fe937facc94c` |
| [goldens/data/econ/panel_ardl.json](../../../../goldens/data/econ/panel_ardl.json) | `38cb1c0caf1b131bc5c16f13fd2730a9aac00fac7e3e4b3dfd0c90fd46c458c7` |
| [reference/panel_choice.R](panel_choice.R) | `bc0f73eb48b8b1cfa282da5174b3b5c8335379022fe555e606ba069799be2fa6` |
| [reference/panel_errors.R](panel_errors.R) | `1a871805e316af572e8b099bb24d250a0f540789d79650739bbf6eaab9f9a3a5` |
| [data/penalty_path.json](../data/penalty_path.json) | `0e6f34c2e2ed62aeedc1f99bd903b45b3dfe62b6adc9e9fd67f42171c04d0679` |
| [reference/resistant.R](resistant.R) | `3512d896554dc09487746cfe0fbd17f8362ecbcdc09f6f7cef4a4e1c5b3a3a87` |
| [reference/sandwich.R](sandwich.R) | `29fcbbbbf71b614f862758cbf6e6bd8d9a4df7ff9f81b5a5179d770b6e32ecfe` |
| [goldens/data/econ/smooth.R](../../../../goldens/data/econ/smooth.R) | `e659be53f5c8de409b02a18fe9240f7bcfc6e6e1a60f5d25a8d073cb66652b4f` |
| [goldens/data/econ/smooth.json](../../../../goldens/data/econ/smooth.json) | `6a22e2615a8a9759447ae454777486f2357626721f709e951cdee6a3f775c1b2` |
| [reference/static_panel.R](static_panel.R) | `c82b79faeff173e906ae4ce8e1b4fa3f965728c30996d61740bac3201f858861` |
| [data/static_panel_grunfeld.json](../data/static_panel_grunfeld.json) | `c55be55e831940055a633352b8308964ed89efd764b8a889eace47fbbdfc531d` |
| [reference/system_gmm.R](system_gmm.R) | `c9ab01fb9c33a1ddf0ae8155c96fdfcb666e29c0c1df168c604f66e3215d75e1` |
| [reference/systems.R](systems.R) | `2fe901e3c845ffcd10abcafe7427980897f1f7950b87d3b5843cf546e521b25a` |
| [goldens/data/econ/wild.R](../../../../goldens/data/econ/wild.R) | `378654d644176ee53c38d0fd22f728b126d043971d8f13b27b4834f115502137` |
| [goldens/data/econ/wild.json](../../../../goldens/data/econ/wild.json) | `7d08529f8177f98069423334956f6e2951cf3644fcecd066e5452ac1fbd1f7ea` |
| [host_check.py](host_check.py) | `0ee7ac44560a09ab35479bb791ae109658f5e3ddc82e6ca8f0f67057cdcfefe7` |
| [empirical_check.jl](../../../../goldens/data/econ/julia/empirical_check.jl) | `5a0bb4420b01fcf9d75db40b34727fe97b7d88e80b5009580fbebd8ec8e42d97` |
| [wild_check.jl](../../../../goldens/data/econ/julia/wild_check.jl) | `4ebacbbaec0f3bf5fbf4b3746a8ce482bfca0560e24bc026c0f070fbd9df1bcf` |
| [bootstrap.json](../data/bootstrap.json) | `43451c6f8e38bd2a7b5788ce5ba5e045bb1adcc402168b402a9d6e42f9c87b4f` |
| [wild.rs](../regression/wild.rs) | `10c0c7d8b917e6d9b0523d851caf9abcceab3e1bbafe1e82c60bb7ce45f71016` |
| [correlogram.rs](../series/correlogram.rs) | `63160373b1bfc16803b10c33376f162ca2483e0a9c6c6c17866e27aeb725dcd7` |
| [empirical.rs](../../benches/econ/empirical.rs) | `340ecd4df5fbf11d0390baddff15287de31ae85049a5bf1b7da0bb7607c609d6` |
| [econ.mjs](../../../../finstack-quant-wasm/benchmarks/econ.mjs) | `e27c412b20485b2fe3574eccd74965fa67d458e1824fc5e4645ea61849c9d74d` |
| [test_econ_callbacks.py](../../../../finstack-quant-py/tests/test_econ_callbacks.py) | `6888b4fa29bb2632eafdc95c2b5cc7ff9e5260bde115192e4feb97125627903b` |
| [econ_callbacks.test.mjs](../../../../finstack-quant-wasm/tests/facade/econ_callbacks.test.mjs) | `d96b56b32fa3478efd61569b3db7375923f03f0ddb8d5b713d66e960015f3d16` |
| `test_econ_choice.py`, since moved to the [Python goldens](../../../../goldens/python/test_econ.py) | `67963116404e5c8b2542a0ac2f7558c356490bbedffa128485317c29d60d1c3a` |
| `econ_choice.test.mjs`, since moved to the [WASM goldens](../../../../goldens/wasm/econ.test.mjs) | `e49142ab9e0cfb4833e319fcb2654b0da913d410a3de5794c2b96cf845ddb9d9` |
| [test_econ_comparisons.py](../../../../finstack-quant-py/tests/test_econ_comparisons.py) | `43628ed6be31ed5f5f443539265d0308686e67077aa1a3ebca0de6eeb0f129b6` |
| [econ_comparisons.test.mjs](../../../../finstack-quant-wasm/tests/facade/econ_comparisons.test.mjs) | `e19dbe3fcbc3cee063df5e88b424989da4e40a40a81b160e0d1ae9fa2b759fe6` |
| [test_econ_empirical.py](../../../../finstack-quant-py/tests/test_econ_empirical.py) | `0f83c19085bfaf27b6407a87c688a3354da5020e7ab7515e932d086112680548` |
| [econ_empirical.mjs](../../../../finstack-quant-wasm/tests/facade/econ_empirical.mjs) | `30febbcf325224e2b5f3117bf331118cb93a23e3f1bee30bd6154d4ecd143b51` |
| [econ_cases.mjs](../../../../finstack-quant-wasm/tests/facade/econ_cases.mjs) | `bc81016f0c857e0573dfc2f20472661282b01ee188c820530ed01b001a347fcd` |
| [econ_export.mjs](../../../../finstack-quant-wasm/tests/facade/econ_export.mjs) | `6590da52bc5e7192cab36d94b992fc78d358090bcc3079d9ec7fcabdc8d4bf92` |
