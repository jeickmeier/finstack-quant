//! Python bindings for the real-estate operating-statement templates.
//!
//! Wraps [`finstack_quant_statements_analytics::templates::real_estate`] — property-level
//! rent rolls, NOI / NCF buildups, and the full operating-statement template.
//!
//! Period-id arguments on lease specs are accepted as strings (e.g.
//! ``"2025Q1"``) and parsed via `PeriodId::FromStr`. Each binding reconstructs
//! the canonical Rust builder, applies the template, and returns a typed model
//! while preserving metadata and capital structure.

use crate::bindings::core::table::PyArrowTable;
use crate::bindings::extract::{label, parse_label};
use crate::bindings::macros::{label_enum, tabular_methods, wire_methods};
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

crate::bindings::macros::serde_repr!(PyRentStepSpec, "RentStepSpec", field_order);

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

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._templates_real_estate", "RentStepSpec.start")]
    #[getter]
    fn start(&self) -> String {
        self.inner.start.to_string()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._templates_real_estate", "RentStepSpec.rent")]
    #[getter]
    fn rent(&self) -> f64 {
        self.inner.rent
    }
}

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

crate::bindings::macros::serde_repr!(PyFreeRentWindowSpec, "FreeRentWindowSpec", field_order);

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

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._templates_real_estate", "FreeRentWindowSpec.start")]
    #[getter]
    fn start(&self) -> String {
        self.inner.start.to_string()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._templates_real_estate", "FreeRentWindowSpec.periods")]
    #[getter]
    fn periods(&self) -> u32 {
        self.inner.periods
    }
}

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

crate::bindings::macros::serde_repr!(PyRenewalSpec, "RenewalSpec", field_order);

#[pymethods]
impl PyRenewalSpec {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._templates_real_estate", "RenewalSpec.__init__")]
    #[new]
    #[pyo3(signature = (term_periods, probability, downtime_periods=0, rent_factor=1.0, free_rent_periods=0))]
    fn new(
        term_periods: u32,
        probability: f64,
        downtime_periods: u32,
        rent_factor: f64,
        free_rent_periods: u32,
    ) -> Self {
        Self {
            inner: rust_re::RenewalSpec {
                downtime_periods,
                term_periods,
                probability,
                rent_factor,
                free_rent_periods,
            },
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._templates_real_estate", "RenewalSpec.term_periods")]
    #[getter]
    fn term_periods(&self) -> u32 {
        self.inner.term_periods
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._templates_real_estate", "RenewalSpec.probability")]
    #[getter]
    fn probability(&self) -> f64 {
        self.inner.probability
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._templates_real_estate", "RenewalSpec.downtime_periods")]
    #[getter]
    fn downtime_periods(&self) -> u32 {
        self.inner.downtime_periods
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._templates_real_estate", "RenewalSpec.rent_factor")]
    #[getter]
    fn rent_factor(&self) -> f64 {
        self.inner.rent_factor
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._templates_real_estate", "RenewalSpec.free_rent_periods")]
    #[getter]
    fn free_rent_periods(&self) -> u32 {
        self.inner.free_rent_periods
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._templates_real_estate", "RenewalSpec.validate")]
    fn validate(&self) -> PyResult<()> {
        self.inner
            .validate()
            .map_err(crate::errors::statements_to_py)
    }
}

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
    repr = |inner, _name| Ok(format!("LeaseGrowthConvention.{}", label(inner)?)),
    from_str(value) => parse_label(value, "lease growth convention"),
    {
        PER_PERIOD as "PerPeriod" => PerPeriod,
        ANNUAL_ESCALATOR as "AnnualEscalator" => AnnualEscalator,
    }
);

#[pymethods]
impl PyLeaseGrowthConvention {
    #[doc = pydoc!("finstack_quant.statements_analytics._templates_real_estate", "LeaseGrowthConvention.value")]
    #[getter]
    fn value(&self) -> PyResult<String> {
        label(&self.inner)
    }
}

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

crate::bindings::macros::serde_repr!(PyLeaseSpec, "LeaseSpec", field_order);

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
            crate::bindings::module_utils::fields_from_py(py, fields, "LeaseSpec")?;
        Ok(Self { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._templates_real_estate", "LeaseSpec.node_id")]
    #[getter]
    fn node_id(&self) -> &str {
        &self.inner.node_id
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._templates_real_estate", "LeaseSpec.start")]
    #[getter]
    fn start(&self) -> String {
        self.inner.start.to_string()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._templates_real_estate", "LeaseSpec.end")]
    #[getter]
    fn end(&self) -> Option<String> {
        self.inner.end.map(|p| p.to_string())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._templates_real_estate", "LeaseSpec.base_rent")]
    #[getter]
    fn base_rent(&self) -> f64 {
        self.inner.base_rent
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._templates_real_estate", "LeaseSpec.growth_rate")]
    #[getter]
    fn growth_rate(&self) -> f64 {
        self.inner.growth_rate
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._templates_real_estate", "LeaseSpec.growth_convention")]
    #[getter]
    fn growth_convention(&self) -> PyLeaseGrowthConvention {
        PyLeaseGrowthConvention {
            inner: self.inner.growth_convention,
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._templates_real_estate", "LeaseSpec.free_rent_periods")]
    #[getter]
    fn free_rent_periods(&self) -> u32 {
        self.inner.free_rent_periods
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._templates_real_estate", "LeaseSpec.occupancy")]
    #[getter]
    fn occupancy(&self) -> f64 {
        self.inner.occupancy
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._templates_real_estate", "LeaseSpec.renewal")]
    #[getter]
    fn renewal(&self) -> Option<PyRenewalSpec> {
        self.inner
            .renewal
            .clone()
            .map(|inner| PyRenewalSpec { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._templates_real_estate", "LeaseSpec.validate")]
    fn validate(&self) -> PyResult<()> {
        self.inner
            .validate()
            .map_err(crate::errors::statements_to_py)
    }
}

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

crate::bindings::macros::serde_repr!(PyRentRollOutputNodes, "RentRollOutputNodes", field_order);

#[pymethods]
impl PyRentRollOutputNodes {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._templates_real_estate", "RentRollOutputNodes.__init__")]
    #[new]
    #[pyo3(signature = (
        rent_pgi_node="rent_pgi",
        free_rent_node="free_rent",
        vacancy_loss_node="vacancy_loss",
        rent_effective_node="rent_effective",
    ))]
    fn new(
        rent_pgi_node: &str,
        free_rent_node: &str,
        vacancy_loss_node: &str,
        rent_effective_node: &str,
    ) -> Self {
        Self {
            inner: rust_re::RentRollOutputNodes {
                rent_pgi_node: rent_pgi_node.to_string(),
                free_rent_node: free_rent_node.to_string(),
                vacancy_loss_node: vacancy_loss_node.to_string(),
                rent_effective_node: rent_effective_node.to_string(),
            },
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._templates_real_estate", "RentRollOutputNodes.rent_pgi_node")]
    #[getter]
    fn rent_pgi_node(&self) -> &str {
        &self.inner.rent_pgi_node
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._templates_real_estate", "RentRollOutputNodes.free_rent_node")]
    #[getter]
    fn free_rent_node(&self) -> &str {
        &self.inner.free_rent_node
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._templates_real_estate", "RentRollOutputNodes.vacancy_loss_node")]
    #[getter]
    fn vacancy_loss_node(&self) -> &str {
        &self.inner.vacancy_loss_node
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._templates_real_estate", "RentRollOutputNodes.rent_effective_node")]
    #[getter]
    fn rent_effective_node(&self) -> &str {
        &self.inner.rent_effective_node
    }
}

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
    repr = |inner, _name| Ok(format!("ManagementFeeBase.{}", label(inner)?)),
    from_str(value) => parse_label(value, "management fee base"),
    {
        EGI as "Egi" => Egi,
        EFFECTIVE_RENT as "EffectiveRent" => EffectiveRent,
    }
);

#[pymethods]
impl PyManagementFeeBase {
    #[doc = pydoc!("finstack_quant.statements_analytics._templates_real_estate", "ManagementFeeBase.value")]
    #[getter]
    fn value(&self) -> PyResult<String> {
        label(&self.inner)
    }
}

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

crate::bindings::macros::serde_repr!(PyManagementFeeSpec, "ManagementFeeSpec", field_order);

#[pymethods]
impl PyManagementFeeSpec {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._templates_real_estate", "ManagementFeeSpec.__init__")]
    #[new]
    #[pyo3(signature = (rate, base=PyManagementFeeBase::EGI))]
    fn new(rate: f64, base: PyManagementFeeBase) -> Self {
        Self {
            inner: rust_re::ManagementFeeSpec {
                rate,
                base: base.inner,
            },
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._templates_real_estate", "ManagementFeeSpec.rate")]
    #[getter]
    fn rate(&self) -> f64 {
        self.inner.rate
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._templates_real_estate", "ManagementFeeSpec.base")]
    #[getter]
    fn base(&self) -> PyManagementFeeBase {
        PyManagementFeeBase {
            inner: self.inner.base,
        }
    }
}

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

crate::bindings::macros::serde_repr!(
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
            crate::bindings::module_utils::fields_from_py(py, fields, "PropertyTemplateNodes")?;
        Ok(Self { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._templates_real_estate", "PropertyTemplateNodes.rent_roll")]
    #[getter]
    fn rent_roll(&self) -> PyRentRollOutputNodes {
        PyRentRollOutputNodes {
            inner: self.inner.rent_roll.clone(),
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._templates_real_estate", "PropertyTemplateNodes.other_income_total_node")]
    #[getter]
    fn other_income_total_node(&self) -> &str {
        &self.inner.other_income_total_node
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._templates_real_estate", "PropertyTemplateNodes.egi_node")]
    #[getter]
    fn egi_node(&self) -> &str {
        &self.inner.egi_node
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._templates_real_estate", "PropertyTemplateNodes.management_fee_node")]
    #[getter]
    fn management_fee_node(&self) -> &str {
        &self.inner.management_fee_node
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._templates_real_estate", "PropertyTemplateNodes.opex_total_node")]
    #[getter]
    fn opex_total_node(&self) -> &str {
        &self.inner.opex_total_node
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._templates_real_estate", "PropertyTemplateNodes.noi_node")]
    #[getter]
    fn noi_node(&self) -> &str {
        &self.inner.noi_node
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._templates_real_estate", "PropertyTemplateNodes.capex_total_node")]
    #[getter]
    fn capex_total_node(&self) -> &str {
        &self.inner.capex_total_node
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._templates_real_estate", "PropertyTemplateNodes.ncf_node")]
    #[getter]
    fn ncf_node(&self) -> &str {
        &self.inner.ncf_node
    }
}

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
