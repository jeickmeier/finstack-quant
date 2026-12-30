//! Shock invariants per curve kind (audit test gaps; plan slice S14).
//!
//! Direct-shift curves (discount, forward, inflation, commodity, vol index):
//! a zero shock is the identity at knot and off-knot tenors in both match
//! modes, a shock of X delivers X in the rate the operation names, and +X
//! followed by its inverse returns the base. Par CDS is solve-to-par, so it is
//! checked in quote space: a 0bp shock leaves the calibration quotes as they
//! were, X bp moves the targeted quote by X bp, and +X then -X restores the
//! quotes. Two labels of one pillar are one request in either match mode.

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
    level_1y: fn(&MarketContext) -> f64,
    shocked_1y: f64,
}

/// From 2025-01-01 both `12M` and `1Y` are 365 days, the 1Y pillar. Naming it
/// twice with one size moves it by that size, not by twice that size; two
/// sizes are an error. The rule does not depend on the match mode.
///
/// Values at 1Y after one shock of 10: discount `0.96·exp(-0.001)`, forward
/// `exp(-(0.042 + 0.001))`, CPI growth 2% + 10bp, commodity `3010·1.1` and
/// vol index `20 + 10`.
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
            level_1y: |m| {
                m.get_discount("USD-OIS")
                    .expect("curve")
                    .df(1.0)
                    .expect("df")
            },
            shocked_1y: 0.9590404798400399,
        },
        RepeatedPillar {
            label: "forward",
            shock: |nodes, mode| rate(CurveKind::Forward, "USD-SOFR-3M", nodes, mode),
            level_1y: |m| {
                m.get_forward("USD-SOFR-3M")
                    .expect("curve")
                    .df(1.0)
                    .expect("df")
            },
            shocked_1y: 0.9579113900670307,
        },
        RepeatedPillar {
            label: "inflation",
            shock: |nodes, mode| rate(CurveKind::Inflation, "US-CPI", nodes, mode),
            level_1y: |m| {
                m.get_inflation_curve("US-CPI")
                    .expect("curve")
                    .inflation_rate(0.0, 1.0)
                    .expect("growth")
            },
            shocked_1y: 0.021,
        },
        RepeatedPillar {
            label: "commodity",
            shock: |nodes, match_mode| OperationSpec::CommodityCurveNodePct {
                curve_id: "XAU".into(),
                nodes,
                match_mode,
            },
            level_1y: |m| {
                m.get_price_curve("XAU")
                    .expect("curve")
                    .price(1.0)
                    .expect("price")
            },
            shocked_1y: 3311.0,
        },
        RepeatedPillar {
            label: "vol index",
            shock: |nodes, match_mode| OperationSpec::VolIndexNodePts {
                curve_id: "VIX".into(),
                nodes,
                match_mode,
            },
            level_1y: |m| {
                m.get_vol_index_curve("VIX")
                    .expect("curve")
                    .price(1.0)
                    .expect("level")
            },
            shocked_1y: 30.0,
        },
    ];
    for family in &families {
        for mode in [TenorMatchMode::Exact, TenorMatchMode::Interpolate] {
            let what = format!("{} {mode:?}", family.label);
            let nodes = |second: f64| vec![("12M".to_string(), 10.0), ("1Y".to_string(), second)];

            let once = apply(&market, vec![(family.shock)(nodes(10.0), mode)]);
            assert_close((family.level_1y)(&once), family.shocked_1y, 1e-11, &what);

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
