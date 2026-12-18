//! Theta for path-dependent equity products whose fixings fall inside the roll.
//!
//! Validate the actual observations supplied by the production roll and
//! its zero-cash theta decomposition. Monte Carlo references below use a
//! separate NumPy implementation of the Philox4x32-10 base streams,
//! Box–Muller shocks, exact GBM at the fixing dates and Hagan–West discount
//! factors. They check the realized 2,000 antithetic pairs in USD at 1e-9
//! relative tolerance. The capped cliquet also has a path-independent value.

use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::surfaces::{
    VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_valuations::instruments::equity::autocallable::Autocallable;
use finstack_quant_valuations::instruments::equity::cliquet_option::CliquetOption;
use finstack_quant_valuations::instruments::exotics::asian_option::AsianOption;
use finstack_quant_valuations::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations::metrics::MetricId;
use time::macros::date;

const SPOT: f64 = 100.0;

/// Flat 20% vol, 1% dividend yield and a 3% discount curve under the ids the
/// equity examples use.
fn market(as_of: Date) -> MarketContext {
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (1.0, 0.97), (2.0, 0.94), (5.0, 0.86)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    let surface = VolSurface::builder("SPX-VOL")
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&[0.25, 0.5, 1.0, 2.0])
        .secondary_values(&[60.0, 80.0, 100.0, 120.0, 140.0])
        .row(&[0.20; 5])
        .row(&[0.20; 5])
        .row(&[0.20; 5])
        .row(&[0.20; 5])
        .build()
        .expect("surface");
    MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
        .insert_surface(surface)
        .insert_price(
            "SPX-SPOT",
            MarketScalar::unitless(SPOT).expect("valid scalar"),
        )
        .insert_price(
            "SPX-DIV",
            MarketScalar::unitless(0.01).expect("valid scalar"),
        )
}

fn check_one_day_roll(
    instrument: &dyn Instrument,
    as_of: Date,
    rolled: Date,
) -> (Box<dyn Instrument>, f64, f64) {
    let opening = market(as_of);
    let result = instrument
        .price_with_metrics(
            &opening,
            as_of,
            &[
                MetricId::Theta,
                MetricId::ThetaCarry,
                MetricId::ThetaRollDown,
            ],
            PricingOptions::default(),
        )
        .expect("theta prices");
    assert_eq!(result.measures[&MetricId::ThetaPeriodDays], 1.0);
    assert_eq!(result.measures[&MetricId::ThetaCarry], 0.0);
    assert_eq!(
        result.measures[&MetricId::Theta],
        result.measures[&MetricId::ThetaRollDown]
    );

    let observed = instrument
        .theta_observed_state(&opening, as_of, rolled, instrument.default_model())
        .expect("resolve observations")
        .expect("fixing crossed");
    let rolled_market = opening.condition(rolled).expect("roll market");
    assert!(
        instrument.value(&rolled_market, rolled).is_err(),
        "missing fixing must fail ordinary pricing"
    );
    let rolled_pv = observed
        .value(&rolled_market, rolled)
        .expect("production state covers every required fixing");
    (
        observed,
        result.measures[&MetricId::Theta],
        rolled_pv.amount(),
    )
}

#[test]
fn asian_theta_records_the_held_spot_for_a_fixing_inside_the_roll() {
    let as_of = date!(2024 - 01 - 30);
    let mut option = AsianOption::example().expect("example asian option");
    option.strike = SPOT;
    let (observed, theta, pv) = check_one_day_roll(&option, as_of, date!(2024 - 01 - 31));
    // Offline Turnbull–Wakeman: use the pairwise GBM covariance of the
    // remaining fixings, Hagan–West discount factors and the observed
    // Jan 31 level. USD tolerances allow numerical moment matching error.
    assert!((pv - 300_915.094_476_410_5).abs() < 1e-6, "{pv}");
    assert!((theta - (-3_590.742_008_388_422)).abs() < 1e-6, "{theta}");
    let rolled = observed
        .as_any()
        .downcast_ref::<AsianOption>()
        .expect("Asian state");
    assert_eq!(rolled.past_fixings, [(date!(2024 - 01 - 31), SPOT)]);
}

#[test]
fn rolled_asian_rejects_an_unrepresentable_positive_premium() {
    let as_of = date!(2024 - 01 - 30);
    let rolled = date!(2024 - 01 - 31);
    let mut option = AsianOption::example().expect("example asian option");
    // At spot 100 the remaining lognormal tail above 4,500 has positive
    // probability, but its discounted premium is below binary64 range.
    option.strike = 4_500.0;
    option.past_fixings = vec![(rolled, SPOT)];
    let rolled_market = market(as_of).condition(rolled).expect("condition market");
    let error = option
        .value(&rolled_market, rolled)
        .expect_err("premium underflow");
    assert_eq!(error.kind(), finstack_quant_core::ErrorKind::Computation);
    assert!(error.to_string().contains("discounted Asian price"));
}

#[test]
fn autocallable_theta_records_strike_level_and_fixing_inside_the_roll() {
    let as_of = date!(2024 - 03 - 28);
    let mut note = Autocallable::example().expect("example autocallable");
    note.initial_level = None;
    note.instrument_pricing_overrides.model_config.mc_paths = Some(2_000);
    let (observed, theta, pv) = check_one_day_roll(&note, as_of, date!(2024 - 03 - 29));
    // The held spot meets the first call barrier exactly. Redemption
    // settles on March 29, leaving no note value after the roll.
    assert_eq!(pv, 0.0);
    // Offline seed 0x678c7e6bcf9831fa, 192 uniform steps plus three
    // intermediate observations. Across 4,000 paths principal payments
    // number [2000, 892, 292, 816] and coupons [4000, 2000, 1099, 779].
    let expected = -103_162.411_942_095_15_f64;
    assert!((theta - expected).abs() <= 1e-9 * expected.abs(), "{theta}");
    let rolled = observed
        .as_any()
        .downcast_ref::<Autocallable>()
        .expect("autocall state");
    assert_eq!(rolled.initial_level, Some(SPOT));
    assert_eq!(rolled.past_fixings, [(date!(2024 - 03 - 29), SPOT)]);
}

#[test]
fn cliquet_theta_records_the_held_spot_for_a_reset_on_the_valuation_date() {
    let as_of = date!(2024 - 03 - 29);
    let mut option = CliquetOption::example().expect("example cliquet");
    option.initial_level = Some(95.0);
    option.past_fixings.clear();
    option.instrument_pricing_overrides.model_config.mc_paths = Some(2_000);
    let (observed, theta, pv) = check_one_day_roll(&option, as_of, date!(2024 - 03 - 30));
    // Offline seed 0xe31862de052ad2b4. A 5% locked return plus three
    // independent 0–5% call spreads on quarterly spot ratios. The first
    // remaining period shortens from 91 to 90 days over the roll.
    let expected = -1.463_871_746_746_396_2_f64;
    assert!((pv - 10_860.532_163_797_156).abs() <= 1e-9, "{pv}");
    assert!((theta - expected).abs() <= 1e-9 * expected.abs(), "{theta}");
    let rolled = observed
        .as_any()
        .downcast_ref::<CliquetOption>()
        .expect("cliquet state");
    assert_eq!(rolled.initial_level, Some(95.0));
    assert_eq!(rolled.past_fixings, [(as_of, SPOT)]);
}

#[test]
fn cliquet_theta_after_the_first_reset_locks_the_global_cap() {
    let mut option = CliquetOption::example().expect("example cliquet");
    option.initial_level = Some(95.0);
    option.global_cap = 0.025;
    let (_, theta, pv) = check_one_day_roll(&option, date!(2024 - 03 - 29), date!(2024 - 03 - 30));
    // The first 5% locked gain exceeds the 2.5% global cap. The 0% local
    // floor guarantees USD 2,500 on Dec 31 on every remaining path.
    // Offline Hagan–West discounting at 277 and 276 ACT/365F days.
    assert!((pv - 2_443.264_131_518_295).abs() < 1e-9, "{pv}");
    assert!((theta - 0.202_280_254_645_326_73).abs() < 1e-9, "{theta}");
}
