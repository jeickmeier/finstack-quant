//! Python wrappers for margin metric types.
//!
//! The Rust factories are `MarginUtilization::new`, `ExcessCollateral::new`,
//! `MarginFundingCost::calculate` and `Haircut01::calculate`; Python exposes
//! each as the class constructor (the documented host idiom for
//! compute-on-construct value objects).

use crate::bindings::core::currency::extract_currency;
use crate::bindings::core::money::PyMoney;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::macros::{py_getters, serde_repr, tabular_methods, wire_methods};
use crate::errors::core_to_py;
use finstack_quant_core::money::Money;
use pyo3::prelude::*;

fn money(amount: f64, currency: &Bound<'_, PyAny>) -> PyResult<Money> {
    Money::new(amount, extract_currency(currency)?).map_err(core_to_py)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._metrics", "MarginUtilization")]
#[pyclass(
    name = "MarginUtilization",
    module = "finstack_quant.margin",
    skip_from_py_object,
    frozen
)]
#[derive(Clone)]
pub struct PyMarginUtilization {
    inner: finstack_quant_margin::metrics::MarginUtilization,
}

serde_repr!(PyMarginUtilization, "MarginUtilization");
wire_methods!(
    PyMarginUtilization,
    finstack_quant_margin::metrics::MarginUtilization,
    "MarginUtilization",
    module = "finstack_quant.margin._metrics"
);
py_getters!(PyMarginUtilization("MarginUtilization", module = "finstack_quant.margin._metrics") |s| {
    posted -> PyMoney = PyMoney::from_inner(s.inner.posted);
    required -> PyMoney = PyMoney::from_inner(s.inner.required);
    ratio -> f64 = s.inner.ratio;
});

#[pymethods]
impl PyMarginUtilization {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._metrics", "MarginUtilization.__init__")]
    #[new]
    fn new(
        posted_amount: f64,
        required_amount: f64,
        currency: &Bound<'_, PyAny>,
    ) -> PyResult<Self> {
        Ok(Self {
            inner: finstack_quant_margin::metrics::MarginUtilization::new(
                money(posted_amount, currency)?,
                money(required_amount, currency)?,
            )
            .map_err(core_to_py)?,
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._metrics", "MarginUtilization.is_adequate")]
    fn is_adequate(&self) -> bool {
        self.inner.is_adequate()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._metrics", "MarginUtilization.shortfall")]
    fn shortfall(&self) -> PyResult<PyMoney> {
        self.inner
            .shortfall()
            .map(PyMoney::from_inner)
            .map_err(core_to_py)
    }
}

impl PyMarginUtilization {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyMarginUtilization,
    "MarginUtilization",
    module = "finstack_quant.margin._metrics"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._metrics", "ExcessCollateral")]
#[pyclass(
    name = "ExcessCollateral",
    module = "finstack_quant.margin",
    skip_from_py_object,
    frozen
)]
#[derive(Clone)]
pub struct PyExcessCollateral {
    inner: finstack_quant_margin::metrics::ExcessCollateral,
}

serde_repr!(PyExcessCollateral, "ExcessCollateral");
wire_methods!(
    PyExcessCollateral,
    finstack_quant_margin::metrics::ExcessCollateral,
    "ExcessCollateral",
    module = "finstack_quant.margin._metrics"
);
py_getters!(PyExcessCollateral("ExcessCollateral", module = "finstack_quant.margin._metrics") |s| {
    collateral_value -> PyMoney = PyMoney::from_inner(s.inner.collateral_value);
    required_value -> PyMoney = PyMoney::from_inner(s.inner.required_value);
    excess -> PyMoney = PyMoney::from_inner(s.inner.excess);
});

#[pymethods]
impl PyExcessCollateral {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._metrics", "ExcessCollateral.__init__")]
    #[new]
    fn new(
        collateral_value: f64,
        required_value: f64,
        currency: &Bound<'_, PyAny>,
    ) -> PyResult<Self> {
        Ok(Self {
            inner: finstack_quant_margin::metrics::ExcessCollateral::new(
                money(collateral_value, currency)?,
                money(required_value, currency)?,
            )
            .map_err(core_to_py)?,
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._metrics", "ExcessCollateral.has_excess")]
    fn has_excess(&self) -> bool {
        self.inner.has_excess()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._metrics", "ExcessCollateral.has_shortfall")]
    fn has_shortfall(&self) -> bool {
        self.inner.has_shortfall()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._metrics", "ExcessCollateral.excess_percentage")]
    fn excess_percentage(&self) -> f64 {
        self.inner.excess_percentage()
    }
}

impl PyExcessCollateral {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyExcessCollateral,
    "ExcessCollateral",
    module = "finstack_quant.margin._metrics"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._metrics", "MarginFundingCost")]
#[pyclass(
    name = "MarginFundingCost",
    module = "finstack_quant.margin",
    skip_from_py_object,
    frozen
)]
#[derive(Clone)]
pub struct PyMarginFundingCost {
    inner: finstack_quant_margin::metrics::MarginFundingCost,
}

serde_repr!(PyMarginFundingCost, "MarginFundingCost");
wire_methods!(
    PyMarginFundingCost,
    finstack_quant_margin::metrics::MarginFundingCost,
    "MarginFundingCost",
    module = "finstack_quant.margin._metrics"
);
py_getters!(PyMarginFundingCost("MarginFundingCost", module = "finstack_quant.margin._metrics") |s| {
    margin_posted -> PyMoney = PyMoney::from_inner(s.inner.margin_posted);
    funding_rate -> f64 = s.inner.funding_rate;
    collateral_rate -> f64 = s.inner.collateral_rate;
    annual_cost -> PyMoney = PyMoney::from_inner(s.inner.annual_cost);
});

#[pymethods]
impl PyMarginFundingCost {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._metrics", "MarginFundingCost.__init__")]
    #[new]
    fn new(
        margin_posted: f64,
        funding_rate: f64,
        collateral_rate: f64,
        currency: &Bound<'_, PyAny>,
    ) -> PyResult<Self> {
        Ok(Self {
            inner: finstack_quant_margin::metrics::MarginFundingCost::calculate(
                money(margin_posted, currency)?,
                funding_rate,
                collateral_rate,
            )
            .map_err(core_to_py)?,
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._metrics", "MarginFundingCost.spread_rate")]
    fn spread_rate(&self) -> f64 {
        self.inner.spread_rate()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._metrics", "MarginFundingCost.spread_bp")]
    fn spread_bp(&self) -> f64 {
        self.inner.spread_bp()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._metrics", "MarginFundingCost.cost_for_period")]
    fn cost_for_period(&self, year_fraction: f64) -> PyResult<PyMoney> {
        self.inner
            .cost_for_period(year_fraction)
            .map(PyMoney::from_inner)
            .map_err(core_to_py)
    }
}

impl PyMarginFundingCost {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyMarginFundingCost,
    "MarginFundingCost",
    module = "finstack_quant.margin._metrics"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._metrics", "Haircut01")]
#[pyclass(
    name = "Haircut01",
    module = "finstack_quant.margin",
    skip_from_py_object,
    frozen
)]
#[derive(Clone)]
pub struct PyHaircut01 {
    inner: finstack_quant_margin::metrics::Haircut01,
}

serde_repr!(PyHaircut01, "Haircut01");
wire_methods!(
    PyHaircut01,
    finstack_quant_margin::metrics::Haircut01,
    "Haircut01",
    module = "finstack_quant.margin._metrics"
);
py_getters!(PyHaircut01("Haircut01", module = "finstack_quant.margin._metrics") |s| {
    collateral_value -> PyMoney = PyMoney::from_inner(s.inner.collateral_value);
    current_haircut -> f64 = s.inner.current_haircut;
    pv_change -> PyMoney = PyMoney::from_inner(s.inner.pv_change);
});

#[pymethods]
impl PyHaircut01 {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._metrics", "Haircut01.__init__")]
    #[new]
    fn new(
        collateral_value: f64,
        current_haircut: f64,
        currency: &Bound<'_, PyAny>,
    ) -> PyResult<Self> {
        Ok(Self {
            inner: finstack_quant_margin::metrics::Haircut01::calculate(
                money(collateral_value, currency)?,
                current_haircut,
            )
            .map_err(core_to_py)?,
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._metrics", "Haircut01.haircut_bp")]
    fn haircut_bp(&self) -> f64 {
        self.inner.haircut_bp()
    }
}

impl PyHaircut01 {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyHaircut01,
    "Haircut01",
    module = "finstack_quant.margin._metrics"
);

/// Register metric classes.
pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyMarginUtilization>()?;
    m.add_class::<PyExcessCollateral>()?;
    m.add_class::<PyMarginFundingCost>()?;
    m.add_class::<PyHaircut01>()?;
    Ok(())
}
