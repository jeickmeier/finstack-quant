//! WASM bindings for the Monte Carlo engine in `finstack-quant-models`.
//!
//! Mirrors `finstack-quant-py/src/bindings/models/monte_carlo/`: Heston and
//! GBM convenience pricers, path simulation for the built-in processes (Markov
//! and path-dependent) and finite-difference Greeks. Prices cross the boundary as `MonteCarloResult` with optional capture. Estimates use the canonical
//! Rust `MoneyEstimate`, `Estimate` and `FiniteDiffEstimate` serde objects, and simulated paths as the
//! `PathSummary` object. Closed-form Black-Scholes references live in
//! `models.bsPrice`; `simulatePaths` selects a process and discretization by
//! spec, while the process, discretization and RNG types remain Rust-only.

use super::capture::result_value;
use crate::utils::input::{
    from_js_json, js_opt_bool, js_opt_currency, js_opt_u64, js_opt_uint, js_u64, js_uint,
    opt_from_js_json,
};

use crate::utils::{to_js_err, to_js_value};
use finstack_quant_models::monte_carlo::convenience;
use finstack_quant_models::monte_carlo::greeks::gbm_european::{self, GbmEuropeanFdSpec};
use finstack_quant_models::monte_carlo::pricer::european::EuropeanPricer;
use finstack_quant_models::monte_carlo::pricer::lsmc::LsmcPricer;
use finstack_quant_models::monte_carlo::pricer::path_dependent::PathDependentPricer;
use finstack_quant_models::monte_carlo::results::{MoneyEstimate, MonteCarloResult};
use finstack_quant_models::monte_carlo::simulate::PathSimulationSpec;
use finstack_quant_models::types::{OptionContractParams, OptionMarketParams};
use finstack_quant_models::volatility::heston::HestonParams;
use wasm_bindgen::prelude::*;

/// Restore a serialized pricing result and reattach diagnostics for plotting.
/// @param input - MonteCarloResult object or JSON string with estimate, execution metadata and optional capture.
/// @returns The checked result with live table methods on captured path data.
/// @throws FinstackError if the estimate and run disagree or the captured data are invalid.
#[wasm_bindgen(js_name = monteCarloResult, unchecked_return_type = "MonteCarloResult")]
pub fn monte_carlo_result(
    #[wasm_bindgen(unchecked_param_type = "generated.models.MonteCarloResult | string")]
    input: JsValue,
) -> Result<JsValue, JsValue> {
    let result: MonteCarloResult = from_js_json(&input, "input")?;
    result_value(&result)
}

/// Price a European Heston option by quadratic-exponential Monte Carlo.
/// @param contract - Spot and strike in quote currency, positive expiry in years, annual continuous rates, and call or put payoff.
/// @param heston - Checked opening variance, mean reversion, long-run variance, vol-of-vol and spot/variance correlation.
/// @param settings - Required `time_grid` in years ending at expiry (uniform or explicit times from zero). Optional `num_paths` from 2 to 10,000,000 independent groups, decimal string Philox seed and ISO currency use registry defaults. Set `capture` to an optional path request to retain simulated spot and variance.
/// @returns Full-run estimate, run metadata and optional pricing paths.
/// @throws TypeError for non-JSON inputs and FinstackError for invalid dynamics, settings, or simulated discounted payoffs.
/// @example
/// ```typescript
/// import init, { models } from "finstack-quant-wasm";
/// await init();
/// const contract = models.optionContractParams({ spot: 100, strike: 100, rate: 0.03, dividend_yield: 0, time_to_expiry: 1, option_type: "call" });
/// const model = models.hestonParams({ v0: 0.04, kappa: 2, theta: 0.04, vol_of_vol: 0.3, rho: -0.7 });
/// const { estimate } = models.monteCarlo.priceHeston(contract, model, { time_grid: { type: "uniform", expiry: 1, num_steps: 52 }, num_paths: 2000, seed: "42" });
/// console.log(estimate.mean.amount, estimate.stderr);
/// ```
#[wasm_bindgen(js_name = priceHeston, unchecked_return_type = "MonteCarloResult")]
pub fn price_heston(
    #[wasm_bindgen(unchecked_param_type = "generated.models.OptionContractParams | string")]
    contract: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.models.HestonParams | string")]
    heston: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.models.HestonMcSettings | string")]
    settings: JsValue,
) -> Result<JsValue, JsValue> {
    let contract: OptionContractParams = from_js_json(&contract, "contract")?;
    let heston: HestonParams = from_js_json(&heston, "heston")?;
    let settings = from_js_json(&settings, "settings")?;
    let estimate = finstack_quant_models::monte_carlo::pricer::heston::price_heston(
        &contract, &heston, &settings,
    )
    .map_err(to_js_err)?;
    result_value(&estimate)
}

/// Simulate paths of any built-in process on a shared time grid.
///
/// Twin of the Rust and Python `simulate_paths`: the spec selects the process,
/// the discretization scheme, the time grid and the random streams, and Rust
/// validates every field. For rough Bergomi, `xi.values` contains annual variance
/// rates (0.04 for 20% volatility). Cheyette `sigma_base.amplitudes` contains
/// ordered `[time, rate_volatility]` pairs (0.005 for a 50 basis point amplitude).
/// @param spec - `PathSimulationSpec` object or JSON: `process` (tagged by `type`, with annualized decimal rates and volatilities), optional `scheme` (`"default"` uses the process's canonical scheme), `initial_state` in the process's state layout (Heston and rough Heston take `[spot]`, using `v0` for variance), `time_grid` in years, `num_paths` in [1, 100000], `seed`, optional `antithetic` (default `false`), and optional `fbm`, the fractional-noise generator of the `rough_bergomi` and `cheyette_rough` processes (`{ type: "volterra" }` when omitted).
/// @returns The `PathSummary` object: `num_paths`, `num_simulated_paths`, `dim`, `times`, `factor_names`, and `values` in row-major `[path][time][factor]` order, so factor `f` on path `p` at `times[s]` is `values[(p * times.length + s) * dim + f]`.
///
/// @example
/// ```typescript
/// import init, { models } from "finstack-quant-wasm";
/// await init();
/// const paths = models.monteCarlo.simulatePaths({
///   process: { type: "gbm", r: 0.05, q: 0.0, sigma: 0.2 },
///   initial_state: [100],
///   time_grid: { type: "uniform", expiry: 1.0, num_steps: 2 },
///   num_paths: 3,
///   seed: "7",
/// });
/// console.log(paths.times); // [0, 0.5, 1]
/// console.log(paths.factor_names); // ["spot"]
/// console.log(paths.values.length); // 9 = 3 paths x 3 times x 1 factor
/// ```
///
/// # Errors
///
/// Throws a `TypeError` if `spec` is neither an object nor JSON text, and a
/// `validation` error if it does not match `PathSimulationSpec`, a process
/// parameter is out of range, the scheme is not available for the process,
/// `fbm` is set for a process that does not consume fractional noise,
/// `initial_state` has the wrong length or lies outside the process's domain,
/// the time grid is invalid, `num_paths` is outside [1, 100000], the output
/// would exceed 64 million stored values, or a simulated state is non-finite.
#[wasm_bindgen(js_name = simulatePaths, unchecked_return_type = "generated.models.PathSummary")]
pub fn simulate_paths(
    #[wasm_bindgen(unchecked_param_type = "generated.models.PathSimulationSpec | string")]
    spec: JsValue,
) -> Result<JsValue, JsValue> {
    let spec: PathSimulationSpec = from_js_json(&spec, "spec")?;
    let summary =
        finstack_quant_models::monte_carlo::simulate::simulate_paths(&spec).map_err(to_js_err)?;
    to_js_value(&summary)
}

/// Strong (pathwise) error at the horizon of one simulation against a reference.
///
/// Twin of the Rust and Python `PathSummary.strong_error`: the root mean square
/// over stored paths of the difference between the two runs' final values of
/// one factor. Both runs must share their random numbers (same seed, path
/// count and time grid), usually with the reference on the exact scheme.
/// @param paths - `PathSummary` object or JSON returned by `simulatePaths`.
/// @param reference - `PathSummary` of the same paths on the same time grid with the same factors.
/// @param factor - Zero-based factor index within the state vector.
/// @returns Root-mean-square terminal difference, in the factor's units.
///
/// # Errors
///
/// Throws a `validation` error if either summary is malformed, the two differ
/// in stored-path count, time grid or factor names, or `factor` is outside the
/// state dimension; a `TypeError` if `factor` is not a non-negative integer.
#[wasm_bindgen(js_name = strongError)]
pub fn strong_error(
    #[wasm_bindgen(unchecked_param_type = "generated.models.PathSummary | string")] paths: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.models.PathSummary | string")]
    reference: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] factor: JsValue,
) -> Result<f64, JsValue> {
    let paths: finstack_quant_models::monte_carlo::simulate::PathSummary =
        from_js_json(&paths, "paths")?;
    let reference: finstack_quant_models::monte_carlo::simulate::PathSummary =
        from_js_json(&reference, "reference")?;
    paths
        .strong_error(&reference, js_uint(&factor, "factor")?)
        .map_err(to_js_err)
}

/// Strong error of several schemes at several step counts against the exact step.
///
/// Twin of the Rust and Python `strong_error_table`. For each step count the spec
/// runs once on its default scheme and once per listed scheme on the same draws.
/// @param spec - `PathSimulationSpec` object or JSON with a `uniform` time grid; its `scheme` is ignored.
/// @param schemes - Scheme labels to measure, one output column each.
/// @param steps - Positive step counts over the horizon, one row each.
/// @param factor - Zero-based factor index within the state vector.
/// @returns `TableEnvelope` with `num_steps` and one column per scheme of root-mean-square horizon gaps.
/// @throws A `validation` error for a non-uniform grid, an unsupported scheme, a zero step count, an out-of-range factor or a failed simulation.
#[wasm_bindgen(js_name = strongErrorTable, unchecked_return_type = "TableEnvelope")]
pub fn strong_error_table(
    #[wasm_bindgen(unchecked_param_type = "generated.models.PathSimulationSpec | string")]
    spec: JsValue,
    #[wasm_bindgen(unchecked_param_type = "readonly generated.models.SchemeSpec[]")]
    schemes: JsValue,
    #[wasm_bindgen(unchecked_param_type = "readonly number[]")] steps: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] factor: JsValue,
) -> Result<JsValue, JsValue> {
    use finstack_quant_models::monte_carlo::simulate::{PathSimulationSpec, SchemeSpec};
    let spec: PathSimulationSpec = from_js_json(&spec, "spec")?;
    let schemes: Vec<SchemeSpec> = from_js_json(&schemes, "schemes")?;
    let steps: Vec<usize> = from_js_json(&steps, "steps")?;
    let table = finstack_quant_models::monte_carlo::simulate::strong_error_table(
        &spec,
        &schemes,
        &steps,
        js_uint(&factor, "factor")?,
    )
    .map_err(to_js_err)?;
    crate::utils::to_js_table_numeric(&table)
}

/// Cross-sectional statistics of every factor at every simulation time.
///
/// Twin of the Rust and Python `PathSummary.statistics`. One row per factor and
/// time; `min_to_date` and `share_below_zero_to_date` read the paths up to and
/// including each time, so a factor's last row covers the whole simulation.
/// @param paths - `PathSummary` object or JSON returned by `simulatePaths`.
/// @param quantiles - Probabilities in `[0, 1]` of the cross-sectional quantiles to add, each as a column `q` plus its percentage (`0.25` gives `q25`); may be empty.
/// @returns `TableEnvelope` with columns `factor`, `time`, `count` (paths observed), `mean`, `std_dev` (sample; null with one stored path), `min`, `max`, `share_below_zero`, `min_to_date`, `share_below_zero_to_date` and one column per quantile.
/// @throws Error - Throws a `validation` error if the summary is malformed, a quantile is outside `[0, 1]` or repeated, or a value is not finite.
#[wasm_bindgen(js_name = pathStatistics, unchecked_return_type = "TableEnvelope")]
pub fn path_statistics(
    #[wasm_bindgen(unchecked_param_type = "generated.models.PathSummary | string")] paths: JsValue,
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] quantiles: JsValue,
) -> Result<JsValue, JsValue> {
    let paths: finstack_quant_models::monte_carlo::simulate::PathSummary =
        from_js_json(&paths, "paths")?;
    let quantiles = crate::utils::input::js_f64_seq(&quantiles, "quantiles")?;
    to_js_value(&paths.statistics(&quantiles).map_err(to_js_err)?)
}

/// Summarize repeated runs of one Monte Carlo price, grouped by path count.
///
/// Twin of Python `estimate_panel`. Compares the reported standard error with the spread of separate runs' estimates and, against a reference, their RMS error.
/// @param estimates - `MoneyEstimate` objects (a pricing result's `estimate`) from separate runs of the same price, in one currency.
/// @param reference - Exact price in the estimates' currency units; omit to leave the error columns null.
/// @returns `TableEnvelope` with one row per path count and columns `num_paths`, `runs`, `mean_estimate`, `mean_stderr`, `estimate_std_dev`, `mean_error` and `rms_error`.
/// @throws Error - Throws a `validation` error for no estimates, mixed currencies or a non-finite reference.
#[wasm_bindgen(js_name = estimatePanel, unchecked_return_type = "TableEnvelope")]
pub fn estimate_panel(
    #[wasm_bindgen(unchecked_param_type = "readonly generated.models.MoneyEstimate[]")]
    estimates: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "number")] reference: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    let reference = crate::utils::input::js_opt_f64(reference.as_ref(), "reference")?;
    let estimates: Vec<finstack_quant_models::monte_carlo::results::MoneyEstimate> =
        from_js_json(&estimates, "estimates")?;
    to_js_value(
        &finstack_quant_models::monte_carlo::results::estimate_panel(&estimates, reference)
            .map_err(to_js_err)?,
    )
}

/// Relative standard error of a Monte Carlo money estimate, `stderr / |mean|`.
///
/// Twin of the Rust and Python `MoneyEstimate.relative_stderr`.
/// @param estimate - `MoneyEstimate` object or JSON, available from the pricing result’s `estimate` field.
/// @returns Standard error divided by absolute mean, or null for zero mean, unavailable inference or an unrepresentable ratio.
///
/// # Errors
///
/// Throws a `validation` error if `estimate` is malformed.
#[wasm_bindgen(js_name = relativeStderr, unchecked_return_type = "number | null")]
pub fn relative_stderr(
    #[wasm_bindgen(unchecked_param_type = "MoneyEstimate | string")] estimate: JsValue,
) -> Result<JsValue, JsValue> {
    let estimate: MoneyEstimate = from_js_json(&estimate, "estimate")?;
    to_js_value(&estimate.relative_stderr())
}

/// Estimate the endpoint secant of a unit European payoff on one exact GBM step.
///
/// Every represented spot reuses the same draws. The 95% Student-t interval
/// covers conditional sampling uncertainty. It excludes model and bump errors.
/// Constant groups give a point interval even when a rare crossing was missed.
/// @param spec - Required `GbmEuropeanFdSpec` object or JSON text. Provide positive `spot` and `strike` in payoff units, positive `time_to_expiry` in years, signed continuous annual decimal `rate` and `dividend_yield`, nonnegative annual decimal `volatility`, `option_type` ("call" or "put") and ISO `currency`. Use a decimal relative `bump_fraction` strictly between zero and one, `num_paths` from 2 through 10,000,000 independent groups, a decimal string `seed`, Boolean `antithetic` and `use_parallel: false`.
/// @returns A `FiniteDiffEstimate` with `mean` in PV currency per unit of spot, paired `stderr`, the `ci_95` pair of lower and upper bounds, `independent_stderr` (the stencil's standard error on independent draws per spot), actual spot nodes and widths, grid and seed. `num_simulated_paths` counts physical paths per scenario and `num_valuations` counts all scenario trajectories.
/// @throws A `validation` error for malformed inputs, collapsed nodes, unsupported parallel execution or invalid paths. A `computation` error for unresolved sampling statistics.
///
/// @example
/// ```typescript
/// import init, { models } from "finstack-quant-wasm";
/// await init();
/// const estimate = models.monteCarlo.finiteDiffDelta({
///   spot: 100, strike: 100, rate: 0.05, dividend_yield: 0, volatility: 0.2,
///   time_to_expiry: 1, option_type: "call", currency: "USD", bump_fraction: 0.01,
///   num_paths: 2000, seed: "42", antithetic: true, use_parallel: false,
/// });
/// console.log(estimate.mean, estimate.ci_95[0], estimate.ci_95[1]);
/// ```
#[wasm_bindgen(js_name = finiteDiffDelta, unchecked_return_type = "generated.models.FiniteDiffEstimate")]
pub fn finite_diff_delta(
    #[wasm_bindgen(unchecked_param_type = "generated.models.GbmEuropeanFdSpec | string")]
    spec: JsValue,
) -> Result<JsValue, JsValue> {
    let spec: GbmEuropeanFdSpec = from_js_json(&spec, "spec")?;
    to_js_value(&gbm_european::finite_diff_delta(spec).map_err(to_js_err)?)
}

/// Estimate the three-point quadratic curvature of a unit European payoff on one exact GBM step.
///
/// Every represented spot reuses the same draws. The 95% Student-t interval
/// covers conditional sampling uncertainty. It excludes model and bump errors.
/// Constant groups give a point interval even when a rare crossing was missed.
/// @param spec - Required `GbmEuropeanFdSpec` object or JSON text. Provide positive `spot` and `strike` in payoff units, positive `time_to_expiry` in years, signed continuous annual decimal `rate` and `dividend_yield`, nonnegative annual decimal `volatility`, `option_type` ("call" or "put") and ISO `currency`. Use a decimal relative `bump_fraction` strictly between zero and one, `num_paths` from 2 through 10,000,000 independent groups, a decimal string `seed`, Boolean `antithetic` and `use_parallel: false`.
/// @returns A `FiniteDiffEstimate` with `mean` in PV currency per squared unit of spot, paired `stderr`, the `ci_95` pair of lower and upper bounds, `independent_stderr` (the stencil's standard error on independent draws per spot), actual spot nodes and widths, grid and seed. `num_simulated_paths` counts physical paths per scenario and `num_valuations` counts all scenario trajectories.
/// @throws A `validation` error for malformed inputs, collapsed nodes, unsupported parallel execution or invalid paths. A `computation` error for unresolved sampling statistics.
///
/// @example
/// ```typescript
/// import init, { models } from "finstack-quant-wasm";
/// await init();
/// const estimate = models.monteCarlo.finiteDiffGamma({
///   spot: 100, strike: 100, rate: 0.05, dividend_yield: 0, volatility: 0.2,
///   time_to_expiry: 1, option_type: "call", currency: "USD", bump_fraction: 0.01,
///   num_paths: 2000, seed: "42", antithetic: true, use_parallel: false,
/// });
/// console.log(estimate.mean, estimate.ci_95[0], estimate.ci_95[1]);
/// ```
#[wasm_bindgen(js_name = finiteDiffGamma, unchecked_return_type = "generated.models.FiniteDiffEstimate")]
pub fn finite_diff_gamma(
    #[wasm_bindgen(unchecked_param_type = "generated.models.GbmEuropeanFdSpec | string")]
    spec: JsValue,
) -> Result<JsValue, JsValue> {
    let spec: GbmEuropeanFdSpec = from_js_json(&spec, "spec")?;
    to_js_value(&gbm_european::finite_diff_gamma(spec).map_err(to_js_err)?)
}

/// Monte Carlo pricer for European options under geometric Brownian motion.
///
/// @example
/// ```typescript
/// import init, { models } from "finstack-quant-wasm";
/// await init();
/// const pricer = new models.monteCarlo.EuropeanPricer(10000, 42);
/// const call = pricer.priceGbm({
///   spot: 100, strike: 100, rate: 0.05, dividend_yield: 0.0,
///   volatility: 0.2, time_to_expiry: 1.0, option_type: "call",
/// }, { type: "times", times: [0, 1] });
/// console.log(call.estimate.mean.amount, call.estimate.stderr);
/// pricer.free();
/// ```
#[wasm_bindgen(js_name = EuropeanPricer)]
pub struct JsEuropeanPricer {
    inner: EuropeanPricer,
}

wasm_getters!(JsEuropeanPricer, EuropeanPricer |s| {
    /// Number of Monte Carlo paths.
    num_paths as numPaths -> usize = s.inner.num_paths();
    /// Seed of the path-indexed random streams, as a decimal string.
    seed -> String = s.inner.seed().to_string();
    /// Whether paths run on the thread pool on native targets.
    use_parallel as useParallel -> bool = s.inner.use_parallel();
});

#[wasm_bindgen(js_class = EuropeanPricer)]
impl JsEuropeanPricer {
    /// Pricer whose omitted settings come from the Rust Monte Carlo registry.
    /// @param numPaths - Optional independent estimator count from 2 to 10,000,000. Omission uses the registry default.
    /// @param seed - Optional seed of the path-indexed random streams, as a safe integer or a decimal string. Omitted uses the registry default.
    /// @param useParallel - Optional; run paths on the thread pool. WebAssembly always runs sequentially with identical results. Omitted uses the registry default.
    ///
    /// # Errors
    ///
    /// Throws a `validation` error if `numPaths` is below two. The upper bound is checked before simulation.
    #[wasm_bindgen(constructor)]
    pub fn new(
        #[wasm_bindgen(js_name = "numPaths", unchecked_optional_param_type = "number")]
        num_paths: Option<JsValue>,
        #[wasm_bindgen(unchecked_optional_param_type = "number | string")] seed: Option<JsValue>,
        #[wasm_bindgen(js_name = "useParallel", unchecked_optional_param_type = "boolean")]
        use_parallel: Option<JsValue>,
    ) -> Result<JsEuropeanPricer, JsValue> {
        convenience::european_pricer(
            js_opt_uint(num_paths.as_ref(), "numPaths")?,
            js_opt_u64(seed.as_ref(), "seed")?,
            js_opt_bool(use_parallel.as_ref(), "useParallel")?,
        )
        .map(|inner| Self { inner })
        .map_err(to_js_err)
    }

    /// Price a European option by exact GBM transitions on an explicit grid.
    /// @param market - `OptionMarketParams` object or JSON text with positive spot and strike in quote currency, annual continuous rate and dividend yield as decimals, nonnegative annualized decimal volatility, positive expiry in years and call or put direction.
    /// @param timeGrid - Object or JSON text specifying a uniform grid with positive `num_steps` or strictly increasing `times` in years, starting at zero and ending at market expiry.
    /// @param currency - Optional ISO-4217 currency for the price. Omission uses the registry default.
    /// @param capture - Optional path request. Use mode "all" for complete trajectories or "sample" with count and decimal seed for an exact subset. Omit to retain no paths.
    /// @returns Full-run estimate with sampling standard error, 95% confidence bounds, path counts, run metadata and optional capture.
    /// @throws TypeError for non-JSON inputs and FinstackError for invalid market, grid, payoff or currency, or exceeded simulation budgets.
    #[wasm_bindgen(js_name = priceGbm, unchecked_return_type = "MonteCarloResult")]
    pub fn price_gbm(
        &self,
        #[wasm_bindgen(unchecked_param_type = "generated.models.OptionMarketParams | string")]
        market: JsValue,
        #[wasm_bindgen(
            js_name = "timeGrid",
            unchecked_param_type = "generated.models.TimeGridSpec | string"
        )]
        time_grid: JsValue,
        #[wasm_bindgen(unchecked_optional_param_type = "string")] currency: Option<JsValue>,
        #[wasm_bindgen(
            unchecked_optional_param_type = "generated.models.PathRequest | string | null"
        )]
        capture: Option<JsValue>,
    ) -> Result<JsValue, JsValue> {
        let configured = opt_from_js_json(capture.as_ref(), "capture")?
            .map(|request| self.inner.clone().with_capture(request));
        let pricer = configured.as_ref().unwrap_or(&self.inner);
        let market: OptionMarketParams = from_js_json(&market, "market")?;
        let time_grid = from_js_json(&time_grid, "timeGrid")?;
        let currency = js_opt_currency(currency.as_ref(), "currency")?;
        let estimate = pricer
            .price_gbm(&market, &time_grid, currency)
            .map_err(to_js_err)?;
        result_value(&estimate)
    }
}

/// Monte Carlo pricer for arithmetic and geometric Asian options under GBM.
///
/// @example
/// ```typescript
/// import init, { models } from "finstack-quant-wasm";
/// await init();
/// const pricer = new models.monteCarlo.PathDependentPricer(10000, 42);
/// const call = pricer.priceAsian(
///   { spot: 100, strike: 100, rate: 0.05, dividend_yield: 0.0, volatility: 0.2, time_to_expiry: 1.0, option_type: "call" },
///   { time_grid: { type: "times", times: [0, 0.25, 1] }, averaging: "arithmetic",
///     fixings: [{ step: 1, multiplier: 1 }, { step: 2, multiplier: 1 }], history: [] },
/// );
/// console.log(call.estimate.mean.amount, pricer.antithetic);
/// pricer.free();
/// ```
#[wasm_bindgen(js_name = PathDependentPricer)]
pub struct JsPathDependentPricer {
    inner: PathDependentPricer,
}

wasm_getters!(JsPathDependentPricer, PathDependentPricer |s| {
    /// Configured Philox estimator count or total Sobol point count.
    num_paths as numPaths -> usize = s.inner.config().num_paths;
    /// Seed of the random streams, as a decimal string.
    seed -> String = s.inner.config().seed.to_string();
    /// Whether paths run on the thread pool on native targets.
    use_parallel as useParallel -> bool = s.inner.config().use_parallel;
    /// Whether antithetic variates are used.
    antithetic -> bool = s.inner.config().antithetic;
});

#[wasm_bindgen(js_class = PathDependentPricer)]
impl JsPathDependentPricer {
    /// Choose Philox pricing with registry defaults or an explicit Sobol profile.
    /// @param numPaths - Optional budget from 2 to 10,000,000. Omission uses the Philox default or the total Sobol point count. Each antithetic pair counts once.
    /// @param seed - Optional safe integer or decimal string. Omission uses the Philox default or the explicit Sobol root seed.
    /// @param useParallel - Optional request for threaded execution. WebAssembly runs serially. Omission uses the Philox default or false for Sobol, which rejects true.
    /// @param antithetic - Optional request for antithetic pairs. Omission uses the Philox default or false for Sobol, which rejects true.
    /// @param sobol - Optional serial Sobol profile or JSON for Asian GBM on 1–40 intervals. Set an explicit decimal seed, construction, 2–16 replicates and a positive power of two points per replicate. A repeated seed or path count must match the profile. At most 10,000,000 points in total.
    /// @throws TypeError for non-JSON input and FinstackError for an invalid profile, path budget or conflicting Philox arguments.
    #[wasm_bindgen(constructor)]
    pub fn new(
        #[wasm_bindgen(js_name = "numPaths", unchecked_optional_param_type = "number")]
        num_paths: Option<JsValue>,
        #[wasm_bindgen(unchecked_optional_param_type = "number | string")] seed: Option<JsValue>,
        #[wasm_bindgen(js_name = "useParallel", unchecked_optional_param_type = "boolean")]
        use_parallel: Option<JsValue>,
        #[wasm_bindgen(unchecked_optional_param_type = "boolean")] antithetic: Option<JsValue>,
        #[wasm_bindgen(unchecked_optional_param_type = "generated.models.SobolProfile | string")]
        sobol: Option<JsValue>,
    ) -> Result<JsPathDependentPricer, JsValue> {
        convenience::path_dependent_pricer(
            js_opt_uint(num_paths.as_ref(), "numPaths")?,
            js_opt_u64(seed.as_ref(), "seed")?,
            js_opt_bool(use_parallel.as_ref(), "useParallel")?,
            js_opt_bool(antithetic.as_ref(), "antithetic")?,
            opt_from_js_json(sobol.as_ref(), "sobol")?,
        )
        .map(|inner| Self { inner })
        .map_err(to_js_err)
    }

    /// Explicit Sobol integration profile for this run, or null for Philox.
    /// @returns Seed, replicate count, dyadic point count and path construction, or null.
    /// @throws FinstackError if serialization fails.
    #[wasm_bindgen(getter, unchecked_return_type = "generated.models.SobolProfile | null")]
    pub fn sobol(&self) -> Result<JsValue, JsValue> {
        to_js_value(&self.inner.config().sobol)
    }

    /// Price a scheduled arithmetic or geometric Asian option under GBM.
    /// @param market - `OptionMarketParams` object or JSON text with positive spot and strike in quote currency, annual continuous rate and dividend yield as decimals, nonnegative annualized decimal volatility, positive expiry in years and call or put direction.
    /// @param settings - Object or JSON text with `time_grid` in years from zero to expiry, `averaging` ("arithmetic" or "geometric"), ordered `fixings` (steps from zero through the final grid index) and `history` of finite observed levels in strike units (nonnegative for geometric averaging). Each fixing contributes spot at `step` times its positive `multiplier` once, including repeated steps. Use [] for no history.
    /// @param currency - Optional ISO-4217 currency for the price. Omission uses the registry default.
    /// @param capture - Optional path request. Use mode "all" for complete trajectories or "sample" with count and decimal seed for an exact subset. Omit to retain no paths.
    /// @returns Full-run estimate, run metadata and optional capture. Sobol returns the descriptive standard deviation of replicate means and null standard error and confidence interval.
    /// @throws TypeError for non-JSON inputs and FinstackError for invalid market, grid, payoff or currency, or exceeded simulation budgets.
    #[wasm_bindgen(js_name = priceAsian, unchecked_return_type = "MonteCarloResult")]
    pub fn price_asian(
        &self,
        #[wasm_bindgen(unchecked_param_type = "generated.models.OptionMarketParams | string")]
        market: JsValue,
        #[wasm_bindgen(unchecked_param_type = "generated.models.AsianMcSettings | string")]
        settings: JsValue,
        #[wasm_bindgen(unchecked_optional_param_type = "string")] currency: Option<JsValue>,
        #[wasm_bindgen(
            unchecked_optional_param_type = "generated.models.PathRequest | string | null"
        )]
        capture: Option<JsValue>,
    ) -> Result<JsValue, JsValue> {
        let configured = opt_from_js_json(capture.as_ref(), "capture")?
            .map(|request| self.inner.clone().with_capture(request));
        let pricer = configured.as_ref().unwrap_or(&self.inner);
        let market: OptionMarketParams = from_js_json(&market, "market")?;
        let settings = from_js_json(&settings, "settings")?;
        let currency = js_opt_currency(currency.as_ref(), "currency")?;
        let estimate = pricer
            .price_asian(&market, &settings, currency)
            .map_err(to_js_err)?;
        result_value(&estimate)
    }

    /// Stream an Asian option price, likelihood-ratio delta and vega over the same GBM paths.
    /// Antithetic pairs each contribute one independent sample. No path capture is needed.
    /// @param market - `OptionMarketParams` object or JSON text with positive spot and strike in quote currency, annual continuous rate and dividend yield as decimals, positive annualized decimal volatility, positive expiry in years and call or put direction.
    /// @param settings - Object or JSON text with `time_grid` in years from zero to expiry, `averaging` ("arithmetic" or "geometric"), ordered `fixings` (at least one positive-time fixing, excluding step zero) and `history` of finite observed levels in strike units (nonnegative for geometric averaging). Each fixing contributes spot at `step` times its positive `multiplier` once, including repeated steps. Use [] for no history.
    /// @param currency - Optional ISO-4217 currency for the price. Omission uses the registry default.
    /// @returns The discounted price and sampling error, distribution over independent estimator groups, delta per unit of spot and vega per volatility point (0.01), each with a 95% confidence interval.
    /// @throws TypeError for non-JSON inputs and FinstackError for Sobol sampling, Brownian bridges, invalid market, settings or currency, or exceeded simulation budgets.
    ///
    /// @example
    /// ```typescript
    /// import init, { models } from "finstack-quant-wasm";
    /// await init();
    /// const pricer = new models.monteCarlo.PathDependentPricer(20000, 7);
    /// const greeks = pricer.priceWithLrmGreeks(
    ///   { spot: 100, strike: 100, rate: 0.04, dividend_yield: 0.01, volatility: 0.25, time_to_expiry: 1.0, option_type: "call" },
    ///   { time_grid: { type: "uniform", expiry: 1, num_steps: 12 }, averaging: "arithmetic",
    ///     fixings: Array.from({ length: 12 }, (_, i) => ({ step: i + 1, multiplier: 1 })), history: [] },
    /// );
    /// console.log(greeks.price.mean.amount, greeks.delta.mean, greeks.vega.mean);
    /// pricer.free();
    /// ```
    #[wasm_bindgen(js_name = priceWithLrmGreeks, unchecked_return_type = "generated.models.LrmGreeks")]
    pub fn price_with_lrm_greeks(
        &self,
        #[wasm_bindgen(unchecked_param_type = "generated.models.OptionMarketParams | string")]
        market: JsValue,
        #[wasm_bindgen(unchecked_param_type = "generated.models.AsianMcSettings | string")]
        settings: JsValue,
        #[wasm_bindgen(unchecked_optional_param_type = "string")] currency: Option<JsValue>,
    ) -> Result<JsValue, JsValue> {
        let market: OptionMarketParams = from_js_json(&market, "market")?;
        let settings = from_js_json(&settings, "settings")?;
        let currency = js_opt_currency(currency.as_ref(), "currency")?;
        let greeks = self
            .inner
            .price_with_lrm_greeks(&market, &settings, currency)
            .map_err(to_js_err)?;
        to_js_value(&greeks)
    }
}

/// Longstaff-Schwartz Monte Carlo pricer for American options under GBM.
///
/// @example
/// ```typescript
/// import init, { models } from "finstack-quant-wasm";
/// await init();
/// const pricer = new models.monteCarlo.LsmcPricer({
///     time_grid: {type: 'uniform', expiry: 1.0, num_steps: 20},
///     exercise_at_start: true,
///     currency: 'USD',
/// });
/// const put = pricer.priceAmerican(
///   { spot: 100, strike: 100, rate: 0.05, dividend_yield: 0.0, volatility: 0.2, time_to_expiry: 1.0, option_type: "put" },
/// );
/// console.log(put.estimate.mean.amount, put.exercise_boundary.length);
/// pricer.free();
/// ```
#[wasm_bindgen(js_name = LsmcPricer)]
pub struct JsLsmcPricer {
    inner: LsmcPricer,
}

wasm_getters!(JsLsmcPricer, LsmcPricer |s| {
    /// Independent groups reserved for fitting the policy.
    training_paths as trainingPaths -> usize = s.inner.settings().training_paths;
    /// Independent groups reserved for valuing the frozen policy.
    num_paths as numPaths -> usize = s.inner.settings().num_paths;
    /// Root seed of the disjoint streams as a decimal string.
    seed -> String = s.inner.settings().seed.to_string();
    /// Whether path simulation runs in parallel. Always false on WASM.
    use_parallel as useParallel -> bool = s.inner.settings().use_parallel;
    /// Whether each independent group contains an antithetic pair.
    antithetic -> bool = s.inner.settings().antithetic;
    /// Maximum degree of the strike-centered polynomial, zero through four.
    basis_degree as basisDegree -> usize = s.inner.settings().basis_degree;
});

#[wasm_bindgen(js_class = LsmcPricer)]
impl JsLsmcPricer {
    /// Exercise is allowed at every positive grid time and optionally at inception.
    /// @param settings - LsmcSettings object or JSON text. Required: `time_grid` in model years, `exercise_at_start` and the ISO `currency`. Optional with Rust defaults: `training_paths` and `num_paths` (2 to 10 million groups per stage, default 20000), `seed` (decimal string, default "42"), `antithetic` (default true), `use_parallel` (default false on WASM, which rejects true), `basis_degree` (0 through 4, default 3), `rank_tolerance` (strict singular-value ratio threshold in (0, 1), default 1e-10) and `max_iterations` (positive SVD budget, default 100).
    /// @throws A validation error for malformed settings, invalid numerical controls, more than 100000 steps, more than 64 million spot values per stage or a workspace above 512 million bytes.
    #[wasm_bindgen(constructor)]
    pub fn new(
        #[wasm_bindgen(unchecked_param_type = "generated.models.LsmcSettings | string")]
        settings: JsValue,
    ) -> Result<JsLsmcPricer, JsValue> {
        LsmcPricer::new(from_js_json(&settings, "settings")?)
            .map(|inner| Self { inner })
            .map_err(to_js_err)
    }

    /// Value the policy on the streams immediately after the training groups.
    /// @param market - OptionMarketParams object or JSON text with positive spot and strike in quote currency, annual continuous rate and dividend yield as decimals, nonnegative decimal volatility, expiry in years matching the grid and call or put direction.
    /// @param capture - Optional path request. Use mode "all" for complete trajectories or "sample" with count and decimal seed for an exact subset. Omit to retain no paths.
    /// @returns Held-out LsmcResult with training diagnostics and sampling uncertainty conditional on the policy.
    /// @throws A validation error for inconsistent inputs, an inadmissible fit or an unrepresentable result.
    #[wasm_bindgen(js_name = priceAmerican, unchecked_return_type = "LsmcResult")]
    pub fn price_american(
        &self,
        #[wasm_bindgen(unchecked_param_type = "generated.models.OptionMarketParams | string")]
        market: JsValue,
        #[wasm_bindgen(
            unchecked_optional_param_type = "generated.models.PathRequest | string | null"
        )]
        capture: Option<JsValue>,
    ) -> Result<JsValue, JsValue> {
        let configured = opt_from_js_json(capture.as_ref(), "capture")?
            .map(|request| self.inner.clone().with_capture(request));
        let pricer = configured.as_ref().unwrap_or(&self.inner);
        let market = from_js_json(&market, "market")?;
        result_value(&pricer.price_american(&market).map_err(to_js_err)?)
    }

    /// Evaluate the fitted policy on an explicit independent stream range. The policy may be suboptimal.
    /// @param market - OptionMarketParams object or JSON text with positive spot and strike in quote currency, annual continuous rate and dividend yield as decimals, nonnegative decimal volatility, expiry in years matching the grid and call or put direction.
    /// @param pricingStart - First pricing group under the same root seed, as a nonnegative safe integer or decimal string. The range must fit u64 and exclude all training groups.
    /// @param capture - Optional path request. Use mode "all" for complete trajectories or "sample" with count and decimal seed for an exact subset. Omit to retain no paths.
    /// @returns Held-out LsmcResult with the same training diagnostics for each pricing range.
    /// @throws A validation error for overlapping or overflowing ranges, invalid inputs, an inadmissible fit or an unrepresentable result.
    #[wasm_bindgen(js_name = priceAmericanUnbiased, unchecked_return_type = "LsmcResult")]
    pub fn price_american_unbiased(
        &self,
        #[wasm_bindgen(unchecked_param_type = "generated.models.OptionMarketParams | string")]
        market: JsValue,
        #[wasm_bindgen(js_name = "pricingStart", unchecked_param_type = "number | string")]
        pricing_start: JsValue,
        #[wasm_bindgen(
            unchecked_optional_param_type = "generated.models.PathRequest | string | null"
        )]
        capture: Option<JsValue>,
    ) -> Result<JsValue, JsValue> {
        let configured = opt_from_js_json(capture.as_ref(), "capture")?
            .map(|request| self.inner.clone().with_capture(request));
        let pricer = configured.as_ref().unwrap_or(&self.inner);
        let market = from_js_json(&market, "market")?;
        let start = js_u64(&pricing_start, "pricingStart")?;
        result_value(
            &pricer
                .price_american_unbiased(&market, start)
                .map_err(to_js_err)?,
        )
    }
}
