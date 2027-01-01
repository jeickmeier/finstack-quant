//! Horizon returns, calendar rolls, attribution and endpoint valuation through the public API.

use finstack_quant_attribution::{AttributionFactor, AttributionMethod, PnlAttribution};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::dates::DayCount;
use finstack_quant_core::market_data::bumps::MarketDataTarget;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::hierarchy::HierarchyTarget;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::table::TableColumnData;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::CurveId;
use finstack_quant_scenarios::{
    ApplicationReport, CurveKind, ExecutionContext, HorizonResult, OperationSpec, Result,
    ScenarioEngine, ScenarioSpec, TimeRollMode, compute_horizon_return, horizon_breakeven,
};
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
use finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec;
use finstack_quant_valuations::instruments::pricing_overrides::InstrumentPricingOverrides;
use std::sync::Arc;
use time::macros::date;

use super::super::hierarchy_json::HierarchyJson;

/// Build a simple 2-year fixed-rate bond for testing.
fn test_bond(base_date: Date) -> Result<Arc<dyn Instrument>> {
    Ok(Arc::new(fixed_bond(base_date)?))
}

fn fixed_bond(base_date: Date) -> Result<Bond> {
    let bond = Bond::builder()
        .id("TEST-BOND".into())
        .notional(Money::from((100_i64, Currency::USD)))
        .issue_date(base_date)
        .maturity(base_date + time::Duration::days(730))
        .cashflow_spec(
            CashflowSpec::fixed(
                0.05,
                finstack_quant_core::dates::Tenor::annual(),
                DayCount::Thirty360,
            )
            .expect("finite test coupon"),
        )
        .quote_compounding(finstack_quant_core::math::Compounding::Periodic(
            std::num::NonZeroU32::MIN,
        ))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .credit_curve_id_opt(None)
        .instrument_pricing_overrides(InstrumentPricingOverrides::default())
        .attributes(Attributes::new())
        .build()?;
    Ok(bond)
}

/// Build a market with explicit USD discount factors.
fn test_market(base_date: Date) -> Result<MarketContext> {
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .knots(vec![(0.0, 1.0), (1.0, 0.98), (2.0, 0.95), (5.0, 0.90)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()?;
    Ok(MarketContext::new()
        .insert(curve)
        .expect("insert market curve"))
}

// Offline Hagan-West discounts for USD 5 and 105 due on the 1Y and 2Y
// knots. Modified Following moves 15 February to 17 February (day 33).
// The 50bp shock shifts continuous zeros for the remaining maturity.
// Allow sub-cent repricing roundoff and floating-point annualization.
fn check_bond_horizon(
    result: &HorizonResult,
    terminal: f64,
    carry: f64,
    rates: f64,
    pnl: f64,
    total_return: f64,
    annual: Option<f64>,
) {
    assert!((result.initial_value.amount() - 104.65).abs() < 1e-10);
    assert!((result.terminal_value.amount() - terminal).abs() < 1e-10);
    let a = &result.attribution;
    assert!(
        (a.carry.amount() - carry).abs() < 1e-10,
        "carry {}",
        a.carry.amount()
    );
    assert!(
        (a.rates_curves_pnl.amount() - rates).abs() < 1e-10,
        "rates {}",
        a.rates_curves_pnl.amount()
    );
    for inactive in [
        a.credit_curves_pnl,
        a.inflation_curves_pnl,
        a.correlations_pnl,
        a.fx_pnl,
        a.vol_pnl,
        a.cross_factor_pnl,
        a.model_params_pnl,
        a.market_scalars_pnl,
        a.residual,
    ] {
        assert!(inactive.amount().abs() < 1e-10, "{inactive:?}");
    }
    assert!((a.total_pnl.amount() - pnl).abs() < 1e-10);
    assert!((result.total_return() - total_return).abs() < 1e-12);
    if let Some(target) = annual {
        assert_eq!(result.horizon_days, Some(33));
        assert!((result.annualized_return().unwrap() - target).abs() < 1e-11);
    } else {
        assert_eq!(result.horizon_days, None);
        assert_eq!(result.annualized_return(), None);
    }
}

#[test]
fn no_op_scenario_returns_zero_pnl() -> Result<()> {
    let as_of = date!(2025 - 01 - 15);
    let instrument = test_bond(as_of)?;
    let market = test_market(as_of)?;

    let scenario = ScenarioSpec {
        id: "no_op".into(),
        name: None,
        description: None,
        operations: vec![],
        priority: 0,
        resolution_mode: Default::default(),
    };

    let result = compute_horizon_return(&instrument, &market, as_of, &scenario, None, None, None)?;
    check_bond_horizon(&result, 104.65, 0., 0., 0., 0., None);
    Ok(())
}

#[test]
fn time_roll_only_has_horizon_days_and_carry() -> Result<()> {
    let as_of = date!(2025 - 01 - 15);
    let instrument = test_bond(as_of)?;
    let market = test_market(as_of)?;

    let scenario = ScenarioSpec {
        id: "roll_1m".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::TimeRollForward {
            period: "1M".into(),
            apply_shocks: false,
            roll_mode: TimeRollMode::BusinessDays,
        }],
        priority: 0,
        resolution_mode: Default::default(),
    };

    let result = compute_horizon_return(&instrument, &market, as_of, &scenario, None, None, None)?;
    check_bond_horizon(
        &result,
        104.81573573342462,
        0.16573573342461145,
        0.,
        0.16573573342461145,
        0.0015837146051085327,
        Some(0.017657062037254923),
    );
    Ok(())
}

#[test]
fn combined_time_roll_and_shock() -> Result<()> {
    let as_of = date!(2025 - 01 - 15);
    let instrument = test_bond(as_of)?;
    let market = test_market(as_of)?;

    let scenario = ScenarioSpec {
        id: "roll_and_shock".into(),
        name: None,
        description: None,
        operations: vec![
            OperationSpec::TimeRollForward {
                period: "1M".into(),
                apply_shocks: true,
                roll_mode: TimeRollMode::BusinessDays,
            },
            OperationSpec::CurveParallelBp {
                curve_kind: CurveKind::Discount,
                curve_id: "USD-OIS".into(),
                discount_curve_id: None,
                bp: 50.0,
            },
        ],
        priority: 0,
        resolution_mode: Default::default(),
    };

    let result = compute_horizon_return(&instrument, &market, as_of, &scenario, None, None, None)?;
    check_bond_horizon(
        &result,
        103.84408982080714,
        0.16573573342461145,
        -0.9716459126174706,
        -0.805910179192864,
        -0.007701005056787946,
        Some(-0.08195370017622283),
    );
    Ok(())
}

#[test]
fn shock_only_has_no_horizon_and_zero_carry() -> Result<()> {
    let as_of = date!(2025 - 01 - 15);
    let instrument = test_bond(as_of)?;
    let market = test_market(as_of)?;

    let scenario = ScenarioSpec {
        id: "rate_shock".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::CurveParallelBp {
            curve_kind: CurveKind::Discount,
            curve_id: "USD-OIS".into(),
            discount_curve_id: None,
            bp: 50.0,
        }],
        priority: 0,
        resolution_mode: Default::default(),
    };

    let result = compute_horizon_return(&instrument, &market, as_of, &scenario, None, None, None)?;
    check_bond_horizon(
        &result,
        103.63303206452366,
        0.,
        -1.0169679354763446,
        -1.0169679354763446,
        -0.009717801581235919,
        None,
    );
    Ok(())
}

#[test]
fn instrument_scoped_shocks_are_rejected_in_horizon_analysis() -> Result<()> {
    let as_of = date!(2025 - 01 - 15);
    let instrument = test_bond(as_of)?;
    let market = test_market(as_of)?;

    let scenario = ScenarioSpec {
        id: "instrument_shock".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::InstrumentPricePctByType {
            instrument_types: vec![finstack_quant_valuations::pricer::InstrumentType::Bond],
            pct: -10.0,
        }],
        priority: 0,
        resolution_mode: Default::default(),
    };

    let err = compute_horizon_return(&instrument, &market, as_of, &scenario, None, None, None)
        .expect_err("instrument-scoped horizon shocks should fail loudly");

    assert!(
        err.to_string().contains("instrument_price_pct_by_type")
            && err.to_string().contains("not supported by HorizonAnalysis"),
        "unexpected error: {err}"
    );
    Ok(())
}

fn empty_report() -> ApplicationReport {
    ApplicationReport {
        operations_applied: 0,
        user_operations: 0,
        expanded_operations: 0,
        changes: Default::default(),
        applied_shocks: Vec::new(),
        warnings: vec![],
        meta: None,
        time_roll: None,
    }
}

fn synthetic_result(
    initial_currency: Currency,
    initial_amount: f64,
    pnl_currency: Currency,
    pnl_amount: f64,
    terminal_amount: f64,
    days: i64,
    horizon: Date,
) -> HorizonResult {
    let attribution = PnlAttribution::new(
        Money::new(pnl_amount, pnl_currency).expect("valid money fixture"),
        "TEST",
        date!(2025 - 01 - 15),
        horizon,
        AttributionMethod::Parallel,
    );
    HorizonResult {
        attribution,
        initial_value: Money::new(initial_amount, initial_currency).expect("valid money fixture"),
        terminal_value: Money::new(terminal_amount, initial_currency).expect("valid money fixture"),
        horizon_days: Some(days),
        scenario_report: empty_report(),
    }
}

/// Currency mismatch between initial value and total P&L must surface as
/// NaN rather than a silently wrong ratio.
#[test]
fn total_return_currency_mismatch_returns_nan() {
    let result = synthetic_result(
        Currency::USD,
        100.0,
        Currency::EUR,
        10.0,
        110.0,
        30,
        date!(2025 - 02 - 14),
    );

    assert!(result.total_return().is_nan());
    assert!(result.annualized_return().is_none());
    assert!(
        result
            .factor_contribution(&AttributionFactor::Carry)
            .is_nan()
    );
    let table = result.to_table().expect("horizon table");
    assert!(matches!(
        table.column("total_return").map(|column| &column.data),
        Some(TableColumnData::Float64(values))
            if matches!(values.as_slice(), [value] if value.is_nan())
    ));
    assert_eq!(
        table.column("annualized_return").map(|column| &column.data),
        Some(&TableColumnData::NullableFloat64(vec![None])),
    );
}

/// `compare` stacks results one row each, with each factor's contribution
/// null where the accessor reports it undefined (here a currency mismatch).
#[test]
fn compare_lists_factor_contributions_per_result() {
    let same = synthetic_result(
        Currency::USD,
        100.0,
        Currency::USD,
        10.0,
        110.0,
        30,
        date!(2025 - 02 - 14),
    );
    let mismatched = synthetic_result(
        Currency::USD,
        100.0,
        Currency::EUR,
        10.0,
        110.0,
        30,
        date!(2025 - 02 - 14),
    );
    let table = HorizonResult::compare([&same, &mismatched]).expect("compare");
    assert_eq!(table.get_row_count(), 2);
    assert_eq!(
        table.column("total_pnl").map(|column| &column.data),
        Some(&TableColumnData::Float64(vec![10.0, 10.0])),
    );
    assert_eq!(
        table
            .column("carry_contribution")
            .map(|column| &column.data),
        Some(&TableColumnData::NullableFloat64(vec![Some(0.0), None])),
    );
    let names: Vec<&str> = table
        .get_columns()
        .iter()
        .map(|column| column.name.as_str())
        .collect();
    let at = |name: &str| names.iter().position(|n| *n == name).expect(name);
    assert_eq!(at("carry_contribution"), at("horizon_days") + 1);
    assert_eq!(at("market_scalars_contribution") + 1, at("user_operations"));
    assert_eq!(same.to_table().expect("single").get_row_count(), 1);
}

/// A negative initial value (payer swap, short protection, any liability
/// mark) must not produce a sign-inverted return. Dividing a gain by a
/// negative denominator previously reported a profitable horizon as a
/// loss, and could drive `annualized_return` to a spurious `-100%`.
#[test]
fn negative_initial_value_returns_nan_rather_than_inverted_sign() {
    // +$5 of P&L against a -$100 mark.
    let gain_on_liability = synthetic_result(
        Currency::USD,
        -100.0,
        Currency::USD,
        5.0,
        -95.0,
        30,
        date!(2025 - 02 - 14),
    );

    assert!(
        gain_on_liability.total_return().is_nan(),
        "return on a negative mark is undefined, must not report -5%"
    );
    assert!(
        gain_on_liability.annualized_return().is_none(),
        "non-finite total return must not annualize"
    );
    assert!(
        gain_on_liability
            .factor_contribution(&AttributionFactor::Carry)
            .is_nan()
    );
}

#[test]
fn zero_initial_value_has_undefined_return_even_with_pnl() {
    for pnl in [0.0, 5.0, -5.0] {
        let result = synthetic_result(
            Currency::USD,
            0.0,
            Currency::USD,
            pnl,
            pnl,
            30,
            date!(2025 - 02 - 14),
        );
        assert!(result.total_return().is_nan());
        assert!(
            result
                .factor_contribution(&AttributionFactor::Carry)
                .is_nan()
        );
        assert!(result.annualized_return().is_none());
    }
}

#[test]
fn summary_reports_the_accessor_values_with_nan_as_none() {
    let result = synthetic_result(
        Currency::USD,
        100.0,
        Currency::USD,
        5.0,
        105.0,
        30,
        date!(2025 - 02 - 14),
    );
    let summary = result.summary();
    // 5% over 30 calendar days, annualized on a 365-day basis.
    assert_eq!(summary.total_return, Some(0.05));
    assert!((summary.annualized_return.unwrap() - 0.8105192164554333).abs() < 1e-12);
    assert_eq!(
        summary.factor_contributions[&AttributionFactor::Carry],
        Some(0.)
    );
    assert_eq!(summary.total_return, Some(result.total_return()));
    assert_eq!(summary.annualized_return, result.annualized_return());
    assert_eq!(summary.currency, Currency::USD);
    assert_eq!(summary.factor_contributions.len(), 9);
    assert_eq!(
        summary.factor_contributions[&AttributionFactor::Carry],
        Some(result.factor_contribution(&AttributionFactor::Carry))
    );

    let mismatch = synthetic_result(
        Currency::USD,
        100.0,
        Currency::EUR,
        10.0,
        110.0,
        30,
        date!(2025 - 02 - 14),
    )
    .summary();
    assert_eq!(mismatch.total_return, None);
    assert_eq!(mismatch.annualized_return, None);

    let report = serde_json::to_value(result.report()).expect("serialize report");
    let plain = serde_json::to_value(&result).expect("serialize result");
    for (key, value) in plain.as_object().expect("object") {
        assert_eq!(&report[key], value, "flattened field {key}");
    }
    assert_eq!(report["summary"]["total_return"], serde_json::json!(0.05));
    assert!(report["summary"]["factor_contributions"]["carry"].is_number());
}

/// An unknown calendar identifier must fail loudly at compute time rather
/// than silently degrading to an unadjusted roll.
#[test]
fn unknown_calendar_id_is_rejected() -> Result<()> {
    let as_of = date!(2025 - 01 - 15);
    let instrument = test_bond(as_of)?;
    let market = test_market(as_of)?;

    let scenario = ScenarioSpec {
        id: "roll_1m".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::TimeRollForward {
            period: "1M".into(),
            apply_shocks: false,
            roll_mode: TimeRollMode::BusinessDays,
        }],
        priority: 0,
        resolution_mode: Default::default(),
    };

    let err = compute_horizon_return(
        &instrument,
        &market,
        as_of,
        &scenario,
        None,
        None,
        Some("not_a_real_calendar"),
    )
    .expect_err("unknown calendar id should fail loudly");
    assert!(
        err.to_string().contains("not_a_real_calendar"),
        "error should name the bad calendar: {err}"
    );
    Ok(())
}

/// A named holiday calendar must actually reach the time-roll adapter: a
/// roll targeting a market holiday has to land past it.
#[test]
fn named_calendar_adjusts_horizon_past_a_holiday() -> Result<()> {
    // Thu 2025-06-19 (Juneteenth) is an NYSE holiday, and is the
    // unadjusted 1M target from Mon 2025-05-19.
    let as_of = date!(2025 - 05 - 19);
    let instrument = test_bond(as_of)?;
    let market = test_market(as_of)?;

    let scenario = ScenarioSpec {
        id: "roll_1m".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::TimeRollForward {
            period: "1M".into(),
            apply_shocks: false,
            roll_mode: TimeRollMode::BusinessDays,
        }],
        priority: 0,
        resolution_mode: Default::default(),
    };

    // Weekends-only fallback: 2025-06-19 is a Thursday, so no adjustment.
    let base = compute_horizon_return(&instrument, &market, as_of, &scenario, None, None, None)?;
    assert_eq!(base.horizon_days, Some(31));

    // NYSE: Juneteenth is a holiday, so ModifiedFollowing carries to Fri 06-20.
    let adjusted = compute_horizon_return(
        &instrument,
        &market,
        as_of,
        &scenario,
        None,
        None,
        Some("nyse"),
    )?;
    assert_eq!(
        adjusted.horizon_days,
        Some(32),
        "NYSE calendar should push the horizon past Juneteenth"
    );
    Ok(())
}

/// Exactly a total loss annualizes to `-100%`; losses beyond initial
/// capital have no compounded annualized return.
#[test]
fn annualized_return_total_loss_returns_minus_one() {
    let total_loss = synthetic_result(
        Currency::USD,
        100.0,
        Currency::USD,
        -100.0,
        0.0,
        30,
        date!(2025 - 02 - 14),
    );
    assert_eq!(total_loss.total_return(), -1.0);
    assert_eq!(total_loss.annualized_return(), Some(-1.0));

    // A loss beyond initial capital has a negative accumulation factor
    // and cannot be annualized as a compounded capital return.
    let blown_up = synthetic_result(
        Currency::USD,
        100.0,
        Currency::USD,
        -120.0,
        -20.0,
        30,
        date!(2025 - 02 - 14),
    );
    assert!(blown_up.annualized_return().is_none());
}

#[test]
fn json_view_contains_canonical_returns_and_null_undefined_values() -> serde_json::Result<()> {
    let result = synthetic_result(
        Currency::USD,
        100.0,
        Currency::USD,
        10.0,
        110.0,
        365,
        date!(2026 - 01 - 15),
    );
    let json = serde_json::to_value(result.report())?;
    assert_eq!(
        json["initial_value"],
        serde_json::to_value(result.initial_value)?
    );
    assert_eq!(json["summary"]["total_return"], 0.1);
    assert!(
        (json["summary"]["annualized_return"]
            .as_f64()
            .expect("annual return")
            - 0.1)
            .abs()
            < 1e-12
    );
    let factors = json["summary"]["factor_contributions"]
        .as_object()
        .expect("factor map");
    assert_eq!(factors.len(), 9);
    assert_eq!(factors["carry"], 0.0);
    assert_eq!(factors["model_parameters"], 0.0);

    for result in [
        synthetic_result(
            Currency::USD,
            0.0,
            Currency::USD,
            10.0,
            10.0,
            365,
            date!(2026 - 01 - 15),
        ),
        synthetic_result(
            Currency::USD,
            -100.0,
            Currency::USD,
            10.0,
            -90.0,
            365,
            date!(2026 - 01 - 15),
        ),
        synthetic_result(
            Currency::USD,
            100.0,
            Currency::EUR,
            10.0,
            110.0,
            365,
            date!(2026 - 01 - 15),
        ),
    ] {
        let json = serde_json::to_value(result.report())?;
        assert!(json["summary"]["total_return"].is_null());
        assert!(json["summary"]["annualized_return"].is_null());
        assert!(json["summary"]["factor_contributions"]["carry"].is_null());
    }
    let leveraged_loss = synthetic_result(
        Currency::USD,
        100.0,
        Currency::USD,
        -220.0,
        -120.0,
        365,
        date!(2026 - 01 - 15),
    );
    let json = serde_json::to_value(leveraged_loss.report())?;
    assert_eq!(json["summary"]["total_return"], -2.2);
    assert!(json["summary"]["annualized_return"].is_null());
    Ok(())
}

#[test]
fn floating_horizon_materializes_crossed_fixing_for_all_methods() -> Result<()> {
    use finstack_quant_core::dates::Tenor;
    use finstack_quant_core::market_data::term_structures::ForwardCurve;

    let origin = date!(2025 - 01 - 02);
    let horizon = date!(2025 - 01 - 06);
    // Offline ACT/360 simple forwards from 3% continuously compounded
    // growth, 150 bp spread, quarterly cashflows, ModifiedFollowing payment dates
    // and Hagan-West USD discounts. Jan 2 issues have a one-day stub
    // paid Jan 3 using the full 91-day reset. Include the USD 125.31677245
    // projected or USD 250 published coupon in the return, excluding it
    // from the closing mark. Jan 6 starts use a 90-day reset on 87 days
    // of accrual. Allow microdollars for interpolation and rate roundoff.
    for (issue_date, after_release, fixing, opening, closing, ret) in [
        (
            origin,
            false,
            Some(0.030114038080667944),
            994014.0807485278,
            994440.0648004062,
            0.0005546207392852498,
        ),
        (
            date!(2025 - 01 - 03),
            false,
            Some(0.030112781778135755),
            993888.7813474961,
            994440.0648004061,
            0.0005546731820059403,
        ),
        (
            origin,
            true,
            Some(0.075),
            994138.7466924888,
            994440.0648004061,
            0.0005545685748107321,
        ),
        (
            horizon,
            false,
            None,
            993517.5582920077,
            994068.6358374443,
            0.0005546731820060824,
        ),
        (
            horizon,
            true,
            Some(0.030112781778135755),
            993517.5582920077,
            994068.6358374443,
            0.0005546731820060824,
        ),
    ] {
        let mut bond = finstack_quant_valuations::instruments::fixed_income::bond::Bond::floating_with_convention(
            finstack_quant_valuations::instruments::fixed_income::bond::FloatingBondParams {
                id: "HORIZON-FRN".into(),
                notional: Money::from((1_000_000_i64, Currency::USD)),
                forward_curve_id: "USD-SOFR-3M".into(),
                spread_bp: 150.into(),
                issue_date,
                maturity: date!(2026 - 01 - 03),
                frequency: Tenor::quarterly(),
                quote_compounding: finstack_quant_core::math::Compounding::QUARTERLY,
                day_count: DayCount::Act360,
                discount_curve_id: "USD-OIS".into(),
            }, finstack_quant_valuations::instruments::fixed_income::BondConvention::UsCorporate)?;
        if let CashflowSpec::Floating(spec) = &mut bond.cashflow_spec {
            spec.rate_spec.reset_lag_days = 0;
        }
        // T+2 settles on Mon 2025-01-06 from Thu 2025-01-02 so the horizon-issued case
        // settles on issue_date without relying on silent pre-issue clamping (Rec 02 §1).
        if let Some(conv) = bond.settlement_convention.as_mut() {
            conv.settlement_days = 2;
        }
        let instrument: Arc<dyn Instrument> = Arc::new(bond);
        let mut market = MarketContext::new()
            .insert(
                DiscountCurve::builder("USD-OIS")
                    .base_date(origin)
                    .knots([(0.0, 1.0), (1.0, 0.95), (2.0, 0.9)])
                    .day_count(finstack_quant_core::dates::DayCount::Act365F)
                    .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                    .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                    .build()?,
            )
            .expect("insert market curve")
            .insert(ForwardCurve::flat(
                "USD-SOFR-3M",
                origin,
                0.03,
                DayCount::Act360,
            )?)
            .expect("insert market curve");
        use finstack_quant_core::market_data::scalars::{
            ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
        };
        let observations = if after_release {
            market = market.with_published_fixings(origin, vec!["USD-SOFR-3M".into()])?;
            vec![(origin, 0.075)]
        } else {
            vec![]
        };
        market.insert_series_mut(ScalarTimeSeries::new(
            "FIXING:USD-SOFR-3M",
            observations,
            Some(Currency::USD),
            SeriesInterpolation::Step,
            SeriesExtrapolation::Error,
        )?);
        let scenario = ScenarioSpec {
            id: "crossed-reset".into(),
            operations: vec![OperationSpec::TimeRollForward {
                period: "4D".into(),
                apply_shocks: false,
                roll_mode: TimeRollMode::CalendarDays,
            }],
            ..Default::default()
        };
        let mut fixing_market = market.clone();
        let mut inventory = vec![instrument.clone_box()];
        let mut ctx = ExecutionContext {
            market: &mut fixing_market,
            as_of: origin,
            model: None,
            instruments: Some(&mut inventory),
            calendar: None,
        };
        ScenarioEngine::default().apply(&scenario, &mut ctx)?;
        assert_eq!(ctx.as_of, horizon);
        match fixing {
            Some(expected) => {
                let actual = fixing_market
                    .get_series("FIXING:USD-SOFR-3M")?
                    .get_value_exact(issue_date)?;
                assert!(
                    (actual - expected).abs() < 1e-12,
                    "{issue_date}: {actual} vs {expected}"
                );
            }
            None => assert!(fixing_market.get_series("FIXING:USD-SOFR-3M")?.is_empty()),
        }

        for method in [
            AttributionMethod::Parallel,
            AttributionMethod::Waterfall(finstack_quant_attribution::default_waterfall_order()),
            AttributionMethod::MetricsBased,
            AttributionMethod::Taylor(Default::default()),
        ] {
            let result = compute_horizon_return(
                &instrument,
                &market,
                origin,
                &scenario,
                Some(method.clone()),
                None,
                None,
            )?;
            assert_eq!(result.horizon_days, Some(4), "{method}");
            assert_eq!(result.initial_value.currency(), Currency::USD);
            assert_eq!(result.terminal_value.currency(), Currency::USD);
            assert!(
                (result.initial_value.amount() - opening).abs() < 1e-6,
                "{method} {issue_date}: opening {:?}",
                result.initial_value
            );
            assert!(
                (result.terminal_value.amount() - closing).abs() < 1e-6,
                "{method} {issue_date}: closing {:?}",
                result.terminal_value
            );
            assert!(
                (result.total_return() - ret).abs() < 1e-12,
                "{method} {issue_date}: {}",
                result.total_return()
            );
            assert!(
                result
                    .attribution
                    .meta
                    .notes
                    .iter()
                    .all(|note| !note.contains("theta factor failed")),
                "{method}: {:?}",
                result.attribution.meta.notes
            );
            assert!(
                result.scenario_report.warnings.is_empty(),
                "{method}: {:?}",
                result.scenario_report.warnings
            );
        }
        assert_eq!(
            !market.get_series("FIXING:USD-SOFR-3M")?.is_empty(),
            after_release
        );
    }
    Ok(())
}

#[derive(Clone)]
struct CountingEndpoints {
    bond: Bond,
    origin: Date,
    initial_prices: Arc<std::sync::atomic::AtomicUsize>,
    all_prices: Arc<std::sync::atomic::AtomicUsize>,
}

impl finstack_quant_cashflows::CashflowScheduleSource for CountingEndpoints {
    fn raw_cashflow_schedule(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        self.bond.raw_cashflow_schedule(market, as_of)
    }
}

impl Instrument for CountingEndpoints {
    fn includes_valuation_date_cashflows(&self) -> bool {
        self.bond.includes_valuation_date_cashflows()
    }
    fn id(&self) -> &str {
        self.bond.id()
    }
    fn key(&self) -> finstack_quant_valuations::pricer::InstrumentType {
        self.bond.key()
    }
    fn default_model(&self) -> finstack_quant_valuations::pricer::ModelKey {
        self.bond.default_model()
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
    fn attributes(&self) -> &Attributes {
        self.bond.attributes()
    }
    fn attributes_mut(&mut self) -> &mut Attributes {
        self.bond.attributes_mut()
    }
    fn clone_box(&self) -> Box<dyn Instrument> {
        Box::new(self.clone())
    }
    fn base_value(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<Money> {
        use std::sync::atomic::Ordering;
        if as_of == self.origin {
            self.initial_prices.fetch_add(1, Ordering::Relaxed);
        }
        self.all_prices.fetch_add(1, Ordering::Relaxed);
        self.bond.base_value(market, as_of)
    }
    fn base_value_raw_with_currency(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<(f64, finstack_quant_core::currency::Currency)> {
        use std::sync::atomic::Ordering;
        if as_of == self.origin {
            self.initial_prices.fetch_add(1, Ordering::Relaxed);
        }
        self.all_prices.fetch_add(1, Ordering::Relaxed);
        self.bond.base_value_raw_with_currency(market, as_of)
    }
    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_valuations::instruments::MarketDependencies>
    {
        self.bond.market_dependencies()
    }
}

#[test]
fn horizon_prices_each_endpoint_once() -> Result<()> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let origin = date!(2025 - 01 - 15);
    let initial_prices = Arc::new(AtomicUsize::new(0));
    let all_prices = Arc::new(AtomicUsize::new(0));
    let instrument: Arc<dyn Instrument> = Arc::new(CountingEndpoints {
        bond: fixed_bond(origin)?,
        origin,
        initial_prices: Arc::clone(&initial_prices),
        all_prices: Arc::clone(&all_prices),
    });
    let scenario = ScenarioSpec {
        id: "count-endpoints".into(),
        operations: vec![OperationSpec::TimeRollForward {
            period: "1M".into(),
            apply_shocks: false,
            roll_mode: TimeRollMode::CalendarDays,
        }],
        ..Default::default()
    };
    let result = compute_horizon_return(
        &instrument,
        &test_market(origin)?,
        origin,
        &scenario,
        None,
        None,
        None,
    )?;
    // The observer counts calls and delegates pricing and cashflows to
    // the standard bond. Condition the USD 5 and 105 cashflows on the
    // 31-day Hagan-West discount, with rounding error only.
    assert!((result.initial_value.amount() - 104.65).abs() < 1e-10);
    assert!((result.terminal_value.amount() - 104.80566039703997).abs() < 1e-10);
    // One opening endpoint, then the closing endpoint, carry, and rates
    // restore at T1. Horizon analysis should reuse both endpoint prices.
    assert_eq!(initial_prices.load(Ordering::Relaxed), 1);
    assert_eq!(all_prices.load(Ordering::Relaxed), 4);
    Ok(())
}

#[test]
fn annualized_return_preserves_tiny_moves_and_near_wipeout_in_decimal() {
    // Tiny positive PnL preserves precision rather than collapsing 1 + tr to 1.0.
    let mut tiny = synthetic_result(
        Currency::USD,
        100.0,
        Currency::USD,
        0.0,
        100.0,
        365,
        date!(2026 - 01 - 15),
    );
    tiny.attribution.total_pnl =
        Money::from_decimal_str("0.0000000000000001", Currency::USD).expect("decimal pnl");
    let tiny_ann = tiny.annualized_return().expect("finite tiny return");
    assert!(
        (tiny_ann - 1e-18).abs() <= 1e-30,
        "expected ~1e-18 annualized return, got {tiny_ann}"
    );

    // Near-wipeout distinguishable in exact Decimal must not falsely report -100%
    // over 1 year (where binary64 rounds 1e-18 - 1 to -1.0 -> None), and over
    // 20 years produces the finite positive-ending annualized return ~10^-0.9 - 1.
    let mut near_wipe = synthetic_result(
        Currency::USD,
        1.0,
        Currency::USD,
        0.0,
        1.0,
        365,
        date!(2026 - 01 - 15),
    );
    near_wipe.initial_value =
        Money::from_decimal_str("10000000000000000", Currency::USD).expect("decimal iv");
    near_wipe.attribution.total_pnl =
        Money::from_decimal_str("-9999999999999999.99", Currency::USD).expect("decimal pnl");
    assert_eq!(near_wipe.annualized_return(), None);

    near_wipe.horizon_days = Some(7300);
    // Independently computed offline: (1e-18)^(365/7300) - 1 = (1e-18)^0.05 - 1.
    let expected = -0.8741074588205833_f64;
    let near_ann = near_wipe
        .annualized_return()
        .expect("20-year annualized near-wipeout is representable");
    assert!(
        (near_ann - expected).abs() <= 1e-12,
        "expected {expected}, got {near_ann}"
    );
}

/// The explanation lists every non-zero attribution bucket, including the
/// cross-factor term, so its lines add up to the total P&L.
#[test]
fn display_reconciles_cross_factor_to_total() {
    // Hand-built buckets: carry 2,000, rates -30,000, credit -15,014 and
    // cross-factor -1,194 sum to the total of -44,208; residual 0.
    let mut result = synthetic_result(
        Currency::USD,
        1_000_000.0,
        Currency::USD,
        -44_208.0,
        955_792.0,
        90,
        date!(2025 - 04 - 15),
    );
    let usd = |amount: i64| Money::from((amount, Currency::USD));
    result.attribution.carry = usd(2_000);
    result.attribution.rates_curves_pnl = usd(-30_000);
    result.attribution.credit_curves_pnl = usd(-15_014);
    result.attribution.cross_factor_pnl = usd(-1_194);
    result.attribution.residual = usd(0);

    let text = result.to_string();

    for line in [
        "Total P&L: USD -44208.00",
        "Carry: USD 2000.00",
        "Rates Curves: USD -30000.00",
        "Credit Curves: USD -15014.00",
        "Cross-Factor: USD -1194.00",
        "Residual: USD 0.00",
    ] {
        assert!(text.contains(line), "missing {line:?} in:\n{text}");
    }
    assert!(!text.contains("Vol:"), "zero buckets stay hidden:\n{text}");
}

#[test]
fn breakeven_rate_move_zeroes_the_horizon_pnl() -> Result<()> {
    let as_of = date!(2025 - 01 - 15);
    let instrument = test_bond(as_of)?;
    let market = test_market(as_of)?;
    let hold = ScenarioSpec {
        id: "hold".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::TimeRollForward {
            period: "1M".into(),
            apply_shocks: true,
            roll_mode: TimeRollMode::BusinessDays,
        }],
        priority: 0,
        resolution_mode: Default::default(),
    };
    let shift = |bp: f64| OperationSpec::CurveParallelBp {
        curve_kind: CurveKind::Discount,
        curve_id: "USD-OIS".into(),
        discount_curve_id: None,
        bp,
    };

    // One month of carry against a rate rise: the same hold with +50 bp loses
    // (combined_time_roll_and_shock), so the breakeven lies between 0 and 50 bp.
    let breakeven =
        horizon_breakeven(&instrument, &market, as_of, &hold, &shift(50.0), None, None)?;
    assert!(
        breakeven.shift_bp > 0.0 && breakeven.shift_bp < 50.0,
        "{}",
        breakeven.shift_bp
    );
    assert!(
        breakeven.result.attribution.total_pnl.amount().abs() < 1e-6,
        "{}",
        breakeven.result.attribution.total_pnl
    );
    assert_eq!(breakeven.result.horizon_days, Some(33));

    // A falling rate only adds to the carry: no breakeven below zero.
    assert!(
        horizon_breakeven(
            &instrument,
            &market,
            as_of,
            &hold,
            &shift(-50.0),
            None,
            None
        )
        .is_err()
    );
    // Only a parallel curve move can be solved for.
    let roll = OperationSpec::TimeRollForward {
        period: "1M".into(),
        apply_shocks: true,
        roll_mode: TimeRollMode::BusinessDays,
    };
    assert!(horizon_breakeven(&instrument, &market, as_of, &hold, &roll, None, None).is_err());
    assert!(
        horizon_breakeven(&instrument, &market, as_of, &hold, &shift(0.0), None, None).is_err()
    );
    Ok(())
}

/// The breakeven is the size of one move on an otherwise fixed horizon, so a
/// scenario that already moves the searched curve in parallel, by name or
/// through the hierarchy, or stops at the roll, is refused with the reason.
#[test]
fn horizon_breakeven_refuses_a_scenario_that_fixes_or_skips_the_move() -> Result<()> {
    let as_of = date!(2025 - 01 - 15);
    let instrument = test_bond(as_of)?;
    let mut market = test_market(as_of)?;
    market.set_hierarchy(
        HierarchyJson::default()
            .add_node("Rates/USD")
            .targets([MarketDataTarget::DiscountCurve("USD-OIS".into())])
            .build()?,
    );
    let roll = |apply_shocks: bool| OperationSpec::TimeRollForward {
        period: "1M".into(),
        apply_shocks,
        roll_mode: TimeRollMode::BusinessDays,
    };
    let shift = |bp: f64| OperationSpec::CurveParallelBp {
        curve_kind: CurveKind::Discount,
        curve_id: "USD-OIS".into(),
        discount_curve_id: None,
        bp,
    };
    let message = |operations: Vec<OperationSpec>| {
        let scenario = ScenarioSpec {
            id: "hold".into(),
            operations,
            ..Default::default()
        };
        horizon_breakeven(
            &instrument,
            &market,
            as_of,
            &scenario,
            &shift(50.0),
            None,
            None,
        )
        .expect_err("the scenario cannot be solved for this shift")
        .to_string()
    };

    let already_shifted = message(vec![roll(true), shift(20.0)]);
    assert!(
        already_shifted.contains("already shifts") && already_shifted.contains("USD-OIS"),
        "{already_shifted}"
    );
    let shifted_by_hierarchy = message(vec![OperationSpec::HierarchyCurveParallelBp {
        curve_kind: CurveKind::Discount,
        target: HierarchyTarget {
            path: vec!["Rates".into()],
            tag_filter: None,
        },
        bp: 20.0,
        discount_curve_id: None,
    }]);
    assert!(
        shifted_by_hierarchy.contains("already shifts") && shifted_by_hierarchy.contains("USD-OIS"),
        "{shifted_by_hierarchy}"
    );
    let roll_only = message(vec![roll(false)]);
    assert!(roll_only.contains("apply_shocks"), "{roll_only}");
    Ok(())
}

#[test]
fn horizon_breakeven_to_table_prepends_shift_bp() -> Result<()> {
    use finstack_quant_core::table::TableColumnData;

    let as_of = date!(2025 - 01 - 15);
    let instrument = test_bond(as_of)?;
    let market = test_market(as_of)?;
    let scenario = ScenarioSpec {
        id: "hold".into(),
        operations: vec![OperationSpec::TimeRollForward {
            period: "3M".into(),
            apply_shocks: true,
            roll_mode: TimeRollMode::BusinessDays,
        }],
        ..Default::default()
    };
    let shift = OperationSpec::CurveParallelBp {
        curve_kind: CurveKind::Discount,
        curve_id: "USD-OIS".into(),
        discount_curve_id: None,
        bp: 200.0,
    };
    let breakeven = horizon_breakeven(&instrument, &market, as_of, &scenario, &shift, None, None)?;
    let table = breakeven.to_table()?;
    let result_table = breakeven.result.to_table()?;
    assert_eq!(table.get_row_count(), 1);
    assert_eq!(table.get_columns()[0].name, "shift_bp");
    assert!(matches!(
        &table.get_columns()[0].data,
        TableColumnData::Float64(values) if values.len() == 1 && (values[0] - breakeven.shift_bp).abs() == 0.0
    ));
    let tail_names: Vec<&str> = table.get_columns()[1..]
        .iter()
        .map(|c| c.name.as_str())
        .collect();
    let result_names: Vec<&str> = result_table
        .get_columns()
        .iter()
        .map(|c| c.name.as_str())
        .collect();
    assert_eq!(tail_names, result_names);
    Ok(())
}
