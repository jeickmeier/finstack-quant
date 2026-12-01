//! Value wrappers for portfolio optimization enums.

use crate::bindings::macros::label_enum;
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
pub(crate) struct PyWeightingScheme {
    pub(crate) inner: WeightingScheme,
}

label_enum!(
    PyWeightingScheme,
    WeightingScheme,
    "WeightingScheme",
    module = "finstack_quant.portfolio._optimization.enums",
    serde_label,
    {
        VALUE_WEIGHT => ValueWeight,
        NOTIONAL_WEIGHT => NotionalWeight,
        UNIT_SCALING => UnitScaling,
    }
);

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
pub(crate) struct PyMissingMetricPolicy {
    pub(crate) inner: MissingMetricPolicy,
}

label_enum!(
    PyMissingMetricPolicy,
    MissingMetricPolicy,
    "MissingMetricPolicy",
    module = "finstack_quant.portfolio._optimization.enums",
    serde_label,
    {
        ZERO => Zero,
        EXCLUDE => Exclude,
        STRICT => Strict,
    }
);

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
pub(crate) struct PyInequality {
    pub(crate) inner: Inequality,
}

label_enum!(
    PyInequality,
    Inequality,
    "Inequality",
    module = "finstack_quant.portfolio._optimization.enums",
    serde_label,
    from_name(name) => name.parse().map_err(crate::errors::portfolio_to_py),
    {
        LE => Le,
        GE => Ge,
        EQ => Eq,
    }
);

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
pub(crate) struct PyTradeDirection {
    pub(crate) inner: TradeDirection,
}

label_enum!(
    PyTradeDirection,
    TradeDirection,
    "TradeDirection",
    module = "finstack_quant.portfolio._optimization.enums",
    serde_label,
    {
        BUY => Buy,
        SELL => Sell,
        HOLD => Hold,
    }
);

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
pub(crate) struct PyTradeType {
    pub(crate) inner: TradeType,
}

label_enum!(
    PyTradeType,
    TradeType,
    "TradeType",
    module = "finstack_quant.portfolio._optimization.enums",
    serde_label,
    {
        EXISTING => Existing,
        NEW_POSITION => NewPosition,
        CLOSE_OUT => CloseOut,
    }
);
