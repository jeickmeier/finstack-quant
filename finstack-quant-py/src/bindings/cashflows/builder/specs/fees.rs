//! Spec-type bindings for `finstack_quant_cashflows::builder`.

use crate::bindings::macros::{label_enum, py_getters, py_py_getters, serde_repr, wire_methods};
use crate::bindings::pydoc::pydoc;
use finstack_quant_cashflows::builder::{FeeAccrualBasis, FeeBase, FeeSpec};
use pyo3::prelude::*;

use crate::bindings::core::dates::calendar::PyBusinessDayConvention;
use crate::bindings::core::dates::daycount::PyDayCount;
use crate::bindings::core::dates::schedule::PyStubKind;
use crate::bindings::core::dates::tenor::PyTenor;
use crate::bindings::core::money::{PyMoney, decimal_to_py};
use crate::bindings::date_utils::{date_to_py, py_to_date};
use crate::bindings::extract::{decimal_bps_from_any, normalize_decimal_fields, tag};

#[doc = pydoc!("finstack_quant.cashflows.builder._specs.fees", "FeeAccrualBasis")]
#[pyclass(
    name = "FeeAccrualBasis",
    module = "finstack_quant.cashflows.builder",
    frozen,
    eq,
    hash,
    skip_from_py_object
)]
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PyFeeAccrualBasis {
    /// Inner fee accrual basis.
    pub(crate) inner: FeeAccrualBasis,
}

label_enum!(
    PyFeeAccrualBasis,
    FeeAccrualBasis,
    "FeeAccrualBasis",
    module = "finstack_quant.cashflows.builder._specs.fees",
    serde_label,
    {
        POINT_IN_TIME => PointInTime,
        TIME_WEIGHTED_AVERAGE => TimeWeightedAverage,
    }
);

#[doc = pydoc!("finstack_quant.cashflows.builder._specs.fees", "FeeBase")]
#[pyclass(
    name = "FeeBase",
    module = "finstack_quant.cashflows.builder",
    frozen,
    skip_from_py_object
)]
#[derive(Clone, Debug)]
pub struct PyFeeBase {
    /// Inner fee base.
    pub(crate) inner: FeeBase,
}

wire_methods!(
    PyFeeBase,
    FeeBase,
    "FeeBase",
    module = "finstack_quant.cashflows.builder._specs.fees"
);

#[pymethods]
impl PyFeeBase {
    #[classattr]
    const DRAWN: Self = Self {
        inner: FeeBase::Drawn,
    };

    #[doc = pydoc!("finstack_quant.cashflows.builder._specs.fees", "FeeBase.undrawn")]
    #[staticmethod]
    #[pyo3(text_signature = "(commitment)")]
    fn undrawn(commitment: PyMoney) -> Self {
        Self {
            inner: FeeBase::Undrawn {
                commitment: commitment.inner,
            },
        }
    }
}

serde_repr!(PyFeeBase, "FeeBase", enum_fields);

py_getters!(PyFeeBase("FeeBase", module = "finstack_quant.cashflows.builder._specs.fees") |s| {
    kind -> PyResult<String> = tag(&s.inner);

    commitment -> Option<PyMoney> = match s.inner {
        FeeBase::Undrawn { commitment } => Some(PyMoney::from_inner(commitment)),
        FeeBase::Drawn => None,
    };
});

#[doc = pydoc!("finstack_quant.cashflows.builder._specs.fees", "FeeSpec")]
#[pyclass(
    name = "FeeSpec",
    module = "finstack_quant.cashflows.builder",
    frozen,
    skip_from_py_object
)]
#[derive(Clone, Debug)]
pub struct PyFeeSpec {
    /// Inner fee specification.
    pub(crate) inner: FeeSpec,
}

wire_methods!(
    PyFeeSpec,
    FeeSpec,
    "FeeSpec",
    module = "finstack_quant.cashflows.builder._specs.fees"
);

#[pymethods]
impl PyFeeSpec {
    #[doc = pydoc!("finstack_quant.cashflows.builder._specs.fees", "FeeSpec.fixed")]
    #[staticmethod]
    #[pyo3(text_signature = "(date, amount)")]
    fn fixed(date: &Bound<'_, PyAny>, amount: PyMoney) -> PyResult<Self> {
        Ok(Self {
            inner: FeeSpec::Fixed {
                date: py_to_date(date)?,
                amount: amount.inner,
            },
        })
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._specs.fees", "FeeSpec.periodic_bp")]
    #[staticmethod]
    #[pyo3(
        signature = (**fields),
        text_signature = "(*, base, bp, frequency, day_count, calendar_id, business_day_convention, stub='short_front', accrual_basis='point_in_time')"
    )]
    fn periodic_bp(
        py: Python<'_>,
        fields: Option<&Bound<'_, pyo3::types::PyDict>>,
    ) -> PyResult<Self> {
        // The fields are the `periodic_bp` variant of the externally tagged `FeeSpec`.
        let variant = pyo3::types::PyDict::new(py);
        let fields = normalize_decimal_fields(py, fields, &[("bp", decimal_bps_from_any)])?;
        variant.set_item("periodic_bp", fields)?;
        let inner: FeeSpec =
            crate::bindings::json_bridge::py_to_serde(py, variant.as_any(), "FeeSpec.periodic_bp")?;
        Ok(Self { inner })
    }
}

serde_repr!(PyFeeSpec, "FeeSpec", enum_fields);

py_py_getters!(PyFeeSpec("FeeSpec", module = "finstack_quant.cashflows.builder._specs.fees") |s, py, 'py| {
    date -> PyResult<Option<Bound<'py, PyAny>>> = match s.inner {
        FeeSpec::Fixed { date, .. } => date_to_py(py, date).map(Some),
        FeeSpec::PeriodicBp { .. } => Ok(None),
    };
    bp -> PyResult<Option<Bound<'py, PyAny>>> = match s.inner {
        FeeSpec::PeriodicBp { bp, .. } => decimal_to_py(py, bp).map(Some),
        FeeSpec::Fixed { .. } => Ok(None),
    };
});

py_getters!(PyFeeSpec("FeeSpec", module = "finstack_quant.cashflows.builder._specs.fees") |s| {
    kind -> PyResult<String> = tag(&s.inner);

    amount -> Option<PyMoney> = match s.inner {
        FeeSpec::Fixed { amount, .. } => Some(PyMoney::from_inner(amount)),
        FeeSpec::PeriodicBp { .. } => None,
    };

    base -> Option<PyFeeBase> = match &s.inner {
        FeeSpec::PeriodicBp { base, .. } => Some(PyFeeBase {
            inner: base.clone(),
        }),
        FeeSpec::Fixed { .. } => None,
    };

    frequency -> Option<PyTenor> = match s.inner {
        FeeSpec::PeriodicBp { frequency, .. } => Some(PyTenor::from_inner(frequency)),
        FeeSpec::Fixed { .. } => None,
    };

    day_count -> Option<PyDayCount> = match s.inner {
        FeeSpec::PeriodicBp { day_count, .. } => Some(PyDayCount::from_inner(day_count)),
        FeeSpec::Fixed { .. } => None,
    };

    business_day_convention -> Option<PyBusinessDayConvention> = match s.inner {
        FeeSpec::PeriodicBp {
            business_day_convention,
            ..
        } => Some(PyBusinessDayConvention::from_inner(business_day_convention)),
        FeeSpec::Fixed { .. } => None,
    };

    calendar_id -> Option<String> = match &s.inner {
        FeeSpec::PeriodicBp { calendar_id, .. } => Some(calendar_id.clone()),
        FeeSpec::Fixed { .. } => None,
    };

    stub -> Option<PyStubKind> = s.inner.get_stub().map(PyStubKind::from_inner);

    accrual_basis -> Option<PyFeeAccrualBasis> = s.inner.get_accrual_basis().cloned().map(|inner| PyFeeAccrualBasis { inner });
});
