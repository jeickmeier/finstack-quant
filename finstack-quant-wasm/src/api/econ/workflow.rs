//! Data preparation, simulation, publication and reproducible studies.

use super::evaluation::keyed_result;
use super::input::specification;
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_econ as econ;
use wasm_bindgen::prelude::*;

/// Freeze labelled releases, audit missing observations and transform contiguous series separately for each entity.
/// @param spec - Supply rows with unique id, entity, integer period, period_end and available days since 1970. Map column names to a unit and values tagged float, integer or boolean, with optional nulls, present mask, rename, description, code from 1 through 7 and hp_lambda. Specify fixed peers, positive observations-per-year frequency, inclusive origin period and data_cutoff and as_of days. Optional select fixes column order, missing controls within-entity repair and common_sample requests deletion of incomplete transformed rows for the dense view. Use Int32Array for dense integer values or Float64Array for dense float values. Supply ordinary arrays for explicit nulls.
/// @returns Calendar of levels and exact shifts, transformed matrix with aligned nulls, row labels, column summaries, cell repairs, inverse paths, group and balance diagnostics, optional dense rows and historical components.
/// @throws Error - Throws for inconsistent column lengths, invalid releases, duplicate labels, an unsupported frequency or an undefined transformation.
/// @example
/// ```ts
/// const sample = econ.prepareSample({
///   rows: [
///     { id: "x3", entity: "a", period: 3, period_end: 3, available: 3 },
///     { id: "x1", entity: "a", period: 1, period_end: 1, available: 1 },
///     { id: "x2", entity: "a", period: 2, period_end: 2, available: 2 }
///   ],
///   columns: { price: { unit: "USD", values: { integer: new Int32Array([121, 100, 110]) }, code: 7 } },
///   peers: ["a"], as_of: 3, data_cutoff: 3, origin: 3, frequency: 12
/// });
/// const table = econ.preparedTable(sample);
/// const restored = econ.restoreSample({ paths: sample.paths });
/// console.log(table.row_count, restored.paths[0]?.levels);
/// ```
#[wasm_bindgen(js_name = prepareSample, unchecked_return_type = "generated.econ.PreparationFit")]
pub fn prepare_sample(
    #[wasm_bindgen(unchecked_param_type = "PreparationInput")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::prepare_sample(&specification(&spec)?).map_err(to_js_err)?)
}

/// Export the transformed sample as labelled table columns in the selected row order.
/// @param fit - Complete PreparationFit returned by prepareSample, including calendar, labels and matrix. Missing transformed cells remain null.
/// @returns TableEnvelope with release identifiers, entity, period, release metadata, original row indices, labels and one nullable numeric column per selected variable.
/// @throws Error - Throws for malformed fits, duplicate column names or inconsistent row counts.
#[wasm_bindgen(js_name = preparedTable, unchecked_return_type = "TableEnvelope")]
pub fn prepared_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.PreparationFit")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::prepared_table)
}

/// Invert dated stationarity transformations using per-series level anchors.
/// @param spec - Supply paths by name, entity and original unit, code from 1 through 7, first transformed period, consecutive finite values and chronological original-level anchors. Codes 1 and 4 need zero anchors, 2 and 5 one and the rest two. Append transformed forecasts to extend a history.
/// @returns Restored paths in request order with original names, entities, units, consecutive periods and recursively recovered levels.
/// @throws Error - Throws for missing paths, invalid codes, overlapping periods, incorrect anchor counts or numerical overflow.
/// @example
/// ```ts
/// const fit = econ.restoreSample({
///   paths: [
///     {
///       name: "price", unit: "USD", entity: "a", code: 7,
///       anchors: [100, 110], first: 3,
///       values: [0]
///     }
///   ]
/// });
/// console.log(fit.paths);
/// ```
#[wasm_bindgen(js_name = restoreSample, unchecked_return_type = "generated.econ.RestorationFit")]
pub fn restore_sample(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.RestorationSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::restore_sample(&specification(&spec)?).map_err(to_js_err)?)
}

/// Inspect regression and time-series estimates and export coefficient and prediction reports.
/// @param spec - Supply a model kind and a response label for scalar outcomes. Linear and logit require fit, original flat row-major x without an implicit intercept, y and original linear weights where applicable. Linear, logit, robust and quantile accept new flat rows in predict. Count, censored and choice use their original spec. Set robust for HC0 count covariance. Supply spec, y and controls, treatment and instruments for iv or x for fixed_effects. For ardl pass spec, flat x, nullable y, integer quarter periods and optional predict. SARIMA uses spec including its level. Kalman and linear_state take spec, measurement names and states with fixed measurement equations. Kalman requires nullable date-major y. Regime and pca use fit for point estimates. Use arima for level forecasts or garch with a variance forecast specification. VAR requires original flat x and accepts replacement history of exactly the last lag block in chronological order. BVAR requires retained draws to change predictive coverage from 80%. Optional options and call-local scope overrides set level in (0,1), terms as a permutation, digits from 0 to 15, simultaneous Bonferroni coverage where supported, replication details and log diagnostics. Linear and bootstrap results retain their stored levels. Other regressions default to 90%, classical time series to 68% and BVAR to 80%. Stored bootstrap percentiles cannot change coverage.
/// @returns Full precision coefficients and predictions, retained sample and design when available, fit criteria, uncertainty conventions and diagnostics. CSV retains numerical precision. Text, HTML and LaTeX use presentation digits.
/// @throws Error - Throws for mismatched sample data, incorrect prediction dimensions, incompatible fits or invalid reporting options.
/// @example
/// ```ts
/// const x = [-2, -1, 0, 1, 2];
/// const y = [0, 0, 2, 3, 5];
/// const fit = econ.linear(x, y, {
///   names: ["x"], intercept: true, covariance: "hc0", level: 0.95
/// });
/// const report = econ.report({
///   model: { kind: "linear", fit, x, y, response: "output", predict: [3] },
///   options: { level: 0.9, terms: ["x", "intercept"], digits: 3, replication: true, log: true }
/// });
/// const estimates = econ.reportTable(report);
/// const forecasts = econ.reportPredictionTable(report);
/// console.log(report.csv, estimates.row_count, forecasts.row_count);
/// ```
#[wasm_bindgen(js_name = report, unchecked_return_type = "generated.econ.ReportFit")]
pub fn report(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.ReportSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::report(&specification(&spec)?).map_err(to_js_err)?)
}

/// Tabulate the full-precision coefficient report in equation and term order.
/// @param fit - Complete ReportFit returned by report, with one coefficient for each equation and term.
/// @returns TableEnvelope with estimates, nullable errors, tests and interval endpoints, decimal coverage, band type and simultaneous-coverage flags.
/// @throws Error - Throws for malformed reports, invalid coverage or inconsistent coefficient labels, ordering or counts.
#[wasm_bindgen(js_name = reportTable, unchecked_return_type = "TableEnvelope")]
pub fn report_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.ReportFit")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::ReportFit::to_table)
}

/// Tabulate prediction rows in one-based step and equation order.
/// @param fit - Complete ReportFit returned by report. A report without predictions yields a table with zero rows.
/// @returns TableEnvelope with step, equation, nullable estimates, errors and bounds, decimal coverage, band type and simultaneous-coverage flags.
/// @throws Error - Throws for malformed reports, invalid coverage or inconsistent forecast steps or equation order.
#[wasm_bindgen(js_name = reportPredictionTable, unchecked_return_type = "TableEnvelope")]
pub fn report_prediction_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.ReportFit")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::ReportFit::to_prediction_table)
}

/// Check a matrix spectrum and optionally solve, invert or factor it under explicit numerical policies.
/// @param spec - Supply nonempty finite rectangular matrix rows. Each row and the optional right-hand side may be a number array or Float64Array. Optional relative_cutoff in (0,1) is floored at machine epsilon times the larger dimension. An optional rhs must identify a unique solution of the original square matrix. Choose inverse as strict, pseudo (also rectangular) or a ridge object with a positive ridge field. Choose cholesky as strict, pivoted for positive semidefinite matrices or a jitter object with a positive jitter field. Each positive diagonal addition is in matrix units and applies only to its requested operation.
/// @returns Original singular values, rank, effective cutoff and condition (null at rank loss), requested solution, inverse and Cholesky rows, zero-based pivot order, residuals, explicit ridge and jitter, and reserved workspace bytes. A singular identifying equation fails even when a robust inverse or factor was requested.
/// @throws Error - Throws for invalid dimensions, nonfinite values, nonpositive shifts, a singular identifying matrix or failure of the requested factorization.
/// @example
/// ```ts
/// const fit = econ.matrixDiagnostics({
///   matrix: [new Float64Array([4, 0]), new Float64Array([0, 1])],
///   rhs: new Float64Array([8, 3]), inverse: "strict", cholesky: "strict"
/// });
/// console.log(fit.solution, fit.rank);
/// ```
#[wasm_bindgen(js_name = matrixDiagnostics, unchecked_return_type = "generated.econ.MatrixDiagnosticsFit")]
pub fn matrix_diagnostics(
    #[wasm_bindgen(
        unchecked_param_type = "WithFields<generated.econ.MatrixDiagnosticsSpec, { matrix: NumericMatrix; rhs: NumericArray | null }>"
    )]
    spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::matrix_diagnostics(&specification(&spec)?).map_err(to_js_err)?)
}

/// Simulate consecutive indexed PCG64 replicates and retain failures in draw order.
/// @param spec - Set sample to a generateSample request with a seeded source, a decimal unsigned 64-bit seed and the first zero-based replicate. Set replications to a positive count and chunk_size to the number scheduled together, from one through replications. Chunk boundaries do not change the streams.
/// @returns Seed, failed count and ordered outcomes, each with its index and either a simulated sample or a draw-specific error.
/// @throws Error - Throws for invalid designs or controls, fixed innovations, replicate indices outside the unsigned 32-bit range or excessive batch sizes.
/// @example
/// ```ts
/// const batch = econ.generateBatch({
///   sample: {
///     design: { family: "hac", parameters: { rho: 0.5 } },
///     observations: 2,
///     source: { kind: "seeded", seed: "18446744073709551615", replicate: 7 }
///   },
///   replications: 3, chunk_size: 2
/// });
/// console.log(batch.outcomes.map(draw => draw.replicate));
/// ```
#[wasm_bindgen(js_name = generateBatch, unchecked_return_type = "generated.econ.GeneratorBatchFit")]
pub fn generate_batch(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.GeneratorBatchSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    keyed_result(&econ::generate_batch(&specification(&spec)?).map_err(to_js_err)?)
}

/// Generate an economic study with explicit innovations or a replayable PCG64 stream and retain its latent truth.
/// @param spec - Provide a design with family and parameters, a positive observations count and optional burn_in. Supported families cover cross sections, instrumental variables and moment restrictions, propensity, HAC, panel and staggered adoption, time series, vector systems, factors, multivariate volatility, policy effects and structural measurements. Use source kind fixed with one standard-normal innovation row per date including burn-in, or seeded with a decimal unsigned 64-bit seed string and zero-based replicate. An optional Boolean mask has one row per retained observation and one column per output, true to retain.
/// @returns Ordered names, observed rows with missing entries, full innovation rows, burn-in count, optional seed and replicate, and named numerical truth vectors including latent paths before masking or burn-in removal.
/// @throws Error - Throws for invalid model parameters, inconsistent innovation or mask dimensions, unsafe sizes or an invalid seed.
/// @example
/// ```ts
/// const fit = econ.generateSample({
///   design: { family: "cross", parameters: { beta: [1, 0.5], outcome: { kind: "ols" } } },
///   observations: 2, burn_in: 0,
///   source: { kind: "fixed", innovations: [[2, 0], [-2, 1]] }
/// });
/// console.log(fit.values);
/// ```
#[wasm_bindgen(js_name = generateSample, unchecked_return_type = "generated.econ.GeneratorFit")]
pub fn generate_sample(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.GeneratorSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    keyed_result(&econ::generate_sample(&specification(&spec)?).map_err(to_js_err)?)
}

/// Browse the offline economic dataset catalogue or validate a pinned CSV extract.
/// @param spec - Omit all fields to list thirteen entries. Supply key to filter and vintage for an exact edition. To load, supply both plus file containing normalized UTF-8 CSV bytes, lowercase SHA-256, source, licence, permitted_uses and a synthetic flag. Provide ordered variables with units and transformation metadata for FRED and PWT. Blank numeric fields preserve permitted missing observations. Supply bytes as Uint8Array or an array of integers from 0 to 255.
/// @returns Matching catalogue entries and optional data with row axes, row-major values, provenance and a verified checksum. The reference_match flag distinguishes agreement with a catalogue checksum from verification of the caller's digest. Synthetic inputs remain marked. Catalogue inclusion conveys no redistribution rights.
/// @throws Error - Throws for an unknown vintage, invalid metadata, missing permissions information, malformed rows or a checksum mismatch.
/// @example
/// ```ts
/// const bytes = new TextEncoder().encode(
///   "key,vintage,sector,Agriculture,Manufacturing,final_demand,value_added,output,employment,CO2\n" +
///   "wiot,2009,Agriculture,3,1,6,5,10,8,1\n" +
///   "wiot,2009,Manufacturing,2,4,4,5,10,6,2\n"
/// );
/// const fit = econ.dataset({
///   key: "wiot", vintage: "2009",
///   file: {
///     bytes, sha256: "23d79994255ef394f39f260cf0e9c5ee2f7e1a3edc91911bb600a721c0305574",
///     source: "Finstack synthetic two-sector example", licence: "Original example",
///     permitted_uses: "Testing and demonstration", synthetic: true
///   }
/// });
/// console.log(fit.data?.values);
/// ```
#[wasm_bindgen(js_name = dataset, unchecked_return_type = "generated.econ.DatasetFit")]
pub fn dataset(
    #[wasm_bindgen(unchecked_param_type = "DatasetInput")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::dataset(&specification(&spec)?).map_err(to_js_err)?)
}

/// Resolve ordered methodological references from a fitted result, method or publication keys.
/// @param spec - Select method or fit, never both. Use e.g. method kpss, or fit with one externally tagged linear, kpss, adf, unit_root, identify or steady_state result. Add case-sensitive keys in order and optional data credits as plain text. Choose format aea (default), bibtex, html or latex.
/// @returns Recognized keys in first-use order, bibliographic entries, rendered text, distinct unknown keys, recorded choices, data credits and applicable critical-value provenance. Missing keys remain visible in unknown.
/// @throws Error - Throws for empty requests, conflicting method and fit selectors, malformed keys or invalid model metadata.
/// @example
/// ```ts
/// const fit = econ.citations({
///   method: "kpss",
///   keys: ["kpss1992", "missing"], format: "aea"
/// });
/// console.log(fit.text);
/// ```
#[wasm_bindgen(js_name = citations, unchecked_return_type = "generated.econ.CitationFit")]
pub fn citations(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.CitationSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::citations(&specification(&spec)?).map_err(to_js_err)?)
}

/// Pack or selectively reload validated econometric studies and verify their replication metadata.
/// @param spec - Supply one request. pack requires a name and nonempty entries of key and input. Each input uses one key from regression, logit, robust, quantile, pca, arima, ardl, kalman, garch, data, series, posterior, structural, generator or report. Store training observations in estimation order and any prediction inputs in their original units. Optional compress uses zlib. read takes bytes and optional keys in return order. Empty keys inspect the directory only. compare takes bytes, other archive bytes and optional timestamps. verify takes bytes, entries and optional sources to check. Supply archive bytes as unsigned integers in 0 through 255. Limit archives and total expanded records to 16 MiB each and studies to 256 entries. Files remain host-owned.
/// @returns Archive bytes on pack, ordered keys, typed selected records, JSON and TOML manifests, replication examples and separate missing inputs and differences.
/// @throws Error - Throws for invalid entries, malformed bytes, oversized archives, integrity failures or an incompatible study format.
/// @example
/// ```ts
/// const archive = econ.studyArchive({
///   pack: {
///     name: "example",
///     entries: [
///       {
///         key: "ols",
///         input: {
///           regression: {
///             spec: { names: ["x"], intercept: true, covariance: "hc0", level: 0.95 },
///             x: [-2, -1, 0, 1, 2],
///             y: [0, 0, 2, 3, 5],
///             predict: [3]
///           }
///         }
///       }
///     ]
///   }
/// });
/// const read = econ.studyArchive({ read: { bytes: archive.bytes, keys: ["ols"] } });
/// console.log(read.records);
/// ```
#[wasm_bindgen(js_name = studyArchive, unchecked_return_type = "generated.econ.StudyArchiveFit")]
pub fn study_archive(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.StudyArchiveSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    keyed_result(&econ::study_archive(&specification(&spec)?).map_err(to_js_err)?)
}

/// Select and group labelled model coordinates, preserving gaps, intervals and publication provenance.
/// @param spec - Supply title, source, x_label, x_unit and data. Use series rows with variable, unit, optional shock and group, strictly increasing x, nullable y and an optional band containing kind, level and paired nullable lower and upper endpoints. For model-derived coordinates supply one data key with its complete fit and any required units, labels and view. Regression keys include linear, iv, fixed_effects, logit, count, robust, quantile, choice, censored and rolling. Time series support ardl, ardl_prediction, ardl_simulation, ardl_bounds, arima, sarima, var, bvar, bayesian_var, tvp_var, conditional_var, correlogram, spectrum, transfer, filter_response, hp, seasonal, revision, decomposition, garch, risk_replay and volatility_forecast. Latent states and factors use kalman, linear_state, particle, regime, switching, pca, static_factor or dynamic_factor. Other keys are draw_diagnostics, shocks, dynamics, did, projection, network, transition, policy and policy_shifts. Select variables, shocks or groups in display order. Set panels to variable (default), shock, group, series or overlay. Optional shared_x and shared_y share ranges, requiring matching vertical units for shared_y. Optional annotations carry x, text and an optional variable. Text is plain Unicode and requires escaping by renderers.
/// @returns Publication labels, source, ordered panels with label, unit, x_range, y_range, series and annotations. Missing values remain null. Unknown selectors, incompatible units and malformed intervals fail.
/// @throws Error - Throws for unknown selectors, non-increasing coordinates, inconsistent bands, missing labels or incompatible shared axes.
/// @example
/// ```ts
/// const fit = econ.exhibit({
///   title: "Demand <supply> & policy", source: "Synthetic study, 2026", x_label: "Horizon",
///   x_unit: "quarters",
///   data: {
///     series: [
///       {
///         variable: "Output", unit: "percent", shock: "Demand",
///         x: [0, 1, 2, 3],
///         y: [-2, -1, null, 0.25],
///         band: {
///           kind: "confidence", level: 0.9,
///           lower: [-3, -2, null, -0.25],
///           upper: [-1, 0, null, 0.75]
///         }
///       },
///       {
///         variable: "Prices", unit: "percent", shock: "Demand",
///         x: [0, 1, 2, 3],
///         y: [1, 0.5, 0.25, 0.125],
///         band: {
///           kind: "confidence", level: 0.9,
///           lower: [0.75, 0.25, 0, 0],
///           upper: [1.25, 0.75, 0.5, 0.25]
///         }
///       }
///     ]
///   },
///   variables: ["Prices", "Output"],
///   shocks: ["Demand"], panels: "variable", shared_x: true, shared_y: true,
///   annotations: [{ variable: "Output", x: 1, text: "Policy <A> & B" }]
/// });
/// console.log(fit.panels);
/// ```
#[wasm_bindgen(js_name = exhibit, unchecked_return_type = "generated.econ.ExhibitFit")]
pub fn exhibit(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.ExhibitSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::exhibit(&specification(&spec)?).map_err(to_js_err)?)
}

/// Estimate regression exposures with coefficient bounds by minimizing half the sum of squared residuals.
/// @param spec - Supply finite observation rows x, response y, unique coefficient names and strictly interior initial coefficients. Include any constant column explicitly. Optional bounds give lower and upper limits per coefficient, with omitted sides unbounded. Bounds are closed for the fit. Choose method lbfgs (default), bfgs, active_set for a sequence of least-squares solves on free coefficients, simplex or scalar (one regressor and two finite bounds). Positive max_iterations defaults to 500. Limited-memory history defaults to eight pairs.
/// @returns Coefficients, fitted values, residuals, objective, analytic and projected gradients, iteration count, initial transformed coordinates, inverse transforms, derivatives and log Jacobian on the interior. Nonnegative lower_multipliers and upper_multipliers follow coefficient order. Stationarity subtracts the lower multipliers from the objective gradient and adds the upper multipliers.
/// @throws Error - Throws for inconsistent dimensions, invalid bounds, a singular design, failed stationarity or an exhausted iteration limit.
/// @example
/// ```ts
/// const fit = econ.boundedRegression({
///   x: [[1, 0], [0, 1], [1, 0], [0, 1]],
///   y: [2, -1, 4, 1],
///   names: ["beta", "alpha"],
///   initial: [0, 0.25],
///   bounds: [{ lower: -1, upper: 1 }, {}]
/// });
/// console.log(fit.coefficients);
/// ```
#[wasm_bindgen(js_name = boundedRegression, unchecked_return_type = "generated.econ.BoundedRegressionFit")]
pub fn bounded_regression(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.BoundedRegressionSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::bounded_regression(&specification(&spec)?).map_err(to_js_err)?)
}

/// Integrate raw and exponentially tilted forecast moments under correlated Gaussian shocks or independent unit uniforms.
/// @param spec - Supply law normal with mean and symmetric positive definite covariance or unit_uniform with a dimension. Each term has one integer power from 0 through 24 per coordinate and optional tilt coefficients multiplying coordinates in the exponent. Gaussian order must be 5, 7, 10, 15 or 20. Uniform order must be 2, 4, 8 or 16. Optional positive tolerance requests increasing orders from order until successive moment changes are within tolerance times the larger of one and the last magnitude.
/// @returns Ordered moment values, final quadrature order, total nodes evaluated and changes from the preceding order if adaptive.
/// @throws Error - Throws for invalid covariance or dimensions, unsupported order, excessive node counts or failure to meet the requested tolerance.
/// @example
/// ```ts
/// const fit = econ.expectation({
///   law: { normal: { mean: [0, 0], covariance: [[4, 1], [1, 1]] } },
///   terms: [{ powers: [1, 1] }, { powers: [4, 0] }], order: 5, tolerance: 1e-10
/// });
/// console.log(fit.values);
/// ```
#[wasm_bindgen(js_name = expectation, unchecked_return_type = "generated.econ.ExpectationFit")]
pub fn expectation(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.ExpectationSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::expectation(&specification(&spec)?).map_err(to_js_err)?)
}
