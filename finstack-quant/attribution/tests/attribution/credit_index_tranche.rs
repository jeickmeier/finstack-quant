//! CDS tranche credit attribution (audit 2026-12-06, B1).
//!
//! A tranche declares its credit through `credit_index_ids`, not
//! `curves.credit_curves`. Before the fix every method left the index-spread
//! move in the residual. The fixture moves ONLY the index hazard curve (rates
//! and base correlation are flat across the window, 60bp → 62bp), so the hand
//! credit P&L is the reprice `V(T1 market) − V(T1 market with the T0 index
//! hazard conditioned to T1)`, both at T1.

use crate::attribution::attribution_support::calibrated_hazard_curve;
use finstack_quant_attribution::{
    AttributionMethod, AttributionRequest, PnlAttribution, TaylorAttributionConfig, attribute_pnl,
    default_waterfall_order,
};
use finstack_quant_cashflows::builder::ScheduleParams;
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{
    BaseCorrelationCurve, CreditIndexData, DiscountCurve, HazardCurve,
};
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::Money;
use finstack_quant_valuations::instruments::credit_derivatives::CdsDateRegime;
use finstack_quant_valuations::instruments::credit_derivatives::cds_tranche::{
    CdsTranche, CdsTrancheParams,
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
            (1.0, (-RATE).exp()),
            (5.0, (-RATE * 5.0).exp()),
            (10.0, (-RATE * 10.0).exp()),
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

fn market(base: Date, hazard: HazardCurve) -> MarketContext {
    let base_correlation = BaseCorrelationCurve::builder("CDX.NA.IG.42_5Y")
        .knots(vec![
            (3.0, 0.25),
            (7.0, 0.30),
            (10.0, 0.35),
            (15.0, 0.40),
            (30.0, 0.50),
        ])
        .build()
        .expect("base correlation");
    let index = CreditIndexData::builder()
        .num_constituents(125)
        .recovery_rate(0.40)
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
    let mut tranche = CdsTranche::new(
        "CDXIG42-3X7",
        &params,
        &ScheduleParams::quarterly_act360(),
        CdsDateRegime::Bespoke,
        "USD-OIS",
        INDEX_ID,
        PayReceive::Receive,
    )
    .expect("tranche");
    tranche.date_regime = CdsDateRegime::Standard;
    tranche.stub = finstack_quant_core::dates::StubKind::ShortBack;
    tranche
}

struct Fixture {
    instrument: Arc<dyn Instrument>,
    market_t0: MarketContext,
    market_t1: MarketContext,
    as_of_t0: Date,
    as_of_t1: Date,
    /// `V(T1 market) − V(T1 market with the T0 index hazard)` at T1.
    hand_credit: f64,
}

fn fixture() -> Fixture {
    let as_of_t0 = date!(2025 - 01 - 02);
    let as_of_t1 = date!(2025 - 01 - 09);
    let hazard_t0 = index_hazard(as_of_t0, 60.0);
    let hazard_t1 = index_hazard(as_of_t1, 62.0);
    let market_t0 = market(as_of_t0, hazard_t0);
    let market_t1 = market(as_of_t1, hazard_t1);
    // Only the index hazard differs: the T1 market with the T0 index curve,
    // conditioned to T1 (a tranche prices only on curves based at the
    // valuation date), re-bound into the credit index.
    let hazard_t0_at_t1 = market_t0
        .condition(as_of_t1)
        .and_then(|m| m.get_hazard(INDEX_HAZARD_ID))
        .expect("conditioned T0 hazard")
        .as_ref()
        .clone();
    let market_t1_old_credit = market(as_of_t1, hazard_t0_at_t1);
    let instrument: Arc<dyn Instrument> = Arc::new(tranche());
    let v_t1 = instrument
        .value(&market_t1, as_of_t1)
        .expect("V(T1)")
        .amount();
    let v_t1_old_credit = instrument
        .value(&market_t1_old_credit, as_of_t1)
        .expect("V(T1, T0 credit)")
        .amount();
    let hand_credit = v_t1 - v_t1_old_credit;
    // Selling protection loses when spreads widen; even 2bp on a 3-7% tranche
    // is a material move.
    assert!(
        hand_credit < -10_000.0,
        "fixture must move the tranche materially, got {hand_credit}"
    );
    Fixture {
        instrument,
        market_t0,
        market_t1,
        as_of_t0,
        as_of_t1,
        hand_credit,
    }
}

fn run(fixture: &Fixture, method: &AttributionMethod) -> PnlAttribution {
    let config = FinstackConfig::default();
    let request = AttributionRequest::new(
        &fixture.instrument,
        &fixture.market_t0,
        &fixture.market_t1,
        fixture.as_of_t0,
        fixture.as_of_t1,
        &config,
    );
    attribute_pnl(method, &request).unwrap_or_else(|e| panic!("{method:?}: {e}"))
}

fn assert_credit(method: AttributionMethod, rel_tol: f64) {
    let fixture = fixture();
    let pnl = run(&fixture, &method);
    let credit = pnl.credit_curves_pnl.amount();
    assert!(
        (credit - fixture.hand_credit).abs() <= rel_tol * fixture.hand_credit.abs(),
        "{method:?}: credit {credit} vs hand {}; invalid {}; notes {:?}",
        fixture.hand_credit,
        pnl.result_invalid,
        pnl.meta.notes
    );
    assert!(!pnl.result_invalid, "{method:?}: {:?}", pnl.meta.notes);
    if matches!(method, AttributionMethod::Waterfall(_)) {
        let residual = pnl.residual.amount();
        assert!(
            residual.abs() <= 1e-6 * fixture.hand_credit.abs(),
            "waterfall residual {residual} must be ~0 when every factor is covered"
        );
    }
}

// Parallel credit IS the hand reprice; Waterfall restores credit after the
// flat rates step, so it matches to repricing precision too.
#[test]
fn parallel_attributes_tranche_index_spread_move_to_credit() {
    assert_credit(AttributionMethod::Parallel, 1e-6);
}

#[test]
fn waterfall_attributes_tranche_index_spread_move_to_credit() {
    assert_credit(
        AttributionMethod::Waterfall(default_waterfall_order()),
        1e-6,
    );
}

// First-order CS01 × 2bp against the full reprice of a 2bp move: the
// second-order term is below 2% of the first.
#[test]
fn taylor_attributes_tranche_index_spread_move_to_credit() {
    assert_credit(
        AttributionMethod::Taylor(TaylorAttributionConfig::default()),
        0.02,
    );
}

#[test]
fn metrics_based_attributes_tranche_index_spread_move_to_credit() {
    assert_credit(AttributionMethod::MetricsBased, 0.02);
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
    );
    let snapshot = MarketSnapshot::extract(&opening, MarketRestoreFlags::HAZARD);
    let restored = MarketSnapshot::restore_market(&closing, &snapshot, MarketRestoreFlags::HAZARD)
        .expect("an index member that exists only at T1 keeps its closing state");
    assert!(restored.get_hazard(INDEX_HAZARD_ID).is_ok());
    assert!(restored.get_credit_index(INDEX_ID).is_ok());
}
