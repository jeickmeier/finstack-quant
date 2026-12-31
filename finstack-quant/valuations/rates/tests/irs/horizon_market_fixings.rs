//! Horizon metrics (theta, carry decomposition, iterative breakeven) hold
//! crossed coupon fixings at their as-of values across the horizon.
//!
//! Offline references use the USD 10M annual ACT/360 coupons and a
//! simple 4% overnight strip, including weekend and holiday intervals.
//! February 3 has 333 ACT/365F days left to payment. No payments
//! occur over either horizon.

use finstack_quant_cashflows::builder::FloatingLegCompounding;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DateExt, DayCount, StubKind, Tenor, calendar_by_id_strict,
};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::PayReceive;
use finstack_quant_valuations_core::instruments::{
    BreakevenConfig, BreakevenMode, BreakevenTarget, Instrument, PricingOptions,
};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_rates::irs::InterestRateSwap;
use finstack_quant_valuations_rates::{FixedLegSpec, FloatLegSpec};
use std::collections::HashMap;
use time::macros::date;

const SOFR: f64 = 0.04;

fn usny_business_days(from: Date, through: Date) -> Vec<Date> {
    let calendar = calendar_by_id_strict("usny").expect("USNY calendar");
    let mut days = Vec::new();
    let mut day = from;
    while day <= through {
        if calendar.is_business_day(day).expect("calendar lookup") {
            days.push(day);
        }
        day = day.next_day().expect("next day");
    }
    days
}

fn sofr_fixings(from: Date, through: Date) -> ScalarTimeSeries {
    let observations = usny_business_days(from, through)
        .into_iter()
        .map(|day| (day, SOFR))
        .collect();
    ScalarTimeSeries::new(
        "FIXING:USD-SOFR",
        observations,
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .expect("fixings")
}

/// Receive-fixed 1Y SOFR OIS swap valued inside its first accrual period.
fn seasoned_ois_swap(start: Date) -> InterestRateSwap {
    let end = start.add_months(12).expect("swap end");
    InterestRateSwap::builder()
        .id("THETA-SOFR-OIS".into())
        .notional(Money::new(10_000_000.0, Currency::USD).expect("notional"))
        .side(PayReceive::Receive)
        .fixed_leg(FixedLegSpec {
            discount_curve_id: "USD-OIS".into(),
            rate: rust_decimal::Decimal::try_from(0.045).expect("rate"),
            frequency: Tenor::annual(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: Some("usny".into()),
            start,
            end,
            payment_lag_days: 0,
            end_of_month: false,
            stub: StubKind::ShortFront,
        })
        .float_leg(FloatLegSpec {
            discount_curve_id: "USD-OIS".into(),
            index_id: "USD-SOFR".into(),
            forward_curve_id: "USD-SOFR".into(),
            frequency: Tenor::annual(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: Some("usny".into()),
            start,
            end,
            compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
            payment_lag_days: 0,
            end_of_month: false,
            spread_bp: rust_decimal::Decimal::ZERO,
            fixing_calendar_id: Some("usny".into()),
            stub: StubKind::ShortFront,
            reset_lag_days: 0,
        })
        .build()
        .expect("swap")
}

fn sofr_market(as_of: Date, fixings_from: Date) -> MarketContext {
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (5.0, 0.818_730_753_077_981_8)])
        .interp(InterpStyle::LogLinear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount");
    // Tabulated overnight discount factors from a simple 4% SOFR
    // strip on the USNY calendar, ACT/360 from Feb 3, 2025.
    let data: serde_json::Value =
        serde_json::from_str(include_str!("validation/ois_reference.json")).unwrap();
    let knots: Vec<(f64, f64)> =
        serde_json::from_value(data["horizon_projection"].clone()).unwrap();
    let forward = ForwardCurve::builder("USD-SOFR")
        .base_date(as_of)
        .day_count(DayCount::Act360)
        .knots(knots)
        .interp(InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("forward");
    let history_end = as_of.previous_day().expect("previous day");
    MarketContext::new()
        .insert(discount)
        .expect("insert market curve")
        .insert(forward)
        .expect("insert market curve")
        .insert_series(sofr_fixings(fixings_from, history_end))
        .with_published_fixings(as_of, vec!["USD-SOFR".into()])
        .expect("as-of SOFR release")
}

fn theta(instrument: &dyn Instrument, market: &MarketContext, as_of: Date) -> f64 {
    instrument
        .price_with_metrics(market, as_of, &[MetricId::Theta], PricingOptions::default())
        .expect("theta")
        .get_measures()["theta"]
}

#[test]
fn ois_swap_theta_observes_crossed_sofr_fixings_at_the_as_of_forward() {
    let start = date!(2025 - 01 - 02);
    let as_of = date!(2025 - 02 - 03);
    let market = sofr_market(as_of, start);
    for (period, rolled, expected) in [
        ("1D", date!(2025 - 02 - 04), 4.480_820_556_091_203),
        ("1M", date!(2025 - 03 - 03), 125.648_778_632_217_73),
    ] {
        let mut swap = seasoned_ois_swap(start);
        swap.metric_pricing_overrides.theta_period = Some(Tenor::parse(period).expect("tenor"));

        // Tuesday's release makes Monday's SOFR fixing observable.
        let closing = market
            .roll_fixing_publications(as_of, rolled)
            .condition(rolled)
            .expect("condition");
        let missing = swap.value(&closing, rolled).expect_err("crossed fixing");
        assert!(
            missing
                .to_string()
                .contains("Missing fixing for 'USD-SOFR' on 2025-02-03")
        );

        let actual = theta(&swap, &market, as_of);
        assert!(actual.is_finite(), "{period}: theta {actual}");
        assert!(
            (actual - expected).abs() < 1e-6,
            "{period}: theta {actual}, expected {expected}"
        );
    }
}

fn metrics(
    instrument: &dyn Instrument,
    market: &MarketContext,
    as_of: Date,
    ids: &[MetricId],
) -> HashMap<MetricId, f64> {
    let result = instrument
        .price_with_metrics(market, as_of, ids, PricingOptions::default())
        .expect("metrics");
    ids.iter()
        .map(|id| {
            let value = *result
                .get_measures()
                .get(id.as_str())
                .unwrap_or_else(|| panic!("{id} missing"));
            (id.clone(), value)
        })
        .collect()
}

#[test]
fn ois_swap_carry_decomposition_observes_crossed_sofr_fixings_at_the_as_of_forward() {
    let start = date!(2025 - 01 - 02);
    let as_of = date!(2025 - 02 - 03);
    let market = sofr_market(as_of, start);
    for (period, rolled, expected) in [
        ("1D", date!(2025 - 02 - 04), 4.480_820_556_091_203),
        ("1M", date!(2025 - 03 - 03), 125.648_778_632_217_73),
    ] {
        let mut swap = seasoned_ois_swap(start);
        swap.metric_pricing_overrides.theta_period = Some(Tenor::parse(period).expect("tenor"));

        // Carry reprices on the unrolled curves after the horizon's SOFR release.
        let closing = market.roll_fixing_publications(as_of, rolled);
        let missing = swap.value(&closing, rolled).expect_err("crossed fixing");
        assert!(
            missing
                .to_string()
                .contains("Missing fixing for 'USD-SOFR' on 2025-02-03")
        );

        // Record 13 §7: IRS has no YieldClock so carry decomposition is
        // explicitly unpartitioned (CarryTotal, CouponIncome, FundingCost,
        // CarryPeriodDays; PullToPar and RollDown remain unavailable).
        let result = swap
            .price_with_metrics(
                &market,
                as_of,
                &[
                    MetricId::CarryTotal,
                    MetricId::CouponIncome,
                    MetricId::FundingCost,
                    MetricId::CarryPeriodDays,
                ],
                PricingOptions::default(),
            )
            .expect("unpartitioned carry metrics");
        let measures = result.get_measures();
        assert_eq!(measures[MetricId::CouponIncome.as_str()], 0.0);
        assert_eq!(measures[MetricId::FundingCost.as_str()], 0.0);
        assert!(!measures.contains_key(MetricId::PullToPar.as_str()));
        assert!(!measures.contains_key(MetricId::RollDown.as_str()));
        assert!(!measures.contains_key(MetricId::ThetaPeriodDays.as_str()));
        assert_eq!(
            measures[MetricId::CarryPeriodDays.as_str()],
            (rolled - as_of).whole_days() as f64
        );
        let actual = measures[MetricId::CarryTotal.as_str()];
        assert!(
            (actual - expected).abs() < 1e-6,
            "{period} carry_total: {actual}"
        );
    }
}

#[test]
fn ois_swap_iterative_breakeven_observes_crossed_sofr_fixings_at_the_as_of_forward() {
    let start = date!(2025 - 01 - 02);
    let as_of = date!(2025 - 02 - 03);
    let rolled = date!(2025 - 03 - 03);
    let market = sofr_market(as_of, start);
    let mut swap = seasoned_ois_swap(start);
    swap.metric_pricing_overrides = swap
        .metric_pricing_overrides
        .clone()
        .with_theta_period(Tenor::monthly())
        .with_breakeven_config(BreakevenConfig {
            target: BreakevenTarget::Ytm,
            mode: BreakevenMode::Iterative,
        });
    let closing = market.roll_fixing_publications(as_of, rolled);
    assert!(
        swap.value(&closing, rolled).is_err(),
        "the horizon must cross an unpublished SOFR fixing"
    );

    let m = metrics(
        &swap,
        &market,
        as_of,
        &[MetricId::Dv01, MetricId::CarryTotal, MetricId::Breakeven],
    );
    let breakeven = m[&MetricId::Breakeven];
    // Independent root of PV_rolled(delta) == PV_as_of (`ois_reference.py::horizon_breakeven`):
    // before 2025-03-03 SOFR observations are locked at 4%, while the remaining 305 days
    // (209 business intervals) shift continuously on both ACT/360 projection and ACT/365F
    // discount curves. The 250-term daily compounding product introduces ~1e-7 USD
    // (~1.1e-10 bp at ~857 USD/bp), safely within the 1e-9 bp tolerance.
    assert!((m[&MetricId::CarryTotal] - 125.648_778_632_217_73).abs() < 1e-6);
    assert!(
        (breakeven - 0.146_665_467_473_620_97).abs() < 1e-9,
        "breakeven={breakeven}"
    );
}
