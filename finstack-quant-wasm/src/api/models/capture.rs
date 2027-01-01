//! Host projections of Rust-owned path and tree diagnostics.
//!
//! Datasets remain plain wire objects. Bind the same projection functions
//! non-enumerably to live results so JSON, structured clones and the codec see
//! only data. Binding on the JS side avoids retaining a JS object in a Rust
//! closure owned by that same object.

use crate::utils::input::{
    call_sync, from_js_json, invalid_type, js_set_object_prop, js_uint, present,
};
use crate::utils::{to_js_err, to_js_table_numeric, to_js_value};
use finstack_quant_models::capture::{PathDataset, PricingCapture, TreeDataset};
use js_sys::{Float64Array, Function, Object, Reflect, Uint8Array};
use wasm_bindgen::prelude::*;

type Projection = fn(JsValue) -> Result<JsValue, JsValue>;

fn attach(dataset: &JsValue, methods: &[(&str, Projection)]) -> Result<(), JsValue> {
    let object = dataset
        .dyn_ref::<Object>()
        .ok_or_else(|| invalid_type("dataset", "expected a capture dataset"))?;
    for &(name, method) in methods {
        let closure = Closure::<dyn Fn(JsValue) -> Result<JsValue, JsValue>>::own(method);
        let function: Function<fn(JsValue) -> JsValue> = closure.into_js_value().unchecked_into();
        let descriptor = Object::new();
        js_set_object_prop(
            &descriptor,
            "value",
            &function.bind1(&JsValue::UNDEFINED, dataset),
        )?;
        if !Reflect::define_property(object, &name.into(), &descriptor)? {
            return Err(invalid_type("dataset", "cannot bind table projection"));
        }
    }
    Ok(())
}

fn attach_paths(dataset: &JsValue) -> Result<(), JsValue> {
    attach(
        dataset,
        &[
            ("pointsTable", path_points_table),
            ("simulationTable", path_simulation_table),
            ("outcomesTable", path_outcomes_table),
            ("eventsTable", path_events_table),
            ("cashflowsTable", path_cashflows_table),
        ],
    )
}

/// Serialize any pricing result with an optional top-level capture field.
pub(crate) fn result_value<T: serde::Serialize>(result: &T) -> Result<JsValue, JsValue> {
    let value = to_js_value(result)?;
    let capture = Reflect::get(&value, &"capture".into())?;
    attach_capture(&capture)?;
    Ok(value)
}

fn attach_capture(capture: &JsValue) -> Result<(), JsValue> {
    let Some(capture) = present(Some(capture)) else {
        return Ok(());
    };
    if let Some(paths) = present(Some(Reflect::get(capture, &"paths".into())?)) {
        attach_paths(&paths)?;
    }
    if let Some(tree) = present(Some(Reflect::get(capture, &"tree".into())?)) {
        attach(
            &tree,
            &[
                ("nodesTable", tree_nodes_table),
                ("edgesTable", tree_edges_table),
                ("eventsTable", tree_events_table),
            ],
        )?;
    }
    Ok(())
}

/// Restore a base price's diagnostics and bind table projections after JSON transport.
/// @param input - PricingCapture object or JSON string containing complete data or a diagnostic failure.
/// @returns A checked capture with live methods on any retained paths and lattice.
/// @throws FinstackError for inconsistent identifiers, shapes, economic data or completion status.
#[wasm_bindgen(js_name = pricingCapture, unchecked_return_type = "PricingCapture")]
pub fn pricing_capture(
    #[wasm_bindgen(unchecked_param_type = "generated.models.PricingCapture | string")]
    input: JsValue,
) -> Result<JsValue, JsValue> {
    let capture: PricingCapture = from_js_json(&input, "input")?;
    let value = to_js_value(&capture)?;
    attach_capture(&value)?;
    Ok(value)
}

fn paths(value: &JsValue) -> Result<PathDataset, JsValue> {
    // PathDataset checks membership and shapes while deserializing.
    from_js_json(value, "dataset")
}

fn tree(value: &JsValue) -> Result<TreeDataset, JsValue> {
    from_js_json(value, "dataset")
}

/// Test whether the exact physical population was retained.
/// @param dataset - Captured path dataset as an object or canonical JSON string.
/// @returns True when every physical trajectory is present, including a full-size sample.
/// @throws FinstackError for a malformed or inconsistent dataset.
#[wasm_bindgen(js_name = pathIsComplete)]
pub fn path_is_complete(
    #[wasm_bindgen(unchecked_param_type = "generated.models.PathDataset | string")]
    dataset: JsValue,
) -> Result<bool, JsValue> {
    Ok(paths(&dataset)?.is_complete())
}

/// Look up a captured path by its original physical identifier.
/// @param dataset - Captured path dataset as an object or canonical JSON string.
/// @param pathId - Nonnegative physical simulation index, independent of the sample ordering.
/// @returns The captured trajectory, or null when the identifier was not retained. Recorded settlements carry an exact decimal string amount and an ISO currency.
/// @throws TypeError for a malformed identifier and FinstackError for inconsistent data.
#[wasm_bindgen(js_name = path, unchecked_return_type = "generated.models.PathDataset['paths'][number] | null")]
pub fn path(
    #[wasm_bindgen(unchecked_param_type = "generated.models.PathDataset | string")]
    dataset: JsValue,
    #[wasm_bindgen(js_name = "pathId", unchecked_param_type = "number")] path_id: JsValue,
) -> Result<JsValue, JsValue> {
    let dataset = paths(&dataset)?;
    to_js_value(&dataset.path(js_uint(&path_id, "pathId")?))
}

/// Get each retained trajectory's last observed coordinate, including early exits.
/// @param dataset - Captured path dataset as an object or canonical JSON string.
/// @param factor - Factor name or zero-based index in the reported coordinate order.
/// @returns Terminal coordinates in physical path order with the selected factor's units.
/// @throws FinstackError for an unknown factor, missing states or an inconsistent dataset.
#[wasm_bindgen(js_name = pathTerminalValues)]
pub fn path_terminal_values(
    #[wasm_bindgen(unchecked_param_type = "generated.models.PathDataset | string")]
    dataset: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number | string")] factor: JsValue,
) -> Result<Float64Array, JsValue> {
    let dataset = paths(&dataset)?;
    let index = if let Some(name) = factor.as_string() {
        dataset
            .factors
            .iter()
            .position(|f| f.name == name)
            .ok_or_else(|| {
                to_js_err(finstack_quant_core::Error::Validation(format!(
                    "unknown factor {name}"
                )))
            })?
    } else {
        js_uint(&factor, "factor")?
    };
    let values = dataset.terminal_values(index).map_err(to_js_err)?;
    Ok(Float64Array::from(values.as_slice()))
}

/// Export states and their observation mask as contiguous arrays.
/// @param dataset - Captured path dataset as an object or canonical JSON string.
/// @returns Row-major path by step by factor values, a path by step presence mask (1 for present), and the padded step count.
/// @throws FinstackError for an inconsistent dataset or an unavailable or oversized projection.
#[wasm_bindgen(js_name = pathDense, unchecked_return_type = "DensePaths")]
pub fn path_dense(
    #[wasm_bindgen(unchecked_param_type = "generated.models.PathDataset | string")]
    dataset: JsValue,
) -> Result<JsValue, JsValue> {
    let (values, mask, steps) = paths(&dataset)?.dense().map_err(to_js_err)?;
    let flags: Vec<u8> = mask.into_iter().map(u8::from).collect();
    let output = Object::new();
    js_set_object_prop(&output, "values", &Float64Array::from(values.as_slice()))?;
    js_set_object_prop(&output, "mask", &Uint8Array::from(flags.as_slice()))?;
    js_set_object_prop(&output, "steps", &to_js_value(&steps)?)?;
    Ok(output.into())
}

/// Run one synchronous price while delivering ordered chunks of a full capture.
/// @param onChunk - Synchronous consumer of each path dataset, in original physical path order. Discard earlier chunks if capture reports an error.
/// @param price - Synchronous zero-argument function making the pricing call with mode "all".
/// @returns The pricing function's result, with the streamed path count in capture.streamed_paths.
/// @throws TypeError for missing callbacks, an async or generator price, or a price returning a thenable or generator object. Pricing exceptions propagate. A consumer that throws, is async or a generator, or returns a thenable or generator object stops delivery and sets capture.error.
#[wasm_bindgen(js_name = withPathChunks, unchecked_return_type = "unknown")]
pub fn with_path_chunks(
    #[wasm_bindgen(
        js_name = "onChunk",
        unchecked_param_type = "(dataset: PathDataset) => void"
    )]
    on_chunk: JsValue,
    #[wasm_bindgen(unchecked_param_type = "() => unknown")] price: JsValue,
) -> Result<JsValue, JsValue> {
    let consumer = on_chunk
        .dyn_into::<Function>()
        .map_err(|_| invalid_type("onChunk", "expected a synchronous function"))?;
    let price = price
        .dyn_into::<Function>()
        .map_err(|_| invalid_type("price", "expected a synchronous function"))?;
    finstack_quant_models::capture::with_path_chunks(
        move |chunk| {
            let deliver = || -> Result<(), JsValue> {
                let dataset = to_js_value(&chunk)?;
                attach_paths(&dataset)?;
                call_sync(&consumer, "onChunk", Some(&dataset))?;
                Ok(())
            };
            deliver().map_err(|err| {
                finstack_quant_core::Error::Validation(format!(
                    "path chunk delivery failed: {err:?}"
                ))
            })
        },
        || call_sync(&price, "price", None),
    )
}

/// Each actual state observation with its physical path ID, time and model factors.
/// @param dataset - Captured path dataset as an object or canonical JSON string.
/// @returns Columnar data in native model units with nulls for unavailable values.
/// @throws FinstackError for malformed data or a failed table projection.
#[wasm_bindgen(js_name = pathPointsTable, unchecked_return_type = "TableEnvelope")]
pub fn path_points_table(
    #[wasm_bindgen(unchecked_param_type = "generated.models.PathDataset | string")]
    dataset: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_table_numeric(&paths(&dataset)?.points_table().map_err(to_js_err)?)
}

/// Model drivers on their simulation grid, separate from contractual observations.
/// @param dataset - Captured path dataset as an object or canonical JSON string.
/// @returns Columnar data in native model units with the physical path ID and model time.
/// @throws FinstackError for malformed data or a failed table projection.
#[wasm_bindgen(js_name = pathSimulationTable, unchecked_return_type = "TableEnvelope")]
pub fn path_simulation_table(
    #[wasm_bindgen(unchecked_param_type = "generated.models.PathDataset | string")]
    dataset: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_table_numeric(&paths(&dataset)?.simulation_table().map_err(to_js_err)?)
}

/// Per-path discounted values and product-specific outcomes in simulation order.
/// @param dataset - Captured path dataset as an object or canonical JSON string.
/// @returns Columnar data in native model units with nulls for unavailable values.
/// @throws FinstackError for malformed data or a failed table projection.
#[wasm_bindgen(js_name = pathOutcomesTable, unchecked_return_type = "TableEnvelope")]
pub fn path_outcomes_table(
    #[wasm_bindgen(unchecked_param_type = "generated.models.PathDataset | string")]
    dataset: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_table_numeric(&paths(&dataset)?.outcomes_table().map_err(to_js_err)?)
}

/// Cross-sectional statistics of every captured coordinate at every knot.
///
/// Twin of Python `PathDataset.statistics`. Paths that stopped early count only at the knots they reached; each row's `count` says how many paths it reads.
/// @param dataset - Captured path dataset as an object or canonical JSON string.
/// @param quantiles - Probabilities in `[0, 1]` of the cross-sectional quantiles to add, each as a column `q` plus its percentage; may be empty.
/// @returns `TableEnvelope` with columns `factor`, `time`, `count`, `mean`, `std_dev`, `min`, `max`, `share_below_zero`, `min_to_date`, `share_below_zero_to_date` and one column per quantile.
/// @throws FinstackError for malformed data, states not retained, paths off one knot grid, or an invalid quantile.
#[wasm_bindgen(js_name = pathDatasetStatistics, unchecked_return_type = "TableEnvelope")]
pub fn path_dataset_statistics(
    #[wasm_bindgen(unchecked_param_type = "generated.models.PathDataset | string")]
    dataset: JsValue,
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] quantiles: JsValue,
) -> Result<JsValue, JsValue> {
    let quantiles = crate::utils::input::js_f64_seq(&quantiles, "quantiles")?;
    to_js_table_numeric(&paths(&dataset)?.statistics(&quantiles).map_err(to_js_err)?)
}

/// Summary of each per-path outcome over the retained paths.
///
/// Twin of Python `PathDataset.outcome_statistics`: one row per outcome (`pv`, `settlement`, `draw_spread_attribution`, `control`, `termination_step`, then named outcomes). The `termination_step` count is the number of paths that stopped early.
/// @param dataset - Captured path dataset as an object or canonical JSON string.
/// @returns `TableEnvelope` with columns `outcome`, `count`, `mean`, `std_dev`, `min`, `q25`, `q50`, `q75` (R7 quartiles), `max`, `zero_count` and `share_zero`.
/// @throws FinstackError for malformed data or non-finite outcomes.
#[wasm_bindgen(js_name = pathOutcomeStatistics, unchecked_return_type = "TableEnvelope")]
pub fn path_outcome_statistics(
    #[wasm_bindgen(unchecked_param_type = "generated.models.PathDataset | string")]
    dataset: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_table_numeric(&paths(&dataset)?.outcome_statistics().map_err(to_js_err)?)
}

/// Count path events by kind.
///
/// Twin of Python `PathDataset.event_counts`: one row per event kind in alphabetical order.
/// @param dataset - Captured path dataset as an object or canonical JSON string.
/// @returns `TableEnvelope` with columns `kind`, `events` (number of events) and `paths` (retained paths recording at least one).
/// @throws FinstackError for malformed data or a count above `u32`.
#[wasm_bindgen(js_name = pathEventCounts, unchecked_return_type = "TableEnvelope")]
pub fn path_event_counts(
    #[wasm_bindgen(unchecked_param_type = "generated.models.PathDataset | string")]
    dataset: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_table_numeric(&paths(&dataset)?.event_counts().map_err(to_js_err)?)
}

/// Economic decisions at their actual observation times, including exercise choices.
/// @param dataset - Captured path dataset as an object or canonical JSON string.
/// @returns Columnar data in native model units with nulls for unavailable values.
/// @throws FinstackError for malformed data or a failed table projection.
#[wasm_bindgen(js_name = pathEventsTable, unchecked_return_type = "TableEnvelope")]
pub fn path_events_table(
    #[wasm_bindgen(unchecked_param_type = "generated.models.PathDataset | string")]
    dataset: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_table_numeric(&paths(&dataset)?.events_table().map_err(to_js_err)?)
}

/// Signed cashflows with distinct event times and payment dates or times.
/// @param dataset - Captured path dataset as an object or canonical JSON string.
/// @returns Columnar data in native model units with nulls for unavailable values.
/// @throws FinstackError for malformed data or a failed table projection.
#[wasm_bindgen(js_name = pathCashflowsTable, unchecked_return_type = "TableEnvelope")]
pub fn path_cashflows_table(
    #[wasm_bindgen(unchecked_param_type = "generated.models.PathDataset | string")]
    dataset: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_table_numeric(&paths(&dataset)?.cashflows_table().map_err(to_js_err)?)
}

/// Lattice states and valuation decisions indexed by original level and node.
/// @param dataset - Captured tree dataset as an object or canonical JSON string.
/// @returns Columnar data in native model units with nulls for unavailable values.
/// @throws FinstackError for malformed data or a failed table projection.
#[wasm_bindgen(js_name = treeNodesTable, unchecked_return_type = "TableEnvelope")]
pub fn tree_nodes_table(
    #[wasm_bindgen(unchecked_param_type = "generated.models.TreeDataset | string")]
    dataset: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_table_numeric(&tree(&dataset)?.nodes_table().map_err(to_js_err)?)
}

/// Visible parent and child identities with their original branch probabilities.
/// @param dataset - Captured tree dataset as an object or canonical JSON string.
/// @returns Columnar data in native model units with nulls for unavailable values.
/// @throws FinstackError for malformed data or a failed table projection.
#[wasm_bindgen(js_name = treeEdgesTable, unchecked_return_type = "TableEnvelope")]
pub fn tree_edges_table(
    #[wasm_bindgen(unchecked_param_type = "generated.models.TreeDataset | string")]
    dataset: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_table_numeric(&tree(&dataset)?.edges_table().map_err(to_js_err)?)
}

/// Economic actions and cashflows at visible lattice nodes.
/// @param dataset - Captured tree dataset as an object or canonical JSON string.
/// @returns Columnar data in native model units with nulls for unavailable values.
/// @throws FinstackError for malformed data or a failed table projection.
#[wasm_bindgen(js_name = treeEventsTable, unchecked_return_type = "TableEnvelope")]
pub fn tree_events_table(
    #[wasm_bindgen(unchecked_param_type = "generated.models.TreeDataset | string")]
    dataset: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_table_numeric(&tree(&dataset)?.events_table().map_err(to_js_err)?)
}
