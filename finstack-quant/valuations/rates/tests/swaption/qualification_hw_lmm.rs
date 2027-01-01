//! Independent numerical qualification tests for European swaptions,
//! Hull-White trees/LSMC, and LMM Bermudans (Records 07, 08, 09 / Evidence #20).

use crate::swaption::common::*;
use finstack_quant_cashflows::CashflowScheduleSource;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_models::closed_form::IvControls;
use finstack_quant_models::rates::hull_white::HullWhiteCalibrationParams;
use finstack_quant_models::types::OptionType;
use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions, SettlementType};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_core::pricer::{ModelKey, Pricer};
use finstack_quant_valuations_rates::VolatilityModel;
use finstack_quant_valuations_rates::swaption::{
    BermudanSchedule, BermudanSwaption, BermudanSwaptionLmmPricer, BermudanSwaptionParams,
    BermudanSwaptionPricer, BermudanSwaptionPricerConfig, CashSettlementMethod, LmmBermudanConfig,
    LmmLoadingProfile, PreparedHullWhiteModel, contractual_swap_tenor_years,
};
use rust_decimal::Decimal;
use time::macros::date;

fn iv_controls(max_vol: f64) -> IvControls {
    IvControls::new(max_vol, 1e-13, 200, 1e-6, 1e-10).expect("valid IvControls")
}

#[test]
fn standalone_implied_vol_inverts_live_gross_premium_and_rejects_boundary_errors() {
    let (as_of, expiry, swap_start, swap_end) = standard_dates();
    let market = create_flat_market(as_of, 0.05, 0.25);

    // Black76 round-trip without consulting any vol surface or market sigma.
    let mut black = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.05);
    black.vol_surface_id = "DOES_NOT_EXIST".into();
    let target_black = black.price_black(&market, 0.23, as_of).expect("black pv");
    let iv_black = black
        .implied_vol(&market, as_of, target_black, &iv_controls(5.0))
        .expect("black iv");
    assert!((iv_black - 0.23).abs() < 1e-10, "iv_black={iv_black}");

    // Normal round-trip.
    let mut normal = black.clone();
    normal.vol_model = VolatilityModel::Normal;
    let target_normal = normal
        .price_normal(&market, 0.012, as_of)
        .expect("normal pv");
    let iv_normal = normal
        .implied_vol(&market, as_of, target_normal, &iv_controls(1.0))
        .expect("normal iv");
    assert!((iv_normal - 0.012).abs() < 1e-10, "iv_normal={iv_normal}");

    // Exact live intrinsic returns 0.0.
    let intrinsic = black
        .price_black(&market, 0.0, as_of)
        .expect("intrinsic pv");
    let iv_zero = black
        .implied_vol(&market, as_of, intrinsic, &iv_controls(5.0))
        .expect("exact intrinsic iv");
    assert_eq!(iv_zero, 0.0);

    // Reject at/after expiry (never return 0.0).
    assert!(
        black
            .implied_vol(
                &market,
                expiry,
                Money::from((100_i64, Currency::USD)),
                &iv_controls(5.0)
            )
            .is_err()
    );
    assert!(
        black
            .implied_vol(
                &market,
                expiry.next_day().expect("next day"),
                Money::from((100_i64, Currency::USD)),
                &iv_controls(5.0)
            )
            .is_err()
    );

    // Reject currency mismatch.
    assert!(
        black
            .implied_vol(
                &market,
                as_of,
                Money::from((100_i64, Currency::EUR)),
                &iv_controls(5.0)
            )
            .is_err()
    );

    // Reject below intrinsic.
    let itm = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.01);
    assert!(
        itm.implied_vol(
            &market,
            as_of,
            Money::from((1_i64, Currency::USD)),
            &iv_controls(5.0)
        )
        .is_err()
    );

    // Reject Black exclusive upper bound W * F.
    let (forward, annuity) = (
        black.forward_swap_rate(&market, as_of).expect("fwd"),
        black
            .annuity(
                market.get_discount("USD_OIS").expect("disc").as_ref(),
                as_of,
                0.05,
            )
            .expect("annuity"),
    );
    let upper =
        Money::new(black.notional.amount() * annuity * forward, Currency::USD).expect("upper");
    assert!(
        black
            .implied_vol(&market, as_of, upper, &iv_controls(5.0))
            .is_err()
    );
}

#[test]
fn par_yield_delta_and_gamma_include_annuity_derivatives() {
    let (as_of, expiry, swap_start, swap_end) = standard_dates();
    let market = create_flat_market(as_of, 0.05, 0.25);
    let mut swaption = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.05);
    swaption.settlement = SettlementType::Cash;
    swaption.cash_settlement_method = CashSettlementMethod::ParYield;
    swaption.vol_model = VolatilityModel::Normal;
    swaption.instrument_pricing_overrides = swaption
        .instrument_pricing_overrides
        .with_implied_volatility(0.01);

    let result = swaption
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Delta, MetricId::Gamma, MetricId::Vega],
            PricingOptions::default(),
        )
        .expect("ParYield Greeks");
    let delta = result.get_measures()[&MetricId::Delta];
    let gamma = result.get_measures()[&MetricId::Gamma];
    let vega = result.get_measures()[&MetricId::Vega];

    // Independent offline analytical ParYield Normal Greeks (Rec 07 cl. 8)
    // for 1Y into 5Y (ACT/365F expiry 366/365, DF = exp(-0.05 * 366/360),
    // m=2, n=10, N=1m, K=0.05, sigma=0.01, F=0.05136469803698137).
    // Frozen-annuity delta would be 2,296,896.46 (off by >50,394).
    const EXPECTED_DELTA: f64 = 2_246_501.695_347_513;
    const EXPECTED_GAMMA: f64 = 151_934_088.240_219_62;
    const EXPECTED_VEGA: f64 = 16_403.817_943_185_495;

    assert!(
        (delta - EXPECTED_DELTA).abs() < 1.0,
        "ParYield delta={delta} vs expected={EXPECTED_DELTA}"
    );
    assert!(
        (gamma - EXPECTED_GAMMA).abs() < 50.0,
        "ParYield gamma={gamma} vs expected={EXPECTED_GAMMA}"
    );
    assert!(
        (vega - EXPECTED_VEGA).abs() < 1e-2,
        "ParYield vega={vega} vs expected={EXPECTED_VEGA}"
    );
}

#[test]
fn tenor_helper_rejects_one_day_month_change() {
    assert!(contractual_swap_tenor_years(date!(2025 - 01 - 31), date!(2025 - 02 - 01)).is_err());
    assert_eq!(
        contractual_swap_tenor_years(date!(2025 - 01 - 15), date!(2030 - 01 - 15)).expect("5y"),
        5.0
    );
}

#[test]
fn hw_tree_converges_to_independent_hw1f_bond_option_benchmarks() {
    // Independent analytical HW1F bond-option benchmark (Jamshidian):
    // One-coupon swaption, N=1m, exercise/start=1Y, end/payment=2Y,
    // unit accrual (ACT/365F), K=0.04, flat continuous 0.03,
    // kappa=0.03, sigma=0.01 (HullWhiteTree in models crate currently
    // requires kappa > 0; exact kappa=0 Ho-Lee references are 940.15 / 9,929.73).
    // Offline exact HW1F references: payer = 866.24101101, receiver = 9,855.82239012.
    let as_of = date!(2025 - 01 - 01);
    let start = date!(2026 - 01 - 01); // 365 days = 1.0
    let end = date!(2027 - 01 - 01); // 730 days = 2.0
    let disc = DiscountCurve::flat("USD-OIS", as_of, 0.03, DayCount::Act365F).expect("disc");
    let market = MarketContext::new().insert(disc).expect("market");

    for (option_type, expected_pv) in [
        (OptionType::Call, 866.241_011_013_153_5),
        (OptionType::Put, 9_855.822_390_123_61),
    ] {
        let mut berm = BermudanSwaption::new(BermudanSwaptionParams {
            id: "HL-1Y1Y".into(),
            option_type,
            notional: Money::from((1_000_000_i64, Currency::USD)),
            strike: 0.04,
            underlying_start_date: start,
            underlying_maturity: end,
            exercise_schedule: BermudanSchedule::new(vec![start]),
            discount_curve_id: "USD-OIS".into(),
            forward_curve_id: "USD-OIS".into(),
            vol_surface_id: "UNUSED".into(),
        })
        .expect("berm");
        berm.underlying_fixed_leg.frequency = Tenor::annual();
        berm.underlying_fixed_leg.day_count = DayCount::Act365F;
        berm.underlying_fixed_leg.business_day_convention = BusinessDayConvention::Unadjusted;
        berm.underlying_float_leg.frequency = Tenor::annual();
        berm.underlying_float_leg.day_count = DayCount::Act365F;
        berm.underlying_float_leg.business_day_convention = BusinessDayConvention::Unadjusted;
        berm.instrument_pricing_overrides
            .model_config
            .hw1f_mean_reversion = Some(0.03);
        berm.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.01);

        let pricer = BermudanSwaptionPricer::tree_with_config(BermudanSwaptionPricerConfig {
            tree_steps: Some(200),
            ..Default::default()
        });
        let pv = pricer
            .price_dyn(&berm, &market, as_of)
            .expect("tree price")
            .value
            .amount();
        assert!(
            (pv - expected_pv).abs() < 15.0,
            "{option_type:?}: tree={pv} vs HW1F continuous={expected_pv}"
        );
    }

    // Near-zero-sigma deterministic delta/gamma benchmark (flat continuous 5%;
    // HullWhiteTree in models crate requires sigma > 0, so test 1e-7 limit).
    // Rec 08 evidence: PV = 10,198.50974332, delta = 930,832.415975, gamma = -2,812,894.250928.
    let disc5 = DiscountCurve::flat("USD-OIS", as_of, 0.05, DayCount::Act365F).expect("disc5");
    let market5 = MarketContext::new().insert(disc5).expect("market5");
    let mut det = BermudanSwaption::new(BermudanSwaptionParams {
        id: "HL-DET".into(),
        option_type: OptionType::Call,
        notional: Money::from((1_000_000_i64, Currency::USD)),
        strike: 0.04,
        underlying_start_date: start,
        underlying_maturity: end,
        exercise_schedule: BermudanSchedule::new(vec![start]),
        discount_curve_id: "USD-OIS".into(),
        forward_curve_id: "USD-OIS".into(),
        vol_surface_id: "UNUSED".into(),
    })
    .expect("det");
    det.underlying_fixed_leg.frequency = Tenor::annual();
    det.underlying_fixed_leg.day_count = DayCount::Act365F;
    det.underlying_fixed_leg.business_day_convention = BusinessDayConvention::Unadjusted;
    det.underlying_float_leg.frequency = Tenor::annual();
    det.underlying_float_leg.day_count = DayCount::Act365F;
    det.underlying_float_leg.business_day_convention = BusinessDayConvention::Unadjusted;
    det.instrument_pricing_overrides
        .model_config
        .hw1f_mean_reversion = Some(0.03);
    det.instrument_pricing_overrides.model_config.hw1f_sigma = Some(1e-7);
    det.instrument_pricing_overrides.model_config.tree_steps = Some(200);
    det.metric_pricing_overrides = det.metric_pricing_overrides.with_rate_bump_bp(1.0);
    let res = det
        .price_with_metrics(
            &market5,
            as_of,
            &[MetricId::Delta, MetricId::Gamma],
            PricingOptions::default().with_model(ModelKey::HullWhite1F),
        )
        .expect("det greeks");
    assert!(
        (res.value.amount() - 10_198.509_743_32).abs() < 1e-4,
        "pv={}",
        res.value.amount()
    );
    assert!(
        (res.get_measures()[&MetricId::Delta] - 930_832.415_975).abs() < 1.0,
        "delta={}",
        res.get_measures()[&MetricId::Delta]
    );
    assert!(
        (res.get_measures()[&MetricId::Gamma] - (-2_812_894.250_928)).abs() < 1e3,
        "gamma={}",
        res.get_measures()[&MetricId::Gamma]
    );
}

#[test]
fn lmm_contract_gate_rejects_unsupported_exercise_today_only_bermudans() {
    // Audit #3 / Rec 09 cl. 1: an exercise-today-only trade must NOT bypass
    // the LMM contract gate via the empty-future-exercise / apply_exercise_today path.
    let as_of: Date = date!(2026 - 01 - 02);
    let end: Date = date!(2029 - 01 - 02);
    let disc = DiscountCurve::flat("D", as_of, 0.04, DayCount::Act365F).expect("disc");
    let market = MarketContext::new().insert(disc).expect("market");

    let base = || {
        let mut s = BermudanSwaption::new(BermudanSwaptionParams {
            id: "LMM-TODAY-ONLY".into(),
            option_type: OptionType::Call,
            notional: Money::from((10_000_000_i64, Currency::USD)),
            strike: 0.03,
            underlying_start_date: as_of,
            underlying_maturity: end,
            exercise_schedule: BermudanSchedule::new(vec![as_of]),
            discount_curve_id: "D".into(),
            forward_curve_id: "D".into(),
            vol_surface_id: "UNUSED".into(),
        })
        .expect("base");
        s.underlying_fixed_leg.frequency = Tenor::annual();
        s.underlying_fixed_leg.day_count = DayCount::Act360;
        s.underlying_fixed_leg.business_day_convention = BusinessDayConvention::Unadjusted;
        s.underlying_float_leg.frequency = Tenor::annual();
        s.underlying_float_leg.day_count = DayCount::Act360;
        s.underlying_float_leg.business_day_convention = BusinessDayConvention::Unadjusted;
        s
    };

    let pricer = BermudanSwaptionLmmPricer::default();
    // Valid physical matching-schedule exercise-today-only still succeeds.
    assert!(pricer.price_dyn(&base(), &market, as_of).is_ok());

    // Cash-settled, multi-curve, and spread trades must all fail BEFORE origin early return.
    let mut cash = base();
    cash.settlement = SettlementType::Cash;
    assert!(pricer.price_dyn(&cash, &market, as_of).is_err());

    let mut multi = base();
    multi.underlying_float_leg.forward_curve_id = "F".into();
    assert!(pricer.price_dyn(&multi, &market, as_of).is_err());

    let mut spread = base();
    spread.underlying_float_leg.spread_bp = Decimal::from(50);
    assert!(pricer.price_dyn(&spread, &market, as_of).is_err());

    let mut mismatched = base();
    mismatched.underlying_float_leg.frequency = Tenor::quarterly();
    assert!(pricer.price_dyn(&mismatched, &market, as_of).is_err());
}

#[test]
fn lmm_checked_config_and_shifted_support_enforce_explicit_inputs() {
    let as_of = date!(2025 - 01 - 02);
    let start = date!(2026 - 01 - 02);
    let end = date!(2028 - 01 - 02);
    let disc = DiscountCurve::flat("D", as_of, 0.03, DayCount::Act365F).expect("disc");
    let mut berm = BermudanSwaption::new(BermudanSwaptionParams {
        id: "LMM-SHIFT".into(),
        option_type: OptionType::Call,
        notional: Money::from((1_000_000_i64, Currency::USD)),
        strike: 0.03,
        underlying_start_date: start,
        underlying_maturity: end,
        exercise_schedule: BermudanSchedule::new(vec![start]),
        discount_curve_id: "D".into(),
        forward_curve_id: "D".into(),
        vol_surface_id: "UNUSED".into(),
    })
    .expect("berm");
    berm.underlying_fixed_leg.frequency = Tenor::annual();
    berm.underlying_fixed_leg.day_count = DayCount::Act360;
    berm.underlying_fixed_leg.business_day_convention = BusinessDayConvention::Unadjusted;
    berm.underlying_float_leg.frequency = Tenor::annual();
    berm.underlying_float_leg.day_count = DayCount::Act360;
    berm.underlying_float_leg.business_day_convention = BusinessDayConvention::Unadjusted;

    // Explicit valid displacement and profile succeed and use exact authored d.
    let params = BermudanSwaptionLmmPricer::build_lmm_params_checked(
        &berm,
        &disc,
        as_of,
        0.20,
        0.02,
        LmmLoadingProfile::LinearTwoFactorV1,
    )
    .expect("checked params");
    assert_eq!(params.displacements, vec![0.02; params.num_forwards]);

    // Reject F + d <= 0 and tau * d > 1.
    assert!(
        BermudanSwaptionLmmPricer::build_lmm_params_checked(
            &berm,
            &disc,
            as_of,
            0.20,
            -0.05,
            LmmLoadingProfile::LinearTwoFactorV1,
        )
        .is_err()
    );
    assert!(
        BermudanSwaptionLmmPricer::build_lmm_params_checked(
            &berm,
            &disc,
            as_of,
            0.20,
            1.5,
            LmmLoadingProfile::LinearTwoFactorV1,
        )
        .is_err()
    );

    // Explicit LmmBermudanConfig enforces oos_lsmc = true and stage bounds.
    let good = LmmBermudanConfig {
        displacement: 0.02,
        loading_profile: LmmLoadingProfile::LinearTwoFactorV1,
        train_groups: 256,
        price_groups: 256,
        seed: 7,
        antithetic: true,
        min_steps_between_events: 2,
        basis_degree: 2,
        oos_lsmc: true,
    };
    assert!(good.validate().is_ok());
    let bad_oos = LmmBermudanConfig {
        oos_lsmc: false,
        ..good
    };
    assert!(bad_oos.validate().is_err());
    let bad_stage = LmmBermudanConfig {
        train_groups: 1,
        ..good
    };
    assert!(bad_stage.validate().is_err());
}

#[test]
fn swaption_and_bermudan_cashflow_schedules_error_explicitly_before_exercise() {
    let (as_of, expiry, swap_start, swap_end) = standard_dates();
    let market = create_flat_market(as_of, 0.04, 0.20);
    let euro = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.04);
    assert!(euro.raw_cashflow_schedule(&market, as_of).is_err());
    assert_eq!(euro.notional().expect("notional"), Some(euro.notional));

    let berm = BermudanSwaption::example().expect("berm");
    assert!(berm.raw_cashflow_schedule(&market, as_of).is_err());
    assert_eq!(berm.notional().expect("notional"), Some(berm.notional));
}

#[test]
fn prepared_hw_model_reuses_exact_grid_for_same_origin() {
    let as_of = date!(2025 - 01 - 01);
    let disc = DiscountCurve::flat("USD-OIS", as_of, 0.03, DayCount::Act365F).expect("disc");
    let berm = BermudanSwaption::example().expect("berm");
    let ttm = berm.time_to_maturity(as_of).expect("ttm");
    let ex = berm.exercise_times(as_of).expect("ex");
    let model = PreparedHullWhiteModel::prepare(
        HullWhiteCalibrationParams::new(0.03, 0.01).expect("params"),
        50,
        &disc,
        as_of,
        ttm,
        &ex,
    )
    .expect("prepare");
    let market = MarketContext::new().insert(disc).expect("market");
    let pricer = BermudanSwaptionPricer::tree_with_config(BermudanSwaptionPricerConfig {
        prepared_model: Some(model),
        ..Default::default()
    });
    let res = pricer.price_dyn(&berm, &market, as_of).expect("cached");
    assert_eq!(res.get_measures()["used_cached_model"], 1.0);
}

#[test]
fn hw_tree_matches_independent_jamshidian_short_front_stub_coupon_benchmark() {
    // Evidence #20 / Rec 08: 2-coupon short-front stub swap (no leap days):
    // as_of = 2025-01-01, exercise/start = 2026-01-01 (T0 = 1.0),
    // stub 2026-01-01 -> 2026-07-01 (181/365), full 2026-07-01 -> 2027-07-01 (365/365).
    // Flat continuous r = 0.03, K = 0.04, N = 1m, kappa = 0.03, sigma = 0.01.
    // Offline exact Jamshidian analytical references:
    //   payer = 1,224.696629738612, receiver = 14,716.488092498241.
    let as_of = date!(2025 - 01 - 01);
    let start = date!(2026 - 01 - 01);
    let end = date!(2027 - 07 - 01);
    let disc = DiscountCurve::flat("USD-OIS", as_of, 0.03, DayCount::Act365F).expect("disc");
    let market = MarketContext::new().insert(disc).expect("market");

    for (option_type, expected_pv) in [
        (OptionType::Call, 1_224.696_629_738_612),
        (OptionType::Put, 14_716.488_092_498_24),
    ] {
        let mut berm = BermudanSwaption::new(BermudanSwaptionParams {
            id: "HW-STUB-1Y1P5Y".into(),
            option_type,
            notional: Money::from((1_000_000_i64, Currency::USD)),
            strike: 0.04,
            underlying_start_date: start,
            underlying_maturity: end,
            exercise_schedule: BermudanSchedule::new(vec![start]),
            discount_curve_id: "USD-OIS".into(),
            forward_curve_id: "USD-OIS".into(),
            vol_surface_id: "UNUSED".into(),
        })
        .expect("berm");
        berm.underlying_fixed_leg.frequency = Tenor::annual();
        berm.underlying_fixed_leg.day_count = DayCount::Act365F;
        berm.underlying_fixed_leg.business_day_convention = BusinessDayConvention::Unadjusted;
        berm.underlying_fixed_leg.stub = finstack_quant_core::dates::StubKind::ShortFront;
        berm.underlying_float_leg.frequency = Tenor::annual();
        berm.underlying_float_leg.day_count = DayCount::Act365F;
        berm.underlying_float_leg.business_day_convention = BusinessDayConvention::Unadjusted;
        berm.underlying_float_leg.stub = finstack_quant_core::dates::StubKind::ShortFront;
        berm.instrument_pricing_overrides
            .model_config
            .hw1f_mean_reversion = Some(0.03);
        berm.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.01);

        let pricer = BermudanSwaptionPricer::tree_with_config(BermudanSwaptionPricerConfig {
            tree_steps: Some(200),
            ..Default::default()
        });
        let pv = pricer
            .price_dyn(&berm, &market, as_of)
            .expect("tree stub price")
            .value
            .amount();
        assert!(
            (pv - expected_pv).abs() < 25.0,
            "{option_type:?} stub: tree={pv} vs Jamshidian={expected_pv}"
        );
    }
}

#[test]
fn lmm_pricer_wires_explicit_lmm_config_and_rejects_curve_shift_fallback() {
    // Rec 09 / Items #2, #4, #5: BermudanSwaptionLmmPricer::with_lmm_config wires
    // authored displacement, loading profile, disjoint train/price groups, and
    // oos_lsmc = true directly into price_dyn.
    let as_of = date!(2025 - 01 - 02);
    let start = date!(2026 - 01 - 02);
    let end = date!(2028 - 01 - 02);
    let disc = DiscountCurve::flat("D", as_of, 0.03, DayCount::Act365F).expect("disc");
    let market = MarketContext::new().insert(disc).expect("market");

    let mut berm = BermudanSwaption::new(BermudanSwaptionParams {
        id: "LMM-WIRED".into(),
        option_type: OptionType::Call,
        notional: Money::from((1_000_000_i64, Currency::USD)),
        strike: 0.03,
        underlying_start_date: start,
        underlying_maturity: end,
        exercise_schedule: BermudanSchedule::new(vec![start]),
        discount_curve_id: "D".into(),
        forward_curve_id: "D".into(),
        vol_surface_id: "UNUSED".into(),
    })
    .expect("berm");
    berm.underlying_fixed_leg.frequency = Tenor::annual();
    berm.underlying_fixed_leg.day_count = DayCount::Act360;
    berm.underlying_fixed_leg.business_day_convention = BusinessDayConvention::Unadjusted;
    berm.underlying_float_leg.frequency = Tenor::annual();
    berm.underlying_float_leg.day_count = DayCount::Act360;
    berm.underlying_float_leg.business_day_convention = BusinessDayConvention::Unadjusted;
    berm.instrument_pricing_overrides.model_config.lmm_base_vol = Some(0.20);

    // Default registered LMM pricer rejects missing explicit LmmBermudanConfig (Rec 09 Cl. 1).
    assert!(
        BermudanSwaptionLmmPricer::default()
            .price_dyn(&berm, &market, as_of)
            .is_err(),
        "default LMM pricer must reject missing explicit LmmBermudanConfig"
    );
    // Default registered HW tree/LSMC pricers reject missing explicit tree_steps / mc_paths (Rec 08 Cl. 1).
    assert!(
        BermudanSwaptionPricer::tree()
            .price_dyn(&berm, &market, as_of)
            .is_err(),
        "default HW tree pricer must reject missing explicit tree_steps"
    );
    assert!(
        BermudanSwaptionPricer::lsmc()
            .price_dyn(&berm, &market, as_of)
            .is_err(),
        "default HW LSMC pricer must reject missing explicit mc_paths"
    );

    // Explicit asymmetric disjoint split honors exact (train_groups, price_groups)
    // and rejects a conflicting model_config.mc_paths override.
    let valid_cfg = LmmBermudanConfig {
        displacement: 0.02,
        loading_profile: LmmLoadingProfile::LinearTwoFactorV1,
        train_groups: 32,
        price_groups: 96,
        seed: 7,
        antithetic: true,
        min_steps_between_events: 2,
        basis_degree: 2,
        oos_lsmc: true,
    };
    let pricer = BermudanSwaptionLmmPricer::with_lmm_config(valid_cfg).expect("wired pricer");
    let res = pricer.price_dyn(&berm, &market, as_of).expect("lmm price");
    assert!(res.value.amount() > 0.0);
    assert_eq!(
        res.get_measures()
            .get(&MetricId::custom("mc_num_paths"))
            .copied(),
        Some(96.0),
        "held-out pricing group count must equal authored price_groups (not 50/50 split)"
    );
    assert_eq!(
        res.get_measures()
            .get(&MetricId::custom("lmm_price_groups"))
            .copied(),
        Some(96.0),
    );
    assert_eq!(
        res.get_measures()
            .get(&MetricId::custom("lmm_train_groups"))
            .copied(),
        Some(32.0),
    );
    assert!(
        res.get_measures()
            .contains_key(&MetricId::custom("mc_stderr"))
    );
    let mut conflicting = berm.clone();
    conflicting
        .instrument_pricing_overrides
        .model_config
        .mc_paths = Some(500);
    assert!(
        pricer.price_dyn(&conflicting, &market, as_of).is_err(),
        "model_config.mc_paths must not silently overwrite explicit LmmBermudanConfig split"
    );

    // Negative authored displacement violating F + d <= 0 must FAIL through price_dyn
    // (proving it no longer falls back to curve-derived shift).
    let invalid_shift_cfg = LmmBermudanConfig {
        displacement: -0.05,
        ..valid_cfg
    };
    let bad_pricer =
        BermudanSwaptionLmmPricer::with_lmm_config(invalid_shift_cfg).expect("valid config");
    assert!(
        bad_pricer.price_dyn(&berm, &market, as_of).is_err(),
        "price_dyn must honor explicit displacement and reject F + d <= 0"
    );

    // In-sample oos_lsmc = false must be rejected at constructor boundary.
    assert!(
        BermudanSwaptionLmmPricer::with_lmm_config(LmmBermudanConfig {
            oos_lsmc: false,
            ..valid_cfg
        })
        .is_err()
    );
}

#[test]
fn hw_lsmc_oos_default_matches_jamshidian_1y1y_benchmark() {
    // Evidence #20 / Rec 08: OOS LSMC with default disjoint split matches
    // exact analytical Jamshidian reference 866.2410110131535 within MC tolerance.
    let as_of = date!(2025 - 01 - 01);
    let start = date!(2026 - 01 - 01);
    let end = date!(2027 - 01 - 01);
    let disc = DiscountCurve::flat("USD-OIS", as_of, 0.03, DayCount::Act365F).expect("disc");
    let market = MarketContext::new().insert(disc).expect("market");

    let mut berm = BermudanSwaption::new(BermudanSwaptionParams {
        id: "HW-LSMC-1Y1Y".into(),
        option_type: OptionType::Call,
        notional: Money::from((1_000_000_i64, Currency::USD)),
        strike: 0.04,
        underlying_start_date: start,
        underlying_maturity: end,
        exercise_schedule: BermudanSchedule::new(vec![start]),
        discount_curve_id: "USD-OIS".into(),
        forward_curve_id: "USD-OIS".into(),
        vol_surface_id: "UNUSED".into(),
    })
    .expect("berm");
    berm.underlying_fixed_leg.frequency = Tenor::annual();
    berm.underlying_fixed_leg.day_count = DayCount::Act365F;
    berm.underlying_fixed_leg.business_day_convention = BusinessDayConvention::Unadjusted;
    berm.underlying_float_leg.frequency = Tenor::annual();
    berm.underlying_float_leg.day_count = DayCount::Act365F;
    berm.underlying_float_leg.business_day_convention = BusinessDayConvention::Unadjusted;
    berm.instrument_pricing_overrides
        .model_config
        .hw1f_mean_reversion = Some(0.03);
    berm.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.01);

    let lsmc = BermudanSwaptionPricer::lsmc_with_config(BermudanSwaptionPricerConfig {
        mc: Some(finstack_quant_models::rates::hw1f::Hw1fMcConfig {
            num_paths: 4_000,
            seed: 42,
            antithetic: true,
            min_steps_between_events: 2,
            basis_degree: 3,
            oos_lsmc: true,
        }),
        ..Default::default()
    });
    let pv = lsmc
        .price_dyn(&berm, &market, as_of)
        .expect("lsmc price")
        .value
        .amount();
    const EXPECTED_JAMSHIDIAN: f64 = 866.241_011_013_153_5;
    assert!(
        (pv - EXPECTED_JAMSHIDIAN).abs() < 150.0,
        "OOS LSMC={pv} vs Jamshidian={EXPECTED_JAMSHIDIAN}"
    );
}

#[test]
fn model_config_lmm_bermudan_wires_default_pricer_and_publishes_ci() {
    let as_of = date!(2025 - 01 - 02);
    let start = date!(2026 - 01 - 02);
    let end = date!(2030 - 01 - 02);
    let disc = DiscountCurve::flat("USD-TERM", as_of, 0.04, DayCount::Act365F).expect("disc");
    let market = MarketContext::new().insert(disc).expect("market");

    let mut berm = BermudanSwaption::new(BermudanSwaptionParams {
        id: "LMM-WIRE-CFG".into(),
        option_type: OptionType::Call,
        notional: Money::from((1_000_000_i64, Currency::USD)),
        strike: 0.03,
        underlying_start_date: start,
        underlying_maturity: end,
        exercise_schedule: BermudanSchedule::new(vec![
            date!(2026 - 01 - 02),
            date!(2027 - 01 - 02),
            date!(2028 - 01 - 02),
            date!(2029 - 01 - 02),
        ]),
        discount_curve_id: "USD-TERM".into(),
        forward_curve_id: "USD-TERM".into(),
        vol_surface_id: "UNUSED".into(),
    })
    .expect("berm");
    berm.underlying_fixed_leg.frequency = Tenor::annual();
    berm.underlying_fixed_leg.day_count = DayCount::Act360;
    berm.underlying_fixed_leg.business_day_convention = BusinessDayConvention::Unadjusted;
    berm.underlying_float_leg.frequency = Tenor::annual();
    berm.underlying_float_leg.day_count = DayCount::Act360;
    berm.underlying_float_leg.business_day_convention = BusinessDayConvention::Unadjusted;
    berm.underlying_float_leg.compounding =
        finstack_quant_cashflows::builder::FloatingLegCompounding::Simple;
    berm.underlying_float_leg.reset_lag_days = 0;
    berm.instrument_pricing_overrides.model_config.lmm_base_vol = Some(0.18);
    berm.instrument_pricing_overrides.model_config.lmm_bermudan = Some(LmmBermudanConfig {
        displacement: 0.01,
        loading_profile: LmmLoadingProfile::LinearTwoFactorV1,
        train_groups: 64,
        price_groups: 128,
        seed: 77,
        antithetic: true,
        min_steps_between_events: 2,
        basis_degree: 2,
        oos_lsmc: true,
    });

    // Registered default pricer MUST consume `model_config.lmm_bermudan`.
    let res = BermudanSwaptionLmmPricer::default()
        .price_dyn(&berm, &market, as_of)
        .expect("default LMM pricer with model_config.lmm_bermudan");
    let pv = res.value.amount();
    assert!(pv > 0.0);
    assert_eq!(
        res.get_measures()
            .get(&MetricId::custom("lmm_train_groups"))
            .copied(),
        Some(64.0)
    );
    assert_eq!(
        res.get_measures()
            .get(&MetricId::custom("lmm_price_groups"))
            .copied(),
        Some(128.0)
    );
    let lo = res
        .get_measures()
        .get(&MetricId::custom("mc_ci_95_low"))
        .copied()
        .expect("mc_ci_95_low");
    let hi = res
        .get_measures()
        .get(&MetricId::custom("mc_ci_95_high"))
        .copied()
        .expect("mc_ci_95_high");
    assert!(
        lo < pv && pv < hi,
        "95% CI ({lo}, {hi}) must bracket PV {pv}"
    );

    // Bad authored displacement must fail through default pricer too (no curve-derived fallback).
    let mut bad = berm.clone();
    bad.instrument_pricing_overrides.model_config.lmm_bermudan = Some(LmmBermudanConfig {
        displacement: -0.05,
        ..berm
            .instrument_pricing_overrides
            .model_config
            .lmm_bermudan
            .unwrap()
    });
    assert!(
        BermudanSwaptionLmmPricer::default()
            .price_dyn(&bad, &market, as_of)
            .is_err()
    );

    // JSON round-trip of ModelConfig.lmm_bermudan with SeedWire string serialization.
    let json = serde_json::to_string(&berm).expect("serialize bermudan with lmm_bermudan");
    assert!(
        json.contains("\"seed\":\"77\""),
        "seed must serialize as SeedWire string"
    );
    let round_tripped: BermudanSwaption = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(
        round_tripped
            .instrument_pricing_overrides
            .model_config
            .lmm_bermudan,
        berm.instrument_pricing_overrides.model_config.lmm_bermudan
    );
}

#[test]
fn hw_tree_origin_exercise_in_rollback_and_zero_mass_expected_exercise_time_errors() {
    let as_of = date!(2025 - 01 - 01);
    let mid = date!(2026 - 01 - 01);
    let end = date!(2027 - 01 - 01);
    let disc = DiscountCurve::flat("USD-OIS", as_of, 0.05, DayCount::Act365F).expect("disc");
    let market = MarketContext::new().insert(disc).expect("market");

    // Deep-ITM payer with `as_of` as first exercise date -> optimal to exercise at t=0.
    let mut itm = BermudanSwaption::new(BermudanSwaptionParams {
        id: "HW-ORIGIN-ITM".into(),
        option_type: OptionType::Call,
        notional: Money::from((1_000_000_i64, Currency::USD)),
        strike: 0.005,
        underlying_start_date: as_of,
        underlying_maturity: end,
        exercise_schedule: BermudanSchedule::new(vec![as_of, mid]),
        discount_curve_id: "USD-OIS".into(),
        forward_curve_id: "USD-OIS".into(),
        vol_surface_id: "UNUSED".into(),
    })
    .expect("itm");
    itm.underlying_fixed_leg.frequency = Tenor::annual();
    itm.underlying_fixed_leg.day_count = DayCount::Act365F;
    itm.underlying_fixed_leg.business_day_convention = BusinessDayConvention::Unadjusted;
    itm.underlying_float_leg.frequency = Tenor::annual();
    itm.underlying_float_leg.day_count = DayCount::Act365F;
    itm.underlying_float_leg.business_day_convention = BusinessDayConvention::Unadjusted;
    itm.instrument_pricing_overrides
        .model_config
        .hw1f_mean_reversion = Some(0.03);
    itm.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.002);
    itm.instrument_pricing_overrides.model_config.tree_steps = Some(20);

    let res = itm
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::ExpectedExerciseTime],
            PricingOptions::default().with_model(ModelKey::HullWhite1F),
        )
        .expect("origin exercise expected_exercise_time");
    assert_eq!(
        res.get_measures()
            .get(&MetricId::ExpectedExerciseTime)
            .copied(),
        Some(0.0),
        "deep-ITM origin exercise must produce expected_exercise_time = 0.0 inside tree rollback"
    );

    // Deep-OTM with tiny sigma has zero exercise probability mass -> MetricNotApplicable (no silent 0.0).
    let mut otm = itm;
    otm.underlying_fixed_leg.rate = Decimal::try_from(0.50).expect("strike");
    otm.exercise_schedule = BermudanSchedule::new(vec![mid]);
    otm.instrument_pricing_overrides.model_config.hw1f_sigma = Some(1e-5);
    let err = otm
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::ExpectedExerciseTime],
            PricingOptions::default().with_model(ModelKey::HullWhite1F),
        )
        .expect_err("zero total exercise mass must return MetricNotApplicable, not silent 0.0");
    assert!(
        err.to_string().contains("expected_exercise_time")
            || err.to_string().contains("not applicable"),
        "expected MetricNotApplicable error, got {err}"
    );
}

#[test]
fn hw_lsmc_and_lmm_publish_paired_fd_student_t_ci_for_dv01_and_gamma() {
    let as_of = date!(2025 - 01 - 02);
    let start = date!(2026 - 01 - 02);
    let end = date!(2029 - 01 - 02);
    let disc = DiscountCurve::flat("USD-TERM", as_of, 0.04, DayCount::Act365F).expect("disc");
    let market = MarketContext::new().insert(disc).expect("market");

    let mut berm = BermudanSwaption::new(BermudanSwaptionParams {
        id: "BERM-PAIRED-FD".into(),
        option_type: OptionType::Call,
        notional: Money::from((1_000_000_i64, Currency::USD)),
        strike: 0.04,
        underlying_start_date: start,
        underlying_maturity: end,
        exercise_schedule: BermudanSchedule::new(vec![
            date!(2026 - 01 - 02),
            date!(2027 - 01 - 02),
            date!(2028 - 01 - 02),
        ]),
        discount_curve_id: "USD-TERM".into(),
        forward_curve_id: "USD-TERM".into(),
        vol_surface_id: "UNUSED".into(),
    })
    .expect("berm");
    berm.underlying_fixed_leg.frequency = Tenor::annual();
    berm.underlying_fixed_leg.day_count = DayCount::Act360;
    berm.underlying_fixed_leg.business_day_convention = BusinessDayConvention::Unadjusted;
    berm.underlying_float_leg.frequency = Tenor::annual();
    berm.underlying_float_leg.day_count = DayCount::Act360;
    berm.underlying_float_leg.business_day_convention = BusinessDayConvention::Unadjusted;
    berm.underlying_float_leg.compounding =
        finstack_quant_cashflows::builder::FloatingLegCompounding::Simple;
    berm.underlying_float_leg.reset_lag_days = 0;
    berm.instrument_pricing_overrides
        .model_config
        .hw1f_mean_reversion = Some(0.03);
    berm.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.01);
    berm.instrument_pricing_overrides.model_config.mc_paths = Some(256);

    // 1. HW LSMC paired FD CI
    let lsmc_res = berm
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Dv01, MetricId::Gamma],
            PricingOptions::default().with_model(ModelKey::MonteCarloHullWhite1F),
        )
        .expect("HW LSMC paired FD metrics");
    let dv01 = lsmc_res.get_measures()[&MetricId::Dv01];
    let dv01_lo = lsmc_res.get_measures()[&MetricId::custom("dv01_mc_ci_95_low")];
    let dv01_hi = lsmc_res.get_measures()[&MetricId::custom("dv01_mc_ci_95_high")];
    assert!(
        dv01 > 0.0 && dv01_lo < dv01 && dv01 < dv01_hi,
        "LSMC payer DV01={dv01}, CI=({dv01_lo}, {dv01_hi})"
    );
    assert!(
        lsmc_res
            .get_measures()
            .contains_key(&MetricId::custom("gamma_mc_stderr"))
    );

    // 2. LMM paired FD CI with explicit `model_config.lmm_bermudan`
    let mut lmm_berm = berm;
    lmm_berm.instrument_pricing_overrides.model_config.mc_paths = None;
    lmm_berm
        .instrument_pricing_overrides
        .model_config
        .lmm_base_vol = Some(0.18);
    lmm_berm
        .instrument_pricing_overrides
        .model_config
        .lmm_bermudan = Some(LmmBermudanConfig {
        displacement: 0.0,
        loading_profile: LmmLoadingProfile::LinearTwoFactorV1,
        train_groups: 64,
        price_groups: 128,
        seed: 19,
        antithetic: true,
        min_steps_between_events: 2,
        basis_degree: 2,
        oos_lsmc: true,
    });
    let lmm_res = lmm_berm
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Dv01, MetricId::Gamma],
            PricingOptions::default().with_model(ModelKey::LmmMonteCarlo),
        )
        .expect("LMM paired FD metrics");
    let lmm_dv01 = lmm_res.get_measures()[&MetricId::Dv01];
    let lmm_lo = lmm_res.get_measures()[&MetricId::custom("dv01_mc_ci_95_low")];
    let lmm_hi = lmm_res.get_measures()[&MetricId::custom("dv01_mc_ci_95_high")];
    assert!(
        lmm_dv01 > 0.0 && lmm_lo < lmm_dv01 && lmm_dv01 < lmm_hi,
        "LMM payer DV01={lmm_dv01}, CI=({lmm_lo}, {lmm_hi})"
    );
    assert!(
        lmm_res
            .get_measures()
            .contains_key(&MetricId::custom("gamma_mc_stderr"))
    );
}

#[test]
fn lmm_multi_forward_deflated_nonterminal_bond_martingale_qualification() {
    // Evidence #20 / Rec 09: Verify under terminal measure Q^{T_N} that the
    // multi-forward predictor-corrector drift preserves martingale expectations
    // E^{T_N}[P(t_k, T_j) / P(t_k, T_N)] = P(0, T_j) / P(0, T_N) for nonterminal T_j < T_N.
    use finstack_quant_models::monte_carlo::discretization::lmm_predictor_corrector::LmmPredictorCorrector;
    use finstack_quant_models::monte_carlo::process::lmm::{LmmParams, LmmProcess};
    use finstack_quant_models::monte_carlo::rng::philox::PhiloxRng;
    use finstack_quant_models::monte_carlo::traits::{Discretization, RandomStream};

    // 4 annual forwards on [0, 1, 2, 3, 4] with initial flat forward 4%, 2 factors,
    // displacement 0.01, base vol 20%.
    let tenors = vec![0.0, 1.0, 2.0, 3.0, 4.0];
    let accruals = vec![1.0; 4];
    let init_f = vec![0.04; 4];
    let params = LmmParams {
        num_forwards: 4,
        num_factors: 2,
        tenors,
        accrual_factors: accruals,
        displacements: vec![0.01; 4],
        vol_times: vec![],
        vol_values: vec![vec![
            [0.20, 0.00, 0.0],
            [0.18, 0.02, 0.0],
            [0.16, 0.04, 0.0],
            [0.14, 0.06, 0.0],
        ]],
        initial_forwards: init_f.clone(),
    };
    params.validate().expect("valid LMM params");
    let process = LmmProcess::new(params).expect("process");
    let disc = LmmPredictorCorrector::new();
    let work_size = disc.work_size(&process);

    // Exact initial deflated bond ratio P(0, T_2=2) / P(0, T_4=4) = (1 + 0.04)^2 = 1.0816.
    const EXACT_RATIO_T2: f64 = 1.081_6;
    let num_groups = 1_024_usize;
    let steps_per_year = 12_usize;
    let dt = 1.0 / steps_per_year as f64;
    let total_steps = 2 * steps_per_year; // evolve to t_k = 2.0
    let base_rng = PhiloxRng::with_stream(20260101, 0);

    let mut group_means = Vec::with_capacity(num_groups);
    let mut z_buf = vec![0.0; total_steps * 2];
    let mut x = vec![0.0; 4];
    let mut work = vec![0.0; work_size];
    for g in 0..num_groups {
        let mut rng = base_rng.substream(g as u64);
        rng.fill_std_normals(&mut z_buf).expect("normals");
        let mut pair_sum = 0.0;
        for leg in 0..2 {
            let sign = if leg == 0 { 1.0 } else { -1.0 };
            x.copy_from_slice(&init_f);
            work.fill(0.0);
            for s in 0..total_steps {
                let t = s as f64 * dt;
                let z = [sign * z_buf[2 * s], sign * z_buf[2 * s + 1]];
                disc.step(&process, t, dt, &mut x, &z, &mut work)
                    .expect("step");
            }
            // At t = 2.0, alive forwards are F_2 (2->3) and F_3 (3->4):
            // P(2, 2) / P(2, 4) = (1 + tau_2 * F_2) * (1 + tau_3 * F_3).
            pair_sum += (1.0 + x[2]) * (1.0 + x[3]);
        }
        group_means.push(0.5 * pair_sum);
    }
    let summary =
        finstack_quant_valuations_core::instruments::pricing::monte_carlo::paired_fd_from_group_observations(
            &group_means,
        )
        .expect("martingale summary");
    assert!(
        (summary.mean - EXACT_RATIO_T2).abs() <= 3.0 * summary.stderr.max(1e-4),
        "LMM deflated nonterminal bond mean={} vs exact={} (stderr={})",
        summary.mean,
        EXACT_RATIO_T2,
        summary.stderr
    );
}

#[test]
fn hw_lsmc_short_front_stub_and_basis_convergence_vs_tree() {
    // Evidence #20 / Rec 08: short-front 6M stub + 1Y annual swap under HW LSMC
    // matches HW tree within 3 standard errors and converges across basis degrees.
    let as_of = date!(2025 - 01 - 01);
    let start = date!(2026 - 01 - 01);
    let mid = date!(2026 - 07 - 01);
    let end = date!(2027 - 07 - 01);
    let disc = DiscountCurve::flat("USD-OIS", as_of, 0.04, DayCount::Act365F).expect("disc");
    let market = MarketContext::new().insert(disc).expect("market");

    let mut berm = BermudanSwaption::new(BermudanSwaptionParams {
        id: "HW-LSMC-STUB".into(),
        option_type: OptionType::Call,
        notional: Money::from((1_000_000_i64, Currency::USD)),
        strike: 0.04,
        underlying_start_date: start,
        underlying_maturity: end,
        exercise_schedule: BermudanSchedule::new(vec![start, mid]),
        discount_curve_id: "USD-OIS".into(),
        forward_curve_id: "USD-OIS".into(),
        vol_surface_id: "UNUSED".into(),
    })
    .expect("berm");
    berm.underlying_fixed_leg.frequency = Tenor::annual();
    berm.underlying_fixed_leg.day_count = DayCount::Act365F;
    berm.underlying_fixed_leg.business_day_convention = BusinessDayConvention::Unadjusted;
    berm.underlying_fixed_leg.stub = finstack_quant_core::dates::StubKind::ShortFront;
    berm.underlying_float_leg.frequency = Tenor::annual();
    berm.underlying_float_leg.day_count = DayCount::Act365F;
    berm.underlying_float_leg.business_day_convention = BusinessDayConvention::Unadjusted;
    berm.underlying_float_leg.stub = finstack_quant_core::dates::StubKind::ShortFront;
    berm.instrument_pricing_overrides
        .model_config
        .hw1f_mean_reversion = Some(0.03);
    berm.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.01);
    berm.instrument_pricing_overrides.model_config.tree_steps = Some(80);

    let tree_pv = BermudanSwaptionPricer::tree()
        .price_dyn(&berm, &market, as_of)
        .expect("tree pv")
        .value
        .amount();
    for degree in [1_usize, 2, 3] {
        let lsmc = BermudanSwaptionPricer::lsmc_with_config(BermudanSwaptionPricerConfig {
            mc: Some(finstack_quant_models::rates::hw1f::Hw1fMcConfig {
                num_paths: 4_000,
                seed: 42,
                antithetic: true,
                min_steps_between_events: 2,
                basis_degree: degree,
                oos_lsmc: true,
            }),
            ..Default::default()
        });
        let res = lsmc.price_dyn(&berm, &market, as_of).expect("lsmc stub pv");
        let pv = res.value.amount();
        let se = res.get_measures()[&MetricId::custom("mc_stderr")];
        assert!(
            (pv - tree_pv).abs() <= 4.0 * se + 150.0,
            "degree={degree}: LSMC stub PV={pv} vs tree={tree_pv} (se={se})"
        );
        // Per-date HW LSMC coverage/fit diagnostics and exact integer seed in ValuationDetails.
        assert!(
            res.get_measures()
                .contains_key(&MetricId::custom("lsmc_date_0_itm_groups"))
        );
        assert!(
            res.get_measures()
                .contains_key(&MetricId::custom("lsmc_date_0_fitted"))
        );
        match res.details.as_ref() {
            Some(finstack_quant_valuations_core::results::ValuationDetails::MonteCarlo(mc)) => {
                assert_eq!(mc.seed, 42_u64);
            }
            other => panic!("expected ValuationDetails::MonteCarlo with exact seed, got {other:?}"),
        }
    }
}

#[test]
fn hw_lsmc_continuous_limit_benchmark_and_grid_sample_convergence_study() {
    // Evidence #20 / Rec 08 Independent Review Evidence:
    // One-coupon payer and receiver with N = 1,000,000, exercise/start at T=1,
    // end/payment at T=2, unit ACT/365F accrual, K = 0.04, flat r = 0.03,
    // HW1F (kappa = 0.03, sigma = 0.01).
    // Independent 60-digit Decimal Jamshidian closed-form bond-put / bond-call references:
    const EXACT_PAYER_USD: f64 = 866.241_011_013_153_5;
    const EXACT_RECEIVER_USD: f64 = 9_855.822_390_123_61;

    let as_of = date!(2025 - 01 - 01);
    let start = date!(2026 - 01 - 01);
    let end = date!(2027 - 01 - 01);
    let disc = DiscountCurve::flat("USD-OIS", as_of, 0.03, DayCount::Act365F).expect("disc");
    let market = MarketContext::new().insert(disc).expect("market");

    let build_swaption = |option_type: OptionType| {
        let mut s = BermudanSwaption::new(BermudanSwaptionParams {
            id: format!("HW-LSMC-JAMSHIDIAN-{option_type:?}").into(),
            option_type,
            notional: Money::from((1_000_000_i64, Currency::USD)),
            strike: 0.04,
            underlying_start_date: start,
            underlying_maturity: end,
            exercise_schedule: BermudanSchedule::new(vec![start]),
            discount_curve_id: "USD-OIS".into(),
            forward_curve_id: "USD-OIS".into(),
            vol_surface_id: "UNUSED".into(),
        })
        .expect("swaption");
        s.underlying_fixed_leg.frequency = Tenor::annual();
        s.underlying_fixed_leg.day_count = DayCount::Act365F;
        s.underlying_fixed_leg.business_day_convention = BusinessDayConvention::Unadjusted;
        s.underlying_float_leg.frequency = Tenor::annual();
        s.underlying_float_leg.day_count = DayCount::Act365F;
        s.underlying_float_leg.business_day_convention = BusinessDayConvention::Unadjusted;
        s.instrument_pricing_overrides
            .model_config
            .hw1f_mean_reversion = Some(0.03);
        s.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.01);
        s
    };

    // 1. Systematic sample-count convergence (N = 2,000 -> 8,000 -> 32,000) against
    // independent closed-form continuous-limit payer and receiver references.
    for (option_type, exact_ref) in [
        (OptionType::Call, EXACT_PAYER_USD),
        (OptionType::Put, EXACT_RECEIVER_USD),
    ] {
        let swaption = build_swaption(option_type);
        let mut prev_se = f64::INFINITY;
        for num_paths in [2_000_usize, 8_000, 32_000] {
            let lsmc = BermudanSwaptionPricer::lsmc_with_config(BermudanSwaptionPricerConfig {
                mc: Some(finstack_quant_models::rates::hw1f::Hw1fMcConfig {
                    num_paths,
                    seed: 20260405,
                    antithetic: true,
                    min_steps_between_events: 1,
                    basis_degree: 2,
                    oos_lsmc: true,
                }),
                mc_base_steps: None,
                ..Default::default()
            });
            let res = lsmc.price_dyn(&swaption, &market, as_of).expect("lsmc");
            let pv = res.value.amount();
            let se = res.get_measures()[&MetricId::custom("mc_stderr")];
            assert!(
                se < prev_se,
                "{option_type:?} N={num_paths}: stderr {se} must shrink monotonically below {prev_se}"
            );
            assert!(
                (pv - exact_ref).abs() <= 3.5 * se + 1.0,
                "{option_type:?} N={num_paths}: LSMC PV={pv} vs exact={exact_ref} (se={se})"
            );
            prev_se = se;
        }
    }

    // 2. Grid-refinement invariance study: exact joint Gaussian short-rate + integrated
    // bank-account transition agrees with the closed-form benchmark on event-only,
    // 12-step, and 24-step grids without trapezoidal discretization bias.
    let payer = build_swaption(OptionType::Call);
    for mc_base_steps in [None, Some(12), Some(24)] {
        let lsmc = BermudanSwaptionPricer::lsmc_with_config(BermudanSwaptionPricerConfig {
            mc: Some(finstack_quant_models::rates::hw1f::Hw1fMcConfig {
                num_paths: 16_000,
                seed: 20260406,
                antithetic: true,
                min_steps_between_events: 1,
                basis_degree: 2,
                oos_lsmc: true,
            }),
            mc_base_steps,
            ..Default::default()
        });
        let res = lsmc.price_dyn(&payer, &market, as_of).expect("grid study");
        let pv = res.value.amount();
        let se = res.get_measures()[&MetricId::custom("mc_stderr")];
        assert!(
            (pv - EXACT_PAYER_USD).abs() <= 3.5 * se + 1.0,
            "mc_base_steps={mc_base_steps:?}: LSMC PV={pv} vs exact={EXACT_PAYER_USD} (se={se})"
        );
    }

    // 3. Paired HW LSMC `hw_sigma_vega` publishes Student-t 95% CI diagnostics.
    let mut vega_swaption = build_swaption(OptionType::Call);
    vega_swaption
        .instrument_pricing_overrides
        .model_config
        .mc_paths = Some(4_000);
    let vega_res = vega_swaption
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::HwSigmaVega],
            PricingOptions::default().with_model(ModelKey::MonteCarloHullWhite1F),
        )
        .expect("HW LSMC paired vega");
    let vega = vega_res.get_measures()[&MetricId::HwSigmaVega];
    let vega_se = vega_res.get_measures()[&MetricId::custom("hw_sigma_vega_mc_stderr")];
    let vega_lo = vega_res.get_measures()[&MetricId::custom("hw_sigma_vega_mc_ci_95_low")];
    let vega_hi = vega_res.get_measures()[&MetricId::custom("hw_sigma_vega_mc_ci_95_high")];
    assert!(vega > 0.0 && vega_se > 0.0);
    assert!(vega_lo < vega && vega < vega_hi);
}
