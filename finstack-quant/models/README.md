# finstack-quant-models

Reusable product-independent model engines for quantitative finance. The crate
owns closed-form and Fourier pricing formulas, volatility models, PDE and tree
solvers, dynamic term-structure models,
structural-credit and correlation models, and Monte Carlo simulation.
It also owns reusable liquidity estimators, liquidity-adjusted risk, and
market-impact engines.
Instrument definitions, market resolution, calibration orchestration, pricing
registries, metrics, and valuation results remain in `finstack-quant-valuations`.

Shared calculation ownership is indexed in [`ARCHITECTURE.md`](../../ARCHITECTURE.md#calculation-index).

Within [`monte_carlo`](src/monte_carlo/mod.rs), four traits define the simulation
contracts: [`RandomStream`](src/monte_carlo/traits.rs),
[`StochasticProcess`](src/monte_carlo/traits.rs),
[`Discretization`](src/monte_carlo/traits.rs), and
[`Payoff`](src/monte_carlo/traits.rs). Import concrete types from their owning
modules; no wildcard prelude is provided.

## Position in the stack

Depends on `finstack-quant-core` and `finstack-quant-cashflows`. It does not depend on `finstack-quant-valuations`, so
instrument pricing can build on it without a cycle.

Consumed by `finstack-quant-valuations` (Monte Carlo pricers for exotics and rate
products), re-exported from the umbrella crate as `finstack_quant::models`,
and surfaced through both binding crates.

Factor models are not part of this crate: they are `finstack-quant-factor`
([`../factor`](../factor/README.md)), which the umbrella mounts at
`finstack_quant::models::factor`. This crate must not depend on it, because every
valuations crate depends on this one. The checked-in schemas under
[`schemas/`](schemas) include factor-owned artifacts for the same reason, and are
written by the umbrella's `gen_models_schemas` binary
during `mise run gen-write`.

The crate enables `json-schema` by default (`default = ["json-schema", "finstack-quant-core/default", "finstack-quant-cashflows/default"]`); there is no `mc` feature and all numerical modules are always compiled. `rayon` is a target-gated dependency (`[target.'cfg(not(target_arch = "wasm32"))'.dependencies]`), so `wasm32` builds exclude `rayon` and run serially without a thread pool.

## Public surface

| Module | Contents |
|--------|----------|
| `types` | Canonical `OptionType`, `ExerciseStyle`, and `OptionMarketParams` |
| `closed_form` | Black-Scholes/Black-76, implied volatility, exotics, and Heston Fourier formulas |
| `fourier` | Characteristic-function models and the product-independent COS pricing engine |
| `rates` | Interest-rate models: Hull-White parameters and pricing kernels, the HW1F Monte Carlo and LSMC engines (`rates::hw1f`), plus Diebold-Li and PCA dynamic term structures |
| `volatility` | SABR parameters, smile, and calibration; FX ATM / risk-reversal / butterfly quote conversion (`get_fx_delta_vol`, `materialize_fx_delta_surface`) |
| `liquidity` | Roll and Amihud estimators, days-to-liquidate tiering, Bangia LVaR, Almgren-Chriss execution impact, and Kyle lambda |
| `pde` | One- and two-dimensional grids, steppers, and solvers |
| `trees` | Equity, short-rate, and multi-factor tree engines |
| `credit` | Structural credit, rating-factor tables, migration, PD calibration, scoring, LGD/EAD, recovery waterfalls, liability-management analytics, structured-credit pool default/prepayment/correlation engines, dynamic recovery, endogenous hazard, and toggle exercise. Defaults are loaded from `data/credit/credit_assumptions.v1.json` under `models.credit_assumptions.v1`. |
| `correlation` | Copulas, recovery models, latent-factor models, and portfolio-loss simulation |
| `capture` | Pricing path and tree recorders, shared events, distribution summaries and tables |
| `monte_carlo` | Random streams, stochastic processes, discretizations, payoffs, execution engines, pricers, Greeks, results, and embedded defaults |

`monte_carlo::simulate::simulate_paths` returns compact simulated paths for any
built-in process and discretization scheme selected by a serializable
`PathSimulationSpec`, bypassing the payoff machinery. That includes the
path-dependent processes (`lmm`, `rough_bergomi`, `rough_heston`,
`cheyette_rough`); `FbmSpec` selects the fractional-noise generator of the two
that consume one. It is the one
path-simulation entry point and is bound in Python and WASM.

Antithetic pairing is **not** in `control_variate` — it is implemented inline
in the engine loop and configured with `McEngineConfig::antithetic`.

### Processes

| Module | Types |
|--------|-------|
| `process::gbm` | `GbmParams`, `GbmProcess`, `MultiGbmProcess` |
| `process::gbm_dividends` | `Dividend`, `GbmWithDividends` (requires its dedicated scheme) |
| `process::brownian` | `BrownianParams`, `BrownianProcess`, `MultiBrownianProcess` |
| `process::heston` | `HestonProcess`; uses `HestonProcessParams` combining continuous carry with canonical `volatility::heston::HestonParams` |
| `process::cir` | `CirParams`, `CirProcess`, `CirPlusPlusProcess` |
| `process::ou` | `HullWhite1FParams`, `HullWhite1FProcess`, `calibrate_theta_from_curve` |
| `process::multi_ou` | `MultiOuParams`, `MultiOuProcess` |
| `process::schwartz_smith` | `SchwartzSmithParams`, `SchwartzSmithProcess` |
| `process::lmm` | `LmmParams`, `LmmProcess` |
| `process::rough_bergomi` | `RoughBergomiParams`, `RoughBergomiProcess` |
| `process::rough_heston` | `RoughHestonParams`, `RoughHestonProcess` |
| `process::cheyette_rough` | `CheyetteRoughVolParams`, `CheyetteRoughVolProcess` |

Correlation helpers `apply_correlation`, `cholesky_decomposition`, and
`cholesky_correlation` live in `finstack_quant_core::math::linalg` and are
imported from core directly. A process declares
its factor correlation via
`StochasticProcess::factor_correlation`; the engine Cholesky-factors it and
applies it to the raw shocks unless the scheme reports
`applies_correlation_internally()`.

### Discretization schemes

| Module | Types |
|--------|-------|
| `discretization::exact` | `ExactGbm`, `ExactMultiGbm`, `ExactMultiGbmCorrelated` |
| `discretization::exact_gbm_dividends` | `ExactGbmWithDividends` |
| `discretization::exact_hw1f` | `ExactHullWhite1F` |
| `discretization::euler` | `EulerMaruyama`, `LogEuler` |
| `discretization::milstein` | `Milstein` |
| `discretization::qe_heston` | `QeHeston` |
| `discretization::qe_cir` | `QeCir` |
| `discretization::schwartz_smith` | `ExactSchwartzSmith` |
| `discretization::lmm_predictor_corrector` | `LmmPredictorCorrector` |
| `discretization::rough_bergomi` | `RoughBergomiEuler` |
| `discretization::rough_heston` | `RoughHestonHybrid` |
| `discretization::cheyette_rough` | `CheyetteRoughEuler` |

A process may declare `dedicated_scheme()`. Pairing it with anything else is
rejected at runtime rather than silently simulating the diffusion only (which is
what dropping discrete dividends or jumps would do).

## Pricing workflow

1. Build an `McEngineConfig` with a time grid and runtime options, then pass it
   to `McEngine::new`.
2. Construct the pricing RNG. Set `config.seed` to record its seed when known.
3. Pick a `StochasticProcess` and a compatible `Discretization`.
4. Supply the initial state as a raw `&[f64]` of length `process.dim()`.
5. Pick or implement a `Payoff`.
6. Bundle them in `McPricingInputs` with the currency and scalar discount
   factor, then call `price()`. The result includes an estimate, run metadata
   and any requested diagnostics.

The engine owns the path loop, Welford online statistics, deterministic chunked
reduction and optional path capture. Every run uses its full path budget.

### Generic engine

```rust
use finstack_quant_core::currency::Currency;
use finstack_quant_models::monte_carlo::discretization::exact::ExactGbm;
use finstack_quant_models::monte_carlo::engine::{McEngine, McEngineConfig, McPricingInputs};
use finstack_quant_models::monte_carlo::payoff::vanilla::European;
use finstack_quant_models::types::OptionType;
use finstack_quant_models::monte_carlo::process::gbm::GbmProcess;
use finstack_quant_models::monte_carlo::rng::philox::PhiloxRng;

let engine = McEngine::new(
    McEngineConfig::uniform(25_000, 1.0, 252)
        .expect("valid Monte Carlo configuration")
        .parallel(true),
);

let rng = PhiloxRng::new(11);
let process = finstack_quant_models::monte_carlo::process::gbm::GbmParams::new(0.03, 0.01, 0.20).map(GbmProcess::new).expect("valid GBM parameters");
let disc = ExactGbm::new();
let payoff = European::new(OptionType::Call, 100.0, 1.0, 252);
let discount_factor = (-0.03_f64).exp();

let result = engine
    .price(McPricingInputs {
        rng: &rng,
        process: &process,
        disc: &disc,
        initial_state: &[100.0],
        payoff: &payoff,
        currency: Currency::USD,
        discount_factor,
    })
    .expect("pricing should succeed");

println!("{}", result.estimate);
```

`discount_factor` is a scalar, not a rate: the engine imposes no compounding or
day-count convention. Callers holding a flat continuously compounded rate and a
year fraction should build it with
`finstack_quant_core::cashflow::flat_discount_factor`.

### Pricing with captured paths

Set `McEngineConfig::capture` to retain selected physical trajectories from
the actual price. Use `with_process` to attach the model’s coordinate names and parameters.
The sample seed controls membership independently of the pricing stream.

```rust
use finstack_quant_core::currency::Currency;
use finstack_quant_models::capture::PathRequest;
use finstack_quant_models::monte_carlo::discretization::exact::ExactGbm;
use finstack_quant_models::monte_carlo::engine::{McEngine, McEngineConfig, McPricingInputs};
use finstack_quant_models::monte_carlo::payoff::vanilla::European;
use finstack_quant_models::monte_carlo::process::gbm::{GbmParams, GbmProcess};
use finstack_quant_models::monte_carlo::rng::philox::PhiloxRng;
use finstack_quant_models::types::OptionType;

let process = GbmProcess::new(GbmParams::new(0.03, 0.01, 0.20).expect("valid GBM"));
let mut config = McEngineConfig::uniform(10_000, 1.0, 12)
    .expect("valid grid")
    .capture(PathRequest::sample(200, 17).with_payoffs())
    .with_process(&process)
    .antithetic(true)
    .parallel(false);
config.seed = Some(11);

let result = McEngine::new(config)
    .price(McPricingInputs {
        rng: &PhiloxRng::new(11),
        process: &process,
        disc: &ExactGbm::new(),
        initial_state: &[100.0],
        payoff: &European::new(OptionType::Call, 100.0, 1.0, 12),
        currency: Currency::USD,
        discount_factor: (-0.03_f64).exp(),
    })
    .expect("valid price");

assert_eq!(result.estimate.num_paths, 10_000);
let capture = result.capture.expect("capture requested");
assert!(capture.error.is_none());
let paths = capture.paths.expect("retained trajectories");
assert_eq!(paths.paths.len(), 200);
assert_eq!(paths.num_paths_total, 20_000);
assert_eq!(paths.paths[0].times.len(), 13);
let outcomes = paths.outcomes_table().expect("path PV table");
```

### American-style exercise on a finite grid

`LsmcPricer` fits a Longstaff–Schwartz policy on training paths and evaluates
it on disjoint Philox streams. Both methods give a held-out estimate.
`price_american` uses the next streams after training. With
`price_american_unbiased`, specify the first independent pricing stream
under the same seed. The reported interval measures pricing uncertainty
conditional on that policy. It excludes training, grid and model error.

```rust
use finstack_quant_core::currency::Currency;
use finstack_quant_models::monte_carlo::pricer::lsmc::{LsmcPricer, LsmcSettings};
use finstack_quant_models::monte_carlo::simulate::TimeGridSpec;
use finstack_quant_models::types::{OptionMarketParams, OptionType};

let pricer = LsmcPricer::new(LsmcSettings {
    time_grid: TimeGridSpec::Uniform { expiry: 1.0, num_steps: 12 },
    exercise_at_start: true,
    training_paths: 2_048,
    num_paths: 2_048,
    seed: 42,
    antithetic: true,
    use_parallel: false,
    basis_degree: 2,
    rank_tolerance: 1e-10,
    max_iterations: 100,
    currency: Currency::USD,
}).expect("valid controls");
let market = OptionMarketParams {
    spot: 100.0, strike: 100.0, rate: 0.05, dividend_yield: 0.0,
    volatility: 0.3, time_to_expiry: 1.0, option_type: OptionType::Put,
};
let result = pricer.price_american(&market).expect("held-out value");
assert_eq!(result.training_groups, 2_048);
assert_eq!(result.pricing_start, Some(2_048));
assert_eq!(result.estimate.num_simulated_paths, 4_096);
```

The holder can exercise at every positive time, including expiry. Set
`exercise_at_start` explicitly. Rust callers can use `with_exercise_dates`
to choose exact grid indices including maturity. `fit_exercise_policy`
freezes the market, exercise dates, grid and seed for `ExercisePolicy::price`.
Replaying the same stream range reproduces the same sample.

The regression uses powers of `(spot - strike) / strike` from zero through
the requested degree (0–4). Each eligible path leg is one regression row.
An antithetic pair counts once toward the minimum coverage of
`max(2, degree + 1)` independent groups. Sparse dates continue automatically.
An intercept-only fit uses the training mean. Higher degrees require a
full-rank scaled design with singular-value ratio above `rank_tolerance`.
The holder exercises only on strict improvement. At inception the comparison
uses the average discounted training continuation. Immediate exercise and
zero volatility require no pricing draws and have no sample standard error.

### Finite-difference Greeks with common random numbers

`finite_diff_delta_from_inputs` and `finite_diff_gamma_from_inputs` replay
the same Philox draws at the represented spot nodes. Each independent group
contributes one complete difference, averaged over the two legs when paired.
The engine selects serial or parallel execution. The returned
`FiniteDiffEstimate` includes the mean, standard error, Student-t interval,
actual bump widths and valuation counts. The bump is a decimal fraction
strictly between zero and one.

```rust
use finstack_quant_core::currency::Currency;
use finstack_quant_models::monte_carlo::discretization::exact::ExactGbm;
use finstack_quant_models::monte_carlo::engine::{McEngine, McEngineConfig};
use finstack_quant_models::monte_carlo::greeks::finite_diff::{
    finite_diff_delta_from_inputs, FiniteDiffInputs,
};
use finstack_quant_models::monte_carlo::payoff::vanilla::European;
use finstack_quant_models::types::OptionType;
use finstack_quant_models::monte_carlo::process::gbm::GbmProcess;

let engine = McEngine::new(
    McEngineConfig::uniform(20_000, 1.0, 50)
        .expect("valid config")
        .parallel(false),
);
let gbm = finstack_quant_models::monte_carlo::process::gbm::GbmParams::new(0.05, 0.0, 0.2).map(GbmProcess::new).expect("valid GBM parameters");
let disc = ExactGbm::new();
let call = European::new(OptionType::Call, 100.0, 1.0, 50);

let inputs = FiniteDiffInputs {
    engine: &engine,
    seed: 42,
    process: &gbm,
    disc: &disc,
    payoff: &call,
    currency: Currency::USD,
    discount_factor: (-0.05_f64).exp(),
};
let delta = finite_diff_delta_from_inputs(
    &inputs,
    /* initial_spot   = */ 100.0,
    /* relative bump  = */ 0.01,
)
.expect("CRN delta should succeed");
assert!(delta.ci_95.0 <= delta.mean && delta.mean <= delta.ci_95.1);
assert!(delta.stderr > 0.0);
```

Standalone GBM European Greeks use one exact interval via
`greeks::gbm_european`. The generic Rust example supplies its own grid.

### Compact entry points

The European GBM and Heston pricers require a `simulate::TimeGridSpec`. Choose
a uniform grid or supply strictly increasing year fractions from zero to
expiry. One exact GBM step suffices for a terminal European payoff. The Heston
QE pricer takes its grid in `HestonMcSettings.time_grid`.

```rust
use finstack_quant_models::monte_carlo::pricer::european::EuropeanPricer;
use finstack_quant_models::monte_carlo::simulate::TimeGridSpec;
use finstack_quant_models::types::{OptionMarketParams, OptionType};

let pricer = EuropeanPricer::new(25_000)
    .expect("valid path count")
    .with_seed(19)
    .with_parallel(false);
let market = OptionMarketParams {
    spot: 100.0, strike: 100.0, rate: 0.03, dividend_yield: 0.01,
    volatility: 0.20, time_to_expiry: 1.0, option_type: OptionType::Call,
};
let grid = TimeGridSpec::Uniform { expiry: 1.0, num_steps: 1 };
let price = pricer.price_gbm(&market, &grid, None).expect("valid GBM inputs");
```

`PathDependentPricer::price_asian` and `price_with_lrm_greeks` take the same
`AsianMcSettings`. Each fixing row contributes its multiplier times spot at the
specified step. Tied rows count separately. Arithmetic and geometric averages
include the historical levels unchanged. Additional simulation knots have no
fixing unless explicitly listed.

Plain GBM prices admit zero volatility. Likelihood-ratio Greeks need positive
volatility and expiry, at least one future fixing and no step-zero fixing.
They stream Philox paths and retain one price per independent group for price
quantiles. Each antithetic pair contributes one observation to the price,
delta and vega statistics.

## Determinism and parallelism

The determinism guarantee is stronger than "reproducible across runs":

- Every path maps to its own substream via `rng.split(path_id)`, so per-path
  values do not depend on execution order or thread count.
- The default chunk size is a **pure function of `num_paths`**
  (`(num_paths / 64).clamp(100, 10_000)`), never of `rayon::current_num_threads()`.
  The chunk partition fixes the `OnlineStats::merge` reduction tree, and
  floating-point merges are order-sensitive.
- Consequently, with a splittable RNG, serial and
  parallel runs are **bit-identical** within one build target, independent of
  `RAYON_NUM_THREADS`. `src/monte_carlo/engine/tests.rs` pins this with
  `to_bits()` comparisons across 1-thread and 8-thread rayon pools on the
  target under test.
- Bit identity is not promised across targets or machines. Native and wasm32
  builds use different platform implementations of transcendental functions, so
  native-vs-wasm results agree only within justified, operation-specific
  tolerances ([ADR 0021](../../docs/decisions/standards/0021-reproducibility-guarantees.md),
  [INVARIANTS.md](../../INVARIANTS.md) section 2.1).
- Captured paths are sorted by `path_id` before being returned, so dataset
  ordering is stable across serial and parallel runs.

Constraints:

- Parallel pricing requires `RandomStream::supports_splitting() == true`.
  `PhiloxRng` supports splitting. Sobol profiles require serial execution.
- Runs use the entire configured path budget. Valuations with a requested
  confidence-interval half-width check that target on the final estimate.
- Passing an explicit `chunk_size(n)` overrides the adaptive default and changes
  the reduction tree — results stay deterministic but will not match a default-
  chunked run bit-for-bit.

## Runtime validation

The engine rejects these configurations instead of proceeding:

- `num_paths < 2`, or `num_paths > MAX_NUM_PATHS` (`10_000_000`).
- `chunk_size == Some(0)`.
- A time grid with zero steps.
- `process.dim() == 0`, or `initial_state.len() != process.dim()`.
- A process that reports `requires_injected_noise()` (rough-volatility models):
  the generic loop would fill those factor slots with i.i.d. normals. Drive them
  through `engine::simulate_path_fractional` or a dedicated pricer.
- A process with a `dedicated_scheme()` paired with a different scheme.
- A fixing index beyond the grid, a missing exact event knot, or a step
  crossing an internal piecewise coefficient boundary. Equal-time range
  observations retain their multiplicity.
- An invalid initial state, a non-finite simulated coordinate or a prepared
  rough Heston scheme whose Hurst parameter or stored knots differ.
- `discount_factor` non-finite or negative; any non-finite discounted path value.
- `use_parallel = true` with a non-splittable RNG.
- In-memory capture of over 100,000 physical paths, a sample count outside
  `1..=num_simulated_paths`, or retained data exceeding 512,000,000 bytes.
- Invalid `ProcessParams` including inconsistent factor names or correlations.

`PathRequest::sample(count, seed)` ranks physical path IDs by seeded
integer score, breaking ties by ID. It retains exactly `count` IDs in ascending
path order. A payoff snapshot can be absent before any fixing becomes available.
Zero is an observed amount. The final point reuses the undiscounted settlement.

## Conventions and units

- Rates, dividend yields, and volatilities are decimals; times and time-grid
  coordinates are year fractions.
- `Payoff::value` returns an **undiscounted** `Money`; the engine applies the
  caller-supplied scalar `discount_factor` per path. `McEngine::price` is
  scalar-DF only and does not apply a pathwise numeraire. Hull-White and LMM
  derivative pricing belongs in the valuations pathwise-numeraire pricers.
  Do not pass a curve discount factor on top of `lmm_numeraire`.
- Confidence intervals are reported on discounted path values.
- `PathDataset::distribution` describes the retained discounted PVs with
  minimum, interpolated quartiles, median and maximum. Full-run price
  uncertainty remains based on all independent estimator groups.
- With `antithetic = true`, `num_paths` counts independent estimators, while
  `num_simulated_paths` counts raw simulated paths (`2 * num_paths`). Both are
  reported on `Estimate` and `MoneyEstimate`.
- Payoffs read named values from `PathState` (`spot`, `variance`, `short_rate`,
  indexed spots) rather than raw state-vector positions. The built-in payoffs
  reject missing or non-finite required values.

- `#![forbid(unsafe_code)]`; `unwrap`/`expect`/`panic`/`unreachable` are denied
  outside tests.

See [`INVARIANTS.md`](../../INVARIANTS.md) for the workspace-wide Decimal/f64 and
determinism rules.

## Results and captured diagnostics

`MoneyEstimate` reports the discounted `mean`, the `sampling` design, pricing
observations in `num_paths` and physical trajectories in `num_simulated_paths`.
For Philox, each independent path or antithetic pair contributes one observation.
The sampling standard error and 95% confidence bounds are optional. Relative
standard error is available only for a nonzero mean and a representable ratio.
Valuation measures omit unavailable numbers. Known prices without simulation
have zero observations and no sampling uncertainty.

For exact single-factor GBM on 1–40 intervals, select
`PathDependentPricerConfig::sobol(SobolProfile { seed: 0, replicates: 8,
points_per_replicate: 256, construction: SobolConstruction::BrownianBridge })`.
Chronological construction also uses one coordinate per interval. Supply
2–16 equal blocks with a positive power of two points per block, at most
10,000,000 points in total. Sobol pricing is serial and unpaired. Neither
pooled control-variate moments nor likelihood-ratio Greeks accept this mode.

The Sobol price is the mean of the replicate means. In the example, eight
replicates use 2,048 trajectories. `Sampling::Sobol` records the grid, profile,
execution mode and sample standard deviation of the eight means in price
units. This spread is descriptive. Standard error, relative error, confidence
bounds and pooled path deviation are unavailable. A fixed root seed determines
all permutations, so even zero observed spread gives no accuracy guarantee.

`MonteCarloResult` carries `estimate`, optional `run` metadata and optional
`capture`. `RunMetadata` records the seed when known, the actual execution
mode, pairing, resolved chunk size and step count. Pair group *g* uses physical
IDs *2g* and *2g + 1*. Sobol records identify their replicate and point.

`PathDataset` stores each selected `CapturedPath` in physical ID order. Query
`path(id)` by original ID. Inspect factor descriptors, raw state coordinates,
available payoff snapshots, timed economic events, payments, final settlement
and discounted PV. Generic scalar-discount runs store the applied factor under
`parameters["settlement_discount_factor"]`. Export and restoration check each
path's PV against its settlement times this factor, even for outcomes-only
captures. Terminal option payments must agree with the settlement amount and
factor. Timed rebates and autocall payments keep their own payment clocks.
Project `points_table()`, `outcomes_table()`, `events_table()`
or `cashflows_table()` for plotting. Per-path control values retain the
discounted companion payoff used by an arithmetic Asian control variate.

For full exports, wrap the pricing call in `capture::with_path_chunks` and
request `PathRequest::all()`. The callback receives ordered bounded blocks
on the pricing thread in a single valuation. Both Python and WASM require
synchronous pricing and consumer callbacks. Returning a generator or an
awaitable from the consumer fails the export and leaves the price available.
Disable states, events, cashflows
and snapshots to retain only economic outcomes. Commit exported data only when
`capture.error` is absent and `streamed_paths` equals the physical population.
Diagnostic failures invalidate the export independently of the price.

## Runtime defaults registry

Default path counts, seeds, and parallel/antithetic flags are versioned JSON in
[`data/defaults/pricer_defaults.v1.json`](data/defaults/pricer_defaults.v1.json),
embedded at build time and read by `McEngineConfig::new`,
`PathDependentPricerConfig`, and the convenience pricers internally;
explicit pricer arguments control per-run overrides.

## Extending the crate

Extend through the traits; do not modify the engine loop.

**New process** — implement `StochasticProcess`: `dim()` is the raw state-vector
length, `num_factors()` the number of independent shocks, `drift()` and
`diffusion()` the SDE. Implement `populate_path_state()` to map raw entries onto
semantic keys (`spot`, `variance`, `short_rate`, indexed spots), and declare
`factor_correlation()`, `dedicated_scheme()`, or `requires_injected_noise()`
where they apply.

**New discretization** — implement `Discretization<P>`. Prefer an exact scheme
when an analytical transition exists; otherwise document stability and positivity
assumptions. Return model and curve evaluation errors from `step()` so path generation stops before recording an invalid observation. Override `work_size()` for scratch space, `prepare()` for
grid-dependent precomputation, `applies_correlation_internally()` when the scheme
handles correlation itself, and `scheme_id()` for dedicated-scheme pairing.

**New payoff** — implement `Payoff`: `on_event()` to consume each path state
(set `needs_uniform_at()` for nodes requiring a uniform draw), `value()` for
complete undiscounted settlement and `reset()` to clear per-path state. Declare
index-based schedules with `max_event_step()` and time-based schedules with
`event_times()`. Override `snapshot()` for optional intermediate diagnostics.

## Bindings

- **Python** — `finstack_quant.models.monte_carlo` exposes `EuropeanPricer`,
  `PathDependentPricer`, `LsmcPricer`, `MoneyEstimate`, `Estimate`, `LrmGreeks`,
  `PathSummary`, `simulate_paths`, `price_heston`,
  `finite_diff_delta`, and `finite_diff_gamma`. Built-in process and time-grid
  choices are plain-data simulation specifications.
- **WASM** — the `models.monteCarlo` namespace in
  [`exports/models/monteCarlo.js`](../../finstack-quant-wasm/exports/models/monteCarlo.js)
  exposes `simulatePaths`, `priceHeston`,
  `finiteDiffDelta`, `finiteDiffGamma`, and `relativeStderr`, with convenience
  pricing methods on `EuropeanPricer`, `PathDependentPricer`, and `LsmcPricer`.

Neither binding exposes the generic trait surface: `simulate_paths` selects among
the built-in processes and schemes by spec, and custom processes, schemes, and
payoffs are Rust-only.

## Verification

```bash
mise run rust-test-crate -- finstack-quant-models
mise run rust-test-crate -- finstack-quant-models --slow
mise run rust-lint-crate -- finstack-quant-models
mise run rust-doc
mise run rust-bench-crate -- finstack-quant-models mc_hot_paths
```

Benchmarks in [`benches/mc_hot_paths.rs`](benches/mc_hot_paths.rs) cover
`european_pricer`, `lsmc_pricer`, `lsq_regression`, `heston_qe_pricer`,
`rough_heston_step`, and `hw1f_pricer`.

## References

Canonical references live in [`docs/REFERENCES.md`](../../docs/REFERENCES.md).
Anchors used across this crate:

- [`#glasserman-2004-monte-carlo`](../../docs/REFERENCES.md#glasserman-2004-monte-carlo)
- [`#welford-1962`](../../docs/REFERENCES.md#welford-1962)
- [`#salmon-2011-philox`](../../docs/REFERENCES.md#salmon-2011-philox)
- [`#joe-kuo-2008-sobol`](../../docs/REFERENCES.md#joe-kuo-2008-sobol)
- [`#owen-1995-scrambling`](../../docs/REFERENCES.md#owen-1995-scrambling)
- [`#heston-1993`](../../docs/REFERENCES.md#heston-1993)
- [`#schwartz-smith-2000`](../../docs/REFERENCES.md#schwartz-smith-2000)
- [`#black-scholes-1973`](../../docs/REFERENCES.md#black-scholes-1973)
- [`#hull-options-futures`](../../docs/REFERENCES.md#hull-options-futures)

Process- and scheme-specific assumptions live in the module docs
(`cargo doc -p finstack-quant-models --open`). See
the [Monte Carlo source map](src/monte_carlo/README.md) for engine and pricer owners.
