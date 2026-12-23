//! Tests for the surrounding crate component and its documented behavior.
//!
use crate::build::BuildCtx;
use crate::build::xccy::build_xccy_instrument;
use crate::quotes::XccyQuote;
use crate::quotes::{Pillar, QuoteId};
use finstack_quant_cashflows::CashflowProvider;
use finstack_quant_cashflows::builder::CashFlowSchedule;
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::market::conventions::ids::XccyConventionId;
use finstack_quant_valuations_rates::xccy_swap::XccySwap;
use std::sync::Arc;
use time::macros::date;

fn xccy_build_ctx(as_of: Date) -> BuildCtx {
    let mut curve_ids = finstack_quant_core::FxHashMap::default();
    curve_ids.insert("domestic_discount".to_string(), "USD-OIS".to_string());
    curve_ids.insert("foreign_discount".to_string(), "EUR-OIS".to_string());
    BuildCtx::new(as_of, 10_000_000.0, curve_ids)
}

#[test]
fn test_build_xccy_basis_swap() {
    let as_of =
        Date::from_calendar_date(2025, time::Month::January, 10).expect("valid XCCY build date");
    let ctx = xccy_build_ctx(as_of);

    let quote = XccyQuote {
        id: QuoteId::new("EURUSD-XCCY-5Y"),
        convention: XccyConventionId::new("EUR/USD-XCCY"),
        far_pillar: Pillar::Tenor("5Y".parse().expect("valid 5Y XCCY tenor")),
        basis_spread_bp: -15.0,
        spot_fx: Some(1.10),
    };

    let instrument = build_xccy_instrument(&quote, &ctx).expect("build xccy swap");
    assert_eq!(instrument.id(), "EURUSD-XCCY-5Y");

    let swap = instrument;
    assert_eq!(swap.leg1.notional.currency(), Currency::EUR);
    assert_eq!(swap.leg2.notional.currency(), Currency::USD);
    assert_eq!(swap.reporting_currency, Currency::USD);
    assert!((swap.leg2.notional.amount() - 10_000_000.0).abs() < 1e-8);
    assert!((swap.leg1.notional.amount() - 9_090_909.090_909_09).abs() < 1e-8);
    // Both legs take the pair's lag and joint calendar, not each index's own.
    for leg in [&swap.leg1.leg, &swap.leg2.leg] {
        assert_eq!(leg.payment_lag_days, 2);
        assert_eq!(leg.calendar_id.as_deref(), Some("target2+usny"));
    }
    assert_eq!(
        swap.leg1.leg.fixing_calendar_id.as_deref(),
        Some("target2"),
        "EUR fixings stay on the €STR calendar"
    );
    assert_eq!(swap.leg2.leg.fixing_calendar_id.as_deref(), Some("sofr"));
    assert_eq!(swap.leg1.leg.reset_lag_days, 0);
    assert_eq!(swap.leg2.leg.reset_lag_days, 0);
    assert!(swap.leg2.leg.end > swap.leg2.leg.start);

    assert_eq!(
        swap.leg1.leg.spread_bp,
        rust_decimal::Decimal::try_from(-15.0).expect("valid decimal"),
        "basis spread must sit on the base-currency (EUR) leg"
    );
    assert_eq!(
        swap.leg2.leg.spread_bp,
        rust_decimal::Decimal::ZERO,
        "USD quote-currency leg must pay its index flat"
    );
    assert!(
        matches!(
            swap.leg1.leg.compounding,
            finstack_quant_cashflows::builder::FloatingLegCompounding::CompoundedInArrears { .. }
        ),
        "EUR contractual ESTR-OIS must compound in arrears, got {:?}",
        swap.leg1.leg.compounding
    );
    assert!(
        matches!(
            swap.leg2.leg.compounding,
            finstack_quant_cashflows::builder::FloatingLegCompounding::CompoundedInArrears { .. }
        ),
        "USD contractual SOFR-OIS must compound in arrears, got {:?}",
        swap.leg2.leg.compounding
    );
}

/// EUR and USD interest pay on one date, two joint business days after each
/// period end. Expected dates come from the published TARGET and Federal
/// Reserve holiday rules, worked outside the engine. A currency's own calendar
/// would split three of them: Easter Monday 2026 closes TARGET only, and
/// Independence Day and Columbus Day 2029 close New York only.
#[test]
fn both_legs_pay_interest_on_one_date_across_single_market_holidays() {
    // (trade date, interest dates, interior USD notional exchange dates)
    let cases = [
        (
            date!(2026 - 01 - 02),
            [
                date!(2026 - 04 - 09),
                date!(2026 - 07 - 08),
                date!(2026 - 10 - 08),
                date!(2027 - 01 - 08),
            ],
            [
                date!(2026 - 04 - 07),
                date!(2026 - 07 - 06),
                date!(2026 - 10 - 06),
            ],
        ),
        (
            date!(2029 - 01 - 02),
            [
                date!(2029 - 04 - 06),
                date!(2029 - 07 - 09),
                date!(2029 - 10 - 09),
                date!(2030 - 01 - 08),
            ],
            [
                date!(2029 - 04 - 04),
                date!(2029 - 07 - 05),
                date!(2029 - 10 - 04),
            ],
        ),
    ];

    for (as_of, interest, exchanges) in cases {
        let swap = build_one_year(as_of);
        let schedule = swap
            .cashflow_schedule(&flat_market(as_of), as_of)
            .expect("projected schedule");
        let dates = |currency: Currency, kind: CFKind| -> Vec<Date> {
            flows(&schedule, currency, kind)
                .iter()
                .map(|flow| flow.0)
                .collect()
        };

        assert_eq!(dates(Currency::EUR, CFKind::Floating), interest);
        assert_eq!(dates(Currency::USD, CFKind::Floating), interest);

        // Principal: both currencies exchange on the same first and last date;
        // only USD re-marks in between.
        let eur = dates(Currency::EUR, CFKind::Notional);
        let usd = dates(Currency::USD, CFKind::Notional);
        assert_eq!(eur, [swap.leg1.leg.start, swap.leg1.leg.end]);
        assert_eq!(usd.first(), eur.first());
        assert_eq!(usd.last(), eur.last());
        assert_eq!(usd[1..usd.len() - 1], exchanges);
    }
}

fn flat_market(as_of: Date) -> MarketContext {
    let provider = SimpleFxProvider::new();
    provider
        .set_quotes(&[(Currency::EUR, Currency::USD, 1.10)])
        .expect("valid EUR/USD spot");
    MarketContext::new()
        .insert(DiscountCurve::flat("USD-OIS", as_of, 0.04, DayCount::Act365F).expect("USD curve"))
        .expect("insert USD discount")
        .insert(DiscountCurve::flat("EUR-OIS", as_of, 0.02, DayCount::Act365F).expect("EUR curve"))
        .expect("insert EUR discount")
        .insert(
            ForwardCurve::flat("USD-SOFR-OIS", as_of, 0.04, DayCount::Act360).expect("SOFR curve"),
        )
        .expect("insert SOFR")
        .insert(
            ForwardCurve::flat("EUR-ESTR-OIS", as_of, 0.02, DayCount::Act360).expect("€STR curve"),
        )
        .expect("insert €STR")
        .insert_fx(FxMatrix::new(Arc::new(provider), None))
}

/// A maturity that is not a business day must not add a coupon: periods count
/// back from the nominal date, and only payments and exchanges roll. Expected
/// dates and accrual days come from the published TARGET, Federal Reserve and
/// SOFR holiday rules, worked outside the engine.
#[test]
fn weekend_maturity_keeps_four_regular_coupons() {
    // (trade date, interest dates, USD exchange dates, accrual days)
    let cases = [
        // Matures Saturday, January 6, 2029; rolls forward to Monday.
        (
            date!(2028 - 01 - 04),
            [
                date!(2028 - 04 - 10),
                date!(2028 - 07 - 10),
                date!(2028 - 10 - 11),
                date!(2029 - 01 - 10),
            ],
            [
                date!(2028 - 01 - 06),
                date!(2028 - 04 - 06),
                date!(2028 - 07 - 06),
                date!(2028 - 10 - 06),
                date!(2029 - 01 - 08),
            ],
            [91.0, 91.0, 92.0, 94.0],
        ),
        // Matures Saturday, August 29, 2026. The November and February ends
        // also fall on Saturday and roll back inside their month.
        (
            date!(2025 - 08 - 27),
            [
                date!(2025 - 12 - 02),
                date!(2026 - 03 - 03),
                date!(2026 - 06 - 02),
                date!(2026 - 09 - 02),
            ],
            [
                date!(2025 - 08 - 29),
                date!(2025 - 11 - 28),
                date!(2026 - 02 - 27),
                date!(2026 - 05 - 29),
                date!(2026 - 08 - 31),
            ],
            [91.0, 91.0, 91.0, 94.0],
        ),
    ];

    for (as_of, interest, exchanges, days) in cases {
        let swap = build_one_year(as_of);
        let schedule = swap
            .cashflow_schedule(&flat_market(as_of), as_of)
            .expect("projected schedule");

        for currency in [Currency::EUR, Currency::USD] {
            let coupons = flows(&schedule, currency, CFKind::Floating);
            assert_eq!(coupons.iter().map(|c| c.0).collect::<Vec<_>>(), interest);
            for ((_, accrual), expected) in coupons.iter().zip(days) {
                assert!((accrual * 360.0 - expected).abs() < 1e-9, "{currency}");
            }
        }
        let usd = flows(&schedule, Currency::USD, CFKind::Notional);
        assert_eq!(usd.iter().map(|c| c.0).collect::<Vec<_>>(), exchanges);
        assert_eq!(
            swap.get_leg_last_cash_date(&swap.leg1).expect("last cash"),
            interest[3],
            "the calibration pillar stays on the last payment"
        );
    }
}

/// An explicit nominal date, weekend included, builds the swap its tenor builds.
#[test]
fn explicit_nominal_maturity_builds_the_tenor_swap() {
    let as_of = date!(2028 - 01 - 04);
    let far = Pillar::Date(date!(2029 - 01 - 06));
    let wire = |swap: XccySwap| serde_json::to_value(swap).expect("serializable swap");
    assert_eq!(wire(build_swap(as_of, far)), wire(build_one_year(as_of)));
}

fn build_one_year(as_of: Date) -> XccySwap {
    build_swap(
        as_of,
        Pillar::Tenor("1Y".parse().expect("valid 1Y XCCY tenor")),
    )
}

fn build_swap(as_of: Date, far_pillar: Pillar) -> XccySwap {
    let quote = XccyQuote {
        id: QuoteId::new("EURUSD-XCCY-1Y"),
        convention: XccyConventionId::new("EUR/USD-XCCY"),
        far_pillar,
        basis_spread_bp: -15.0,
        spot_fx: Some(1.10),
    };
    build_xccy_instrument(&quote, &xccy_build_ctx(as_of)).expect("build swap")
}

/// Payment date and accrual fraction of each flow of one kind and currency.
fn flows(schedule: &CashFlowSchedule, currency: Currency, kind: CFKind) -> Vec<(Date, f64)> {
    schedule
        .get_flows()
        .iter()
        .filter(|flow| flow.get_amount().currency() == currency && flow.get_kind() == kind)
        .map(|flow| (flow.get_date(), flow.get_accrual_factor()))
        .collect()
}

#[cfg(test)]
mod mtm_reset_builder_tests {
    use super::*;
    use finstack_quant_valuations_core::instruments::{NotionalExchange, ResettingSide};

    #[test]
    fn building_g10_pair_produces_mtm_resetting_swap() {
        let base_date =
            Date::from_calendar_date(2025, time::Month::January, 2).expect("valid base date");
        let ctx = xccy_build_ctx(base_date);

        let quote = XccyQuote {
            id: QuoteId::new("EUR/USD-5Y"),
            convention: XccyConventionId::new("EUR/USD-XCCY"),
            far_pillar: Pillar::Tenor("5Y".parse().expect("valid tenor")),
            basis_spread_bp: -25.0,
            spot_fx: Some(1.10),
        };

        let instrument = build_xccy_instrument(&quote, &ctx).expect("build succeeds");
        let swap = instrument;

        assert_eq!(
            swap.notional_exchange,
            NotionalExchange::MtmResetting {
                resetting_side: ResettingSide::Leg2,
            },
            "EUR/USD should default to MtM-resetting on leg2 (USD)"
        );
    }
}

/// Interest on both legs runs between the joint-calendar dates on which principal
/// exchanges. A leg's own fixing calendar would put one of these dates a day early in
/// each case: Easter Monday 2026 closes TARGET only and Independence Day 2029 closes
/// New York only. Day counts come from QuantLib's joint TARGET and Federal Reserve calendar.
#[test]
fn both_legs_accrue_over_the_same_days_across_single_market_holidays() {
    for (as_of, days) in [
        (date!(2026 - 01 - 02), [91.0, 90.0, 92.0, 92.0]),
        (date!(2029 - 01 - 02), [90.0, 92.0, 91.0, 92.0]),
    ] {
        let schedule = build_one_year(as_of)
            .cashflow_schedule(&flat_market(as_of), as_of)
            .expect("projected schedule");
        for currency in [Currency::EUR, Currency::USD] {
            let coupons = flows(&schedule, currency, CFKind::Floating);
            assert_eq!(coupons.len(), days.len());
            for ((payment, accrual), expected) in coupons.iter().zip(days) {
                assert!(
                    (accrual * 360.0 - expected).abs() < 1e-9,
                    "{currency} paid {payment}: {} days",
                    accrual * 360.0
                );
            }
        }
    }
}
