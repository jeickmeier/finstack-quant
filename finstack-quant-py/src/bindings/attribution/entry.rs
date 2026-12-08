//! P&L attribution entry points and JSON helpers.

use crate::bindings::attribution::pnl_attribution::PyPnlAttribution;
use crate::bindings::attribution::result_envelope::PyAttributionResultEnvelope;
use crate::bindings::attribution::return_contribution::{
    PyReturnContributionResult, extract_return_contribution_spec,
};
use crate::bindings::core::currency::{PyCurrency, extract_currency};
use crate::bindings::core::market_data::context::PyMarketContext;
use crate::bindings::core::money::PyMoney;
use crate::bindings::date_utils::{date_to_py, py_to_date};
use crate::bindings::extract::{extract_instrument, parse_label};
use crate::bindings::json_bridge::{extract_typed_or_serde, opt_py_to_serde, py_to_serde};
use crate::bindings::macros::{py_getters, py_py_getters, serde_getters, serde_repr, wire_methods};
use crate::bindings::models::factor::credit::PyCreditFactorModel;
use crate::bindings::pydoc::pydoc;
use crate::errors::{core_to_py, serde_json_to_py, value_error};
use finstack_quant_attribution::{
    AttributionEnvelope, AttributionInputs, AttributionMethod, AttributionOptions, AttributionSpec,
};
use finstack_quant_core::market_data::context::{MarketContext, MarketContextState};
use finstack_quant_valuations::pricer::ParsedInstrument;
use pyo3::prelude::*;
use pyo3::types::{PyBool, PyDict};

/// Prepare a typed instrument or canonical envelope dict for attribution.
fn prepare_instrument(obj: &Bound<'_, PyAny>) -> PyResult<ParsedInstrument> {
    extract_instrument(obj)?
        .into_parsed(None, None)
        .map_err(core_to_py)
}

/// Read canonical selector strings directly and decode structured wire methods.
///
/// # Arguments
/// * `method` - A canonical method string or a tagged object with method options.
/// * `label` - The argument name to include in any decoding error.
pub(in crate::bindings) fn extract_attribution_method(
    method: &Bound<'_, PyAny>,
    label: &str,
) -> PyResult<AttributionMethod> {
    if let Ok(text) = method.extract::<std::borrow::Cow<'_, str>>() {
        return parse_label(&text, label);
    }
    py_to_serde(method.py(), method, label)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._entry", "AttributionInputs")]
#[pyclass(
    name = "AttributionInputs",
    module = "finstack_quant.attribution",
    frozen,
    skip_from_py_object
)]
pub(super) struct PyAttributionInputs {
    market_t0: MarketContext,
    market_t1: MarketContext,
    options: AttributionOptions,
}

enum AttributionWireError {
    MarketSnapshot(finstack_quant_core::Error),
    Core(finstack_quant_core::Error),
    Json(serde_json::Error),
}

impl PyAttributionInputs {
    fn to_wire_raw(&self) -> Result<AttributionInputs, finstack_quant_core::Error> {
        Ok(AttributionInputs {
            market_t0: MarketContextState::try_from(&self.market_t0)?,
            market_t1: MarketContextState::try_from(&self.market_t1)?,
            options: self.options.clone(),
        })
    }

    fn to_wire(&self) -> PyResult<AttributionInputs> {
        self.to_wire_raw().map_err(|error| {
            value_error(format!(
                "invalid AttributionInputs market snapshot: {error}"
            ))
        })
    }

    fn encode_json(&self, py: Python<'_>) -> PyResult<String> {
        py.detach(|| {
            let wire = self
                .to_wire_raw()
                .map_err(AttributionWireError::MarketSnapshot)?;
            serde_json::to_string(&wire).map_err(AttributionWireError::Json)
        })
        .map_err(|error| match error {
            AttributionWireError::MarketSnapshot(err) => {
                value_error(format!("invalid AttributionInputs market snapshot: {err}"))
            }
            AttributionWireError::Core(err) => core_to_py(err),
            AttributionWireError::Json(err) => {
                serde_json_to_py(err, "failed to serialize AttributionInputs")
            }
        })
    }

    fn decode_json(py: Python<'_>, json: &str) -> PyResult<Self> {
        py.detach(|| {
            let wire: AttributionInputs =
                serde_json::from_str(json).map_err(AttributionWireError::Json)?;
            let market_t0 =
                MarketContext::try_from(wire.market_t0).map_err(AttributionWireError::Core)?;
            let market_t1 =
                MarketContext::try_from(wire.market_t1).map_err(AttributionWireError::Core)?;
            Ok(Self {
                market_t0,
                market_t1,
                options: wire.options,
            })
        })
        .map_err(|error| match error {
            AttributionWireError::Json(err) => {
                serde_json_to_py(err, "invalid AttributionInputs JSON")
            }
            AttributionWireError::MarketSnapshot(err) | AttributionWireError::Core(err) => {
                core_to_py(err)
            }
        })
    }
}

wire_methods!(
    PyAttributionInputs,
    "AttributionInputs",
    module = "finstack_quant.attribution._entry",
    encode = encode_json,
    decode = decode_json
);

#[pymethods]
impl PyAttributionInputs {
    #[doc = pydoc!("finstack_quant.attribution._entry", "AttributionInputs.__init__")]
    #[new]
    #[pyo3(
        signature = (market_t0, market_t1, as_of_t0, as_of_t1, method, **options),
        text_signature = "(market_t0, market_t1, as_of_t0, as_of_t1, method, *, model_params_t0=None, tolerance_abs=None, tolerance_pct=None, metrics=None, strict_validation=None, rounding_scale=None, rate_bump_bp=None, target_currency=None, execution_policy=None, credit_factor_model=None, credit_factor_detail_options=None, full_cross_attribution=False)"
    )]
    fn new<'py>(
        market_t0: &Bound<'py, PyMarketContext>,
        market_t1: &Bound<'py, PyMarketContext>,
        as_of_t0: &Bound<'py, PyAny>,
        as_of_t1: &Bound<'py, PyAny>,
        method: &Bound<'py, PyAny>,
        options: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<Self> {
        let py = method.py();
        let as_of_t0 = py_to_date(as_of_t0)?;
        let as_of_t1 = py_to_date(as_of_t1)?;
        let market_t0 = market_t0.try_borrow()?.inner.clone();
        let market_t1 = market_t1.try_borrow()?.inner.clone();
        let mut controls = AttributionOptions::new(
            as_of_t0,
            as_of_t1,
            extract_attribution_method(method, "AttributionInputs.method")?,
        );
        for (key, value) in options.into_iter().flat_map(PyDictMethods::iter) {
            let key = key.extract::<String>()?;
            let label = format!("AttributionInputs.{key}");
            let supplied = Some(&value);
            match key.as_str() {
                "model_params_t0" => {
                    controls.model_params_t0 = opt_py_to_serde(py, supplied, &label)?
                }
                "tolerance_abs" => controls.tolerance_abs = opt_py_to_serde(py, supplied, &label)?,
                "tolerance_pct" => controls.tolerance_pct = opt_py_to_serde(py, supplied, &label)?,
                "metrics" => controls.metrics = opt_py_to_serde(py, supplied, &label)?,
                "strict_validation" => {
                    controls.strict_validation = opt_py_to_serde(py, supplied, &label)?
                }
                "rounding_scale" => {
                    controls.rounding_scale = opt_py_to_serde(py, supplied, &label)?
                }
                "rate_bump_bp" => controls.rate_bump_bp = opt_py_to_serde(py, supplied, &label)?,
                "target_currency" if value.is_none() => controls.target_currency = None,
                "target_currency" => controls.target_currency = Some(extract_currency(&value)?),
                "execution_policy" => {
                    controls.execution_policy = opt_py_to_serde(py, supplied, &label)?
                }
                "credit_factor_model" if value.is_none() => {}
                "credit_factor_model" => {
                    let model =
                        extract_typed_or_serde(&value, &label, |model: &PyCreditFactorModel| {
                            model.inner.clone()
                        })?;
                    controls.credit_factor_model = Some(Box::new(model));
                }
                "credit_factor_detail_options" => {
                    controls.credit_factor_detail_options =
                        opt_py_to_serde(py, supplied, &label)?.unwrap_or_default();
                }
                "full_cross_attribution" => {
                    controls.full_cross_attribution = match value.cast::<PyBool>() {
                        Ok(flag) => flag.is_true(),
                        Err(_) => py_to_serde(py, &value, &label)?,
                    };
                }
                _ => {
                    return Err(value_error(format!(
                        "invalid AttributionInputs: unknown field `{key}`"
                    )));
                }
            }
        }
        Ok(Self {
            market_t0,
            market_t1,
            options: controls,
        })
    }

    fn __repr__(&self) -> String {
        crate::bindings::repr_support::repr_id_first_from_serde("AttributionInputs", &self.options)
    }
}

py_getters!(PyAttributionInputs("AttributionInputs", module = "finstack_quant.attribution._entry") |s| {
    market_t0 -> PyMarketContext = PyMarketContext::from_inner(s.market_t0.clone());
    market_t1 -> PyMarketContext = PyMarketContext::from_inner(s.market_t1.clone());
    tolerance_abs -> Option<f64> = s.options.tolerance_abs;
    tolerance_pct -> Option<f64> = s.options.tolerance_pct;
    metrics -> Option<Vec<String>> = s.options.metrics.clone();
    strict_validation -> Option<bool> = s.options.strict_validation;
    rounding_scale -> Option<u32> = s.options.rounding_scale;
    rate_bump_bp -> Option<f64> = s.options.rate_bump_bp;
    target_currency -> Option<PyCurrency> = s.options.target_currency.map(PyCurrency::from_inner);
    credit_factor_model -> Option<PyCreditFactorModel> = s
        .options
        .credit_factor_model
        .as_deref()
        .cloned()
        .map(PyCreditFactorModel::from_inner);
    full_cross_attribution -> bool = s.options.full_cross_attribution;
});
py_py_getters!(PyAttributionInputs("AttributionInputs", module = "finstack_quant.attribution._entry") |s, py, 'py| {
    as_of_t0 -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.options.as_of_t0);
    as_of_t1 -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.options.as_of_t1);
});
serde_getters!(
    PyAttributionInputs(
        "AttributionInputs",
        module = "finstack_quant.attribution._entry"
    ) | s
        | {
            method = &s.options.method;
            model_params_t0 = &s.options.model_params_t0;
            execution_policy = &s.options.execution_policy;
            credit_factor_detail_options = &s.options.credit_factor_detail_options;
        }
);

#[doc = pydoc!("finstack_quant.attribution._entry", "AttributionEnvelope")]
#[pyclass(
    name = "AttributionEnvelope",
    module = "finstack_quant.attribution",
    frozen,
    skip_from_py_object
)]
pub(super) struct PyAttributionEnvelope {
    inner: AttributionEnvelope,
}

serde_repr!(PyAttributionEnvelope, "AttributionEnvelope");
wire_methods!(
    PyAttributionEnvelope,
    AttributionEnvelope,
    "AttributionEnvelope",
    module = "finstack_quant.attribution._entry",
    rust_json
);

#[pymethods]
impl PyAttributionEnvelope {
    #[doc = pydoc!("finstack_quant.attribution._entry", "AttributionEnvelope.__init__")]
    #[new]
    fn new(instrument: &Bound<'_, PyAny>, inputs: &PyAttributionInputs) -> PyResult<Self> {
        let instrument = extract_instrument(instrument)?
            .into_instrument_json()
            .map_err(core_to_py)?;
        Ok(Self {
            inner: AttributionEnvelope::new(AttributionSpec {
                instrument,
                inputs: inputs.to_wire()?,
            }),
        })
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._entry", "attribute_pnl")]
#[pyfunction]
#[pyo3(signature = (instrument, inputs))]
pub(super) fn attribute_pnl(
    py: Python<'_>,
    instrument: &Bound<'_, PyAny>,
    inputs: &PyAttributionInputs,
) -> PyResult<PyPnlAttribution> {
    let instrument = prepare_instrument(instrument)?;
    // Execution turns a Rust panic into `Error::Internal` so it
    // surfaces as a catchable `RuntimeError` rather than a
    // `pyo3_runtime.PanicException` (a `BaseException`).
    let mut rows = py
        .detach(|| {
            finstack_quant_attribution::attribute_pnl_many(
                &inputs.options,
                &inputs.market_t0,
                &inputs.market_t1,
                vec![instrument],
            )
        })
        .map_err(core_to_py)?;
    let inner = rows.pop().ok_or_else(|| {
        core_to_py(finstack_quant_core::Error::Internal(
            "single-instrument attribution returned no result".into(),
        ))
    })?;
    Ok(PyPnlAttribution { inner })
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._entry", "attribute_pnl_many")]
#[pyfunction]
#[pyo3(signature = (inputs, instruments))]
pub(super) fn attribute_pnl_many(
    py: Python<'_>,
    inputs: &PyAttributionInputs,
    instruments: Vec<Bound<'_, PyAny>>,
) -> PyResult<Vec<PyPnlAttribution>> {
    let payloads = instruments
        .iter()
        .map(prepare_instrument)
        .collect::<PyResult<Vec<_>>>()?;
    let attributions = py
        .detach(|| {
            finstack_quant_attribution::attribute_pnl_many(
                &inputs.options,
                &inputs.market_t0,
                &inputs.market_t1,
                payloads,
            )
        })
        .map_err(core_to_py)?;
    Ok(attributions
        .into_iter()
        .map(|inner| PyPnlAttribution { inner })
        .collect())
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._entry", "pnl_bridge")]
#[pyfunction]
#[pyo3(signature = (instrument, market_t0, market_t1, as_of_t0, as_of_t1, target_currency))]
pub(crate) fn pnl_bridge(
    py: Python<'_>,
    instrument: &Bound<'_, PyAny>,
    market_t0: PyRef<'_, PyMarketContext>,
    market_t1: PyRef<'_, PyMarketContext>,
    as_of_t0: &Bound<'_, PyAny>,
    as_of_t1: &Bound<'_, PyAny>,
    target_currency: &Bound<'_, PyAny>,
) -> PyResult<PyMoney> {
    let instrument: std::sync::Arc<dyn finstack_quant_valuations::instruments::Instrument> =
        std::sync::Arc::from(prepare_instrument(instrument)?.into_boxed());
    let market_t0 = &market_t0.inner;
    let market_t1 = &market_t1.inner;
    let as_of_t0 = py_to_date(as_of_t0)?;
    let as_of_t1 = py_to_date(as_of_t1)?;
    let currency = extract_currency(target_currency)?;
    let pnl = py
        .detach(|| {
            finstack_quant_attribution::pnl_bridge(
                &instrument,
                market_t0,
                market_t1,
                as_of_t0,
                as_of_t1,
                currency,
            )
        })
        .map_err(core_to_py)?;
    Ok(PyMoney::from_inner(pnl))
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._entry", "attribute_pnl_envelope")]
#[pyfunction]
pub(super) fn attribute_pnl_envelope(
    py: Python<'_>,
    envelope: &PyAttributionEnvelope,
) -> PyResult<PyAttributionResultEnvelope> {
    let envelope = &envelope.inner;
    let inner = py
        .detach(|| finstack_quant_attribution::attribute_pnl_envelope(envelope))
        .map_err(core_to_py)?;
    Ok(PyAttributionResultEnvelope { inner })
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._entry", "attribute_return_contribution")]
#[pyfunction]
#[pyo3(signature = (spec, as_of=None, weighting=None, factors=None))]
pub(crate) fn attribute_return_contribution(
    py: Python<'_>,
    spec: &Bound<'_, PyAny>,
    as_of: Option<&Bound<'_, PyAny>>,
    weighting: Option<&str>,
    factors: Option<&Bound<'_, PyAny>>,
) -> PyResult<PyReturnContributionResult> {
    let spec = extract_return_contribution_spec(py, spec, as_of, weighting, factors)?;
    let inner = py
        .detach(|| finstack_quant_attribution::attribute_return_contribution(&spec))
        .map_err(core_to_py)?;
    Ok(PyReturnContributionResult { inner })
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._entry", "default_waterfall_order")]
#[pyfunction]
pub(crate) fn default_waterfall_order() -> Vec<String> {
    finstack_quant_attribution::default_waterfall_order()
        .into_iter()
        .map(|factor| factor.as_str().to_owned())
        .collect()
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._entry", "default_attribution_metrics")]
#[pyfunction]
pub(crate) fn default_attribution_metrics() -> Vec<String> {
    finstack_quant_attribution::default_attribution_metrics()
        .into_iter()
        .map(|m| m.to_string())
        .collect()
}
