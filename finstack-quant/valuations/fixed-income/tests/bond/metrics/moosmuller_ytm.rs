//! Moosmüller YTM metric tests.

use finstack_quant_cashflows::CashflowProvider;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Rate;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_fixed_income::BondConvention;
use finstack_quant_valuations_fixed_income::bond::pricing::quote_conversions::{
    YieldCompounding, df_from_yield,
};
use finstack_quant_valuations_fixed_income::bond::{Bond, CashflowSpec};
use time::macros::date;

fn flat_eur_market(as_of: finstack_quant_core::dates::Date) -> MarketContext {
    let curve = DiscountCurve::builder("EUR-BUND")
        .base_date(as_of)
        .knots([(0.0, 1.0), (10.0, 0.75)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("EUR discount curve");
    MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
}

/// Annual Bund-style bullet with no settlement lag so `as_of` is the quote date.
///
/// ACT/365F keeps mid-coupon year fractions well-defined without an ISMA
/// `coupon_period` context. Annual frequency is the Bund feature that makes
/// Moosmüller differ from Street off a coupon date.
fn bund_style_bond(
    issue: finstack_quant_core::dates::Date,
    maturity: finstack_quant_core::dates::Date,
) -> Bond {
    Bond::builder()
        .id("BUND-MOO".into())
        .notional(Money::new(100.0, Currency::EUR).expect("valid money fixture"))
        .issue_date(issue)
        .maturity(maturity)
        .cashflow_spec(
            CashflowSpec::fixed(0.03, Tenor::annual(), DayCount::Act365F).expect("finite coupon"),
        )
        .quote_compounding(finstack_quant_core::math::Compounding::Periodic(
            std::num::NonZeroU32::MIN,
        ))
        .discount_curve_id("EUR-BUND".into())
        .build()
        .expect("Bund-style bullet")
}

fn metric(
    bond: &Bond,
    market: &MarketContext,
    as_of: finstack_quant_core::dates::Date,
    id: MetricId,
) -> f64 {
    *bond
        .price_with_metrics(
            market,
            as_of,
            std::slice::from_ref(&id),
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("metric")
        .measures
        .get(id.as_str())
        .expect("metric present")
}

#[test]
fn moosmuller_differs_from_street_mid_coupon() {
    let issue = date!(2025 - 01 - 01);
    let as_of = date!(2025 - 07 - 01);
    let mut bond = bund_style_bond(issue, date!(2027 - 01 - 01));
    bond.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(99.0);
    let market = flat_eur_market(as_of);

    let street = metric(&bond, &market, as_of, MetricId::Ytm);
    let moo = metric(&bond, &market, as_of, MetricId::MoosmullerYtm);

    assert!(
        (street - moo).abs() > 1e-6,
        "mid-coupon Bund Street ytm ({street}) must differ from Moosmüller ({moo})"
    );
}

#[test]
fn moosmuller_equals_street_on_coupon_date() {
    // On a coupon date, w is a full period (1/f). The first-period simple
    // factor 1/(1 + y*w) = 1/(1 + y/f) is absorbed into periodic compounding,
    // so DF_k = (1 + y/f)^{-k}, which is Street for a regular annual schedule.
    let as_of = date!(2025 - 01 - 01);
    let mut bond = bund_style_bond(as_of, date!(2027 - 01 - 01));
    bond.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(99.0);
    let market = flat_eur_market(as_of);

    let street = metric(&bond, &market, as_of, MetricId::Ytm);
    let moo = metric(&bond, &market, as_of, MetricId::MoosmullerYtm);

    assert!(
        (street - moo).abs() < 1e-10,
        "coupon-date Moosmüller ({moo}) must equal Street ({street}) because w = 1/f"
    );
}

#[test]
fn german_bund_convention_still_uses_street_ytm() {
    let as_of = date!(2025 - 07 - 11);
    let mut bond = Bond::with_convention(
        "BUND-STREET",
        Money::from((100_i64, Currency::EUR)),
        Rate::from_decimal(0.03).expect("3% coupon"),
        date!(2025 - 01 - 15),
        date!(2027 - 01 - 15),
        BondConvention::GermanBund,
        "EUR-BUND",
    )
    .expect("German Bund");

    // Friday's TARGET2 T+2 settlement is 15 July. The first annual ICMA
    // period has 181 days accrued and 184 remaining. Price the two payments
    // of EUR 3 and EUR 103 directly at a 4% annual Street yield.
    let expected: f64 = 0.04;
    let remaining = 184.0 / 365.0;
    let accrued = 3.0 * 181.0 / 365.0;
    let dirty = (3.0 + 103.0 / (1.0 + expected)) / (1.0 + expected).powf(remaining);
    bond.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(dirty - accrued);
    let market = flat_eur_market(as_of);

    let street = metric(&bond, &market, as_of, MetricId::Ytm);
    assert!(
        (street - expected).abs() < 1e-10,
        "Bund YTM should recover the Street yield {expected}, got {street}"
    );

    // Moosmüller uses simple interest for the remaining fraction.
    let moo = metric(&bond, &market, as_of, MetricId::MoosmullerYtm);
    let moo_dirty = (3.0 + 103.0 / (1.0 + moo)) / (1.0 + moo * remaining);
    assert!(
        (moo_dirty - dirty).abs() < 1e-8,
        "Moosmüller yield {moo} reprices the Bund at {moo_dirty}, expected {dirty}"
    );
}

#[test]
fn moosmuller_price_round_trip() {
    let as_of = date!(2025 - 07 - 01);
    let bond = bund_style_bond(date!(2025 - 01 - 01), date!(2027 - 01 - 01));
    let market = flat_eur_market(as_of);
    let flows = bond.dated_cashflows(&market, as_of).expect("flows");
    let ytm = 0.035;

    let dirty: f64 = flows
        .iter()
        .filter(|(date, _)| *date > as_of)
        .map(|(date, amount)| {
            // Bund annual ACT/ACT ICMA from mid-year 2025-07-01 to 2026-01-01 (184/365) and 2027-01-01 (1 + 184/365).
            let years_after_first = (date.year() - 2026) as f64;
            let t = 184.0 / 365.0 + years_after_first;
            let df = df_from_yield(
                ytm,
                t,
                YieldCompounding::Moosmuller,
                bond.cashflow_spec.frequency(),
            )
            .expect("moosmuller df");
            amount.amount() * df
        })
        .sum();

    let accrued = *bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Accrued],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("accrued")
        .measures
        .get("accrued")
        .expect("accrued present");
    let clean_pct = (dirty - accrued) / bond.notional.amount() * 100.0;

    let mut quoted = bond;
    quoted.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(clean_pct);

    let solved = metric(&quoted, &market, as_of, MetricId::MoosmullerYtm);
    assert!(
        (solved - ytm).abs() < 1e-10,
        "Moosmüller price → yield round-trip: expected {ytm}, got {solved}"
    );
}

#[test]
fn df_from_yield_moosmuller_matches_street_on_period_boundary() {
    let frequency = Tenor::annual();
    let ytm = 0.04;
    for t in [1.0, 2.0, 3.0] {
        let street = df_from_yield(ytm, t, YieldCompounding::Street, frequency).unwrap();
        let moo = df_from_yield(ytm, t, YieldCompounding::Moosmuller, frequency).unwrap();
        assert!(
            (street - moo).abs() < 1e-14,
            "t={t}: Street {street} vs Moosmüller {moo}"
        );
    }
}
