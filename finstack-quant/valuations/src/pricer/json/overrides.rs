//! Pricing-override JSON patching, validation, and envelope decoding.

use crate::instruments::Instrument;
use crate::instruments::envelope::instrument_load_error;
use crate::instruments::json_loader::InstrumentEnvelope;
use crate::instruments::pricing_overrides::{InstrumentPricingOverrides, MetricPricingOverrides};
use finstack_quant_core::Error;
use finstack_quant_core::contract::LoadLimits;
use serde_json::{Map, Value};

/// Suffix `[instrument=<id>]` to an error message when an id is known.
fn with_id_suffix(message: String, id: Option<&str>) -> String {
    match id {
        Some(id) => format!("{message} [instrument={id}]"),
        None => message,
    }
}

/// Validate a JSON override patch as an object matching `T`'s schema without
/// materializing absent defaults into the patch (key presence determines which
/// stored fields are replaced).
fn validate_override_patch<T: serde::de::DeserializeOwned>(
    patch: &Map<String, Value>,
    field_name: &str,
    id: Option<&str>,
) -> finstack_quant_core::Result<()> {
    let _: T = T::deserialize(patch).map_err(|error| {
        Error::Validation(with_id_suffix(
            format!("invalid {field_name} JSON: {error}"),
            id,
        ))
    })?;
    Ok(())
}

fn validate_metric_patch(
    patch: &Map<String, Value>,
    id: Option<&str>,
) -> finstack_quant_core::Result<()> {
    validate_override_patch::<MetricPricingOverrides>(patch, "metric_pricing_overrides", id)
}

fn apply_validated_override_patch<T>(
    current: &mut T,
    patch: &Map<String, Value>,
    field_name: &str,
    id: &str,
    merge: fn(&mut Value, &Map<String, Value>),
) -> finstack_quant_core::Result<()>
where
    T: serde::Serialize + serde::de::DeserializeOwned,
{
    let error = |error: serde_json::Error| {
        Error::Validation(with_id_suffix(
            format!("invalid {field_name} JSON: {error}"),
            Some(id),
        ))
    };
    let mut value = serde_json::to_value(&*current).map_err(error)?;
    merge(&mut value, patch);
    *current = serde_json::from_value(value).map_err(error)?;
    Ok(())
}

pub(super) fn apply_metric_pricing_overrides(
    instrument: &mut dyn Instrument,
    patch: &Map<String, Value>,
) -> finstack_quant_core::Result<()> {
    validate_metric_patch(patch, Some(instrument.id()))?;
    apply_validated_metric_patch(instrument, Some(patch))
}

fn apply_validated_metric_patch(
    instrument: &mut dyn Instrument,
    pending_patch: Option<&Map<String, Value>>,
) -> finstack_quant_core::Result<()> {
    let id = instrument.id().to_owned();
    let current = instrument
        .get_metric_pricing_overrides_mut()
        .ok_or_else(|| {
            Error::Validation(with_id_suffix(
                "instrument does not support metric pricing overrides".into(),
                Some(&id),
            ))
        })?;
    if let Some(patch) = pending_patch {
        apply_validated_override_patch(
            current,
            patch,
            "metric_pricing_overrides",
            &id,
            merge_metric_override_values,
        )?;
    }
    Ok(())
}

pub(super) fn apply_instrument_pricing_overrides(
    instrument: &mut dyn Instrument,
    patch: &Value,
) -> finstack_quant_core::Result<()> {
    let id = instrument.id().to_owned();
    let current = instrument
        .get_instrument_pricing_overrides_mut()
        .ok_or_else(|| {
            Error::Validation(with_id_suffix(
                "instrument does not support instrument pricing overrides".into(),
                Some(&id),
            ))
        })?;
    let patch = patch.as_object().ok_or_else(|| {
        Error::Validation(with_id_suffix(
            "instrument pricing overrides must be an object".into(),
            Some(&id),
        ))
    })?;
    validate_override_patch::<InstrumentPricingOverrides>(
        patch,
        "instrument_pricing_overrides",
        Some(&id),
    )?;
    apply_validated_override_patch(
        current,
        patch,
        "instrument_pricing_overrides",
        &id,
        merge_override_values,
    )
}

fn merge_metric_override_values(current: &mut Value, patch: &Map<String, Value>) {
    let Some(current) = current.as_object_mut() else {
        *current = Value::Object(patch.clone());
        return;
    };
    for (key, value) in patch {
        if key == "bump_config"
            && let Some(bump) = value.as_object()
            && let Some(existing) = current.get_mut(key)
            && existing.is_object()
        {
            merge_override_values(existing, bump);
        } else {
            current.insert(key.clone(), value.clone());
        }
    }
}

fn merge_override_values(current: &mut Value, patch: &Map<String, Value>) {
    let Some(current) = current.as_object_mut() else {
        *current = Value::Object(patch.clone());
        return;
    };
    for (key, value) in patch {
        let existing = current.entry(key.clone()).or_insert(Value::Null);
        if let Some(object) = value.as_object() {
            merge_override_values(existing, object);
        } else {
            *existing = value.clone();
        }
    }
}

fn raw_metric_overrides_mut(document: &mut Value) -> Option<&mut Value> {
    let pointer = if document.pointer("/instrument/type").and_then(Value::as_str)
        == Some("structured_credit_tranche")
    {
        "/instrument/spec/deal/metric_pricing_overrides"
    } else {
        "/instrument/spec/metric_pricing_overrides"
    };
    document.pointer_mut(pointer)
}

pub(super) fn decode_envelope_with_metric_overrides(
    mut document: Value,
    limits: &LoadLimits,
    metric_pricing_overrides: Option<&Map<String, Value>>,
) -> finstack_quant_core::Result<InstrumentEnvelope> {
    let Some(patch) = metric_pricing_overrides else {
        return InstrumentEnvelope::decode_value(document, limits).map_err(instrument_load_error);
    };

    let id = document
        .pointer("/instrument/spec/id")
        .and_then(Value::as_str);
    validate_metric_patch(patch, id)?;

    // If the wire envelope carries an un-deserializable or invalid stored
    // `metric_pricing_overrides` object that the caller's patch repairs before
    // validation, patch that object in place so decoding can proceed. The
    // decoded instrument retains the repaired controls.
    let pending_patch = if let Some(existing) = raw_metric_overrides_mut(&mut document)
        && existing.is_object()
        && serde_json::from_value::<MetricPricingOverrides>(existing.clone())
            .map_or(true, |overrides| overrides.validate().is_err())
    {
        merge_metric_override_values(existing, patch);
        None
    } else {
        Some(patch)
    };

    let mut envelope =
        InstrumentEnvelope::decode_value(document, limits).map_err(instrument_load_error)?;
    apply_validated_metric_patch(envelope.instrument.as_dyn_instrument_mut(), pending_patch)?;
    Ok(envelope)
}
