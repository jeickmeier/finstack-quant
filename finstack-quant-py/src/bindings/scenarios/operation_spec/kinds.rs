//! Supporting enum wrappers for scenario operations.

use crate::bindings::extract::parse_label;
use crate::bindings::macros::label_enum;
use crate::bindings::pydoc::pydoc;
use finstack_quant_scenarios::{CurveKind, TenorMatchMode, TimeRollMode};
use pyo3::prelude::*;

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
    serde_label,
    from_name(name) => parse_label(name, "curve_kind"),
    {
        DISCOUNT => Discount,
        FORWARD => Forward,
        PAR_CDS => ParCDS,
        HAZARD_INTENSITY => HazardIntensity,
        INFLATION => Inflation,
        COMMODITY => Commodity,
    }
);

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
    serde_label,
    from_name(name) => parse_label(name, "tenor_match_mode"),
    {
        EXACT => Exact,
        INTERPOLATE => Interpolate,
    }
);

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
    serde_label,
    from_name(name) => parse_label(name, "time_roll_mode"),
    {
        EXACT_DATE => ExactDate,
        FOLLOWING => Following,
        MODIFIED_FOLLOWING => ModifiedFollowing,
        PRECEDING => Preceding,
        MODIFIED_PRECEDING => ModifiedPreceding,
        WEEKENDS_ONLY_MODIFIED_FOLLOWING => WeekendsOnlyModifiedFollowing,
        CALENDAR_DAYS => CalendarDays,
    }
);
