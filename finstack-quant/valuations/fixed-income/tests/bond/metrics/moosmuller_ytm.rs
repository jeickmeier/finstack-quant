//! Moosmüller YTM metric tests.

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
        .settlement_convention(
            finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                settlement_days: 0,
                settlement_calendar_id: Some("weekends_only".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: None,
            },
        )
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
        .get_measures()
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
    let mut bond = {
        let __issue = date!(2025 - 01 - 15);
        let __maturity = date!(2027 - 01 - 15);
        let __conv: finstack_quant_valuations_fixed_income::BondConvention =
            BondConvention::GermanBund;
        let __rate: finstack_quant_core::types::Rate = Rate::from_decimal(0.03).expect("3% coupon");
        finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
            let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: __conv.frequency(),
                    day_count: __conv.day_count(),
                    business_day_convention: __conv.business_day_convention(),
                    calendar_id: Some(
                        __conv
                            .calendar_id()
                            .unwrap_or(finstack_quant_core::dates::WEEKENDS_ONLY_ID)
                            .into(),
                    ),
                    stub: __conv.stub_convention(),
                    grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                        && finstack_quant_core::dates::DateExt::end_of_month(__maturity)
                            == __maturity
                    {
                        finstack_quant_core::dates::GridMode::EndOfMonth
                    } else {
                        finstack_quant_core::dates::GridMode::Natural
                    },
                    payment_lag_days: 0,
                    adjust_accrual_dates: false,
                },
            )?;
            finstack_quant_valuations_fixed_income::bond::Bond::builder()
                .id("BUND-STREET".into())
                .notional(Money::from((100_i64, Currency::EUR)))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(
                    finstack_quant_valuations_fixed_income::bond::CashflowSpec::Fixed(
                        finstack_quant_cashflows::builder::FixedCouponSpec {
                            coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                            rate: __dec_rate,
                            schedule: __schedule,
                        },
                    ),
                )
                .quote_compounding(__conv.quote_compounding())
                .discount_curve_id("EUR-BUND".into())
                .settlement_convention(
                    finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                        settlement_days: __conv.settlement_days(),
                        settlement_calendar_id: match __conv {
                            finstack_quant_valuations_fixed_income::BondConvention::UsTreasury
                            | finstack_quant_valuations_fixed_income::BondConvention::UsAgency => {
                                Some("ficc_gsd".into())
                            }
                            _ => __conv
                                .calendar_id()
                                .map(Into::into)
                                .or_else(|| Some("weekends_only".into())),
                        },
                        ex_coupon_days: __conv.ex_coupon_days().unwrap_or(0),
                        ex_coupon_after_record: __conv
                            == finstack_quant_valuations_fixed_income::BondConvention::UkGilt,
                        ex_coupon_calendar_id: __conv.calendar_id().map(Into::into),
                    },
                )
                .build()
        })
    }
    .expect("German Bund");

    // Friday's TARGET2 T+2 settlement is 15 July. The first annual ICMA
    // period has 181 days accrued and 184 remaining. Price the two payments
    // of EUR 3 and EUR 103 directly at a 4% annual Street yield.
    let expected: f64 = 0.04;
    bond.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(98.55314634908883);
    let market = flat_eur_market(as_of);

    let street = metric(&bond, &market, as_of, MetricId::Ytm);
    assert!(
        (street - expected).abs() < 1e-10,
        "Bund YTM should recover the Street yield {expected}, got {street}"
    );

    // Moosmüller uses simple interest for the remaining fraction.
    let moo = metric(&bond, &market, as_of, MetricId::MoosmullerYtm);
    // Independent quadratic root from simple first-period discounting.
    assert!(
        (moo - 0.03986533235558692).abs() < 1e-10,
        "Moosmüller yield {moo}"
    );
}

#[test]
fn moosmuller_inverts_fixed_clean_quote() {
    let as_of = date!(2025 - 07 - 01);
    let bond = bund_style_bond(date!(2025 - 01 - 01), date!(2027 - 01 - 01));
    let market = flat_eur_market(as_of);
    // Annual EUR 3 and EUR 103 cash flows, simple interest over
    // 184/365 to the next payment, annual compounding thereafter.
    let ytm = 0.035;
    let clean_pct = 99.25180619977606;
    assert!((metric(&bond, &market, as_of, MetricId::Accrued) - 1.4876712328767123).abs() < 1e-10);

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
fn df_from_yield_moosmuller_is_rejected_without_dated_schedule_anchor() {
    let frequency = Tenor::annual();
    let ytm = 0.04;
    for t in [1.0, 2.0, 3.0] {
        let err = df_from_yield(ytm, t, YieldCompounding::Moosmuller, frequency)
            .expect_err("context-free Moosmuller df_from_yield must be rejected");
        assert!(
            err.to_string().contains("price_from_moosmuller_ytm"),
            "t={t}: {err}"
        );
    }
}
