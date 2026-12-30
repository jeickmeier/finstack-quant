//! Python wrappers for margin calculators (VM + IM result types).

use super::frame::money;
use super::types::{PyCollateralAssetClass, PyCsaSpec, PyImMethodology, PyMarginCallType};
use crate::bindings::core::currency::extract_currency;
use crate::bindings::core::money::PyMoney;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::date_utils::{date_to_py, py_to_date};
use crate::bindings::macros::{
    plot_accessor, py_getters, py_py_getters, serde_getters, serde_repr, tabular_methods,
    wire_methods,
};
use crate::errors::core_to_py;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;
use finstack_quant_margin as fm;
use pyo3::prelude::*;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._calculators", "VmResult")]
#[pyclass(name = "VmResult", module = "finstack_quant.margin", frozen)]
#[derive(Clone)]
pub struct PyVmResult {
    pub(super) inner: fm::calculators::VmResult,
}

serde_repr!(PyVmResult, "VmResult");
wire_methods!(
    PyVmResult,
    fm::calculators::VmResult,
    "VmResult",
    module = "finstack_quant.margin._calculators"
);
py_getters!(PyVmResult("VmResult", module = "finstack_quant.margin._calculators") |s| {
    gross_exposure -> PyMoney = PyMoney::from_inner(s.inner.gross_exposure);
    net_exposure -> PyMoney = PyMoney::from_inner(s.inner.net_exposure);
    post_amount -> PyMoney = PyMoney::from_inner(s.inner.post_amount);
    collect_amount -> PyMoney = PyMoney::from_inner(s.inner.collect_amount);
    net_margin -> PyMoney = PyMoney::from_inner(s.inner.net_margin());
    threshold -> PyMoney = PyMoney::from_inner(s.inner.threshold);
    independent_amount -> PyMoney = PyMoney::from_inner(s.inner.independent_amount);
    collateral_balance -> PyMoney = PyMoney::from_inner(s.inner.collateral_balance);
    unrounded_call -> PyMoney = PyMoney::from_inner(s.inner.unrounded_call);
    mta -> PyMoney = PyMoney::from_inner(s.inner.mta);
    rounding_increment -> PyMoney = PyMoney::from_inner(s.inner.rounding_increment);
    requires_call -> bool = s.inner.requires_call();
});
py_py_getters!(PyVmResult("VmResult", module = "finstack_quant.margin._calculators") |s, py, 'py| {
    date -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.date);
    settlement_date -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.settlement_date);
});

tabular_methods!(
    PyVmResult,
    "VmResult",
    module = "finstack_quant.margin._calculators",
    table = to_table
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._calculators", "MarginCall")]
#[pyclass(name = "MarginCall", module = "finstack_quant.margin", frozen)]
#[derive(Clone)]
pub struct PyMarginCall {
    inner: fm::types::MarginCall,
}

serde_repr!(PyMarginCall, "MarginCall");
wire_methods!(
    PyMarginCall,
    fm::types::MarginCall,
    "MarginCall",
    module = "finstack_quant.margin._calculators"
);

py_getters!(PyMarginCall("MarginCall", module = "finstack_quant.margin._calculators") |s| {
    call_type -> PyMarginCallType = PyMarginCallType { inner: s.inner.call_type };
    amount -> PyMoney = PyMoney::from_inner(s.inner.amount);
    mtm_trigger -> PyMoney = PyMoney::from_inner(s.inner.mtm_trigger);
    threshold -> PyMoney = PyMoney::from_inner(s.inner.threshold);
    mta_applied -> PyMoney = PyMoney::from_inner(s.inner.mta_applied);
    collateral_type -> Option<PyCollateralAssetClass> = s.inner.collateral_type.map(|inner| PyCollateralAssetClass { inner });
});
py_py_getters!(PyMarginCall("MarginCall", module = "finstack_quant.margin._calculators") |s, py, 'py| {
    call_date -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.call_date);
    settlement_date -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.settlement_date);
});

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._calculators", "MarginCallSchedule")]
#[pyclass(name = "MarginCallSchedule", module = "finstack_quant.margin", frozen)]
pub struct PyMarginCallSchedule {
    inner: Vec<fm::types::MarginCall>,
}

serde_repr!(PyMarginCallSchedule, "MarginCallSchedule");
wire_methods!(
    PyMarginCallSchedule,
    Vec<fm::types::MarginCall>,
    "MarginCallSchedule",
    module = "finstack_quant.margin._calculators"
);

py_getters!(PyMarginCallSchedule("MarginCallSchedule", module = "finstack_quant.margin._calculators") |s| {
    calls -> Vec<PyMarginCall> = s.inner.iter().cloned().map(|inner| PyMarginCall { inner }).collect();
});
plot_accessor!(
    PyMarginCallSchedule,
    "MarginCallSchedule",
    module = "finstack_quant.margin._calculators"
);

impl PyMarginCallSchedule {
    fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = fm::types::MarginCall::to_table(&self.inner).map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyMarginCallSchedule,
    "MarginCallSchedule",
    module = "finstack_quant.margin._calculators"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._calculators", "VmCalculator")]
#[pyclass(name = "VmCalculator", module = "finstack_quant.margin", frozen)]
#[derive(Clone)]
pub struct PyVmCalculator {
    inner: fm::calculators::VmCalculator,
}

/// Convert ``list[tuple[date-like, float]]``, ``pandas.Series``, or a 2-column DataFrame into dated
/// exposures in ``currency``.
fn extract_dated_exposures(
    obj: &Bound<'_, PyAny>,
    currency: Currency,
) -> PyResult<Vec<(finstack_quant_core::dates::Date, Money)>> {
    super::frame::dated_pairs_from_series_or_list(obj)?
        .into_iter()
        .map(|(date, amount)| Ok((date, money(amount, currency)?)))
        .collect()
}

py_getters!(PyVmCalculator("VmCalculator", module = "finstack_quant.margin._calculators") |s| {
    csa -> PyCsaSpec = PyCsaSpec { inner: s.inner.get_csa().clone() };
});

#[pymethods]
impl PyVmCalculator {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._calculators", "VmCalculator.__init__")]
    #[new]
    fn new(csa: &PyCsaSpec) -> Self {
        Self {
            inner: fm::calculators::VmCalculator::new(csa.inner.clone()),
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._calculators", "VmCalculator.calculate")]
    #[pyo3(signature = (exposure, posted_collateral, currency, as_of))]
    fn calculate(
        &self,
        exposure: f64,
        posted_collateral: f64,
        currency: &Bound<'_, PyAny>,
        as_of: &Bound<'_, PyAny>,
    ) -> PyResult<PyVmResult> {
        let ccy = extract_currency(currency)?;
        let exp = money(exposure, ccy)?;
        let posted = money(posted_collateral, ccy)?;
        let as_of = py_to_date(as_of)?;
        let result = self
            .inner
            .calculate(exp, posted, as_of)
            .map_err(core_to_py)?;
        Ok(PyVmResult { inner: result })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._calculators", "VmCalculator.generate_margin_calls")]
    #[pyo3(signature = (exposures, initial_collateral))]
    fn generate_margin_calls(
        &self,
        py: Python<'_>,
        exposures: &Bound<'_, PyAny>,
        initial_collateral: f64,
    ) -> PyResult<PyMarginCallSchedule> {
        let currency = self.inner.get_csa().base_currency;
        let exposures = extract_dated_exposures(exposures, currency)?;
        let initial = money(initial_collateral, currency)?;
        let inner = py
            .detach(|| self.inner.generate_margin_calls(&exposures, initial))
            .map_err(core_to_py)?;
        Ok(PyMarginCallSchedule { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._calculators", "VmCalculator.margin_call_dates")]
    #[pyo3(signature = (start, end))]
    fn margin_call_dates<'py>(
        &self,
        py: Python<'py>,
        start: &Bound<'py, PyAny>,
        end: &Bound<'py, PyAny>,
    ) -> PyResult<Vec<Bound<'py, PyAny>>> {
        let dates = self
            .inner
            .margin_call_dates(py_to_date(start)?, py_to_date(end)?)
            .map_err(core_to_py)?;
        crate::bindings::date_utils::dates_to_pylist(py, &dates)
    }

    fn __repr__(&self) -> String {
        format!(
            "VmCalculator(csa={:?}, currency={}, threshold={:.2}, mta={:.2}, frequency={})",
            self.inner.get_csa().id,
            self.inner.get_csa().base_currency,
            self.inner.get_csa().vm_threshold().amount(),
            self.inner.get_csa().vm_params.mta.amount(),
            self.inner.get_csa().vm_params.frequency,
        )
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._calculators", "ImResult")]
#[pyclass(name = "ImResult", module = "finstack_quant.margin", frozen)]
#[derive(Clone)]
pub struct PyImResult {
    pub(super) inner: fm::calculators::ImResult,
}

impl PyImResult {
    pub(crate) fn from_inner(inner: fm::calculators::ImResult) -> Self {
        Self { inner }
    }
}

serde_repr!(PyImResult, "ImResult");
plot_accessor!(
    PyImResult,
    "ImResult",
    module = "finstack_quant.margin._calculators"
);

wire_methods!(
    PyImResult,
    fm::calculators::ImResult,
    "ImResult",
    module = "finstack_quant.margin._calculators"
);
py_getters!(PyImResult("ImResult", module = "finstack_quant.margin._calculators") |s| {
    amount -> PyMoney = PyMoney::from_inner(s.inner.amount);
    methodology -> PyImMethodology = PyImMethodology { inner: s.inner.methodology };
    mpor_days -> u32 = s.inner.mpor_days;
    approximation -> bool = s.inner.approximation;
});
py_py_getters!(PyImResult("ImResult", module = "finstack_quant.margin._calculators") |s, py, 'py| {
    as_of -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.as_of);
});
serde_getters!(
    PyImResult("ImResult", module = "finstack_quant.margin._calculators") | s | {
        simm_detail = &s.inner.simm_detail;
    }
);

#[pymethods]
impl PyImResult {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._calculators", "ImResult.breakdown_keys")]
    fn breakdown_keys(&self) -> Vec<String> {
        self.inner.breakdown_keys().map(str::to_owned).collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._calculators", "ImResult.breakdown_amount")]
    fn breakdown_amount(&self, key: &str) -> Option<PyMoney> {
        self.inner.breakdown_amount(key).map(PyMoney::from_inner)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._calculators", "ImResult.to_breakdown_table")]
    fn to_breakdown_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_breakdown_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyImResult,
    "ImResult",
    module = "finstack_quant.margin._calculators",
    table = to_table
);

/// Register calculator classes.
pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyMarginCall>()?;
    m.add_class::<PyMarginCallSchedule>()?;
    m.add_class::<PyVmResult>()?;
    m.add_class::<PyVmCalculator>()?;
    m.add_class::<PyImResult>()?;
    Ok(())
}
