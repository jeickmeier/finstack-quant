//! Python bindings for `Portfolio`, `PortfolioBuilder` and `PortfolioSpec` JSON.
//!
//! Mirrors the Rust `portfolio` and `builder` modules; named `container` because
//! `portfolio::portfolio` trips clippy `module_inception`.

use crate::bindings::core::currency::extract_currency;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::date_utils::date_to_py;
use crate::bindings::date_utils::py_to_date;
use crate::bindings::extract::extract_boxed_instrument;
use crate::bindings::json_bridge::serde_to_py;
use crate::bindings::module_utils::py_to_serde;
use crate::bindings::table_builders::TableBuilder;
use crate::errors::display_to_py;
use crate::errors::portfolio_to_py;
use crate::errors::type_error;
use crate::errors::value_error;
use finstack_quant_portfolio::PortfolioBuilder;
use finstack_quant_portfolio::position::Position;
use finstack_quant_portfolio::position::PositionUnit;
use finstack_quant_portfolio::types::AttributeValue;
use finstack_quant_portfolio::types::DUMMY_ENTITY_ID;
use finstack_quant_portfolio::types::Entity;
use indexmap::IndexMap;
use pyo3::prelude::*;
use pyo3::types::PyAny;
use pyo3::types::PyDict;
use pyo3::types::PyModule;
use pyo3::types::PyString;
use std::collections::HashMap;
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
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._container", "Position.__repr__")]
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

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._container", "Position.position_id")]
    #[getter]
    fn position_id(&self) -> &str {
        self.inner.position_id.as_str()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._container", "Position.instrument_id")]
    #[getter]
    fn instrument_id(&self) -> &str {
        &self.inner.instrument_id
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._container", "Position.entity_id")]
    #[getter]
    fn entity_id(&self) -> &str {
        self.inner.entity_id.as_str()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._container", "Position.quantity")]
    #[getter]
    fn quantity(&self) -> f64 {
        self.inner.quantity
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._container", "Position.book_id")]
    #[getter]
    fn book_id(&self) -> Option<&str> {
        self.inner.book_id.as_ref().map(|id| id.as_str())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._container", "Position.unit")]
    #[getter]
    fn unit<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.unit)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._container", "Position.attributes")]
    #[getter]
    fn attributes<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.attributes)
    }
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

#[pymethods]
impl PyPortfolio {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._container", "Portfolio.positions")]
    #[getter]
    fn positions(&self) -> Vec<PyPosition> {
        self.inner
            .positions()
            .iter()
            .cloned()
            .map(|inner| PyPosition { inner })
            .collect()
    }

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

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._container", "Portfolio.from_spec")]
    #[staticmethod]
    #[pyo3(text_signature = "(spec)")]
    fn from_spec(py: Python<'_>, spec: &Bound<'_, PyAny>) -> PyResult<Self> {
        if spec.is_instance_of::<PyString>() {
            return Err(type_error(
                "Portfolio.from_spec takes the spec dict that to_spec() returns; \
                 load JSON text with Portfolio.from_json",
            ));
        }
        let spec: finstack_quant_portfolio::PortfolioSpec =
            py_to_serde(py, spec, "portfolio spec")?;
        let inner = py
            .detach(move || finstack_quant_portfolio::Portfolio::from_spec(spec))
            .map_err(portfolio_to_py)?;
        Ok(Self::from_inner(inner))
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

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._container", "Portfolio.id")]
    #[getter]
    fn id(&self) -> String {
        self.inner.id.clone()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._container", "Portfolio.name")]
    #[getter]
    fn name(&self) -> Option<String> {
        self.inner.name.clone()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._container", "Portfolio.as_of")]
    #[getter]
    fn as_of<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        date_to_py(py, self.inner.as_of)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._container", "Portfolio.base_currency")]
    #[getter]
    fn base_currency(&self) -> String {
        self.inner.base_currency.to_string()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._container", "Portfolio.tags")]
    #[getter]
    fn tags<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let out = PyDict::new(py);
        for (key, value) in &self.inner.tags {
            out.set_item(key, value)?;
        }
        Ok(out)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._container", "Portfolio.meta")]
    #[getter]
    fn meta<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.meta)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._container", "Portfolio.entity_ids")]
    #[getter]
    fn entity_ids(&self) -> Vec<String> {
        self.inner
            .get_entity_ids()
            .map(|id| id.as_str().to_owned())
            .collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._container", "Portfolio.position_ids")]
    #[getter]
    fn position_ids(&self) -> Vec<String> {
        self.inner
            .get_position_ids()
            .map(|id| id.as_str().to_owned())
            .collect()
    }

    fn __len__(&self) -> usize {
        self.inner.positions().len()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._container", "Portfolio.to_spec")]
    #[allow(clippy::wrong_self_convention)]
    #[pyo3(text_signature = "($self)")]
    fn to_spec<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        crate::bindings::json_bridge::serde_to_py(py, &self.inner.to_spec())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._container", "Portfolio.positions_table")]
    #[pyo3(text_signature = "($self)")]
    fn positions_table(&self) -> PyResult<PyArrowTable> {
        let positions = self.inner.positions();
        let position_ids: Vec<String> = positions
            .iter()
            .map(|p| p.position_id.as_str().to_owned())
            .collect();
        let entity_ids: Vec<String> = positions
            .iter()
            .map(|p| p.entity_id.as_str().to_owned())
            .collect();
        let instrument_ids: Vec<String> = positions
            .iter()
            .map(|p| p.instrument_id.as_str().to_owned())
            .collect();
        let instrument_types: Vec<String> = positions
            .iter()
            .map(|p| p.instrument.key().to_string())
            .collect();
        let quantities: Vec<f64> = positions.iter().map(|p| p.quantity).collect();
        let units: Vec<String> = positions
            .iter()
            .map(|p| unit_label(&p.unit))
            .collect::<PyResult<_>>()?;
        let book_ids: Vec<Option<String>> = positions
            .iter()
            .map(|p| p.book_id.as_ref().map(|b| b.to_string()))
            .collect();
        TableBuilder::new()
            .utf8("position_id", position_ids)?
            .utf8("entity_id", entity_ids)?
            .utf8("instrument_id", instrument_ids)?
            .utf8("instrument_type", instrument_types)?
            .f64("quantity", quantities)?
            .utf8("unit", units)?
            .nullable_utf8("book_id", book_ids)?
            .build()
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

/// Serde label for a position unit (``"units"``, ``"face_value"``,
/// ``"percentage"`` or ``{"notional": ...}`` rendered as JSON).
fn unit_label(unit: &PositionUnit) -> PyResult<String> {
    let value = serde_json::to_value(unit).map_err(display_to_py)?;
    Ok(match value {
        serde_json::Value::String(s) => s,
        other => other.to_string(),
    })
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
        tags: Option<HashMap<String, String>>,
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

impl PyPosition {
    fn encode_json(&self, py: Python<'_>) -> PyResult<String> {
        py.detach(|| serde_json::to_string(&self.inner.to_spec()))
            .map_err(display_to_py)
    }

    fn decode_json(py: Python<'_>, json: &str) -> PyResult<Self> {
        let spec = py
            .detach(|| serde_json::from_str(json))
            .map_err(display_to_py)?;
        let inner = py
            .detach(|| Position::from_spec(spec))
            .map_err(portfolio_to_py)?;
        Ok(Self { inner })
    }
}

crate::bindings::macros::wire_methods!(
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
            .map_err(display_to_py)
    }

    fn decode_json(py: Python<'_>, json: &str) -> PyResult<Self> {
        let spec = py
            .detach(|| serde_json::from_str(json))
            .map_err(display_to_py)?;
        let inner = py
            .detach(|| finstack_quant_portfolio::Portfolio::from_spec(spec))
            .map_err(portfolio_to_py)?;
        Ok(Self::from_inner(inner))
    }
}

crate::bindings::macros::wire_methods!(
    PyPortfolio,
    "Portfolio",
    module = "finstack_quant.portfolio._container",
    encode = encode_json,
    decode = decode_json
);
