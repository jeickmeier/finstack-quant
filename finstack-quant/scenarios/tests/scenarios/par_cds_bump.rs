//! Par cds bump tests for scenarios.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::Money;
use finstack_quant_scenarios::{
    CurveKind, ExecutionContext, OperationSpec, ScenarioEngine, ScenarioSpec, TenorMatchMode,
};
use finstack_quant_valuations::instruments::Instrument;
use time::Month;
use time::macros::date;

// Independent ISDA daily-integration piecewise intensity controls (0.5/360
// ACT/360 default accrual bias, USNY business-day schedule, 60% LGD).
// Always check market quote delivery separately at full bp precision.
fn check_credit(curve: &HazardCurve, controls: &[(Date, f64, f64)]) {
    let recipe = curve.hazard_calibration().expect("hazard recipe");
    let inputs = recipe.spread_risk_inputs();
    assert_eq!(inputs.len(), controls.len());
    assert_eq!(curve.knots().len(), controls.len());
    for (input, &(date, bp, lambda)) in inputs.iter().zip(controls) {
        assert_eq!(input.pillar_date, date);
        let quote = input.quote["spread_bp"].as_f64().unwrap();
        assert!((quote - bp).abs() < 1e-9, "{date}: quote {quote} vs {bp}");
        let seen = curve.hazard_rate(input.pillar_time).unwrap();
        assert!((seen - lambda).abs() < 1e-6, "{date}: {seen} vs {lambda}");
    }
}

// Independent ISDA daily-integration controls for the unshocked three-pillar curve.
const USD_ANNIVERSARY: &[(Date, f64, f64)] = &[
    (date!(2026 - 01 - 01), 60., 0.0099342712),
    (date!(2028 - 01 - 01), 90., 0.0176388231),
    (date!(2030 - 01 - 01), 120., 0.0286640682),
];

use crate::common::calibrate_hazard_quotes;

fn calibrate_test_hazard(
    base_date: Date,
    discount: &DiscountCurve,
    curve_id: &str,
    recovery_rate: f64,
    spreads: &[(&str, f64)],
) -> HazardCurve {
    calibrate_hazard_quotes(base_date, discount, curve_id, recovery_rate, spreads, false)
}

#[test]
fn test_par_cds_bump_integration() {
    // Setup market with hazard curve and discount curve
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();

    // Keep the discount curve present so the market matches a normal credit setup.
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .knots(vec![(0.0, 1.0), (1.0, 0.95), (5.0, 0.80), (10.0, 0.60)])
        .build()
        .unwrap();

    let hazard = calibrate_test_hazard(
        base_date,
        &discount,
        "USD-CDS",
        0.4,
        &[("1Y", 60.0), ("5Y", 120.0)],
    );
    let original_lambda = hazard.hazard_rate(5.0).unwrap();

    let mut market = MarketContext::new()
        .insert(discount)
        .expect("insert market curve")
        .insert(hazard)
        .expect("insert market curve");

    // Apply 10bp Par CDS bump at 5Y
    let scenario = ScenarioSpec {
        id: "par_cds_bump".into(),
        name: Some("Par CDS Bump".into()),
        description: None,
        operations: vec![OperationSpec::CurveNodeBp {
            curve_kind: CurveKind::ParCDS,
            curve_id: "USD-CDS".into(),
            discount_curve_id: Some("USD-OIS".into()),
            nodes: vec![("5Y".to_string(), 10.0)],
            match_mode: TenorMatchMode::Exact,
        }],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::default();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of: base_date,
    };

    engine
        .apply(&scenario, &mut ctx)
        .expect("Shock application should succeed");

    // Verify result
    let bumped = market.get_hazard("USD-CDS").unwrap();

    // Check lambda at the shocked 5Y node.
    let l_5y = bumped.hazard_rate(5.0).unwrap();

    // A positive direct shock must increase the target hazard intensity.
    check_credit(
        &bumped,
        &[
            (date!(2026 - 01 - 01), 60., 0.0099342712),
            (date!(2030 - 01 - 01), 130., 0.0249616013),
        ],
    );
    assert!((original_lambda - 0.0228041880).abs() < 1e-6);
    assert!(
        l_5y > original_lambda,
        "Hazard rate should increase from Par CDS spread bump: original {}, got {}",
        original_lambda,
        l_5y
    );
}

#[test]
fn test_par_cds_bump_reprices_credit_bond() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let maturity = Date::from_calendar_date(2030, Month::January, 1).unwrap();

    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .knots(vec![(0.0, 1.0), (1.0, 0.97), (5.0, 0.85), (10.0, 0.70)])
        .build()
        .unwrap();

    let hazard = calibrate_test_hazard(
        base_date,
        &discount,
        "USD-CDS",
        0.4,
        &[("1Y", 60.0), ("5Y", 120.0)],
    );

    let market = MarketContext::new()
        .insert(discount)
        .expect("insert market curve")
        .insert(hazard)
        .expect("insert market curve");
    let mut bond = {
    let __issue = base_date;
    let __maturity = maturity;
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id("CREDIT-BOND".into())
            .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
    .expect("bond");
    bond.credit_curve_id = Some("USD-CDS".into());

    let pv_base = bond.value(&market, base_date).expect("base pv").amount();

    let scenario = ScenarioSpec {
        id: "par_cds_parallel".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::CurveParallelBp {
            curve_kind: CurveKind::ParCDS,
            curve_id: "USD-CDS".into(),
            discount_curve_id: Some("USD-OIS".into()),
            bp: 25.0,
        }],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };

    let mut market_after = market;
    let engine = ScenarioEngine::default();
    let mut ctx = ExecutionContext {
        market: &mut market_after,
        model: None,
        instruments: None,
        calendar: None,
        as_of: base_date,
    };
    engine.apply(&scenario, &mut ctx).expect("scenario apply");

    let pv_bumped = bond
        .value(&market_after, base_date)
        .expect("bumped pv")
        .amount();

    // Independent semiannual U.S. corporate cashflows, log-linear
    // discounts, 40% daily fractional recovery of par.
    assert!((pv_base - 1_020_887.445_6).abs() < 0.01, "base {pv_base}");
    assert!(
        (pv_bumped - 1_009_412.981_4).abs() < 0.01,
        "bumped {pv_bumped}"
    );
    check_credit(
        &market_after.get_hazard("USD-CDS").unwrap(),
        &[
            (date!(2026 - 01 - 01), 85., 0.0141115077),
            (date!(2030 - 01 - 01), 145., 0.0269306143),
        ],
    );
    assert!(
        pv_bumped < pv_base,
        "wider par spreads should lower long bond PV: base={pv_base}, bumped={pv_bumped}"
    );
}

/// A time roll combined with a discount bump and a par-CDS bump must succeed
/// even when a discount knot sits exactly on the roll tenor.
///
/// `roll_forward` shifts knot times to `t' = t − dt` and drops only knots with
/// `t' ≤ 0`, so a knot sitting on the roll tenor survives as a tiny positive
/// residual whenever the roll's realized day count does not divide the tenor
/// exactly (a 3M business-day roll of 89/90/91 days leaves `t = 0.25` at
/// `t' = 0.006164 / 0.003425 / 0.000685`).
///
/// The discount bump used to fabricate a synthetic deposit maturing
/// `round(t' · 365.25)` days out — 2, 1 or 0 days for those residuals — while
/// the synthetic index carried a two-business-day settlement lag. The accrual
/// start then landed on or after maturity and schedule construction failed with
/// `Invalid date range: start must be before end`. The bump no longer builds
/// any dates, so residual knots are harmless.
#[test]
fn roll_with_discount_and_par_cds_bump_survives_knot_on_roll_tenor() {
    let base_date = Date::from_calendar_date(2025, Month::January, 15).unwrap();

    // Each roll tenor under test has a discount knot sitting exactly on it.
    // Offline log-interpolated forward discounts at horizon + 2Y after
    // a continuous 100bp bump. First surviving intensity includes the
    // 50bp re-quote. The 1Y roll loses its first CDS pillar.
    for (period, date, expected_df, first_lambda, count) in [
        (
            "1M",
            date!(2025 - 02 - 17),
            0.8919483690045327,
            0.02757499,
            4,
        ),
        (
            "3M",
            date!(2025 - 04 - 15),
            0.8920022195585254,
            0.02757438,
            4,
        ),
        (
            "6M",
            date!(2025 - 07 - 15),
            0.8922279821914056,
            0.02757429,
            4,
        ),
        (
            "1Y",
            date!(2026 - 01 - 15),
            0.8929558594522273,
            0.03222495,
            3,
        ),
    ] {
        let discount = DiscountCurve::builder("USD-OIS")
            .base_date(base_date)
            .day_count(DayCount::Act365F)
            .interp(InterpStyle::LogLinear)
            .extrapolation(ExtrapolationPolicy::Extend)
            .knots(vec![
                (0.0, 1.0),
                (0.08333333333333333, 0.9963),
                (0.25, 0.9888),
                (0.5, 0.9775),
                (1.0, 0.955),
                (2.0, 0.91),
                (3.0, 0.87),
                (5.0, 0.80),
                (10.0, 0.65),
            ])
            .build()
            .unwrap();

        let hazard = calibrate_test_hazard(
            base_date,
            &discount,
            "CORP-HAZARD",
            0.40,
            &[
                ("1Y", 116.639125),
                ("3Y", 134.717567),
                ("5Y", 147.417265),
                ("10Y", 166.063391),
            ],
        );

        let mut market = MarketContext::new()
            .insert(discount)
            .expect("insert market curve")
            .insert(hazard)
            .expect("insert market curve");

        let scenario = ScenarioSpec {
            id: "roll_and_bump".into(),
            name: None,
            description: None,
            operations: vec![
                OperationSpec::TimeRollForward {
                    period: period.into(),
                    apply_shocks: true,
                    roll_mode:
                        finstack_quant_scenarios::TimeRollMode::WeekendsOnlyModifiedFollowing,
                    policy: finstack_quant_scenarios::TimeRollPolicy {
                        fixings: finstack_quant_scenarios::RollFixings::Project,
                        volatility: finstack_quant_scenarios::RollVolatility::Preserve,
                        carry: false,
                        hazard_rolls: vec![finstack_quant_scenarios::HazardRoll {
                            hazard_id: "CORP-HAZARD".into(),
                            discount_curve_id: "USD-OIS".into(),
                            end_date: time::macros::date!(2036 - 06 - 30),
                            max_abs_error: 1e-8,
                            max_days: 4500,
                        }],
                    },
                },
                OperationSpec::CurveParallelBp {
                    curve_kind: CurveKind::Discount,
                    curve_id: "USD-OIS".into(),
                    discount_curve_id: None,
                    bp: 100.0,
                },
                OperationSpec::CurveParallelBp {
                    curve_kind: CurveKind::ParCDS,
                    curve_id: "CORP-HAZARD".into(),
                    discount_curve_id: Some("USD-OIS".into()),
                    bp: 50.0,
                },
            ],
            priority: 0,
            template_lineage: Vec::new(),
            resolution_mode: Default::default(),
        };

        let engine = ScenarioEngine::default();
        let mut ctx = ExecutionContext {
            market: &mut market,
            model: None,
            instruments: None,
            calendar: None,
            as_of: base_date,
        };

        engine
            .apply(&scenario, &mut ctx)
            .unwrap_or_else(|e| panic!("roll {period} + discount bump + par-CDS bump failed: {e}"));

        // The discount bump must still be faithful on the rolled grid.
        let bumped = market.get_discount("USD-OIS").unwrap();
        assert_eq!(bumped.base_date(), date);
        let df = bumped.df(2.).unwrap();
        assert!((df - expected_df).abs() < 1e-12, "{period} DF {df}");
        let rolled = market.get_hazard("CORP-HAZARD").unwrap();
        assert_eq!(rolled.base_date(), date);
        let inputs = rolled.hazard_calibration().unwrap().spread_risk_inputs();
        assert_eq!(inputs.len(), count);
        let seen = rolled.hazard_rate(inputs[0].pillar_time).unwrap();
        assert!(
            (seen - first_lambda).abs() < 1e-6,
            "{period} intensity {seen}"
        );
    }
}

fn par_cds_market() -> (finstack_quant_core::dates::Date, MarketContext) {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .knots(vec![(0.0, 1.0), (1.0, 0.95), (5.0, 0.80), (10.0, 0.60)])
        .build()
        .unwrap();
    let hazard = calibrate_test_hazard(
        base_date,
        &discount,
        "USD-CDS",
        0.4,
        &[("1Y", 60.0), ("5Y", 120.0)],
    );
    (
        base_date,
        MarketContext::new()
            .insert(discount)
            .expect("insert market curve")
            .insert(hazard)
            .expect("insert market curve"),
    )
}

fn apply_par_cds(
    market: &mut MarketContext,
    as_of: Date,
    spec: &ScenarioSpec,
) -> finstack_quant_scenarios::ApplicationReport {
    let engine = ScenarioEngine::default();
    let mut ctx = ExecutionContext {
        market,
        model: None,
        instruments: None,
        calendar: None,
        as_of,
    };
    engine.apply(spec, &mut ctx).expect("apply")
}

#[test]
fn standalone_par_cds_reports_bind_request_and_shock_to_the_delivered_fit() {
    use finstack_quant_scenarios::{ApplicationReport, ShockMagnitude};
    // Independent SCENARIOS-007 daily Gauss–Legendre integration on the
    // two anniversary pillars, 40% recovery and the stated USD-OIS knots.
    for (op, controls) in [
        (
            OperationSpec::CurveParallelBp {
                curve_kind: CurveKind::ParCDS,
                curve_id: "USD-CDS".into(),
                discount_curve_id: Some("USD-OIS".into()),
                bp: 10.0,
            },
            [
                (date!(2026 - 01 - 01), 70., 0.0115900123603),
                (date!(2030 - 01 - 01), 130., 0.0244737691941),
            ],
        ),
        (
            OperationSpec::CurveNodeBp {
                curve_kind: CurveKind::ParCDS,
                curve_id: "USD-CDS".into(),
                discount_curve_id: Some("USD-OIS".into()),
                nodes: vec![("5Y".into(), 10.0)],
                match_mode: TenorMatchMode::Exact,
            },
            [
                (date!(2026 - 01 - 01), 60., 0.0099342711970),
                (date!(2030 - 01 - 01), 130., 0.0249616012855),
            ],
        ),
    ] {
        let (as_of, mut market) = par_cds_market();
        let spec = regression_scenario("credit-report", vec![op]);
        let report = apply_par_cds(&mut market, as_of, &spec);
        check_credit(&market.get_hazard("USD-CDS").unwrap(), &controls);
        let wire = serde_json::to_string(&report).unwrap();
        let mut altered: ApplicationReport = serde_json::from_str(&wire).unwrap();
        let change = altered.actions[0].curve.as_mut().unwrap();
        assert!((change.par_spreads[1].delta_bp - 10.0).abs() < 1e-8);
        // The request and the reported magnitude agree with each other
        // after the edit. The retained fit still delivered only +10 bp.
        match (&mut change.request, &mut altered.applied_shocks[0].shock) {
            (OperationSpec::CurveParallelBp { bp, .. }, ShockMagnitude::Uniform { value, .. }) => {
                *bp = 20.0;
                *value = 20.0;
            }
            (
                OperationSpec::CurveNodeBp { nodes, .. },
                ShockMagnitude::Nodes {
                    nodes: reported, ..
                },
            ) => {
                nodes[0].1 = 20.0;
                reported[0].value = 20.0;
            }
            _ => panic!("missing par-CDS shock"),
        }
        let error = altered.validate_evidence().unwrap_err();
        assert!(error.to_string().contains("hazard replay quote"), "{error}");
        let wire = serde_json::to_string(&altered).unwrap();
        let error = serde_json::from_str::<ApplicationReport>(&wire).unwrap_err();
        assert!(error.to_string().contains("hazard replay quote"), "{error}");
    }
}

#[test]
fn par_cds_bump_rejects_uncalibrated_hazard_curve() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .knots(vec![(0.0, 1.0), (5.0, 0.80)])
        .build()
        .unwrap();
    let hazard = HazardCurve::builder("USD-CDS")
        .base_date(base_date)
        .day_count(DayCount::Act365F)
        .recovery_rate(0.4)
        .knots(vec![(1.0, 0.01), (5.0, 0.02)])
        .build()
        .unwrap();
    let mut market = MarketContext::new()
        .insert(discount)
        .expect("insert market curve")
        .insert(hazard)
        .expect("insert market curve");
    let scenario = regression_scenario(
        "reject-uncalibrated",
        vec![OperationSpec::CurveParallelBp {
            curve_kind: CurveKind::ParCDS,
            curve_id: "USD-CDS".into(),
            discount_curve_id: Some("USD-OIS".into()),
            bp: 25.0,
        }],
    );
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of: base_date,
    };
    let error = ScenarioEngine::default()
        .apply(&scenario, &mut ctx)
        .expect_err("a spread shock needs a calibration recipe");
    assert!(
        error.to_string().contains("no lossless calibration recipe"),
        "{error}"
    );
}

#[test]
fn par_cds_shock_rejects_an_uncalibrated_curve_at_every_recovery() {
    use finstack_quant_core::market_data::bumps::{BumpSpec, Bumpable};
    let origin = date!(2025 - 01 - 02);
    for recovery in [0.0, 0.4, 0.8] {
        let curve = HazardCurve::builder("ACME-HZD")
            .base_date(origin)
            .day_count(DayCount::Act365F)
            .recovery_rate(recovery)
            .knots([(1.0, 0.02), (5.0, 0.02)])
            .build()
            .expect("hazard");

        // Direct intensity bumps shift hazard intensity directly (+10bp = +0.001)
        // independent of recovery rate, never scaling by 1/(1-R).
        let direct = curve
            .apply_bump(BumpSpec::parallel_bp(10.0))
            .expect("direct intensity bump");
        let direct_rate = direct.hazard_rate(5.0).expect("hazard rate");
        assert!(
            (direct_rate - 0.021).abs() < 1e-12,
            "R={recovery}: direct intensity bump should add 0.001, got {direct_rate}"
        );

        let discount = DiscountCurve::builder("USD-OIS")
            .base_date(origin)
            .day_count(DayCount::Act365F)
            .interp(InterpStyle::LogLinear)
            .extrapolation(ExtrapolationPolicy::Extend)
            .knots(vec![(0.0, 1.0), (5.0, 0.80)])
            .build()
            .expect("discount");
        let mut market = MarketContext::new()
            .insert(discount)
            .expect("insert market curve")
            .insert(curve)
            .expect("insert market curve");
        let spec = ScenarioSpec {
            id: "spread-units".into(),
            operations: vec![OperationSpec::CurveParallelBp {
                curve_kind: CurveKind::ParCDS,
                curve_id: "ACME-HZD".into(),
                discount_curve_id: Some("USD-OIS".into()),
                bp: 10.0,
            }],
            ..Default::default()
        };
        let mut ctx = ExecutionContext {
            market: &mut market,
            model: None,
            instruments: None,
            calendar: None,
            as_of: origin,
        };
        let error = ScenarioEngine::default()
            .apply(&spec, &mut ctx)
            .expect_err("a spread shock needs a calibration recipe");
        assert!(
            error.to_string().contains("no lossless calibration recipe"),
            "R={recovery}: {error}"
        );
    }
}

#[test]
fn default_engine_solves_to_par_without_explicit_provider_wiring() {
    use finstack_quant_calibration::api::{engine, schema::CalibrationEnvelope};
    let envelope: CalibrationEnvelope = serde_json::from_str(include_str!(
        "../../../calibration/examples/market_bootstrap/03_single_name_hazard.json"
    ))
    .unwrap();
    let calibrated = engine::calibrate(&envelope).expect("source calibration");
    let mut market = MarketContext::try_from(calibrated.result.final_market).unwrap();
    let base = market.get_hazard("ISSUER-A-CDS").unwrap().base_date();
    let before = market
        .get_hazard("ISSUER-A-CDS")
        .unwrap()
        .hazard_rate(5.0)
        .unwrap();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of: base,
    };
    ScenarioEngine::default()
        .apply(
            &regression_scenario(
                "solve",
                vec![OperationSpec::CurveParallelBp {
                    curve_kind: CurveKind::ParCDS,
                    curve_id: "ISSUER-A-CDS".into(),
                    discount_curve_id: Some("USD-OIS".into()),
                    bp: 25.0,
                }],
            ),
            &mut ctx,
        )
        .expect("the default engine carries a recalibration provider");

    let after = market
        .get_hazard("ISSUER-A-CDS")
        .unwrap()
        .hazard_rate(5.0)
        .unwrap();
    // Independent chained USD-SOFR-OIS bootstrap + ISDA CDS bootstrap.
    assert!((before - 0.0276907065).abs() < 1e-6, "base {before}");
    assert!((after - 0.0319035811).abs() < 1e-6, "shocked {after}");
    assert_eq!(
        recipe_spreads(&market.get_hazard("ISSUER-A-CDS").unwrap()),
        [105., 135., 155., 170., 180.]
    );
    assert!(after > before, "{after} vs {before}");
}

#[test]
fn sequential_same_curve_first_order_ops_compound() {
    let (base_date, market) = par_cds_market();
    let engine = ScenarioEngine::default();

    let once = ScenarioSpec {
        id: "once".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::CurveParallelBp {
            curve_kind: CurveKind::ParCDS,
            curve_id: "USD-CDS".into(),
            discount_curve_id: Some("USD-OIS".into()),
            bp: 25.0,
        }],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };
    let twice = ScenarioSpec {
        id: "twice".into(),
        name: None,
        description: None,
        operations: vec![
            OperationSpec::CurveParallelBp {
                curve_kind: CurveKind::ParCDS,
                curve_id: "USD-CDS".into(),
                discount_curve_id: Some("USD-OIS".into()),
                bp: 25.0,
            },
            OperationSpec::CurveParallelBp {
                curve_kind: CurveKind::ParCDS,
                curve_id: "USD-CDS".into(),
                discount_curve_id: Some("USD-OIS".into()),
                bp: 25.0,
            },
        ],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };

    let mut once_market = market.clone();
    let mut twice_market = market;
    let mut ctx = ExecutionContext {
        market: &mut once_market,
        model: None,
        instruments: None,
        calendar: None,
        as_of: base_date,
    };
    engine.apply(&once, &mut ctx).expect("once");
    let mut ctx = ExecutionContext {
        market: &mut twice_market,
        model: None,
        instruments: None,
        calendar: None,
        as_of: base_date,
    };
    engine.apply(&twice, &mut ctx).expect("twice");

    let h_once = once_market
        .get_hazard("USD-CDS")
        .unwrap()
        .hazard_rate(5.0)
        .unwrap();
    let h_twice = twice_market
        .get_hazard("USD-CDS")
        .unwrap()
        .hazard_rate(5.0)
        .unwrap();
    check_credit(
        &once_market.get_hazard("USD-CDS").unwrap(),
        &[
            (date!(2026 - 01 - 01), 85., 0.0140736398),
            (date!(2030 - 01 - 01), 145., 0.0269782290),
        ],
    );
    check_credit(
        &twice_market.get_hazard("USD-CDS").unwrap(),
        &[
            (date!(2026 - 01 - 01), 110., 0.0182130607),
            (date!(2030 - 01 - 01), 170., 0.0311525640),
        ],
    );
    assert!(
        h_twice > h_once,
        "second sequential bump must not reuse the first cached curve: once={h_once} twice={h_twice}"
    );
}

#[test]
fn two_independent_par_cds_curves_match_separate_applies() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .knots(vec![(0.0, 1.0), (1.0, 0.95), (5.0, 0.80), (10.0, 0.60)])
        .build()
        .unwrap();
    let ig = calibrate_test_hazard(
        base_date,
        &discount,
        "IG",
        0.4,
        &[("1Y", 60.0), ("5Y", 120.0)],
    );
    let hy = calibrate_test_hazard(
        base_date,
        &discount,
        "HY",
        0.3,
        &[("1Y", 350.0), ("5Y", 490.0)],
    );
    // Independent midpoint integration at 16 slices per civil day on
    // these log-linear discount knots. Following quarterly payments,
    // 2025-01-06 rebate and the historical ACT/360 half-day convention
    // under review in SCENARIOS-007. IG and HY use 60% and 70% LGD.
    check_credit(
        &hy,
        &[
            (date!(2026 - 01 - 01), 350., 0.04967437013717557),
            (date!(2030 - 01 - 01), 490., 0.0762074756253952),
        ],
    );
    let market = MarketContext::new()
        .insert(discount)
        .expect("insert market curve")
        .insert(ig)
        .expect("insert market curve")
        .insert(hy)
        .expect("insert market curve");

    let together = ScenarioSpec {
        id: "both".into(),
        name: None,
        description: None,
        operations: vec![
            OperationSpec::CurveParallelBp {
                curve_kind: CurveKind::ParCDS,
                curve_id: "IG".into(),
                discount_curve_id: Some("USD-OIS".into()),
                bp: 10.0,
            },
            OperationSpec::CurveParallelBp {
                curve_kind: CurveKind::ParCDS,
                curve_id: "HY".into(),
                discount_curve_id: Some("USD-OIS".into()),
                bp: 25.0,
            },
        ],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };
    let mut combined = market.clone();
    apply_par_cds(&mut combined, base_date, &together);
    check_credit(
        &combined.get_hazard("IG").unwrap(),
        &[
            (date!(2026 - 01 - 01), 70., 0.011590012360365165),
            (date!(2030 - 01 - 01), 130., 0.024473769194315764),
        ],
    );
    check_credit(
        &combined.get_hazard("HY").unwrap(),
        &[
            (date!(2026 - 01 - 01), 375., 0.053222827855535115),
            (date!(2030 - 01 - 01), 515., 0.07981677372509921),
        ],
    );

    let mut only_ig = market.clone();
    apply_par_cds(
        &mut only_ig,
        base_date,
        &ScenarioSpec {
            id: "ig".into(),
            name: None,
            description: None,
            operations: vec![together.operations[0].clone()],
            priority: 0,
            template_lineage: Vec::new(),
            resolution_mode: Default::default(),
        },
    );
    let mut only_hy = market;
    apply_par_cds(
        &mut only_hy,
        base_date,
        &ScenarioSpec {
            id: "hy".into(),
            name: None,
            description: None,
            operations: vec![together.operations[1].clone()],
            priority: 0,
            template_lineage: Vec::new(),
            resolution_mode: Default::default(),
        },
    );

    assert!(
        (combined.get_hazard("IG").unwrap().hazard_rate(5.0).unwrap()
            - only_ig.get_hazard("IG").unwrap().hazard_rate(5.0).unwrap())
        .abs()
            < 1e-12
    );
    assert!(
        (combined.get_hazard("HY").unwrap().hazard_rate(5.0).unwrap()
            - only_hy.get_hazard("HY").unwrap().hazard_rate(5.0).unwrap())
        .abs()
            < 1e-12
    );
}

// Independent chained USD-SOFR-OIS bootstrap + ISDA CDS horizon requoting
// and survival rebased at the horizon. The separate cache comparisons use
// numerical precision only.
fn check_issuer_horizon(curve: &HazardCurve, date: Date, controls: &[(Date, f64, f64)]) {
    assert_eq!(curve.base_date(), date);
    let inputs = curve.hazard_calibration().unwrap().spread_risk_inputs();
    assert_eq!(inputs.len(), controls.len());
    for (input, &(pillar, bp, sp)) in inputs.iter().zip(controls) {
        assert_eq!(input.pillar_date, pillar);
        let quote = input.quote["spread_bp"].as_f64().unwrap();
        assert!(
            (quote - bp).abs() < 1e-4,
            "{date} at {pillar}: quote {quote} vs {bp}"
        );
        let actual = curve.sp_on_date(pillar).unwrap();
        assert!(
            (actual - sp).abs() < 1e-6,
            "{date} at {pillar}: survival {actual} vs {sp}"
        );
    }
}

const ONE_MONTH: &[(Date, f64, f64)] = &[
    (date!(2027 - 06 - 20), 79.98072429, 0.986225794),
    (date!(2029 - 06 - 20), 110.91684486, 0.944481292),
    (date!(2031 - 06 - 20), 130.98444950, 0.892909543),
    (date!(2033 - 06 - 20), 145.97628373, 0.836422576),
    (date!(2036 - 06 - 20), 155.86615855, 0.760379426),
];
const TWO_YEARS: &[(Date, f64, f64)] = &[
    (date!(2029 - 06 - 20), 128.51064032, 0.976149793),
    (date!(2031 - 06 - 20), 152.27513979, 0.922848841),
    (date!(2033 - 06 - 20), 166.87949620, 0.864467863),
    (date!(2036 - 06 - 20), 173.58135123, 0.785874984),
];

#[test]
fn solve_to_par_after_roll_requotes_surviving_pillars_at_the_horizon() {
    use finstack_quant_calibration::{
        api::{engine, schema::CalibrationEnvelope},
        recalibration::CachedRecalibrationProvider,
    };
    use std::sync::Arc;
    let envelope: CalibrationEnvelope = serde_json::from_str(include_str!(
        "../../../calibration/examples/market_bootstrap/03_single_name_hazard.json"
    ))
    .unwrap();
    let calibrated = engine::calibrate(&envelope).expect("source calibration");
    let source = MarketContext::try_from(calibrated.result.final_market).unwrap();
    let original = source.get_hazard("ISSUER-A-CDS").unwrap();
    let base = original.base_date();
    let engine = ScenarioEngine::default()
        .with_recalibration_factory(|| Arc::new(CachedRecalibrationProvider::default()));
    // Horizon par quotes of each case, in case order. The cases come in
    // pairs that differ only in the par-CDS shock (0 bp, then +25 bp).
    let mut horizon_pars = Vec::new();
    for (period, date, discount_bp, bp, controls) in [
        ("1M", date!(2026 - 06 - 08), 0., 0., ONE_MONTH),
        (
            "1M",
            date!(2026 - 06 - 08),
            0.,
            25.,
            &[
                (date!(2027 - 06 - 20), 104.98072429, 0.981959247),
                (date!(2029 - 06 - 20), 135.91684486, 0.932480944),
                (date!(2031 - 06 - 20), 155.98444950, 0.874070806),
                (date!(2033 - 06 - 20), 170.97628373, 0.811702659),
                (date!(2036 - 06 - 20), 180.86615855, 0.728370912),
            ][..],
        ),
        ("2Y", date!(2028 - 05 - 08), 0., 0., TWO_YEARS),
        (
            "2Y",
            date!(2028 - 05 - 08),
            0.,
            25.,
            &[
                (date!(2029 - 06 - 20), 153.51064032, 0.971576411),
                (date!(2031 - 06 - 20), 177.27513979, 0.910807566),
                (date!(2033 - 06 - 20), 191.87949620, 0.845947248),
                (date!(2036 - 06 - 20), 198.58135123, 0.759284145),
            ][..],
        ),
        (
            "1M",
            date!(2026 - 06 - 08),
            25.,
            0.,
            &[
                (date!(2027 - 06 - 20), 79.98072429, 0.986230261),
                (date!(2029 - 06 - 20), 110.91684486, 0.944477632),
                (date!(2031 - 06 - 20), 130.98444950, 0.892852755),
                (date!(2033 - 06 - 20), 145.97628373, 0.836261789),
                (date!(2036 - 06 - 20), 155.86615855, 0.760086718),
            ][..],
        ),
        (
            "1M",
            date!(2026 - 06 - 08),
            25.,
            25.,
            &[
                (date!(2027 - 06 - 20), 104.98072429, 0.981965084),
                (date!(2029 - 06 - 20), 135.91684486, 0.932481060),
                (date!(2031 - 06 - 20), 155.98444950, 0.874020341),
                (date!(2033 - 06 - 20), 170.97628373, 0.811551524),
                (date!(2036 - 06 - 20), 180.86615855, 0.728093800),
            ][..],
        ),
    ] {
        let mut market = source.clone();
        let scenario = regression_scenario(
            "roll-credit",
            vec![
                OperationSpec::TimeRollForward {
                    period: period.into(),
                    apply_shocks: true,
                    roll_mode: finstack_quant_scenarios::TimeRollMode::CalendarDays,
                    policy: finstack_quant_scenarios::TimeRollPolicy {
                        fixings: finstack_quant_scenarios::RollFixings::Project,
                        volatility: finstack_quant_scenarios::RollVolatility::Preserve,
                        carry: false,
                        hazard_rolls: vec![finstack_quant_scenarios::HazardRoll {
                            hazard_id: "ISSUER-A-CDS".into(),
                            discount_curve_id: "USD-OIS".into(),
                            end_date: time::macros::date!(2036 - 06 - 30),
                            max_abs_error: 1e-8,
                            max_days: 4500,
                        }],
                    },
                },
                OperationSpec::CurveParallelBp {
                    curve_kind: CurveKind::Discount,
                    curve_id: "USD-OIS".into(),
                    discount_curve_id: None,
                    bp: discount_bp,
                },
                OperationSpec::CurveParallelBp {
                    curve_kind: CurveKind::ParCDS,
                    curve_id: "ISSUER-A-CDS".into(),
                    discount_curve_id: Some("USD-OIS".into()),
                    bp,
                },
            ],
        );
        let mut ctx = ExecutionContext {
            market: &mut market,
            model: None,
            instruments: None,
            calendar: None,
            as_of: base,
        };
        let report = engine
            .apply(&scenario, &mut ctx)
            .expect("horizon credit scenario");
        let mut independent = source.clone();
        let mut independent_ctx = ExecutionContext {
            market: &mut independent,
            model: None,
            instruments: None,
            calendar: None,
            as_of: base,
        };
        ScenarioEngine::default()
            .with_recalibration_factory(|| Arc::new(CachedRecalibrationProvider::default()))
            .apply(&scenario, &mut independent_ctx)
            .expect("uncached horizon scenario");
        let fresh = independent.get_hazard("ISSUER-A-CDS").unwrap();
        let actual = ctx.market.get_hazard("ISSUER-A-CDS").unwrap();
        check_issuer_horizon(&actual, date, controls);
        check_issuer_horizon(&fresh, date, controls);
        // Cache parity, separate from the independent financial controls.
        for (t, _) in fresh.iter_knots() {
            assert!(
                (actual.sp(t).unwrap() - fresh.sp(t).unwrap()).abs() < 1e-12,
                "cache must honor discount dependencies"
            );
        }
        let horizon = ctx.as_of;
        let curve = market.get_hazard("ISSUER-A-CDS").unwrap();
        let recipe = curve.hazard_calibration().expect("fresh horizon recipe");
        assert_eq!(recipe.hazard_params()["base_date"], horizon.to_string());
        assert!(
            recipe
                .calibration_inputs()
                .iter()
                .all(|input| input.pillar_date > horizon)
        );
        let delivery = &report
            .actions
            .last()
            .unwrap()
            .curve
            .as_ref()
            .unwrap()
            .par_spreads;
        assert_eq!(delivery.len(), controls.len());
        for (row, input) in delivery.iter().zip(recipe.spread_risk_inputs()) {
            assert_eq!(row.pillar_date, input.pillar_date);
            assert_eq!(row.after_bp, input.quote["spread_bp"].as_f64().unwrap());
        }
        horizon_pars.push(delivery.clone());
        // The returned recipe is usable by a subsequent independent request.
        let repeat = regression_scenario(
            "repeat",
            vec![OperationSpec::CurveParallelBp {
                curve_kind: CurveKind::ParCDS,
                curve_id: "ISSUER-A-CDS".into(),
                discount_curve_id: Some("USD-OIS".into()),
                bp: 0.0,
            }],
        );
        let mut ctx = ExecutionContext {
            market: &mut market,
            model: None,
            instruments: None,
            calendar: None,
            as_of: horizon,
        };
        engine.apply(&repeat, &mut ctx).expect("independent replay");
        check_issuer_horizon(&market.get_hazard("ISSUER-A-CDS").unwrap(), date, controls);
    }
    // Quote-space delivery is exact: on the same roll and discount shock, the
    // +25 bp case requotes every surviving pillar exactly 25 bp above the
    // unshocked case. The literal controls above carry a model budget; this
    // one does not.
    assert_eq!(horizon_pars.len(), 6);
    for pair in horizon_pars.as_chunks::<2>().0 {
        let (unshocked, shocked) = (&pair[0], &pair[1]);
        assert_eq!(unshocked.len(), shocked.len());
        for (base, bumped) in unshocked.iter().zip(shocked) {
            assert_eq!(base.pillar_date, bumped.pillar_date);
            assert_eq!(base.delta_bp, 0.0);
            assert_eq!(base.after_bp, bumped.before_bp);
            assert!(
                (bumped.delta_bp - 25.0).abs() < 1e-8,
                "+25 bp par shock delivered {bumped:?} from {base:?}"
            );
        }
    }
}

#[test]
fn standalone_roll_preserves_calibrated_hazard_for_a_later_zero_spread_shock() {
    use finstack_quant_calibration::{
        api::{engine, schema::CalibrationEnvelope},
        recalibration::CachedRecalibrationProvider,
    };
    use std::sync::Arc;

    let envelope: CalibrationEnvelope = serde_json::from_str(include_str!(
        "../../../calibration/examples/market_bootstrap/03_single_name_hazard.json"
    ))
    .expect("calibration fixture");
    let calibrated = engine::calibrate(&envelope).expect("source calibration");
    let source = MarketContext::try_from(calibrated.result.final_market).expect("source market");
    let original = source.get_hazard("ISSUER-A-CDS").expect("source hazard");
    let base = original.base_date();
    let engine = ScenarioEngine::default()
        .with_recalibration_factory(|| Arc::new(CachedRecalibrationProvider::default()));
    for (period, apply_shocks, date, controls) in [
        ("1M", false, date!(2026 - 06 - 08), ONE_MONTH),
        ("2Y", true, date!(2028 - 05 - 08), TWO_YEARS),
    ] {
        let unrelated_discount = DiscountCurve::builder("EUR-OIS")
            .base_date(base)
            .knots([(0.0, 1.0), (10.0, 0.8)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("second discount curve");
        let mut market = source
            .clone()
            .insert(unrelated_discount)
            .expect("insert market curve");
        let mut ctx = ExecutionContext {
            market: &mut market,
            model: None,
            instruments: None,
            calendar: None,
            as_of: base,
        };
        engine
            .apply(
                &regression_scenario(
                    "standalone-roll",
                    vec![OperationSpec::TimeRollForward {
                        period: period.into(),
                        apply_shocks,
                        roll_mode: finstack_quant_scenarios::TimeRollMode::CalendarDays,
                        policy: finstack_quant_scenarios::TimeRollPolicy {
                            fixings: finstack_quant_scenarios::RollFixings::Project,
                            volatility: finstack_quant_scenarios::RollVolatility::Preserve,
                            carry: false,
                            hazard_rolls: vec![finstack_quant_scenarios::HazardRoll {
                                hazard_id: "ISSUER-A-CDS".into(),
                                discount_curve_id: "USD-OIS".into(),
                                end_date: time::macros::date!(2036 - 06 - 30),
                                max_abs_error: 1e-8,
                                max_days: 4500,
                            }],
                        },
                    }],
                ),
                &mut ctx,
            )
            .expect("standalone roll");
        let horizon = ctx.as_of;
        let rolled = ctx
            .market
            .get_hazard("ISSUER-A-CDS")
            .expect("rolled hazard");
        let recipe = rolled.hazard_calibration().expect("usable horizon recipe");
        assert_eq!(recipe.hazard_params()["base_date"], horizon.to_string());
        assert_eq!(recipe.hazard_params()["discount_curve_id"], "USD-OIS");
        assert!(
            recipe
                .calibration_inputs()
                .iter()
                .all(|input| input.pillar_date > horizon)
        );
        check_issuer_horizon(&rolled, date, controls);
        engine
            .apply(
                &regression_scenario(
                    "later-zero-spread",
                    vec![OperationSpec::CurveParallelBp {
                        curve_kind: CurveKind::ParCDS,
                        curve_id: "ISSUER-A-CDS".into(),
                        discount_curve_id: Some("USD-OIS".into()),
                        bp: 0.0,
                    }],
                ),
                &mut ctx,
            )
            .expect("independent horizon replay");
        let replayed = ctx
            .market
            .get_hazard("ISSUER-A-CDS")
            .expect("replayed hazard");
        check_issuer_horizon(&replayed, date, controls);
        for (t, _) in rolled.iter_knots() {
            assert!((rolled.sp(t).unwrap() - replayed.sp(t).unwrap()).abs() < 1e-8);
        }
        // Check transport and the external conditional probabilities at
        // the same precision. Independent cross-check outside this test:
        // on the 731-day flat-intensity segment starting 2027-06-20 the
        // second horizon is day 323. Log-linear survival through ONE_MONTH
        // gives 0.9675577439176465 there. Dividing its last four controls
        // by that value gives 0.976149793578, 0.922848841439,
        // 0.864467863813 and 0.785874983462, within 1e-9 of TWO_YEARS.
        let conditioned = original.condition(horizon).unwrap();
        for &(pillar, _, reference) in controls {
            let cond_sp = conditioned.sp_on_date(pillar).unwrap();
            let actual = rolled.sp_on_date(pillar).unwrap();
            assert!(
                (actual - reference).abs() < 1e-8,
                "{period} independent survival at {pillar}: {actual} vs {reference}"
            );
            assert!(
                (actual - cond_sp).abs() < 1e-8,
                "{period} conditional survival mismatch at {pillar}"
            );
        }
    }
}

#[test]
fn default_provider_replays_calibrated_hazard_rolls_without_explicit_wiring() {
    use finstack_quant_calibration::api::{engine, schema::CalibrationEnvelope};
    use finstack_quant_core::market_data::scalars::MarketScalar;

    let envelope: CalibrationEnvelope = serde_json::from_str(include_str!(
        "../../../calibration/examples/market_bootstrap/03_single_name_hazard.json"
    ))
    .expect("calibration fixture");
    let calibrated = engine::calibrate(&envelope).expect("source calibration");
    let source = MarketContext::try_from(calibrated.result.final_market)
        .expect("source market")
        .insert_price(
            "SPOT",
            MarketScalar::equity_quote(100.0, finstack_quant_core::currency::Currency::USD)
                .expect("valid scalar"),
        );
    let original = source.get_hazard("ISSUER-A-CDS").expect("hazard");
    let base = original.base_date();
    // `ScenarioEngine::default()` is given no provider: it carries the default one,
    // so a calibrated hazard keeps a usable recipe at the horizon instead of
    // failing or losing it, with or without further shocks.
    for roll_only in [false, true] {
        let mut market = source.clone();
        let mut ctx = ExecutionContext {
            market: &mut market,
            model: None,
            instruments: None,
            calendar: None,
            as_of: base,
        };
        let mut operations = vec![OperationSpec::TimeRollForward {
            period: "1M".into(),
            apply_shocks: true,
            roll_mode: finstack_quant_scenarios::TimeRollMode::CalendarDays,
            policy: finstack_quant_scenarios::TimeRollPolicy {
                fixings: finstack_quant_scenarios::RollFixings::Project,
                volatility: finstack_quant_scenarios::RollVolatility::Preserve,
                carry: false,
                hazard_rolls: vec![finstack_quant_scenarios::HazardRoll {
                    hazard_id: "ISSUER-A-CDS".into(),
                    discount_curve_id: "USD-OIS".into(),
                    end_date: time::macros::date!(2036 - 06 - 30),
                    max_abs_error: 1e-8,
                    max_days: 4500,
                }],
            },
        }];
        if !roll_only {
            operations.push(OperationSpec::EquityPricePct {
                ids: vec!["SPOT".into()],
                pct: 10.0,
            });
        }
        ScenarioEngine::default()
            .apply(
                &regression_scenario("default-provider-roll", operations),
                &mut ctx,
            )
            .expect("default engine replays calibrated hazards");
        let horizon = ctx.as_of;
        assert!(horizon > base);
        let rolled = ctx
            .market
            .get_hazard("ISSUER-A-CDS")
            .expect("rolled hazard");
        let recipe = rolled.hazard_calibration().expect("usable horizon recipe");
        assert_eq!(recipe.hazard_params()["base_date"], horizon.to_string());
        check_issuer_horizon(&rolled, date!(2026 - 06 - 08), ONE_MONTH);
    }
}

#[test]
fn zero_day_business_rolls_preserve_recipes_and_allow_subsequent_shocks_without_replay() {
    use finstack_quant_calibration::{
        api::{engine, schema::CalibrationEnvelope},
        recalibration::CachedRecalibrationProvider,
    };
    use finstack_quant_core::market_data::context::MarketContextState;
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use std::sync::Arc;
    use time::macros::date;

    // Jan 31 is Saturday: ModifiedFollowing would cross into February, so it
    // selects Friday Jan 30 and produces a genuine zero-day forward roll.
    let fixture =
        include_str!("../../../calibration/examples/market_bootstrap/03_single_name_hazard.json")
            .replace("2026-05-08", "2026-01-30");
    let envelope: CalibrationEnvelope =
        serde_json::from_str(&fixture).expect("dated calibration fixture");
    let calibrated = engine::calibrate(&envelope).expect("source calibration");
    let source = MarketContext::try_from(calibrated.result.final_market)
        .expect("source market")
        .insert_price(
            "SPOT",
            MarketScalar::equity_quote(100.0, finstack_quant_core::currency::Currency::USD)
                .expect("valid scalar"),
        );
    let base = date!(2026 - 01 - 30);
    let original_hazard = source.get_hazard("ISSUER-A-CDS").expect("source hazard");
    let original_discount = source.get_discount("USD-OIS").expect("source discount");
    assert_eq!(original_hazard.base_date(), base);
    let original_recipe = original_hazard
        .hazard_calibration()
        .expect("source recipe")
        .clone();

    for with_provider in [false, true] {
        for (apply_shocks, expected, applied) in [(false, 100., 1), (true, 110., 2)] {
            let mut market = source.clone();
            let mut ctx = ExecutionContext {
                market: &mut market,
                model: None,
                instruments: None,
                calendar: None,
                as_of: base,
            };
            let scenario_engine = if with_provider {
                ScenarioEngine::default()
                    .with_recalibration_factory(|| Arc::new(CachedRecalibrationProvider::default()))
            } else {
                ScenarioEngine::default()
            };
            let mut ops = vec![OperationSpec::TimeRollForward {
                period: "1D".into(),
                apply_shocks,
                roll_mode: finstack_quant_scenarios::TimeRollMode::WeekendsOnlyModifiedFollowing,
                policy: finstack_quant_scenarios::TimeRollPolicy {
                    fixings: finstack_quant_scenarios::RollFixings::Preserve,
                    volatility: finstack_quant_scenarios::RollVolatility::Preserve,
                    carry: false,
                    hazard_rolls: vec![],
                },
            }];
            if apply_shocks {
                ops.push(OperationSpec::EquityPricePct {
                    ids: vec!["SPOT".into()],
                    pct: 10.0,
                });
            }
            let report = scenario_engine
                .apply(&regression_scenario("zero-day-roll", ops), &mut ctx)
                .expect("zero-day roll needs no replay");
            let roll = report.time_roll.expect("roll report");
            assert_eq!((roll.old_date, roll.new_date, roll.days), (base, base, 0));
            assert!(roll.instrument_carry.is_empty());
            assert_eq!(ctx.as_of, base);
            assert!(!report.changes.as_of_changed);
            let hazard = ctx.market.get_hazard("ISSUER-A-CDS").expect("hazard");
            assert!(
                Arc::ptr_eq(&hazard, &original_hazard),
                "zero-day roll must not rebuild hazards"
            );
            assert_eq!(hazard.hazard_calibration(), Some(&original_recipe));
            assert!(
                Arc::ptr_eq(
                    &ctx.market.get_discount("USD-OIS").expect("discount"),
                    &original_discount
                ),
                "zero-day roll must not rebuild discounts"
            );
            assert!(
                ctx.market
                    .get_price("SPOT")
                    .expect("spot")
                    .get_equity_quote()
                    .is_some_and(|spot| (spot - expected).abs() < 1e-12)
            );
            assert_eq!(report.operations_applied, applied);
        }
    }
    let mut market = source;
    let original_snapshot = serde_json::to_value(
        MarketContextState::try_from(&market).expect("coherent market snapshot"),
    )
    .expect("snapshot");
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of: base,
    };
    let report = ScenarioEngine::default()
        .apply(
            &regression_scenario(
                "no-op-roll",
                vec![OperationSpec::TimeRollForward {
                    period: "1D".into(),
                    apply_shocks: true,
                    roll_mode:
                        finstack_quant_scenarios::TimeRollMode::WeekendsOnlyModifiedFollowing,
                    policy: finstack_quant_scenarios::TimeRollPolicy {
                        fixings: finstack_quant_scenarios::RollFixings::Preserve,
                        volatility: finstack_quant_scenarios::RollVolatility::Preserve,
                        carry: false,
                        hazard_rolls: vec![],
                    },
                }],
            ),
            &mut ctx,
        )
        .expect("roll-only no-op")
        .time_roll
        .expect("roll report");
    assert_eq!(report.days, 0);
    assert_eq!(
        serde_json::to_value(
            MarketContextState::try_from(&*ctx.market).expect("coherent market snapshot")
        )
        .expect("unchanged snapshot"),
        original_snapshot
    );
}

fn regression_scenario(id: &str, operations: Vec<OperationSpec>) -> ScenarioSpec {
    ScenarioSpec {
        id: id.into(),
        operations,
        ..Default::default()
    }
}

#[test]
fn several_failing_par_cds_ops_report_the_first_op_in_order() {
    // Each host must reject the first missing hazard in authored order,
    // including long runs of distinct replacement targets.
    let base_date = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let scenario = ScenarioSpec {
        id: "missing_hazards".into(),
        name: None,
        description: None,
        operations: (0..16)
            .map(|i| OperationSpec::CurveParallelBp {
                curve_kind: CurveKind::ParCDS,
                curve_id: format!("HZ-{i:03}").into(),
                discount_curve_id: Some("USD-OIS".into()),
                bp: 10.0,
            })
            .collect(),
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };
    let engine = ScenarioEngine::default();
    for _ in 0..20 {
        let mut market = MarketContext::new();
        let mut ctx = ExecutionContext {
            market: &mut market,
            model: None,
            instruments: None,
            calendar: None,
            as_of: base_date,
        };
        let error = engine
            .apply(&scenario, &mut ctx)
            .expect_err("missing hazard curves must fail")
            .to_string();
        assert!(
            error.contains("HZ-000"),
            "expected the first op's curve, got {error}"
        );
    }
}

/// Interpolated nodes define a shock curve over the quote pillars: 2Y and 4Y
/// both +10 are flat +10, so every quote moves 10bp (60/90/120 to
/// 70/100/130), each pillar sent once, and the rebuilt curve is the one a
/// +10bp parallel shock gives.
#[test]
fn par_cds_interpolated_nodes_move_every_quote_by_the_shock_curve() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .knots(vec![(0.0, 1.0), (1.0, 0.95), (5.0, 0.80), (10.0, 0.60)])
        .build()
        .unwrap();
    let hazard = calibrate_test_hazard(
        base_date,
        &discount,
        "USD-CDS",
        0.4,
        &[("1Y", 60.0), ("3Y", 90.0), ("5Y", 120.0)],
    );
    let knots = hazard.knots().to_vec();
    assert_eq!(knots.len(), 3);
    let market = MarketContext::new()
        .insert(discount)
        .expect("insert market curve")
        .insert(hazard.clone())
        .expect("insert market curve");

    let node_op = |nodes: Vec<(String, f64)>, match_mode| OperationSpec::CurveNodeBp {
        curve_kind: CurveKind::ParCDS,
        curve_id: "USD-CDS".into(),
        discount_curve_id: Some("USD-OIS".into()),
        nodes,
        match_mode,
    };

    let mut interpolated = market.clone();
    apply_par_cds(
        &mut interpolated,
        base_date,
        &regression_scenario(
            "interpolated",
            vec![node_op(
                vec![("2Y".into(), 10.0), ("4Y".into(), 10.0)],
                TenorMatchMode::Interpolate,
            )],
        ),
    );

    let shocked = interpolated.get_hazard("USD-CDS").unwrap();
    assert_eq!(recipe_spreads(&shocked), vec![70.0, 100.0, 130.0]);
    let mut parallel = market.clone();
    apply_par_cds(
        &mut parallel,
        base_date,
        &regression_scenario(
            "parallel",
            vec![OperationSpec::CurveParallelBp {
                curve_kind: CurveKind::ParCDS,
                curve_id: "USD-CDS".into(),
                discount_curve_id: Some("USD-OIS".into()),
                bp: 10.0,
            }],
        ),
    );
    let parallel = parallel.get_hazard("USD-CDS").unwrap();
    for &t in &knots {
        let got = shocked.hazard_rate(t).unwrap();
        let want = parallel.hazard_rate(t).unwrap();
        assert!((got - want).abs() < 1e-12, "t={t}: {got} vs {want}");
    }

    // A zero par shock fits the same par-risk quotes on this unchanged market.
    let mut zero = market;
    apply_par_cds(
        &mut zero,
        base_date,
        &regression_scenario(
            "zero",
            vec![node_op(
                vec![("2Y".into(), 0.0)],
                TenorMatchMode::Interpolate,
            )],
        ),
    );
    check_credit(&zero.get_hazard("USD-CDS").unwrap(), USD_ANNIVERSARY);
    for &t in &knots {
        let got = zero.get_hazard("USD-CDS").unwrap().hazard_rate(t).unwrap();
        let base = hazard.hazard_rate(t).unwrap();
        assert!((got - base).abs() < 1e-10, "t={t}: {got} vs {base}");
    }
}

/// M8: tenor-quoted CDS pillars mature on IMM roll dates, not at `as_of + tenor`.
/// On 2025-02-14 the 5Y quote matures 20-Dec-2029: 1770 days, t = 4.9167 on the
/// curve's Act/360 (the anniversary would be t = 5.0722, between the 5Y and 7Y
/// knots). Nodes 1Y 0 / 5Y +10 / 7Y 0 must move only the 5Y quote: the
/// result equals a fresh calibration from 1Y 60bp / 5Y 130bp / 7Y 150bp,
/// with no extrapolation warning. Under `Interpolate` the node at the
/// anniversary time would put the 5Y pillar between the 1Y and 5Y nodes
/// and move it by less than 10bp.
fn imm_5y_node_shock_matches_requote(match_mode: TenorMatchMode) {
    let base_date = Date::from_calendar_date(2025, Month::February, 14).unwrap();
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .knots(vec![(0.0, 1.0), (1.0, 0.95), (5.0, 0.80), (10.0, 0.60)])
        .build()
        .unwrap();
    let hazard = calibrate_hazard_quotes(
        base_date,
        &discount,
        "USD-CDS",
        0.4,
        &[("1Y", 60.), ("5Y", 120.), ("7Y", 150.)],
        true,
    );
    assert_eq!(hazard.knots().len(), 3);
    assert!((hazard.knots()[1] - 4.916666666666667).abs() < 1e-12);
    let mut market = MarketContext::new()
        .insert(discount)
        .expect("insert market curve")
        .insert(hazard)
        .expect("insert market curve");

    let report = apply_par_cds(
        &mut market,
        base_date,
        &regression_scenario(
            "imm_5y",
            vec![OperationSpec::CurveNodeBp {
                curve_kind: CurveKind::ParCDS,
                curve_id: "USD-CDS".into(),
                discount_curve_id: Some("USD-OIS".into()),
                nodes: vec![("1Y".into(), 0.0), ("5Y".into(), 10.0), ("7Y".into(), 0.0)],
                match_mode,
            }],
        ),
    );
    assert!(
        report.warnings.is_empty(),
        "{match_mode:?}: on-pillar nodes must not warn, got {:?}",
        report.warnings
    );
    let got = market.get_hazard("USD-CDS").unwrap();
    check_credit(
        &got,
        &[
            (date!(2025 - 12 - 20), 60., 0.0099309344),
            (date!(2029 - 12 - 20), 130., 0.0244236103),
            (date!(2031 - 12 - 20), 150., 0.0352219460),
        ],
    );
}

#[test]
fn par_cds_exact_tenor_node_hits_imm_rolled_pillar() {
    imm_5y_node_shock_matches_requote(TenorMatchMode::Exact);
}

#[test]
fn par_cds_interpolated_tenor_node_hits_imm_rolled_pillar() {
    imm_5y_node_shock_matches_requote(TenorMatchMode::Interpolate);
}

/// Par spreads (bp) of a calibrated hazard curve's spread-risk quotes, read
/// from its stored calibration recipe.
fn recipe_spreads(hazard: &HazardCurve) -> Vec<f64> {
    hazard
        .hazard_calibration()
        .expect("calibrated hazard carries a recipe")
        .spread_risk_inputs()
        .iter()
        .map(|input| {
            input
                .quote
                .pointer("/spread_bp")
                .and_then(serde_json::Value::as_f64)
                .unwrap_or_else(|| panic!("par spread quote: {}", input.quote))
        })
        .collect()
}

/// A hierarchy target reaches the hazard curve below it and moves every par quote.
#[test]
fn hierarchy_par_cds_shock_moves_the_quotes_of_its_curve() {
    use crate::hierarchy_json::HierarchyJson;
    use finstack_quant_core::market_data::bumps::MarketDataTarget;
    use finstack_quant_core::market_data::hierarchy::HierarchyTarget;
    let (as_of, mut market) = par_cds_market();
    market.set_hierarchy(
        HierarchyJson::default()
            .add_node("Credit/USD")
            .targets([MarketDataTarget::HazardCurve("USD-CDS".into())])
            .build()
            .unwrap(),
    );
    let report = apply_par_cds(
        &mut market,
        as_of,
        &regression_scenario(
            "hierarchy",
            vec![OperationSpec::HierarchyCurveParallelBp {
                curve_kind: CurveKind::ParCDS,
                target: HierarchyTarget {
                    path: vec!["Credit".into(), "USD".into()],
                    tag_filter: None,
                },
                bp: 10.0,
                discount_curve_id: Some("USD-OIS".into()),
            }],
        ),
    );
    assert_eq!(report.user_operations, 1);
    assert_eq!(report.expanded_operations, 1);
    assert_eq!(report.operations_applied, 1);
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    assert_eq!(
        recipe_spreads(&market.get_hazard("USD-CDS").unwrap()),
        vec![70.0, 130.0]
    );
}

/// S14: solve-to-par invariants in quote space on a 1Y/3Y/5Y calibrated
/// curve at 60/90/120bp. A 0bp shock leaves the quotes 60/90/120; a +10bp
/// Exact 3Y node moves only the 3Y quote, to 100bp; +10bp then -10bp parallel
/// returns 60/90/120 and the base hazard within calibration tolerance.
#[test]
fn par_cds_shocks_are_exact_in_quote_space() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .knots(vec![(0.0, 1.0), (1.0, 0.95), (5.0, 0.80), (10.0, 0.60)])
        .build()
        .unwrap();
    let hazard = calibrate_test_hazard(
        base_date,
        &discount,
        "USD-CDS",
        0.4,
        &[("1Y", 60.0), ("3Y", 90.0), ("5Y", 120.0)],
    );
    let knots = hazard.knots().to_vec();
    assert_eq!(recipe_spreads(&hazard), vec![60.0, 90.0, 120.0]);
    let market = MarketContext::new()
        .insert(discount)
        .expect("insert market curve")
        .insert(hazard.clone())
        .expect("insert market curve");
    let parallel = |bp: f64| OperationSpec::CurveParallelBp {
        curve_kind: CurveKind::ParCDS,
        curve_id: "USD-CDS".into(),
        discount_curve_id: Some("USD-OIS".into()),
        bp,
    };
    let quotes_after = |operations: Vec<OperationSpec>| {
        let mut shocked = market.clone();
        apply_par_cds(
            &mut shocked,
            base_date,
            &regression_scenario("q", operations),
        );
        let curve = shocked.get_hazard("USD-CDS").unwrap();
        (recipe_spreads(&curve), curve)
    };

    let (zero, zero_curve) = quotes_after(vec![parallel(0.0)]);
    check_credit(&zero_curve, USD_ANNIVERSARY);
    assert_eq!(zero, vec![60.0, 90.0, 120.0], "0bp leaves the quotes");

    // Either selector alone identifies exactly the same contractual quote.
    for tenor in ["3Y", "36M"] {
        let (node_up, node_curve) = quotes_after(vec![OperationSpec::CurveNodeBp {
            curve_kind: CurveKind::ParCDS,
            curve_id: "USD-CDS".into(),
            discount_curve_id: Some("USD-OIS".into()),
            nodes: vec![(tenor.into(), 10.0)],
            match_mode: TenorMatchMode::Exact,
        }]);
        assert_eq!(
            node_up,
            vec![60.0, 100.0, 120.0],
            "only the 3Y quote moves, once: {tenor}"
        );

        check_credit(
            &node_curve,
            &[
                (date!(2026 - 01 - 01), 60., 0.0099342712),
                (date!(2028 - 01 - 01), 100., 0.0202125617),
                (date!(2030 - 01 - 01), 120., 0.0257435788),
            ],
        );
    }
    // SCENARIOS-006 and 007 reject duplicate Exact quote targets even
    // when the sizes coincide. No part of the request may be published.
    let duplicate = regression_scenario(
        "q",
        vec![OperationSpec::CurveNodeBp {
            curve_kind: CurveKind::ParCDS,
            curve_id: "USD-CDS".into(),
            discount_curve_id: Some("USD-OIS".into()),
            nodes: vec![("3Y".into(), 10.0), ("36M".into(), 10.0)],
            match_mode: TenorMatchMode::Exact,
        }],
    );
    let mut rejected = market.clone();
    let mut ctx = ExecutionContext {
        market: &mut rejected,
        model: None,
        instruments: None,
        calendar: None,
        as_of: base_date,
    };
    let error = ScenarioEngine::default()
        .apply(&duplicate, &mut ctx)
        .unwrap_err();
    assert!(error.to_string().contains("Duplicate par-CDS"), "{error}");
    check_credit(&rejected.get_hazard("USD-CDS").unwrap(), USD_ANNIVERSARY);

    // Equal interpolated coordinates coalesce. A single point has flat
    // tails, so all three observations receive exactly +10 bp. Independent
    // daily integration uses QuantLib US Settlement dates, log-linear
    // discounts, T+3 rebate, midpoint default mass and half-day ACT/360 AoD.
    let (sampled, sampled_curve) = quotes_after(vec![OperationSpec::CurveNodeBp {
        curve_kind: CurveKind::ParCDS,
        curve_id: "USD-CDS".into(),
        discount_curve_id: Some("USD-OIS".into()),
        nodes: vec![("3Y".into(), 10.0), ("36M".into(), 10.0)],
        match_mode: TenorMatchMode::Interpolate,
    }]);
    assert_eq!(sampled, [70., 100., 130.]);
    check_credit(
        &sampled_curve,
        &[
            (date!(2026 - 01 - 01), 70., 0.0115900123796),
            (date!(2028 - 01 - 01), 100., 0.0193032898521),
            (date!(2030 - 01 - 01), 130., 0.0303594168171),
        ],
    );
    let (round, curve) = quotes_after(vec![parallel(10.0), parallel(-10.0)]);
    check_credit(&curve, USD_ANNIVERSARY);
    assert_eq!(round, [60., 90., 120.]);
    let recipe = curve.hazard_calibration().unwrap();
    assert_eq!(
        recipe
            .spread_risk_inputs()
            .iter()
            .map(|p| p.pillar_date)
            .collect::<Vec<_>>(),
        [
            date!(2026 - 01 - 01),
            date!(2028 - 01 - 01),
            date!(2030 - 01 - 01)
        ]
    );
    for &t in &knots {
        let (seen, want) = (
            curve.hazard_rate(t).unwrap(),
            hazard.hazard_rate(t).unwrap(),
        );
        assert!(
            (seen - want).abs() < 1e-8,
            "+10-10 hazard t={t}: {seen} vs {want}"
        );
    }
}

/// A built-in template's credit component applies once its placeholders are
/// bound to the market's identifiers, on a market holding two discount curves
/// and an `ACME-HZD` hazard curve (so no discount curve can be guessed). The
/// template's par-CDS shocks carry the `USD-SOFR` discount placeholder, which
/// binds to `USD-OIS`. Both of the 2022 template's credit shocks (+100bp on USD-IG, +200bp on USD-HY) are bound
/// to one curve, so its 60/120bp recipe quotes move by +300bp to 360/420bp
/// (par-CDS shocks are exact in quote space).
#[test]
fn retargeted_template_credit_component_applies_with_its_bound_discount_curve() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let usd = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .knots(vec![(0.0, 1.0), (1.0, 0.95), (5.0, 0.80), (10.0, 0.60)])
        .build()
        .unwrap();
    let hazard = calibrate_test_hazard(
        base_date,
        &usd,
        "ACME-HZD",
        0.4,
        &[("1Y", 60.0), ("5Y", 120.0)],
    );
    let eur = DiscountCurve::builder("EUR-OIS")
        .base_date(base_date)
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .knots(vec![(0.0, 1.0), (1.0, 0.97), (5.0, 0.88), (10.0, 0.75)])
        .build()
        .unwrap();
    let market = MarketContext::new()
        .insert(usd)
        .expect("insert market curve")
        .insert(eur)
        .expect("insert market curve")
        .insert(hazard)
        .expect("insert market curve");
    let template = finstack_quant_scenarios::build_template_component(
        "rate_shock_2022",
        "rate_shock_2022_credit",
    )
    .expect("template component");
    let bindings = indexmap::IndexMap::from(
        [
            ("USD-IG", "ACME-HZD"),
            ("USD-HY", "ACME-HZD"),
            ("USD-SOFR", "USD-OIS"),
        ]
        .map(|(from, to)| (from.to_string(), to.to_string())),
    );
    let scenario = template.retarget(&bindings).expect("retarget");

    let mut shocked = market;
    apply_par_cds(&mut shocked, base_date, &scenario);

    let curve = shocked.get_hazard("ACME-HZD").unwrap();
    let quotes = recipe_spreads(&curve);
    assert_eq!(quotes.len(), 2);
    assert!((quotes[0] - 360.0).abs() < 1e-9, "1Y quote {}", quotes[0]);
    assert!((quotes[1] - 420.0).abs() < 1e-9, "5Y quote {}", quotes[1]);
}

#[test]
fn native_intensity_nodes_sample_ending_parameters_and_preserve_the_constant_tail() {
    let as_of = date!(2025 - 01 - 01);
    let curve = HazardCurve::builder("NATIVE")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(1.0, 0.02), (3.0, 0.05)])
        .recovery_rate(1.0)
        .build()
        .unwrap();
    let mut market = MarketContext::new().insert(curve).unwrap();
    let spec = ScenarioSpec::from_json(
        r#"{
        "id":"triangle",
        "operations":[{
            "kind":"curve_node_bp","curve_kind":"hazard_intensity","curve_id":"NATIVE",
            "nodes":[["time:0",0],["time:2",100],["time:4",0]],"match_mode":"interpolate"
        }]
    }"#,
    )
    .unwrap();
    apply_par_cds(&mut market, as_of, &spec);
    let shifted = market.get_hazard("NATIVE").unwrap();
    // SCENARIOS-007: both original ends sample a 50bp shift. No change
    // occurs at year two, and the second segment extends through the tail.
    // 1e-15 absolute allows binary rounding of bp conversion and addition.
    assert_eq!(shifted.knots(), &[1.0, 3.0]);
    assert_eq!(shifted.recovery_rate(), 1.0);
    for (time, expected) in [(0.5, 0.025), (1.0, 0.025), (2.0, 0.055), (8.0, 0.055)] {
        assert!((shifted.hazard_rate(time).unwrap() - expected).abs() < 1e-15);
    }
    let exact = regression_scenario(
        "missing-end",
        vec![OperationSpec::CurveNodeBp {
            curve_kind: CurveKind::HazardIntensity,
            curve_id: "NATIVE".into(),
            discount_curve_id: None,
            nodes: vec![("time:2".into(), 0.0)],
            match_mode: TenorMatchMode::Exact,
        }],
    );
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of,
    };
    let error = ScenarioEngine::default()
        .apply(&exact, &mut ctx)
        .unwrap_err();
    assert!(error.to_string().contains("time:2"), "{error}");
    // No end lies inside this narrow triangle. Its center nevertheless
    // carries a nonzero bp move that cannot be represented in decimal.
    let underflow = OperationSpec::CurveNodeBp {
        curve_kind: CurveKind::HazardIntensity,
        curve_id: "NATIVE".into(),
        discount_curve_id: None,
        nodes: vec![
            ("time:1".into(), 0.0),
            ("time:2".into(), f64::from_bits(1)),
            ("time:3".into(), 0.0),
        ],
        match_mode: TenorMatchMode::Interpolate,
    };
    let error = underflow.validate().unwrap_err();
    assert!(error.to_string().contains("underflows"), "{error}");
}

#[test]
fn conditioned_tail_has_no_exact_node_after_the_last_original_segment_end() {
    let as_of = date!(2026 - 01 - 01);
    let curve = HazardCurve::builder("TAIL")
        .base_date(date!(2025 - 01 - 01))
        .day_count(DayCount::Act365F)
        .knots([(1.0, 0.03)])
        .recovery_rate(0.4)
        .build()
        .unwrap()
        .condition(as_of)
        .unwrap();
    let mut market = MarketContext::new().insert(curve).unwrap();
    let spec = regression_scenario(
        "expired-end",
        vec![OperationSpec::CurveNodeBp {
            curve_kind: CurveKind::HazardIntensity,
            curve_id: "TAIL".into(),
            discount_curve_id: None,
            nodes: vec![("time:1".into(), 0.0)],
            match_mode: TenorMatchMode::Exact,
        }],
    );
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of,
    };
    let error = ScenarioEngine::default()
        .apply(&spec, &mut ctx)
        .unwrap_err();
    assert!(
        error.to_string().contains("no surviving intensity"),
        "{error}"
    );
    assert_eq!(
        market.get_hazard("TAIL").unwrap().hazard_rate(1.0).unwrap(),
        0.03
    );
}

#[test]
fn native_intensity_and_frozen_recovery_never_authorize_a_stale_par_replay() {
    use finstack_quant_scenarios::HazardAction;
    let (as_of, mut market) = par_cds_market();
    let spec = regression_scenario(
        "direct",
        vec![
            OperationSpec::CurveParallelBp {
                curve_kind: CurveKind::HazardIntensity,
                curve_id: "USD-CDS".into(),
                discount_curve_id: None,
                bp: -10.0,
            },
            OperationSpec::HazardReplay {
                curve_id: "USD-CDS".into(),
                action: HazardAction::FrozenRecovery {
                    recovery_rate: 0.25,
                },
            },
        ],
    );
    apply_par_cds(&mut market, as_of, &spec);
    let shifted = market.get_hazard("USD-CDS").unwrap();
    // Independent two-pillar controls from test_par_cds_bump_integration,
    // minus 0.001 annual intensity, unchanged 1e-6 quadrature budget.
    assert!((shifted.hazard_rate(1.0).unwrap() - 0.0089342712).abs() < 1e-6);
    assert!((shifted.hazard_rate(5.0).unwrap() - 0.0218041880).abs() < 1e-6);
    assert_eq!(shifted.recovery_rate(), 0.25);
    assert_eq!(recipe_spreads(&shifted), [60.0, 120.0]);
    let replay = regression_scenario(
        "stale",
        vec![OperationSpec::CurveParallelBp {
            curve_kind: CurveKind::ParCDS,
            curve_id: "USD-CDS".into(),
            discount_curve_id: Some("USD-OIS".into()),
            bp: 0.0,
        }],
    );
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of,
    };
    let error = ScenarioEngine::default()
        .apply(&replay, &mut ctx)
        .unwrap_err();
    assert!(
        error.to_string().contains("zero-shock hazard replay"),
        "{error}"
    );
}

#[test]
fn par_quote_selectors_match_one_bound_observation_including_at_zero() {
    let (as_of, market) = par_cds_market();
    let exact = |nodes| {
        regression_scenario(
            "bound-quote",
            vec![OperationSpec::CurveNodeBp {
                curve_kind: CurveKind::ParCDS,
                curve_id: "USD-CDS".into(),
                discount_curve_id: Some("USD-OIS".into()),
                nodes,
                match_mode: TenorMatchMode::Exact,
            }],
        )
    };
    for label in ["quote:USD-CDS-5Y", "index:1", "2030-01-01"] {
        let mut shocked = market.clone();
        let report = apply_par_cds(&mut shocked, as_of, &exact(vec![(label.into(), 10.0)]));
        // Independent 5Y +10bp control from test_par_cds_bump_integration.
        check_credit(
            &shocked.get_hazard("USD-CDS").unwrap(),
            &[
                (date!(2026 - 01 - 01), 60., 0.0099342712),
                (date!(2030 - 01 - 01), 130., 0.0249616013),
            ],
        );
        let changes = &report.actions[0].curve.as_ref().unwrap().par_spreads;
        assert_eq!(changes[1].id, "USD-CDS-5Y");
        assert_eq!(changes[1].delta_bp, 10.0);
    }
    for (nodes, reason) in [
        (
            vec![("quote:USD-CDS-7Y".into(), 0.0)],
            "exactly one recipe quote",
        ),
        (vec![("index:2".into(), 0.0)], "exactly one recipe quote"),
        // The ACT/360 time of the 2026-01-01 intensity segment end
        // is not a contractual maturity or an explicit quote identifier.
        (
            vec![("time:1.0138888888888888".into(), 0.0)],
            "must name a quote or contractual maturity",
        ),
        (
            vec![("index:1".into(), 0.0), ("quote:USD-CDS-5Y".into(), 0.0)],
            "Duplicate par-CDS",
        ),
        (
            vec![("2030-01-01".into(), 0.0), ("2030-01-01".into(), 0.0)],
            "Duplicate par-CDS",
        ),
    ] {
        let mut unchanged = market.clone();
        let mut ctx = ExecutionContext {
            market: &mut unchanged,
            model: None,
            instruments: None,
            calendar: None,
            as_of,
        };
        let error = ScenarioEngine::default()
            .apply(&exact(nodes), &mut ctx)
            .unwrap_err();
        assert!(error.to_string().contains(reason), "{error}");
    }
}

#[test]
fn horizon_credit_replay_matches_the_shared_host_controls() {
    use finstack_quant_calibration::api::{engine, schema::CalibrationEnvelope};
    #[derive(serde::Deserialize)]
    struct Case {
        as_of: Date,
        scenario: ScenarioSpec,
        controls: Vec<(String, Date, f64, f64)>,
    }
    let case: Case = serde_json::from_str(include_str!("../data/hazard_replay.json")).unwrap();
    let envelope: CalibrationEnvelope = serde_json::from_str(include_str!(
        "../../../calibration/examples/market_bootstrap/03_single_name_hazard.json"
    ))
    .unwrap();
    let calibration = engine::calibrate(&envelope).unwrap();
    let mut market = MarketContext::try_from(calibration.result.final_market).unwrap();
    let report = apply_par_cds(&mut market, case.as_of, &case.scenario);
    let curve = market.get_hazard("ISSUER-A-CDS").unwrap();
    assert_eq!(curve.base_date(), date!(2026 - 06 - 08));
    let delivery = &report.actions[3].curve.as_ref().unwrap().par_spreads;
    assert_eq!(delivery.len(), 5);
    assert_eq!(case.controls.len(), 5);
    // Independent controls and absolute budgets from check_issuer_horizon.
    for (row, (id, date, bp, survival)) in delivery.iter().zip(case.controls) {
        assert_eq!(row.id, id);
        assert_eq!(row.pillar_date, date);
        assert!((row.delta_bp - 25.0).abs() < 1e-8);
        assert!((row.after_bp - bp).abs() < 1e-4);
        assert!((curve.sp_on_date(date).unwrap() - survival).abs() < 1e-6);
    }
}

#[test]
fn horizon_requote_must_cover_the_adjusted_last_coupon() {
    use finstack_quant_scenarios::{
        HazardRoll, RollFixings, RollVolatility, TimeRollMode, TimeRollPolicy,
    };
    let (as_of, mut market) = par_cds_market();
    // The final literal maturity is New Year's Day 2030, a Tuesday.
    // The USNY calendar moves its coupon payment to Wednesday January 2.
    let spec = regression_scenario(
        "short-window",
        vec![OperationSpec::TimeRollForward {
            period: "1M".into(),
            apply_shocks: true,
            roll_mode: TimeRollMode::CalendarDays,
            policy: TimeRollPolicy {
                fixings: RollFixings::Preserve,
                volatility: RollVolatility::Preserve,
                carry: false,
                hazard_rolls: vec![HazardRoll {
                    hazard_id: "USD-CDS".into(),
                    discount_curve_id: "USD-OIS".into(),
                    end_date: date!(2030 - 01 - 01),
                    max_abs_error: 1e-8,
                    max_days: 1900,
                }],
            },
        }],
    );
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of,
    };
    let error = ScenarioEngine::default()
        .apply(&spec, &mut ctx)
        .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("required pricing date 2030-01-02"),
        "{error}"
    );
    assert_eq!(ctx.as_of, as_of);
    assert_eq!(market.get_hazard("USD-CDS").unwrap().base_date(), as_of);
}

#[test]
fn a_later_zero_par_move_cannot_elect_a_horizon_requote() {
    use finstack_quant_scenarios::{RollFixings, RollVolatility, TimeRollMode, TimeRollPolicy};
    let (as_of, mut market) = par_cds_market();
    let spec = regression_scenario(
        "conditioning-only",
        vec![
            OperationSpec::TimeRollForward {
                period: "1M".into(),
                apply_shocks: true,
                roll_mode: TimeRollMode::CalendarDays,
                policy: TimeRollPolicy {
                    fixings: RollFixings::Preserve,
                    volatility: RollVolatility::Preserve,
                    carry: false,
                    hazard_rolls: vec![],
                },
            },
            OperationSpec::CurveParallelBp {
                curve_kind: CurveKind::ParCDS,
                curve_id: "USD-CDS".into(),
                discount_curve_id: Some("USD-OIS".into()),
                bp: 0.0,
            },
        ],
    );
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of,
    };
    let error = ScenarioEngine::default()
        .apply(&spec, &mut ctx)
        .unwrap_err();
    assert!(
        error.to_string().contains("explicit horizon requote"),
        "{error}"
    );
    assert_eq!(ctx.as_of, as_of);
    let retained = market.get_hazard("USD-CDS").unwrap();
    assert_eq!(retained.base_date(), as_of);
    check_credit(
        &retained,
        &[
            (date!(2026 - 01 - 01), 60., 0.0099342712),
            (date!(2030 - 01 - 01), 120., 0.0228041880),
        ],
    );
}

#[test]
fn unrepresentable_par_move_rolls_back_an_earlier_discount_shift() {
    let (as_of, mut market) = par_cds_market();
    let spec = regression_scenario(
        "lost-move",
        vec![
            OperationSpec::CurveParallelBp {
                curve_kind: CurveKind::Discount,
                curve_id: "USD-OIS".into(),
                discount_curve_id: None,
                bp: 100.0,
            },
            OperationSpec::CurveParallelBp {
                curve_kind: CurveKind::ParCDS,
                curve_id: "USD-CDS".into(),
                discount_curve_id: Some("USD-OIS".into()),
                bp: 1e-18,
            },
        ],
    );
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of,
    };
    let error = ScenarioEngine::default()
        .apply(&spec, &mut ctx)
        .unwrap_err();
    assert!(error.to_string().contains("cannot represent"), "{error}");
    assert_eq!(
        market.get_discount("USD-OIS").unwrap().df(1.0).unwrap(),
        0.95
    );
    assert_eq!(
        recipe_spreads(&market.get_hazard("USD-CDS").unwrap()),
        [60.0, 120.0]
    );
}

#[test]
fn explicit_recovery_replay_fits_the_original_quotes_at_the_selected_recovery() {
    let as_of = date!(2025 - 01 - 01);
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .knots([(0.0, 1.0), (1.0, 0.95), (5.0, 0.80), (10.0, 0.60)])
        .build()
        .unwrap();
    let hazard = calibrate_test_hazard(
        as_of,
        &discount,
        "USD-CDS",
        0.3,
        &[("1Y", 60.), ("3Y", 90.), ("5Y", 120.)],
    );
    let mut market = MarketContext::new()
        .insert(discount)
        .unwrap()
        .insert(hazard)
        .unwrap();
    let spec = ScenarioSpec::from_json(
        r#"{
        "id":"recovery",
        "operations":[{
            "kind":"hazard_replay","curve_id":"USD-CDS",
            "action":{"kind":"recovery_replay","discount_curve_id":"USD-OIS","recovery_rate":0.4}
        }]
    }"#,
    )
    .unwrap();
    apply_par_cds(&mut market, as_of, &spec);
    let replayed = market.get_hazard("USD-CDS").unwrap();
    assert_eq!(replayed.recovery_rate(), 0.4);
    // The 60/90/120bp par list and discount curve at 40% recovery are
    // exactly those of the independent ISDA controls for USD_ANNIVERSARY.
    check_credit(&replayed, USD_ANNIVERSARY);
}

#[test]
fn refitting_original_observations_advances_the_source_for_the_next_replay() {
    use finstack_quant_scenarios::HazardAction;
    let (as_of, mut market) = par_cds_market();
    let spec = regression_scenario(
        "dependencies",
        vec![
            OperationSpec::CurveParallelBp {
                curve_kind: CurveKind::Discount,
                curve_id: "USD-OIS".into(),
                discount_curve_id: None,
                bp: 100.0,
            },
            OperationSpec::HazardReplay {
                curve_id: "USD-CDS".into(),
                action: HazardAction::RefitOriginal {
                    discount_curve_id: "USD-OIS".into(),
                },
            },
            // Recovery replay requires the discount state of the last admitted
            // calibration. This fails if the original-form refit did not publish.
            OperationSpec::HazardReplay {
                curve_id: "USD-CDS".into(),
                action: HazardAction::RecoveryReplay {
                    discount_curve_id: "USD-OIS".into(),
                    recovery_rate: 0.3,
                },
            },
        ],
    );
    apply_par_cds(&mut market, as_of, &spec);
    let curve = market.get_hazard("USD-CDS").unwrap();
    assert_eq!(curve.recovery_rate(), 0.3);
    assert_eq!(recipe_spreads(&curve), [60., 120.]);
    // DF(1) = .95 exp(-.01). Absolute tolerance covers binary exp/product rounding.
    assert!(
        (market.get_discount("USD-OIS").unwrap().df(1.0).unwrap() - 0.9405473420617096).abs()
            < 1e-15
    );
}
