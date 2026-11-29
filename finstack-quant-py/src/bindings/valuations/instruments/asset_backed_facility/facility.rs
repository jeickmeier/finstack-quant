//! `AssetBackedFacility`, `AssetBackedFacilityBuilder` and `FacilityProjection`.

use super::super::macros::py_py_getters;
use super::super::macros::{py_builder_setters, py_instrument_getters, py_typed_instrument};
use crate::bindings::core::dates::daycount::extract_day_count;
use pyo3::prelude::*;

use crate::bindings::cashflows::builder::specs::{
    PyDefaultModelSpec, PyPrepaymentModelSpec, PyRecoveryModelSpec,
};
use crate::bindings::core::dates::daycount::PyDayCount;
use crate::bindings::core::dates::tenor::PyTenor;
use crate::bindings::core::money::PyMoney;
use crate::bindings::date_utils::{date_to_py, py_to_date};
use crate::bindings::json_bridge::serde_to_py;
use crate::bindings::module_utils::extract_typed_or_serde;
use crate::bindings::valuations::convert::{attributes_from_py, money_from_py};
use crate::bindings::valuations::instruments::structured_credit::{
    PyAssetPool, PySimulationDiagnostics, PyStructuredCredit, PyTrancheCashflows,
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
    AssetBackedFacility,
    module = "finstack_quant.valuations.instruments._asset_backed_facility.facility",
    seed = AssetBackedFacility::builder(),
);

#[pymethods]
impl PyAssetBackedFacility {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._asset_backed_facility.facility", "AssetBackedFacility.example")]
    #[staticmethod]
    #[pyo3(text_signature = "()")]
    fn example() -> PyResult<Self> {
        AssetBackedFacility::example()
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }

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
        let market = market.inner.clone();
        let as_of = py_to_date(as_of)?;
        let facility = self.inner.clone();
        let inner = py
            .detach(move || facility.project(&market, as_of))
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

py_instrument_getters!(PyAssetBackedFacility("AssetBackedFacility", module = "finstack_quant.valuations.instruments._asset_backed_facility.facility") |s| {
    collateral -> PyAssetPool = PyAssetPool { inner: s.inner.collateral.clone() };

    commitment -> PyMoney = PyMoney::from_inner(s.inner.commitment);

    drawn -> PyMoney = PyMoney::from_inner(s.inner.drawn);

    undrawn -> PyResult<PyMoney> = s.inner.undrawn().map(PyMoney::from_inner).map_err(core_to_py);

    commitment_fee_bp -> PyResult<f64> =
        rust_decimal::prelude::ToPrimitive::to_f64(&s.inner.commitment_fee_bp)
            .ok_or_else(|| value_error("commitment fee is not representable as float"));

    frequency -> PyTenor = PyTenor { inner: s.inner.frequency };

    quote_compounding -> String = s.inner.quote_compounding.to_string();

    day_count -> PyDayCount = PyDayCount { inner: s.inner.day_count };

    calendar_id -> Option<String> = s.inner.calendar_id.as_ref().map(ToString::to_string);

    liquidation_price_pct -> Option<f64> = s.inner.liquidation_price_pct;

    readvance_to_borrowing_base -> bool = s.inner.readvance_to_borrowing_base;

    discount_curve_id -> String = s.inner.discount_curve_id.to_string();

    prepayment_spec -> PyPrepaymentModelSpec =
        PyPrepaymentModelSpec { inner: s.inner.credit_model.prepayment_spec.clone() };

    default_spec -> PyDefaultModelSpec =
        PyDefaultModelSpec { inner: s.inner.credit_model.default_spec.clone() };

    recovery_spec -> PyRecoveryModelSpec =
        PyRecoveryModelSpec { inner: s.inner.credit_model.recovery_spec.clone() };
});

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._asset_backed_facility.facility", "FacilityProjection")]
#[pyclass(
    module = "finstack_quant.valuations.instruments",
    name = "FacilityProjection",
    frozen,
    skip_from_py_object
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
        self.inner
            .commitment_fees
            .iter()
            .map(|(date, amount)| Ok((date_to_py(py, *date)?, PyMoney::from_inner(*amount))))
            .collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._asset_backed_facility.facility", "FacilityProjection.draws")]
    #[getter]
    fn draws<'py>(&self, py: Python<'py>) -> PyResult<Vec<(Bound<'py, PyAny>, PyMoney)>> {
        self.inner
            .draws
            .iter()
            .map(|(date, amount)| Ok((date_to_py(py, *date)?, PyMoney::from_inner(*amount))))
            .collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._asset_backed_facility.facility", "FacilityProjection.lender_cashflows")]
    #[getter]
    fn lender_cashflows<'py>(
        &self,
        py: Python<'py>,
    ) -> PyResult<Vec<(Bound<'py, PyAny>, PyMoney)>> {
        self.inner
            .lender_cashflows()
            .map_err(core_to_py)?
            .into_iter()
            .map(|(date, amount)| Ok((date_to_py(py, date)?, PyMoney::from_inner(amount))))
            .collect()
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

crate::bindings::macros::wire_methods!(
    PyFacilityProjection,
    FacilityProjection,
    "FacilityProjection",
    module = "finstack_quant.valuations.instruments._asset_backed_facility.facility",
    to_dict
);

impl PyFacilityProjection {
    pub(crate) fn to_arrow_table(&self) -> PyResult<crate::bindings::core::table::PyArrowTable> {
        let table = self.inner.to_table().map_err(core_to_py)?;
        crate::bindings::core::table::PyArrowTable::from_envelope(&table)
    }
}

crate::bindings::macros::tabular_methods!(
    PyFacilityProjection,
    "FacilityProjection",
    module = "finstack_quant.valuations.instruments._asset_backed_facility.facility"
);

crate::bindings::macros::py_getters!(PyFacilityProjection |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._asset_backed_facility.facility", "FacilityProjection.facility")]
    facility -> PyTrancheCashflows = PyTrancheCashflows { inner: s.inner.facility.clone() };

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._asset_backed_facility.facility", "FacilityProjection.residual")]
    residual -> PyTrancheCashflows = PyTrancheCashflows { inner: s.inner.residual.clone() };

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._asset_backed_facility.facility", "FacilityProjection.diagnostics")]
    diagnostics -> PySimulationDiagnostics =
        PySimulationDiagnostics { inner: s.inner.diagnostics.clone() };
});

py_builder_setters!(PyAssetBackedFacilityBuilder("AssetBackedFacilityBuilder", module = "finstack_quant.valuations.instruments._asset_backed_facility.facility") |slf| {
    #[pyo3(text_signature = "($self, value)")]
    id(value: &str) {
        let converted = InstrumentId::new(value.to_string());
    } => |b| b.id(converted);
    #[pyo3(text_signature = "($self, value)")]
    collateral(value: PyRef<'_, PyAssetPool>) => |b| b.collateral(value.inner.clone());
    #[pyo3(text_signature = "($self, value)")]
    borrowing_base_rules(py: Python<'_>, value: &Bound<'_, PyAny>) {
        let rules: BorrowingBaseRules =
            crate::bindings::module_utils::py_to_serde(py, value, "borrowing_base_rules")?;
    } => |b| b.borrowing_base_rules(rules);
    #[pyo3(text_signature = "($self, value)")]
    commitment(value: &Bound<'_, PyAny>) {
        let money = money_from_py(value, "commitment")?;
    } => |b| b.commitment(money);
    #[pyo3(text_signature = "($self, value)")]
    drawn(value: &Bound<'_, PyAny>) {
        let money = money_from_py(value, "drawn")?;
    } => |b| b.drawn(money);
    #[pyo3(text_signature = "($self, value)")]
    rate(value: &Bound<'_, PyAny>) {
        let spec = crate::bindings::valuations::convert::extract_rate_spec(value)?;
    } => |b| b.rate(spec);
    #[pyo3(text_signature = "($self, value)")]
    commitment_fee_bp(value: f64) {
        let converted =
            crate::bindings::valuations::convert::decimal_from_f64(value, "commitment_fee_bp")?;
    } => |b| b.commitment_fee_bp(converted);
    #[pyo3(text_signature = "($self, value)")]
    closing_date(value: &Bound<'_, PyAny>) {
        let date = py_to_date(value)?;
    } => |b| b.closing_date(date);
    #[pyo3(text_signature = "($self, value)")]
    revolving_end(value: &Bound<'_, PyAny>) {
        let date = py_to_date(value)?;
    } => |b| b.revolving_end(date);
    #[pyo3(text_signature = "($self, value)")]
    maturity(value: &Bound<'_, PyAny>) {
        let date = py_to_date(value)?;
    } => |b| b.maturity(date);
    #[pyo3(text_signature = "($self, value)")]
    frequency(value: &Bound<'_, PyAny>) {
        let tenor = crate::bindings::core::dates::tenor::extract_tenor(value)?;
    } => |b| b.frequency(tenor);
    #[pyo3(text_signature = "($self, value)")]
    quote_compounding(value: &str) {
        let compounding: finstack_quant_core::math::Compounding =
            value.parse().map_err(core_to_py)?;
    } => |b| b.quote_compounding(compounding);
    #[pyo3(text_signature = "($self, value)")]
    day_count(value: &Bound<'_, PyAny>) {
        let day_count = extract_day_count(value)?;
    } => |b| b.day_count(day_count);
    #[pyo3(text_signature = "($self, value)")]
    calendar_id(value: &str) {
        let converted = value.to_string();
    } => |b| b.calendar_id(converted.into());
    #[pyo3(text_signature = "($self, value)")]
    amortization_events(py: Python<'_>, value: &Bound<'_, PyAny>) {
        let events: Vec<AmortizationEvent> =
            crate::bindings::module_utils::py_to_serde(py, value, "amortization_events")?;
    } => |b| b.amortization_events(events);
    #[pyo3(text_signature = "($self, value)")]
    term_out(py: Python<'_>, value: &Bound<'_, PyAny>) {
        use super::facility_terms::PyTermOutSpec;
        let converted: TermOutSpec = if let Ok(spec) = value.cast::<PyTermOutSpec>() {
            spec.borrow().inner
        } else if value.is_instance_of::<pyo3::types::PyDict>() {
            crate::bindings::module_utils::py_to_serde(py, value, "term_out")?
        } else {
            PyTermOutSpec::new(value)?.inner
        };
    } => |b| b.term_out(converted);
    #[pyo3(text_signature = "($self, value)")]
    fees(py: Python<'_>, value: &Bound<'_, PyAny>) {
        let fees: DealFees = crate::bindings::module_utils::py_to_serde(py, value, "fees")?;
    } => |b| b.fees(fees);
    #[pyo3(text_signature = "($self, value)")]
    draws(py: Python<'_>, value: &Bound<'_, PyAny>) {
        let draws: Vec<DrawEvent> = crate::bindings::module_utils::py_to_serde(py, value, "draws")?;
    } => |b| b.draws(draws);
    #[pyo3(text_signature = "($self, value)")]
    readvance_to_borrowing_base(value: bool) => |b| b.readvance_to_borrowing_base(value);
    #[pyo3(text_signature = "($self, value)")]
    liquidation_price_pct(value: f64) {
        let converted = value;
    } => |b| b.liquidation_price_pct(converted);
    #[pyo3(text_signature = "($self, value)")]
    discount_curve_id(value: &str) {
        let converted = CurveId::new(value.to_string());
    } => |b| b.discount_curve_id(converted);
    #[pyo3(text_signature = "($self, value)")]
    credit_model(py: Python<'_>, value: &Bound<'_, PyAny>) {
        let model: CreditModelConfig =
            crate::bindings::module_utils::py_to_serde(py, value, "credit_model")?;
    } => |b| b.credit_model(model);
    #[pyo3(text_signature = "($self, value)")]
    prepayment_spec(value: &Bound<'_, PyAny>) {
        let spec =
            extract_typed_or_serde(value, "prepayment_spec", |spec: &PyPrepaymentModelSpec| {
                spec.inner.clone()
            })?;
    } => |b| b.prepayment_spec(spec);
    #[pyo3(text_signature = "($self, value)")]
    default_spec(value: &Bound<'_, PyAny>) {
        let spec = extract_typed_or_serde(value, "default_spec", |spec: &PyDefaultModelSpec| {
            spec.inner.clone()
        })?;
    } => |b| b.default_spec(spec);
    #[pyo3(text_signature = "($self, value)")]
    recovery_spec(value: &Bound<'_, PyAny>) {
        let spec = extract_typed_or_serde(value, "recovery_spec", |spec: &PyRecoveryModelSpec| {
            spec.inner.clone()
        })?;
    } => |b| b.recovery_spec(spec);
    #[pyo3(text_signature = "($self, value)")]
    attributes(value: &Bound<'_, PyAny>) {
        let attributes = attributes_from_py(value)?;
    } => |b| b.attributes(attributes);
});

py_py_getters!(PyAssetBackedFacility("AssetBackedFacility", module = "finstack_quant.valuations.instruments._asset_backed_facility.facility") |s, py, 'py| {
    borrowing_base_rules -> PyResult<Bound<'py, PyAny>> = serde_to_py(py, &s.inner.borrowing_base_rules);
    rate -> PyResult<Bound<'py, PyAny>> = serde_to_py(py, &s.inner.rate);
    closing_date -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.closing_date);
    revolving_end -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.revolving_end);
    effective_revolving_end -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.effective_revolving_end());
    repayment_date -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.repayment_date().map_err(core_to_py)?);
    maturity -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.maturity);
    amortization_events -> PyResult<Bound<'py, PyAny>> = serde_to_py(py, &s.inner.amortization_events);
    term_out -> PyResult<Option<Bound<'py, PyAny>>> = {
        s.inner
            .term_out
            .as_ref()
            .map(|spec| serde_to_py(py, spec))
            .transpose()
    };
    fees -> PyResult<Option<Bound<'py, PyAny>>> = {
        s.inner
            .fees
            .as_ref()
            .map(|fees| serde_to_py(py, fees))
            .transpose()
    };
    draws -> PyResult<Bound<'py, PyAny>> = serde_to_py(py, &s.inner.draws);
    credit_model -> PyResult<Bound<'py, PyAny>> = serde_to_py(py, &s.inner.credit_model);
});
