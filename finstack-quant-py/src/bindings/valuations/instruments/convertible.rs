//! Convertible bond Python wrappers: `ConvertibleBond`, its fluent builder
//! and the typed `ConversionSpec` / `CallPutSchedule` term classes.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_getters, py_typed_instrument};
use crate::bindings::extract::label;
use crate::bindings::extract::parse_label;
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyString};

use crate::bindings::core::math::compounding::{PyCompounding, extract_compounding};
use crate::bindings::core::money::PyMoney;
use crate::bindings::date_utils::{date_to_py, py_to_date};
use crate::bindings::json_bridge::serde_to_py;
use crate::bindings::json_bridge::{extract_typed_or_serde, opt_py_to_serde, py_to_serde};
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
    frozen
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
        if !(policy.is_instance_of::<PyString>() || policy.is_instance_of::<PyDict>()) {
            return Err(crate::errors::type_error(
                "policy: expected a bare conversion-policy label or a tagged dict",
            ));
        }
        let policy: ConversionPolicy = py_to_serde(py, policy, "conversion policy")?;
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

crate::bindings::macros::py_getters!(PyConversionSpec("ConversionSpec", module = "finstack_quant.valuations.instruments._convertible") |s| {
    ratio -> Option<f64> = s.inner.ratio;

    price -> Option<f64> = s.inner.price;

    anti_dilution -> PyResult<String> = label(&s.inner.anti_dilution);

    dividend_adjustment -> PyResult<String> = label(&s.inner.dividend_adjustment);
});

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._convertible", "CallPutSchedule")]
#[pyclass(
    module = "finstack_quant.valuations.instruments",
    name = "CallPutSchedule",
    frozen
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
    module = "finstack_quant.valuations.instruments._convertible",
    seed =
        finstack_quant_valuations::instruments::fixed_income::convertible::ConvertibleBond::builder(
        ),
    instrument_expiry,
    example,
);

#[pymethods]
impl PyConvertibleBond {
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

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._convertible", "ConvertibleBond.parity_as_of")]
    #[pyo3(text_signature = "($self, market, as_of)")]
    fn parity_as_of(
        &self,
        market: PyRef<'_, PyMarketContext>,
        as_of: &Bound<'_, PyAny>,
    ) -> PyResult<f64> {
        self.inner
            .parity_as_of(&market.inner, py_to_date(as_of)?)
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._convertible", "ConvertibleBond.conversion_premium_as_of")]
    #[pyo3(text_signature = "($self, market, bond_price, as_of)")]
    fn conversion_premium_as_of(
        &self,
        market: PyRef<'_, PyMarketContext>,
        bond_price: f64,
        as_of: &Bound<'_, PyAny>,
    ) -> PyResult<f64> {
        let py = market.py();
        let market = &market.inner;
        let as_of = py_to_date(as_of)?;
        py.detach(|| {
            self.inner
                .conversion_premium_as_of(market, bond_price, as_of)
        })
        .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._convertible", "ConvertibleBond.crr_domain_lower_bound")]
    #[pyo3(text_signature = "($self, market, as_of, model='tree')")]
    #[pyo3(signature = (market, as_of, model="tree"))]
    fn crr_domain_lower_bound(
        &self,
        market: PyRef<'_, PyMarketContext>,
        as_of: &Bound<'_, PyAny>,
        model: &str,
    ) -> PyResult<f64> {
        use finstack_quant_valuations::instruments::fixed_income::convertible::ConvertibleModel;
        let model = match model {
            "tree" | "defaultable_equity" => ConvertibleModel::DefaultableEquity,
            "tsiveriotis_fernandes" => ConvertibleModel::TsiveriotisFernandes,
            other => {
                return Err(crate::errors::value_error(format!(
                    "invalid convertible model '{other}': expected 'tree' or 'tsiveriotis_fernandes'"
                )));
            }
        };
        let as_of = py_to_date(as_of)?;
        finstack_quant_valuations::instruments::fixed_income::convertible::crr_domain_lower_bound(
            &self.inner,
            &market.inner,
            as_of,
            model,
        )
        .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._convertible", "ConvertibleBond.implied_vol_with_controls")]
    #[pyo3(signature = (market, as_of, controls, model="tree"))]
    #[pyo3(text_signature = "($self, market, as_of, controls, model='tree')")]
    fn implied_vol_with_controls(
        &self,
        market: PyRef<'_, PyMarketContext>,
        as_of: &Bound<'_, PyAny>,
        controls: &Bound<'_, PyAny>,
        model: &str,
    ) -> PyResult<f64> {
        use finstack_quant_valuations::instruments::fixed_income::convertible::ConvertibleModel;
        let py = market.py();
        let model = match model {
            "tree" | "defaultable_equity" => ConvertibleModel::DefaultableEquity,
            "tsiveriotis_fernandes" => ConvertibleModel::TsiveriotisFernandes,
            other => {
                return Err(crate::errors::value_error(format!(
                    "invalid convertible model '{other}': expected 'tree' or 'tsiveriotis_fernandes'"
                )));
            }
        };
        let as_of = py_to_date(as_of)?;
        #[derive(serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        struct IvControlsWire {
            lower: f64,
            upper: f64,
            solver_tol: f64,
            max_iters: usize,
            residual_tol: f64,
        }
        let wire: IvControlsWire = py_to_serde(py, controls, "controls")?;
        let controls =
            finstack_quant_valuations::instruments::fixed_income::convertible::IvControls::new(
                wire.lower,
                wire.upper,
                wire.solver_tol,
                wire.max_iters,
                wire.residual_tol,
            )
            .map_err(core_to_py)?;
        let market = &market.inner;
        py.detach(|| {
            finstack_quant_valuations::instruments::fixed_income::convertible::implied_vol_with_controls(
                &self.inner,
                market,
                as_of,
                model,
                controls,
            )
        })
        .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._convertible", "ConvertibleBond.implied_hazard_spread")]
    #[pyo3(signature = (market, as_of, controls, model="tree"))]
    #[pyo3(text_signature = "($self, market, as_of, controls, model='tree')")]
    fn implied_hazard_spread(
        &self,
        market: PyRef<'_, PyMarketContext>,
        as_of: &Bound<'_, PyAny>,
        controls: &Bound<'_, PyAny>,
        model: &str,
    ) -> PyResult<f64> {
        use finstack_quant_valuations::instruments::fixed_income::convertible::ConvertibleModel;
        let py = market.py();
        let model = match model {
            "tree" | "defaultable_equity" => ConvertibleModel::DefaultableEquity,
            "tsiveriotis_fernandes" => ConvertibleModel::TsiveriotisFernandes,
            other => {
                return Err(crate::errors::value_error(format!(
                    "invalid convertible model '{other}': expected 'tree' or 'tsiveriotis_fernandes'"
                )));
            }
        };
        let as_of = py_to_date(as_of)?;
        #[derive(serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        struct HazardSpreadControlsWire {
            lower_shift: f64,
            upper_shift: f64,
            solver_tol: f64,
            max_iters: usize,
            residual_tol: f64,
        }
        let wire: HazardSpreadControlsWire = py_to_serde(py, controls, "controls")?;
        let controls = finstack_quant_valuations::instruments::fixed_income::convertible::HazardSpreadControls::new(
            wire.lower_shift,
            wire.upper_shift,
            wire.solver_tol,
            wire.max_iters,
            wire.residual_tol,
        )
        .map_err(core_to_py)?;
        let market = &market.inner;
        py.detach(|| {
            finstack_quant_valuations::instruments::fixed_income::convertible::implied_hazard_spread(
                &self.inner,
                market,
                as_of,
                model,
                controls,
            )
        })
        .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._convertible", "ConvertibleBond.calculate_accrued_interest_with_ex_dates")]
    #[pyo3(signature = (market, as_of, first_ex_dates=None))]
    #[pyo3(text_signature = "($self, market, as_of, first_ex_dates=None)")]
    fn calculate_accrued_interest_with_ex_dates(
        &self,
        market: PyRef<'_, PyMarketContext>,
        as_of: &Bound<'_, PyAny>,
        first_ex_dates: Option<Vec<Option<Bound<'_, PyAny>>>>,
    ) -> PyResult<f64> {
        let as_of = py_to_date(as_of)?;
        let ex_dates = first_ex_dates
            .unwrap_or_default()
            .into_iter()
            .map(|opt| opt.as_ref().map(py_to_date).transpose())
            .collect::<PyResult<Vec<_>>>()?;
        finstack_quant_valuations::instruments::fixed_income::convertible::calculate_accrued_interest_with_ex_dates(
            &self.inner,
            &market.inner,
            as_of,
            &ex_dates,
        )
        .map_err(core_to_py)
    }
}

py_getters!(PyConvertibleBond("ConvertibleBond", module = "finstack_quant.valuations.instruments._convertible") |s| {
    notional -> PyMoney = PyMoney::from_inner(s.inner.notional);

    quote_compounding -> PyCompounding = PyCompounding::from_inner(s.inner.quote_compounding);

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
    id(value: &str) => |b| b.id(InstrumentId::new(value.to_string()));
    notional(value: &PyMoney) => |b| b.notional(value.inner);
    issue_date(value: &Bound<'_, PyAny>) {
        let issue_date = py_to_date(value)?;
    } => |b| b.issue_date(issue_date);
    maturity(value: &Bound<'_, PyAny>) {
        let maturity = py_to_date(value)?;
    } => |b| b.maturity(maturity);
    quote_compounding(value: &Bound<'_, PyAny>) {
        let compounding = extract_compounding(value)?;
    } => |b| b.quote_compounding(compounding);
    discount_curve_id(value: &str) => |b| b.discount_curve_id(CurveId::new(value.to_string()));
    credit_curve_id(value: &str) => |b| b.credit_curve_id(CurveId::new(value.to_string()));
    conversion(value: &Bound<'_, PyAny>) {
        let conversion = extract_typed_or_serde(value, "conversion", |spec: &PyConversionSpec| {
            spec.inner.clone()
        })?;
    } => |b| b.conversion(conversion);
    spot_id(value: &str) => |b| b.spot_id(PriceId::new(value));
    vol_surface_id(value: &str) => |b| b.vol_surface_id(CurveId::new(value));
    div_yield_id(value: &str) => |b| b.div_yield_id(PriceId::new(value));
    call_put(value: &Bound<'_, PyAny>) {
        let call_put = extract_typed_or_serde(value, "call_put", |schedule: &PyCallPutSchedule| {
            schedule.inner.clone()
        })?;
    } => |b| b.call_put(call_put);
    soft_call_trigger(py: Python<'py>, value: &Bound<'py, PyAny>) {
        let trigger: PriceTrigger = py_to_serde(py, value, "soft_call_trigger")?;
    } => |b| b.soft_call_trigger(trigger);
    settlement_days(value: u32) => |b| b.settlement_days(value);
    recovery_rate(value: f64) => |b| b.recovery_rate(value);
    resolved_settlement(py: Python<'py>, value: &Bound<'py, PyAny>) {
        let claim = py_to_serde(py, value, "resolved_settlement")?;
    } => |b| b.resolved_settlement(claim);
    cashflow_spec(py: Python<'py>, value: &Bound<'py, PyAny>) {
        let spec: finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec =
            py_to_serde(py, value, "cashflow_spec")?;
    } => |b| b.cashflow_spec(spec);
    attributes(value: &Bound<'_, PyAny>) {
        let attrs = attributes_from_py(value)?;
    } => |b| b.attributes(attrs);
});

py_py_getters!(PyConvertibleBond("ConvertibleBond", module = "finstack_quant.valuations.instruments._convertible") |s, py, 'py| {
    issue_date -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.issue_date);
    maturity -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.maturity);
    soft_call_trigger -> PyResult<Option<Bound<'py, PyAny>>> = {
        crate::bindings::json_bridge::opt_serde_to_py(py, s.inner
            .soft_call_trigger
            .as_ref())
    };
    resolved_settlement -> PyResult<Option<Bound<'py, PyAny>>> = {
        crate::bindings::json_bridge::opt_serde_to_py(py, s.inner
            .resolved_settlement
            .as_ref())
    };
    cashflow_spec -> PyResult<Bound<'py, PyAny>> = serde_to_py(py, &s.inner.cashflow_spec);
});
