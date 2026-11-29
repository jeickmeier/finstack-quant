//! Typed options on listed equity futures.

use finstack_quant_valuations::instruments::equity::equity_future_option::{
    EquityFutureOption, EquityFutureOptionBuilder,
};

use super::macros::py_typed_instrument;
use pyo3::prelude::*;

py_typed_instrument!(
    PyEquityFutureOption("EquityFutureOption"),
    EquityFutureOption,
    PyEquityFutureOptionBuilder("EquityFutureOptionBuilder"),
    EquityFutureOptionBuilder,
    EquityFutureOption,
    module = "finstack_quant.valuations.instruments._equity_future_option",
    seed = EquityFutureOption::builder(),
    future_option,
);
