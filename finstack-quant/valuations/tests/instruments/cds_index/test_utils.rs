//! Test utilities for CDS Index tests.
//!
//! Provides shared helpers for creating market data, instruments, and assertions.

pub(super) use crate::instruments::test_support::credit::schedule_reference;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, calendar_by_id_strict};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
use finstack_quant_core::money::Money;
pub use finstack_quant_test_utils::assert::{approx_eq, in_range, relative_eq};
use finstack_quant_valuations::instruments::credit_derivatives::CreditParams;
use finstack_quant_valuations::instruments::credit_derivatives::cds::IsdaCdsSchedule;
use finstack_quant_valuations::instruments::credit_derivatives::cds_index::{
    CdsIndex, CdsIndexConstituent, CdsIndexParams,
};
use finstack_quant_valuations::instruments::credit_derivatives::constants::isda::STANDARD_RECOVERY_SENIOR;
use finstack_quant_valuations::instruments::{Instrument, PayReceive};
use finstack_quant_valuations::metrics::MetricId;

pub const STANDARD_HAZARD_RATE: f64 = 0.015;

/// Check the preset's calendar through the same ISDA schedule used by the pricer.
pub(super) fn assert_spot_settlement(index: &CdsIndex, trade: Date, expected: Date) {
    let calendar =
        calendar_by_id_strict(index.premium_leg.calendar_id.as_deref().unwrap()).unwrap();
    assert_eq!(
        IsdaCdsSchedule::spot_settlement(trade, calendar).unwrap(),
        expected
    );
}

/// Create a flat discount curve for testing
pub fn flat_discount_curve(id: &str, base: Date, rate: f64) -> DiscountCurve {
    DiscountCurve::flat(id, base, rate, DayCount::Act360).unwrap()
}

/// Create a flat hazard curve for testing
pub fn flat_hazard_curve(id: &str, base: Date, recovery: f64, hazard_rate: f64) -> HazardCurve {
    HazardCurve::flat(id, base, hazard_rate, recovery, DayCount::Act365F).unwrap()
}

/// Create a standard market context for testing
pub fn standard_market_context(base: Date) -> MarketContext {
    let disc = flat_discount_curve("USD-OIS", base, 0.03);
    let hz = flat_hazard_curve(
        "HZ-INDEX",
        base,
        STANDARD_RECOVERY_SENIOR,
        STANDARD_HAZARD_RATE,
    );

    MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(hz)
        .expect("insert market curve")
}

/// Create a standard single-curve market with replayable CDS par quotes.
pub fn replayable_standard_market_context(base: Date) -> MarketContext {
    let source = MarketContext::new()
        .insert(flat_discount_curve("USD-OIS", base, 0.03))
        .expect("insert market curve");
    let hazard = crate::instruments::test_support::credit::calibrated_hazard_curve(
        &source, base, "HZ-INDEX", "INDEX", "USD-OIS",
    )
    .expect("index hazard calibration should succeed");
    source.insert(hazard).expect("insert market curve")
}

/// Create a market context with multiple constituents
pub fn multi_constituent_market_context(base: Date, num_constituents: usize) -> MarketContext {
    let disc = flat_discount_curve("USD-OIS", base, 0.03);
    let mut ctx = MarketContext::new()
        .insert(disc)
        .expect("insert market curve");

    for i in 0..num_constituents {
        let hz_id = format!("HZ{}", i + 1);
        let hz = flat_hazard_curve(&hz_id, base, STANDARD_RECOVERY_SENIOR, STANDARD_HAZARD_RATE);
        ctx = ctx.insert(hz).expect("insert market curve");
    }

    // Add index-level hazard
    let hz_index = flat_hazard_curve(
        "HZ-INDEX",
        base,
        STANDARD_RECOVERY_SENIOR,
        STANDARD_HAZARD_RATE,
    );
    ctx = ctx.insert(hz_index).expect("insert market curve");

    ctx
}

/// Create an index market whose constituent and index curves are replayable.
pub fn replayable_multi_constituent_market_context(
    base: Date,
    num_constituents: usize,
) -> MarketContext {
    let mut market = MarketContext::new()
        .insert(flat_discount_curve("USD-OIS", base, 0.03))
        .expect("insert market curve");

    for index in 1..=num_constituents {
        let hazard_id = format!("HZ{index}");
        let entity = format!("NAME{index}");
        let hazard = crate::instruments::test_support::credit::calibrated_hazard_curve(
            &market,
            base,
            hazard_id.as_str(),
            entity.as_str(),
            "USD-OIS",
        )
        .expect("constituent hazard calibration should succeed");
        market = market.insert(hazard).expect("insert market curve");
    }

    let index_hazard = crate::instruments::test_support::credit::calibrated_hazard_curve(
        &market, base, "HZ-INDEX", "INDEX", "USD-OIS",
    )
    .expect("index hazard calibration should succeed");
    market.insert(index_hazard).expect("insert market curve")
}

/// Create standard CDX IG preset.
pub fn standard_cdx_params() -> CdsIndexParams {
    CdsIndexParams::cdx_na_ig(42, 1, 100.0)
}

/// Create equal-weight constituents (active, not defaulted).
pub fn equal_weight_constituents(count: usize) -> Vec<CdsIndexConstituent> {
    (0..count)
        .map(|i| {
            CdsIndexConstituent::active(
                CreditParams::new(format!("NAME{}", i + 1), 0.40, format!("HZ{}", i + 1)),
                1.0 / count as f64,
            )
        })
        .collect()
}

/// Create a standard single-curve index
pub fn standard_single_curve_index(id: &str, start: Date, end: Date, notional: f64) -> CdsIndex {
    CdsIndex::from_preset(
        &standard_cdx_params(),
        finstack_quant_valuations::instruments::credit_derivatives::cds::CdsTradeParams {
            id: id.into(),
            notional: Money::new(notional, Currency::USD).expect("valid money fixture"),
            side: PayReceive::Pay,
            include_valuation_date_cashflows: false,
            start,
            end,
            recovery_rate: STANDARD_RECOVERY_SENIOR,
            discount_curve_id: finstack_quant_core::types::CurveId::new("USD-OIS"),
            credit_curve_id: finstack_quant_core::types::CurveId::new("HZ-INDEX"),
        },
    )
    .expect("valid test parameters")
}

/// Create a standard constituents-based index
pub fn standard_constituents_index(
    id: &str,
    start: Date,
    end: Date,
    notional: f64,
    num_constituents: usize,
) -> CdsIndex {
    CdsIndex::from_preset(
        &standard_cdx_params(),
        finstack_quant_valuations::instruments::credit_derivatives::cds::CdsTradeParams {
            id: id.into(),
            notional: Money::new(notional, Currency::USD).expect("valid money fixture"),
            side: PayReceive::Pay,
            include_valuation_date_cashflows: false,
            start,
            end,
            recovery_rate: STANDARD_RECOVERY_SENIOR,
            discount_curve_id: finstack_quant_core::types::CurveId::new("USD-OIS"),
            credit_curve_id: finstack_quant_core::types::CurveId::new("HZ-INDEX"),
        },
    )
    .expect("valid test parameters")
    .with_constituents(equal_weight_constituents(num_constituents))
}

/// Price a single metric and check the public string keys used for spread sensitivities.
pub(super) fn metric_value(
    index: &CdsIndex,
    market: &MarketContext,
    as_of: Date,
    metric: MetricId,
) -> f64 {
    let result = index
        .price_with_metrics(
            market,
            as_of,
            std::slice::from_ref(&metric),
            crate::instruments::test_support::credit::pricing_options(),
        )
        .expect("metric should compute");
    let value = result.measures[&metric];
    if metric == MetricId::RiskyPv01 {
        assert_eq!(result.measures.get("risky_pv01"), Some(&value));
    } else if metric == MetricId::Cs01 {
        assert_eq!(result.measures.get("cs01"), Some(&value));
    }
    value
}

/// Analytical par spread for a flat hazard rate and constant recovery (bp)
pub fn flat_hazard_par_spread_bp(hazard_rate: f64, recovery: f64) -> f64 {
    hazard_rate * (1.0 - recovery) * 10000.0
}

/// Assert money values are approximately equal (within tolerance)
pub fn assert_money_approx_eq(actual: Money, expected: Money, tolerance: f64, message: &str) {
    assert_eq!(actual.currency(), expected.currency());
    let diff = (actual.amount() - expected.amount()).abs();
    assert!(
        diff <= tolerance,
        "{}: expected {}, got {} (diff: {})",
        message,
        expected.amount(),
        actual.amount(),
        diff
    );
}

/// Assert metric scales linearly with notional
pub fn assert_linear_scaling(
    value1: f64,
    notional1: f64,
    value2: f64,
    notional2: f64,
    metric_name: &str,
    tolerance: f64,
) {
    let expected_ratio = notional2 / notional1;
    let actual_ratio = value2 / value1;
    let ratio_diff = (actual_ratio - expected_ratio).abs();

    assert!(
        ratio_diff < tolerance,
        "{} should scale linearly with notional: {:.0}→{:.0} expected ratio {:.2}, got {:.2}",
        metric_name,
        value1,
        value2,
        expected_ratio,
        actual_ratio
    );
}
