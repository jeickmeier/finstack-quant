//! Time-series, cross-sectional, neutralization, and weighting WASM transforms.

use crate::utils::input::{
    invalid_type, js_json_value, js_nullable_f64_matrix, js_nullable_f64_seq, js_string,
    js_string_seq, panel_spec_json,
};
use crate::utils::wire::js_parse;
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_features::{CrossSectionalOp, PairwiseOp, PanelTransformColumn, TimeSeriesOp};
use serde_json::Value;
use wasm_bindgen::JsCast as _;
use wasm_bindgen::prelude::*;

/// Transform a time-series panel column per entity.
///
/// `order` is lexicographic; temporal strings need a common timezone and fixed
/// precision. `window` spans rows including gaps; `min_periods <= window` counts
/// finite observations within it. `periods`, `half_life`, and EWMA `span` use
/// finite observation time. Aggregates can emit at missing current rows.
/// EWMA requires `span >= 1`; centered biased variance is used, with missing
/// initial volatility and zero volatility for constant series after two finite rows.
/// Rolling slope uses row positions and preserves missing-row gaps.
/// `drawdown` takes a level series. `rolling_sharpe` is a period feature
/// `(mean - risk_free) / sample_std` on returns, not the annualized
/// `analytics` Sharpe. Optional JSON `risk_free` defaults to `0.0` in the same
/// units as the return series.
///
/// `rolling_zscore` and `ewma_zscore` count the current value in their own mean
/// and deviation, so they cannot pass `(n - 1) / sqrt(n)` for `n` values (2.04
/// for 6) and `sqrt((1 - alpha) / alpha)` (1.58 at span 6).
/// `rolling_robust_zscore` measures from the window's median in median absolute
/// deviations and has no such cap; it is null when more than half of a varying
/// window holds one value.
///
/// # Errors
///
/// Rejects values that cannot be decoded into the declared arrays or JSON
/// parameters, unequal row counts, an unsupported `op`, malformed operation
/// parameters, non-finite arithmetic, or a result that cannot be serialized to JavaScript.
/// @param values - Numeric observations aligned with the key columns; null and non-finite inputs are missing.
/// @param entity - String entity identifiers grouping observations into independent time series.
/// @param order - Lexicographic order keys within each entity; temporal keys require a common timezone and fixed precision.
/// @param op - Snake_case TimeSeriesOp selector accepted by timeSeriesOpValues; parsed by the canonical Rust enum.
/// @param params - Optional operation parameters; omitted or undefined uses Rust defaults, explicit null fails, and unknown keys fail validation. `rolling_sharpe` accepts optional `risk_free` (default `0.0`) in the same units as the input return series, with no annualization.
/// @returns Transformed values aligned one-for-one with the input `values` rows.
#[wasm_bindgen(js_name = transformTimeseries, unchecked_return_type = "FeatureValue[]")]
pub fn transform_timeseries(
    #[wasm_bindgen(unchecked_param_type = "FeatureValue[]")] values: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string[]")] entity: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string[]")] order: JsValue,
    #[wasm_bindgen(unchecked_param_type = "TimeSeriesOp")] op: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "FeatureParams")] params: JsValue,
) -> Result<JsValue, JsValue> {
    let op: TimeSeriesOp = js_parse(&op, "op")?;
    let values = js_nullable_f64_seq(&values, "values")?;
    let entity = js_string_seq(&entity, "entity")?;
    let order = js_string_seq(&order, "order")?;
    let params = parse_params(params)?;
    let result = finstack_quant_features::transform_timeseries(
        &values,
        &entity,
        &order,
        op,
        params.as_ref(),
    )
    .map_err(to_js_err)?;
    to_js_value(&result)
}

/// Transform a cross-section per timestamp, optionally within subgroups.
///
/// `cap_weights` enforces final `0 < max_abs <= 1` with zero net and unit gross.
/// Each demeaned-signal side must support gross 0.5 at the cap; otherwise it
/// fails. Constant signals produce zero weights. Signed zeros always tie.
///
/// # Errors
///
/// Rejects values that cannot be decoded into the declared arrays or JSON
/// parameters, unequal `values`, `time_key`, and `groups` lengths, an
/// unsupported `op`, malformed operation parameters (including explicit `null`
/// `params`), non-finite arithmetic, or a result that cannot be serialized to
/// JavaScript.
/// @param values - Numeric observations aligned with time_key; null and non-finite inputs are missing.
/// @param timeKey - String partition keys; equal keys select the same cross-section.
/// @param op - Snake_case CrossSectionalOp selector accepted by crossSectionalOpValues; parsed by the canonical Rust enum.
/// @param params - Optional operation parameters; omitted or undefined uses Rust defaults, explicit null fails, and unknown keys fail validation.
/// @param groups - Optional nullable subgroup labels aligned with values; transforms run independently for each `(timeKey, group)` pair when provided.
/// @returns Transformed values aligned one-for-one with the input `values` rows.
#[wasm_bindgen(js_name = transformCrossSectional, unchecked_return_type = "FeatureValue[]")]
pub fn transform_cross_sectional(
    #[wasm_bindgen(unchecked_param_type = "FeatureValue[]")] values: JsValue,
    #[wasm_bindgen(js_name = "timeKey", unchecked_param_type = "string[]")] time_key: JsValue,
    #[wasm_bindgen(unchecked_param_type = "CrossSectionalOp")] op: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "FeatureParams")] params: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "string[] | null")] groups: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    let op: CrossSectionalOp = js_parse(&op, "op")?;
    let values = js_nullable_f64_seq(&values, "values")?;
    let time_key = js_string_seq(&time_key, "timeKey")?;
    let groups = groups
        .filter(|value| !value.is_null() && !value.is_undefined())
        .map(|value| js_string_seq(&value, "groups"))
        .transpose()?;
    let params = parse_params(params)?;
    let result = finstack_quant_features::transform_cross_sectional(
        &values,
        &time_key,
        op,
        params.as_ref(),
        groups.as_deref(),
    )
    .map_err(to_js_err)?;
    to_js_value(&result)
}

/// Average several aligned columns into one signal, row by row.
///
/// Each row gives `sum(w * x) / sum(|w|)` over the columns present on it, so
/// the others keep their proportions when one is missing. The columns should
/// share a scale: standardize raw measures first.
///
/// # Errors
///
/// Rejects values that cannot be decoded into the declared arrays or JSON
/// parameters (including explicit `null` `params`), an empty `columns`, unequal
/// column lengths, `weights` that do not match the columns or are all zero, a
/// `min_count` above the number of columns with a nonzero weight, or a result
/// that cannot be serialized to JavaScript.
/// @param columns - Numeric columns of equal length, in the order of `weights`; null and non-finite cells are missing.
/// @param params - Optional parameters: `weights` (one finite number per column, default 1 each; a negative weight flips the column's sign and zero ignores the column) and `min_count` (columns with a nonzero weight a row needs, default all). Omitted or undefined uses defaults and explicit null fails.
/// @returns Weighted average for each row, with null where fewer than `min_count` columns are present.
#[wasm_bindgen(js_name = combineColumns, unchecked_return_type = "FeatureValue[]")]
pub fn combine_columns(
    #[wasm_bindgen(unchecked_param_type = "FeatureValue[][]")] columns: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "FeatureParams")] params: JsValue,
) -> Result<JsValue, JsValue> {
    let columns = js_nullable_f64_matrix(&columns, "columns")?;
    let params = parse_params(params)?;
    let result =
        finstack_quant_features::combine_columns(&columns, params.as_ref()).map_err(to_js_err)?;
    to_js_value(&result)
}

/// Remove what exposures and groups explain, by least squares on each date.
///
/// Each `timeKey` is fitted on its own. `groups` gives every group present its
/// own level, so sector and duration are removed together. `weights` sets how
/// much each row counts in the fit; they are not positions. A date without a
/// usable row stays null. Under `output = "zscore"` the residuals are divided
/// by their population standard deviation on the date, and an exact linear fit
/// gives zeros.
///
/// # Errors
///
/// Rejects values that cannot be decoded into the declared arrays or JSON
/// parameters (including explicit `null` `params`), columns whose lengths
/// differ from `values`, a negative weight, a non-boolean `fit_intercept`, an
/// invalid `output`, `fit_intercept = false` with `output = "zscore"`, `groups`
/// or empty `exposures`, `weights` with `output = "zscore"`, a date with too few
/// usable rows for its terms, an exposure that is constant inside every group or
/// weights so far apart that the ratio of the smallest to the largest rounds to
/// zero (the error names the `timeKey`), a design with more than 16,000,000
/// entries (usable rows times fitted terms), an unrepresentable requested
/// output or a result that
/// cannot be serialized to JavaScript.
/// @param values - Numeric observations to neutralize; null and non-finite inputs are missing.
/// @param timeKey - Cross-sectional time key shared by values evaluated in the same slice.
/// @param exposures - Exposure columns, each aligned with `values`; a row with a missing exposure gives null.
/// @param params - Optional operation parameters (`fit_intercept` boolean, `output`: `"residual"` | `"zscore"`); omitted or undefined uses defaults and explicit null fails.
/// @param groups - Optional nullable group labels aligned with values, such as sectors; each group present on a date gets its own level.
/// @param weights - Optional nullable regression weights aligned with values, nonnegative and on any common scale; a zero or missing weight gives null for that row.
/// @returns Residuals aligned one-for-one with the input `values` rows.
#[wasm_bindgen(js_name = neutralize, unchecked_return_type = "FeatureValue[]")]
pub fn neutralize(
    #[wasm_bindgen(unchecked_param_type = "FeatureValue[]")] values: JsValue,
    #[wasm_bindgen(js_name = "timeKey", unchecked_param_type = "string[]")] time_key: JsValue,
    #[wasm_bindgen(unchecked_param_type = "FeatureValue[][]")] exposures: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "FeatureParams")] params: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "string[] | null")] groups: Option<JsValue>,
    #[wasm_bindgen(unchecked_optional_param_type = "FeatureValue[] | null")] weights: Option<
        JsValue,
    >,
) -> Result<JsValue, JsValue> {
    let given = |value: &JsValue| !value.is_null() && !value.is_undefined();
    let values = js_nullable_f64_seq(&values, "values")?;
    let time_key = js_string_seq(&time_key, "timeKey")?;
    let exposures = js_nullable_f64_matrix(&exposures, "exposures")?;
    let groups = groups
        .filter(given)
        .map(|value| js_string_seq(&value, "groups"))
        .transpose()?;
    let weights = weights
        .filter(given)
        .map(|value| js_nullable_f64_seq(&value, "weights"))
        .transpose()?;
    let params = parse_params(params)?;
    let result = finstack_quant_features::neutralize(
        &values,
        &time_key,
        &exposures,
        params.as_ref(),
        groups.as_deref(),
        weights.as_deref(),
    )
    .map_err(to_js_err)?;
    to_js_value(&result)
}

/// Transform two time-series panel columns per entity.
///
/// Rolling operations need at least two complete pairs in the trailing
/// `window` rows, including gaps. A missing current row can receive an estimate.
/// Sample covariance uses divisor n − 1 and gives zero for a constant side.
/// Beta is the slope of `values` on `other`, in response units per regressor
/// unit. A constant regressor gives null. A constant response with a varying
/// regressor gives zero.
///
/// `ewma_corr` weights pairs by age with `alpha = 2 / (span + 1)`, so a
/// RiskMetrics decay of 0.94 is `span` 32.3. It removes both means, which
/// RiskMetrics does not. A row with a missing side is skipped and stays null.
/// Both correlations give null for zero dispersion on either side, including
/// at EWMA span 1. Two pairs with positive dispersion on both sides give 1
/// or −1 once the minimum count is met. For a forecast use `econ.dcc`.
///
/// # Errors
///
/// Rejects values that cannot be decoded into the declared arrays or JSON
/// parameters, unequal row counts, an unsupported `op`, invalid parameters,
/// explicit counts outside the integer range 1 to 4,294,967,295, or a computed
/// statistic outside the representable range.
/// @param values - Primary numeric observations aligned with other and both key columns; null and non-finite inputs are missing.
/// @param other - Second numeric observation column; rolling windows retain only complete finite pairs.
/// @param entity - String entity identifiers grouping observations into independent time series.
/// @param order - Lexicographic order keys within each entity; temporal keys require a common timezone and fixed precision.
/// @param op - Snake_case PairwiseOp selector accepted by pairwiseOpValues; parsed by the canonical Rust enum.
/// @param params - Optional parameters. Rolling operations read `window` in entity rows (default 1) and `min_periods` in complete pairs (default `window`, and no larger). `ewma_corr` reads `span` in pairs (required, at least 1) and `min_periods` (default `span`, rounded up). Omitted or undefined uses defaults and explicit null fails.
/// @returns Transformed values aligned one-for-one with the input `values` rows.
#[wasm_bindgen(js_name = transformTimeseriesPairwise, unchecked_return_type = "FeatureValue[]")]
pub fn transform_timeseries_pairwise(
    #[wasm_bindgen(unchecked_param_type = "FeatureValue[]")] values: JsValue,
    #[wasm_bindgen(unchecked_param_type = "FeatureValue[]")] other: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string[]")] entity: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string[]")] order: JsValue,
    #[wasm_bindgen(unchecked_param_type = "PairwiseOp")] op: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "FeatureParams")] params: JsValue,
) -> Result<JsValue, JsValue> {
    let op: PairwiseOp = js_parse(&op, "op")?;
    let values = js_nullable_f64_seq(&values, "values")?;
    let other = js_nullable_f64_seq(&other, "other")?;
    let entity = js_string_seq(&entity, "entity")?;
    let order = js_string_seq(&order, "order")?;
    let params = parse_params(params)?;
    let result = finstack_quant_features::transform_timeseries_pairwise(
        &values,
        &other,
        &entity,
        &order,
        op,
        params.as_ref(),
    )
    .map_err(to_js_err)?;
    to_js_value(&result)
}

/// Read `{ name, values }` columns, whose values may be null or non-finite.
fn js_named_columns(value: &JsValue, label: &str) -> Result<Vec<PanelTransformColumn>, JsValue> {
    let columns = value
        .dyn_ref::<js_sys::Array>()
        .ok_or_else(|| invalid_type(label, "expected an array of { name, values } columns"))?;
    let column = |(at, item): (usize, JsValue)| {
        let label = format!("{label}[{at}]");
        let object = item
            .dyn_ref::<js_sys::Object>()
            .ok_or_else(|| invalid_type(&label, "expected a { name, values } column"))?;
        for key in js_sys::Object::keys(object).iter() {
            let key = js_string(&key, &label)?;
            if !matches!(key.as_str(), "name" | "values") {
                return Err(invalid_type(&label, &format!("unknown field `{key}`")));
            }
        }
        let field = |key: &str| js_sys::Reflect::get(object, &JsValue::from(key));
        Ok(PanelTransformColumn {
            name: js_string(&field("name")?, &format!("{label}.name"))?,
            values: js_nullable_f64_seq(&field("values")?, &format!("{label}.values"))?,
        })
    };
    columns.iter().enumerate().map(column).collect()
}

/// Fit a regression on named factors over a trailing window, entity by entity.
///
/// Each row gets the equal-weighted OLS fit of `values` on the factors over the
/// last `window` rows of its entity, using the complete rows among them;
/// `min_periods <= window` counts those. A window with fewer complete rows,
/// fewer rows than coefficients or collinear factors is null in every column.
/// An eligible window with more than 16,000,000 design entries (complete rows
/// times coefficients) fails the entire call. The betas
/// and `r_squared` are also given at a row whose own data are missing, as long
/// as its window can be fitted; `residual` is not.
///
/// For one factor, `rolling_beta` in `transformTimeseriesPairwise` gives the
/// same beta faster. For one series without gaps, `econ.rollingLinear` adds
/// standard errors.
///
/// # Errors
///
/// Rejects values that cannot be decoded into the declared arrays or JSON
/// parameters, unequal row counts, a factor name that is blank, repeated or
/// `values`, no factors with `fit_intercept = false`, malformed parameters, an
/// output that cannot be represented, or a result that cannot be serialized to
/// JavaScript.
/// @param values - Dependent observations, such as returns; null and non-finite inputs are missing.
/// @param factors - Named factor columns, each aligned with `values`.
/// @param entity - Entity identifiers; a window does not cross entities.
/// @param order - Lexicographic order keys within each entity; temporal keys require a common timezone and fixed precision.
/// @param params - Optional `window` in rows (default 1), `min_periods` in complete rows (default `window`) and `fit_intercept` (default true); omitted or undefined uses the defaults and explicit null fails.
/// @returns Columns aligned with `values`: `intercept` (unless `fit_intercept` is false), `beta_<name>` for each factor, `r_squared` (about zero without an intercept, null when the window's values do not vary, or without an intercept when they are all zero) and `residual`, the row's own value less its fitted value.
#[wasm_bindgen(js_name = rollingRegression, unchecked_return_type = "PanelTransformResult")]
pub fn rolling_regression(
    #[wasm_bindgen(unchecked_param_type = "FeatureValue[]")] values: JsValue,
    #[wasm_bindgen(unchecked_param_type = "PanelTransformColumn[]")] factors: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string[]")] entity: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string[]")] order: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "FeatureParams")] params: JsValue,
) -> Result<JsValue, JsValue> {
    let values = js_nullable_f64_seq(&values, "values")?;
    let factors = js_named_columns(&factors, "factors")?;
    let entity = js_string_seq(&entity, "entity")?;
    let order = js_string_seq(&order, "order")?;
    let params = parse_params(params)?;
    let result = finstack_quant_features::rolling_regression(
        &values,
        &factors,
        &entity,
        &order,
        params.as_ref(),
    )
    .map_err(to_js_err)?;
    to_js_value(&result)
}

/// Convert a signal to dollar-neutral inverse-risk-scaled weights per timestamp.
///
/// Finite rows become `raw = signal / vol`, then `centered = raw - mean(raw)`,
/// then `weight = centered / sum(|centered|)`. Exactly proportional pairs
/// emit zero. Ambiguous ratios are resolved from the original observations.
/// An exhausted precision budget or unrepresentable weight fails validation.
///
/// # Errors
///
/// Rejects inputs that cannot be decoded into the declared arrays, unequal
/// `values`, `time_key`, and `volatility` lengths, negative volatility, or a result that cannot be
/// serialized to JavaScript.
/// @param values - Numeric signal observations aligned with `timeKey` and `volatility`.
/// @param timeKey - Cross-sectional time key shared by values evaluated in the same slice.
/// @param volatility - Row-aligned nonnegative risk estimates in a common horizon and units, used as `signal / volatility`; negative estimates fail, while zero, missing, or non-finite values yield missing weights.
/// @returns Transformed values aligned one-for-one with the input `values` rows.
#[wasm_bindgen(js_name = riskScaledWeights, unchecked_return_type = "FeatureValue[]")]
pub fn risk_scaled_weights(
    #[wasm_bindgen(unchecked_param_type = "FeatureValue[]")] values: JsValue,
    #[wasm_bindgen(js_name = "timeKey", unchecked_param_type = "string[]")] time_key: JsValue,
    #[wasm_bindgen(unchecked_param_type = "FeatureValue[]")] volatility: JsValue,
) -> Result<JsValue, JsValue> {
    let values = js_nullable_f64_seq(&values, "values")?;
    let time_key = js_string_seq(&time_key, "timeKey")?;
    let volatility = js_nullable_f64_seq(&volatility, "volatility")?;
    let result = finstack_quant_features::risk_scaled_weights(&values, &time_key, &volatility)
        .map_err(to_js_err)?;
    to_js_value(&result)
}

/// Apply a JSON panel transform pipeline.
///
/// Operations run sequentially. Each op reads the previous column by default;
/// set `input` to `"values"` or an earlier operation name to select a source.
///
/// # Errors
///
/// Rejects malformed JSON or panel specifications, blank, reserved (`values`),
/// or duplicate operation names, unknown `input` columns, missing partition
/// columns, unequal row counts, malformed operation parameters, operations
/// that cannot be evaluated, non-finite arithmetic, or a result that cannot be serialized to JSON.
/// @param specJson - Canonical panel-transformation JSON. Each operation may set optional `input` (`undefined` default: previous column, or raw `values` for the first op).
/// @returns JSON with an ordered `columns` array of `{name, values}` entries. Missing observations (JSON null or native non-finite numbers) use null on the wire.
#[wasm_bindgen(js_name = transformPanelJson)]
pub fn transform_panel_json(
    #[wasm_bindgen(js_name = "specJson", unchecked_param_type = "JsonInput")] spec_json: JsValue,
) -> Result<String, JsValue> {
    let spec_json: &str = &panel_spec_json(&spec_json, "specJson")?;
    finstack_quant_features::transform_panel_json(spec_json).map_err(to_js_err)
}

fn parse_params(params: JsValue) -> Result<Option<Value>, JsValue> {
    if params.is_undefined() {
        return Ok(None);
    }
    if params.is_null() {
        return Err(to_js_err(finstack_quant_core::Error::Validation(
            "params must be an object or undefined, not null".to_string(),
        )));
    }
    js_json_value(&params, "params").map(Some)
}
