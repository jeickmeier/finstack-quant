//! PV ↔ reported-cashflow reconciliation for `XccySwap`.
//!
//! `base_value` and `raw_cashflow_schedule` project floating coupons through
//! two different code paths (direct accrual-window projection vs the generic
//! `FloatingCouponSpec` builder). These tests pin them together: discounting
//! the instrument's own reported coupon flows on each leg's discount curve and
//! converting at the valuation-date spot must reproduce the priced PV. Any
//! silent projection drift between the two paths (spread handling, day count,
//! payment dating, reset-lag treatment) breaks this reconciliation.

use finstack_quant_cashflows::CashflowScheduleSource;
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_valuations_core::instruments::NotionalExchange;
use finstack_quant_valuations_rates::xccy_swap::XccySwap;

use super::fixtures::*;

const EURUSD_SPOT: f64 = 1.10;

/// Discount the schedule's coupon (`Floating`) flows per currency on that
/// currency's discount curve and convert to USD at the valuation-date spot.
fn coupon_pv_from_schedule(
    swap: &XccySwap,
    market: &finstack_quant_core::market_data::context::MarketContext,
    as_of: finstack_quant_core::dates::Date,
) -> f64 {
    let schedule = swap
        .raw_cashflow_schedule(market, as_of)
        .expect("schedule builds");
    let usd_disc = market.get_discount("USD-OIS").expect("usd curve");
    let eur_disc = market.get_discount("EUR-OIS").expect("eur curve");

    let mut pv_usd = 0.0;
    for flow in schedule.get_flows() {
        if flow.get_kind() != CFKind::Floating || flow.get_date() <= as_of {
            continue;
        }
        match flow.get_amount().currency() {
            Currency::USD => {
                let df = usd_disc
                    .df_between_dates(as_of, flow.get_date())
                    .expect("usd df");
                pv_usd += flow.get_amount().amount() * df;
            }
            Currency::EUR => {
                let df = eur_disc
                    .df_between_dates(as_of, flow.get_date())
                    .expect("eur df");
                pv_usd += flow.get_amount().amount() * df * EURUSD_SPOT;
            }
            other => panic!("unexpected flow currency {other}"),
        }
    }
    pv_usd
}

/// Unlagged swap with a nonzero spread on the pay leg: the priced PV
/// (no notional exchange, so coupons only) must equal the PV of the
/// instrument's own reported coupon schedule.
#[test]
fn coupon_schedule_reconciles_with_priced_pv_unlagged() {
    let base = d(2025, 1, 2);
    let maturity = d(2027, 1, 2);

    let mut eur_leg = leg_eur_pay(base, maturity);
    eur_leg.leg.spread_bp = rust_decimal::Decimal::new(25, 0); // 25 bp

    let swap = XccySwap::new(
        "XCCY-RECON",
        leg_usd_receive(base, maturity),
        eur_leg,
        Currency::USD,
    )
    .with_notional_exchange(NotionalExchange::None);

    let market = market_with_fx();
    let priced = swap.value(&market, base).expect("prices").amount();
    let from_schedule = coupon_pv_from_schedule(&swap, &market, base);

    assert!(
        (priced - from_schedule).abs() < 1e-6 * priced.abs().max(1.0),
        "priced PV and reported-schedule PV must agree (unlagged): \
         priced={priced}, schedule={from_schedule}"
    );
}

/// Same reconciliation with a reset lag on both legs. The 2-day lag pushes
/// the first period's fixing date before the valuation date, so BOTH paths
/// must consume the same recorded fixing (deliberately off-curve at 4% vs the
/// 2% forward: a path that projected the curve instead of using the fixing
/// misses by ~$5k and fails loudly), while every later period projects the
/// window-consistent forward.
#[test]
fn coupon_schedule_reconciles_with_priced_pv_with_reset_lag_and_fixing() {
    use finstack_quant_core::market_data::scalars::ScalarTimeSeries;

    let base = d(2025, 1, 2);
    let maturity = d(2027, 1, 2);

    let mut usd_leg = leg_usd_receive(base, maturity);
    usd_leg.leg.reset_lag_days = 2;
    usd_leg.leg.fixing_calendar_id = Some("weekends_only".into());
    let mut eur_leg = leg_eur_pay(base, maturity);
    eur_leg.leg.reset_lag_days = 2;
    eur_leg.leg.spread_bp = rust_decimal::Decimal::new(25, 0);

    let swap = XccySwap::new("XCCY-RECON-LAG", usd_leg, eur_leg, Currency::USD)
        .with_notional_exchange(NotionalExchange::None);

    // The registered SOFR publication calendar closes Jan 1 even when the leg
    // specifies weekends only. Both USD and EUR therefore reset on Dec 30.
    let usd_fixing = ScalarTimeSeries::new(
        "FIXING:USD-SOFR-3M",
        vec![(d(2024, 12, 30), 0.04)],
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .expect("usd fixing series");
    let eur_fixing = ScalarTimeSeries::new(
        "FIXING:EUR-EURIBOR-3M",
        vec![(d(2024, 12, 30), 0.03)],
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .expect("eur fixing series");
    let market = market_with_fx()
        .insert_series(usd_fixing)
        .insert_series(eur_fixing);

    let priced = swap.value(&market, base).expect("prices").amount();
    let from_schedule = coupon_pv_from_schedule(&swap, &market, base);

    assert!(
        (priced - from_schedule).abs() < 1e-6 * priced.abs().max(1.0),
        "priced PV and reported-schedule PV must agree with a lagged, seasoned \
         first fixing: priced={priced}, schedule={from_schedule}"
    );
}

#[test]
fn native_cashflow_export_in_a_third_currency_requires_only_the_native_curves() {
    use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
    use finstack_quant_valuations_core::instruments::cashflow_export::instrument_cashflows;
    use std::sync::Arc;

    let as_of = d(2025, 1, 2);
    let start = d(2025, 2, 3);
    let end = d(2026, 2, 3);
    let swap = XccySwap::new(
        "XCCY-GBP-REPORT",
        leg_usd_receive(start, end),
        leg_eur_pay(start, end),
        Currency::GBP,
    )
    .with_notional_exchange(NotionalExchange::None);
    let fx = Arc::new(SimpleFxProvider::new());
    fx.set_quotes(&[
        (Currency::USD, Currency::GBP, 0.8),
        (Currency::EUR, Currency::GBP, 0.88),
    ])
    .unwrap();
    let market = market_without_fx().insert_fx(FxMatrix::new(fx, None));

    let envelope = instrument_cashflows(&swap, &market, "2025-01-02", "discounting").unwrap();
    assert_eq!(envelope.currency, Currency::GBP);
    assert!(envelope.discount_curve_id.is_none());
    assert!((envelope.total_pv - swap.value(&market, as_of).unwrap().amount()).abs() < 1e-6);
    for row in &envelope.flows {
        let (curve, rate) = match row.currency {
            Currency::USD => ("USD-OIS", 0.8),
            Currency::EUR => ("EUR-OIS", 0.88),
            other => panic!("unexpected native currency {other}"),
        };
        assert_eq!(row.discount_curve_id.as_str(), curve);
        assert_eq!(row.fx_rate, Some(rate));
    }
}

#[test]
fn native_cashflow_export_rejects_an_overnight_source_for_a_term_leg() {
    use finstack_quant_core::market_data::context::{MarketContext, MarketContextState};
    use finstack_quant_core::market_data::term_structures::OvernightProjection;

    let start = d(2025, 2, 3);
    let end = d(2026, 2, 3);
    let mut leg = leg_usd_receive(start, end);
    leg.leg.forward_curve_id = "USD-SOFR-ON".into();
    let swap = XccySwap::new("XCCY-INDEX", leg, leg_eur_pay(start, end), Currency::USD)
        .with_notional_exchange(NotionalExchange::None);
    let mut state = MarketContextState::try_from(&market_without_fx()).expect("market state");
    state.overnight_projections.insert(
        "USD-OIS".into(),
        OvernightProjection {
            index_id: "USD-SOFR".into(),
            projection_curve_id: "USD-SOFR-ON".into(),
        },
    );
    let market = MarketContext::try_from(state).expect("linked market");
    let error = swap
        .raw_cashflow_schedule(&market, d(2025, 1, 2))
        .expect_err("term coupon may not use a different benchmark's overnight projection");
    assert!(
        error.to_string().contains("contract requires USD-SOFR-3M"),
        "{error}"
    );
}
