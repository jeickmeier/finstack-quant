//! DCF specification, bridge, discount, and request Python bindings.

use super::sensitivity::PyCorporateValuationResult;
use crate::bindings::core::market_data::context::PyMarketContext;
use crate::bindings::core::money::PyMoney;
use crate::bindings::json_bridge::serde_to_py;
use crate::bindings::macros::wire_methods;
use crate::bindings::statements::evaluator::PyStatementResult;
use crate::bindings::statements::types::PyFinancialModelSpec;
use crate::errors::{serde_json_to_py, statements_to_py};
use finstack_quant_statements_analytics::analysis::{
    CorporateDcfRequest, DcfProjection, StatementValuationCut, TerminalFcffBasis,
};
use finstack_quant_statements_analytics::analysis::{DEFAULT_UFCF_NODE, DcfInputs, DcfOptions};
use finstack_quant_valuations::instruments::equity::dcf_equity::{
    EquityBridge, TerminalValueSpec, ValuationDiscounts,
};
use pyo3::prelude::*;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.inputs", "TerminalValueSpec")]
#[pyclass(
    name = "TerminalValueSpec",
    module = "finstack_quant.statements_analytics",
    frozen,
    from_py_object
)]
#[derive(Clone)]
pub struct PyTerminalValueSpec {
    pub(crate) inner: TerminalValueSpec,
}

crate::bindings::macros::serde_repr!(PyTerminalValueSpec, "TerminalValueSpec", field_order);

#[pymethods]
impl PyTerminalValueSpec {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.inputs", "TerminalValueSpec.gordon_growth")]
    #[staticmethod]
    #[pyo3(text_signature = "(stable_growth_rate)")]
    fn gordon_growth(stable_growth_rate: f64) -> Self {
        Self {
            inner: TerminalValueSpec::GordonGrowth { stable_growth_rate },
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.inputs", "TerminalValueSpec.exit_multiple")]
    #[staticmethod]
    #[pyo3(signature = (multiple, terminal_metric=None))]
    fn exit_multiple(multiple: f64, terminal_metric: Option<f64>) -> Self {
        Self {
            inner: TerminalValueSpec::ExitMultiple {
                terminal_metric,
                multiple,
            },
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.inputs", "TerminalValueSpec.h_model")]
    #[staticmethod]
    #[pyo3(text_signature = "(high_growth_rate, stable_growth_rate, half_life_years)")]
    fn h_model(high_growth_rate: f64, stable_growth_rate: f64, half_life_years: f64) -> Self {
        Self {
            inner: TerminalValueSpec::HModel {
                high_growth_rate,
                stable_growth_rate,
                half_life_years,
            },
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.inputs", "TerminalValueSpec.kind")]
    #[getter]
    fn kind(&self) -> PyResult<String> {
        let value = serde_json::to_value(&self.inner)
            .map_err(|e| serde_json_to_py(e, "TerminalValueSpec"))?;
        Ok(value
            .get("type")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_string())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.inputs", "TerminalValueSpec.params")]
    #[getter]
    fn params<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        let mut value = serde_json::to_value(&self.inner)
            .map_err(|e| serde_json_to_py(e, "TerminalValueSpec"))?;
        if let Some(map) = value.as_object_mut() {
            map.remove("type");
        }
        serde_to_py(py, &value)
    }
}

wire_methods!(
    PyTerminalValueSpec,
    TerminalValueSpec,
    "TerminalValueSpec",
    module = "finstack_quant.statements_analytics._valuation.inputs"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.inputs", "EquityBridge")]
#[pyclass(
    name = "EquityBridge",
    module = "finstack_quant.statements_analytics",
    frozen,
    from_py_object
)]
#[derive(Clone)]
pub struct PyEquityBridge {
    pub(crate) inner: EquityBridge,
}

crate::bindings::macros::serde_repr!(PyEquityBridge, "EquityBridge", field_order);

#[pymethods]
impl PyEquityBridge {
    #[new]
    #[pyo3(signature = (
        total_debt=0.0,
        cash=0.0,
        preferred_equity=0.0,
        minority_interest=0.0,
        non_operating_assets=0.0,
        other_adjustments=Vec::new(),
    ))]
    fn new(
        total_debt: f64,
        cash: f64,
        preferred_equity: f64,
        minority_interest: f64,
        non_operating_assets: f64,
        other_adjustments: Vec<(String, f64)>,
    ) -> Self {
        Self {
            inner: EquityBridge {
                total_debt,
                cash,
                preferred_equity,
                minority_interest,
                non_operating_assets,
                other_adjustments,
            },
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.inputs", "EquityBridge.total_debt")]
    #[getter]
    fn total_debt(&self) -> f64 {
        self.inner.total_debt
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.inputs", "EquityBridge.cash")]
    #[getter]
    fn cash(&self) -> f64 {
        self.inner.cash
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.inputs", "EquityBridge.preferred_equity")]
    #[getter]
    fn preferred_equity(&self) -> f64 {
        self.inner.preferred_equity
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.inputs", "EquityBridge.minority_interest")]
    #[getter]
    fn minority_interest(&self) -> f64 {
        self.inner.minority_interest
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.inputs", "EquityBridge.non_operating_assets")]
    #[getter]
    fn non_operating_assets(&self) -> f64 {
        self.inner.non_operating_assets
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.inputs", "EquityBridge.other_adjustments")]
    #[getter]
    fn other_adjustments(&self) -> Vec<(String, f64)> {
        self.inner.other_adjustments.clone()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.inputs", "EquityBridge.net_adjustment")]
    #[getter]
    fn net_adjustment(&self) -> f64 {
        self.inner.net_adjustment()
    }
}

wire_methods!(
    PyEquityBridge,
    EquityBridge,
    "EquityBridge",
    module = "finstack_quant.statements_analytics._valuation.inputs"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.inputs", "ValuationDiscounts")]
#[pyclass(
    name = "ValuationDiscounts",
    module = "finstack_quant.statements_analytics",
    frozen,
    from_py_object
)]
#[derive(Clone)]
pub struct PyValuationDiscounts {
    pub(crate) inner: ValuationDiscounts,
}

crate::bindings::macros::serde_repr!(PyValuationDiscounts, "ValuationDiscounts", field_order);

#[pymethods]
impl PyValuationDiscounts {
    #[new]
    #[pyo3(signature = (dlom=None, dloc=None, other_discount=None))]
    fn new(dlom: Option<f64>, dloc: Option<f64>, other_discount: Option<f64>) -> PyResult<Self> {
        let inner = ValuationDiscounts {
            dlom,
            dloc,
            other_discount,
        };
        inner.validate().map_err(crate::errors::core_to_py)?;
        Ok(Self { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.inputs", "ValuationDiscounts.dlom")]
    #[getter]
    fn dlom(&self) -> Option<f64> {
        self.inner.dlom
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.inputs", "ValuationDiscounts.dloc")]
    #[getter]
    fn dloc(&self) -> Option<f64> {
        self.inner.dloc
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.inputs", "ValuationDiscounts.other_discount")]
    #[getter]
    fn other_discount(&self) -> Option<f64> {
        self.inner.other_discount
    }
}

wire_methods!(
    PyValuationDiscounts,
    ValuationDiscounts,
    "ValuationDiscounts",
    module = "finstack_quant.statements_analytics._valuation.inputs",
    validate
);

#[pyclass(
    name = "DcfInputs",
    module = "finstack_quant.statements_analytics",
    frozen,
    from_py_object
)]
#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.inputs", "DcfInputs")]
#[derive(Clone)]
pub(super) struct PyDcfInputs {
    pub(super) inner: DcfInputs,
}

crate::bindings::macros::serde_repr!(PyDcfInputs, "DcfInputs");

crate::bindings::macros::py_getters!(PyDcfInputs |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.inputs", "DcfInputs.wacc")]
    wacc -> f64 = s.inner.wacc;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.inputs", "DcfInputs.terminal_value")]
    terminal_value -> PyTerminalValueSpec = PyTerminalValueSpec { inner: s.inner.terminal_value.clone() };
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.inputs", "DcfInputs.ufcf_node")]
    ufcf_node -> String = s.inner.ufcf_node.clone();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.inputs", "DcfInputs.net_debt_override")]
    net_debt_override -> Option<f64> = s.inner.net_debt_override;
});
crate::bindings::macros::wire_methods!(
    PyDcfInputs,
    DcfInputs,
    "DcfInputs",
    module = "finstack_quant.statements_analytics._valuation.inputs",
    validate_with = statements_to_py
);

#[pymethods]
impl PyDcfInputs {
    #[new]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.inputs", "DcfInputs.__init__")]
    #[pyo3(signature = (*, wacc, terminal_value, ufcf_node=DEFAULT_UFCF_NODE, net_debt_override=None))]
    #[pyo3(text_signature = "(*, wacc, terminal_value, ufcf_node='ufcf', net_debt_override=None)")]
    fn new(
        wacc: f64,
        terminal_value: &PyTerminalValueSpec,
        ufcf_node: &str,
        net_debt_override: Option<f64>,
    ) -> PyResult<Self> {
        let inner = DcfInputs {
            wacc,
            terminal_value: terminal_value.inner.clone(),
            ufcf_node: ufcf_node.to_owned(),
            net_debt_override,
        };
        inner.validate().map_err(statements_to_py)?;
        Ok(Self { inner })
    }
}

#[pyclass(
    name = "DcfOptions",
    module = "finstack_quant.statements_analytics",
    frozen,
    from_py_object
)]
#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.inputs", "DcfOptions")]
#[derive(Clone)]
pub(super) struct PyDcfOptions {
    inner: DcfOptions,
}

crate::bindings::macros::serde_repr!(PyDcfOptions, "DcfOptions");

crate::bindings::macros::py_getters!(PyDcfOptions |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.inputs", "DcfOptions.mid_year_convention")]
    mid_year_convention -> bool = s.inner.mid_year_convention;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.inputs", "DcfOptions.equity_bridge")]
    equity_bridge -> Option<PyEquityBridge> = s.inner.equity_bridge.clone().map(|inner| PyEquityBridge { inner });
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.inputs", "DcfOptions.shares_outstanding")]
    shares_outstanding -> Option<f64> = s.inner.shares_outstanding;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.inputs", "DcfOptions.valuation_discounts")]
    valuation_discounts -> Option<PyValuationDiscounts> = s.inner.valuation_discounts.clone().map(|inner| PyValuationDiscounts { inner });
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.inputs", "DcfOptions.exit_multiple_metric_node")]
    exit_multiple_metric_node -> Option<String> = s.inner.exit_multiple_metric_node.clone();
});
crate::bindings::macros::wire_methods!(
    PyDcfOptions,
    DcfOptions,
    "DcfOptions",
    module = "finstack_quant.statements_analytics._valuation.inputs"
);

#[pymethods]
impl PyDcfOptions {
    #[new]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.inputs", "DcfOptions.__init__")]
    #[pyo3(
        signature = (**fields),
        text_signature = "(*, mid_year_convention=False, equity_bridge=None, shares_outstanding=None, valuation_discounts=None, exit_multiple_metric_node=None)"
    )]
    fn new(py: Python<'_>, fields: Option<&Bound<'_, pyo3::types::PyDict>>) -> PyResult<Self> {
        let inner = crate::bindings::module_utils::fields_from_py(py, fields, "DcfOptions")?;
        Ok(Self { inner })
    }
}

#[pyclass(
    name = "StatementValuationCut",
    module = "finstack_quant.statements_analytics",
    frozen,
    from_py_object
)]
#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.inputs", "StatementValuationCut")]
#[derive(Clone)]
pub(crate) struct PyStatementValuationCut {
    pub(crate) inner: StatementValuationCut,
}

crate::bindings::macros::serde_repr!(PyStatementValuationCut, "StatementValuationCut");

crate::bindings::macros::py_getters!(PyStatementValuationCut |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.inputs", "StatementValuationCut.currency")]
    currency -> crate::bindings::core::currency::PyCurrency = crate::bindings::core::currency::PyCurrency::from_inner(s.inner.currency);
});

#[pymethods]
impl PyStatementValuationCut {
    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.inputs", "StatementValuationCut.as_of")]
    fn as_of<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        crate::bindings::date_utils::date_to_py(py, self.inner.as_of)
    }

    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.inputs", "StatementValuationCut.observed_through")]
    fn observed_through<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        crate::bindings::date_utils::date_to_py(py, self.inner.observed_through)
    }
}
crate::bindings::macros::wire_methods!(
    PyStatementValuationCut,
    StatementValuationCut,
    "StatementValuationCut",
    module = "finstack_quant.statements_analytics._valuation.inputs"
);

#[pymethods]
impl PyStatementValuationCut {
    #[new]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.inputs", "StatementValuationCut.__init__")]
    fn new(
        as_of: &Bound<'_, PyAny>,
        observed_through: &Bound<'_, PyAny>,
        currency: &Bound<'_, PyAny>,
    ) -> PyResult<Self> {
        use crate::bindings::date_utils::py_to_date;
        Ok(Self {
            inner: StatementValuationCut {
                as_of: py_to_date(as_of)?,
                observed_through: py_to_date(observed_through)?,
                currency: crate::bindings::core::currency::extract_currency(currency)?,
            },
        })
    }
}

#[pyclass(
    name = "DcfProjection",
    module = "finstack_quant.statements_analytics",
    frozen,
    from_py_object
)]
#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.inputs", "DcfProjection")]
#[derive(Clone)]
pub(super) struct PyDcfProjection {
    inner: DcfProjection,
}

crate::bindings::macros::serde_repr!(PyDcfProjection, "DcfProjection");

crate::bindings::macros::py_getters!(PyDcfProjection |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.inputs", "DcfProjection.normalized_annual_fcff")]
    normalized_annual_fcff -> Option<PyTerminalFcffBasis> = s.inner.normalized_annual_fcff.clone().map(|inner| PyTerminalFcffBasis { inner });
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.inputs", "DcfProjection.forward_remainder_node")]
    forward_remainder_node -> Option<String> = s.inner.forward_remainder_node.clone();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.inputs", "DcfProjection.stable_growth_ceiling")]
    stable_growth_ceiling -> Option<f64> = s.inner.stable_growth_ceiling;
});

#[pymethods]
impl PyDcfProjection {
    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.inputs", "DcfProjection.terminal_date")]
    fn terminal_date<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        crate::bindings::date_utils::date_to_py(py, self.inner.terminal_date)
    }
}
crate::bindings::macros::wire_methods!(
    PyDcfProjection,
    DcfProjection,
    "DcfProjection",
    module = "finstack_quant.statements_analytics._valuation.inputs"
);

#[pymethods]
impl PyDcfProjection {
    #[new]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.inputs", "DcfProjection.__init__")]
    #[pyo3(signature = (*, terminal_date, normalized_annual_fcff=None, forward_remainder_node=None, stable_growth_ceiling=None))]
    fn new(
        terminal_date: &Bound<'_, PyAny>,
        normalized_annual_fcff: Option<PyRef<'_, PyTerminalFcffBasis>>,
        forward_remainder_node: Option<String>,
        stable_growth_ceiling: Option<f64>,
    ) -> PyResult<Self> {
        Ok(Self {
            inner: DcfProjection {
                terminal_date: crate::bindings::date_utils::py_to_date(terminal_date)?,
                normalized_annual_fcff: normalized_annual_fcff.map(|basis| basis.inner.clone()),
                forward_remainder_node,
                stable_growth_ceiling,
            },
        })
    }
}

#[pyclass(
    name = "TerminalFcffBasis",
    module = "finstack_quant.statements_analytics",
    frozen,
    from_py_object
)]
#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.inputs", "TerminalFcffBasis")]
#[derive(Clone)]
pub(super) struct PyTerminalFcffBasis {
    inner: TerminalFcffBasis,
}

crate::bindings::macros::serde_repr!(PyTerminalFcffBasis, "TerminalFcffBasis");
crate::bindings::macros::wire_methods!(
    PyTerminalFcffBasis,
    TerminalFcffBasis,
    "TerminalFcffBasis",
    module = "finstack_quant.statements_analytics._valuation.inputs"
);

#[pymethods]
impl PyTerminalFcffBasis {
    #[staticmethod]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.inputs", "TerminalFcffBasis.authored")]
    fn authored(amount: &PyMoney) -> Self {
        Self {
            inner: TerminalFcffBasis::Authored {
                amount: amount.inner,
            },
        }
    }

    #[staticmethod]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.inputs", "TerminalFcffBasis.trailing_additive")]
    fn trailing_additive() -> Self {
        Self {
            inner: TerminalFcffBasis::TrailingAdditive,
        }
    }
}

#[pyclass(
    name = "CorporateDcfRequest",
    module = "finstack_quant.statements_analytics",
    frozen,
    from_py_object
)]
#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.inputs", "CorporateDcfRequest")]
#[derive(Clone)]
pub(super) struct PyCorporateDcfRequest {
    pub(super) inner: CorporateDcfRequest,
}

crate::bindings::macros::serde_repr!(PyCorporateDcfRequest, "CorporateDcfRequest");

crate::bindings::macros::py_getters!(PyCorporateDcfRequest |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.inputs", "CorporateDcfRequest.cut")]
    cut -> PyStatementValuationCut = PyStatementValuationCut { inner: s.inner.cut.clone() };
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.inputs", "CorporateDcfRequest.inputs")]
    inputs -> PyDcfInputs = PyDcfInputs { inner: s.inner.inputs.clone() };
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.inputs", "CorporateDcfRequest.projection")]
    projection -> PyDcfProjection = PyDcfProjection { inner: s.inner.projection.clone() };
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.inputs", "CorporateDcfRequest.options")]
    options -> PyDcfOptions = PyDcfOptions { inner: s.inner.options.clone() };
});
crate::bindings::macros::wire_methods!(
    PyCorporateDcfRequest,
    CorporateDcfRequest,
    "CorporateDcfRequest",
    module = "finstack_quant.statements_analytics._valuation.inputs"
);

#[pymethods]
impl PyCorporateDcfRequest {
    #[new]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.inputs", "CorporateDcfRequest.__init__")]
    #[pyo3(signature = (*, cut, inputs, projection, options=None))]
    fn new(
        cut: &PyStatementValuationCut,
        inputs: &PyDcfInputs,
        projection: &PyDcfProjection,
        options: Option<PyRef<'_, PyDcfOptions>>,
    ) -> Self {
        Self {
            inner: CorporateDcfRequest {
                cut: cut.inner.clone(),
                inputs: inputs.inner.clone(),
                projection: projection.inner.clone(),
                options: options
                    .map(|options| options.inner.clone())
                    .unwrap_or_default(),
            },
        }
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.inputs", "evaluate_dcf")]
#[pyfunction]
#[pyo3(signature = (model, request, market=None))]
pub(super) fn evaluate_dcf<'py>(
    py: Python<'py>,
    model: PyRef<'py, PyFinancialModelSpec>,
    request: &PyCorporateDcfRequest,
    market: Option<PyRef<'py, PyMarketContext>>,
) -> PyResult<PyCorporateValuationResult> {
    let model = &model.inner;
    let request = &request.inner;
    let market = market.as_ref().map(|market| &market.inner);
    let inner = py
        .detach(move || {
            finstack_quant_statements_analytics::analysis::evaluate_dcf(model, request, market)
        })
        .map_err(statements_to_py)?;
    Ok(PyCorporateValuationResult { inner })
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.inputs", "evaluate_dcf_from_results")]
#[pyfunction]
pub(super) fn evaluate_dcf_from_results<'py>(
    py: Python<'py>,
    model: PyRef<'py, PyFinancialModelSpec>,
    results: PyRef<'py, PyStatementResult>,
    request: &PyCorporateDcfRequest,
) -> PyResult<PyCorporateValuationResult> {
    let model = &model.inner;
    let results = &results.inner;
    let request = &request.inner;
    let inner = py
        .detach(move || {
            finstack_quant_statements_analytics::analysis::evaluate_dcf_from_results(
                model, results, request,
            )
        })
        .map_err(statements_to_py)?;
    Ok(PyCorporateValuationResult { inner })
}
