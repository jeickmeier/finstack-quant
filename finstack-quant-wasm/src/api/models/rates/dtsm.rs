//! WASM bindings for dynamic term-structure models: Diebold-Li dynamic
//! Nelson-Siegel and yield-curve PCA.
//!
//! Mirrors `finstack-quant-py/src/bindings/models/rates/dtsm.rs`. The result
//! types `FactorTimeSeries`, `YieldForecast` and `YieldPcaView` cross the
//! boundary as plain objects in their canonical serde form.

use crate::utils::input::{
    js_f64, js_f64_matrix, js_f64_seq, js_opt_string_seq, js_string, js_uint,
};
use crate::utils::{parse_iso_date, to_js_err, to_js_value};
use finstack_quant_core::Error;
use finstack_quant_core::math::linalg::rows_of;
use finstack_quant_models::rates::dtsm::{DieboldLi, YieldPanel, YieldPca};
use wasm_bindgen::prelude::*;

/// Evaluate the static Nelson-Siegel (1987) yield curve for one factor triple.
///
/// This is the Diebold-Li cross-sectional equation for a single date:
/// `y(tau) = b1 + b2 * s(tau) + b3 * (s(tau) - exp(-lambda * tau))` with
/// `s(tau) = (1 - exp(-lambda * tau)) / (lambda * tau)`. Returns one yield per
/// tenor, in decimal units and in input order.
/// @param lambda - Exponential decay parameter for tenors in years; must be finite and greater than zero (0.7308 is the years-equivalent of Diebold-Li's 0.0609 months value).
/// @param factors - Nelson-Siegel `[level, slope, curvature]` (beta1, beta2, beta3) in decimal
/// yield units such as `[0.06, -0.02, 0.01]`; exactly three numbers.
/// @param tenors - Maturities in years, each finite and non-negative; output order matches this array.
/// @returns One decimal yield per tenor, in the same order as `tenors`.
///
/// # Errors
///
/// Throws a `TypeError` (`kind: "invalid_type"`) if `factors` or `tenors` is
/// not an array of numbers, and a `FinstackError` (`kind: "validation"`) if
/// `factors` does not hold exactly three entries, `lambda` is non-finite or
/// non-positive, any factor loading is non-finite, or any tenor is non-finite
/// or negative.
///
/// @example
/// ```typescript
/// import init, { models } from "finstack-quant-wasm";
/// await init();
/// const yields = models.rates.dtsm.nelsonSiegelYields(
///   0.7308, [0.03, -0.01, 0.005], [1, 5, 10]
/// );
/// ```
#[wasm_bindgen(js_name = nelsonSiegelYields)]
pub fn nelson_siegel_yields(
    #[wasm_bindgen(unchecked_param_type = "number")] lambda: JsValue,
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] factors: JsValue,
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] tenors: JsValue,
) -> Result<Box<[f64]>, JsValue> {
    let lambda = js_f64(&lambda, "lambda")?;
    let factors = js_f64_seq(&factors, "factors")?;
    let tenors = js_f64_seq(&tenors, "tenors")?;
    // Shape conversion to the Rust `[f64; 3]`, as PyO3 does for Python.
    let factors = <[f64; 3]>::try_from(factors.as_slice()).map_err(|_| {
        to_js_err(Error::Validation(format!(
            "factors must hold exactly 3 entries [level, slope, curvature], got {}",
            factors.len()
        )))
    })?;
    finstack_quant_models::rates::dtsm::nelson_siegel_yields(lambda, factors, &tenors)
        .map(Vec::into_boxed_slice)
        .map_err(to_js_err)
}

/// A panel of yield observations: one row per date, one column per tenor.
///
/// @example
/// ```typescript
/// import init, { models } from "finstack-quant-wasm";
/// await init();
/// const panel = new models.rates.dtsm.YieldPanel(
///   [1, 5, 10],
///   [[0.03, 0.035, 0.04], [0.031, 0.036, 0.04], [0.029, 0.034, 0.041]],
///   ["2025-01-31", "2025-02-28", "2025-03-31"],
/// );
/// console.log(panel.numDates, panel.numTenors, panel.yieldChanges());
/// panel.free();
/// ```
#[wasm_bindgen(js_name = YieldPanel)]
pub struct JsYieldPanel {
    pub(crate) inner: YieldPanel,
}

json_round_trip!(JsYieldPanel, YieldPanel);

wasm_getters!(JsYieldPanel, YieldPanel |s| {
    /// Maturities in years, one per column.
    tenors -> Box<[f64]> = s.inner.tenors().into();
    /// Observation dates as ISO-8601 strings, or `undefined` when the panel has none.
    dates -> Option<Vec<String>> = s
        .inner
        .dates()
        .map(|dates| dates.iter().map(ToString::to_string).collect());
    /// Yields as nested rows: one `number[]` per date.
    yields returns "number[][]" -> Result<JsValue, JsValue> = to_js_value(&rows_of(s.inner.yields()));
    /// Number of observation dates (rows).
    num_dates as numDates -> usize = s.inner.num_dates();
    /// Number of tenors (columns).
    num_tenors as numTenors -> usize = s.inner.num_tenors();
});

#[wasm_bindgen(js_class = YieldPanel)]
impl JsYieldPanel {
    /// Panel from tenors and yield rows.
    /// @param tenors - Maturities in years, strictly increasing and positive, one per column.
    /// @param yields - Yields as nested rows: one `number[]` per date, each with one decimal yield per tenor.
    /// @param dates - Optional observation dates as strictly increasing ISO-8601 strings, one per row.
    ///
    /// # Errors
    ///
    /// Throws a `validation` error if the rows are ragged, the dimensions do
    /// not match, a value is non-finite, or dates fail to parse or increase strictly.
    #[wasm_bindgen(constructor)]
    pub fn new(
        #[wasm_bindgen(unchecked_param_type = "NumericArray")] tenors: JsValue,
        #[wasm_bindgen(unchecked_param_type = "NumericArray[]")] yields: JsValue,
        #[wasm_bindgen(unchecked_optional_param_type = "string[]")] dates: Option<JsValue>,
    ) -> Result<JsYieldPanel, JsValue> {
        let tenors = js_f64_seq(&tenors, "tenors")?;
        let yields = js_f64_matrix(&yields, "yields")?;
        let dates = js_opt_string_seq(dates.as_ref(), "dates")?
            .map(|dates| {
                dates
                    .iter()
                    .map(|date| parse_iso_date(date))
                    .collect::<Result<Vec<_>, _>>()
            })
            .transpose()?;
        YieldPanel::from_rows(tenors, yields, dates)
            .map(|inner| Self { inner })
            .map_err(to_js_err)
    }

    /// First differences of the yields across dates.
    /// @returns Nested rows with `numDates - 1` rows of per-tenor yield changes.
    ///
    /// # Errors
    ///
    /// Throws a computation error if a difference overflows or a validation error if rows cannot be converted.
    #[wasm_bindgen(js_name = yieldChanges, unchecked_return_type = "number[][]")]
    pub fn yield_changes(&self) -> Result<JsValue, JsValue> {
        to_js_value(&rows_of(&self.inner.yield_changes().map_err(to_js_err)?))
    }
}

/// Diebold-Li (2006) dynamic Nelson-Siegel model with VAR(1) factor dynamics.
///
/// @example
/// ```typescript
/// import init, { models } from "finstack-quant-wasm";
/// await init();
/// const model = new models.rates.dtsm.DieboldLi(0.7308);
/// console.log(model.lambda, model.factors === undefined);
/// model.free();
/// ```
#[wasm_bindgen(js_name = DieboldLi)]
pub struct JsDieboldLi {
    pub(crate) inner: DieboldLi,
}

json_round_trip!(JsDieboldLi, DieboldLi);

wasm_getters!(JsDieboldLi, DieboldLi |s| {
    /// Exponential decay parameter (Python `lambda_`).
    lambda -> f64 = s.inner.lambda();
    /// Tenors in years of the fitted panel (empty before factor extraction).
    tenors -> Box<[f64]> = s.inner.tenors().into();
    /// VAR(1) transition matrix as 3 by 3 nested rows, or `undefined` before `fitVar`.
    phi returns "number[][] | undefined" -> Result<JsValue, JsValue> = match s.inner.phi() {
        Some(phi) => to_js_value(&rows_of(phi)),
        None => Ok(JsValue::UNDEFINED),
    };
    /// Extracted level, slope and curvature factors, or `undefined` before extraction.
    /// A constant tenor has a null R-squared and makes the overall mean null.
    factors returns "generated.models.FactorTimeSeries | undefined" -> Result<JsValue, JsValue> = match s.inner.factors() {
        Some(factors) => to_js_value(factors),
        None => Ok(JsValue::UNDEFINED),
    };
    /// One-step VAR intercept in decimal yield units, ordered level, slope, curvature, or `undefined` before fitting.
    intercept -> Option<Box<[f64]>> = s.inner.intercept().map(|v| v.as_slice().into());
    /// Stationary factor mean in decimal yield units solving (I − Phi) mean = intercept, or `undefined` before fitting.
    /// @throws A `computation` error if the mean is unrepresentable.
    long_run_mean as longRunMean -> Result<Option<Box<[f64]>>, JsValue> = Ok(s.inner.long_run_mean()
        .map_err(to_js_err)?.map(|v| v.as_slice().into()));
    /// One-step innovation covariance in squared decimal yields as three nested rows, or `undefined` before fitting.
    /// @throws A `computation` error if the covariance cannot be represented.
    q_cov as qCov returns "number[][] | undefined" -> Result<JsValue, JsValue> = match s.inner.q_cov().map_err(to_js_err)? {
        Some(q_cov) => to_js_value(&rows_of(&q_cov)),
        None => Ok(JsValue::UNDEFINED),
    };
});

#[wasm_bindgen(js_class = DieboldLi)]
impl JsDieboldLi {
    /// Unfitted model with a decay parameter.
    /// @param lambda - Finite positive exponential decay in inverse maturity years.
    ///
    /// # Errors
    ///
    /// Throws a `validation` error if `lambda` is not positive and finite.
    #[wasm_bindgen(constructor)]
    pub fn new(
        #[wasm_bindgen(unchecked_param_type = "number")] lambda: JsValue,
    ) -> Result<JsDieboldLi, JsValue> {
        DieboldLi::new(js_f64(&lambda, "lambda")?)
            .map(|inner| Self { inner })
            .map_err(to_js_err)
    }

    /// Nelson-Siegel loading matrix for the fitted tenors.
    /// @returns Nested rows, one per tenor, each `[level, slope, curvature]` loading.
    ///
    /// # Errors
    ///
    /// Throws a computation error if a difference overflows or a validation error if rows cannot be converted.
    #[wasm_bindgen(js_name = loadingMatrix, unchecked_return_type = "number[][]")]
    pub fn loading_matrix(&self) -> Result<JsValue, JsValue> {
        to_js_value(&rows_of(&self.inner.loading_matrix()))
    }

    /// Extract the factor time series by cross-sectional OLS on each date.
    /// @param panel - `YieldPanel` handle of observed yields.
    /// @returns A new model carrying the extracted factors.
    ///
    /// # Errors
    ///
    /// Throws a `validation` error for fewer than three tenors or a rank-deficient design
    /// and a `computation` error if the decomposition fails.
    #[wasm_bindgen(js_name = extractFactors)]
    pub fn extract_factors(&self, panel: &JsYieldPanel) -> Result<JsDieboldLi, JsValue> {
        self.inner
            .clone()
            .extract_factors(&panel.inner)
            .map(|inner| Self { inner })
            .map_err(to_js_err)
    }

    /// Fit the VAR(1) dynamics of the extracted factors.
    /// @param cadence - Use indexed for equal undated steps, daily, weekly, monthly, quarterly, semi_annual or annual for Gregorian slots, or business:calendar-id for trading dates.
    /// @returns A new stable model with `phi`, `intercept` and an innovation root.
    ///
    /// # Errors
    ///
    /// Throws a `validation` error for missing factors, fewer than six observations,
    /// deficient rank or an unstable transition, and a `computation` error for
    /// decomposition or numerical range failures.
    #[wasm_bindgen(js_name = fitVar)]
    pub fn fit_var(
        &self,
        #[wasm_bindgen(unchecked_param_type = "string")] cadence: JsValue,
    ) -> Result<JsDieboldLi, JsValue> {
        self.inner
            .clone()
            .fit_var(&js_string(&cadence, "cadence")?)
            .map(|inner| Self { inner })
            .map_err(to_js_err)
    }

    /// Extract the factors and fit their VAR(1) dynamics in one call.
    /// @param panel - At least six successive observations at three or more tenors.
    /// @param cadence - Use indexed for equal undated steps, daily, weekly, monthly, quarterly, semi_annual or annual for Gregorian slots, or business:calendar-id for trading dates.
    /// @returns A new fully fitted model with a strictly stable transition.
    ///
    /// # Errors
    ///
    /// Throws a `validation` error for insufficient data, rank deficiency or instability
    /// and a `computation` error for decomposition or numerical range failures.
    pub fn fit(
        &self,
        panel: &JsYieldPanel,
        #[wasm_bindgen(unchecked_param_type = "string")] cadence: JsValue,
    ) -> Result<JsDieboldLi, JsValue> {
        self.inner
            .clone()
            .fit(&panel.inner, &js_string(&cadence, "cadence")?)
            .map(|inner| Self { inner })
            .map_err(to_js_err)
    }

    /// Forecast the yield curve a number of periods ahead.
    /// @param horizon - Forecast horizon from 1 to 4294967295 observation periods.
    /// @returns The `YieldForecast` object (`horizon`, `yields`, `tenors`, `factors`, `lower_95`, `upper_95`).
    ///
    /// # Errors
    ///
    /// Throws a `TypeError` for a noninteger or out-of-range unsigned input,
    /// a `validation` error for an unfitted model or a zero horizon, and a
    /// `computation` error for an unrepresentable forecast or interval.
    #[wasm_bindgen(unchecked_return_type = "generated.models.YieldForecast")]
    pub fn forecast(
        &self,
        #[wasm_bindgen(unchecked_param_type = "number")] horizon: JsValue,
    ) -> Result<JsValue, JsValue> {
        let forecast = self
            .inner
            .forecast(js_uint(&horizon, "horizon")?)
            .map_err(to_js_err)?;
        to_js_value(&forecast)
    }
}

/// Principal-component analysis of yield-curve changes.
/// Each loading's largest absolute entry is positive, with the first tenor
/// breaking exact ties. A positive shock on one axis raises that yield.
/// A shockable direction has a score norm strictly above machine epsilon times
/// the larger matrix dimension times the leading score norm. All score norms
/// contribute to the variance denominator.
///
/// @example
/// ```typescript
/// import init, { models } from "finstack-quant-wasm";
/// await init();
/// const changes = [
///   [0.001, 0.0012, 0.0011], [-0.0005, -0.0004, -0.0006], [0.0008, 0.0005, 0.0002],
///   [-0.001, -0.0007, -0.0003], [0.0002, 0.0004, 0.0007],
/// ];
/// const pca = models.rates.dtsm.YieldPca.fitYieldChanges(changes, [1.0, 2.0, 5.0], "indexed");
/// console.log(pca.varianceExplained, pca.scenario([1]));
/// pca.free();
/// ```
#[wasm_bindgen(js_name = YieldPca)]
pub struct JsYieldPca {
    pub(crate) inner: YieldPca,
}

json_round_trip!(JsYieldPca, YieldPca);

wasm_getters!(JsYieldPca, YieldPca |s| {
    /// Number of numerically resolved loading axes. At most `m - 1` axes carry variance for `m` yield-change rows.
    num_components as numComponents -> usize = s.inner.num_components();
    /// Eigenvalues of the covariance of yield changes, largest first.
    /// @throws When an absolute variance lies outside binary64 range.
    eigenvalues -> Result<Box<[f64]>, JsValue> = s.inner.eigenvalues().map(Vec::into_boxed_slice).map_err(to_js_err);
    /// Loadings as nested rows: one row per tenor, one column per component.
    loadings returns "number[][]" -> Result<JsValue, JsValue> = to_js_value(&rows_of(s.inner.loadings()));
    /// Scores as nested rows: one row per date, one column per component.
    /// @throws When an absolute score lies outside binary64 range.
    scores returns "number[][]" -> Result<JsValue, JsValue> = to_js_value(&rows_of(&s.inner.scores().map_err(to_js_err)?));
    /// Tenors in years, one per loading row.
    tenors -> Box<[f64]> = s.inner.tenors().into();
    /// Fraction of total variance explained by each component.
    variance_explained as varianceExplained -> Box<[f64]> = s.inner.variance_explained().into();
    /// Cumulative fraction of variance explained by the leading components.
    cumulative_variance as cumulativeVariance -> Box<[f64]> = s.inner.cumulative_variance().into();
    /// Mean yield change per tenor removed before the decomposition.
    mean_change as meanChange -> Box<[f64]> = s
        .inner
        .mean_change()
        .iter()
        .copied()
        .collect::<Vec<f64>>()
        .into_boxed_slice();
    /// Shifted centering origin per tenor in decimal yield units.
    mean_origin as meanOrigin -> Box<[f64]> = s
        .inner
        .mean_origin()
        .iter()
        .copied()
        .collect::<Vec<f64>>()
        .into_boxed_slice();
    /// Centered offset per tenor relative to `meanOrigin` in decimal yield units.
    mean_offset as meanOffset -> Box<[f64]> = s
        .inner
        .mean_offset()
        .iter()
        .copied()
        .collect::<Vec<f64>>()
        .into_boxed_slice();
});

#[wasm_bindgen(js_class = YieldPca)]
impl JsYieldPca {
    /// Fit the PCA to the yield changes of a panel.
    /// @param panel - `YieldPanel` handle of observed yields.
    /// @param cadence - Use indexed for equal undated steps, daily, weekly, monthly, quarterly, semi_annual or annual for Gregorian slots, or business:calendar-id for trading dates.
    /// @returns The fitted PCA.
    ///
    /// # Errors
    ///
    /// Throws a `validation` error if the panel has too few dates or tenors,
    /// and a `computation` error if the SVD fails.
    pub fn fit(
        panel: &JsYieldPanel,
        #[wasm_bindgen(unchecked_param_type = "string")] cadence: JsValue,
    ) -> Result<JsYieldPca, JsValue> {
        YieldPca::fit(&panel.inner, &js_string(&cadence, "cadence")?)
            .map(|inner| Self { inner })
            .map_err(to_js_err)
    }

    /// Fit the PCA directly to a matrix of yield changes on a declared tenor grid.
    /// @param yieldChanges - Yield changes as nested rows: one `number[]` per date, one decimal change per tenor.
    /// @param tenors - Strictly ascending positive maturities in years aligned with each column of `yieldChanges`.
    /// @param cadence - Use indexed for equal undated steps, daily, weekly, monthly, quarterly, semi_annual or annual for Gregorian slots, or business:calendar-id for trading dates.
    /// @param dates - ISO date boundaries of the change intervals, one more than rows for dated cadence. Omit for indexed changes.
    /// @returns The fitted PCA.
    ///
    /// # Errors
    ///
    /// Throws a `validation` error if the rows are ragged or too few, `tenors` is misaligned or invalid, and a
    /// `computation` error if the SVD fails.
    #[wasm_bindgen(js_name = fitYieldChanges)]
    pub fn fit_yield_changes(
        #[wasm_bindgen(js_name = "yieldChanges", unchecked_param_type = "NumericArray[]")]
        yield_changes: JsValue,
        #[wasm_bindgen(unchecked_param_type = "NumericArray")] tenors: JsValue,
        #[wasm_bindgen(unchecked_param_type = "string")] cadence: JsValue,
        #[wasm_bindgen(unchecked_optional_param_type = "string[]")] dates: Option<JsValue>,
    ) -> Result<JsYieldPca, JsValue> {
        let dates = js_opt_string_seq(dates.as_ref(), "dates")?
            .map(|d| {
                d.iter()
                    .map(|x| parse_iso_date(x))
                    .collect::<Result<Vec<_>, _>>()
            })
            .transpose()?;
        YieldPca::fit_yield_changes(
            js_f64_matrix(&yield_changes, "yieldChanges")?,
            js_f64_seq(&tenors, "tenors")?,
            &js_string(&cadence, "cadence")?,
            dates,
        )
        .map(|inner| Self { inner })
        .map_err(to_js_err)
    }

    /// Loading vector of one component across tenors.
    /// @param k - Zero-based component index.
    /// @returns One loading per tenor.
    ///
    /// # Errors
    ///
    /// Throws a `validation` error if `k` is not below `numComponents`.
    pub fn loading(
        &self,
        #[wasm_bindgen(unchecked_param_type = "number")] k: JsValue,
    ) -> Result<Box<[f64]>, JsValue> {
        self.inner
            .loading(js_uint(&k, "k")?)
            .map(|v| v.iter().copied().collect::<Vec<f64>>().into_boxed_slice())
            .map_err(to_js_err)
    }

    /// Smallest number of leading components whose cumulative variance reaches a threshold.
    /// @param threshold - Target cumulative explained-variance fraction, from 0 through 1.
    /// @returns The number of components needed before rounding displayed shares. Zero selects none.
    ///
    /// # Errors
    ///
    /// Throws a `TypeError` for nonnumeric inputs and a `validation` error for nonfinite, out-of-range or unreachable fractions.
    #[wasm_bindgen(js_name = componentsForThreshold)]
    pub fn components_for_threshold(
        &self,
        #[wasm_bindgen(unchecked_param_type = "number")] threshold: JsValue,
    ) -> Result<usize, JsValue> {
        self.inner
            .components_for_threshold(js_f64(&threshold, "threshold")?)
            .map_err(to_js_err)
    }

    /// Yield-change scenario from component shocks in standard deviations.
    /// @param shocks - One shock per leading component, in standard deviations of that component's score.
    /// @returns The yield change per tenor, as decimals.
    ///
    /// # Errors
    ///
    /// Throws a `validation` error for excess, nonfinite or unresolved-axis shocks and a `computation` error for unrepresentable changes.
    pub fn scenario(
        &self,
        #[wasm_bindgen(unchecked_param_type = "NumericArray")] shocks: JsValue,
    ) -> Result<Box<[f64]>, JsValue> {
        self.inner
            .scenario(&js_f64_seq(&shocks, "shocks")?)
            .map(Vec::into_boxed_slice)
            .map_err(to_js_err)
    }

    /// Apply a component-shock scenario to a base yield curve.
    /// @param tenors - Base maturities in years, exactly matching the fitted tenor grid in order.
    /// @param baseYields - Base yields per tenor, as decimals; one per tenor.
    /// @param shocks - One shock per leading component, in standard deviations of that component's score.
    /// @returns The shocked yields per tenor.
    ///
    /// # Errors
    ///
    /// Throws a `validation` error for invalid lengths, nonfinite inputs or nonzero shocks on unresolved axes, and a `computation` error for unrepresentable yields.
    #[wasm_bindgen(js_name = applyScenario)]
    pub fn apply_scenario(
        &self,
        #[wasm_bindgen(unchecked_param_type = "NumericArray")] tenors: JsValue,
        #[wasm_bindgen(js_name = "baseYields", unchecked_param_type = "NumericArray")] base_yields: JsValue,
        #[wasm_bindgen(unchecked_param_type = "NumericArray")] shocks: JsValue,
    ) -> Result<Box<[f64]>, JsValue> {
        self.inner
            .apply_scenario(
                &js_f64_seq(&tenors, "tenors")?,
                &js_f64_seq(&base_yields, "baseYields")?,
                &js_f64_seq(&shocks, "shocks")?,
            )
            .map(Vec::into_boxed_slice)
            .map_err(to_js_err)
    }

    /// Reconstruct the yield changes from the leading components.
    /// @param numComponents - Number of leading components to keep. Zero retains only the mean.
    /// @returns Nested rows: one row per date, one reconstructed change per tenor.
    ///
    /// # Errors
    ///
    /// Throws a `validation` error if `numComponents` is negative or exceeds the model.
    #[wasm_bindgen(unchecked_return_type = "number[][]")]
    pub fn reconstruct(
        &self,
        #[wasm_bindgen(js_name = "numComponents", unchecked_param_type = "number")] num_components: JsValue,
    ) -> Result<JsValue, JsValue> {
        let matrix = self
            .inner
            .reconstruct(js_uint(&num_components, "numComponents")?)
            .map_err(to_js_err)?;
        to_js_value(&rows_of(&matrix))
    }

    /// Reporting view restricted to the leading components.
    /// @param nComponents - Number of leading components to keep. Zero retains only the mean.
    /// @returns A `YieldPcaView` with leading loadings and scores. Shares use `total_variance` of the full fit in squared decimal yield units.
    ///
    /// # Errors
    ///
    /// Throws a `validation` error if `nComponents` is negative or exceeds the model.
    #[wasm_bindgen(unchecked_return_type = "generated.models.YieldPcaView")]
    pub fn truncated(
        &self,
        #[wasm_bindgen(js_name = "nComponents", unchecked_param_type = "number")]
        n_components: JsValue,
    ) -> Result<JsValue, JsValue> {
        let view = self
            .inner
            .truncated(js_uint(&n_components, "nComponents")?)
            .map_err(to_js_err)?;
        to_js_value(&view)
    }
}
