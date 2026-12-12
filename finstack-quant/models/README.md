# finstack-quant-models

Reusable product-independent model engines for quantitative finance. The crate
owns closed-form and Fourier pricing formulas, volatility models, PDE and tree
solvers, dynamic term-structure models,
structural-credit and correlation models, and Monte Carlo simulation.
It also owns reusable liquidity estimators, liquidity-adjusted risk, and
market-impact engines.
Instrument definitions, market resolution, calibration orchestration, pricing
registries, metrics, and valuation results remain in `finstack-quant-valuations`.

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
(`cargo run -p finstack-quant --bin gen_models_schemas -- --write`).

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
2. Construct an RNG. The seed lives on the RNG, not on the engine.
3. Pick a `StochasticProcess` and a compatible `Discretization`.
4. Supply the initial state as a raw `&[f64]` of length `process.dim()`.
5. Pick or implement a `Payoff`.
6. Bundle them in `McPricingInputs` with the currency and scalar discount
   factor, then call `price()` for the aggregate estimate, or
   `price_with_capture()` for the estimate plus a captured path dataset.

The engine owns the path loop, Welford online statistics, deterministic chunked
reduction, optional serial early stopping, and optional path capture.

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

println!("{} +/- {}", result.mean, result.stderr);
```

`discount_factor` is a scalar, not a rate: the engine imposes no compounding or
day-count convention. Callers holding a flat continuously compounded rate and a
year fraction should build it with
`finstack_quant_core::cashflow::flat_discount_factor`.

### Pricing with captured paths

`price_with_capture()` returns the aggregate estimate plus a subset of paths for
plotting, debugging, or cashflow inspection. Beside the `McPricingInputs` it
takes `ProcessParams`, which names the raw state-vector positions so downstream
consumers can interpret them.

```rust
use finstack_quant_core::currency::Currency;
use finstack_quant_models::monte_carlo::discretization::exact::ExactGbm;
use finstack_quant_models::monte_carlo::engine::{
    McEngine, McEngineConfig, McPricingInputs, PathCaptureConfig,
};
use finstack_quant_models::monte_carlo::paths::ProcessParams;
use finstack_quant_models::monte_carlo::payoff::vanilla::European;
use finstack_quant_models::types::OptionType;
use finstack_quant_models::monte_carlo::process::gbm::GbmProcess;
use finstack_quant_models::monte_carlo::rng::philox::PhiloxRng;

let engine = McEngine::new(
    McEngineConfig::uniform(10_000, 1.0, 12)
        .expect("valid Monte Carlo configuration")
        .path_capture(PathCaptureConfig::sample(200, 17).with_payoffs())
        .parallel(false),
);

let rng = PhiloxRng::new(11);
let process = finstack_quant_models::monte_carlo::process::gbm::GbmParams::new(0.03, 0.01, 0.20).map(GbmProcess::new).expect("valid GBM parameters");
let disc = ExactGbm::new();
let payoff = European::new(OptionType::Call, 100.0, 1.0, 12);
let process_params = ProcessParams::new("GBM").with_factors(vec!["spot".to_string()]);

let result = engine
    .price_with_capture(
        McPricingInputs {
            rng: &rng,
            process: &process,
            disc: &disc,
            initial_state: &[100.0],
            payoff: &payoff,
            currency: Currency::USD,
            discount_factor: (-0.03_f64).exp(),
        },
        process_params,
    )
    .expect("pricing with capture should succeed");

println!("estimate={}", result.estimate.mean);

if let Some(paths) = result.paths.as_ref() {
    println!("captured={} of {}", paths.paths.len(), paths.num_paths_total);
    println!("sampling={:?}", paths.sampling_method);
    println!("state_keys={:?}", paths.state_var_keys());
}
```

`MonteCarloResult::paths` and `MonteCarloResult::run` are public fields, not
accessor methods.

### Unbiased American pricing (two-pass LSMC)

Single-pass Longstaff-Schwartz fits the regression and prices on the same path
set, biasing the price upward. `LsmcEngine::price_unbiased` trains the policy on
one path set and replays it on a second, independent set. It rejects a
`pricing_seed` equal to the configured training seed.

```rust
use finstack_quant_core::currency::Currency;
use finstack_quant_models::monte_carlo::pricer::basis::PolynomialBasis;
use finstack_quant_models::monte_carlo::pricer::lsmc::{
    AmericanExercise, LsmcConfig, LsmcEngine, LsmcInputs,
};
use finstack_quant_models::monte_carlo::process::gbm::GbmProcess;
use finstack_quant_models::types::OptionType;

let cfg = LsmcConfig::new(50_000, vec![25, 50, 75, 100], 100)
    .expect("valid LSMC config")
    .with_seed(42);
let pricer = LsmcEngine::new(cfg);
let process = finstack_quant_models::monte_carlo::process::gbm::GbmParams::new(0.05, 0.0, 0.3).map(GbmProcess::new).expect("valid GBM parameters");
let put = AmericanExercise::new(OptionType::Put, 100.0).expect("valid strike");
let basis = PolynomialBasis::new(2).expect("valid regression basis");

let inputs = LsmcInputs {
    process: &process,
    initial_spot: 100.0,
    time_to_maturity: 1.0,
    num_steps: 100,
    exercise: &put,
    basis: &basis,
    discount_rate: 0.05,
};
let unbiased = pricer
    .price_unbiased(&inputs, Currency::USD, /* pricing_seed = */ 4243)
    .expect("two-pass pricing should succeed");

assert!(unbiased.mean.amount() > 0.0);
```

For finer control, `LsmcEngine::fit_exercise_policy` returns an `ExercisePolicy`
that `LsmcEngine::price_with_policy` can replay across multiple scenarios.
`LsmcConfig::every_step(num_paths, num_steps)` builds the American exercise grid
`1..=num_steps`. Note that terminal exercise at `num_steps` is always applied
whether or not it is listed, and immediate exercise at `t = 0` floors the
reported price, so it cannot print below intrinsic.

### Finite-difference Greeks with common random numbers

`finite_diff_delta_from_inputs` / `finite_diff_gamma_from_inputs` simulate every stencil point on the
same per-path substream, average the per-path differences, and report their
**paired** standard error. They run serially with a fixed path count (adaptive
stopping and path capture are rejected), require a splittable RNG and fail
closed with `SobolRng`.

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
use finstack_quant_models::monte_carlo::rng::philox::PhiloxRng;

let engine = McEngine::new(
    McEngineConfig::uniform(20_000, 1.0, 50)
        .expect("valid config")
        .parallel(false),
);
let rng = PhiloxRng::new(42);
let gbm = finstack_quant_models::monte_carlo::process::gbm::GbmParams::new(0.05, 0.0, 0.2).map(GbmProcess::new).expect("valid GBM parameters");
let disc = ExactGbm::new();
let call = European::new(OptionType::Call, 100.0, 1.0, 50);

let inputs = FiniteDiffInputs {
    engine: &engine,
    rng: &rng,
    process: &gbm,
    disc: &disc,
    payoff: &call,
    currency: Currency::USD,
    discount_factor: (-0.05_f64).exp(),
};
let (delta, paired_stderr) = finite_diff_delta_from_inputs(
    &inputs,
    /* initial_spot   = */ 100.0,
    /* relative bump  = */ 0.01,
)
.expect("CRN delta should succeed");
```

For GBM European contracts specifically, host bindings must go through
`greeks::gbm_european` rather than assembling the engine themselves.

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
- Consequently, with a splittable RNG and auto-stopping disabled, serial and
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
  `PhiloxRng` satisfies this; `SobolRng` does not and must run serially.
- `target_ci_half_width` auto-stopping is serial-only. It is an optional-stopping
  rule, so the stopped estimator carries a small bias; a 5 000-sample warm-up
  keeps the half-width estimate stable before the rule can fire.
- Passing an explicit `chunk_size(n)` overrides the adaptive default and changes
  the reduction tree — results stay deterministic but will not match a default-
  chunked run bit-for-bit.

## Runtime validation

The engine rejects these configurations instead of proceeding:

- `num_paths == 0`, or `num_paths > MAX_NUM_PATHS` (`10_000_000`).
- `chunk_size == Some(0)`.
- A time grid with zero steps.
- `process.dim() == 0`, or `initial_state.len() != process.dim()`.
- A process that reports `requires_injected_noise()` (rough-volatility models):
  the generic loop would fill those factor slots with i.i.d. normals. Drive them
  through `engine::simulate_path_fractional` or a dedicated pricer.
- A process with a `dedicated_scheme()` paired with a different scheme.
- A payoff whose `max_event_step()` exceeds the grid — the fixing would silently
  never fire.
- `discount_factor` non-finite or negative; any non-finite discounted path value.
- `target_ci_half_width` non-finite, non-positive, or combined with
  `use_parallel = true`.
- `use_parallel = true` with a non-splittable RNG.
- Path capture combined with `antithetic = true`.
- Requested or retained paths above `MAX_CAPTURED_PATHS` (`100_000`), a sample
  `count` outside `1..=num_paths`, or captured points exceeding the storage
  budget of 64 million `f64` values. The budget includes each point’s state.
- An invalid `ProcessParams` (`price_with_capture` only).

`PathCaptureMode::Sample { count, seed }` uses deterministic hash-based Bernoulli
sampling, so the realized number of retained paths is close to `count`, not
exactly `count`.

## Conventions and units

- Rates, dividend yields, and volatilities are decimals; times and time-grid
  coordinates are year fractions.
- `Payoff::value` returns an **undiscounted** `Money`; the engine applies the
  caller-supplied scalar `discount_factor` per path. `McEngine::price` is
  scalar-DF only and does not apply a pathwise numeraire. Hull-White and LMM
  derivative pricing belongs in the valuations pathwise-numeraire pricers.
  Do not pass a curve discount factor on top of `lmm_numeraire`.
- Confidence intervals are reported on discounted path values.
- Captured-path statistics (`median`, `percentile_25`, `percentile_75`, `min`,
  `max`) describe the **retained subset**, not the full Monte Carlo population.
- With `antithetic = true`, `num_paths` counts independent estimators, while
  `num_simulated_paths` counts raw simulated paths (`2 * num_paths`). Both are
  reported on `Estimate` and `MoneyEstimate`.
- Payoffs read named values from `PathState` (`spot`, `variance`, `short_rate`,
  indexed spots) rather than raw state-vector positions. The built-in payoffs
  panic on a missing or non-finite named input rather than defaulting to `0.0`,
  because that default turns a wiring bug into a systematically wrong price
  (puts paying full strike, down-barriers knocking out at step 0).
- `#![forbid(unsafe_code)]`; `unwrap`/`expect`/`panic`/`unreachable` are denied
  outside tests.

See [`INVARIANTS.md`](../../INVARIANTS.md) for the workspace-wide Decimal/f64 and
determinism rules.

## Results and captured diagnostics

`MoneyEstimate` carries `mean: Money`, `stderr`, `ci_95: (Money, Money)`,
`num_paths`, `num_simulated_paths`, and optional `std_dev`, `median`,
`percentile_25`, `percentile_75`, `min`, `max`.

`MonteCarloResult` adds `paths: Option<PathDataset>` and
`run: Option<RunMetadata>`. `RunMetadata` stamps `seed`, `use_parallel`,
`antithetic`, the resolved `chunk_size`, and `num_steps` so a run is auditable
and replayable. The engine cannot observe the seed (it receives a constructed
stream), so `run.seed` is filled by pricers that derive the stream from a seed.

`PathDataset` holds the retained `SimulatedPath` values, `num_paths_total`, the
`PathSamplingMethod`, and the `ProcessParams`. Each `SimulatedPath` carries
`PathPoint` entries per captured step (time, raw state vector, optional payoff
snapshot, typed cashflows), a `final_value`, and an optional `irr`.

Supplying `ProcessParams::with_factors(...)` lets consumers call
`PathDataset::state_var_keys()` to recover stable names for each state-vector
position.

## Runtime defaults registry

Default path counts, seeds, and parallel/antithetic flags are versioned JSON in
[`data/defaults/pricer_defaults.v1.json`](data/defaults/pricer_defaults.v1.json),
embedded at build time and read by `McEngineConfig::new`, `LsmcConfig::new`,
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
(set `needs_uniform_random()` to read the per-step uniform), `value()` for the final undiscounted
amount, `reset()` to clear per-path state, and report the last fixing via
`max_event_step()` so grid mismatches are caught up front.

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
cargo nextest run -p finstack-quant-models --lib
cargo nextest run -p finstack-quant-models --lib --run-ignored only
cargo clippy -p finstack-quant-models --lib --bins --tests --examples -- -D warnings
RUSTDOCFLAGS='-D warnings' cargo doc -p finstack-quant-models --no-deps
cargo bench -p finstack-quant-models --bench mc_hot_paths
```

Workspace gates: `mise run rust-test`, `mise run rust-test --slow` (the
`#[ignore]`d rough-volatility convergence cases), `mise run rust-lint`,
`mise run rust-doc`, `mise run rust-bench`. Do not run `cargo test` directly —
it pulls in doc tests the workspace gates run separately.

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
[`src/README.md`](src/README.md) for the source-directory map.
