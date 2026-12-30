# External Julia comparisons · 2026-12-13

These studies use the public API of
[MacroEconometricModels.jl 2.1.0](https://github.com/FriedmanJP/MacroEconometricModels.jl/tree/6df1a43128650bef96b84d5391a6262bd93b30b9)
as an external reference. The Rust crate, wheel and WASM package have no
Julia dependency. Inputs use original synthetic studies and documented public presets.
The comparisons use [common targets](../../../../finstack-quant/econ/tests/reference/EVIDENCE.md) such as the R and
Python fixtures and hand calculations tested in Rust. Passing a study
includes reproducing documented differences.

## Expanded studies · 2026-12-29 and 2026-12-30

Julia 1.13.5 completed 16 studies on 29 December. The [30 December run](../../../../finstack-quant/econ/tests/reference/2026-12-30-shared.md)
completed all 19, including the optional regression exchange. The
[combined evidence](../../../../finstack-quant/econ/tests/reference/2026-12-29-stage8-10.md) includes the corresponding
R, Python and WASM runs. The counts below include checks of documented
differences. Read the reported convergence and comparison flags alongside
the assertions.

| Stage | Study | Reference notes |
| --- | --- | --- |
| 8 | [Wild bootstrap and grid inversion](wild_check.jl) | [56 checks](../../../../finstack-quant/econ/tests/reference/2026-12-29-inference.md#julia-enumeration-and-inversion) |
| 8 | [Regression, IV, systems, panels, count models, selection and cutoff designs](empirical_check.jl) | [137 checks](empirical.md) |
| 9 | [Filters, roots, cointegration, VAR, VECM, shocks and accuracy](series_check.jl) | [100 checks](series.md) |
| 10 | [Filtering, memory, X-11, thresholds, volatility, Bayesian VAR, factors and bridge vintages](latent_extended_check.jl) | [123 checks](latent_extended.md) |
| 11 | [Input-output accounts, trade and production networks](io_check.jl) | [180 checks in the separate Stage 11 run](io.md) |
| 12 | [Structural models and policy](structural_check.jl), [grid decisions](bellman_check.jl) and [preset controls](structural_presets_check.jl) | [68 numerical checks and four Bellman runs](structural.md), [67 checks across 40 presets](../../../../finstack-quant/econ/tests/reference/structural_presets.md) |
| 13 | [Public API](coverage_check.jl) and [shared workflows](shared_check.jl) | [Dispatch inventory](../../../../finstack-quant/econ/tests/reference/2026-12-30-coverage.md), [180 assertions and optional JLD2 exchange](shared.md) and [separate optional solver comparison](optional/README.md) |

## Results for policy studies

| Study | What agreed | What a researcher needs to align |
| --- | --- | --- |
| [Linear regression](linear_transform_check.jl) | All five checks passed for the five-point example, including the intercept 2, slope 1.3, residual order and classical and HC0 covariance. | Include the constant explicitly in the Julia design. Quant adds it when requested. |
| [Panels](panel_check.jl) | After matching the retained observations, fixed-effect slopes, masks, absorbed dimensions and within residuals matched. The largest within-residual difference was 5.1e−12 or less. | In one entity-only example Julia kept 18 rows, Quant kept 17 after pruning. The Julia two-way residual field retained date effects in these cases. Compare explicitly absorbed columns. Quant counts the full absorbed rank for CR1. |
| [IV](gmm_check.jl) | On 16 observations the classical and HC1 slopes, covariance and structural residuals agreed within 8e−15. The classical Anderson–Rubin F statistic and robust tail probability agreed. | With two exclusions Julia displayed an HC1 statistic of 58.3732. Its p-value of 4.4550e−26 matched the full Wald statistic 116.7464 reported by Quant. The HC1 first-stage Wald statistic of 120.1518 is distinct from the classical F of 39.3752. |
| [Panel IV](panel_check.jl) | With explicit date indicators the treatment slopes, residuals and partial R² matched. The hand example gave 3 and 0.5 for the slope and partial R². | For the 16-row case Julia's panel Anderson–Rubin result was 16.5686 on the supplied columns. After entity centering, 613.0408 × 2 restrictions × 6/10 degrees-of-freedom adjustment gives Quant's CR1 Wald statistic of 735.6489. Julia warned about near singularity on this case and weak instruments on the hand example. |
| [GMM](gmm_check.jl) | With explicit matching weights, the three linear coefficient, covariance and objective comparisons agreed to within 7e−14. | Julia’s general two-step result matched an identity pilot with centered moments, J = 2.8600 and p = 0.0908. Quant's two-stage pilot and uncentered moments produced J = 4.1811 and p = 0.0409. The choice changes a 5% test decision. |
| [Staggered adoption](did_check.jl) | The noisy panel's eight cohort cells and five event estimates matched within 4.7e−14. | See the aggregation and covariance results below. |
| [Cutoff designs](rd_check.jl) | Both exact examples and all six noisy conventional effects matched. The three sharp corrected jumps also matched. | Changing the bias and variance conventions changes whether a fuzzy interval includes zero. |

### Staggered adoption

With never-treated controls and a universal pre-period, the 31-unit study
gave Julia overall ATT 7.25794. This equals the simple mean of the
supported post-adoption horizons. Weighting the same cells by treated
observations recovers Quant's 7.61628. Julia returned a zero overall
estimate on both noiseless examples, although its cells recover Quant's
6.8 and 5.75 with the treated-observation weights.

The event-zero standard errors were 0.38543 and 1.00710 in Julia and
Quant respectively. Adding the estimated cohort-share contribution to
the Julia event covariance brought its largest entrywise difference from
the R-checked covariance down from 0.92356 to 2.46e−10. Quant retains
the sampling uncertainty in the estimated shares.

### Regression discontinuity

All six robust standard errors differed. In the sharp cases, the Julia
values could be reproduced with linear residuals restricted to the main
window and the corrected weights. Quant uses quadratic pilot residuals
on the union of both windows. The Julia fuzzy results matched a ratio of
corrected jumps. Quant uses a first-order correction to the conventional
ratio, with a joint sandwich for the two jumps.

With both bandwidths set to 4, the fuzzy results were as follows.

| Calculation | Corrected estimate | Robust SE | 95% interval |
| --- | ---: | ---: | ---: |
| Julia | 2.6792 | 0.7853 | [1.1401, 4.2183] |
| Quant and [rdrobust](../rd_check.py) | 2.3655 | 1.8319 | [−1.2249, 5.9559] |

All three Julia fuzzy intervals excluded zero. All three Quant intervals
included it. Julia's reported support included the two zero-weight
endpoints in the example above. Quant counts positive kernel support.

## Forecasting and economic systems

- [Series transformations](linear_transform_check.jl) passed all 14
  checks on the six-level example, including the seven inverse operations.
- [Correlograms](correlogram_check.jl) agreed to 1e−12 on the regular
  sample for four lags of ACF, PACF and CCF, both long-run covariance
  kernels and the final Ljung–Box statistic. Compare p-values at the
  same degrees of freedom. Quant's example deducts one fitted parameter.
  On the seven-observation sample with a missing period, the Julia vector
  call treated successive rows as adjacent, giving lag-one ACF −0.3040.
  Quant used five pairs exactly one period apart, giving −0.0919, and
  marked the consecutive-period Ljung–Box test unavailable.
- [VAR](var_check.jl) reproduced the hand VAR(1) and R VAR(2) with
  maximum absolute differences below 1e−12. Match the ML innovation
  covariance, request H+1 Julia impulse slices to include impact, transpose
  the variance-share axes and add Quant's initial and deterministic paths
  for the historical comparison. The hand Granger result is Wald χ²
  3.13043 with p = 0.07684 in Julia. Quant's F(1,5) = 1.95652 gives
  p = 0.22075. Scaling F by the lag count and the sample-to-residual-df
  ratio reconciles the statistics. The reference distributions differ.
- [State-space models](latent_check.jl) required matching first-date
  priors. In the tested model the Julia initial moments advance by one
  transition before the first observation. The raw log likelihood was
  −12.01195. Supplying the implied pre-transition moments gave −12.20139,
  matching Quant. Matched estimates, covariance blocks and forecasts
  agreed within 2e−15 on the ragged example. This conversion uses the
  nonsingular transition and admissible implied covariance in that case.
- [ARIMA](latent_check.jl) gave the same AR(1) point forecasts with
  innovation variances 18/8 in Julia and 18/9 in Quant. The 13-level
  drift example matched with forecasts 27, 29 and 31. Julia rejected
  the five-level drift example. With moving averages, initialization
  and variance conventions matter. On the 32-point ARMA(1,1) series,
  Julia returned 32 residuals and a first forecast of 0.73382. Quant
  conditions on the first observation, initializes presample innovations
  at zero and returned 31 innovations and a first forecast of 0.58975.
  These fits are not interchangeable.
- [Sector accounts](io_check.jl) cover demand and price shocks, RAS,
  GRAS, polar decomposition, regional emissions, value chains, ICIO
  parsing, equilibrium, incidence and welfare. The [study notes](io.md)
  give independent reference values and conventions. On the hand table,
  Julia concentration matched squared Domar weights summed to 1.13379,
  while Quant uses gross-output shares and gives 0.55556. In the
  three-sector example compare total value added in Julia with labor
  payments in Quant. The Julia closure matched normalized final demand.
  Quant uses explicit household purchases relative to labor income.
- [Linear equilibrium](structural_check.jl) reproduced 15 hand targets
  across the demand, spending and supply-chain studies. The largest
  absolute difference was below 1.8e−15. An extra initial preference
  shock in the spending model moved the Julia steady state (6, 4) to
  the supplied Quant initial values (2, 0). The inventory example uses
  two states and two actions. Julia's tested grid solver rejected both
  dimensions below three.
- On two [three-point grids](bellman_check.jl), Julia and the
  [Quant web binary](bellman_check.mjs) agreed on every optimal action.
  Both states x and actions a range over 0, ½ and 1. The next state is
  1 − a and the discount is ½. With reward 2x − 2|x − a| the optimal
  action is x and the values are 4/3, 2 and 8/3. With reward 4x − |x − a|
  the optimal action is always zero and the values are 3, 4.5 and 6.
  Quant value and policy iteration and Julia value iteration with zero
  or five Howard steps each agreed with these targets within 2e−12.
  Across eight pairs the largest absolute value difference was below
  2.43e−12. This comparison covers deterministic transitions on the grid.

These are observations on specified samples. They cannot establish general
properties of an external implementation. Structural policy solvers, other
model variants and the [remaining inventory](../../../../finstack-quant/econ/tests/reference/INVENTORY.md) still
require separate comparisons.

## Reproduction

From the workspace root, list studies or run a single stage with the
[runner](run.sh). Omitting the stage runs all 19 studies, including the
[API reconciliation](../../../../finstack-quant/econ/tests/reference/2026-12-30-coverage.md) and shared study. Every run checks the API
inventory first. A failed assertion or missing prerequisite stops the run.

```sh
mise run econ-julia-test --list
mise run econ-julia-test --stage 8
mise run econ-julia-test --stage 9
mise run econ-julia-test --stage 10
mise run econ-julia-test --stage 11
mise run econ-julia-test --stage 12
```

For stage 13 or a complete run, build the native example and pass its
absolute path to include the [JLD2 exchange](shared.md). Without
`ECON_QUANT_BRIDGE`, the [shared study](shared_check.jl) prints
`Host-assisted Quant archive exchange skipped` and can still pass the
other checks. Choose one of the last two commands.

```sh
cargo build -p finstack-quant-econ --example regression_exchange
export ECON_QUANT_BRIDGE="$PWD/target/debug/examples/regression_exchange"
mise run econ-julia-test --stage 13
mise run econ-julia-test
```

The [optional numerical backends](optional/README.md) run separately
from these 19 studies. Both recorded optional runs passed 54 of 58
assertions and exited with a nonzero status.

The runner uses Julia 1.13.5 installed through mise or on PATH.
Run
`mise run --tool julia@1.13.5 econ-julia-test` to provision it for this
task. The [project](Project.toml) pins the revision and the
[manifest](Manifest.toml) fixes its dependency graph, including DataFrames
1.8.3. Stage 9 and the complete suite need Rscript with jsonlite for the
VAR study. Listing needs neither runtime. The
[manual CI workflow](../../../../.github/workflows/econ-julia.yml)
provisions the tools and accepts the same stage choices. Choosing `13`
or `all` also builds the native Rust example and runs the
JLD2 exchange against it. The [replay instructions](../../../../finstack-quant/econ/tests/reference/2026-12-30-replay.md#timing-and-reproduction)
include the matching Rust, R, Python and WASM checks.

The runner instantiates the project once per invocation. It uses
`target/econ-julia/depot` unless you supply `JULIA_DEPOT_PATH`.
A cold depot needs network access. Each study runs in a fresh process
with a single Julia thread, one OpenBLAS thread, no startup file and
only the active project and standard libraries on the load path. The
scripts check Julia against the documented common targets. Run
`mise run rust-test-crate -- finstack-quant-econ` separately to test
Quant against its controls.

For a direct web comparison after `mise run wasm-pkg` and a Julia run,
use the same depot and working directory.

```sh
export JULIA_DEPOT_PATH="${JULIA_DEPOT_PATH:-$PWD/target/econ-julia/depot:}"
export OPENBLAS_NUM_THREADS=1
project=goldens/data/econ/julia
set -o pipefail
julia --startup-file=no --threads=1 --project="$project" "$project/bellman_check.jl" |
  node "$project/bellman_check.mjs"
```

The latent-state script prints estimates and an expected short-series
error. The printed cases include intentional comparisons of different
initializations. Review the numeric outputs against [kalman.json](../kalman.json)
and [arima.json](../arima.json). The package and scripts are excluded from
the Cargo distribution.
