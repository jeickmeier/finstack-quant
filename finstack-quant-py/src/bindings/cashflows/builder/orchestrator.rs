//! Python bindings for `CashFlowBuilder`.

use crate::bindings::pydoc::pydoc;
use finstack_quant_cashflows::builder::CashFlowBuilder;
use pyo3::prelude::*;

use crate::bindings::core::money::PyMoney;
use crate::bindings::date_utils::py_to_date;
use crate::bindings::json_bridge::py_to_serde;
use crate::errors::core_to_py;

use super::schedule::PyCashFlowSchedule;
use super::specs::{
    PyAmortizationSpec, PyCouponType, PyFeeSpec, PyFixedCouponSpec, PyFloatingCouponSpec,
    PyPrincipalExchange, PyStepUpCouponSpec,
};
use crate::bindings::core::market_data::context::PyMarketContext;
use crate::bindings::extract::date_decimal_pairs;

#[doc = pydoc!("finstack_quant.cashflows.builder._orchestrator", "CashFlowBuilder")]
#[pyclass(name = "CashFlowBuilder", module = "finstack_quant.cashflows.builder")]
#[derive(Clone, Debug)]
pub struct PyCashFlowBuilder {
    /// Inner fluent builder.
    pub(crate) inner: CashFlowBuilder,
}

#[pymethods]
impl PyCashFlowBuilder {
    #[doc = pydoc!("finstack_quant.cashflows.builder._orchestrator", "CashFlowBuilder.principal")]
    #[pyo3(text_signature = "($self, initial, opening_date, issue_date, maturity)")]
    fn principal<'py>(
        mut slf: PyRefMut<'py, Self>,
        initial: PyMoney,
        opening_date: &Bound<'py, PyAny>,
        issue_date: &Bound<'py, PyAny>,
        maturity: &Bound<'py, PyAny>,
    ) -> PyResult<PyRefMut<'py, Self>> {
        let issue = py_to_date(issue_date)?;
        let maturity = py_to_date(maturity)?;
        slf.inner
            .principal(initial.inner, py_to_date(opening_date)?, issue, maturity)
            .map_err(core_to_py)?;
        Ok(slf)
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._orchestrator", "CashFlowBuilder.principal_exchange")]
    #[pyo3(text_signature = "($self, exchange)")]
    fn principal_exchange<'py>(
        mut slf: PyRefMut<'py, Self>,
        exchange: PyRef<'py, PyPrincipalExchange>,
    ) -> PyResult<PyRefMut<'py, Self>> {
        slf.inner
            .principal_exchange(exchange.inner)
            .map_err(core_to_py)?;
        Ok(slf)
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._orchestrator", "CashFlowBuilder.amortization")]
    #[pyo3(text_signature = "($self, spec)")]
    fn amortization<'py>(
        mut slf: PyRefMut<'py, Self>,
        spec: PyRef<'py, PyAmortizationSpec>,
    ) -> PyResult<PyRefMut<'py, Self>> {
        let inner_spec = spec.inner.clone();
        slf.inner.amortization(inner_spec).map_err(core_to_py)?;
        Ok(slf)
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._orchestrator", "CashFlowBuilder.prepayment_application_order")]
    #[pyo3(text_signature = "($self, order)")]
    fn prepayment_application_order<'py>(
        mut slf: PyRefMut<'py, Self>,
        order: &str,
    ) -> PyResult<PyRefMut<'py, Self>> {
        let parsed: finstack_quant_cashflows::builder::PrepaymentApplicationOrder =
            crate::bindings::extract::parse_label(order, "order")?;
        slf.inner
            .prepayment_application_order(parsed)
            .map_err(core_to_py)?;
        Ok(slf)
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._orchestrator", "CashFlowBuilder.add_principal_event")]
    fn add_principal_event<'py>(
        mut slf: PyRefMut<'py, Self>,
        spec: &Bound<'py, PyAny>,
    ) -> PyResult<PyRefMut<'py, Self>> {
        let spec = py_to_serde(spec.py(), spec, "PrincipalEventSpec")?;
        slf.inner.add_principal_event(spec).map_err(core_to_py)?;
        Ok(slf)
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._orchestrator", "CashFlowBuilder.fixed_cf")]
    #[pyo3(text_signature = "($self, spec)")]
    fn fixed_cf<'py>(
        mut slf: PyRefMut<'py, Self>,
        spec: PyRef<'py, PyFixedCouponSpec>,
    ) -> PyResult<PyRefMut<'py, Self>> {
        let inner_spec = spec.inner.clone();
        slf.inner.fixed_cf(inner_spec).map_err(core_to_py)?;
        Ok(slf)
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._orchestrator", "CashFlowBuilder.floating_cf")]
    #[pyo3(text_signature = "($self, spec)")]
    fn floating_cf<'py>(
        mut slf: PyRefMut<'py, Self>,
        spec: PyRef<'py, PyFloatingCouponSpec>,
    ) -> PyResult<PyRefMut<'py, Self>> {
        let inner_spec = spec.inner.clone();
        slf.inner.floating_cf(inner_spec).map_err(core_to_py)?;
        Ok(slf)
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._orchestrator", "CashFlowBuilder.step_up_cf")]
    #[pyo3(text_signature = "($self, spec)")]
    fn step_up_cf<'py>(
        mut slf: PyRefMut<'py, Self>,
        spec: PyRef<'py, PyStepUpCouponSpec>,
    ) -> PyResult<PyRefMut<'py, Self>> {
        let inner_spec = spec.inner.clone();
        slf.inner.step_up_cf(inner_spec).map_err(core_to_py)?;
        Ok(slf)
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._orchestrator", "CashFlowBuilder.fee")]
    #[pyo3(text_signature = "($self, spec)")]
    fn fee<'py>(
        mut slf: PyRefMut<'py, Self>,
        spec: PyRef<'py, PyFeeSpec>,
    ) -> PyResult<PyRefMut<'py, Self>> {
        let inner_spec = spec.inner.clone();
        slf.inner.fee(inner_spec).map_err(core_to_py)?;
        Ok(slf)
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._orchestrator", "CashFlowBuilder.add_fixed_window")]
    #[pyo3(text_signature = "($self, start, end, spec)")]
    fn add_fixed_window<'py>(
        mut slf: PyRefMut<'py, Self>,
        start: &Bound<'py, PyAny>,
        end: &Bound<'py, PyAny>,
        spec: PyRef<'py, PyFixedCouponSpec>,
    ) -> PyResult<PyRefMut<'py, Self>> {
        let (start, end) = (py_to_date(start)?, py_to_date(end)?);
        let inner_spec = spec.inner.clone();
        slf.inner
            .add_fixed_window(start, end, inner_spec)
            .map_err(core_to_py)?;
        Ok(slf)
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._orchestrator", "CashFlowBuilder.add_floating_window")]
    #[pyo3(text_signature = "($self, start, end, spec)")]
    fn add_floating_window<'py>(
        mut slf: PyRefMut<'py, Self>,
        start: &Bound<'py, PyAny>,
        end: &Bound<'py, PyAny>,
        spec: PyRef<'py, PyFloatingCouponSpec>,
    ) -> PyResult<PyRefMut<'py, Self>> {
        let (start, end) = (py_to_date(start)?, py_to_date(end)?);
        let inner_spec = spec.inner.clone();
        slf.inner
            .add_floating_window(start, end, inner_spec)
            .map_err(core_to_py)?;
        Ok(slf)
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._orchestrator", "CashFlowBuilder.add_payment_window")]
    #[pyo3(text_signature = "($self, start, end, split)")]
    fn add_payment_window<'py>(
        mut slf: PyRefMut<'py, Self>,
        start: &Bound<'py, PyAny>,
        end: &Bound<'py, PyAny>,
        split: PyRef<'py, PyCouponType>,
    ) -> PyResult<PyRefMut<'py, Self>> {
        let (start, end) = (py_to_date(start)?, py_to_date(end)?);
        let split = split.inner;
        slf.inner
            .add_payment_window(start, end, split)
            .map_err(core_to_py)?;
        Ok(slf)
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._orchestrator", "CashFlowBuilder.payment_splits_until")]
    #[pyo3(text_signature = "($self, steps)")]
    fn payment_splits_until<'py>(
        mut slf: PyRefMut<'py, Self>,
        steps: Vec<(Bound<'py, PyAny>, PyRef<'py, PyCouponType>)>,
    ) -> PyResult<PyRefMut<'py, Self>> {
        let steps: Vec<(finstack_quant_core::dates::Date, _)> = steps
            .iter()
            .map(|(d, ct)| Ok((py_to_date(d)?, ct.inner)))
            .collect::<PyResult<_>>()?;
        slf.inner.payment_splits_until(&steps).map_err(core_to_py)?;
        Ok(slf)
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._orchestrator", "CashFlowBuilder.fixed_to_float")]
    #[pyo3(text_signature = "($self, switch, fixed, floating)")]
    fn fixed_to_float<'py>(
        mut slf: PyRefMut<'py, Self>,
        switch: &Bound<'py, PyAny>,
        fixed: PyRef<'py, PyFixedCouponSpec>,
        floating: PyRef<'py, PyFloatingCouponSpec>,
    ) -> PyResult<PyRefMut<'py, Self>> {
        let switch = py_to_date(switch)?;
        slf.inner
            .fixed_to_float(switch, fixed.inner.clone(), floating.inner.clone())
            .map_err(core_to_py)?;
        Ok(slf)
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._orchestrator", "CashFlowBuilder.float_margin_steps")]
    #[pyo3(text_signature = "($self, steps, base_spec)")]
    fn float_margin_steps<'py>(
        mut slf: PyRefMut<'py, Self>,
        steps: Vec<(Bound<'py, PyAny>, Bound<'py, PyAny>)>,
        base_spec: PyRef<'py, PyFloatingCouponSpec>,
    ) -> PyResult<PyRefMut<'py, Self>> {
        let steps = date_decimal_pairs(steps)?;
        slf.inner
            .float_margin_steps(&steps, base_spec.inner.clone())
            .map_err(core_to_py)?;
        Ok(slf)
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._orchestrator", "CashFlowBuilder.build")]
    #[pyo3(signature = (market=None, as_of=None))]
    fn build(
        &self,
        py: Python<'_>,
        market: Option<PyRef<'_, PyMarketContext>>,
        as_of: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<PyCashFlowSchedule> {
        let market = market.map(|market| market.inner.clone());
        let as_of = as_of.map(py_to_date).transpose()?;
        let builder = self.inner.clone();
        py.detach(move || builder.build(market.as_ref(), as_of))
            .map(PyCashFlowSchedule::from_inner)
            .map_err(core_to_py)
    }

    fn __repr__(&self) -> String {
        self.inner.to_string()
    }
}
