//! Standalone instrument initial margin bindings.

use crate::bindings::core::currency::extract_currency;
use crate::bindings::core::market_data::context::PyMarketContext;
use crate::bindings::date_utils::py_to_date;
use crate::bindings::extract::extract_instrument;
use crate::bindings::margin::PyImResult;
use crate::bindings::pydoc::pydoc;
use crate::errors::{core_to_py, value_error};
use finstack_quant_margin::SimmVersion;
use pyo3::prelude::*;

fn extract_instruments(
    instruments: &Bound<'_, PyAny>,
) -> PyResult<Vec<crate::bindings::extract::InstrumentArg>> {
    instruments
        .try_iter()?
        .map(|item| extract_instrument(&item?))
        .collect()
}

fn with_parsed_instruments<T, F>(
    py: Python<'_>,
    instruments: Vec<crate::bindings::extract::InstrumentArg>,
    f: F,
) -> PyResult<T>
where
    T: Send,
    F: FnOnce(
            &[&dyn finstack_quant_valuations::instruments::Instrument],
        ) -> finstack_quant_core::Result<T>
        + Send,
{
    py.detach(|| {
        let parsed = instruments
            .into_iter()
            .map(|item| item.into_parsed(None, None))
            .collect::<finstack_quant_core::Result<Vec<_>>>()?;
        let refs = parsed
            .iter()
            .map(|item| item.as_instrument())
            .collect::<Vec<_>>();
        f(&refs)
    })
    .map_err(core_to_py)
}

#[doc = pydoc!("finstack_quant.valuations._margin", "calculate_simm")]
#[pyfunction]
#[pyo3(signature = (instruments, market, as_of, *, version=None, mpor_days=None, currency=None))]
fn calculate_simm(
    instruments: &Bound<'_, PyAny>,
    market: PyRef<'_, PyMarketContext>,
    as_of: &Bound<'_, PyAny>,
    version: Option<&str>,
    mpor_days: Option<u32>,
    currency: Option<&Bound<'_, PyAny>>,
) -> PyResult<PyImResult> {
    let instruments = extract_instruments(instruments)?;
    let market = &market.inner;
    let date = py_to_date(as_of)?;
    let version = version
        .map(str::parse::<SimmVersion>)
        .transpose()
        .map_err(value_error)?;
    let currency = currency.map(extract_currency).transpose()?;
    let result = with_parsed_instruments(as_of.py(), instruments, |refs| {
        finstack_quant_valuations::margin::calculate_simm(
            refs, market, date, version, mpor_days, currency,
        )
    })?;
    Ok(PyImResult::from_inner(result))
}

#[doc = pydoc!("finstack_quant.valuations._margin", "calculate_schedule_im")]
#[pyfunction]
#[pyo3(signature = (instruments, market, as_of, *, currency=None))]
fn calculate_schedule_im(
    instruments: &Bound<'_, PyAny>,
    market: PyRef<'_, PyMarketContext>,
    as_of: &Bound<'_, PyAny>,
    currency: Option<&Bound<'_, PyAny>>,
) -> PyResult<PyImResult> {
    let instruments = extract_instruments(instruments)?;
    let market = &market.inner;
    let date = py_to_date(as_of)?;
    let currency = currency.map(extract_currency).transpose()?;
    let result = with_parsed_instruments(as_of.py(), instruments, |refs| {
        finstack_quant_valuations::margin::calculate_schedule_im(refs, market, date, currency)
    })?;
    Ok(PyImResult::from_inner(result))
}

#[doc = pydoc!("finstack_quant.valuations._margin", "calculate_simm_with_model")]
#[pyfunction]
#[pyo3(signature = (instruments, market, as_of, *, version=None, mpor_days=None, currency=None, model=None))]
fn calculate_simm_with_model(
    instruments: &Bound<'_, PyAny>,
    market: PyRef<'_, PyMarketContext>,
    as_of: &Bound<'_, PyAny>,
    version: Option<&str>,
    mpor_days: Option<u32>,
    currency: Option<&Bound<'_, PyAny>>,
    model: Option<&str>,
) -> PyResult<PyImResult> {
    let instruments = extract_instruments(instruments)?;
    let market = &market.inner;
    let date = py_to_date(as_of)?;
    let version = version
        .map(str::parse::<SimmVersion>)
        .transpose()
        .map_err(value_error)?;
    let currency = currency.map(extract_currency).transpose()?;
    let model = model
        .map(str::parse::<finstack_quant_valuations::pricer::ModelKey>)
        .transpose()
        .map_err(value_error)?;
    let result = with_parsed_instruments(as_of.py(), instruments, |refs| {
        finstack_quant_valuations::margin::calculate_simm_with_model(
            refs, market, date, version, mpor_days, currency, model,
        )
    })?;
    Ok(PyImResult::from_inner(result))
}

/// Register the standalone SIMM and schedule-IM functions.
pub fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(calculate_simm, module)?)?;
    module.add_function(wrap_pyfunction!(calculate_simm_with_model, module)?)?;
    module.add_function(wrap_pyfunction!(calculate_schedule_im, module)?)
}
