use super::*;
use crate::exotics::barrier_option::types::BarrierOption;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{DayCount, DayCountContext};
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::surfaces::{
    VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_core::types::{BarrierType, PayoutTiming};
use finstack_quant_models::types::OptionType;
use time::Month;

fn date(year: i32, month: u8, day: u8) -> Date {
    Date::from_calendar_date(year, Month::try_from(month).expect("valid month"), day)
        .expect("valid date")
}

fn market(as_of: Date, spot: f64, vol: f64, rate: f64, div_yield: f64) -> MarketContext {
    let discount = DiscountCurve::from_zero_rates(
        "USD_DISC",
        as_of,
        &[(5.0, rate)],
        finstack_quant_core::math::Compounding::Continuous,
        DayCount::Act365F,
        finstack_quant_core::math::interp::InterpStyle::MonotoneConvex,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
    )
    .expect("discount curve");
    let surface = VolSurface::builder("SPX_VOL")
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
        .insert_surface(surface)
        .insert_price(
            "SPX",
            MarketScalar::price(Money::new(spot, Currency::USD).expect("valid money fixture")),
        )
        .insert_price(
            "SPX_DIV",
            MarketScalar::unitless(div_yield).expect("valid scalar"),
        )
}

fn down_and_out_call(expiry: Date, strike: f64, barrier: f64) -> BarrierOption {
    BarrierOption {
        id: InstrumentId::new("BARRIER-BENCH"),
        underlying_ticker: "SPX".to_string(),
        strike,
        barrier,
        rebate: None,
        rebate_timing: None,
        option_type: OptionType::Call,
        position: finstack_quant_valuations_core::instruments::Position::Long,
        barrier_type: BarrierType::DownAndOut,
        expiry,
        payment_date: None,
        payment_status: None,
        flat_carry_policy: FlatCarryPolicy::ExactConstant,
        pde_config: None,
        observed_barrier_breached: None,
        monitoring_start_date: Some(date(2024, 1, 1)),
        at_hit_payment: None,
        expiry_fixing: None,
        quantity: 1.0,
        currency: Currency::USD,
        day_count: DayCount::Act365F,
        monitoring: finstack_quant_valuations_core::instruments::Monitoring::Continuous,
        discount_curve_id: "USD_DISC".into(),
        spot_id: "SPX".into(),
        vol_surface_id: "SPX_VOL".into(),
        div_yield_id: Some("SPX_DIV".into()),
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Attributes::new(),
    }
}

#[test]
fn capture_barrier_labels_only_the_mapped_civil_dates_under_gbm_and_heston() {
    use finstack_quant_models::capture::{CaptureRequest, PathRequest, with_capture};
    let as_of = date(2025, 1, 1);
    let expiry = date(2026, 1, 1);
    let observation = date(2025, 6, 5);
    let mut inst = down_and_out_call(expiry, 100.0, 70.0);
    inst.instrument_pricing_overrides.model_config.mc_paths = Some(100_000);
    inst.instrument_pricing_overrides
        .model_config
        .mc_seed_scenario = Some("base".into());
    inst.monitoring = finstack_quant_valuations_core::instruments::Monitoring::Discrete {
        observation_dates: vec![observation, expiry],
    };
    let market = market(as_of, 100.0, 0.2, 0.03, 0.0)
        .insert_stochastic_vol_model(
            finstack_quant_core::market_data::context::StochasticVolModel {
                underlying: inst.underlying_ticker.clone(),
                base_date: as_of,
                day_count: DayCount::Act365F,
                parameters:
                    finstack_quant_core::market_data::context::StochasticVolParameters::Heston {
                        v0: 0.04,
                        kappa: 1.0,
                        theta: 0.04,
                        vol_of_vol: 0.2,
                        rho: -0.5,
                    },
            },
        )
        .expect("Heston block");
    let request = CaptureRequest {
        paths: Some(PathRequest::sample(2, 11)),
        tree: None,
    };
    let gbm = BarrierOptionMcPricer::new();
    let heston = super::super::heston_mc_pricer::BarrierOptionHestonMcPricer::new();
    for pricer in [&gbm as &dyn Pricer, &heston] {
        let price = || pricer.price_dyn(&inst, &market, as_of);
        let reference = price().unwrap();
        let (observed, captured) = with_capture(Some(&request), price).unwrap();
        assert_eq!(observed.value, reference.value);
        let data = captured.unwrap().paths.unwrap();
        assert_eq!(data.factors[0].unit, "spot_quote");
        if data.model == "Heston" {
            assert_eq!(data.factors[1].unit, "annual_variance");
        }
        for path in &data.paths {
            assert!(path.dates.iter().any(Option::is_none));
            assert_eq!(
                path.dates.iter().flatten().copied().collect::<Vec<_>>(),
                [as_of, observation, expiry]
            );
        }
    }
}

#[test]
fn discrete_barrier_uses_intermediate_discount_curve_carry() {
    let as_of = date(2025, 1, 1);
    let expiry = date(2026, 1, 1);
    let observation = as_of + time::Duration::days(182);
    let curve = DiscountCurve::builder("USD_DISC")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (182.0 / 365.0, 0.99), (1.0, 0.8)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("nonflat curve");
    let market = market(as_of, 100.0, 0.0, 0.0, 0.0)
        .insert(curve)
        .expect("insert market curve");
    let mut inst = down_and_out_call(expiry, 100.0, 110.0);
    inst.instrument_pricing_overrides.model_config.mc_paths = Some(100_000);
    inst.instrument_pricing_overrides
        .model_config
        .mc_seed_scenario = Some("base".into());
    inst.barrier_type = BarrierType::UpAndOut;
    inst.monitoring = finstack_quant_valuations_core::instruments::Monitoring::Discrete {
        observation_dates: vec![observation],
    };
    let pv = BarrierOptionMcPricer::new()
        .price_internal(&inst, &market, as_of)
        .expect("GBM")
        .0;
    // S(mid) = 100/.99 < 110; terminal S=125, discounted payoff=20.
    assert!((pv.amount() - 20.0).abs() < 1e-9, "{}", pv.amount());
    let market = market
        .insert_stochastic_vol_model(
            finstack_quant_core::market_data::context::StochasticVolModel {
                underlying: inst.underlying_ticker.clone(),
                base_date: as_of,
                day_count: DayCount::Act365F,
                parameters:
                    finstack_quant_core::market_data::context::StochasticVolParameters::Heston {
                        v0: 1e-24,
                        kappa: 1.0,
                        theta: 1e-24,
                        vol_of_vol: 1e-24,
                        rho: 0.0,
                    },
            },
        )
        .expect("Heston block");
    let pv = super::super::heston_mc_pricer::BarrierOptionHestonMcPricer::new()
        .price_dyn(&inst, &market, as_of)
        .expect("Heston");
    assert!(
        (pv.value.amount() - 20.0).abs() < 1e-9,
        "{}",
        pv.value.amount()
    );
}

#[test]
fn analytical_pricer_matches_reiner_rubinstein_down_and_out_call() {
    let as_of = date(2024, 1, 1);
    let expiry = date(2024, 7, 1);
    let spot = 100.0;
    let strike = 100.0;
    let barrier = 80.0;
    let vol = 0.20;
    let rate = 0.05;
    let div_yield = 0.0;

    let option = down_and_out_call(expiry, strike, barrier);
    let market = market(as_of, spot, vol, rate, div_yield);
    let pv = option.value(&market, as_of).expect("barrier pv").amount();

    // QuantLib 1.43 AnalyticBarrierEngine, Act/365F continuous barrier.
    let expected = 6.87437874036624;

    assert!((pv - expected).abs() < 1e-12);
}

#[test]
fn analytical_pricer_adds_reiner_rubinstein_rebate_value() {
    let as_of = date(2024, 1, 1);
    let expiry = date(2025, 1, 1);
    let spot = 100.0;
    let strike = 100.0;
    let barrier = 120.0;
    let vol = 0.18;
    let rate = 0.04;
    let div_yield = 0.01;
    let rebate = 2.5;

    let market = market(as_of, spot, vol, rate, div_yield);
    let base = BarrierOption {
        barrier_type: BarrierType::UpAndOut,
        option_type: OptionType::Call,
        barrier,
        ..down_and_out_call(expiry, strike, barrier)
    };
    let with_rebate = BarrierOption {
        rebate: Some(Money::new(rebate, Currency::USD).expect("valid money fixture")),
        rebate_timing: Some(finstack_quant_core::types::PayoutTiming::AtHit),
        ..base.clone()
    };
    let with_rebate_at_expiry = BarrierOption {
        rebate_timing: Some(finstack_quant_core::types::PayoutTiming::AtExpiry),
        ..with_rebate.clone()
    };

    let base_pv = base.value(&market, as_of).expect("base pv").amount();
    let rebate_pv = with_rebate
        .value(&market, as_of)
        .expect("rebate pv")
        .amount();
    let rebate_pv_at_expiry = with_rebate_at_expiry
        .value(&market, as_of)
        .expect("rebate pv at expiry")
        .amount();

    // QuantLib 1.43 AnalyticBarrierEngine with no rebate and at-hit
    // payout. The at-expiry PV uses the discounted reflection-principle
    // hit probability. Half the rebate-difference tolerance per price.
    assert!((base_pv - 1.4258550812820079).abs() < 5e-13);
    assert!((rebate_pv - 2.24930026778177).abs() < 5e-13);
    assert!((rebate_pv_at_expiry - 2.2338432136642203).abs() < 5e-13);

    // At-hit must dominate at-expiry under positive rates.
    assert!(rebate_pv >= rebate_pv_at_expiry);
}

#[test]
fn expired_barrier_paths_cover_knock_in_and_knock_out_matrix() {
    let curves = MarketContext::new()
        .insert_price("SPX", MarketScalar::unitless(120.0).expect("valid scalar"));
    let mut base = down_and_out_call(date(2024, 7, 1), 100.0, 80.0);
    base.payment_status = Some(PaymentDisposition::Pending);

    let knocked_out = BarrierOption {
        rebate: Some(Money::from((3_i64, Currency::USD))),
        rebate_timing: Some(PayoutTiming::AtExpiry),
        observed_barrier_breached: Some(true),
        ..base.clone()
    };
    let alive_knock_out = BarrierOption {
        observed_barrier_breached: Some(false),
        ..base.clone()
    };
    let knocked_in = BarrierOption {
        barrier_type: BarrierType::UpAndIn,
        observed_barrier_breached: Some(true),
        ..base.clone()
    };
    let no_hit_knock_in = BarrierOption {
        barrier_type: BarrierType::UpAndIn,
        rebate: Some(Money::new(2.5, Currency::USD).expect("valid money fixture")),
        rebate_timing: Some(PayoutTiming::AtExpiry),
        observed_barrier_breached: Some(false),
        ..base
    };

    assert_eq!(
        price_expired_barrier(&knocked_out, &curves, date(2024, 7, 1))
            .expect("ko")
            .amount(),
        3.0
    );
    assert_eq!(
        price_expired_barrier(&alive_knock_out, &curves, date(2024, 7, 1))
            .expect("alive ko")
            .amount(),
        20.0
    );
    assert_eq!(
        price_expired_barrier(&knocked_in, &curves, date(2024, 7, 1))
            .expect("ki")
            .amount(),
        20.0
    );
    assert_eq!(
        price_expired_barrier(&no_hit_knock_in, &curves, date(2024, 7, 1))
            .expect("no hit ki")
            .amount(),
        2.5
    );
}

#[test]
fn analytical_pricer_rejects_discrete_monitoring() {
    let as_of = date(2024, 1, 1);
    let expiry = date(2024, 7, 1);
    let mut option = down_and_out_call(expiry, 100.0, 80.0);
    option.monitoring = finstack_quant_valuations_core::instruments::Monitoring::Discrete {
        observation_dates: vec![expiry],
    };
    let market = market(as_of, 100.0, 0.2, 0.05, 0.0);
    let error = BarrierOptionAnalyticalPricer
        .price_dyn(&option, &market, as_of)
        .expect_err("discrete contract cannot use continuous formula");
    assert!(error.to_string().contains("continuous monitoring"));
}

/// Curves with different native day-count conventions but the same exact
/// expiry DF must produce the same MC price. The stochastic process evolves
/// on the instrument/volatility clock, so its rate must satisfy
/// `exp(-r_model * t_vol) = DF`; using `-ln(DF) / t_disc` would create a
/// spurious price difference.

#[test]
fn model_clock_drift_is_invariant_to_curve_day_count_for_same_df() {
    use finstack_quant_models::monte_carlo::pricer::path_dependent::PathDependentPricerConfig;

    let as_of = date(2024, 1, 1);
    let expiry = date(2025, 1, 1); // 1 calendar year
    let spot = 100.0;
    let strike = 100.0;
    let barrier = 75.0;
    let vol = 0.25;
    let div_yield = 0.0;

    let t_365 = DayCount::Act365F
        .year_fraction(as_of, expiry, DayCountContext::default())
        .expect("Act/365F year fraction");
    let t_360 = DayCount::Act360
        .year_fraction(as_of, expiry, DayCountContext::default())
        .expect("Act/360 year fraction");
    let df_at_expiry = 0.951_099_128_024_717_4; // 5% continuous over 366 ACT/365F days.

    // Put the common expiry DF at the expiry's native year-fraction knot
    // on each curve. The curves therefore differ only in their coordinate
    // system, not in the economic discount factor supplied to the pricer.
    let market_365 = {
        let disc = DiscountCurve::builder("USD_DISC")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (t_365, df_at_expiry)])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("disc curve 365");
        let surface = VolSurface::builder("SPX_VOL")
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .expiries(&[0.25, 0.5, 1.0, 2.0])
            .secondary_values(&[80.0, 90.0, 100.0, 110.0, 120.0])
            .row(&[vol; 5])
            .row(&[vol; 5])
            .row(&[vol; 5])
            .row(&[vol; 5])
            .build()
            .expect("surface");
        MarketContext::new()
            .insert(disc)
            .expect("insert market curve")
            .insert_surface(surface)
            .insert_price(
                "SPX",
                MarketScalar::price(Money::new(spot, Currency::USD).expect("valid money fixture")),
            )
            .insert_price(
                "SPX_DIV",
                MarketScalar::unitless(div_yield).expect("valid scalar"),
            )
    };
    let market_360 = {
        let disc = DiscountCurve::builder("USD_DISC")
            .base_date(as_of)
            .day_count(DayCount::Act360)
            .knots([(0.0, 1.0), (t_360, df_at_expiry)])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("disc curve 360");
        let surface = VolSurface::builder("SPX_VOL")
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .expiries(&[0.25, 0.5, 1.0, 2.0])
            .secondary_values(&[80.0, 90.0, 100.0, 110.0, 120.0])
            .row(&[vol; 5])
            .row(&[vol; 5])
            .row(&[vol; 5])
            .row(&[vol; 5])
            .build()
            .expect("surface");
        MarketContext::new()
            .insert(disc)
            .expect("insert market curve")
            .insert_surface(surface)
            .insert_price(
                "SPX",
                MarketScalar::price(Money::new(spot, Currency::USD).expect("valid money fixture")),
            )
            .insert_price(
                "SPX_DIV",
                MarketScalar::unitless(div_yield).expect("valid scalar"),
            )
    };

    // Use the MC pricer explicitly so the drift branch is exercised.
    let mc_pricer = BarrierOptionMcPricer {
        config: PathDependentPricerConfig {
            seed: 42,
            steps_per_year: 50.0,
            min_steps: 50,
            ..PathDependentPricerConfig {
                chunk_size: 1000,
                ..PathDependentPricerConfig::new(100_000, 42, !cfg!(target_arch = "wasm32"), false)
            }
        },
    };
    let option = down_and_out_call(expiry, strike, barrier);

    let pv_365 = mc_pricer
        .price_internal(&option, &market_365, as_of)
        .expect("price 365")
        .0
        .amount();
    let pv_360 = mc_pricer
        .price_internal(&option, &market_360, as_of)
        .expect("price 360")
        .0
        .amount();

    // Both prices must be finite and positive (ITM call, finite DF).
    assert!(pv_365.is_finite() && pv_365 > 0.0);
    assert!(pv_360.is_finite() && pv_360 > 0.0);

    // Identical DF, model clock, vol, spot, and random seed imply identical
    // simulated paths and discounted payoffs.
    let gap = (pv_365 - pv_360).abs();
    assert!(
        gap < 1e-12,
        "curve-coordinate choice changed the price despite identical expiry DFs: \
         pv_365={pv_365}, pv_360={pv_360}, gap={gap}"
    );
}

#[test]
fn analytical_pricer_matches_put_reference_branch() {
    let as_of = date(2024, 1, 1);
    let expiry = date(2024, 9, 1);
    let spot = 100.0;
    let strike = 95.0;
    let barrier = 120.0;
    let vol = 0.22;
    let rate = 0.04;
    let div_yield = 0.01;

    let option = BarrierOption {
        barrier_type: BarrierType::UpAndOut,
        option_type: OptionType::Put,
        barrier,
        ..down_and_out_call(expiry, strike, barrier)
    };
    let market = market(as_of, spot, vol, rate, div_yield);
    let pv = option.value(&market, as_of).expect("put pv").amount();

    // QuantLib 1.43 AnalyticBarrierEngine, Act/365F up-and-out put.
    let expected = 3.9307875513677977;

    assert!((pv - expected).abs() < 1e-12);
}

/// W-43 / W-44 cross-check: the MC barrier pricer with the Brownian
/// continuous bridge active estimates the
/// *continuously*-monitored barrier price, because the bridge fills in
/// between-step crossings. It must therefore agree with the analytical
/// continuous-monitoring analytical pricer within Monte Carlo error.
///
/// Before W-43 the MC payoff layered the Broadie–Glasserman–Kou barrier
/// shift on top of the bridge, biasing the price by order `βσ√Δt`; the
/// parity below would then fail. Before W-44 the shift also pointed the
/// wrong way, compounding the error.
#[test]
fn mc_bridge_barrier_matches_analytical_continuous() {
    use finstack_quant_models::monte_carlo::pricer::path_dependent::PathDependentPricerConfig;

    let as_of = date(2024, 1, 1);
    let expiry = date(2025, 1, 1); // 1 year
    let spot = 100.0;
    let strike = 100.0;
    let barrier = 80.0;
    let vol = 0.20;
    let rate = 0.05;
    let div_yield = 0.0;

    let market = market(as_of, spot, vol, rate, div_yield);

    // Analytical continuous-monitoring reference.
    let analytical = down_and_out_call(expiry, strike, barrier);
    let analytical_pv = analytical
        .value(&market, as_of)
        .expect("analytical pv")
        .amount();

    // MC with the bridge active. A fine time grid keeps the bridge
    // approximation tight; a large path count keeps MC error small.
    let mc_option = BarrierOption {
        monitoring: finstack_quant_valuations_core::instruments::Monitoring::Continuous,
        ..down_and_out_call(expiry, strike, barrier)
    };
    let mc_pricer = BarrierOptionMcPricer {
        config: PathDependentPricerConfig {
            num_paths: 200_000,
            seed: 20240101,
            steps_per_year: 100.0,
            min_steps: 100,
            ..PathDependentPricerConfig {
                chunk_size: 1000,
                ..PathDependentPricerConfig::new(100_000, 42, !cfg!(target_arch = "wasm32"), false)
            }
        },
    };
    let mc_pv = mc_pricer
        .price_internal(&mc_option, &market, as_of)
        .expect("mc pv")
        .0
        .amount();

    // The bridge MC must converge to the continuous-monitoring price.
    // A double-counted BGK shift of order βσ√Δt with σ=0.2, Δt=0.01
    // would bias the barrier by ~1.2% — far outside this tolerance.
    let tol = 0.15;
    assert!(
        (mc_pv - analytical_pv).abs() < tol,
        "MC barrier with bridge must match analytical continuous price \
         within {tol}: mc={mc_pv:.6}, analytical={analytical_pv:.6}, \
         diff={:.6}",
        (mc_pv - analytical_pv).abs()
    );
}

/// Verify that the MC pricer captures the terminal spot at the correct maturity step.
///
/// A degenerate up-and-out call with barrier >> spot is effectively a vanilla call
/// (zero knockout probability). Its MC price must therefore equal the Black-Scholes
/// call price within MC standard error.
///
/// To make the off-by-one detectable, we use `steps_per_year = 2.0` / `min_steps = 2`
/// so the time grid has exactly 2 steps (dt = 0.5 years each).  With
/// `maturity_step = num_steps - 1 = 1`, the payoff reads the spot at t = 0.5
/// instead of t = 1.0 — a 50% underestimate of the horizon.  The resulting MC
/// price would equal the BS call at T = 0.5 (≈ 6.89) rather than at T = 1.0
/// (≈ 10.47), a gap of ~3.6 that is far outside 5 MC standard errors (≈ 0.22).
///
/// After the fix (`maturity_step = num_steps = 2`), the terminal spot is correctly
/// read at step 2 (t = 1.0) and the MC price converges to the 1-year BS call.
#[test]
fn barrier_uao_degenerate_matches_bs() {
    use finstack_quant_models::monte_carlo::pricer::path_dependent::PathDependentPricerConfig;

    let as_of = date(2024, 1, 1);
    let expiry = date(2025, 1, 1); // 1-year
    let spot = 100.0_f64;
    let strike = 100.0_f64;
    let barrier = 10_000.0_f64; // Far above spot: knockout probability ≈ 0
    let vol = 0.20_f64;
    let rate = 0.05_f64;
    let q = 0.0_f64;

    // Black-Scholes vanilla call, 366/365 years at 20% volatility.
    let bs_price_t1 = 10.468148385179154;

    // 2-step grid: num_steps = max(round(t * 2.0), 2) = 2.
    // Bug: maturity_step = 1 → spot read at t = 0.5 → price ≈ bs_call(t=0.5) ≈ 6.89.
    // Fix: maturity_step = 2 → spot read at t = 1.0 → price ≈ bs_call(t=1.0) ≈ 10.47.
    let mc_pricer = BarrierOptionMcPricer {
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

    let option = BarrierOption {
        id: InstrumentId::new("BARRIER-UAO-DEGEN-UNIT"),
        expiry_fixing: None,
        underlying_ticker: "SPX".to_string(),
        strike,
        barrier,
        rebate: None,
        rebate_timing: None,
        option_type: OptionType::Call,
        position: finstack_quant_valuations_core::instruments::Position::Long,
        barrier_type: BarrierType::UpAndOut,
        expiry,
        payment_date: None,
        payment_status: None,
        flat_carry_policy: FlatCarryPolicy::ExactConstant,
        pde_config: None,
        observed_barrier_breached: None,
        monitoring_start_date: Some(as_of),
        at_hit_payment: None,
        quantity: 1.0,
        currency: Currency::USD,
        day_count: DayCount::Act365F,
        monitoring: finstack_quant_valuations_core::instruments::Monitoring::Continuous,
        discount_curve_id: "USD_DISC".into(),
        spot_id: "SPX".into(),
        vol_surface_id: "SPX_VOL".into(),
        div_yield_id: Some("SPX_DIV".into()),
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Attributes::new(),
    };

    let mkt = market(as_of, spot, vol, rate, q);
    let mc_pv = mc_pricer
        .price_internal(&option, &mkt, as_of)
        .expect("mc price")
        .0
        .amount();

    // MC std error ≈ BS/sqrt(N) ≈ 10.47/sqrt(200_000) ≈ 0.023.
    // Off-by-one bias with 2 steps ≈ bs_call(T=1) - bs_call(T=0.5) ≈ 3.58.
    // Tight tolerance: 0.25 (≈ 11 std errors).  Bug fails spectacularly; fix passes.
    let tolerance = 0.25_f64;
    println!("BS call (T=1): {bs_price_t1:.6}");
    println!("MC call:       {mc_pv:.6}");
    println!("Difference:    {:.6}", (mc_pv - bs_price_t1).abs());
    println!("Tolerance:     {tolerance:.6}");
    assert!(
        (mc_pv - bs_price_t1).abs() < tolerance,
        "MC up-and-out call with far barrier must match BS call at T=1 within {tolerance}: \
         mc={mc_pv:.6}, bs={bs_price_t1:.6}, diff={:.6}. \
         Likely cause: maturity_step is set one step too early.",
        (mc_pv - bs_price_t1).abs()
    );
}

#[test]
fn missing_discount_curve_surfaces_as_not_found() {
    let as_of = date(2025, 1, 2);
    let curves = market(as_of, 100.0, 0.2, 0.03, 0.0);
    let mut option = down_and_out_call(date(2026, 1, 2), 100.0, 80.0);
    option.monitoring_start_date = Some(as_of);
    option.discount_curve_id = "MISSING_DISC".into();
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
fn expired_barrier_rejects_foreign_currency_spot_price() {
    let expiry = date(2024, 7, 1);
    let curves = MarketContext::new().insert_price(
        "SPX",
        MarketScalar::price(Money::new(120.0, Currency::EUR).expect("valid money fixture")),
    );
    let alive_knock_out = BarrierOption {
        observed_barrier_breached: Some(false),
        payment_status: Some(PaymentDisposition::Pending),
        ..down_and_out_call(expiry, 100.0, 80.0)
    };
    let err = price_expired_barrier(&alive_knock_out, &curves, expiry).expect_err("ccy");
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
    let err = alive_knock_out
        .value(&curves, expiry)
        .expect_err("value at expiry");
    assert!(err.to_string().contains("Currency mismatch"), "{err:?}");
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
    let option = down_and_out_call(date(2025, 1, 1), 100.0, 85.0);
    let stderr = |paths: usize| {
        let mut option = option.clone();
        option.instrument_pricing_overrides.model_config.mc_paths = Some(paths);
        let result = BarrierOptionMcPricer::new()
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
fn barrier_analytical_and_fd_greeks_require_explicit_flat_proxy_on_non_flat_curve() {
    use finstack_quant_valuations_core::instruments::PricingOptions;
    use finstack_quant_valuations_core::metrics::MetricId;

    let as_of = date(2025, 1, 1);
    let expiry = date(2026, 1, 1);
    let non_flat = DiscountCurve::builder("USD_DISC")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (0.5, 0.995), (1.0, 0.90)])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .build()
        .expect("non-flat curve");
    let mkt = market(as_of, 100.0, 0.2, 0.0, 0.0)
        .insert(non_flat)
        .expect("insert non-flat");

    let mut opt = down_and_out_call(expiry, 100.0, 85.0);
    opt.monitoring_start_date = Some(as_of);

    // Analytical pricer rejects non-flat curve under default ExactConstant.
    let err = opt
        .value(&mkt, as_of)
        .expect_err("non-flat analytical must fail");
    assert!(err.to_string().contains("terminal_matched_proxy"), "{err}");

    // compute_continuous_fd_greeks also rejects non-flat curve without explicit election.
    let bumps = finstack_quant_valuations_core::instruments::GreekBumps {
        spot_bump_decimal: 0.01,
        vol_bump_decimal: 0.01,
        rate_bump_bp: 1.0,
    };
    let fd_err = compute_continuous_fd_greeks(&opt, &mkt, as_of, bumps, None)
        .expect_err("non-flat fd greeks must fail");
    assert!(
        fd_err.to_string().contains("terminal_matched_proxy"),
        "{fd_err}"
    );

    // Explicit TerminalMatchedProxy succeeds for both pricing and FD Greeks.
    opt.flat_carry_policy = FlatCarryPolicy::TerminalMatchedProxy;
    let res = opt
        .price_with_metrics(&mkt, as_of, &[MetricId::Delta], PricingOptions::default())
        .expect("proxy succeeds");
    assert!(res.value.amount() > 0.0);
    assert!(res.metric(MetricId::Delta).expect("delta") > 0.0);
}

#[test]
fn barrier_position_payment_date_and_earned_intrinsic_cashflow_schedule() {
    use finstack_quant_cashflows::CashflowScheduleSource;
    use finstack_quant_cashflows::builder::CashflowRepresentation;
    use finstack_quant_core::cashflow::CFKind;
    use finstack_quant_valuations_core::instruments::Position;

    // Separate payment_date scales live continuous barrier value by DF(payment)/DF(expiry),
    // and Position::Short negates PV cleanly.
    let as_of = date(2025, 1, 1);
    let expiry = date(2025, 9, 21); // 263 / 365
    let payment = date(2025, 10, 21); // +30 days
    let rate = 0.042;
    let mkt = market(as_of, 105.0, 0.24, rate, 0.017);
    let mut ko = down_and_out_call(expiry, 104.0, 92.0);
    ko.option_type = OptionType::Put;
    ko.quantity = 850.0;
    ko.monitoring_start_date = Some(as_of);

    let pv_at_expiry = ko.value(&mkt, as_of).expect("expiry-paid pv").amount();
    let mut ko_delayed = ko;
    ko_delayed.payment_date = Some(payment);
    let pv_delayed = ko_delayed.value(&mkt, as_of).expect("delayed pv").amount();
    let ratio = mkt
        .get_discount("USD_DISC")
        .expect("disc")
        .df_between_dates(as_of, payment)
        .expect("df_pay")
        / mkt
            .get_discount("USD_DISC")
            .expect("disc")
            .df_between_dates(as_of, expiry)
            .expect("df_exp");
    assert!((pv_delayed - pv_at_expiry * ratio).abs() < 1e-10);

    let mut short_ko = ko_delayed.clone();
    short_ko.position = Position::Short;
    let pv_short = short_ko.value(&mkt, as_of).expect("short pv").amount();
    assert!((pv_short + pv_delayed).abs() < 1e-10);

    // Earned intrinsic cash exported in raw_cashflow_schedule at/after expiry:
    let mut earned = ko_delayed;
    earned.observed_barrier_breached = Some(false);
    earned.expiry_fixing = Some(98.0); // put intrinsic = (104 - 98) * 850 = 5,100 USD
    let post_as_of = date(2025, 10, 1);
    let sched = earned
        .raw_cashflow_schedule(&MarketContext::new(), post_as_of)
        .expect("earned intrinsic post-expiry schedule");
    assert_eq!(
        sched.get_meta().representation,
        CashflowRepresentation::Contractual
    );
    let flows = sched.get_flows();
    assert_eq!(flows.len(), 1);
    assert_eq!(flows[0].get_date(), payment);
    assert_eq!(flows[0].get_kind(), CFKind::DerivativeSettlement);
    assert!((flows[0].get_amount().amount() - 5_100.0).abs() < 1e-9);

    // Short position negates the earned intrinsic settlement row.
    earned.position = Position::Short;
    let short_sched = earned
        .raw_cashflow_schedule(&MarketContext::new(), post_as_of)
        .expect("short earned schedule");
    assert!((short_sched.get_flows()[0].get_amount().amount() + 5_100.0).abs() < 1e-9);

    // Discharged on payment date returns NoResidual.
    earned.payment_status = Some(PaymentDisposition::Discharged);
    let disch = earned
        .raw_cashflow_schedule(&MarketContext::new(), payment)
        .expect("discharged schedule");
    assert_eq!(
        disch.get_meta().representation,
        CashflowRepresentation::NoResidual
    );
    assert!(disch.get_flows().is_empty());
}

#[test]
fn barrier_option_short_position_mc_negates_and_swaps_ci_95() {
    use crate::exotics::barrier_option::heston_mc_pricer::BarrierOptionHestonMcPricer;
    use finstack_quant_core::market_data::context::{StochasticVolModel, StochasticVolParameters};
    use finstack_quant_valuations_core::instruments::Position;
    use finstack_quant_valuations_core::metrics::MetricId;
    use finstack_quant_valuations_core::pricer::Pricer;

    let as_of = date(2025, 1, 2);
    let expiry = date(2025, 7, 2);
    let mkt = market(as_of, 100.0, 0.20, 0.04, 0.01)
        .insert_stochastic_vol_model(StochasticVolModel {
            underlying: "SPX".into(),
            base_date: as_of,
            day_count: DayCount::Act365F,
            parameters: StochasticVolParameters::Heston {
                v0: 0.04,
                kappa: 2.0,
                theta: 0.04,
                vol_of_vol: 0.25,
                rho: -0.5,
            },
        })
        .expect("heston model");

    let mut short_opt = down_and_out_call(expiry, 100.0, 80.0);
    short_opt.position = Position::Short;
    short_opt.monitoring_start_date = Some(as_of);
    short_opt.instrument_pricing_overrides.model_config.mc_paths = Some(4_000);
    short_opt
        .instrument_pricing_overrides
        .model_config
        .mc_seed_scenario = Some("barrier-short-ci".into());

    for (label, res) in [
        (
            "gbm",
            BarrierOptionMcPricer::new()
                .price_dyn(&short_opt, &mkt, as_of)
                .expect("gbm short"),
        ),
        (
            "heston",
            BarrierOptionHestonMcPricer::new()
                .price_dyn(&short_opt, &mkt, as_of)
                .expect("heston short"),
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
