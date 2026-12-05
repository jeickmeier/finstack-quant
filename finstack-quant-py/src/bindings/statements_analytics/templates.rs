//! Typed roll-forward and vintage/cohort template composition.

use crate::bindings::macros::{py_getters, serde_repr, wire_methods};
use crate::bindings::pydoc::pydoc;
use crate::bindings::statements::builder::PyModelBuilder;
use crate::errors::statements_to_py;
use finstack_quant_statements_analytics::templates::{
    cash_tax::{self as rust_cash_tax, LeveragedTaxNodes, LeveragedTaxSpec},
    roll_forward as rust_roll_forward, vintage as rust_vintage,
    working_capital::{self as rust_working_capital, WorkingCapitalNodes, WorkingCapitalSpec},
};
use pyo3::prelude::*;

#[doc = pydoc!("finstack_quant.statements_analytics._templates", "add_roll_forward")]
#[pyfunction]
#[pyo3(signature = (builder, name, increases, decreases, opening=0.0))]
fn add_roll_forward(
    mut builder: PyRefMut<'_, PyModelBuilder>,
    name: &str,
    increases: Vec<String>,
    decreases: Vec<String>,
    opening: f64,
) -> PyResult<()> {
    let increases: Vec<_> = increases.iter().map(String::as_str).collect();
    let decreases: Vec<_> = decreases.iter().map(String::as_str).collect();
    rust_roll_forward::add_roll_forward(
        builder.builder_mut()?,
        name,
        &increases,
        &decreases,
        opening,
    );
    Ok(())
}

#[doc = pydoc!("finstack_quant.statements_analytics._templates", "add_vintage_buildup")]
#[pyfunction]
fn add_vintage_buildup(
    mut builder: PyRefMut<'_, PyModelBuilder>,
    name: &str,
    new_volume_node: &str,
    decay_curve: Vec<f64>,
) -> PyResult<()> {
    rust_vintage::add_vintage_buildup(builder.builder_mut()?, name, new_volume_node, &decay_curve)
        .map_err(statements_to_py)
}

#[doc = pydoc!("finstack_quant.statements_analytics._templates", "WorkingCapitalNodes")]
#[pyclass(
    name = "WorkingCapitalNodes",
    module = "finstack_quant.statements_analytics",
    eq,
    frozen,
    from_py_object
)]
#[derive(Clone, PartialEq, Eq)]
struct PyWorkingCapitalNodes {
    inner: WorkingCapitalNodes,
}

serde_repr!(PyWorkingCapitalNodes, "WorkingCapitalNodes");
wire_methods!(
    PyWorkingCapitalNodes,
    WorkingCapitalNodes,
    "WorkingCapitalNodes",
    module = "finstack_quant.statements_analytics._templates"
);

py_getters!(PyWorkingCapitalNodes("WorkingCapitalNodes", module = "finstack_quant.statements_analytics._templates") |s| {
    ar_node -> &str = &s.inner.ar_node;
    inventory_node -> &str = &s.inner.inventory_node;
    ap_node -> &str = &s.inner.ap_node;
    nwc_node -> &str = &s.inner.nwc_node;
    change_in_nwc_node -> &str = &s.inner.change_in_nwc_node;
});

#[doc = pydoc!("finstack_quant.statements_analytics._templates", "add_working_capital_schedule")]
#[pyfunction]
#[pyo3(signature = (builder, spec=None))]
fn add_working_capital_schedule(
    py: Python<'_>,
    mut builder: PyRefMut<'_, PyModelBuilder>,
    spec: Option<&Bound<'_, PyAny>>,
) -> PyResult<PyWorkingCapitalNodes> {
    let spec: WorkingCapitalSpec = match spec {
        Some(obj) => crate::bindings::json_bridge::py_to_serde(py, obj, "spec")?,
        None => WorkingCapitalSpec::standard(),
    };
    let inner = rust_working_capital::add_working_capital_schedule(builder.builder_mut()?, &spec)
        .map_err(statements_to_py)?;
    Ok(PyWorkingCapitalNodes { inner })
}

#[doc = pydoc!("finstack_quant.statements_analytics._templates", "LeveragedTaxNodes")]
#[pyclass(
    name = "LeveragedTaxNodes",
    module = "finstack_quant.statements_analytics",
    eq,
    frozen,
    from_py_object
)]
#[derive(Clone, PartialEq, Eq)]
struct PyLeveragedTaxNodes {
    inner: LeveragedTaxNodes,
}

serde_repr!(PyLeveragedTaxNodes, "LeveragedTaxNodes");
wire_methods!(
    PyLeveragedTaxNodes,
    LeveragedTaxNodes,
    "LeveragedTaxNodes",
    module = "finstack_quant.statements_analytics._templates"
);

py_getters!(PyLeveragedTaxNodes("LeveragedTaxNodes", module = "finstack_quant.statements_analytics._templates") |s| {
    interest_deduction_cap -> &str = &s.inner.interest_deduction_cap;
    disallowed_interest_beg -> &str = &s.inner.disallowed_interest_beg;
    disallowed_interest_added -> &str = &s.inner.disallowed_interest_added;
    disallowed_interest_utilized -> &str = &s.inner.disallowed_interest_utilized;
    disallowed_interest_end -> &str = &s.inner.disallowed_interest_end;
    deductible_interest -> &str = &s.inner.deductible_interest;
    ebt_before_nol -> &str = &s.inner.ebt_before_nol;
    nol_beg -> &str = &s.inner.nol_beg;
    nol_generated -> &str = &s.inner.nol_generated;
    nol_utilized -> &str = &s.inner.nol_utilized;
    nol_end -> &str = &s.inner.nol_end;
    taxable_income -> &str = &s.inner.taxable_income;
    cash_taxes -> &str = &s.inner.cash_taxes;
});

#[doc = pydoc!("finstack_quant.statements_analytics._templates", "add_leveraged_tax_schedule")]
#[pyfunction]
fn add_leveraged_tax_schedule(
    py: Python<'_>,
    mut builder: PyRefMut<'_, PyModelBuilder>,
    spec: &Bound<'_, PyAny>,
) -> PyResult<PyLeveragedTaxNodes> {
    let spec: LeveragedTaxSpec = crate::bindings::json_bridge::py_to_serde(py, spec, "spec")?;
    let inner = rust_cash_tax::add_leveraged_tax_schedule(builder.builder_mut()?, &spec)
        .map_err(statements_to_py)?;
    Ok(PyLeveragedTaxNodes { inner })
}

/// Register the roll-forward, vintage, working-capital, and leveraged-tax template bindings.
pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyWorkingCapitalNodes>()?;
    m.add_class::<PyLeveragedTaxNodes>()?;
    m.add_function(pyo3::wrap_pyfunction!(add_roll_forward, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(add_vintage_buildup, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(add_working_capital_schedule, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(add_leveraged_tax_schedule, m)?)?;
    Ok(())
}
