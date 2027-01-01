//! Determinism and smoke tests for calibration canonical.

use crate::cal_utils;
use finstack_quant_calibration::api::engine;
use finstack_quant_calibration::api::schema::{
    CalibrationEnvelope, CalibrationPlan, CalibrationStep, DiscountCurveParams, StepParams,
};
use finstack_quant_calibration::quotes::MarketQuote;
use finstack_quant_calibration::quotes::RateQuote;
use finstack_quant_calibration::quotes::{Pillar, QuoteId};
use finstack_quant_calibration::{CalibrationConfig, CalibrationMethod};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, OvernightProjection};
use finstack_quant_core::types::IndexId;
use time::Month;

fn build_discount_quotes(_base_date: Date) -> Vec<MarketQuote> {
    vec![
        MarketQuote::Rates(RateQuote::Deposit {
            id: QuoteId::new("DEP-1M"),
            index: IndexId::new("USD-Deposit"),
            pillar: Pillar::Tenor(Tenor::parse("1M").unwrap()),
            rate: 0.05,
        }),
        MarketQuote::Rates(RateQuote::Deposit {
            id: QuoteId::new("DEP-6M"),
            index: IndexId::new("USD-Deposit"),
            pillar: Pillar::Tenor(Tenor::parse("6M").unwrap()),
            rate: 0.052,
        }),
        MarketQuote::Rates(RateQuote::Deposit {
            id: QuoteId::new("DEP-1Y"),
            index: IndexId::new("USD-Deposit"),
            pillar: Pillar::Tenor(Tenor::parse("1Y").unwrap()),
            rate: 0.053,
        }),
    ]
}

fn build_credit_quotes() -> Vec<MarketQuote> {
    use finstack_quant_calibration::quotes::CdsQuote;
    use finstack_quant_valuations_core::market::conventions::ids::{
        CdsConventionKey, CdsDocClause,
    };
    vec![
        MarketQuote::Cds(CdsQuote::CdsParSpread {
            id: QuoteId::new("CDS-1"),
            entity: "TEST-ENTITY".to_string(),
            pillar: Pillar::Date(Date::from_calendar_date(2026, Month::March, 20).unwrap()),
            spread_bp: 100.0,
            recovery_rate: 0.40,
            convention: CdsConventionKey {
                currency: Currency::USD,
                doc_clause: CdsDocClause::IsdaNa,
            },
        }),
        MarketQuote::Cds(CdsQuote::CdsParSpread {
            id: QuoteId::new("CDS-2"),
            entity: "TEST-ENTITY".to_string(),
            pillar: Pillar::Date(Date::from_calendar_date(2028, Month::March, 20).unwrap()),
            spread_bp: 150.0,
            recovery_rate: 0.40,
            convention: CdsConventionKey {
                currency: Currency::USD,
                doc_clause: CdsDocClause::IsdaNa,
            },
        }),
        MarketQuote::Cds(CdsQuote::CdsParSpread {
            id: QuoteId::new("CDS-3"),
            entity: "TEST-ENTITY".to_string(),
            pillar: Pillar::Date(Date::from_calendar_date(2030, Month::March, 20).unwrap()),
            spread_bp: 200.0,
            recovery_rate: 0.40,
            convention: CdsConventionKey {
                currency: Currency::USD,
                doc_clause: CdsDocClause::IsdaNa,
            },
        }),
    ]
}

fn create_test_discount_curve(base_date: Date) -> DiscountCurve {
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::math::interp::InterpStyle;
    DiscountCurve::builder("TEST-DISC")
        .base_date(base_date)
        .day_count(DayCount::Act365F)
        .knots(vec![
            (0.0, 1.0),
            (1.0, 0.98),
            (3.0, 0.94),
            (5.0, 0.88),
            (10.0, 0.75),
        ])
        .interp(InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve")
}

fn discount_params(base_date: Date) -> DiscountCurveParams {
    DiscountCurveParams {
        curve_id: "USD-OIS".into(),
        currency: Currency::USD,
        base_date,
        method: CalibrationMethod::Bootstrap,
        interpolation: finstack_quant_core::math::interp::InterpStyle::Linear,
        extrapolation: finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
        overnight_projection: None,
        pricing_forward_id: None,
        conventions: Default::default(),
    }
}

fn run_discount_plan(params: DiscountCurveParams, quotes: Vec<MarketQuote>) -> DiscountCurve {
    let mut market_data = Vec::new();
    cal_utils::extend_market_data(&mut market_data, &quotes);
    let mut quote_sets: finstack_quant_core::FxHashMap<String, Vec<QuoteId>> =
        finstack_quant_core::FxHashMap::default();
    quote_sets.insert("disc".to_string(), cal_utils::quote_set_ids(&quotes));

    let plan = CalibrationPlan {
        id: "plan".to_string(),
        description: None,
        quote_sets: quote_sets.into_iter().collect(),
        settings: Default::default(),
        steps: vec![CalibrationStep {
            id: "disc".to_string(),
            quote_set: "disc".to_string(),
            params: StepParams::Discount(params),
        }],
    };

    let envelope = CalibrationEnvelope {
        schema_url: None,

        schema: finstack_quant_calibration::api::schema::CalibrationSchema::CURRENT,
        plan,
        market_data,
        prior_market: Vec::new(),
    };

    let result = engine::calibrate(&envelope).expect("calibration should succeed");
    assert!(result.result.report.success, "{:?}", result.result.report);
    let ctx = MarketContext::try_from(result.result.final_market).expect("restore market context");
    ctx.get_discount("USD-OIS")
        .expect("discount curve")
        .as_ref()
        .clone()
}

fn run_hazard_plan(
    base_date: Date,
    quotes: Vec<MarketQuote>,
) -> finstack_quant_core::market_data::term_structures::HazardCurve {
    use finstack_quant_calibration::api::schema::HazardCurveParams;
    let currency = Currency::USD;
    let source_market = MarketContext::new()
        .insert(create_test_discount_curve(base_date))
        .expect("insert market curve");
    let (prior, mut market_data) = cal_utils::split_market_context(&source_market);
    cal_utils::extend_market_data(&mut market_data, &quotes);
    let mut quote_sets: finstack_quant_core::FxHashMap<String, Vec<QuoteId>> =
        finstack_quant_core::FxHashMap::default();
    quote_sets.insert("credit".to_string(), cal_utils::quote_set_ids(&quotes));

    let plan = CalibrationPlan {
        id: "plan".to_string(),
        description: None,
        quote_sets: quote_sets.into_iter().collect(),
        settings: Default::default(),
        steps: vec![CalibrationStep {
            id: "haz".to_string(),
            quote_set: "credit".to_string(),
            params: StepParams::Hazard(HazardCurveParams {
                curve_id: "TEST-ENTITY-SENIOR".into(),
                entity: "TEST-ENTITY".to_string(),
                seniority: finstack_quant_core::market_data::term_structures::Seniority::Senior,
                currency,
                base_date,
                discount_curve_id: "TEST-DISC".into(),
                recovery_rate: 0.40,
                notional: 1.0,
                method: CalibrationMethod::Bootstrap,

                doc_clause: None,
                cds_valuation_convention: None,
            }),
        }],
    };

    let envelope = CalibrationEnvelope {
        schema_url: None,

        schema: finstack_quant_calibration::api::schema::CalibrationSchema::CURRENT,
        plan,
        market_data,
        prior_market: prior,
    };

    let result = engine::calibrate(&envelope).expect("calibration should succeed");
    assert!(result.result.report.success, "{:?}", result.result.report);
    let ctx = MarketContext::try_from(result.result.final_market).expect("restore market context");
    ctx.get_hazard("TEST-ENTITY-SENIOR")
        .expect("hazard curve")
        .as_ref()
        .clone()
}

#[ignore = "slow: covered by mise run rust-test --slow"]
#[test]
fn hazard_curve_calibration_is_deterministic_across_runs() {
    let base_date = Date::from_calendar_date(2025, Month::March, 20).unwrap();

    let baseline_curve = run_hazard_plan(base_date, build_credit_quotes());
    let baseline_knots: Vec<(f64, f64)> = baseline_curve.iter_knots().collect();
    // USD IMM-20 par CDS, ACT/360, 60% LGD and linear discounting.
    // Daily four-node Gauss-Legendre integration of protection and
    // accrued coupons. Allow 1e-7 for bootstrap and quadrature error.
    assert_eq!(baseline_knots.len(), 3);
    for (&(time, actual), (years, expected)) in baseline_knots.iter().zip([
        (1.0138888888888888, 0.01662405776741259),
        (3.0444444444444443, 0.02938005304929548),
        (5.072222222222222, 0.04776161955802775),
    ]) {
        assert!((time - years).abs() < 1e-12);
        assert!((actual - expected).abs() < 1e-7);
    }

    // Subsequent runs must match exactly (engine determinism).
    for i in 0..20 {
        let curve = run_hazard_plan(base_date, build_credit_quotes());
        let knots: Vec<(f64, f64)> = curve.iter_knots().collect();
        assert_eq!(
            knots, baseline_knots,
            "run {} produced different knots than baseline",
            i
        );
    }
}

#[test]
fn discount_curve_bootstrap_is_order_independent() {
    let base_date = Date::from_calendar_date(2025, Month::January, 15).unwrap();

    let quotes_sorted = build_discount_quotes(base_date);
    let mut quotes_shuffled = quotes_sorted.clone();
    quotes_shuffled.reverse();

    let curve_sorted = run_discount_plan(discount_params(base_date), quotes_sorted);
    let curve_shuffled = run_discount_plan(discount_params(base_date), quotes_shuffled);

    // Jan 17 spot, 32, 181 and 368-day simple USD deposits on ACT/360.
    // The independent factors use the 1e-8 par residual budget.
    use finstack_quant_core::market_data::traits::Discounting;
    use time::macros::date;
    for (maturity, expected) in [
        (date!(2025 - 02 - 18), 0.995575221238938),
        (date!(2025 - 07 - 17), 0.9745216722791895),
        (date!(2026 - 01 - 20), 0.9486066023019519),
    ] {
        let factor = curve_sorted
            .df_between_dates(date!(2025 - 01 - 17), maturity)
            .expect("discount");
        assert!((factor - expected).abs() < 1e-8);
    }
    assert_eq!(
        curve_sorted.knots(),
        curve_shuffled.knots(),
        "discount curve knots should be order-independent"
    );
    assert_eq!(
        curve_sorted.dfs(),
        curve_shuffled.dfs(),
        "discount curve DFs should be order-independent"
    );
}

#[test]
fn discount_curve_global_solve_smoke() {
    let base_date = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let currency = Currency::USD;

    let quotes = vec![
        MarketQuote::Rates(RateQuote::Deposit {
            id: QuoteId::new("DEP-6M"),
            index: IndexId::new("USD-Deposit"),
            pillar: Pillar::Tenor(Tenor::parse("6M").unwrap()),
            rate: 0.03,
        }),
        MarketQuote::Rates(RateQuote::Deposit {
            id: QuoteId::new("DEP-1Y"),
            index: IndexId::new("USD-Deposit"),
            pillar: Pillar::Tenor(Tenor::parse("1Y").unwrap()),
            rate: 0.031,
        }),
        MarketQuote::Rates(RateQuote::Deposit {
            id: QuoteId::new("DEP-18M"),
            index: IndexId::new("USD-Deposit"),
            pillar: Pillar::Tenor(Tenor::parse("18M").unwrap()),
            rate: 0.0315,
        }),
    ];

    let mut market_data = Vec::new();
    cal_utils::extend_market_data(&mut market_data, &quotes);
    let mut quote_sets: finstack_quant_core::FxHashMap<String, Vec<QuoteId>> =
        finstack_quant_core::FxHashMap::default();
    quote_sets.insert("disc".to_string(), cal_utils::quote_set_ids(&quotes));

    let settings = CalibrationConfig {
        ..Default::default()
    };

    let plan = CalibrationPlan {
        id: "plan".to_string(),
        description: None,
        quote_sets: quote_sets.into_iter().collect(),
        settings: settings.clone(),
        steps: vec![CalibrationStep {
            id: "disc".to_string(),
            quote_set: "disc".to_string(),
            params: StepParams::Discount(DiscountCurveParams {
                curve_id: "USD-OIS".into(),
                currency,
                base_date,
                method: CalibrationMethod::GlobalSolve {
                    use_analytical_jacobian: false,
                },
                interpolation: finstack_quant_core::math::interp::InterpStyle::Linear,
                extrapolation: finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
                overnight_projection: None,
                pricing_forward_id: None,
                conventions: Default::default(),
            }),
        }],
    };

    let envelope = CalibrationEnvelope {
        schema_url: None,

        schema: finstack_quant_calibration::api::schema::CalibrationSchema::CURRENT,
        plan,
        market_data,
        prior_market: Vec::new(),
    };

    let result = engine::calibrate(&envelope).expect("global solve should succeed");
    let step = result.result.step_reports.get("disc").expect("step report");
    assert!(step.success, "global solve should report success");
    assert!(
        step.max_residual <= settings.discount_curve.validation_tolerance,
        "max_residual {} exceeds tolerance {}",
        step.max_residual,
        settings.discount_curve.validation_tolerance
    );

    let ctx = MarketContext::try_from(result.result.final_market).expect("restore context");
    let curve = ctx.get_discount("USD-OIS").expect("discount curve");
    // ACT/360 USD deposits from Jan 17 spot. The one-year anniversary
    // is followed by a US holiday. Compare spot-to-maturity factors.
    use finstack_quant_core::market_data::traits::Discounting;
    use time::macros::date;
    for (maturity, expected) in [
        (date!(2025 - 07 - 17), 0.9851407930383383),
        (date!(2026 - 01 - 20), 0.9692844526773791),
        (date!(2026 - 07 - 17), 0.9544033785879603),
    ] {
        assert!(
            (curve
                .df_between_dates(date!(2025 - 01 - 17), maturity)
                .expect("discount")
                - expected)
                .abs()
                < 1e-8
        );
    }
    assert!(
        curve.dfs().windows(2).all(|w| w[1] < w[0]),
        "discount factors should decay"
    );
}

/// Global-solve residuals are keyed by quote id, exactly as bootstrap keys
/// them, so `worst_quote_id` and host quote rows name the envelope quote.
#[test]
fn global_solve_residuals_are_keyed_by_quote_id() {
    use finstack_quant_calibration::api::schema::HazardCurveParams;
    use std::collections::BTreeSet;

    let base_date = Date::from_calendar_date(2025, Month::March, 20).unwrap();
    let global = CalibrationMethod::GlobalSolve {
        use_analytical_jacobian: false,
    };
    let ids = |quotes: &[MarketQuote]| -> BTreeSet<String> {
        quotes
            .iter()
            .map(|q| format!("step-0:{}:tolerance_ratio", q.id()))
            .collect()
    };

    let discount_quotes = build_discount_quotes(base_date);
    let (_, report) = cal_utils::execute_step(
        &StepParams::Discount(DiscountCurveParams {
            curve_id: "USD-OIS".into(),
            currency: Currency::USD,
            base_date,
            method: global.clone(),
            interpolation: finstack_quant_core::math::interp::InterpStyle::Linear,
            extrapolation: finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
            overnight_projection: None,
            pricing_forward_id: None,
            conventions: Default::default(),
        }),
        &discount_quotes,
        &MarketContext::new(),
        &CalibrationConfig::default(),
    )
    .expect("discount global solve");
    assert_eq!(
        report.residuals.keys().cloned().collect::<BTreeSet<_>>(),
        ids(&discount_quotes)
    );

    let credit_quotes = build_credit_quotes();
    let (_, report) = cal_utils::execute_step(
        &StepParams::Hazard(HazardCurveParams {
            curve_id: "TEST-ENTITY-SENIOR".into(),
            entity: "TEST-ENTITY".to_string(),
            seniority: finstack_quant_core::market_data::term_structures::Seniority::Senior,
            currency: Currency::USD,
            base_date,
            discount_curve_id: "TEST-DISC".into(),
            recovery_rate: 0.40,
            notional: 1.0,
            method: global,
            doc_clause: None,
            cds_valuation_convention: None,
        }),
        &credit_quotes,
        &MarketContext::new()
            .insert(create_test_discount_curve(base_date))
            .expect("insert market curve"),
        &CalibrationConfig::default(),
    )
    .expect("hazard global solve");
    assert_eq!(
        report.residuals.keys().cloned().collect::<BTreeSet<_>>(),
        ids(&credit_quotes)
    );
}

/// One 4.10% one-year SOFR quote whose swap ends on Good Friday 2027, a New York
/// business day without a SOFR fixing. The curve has one knot, on the payment date,
/// and a flat forward to it. Its discount factor was solved outside the engine in
/// exact decimals with both legs accruing over the same 365 days.
#[test]
fn sofr_swap_ending_on_good_friday_bootstraps_its_own_quote() {
    let base_date = Date::from_calendar_date(2026, Month::March, 24).unwrap();
    let quotes = vec![MarketQuote::Rates(RateQuote::Swap {
        id: QuoteId::new("SOFR-1Y"),
        index: IndexId::new("USD-SOFR-OIS"),
        pillar: Pillar::Tenor(Tenor::parse("1Y").unwrap()),
        rate: 0.0410,
        spread_decimal: None,
    })];
    let params = DiscountCurveParams {
        interpolation: finstack_quant_core::math::interp::InterpStyle::LogLinear,
        overnight_projection: Some(OvernightProjection {
            index_id: IndexId::new("USD-SOFR-OIS"),
            projection_curve_id: "USD-SOFR-OIS".into(),
        }),
        ..discount_params(base_date)
    };
    let curve = run_discount_plan(params, quotes);
    let payment_date = Date::from_calendar_date(2027, Month::March, 30).unwrap();
    let discount = curve.df_on_date(payment_date).expect("discount factor");
    assert!(
        (discount - 0.959_447_050_035_004_5).abs() < 1e-11,
        "{discount}"
    );
}

/// A par worksheet on ACT/360. Deposits settle on 3 January, and the first linear
/// segment fixes the spot factor. The one-year swap pays on 2 January 2026. The
/// two-year swap accrues 364 and 367 days and pays two business days late.
#[test]
fn ois_bootstrap_pays_annual_coupons_after_the_payment_lag() {
    let base_date = time::macros::date!(2025 - 01 - 01);
    let deposit = |days: i64, rate| {
        MarketQuote::Rates(RateQuote::Deposit {
            id: QuoteId::new(format!("DEP-{days}D")),
            index: IndexId::new("USD-SOFR"),
            pillar: Pillar::Date(base_date + time::Duration::days(days)),
            rate,
        })
    };
    let swap = |years: i64, rate| {
        MarketQuote::Rates(RateQuote::Swap {
            id: QuoteId::new(format!("SWP-{years}Y")),
            index: IndexId::new("USD-SOFR-OIS"),
            pillar: Pillar::Date(base_date + time::Duration::days(365 * years)),
            rate,
            spread_decimal: None,
        })
    };
    let step = StepParams::Discount(DiscountCurveParams {
        curve_id: "USD-OIS".into(),
        currency: Currency::USD,
        base_date,
        method: CalibrationMethod::Bootstrap,
        interpolation: finstack_quant_core::math::interp::InterpStyle::Linear,
        extrapolation: finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
        overnight_projection: Some(OvernightProjection {
            index_id: "USD-SOFR-OIS".into(),
            projection_curve_id: "USD-OIS".into(),
        }),
        pricing_forward_id: None,
        conventions: Default::default(),
    });
    let quotes = [
        deposit(30, 0.045),
        deposit(90, 0.046),
        swap(1, 0.047),
        swap(2, 0.048),
    ];
    let (market, report) = cal_utils::execute_step(
        &step,
        &quotes,
        &MarketContext::new(),
        &CalibrationConfig::default(),
    )
    .unwrap();
    assert!(report.success);
    let curve = market.get_discount("USD-OIS").unwrap();
    for (date, expected) in [
        (time::macros::date!(2025 - 01 - 31), 0.9962640099626402),
        (time::macros::date!(2025 - 04 - 01), 0.9886342906405293),
        (time::macros::date!(2026 - 01 - 02), 0.9543959190446859),
        (time::macros::date!(2027 - 01 - 06), 0.9087054148113847),
    ] {
        let factor = curve.df_on_date(date).unwrap();
        // Two legs, each fitted to 1e-8 per unit.
        assert!((factor - expected).abs() < 3e-8, "{date}: {factor}");
    }
}
