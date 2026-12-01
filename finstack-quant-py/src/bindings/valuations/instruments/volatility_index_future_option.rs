//! Typed options on listed volatility-index futures.

use finstack_quant_valuations::instruments::equity::vol_index_future_option::{
    VolatilityIndexFutureOption, VolatilityIndexFutureOptionBuilder,
};

use super::macros::py_typed_instrument;
use pyo3::prelude::*;

py_typed_instrument!(
    PyVolatilityIndexFutureOption("VolatilityIndexFutureOption"),
    VolatilityIndexFutureOption,
    PyVolatilityIndexFutureOptionBuilder("VolatilityIndexFutureOptionBuilder"),
    VolatilityIndexFutureOptionBuilder,
    VolatilityIndexFutureOption,
    module = "finstack_quant.valuations.instruments._volatility_index_future_option",
    seed = VolatilityIndexFutureOption::builder(),
    future_option,
);
