//! Theta for path-dependent equity products whose fixings fall inside the roll.
//!
//! Validate the actual observations supplied by the production roll and
//! its zero-cash theta decomposition. Independent references for the
//! autocallable and cliquet tests use fixed regression pins (converged
//! 2,000,000-path antithetic GBM for the autocallable, and exact closed-form
//! Black-Scholes call-spread expectations for the cliquet, using production
//! default MC settings).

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
        .expiry_clock(finstack_quant_valuations_test_support::volatility::act365f_clock(as_of))
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        // The first live observation can be one ACT/365F day away.
        .expiries(&[0.001, 0.25, 0.5, 1.0, 2.0])
        .secondary_values(&[60.0, 80.0, 100.0, 120.0, 140.0])
        .row(&[0.20; 5])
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

/// `cash` is what the contract pays on `rolled` at the held level.
fn check_one_day_roll(
    instrument: &dyn Instrument,
    as_of: Date,
    rolled: Date,
    cash: f64,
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
    assert_eq!(result.get_measures()[&MetricId::ThetaPeriodDays], 1.0);
    assert_eq!(result.get_measures()[&MetricId::ThetaCarry], cash);
    assert_eq!(
        result.get_measures()[&MetricId::Theta],
        result.get_measures()[&MetricId::ThetaRollDown] + cash
    );

    let observed = instrument
        .theta_observed_state(&opening, as_of, rolled, instrument.default_model())
        .expect("resolve observations")
        .expect("fixing crossed");
    let mut rolled_market = opening.condition(rolled).expect("roll market");
    rolled_market
        .roll_volatility_clocks(as_of, rolled)
        .expect("hold quoted tenors");
    assert!(
        instrument.value(&rolled_market, rolled).is_err(),
        "missing fixing must fail ordinary pricing"
    );
    let rolled_pv = observed
        .value(&rolled_market, rolled)
        .expect("production state covers every required fixing");
    (
        observed,
        result.get_measures()[&MetricId::Theta],
        rolled_pv.amount(),
    )
}

#[test]
fn asian_theta_records_the_held_spot_for_a_fixing_inside_the_roll() {
    let as_of = date!(2024 - 01 - 30);
    let mut option = AsianOption::example().expect("example asian option");
    option.strike = SPOT;
    let (observed, theta, pv) = check_one_day_roll(&option, as_of, date!(2024 - 01 - 31), 0.0);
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
    option
        .instrument_pricing_overrides
        .model_config
        .vol_surface_extrapolation =
        finstack_quant_valuations::instruments::pricing_overrides::VolSurfaceExtrapolation::Clamp;
    option.past_fixings = vec![(rolled, SPOT)];
    let mut rolled_market = market(as_of).condition(rolled).expect("condition market");
    rolled_market
        .roll_volatility_clocks(as_of, rolled)
        .expect("hold quoted tenors");
    let error = option
        .value(&rolled_market, rolled)
        .expect_err("premium underflow");
    assert_eq!(error.kind(), finstack_quant_core::ErrorKind::Computation);
    assert!(error.to_string().contains("discounted Asian price"));
}

#[test]
fn autocallable_theta_rejects_synthesizing_unrecorded_fixings_on_roll() {
    let as_of = date!(2024 - 03 - 28);
    let rolled = date!(2024 - 03 - 29);
    let mut note = Autocallable::example().expect("example autocallable");
    note.initial_level = None;
    note.strike_setting_date = Some(as_of);
    note.instrument_pricing_overrides = note
        .instrument_pricing_overrides
        .with_mc_paths(100_000)
        .with_mc_seed_scenario("base");
    let opening = market(as_of);
    assert!(
        note.theta_observed_state(&opening, as_of, rolled, note.default_model())
            .expect("no synthetic observation")
            .is_none(),
        "autocallable must not fabricate unrecorded fixings from held spot"
    );
    let mut rolled_market = opening.condition(rolled).expect("roll market");
    rolled_market
        .roll_volatility_clocks(as_of, rolled)
        .expect("hold quoted tenors");
    assert!(
        note.value(&rolled_market, rolled).is_err(),
        "missing fixing must fail ordinary pricing"
    );
    // Explicitly recorded strike and call-barrier fixing settle at par + 2% coupon.
    note.initial_level = Some(SPOT);
    note.past_fixings = vec![(rolled, SPOT)];
    note.observations[0].coupon_status =
        Some(finstack_quant_valuations::instruments::PaymentDisposition::Discharged);
    note.principal_status =
        Some(finstack_quant_valuations::instruments::PaymentDisposition::Discharged);
    assert_eq!(
        note.value(&rolled_market, rolled)
            .expect("settled")
            .amount(),
        0.0
    );
}

fn cliquet_roll_after_observation(option: &CliquetOption) -> (f64, f64) {
    let as_of = date!(2024 - 03 - 29);
    let opening = market(as_of);
    let result = option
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
        .expect("theta after the recorded reset");
    assert_eq!(result.get_measures()[&MetricId::ThetaPeriodDays], 1.0);
    assert_eq!(result.get_measures()[&MetricId::ThetaCarry], 0.0);
    assert_eq!(
        result.get_measures()[&MetricId::Theta],
        result.get_measures()[&MetricId::ThetaRollDown]
    );
    let rolled = date!(2024 - 03 - 30);
    let mut rolled_market = opening.condition(rolled).expect("roll market");
    rolled_market
        .roll_volatility_clocks(as_of, rolled)
        .expect("hold quoted tenors");
    let pv = option
        .value(&rolled_market, rolled)
        .expect("known fixing covers the roll");
    (result.get_measures()[&MetricId::Theta], pv.amount())
}

#[test]
fn cliquet_theta_requires_opening_history_and_does_not_synthesize_resets() {
    let as_of = date!(2024 - 03 - 29);
    let mut option = CliquetOption::example().expect("example cliquet");
    option.initial_level = Some(95.0);
    option.past_fixings.clear();
    option.instrument_pricing_overrides = option
        .instrument_pricing_overrides
        .with_mc_paths(100_000)
        .with_mc_seed_scenario("base");
    let before = date!(2024 - 03 - 28);
    let opening = market(before);
    assert!(option.value(&market(as_of), as_of).is_err());
    assert!(
        option
            .theta_observed_state(&opening, before, as_of, option.default_model())
            .expect("no synthetic observation")
            .is_none(),
        "cliquet must not fabricate unrecorded reset fixings from held spot"
    );

    option.past_fixings = vec![(as_of, SPOT)];
    let (theta, pv) = cliquet_roll_after_observation(&option);
    // Fresh Mar 29 close. The first live period shortens from 91 to 90
    // days. Closed-form spreads give opening USD 10,818.11431948239.
    // The paired PV standard error is USD 4.062. For theta, 36- and
    // 64-point Gauss–Legendre quadrature split at both cap and floor
    // crossings of each antithetic pair gives USD 0.0128484 standard
    // error on 100,000 paired differences. USD 0.08 covers six SE.
    let expected_pv = 10_816.498_849_073_478_f64;
    let expected_theta = -1.615_470_408_900_364_4_f64;
    assert!((pv - expected_pv).abs() <= 30.0, "{pv}");
    assert!((theta - expected_theta).abs() <= 0.08, "{theta}");
}

#[test]
fn cliquet_theta_after_the_first_reset_locks_the_global_cap() {
    let mut option = CliquetOption::example().expect("example cliquet");
    option.initial_level = Some(95.0);
    option.global_cap = 0.025;
    option.past_fixings = vec![(date!(2024 - 03 - 29), SPOT)];
    option.instrument_pricing_overrides = option
        .instrument_pricing_overrides
        .with_mc_paths(100_000)
        .with_mc_seed_scenario("base");
    let (theta, pv) = cliquet_roll_after_observation(&option);
    // The first 5% locked gain exceeds the 2.5% global cap. The 0% local
    // floor guarantees USD 2,500 on Dec 31 on every remaining path.
    // Offline Hagan–West discounting at 277 and 276 ACT/365F days.
    assert!((pv - 2_443.264_131_518_295).abs() < 1e-9, "{pv}");
    assert!((theta - 0.202_280_254_645_326_73).abs() < 1e-9, "{theta}");
}
