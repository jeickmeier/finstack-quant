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

/// Exact bit patterns of the continuously monitored barrier PDE prices,
/// captured before the `TimeStepper` trait was replaced by the concrete
/// `ThetaStepper`. macOS and the Linux libm on GitHub Actions each have one
/// pattern.
#[rustfmt::skip]
const BARRIER_PDE_PIN: &[u64] = &[
    0x40223cefad505edc, 0x3fb5b3baf9065e23, 0x4009e4687b5f3ea4, 0x401d85c591709606,
    0x3fe60bef814818ea, 0x401b391122781541, 0x40275548b49fed1f, 0x3fe51c02da16ced0,
];

/// Linux libm (GitHub Actions) twin of `BARRIER_PDE_PIN`.
#[rustfmt::skip]
const LINUX_BARRIER_PDE_PIN: &[u64] = &[
    0x40223cefad505ebe, 0x3fb5b3baf9065e4e, 0x4009e4687b5f3e38, 0x401d85c5917095fd,
    0x3fe60bef814818ea, 0x401b39112278152a, 0x40275548b49fed20, 0x3fe51c02da16cfe8,
];

// Ubuntu 24.04.5, runner image 20261111.127.1, Rust 1.97.1.
#[rustfmt::skip]
const UBUNTU_24_04_5_BARRIER_PDE_PIN: &[u64] = &[
    0x40223cefad505ebe, 0x3fb5b3baf9065e4e, 0x4009e4687b5f3e38, 0x401d85c5917095fd,
    0x3fe60bef814818ea, 0x401b39112278152a, 0x40275548b49fed20, 0x3fe51c02da16cfe8,
];

const PIN_BARRIERS: [(BarrierType, f64); 4] = [
    (BarrierType::DownAndOut, 90.0),
    (BarrierType::DownAndIn, 90.0),
    (BarrierType::UpAndOut, 120.0),
    (BarrierType::UpAndIn, 120.0),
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
    for (barrier_type, level) in PIN_BARRIERS {
        for option_type in [OptionType::Call, OptionType::Put] {
            let option = barrier_option(barrier_type, option_type, expiry, 100.0, level);
            let pv = pricer
                .price_internal(&option, &mkt, as_of)
                .expect("PDE price")
                .amount();
            out.push(pv.to_bits());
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

    // QuantLib 1.43 AnalyticBarrierEngine, continuous monitoring, Act/365F.
    let analytical = 9.119283751872079;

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

    // Vanilla Black-Scholes USD call bounds, 366/365 years at 25% vol.
    let ladder = [100., 101., 102., 103., 104., 105., 106., 107., 108., 109.];
    let prices = ladder.map(price_at);
    let bounds = [
        12.35585329325743,
        12.9909296134657,
        13.640765319073678,
        14.304996141804242,
        14.983248810923117,
        15.675142769039462,
        16.3802918065664,
        17.09830561060213,
        17.82879122512382,
        18.571354420426175,
    ];
    for ((spot, pv), vanilla) in ladder.into_iter().zip(prices).zip(bounds) {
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

    // QuantLib 1.43 AnalyticBarrierEngine at 25% volatility, Act/365F.
    let analytical_ki = 3.2365695413853492;
    let analytical_ko = 9.119283751872079;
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
    // Half of the original five-cent in-out parity allowance per leg.
    assert!((ki_pv - analytical_ki).abs() < 0.025, "knock-in {ki_pv}");
    assert!((ko_pv - analytical_ko).abs() < 0.025, "knock-out {ko_pv}");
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
    // Offline truncated lognormal integral over 100 <= S_T < 120.
    let expected = 2.4286542556500628;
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

/// Discretely monitored prices at the default grid against recursive
/// Gaussian quadrature computed outside the test: the exact lognormal
/// transition density between consecutive observations, integrated by the
/// trapezoid rule over the surviving log-spot domain (16,000 and 32,000
/// intervals agree within 3e-7), with knock-ins as Black-Scholes vanilla
/// minus the knock-out. The PDE's declared accuracy is 0.25% of price or
/// 1e-3 absolute, whichever is larger.
#[test]
fn production_barrier_pde_discrete_monitoring_matches_quadrature() {
    let as_of = date(2024, 1, 1);
    let expiry = date(2025, 1, 1);
    let mkt = market(as_of, 100.0, 0.25, 0.05);
    let references = [
        11.42735320117023,
        0.38766336455547856,
        0.9285000920872015,
        7.0781027311736935,
        1.6686741285239597,
        7.2967980479745185,
        10.687179164733472,
        0.16896804775465402,
    ];
    let mut cases = Vec::new();
    for (barrier_type, level) in PIN_BARRIERS {
        for option_type in [OptionType::Call, OptionType::Put] {
            cases.push((barrier_type, level, option_type));
        }
    }
    for ((barrier_type, level, option_type), reference) in cases.into_iter().zip(references) {
        let mut option = barrier_option(barrier_type, option_type, expiry, 100.0, level);
        option.monitoring = finstack_quant_valuations_core::instruments::Monitoring::Discrete {
            observation_dates: vec![
                date(2024, 4, 1),
                date(2024, 7, 1),
                date(2024, 10, 1),
                expiry,
            ],
        };
        let pv = BarrierOptionPdePricer::default()
            .price_internal(&option, &mkt, as_of)
            .expect("PDE price")
            .amount();
        assert!(
            (pv - reference).abs() <= (2.5e-3 * reference).max(1e-3),
            "{barrier_type:?} {option_type:?}: PDE {pv}, quadrature {reference}"
        );
    }
}

/// Daily monitoring: 364 calendar-daily observations of a one-year
/// up-and-out call (spot = strike = 100, barrier 120, vol 20%, rate 5%).
/// Recursive Gaussian quadrature computed outside the test (exact lognormal
/// transition per day, trapezoid rule on [ln 120 - 2, ln 120] with 8,000,
/// 16,000 and 32,000 intervals: 1.3051203, 1.3051364, 1.3051403) gives
/// 1.305141; the Broadie-Glasserman-Kou continuity-corrected closed form
/// gives 1.30879 and the continuous barrier 1.17960. Before the barrier
/// was put on a node and the grid tied to the observation interval the
/// default PDE gave 1.4099 (+8%).
#[test]
fn production_barrier_pde_daily_monitoring_matches_quadrature() {
    let as_of = date(2024, 1, 1);
    let expiry = date(2024, 12, 30);
    let mkt = market(as_of, 100.0, 0.2, 0.05);
    let mut option = barrier_option(
        BarrierType::UpAndOut,
        OptionType::Call,
        expiry,
        100.0,
        120.0,
    );
    let mut observation_dates = Vec::new();
    let mut day = as_of;
    while day < expiry {
        day = day.next_day().expect("next day");
        observation_dates.push(day);
    }
    option.monitoring =
        finstack_quant_valuations_core::instruments::Monitoring::Discrete { observation_dates };
    let reference = 1.305141;
    let pv = BarrierOptionPdePricer::default()
        .price_internal(&option, &mkt, as_of)
        .expect("PDE price")
        .amount();
    assert!(
        (pv - reference).abs() <= 2.5e-3 * reference,
        "daily-monitored PDE {pv}, quadrature {reference}"
    );
}

/// Expiry not among the observation dates: the last quarterly observation
/// leaves an unmonitored three-month stub. Quadrature computed outside the
/// test starts at the last observation from the Black-Scholes value of the
/// stub on the surviving domain and recurses backward with the exact
/// lognormal transition (16,000 and 32,000 intervals agree within 4e-7).
/// Declared accuracy as in the observed-expiry test.
#[test]
fn production_barrier_pde_unobserved_expiry_matches_quadrature() {
    let as_of = date(2024, 1, 1);
    let expiry = date(2025, 1, 1);
    let mkt = market(as_of, 100.0, 0.25, 0.05);
    for (barrier_type, option_type, level, reference) in [
        (
            BarrierType::UpAndOut,
            OptionType::Call,
            120.0,
            3.641346197932584,
        ),
        (
            BarrierType::DownAndOut,
            OptionType::Put,
            90.0,
            1.2812230872901553,
        ),
    ] {
        let mut option = barrier_option(barrier_type, option_type, expiry, 100.0, level);
        option.monitoring = finstack_quant_valuations_core::instruments::Monitoring::Discrete {
            observation_dates: vec![date(2024, 4, 1), date(2024, 7, 1), date(2024, 10, 1)],
        };
        let pv = BarrierOptionPdePricer::default()
            .price_internal(&option, &mkt, as_of)
            .expect("PDE price")
            .amount();
        assert!(
            (pv - reference).abs() <= (2.5e-3 * reference).max(1e-3),
            "{barrier_type:?} {option_type:?}: PDE {pv}, quadrature {reference}"
        );
    }
}
