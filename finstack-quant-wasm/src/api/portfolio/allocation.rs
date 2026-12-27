//! WASM bindings for portfolio strategy weight allocation and replay verification.

use crate::utils::input::{invalid_type, js_object_prop, json_text};
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_portfolio::allocation::{
    self, AllocationCovarianceProvenance, WeightAllocationResult, WeightAllocationSpec,
};
use wasm_bindgen::prelude::*;

/// Reject oversized JSON strings before `json_text` copies them into WASM linear memory.
/// Every UTF-16 code unit encodes to at least 1 UTF-8 byte, so `utf16_len > MAX_WORKSPACE_BYTES`
/// guarantees `WeightAllocationSpec::from_json` / `WeightAllocationResult::from_json` would fail.
fn check_js_string_bytes(value: &JsValue) -> Result<(), JsValue> {
    if let Some(text) = value.dyn_ref::<js_sys::JsString>() {
        let utf16_len = usize::try_from(text.length()).unwrap_or(usize::MAX);
        if utf16_len > finstack_quant_core::math::MAX_WORKSPACE_BYTES {
            return Err(to_js_err(
                finstack_quant_portfolio::Error::contract_limit_exceeded(
                    "allocation workspace bytes",
                    utf16_len,
                    finstack_quant_core::math::MAX_WORKSPACE_BYTES,
                ),
            ));
        }
    }
    Ok(())
}

/// Cache the intrinsic `%TypedArray%.prototype.length` getter so own-property
/// shadowing (`Object.defineProperty(arr, "length", { value: 1 })`) cannot hide
/// the underlying `[[ArrayLength]]` slot from pre-deserialization bounds checks.
fn typed_array_length_getter() -> Option<js_sys::Function> {
    thread_local! {
        static GETTER: std::cell::OnceCell<Option<js_sys::Function>> =
            const { std::cell::OnceCell::new() };
    }
    GETTER.with(|slot| {
        slot.get_or_init(|| {
            let sample = js_sys::Uint8Array::new_with_length(0);
            let uint8_proto = js_sys::Object::get_prototype_of(&sample);
            let typed_array_proto = js_sys::Object::get_prototype_of(&uint8_proto);
            let descriptor = js_sys::Object::get_own_property_descriptor(
                &typed_array_proto,
                &JsValue::from("length"),
            );
            if !descriptor.is_object() {
                return None;
            }
            js_sys::Reflect::get(&descriptor, &JsValue::from("get"))
                .ok()?
                .dyn_into::<js_sys::Function>()
                .ok()
        })
        .clone()
    })
}

fn check_js_sequence_len(value: &JsValue, label: &str) -> Result<Option<usize>, JsValue> {
    if value.dyn_ref::<js_sys::DataView>().is_some() {
        return Err(invalid_type(label, "DataView is not a JSON sequence"));
    }
    let width = if js_sys::Array::is_array(value) {
        js_object_prop(&js_sys::Object::from(value.clone()), "length")
            .map_err(|_| invalid_type(label, "cannot read sequence length"))?
    } else if js_sys::ArrayBuffer::is_view(value) {
        let getter = typed_array_length_getter()
            .ok_or_else(|| invalid_type(label, "cannot resolve typed array length getter"))?;
        getter
            .call0(value)
            .map_err(|_| invalid_type(label, "DataView is not a JSON sequence"))?
    } else {
        return Ok(None);
    };
    let Some(n) = width.as_f64() else {
        return Err(invalid_type(label, "sequence length must be a number"));
    };
    if !n.is_finite() || n < 0.0 || n.fract() != 0.0 {
        return Err(invalid_type(
            label,
            "sequence length must be a non-negative integer",
        ));
    }
    let len = if n >= usize::MAX as f64 {
        usize::MAX
    } else {
        n as usize
    };
    Ok(Some(len))
}

// The strict JSON bridge copies JS arrays. Bound covariance axes, typed arrays,
// sample dates, sleeve counts, and cumulative strategy return histories first
// so oversized inputs cannot materialize in WASM memory.
fn check_allocation_spec_axes(spec: &JsValue) -> Result<(), JsValue> {
    if !spec.is_object() {
        return Ok(());
    }
    let root_obj = js_sys::Object::from(spec.clone());
    if let Ok(covariance) = js_object_prop(&root_obj, "covariance")
        && covariance.is_object()
    {
        let cov_obj = js_sys::Object::from(covariance);
        for axis in ["strategy_ids", "column_ids"] {
            if let Ok(ids) = js_object_prop(&cov_obj, axis)
                && let Some(n) = check_js_sequence_len(&ids, axis)?
            {
                AllocationCovarianceProvenance::check_shape(n, n).map_err(to_js_err)?;
            }
        }
        if let Ok(values) = js_object_prop(&cov_obj, "values")
            && let Some(n) = check_js_sequence_len(&values, "covariance.values")?
        {
            AllocationCovarianceProvenance::check_shape(n, n).map_err(to_js_err)?;
            if js_sys::Array::is_array(&values) {
                for idx in 0..n {
                    let row = js_sys::Reflect::get(&values, &JsValue::from(idx as u32)).map_err(
                        |_| invalid_type("covariance.values", "cannot read covariance row"),
                    )?;
                    if let Some(columns) = check_js_sequence_len(&row, "covariance.values")? {
                        AllocationCovarianceProvenance::check_shape(columns, columns)
                            .map_err(to_js_err)?;
                        AllocationCovarianceProvenance::check_shape(n, columns)
                            .map_err(to_js_err)?;
                    }
                }
            }
        }
    }
    if let Ok(sample) = js_object_prop(&root_obj, "sample")
        && sample.is_object()
        && let Ok(dates) = js_object_prop(&js_sys::Object::from(sample), "dates")
        && let Some(len) = check_js_sequence_len(&dates, "sample.dates")?
    {
        // `inverse_volatility` requires `returns.len() == dates.len() - 1` for >= 1 strategy.
        WeightAllocationSpec::check_workspace_budget(1, len.saturating_sub(1))
            .map_err(to_js_err)?;
    }
    if let Ok(strategies) = js_object_prop(&root_obj, "strategies")
        && let Some(count) = check_js_sequence_len(&strategies, "strategies")?
    {
        WeightAllocationSpec::check_sleeve_count(count).map_err(to_js_err)?;
        if js_sys::Array::is_array(&strategies) {
            let mut total_returns = 0usize;
            for idx in 0..count {
                let row = js_sys::Reflect::get(&strategies, &JsValue::from(idx as u32))
                    .map_err(|_| invalid_type("strategies", "cannot read strategy row"))?;
                if row.is_object()
                    && let Ok(returns) = js_object_prop(&js_sys::Object::from(row), "returns")
                    && let Some(len) = check_js_sequence_len(&returns, "strategies.returns")?
                {
                    total_returns = total_returns.saturating_add(len);
                    WeightAllocationSpec::check_workspace_budget(count, total_returns)
                        .map_err(to_js_err)?;
                }
            }
        }
    }
    Ok(())
}

/// Allocate strategy weights and exact capital amounts from a `WeightAllocationSpec`.
///
/// Returns the `WeightAllocationResult` object (complete replay `source`, `scheme`, per-strategy
/// `allocations` with exact canonical `capital` strings and `capital_f64`
/// presentation views, and portfolio/solver `diagnostics`). Exact fixed weights
/// and risk budgets must each sum exactly to `1` in their respective schemes.
/// Inverse volatility requires aligned dates, sampling, cutoff date, return
/// basis, currency and treatment of fees and flows. Risk budgeting requires
/// both `strategy_ids` and `column_ids` in sleeve order, the covariance matrix,
/// horizon, source, currency, return basis and cutoff date. It uses deterministic cyclic coordinate
/// descent on strictly positive-definite active correlation blocks while
/// admitting singular inactive sleeves.
/// @param spec - `WeightAllocationSpec` object or JSON selecting the allocation scheme, exact `total_capital`, explicit `capital_decimal_places`, strategy inputs, and required provenance metadata.
/// @returns The allocation with its ordered source request, exact decimal capital strings and checked diagnostics.
///
/// # Errors
///
/// Throws a `TypeError` (kind `invalid_type`) if `spec` is not a JSON string
/// or plain object, a `FinstackError` with kind `validation` if it violates
/// the `WeightAllocationSpec` schema, scheme separation, aligned sample rules,
/// exact sum checks, matrix size or work limits, or active-block positive definiteness, and a
/// `FinstackError` with kind `computation` if positive weights/capitals
/// overflow or underflow or risk-budget solver sweeps are exhausted.
#[wasm_bindgen(js_name = allocateWeights, unchecked_return_type = "WeightAllocationResult")]
pub fn allocate_weights(
    #[wasm_bindgen(unchecked_param_type = "WeightAllocationSpec | string")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    check_js_string_bytes(&spec)?;
    check_allocation_spec_axes(&spec)?;
    let spec = {
        let text = json_text(&spec, "spec")?;
        WeightAllocationSpec::from_json(&text).map_err(to_js_err)?
    };
    let result = allocation::allocate_weights(&spec).map_err(to_js_err)?;
    to_js_value(&result)
}

/// Replay the original allocation once and verify every ordered row and diagnostic.
///
/// @param result - Allocation result or JSON text including its complete source request, ordered rows, exact decimal amounts and solver diagnostics.
/// @returns The verified `WeightAllocationResult` object, including its source.
/// @throws A TypeError with kind invalid_type for unsupported inputs, or a FinstackError with kind validation if decoding, size checks or replay fail.
#[wasm_bindgen(js_name = validateWeightAllocationResult, unchecked_return_type = "WeightAllocationResult")]
pub fn validate_weight_allocation_result(
    #[wasm_bindgen(unchecked_param_type = "WeightAllocationResult | string")] result: JsValue,
) -> Result<JsValue, JsValue> {
    check_js_string_bytes(&result)?;
    if result.is_object() {
        let obj = js_sys::Object::from(result.clone());
        let source = js_object_prop(&obj, "source")
            .map_err(|_| invalid_type("source", "cannot read allocation property"))?;
        check_allocation_spec_axes(&source)?;
        if let Ok(allocations) = js_object_prop(&obj, "allocations")
            && let Some(len) = check_js_sequence_len(&allocations, "allocations")?
        {
            WeightAllocationSpec::check_sleeve_count(len).map_err(to_js_err)?;
        }
    }
    let verified = {
        let text = json_text(&result, "result")?;
        WeightAllocationResult::from_json(&text).map_err(to_js_err)?
    };
    to_js_value(&verified)
}
