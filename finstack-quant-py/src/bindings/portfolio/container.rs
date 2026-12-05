//! Python bindings for `Portfolio`, `PortfolioBuilder` and `PortfolioSpec` JSON.
//!
//! Mirrors the Rust `portfolio` and `builder` modules; named `container` because
//! `portfolio::portfolio` trips clippy `module_inception`.

use crate::bindings::core::currency::extract_currency;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::date_utils::date_to_py;
use crate::bindings::date_utils::py_to_date;
use crate::bindings::extract::extract_boxed_instrument;
use crate::bindings::json_bridge::py_to_serde;
use crate::bindings::json_bridge::serde_to_py;
use crate::bindings::macros::{py_getters, py_py_getters, serde_getters, wire_methods};
use crate::bindings::valuations::instruments::typed_instrument_to_py;
use crate::errors::core_to_py;
use crate::errors::portfolio_to_py;
use crate::errors::runtime_error;
use crate::errors::serde_json_to_py;
use crate::errors::value_error;
use finstack_quant_portfolio::PortfolioBuilder;
use finstack_quant_portfolio::position::Position;
use finstack_quant_portfolio::position::PositionUnit;
use finstack_quant_portfolio::types::AttributeValue;
use finstack_quant_portfolio::types::DUMMY_ENTITY_ID;
use finstack_quant_portfolio::types::Entity;
use finstack_quant_valuations::instruments::json_loader::InstrumentEnvelope;
use finstack_quant_valuations::instruments::json_loader::instrument_json_of;
use indexmap::IndexMap;
use pyo3::prelude::*;
use pyo3::types::PyAny;
use pyo3::types::PyDict;
use pyo3::types::PyModule;
use std::sync::Arc;

fn position_from_py(
    instrument: &Bound<'_, PyAny>,
    position_id: &str,
    quantity: f64,
    entity_id: Option<&str>,
    unit: Option<&Bound<'_, PyAny>>,
    attributes: Option<&Bound<'_, PyDict>>,
) -> PyResult<Position> {
    let py = instrument.py();
    let boxed = extract_boxed_instrument(instrument)?;
    let instrument_id = boxed.id().to_owned();
    let unit = extract_position_unit(py, unit)?;
    let attributes: IndexMap<String, AttributeValue> = match attributes {
        Some(dict) => py_to_serde(py, dict.as_any(), "position attributes")?,
        None => IndexMap::new(),
    };
    let mut position = Position::new(
        position_id,
        entity_id.unwrap_or(DUMMY_ENTITY_ID),
        instrument_id,
        Arc::from(boxed),
        quantity,
        unit,
    )
    .map_err(portfolio_to_py)?;
    position.attributes = attributes;
    Ok(position)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._container", "Position")]
#[pyclass(
    name = "Position",
    module = "finstack_quant.portfolio",
    frozen,
    skip_from_py_object
)]
pub struct PyPosition {
    inner: Position,
}

#[pymethods]
impl PyPosition {
    fn __repr__(&self) -> String {
        format!(
            "Position(position_id={:?}, instrument_id={:?}, quantity={:?})",
            self.inner.position_id.as_str(),
            self.inner.instrument_id,
            self.inner.quantity
        )
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._container", "Position.__init__")]
    #[new]
    #[pyo3(signature = (position_id, instrument, quantity, entity_id=None, unit=None, attributes=None))]
    fn new(
        position_id: &str,
        instrument: &Bound<'_, PyAny>,
        quantity: f64,
        entity_id: Option<&str>,
        unit: Option<&Bound<'_, PyAny>>,
        attributes: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<Self> {
        Ok(Self {
            inner: position_from_py(
                instrument,
                position_id,
                quantity,
                entity_id,
                unit,
                attributes,
            )?,
        })
    }
}

py_getters!(PyPosition("Position", module = "finstack_quant.portfolio._container") |s| {
    position_id -> &str = s.inner.position_id.as_str();
    instrument_id -> &str = &s.inner.instrument_id;
    entity_id -> &str = s.inner.entity_id.as_str();
    quantity -> f64 = s.inner.quantity;
    book_id -> Option<&str> = s.inner.book_id.as_ref().map(|id| id.as_str());
});
serde_getters!(
    PyPosition("Position", module = "finstack_quant.portfolio._container") | s | {
        unit = &s.inner.unit;
        attributes = &s.inner.attributes;
    }
);
py_py_getters!(PyPosition("Position", module = "finstack_quant.portfolio._container") |s, py, 'py| {
    instrument -> PyResult<Py<PyAny>> = held_instrument_to_py(py, &s.inner);
});

/// The held instrument in the form `Position` takes it: its typed class, or
/// the canonical envelope dict for a registered type that has no class.
fn held_instrument_to_py(py: Python<'_>, position: &Position) -> PyResult<Py<PyAny>> {
    let instrument = position.instrument.as_ref();
    if let Some(typed) = typed_instrument_to_py(py, instrument)? {
        return Ok(typed);
    }
    let document = instrument_json_of(instrument).ok_or_else(|| {
        runtime_error(format!(
            "instrument `{}` of position `{}` has neither a typed class nor a document form",
            position.instrument_id,
            position.position_id.as_str()
        ))
    })?;
    serde_to_py(py, &InstrumentEnvelope::new(document)).map(Bound::unbind)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._container", "Portfolio")]
#[pyclass(
    name = "Portfolio",
    module = "finstack_quant.portfolio",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyPortfolio {
    pub(crate) inner: Arc<finstack_quant_portfolio::Portfolio>,
}

impl PyPortfolio {
    pub(crate) fn from_inner(inner: finstack_quant_portfolio::Portfolio) -> Self {
        Self {
            inner: Arc::new(inner),
        }
    }
}

py_getters!(PyPortfolio("Portfolio", module = "finstack_quant.portfolio._container") |s| {
    positions -> Vec<PyPosition> = s
        .inner
        .positions()
        .iter()
        .cloned()
        .map(|inner| PyPosition { inner })
        .collect();
    id -> String = s.inner.id.clone();
    name -> Option<String> = s.inner.name.clone();
    base_currency -> String = s.inner.base_currency.to_string();
    entity_ids -> Vec<String> = s
        .inner
        .get_entity_ids()
        .map(|id| id.as_str().to_owned())
        .collect();
    position_ids -> Vec<String> = s
        .inner
        .get_position_ids()
        .map(|id| id.as_str().to_owned())
        .collect();
});
py_py_getters!(PyPortfolio("Portfolio", module = "finstack_quant.portfolio._container") |s, py, 'py| {
    as_of -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.as_of);
    tags -> PyResult<Bound<'py, PyDict>> = {
        let out = PyDict::new(py);
        for (key, value) in &s.inner.tags {
            out.set_item(key, value)?;
        }
        Ok(out)
    };
});
serde_getters!(
    PyPortfolio("Portfolio", module = "finstack_quant.portfolio._container") | s | {
        meta = &s.inner.meta;
    }
);

#[pymethods]
impl PyPortfolio {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._container", "Portfolio.to_builder")]
    fn to_builder(&self) -> PyPortfolioBuilder {
        PyPortfolioBuilder {
            inner: Some(self.inner.to_builder()),
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._container", "Portfolio.with_position")]
    fn with_position(&self, position: PyRef<'_, PyPosition>) -> PyResult<Self> {
        self.inner
            .with_position(position.inner.clone())
            .map(Self::from_inner)
            .map_err(portfolio_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._container", "Portfolio.builder")]
    #[staticmethod]
    #[pyo3(text_signature = "(id, base_currency, as_of)")]
    fn builder(
        id: &str,
        base_currency: &Bound<'_, PyAny>,
        as_of: &Bound<'_, PyAny>,
    ) -> PyResult<PyPortfolioBuilder> {
        let ccy = extract_currency(base_currency)?;
        let date = py_to_date(as_of)?;
        Ok(PyPortfolioBuilder {
            inner: Some(
                finstack_quant_portfolio::Portfolio::builder(id)
                    .base_currency(ccy)
                    .as_of(date),
            ),
        })
    }

    // Foreign operands compare unequal immediately. Portfolios with distinct backing
    // allocations compare by canonical JSON and propagate serialization errors.
    fn __eq__(&self, py: Python<'_>, other: &Bound<'_, PyAny>) -> PyResult<bool> {
        let Ok(other) = other.cast::<Self>() else {
            return Ok(false);
        };
        let other = other.borrow();
        if Arc::ptr_eq(&self.inner, &other.inner) {
            return Ok(true);
        }
        Ok(self.to_json(py)? == other.to_json(py)?)
    }

    fn __len__(&self) -> usize {
        self.inner.positions().len()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._container", "Portfolio.positions_table")]
    #[pyo3(text_signature = "($self)")]
    fn positions_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.positions_table().map_err(core_to_py)?)
    }

    fn __repr__(&self) -> String {
        format!(
            "Portfolio(id=\"{}\", as_of={}, base_currency={}, positions={})",
            self.inner.id,
            self.inner.as_of,
            self.inner.base_currency,
            self.inner.positions().len()
        )
    }
}

/// Parse a position unit from ``None`` (units), a serde name string
/// (``"units"``, ``"face_value"``, ``"percentage"``, parsed by Rust
/// ``PositionUnit::from_str``) or a JSON-shaped dict (``{"notional": "USD"}``
/// / ``{"notional": None}``).
pub(crate) fn extract_position_unit(
    py: Python<'_>,
    unit: Option<&Bound<'_, PyAny>>,
) -> PyResult<PositionUnit> {
    match unit {
        None => Ok(PositionUnit::default()),
        Some(obj) => match obj.extract::<String>() {
            Ok(s) => s.parse().map_err(crate::errors::portfolio_to_py),
            Err(_) => py_to_serde(py, obj, "position unit"),
        },
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._container", "PortfolioBuilder")]
#[pyclass(
    name = "PortfolioBuilder",
    module = "finstack_quant.portfolio",
    skip_from_py_object
)]
pub struct PyPortfolioBuilder {
    inner: Option<PortfolioBuilder>,
}

impl PyPortfolioBuilder {
    fn take(&mut self) -> PyResult<PortfolioBuilder> {
        self.inner
            .take()
            .ok_or_else(|| value_error("PortfolioBuilder has already been consumed by build()"))
    }
}

#[pymethods]
impl PyPortfolioBuilder {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._container", "PortfolioBuilder.position")]
    #[pyo3(text_signature = "($self, position)")]
    fn position<'py>(
        mut slf: PyRefMut<'py, Self>,
        position: PyRef<'_, PyPosition>,
    ) -> PyResult<PyRefMut<'py, Self>> {
        let builder = slf.take()?;
        slf.inner = Some(builder.position(position.inner.clone()));
        Ok(slf)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._container", "PortfolioBuilder.name")]
    #[pyo3(text_signature = "($self, name)")]
    fn name<'py>(mut slf: PyRefMut<'py, Self>, name: &str) -> PyResult<PyRefMut<'py, Self>> {
        let builder = slf.take()?;
        slf.inner = Some(builder.name(name));
        Ok(slf)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._container", "PortfolioBuilder.entity")]
    #[pyo3(signature = (id, name=None, tags=None))]
    fn entity<'py>(
        mut slf: PyRefMut<'py, Self>,
        id: &str,
        name: Option<&str>,
        tags: Option<IndexMap<String, String>>,
    ) -> PyResult<PyRefMut<'py, Self>> {
        let mut entity = Entity::new(id);
        if let Some(name) = name {
            entity = entity.with_name(name);
        }
        if let Some(tags) = tags {
            entity = entity.with_tags(tags);
        }
        let builder = slf.take()?;
        slf.inner = Some(builder.entity(entity));
        Ok(slf)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._container", "PortfolioBuilder.tag")]
    #[pyo3(text_signature = "($self, key, value)")]
    fn tag<'py>(
        mut slf: PyRefMut<'py, Self>,
        key: &str,
        value: &str,
    ) -> PyResult<PyRefMut<'py, Self>> {
        let builder = slf.take()?;
        slf.inner = Some(builder.tag(key, value));
        Ok(slf)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._container", "PortfolioBuilder.meta")]
    #[pyo3(text_signature = "($self, key, value)")]
    fn meta<'py>(
        mut slf: PyRefMut<'py, Self>,
        key: &str,
        value: &Bound<'py, PyAny>,
    ) -> PyResult<PyRefMut<'py, Self>> {
        let py = slf.py();
        let value = py_to_serde(py, value, "portfolio metadata")?;
        let builder = slf.take()?;
        slf.inner = Some(builder.meta(key, value));
        Ok(slf)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._container", "PortfolioBuilder.build")]
    #[pyo3(text_signature = "($self)")]
    fn build(&mut self, py: Python<'_>) -> PyResult<PyPortfolio> {
        let builder = self.take()?;
        let inner = py
            .detach(move || builder.build())
            .map_err(portfolio_to_py)?;
        Ok(PyPortfolio::from_inner(inner))
    }

    fn __repr__(&self) -> String {
        match &self.inner {
            Some(_) => "PortfolioBuilder(...)".to_owned(),
            None => "PortfolioBuilder(<consumed>)".to_owned(),
        }
    }
}

/// Register the container bindings on the portfolio submodule.
pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyPortfolio>()?;
    m.add_class::<PyPosition>()?;
    m.add_class::<PyPortfolioBuilder>()?;
    Ok(())
}

enum PortfolioDecodeError {
    Json(serde_json::Error),
    Portfolio(finstack_quant_portfolio::Error),
}

impl PyPosition {
    fn encode_json(&self, py: Python<'_>) -> PyResult<String> {
        py.detach(|| serde_json::to_string(&self.inner.to_spec()))
            .map_err(|err| serde_json_to_py(err, "failed to serialize Position"))
    }

    fn decode_json(py: Python<'_>, json: &str) -> PyResult<Self> {
        let inner = py
            .detach(|| {
                let spec = serde_json::from_str(json).map_err(PortfolioDecodeError::Json)?;
                Position::from_spec(spec).map_err(PortfolioDecodeError::Portfolio)
            })
            .map_err(|err| match err {
                PortfolioDecodeError::Json(e) => serde_json_to_py(e, "invalid Position JSON"),
                PortfolioDecodeError::Portfolio(e) => portfolio_to_py(e),
            })?;
        Ok(Self { inner })
    }
}

wire_methods!(
    PyPosition,
    "Position",
    module = "finstack_quant.portfolio._container",
    encode = encode_json,
    decode = decode_json
);

impl PyPortfolio {
    fn encode_json(&self, py: Python<'_>) -> PyResult<String> {
        let portfolio = self.inner.as_ref();
        py.detach(|| serde_json::to_string(&portfolio.to_spec()))
            .map_err(|err| serde_json_to_py(err, "failed to serialize Portfolio"))
    }

    fn decode_json(py: Python<'_>, json: &str) -> PyResult<Self> {
        let inner = py
            .detach(|| {
                let spec = serde_json::from_str(json).map_err(PortfolioDecodeError::Json)?;
                finstack_quant_portfolio::Portfolio::from_spec(spec)
                    .map_err(PortfolioDecodeError::Portfolio)
            })
            .map_err(|err| match err {
                PortfolioDecodeError::Json(e) => serde_json_to_py(e, "invalid Portfolio JSON"),
                PortfolioDecodeError::Portfolio(e) => portfolio_to_py(e),
            })?;
        Ok(Self::from_inner(inner))
    }
}

wire_methods!(
    PyPortfolio,
    "Portfolio",
    module = "finstack_quant.portfolio._container",
    encode = encode_json,
    decode = decode_json
);
