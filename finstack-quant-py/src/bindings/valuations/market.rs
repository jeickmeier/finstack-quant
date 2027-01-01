//! `finstack_quant.valuations.market` — read-only market-convention lookups.
//!
//! Mirrors `finstack_quant_valuations::market::conventions`: the embedded
//! `ConventionRegistry` plus the frozen convention records it returns. The
//! registry is process-global and loaded once from the crate's embedded JSON
//! tables; every lookup here borrows it, so the wrappers below are plain
//! serde-backed value objects (``to_json`` / ``from_json`` / pickle).
//! Listed-product coverage is exposed by `listed_product_catalog`.

use crate::bindings::extract::label;
use crate::bindings::repr_support::opt_repr;
use pyo3::prelude::*;
use pyo3::types::{PyList, PyModule};

use crate::bindings::json_bridge::serde_to_py;
use crate::bindings::pydoc::pydoc;
use crate::errors::{core_to_py, value_error};
use finstack_quant_valuations::market::conventions::ids::{
    CdsConventionKey, CdsDocClause, InflationSwapConventionId, IrFutureContractId,
    SwaptionConventionId, XccyConventionId,
};
use finstack_quant_valuations::market::conventions::{
    CdsConventionSpec, ConventionRegistry, InflationSwapConventions, IrFutureConventions,
    RateIndexConventions, SwaptionConventions, XccyConventions,
};

/// Names this module contributes to `finstack_quant.valuations.market.__all__`.
const EXPORTS: &[&str] = &[
    "CdsConventionSpec",
    "ConventionRegistry",
    "InflationSwapConventions",
    "IrFutureConventions",
    "RateIndexConventions",
    "SwaptionConventions",
    "XccyConventions",
    "listed_product_catalog",
];

#[doc = pydoc!("finstack_quant.valuations.market", "RateIndexConventions")]
#[pyclass(
    module = "finstack_quant.valuations.market",
    name = "RateIndexConventions",
    frozen,
    eq
)]
#[derive(Clone, PartialEq)]
pub struct PyRateIndexConventions {
    pub(crate) inner: RateIndexConventions,
}

crate::bindings::macros::wire_methods!(
    PyRateIndexConventions,
    RateIndexConventions,
    "RateIndexConventions",
    module = "finstack_quant.valuations.market"
);

#[pymethods]
impl PyRateIndexConventions {
    #[doc = pydoc!("finstack_quant.valuations.market", "RateIndexConventions.ois_compounding")]
    #[getter]
    fn ois_compounding<'py>(&self, py: Python<'py>) -> PyResult<Option<Bound<'py, PyAny>>> {
        crate::bindings::json_bridge::opt_serde_to_py(py, self.inner.ois_compounding.as_ref())
    }

    fn __repr__(&self) -> String {
        format!(
            "RateIndexConventions(currency='{}', kind='{}', tenor={}, day_count='{}', reset_lag_days={}, payment_lag_days={})",
            self.inner.currency,
            label(&self.inner.kind).unwrap_or_default(),
            opt_repr(self.inner.tenor.map(|t| format!("'{t}'"))),
            label(&self.inner.day_count).unwrap_or_default(),
            self.inner.default_reset_lag_days,
            self.inner.default_payment_lag_days,
        )
    }
}

crate::bindings::macros::py_getters!(PyRateIndexConventions("RateIndexConventions", module = "finstack_quant.valuations.market") |s| {
    currency -> String = s.inner.currency.to_string();

    kind -> PyResult<String> = label(&s.inner.kind);

    tenor -> Option<String> = s.inner.tenor.map(|t| t.to_string());

    day_count -> PyResult<String> = label(&s.inner.day_count);

    default_payment_frequency -> String = s.inner.default_payment_frequency.to_string();

    fixing_calendar_id -> String = s.inner.fixing_calendar_id.clone();
    swap_end_of_month -> bool = s.inner.swap_end_of_month;

    swap_stub -> PyResult<String> = label(&s.inner.swap_stub);

    default_payment_lag_days -> i32 = s.inner.default_payment_lag_days;

    default_reset_lag_days -> i32 = s.inner.default_reset_lag_days;

    market_calendar_id -> String = s.inner.market_calendar_id.clone();

    market_settlement_days -> i32 = s.inner.market_settlement_days;

    market_business_day_convention -> PyResult<String> =
        label(&s.inner.market_business_day_convention);

    default_fixed_leg_day_count -> PyResult<String> =
        label(&s.inner.default_fixed_leg_day_count);

    default_fixed_leg_frequency -> String = s.inner.default_fixed_leg_frequency.to_string();
});

#[doc = pydoc!("finstack_quant.valuations.market", "CdsConventionSpec")]
#[pyclass(
    module = "finstack_quant.valuations.market",
    name = "CdsConventionSpec",
    frozen,
    eq
)]
#[derive(Clone, PartialEq)]
pub struct PyCdsConventionSpec {
    pub(crate) inner: CdsConventionSpec,
}

crate::bindings::macros::wire_methods!(
    PyCdsConventionSpec,
    CdsConventionSpec,
    "CdsConventionSpec",
    module = "finstack_quant.valuations.market"
);

#[pymethods]
impl PyCdsConventionSpec {
    fn __repr__(&self) -> String {
        format!(
            "CdsConventionSpec(family='{}', calendar_id='{}', day_count='{}', frequency='{}', settlement_days={})",
            label(&self.inner.family).unwrap_or_default(),
            self.inner.calendar_id,
            label(&self.inner.day_count).unwrap_or_default(),
            self.inner.frequency,
            self.inner.settlement_days,
        )
    }
}

crate::bindings::macros::py_getters!(PyCdsConventionSpec("CdsConventionSpec", module = "finstack_quant.valuations.market") |s| {
    family -> PyResult<String> = label(&s.inner.family);

    calendar_id -> String = s.inner.calendar_id.clone();

    day_count -> PyResult<String> = label(&s.inner.day_count);

    business_day_convention -> PyResult<String> =
        label(&s.inner.business_day_convention);

    stub -> PyResult<String> = label(&s.inner.stub);

    settlement_days -> u16 = s.inner.settlement_days;

    frequency -> String = s.inner.frequency.to_string();
});

#[doc = pydoc!("finstack_quant.valuations.market", "SwaptionConventions")]
#[pyclass(
    module = "finstack_quant.valuations.market",
    name = "SwaptionConventions",
    frozen,
    eq
)]
#[derive(Clone, PartialEq)]
pub struct PySwaptionConventions {
    pub(crate) inner: SwaptionConventions,
}

crate::bindings::macros::wire_methods!(
    PySwaptionConventions,
    SwaptionConventions,
    "SwaptionConventions",
    module = "finstack_quant.valuations.market"
);

#[pymethods]
impl PySwaptionConventions {
    fn __repr__(&self) -> String {
        format!(
            "SwaptionConventions(float_leg_index='{}', fixed_leg_frequency='{}', fixed_leg_day_count='{}', settlement_days={})",
            self.inner.float_leg_index,
            self.inner.fixed_leg_frequency,
            label(&self.inner.fixed_leg_day_count).unwrap_or_default(),
            self.inner.settlement_days,
        )
    }
}

crate::bindings::macros::py_getters!(PySwaptionConventions("SwaptionConventions", module = "finstack_quant.valuations.market") |s| {
    calendar_id -> String = s.inner.calendar_id.clone();

    settlement_days -> i32 = s.inner.settlement_days;

    business_day_convention -> PyResult<String> =
        label(&s.inner.business_day_convention);

    fixed_leg_frequency -> String = s.inner.fixed_leg_frequency.to_string();

    fixed_leg_day_count -> PyResult<String> = label(&s.inner.fixed_leg_day_count);

    float_leg_index -> String = s.inner.float_leg_index.clone();
});

#[doc = pydoc!("finstack_quant.valuations.market", "InflationSwapConventions")]
#[pyclass(
    module = "finstack_quant.valuations.market",
    name = "InflationSwapConventions",
    frozen,
    eq
)]
#[derive(Clone, PartialEq)]
pub struct PyInflationSwapConventions {
    pub(crate) inner: InflationSwapConventions,
}

crate::bindings::macros::wire_methods!(
    PyInflationSwapConventions,
    InflationSwapConventions,
    "InflationSwapConventions",
    module = "finstack_quant.valuations.market"
);

#[pymethods]
impl PyInflationSwapConventions {
    fn __repr__(&self) -> String {
        format!(
            "InflationSwapConventions(calendar_id='{}', day_count='{}', inflation_lag='{}', settlement_days={})",
            self.inner.calendar_id,
            label(&self.inner.day_count).unwrap_or_default(),
            self.inner.inflation_lag,
            self.inner.settlement_days,
        )
    }
}

crate::bindings::macros::py_getters!(PyInflationSwapConventions("InflationSwapConventions", module = "finstack_quant.valuations.market") |s| {
    interpolation -> String = s.inner.interpolation.to_string();

    calendar_id -> String = s.inner.calendar_id.clone();

    settlement_days -> i32 = s.inner.settlement_days;

    business_day_convention -> PyResult<String> =
        label(&s.inner.business_day_convention);

    day_count -> PyResult<String> = label(&s.inner.day_count);

    inflation_lag -> String = s.inner.inflation_lag.to_string();
});

#[doc = pydoc!("finstack_quant.valuations.market", "XccyConventions")]
#[pyclass(
    module = "finstack_quant.valuations.market",
    name = "XccyConventions",
    frozen,
    eq
)]
#[derive(Clone, PartialEq)]
pub struct PyXccyConventions {
    pub(crate) inner: XccyConventions,
}

crate::bindings::macros::wire_methods!(
    PyXccyConventions,
    XccyConventions,
    "XccyConventions",
    module = "finstack_quant.valuations.market"
);

#[pymethods]
impl PyXccyConventions {
    #[doc = pydoc!("finstack_quant.valuations.market", "XccyConventions.notional_exchange")]
    #[getter]
    fn notional_exchange<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.notional_exchange)
    }

    fn __repr__(&self) -> String {
        format!(
            "XccyConventions(base_currency='{}', quote_currency='{}', base_index_id='{}', quote_index_id='{}', settlement_days={})",
            self.inner.base_currency,
            self.inner.quote_currency,
            self.inner.base_index_id,
            self.inner.quote_index_id,
            self.inner.settlement_days,
        )
    }
}

crate::bindings::macros::py_getters!(PyXccyConventions("XccyConventions", module = "finstack_quant.valuations.market") |s| {
    base_currency -> String = s.inner.base_currency.to_string();

    quote_currency -> String = s.inner.quote_currency.to_string();

    base_index_id -> String = s.inner.base_index_id.to_string();

    quote_index_id -> String = s.inner.quote_index_id.to_string();

    settlement_days -> u32 = s.inner.settlement_days;

    payment_frequency -> String = s.inner.payment_frequency.to_string();

    payment_lag_days -> u32 = s.inner.payment_lag_days;

    day_count -> PyResult<String> = label(&s.inner.day_count);

    business_day_convention -> PyResult<String> =
        label(&s.inner.business_day_convention);

    base_calendar_id -> String = s.inner.base_calendar_id.clone();

    quote_calendar_id -> String = s.inner.quote_calendar_id.clone();
});

#[doc = pydoc!("finstack_quant.valuations.market", "IrFutureConventions")]
#[pyclass(
    module = "finstack_quant.valuations.market",
    name = "IrFutureConventions",
    frozen,
    eq
)]
#[derive(Clone, PartialEq)]
pub struct PyIrFutureConventions {
    pub(crate) inner: IrFutureConventions,
}

crate::bindings::macros::wire_methods!(
    PyIrFutureConventions,
    IrFutureConventions,
    "IrFutureConventions",
    module = "finstack_quant.valuations.market"
);

#[pymethods]
impl PyIrFutureConventions {
    #[doc = pydoc!("finstack_quant.valuations.market", "IrFutureConventions.compounding")]
    #[getter]
    fn compounding<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.compounding)
    }

    fn __repr__(&self) -> String {
        format!(
            "IrFutureConventions(index_id='{}', face_value={}, tick_size={}, tick_value={}, settlement_days={})",
            self.inner.index_id,
            self.inner.face_value,
            self.inner.tick_size,
            self.inner.tick_value,
            self.inner.settlement_days,
        )
    }
}

crate::bindings::macros::py_getters!(PyIrFutureConventions("IrFutureConventions", module = "finstack_quant.valuations.market") |s| {
    index_id -> String = s.inner.index_id.to_string();

    reference_period -> PyResult<String> = label(&s.inner.reference_period);

    calendar_id -> String = s.inner.calendar_id.clone();

    settlement_days -> i32 = s.inner.settlement_days;

    delivery_months -> u8 = s.inner.delivery_months;

    face_value -> f64 = s.inner.face_value;

    tick_size -> f64 = s.inner.tick_size;

    tick_value -> f64 = s.inner.tick_value;

    convexity_adjustment -> Option<f64> = s.inner.convexity_adjustment;
});

#[doc = pydoc!("finstack_quant.valuations.market", "ConventionRegistry")]
#[pyclass(
    module = "finstack_quant.valuations.market",
    name = "ConventionRegistry",
    frozen
)]
pub struct PyConventionRegistry;

fn global_registry() -> PyResult<&'static ConventionRegistry> {
    ConventionRegistry::try_global().map_err(core_to_py)
}

#[pymethods]
impl PyConventionRegistry {
    #[new]
    #[pyo3(text_signature = "()")]
    fn new() -> PyResult<Self> {
        global_registry()?;
        Ok(Self)
    }

    #[doc = pydoc!("finstack_quant.valuations.market", "ConventionRegistry.require_rate_index")]
    #[pyo3(text_signature = "($self, id)")]
    fn require_rate_index(&self, id: &str) -> PyResult<PyRateIndexConventions> {
        let registry = global_registry()?;
        let inner = registry
            .require_rate_index(&finstack_quant_core::types::IndexId::new(id))
            .map_err(core_to_py)?
            .clone();
        Ok(PyRateIndexConventions { inner })
    }

    #[doc = pydoc!("finstack_quant.valuations.market", "ConventionRegistry.resolve_cds")]
    #[pyo3(text_signature = "($self, currency, doc_clause)")]
    fn resolve_cds(
        &self,
        currency: &Bound<'_, PyAny>,
        doc_clause: &str,
    ) -> PyResult<PyCdsConventionSpec> {
        let registry = global_registry()?;
        let currency = crate::bindings::core::currency::extract_currency(currency)?;
        let doc_clause: CdsDocClause =
            crate::bindings::extract::parse_label(doc_clause, "CDS doc clause")?;
        let key = CdsConventionKey {
            currency,
            doc_clause,
        };
        let inner = registry.resolve_cds(&key).map_err(core_to_py)?.clone();
        Ok(PyCdsConventionSpec { inner })
    }

    #[doc = pydoc!("finstack_quant.valuations.market", "ConventionRegistry.require_swaption")]
    #[pyo3(text_signature = "($self, id)")]
    fn require_swaption(&self, id: &str) -> PyResult<PySwaptionConventions> {
        let registry = global_registry()?;
        let inner = registry
            .require_swaption(&SwaptionConventionId::new(id))
            .map_err(core_to_py)?
            .clone();
        Ok(PySwaptionConventions { inner })
    }

    #[doc = pydoc!("finstack_quant.valuations.market", "ConventionRegistry.require_inflation_swap")]
    #[pyo3(text_signature = "($self, id)")]
    fn require_inflation_swap(&self, id: &str) -> PyResult<PyInflationSwapConventions> {
        let registry = global_registry()?;
        let inner = registry
            .require_inflation_swap(&InflationSwapConventionId::new(id))
            .map_err(core_to_py)?
            .clone();
        Ok(PyInflationSwapConventions { inner })
    }

    #[doc = pydoc!("finstack_quant.valuations.market", "ConventionRegistry.require_ir_future")]
    #[pyo3(text_signature = "($self, id)")]
    fn require_ir_future(&self, id: &str) -> PyResult<PyIrFutureConventions> {
        let registry = global_registry()?;
        let inner = registry
            .require_ir_future(&IrFutureContractId::new(id))
            .map_err(core_to_py)?
            .clone();
        Ok(PyIrFutureConventions { inner })
    }

    #[doc = pydoc!("finstack_quant.valuations.market", "ConventionRegistry.require_xccy")]
    #[pyo3(text_signature = "($self, id)")]
    fn require_xccy(&self, id: &str) -> PyResult<PyXccyConventions> {
        let registry = global_registry()?;
        let inner = registry
            .require_xccy(&XccyConventionId::new(id))
            .map_err(core_to_py)?
            .clone();
        Ok(PyXccyConventions { inner })
    }

    #[doc = pydoc!("finstack_quant.valuations.market", "ConventionRegistry.require_rate_index_on")]
    #[pyo3(text_signature = "($self, id, governing_date)")]
    fn require_rate_index_on<'py>(
        &self,
        py: Python<'py>,
        id: &str,
        governing_date: &Bound<'_, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let registry = global_registry()?;
        let date = crate::bindings::date_utils::py_to_date(governing_date)?;
        let dated = registry
            .require_rate_index_on(&finstack_quant_core::types::IndexId::new(id), date)
            .map_err(core_to_py)?;
        serde_to_py(py, dated)
    }

    #[doc = pydoc!("finstack_quant.valuations.market", "ConventionRegistry.resolve_cds_on")]
    #[pyo3(text_signature = "($self, currency, doc_clause, governing_date)")]
    fn resolve_cds_on<'py>(
        &self,
        py: Python<'py>,
        currency: &Bound<'_, PyAny>,
        doc_clause: &str,
        governing_date: &Bound<'_, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let registry = global_registry()?;
        let currency = crate::bindings::core::currency::extract_currency(currency)?;
        let doc_clause: CdsDocClause =
            crate::bindings::extract::parse_label(doc_clause, "CDS doc clause")?;
        let date = crate::bindings::date_utils::py_to_date(governing_date)?;
        let key = CdsConventionKey {
            currency,
            doc_clause,
        };
        let dated = registry.resolve_cds_on(&key, date).map_err(core_to_py)?;
        serde_to_py(py, dated)
    }

    #[doc = pydoc!("finstack_quant.valuations.market", "ConventionRegistry.require_swaption_on")]
    #[pyo3(text_signature = "($self, id, governing_date)")]
    fn require_swaption_on<'py>(
        &self,
        py: Python<'py>,
        id: &str,
        governing_date: &Bound<'_, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let registry = global_registry()?;
        let date = crate::bindings::date_utils::py_to_date(governing_date)?;
        let dated = registry
            .require_swaption_on(&SwaptionConventionId::new(id), date)
            .map_err(core_to_py)?;
        serde_to_py(py, dated)
    }

    #[doc = pydoc!("finstack_quant.valuations.market", "ConventionRegistry.require_inflation_swap_on")]
    #[pyo3(text_signature = "($self, id, governing_date)")]
    fn require_inflation_swap_on<'py>(
        &self,
        py: Python<'py>,
        id: &str,
        governing_date: &Bound<'_, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let registry = global_registry()?;
        let date = crate::bindings::date_utils::py_to_date(governing_date)?;
        let dated = registry
            .require_inflation_swap_on(&InflationSwapConventionId::new(id), date)
            .map_err(core_to_py)?;
        serde_to_py(py, dated)
    }

    #[doc = pydoc!("finstack_quant.valuations.market", "ConventionRegistry.require_ir_future_on")]
    #[pyo3(text_signature = "($self, id, governing_date)")]
    fn require_ir_future_on<'py>(
        &self,
        py: Python<'py>,
        id: &str,
        governing_date: &Bound<'_, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let registry = global_registry()?;
        let date = crate::bindings::date_utils::py_to_date(governing_date)?;
        let dated = registry
            .require_ir_future_on(&IrFutureContractId::new(id), date)
            .map_err(core_to_py)?;
        serde_to_py(py, dated)
    }

    #[doc = pydoc!("finstack_quant.valuations.market", "ConventionRegistry.require_xccy_on")]
    #[pyo3(text_signature = "($self, id, governing_date)")]
    fn require_xccy_on<'py>(
        &self,
        py: Python<'py>,
        id: &str,
        governing_date: &Bound<'_, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let registry = global_registry()?;
        let date = crate::bindings::date_utils::py_to_date(governing_date)?;
        let dated = registry
            .require_xccy_on(&XccyConventionId::new(id), date)
            .map_err(core_to_py)?;
        serde_to_py(py, dated)
    }

    fn __repr__(&self) -> String {
        "ConventionRegistry(global)".to_string()
    }
}

/// Register the `finstack_quant.valuations.market` submodule on `parent`.
pub(crate) fn register(py: Python<'_>, parent: &Bound<'_, PyModule>) -> PyResult<()> {
    let m = crate::bindings::module_utils::new_submodule(parent, "market")?;
    m.setattr(
        "__doc__",
        pydoc!("finstack_quant.valuations.market", "__module__"),
    )?;
    m.add_function(pyo3::wrap_pyfunction!(listed_product_catalog, &m)?)?;
    m.add_class::<PyConventionRegistry>()?;
    m.add_class::<PyRateIndexConventions>()?;
    m.add_class::<PyCdsConventionSpec>()?;
    m.add_class::<PySwaptionConventions>()?;
    m.add_class::<PyInflationSwapConventions>()?;
    m.add_class::<PyXccyConventions>()?;
    m.add_class::<PyIrFutureConventions>()?;
    let all = PyList::new(py, EXPORTS)?;
    m.setattr("__all__", all)?;
    crate::bindings::module_utils::attach_submodule(parent, &m)?;
    Ok(())
}

#[doc = pydoc!("finstack_quant.valuations.market", "listed_product_catalog")]
#[pyfunction(signature = (exchange=None))]
fn listed_product_catalog<'py>(
    py: Python<'py>,
    exchange: Option<&str>,
) -> PyResult<Bound<'py, PyAny>> {
    let exchange = exchange
        .map(str::parse::<finstack_quant_valuations::market::listed::ListedExchange>)
        .transpose()
        .map_err(value_error)?;
    let rows = finstack_quant_valuations::market::listed::listed_product_catalog(exchange)
        .map_err(core_to_py)?;
    serde_to_py(py, &rows)
}
