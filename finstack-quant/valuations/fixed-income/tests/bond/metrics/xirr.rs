//! XIRR of a purchase settling today, to maturity and to worst.
//!
//! Reference rates come from a standalone script on QuantLib US banking dates
//! (`.plans/notebook-analyst-remediation/o4-references/bond_xirr.py`): the
//! root of `price = Σ cash / (1 + r)^(days from settlement / 365)`.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{DayCount, StubKind};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Rate;
use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_fixed_income::bond::{
    Bond, BondSettlementConvention, CallPut, CallPutSchedule,
};
use time::Date;
use time::macros::date;

/// Flat 5% continuously compounded curve on ACT/365F: e^-0.05 and e^-0.5.
fn market(as_of: Date) -> MarketContext {
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([
            (0.0, 1.0),
            (1.0, 0.951_229_424_500_714),
            (10.0, 0.606_530_659_712_633_4),
        ])
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
}

fn fixed(coupon_percent: f64, issue: Date, maturity: Date) -> Bond {
    {
        let __issue = issue;
        let __maturity = maturity;
        let __rate: finstack_quant_core::types::Rate =
            Rate::from_percent(coupon_percent).expect("coupon");
        finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
            let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                    day_count: finstack_quant_core::dates::DayCount::Thirty360,
                    business_day_convention:
                        finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                    calendar_id: Some("usny".into()),
                    stub: StubKind::ShortFront,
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
                .id("XIRR".into())
                .notional(Money::from((2_000_000_i64, Currency::USD)))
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
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(
                    finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                        settlement_days: 1,
                        settlement_calendar_id: Some("usny".into()),
                        ex_coupon_days: 0,
                        ex_coupon_after_record: false,
                        ex_coupon_calendar_id: Some("usny".into()),
                    },
                )
                .build()
        })
    }
    .expect("bond")
}

fn quoted(mut bond: Bond, clean_price_pct: f64) -> Bond {
    bond.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(clean_price_pct);
    bond
}

fn callable(mut bond: Bond, start: Date, end: Date, price_pct_of_par: f64) -> Bond {
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start,
            end,
            price_pct_of_par,
            make_whole: None,
        }],
        puts: Vec::new(),
    });
    // The rates tree behind a callable bond's model value needs a short rate.
    bond.instrument_pricing_overrides = bond
        .instrument_pricing_overrides
        .with_hw1f_mean_reversion(0.03)
        .with_hw1f_sigma(0.01);
    bond
}

fn metric(bond: &Bond, as_of: Date, id: MetricId) -> f64 {
    bond.price_with_metrics(
        &market(as_of),
        as_of,
        std::slice::from_ref(&id),
        PricingOptions::default(),
    )
    .expect("metric")
    .get_measures()[&id]
}

fn assert_rate(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 1e-10,
        "actual={actual}, expected={expected}"
    );
}

/// A seasoned bond is measured from its settlement date at the invoice price,
/// not from its issue date: 99 clean plus one day of 5.5% accrued, T+1.
#[test]
fn xirr_buys_at_the_invoice_price_on_the_settlement_date() {
    let as_of = date!(2025 - 01 - 15);
    let mut bond = quoted(
        fixed(5.5, date!(2024 - 01 - 15), date!(2030 - 01 - 15)),
        99.0,
    );
    bond.settlement_convention = Some(BondSettlementConvention {
        settlement_days: 1,
        settlement_calendar_id: Some("usny".into()),
        ..Default::default()
    });
    assert_rate(
        metric(&bond, as_of, MetricId::Xirr),
        0.058_119_875_964_565_69,
    );
    assert_rate(
        metric(&bond, as_of, MetricId::XirrToWorst),
        0.058_119_875_964_565_69,
    );
}

/// Settlement inside the ex-dividend period leaves the next coupon with the
/// seller and makes accrued negative (seven of 360 days).
#[test]
fn xirr_excludes_a_coupon_the_buyer_settles_ex() {
    let mut bond = quoted(
        fixed(5.0, date!(2025 - 01 - 01), date!(2030 - 01 - 01)),
        101.0,
    );
    bond.settlement_convention = Some(BondSettlementConvention {
        settlement_days: 1,
        ex_coupon_days: 7,
        settlement_calendar_id: Some("usny".into()),
        ..Default::default()
    });
    assert_rate(
        metric(&bond, date!(2025 - 06 - 23), MetricId::Xirr),
        0.047_977_799_375_535_81,
    );
}

/// Without a quote the price is the model price carried to settlement. On a
/// flat 5% continuous curve the return is e^0.05 - 1 for any schedule.
#[test]
fn xirr_without_a_quote_uses_the_model_price() {
    let mut bond = fixed(5.5, date!(2024 - 01 - 15), date!(2030 - 01 - 15));
    bond.settlement_convention = Some(BondSettlementConvention {
        settlement_days: 2,
        settlement_calendar_id: Some("usny".into()),
        ..Default::default()
    });
    assert_rate(
        metric(&bond, date!(2025 - 03 - 03), MetricId::Xirr),
        0.051_271_096_376_024_04,
    );
}

/// 105 paid on 15 July 2024. The call returns 102 plus a 5 coupon after 184
/// days, (107 / 105)^(365 / 184) - 1.
#[test]
fn xirr_to_worst_takes_the_call_below_the_maturity_return() {
    let as_of = date!(2024 - 07 - 15);
    let call = date!(2025 - 01 - 15);
    let mut bond = callable(
        quoted(
            fixed(10.0, date!(2024 - 01 - 15), date!(2026 - 01 - 15)),
            105.0,
        ),
        call,
        call,
        102.0,
    );
    bond.settlement_convention = Some(BondSettlementConvention {
        settlement_days: 0,
        settlement_calendar_id: Some("weekends_only".into()),
        ..Default::default()
    });
    assert_rate(
        metric(&bond, as_of, MetricId::Xirr),
        0.065_349_029_785_753_19,
    );
    assert_rate(
        metric(&bond, as_of, MetricId::XirrToWorst),
        0.038_138_629_520_782_286,
    );
}

/// A call open on the settlement date has no holding period. Paying more than
/// the price it cannot be the worst exit; paying less, the annual loss has the
/// limit -100%.
#[test]
fn xirr_to_worst_handles_a_call_on_the_settlement_date() {
    let as_of = date!(2024 - 07 - 15);
    let bond = |price| {
        let mut bond = callable(
            quoted(
                fixed(10.0, date!(2024 - 01 - 15), date!(2026 - 01 - 15)),
                105.0,
            ),
            as_of,
            as_of,
            price,
        );
        bond.settlement_convention = Some(BondSettlementConvention {
            settlement_days: 0,
            settlement_calendar_id: Some("weekends_only".into()),
            ..Default::default()
        });
        bond
    };
    assert_rate(
        metric(&bond(110.0), as_of, MetricId::XirrToWorst),
        0.065_349_029_785_753_19,
    );
    assert_eq!(metric(&bond(102.0), as_of, MetricId::XirrToWorst), -1.0);
}
