//! Python wrappers for margin calculators (VM + IM result types).

use super::types::{PyCsaSpec, PyImMethodology};
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::date_utils::{date_to_py, py_to_date};
use crate::bindings::json_bridge::serde_to_py;
use crate::bindings::macros::{py_getters, tabular_methods, wire_methods};
use crate::bindings::table_builders::TableBuilder;
use crate::errors::core_to_py;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;
use finstack_quant_margin as fm;
use pyo3::prelude::*;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._calculators", "VmResult")]
#[pyclass(
    name = "VmResult",
    module = "finstack_quant.margin",
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyVmResult {
    pub(super) inner: fm::calculators::VmResult,
}

wire_methods!(
    PyVmResult,
    fm::calculators::VmResult,
    "VmResult",
    module = "finstack_quant.margin._calculators"
);
py_getters!(PyVmResult |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._calculators", "VmResult.gross_exposure")]
    gross_exposure -> f64 = s.inner.gross_exposure.amount();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._calculators", "VmResult.net_exposure")]
    net_exposure -> f64 = s.inner.net_exposure.amount();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._calculators", "VmResult.post_amount")]
    post_amount -> f64 = s.inner.post_amount.amount();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._calculators", "VmResult.collect_amount")]
    collect_amount -> f64 = s.inner.collect_amount.amount();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._calculators", "VmResult.net_margin")]
    net_margin -> f64 = s.inner.net_margin().amount();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._calculators", "VmResult.threshold")]
    threshold -> f64 = s.inner.threshold.amount();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._calculators", "VmResult.independent_amount")]
    independent_amount -> f64 = s.inner.independent_amount.amount();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._calculators", "VmResult.collateral_balance")]
    collateral_balance -> f64 = s.inner.collateral_balance.amount();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._calculators", "VmResult.unrounded_call")]
    unrounded_call -> f64 = s.inner.unrounded_call.amount();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._calculators", "VmResult.mta")]
    mta -> f64 = s.inner.mta.amount();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._calculators", "VmResult.rounding_increment")]
    rounding_increment -> f64 = s.inner.rounding_increment.amount();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._calculators", "VmResult.currency")]
    currency -> String = s.inner.gross_exposure.currency().to_string();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._calculators", "VmResult.requires_call")]
    requires_call -> bool = s.inner.requires_call();
});

#[pymethods]
impl PyVmResult {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._calculators", "VmResult.date")]
    #[getter]
    fn date<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        date_to_py(py, self.inner.date)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._calculators", "VmResult.settlement_date")]
    #[getter]
    fn settlement_date<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        date_to_py(py, self.inner.settlement_date)
    }

    fn __repr__(&self) -> String {
        format!(
            "VmResult(date={}, post={:.2}, collect={:.2}, requires_call={}, settlement_date={})",
            self.inner.date,
            self.inner.post_amount.amount(),
            self.inner.collect_amount.amount(),
            if self.inner.requires_call() {
                "True"
            } else {
                "False"
            },
            self.inner.settlement_date,
        )
    }
}

impl PyVmResult {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        TableBuilder::new()
            .utf8("date", vec![self.inner.date.to_string()])?
            .utf8(
                "settlement_date",
                vec![self.inner.settlement_date.to_string()],
            )?
            .f64("gross_exposure", vec![self.inner.gross_exposure.amount()])?
            .f64("threshold", vec![self.inner.threshold.amount()])?
            .f64(
                "independent_amount",
                vec![self.inner.independent_amount.amount()],
            )?
            .f64("net_exposure", vec![self.inner.net_exposure.amount()])?
            .f64(
                "collateral_balance",
                vec![self.inner.collateral_balance.amount()],
            )?
            .f64("unrounded_call", vec![self.inner.unrounded_call.amount()])?
            .f64("mta", vec![self.inner.mta.amount()])?
            .f64(
                "rounding_increment",
                vec![self.inner.rounding_increment.amount()],
            )?
            .f64("post_amount", vec![self.inner.post_amount.amount()])?
            .f64("collect_amount", vec![self.inner.collect_amount.amount()])?
            .f64("net_margin", vec![self.inner.net_margin().amount()])?
            .bool("requires_call", vec![self.inner.requires_call()])?
            .utf8(
                "currency",
                vec![self.inner.gross_exposure.currency().to_string()],
            )?
            .build()
    }
}

tabular_methods!(
    PyVmResult,
    "VmResult",
    module = "finstack_quant.margin._calculators"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._calculators", "VmCalculator")]
#[pyclass(
    name = "VmCalculator",
    module = "finstack_quant.margin",
    skip_from_py_object
)]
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
        .map(|(date, amount)| Ok((date, Money::new(amount, currency).map_err(core_to_py)?)))
        .collect()
}

py_getters!(PyVmCalculator |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._calculators", "VmCalculator.csa")]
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
        currency: &str,
        as_of: &Bound<'_, PyAny>,
    ) -> PyResult<PyVmResult> {
        let ccy: Currency = currency.parse().map_err(crate::errors::core_to_py)?;
        let exp = Money::new(exposure, ccy).map_err(core_to_py)?;
        let posted = Money::new(posted_collateral, ccy).map_err(core_to_py)?;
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
        exposures: &Bound<'_, PyAny>,
        initial_collateral: f64,
    ) -> PyResult<PyArrowTable> {
        let currency = self.inner.get_csa().base_currency;
        let exposures = extract_dated_exposures(exposures, currency)?;
        let initial = Money::new(initial_collateral, currency).map_err(core_to_py)?;
        let calls = self
            .inner
            .generate_margin_calls(&exposures, initial)
            .map_err(core_to_py)?;
        let table = fm::types::MarginCall::to_table(&calls).map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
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
#[pyclass(
    name = "ImResult",
    module = "finstack_quant.margin",
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyImResult {
    pub(super) inner: fm::calculators::ImResult,
}

impl PyImResult {
    pub(crate) fn from_inner(inner: fm::calculators::ImResult) -> Self {
        Self { inner }
    }
}

wire_methods!(
    PyImResult,
    fm::calculators::ImResult,
    "ImResult",
    module = "finstack_quant.margin._calculators"
);
py_getters!(PyImResult |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._calculators", "ImResult.amount")]
    amount -> f64 = s.inner.amount.amount();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._calculators", "ImResult.currency")]
    currency -> String = s.inner.amount.currency().to_string();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._calculators", "ImResult.methodology")]
    methodology -> PyImMethodology = PyImMethodology { inner: s.inner.methodology };
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._calculators", "ImResult.mpor_days")]
    mpor_days -> u32 = s.inner.mpor_days;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._calculators", "ImResult.approximation")]
    approximation -> bool = s.inner.approximation;
});

#[pymethods]
impl PyImResult {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._calculators", "ImResult.as_of")]
    #[getter]
    fn as_of<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        date_to_py(py, self.inner.as_of)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._calculators", "ImResult.simm_detail")]
    #[getter]
    fn simm_detail<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.simm_detail)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._calculators", "ImResult.breakdown_keys")]
    fn breakdown_keys(&self) -> Vec<String> {
        self.inner.breakdown_keys().map(str::to_owned).collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._calculators", "ImResult.breakdown_amount")]
    fn breakdown_amount(&self, key: &str) -> Option<f64> {
        self.inner.breakdown_amount(key).map(|money| money.amount())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._calculators", "ImResult.to_breakdown_table")]
    fn to_breakdown_table(&self) -> PyResult<PyArrowTable> {
        let risk_classes: Vec<String> = self.inner.breakdown.keys().cloned().collect();
        let amounts: Vec<f64> = self
            .inner
            .breakdown
            .values()
            .map(|money| money.amount())
            .collect();
        let currencies: Vec<String> = self
            .inner
            .breakdown
            .values()
            .map(|money| money.currency().to_string())
            .collect();

        TableBuilder::new()
            .utf8("risk_class", risk_classes)?
            .f64("amount", amounts)?
            .utf8("currency", currencies)?
            .build()
    }

    fn __repr__(&self) -> String {
        format!(
            "ImResult(amount={:.2}, currency={}, methodology={}, mpor_days={}, as_of={}, approximation={})",
            self.inner.amount.amount(),
            self.inner.amount.currency(),
            self.inner.methodology,
            self.inner.mpor_days,
            self.inner.as_of,
            if self.inner.approximation {
                "True"
            } else {
                "False"
            }
        )
    }
}

impl PyImResult {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        TableBuilder::new()
            .f64("amount", vec![self.inner.amount.amount()])?
            .utf8("currency", vec![self.inner.amount.currency().to_string()])?
            .utf8("methodology", vec![self.inner.methodology.to_string()])?
            .i64("mpor_days", vec![i64::from(self.inner.mpor_days)])?
            .utf8("as_of", vec![self.inner.as_of.to_string()])?
            .bool("approximation", vec![self.inner.approximation])?
            .build()
    }
}

tabular_methods!(
    PyImResult,
    "ImResult",
    module = "finstack_quant.margin._calculators"
);

/// Register calculator classes.
pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyVmResult>()?;
    m.add_class::<PyVmCalculator>()?;
    m.add_class::<PyImResult>()?;
    Ok(())
}
