//! Exchange settlement tests for arithmetic and compounded overnight futures.

use finstack_quant_cashflows::builder::FloatingLegCompounding;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
use finstack_quant_core::market_data::term_structures::ForwardCurve;
use finstack_quant_valuations_core::instruments::{ListedFutureTerms, Position};
use finstack_quant_valuations_rates::ir_future::{FutureContractSpecs, InterestRateFuture};
use time::macros::date;

fn flat_forward(id: &str, as_of: Date, rate: f64, day_count: DayCount) -> ForwardCurve {
    ForwardCurve::flat(id, as_of, rate, day_count).expect("forward curve")
}

fn overnight_future(
    id: &str,
    currency: Currency,
    curve_id: &str,
    start: Date,
    end: Date,
    day_count: DayCount,
    compounding: FloatingLegCompounding,
) -> InterestRateFuture {
    InterestRateFuture::builder()
        .id(id.into())
        .terms(
            ListedFutureTerms::new(1.0, 2_500.0, currency, 95.0, end, end, Position::Long)
                .expect("terms"),
        )
        .fixing_date(end)
        .period_start(start)
        .period_end(end)
        .day_count(day_count)
        .contract_specs(FutureContractSpecs {
            convexity_adjustment: Some(0.0),
            ..FutureContractSpecs::default()
        })
        .discount_curve_id("UNUSED-DISCOUNT".into())
        .forward_curve_id(curve_id.into())
        .compounding(compounding)
        .index_id(curve_id.into())
        .attributes(Default::default())
        .build()
        .expect("overnight future")
}

#[test]
fn one_month_sofr_uses_calendar_day_weighted_arithmetic_average() {
    let start = date!(2025 - 01 - 02);
    let end = date!(2025 - 01 - 07);
    let as_of = end;
    let curve_id = "USD-SOFR";
    let future = overnight_future(
        "CME-SR1-JAN25",
        Currency::USD,
        curve_id,
        start,
        end,
        DayCount::Act360,
        FloatingLegCompounding::SimpleAverage,
    );
    let fixings = ScalarTimeSeries::new(
        "FIXING:USD-SOFR",
        vec![
            (date!(2025 - 01 - 02), 0.04),
            (date!(2025 - 01 - 03), 0.05),
            (date!(2025 - 01 - 06), 0.06),
        ],
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .expect("fixings");
    let market = MarketContext::new()
        .insert(flat_forward(curve_id, as_of, 0.10, DayCount::Act360))
        .expect("insert market curve")
        .insert_series(fixings)
        .with_published_fixings(as_of, vec![curve_id.into()])
        .expect("same-day release");

    let rate = future
        .model_settlement_rate(&market, as_of)
        .expect("settlement rate");
    let expected = (0.04 + 3.0 * 0.05 + 0.06) / 5.0;
    assert!((rate - expected).abs() < 1.0e-14);
}

#[test]
fn one_month_sofr_carries_the_prior_fixing_when_month_starts_on_weekend() {
    let start = date!(2025 - 02 - 01);
    let end = date!(2025 - 02 - 04);
    let as_of = end;
    let curve_id = "USD-SOFR";
    let future = overnight_future(
        "CME-SR1-FEB25",
        Currency::USD,
        curve_id,
        start,
        end,
        DayCount::Act360,
        FloatingLegCompounding::SimpleAverage,
    );
    let fixings = ScalarTimeSeries::new(
        "FIXING:USD-SOFR",
        vec![(date!(2025 - 01 - 31), 0.04), (date!(2025 - 02 - 03), 0.06)],
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .expect("fixings");
    let market = MarketContext::new()
        .insert(flat_forward(curve_id, as_of, 0.10, DayCount::Act360))
        .expect("insert market curve")
        .insert_series(fixings)
        .with_published_fixings(as_of, vec![curve_id.into()])
        .expect("same-day release");

    let rate = future
        .model_settlement_rate(&market, as_of)
        .expect("settlement rate");
    let expected = (2.0 * 0.04 + 0.06) / 3.0;
    assert!((rate - expected).abs() < 1.0e-14);
}

#[test]
fn corra_compounds_on_actual_365_with_weekend_weights() {
    let start = date!(2025 - 01 - 02);
    let end = date!(2025 - 01 - 07);
    let as_of = end;
    let curve_id = "CAD-CORRA";
    let future = overnight_future(
        "MX-COA-JAN25",
        Currency::CAD,
        curve_id,
        start,
        end,
        DayCount::Act365F,
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
    );
    let fixings = ScalarTimeSeries::new(
        "FIXING:CAD-CORRA",
        vec![
            (date!(2025 - 01 - 02), 0.04),
            (date!(2025 - 01 - 03), 0.05),
            (date!(2025 - 01 - 06), 0.06),
        ],
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .expect("fixings");
    let market = MarketContext::new()
        .insert(flat_forward(curve_id, as_of, 0.10, DayCount::Act365F))
        .expect("insert market curve")
        .insert_series(fixings)
        .with_published_fixings(as_of, vec![curve_id.into()])
        .expect("same-day release");

    let rate = future
        .model_settlement_rate(&market, as_of)
        .expect("settlement rate");
    let factor = (1.0 + 0.04 / 365.0) * (1.0 + 0.05 * 3.0 / 365.0) * (1.0 + 0.06 / 365.0);
    let expected = (factor - 1.0) * 365.0 / 5.0;
    assert!((rate - expected).abs() < 1.0e-14);
}

#[test]
fn seasoned_overnight_future_requires_every_published_fixing() {
    let start = date!(2025 - 01 - 02);
    let end = date!(2025 - 01 - 07);
    let as_of = date!(2025 - 01 - 06);
    let curve_id = "USD-SOFR";
    let future = overnight_future(
        "CME-SR1-MISSING",
        Currency::USD,
        curve_id,
        start,
        end,
        DayCount::Act360,
        FloatingLegCompounding::SimpleAverage,
    );
    let incomplete = ScalarTimeSeries::new(
        "FIXING:USD-SOFR",
        vec![(date!(2025 - 01 - 02), 0.04)],
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .expect("fixings");
    let market = MarketContext::new()
        .insert(flat_forward(curve_id, as_of, 0.05, DayCount::Act360))
        .expect("insert market curve")
        .insert_series(incomplete);

    // Friday's SOFR is released on Monday. Before release the Friday observation
    // is still projected, even though its accrual interval has already elapsed.
    let before = future
        .model_settlement_rate(&market, as_of)
        .expect("Friday remains projectable on Monday before the release");
    assert!(before.is_finite());
    let published = market
        .with_published_fixings(as_of, vec![curve_id.into()])
        .expect("Monday SOFR release");
    let error = future
        .model_settlement_rate(&published, as_of)
        .expect_err("missing Friday fixing must fail after Monday's release");
    assert!(error.to_string().contains("2025-01-03"));
}

#[test]
fn realized_arithmetic_observations_drop_out_of_forward_risk() {
    let start = date!(2025 - 01 - 02);
    let end = date!(2025 - 01 - 07);
    let as_of = date!(2025 - 01 - 03);
    let curve_id = "USD-SOFR";
    let future = overnight_future(
        "CME-SR1-PARTIAL",
        Currency::USD,
        curve_id,
        start,
        end,
        DayCount::Act360,
        FloatingLegCompounding::SimpleAverage,
    );
    let fixings = ScalarTimeSeries::new(
        "FIXING:USD-SOFR",
        vec![(date!(2025 - 01 - 02), 0.04)],
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .expect("fixings");
    let simple_forward = |rate: f64| {
        let mon = date!(2025 - 01 - 06);
        let f0 = 1.0;
        let f1 = f0 / (1.0 + rate * 3.0 / 360.0);
        let f2 = f1 / (1.0 + rate * 1.0 / 360.0);
        ForwardCurve::from_dates(
            curve_id,
            as_of,
            &[(as_of, f0), (mon, f1), (end, f2)],
            DayCount::Act360,
            finstack_quant_core::math::interp::InterpStyle::LogLinear,
            finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
            None,
        )
        .expect("simple forward curve")
    };
    let low = MarketContext::new()
        .insert(simple_forward(0.03))
        .expect("insert market curve")
        .insert_series(fixings.clone())
        .with_published_fixings(as_of, vec![curve_id.into()])
        .expect("same-day release");
    let high = MarketContext::new()
        .insert(simple_forward(0.05))
        .expect("insert market curve")
        .insert_series(fixings)
        .with_published_fixings(as_of, vec![curve_id.into()])
        .expect("same-day release");

    let low_rate = future
        .model_settlement_rate(&low, as_of)
        .expect("low projection");
    let high_rate = future
        .model_settlement_rate(&high, as_of)
        .expect("high projection");
    assert!((high_rate - low_rate - 0.02 * 4.0 / 5.0).abs() < 1.0e-12);
}
