//! A pair of markets one day apart, shared by the Criterion benches.

use crate::fixtures::{BASE_RATE, USD_OIS, build_flat_curve, calendar_date};
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;

/// T0/T1 markets for a vanilla USD discount move.
pub struct BondMarkets {
    pub market_t0: MarketContext,
    pub market_t1: MarketContext,
    pub as_of_t0: Date,
    pub as_of_t1: Date,
    pub config: FinstackConfig,
}

impl BondMarkets {
    pub fn new(shift_bp: f64) -> Self {
        let as_of_t0 = calendar_date(2025, 1, 15);
        let as_of_t1 = calendar_date(2025, 1, 16);
        Self {
            market_t0: MarketContext::new()
                .insert(build_flat_curve(USD_OIS, as_of_t0, BASE_RATE))
                .expect("insert market curve"),
            market_t1: MarketContext::new()
                .insert(build_flat_curve(
                    USD_OIS,
                    as_of_t1,
                    BASE_RATE + shift_bp / 10_000.0,
                ))
                .expect("insert market curve"),
            as_of_t0,
            as_of_t1,
            config: FinstackConfig::default(),
        }
    }
}
