#[test]
fn seasoned_discrete_monitoring_requires_payoff_extremum() {
    use finstack_quant_models::types::OptionType;
    use finstack_quant_valuations_core::instruments::Monitoring;
    use time::macros::date;
    let mut option = super::LookbackOption::example().expect("example");
    option.monitoring = Monitoring::Discrete {
        observation_dates: vec![date!(2024 - 06 - 01)],
    };
    for kind in [
        super::LookbackType::FixedStrike,
        super::LookbackType::FloatingStrike,
    ] {
        for side in [OptionType::Call, OptionType::Put] {
            option.lookback_type = kind;
            option.option_type = side;
            option.observed_min = None;
            option.observed_max = None;
            assert!(super::require_observed_extremum_at(&option, date!(2024 - 05 - 31)).is_ok());
            assert!(super::require_observed_extremum_at(&option, date!(2024 - 06 - 02)).is_err());
            assert!(super::require_observed_extremum_at(&option, option.expiry).is_err());
            option.observed_min = Some(90.0);
            option.observed_max = Some(110.0);
            assert!(super::require_observed_extremum_at(&option, date!(2024 - 06 - 02)).is_ok());
        }
    }
}

use super::*;
use crate::exotics::lookback_option::{LookbackOption, LookbackType};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::DayCount;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::surfaces::{
    VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId, PriceId};
use finstack_quant_models::types::OptionType;
use finstack_quant_valuations_core::instruments::Monitoring;
use time::Month;

fn date(year: i32, month: u8, day: u8) -> Date {
    Date::from_calendar_date(year, Month::try_from(month).expect("valid month"), day)
        .expect("valid date")
}

fn market(as_of: Date, spot: f64, vol: f64, rate: f64, div_yield: f64) -> MarketContext {
    let curve = DiscountCurve::from_zero_rates(
        "USD-OIS",
        as_of,
        &[(10.0, rate)],
        finstack_quant_core::math::Compounding::Continuous,
        DayCount::Act365F,
        finstack_quant_core::math::interp::InterpStyle::MonotoneConvex,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
    )
    .expect("discount curve");
    let surface = VolSurface::builder("SPX-VOL")
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&[0.25, 0.5, 1.0, 2.0])
        .secondary_values(&[80.0, 100.0, 120.0, 150.0])
        .row(&[vol, vol, vol, vol])
        .row(&[vol, vol, vol, vol])
        .row(&[vol, vol, vol, vol])
        .row(&[vol, vol, vol, vol])
        .build()
        .expect("vol surface");

    MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
        .insert_surface(surface)
        .insert_price(
            "SPX-SPOT",
            MarketScalar::price(Money::new(spot, Currency::USD).expect("valid money fixture")),
        )
        .insert_price(
            "SPX-DIV",
            MarketScalar::unitless(div_yield).expect("valid scalar"),
        )
}

fn default_authority() -> finstack_quant_core::market_data::scalars::SeriesAuthority {
    finstack_quant_core::market_data::scalars::SeriesAuthority {
        source: "official".into(),
        version: "final".into(),
        basis: "close".into(),
    }
}

fn fixed_strike_call(expiry: Date, strike: f64, observed_max: Option<f64>) -> LookbackOption {
    LookbackOption::builder()
        .id(InstrumentId::new("LOOKBACK-FIXED-CALL"))
        .underlying_ticker("SPX".to_string())
        .strike_opt(Some(strike))
        .option_type(OptionType::Call)
        .position(finstack_quant_valuations_core::instruments::Position::Long)
        .lookback_type(LookbackType::FixedStrike)
        .expiry(expiry)
        .fixing_authority_opt(Some(default_authority()))
        .quantity(1.0)
        .currency(Currency::USD)
        .day_count(DayCount::Act365F)
        .discount_curve_id(CurveId::new("USD-OIS"))
        .spot_id("SPX-SPOT".into())
        .vol_surface_id(CurveId::new("SPX-VOL"))
        .div_yield_id_opt(Some(PriceId::new("SPX-DIV")))
        .monitoring(Monitoring::Continuous)
        .observed_max_opt(observed_max)
        .attributes(Attributes::new())
        .build()
        .expect("lookback option")
}

fn fixed_strike_put(expiry: Date, strike: f64, observed_min: Option<f64>) -> LookbackOption {
    LookbackOption::builder()
        .id(InstrumentId::new("LOOKBACK-FIXED-PUT"))
        .underlying_ticker("SPX".to_string())
        .strike_opt(Some(strike))
        .option_type(OptionType::Put)
        .position(finstack_quant_valuations_core::instruments::Position::Long)
        .lookback_type(LookbackType::FixedStrike)
        .expiry(expiry)
        .fixing_authority_opt(Some(default_authority()))
        .quantity(1.0)
        .currency(Currency::USD)
        .day_count(DayCount::Act365F)
        .discount_curve_id(CurveId::new("USD-OIS"))
        .spot_id("SPX-SPOT".into())
        .vol_surface_id(CurveId::new("SPX-VOL"))
        .div_yield_id_opt(Some(PriceId::new("SPX-DIV")))
        .monitoring(Monitoring::Continuous)
        .observed_min_opt(observed_min)
        .attributes(Attributes::new())
        .build()
        .expect("lookback option")
}

fn floating_strike_call(expiry: Date, observed_min: Option<f64>) -> LookbackOption {
    LookbackOption::builder()
        .id(InstrumentId::new("LOOKBACK-FLOAT-CALL"))
        .underlying_ticker("SPX".to_string())
        .strike_opt(None)
        .option_type(OptionType::Call)
        .position(finstack_quant_valuations_core::instruments::Position::Long)
        .lookback_type(LookbackType::FloatingStrike)
        .expiry(expiry)
        .fixing_authority_opt(Some(default_authority()))
        .quantity(1.0)
        .currency(Currency::USD)
        .day_count(DayCount::Act365F)
        .discount_curve_id(CurveId::new("USD-OIS"))
        .spot_id("SPX-SPOT".into())
        .vol_surface_id(CurveId::new("SPX-VOL"))
        .div_yield_id_opt(Some(PriceId::new("SPX-DIV")))
        .monitoring(Monitoring::Continuous)
        .observed_min_opt(observed_min)
        .attributes(Attributes::new())
        .build()
        .expect("lookback option")
}

fn floating_strike_put(expiry: Date, observed_max: Option<f64>) -> LookbackOption {
    LookbackOption::builder()
        .id(InstrumentId::new("LOOKBACK-FLOAT-PUT"))
        .underlying_ticker("SPX".to_string())
        .strike_opt(None)
        .option_type(OptionType::Put)
        .position(finstack_quant_valuations_core::instruments::Position::Long)
        .lookback_type(LookbackType::FloatingStrike)
        .expiry(expiry)
        .fixing_authority_opt(Some(default_authority()))
        .quantity(1.0)
        .currency(Currency::USD)
        .day_count(DayCount::Act365F)
        .discount_curve_id(CurveId::new("USD-OIS"))
        .spot_id("SPX-SPOT".into())
        .vol_surface_id(CurveId::new("SPX-VOL"))
        .div_yield_id_opt(Some(PriceId::new("SPX-DIV")))
        .monitoring(Monitoring::Continuous)
        .observed_max_opt(observed_max)
        .attributes(Attributes::new())
        .build()
        .expect("lookback option")
}

#[test]
fn analytical_pricer_matches_fixed_strike_lookback_call_benchmark() {
    let as_of = date(2025, 1, 1);
    let expiry = date(2026, 1, 1);
    let spot = 100.0;
    let strike = 100.0;
    let observed_max = 120.0;
    let rate = 0.05;
    let div_yield = 0.0;
    let vol = 0.20;

    let option = fixed_strike_call(expiry, strike, Some(observed_max));
    let market = market(as_of, spot, vol, rate, div_yield);
    let pv = option.value(&market, as_of).expect("lookback pv").amount();

    // QuantLib 1.43 AnalyticContinuousFixedLookbackEngine, ACT/365F, USD.
    let expected = 25.104_386_272_644_177;

    assert!((pv - expected).abs() < 1e-12);
}

#[test]
fn analytical_pricer_matches_floating_strike_lookback_put_benchmark() {
    let as_of = date(2025, 1, 1);
    let expiry = date(2026, 1, 1);
    let spot = 100.0;
    let observed_max = 130.0;
    let rate = 0.03;
    let div_yield = 0.01;
    let vol = 0.25;

    let option = floating_strike_put(expiry, Some(observed_max));
    let market = market(as_of, spot, vol, rate, div_yield);
    let pv = option.value(&market, as_of).expect("lookback pv").amount();

    // QuantLib 1.43 AnalyticContinuousFloatingLookbackEngine, ACT/365F, USD.
    let expected = 32.160_950_341_476_64;

    assert!((pv - expected).abs() < 1e-12);
}

#[test]
fn analytical_pricer_matches_fixed_strike_lookback_put_benchmark() {
    let as_of = date(2025, 1, 1);
    let expiry = date(2026, 1, 1);
    let spot = 100.0;
    let strike = 100.0;
    let observed_min = 82.0;
    let rate = 0.03;
    let div_yield = 0.01;
    let vol = 0.25;

    let option = fixed_strike_put(expiry, strike, Some(observed_min));
    let market = market(as_of, spot, vol, rate, div_yield);
    let pv = option.value(&market, as_of).expect("lookback pv").amount();

    // QuantLib 1.43 AnalyticContinuousFixedLookbackEngine, ACT/365F, USD.
    let expected = 22.021_294_563_843_39;

    assert!((pv - expected).abs() < 1e-12);
}

#[test]
fn analytical_pricer_matches_floating_strike_lookback_call_benchmark() {
    let as_of = date(2025, 1, 1);
    let expiry = date(2026, 1, 1);
    let spot = 100.0;
    let observed_min = 85.0;
    let rate = 0.04;
    let div_yield = 0.0;
    let vol = 0.18;

    let option = floating_strike_call(expiry, Some(observed_min));
    let market = market(as_of, spot, vol, rate, div_yield);
    let pv = option.value(&market, as_of).expect("lookback pv").amount();

    // QuantLib 1.43 AnalyticContinuousFloatingLookbackEngine, ACT/365F, USD.
    let expected = 20.592_215_442_455_686;

    assert!((pv - expected).abs() < 1e-12);
}

#[test]
fn expired_lookback_payoff_covers_remaining_option_shapes() {
    let expiry = date(2025, 1, 1);

    let fixed_put = fixed_strike_put(expiry, 100.0, Some(82.0));
    let floating_call = floating_strike_call(expiry, Some(84.0));
    let floating_put = floating_strike_put(expiry, Some(130.0));

    let fixed_put_payoff = expired_lookback_payoff(&fixed_put, 95.0).expect("fixed put payoff");
    let floating_call_payoff =
        expired_lookback_payoff(&floating_call, 96.0).expect("floating call payoff");
    let floating_put_payoff =
        expired_lookback_payoff(&floating_put, 96.0).expect("floating put payoff");

    assert!((fixed_put_payoff - 18.0).abs() < 1e-12);
    assert!((floating_call_payoff - 12.0).abs() < 1e-12);
    assert!((floating_put_payoff - 34.0).abs() < 1e-12);
}

#[test]
fn expired_lookback_payoff_requires_strike_for_fixed_strike_options() {
    let mut option = fixed_strike_put(date(2025, 1, 1), 100.0, Some(90.0));
    option.strike = None;

    let err = expired_lookback_payoff(&option, 100.0).expect_err("missing strike should error");
    assert!(err.to_string().contains("requires a strike"));
}

/// `model_config.mc_antithetic` must reach the lookback Monte Carlo
/// engine through the shared `merged_path_config`; toggling it changes the
/// simulated streams and therefore the PV.
#[test]
fn fresh_continuous_window_requires_evidence_before_market_lookup() {
    let as_of = date(2025, 1, 2);
    let mut option = fixed_strike_call(date(2026, 1, 2), 100., None);
    for start in [None, Some(date(2025, 1, 1)), Some(date(2025, 1, 3))] {
        option.monitoring_start = start;
        let error = option.value(&MarketContext::new(), as_of).unwrap_err();
        assert!(error.to_string().contains("monitoring"));
    }
    option.monitoring_start = Some(as_of);
    assert!(
        option
            .value(&market(as_of, 100., 0.25, 0.03, 0.), as_of)
            .is_ok()
    );
}

#[test]
fn completed_fixed_schedule_needs_no_terminal_price() {
    let expiry = date(2025, 1, 31);
    let mut option = fixed_strike_call(expiry, 100., Some(120.));
    option.monitoring = finstack_quant_valuations_core::instruments::Monitoring::Discrete {
        observation_dates: vec![date(2025, 1, 30)],
    };
    option.payment_status = Some(PaymentDisposition::Pending);
    assert_eq!(
        option
            .value(&MarketContext::new(), expiry)
            .unwrap()
            .amount(),
        20.
    );
}

#[test]
fn lookback_honours_mc_antithetic() {
    let as_of = date(2025, 1, 1);
    let expiry = date(2026, 1, 1);
    let market = market(as_of, 100.0, 0.20, 0.05, 0.0);
    let mut option = fixed_strike_call(expiry, 100.0, None);
    option.monitoring_start = Some(as_of);
    option.instrument_pricing_overrides.model_config.mc_paths = Some(2_000);

    let pv_with = |antithetic: bool| {
        let mut inst = option.clone();
        inst.instrument_pricing_overrides.model_config.mc_antithetic = Some(antithetic);
        LookbackOptionMcPricer::new()
            .price_internal(&inst, &market, as_of)
            .expect("mc price")
            .0
            .amount()
    };

    assert_ne!(
        pv_with(false).to_bits(),
        pv_with(true).to_bits(),
        "mc_antithetic must change the simulated streams"
    );
}

#[test]
fn lookback_mc_includes_terminal_step_in_extremum() {
    use finstack_quant_models::monte_carlo::pricer::path_dependent::PathDependentPricerConfig;

    let as_of = date(2024, 1, 1);
    let expiry = date(2025, 1, 1); // 1-year
    let spot = 100.0_f64;
    let strike = 100.0_f64;
    let vol = 0.20_f64;
    let rate = 0.05_f64;
    let q = 0.0_f64;

    let mc_pricer = LookbackOptionMcPricer {
        config: PathDependentPricerConfig {
            num_paths: 200_000,
            seed: 20240101,
            steps_per_year: 2.0, // forces num_steps = 2
            min_steps: 2,
            ..PathDependentPricerConfig {
                chunk_size: 1000,
                ..PathDependentPricerConfig::new(100_000, 42, !cfg!(target_arch = "wasm32"), false)
            }
        },
    };

    let mut option = fixed_strike_call(expiry, strike, None);
    option.monitoring = finstack_quant_valuations_core::instruments::Monitoring::Discrete {
        observation_dates: vec![as_of + time::Duration::days(183), expiry],
    };
    let mkt = market(as_of, spot, vol, rate, q);

    let mc_pv = mc_pricer
        .price_internal(&option, &mkt, as_of)
        .expect("mc price")
        .0
        .amount();

    // Independent conditional lognormal integration. Condition on the
    // day-183 spot and integrate the terminal payoff for day 366, then
    // use 128-point Gauss-Legendre quadrature on each side of strike.
    // USD 0.165 is five MC standard errors (0.03293332 at 200k paths).
    assert!(
        (mc_pv - 12.20113560020579).abs() < 0.165,
        "lookback {mc_pv}"
    );
}

#[test]
fn expired_discrete_lookback_only_observes_scheduled_expiry() {
    let expiry = date(2025, 1, 31);
    // Fixed strike 110, historical minimum and maximum both 100.
    // Rows give the contractual USD payoff for a fixed and floating strike.
    for (include_expiry, side, terminal, fixed, floating) in [
        (false, OptionType::Call, 50.0, 0.0, 0.0),
        (false, OptionType::Call, 150.0, 0.0, 50.0),
        (false, OptionType::Put, 50.0, 10.0, 50.0),
        (false, OptionType::Put, 150.0, 10.0, 0.0),
        (true, OptionType::Call, 50.0, 0.0, 0.0),
        (true, OptionType::Call, 150.0, 40.0, 50.0),
        (true, OptionType::Put, 50.0, 60.0, 50.0),
        (true, OptionType::Put, 150.0, 10.0, 0.0),
    ] {
        let mut option = fixed_strike_call(expiry, 110.0, Some(100.0));
        option.option_type = side;
        option.observed_min = Some(100.0);
        option.monitoring = finstack_quant_valuations_core::instruments::Monitoring::Discrete {
            observation_dates: if include_expiry {
                vec![date(2025, 1, 30), expiry]
            } else {
                vec![date(2025, 1, 30)]
            },
        };
        assert_eq!(
            expired_lookback_payoff(&option, terminal).expect("fixed payoff"),
            fixed
        );
        option.lookback_type = LookbackType::FloatingStrike;
        assert_eq!(
            expired_lookback_payoff(&option, terminal).expect("floating payoff"),
            floating
        );
    }
}

#[test]
fn discrete_lookback_live_to_expiry_preserves_monitoring_payoff() {
    let as_of = date(2025, 1, 30);
    let expiry = date(2025, 1, 31);
    for (include_expiry, expected) in [(false, 0.0), (true, 40.0)] {
        for option_type in [OptionType::Call, OptionType::Put] {
            let (spot, strike) = if option_type == OptionType::Call {
                (150.0, 110.0)
            } else {
                (50.0, 90.0)
            };
            let mut option = if option_type == OptionType::Call {
                fixed_strike_call(expiry, strike, Some(100.0))
            } else {
                fixed_strike_put(expiry, strike, Some(100.0))
            };
            option
                .instrument_pricing_overrides
                .model_config
                .vol_surface_extrapolation =
                finstack_quant_valuations_core::instruments::pricing_overrides::VolSurfaceExtrapolation::Clamp;
            option.monitoring = finstack_quant_valuations_core::instruments::Monitoring::Discrete {
                observation_dates: if include_expiry {
                    vec![date(2025, 1, 29), expiry]
                } else {
                    vec![date(2025, 1, 29)]
                },
            };
            let curves = market(as_of, spot, 0.0, 0.0, 0.0);
            let live = option
                .value(&curves, as_of)
                .expect("live discrete payoff")
                .amount();
            option.expiry_fixing = Some(spot);
            option.payment_status = Some(PaymentDisposition::Pending);
            let terminal = option
                .value(&curves, expiry)
                .expect("expiry payoff")
                .amount();
            assert!(
                (live - expected).abs() < 1e-10,
                "{option_type:?}: live={live}, expected={expected}"
            );
            assert!(
                (terminal - expected).abs() < 1e-10,
                "{option_type:?}: terminal={terminal}, expected={expected}"
            );
        }
    }
}

#[test]
fn missing_discount_curve_surfaces_as_not_found() {
    let as_of = date(2025, 1, 2);
    let curves = market(as_of, 100.0, 0.25, 0.03, 0.0);
    let mut option = fixed_strike_call(date(2026, 1, 2), 100.0, None);
    option.monitoring_start = Some(as_of);
    option.discount_curve_id = CurveId::new("MISSING-OIS");
    let err = option.value(&curves, as_of).expect_err("missing curve");
    assert!(
        matches!(
            err,
            finstack_quant_core::Error::Input(finstack_quant_core::InputError::NotFound { .. })
        ),
        "missing discount curve must stay NotFound, got {err:?}"
    );
}

#[test]
fn foreign_currency_spot_price_is_rejected_on_every_path() {
    let as_of = date(2025, 1, 2);
    let expiry = date(2026, 1, 2);
    let curves = market(as_of, 100.0, 0.25, 0.03, 0.0).insert_price(
        "SPX-SPOT",
        MarketScalar::price(Money::new(100.0, Currency::EUR).expect("valid money fixture")),
    );

    // Continuous monitoring: analytical pricer.
    let mut continuous = fixed_strike_call(expiry, 100.0, None);
    continuous.monitoring_start = Some(as_of);
    let err = continuous.value(&curves, as_of).expect_err("analytical");
    assert!(
        err.to_string().contains("Currency mismatch"),
        "analytical: {err:?}"
    );

    // Expired at expiry without a fixing: terminal spot read.
    let mut expiring = fixed_strike_call(as_of, 100.0, Some(110.0));
    expiring.expiry_fixing = None;
    expiring.payment_status = Some(PaymentDisposition::Pending);
    let err = expiring.value(&curves, as_of).expect_err("terminal spot");
    assert!(
        err.to_string().contains("Currency mismatch"),
        "terminal: {err:?}"
    );

    // Discrete monitoring: Monte Carlo pricer.
    let mut discrete = fixed_strike_call(expiry, 100.0, None);
    discrete.monitoring = finstack_quant_valuations_core::instruments::Monitoring::Discrete {
        observation_dates: vec![date(2025, 7, 1), expiry],
    };
    let err = discrete.value(&curves, as_of).expect_err("mc");
    assert!(
        matches!(
            err,
            finstack_quant_core::Error::CurrencyMismatch {
                expected: Currency::USD,
                actual: Currency::EUR,
            }
        ),
        "mc: {err:?}"
    );
}

#[test]
fn expired_continuous_lookback_requires_observed_extremum_and_validates_invariants() {
    let expiry = date(2025, 1, 31);
    let curves = market(expiry, 110.0, 0.25, 0.03, 0.0);
    let mut unrecorded_call = fixed_strike_call(expiry, 100.0, None);
    unrecorded_call.monitoring_start = Some(date(2025, 1, 30));
    assert!(unrecorded_call.value(&curves, expiry).is_err());

    let mut bad = fixed_strike_call(expiry, 100.0, Some(120.0));
    bad.observed_min = Some(130.0);
    assert!(bad.validate_invariants().is_err());

    let mut floating_with_strike = floating_strike_call(expiry, Some(90.0));
    floating_with_strike.strike = Some(100.0);
    assert!(floating_with_strike.validate_invariants().is_err());

    assert_eq!(unrecorded_call.expiry(), Some(expiry));
    let rolled = unrecorded_call
        .theta_observed_state(
            &curves,
            date(2025, 1, 30),
            expiry,
            unrecorded_call.default_model(),
        )
        .expect("theta roll")
        .expect("records observed_max at expiry");
    let rolled_lookback = rolled
        .as_any()
        .downcast_ref::<LookbackOption>()
        .expect("downcast LookbackOption");
    assert_eq!(rolled_lookback.observed_max, Some(110.0));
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
    let mut option = fixed_strike_call(date(2025, 1, 1), 100.0, None);
    option.monitoring_start = Some(as_of);
    let stderr = |paths: usize| {
        let mut option = option.clone();
        option.instrument_pricing_overrides.model_config.mc_paths = Some(paths);
        let result = LookbackOptionMcPricer::new()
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
fn dv01_reprices_with_the_requested_model() {
    use finstack_quant_valuations_core::instruments::PricingOptions;
    use finstack_quant_valuations_core::metrics::MetricId;

    let as_of = date(2025, 1, 2);
    let curves = market(as_of, 100.0, 0.25, 0.03, 0.0);
    let mut option = fixed_strike_call(date(2026, 1, 2), 100.0, None);
    option.instrument_pricing_overrides.model_config.mc_paths = Some(2_000);
    option.monitoring_start = Some(as_of);
    let mc = PricingOptions::default().with_model(ModelKey::MonteCarloGBM);

    let dv01 = option
        .price_with_metrics(&curves, as_of, &[MetricId::Dv01], mc)
        .expect("mc dv01")
        .metric(MetricId::Dv01)
        .expect("dv01 present");

    // Offline NumPy reflection-principle reference with 2,000 Philox
    // streams and 252 intervals, one uniform per bridge and none at
    // inception (MC19). Discounted USD values at 2.99% and 3.01%
    // are 22.58625784220261 and 22.59454435983029.
    let expected = 0.004_143_258_813_840_589;
    assert!(
        (dv01 - expected).abs() <= 1e-9 * expected.abs().max(1e-12),
        "MC dv01 {dv01} must match the same-model central bump {expected}"
    );
}

#[test]
fn lookback_cashflow_schedule_handles_closed_discrete_fixed_strike_and_post_expiry_claim() {
    use finstack_quant_cashflows::CashflowScheduleSource;
    use finstack_quant_cashflows::builder::CashflowRepresentation;
    use finstack_quant_core::cashflow::CFKind;
    use finstack_quant_valuations_core::instruments::{PaymentDisposition, Position};

    // (a) Discrete fixed-strike call whose final observation has already closed (as_of < expiry):
    // Accepted record `asset-lookback.md` independent calculation:
    // Q = 1,000, K = 110, observed_max = 115 -> cash = 5,000 USD, PV = 4,970 USD at DF = 0.994.
    let as_of = date(2025, 6, 15);
    let expiry = date(2025, 9, 15);
    let payment = date(2025, 9, 20);
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (97.0 / 365.0, 0.994)])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .build()
        .expect("curve");
    let mkt = MarketContext::new().insert(curve).expect("insert curve");

    let mut opt = fixed_strike_call(expiry, 110.0, Some(115.0));
    opt.quantity = 1_000.0;
    opt.payment_date = Some(payment);
    opt.monitoring = Monitoring::Discrete {
        observation_dates: vec![date(2025, 3, 15), date(2025, 6, 1)],
    };

    // Pricing requires no live spot/vol and discounts deterministically to payment_date.
    let pv = opt.value(&mkt, as_of).expect("closed discrete pv").amount();
    assert!((pv - 4_970.0).abs() < 1e-9, "got {pv}");

    let sched = opt
        .raw_cashflow_schedule(&mkt, as_of)
        .expect("closed discrete fixed-strike schedule before expiry");
    assert_eq!(
        sched.get_meta().representation,
        CashflowRepresentation::Contractual
    );
    let flows = sched.get_flows();
    assert_eq!(flows.len(), 1);
    assert_eq!(flows[0].get_date(), payment);
    assert_eq!(flows[0].get_kind(), CFKind::DerivativeSettlement);
    assert!((flows[0].get_amount().amount() - 5_000.0).abs() < 1e-9);
    assert!(flows[0].get_settlement_source().is_some());

    // (b) Post-expiry retained realized claim (expiry < post_as_of <= payment_date):
    let post_as_of = date(2025, 9, 17);
    let mut cont = fixed_strike_call(expiry, 110.0, Some(115.0));
    cont.quantity = 1_000.0;
    cont.payment_date = Some(payment);
    cont.expiry_fixing = Some(130.0);
    cont.position = Position::Short;

    let post_sched = cont
        .raw_cashflow_schedule(&MarketContext::new(), post_as_of)
        .expect("post-expiry retained claim schedule");
    assert_eq!(
        post_sched.get_meta().representation,
        CashflowRepresentation::Contractual
    );
    // max(115, 130) - 110 = 20 * 1000 = 20,000; Short -> -20,000.
    assert!((post_sched.get_flows()[0].get_amount().amount() + 20_000.0).abs() < 1e-9);

    // On payment date: Pending pays par; Discharged gives 0 / NoResidual.
    cont.payment_status = Some(PaymentDisposition::Pending);
    assert!(
        (cont
            .value(&MarketContext::new(), payment)
            .expect("pending")
            .amount()
            + 20_000.0)
            .abs()
            < 1e-9
    );
    cont.payment_status = Some(PaymentDisposition::Discharged);
    assert_eq!(
        cont.value(&MarketContext::new(), payment)
            .expect("discharged")
            .amount(),
        0.0
    );
    let disch_sched = cont
        .raw_cashflow_schedule(&MarketContext::new(), payment)
        .expect("discharged schedule");
    assert_eq!(
        disch_sched.get_meta().representation,
        CashflowRepresentation::NoResidual
    );
    assert!(disch_sched.get_flows().is_empty());
}

#[test]
fn lookback_analytical_requires_explicit_flat_carry_proxy_on_non_flat_curve() {
    use crate::exotics::lookback_option::types::FlatCarryPolicy;

    let as_of = date(2025, 1, 1);
    let expiry = date(2026, 1, 1);
    let non_flat = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (0.5, 0.995), (1.0, 0.90)])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .build()
        .expect("non-flat curve");
    let curves = market(as_of, 100.0, 0.2, 0.0, 0.0)
        .insert(non_flat)
        .expect("insert non-flat");

    let mut opt = fixed_strike_call(expiry, 100.0, Some(100.0));
    opt.monitoring_start = Some(as_of);

    // Default ExactConstant must reject the non-flat curve.
    let err = opt
        .value(&curves, as_of)
        .expect_err("non-flat curve without flat proxy election must error");
    assert!(err.to_string().contains("terminal_matched_proxy"), "{err}");

    // Explicit TerminalMatchedProxy election succeeds.
    opt.flat_carry_policy = FlatCarryPolicy::TerminalMatchedProxy;
    let pv = opt
        .value(&curves, as_of)
        .expect("elected proxy succeeds")
        .amount();
    assert!(pv > 0.0 && pv.is_finite());
}

#[test]
fn lookback_short_mc_negates_ci_95_and_dated_theta_crosses_expiry_and_pending_due() {
    use finstack_quant_valuations_core::instruments::{
        PaymentDisposition, Position, PricingOptions,
    };
    use finstack_quant_valuations_core::metrics::MetricId;
    use finstack_quant_valuations_core::pricer::Pricer;

    // 1. Short-position MC 95% CI brackets negative PV.
    let as_of = date(2025, 1, 2);
    let expiry = date(2025, 7, 2);
    let mkt = market(as_of, 100.0, 0.25, 0.04, 0.01);
    let mut short_opt = fixed_strike_call(expiry, 100.0, None);
    short_opt.position = Position::Short;
    short_opt.monitoring_start = Some(as_of);
    short_opt.instrument_pricing_overrides.model_config.mc_paths = Some(4_000);
    let mc_res = LookbackOptionMcPricer::new()
        .price_dyn(&short_opt, &mkt, as_of)
        .expect("short lookback MC");
    let pv = mc_res.value.amount();
    let ci_lo = *mc_res
        .get_measures()
        .get(&MetricId::custom("mc_ci_95_low"))
        .expect("ci_95_low");
    let ci_hi = *mc_res
        .get_measures()
        .get(&MetricId::custom("mc_ci_95_high"))
        .expect("ci_95_high");
    assert!(
        pv < 0.0 && ci_lo < pv && pv < ci_hi && ci_hi < 0.0,
        "lookback short MC: expected ci_lo < pv < ci_hi < 0, got [{ci_lo}, {ci_hi}] around {pv}"
    );

    // 2. Dated 1D theta crossing clean-close expiry collects 10.0 USD ITM settlement.
    let exp2 = date(2025, 4, 2);
    let t_before = date(2025, 4, 1);
    let mkt_before = market(t_before, 110.0, 0.20, 0.05, 0.0);
    let mut lb = fixed_strike_call(exp2, 100.0, Some(110.0));
    lb.monitoring_start = Some(date(2025, 1, 2));
    lb.instrument_pricing_overrides
        .model_config
        .vol_surface_extrapolation =
        finstack_quant_valuations_core::instruments::pricing_overrides::VolSurfaceExtrapolation::Clamp;
    let res = lb
        .price_with_metrics(
            &mkt_before,
            t_before,
            &[MetricId::Theta, MetricId::ThetaCarry],
            PricingOptions::default(),
        )
        .expect("lookback 1D theta across expiry");
    assert!(
        (res.metric(MetricId::ThetaCarry).expect("carry") - 10.0).abs() < 1e-9,
        "carry={:?}",
        res.metric(MetricId::ThetaCarry)
    );
    assert!(res.metric(MetricId::Theta).expect("theta") < 0.0);

    // 3. Due-date Pending rolls past expiry cleanly with 10.0 USD carry and theta = 0.
    lb.expiry_fixing = Some(110.0);
    lb.payment_status = Some(PaymentDisposition::Pending);
    let mkt_due = market(exp2, 110.0, 0.20, 0.05, 0.0);
    let due_res = lb
        .price_with_metrics(
            &mkt_due,
            exp2,
            &[MetricId::Theta, MetricId::ThetaCarry],
            PricingOptions::default(),
        )
        .expect("lookback due-date pending theta");
    assert!((due_res.metric(MetricId::ThetaCarry).expect("carry") - 10.0).abs() < 1e-9);
    assert!(due_res.metric(MetricId::Theta).expect("theta").abs() < 1e-9);
}
