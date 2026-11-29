//! Python wrappers for capital-structure specs (waterfall + ECF sweep + PIK toggle)
//! and the evaluated capital-structure cashflows.
//!
//! Mirrors `finstack_quant_statements::capital_structure::{WaterfallSpec, EcfSweepSpec,
//! PikToggleSpec, PaymentClassSpec, PaymentPriority, CapitalStructureCashflows}`.
//! All classes support JSON round-trip via `from_json`/`to_json`.

use crate::bindings::core::money::PyMoney;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::extract::{label, parse_label};
use crate::bindings::macros::{tabular_methods, wire_methods};
use crate::bindings::pydoc::pydoc;
use crate::errors::statements_to_py;
use finstack_quant_statements::capital_structure::{
    CapitalStructureCashflows, EcfSweepSpec, PaymentClassSpec, PaymentPriority, PikToggleSpec,
    WaterfallSpec,
};
use pyo3::prelude::*;
use pyo3::types::PyDict;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._capital_structure", "EcfSweepSpec")]
#[pyclass(
    name = "EcfSweepSpec",
    module = "finstack_quant.statements",
    eq,
    skip_from_py_object
)]
#[derive(Clone, PartialEq)]
pub struct PyEcfSweepSpec {
    pub(super) inner: EcfSweepSpec,
}

wire_methods!(
    PyEcfSweepSpec,
    EcfSweepSpec,
    "EcfSweepSpec",
    module = "finstack_quant.statements._capital_structure"
);

#[pymethods]
impl PyEcfSweepSpec {
    #[doc = pydoc!("finstack_quant.statements._capital_structure", "EcfSweepSpec.__init__")]
    #[new]
    #[pyo3(
        signature = (**fields),
        text_signature = "(*, cash_measure, sweep_percentage, facilities, deductions=[], credits=[], payment_lag_days=None)"
    )]
    fn new(py: Python<'_>, fields: Option<&Bound<'_, pyo3::types::PyDict>>) -> PyResult<Self> {
        Ok(Self {
            inner: crate::bindings::module_utils::fields_from_py(py, fields, "EcfSweepSpec")?,
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._capital_structure", "EcfSweepSpec.validate")]
    #[pyo3(text_signature = "($self)")]
    fn validate(&self) -> PyResult<()> {
        self.inner.validate().map_err(statements_to_py)
    }

    #[doc = pydoc!("finstack_quant.statements._capital_structure", "EcfSweepSpec.cash_measure")]
    #[getter]
    fn cash_measure(&self) -> &str {
        &self.inner.cash_measure
    }

    #[doc = pydoc!("finstack_quant.statements._capital_structure", "EcfSweepSpec.deductions")]
    #[getter]
    fn deductions<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        crate::bindings::json_bridge::serde_to_py(py, &self.inner.deductions)
    }

    #[doc = pydoc!("finstack_quant.statements._capital_structure", "EcfSweepSpec.credits")]
    #[getter]
    fn credits<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        crate::bindings::json_bridge::serde_to_py(py, &self.inner.credits)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._capital_structure", "EcfSweepSpec.sweep_percentage")]
    #[getter]
    fn sweep_percentage(&self) -> f64 {
        self.inner.sweep_percentage
    }

    #[doc = pydoc!("finstack_quant.statements._capital_structure", "EcfSweepSpec.payment_lag_days")]
    #[getter]
    fn payment_lag_days(&self) -> Option<u32> {
        self.inner.payment_lag_days
    }

    #[doc = pydoc!("finstack_quant.statements._capital_structure", "EcfSweepSpec.facilities")]
    #[getter]
    fn facilities<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        crate::bindings::json_bridge::serde_to_py(py, &self.inner.facilities)
    }

    fn __repr__(&self) -> String {
        format!(
            "EcfSweepSpec(cash_measure={:?}, sweep_percentage={})",
            self.inner.cash_measure, self.inner.sweep_percentage
        )
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._capital_structure", "PikToggleSpec")]
#[pyclass(
    name = "PikToggleSpec",
    module = "finstack_quant.statements",
    eq,
    skip_from_py_object
)]
#[derive(Clone, PartialEq)]
pub struct PyPikToggleSpec {
    pub(super) inner: PikToggleSpec,
}

wire_methods!(
    PyPikToggleSpec,
    PikToggleSpec,
    "PikToggleSpec",
    module = "finstack_quant.statements._capital_structure"
);

#[pymethods]
impl PyPikToggleSpec {
    #[doc = pydoc!("finstack_quant.statements._capital_structure", "PikToggleSpec.__init__")]
    #[new]
    #[pyo3(
        signature = (**fields),
        text_signature = "(*, liquidity_metric, threshold, elections)"
    )]
    fn new(py: Python<'_>, fields: Option<&Bound<'_, pyo3::types::PyDict>>) -> PyResult<Self> {
        Ok(Self {
            inner: crate::bindings::module_utils::fields_from_py(py, fields, "PikToggleSpec")?,
        })
    }

    #[doc = pydoc!("finstack_quant.statements._capital_structure", "PikToggleSpec.validate")]
    fn validate(&self) -> PyResult<()> {
        self.inner.validate().map_err(statements_to_py)
    }

    #[doc = pydoc!("finstack_quant.statements._capital_structure", "PikToggleSpec.liquidity_metric")]
    #[getter]
    fn liquidity_metric(&self) -> &str {
        &self.inner.liquidity_metric
    }

    #[doc = pydoc!("finstack_quant.statements._capital_structure", "PikToggleSpec.threshold")]
    #[getter]
    fn threshold(&self) -> f64 {
        self.inner.threshold
    }

    #[doc = pydoc!("finstack_quant.statements._capital_structure", "PikToggleSpec.elections")]
    #[getter]
    fn elections<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        crate::bindings::json_bridge::serde_to_py(py, &self.inner.elections)
    }

    fn __repr__(&self) -> String {
        format!(
            "PikToggleSpec(liquidity_metric={:?}, threshold={}, elections={})",
            self.inner.liquidity_metric,
            self.inner.threshold,
            self.inner.elections.len()
        )
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._capital_structure", "PaymentClassSpec")]
#[pyclass(
    name = "PaymentClassSpec",
    module = "finstack_quant.statements",
    eq,
    skip_from_py_object
)]
#[derive(Clone, PartialEq)]
pub struct PyPaymentClassSpec {
    pub(super) inner: PaymentClassSpec,
}

wire_methods!(
    PyPaymentClassSpec,
    PaymentClassSpec,
    "PaymentClassSpec",
    module = "finstack_quant.statements._capital_structure"
);

#[pymethods]
impl PyPaymentClassSpec {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._capital_structure", "PaymentClassSpec.__init__")]
    #[new]
    #[pyo3(text_signature = "(id, rank, instrument_ids)")]
    fn new(id: String, rank: u32, instrument_ids: Vec<String>) -> Self {
        Self {
            inner: PaymentClassSpec {
                id,
                rank,
                instrument_ids,
            },
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._capital_structure", "PaymentClassSpec.id")]
    #[getter]
    fn id(&self) -> &str {
        &self.inner.id
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._capital_structure", "PaymentClassSpec.rank")]
    #[getter]
    fn rank(&self) -> u32 {
        self.inner.rank
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._capital_structure", "PaymentClassSpec.instrument_ids")]
    #[getter]
    fn instrument_ids(&self) -> Vec<String> {
        self.inner.instrument_ids.clone()
    }

    fn __repr__(&self) -> String {
        format!(
            "PaymentClassSpec(id={:?}, rank={}, instrument_ids={:?})",
            self.inner.id, self.inner.rank, self.inner.instrument_ids
        )
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._capital_structure", "WaterfallSpec")]
#[pyclass(
    name = "WaterfallSpec",
    module = "finstack_quant.statements",
    eq,
    skip_from_py_object
)]
#[derive(Clone, PartialEq)]
pub struct PyWaterfallSpec {
    pub(super) inner: WaterfallSpec,
}

wire_methods!(
    PyWaterfallSpec,
    WaterfallSpec,
    "WaterfallSpec",
    module = "finstack_quant.statements._capital_structure"
);

#[pymethods]
impl PyWaterfallSpec {
    #[doc = pydoc!("finstack_quant.statements._capital_structure", "WaterfallSpec.__init__")]
    #[new]
    #[pyo3(
        signature = (
            priority_of_payments=None,
            available_cash_node=None,
            ecf_sweep=None,
            pik_toggle=None,
            payment_classes=None,
            mandatory_prepayment=None,
            voluntary_prepayment=None,
        ),
        text_signature = "(priority_of_payments=None, available_cash_node=None, ecf_sweep=None, pik_toggle=None, payment_classes=None, mandatory_prepayment=None, voluntary_prepayment=None)"
    )]
    fn new(
        priority_of_payments: Option<Vec<String>>,
        available_cash_node: Option<String>,
        ecf_sweep: Option<&PyEcfSweepSpec>,
        pik_toggle: Option<&PyPikToggleSpec>,
        payment_classes: Option<Vec<Bound<'_, PyPaymentClassSpec>>>,
        mandatory_prepayment: Option<&Bound<'_, PyAny>>,
        voluntary_prepayment: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Self> {
        let mut inner = WaterfallSpec::default();
        if let Some(priority) = priority_of_payments {
            inner.priority_of_payments = priority
                .into_iter()
                .map(|s| parse_label::<PaymentPriority>(&s, "priority"))
                .collect::<PyResult<Vec<_>>>()?;
        }
        if let Some(node) = available_cash_node {
            inner.available_cash_node = node;
        }
        inner.ecf_sweep = ecf_sweep.map(|p| p.inner.clone());
        inner.pik_toggle = pik_toggle.map(|p| p.inner.clone());
        if let Some(classes) = payment_classes {
            inner.payment_classes = classes.iter().map(|c| c.borrow().inner.clone()).collect();
        }
        let prepayment = |spec: Option<&Bound<'_, PyAny>>, label: &str| {
            spec.map(|spec| crate::bindings::module_utils::py_to_serde(spec.py(), spec, label))
                .transpose()
        };
        inner.mandatory_prepayment = prepayment(mandatory_prepayment, "mandatory prepayment spec")?;
        inner.voluntary_prepayment = prepayment(voluntary_prepayment, "voluntary prepayment spec")?;
        Ok(Self { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._capital_structure", "WaterfallSpec.validate")]
    #[pyo3(text_signature = "($self)")]
    fn validate(&self) -> PyResult<()> {
        self.inner.validate().map_err(statements_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._capital_structure", "WaterfallSpec.priority_of_payments")]
    #[getter]
    fn priority_of_payments(&self) -> PyResult<Vec<String>> {
        self.inner
            .priority_of_payments
            .iter()
            .copied()
            .map(|priority| label(&priority))
            .collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._capital_structure", "WaterfallSpec.available_cash_node")]
    #[getter]
    fn available_cash_node(&self) -> &str {
        self.inner.available_cash_node.as_str()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._capital_structure", "WaterfallSpec.ecf_sweep")]
    #[getter]
    fn ecf_sweep(&self) -> Option<PyEcfSweepSpec> {
        self.inner
            .ecf_sweep
            .clone()
            .map(|inner| PyEcfSweepSpec { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._capital_structure", "WaterfallSpec.pik_toggle")]
    #[getter]
    fn pik_toggle(&self) -> Option<PyPikToggleSpec> {
        self.inner
            .pik_toggle
            .clone()
            .map(|inner| PyPikToggleSpec { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._capital_structure", "WaterfallSpec.payment_classes")]
    #[getter]
    fn payment_classes(&self) -> Vec<PyPaymentClassSpec> {
        self.inner
            .payment_classes
            .iter()
            .cloned()
            .map(|inner| PyPaymentClassSpec { inner })
            .collect()
    }

    #[doc = pydoc!("finstack_quant.statements._capital_structure", "WaterfallSpec.mandatory_prepayment")]
    #[getter]
    fn mandatory_prepayment<'py>(&self, py: Python<'py>) -> PyResult<Option<Bound<'py, PyAny>>> {
        self.inner
            .mandatory_prepayment
            .as_ref()
            .map(|spec| crate::bindings::json_bridge::serde_to_py(py, spec))
            .transpose()
    }

    #[doc = pydoc!("finstack_quant.statements._capital_structure", "WaterfallSpec.voluntary_prepayment")]
    #[getter]
    fn voluntary_prepayment<'py>(&self, py: Python<'py>) -> PyResult<Option<Bound<'py, PyAny>>> {
        self.inner
            .voluntary_prepayment
            .as_ref()
            .map(|spec| crate::bindings::json_bridge::serde_to_py(py, spec))
            .transpose()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._capital_structure", "WaterfallSpec.has_ecf_sweep")]
    #[getter]
    fn has_ecf_sweep(&self) -> bool {
        self.inner.has_ecf_sweep()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._capital_structure", "WaterfallSpec.has_pik_toggle")]
    #[getter]
    fn has_pik_toggle(&self) -> bool {
        self.inner.has_pik_toggle()
    }

    fn __repr__(&self) -> String {
        format!(
            "WaterfallSpec(priority={:?}, ecf_sweep={}, pik_toggle={})",
            self.priority_of_payments().unwrap_or_default(),
            if self.inner.ecf_sweep.is_some() {
                "True"
            } else {
                "False"
            },
            if self.inner.pik_toggle.is_some() {
                "True"
            } else {
                "False"
            },
        )
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._capital_structure", "CapitalStructureCashflows")]
#[pyclass(
    name = "CapitalStructureCashflows",
    module = "finstack_quant.statements",
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyCapitalStructureCashflows {
    pub(crate) inner: CapitalStructureCashflows,
}

wire_methods!(
    PyCapitalStructureCashflows,
    CapitalStructureCashflows,
    "CapitalStructureCashflows",
    module = "finstack_quant.statements._capital_structure"
);

#[pymethods]
impl PyCapitalStructureCashflows {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._capital_structure", "CapitalStructureCashflows.instrument_ids")]
    #[getter]
    fn instrument_ids(&self) -> Vec<String> {
        self.inner.instrument_ids().map(str::to_owned).collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._capital_structure", "CapitalStructureCashflows.periods")]
    #[getter]
    fn periods(&self) -> Vec<String> {
        self.inner
            .periods()
            .iter()
            .map(ToString::to_string)
            .collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._capital_structure", "CapitalStructureCashflows.reporting_currency")]
    #[getter]
    fn reporting_currency(&self) -> Option<String> {
        self.inner.reporting_currency.map(|c| c.to_string())
    }

    #[doc = pydoc!("finstack_quant.statements._capital_structure", "CapitalStructureCashflows.get_component")]
    #[pyo3(text_signature = "($self, component, instrument_or_total, period_id)")]
    fn get_component(
        &self,
        component: &str,
        instrument_or_total: &str,
        period_id: &str,
    ) -> PyResult<f64> {
        let pid = super::parse_period_id(period_id)?;
        self.inner
            .get_component(component, instrument_or_total, &pid)
            .map_err(statements_to_py)
    }

    #[doc = pydoc!("finstack_quant.statements._capital_structure", "CapitalStructureCashflows.get_money")]
    #[pyo3(text_signature = "($self, component, scope, period_id)")]
    fn get_money(&self, component: &str, scope: &str, period_id: &str) -> PyResult<PyMoney> {
        let pid = super::parse_period_id(period_id)?;
        let component = component.parse().map_err(statements_to_py)?;
        let scope = scope.parse().map_err(statements_to_py)?;
        self.inner
            .get_money(component, &scope, &pid)
            .map(|inner| PyMoney { inner })
            .map_err(statements_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._capital_structure", "CapitalStructureCashflows.totals_by_currency")]
    #[getter]
    fn totals_by_currency<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let out = PyDict::new(py);
        for (currency, by_period) in &self.inner.totals_by_currency {
            let periods = PyDict::new(py);
            for (period, breakdown) in by_period {
                let flows = PyDict::new(py);
                for (flow_type, money) in breakdown.flows() {
                    flows.set_item(flow_type, PyMoney { inner: money })?;
                }
                periods.set_item(period.to_string(), flows)?;
            }
            out.set_item(currency.to_string(), periods)?;
        }
        Ok(out)
    }

    #[doc = pydoc!("finstack_quant.statements._capital_structure", "CapitalStructureCashflows.equity_distribution")]
    #[getter]
    fn equity_distribution<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let dict = PyDict::new(py);
        for (period, money) in &self.inner.equity_distribution {
            dict.set_item(period.to_string(), PyMoney { inner: *money })?;
        }
        Ok(dict)
    }

    #[doc = pydoc!("finstack_quant.statements._capital_structure", "CapitalStructureCashflows.prepayments")]
    #[getter]
    fn prepayments<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        crate::bindings::json_bridge::serde_to_py(py, &self.inner.prepayments)
    }

    #[doc = pydoc!("finstack_quant.statements._capital_structure", "CapitalStructureCashflows.fx_conversions")]
    #[getter]
    fn fx_conversions<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        crate::bindings::json_bridge::serde_to_py(py, &self.inner.fx_conversions)
    }

    #[doc = pydoc!("finstack_quant.statements._capital_structure", "CapitalStructureCashflows.consolidation_unavailable")]
    #[getter]
    fn consolidation_unavailable<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        crate::bindings::json_bridge::serde_to_py(py, &self.inner.consolidation_unavailable)
    }

    #[doc = pydoc!("finstack_quant.statements._capital_structure", "CapitalStructureCashflows.retained_cash")]
    #[getter]
    fn retained_cash<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let dict = PyDict::new(py);
        for (period, money) in &self.inner.retained_cash {
            dict.set_item(period.to_string(), PyMoney { inner: *money })?;
        }
        Ok(dict)
    }

    #[doc = pydoc!("finstack_quant.statements._capital_structure", "CapitalStructureCashflows.available_cash")]
    #[getter]
    fn available_cash<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let dict = PyDict::new(py);
        for (period, money) in &self.inner.available_cash {
            dict.set_item(period.to_string(), PyMoney { inner: *money })?;
        }
        Ok(dict)
    }

    #[doc = pydoc!("finstack_quant.statements._capital_structure", "CapitalStructureCashflows.distress_cash")]
    #[getter]
    fn distress_cash<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        crate::bindings::json_bridge::serde_to_py(py, &self.inner.distress_cash)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._capital_structure", "CapitalStructureCashflows.to_totals_table")]
    #[pyo3(text_signature = "($self)")]
    fn to_totals_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_totals_table().map_err(statements_to_py)?;
        PyArrowTable::from_envelope(&table)
    }

    fn __repr__(&self) -> String {
        format!(
            "CapitalStructureCashflows(instruments={}, periods={}, reporting_currency={})",
            self.inner.by_instrument.len(),
            self.periods().len(),
            self.inner
                .reporting_currency
                .map_or_else(|| "None".to_string(), |c| format!("{:?}", c.to_string()))
        )
    }
}

impl PyCapitalStructureCashflows {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(statements_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyCapitalStructureCashflows,
    "CapitalStructureCashflows",
    module = "finstack_quant.statements._capital_structure"
);

/// Register capital-structure classes.
pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyEcfSweepSpec>()?;
    m.add_class::<PyPaymentClassSpec>()?;
    m.add_class::<PyPikToggleSpec>()?;
    m.add_class::<PyWaterfallSpec>()?;
    m.add_class::<PyCapitalStructureCashflows>()?;
    Ok(())
}
