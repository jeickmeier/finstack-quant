# Monte Carlo implementation methodology audit

All 28 decision packages were accepted on 2026-11-11. The individual
records retain subsequent amendments, including the 2026-12-22 rough
Heston variance step.

## Scope and revisions

The original 2026-11-05 audit covered 78 Rust files under
`finstack-quant/models/src/monte_carlo` at
`7e82fd03ad98346727769e88dd5ac5d84b56e9fc`. It inspected source and
selected tests without executing them. Descriptions of observed behavior
in the individual records refer to that audit unless dated otherwise.

The [coverage ledger](coverage.json) inventories the 2026-12-30 working
tree. It includes 111 files under [monte_carlo](../../../../finstack-quant/models/src/monte_carlo)
and nine under [capture](../../../../finstack-quant/models/src/capture).
Of these 120 Rust files, 86 implement algorithms, 12 provide supporting
interfaces, 21 contain tests only and one contains generated defaults.
The shared capture code includes lattice diagnostics. Tree pricing itself
belongs to [numerical models](../models-numerical/README.md).

The ledger keeps the original audit revision and date. The inventory base
identifies the checkout before local edits. Each SHA-256 digest identifies
the actual source bytes reviewed. The [defaults asset](../../../../finstack-quant/models/data/defaults/pricer_defaults.v1.json),
core numerical kernels, market inputs, product adapters, integration tests
and host bindings are dependencies outside this file count.

## Methodology inventory

Each decision links to its accepted clauses. The source column points
to a principal implementation. The ledger maps the remaining files and
test modules. The final column describes limits on interpreting the evidence.

| Decision | Source | Current behavior | Qualification boundary |
|---|---|---|---|
| [01 Execution](01-engine-and-estimation.md#accepted-decision-for-checked-monte-carlo-execution-and-estimation) | [pricing](../../../../finstack-quant/models/src/monte_carlo/engine/pricing.rs) | Checks the grid, scheme, correlation and discount before fixed-budget pricing. Pair means count as independent observations. | Thread replay and failure checks do not establish finite variance for a chosen payoff. |
| [02 Philox](02-random-streams.md#accepted-decision-for-checked-philox-streams-and-seed-derivation) | [philox](../../../../finstack-quant/models/src/monte_carlo/rng/philox.rs) | Uses Philox4x32-10, open midpoint uniforms, cached Box–Muller normals and checked stream addresses. | Replay depends on the declared stream mapping and the consumed draw order. |
| [03 Sobol](03-randomized-qmc.md#accepted-decision-for-whole-path-sobol-pricing-and-replicate-diagnostics) | [sobol_bridge](../../../../finstack-quant/models/src/monte_carlo/pricer/path_dependent/sobol_bridge.rs) | Maps equal dyadic blocks to whole paths in chronological or bridge order. | Scramble dispersion is descriptive. Ordinary sample errors and intervals are unavailable. |
| [04 Lognormal paths](04-lognormal-diffusions.md#accepted-decision-for-checked-gbm-and-local-volatility-paths) | [piecewise_gbm](../../../../finstack-quant/models/src/monte_carlo/process/piecewise_gbm.rs) | Integrates piecewise coefficients and carry. GBM has exact transitions and local volatility uses a dedicated log-Euler step. | Surface support, market clocks and mesh error require separate checks. |
| [05 Generic and Gaussian steps](05-generic-steppers.md#accepted-decision-for-checked-coordinatewise-euler-and-exact-gaussian-steps) | [euler](../../../../finstack-quant/models/src/monte_carlo/discretization/euler.rs) | Restricts Euler to eligible coordinates. Brownian and joint OU processes have exact transitions. | Gaussian correlation and Euler stability depend on the chosen law. |
| [06 Dividend jumps](06-cash-dividend-jumps.md#accepted-decision-for-checked-discrete-dividend-jumps-on-exact-grid-knots) | [exact_gbm_dividends](../../../../finstack-quant/models/src/monte_carlo/discretization/exact_gbm_dividends.rs) | Applies declared ex phases and capped jumps on exact GBM nodes. | Dated cash and delayed payment need qualified discount inputs. |
| [07 Hull–White](07-hull-white.md#accepted-decision-for-checked-hullwhite-endpoints-and-curve-fit-boundaries) | [exact_hw1f](../../../../finstack-quant/models/src/monte_carlo/discretization/exact_hw1f.rs) | Integrates explicit scheduled mean levels and noise on stored intervals. | Dated joint discounting and curve fit belong to the rate owner. |
| [08 CIR and CIR++](08-cir-qe.md#accepted-decision-for-checked-cir-and-cir-quadratic-exponential-paths) | [qe_cir](../../../../finstack-quant/models/src/monte_carlo/discretization/qe_cir.rs) | Samples an unshifted factor by quadratic-exponential transition and applies the signed shift on projection. | Transition moments do not qualify the atom probability or time-discretization bias for every parameter set. |
| [09 Heston](09-heston-qe.md#accepted-decision-for-checked-heston-qe-m-paths) | [qe_heston](../../../../finstack-quant/models/src/monte_carlo/discretization/qe_heston.rs) | Uses conditional exponential normalization, a fixed switch and the exact deterministic-variance integral. | An unresolved moment fails the run. Stochastic variance integration has grid error. |
| [10 LMM](10-lmm.md#accepted-decision-for-checked-terminal-measure-lmm-paths) | [lmm_predictor_corrector](../../../../finstack-quant/models/src/monte_carlo/discretization/lmm_predictor_corrector.rs) | Uses terminal-measure predictor-corrector, displaced support and exact fixing knots. | Bond ratios and forward moments need tenor-specific refinement checks. |
| [11 Credit line](11-credit-line.md#accepted-decision-for-checked-revolving-credit-paths) | [credit_line](../../../../finstack-quant/models/src/monte_carlo/discretization/credit_line.rs) | Simulates clamped utilization jointly with explicit spread and rate modes. | Clamping changes the distribution with grid size. Empirical utilization linkage remains product-specific. |
| [12 Schwartz–Smith](12-schwartz-smith.md#accepted-decision-for-checked-schwartzsmith-paths-and-expectations) | [schwartz_smith](../../../../finstack-quant/models/src/monte_carlo/process/schwartz_smith.rs) | Implements the two-factor Gaussian transition and conditional spot expectation. | The measure and futures-curve fit require independent market validation. |
| [13 Fractional noise](13-fractional-noise.md#accepted-decision-for-checked-fractional-noise-and-volterra-drivers) | [volterra](../../../../finstack-quant/models/src/monte_carlo/rng/volterra.rs) | Separates stationary Cholesky increments from the causal RL level plan with sampled variances. | The RL projection retains the exact newest cell. Older-cell covariance is approximate. |
| [14 Rough Bergomi](14-rough-bergomi.md#accepted-decision-for-checked-rough-bergomi-spot-and-pricing) | [rough_bergomi](../../../../finstack-quant/models/src/monte_carlo/discretization/rough_bergomi.rs) | Samples adapted variance. Stochastic-grid equity calls use a bounded put and parity. | Direct stochastic calls lack finite variance. Tail behavior and strip fit limit pricing use. |
| [15 Rough Heston](15-rough-heston.md#accepted-decision-for-checked-rough-heston-paths-and-pricing) | [rough_heston](../../../../finstack-quant/models/src/monte_carlo/discretization/rough_heston.rs) | Applies two moment-matched draws and normalizes spot under the full history, with at most 8,000 intervals. | Wing bias and direct-call second moments require separate qualification. |
| [16 Rough Cheyette](16-rough-cheyette.md#accepted-decision-for-checked-rough-cheyette-paths) | [cheyette_rough](../../../../finstack-quant/models/src/monte_carlo/discretization/cheyette_rough.rs) | Freezes compensated amplitudes and projects rate leverage on the actual grid. | State tests leave within-cell covariance error, curve fit and discounting risk. |
| [17 Terminal and Asian](17-vanilla-and-asian.md#accepted-decision-for-checked-terminal-and-asian-payoffs) | [asian](../../../../finstack-quant/models/src/monte_carlo/payoff/asian.rs) | Checks signed terminal terms, tied fixing rows, prior observations and complete settlement. | The product supplies the fixing calendar and dated payment. |
| [18 Barriers](18-barrier-monitoring.md#accepted-decision-for-checked-monte-carlo-barrier-monitoring-and-rebates) | [barrier](../../../../finstack-quant/models/src/monte_carlo/payoff/barrier.rs) | Distinguishes node touches, GBM bridges, approximate Heston bridges and conditional first-hit rebates. | Monitoring and rebate discount errors need separate price comparisons. |
| [19 Lookbacks](19-lookback-monitoring.md#accepted-decision-for-checked-monte-carlo-lookback-extrema) | [lookback](../../../../finstack-quant/models/src/monte_carlo/payoff/lookback.rs) | Tracks historical extrema and required nodes or conditional GBM extrema. | A bridge needs the specified conditional volatility law. |
| [20 Autocalls](20-autocallable.md#accepted-decision-for-checked-monte-carlo-autocallable-payoffs) | [autocallable](../../../../finstack-quant/models/src/monte_carlo/payoff/autocallable.rs) | Replays coupon, memory, call and redemption decisions on ordered contractual rows. | The dated owner must validate issuer terms, past cash and payment dates. |
| [21 Cliquets](21-cliquet.md#accepted-decision-for-checked-monte-carlo-cliquet-payoffs) | [cliquet](../../../../finstack-quant/models/src/monte_carlo/payoff/cliquet.rs) | Uses the same return lock for known and simulated resets before applying final limits. | Historical anchors and seasoned settlement require contract-level checks. |
| [22 Range accrual](22-range-accrual.md#accepted-decision-for-checked-monte-carlo-range-accrual) | [range_accrual](../../../../finstack-quant/models/src/monte_carlo/payoff/range_accrual.rs) | Counts inclusive observations against the fixed denominator and settles one monetary fraction. | History, tied rows and dated carry must reflect the issued coupon. |
| [23 Holder exercise](23-lsmc-exercise.md#accepted-decision-for-checked-holder-exercise-policy-training-and-pricing) | [engine](../../../../finstack-quant/models/src/monte_carlo/pricer/lsmc/engine.rs) | Freezes a policy on training streams and uses disjoint pricing streams. | Conditional uncertainty excludes policy bias and exercise-mesh error. |
| [24 Continuation regression](24-regression-policies.md#accepted-decision-for-checked-continuation-regression) | [polynomial](../../../../finstack-quant/models/src/monte_carlo/pricer/polynomial.rs) | Holds basis and schema fixed and checks rank before replay. | Feature choice and valuation error remain with each exercise owner. |
| [25 Spot stencils](25-finite-difference-greeks.md#accepted-decision-for-checked-paired-monte-carlo-spot-greeks) | [finite_diff](../../../../finstack-quant/models/src/monte_carlo/greeks/finite_diff.rs) | Uses represented nodes and paired price differences with Student-t intervals. | The finite bump and payoff kink determine discretization bias. |
| [26 Likelihood ratios](26-likelihood-ratio-greeks.md#accepted-decision-for-checked-gbm-likelihood-ratio-greeks) | [lrm](../../../../finstack-quant/models/src/monte_carlo/pricer/path_dependent/lrm.rs) | Uses consumed GBM shocks and complete groups for spot delta and native-unit vega. | Only eligible density-based payoffs can use these scores. |
| [27 Control variates](27-control-variate.md#accepted-decision-for-checked-single-control-monte-carlo-pricing) | [control_variate](../../../../finstack-quant/models/src/monte_carlo/control_variate.rs) | Applies a fixed or independently fitted coefficient to held-out paired PVs. | The control expectation must match the payoff, market and discount law. |
| [28 Capture and simulation](28-capture-and-simulation-contracts.md#accepted-decision-for-checked-path-capture-and-raw-simulation) | [runner](../../../../finstack-quant/models/src/monte_carlo/simulate/runner.rs) | Dispatches explicit process and scheme pairs. Shared capture tracks original physical identities and timed cash. | Retained quantiles describe their own population. Export equivalence must hold for each pricing route. |

## Evidence and decision limits

The inventory identifies implementations and tests. Passing evidence
applies to the cases and budgets reported by each record. Native checks
and external reference panels address different questions. A seeded replay
can identify a changed draw sequence but cannot measure continuum bias.

Remaining work includes cross-host replay and error parity, device-specific
resource limits, product-level price and risk tolerances, and the
[pricing capture equivalence checks](../../../PRICING_CAPTURE.md#equivalence-checklist).

## Simulation acceptance budgets

These are fixed experiments. A budget applies to the specified parameters,
payoff, grid, observation convention and estimator. A grid cell is an actual
interval after mandatory events have been inserted. Path counts below refer
to independent Philox groups unless a row identifies trajectories or Sobol
points. An antithetic group comprises two complete trajectories.

### Admission and ownership

The [raw dispatch](../../../../finstack-quant/models/src/monte_carlo/simulate/runner.rs)
checks the [process and scheme](../../../../finstack-quant/models/src/monte_carlo/simulate/spec.rs)
together. The exact family covers GBM, event-adjusted GBM, multi-GBM,
Brownian, multi-Brownian, multi-OU and one-factor Hull–White. Schwartz–Smith
has a separate exact joint step. CIR and CIR++ use QE, Heston uses QE-M,
local volatility uses log-Euler and displaced LMM uses predictor-corrector.
Rough Bergomi, rough Heston and rough Cheyette each own their history and
step. The credit-line transition is Rust-specific. Raw simulation does
not select a payoff or a pricing numeraire.

- Constructors and wire readers check parameter domains. A caller assembling
  raw coefficient arrays must supply the declared units, measure, coordinates,
  correlations and horizon. The process checks the opening state and grid.
  The [engine](../../../../finstack-quant/models/src/monte_carlo/engine/pricing.rs)
  checks scheme eligibility, correlation ownership, dimensions, event coverage,
  storage and discounting. A generic Rust payoff or process still requires the
  caller to establish that its observables, measure and payment conventions agree.
- For spot settlement use the named underlying and all required events.
  Vanilla, discrete Asian and other observed claims need the contractual prices
  at those nodes. Continuous lookback extrema require qualified log-GBM cells.
  Barrier bridges require qualified GBM cells or the explicitly approximate
  Heston integrated-variance law. Applying a spot bridge to a rate, utilization,
  a dividend jump or a generic volatility path has no support here.
  [Barrier](18-barrier-monitoring.md) and [lookback](19-lookback-monitoring.md)
  records give the separate monitoring and history requirements.
- A scalar deterministic discount works for cash in one settlement unit.
  Dated flows must first be aligned to that unit. Short-rate discount paths,
  terminal-measure LMM bond ratios and dated exercise need their own adapters.
  Holder LSMC, paired spot stencils, GBM scores and the arithmetic Asian
  control have separate admission rules in [23](23-lsmc-exercise.md),
  [25](25-finite-difference-greeks.md), [26](26-likelihood-ratio-greeks.md)
  and [27](27-control-variate.md).
- Bounds protect resources. The [pricing configuration](../../../../finstack-quant/models/src/monte_carlo/engine/config.rs)
  admits 2 to 10,000,000 ordinary pricing groups. The capture ceiling is
  100,000 physical paths. The generic workspace limit is 512,000,000 bytes,
  with separate checks for layout, history, work and requested retention.
  Smaller model limits still apply. None of these limits selects a sample size.

### Reference panels

SE means the standard error of the stated statistic. The tolerances below
are regression checks. They are not confidence levels for a suite of tests.
The [raw process tests](../../../../finstack-quant/models/src/monte_carlo/simulate/tests/core.rs)
use 20,000 unpaired paths and seed 20261004 for the moment checks below.
They compare means to four estimated SE. Other panels name their own budgets.

| Process or estimator | Budget and independent target |
| --- | --- |
| [Philox](02-random-streams.md) and [capture](28-capture-and-simulation-contracts.md) | Published mixed and zero Random123 blocks pin word order. Reflected Box–Muller GBM states check the actual stream. Last-block exhaustion, serial and parallel equality, restored coordinates and exact retained IDs test execution separately from financial accuracy. |
| [Sobol](03-randomized-qmc.md) | Four blocks of 4,096 points, both constructions, seeds zero and the largest 64-bit seed. The [two-step forward and digital](../../../../finstack-quant/models/src/monte_carlo/pricer/path_dependent/tests.rs) use closed-form PVs with absolute budgets 0.10 and 0.007. The replicate spread is descriptive. No inferential SE or confidence interval is assigned. |
| [GBM](04-lognormal-diffusions.md), [Gaussian](05-generic-steppers.md) and [dividends](06-cash-dividend-jumps.md) | Eight steps give reference GBM mean 103.0454534 and variance 684.8257353, Brownian mean 1.3 and variance 0.25. A 32-step two-asset sample targets terminal correlation 0.5939878262 within 0.01810. Two OU means at 252 steps are 1.1353352832 and −0.3934693403. The dividend example targets 100.4752628 after the proportional and cash events. |
| [Hull–White](07-hull-white.md) and [Schwartz–Smith](12-schwartz-smith.md) | Four-step Hull–White terminal mean 0.0365201311 and variance 0.00004988147. Four-step joint commodity factors target one-year spot expectation 58.62876188 and first-cell innovation correlation 0.298261523. These endpoint checks leave bank-account discounting and product cash timing to their owners. |
| [CIR and CIR++](08-cir-qe.md) | At ln(2) years, the one-step QE atom of 1/3 for a zero start and long-run level 0.25 is spurious. The exact scaled chi-square law has no atom. The 20th percentile must become positive at 16 steps. For level zero and initial one, true absorption has mass exp(−2), bracketed by the 10th and 17th percentiles at 16 steps. The noncentral panel checks median and 90th percentile against independently inverted Poisson mixtures at 8 and 32 steps, Feller ratios 0.5, 1, 2 and 4, within five asymptotic quantile SE rounded up. CIR++ checks the signed shift separately. |
| [Heston](09-heston-qe.md) | Fifty steps target forward 103.0454534 and variance mean 0.0472932943. The [QE-M call panel](../../../../finstack-quant/models/src/monte_carlo/pricer/heston.rs) uses 8,192 pairs at 2, 8 and 32 steps against independent Fourier values 8.5995881013 and 7.6697767877. Allow five pair SE plus 0.5, 0.125 or 0.03125 price units respectively. Moment poles must error. |
| [Local volatility](../../../../finstack-quant/models/src/monte_carlo/process/local_vol.rs) | For explicit σ(t) = 0.1 + 0.2t, 12,288 pairs at 1, 4, 16 and 64 steps must recover each finite-grid Black call within five SE. Continuous variance 13/300 gives undiscounted call 9.4219498650. Absolute budgets including grid bias shrink from 4.50 to 1.40, 0.65 and 0.47. A separate premium-calibrated skew uses 100,000 pairs at 50, 100 and 150 steps by expiry, 15 QuantLib premiums and 0.0025 absolute implied-volatility tolerance. |
| [LMM](10-lmm.md) | The [terminal-measure panel](../../../../finstack-quant/models/src/monte_carlo/discretization/lmm_predictor_corrector.rs) checks 60,000 eight-step terminal forwards against displaced lognormal moments and quantiles. With nonzero cross drift, 16,384 paths at 4, 16 and 64 steps target mean 0.03716589506 within 0.0012 from independent binomial integration. A separate zero-innovation path converges to 0.02980524010 with 1, 4, 16 and 64 step error bounds 1.5e−5, 9.4e−7, 5.9e−8 and 3.7e−9. |
| [Credit-line utilization](11-credit-line.md) | The [clamped Gaussian panel](../../../../finstack-quant/models/src/monte_carlo/discretization/credit_line.rs) uses 100,000 draws per grid, one-step boundary probabilities 0.40129367 and 0.01222447, and means 0.21284404 and 0.23081568 for one and two cells respectively, within 0.00791. Clamping changes the law on refinement. |
| [Fractional noise](13-fractional-noise.md) and rough models | Preserve actual-grid covariance and distinguish stationary increments from the Volterra driver. [Bergomi](14-rough-bergomi.md) checks 200,000 paths at 100 steps and an independent 131,072-path panel at 2, 8, 32 and 64 steps. [Rough Heston](15-rough-heston.md) has seven Fourier comparisons at 100 steps and a hard ceiling of 8,000 intervals. [Cheyette](16-rough-cheyette.md) checks 65,536-path uniform and graded grids at 4, 16 and 64 steps. This last check concerns factors only. |
| Exercise, sensitivities and control | [Holder stopping](23-lsmc-exercise.md) uses 20,000 training and 200,000 pricing groups against the integrated two-date put 6.4896326729. [Spot stencils](25-finite-difference-greeks.md) use 16,000 pairs at 99, 100 and 101 against delta 0.586780115041 and gamma 0.018947785514 within five SE. [Likelihood ratios](26-likelihood-ratio-greeks.md) use the consumed innovations and native vega per unit volatility. [Asian control](27-control-variate.md) checks four seeds with 128 pilot and 512 held-out groups against the two-fixing call 6.3991343134. |

### Interpreting the checks

Use strict or explicitly flat surface boundaries. Pointwise Dupire diagnostics
cannot stand in for calibrated diffusion inputs. A calibrated grid must match
the spot and forward convention. The prescribed dividend cap, utilization
clamp and QE atom are part of their respective laws. Do not repair a failed
moment, extrapolate a missing schedule or replace a singular correlation
with independent noise. A declared correlation tolerance controls the
factorization and must preserve the intended rank within that tolerance.

The ordinary fixed-sample interval uses independent groups, finite variance
and a Student-t approximation. For fitted policies and control coefficients
it conditions on the training sample. It excludes discretization, calibration,
policy error and omitted tail scenarios. A precision check after the run does
not make it sequential. No sequential stopping method is selected here.

Simulation defaults remain local to each product. For example, the
[dated Asian GBM pricer](../../../../finstack-quant/valuations/exotics/src/exotics/asian_option/pricer/mc.rs)
starts with 100,000 unpaired groups, uses the contractual fixing grid and
[derives the seed](../../../../finstack-quant/valuations/core/src/instruments/pricing/monte_carlo.rs)
from instrument and scenario. A controlled run requires the pilot and pricing
budgets. The raw, Heston and rough-equity controls are explicit on their
respective routes. The panels give no uniform weak-error bound over parameters,
certification of tail loss, Heston barrier convergence guarantee or automatic
approval of a dated product's default budget.
