//! Per-asset seasoning: dated rows read seasoning-dependent prepayment and
//! default curves at their own age, and `origination_date` (not the
//! acquisition date) anchors that age. The 2026-09-17 audit found every row
//! ran at the pool's balance-weighted age, which misstates ABS/PSA/SDA
//! speeds for any pool mixing new and seasoned collateral.

use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_cashflows::builder::{DefaultModelSpec, PrepaymentModelSpec, RecoveryModelSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::results::structured_credit::TrancheSeniority;
use finstack_quant_valuations_structured_credit::structured_credit::{
    AssetPool, DealType, PoolAsset, StructuredCredit, Tranche, TrancheStructure,
};
use time::Month;

fn d(y: i32, m: u8, day: u8) -> Date {
    Date::from_calendar_date(y, Month::try_from(m).expect("month"), day).expect("date")
}

fn usd(amount: f64) -> Money {
    Money::new(amount, Currency::USD).expect("money")
}

fn close() -> Date {
    d(2024, 1, 1)
}

fn maturity() -> Date {
    d(2029, 1, 1)
}

fn market() -> MarketContext {
    let curve = DiscountCurve::flat("USD-OIS", close(), 0.05, DayCount::Act365F).expect("curve");
    MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
}

/// Monthly ABS of two 1M five-year 6% bullets (`A`, `B`) behind one 2M
/// senior note; the caller dates the rows and sets the curves.
fn abs(rows: impl FnOnce(&mut PoolAsset, &mut PoolAsset)) -> StructuredCredit {
    let mut pool = AssetPool::new("P", DealType::Abs, Currency::USD);
    let mut a =
        PoolAsset::fixed_rate_bond("A", usd(1_000_000.0), 0.06, maturity(), DayCount::Act360);
    let mut b =
        PoolAsset::fixed_rate_bond("B", usd(1_000_000.0), 0.06, maturity(), DayCount::Act360);
    rows(&mut a, &mut b);
    pool.assets.push(a);
    pool.assets.push(b);
    let tranches = TrancheStructure::new(vec![
        Tranche::new(
            "N",
            0.0,
            100.0,
            TrancheSeniority::Senior,
            usd(2_000_000.0),
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(4, 2),
            },
            maturity(),
        )
        .expect("N"),
    ])
    .expect("structure");
    let mut deal = StructuredCredit::new_standard(
        finstack_quant_valuations_structured_credit::structured_credit::DealType::Abs,
        finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
            id: "ABS-SEASONING".into(),
            pool,
            tranches,
            closing_date: close(),
            maturity: maturity(),
            discount_curve_id: "USD-OIS".into(),
            calendar_id: None,
        },
    )
    .expect("valid structured-credit dates")
    .with_calendar_id("nyse");
    deal.credit_model.prepayment_spec =
        PrepaymentModelSpec::constant_cpr(0.0).expect("valid model");
    deal.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.0).expect("valid model");
    deal.credit_model.recovery_spec = RecoveryModelSpec::constant(0.0, 0).expect("valid model");
    deal
}

fn first_period_principal(deal: &StructuredCredit) -> f64 {
    deal.run_simulation(&market(), close())
        .expect("simulation")
        .diagnostics
        .periods[0]
        .principal_collections
        .amount()
}

fn first_period_defaults(deal: &StructuredCredit) -> f64 {
    deal.run_simulation(&market(), close())
        .expect("simulation")
        .diagnostics
        .periods[0]
        .defaults
        .amount()
}

/// Under a 1.5% ABS speed a row originated at closing prepays at 1.5% SMM
/// in its first month while a row originated two years earlier is at
/// month 25 of its curve (2.34% SMM); the pool's 12-month average age
/// would have put both at 1.83%.
#[test]
fn dated_rows_read_the_abs_curve_at_their_own_age() {
    let mut deal = abs(|a, b| {
        a.origination_date = Some(close());
        b.origination_date = Some(d(2022, 1, 1));
    });
    deal.credit_model.prepayment_spec = PrepaymentModelSpec::abs(0.015).expect("valid model");
    // USD references use 1.5% of original principal each month. Month
    // 25 has 64% of par left and month 13 has 82%. Allow a dollar for rounding.
    let expected = 38_437.50;
    let pooled = 36_585.365_854;
    let principal = first_period_principal(&deal);
    assert!(
        (principal - expected).abs() < 1.0,
        "per-asset ABS speeds: {principal} vs {expected} (pool-average would be {pooled})"
    );
    assert!((principal - pooled).abs() > 1_000.0);
}

/// `origination_date` anchors the age; a row that only carries an
/// acquisition date ages from that instead, and an undated row is new at
/// closing.
#[test]
fn origination_date_is_preferred_over_acquisition_for_seasoning() {
    let mut deal = abs(|a, b| {
        a.origination_date = Some(d(2022, 1, 1));
        a.acquisition_date = Some(close());
        b.acquisition_date = Some(d(2023, 1, 1));
    });
    deal.credit_model.prepayment_spec = PrepaymentModelSpec::abs(0.015).expect("valid model");
    let expected = 41_730.182_927;
    let principal = first_period_principal(&deal);
    assert!(
        (principal - expected).abs() < 1.0,
        "origination then acquisition anchors: {principal} vs {expected}"
    );

    let mut undated = abs(|_, _| {});
    undated.credit_model.prepayment_spec = PrepaymentModelSpec::abs(0.015).expect("valid model");
    let principal = first_period_principal(&undated);
    let expected = 30_000.0;
    assert!(
        (principal - expected).abs() < 1.0,
        "undated rows are new at closing: {principal} vs {expected}"
    );
}

/// The SDA ramp is read per dated row too: a 30-month-old row is at the
/// 0.6% CDR plateau while a new row is at month 1 of the ramp.
#[test]
fn dated_rows_read_the_sda_curve_at_their_own_age() {
    let mut deal = abs(|a, b| {
        a.origination_date = Some(close());
        b.origination_date = Some(d(2021, 7, 1));
    });
    deal.credit_model.default_spec = DefaultModelSpec::sda_age(1.0).expect("valid model");
    // Monthly equivalents of annual 0.02% and 0.6% on USD 1m per row.
    let expected = 518.048_489;
    let defaults = first_period_defaults(&deal);
    assert!(
        (defaults - expected).abs() < 1.0,
        "per-asset SDA rates: {defaults} vs {expected}"
    );
    let spec = &deal.credit_model.default_spec;
    assert!((spec.mdr(1, None).expect("mdr") - 0.000_016_668_194_640).abs() < 1e-12);
    assert!((spec.mdr(31, None).expect("mdr") - 0.000_501_380_294_002).abs() < 1e-12);
}
