//! Shared Bermudan contract and flat-market inputs for LMM calibration.

use finstack_quant_cashflows::builder::FloatingLegCompounding;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, Tenor};
use finstack_quant_core::market_data::surfaces::{
    VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_models::types::OptionType;
use finstack_quant_valuations_rates::swaption::{BermudanSchedule, BermudanSwaption};
use time::Month;

pub(super) const SURFACE_VOL: f64 = 0.22;

pub(super) fn test_swaption() -> BermudanSwaption {
    let swap_start = Date::from_calendar_date(2026, Month::January, 17).expect("swap start");
    let swap_end = Date::from_calendar_date(2032, Month::January, 17).expect("swap end");
    let schedule = BermudanSchedule::new(
        (2028..2032)
            .map(|year| Date::from_calendar_date(year, Month::January, 17).expect("exercise date"))
            .collect(),
    );
    let mut swaption = BermudanSwaption::new(
        finstack_quant_valuations_rates::swaption::BermudanSwaptionParams {
            id: "BERM-LMM-CAL".into(),
            option_type: OptionType::Call,
            notional: Money::from((10_000_000_i64, Currency::USD)),
            strike: 0.03,
            underlying_start_date: swap_start,
            underlying_maturity: swap_end,
            exercise_schedule: schedule,
            discount_curve_id: "D".into(),
            forward_curve_id: "D".into(),
            vol_surface_id: "USD-SWPNVOL".into(),
        },
    )
    .expect("Bermudan swaption");
    swaption.underlying_fixed_leg.frequency = Tenor::annual();
    swaption.underlying_float_leg.frequency = Tenor::annual();
    swaption.underlying_float_leg.day_count = swaption.underlying_fixed_leg.day_count;
    // A neutral single-curve ID represents simple tenor forwards without
    // selecting registered overnight-index compounding conventions.
    swaption.underlying_float_leg.compounding = FloatingLegCompounding::Simple;
    swaption.underlying_fixed_leg.business_day_convention =
        finstack_quant_core::dates::BusinessDayConvention::Unadjusted;
    swaption.underlying_float_leg.business_day_convention =
        finstack_quant_core::dates::BusinessDayConvention::Unadjusted;
    swaption
        .instrument_pricing_overrides
        .model_config
        .lmm_bermudan = Some(
        finstack_quant_valuations_rates::swaption::LmmBermudanConfig {
            displacement: 0.0,
            loading_profile:
                finstack_quant_valuations_rates::swaption::LmmLoadingProfile::LinearTwoFactorV1,
            train_groups: 2_000,
            price_groups: 2_000,
            seed: 42,
            antithetic: true,
            min_steps_between_events: 4,
            basis_degree: 3,
            oos_lsmc: true,
        },
    );
    swaption
}

pub(super) fn test_discount_curve(as_of: Date, curve_id: &str) -> DiscountCurve {
    DiscountCurve::builder(curve_id)
        .base_date(as_of)
        .knots([
            (0.0, 1.0),
            (1.0, 0.9704455335485082),
            (3.0, 0.9139311852712282),
            (6.0, 0.835270211411272),
            (12.0, 0.697676326071031),
        ])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve")
}

pub(super) fn test_surface(as_of: Date) -> VolSurface {
    VolSurface::builder("USD-SWPNVOL")
        .expiry_clock(
            finstack_quant_core::dates::VolatilityClock::new(
                as_of,
                finstack_quant_core::dates::DayCount::Act365F,
                Default::default(),
            )
            .expect("source clock"),
        )
        .expiries(&[0.001, 12.0])
        .secondary_values(&[0.001, 0.20])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&[SURFACE_VOL, SURFACE_VOL])
        .row(&[SURFACE_VOL, SURFACE_VOL])
        .build()
        .expect("swaption surface")
}
