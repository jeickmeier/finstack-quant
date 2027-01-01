//! `AssetBackedFacility`, `AssetBackedFacilityBuilder` and `FacilityProjection`.

use super::super::macros::py_py_getters;
use super::super::macros::{py_builder_setters, py_getters, py_typed_instrument};
use crate::bindings::core::dates::daycount::extract_day_count;
use crate::bindings::core::math::compounding::{PyCompounding, extract_compounding};
use pyo3::prelude::*;

use super::facility_terms::{PyAmortizationEvent, PyTermOutSpec};
use crate::bindings::cashflows::builder::specs::{
    PyDefaultModelSpec, PyPrepaymentModelSpec, PyRecoveryModelSpec,
};
use crate::bindings::core::dates::daycount::PyDayCount;
use crate::bindings::core::dates::tenor::PyTenor;
use crate::bindings::core::money::PyMoney;
use crate::bindings::date_utils::{date_to_py, py_to_date};
use crate::bindings::json_bridge::extract_typed_or_serde;
use crate::bindings::json_bridge::serde_to_py;
use crate::bindings::valuations::convert::attributes_from_py;
use crate::bindings::valuations::instruments::structured_credit::{
    PyAssetPool, PyBorrowingBaseRules, PySimulationDiagnostics, PyStructuredCredit,
    PyTrancheCashflows,
};
use crate::errors::{core_to_py, value_error};
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations::instruments::fixed_income::asset_backed_facility::{
    AmortizationEvent, AssetBackedFacility, FacilityProjection, TermOutSpec,
};
use finstack_quant_valuations::instruments::fixed_income::loan_terms::DrawEvent;
use finstack_quant_valuations::instruments::fixed_income::structured_credit::BorrowingBaseRules;
use finstack_quant_valuations::instruments::fixed_income::structured_credit::CreditModelConfig;
use finstack_quant_valuations::instruments::fixed_income::structured_credit::DealFees;

use crate::bindings::core::market_data::context::PyMarketContext;
use finstack_quant_valuations::instruments::fixed_income::asset_backed_facility::AssetBackedFacilityBuilder;

py_typed_instrument!(
    PyAssetBackedFacility("AssetBackedFacility"),
    AssetBackedFacility,
    PyAssetBackedFacilityBuilder("AssetBackedFacilityBuilder"),
    AssetBackedFacilityBuilder,
    module = "finstack_quant.valuations.instruments._asset_backed_facility.facility",
    seed = AssetBackedFacility::builder(),
    example,
);

#[pymethods]
impl PyAssetBackedFacility {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._asset_backed_facility.facility", "AssetBackedFacility.borrowing_base")]
    #[pyo3(text_signature = "($self)")]
    fn borrowing_base<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        let report = self.inner.borrowing_base().map_err(core_to_py)?;
        serde_to_py(py, &report)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._asset_backed_facility.facility", "AssetBackedFacility.synthesized_deal")]
    #[pyo3(text_signature = "($self)")]
    fn synthesized_deal(&self) -> PyResult<PyStructuredCredit> {
        let inner = self.inner.synthesized_deal().map_err(core_to_py)?;
        Ok(PyStructuredCredit { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._asset_backed_facility.facility", "AssetBackedFacility.project")]
    #[pyo3(text_signature = "($self, market, as_of)")]
    fn project(
        &self,
        py: Python<'_>,
        market: PyRef<'_, PyMarketContext>,
        as_of: &Bound<'_, PyAny>,
    ) -> PyResult<PyFacilityProjection> {
        let market = &market.inner;
        let as_of = py_to_date(as_of)?;
        let inner = py
            .detach(|| self.inner.project(market, as_of))
            .map_err(core_to_py)?;
        Ok(PyFacilityProjection { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._asset_backed_facility.facility", "AssetBackedFacility.facility_irr")]
    #[pyo3(text_signature = "($self, market, as_of)")]
    fn facility_irr(
        &self,
        market: PyRef<'_, PyMarketContext>,
        as_of: &Bound<'_, PyAny>,
    ) -> PyResult<f64> {
        let py = market.py();
        let market = &market.inner;
        let as_of = py_to_date(as_of)?;
        py.detach(|| self.inner.facility_irr(market, as_of))
            .map_err(core_to_py)
    }
}

py_getters!(PyAssetBackedFacility("AssetBackedFacility", module = "finstack_quant.valuations.instruments._asset_backed_facility.facility") |s| {
    collateral -> PyAssetPool = PyAssetPool { inner: s.inner.collateral.clone() };

    commitment -> PyMoney = PyMoney::from_inner(s.inner.commitment);

    drawn -> PyMoney = PyMoney::from_inner(s.inner.drawn);

    undrawn -> PyResult<PyMoney> = s.inner.undrawn().map(PyMoney::from_inner).map_err(core_to_py);

    commitment_fee_bp -> PyResult<f64> =
        rust_decimal::prelude::ToPrimitive::to_f64(&s.inner.commitment_fee_bp)
            .ok_or_else(|| value_error("commitment fee is not representable as float"));

    frequency -> PyTenor = PyTenor { inner: s.inner.frequency };

    quote_compounding -> PyCompounding = PyCompounding::from_inner(s.inner.quote_compounding);

    day_count -> PyDayCount = PyDayCount { inner: s.inner.day_count };

    calendar_id -> Option<String> = s.inner.calendar_id.as_ref().map(ToString::to_string);

    liquidation_price_pct -> Option<f64> = s.inner.liquidation_price_pct;

    readvance_to_borrowing_base -> bool = s.inner.readvance_to_borrowing_base;

    residual_capital -> Option<PyMoney> = s.inner.residual_capital.map(PyMoney::from_inner);

    discount_curve_id -> String = s.inner.discount_curve_id.to_string();

    prepayment_spec -> PyPrepaymentModelSpec =
        PyPrepaymentModelSpec { inner: s.inner.credit_model.prepayment_spec.clone() };

    default_spec -> PyDefaultModelSpec =
        PyDefaultModelSpec { inner: s.inner.credit_model.default_spec.clone() };

    recovery_spec -> PyRecoveryModelSpec =
        PyRecoveryModelSpec { inner: s.inner.credit_model.recovery_spec.clone() };

    borrowing_base_rules -> PyBorrowingBaseRules =
        PyBorrowingBaseRules { inner: s.inner.borrowing_base_rules.clone() };

    amortization_events -> Vec<PyAmortizationEvent> = s
        .inner
        .amortization_events
        .iter()
        .cloned()
        .map(|inner| PyAmortizationEvent { inner })
        .collect();

    term_out -> Option<PyTermOutSpec> = s
        .inner
        .term_out
        .map(|inner| PyTermOutSpec { inner });
});

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._asset_backed_facility.facility", "FacilityProjection")]
#[pyclass(
    module = "finstack_quant.valuations.instruments",
    name = "FacilityProjection",
    frozen
)]
#[derive(Clone)]
pub struct PyFacilityProjection {
    pub(crate) inner: FacilityProjection,
}

#[pymethods]
impl PyFacilityProjection {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._asset_backed_facility.facility", "FacilityProjection.commitment_fees")]
    #[getter]
    fn commitment_fees<'py>(&self, py: Python<'py>) -> PyResult<Vec<(Bound<'py, PyAny>, PyMoney)>> {
        crate::bindings::extract::date_money_to_py(py, &self.inner.commitment_fees)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._asset_backed_facility.facility", "FacilityProjection.draws")]
    #[getter]
    fn draws<'py>(&self, py: Python<'py>) -> PyResult<Vec<(Bound<'py, PyAny>, PyMoney)>> {
        crate::bindings::extract::date_money_to_py(py, &self.inner.draws)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._asset_backed_facility.facility", "FacilityProjection.lender_cashflows")]
    #[getter]
    fn lender_cashflows<'py>(
        &self,
        py: Python<'py>,
    ) -> PyResult<Vec<(Bound<'py, PyAny>, PyMoney)>> {
        let flows = self.inner.lender_cashflows().map_err(core_to_py)?;
        crate::bindings::extract::date_money_to_py(py, &flows)
    }

    fn __repr__(&self) -> String {
        format!(
            "FacilityProjection(payments={}, total_interest={}, total_principal={}, commitment_fees={})",
            self.inner.facility.cashflows.len(),
            self.inner.facility.total_interest.amount(),
            self.inner.facility.total_principal.amount(),
            self.inner.commitment_fees.len()
        )
    }
}

crate::bindings::macros::plot_accessor!(
    PyFacilityProjection,
    "FacilityProjection",
    module = "finstack_quant.valuations.instruments._asset_backed_facility.facility"
);

crate::bindings::macros::wire_methods!(
    PyFacilityProjection,
    FacilityProjection,
    "FacilityProjection",
    module = "finstack_quant.valuations.instruments._asset_backed_facility.facility"
);

impl PyFacilityProjection {
    pub(crate) fn to_arrow_table(&self) -> PyResult<crate::bindings::core::table::PyArrowTable> {
        let table = self.inner.to_table().map_err(core_to_py)?;
        crate::bindings::core::table::PyArrowTable::from_envelope(&table)
    }
}

#[pymethods]
impl PyFacilityProjection {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._asset_backed_facility.facility", "FacilityProjection.totals")]
    #[pyo3(text_signature = "($self)")]
    fn totals(&self) -> PyResult<crate::bindings::core::table::PyArrowTable> {
        let table = self.inner.totals().map_err(core_to_py)?;
        crate::bindings::core::table::PyArrowTable::from_envelope(&table)
    }
}

crate::bindings::macros::tabular_methods!(
    PyFacilityProjection,
    "FacilityProjection",
    module = "finstack_quant.valuations.instruments._asset_backed_facility.facility"
);

crate::bindings::macros::py_getters!(PyFacilityProjection("FacilityProjection", module = "finstack_quant.valuations.instruments._asset_backed_facility.facility") |s| {
    facility -> PyTrancheCashflows = PyTrancheCashflows { inner: s.inner.facility.clone() };

    residual -> PyTrancheCashflows = PyTrancheCashflows { inner: s.inner.residual.clone() };

    diagnostics -> PySimulationDiagnostics =
        PySimulationDiagnostics { inner: s.inner.diagnostics.clone() };
});

py_builder_setters!(PyAssetBackedFacilityBuilder("AssetBackedFacilityBuilder", module = "finstack_quant.valuations.instruments._asset_backed_facility.facility") |slf| {
    id(value: &str) {
        let converted = InstrumentId::new(value.to_string());
    } => |b| b.id(converted);
    collateral(value: PyRef<'_, PyAssetPool>) => |b| b.collateral(value.inner.clone());
    borrowing_base_rules(value: &Bound<'_, PyAny>) {
        let rules: BorrowingBaseRules =
            extract_typed_or_serde(value, "borrowing_base_rules", |rules: &PyBorrowingBaseRules| {
                rules.inner.clone()
            })?;
    } => |b| b.borrowing_base_rules(rules);
    commitment(value: &PyMoney) => |b| b.commitment(value.inner);
    drawn(value: &PyMoney) => |b| b.drawn(value.inner);
    rate(value: &Bound<'_, PyAny>) {
        let spec = crate::bindings::valuations::convert::extract_rate_spec(value)?;
    } => |b| b.rate(spec);
    commitment_fee_bp(value: f64) {
        let converted = finstack_quant_core::decimal::f64_to_decimal(value)
            .map_err(|err| crate::errors::value_error(format!("invalid commitment_fee_bp: {err}")))?;
    } => |b| b.commitment_fee_bp(converted);
    closing_date(value: &Bound<'_, PyAny>) {
        let date = py_to_date(value)?;
    } => |b| b.closing_date(date);
    revolving_end(value: &Bound<'_, PyAny>) {
        let date = py_to_date(value)?;
    } => |b| b.revolving_end(date);
    maturity(value: &Bound<'_, PyAny>) {
        let date = py_to_date(value)?;
    } => |b| b.maturity(date);
    frequency(value: &Bound<'_, PyAny>) {
        let tenor = crate::bindings::core::dates::tenor::extract_tenor(value)?;
    } => |b| b.frequency(tenor);
    quote_compounding(value: &Bound<'_, PyAny>) {
        let compounding = extract_compounding(value)?;
    } => |b| b.quote_compounding(compounding);
    day_count(value: &Bound<'_, PyAny>) {
        let day_count = extract_day_count(value)?;
    } => |b| b.day_count(day_count);
    calendar_id(value: &str) {
        let converted = value.to_string();
    } => |b| b.calendar_id(converted.into());
    amortization_events(py: Python<'_>, value: &Bound<'_, PyAny>) {
        let events: Vec<AmortizationEvent> =
            crate::bindings::json_bridge::py_to_serde(py, value, "amortization_events")?;
    } => |b| b.amortization_events(events);
    term_out(py: Python<'_>, value: &Bound<'_, PyAny>) {
        let converted: TermOutSpec = if let Ok(spec) = value.cast::<PyTermOutSpec>() {
            spec.borrow().inner
        } else if value.is_instance_of::<pyo3::types::PyDict>() {
            crate::bindings::json_bridge::py_to_serde(py, value, "term_out")?
        } else {
            PyTermOutSpec::new(value)?.inner
        };
    } => |b| b.term_out(converted);
    fees(py: Python<'_>, value: &Bound<'_, PyAny>) {
        let fees: DealFees = crate::bindings::json_bridge::py_to_serde(py, value, "fees")?;
    } => |b| b.fees(fees);
    draws(py: Python<'_>, value: &Bound<'_, PyAny>) {
        let draws: Vec<DrawEvent> = crate::bindings::json_bridge::py_to_serde(py, value, "draws")?;
    } => |b| b.draws(draws);
    readvance_to_borrowing_base(value: bool) => |b| b.readvance_to_borrowing_base(value);
    residual_capital(value: Option<&PyMoney>) {
        let value = value.map(|money| money.inner);
    } => |b| b.residual_capital_opt(value);
    liquidation_price_pct(value: f64) => |b| b.liquidation_price_pct(value);
    discount_curve_id(value: &str) {
        let converted = CurveId::new(value.to_string());
    } => |b| b.discount_curve_id(converted);
    credit_model(py: Python<'_>, value: &Bound<'_, PyAny>) {
        let model: CreditModelConfig =
            crate::bindings::json_bridge::py_to_serde(py, value, "credit_model")?;
    } => |b| b.credit_model(model);
    prepayment_spec(value: &Bound<'_, PyAny>) {
        let spec =
            extract_typed_or_serde(value, "prepayment_spec", |spec: &PyPrepaymentModelSpec| {
                spec.inner.clone()
            })?;
    } => |b| b.prepayment_spec(spec);
    default_spec(value: &Bound<'_, PyAny>) {
        let spec = extract_typed_or_serde(value, "default_spec", |spec: &PyDefaultModelSpec| {
            spec.inner.clone()
        })?;
    } => |b| b.default_spec(spec);
    recovery_spec(value: &Bound<'_, PyAny>) {
        let spec = extract_typed_or_serde(value, "recovery_spec", |spec: &PyRecoveryModelSpec| {
            spec.inner.clone()
        })?;
    } => |b| b.recovery_spec(spec);
    attributes(value: &Bound<'_, PyAny>) {
        let attributes = attributes_from_py(value)?;
    } => |b| b.attributes(attributes);
});

py_py_getters!(PyAssetBackedFacility("AssetBackedFacility", module = "finstack_quant.valuations.instruments._asset_backed_facility.facility") |s, py, 'py| {
    rate -> PyResult<Bound<'py, PyAny>> = serde_to_py(py, &s.inner.rate);
    closing_date -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.closing_date);
    revolving_end -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.revolving_end);
    effective_revolving_end -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.effective_revolving_end());
    repayment_date -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.repayment_date().map_err(core_to_py)?);
    maturity -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.maturity);
    fees -> PyResult<Option<Bound<'py, PyAny>>> = {
        crate::bindings::json_bridge::opt_serde_to_py(py, s.inner
            .fees
            .as_ref())
    };
    draws -> PyResult<Bound<'py, PyAny>> = serde_to_py(py, &s.inner.draws);
    credit_model -> PyResult<Bound<'py, PyAny>> = serde_to_py(py, &s.inner.credit_model);
});
