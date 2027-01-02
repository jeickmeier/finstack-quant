//! Python bindings for [`finstack_quant_core::market_data::context::MarketContext`].

use crate::bindings::dataframe_utils::real;
use std::collections::BTreeMap;
use std::sync::Arc;

use finstack_quant_core::contract::LoadLimits;
use finstack_quant_core::market_data::context::{ConvertedMoney, MarketContext};
use finstack_quant_core::market_data::traits::Discounting;
use pyo3::prelude::*;
use pyo3::types::PyModule;

use crate::bindings::core::currency::extract_currency;
use crate::bindings::core::money::PyMoney;
use crate::bindings::date_utils::py_to_date;
use crate::bindings::macros::{py_getters, serde_repr, tabular_methods, wire_methods};
use crate::errors::{core_to_py, type_error};

use super::curves::{
    PyBaseCorrelationCurve, PyCreditIndexData, PyCreditIndexState, PyDiscountCurve, PyForwardCurve,
    PyFxDeltaVolSurface, PyHazardCurve, PyInflationCurve, PyPriceCurve, PyVolCube, PyVolSurface,
};
use super::fx::{PyFxMatrix, PyFxRateResult, extract_fx_policy};
use super::scalars::{
    PyInflationIndex, PyScalarTimeSeries, extract_market_scalar, market_scalar_to_py,
};

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._context", "Discounting")]
#[pyclass(
    name = "Discounting",
    module = "finstack_quant.core.market_data",
    frozen
)]
pub struct PyDiscounting {
    inner: Arc<dyn Discounting>,
}

#[pymethods]
impl PyDiscounting {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._context", "Discounting.df")]
    fn df(&self, #[pyo3(from_py_with = real)] t: f64) -> PyResult<f64> {
        self.inner.df(t).map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._context", "Discounting.df_on_date")]
    fn df_on_date(&self, date: &Bound<'_, PyAny>) -> PyResult<f64> {
        self.inner.df_on_date(py_to_date(date)?).map_err(core_to_py)
    }

    fn __repr__(&self) -> String {
        format!(
            "Discounting(id={:?}, base_date={})",
            self.inner.id().as_str(),
            self.inner.base_date()
        )
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._context", "MarketContext")]
#[pyclass(name = "MarketContext", module = "finstack_quant.core.market_data")]
#[derive(Clone)]
pub struct PyMarketContext {
    /// Underlying Rust context.
    pub(crate) inner: MarketContext,
}

impl PyMarketContext {
    /// Construct from a Rust [`MarketContext`] (used by calibration and other bindings).
    pub(crate) fn from_inner(inner: MarketContext) -> Self {
        Self { inner }
    }

    fn decode_json(py: Python<'_>, json: &str) -> PyResult<Self> {
        load_market_json(py, json).map(Self::from_inner)
    }
}

/// Expose lookups which already return the shared Rust value.
macro_rules! market_getters {
    ($($name:ident => $wrapper:ident),+ $(,)?) => {
        #[pymethods]
        impl PyMarketContext {
            $(
                #[doc = crate::bindings::pydoc::pydoc!(
                    "finstack_quant.core.market_data._context",
                    concat!("MarketContext.", stringify!($name))
                )]
                #[pyo3(text_signature = "($self, id)")]
                fn $name(&self, id: &str) -> PyResult<$wrapper> {
                    self.inner.$name(id).map($wrapper::from_inner).map_err(core_to_py)
                }
            )+
        }
    };
}

#[pymethods]
impl PyMarketContext {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._context", "MarketContext.get_discounting")]
    fn get_discounting(&self, id: &str) -> PyResult<PyDiscounting> {
        self.inner
            .get_discounting(id)
            .map(|inner| PyDiscounting { inner })
            .map_err(core_to_py)
    }
}

market_getters!(
    get_discount => PyDiscountCurve,
    get_forward => PyForwardCurve,
    get_hazard => PyHazardCurve,
    get_base_correlation => PyBaseCorrelationCurve,
    get_inflation_curve => PyInflationCurve,
    get_price_curve => PyPriceCurve,
    get_vol_index_curve => PyPriceCurve,
    get_inflation_index => PyInflationIndex,
    get_surface => PyVolSurface,
    get_fx_delta_vol_surface => PyFxDeltaVolSurface,
    get_vol_cube => PyVolCube,
    get_credit_index => PyCreditIndexData,
);

/// Render a list of identifiers Python-style: ``['A', 'B']``.
fn ids_repr(ids: &[&str]) -> String {
    let quoted: Vec<String> = ids.iter().map(|id| format!("'{id}'")).collect();
    format!("[{}]", quoted.join(", "))
}

#[pymethods]
impl PyMarketContext {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._context", "MarketContext.__init__")]
    #[new]
    fn new() -> Self {
        Self {
            inner: MarketContext::new(),
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._context", "MarketContext.insert")]
    #[pyo3(text_signature = "($self, curve)")]
    fn insert<'py>(
        mut slf: PyRefMut<'py, Self>,
        curve: &Bound<'py, PyAny>,
    ) -> PyResult<PyRefMut<'py, Self>> {
        macro_rules! insert {
            (try $wrapper:ident) => {
                if let Ok(value) = curve.extract::<PyRef<'_, $wrapper>>() {
                    slf.inner
                        .insert_mut(Arc::clone(&value.inner))
                        .map_err(core_to_py)?;
                    return Ok(slf);
                }
            };
            ($wrapper:ident, $method:ident) => {
                if let Ok(value) = curve.extract::<PyRef<'_, $wrapper>>() {
                    slf.inner.$method(Arc::clone(&value.inner));
                    return Ok(slf);
                }
            };
        }

        insert!(try PyDiscountCurve);
        insert!(try PyForwardCurve);
        insert!(try PyHazardCurve);
        insert!(try PyInflationCurve);
        insert!(try PyPriceCurve);
        insert!(try PyBaseCorrelationCurve);
        insert!(PyVolSurface, insert_surface_mut);
        insert!(PyFxDeltaVolSurface, insert_fx_delta_vol_surface_mut);
        insert!(PyVolCube, insert_vol_cube_mut);
        Err(type_error(
            "insert() expects a DiscountCurve, ForwardCurve, HazardCurve, InflationCurve, PriceCurve, BaseCorrelationCurve, VolSurface, FxDeltaVolSurface, or VolCube",
        ))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._context", "MarketContext.insert_discount_with_projection")]
    #[pyo3(signature = (curve, projection))]
    fn insert_discount_with_projection<'py>(
        mut slf: PyRefMut<'py, Self>,
        curve: &PyDiscountCurve,
        projection: Option<&Bound<'py, PyAny>>,
    ) -> PyResult<PyRefMut<'py, Self>> {
        let projection =
            crate::bindings::json_bridge::opt_py_to_serde(slf.py(), projection, "projection")?;
        slf.inner
            .insert_discount_with_projection(Arc::clone(&curve.inner), projection)
            .map_err(core_to_py)?;
        Ok(slf)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._context", "MarketContext.insert_fx")]
    #[pyo3(text_signature = "($self, fx)")]
    fn insert_fx<'py>(mut slf: PyRefMut<'py, Self>, fx: &PyFxMatrix) -> PyRefMut<'py, Self> {
        slf.inner.insert_fx_mut(Arc::clone(&fx.inner));
        slf
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._context", "MarketContext.insert_equity_quote")]
    fn insert_equity_quote<'py>(
        mut slf: PyRefMut<'py, Self>,
        id: &str,
        #[pyo3(from_py_with = real)] value: f64,
        currency: &Bound<'_, PyAny>,
    ) -> PyResult<PyRefMut<'py, Self>> {
        slf.inner
            .insert_equity_quote(id, value, extract_currency(currency)?)
            .map_err(core_to_py)?;
        Ok(slf)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._context", "MarketContext.insert_price")]
    #[pyo3(signature = (id, value, currency=None))]
    fn insert_price<'py>(
        mut slf: PyRefMut<'py, Self>,
        id: &str,
        value: &Bound<'_, PyAny>,
        currency: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<PyRefMut<'py, Self>> {
        let scalar = extract_market_scalar(value, currency)?;
        slf.inner.insert_price_mut(id, scalar);
        Ok(slf)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._context", "MarketContext.insert_credit_index_state")]
    #[pyo3(text_signature = "($self, state)")]
    fn insert_credit_index_state<'py>(
        mut slf: PyRefMut<'py, Self>,
        state: &PyCreditIndexState,
    ) -> PyResult<PyRefMut<'py, Self>> {
        slf.inner
            .insert_credit_index_state(&state.inner)
            .map_err(core_to_py)?;
        Ok(slf)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._context", "MarketContext.insert_credit_index")]
    #[pyo3(text_signature = "($self, id, data)")]
    fn insert_credit_index<'py>(
        mut slf: PyRefMut<'py, Self>,
        id: &str,
        data: &PyCreditIndexData,
    ) -> PyResult<PyRefMut<'py, Self>> {
        // Cold path: one deep clone per insert; lookups now share the `Arc`.
        slf.inner
            .insert_credit_index_mut(id, (*data.inner).clone())
            .map_err(core_to_py)?;
        Ok(slf)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._context", "MarketContext.insert_series")]
    #[pyo3(text_signature = "($self, series)")]
    fn insert_series<'py>(
        mut slf: PyRefMut<'py, Self>,
        series: &PyScalarTimeSeries,
    ) -> PyRefMut<'py, Self> {
        slf.inner.insert_series_mut(series.inner.clone());
        slf
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._context", "MarketContext.insert_fixing")]
    fn insert_fixing<'py>(
        mut slf: PyRefMut<'py, Self>,
        index_id: &str,
        series: &PyScalarTimeSeries,
    ) -> PyResult<PyRefMut<'py, Self>> {
        slf.inner
            .insert_fixing(index_id, series.inner.clone())
            .map_err(core_to_py)?;
        Ok(slf)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._context", "MarketContext.with_published_fixings")]
    fn with_published_fixings(
        &self,
        as_of: &Bound<'_, PyAny>,
        index_ids: Vec<String>,
    ) -> PyResult<Self> {
        self.inner
            .clone()
            .with_published_fixings(py_to_date(as_of)?, index_ids)
            .map(Self::from_inner)
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._context", "MarketContext.get_fixing_published")]
    fn get_fixing_published(&self, index_id: &str, as_of: &Bound<'_, PyAny>) -> PyResult<bool> {
        Ok(self
            .inner
            .get_fixing_published(index_id, py_to_date(as_of)?))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._context", "MarketContext.insert_inflation_index")]
    #[pyo3(text_signature = "($self, index)")]
    fn insert_inflation_index<'py>(
        mut slf: PyRefMut<'py, Self>,
        index: &PyInflationIndex,
    ) -> PyRefMut<'py, Self> {
        slf.inner
            .insert_inflation_index_mut(Arc::clone(&index.inner));
        slf
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._context", "MarketContext.insert_stochastic_vol_model")]
    #[pyo3(text_signature = "($self, model)")]
    fn insert_stochastic_vol_model<'py>(
        mut slf: PyRefMut<'py, Self>,
        model: &Bound<'py, PyAny>,
    ) -> PyResult<PyRefMut<'py, Self>> {
        let model: finstack_quant_core::market_data::context::StochasticVolModel =
            crate::bindings::json_bridge::py_to_serde(slf.py(), model, "model")?;
        slf.inner
            .insert_stochastic_vol_model_mut(model)
            .map_err(core_to_py)?;
        Ok(slf)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._context", "MarketContext.get_stochastic_vol_model")]
    #[pyo3(text_signature = "($self, model, underlying)")]
    fn get_stochastic_vol_model<'py>(
        &self,
        py: Python<'py>,
        model: &str,
        underlying: &str,
    ) -> PyResult<Bound<'py, PyAny>> {
        let kind: finstack_quant_core::market_data::context::StochasticVolModelKind =
            crate::bindings::extract::parse_label(model, "model")?;
        let block = self
            .inner
            .get_stochastic_vol_model(kind, underlying)
            .map_err(core_to_py)?;
        crate::bindings::json_bridge::serde_to_py(py, block)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._context", "MarketContext.hierarchy")]
    #[getter]
    fn hierarchy<'py>(&self, py: Python<'py>) -> PyResult<Option<Bound<'py, PyAny>>> {
        crate::bindings::json_bridge::opt_serde_to_py(py, self.inner.hierarchy())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._context", "MarketContext.set_hierarchy")]
    #[pyo3(text_signature = "($self, hierarchy)")]
    fn set_hierarchy<'py>(
        mut slf: PyRefMut<'py, Self>,
        hierarchy: &Bound<'py, PyAny>,
    ) -> PyResult<PyRefMut<'py, Self>> {
        let hierarchy =
            crate::bindings::json_bridge::py_to_serde(slf.py(), hierarchy, "hierarchy")?;
        slf.inner.set_hierarchy(hierarchy);
        Ok(slf)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._context", "MarketContext.copy")]
    fn copy(&self) -> PyResult<Self> {
        self.inner.copy().map(Self::from_inner).map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._context", "MarketContext.prices")]
    fn prices<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, pyo3::types::PyDict>> {
        let prices = pyo3::types::PyDict::new(py);
        for (id, scalar) in self.inner.prices() {
            prices.set_item(id.as_str(), market_scalar_to_py(py, scalar)?)?;
        }
        Ok(prices)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._context", "MarketContext.get_price")]
    #[pyo3(text_signature = "($self, id)")]
    fn get_price(&self, py: Python<'_>, id: &str) -> PyResult<Py<PyAny>> {
        let scalar = self.inner.get_price(id).map_err(core_to_py)?;
        market_scalar_to_py(py, scalar)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._context", "MarketContext.get_series")]
    #[pyo3(text_signature = "($self, id)")]
    fn get_series(&self, id: &str) -> PyResult<PyScalarTimeSeries> {
        self.inner
            .get_series(id)
            .cloned()
            .map(PyScalarTimeSeries::from_inner)
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._context", "MarketContext.fx_required")]
    #[pyo3(text_signature = "($self)")]
    fn fx_required(&self) -> PyResult<PyFxMatrix> {
        self.inner
            .fx_required()
            .map(|fx| PyFxMatrix {
                inner: Arc::clone(fx),
            })
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._context", "MarketContext.convert_money")]
    #[pyo3(text_signature = "($self, amount, target_currency, as_of, policy)")]
    fn convert_money(
        &self,
        amount: &PyMoney,
        target_currency: &Bound<'_, PyAny>,
        as_of: &Bound<'_, PyAny>,
        policy: &Bound<'_, PyAny>,
    ) -> PyResult<PyConvertedMoney> {
        self.inner
            .convert_money(
                amount.inner,
                extract_currency(target_currency)?,
                py_to_date(as_of)?,
                extract_fx_policy(policy)?,
            )
            .map(|inner| PyConvertedMoney { inner })
            .map_err(core_to_py)
    }

    fn __contains__(&self, id: &str) -> bool {
        self.inner.contains(id)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._context", "MarketContext.curve_ids")]
    #[pyo3(text_signature = "($self)")]
    fn curve_ids(&self) -> Vec<String> {
        self.inner
            .curve_ids()
            .into_iter()
            .map(|id| id.as_str().to_owned())
            .collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._context", "MarketContext.stats")]
    #[pyo3(text_signature = "($self)")]
    fn stats<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        crate::bindings::json_bridge::serde_to_py(py, &self.inner.stats())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._context", "MarketContext.condition")]
    #[pyo3(text_signature = "($self, reference_date)")]
    fn condition(&self, reference_date: &Bound<'_, PyAny>) -> PyResult<Self> {
        self.inner
            .condition(py_to_date(reference_date)?)
            .map(Self::from_inner)
            .map_err(core_to_py)
    }

    fn __len__(&self) -> usize {
        self.inner.len()
    }

    fn __bool__(&self) -> bool {
        !self.inner.is_empty()
    }

    fn __repr__(&self) -> String {
        let mut by_type: BTreeMap<&'static str, Vec<&str>> = BTreeMap::new();
        for (id, storage) in self.inner.iter_curves() {
            by_type
                .entry(storage.curve_type())
                .or_default()
                .push(id.as_str());
        }
        let mut parts: Vec<String> = Vec::new();
        for (kind, ids) in by_type.iter_mut() {
            ids.sort_unstable();
            parts.push(format!("{}={}", kind.to_lowercase(), ids_repr(ids)));
        }
        let mut push_ids = |label: &str, mut ids: Vec<&str>| {
            if !ids.is_empty() {
                ids.sort_unstable();
                parts.push(format!("{label}={}", ids_repr(&ids)));
            }
        };
        push_ids(
            "surfaces",
            self.inner
                .surfaces_iter()
                .map(|(id, _)| id.as_str())
                .collect(),
        );
        push_ids(
            "vol_cubes",
            self.inner
                .vol_cubes_iter()
                .map(|(id, _)| id.as_str())
                .collect(),
        );
        push_ids(
            "fx_delta_vol_surfaces",
            self.inner
                .fx_delta_vol_surfaces_iter()
                .map(|(id, _)| id.as_str())
                .collect(),
        );
        push_ids(
            "prices",
            self.inner.prices().map(|(id, _)| id.as_str()).collect(),
        );
        push_ids(
            "series",
            self.inner
                .series_iter()
                .map(|(id, _)| id.as_str())
                .collect(),
        );
        push_ids(
            "inflation_indices",
            self.inner
                .inflation_indices_iter()
                .map(|(id, _)| id.as_str())
                .collect(),
        );
        let stats = self.inner.stats();
        if stats.credit_index_count > 0 {
            parts.push(format!("credit_indices={}", stats.credit_index_count));
        }
        parts.push(format!(
            "fx={}",
            crate::bindings::repr_support::py_bool(stats.has_fx)
        ));
        format!("MarketContext({})", parts.join(", "))
    }
}

py_getters!(PyMarketContext("MarketContext", module = "finstack_quant.core.market_data._context") |s| {
    fx -> Option<PyFxMatrix> = s.inner.fx().map(|arc_fx| PyFxMatrix {
        inner: Arc::clone(arc_fx),
    });
});

wire_methods!(
    PyMarketContext,
    "MarketContext",
    module = "finstack_quant.core.market_data._context",
    decode = decode_json
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.market_data._context", "ConvertedMoney")]
#[pyclass(
    name = "ConvertedMoney",
    module = "finstack_quant.core.market_data",
    frozen,
    eq
)]
#[derive(Clone, Debug, PartialEq)]
pub struct PyConvertedMoney {
    /// Inner Rust conversion outcome.
    pub(crate) inner: ConvertedMoney,
}

serde_repr!(PyConvertedMoney, "ConvertedMoney");

py_getters!(PyConvertedMoney("ConvertedMoney", module = "finstack_quant.core.market_data._context") |s| {
    amount -> PyMoney = PyMoney::from_inner(s.inner.amount);
    rate -> Option<PyFxRateResult> = s.inner.rate.clone().map(|inner| PyFxRateResult { inner });
});

impl PyConvertedMoney {
    pub(crate) fn to_arrow_table(&self) -> PyResult<crate::bindings::core::table::PyArrowTable> {
        crate::bindings::core::table::PyArrowTable::from_envelope(
            &self.inner.to_table().map_err(core_to_py)?,
        )
    }
}

tabular_methods!(
    PyConvertedMoney,
    "ConvertedMoney",
    module = "finstack_quant.core.market_data._context"
);
wire_methods!(
    PyConvertedMoney,
    ConvertedMoney,
    "ConvertedMoney",
    module = "finstack_quant.core.market_data._context"
);

/// Strictly load canonical `MarketContext` state JSON through the Rust
/// contract loader (`from_state_slice` with the default `LoadLimits`),
/// releasing the GIL while parsing.
///
/// # Errors
///
/// Raises `ContractValidationError` (with a diagnostics `report`) for
/// malformed or invalid state and `ContractLimitExceededError` when the input
/// exceeds the size or nesting limits.
fn load_market_json(py: Python<'_>, json: &str) -> PyResult<MarketContext> {
    py.detach(|| MarketContext::from_state_slice(json.as_bytes(), &LoadLimits::default()))
        .map(|(inner, _report)| inner)
        .map_err(|e| crate::errors::contract_to_py(py, e))
}

pub(super) const EXPORTS: &[&str] = &["ConvertedMoney", "Discounting", "MarketContext"];

/// Register `MarketContext` on `finstack_quant.core.market_data`.
pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyDiscounting>()?;
    m.add_class::<PyConvertedMoney>()?;
    m.add_class::<PyMarketContext>()
}
