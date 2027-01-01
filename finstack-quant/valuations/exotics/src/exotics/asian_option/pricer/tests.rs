use super::inputs::{gbm_schedule, live_inputs};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_models::monte_carlo::payoff::asian::Asian;
use finstack_quant_models::monte_carlo::pricer::path_dependent::{
    PathDependentPricer, PathDependentPricerConfig,
};
use finstack_quant_models::monte_carlo::process::gbm::{GbmParams, GbmProcess};
use finstack_quant_valuations_core::pricer::{
    InstrumentType, ModelKey, Pricer, PricerKey, PricingError,
};

use super::*;
use crate::exotics::asian_option::AsianOption;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, DayCountContext};
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::surfaces::{
    VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, InstrumentId, PriceId};
use finstack_quant_models::closed_form::asian_option_price;
use finstack_quant_models::monte_carlo::payoff::asian::AveragingMethod;
use finstack_quant_models::types::OptionType;
use finstack_quant_valuations_core::instruments::Instrument;
use time::Month;

fn date(year: i32, month: u8, day: u8) -> Date {
    Date::from_calendar_date(year, Month::try_from(month).expect("valid month"), day)
        .expect("valid date")
}

fn market(as_of: Date, spot: f64, vol: f64, rate: f64, div_yield: f64) -> MarketContext {
    let discount = DiscountCurve::from_zero_rates(
        "USD-OIS",
        as_of,
        &[(5.0, rate)],
        finstack_quant_core::math::Compounding::Continuous,
        DayCount::Act365F,
        InterpStyle::LogLinear,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
    )
    .expect("discount curve");

    let vol_surface = VolSurface::builder("SPX-VOL")
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&[0.25, 0.5, 1.0, 2.0])
        .secondary_values(&[80.0, 90.0, 100.0, 110.0, 120.0])
        .row(&[vol, vol, vol, vol, vol])
        .row(&[vol, vol, vol, vol, vol])
        .row(&[vol, vol, vol, vol, vol])
        .row(&[vol, vol, vol, vol, vol])
        .build()
        .expect("vol surface");

    MarketContext::new()
        .insert(discount)
        .expect("insert market curve")
        .insert_surface(vol_surface)
        .insert_price(
            "SPX-SPOT",
            MarketScalar::unitless(spot).expect("valid scalar"),
        )
        .insert_price(
            "SPX-DIV",
            MarketScalar::unitless(div_yield).expect("valid scalar"),
        )
}

fn market_without_vol(as_of: Date, spot: f64, rate: f64, div_yield: f64) -> MarketContext {
    let discount = DiscountCurve::from_zero_rates(
        "USD-OIS",
        as_of,
        &[(5.0, rate)],
        finstack_quant_core::math::Compounding::Continuous,
        DayCount::Act365F,
        InterpStyle::LogLinear,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
    )
    .expect("discount curve");

    MarketContext::new()
        .insert(discount)
        .expect("insert market curve")
        .insert_price(
            "SPX-SPOT",
            MarketScalar::unitless(spot).expect("valid scalar"),
        )
        .insert_price(
            "SPX-DIV",
            MarketScalar::unitless(div_yield).expect("valid scalar"),
        )
}

fn asian_option(
    averaging: AveragingMethod,
    option_type: OptionType,
    expiry: Date,
    strike: f64,
    fixing_dates: Vec<Date>,
) -> AsianOption {
    AsianOption::builder()
        .id(InstrumentId::new("ASIAN-TEST"))
        .underlying_ticker("SPX".to_string())
        .strike(strike)
        .option_type(option_type)
        .position(finstack_quant_valuations_core::instruments::Position::Long)
        .averaging_method(averaging)
        .expiry(expiry)
        .fixing_authority_opt(Some(
            finstack_quant_core::market_data::scalars::SeriesAuthority {
                source: "official".into(),
                version: "final".into(),
                basis: "close".into(),
            },
        ))
        .mc_estimator_opt(Some(
            crate::exotics::asian_option::types::AsianMcEstimator::PlainGbm,
        ))
        .fixing_dates(fixing_dates)
        .quantity(1.0)
        .currency(Currency::USD)
        .day_count(DayCount::Act365F)
        .discount_curve_id(CurveId::new("USD-OIS"))
        .spot_id("SPX-SPOT".into())
        .vol_surface_id(CurveId::new("SPX-VOL"))
        .div_yield_id_opt(Some(PriceId::new("SPX-DIV")))
        .attributes(Default::default())
        .build()
        .expect("asian option")
}

#[test]
fn geometric_pricer_matches_kemna_vorst_call_benchmark() {
    let as_of = date(2025, 1, 2);
    let expiry = date(2026, 1, 2);
    let fixing_dates = vec![
        date(2025, 4, 2),
        date(2025, 7, 2),
        date(2025, 10, 2),
        date(2026, 1, 2),
    ];

    let spot = 100.0;
    let strike = 100.0;
    let vol = 0.20;
    let rate = 0.05;
    let div_yield = 0.00;

    let market = market(as_of, spot, vol, rate, div_yield);
    let option = asian_option(
        AveragingMethod::Geometric,
        OptionType::Call,
        expiry,
        strike,
        fixing_dates,
    );

    let pv = option.value(&market, as_of).expect("asian pv").amount();

    // Offline Kemna-Vorst USD call, dated Act/365F fixings at days
    // 90,181,273,365. Roundoff tolerance for the analytic price.
    let expected_money = 6.708_019_814_447_597;

    assert!((pv - expected_money).abs() < 1e-12);
}

/// `model_config.mc_antithetic` must reach the Asian Monte Carlo engine
/// through the shared `merged_path_config`: toggling it changes the
/// simulated streams, so the PV moves, while both estimates stay within
/// Monte Carlo noise of the discrete-fixing geometric (Kemna-Vorst) price.
///
/// Tolerance: the discounted ATM 1y geometric-Asian payoff has a standard
/// deviation below 7, so 20,000 estimators give a standard error below
/// 0.05; 0.2 is four standard errors.
#[test]
fn asian_honours_mc_antithetic() {
    let as_of = date(2025, 1, 2);
    let expiry = date(2026, 1, 2);
    let fixing_dates = vec![
        date(2025, 4, 2),
        date(2025, 7, 2),
        date(2025, 10, 2),
        date(2026, 1, 2),
    ];
    let (spot, strike, vol, rate) = (100.0, 100.0, 0.20, 0.05);
    let market = market(as_of, spot, vol, rate, 0.0);
    let mut option = asian_option(
        AveragingMethod::Geometric,
        OptionType::Call,
        expiry,
        strike,
        fixing_dates,
    );
    option.instrument_pricing_overrides.model_config.mc_paths = Some(20_000);

    let pv_with = |antithetic: bool| {
        let mut inst = option.clone();
        inst.instrument_pricing_overrides.model_config.mc_antithetic = Some(antithetic);
        AsianOptionMcPricer::new()
            .price_internal(&inst, &market, as_of)
            .expect("mc price")
            .amount()
    };
    let plain = pv_with(false);
    let antithetic = pv_with(true);

    // Same Kemna-Vorst benchmark as the analytic call.
    let reference = 6.708_019_814_447_597;

    assert_ne!(
        plain.to_bits(),
        antithetic.to_bits(),
        "mc_antithetic must change the simulated streams"
    );
    for pv in [plain, antithetic] {
        assert!(
            (pv - reference).abs() < 0.2,
            "MC geometric Asian {pv} outside 4 standard errors of {reference}"
        );
    }
}

#[test]
fn geometric_pricer_matches_kemna_vorst_put_benchmark() {
    let as_of = date(2025, 1, 2);
    let expiry = date(2026, 1, 2);
    let fixing_dates = vec![date(2025, 6, 2), date(2026, 1, 2)];

    let spot = 100.0;
    let strike = 110.0;
    let vol = 0.25;
    let rate = 0.03;
    let div_yield = 0.01;

    let market = market(as_of, spot, vol, rate, div_yield);
    let option = asian_option(
        AveragingMethod::Geometric,
        OptionType::Put,
        expiry,
        strike,
        fixing_dates,
    );

    let pv = option.value(&market, as_of).expect("asian pv").amount();

    // Offline Kemna-Vorst USD put at days 151 and 365 with 1% dividends.
    let expected_money = 12.801499012366174;

    assert!((pv - expected_money).abs() < 1e-12);
}

#[test]
fn turnbull_wakeman_respects_fully_realized_average_payoff() {
    let as_of = date(2025, 7, 1);
    let expiry = date(2025, 12, 31);
    let fixing_dates = vec![
        date(2025, 1, 31),
        date(2025, 2, 28),
        date(2025, 3, 31),
        date(2025, 4, 30),
        date(2025, 5, 31),
        date(2025, 6, 30),
    ];

    let mut option = asian_option(
        AveragingMethod::Arithmetic,
        OptionType::Call,
        expiry,
        100.0,
        fixing_dates.clone(),
    );
    option.past_fixings = fixing_dates
        .iter()
        .copied()
        .zip([102.0, 101.0, 103.0, 104.0, 100.0, 105.0])
        .collect();

    let market = market(as_of, 100.0, 0.20, 0.05, 0.0);
    let pv = option.value(&market, as_of).expect("asian pv").amount();

    // USD 2.50 locked in, paid 183 days later at 5% continuous.
    let expected_money = 2.438107780668132;

    assert!((pv - expected_money).abs() < 1e-12);
}

#[test]
fn mc_pricer_expired_uses_realized_arithmetic_average() {
    let as_of = date(2025, 6, 30);
    let fixing_dates = vec![date(2025, 4, 30), date(2025, 5, 31), date(2025, 6, 30)];
    let mut option = asian_option(
        AveragingMethod::Arithmetic,
        OptionType::Call,
        as_of,
        100.0,
        fixing_dates.clone(),
    );
    option.past_fixings = fixing_dates
        .iter()
        .copied()
        .zip([90.0, 110.0, 120.0])
        .collect();
    option.payment_status =
        Some(finstack_quant_valuations_core::instruments::PaymentDisposition::Pending);

    let pv = AsianOptionMcPricer::new()
        .price_internal(&option, &market(as_of, 999.0, 0.20, 0.05, 0.0), as_of)
        .expect("expired MC price")
        .amount();

    let expected = 6.666666666666667;
    assert!((pv - expected).abs() < 1e-12);
}

#[test]
fn mc_pricer_expired_without_fixings_errors() {
    let as_of = date(2025, 6, 30);
    let mut option = asian_option(
        AveragingMethod::Geometric,
        OptionType::Put,
        as_of,
        100.0,
        vec![date(2025, 3, 31), date(2025, 6, 30)],
    );
    option.payment_status =
        Some(finstack_quant_valuations_core::instruments::PaymentDisposition::Pending);

    let err = AsianOptionMcPricer::new()
        .price_internal(&option, &market(as_of, 80.0, 0.20, 0.05, 0.0), as_of)
        .expect_err("expired Asian option must require realized fixings");
    assert!(err.to_string().contains("missing a past fixing"));
}

#[test]
fn mc_price_dyn_wraps_market_data_errors() {
    let as_of = date(2025, 1, 2);
    let expiry = date(2025, 7, 2);
    let option = asian_option(
        AveragingMethod::Arithmetic,
        OptionType::Call,
        expiry,
        100.0,
        vec![date(2025, 3, 2), expiry],
    );

    let err = AsianOptionMcPricer::new()
        .price_dyn(&option, &market_without_vol(as_of, 100.0, 0.05, 0.0), as_of)
        .expect_err("missing vol surface should be wrapped");
    assert!(err.to_string().contains("SPX-VOL"));
}

#[test]
fn analytical_geometric_expired_uses_realized_average_and_ignores_spot() {
    let as_of = date(2025, 6, 30);
    let fixing_dates = vec![date(2025, 5, 31), as_of];
    let mut option = asian_option(
        AveragingMethod::Geometric,
        OptionType::Call,
        as_of,
        100.0,
        fixing_dates.clone(),
    );
    option.past_fixings = fixing_dates.iter().copied().zip([100.0, 121.0]).collect();
    option.payment_status =
        Some(finstack_quant_valuations_core::instruments::PaymentDisposition::Pending);

    let pricer = AsianOptionAnalyticalGeometricPricer;
    let low_spot_pv = pricer
        .price_dyn(&option, &market(as_of, 50.0, 0.20, 0.05, 0.0), as_of)
        .expect("expired geometric Asian price at low current spot")
        .value
        .amount();
    let high_spot_pv = pricer
        .price_dyn(&option, &market(as_of, 999.0, 0.20, 0.05, 0.0), as_of)
        .expect("expired geometric Asian price at high current spot")
        .value
        .amount();

    // sqrt(100 * 121) = 110, so the realized call payoff is exactly 10.
    assert!(
        (low_spot_pv - 10.0).abs() < 1e-12,
        "expired geometric payoff should be 10, got {low_spot_pv}"
    );
    assert!(
        (high_spot_pv - low_spot_pv).abs() < 1e-12,
        "expired geometric payoff must ignore current spot: low={low_spot_pv}, high={high_spot_pv}"
    );
}

#[test]
fn analytical_geometric_expired_without_fixings_errors() {
    let as_of = date(2025, 6, 30);
    let mut option = asian_option(
        AveragingMethod::Geometric,
        OptionType::Call,
        as_of,
        100.0,
        vec![date(2025, 3, 31), date(2025, 6, 30)],
    );
    option.payment_status =
        Some(finstack_quant_valuations_core::instruments::PaymentDisposition::Pending);

    let err = AsianOptionAnalyticalGeometricPricer
        .price_dyn(&option, &market(as_of, 125.0, 0.20, 0.05, 0.0), as_of)
        .expect_err("expired Asian option must require realized fixings");
    assert!(err.to_string().contains("missing a past fixing"));
}

#[test]
fn analytical_geometric_price_dyn_wraps_market_data_errors() {
    let as_of = date(2025, 1, 2);
    let expiry = date(2025, 7, 2);
    let option = asian_option(
        AveragingMethod::Geometric,
        OptionType::Call,
        expiry,
        100.0,
        vec![date(2025, 3, 2), expiry],
    );

    let err = AsianOptionAnalyticalGeometricPricer
        .price_dyn(&option, &market_without_vol(as_of, 100.0, 0.05, 0.0), as_of)
        .expect_err("missing vol surface should be wrapped");
    assert!(err.to_string().contains("SPX-VOL"));
}

#[test]
fn analytical_geometric_prices_seasoned_option() {
    let as_of = date(2025, 7, 1);
    let expiry = date(2025, 12, 31);
    let fixing_dates = vec![
        date(2025, 1, 31),
        date(2025, 3, 31),
        date(2025, 6, 30),
        date(2025, 9, 30),
        expiry,
    ];

    let mut option = asian_option(
        AveragingMethod::Geometric,
        OptionType::Call,
        expiry,
        100.0,
        fixing_dates.clone(),
    );
    option.past_fixings = fixing_dates
        .iter()
        .take(3)
        .copied()
        .zip([101.0, 103.0, 102.0])
        .collect();

    let res = AsianOptionAnalyticalGeometricPricer
        .price_dyn(&option, &market(as_of, 100.0, 0.20, 0.05, 0.0), as_of)
        .expect("seasoned geometric analytical pricing should succeed");
    assert!(res.value.amount() > 0.0 && res.value.amount().is_finite());
}

#[test]
fn turnbull_wakeman_all_fixings_past_put_discounts_deterministic_payoff() {
    let as_of = date(2025, 7, 1);
    let expiry = date(2025, 12, 31);
    let fixing_dates = vec![
        date(2025, 1, 31),
        date(2025, 2, 28),
        date(2025, 3, 31),
        date(2025, 4, 30),
        date(2025, 5, 31),
        date(2025, 6, 30),
    ];

    let mut option = asian_option(
        AveragingMethod::Arithmetic,
        OptionType::Put,
        expiry,
        100.0,
        fixing_dates.clone(),
    );
    option.past_fixings = fixing_dates
        .iter()
        .copied()
        .zip([92.0, 95.0, 97.0, 96.0, 94.0, 98.0])
        .collect();

    let market = market(as_of, 100.0, 0.20, 0.05, 0.0);
    let pv = AsianOptionSemiAnalyticalTwPricer
        .price_dyn(&option, &market, as_of)
        .expect("deterministic TW price")
        .value
        .amount();

    // Six observed levels give a put payout of 14/3 due in 183 days.
    let expected = 4.551134523913851;

    assert!((pv - expected).abs() < 1e-12);
}

#[test]
fn turnbull_wakeman_negative_effective_strike_call_uses_forward_average_branch() {
    let as_of = date(2025, 4, 2);
    let expiry = date(2025, 10, 2);
    let fixing_dates = vec![
        date(2025, 1, 2),
        date(2025, 2, 2),
        date(2025, 3, 2),
        date(2025, 4, 2),
        date(2025, 5, 2),
        date(2025, 6, 2),
        date(2025, 7, 2),
        date(2025, 8, 2),
        date(2025, 9, 2),
        date(2025, 10, 2),
    ];

    let mut option = asian_option(
        AveragingMethod::Arithmetic,
        OptionType::Call,
        expiry,
        100.0,
        fixing_dates.clone(),
    );
    option.past_fixings = fixing_dates
        .iter()
        .take(4)
        .copied()
        .zip([250.0, 240.0, 260.0, 255.0])
        .collect();

    let market = market(as_of, 100.0, 0.20, 0.05, 0.01);
    let pv = AsianOptionSemiAnalyticalTwPricer
        .price_dyn(&option, &market, as_of)
        .expect("deep ITM TW price")
        .value
        .amount();

    // Four observed and six outstanding levels. Offline discounted
    // forward average with 4% net carry, 5% payment rate, Act/365F.
    let expected = 59.691200627333494;

    assert!((pv - expected).abs() < 1e-12);
}

#[test]
fn turnbull_wakeman_negative_effective_strike_put_is_outside_support() {
    let as_of = date(2025, 4, 2);
    let expiry = date(2025, 10, 2);
    let fixing_dates = vec![
        date(2025, 1, 2),
        date(2025, 2, 2),
        date(2025, 3, 2),
        date(2025, 4, 2),
        date(2025, 5, 2),
        date(2025, 6, 2),
        date(2025, 7, 2),
        date(2025, 8, 2),
        date(2025, 9, 2),
        date(2025, 10, 2),
    ];

    let mut option = asian_option(
        AveragingMethod::Arithmetic,
        OptionType::Put,
        expiry,
        100.0,
        fixing_dates.clone(),
    );
    option.past_fixings = fixing_dates
        .iter()
        .take(4)
        .copied()
        .zip([250.0, 240.0, 260.0, 255.0])
        .collect();

    let pv = AsianOptionSemiAnalyticalTwPricer
        .price_dyn(&option, &market(as_of, 100.0, 0.20, 0.05, 0.01), as_of)
        .expect("deep OTM TW put should price")
        .value
        .amount();

    assert_eq!(pv, 0.0);
}

#[test]
fn mc_pricer_expired_without_fixings_rejects_price_scalar_fallback() {
    let as_of = date(2025, 6, 30);
    let mut option = asian_option(
        AveragingMethod::Arithmetic,
        OptionType::Call,
        as_of,
        100.0,
        vec![date(2025, 3, 31), date(2025, 6, 30)],
    );
    option.payment_status =
        Some(finstack_quant_valuations_core::instruments::PaymentDisposition::Pending);

    let market = market(as_of, 80.0, 0.20, 0.05, 0.0).insert_price(
        "SPX-SPOT",
        MarketScalar::price(Money::from((125_i64, Currency::USD))),
    );

    let err = AsianOptionMcPricer::new()
        .price_internal(&option, &market, as_of)
        .expect_err("price scalar must not replace past fixing history");
    assert!(err.to_string().contains("missing a past fixing"));
}

#[test]
fn turnbull_wakeman_price_dyn_wraps_market_data_errors() {
    let as_of = date(2025, 1, 2);
    let expiry = date(2025, 7, 2);
    let option = asian_option(
        AveragingMethod::Arithmetic,
        OptionType::Put,
        expiry,
        100.0,
        vec![date(2025, 3, 2), expiry],
    );

    let err = AsianOptionSemiAnalyticalTwPricer
        .price_dyn(&option, &market_without_vol(as_of, 100.0, 0.05, 0.0), as_of)
        .expect_err("missing vol surface should be wrapped");
    assert!(err.to_string().contains("SPX-VOL"));
}

/// Distinct fixing times are inserted exactly even on a coarse base grid;
/// no contractual observation is lost or shifted to an arbitrary free slot.
#[test]
fn w04_close_fixings_map_to_distinct_steps() {
    let as_of = date(2025, 1, 1);
    // Twelve monthly fixings within one year.
    let fixing_dates: Vec<Date> = (1..=12).map(|m| date(2025, m, 15)).collect();
    let t = DayCount::Act365F
        .year_fraction(as_of, date(2026, 1, 1), DayCountContext::default())
        .expect("year fraction");

    // A deliberately coarse base grid (4 steps) cannot resolve 12 monthly
    // fixings — the naive round()+dedup() would merge several of them.
    let grid = map_fixings_to_steps(
        &fixing_dates,
        DayCount::Act365F,
        as_of,
        as_of,
        t,
        &PathDependentPricerConfig {
            steps_per_year: 4.0,
            min_steps: 1,
            ..PathDependentPricerConfig {
                chunk_size: 1000,
                ..PathDependentPricerConfig::new(100_000, 42, !cfg!(target_arch = "wasm32"), false)
            }
        },
    )
    .expect("fixing grid");

    assert_eq!(
        grid.fixing_steps.len(),
        12,
        "all 12 distinct monthly fixings must survive as distinct steps; \
         got {} — the coarse-grid round()+dedup() merged some",
        grid.fixing_steps.len()
    );
    // Steps must be strictly increasing (distinct) and within the grid.
    for w in grid.fixing_steps.windows(2) {
        assert!(
            w[1] > w[0],
            "fixing steps must be strictly increasing/distinct, got {:?}",
            grid.fixing_steps
        );
    }
    assert!(
        grid.fixing_steps
            .iter()
            .all(|&s| s >= 1 && s <= grid.time_grid.get_num_steps()),
        "every fixing step must lie in [1, num_steps={}]",
        grid.time_grid.get_num_steps()
    );
}

/// W-04: when fixings are well separated the helper does not blow up the
/// grid — it returns at least the base step count and keeps each fixing
/// distinct.
#[test]
fn w04_well_separated_fixings_keep_base_grid() {
    let as_of = date(2025, 1, 1);
    let fixing_dates = vec![date(2025, 4, 1), date(2025, 8, 1), date(2026, 1, 1)];
    let t = DayCount::Act365F
        .year_fraction(as_of, date(2026, 1, 1), DayCountContext::default())
        .expect("year fraction");
    let grid = map_fixings_to_steps(
        &fixing_dates,
        DayCount::Act365F,
        as_of,
        as_of,
        t,
        &PathDependentPricerConfig {
            steps_per_year: 252.0,
            min_steps: 1,
            ..PathDependentPricerConfig {
                chunk_size: 1000,
                ..PathDependentPricerConfig::new(100_000, 42, !cfg!(target_arch = "wasm32"), false)
            }
        },
    )
    .expect("fixing grid");
    assert_eq!(grid.fixing_steps.len(), 3);
    assert!(grid.time_grid.get_num_steps() >= 252);
}

/// W-05: the control-variate moments must stay accurate even when the
/// per-path payoffs carry a large constant offset that would swamp a naive
/// sum of squared deviations.
#[test]
fn w05_compensated_moments_are_accurate_with_large_offset() {
    // Values with a huge offset: naive Σ(x-mean)² loses precision badly.
    let offset = 1e9;
    let mut moments = finstack_quant_core::math::stats::OnlineCovariance::new();
    for i in 0..10_000 {
        moments
            .update(offset + (i % 7) as f64, offset + (i % 5) as f64)
            .expect("finite observations");
    }
    let var_x = moments
        .get_variance_x()
        .expect("finite variance_x")
        .expect("at least two observations");
    let cov = moments
        .get_covariance()
        .expect("finite covariance")
        .expect("at least two observations");

    // Sample moments of the 10,000 integer residues (statistics.variance
    // and statistics.covariance, evaluated offline before adding the offset).
    assert!((var_x - 4.000_199_659_965_997).abs() < 1e-6);
    assert!((cov - 0.000_100_010_001_000_100_01).abs() < 1e-6);
}

#[test]
fn coincident_model_times_preserve_all_asian_fixings() {
    let as_of = date(2025, 1, 1);
    let expiry = date(2025, 1, 31);
    let curves = market(as_of, 100.0, 0.0, 0.0, 0.0);
    // Deterministic unit USD amounts from the three contractual fixings.
    for (averaging, call, put) in [
        (
            AveragingMethod::Arithmetic,
            1.6666666666666667,
            8.333333333333334,
        ),
        (
            AveragingMethod::Geometric,
            1.5489384605630363,
            8.451061539436964,
        ),
    ] {
        for (option_type, strike, expected) in [
            (OptionType::Call, 95.0, call),
            (OptionType::Put, 105.0, put),
        ] {
            let mut option = asian_option(
                averaging,
                option_type,
                expiry,
                strike,
                vec![as_of, date(2025, 1, 30), expiry],
            );
            option.day_count = DayCount::ThirtyE360;
            option
                .instrument_pricing_overrides
                .model_config
                .vol_surface_extrapolation =
                finstack_quant_valuations_core::instruments::pricing_overrides::VolSurfaceExtrapolation::Clamp;
            option.past_fixings = vec![(as_of, 90.0)];
            let actual = crate::EXOTICS
                .pricers()
                .price_with_metrics(
                    &option,
                    ModelKey::MonteCarloGBM,
                    &curves,
                    as_of,
                    &[],
                    finstack_quant_valuations_core::instruments::PricingOptions::default(),
                )
                .expect("MC price")
                .value
                .amount();
            assert!(
                (actual - expected).abs() < 1e-10,
                "{averaging:?} {option_type:?}: {actual} vs {expected}"
            );
        }
    }
}

#[test]
fn asian_grid_contains_exact_close_fixings_and_equal_time_weights() {
    let as_of = date(2025, 1, 1);
    let dates = [date(2025, 12, 30), date(2025, 12, 31)];
    let config = PathDependentPricerConfig {
        steps_per_year: 2.0,
        min_steps: 2,
        ..PathDependentPricerConfig {
            chunk_size: 1000,
            ..PathDependentPricerConfig::new(100_000, 42, !cfg!(target_arch = "wasm32"), false)
        }
    };
    let grid =
        map_fixings_to_steps(&dates, DayCount::Act365F, as_of, as_of, 1.0, &config).expect("grid");
    // Independent Act/365F offsets from January 1: 363 and 364 days.
    assert_eq!(
        grid.future_times(),
        [0.9945205479452055, 0.9972602739726028]
    );
    let expiry = date(2025, 1, 31);
    let t = DayCount::ThirtyE360
        .year_fraction(as_of, expiry, DayCountContext::default())
        .expect("time");
    let grid = map_fixings_to_steps(
        &[date(2025, 1, 30), expiry],
        DayCount::ThirtyE360,
        as_of,
        as_of,
        t,
        &config,
    )
    .expect("grid");
    assert_eq!(grid.fixing_steps.len(), 2);
    assert_eq!(grid.fixing_steps[0], grid.fixing_steps[1]);
}

#[test]
fn geometric_asian_uses_dated_forward_and_separate_payment_discount() {
    let as_of = date(2025, 1, 1);
    let fixing = date(2025, 7, 2);
    let expiry = date(2026, 1, 1);
    let option = asian_option(
        AveragingMethod::Geometric,
        OptionType::Call,
        expiry,
        95.0,
        vec![fixing],
    );
    for (terminal_df, expected) in [(0.9, 4.5), (0.8, 4.0)] {
        let curve = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (0.5, 1.0), (1.0, terminal_df), (2.0, 0.7)])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("curve");
        let curves = market(as_of, 100.0, 0.0, 0.0, 0.0)
            .insert(curve)
            .expect("insert market curve");
        let actual = AsianOptionAnalyticalGeometricPricer
            .price_dyn(&option, &curves, as_of)
            .expect("analytical")
            .value
            .amount();
        let mc = crate::EXOTICS
            .pricers()
            .price_with_metrics(
                &option,
                ModelKey::MonteCarloGBM,
                &curves,
                as_of,
                &[],
                finstack_quant_valuations_core::instruments::PricingOptions::default(),
            )
            .expect("MC")
            .value
            .amount();
        assert!((actual - expected).abs() < 1e-10, "{actual} vs {expected}");
        assert!((mc - expected).abs() < 1e-10, "{mc} vs {expected}");
    }
}

#[test]
fn coincident_asian_times_retain_each_dated_forward() {
    let as_of = date(2025, 1, 1);
    let expiry = date(2025, 1, 31);
    let earlier = date(2025, 1, 30);
    let curves = market(as_of, 100.0, 0.0, 0.05, 0.0);
    // Dated 29- and 30-day forwards at 5%, observed 90, payment on day 30.
    for (averaging, expected) in [
        (AveragingMethod::Arithmetic, 1.9286759246875498),
        (AveragingMethod::Geometric, 1.8019775383052619),
    ] {
        let mut option = asian_option(
            averaging,
            OptionType::Call,
            expiry,
            95.0,
            vec![as_of, earlier, expiry],
        );
        option.instrument_pricing_overrides.model_config.mc_paths = Some(100_000);
        option
            .instrument_pricing_overrides
            .model_config
            .mc_seed_scenario = Some("base".into());
        option.day_count = DayCount::ThirtyE360;
        option
            .instrument_pricing_overrides
            .model_config
            .vol_surface_extrapolation =
            finstack_quant_valuations_core::instruments::pricing_overrides::VolSurfaceExtrapolation::Clamp;
        option.past_fixings = vec![(as_of, 90.0)];
        let actual = crate::EXOTICS
            .pricers()
            .price_with_metrics(
                &option,
                ModelKey::MonteCarloGBM,
                &curves,
                as_of,
                &[],
                finstack_quant_valuations_core::instruments::PricingOptions::default(),
            )
            .expect("MC")
            .value
            .amount();
        assert!(
            (actual - expected).abs() < 1e-10,
            "{averaging:?}: {actual} vs {expected}"
        );
    }
}

#[test]
fn heston_asian_preserves_coincident_dates_and_dated_forwards() {
    let as_of = date(2025, 1, 1);
    let expiry = date(2025, 1, 31);
    let earlier = date(2025, 1, 30);
    let curves = market(as_of, 100.0, 0.0, 0.05, 0.0)
        .insert_stochastic_vol_model(
            finstack_quant_core::market_data::context::StochasticVolModel {
                underlying: "SPX".into(),
                base_date: as_of,
                day_count: DayCount::Act365F,
                parameters:
                    finstack_quant_core::market_data::context::StochasticVolParameters::Heston {
                        v0: 1e-20,
                        kappa: 2.0,
                        theta: 1e-20,
                        vol_of_vol: 1e-12,
                        rho: 0.0,
                    },
            },
        )
        .expect("Heston block");
    let pricer = crate::exotics::asian_option::heston_mc_pricer::AsianOptionHestonMcPricer::new();
    // Dated 29- and 30-day forwards at 5%, observed 90, payment on day 30.
    for (averaging, expected) in [
        (AveragingMethod::Arithmetic, 1.9286759246875498),
        (AveragingMethod::Geometric, 1.8019775383052619),
    ] {
        let mut option = asian_option(
            averaging,
            OptionType::Call,
            expiry,
            95.0,
            vec![as_of, earlier, expiry],
        );
        option.instrument_pricing_overrides.model_config.mc_paths = Some(100_000);
        option
            .instrument_pricing_overrides
            .model_config
            .mc_seed_scenario = Some("base".into());
        option.day_count = DayCount::ThirtyE360;
        option
            .instrument_pricing_overrides
            .model_config
            .vol_surface_extrapolation =
            finstack_quant_valuations_core::instruments::pricing_overrides::VolSurfaceExtrapolation::Clamp;
        option.past_fixings = vec![(as_of, 90.0)];
        let actual = pricer
            .price_dyn(&option, &curves, as_of)
            .expect("Heston MC")
            .value
            .amount();
        assert!(
            (actual - expected).abs() < 1e-6,
            "{averaging:?}: {actual} vs {expected}"
        );
    }
}

#[test]
fn positive_vol_coincident_fixing_control_matches_log_moment_oracle_and_mc() {
    let as_of = date(2025, 1, 1);
    let expiry = date(2025, 1, 31);
    let first = date(2025, 1, 30);
    let sigma = 0.35;
    let mut option = asian_option(
        AveragingMethod::Geometric,
        OptionType::Call,
        expiry,
        95.0,
        vec![as_of, first, expiry],
    );
    option.day_count = DayCount::ThirtyE360;
    option
        .instrument_pricing_overrides
        .model_config
        .vol_surface_extrapolation =
        finstack_quant_valuations_core::instruments::pricing_overrides::VolSurfaceExtrapolation::Clamp;
    option.past_fixings = vec![(as_of, 90.0)];
    let curves = market(as_of, 100.0, sigma, 0.04, 0.0);
    // Joint normal log average with both model times at 29/360
    // and Act/365F discounting on the distinct calendar dates.
    let t = 0.080_555_555_555_555_56;
    let expected = 3.4307470967392892;
    let (bs, params) = live_inputs(&option, &curves, as_of).expect("dated inputs");
    let (grid, drift, multipliers) = gbm_schedule(&bs, &params.projected_fixings).expect("grid");
    assert_eq!(grid.fixing_steps, [1, 1]);
    assert_eq!(grid.time_grid.get_times(), &[0.0, t]);
    let control = asian_option_price(&params).expect("finite seasoned control");
    assert!(
        (control - expected).abs() < 1e-12,
        "control={control}, oracle={expected}"
    );
    let process =
        GbmProcess::new(GbmParams::new(bs.r_eff().expect("rate"), bs.q, bs.sigma).expect("GBM"))
            .with_drift_schedule(std::sync::Arc::new(drift));
    let payoff = Asian::with_history(
        finstack_quant_models::types::OptionType::Call,
        option.strike,
        1.0,
        AveragingMethod::Geometric,
        grid.fixing_steps,
        &params.observed_fixings,
    )
    .expect("payoff")
    .with_fixing_multipliers(&multipliers)
    .expect("dated scaling");
    let config = PathDependentPricerConfig {
        seed: 20260930,
        antithetic: false,
        ..PathDependentPricerConfig {
            chunk_size: 1000,
            ..PathDependentPricerConfig::new(100_000, 42, !cfg!(target_arch = "wasm32"), false)
        }
    };
    let result = PathDependentPricer::new(config)
        .price(
            &process,
            bs.spot,
            grid.time_grid,
            &payoff,
            Currency::USD,
            bs.df,
        )
        .expect("MC")
        .estimate;
    assert!(
        (result.mean.amount() - expected).abs() < 5.0 * result.stderr.expect("standard error"),
        "MC={}, oracle={expected}, sampling stderr={}",
        result.mean.amount(),
        result.stderr.expect("standard error")
    );
}

#[test]
fn nonflat_multifixing_geometric_asian_matches_joint_normal_moment_oracle() {
    let as_of = date(2025, 1, 1);
    let expiry = date(2026, 1, 1);
    let t1 = 91.0 / 365.0;
    let t2 = 273.0 / 365.0;
    let (sigma, q) = (0.30, 0.01);
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (t1, 0.99), (t2, 0.90), (1.0, 0.85)])
        .interp(InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    let curves = market(as_of, 100.0, sigma, 0.0, q)
        .insert(curve)
        .expect("insert market curve");
    // For two distinct observations, Cov(log S1, log S2)=sigma^2*t1.
    // Offline joint lognormal average at 91, 273 days with 1% yield
    // and 0.85 payment discount. USD per option.
    for (option_type, expected) in [
        (OptionType::Call, 8.620307391229208),
        (OptionType::Put, 4.520177540513837),
    ] {
        let option = asian_option(
            AveragingMethod::Geometric,
            option_type,
            expiry,
            100.0,
            vec![date(2025, 4, 2), date(2025, 10, 1)],
        );
        let actual = AsianOptionAnalyticalGeometricPricer
            .price_dyn(&option, &curves, as_of)
            .expect("analytic")
            .value
            .amount();
        assert!(
            (actual - expected).abs() < 1e-11,
            "{option_type:?}: {actual} vs {expected}"
        );
    }
}

#[test]
fn missing_discount_curve_surfaces_as_not_found_for_both_averaging_methods() {
    let as_of = date(2025, 1, 2);
    let curves = market(as_of, 100.0, 0.2, 0.03, 0.0);
    for averaging in [AveragingMethod::Geometric, AveragingMethod::Arithmetic] {
        let mut option = asian_option(
            averaging,
            OptionType::Call,
            date(2026, 1, 2),
            100.0,
            vec![date(2025, 7, 1), date(2026, 1, 2)],
        );
        option.discount_curve_id = CurveId::new("MISSING-OIS");
        let err = option.value(&curves, as_of).expect_err("missing curve");
        assert!(
            matches!(
                err,
                finstack_quant_core::Error::Input(finstack_quant_core::InputError::NotFound { .. })
            ),
            "{averaging:?}: missing discount curve must stay NotFound, got {err:?}"
        );
    }
}

fn quarterly_asian(averaging: AveragingMethod) -> AsianOption {
    let expiry = date(2026, 1, 2);
    asian_option(
        averaging,
        OptionType::Call,
        expiry,
        100.0,
        vec![
            date(2025, 4, 2),
            date(2025, 7, 2),
            date(2025, 10, 2),
            expiry,
        ],
    )
}

#[test]
fn spot_price_in_another_currency_is_rejected() {
    let as_of = date(2025, 1, 2);
    let eur_spot = market(as_of, 100.0, 0.20, 0.05, 0.0).insert_price(
        "SPX-SPOT",
        MarketScalar::price(Money::new(100.0, Currency::EUR).expect("money")),
    );
    let arithmetic = quarterly_asian(AveragingMethod::Arithmetic);
    let geometric = quarterly_asian(AveragingMethod::Geometric);

    let mismatch = |err: finstack_quant_core::Error| {
        assert!(
            matches!(
                err,
                finstack_quant_core::Error::CurrencyMismatch {
                    expected: Currency::USD,
                    actual: Currency::EUR,
                }
            ),
            "{err:?}"
        );
    };
    mismatch(
        AsianOptionMcPricer::new()
            .price_internal(&arithmetic, &eur_spot, as_of)
            .expect_err("MC spot"),
    );
    mismatch(
        arithmetic
            .theta_observed_state(
                &eur_spot,
                as_of,
                date(2025, 4, 3),
                arithmetic.default_model(),
            )
            .err()
            .expect("theta spot"),
    );
    let registry_errors = [
        AsianOptionAnalyticalGeometricPricer
            .price_dyn(&geometric, &eur_spot, as_of)
            .expect_err("geometric spot")
            .to_string(),
        AsianOptionSemiAnalyticalTwPricer
            .price_dyn(&arithmetic, &eur_spot, as_of)
            .expect_err("TW spot")
            .to_string(),
        super::super::heston_mc_pricer::AsianOptionHestonMcPricer::new()
            .price_dyn(&arithmetic, &eur_spot, as_of)
            .expect_err("Heston spot")
            .to_string(),
        arithmetic
            .value(&eur_spot, as_of)
            .expect_err("default model spot")
            .to_string(),
    ];
    for err in registry_errors {
        assert!(err.contains("Currency mismatch"), "{err}");
    }
}

#[test]
fn analytic_pricers_honour_the_implied_volatility_override() {
    let as_of = date(2025, 1, 2);
    let surface_20 = market(as_of, 100.0, 0.20, 0.05, 0.01);
    let surface_40 = market(as_of, 100.0, 0.40, 0.05, 0.01);
    let geometric_pricer = AsianOptionAnalyticalGeometricPricer;
    let tw_pricer = AsianOptionSemiAnalyticalTwPricer;
    let price = |pricer: &dyn Pricer, option: &AsianOption, curves: &MarketContext| {
        pricer
            .price_dyn(option, curves, as_of)
            .expect("price")
            .value
            .amount()
    };

    for (pricer, averaging) in [
        (&geometric_pricer as &dyn Pricer, AveragingMethod::Geometric),
        (&tw_pricer as &dyn Pricer, AveragingMethod::Arithmetic),
    ] {
        let mut option = quarterly_asian(averaging);
        let expected = price(pricer, &option, &surface_40);
        option
            .instrument_pricing_overrides
            .market_quotes
            .implied_volatility = Some(0.40);
        let actual = price(pricer, &option, &surface_20);
        assert!(
            (actual - expected).abs() < 1e-12,
            "{averaging:?}: override {actual} vs 40% surface {expected}"
        );
    }
}

#[test]
fn analytic_model_must_match_averaging_before_live_or_fixed_pricing() {
    let as_of = date(2025, 1, 2);
    let curves = market(as_of, 100.0, 0.2, 0.03, 0.0);
    for (pricer, wrong_average) in [
        (
            &AsianOptionAnalyticalGeometricPricer as &dyn Pricer,
            AveragingMethod::Arithmetic,
        ),
        (
            &AsianOptionSemiAnalyticalTwPricer,
            AveragingMethod::Geometric,
        ),
    ] {
        let mut option = quarterly_asian(wrong_average);
        assert!(matches!(
            pricer.price_dyn(&option, &curves, as_of),
            Err(PricingError::InvalidInput { .. })
        ));
        option.past_fixings = option
            .fixing_dates
            .iter()
            .map(|&date| (date, 110.0))
            .collect();
        assert!(matches!(
            pricer.price_dyn(&option, &curves, option.expiry),
            Err(PricingError::InvalidInput { .. })
        ));
    }
}

#[test]
fn geometric_pilot_rejects_incompatible_models_and_missing_pricing_budget() {
    use crate::exotics::asian_option::heston_mc_pricer::AsianOptionHestonMcPricer;
    let as_of = date(2025, 1, 2);
    let curves = market(as_of, 100., 0.2, 0.03, 0.);
    let mut option = quarterly_asian(AveragingMethod::Arithmetic);
    option.mc_estimator =
        Some(crate::exotics::asian_option::types::AsianMcEstimator::GeometricControlVariate);
    option
        .instrument_pricing_overrides
        .model_config
        .asian_control_pilot_groups = Some(64);
    option.instrument_pricing_overrides.model_config.mc_paths = None;
    assert!(matches!(
        AsianOptionMcPricer::new().price_dyn(&option, &curves, as_of),
        Err(PricingError::InvalidInput { .. })
    ));
    option.instrument_pricing_overrides.model_config.mc_paths = Some(128);
    for pricer in [
        &AsianOptionSemiAnalyticalTwPricer as &dyn Pricer,
        &AsianOptionHestonMcPricer::new(),
    ] {
        let error = pricer.price_dyn(&option, &curves, as_of).unwrap_err();
        assert!(error.to_string().contains("arithmetic GBM Monte Carlo"));
    }
    option.averaging_method = AveragingMethod::Geometric;
    assert!(matches!(
        AsianOptionMcPricer::new().price_dyn(&option, &curves, as_of),
        Err(PricingError::InvalidInput { .. })
    ));
}

#[test]
fn fully_observed_claim_uses_only_payment_discount_in_every_engine() {
    let as_of = date(2025, 1, 30);
    let expiry = date(2025, 1, 31);
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (1.0, 0.90)])
        .interp(InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    let curves = MarketContext::new().insert(curve).expect("curve only");
    // Realized USD claim before and on payment, one Act/365F day apart.
    for (method, expected, due) in [
        (AveragingMethod::Arithmetic, 262.42423796163166, 262.5),
        (AveragingMethod::Geometric, 249.92784567774441, 250.0),
    ] {
        let first = date(2025, 1, 1);
        let mut inst = asian_option(method, OptionType::Call, expiry, 100.0, vec![first, as_of]);
        inst.past_fixings = vec![(as_of, 121.0), (first, 100.0)];
        inst.quantity = 25.0;
        inst.payment_status =
            Some(finstack_quant_valuations_core::instruments::PaymentDisposition::Pending);
        // Calendar payment is still tomorrow even though the contract clock
        // maps the 30th and 31st to the same time.
        for clock in [DayCount::Act365F, DayCount::ThirtyE360] {
            inst.day_count = clock;
            for key in [
                inst.default_model(),
                ModelKey::MonteCarloGBM,
                ModelKey::MonteCarloHeston,
            ] {
                let pricer = crate::EXOTICS
                    .pricers()
                    .get_pricer(PricerKey::new(InstrumentType::AsianOption, key))
                    .expect("registered Asian pricer");
                let actual = pricer
                    .price_dyn(&inst, &curves, as_of)
                    .expect("fixed claim")
                    .value
                    .amount();
                assert!(
                    (actual - expected).abs() < 1e-11,
                    "{clock:?} {method:?} {key:?}: {actual} vs {expected}"
                );
                let at_payment = pricer
                    .price_dyn(&inst, &MarketContext::new(), expiry)
                    .expect("settlement")
                    .value
                    .amount();
                assert!((at_payment - due).abs() < 1e-11);
            }
        }
    }
}

#[test]
fn pending_fixing_at_zero_model_time_is_not_an_observation() {
    let as_of = date(2025, 1, 30);
    let pending = date(2025, 1, 31);
    let curves = market(as_of, 100.0, 0.2, 0.03, 0.0);
    for expiry in [pending, date(2025, 3, 1)] {
        let mut option = asian_option(
            AveragingMethod::Arithmetic,
            OptionType::Call,
            expiry,
            90.0,
            vec![as_of, pending],
        );
        option.day_count = DayCount::ThirtyE360;
        option.past_fixings = vec![(as_of, 110.0)];
        for pricer in [
            &AsianOptionSemiAnalyticalTwPricer as &dyn Pricer,
            &AsianOptionMcPricer::new(),
            &super::super::heston_mc_pricer::AsianOptionHestonMcPricer::new(),
        ] {
            let err = pricer
                .price_dyn(&option, &curves, as_of)
                .expect_err("pending date needs positive time");
            assert!(err.to_string().contains("positive model time"), "{err}");
        }
    }
}

#[test]
fn single_fixing_prices_include_one_discount_factor() {
    let as_of = date(2025, 1, 1);
    let expiry = date(2026, 1, 1);
    let curves = market(as_of, 100.0, 0.20, 0.03, 0.03);
    // QuantLib black76_f100_k100_v0.2_t1 in settlement units.
    let expected = 7.730149359277918;
    for averaging in [AveragingMethod::Arithmetic, AveragingMethod::Geometric] {
        let option = asian_option(averaging, OptionType::Call, expiry, 100.0, vec![expiry]);
        let pv = option.value(&curves, as_of).expect("one fixing").amount();
        assert!((pv - expected).abs() < 1e-10, "discounted premium {pv}");
    }
}

#[test]
fn arithmetic_uses_dated_carry_on_both_sides_of_the_support_boundary_and_in_mc() {
    let as_of = date(2025, 1, 1);
    let first = date(2025, 7, 2);
    let expiry = date(2026, 1, 1);
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (0.5, 1.0), (1.0, 0.81)])
        .interp(InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    let curves = market(as_of, 100.0, 0.0, 0.0, 0.0)
        .insert(curve)
        .expect("curve");
    let mut option = asian_option(
        AveragingMethod::Arithmetic,
        OptionType::Call,
        expiry,
        110.0,
        vec![first, expiry],
    );
    option
        .instrument_pricing_overrides
        .model_config
        .vol_surface_extrapolation =
        finstack_quant_valuations_core::instruments::pricing_overrides::VolSurfaceExtrapolation::Clamp;
    let check = |inst: &AsianOption, expected: f64| {
        let analytic = inst.value(&curves, as_of).expect("analytic").amount();
        let mc = AsianOptionMcPricer::new()
            .price_internal(inst, &curves, as_of)
            .expect("MC")
            .amount();
        for actual in [analytic, mc] {
            assert!((actual - expected).abs() < 1e-10, "{actual} vs {expected}");
        }
    };
    // Dated forwards 100 and 100/0.81 give 1.40. Terminal-implied flat carry gives 5.90.
    check(&option, 1.40);
    option.fixing_dates.insert(0, as_of);
    option.past_fixings = vec![(as_of, 150.0)];
    // USD values at and around a zero effective strike, 0.81 payment DF.
    for (strike, expected) in [
        (49.999999, 60.333334143333346),
        (50.0, 60.33333333333335),
        (50.000001, 60.33333252333335),
        (120.0, 3.6333333333333435),
    ] {
        option.strike = strike;
        check(&option, expected);
    }
}

#[test]
fn single_fixing_mc_control_recovers_exact_discounted_premium_for_nonunit_quantity() {
    let as_of = date(2025, 1, 1);
    let fixing = date(2026, 1, 1);
    let expiry = date(2027, 1, 1);
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (1.0, 1.0), (2.0, 0.8)])
        .interp(InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    let curves = market(as_of, 100.0, 0.2, 0.0, 0.0)
        .insert(curve)
        .expect("curve");
    // Both simulated payoffs are identical. The adjusted estimator should
    // recover the exact one-year premium, discounted at the two-year payment.
    // Black F=100, K=110, sigma=0.2 and put-call parity.
    for (side, expected) in [
        (OptionType::Call, 127.0435238657326),
        (OptionType::Put, 423.0435238657326),
    ] {
        let mut option = asian_option(
            AveragingMethod::Arithmetic,
            side,
            expiry,
            110.0,
            vec![fixing],
        );
        option.quantity = 37.0;
        option.mc_estimator =
            Some(crate::exotics::asian_option::types::AsianMcEstimator::GeometricControlVariate);
        option
            .instrument_pricing_overrides
            .model_config
            .asian_control_pilot_groups = Some(256);
        for paths in [Some(100_000), Some(256)] {
            option.instrument_pricing_overrides.model_config.mc_paths = paths;
            let actual = AsianOptionMcPricer::new()
                .price_dyn(&option, &curves, as_of)
                .expect("adjusted estimator")
                .value
                .amount();
            assert!(
                (actual - expected).abs() < 1e-10,
                "{side:?} paths={paths:?}: {actual} vs {expected}"
            );
        }
    }
}

#[test]
fn capture_keeps_arithmetic_price_and_records_the_matching_geometric_control() {
    use finstack_quant_models::capture::{CaptureRequest, PathRequest, with_capture};

    let as_of = date(2025, 1, 2);
    let expiry = date(2026, 1, 2);
    let curves = market(as_of, 100.0, 0.20, 0.05, 0.0);
    let request = CaptureRequest {
        paths: Some(PathRequest::sample(7, 97).with_payoffs()),
        tree: None,
    };
    let price = |paired| {
        let mut option = asian_option(
            AveragingMethod::Arithmetic,
            OptionType::Call,
            expiry,
            90.0,
            vec![date(2025, 4, 2), date(2025, 7, 2), date(2025, 10, 2)],
        );
        option
            .instrument_pricing_overrides
            .model_config
            .mc_antithetic = Some(paired);
        option.instrument_pricing_overrides.model_config.mc_paths = Some(1000);
        option.mc_estimator =
            Some(crate::exotics::asian_option::types::AsianMcEstimator::GeometricControlVariate);
        option
            .instrument_pricing_overrides
            .model_config
            .asian_control_pilot_groups = Some(100);
        let pricer = AsianOptionMcPricer::new();
        let calculate = || pricer.price_internal(&option, &curves, as_of);
        let base = calculate().unwrap();
        let (captured, capture) = with_capture(Some(&request), calculate).unwrap();
        assert_eq!(base, captured);
        let data = capture.unwrap().paths.unwrap();
        assert_eq!(data.parameters["mc_pilot_groups"], 100.);
        assert_eq!(data.num_paths_total, if paired { 2000 } else { 1000 });
        data.paths
    };

    // Offline NumPy 2.5.5 replay. Sample seed 97 ranks physical paths.
    // Philox4x32-10 key 15999920135554097354, pricing streams start after
    // 100 pilot groups. Reflect all four normals for odd paired legs.
    // Spot states at days 0, 90, 181, 273 and 365. The three intermediate
    // observations set the arithmetic and geometric USD calls, both paid
    // on day 365. Allow 1e-11 for log, exponential and Money rounding.
    for (paired, rows) in [
        (
            false,
            [
                (
                    158,
                    0.0,
                    0.0,
                    [
                        85.65162694590418,
                        69.84963717441451,
                        80.42704167444779,
                        79.76512630431834,
                    ],
                ),
                (
                    287,
                    8.454750749088404,
                    8.244059167403474,
                    [
                        89.8704427772934,
                        101.66775881008019,
                        105.12650368136697,
                        93.46140480245914,
                    ],
                ),
                (
                    442,
                    0.0,
                    0.0,
                    [
                        87.8952429779491,
                        81.88182220741047,
                        76.60958165646707,
                        83.74902496985506,
                    ],
                ),
                (
                    629,
                    5.128223597523883,
                    5.06097446579537,
                    [
                        100.12004061472095,
                        94.90984533882327,
                        91.14357377794673,
                        89.89901327704918,
                    ],
                ),
                (
                    796,
                    10.231988682960521,
                    9.923837139995541,
                    [
                        107.26535212369302,
                        105.40671094543987,
                        89.59771881339606,
                        96.4670394308514,
                    ],
                ),
                (
                    935,
                    15.673383196730851,
                    15.651671486713566,
                    [
                        103.55454008568368,
                        107.01697817907151,
                        108.85940594669123,
                        93.52259680527268,
                    ],
                ),
                (
                    962,
                    0.0,
                    0.0,
                    [
                        89.00717967713456,
                        88.3967773496962,
                        79.91742614961562,
                        88.80110742946192,
                    ],
                ),
            ],
        ),
        (
            true,
            [
                (
                    796,
                    10.985394401673103,
                    10.980943710117147,
                    [
                        100.39243158505455,
                        102.77769776804989,
                        101.47575349720533,
                        102.31154276888687,
                    ],
                ),
                (
                    935,
                    0.0,
                    0.0,
                    [
                        89.35505240151012,
                        80.86127428085916,
                        74.82598229031089,
                        63.09182966877827,
                    ],
                ),
                (
                    1175,
                    18.817878006608243,
                    18.680682494760294,
                    [
                        116.32391693030249,
                        110.39628749303519,
                        102.62786930709427,
                        105.25701841189674,
                    ],
                ),
                (
                    1348,
                    7.787796629396079,
                    7.580996016261037,
                    [
                        94.02515526179123,
                        92.9901852746272,
                        107.54591596639776,
                        108.64910264725283,
                    ],
                ),
                (
                    1558,
                    30.06445653348861,
                    30.010078400072473,
                    [
                        116.84006259230235,
                        122.05635631325046,
                        125.92126364017686,
                        116.30088194370238,
                    ],
                ),
                (
                    1805,
                    23.952437196111216,
                    22.515716667892825,
                    [
                        95.62024141173166,
                        108.98459276746637,
                        140.93668055690307,
                        136.8733448904553,
                    ],
                ),
                (
                    1812,
                    19.306751060224048,
                    19.047090926127886,
                    [
                        99.54233467449885,
                        114.89997618204984,
                        116.44757720707342,
                        120.61884529244024,
                    ],
                ),
            ],
        ),
    ] {
        let arithmetic = price(paired);
        assert_eq!(arithmetic.len(), rows.len());

        for (target, (id, pv, control, states)) in arithmetic.iter().zip(rows) {
            assert_eq!(target.path_id, id);
            assert_eq!(target.states.len(), 5);
            assert_eq!(target.states[0], 100.);
            for (actual, expected) in target.states[1..].iter().zip(states) {
                assert!(
                    (actual - expected).abs() < 1e-11,
                    "path {id} spot {actual}, expected {expected}"
                );
            }
            assert!((target.pv - pv).abs() < 1e-11, "path {id} arithmetic PV");
            assert!(
                (target.control.expect("geometric control") - control).abs() < 1e-11,
                "path {id} geometric PV"
            );

            assert_eq!(
                target.dates,
                [
                    as_of,
                    date(2025, 4, 2),
                    date(2025, 7, 2),
                    date(2025, 10, 2),
                    expiry
                ]
                .map(Some)
            );

            assert_eq!(target.payoffs[3], target.settlement.map(|v| v.amount()));
            assert_eq!(target.payoffs[4], target.settlement.map(|v| v.amount()));
            assert_eq!(target.events.len(), 3);
            // The geometric average cannot exceed the arithmetic average
            // on a positive path, and both calls settle on the same date.
            assert!(target.control.is_some_and(|pv| pv >= 0. && pv <= target.pv));
            assert_eq!(target.cashflows.len(), 1);
            assert_eq!(target.cashflows[0].payment_date, Some(expiry));
        }
    }
}

/// Path-dependent GBM Monte Carlo publishes its sampling error as the
/// `mc_stderr` measure, and that error scales as 1/sqrt(paths): quadrupling
/// the paths halves it. Both runs share the instrument's seed scenario. The
/// sample standard deviation over 20,000 paths has a relative error of about
/// sqrt((kurtosis - 1) / (4 N)), under 2% for these payoffs, so the ratio of
/// the two errors lies within 10% of 2.
#[test]
fn gbm_mc_publishes_stderr_scaling_with_paths() {
    use finstack_quant_valuations_core::metrics::MetricId;
    use finstack_quant_valuations_core::pricer::Pricer;
    let as_of = date(2024, 1, 1);
    let mkt = market(as_of, 100.0, 0.25, 0.05, 0.01);
    let fixings = (1..=12).map(|month| date(2024, month, 28)).collect();
    let option = asian_option(
        AveragingMethod::Arithmetic,
        OptionType::Call,
        date(2024, 12, 28),
        100.0,
        fixings,
    );
    let stderr = |paths: usize| {
        let mut option = option.clone();
        option.instrument_pricing_overrides.model_config.mc_paths = Some(paths);
        let result = AsianOptionMcPricer::new()
            .price_dyn(&option, &mkt, as_of)
            .expect("MC price");
        *result
            .get_measures()
            .get(&MetricId::custom("mc_stderr"))
            .expect("mc_stderr measure")
    };
    let (coarse, fine) = (stderr(20_000), stderr(80_000));
    assert!(coarse > 0.0 && fine > 0.0, "stderr {coarse}, {fine}");
    let ratio = coarse / fine;
    assert!((1.8..=2.2).contains(&ratio), "stderr ratio {ratio}");
}

#[test]
fn gbm_mc_requires_explicit_estimator_election_and_rejects_mismatches() {
    use crate::exotics::asian_option::types::AsianMcEstimator;
    use finstack_quant_valuations_core::pricer::Pricer;

    let as_of = date(2025, 1, 2);
    let curves = market(as_of, 100.0, 0.2, 0.03, 0.0);
    let mut option = quarterly_asian(AveragingMethod::Arithmetic);

    // Omitting mc_estimator must error instead of silently running plain GBM.
    option.mc_estimator = None;
    let err = AsianOptionMcPricer::new()
        .price_dyn(&option, &curves, as_of)
        .expect_err("omitted mc_estimator must fail");
    assert!(err.to_string().contains("mc_estimator"), "{err}");

    // PlainGbm rejects asian_control_pilot_groups.
    option.mc_estimator = Some(AsianMcEstimator::PlainGbm);
    option
        .instrument_pricing_overrides
        .model_config
        .asian_control_pilot_groups = Some(32);
    option.instrument_pricing_overrides.model_config.mc_paths = Some(64);
    assert!(
        AsianOptionMcPricer::new()
            .price_dyn(&option, &curves, as_of)
            .is_err()
    );

    // GeometricControlVariate requires asian_control_pilot_groups and arithmetic averaging.
    option.mc_estimator = Some(AsianMcEstimator::GeometricControlVariate);
    option
        .instrument_pricing_overrides
        .model_config
        .asian_control_pilot_groups = None;
    assert!(
        AsianOptionMcPricer::new()
            .price_dyn(&option, &curves, as_of)
            .is_err()
    );

    let mut geo = quarterly_asian(AveragingMethod::Geometric);
    geo.mc_estimator = Some(AsianMcEstimator::GeometricControlVariate);
    geo.instrument_pricing_overrides
        .model_config
        .asian_control_pilot_groups = Some(32);
    geo.instrument_pricing_overrides.model_config.mc_paths = Some(64);
    assert!(
        AsianOptionMcPricer::new()
            .price_dyn(&geo, &curves, as_of)
            .is_err()
    );
}

#[test]
fn asian_position_payment_date_and_authority_provenance_match_record_reference() {
    use finstack_quant_cashflows::CashflowScheduleSource;
    use finstack_quant_cashflows::builder::CashflowRepresentation;
    use finstack_quant_core::cashflow::CFKind;
    use finstack_quant_core::market_data::scalars::SeriesAuthority;
    use finstack_quant_valuations_core::instruments::{PaymentDisposition, Position};

    // Accepted record `asset-asian.md` independent calculation:
    // spot=100, known fixing=88, future fixing times 0.25 & 0.75 (days 91.25 -> use exact
    // 365-day fractions via knots at t=0.25, 0.75, 1.0), financing factors 0.997 & 0.958,
    // q=0.015, vol=0.29, strike=100, quantity=750, payment DF=0.925.
    // Geometric call PV = 2,049.59967514; Arithmetic TW PV = 2,496.09020121.
    let as_of = date(2025, 1, 1);
    let past_date = date(2024, 10, 1);
    let fix1 = date(2025, 4, 2); // 91 / 365
    let fix2 = date(2025, 10, 2); // 274 / 365
    let expiry = fix2;
    let payment = date(2026, 1, 1); // 365 / 365 = 1.0

    let t1 = 91.0 / 365.0;
    let t2 = 274.0 / 365.0;
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (t1, 0.997), (t2, 0.958), (1.0, 0.925)])
        .interp(InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .build()
        .expect("dated curve");
    let curves = market(as_of, 100.0, 0.29, 0.0, 0.015)
        .insert(curve)
        .expect("insert curve");

    let mut opt = asian_option(
        AveragingMethod::Geometric,
        OptionType::Call,
        expiry,
        100.0,
        vec![past_date, fix1, fix2],
    );
    opt.quantity = 750.0;
    opt.payment_date = Some(payment);
    opt.past_fixings = vec![(past_date, 88.0)];

    // Missing authority with past fixings is rejected.
    let mut no_auth = opt.clone();
    no_auth.fixing_authority = None;
    assert!(no_auth.validate_invariants().is_err());

    // Long vs Short exact negation with independent payment discounting (DF = 0.925).
    let pv_long = opt.value(&curves, as_of).expect("long pv").amount();
    let mut short_opt = opt.clone();
    short_opt.position = Position::Short;
    let pv_short = short_opt.value(&curves, as_of).expect("short pv").amount();
    assert!((pv_long + pv_short).abs() < 1e-12);

    // Post-expiry pre-payment retained claim (`expiry < post_as_of < payment`):
    // All 3 fixings known: (88, 110, 120) -> arithmetic avg = 106 -> payoff = 6 * 750 = 4,500 USD.
    let mut realized = opt.clone();
    realized.averaging_method = AveragingMethod::Arithmetic;
    realized.past_fixings = vec![(past_date, 88.0), (fix1, 110.0), (fix2, 120.0)];
    let post_as_of = date(2025, 11, 1);
    let post_curve = DiscountCurve::builder("USD-OIS")
        .base_date(post_as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (61.0 / 365.0, 0.99)])
        .interp(InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .build()
        .expect("post curve");
    let post_market = MarketContext::new()
        .insert(post_curve)
        .expect("insert post curve");
    // No spot/vol needed once all fixings are known!
    let pv_post = realized.value(&post_market, post_as_of).expect("post pv");
    assert!((pv_post.amount() - 4_500.0 * 0.99).abs() < 1e-9);

    let sched = realized
        .raw_cashflow_schedule(&post_market, post_as_of)
        .expect("post-expiry schedule");
    assert_eq!(
        sched.get_meta().representation,
        CashflowRepresentation::Contractual
    );
    let flows = sched.get_flows();
    assert_eq!(flows.len(), 1);
    assert_eq!(flows[0].get_date(), payment);
    assert_eq!(flows[0].get_kind(), CFKind::DerivativeSettlement);
    assert!((flows[0].get_amount().amount() - 4_500.0).abs() < 1e-9);
    let src = flows[0]
        .get_settlement_source()
        .expect("settlement provenance attached");
    assert_eq!(
        src.authority,
        SeriesAuthority {
            source: "official".into(),
            version: "final".into(),
            basis: "close".into(),
        }
    );
    assert_eq!(src.cutoff, post_as_of);

    // On payment date: omitted payment_status errors; Pending pays par; Discharged pays 0 / NoResidual.
    assert!(realized.value(&post_market, payment).is_err());
    realized.payment_status = Some(PaymentDisposition::Pending);
    assert!(
        (realized
            .value(&MarketContext::new(), payment)
            .expect("pending")
            .amount()
            - 4_500.0)
            .abs()
            < 1e-9
    );
    realized.payment_status = Some(PaymentDisposition::Discharged);
    assert_eq!(
        realized
            .value(&MarketContext::new(), payment)
            .expect("discharged")
            .amount(),
        0.0
    );
    let discharged_sched = realized
        .raw_cashflow_schedule(&MarketContext::new(), payment)
        .expect("discharged schedule");
    assert_eq!(
        discharged_sched.get_meta().representation,
        CashflowRepresentation::NoResidual
    );
    assert!(discharged_sched.get_flows().is_empty());

    // Publication-cut check: future-dated fixing beyond information date is rejected,
    // while advancing information date via `with_fixings_known_through` admits it.
    let mut future_fixing = opt;
    future_fixing.past_fixings = vec![(past_date, 88.0), (fix1, 102.0)];
    assert!(future_fixing.value(&curves, as_of).is_err());
    let cut_market = curves.with_fixings_known_through(fix1);
    assert!(future_fixing.value(&cut_market, as_of).is_ok());
}

#[test]
fn heston_mc_threads_dated_drift_schedule_and_respects_position_and_payment_date() {
    use crate::exotics::asian_option::heston_mc_pricer::AsianOptionHestonMcPricer;
    use finstack_quant_core::market_data::context::{StochasticVolModel, StochasticVolParameters};
    use finstack_quant_valuations_core::instruments::Position;
    use finstack_quant_valuations_core::metrics::MetricId;
    use finstack_quant_valuations_core::pricer::Pricer;

    let as_of = date(2025, 1, 1);
    let mid = date(2025, 7, 2);
    let expiry = date(2026, 1, 1);
    let payment = date(2026, 4, 1);

    // Non-flat curve: 0% for first 6 months, then sharp drop to 0.90 at 1Y, 0.88 at payment.
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([
            (0.0, 1.0),
            (182.0 / 365.0, 1.0),
            (1.0, 0.90),
            (455.0 / 365.0, 0.88),
        ])
        .interp(InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .build()
        .expect("non-flat curve");
    let mkt = market(as_of, 100.0, 0.2, 0.0, 0.0)
        .insert(curve)
        .expect("insert curve")
        .insert_stochastic_vol_model(StochasticVolModel {
            underlying: "SPX".into(),
            base_date: as_of,
            day_count: DayCount::Act365F,
            parameters: StochasticVolParameters::Heston {
                v0: 0.04,
                kappa: 2.0,
                theta: 0.04,
                vol_of_vol: 0.0, // Deterministic variance -> matches dated Black forward exactly.
                rho: -0.5,
            },
        })
        .expect("heston block");

    let mut opt = asian_option(
        AveragingMethod::Arithmetic,
        OptionType::Call,
        expiry,
        100.0,
        vec![mid, expiry],
    );
    opt.payment_date = Some(payment);
    opt.instrument_pricing_overrides.model_config.mc_paths = Some(20_000);
    opt.instrument_pricing_overrides
        .model_config
        .mc_seed_scenario = Some("heston-dated".into());

    let pricer = AsianOptionHestonMcPricer::new();
    let long_res = pricer.price_dyn(&opt, &mkt, as_of).expect("heston long");
    let mut short_opt = opt.clone();
    short_opt.position = Position::Short;
    let short_res = pricer
        .price_dyn(&short_opt, &mkt, as_of)
        .expect("heston short");

    assert!((long_res.value.amount() + short_res.value.amount()).abs() < 1e-12);
    let long_se = *long_res
        .get_measures()
        .get(&MetricId::custom("mc_stderr"))
        .expect("stderr");
    let short_se = *short_res
        .get_measures()
        .get(&MetricId::custom("mc_stderr"))
        .expect("stderr");
    assert!(long_se > 0.0);
    assert!((long_se - short_se).abs() < 1e-12);

    // Cross-check against dated GBM MC with same seed/paths (exact at vol_of_vol = 0, v0 = theta = 0.04).
    let gbm_res = AsianOptionMcPricer::new()
        .price_dyn(&opt, &mkt, as_of)
        .expect("gbm dated");
    assert!(
        (long_res.value.amount() - gbm_res.value.amount()).abs() <= 5.0 * long_se,
        "Heston dated drift PV {} must agree with dated GBM MC {} within 5 SE ({})",
        long_res.value.amount(),
        gbm_res.value.amount(),
        long_se
    );

    // Short-position 95% CI must bracket the negative PV symmetrically for both Heston and GBM MC.
    for (label, res) in [
        ("heston short", &short_res),
        (
            "gbm short",
            &AsianOptionMcPricer::new()
                .price_dyn(&short_opt, &mkt, as_of)
                .expect("gbm short"),
        ),
    ] {
        let pv = res.value.amount();
        let ci_lo = *res
            .get_measures()
            .get(&MetricId::custom("mc_ci_95_low"))
            .expect("ci_95_low");
        let ci_hi = *res
            .get_measures()
            .get(&MetricId::custom("mc_ci_95_high"))
            .expect("ci_95_high");
        assert!(
            pv < 0.0 && ci_lo < pv && pv < ci_hi && ci_hi < 0.0,
            "{label}: expected ci_lo < pv < ci_hi < 0, got [{ci_lo}, {ci_hi}] around {pv}"
        );
    }
}

#[test]
fn asian_option_dated_theta_and_period_cash_cross_expiry_and_pending_due_date() {
    use finstack_quant_valuations_core::instruments::{PaymentDisposition, PricingOptions};
    use finstack_quant_valuations_core::metrics::MetricId;

    let expiry = date(2025, 4, 2);
    let as_of = date(2025, 4, 1);
    let mkt = market(as_of, 110.0, 0.20, 0.05, 0.0);
    let mut opt = asian_option(
        AveragingMethod::Arithmetic,
        OptionType::Call,
        expiry,
        100.0,
        vec![date(2025, 3, 1), expiry],
    );
    opt.past_fixings = vec![(date(2025, 3, 1), 110.0)];
    opt.fixing_authority = Some(finstack_quant_core::market_data::scalars::SeriesAuthority {
        source: "test".into(),
        version: "v1".into(),
        basis: "close".into(),
    });
    opt.instrument_pricing_overrides
        .model_config
        .vol_surface_extrapolation =
        finstack_quant_valuations_core::instruments::pricing_overrides::VolSurfaceExtrapolation::Clamp;

    // 1D theta across clean-close expiry collects the 10.0 USD ITM settlement in ThetaCarry.
    let res = opt
        .price_with_metrics(
            &mkt,
            as_of,
            &[MetricId::Theta, MetricId::ThetaCarry],
            PricingOptions::default(),
        )
        .expect("asian 1D theta across expiry");
    let carry = res.metric(MetricId::ThetaCarry).expect("theta carry");
    let theta = res.metric(MetricId::Theta).expect("theta");
    assert!((carry - 10.0).abs() < 1e-9, "carry={carry}");
    assert!(theta.is_finite() && theta < 0.0, "theta={theta}");

    // On due date with explicit Pending, 1D theta discharges on due+1 and collects 10.0 USD carry with theta=0.
    opt.past_fixings.push((expiry, 110.0));
    opt.payment_status = Some(PaymentDisposition::Pending);
    let due_mkt = market(expiry, 110.0, 0.20, 0.05, 0.0);
    let due_res = opt
        .price_with_metrics(
            &due_mkt,
            expiry,
            &[MetricId::Theta, MetricId::ThetaCarry],
            PricingOptions::default(),
        )
        .expect("asian due-date pending theta");
    assert!(
        (due_res.metric(MetricId::ThetaCarry).expect("carry") - 10.0).abs() < 1e-9,
        "due carry={:?}",
        due_res.metric(MetricId::ThetaCarry)
    );
    assert!(
        due_res.metric(MetricId::Theta).expect("theta").abs() < 1e-9,
        "due theta={:?}",
        due_res.metric(MetricId::Theta)
    );
}
