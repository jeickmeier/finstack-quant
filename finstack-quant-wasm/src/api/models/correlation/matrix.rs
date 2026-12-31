//! Correlation matrix bounds, validation, nearest matrix, portfolio loss, and Bernoulli bindings.

//! Exposes copula models, recovery models, and joint probability utilities
//! to JavaScript/TypeScript via `wasm-bindgen`, mirroring the Rust module
//! [`finstack_quant_models::correlation`]. The JS facade nests these exports
//! under `models.correlation`.

use crate::utils::input::{
    from_js_json, has_exact_fields, invalid_type, is_plain_object, js_f64, js_object_prop,
    js_string, js_uint, opt_from_js_json,
};
use crate::utils::to_js_err;
use finstack_quant_core::math::linalg;
use finstack_quant_core::math::probability::{self, CorrelatedBernoulli};
use finstack_quant_models::correlation::{self as corr, CreditExposure, PortfolioLossConfig};
use wasm_bindgen::prelude::*;

checked_inputs! {
    /// Check the numeric fields for one credit exposure.
    /// @param input - One obligor as an object or JSON text. Use a common-currency notional, decimal default probability and LGD, and an array of systematic factor loadings.
    /// @returns The finite exposure. The simulator checks identity, ranges and factor dimensions.
    /// @throws TypeError for a nonfinite number in a JavaScript object. Throws FinstackError for invalid JSON, missing fields or malformed values.
    fn credit_exposure(input: CreditExposure => "generated.models.CreditExposure | string") -> "generated.models.CreditExposure" as creditExposure;
}

/// One obligor loading on a single common factor with a given asset correlation.
///
/// The single factor loading is `sqrt(assetCorrelation)`, so two names built
/// with the same correlation have that asset correlation.
/// @param id - Unique, nonempty obligor identifier without surrounding whitespace.
/// @param notional - Non-negative exposure at default in the portfolio loss currency.
/// @param defaultProbability - Default probability over the horizon, a decimal from 0 through 1.
/// @param lgd - Fixed decimal loss fraction in [0, 1] or null when selecting a shared recovery law.
/// @param assetCorrelation - Pairwise asset correlation through the factor, a decimal from 0 through 1.
/// @returns The exposure as a plain object with one factor loading.
/// @throws TypeError when a numeric argument is not a number. Throws FinstackError when the correlation is outside [0, 1] or a numeric field is nonfinite.
/// @example
/// ```typescript
/// import init, { models } from "finstack-quant-wasm";
/// await init();
/// const name = models.correlation.creditExposureOneFactor("ACME", 1_000_000, 0.02, 0.6, 0.25);
/// console.log(name.factor_loadings); // [0.5]
/// ```
#[wasm_bindgen(js_name = creditExposureOneFactor, unchecked_return_type = "generated.models.CreditExposure")]
pub fn credit_exposure_one_factor(
    #[wasm_bindgen(unchecked_param_type = "string")] id: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] notional: JsValue,
    #[wasm_bindgen(js_name = defaultProbability, unchecked_param_type = "number")]
    default_probability: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number | null")] lgd: JsValue,
    #[wasm_bindgen(js_name = assetCorrelation, unchecked_param_type = "number")]
    asset_correlation: JsValue,
) -> Result<JsValue, JsValue> {
    let exposure = CreditExposure::one_factor(
        js_string(&id, "id")?,
        js_f64(&notional, "notional")?,
        js_f64(&default_probability, "defaultProbability")?,
        if lgd.is_null() {
            None
        } else {
            Some(js_f64(&lgd, "lgd")?)
        },
        js_f64(&asset_correlation, "assetCorrelation")?,
    )
    .map_err(to_js_err)?;
    exposure.validate_finite().map_err(to_js_err)?;
    crate::utils::to_js_value(&exposure)
}

checked_inputs! {
    /// Check the numeric controls for a portfolio loss simulation.
    /// @param input - Settings as an object or JSON text with a path count, decimal-string seed, fractional confidence, copula and optional zero-based recovery factor index.
    /// @returns The parsed settings. The simulator checks the budget, confidence range and recovery compatibility.
    /// @throws TypeError for a nonfinite number in a JavaScript object. Throws FinstackError for invalid JSON, missing fields or malformed values.
    fn portfolio_loss_config(input: PortfolioLossConfig => "generated.models.PortfolioLossConfig | string") -> "generated.models.PortfolioLossConfig" as portfolioLossConfig;
}

/// Rounded Fréchet-Hoeffding correlation bounds for two Bernoulli marginals.
/// A rounded endpoint can lie outside the exact feasible interval.
/// @param p1 - First marginal probability from 0 through 1.
/// @param p2 - Second marginal probability from 0 through 1.
/// @returns A Float64Array containing lower and upper bounds, or null if either marginal is deterministic.
/// @throws FinstackError for nonfinite or out-of-range probabilities or a numerical failure. Throws TypeError for non-numeric inputs.
#[wasm_bindgen(js_name = correlationBounds, unchecked_return_type = "Float64Array | null")]
pub fn correlation_bounds(
    #[wasm_bindgen(unchecked_param_type = "number")] p1: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] p2: JsValue,
) -> Result<JsValue, JsValue> {
    let bounds = probability::correlation_bounds(js_f64(&p1, "p1")?, js_f64(&p2, "p2")?)
        .map_err(to_js_err)?;
    Ok(bounds.map_or(JsValue::NULL, |(lo, hi)| {
        js_sys::Float64Array::from([lo, hi].as_slice()).into()
    }))
}

/// Validate a flat row-major correlation matrix.
///
/// Accepts a `Float64Array`/`number[]` of `n * n` row-major entries and
/// checks unit diagonal, off-diagonal in `[-1, 1]`, symmetry, and positive
/// semi-definiteness. Returns nothing on success; raises a descriptive error
/// (including the failing dimension or constraint) otherwise.
///
/// # Errors
///
/// Throws a JavaScript exception if `n` is non-finite, fractional, negative,
/// or exceeds the WebAssembly `usize` range; if `n * n` overflows or the flat
/// length is not `n * n`; if a diagonal entry is not one, an entry is outside
/// the correlation bounds, the matrix is not symmetric, or the matrix is not
/// positive semidefinite.
/// @param matrix - Correlation coefficients as `n * n` flat row-major entries or `n` rows of `n`; unit diagonal, off-diagonals in `[-1, 1]`.
/// @param n - Finite non-negative integer square-matrix dimension no greater than `4294967295`; `matrix` must contain exactly `n * n` entries, and an empty matrix uses zero.
/// @param pivotTolerance - Finite PSD pivot cutoff in [0,1), relative to the unit diagonal.
#[wasm_bindgen(js_name = validateCorrelationMatrix)]
pub fn validate_correlation_matrix(
    #[wasm_bindgen(unchecked_param_type = "NumericArray | NumericArray[]")] matrix: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] n: JsValue,
    #[wasm_bindgen(js_name = "pivotTolerance", unchecked_param_type = "number")]
    pivot_tolerance: JsValue,
) -> Result<(), JsValue> {
    let n: usize = js_uint(&n, "n")?;
    let matrix = crate::utils::input::js_square_matrix(&matrix, n, "matrix")?;
    linalg::validate_correlation_matrix(&matrix, n, js_f64(&pivot_tolerance, "pivotTolerance")?)
        .map_err(to_js_err)
}

/// Explicit Higham projection of a finite square matrix onto the correlation set.
/// @param matrix - Dimensionless entries as a flat row-major buffer or nested rows. Both halves and all diagonal changes count toward distance.
/// @param n - Nonnegative integer row and column count, zero for the empty matrix.
/// @param options - Required relative stopping tolerance and eigenEpsilon in (0,1), positive integer maxIterations and eigenMaxIterations, pivotTolerance in [0,1) and finite nonnegative absolute Frobenius maxDistance.
/// @returns The admitted unit-diagonal iterate as nested rows. A positive pivot tolerance can admit small negative directions.
/// @throws TypeError for malformed controls or dimension. Validation errors cover domain and displacement refusals. Computation errors cover numerical failure and exhaustion.
#[wasm_bindgen(js_name = nearestCorrelation, unchecked_return_type = "number[][]")]
pub fn nearest_correlation(
    #[wasm_bindgen(unchecked_param_type = "NumericArray | NumericArray[]")] matrix: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] n: JsValue,
    #[wasm_bindgen(
        unchecked_param_type = "{ tolerance: number; maxIterations: number; eigenEpsilon: number; eigenMaxIterations: number; pivotTolerance: number; maxDistance: number }"
    )]
    options: JsValue,
) -> Result<JsValue, JsValue> {
    let n: usize = js_uint(&n, "n")?;
    let matrix = crate::utils::input::js_square_matrix(&matrix, n, "matrix")?;
    if !is_plain_object(&options) {
        return Err(invalid_type(
            "options",
            "expected a projection controls object",
        ));
    }
    let fields = [
        "tolerance",
        "maxIterations",
        "eigenEpsilon",
        "eigenMaxIterations",
        "pivotTolerance",
        "maxDistance",
    ];
    if !has_exact_fields(&options, &fields)? {
        return Err(invalid_type(
            "options",
            "expected exactly six canonical projection controls",
        ));
    }
    let field = |key: &str| js_object_prop(options.unchecked_ref(), key);
    let opts = linalg::NearestCorrelationOpts::new(
        js_f64(&field("tolerance")?, "tolerance")?,
        js_uint(&field("maxIterations")?, "maxIterations")?,
        js_f64(&field("eigenEpsilon")?, "eigenEpsilon")?,
        js_uint(&field("eigenMaxIterations")?, "eigenMaxIterations")?,
        js_f64(&field("pivotTolerance")?, "pivotTolerance")?,
        js_f64(&field("maxDistance")?, "maxDistance")?,
    )
    .map_err(to_js_err)?;
    let flat = linalg::nearest_correlation(&matrix, n, opts).map_err(to_js_err)?;
    crate::utils::to_js_value(&linalg::unflatten_square(&flat, n).map_err(to_js_err)?)
}

/// Portfolio credit-loss distribution with loss-positive VaR and expected
/// shortfall.
///
/// Mirrors the Rust `PortfolioLossResult` and the Python class of the same
/// name. Build one from a simulated loss vector with `fromLosses`, or load one
/// with `fromJson`; the aggregates are always recomputed from the losses.
///
/// @example
/// ```typescript
/// import init, { models } from "finstack-quant-wasm";
/// await init();
/// const result = models.correlation.PortfolioLossResult.fromLosses([0, 1, 2, 5, 10], 0.75);
/// const equity = result.trancheLossStatistics(0, 3, 100);
/// console.log(result.var, equity.expected_loss_fraction);
/// ```
#[wasm_bindgen(js_name = PortfolioLossResult)]
pub struct JsPortfolioLossResult {
    pub(crate) inner: corr::PortfolioLossResult,
}

json_round_trip!(JsPortfolioLossResult, PortfolioLossResult);

wasm_getters!(JsPortfolioLossResult, PortfolioLossResult |s| {
    /// Loss per simulated path, in path order.
    losses -> Box<[f64]> = s.inner.get_losses().to_vec().into_boxed_slice();
    /// Arithmetic mean path loss.
    expected_loss as expectedLoss -> f64 = s.inner.get_expected_loss();
    /// Loss-positive nearest-rank VaR at `confidence` (larger is worse).
    var -> f64 = s.inner.get_var();
    /// Probability-weighted mean loss in the worst `1 - confidence` tail.
    expected_shortfall as expectedShortfall -> f64 = s.inner.get_expected_shortfall();
    /// Confidence used for `var` and `expectedShortfall`, in `(0, 1)`.
    confidence -> f64 = s.inner.get_confidence();
});

#[wasm_bindgen(js_class = PortfolioLossResult)]
impl JsPortfolioLossResult {
    /// Aggregate a finite loss distribution under loss-positive conventions.
    ///
    /// VaR is the nearest-rank loss quantile at `confidence`; expected
    /// shortfall averages exactly the worst `1 - confidence` probability
    /// mass. Rank and boundary weight use the exact stored binary64 confidence.
    /// At 0.9, nine zeros and one loss of 100 give VaR and ES of 100.
    /// @param losses - Loss-positive path losses in one caller-defined unit, one entry per simulated path, as a `number[]` or `Float64Array`.
    /// @param confidence - Loss-positive VaR and expected-shortfall confidence strictly between 0 and 1.
    /// @returns A `PortfolioLossResult` handle.
    ///
    /// # Errors
    ///
    /// Throws a `TypeError` if `losses` is not an array of numbers, and a
    /// `validation` error if the sample is empty or exceeds `maxPortfolioLossPaths()`,
    /// a loss is non-finite or negative, or `confidence` is outside `(0, 1)`.
    /// A `computation` error indicates allocation failure or an unrepresentable statistic.
    #[wasm_bindgen(js_name = fromLosses)]
    pub fn from_losses(
        #[wasm_bindgen(unchecked_param_type = "NumericArray")] losses: JsValue,
        #[wasm_bindgen(unchecked_param_type = "number")] confidence: JsValue,
    ) -> Result<JsPortfolioLossResult, JsValue> {
        let confidence = js_f64(&confidence, "confidence")?;
        let losses = crate::utils::input::js_f64_seq(&losses, "losses")?;
        corr::PortfolioLossResult::from_losses(losses, confidence)
            .map(|inner| Self { inner })
            .map_err(to_js_err)
    }

    /// Tranche loss statistics for one attachment/detachment pair.
    ///
    /// Pass `(0, 3)` for a 0–3% tranche. The result reports the boundaries
    /// as fractions `(0, 0.03)`. Each loss strictly above the exact amount
    /// `poolNotional * attachPct / 100` breaches the tranche. A loss at or
    /// above `poolNotional * detachPct / 100` fully writes it down.
    ///
    /// Returns an object with `attachment`, `detachment`, `tranche_notional`,
    /// `expected_loss_fraction`, `expected_loss_amount`, `var_fraction`,
    /// `var_amount`, `expected_shortfall_fraction`, `expected_shortfall_amount`,
    /// `prob_attachment_breached`, and `prob_full_writedown`.
    /// @param attachPct - Lower tranche boundary in percentage points of pool notional in [0, 100).
    /// @param detachPct - Upper tranche boundary in percentage points of pool notional, above attachPct and at most 100.
    /// @param poolNotional - Total pool notional, finite and strictly positive, in the same unit as the losses.
    /// @returns The tranche notional, expected loss, VaR, expected shortfall, and breach probabilities.
    /// @throws A validation error for invalid or indistinguishable boundaries,
    /// invalid pool notional, or any loss above the pool amount. A computation
    /// error indicates an unrepresentable result or a failed allocation.
    #[wasm_bindgen(js_name = trancheLossStatistics, unchecked_return_type = "TrancheLossStatistics")]
    pub fn tranche_loss_statistics(
        &self,
        #[wasm_bindgen(js_name = "attachPct", unchecked_param_type = "number")] attach_pct: JsValue,
        #[wasm_bindgen(js_name = "detachPct", unchecked_param_type = "number")] detach_pct: JsValue,
        #[wasm_bindgen(js_name = "poolNotional", unchecked_param_type = "number")]
        pool_notional: JsValue,
    ) -> Result<JsValue, JsValue> {
        let attach_pct = js_f64(&attach_pct, "attachPct")?;
        let detach_pct = js_f64(&detach_pct, "detachPct")?;
        let pool_notional = js_f64(&pool_notional, "poolNotional")?;
        let stats = self
            .inner
            .tranche_loss_statistics(attach_pct, detach_pct, pool_notional)
            .map_err(to_js_err)?;
        crate::utils::to_js_value(&stats)
    }
}

/// Two Bernoulli events with a validated joint law.
/// The Pearson coefficient is undefined for a deterministic marginal.
///
/// @example
/// ```typescript
/// import init, { models } from "finstack-quant-wasm";
/// await init();
/// const pair = new models.correlation.CorrelatedBernoulli(0.1, 0.2, 0.3);
/// console.log(pair.getP11(), pair.getJoint(), pair.sample(0.5));
/// pair.free();
/// ```
#[wasm_bindgen(js_name = CorrelatedBernoulli)]
pub struct JsCorrelatedBernoulli {
    pub(crate) inner: CorrelatedBernoulli,
}

#[wasm_bindgen(js_class = CorrelatedBernoulli)]
impl JsCorrelatedBernoulli {
    /// Construct a two-event law without projecting infeasible correlations.
    /// @param p1 - First marginal probability from 0 through 1.
    /// @param p2 - Second marginal probability from 0 through 1.
    /// @param correlation - Feasible Pearson coefficient for two interior marginals. Pass null exactly when a marginal is zero or one.
    /// @throws FinstackError for invalid marginals, missing or infeasible correlation or numerical failure. Throws TypeError for omitted or non-numeric arguments other than explicit null correlation.
    #[wasm_bindgen(constructor)]
    pub fn new(
        #[wasm_bindgen(unchecked_param_type = "number")] p1: JsValue,
        #[wasm_bindgen(unchecked_param_type = "number")] p2: JsValue,
        #[wasm_bindgen(unchecked_param_type = "number | null")] correlation: JsValue,
    ) -> Result<JsCorrelatedBernoulli, JsValue> {
        CorrelatedBernoulli::new(
            js_f64(&p1, "p1")?,
            js_f64(&p2, "p2")?,
            if correlation.is_null() {
                None
            } else {
                Some(js_f64(&correlation, "correlation")?)
            },
        )
        .map(|inner| Self { inner })
        .map_err(to_js_err)
    }

    /// Read the admitted Pearson coefficient.
    /// @returns The supplied coefficient or null if either marginal is deterministic.
    #[wasm_bindgen(js_name = getCorrelation, unchecked_return_type = "number | null")]
    pub fn get_correlation(&self) -> JsValue {
        self.inner
            .get_correlation()
            .map_or(JsValue::NULL, JsValue::from_f64)
    }

    /// Read the probability of the first event.
    /// @returns The probability of the first event in [0, 1].
    #[wasm_bindgen(js_name = getP1)]
    pub fn get_p1(&self) -> f64 {
        self.inner.get_p1()
    }

    /// Read the probability of the second event.
    /// @returns The probability of the second event in [0, 1].
    #[wasm_bindgen(js_name = getP2)]
    pub fn get_p2(&self) -> f64 {
        self.inner.get_p2()
    }

    /// Read the probability of both events.
    /// @returns The probability of both events in [0, 1].
    #[wasm_bindgen(js_name = getP11)]
    pub fn get_p11(&self) -> f64 {
        self.inner.get_p11()
    }

    /// Read the probability of only the first event.
    /// @returns The probability of only the first event in [0, 1].
    #[wasm_bindgen(js_name = getP10)]
    pub fn get_p10(&self) -> f64 {
        self.inner.get_p10()
    }

    /// Read the probability of only the second event.
    /// @returns The probability of only the second event in [0, 1].
    #[wasm_bindgen(js_name = getP01)]
    pub fn get_p01(&self) -> f64 {
        self.inner.get_p01()
    }

    /// Read the probability of neither event.
    /// @returns The probability of neither event in [0, 1].
    #[wasm_bindgen(js_name = getP00)]
    pub fn get_p00(&self) -> f64 {
        self.inner.get_p00()
    }

    /// Read the four individually rounded joint probabilities.
    /// @returns A Float64Array of masses in order 11, 10, 01, 00.
    #[wasm_bindgen(js_name = getJoint)]
    pub fn get_joint(&self) -> Box<[f64]> {
        let (p11, p10, p01, p00) = self.inner.get_joint();
        Box::new([p11, p10, p01, p00])
    }

    /// Read the conditional probability of event 2 given event 1.
    /// @returns The conditional probability or null if event 1 has zero probability.
    /// @throws FinstackError if the probability cannot be represented.
    #[wasm_bindgen(js_name = getP2GivenX1, unchecked_return_type = "number | null")]
    pub fn get_p2_given_x1(&self) -> Result<JsValue, JsValue> {
        Ok(self
            .inner
            .get_p2_given_x1()
            .map_err(to_js_err)?
            .map_or(JsValue::NULL, JsValue::from_f64))
    }

    /// Read the conditional probability of event 1 given event 2.
    /// @returns The conditional probability or null if event 2 has zero probability.
    /// @throws FinstackError if the probability cannot be represented.
    #[wasm_bindgen(js_name = getP1GivenX2, unchecked_return_type = "number | null")]
    pub fn get_p1_given_x2(&self) -> Result<JsValue, JsValue> {
        Ok(self
            .inner
            .get_p1_given_x2()
            .map_err(to_js_err)?
            .map_or(JsValue::NULL, JsValue::from_f64))
    }

    /// Map one uniform variate to an outcome in order 11, 10, 01, 00.
    /// @param u - Finite draw in [0, 1). Supply independent uniforms for independent draws.
    /// @returns A Uint8Array containing the first and second indicators. Equality selects the next nonempty interval.
    /// @throws FinstackError if the draw is nonfinite or outside [0, 1). Throws TypeError for non-numeric inputs.
    #[wasm_bindgen(js_name = sample)]
    pub fn sample(
        &self,
        #[wasm_bindgen(unchecked_param_type = "number")] u: JsValue,
    ) -> Result<Box<[u8]>, JsValue> {
        let (x1, x2) = self.inner.sample(js_f64(&u, "u")?).map_err(to_js_err)?;
        Ok(Box::new([x1, x2]))
    }
}

/// Largest path count accepted by `simulatePortfolioLoss`. Twin of the Rust
/// and Python constant `MAX_PORTFOLIO_LOSS_PATHS`.
/// @returns The path-count ceiling, `1000000`.
#[wasm_bindgen(js_name = maxPortfolioLossPaths)]
pub fn max_portfolio_loss_paths() -> usize {
    corr::MAX_PORTFOLIO_LOSS_PATHS
}

/// Pivoted Cholesky factor of a symmetric covariance or correlation matrix.
/// @param matrix - Symmetric matrix in the variables’ covariance units, as `n * n` flat row-major entries or `n` rows of `n`.
/// @param n - Nonnegative square-matrix dimension. An empty matrix has dimension zero.
/// @param pivotTolerance - Finite relative cutoff in [0, 1), scaled by the largest diagonal. Zero attempts every positive pivot and requires an exactly zero stopped residual.
/// @returns The factor `F` as `n` rows of `n` entries in original variable order. Use a full matrix product to apply it. Its product with its transpose reconstructs the input to the accuracy of the chosen cutoff and floating-point arithmetic.
/// @throws A validation error for invalid dimensions, tolerance, symmetry, or nonfinite input, or a computation error if the numerical factorization fails.
#[wasm_bindgen(js_name = choleskyPsd, unchecked_return_type = "number[][]")]
pub fn cholesky_psd(
    #[wasm_bindgen(unchecked_param_type = "NumericArray | NumericArray[]")] matrix: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] n: JsValue,
    #[wasm_bindgen(js_name = "pivotTolerance", unchecked_param_type = "number")]
    pivot_tolerance: JsValue,
) -> Result<JsValue, JsValue> {
    let n: usize = js_uint(&n, "n")?;
    let matrix = crate::utils::input::js_square_matrix(&matrix, n, "matrix")?;
    let pivot_tolerance = js_f64(&pivot_tolerance, "pivotTolerance")?;
    let factor = finstack_quant_core::math::linalg::cholesky_psd(&matrix, n, pivot_tolerance)
        .map_err(|e| to_js_err(corr::Error::from(e)))?;
    crate::utils::to_js_value(
        &finstack_quant_core::math::linalg::unflatten_square(factor.get_factor(), n)
            .map_err(to_js_err)?,
    )
}

/// Simulate the portfolio credit-loss distribution under a factor copula.
///
/// Philox streams depend on role and literal identity. Reordering exposures,
/// adding a zero exposure or changing recovery preserves default draws.
/// IDs must be unique nonempty strings with no surrounding whitespace.
/// Use a Gaussian or Student-t copula. Losses accumulate in UTF-8 ID order.
/// @param exposures - Array of `CreditExposure` objects (`id`, `notional`, `default_probability`, `lgd`, `factor_loadings`), or its JSON text, all in one currency. The exact sum of squared binary64 loadings per name must be at most one.
/// @param config - `PortfolioLossConfig` object or JSON: `num_paths` (1 to `maxPortfolioLossPaths()`), `seed`, `confidence` in `(0, 1)` and `copula` (a `CopulaSpec` in JSON form, for example `CopulaSpec.gaussian().toJson()` parsed).
/// @param recovery - Optional `RecoverySpec` in JSON form (`spec.toJson()` or a plain object); when given, omit every fixed `lgd`. Without a recovery law, supply a fixed decimal `lgd` for every name. Stochastic recovery with nonzero systematic loading requires `config.recovery_factor_index` to select the zero-based raw Gaussian coordinate, including for Student-t. Omit this index for constant or independent severity.
/// @returns The simulated `PortfolioLossResult` handle.
///
/// # Errors
///
/// Throws a `TypeError` if an input is neither a string nor a plain object,
/// and a `validation` error if the exposures or configuration are invalid, the
/// recovery specification cannot build, or a simulated loss is non-finite.
#[wasm_bindgen(js_name = simulatePortfolioLoss)]
pub fn simulate_portfolio_loss(
    #[wasm_bindgen(unchecked_param_type = "readonly generated.models.CreditExposure[] | string")]
    exposures: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.models.PortfolioLossConfig | string")] config: JsValue,
    #[wasm_bindgen(
        unchecked_optional_param_type = "generated.models.RecoverySpec | string | null"
    )]
    recovery: Option<JsValue>,
) -> Result<JsPortfolioLossResult, JsValue> {
    let exposures: Vec<CreditExposure> = from_js_json(&exposures, "exposures")?;
    let config: PortfolioLossConfig = from_js_json(&config, "config")?;
    let recovery: Option<corr::RecoverySpec> = opt_from_js_json(recovery.as_ref(), "recovery")?;
    corr::simulate_portfolio_loss(&exposures, &config, recovery.as_ref())
        .map(|inner| JsPortfolioLossResult { inner })
        .map_err(to_js_err)
}
