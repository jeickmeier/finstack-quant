//! PV ↔ reported-cashflow reconciliation for `XccySwap`.
//!
//! Compare the canonical USD price and the production native cashflow
//! report to the same offline USD references. They use quarterly ACT/360
//! coupons at quoted three-month forwards, log-linear OIS discount factors,
//! and 1.10 USD per EUR. The lagged case uses the two Dec 30 fixings.

use finstack_quant_cashflows::CashflowScheduleSource;
use finstack_quant_core::currency::Currency;
use finstack_quant_valuations_core::instruments::NotionalExchange;
use finstack_quant_valuations_core::instruments::cashflow_export::instrument_cashflows;
use finstack_quant_valuations_rates::xccy_swap::XccySwap;

use super::fixtures::*;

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
        NotionalExchange::None,
        Currency::USD,
    );

    let market = market_with_fx();
    let priced = swap.value(&market, base).expect("prices").amount();
    let report = instrument_cashflows(&swap, &market, "2025-01-02", "discounting")
        .expect("coupon cashflows");
    let expected_usd = 5009.617594620475;
    assert_eq!(report.currency, Currency::USD);
    assert!(report.reconciles_with_base_value);
    assert!((priced - expected_usd).abs() < 1e-6 * expected_usd);
    assert!((report.total_pv - expected_usd).abs() < 1e-6 * expected_usd);
    assert!((priced - report.total_pv).abs() < 1e-6 * priced.abs());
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

    let swap = XccySwap::new(
        "XCCY-RECON-LAG",
        usd_leg,
        eur_leg,
        NotionalExchange::None,
        Currency::USD,
    );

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
    let report = instrument_cashflows(&swap, &market, "2025-01-02", "discounting")
        .expect("lagged coupon cashflows");
    let expected_usd = 6298.078739911878;
    assert_eq!(report.currency, Currency::USD);
    assert!(report.reconciles_with_base_value);
    assert!((priced - expected_usd).abs() < 1e-6 * expected_usd);
    assert!((report.total_pv - expected_usd).abs() < 1e-6 * expected_usd);
    assert!((priced - report.total_pv).abs() < 1e-6 * priced.abs());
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
        NotionalExchange::None,
        Currency::GBP,
    );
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
        assert_eq!(
            row.discount_curve_id.as_ref().map(|c| c.as_str()),
            Some(curve)
        );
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
    let swap = XccySwap::new(
        "XCCY-INDEX",
        leg,
        leg_eur_pay(start, end),
        NotionalExchange::None,
        Currency::USD,
    );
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
