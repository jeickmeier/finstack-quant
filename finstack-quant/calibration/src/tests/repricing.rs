//! Calibration repricing tests (canonical) with market-standard tolerance requirements.
//!
//! The goal is to ensure that curves produced by canonical calibration steps can reprice
//! instruments constructed *outside* the solver to reasonable tolerances.

use crate::api::engine;
use crate::api::schema::{
    CalibrationEnvelope, CalibrationPlan, CalibrationStep, DiscountCurveParams, ForwardCurveParams,
    HazardCurveParams, InflationCurveParams, StepParams,
};
use crate::build::BuildCtx;
use crate::build::cds::build_cds_instrument;
use crate::build::rates::build_rate_instrument;
use crate::quotes::CdsQuote;
use crate::quotes::InflationQuote;
use crate::quotes::MarketQuote;
use crate::quotes::RateQuote;
use crate::quotes::{Pillar, QuoteId};
use crate::{CalibrationConfig, CalibrationMethod};
use finstack_quant_core::FxHashMap;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCountContext, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::InflationLag;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, Seniority};
use finstack_quant_core::math::interp::ExtrapolationPolicy;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use finstack_quant_core::types::IndexId;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::PayReceive;
use finstack_quant_valuations_core::market::conventions::ConventionRegistry;
use finstack_quant_valuations_core::market::conventions::ids::{
    CdsConventionKey, CdsDocClause, InflationSwapConventionId, IrFutureContractId,
};
use finstack_quant_valuations_core::recalibration::QuoteBump;
use finstack_quant_valuations_rates::fra::ForwardRateAgreement;
use finstack_quant_valuations_rates::inflation_swap::InflationSwap;
use finstack_quant_valuations_rates::ir_future::InterestRateFuture;
use finstack_quant_valuations_rates::irs::InterestRateSwap;
use rust_decimal::Decimal;
use time::Month;

use crate::test_support as cal_utils;

/// Absolute repricing tolerances per $1M notional.
const REPRICE_PV_ABS_TOL_DOLLARS: f64 = 1.0;
const FRA_TOLERANCE_DOLLARS: f64 = 5.0;
const CDS_TOLERANCE_DOLLARS: f64 = 5.0;
const INFLATION_TOLERANCE_DOLLARS: f64 = 5.0;

fn run_plan(envelope: &CalibrationEnvelope) -> MarketContext {
    let out = engine::calibrate(envelope).expect("calibration should succeed");
    MarketContext::try_from(out.result.final_market).expect("restore context")
}

fn forward_only_envelope(
    base_date: Date,
    quote: RateQuote,
    curve_id: &str,
    index_tenor: Option<finstack_quant_core::dates::Tenor>,
) -> CalibrationEnvelope {
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .knots([(0.0, 1.0), (5.0, 0.78)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");
    let source_market = MarketContext::new()
        .insert(discount)
        .expect("insert market curve");
    let (prior_market, mut market_data) = cal_utils::split_market_context(&source_market);
    let quotes = vec![MarketQuote::Rates(quote)];
    cal_utils::extend_market_data(&mut market_data, &quotes);
    let mut quote_sets = FxHashMap::default();
    quote_sets.insert("forward".to_string(), cal_utils::quote_set_ids(&quotes));

    CalibrationEnvelope {
        schema_url: None,
        schema: crate::api::schema::CalibrationSchema::CURRENT,
        plan: CalibrationPlan {
            id: "forward-global-reprice".to_string(),
            description: None,
            quote_sets: quote_sets.into_iter().collect(),
            settings: CalibrationConfig::default(),
            steps: vec![CalibrationStep {
                id: "fwd".to_string(),
                quote_set: "forward".to_string(),
                params: StepParams::Forward(ForwardCurveParams {
                    curve_id: curve_id.into(),
                    currency: Currency::USD,
                    base_date,
                    index_tenor,
                    discount_curve_id: "USD-OIS".into(),
                    interpolation: Default::default(),
                    extrapolation: ExtrapolationPolicy::Extend,
                    conventions: Default::default(),
                }),
            }],
        },
        market_data,
        prior_market,
    }
}

#[test]
fn discount_curve_deposit_repricing() {
    // Use a business day as base_date to avoid holiday adjustment complications.
    let base_date = Date::from_calendar_date(2025, Month::January, 2).unwrap();
    let currency = Currency::USD;

    // Market standard deposits are quoted by tenor (from spot).
    let deposit_quotes: Vec<RateQuote> = vec![
        RateQuote::Deposit {
            id: QuoteId::new("DEP-1M"),
            index: IndexId::new("USD-Deposit"),
            pillar: Pillar::Tenor(finstack_quant_core::dates::Tenor::parse("1M").unwrap()),
            rate: 0.045,
        },
        RateQuote::Deposit {
            id: QuoteId::new("DEP-3M"),
            index: IndexId::new("USD-Deposit"),
            pillar: Pillar::Tenor(finstack_quant_core::dates::Tenor::parse("3M").unwrap()),
            rate: 0.046,
        },
        RateQuote::Deposit {
            id: QuoteId::new("DEP-6M"),
            index: IndexId::new("USD-Deposit"),
            pillar: Pillar::Tenor(finstack_quant_core::dates::Tenor::parse("6M").unwrap()),
            rate: 0.047,
        },
    ];

    let mm_quotes: Vec<MarketQuote> = deposit_quotes
        .iter()
        .cloned()
        .map(MarketQuote::Rates)
        .collect();
    let mut market_data = Vec::new();
    cal_utils::extend_market_data(&mut market_data, &mm_quotes);
    let mut quote_sets: FxHashMap<String, Vec<QuoteId>> = FxHashMap::default();
    quote_sets.insert("mm".to_string(), cal_utils::quote_set_ids(&mm_quotes));

    let settings = CalibrationConfig::default();

    let plan = CalibrationPlan {
        id: "plan".to_string(),
        description: None,
        quote_sets: quote_sets.into_iter().collect(),
        settings,
        steps: vec![CalibrationStep {
            id: "disc".to_string(),
            quote_set: "mm".to_string(),
            params: StepParams::Discount(DiscountCurveParams {
                curve_id: CurveId::from("USD-OIS"),
                currency,
                base_date,
                method: CalibrationMethod::Bootstrap,
                interpolation: Default::default(),
                extrapolation: ExtrapolationPolicy::Extend,
                overnight_projection: None,
                pricing_forward_id: None,
                conventions: Default::default(),
            }),
        }],
    };

    let envelope = CalibrationEnvelope {
        schema_url: None,

        schema: crate::api::schema::CalibrationSchema::CURRENT,
        plan,
        market_data,
        prior_market: Vec::new(),
    };

    let ctx = run_plan(&envelope);

    let build_ctx = BuildCtx::new(
        base_date,
        cal_utils::STANDARD_NOTIONAL,
        [("discount".to_string(), "USD-OIS".to_string())]
            .into_iter()
            .collect(),
    );

    for q in &deposit_quotes {
        let inst = build_rate_instrument(q, &build_ctx).expect("build deposit instrument");
        let pv = inst.value(&ctx, base_date).unwrap();
        assert!(
            pv.amount().abs() <= REPRICE_PV_ABS_TOL_DOLLARS,
            "deposit should reprice within ${}. PV=${:.6}",
            REPRICE_PV_ABS_TOL_DOLLARS,
            pv.amount(),
        );
    }
}

#[test]
fn discount_curve_swap_repricing() {
    let base_date = Date::from_calendar_date(2025, Month::January, 2).unwrap();
    let currency = Currency::USD;

    let deposit_quotes: Vec<RateQuote> = vec![
        RateQuote::Deposit {
            id: QuoteId::new("DEP-1M"),
            index: IndexId::new("USD-Deposit"),
            pillar: Pillar::Tenor(Tenor::parse("1M").unwrap()),
            rate: 0.045,
        },
        RateQuote::Deposit {
            id: QuoteId::new("DEP-3M"),
            index: IndexId::new("USD-Deposit"),
            pillar: Pillar::Tenor(Tenor::parse("3M").unwrap()),
            rate: 0.046,
        },
    ];

    let swap_quotes: Vec<RateQuote> = vec![
        RateQuote::Swap {
            id: QuoteId::new("OIS-1Y"),
            index: IndexId::new("USD-OIS"),
            pillar: Pillar::Tenor(Tenor::parse("1Y").unwrap()),
            rate: 0.0475,
            spread_decimal: None,
        },
        RateQuote::Swap {
            id: QuoteId::new("OIS-2Y"),
            index: IndexId::new("USD-OIS"),
            pillar: Pillar::Tenor(Tenor::parse("2Y").unwrap()),
            rate: 0.0485,
            spread_decimal: None,
        },
        RateQuote::Swap {
            id: QuoteId::new("OIS-5Y"),
            index: IndexId::new("USD-OIS"),
            pillar: Pillar::Tenor(Tenor::parse("5Y").unwrap()),
            rate: 0.0490,
            spread_decimal: None,
        },
    ];

    let mut disc_quotes: Vec<MarketQuote> = deposit_quotes
        .iter()
        .cloned()
        .map(MarketQuote::Rates)
        .collect();
    disc_quotes.extend(swap_quotes.iter().cloned().map(MarketQuote::Rates));

    let mut market_data = Vec::new();
    cal_utils::extend_market_data(&mut market_data, &disc_quotes);
    let mut quote_sets: FxHashMap<String, Vec<QuoteId>> = FxHashMap::default();
    quote_sets.insert("disc".to_string(), cal_utils::quote_set_ids(&disc_quotes));

    let settings = CalibrationConfig::default();

    let plan = CalibrationPlan {
        id: "plan".to_string(),
        description: None,
        quote_sets: quote_sets.into_iter().collect(),
        settings,
        steps: vec![CalibrationStep {
            id: "disc".to_string(),
            quote_set: "disc".to_string(),
            params: StepParams::Discount(DiscountCurveParams {
                curve_id: CurveId::from("USD-OIS"),
                currency,
                base_date,
                method: CalibrationMethod::GlobalSolve {
                    use_analytical_jacobian: true,
                },
                interpolation: Default::default(),
                extrapolation: ExtrapolationPolicy::Extend,
                overnight_projection: Some(
                    finstack_quant_core::market_data::term_structures::OvernightProjection {
                        index_id: "USD-OIS".into(),
                        projection_curve_id: CurveId::from("USD-OIS"),
                    },
                ),
                pricing_forward_id: None,
                conventions: Default::default(),
            }),
        }],
    };

    let envelope = CalibrationEnvelope {
        schema_url: None,

        schema: crate::api::schema::CalibrationSchema::CURRENT,
        plan,
        market_data,
        prior_market: Vec::new(),
    };

    let ctx = run_plan(&envelope);
    let build_ctx = BuildCtx::new(
        base_date,
        cal_utils::STANDARD_NOTIONAL,
        [
            ("discount".to_string(), "USD-OIS".to_string()),
            ("forward".to_string(), "USD-OIS".to_string()),
        ]
        .into_iter()
        .collect(),
    );

    for q in &swap_quotes {
        let inst = build_rate_instrument(q, &build_ctx).expect("build swap instrument");
        let pv = inst.value(&ctx, base_date).unwrap();
        assert!(
            pv.amount().abs() <= REPRICE_PV_ABS_TOL_DOLLARS,
            "swap should reprice within ${}. PV=${:.6}",
            REPRICE_PV_ABS_TOL_DOLLARS,
            pv.amount(),
        );
    }
}

#[test]
fn forward_curve_fra_repricing() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let currency = Currency::USD;

    // Discount quotes (minimal)
    let disc_quotes: Vec<RateQuote> = vec![
        RateQuote::Deposit {
            id: QuoteId::new(format!("DEP-{:?}", base_date + time::Duration::days(30))),
            index: IndexId::new("USD-Deposit"),
            pillar: Pillar::Date(base_date + time::Duration::days(30)),
            rate: 0.0450,
        },
        RateQuote::Deposit {
            id: QuoteId::new(format!("DEP-{:?}", base_date + time::Duration::days(90))),
            index: IndexId::new("USD-Deposit"),
            pillar: Pillar::Date(base_date + time::Duration::days(90)),
            rate: 0.0460,
        },
    ];

    // Forward quotes (FRAs)
    let april = time::macros::date!(2025 - 04 - 02);
    let july = time::macros::date!(2025 - 07 - 02);
    let october = time::macros::date!(2025 - 10 - 02);
    let fra_quotes = [
        RateQuote::Fra {
            id: QuoteId::new("FRA-3X6"),
            index: IndexId::new("USD-LIBOR-3M"),
            start: Pillar::Date(april),
            end: Pillar::Date(july),
            rate: 0.0470,
        },
        RateQuote::Fra {
            id: QuoteId::new("FRA-6X9"),
            index: IndexId::new("USD-LIBOR-3M"),
            start: Pillar::Date(july),
            end: Pillar::Date(october),
            rate: 0.0480,
        },
    ];

    let disc_quote_bundle: Vec<MarketQuote> = disc_quotes
        .iter()
        .cloned()
        .map(MarketQuote::Rates)
        .collect();
    let fra_quote_bundle: Vec<MarketQuote> =
        fra_quotes.iter().cloned().map(MarketQuote::Rates).collect();
    let mut market_data = Vec::new();
    cal_utils::extend_market_data(&mut market_data, &disc_quote_bundle);
    cal_utils::extend_market_data(&mut market_data, &fra_quote_bundle);
    let mut quote_sets: FxHashMap<String, Vec<QuoteId>> = FxHashMap::default();
    quote_sets.insert(
        "disc".to_string(),
        cal_utils::quote_set_ids(&disc_quote_bundle),
    );
    quote_sets.insert(
        "fra".to_string(),
        cal_utils::quote_set_ids(&fra_quote_bundle),
    );

    let settings = CalibrationConfig::default();

    let plan = CalibrationPlan {
        id: "plan".to_string(),
        description: None,
        quote_sets: quote_sets.into_iter().collect(),
        settings,
        steps: vec![
            CalibrationStep {
                id: "disc".to_string(),
                quote_set: "disc".to_string(),
                params: StepParams::Discount(DiscountCurveParams {
                    curve_id: CurveId::from("USD-OIS"),
                    currency,
                    base_date,
                    method: CalibrationMethod::Bootstrap,
                    interpolation: Default::default(),
                    extrapolation: ExtrapolationPolicy::Extend,
                    overnight_projection: None,
                    pricing_forward_id: None,
                    conventions: Default::default(),
                }),
            },
            CalibrationStep {
                id: "fwd".to_string(),
                quote_set: "fra".to_string(),
                params: StepParams::Forward(ForwardCurveParams {
                    curve_id: CurveId::from("USD-SOFR-3M"),
                    currency,
                    base_date,
                    index_tenor: Some(finstack_quant_core::dates::Tenor::quarterly()),
                    discount_curve_id: CurveId::from("USD-OIS"),
                    interpolation: Default::default(),
                    extrapolation: ExtrapolationPolicy::Extend,
                    conventions: Default::default(),
                }),
            },
        ],
    };

    let envelope = CalibrationEnvelope {
        schema_url: None,

        schema: crate::api::schema::CalibrationSchema::CURRENT,
        plan,
        market_data,
        prior_market: Vec::new(),
    };

    let ctx = run_plan(&envelope);
    let forward = ctx
        .get_forward("USD-SOFR-3M")
        .expect("calibrated forward curve");
    let build_ctx = BuildCtx::new(
        base_date,
        cal_utils::STANDARD_NOTIONAL,
        [
            ("discount".to_string(), "USD-OIS".to_string()),
            ("forward".to_string(), "USD-SOFR-3M".to_string()),
        ]
        .into_iter()
        .collect(),
    );

    for q in &fra_quotes {
        let rate = match q {
            RateQuote::Fra { rate, .. } => *rate,
            _ => continue,
        };
        let instrument = build_rate_instrument(q, &build_ctx).expect("build FRA instrument");
        let fra = instrument
            .as_any()
            .downcast_ref::<ForwardRateAgreement>()
            .expect("rate quote should build an FRA");

        let t_start = forward
            .day_count()
            .year_fraction(
                forward.base_date(),
                fra.start_date,
                DayCountContext::default(),
            )
            .expect("valid FRA start time");
        let t_end = forward
            .day_count()
            .year_fraction(
                forward.base_date(),
                fra.maturity,
                DayCountContext::default(),
            )
            .expect("valid FRA end time");
        let implied_rate = forward
            .rate_between(
                t_start,
                t_end,
                fra.day_count
                    .year_fraction(fra.start_date, fra.maturity, DayCountContext::default())
                    .expect("contractual FRA accrual"),
            )
            .expect("valid DF-implied FRA rate");
        assert!(
            forward
                .knots()
                .iter()
                .any(|knot| (*knot - t_end).abs() < 1e-12),
            "calibrated curve should retain terminal pillar time {t_end:.12}"
        );
        assert!(
            (implied_rate - rate).abs() <= cal_utils::FWD_RATE_ABS_TOL,
            "DF-implied FRA rate should reprice quote: implied={implied_rate:.12}, quote={rate:.12}"
        );

        let pv = instrument.value(&ctx, base_date).unwrap();
        assert!(
            pv.amount().abs() <= FRA_TOLERANCE_DOLLARS,
            "fra should reprice within ${}. PV=${:.2}",
            FRA_TOLERANCE_DOLLARS,
            pv.amount()
        );
    }
    let final_end = fra_quotes
        .iter()
        .filter_map(|quote| {
            let instrument = build_rate_instrument(quote, &build_ctx).ok()?;
            instrument
                .as_any()
                .downcast_ref::<ForwardRateAgreement>()
                .map(|fra| fra.maturity)
        })
        .max()
        .expect("at least one FRA end date");
    let final_end_time = forward
        .day_count()
        .year_fraction(forward.base_date(), final_end, DayCountContext::default())
        .expect("valid final reset-grid end");
    let projection_grid = forward.knots();
    assert!((projection_grid[projection_grid.len() - 1] - final_end_time).abs() < 1e-12);
}

#[test]
fn forward_curve_future_global_solve_reprices_compounded_settlement_quote() {
    let base_date = Date::from_calendar_date(2025, Month::January, 2).expect("base date");
    let quote = RateQuote::Futures {
        id: QuoteId::new("SR3-JUN25"),
        contract: IrFutureContractId::new("CME:SR3"),
        expiry: Date::from_calendar_date(2025, Month::June, 17).expect("expiry"),
        price: 95.0,
        convexity_adjustment: 0.0,
    };
    let envelope = forward_only_envelope(base_date, quote.clone(), "USD-SOFR", None);
    let output = engine::calibrate(&envelope).expect("future forward calibration");
    let report = output
        .result
        .step_reports
        .get("fwd")
        .expect("forward report");
    assert!(report.success, "{}", report.convergence_reason);
    assert_eq!(
        report.solver_method,
        Some(crate::SolverMethod::GlobalFitLmWeightedLsq)
    );
    let context = MarketContext::try_from(output.result.final_market).expect("calibrated context");
    let curve = context.get_forward("USD-SOFR").expect("forward curve");
    let projection_grid = curve.knots();
    let build_ctx = BuildCtx::new(
        base_date,
        cal_utils::STANDARD_NOTIONAL,
        [
            ("discount".to_string(), "USD-OIS".to_string()),
            ("forward".to_string(), "USD-SOFR".to_string()),
        ]
        .into_iter()
        .collect(),
    );
    let instrument = build_rate_instrument(&quote, &build_ctx).expect("future instrument");
    let future = instrument
        .as_any()
        .downcast_ref::<InterestRateFuture>()
        .expect("interest-rate future");
    let period_end = future.period_end.expect("resolved future period end");
    let t_end = curve
        .day_count()
        .year_fraction(curve.base_date(), period_end, DayCountContext::default())
        .expect("end time");
    assert!(
        projection_grid
            .iter()
            .any(|time| (*time - t_end).abs() < 1e-12),
        "retain terminal futures projection pillar"
    );
    let settlement_rate = future
        .model_settlement_rate(&context, base_date)
        .expect("compounded futures settlement rate");
    assert!((settlement_rate - 0.05).abs() < 1e-8);
    let pv = instrument
        .value(&context, base_date)
        .expect("future repricing");
    assert!(pv.amount().abs() <= REPRICE_PV_ABS_TOL_DOLLARS);
}

#[test]
fn forward_curve_swap_global_solve_reprices_df_implied_periods() {
    let base_date = Date::from_calendar_date(2025, Month::January, 2).expect("base date");
    let quote = RateQuote::Swap {
        id: QuoteId::new("USD-LIBOR-3M-SWAP-1Y"),
        index: IndexId::new("USD-LIBOR-3M"),
        pillar: Pillar::Tenor(Tenor::parse("1Y").expect("tenor")),
        rate: 0.05,
        spread_decimal: None,
    };
    let envelope = forward_only_envelope(
        base_date,
        quote.clone(),
        "USD-LIBOR-3M",
        Some(Tenor::quarterly()),
    );
    let output = engine::calibrate(&envelope).expect("swap forward calibration");
    let report = output
        .result
        .step_reports
        .get("fwd")
        .expect("forward report");
    assert!(report.success, "{}", report.convergence_reason);
    assert_eq!(
        report.solver_method,
        Some(crate::SolverMethod::GlobalFitLmWeightedLsq)
    );
    let context = MarketContext::try_from(output.result.final_market).expect("calibrated context");
    let curve = context.get_forward("USD-LIBOR-3M").expect("forward curve");
    let build_ctx = BuildCtx::new(
        base_date,
        cal_utils::STANDARD_NOTIONAL,
        [
            ("discount".to_string(), "USD-OIS".to_string()),
            ("forward".to_string(), "USD-LIBOR-3M".to_string()),
        ]
        .into_iter()
        .collect(),
    );
    let instrument = build_rate_instrument(&quote, &build_ctx).expect("swap instrument");
    let _swap = instrument
        .as_any()
        .downcast_ref::<InterestRateSwap>()
        .expect("interest-rate swap");
    assert!(
        curve.knots().len() >= 2,
        "retain origin and terminal projection factor pillar"
    );
    let pv = instrument
        .value(&context, base_date)
        .expect("swap repricing");
    assert!(pv.amount().abs() <= REPRICE_PV_ABS_TOL_DOLLARS);
}

#[test]
fn hazard_curve_cds_repricing() {
    let base_date = Date::from_calendar_date(2025, Month::March, 20).unwrap();
    let currency = Currency::USD;

    let disc_quotes: Vec<RateQuote> = vec![
        RateQuote::Deposit {
            id: QuoteId::new("DEP-1M"),
            index: IndexId::new("USD-Deposit"),
            pillar: Pillar::Tenor(Tenor::parse("1M").unwrap()),
            rate: 0.045,
        },
        RateQuote::Deposit {
            id: QuoteId::new("DEP-6M"),
            index: IndexId::new("USD-Deposit"),
            pillar: Pillar::Tenor(Tenor::parse("6M").unwrap()),
            rate: 0.047,
        },
    ];

    let cds_quotes: Vec<CdsQuote> = vec![
        CdsQuote::CdsParSpread {
            id: QuoteId::new("CDS-1Y"),
            entity: "REPRICE-ACME".to_string(),
            pillar: Pillar::Date(Date::from_calendar_date(2026, Month::March, 20).unwrap()),
            spread_bp: 120.0,
            recovery_rate: 0.40,
            convention: CdsConventionKey {
                currency,
                doc_clause: CdsDocClause::IsdaNa,
            },
        },
        CdsQuote::CdsParSpread {
            id: QuoteId::new("CDS-3Y"),
            entity: "REPRICE-ACME".to_string(),
            pillar: Pillar::Date(Date::from_calendar_date(2028, Month::March, 20).unwrap()),
            spread_bp: 160.0,
            recovery_rate: 0.40,
            convention: CdsConventionKey {
                currency,
                doc_clause: CdsDocClause::IsdaNa,
            },
        },
    ];

    let disc_quote_bundle: Vec<MarketQuote> = disc_quotes
        .iter()
        .cloned()
        .map(MarketQuote::Rates)
        .collect();
    let cds_quote_bundle: Vec<MarketQuote> =
        cds_quotes.iter().cloned().map(MarketQuote::Cds).collect();
    let mut market_data = Vec::new();
    cal_utils::extend_market_data(&mut market_data, &disc_quote_bundle);
    cal_utils::extend_market_data(&mut market_data, &cds_quote_bundle);
    let mut quote_sets: FxHashMap<String, Vec<QuoteId>> = FxHashMap::default();
    quote_sets.insert(
        "disc".to_string(),
        cal_utils::quote_set_ids(&disc_quote_bundle),
    );
    quote_sets.insert(
        "cds".to_string(),
        cal_utils::quote_set_ids(&cds_quote_bundle),
    );

    let plan = CalibrationPlan {
        id: "plan".to_string(),
        description: None,
        quote_sets: quote_sets.into_iter().collect(),
        settings: Default::default(),
        steps: vec![
            CalibrationStep {
                id: "disc".to_string(),
                quote_set: "disc".to_string(),
                params: StepParams::Discount(DiscountCurveParams {
                    curve_id: "USD-OIS".into(),
                    currency,
                    base_date,
                    method: CalibrationMethod::Bootstrap,
                    interpolation: Default::default(),
                    extrapolation: ExtrapolationPolicy::Extend,
                    overnight_projection: None,
                    pricing_forward_id: None,
                    conventions: Default::default(),
                }),
            },
            CalibrationStep {
                id: "haz".to_string(),
                quote_set: "cds".to_string(),
                params: StepParams::Hazard(HazardCurveParams {
                    curve_id: "REPRICE-ACME-SENIOR".into(),
                    entity: "REPRICE-ACME".to_string(),
                    seniority: Seniority::Senior,
                    currency,
                    base_date,
                    discount_curve_id: "USD-OIS".into(),
                    recovery_rate: 0.40,
                    notional: 1.0,
                    method: CalibrationMethod::Bootstrap,

                    doc_clause: None,
                    cds_valuation_convention: None,
                }),
            },
        ],
    };

    let envelope = CalibrationEnvelope {
        schema_url: None,

        schema: crate::api::schema::CalibrationSchema::CURRENT,
        plan,
        market_data,
        prior_market: Vec::new(),
    };

    let ctx = run_plan(&envelope);

    let mut curve_ids = FxHashMap::default();
    curve_ids.insert("discount".to_string(), "USD-OIS".to_string());
    curve_ids.insert("credit".to_string(), "REPRICE-ACME-SENIOR".to_string());
    let build_ctx = BuildCtx::new(base_date, cal_utils::STANDARD_NOTIONAL, curve_ids);

    for quote in &cds_quotes {
        let inst = build_cds_instrument(quote, &build_ctx).expect("build cds instrument");
        let pv = inst.value(&ctx, base_date).expect("cds valuation");
        assert!(
            pv.amount().abs() <= CDS_TOLERANCE_DOLLARS,
            "cds should reprice within ${}. PV=${:.6}",
            CDS_TOLERANCE_DOLLARS,
            pv.amount(),
        );
    }
}

#[test]
fn hazard_curve_cds_survival_and_repricing() {
    use finstack_quant_core::dates::DayCount;

    let base_date = Date::from_calendar_date(2024, Month::March, 20).expect("trade date");
    let june = Date::from_calendar_date(2024, Month::June, 20).expect("June roll");
    let september = Date::from_calendar_date(2024, Month::September, 20).expect("September roll");
    let discount = DiscountCurve::flat("USD-OIS", base_date, 0.035, DayCount::Act365F)
        .expect("flat continuous discount curve");
    let source = MarketContext::new()
        .insert(discount)
        .expect("discount market");
    let (prior_market, mut market_data) = cal_utils::split_market_context(&source);
    let quotes = [("CDS-JUN", june, 120.0), ("CDS-SEP", september, 160.0)].map(
        |(id, maturity, spread_bp)| CdsQuote::CdsParSpread {
            id: QuoteId::new(id),
            entity: "ACME".to_string(),
            pillar: Pillar::Date(maturity),
            spread_bp,
            recovery_rate: 0.40,
            convention: CdsConventionKey {
                currency: Currency::USD,
                doc_clause: CdsDocClause::IsdaNa,
            },
        },
    );
    let bundle = quotes.clone().map(MarketQuote::Cds);
    cal_utils::extend_market_data(&mut market_data, &bundle);
    let market = run_plan(&CalibrationEnvelope {
        schema_url: None,
        schema: crate::api::schema::CalibrationSchema::CURRENT,
        plan: CalibrationPlan {
            id: "cds-survival".to_string(),
            description: None,
            quote_sets: [("cds".to_string(), cal_utils::quote_set_ids(&bundle))]
                .into_iter()
                .collect(),
            settings: CalibrationConfig::default(),
            steps: vec![CalibrationStep {
                id: "hazard".to_string(),
                quote_set: "cds".to_string(),
                params: StepParams::Hazard(HazardCurveParams {
                    curve_id: "ACME-SENIOR".into(),
                    entity: "ACME".to_string(),
                    seniority: Seniority::Senior,
                    currency: Currency::USD,
                    base_date,
                    discount_curve_id: "USD-OIS".into(),
                    recovery_rate: 0.40,
                    notional: 1.0,
                    method: CalibrationMethod::Bootstrap,
                    doc_clause: None,
                    cds_valuation_convention: None,
                }),
            }],
        },
        market_data,
        prior_market,
    });
    let hazard = market
        .get_hazard("ACME-SENIOR")
        .expect("fitted hazard curve");
    let mut curve_ids = FxHashMap::default();
    curve_ids.insert("discount".to_string(), "USD-OIS".to_string());
    curve_ids.insert("credit".to_string(), "ACME-SENIOR".to_string());
    let build = BuildCtx::new(base_date, cal_utils::STANDARD_NOTIONAL, curve_ids);

    // Independent 70-digit Decimal worksheet. Integrate the protection and
    // affine ACT/360 default accrual over constant-intensity intervals, with
    // half-day bias, a one-day rebate paid March 25 and inclusive maturity.
    // The September contract's first coupon survives through June 19 and pays
    // June 20. Bisection gives annual intensities 0.01991072554351474 and
    // 0.03328941558993130 on the two successive 92-day intervals.
    // The 1e-8 unit-PV acceptance limit is one cent per million. Survival
    // sensitivity exceeds 0.5 and the shortest clean annuity exceeds 0.25.
    for (quote, maturity, survival, spread_bp) in [
        (&quotes[0], june, 0.994_924_626_924_247, 120.0),
        (&quotes[1], september, 0.986_496_411_017_401_4, 160.0),
    ] {
        let actual = hazard.sp_on_date(maturity).expect("pillar survival");
        assert!(
            (actual - survival).abs() <= 2e-8,
            "{maturity} survival {actual}"
        );
        let cds = build_cds_instrument(quote, &build).expect("market CDS");
        let par = cds.par_spread(&market, base_date).expect("implied spread");
        assert!(
            (par - spread_bp).abs() <= 4e-4,
            "{maturity} par spread {par} bp"
        );
        let pv = cds.value(&market, base_date).expect("clean CDS value");
        assert_eq!(pv.currency(), Currency::USD);
        assert!(pv.amount().abs() <= 0.01, "{maturity} clean PV {pv:?}");
    }
}

#[test]
fn hazard_curve_step_report_matches_market_built_cds_repricing() {
    let base_date = Date::from_calendar_date(2025, Month::March, 20).unwrap();
    let currency = Currency::USD;

    let disc_quotes: Vec<RateQuote> = vec![
        RateQuote::Deposit {
            id: QuoteId::new("DEP-1M"),
            index: IndexId::new("USD-Deposit"),
            pillar: Pillar::Tenor(Tenor::parse("1M").unwrap()),
            rate: 0.045,
        },
        RateQuote::Deposit {
            id: QuoteId::new("DEP-6M"),
            index: IndexId::new("USD-Deposit"),
            pillar: Pillar::Tenor(Tenor::parse("6M").unwrap()),
            rate: 0.047,
        },
    ];

    let quote = CdsQuote::CdsParSpread {
        id: QuoteId::new("CDS-3Y"),
        entity: "REPRICE-DIAG".to_string(),
        pillar: Pillar::Date(Date::from_calendar_date(2028, Month::March, 20).unwrap()),
        spread_bp: 100.0,
        recovery_rate: 0.40,
        convention: CdsConventionKey {
            currency,
            doc_clause: CdsDocClause::IsdaNa,
        },
    };

    let disc_quote_bundle: Vec<MarketQuote> = disc_quotes
        .iter()
        .cloned()
        .map(MarketQuote::Rates)
        .collect();
    let cds_quote_bundle: Vec<MarketQuote> = vec![MarketQuote::Cds(quote.clone())];
    let mut market_data = Vec::new();
    cal_utils::extend_market_data(&mut market_data, &disc_quote_bundle);
    cal_utils::extend_market_data(&mut market_data, &cds_quote_bundle);
    let mut quote_sets: FxHashMap<String, Vec<QuoteId>> = FxHashMap::default();
    quote_sets.insert(
        "disc".to_string(),
        cal_utils::quote_set_ids(&disc_quote_bundle),
    );
    quote_sets.insert(
        "cds".to_string(),
        cal_utils::quote_set_ids(&cds_quote_bundle),
    );

    let plan = CalibrationPlan {
        id: "plan".to_string(),
        description: None,
        quote_sets: quote_sets.into_iter().collect(),
        settings: Default::default(),
        steps: vec![
            CalibrationStep {
                id: "disc".to_string(),
                quote_set: "disc".to_string(),
                params: StepParams::Discount(DiscountCurveParams {
                    curve_id: "USD-OIS".into(),
                    currency,
                    base_date,
                    method: CalibrationMethod::Bootstrap,
                    interpolation: Default::default(),
                    extrapolation: ExtrapolationPolicy::Extend,
                    overnight_projection: None,
                    pricing_forward_id: None,
                    conventions: Default::default(),
                }),
            },
            CalibrationStep {
                id: "haz".to_string(),
                quote_set: "cds".to_string(),
                params: StepParams::Hazard(HazardCurveParams {
                    curve_id: "REPRICE-DIAG-SENIOR".into(),
                    entity: "REPRICE-DIAG".to_string(),
                    seniority: Seniority::Senior,
                    currency,
                    base_date,
                    discount_curve_id: "USD-OIS".into(),
                    recovery_rate: 0.40,
                    notional: 1.0,
                    method: CalibrationMethod::Bootstrap,

                    doc_clause: None,
                    cds_valuation_convention: None,
                }),
            },
        ],
    };

    let envelope = CalibrationEnvelope {
        schema_url: None,

        schema: crate::api::schema::CalibrationSchema::CURRENT,
        plan,
        market_data,
        prior_market: Vec::new(),
    };

    let out = engine::calibrate(&envelope).expect("calibration should succeed");
    let ctx = MarketContext::try_from(out.result.final_market).expect("restore context");
    let haz_report = out
        .result
        .step_reports
        .get("haz")
        .expect("hazard step report");

    let mut unit_curve_ids = FxHashMap::default();
    unit_curve_ids.insert("discount".to_string(), "USD-OIS".to_string());
    unit_curve_ids.insert("credit".to_string(), "REPRICE-DIAG-SENIOR".to_string());
    let unit_build_ctx = BuildCtx::new(base_date, 1.0, unit_curve_ids);
    let unit_inst =
        build_cds_instrument(&quote, &unit_build_ctx).expect("build unit cds instrument");
    let prepared_pv = unit_inst
        .value_raw(&ctx, base_date)
        .expect("unit cds valuation");

    let mut curve_ids = FxHashMap::default();
    curve_ids.insert("discount".to_string(), "USD-OIS".to_string());
    curve_ids.insert("credit".to_string(), "REPRICE-DIAG-SENIOR".to_string());
    let build_ctx = BuildCtx::new(base_date, cal_utils::STANDARD_NOTIONAL, curve_ids);
    let inst = build_cds_instrument(&quote, &build_ctx).expect("build cds instrument");
    let pv = inst.value(&ctx, base_date).expect("cds valuation");

    // USD 5 per USD million is five parts per million per unit.
    assert!(haz_report.max_residual <= 5e-6);
    assert!(prepared_pv.abs() <= 5e-6);
    assert!(pv.amount().abs() <= CDS_TOLERANCE_DOLLARS);
}

#[test]
fn hazard_recipe_upfront_inputs_support_par_space_replay() {
    let base_date = Date::from_calendar_date(2025, Month::April, 17).unwrap();
    let currency = Currency::USD;
    let convention = finstack_quant_valuations_core::market::conventions::CdsValuationConvention::BloombergCdswCleanFullPremium;

    let disc_quotes: Vec<RateQuote> = vec![
        RateQuote::Deposit {
            id: QuoteId::new("DEP-1M"),
            index: IndexId::new("USD-Deposit"),
            pillar: Pillar::Tenor(Tenor::parse("1M").unwrap()),
            rate: 0.045,
        },
        RateQuote::Deposit {
            id: QuoteId::new("DEP-6M"),
            index: IndexId::new("USD-Deposit"),
            pillar: Pillar::Tenor(Tenor::parse("6M").unwrap()),
            rate: 0.047,
        },
    ];

    let cds_quotes: Vec<CdsQuote> = vec![
        CdsQuote::CdsUpfront {
            id: QuoteId::new("CDS-UP-3Y"),
            entity: "REPRICE-UPFRONT".to_string(),
            pillar: Pillar::Date(Date::from_calendar_date(2028, Month::March, 20).unwrap()),
            coupon_bp: 100.0,
            upfront_fraction: 0.015,
            upfront_basis: crate::quotes::CdsUpfrontBasis::Clean,
            recovery_rate: 0.40,
            convention: CdsConventionKey {
                currency,
                doc_clause: CdsDocClause::IsdaNa,
            },
        },
        CdsQuote::CdsUpfront {
            id: QuoteId::new("CDS-UP-5Y"),
            entity: "REPRICE-UPFRONT".to_string(),
            pillar: Pillar::Date(Date::from_calendar_date(2030, Month::March, 20).unwrap()),
            coupon_bp: 500.0,
            upfront_fraction: 0.045,
            upfront_basis: crate::quotes::CdsUpfrontBasis::Clean,
            recovery_rate: 0.40,
            convention: CdsConventionKey {
                currency,
                doc_clause: CdsDocClause::IsdaNa,
            },
        },
    ];

    let disc_quote_bundle: Vec<MarketQuote> = disc_quotes
        .iter()
        .cloned()
        .map(MarketQuote::Rates)
        .collect();
    let cds_quote_bundle: Vec<MarketQuote> =
        cds_quotes.iter().cloned().map(MarketQuote::Cds).collect();
    let mut market_data = Vec::new();
    cal_utils::extend_market_data(&mut market_data, &disc_quote_bundle);
    cal_utils::extend_market_data(&mut market_data, &cds_quote_bundle);
    let mut quote_sets: FxHashMap<String, Vec<QuoteId>> = FxHashMap::default();
    quote_sets.insert(
        "disc".to_string(),
        cal_utils::quote_set_ids(&disc_quote_bundle),
    );
    quote_sets.insert(
        "cds".to_string(),
        cal_utils::quote_set_ids(&cds_quote_bundle),
    );

    let plan = CalibrationPlan {
        id: "plan".to_string(),
        description: None,
        quote_sets: quote_sets.into_iter().collect(),
        settings: Default::default(),
        steps: vec![
            CalibrationStep {
                id: "disc".to_string(),
                quote_set: "disc".to_string(),
                params: StepParams::Discount(DiscountCurveParams {
                    curve_id: "USD-OIS".into(),
                    currency,
                    base_date,
                    method: CalibrationMethod::Bootstrap,
                    interpolation: Default::default(),
                    extrapolation: ExtrapolationPolicy::Extend,
                    overnight_projection: None,
                    pricing_forward_id: None,
                    conventions: Default::default(),
                }),
            },
            CalibrationStep {
                id: "haz".to_string(),
                quote_set: "cds".to_string(),
                params: StepParams::Hazard(HazardCurveParams {
                    curve_id: "REPRICE-UPFRONT-SENIOR".into(),
                    entity: "REPRICE-UPFRONT".to_string(),
                    seniority: Seniority::Senior,
                    currency,
                    base_date,
                    discount_curve_id: "USD-OIS".into(),
                    recovery_rate: 0.40,
                    notional: 1.0,
                    method: CalibrationMethod::Bootstrap,

                    doc_clause: None,
                    cds_valuation_convention: Some(convention),
                }),
            },
        ],
    };

    let envelope = CalibrationEnvelope {
        schema_url: None,

        schema: crate::api::schema::CalibrationSchema::CURRENT,
        plan,
        market_data,
        prior_market: Vec::new(),
    };

    let ctx = run_plan(&envelope);
    let hazard = ctx
        .get_hazard("REPRICE-UPFRONT-SENIOR")
        .expect("upfront hazard curve");
    let recipe = hazard
        .hazard_calibration()
        .expect("upfront calibration must retain replay inputs");
    assert_eq!(recipe.calibration_inputs()[0].quote["type"], "cds_upfront");
    assert_eq!(
        recipe.spread_risk_inputs()[0].quote["type"],
        "cds_par_spread"
    );
    use finstack_quant_valuations_core::recalibration::{
        HazardRecalibrationAction, HazardRecalibrationRequest, RecalibrationProvider,
    };
    let provider = crate::recalibration::CachedRecalibrationProvider::default();
    let market = std::sync::Arc::new(ctx.clone());
    let replay = |cds_valuation_convention, action| {
        provider.rebuild_hazard_curve(&HazardRecalibrationRequest {
            hazard: std::sync::Arc::clone(&hazard),
            source_market: std::sync::Arc::clone(&market),
            target_market: std::sync::Arc::clone(&market),
            discount_curve_id: CurveId::new("USD-OIS"),
            doc_clause: None,
            cds_valuation_convention,
            deal_quote_override: None,
            action,
        })
    };
    let spread_bumped = replay(
        None,
        HazardRecalibrationAction::SpreadBump(QuoteBump::ParallelBp(1.0)),
    )
    .expect("upfront-calibrated curve should support par-space CS01 replay");
    assert!(spread_bumped.hazard_calibration().is_some());

    let mut curve_ids = FxHashMap::default();
    curve_ids.insert("discount".to_string(), "USD-OIS".to_string());
    curve_ids.insert("credit".to_string(), "REPRICE-UPFRONT-SENIOR".to_string());
    let build_ctx = BuildCtx::new(base_date, cal_utils::STANDARD_NOTIONAL, curve_ids)
        .with_cds_valuation_convention(Some(convention));

    let restored = replay(
        Some(convention),
        HazardRecalibrationAction::RecoveryRateReplay { recovery_rate: 0.2 },
    )
    .expect("reprice original upfronts at changed recovery");
    let recovery_market = ctx
        .clone()
        .insert(restored.as_ref().clone())
        .expect("changed recovery market");

    for quote in &cds_quotes {
        let recovery_cds = build_cds_instrument(&quote.with_recovery_rate(0.2), &build_ctx)
            .expect("original upfront under new recovery");
        let recovery_pv = recovery_cds
            .value_raw(&recovery_market, base_date)
            .expect("recovery PV");
        assert!(
            recovery_pv.abs() <= CDS_TOLERANCE_DOLLARS,
            "original upfront recovery PV {recovery_pv}"
        );
        let inst = build_cds_instrument(quote, &build_ctx).expect("build cds instrument");
        let pv = inst.value(&ctx, base_date).expect("cds valuation");
        assert!(
            pv.amount().abs() <= CDS_TOLERANCE_DOLLARS,
            "standard upfront cds should reprice within ${}. PV=${:.6}",
            CDS_TOLERANCE_DOLLARS,
            pv.amount(),
        );
    }
}

#[test]
fn inflation_curve_swap_repricing() {
    let base_date = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let currency = Currency::USD;
    let base_cpi = 100.0;

    let disc_quotes: Vec<RateQuote> = vec![
        RateQuote::Deposit {
            id: QuoteId::new("DEP-1M"),
            index: IndexId::new("USD-Deposit"),
            pillar: Pillar::Tenor(Tenor::parse("1M").unwrap()),
            rate: 0.045,
        },
        RateQuote::Deposit {
            id: QuoteId::new("DEP-3M"),
            index: IndexId::new("USD-Deposit"),
            pillar: Pillar::Tenor(Tenor::parse("3M").unwrap()),
            rate: 0.046,
        },
    ];

    let infl_quotes: Vec<InflationQuote> = vec![
        InflationQuote::InflationSwap {
            id: QuoteId::new("USD-CPI-ZCIS-20270115"),
            maturity: Date::from_calendar_date(2027, Month::January, 15).unwrap(),
            rate: 0.02,
            index: "USD-CPI".to_string(),
            convention: InflationSwapConventionId::new("USD"),
        },
        InflationQuote::InflationSwap {
            id: QuoteId::new("USD-CPI-ZCIS-20300115"),
            maturity: Date::from_calendar_date(2030, Month::January, 15).unwrap(),
            rate: 0.025,
            index: "USD-CPI".to_string(),
            convention: InflationSwapConventionId::new("USD"),
        },
    ];

    let disc_quote_bundle: Vec<MarketQuote> = disc_quotes
        .iter()
        .cloned()
        .map(MarketQuote::Rates)
        .collect();
    let infl_quote_bundle: Vec<MarketQuote> = infl_quotes
        .iter()
        .cloned()
        .map(MarketQuote::Inflation)
        .collect();
    let mut market_data = Vec::new();
    cal_utils::extend_market_data(&mut market_data, &disc_quote_bundle);
    cal_utils::extend_market_data(&mut market_data, &infl_quote_bundle);
    let snapshot = finstack_quant_valuations_test_support::inflation::simple_index(
        "USD-CPI", base_date, base_cpi, currency,
    );
    let (_, snapshot_data) = cal_utils::split_market_context(
        &finstack_quant_core::market_data::context::MarketContext::new()
            .insert_inflation_index(snapshot),
    );
    market_data.extend(snapshot_data);
    let mut quote_sets: FxHashMap<String, Vec<QuoteId>> = FxHashMap::default();
    quote_sets.insert(
        "disc".to_string(),
        cal_utils::quote_set_ids(&disc_quote_bundle),
    );
    quote_sets.insert(
        "infl".to_string(),
        cal_utils::quote_set_ids(&infl_quote_bundle),
    );

    let plan = CalibrationPlan {
        id: "plan".to_string(),
        description: None,
        quote_sets: quote_sets.into_iter().collect(),
        settings: Default::default(),
        steps: vec![
            CalibrationStep {
                id: "disc".to_string(),
                quote_set: "disc".to_string(),
                params: StepParams::Discount(DiscountCurveParams {
                    curve_id: "USD-OIS".into(),
                    currency,
                    base_date,
                    method: CalibrationMethod::Bootstrap,
                    interpolation: Default::default(),
                    extrapolation: ExtrapolationPolicy::Extend,
                    overnight_projection: None,
                    pricing_forward_id: None,
                    conventions: Default::default(),
                }),
            },
            CalibrationStep {
                id: "infl".to_string(),
                quote_set: "infl".to_string(),
                params: StepParams::Inflation(InflationCurveParams {
                    curve_id: "USD-CPI".into(),
                    currency,
                    base_date,
                    discount_curve_id: "USD-OIS".into(),
                    index: "USD-CPI".to_string(),
                    observation_lag: "3M".to_string(),
                    base_cpi,
                    source_base_date: base_date,
                    source_base_cpi: base_cpi,
                    day_count: finstack_quant_core::dates::DayCount::Act365F,
                    calendar_id: None,
                    extrapolation: ExtrapolationPolicy::Flat,
                    notional: 1.0,
                    method: CalibrationMethod::Bootstrap,
                    interpolation: Default::default(),
                }),
            },
        ],
    };

    let envelope = CalibrationEnvelope {
        schema_url: None,

        schema: crate::api::schema::CalibrationSchema::CURRENT,
        plan,
        market_data,
        prior_market: Vec::new(),
    };

    let ctx = run_plan(&envelope);
    let conventions = ConventionRegistry::try_global()
        .expect("convention registry")
        .require_inflation_swap(&InflationSwapConventionId::new("USD"))
        .expect("inflation swap conventions");
    let lag = conventions
        .inflation_lag
        .months()
        .map(|months| InflationLag::months(months as u8))
        .unwrap_or(InflationLag::None);

    for quote in &infl_quotes {
        let (maturity, rate) = match quote {
            InflationQuote::InflationSwap { maturity, rate, .. } => (*maturity, *rate),
            InflationQuote::YoYInflationSwap { .. } => continue,
        };
        let swap = InflationSwap::builder()
            .id(format!("INF-SWAP-{}", maturity).into())
            .notional(Money::new(cal_utils::STANDARD_NOTIONAL, currency).expect("valid notional"))
            .start_date(base_date)
            .maturity(maturity)
            .fixed_rate(Decimal::try_from(rate).expect("valid decimal"))
            .inflation_index_id("USD-CPI".into())
            .discount_curve_id("USD-OIS".into())
            .day_count(conventions.day_count)
            .side(PayReceive::Pay)
            .lag_opt(Some(lag))
            .interpolation_opt(Some(conventions.interpolation))
            .base_cpi_opt(Some(base_cpi))
            .business_day_convention(conventions.business_day_convention)
            .calendar_id_opt(Some(conventions.calendar_id.clone().into()))
            .build()
            .expect("inflation swap build");

        let pv = swap
            .value(&ctx, base_date)
            .expect("inflation swap valuation");
        assert!(
            pv.amount().abs() <= INFLATION_TOLERANCE_DOLLARS,
            "inflation swap should reprice within ${}. PV=${:.6}",
            INFLATION_TOLERANCE_DOLLARS,
            pv.amount(),
        );
    }
}
