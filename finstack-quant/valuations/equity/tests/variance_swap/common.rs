//! Common test fixtures and helpers for variance swap tests.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::{
    MarketScalar, ScalarTimeSeries, SeriesInterpolation,
};
use finstack_quant_core::market_data::surfaces::{
    VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::stats::RealizedVarMethod;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId, PriceId};
use finstack_quant_valuations_core::instruments::PayReceive;
use finstack_quant_valuations_equity::variance_swap::VarianceSwap;

pub use finstack_quant_valuations_core::instruments::pricing::variance_observations::{
    VariancePayment, VariancePhase, VariancePublication,
};

pub const DISC_ID: &str = "USD_OIS";
pub const UNDERLYING_ID: &str = "SPX";
pub const VOL_SURFACE_ID: &str = "SPX-VOL";
pub const DEFAULT_NOTIONAL: f64 = 1_000_000.0;
pub const DEFAULT_STRIKE_VAR: f64 = 0.04; // 20% vol => 0.04 variance

// Re-export the canonical date helper from shared test utilities.
pub use finstack_quant_valuations_test_support::date::date;

/// Default start and end dates for test swaps.
pub fn default_dates() -> (Date, Date) {
    (date(2025, 1, 2), date(2025, 4, 1))
}

/// Build a sample variance swap with standard parameters.
pub fn sample_swap(side: PayReceive) -> VarianceSwap {
    let (start, end) = default_dates();
    VarianceSwap::builder()
        .id(InstrumentId::new(format!("VAR-{side:?}")))
        .underlying_ticker(UNDERLYING_ID.to_string())
        .spot_id(PriceId::new(UNDERLYING_ID))
        .vol_surface_id(CurveId::new(VOL_SURFACE_ID))
        .div_yield_id_opt(Some(PriceId::new(format!("{}-DIVYIELD", UNDERLYING_ID))))
        .notional(Money::new(DEFAULT_NOTIONAL, Currency::USD).expect("valid money fixture"))
        .strike_variance(DEFAULT_STRIKE_VAR)
        .start_date(start)
        .maturity(end)
        .settlement_date(end)
        .publication(VariancePublication::released(start))
        .payment(VariancePayment::Unpaid)
        .observation_frequency(Tenor::daily())
        .observation_calendar_id("USNY".into())
        .realized_var_method(RealizedVarMethod::CloseToClose)
        .trading_days_per_year(252.0)
        .side(side)
        .discount_curve_id(CurveId::new(DISC_ID))
        .day_count(DayCount::Act365F)
        .attributes(Attributes::new())
        .build()
        .unwrap()
}
/// Apply the instrument's explicit flat implied-volatility pricing override.
pub fn with_implied_volatility(mut swap: VarianceSwap, volatility: f64) -> VarianceSwap {
    swap.instrument_pricing_overrides
        .market_quotes
        .implied_volatility = Some(volatility);
    swap
}

/// Build a market context with discount curve and spot, but no forward
/// volatility input. Use only in missing-market-data tests.
pub fn base_context_without_vol() -> MarketContext {
    // Use an earlier base date to allow pre-start valuations
    // Swap starts 2025-01-02, so use 2024-12-01 as curve base
    let curve_base = date(2024, 12, 1);
    let disc_curve = DiscountCurve::builder(DISC_ID)
        .base_date(curve_base)
        .knots([
            (0.0, 1.0),
            (0.25, 0.995),
            (0.5, 0.98),
            (0.75, 0.965),
            (1.0, 0.95),
        ])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert_price(
            UNDERLYING_ID,
            MarketScalar::unitless(5_000.0).expect("valid scalar"),
        )
        .insert_price(
            format!("{}-DIVYIELD", UNDERLYING_ID),
            MarketScalar::unitless(0.0).expect("valid scalar"),
        )
}

/// Build a complete base market context with a replication-quality volatility surface.
pub fn base_context() -> MarketContext {
    base_context_without_vol().insert_surface(sample_surface())
}

/// Add a time series to the market context.
pub fn add_series(ctx: MarketContext, prices: &[(Date, f64)]) -> MarketContext {
    let series = ScalarTimeSeries::new(
        UNDERLYING_ID,
        prices.to_vec(),
        None,
        SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .unwrap()
    .with_authority(finstack_quant_core::market_data::scalars::SeriesAuthority {
        source: "official".into(),
        version: "final".into(),
        basis: "raw".into(),
    })
    .unwrap();
    ctx.insert_series(series)
}
/// Add an explicit market scalar.
pub fn add_unitless(ctx: MarketContext, id: impl AsRef<str>, value: f64) -> MarketContext {
    ctx.insert_price(id, MarketScalar::unitless(value).expect("valid scalar"))
}

/// Arrange a flat Black strip, keeping any dividend and spot quotes intact.
pub fn with_flat_surface(ctx: MarketContext, value: f64) -> MarketContext {
    let strikes = [
        2_500.0, 3_500.0, 4_500.0, 5_000.0, 5_500.0, 6_500.0, 7_500.0,
    ];
    let mut surface = VolSurface::builder(VOL_SURFACE_ID)
        .expiries(&[0.001, 0.25, 0.5, 1.0, 2.0])
        .secondary_values(&strikes)
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol);
    for _ in 0..5 {
        surface = surface.row(&[value; 7]);
    }
    ctx.insert_surface(surface.build().expect("flat test surface"))
}

/// Constant two-percent continuous funding with no dividends and spot 5,000.
pub fn constant_rate_market(as_of: Date) -> MarketContext {
    let discount = DiscountCurve::builder(DISC_ID)
        .base_date(as_of)
        .knots([(0.0, 1.0), (1.0, 0.9801986733067553)])
        .day_count(DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    MarketContext::new()
        .insert(discount)
        .unwrap()
        .insert_price(UNDERLYING_ID, MarketScalar::unitless(5000.).unwrap())
        .insert_price("SPX-DIVYIELD", MarketScalar::unitless(0.).unwrap())
}

/// One USNY weekly stub after twelve regular intervals. Seven are complete.
pub fn weekly_case() -> (VarianceSwap, MarketContext, Date) {
    let as_of = date(2025, 2, 20);
    let mut swap = with_implied_volatility(sample_swap(PayReceive::Receive), 0.20);
    swap.observation_frequency = Tenor::weekly();
    swap.trading_days_per_year = 52.0;
    swap.publication.as_of = as_of;
    let market = add_series(
        constant_rate_market(as_of),
        &price_series(WEEKLY_DATES, WEEKLY_4950),
    );
    (swap, market, as_of)
}

/// Add a volatility surface to the market context.
pub fn add_surface(ctx: MarketContext, surface: VolSurface) -> MarketContext {
    ctx.insert_surface(surface)
}

/// Create a sample volatility surface for testing.
pub fn sample_surface() -> VolSurface {
    VolSurface::builder(VOL_SURFACE_ID)
        .expiries(&[0.001, 0.25, 0.50, 0.75, 1.0])
        .secondary_values(&[4_500.0, 4_800.0, 5_000.0, 5_200.0, 5_500.0])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&[0.32, 0.30, 0.29, 0.28, 0.27])
        .row(&[0.32, 0.30, 0.29, 0.28, 0.27])
        .row(&[0.30, 0.28, 0.27, 0.26, 0.25])
        .row(&[0.29, 0.27, 0.26, 0.25, 0.24])
        .row(&[0.28, 0.26, 0.25, 0.24, 0.23])
        .build()
        .unwrap()
}

// Fixed SPX observations in schedule order for the daily and weekly panels.
// A shorter observation schedule consumes the corresponding prefix.
pub const RISING_4900: &[f64] = &[
    4900.0, 4905.0, 4910.0, 4915.0, 4920.0, 4925.0, 4930.0, 4935.0, 4940.0, 4945.0, 4950.0, 4955.0,
    4960.0, 4965.0, 4970.0, 4975.0, 4980.0, 4985.0, 4990.0, 4995.0, 5000.0, 5005.0, 5010.0, 5015.0,
    5020.0, 5025.0, 5030.0, 5035.0, 5040.0, 5045.0, 5050.0, 5055.0, 5060.0, 5065.0, 5070.0, 5075.0,
    5080.0, 5085.0, 5090.0, 5095.0, 5100.0, 5105.0, 5110.0, 5115.0, 5120.0, 5125.0, 5130.0, 5135.0,
    5140.0, 5145.0, 5150.0, 5155.0, 5160.0, 5165.0, 5170.0, 5175.0, 5180.0, 5185.0, 5190.0, 5195.0,
    5200.0, 5205.0,
];
pub const WEEKLY_4950: &[f64] = &[
    4950.0, 4960.0, 4970.0, 4980.0, 4990.0, 5000.0, 5010.0, 5020.0, 5030.0, 5040.0, 5050.0, 5060.0,
    5070.0, 5080.0,
];
pub const DECLINING: &[f64] = &[
    5000.0, 4990.0, 4980.0, 4970.0, 4960.0, 4950.0, 4940.0, 4930.0, 4920.0, 4910.0, 4900.0, 4890.0,
    4880.0, 4870.0, 4860.0, 4850.0, 4840.0, 4830.0, 4820.0, 4810.0, 4800.0, 4790.0, 4780.0, 4770.0,
    4760.0, 4750.0, 4740.0, 4730.0, 4720.0, 4710.0, 4700.0, 4690.0, 4680.0, 4670.0, 4660.0, 4650.0,
    4640.0, 4630.0, 4620.0, 4610.0, 4600.0, 4590.0, 4580.0, 4570.0, 4560.0, 4550.0, 4540.0, 4530.0,
    4520.0, 4510.0, 4500.0, 4490.0, 4480.0, 4470.0, 4460.0, 4450.0, 4440.0, 4430.0, 4420.0, 4410.0,
    4400.0, 4390.0,
];
pub const JUMPS: &[f64] = &[
    7500.0, 5000.0, 5000.0, 5000.0, 5000.0, 5000.0, 5000.0, 5000.0, 5000.0, 5000.0, 7500.0, 5000.0,
    5000.0, 5000.0, 5000.0, 5000.0, 5000.0, 5000.0, 5000.0, 5000.0, 7500.0, 5000.0, 5000.0, 5000.0,
    5000.0, 5000.0, 5000.0, 5000.0, 5000.0, 5000.0, 7500.0, 5000.0, 5000.0, 5000.0, 5000.0, 5000.0,
    5000.0, 5000.0, 5000.0, 5000.0, 7500.0, 5000.0, 5000.0, 5000.0, 5000.0, 5000.0, 5000.0, 5000.0,
    5000.0, 5000.0, 7500.0, 5000.0, 5000.0, 5000.0, 5000.0, 5000.0, 5000.0, 5000.0, 5000.0, 5000.0,
    7500.0, 5000.0,
];
pub const LOW_VOL: &[f64] = &[
    5000.0, 5000.5, 5001.0, 5001.5, 5002.0, 5002.5, 5003.0, 5003.5, 5004.0, 5004.5, 5005.0, 5005.5,
    5006.0, 5006.5, 5007.0, 5007.5, 5008.0, 5008.5, 5009.0, 5009.5, 5010.0, 5010.5, 5011.0, 5011.5,
    5012.0, 5012.5, 5013.0, 5013.5, 5014.0, 5014.5, 5015.0, 5015.5, 5016.0, 5016.5, 5017.0, 5017.5,
    5018.0, 5018.5, 5019.0, 5019.5, 5020.0, 5020.5, 5021.0, 5021.5, 5022.0, 5022.5, 5023.0, 5023.5,
    5024.0, 5024.5, 5025.0, 5025.5, 5026.0, 5026.5, 5027.0, 5027.5, 5028.0, 5028.5, 5029.0, 5029.5,
    5030.0, 5030.5,
];
pub const CLOSE_UP_2: &[f64] = &[
    5000.0, 5002.0, 5004.0, 5006.0, 5008.0, 5010.0, 5012.0, 5014.0, 5016.0, 5018.0, 5020.0, 5022.0,
    5024.0, 5026.0, 5028.0, 5030.0, 5032.0, 5034.0, 5036.0, 5038.0, 5040.0, 5042.0, 5044.0, 5046.0,
    5048.0, 5050.0, 5052.0, 5054.0, 5056.0, 5058.0, 5060.0, 5062.0, 5064.0, 5066.0, 5068.0, 5070.0,
    5072.0, 5074.0, 5076.0, 5078.0, 5080.0, 5082.0, 5084.0, 5086.0, 5088.0, 5090.0, 5092.0, 5094.0,
    5096.0, 5098.0, 5100.0, 5102.0, 5104.0, 5106.0, 5108.0, 5110.0, 5112.0, 5114.0, 5116.0, 5118.0,
    5120.0, 5122.0,
];
pub const CLOSE_UP_3: &[f64] = &[
    5000.0, 5003.0, 5006.0, 5009.0, 5012.0, 5015.0, 5018.0, 5021.0, 5024.0, 5027.0, 5030.0, 5033.0,
    5036.0, 5039.0, 5042.0, 5045.0, 5048.0, 5051.0, 5054.0, 5057.0, 5060.0, 5063.0, 5066.0, 5069.0,
    5072.0, 5075.0, 5078.0, 5081.0, 5084.0, 5087.0, 5090.0, 5093.0, 5096.0, 5099.0, 5102.0, 5105.0,
    5108.0, 5111.0, 5114.0, 5117.0, 5120.0, 5123.0, 5126.0, 5129.0, 5132.0, 5135.0, 5138.0, 5141.0,
    5144.0, 5147.0, 5150.0, 5153.0, 5156.0, 5159.0, 5162.0, 5165.0, 5168.0, 5171.0, 5174.0, 5177.0,
    5180.0, 5183.0,
];
pub const CLOSE_UP_5: &[f64] = &[
    5000.0, 5005.0, 5010.0, 5015.0, 5020.0, 5025.0, 5030.0, 5035.0, 5040.0, 5045.0, 5050.0, 5055.0,
    5060.0, 5065.0, 5070.0, 5075.0, 5080.0, 5085.0, 5090.0, 5095.0, 5100.0, 5105.0, 5110.0, 5115.0,
    5120.0, 5125.0, 5130.0, 5135.0, 5140.0, 5145.0, 5150.0, 5155.0, 5160.0, 5165.0, 5170.0, 5175.0,
    5180.0, 5185.0, 5190.0, 5195.0, 5200.0, 5205.0, 5210.0, 5215.0, 5220.0, 5225.0, 5230.0, 5235.0,
    5240.0, 5245.0, 5250.0, 5255.0, 5260.0, 5265.0, 5270.0, 5275.0, 5280.0, 5285.0, 5290.0, 5295.0,
    5300.0, 5305.0,
];
pub const WEEKLY_UP_8: &[f64] = &[
    5000.0, 5008.0, 5016.0, 5024.0, 5032.0, 5040.0, 5048.0, 5056.0, 5064.0, 5072.0, 5080.0, 5088.0,
    5096.0, 5104.0,
];
pub const WEEKLY_UP_10: &[f64] = &[
    5000.0, 5010.0, 5020.0, 5030.0, 5040.0, 5050.0, 5060.0, 5070.0, 5080.0, 5090.0, 5100.0, 5110.0,
    5120.0, 5130.0,
];
pub const WEEKLY_UP_50: &[f64] = &[
    5000.0, 5050.0, 5100.0, 5150.0, 5200.0, 5250.0, 5300.0, 5350.0, 5400.0, 5450.0, 5500.0, 5550.0,
    5600.0, 5650.0,
];
pub const OPEN: &[f64] = &[
    4995.0, 4998.0, 5001.0, 5004.0, 5007.0, 5010.0, 5013.0, 5016.0, 5019.0, 5022.0, 5025.0, 5028.0,
    5031.0, 5034.0, 5037.0, 5040.0, 5043.0, 5046.0, 5049.0, 5052.0, 5055.0, 5058.0, 5061.0, 5064.0,
    5067.0, 5070.0, 5073.0, 5076.0, 5079.0, 5082.0, 5085.0, 5088.0, 5091.0, 5094.0, 5097.0, 5100.0,
    5103.0, 5106.0, 5109.0, 5112.0, 5115.0, 5118.0, 5121.0, 5124.0, 5127.0, 5130.0, 5133.0, 5136.0,
    5139.0, 5142.0, 5145.0, 5148.0, 5151.0, 5154.0, 5157.0, 5160.0, 5163.0, 5166.0, 5169.0, 5172.0,
    5175.0, 5178.0,
];
pub const HIGH: &[f64] = &[
    5010.0, 5013.0, 5016.0, 5019.0, 5022.0, 5025.0, 5028.0, 5031.0, 5034.0, 5037.0, 5040.0, 5043.0,
    5046.0, 5049.0, 5052.0, 5055.0, 5058.0, 5061.0, 5064.0, 5067.0, 5070.0, 5073.0, 5076.0, 5079.0,
    5082.0, 5085.0, 5088.0, 5091.0, 5094.0, 5097.0, 5100.0, 5103.0, 5106.0, 5109.0, 5112.0, 5115.0,
    5118.0, 5121.0, 5124.0, 5127.0, 5130.0, 5133.0, 5136.0, 5139.0, 5142.0, 5145.0, 5148.0, 5151.0,
    5154.0, 5157.0, 5160.0, 5163.0, 5166.0, 5169.0, 5172.0, 5175.0, 5178.0, 5181.0, 5184.0, 5187.0,
    5190.0, 5193.0,
];
pub const LOW: &[f64] = &[
    4992.0, 4995.0, 4998.0, 5001.0, 5004.0, 5007.0, 5010.0, 5013.0, 5016.0, 5019.0, 5022.0, 5025.0,
    5028.0, 5031.0, 5034.0, 5037.0, 5040.0, 5043.0, 5046.0, 5049.0, 5052.0, 5055.0, 5058.0, 5061.0,
    5064.0, 5067.0, 5070.0, 5073.0, 5076.0, 5079.0, 5082.0, 5085.0, 5088.0, 5091.0, 5094.0, 5097.0,
    5100.0, 5103.0, 5106.0, 5109.0, 5112.0, 5115.0, 5118.0, 5121.0, 5124.0, 5127.0, 5130.0, 5133.0,
    5136.0, 5139.0, 5142.0, 5145.0, 5148.0, 5151.0, 5154.0, 5157.0, 5160.0, 5163.0, 5166.0, 5169.0,
    5172.0, 5175.0,
];

// Independently listed Jan 2 to April 1 USNY closes. Daily excludes
// Jan 20 and Feb 17. Weekly uses Thursdays and a final Tuesday stub.
pub const DAILY_DATES: &[Date] = &[
    time::macros::date!(2025 - 01 - 02),
    time::macros::date!(2025 - 01 - 03),
    time::macros::date!(2025 - 01 - 06),
    time::macros::date!(2025 - 01 - 07),
    time::macros::date!(2025 - 01 - 08),
    time::macros::date!(2025 - 01 - 09),
    time::macros::date!(2025 - 01 - 10),
    time::macros::date!(2025 - 01 - 13),
    time::macros::date!(2025 - 01 - 14),
    time::macros::date!(2025 - 01 - 15),
    time::macros::date!(2025 - 01 - 16),
    time::macros::date!(2025 - 01 - 17),
    time::macros::date!(2025 - 01 - 21),
    time::macros::date!(2025 - 01 - 22),
    time::macros::date!(2025 - 01 - 23),
    time::macros::date!(2025 - 01 - 24),
    time::macros::date!(2025 - 01 - 27),
    time::macros::date!(2025 - 01 - 28),
    time::macros::date!(2025 - 01 - 29),
    time::macros::date!(2025 - 01 - 30),
    time::macros::date!(2025 - 01 - 31),
    time::macros::date!(2025 - 02 - 03),
    time::macros::date!(2025 - 02 - 04),
    time::macros::date!(2025 - 02 - 05),
    time::macros::date!(2025 - 02 - 06),
    time::macros::date!(2025 - 02 - 07),
    time::macros::date!(2025 - 02 - 10),
    time::macros::date!(2025 - 02 - 11),
    time::macros::date!(2025 - 02 - 12),
    time::macros::date!(2025 - 02 - 13),
    time::macros::date!(2025 - 02 - 14),
    time::macros::date!(2025 - 02 - 18),
    time::macros::date!(2025 - 02 - 19),
    time::macros::date!(2025 - 02 - 20),
    time::macros::date!(2025 - 02 - 21),
    time::macros::date!(2025 - 02 - 24),
    time::macros::date!(2025 - 02 - 25),
    time::macros::date!(2025 - 02 - 26),
    time::macros::date!(2025 - 02 - 27),
    time::macros::date!(2025 - 02 - 28),
    time::macros::date!(2025 - 03 - 03),
    time::macros::date!(2025 - 03 - 04),
    time::macros::date!(2025 - 03 - 05),
    time::macros::date!(2025 - 03 - 06),
    time::macros::date!(2025 - 03 - 07),
    time::macros::date!(2025 - 03 - 10),
    time::macros::date!(2025 - 03 - 11),
    time::macros::date!(2025 - 03 - 12),
    time::macros::date!(2025 - 03 - 13),
    time::macros::date!(2025 - 03 - 14),
    time::macros::date!(2025 - 03 - 17),
    time::macros::date!(2025 - 03 - 18),
    time::macros::date!(2025 - 03 - 19),
    time::macros::date!(2025 - 03 - 20),
    time::macros::date!(2025 - 03 - 21),
    time::macros::date!(2025 - 03 - 24),
    time::macros::date!(2025 - 03 - 25),
    time::macros::date!(2025 - 03 - 26),
    time::macros::date!(2025 - 03 - 27),
    time::macros::date!(2025 - 03 - 28),
    time::macros::date!(2025 - 03 - 31),
    time::macros::date!(2025 - 04 - 01),
];
pub const WEEKLY_DATES: &[Date] = &[
    time::macros::date!(2025 - 01 - 02),
    time::macros::date!(2025 - 01 - 09),
    time::macros::date!(2025 - 01 - 16),
    time::macros::date!(2025 - 01 - 23),
    time::macros::date!(2025 - 01 - 30),
    time::macros::date!(2025 - 02 - 06),
    time::macros::date!(2025 - 02 - 13),
    time::macros::date!(2025 - 02 - 20),
    time::macros::date!(2025 - 02 - 27),
    time::macros::date!(2025 - 03 - 06),
    time::macros::date!(2025 - 03 - 13),
    time::macros::date!(2025 - 03 - 20),
    time::macros::date!(2025 - 03 - 27),
    time::macros::date!(2025 - 04 - 01),
];

/// Pair explicit fixing dates with their corresponding declared quotes.
pub fn price_series(dates: &[Date], levels: &[f64]) -> Vec<(Date, f64)> {
    assert!(dates.len() <= levels.len());
    dates.iter().copied().zip(levels.iter().copied()).collect()
}

/// Approximate epsilon for floating point comparisons.
pub const EPSILON: f64 = 1e-10;
pub const LOOSE_EPSILON: f64 = 1e-6;
