//! Typed options on listed FX futures.

use finstack_quant_valuations::instruments::fx::fx_future_option::{
    FxFutureOption, FxFutureOptionBuilder,
};

use super::macros::py_typed_instrument;
use pyo3::prelude::*;

py_typed_instrument!(
    PyFxFutureOption("FxFutureOption"),
    FxFutureOption,
    PyFxFutureOptionBuilder("FxFutureOptionBuilder"),
    FxFutureOptionBuilder,
    FxFutureOption,
    module = "finstack_quant.valuations.instruments._fx_future_option",
    seed = FxFutureOption::builder(),
    future_option,
);
