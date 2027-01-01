use super::*;
use crate::mbs_passthrough::{AgencyProgram, MbsPaymentRule, PoolType, PrepaymentResponseSpec};
use finstack_quant_cashflows::builder::PrepaymentModelSpec;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::DayCount;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::math::piecewise::PiecewiseConstantCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, InstrumentId};
use time::Month;
use time::macros::date;

const BETA_DOUBLE: f64 = std::f64::consts::LN_2 / 0.01;

fn create_test_mbs() -> AgencyMbsPassthrough {
    AgencyMbsPassthrough::builder()
        .id(InstrumentId::new("TEST-MBS-MC"))
        .pool_id("TEST-POOL".into())
        .agency(AgencyProgram::Fnma)
        .pool_type(PoolType::Generic)
        .original_face(Money::from((1_000_000_i64, Currency::USD)))
        .current_face(Money::from((1_000_000_i64, Currency::USD)))
        .wac(0.045)
        .coupon(0.04)
        .servicing_fee_bp(25.0)
        .guarantee_fee_bp(25.0)
        .wam_months(360)
        .issue_date(date!(2024 - 01 - 01))
        .issue_loan_age_months(0)
        .maturity(date!(2054 - 01 - 01))
        .payment_rule(MbsPaymentRule::for_agency(AgencyProgram::Fnma, "usny").expect("rule"))
        .prepayment_spec(PrepaymentModelSpec::psa(1.0).expect("valid model"))
        .prepayment_response(
            PrepaymentResponseSpec::responsive(BETA_DOUBLE, 120, None).expect("resp"),
        )
        .discount_curve_id(CurveId::new("USD-OIS"))
        .day_count(DayCount::Thirty360)
        .build()
        .expect("valid mbs")
}

fn create_test_market(as_of: Date) -> MarketContext {
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([
            (0.0, 1.0),
            (1.0, 0.96),
            (5.0, 0.80),
            (10.0, 0.60),
            (40.0, 0.20),
        ])
        .interp(InterpStyle::LogLinear)
        .day_count(DayCount::Act365F)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("valid curve");

    MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
}

fn explicit_config(mbs: &AgencyMbsPassthrough, num_groups: usize, antithetic: bool) -> McOasConfig {
    McOasConfig {
        num_groups,
        hw1f_params: HullWhiteParams::constant(0.05, 0.01).expect("hw"),
        seed: 42,
        antithetic,
        oas_compounding: Compounding::SEMI_ANNUAL,
        solver: McOasSolverControls::for_face(mbs.current_face.amount()).expect("solver"),
        settlement_date: None,
        financing_curve_id: None,
        target_ci_half_width: None,
    }
}

#[test]
fn resolve_rejects_omitted_hw1f_paths_seed_and_antithetic_defaults() {
    let as_of = date!(2024 - 01 - 15);
    let market = create_test_market(as_of);
    let mut mbs = create_test_mbs();

    // Missing HW1F parameters -> error (no HW(0.05, 0.01) default).
    let err = McOasConfig::resolve(&mbs, &market).expect_err("missing HW1F");
    assert!(err.to_string().contains("Hull-White"), "{err}");

    // Supply HW1F, missing mc_paths -> error (no 512 default).
    let model = &mut mbs.instrument_pricing_overrides.model_config;
    model.hw1f_mean_reversion = Some(0.05);
    model.hw1f_sigma = Some(0.01);
    let err = McOasConfig::resolve(&mbs, &market).expect_err("missing mc_paths");
    assert!(err.to_string().contains("mc_paths"), "{err}");

    // Supply mc_paths = 1 -> error (Rec 14 §9 requires 2..=5_000_000).
    mbs.instrument_pricing_overrides.model_config.mc_paths = Some(1);
    let err = McOasConfig::resolve(&mbs, &market).expect_err("mc_paths < 2");
    assert!(err.to_string().contains("mc_paths"), "{err}");

    // Supply mc_paths = 64, missing seed scenario -> error (no implicit "base").
    mbs.instrument_pricing_overrides.model_config.mc_paths = Some(64);
    let err = McOasConfig::resolve(&mbs, &market).expect_err("missing seed");
    assert!(err.to_string().contains("mc_seed_scenario"), "{err}");

    // Supply seed scenario, missing mc_antithetic -> error (explicit pairing required).
    mbs.instrument_pricing_overrides
        .model_config
        .mc_seed_scenario = Some("oas-fit".into());
    let err = McOasConfig::resolve(&mbs, &market).expect_err("missing antithetic");
    assert!(err.to_string().contains("mc_antithetic"), "{err}");

    // Complete explicit config succeeds and preserves Decision #17A SEMI_ANNUAL default.
    mbs.instrument_pricing_overrides.model_config.mc_antithetic = Some(true);
    let cfg = McOasConfig::resolve(&mbs, &market).expect("complete config");
    assert_eq!(cfg.num_groups, 64);
    assert!(cfg.antithetic);
    assert_eq!(cfg.oas_compounding, Compounding::SEMI_ANNUAL);
}

#[test]
fn resolve_accepts_piecewise_hw1f_sigma_schedule() {
    let as_of = date!(2024 - 01 - 15);
    let market = create_test_market(as_of);
    let mut mbs = create_test_mbs();
    let schedule = PiecewiseConstantCurve::new(vec![0.0, 5.0, 15.0], vec![0.008, 0.012, 0.010])
        .expect("schedule");
    let model = &mut mbs.instrument_pricing_overrides.model_config;
    model.hw1f_mean_reversion = Some(0.04);
    model.hw1f_sigma_schedule = Some(schedule);
    model.mc_paths = Some(32);
    model.mc_seed_scenario = Some("piecewise".into());
    model.mc_antithetic = Some(true);

    let cfg = McOasConfig::resolve(&mbs, &market).expect("piecewise config");
    let result = calculate_mc_oas_detailed(&mbs, 92.0, &market, as_of, &cfg).expect("oas");
    assert!(result.oas.is_finite());
    assert_eq!(result.num_groups, 32);
    assert_eq!(result.actual_trajectories, 64);
    assert!(result.price_residual.abs() <= cfg.solver.price_residual_tolerance);
    assert!(
        result
            .fitting_sample_price_std_error
            .is_some_and(|se| se > 0.0)
    );

    // Supplying BOTH scalar hw1f_sigma and hw1f_sigma_schedule must fail.
    mbs.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.01);
    assert!(McOasConfig::resolve(&mbs, &market).is_err());
}

#[test]
fn zero_vol_branch_reports_zero_trajectories_and_matches_frozen_strip_z_spread() {
    let as_of = date!(2024 - 01 - 15);
    let market = create_test_market(as_of);
    let mut mbs = create_test_mbs();
    mbs.prepayment_spec = PrepaymentModelSpec::constant_cpr(0.0).expect("0 cpr");
    let model = &mut mbs.instrument_pricing_overrides.model_config;
    model.hw1f_mean_reversion = Some(0.05);
    model.hw1f_sigma = Some(0.0);

    // Decision #17A: semiannual default, plus continuous and monthly overrides.
    for (compounding, expected) in [
        (None, 0.008_157_033_127_518),
        (Some(Compounding::Continuous), 0.007_970_497_041_257),
        (Some(Compounding::MONTHLY), 0.008_001_288_220_347),
    ] {
        // Note: use linear curve from original test to cross-check exact analytical values.
        let linear_disc = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([
                (0.0, 1.0),
                (1.0, 0.96),
                (5.0, 0.80),
                (10.0, 0.60),
                (30.0, 0.30),
            ])
            .interp(InterpStyle::Linear)
            .day_count(DayCount::Act365F)
            .extrapolation(ExtrapolationPolicy::Extend)
            .build()
            .expect("linear");
        let linear_market = MarketContext::new().insert(linear_disc).expect("market");
        mbs.instrument_pricing_overrides
            .model_config
            .oas_quote_compounding = compounding;
        let cfg = McOasConfig::resolve(&mbs, &linear_market).expect("zero-vol config");
        let res = calculate_mc_oas_detailed(&mbs, 88.0, &linear_market, as_of, &cfg).expect("oas");
        assert_eq!(res.actual_trajectories, 0);
        assert_eq!(res.num_groups, 0);
        assert_eq!(res.fitting_sample_price_std_error, None);
        assert!(
            (res.oas - expected).abs() <= 1e-7,
            "{compounding:?}: {}",
            res.oas
        );

        if compounding == Some(Compounding::Continuous) {
            let z =
                frozen_strip_z_spread_from_clean(&mbs, 88.0, &linear_market, as_of, &cfg.solver)
                    .expect("frozen strip z-spread");
            assert!(
                (z.z_spread - res.oas).abs() < 1e-11,
                "zero-vol continuous OAS {} must match frozen-strip Z-spread {}",
                res.oas,
                z.z_spread
            );
        }
    }
    let _ = market;
}

/// Rec 14 §7: spread times MUST use ACT/365F from settlement S even when the
/// discount curve uses a different day count (e.g. Act/360).
#[test]
fn spread_times_use_act365f_from_settlement_regardless_of_curve_day_count() {
    let as_of = date!(2024 - 01 - 15);
    let settlement = date!(2024 - 02 - 15);
    let mut mbs = create_test_mbs();
    mbs.wam_months = 359;
    let act360_curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (40.0, (-0.04 * 40.0_f64).exp())])
        .interp(InterpStyle::LogLinear)
        .day_count(DayCount::Act360)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    let market = MarketContext::new().insert(act360_curve).expect("market");
    let disc = market.get_discount(&mbs.discount_curve_id).expect("disc");
    let buyer = quote_basis_pool(&mbs, settlement).expect("buyer");
    let hw = HullWhiteParams::constant(0.05, 0.01).expect("hw");
    let steps = build_mc_step_schedule(&buyer, as_of, settlement, &market, disc.as_ref(), &hw)
        .expect("steps");
    // First payment for Feb 2024 accrual is 2024-03-25 -> 39 days from 2024-02-15.
    let expected_spread_time = 39.0 / 365.0;
    assert!(
        (steps.spread_times[0] - expected_spread_time).abs() < 1e-15,
        "got {}, expected {expected_spread_time}",
        steps.spread_times[0]
    );
    // Payment model time is measured from valuation origin as_of (2024-01-15 -> 70 days).
    assert!(
        (steps.payment_times[0] - 70.0 / 365.0).abs() < 1e-15,
        "got {}",
        steps.payment_times[0]
    );
}

/// Rec 14 §7 independent arithmetic check:
/// Flat 4% model & financing curve, 45-day settlement (S = V + 45d), single
/// cashflow of 100 on day 90 (45 days after S) at 1% continuous settlement-window
/// OAS gives settlement value 100 * exp(-0.04 * 45/365) * exp(-0.01 * 45/365) = 99.3854577270.
#[test]
fn original_origin_later_settlement_oas_matches_rec14_arithmetic() {
    let v = date!(2025 - 01 - 01);
    let s = v + time::Duration::days(45); // 2025-02-15
    let pay = v + time::Duration::days(90); // 2025-04-01
    let mut mbs = create_test_mbs();
    mbs.original_face = Money::from((100_i64, Currency::USD));
    mbs.current_face = Money::from((100_i64, Currency::USD));
    mbs.wac = 0.0;
    mbs.coupon = 0.0;
    mbs.wam_months = 1;
    mbs.issue_date = date!(2025 - 02 - 01);
    mbs.maturity = date!(2025 - 03 - 01);
    mbs.prepayment_spec = PrepaymentModelSpec::constant_cpr(0.0).expect("0 cpr");
    mbs.terminal_principal_rule = Some(crate::mbs_passthrough::TerminalPrincipalRule {
        final_accrual_month_end: date!(2025 - 02 - 28),
        payment_date: pay,
    });

    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(v)
        .knots([(0.0, 1.0), (5.0, (-0.04 * 5.0_f64).exp())])
        .interp(InterpStyle::LogLinear)
        .day_count(DayCount::Act365F)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    let market = MarketContext::new().insert(disc).expect("market");

    let cfg = McOasConfig {
        num_groups: 0,
        hw1f_params: HullWhiteParams::constant(0.05, 0.0).expect("zero vol"),
        seed: 0,
        antithetic: false,
        oas_compounding: Compounding::Continuous,
        solver: McOasSolverControls::new(-0.10, 0.20, 1e-12, 200, 1e-9).expect("solver"),
        settlement_date: Some(s),
        financing_curve_id: None,
        target_ci_half_width: None,
    };

    // Rec 14 §7 target = 99.3854577270 -> exact continuous settlement-window OAS = 0.01 (100 bp).
    let res = calculate_mc_oas_detailed(&mbs, 99.385_457_727_0, &market, v, &cfg).expect("oas");
    assert!((res.oas - 0.01).abs() < 1e-9, "got {}", res.oas);
}

#[test]
fn antithetic_pairing_and_holdout_student_t_ci_and_gate() {
    let as_of = date!(2024 - 01 - 15);
    let market = create_test_market(as_of);
    let mbs = create_test_mbs();

    let fit_cfg = explicit_config(&mbs, 64, true);
    let fit = calculate_mc_oas_detailed(&mbs, 92.0, &market, as_of, &fit_cfg).expect("fit");
    assert_eq!(fit.num_groups, 64);
    assert_eq!(fit.actual_trajectories, 128);
    assert!(
        fit.fitting_sample_price_std_error
            .is_some_and(|se| se > 0.0)
    );

    // Independent holdout seed produces 95% Student-t price CI containing target.
    let mut holdout_cfg = fit_cfg;
    holdout_cfg.seed = 9999;
    let est = evaluate_mc_oas_price(&mbs, fit.oas, &market, as_of, &holdout_cfg).expect("holdout");
    let (lo, hi) = est.price_ci_95.expect("ci");
    assert!(lo < est.mean_price && est.mean_price < hi);
    assert_eq!(est.actual_trajectories, 128);

    // Impossible CI half-width target triggers validation error.
    holdout_cfg.target_ci_half_width = Some(1e-6);
    assert!(evaluate_mc_oas_price(&mbs, fit.oas, &market, as_of, &holdout_cfg).is_err());
}

#[test]
fn strict_bracket_rejects_unbracketed_quote_without_hidden_widening() {
    let as_of = date!(2024 - 01 - 15);
    let market = create_test_market(as_of);
    let mbs = create_test_mbs();
    let mut cfg = explicit_config(&mbs, 16, true);
    // Tight bracket [0.05, 0.10] cannot match a 99.0 clean quote.
    cfg.solver = McOasSolverControls::new(0.05, 0.10, 1e-8, 200, 1.0).expect("solver");
    let err = calculate_mc_oas_detailed(&mbs, 99.0, &market, as_of, &cfg)
        .expect_err("unbracketed quote must fail without widening");
    assert!(err.to_string().contains("outside bracket"), "{err}");
}

#[test]
fn distinct_refinance_curve_is_supported_in_mc_oas() {
    let as_of = date!(2024 - 01 - 15);
    let mut mbs = create_test_mbs();
    mbs.prepayment_response = Some(
        PrepaymentResponseSpec::responsive(BETA_DOUBLE, 120, Some(CurveId::new("USD-REFI")))
            .expect("resp"),
    );
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (40.0, (-0.04 * 40.0_f64).exp())])
        .interp(InterpStyle::LogLinear)
        .day_count(DayCount::Act365F)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("disc");
    let refi = DiscountCurve::builder("USD-REFI")
        .base_date(as_of)
        .knots([(0.0, 1.0), (40.0, (-0.055 * 40.0_f64).exp())])
        .interp(InterpStyle::LogLinear)
        .day_count(DayCount::Act365F)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("refi");
    let market = MarketContext::new()
        .insert(disc)
        .expect("disc")
        .insert(refi)
        .expect("refi");

    let cfg = explicit_config(&mbs, 32, true);
    let res = calculate_mc_oas_detailed(&mbs, 95.0, &market, as_of, &cfg).expect("oas");
    assert!(res.oas.is_finite());
    assert!(res.price_residual.abs() <= cfg.solver.price_residual_tolerance);
}

#[test]
fn mc_oas_is_deterministic_and_thread_count_invariant() {
    let as_of = Date::from_calendar_date(2024, Month::January, 15).expect("valid");
    let market = create_test_market(as_of);
    let mut mbs = create_test_mbs();
    mbs.wam_months = 24;
    mbs.maturity = date!(2026 - 01 - 01);

    let cfg = explicit_config(&mbs, 65, true);
    let r1 = calculate_mc_oas_detailed(&mbs, 95.0, &market, as_of, &cfg).expect("r1");
    let r2 = calculate_mc_oas_detailed(&mbs, 95.0, &market, as_of, &cfg).expect("r2");
    assert_eq!(r1.oas.to_bits(), r2.oas.to_bits());
    assert_eq!(
        r1.fitting_sample_price_std_error.map(f64::to_bits),
        r2.fitting_sample_price_std_error.map(f64::to_bits)
    );
}
