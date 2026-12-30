//! Data preparation, simulation, publication and reproducible studies.

use super::evaluation::keyed_result;
use super::input::specification;
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_econ as econ;
use wasm_bindgen::prelude::*;

/// Freeze labelled releases, audit missing observations and transform contiguous series separately for each entity.
/// @param spec - Supply one row per release with unique id, entity, integer period and two dates in days since 1970-01-01. Select peers and set inclusive limits origin for the period, data_cutoff for period_end and as_of for available. The latest eligible revision replaces the entire row, including gaps. Set frequency to positive periods per year. Positive lag and lead default to one period. Give each column its original unit and one values array tagged float, integer or boolean in release order. Use null for gaps or false in the optional present mask. Integer magnitudes must not exceed 2^53−1. Use select for column order or omit for lexical order. Optional column metadata includes rename, description and nonnegative hp_lambda for separate two-sided HP components. Set missing to keep (default), interpolate, group_mean or a factors object with positive rank below the selected column count. Repair runs within each entity before transformation. Column code 1 keeps levels (default), 2–3 difference levels once or twice, 4 takes logs, 5–6 difference logs once or twice and 7 differences decimal growth rates. Codes 4–7 require positive levels. Gaps restart the transformation. Set common_sample to true to remove incomplete rows from the dense view only. Use Int32Array for dense integer values or Float64Array for dense float values. Use ordinary arrays for explicit nulls.
/// @returns Calendar of levels and exact shifts, transformed matrix with aligned nulls, row labels, column summaries, cell repairs, inverse paths, group and balance diagnostics, optional dense rows and historical components. Each usable cell dates the latest required release. Zero-based retained indices address the calendar, while source_rows maps calendar rows to original inputs.
/// @throws TypeError - Pass `spec` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws for inconsistent column lengths, invalid releases, duplicate labels, an unsupported frequency or an undefined transformation.
/// @see McCracken and Ng (2016). FRED-MD: A Monthly Database for Macroeconomic Research. https://doi.org/10.1080/07350015.2015.1086655
/// @see Hodrick and Prescott (1997). Postwar U.S. Business Cycles: An Empirical Investigation. https://business.columbia.edu/faculty/research/postwar-us-business-cycles-empirical-investigation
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
/// @param fit - Full `prepareSample` result in calendar order including incomplete rows. Select an as-of vintage and check `usable[row][column]` and `uses_future` before treating a transformed value as known at a decision date.
/// @returns The full grid before common-sample deletion with release IDs, periods, source row indices and nullable transformed columns. `available` dates the source observation only. Use `fit.retained` for estimation rows.
/// @throws TypeError - Pass `fit` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws for malformed fits, duplicate column names or inconsistent row counts.
#[wasm_bindgen(js_name = preparedTable, unchecked_return_type = "TableEnvelope")]
pub fn prepared_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.PreparationFit")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::prepared_table)
}

/// Invert dated stationarity transformations using per-series level anchors.
/// @param spec - Supply one nonempty path per variable, entity and uninterrupted spell. Keep the original unit and code (1 through 7) fixed for each variable across entities. Set first to the first transformed period. Give consecutive finite transformed values and the original level anchors immediately preceding first, oldest first. Codes 1 and 4 need zero anchors, 2 and 5 one, and 3, 6 and 7 two. Code 7 uses changes in decimal growth rates. Append forecasts in transformed units. Output periods for one variable and entity must be disjoint.
/// @returns Restored paths in request order with original names, entities, units, consecutive periods and recursively recovered levels. Anchor observations are excluded.
/// @throws TypeError - Pass `spec` as a plain object. Arrays and JSON strings are rejected.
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
/// @param spec - Supply model with a kind and a response label for scalar outcomes. For linear and logit supply fit, the original flat row-major x excluding the implicit constant, y and any original positive linear weights. Robust and quantile also take fit. These four models accept new flat rows in predict in the original slope order. Count, censored and choice rerun the original spec. Set robust for HC0 count covariance. For iv supply spec, y, flat controls, treatment and flat instruments. For fixed_effects use spec, flat x and y. Use the original panel order before pruning. ARDL takes spec, flat x, nullable y, integer quarter periods and optional predict with history, drivers and end. SARIMA uses spec including its level. Kalman and linear_state take spec, measurement names and states with fixed observation loadings. Kalman needs nullable date-major y. Omit observation_path for linear_state. Regime and pca take fit for point estimates. Use arima with fit for level forecasts or garch with fit and forecast for variance in squared return units. VAR takes fit and original flat x, with optional replacement history of exactly the last lag block in chronological order. BVAR needs fit and at least two retained draws to change marginal predictive coverage from 80%. Fields in scope override options individually. Set level in (0, 1). Linear, iv, fixed_effects and sarima default to their supplied level. Stored bootstrap percentiles require the original pointwise level. Other micro models default to 90%, BVAR to 80% and remaining models to 68%. Optional terms permute all labels. Presentation digits range from 0 to 15 (default four). Set simultaneous for separate Bonferroni adjustments within each table where supported. It defaults off, as do replication details and the diagnostic log.
/// @returns Full precision coefficients and predictions, retained sample and design when available, fit criteria, uncertainty conventions and diagnostics. CSV retains numerical precision. Text, HTML and LaTeX use presentation digits. For state models `n_obs` counts calendar dates including gaps. Linear state `fitted` uses full-sample smoothing without measurement shocks. Basic Kalman reports omit fitted signals. Numeric nulls become empty CSV fields. CSV preserves the original text labels.
/// @throws TypeError - Pass `spec` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws for mismatched sample data, incorrect prediction dimensions, incompatible fits or invalid reporting options.
/// @see Dunn (1961). Multiple Comparisons among Means. https://doi.org/10.1080/01621459.1961.10482090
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
/// @param fit - Complete `report` result with equation and term labels in display order, including terms with unavailable inference.
/// @returns One row per equation and term. Estimates retain full precision. Standard errors, tests and bounds can be null. Coverage `level`, `band` and `simultaneous` repeat on each row.
/// @throws TypeError - Pass `fit` as a plain object. Arrays and JSON strings are rejected.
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
/// @throws TypeError - Pass `fit` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws for malformed reports, invalid coverage or inconsistent forecast steps or equation order.
#[wasm_bindgen(js_name = reportPredictionTable, unchecked_return_type = "TableEnvelope")]
pub fn report_prediction_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.ReportFit")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::ReportFit::to_prediction_table)
}

/// Check a matrix spectrum and optionally solve, invert or factor it under explicit numerical policies.
/// @param spec - Supply a finite nonempty rectangular matrix with rows for equations and columns for unknowns. Each row and rhs may be a number array or Float64Array. Rank counts singular values strictly above relative_cutoff times the largest. Supply a fraction in (0, 1). The default and minimum effective fraction is machine epsilon times the larger dimension. Supplying rhs with one finite value per row requests a solve on the original full-rank square matrix. Omit inverse and cholesky to skip them. For inverse choose strict (full-rank square), pseudo (also rectangular) or a ridge object with a positive ridge field for a square matrix. For symmetric square inputs choose cholesky strict (positive definite), pivoted (positive semidefinite) or a jitter object with a positive jitter field. Each shift adds to the diagonal in matrix units only for its requested operation.
/// @returns Original singular values, rank, effective cutoff and condition (null at rank loss), requested solution, inverse and Cholesky rows, zero-based pivot order, residuals, explicit ridge and jitter, and reserved workspace bytes. A singular identifying equation fails even when a robust inverse or factor was requested.
/// @throws TypeError - Pass `spec` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws for invalid dimensions, nonfinite values, nonpositive shifts, a singular identifying matrix a failed factorization or a residual above 1e-8 relative to the largest target magnitude (absolute for a zero target).
/// @see Golub and Reinsch (1970). Singular value decomposition and least squares solutions. https://doi.org/10.1007/BF02163027
/// @see Penrose (1955). A generalized inverse for matrices. https://doi.org/10.1017/S0305004100030401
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
/// @param spec - Set sample to a generateSample request with a seeded source, a decimal unsigned 64-bit seed and the first zero-based replicate. Set replications to a positive count and chunk_size to the number scheduled together, from one through replications. Chunk boundaries do not change the streams. Use canonical unsigned decimal seed strings such as `"0"` or `"42"` without signs or leading zeros.
/// @returns Seed, failed count and ordered outcomes, each with its index and either a simulated sample or a draw-specific computation error. Invalid inputs abort the entire batch.
/// @throws TypeError - Pass `spec` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws for invalid designs or controls, fixed innovations, replicate indices outside the unsigned 32-bit range or excessive batch sizes.
/// @see O’Neill (2014). PCG: A Family of Simple Fast Space-Efficient Statistically Good Algorithms for Random Number Generation. https://pcg-random.org/pdf/hmc-cs-2014-0905.pdf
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
/// @param spec - Supply design with family and parameters. Set observations to the positive retained row count and burn_in to the number of discarded initial rows (default zero). Families cross, propensity, panel and staggered require zero burn-in. Other families are hac, time, vector, factors, multivariate_garch, policy_effects and structural. Use source kind fixed for a finite standard-normal innovation row per simulated row including burn-in, in the design’s driver order. For kind seeded use an unsigned 64-bit decimal seed string such as "0" or "42" without signs or leading zeros, and a zero-based unsigned 32-bit replicate. The optional boolean mask has one row per retained observation and one column per output. A false flag hides a value without changing subsequent draws. Selection and quarterly aggregation can still create gaps.
/// @returns Ordered names, observed rows with missing entries, full innovation rows, burn-in count, optional seed and replicate, and named numerical truth vectors including latent paths before masking or burn-in removal.
/// @throws TypeError - Pass `spec` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws for invalid model parameters, inconsistent innovation or mask dimensions, unsafe sizes or an invalid seed.
/// @see O’Neill (2014). PCG: A Family of Simple Fast Space-Efficient Statistically Good Algorithms for Random Number Generation. https://pcg-random.org/pdf/hmc-cs-2014-0905.pdf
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
/// @param spec - Pass an empty object for the catalogue or a case-sensitive key to inspect one entry. To load data supply key, exact vintage and file with bytes, sha256 (lowercase hexadecimal digest of those exact bytes), source, licence, permitted_uses and synthetic flag. Use unquoted UTF-8 CSV up to 16 MiB with key and vintage before the axes and measurements on each row. Blank numeric cells preserve permitted gaps. Supply bytes as Uint8Array or an array of integers from 0 to 255. For FRED and PWT supply variables in header order with distinct case-sensitive labels, units and transformation strings. FRED requires eligible series, code "1" through "7" and agency BEA, BLS, Census, DOL, FRB, Treasury or FHFA. Omit agency for PWT. Omit variables for fixed layouts. Transformation codes are recorded without transforming the observations. Use headings of 1–128 UTF-8 bytes without surrounding whitespace, control characters, commas or double quotes.
/// @returns Matching catalogue entries and optional data with row axes, row-major values, provenance and a verified checksum. A true reference_match requires nonsynthetic bytes matching an independent catalogue checksum, available only for Nile and Stackloss. Catalogue inclusion conveys no redistribution rights.
/// @throws TypeError - Pass `spec` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws for an unknown vintage, invalid metadata, missing permissions information, malformed rows or a checksum mismatch.
/// @see McCracken and Ng (2016). FRED-MD: A Monthly Database for Macroeconomic Research. https://doi.org/10.1080/07350015.2015.1086655
/// @see McCracken and Ng (2020). FRED-QD: A Quarterly Database for Macroeconomic Research. https://doi.org/10.3386/w26872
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
/// @param spec - Supply method or fit, or just explicit keys or data credits. Use linear, kpss, adf, unit_root, engle_granger, johansen, identify or steady_state as the method string or as the single key mapping to a fitted result in fit. A fit contributes option metadata without rerunning estimation. Append case-sensitive publication keys and plain-text data credits in order. Supply at most 512 keys and credits combined, each a nonblank line of at most 2048 UTF-8 bytes without control characters. Choose format aea (default), bibtex, html or latex.
/// @returns Recognized keys in first-use order, bibliographic entries, rendered text, distinct unknown keys, recorded choices, data credits and applicable critical-value provenance. Unknown keys are omitted from the rendered text and listed in unknown.
/// @throws TypeError - Pass `spec` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws for empty requests, conflicting method and fit selectors, malformed keys or invalid model metadata.
/// @see Example method from Golub and Reinsch (1970). Singular Value Decomposition and Least Squares Solutions. https://doi.org/10.1007/BF02163027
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
/// @param spec - Select one operation by key. For pack supply a name and 1–256 entries in directory order, each with a unique key and an input tagged regression, logit, robust, quantile, pca, arima, ardl, kalman, garch, data, series, posterior, structural, generator or report. Store training observations in estimation order and predictions in original units. Set compress for zlib per record (default off). Optional sources contribute names and hashes only. Other operations require complete bytes as integers from 0 through 255 and the exact engine version used for packing. Limit archives and total expanded records to 16 MiB each. For read omit keys for all records, pass distinct keys in return order or an empty list for inspection only. For compare supply other archive bytes and set timestamps to include time labels (default off). For verify provide available entries and sources. Omitted inputs are reported as missing. Files remain host-owned.
/// @returns Reference manifest, all directory keys, JSON and TOML manifests and replication examples. Only pack fills bytes and only read fills records. Compare and verify can succeed with discrepancies. Check both missing and differences.
/// @throws TypeError - Pass `spec` as a plain object. Arrays and JSON strings are rejected.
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
/// @param spec - Supply title, source, x_label, x_unit and data. Use series rows with variable, unit, optional shock and group, strictly increasing x, nullable y and an optional band containing kind, level and paired nullable lower and upper endpoints. Use confidence, prediction, credible or simultaneous bands with level in (0, 1), or sensitivity without a level. Endpoints must both be null at a gap. Optional x_labels give one distinct category per coordinate. Shared category axes must match. A requested level must match every selected band. For model-derived coordinates supply one data key with its complete fit and any required units, labels and view. Regression keys include linear, iv, fixed_effects, logit, count, robust, quantile, choice, censored and rolling. Time series support ardl, ardl_prediction, ardl_simulation, ardl_bounds, arima, sarima, var, bvar, bayesian_var, tvp_var, conditional_var, correlogram, spectrum, transfer, filter_response, hp, seasonal, revision, decomposition, garch, risk_replay and volatility_forecast. Latent states and factors use kalman, linear_state, particle, regime, switching, pca, static_factor or dynamic_factor. Other keys are draw_diagnostics, shocks, dynamics, did, projection, network, transition, policy and policy_shifts. Select variables, shocks or groups in display order. Set panels to variable (default), shock, group, series or overlay. Optional shared_x and shared_y share ranges, requiring matching vertical units for shared_y. Annotations carry text and x within the displayed range. Omit variable to annotate every panel. Text is plain Unicode and requires escaping by renderers.
/// @returns Publication labels, source, ordered panels with label, unit, x_range, y_range, series and annotations. Missing values remain null and stored limits retain their original coverage.
/// @throws TypeError - Pass `spec` as a plain object. Arrays and JSON strings are rejected.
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
/// @param spec - Supply x as finite observation rows with independent columns and at least one row per coefficient. Include any intercept as a column of ones. Give one finite y per row. In column order supply unique nonblank names, initial coefficients in response units per predictor unit and optional bounds with lower and upper in the same units. Omit either side for no limit. Start strictly inside each interval. Final estimates may reach either endpoint. Choose method lbfgs (default, up to eight history pairs), bfgs, active_set (least squares on free coefficients), simplex or scalar (one regressor and two finite bounds). Positive max_iterations defaults to 500.
/// @returns Coefficients, fitted values, residuals, objective, analytic and projected gradients, iteration count, initial transformed coordinates, inverse transforms, derivatives and log Jacobian on the interior. Nonnegative lower_multipliers and upper_multipliers follow coefficient order. Stationarity subtracts the lower multipliers from the objective gradient and adds the upper multipliers.
/// @throws TypeError - Pass `spec` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws for inconsistent dimensions, invalid bounds, a singular design, failed stationarity or an exhausted iteration limit.
/// @see Nocedal and Wright (2006). Numerical Optimization. https://doi.org/10.1007/978-0-387-40065-5
/// @see Nelder and Mead (1965). A Simplex Method for Function Minimization. https://doi.org/10.1093/comjnl/7.4.308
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
/// @param spec - Specify 1 to 19 coordinates. Set law to normal with a finite mean vector and matching symmetric positive definite covariance, or unit_uniform with a dimension for independent draws on [0, 1]. Supply at least one term with one integer power from 0 through 24 per coordinate. Optional tilt gives one finite loading per coordinate. The integrand multiplies the monomial by the exponential of the dot product of tilt and the draw. Choose order 5, 7, 10, 15 or 20 for normal shocks and 2, 4, 8 or 16 for uniforms. Each grid is limited to one million joint nodes. Omit tolerance for a single grid. A finite positive tolerance requires a higher available order. Refinement stops when every absolute change is within tolerance times the larger of one and the new estimate magnitude.
/// @returns Ordered moment values, final quadrature order, total nodes evaluated and absolute changes from the preceding order if adaptive. Changes measure grid agreement without guaranteeing an error bound.
/// @throws TypeError - Pass `spec` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws for invalid covariance or dimensions, unsupported order, excessive node counts or failure to meet the requested tolerance.
/// @see Golub and Welsch (1969). Calculation of Gauss Quadrature Rules. https://doi.org/10.1090/S0025-5718-69-99647-1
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
