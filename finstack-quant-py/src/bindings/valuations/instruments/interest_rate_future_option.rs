//! Typed options on listed interest rate futures.

use finstack_quant_valuations::instruments::rates::ir_future_option::{
    InterestRateFutureOption, InterestRateFutureOptionBuilder,
};

use super::macros::py_typed_instrument;
use pyo3::prelude::*;

py_typed_instrument!(
    PyInterestRateFutureOption("InterestRateFutureOption"),
    InterestRateFutureOption,
    PyInterestRateFutureOptionBuilder("InterestRateFutureOptionBuilder"),
    InterestRateFutureOptionBuilder,
    InterestRateFutureOption,
    module = "finstack_quant.valuations.instruments._interest_rate_future_option",
    seed = InterestRateFutureOption::builder(),
    future_option,
);
