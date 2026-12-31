//! Validated full-plan and isolated credit calibration workloads.
//! Parsing and prerequisite solves are outside isolated timings; market restoration,
//! preparation, solving, validation and report construction remain inside.
#[path = "../../valuations/benches/support/mod.rs"]
mod bench_support;
#[path = "support/checked_calibration.rs"]
mod checked;
#[path = "../../valuations/benches/support/record.rs"]
mod record;
use checked::{checked_calibrate, checked_market};
use finstack_quant_models::volatility::sabr::{
    SabrCalibrationRequest, SabrFitControls, SabrFitMode,
};

use criterion::{Criterion, criterion_group, criterion_main};
use finstack_quant_calibration::api::{
    engine,
    prior_market::PriorMarketObject,
    schema::{CalibrationEnvelope, StepParams},
};
use finstack_quant_calibration::recalibration::CachedRecalibrationProvider;
use finstack_quant_core::{
    contract::LoadLimits,
    market_data::context::{CurveState, MarketContext},
    types::CurveId,
};
use finstack_quant_valuations_core::{
    market::conventions::ids::CdsDocClause,
    recalibration::{
        HazardRecalibrationAction, HazardRecalibrationRequest, QuoteBump, RecalibrationProvider,
    },
};
use std::hint::black_box;
use std::sync::Arc;

fn load_example(json: &str) -> CalibrationEnvelope {
    CalibrationEnvelope::from_slice_strict(json.as_bytes(), &LoadLimits::default())
        .expect("valid benchmark envelope")
        .0
}

// Optional untimed diagnostics. Save the full output, including per-quote
// residuals and fitted knots, alongside Criterion's raw samples for each slice.
fn record_evidence(envelope: &CalibrationEnvelope) {
    if let Ok(directory) = std::env::var("FQ_CREDIT_EVIDENCE_DIR") {
        let mut explained = envelope.clone();
        explained.plan.settings.explain.enabled = true;
        let output = checked_calibrate(&explained);
        let directory = std::path::Path::new(&directory);
        std::fs::create_dir_all(directory).expect("evidence directory");
        std::fs::write(
            directory.join(format!("{}.json", envelope.plan.id)),
            serde_json::to_vec_pretty(&output).expect("serialize evidence"),
        )
        .expect("save evidence");
    }
}

fn prior_curve(curve: CurveState) -> PriorMarketObject {
    match curve {
        CurveState::Discount(c) => PriorMarketObject::DiscountCurve(c),
        CurveState::Forward(c) => PriorMarketObject::ForwardCurve(c),
        CurveState::Hazard(c) => PriorMarketObject::HazardCurve(c),
        CurveState::Inflation(c) => PriorMarketObject::InflationCurve(c),
        CurveState::BaseCorrelation(c) => PriorMarketObject::BaseCorrelationCurve(c),
        CurveState::Price(c) => PriorMarketObject::PriceCurve(c),
        CurveState::Parametric(c) => PriorMarketObject::ParametricCurve(c),
    }
}

fn isolate_last(envelope: &CalibrationEnvelope) -> Result<CalibrationEnvelope, String> {
    let mut prefix = envelope.clone();
    let last = prefix.plan.steps.pop().ok_or("no steps")?;
    let output = engine::calibrate(&prefix).map_err(|e| format!("prefix failed: {e}"))?;
    assert!(output.result.report.success, "prerequisites must fit");
    let mut isolated = envelope.clone();
    isolated.plan.id.push_str("_isolated_last_step");
    isolated.plan.steps = vec![last.clone()];
    isolated
        .plan
        .quote_sets
        .retain(|key, _| key == &last.quote_set);
    let quote_ids = isolated
        .plan
        .quote_sets
        .get(&last.quote_set)
        .ok_or("missing quote set")?;
    isolated.market_data.retain(|datum| {
        datum.as_quote().is_none() || quote_ids.iter().any(|id| id.as_str() == datum.id())
    });
    isolated.prior_market = output
        .result
        .final_market
        .curves
        .into_iter()
        .map(prior_curve)
        .collect();
    isolated.prior_market.extend(
        output
            .result
            .final_market
            .surfaces
            .into_iter()
            .map(PriorMarketObject::VolSurface),
    );
    isolated.prior_market.extend(
        output
            .result
            .final_market
            .cap_floor_hw1f_models
            .into_iter()
            .map(PriorMarketObject::CapFloorHullWhiteModel),
    );
    Ok(isolated)
}

// Independent clean CDS worksheet using QuantLib 1.43 US settlement dates,
// ACT/360 quarterly coupons through maturity, T+3 accrued rebate, 40%
// recovery and daily midpoint integration of default cashflows. Piecewise
// constant hazards are fitted to the stated quotes using the annual OIS
// par strip with log-linear discounting. Even the smallest 1 bp shock
// changes the affected survival by >0.00018. The 0.000005 budget covers
// calendar and midpoint integration differences.
use finstack_quant_core::market_data::term_structures::HazardCurve;
use time::{Date, macros::date};
const ISSUER_DATES: [Date; 5] = [
    date!(2027 - 06 - 20),
    date!(2029 - 06 - 20),
    date!(2031 - 06 - 20),
    date!(2033 - 06 - 20),
    date!(2036 - 06 - 20),
];
const LONG_DATES: [Date; 5] = [
    date!(2031 - 06 - 20),
    date!(2036 - 06 - 20),
    date!(2041 - 06 - 20),
    date!(2046 - 06 - 20),
    date!(2056 - 06 - 20),
];
const ISSUER: [f64; 5] = [
    0.985101644637,
    0.943404724801,
    0.891891759785,
    0.835469179071,
    0.759512707386,
];
const PARALLEL: [f64; 5] = [
    0.984916823203,
    0.942908796523,
    0.891118383564,
    0.834454877692,
    0.758195763545,
];
const SINGLE_BUMPS: [[f64; 5]; 5] = [
    [
        0.984916823203,
        0.943423629742,
        0.891910845662,
        0.835488053611,
        0.759530594997,
    ],
    [
        0.985101644637,
        0.942889848200,
        0.891959036130,
        0.835535920015,
        0.759576103796,
    ],
    [
        0.985101644637,
        0.943404724801,
        0.891031832474,
        0.835579106093,
        0.759617316040,
    ],
    [
        0.985101644637,
        0.943404724801,
        0.891891759785,
        0.834258937269,
        0.759699434458,
    ],
    [
        0.985101644637,
        0.943404724801,
        0.891891759785,
        0.835469179071,
        0.757822501360,
    ],
];

fn check_survival(hazard: &HazardCurve, dates: [Date; 5], expected: [f64; 5]) {
    for (date, reference) in dates.into_iter().zip(expected) {
        let sp = hazard.sp_on_date(date).expect("survival probability");
        assert!(
            (sp - reference).abs() < 5e-6,
            "{} {date}: {sp} vs {reference}",
            hazard.id()
        );
    }
}

fn check_issuer(envelope: &CalibrationEnvelope, dates: [Date; 5], expected: [f64; 5]) {
    let market = checked_market(envelope);
    let hazard = market.get_hazard("ISSUER-A-CDS").expect("issuer hazard");
    check_survival(&hazard, dates, expected);
}

fn bench_hazard_bootstrap(c: &mut Criterion) {
    let envelope = load_example(include_str!(
        "../examples/market_bootstrap/03_single_name_hazard.json"
    ));

    let isolated = isolate_last(&envelope).expect("isolate calibrated prerequisites");
    check_issuer(&isolated, ISSUER_DATES, ISSUER);
    check_issuer(&envelope, ISSUER_DATES, ISSUER);
    record_evidence(&isolated);
    c.bench_function("calibration_hazard_isolated_5_pillars", |b| {
        b.iter(|| checked_calibrate(black_box(&isolated)))
    });

    c.bench_function("calibration_hazard_full_plan_5_pillars", |b| {
        b.iter(|| checked_calibrate(black_box(&envelope)))
    });

    c.bench_function("calibration_hazard_rebootstrap_parallel_5_pillars", |b| {
        let result = checked_calibrate(&envelope);
        let market = Arc::new(
            MarketContext::try_from(result.result.final_market)
                .expect("market state should rebuild"),
        );
        let request = HazardRecalibrationRequest {
            hazard: market
                .get_hazard("ISSUER-A-CDS")
                .expect("calibrated hazard curve should exist"),
            source_market: Arc::clone(&market),
            target_market: market,
            discount_curve_id: CurveId::new("USD-OIS"),
            doc_clause: Some(CdsDocClause::IsdaNa),
            cds_valuation_convention: None,
            deal_quote_override: None,
            action: HazardRecalibrationAction::SpreadBump(QuoteBump::ParallelBp(1.0)),
        };
        bench_support::bench(
            b,
            || {
                CachedRecalibrationProvider::default()
                    .rebuild_hazard_curve(black_box(&request))
                    .expect("hazard rebootstrap should succeed")
            },
            |bumped| check_survival(bumped, ISSUER_DATES, PARALLEL),
        )
    });
}

fn bench_base_correlation_bootstrap(c: &mut Criterion) {
    let envelope = load_example(include_str!(
        "../examples/market_bootstrap/05_cdx_base_correlation.json"
    ));

    let isolated = isolate_last(&envelope).expect("isolate calibrated prerequisites");
    check_smile(&checked_market(&isolated));
    record_evidence(&isolated);
    c.bench_function("calibration_base_correlation_isolated_5_knots", |b| {
        b.iter(|| checked_calibrate(black_box(&isolated)))
    });

    c.bench_function("calibration_base_correlation_full_plan_5_knots", |b| {
        assert_eq!(envelope.plan.steps.len(), 3);
        bench_support::bench(
            b,
            || checked_calibrate(black_box(&envelope)),
            |output| validate_base_correlation_output(&envelope, output),
        );
    });
}

fn check_calibration_report(report: &finstack_quant_calibration::CalibrationReport) {
    assert!(report.success, "{}", report.convergence_reason);
    assert!(report.validation_passed);
    assert!(report.validation_error.is_none());
    assert!(!report.residuals.is_empty());
    assert!(report.residuals.values().all(|value| value.is_finite()));
    assert!(report.objective_value.is_finite());
    assert!(report.max_residual.is_finite());
    assert!(report.rmse.is_finite());
    assert!(report.max_residual_ratio.is_none_or(f64::is_finite));
    assert!(report.rmse_ratio.is_none_or(f64::is_finite));
    if let Some(tolerance) = report.success_tolerance {
        assert!(tolerance.is_finite() && tolerance > 0.0);
        assert!(report.max_residual <= tolerance);
    }
}

/// Untimed structural checks on the full-plan base-correlation output.
fn validate_base_correlation_output(
    envelope: &CalibrationEnvelope,
    output: &finstack_quant_calibration::api::schema::CalibrationResultEnvelope,
) {
    let result = &output.result;
    check_calibration_report(&result.report);
    assert_eq!(result.step_reports.len(), envelope.plan.steps.len());
    let mut quote_count = 0;
    for step in &envelope.plan.steps {
        let report = result.step_reports.get(&step.id).expect("step report");
        check_calibration_report(report);
        let quotes = envelope
            .plan
            .quote_sets
            .get(&step.quote_set)
            .expect("step quote set");
        assert_eq!(report.residuals.len(), quotes.len());
        assert!(
            quotes
                .iter()
                .all(|id| report.residuals.contains_key(id.as_str()))
        );
        quote_count += quotes.len();
    }
    assert_eq!(quote_count, 16);
    assert_eq!(result.report.residuals.len(), quote_count);
    let market = MarketContext::try_from(result.final_market.clone())
        .expect("calibrated market should rebuild");
    check_smile(&market);
    record::capture("calibration_base_correlation_full_plan_5_knots", || {
        serde_json::json!({
            "fixture": {
                "envelope": envelope,
                "timing_boundary": "complete canonical calibration engine, including rate/hazard prerequisite calibration and all final repricing",
                "expected_steps": 3,
                "expected_quotes": 16,
                "expected_correlation_knots": 5,
            },
            "output": output,
        })
    });
}

// Both CDX panels bootstrap the linear USD-OIS strip and then the same
// 50/75/100/110/120 bp index. The deposit and CDS worksheets above give
// the spot-to-August discount and the five June survival controls.
fn check_cdx_market(market: &MarketContext) {
    let discount = market
        .get_discount("USD-OIS")
        .expect("chained USD discount");
    let factor = discount
        .df_on_date(date!(2026 - 08 - 12))
        .expect("three month factor");
    assert!(
        (factor - 0.9863126300269599).abs() < 2e-8,
        "OIS factor {factor}"
    );
    let hazard = market.get_hazard("CDX-NA-IG-46").expect("index hazard");
    check_survival(
        &hazard,
        ISSUER_DATES,
        [
            0.990662204676,
            0.961014141367,
            0.915104447851,
            0.872372261475,
            0.807690053091,
        ],
    );
}

// Independent finite pool fit to the five quoted actual cash amounts.
// Integrate a 125-name conditional binomial over one Gaussian factor
// (224-point Gauss-Legendre on [-10, 10] checked at 160 nodes), applying
// 60% loss severity, daily opening ACT/360 premiums with NYSE Following
// payments and civil-close protection. The synthetic 05 envelope retains
// actual cash from the original 20% to 24% skew. Allow 1e-6 correlation error.
fn check_smile(market: &MarketContext) {
    check_cdx_market(market);
    let index = market
        .get_tranche_index("CDX-NA-IG-46", 46, 1, date!(2031 - 06 - 20))
        .expect("series 46 version 1, five-year fit");
    assert_eq!(index.correlation_bindings().len(), 1);
    let binding = &index.correlation_bindings()[0];
    assert_eq!(binding.market_origin, date!(2026 - 05 - 08));
    assert_eq!(binding.curve_id.as_str(), "CDX-NA-IG-46_CORR");
    assert_eq!(
        binding.quote_ids,
        [
            "CDX-IG-46-0-3",
            "CDX-IG-46-3-7",
            "CDX-IG-46-7-10",
            "CDX-IG-46-10-15",
            "CDX-IG-46-15-30",
        ]
    );
    let curve = market
        .get_base_correlation("CDX-NA-IG-46_CORR")
        .expect("correlation curve");
    assert_eq!(curve.len(), 5);
    // A carried-forward seed can be inside the quote tolerances but is
    // not the solved smile.
    assert_ne!(curve.correlations(), &[0.20, 0.21, 0.22, 0.23, 0.24]);
    assert!(curve.get_shape_report().is_monotonic);
    assert_eq!(curve.detachment_points(), &[3.0, 7.0, 10.0, 15.0, 30.0]);
    for (&actual, reference) in curve.correlations().iter().zip([
        0.2005122167650906,
        0.2108272017138305,
        0.21917530648763883,
        0.23074321433875955,
        0.2360726024924586,
    ]) {
        assert!(
            (actual - reference).abs() < 1e-6,
            "correlation {actual} vs {reference}"
        );
    }
    assert_eq!(
        index.base_correlation_curve().correlations(),
        curve.correlations()
    );
    assert_eq!(
        index.base_correlation_curve().detachment_points(),
        curve.detachment_points()
    );
}

fn bench_hazard_variants(c: &mut Criterion) {
    let source = include_str!("../examples/market_bootstrap/03_single_name_hazard.json");
    for (variant, dates, reference) in [
        (
            "distressed",
            ISSUER_DATES,
            [
                0.886832258306,
                0.620397781759,
                0.373541859448,
                0.185285734194,
                0.051580714673,
            ],
        ),
        (
            "upfront",
            ISSUER_DATES,
            [
                0.972926712352,
                0.935295903593,
                0.898463691340,
                0.862315191930,
                0.812917207598,
            ],
        ),
        (
            "long_tenor",
            LONG_DATES,
            [
                0.933488397881,
                0.821885608261,
                0.697054286464,
                0.570871341829,
                0.396751927492,
            ],
        ),
    ] {
        let mut json: serde_json::Value = serde_json::from_str(source).expect("source");
        json["plan"]["id"] = format!("hazard_{variant}").into();
        let mut i = 0;
        for datum in json["market_data"].as_array_mut().expect("market data") {
            if datum["type"] != "cds_par_spread" {
                continue;
            }
            match variant {
                "distressed" => {
                    datum["spread_bp"] = [640.0, 880.0, 1040.0, 1160.0, 1240.0][i].into()
                }
                "upfront" => {
                    let object = datum.as_object_mut().expect("quote");
                    object.remove("spread_bp");
                    object.insert("type".into(), "cds_upfront".into());
                    object.insert("coupon_bp".into(), 100.0.into());
                    object.insert("upfront_basis".into(), "clean".into());
                    object.insert(
                        "upfront_fraction".into(),
                        [0.005, 0.008, 0.011, 0.014, 0.017][i].into(),
                    );
                }
                "long_tenor" => {
                    datum["pillar"] = serde_json::json!({"tenor": {"count": ([5,10,15,20,30][i]), "unit": "years"}})
                }
                _ => unreachable!(),
            }
            i += 1;
        }
        assert_eq!(i, 5, "must vary five hazard quotes");
        let envelope = load_example(&serde_json::to_string(&json).expect("envelope"));
        let isolated = isolate_last(&envelope).expect("isolate hazard prerequisites");
        check_issuer(&isolated, dates, reference);
        record_evidence(&isolated);
        c.bench_function(
            &format!("calibration_hazard_{variant}_isolated_5_pillars"),
            |b| b.iter(|| checked_calibrate(black_box(&isolated))),
        );
    }
}

fn bench_hazard_bucket_batches(c: &mut Criterion) {
    use finstack_quant_calibration::recalibration::CachedRecalibrationProvider;
    use finstack_quant_valuations_core::recalibration::{
        HazardRecalibrationAction, HazardRecalibrationRequest, RecalibrationProvider,
    };
    use std::sync::Arc;
    let envelope = load_example(include_str!(
        "../examples/market_bootstrap/03_single_name_hazard.json"
    ));
    let output = checked_calibrate(&envelope);
    let market = Arc::new(MarketContext::try_from(output.result.final_market).expect("market"));
    let hazard = market.get_hazard("ISSUER-A-CDS").expect("hazard");
    let requests: Vec<_> = (0..5)
        .map(|quote_index| HazardRecalibrationRequest {
            hazard: Arc::clone(&hazard),
            source_market: Arc::clone(&market),
            target_market: Arc::clone(&market),
            discount_curve_id: CurveId::new("USD-OIS"),
            doc_clause: None,
            cds_valuation_convention: None,
            deal_quote_override: None,
            action: HazardRecalibrationAction::ExactQuoteIndexBump {
                quote_index,
                bump_bp: 1.0,
            },
        })
        .collect();
    let mut group = c.benchmark_group("hazard_bucket_batch");
    let rebuild = |provider: &CachedRecalibrationProvider, index: usize| {
        provider
            .rebuild_hazard_curve(black_box(&requests[index]))
            .expect("bucket")
    };
    group.bench_function("one_bump", |b| {
        bench_support::bench(
            b,
            || rebuild(&CachedRecalibrationProvider::default(), 0),
            |curve| check_survival(curve, ISSUER_DATES, SINGLE_BUMPS[0]),
        );
    });
    for (label, order) in [
        ("five_ascending", [0, 1, 2, 3, 4]),
        ("five_reverse", [4, 3, 2, 1, 0]),
    ] {
        group.bench_function(label, |b| {
            bench_support::bench(
                b,
                || {
                    let provider = CachedRecalibrationProvider::default();
                    order.map(|index| rebuild(&provider, index))
                },
                |curves| {
                    for (index, curve) in order.into_iter().zip(curves) {
                        check_survival(curve, ISSUER_DATES, SINGLE_BUMPS[index]);
                    }
                },
            );
        });
    }
    group.bench_function("five_concurrent", |b| {
        bench_support::bench(
            b,
            || {
                let provider = CachedRecalibrationProvider::default();
                std::thread::scope(|scope| {
                    let provider = &provider;
                    let workers =
                        [0, 1, 2, 3, 4].map(|index| scope.spawn(move || rebuild(provider, index)));
                    workers.map(|worker| worker.join().expect("worker"))
                })
            },
            |curves| {
                for (curve, expected) in curves.iter().zip(SINGLE_BUMPS) {
                    check_survival(curve, ISSUER_DATES, expected);
                }
            },
        );
    });
    group.finish();
}

// QuantLib 1.43 sabrVolatility, Black quotes, nu=.5 and rho=-.25.
// Two-year slice and held-out strikes use F=.01, alpha=.30, beta=1.
// The other formula rows use (.01,0) and (.05,.5) for (alpha,beta).
// The ten 180-day ACT/365F expiries use beta=1, alpha=.280 to .325 in
// .005 steps and a separate ACT/360 annual par OIS worksheet. Its linear
// spot/3M/1Y/2Y/5Y discount factors are .999419629, .986312630, .950282124,
// .907024165 and .800168315. Forward is 100 bp spot divided by discount.
// Use the actual chained USD-OIS and CDX hazard market for calibration.
#[derive(serde::Deserialize)]
struct SmilePanel {
    strikes: [f64; 21],
    normal: [f64; 21],
    cev: [f64; 21],
    lognormal: [f64; 21],
    held_out: Vec<(f64, f64)>,
    panel: [SmileRow; 10],
}

#[derive(serde::Deserialize)]
struct SmileRow {
    expiry: Date,
    time: f64,
    vols: [f64; 21],
}

fn smile_panel() -> SmilePanel {
    serde_json::from_str(include_str!("support/credit_smiles.json")).expect("QuantLib quotes")
}

// Production fit budget is 0.1 vol point per market quote.
fn check_credit_surface(
    envelope: &CalibrationEnvelope,
    times: &[f64],
    strikes: &[f64],
    vols: &[f64],
) {
    let market = checked_market(envelope);
    check_cdx_market(&market);
    let surface = market
        .get_surface("CDX-NA-IG-46-CDSO-VOL")
        .expect("CDX surface");
    assert_eq!(surface.expiries(), times);
    assert_eq!(surface.secondary_values(), strikes);
    assert_eq!(surface.vols().len(), vols.len());
    for (&actual, &expected) in surface.vols().iter().zip(vols) {
        assert!(
            (actual - expected).abs() <= 1e-3,
            "CDX vol {actual} vs {expected}"
        );
    }
}

fn bench_credit_vol(c: &mut Criterion) {
    use finstack_quant_calibration::api::market_datum::{MarketDatum, PriceDatum};
    use finstack_quant_calibration::quotes::{QuoteId, VolQuote};
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_models::volatility::sabr::SabrCalibrator;
    let mut small = isolate_last(&load_example(include_str!(
        "../examples/market_bootstrap/06_cdx_index_vol.json"
    )))
    .expect("isolate vol prerequisites");
    // Supply the quoted spread and zero dividend yield via the market
    // snapshot so the standard lookup path is exercised for both panels.
    let StepParams::VolSurface(params) = &mut small.plan.steps[0].params else {
        unreachable!("CDX vol step")
    };
    params.spot_override = None;
    params.dividend_yield_override = None;
    for (id, value) in [("CDX-NA-IG-46", 0.01), ("CDX-NA-IG-46-DIVYIELD", 0.0)] {
        small.market_data.push(MarketDatum::Price(PriceDatum {
            id: id.into(),
            scalar: MarketScalar::unitless(value).expect("quoted scalar"),
        }));
    }

    check_credit_surface(
        &small,
        &[0.1095890410958904, 0.36164383561643837, 0.6109589041095891],
        &[0.004, 0.01, 0.0125],
        &[0.3603, 0.3603, 0.3603, 0.37, 0.37, 0.37, 0.38, 0.38, 0.38],
    );
    record_evidence(&small);
    c.bench_function("credit_vol/small_3x3", |b| {
        b.iter(|| checked_calibrate(black_box(&small)))
    });
    let mut large = small.clone();
    large.plan.id = "credit_vol_large_10x21".into();
    let data = smile_panel();
    let strikes = data.strikes;
    let times = data.panel.each_ref().map(|row| row.time);
    let step = &mut large.plan.steps[0];
    let StepParams::VolSurface(params) = &mut step.params else {
        unreachable!("CDX vol step")
    };
    params.target_expiries = times.to_vec();
    params.target_strikes = strikes.to_vec();
    let ids = large
        .plan
        .quote_sets
        .get_mut(&step.quote_set)
        .expect("vol set");
    ids.clear();
    large
        .market_data
        .retain(|datum| !matches!(datum, MarketDatum::VolQuote(_)));
    for (i, row) in data.panel.iter().enumerate() {
        for (j, (&strike, vol)) in strikes.iter().zip(row.vols).enumerate() {
            let id = QuoteId::new(format!("CREDIT-VOL-{i}-{j}"));
            ids.push(id.clone());
            large
                .market_data
                .push(MarketDatum::VolQuote(VolQuote::OptionVol {
                    id,
                    underlying: params.underlying_ticker.clone().into(),
                    expiry: row.expiry,
                    strike,
                    vol,
                }));
        }
    }
    let large = load_example(&serde_json::to_string(&large).expect("large JSON"));
    let expected: Vec<_> = data.panel.iter().flat_map(|row| row.vols).collect();
    check_credit_surface(&large, &times, &strikes, &expected);
    record_evidence(&large);
    c.bench_function("credit_vol/large_10x21", |b| {
        b.iter(|| checked_calibrate(black_box(&large)))
    });
    let vols = data.lognormal;
    assert_eq!(data.held_out.len(), 41);
    for pinned in [false, true] {
        let calibrator = SabrCalibrator::new(SabrFitControls {
            residual_tolerance: 1e-12,
            step_tolerance: 1e-12,
            max_iterations: 2000,
            nu_bounds: [0.001, 2.0],
            rho_bounds: [-0.99, 0.99],
        })
        .expect("fit controls");
        let fit = || {
            calibrator
                .calibrate(&SabrCalibrationRequest {
                    forward: black_box(0.01),
                    strikes: black_box(&strikes).to_vec(),
                    market_vols: black_box(&vols).to_vec(),
                    time_to_expiry: black_box(2.0),
                    beta: black_box(1.0),
                    convention: finstack_quant_models::volatility::VolatilityConvention::Lognormal,
                    shift: None,
                    mode: if pinned {
                        SabrFitMode::Pinned {
                            alpha_bracket: [1e-10, 1.0],
                            alpha_tolerance: 1e-15,
                            max_updates: 150,
                            quote_tolerance: 1e-12,
                        }
                    } else {
                        SabrFitMode::Free
                    },
                    max_abs_quote_error: 1e-4,
                    companion_quotes: vec![],
                })
                .expect("fit")
        };
        let outcome = fit();
        // These noiseless two-year quotes use identical forward inputs.
        // Require one hundredth of a volatility bp, even in the held-out wings.
        let check = |strike, expected: f64| {
            let actual = outcome
                .parameters
                .implied_vol(
                    0.01,
                    strike,
                    2.0,
                    finstack_quant_models::volatility::VolatilityConvention::Lognormal,
                )
                .expect("Black vol");
            assert!(
                (actual - expected).abs() < 1e-6,
                "pinned={pinned}, strike={strike}: {actual} vs {expected}"
            );
            (strike, actual)
        };
        for (strike, expected) in strikes.into_iter().zip(vols) {
            check(strike, expected);
        }
        let off_grid: Vec<_> = data.held_out.iter().map(|&(k, v)| check(k, v)).collect();
        if let Ok(directory) = std::env::var("FQ_CREDIT_EVIDENCE_DIR") {
            std::fs::write(
                std::path::Path::new(&directory).join(format!("sabr_pinned_{pinned}.json")),
                serde_json::to_vec_pretty(
                    &serde_json::json!({"outcome":outcome,"off_grid":off_grid}),
                )
                .expect("serialize"),
            )
            .expect("write model evidence");
        }
        c.bench_function(
            if pinned {
                "credit_vol/pinned_21"
            } else {
                "credit_vol/free_21"
            },
            |b| b.iter(fit),
        );
    }
}

fn bench_sabr_formula(c: &mut Criterion) {
    use finstack_quant_models::volatility::sabr::SabrParameters;
    let data = smile_panel();
    let strikes = data.strikes;
    for (label, alpha, beta, expected) in [
        ("normal", 0.01, 0.0, data.normal),
        ("cev", 0.05, 0.5, data.cev),
        ("lognormal", 0.3, 1.0, data.lognormal),
    ] {
        let parameters = SabrParameters::new(alpha, beta, 0.5, -0.25, None).expect("parameters");
        // Same Hagan expansion, allowing rounding in the two log evaluations.
        for (strike, reference) in strikes.into_iter().zip(expected) {
            let vol = parameters
                .implied_vol(
                    0.01,
                    strike,
                    2.0,
                    finstack_quant_models::volatility::VolatilityConvention::Lognormal,
                )
                .expect("Black vol");
            assert!(
                (vol - reference).abs() < 1e-11,
                "{label} strike {strike}: {vol} vs {reference}"
            );
        }
        c.bench_function(&format!("sabr_formula/{label}_21"), |b| {
            b.iter(|| {
                for &strike in &strikes {
                    black_box(
                        parameters
                            .implied_vol(
                                black_box(0.01),
                                black_box(strike),
                                black_box(2.0),
                                finstack_quant_models::volatility::VolatilityConvention::Lognormal,
                            )
                            .expect("valid vol"),
                    );
                }
            })
        });
    }
}

criterion_group!(
    benches,
    bench_hazard_bootstrap,
    bench_hazard_variants,
    bench_hazard_bucket_batches,
    bench_base_correlation_bootstrap,
    bench_credit_vol,
    bench_sabr_formula
);
criterion_main!(benches);
