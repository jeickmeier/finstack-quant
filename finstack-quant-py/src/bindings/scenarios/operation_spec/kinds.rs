//! Supporting enum wrappers for scenario operations.
//!
//! Unit enums expose variant factories, a constructor from the wire label,
//! name and value accessors, equality, hashing, and pickle support.

use crate::bindings::extract::{label, parse_label};
use crate::bindings::macros::{label_enum, py_getters};
use crate::bindings::pydoc::pydoc;
use finstack_quant_core::math::Compounding;
use finstack_quant_scenarios::{CurveKind, TenorMatchMode, TimeRollMode};
use pyo3::prelude::*;
use pyo3::types::PyType;

#[doc = pydoc!("finstack_quant.scenarios._operation_spec.kinds", "CurveKind")]
#[pyclass(
    name = "CurveKind",
    module = "finstack_quant.scenarios",
    eq,
    hash,
    frozen,
    from_py_object
)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PyCurveKind {
    pub(crate) inner: CurveKind,
}

label_enum!(
    PyCurveKind,
    CurveKind,
    "CurveKind",
    module = "finstack_quant.scenarios._operation_spec.kinds",
    variants = class_methods,
    repr = |inner, _name| Ok(format!("CurveKind.{inner:?}")),
    new(label) => parse_label(label, "curve_kind"),
    {
        discount => Discount,
        forward => Forward,
        par_cds => ParCDS,
        inflation => Inflation,
        commodity => Commodity,
    }
);

py_getters!(PyCurveKind |s| {
    #[doc = pydoc!("finstack_quant.scenarios._operation_spec.kinds", "CurveKind.name")]
    name -> String = format!("{:?}", s.inner);

    #[doc = pydoc!("finstack_quant.scenarios._operation_spec.kinds", "CurveKind.value")]
    value -> PyResult<String> = label(&s.inner);
});

#[doc = pydoc!("finstack_quant.scenarios._operation_spec.kinds", "TenorMatchMode")]
#[pyclass(
    name = "TenorMatchMode",
    module = "finstack_quant.scenarios",
    eq,
    hash,
    frozen,
    from_py_object
)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PyTenorMatchMode {
    pub(crate) inner: TenorMatchMode,
}

label_enum!(
    PyTenorMatchMode,
    TenorMatchMode,
    "TenorMatchMode",
    module = "finstack_quant.scenarios._operation_spec.kinds",
    variants = class_methods,
    repr = |inner, _name| Ok(format!("TenorMatchMode.{inner:?}")),
    new(label) => parse_label(label, "tenor_match_mode"),
    {
        exact => Exact,
        interpolate => Interpolate,
    }
);

py_getters!(PyTenorMatchMode |s| {
    #[doc = pydoc!("finstack_quant.scenarios._operation_spec.kinds", "TenorMatchMode.name")]
    name -> String = format!("{:?}", s.inner);

    #[doc = pydoc!("finstack_quant.scenarios._operation_spec.kinds", "TenorMatchMode.value")]
    value -> PyResult<String> = label(&s.inner);
});

#[doc = pydoc!("finstack_quant.scenarios._operation_spec.kinds", "TimeRollMode")]
#[pyclass(
    name = "TimeRollMode",
    module = "finstack_quant.scenarios",
    eq,
    hash,
    frozen,
    from_py_object
)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PyTimeRollMode {
    pub(crate) inner: TimeRollMode,
}

label_enum!(
    PyTimeRollMode,
    TimeRollMode,
    "TimeRollMode",
    module = "finstack_quant.scenarios._operation_spec.kinds",
    variants = class_methods,
    repr = |inner, _name| Ok(format!("TimeRollMode.{inner:?}")),
    new(label) => parse_label(label, "time_roll_mode"),
    {
        business_days => BusinessDays,
        calendar_days => CalendarDays,
        approximate => Approximate,
    }
);

py_getters!(PyTimeRollMode |s| {
    #[doc = pydoc!("finstack_quant.scenarios._operation_spec.kinds", "TimeRollMode.name")]
    name -> String = format!("{:?}", s.inner);

    #[doc = pydoc!("finstack_quant.scenarios._operation_spec.kinds", "TimeRollMode.value")]
    value -> PyResult<String> = label(&s.inner);
});

#[doc = pydoc!("finstack_quant.scenarios._operation_spec.kinds", "Compounding")]
#[pyclass(
    name = "Compounding",
    module = "finstack_quant.scenarios",
    eq,
    hash,
    frozen,
    from_py_object
)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PyCompounding {
    pub(crate) inner: Compounding,
}

crate::bindings::macros::wire_methods!(
    PyCompounding,
    Compounding,
    "Compounding",
    module = "finstack_quant.scenarios._operation_spec.kinds"
);

#[pymethods]
impl PyCompounding {
    #[doc = pydoc!("finstack_quant.scenarios._operation_spec.kinds", "Compounding.__init__")]
    #[new]
    fn new(label: &str) -> PyResult<Self> {
        Ok(Self {
            inner: label.parse().map_err(crate::errors::core_to_py)?,
        })
    }

    #[doc = pydoc!("finstack_quant.scenarios._operation_spec.kinds", "Compounding.simple")]
    #[classmethod]
    fn simple(_cls: &Bound<'_, PyType>) -> Self {
        Self {
            inner: Compounding::Simple,
        }
    }

    #[doc = pydoc!("finstack_quant.scenarios._operation_spec.kinds", "Compounding.continuous")]
    #[classmethod]
    fn continuous(_cls: &Bound<'_, PyType>) -> Self {
        Self {
            inner: Compounding::Continuous,
        }
    }

    #[doc = pydoc!("finstack_quant.scenarios._operation_spec.kinds", "Compounding.semi_annual")]
    #[classmethod]
    fn semi_annual(_cls: &Bound<'_, PyType>) -> Self {
        Self {
            inner: Compounding::SEMI_ANNUAL,
        }
    }

    #[doc = pydoc!("finstack_quant.scenarios._operation_spec.kinds", "Compounding.quarterly")]
    #[classmethod]
    fn quarterly(_cls: &Bound<'_, PyType>) -> Self {
        Self {
            inner: Compounding::QUARTERLY,
        }
    }

    #[doc = pydoc!("finstack_quant.scenarios._operation_spec.kinds", "Compounding.monthly")]
    #[classmethod]
    fn monthly(_cls: &Bound<'_, PyType>) -> Self {
        Self {
            inner: Compounding::MONTHLY,
        }
    }

    #[doc = pydoc!("finstack_quant.scenarios._operation_spec.kinds", "Compounding.value")]
    #[getter]
    fn value(&self) -> String {
        self.inner.to_string()
    }

    fn __repr__(&self) -> String {
        format!("Compounding.{}", self.inner)
    }
}
