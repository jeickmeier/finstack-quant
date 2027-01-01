//! Period cash at the realized fixing (audit 2026-12-06, Q9).
//!
//! A floating coupon that resets AND pays inside the attribution window is
//! cash the holder actually received at the fixing published by T1. The
//! total-return P&L must add that realized amount, not the coupon projected
//! from the T0 forward curve. Carry keeps the projected coupon; the
//! difference is a rate-fixing move and lands in rates.

use finstack_quant_attribution::{
    AttributionMethod, AttributionRequest, TaylorAttributionConfig, attribute_pnl,
};
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::{
    ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
};
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::math::Compounding;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::Money;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::fixed_income::bond::{
    CashflowSpec, FloatingBondParams,
};
use std::sync::Arc;
use time::macros::date;

const INDEX: &str = "USD-SOFR-3M";

fn market(base: time::Date) -> MarketContext {
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(base)
        .day_count(DayCount::Act365F)
        .knots([
            (0.0, 1.0),
            (1.0, 0.9607894391523232),
            (5.0, 0.8187307530779818),
        ])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    MarketContext::new()
        .insert(discount)
        .unwrap()
        .insert(ForwardCurve::flat(INDEX, base, 0.03, DayCount::Act360).unwrap())
        .unwrap()
}

#[test]
fn coupon_resetting_and_paying_inside_the_window_uses_the_realized_fixing() {
    let as_of_t0 = date!(2024 - 09 - 30);
    let reset = date!(2024 - 10 - 02);
    let as_of_t1 = date!(2025 - 01 - 03);
    let mut bond =
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::floating_with_convention(
            FloatingBondParams {
                id: "FRN-IN-WINDOW".into(),
                notional: Money::from((1_000_000_i64, Currency::USD)),
                forward_curve_id: INDEX.into(),
                spread_bp: 0.into(),
                issue_date: reset,
                maturity: date!(2026 - 01 - 02),
                frequency: Tenor::quarterly(),
                quote_compounding: Compounding::QUARTERLY,
                day_count: DayCount::Act360,
                discount_curve_id: "USD-OIS".into(),
            },
            finstack_quant_valuations::instruments::fixed_income::BondConvention::UsCorporate,
        )
        .unwrap();
    // Under VALUATIONS-BONDS-02 §1, T+1 on 2024-09-30 resolves to 2024-10-01;
    // give the bond T+2 so settlement lands on issue_date (2024-10-02) rather
    // than triggering pre-issue rejection.
    bond.settlement_convention = Some(
        finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
            settlement_days: 2,
            settlement_calendar_id: Some("usny".into()),
            ex_coupon_days: 0,
            ex_coupon_after_record: false,
            ex_coupon_calendar_id: Some("usny".into()),
        },
    );
    let CashflowSpec::Floating(spec) = &mut bond.cashflow_spec else {
        unreachable!()
    };
    spec.rate_spec.reset_lag_days = 0;
    let instrument: Arc<dyn Instrument> = Arc::new(bond);

    let market_t0 = market(as_of_t0).insert_series(
        ScalarTimeSeries::new(
            "FIXING:USD-SOFR-3M",
            vec![],
            Some(Currency::USD),
            SeriesInterpolation::Step,
            SeriesExtrapolation::Error,
        )
        .unwrap(),
    );
    // The 2024-10-02 fixing published at 7.5%, far from the 3% projection.
    let mut market_t1 = market(as_of_t1);
    market_t1
        .insert_fixing(
            INDEX,
            ScalarTimeSeries::new(
                "FIXING:USD-SOFR-3M",
                vec![(reset, 0.075), (date!(2025 - 01 - 02), 0.03)],
                None,
                SeriesInterpolation::Step,
                SeriesExtrapolation::Error,
            )
            .unwrap(),
        )
        .unwrap();
    let market_t1 = market_t1
        .with_published_fixings(date!(2025 - 01 - 02), vec![INDEX.into()])
        .unwrap();

    // Offline ACT/360 quarterly SOFR ledger. The first 92 days pay
    // 7.5%, the next 90 pay 3%, remaining resets use the 3% continuous
    // curve. T+2 US index tenors are 94, 91, 94, 92 and 92 days.
    // Discount separate cashflows at 4% continuous ACT/365F.
    let opening = instrument.value(&market_t0, as_of_t0).unwrap();
    let closing = instrument.value(&market_t1, as_of_t1).unwrap();
    assert!(
        (opening.amount() - 988_037.33037245).abs() < 1e-6,
        "{opening:?} {closing:?}"
    );
    assert!((closing.amount() - 990_651.629108823).abs() < 1e-6);
    let realized_market = market_t1.clone().with_fixings_known_through(as_of_t1);
    let cash = finstack_quant_valuations::metrics::collect_period_cash(
        instrument.as_ref(),
        &realized_market,
        as_of_t0,
        as_of_t1,
        Currency::USD,
    )
    .unwrap();
    assert!(
        (cash.income.amount() - 19_166.666666667).abs() < 1e-6,
        "{cash:?}"
    );
    assert!((cash.total.amount() - 19_166.666666667).abs() < 1e-6);
    let config = FinstackConfig::default();
    let request = AttributionRequest::new(
        &instrument,
        &market_t0,
        &market_t1,
        as_of_t0,
        as_of_t1,
        &config,
    );
    // The realized cash surprise is USD 19,166.666667 less the
    // projected USD 7,696.773004. The three revaluation paths also
    // capture the USD -28.232806 PV impact of January's new fixing.
    // The opening metrics have no sensitivity to the new publication.
    for (method, rates_reference) in [
        (AttributionMethod::Parallel, 11_441.660856215),
        (
            AttributionMethod::Waterfall(finstack_quant_attribution::default_waterfall_order()),
            11_441.660856215,
        ),
        (
            AttributionMethod::Taylor(TaylorAttributionConfig::default()),
            11_441.660856215,
        ),
        (AttributionMethod::MetricsBased, 11_469.893662572),
    ] {
        let pnl = attribute_pnl(&method, &request)
            .unwrap_or_else(|e| panic!("{method:?} with an in-window reset: {e}"));
        let mtm = pnl.mark_to_market_pnl.expect("raw endpoint P&L").amount();
        assert!((mtm - 2_614.298736373).abs() < 1e-6);
        assert!((pnl.total_pnl.amount() - 21_780.96540304).abs() < 1e-6);
        let rates = pnl.rates_curves_pnl.amount();
        assert!(
            (rates - rates_reference).abs() < 1e-6,
            "{method:?}: {rates}"
        );
    }
}
