//! Convertible bond Python wrappers: `ConvertibleBond`, its fluent builder
//! and the typed `ConversionSpec` / `CallPutSchedule` term classes.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_instrument_getters, py_typed_instrument};
use crate::bindings::extract::label;
use crate::bindings::extract::parse_label;
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyString};

use crate::bindings::core::money::PyMoney;
use crate::bindings::date_utils::{date_to_py, py_to_date};
use crate::bindings::json_bridge::serde_to_py;
use crate::bindings::module_utils::{opt_py_to_serde, py_to_serde};
use crate::errors::core_to_py;
use finstack_quant_core::types::{CurveId, InstrumentId, PriceId};
use finstack_quant_valuations::instruments::fixed_income::bond::{CallPut, CallPutSchedule};
use finstack_quant_valuations::instruments::fixed_income::{
    AntiDilutionPolicy, ConversionPolicy, ConversionSpec, DilutionEvent, DividendAdjustment,
    PriceTrigger,
};

use super::super::convert::attributes_from_py;

use crate::bindings::core::market_data::context::PyMarketContext;
use finstack_quant_valuations::instruments::fixed_income::convertible::ConvertibleBondBuilder;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._convertible", "ConversionSpec")]
#[pyclass(
    module = "finstack_quant.valuations.instruments",
    name = "ConversionSpec",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyConversionSpec {
    /// Inner canonical Rust conversion spec.
    pub(crate) inner: ConversionSpec,
}

#[pymethods]
impl PyConversionSpec {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._convertible", "ConversionSpec.__init__")]
    #[new]
    #[pyo3(signature = (ratio=None, price=None, *, policy, anti_dilution, dividend_adjustment, dilution_events=None))]
    #[pyo3(
        text_signature = "(ratio=None, price=None, *, policy, anti_dilution, dividend_adjustment, dilution_events=None)"
    )]
    fn new(
        py: Python<'_>,
        ratio: Option<f64>,
        price: Option<f64>,
        policy: &Bound<'_, PyAny>,
        anti_dilution: &str,
        dividend_adjustment: &str,
        dilution_events: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Self> {
        let policy: ConversionPolicy = match policy.cast::<PyString>() {
            Ok(label) => parse_label(label.to_str()?, "conversion policy")?,
            _ => {
                if policy.is_instance_of::<PyDict>() {
                    py_to_serde(py, policy, "conversion policy")?
                } else {
                    return Err(crate::errors::type_error(
                        "policy: expected a bare conversion-policy label or a tagged dict",
                    ));
                }
            }
        };
        let anti_dilution: AntiDilutionPolicy = parse_label(anti_dilution, "anti_dilution")?;
        let dividend_adjustment: DividendAdjustment =
            parse_label(dividend_adjustment, "dividend_adjustment")?;
        let dilution_events: Vec<DilutionEvent> =
            opt_py_to_serde(py, dilution_events, "dilution_events")?.unwrap_or_default();
        let inner = ConversionSpec {
            ratio,
            price,
            policy,
            anti_dilution,
            dividend_adjustment,
            dilution_events,
        };
        inner.validate().map_err(core_to_py)?;
        Ok(Self { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._convertible", "ConversionSpec.policy")]
    #[getter]
    fn policy<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.policy)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._convertible", "ConversionSpec.dilution_events")]
    #[getter]
    fn dilution_events<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.dilution_events)
    }
}

crate::bindings::macros::serde_repr!(PyConversionSpec, "ConversionSpec");

crate::bindings::macros::py_getters!(PyConversionSpec |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._convertible", "ConversionSpec.ratio")]
    ratio -> Option<f64> = s.inner.ratio;

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._convertible", "ConversionSpec.price")]
    price -> Option<f64> = s.inner.price;

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._convertible", "ConversionSpec.anti_dilution")]
    anti_dilution -> PyResult<String> = label(&s.inner.anti_dilution);

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._convertible", "ConversionSpec.dividend_adjustment")]
    dividend_adjustment -> PyResult<String> = label(&s.inner.dividend_adjustment);
});

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._convertible", "CallPutSchedule")]
#[pyclass(
    module = "finstack_quant.valuations.instruments",
    name = "CallPutSchedule",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyCallPutSchedule {
    /// Inner canonical Rust schedule.
    pub(crate) inner: CallPutSchedule,
}

/// Coerce `list[dict] | None` to call/put windows.
fn windows_from_py(
    py: Python<'_>,
    value: Option<&Bound<'_, PyAny>>,
    what: &str,
) -> PyResult<Vec<CallPut>> {
    Ok(opt_py_to_serde(py, value, what)?.unwrap_or_default())
}

#[pymethods]
impl PyCallPutSchedule {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._convertible", "CallPutSchedule.__init__")]
    #[new]
    #[pyo3(signature = (calls=None, puts=None))]
    #[pyo3(text_signature = "(calls=None, puts=None)")]
    fn new(
        py: Python<'_>,
        calls: Option<&Bound<'_, PyAny>>,
        puts: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Self> {
        Ok(Self {
            inner: CallPutSchedule {
                calls: windows_from_py(py, calls, "calls")?,
                puts: windows_from_py(py, puts, "puts")?,
            },
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._convertible", "CallPutSchedule.calls")]
    #[getter]
    fn calls<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.calls)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._convertible", "CallPutSchedule.puts")]
    #[getter]
    fn puts<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.puts)
    }

    fn __repr__(&self) -> String {
        format!(
            "CallPutSchedule(calls=<{}>, puts=<{}>)",
            self.inner.calls.len(),
            self.inner.puts.len()
        )
    }
}

py_typed_instrument!(
    PyConvertibleBond("ConvertibleBond"),
    finstack_quant_valuations::instruments::fixed_income::convertible::ConvertibleBond,
    PyConvertibleBondBuilder("ConvertibleBondBuilder"),
    ConvertibleBondBuilder,
    ConvertibleBond,
    module = "finstack_quant.valuations.instruments._convertible",
    seed =
        finstack_quant_valuations::instruments::fixed_income::convertible::ConvertibleBond::builder(
        ),
    instrument_expiry,
);

#[pymethods]
impl PyConvertibleBond {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._convertible", "ConvertibleBond.example")]
    #[staticmethod]
    #[pyo3(text_signature = "()")]
    fn example() -> PyResult<Self> {
        finstack_quant_valuations::instruments::fixed_income::convertible::ConvertibleBond::example(
        )
        .map(|inner| Self { inner })
        .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._convertible", "ConvertibleBond.example_mandatory")]
    #[staticmethod]
    #[pyo3(text_signature = "()")]
    fn example_mandatory() -> PyResult<Self> {
        finstack_quant_valuations::instruments::fixed_income::convertible::ConvertibleBond::example_mandatory()
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._convertible", "ConvertibleBond.parity")]
    #[pyo3(text_signature = "($self, market)")]
    fn parity(&self, market: PyRef<'_, PyMarketContext>) -> PyResult<f64> {
        self.inner.parity(&market.inner).map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._convertible", "ConvertibleBond.conversion_premium")]
    #[pyo3(text_signature = "($self, market, bond_price)")]
    fn conversion_premium(
        &self,
        market: PyRef<'_, PyMarketContext>,
        bond_price: f64,
    ) -> PyResult<f64> {
        let py = market.py();
        let market = &market.inner;
        py.detach(|| self.inner.conversion_premium(market, bond_price))
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._convertible", "ConvertibleBond.greeks")]
    #[pyo3(text_signature = "($self, market, as_of)")]
    fn greeks<'py>(
        &self,
        py: Python<'py>,
        market: PyRef<'py, PyMarketContext>,
        as_of: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let market = &market.inner;
        let as_of = py_to_date(as_of)?;
        let greeks = py
            .detach(|| self.inner.greeks(market, as_of))
            .map_err(core_to_py)?;
        serde_to_py(py, &greeks)
    }
}

py_instrument_getters!(PyConvertibleBond("ConvertibleBond", module = "finstack_quant.valuations.instruments._convertible") |s| {
    notional -> PyMoney = PyMoney::from_inner(s.inner.notional);

    discount_curve_id -> String = s.inner.discount_curve_id.to_string();

    credit_curve_id -> Option<String> = s.inner.credit_curve_id.as_ref().map(|id| id.to_string());

    conversion -> PyConversionSpec = PyConversionSpec { inner: s.inner.conversion.clone() };

    conversion_ratio -> Option<f64> = s.inner.conversion_ratio();

    effective_conversion_ratio -> Option<f64> = s.inner.effective_conversion_ratio();

    spot_id -> String = s.inner.spot_id.to_string();

    vol_surface_id -> String = s.inner.vol_surface_id.to_string();

    div_yield_id -> Option<String> = s.inner.div_yield_id.as_ref().map(|id| id.to_string());

    call_put -> Option<PyCallPutSchedule> =
        s.inner.call_put.as_ref().map(|inner| PyCallPutSchedule { inner: inner.clone() });

    settlement_days -> Option<u32> = s.inner.settlement_days;

    recovery_rate -> Option<f64> = s.inner.recovery_rate;
});

/// Register related classes and functions on the instruments submodule.
pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyConversionSpec>()?;
    m.add_class::<PyCallPutSchedule>()?;
    Ok(())
}

/// Names this module contributes to `finstack_quant.valuations.instruments.__all__`.
pub(crate) const EXPORTS: &[&str] = &["CallPutSchedule", "ConversionSpec"];

crate::bindings::macros::wire_methods!(
    PyConversionSpec,
    ConversionSpec,
    "ConversionSpec",
    module = "finstack_quant.valuations.instruments._convertible"
);
crate::bindings::macros::wire_methods!(
    PyCallPutSchedule,
    CallPutSchedule,
    "CallPutSchedule",
    module = "finstack_quant.valuations.instruments._convertible"
);

py_builder_setters!(PyConvertibleBondBuilder("ConvertibleBondBuilder", module = "finstack_quant.valuations.instruments._convertible") |slf| {
    #[pyo3(text_signature = "($self, value)")]
    id(value: &str) => |b| b.id(InstrumentId::new(value.to_string()));
    #[pyo3(text_signature = "($self, value)")]
    notional(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::valuations::convert::money_from_py(value, "notional")?;
    } => |b| b.notional(value);
    #[pyo3(text_signature = "($self, value)")]
    issue_date(value: &Bound<'_, PyAny>) {
        let issue_date = py_to_date(value)?;
    } => |b| b.issue_date(issue_date);
    #[pyo3(text_signature = "($self, value)")]
    maturity(value: &Bound<'_, PyAny>) {
        let maturity = py_to_date(value)?;
    } => |b| b.maturity(maturity);
    #[pyo3(text_signature = "($self, value)")]
    discount_curve_id(value: &str) => |b| b.discount_curve_id(CurveId::new(value.to_string()));
    #[pyo3(text_signature = "($self, value)")]
    credit_curve_id(value: &str) => |b| b.credit_curve_id(CurveId::new(value.to_string()));
    #[pyo3(text_signature = "($self, value)")]
    conversion(py: Python<'py>, value: &Bound<'py, PyAny>) {
        let conversion = match value.cast::<PyConversionSpec>() {
            Ok(spec) => spec.borrow().inner.clone(),
            _ => py_to_serde(py, value, "conversion")?,
        };
    } => |b| b.conversion(conversion);
    #[pyo3(text_signature = "($self, value)")]
    spot_id(value: &str) => |b| b.spot_id(PriceId::new(value));
    #[pyo3(text_signature = "($self, value)")]
    vol_surface_id(value: &str) => |b| b.vol_surface_id(CurveId::new(value));
    #[pyo3(text_signature = "($self, value)")]
    div_yield_id(value: &str) => |b| b.div_yield_id(PriceId::new(value));
    #[pyo3(text_signature = "($self, value)")]
    call_put(py: Python<'py>, value: &Bound<'py, PyAny>) {
        let call_put = match value.cast::<PyCallPutSchedule>() {
            Ok(schedule) => schedule.borrow().inner.clone(),
            _ => py_to_serde(py, value, "call_put")?,
        };
    } => |b| b.call_put(call_put);
    #[pyo3(text_signature = "($self, value)")]
    soft_call_trigger(py: Python<'py>, value: &Bound<'py, PyAny>) {
        let trigger: PriceTrigger = py_to_serde(py, value, "soft_call_trigger")?;
    } => |b| b.soft_call_trigger(trigger);
    #[pyo3(text_signature = "($self, value)")]
    settlement_days(value: u32) => |b| b.settlement_days(value);
    #[pyo3(text_signature = "($self, value)")]
    recovery_rate(value: f64) => |b| b.recovery_rate(value);
    #[pyo3(text_signature = "($self, value)")]
    resolved_settlement(py: Python<'py>, value: &Bound<'py, PyAny>) {
        let claim = py_to_serde(py, value, "resolved_settlement")?;
    } => |b| b.resolved_settlement(claim);
    #[pyo3(text_signature = "($self, value)")]
    cashflow_spec(py: Python<'py>, value: &Bound<'py, PyAny>) {
        let spec: finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec =
            py_to_serde(py, value, "cashflow_spec")?;
    } => |b| b.cashflow_spec(spec);
    #[pyo3(text_signature = "($self, value)")]
    attributes(value: &Bound<'_, PyAny>) {
        let attrs = attributes_from_py(value)?;
    } => |b| b.attributes(attrs);
});

py_py_getters!(PyConvertibleBond("ConvertibleBond", module = "finstack_quant.valuations.instruments._convertible") |s, py, 'py| {
    issue_date -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.issue_date);
    maturity -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.maturity);
    soft_call_trigger -> PyResult<Option<Bound<'py, PyAny>>> = {
        s.inner
            .soft_call_trigger
            .as_ref()
            .map(|t| serde_to_py(py, t))
            .transpose()
    };
    resolved_settlement -> PyResult<Option<Bound<'py, PyAny>>> = {
        s.inner
            .resolved_settlement
            .as_ref()
            .map(|claim| serde_to_py(py, claim))
            .transpose()
    };
    cashflow_spec -> PyResult<Bound<'py, PyAny>> = serde_to_py(py, &s.inner.cashflow_spec);
});
