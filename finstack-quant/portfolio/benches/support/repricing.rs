//! Deposit book, market and rates factors of the repricing benches.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use finstack_quant_factor::{FactorDefinition, FactorId, FactorType, MarketMapping};
use finstack_quant_portfolio::Portfolio;
use finstack_quant_portfolio::position::{Position, PositionUnit};
use finstack_quant_portfolio::types::DUMMY_ENTITY_ID;
use finstack_quant_valuations::instruments::{Instrument, rates::deposit::Deposit};
use std::sync::Arc;
use time::macros::date;

/// Zero-interest principal repaid at the one-, five- or ten-year curve knot.
pub fn deposit(id: String, index: usize, curve: CurveId) -> Deposit {
    let maturities = [
        date!(2026 - 01 - 01),
        date!(2029 - 12 - 31),
        date!(2034 - 12 - 30),
    ];
    Deposit::builder()
        .id(id.into())
        .notional(Money::from((10000_i64, Currency::USD)))
        .start_date(date!(2025 - 01 - 01))
        .maturity(maturities[index % 3])
        .day_count(DayCount::Act365F)
        .fixed_rate_opt(Some(rust_decimal::Decimal::ZERO))
        .discount_curve_id(curve)
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .expect("benchmark deposit")
}

pub const CURVE_ID: &str = "USD-OIS";

pub fn repricing_market(as_of: Date) -> MarketContext {
    let curve = DiscountCurve::builder(CURVE_ID)
        .base_date(as_of)
        .interp(InterpStyle::MonotoneConvex)
        .knots([(0.0, 1.0), (1.0, 0.97), (5.0, 0.80), (10.0, 0.60)])
        .day_count(DayCount::Act365F)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("bench: discount curve should build");
    MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
}

pub fn repricing_instruments(n: usize) -> Vec<Deposit> {
    (0..n)
        .map(|i| deposit(format!("POS_{i}"), i, CurveId::new(CURVE_ID)))
        .collect()
}

pub fn repricing_factors(n_factors: usize) -> Vec<FactorDefinition> {
    (0..n_factors)
        .map(|i| FactorDefinition {
            id: FactorId::new(format!("rates_{i}")),
            factor_type: FactorType::Rates,
            market_mapping: MarketMapping::CurveParallel {
                curve_ids: vec![CurveId::new(CURVE_ID)],
                units: finstack_quant_core::market_data::bumps::BumpUnits::RateBp,
            },
            description: None,
        })
        .collect()
}

pub fn bench_portfolio<I: Instrument + 'static>(instruments: Vec<I>, as_of: Date) -> Portfolio {
    instruments
        .into_iter()
        .fold(
            Portfolio::builder("SENS_BENCH")
                .base_currency(Currency::USD)
                .as_of(as_of),
            |builder, instrument| {
                let position_id = instrument.id().to_owned();
                let instrument_id = instrument.id().to_owned();
                builder.position(
                    Position::new(
                        position_id,
                        DUMMY_ENTITY_ID,
                        instrument_id,
                        Arc::new(instrument),
                        1.0,
                        PositionUnit::Units,
                    )
                    .expect("bench: position should build"),
                )
            },
        )
        .build()
        .expect("bench: portfolio should build")
}
