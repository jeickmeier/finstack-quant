//! Python wrappers for capital-structure specs (waterfall + ECF sweep + PIK toggle)
//! and the evaluated capital-structure cashflows.
//!
//! Mirrors `finstack_quant_statements::capital_structure::{WaterfallSpec, EcfSweepSpec,
//! PikToggleSpec, PaymentClassSpec, PaymentPriority, CapitalStructureCashflows}`.
//! All classes support JSON round-trip via `from_json`/`to_json`.

use crate::bindings::core::money::PyMoney;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::extract::{label, parse_label};
use crate::bindings::macros::{
    py_getters, py_py_getters, serde_getters, serde_repr, tabular_methods, wire_methods,
};
use crate::bindings::module_utils::py_to_serde;
use crate::bindings::pydoc::pydoc;
use crate::errors::statements_to_py;
use finstack_quant_core::dates::PeriodId;
use finstack_quant_core::money::Money;
use finstack_quant_statements::capital_structure::{
    CapitalStructureCashflows, EcfSweepSpec, PaymentClassSpec, PaymentPriority, PikToggleSpec,
    WaterfallSpec,
};
use indexmap::IndexMap;
use pyo3::prelude::*;
use pyo3::types::PyDict;

fn period_money_map_to_py<'py>(
    py: Python<'py>,
    map: &IndexMap<PeriodId, Money>,
) -> PyResult<Bound<'py, PyDict>> {
    let dict = PyDict::new(py);
    for (period, money) in map {
        dict.set_item(period.to_string(), PyMoney { inner: *money })?;
    }
    Ok(dict)
}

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
}

py_getters!(PyEcfSweepSpec("EcfSweepSpec", module = "finstack_quant.statements._capital_structure") |s| {
    cash_measure -> &str = &s.inner.cash_measure;
    sweep_percentage -> f64 = s.inner.sweep_percentage;
    payment_lag_days -> Option<u32> = s.inner.payment_lag_days;
});

serde_getters!(
    PyEcfSweepSpec(
        "EcfSweepSpec",
        module = "finstack_quant.statements._capital_structure"
    ) | s
        | {
            deductions = &s.inner.deductions;
            credits = &s.inner.credits;
            facilities = &s.inner.facilities;
        }
);

serde_repr!(PyEcfSweepSpec, "EcfSweepSpec");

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
}

py_getters!(PyPikToggleSpec("PikToggleSpec", module = "finstack_quant.statements._capital_structure") |s| {
    liquidity_metric -> &str = &s.inner.liquidity_metric;
    threshold -> f64 = s.inner.threshold;
});

serde_getters!(
    PyPikToggleSpec(
        "PikToggleSpec",
        module = "finstack_quant.statements._capital_structure"
    ) | s
        | {
            elections = &s.inner.elections;
        }
);

serde_repr!(PyPikToggleSpec, "PikToggleSpec");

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
}

py_getters!(PyPaymentClassSpec("PaymentClassSpec", module = "finstack_quant.statements._capital_structure") |s| {
    id -> &str = &s.inner.id;
    rank -> u32 = s.inner.rank;
    instrument_ids -> Vec<String> = s.inner.instrument_ids.clone();
});

serde_repr!(PyPaymentClassSpec, "PaymentClassSpec");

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
        inner.mandatory_prepayment = mandatory_prepayment
            .filter(|v| !v.is_none())
            .map(|v| py_to_serde(v.py(), v, "mandatory prepayment spec"))
            .transpose()?;
        inner.voluntary_prepayment = voluntary_prepayment
            .filter(|v| !v.is_none())
            .map(|v| py_to_serde(v.py(), v, "voluntary prepayment spec"))
            .transpose()?;
        Ok(Self { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._capital_structure", "WaterfallSpec.validate")]
    #[pyo3(text_signature = "($self)")]
    fn validate(&self) -> PyResult<()> {
        self.inner.validate().map_err(statements_to_py)
    }
}

py_getters!(PyWaterfallSpec("WaterfallSpec", module = "finstack_quant.statements._capital_structure") |s| {
    priority_of_payments -> PyResult<Vec<String>> = s
        .inner
        .priority_of_payments
        .iter()
        .copied()
        .map(|priority| label(&priority))
        .collect();
    available_cash_node -> &str = s.inner.available_cash_node.as_str();
    ecf_sweep -> Option<PyEcfSweepSpec> = s
        .inner
        .ecf_sweep
        .clone()
        .map(|inner| PyEcfSweepSpec { inner });
    pik_toggle -> Option<PyPikToggleSpec> = s
        .inner
        .pik_toggle
        .clone()
        .map(|inner| PyPikToggleSpec { inner });
    payment_classes -> Vec<PyPaymentClassSpec> = s
        .inner
        .payment_classes
        .iter()
        .cloned()
        .map(|inner| PyPaymentClassSpec { inner })
        .collect();
    has_ecf_sweep -> bool = s.inner.has_ecf_sweep();
    has_pik_toggle -> bool = s.inner.has_pik_toggle();
});

py_py_getters!(PyWaterfallSpec("WaterfallSpec", module = "finstack_quant.statements._capital_structure") |s, py, 'py| {
    mandatory_prepayment -> PyResult<Option<Bound<'py, PyAny>>> = s
        .inner
        .mandatory_prepayment
        .as_ref()
        .map(|spec| crate::bindings::json_bridge::serde_to_py(py, spec))
        .transpose();
    voluntary_prepayment -> PyResult<Option<Bound<'py, PyAny>>> = s
        .inner
        .voluntary_prepayment
        .as_ref()
        .map(|spec| crate::bindings::json_bridge::serde_to_py(py, spec))
        .transpose();
});

serde_repr!(PyWaterfallSpec, "WaterfallSpec");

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

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._capital_structure", "CapitalStructureCashflows.to_totals_table")]
    #[pyo3(text_signature = "($self)")]
    fn to_totals_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_totals_table().map_err(statements_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

py_getters!(PyCapitalStructureCashflows("CapitalStructureCashflows", module = "finstack_quant.statements._capital_structure") |s| {
    instrument_ids -> Vec<String> = s.inner.instrument_ids().map(str::to_owned).collect();
    periods -> Vec<String> = s.inner.periods().iter().map(ToString::to_string).collect();
    reporting_currency -> Option<String> = s.inner.reporting_currency.map(|c| c.to_string());
});

py_py_getters!(PyCapitalStructureCashflows("CapitalStructureCashflows", module = "finstack_quant.statements._capital_structure") |s, py, 'py| {
    equity_distribution -> PyResult<Bound<'py, PyDict>> = period_money_map_to_py(py, &s.inner.equity_distribution);
    retained_cash -> PyResult<Bound<'py, PyDict>> = period_money_map_to_py(py, &s.inner.retained_cash);
    available_cash -> PyResult<Bound<'py, PyDict>> = period_money_map_to_py(py, &s.inner.available_cash);
});

serde_getters!(
    PyCapitalStructureCashflows(
        "CapitalStructureCashflows",
        module = "finstack_quant.statements._capital_structure"
    ) | s
        | {
            prepayments = &s.inner.prepayments;
            fx_conversions = &s.inner.fx_conversions;
            consolidation_unavailable = &s.inner.consolidation_unavailable;
            distress_cash = &s.inner.distress_cash;
        }
);

serde_repr!(PyCapitalStructureCashflows, "CapitalStructureCashflows");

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
