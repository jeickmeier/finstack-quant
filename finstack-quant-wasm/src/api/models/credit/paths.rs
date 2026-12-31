//! Structural Monte Carlo simulated-path WASM handle.

use crate::utils::input::js_uint;
use crate::utils::to_js_value;
use finstack_quant_models::credit::SimulatedPaths;
use wasm_bindgen::prelude::*;

/// Monte Carlo asset-value paths from `MertonModel.simulatePaths`.
///
/// `assetValues` is row-major: path `p` occupies indices
/// `p * valuesPerPath .. (p + 1) * valuesPerPath`, where
/// `valuesPerPath == numSteps + 1` (the grid includes `t = 0`).
///
/// @example
/// ```typescript
/// import init, { models } from "finstack-quant-wasm";
/// await init();
/// const model = new models.credit.MertonModel(100, 0.25, 60, 0.03, 0, 'terminal', 'geometric_brownian');
/// const paths = model.simulatePaths(4, 12, 1.0, 42, 0, false);
/// const copy = models.credit.SimulatedPaths.fromJson(paths.toJson());
/// console.log(copy.numPaths, copy.valuesPerPath, copy.get(0, 0));
/// ```
#[wasm_bindgen(js_name = SimulatedPaths)]
pub struct JsSimulatedPaths {
    pub(crate) inner: SimulatedPaths,
}

json_round_trip!(JsSimulatedPaths, SimulatedPaths);

wasm_getters!(JsSimulatedPaths, SimulatedPaths |s| {
    /// Time grid in years from 0 to the simulation horizon.
    times -> Box<[f64]> = s.inner.times.clone().into_boxed_slice();
    /// Asset values in row-major order (path by path).
    asset_values as assetValues -> Box<[f64]> = s.inner.asset_values.clone().into_boxed_slice();
    /// Exact decimal PCG seed for this run.
    seed -> String = s.inner.seed.to_string();
    /// Exact decimal PCG stream selector.
    stream -> String = s.inner.stream.to_string();
    /// Whether successive rows form antithetic pairs.
    antithetic -> bool = s.inner.antithetic;
    /// Number of simulated paths.
    num_paths as numPaths -> usize = s.inner.num_paths;
    /// Number of time steps between grid points.
    num_steps as numSteps -> usize = s.inner.num_steps;
    /// Number of stored values per path (`numSteps + 1`, including `t = 0`).
    values_per_path as valuesPerPath -> usize = s.inner.values_per_path();
});

#[wasm_bindgen(js_class = SimulatedPaths)]
impl JsSimulatedPaths {
    /// Cross-sectional statistics of the asset value at every grid time.
    ///
    /// Same columns as `models.monteCarlo.pathStatistics`, factor `asset_value`; the last row's `mean` is the mean terminal asset value.
    /// @param quantiles - Probabilities in `[0, 1]` of the cross-sectional quantiles to add, each as a column `q` plus its percentage (`0.25` gives `q25`); may be empty.
    /// @returns `TableEnvelope` with columns `factor`, `time`, `count`, `mean`, `std_dev`, `min`, `max`, `share_below_zero`, `min_to_date`, `share_below_zero_to_date` and one column per quantile.
    /// @throws FinstackError (kind `validation`) for a quantile outside `[0, 1]` or repeated.
    #[wasm_bindgen(unchecked_return_type = "TableEnvelope")]
    pub fn statistics(
        &self,
        #[wasm_bindgen(unchecked_param_type = "NumericArray")] quantiles: JsValue,
    ) -> Result<JsValue, JsValue> {
        let quantiles = crate::utils::input::js_f64_seq(&quantiles, "quantiles")?;
        crate::utils::to_js_value(
            &self
                .inner
                .statistics(&quantiles)
                .map_err(crate::utils::to_js_err)?,
        )
    }

    /// One asset value by path and time-grid index.
    /// @param pathIdx - Zero-based path index.
    /// @param timeIdx - Zero-based time-grid index (index 0 is `t = 0`).
    /// @returns The asset value, or `undefined` when either index is out of range.
    ///
    /// # Errors
    ///
    /// Throws a `TypeError` if an index is not a safe non-negative integer.
    pub fn get(
        &self,
        #[wasm_bindgen(js_name = "pathIdx", unchecked_param_type = "number")] path_idx: JsValue,
        #[wasm_bindgen(js_name = "timeIdx", unchecked_param_type = "number")] time_idx: JsValue,
    ) -> Result<Option<f64>, JsValue> {
        let path_idx: usize = js_uint(&path_idx, "pathIdx")?;
        let time_idx: usize = js_uint(&time_idx, "timeIdx")?;
        Ok(self.inner.get(path_idx, time_idx))
    }

    /// The contiguous asset-value row of one path.
    /// @param pathIdx - Zero-based path index.
    /// @returns The path's values on the time grid, or `undefined` when the index is out of range.
    ///
    /// # Errors
    ///
    /// Throws a `TypeError` if `pathIdx` is not a safe non-negative integer.
    pub fn path(
        &self,
        #[wasm_bindgen(js_name = "pathIdx", unchecked_param_type = "number")] path_idx: JsValue,
    ) -> Result<Option<Box<[f64]>>, JsValue> {
        let path_idx: usize = js_uint(&path_idx, "pathIdx")?;
        Ok(self.inner.path(path_idx).map(Box::from))
    }

    /// Materialize the paths as one row of values per path.
    /// @returns An array with one `number[]` per path, each of length `valuesPerPath`.
    ///
    /// # Errors
    ///
    /// Throws a `validation` error if the rows cannot be converted.
    #[wasm_bindgen(js_name = toNested, unchecked_return_type = "number[][]")]
    pub fn to_nested(&self) -> Result<JsValue, JsValue> {
        to_js_value(&self.inner.to_nested())
    }
}
