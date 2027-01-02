//! Shock invariants per curve kind (audit test gaps; plan slice S14).
//!
//! Direct-shift curves (discount, forward, inflation, commodity, vol index):
//! a zero shock is the identity at knot and off-knot tenors in both match
//! modes, a shock of X delivers X in the rate the operation names, and +X
//! followed by its inverse returns the base. Par CDS is solve-to-par, so it is
//! checked in quote space: a 0bp shock leaves the calibration quotes as they
//! were, X bp moves the targeted quote by X bp, and +X then -X restores the
//! quotes. Exact requires unique pillars. Interpolate coalesces equal-sized
//! requests at the same coordinate.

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
    try_apply(market, operations).expect("apply")
}

fn try_apply(
    market: &MarketContext,
    operations: Vec<OperationSpec>,
) -> finstack_quant_scenarios::Result<MarketContext> {
    let mut shocked = market.clone();
    let mut ctx = ExecutionContext {
        market: &mut shocked,
        model: None,
        instruments: None,
        calendar: None,
        as_of: as_of(),
    };
    ScenarioEngine::default().apply(
        &ScenarioSpec {
            id: "invariant".into(),
            operations,
            ..Default::default()
        },
        &mut ctx,
    )?;
    Ok(shocked)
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
const T_18M: f64 = 1.4958904109589042;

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
    discount: &dyn Fn(&MarketContext, f64) -> f64,
    base: [f64; 5],
    parallel_df: [f64; 5],
    node_df: f64,
) {
    // Fixed log-linear discounts at TIMES, with the named zero shift
    // applied in continuous compounding. Only the node solve needs 1e-10.
    let check = |m: &MarketContext, expected: [f64; 5]| {
        for (t, df) in TIMES.into_iter().zip(expected) {
            assert_close(discount(m, t), df, 1e-14, id);
        }
    };
    check(market, base);
    for op in [
        parallel(kind, id, 0.0),
        node(kind, id, "18M", 0.0, TenorMatchMode::Interpolate),
        node(kind, id, "2Y", 0.0, TenorMatchMode::Exact),
    ] {
        let shocked = apply(market, vec![op]);
        check(&shocked, base);
        for t in TIMES {
            assert_eq!(discount(&shocked, t), discount(market, t));
        }
    }
    let up = apply(market, vec![parallel(kind, id, 25.0)]);
    check(&up, parallel_df);
    // An interpolated +10bp node at 18M delivers 10bp at 18M.
    let node_up = apply(
        market,
        vec![node(kind, id, "18M", 10.0, TenorMatchMode::Interpolate)],
    );
    assert_close(discount(&node_up, T_18M), node_df, 1e-10, id);
    // +25 then -25 returns to base.
    let round = apply(
        market,
        vec![parallel(kind, id, 25.0), parallel(kind, id, -25.0)],
    );
    check(&round, base);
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
    direct_invariants(
        &market,
        CurveKind::Discount,
        "USD-OIS",
        &|m, t| m.get_discount("USD-OIS").expect("curve").df(t).expect("df"),
        [
            0.9797958971132712,
            0.96,
            0.9397872099576584,
            0.92,
            0.8853802615404669,
        ],
        [
            0.97857191738858,
            0.9576029975015616,
            0.9362696075470265,
            0.9154114808572678,
            0.8787647487620197,
        ],
        0.9385465820455638,
    );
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
    direct_invariants(
        &market,
        CurveKind::Forward,
        "USD-SOFR-3M",
        &|m, t| {
            let curve = m.get_forward("USD-SOFR-3M").expect("curve");
            curve.df(t).expect("df")
        },
        [
            0.9795454252980814,
            0.9588697805724845,
            0.9370674633774034,
            0.9157608767233256,
            0.8734247215851851,
        ],
        [
            0.9783217584675595,
            0.9564756000936208,
            0.9335600409171109,
            0.9111935002961405,
            0.8668985399458913,
        ],
        0.9358436572439929,
    );
}

/// Inflation shocks shift the annual-compounded CPI growth rate; it is
/// checked at the curve's knots, where the bump is defined (off-knot reads
/// follow the log-linear CPI interpolant).
#[test]
fn inflation_curve_shocks_shift_annual_cpi_growth_at_knots() {
    let curve = InflationCurve::builder("US-CPI")
        .series(
            finstack_quant_core::market_data::scalars::InflationSeries::new(
                "US-CPI-U",
                "fixture=100",
                false,
                finstack_quant_core::currency::Currency::USD,
                "first",
            ),
        )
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
    // Independent 70-digit decimal values of (I(t) / 300)^(1/t) - 1
    // with linear interpolation of log levels. Pin the opening controls
    // separately from the identity and inverse checks below.
    for (time, rate) in TIMES.into_iter().zip([
        0.02,
        0.02,
        0.020413775479337017,
        0.02062072615965754,
        0.020199060419036397,
    ]) {
        assert_close(growth(&market, time), rate, 1e-15, "base CPI growth");
    }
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
    for (t, target) in [
        (1.0, 0.0225),
        (2.0, 0.023120726159657597),
        (5.0, 0.022361853260954908),
    ] {
        assert_close(growth(&up, t), target, 1e-12, &format!("+25bp t={t}"));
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
        growth(&node_up, T_18M),
        0.021411501529153498,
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
    // Linear interpolation of the stored gold levels, including the
    // point one third along the 2-to-5 year segment.
    for (time, gold) in TIMES.into_iter().zip([2980., 3010., 3037.5, 3065., 3110.]) {
        assert_close(level(&market, time), gold, 0.0, "base gold");
    }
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
    for (t, target) in TIMES
        .into_iter()
        .zip([3278., 3311., 3341.25, 3371.5, 3421.])
    {
        assert_close(level(&up, t), target, 1e-9, &format!("+10% t={t}"));
    }
    let round = apply(&market, vec![pct(10.0), pct(-9.090909090909092)]);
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
        3189.137671232877,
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
    // Linear interpolation of native index points. The final control
    // is 21.5 plus one sixth of a point.
    for (time, index) in TIMES
        .into_iter()
        .zip([19.25, 20., 20.75, 21.5, 21.666666666666668])
    {
        assert_close(level(&market, time), index, 1e-14, "base index");
    }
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
    for (t, target) in TIMES
        .into_iter()
        .zip([21.25, 22., 22.75, 23.5, 23.666666666666668])
    {
        assert_close(level(&up, t), target, 1e-12, &format!("+2pt t={t}"));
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

/// One curve family of [`a_repeated_pillar_is_shocked_once_or_rejected`].
struct RepeatedPillar {
    label: &'static str,
    shock: fn(Vec<(String, f64)>, TenorMatchMode) -> OperationSpec,
    level: fn(&MarketContext, f64) -> f64,
    shocked_1y: f64,
    exact_2y: f64,
    interpolated_2y: f64,
}

/// From 2025-01-01 both `12M` and `1Y` are 365 days, the 1Y pillar. Each
/// selector alone is exact. Only Interpolate admits the pair at one size.
/// Two sizes for that pillar fail in both modes.
///
/// Values at 1Y after one shock of 10: discount `0.96·exp(-0.001)`, forward
/// `exp(-(0.042 + 0.001))`, CPI growth 2% + 10bp, commodity `3010·1.1` and
/// vol index `20 + 10`.
///
/// At 2Y Exact leaves each original pillar intact. The single distinct
/// Interpolate point extends flat to 2Y. Offline 65-digit decimal controls
/// use discount `0.92 exp(-2s)`, projection `exp(-2(0.044+s))` and CPI
/// `sqrt(312.5/300)-1+s`, where s is zero or 0.001. The 2Y gold and index
/// levels are 3065 and 21.5 before the relative 10% and absolute 10 moves.
#[test]
fn a_repeated_pillar_is_shocked_once_or_rejected() {
    fn rate(
        curve_kind: CurveKind,
        curve_id: &str,
        nodes: Vec<(String, f64)>,
        match_mode: TenorMatchMode,
    ) -> OperationSpec {
        OperationSpec::CurveNodeBp {
            curve_kind,
            curve_id: curve_id.into(),
            discount_curve_id: None,
            nodes,
            match_mode,
        }
    }

    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(as_of())
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .knots(vec![(0.0, 1.0), (1.0, 0.96), (2.0, 0.92), (5.0, 0.82)])
        .build()
        .expect("curve");
    let forward = ForwardCurve::from_zero_rates(
        "USD-SOFR-3M",
        as_of(),
        &[(0.25, 0.040), (1.0, 0.042), (2.0, 0.044), (5.0, 0.046)],
        Compounding::Continuous,
        DayCount::Act365F,
        InterpStyle::LogLinear,
        ExtrapolationPolicy::Extend,
    )
    .expect("curve");
    let cpi = InflationCurve::builder("US-CPI")
        .series(
            finstack_quant_core::market_data::scalars::InflationSeries::new(
                "US-CPI-U",
                "fixture=100",
                false,
                finstack_quant_core::currency::Currency::USD,
                "first",
            ),
        )
        .base_date(as_of())
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Flat)
        .knots(vec![(0.0, 300.0), (1.0, 306.0), (2.0, 312.5), (5.0, 331.0)])
        .build()
        .expect("curve");
    let gold = price_curve(
        "XAU",
        PriceCurveKind::Price,
        [(0.0, 2950.0), (1.0, 3010.0), (2.0, 3065.0), (5.0, 3200.0)],
    );
    let vix = price_curve(
        "VIX",
        PriceCurveKind::VolIndex,
        [(0.0, 18.5), (1.0, 20.0), (2.0, 21.5), (5.0, 22.0)],
    );
    let market = MarketContext::new()
        .insert(discount)
        .and_then(|m| m.insert(forward))
        .and_then(|m| m.insert(cpi))
        .and_then(|m| m.insert(gold))
        .and_then(|m| m.insert(vix))
        .expect("market");

    let families = [
        RepeatedPillar {
            label: "discount",
            shock: |nodes, mode| rate(CurveKind::Discount, "USD-OIS", nodes, mode),
            level: |m, t| m.get_discount("USD-OIS").expect("curve").df(t).expect("df"),
            shocked_1y: 0.9590404798400399,
            exact_2y: 0.92,
            interpolated_2y: 0.9181618387739464,
        },
        RepeatedPillar {
            label: "forward",
            shock: |nodes, mode| rate(CurveKind::Forward, "USD-SOFR-3M", nodes, mode),
            level: |m, t| {
                m.get_forward("USD-SOFR-3M")
                    .expect("curve")
                    .df(t)
                    .expect("df")
            },
            shocked_1y: 0.9579113900670307,
            exact_2y: 0.9157608767233256,
            interpolated_2y: 0.9139311852712282,
        },
        RepeatedPillar {
            label: "inflation",
            shock: |nodes, mode| rate(CurveKind::Inflation, "US-CPI", nodes, mode),
            level: |m, t| {
                m.get_inflation_curve("US-CPI")
                    .expect("curve")
                    .inflation_rate(0.0, t)
                    .expect("growth")
            },
            shocked_1y: 0.021,
            exact_2y: 0.02062072615965754,
            interpolated_2y: 0.02162072615965754,
        },
        RepeatedPillar {
            label: "commodity",
            shock: |nodes, match_mode| OperationSpec::CommodityCurveNodePct {
                curve_id: "XAU".into(),
                nodes,
                match_mode,
            },
            level: |m, t| {
                m.get_price_curve("XAU")
                    .expect("curve")
                    .price(t)
                    .expect("price")
            },
            shocked_1y: 3311.0,
            exact_2y: 3065.0,
            interpolated_2y: 3371.5,
        },
        RepeatedPillar {
            label: "vol index",
            shock: |nodes, match_mode| OperationSpec::VolIndexNodePts {
                curve_id: "VIX".into(),
                nodes,
                match_mode,
            },
            level: |m, t| {
                m.get_vol_index_curve("VIX")
                    .expect("curve")
                    .price(t)
                    .expect("level")
            },
            shocked_1y: 30.0,
            exact_2y: 21.5,
            interpolated_2y: 31.5,
        },
    ];
    for family in &families {
        for mode in [TenorMatchMode::Exact, TenorMatchMode::Interpolate] {
            let what = format!("{} {mode:?}", family.label);
            let nodes = |second: f64| vec![("12M".to_string(), 10.0), ("1Y".to_string(), second)];

            if mode == TenorMatchMode::Exact {
                for label in ["12M", "1Y"] {
                    let once = apply(
                        &market,
                        vec![(family.shock)(vec![(label.into(), 10.0)], mode)],
                    );
                    assert_close((family.level)(&once, 1.0), family.shocked_1y, 1e-11, &what);
                    assert_close(
                        (family.level)(&once, 2.0),
                        family.exact_2y,
                        1e-11,
                        &format!("{what} {label} at 2Y"),
                    );
                }
                let error = try_apply(&market, vec![(family.shock)(nodes(10.0), mode)])
                    .expect_err("two exact selectors for one pillar")
                    .to_string();
                assert!(
                    error.contains("Duplicate exact node target")
                        && error.contains("'12M' (10)")
                        && error.contains("'1Y' (10)"),
                    "{what}: {error}"
                );
            } else {
                let once = apply(&market, vec![(family.shock)(nodes(10.0), mode)]);
                assert_close((family.level)(&once, 1.0), family.shocked_1y, 1e-11, &what);
                assert_close(
                    (family.level)(&once, 2.0),
                    family.interpolated_2y,
                    1e-11,
                    &format!("{what} at 2Y"),
                );
            }

            let error = try_apply(&market, vec![(family.shock)(nodes(20.0), mode)])
                .expect_err("two sizes for one pillar")
                .to_string();
            assert!(
                error.contains("'12M' (10)") && error.contains("'1Y' (20)"),
                "{what}: {error}"
            );
        }
    }
}

#[test]
fn conditioned_exact_nodes_measure_both_dates_from_the_source() {
    use time::macros::date;
    // 30/360 US counts 1 and 2 days from Jan 29 to Jan 30 and Jan 31,
    // but 0 from Jan 30 to Jan 31. Both the source and reference matter.
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(date!(2025 - 01 - 29))
        .day_count(DayCount::Thirty360)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .knots([(0.0, 1.0), (0.005555555555555556, 0.99), (1.0, 0.95)])
        .build()
        .expect("source")
        .condition(date!(2025 - 01 - 30))
        .expect("condition");
    let mut market = MarketContext::new().insert(curve).expect("market");
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of: date!(2025 - 01 - 30),
    };
    let spec = |label| ScenarioSpec {
        id: "conditioned".into(),
        operations: vec![node(
            CurveKind::Discount,
            "USD-OIS",
            label,
            100.0,
            TenorMatchMode::Exact,
        )],
        ..Default::default()
    };
    let engine = ScenarioEngine::default();
    let zero = engine
        .apply(&spec("time:0"), &mut ctx)
        .expect_err("reference");
    assert!(matches!(
        zero,
        finstack_quant_scenarios::Error::TenorNotFound { .. }
    ));
    let report = engine.apply(&spec("1D"), &mut ctx).expect("source pillar");
    assert_eq!(report.actions[0].changed_effects, 1);
    // The source origin remains a real pillar at -1/360, though the
    // conditioned reporting grid starts at its synthetic origin.
    engine
        .apply(&spec("time:-0.002777777777777778"), &mut ctx)
        .expect("pre-reference pillar");
    let curve = market.get_discount("USD-OIS").expect("curve");
    assert_eq!(
        curve.bucket_times().unwrap(),
        &[
            -0.002777777777777778,
            0.002777777777777778,
            0.9972222222222222
        ]
    );
    // Decimal (50 digits), exp(0.01 / 360) / sqrt(0.99).
    assert_close(
        curve
            .df_on_date(date!(2025 - 01 - 29))
            .expect("pre-reference df"),
        1.0050657333640523,
        1e-14,
        "source origin",
    );
    // Decimal (50 digits), sqrt(0.99) exp(-0.01 / 360). Allow rounding
    // from the log-linear factor ratio and the exponential adjustment.
    assert_close(
        curve.df_on_date(date!(2025 - 01 - 31)).expect("df"),
        0.9949597989505654,
        1e-14,
        "conditioned",
    );
}

#[test]
fn rate_shock_curve_accepts_a_signed_dated_point_and_warns_outside_the_grid() {
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of())
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .knots([(0.0, 1.0), (1.0, 0.96)])
        .build()
        .expect("source");
    let market = MarketContext::new().insert(curve).expect("market");
    let spec = ScenarioSpec {
        id: "dated-wing".into(),
        operations: vec![node(
            CurveKind::Discount,
            "USD-OIS",
            "2024-12-31",
            25.0,
            TenorMatchMode::Interpolate,
        )],
        ..Default::default()
    };
    let result =
        finstack_quant_scenarios::apply_scenario(&spec, market, as_of(), None, None, None, None)
            .expect("signed rate point");
    assert!(matches!(
        result.report.warnings.as_slice(),
        [finstack_quant_scenarios::Warning::TenorExtrapolated {curve_id, detail}]
            if curve_id == "USD-OIS" && detail.contains("2024-12-31")
    ));
    // A single request is flat. The fixed one-year control is the
    // 25 bp continuous-shift value of 0.96 exp(-0.0025) above.
    assert_close(
        result
            .market
            .get_discount("USD-OIS")
            .expect("curve")
            .df(1.0)
            .expect("discount"),
        0.9576029975015616,
        1e-14,
        "signed point",
    );
}

#[test]
fn projection_shock_shifts_the_source_factor_before_contract_accrual() {
    use time::macros::date;
    let source = ForwardCurve::builder("SOFR")
        .base_date(as_of())
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .knots([
            (0.0, 1.0),
            (0.2465753424657534, 0.9900990099009901),
            (0.3, 0.9900990099009901),
        ])
        .build()
        .expect("projection");
    let market = MarketContext::new().insert(source).expect("market");
    let shocked = apply(&market, vec![parallel(CurveKind::Forward, "SOFR", 100.0)]);
    let curve = shocked.get_forward("SOFR").expect("projection");
    // SCENARIOS-005 example. Opening endpoint 1/1.01, contractual .25,
    // projected simple rate 4%. Decimal (70 digits) on
    // (1.01 exp(0.01 x) - 1)/0.25 with x=.30 or 90/365. The dated
    // interval has an actual ACT/360 accrual of .25. Both controls
    // allow binary64 rounding through discount ratios and growth.
    assert_close(
        curve.rate_between(0.0, 0.3, 0.25).expect("worksheet"),
        0.052_138_198_193_643_18,
        1e-14,
        "contract accrual",
    );
    assert_close(
        curve
            .rate_between_dates(as_of(), date!(2025 - 04 - 01), 0.25)
            .expect("dated projection"),
        0.04997393541490956,
        1e-14,
        "ACT/365F projection with ACT/360 accrual",
    );
}

#[test]
fn direct_projection_nodes_keep_the_earlier_shift_and_full_evaluator() {
    let projection = ForwardCurve::builder("SOFR")
        .base_date(as_of())
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .knots([(0.0, 1.0), (1.0, 0.97), (3.0, 0.85)])
        .build()
        .expect("projection");
    let market = MarketContext::new().insert(projection).expect("market");
    let shocked = apply(
        &market,
        vec![
            parallel(CurveKind::Forward, "SOFR", 25.0),
            OperationSpec::CurveNodeBp {
                curve_kind: CurveKind::Forward,
                curve_id: "SOFR".into(),
                discount_curve_id: None,
                nodes: vec![("2026-01-01".into(), -10.0), ("time:3".into(), 10.0)],
                match_mode: TenorMatchMode::Exact,
            },
        ],
    );
    let curve = shocked.get_forward("SOFR").expect("projection");
    // Decimal (50 digits) on D exp(-s t): 15, 25 and 35 bp total.
    // D at year two is sqrt(0.97 * 0.85), independently of the shifts.
    // Allow only binary64 rounding of interpolation and exponentials.
    for (time, factor) in [
        (1.0, 0.9685460907045795),
        (2.0, 0.9034910558086279),
        (3.0, 0.8411216926827143),
    ] {
        assert_close(
            curve.df(time).expect("projection factor"),
            factor,
            1e-14,
            "projection",
        );
    }
}

#[test]
fn exact_cpi_moves_are_annual_and_reject_the_fixed_anchor_even_at_zero() {
    let curve = InflationCurve::builder("US-CPI")
        .series(
            finstack_quant_core::market_data::scalars::InflationSeries::new(
                "US-CPI-U",
                "fixture=100",
                false,
                finstack_quant_core::currency::Currency::USD,
                "first",
            ),
        )
        .base_date(as_of())
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Flat)
        .knots([(0.0, 100.0), (1.0, 102.0), (2.0, 104.04)])
        .build()
        .expect("CPI");
    let market = MarketContext::new().insert(curve).expect("market");
    let exact = |label, bp| {
        node(
            CurveKind::Inflation,
            "US-CPI",
            label,
            bp,
            TenorMatchMode::Exact,
        )
    };
    for label in ["2025-01-01", "time:0", "time:2.0000000000000004"] {
        let result = try_apply(&market, vec![exact(label, 0.0)]);
        assert!(matches!(
            result,
            Err(finstack_quant_scenarios::Error::TenorNotFound { .. })
        ));
    }
    let shocked = apply(&market, vec![exact("2025-01-01+2Y", 100.0)]);
    let curve = shocked.get_inflation_curve("US-CPI").expect("CPI");
    // Original annual growth 2%, shocked 3%. 100 times 1.03 squared.
    // A few ulps permit rounding through annualization and reconstruction.
    assert_eq!(&curve.cpi_levels()[..2], &[100.0, 102.0]);
    assert_close(curve.cpi_levels()[2], 106.09, 1e-13, "annual CPI");
}

#[test]
fn distinct_binary64_coordinates_do_not_snap_or_merge() {
    // The middle knot inside the three-ulp bracket is exactly one third
    // of the way across. A 0-to-3 point shock therefore adds one point.
    let vix = price_curve(
        "VIX",
        PriceCurveKind::VolIndex,
        [
            (1.0, 15.0),
            (1.0000000000000002, 15.0),
            (1.0000000000000007, 15.0),
            (2.0, 15.0),
        ],
    );
    let market = MarketContext::new().insert(vix).expect("market");
    let op = OperationSpec::VolIndexNodePts {
        curve_id: "VIX".into(),
        nodes: vec![
            ("time:1.0000000000000007".into(), 3.0),
            ("time:1".into(), 0.0),
        ],
        match_mode: TenorMatchMode::Interpolate,
    };
    let shocked = apply(&market, vec![op]);
    assert_eq!(
        shocked.get_vol_index_curve("VIX").expect("VIX").prices(),
        &[15.0, 16.0, 18.0, 18.0]
    );
}

#[test]
fn signed_shock_curve_crossing_preserves_a_zero_index_level() {
    // The line through (0, -1) and (3, 2) crosses zero at exactly year
    // one. Forming and rounding both weights separately gives -2^-53,
    // which would incorrectly disqualify the zero level at that pillar.
    let vix = price_curve(
        "VIX",
        PriceCurveKind::VolIndex,
        [(0.0, 15.0), (1.0, 0.0), (2.0, 15.0), (3.0, 15.0)],
    );
    let market = MarketContext::new().insert(vix).expect("market");
    let op = OperationSpec::VolIndexNodePts {
        curve_id: "VIX".into(),
        nodes: vec![("time:0".into(), -1.0), ("time:3".into(), 2.0)],
        match_mode: TenorMatchMode::Interpolate,
    };
    let shocked = apply(&market, vec![op]);
    assert_eq!(
        shocked.get_vol_index_curve("VIX").expect("VIX").prices(),
        &[14.0, 0.0, 16.0, 17.0]
    );
}

#[test]
fn levels_respect_signed_prices_and_positive_log_domains() {
    let oil = price_curve(
        "WTI",
        PriceCurveKind::Price,
        [(0.0, -10.0), (1.0, 17.0), (2.0, 0.0), (3.0, -10.0)],
    );
    let vix = PriceCurve::builder("VIX")
        .kind(PriceCurveKind::VolIndex)
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Flat)
        .base_date(as_of())
        .knots([(0.0, 15.0), (1.0, 20.0)])
        .build()
        .expect("VIX");
    let market = MarketContext::new()
        .insert(oil)
        .expect("oil")
        .insert(vix)
        .expect("VIX");
    let op = OperationSpec::CommodityCurveNodePct {
        curve_id: "WTI".into(),
        nodes: vec![
            ("time:0".into(), -150.0),
            ("1Y".into(), -100.0),
            ("time:3".into(), 10.0),
        ],
        match_mode: TenorMatchMode::Exact,
    };
    let shocked = apply(&market, vec![op]);
    // Algebraic controls from SCENARIOS-008, including a sign reversal.
    assert_eq!(
        shocked.get_price_curve("WTI").expect("oil").prices(),
        &[5.0, 0.0, 0.0, -11.0]
    );
    let invalid = OperationSpec::VolIndexParallelPts {
        curve_id: "VIX".into(),
        points: -15.0,
    };
    assert!(
        try_apply(&market, vec![invalid]).is_err(),
        "a zero log-linear pillar is outside the domain"
    );
}

#[test]
fn commodity_dates_use_the_source_calendar_and_exact_curve_family() {
    use time::macros::date;
    // Jan 2 to Feb 3 contains 22 weekdays, less the NYSE closures on
    // Jan 9 and Jan 20. BUS/252 therefore gives 20/252. This source has
    // no time-zero pillar, even though its extrapolation is flat.
    let curve = PriceCurve::builder("WTI")
        .kind(PriceCurveKind::Price)
        .day_count(DayCount::Bus252)
        .calendar_id("nyse")
        .interp(InterpStyle::Linear)
        .extrapolation(ExtrapolationPolicy::Flat)
        .base_date(date!(2025 - 01 - 02))
        .knots([(0.07936507936507936, -10.0), (1.0, 17.0)])
        .build()
        .expect("calendar curve");
    let market = MarketContext::new().insert(curve).expect("market");
    let state = apply(
        &market,
        vec![OperationSpec::CommodityCurveNodePct {
            curve_id: "WTI".into(),
            nodes: vec![("2025-02-03".into(), 10.0)],
            match_mode: TenorMatchMode::Exact,
        }],
    );
    let updated = state.get_price_curve("WTI").expect("price");
    assert_eq!(updated.calendar_id(), Some("nyse"));
    assert_eq!(updated.knots(), &[0.07936507936507936, 1.0]);
    assert_eq!(updated.prices(), &[-11.0, 17.0]);
    let missing_origin = OperationSpec::CommodityCurveNodePct {
        curve_id: "WTI".into(),
        nodes: vec![("time:0".into(), 0.0)],
        match_mode: TenorMatchMode::Exact,
    };
    assert!(matches!(
        try_apply(&market, vec![missing_origin]),
        Err(finstack_quant_scenarios::Error::TenorNotFound { .. })
    ));
    let wrong_family = OperationSpec::VolIndexParallelPts {
        curve_id: "WTI".into(),
        points: 0.0,
    };
    assert!(try_apply(&market, vec![wrong_family]).is_err());
}

#[test]
fn authored_zero_and_conversion_underflow_are_distinct() {
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of())
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .knots([(0.0, 1.0), (1.0, 0.97)])
        .build()
        .expect("OIS");
    let market = MarketContext::new().insert(curve).expect("market");
    let shape = |bp| OperationSpec::CurveNodeBp {
        curve_kind: CurveKind::Discount,
        curve_id: "USD-OIS".into(),
        discount_curve_id: None,
        nodes: vec![
            ("time:0".into(), 0.0),
            ("time:0.5".into(), bp),
            ("time:1".into(), 0.0),
        ],
        match_mode: TenorMatchMode::Interpolate,
    };
    let unchanged = apply(&market, vec![shape(0.0)]);
    assert_eq!(
        unchanged.get_discount("USD-OIS").expect("curve").dfs(),
        &[1.0, 0.97]
    );
    // Smallest positive subnormal bp converts to a zero decimal rate.
    // Neither native pillar receives an effect, so check before sampling.
    let err = try_apply(&market, vec![shape(5e-324)]).expect_err("underflow");
    assert!(err.to_string().contains("underflow"), "{err}");
}

#[test]
fn level_scenarios_respect_contract_mark_and_delivery_authority() {
    use finstack_quant_valuations::instruments::commodity::commodity_forward::CommodityForward;
    use finstack_quant_valuations::instruments::equity::vol_index_future::VolatilityIndexFuture;
    use time::macros::date;

    // These listed and OTC terms bind VIX index points and WTI USD per
    // barrel to separate sources, each consumed on its own contract date.
    let mut future = VolatilityIndexFuture::example().expect("VIX terms");
    let mut forward = CommodityForward::example().expect("WTI terms");
    let vix = price_curve(
        "VIX",
        PriceCurveKind::VolIndex,
        [(0.0, 15.0), (0.5, 15.0), (1.0, 20.0), (2.0, 21.0)],
    );
    let oil = price_curve(
        "WTI-FORWARD",
        PriceCurveKind::Price,
        [(0.0, -10.0), (0.5, -10.0), (1.0, 17.0), (2.0, 20.0)],
    );
    let market = MarketContext::new()
        .insert(vix)
        .expect("VIX")
        .insert(oil)
        .expect("WTI");
    assert_eq!(
        future.mark_price(&market, as_of()).expect("live VIX mark"),
        15.0
    );
    // A different source family with a valid ID is a type error. The
    // commodity spot route is available only for a missing source.
    let mut misbound_forward = forward.clone();
    misbound_forward.forward_curve_id = "VIX".into();
    misbound_forward.spot_id = Some("WTI-SPOT".into());
    let mut misbound_future = future.clone();
    misbound_future.vol_index_curve_id = "WTI-FORWARD".into();
    for result in [
        misbound_forward.forward_price(&market, as_of()),
        misbound_future.mark_price(&market, as_of()),
    ] {
        assert!(matches!(
            result,
            Err(finstack_quant_core::Error::Input(
                finstack_quant_core::InputError::WrongCurveType { .. }
            ))
        ));
    }
    let shocked = apply(
        &market,
        vec![
            OperationSpec::VolIndexParallelPts {
                curve_id: "VIX".into(),
                points: -15.0,
            },
            OperationSpec::CommodityCurveParallelPct {
                curve_id: "WTI-FORWARD".into(),
                pct: -150.0,
            },
        ],
    );
    // Flat first segments cover each March reference. Zero is an
    // admissible strip level. Live mark admission belongs to the product.
    assert_eq!(
        shocked
            .get_vol_index_curve("VIX")
            .expect("VIX")
            .price_on_date(date!(2025 - 03 - 19))
            .expect("strip"),
        0.0
    );
    assert!(future.mark_price(&shocked, date!(2025 - 03 - 19)).is_err());
    future.terms.settlement_price = Some(22.13);
    assert_eq!(
        future
            .mark_price(&shocked, date!(2025 - 03 - 19))
            .expect("SOQ"),
        22.13
    );

    // Signed price -10 times -0.5 gives 5. A fixed contract quote has
    // precedence over projected delivery after the strip moves.
    assert_eq!(
        forward.forward_price(&shocked, as_of()).expect("delivery"),
        5.0
    );
    forward.quoted_forward = Some(17.0);
    assert_eq!(
        forward.forward_price(&shocked, as_of()).expect("quote"),
        17.0
    );
}
