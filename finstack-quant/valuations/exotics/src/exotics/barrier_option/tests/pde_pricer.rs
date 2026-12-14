use super::*;
use crate::exotics::barrier_option::types::BarrierOption;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::DayCount;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::surfaces::{
    VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::BarrierType;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_models::types::OptionType;
use time::Month;

fn date(year: i32, month: u8, day: u8) -> Date {
    Date::from_calendar_date(year, Month::try_from(month).expect("valid month"), day)
        .expect("valid date")
}

fn market(as_of: Date, spot: f64, vol: f64, rate: f64) -> MarketContext {
    let discount = DiscountCurve::builder("USD_DISC")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (5.0, (-rate * 5.0).exp())])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");
    let surface = VolSurface::builder("SPX_VOL")
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&[0.25, 0.5, 1.0, 2.0])
        .secondary_values(&[60.0, 80.0, 100.0, 120.0, 140.0])
        .row(&[vol; 5])
        .row(&[vol; 5])
        .row(&[vol; 5])
        .row(&[vol; 5])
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
}

fn barrier_option(
    barrier_type: BarrierType,
    option_type: OptionType,
    expiry: Date,
    strike: f64,
    barrier: f64,
) -> BarrierOption {
    BarrierOption {
        expiry_fixing: None,
        id: InstrumentId::new("BARRIER-PDE-TEST"),
        underlying_ticker: "SPX".to_string(),
        strike,
        barrier,
        rebate: None,
        rebate_timing: None,
        option_type,
        barrier_type,
        expiry,
        observed_barrier_breached: None,
        quantity: 1.0,
        currency: Currency::USD,
        day_count: DayCount::Act365F,
        monitoring: finstack_quant_valuations_core::instruments::Monitoring::Continuous,
        discount_curve_id: "USD_DISC".into(),
        spot_id: "SPX".into(),
        vol_surface_id: "SPX_VOL".into(),
        div_yield_id: None,
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Attributes::new(),
    }
}

/// Exact bit patterns of the barrier PDE pricer (continuous and discrete
/// monitoring), captured before the `TimeStepper` trait was replaced by
/// the concrete `ThetaStepper`. macOS and the Linux libm on GitHub
/// Actions each have one pattern.
#[rustfmt::skip]
const BARRIER_PDE_PIN: &[u64] = &[
    0x40223cefad505edc, 0x4026ccb20dcfa678, 0x3fb5b3baf9065e23, 0x3fd7c45b213973e4,
    0x4009e4687b5f3ea4, 0x3feea3021fe081d0, 0x401d85c591709606, 0x401c610bed6e6290,
    0x3fe60bef814818ea, 0x3ffa7352f64660c5, 0x401b391122781541, 0x401d2bd07148443b,
    0x40275548b49fed1f, 0x4025674b21ed1b07, 0x3fe51c02da16ced0, 0x3fc5fabdb96b3ba0,
];

/// Linux libm (GitHub Actions) twin of `BARRIER_PDE_PIN`.
#[rustfmt::skip]
const LINUX_BARRIER_PDE_PIN: &[u64] = &[
    0x40223cefad505ebe, 0x4026ccb20dcfa68c, 0x3fb5b3baf9065e4e, 0x3fd7c45b2139740d,
    0x4009e4687b5f3e38, 0x3feea3021fe0821f, 0x401d85c5917095fd, 0x401c610bed6e62ae,
    0x3fe60bef814818ea, 0x3ffa7352f64660c5, 0x401b39112278152a, 0x401d2bd07148442f,
    0x40275548b49fed20, 0x4025674b21ed1b07, 0x3fe51c02da16cfe8, 0x3fc5fabdb96b3b00,
];

// Ubuntu 24.04.5, runner image 20261111.127.1, Rust 1.97.1.
#[rustfmt::skip]
const UBUNTU_24_04_5_BARRIER_PDE_PIN: &[u64] = &[
    0x40223cefad505ebe, 0x4026ccb20dcfa68c, 0x3fb5b3baf9065e4e, 0x3fd7c45b2139740e,
    0x4009e4687b5f3e38, 0x3feea3021fe08220, 0x401d85c5917095fd, 0x401c610bed6e62ae,
    0x3fe60bef814818ea, 0x3ffa7352f64660c5, 0x401b39112278152a, 0x401d2bd07148442f,
    0x40275548b49fed20, 0x4025674b21ed1b07, 0x3fe51c02da16cfe8, 0x3fc5fabdb96b3b00,
];

fn barrier_pde_pin_values() -> Vec<u64> {
    let as_of = date(2024, 1, 1);
    let expiry = date(2025, 1, 1);
    let mkt = market(as_of, 100.0, 0.25, 0.05);
    let pricer = BarrierOptionPdePricer {
        space_points: 200,
        time_steps: 100,
    };
    let mut out = Vec::new();
    for (barrier_type, level) in [
        (BarrierType::DownAndOut, 90.0),
        (BarrierType::DownAndIn, 90.0),
        (BarrierType::UpAndOut, 120.0),
        (BarrierType::UpAndIn, 120.0),
    ] {
        for option_type in [OptionType::Call, OptionType::Put] {
            for discrete in [false, true] {
                let mut option = barrier_option(barrier_type, option_type, expiry, 100.0, level);
                if discrete {
                    option.monitoring =
                        finstack_quant_valuations_core::instruments::Monitoring::Discrete {
                            observation_dates: vec![
                                date(2024, 4, 1),
                                date(2024, 7, 1),
                                date(2024, 10, 1),
                                expiry,
                            ],
                        };
                }
                let pv = pricer
                    .price_internal(&option, &mkt, as_of)
                    .expect("PDE price")
                    .amount();
                out.push(pv.to_bits());
            }
        }
    }
    out
}

#[test]
fn barrier_pde_stepper_bit_pin() {
    let values = barrier_pde_pin_values();
    assert!(
        [
            BARRIER_PDE_PIN,
            LINUX_BARRIER_PDE_PIN,
            UBUNTU_24_04_5_BARRIER_PDE_PIN
        ]
        .contains(&values.as_slice()),
        "barrier PDE prices moved off the macOS and Linux libm pins:\n{values:#x?}"
    );
}

/// W-01: Rannacher startup must remove the Crank-Nicolson oscillation near
/// the barrier so the PDE knock-out price matches the analytical
/// continuous-monitoring price.
///
/// A down-and-out call priced with plain Crank-Nicolson exhibits a
/// spurious price (and far worse delta/gamma) oscillation seeded by the
/// payoff kink and the knock-out Dirichlet discontinuity. The Rannacher
/// start-up steps damp those modes, so the PDE price converges cleanly to
/// the Reiner-Rubinstein analytical value. A 1% tolerance is comfortably
/// met by the Rannacher solve but breached by an oscillating CN solve.
#[test]
fn w01_rannacher_knock_out_matches_analytical_continuous() {
    use finstack_quant_models::closed_form::{BarrierParams, barrier_price};

    let as_of = date(2024, 1, 1);
    let expiry = date(2025, 1, 1);
    let spot = 100.0;
    let strike = 100.0;
    let barrier = 90.0;
    let vol = 0.25;
    let rate = 0.05;

    let option = barrier_option(
        BarrierType::DownAndOut,
        OptionType::Call,
        expiry,
        strike,
        barrier,
    );
    let mkt = market(as_of, spot, vol, rate);

    let pricer = BarrierOptionPdePricer::default();
    let pv = pricer
        .price_internal(&option, &mkt, as_of)
        .expect("PDE knock-out price")
        .amount();

    let t = DayCount::Act365F
        .year_fraction(
            as_of,
            expiry,
            finstack_quant_core::dates::DayCountContext::default(),
        )
        .expect("year fraction");
    let analytical = barrier_price(
        &BarrierParams::new(spot, strike, barrier, t, rate, 0.0, vol),
        BarrierType::DownAndOut,
        OptionType::Call,
    );

    let rel_err = (pv - analytical).abs() / analytical;
    assert!(
        rel_err < 0.01,
        "Rannacher PDE down-and-out call {pv:.6} must match analytical \
         continuous-monitoring price {analytical:.6} within 1%; rel_err={:.4}%. \
         A larger error indicates Crank-Nicolson oscillation near the barrier.",
        rel_err * 100.0
    );
}

/// W-01: the Rannacher solve must produce a smooth, monotone price profile
/// near the barrier. An up-and-out call with the barrier just above the
/// strike is the sharpest stress test: the grid is concentrated around the
/// strike, so it is also fine right at the barrier, and the knock-out
/// Dirichlet discontinuity sits in the well-resolved region.
///
/// Plain Crank-Nicolson oscillates violently there — the up-and-out call
/// price swings *negative* and then far above the unbarriered value on
/// adjacent spot nodes. The up-and-out call value must instead decrease
/// monotonically toward zero as spot rises to the barrier, and must stay
/// within `[0, vanilla]`. The Rannacher start-up steps damp the
/// oscillation so all three properties hold.
#[test]
fn w01_rannacher_knock_out_no_oscillation_near_barrier() {
    let as_of = date(2024, 1, 1);
    let expiry = date(2025, 1, 1);
    let strike = 100.0;
    let barrier = 110.0;
    let vol = 0.25;
    let rate = 0.05;

    let pricer = BarrierOptionPdePricer {
        space_points: 200,
        time_steps: 25,
    };
    let price_at = |spot: f64| -> f64 {
        let option = barrier_option(
            BarrierType::UpAndOut,
            OptionType::Call,
            expiry,
            strike,
            barrier,
        );
        pricer
            .price_internal(&option, &market(as_of, spot, vol, rate), as_of)
            .expect("PDE price")
            .amount()
    };

    // Spot ladder approaching the barrier from below: 100, 102, ... 109.
    let ladder: Vec<f64> = (0..=9).map(|k| 100.0 + k as f64).collect();
    let prices: Vec<f64> = ladder.iter().map(|&s| price_at(s)).collect();

    let t = DayCount::Act365F
        .year_fraction(
            as_of,
            expiry,
            finstack_quant_core::dates::DayCountContext::default(),
        )
        .expect("year fraction");

    for (&spot, &pv) in ladder.iter().zip(prices.iter()) {
        // Vanilla (unbarriered) call as an upper bound.
        let df = (-rate * t).exp();
        let d1 = ((spot / strike).ln() + (rate + 0.5 * vol * vol) * t) / (vol * t.sqrt());
        let d2 = d1 - vol * t.sqrt();
        let vanilla = spot
            * finstack_quant_core::math::special_functions::norm_cdf(d1)
                .expect("valid normal variate")
            - strike
                * df
                * finstack_quant_core::math::special_functions::norm_cdf(d2)
                    .expect("valid normal variate");
        assert!(
            pv >= -1e-6 && pv <= vanilla + 1e-6,
            "up-and-out call price {pv:.6} at spot {spot} must lie in \
             [0, vanilla={vanilla:.6}]; an out-of-range value is the \
             Crank-Nicolson oscillation that Rannacher startup must damp"
        );
    }

    // The up-and-out call value must decrease monotonically as spot rises
    // toward the barrier. A CN oscillation produces a non-monotone profile.
    for (w, spots) in prices.windows(2).zip(ladder.windows(2)) {
        assert!(
            w[1] <= w[0] + 1e-6,
            "up-and-out call price must decrease toward the barrier, but \
             rose from {:.6} at spot {:.2} to {:.6} at spot {:.2}; this is \
             the Crank-Nicolson oscillation that Rannacher startup damps",
            w[0],
            spots[0],
            w[1],
            spots[1]
        );
    }
}

/// W-08: the knock-in parity `KI = Vanilla - KO` must be consistent because
/// both solves now share one grid and one stepper. The PDE knock-in price
/// is therefore close to the analytical knock-in (= vanilla - analytical
/// knock-out) within the discretisation budget.
///
/// With independently-gridded vanilla and knock-out solves the difference
/// carried the *sum* of two discretisation errors; the shared grid cancels
/// the leading-order error so the parity is tight.
#[test]
fn w08_knock_in_parity_consistent_with_shared_grid() {
    use finstack_quant_models::closed_form::{BarrierParams, barrier_price};

    let as_of = date(2024, 1, 1);
    let expiry = date(2025, 1, 1);
    let spot = 100.0;
    let strike = 100.0;
    let barrier = 90.0;
    let vol = 0.25;
    let rate = 0.05;

    let mkt = market(as_of, spot, vol, rate);
    let pricer = BarrierOptionPdePricer::default();

    let ki_option = barrier_option(
        BarrierType::DownAndIn,
        OptionType::Call,
        expiry,
        strike,
        barrier,
    );
    let ki_pv = pricer
        .price_internal(&ki_option, &mkt, as_of)
        .expect("PDE knock-in price")
        .amount();

    let ko_option = barrier_option(
        BarrierType::DownAndOut,
        OptionType::Call,
        expiry,
        strike,
        barrier,
    );
    let ko_pv = pricer
        .price_internal(&ko_option, &mkt, as_of)
        .expect("PDE knock-out price")
        .amount();

    let t = DayCount::Act365F
        .year_fraction(
            as_of,
            expiry,
            finstack_quant_core::dates::DayCountContext::default(),
        )
        .expect("year fraction");
    // Analytical vanilla call (Black-Scholes) and analytical down-and-out.
    let df = (-rate * t).exp();
    let d1 = ((spot / strike).ln() + (rate + 0.5 * vol * vol) * t) / (vol * t.sqrt());
    let d2 = d1 - vol * t.sqrt();
    let vanilla = spot
        * finstack_quant_core::math::special_functions::norm_cdf(d1).expect("valid normal variate")
        - strike
            * df
            * finstack_quant_core::math::special_functions::norm_cdf(d2)
                .expect("valid normal variate");
    let analytical_ko = barrier_price(
        &BarrierParams::new(spot, strike, barrier, t, rate, 0.0, vol),
        BarrierType::DownAndOut,
        OptionType::Call,
    );
    let analytical_ki = vanilla - analytical_ko;

    // KI + KO must reconstruct the vanilla price (in-out parity): both PDE
    // solves run on the same grid, so the sum equals the PDE vanilla.
    let ki_err = (ki_pv - analytical_ki).abs() / analytical_ki;
    assert!(
        ki_err < 0.01,
        "PDE knock-in {ki_pv:.6} must match analytical knock-in {analytical_ki:.6} \
         within 1%; err={:.4}%. A larger error indicates the vanilla and \
         knock-out solves used inconsistent grids.",
        ki_err * 100.0
    );
    // Knock-in must be non-negative (W-12 clamp).
    assert!(
        ki_pv >= 0.0,
        "PDE knock-in price must be non-negative, got {ki_pv}"
    );
    // In-out parity: KI + KO = vanilla.
    let parity_residual = (ki_pv + ko_pv - vanilla).abs();
    assert!(
        parity_residual < 0.05,
        "KI + KO must reconstruct the vanilla price (in-out parity): \
         ki={ki_pv:.6} + ko={ko_pv:.6} vs vanilla={vanilla:.6}, \
         residual={parity_residual:.6}"
    );
}
#[test]
fn production_barrier_pde_rebate_matches_continuous_closed_form() {
    let as_of = date(2024, 1, 1);
    let expiry = date(2025, 1, 1);
    let mkt = market(as_of, 100.0, 0.25, 0.05);
    for barrier_type in [BarrierType::UpAndOut, BarrierType::DownAndIn] {
        for timing in [
            finstack_quant_core::types::PayoutTiming::AtHit,
            finstack_quant_core::types::PayoutTiming::AtExpiry,
        ] {
            let level = if barrier_type.is_up() { 120.0 } else { 80.0 };
            let mut option = barrier_option(barrier_type, OptionType::Call, expiry, 100.0, level);
            option.quantity = 1_000.0;
            option.rebate = Some(Money::new(25_000.0, Currency::USD).expect("rebate"));
            option.rebate_timing = Some(timing);
            if barrier_type.is_knock_in()
                && timing == finstack_quant_core::types::PayoutTiming::AtHit
            {
                // A no-hit rebate is only known at expiry: AtHit is rejected.
                assert!(option.value(&mkt, as_of).is_err());
                continue;
            }
            let analytical = option.value(&mkt, as_of).expect("analytical").amount();
            let pde = BarrierOptionPdePricer {
                space_points: 600,
                time_steps: 800,
            }
            .price_internal(&option, &mkt, as_of)
            .expect("PDE")
            .amount();
            assert!(
                (pde - analytical).abs() < 15.0,
                "{barrier_type:?}/{timing:?}: PDE {pde}, analytical {analytical}"
            );
        }
    }
}

#[test]
fn production_barrier_pde_expiry_only_monitoring_matches_truncated_call() {
    use finstack_quant_core::math::special_functions::norm_cdf;
    use finstack_quant_models::closed_form::bs_price;
    use finstack_quant_models::types::OptionMarketParams;
    let as_of = date(2024, 1, 1);
    let expiry = date(2025, 1, 1);
    let mkt = market(as_of, 100.0, 0.25, 0.05);
    let mut option = barrier_option(
        BarrierType::UpAndOut,
        OptionType::Call,
        expiry,
        100.0,
        120.0,
    );
    option.monitoring = finstack_quant_valuations_core::instruments::Monitoring::Discrete {
        observation_dates: vec![expiry],
    };
    let t = option
        .day_count
        .year_fraction(as_of, expiry, Default::default())
        .expect("time");
    let d2 = ((100.0_f64 / 120.0).ln() + (0.05 - 0.5 * 0.25 * 0.25) * t) / (0.25 * t.sqrt());
    let call = |strike| {
        bs_price(&OptionMarketParams {
            spot: 100.0,
            strike,
            rate: 0.05,
            dividend_yield: 0.0,
            volatility: 0.25,
            time_to_expiry: t,
            option_type: OptionType::Call,
        })
        .expect("valid vanilla inputs")
    };
    let expected = call(100.0)
        - call(120.0)
        - 20.0 * (-0.05 * t).exp() * norm_cdf(d2).expect("valid normal variate");
    let pde = BarrierOptionPdePricer {
        space_points: 1_200,
        time_steps: 800,
    }
    .price_internal(&option, &mkt, as_of)
    .expect("PDE")
    .amount();
    assert!(
        (pde - expected).abs() < 0.04,
        "PDE {pde}, exact truncated call {expected}"
    );
}
