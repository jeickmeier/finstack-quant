//! Numerical controls for the frozen five-knot calibration benchmark.
//!
//! The seven contracts also supply the credit-side error-budget exporter.
//! Export only after checking the production marks and risk measures.

use super::*;
use crate::api::{engine, schema::StepParams};
use finstack_quant_core::canonical::content_hash;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations_credit::cds_tranche::CdsTranche;
use serde::Serialize;
use serde_json::json;

const BENCHMARK: &str = "calibration_base_correlation_full_plan_5_knots";

// Independent worksheet from the 05_cdx_base_correlation market quotes.
// Bootstrap linear ACT/365F discount factors from spot deposits and annual
// ACT/360 OIS, T+2 payments. Solve clean CDS par spreads with piecewise
// constant ACT/360 hazards, half-day default accrual, T+3 rebate and six
// Gauss-Legendre points per day. Dates use QuantLib US settlement and NYSE.
// The live full plan recalibrates both prerequisites. The isolated credit
// benchmark has historical dependency curves and different risk values.
// Solve each equity cap by Brent against the upfront, using a 125-name
// conditional binomial distribution, 40% recovery, Gaussian common factor,
// daily opening ACT/360 premium and zero-lag civil protection. A 224-node
// Gauss-Legendre rule over [-10, 10] agrees with 160 nodes within USD 6e-15.
// Columns are trade, USD notional, PV, signed premium PV per bp and PV change
// per one percentage point parallel correlation shift (symmetric +/- 0.01).
// Quoted trades are at par including the contractual upfront.
const CONTROLS: [(&str, f64, f64, f64, f64); 7] = [
    (
        "CDX-IG-46-0-3",
        0.03,
        0.0,
        -8.613109421522779e-06,
        -0.000262371269608078,
    ),
    (
        "CDX-IG-46-3-7",
        0.04,
        0.0,
        -1.6700830911748277e-05,
        -0.00011926788130628245,
    ),
    (
        "CDX-IG-46-7-10",
        0.03,
        0.0,
        -1.3585627392947534e-05,
        4.922967734762897e-05,
    ),
    (
        "CDX-IG-46-10-15",
        0.05,
        0.0,
        -2.3262065940378644e-05,
        0.00012370296845111363,
    ),
    (
        "CDX-IG-46-15-30",
        0.15,
        0.0,
        -7.084172791939092e-05,
        0.00018890268384132202,
    ),
    (
        "calibration_off_grid_0_5",
        0.03,
        0.016332778076633005,
        -9.984435699183644e-06,
        -0.0002178220209887883,
    ),
    (
        "calibration_off_grid_5_12",
        0.03,
        0.0035983026347708403,
        -1.3502141562107079e-05,
        3.4548272489333745e-05,
    ),
];
// The credit benchmark allocates USD 1e-9 for finite-pool integration
// on a USD 1 pool, also bounding a half-difference of shocked PVs.
// One basis point of running premium accrues for less than six years.
const USD_LIMIT: f64 = 1e-9;
const PREMIUM_BP_LIMIT: f64 = 6e-13;

#[derive(Serialize)]
struct ControlCase {
    id: String,
    role: &'static str,
    quote_id: Option<String>,
    instrument: CdsTranche,
}

#[test]
fn base_correlation_performance_control_export() {
    let envelope = crate::api::validate::parse_envelope(include_str!(
        "../../examples/market_bootstrap/05_cdx_base_correlation.json"
    ))
    .expect("unchanged benchmark envelope");
    let step = envelope
        .plan
        .steps
        .iter()
        .find(|step| matches!(step.params, StepParams::BaseCorrelation(_)))
        .expect("base correlation step");
    let StepParams::BaseCorrelation(params) = &step.params else {
        unreachable!("step selected by variant");
    };
    let result = engine::calibrate(&envelope).expect("complete benchmark calibration");
    assert!(result.result.report.success);
    assert!(result.result.report.validation_passed);
    assert_eq!(result.result.step_reports.len(), 3);
    for report in result.result.step_reports.values() {
        assert!(report.success && report.validation_passed);
        assert!(report.validation_error.is_none());
        assert!(
            report
                .residuals
                .values()
                .all(|residual| residual.is_finite())
        );
    }
    let report = result
        .result
        .step_reports
        .get(&step.id)
        .expect("fit report");
    let solver_tolerance = 1e-12;
    assert_eq!(envelope.plan.settings.solver.tolerance(), solver_tolerance);
    assert!(report.max_residual <= solver_tolerance);
    let market =
        MarketContext::try_from(result.result.final_market.clone()).expect("calibrated market");
    let quotes: Vec<_> = envelope
        .market_data
        .iter()
        .filter_map(|datum| match datum.as_quote() {
            Some(MarketQuote::CdsTranche(quote)) => Some(quote),
            _ => None,
        })
        .collect();
    let target =
        BaseCorrelationTarget::new(params.clone(), market.clone()).expect("tranche copula");
    let mut prepared = target
        .prepare_quotes(quotes)
        .expect("canonical quote trades");
    prepared.sort_by(|left, right| left.detachment_pct.total_cmp(&right.detachment_pct));
    assert_eq!(prepared.len(), 5);
    // Rebuild each canonical trade exactly as quote preparation does; the
    // prepared quote retains only the pricing snapshot.
    let build_ctx = target.build_ctx();
    let mut cases: Vec<_> = prepared
        .iter()
        .map(|prepared| ControlCase {
            id: prepared.quote.id.as_str().to_string(),
            role: "quoted",
            quote_id: Some(prepared.quote.id.as_str().to_string()),
            instrument: build_cds_tranche_instrument(&prepared.quote, &build_ctx)
                .expect("canonical quote trade"),
        })
        .collect();
    for (id, attach_pct, detach_pct) in [
        ("calibration_off_grid_0_5", 0.0, 5.0),
        ("calibration_off_grid_5_12", 5.0, 12.0),
    ] {
        // These additional PV controls keep the first canonical trade's
        // dates, calendar, coupon and notional. They are not quoted trades,
        // so they have no copied market upfront.
        let mut instrument = cases[0].instrument.clone();
        instrument.id = InstrumentId::new(id);
        instrument.attach_pct = attach_pct;
        instrument.detach_pct = detach_pct;
        instrument.upfront = None;
        instrument.validate().expect("off-grid control contract");
        cases.push(ControlCase {
            id: id.to_string(),
            role: "off_grid",
            quote_id: None,
            instrument,
        });
    }
    let index = market
        .get_tranche_index(
            &params.index_id,
            params.series,
            params.index_version,
            params.maturity,
        )
        .expect("dated calibrated index");
    let curve = index.base_correlation_curve();
    // Decimal correlation controls from the same five Brent solves.
    // Use the calibration suite's 1e-6 absolute convention for fitted
    // correlations, allowing for integration error in the thin senior cap.
    assert_eq!(curve.detachment_points(), &[3., 7., 10., 15., 30.]);
    assert_eq!(curve.correlations().len(), 5);
    for (actual, expected) in curve.correlations().iter().zip([
        0.2005122167650906,
        0.2108272017138305,
        0.21917530648763883,
        0.23074321433875955,
        0.2360726024924586,
    ]) {
        assert!(
            (actual - expected).abs() < 1e-6,
            "correlation {actual} vs {expected}"
        );
    }
    assert!(curve.get_shape_report().is_monotonic);
    for quote in &prepared {
        let residual = target
            .calculate_residual(curve, quote)
            .expect("quote residual");
        assert!(residual.abs() <= solver_tolerance);
        assert_eq!(
            residual.to_bits(),
            report.residuals[quote.quote.id.as_str()].to_bits()
        );
    }
    assert_eq!(cases.len(), CONTROLS.len());
    let mut measurements = Vec::with_capacity(cases.len());
    for (case, (id, notional, pv, premium_bp, corr01)) in cases.iter().zip(CONTROLS) {
        let instrument = &case.instrument;
        assert_eq!(case.id, id);
        assert_eq!(instrument.notional.currency(), Currency::USD);
        assert_eq!(instrument.notional.amount(), notional);
        let pricer =
            CdsTranchePricer::for_tranche(instrument, &market).expect("tranche pricing model");
        let mark = pricer
            .price_tranche(instrument, &market, params.base_date)
            .expect("mark");
        let premium = pricer
            .calculate_premium_pv01(instrument, &market, params.base_date)
            .expect("running spread risk");
        let correlation = pricer
            .calculate_correlation_delta(instrument, &market, params.base_date)
            .expect("correlation risk");
        assert_eq!(mark.currency(), Currency::USD);
        assert!((mark.amount() - pv).abs() <= USD_LIMIT, "{id} PV {mark}");
        assert!(
            (premium - premium_bp).abs() <= PREMIUM_BP_LIMIT,
            "{id} premium PV01 {premium}"
        );
        assert!(
            (correlation - corr01).abs() <= USD_LIMIT,
            "{id} correlation01 {correlation}"
        );
        measurements.push(json!({
            "id": case.id,
            "pv_usd": mark.amount(),
            "premium_pv01_usd_per_bp": premium,
            "correlation01_usd_per_percentage_point": correlation,
        }));
    }
    let fixture = json!({
        "schema_version": 1,
        "benchmark": BENCHMARK,
        "envelope_hash": envelope.content_hash().expect("envelope hash"),
        "as_of": params.base_date,
        "market": market,
        "cases": cases,
    });
    let record = json!({
        "benchmark": BENCHMARK,
        "fixture_hash": content_hash(&fixture).expect("prepared fixture hash"),
        "fixture": fixture,
        "calibration_result": result,
        "knots": {
            "detachment_percent": curve.detachment_points(),
            "correlation_decimal": curve.correlations(),
        },
        "prerequisite_curve_hashes": {
            "discount": content_hash(market.get_discount(&params.discount_curve_id).expect("discount").as_ref()).expect("discount hash"),
            "hazard": content_hash(index.index_credit_curve().as_ref()).expect("hazard hash"),
        },
        "case_order": cases.iter().map(|case| &case.id).collect::<Vec<_>>(),
        "measurements": measurements,
        "solver_tolerance": solver_tolerance,
    });
    if std::env::var_os("FQ_CALIBRATION_DIAGNOSTIC").is_some() {
        eprintln!("FQ_CALIBRATION_DIAGNOSTIC {record}");
    }
}
