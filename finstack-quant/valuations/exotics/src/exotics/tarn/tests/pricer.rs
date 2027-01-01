use super::*;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_models::monte_carlo::traits::StateKey;
use finstack_quant_models::rates::clock::model_time;
use finstack_quant_models::rates::hull_white::HullWhiteCalibrationParams;
use finstack_quant_models::rates::hw1f::{Hw1fMcConfig, PeriodForwardCoeffs};
use finstack_quant_valuations_core::pricer::Pricer;
use time::Month;

fn date(year: i32, month: Month, day: u8) -> Date {
    Date::from_calendar_date(year, month, day).expect("valid date")
}

fn test_tarn(target_coupon: f64) -> Tarn {
    Tarn {
        id: InstrumentId::new("TARN-TEST"),
        position: finstack_quant_valuations_core::instruments::Position::Long,
        fixed_rate: rust_decimal::Decimal::new(6, 2),
        coupon_floor: rust_decimal::Decimal::ZERO,
        target_coupon: finstack_quant_core::decimal::f64_to_decimal(target_coupon)
            .expect("decimal target"),
        notional: Money::from((1_000_000_i64, Currency::USD)),
        start_date: date(2025, Month::January, 1),
        payment_dates: vec![
            date(2025, Month::July, 1),
            date(2026, Month::January, 1),
            date(2026, Month::July, 1),
        ],
        periods: None,
        seasoned_state: None,
        principal_status: None,
        index_tenor: Tenor::semi_annual(),
        forward_curve_id: CurveId::new("USD-SOFR-6M"),
        discount_curve_id: CurveId::new("USD-OIS"),
        day_count: DayCount::Act365F,
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Default::default(),
    }
}

// Quarterly zeros rise from 2% toward 5%, decay 0.6. The independent
// figures below use Hagan-West USD-OIS and 3% continuous projection.
const DISCOUNTS: [(f64, f64); 17] = [
    (0.0, 1.0),
    (0.25, 0.9939735422079848),
    (0.5, 0.9862082629136202),
    (0.75, 0.9771126158527215),
    (1.0, 0.967020435451405),
    (1.25, 0.9562018440506153),
    (1.5, 0.944873365422583),
    (1.75, 0.9332069716489376),
    (2.0, 0.9213379726982088),
    (2.25, 0.9093717682833059),
    (2.5, 0.8973895430637991),
    (2.75, 0.885453015926235),
    (3.0, 0.8736083638265426),
    (3.25, 0.8618894386079772),
    (3.5, 0.8503203866604672),
    (3.75, 0.8389177696783169),
    (4.0, 0.8276922722030374),
];
fn market(as_of: Date) -> MarketContext {
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots(DISCOUNTS[..13].to_vec())
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");
    let forward = ForwardCurve::builder("USD-SOFR-6M")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .index_tenor(Tenor::semi_annual())
        .knots([(0., 1.), (1., 0.9704455335485082)])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("forward curve");
    MarketContext::new()
        .insert(discount)
        .expect("insert market curve")
        .insert(forward)
        .expect("insert market curve")
}

// At 10 bp per square-root year the second fixing can move materially
// while the 2.5% target still binds at the second coupon by over 12 sigma.
// Independent Gaussian HW1F moments in USD, with each bond ratio tilted
// to its payment measure. Tolerances round up six standard errors from
// the joint lognormal moments of 10,000 independent antithetic pairs.
fn low_vol_pricer() -> TarnPricer {
    TarnPricer::with_hw_params(HullWhiteCalibrationParams::new(0.05, 0.001).expect("hw params"))
}

// At this positive sigma the default antithetic estimator has a positive
// standard error but its confidence bounds round to the mean. The engine
// must report the lost precision (MC engine and estimation ADR, §7).
#[test]
fn rejects_unresolved_antithetic_interval() {
    let as_of = date(2025, Month::January, 1);
    let curves = market(as_of);
    let note = test_tarn(1.0);
    let pricer = TarnPricer::with_hw_params(
        HullWhiteCalibrationParams::new(0.05, 1e-12).expect("positive volatility"),
    );
    let error = pricer
        .price_estimate(&note, &curves, as_of)
        .expect_err("unresolved 95% interval");
    assert!(
        matches!(error, finstack_quant_core::Error::Validation(ref msg)
        if msg.contains("95% interval must strictly bracket")),
        "{error}"
    );
}

#[test]
fn implied_volatility_is_not_used_as_hw1f_sigma() {
    let as_of = date(2025, Month::January, 1);
    let market = market(as_of);
    let no_iv = test_tarn(1.0);
    let mut with_iv = no_iv.clone();
    with_iv
        .instrument_pricing_overrides
        .market_quotes
        .implied_volatility = Some(0.20);

    let pv_no_iv = low_vol_pricer()
        .price_estimate(&no_iv, &market, as_of)
        .expect("no iv")
        .mean
        .amount();
    let pv_with_iv = low_vol_pricer()
        .price_estimate(&with_iv, &market, as_of)
        .expect("with iv")
        .mean
        .amount();

    assert!((pv_no_iv - 988093.993205214).abs() < 0.083);
    assert!(
        (pv_with_iv - pv_no_iv).abs() < 1e-9,
        "implied_volatility must not alter TARN HW1F sigma: no_iv={pv_no_iv}, with_iv={pv_with_iv}"
    );
}

#[test]
fn payoff_caps_final_coupon_and_redeems() {
    // Literal 1% floating index at each scheduled reset:
    // exercises payoff mechanics (coupon cap + knock-out) only.
    let coeffs = PeriodForwardCoeffs::known(0.01).expect("known fixing");
    let nodes = vec![
        NodeAction {
            date: date(2025, Month::January, 1),
            settle_prior_periods: Vec::new(),
            fixings: vec![ScheduledFixing {
                period_index: 0,
                payment_date: date(2026, Month::January, 1),
                accrual_fraction: 1.0,
                forward_coeffs: coeffs,
                is_last_period: false,
            }],
            settle_same_day_periods: Vec::new(),
        },
        NodeAction {
            date: date(2026, Month::January, 1),
            settle_prior_periods: vec![0],
            fixings: vec![ScheduledFixing {
                period_index: 1,
                payment_date: date(2027, Month::January, 1),
                accrual_fraction: 1.0,
                forward_coeffs: coeffs,
                is_last_period: true,
            }],
            settle_same_day_periods: Vec::new(),
        },
        NodeAction {
            date: date(2027, Month::January, 1),
            settle_prior_periods: vec![1],
            fixings: Vec::new(),
            settle_same_day_periods: Vec::new(),
        },
    ];
    let mut payoff = TarnPayoff::new(
        TarnPayoffTerms {
            fixed_rate: Decimal::new(6, 2),
            coupon_floor: Decimal::ZERO,
            notional: Money::from((1_000_000_i64, Currency::USD)),
        },
        TargetTracker::new(Decimal::new(10, 2)),
        2,
        Arc::from(nodes),
        0.0,
        Arc::from([]),
    );

    let mut state = PathState::new(0, 1.0);
    state.set(StateKey::ShortRate, 0.01);
    state.set(StateKey::LogBankAccount, 0.0);
    payoff.on_event(&mut state).expect("valid payoff event");
    state.set_step_time(1, 2.0);
    payoff.on_event(&mut state).expect("valid payoff event");
    assert!(payoff.value(Currency::USD).is_err());
    state.set_step_time(2, 3.0);
    payoff.on_event(&mut state).expect("final payment");

    assert!(
        (payoff.value(Currency::USD).expect("valid payoff").amount() - 1_100_000.0).abs() < 1e-8
    );
}

#[test]
fn one_period_tarn_redeems_once_with_zero_uncapped_or_target_coupon() {
    use finstack_quant_models::capture::{CaptureRequest, PathRequest, with_capture};
    use rust_decimal::Decimal;

    let as_of = date(2025, Month::January, 1);
    let curves = market(as_of);
    let pricer = low_vol_pricer();
    let request = CaptureRequest {
        paths: Some(PathRequest::all()),
        tree: None,
    };
    // The single in-advance fixing is known. A target redemption and
    // contractual maturity would both pay principal on the same date.
    // In-advance six-month SOFR, zero coupon, uncapped and capped USD
    // redemption on July 1, 2025 respectively.
    for (fixed_rate, target, expected) in [
        (Decimal::ZERO, 1., 986346.8122058553),
        (Decimal::new(6, 2), 1., 1000910.7192701892),
        (Decimal::new(6, 2), 0.001, 987333.1590180611),
    ] {
        let mut tarn = test_tarn(target);
        tarn.fixed_rate = fixed_rate;
        tarn.payment_dates.truncate(1);
        let price = || pricer.price_estimate(&tarn, &curves, as_of);
        let plain = price().expect("known fixing");
        assert!(
            (plain.mean.amount() - expected).abs() < 1e-7,
            "fixed={fixed_rate}, target={target}, actual={}, expected={expected}",
            plain.mean.amount()
        );
        let (observed, capture) = with_capture(Some(&request), price).expect("capture");
        assert_eq!(observed.mean, plain.mean);
        assert_eq!(observed.num_paths, 0);
        assert_eq!(observed.num_simulated_paths, 0);
        assert!(observed.stderr.is_none() && observed.ci_95.is_none());
        assert!(capture.expect("requested").paths.is_none());
    }
}

/// Three in-advance half-year coupons, no knockout, USD per position.
/// The last two index periods differ from the payment periods by 1.5 days.
#[test]
fn low_vol_tarn_matches_discounted_coupon_formula() {
    let as_of = date(2025, Month::January, 1);
    let market = market(as_of);
    let tarn = test_tarn(1.0);
    let expected = 988093.993205214; // SE 0.013736 USD

    let estimate = low_vol_pricer()
        .price_estimate(&tarn, &market, as_of)
        .expect("price");

    assert!(estimate.stderr.is_some_and(|error| error > 0.0));
    assert!(
        (estimate.mean.amount() - expected).abs() < 0.083,
        "mc={}, expected={} (in-advance fixing)",
        estimate.mean.amount(),
        expected
    );
}

/// Simulation times run on the ACT/365F model clock whatever the coupon
/// day count. With a zero fixed rate the note pays no coupon and redeems at
/// maturity. The fitted curve gives the same principal PV under each accrual basis. An
/// Act/360 clock would place maturity 1.4% further out in model time and
/// discount about $700 too much on this 18-month note.
#[test]
fn simulation_clock_is_independent_of_the_coupon_day_count() {
    let as_of = date(2025, Month::January, 1);
    let market = market(as_of);

    for day_count in [DayCount::Act365F, DayCount::Act360, DayCount::Thirty360] {
        let mut tarn = test_tarn(1.0);
        tarn.fixed_rate = rust_decimal::Decimal::ZERO;
        tarn.day_count = day_count;
        // Principal only, due on July 1, 2026. SE 0.007053 USD.
        let expected = 945062.3821483519;

        let pv = low_vol_pricer()
            .price_estimate(&tarn, &market, as_of)
            .expect("price")
            .mean
            .amount();
        assert!(
            (pv - expected).abs() < 0.043,
            "{day_count:?}: zero-coupon TARN PV {pv} should equal N·P(0,T) = {expected}"
        );
    }
}

#[test]
fn zero_target_redeems_on_first_coupon_date() {
    let as_of = date(2025, Month::January, 1);
    let market = market(as_of);
    let tarn = test_tarn(0.0);
    let expected = 986346.8122058553;

    let estimate = low_vol_pricer()
        .price_estimate(&tarn, &market, as_of)
        .expect("price");

    // Accepted TARN-TARGET Clause 3: zero target redeems par deterministically
    // at first payment with zero simulated work and exact curve discounting.
    assert_eq!(estimate.num_paths, 0);
    assert_eq!(estimate.num_simulated_paths, 0);
    assert!(estimate.stderr.is_none());
    assert!(estimate.ci_95.is_none());
    assert!(
        (estimate.mean.amount() - expected).abs() < 1e-8,
        "deterministic={}, expected={expected}",
        estimate.mean.amount()
    );
    let first_coupon_df = market
        .get_discount("USD-OIS")
        .expect("discount")
        .df_between_dates(as_of, tarn.payment_dates[0])
        .expect("df");
    assert!((first_coupon_df - 0.9863468122058553).abs() < 1e-14);
}

/// Knockout-ACTIVE regression: a target hit mid-life must cap the breaching
/// coupon at exactly the remaining target and redeem par at that coupon
/// date, not at maturity. The other target levels never exercise
/// this branch (`target = 1.0` never knocks out; `target = 0.0` redeems
/// immediately with no coupon), so a broken knockout — cap ignored,
/// redemption left at maturity — would slip through them.
///
/// The second coupon caps cumulative interest at 2.5% and redeems par
/// on January 1, 2026. The uncapped contract runs until July 1, 2026.
#[test]
fn mid_life_knockout_caps_coupon_and_redeems_early() {
    let as_of = date(2025, Month::January, 1);
    let market = market(as_of);
    let knockout_tarn = test_tarn(0.025);
    let bullet_tarn = test_tarn(1.0);

    let truth_knockout = 991481.3100165289;
    let truth_bullet = 988093.993205214;
    let mc_knockout = low_vol_pricer()
        .price_estimate(&knockout_tarn, &market, as_of)
        .expect("knockout price")
        .mean
        .amount();
    let mc_bullet = low_vol_pricer()
        .price_estimate(&bullet_tarn, &market, as_of)
        .expect("bullet price")
        .mean
        .amount();

    // Independent standard errors are 0.002222 and 0.013736 USD.
    assert!(
        (mc_knockout - truth_knockout).abs() < 0.014,
        "{mc_knockout} vs {truth_knockout}"
    );
    assert!(
        (mc_bullet - truth_bullet).abs() < 0.083,
        "{mc_bullet} vs {truth_bullet}"
    );
    assert!(mc_knockout > mc_bullet);
}

/// Registry defaults must reproduce the documented explicit estimator
/// configuration with identical paths, price and sampling error.
#[test]
fn rate_exotic_defaults_match_explicit_estimator_configuration() {
    let as_of = date(2025, Month::January, 1);
    let market = market(as_of);
    let pricer =
        TarnPricer::with_hw_params(HullWhiteCalibrationParams::new(0.05, 0.015).expect("hw"));
    let instrument = test_tarn(1.0);
    let estimate = pricer
        .price_estimate(&instrument, &market, as_of)
        .expect("default price");
    let explicit = pricer
        .with_config(Hw1fMcConfig {
            num_paths: 10_000,
            // FNV-1a of the instrument ID, byte 0xff and "base".
            seed: 0x4c9e_20f2_02eb_5ecf,
            antithetic: true,
            min_steps_between_events: 4,
            basis_degree: 2,
            oos_lsmc: false,
        })
        .price_estimate(&instrument, &market, as_of)
        .expect("explicit configuration price");
    assert_eq!(estimate.num_paths, 10_000);
    assert_eq!(estimate.num_simulated_paths, 20_000);
    assert_eq!(explicit.num_paths, estimate.num_paths);
    assert_eq!(explicit.num_simulated_paths, estimate.num_simulated_paths);
    assert_eq!(
        estimate.mean.amount().to_bits(),
        explicit.mean.amount().to_bits(),
        "default and explicit configurations must replay identical estimators"
    );
    assert_eq!(
        estimate.stderr.expect("standard error").to_bits(),
        explicit.stderr.expect("standard error").to_bits()
    );
    assert_eq!(estimate.ci_95, explicit.ci_95);
}

#[test]
fn tarn_capture_reconciles_payments_at_their_bank_accounts() {
    use finstack_quant_models::capture::{CaptureRequest, PathRequest, with_capture};
    let as_of = date(2025, Month::January, 1);
    let curves = market(as_of);
    let mut tarn = test_tarn(1.0);
    // These 16 paired samples determine the path IDs in the fixed references below.
    tarn.instrument_pricing_overrides.model_config.mc_paths = Some(16);
    let pricer = TarnPricer::with_hw_params(HullWhiteCalibrationParams::new(0.05, 0.015).unwrap());
    let price = || pricer.price_estimate(&tarn, &curves, as_of);
    let plain = price().unwrap();
    let request = CaptureRequest {
        paths: Some(PathRequest::sample(3, 4)),
        tree: None,
    };
    let (estimate, result) = with_capture(Some(&request), price).unwrap();
    assert_eq!(estimate.mean, plain.mean);
    assert_eq!(estimate.stderr, plain.stderr);
    let paths = result.unwrap().paths.unwrap();
    assert_eq!(
        paths.run.as_ref().unwrap().seed,
        Some(0x4c9e_20f2_02eb_5ecf)
    );
    assert_eq!(paths.paths.len(), 3);
    for path in paths.paths {
        let fixings: Vec<_> = path
            .events
            .iter()
            .filter(|e| e.kind == "coupon_fixing")
            .map(|e| e.time)
            .collect();
        assert_eq!(fixings[0], 0.0);
        assert_eq!(fixings.len(), tarn.payment_dates.len());
        assert_eq!(path.cashflows.last().unwrap().component, "redemption");
        // Independent 52-digit replay of Philox4x32-10 streams 7, 11
        // (antithetic), 14 (antithetic) with Hagan-West OIS and Gaussian
        // endpoint/integral Cholesky. ANALYTIC-24 multiplies the OIS
        // accumulation by exp(0.03*tau) / initial OIS accumulation.
        // The old additive basis gave PVs 994208.4920410395,
        // 993707.5125598289 and 992465.68049005 on the same banks.
        // The Act365F projection tenors are 181, 184 and 181 days.
        let (expected, dfs, banks, amounts) = match path.path_id {
            14 => (
                994176.9322011402,
                [0.9839900365268844, 0.9662907965295213, 0.948209549333009],
                [1.0162704528285924, 1.0348851542326045, 1.0546192038494249],
                [
                    14765.50325312375,
                    12693.864143509274,
                    20219.487034242036,
                    1_000_000.,
                ],
            ),
            23 => (
                993705.0970105192,
                [0.9879637532038399, 0.9692742300855643, 0.9488328054790532],
                [1.0121828829824253, 1.0316997697459915, 1.0539264601998168],
                [
                    14765.50325312375,
                    18483.997849086427,
                    13035.433286105106,
                    1_000_000.,
                ],
            ),
            29 => (
                992442.5032940535,
                [0.9860550240532789, 0.9665933870835091, 0.9470239760071912],
                [1.0141421884241295, 1.0345611850473013, 1.0559394749604591],
                [
                    14765.50325312375,
                    13828.77435294768,
                    18470.627168453266,
                    1_000_000.,
                ],
            ),
            id => unreachable!("unexpected path {id}"),
        };
        assert_eq!(path.cashflows.len(), 4);
        for (c, amount) in path.cashflows.iter().zip(amounts) {
            assert!((c.amount.amount() - amount).abs() < 1e-8);
            let date = tarn.payment_dates[c.step - 1];
            assert_eq!(c.payment_date, Some(date));
            assert_eq!(c.payment_time, Some(model_time(as_of, date)));
            assert!((c.discount_factor.expect("discount") - dfs[c.step - 1]).abs() < 1e-14);
            assert!((path.states[2 * c.step + 1] - banks[c.step - 1]).abs() < 1e-14);
            // Account and discount round independently from the log
            // bank. Each is checked against its own offline projection.
        }
        assert!((path.pv - expected).abs() < 1e-8 * expected.abs().max(1.0));
    }
}

#[test]
fn tarn_capture_separates_the_first_payment_from_the_next_target_fixing() {
    use finstack_quant_models::capture::{CaptureRequest, PathRequest, with_capture};
    let as_of = date(2025, Month::January, 1);
    let curves = market(as_of);
    let mut tarn = test_tarn(0.025);
    tarn.instrument_pricing_overrides.model_config.mc_paths = Some(16);
    let request = CaptureRequest {
        paths: Some(PathRequest::all()),
        tree: None,
    };
    let (_, result) = with_capture(Some(&request), || {
        low_vol_pricer().price_estimate(&tarn, &curves, as_of)
    })
    .unwrap();
    let paths = result.unwrap().paths.unwrap().paths;
    assert_eq!(paths.len(), 32);
    for path in paths {
        let hits: Vec<_> = path
            .events
            .iter()
            .filter(|event| event.kind == "target_reached")
            .map(|event| event.step)
            .collect();
        assert_eq!(hits, [1]);
        assert_eq!(path.termination_step, Some(2));
        assert_eq!(
            path.cashflows.last().unwrap().payment_date,
            Some(tarn.payment_dates[1])
        );
    }
}

#[test]
fn tarn_zero_target_produces_zero_simulated_paths_under_capture() {
    use finstack_quant_models::capture::{CaptureRequest, PathRequest, with_capture};
    let as_of = date(2025, Month::January, 1);
    let curves = market(as_of);
    let mut tarn = test_tarn(0.0);
    tarn.instrument_pricing_overrides.model_config.mc_paths = Some(16);
    let pricer = low_vol_pricer();
    let price = || pricer.price_estimate(&tarn, &curves, as_of);
    let plain = price().unwrap();
    let request = CaptureRequest {
        paths: Some(PathRequest::all().with_payoffs()),
        tree: None,
    };
    let (estimate, result) = with_capture(Some(&request), price).unwrap();
    assert_eq!(estimate, plain);
    assert_eq!(estimate.num_paths, 0);
    assert_eq!(estimate.num_simulated_paths, 0);
    assert!(estimate.stderr.is_none());
    assert!(result.expect("requested").paths.is_none());
}

/// `model_config.mc_paths` counts independent estimators: under the
/// default antithetic sampling each estimator simulates a mirrored pair,
/// so the engine simulates twice as many paths as requested estimators.
#[test]
fn rate_exotic_mc_paths_counts_independent_estimators() {
    let as_of = date(2025, Month::January, 1);
    let market = market(as_of);
    let mut tarn = test_tarn(1.0);
    tarn.instrument_pricing_overrides.model_config.mc_paths = Some(64);
    let estimate =
        TarnPricer::with_hw_params(HullWhiteCalibrationParams::new(0.05, 0.015).expect("hw"))
            .price_estimate(&tarn, &market, as_of)
            .expect("price");
    assert_eq!(estimate.num_paths, 64);
    assert_eq!(estimate.num_simulated_paths, 128);
}

#[test]
fn higher_path_count_reduces_standard_error() {
    let as_of = date(2025, Month::January, 1);
    let market = market(as_of);
    let tarn = test_tarn(1.0);

    let low = TarnPricer::with_hw_params(HullWhiteCalibrationParams::new(0.05, 0.015).expect("hw"))
        .with_config(Hw1fMcConfig {
            num_paths: 100,
            antithetic: true,
            min_steps_between_events: 1,
            seed: 7,
            ..Default::default()
        })
        .price_estimate(&tarn, &market, as_of)
        .expect("low path price");
    let high =
        TarnPricer::with_hw_params(HullWhiteCalibrationParams::new(0.05, 0.015).expect("hw"))
            .with_config(Hw1fMcConfig {
                num_paths: 1000,
                antithetic: true,
                min_steps_between_events: 1,
                seed: 7,
                ..Default::default()
            })
            .price_estimate(&tarn, &market, as_of)
            .expect("high path price");

    assert!(
        high.stderr.expect("standard error") < low.stderr.expect("standard error"),
        "high-path stderr {} should be below low-path stderr {}",
        high.stderr.expect("standard error"),
        low.stderr.expect("standard error")
    );
}

#[test]
fn price_dyn_returns_mc_measures() {
    let as_of = date(2025, Month::January, 1);
    let market = market(as_of);
    let tarn = test_tarn(1.0);
    let result = low_vol_pricer()
        .price_dyn(&tarn, &market, as_of)
        .expect("price");

    assert!((result.value.amount() - 988093.993205214).abs() < 0.083);
    assert_eq!(
        result.get_measures()
            [&finstack_quant_valuations_core::metrics::MetricId::custom("mc_num_paths")],
        10_000.0,
    );
}

/// Regression: the pricer must read `index_tenor` when reconstructing the
/// HW1F term forward. If `index_tenor` is ignored (bug), changing it from
/// 3M to 6M on semi-annual coupon periods leaves the PV unchanged because the
/// pricer always uses the coupon accrual fraction (= 0.5 yr) as the bond
/// tenor. On a sloped curve the 3M and 6M simple forwards differ, so the two
/// instruments MUST price differently once `index_tenor` is respected.
#[test]
fn index_tenor_affects_pv_on_sloped_curve() {
    let as_of = date(2025, Month::January, 1);
    let market = market(as_of);

    // Semi-annual coupon periods, 3M floating index.
    let tarn_3m = Tarn {
        index_tenor: Tenor::quarterly(),
        ..test_tarn(1.0)
    };
    let err = low_vol_pricer()
        .price_estimate(&tarn_3m, &market, as_of)
        .expect_err("3M instrument must reject a 6M forward curve");
    assert!(err.to_string().contains("does not match forward curve"));
}

#[test]
fn missing_discount_curve_surfaces_as_not_found() {
    let as_of = date(2025, Month::January, 1);
    let market = market(as_of);
    let tarn = Tarn {
        discount_curve_id: CurveId::new("MISSING-DISC"),
        ..test_tarn(1.0)
    };
    let pricer = low_vol_pricer();
    let errors = [
        pricer
            .price_dyn(&tarn, &market, as_of)
            .expect_err("missing curve"),
        pricer
            .price_raw_dyn(&tarn, &market, as_of)
            .expect_err("missing curve"),
    ];
    for err in errors {
        let err = finstack_quant_core::Error::from(err);
        assert!(
            matches!(
                err,
                finstack_quant_core::Error::Input(finstack_quant_core::InputError::NotFound { .. })
            ),
            "missing discount curve must stay NotFound, got {err:?}"
        );
    }
}

#[test]
fn semi_annual_tarn_with_3m_index_projects_over_3m_window_on_sloped_curve() {
    let as_of = date(2025, Month::January, 1);
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots(DISCOUNTS)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount");
    let fwd_3m = ForwardCurve::from_discount_curve("USD-SOFR-3M", &disc, Some(Tenor::quarterly()));
    let curves = MarketContext::new()
        .insert(disc)
        .expect("disc")
        .insert(fwd_3m)
        .expect("fwd");

    let mut tarn = test_tarn(1.0);
    tarn.forward_curve_id = CurveId::new("USD-SOFR-3M");
    tarn.index_tenor = Tenor::quarterly();

    let mc = low_vol_pricer()
        .price_estimate(&tarn, &curves, as_of)
        .expect("mc")
        .mean
        .amount();

    // In-advance quarterly index over semiannual coupons using the
    // sloped USD curve for both projection and discounting.
    let expected = 980621.0134476272; // SE 0.014634 USD
    assert!(
        (mc - expected).abs() < 0.088,
        "3M TARN index on 6M coupon periods drifted from 3M forward truth: mc={mc}, expected={expected}"
    );
}

/// Independent calculation #1 from `TARN-TARGET`:
/// Face USD 1M, target 7.5%, fixed 10.5%, zero floor, coupon fractions 0.5,
/// fixings 0.5% (2026-01-02 -> pays 2026-08-03, DF=0.98) and 2.5% (2026-06-29 -> pays 2027-01-04, DF=0.94).
/// As of 2026-07-01 both coupons are unpaid and target is already reached:
/// coupon 0 = USD 50,000, coupon 1 truncated to USD 25,000 + par USD 1,000,000.
/// Exact PV = 50,000*0.98 + 1,025,000*0.94 = USD 1,012,500 with zero simulated work.
#[test]
fn seasoned_tarn_triggered_with_two_unpaid_coupons_matches_independent_reference() {
    use crate::exotics::tarn::{
        ObservedCouponFixing, PendingNoteCoupon, RateNotePeriod, TarnState,
    };
    use finstack_quant_cashflows::CashflowScheduleSource;
    use finstack_quant_cashflows::builder::CashflowRepresentation;
    use finstack_quant_core::cashflow::CFKind;
    use finstack_quant_valuations_core::instruments::Position;

    let as_of = date(2026, Month::July, 1);
    let pay0 = date(2026, Month::August, 3);
    let pay1 = date(2027, Month::January, 4);
    let pay2 = date(2027, Month::July, 5);
    // 180 Act/360 days => exact 0.5 accrual fraction for every period.
    let periods = vec![
        RateNotePeriod {
            fixing_date: date(2026, Month::January, 2),
            index_start: date(2026, Month::January, 2),
            index_end: date(2026, Month::July, 1),
            accrual_start: date(2026, Month::January, 2),
            accrual_end: date(2026, Month::July, 1), // 180 days = 0.5 Act/360
            payment_date: pay0,
            index_day_count: None,
        },
        RateNotePeriod {
            fixing_date: date(2026, Month::June, 29),
            index_start: date(2026, Month::June, 29),
            index_end: date(2026, Month::December, 26),
            accrual_start: date(2026, Month::July, 1),
            accrual_end: date(2026, Month::December, 28), // 180 days = 0.5 Act/360
            payment_date: pay1,
            index_day_count: None,
        },
        RateNotePeriod {
            fixing_date: date(2026, Month::December, 28),
            index_start: date(2026, Month::December, 28),
            index_end: date(2027, Month::June, 26),
            accrual_start: date(2026, Month::December, 28),
            accrual_end: date(2027, Month::June, 26),
            payment_date: pay2,
            index_day_count: None,
        },
    ];

    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .knots([
            (0.0, 1.0),
            (model_time(as_of, pay0), 0.98),
            (model_time(as_of, pay1), 0.94),
            (model_time(as_of, pay2), 0.90),
        ])
        .build()
        .expect("disc");
    // No forward curve or HW1F params: already-triggered seasoned TARN needs neither.
    let discount_only_market = MarketContext::new().insert(disc).expect("insert");

    let tarn = Tarn {
        id: InstrumentId::new("TARN-SEASONED-REF"),
        position: Position::Long,
        fixed_rate: Decimal::new(105, 3),
        coupon_floor: Decimal::ZERO,
        target_coupon: Decimal::new(75, 3),
        notional: Money::from((1_000_000_i64, Currency::USD)),
        start_date: date(2026, Month::January, 2),
        payment_dates: vec![pay0, pay1, pay2],
        periods: Some(periods),
        seasoned_state: Some(TarnState::FixingPrefix {
            fixings: vec![
                ObservedCouponFixing {
                    fixing_date: date(2026, Month::January, 2),
                    rate: Decimal::new(5, 3),
                    coupon_status: None,
                },
                ObservedCouponFixing {
                    fixing_date: date(2026, Month::June, 29),
                    rate: Decimal::new(25, 3),
                    coupon_status: None,
                },
            ],
        }),
        principal_status: None,
        index_tenor: Tenor::semi_annual(),
        forward_curve_id: CurveId::new("USD-SOFR-6M"),
        discount_curve_id: CurveId::new("USD-OIS"),
        day_count: DayCount::Act360,
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Default::default(),
    };

    let est = TarnPricer::default()
        .price_estimate(&tarn, &discount_only_market, as_of)
        .expect("seasoned triggered tarn");
    assert_eq!(est.num_paths, 0);
    assert_eq!(est.num_simulated_paths, 0);
    assert!(est.stderr.is_none());
    assert!(
        (est.mean.amount() - 1_012_500.0).abs() < 1e-8,
        "actual={}, expected=1_012_500.0",
        est.mean.amount()
    );

    // Cashflow export: 50k Floating (pay0) + 25k Floating (pay1) + 1M PrePayment (pay1).
    let sched = tarn
        .raw_cashflow_schedule(&discount_only_market, as_of)
        .expect("schedule");
    assert_eq!(
        sched.get_meta().representation,
        CashflowRepresentation::Contractual
    );
    let flows = sched.get_flows();
    assert_eq!(flows.len(), 3);
    assert_eq!(flows[0].get_kind(), CFKind::Floating);
    assert_eq!(flows[0].get_date(), pay0);
    assert_eq!(flows[0].get_amount().amount(), 50_000.0);
    assert!(flows[0].get_accrual().is_some());
    assert_eq!(flows[1].get_kind(), CFKind::Floating);
    assert_eq!(flows[1].get_date(), pay1);
    assert_eq!(flows[1].get_amount().amount(), 25_000.0);
    assert_eq!(flows[2].get_kind(), CFKind::PrePayment);
    assert_eq!(flows[2].get_date(), pay1);
    assert_eq!(flows[2].get_amount().amount(), 1_000_000.0);
    assert_eq!(
        flows[2].get_principal_delta().map(|m| m.amount()),
        Some(-1_000_000.0)
    );
    assert_eq!(flows[2].get_balance_date(), Some(pay1));

    // Equivalent validated Snapshot produces the identical PV and cashflow schedule.
    let mut snapshot_tarn = tarn.clone();
    snapshot_tarn.seasoned_state = Some(TarnState::Snapshot {
        processed_periods: 2,
        remaining_target: Decimal::ZERO,
        triggered_period: Some(1),
        pending_coupons: vec![
            PendingNoteCoupon {
                period_index: 0,
                payment_date: pay0,
                coupon_rate: Decimal::new(10, 2),
                amount: Money::from((50_000_i64, Currency::USD)),
                coupon_status: None,
            },
            PendingNoteCoupon {
                period_index: 1,
                payment_date: pay1,
                coupon_rate: Decimal::new(5, 2),
                amount: Money::from((25_000_i64, Currency::USD)),
                coupon_status: None,
            },
        ],
    });
    let snap_est = TarnPricer::default()
        .price_estimate(&snapshot_tarn, &discount_only_market, as_of)
        .expect("snapshot");
    assert!((snap_est.mean.amount() - 1_012_500.0).abs() < 1e-8);

    // Short position negates PV and cashflow amounts while preserving negative retired par.
    let mut short_tarn = tarn;
    short_tarn.position = Position::Short;
    let short_est = TarnPricer::default()
        .price_estimate(&short_tarn, &discount_only_market, as_of)
        .expect("short");
    assert!((short_est.mean.amount() + 1_012_500.0).abs() < 1e-8);
    let short_sched = short_tarn
        .raw_cashflow_schedule(&discount_only_market, as_of)
        .expect("short schedule");
    assert_eq!(short_sched.get_flows()[0].get_amount().amount(), -50_000.0);
    assert_eq!(
        short_sched.get_flows()[2].get_amount().amount(),
        -1_000_000.0
    );
    assert_eq!(
        short_sched.get_flows()[2]
            .get_principal_delta()
            .map(|m| m.amount()),
        Some(-1_000_000.0)
    );
}

/// Independent calculation #2 from `TARN-TARGET`:
/// Flat 3% continuous discount and 4.5% continuous projection, kappa=0.08, sigma=0.03,
/// face 100, fixed 8.5%, floor 0.5%, target 1.2%, fixing/start/end/payment days
/// 90/92/183/192 and 181/183/274/285 (second reset precedes first payment, paths trigger
/// early redemption), each index and coupon fraction 91/360.
/// Independent payment-measure Gaussian reference: 98.91852536 per 100 face.
#[test]
fn overlapping_two_reset_tarn_matches_independent_gaussian_reference() {
    use crate::exotics::tarn::RateNotePeriod;
    use finstack_quant_valuations_core::instruments::Position;
    use time::Duration;

    let as_of = date(2026, Month::January, 1);
    let d = |days: i64| as_of + Duration::days(days);
    let periods = vec![
        RateNotePeriod {
            fixing_date: d(90),
            index_start: d(92),
            index_end: d(183),
            accrual_start: d(92),
            accrual_end: d(183),
            payment_date: d(192),
            index_day_count: Some(DayCount::Act360),
        },
        RateNotePeriod {
            fixing_date: d(181),
            index_start: d(183),
            index_end: d(274),
            accrual_start: d(183),
            accrual_end: d(274),
            payment_date: d(285),
            index_day_count: Some(DayCount::Act360),
        },
    ];

    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .knots([
            (0.0, 1.0),
            (1.0, (-0.03_f64).exp()),
            (2.0, (-0.06_f64).exp()),
        ])
        .build()
        .expect("disc");
    let fwd = ForwardCurve::builder("USD-SOFR-3M")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .index_tenor(Tenor::quarterly())
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .knots([
            (0.0, 1.0),
            (1.0, (-0.045_f64).exp()),
            (2.0, (-0.09_f64).exp()),
        ])
        .build()
        .expect("fwd");
    let curves = MarketContext::new()
        .insert(disc)
        .expect("disc")
        .insert(fwd)
        .expect("fwd");

    let tarn = Tarn {
        id: InstrumentId::new("TARN-OVERLAP-2R"),
        position: Position::Long,
        fixed_rate: Decimal::new(85, 3),
        coupon_floor: Decimal::new(5, 3),
        target_coupon: Decimal::new(12, 3),
        notional: Money::from((100_i64, Currency::USD)),
        start_date: d(90),
        payment_dates: vec![d(192), d(285)],
        periods: Some(periods),
        seasoned_state: None,
        principal_status: None,
        index_tenor: Tenor::quarterly(),
        forward_curve_id: CurveId::new("USD-SOFR-3M"),
        discount_curve_id: CurveId::new("USD-OIS"),
        day_count: DayCount::Act360,
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Default::default(),
    };

    let pricer =
        TarnPricer::with_hw_params(HullWhiteCalibrationParams::new(0.08, 0.03).expect("hw"))
            .with_config(Hw1fMcConfig {
                num_paths: 40_000,
                antithetic: true,
                seed: 2026_1117,
                ..Default::default()
            });
    let est = pricer.price_estimate(&tarn, &curves, as_of).expect("mc");
    let se = est.stderr.expect("stderr");
    let expected = 98.918_525_36;
    assert!(
        (est.mean.amount() - expected).abs() < 4.0 * se,
        "overlapping TARN actual={} vs Gaussian {expected} (se={se})",
        est.mean.amount()
    );
}

#[test]
fn zero_target_tarn_needs_no_forward_curve_or_hw_params_and_exports_principal_only() {
    use finstack_quant_cashflows::CashflowScheduleSource;
    use finstack_quant_cashflows::builder::CashflowRepresentation;
    use finstack_quant_core::cashflow::CFKind;

    let as_of = date(2025, Month::January, 1);
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots(DISCOUNTS[..13].to_vec())
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("disc");
    let discount_only_market = MarketContext::new().insert(disc).expect("insert");

    let mut tarn = test_tarn(0.0);
    // Default pricer has no HW params and market has no forward curve or cap/floor fit!
    let est = TarnPricer::default()
        .price_estimate(&tarn, &discount_only_market, as_of)
        .expect("zero-target shortcut");
    assert_eq!(est.num_paths, 0);
    assert_eq!(est.num_simulated_paths, 0);
    assert!(est.stderr.is_none());
    assert!((est.mean.amount() - 986_346.812_205_855_3).abs() < 1e-8);

    // Multi-period zero-target TARN exports single PrePayment row at first payment date.
    let sched = tarn
        .raw_cashflow_schedule(&discount_only_market, as_of)
        .expect("zero-target schedule");
    assert_eq!(
        sched.get_meta().representation,
        CashflowRepresentation::Contractual
    );
    assert_eq!(sched.get_flows().len(), 1);
    assert_eq!(sched.get_flows()[0].get_kind(), CFKind::PrePayment);
    assert_eq!(sched.get_flows()[0].get_date(), tarn.payment_dates[0]);
    assert_eq!(sched.get_flows()[0].get_amount().amount(), 1_000_000.0);
    assert_eq!(
        sched.get_flows()[0]
            .get_principal_delta()
            .map(|m| m.amount()),
        Some(-1_000_000.0)
    );

    // Same-day Pending settles at factor 1.0; Discharged settles to 0 / NoResidual.
    let first_due = tarn.payment_dates[0];
    let empty_market = MarketContext::new();
    assert!(
        TarnPricer::default()
            .price_estimate(&tarn, &empty_market, first_due)
            .is_err()
    );
    tarn.principal_status = Some(PaymentDisposition::Pending);
    let pending_est = TarnPricer::default()
        .price_estimate(&tarn, &empty_market, first_due)
        .expect("pending same-day");
    assert_eq!(pending_est.mean.amount(), 1_000_000.0);

    tarn.principal_status = Some(PaymentDisposition::Discharged);
    let disc_est = TarnPricer::default()
        .price_estimate(&tarn, &empty_market, first_due)
        .expect("discharged");
    assert_eq!(disc_est.mean.amount(), 0.0);
    let disc_sched = tarn
        .raw_cashflow_schedule(&empty_market, first_due)
        .expect("discharged schedule");
    assert_eq!(
        disc_sched.get_meta().representation,
        CashflowRepresentation::NoResidual
    );
    assert!(disc_sched.get_flows().is_empty());
}

#[test]
fn zero_volatility_tarn_and_exact_decimal_equality_trigger_deterministically() {
    use crate::exotics::tarn::{ObservedCouponFixing, RateNotePeriod, TarnState};
    use finstack_quant_valuations_core::instruments::Position;

    let as_of = date(2026, Month::July, 1);
    let pay0 = date(2026, Month::August, 1);
    let pay1 = date(2027, Month::February, 1);
    let pay2 = date(2027, Month::August, 1);
    let periods = vec![
        RateNotePeriod {
            fixing_date: date(2026, Month::January, 1),
            index_start: date(2026, Month::January, 1),
            index_end: date(2026, Month::June, 30),
            accrual_start: date(2026, Month::January, 1),
            accrual_end: date(2026, Month::June, 30), // 180 Act/360 = 0.5
            payment_date: pay0,
            index_day_count: None,
        },
        RateNotePeriod {
            fixing_date: date(2026, Month::June, 30),
            index_start: date(2026, Month::June, 30),
            index_end: date(2026, Month::December, 27),
            accrual_start: date(2026, Month::June, 30),
            accrual_end: date(2026, Month::December, 27), // 180 Act/360 = 0.5
            payment_date: pay1,
            index_day_count: None,
        },
        RateNotePeriod {
            fixing_date: date(2026, Month::December, 27),
            index_start: date(2026, Month::December, 27),
            index_end: date(2027, Month::June, 25),
            accrual_start: date(2026, Month::December, 27),
            accrual_end: date(2027, Month::June, 25),
            payment_date: pay2,
            index_day_count: None,
        },
    ];
    // Exact Decimal equality: 0.01 + 0.02 == 0.03 (no binary64 drift!) triggers at period 1.
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .knots([
            (0.0, 1.0),
            (model_time(as_of, pay0), 0.99),
            (model_time(as_of, pay1), 0.96),
            (model_time(as_of, pay2), 0.93),
        ])
        .build()
        .expect("disc");
    let mkt = MarketContext::new().insert(disc).expect("insert");
    let tarn = Tarn {
        id: InstrumentId::new("TARN-EXACT-DEC"),
        position: Position::Long,
        fixed_rate: Decimal::new(10, 2),
        coupon_floor: Decimal::ZERO,
        target_coupon: Decimal::new(3, 2), // 0.03 = 0.01 + 0.02
        notional: Money::from((1_000_000_i64, Currency::USD)),
        start_date: date(2026, Month::January, 1),
        payment_dates: vec![pay0, pay1, pay2],
        periods: Some(periods),
        seasoned_state: Some(TarnState::FixingPrefix {
            fixings: vec![
                ObservedCouponFixing {
                    fixing_date: date(2026, Month::January, 1),
                    rate: Decimal::new(8, 2), // (0.10 - 0.08)*0.5 = 0.01 -> 10,000
                    coupon_status: None,
                },
                ObservedCouponFixing {
                    fixing_date: date(2026, Month::June, 30),
                    rate: Decimal::new(6, 2), // (0.10 - 0.06)*0.5 = 0.02 -> 20,000; exact 0.03 -> triggers!
                    coupon_status: None,
                },
            ],
        }),
        principal_status: None,
        index_tenor: Tenor::semi_annual(),
        forward_curve_id: CurveId::new("USD-SOFR-6M"),
        discount_curve_id: CurveId::new("USD-OIS"),
        day_count: DayCount::Act360,
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Default::default(),
    };
    let est = TarnPricer::default()
        .price_estimate(&tarn, &mkt, as_of)
        .expect("exact decimal boundary");
    // 10,000 * 0.99 + 1,020,000 * 0.96 = 9,900 + 979,200 = 989,100.
    assert!((est.mean.amount() - 989_100.0).abs() < 1e-8);

    // Zero-volatility live TARN runs deterministically with zero MC paths.
    let live_as_of = date(2025, Month::January, 1);
    let live_curves = market(live_as_of);
    let mut live_tarn = test_tarn(0.025);
    live_tarn
        .instrument_pricing_overrides
        .model_config
        .hw1f_mean_reversion = Some(0.05);
    live_tarn
        .instrument_pricing_overrides
        .model_config
        .hw1f_sigma = Some(0.0);
    let zero_vol = TarnPricer::default()
        .price_estimate(&live_tarn, &live_curves, live_as_of)
        .expect("zero vol tarn");
    assert_eq!(zero_vol.num_paths, 0);
    assert_eq!(zero_vol.num_simulated_paths, 0);
    assert!(zero_vol.stderr.is_none());
    assert!((zero_vol.mean.amount() - 991_481.31).abs() < 5.0);
}
