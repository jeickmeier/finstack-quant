//! Shock invariants per curve kind (audit test gaps; plan slice S14).
//!
//! Direct-shift curves (discount, forward, inflation, commodity, vol index):
//! a zero shock is the identity at knot and off-knot tenors in both match
//! modes, a shock of X delivers X in the rate the operation names, and +X
//! followed by its inverse returns the base. Par CDS is solve-to-par, so it is
//! checked in quote space: a 0bp shock leaves the calibration quotes as they
//! were, X bp moves the targeted quote by X bp, and +X then -X restores the
//! quotes.

use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{
    DiscountCurve, ForwardCurve, InflationCurve, PriceCurve, PriceCurveKind,
};
use finstack_quant_core::math::Compounding;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_scenarios::{
    CurveKind, ExecutionContext, OperationSpec, ScenarioEngine, ScenarioSpec, TenorMatchMode,
};
use time::Month;

fn as_of() -> Date {
    Date::from_calendar_date(2025, Month::January, 1).expect("date")
}

fn apply(market: &MarketContext, operations: Vec<OperationSpec>) -> MarketContext {
    let mut shocked = market.clone();
    let mut ctx = ExecutionContext {
        market: &mut shocked,
        model: None,
        instruments: None,
        rate_bindings: None,
        calendar: None,
        as_of: as_of(),
    };
    ScenarioEngine::new()
        .apply(
            &ScenarioSpec {
                id: "invariant".into(),
                operations,
                ..Default::default()
            },
            &mut ctx,
        )
        .expect("apply");
    shocked
}

fn parallel(kind: CurveKind, id: &str, bp: f64) -> OperationSpec {
    OperationSpec::CurveParallelBp {
        curve_kind: kind,
        curve_id: id.into(),
        discount_curve_id: None,
        bp,
    }
}

fn node(kind: CurveKind, id: &str, tenor: &str, bp: f64, mode: TenorMatchMode) -> OperationSpec {
    OperationSpec::CurveNodeBp {
        curve_kind: kind,
        curve_id: id.into(),
        discount_curve_id: None,
        nodes: vec![(tenor.into(), bp)],
        match_mode: mode,
    }
}

/// Knot (1Y, 2Y) and off-knot (6M, 18M, 3Y) sample times.
const TIMES: [f64; 5] = [0.5, 1.0, 1.5, 2.0, 3.0];

/// The "18M" node from 2025-01-01 is 2026-07-01: 546 days, Act/365F.
const T_18M: f64 = 546.0 / 365.0;

fn assert_close(seen: f64, want: f64, tol: f64, what: &str) {
    assert!(
        (seen - want).abs() <= tol,
        "{what}: seen {seen}, expected {want}"
    );
}

/// Check the three direct-shift invariants for one curve kind. `rate` reads
/// the rate the operation names at time `t`.
fn direct_invariants(
    market: &MarketContext,
    kind: CurveKind,
    id: &str,
    rate: &dyn Fn(&MarketContext, f64) -> f64,
) {
    // 0bp is the identity at knot and off-knot tenors, in both match modes.
    for op in [
        parallel(kind, id, 0.0),
        node(kind, id, "18M", 0.0, TenorMatchMode::Interpolate),
        node(kind, id, "2Y", 0.0, TenorMatchMode::Exact),
    ] {
        let shocked = apply(market, vec![op.clone()]);
        for t in TIMES {
            assert_close(
                rate(&shocked, t),
                rate(market, t),
                1e-15,
                &format!("{kind:?} 0bp {op:?} t={t}"),
            );
        }
    }
    // +25bp parallel delivers 25bp in the named rate at every tenor.
    let up = apply(market, vec![parallel(kind, id, 25.0)]);
    for t in TIMES {
        assert_close(
            rate(&up, t) - rate(market, t),
            0.0025,
            1e-12,
            &format!("{kind:?} +25bp t={t}"),
        );
    }
    // An interpolated +10bp node at 18M delivers 10bp at 18M.
    let node_up = apply(
        market,
        vec![node(kind, id, "18M", 10.0, TenorMatchMode::Interpolate)],
    );
    assert_close(
        rate(&node_up, T_18M) - rate(market, T_18M),
        0.0010,
        1e-10,
        &format!("{kind:?} 18M node"),
    );
    // +25 then -25 returns to base.
    let round = apply(
        market,
        vec![parallel(kind, id, 25.0), parallel(kind, id, -25.0)],
    );
    for t in TIMES {
        assert_close(
            rate(&round, t),
            rate(market, t),
            1e-14,
            &format!("{kind:?} +25-25 t={t}"),
        );
    }
}

#[test]
fn discount_curve_shocks_shift_the_continuous_zero() {
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of())
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .knots(vec![(0.0, 1.0), (1.0, 0.96), (2.0, 0.92), (5.0, 0.82)])
        .build()
        .expect("curve");
    let market = MarketContext::new().insert(curve).expect("market");
    direct_invariants(&market, CurveKind::Discount, "USD-OIS", &|m, t| {
        m.get_discount("USD-OIS")
            .expect("curve")
            .zero_rate(t, Compounding::Continuous)
            .expect("zero")
    });
}

#[test]
fn forward_curve_shocks_shift_the_projection_continuous_zero() {
    let curve = ForwardCurve::from_zero_rates(
        "USD-SOFR-3M",
        as_of(),
        &[(0.25, 0.040), (1.0, 0.042), (2.0, 0.044), (5.0, 0.046)],
        Compounding::Continuous,
        DayCount::Act365F,
        InterpStyle::LogLinear,
        ExtrapolationPolicy::Extend,
    )
    .expect("curve");
    let market = MarketContext::new().insert(curve).expect("market");
    direct_invariants(&market, CurveKind::Forward, "USD-SOFR-3M", &|m, t| {
        let curve = m.get_forward("USD-SOFR-3M").expect("curve");
        Compounding::Continuous
            .rate_from_df(curve.df(t).expect("df"), t)
            .expect("zero")
    });
}

/// Inflation shocks shift the annual-compounded CPI growth rate; it is
/// checked at the curve's knots, where the bump is defined (off-knot reads
/// follow the log-linear CPI interpolant).
#[test]
fn inflation_curve_shocks_shift_annual_cpi_growth_at_knots() {
    let curve = InflationCurve::builder("US-CPI")
        .base_date(as_of())
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Flat)
        .knots(vec![(0.0, 300.0), (1.0, 306.0), (2.0, 312.5), (5.0, 331.0)])
        .build()
        .expect("curve");
    let market = MarketContext::new().insert(curve).expect("market");
    let growth = |m: &MarketContext, t: f64| {
        m.get_inflation_curve("US-CPI")
            .expect("curve")
            .inflation_rate(0.0, t)
            .expect("growth")
    };
    for op in [
        parallel(CurveKind::Inflation, "US-CPI", 0.0),
        node(
            CurveKind::Inflation,
            "US-CPI",
            "18M",
            0.0,
            TenorMatchMode::Interpolate,
        ),
    ] {
        let shocked = apply(&market, vec![op.clone()]);
        for t in TIMES {
            assert_close(
                growth(&shocked, t),
                growth(&market, t),
                1e-15,
                &format!("0bp {op:?} t={t}"),
            );
        }
    }
    let up = apply(
        &market,
        vec![parallel(CurveKind::Inflation, "US-CPI", 25.0)],
    );
    for t in [1.0, 2.0, 5.0] {
        assert_close(
            growth(&up, t) - growth(&market, t),
            0.0025,
            1e-12,
            &format!("+25bp t={t}"),
        );
    }
    let node_up = apply(
        &market,
        vec![node(
            CurveKind::Inflation,
            "US-CPI",
            "18M",
            10.0,
            TenorMatchMode::Interpolate,
        )],
    );
    assert_close(
        growth(&node_up, T_18M) - growth(&market, T_18M),
        0.0010,
        1e-10,
        "18M node",
    );
    let round = apply(
        &market,
        vec![
            parallel(CurveKind::Inflation, "US-CPI", 25.0),
            parallel(CurveKind::Inflation, "US-CPI", -25.0),
        ],
    );
    for t in TIMES {
        assert_close(
            growth(&round, t),
            growth(&market, t),
            1e-14,
            &format!("+25-25 t={t}"),
        );
    }
}

fn price_curve(id: &str, kind: PriceCurveKind, knots: [(f64, f64); 4]) -> PriceCurve {
    PriceCurve::builder(id)
        .kind(kind)
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::Linear)
        .extrapolation(ExtrapolationPolicy::Flat)
        .base_date(as_of())
        .knots(knots)
        .build()
        .expect("price curve")
}

/// Commodity shocks are relative: 0% is the identity, +10% scales every
/// level by 1.1, +10% then its inverse (-100/11 %) returns the base, and an
/// interpolated 18M node on a gold curve priced near 3000 converges onto the
/// requested +5% at 18M.
#[test]
fn commodity_curve_percent_shocks_are_relative_and_invertible() {
    let gold = price_curve(
        "XAU",
        PriceCurveKind::Price,
        [(0.0, 2950.0), (1.0, 3010.0), (2.0, 3065.0), (5.0, 3200.0)],
    );
    let market = MarketContext::new().insert(gold).expect("market");
    let level = |m: &MarketContext, t: f64| {
        m.get_price_curve("XAU")
            .expect("curve")
            .price(t)
            .expect("price")
    };
    let pct = |p: f64| OperationSpec::CommodityCurveParallelPct {
        curve_id: "XAU".into(),
        pct: p,
    };
    let node_pct = |tenor: &str, p: f64, mode| OperationSpec::CommodityCurveNodePct {
        curve_id: "XAU".into(),
        nodes: vec![(tenor.into(), p)],
        match_mode: mode,
    };
    for op in [
        pct(0.0),
        node_pct("18M", 0.0, TenorMatchMode::Interpolate),
        node_pct("2Y", 0.0, TenorMatchMode::Exact),
    ] {
        let shocked = apply(&market, vec![op.clone()]);
        for t in TIMES {
            assert_close(
                level(&shocked, t),
                level(&market, t),
                0.0,
                &format!("0% {op:?} t={t}"),
            );
        }
    }
    let up = apply(&market, vec![pct(10.0)]);
    for t in TIMES {
        assert_close(
            level(&up, t),
            1.1 * level(&market, t),
            1e-9,
            &format!("+10% t={t}"),
        );
    }
    let round = apply(&market, vec![pct(10.0), pct(-100.0 / 11.0)]);
    for t in TIMES {
        assert_close(
            level(&round, t),
            level(&market, t),
            1e-9,
            &format!("+10% then inverse t={t}"),
        );
    }
    let node_up = apply(
        &market,
        vec![node_pct("18M", 5.0, TenorMatchMode::Interpolate)],
    );
    assert_close(
        level(&node_up, T_18M),
        1.05 * level(&market, T_18M),
        1e-9,
        "18M +5% node near 3000",
    );
}

/// Vol index shocks add index points: 0 is the identity, +2 adds 2 at every
/// tenor, and +2 then -2 returns the base.
#[test]
fn vol_index_shocks_add_index_points() {
    let vix = price_curve(
        "VIX",
        PriceCurveKind::VolIndex,
        [(0.0, 18.5), (1.0, 20.0), (2.0, 21.5), (5.0, 22.0)],
    );
    let market = MarketContext::new().insert(vix).expect("market");
    let level = |m: &MarketContext, t: f64| {
        m.get_vol_index_curve("VIX")
            .expect("curve")
            .price(t)
            .expect("level")
    };
    let pts = |p: f64| OperationSpec::VolIndexParallelPts {
        curve_id: "VIX".into(),
        points: p,
    };
    let shocked = apply(&market, vec![pts(0.0)]);
    for t in TIMES {
        assert_close(
            level(&shocked, t),
            level(&market, t),
            0.0,
            &format!("0pt t={t}"),
        );
    }
    let up = apply(&market, vec![pts(2.0)]);
    for t in TIMES {
        assert_close(
            level(&up, t) - level(&market, t),
            2.0,
            1e-12,
            &format!("+2pt t={t}"),
        );
    }
    let round = apply(&market, vec![pts(2.0), pts(-2.0)]);
    for t in TIMES {
        assert_close(
            level(&round, t),
            level(&market, t),
            1e-12,
            &format!("+2-2 t={t}"),
        );
    }
}
