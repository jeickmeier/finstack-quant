//! Value wrappers for portfolio optimization enums.

use crate::bindings::extract::tag;
use crate::bindings::macros::{label_enum, py_getters};
use crate::bindings::pydoc::pydoc;
use finstack_quant_portfolio::optimization::{
    Inequality, MissingMetricPolicy, TradeDirection, TradeType, WeightingScheme,
};
use pyo3::prelude::*;

#[doc = pydoc!("finstack_quant.portfolio._optimization.enums", "WeightingScheme")]
#[pyclass(
    name = "WeightingScheme",
    module = "finstack_quant.portfolio",
    eq,
    hash,
    frozen,
    from_py_object
)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct PyWeightingScheme {
    pub(crate) inner: WeightingScheme,
}

label_enum!(
    PyWeightingScheme,
    WeightingScheme,
    "WeightingScheme",
    module = "finstack_quant.portfolio._optimization.enums",
    variants = class_methods,
    repr = |inner, _name| Ok(format!("WeightingScheme.{}()", tag(inner)?)),
    {
        value_weight => ValueWeight,
        notional_weight => NotionalWeight,
        unit_scaling => UnitScaling,
    }
);

py_getters!(PyWeightingScheme |s| {
    #[doc = pydoc!("finstack_quant.portfolio._optimization.enums", "WeightingScheme.label")]
    label -> PyResult<String> = tag(&s.inner);
});

#[doc = pydoc!("finstack_quant.portfolio._optimization.enums", "MissingMetricPolicy")]
#[pyclass(
    name = "MissingMetricPolicy",
    module = "finstack_quant.portfolio",
    eq,
    hash,
    frozen,
    from_py_object
)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct PyMissingMetricPolicy {
    pub(crate) inner: MissingMetricPolicy,
}

label_enum!(
    PyMissingMetricPolicy,
    MissingMetricPolicy,
    "MissingMetricPolicy",
    module = "finstack_quant.portfolio._optimization.enums",
    variants = class_methods,
    repr = |inner, _name| Ok(format!("MissingMetricPolicy.{}()", tag(inner)?)),
    {
        zero => Zero,
        exclude => Exclude,
        strict => Strict,
    }
);

py_getters!(PyMissingMetricPolicy |s| {
    #[doc = pydoc!("finstack_quant.portfolio._optimization.enums", "MissingMetricPolicy.label")]
    label -> PyResult<String> = tag(&s.inner);
});

#[doc = pydoc!("finstack_quant.portfolio._optimization.enums", "Inequality")]
#[pyclass(
    name = "Inequality",
    module = "finstack_quant.portfolio",
    eq,
    hash,
    frozen,
    from_py_object
)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct PyInequality {
    pub(crate) inner: Inequality,
}

label_enum!(
    PyInequality,
    Inequality,
    "Inequality",
    module = "finstack_quant.portfolio._optimization.enums",
    variants = class_methods,
    repr = |inner, _name| Ok(format!("Inequality.{}()", tag(inner)?)),
    new(op) => op.parse().map_err(crate::errors::portfolio_to_py),
    {
        le => Le,
        ge => Ge,
        eq => Eq,
    }
);

py_getters!(PyInequality |s| {
    #[doc = pydoc!("finstack_quant.portfolio._optimization.enums", "Inequality.label")]
    label -> PyResult<String> = tag(&s.inner);
});

#[doc = pydoc!("finstack_quant.portfolio._optimization.enums", "TradeDirection")]
#[pyclass(
    name = "TradeDirection",
    module = "finstack_quant.portfolio",
    eq,
    hash,
    frozen,
    from_py_object
)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct PyTradeDirection {
    pub(crate) inner: TradeDirection,
}

label_enum!(
    PyTradeDirection,
    TradeDirection,
    "TradeDirection",
    module = "finstack_quant.portfolio._optimization.enums",
    variants = class_methods,
    repr = |inner, _name| Ok(format!("TradeDirection.{}()", tag(inner)?)),
    {
        buy => Buy,
        sell => Sell,
        hold => Hold,
    }
);

py_getters!(PyTradeDirection |s| {
    #[doc = pydoc!("finstack_quant.portfolio._optimization.enums", "TradeDirection.label")]
    label -> PyResult<String> = tag(&s.inner);
});

#[doc = pydoc!("finstack_quant.portfolio._optimization.enums", "TradeType")]
#[pyclass(
    name = "TradeType",
    module = "finstack_quant.portfolio",
    eq,
    hash,
    frozen,
    from_py_object
)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct PyTradeType {
    pub(crate) inner: TradeType,
}

label_enum!(
    PyTradeType,
    TradeType,
    "TradeType",
    module = "finstack_quant.portfolio._optimization.enums",
    variants = class_methods,
    repr = |inner, _name| Ok(format!("TradeType.{}()", tag(inner)?)),
    {
        existing => Existing,
        new_position => NewPosition,
        close_out => CloseOut,
    }
);

py_getters!(PyTradeType |s| {
    #[doc = pydoc!("finstack_quant.portfolio._optimization.enums", "TradeType.label")]
    label -> PyResult<String> = tag(&s.inner);
});
