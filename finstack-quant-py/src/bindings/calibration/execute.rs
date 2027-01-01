//! Calibration execution, dry-run, validation, and exception mapping.

use super::envelope::PyCalibrationEnvelope;
use super::report::PyCalibrationValidationReport;
use super::result::PyCalibrationResult;
use crate::bindings::core::market_data::context::PyMarketContext;
use crate::bindings::extract::extract_instrument;
use crate::bindings::json_bridge::encode_python_json;
use crate::errors::{calibration_envelope_to_py, calibration_execute_to_py};
use finstack_quant_calibration::api::engine;
use finstack_quant_calibration::api::schema::CalibrationEnvelope;
use finstack_quant_calibration::api::validate as validate_api;
use finstack_quant_valuations::instruments::rates::swaption::BermudanSwaption;
use pyo3::prelude::*;
use pyo3::types::PyDict;

/// Strictly parse envelope JSON through the Rust loader, surfacing contract
/// diagnostics.
pub(super) fn parse_envelope(py: Python<'_>, json: &str) -> PyResult<CalibrationEnvelope> {
    py.detach(|| validate_api::parse_envelope(json))
        .map_err(|error| calibration_envelope_to_py(py, error))
}

/// Extract a typed envelope from `CalibrationEnvelope | dict`.
///
/// Let the same loader as `CalibrationEnvelope.from_json` own all contract
/// checks so resource limits also produce structured envelope diagnostics.
fn extract_envelope(py: Python<'_>, obj: &Bound<'_, PyAny>) -> PyResult<CalibrationEnvelope> {
    if let Ok(envelope) = obj.cast::<PyCalibrationEnvelope>() {
        return Ok(envelope.borrow().inner.clone());
    }
    let dict = obj.cast::<PyDict>().map_err(|_| {
        crate::errors::type_error(
            "expected a CalibrationEnvelope or an envelope dict; load JSON text with CalibrationEnvelope.from_json",
        )
    })?;
    parse_envelope(py, &encode_python_json(py, dict.as_any())?)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._execute", "validate_calibration")]
#[pyfunction]
#[pyo3(text_signature = "(envelope)")]
pub(super) fn validate_calibration(
    py: Python<'_>,
    envelope: &Bound<'_, PyAny>,
) -> PyResult<PyCalibrationEnvelope> {
    let envelope = extract_envelope(py, envelope)?;
    py.detach(|| validate_api::validate_calibration(&envelope))
        .map_err(|error| calibration_envelope_to_py(py, error))?;
    Ok(PyCalibrationEnvelope::from_inner(envelope))
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._execute", "dry_run")]
#[pyfunction]
#[pyo3(text_signature = "(envelope)")]
pub(super) fn dry_run(
    py: Python<'_>,
    envelope: &Bound<'_, PyAny>,
) -> PyResult<PyCalibrationValidationReport> {
    let envelope = extract_envelope(py, envelope)?;
    Ok(PyCalibrationValidationReport::from_inner(
        py.detach(|| validate_api::validate(&envelope)),
    ))
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._execute", "calibrate")]
#[pyfunction]
#[pyo3(text_signature = "(envelope)")]
pub(super) fn calibrate(
    py: Python<'_>,
    envelope: &Bound<'_, PyAny>,
) -> PyResult<PyCalibrationResult> {
    let envelope = extract_envelope(py, envelope)?;
    // Release the GIL for the duration of the solver: calibration can run for seconds.
    // `ExecuteError` is a large enum; box it so the closure result stays small.
    let result = py
        .detach(move || engine::calibrate(&envelope).map_err(Box::new))
        .map_err(|e| calibration_execute_to_py(py, *e))?;
    Ok(PyCalibrationResult::from_inner(result))
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._execute", "calibrate_bermudan_lmm_base_vol")]
#[pyfunction]
#[pyo3(text_signature = "(instrument, market, as_of)")]
pub(super) fn calibrate_bermudan_lmm_base_vol(
    py: Python<'_>,
    instrument: &Bound<'_, PyAny>,
    market: PyRef<'_, PyMarketContext>,
    as_of: &Bound<'_, PyAny>,
) -> PyResult<f64> {
    let instrument = extract_instrument(instrument)?;
    let market = market.inner.clone();
    let as_of = crate::bindings::date_utils::py_to_date(as_of)?;
    py.detach(move || {
        let swaption = BermudanSwaption::try_from(instrument.into_instrument_json()?)?;
        finstack_quant_calibration::calibrate_bermudan_lmm_base_vol(&swaption, &market, as_of)
    })
    .map_err(crate::errors::core_to_py)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._execute", "calibrate_bermudan_lmm_base_vol_with_config")]
#[pyfunction]
#[pyo3(text_signature = "(instrument, market, as_of, displacement, loading_profile)")]
pub(super) fn calibrate_bermudan_lmm_base_vol_with_config(
    py: Python<'_>,
    instrument: &Bound<'_, PyAny>,
    market: PyRef<'_, PyMarketContext>,
    as_of: &Bound<'_, PyAny>,
    displacement: f64,
    loading_profile: &Bound<'_, PyAny>,
) -> PyResult<f64> {
    let instrument = extract_instrument(instrument)?;
    let market = market.inner.clone();
    let as_of = crate::bindings::date_utils::py_to_date(as_of)?;
    let loading_profile: finstack_quant_valuations::instruments::pricing_overrides::LmmLoadingProfile =
        crate::bindings::json_bridge::py_to_serde(py, loading_profile, "loading_profile")?;
    py.detach(move || {
        let swaption = BermudanSwaption::try_from(instrument.into_instrument_json()?)?;
        finstack_quant_calibration::calibrate_bermudan_lmm_base_vol_with_config(
            &swaption,
            &market,
            as_of,
            displacement,
            loading_profile,
        )
    })
    .map_err(crate::errors::core_to_py)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._execute", "quote_coordinates")]
#[pyfunction]
#[pyo3(text_signature = "(market, curve_id)")]
pub(super) fn quote_coordinates<'py>(
    py: Python<'py>,
    market: PyRef<'_, PyMarketContext>,
    curve_id: &str,
) -> PyResult<Bound<'py, PyAny>> {
    let coordinates =
        finstack_quant_calibration::recalibration::quote_coordinates(&market.inner, curve_id)
            .map_err(crate::errors::core_to_py)?;
    crate::bindings::json_bridge::serde_to_py(py, &coordinates)
}
