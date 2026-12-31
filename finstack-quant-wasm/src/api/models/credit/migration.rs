//! WASM bindings for credit migration: rating scales, transition matrices,
//! CTMC generators and seeded path simulation.
//!
//! Mirrors `finstack-quant-py/src/bindings/models/credit/migration.rs`.

use crate::utils::input::{
    from_js_json, js_f64, js_square_matrix, js_string, js_string_seq, js_u64, js_uint,
};
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_models::credit::migration::{
    self, GeneratorMatrix, MigrationSimulator, RatingPath, RatingPaths, RatingScale,
    TransitionMatrix,
};
use wasm_bindgen::prelude::*;

/// Ordered set of rating states, optionally with an absorbing default state.
///
/// @example
/// ```typescript
/// import init, { models } from "finstack-quant-wasm";
/// await init();
/// const scale = models.credit.migration.RatingScale.custom(["A", "B", "D"], "D");
/// console.log(scale.nStates, scale.labels(), scale.defaultState());
/// scale.free();
/// ```
#[wasm_bindgen(js_name = RatingScale)]
#[derive(Clone)]
pub struct JsRatingScale {
    pub(crate) inner: RatingScale,
}

json_round_trip!(JsRatingScale, RatingScale);

#[wasm_bindgen(js_class = RatingScale)]
impl JsRatingScale {
    /// Standard letter scale `AAA, AA, A, BBB, BB, B, CCC, D`.
    /// @returns The standard eight-state scale with `D` as the default state.
    pub fn standard() -> JsRatingScale {
        Self {
            inner: RatingScale::standard(),
        }
    }

    /// Standard letter scale with an additional not-rated (`NR`) state.
    /// @returns The standard scale extended with `NR`.
    #[wasm_bindgen(js_name = standardWithNr)]
    pub fn standard_with_nr() -> JsRatingScale {
        Self {
            inner: RatingScale::standard_with_nr(),
        }
    }

    /// Notched scale (`AA+`, `AA`, `AA-`, ...) with `D` as the default state.
    /// @returns The notched rating scale.
    pub fn notched() -> JsRatingScale {
        Self {
            inner: RatingScale::notched(),
        }
    }

    /// Custom scale from explicit labels, best credit first.
    /// @param labels - At least two distinct state labels, ordered best to worst.
    /// @param defaultLabel - Absorbing default state label, which must be among the labels. Use null for no designated default.
    /// @returns The custom rating scale.
    ///
    /// # Errors
    ///
    /// Throws a `validation` error for fewer than two labels or duplicates, and
    /// a `not_found` error when the default label is absent from the scale.
    pub fn custom(
        #[wasm_bindgen(unchecked_param_type = "string[]")] labels: JsValue,
        #[wasm_bindgen(js_name = "defaultLabel", unchecked_param_type = "string | null")]
        default_label: JsValue,
    ) -> Result<JsRatingScale, JsValue> {
        let labels = js_string_seq(&labels, "labels")?;
        let default_label = if default_label.is_null() {
            None
        } else {
            Some(js_string(&default_label, "defaultLabel")?)
        };
        RatingScale::custom(labels, default_label.as_deref())
            .map(|inner| Self { inner })
            .map_err(to_js_err)
    }

    /// Number of states in the scale.
    #[wasm_bindgen(getter, js_name = nStates)]
    pub fn n_states(&self) -> usize {
        self.inner.n_states()
    }

    /// Zero-based index of a state label.
    /// @param label - State label to look up, such as `"BBB"`.
    /// @returns The index, or `undefined` when the label is not in the scale.
    ///
    /// # Errors
    ///
    /// Throws a `TypeError` if `label` is not a string.
    #[wasm_bindgen(js_name = indexOf)]
    pub fn index_of(
        &self,
        #[wasm_bindgen(unchecked_param_type = "string")] label: JsValue,
    ) -> Result<Option<usize>, JsValue> {
        Ok(self.inner.index_of(&js_string(&label, "label")?))
    }

    /// Zero-based index of a state label that must exist.
    /// @param label - State label to look up, such as `"BBB"`.
    /// @returns The index of the label.
    ///
    /// # Errors
    ///
    /// Throws a `not_found` error if the label is not in the scale.
    #[wasm_bindgen(js_name = indexOfRequired)]
    pub fn index_of_required(
        &self,
        #[wasm_bindgen(unchecked_param_type = "string")] label: JsValue,
    ) -> Result<usize, JsValue> {
        self.inner
            .index_of_required(&js_string(&label, "label")?)
            .map_err(to_js_err)
    }

    /// Label of a state index.
    /// @param index - Zero-based state index.
    /// @returns The label, or `undefined` when the index is out of range.
    ///
    /// # Errors
    ///
    /// Throws a `TypeError` if `index` is not a safe non-negative integer.
    #[wasm_bindgen(js_name = labelOf)]
    pub fn label_of(
        &self,
        #[wasm_bindgen(unchecked_param_type = "number")] index: JsValue,
    ) -> Result<Option<String>, JsValue> {
        let index: usize = js_uint(&index, "index")?;
        Ok(self.inner.label_of(index).map(str::to_owned))
    }

    /// Index of the absorbing default state.
    /// @returns The default-state index, or `undefined` when the scale has none.
    #[wasm_bindgen(js_name = defaultState)]
    pub fn default_state(&self) -> Option<usize> {
        self.inner.default_state()
    }

    /// State labels in scale order.
    /// @returns The labels, best credit first.
    pub fn labels(&self) -> Vec<String> {
        self.inner.labels().to_vec()
    }
}

/// Rating transition matrix over a fixed horizon; rows sum to one.
///
/// @example
/// ```typescript
/// import init, { models } from "finstack-quant-wasm";
/// await init();
/// const scale = models.credit.migration.RatingScale.custom(["A", "B", "D"], "D");
/// const matrix = new models.credit.migration.TransitionMatrix(
///   scale,
///   [[0.9, 0.08, 0.02], [0.1, 0.8, 0.1], [0, 0, 1]],
///   1.0,
/// );
/// console.log(matrix.probability("A", "D"), matrix.defaultProbabilities());
/// ```
#[wasm_bindgen(js_name = TransitionMatrix)]
pub struct JsTransitionMatrix {
    pub(crate) inner: TransitionMatrix,
}

json_round_trip!(JsTransitionMatrix, TransitionMatrix);

#[wasm_bindgen(js_class = TransitionMatrix)]
impl JsTransitionMatrix {
    /// Terminal counts in ordered scale rows.
    /// @returns Integer counts by origin and destination or undefined outside a sampled result.
    /// @throws FinstackError if counts cannot be serialized.
    #[wasm_bindgen(getter,js_name=terminalCounts,unchecked_return_type="number[][] | undefined")]
    pub fn terminal_counts(&self) -> Result<JsValue, JsValue> {
        match self.inner.get_terminal_counts() {
            Some(counts) => to_js_value(&counts),
            None => Ok(JsValue::UNDEFINED),
        }
    }

    /// Transition matrix from probabilities.
    /// @param scale - `RatingScale` handle defining the state order.
    /// @param data - Transition probabilities, either flat row-major (`nStates * nStates` numbers) or as an array of rows; each row sums to one.
    /// @param horizon - Finite nonnegative elapsed years. Zero requires the identity matrix.
    ///
    /// # Errors
    ///
    /// Throws a `validation` error if the dimensions do not match the scale, an
    /// entry is outside `[0, 1]`, a row does not sum to one, the default state
    /// is not absorbing, or the horizon is invalid for this matrix.
    #[wasm_bindgen(constructor)]
    pub fn new(
        scale: &JsRatingScale,
        #[wasm_bindgen(unchecked_param_type = "NumericArray | NumericArray[]")] data: JsValue,
        #[wasm_bindgen(unchecked_param_type = "number")] horizon: JsValue,
    ) -> Result<JsTransitionMatrix, JsValue> {
        let data = js_square_matrix(&data, scale.inner.n_states(), "data")?;
        TransitionMatrix::new(scale.inner.clone(), &data, js_f64(&horizon, "horizon")?)
            .map(|inner| Self { inner })
            .map_err(to_js_err)
    }

    /// Construct a transition matrix from ordered origin and destination labels.
    /// @param rowLabels - Ordered origin labels, one per row.
    /// @param columnLabels - Ordered destination labels; must equal `rowLabels` exactly.
    /// @param data - Flat row-major probabilities or square nested rows; each row sums to one.
    /// @param horizon - Finite nonnegative elapsed years. Zero requires the identity matrix.
    /// @param scale - Required `RatingScale` JSON text or plain object, such as `scale.toJson()`; its labels must match both vectors in order.
    /// @returns The validated transition-matrix handle; no entries are reordered.
    ///
    /// # Errors
    ///
    /// Throws a `TypeError` for invalid host input types, or a `validation`
    /// error for differing label orders, invalid labels, matrix dimensions,
    /// probabilities, horizon or absorbing default row.
    #[wasm_bindgen(js_name = fromLabeled)]
    pub fn from_labeled(
        #[wasm_bindgen(js_name = "rowLabels", unchecked_param_type = "readonly string[]")]
        row_labels: JsValue,
        #[wasm_bindgen(js_name = "columnLabels", unchecked_param_type = "readonly string[]")]
        column_labels: JsValue,
        #[wasm_bindgen(unchecked_param_type = "NumericArray | readonly NumericArray[]")]
        data: JsValue,
        #[wasm_bindgen(unchecked_param_type = "number")] horizon: JsValue,
        #[wasm_bindgen(unchecked_param_type = "JsonInput")] scale: JsValue,
    ) -> Result<JsTransitionMatrix, JsValue> {
        let row_labels = js_string_seq(&row_labels, "rowLabels")?;
        let column_labels = js_string_seq(&column_labels, "columnLabels")?;
        let data = js_square_matrix(&data, row_labels.len(), "data")?;
        let scale: RatingScale = from_js_json(&scale, "scale")?;
        TransitionMatrix::from_labeled(
            &row_labels,
            &column_labels,
            &data,
            js_f64(&horizon, "horizon")?,
            scale,
        )
        .map(|inner| Self { inner })
        .map_err(to_js_err)
    }

    /// Transition probability between two labelled states.
    /// @param from - Label of the starting state.
    /// @param to - Label of the ending state.
    /// @returns The probability of moving from `from` to `to` over the horizon.
    ///
    /// # Errors
    ///
    /// Throws a `not_found` error if either label is not in the scale.
    pub fn probability(
        &self,
        #[wasm_bindgen(unchecked_param_type = "string")] from: JsValue,
        #[wasm_bindgen(unchecked_param_type = "string")] to: JsValue,
    ) -> Result<f64, JsValue> {
        self.inner
            .probability(&js_string(&from, "from")?, &js_string(&to, "to")?)
            .map_err(to_js_err)
    }

    /// Transition probability between two state indices.
    /// @param from - Zero-based index of the starting state.
    /// @param to - Zero-based index of the ending state.
    /// @returns The probability of moving from `from` to `to` over the horizon.
    ///
    /// # Errors
    ///
    /// Throws a `validation` error if either index is outside the scale.
    #[wasm_bindgen(js_name = probabilityByIndex)]
    pub fn probability_by_index(
        &self,
        #[wasm_bindgen(unchecked_param_type = "number")] from: JsValue,
        #[wasm_bindgen(unchecked_param_type = "number")] to: JsValue,
    ) -> Result<f64, JsValue> {
        self.inner
            .probability_by_index(js_uint(&from, "from")?, js_uint(&to, "to")?)
            .map_err(to_js_err)
    }

    /// One row of transition probabilities, indexed by destination state.
    /// @param from - Label of the starting state.
    /// @returns The probabilities of ending in each state, in scale order.
    ///
    /// # Errors
    ///
    /// Throws a `not_found` error if the label is not in the scale.
    pub fn row(
        &self,
        #[wasm_bindgen(unchecked_param_type = "string")] from: JsValue,
    ) -> Result<Box<[f64]>, JsValue> {
        self.inner
            .row(&js_string(&from, "from")?)
            .map(Vec::into_boxed_slice)
            .map_err(to_js_err)
    }

    /// Chain this matrix with another over the same scale (matrix product).
    /// @param other - `TransitionMatrix` applied after this one; its horizon is added.
    /// @returns The composed transition matrix over the combined horizon.
    ///
    /// # Errors
    ///
    /// Throws a `validation` error if the two matrices use different scales.
    pub fn compose(&self, other: &JsTransitionMatrix) -> Result<JsTransitionMatrix, JsValue> {
        self.inner
            .compose(&other.inner)
            .map(|inner| Self { inner })
            .map_err(to_js_err)
    }

    /// Transition probabilities as one row per starting state.
    /// @returns An array of `number[]` rows in scale order.
    ///
    /// # Errors
    ///
    /// Throws a `validation` error if the rows cannot be converted.
    #[wasm_bindgen(js_name = toRows, unchecked_return_type = "number[][]")]
    pub fn to_rows(&self) -> Result<JsValue, JsValue> {
        to_js_value(&self.inner.to_rows())
    }

    /// Default probability of each state over the horizon.
    /// @returns One probability per state in scale order, or `undefined` when the scale has no default state.
    #[wasm_bindgen(js_name = defaultProbabilities)]
    pub fn default_probabilities(&self) -> Option<Box<[f64]>> {
        self.inner
            .default_probabilities()
            .map(Vec::into_boxed_slice)
    }
}

wasm_getters!(JsTransitionMatrix, TransitionMatrix |s| {
    /// Horizon the probabilities apply to, in years.
    horizon -> f64 = s.inner.horizon();
    /// Largest L1 adjustment made during computation, absent for supplied rows.
    row_correction as rowCorrection -> Option<f64> = s.inner.row_correction();
    /// Sample size per starting state, absent for nonsampled or restored rows.
    paths_per_state as pathsPerState -> Option<usize> = s.inner.get_paths_per_state();
    /// PCG64 seed as a decimal string, absent for nonsampled or restored rows.
    seed -> Option<String> = s.inner.get_seed().map(|value| value.to_string());
    /// PCG64 sequence as a decimal string, absent for nonsampled or restored rows.
    stream -> Option<String> = s.inner.get_stream().map(|value| value.to_string());
    /// Path-start and holding draw budget as a decimal string, absent for nonsampled or restored rows.
    work_budget as workBudget -> Option<String> = s.inner.get_work_budget().map(|value| value.to_string());
    /// Number of states in the scale.
    n_states as nStates -> usize = s.inner.n_states();
    /// Rating scale that orders the rows and columns.
    scale -> JsRatingScale = JsRatingScale {
        inner: s.inner.scale().clone(),
    };
});

/// Continuous-time Markov-chain generator (intensity) matrix; rows sum to zero.
///
/// @example
/// ```typescript
/// import init, { models } from "finstack-quant-wasm";
/// await init();
/// const scale = models.credit.migration.RatingScale.custom(["A", "B", "D"], "D");
/// const generator = new models.credit.migration.GeneratorMatrix(scale, [
///   [-0.1, 0.08, 0.02],
///   [0.1, -0.2, 0.1],
///   [0, 0, 0],
/// ]);
/// console.log(generator.exitRate("A"), models.credit.migration.project(generator, 2).probability("A", "D"));
/// ```
#[wasm_bindgen(js_name = GeneratorMatrix)]
pub struct JsGeneratorMatrix {
    pub(crate) inner: GeneratorMatrix,
}

json_round_trip!(JsGeneratorMatrix, GeneratorMatrix);

#[wasm_bindgen(js_class = GeneratorMatrix)]
impl JsGeneratorMatrix {
    /// Generator matrix from transition intensities.
    /// @param scale - `RatingScale` handle defining the state order.
    /// @param data - Intensities per year, either flat row-major (`nStates * nStates` numbers) or as an array of rows; off-diagonals non-negative and each row summing to zero.
    ///
    /// # Errors
    ///
    /// Throws a `validation` error if the dimensions do not match the scale or
    /// the entries do not form a valid generator.
    #[wasm_bindgen(constructor)]
    pub fn new(
        scale: &JsRatingScale,
        #[wasm_bindgen(unchecked_param_type = "NumericArray | NumericArray[]")] data: JsValue,
    ) -> Result<JsGeneratorMatrix, JsValue> {
        let data = js_square_matrix(&data, scale.inner.n_states(), "data")?;
        GeneratorMatrix::new(scale.inner.clone(), &data)
            .map(|inner| Self { inner })
            .map_err(to_js_err)
    }

    /// Fit an annual generator to a positive-duration transition matrix.
    /// @param p - Source probabilities on the supplied ordered state space.
    /// @param mode - Select strict_principal to reject negative intensities or diagonal_adjustment to permit clipping and default-row repair.
    /// @param maxCorrection - Finite nonnegative limit on the full dimensionless infinity norm of TQ minus log(P).
    /// @param maxResidual - Inclusive probability discrepancy limit in [0,2] for the source-horizon projection in infinity norm.
    /// @returns The annual generator with in-sample diagnostics. Only the generator is serialized.
    /// @throws FinstackError for invalid policy, budgets, unsupported spectra or a failed fit.
    #[wasm_bindgen(js_name = fromTransitionMatrix)]
    pub fn from_transition_matrix(
        p: &JsTransitionMatrix,
        #[wasm_bindgen(unchecked_param_type = "string")] mode: JsValue,
        #[wasm_bindgen(js_name="maxCorrection",unchecked_param_type="number")] max_correction:JsValue,
        #[wasm_bindgen(js_name = "maxResidual", unchecked_param_type = "number")]
        max_residual: JsValue,
    ) -> Result<JsGeneratorMatrix, JsValue> {
        let mode = finstack_quant_core::wire::serde_parse(&js_string(&mode, "mode")?)
            .map_err(to_js_err)?;
        GeneratorMatrix::from_transition_matrix(
            &p.inner,
            mode,
            js_f64(&max_correction, "maxCorrection")?,
            js_f64(&max_residual, "maxResidual")?,
        )
        .map(|inner| Self { inner })
        .map_err(to_js_err)
    }

    /// Transition intensity between two labelled states.
    /// @param from - Label of the starting state.
    /// @param to - Label of the ending state.
    /// @returns The intensity per year of moving from `from` to `to`.
    ///
    /// # Errors
    ///
    /// Throws a `not_found` error if either label is not in the scale.
    pub fn intensity(
        &self,
        #[wasm_bindgen(unchecked_param_type = "string")] from: JsValue,
        #[wasm_bindgen(unchecked_param_type = "string")] to: JsValue,
    ) -> Result<f64, JsValue> {
        self.inner
            .intensity(&js_string(&from, "from")?, &js_string(&to, "to")?)
            .map_err(to_js_err)
    }

    /// Total intensity per year of leaving a state.
    /// @param state - Label of the state.
    /// @returns The exit rate, the negated diagonal entry.
    ///
    /// # Errors
    ///
    /// Throws a `not_found` error if the label is not in the scale.
    #[wasm_bindgen(js_name = exitRate)]
    pub fn exit_rate(
        &self,
        #[wasm_bindgen(unchecked_param_type = "string")] state: JsValue,
    ) -> Result<f64, JsValue> {
        self.inner
            .exit_rate(&js_string(&state, "state")?)
            .map_err(to_js_err)
    }

    /// Intensities as one row per starting state.
    /// @returns An array of `number[]` rows in scale order.
    ///
    /// # Errors
    ///
    /// Throws a `validation` error if the rows cannot be converted.
    #[wasm_bindgen(js_name = toRows, unchecked_return_type = "number[][]")]
    pub fn to_rows(&self) -> Result<JsValue, JsValue> {
        to_js_value(&self.inner.to_rows())
    }
}

wasm_getters!(JsGeneratorMatrix, GeneratorMatrix |s| {
    /// Number of states in the scale.
    n_states as nStates -> usize = s.inner.n_states();
    /// Rating scale that orders the rows and columns.
    scale -> JsRatingScale = JsRatingScale {
        inner: s.inner.scale().clone(),
    };
    /// Selected fit policy, absent on direct construction or bare wire restore.
    mode -> Option<String> = s.inner.get_mode().map(|mode| mode.as_str().to_owned());
    /// Source transition duration in years, absent on direct construction or bare wire restore.
    source_horizon as sourceHorizon -> Option<f64> = s.inner.get_source_horizon();
    /// Declared upper limit for the full dimensionless change from log(P) to TQ, absent on direct construction or bare wire restore.
    max_correction as maxCorrection -> Option<f64> = s.inner.get_max_correction();
    /// Declared upper limit for the source-horizon projection residual, absent on direct construction or bare wire restore.
    max_residual as maxResidual -> Option<f64> = s.inner.get_max_residual();
    /// Measured maximum absolute row sum of the change from log(P) to TQ, absent on direct construction or bare wire restore.
    correction -> Option<f64> = s.inner.get_correction();
    /// Measured maximum absolute row sum of the source-horizon probability discrepancy, absent on direct construction or bare wire restore.
    residual -> Option<f64> = s.inner.get_residual();
    /// Negative off-diagonal mass removed from the principal logarithm, absent on direct construction or bare wire restore.
    removed_mass as removedMass -> Option<f64> = s.inner.get_removed_mass();
    /// Largest L1 change in any projected row during fitting, absent on direct construction or bare wire restore.
    projection_correction as projectionCorrection -> Option<f64> = s.inner.get_projection_correction();
});

/// One simulated rating trajectory: piecewise-constant, right-continuous.
///
/// @example
/// ```typescript
/// import init, { models } from "finstack-quant-wasm";
/// await init();
/// const scale = models.credit.migration.RatingScale.custom(["A", "B", "D"], "D");
/// const generator = new models.credit.migration.GeneratorMatrix(scale, [-0.1, 0.08, 0.02, 0.1, -0.2, 0.1, 0, 0, 0]);
/// const path = new models.credit.migration.MigrationSimulator(generator, 5).simulate(0, 1, 7, 0, 10000).paths[0];
/// const copy = models.credit.migration.RatingPath.fromJson(path.toJson());
/// console.log(copy.labelAt(5), copy.defaulted());
/// ```
#[wasm_bindgen(js_name = RatingPath)]
#[derive(Clone)]
pub struct JsRatingPath {
    pub(crate) inner: RatingPath,
}

json_round_trip!(JsRatingPath, RatingPath);

#[wasm_bindgen(js_class = RatingPath)]
impl JsRatingPath {
    /// Right-continuous state index on the closed simulation interval.
    /// @param t - Time in years from the start of the path.
    /// @returns The zero-based state index occupied at `t`.
    ///
    /// # Errors
    ///
    /// Throws a `TypeError` for nonnumeric input and a validation error outside the path interval.
    #[wasm_bindgen(js_name = stateAt)]
    pub fn state_at(
        &self,
        #[wasm_bindgen(unchecked_param_type = "number")] t: JsValue,
    ) -> Result<usize, JsValue> {
        self.inner.state_at(js_f64(&t, "t")?).map_err(to_js_err)
    }

    /// State label at a time.
    /// @param t - Time in years from the start of the path.
    /// @returns The label of the state occupied at `t`.
    ///
    /// # Errors
    ///
    /// Throws a `TypeError` for nonnumeric input and a validation error outside the path interval.
    #[wasm_bindgen(js_name = labelAt)]
    pub fn label_at(
        &self,
        #[wasm_bindgen(unchecked_param_type = "number")] t: JsValue,
    ) -> Result<String, JsValue> {
        self.inner
            .label_at(js_f64(&t, "t")?)
            .map(str::to_owned)
            .map_err(to_js_err)
    }

    /// Whether the path reached the default state.
    /// @returns `true` when the path defaulted within the horizon.
    pub fn defaulted(&self) -> bool {
        self.inner.defaulted()
    }

    /// Time of default in years.
    /// @returns The default time, or `undefined` when the path did not default.
    #[wasm_bindgen(js_name = defaultTime)]
    pub fn default_time(&self) -> Option<f64> {
        self.inner.default_time()
    }

    /// Number of rating changes after the initial state.
    /// @returns The count of transitions along the path.
    #[wasm_bindgen(js_name = nTransitions)]
    pub fn n_transitions(&self) -> usize {
        self.inner.n_transitions()
    }

    /// Transition events as `[time, stateIndex]` pairs, starting with `[0, initialState]`.
    /// @returns The events in time order.
    ///
    /// # Errors
    ///
    /// Throws a `validation` error if the events cannot be converted.
    #[wasm_bindgen(unchecked_return_type = "[number, number][]")]
    pub fn transitions(&self) -> Result<JsValue, JsValue> {
        to_js_value(&self.inner.transitions())
    }
}

wasm_getters!(JsRatingPath, RatingPath |s| {
    /// Simulation horizon in years.
    horizon -> f64 = s.inner.horizon();
    /// Rating scale the state indices refer to.
    scale -> JsRatingScale = JsRatingScale {
        inner: s.inner.scale().clone(),
    };
});

/// A batch of simulated rating paths from `MigrationSimulator.simulate`.
///
/// @example
/// ```typescript
/// import init, { models } from "finstack-quant-wasm";
/// await init();
/// const scale = models.credit.migration.RatingScale.custom(["A", "B", "D"], "D");
/// const generator = new models.credit.migration.GeneratorMatrix(scale, [-0.1, 0.08, 0.02, 0.1, -0.2, 0.1, 0, 0, 0]);
/// const batch = new models.credit.migration.MigrationSimulator(generator, 5).simulate(0, 100, 7, 0, 10000);
/// const copy = models.credit.migration.RatingPaths.fromJson(batch.toJson());
/// console.log(copy.length, copy.defaultFrequency);
/// ```
#[wasm_bindgen(js_name = RatingPaths)]
pub struct JsRatingPaths {
    pub(crate) inner: RatingPaths,
}

json_round_trip!(JsRatingPaths, RatingPaths);

wasm_getters!(JsRatingPaths, RatingPaths |s| {
    /// The simulated paths, in simulation order.
    paths -> Vec<JsRatingPath> = s
        .inner
        .paths()
        .iter()
        .cloned()
        .map(|inner| JsRatingPath { inner })
        .collect();
    /// Fraction of paths that ended in default (0 for an empty batch).
    default_frequency as defaultFrequency -> Option<f64> = s.inner.default_frequency();
    /// Number of paths in the batch (twin of Python `len(paths)`).
    length -> usize = s.inner.len();
});

/// Gillespie simulator of rating migration under a generator matrix.
///
/// @example
/// ```typescript
/// import init, { models } from "finstack-quant-wasm";
/// await init();
/// const scale = models.credit.migration.RatingScale.custom(["A", "B", "D"], "D");
/// const generator = new models.credit.migration.GeneratorMatrix(scale, [-0.1, 0.08, 0.02, 0.1, -0.2, 0.1, 0, 0, 0]);
/// const simulator = new models.credit.migration.MigrationSimulator(generator, 5);
/// console.log(simulator.simulate(0, 100, 7, 0, 10000).defaultFrequency);
/// console.log(simulator.simulatedTransitionMatrix(200, 7, 0, 10000).probability("A", "D"));
/// ```
#[wasm_bindgen(js_name = MigrationSimulator)]
pub struct JsMigrationSimulator {
    pub(crate) inner: MigrationSimulator,
}

json_round_trip!(JsMigrationSimulator, MigrationSimulator);

wasm_getters!(JsMigrationSimulator, MigrationSimulator |s| {
    /// Simulation horizon in years.
    horizon -> f64 = s.inner.horizon();
    /// Generator matrix driving the simulation.
    generator -> JsGeneratorMatrix = JsGeneratorMatrix {
        inner: s.inner.generator().clone(),
    };
});

#[wasm_bindgen(js_class = MigrationSimulator)]
impl JsMigrationSimulator {
    /// Simulator over a fixed horizon.
    /// @param generator - `GeneratorMatrix` handle driving the migration.
    /// @param horizon - Simulation horizon in years; nonnegative and finite.
    ///
    /// # Errors
    ///
    /// Throws a `validation` error if `horizon` is not nonnegative and finite.
    #[wasm_bindgen(constructor)]
    pub fn new(
        generator: &JsGeneratorMatrix,
        #[wasm_bindgen(unchecked_param_type = "number")] horizon: JsValue,
    ) -> Result<JsMigrationSimulator, JsValue> {
        MigrationSimulator::new(generator.inner.clone(), js_f64(&horizon, "horizon")?)
            .map(|inner| Self { inner })
            .map_err(to_js_err)
    }

    /// Simulate independent rating paths from one starting state.
    /// @param initialState - Zero-based starting state index.
    /// @param nPaths - Number of paths as a safe positive integer.
    /// @param seed - Seed of the Rust PCG64 generator, as a safe integer or a decimal string.
    /// @param stream - PCG64 stream selector as an unsigned decimal string or safe integer.
    /// @param workBudget - Positive limit on path starts plus holding draws, including censored draws, as an unsigned decimal string or safe integer.
    /// @returns The simulated `RatingPaths` batch.
    ///
    /// # Errors
    ///
    /// Throws a `validation` error if `initialState` is outside the scale.
    pub fn simulate(
        &self,
        #[wasm_bindgen(js_name = "initialState", unchecked_param_type = "number")]
        initial_state: JsValue,
        #[wasm_bindgen(js_name = "nPaths", unchecked_param_type = "number")] n_paths: JsValue,
        #[wasm_bindgen(unchecked_param_type = "number | string")] seed: JsValue,
        #[wasm_bindgen(unchecked_param_type = "number | string")] stream: JsValue,
        #[wasm_bindgen(js_name = "workBudget", unchecked_param_type = "number | string")]
        work_budget: JsValue,
    ) -> Result<JsRatingPaths, JsValue> {
        self.inner
            .simulate(
                js_uint(&initial_state, "initialState")?,
                js_uint(&n_paths, "nPaths")?,
                js_u64(&seed, "seed")?,
                js_u64(&stream, "stream")?,
                js_u64(&work_budget, "workBudget")?,
            )
            .map(|inner| JsRatingPaths { inner })
            .map_err(to_js_err)
    }

    /// Estimate the transition matrix over the horizon by simulation.
    /// @param nPathsPerState - Paths simulated from every starting state; positive.
    /// @param seed - Seed of the Rust PCG64 generator, as a safe integer or a decimal string.
    /// @param stream - PCG64 stream selector as an unsigned decimal string or safe integer.
    /// @param workBudget - Positive limit on path starts plus holding draws, including censored draws, as an unsigned decimal string or safe integer.
    /// @returns The empirical `TransitionMatrix`.
    ///
    /// # Errors
    ///
    /// Throws a `validation` error if `nPathsPerState` is zero.
    #[wasm_bindgen(js_name = simulatedTransitionMatrix)]
    pub fn simulated_transition_matrix(
        &self,
        #[wasm_bindgen(js_name = "nPathsPerState", unchecked_param_type = "number")]
        n_paths_per_state: JsValue,
        #[wasm_bindgen(unchecked_param_type = "number | string")] seed: JsValue,
        #[wasm_bindgen(unchecked_param_type = "number | string")] stream: JsValue,
        #[wasm_bindgen(js_name = "workBudget", unchecked_param_type = "number | string")]
        work_budget: JsValue,
    ) -> Result<JsTransitionMatrix, JsValue> {
        self.inner
            .simulated_transition_matrix(
                js_uint(&n_paths_per_state, "nPathsPerState")?,
                js_u64(&seed, "seed")?,
                js_u64(&stream, "stream")?,
                js_u64(&work_budget, "workBudget")?,
            )
            .map(|inner| JsTransitionMatrix { inner })
            .map_err(to_js_err)
    }
}

/// Transition matrix implied by a generator over a horizon, `exp(Q * t)`.
/// @param generator - `GeneratorMatrix` handle to exponentiate.
/// @param t - Horizon in years; nonnegative and finite.
/// @returns The projected `TransitionMatrix` with horizon `t`.
///
/// # Errors
///
/// Throws a `validation` error if `t` is not positive and finite, and a
/// `computation` error if the matrix exponential fails.
#[wasm_bindgen(js_name = project)]
pub fn project(
    generator: &JsGeneratorMatrix,
    #[wasm_bindgen(unchecked_param_type = "number")] t: JsValue,
) -> Result<JsTransitionMatrix, JsValue> {
    migration::project(&generator.inner, js_f64(&t, "t")?)
        .map(|inner| JsTransitionMatrix { inner })
        .map_err(to_js_err)
}
