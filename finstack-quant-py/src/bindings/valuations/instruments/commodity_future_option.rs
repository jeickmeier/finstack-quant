//! Typed options on listed commodity futures.

use finstack_quant_valuations::instruments::commodity::commodity_future_option::{
    CommodityFutureOption, CommodityFutureOptionBuilder,
};

use super::macros::py_typed_instrument;
use pyo3::prelude::*;

py_typed_instrument!(
    PyCommodityFutureOption("CommodityFutureOption"),
    CommodityFutureOption,
    PyCommodityFutureOptionBuilder("CommodityFutureOptionBuilder"),
    CommodityFutureOptionBuilder,
    CommodityFutureOption,
    module = "finstack_quant.valuations.instruments._commodity_future_option",
    seed = CommodityFutureOption::builder(),
    future_option,
);
