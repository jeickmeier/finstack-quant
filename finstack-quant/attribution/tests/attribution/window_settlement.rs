//! Cash settled inside the window, and levels observed inside it (review
//! 2026-12-22, B1, B2 and M1).
//!
//! Total P&L is `V1 - V0 + cash paid`. Each case states the contractual cash
//! by hand and requires every method to add exactly that to the mark-to-market
//! change.

use finstack_quant_attribution::{
    AttributionFactor, AttributionMethod, AttributionRequest, PnlAttribution,
    TaylorAttributionConfig, attribute_pnl, default_waterfall_order,
};
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, VolatilityClock};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::{
    MarketScalar, ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
};
use finstack_quant_core::market_data::surfaces::{
    VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::money::Money;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::commodity::commodity_forward::CommodityForward;
use finstack_quant_valuations::instruments::equity::equity_option::{
    EquityOption, EquityOptionExercise,
};
use finstack_quant_valuations::instruments::fixed_income::fi_trs::FiIndexTotalReturnSwap;
use finstack_quant_valuations::instruments::fx::ndf::Ndf;
use finstack_quant_valuations::instruments::rates::cap_floor::CapFloor;
use std::sync::Arc;
use time::Duration;
use time::macros::date;

pub(super) fn every_method() -> [AttributionMethod; 4] {
    [
        AttributionMethod::Parallel,
        AttributionMethod::Waterfall(default_waterfall_order()),
        AttributionMethod::MetricsBased,
        AttributionMethod::Taylor(TaylorAttributionConfig::default()),
    ]
}

/// Attribute without strict validation, so that a method that cannot measure
/// a move still reports its total.
fn attribute(
    method: &AttributionMethod,
    instrument: &Arc<dyn Instrument>,
    (opening, closing): (&MarketContext, &MarketContext),
    (t0, t1): (Date, Date),
) -> finstack_quant_core::Result<PnlAttribution> {
    let config = FinstackConfig::default();
    let request = AttributionRequest {
        strict_validation: false,
        ..AttributionRequest::new(instrument, opening, closing, t0, t1, &config)
    };
    attribute_pnl(method, &request)
}

fn assert_close(actual: f64, expected: f64, tolerance: f64, label: &str) {
    assert!(
        (actual - expected).abs() <= tolerance,
        "{label}: {actual} vs {expected}"
    );
}

/// The cash that total P&L adds to the change in value.
fn assert_cash(pnl: &PnlAttribution, expected: f64, tolerance: f64, method: &AttributionMethod) {
    let (v0, v1) = (pnl.pv_t0.unwrap().amount(), pnl.pv_t1.unwrap().amount());
    assert_close(
        pnl.total_pnl.amount() - (v1 - v0),
        expected,
        tolerance,
        &format!("{method:?} period cash"),
    );
}

pub(super) fn usd(as_of: Date) -> MarketContext {
    MarketContext::new()
        .insert(DiscountCurve::flat("USD-OIS", as_of, 0.04, DayCount::Act365F).unwrap())
        .unwrap()
}

pub(super) fn price(amount: f64) -> MarketScalar {
    MarketScalar::price(Money::new(amount, Currency::USD).unwrap())
}

pub(super) fn series(id: &str, rows: Vec<(Date, f64)>) -> ScalarTimeSeries {
    ScalarTimeSeries::new(
        id,
        rows,
        None,
        SeriesInterpolation::Step,
        SeriesExtrapolation::Error,
    )
    .unwrap()
}

/// SOFR fixings of 4% on every calendar day through `through`.
fn sofr_fixings(from: Date, through: Date) -> ScalarTimeSeries {
    let days = (through - from).whole_days();
    series(
        "FIXING:USD-SOFR-3M",
        (0..=days)
            .map(|day| (from + Duration::days(day), 0.04))
            .collect(),
    )
}

pub(super) fn flat_vol(
    id: &str,
    as_of: Date,
    vol: f64,
    strikes: &[f64],
    quote_type: VolQuoteType,
) -> VolSurface {
    let row = vec![vol; strikes.len()];
    VolSurface::builder(id)
        .expiry_clock(VolatilityClock::new(as_of, DayCount::Act365F, Default::default()).unwrap())
        .expiries(&[0.001, 1.0, 8.0])
        .secondary_values(strikes)
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(quote_type)
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&row)
        .row(&row)
        .row(&row)
        .build()
        .unwrap()
}

/// A 3% cap on 10m whose caplet fixed at 4% for 3 Jan to 3 Apr 2025.
///
/// The caplet pays 10m x 1% x 90/360 = 25,000 on 3 April, inside the window.
/// Curves, volatility and fixings do not move, so nothing else but two days
/// of carry on a seasoned cap contributes.
#[test]
fn caplet_paid_inside_the_window_is_in_total_pnl() {
    let (t0, t1) = (date!(2025 - 04 - 02), date!(2025 - 04 - 04));
    let market = |as_of: Date| {
        usd(as_of)
            .insert(ForwardCurve::flat("USD-SOFR-3M", as_of, 0.04, DayCount::Act360).unwrap())
            .unwrap()
            .insert_surface(flat_vol(
                "USD-CAPFLOOR-VOL",
                as_of,
                0.0080,
                &[0.005, 0.03, 0.1],
                VolQuoteType::Normal,
            ))
            .insert_series(sofr_fixings(date!(2023 - 12 - 01), as_of))
    };
    let mut cap = CapFloor::example().unwrap();
    cap.vol_type =
        finstack_quant_valuations::instruments::rates::cap_floor::CapFloorVolType::Normal;
    let cap: Arc<dyn Instrument> = Arc::new(cap);
    for method in every_method() {
        let pnl = attribute(&method, &cap, (&market(t0), &market(t1)), (t0, t1)).unwrap();
        assert_cash(&pnl, 25_000.0, 1e-6, &method);
        assert_close(
            pnl.rates_curves_pnl.amount(),
            0.0,
            1e-6,
            &format!("{method:?} rates"),
        );
        assert!(
            pnl.total_pnl.amount().abs() < 100.0,
            "{method:?}: the caplet is not a gain, total {}",
            pnl.total_pnl
        );
    }
}

/// 1,000 calls struck at 100 expire on 14 March with the spot at 115 and pay
/// 15,000 that day. The position is worth nothing on 17 March.
#[test]
fn exercised_option_paid_inside_the_window_is_in_total_pnl() {
    let (t0, expiry, t1) = (
        date!(2025 - 03 - 13),
        date!(2025 - 03 - 14),
        date!(2025 - 03 - 17),
    );
    let market = |as_of: Date, spot: f64| {
        usd(as_of)
            .insert_surface(flat_vol(
                "EQUITY-VOL",
                as_of,
                0.2,
                &[50.0, 100.0, 150.0],
                VolQuoteType::BlackLognormal,
            ))
            .insert_price("EQUITY-SPOT", price(spot))
    };
    let mut option = EquityOption::example().unwrap();
    option.strike = 100.0;
    option.quantity = 1_000.0;
    option.expiry = expiry;
    option.div_yield_id = None;
    let mut exercise = EquityOptionExercise::new(expiry, 115.0, expiry, true);
    exercise.discharged = true;
    option.exercise = Some(exercise);
    let option: Arc<dyn Instrument> = Arc::new(option);
    let opening = market(t0, 110.0);
    let closing = market(t1, 116.0);
    assert_eq!(option.value(&closing, t1).unwrap().amount(), 0.0);
    let settled_cash = finstack_quant_valuations::metrics::collect_period_cash(
        option.as_ref(),
        &closing.clone().with_fixings_known_through(t1),
        t0,
        t1,
        Currency::USD,
    )
    .unwrap()
    .total
    .amount();
    assert_close(settled_cash, 15_000.0, 1e-6, "realized exercise cash");
    // Per VALUATIONS-EQUITY-06 §6, held-market carry across expiry must not
    // synthesize an exercise observation when none existed at t0.
    for method in [
        AttributionMethod::Parallel,
        AttributionMethod::Waterfall(default_waterfall_order()),
        AttributionMethod::MetricsBased,
    ] {
        let err = attribute(&method, &option, (&opening, &closing), (t0, t1))
            .expect_err("held-market roll across EquityOption expiry must fail closed");
        assert!(
            err.to_string()
                .contains("requires an exercise/expiry observation"),
            "{method:?}: unexpected error {err}"
        );
    }
    let taylor = attribute(
        &AttributionMethod::Taylor(TaylorAttributionConfig::default()),
        &option,
        (&opening, &closing),
        (t0, t1),
    )
    .unwrap();
    assert!(
        taylor.result_invalid,
        "Taylor horizon across expiry must invalidate"
    );
    assert!(
        taylor
            .meta
            .notes
            .iter()
            .any(|n| n.contains("requires an exercise/expiry observation")),
        "unexpected notes: {:?}",
        taylor.meta.notes
    );
}

fn wti_forward(maturity: Date, settlement_days: u32) -> Arc<dyn Instrument> {
    let mut forward = CommodityForward::example().unwrap();
    forward.maturity = maturity;
    forward.spot_id = Some("CLS".into());
    forward.contract_price = 65.0;
    forward.settlement_days = Some(settlement_days);
    Arc::new(forward)
}

/// 1,000 barrels bought at 65 deliver on 14 March at an 80 fixing and pay
/// 15,000. At a 70 spot and 4% the forward opens at
/// 70,000 - 65,000 exp(-0.04/365) = 5,007.122897368, so it made 9,992.877103.
/// The carry is the drift of the opening forward price, 70 exp(0.04/365), to
/// delivery, and the rest is the spot's rise to the fixing.
///
/// The metrics-based method is left out: it needs the bucketed risk of the
/// declared forward curve, which this spot-based market does not have.
#[test]
fn commodity_forward_settles_at_the_recorded_fixing() {
    let (t0, delivery, t1) = (
        date!(2025 - 03 - 13),
        date!(2025 - 03 - 14),
        date!(2025 - 03 - 17),
    );
    let past = (date!(2025 - 03 - 03), 69.0);
    let opening = usd(t0)
        .insert_price("CLS", price(70.0))
        .insert_series(series("FIXING:CLS", vec![past]));
    let closing = usd(t1)
        .insert_price("CLS", price(82.0))
        .insert_series(series("FIXING:CLS", vec![past, (delivery, 80.0)]));
    let forward = wti_forward(delivery, 0);
    for method in [
        AttributionMethod::Parallel,
        AttributionMethod::Waterfall(default_waterfall_order()),
        AttributionMethod::Taylor(TaylorAttributionConfig::default()),
    ] {
        let pnl = attribute(&method, &forward, (&opening, &closing), (t0, t1)).unwrap();
        assert_cash(&pnl, 15_000.0, 1e-6, &method);
        assert_close(
            pnl.total_pnl.amount(),
            9_992.877102632,
            1e-6,
            &format!("{method:?} total"),
        );
        assert_close(
            pnl.rates_curves_pnl.amount(),
            0.0,
            1e-6,
            &format!("{method:?} rates"),
        );
        assert_close(
            pnl.market_scalars_pnl.amount(),
            9_992.328346766,
            1e-6,
            &format!("{method:?} scalars"),
        );
        assert_close(
            pnl.carry.amount(),
            0.548755865,
            1e-6,
            &format!("{method:?} carry"),
        );
        assert_close(
            pnl.residual.amount(),
            0.0,
            1e-6,
            &format!("{method:?} residual"),
        );
    }
}

/// The same forward delivered on the closing date reads the closing spot of
/// 80. The move from the opening forward price belongs to market scalars once:
/// 1,000 (80 - 70 exp(0.04/365)) = 9,992.328346766. No rate moved.
#[test]
fn delivery_on_the_closing_date_is_a_scalar_move_only() {
    let (t0, t1) = (date!(2025 - 03 - 13), date!(2025 - 03 - 14));
    let opening = usd(t0).insert_price("CLS", price(70.0));
    let closing = usd(t1).insert_price("CLS", price(80.0));
    let forward = wti_forward(t1, 0);
    for method in [
        AttributionMethod::Parallel,
        AttributionMethod::Waterfall(default_waterfall_order()),
        AttributionMethod::Taylor(TaylorAttributionConfig::default()),
    ] {
        let pnl = attribute(&method, &forward, (&opening, &closing), (t0, t1)).unwrap();
        for (label, actual, expected) in [
            ("scalars", pnl.market_scalars_pnl.amount(), 9_992.328346766),
            ("rates", pnl.rates_curves_pnl.amount(), 0.0),
            ("residual", pnl.residual.amount(), 0.0),
        ] {
            assert_close(actual, expected, 1e-6, &format!("{method:?} {label}"));
        }
    }
}

/// A 5m bond-index swap resets on 1 July at 104, against 101 on 1 April and
/// 102 at the opening. The receiver collects 5m x (104/101 - 1) less 91 days
/// of 4% + 100 bp: 148,514.851485 - 63,194.444444 = 85,320.407041.
#[test]
fn index_swap_period_settles_at_the_recorded_level() {
    let (t0, reset, t1) = (
        date!(2024 - 06 - 28),
        date!(2024 - 07 - 01),
        date!(2024 - 07 - 02),
    );
    let past = [
        (date!(2024 - 01 - 01), 100.0),
        (date!(2024 - 04 - 01), 101.0),
    ];
    let market = |as_of: Date, level: f64, levels: Vec<(Date, f64)>| {
        usd(as_of)
            .insert(ForwardCurve::flat("USD-SOFR-3M", as_of, 0.04, DayCount::Act360).unwrap())
            .unwrap()
            .insert_price("US-CORP-INDEX", MarketScalar::unitless(level).unwrap())
            .insert_price("US-CORP-YIELD", MarketScalar::unitless(0.05).unwrap())
            .insert_price("US-CORP-DURATION", MarketScalar::unitless(6.0).unwrap())
            .insert_price(
                "US-CORP-SPREAD-DURATION",
                MarketScalar::unitless(6.0).unwrap(),
            )
            .insert_series(series("LEVELS", levels))
            .insert_series(sofr_fixings(date!(2023 - 12 - 28), as_of))
    };
    let opening = market(t0, 102.0, past.to_vec());
    let closing = market(t1, 105.0, [past[0], past[1], (reset, 104.0)].to_vec());
    let mut swap = FiIndexTotalReturnSwap::example().unwrap();
    swap.initial_level = Some(100.0);
    swap.fixing_series_id = Some("LEVELS".into());
    let swap: Arc<dyn Instrument> = Arc::new(swap);
    for method in every_method() {
        let pnl = attribute(&method, &swap, (&opening, &closing), (t0, t1)).unwrap();
        assert_cash(&pnl, 85_320.407040704, 1e-6, &method);
        assert_close(
            pnl.rates_curves_pnl.amount(),
            0.0,
            1e-6,
            &format!("{method:?} rates"),
        );
    }
    // The index level has no sensitivity metric, so the metrics-based method
    // must say that it left the move out.
    let metrics = attribute(
        &AttributionMethod::MetricsBased,
        &swap,
        (&opening, &closing),
        (t0, t1),
    )
    .unwrap();
    assert!(metrics.result_invalid);
    assert!(
        metrics
            .meta
            .notes
            .iter()
            .any(|note| note.starts_with("Market scalar 'US-CORP-INDEX' moved")),
        "{:?}",
        metrics.meta.notes
    );
}

/// A CNY forward fixed on 13 March and paid on 15 March cannot be attributed
/// to 17 March without its fixing. It used to report 3.22 of P&L.
#[test]
fn a_settled_forward_without_its_fixing_is_an_error() {
    let (t0, t1) = (date!(2025 - 03 - 12), date!(2025 - 03 - 17));
    let forward: Arc<dyn Instrument> = Arc::new(Ndf::example().unwrap());
    for method in every_method() {
        let error = attribute(&method, &forward, (&usd(t0), &usd(t1)), (t0, t1))
            .expect_err("the fixing decides the cash");
        assert!(error.to_string().contains("fixing"), "{method:?}: {error}");
    }
}

/// Factors named by the waterfall steps, in order.
#[test]
fn waterfall_books_the_fixing_surprise_in_the_scalar_step() {
    let (t0, delivery, t1) = (
        date!(2025 - 03 - 13),
        date!(2025 - 03 - 14),
        date!(2025 - 03 - 17),
    );
    let opening = usd(t0).insert_price("CLS", price(70.0));
    let closing = usd(t1)
        .insert_price("CLS", price(82.0))
        .insert_series(series("FIXING:CLS", vec![(delivery, 80.0)]));
    let pnl = attribute(
        &AttributionMethod::Waterfall(vec![
            AttributionFactor::Carry,
            AttributionFactor::MarketScalars,
            AttributionFactor::RatesCurves,
        ]),
        &wti_forward(delivery, 0),
        (&opening, &closing),
        (t0, t1),
    )
    .unwrap();
    assert_close(
        pnl.market_scalars_pnl.amount(),
        9_992.328346766,
        1e-6,
        "scalars",
    );
    assert_close(pnl.residual.amount(), 0.0, 1e-6, "residual");
}

/// A scenario horizon publishes no fixing, so the forward pays its opening
/// projection 1,000 (70 exp(0.04/365) - 65) = 5,007.671653234 and earns only
/// the 0.548755865 of carry. The same window on a recorded close is an error,
/// because the fixing that decides the cash is missing.
#[test]
fn a_simulated_horizon_pays_the_opening_projection() {
    let (t0, delivery, t1) = (
        date!(2025 - 03 - 13),
        date!(2025 - 03 - 14),
        date!(2025 - 03 - 17),
    );
    let opening = usd(t0).insert_price("CLS", price(70.0));
    let closing = usd(t1).insert_price("CLS", price(70.0));
    let forward = wti_forward(delivery, 0);
    let config = FinstackConfig::default();
    for method in [
        AttributionMethod::Parallel,
        AttributionMethod::Waterfall(default_waterfall_order()),
        AttributionMethod::Taylor(TaylorAttributionConfig::default()),
    ] {
        let request = AttributionRequest {
            strict_validation: false,
            simulated_closing: true,
            ..AttributionRequest::new(&forward, &opening, &closing, t0, t1, &config)
        };
        let pnl = attribute_pnl(&method, &request).unwrap();
        assert_cash(&pnl, 5_007.671653234, 1e-6, &method);
        assert_close(
            pnl.total_pnl.amount(),
            0.548755865,
            1e-6,
            &format!("{method:?} total"),
        );
        assert_close(
            pnl.carry.amount(),
            0.548755865,
            1e-6,
            &format!("{method:?} carry"),
        );
        let recorded = AttributionRequest {
            simulated_closing: false,
            ..request
        };
        assert!(attribute_pnl(&method, &recorded).is_err(), "{method:?}");
    }
}
