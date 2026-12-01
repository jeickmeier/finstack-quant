//! Python bindings for the real-estate operating-statement templates.
//!
//! Wraps [`finstack_quant_statements_analytics::templates::real_estate`] — property-level
//! rent rolls, NOI / NCF buildups, and the full operating-statement template.
//!
//! Period-id arguments on lease specs are accepted as strings (e.g.
//! ``"2025Q1"``) and parsed via `PeriodId::FromStr`. Each template function
//! mutates a `ModelBuilder` in place via the canonical Rust helper.

use crate::bindings::core::table::PyArrowTable;
use crate::bindings::extract::{label, parse_label};
use crate::bindings::macros::{label_enum, py_getters, serde_repr, tabular_methods, wire_methods};
use crate::bindings::pydoc::pydoc;
use crate::bindings::statements::parse_period_id;
use crate::errors::core_to_py;
use finstack_quant_statements_analytics::templates::real_estate as rust_re;
use pyo3::prelude::*;

use crate::bindings::statements::builder::PyModelBuilder;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._templates_real_estate", "RentStepSpec")]
#[pyclass(
    name = "RentStepSpec",
    module = "finstack_quant.statements_analytics",
    from_py_object
)]
#[derive(Clone)]
pub struct PyRentStepSpec {
    pub(crate) inner: rust_re::RentStepSpec,
}

serde_repr!(PyRentStepSpec, "RentStepSpec", field_order);

#[pymethods]
impl PyRentStepSpec {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._templates_real_estate", "RentStepSpec.__init__")]
    #[new]
    fn new(start: &str, rent: f64) -> PyResult<Self> {
        Ok(Self {
            inner: rust_re::RentStepSpec {
                start: parse_period_id(start)?,
                rent,
            },
        })
    }
}

py_getters!(PyRentStepSpec("RentStepSpec", module = "finstack_quant.statements_analytics._templates_real_estate") |s| {
    start -> String = s.inner.start.to_string();
    rent -> f64 = s.inner.rent;
});

wire_methods!(
    PyRentStepSpec,
    rust_re::RentStepSpec,
    "RentStepSpec",
    module = "finstack_quant.statements_analytics._templates_real_estate"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._templates_real_estate", "FreeRentWindowSpec")]
#[pyclass(
    name = "FreeRentWindowSpec",
    module = "finstack_quant.statements_analytics",
    from_py_object
)]
#[derive(Clone)]
pub struct PyFreeRentWindowSpec {
    pub(crate) inner: rust_re::FreeRentWindowSpec,
}

serde_repr!(PyFreeRentWindowSpec, "FreeRentWindowSpec", field_order);

#[pymethods]
impl PyFreeRentWindowSpec {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._templates_real_estate", "FreeRentWindowSpec.__init__")]
    #[new]
    fn new(start: &str, periods: u32) -> PyResult<Self> {
        Ok(Self {
            inner: rust_re::FreeRentWindowSpec {
                start: parse_period_id(start)?,
                periods,
            },
        })
    }
}

py_getters!(PyFreeRentWindowSpec("FreeRentWindowSpec", module = "finstack_quant.statements_analytics._templates_real_estate") |s| {
    start -> String = s.inner.start.to_string();
    periods -> u32 = s.inner.periods;
});

wire_methods!(
    PyFreeRentWindowSpec,
    rust_re::FreeRentWindowSpec,
    "FreeRentWindowSpec",
    module = "finstack_quant.statements_analytics._templates_real_estate"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._templates_real_estate", "RenewalSpec")]
#[pyclass(
    name = "RenewalSpec",
    module = "finstack_quant.statements_analytics",
    from_py_object
)]
#[derive(Clone)]
pub struct PyRenewalSpec {
    pub(crate) inner: rust_re::RenewalSpec,
}

serde_repr!(PyRenewalSpec, "RenewalSpec", field_order);

#[pymethods]
impl PyRenewalSpec {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._templates_real_estate", "RenewalSpec.__init__")]
    #[new]
    #[pyo3(signature = (term_periods, probability, downtime_periods=None, rent_factor=None, free_rent_periods=None))]
    fn new(
        term_periods: u32,
        probability: f64,
        downtime_periods: Option<u32>,
        rent_factor: Option<f64>,
        free_rent_periods: Option<u32>,
    ) -> Self {
        let mut inner = rust_re::RenewalSpec::new(term_periods, probability);
        if let Some(downtime_periods) = downtime_periods {
            inner.downtime_periods = downtime_periods;
        }
        if let Some(rent_factor) = rent_factor {
            inner.rent_factor = rent_factor;
        }
        if let Some(free_rent_periods) = free_rent_periods {
            inner.free_rent_periods = free_rent_periods;
        }
        Self { inner }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._templates_real_estate", "RenewalSpec.validate")]
    fn validate(&self) -> PyResult<()> {
        self.inner
            .validate()
            .map_err(crate::errors::statements_to_py)
    }
}

py_getters!(PyRenewalSpec("RenewalSpec", module = "finstack_quant.statements_analytics._templates_real_estate") |s| {
    term_periods -> u32 = s.inner.term_periods;
    probability -> f64 = s.inner.probability;
    downtime_periods -> u32 = s.inner.downtime_periods;
    rent_factor -> f64 = s.inner.rent_factor;
    free_rent_periods -> u32 = s.inner.free_rent_periods;
});

wire_methods!(
    PyRenewalSpec,
    rust_re::RenewalSpec,
    "RenewalSpec",
    module = "finstack_quant.statements_analytics._templates_real_estate"
);

impl PyRenewalSpec {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyRenewalSpec,
    "RenewalSpec",
    module = "finstack_quant.statements_analytics._templates_real_estate"
);

#[doc = pydoc!("finstack_quant.statements_analytics._templates_real_estate", "LeaseGrowthConvention")]
#[pyclass(
    name = "LeaseGrowthConvention",
    module = "finstack_quant.statements_analytics",
    eq,
    hash,
    frozen,
    from_py_object
)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct PyLeaseGrowthConvention {
    pub(crate) inner: rust_re::LeaseGrowthConvention,
}

label_enum!(
    PyLeaseGrowthConvention,
    rust_re::LeaseGrowthConvention,
    "LeaseGrowthConvention",
    module = "finstack_quant.statements_analytics._templates_real_estate",
    variants = constants,
    repr = |_inner, name| Ok(format!("LeaseGrowthConvention.{name}")),
    from_str(value) => parse_label(value, "lease growth convention"),
    {
        PER_PERIOD as "PerPeriod" => PerPeriod,
        ANNUAL_ESCALATOR as "AnnualEscalator" => AnnualEscalator,
    }
);

py_getters!(PyLeaseGrowthConvention("LeaseGrowthConvention", module = "finstack_quant.statements_analytics._templates_real_estate") |s| {
    value -> PyResult<String> = label(&s.inner);
});

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._templates_real_estate", "LeaseSpec")]
#[pyclass(
    name = "LeaseSpec",
    module = "finstack_quant.statements_analytics",
    from_py_object
)]
#[derive(Clone)]
pub struct PyLeaseSpec {
    pub(crate) inner: rust_re::LeaseSpec,
}

serde_repr!(PyLeaseSpec, "LeaseSpec", field_order);

#[pymethods]
impl PyLeaseSpec {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._templates_real_estate", "LeaseSpec.__init__")]
    #[new]
    #[pyo3(
        signature = (**fields),
        text_signature = "(*, node_id, start, base_rent, end=None, growth_rate=0.0, growth_convention='annual_escalator', rent_steps=[], free_rent_periods=0, free_rent_windows=[], occupancy=1.0, renewal=None)"
    )]
    fn new(py: Python<'_>, fields: Option<&Bound<'_, pyo3::types::PyDict>>) -> PyResult<Self> {
        let inner: rust_re::LeaseSpec =
            crate::bindings::json_bridge::fields_from_py(py, fields, "LeaseSpec")?;
        Ok(Self { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._templates_real_estate", "LeaseSpec.validate")]
    fn validate(&self) -> PyResult<()> {
        self.inner
            .validate()
            .map_err(crate::errors::statements_to_py)
    }
}

py_getters!(PyLeaseSpec("LeaseSpec", module = "finstack_quant.statements_analytics._templates_real_estate") |s| {
    node_id -> &str = &s.inner.node_id;
    start -> String = s.inner.start.to_string();
    end -> Option<String> = s.inner.end.map(|p| p.to_string());
    base_rent -> f64 = s.inner.base_rent;
    growth_rate -> f64 = s.inner.growth_rate;
    growth_convention -> PyLeaseGrowthConvention = PyLeaseGrowthConvention {
        inner: s.inner.growth_convention,
    };
    rent_steps -> Vec<PyRentStepSpec> = s
        .inner
        .rent_steps
        .iter()
        .cloned()
        .map(|inner| PyRentStepSpec { inner })
        .collect();
    free_rent_periods -> u32 = s.inner.free_rent_periods;
    free_rent_windows -> Vec<PyFreeRentWindowSpec> = s
        .inner
        .free_rent_windows
        .iter()
        .cloned()
        .map(|inner| PyFreeRentWindowSpec { inner })
        .collect();
    occupancy -> f64 = s.inner.occupancy;
    renewal -> Option<PyRenewalSpec> = s
        .inner
        .renewal
        .clone()
        .map(|inner| PyRenewalSpec { inner });
});

wire_methods!(
    PyLeaseSpec,
    rust_re::LeaseSpec,
    "LeaseSpec",
    module = "finstack_quant.statements_analytics._templates_real_estate"
);

impl PyLeaseSpec {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyLeaseSpec,
    "LeaseSpec",
    module = "finstack_quant.statements_analytics._templates_real_estate"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._templates_real_estate", "RentRollOutputNodes")]
#[pyclass(
    name = "RentRollOutputNodes",
    module = "finstack_quant.statements_analytics",
    from_py_object
)]
#[derive(Clone)]
pub struct PyRentRollOutputNodes {
    pub(crate) inner: rust_re::RentRollOutputNodes,
}

serde_repr!(PyRentRollOutputNodes, "RentRollOutputNodes", field_order);

#[pymethods]
impl PyRentRollOutputNodes {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._templates_real_estate", "RentRollOutputNodes.__init__")]
    #[new]
    #[pyo3(signature = (
        rent_pgi_node=None,
        free_rent_node=None,
        vacancy_loss_node=None,
        rent_effective_node=None,
    ))]
    fn new(
        rent_pgi_node: Option<String>,
        free_rent_node: Option<String>,
        vacancy_loss_node: Option<String>,
        rent_effective_node: Option<String>,
    ) -> Self {
        let mut inner = rust_re::RentRollOutputNodes::default();
        if let Some(rent_pgi_node) = rent_pgi_node {
            inner.rent_pgi_node = rent_pgi_node;
        }
        if let Some(free_rent_node) = free_rent_node {
            inner.free_rent_node = free_rent_node;
        }
        if let Some(vacancy_loss_node) = vacancy_loss_node {
            inner.vacancy_loss_node = vacancy_loss_node;
        }
        if let Some(rent_effective_node) = rent_effective_node {
            inner.rent_effective_node = rent_effective_node;
        }
        Self { inner }
    }
}

py_getters!(PyRentRollOutputNodes("RentRollOutputNodes", module = "finstack_quant.statements_analytics._templates_real_estate") |s| {
    rent_pgi_node -> &str = &s.inner.rent_pgi_node;
    free_rent_node -> &str = &s.inner.free_rent_node;
    vacancy_loss_node -> &str = &s.inner.vacancy_loss_node;
    rent_effective_node -> &str = &s.inner.rent_effective_node;
});

wire_methods!(
    PyRentRollOutputNodes,
    rust_re::RentRollOutputNodes,
    "RentRollOutputNodes",
    module = "finstack_quant.statements_analytics._templates_real_estate"
);

impl PyRentRollOutputNodes {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyRentRollOutputNodes,
    "RentRollOutputNodes",
    module = "finstack_quant.statements_analytics._templates_real_estate"
);

#[doc = pydoc!("finstack_quant.statements_analytics._templates_real_estate", "ManagementFeeBase")]
#[pyclass(
    name = "ManagementFeeBase",
    module = "finstack_quant.statements_analytics",
    eq,
    hash,
    frozen,
    from_py_object
)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct PyManagementFeeBase {
    pub(crate) inner: rust_re::ManagementFeeBase,
}

label_enum!(
    PyManagementFeeBase,
    rust_re::ManagementFeeBase,
    "ManagementFeeBase",
    module = "finstack_quant.statements_analytics._templates_real_estate",
    variants = constants,
    repr = |_inner, name| Ok(format!("ManagementFeeBase.{name}")),
    from_str(value) => parse_label(value, "management fee base"),
    {
        EGI as "Egi" => Egi,
        EFFECTIVE_RENT as "EffectiveRent" => EffectiveRent,
    }
);

py_getters!(PyManagementFeeBase("ManagementFeeBase", module = "finstack_quant.statements_analytics._templates_real_estate") |s| {
    value -> PyResult<String> = label(&s.inner);
});

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._templates_real_estate", "ManagementFeeSpec")]
#[pyclass(
    name = "ManagementFeeSpec",
    module = "finstack_quant.statements_analytics",
    from_py_object
)]
#[derive(Clone)]
pub struct PyManagementFeeSpec {
    pub(crate) inner: rust_re::ManagementFeeSpec,
}

serde_repr!(PyManagementFeeSpec, "ManagementFeeSpec", field_order);

#[pymethods]
impl PyManagementFeeSpec {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._templates_real_estate", "ManagementFeeSpec.__init__")]
    #[new]
    #[pyo3(signature = (rate, base=None))]
    fn new(rate: f64, base: Option<PyManagementFeeBase>) -> Self {
        Self {
            inner: rust_re::ManagementFeeSpec {
                rate,
                base: base.map(|b| b.inner).unwrap_or_default(),
            },
        }
    }
}

py_getters!(PyManagementFeeSpec("ManagementFeeSpec", module = "finstack_quant.statements_analytics._templates_real_estate") |s| {
    rate -> f64 = s.inner.rate;
    base -> PyManagementFeeBase = PyManagementFeeBase {
        inner: s.inner.base,
    };
});

wire_methods!(
    PyManagementFeeSpec,
    rust_re::ManagementFeeSpec,
    "ManagementFeeSpec",
    module = "finstack_quant.statements_analytics._templates_real_estate"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._templates_real_estate", "PropertyTemplateNodes")]
#[pyclass(
    name = "PropertyTemplateNodes",
    module = "finstack_quant.statements_analytics",
    from_py_object
)]
#[derive(Clone)]
pub struct PyPropertyTemplateNodes {
    pub(crate) inner: rust_re::PropertyTemplateNodes,
}

serde_repr!(
    PyPropertyTemplateNodes,
    "PropertyTemplateNodes",
    field_order
);

#[pymethods]
impl PyPropertyTemplateNodes {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._templates_real_estate", "PropertyTemplateNodes.__init__")]
    #[new]
    #[pyo3(
        signature = (**fields),
        text_signature = "(*, rent_roll=..., other_income_total_node='other_income_total', egi_node='egi', management_fee_node='management_fee', opex_total_node='opex_total', noi_node='noi', capex_total_node='capex_total', ncf_node='ncf')"
    )]
    fn new(py: Python<'_>, fields: Option<&Bound<'_, pyo3::types::PyDict>>) -> PyResult<Self> {
        let inner: rust_re::PropertyTemplateNodes =
            crate::bindings::json_bridge::fields_from_py(py, fields, "PropertyTemplateNodes")?;
        Ok(Self { inner })
    }
}

py_getters!(PyPropertyTemplateNodes("PropertyTemplateNodes", module = "finstack_quant.statements_analytics._templates_real_estate") |s| {
    rent_roll -> PyRentRollOutputNodes = PyRentRollOutputNodes {
        inner: s.inner.rent_roll.clone(),
    };
    other_income_total_node -> &str = &s.inner.other_income_total_node;
    egi_node -> &str = &s.inner.egi_node;
    management_fee_node -> &str = &s.inner.management_fee_node;
    opex_total_node -> &str = &s.inner.opex_total_node;
    noi_node -> &str = &s.inner.noi_node;
    capex_total_node -> &str = &s.inner.capex_total_node;
    ncf_node -> &str = &s.inner.ncf_node;
});

wire_methods!(
    PyPropertyTemplateNodes,
    rust_re::PropertyTemplateNodes,
    "PropertyTemplateNodes",
    module = "finstack_quant.statements_analytics._templates_real_estate"
);

impl PyPropertyTemplateNodes {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyPropertyTemplateNodes,
    "PropertyTemplateNodes",
    module = "finstack_quant.statements_analytics._templates_real_estate"
);

// add_noi_buildup

#[doc = pydoc!("finstack_quant.statements_analytics._templates_real_estate", "add_noi_buildup")]
#[pyfunction]
fn add_noi_buildup(
    mut builder: PyRefMut<'_, PyModelBuilder>,
    total_revenue_node: &str,
    revenue_nodes: Vec<String>,
    total_expenses_node: &str,
    expense_nodes: Vec<String>,
    noi_node: &str,
) -> PyResult<()> {
    let revenue_refs: Vec<&str> = revenue_nodes.iter().map(String::as_str).collect();
    let expense_refs: Vec<&str> = expense_nodes.iter().map(String::as_str).collect();
    rust_re::add_noi_buildup(
        builder.builder_mut()?,
        total_revenue_node,
        &revenue_refs,
        total_expenses_node,
        &expense_refs,
        noi_node,
    )
    .map_err(crate::errors::statements_to_py)
}

// add_ncf_buildup

#[doc = pydoc!("finstack_quant.statements_analytics._templates_real_estate", "add_ncf_buildup")]
#[pyfunction]
fn add_ncf_buildup(
    mut builder: PyRefMut<'_, PyModelBuilder>,
    noi_node: &str,
    capex_nodes: Vec<String>,
    ncf_node: &str,
) -> PyResult<()> {
    let capex_refs: Vec<&str> = capex_nodes.iter().map(String::as_str).collect();
    rust_re::add_ncf_buildup(builder.builder_mut()?, noi_node, &capex_refs, ncf_node)
        .map_err(crate::errors::statements_to_py)
}

// add_rent_roll

#[doc = pydoc!("finstack_quant.statements_analytics._templates_real_estate", "add_rent_roll")]
#[pyfunction]
#[pyo3(signature = (builder, leases, nodes=None))]
fn add_rent_roll(
    mut builder: PyRefMut<'_, PyModelBuilder>,
    leases: Vec<PyLeaseSpec>,
    nodes: Option<PyRentRollOutputNodes>,
) -> PyResult<()> {
    let lease_specs: Vec<rust_re::LeaseSpec> = leases.into_iter().map(|l| l.inner).collect();
    let nodes_inner = nodes.map(|n| n.inner).unwrap_or_default();
    rust_re::add_rent_roll(builder.builder_mut()?, &lease_specs, &nodes_inner)
        .map_err(crate::errors::statements_to_py)
}

// add_property_operating_statement

#[doc = pydoc!("finstack_quant.statements_analytics._templates_real_estate", "add_property_operating_statement")]
#[pyfunction]
#[pyo3(signature = (
    builder,
    leases,
    other_income_nodes,
    opex_nodes,
    capex_nodes,
    management_fee=None,
    nodes=None,
))]
fn add_property_operating_statement(
    mut builder: PyRefMut<'_, PyModelBuilder>,
    leases: Vec<PyLeaseSpec>,
    other_income_nodes: Vec<String>,
    opex_nodes: Vec<String>,
    capex_nodes: Vec<String>,
    management_fee: Option<PyManagementFeeSpec>,
    nodes: Option<PyPropertyTemplateNodes>,
) -> PyResult<()> {
    let lease_specs: Vec<rust_re::LeaseSpec> = leases.into_iter().map(|l| l.inner).collect();
    let other_refs: Vec<&str> = other_income_nodes.iter().map(String::as_str).collect();
    let opex_refs: Vec<&str> = opex_nodes.iter().map(String::as_str).collect();
    let capex_refs: Vec<&str> = capex_nodes.iter().map(String::as_str).collect();
    let nodes_inner = nodes.map(|n| n.inner).unwrap_or_default();
    let fee = management_fee.map(|f| f.inner);
    rust_re::add_property_operating_statement(
        builder.builder_mut()?,
        &lease_specs,
        &other_refs,
        &opex_refs,
        &capex_refs,
        fee,
        &nodes_inner,
    )
    .map_err(crate::errors::statements_to_py)
}

/// Register real-estate template types and functions on the parent module.
pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyRentStepSpec>()?;
    m.add_class::<PyFreeRentWindowSpec>()?;
    m.add_class::<PyRenewalSpec>()?;
    m.add_class::<PyLeaseGrowthConvention>()?;
    m.add_class::<PyLeaseSpec>()?;
    m.add_class::<PyRentRollOutputNodes>()?;
    m.add_class::<PyManagementFeeBase>()?;
    m.add_class::<PyManagementFeeSpec>()?;
    m.add_class::<PyPropertyTemplateNodes>()?;
    m.add_function(pyo3::wrap_pyfunction!(add_noi_buildup, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(add_ncf_buildup, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(add_rent_roll, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(add_property_operating_statement, m)?)?;
    Ok(())
}
