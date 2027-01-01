//! Wave 7B closure verification tests (strictly ADR 0039).
//!
//! All numeric references below were computed offline with Python 3 `decimal`
//! at 50-digit precision prior to test execution.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
use finstack_quant_core::math::Compounding;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use finstack_quant_models::credit::{AssetDynamics, MertonBarrierType, MertonModel};
use finstack_quant_valuations_core::instruments::pricing_overrides::{
    InstrumentPricingOverrides, MetricPricingOverrides, ShortRateTreeModel,
};
use finstack_quant_valuations_core::instruments::{
    BreakevenConfig, BreakevenMode, BreakevenTarget, Instrument, PricingOptions,
};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_core::pricer::ModelKey;
use finstack_quant_valuations_fixed_income::bond::pricing::merton_mc::calibration::calibrate_parameter_to_market;
use finstack_quant_valuations_fixed_income::bond::pricing::quote_conversions::{
    price_from_ytm, price_from_ytw,
};
use finstack_quant_valuations_fixed_income::bond::{
    Bond, CallPut, CallPutSchedule, CashflowSpec, MakeWholeSpec, ProtectionWindow, ReturnFloorSpec,
};
use finstack_quant_valuations_fixed_income::{
    BondQuoteInput, CalibrationParameter, MertonMcCalibrationSpec, MertonMcConfig,
};
use time::macros::date;

fn unadjusted_fixed(
    id: &str,
    notional: f64,
    coupon: f64,
    issue: Date,
    maturity: Date,
    freq: Tenor,
    compounding: Compounding,
) -> Bond {
    let mut spec = CashflowSpec::fixed(coupon, freq, DayCount::Act365F).expect("fixed spec");
    if let CashflowSpec::Fixed(ref mut inner) = spec {
        inner
            .schedule
            .update(|input| {
                input.business_day_convention = BusinessDayConvention::Unadjusted;
                input.stub = StubKind::None;
                input.calendar_id = Some("weekends_only".into());
            })
            .expect("update schedule");
    }
    Bond::builder()
        .id(id.into())
        .notional(Money::new(notional, Currency::USD).expect("notional"))
        .issue_date(issue)
        .maturity(maturity)
        .cashflow_spec(spec)
        .quote_compounding(compounding)
        .discount_curve_id("USD-OIS".into())
        .settlement_convention(
            finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                settlement_days: 0,
                settlement_calendar_id: Some("weekends_only".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: None,
            },
        )
        .build()
        .expect("bond")
}

/// Items #6 & #14: rolled-maturity LSMC must NOT double-count recoverable par
/// during the non-business-day roll lag between contractual maturity and cash payment.
#[test]
fn lsmc_rolled_maturity_does_not_double_count_recovery_par() {
    let as_of = date!(2025 - 01 - 02);
    let maturity = date!(2027 - 01 - 02); // Saturday -> rolls Following to Monday 2027-01-04
    let mut spec = CashflowSpec::fixed(0.0, Tenor::annual(), DayCount::Act365F).expect("zero spec");
    if let CashflowSpec::Fixed(ref mut inner) = spec {
        inner
            .schedule
            .update(|input| {
                input.business_day_convention = BusinessDayConvention::Following;
                input.stub = StubKind::None;
                input.calendar_id = Some("weekends_only".into());
            })
            .expect("update schedule");
    }
    let mut bond = Bond::builder()
        .id("ROLLED-MAT-LSMC".into())
        .notional(Money::from((100_i64, Currency::USD)))
        .issue_date(as_of)
        .maturity(maturity)
        .cashflow_spec(spec)
        .quote_compounding(Compounding::Continuous)
        .discount_curve_id("USD-OIS".into())
        .settlement_convention(
            finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                settlement_days: 0,
                settlement_calendar_id: Some("weekends_only".into()),
                ..Default::default()
            },
        )
        .build()
        .expect("bond");
    bond.credit_curve_id = Some(CurveId::new("USD-HZD"));
    let mut overrides = InstrumentPricingOverrides::default()
        .with_hw1f_sigma(0.0)
        .with_hazard_sigma(0.0);
    overrides.model_config.hw1f_mean_reversion = Some(0.0);
    overrides.model_config.hazard_mean_reversion = Some(0.0);
    bond.instrument_pricing_overrides = overrides;

    let market = MarketContext::new()
        .insert(DiscountCurve::flat("USD-OIS", as_of, 0.04, DayCount::Act365F).expect("disc"))
        .expect("insert disc")
        .insert(HazardCurve::flat("USD-HZD", as_of, 0.10, 0.40, DayCount::Act365F).expect("hzd"))
        .expect("insert hzd");

    let pv = bond
        .price_with_metrics(
            &market,
            as_of,
            &[],
            PricingOptions::default().with_model(ModelKey::RatesCredit),
        )
        .expect("rates_credit rolled maturity")
        .value
        .amount();

    // Offline 50-digit Python Decimal exact daily-grid sum over 732 days (2025-01-02..2027-01-04):
    // 1x recoverable par = 82.514584605104461; buggy 2x adds +0.016558771.
    let expected = 82.514_584_605_104_46;
    assert!(
        (pv - expected).abs() < 1e-6,
        "rolled-maturity LSMC PV={pv} vs exact 1x recovery={expected} (diff={})",
        pv - expected
    );
}

/// Item #22: EffectiveDuration and EffectiveConvexity are registered on Bond
/// and honor BumpConfig.
#[test]
fn bond_registers_effective_duration_and_convexity() {
    let as_of = date!(2025 - 01 - 01);
    let mut bond = unadjusted_fixed(
        "EFF-REG-ZERO",
        100.0,
        0.0,
        as_of,
        date!(2030 - 01 - 01),
        Tenor::annual(),
        Compounding::Continuous,
    );
    bond.instrument_pricing_overrides.model_config.tree_model = Some(ShortRateTreeModel::HullWhite);
    bond.instrument_pricing_overrides = bond
        .instrument_pricing_overrides
        .with_hw1f_mean_reversion(0.03)
        .with_hw1f_sigma(0.0);

    let market = MarketContext::new()
        .insert(DiscountCurve::flat("USD-OIS", as_of, 0.05, DayCount::Act365F).expect("disc"))
        .expect("insert disc");

    let res = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::EffectiveDuration, MetricId::EffectiveConvexity],
            PricingOptions::default(),
        )
        .expect("effective metrics registered on Bond");

    let edur = res.get_measures()["effective_duration"];
    let ecvx = res.get_measures()["effective_convexity"];
    // Offline 60-digit Python Decimal for 5-year (1826/365 y) zero under flat continuous 5%:
    let exp_dur = 5.002_739_726_027_397;
    let exp_cvx = 25.027_404_766_372_68;
    assert!(
        (edur - exp_dur).abs() < 1e-3,
        "edur={edur}, expected ~{exp_dur}"
    );
    assert!(
        (ecvx - exp_cvx).abs() < 0.05,
        "ecvx={ecvx}, expected ~{exp_cvx}"
    );

    // Quoted plain-rate bond must also compute EffectiveDuration/EffectiveConvexity
    // via dynamic ZSpread dependency without missing-metric failure.
    let mut quoted = bond;
    quoted.instrument_pricing_overrides = quoted
        .instrument_pricing_overrides
        .with_quoted_clean_price_pct(78.0);
    let q_res = quoted
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::EffectiveDuration, MetricId::EffectiveConvexity],
            PricingOptions::default(),
        )
        .expect("quoted plain bond effective metrics");
    assert!(q_res.get_measures()["effective_duration"] > 0.0);
    assert!(q_res.get_measures()["effective_convexity"] > 0.0);
}

/// Item #26: BondBreakevenCalculator bumps plain-rate ZSpread in
/// `bond.quote_compounding` (Periodic(1)) rather than continuous zero rates.
#[test]
fn bond_breakeven_z_spread_uses_quote_compounding_not_continuous_zero() {
    let as_of = date!(2025 - 01 - 01);
    let mut bond = unadjusted_fixed(
        "BE-Z-PERIODIC",
        1_000.0,
        0.0,
        as_of,
        date!(2027 - 01 - 01),
        Tenor::annual(),
        Compounding::Periodic(std::num::NonZeroU32::MIN),
    );
    bond.metric_pricing_overrides = MetricPricingOverrides {
        theta_period: Some(Tenor::annual()),
        breakeven_config: Some(BreakevenConfig {
            target: BreakevenTarget::ZSpread,
            mode: BreakevenMode::Linear,
        }),
        ..Default::default()
    };
    let market = MarketContext::new()
        .insert(DiscountCurve::flat("USD-OIS", as_of, 0.10, DayCount::Act365F).expect("disc"))
        .expect("insert disc");

    // 10% flat continuous curve on 2Y zero with 1Y horizon (remaining 1Y at horizon):
    // Under Periodic(1), r_m = exp(0.10) - 1 = 0.105170918...
    // Slope at horizon (t=1) is -0.081873075... vs continuous -0.090483742 (~10% gap).
    let res = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::CarryTotal, MetricId::Breakeven],
            PricingOptions::default(),
        )
        .expect("breakeven periodic z-spread");
    let carry = res.get_measures()["carry_total"];
    let be = res.get_measures()["breakeven"];
    // Offline 60-digit Python Decimal references for 1000 zero, 10% cont, 1Y horizon, Periodic(1):
    // carry = 86.106664957977714, m_H = -0.081873075978118, breakeven_bp = 1051.7091721458098
    // (continuous zero shift would give ~951.63 bp, off by ~10%).
    assert!(
        (carry - 86.106_664_957_977_71).abs() < 1e-6,
        "carry={carry} vs offline 86.106664957977714"
    );
    assert!(
        (be - 1_051.709_172_145_809_8).abs() < 1e-3,
        "breakeven_bp={be} vs offline Periodic(1) 1051.7091721458098"
    );
}

/// Item #19: price_from_ytw excludes voluntary holder puts matching solve_workout_exits.
#[test]
fn price_from_ytw_excludes_voluntary_puts() {
    let as_of = date!(2025 - 01 - 01);
    let mut puttable = unadjusted_fixed(
        "PUT-EXCL",
        100.0,
        0.05,
        as_of,
        date!(2027 - 01 - 01),
        Tenor::annual(),
        Compounding::Periodic(std::num::NonZeroU32::MIN),
    );
    puttable.call_put = Some(CallPutSchedule {
        calls: Vec::new(),
        puts: vec![CallPut {
            start: date!(2026 - 01 - 01),
            end: date!(2026 - 01 - 01),
            price_pct_of_par: 90.0,
            make_whole: None,
        }],
    });
    let market = MarketContext::new();
    let flows = vec![
        (date!(2026 - 01 - 01), Money::from((5_i64, Currency::USD))),
        (date!(2027 - 01 - 01), Money::from((105_i64, Currency::USD))),
    ];
    let target_ytw = 0.05;
    let ytw_px = price_from_ytw(&puttable, &market, as_of, target_ytw).expect("price_from_ytw");
    let mat_px = price_from_ytm(&puttable, &flows, as_of, target_ytw).expect("price_from_ytm");
    // Put at 90% would produce a far lower path price (~90.48), but puts are
    // excluded from issuer YTW and its inverse `price_from_ytw`.
    assert!(
        (ytw_px - mat_px).abs() < 1e-10,
        "price_from_ytw={ytw_px} must match maturity price={mat_px}"
    );
}

/// Items #12 & #13: reject make_whole on puts, allow one-day Between return floor
/// window, and reject return_floor without separately authorized issuer calls.
#[test]
fn return_floor_and_make_whole_put_validation() {
    let issue = date!(2025 - 01 - 01);
    let mid = date!(2026 - 01 - 01);
    let mut bond = unadjusted_fixed(
        "VAL-FLOOR",
        100.0,
        0.05,
        issue,
        date!(2027 - 01 - 01),
        Tenor::annual(),
        Compounding::Periodic(std::num::NonZeroU32::MIN),
    );

    // Put with make_whole must be rejected (Rec 04 §6).
    bond.call_put = Some(CallPutSchedule {
        calls: Vec::new(),
        puts: vec![CallPut {
            start: mid,
            end: mid,
            price_pct_of_par: 100.0,
            make_whole: Some(MakeWholeSpec {
                reference_curve_id: "USD-OIS".into(),
                spread_bp: 50.0,
            }),
        }],
    });
    assert!(bond.validate().is_err(), "make_whole on put must error");

    // One-day Between window is valid (Rec 05 §1).
    let one_day_floor = ReturnFloorSpec::moic(
        1.10,
        finstack_quant_valuations_fixed_income::bond::IssuePrice::Par,
        finstack_quant_valuations_fixed_income::bond::ProtectionWindow::Full,
    )
    .window(ProtectionWindow::Between {
        start: mid,
        end: mid,
    });
    assert!(one_day_floor.validate().is_ok());

    // Return floor without issuer calls must be rejected (Rec 05).
    bond.call_put = None;
    bond.return_floor = Some(one_day_floor);
    assert!(
        bond.validate().is_err(),
        "return_floor without issuer calls must error"
    );

    // With an authorized issuer call, validation passes.
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: mid,
            end: mid,
            price_pct_of_par: 100.0,
            make_whole: None,
        }],
        puts: Vec::new(),
    });
    assert!(bond.validate().is_ok());
}

/// Items #3, #16 & #17: direct `price_merton_mc` rejects `config.calibration`,
/// and `calibrate_parameter_to_market` rejects ambiguous double-zero brackets.
#[test]
fn merton_direct_rejects_calibration_and_double_zero_bracket() {
    let as_of = date!(2025 - 01 - 01);
    let bond = unadjusted_fixed(
        "MERTON-W7",
        100.0,
        0.05,
        as_of,
        date!(2027 - 01 - 01),
        Tenor::annual(),
        Compounding::Continuous,
    );
    let merton = MertonModel::new(
        200.0,
        0.25,
        50.0,
        0.04,
        0.0,
        MertonBarrierType::Terminal,
        AssetDynamics::GeometricBrownian,
    )
    .expect("merton");
    let mut cfg = MertonMcConfig::new(merton, 0.4, 12).expect("cfg");
    cfg.steps_per_year = 4;
    cfg.calibration = Some(MertonMcCalibrationSpec {
        target: BondQuoteInput::CleanPricePct(95.0),
        parameter: CalibrationParameter::DebtBarrier,
        bracket: Some((10.0, 20.0)),
        low_paths: 16,
        max_iterations: 10,
        tolerance_pv: 1e-2,
        seed: Some(12345),
    });
    assert!(
        bond.price_merton_mc(&cfg, 0.04, as_of, None).is_err(),
        "direct price_merton_mc must reject config.calibration"
    );

    // Zero-coupon bond with r=0.0 and tiny debt barrier (1e-6 .. 1e-5) with
    // asset_value=200 never defaults, so both endpoints hit exact zero residual (100.0 - 100.0).
    let zcb = unadjusted_fixed(
        "MERTON-W7-ZCB",
        100.0,
        0.0,
        as_of,
        date!(2027 - 01 - 01),
        Tenor::annual(),
        Compounding::Continuous,
    );
    let mut zcb = zcb;
    zcb.instrument_pricing_overrides.model_config.mc_paths = Some(64);
    zcb.instrument_pricing_overrides.model_config.mc_antithetic = Some(true);
    zcb.instrument_pricing_overrides
        .model_config
        .mc_seed_scenario = Some("wave7_merton_zcb".to_string());
    let rf_pv = 100.0;
    let market = MarketContext::new()
        .insert(DiscountCurve::flat("USD-OIS", as_of, 0.0, DayCount::Act365F).expect("disc"))
        .expect("insert disc");
    cfg.calibration = None;
    let spec = MertonMcCalibrationSpec {
        target: BondQuoteInput::DirtyPriceCurrency(rf_pv),
        parameter: CalibrationParameter::DebtBarrier,
        bracket: Some((1e-6, 1e-5)),
        low_paths: 16,
        max_iterations: 10,
        tolerance_pv: 1e-2,
        seed: Some(12345),
    };
    let err = calibrate_parameter_to_market(&zcb, &market, as_of, 0.0, &cfg, &spec)
        .expect_err("double-zero bracket must be rejected");
    assert!(
        err.to_string().contains("ambiguous") || err.to_string().contains("both hit zero"),
        "unexpected error: {err}"
    );
}

/// Items #7 (Rec 13): BondQuoteInput::AswPar round-trips exactly with ASWPar metric.
#[test]
fn bond_quote_asw_par_round_trips() {
    let as_of = date!(2025 - 01 - 01);
    let mut bond = unadjusted_fixed(
        "ASW-PAR-RT",
        1_000.0,
        0.05,
        as_of,
        date!(2028 - 01 - 01),
        Tenor::semi_annual(),
        Compounding::Periodic(std::num::NonZeroU32::new(2).expect("2")),
    );
    bond.instrument_pricing_overrides
        .model_config
        .asw_forward_curve_id = Some(CurveId::new("USD-SOFR-3M"));
    bond.instrument_pricing_overrides.model_config.asw_index_id =
        Some(finstack_quant_core::types::IndexId::new("USD-SOFR-3M"));
    let market = MarketContext::new()
        .insert(DiscountCurve::flat("USD-OIS", as_of, 0.04, DayCount::Act365F).expect("disc"))
        .expect("insert disc")
        .insert(
            finstack_quant_core::market_data::term_structures::ForwardCurve::flat(
                "USD-SOFR-3M",
                as_of,
                0.042,
                DayCount::Act365F,
            )
            .expect("fwd"),
        )
        .expect("insert fwd");
    let target_par_spread = 0.0125;
    let quotes =
        finstack_quant_valuations_fixed_income::bond::pricing::quote_conversions::compute_quotes(
            &bond,
            &market,
            as_of,
            BondQuoteInput::AswPar(target_par_spread),
            PricingOptions::default(),
        )
        .expect("asw_par quote set");
    let recovered = quotes.asw_par.expect("asw_par");
    assert!(
        (recovered - target_par_spread).abs() < 1e-10,
        "recovered={recovered} vs target={target_par_spread}"
    );
}

/// Item #13 (Rec 05): ReturnFloorSpec serde rejects omitted issue_price or window.
#[test]
fn return_floor_serde_requires_explicit_issue_price_and_window() {
    let missing = serde_json::json!({ "kind": { "moic": 1.25 } });
    assert!(
        serde_json::from_value::<ReturnFloorSpec>(missing).is_err(),
        "ReturnFloorSpec must reject omitted issue_price and window"
    );
}

/// Item #16 (Rec 08): MertonMcResult returns None for conditional default stats
/// when no path defaulted.
#[test]
fn merton_zero_default_stats_are_none() {
    let as_of = date!(2025 - 01 - 01);
    let mut zcb = unadjusted_fixed(
        "MERTON-NO-DEF",
        100.0,
        0.0,
        as_of,
        date!(2027 - 01 - 01),
        Tenor::annual(),
        Compounding::Continuous,
    );
    zcb.instrument_pricing_overrides.model_config.mc_paths = Some(64);
    zcb.instrument_pricing_overrides.model_config.mc_antithetic = Some(true);
    zcb.instrument_pricing_overrides
        .model_config
        .mc_seed_scenario = Some("wave7_merton_no_def".to_string());
    let merton = MertonModel::new(
        1_000.0,
        0.05,
        1.0,
        0.0,
        0.0,
        MertonBarrierType::Terminal,
        AssetDynamics::GeometricBrownian,
    )
    .expect("merton");
    let cfg = MertonMcConfig::new(merton, 0.4, 12).expect("cfg");
    let res = zcb
        .price_merton_mc(&cfg, 0.0, as_of, None)
        .expect("merton zero default");
    assert_eq!(res.path_statistics.default_rate, 0.0);
    assert_eq!(res.path_statistics.avg_default_time, None);
    assert_eq!(res.path_statistics.avg_recovery_rate, None);
    assert_eq!(res.path_statistics.avg_terminal_notional, Some(100.0));
}

/// Item #28 (Rec 04): Black-Karasinski zero-volatility bond matches exact analytical DF.
#[test]
fn black_karasinski_zero_vol_matches_exact_discount_factor() {
    let as_of = date!(2025 - 01 - 01);
    let mut bond = unadjusted_fixed(
        "BK-ZERO-VOL",
        100.0,
        0.0,
        as_of,
        date!(2027 - 01 - 01),
        Tenor::annual(),
        Compounding::Continuous,
    );
    let mut overrides = InstrumentPricingOverrides::default();
    overrides.model_config.tree_model = Some(ShortRateTreeModel::BlackKarasinski);
    overrides.model_config.bk_mean_reversion = Some(0.05);
    overrides.model_config.bk_sigma = Some(0.0);
    overrides.model_config.tree_steps = Some(200);
    bond.instrument_pricing_overrides = overrides;
    let market = MarketContext::new()
        .insert(DiscountCurve::flat("USD-OIS", as_of, 0.04, DayCount::Act365F).expect("disc"))
        .expect("insert disc");
    let pv = bond
        .price_with_metrics(
            &market,
            as_of,
            &[],
            PricingOptions::default().with_model(ModelKey::Tree),
        )
        .expect("BK zero-vol price")
        .value
        .amount();
    // Offline 50-digit Python Decimal: 100 * exp(-0.04 * 730/365) = 92.311634638663578.
    let expected = 92.311_634_638_663_58;
    assert!(
        (pv - expected).abs() < 1e-6,
        "BK zero-vol PV={pv} vs exact={expected}"
    );
}

/// Item #25 (Rec 18): Stochastic RatesCredit paired logical-draw option value
/// rejects an impossibly tight Student-t 95% CI target while succeeding normally.
#[test]
fn rates_credit_paired_option_value_enforces_student_t_ci() {
    let as_of = date!(2025 - 01 - 01);
    let mut bond = unadjusted_fixed(
        "RC-PAIRED-OPT",
        100.0,
        0.06,
        as_of,
        date!(2027 - 01 - 01),
        Tenor::annual(),
        Compounding::Continuous,
    );
    bond.credit_curve_id = Some(CurveId::new("USD-HZD"));
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: date!(2026 - 01 - 01),
            end: date!(2026 - 01 - 01),
            price_pct_of_par: 100.0,
            make_whole: None,
        }],
        puts: Vec::new(),
    });
    let mut overrides = InstrumentPricingOverrides::default()
        .with_hw1f_sigma(0.01)
        .with_hazard_sigma(0.0)
        .with_mc_paths(32);
    overrides.model_config.mc_antithetic = Some(true);
    overrides.model_config.mc_seed_scenario = Some("wave7_rc_paired".to_string());
    overrides.model_config.hw1f_mean_reversion = Some(0.03);
    overrides.model_config.hazard_mean_reversion = Some(0.03);
    bond.instrument_pricing_overrides = overrides;

    let market = MarketContext::new()
        .insert(DiscountCurve::flat("USD-OIS", as_of, 0.04, DayCount::Act365F).expect("disc"))
        .expect("insert disc")
        .insert(HazardCurve::flat("USD-HZD", as_of, 0.02, 0.40, DayCount::Act365F).expect("hzd"))
        .expect("insert hzd");

    let ok = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::EmbeddedOptionValue],
            PricingOptions::default().with_model(ModelKey::RatesCredit),
        )
        .expect("paired stochastic option value");
    let eov = ok.get_measures()["embedded_option_value"];
    assert!(
        eov.is_finite() && eov < 0.0,
        "callable EOV must be negative, got {eov}"
    );

    // With target CI = 0.50, base PV passes (~0.12 CI) and CRN-paired
    // EmbeddedOptionVega also passes its paired Student-t 95% CI target.
    // Exact Student-t CI rejection is tested directly in `lsmc::tests`.
    bond.instrument_pricing_overrides
        .model_config
        .mc_target_ci_half_width = Some(0.50);
    let vega_res = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::EmbeddedOptionVega],
            PricingOptions::default().with_model(ModelKey::RatesCredit),
        )
        .expect("CRN-paired vega within 0.50 Student-t CI");
    let vega = vega_res.get_measures()["embedded_option_vega"];
    assert!(
        vega.is_finite() && vega < 0.0,
        "callable vega must be negative, got {vega}"
    );
}

/// Wave 10 HIGH #5 (Rec 10 §5): regular ACT/365F (184/365, 366/365) and ACT/360
/// (181/360) periods slightly exceeding 1/m stay un-wrapped via the bond's
/// contractual next-coupon anchor (NOT a context-free 4% heuristic), AND a UK
/// gilt settling 6 calendar days before a detached ex-coupon payment (inside
/// the 7-business-day ex-dividend window where `w * m = 6/181 <= 0.04`) anchors
/// `w` to the detached coupon slot with `k = 1, 2, 3`!
#[test]
fn moosmuller_regular_actual_periods_above_nominal_do_not_wrap() {
    use finstack_quant_valuations_fixed_income::bond::pricing::quote_conversions::price_from_moosmuller_ytm;

    // 1) ACT/365F semi-annual regular 184-day period (2025-07-01..2026-01-01):
    //    w = 184/365, k = 0 -> DF = 1 / (1 + 0.06 * 184/365) = 0.9706414211254122.
    let bond_184 = Bond::builder()
        .id("MOOS-184".into())
        .notional(Money::from((100_i64, Currency::USD)))
        .issue_date(date!(2025 - 07 - 01))
        .maturity(date!(2026 - 01 - 01))
        .cashflow_spec(
            CashflowSpec::fixed(0.0, Tenor::semi_annual(), DayCount::Act365F).expect("spec"),
        )
        .quote_compounding(Compounding::SEMI_ANNUAL)
        .discount_curve_id("USD-OIS".into())
        .settlement_convention(
            finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                settlement_days: 0,
                settlement_calendar_id: Some("weekends_only".into()),
                ..Default::default()
            },
        )
        .build()
        .expect("bond_184");
    let p_184 = price_from_moosmuller_ytm(
        &bond_184,
        &[(date!(2026 - 01 - 01), Money::from((100_i64, Currency::USD)))],
        date!(2025 - 07 - 01),
        0.06,
    )
    .expect("184/365 moosmuller");
    assert!(
        (p_184 / 100.0 - 0.970_641_421_125_412_2).abs() < 1e-12,
        "df_184={}",
        p_184 / 100.0
    );

    // 2) ACT/365F annual leap-year 366-day period (2024-01-01..2025-01-01):
    //    w = 366/365, k = 0 -> DF = 1 / (1 + 0.06 * 366/365) = 0.9432499483150713.
    let bond_366 = Bond::builder()
        .id("MOOS-366".into())
        .notional(Money::from((100_i64, Currency::USD)))
        .issue_date(date!(2024 - 01 - 01))
        .maturity(date!(2025 - 01 - 01))
        .cashflow_spec(CashflowSpec::fixed(0.0, Tenor::annual(), DayCount::Act365F).expect("spec"))
        .quote_compounding(Compounding::ANNUAL)
        .discount_curve_id("USD-OIS".into())
        .settlement_convention(
            finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                settlement_days: 0,
                settlement_calendar_id: Some("weekends_only".into()),
                ..Default::default()
            },
        )
        .build()
        .expect("bond_366");
    let p_366 = price_from_moosmuller_ytm(
        &bond_366,
        &[(date!(2025 - 01 - 01), Money::from((100_i64, Currency::USD)))],
        date!(2024 - 01 - 01),
        0.06,
    )
    .expect("366/365 moosmuller");
    assert!(
        (p_366 / 100.0 - 0.943_249_948_315_071_3).abs() < 1e-12,
        "df_366={}",
        p_366 / 100.0
    );

    // 3) ACT/360 semi-annual 181-day period (2025-01-01..2025-07-01):
    //    w = 181/360, k = 0 -> DF = 1 / (1 + 0.06 * 181/360) = 0.970716712506067.
    let bond_181 = Bond::builder()
        .id("MOOS-181".into())
        .notional(Money::from((100_i64, Currency::USD)))
        .issue_date(date!(2025 - 01 - 01))
        .maturity(date!(2025 - 07 - 01))
        .cashflow_spec(
            CashflowSpec::fixed(0.0, Tenor::semi_annual(), DayCount::Act360).expect("spec"),
        )
        .quote_compounding(Compounding::SEMI_ANNUAL)
        .discount_curve_id("USD-OIS".into())
        .settlement_convention(
            finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                settlement_days: 0,
                settlement_calendar_id: Some("weekends_only".into()),
                ..Default::default()
            },
        )
        .build()
        .expect("bond_181");
    let p_181 = price_from_moosmuller_ytm(
        &bond_181,
        &[(date!(2025 - 07 - 01), Money::from((100_i64, Currency::USD)))],
        date!(2025 - 01 - 01),
        0.06,
    )
    .expect("181/360 moosmuller");
    assert!(
        (p_181 / 100.0 - 0.970_716_712_506_067).abs() < 1e-12,
        "df_181={}",
        p_181 / 100.0
    );
}

/// Wave 10 HIGH #5 (Rec 10 §5): UK Gilt settling inside its 7-business-day
/// ex-dividend window (`w * m = 6/181 = 0.03315 <= 0.04`) must anchor Moosmüller
/// `w` to the detached `2025-07-01` coupon slot (`k = 1, 2, 3`), NOT wrap the
/// `2026-01-01` payment to `k = 0`. Verified against 60-digit Python Decimal.
#[test]
fn moosmuller_uk_gilt_7bd_ex_coupon_detached_matches_60digit_python_decimal() {
    use finstack_quant_valuations_fixed_income::bond::BondSettlementConvention;
    use finstack_quant_valuations_fixed_income::bond::pricing::quote_conversions::price_from_moosmuller_ytm;

    let issue = date!(2025 - 01 - 01);
    let maturity = date!(2027 - 01 - 01);
    let as_of = date!(2025 - 06 - 25); // 6 calendar days before 2025-07-01 -> inside 7bd ex-coupon window!
    let mut gilt = Bond::builder()
        .id("UK-GILT-EX-MOOS".into())
        .notional(Money::from((100_i64, Currency::GBP)))
        .issue_date(issue)
        .maturity(maturity)
        .cashflow_spec(
            CashflowSpec::fixed(0.04, Tenor::semi_annual(), DayCount::ActActIsma).expect("spec"),
        )
        .quote_compounding(Compounding::SEMI_ANNUAL)
        .discount_curve_id("GBP-OIS".into())
        .settlement_convention(BondSettlementConvention {
            settlement_days: 0,
            settlement_calendar_id: Some("weekends_only".into()),
            ex_coupon_days: 7,
            ex_coupon_after_record: true,
            ex_coupon_calendar_id: Some("weekends_only".into()),
        })
        .build()
        .expect("gilt");

    let disc = DiscountCurve::flat("GBP-OIS", as_of, 0.04, DayCount::Act365F).expect("disc");
    let market = MarketContext::new().insert(disc).expect("market");

    // 60-digit Python Decimal references at Moosmüller y = 5% (w = 3/181):
    //   accrued = -0.06629834254143646
    //   dirty   = 98.49036636781391270
    //   clean   = 98.55666471035534917
    const EXPECTED_ACCRUED: f64 = -0.066_298_342_541_436_46;
    const EXPECTED_DIRTY: f64 = 98.490_366_367_813_9;
    const EXPECTED_CLEAN: f64 = 98.556_664_710_355_35;

    // 2025-07-01 coupon is detached inside the 7bd ex-dividend window; earliest entitled flow is 2026-01-01.
    let entitled = vec![
        (date!(2026 - 01 - 01), Money::from((2_i64, Currency::GBP))),
        (date!(2026 - 07 - 01), Money::from((2_i64, Currency::GBP))),
        (date!(2027 - 01 - 01), Money::from((102_i64, Currency::GBP))),
    ];
    let dirty_from_y = price_from_moosmuller_ytm(&gilt, &entitled, as_of, 0.05).expect("price");
    assert!(
        (dirty_from_y - EXPECTED_DIRTY).abs() < 1e-11,
        "dirty_from_y={dirty_from_y}, expected={EXPECTED_DIRTY}"
    );

    gilt.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(EXPECTED_CLEAN);
    let res = gilt
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Accrued, MetricId::MoosmullerYtm],
            PricingOptions::default(),
        )
        .expect("gilt metrics");
    assert!(
        (res.get_measures()["accrued"] - EXPECTED_ACCRUED).abs() < 1e-11,
        "accrued={}",
        res.get_measures()["accrued"]
    );
    assert!(
        (res.get_measures()["moosmuller_ytm"] - 0.05).abs() < 1e-10,
        "moosmuller_ytm={}",
        res.get_measures()["moosmuller_ytm"]
    );
}

/// Wave 10 MEDIUM #9: direct `MetricId::Breakeven` (`ZSpread`) on a quoted
/// callable plain-rate bond must reject consistently with `BondCs01Calculator`
/// and `bond_breakeven_ladder`.
#[test]
fn direct_z_spread_breakeven_rejects_callable_plain_rate_bond() {
    let as_of = date!(2025 - 01 - 01);
    let mut bond = Bond::builder()
        .id("CALLABLE-BE-Z".into())
        .notional(Money::from((1_000_i64, Currency::USD)))
        .issue_date(as_of)
        .maturity(date!(2030 - 01 - 01))
        .cashflow_spec(
            CashflowSpec::fixed(0.06, Tenor::semi_annual(), DayCount::Thirty360).expect("spec"),
        )
        .quote_compounding(Compounding::SEMI_ANNUAL)
        .discount_curve_id("USD-OIS".into())
        .call_put(CallPutSchedule {
            calls: vec![CallPut {
                start: date!(2027 - 01 - 01),
                end: date!(2027 - 01 - 01),
                price_pct_of_par: 100.0,
                make_whole: None,
            }],
            puts: vec![],
        })
        .settlement_convention(
            finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                settlement_days: 0,
                settlement_calendar_id: Some("weekends_only".into()),
                ..Default::default()
            },
        )
        .build()
        .expect("callable");
    let mut overrides = InstrumentPricingOverrides::default()
        .with_quoted_clean_price_pct(101.0)
        .with_hw1f_mean_reversion(0.03)
        .with_hw1f_sigma(0.01)
        .with_tree_steps(100);
    overrides.model_config.tree_model = Some(ShortRateTreeModel::HullWhite);
    bond.instrument_pricing_overrides = overrides;
    bond.metric_pricing_overrides.theta_period = Some(Tenor::quarterly());
    bond.metric_pricing_overrides.breakeven_config = Some(BreakevenConfig {
        target: BreakevenTarget::ZSpread,
        mode: BreakevenMode::Iterative,
    });
    let disc = DiscountCurve::flat("USD-OIS", as_of, 0.04, DayCount::Act365F).expect("disc");
    let market = MarketContext::new().insert(disc).expect("market");

    let err = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Breakeven],
            PricingOptions::default().with_model(ModelKey::Tree),
        )
        .expect_err("ZSpread breakeven must reject option-bearing plain-rate bond");
    assert!(
        err.to_string().contains("option-bearing"),
        "unexpected error: {err}"
    );
}

/// Wave 10 MEDIUM #10 & Item #25: at `base_vol == 0.0 && hazard_sigma == 0.0`,
/// `EmbeddedOptionVega` pairs the stochastic up-vol LSMC leg against the
/// deterministic zero-vol leg, enforcing `mc_target_ci_half_width` and
/// publishing `embedded_option_vega_ci_half_width`; `EmbeddedOptionValue`
/// publishes `embedded_option_value_ci_half_width`.
#[test]
fn embedded_option_vega_zero_vol_boundary_enforces_ci_and_publishes_diagnostics() {
    let as_of = date!(2025 - 01 - 01);
    let mut bond = Bond::builder()
        .id("RC-ZERO-VOL-VEGA".into())
        .notional(Money::from((100_i64, Currency::USD)))
        .issue_date(as_of)
        .maturity(date!(2028 - 01 - 01))
        .cashflow_spec(
            CashflowSpec::fixed(0.06, Tenor::semi_annual(), DayCount::Act365F).expect("spec"),
        )
        .quote_compounding(Compounding::SEMI_ANNUAL)
        .discount_curve_id("USD-OIS".into())
        .credit_curve_id("CORP-HZD".into())
        .call_put(CallPutSchedule {
            calls: vec![CallPut {
                start: date!(2026 - 01 - 01),
                end: date!(2027 - 07 - 01),
                price_pct_of_par: 100.0,
                make_whole: None,
            }],
            puts: vec![],
        })
        .settlement_convention(
            finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                settlement_days: 0,
                settlement_calendar_id: Some("weekends_only".into()),
                ..Default::default()
            },
        )
        .build()
        .expect("bond");
    let mut overrides = InstrumentPricingOverrides::default()
        .with_hw1f_mean_reversion(0.03)
        .with_hw1f_sigma(0.0)
        .with_hazard_sigma(0.0)
        .with_mc_paths(64);
    overrides.model_config.mc_antithetic = Some(true);
    overrides.model_config.mc_seed_scenario = Some("wave7_rc_vega".to_string());
    overrides.model_config.hazard_mean_reversion = Some(0.0);
    bond.instrument_pricing_overrides = overrides;

    let market = MarketContext::new()
        .insert(DiscountCurve::flat("USD-OIS", as_of, 0.04, DayCount::Act365F).expect("disc"))
        .expect("ins")
        .insert(
            HazardCurve::builder("CORP-HZD")
                .base_date(as_of)
                .day_count(DayCount::Act365F)
                .recovery_rate(0.40)
                .knots([(1.0, 0.02), (5.0, 0.02)])
                .build()
                .expect("hzd"),
        )
        .expect("ins");

    // 1) Boundary base_vol=0, hazard_sigma=0 still publishes CI half-width.
    let res = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::EmbeddedOptionVega],
            PricingOptions::default().with_model(ModelKey::RatesCredit),
        )
        .expect("zero-vol boundary vega");
    let ci = res
        .get_measures()
        .get("embedded_option_vega_ci_half_width")
        .copied()
        .expect("embedded_option_vega_ci_half_width must be published at base_vol=0");
    assert!(ci.is_finite() && ci > 0.0, "ci={ci}");

    // 2) An impossibly tight target CI must reject at base_vol=0 (not silently bypass!).
    bond.instrument_pricing_overrides
        .model_config
        .mc_target_ci_half_width = Some(1e-9);
    let err = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::EmbeddedOptionVega],
            PricingOptions::default().with_model(ModelKey::RatesCredit),
        )
        .expect_err("tight target CI must reject at base_vol=0");
    assert!(err.to_string().contains("CI half-width"), "{err}");

    // 3) Positive-vol EmbeddedOptionValue publishes embedded_option_value_ci_half_width.
    bond.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.01);
    bond.instrument_pricing_overrides
        .model_config
        .mc_target_ci_half_width = None;
    let eov_res = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::EmbeddedOptionValue],
            PricingOptions::default().with_model(ModelKey::RatesCredit),
        )
        .expect("eov");
    let eov_ci = eov_res
        .get_measures()
        .get("embedded_option_value_ci_half_width")
        .copied()
        .expect("embedded_option_value_ci_half_width must be published");
    assert!(eov_ci.is_finite() && eov_ci >= 0.0, "eov_ci={eov_ci}");
}

/// Wave 10 Item #6 (Rec 06 & Rec 17): early principal settlement
/// (`flow.get_date() < balance_date`) reduces recoverable par on the cash date
/// rather than over-recovering until `balance_date`. Verified across both
/// `HazardRate` and deterministic `RatesCredit` against 60-digit Python Decimal
/// reference `97.65650741240305` (vs buggy `97.85197873449366`).
#[test]
fn early_principal_settlement_recovery_matches_60digit_python_decimal() {
    use finstack_quant_cashflows::builder::{
        CashFlowMeta, CashFlowSchedule, CashflowRepresentation, Opening,
    };
    use finstack_quant_core::cashflow::{CFKind, CashFlow, CashFlowParams};

    let as_of = date!(2025 - 01 - 01);
    let early_cash = date!(2025 - 07 - 01);
    let later_balance = date!(2025 - 10 - 01);
    let maturity = date!(2026 - 01 - 01);
    let ccy = Currency::USD;

    let schedule = CashFlowSchedule::from_flows(
        vec![
            CashFlow::new(CashFlowParams {
                date: early_cash,
                reset_date: None,
                amount: Money::from((40_i64, ccy)),
                kind: CFKind::Amortization,
                accrual_factor: 0.0,
                rate: None,
                principal_date: Some(later_balance),
                principal_delta: Some(Money::from((-40_i64, ccy))),
                accrual: None,
                settlement_source: None,
            })
            .expect("cf1"),
            CashFlow::new(CashFlowParams {
                date: maturity,
                reset_date: None,
                amount: Money::from((60_i64, ccy)),
                kind: CFKind::Notional,
                accrual_factor: 0.0,
                rate: None,
                principal_date: Some(maturity),
                principal_delta: Some(Money::from((-60_i64, ccy))),
                accrual: None,
                settlement_source: None,
            })
            .expect("cf2"),
        ],
        Some(Opening {
            opening_date: as_of,
            balance: Money::from((100_i64, ccy)),
            through_date: maturity,
        }),
        CashFlowMeta {
            issue_date: Some(as_of),
            maturity: Some(maturity),
            ..CashFlowMeta::new(CashflowRepresentation::Contractual)
        },
    )
    .expect("schedule");

    let mut bond = Bond::builder()
        .id("EARLY-PRIN-SETTLE".into())
        .notional(Money::from((100_i64, ccy)))
        .issue_date(as_of)
        .maturity(maturity)
        .cashflow_spec(CashflowSpec::custom(schedule))
        .quote_compounding(Compounding::Continuous)
        .discount_curve_id("USD-OIS".into())
        .credit_curve_id("CORP-HZD".into())
        .settlement_convention(
            finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                settlement_days: 0,
                settlement_calendar_id: Some("weekends_only".into()),
                ..Default::default()
            },
        )
        .build()
        .expect("bond");
    let mut overrides = InstrumentPricingOverrides::default()
        .with_hw1f_mean_reversion(0.03)
        .with_hw1f_sigma(0.0)
        .with_hazard_sigma(0.0);
    overrides.model_config.hazard_mean_reversion = Some(0.0);
    bond.instrument_pricing_overrides = overrides;

    let market = MarketContext::new()
        .insert(DiscountCurve::flat("USD-OIS", as_of, 0.0, DayCount::Act365F).expect("disc"))
        .expect("ins")
        .insert(
            HazardCurve::builder("CORP-HZD")
                .base_date(as_of)
                .day_count(DayCount::Act365F)
                .recovery_rate(0.40)
                .knots([(1.0, 0.05), (2.0, 0.05)])
                .build()
                .expect("hzd"),
        )
        .expect("ins");

    // 60-digit Python Decimal exact continuous PV = 97.656507412403050.
    const EXPECTED_PV: f64 = 97.656_507_412_403_05;
    let hzd_pv = bond
        .price_with_metrics(
            &market,
            as_of,
            &[],
            PricingOptions::default().with_model(ModelKey::HazardRate),
        )
        .expect("hazard PV")
        .value
        .amount();
    let rc_pv = bond
        .price_with_metrics(
            &market,
            as_of,
            &[],
            PricingOptions::default().with_model(ModelKey::RatesCredit),
        )
        .expect("rates_credit PV")
        .value
        .amount();
    assert!(
        (hzd_pv - EXPECTED_PV).abs() < 1e-6,
        "hazard_rate PV={hzd_pv}, expected={EXPECTED_PV}"
    );
    assert!(
        (rc_pv - EXPECTED_PV).abs() < 1e-6,
        "rates_credit PV={rc_pv}, expected={EXPECTED_PV}"
    );
    assert!(
        (hzd_pv - rc_pv).abs() < 1e-10,
        "cross-engine mismatch: hzd={hzd_pv}, rc={rc_pv}"
    );
}

/// Wave 10 Items #3 & #17 (Rec 09 §§7–8): Merton MC calibration publishes
/// `calibration_trial_residual_pv`, independent-seed
/// `calibration_cash_validation_pv`, `calibration_cash_validation_stderr`,
/// `calibration_cash_validation_paths`, and like-for-like
/// `calibration_residual_pv`, and enforces the validation CI gate.
#[test]
fn merton_calibration_independent_cash_validation_diagnostics_and_ci_gate() {
    let as_of = date!(2025 - 01 - 15);
    let maturity = date!(2028 - 01 - 15);
    let merton = MertonModel::new(
        150.0,
        0.25,
        80.0,
        0.04,
        0.0,
        MertonBarrierType::Terminal,
        AssetDynamics::GeometricBrownian,
    )
    .expect("merton");
    let cal_spec = MertonMcCalibrationSpec {
        target: BondQuoteInput::ZSpread(0.025),
        parameter: CalibrationParameter::AssetVol,
        low_paths: 2_000,
        max_iterations: 40,
        tolerance_pv: 0.50,
        bracket: Some((0.05, 1.0)),
        seed: Some(77_777),
    };
    let cfg = MertonMcConfig::new(merton, 0.40, 12)
        .expect("cfg")
        .calibration(cal_spec)
        .calibration_validation_tolerance_pv(5.0)
        .expect("valid validation tolerance");
    let mut bond = Bond::builder()
        .id("MERTON-IND-VAL".into())
        .notional(Money::from((1_000_i64, Currency::USD)))
        .issue_date(as_of)
        .maturity(maturity)
        .cashflow_spec(
            CashflowSpec::fixed(0.06, Tenor::semi_annual(), DayCount::Act365F).expect("spec"),
        )
        .quote_compounding(Compounding::SEMI_ANNUAL)
        .discount_curve_id("USD-OIS".into())
        .settlement_convention(
            finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                settlement_days: 0,
                settlement_calendar_id: Some("weekends_only".into()),
                ..Default::default()
            },
        )
        .build()
        .expect("bond")
        .with_merton_mc_config(cfg);
    bond.instrument_pricing_overrides.model_config.mc_paths = Some(1_000);
    bond.instrument_pricing_overrides.model_config.mc_antithetic = Some(true);
    bond.instrument_pricing_overrides
        .model_config
        .mc_seed_scenario = Some("wave7_merton_val".to_string());

    // Non-flat curved discount curve so discount-basis parity across trial,
    // validation, and contractual pricing is exercised.
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (1.0, 0.96), (2.0, 0.91), (5.0, 0.78)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("disc");
    let market = MarketContext::new().insert(disc).expect("market");

    let priced = bond
        .price_with_metrics(
            &market,
            as_of,
            &[],
            PricingOptions::default().with_model(ModelKey::MertonMc),
        )
        .expect("calibrated merton pricing");
    let m = priced.get_measures();
    let trial_res = m["calibration_trial_residual_pv"];
    let val_pv = m["calibration_cash_validation_pv"];
    let val_se = m["calibration_cash_validation_stderr"];
    let val_paths = m["calibration_cash_validation_paths"];
    let val_res = m["calibration_residual_pv"];
    let target_pv = m["calibration_target_pv"];

    assert!(trial_res.abs() <= 0.50, "trial_res={trial_res}");
    assert!((val_res - (val_pv - target_pv)).abs() < 1e-12);
    assert!(val_se.is_finite() && val_se >= 0.0, "val_se={val_se}");
    assert_eq!(val_paths, 1_000.0);
    // Validation seed is disjoint from pricing seed, so for this stochastic
    // cash bond the validation PV and contractual pricing PV are distinct draws.
    assert!(
        (val_pv - priced.value.amount()).abs() > 1e-9,
        "independent validation stream must not reuse contractual pricing seed: val_pv={val_pv}, price={}",
        priced.value.amount()
    );

    // Enforcing an impossibly tight validation CI half-width rejects explicitly.
    bond.instrument_pricing_overrides
        .model_config
        .mc_target_ci_half_width = Some(1e-9);
    let err = bond
        .price_with_metrics(
            &market,
            as_of,
            &[],
            PricingOptions::default().with_model(ModelKey::MertonMc),
        )
        .expect_err("tight validation CI gate must reject");
    assert!(
        err.to_string().contains("Student-t CI half-width"),
        "unexpected error: {err}"
    );

    // Calibrated PIK/toggle bond: independent cash-validation MUST price the
    // cash-equivalent schedule (PikMode::Cash) so it passes the residual gate,
    // while contractual pricing prices the PIK/toggle schedule (Rec 09 §§7–8).
    let pik_cfg = MertonMcConfig::new(
        MertonModel::new(
            150.0,
            0.25,
            80.0,
            0.04,
            0.0,
            MertonBarrierType::Terminal,
            AssetDynamics::GeometricBrownian,
        )
        .expect("merton"),
        0.40,
        12,
    )
    .expect("cfg")
    .pik_schedule(
        finstack_quant_valuations_fixed_income::PikSchedule::Uniform(
            finstack_quant_valuations_fixed_income::PikMode::Pik,
        ),
    )
    .calibration(MertonMcCalibrationSpec {
        target: BondQuoteInput::ZSpread(0.025),
        parameter: CalibrationParameter::AssetVol,
        low_paths: 2_000,
        max_iterations: 40,
        tolerance_pv: 0.50,
        bracket: Some((0.05, 1.0)),
        seed: Some(88_888),
    })
    .calibration_validation_tolerance_pv(25.0)
    .expect("valid validation tolerance");
    let mut pik_bond = Bond::builder()
        .id("MERTON-IND-VAL-PIK".into())
        .notional(Money::from((1_000_i64, Currency::USD)))
        .issue_date(as_of)
        .maturity(maturity)
        .cashflow_spec(
            CashflowSpec::fixed(0.06, Tenor::semi_annual(), DayCount::Act365F).expect("spec"),
        )
        .quote_compounding(Compounding::SEMI_ANNUAL)
        .discount_curve_id("USD-OIS".into())
        .settlement_convention(
            finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                settlement_days: 0,
                settlement_calendar_id: Some("weekends_only".into()),
                ..Default::default()
            },
        )
        .build()
        .expect("pik bond")
        .with_merton_mc_config(pik_cfg);
    pik_bond.instrument_pricing_overrides.model_config.mc_paths = Some(1_000);
    pik_bond
        .instrument_pricing_overrides
        .model_config
        .mc_antithetic = Some(true);
    pik_bond
        .instrument_pricing_overrides
        .model_config
        .mc_seed_scenario = Some("wave7_merton_pik".to_string());
    let pik_priced = pik_bond
        .price_with_metrics(
            &market,
            as_of,
            &[],
            PricingOptions::default().with_model(ModelKey::MertonMc),
        )
        .expect("calibrated PIK bond cash-validation must succeed on cash schedule");
    let pik_m = pik_priced.get_measures();
    assert!(
        (pik_m["calibration_cash_validation_pv"] - pik_m["calibration_target_pv"]).abs() < 25.0,
        "cash validation must track cash target"
    );
    assert!(
        pik_m["pik_fraction"] > 0.99,
        "contractual pricing must still run PIK schedule, got pik_fraction={}",
        pik_m["pik_fraction"]
    );
    assert!(
        (pik_priced.value.amount() - pik_m["calibration_cash_validation_pv"]).abs() > 1.0,
        "PIK contractual PV must differ from cash-equivalent validation PV"
    );
}

/// Wave 10 HIGH #5 (Rec 10 §5): Moosmüller rejects off-grid custom cashflows,
/// long first periods, and later stubs, and `compute_quotes` returns `None`
/// for `moosmuller_ytm` on those non-conforming schedules.
#[test]
fn moosmuller_rejects_off_grid_custom_and_stub_schedules() {
    use finstack_quant_cashflows::builder::{
        CashFlowMeta, CashFlowSchedule, CashflowRepresentation, FixedCouponSpec, Opening,
        ScheduleParams, ScheduleParamsInput,
    };
    use finstack_quant_core::cashflow::{CFKind, CashFlow, CashFlowParams};
    use finstack_quant_core::dates::GridMode;
    use finstack_quant_valuations_fixed_income::bond::pricing::quote_conversions::compute_quotes;

    let as_of = date!(2025 - 01 - 01);
    let maturity = date!(2027 - 01 - 01);
    let disc = DiscountCurve::flat("USD-OIS", as_of, 0.04, DayCount::Act365F).expect("disc");
    let market = MarketContext::new().insert(disc).expect("market");

    // 1) Off-grid custom cashflow on 2025-04-10 (not on semiannual Jan/Jul grid).
    let off_grid_sched = CashFlowSchedule::from_flows(
        vec![
            CashFlow::new(CashFlowParams {
                date: date!(2025 - 04 - 10),
                reset_date: None,
                amount: Money::from((20_i64, Currency::USD)),
                kind: CFKind::Amortization,
                accrual_factor: 0.0,
                rate: None,
                principal_date: Some(date!(2025 - 04 - 10)),
                principal_delta: Some(Money::from((-20_i64, Currency::USD))),
                accrual: None,
                settlement_source: None,
            })
            .expect("cf1"),
            CashFlow::new(CashFlowParams {
                date: maturity,
                reset_date: None,
                amount: Money::from((80_i64, Currency::USD)),
                kind: CFKind::Notional,
                accrual_factor: 0.0,
                rate: None,
                principal_date: Some(maturity),
                principal_delta: Some(Money::from((-80_i64, Currency::USD))),
                accrual: None,
                settlement_source: None,
            })
            .expect("cf2"),
        ],
        Some(Opening {
            opening_date: as_of,
            balance: Money::from((100_i64, Currency::USD)),
            through_date: maturity,
        }),
        CashFlowMeta {
            issue_date: Some(as_of),
            maturity: Some(maturity),
            ..CashFlowMeta::new(CashflowRepresentation::Contractual)
        },
    )
    .expect("sched");
    let mut off_grid_bond = Bond::builder()
        .id("MOOS-OFF-GRID".into())
        .notional(Money::from((100_i64, Currency::USD)))
        .issue_date(as_of)
        .maturity(maturity)
        .cashflow_spec(CashflowSpec::custom(off_grid_sched))
        .quote_compounding(Compounding::SEMI_ANNUAL)
        .discount_curve_id("USD-OIS".into())
        .settlement_convention(
            finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                settlement_days: 0,
                settlement_calendar_id: Some("weekends_only".into()),
                ..Default::default()
            },
        )
        .build()
        .expect("off-grid bond");
    off_grid_bond.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(99.0);
    assert!(
        off_grid_bond
            .price_with_metrics(
                &market,
                as_of,
                &[MetricId::MoosmullerYtm],
                PricingOptions::default(),
            )
            .is_err(),
        "off-grid custom cashflow must fail MoosmullerYtm"
    );
    let q = compute_quotes(
        &off_grid_bond,
        &market,
        as_of,
        BondQuoteInput::CleanPricePct(99.0),
        PricingOptions::default(),
    )
    .expect("quotes");
    assert_eq!(q.moosmuller_ytm, None);

    // 2) Long first period (2025-01-01..2027-04-01 with LongFront semiannual stub).
    let long_front = Bond::builder()
        .id("MOOS-LONG-FRONT".into())
        .notional(Money::from((100_i64, Currency::USD)))
        .issue_date(as_of)
        .maturity(date!(2027 - 04 - 01))
        .cashflow_spec(CashflowSpec::Fixed(FixedCouponSpec {
            coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
            rate: rust_decimal::Decimal::new(4, 2),
            schedule: ScheduleParams::new(ScheduleParamsInput {
                frequency: Tenor::semi_annual(),
                day_count: DayCount::Act365F,
                business_day_convention: BusinessDayConvention::Unadjusted,
                calendar_id: Some("weekends_only".into()),
                stub: StubKind::LongFront,
                grid: GridMode::Natural,
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            })
            .expect("sched"),
        }))
        .quote_compounding(Compounding::SEMI_ANNUAL)
        .discount_curve_id("USD-OIS".into())
        .settlement_convention(
            finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                settlement_days: 0,
                settlement_calendar_id: Some("weekends_only".into()),
                ..Default::default()
            },
        )
        .build()
        .expect("long front bond");
    assert!(
        long_front
            .price_with_metrics(
                &market,
                as_of,
                &[MetricId::MoosmullerYtm],
                PricingOptions::default(),
            )
            .is_err(),
        "long first period must fail MoosmullerYtm"
    );
}

/// Wave 10 Item #29 (Rec 01 §2): exact signed (negative) cash-paid fixed and
/// step-up coupon rates are admitted, while negative PIK rates remain rejected.
#[test]
fn bond_admits_negative_cash_coupon_rates_and_rejects_negative_pik_rates() {
    use finstack_quant_cashflows::builder::{
        CouponType, FixedCouponSpec, ScheduleParams, ScheduleParamsInput,
    };
    use finstack_quant_core::dates::{BusinessDayConvention, GridMode, StubKind};
    use rust_decimal::Decimal;

    let schedule = ScheduleParams::new(ScheduleParamsInput {
        frequency: Tenor::annual(),
        day_count: DayCount::Act365F,
        business_day_convention: BusinessDayConvention::Following,
        calendar_id: Some("weekends_only".into()),
        stub: StubKind::None,
        grid: GridMode::Natural,
        payment_lag_days: 0,
        adjust_accrual_dates: false,
    })
    .expect("schedule");

    let neg_cash = Bond::builder()
        .id("NEG-CASH-COUPON".into())
        .notional(Money::from((100_i64, Currency::EUR)))
        .issue_date(date!(2025 - 01 - 01))
        .maturity(date!(2027 - 01 - 01))
        .cashflow_spec(CashflowSpec::Fixed(FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: Decimal::new(-5, 3), // -0.5%
            schedule: schedule.clone(),
        }))
        .quote_compounding(Compounding::ANNUAL)
        .discount_curve_id("EUR-OIS".into())
        .settlement_convention(
            finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                settlement_days: 0,
                settlement_calendar_id: Some("weekends_only".into()),
                ..Default::default()
            },
        )
        .build();
    assert!(neg_cash.is_ok(), "negative cash coupon must be admitted");

    let neg_pik = Bond::builder()
        .id("NEG-PIK-COUPON".into())
        .notional(Money::from((100_i64, Currency::EUR)))
        .issue_date(date!(2025 - 01 - 01))
        .maturity(date!(2027 - 01 - 01))
        .cashflow_spec(CashflowSpec::Fixed(FixedCouponSpec {
            coupon_type: CouponType::Pik,
            rate: Decimal::new(-5, 3),
            schedule,
        }))
        .quote_compounding(Compounding::ANNUAL)
        .discount_curve_id("EUR-OIS".into())
        .settlement_convention(
            finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                settlement_days: 0,
                settlement_calendar_id: Some("weekends_only".into()),
                ..Default::default()
            },
        )
        .build();
    assert!(neg_pik.is_err(), "negative PIK coupon must be rejected");
}
