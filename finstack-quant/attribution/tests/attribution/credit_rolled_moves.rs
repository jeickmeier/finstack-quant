//! Credit moves in the linear methods are measured as par spreads at the
//! opening pillar maturities, closing curve against the opening curve rolled
//! to T1 (audit 2026-12-06, Q10 and the credit half of Q1/D3).
//!
//! Tenor-quoted CDS pillars roll to new maturities on 20 March and
//! 20 September, so the opening and closing quotes can name different
//! contracts. Measuring both curves at the opening pillar dates removes the
//! need to match quotes, and measuring from the rolled opening curve makes a
//! pure roll book no credit P&L, as D3 does for rates.

use crate::attribution::attribution_support::calibrated_hazard_curve;
use finstack_quant_attribution::{
    AttributionMethod, AttributionRequest, TaylorAttributionConfig, attribute_pnl,
};
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::credit_derivatives::cds::CreditDefaultSwap;
use finstack_quant_valuations::market::conventions::ids::{CdsConventionKey, CdsDocClause};
use std::sync::Arc;
use time::macros::date;

fn discount(base: Date) -> DiscountCurve {
    DiscountCurve::builder("USD-OIS")
        .base_date(base)
        .day_count(DayCount::Act365F)
        .knots([
            (0.0_f64, 1.0_f64),
            (1.0, (-0.04_f64).exp()),
            (10.0, (-0.4_f64).exp()),
        ])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("discount")
}

fn market(base: Date, quotes: &[(u32, f64)]) -> MarketContext {
    let discount = discount(base);
    let hazard = calibrated_hazard_curve(
        &discount,
        base,
        "CORP-HAZARD",
        "CORP",
        0.4,
        CdsConventionKey {
            currency: Currency::USD,
            doc_clause: CdsDocClause::IsdaNa,
        },
        quotes,
    )
    .expect("hazard");
    MarketContext::new()
        .insert(discount)
        .and_then(|m| m.insert(hazard))
        .expect("market")
}

fn linear_methods() -> [AttributionMethod; 2] {
    [
        AttributionMethod::MetricsBased,
        AttributionMethod::Taylor(TaylorAttributionConfig::default()),
    ]
}

/// Flat quotes widen 2bp across the 20 March roll. Before the fix
/// metrics-based failed: the opening 1Y pillar had no closing quote.
#[test]
fn linear_credit_across_the_march_imm_roll_matches_parallel() {
    let as_of_t0 = date!(2026 - 03 - 10);
    let as_of_t1 = date!(2026 - 03 - 30);
    let instrument: Arc<dyn Instrument> = Arc::new(CreditDefaultSwap::example().unwrap());
    let flat = |bp| [(1, bp), (3, bp), (5, bp)];
    let market_t0 = market(as_of_t0, &flat(100.0));
    let market_t1 = market(as_of_t1, &flat(102.0));
    let config = FinstackConfig::default();
    let request = AttributionRequest::new(
        &instrument,
        &market_t0,
        &market_t1,
        as_of_t0,
        as_of_t1,
        &config,
    );
    let reference = attribute_pnl(&AttributionMethod::Parallel, &request)
        .unwrap()
        .credit_curves_pnl
        .amount();
    assert!(
        reference.abs() > 1_000.0,
        "fixture must move credit: {reference}"
    );
    for method in linear_methods() {
        let pnl = attribute_pnl(&method, &request)
            .unwrap_or_else(|e| panic!("{method:?} across the IMM roll: {e}"));
        assert!(
            (pnl.credit_curves_pnl.amount() - reference).abs() <= 0.05 * reference.abs(),
            "{method:?}: credit {} vs Parallel {reference}; notes {:?}",
            pnl.credit_curves_pnl.amount(),
            pnl.meta.notes
        );
    }
}

/// The same tenor quotes on both dates of a sloped spread curve. Across the
/// roll each quote names a contract about six months longer, so the curve in
/// calendar time moves. Matching quotes by tenor read a zero move here while
/// Parallel repriced about −22,600; the call then failed loudly.
///
/// Now both linear methods measure the same pillar moves and agree. They
/// explain only part of Parallel's reprice: the closing curve's knots sit six
/// months after the opening pillars, and a first-order expansion on the
/// opening pillars cannot see that change of shape between them (about half
/// here, for a contract maturing between the 3Y and 5Y pillars). The rest is
/// residual, as for any key-rate expansion of a curve outside its basis.
#[test]
fn linear_credit_on_a_sloped_curve_across_the_roll_is_measured() {
    let as_of_t0 = date!(2026 - 03 - 10);
    let as_of_t1 = date!(2026 - 03 - 30);
    let quotes = [(1, 60.0), (3, 90.0), (5, 120.0)];
    let instrument: Arc<dyn Instrument> = Arc::new(CreditDefaultSwap::example().unwrap());
    let market_t0 = market(as_of_t0, &quotes);
    let market_t1 = market(as_of_t1, &quotes);
    let config = FinstackConfig::default();
    let request = AttributionRequest::new(
        &instrument,
        &market_t0,
        &market_t1,
        as_of_t0,
        as_of_t1,
        &config,
    );
    let reference = attribute_pnl(&AttributionMethod::Parallel, &request)
        .unwrap()
        .credit_curves_pnl
        .amount();
    assert!(
        reference.abs() > 1_000.0,
        "fixture must move credit: {reference}"
    );
    let credit: Vec<f64> = linear_methods()
        .into_iter()
        .map(|method| {
            let pnl = attribute_pnl(&method, &request).unwrap();
            assert!(!pnl.result_invalid, "{method:?}: {:?}", pnl.meta.notes);
            pnl.credit_curves_pnl.amount()
        })
        .collect();
    for amount in &credit {
        assert!(
            amount.signum() == reference.signum() && amount.abs() > 0.4 * reference.abs(),
            "credit {amount} vs Parallel {reference}"
        );
    }
    assert!(
        (credit[0] - credit[1]).abs() <= 0.05 * credit[0].abs(),
        "metrics-based {} and Taylor {} measure the same moves",
        credit[0],
        credit[1]
    );
}

/// A closing market equal to the opening one rolled to T1 has no credit
/// move: the whole P&L is carry.
#[test]
fn linear_credit_is_zero_when_the_curve_only_rolls() {
    let as_of_t0 = date!(2026 - 01 - 15);
    let as_of_t1 = date!(2026 - 02 - 13);
    let instrument: Arc<dyn Instrument> = Arc::new(CreditDefaultSwap::example().unwrap());
    let market_t0 = market(as_of_t0, &[(1, 60.0), (3, 90.0), (5, 120.0)]);
    let market_t1 = market_t0.condition(as_of_t1).unwrap();
    let config = FinstackConfig::default();
    let request = AttributionRequest::new(
        &instrument,
        &market_t0,
        &market_t1,
        as_of_t0,
        as_of_t1,
        &config,
    );
    for method in linear_methods() {
        let pnl = attribute_pnl(&method, &request)
            .unwrap_or_else(|e| panic!("{method:?} on a rolled market: {e}"));
        assert!(
            pnl.credit_curves_pnl.amount().abs() < 1.0,
            "{method:?}: credit {} on a roll-only market; notes {:?}",
            pnl.credit_curves_pnl.amount(),
            pnl.meta.notes
        );
    }
}

/// Over three months between two CDS rolls, Taylor's CS01, measured at the
/// horizon on the requoted curve, explains a sloped-curve widening as
/// Parallel's reprice does.
#[test]
fn taylor_credit_over_three_months_matches_parallel() {
    let as_of_t0 = date!(2026 - 04 - 01);
    let as_of_t1 = date!(2026 - 07 - 01);
    let instrument: Arc<dyn Instrument> = Arc::new(CreditDefaultSwap::example().unwrap());
    let market_t0 = market(as_of_t0, &[(1, 60.0), (3, 90.0), (5, 120.0)]);
    let market_t1 = market(as_of_t1, &[(1, 70.0), (3, 100.0), (5, 130.0)]);
    let config = FinstackConfig::default();
    let request = AttributionRequest::new(
        &instrument,
        &market_t0,
        &market_t1,
        as_of_t0,
        as_of_t1,
        &config,
    );
    let reference = attribute_pnl(&AttributionMethod::Parallel, &request)
        .unwrap()
        .credit_curves_pnl
        .amount();
    let pnl = attribute_pnl(
        &AttributionMethod::Taylor(TaylorAttributionConfig::default()),
        &request,
    )
    .unwrap();
    assert!(
        (pnl.credit_curves_pnl.amount() - reference).abs() <= 0.02 * reference.abs(),
        "Taylor credit {} vs Parallel {reference}; notes {:?}",
        pnl.credit_curves_pnl.amount(),
        pnl.meta.notes
    );
}
