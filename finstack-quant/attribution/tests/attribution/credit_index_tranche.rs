//! CDS tranche attribution through a credit index dependency.
//!
//! Independent USD controls use QuantLib 1.44.1 US Federal Reserve settlement dates and SciPy
//! Brent solves on 1Y, 3Y, 5Y and 7Y par CDS. Integrate accrued premium and
//! default density with 12-point Gauss-Legendre per civil day.
//! Use clean ACT/360 with a half-day default bias and T+3 accrued rebate.
//! The 125-name Gaussian tranche uses a binomial sum conditional on the
//! systematic factor, integrated at 192 and 256 nodes on [-10,10]. Discount
//! quarterly ACT/360 running premium on daily opening balances at the
//! Following payment date and protection on the civil day of erosion.
//! Both factor quadratures agree within USD 0.000001.
//!
//! Opening 60 bp quotes roll to [60.0035500793, 60.0011966476,
//! 60.0007476740, 60.0005584096] bp at January 9. The rolled tranche
//! is worth -1054549.070354 at 30% detachment correlation and
//! -999030.646592 at 31%. The pricing tests allow ten cents on PV for
//! two capped-loss integrals with absolute error budget 1e-10 on the pool.
//! Full credit moves retain the original one-part-per-million bound.
//! Allow USD 0.50 across the four two-sided 1 bp key-rate differences.

use crate::attribution_support::calibrated_hazard_curve;
use finstack_quant_attribution::{
    AttributionMethod, AttributionRequest, PnlAttribution, TaylorAttributionConfig, attribute_pnl,
    default_waterfall_order,
};
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{
    BaseCorrelationCurve, CreditIndexData, DiscountCurve, HazardCurve,
};
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::Money;
use finstack_quant_valuations::instruments::credit_derivatives::cds_tranche::{
    CdsTranche, CdsTrancheParams, TrancheSchedule, TrancheSettlement, TrancheTerms,
};
use finstack_quant_valuations::instruments::{Instrument, PayReceive};
use finstack_quant_valuations::market::conventions::ids::{CdsConventionKey, CdsDocClause};
use std::sync::Arc;
use time::macros::date;

const INDEX_ID: &str = "CDX.NA.IG.42";
const INDEX_HAZARD_ID: &str = "CDX.NA.IG.42-HAZ";
const RATE: f64 = 0.04;

fn discount(base: Date) -> DiscountCurve {
    DiscountCurve::builder("USD-OIS")
        .base_date(base)
        .day_count(DayCount::Act365F)
        .knots([
            (0.0_f64, 1.0_f64),
            (
                1.0,
                finstack_quant_core::cashflow::flat_discount_factor(RATE, 1.0)
                    .expect("valid continuous zero quote"),
            ),
            (
                5.0,
                finstack_quant_core::cashflow::flat_discount_factor(RATE, 5.0)
                    .expect("valid continuous zero quote"),
            ),
            (
                10.0,
                finstack_quant_core::cashflow::flat_discount_factor(RATE, 10.0)
                    .expect("valid continuous zero quote"),
            ),
        ])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve")
}

fn index_hazard(base: Date, spread_bp: f64) -> HazardCurve {
    calibrated_hazard_curve(
        &discount(base),
        base,
        INDEX_HAZARD_ID,
        INDEX_ID,
        0.4,
        CdsConventionKey {
            currency: Currency::USD,
            doc_clause: CdsDocClause::IsdaNa,
        },
        &[
            (1, spread_bp),
            (3, spread_bp),
            (5, spread_bp),
            (7, spread_bp),
        ],
    )
    .expect("index hazard calibration")
}

fn market(base: Date, hazard: HazardCurve, detachment_correlation: f64) -> MarketContext {
    let base_correlation = BaseCorrelationCurve::builder("CDX.NA.IG.42_5Y")
        .knots(vec![
            (3.0, 0.25),
            (7.0, detachment_correlation),
            (10.0, 0.35),
            (15.0, 0.40),
            (30.0, 0.50),
        ])
        .build()
        .expect("base correlation");
    let index = CreditIndexData::builder()
        .numeric_tranche(
            42,
            1,
            date!(2029 - 12 - 20),
            base,
            finstack_quant_models::correlation::CopulaSpec::Gaussian
                .fingerprint()
                .expect("Gaussian copula fingerprint"),
        )
        .homogeneous(125, 0.40)
        .index_credit_curve(Arc::new(hazard.clone()))
        .base_correlation_curve(Arc::new(base_correlation))
        .build()
        .expect("credit index");
    MarketContext::new()
        .insert(discount(base))
        .and_then(|m| m.insert(hazard))
        .and_then(|m| m.insert(Arc::clone(index.base_correlation_curve())))
        .and_then(|m| m.insert_credit_index(INDEX_ID, index))
        .expect("tranche market")
}

fn tranche() -> CdsTranche {
    let params = CdsTrancheParams::gaussian(
        INDEX_ID,
        42,
        3.0,
        7.0,
        Money::new(10_000_000.0, Currency::USD).expect("notional"),
        date!(2029 - 12 - 20),
        100.0,
    )
    .expect("tranche params");
    CdsTranche::new(
        "CDXIG42-3X7",
        &params,
        TrancheSchedule::Quarterly {
            first_accrual_day: time::macros::date!(2024 - 12 - 20),
            calendar_id: "weekends_only".into(),
        },
        TrancheTerms {
            first_covered_day: time::macros::date!(2024 - 12 - 20),
            settlement: TrancheSettlement::same_day(),
        },
        "USD-OIS",
        INDEX_ID,
        PayReceive::Receive,
    )
    .expect("standard quarterly tranche")
}

const OPEN: Date = date!(2025 - 01 - 02);
const CLOSE: Date = date!(2025 - 01 - 09);
const PV_OPEN: f64 = -1_061_909.869_348;
const PV_CLOSE: f64 = -1_119_567.225_713;
const CREDIT: f64 = -65_018.155_359;

fn run(method: AttributionMethod, date: Date, spread_bp: f64, correlation: f64) -> PnlAttribution {
    let instrument: Arc<dyn Instrument> = Arc::new(tranche());
    let opening = market(OPEN, index_hazard(OPEN, 60.0), 0.30);
    let closing = market(date, index_hazard(date, spread_bp), correlation);
    let config = FinstackConfig::default();
    let request = AttributionRequest::new(&instrument, &opening, &closing, OPEN, date, &config);
    let pnl = attribute_pnl(&method, &request).unwrap_or_else(|e| panic!("{method:?}: {e}"));
    assert!(!pnl.result_invalid, "{method:?}: {:?}", pnl.meta.notes);
    pnl
}

fn check_usd(actual: Money, expected: f64, tolerance: f64) {
    assert_eq!(actual.currency(), Currency::USD);
    assert!(
        (actual.amount() - expected).abs() <= tolerance,
        "expected {expected} USD, got {}",
        actual.amount()
    );
}

fn check_endpoints(pnl: &PnlAttribution, closing: f64, total: f64) {
    check_usd(pnl.pv_t0.expect("opening PV"), PV_OPEN, 0.10);
    check_usd(pnl.pv_t1.expect("closing PV"), closing, 0.10);
    check_usd(pnl.total_pnl, total, 0.10);
}

fn assert_credit(method: AttributionMethod, expected: f64, tolerance: f64) {
    let pnl = run(method, CLOSE, 62.0, 0.30);
    check_endpoints(&pnl, PV_CLOSE, -57_657.356_365);
    check_usd(pnl.credit_curves_pnl, expected, tolerance);
    check_usd(pnl.correlations_pnl, 0.0, 1e-6);
}

#[test]
fn parallel_attributes_tranche_index_spread_move_to_credit() {
    assert_credit(AttributionMethod::Parallel, CREDIT, 0.065);
}

#[test]
fn waterfall_attributes_tranche_index_spread_move_to_credit() {
    let pnl = run(
        AttributionMethod::Waterfall(default_waterfall_order()),
        CLOSE,
        62.0,
        0.30,
    );
    check_endpoints(&pnl, PV_CLOSE, -57_657.356_365);
    check_usd(pnl.credit_curves_pnl, CREDIT, 0.065);
    check_usd(pnl.residual, 0.0, 0.065);
}

#[test]
fn taylor_attributes_tranche_index_spread_move_to_credit() {
    // January 9 key rates in USD/bp: 186.137894, 204.025259, -32907.205663, 0.
    assert_credit(
        AttributionMethod::Taylor(TaylorAttributionConfig::default()),
        -65_010.386_110,
        0.50,
    );
}

#[test]
fn metrics_based_attributes_tranche_index_spread_move_to_credit() {
    // January 2 key rates in USD/bp: 189.473236, 201.810072, -33025.462433, 0.
    assert_credit(AttributionMethod::MetricsBased, -65_244.580_110, 0.50);
}

#[test]
fn parallel_default_cross_pairs_include_credit_correlations() {
    // January 9 at 62 bp and 31% detachment. Isolated closing-market
    // effects overlap by the interaction recorded in the four-price ledger.
    let pnl = run(AttributionMethod::Parallel, CLOSE, 62.0, 0.31);
    check_endpoints(&pnl, -1_062_189.987_434, -280.118_085);
    check_usd(pnl.credit_curves_pnl, -63_159.340_842, 0.06);
    check_usd(pnl.correlations_pnl, 57_377.238_279, 0.06);
    check_usd(pnl.cross_factor_pnl, -1_858.814_518, 0.10);
    let detail = pnl
        .cross_factor_detail
        .expect("credit and correlation interaction");
    check_usd(detail.by_pair["Credit×Correlations"], -1_858.814_518, 0.10);
    check_usd(pnl.residual, 0.0, 1e-6);
}

#[test]
fn taylor_buckets_correlation_move_into_correlations_pnl() {
    // A same-day 30% to 31% change isolates the 7% detachment quote.
    let pnl = run(
        AttributionMethod::Taylor(TaylorAttributionConfig::default()),
        OPEN,
        60.0,
        0.31,
    );
    check_endpoints(&pnl, -1_006_191.666_314, 55_718.203_034);
    check_usd(pnl.correlations_pnl, 55_718.203_034, 0.06);
    check_usd(pnl.credit_curves_pnl, 0.0, 1e-6);
    check_usd(pnl.residual, 0.0, 1e-6);
}

/// No supplied metric measures base correlation. The metrics-based method
/// keeps the whole move in residual, says so and does not call it explained.
#[test]
fn metrics_based_flags_a_correlation_move() {
    let instrument: Arc<dyn Instrument> = Arc::new(tranche());
    let opening = market(OPEN, index_hazard(OPEN, 60.0), 0.30);
    let closing = market(OPEN, index_hazard(OPEN, 60.0), 0.31);
    let config = FinstackConfig::default();
    let strict = AttributionRequest::new(&instrument, &opening, &closing, OPEN, OPEN, &config);
    assert!(attribute_pnl(&AttributionMethod::MetricsBased, &strict).is_err());
    let pnl = attribute_pnl(
        &AttributionMethod::MetricsBased,
        &AttributionRequest {
            strict_validation: false,
            ..strict
        },
    )
    .expect("a diagnostic run completes");
    assert!(pnl.result_invalid);
    assert!(
        pnl.meta.notes.iter().any(|note| note.starts_with(&format!(
            "Base correlation of credit index '{INDEX_ID}' moved"
        ))),
        "{:?}",
        pnl.meta.notes
    );
    check_endpoints(&pnl, -1_006_191.666_314, 55_718.203_034);
    check_usd(pnl.residual, 55_718.203_034, 0.10);
}

/// A credit index first quoted at T₁ references a hazard curve the opening
/// market lacks. Restoring the opening hazard family used to remove that
/// curve and fail on the index's dangling reference; the member exists only at
/// T₁, so it keeps its closing state.
#[test]
fn hazard_restore_keeps_a_member_a_closing_credit_index_references() {
    use finstack_quant_attribution::{MarketRestoreFlags, MarketSnapshot};
    let opening = MarketContext::new()
        .insert(discount(date!(2026 - 01 - 15)))
        .expect("opening market");
    let closing = market(
        date!(2026 - 02 - 13),
        index_hazard(date!(2026 - 02 - 13), 62.0),
        0.30,
    );
    let snapshot = MarketSnapshot::extract(&opening, MarketRestoreFlags::HAZARD);
    let restored = MarketSnapshot::restore_market(&closing, &snapshot, MarketRestoreFlags::HAZARD)
        .expect("an index member that exists only at T1 keeps its closing state");
    assert!(restored.get_hazard(INDEX_HAZARD_ID).is_ok());
    assert!(restored.get_credit_index(INDEX_ID).is_ok());
}
