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
    // 5-year (1826/365 = 5.002739726 y) zero-coupon bond under continuous flat 5%:
    let t = 1826.0 / 365.0;
    assert!((edur - t).abs() < 1e-3, "edur={edur}, expected ~{t}");
    assert!(
        (ecvx - t * t).abs() < 0.05,
        "ecvx={ecvx}, expected ~{}",
        t * t
    );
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
    let implied_slope = -carry / be;
    // Offline Periodic(1) 1Y horizon slope on 1000 face at c=0.10:
    // -(1000 * e^-0.10) / e^0.10 = -1000 * e^-0.20 * 1e-4 = -0.08187307530779818.
    let expected_periodic_slope = -0.081_873_075_307_798_18;
    assert!(
        (implied_slope - expected_periodic_slope).abs() < 1e-4,
        "expected Periodic(1) horizon slope ~{expected_periodic_slope}, got {implied_slope}"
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
    let one_day_floor = ReturnFloorSpec::moic(1.10).window(ProtectionWindow::Between {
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
    let mut cfg = MertonMcConfig::new(merton, 0.4).expect("cfg");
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
    let bond = unadjusted_fixed(
        "ASW-PAR-RT",
        1_000.0,
        0.05,
        as_of,
        date!(2028 - 01 - 01),
        Tenor::semi_annual(),
        Compounding::Periodic(std::num::NonZeroU32::new(2).expect("2")),
    );
    let market = MarketContext::new()
        .insert(DiscountCurve::flat("USD-OIS", as_of, 0.04, DayCount::Act365F).expect("disc"))
        .expect("insert disc");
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
    let zcb = unadjusted_fixed(
        "MERTON-NO-DEF",
        100.0,
        0.0,
        as_of,
        date!(2027 - 01 - 01),
        Tenor::annual(),
        Compounding::Continuous,
    );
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
    let cfg = MertonMcConfig::new(merton, 0.4).expect("cfg");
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

    bond.instrument_pricing_overrides
        .model_config
        .mc_target_ci_half_width = Some(1e-12);
    let err = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::EmbeddedOptionValue],
            PricingOptions::default().with_model(ModelKey::RatesCredit),
        )
        .expect_err("impossibly tight paired Student-t CI must fail");
    assert!(
        err.to_string().contains("95% CI half-width")
            || err.to_string().contains("Student-t CI half-width"),
        "unexpected error: {err}"
    );
}
