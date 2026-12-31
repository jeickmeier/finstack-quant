//! Unit tests for the CDS pricing engine.

#![allow(clippy::expect_used, clippy::panic)]

use super::conventions::{date_from_hazard_time, haz_t, settlement_date, sp_cond_to};
use super::*;
use crate::cds::CreditDefaultSwap;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DateExt, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
use finstack_quant_core::math::units::ONE_BASIS_POINT;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::PayReceive;
use finstack_quant_valuations_core::market::conventions::CdsValuationConvention;
use finstack_quant_valuations_core::market::conventions::ids::CdsDocClause;
use rust_decimal::Decimal;
use time::macros::date;

fn create_test_cds(
    id: impl Into<String>,
    start_date: Date,
    end_date: Date,
    spread_bp: f64,
    recovery_rate: f64,
) -> CreditDefaultSwap {
    CreditDefaultSwap::from_convention(
        finstack_quant_valuations_core::market::conventions::CdsConvention::IsdaNa,
        Decimal::try_from(spread_bp).expect("valid spread_bp"),
        crate::cds::CdsTradeParams {
            id: finstack_quant_core::types::InstrumentId::new(id),
            notional: Money::from((10000000_i64, Currency::USD)),
            side: PayReceive::Pay,
            include_valuation_date_cashflows: false,
            start: start_date,
            end: end_date,
            recovery_rate,
            discount_curve_id: finstack_quant_core::types::CurveId::new("USD-OIS"),
            credit_curve_id: finstack_quant_core::types::CurveId::new("TEST-CREDIT"),
        },
    )
    .expect("test CDS creation should succeed")
}

fn create_test_curves() -> (DiscountCurve, HazardCurve) {
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(Date::from_calendar_date(2025, time::Month::January, 1).expect("valid date"))
        .knots(vec![(0.0, 1.0), (1.0, 0.95), (5.0, 0.80), (10.0, 0.65)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("should succeed");

    let credit = HazardCurve::builder("TEST-CREDIT")
        .base_date(Date::from_calendar_date(2025, time::Month::January, 1).expect("valid date"))
        .recovery_rate(0.40)
        .knots(vec![(1.0, 0.02), (3.0, 0.03), (5.0, 0.04), (10.0, 0.05)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .build()
        .expect("should succeed");

    (disc, credit)
}

#[test]
fn test_enhanced_protection_leg() {
    let (disc, credit) = create_test_curves();
    let as_of = Date::from_calendar_date(2025, time::Month::January, 1).expect("valid date");
    let cds = create_test_cds(
        "TEST-CDS",
        as_of,
        as_of.add_months(60).expect("valid fixture date"),
        100.0,
        0.40,
    );
    let protection_pv = pv_protection_leg(&cds, &disc, &credit, as_of).expect("should succeed");
    assert!(protection_pv.amount() > 0.0);
}

#[test]
fn test_accrual_on_default() {
    let (disc, credit) = create_test_curves();
    let as_of = Date::from_calendar_date(2025, time::Month::January, 1).expect("valid date");
    let cds = create_test_cds(
        "TEST-CDS",
        as_of,
        as_of.add_months(60).expect("valid fixture date"),
        100.0,
        0.40,
    );
    let pv_with =
        premium_leg_annuity(&cds, &disc, &credit, as_of, 0.01, true).expect("should succeed");
    let pv_without =
        premium_leg_annuity(&cds, &disc, &credit, as_of, 0.01, false).expect("should succeed");
    assert!(pv_with > pv_without);
}

#[test]
fn premium_leg_scales_linearly_with_notional_when_accrual_on_default_enabled() {
    let (disc, credit) = create_test_curves();
    let as_of = Date::from_calendar_date(2025, time::Month::February, 15).expect("valid date");

    let mut cds_unit = create_test_cds(
        "TEST-CDS-UNIT",
        date!(2024 - 12 - 20),
        date!(2028 - 03 - 20),
        100.0,
        0.40,
    );
    cds_unit.notional = Money::from((1_i64, Currency::USD));

    let mut cds_large = cds_unit.clone();
    cds_large.id = finstack_quant_core::types::InstrumentId::new("TEST-CDS-LARGE");
    cds_large.notional = Money::from((1000000_i64, Currency::USD));

    let pv_unit =
        pv_premium_leg_raw(&cds_unit, &disc, &credit, as_of).expect("unit notional premium leg");
    let pv_large =
        pv_premium_leg_raw(&cds_large, &disc, &credit, as_of).expect("large notional premium leg");

    // Independent 44-digit Decimal reference from the Hagan-West
    // cumulative log discounts at each day and the exact default accrual
    // integral between them. Quarterly ACT/360, QuantLib 1.43
    // UnitedStates::FederalReserve dates, half-day bias. Allow USD 1e-14 per dollar for daily roundoff.
    assert!(
        (pv_unit - 0.029_522_396_790_165_658).abs() < 1e-14,
        "unit {pv_unit}"
    );
    assert!(
        (pv_large - 29_522.396_790_165_658).abs() < 1e-8,
        "large {pv_large}"
    );
}

#[test]
fn test_par_spread_calculation() {
    let (disc, credit) = create_test_curves();
    let as_of = Date::from_calendar_date(2025, time::Month::January, 1).expect("valid date");
    let cds = create_test_cds(
        "TEST-CDS",
        as_of,
        as_of.add_months(60).expect("valid fixture date"),
        0.0,
        0.40,
    );
    let par_spread_val = par_spread(&cds, &disc, &credit, as_of).expect("should succeed");
    assert!(par_spread_val > 0.0 && par_spread_val < 2000.0);
    let mut cds_at_par = cds;
    cds_at_par.premium_leg.coupon_bp = Decimal::try_from(par_spread_val).expect("valid par_spread");
    let npv = npv_full(&cds_at_par, &disc, &credit, as_of).expect("should succeed");
    // A CDS at par spread should have near-zero NPV. Tolerance of $5000
    // (~5bp on $10M) accounts for accrual-on-default and discrete quarterly
    // premium schedule vs. continuous protection leg.
    assert!(
        npv.abs() < 5000.0,
        "CDS at par spread should have near-zero NPV, got {npv}"
    );
}

#[test]
fn seasoned_clean_par_spread_zeroes_npv_and_pv01_excludes_accrued() {
    let (disc, credit) = create_test_curves();
    let as_of = Date::from_calendar_date(2025, time::Month::January, 1).expect("valid date");
    // The November stub has already settled. The current coupon starts Dec 20.
    let start = Date::from_calendar_date(2024, time::Month::November, 20).expect("valid date");
    let mut cds = create_test_cds(
        "CDS-RPV01",
        start,
        as_of.add_months(60).expect("valid fixture date"),
        100.0,
        0.40,
    );
    cds.valuation_convention = CdsValuationConvention::BloombergCdswClean;
    let par_spread_val = par_spread(&cds, &disc, &credit, as_of).expect("par spread");
    let risky_pv01_val = risky_pv01(&cds, &disc, &credit, as_of).expect("risky pv01");

    let mut at_par = cds.clone();
    at_par.premium_leg.coupon_bp = Decimal::try_from(par_spread_val).expect("valid coupon");
    let clean_npv = npv_full(&at_par, &disc, &credit, as_of).expect("clean NPV");
    assert!(
        clean_npv.abs() < 1e-6,
        "seasoned clean NPV at par {clean_npv}"
    );

    // Independent 44-digit Decimal integration on the Hagan-West curve
    // and QuantLib 1.43 UnitedStates::FederalReserve dates. The clean PV01 includes
    // half-day default accrual and a 13-day rebate settling Jan 6.
    // Scheduled PV01 uses only scheduled coupons on unadjusted rolls.
    // Allow USD 1e-6 in price and USD 1e-9 per bp for daily roundoff.
    let price = npv_full(&cds, &disc, &credit, as_of).expect("seasoned NPV");
    assert!(
        (price - 362_184.718_805_898_6).abs() < 1e-6,
        "price {price}"
    );
    assert!(
        (risky_pv01_val - 4_213.026_061_388_004).abs() < 1e-9,
        "clean PV01 {risky_pv01_val}"
    );
    cds.valuation_convention = CdsValuationConvention::IsdaDirty;
    let scheduled = scheduled_pv01(&cds, &disc, &credit, as_of).expect("scheduled coupons");
    assert!(
        (scheduled - 4_229.828_742_594_729).abs() < 1e-9,
        "scheduled PV01 {scheduled}"
    );
}

#[test]
fn test_settlement_delay_reduces_protection_pv() {
    let (disc, credit) = create_test_curves();
    let as_of = Date::from_calendar_date(2025, time::Month::January, 1).expect("valid date");
    let mut cds0 = create_test_cds(
        "CDS-0D",
        as_of,
        as_of.add_months(60).expect("valid fixture date"),
        100.0,
        0.40,
    );
    let mut cds20 = cds0.clone();
    cds0.protection_leg.settlement_delay = 0;
    cds20.protection_leg.settlement_delay = 20;
    let pv0 = pv_protection_leg(&cds0, &disc, &credit, as_of)
        .expect("should succeed")
        .amount();
    let pv20 = pv_protection_leg(&cds20, &disc, &credit, as_of)
        .expect("should succeed")
        .amount();
    assert!(pv20 < pv0);

    // Offline 44-digit Decimal integration with Hagan-West log discounts
    // and QuantLib 1.43 UnitedStates::FederalReserve for USNY. A Saturday
    // holiday leaves the preceding Friday open (e.g. July 3, 2026).
    // Both opening-day rebates pay on Monday Jan 6. Only default-contingent
    // payments move by 20 business days from each default date.
    // USD 1e-8 covers floating-point accumulation over 1,826 days.
    for (cds, protection, expected_protection, expected) in [
        (&cds0, pv0, 783_487.324_944_699, 362_150.278_430_852_4),
        (&cds20, pv20, 780_705.627_360_463_8, 359_374.468_925_585_1),
    ] {
        assert!(
            (protection - expected_protection).abs() < 1e-8,
            "protection {protection}"
        );
        let pv = npv_full(cds, &disc, &credit, as_of).expect("clean NPV");
        assert!((pv - expected).abs() < 1e-8, "clean NPV {pv}");
    }
}

#[test]
fn test_par_spread_full_premium_option_runs() {
    let (disc, credit) = create_test_curves();
    let as_of = Date::from_calendar_date(2025, time::Month::January, 1).expect("valid date");
    let cds = create_test_cds(
        "CDS-PAR",
        as_of,
        as_of.add_months(60).expect("valid fixture date"),
        0.0,
        0.40,
    );
    let mut full_premium_cds = cds.clone();
    full_premium_cds.valuation_convention = CdsValuationConvention::BloombergCdswCleanFullPremium;
    let s1 = par_spread(&cds, &disc, &credit, as_of).expect("should succeed");
    let s2 = par_spread(&full_premium_cds, &disc, &credit, as_of).expect("should succeed");
    assert!(s1.is_finite() && s2.is_finite());
}

#[test]
fn cdsw_full_premium_zero_upfront_coupon_reprices_clean_contract() {
    let (disc, hazard) = create_test_curves();
    let as_of = time::macros::date!(2025 - 02 - 17);
    let mut cds = create_test_cds(
        "SEASONED",
        time::macros::date!(2024 - 12 - 20),
        time::macros::date!(2030 - 12 - 20),
        100.0,
        0.4,
    );
    cds.valuation_convention = CdsValuationConvention::BloombergCdswCleanFullPremium;
    let displayed = par_spread(&cds, &disc, &hazard, as_of).expect("display spread");
    let spread =
        super::zero_upfront_spread(&cds, &disc, &hazard, as_of).expect("zero upfront coupon");
    assert!((displayed - spread).abs() > 0.01);
    cds.premium_leg.coupon_bp = Decimal::try_from(spread).expect("spread");
    let pv = npv_full(&cds, &disc, &hazard, as_of).expect("clean cashflows");
    assert!(
        pv.abs() / cds.notional.amount() < 1e-9,
        "PV {pv} at {spread} bp"
    );
}

// ─── Restructuring clause / doc_clause tests ───────────────────────

#[test]
fn test_xr14_regression_matches_baseline() {
    // Xr14 (no restructuring) should produce the same output as a CDS without
    // any explicit doc_clause, since the default convention (IsdaNa) maps to Xr14.
    let (disc, credit) = create_test_curves();
    let as_of = Date::from_calendar_date(2025, time::Month::January, 1).expect("valid date");

    let cds_baseline = create_test_cds(
        "CDS-BASELINE",
        as_of,
        as_of.add_months(60).expect("valid fixture date"),
        100.0,
        0.40,
    );

    let mut cds_xr14 = create_test_cds(
        "CDS-XR14",
        as_of,
        as_of.add_months(60).expect("valid fixture date"),
        100.0,
        0.40,
    );
    cds_xr14.doc_clause = Some(CdsDocClause::Xr14);

    let pv_baseline =
        pv_protection_leg_raw(&cds_baseline, &disc, &credit, as_of).expect("should succeed");
    let pv_xr14 = pv_protection_leg_raw(&cds_xr14, &disc, &credit, as_of).expect("should succeed");

    // Both should be identical since IsdaNa convention defaults to Xr14
    assert!(
        (pv_baseline - pv_xr14).abs() < 1e-10,
        "Xr14 should match baseline (IsdaNa default). Baseline={}, Xr14={}",
        pv_baseline,
        pv_xr14,
    );
}

#[test]
fn test_doc_clause_does_not_affect_protection_pv() {
    // The pricer no longer carries a restructuring-uplift heuristic; protection
    // PV is identical for all clauses on the same hazard curve. (A future
    // calibrated restructuring-hazard model would split the hazard curve, not
    // multiply by a per-clause scalar.)
    let (disc, credit) = create_test_curves();
    let as_of = Date::from_calendar_date(2025, time::Month::January, 1).expect("valid date");

    let clauses = [
        CdsDocClause::Xr14,
        CdsDocClause::Mr14,
        CdsDocClause::Mm14,
        CdsDocClause::Cr14,
    ];

    let mut pvs = Vec::new();
    for clause in &clauses {
        let mut cds = create_test_cds(
            "CDS-TEST",
            as_of,
            as_of.add_months(60).expect("valid fixture date"),
            100.0,
            0.40,
        );
        cds.doc_clause = Some(*clause);
        pvs.push(pv_protection_leg_raw(&cds, &disc, &credit, as_of).expect("should succeed"));
    }

    for pv in &pvs[1..] {
        assert!((pv - pvs[0]).abs() < 1e-10);
    }
}

#[test]
fn test_doc_clause_effective_defaults() {
    let as_of = Date::from_calendar_date(2025, time::Month::January, 1).expect("valid date");

    // No explicit doc_clause with IsdaNa convention -> Xr14
    let cds_na = create_test_cds(
        "CDS-NA",
        as_of,
        as_of.add_months(60).expect("valid fixture date"),
        100.0,
        0.40,
    );
    assert_eq!(cds_na.doc_clause_effective(), CdsDocClause::Xr14);

    // Explicit Cr14 should override convention default
    let mut cds_cr14 = create_test_cds(
        "CDS-CR14",
        as_of,
        as_of.add_months(60).expect("valid fixture date"),
        100.0,
        0.40,
    );
    cds_cr14.doc_clause = Some(CdsDocClause::Cr14);
    assert_eq!(cds_cr14.doc_clause_effective(), CdsDocClause::Cr14);

    // Meta-clause IsdaEu should resolve to Mm14
    let mut cds_eu = create_test_cds(
        "CDS-EU",
        as_of,
        as_of.add_months(60).expect("valid fixture date"),
        100.0,
        0.40,
    );
    cds_eu.doc_clause = Some(CdsDocClause::IsdaEu);
    assert_eq!(cds_eu.doc_clause_effective(), CdsDocClause::Mm14);
}

#[test]
fn test_doc_clause_serde_roundtrip() {
    let as_of = Date::from_calendar_date(2025, time::Month::January, 1).expect("valid date");

    // With doc_clause set
    let mut cds_with = create_test_cds(
        "CDS-SERDE",
        as_of,
        as_of.add_months(60).expect("valid fixture date"),
        100.0,
        0.40,
    );
    cds_with.doc_clause = Some(CdsDocClause::Cr14);
    let json = serde_json::to_string(&cds_with).expect("serialize should succeed");
    assert!(
        json.contains("doc_clause"),
        "JSON should contain doc_clause field"
    );
    let deser: CreditDefaultSwap = serde_json::from_str(&json).expect("deserialize should succeed");
    assert_eq!(deser.doc_clause, Some(CdsDocClause::Cr14));

    // Without doc_clause (None) - should not appear in JSON (skip_serializing_if)
    let cds_without = create_test_cds(
        "CDS-SERDE-NONE",
        as_of,
        as_of.add_months(60).expect("valid fixture date"),
        100.0,
        0.40,
    );
    let json_without = serde_json::to_string(&cds_without).expect("serialize should succeed");
    assert!(
        !json_without.contains("doc_clause"),
        "JSON should NOT contain doc_clause when None"
    );
    let deser_without: CreditDefaultSwap =
        serde_json::from_str(&json_without).expect("deserialize should succeed");
    assert_eq!(deser_without.doc_clause, None);
}

#[test]
fn test_doc_clause_default_when_omitted() {
    // Existing construction without doc_clause should still work
    let as_of = Date::from_calendar_date(2025, time::Month::January, 1).expect("valid date");
    let cds = create_test_cds(
        "CDS-COMPAT",
        as_of,
        as_of.add_months(60).expect("valid fixture date"),
        100.0,
        0.40,
    );
    assert_eq!(cds.doc_clause, None);

    // Builder pattern should also work without doc_clause
    let cds_built = CreditDefaultSwap::builder()
        .include_valuation_date_cashflows(false)
        .id(finstack_quant_core::types::InstrumentId::new("CDS-BUILDER"))
        .notional(Money::from((10_000_000_i64, Currency::USD)))
        .side(PayReceive::Pay)
        .convention(finstack_quant_valuations_core::market::conventions::CdsConvention::IsdaNa)
        .premium_leg(crate::PremiumLegSpec {
            date_regime: crate::CdsDateRegime::Standard,
            start: as_of,
            end: as_of.add_months(60).expect("valid fixture date"),
            frequency: finstack_quant_core::dates::Tenor::quarterly(),
            stub: finstack_quant_core::dates::StubKind::ShortFront,
            business_day_convention:
                finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
            calendar_id: Some("nyse".into()),
            day_count: finstack_quant_core::dates::DayCount::Act360,
            coupon_bp: Decimal::try_from(100.0).expect("valid"),
            discount_curve_id: finstack_quant_core::types::CurveId::new("USD-OIS"),
        })
        .protection_leg(crate::ProtectionLegSpec {
            credit_curve_id: finstack_quant_core::types::CurveId::new("TEST-CREDIT"),
            recovery_rate: 0.40,
            settlement_delay: 3,
        })
        .build()
        .expect("builder should succeed without doc_clause");
    assert_eq!(cds_built.doc_clause, None);
    assert_eq!(cds_built.doc_clause_effective(), CdsDocClause::Xr14);
}

#[test]
fn test_doc_clause_serde_deserializes_without_field() {
    // Simulate old serialized data by serializing a CDS, stripping the
    // doc_clause field from JSON, and verifying it still deserializes.
    let as_of = Date::from_calendar_date(2025, time::Month::January, 1).expect("valid date");
    let cds = create_test_cds(
        "CDS-OLD",
        as_of,
        as_of.add_months(60).expect("valid fixture date"),
        100.0,
        0.40,
    );
    let json = serde_json::to_string(&cds).expect("serialize should succeed");

    // The JSON should not contain "doc_clause" since it is None
    assert!(
        !json.contains("doc_clause"),
        "Baseline CDS JSON should not contain doc_clause"
    );

    // Deserialize and verify omitted fields use defaults
    let deser: CreditDefaultSwap =
        serde_json::from_str(&json).expect("Should deserialize old JSON without doc_clause field");
    assert_eq!(deser.doc_clause, None);
    assert_eq!(deser.doc_clause_effective(), CdsDocClause::Xr14);
}

#[test]
fn test_schedule_generation_respects_isda_flag_and_calendar_availability() {
    let start = Date::from_calendar_date(2025, time::Month::July, 1).expect("valid date");
    let end = Date::from_calendar_date(2026, time::Month::July, 1).expect("valid date");
    let cds = create_test_cds("CDS-SCHED", start, end, 100.0, 0.40);

    let payment_dates = |cds: &CreditDefaultSwap| -> Vec<Date> {
        coupon_periods(cds)
            .expect("ISDA schedule")
            .iter()
            .map(|period| period.payment_date)
            .collect()
    };
    let adjusted_schedule = payment_dates(&cds);

    let mut cds_no_calendar = cds;
    cds_no_calendar.premium_leg.calendar_id = None;
    let unadjusted_schedule = payment_dates(&cds_no_calendar);

    let sep_20 = Date::from_calendar_date(2025, time::Month::September, 20).expect("valid date");
    let sep_22 = Date::from_calendar_date(2025, time::Month::September, 22).expect("valid date");
    assert!(
        unadjusted_schedule.contains(&sep_20),
        "calendar-less ISDA schedule should keep weekend IMM dates"
    );
    assert!(
        adjusted_schedule.contains(&sep_22),
        "calendar-aware ISDA schedule should adjust weekend IMM dates"
    );
    assert!(
        !adjusted_schedule.contains(&sep_20),
        "calendar-aware ISDA schedule should not keep the unadjusted weekend date"
    );
}

#[test]
fn test_premium_leg_per_bp_matches_risky_annuity_without_accrual_on_default() {
    let (disc, credit) = create_test_curves();
    let as_of = Date::from_calendar_date(2025, time::Month::January, 1).expect("valid date");
    let cds = create_test_cds(
        "CDS-PER-BP",
        as_of,
        as_of.add_months(60).expect("valid fixture date"),
        100.0,
        0.40,
    );

    let risky_annuity_val = risky_annuity(&cds, &disc, &credit, as_of).expect("risky annuity");
    let per_bp_without_aod =
        premium_leg_annuity(&cds, &disc, &credit, as_of, ONE_BASIS_POINT, false)
            .expect("premium leg per bp");
    // Independent 44-digit Decimal coupon ledger at QuantLib 1.43
    // UnitedStates::FederalReserve dates with Hagan-West discounting and ACT/365F survival.
    // Allow 1e-14 per bp (1e-10 at unit spread) for floating-point error.
    assert!(
        (risky_annuity_val - 4.199_567_947_708_296).abs() < 1e-10,
        "annuity {risky_annuity_val}"
    );
    assert!(
        (per_bp_without_aod - 0.000_419_956_794_770_829_6).abs() < 1e-14,
        "scheduled {per_bp_without_aod}"
    );

    let per_bp_with_aod = premium_leg_annuity(&cds, &disc, &credit, as_of, ONE_BASIS_POINT, true)
        .expect("premium leg per bp with AoD");
    // Add the daily default accrual integral with the ACT/360 half-day bias.
    assert!(
        (per_bp_with_aod - 0.000_421_614_626_013_066_7).abs() < 1e-14,
        "full {per_bp_with_aod}"
    );
}

#[test]
fn dirty_par_spread_uses_the_full_premium_annuity() {
    let as_of = Date::from_calendar_date(2025, time::Month::January, 1).expect("valid date");
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots(vec![(0.0, 1.0), (1.0, 0.975), (5.0, 0.86), (10.0, 0.72)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");
    let credit = HazardCurve::builder("TEST-CREDIT")
        .base_date(as_of)
        .recovery_rate(0.40)
        .knots(vec![(0.25, 0.08), (1.0, 0.12), (3.0, 0.16), (5.0, 0.20)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .build()
        .expect("hazard curve");
    let mut cds = create_test_cds(
        "CDS-PAR-FULL",
        as_of,
        as_of.add_months(60).expect("valid fixture date"),
        100.0,
        0.40,
    );
    cds.valuation_convention = CdsValuationConvention::IsdaDirty;

    let isda_spread = par_spread(&cds, &disc, &credit, as_of).expect("ISDA par spread");
    let full = premium_leg_annuity(&cds, &disc, &credit, as_of, 1.0, true)
        .expect("full-premium denominator");
    let scheduled = risky_annuity(&cds, &disc, &credit, as_of).expect("scheduled annuity");
    assert!(full > scheduled);
    let selected = super::metrics::par_spread_denominator(&cds, &disc, &credit, as_of)
        .expect("dirty denominator");
    assert!((selected - full).abs() < 1e-10);
    cds.premium_leg.coupon_bp = Decimal::try_from(isda_spread).expect("valid par spread");
    let at_par = npv_full(&cds, &disc, &credit, as_of).expect("dirty NPV");
    assert!(at_par.abs() < 1e-8, "dirty NPV at par {at_par}");
}

#[test]
fn test_npv_full_discounts_dated_upfront() {
    use finstack_quant_valuations_core::instruments::Instrument;

    let (_, credit) = create_test_curves();
    let as_of = date!(2025 - 01 - 01);
    let disc = DiscountCurve::flat("USD-OIS", as_of, 0.05, DayCount::Act365F).expect("flat curve");
    let mut cds = create_test_cds(
        "CDS-UPFRONT",
        as_of,
        as_of.add_months(60).expect("valid fixture date"),
        100.0,
        0.40,
    );
    cds.valuation_convention = CdsValuationConvention::IsdaDirty;

    let base_npv = npv_full(&cds, &disc, &credit, as_of).expect("base npv");

    let dated_upfront_date = as_of.add_months(6).expect("valid fixture date");
    let dated_upfront_amount = 150_000.0;
    cds.upfront = Some((
        dated_upfront_date,
        Money::new(dated_upfront_amount, Currency::USD).expect("valid money fixture"),
    ));

    // Independent ACT/365F piecewise exponential integrals at 44-digit
    // Decimal precision. Each of the 25 substeps per year discounts at
    // nearest whole days. Dirty quarterly ACT/360 coupons use unadjusted
    // rolls, QuantLib 1.43 UnitedStates::FederalReserve payment dates and no default
    // accrual bias. Protection starts Jan 2. USD 150k settles July 1,
    // 181 days from valuation. USD 1e-8 permits floating-point roundoff.
    assert!(
        (base_npv - 357_674.573_366_749_5).abs() < 1e-8,
        "base {base_npv}"
    );
    let npv_with_upfront = npv_full(&cds, &disc, &credit, as_of).expect("npv with upfront");
    assert!(
        (npv_with_upfront - 211_348.022_551_891_07).abs() < 1e-8,
        "with upfront {npv_with_upfront}"
    );

    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(credit)
        .expect("insert market curve");
    let npv_via_value_raw = cds.value_raw(&market, as_of).expect("value_raw npv");
    assert!(
        (npv_via_value_raw - npv_with_upfront).abs() < 1e-12,
        "Instrument::value_raw should match the direct-curve npv_full"
    );
}

#[test]
fn test_time_and_settlement_helpers_match_curve_and_calendar_conventions() {
    let (disc, credit) = create_test_curves();
    let base_date = disc.base_date();
    let one_year = base_date.add_months(12).expect("valid fixture date");

    // Jan 1 2025 through Jan 1 2026 on ACT/365F.
    let expected_haz_t = 1.0;
    assert!(
        (haz_t(&credit, one_year).expect("haz_t") - expected_haz_t).abs() < 1e-12,
        "haz_t should respect the hazard curve day-count"
    );

    assert_eq!(
        date_from_hazard_time(&credit, -1.0).expect("finite negative time clamps"),
        credit.base_date(),
        "negative hazard times should clamp to the curve base date"
    );
    // ACT/365F maps 1.25 years to 456 whole calendar days.
    assert_eq!(
        date_from_hazard_time(&credit, 1.25).expect("valid hazard time"),
        date!(2026 - 04 - 02)
    );
    assert!(date_from_hazard_time(&credit, f64::NAN).is_err());
    assert!(date_from_hazard_time(&credit, f64::INFINITY).is_err());
    assert!(date_from_hazard_time(&credit, f64::MAX).is_err());
    // One quarter from Jan 1 is exactly Apr 1 on a 30/360 clock.
    let thirty = credit
        .to_builder_with_id("THIRTY")
        .day_count(DayCount::Thirty360)
        .build()
        .expect("30/360");
    assert_eq!(
        date_from_hazard_time(&thirty, 0.25).expect("quarter"),
        date!(2025 - 04 - 01)
    );

    let missing_cal_err = settlement_date(base_date, 3, None)
        .expect_err("positive settlement_delay without calendar must fail");
    assert!(
        missing_cal_err.to_string().contains("calendar"),
        "{missing_cal_err}"
    );
    assert_eq!(
        settlement_date(base_date, 0, None).expect("T+0 pass-through"),
        base_date
    );
    let weekends_only = finstack_quant_core::dates::calendar_by_id_strict("weekends_only")
        .expect("weekends_only calendar");
    // Wednesday 2025-01-01 + 3 weekdays = Monday 2025-01-06.
    let explicit_weekday =
        settlement_date(base_date, 3, Some(weekends_only)).expect("weekends_only settlement");
    assert_eq!(explicit_weekday, date!(2025 - 01 - 06));

    let nyse = finstack_quant_core::dates::calendar_by_id_strict("nyse").expect("nyse calendar");
    let friday =
        Date::from_calendar_date(2025, time::Month::January, 3).expect("valid Friday date");
    let monday =
        Date::from_calendar_date(2025, time::Month::January, 6).expect("valid Monday date");
    assert_eq!(
        settlement_date(friday, 1, Some(nyse)).expect("calendar settlement"),
        monday,
        "calendar-aware settlement should advance by business days"
    );
}

#[test]
fn test_survival_and_default_density_helpers_cover_boundary_cases() {
    let (disc, credit) = create_test_curves();
    let as_of = disc.base_date();
    let one_year = as_of.add_months(12).expect("valid fixture date");

    // Exponential survival over one ACT/365F year at 2% hazard.
    let expected_conditional_survival = 0.980_198_673_306_755_3;
    assert!(
        (sp_cond_to(&credit, as_of, one_year).expect("conditional survival")
            - expected_conditional_survival)
            .abs()
            < 1e-12
    );

    // A millennium of historical hazard does not affect an issuer
    // observed alive at close. One ACT/365F year at 5% is exp(-0.05).
    let late_as_of = date!(3025 - 01 - 01);
    let late =
        sp_cond_to(&credit, late_as_of, date!(3026 - 01 - 01)).expect("conditional survival");
    assert!((late - 0.951_229_424_500_714).abs() < 1e-12);
}

// ── Forward-starting CDS tests ──────────────────────────────────────

/// Helper: create a forward-starting CDS with a specified protection effective date.
fn create_forward_start_cds(
    id: impl Into<String>,
    start_date: Date,
    end_date: Date,
    spread_bp: f64,
    recovery_rate: f64,
    protection_effective_date: Option<Date>,
) -> CreditDefaultSwap {
    let mut cds = create_test_cds(id, start_date, end_date, spread_bp, recovery_rate);
    cds.protection_effective_date = protection_effective_date;
    cds.validate().expect("forward-start CDS should validate");
    cds
}

#[test]
fn test_forward_start_none_matches_spot_cds() {
    let (disc, credit) = create_test_curves();
    let as_of = Date::from_calendar_date(2025, time::Month::January, 1).expect("valid date");
    let end = as_of.add_months(60).expect("valid fixture date");

    let spot_cds = create_test_cds("CDS-SPOT", as_of, end, 100.0, 0.40);
    let fwd_none = create_forward_start_cds("CDS-FWD-NONE", as_of, end, 100.0, 0.40, None);

    let spot_prot =
        pv_protection_leg_raw(&spot_cds, &disc, &credit, as_of).expect("should succeed");
    let fwd_prot = pv_protection_leg_raw(&fwd_none, &disc, &credit, as_of).expect("should succeed");

    let spot_prem = pv_premium_leg_raw(&spot_cds, &disc, &credit, as_of).expect("should succeed");
    let fwd_prem = pv_premium_leg_raw(&fwd_none, &disc, &credit, as_of).expect("should succeed");

    assert!(
        (spot_prot - fwd_prot).abs() < 1e-10,
        "None protection_effective_date should match spot: spot={spot_prot}, fwd={fwd_prot}",
    );
    assert!(
        (spot_prem - fwd_prem).abs() < 1e-10,
        "None protection_effective_date should match spot premium: spot={spot_prem}, fwd={fwd_prem}",
    );
}

#[test]
fn test_forward_start_lower_protection_pv_same_premium_pv() {
    let (disc, credit) = create_test_curves();
    let as_of = Date::from_calendar_date(2025, time::Month::January, 1).expect("valid date");
    let end = as_of.add_months(60).expect("valid fixture date");
    let fwd_date = as_of.add_months(24).expect("valid fixture date");

    let spot_cds = create_test_cds("CDS-SPOT", as_of, end, 100.0, 0.40);
    let fwd_cds = create_forward_start_cds("CDS-FWD", as_of, end, 100.0, 0.40, Some(fwd_date));

    let spot_prot =
        pv_protection_leg_raw(&spot_cds, &disc, &credit, as_of).expect("should succeed");
    let fwd_prot = pv_protection_leg_raw(&fwd_cds, &disc, &credit, as_of).expect("should succeed");

    assert!(
        fwd_prot < spot_prot,
        "Forward-start protection PV ({fwd_prot}) should be less than spot ({spot_prot})",
    );
    assert!(
        fwd_prot > 0.0,
        "Forward-start protection PV should still be positive"
    );

    let spot_prem = pv_premium_leg_raw(&spot_cds, &disc, &credit, as_of).expect("should succeed");
    let fwd_prem = pv_premium_leg_raw(&fwd_cds, &disc, &credit, as_of).expect("should succeed");

    assert!(
        (spot_prem - fwd_prem).abs() < 1e-10,
        "Premium leg should be identical: spot={spot_prem}, fwd={fwd_prem}",
    );
}

#[test]
fn test_forward_start_protection_at_end_near_zero() {
    let (disc, credit) = create_test_curves();
    let as_of = Date::from_calendar_date(2025, time::Month::January, 1).expect("valid date");
    let end = as_of.add_months(60).expect("valid fixture date");

    let fwd_cds = create_forward_start_cds("CDS-FWD-END", as_of, end, 100.0, 0.40, Some(end));

    let prot_pv = pv_protection_leg_raw(&fwd_cds, &disc, &credit, as_of).expect("should succeed");

    assert!(
        prot_pv.abs() < 1.0,
        "Protection PV should be ~0 when effective_date = end, got {prot_pv}",
    );
}

#[test]
fn explicit_forward_start_at_next_day_maturity_has_no_protection_interval() {
    let (disc, credit) = create_test_curves();
    let as_of = date!(2025 - 03 - 19);
    let end = date!(2025 - 03 - 20);
    let cds = create_forward_start_cds(
        "FWD-END",
        date!(2024 - 12 - 20),
        end,
        100.0,
        0.40,
        Some(end),
    );
    assert_eq!(
        pv_protection_leg_raw(&cds, &disc, &credit, as_of).expect("protection"),
        0.0
    );
    let mut spot = cds;
    spot.protection_effective_date = None;
    assert!(pv_protection_leg_raw(&spot, &disc, &credit, as_of).expect("spot protection") > 0.0);
}

#[test]
fn test_forward_start_invalid_before_premium_start() {
    let as_of = Date::from_calendar_date(2025, time::Month::January, 1).expect("valid date");
    let end = as_of.add_months(60).expect("valid fixture date");
    let before_start = Date::from_calendar_date(2024, time::Month::June, 1).expect("valid date");

    let mut cds = create_test_cds("CDS-BAD", as_of, end, 100.0, 0.40);
    cds.protection_effective_date = Some(before_start);
    let result = cds.validate();
    assert!(
        result.is_err(),
        "protection_effective_date before premium start should fail"
    );
}

#[test]
fn test_forward_start_invalid_after_premium_end() {
    let as_of = Date::from_calendar_date(2025, time::Month::January, 1).expect("valid date");
    let end = as_of.add_months(60).expect("valid fixture date");
    let after_end = end.add_months(12).expect("valid fixture date");

    let mut cds = create_test_cds("CDS-BAD", as_of, end, 100.0, 0.40);
    cds.protection_effective_date = Some(after_end);
    let result = cds.validate();
    assert!(
        result.is_err(),
        "protection_effective_date after premium end should fail"
    );
}

#[test]
fn test_protection_start_helper() {
    let as_of = Date::from_calendar_date(2025, time::Month::January, 1).expect("valid date");
    let end = as_of.add_months(60).expect("valid fixture date");
    let fwd_date = as_of.add_months(24).expect("valid fixture date");

    let spot = create_test_cds("CDS-SPOT", as_of, end, 100.0, 0.40);
    assert_eq!(spot.protection_start(), as_of);

    let mut fwd = spot;
    fwd.protection_effective_date = Some(fwd_date);
    assert_eq!(fwd.protection_start(), fwd_date);
}

#[test]
fn production_cds_option_audit_premium_frequency_and_stub_are_effective() {
    use finstack_quant_core::dates::{StubKind, Tenor};
    let start = date!(2025 - 01 - 01);
    let end = date!(2026 - 04 - 01);
    let mut cds = create_test_cds("BESPOKE-SCHEDULE", start, end, 100.0, 0.4);
    cds.premium_leg.date_regime = crate::CdsDateRegime::Bespoke;
    cds.premium_leg.calendar_id = None;
    cds.premium_leg.frequency = Tenor::semi_annual();
    cds.premium_leg.stub = StubKind::ShortFront;
    let front = coupon_periods(&cds).expect("front schedule");
    let front_ends: Vec<_> = front.iter().map(|p| p.accrual_end).collect();
    assert_eq!(
        front_ends,
        vec![date!(2025 - 04 - 01), date!(2025 - 10 - 01), end]
    );
    cds.premium_leg.stub = StubKind::LongFront;
    let long = coupon_periods(&cds).expect("long front schedule");
    assert_eq!(
        long.iter().map(|p| p.accrual_end).collect::<Vec<_>>(),
        vec![date!(2025 - 10 - 01), end]
    );
}

#[test]
fn clean_quote_accrual_includes_opening_day_at_valuation_close() {
    let cds = create_test_cds(
        "IMM-ACCRUED",
        date!(2024 - 03 - 20),
        date!(2029 - 06 - 20),
        100.0,
        0.4,
    );
    let coupon_date = date!(2024 - 06 - 20);
    let next_day = date!(2024 - 06 - 21);
    // ACT/360 day fractions for June 20 and June 20–21, inclusive.
    let one_day = 0.002_777_777_777_777_778;
    let two_days = 0.005_555_555_555_555_556;
    assert_eq!(
        cds.clean_quote_accrual(date!(2024 - 06 - 19)).expect("eve"),
        0.0
    );
    assert_eq!(
        cds.clean_quote_accrual(coupon_date).expect("opening"),
        one_day
    );
    assert_eq!(
        cds.clean_quote_accrual(next_day).expect("valuation close"),
        two_days
    );
}
