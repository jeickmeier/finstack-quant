//! A Bermudan swaption, its Hull-White market and the LSMC pricer.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::Money;
use finstack_quant_models::rates::hull_white::hw1f_scalar_keys;
use finstack_quant_models::rates::hw1f::Hw1fMcConfig;
use finstack_quant_models::types::OptionType;
use finstack_quant_valuations_rates::swaption::{
    BermudanSchedule, BermudanSwaption, BermudanSwaptionParams, BermudanSwaptionPricer,
    BermudanSwaptionPricerConfig,
};
use time::Month;

pub fn build_swaption(as_of: Date) -> BermudanSwaption {
    let swap_start = as_of;
    let swap_end = Date::from_calendar_date(2030, Month::January, 1).expect("Valid date");
    let first_exercise = Date::from_calendar_date(2026, Month::January, 1).expect("Valid date");

    BermudanSwaption::new(BermudanSwaptionParams {
        id: "BERM-LSMC-BENCH".into(),
        option_type: OptionType::Call,
        notional: Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        strike: 0.03,
        underlying_start_date: swap_start,
        underlying_maturity: swap_end,
        exercise_schedule: BermudanSchedule::co_terminal(
            first_exercise,
            swap_end,
            Tenor::semi_annual(),
        )
        .expect("valid Bermudan schedule"),
        discount_curve_id: "USD-OIS".into(),
        forward_curve_id: "USD-OIS".into(),
        vol_surface_id: "USD-VOL".into(),
    })
    .expect("valid Bermudan swaption")
}

pub fn build_market(as_of: Date) -> MarketContext {
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([
            (0.0, 1.0),
            (0.5, 0.985),
            (1.0, 0.97),
            (2.0, 0.94),
            (5.0, 0.85),
            (10.0, 0.70),
        ])
        .interp(InterpStyle::LogLinear)
        .day_count(DayCount::Act365F)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("Valid curve");

    let (kappa, sigma) = hw1f_scalar_keys("USD-OIS");
    MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
        .insert_price(kappa, MarketScalar::unitless(0.03).expect("HW1F kappa"))
        .insert_price(sigma, MarketScalar::unitless(0.01).expect("HW1F sigma"))
}

pub fn lsmc_pricer(num_paths: usize, base_steps: Option<usize>) -> BermudanSwaptionPricer {
    BermudanSwaptionPricer::lsmc_with_config(BermudanSwaptionPricerConfig {
        mc: Some(Hw1fMcConfig {
            num_paths,
            seed: 42,
            antithetic: true,
            min_steps_between_events: 4,
            basis_degree: 2,
            oos_lsmc: true,
        }),
        mc_base_steps: base_steps,
        ..Default::default()
    })
}
