//! Spec-type bindings for `finstack_quant_cashflows::builder`.

use crate::bindings::dataframe_utils::{optional_integer, real, reals};
use crate::bindings::extract::{DateMoneyRows, date_money_to_py, extract_dated_flows, tag};
use crate::bindings::macros::{py_getters, py_py_getters, serde_repr, wire_methods};
use crate::bindings::pydoc::pydoc;
use finstack_quant_cashflows::builder::{AmortizationSpec, LevelPaymentResetPolicy, Notional};
use pyo3::prelude::*;

use crate::bindings::core::currency::extract_currency;
use crate::bindings::core::money::{PyMoney, decimal_to_py, extract_exact_decimal};
use crate::bindings::date_utils::{date_to_py, py_to_date};
use crate::bindings::extract::parse_label;
use crate::bindings::repr_support::enum_repr_from_serde as enum_repr;
use crate::errors::core_to_py;

#[doc = pydoc!("finstack_quant.cashflows.builder._specs.amortization", "AmortizationSpec")]
#[pyclass(
    name = "AmortizationSpec",
    module = "finstack_quant.cashflows.builder",
    frozen,
    eq,
    hash
)]
#[derive(Clone, Debug, PartialEq, Hash)]
pub struct PyAmortizationSpec {
    /// Inner amortization rule.
    pub(crate) inner: AmortizationSpec,
}

wire_methods!(
    PyAmortizationSpec,
    AmortizationSpec,
    "AmortizationSpec",
    module = "finstack_quant.cashflows.builder._specs.amortization"
);

fn exact_fraction(value: &Bound<'_, PyAny>) -> PyResult<rust_decimal::Decimal> {
    extract_exact_decimal(
        value,
        "fraction must be a decimal.Decimal, int or decimal string",
    )
}

#[pymethods]
impl PyAmortizationSpec {
    #[classattr]
    const NONE: Self = Self {
        inner: AmortizationSpec::None,
    };

    #[doc = pydoc!("finstack_quant.cashflows.builder._specs.amortization", "AmortizationSpec.linear_to")]
    #[staticmethod]
    #[pyo3(text_signature = "(final_notional)")]
    fn linear_to(final_notional: PyMoney) -> Self {
        Self {
            inner: AmortizationSpec::LinearTo {
                final_notional: final_notional.inner,
            },
        }
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._specs.amortization", "AmortizationSpec.step_remaining")]
    #[staticmethod]
    #[pyo3(text_signature = "(schedule)")]
    fn step_remaining(schedule: DateMoneyRows<'_>) -> PyResult<Self> {
        Ok(Self {
            inner: AmortizationSpec::StepRemaining {
                schedule: extract_dated_flows(schedule)?,
            },
        })
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._specs.amortization", "AmortizationSpec.percent_of_original_per_period")]
    #[staticmethod]
    #[pyo3(text_signature = "(fraction)")]
    fn percent_of_original_per_period(fraction: &Bound<'_, PyAny>) -> PyResult<Self> {
        Ok(Self {
            inner: AmortizationSpec::percent_of_original_per_period(exact_fraction(fraction)?)
                .map_err(core_to_py)?,
        })
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._specs.amortization", "AmortizationSpec.percent_of_remaining_per_period")]
    #[staticmethod]
    #[pyo3(text_signature = "(fraction)")]
    fn percent_of_remaining_per_period(fraction: &Bound<'_, PyAny>) -> PyResult<Self> {
        Ok(Self {
            inner: AmortizationSpec::percent_of_remaining_per_period(exact_fraction(fraction)?)
                .map_err(core_to_py)?,
        })
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._specs.amortization", "AmortizationSpec.linear_between")]
    #[staticmethod]
    #[pyo3(text_signature = "(start, end)")]
    fn linear_between(start: &Bound<'_, PyAny>, end: &Bound<'_, PyAny>) -> PyResult<Self> {
        Ok(Self {
            inner: AmortizationSpec::LinearBetween {
                start: py_to_date(start)?,
                end: py_to_date(end)?,
            },
        })
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._specs.amortization", "AmortizationSpec.custom_principal")]
    #[staticmethod]
    #[pyo3(text_signature = "(items)")]
    fn custom_principal(items: DateMoneyRows<'_>) -> PyResult<Self> {
        Ok(Self {
            inner: AmortizationSpec::CustomPrincipal {
                items: extract_dated_flows(items)?,
            },
        })
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._specs.amortization", "AmortizationSpec.sculpted")]
    #[staticmethod]
    #[pyo3(text_signature = "(items)")]
    fn sculpted(items: DateMoneyRows<'_>) -> PyResult<Self> {
        Ok(Self {
            inner: AmortizationSpec::Sculpted {
                items: extract_dated_flows(items)?,
            },
        })
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._specs.amortization", "AmortizationSpec.level_payment")]
    #[staticmethod]
    #[pyo3(signature = (start=None, end=None, final_notional=None, amortization_periods=None, reset_policy="reamortize_on_reset"))]
    fn level_payment(
        start: Option<&Bound<'_, PyAny>>,
        end: Option<&Bound<'_, PyAny>>,
        final_notional: Option<PyMoney>,
        #[pyo3(from_py_with = optional_integer)] amortization_periods: Option<u32>,
        reset_policy: &str,
    ) -> PyResult<Self> {
        let reset_policy: LevelPaymentResetPolicy = parse_label(reset_policy, "reset_policy")?;
        Ok(Self {
            inner: AmortizationSpec::LevelPayment {
                start: start.map(py_to_date).transpose()?,
                end: end.map(py_to_date).transpose()?,
                final_notional: final_notional.map(|m| m.inner),
                amortization_periods,
                reset_policy,
            },
        })
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._specs.amortization", "AmortizationSpec.weighted_schedule")]
    #[staticmethod]
    #[pyo3(signature = (weights, start=None, end=None, final_notional=None))]
    fn weighted_schedule(
        #[pyo3(from_py_with = reals)] weights: Vec<f64>,
        start: Option<&Bound<'_, PyAny>>,
        end: Option<&Bound<'_, PyAny>>,
        final_notional: Option<PyMoney>,
    ) -> PyResult<Self> {
        Ok(Self {
            inner: AmortizationSpec::WeightedSchedule {
                start: start.map(py_to_date).transpose()?,
                end: end.map(py_to_date).transpose()?,
                weights,
                final_notional: final_notional.map(|m| m.inner),
            },
        })
    }
}

serde_repr!(PyAmortizationSpec, "AmortizationSpec", enum_fields);

py_py_getters!(PyAmortizationSpec("AmortizationSpec", module = "finstack_quant.cashflows.builder._specs.amortization") |s, py, 'py| {
    fraction -> PyResult<Option<Bound<'py, PyAny>>> = match s.inner {
        AmortizationSpec::PercentOfOriginalPerPeriod { fraction }
        | AmortizationSpec::PercentOfRemainingPerPeriod { fraction } => decimal_to_py(py, fraction).map(Some),
        _ => Ok(None),
    };
    schedule -> PyResult<Option<DateMoneyRows<'py>>> = match &s.inner {
        AmortizationSpec::StepRemaining { schedule } => date_money_to_py(py, schedule).map(Some),
        _ => Ok(None),
    };
    window -> PyResult<Option<(Bound<'py, PyAny>, Bound<'py, PyAny>)>> = match s.inner {
        AmortizationSpec::LinearBetween { start, end } => {
            Ok(Some((date_to_py(py, start)?, date_to_py(py, end)?)))
        }
        _ => Ok(None),
    };
    items -> PyResult<Option<DateMoneyRows<'py>>> = match &s.inner {
        AmortizationSpec::CustomPrincipal { items }
        | AmortizationSpec::Sculpted { items } => date_money_to_py(py, items).map(Some),
        _ => Ok(None),
    };
});

py_getters!(PyAmortizationSpec("AmortizationSpec", module = "finstack_quant.cashflows.builder._specs.amortization") |s| {
    kind -> PyResult<String> = tag(&s.inner);

    final_notional -> Option<PyMoney> = match &s.inner {
        AmortizationSpec::LinearTo { final_notional } => Some(PyMoney::from_inner(*final_notional)),
        AmortizationSpec::LevelPayment { final_notional, .. }
        | AmortizationSpec::WeightedSchedule { final_notional, .. } => {
            final_notional.map(PyMoney::from_inner)
        }
        _ => None,
    };

    amortization_periods -> Option<u32> = match s.inner {
        AmortizationSpec::LevelPayment { amortization_periods, .. } => amortization_periods,
        _ => None,
    };

    reset_policy -> PyResult<Option<String>> = match s.inner {
        AmortizationSpec::LevelPayment { reset_policy, .. } => {
            crate::bindings::extract::label(&reset_policy).map(Some)
        }
        _ => Ok(None),
    };

    weights -> Option<Vec<f64>> = match &s.inner {
        AmortizationSpec::WeightedSchedule { weights, .. } => Some(weights.clone()),
        _ => None,
    };
});

#[doc = pydoc!("finstack_quant.cashflows.builder._specs.amortization", "Notional")]
#[pyclass(name = "Notional", module = "finstack_quant.cashflows.builder", frozen)]
#[derive(Clone, Debug)]
pub struct PyNotional {
    /// Inner notional with amortization rule.
    pub(crate) inner: Notional,
}

impl PyNotional {
    /// Build from an existing Rust [`Notional`].
    pub(crate) fn from_inner(inner: Notional) -> Self {
        Self { inner }
    }
}

wire_methods!(
    PyNotional,
    Notional,
    "Notional",
    module = "finstack_quant.cashflows.builder._specs.amortization"
);

#[pymethods]
impl PyNotional {
    #[doc = pydoc!("finstack_quant.cashflows.builder._specs.amortization", "Notional.__init__")]
    #[new]
    #[pyo3(signature = (initial, amort=None), text_signature = "(initial, amort=None)")]
    fn new(initial: PyMoney, amort: Option<PyRef<'_, PyAmortizationSpec>>) -> PyResult<Self> {
        Notional::new(
            initial.inner,
            amort.map(|a| a.inner.clone()).unwrap_or_default(),
        )
        .map(Self::from_inner)
        .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._specs.amortization", "Notional.par")]
    #[staticmethod]
    #[pyo3(text_signature = "(amount, currency)")]
    fn par(
        #[pyo3(from_py_with = real)] amount: f64,
        currency: &Bound<'_, PyAny>,
    ) -> PyResult<Self> {
        Notional::par(amount, extract_currency(currency)?)
            .map(Self::from_inner)
            .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._specs.amortization", "Notional.currency")]
    #[pyo3(text_signature = "($self)")]
    fn currency(&self) -> String {
        self.inner.currency().to_string()
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._specs.amortization", "Notional.validate")]
    #[pyo3(text_signature = "($self)")]
    fn validate(&self) -> PyResult<()> {
        self.inner.validate().map_err(core_to_py)
    }

    fn __repr__(&self) -> String {
        format!(
            "Notional(initial={} {}, amort={})",
            self.inner.initial.amount(),
            self.inner.initial.currency(),
            enum_repr("AmortizationSpec", &self.inner.amort)
        )
    }
}

py_getters!(PyNotional("Notional", module = "finstack_quant.cashflows.builder._specs.amortization") |s| {
    initial -> PyMoney = PyMoney::from_inner(s.inner.initial);

    amort -> PyAmortizationSpec = PyAmortizationSpec {
        inner: s.inner.amort.clone(),
    };
});
