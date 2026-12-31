//! Price basis: every structured-credit price, quote and price-denominated
//! metric is per CURRENT face (factor-adjusted), the secondary-market
//! convention. The 2026-09-15 audit found them per ORIGINAL face, so a
//! tranche paid down to factor 0.5 printed a price near 50 and a desk quote
//! of 99.0 solved a z-spread of −1271 bp.

use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_cashflows::builder::{DefaultModelSpec, PrepaymentModelSpec, RecoveryModelSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_core::results::structured_credit::TrancheSeniority;
use finstack_quant_valuations_structured_credit::structured_credit::{
    AssetPool, DealType, PoolAsset, ScenarioGrid, StructuredCredit, Tranche, TrancheStructure,
    tranche_metrics, tranche_scenario_table,
};
use time::Month;

fn d(y: i32, m: u8, day: u8) -> Date {
    Date::from_calendar_date(y, Month::try_from(m).expect("month"), day).expect("date")
}

fn usd(amount: f64) -> Money {
    Money::new(amount, Currency::USD).expect("money")
}

fn market(as_of: Date) -> MarketContext {
    let knots: Vec<(f64, f64)> = (0..=12)
        .map(|i| {
            (
                f64::from(i),
                finstack_quant_core::math::Compounding::Continuous
                    .df_from_rate(0.05, f64::from(i))
                    .expect("continuous zero rate"),
            )
        })
        .collect();
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots(knots)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
}

/// Two-class CLO closed 2022-01-01, valued 2024-01-01. `seasoned` halves the
/// Class A balance and the pool (A has paid down to factor 0.5).
fn fixture(seasoned: bool) -> (StructuredCredit, Date) {
    let close = d(2022, 1, 1);
    let as_of = d(2024, 1, 1);
    let maturity = d(2030, 1, 1);
    let mut pool = AssetPool::new("P", DealType::Clo, Currency::USD);
    pool.assets.push(PoolAsset::fixed_rate_bond(
        "L1",
        usd(if seasoned {
            60_000_000.0
        } else {
            100_000_000.0
        }),
        0.05,
        maturity,
        DayCount::Act360,
    ));
    let mut a = Tranche::new(
        "A",
        0.0,
        80.0,
        TrancheSeniority::Senior,
        usd(80_000_000.0),
        RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(5, 2),
        },
        maturity,
    )
    .expect("tranche");
    if seasoned {
        a.current_balance = usd(40_000_000.0);
    }
    let eq = Tranche::new(
        "EQ",
        80.0,
        100.0,
        TrancheSeniority::Equity,
        usd(20_000_000.0),
        RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(0, 1),
        },
        maturity,
    )
    .expect("tranche");
    let tranches = TrancheStructure::new(vec![a, eq]).expect("structure");
    let mut deal = StructuredCredit::new_standard(
        finstack_quant_valuations_structured_credit::structured_credit::DealType::Clo,
        finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
            id: "CLO-PRICE-BASIS".into(),
            pool,
            tranches,
            closing_date: close,
            maturity,
            discount_curve_id: "USD-OIS".into(),
            calendar_id: None,
        },
    )
    .expect("valid structured-credit dates")
    .with_calendar_id("nyse");
    deal.credit_model.prepayment_spec =
        PrepaymentModelSpec::constant_cpr(0.0).expect("valid model");
    deal.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.0).expect("valid model");
    deal.credit_model.recovery_spec = RecoveryModelSpec::constant(0.4, 12).expect("valid model");
    (deal, as_of)
}

#[test]
fn seasoned_tranche_price_is_per_current_face() {
    let (deal, as_of) = fixture(true);
    let market = market(as_of);
    let metrics = tranche_metrics(&deal, "A", &market, as_of, None, &[]).expect("metrics");
    let new_issue =
        tranche_metrics(&fixture(false).0, "A", &market, as_of, None, &[]).expect("metrics");

    let seasoned_quote = metrics.clean_price_pct.expect("positive current face");
    let new_quote = new_issue.clean_price_pct.expect("positive original face");
    // Same coupon, curve and schedule: the note at factor 0.5 has half the PV
    // of the unamortized note and the SAME clean price per current face.
    // Same offline quarterly bullet schedule as the deal-level check.
    assert!(
        (metrics.pv - 40_584_502.315_461_71).abs() < 1e-6,
        "{}",
        metrics.pv
    );
    assert!(
        (new_issue.pv - 81_169_004.630_923_42).abs() < 1e-6,
        "{}",
        new_issue.pv
    );
    assert!(
        (seasoned_quote - new_quote).abs() < 1e-6,
        "price_pct must be per current face: seasoned {} vs new issue {}",
        seasoned_quote,
        new_quote
    );
    assert!(
        seasoned_quote > 95.0 && seasoned_quote < 110.0,
        "a par-coupon senior note at factor 0.5 prices near par, got {}",
        seasoned_quote
    );
    assert!(
        (metrics.factor - 0.5).abs() < 1e-12,
        "factor = current / original, got {}",
        metrics.factor
    );
    assert!(
        (new_issue.factor - 1.0).abs() < 1e-12,
        "an unamortized note has factor 1"
    );
    assert!(
        (metrics.target_price_pct.expect("positive current face") - seasoned_quote).abs() < 1e-9,
        "with no quote the target is the model price on the same basis"
    );
}

#[test]
fn desk_quote_per_current_face_solves_a_sane_spread() {
    let (deal, as_of) = fixture(true);
    let market = market(as_of);
    let quoted = tranche_metrics(&deal, "A", &market, as_of, Some(99.0), &[]).expect("metrics");
    assert!(
        (quoted.target_price_pct.expect("positive current face") - 99.0).abs() < 1e-9,
        "the quote is echoed as the target on the current-face basis"
    );
    assert!(
        quoted.z_spread_bp.abs() < 150.0,
        "a 99.0 quote on a ~101 model price must solve to a modest spread, got {} bp",
        quoted.z_spread_bp
    );
    assert!(
        quoted.z_spread_bp > 0.0,
        "a quote below the model price means a positive spread, got {} bp",
        quoted.z_spread_bp
    );
}

#[test]
fn scenario_table_price_is_per_current_face() {
    let (deal, as_of) = fixture(true);
    let market = market(as_of);
    let grid = ScenarioGrid {
        cprs: vec![0.0],
        cdrs: vec![0.0],
        severities: vec![0.6],
        recovery_lag: None,
    };
    let table = tranche_scenario_table(&deal, "A", &market, as_of, &grid).expect("table");
    let model = tranche_metrics(&deal, "A", &market, as_of, None, &[]).expect("metrics");
    let model_quote = model.clean_price_pct.expect("positive current face");
    let cell = &table.cells[0];
    // The grid cell reprices at the deal's own assumptions here, so the cell
    // quotes the model's clean settlement price on current face.
    assert!(
        (cell.price - model_quote).abs() < 1e-6,
        "scenario price {} must be the clean settlement price {}",
        cell.price,
        model_quote
    );
    assert!(model_quote > 0.0);
}

/// A note that is fully written down in the projection has no settlement
/// value: it prices at zero and carries no yield instead of failing the
/// yield solve.
#[test]
fn fully_written_down_class_prices_at_zero_without_a_yield() {
    let (mut deal, as_of) = fixture(false);
    // Everything defaults at once with a 12-month recovery lag: the equity
    // sees no cash at all.
    deal.credit_model.default_spec = DefaultModelSpec::constant_cdr(1.0).expect("valid model");
    let market = market(as_of);
    let equity = tranche_metrics(&deal, "EQ", &market, as_of, None, &[])
        .expect("an impaired note still values");
    assert_eq!(equity.pv, 0.0);
    assert_eq!(equity.clean_price_pct, Some(0.0));
    assert_eq!(equity.dirty_price_pct, Some(0.0));
    assert!(equity.ytm.is_none(), "no yield on a worthless note");
    assert_eq!(equity.z_spread_bp, 0.0);
    assert_eq!(equity.cs01, 0.0);
    let senior = tranche_metrics(&deal, "A", &market, as_of, None, &[]).expect("senior");
    assert!(senior.ytm.is_some());
}

/// A 5% fixed note paying quarterly on a 30/360 basis quoted at par yields
/// exactly 5.00%: the yield compounds at the note's own coupon frequency and
/// measures time in the note's day count, so a par note yields its coupon.
#[test]
fn par_quarterly_note_yields_its_coupon() {
    let (mut deal, as_of) = fixture(false);
    deal.tranches.tranches[0].day_count = DayCount::Thirty360;
    // Unadjusted payment dates keep every 30/360 coupon period at exactly a
    // quarter; business-day rolls would move the yield by a few tenths of a
    // basis point.
    deal.business_day_convention =
        Some(finstack_quant_core::dates::BusinessDayConvention::Unadjusted);
    deal.instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct = Some(100.0);
    let market = market(as_of);
    let senior = tranche_metrics(&deal, "A", &market, as_of, None, &[]).expect("senior");
    let ytm = senior.ytm.expect("yield");
    assert!(
        (ytm - 0.05).abs() < 1e-6,
        "a par 5% quarterly note yields 5.00%, got {ytm}"
    );
    // `clean_price` stays the MODEL price; the quote only sets the yield's target.
    assert!(senior.clean_price_pct.expect("positive current face") > 0.0);
}

#[test]
fn a_note_without_positive_face_retains_cash_without_fabricated_quotes() {
    let (mut deal, as_of) = fixture(true);
    deal.tranches.tranches[0].current_balance = usd(0.0);
    let market = market(as_of);
    let note = tranche_metrics(&deal, "A", &market, as_of, None, &[MetricId::DirtyPrice])
        .expect("the amount does not require a denominator");
    assert!(note.pv.is_finite());
    assert!(note.metrics[&MetricId::DirtyPrice].is_finite());
    assert_eq!(note.clean_price_pct, None);
    assert_eq!(note.dirty_price_pct, None);
    assert_eq!(note.target_price_pct, None);
    assert!(tranche_metrics(&deal, "A", &market, as_of, None, &[MetricId::DirtyPricePct]).is_err());
}

#[test]
fn deal_level_price_uses_current_balances() {
    let (deal, as_of) = fixture(true);
    let market = market(as_of);
    let result = deal
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::DirtyPrice, MetricId::DirtyPricePct],
            PricingOptions::default(),
        )
        .expect("deal pricing");
    assert!((result.get_measures()["dirty_price"] - result.value.amount()).abs() < 1e-6);
    let dirty = result.get_measures()["dirty_price_pct"];
    // Offline quarterly 5% Act/360 bullet on USD 60M current face,
    // including the 2023-Q4 coupon paid January 2. NYSE following dates
    // and 5% continuous Act/365F discounts. Quote per USD 100.
    let expected = 101.461_255_788_654_27;
    assert!(
        (dirty - expected).abs() < 1e-6,
        "deal-level dirty price {dirty} must be per current balances (expected {expected})"
    );
}

/// A note valued on its own payment date: the period paying on `as_of` is
/// projected, its cash belongs to the seller and is excluded from PV, so the
/// price must be quoted on the face left after that payment, not on the
/// pre-payment `current_balance`.
#[test]
fn note_valued_on_its_payment_date_is_quoted_on_post_payment_face() {
    let (mut deal, _) = fixture(true);
    deal.credit_model.prepayment_spec =
        PrepaymentModelSpec::constant_cpr(0.10).expect("valid model");
    // 2024-04-01 is a Monday and a quarterly payment date of the deal.
    let as_of = d(2024, 4, 1);
    let market = market(as_of);
    let flows = deal
        .tranche_cashflows("A", &market, as_of)
        .expect("tranche flows");
    let paid_on_as_of: f64 = flows
        .principal_flows
        .iter()
        .filter(|(date, _)| *date == as_of)
        .map(|(_, amount)| amount.amount())
        .sum();
    assert!(paid_on_as_of > 0.0, "the as_of period retires principal");
    // Identity on production outputs: the buyer's face is the current
    // balance less the principal the seller receives on `as_of`.
    let face = 40_000_000.0 - paid_on_as_of;

    let metrics = tranche_metrics(
        &deal,
        "A",
        &market,
        as_of,
        None,
        &[MetricId::DirtyPricePct, MetricId::CleanPricePct],
    )
    .expect("metrics");
    let dirty = metrics.dirty_price_pct.expect("positive face");
    // The registry per-100 quotes use the same face as the summary.
    assert!((metrics.metrics[&MetricId::DirtyPricePct] - dirty).abs() < 1e-9);
    assert!(
        (metrics.metrics[&MetricId::CleanPricePct] - metrics.clean_price_pct.expect("clean")).abs()
            < 1e-9
    );
    assert!(
        (dirty / 100.0 * face - metrics.pv).abs() < 1e-6,
        "dirty {dirty} x face {face} vs pv {}",
        metrics.pv
    );
    assert!((metrics.factor - face / 80_000_000.0).abs() < 1e-12);
}
