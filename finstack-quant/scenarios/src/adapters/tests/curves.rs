use super::*;
use crate::engine::ScenarioEngine;
use crate::spec::{OperationSpec, ScenarioSpec};
use finstack_quant_calibration::recalibration::CachedRecalibrationProvider;
use finstack_quant_core::dates::DayCount;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{
    DiscountCurve, PriceCurve, PriceCurveKind,
};
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_statements::types::FinancialModelSpec;
use time::macros::date;

fn solve_env(provider: &CachedRecalibrationProvider) -> HazardApplyEnv<'_> {
    HazardApplyEnv {
        provider,
        source_market: None,
    }
}

#[test]
fn vol_index_parallel_uses_absolute_index_points() {
    let as_of = date!(2025 - 01 - 01);
    let vol_curve = PriceCurve::builder("VIX")
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .kind(PriceCurveKind::VolIndex)
        .base_date(as_of)
        .knots([(0.0, 18.5), (0.25, 20.0), (0.5, 21.5)])
        .build()
        .expect("vol index curve should build");
    let mut market = MarketContext::new()
        .insert(vol_curve)
        .expect("insert market curve");
    let mut model = FinancialModelSpec::new(
        "demo",
        finstack_quant_core::dates::PeriodPlan::new(
            finstack_quant_core::dates::PeriodCalendar::Gregorian,
            vec![],
        )
        .expect("valid period plan"),
    );

    let scenario = ScenarioSpec {
        id: "vol".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::VolIndexParallelPts {
            curve_id: "VIX".into(),
            points: 1.0,
        }],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::default();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: Some(&mut model),
        instruments: None,
        calendar: None,
        as_of,
    };
    engine.apply(&scenario, &mut ctx).expect("should apply");

    let updated = market
        .get_vol_index_curve("VIX")
        .expect("vol index should exist");
    assert!((updated.price(0.0).unwrap() - 19.5).abs() < 1.0e-12);
    assert!((updated.price(0.25).unwrap() - 21.0).abs() < 1.0e-12);
}

#[test]
fn vol_index_node_updates_explicit_origin() {
    let as_of = date!(2025 - 01 - 01);
    let vol_curve = PriceCurve::builder("VIX")
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .kind(PriceCurveKind::VolIndex)
        .base_date(as_of)
        .knots([(0.0, 18.5), (0.25, 20.0), (0.5, 21.5)])
        .build()
        .expect("vol index curve should build");
    let mut market = MarketContext::new()
        .insert(vol_curve)
        .expect("insert market curve");
    let mut model = FinancialModelSpec::new(
        "demo",
        finstack_quant_core::dates::PeriodPlan::new(
            finstack_quant_core::dates::PeriodCalendar::Gregorian,
            vec![],
        )
        .expect("valid period plan"),
    );
    let ctx = ExecutionContext {
        market: &mut market,
        model: Some(&mut model),
        instruments: None,
        calendar: None,
        as_of,
    };

    assert!(matches!(
        vol_index_node_effects(
            &CurveId::from("VIX"),
            &[("0Y".into(), 1.0)],
            TenorMatchMode::Exact,
            &ctx,
        ),
        Err(Error::InvalidTenor(_))
    ));
    let effects = vol_index_node_effects(
        &CurveId::from("VIX"),
        &[("time:0".into(), 1.0)],
        TenorMatchMode::Exact,
        &ctx,
    )
    .expect("front-knot vol-index shock should apply");
    let bumped = effects
        .iter()
        .find_map(|e| match e {
            ScenarioEffect::UpdateCurve(storage) => storage
                .price()
                .filter(|curve| curve.kind() == PriceCurveKind::VolIndex)
                .map(|curve| (**curve).clone()),
            _ => None,
        })
        .expect("vol-index update");
    assert!(
        (bumped.price(0.0).unwrap() - 19.5).abs() < 1e-12,
        "front-knot +1.0 should move spot 18.5 → 19.5, got {}",
        bumped.price(0.0).unwrap()
    );
    assert!((bumped.price(0.0).unwrap() - 19.5).abs() < 1e-12);
}

#[test]
fn curve_shocks_preserve_forward_and_vol_index_metadata() {
    use finstack_quant_core::market_data::term_structures::ForwardCurve;

    let as_of = date!(2025 - 01 - 01);
    let forward = ForwardCurve::builder("USD-SOFR")
        .base_date(as_of)
        .index_tenor(Tenor::quarterly())
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::CubicHermite)
        .extrapolation(ExtrapolationPolicy::Error)
        .fx_policy("preserve-me")
        .knots([
            (0.0, 1.0),
            (0.25, 0.9950124791926823),
            (0.5, 0.9895549325678993),
        ])
        .build()
        .expect("forward curve should build");
    let vol = PriceCurve::builder("VIX")
        .kind(PriceCurveKind::VolIndex)
        .base_date(as_of)
        .day_count(DayCount::Act360)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .knots([(0.0, 18.0), (0.25, 20.0), (0.5, 22.0)])
        .build()
        .expect("vol-index curve should build");
    let mut market = MarketContext::new()
        .insert(forward)
        .expect("insert market curve")
        .insert(vol)
        .expect("insert market curve");
    let mut model = FinancialModelSpec::new(
        "demo",
        finstack_quant_core::dates::PeriodPlan::new(
            finstack_quant_core::dates::PeriodCalendar::Gregorian,
            vec![],
        )
        .expect("valid period plan"),
    );
    let scenario = ScenarioSpec {
        id: "metadata".into(),
        name: None,
        description: None,
        operations: vec![
            OperationSpec::CurveNodeBp {
                curve_kind: CurveKind::Forward,
                curve_id: "USD-SOFR".into(),
                discount_curve_id: None,
                // The supplied projection knot is exactly 0.25 years. The
                // 3M anniversary is 90/365 here and 90/360 for VIX below.
                nodes: vec![("time:0.25".into(), 1.0)],
                match_mode: TenorMatchMode::Exact,
            },
            OperationSpec::VolIndexNodePts {
                curve_id: "VIX".into(),
                nodes: vec![("3M".into(), 1.0)],
                match_mode: TenorMatchMode::Exact,
            },
        ],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };
    let engine = ScenarioEngine::default();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: Some(&mut model),
        instruments: None,
        calendar: None,
        as_of,
    };
    let mut off_grid = scenario.clone();
    if let OperationSpec::CurveNodeBp { nodes, .. } = &mut off_grid.operations[0] {
        nodes[0].0 = "3M".into();
    }
    let error = engine
        .apply(&off_grid, &mut ctx)
        .expect_err("90/365 is not 0.25");
    assert!(error.to_string().contains("3M"), "{error}");
    engine.apply(&scenario, &mut ctx).expect("should apply");

    let updated_forward = market.get_forward("USD-SOFR").expect("forward exists");
    // 0.9950124791926823 exp(-.0001 · .25), rounded from 50-digit
    // Decimal. Absolute 1e-14 covers binary64 adjustment and exp rounding.
    assert!((updated_forward.df(0.25).unwrap() - 0.9949876041916413).abs() < 1e-14);
    assert_eq!(updated_forward.index_tenor(), Some(Tenor::quarterly()));
    assert_eq!(updated_forward.day_count(), DayCount::Act365F);
    assert_eq!(updated_forward.interp_style(), InterpStyle::CubicHermite);
    assert_eq!(updated_forward.extrapolation(), ExtrapolationPolicy::Error);
    assert_eq!(updated_forward.fx_policy(), Some("preserve-me"));

    let updated_vol = market.get_vol_index_curve("VIX").expect("vol exists");
    assert_eq!(updated_vol.prices(), &[18.0, 21.0, 22.0]);
    assert_eq!(updated_vol.day_count(), DayCount::Act360);
    assert_eq!(updated_vol.interp_style(), InterpStyle::LogLinear);
    assert_eq!(updated_vol.extrapolation(), ExtrapolationPolicy::Extend);
}

#[test]
fn vol_index_parallel_allows_zero_and_rejects_negative_levels() {
    let as_of = date!(2025 - 01 - 01);
    let vol_curve = PriceCurve::builder("VIX")
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .kind(PriceCurveKind::VolIndex)
        .base_date(as_of)
        .knots([(0.0, 15.0), (0.25, 16.0), (0.5, 18.0)])
        .build()
        .expect("vol index curve should build");
    let mut market = MarketContext::new()
        .insert(vol_curve)
        .expect("insert market curve");
    let mut model = FinancialModelSpec::new(
        "demo",
        finstack_quant_core::dates::PeriodPlan::new(
            finstack_quant_core::dates::PeriodCalendar::Gregorian,
            vec![],
        )
        .expect("valid period plan"),
    );
    let ctx = ExecutionContext {
        market: &mut market,
        model: Some(&mut model),
        instruments: None,
        calendar: None,
        as_of,
    };

    let curve_id = CurveId::from("VIX");
    assert!(vol_index_parallel_effects(&curve_id, -15.0, &ctx).is_ok());
    assert!(vol_index_parallel_effects(&curve_id, -15.1, &ctx).is_err());
}

/// A single interpolated node is a flat shock curve: every native pillar of
/// the log-linear discount curve (0, 1, 5 and 10Y) moves by the node's size,
/// so the off-pillar 3Y zero rate moves by it too.
#[test]
fn single_interpolated_discount_node_is_a_parallel_shift() {
    let as_of = date!(2025 - 01 - 01);
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .interp(InterpStyle::LogLinear)
        .knots(vec![(0.0, 1.0), (1.0, 0.98), (5.0, 0.90), (10.0, 0.80)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve should build");
    let mut market = MarketContext::new()
        .insert(curve)
        .expect("insert market curve");
    let mut model = FinancialModelSpec::new(
        "test",
        finstack_quant_core::dates::PeriodPlan::new(
            finstack_quant_core::dates::PeriodCalendar::Gregorian,
            vec![],
        )
        .expect("valid period plan"),
    );
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: Some(&mut model),
        instruments: None,
        calendar: None,
        as_of,
    };

    let curve_id = CurveId::from("USD-OIS");
    let provider = CachedRecalibrationProvider::default();
    let env = solve_env(&provider);
    let effects = curve_node_effects(
        CurveKind::Discount,
        &curve_id,
        None,
        &[("3Y".into(), 25.0)],
        TenorMatchMode::Interpolate,
        &CurveApplyCtx::new(&ctx, &env),
    )
    .expect("interpolated discount node bump should apply");

    assert_eq!(effects.len(), 4, "{effects:?}");
    for (effect, time) in effects.iter().zip([0., 1., 5., 10.]) {
        let ScenarioEffect::MarketBump(bump) = effect else {
            panic!("expected discount bump");
        };
        let (_, spec) = bump.target_and_spec().expect("curve bump");
        assert!(
            matches!(spec.bump_type,BumpType::TriangularKeyRate{target_bucket,..} if target_bucket==time)
        );
        assert_eq!(spec.value, 25.);
    }
    crate::ScenarioEngine::default()
        .apply(
            &crate::ScenarioSpec {
                id: "3y-interpolate".into(),
                operations: vec![OperationSpec::CurveNodeBp {
                    curve_kind: CurveKind::Discount,
                    curve_id,
                    discount_curve_id: None,
                    nodes: vec![("3Y".into(), 25.)],
                    match_mode: TenorMatchMode::Interpolate,
                }],
                ..Default::default()
            },
            &mut ctx,
        )
        .expect("apply");
    let actual = ctx.market.get_discount("USD-OIS").unwrap().df(3.).unwrap();
    // Log-linear midpoint of 0.98 and 0.90, sqrt(0.98 * 0.90), times
    // exp(-0.0025 * 3) for the +25bp continuous zero shift at 3Y.
    assert!((actual - 0.9321312840635171).abs() < 1e-10);
}

/// Par-CDS solve-to-par rejects curves that do not carry a lossless replay
/// recipe; stored display spreads are not sufficient quote provenance.
#[test]
fn interpolated_node_bump_on_par_cds_requires_lossless_recipe() {
    use finstack_quant_core::market_data::term_structures::HazardCurve;

    let as_of = date!(2025 - 01 - 01);
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .knots(vec![(0.0, 1.0), (1.0, 0.95), (5.0, 0.80), (10.0, 0.60)])
        .build()
        .expect("discount curve should build");
    let hazard = HazardCurve::builder("USD-CDS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .recovery_rate(0.4)
        .knots(vec![(1.0, 0.01), (5.0, 0.02)])
        .build()
        .expect("hazard curve should build");
    let mut market = MarketContext::new()
        .insert(discount)
        .expect("insert market curve")
        .insert(hazard)
        .expect("insert market curve");
    let mut model = FinancialModelSpec::new(
        "test",
        finstack_quant_core::dates::PeriodPlan::new(
            finstack_quant_core::dates::PeriodCalendar::Gregorian,
            vec![],
        )
        .expect("valid period plan"),
    );
    let ctx = ExecutionContext {
        market: &mut market,
        model: Some(&mut model),
        instruments: None,
        calendar: None,
        as_of,
    };

    let provider = CachedRecalibrationProvider::default();
    let env = solve_env(&provider);
    let error = curve_node_effects(
        CurveKind::ParCDS,
        &CurveId::from("USD-CDS"),
        Some(&CurveId::from("USD-OIS")),
        &[("3Y".into(), 10.0)],
        TenorMatchMode::Interpolate,
        &CurveApplyCtx::new(&ctx, &env),
    )
    .expect_err("display par spreads must not substitute for a replay recipe");

    assert!(error.to_string().contains("no lossless calibration recipe"));
}

fn wti_price_curve(as_of: finstack_quant_core::dates::Date) -> PriceCurve {
    PriceCurve::builder("WTI")
        .kind(finstack_quant_core::market_data::term_structures::PriceCurveKind::Price)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .base_date(as_of)
        .knots([(0.0, 70.0), (1.0, 72.0), (5.0, 75.0)])
        .build()
        .expect("WTI price curve should build")
}

#[test]
fn commodity_parallel_percent_moves_every_knot_and_spot() {
    let as_of = date!(2025 - 01 - 01);
    let mut market = MarketContext::new()
        .insert(wti_price_curve(as_of))
        .expect("insert market curve");
    let mut model = FinancialModelSpec::new(
        "test",
        finstack_quant_core::dates::PeriodPlan::new(
            finstack_quant_core::dates::PeriodCalendar::Gregorian,
            vec![],
        )
        .expect("valid period plan"),
    );
    let engine = ScenarioEngine::default();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: Some(&mut model),
        instruments: None,
        calendar: None,
        as_of,
    };
    engine
        .apply(
            &ScenarioSpec {
                id: "commodity_parallel".into(),
                name: None,
                description: None,
                operations: vec![OperationSpec::CommodityCurveParallelPct {
                    curve_id: "WTI".into(),
                    pct: 10.0,
                }],
                priority: 0,
                template_lineage: Vec::new(),
                resolution_mode: Default::default(),
            },
            &mut ctx,
        )
        .expect("parallel applies");

    let bumped = market.get_price_curve("WTI").expect("price curve");
    assert!((bumped.price(0.0).unwrap() - 77.0).abs() < 1e-12);
    for (t, expected) in [(0.0, 77.0), (1.0, 79.2), (5.0, 82.5)] {
        assert!(
            (bumped.price(t).unwrap() - expected).abs() < 1e-12,
            "price({t}) should be {expected}, got {}",
            bumped.price(t).unwrap()
        );
    }
}

#[test]
fn commodity_exact_node_percent_moves_only_that_pillar() {
    let as_of = date!(2025 - 01 - 01);
    let mut market = MarketContext::new()
        .insert(wti_price_curve(as_of))
        .expect("insert market curve");
    let mut model = FinancialModelSpec::new(
        "test",
        finstack_quant_core::dates::PeriodPlan::new(
            finstack_quant_core::dates::PeriodCalendar::Gregorian,
            vec![],
        )
        .expect("valid period plan"),
    );
    let ctx = ExecutionContext {
        market: &mut market,
        model: Some(&mut model),
        instruments: None,
        calendar: None,
        as_of,
    };
    let effects = commodity_curve_node_pct_effects(
        &CurveId::from("WTI"),
        &[("1Y".into(), -120.0)],
        TenorMatchMode::Exact,
        ctx.market,
    )
    .expect("exact commodity node bump should apply");
    let bumped = effects
        .iter()
        .find_map(|e| match e {
            ScenarioEffect::UpdateCurve(storage) => storage.price().map(|c| (**c).clone()),
            _ => None,
        })
        .expect("price curve update");
    assert!((bumped.price(1.0).unwrap() + 14.4).abs() < 1e-12);
    assert!((bumped.price(0.0).unwrap() - 70.0).abs() < 1e-12);
    assert!((bumped.price(5.0).unwrap() - 75.0).abs() < 1e-12);
}

#[test]
fn commodity_node_percent_too_small_to_represent_is_rejected() {
    let market = MarketContext::new()
        .insert(wti_price_curve(date!(2025 - 01 - 01)))
        .expect("insert market curve");
    let error = commodity_curve_node_pct_effects(
        &CurveId::from("WTI"),
        &[("1Y".into(), f64::from_bits(1))],
        TenorMatchMode::Exact,
        &market,
    )
    .expect_err("a percentage that becomes zero as a fraction must not pass silently");
    assert!(
        matches!(&error, Error::Validation(message)
            if message.starts_with("Commodity price 72 cannot be represented after a ")),
        "{error}"
    );
}

#[test]
fn commodity_single_interpolated_node_moves_every_level() {
    let as_of = date!(2025 - 01 - 01);
    let curve = wti_price_curve(as_of);
    assert_eq!(curve.price(3.0).unwrap(), 73.5);
    let mut market = MarketContext::new()
        .insert(curve)
        .expect("insert market curve");
    let mut model = FinancialModelSpec::new(
        "test",
        finstack_quant_core::dates::PeriodPlan::new(
            finstack_quant_core::dates::PeriodCalendar::Gregorian,
            vec![],
        )
        .expect("valid period plan"),
    );
    let ctx = ExecutionContext {
        market: &mut market,
        model: Some(&mut model),
        instruments: None,
        calendar: None,
        as_of,
    };
    let effects = commodity_curve_node_pct_effects(
        &CurveId::from("WTI"),
        &[("3Y".into(), 10.0)],
        TenorMatchMode::Interpolate,
        ctx.market,
    )
    .expect("interpolated commodity node bump should apply");
    let bumped = effects
        .iter()
        .find_map(|e| match e {
            ScenarioEffect::UpdateCurve(storage) => storage.price().map(|c| (**c).clone()),
            _ => None,
        })
        .expect("price curve update");
    // A single node is a flat shock curve: every level, spot included,
    // rises 10%. 3Y is the midpoint of 72 and 75 (73.5), so 80.85.
    for (t, expected) in [(0.0, 77.0), (1.0, 79.2), (3.0, 80.85), (5.0, 82.5)] {
        assert!(
            (bumped.price(t).unwrap() - expected).abs() < 1e-10,
            "price({t}) should be {expected}, got {}",
            bumped.price(t).unwrap()
        );
    }
}

/// Solve-to-par quote-space pillar bumps for 30/360 pillars 1Y/3Y/5Y, with
/// the number of `TenorExtrapolated` warnings.
fn par_cds_pillar_bumps(nodes: &[(&str, f64)]) -> (Vec<(f64, f64)>, usize) {
    let nodes: Vec<(String, f64)> = nodes.iter().map(|(t, bp)| ((*t).into(), *bp)).collect();
    let result = resolve_bump_targets(
        "USD-CDS",
        &nodes,
        &[1.0, 3.0, 5.0],
        TenorMatchMode::Interpolate,
        NodeClock::Anniversary {
            source: date!(2025 - 01 - 01),
            context: DayCountContext::default(),
            as_of: date!(2025 - 01 - 01),
            day_count: DayCount::Thirty360,
        },
        PillarSet::Positive,
    )
    .expect("targets resolve");
    let extrapolated = result
        .warnings
        .iter()
        .filter(|w| matches!(w, Warning::TenorExtrapolated { .. }))
        .count();
    (result.targets, extrapolated)
}

fn assert_pillar_bumps(seen: &[(f64, f64)], expected: &[(f64, f64)]) {
    assert_eq!(
        seen.len(),
        expected.len(),
        "seen {seen:?}, expected {expected:?}"
    );
    for ((t, bp), (et, ebp)) in seen.iter().zip(expected) {
        assert!(
            (t - et).abs() < 1e-12 && (bp - ebp).abs() < 1e-9,
            "seen {seen:?}, expected {expected:?}"
        );
    }
}

/// Par-CDS quote pillars take the shock curve's value at their time. Under
/// 30/360 from 2025-01-01 the tenors fall on whole years.
#[test]
fn par_cds_pillars_follow_the_shock_curve() {
    // 2Y and 4Y both +10: flat 10 everywhere, so all three pillars move 10.
    let (seen, extrapolated) = par_cds_pillar_bumps(&[("2Y", 10.0), ("4Y", 10.0)]);
    assert_pillar_bumps(&seen, &[(1.0, 10.0), (3.0, 10.0), (5.0, 10.0)]);
    assert_eq!(extrapolated, 0);

    // A single node is a parallel shift.
    let (seen, _) = par_cds_pillar_bumps(&[("18M", 10.0)]);
    assert_pillar_bumps(&seen, &[(1.0, 10.0), (3.0, 10.0), (5.0, 10.0)]);

    // On-pillar nodes 3Y +10, 5Y +20: 1Y is before the first node (flat 10).
    let (seen, _) = par_cds_pillar_bumps(&[("3Y", 10.0), ("5Y", 20.0)]);
    assert_pillar_bumps(&seen, &[(1.0, 10.0), (3.0, 10.0), (5.0, 20.0)]);

    // Twist 2Y +10, 4Y -10: 1Y flat +10, 3Y is the midpoint (0, not sent),
    // 5Y flat -10.
    let (seen, _) = par_cds_pillar_bumps(&[("2Y", 10.0), ("4Y", -10.0)]);
    assert_pillar_bumps(&seen, &[(1.0, 10.0), (5.0, -10.0)]);

    // Both nodes beyond the last pillar: every pillar takes the first one's
    // size flat (6Y +10), and each out-of-range tenor warns.
    let (seen, extrapolated) = par_cds_pillar_bumps(&[("6Y", 10.0), ("7Y", 20.0)]);
    assert_pillar_bumps(&seen, &[(1.0, 10.0), (3.0, 10.0), (5.0, 10.0)]);
    assert_eq!(extrapolated, 2);
}

/// Two tenors that resolve to the same time (2Y and 24M) are one node when
/// their sizes agree and a validation error when they differ.
#[test]
fn same_time_nodes_must_agree() {
    let (seen, _) = par_cds_pillar_bumps(&[("2Y", 10.0), ("24M", 10.0)]);
    assert_pillar_bumps(&seen, &[(1.0, 10.0), (3.0, 10.0), (5.0, 10.0)]);

    let nodes = vec![("2Y".to_string(), 10.0), ("24M".to_string(), 20.0)];
    let err = resolve_bump_targets(
        "USD-CDS",
        &nodes,
        &[1.0, 3.0, 5.0],
        TenorMatchMode::Interpolate,
        NodeClock::Anniversary {
            source: date!(2025 - 01 - 01),
            context: DayCountContext::default(),
            as_of: date!(2025 - 01 - 01),
            day_count: DayCount::Thirty360,
        },
        PillarSet::Positive,
    )
    .err()
    .expect("different sizes at one time must be rejected");
    assert!(
        err.to_string().contains("resolve to the same time"),
        "{err}"
    );
}

/// USD-OIS-shaped discount curve (ACT/365F from 2025-01-15) with pillars at
/// 0, 34, 92, 372, 736, 1826 and 3656 days: only 1826 days (5Y) is a tenor
/// anniversary, the others sit a few days off the 1M/3M/1Y/2Y/10Y grid the
/// way calibrated deposit/swap pillars do.
///
/// Tenor anniversaries from 2025-01-15 (ACT/365F, unadjusted): 1M = 31 days,
/// 3M = 90, 1Y = 365, 2Y = 730, 5Y = 1826 (leap day 2028), 10Y = 3652 (2028,
/// 2032), 30Y = 10957 (seven leap days 2028-2052).
fn off_grid_market() -> MarketContext {
    let knots: Vec<(f64, f64)> = OFF_GRID_TIMES
        .into_iter()
        .zip([1.0, 0.996, 0.99, 0.96, 0.925, 0.83, 0.68])
        .collect();
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(date!(2025 - 01 - 15))
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .knots(knots)
        .build()
        .expect("discount curve should build");
    MarketContext::new().insert(curve).expect("insert curve")
}

// The original day counts divided by 365, each rounded to binary64.
const OFF_GRID_TIMES: [f64; 7] = [
    0.0,
    0.09315068493150686,
    0.25205479452054796,
    1.0191780821917809,
    2.0164383561643837,
    5.002739726027397,
    10.016438356164384,
];

fn discount_node_effects(
    market: &mut MarketContext,
    nodes: &[(&str, f64)],
) -> Result<Vec<ScenarioEffect>> {
    let mut model = FinancialModelSpec::new(
        "test",
        finstack_quant_core::dates::PeriodPlan::new(
            finstack_quant_core::dates::PeriodCalendar::Gregorian,
            vec![],
        )
        .expect("valid period plan"),
    );
    let ctx = ExecutionContext {
        market,
        model: Some(&mut model),
        instruments: None,
        calendar: None,
        as_of: date!(2025 - 01 - 15),
    };
    let provider = CachedRecalibrationProvider::default();
    let env = solve_env(&provider);
    let nodes: Vec<(String, f64)> = nodes.iter().map(|(t, bp)| ((*t).into(), *bp)).collect();
    curve_node_effects(
        CurveKind::Discount,
        &CurveId::from("USD-OIS"),
        None,
        &nodes,
        TenorMatchMode::Interpolate,
        &CurveApplyCtx::new(&ctx, &env),
    )
}

/// Check one shock curve on the off-grid curve: the adapter emits one
/// key-rate bump per pillar with a nonzero shock (`pillar_bp`, one entry
/// per pillar of [`OFF_GRID_TIMES`]) followed by one `TenorExtrapolated`
/// warning per tenor in `warned`; after the engine applies the request,
/// each pillar's continuous zero rate has moved by its shock, and so has a
/// point 10 days in, which sits between the 0 and 34-day pillars.
fn check_off_grid_shock_curve(
    nodes: &[(&str, f64)],
    pillar_bp: [f64; 7],
    delivered_decimal: [f64; 6],
    final_rates: [f64; 6],
    warned: &[&str],
) {
    let effects =
        discount_node_effects(&mut off_grid_market(), nodes).expect("shock curve applies");
    let bumps: Vec<(f64, f64)> = effects
        .iter()
        .filter_map(|effect| match effect {
            ScenarioEffect::MarketBump(bump) => {
                let (_, spec) = bump.target_and_spec().expect("curve bump");
                match spec.bump_type {
                    BumpType::TriangularKeyRate { target_bucket, .. } => {
                        Some((target_bucket, spec.value))
                    }
                    BumpType::Parallel => panic!("unexpected parallel bump {spec:?}"),
                }
            }
            _ => None,
        })
        .collect();
    let expected: Vec<(f64, f64)> = OFF_GRID_TIMES
        .into_iter()
        .zip(pillar_bp)
        .filter(|(_, bp)| *bp != 0.0)
        .collect();
    assert_pillar_bumps(&bumps, &expected);
    let warnings: Vec<String> = effects
        .iter()
        .filter_map(|effect| match effect {
            ScenarioEffect::Warning(Warning::TenorExtrapolated { detail, .. }) => {
                Some(detail.clone())
            }
            ScenarioEffect::Warning(other) => panic!("unexpected warning {other:?}"),
            _ => None,
        })
        .collect();
    assert_eq!(warnings.len(), warned.len(), "{warnings:?}");
    for (detail, tenor) in warnings.iter().zip(warned) {
        assert!(detail.contains(&format!("'{tenor}'")), "{detail}");
    }

    let mut market = off_grid_market();
    let before = market.get_discount("USD-OIS").expect("curve");
    let mut model = FinancialModelSpec::new(
        "test",
        finstack_quant_core::dates::PeriodPlan::new(
            finstack_quant_core::dates::PeriodCalendar::Gregorian,
            vec![],
        )
        .expect("valid period plan"),
    );
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: Some(&mut model),
        instruments: None,
        calendar: None,
        as_of: date!(2025 - 01 - 15),
    };
    crate::ScenarioEngine::default()
        .apply(
            &crate::ScenarioSpec {
                id: "off-grid-shock-curve".into(),
                operations: vec![OperationSpec::CurveNodeBp {
                    curve_kind: CurveKind::Discount,
                    curve_id: "USD-OIS".into(),
                    discount_curve_id: None,
                    nodes: nodes.iter().map(|(t, bp)| ((*t).into(), *bp)).collect(),
                    match_mode: TenorMatchMode::Interpolate,
                }],
                ..Default::default()
            },
            &mut ctx,
        )
        .expect("shock curve applies through the engine");
    let after = ctx.market.get_discount("USD-OIS").expect("curve");
    let cc = finstack_quant_core::math::Compounding::Continuous;
    // Independent 65-digit decimal evaluations of -365 log(D)/days
    // and the shifted zeros using the rational day weights below. Allow
    // 1e-14 for factor, interpolation and log rounding. Retain the separate
    // 1e-12 change control with its original binary64 bp-to-decimal values.
    let initial_rates = [
        0.04302728853240202,
        0.039873615070956804,
        0.04005383870939011,
        0.038662992712560906,
        0.037245507141235,
        0.03850295555152473,
    ];
    // Both endpoints of the front segment carry the same shock. The
    // 10-day zero therefore has the same controls as the 34-day zero.
    for (i, time) in OFF_GRID_TIMES
        .into_iter()
        .skip(1)
        .enumerate()
        .chain([(0, 0.0273972602739726)])
    {
        let opening = before.zero_rate(time, cc).unwrap();
        let closing = after.zero_rate(time, cc).unwrap();
        assert!(
            (opening - initial_rates[i]).abs() < 1e-14,
            "{nodes:?} at {time}: opening {opening}"
        );
        assert!(
            (closing - final_rates[i]).abs() < 1e-14,
            "{nodes:?} at {time}: closing {closing}"
        );
        assert!(
            (closing - opening - delivered_decimal[i]).abs() < 1e-12,
            "{nodes:?} at {time}: opening {opening}, closing {closing}"
        );
    }
}

/// Bull steepener 2Y -50, 10Y -10 (730 and 3652 days; slope 40 bp over 2922
/// days). Pillars up to 372 days are before 2Y (flat -50); 736 days is
/// -50 + 40·6/2922 = -49.917864476386036; 1826 days is -50 + 40·1096/2922 =
/// -34.996577686516085; 3656 days is past 10Y (flat -10).
#[test]
fn off_grid_bull_steepener_follows_the_shock_curve() {
    check_off_grid_shock_curve(
        &[("2Y", -50.0), ("10Y", -10.0)],
        [
            -50.0,
            -50.0,
            -50.0,
            -50.0,
            -49.917864476386036,
            -34.99657768651608,
            -10.0,
        ],
        [
            -0.005,
            -0.005,
            -0.005,
            -0.004991786447638604,
            -0.0034996577686516087,
            -0.001,
        ],
        [
            0.03802728853240202,
            0.03487361507095681,
            0.03505383870939011,
            0.0336712062649223,
            0.03374584937258339,
            0.037502955551524726,
        ],
        &[],
    );
}

/// Bear steepener 2Y +10, 10Y +50: the same 40 bp over 2922 days, so 736
/// days is 10 + 240/2922 = 10.082135523613963 and 1826 days is
/// 10 + 43840/2922 = 25.003422313483915.
#[test]
fn off_grid_bear_steepener_follows_the_shock_curve() {
    check_off_grid_shock_curve(
        &[("2Y", 10.0), ("10Y", 50.0)],
        [
            10.0,
            10.0,
            10.0,
            10.0,
            10.082135523613964,
            25.003422313483917,
            50.0,
        ],
        [
            0.001,
            0.001,
            0.001,
            0.0010082135523613964,
            0.002500342231348392,
            0.005,
        ],
        [
            0.04402728853240202,
            0.040873615070956805,
            0.04105383870939011,
            0.03967120626492231,
            0.03974584937258339,
            0.043502955551524725,
        ],
        &[],
    );
}

/// Twist 2Y -25, 5Y 0, 10Y +25: 736 days is -25 + 25·6/1096 =
/// -24.863138686131386; the 1826-day pillar sits exactly at 5Y and takes
/// its size, 0, so no bump is sent for it; 3656 days is flat +25.
#[test]
fn off_grid_twist_follows_the_shock_curve() {
    check_off_grid_shock_curve(
        &[("2Y", -25.0), ("5Y", 0.0), ("10Y", 25.0)],
        [-25.0, -25.0, -25.0, -25.0, -24.863138686131386, 0.0, 25.0],
        [
            -0.0025,
            -0.0025,
            -0.0025,
            -0.002486313868613139,
            0.0,
            0.0025,
        ],
        [
            0.04052728853240202,
            0.0373736150709568,
            0.037553838709390115,
            0.03617667884394777,
            0.037245507141235,
            0.04100295555152473,
        ],
        &[],
    );
}

/// Steepener 1M 0 / 3M 0 / 1Y 7 / 2Y 20 / 5Y 60 / 10Y 80 (31, 90, 365, 730,
/// 1826, 3652 days). 0 days is before 1M (flat 0); 34 days lies between the
/// two zero nodes; 92 days is 7·2/275 = 0.05090909090909091; 372 days is
/// 7 + 13·7/365 = 7.249315068493151; 736 days is 20 + 40·6/1096 =
/// 20.218978102189780; 1826 days is exactly 5Y (60); 3656 days is flat 80.
#[test]
fn off_grid_steepener_with_zero_front_nodes_follows_the_shock_curve() {
    check_off_grid_shock_curve(
        &[
            ("1M", 0.0),
            ("3M", 0.0),
            ("1Y", 7.0),
            ("2Y", 20.0),
            ("5Y", 60.0),
            ("10Y", 80.0),
        ],
        [
            0.0,
            0.0,
            0.05090909090909091,
            7.249315068493151,
            20.21897810218978,
            60.0,
            80.0,
        ],
        [
            0.0,
            5.090909090909091e-06,
            0.0007249315068493151,
            0.002021897810218978,
            0.006,
            0.008,
        ],
        [
            0.04302728853240202,
            0.03987870598004772,
            0.04077877021623943,
            0.04068489052277988,
            0.043245507141235,
            0.04650295555152473,
        ],
        &[],
    );
}

/// covid_2020 template rate nodes 2Y -30, 10Y +10, 30Y +20. 736 days is
/// -30 + 40·6/2922 = -29.917864476386036; 1826 days is -30 + 40·1096/2922 =
/// -14.996577686516085; 3656 days lies between 10Y (3652) and 30Y (10957):
/// 10 + 10·4/7305 = 10.005475701574264. 30Y is past the last pillar and
/// warns.
#[test]
fn off_grid_covid_2020_rate_nodes_follow_the_shock_curve() {
    check_off_grid_shock_curve(
        &[("2Y", -30.0), ("10Y", 10.0), ("30Y", 20.0)],
        [
            -30.0,
            -30.0,
            -30.0,
            -30.0,
            -29.917864476386036,
            -14.996577686516085,
            10.005475701574264,
        ],
        [
            -0.003,
            -0.003,
            -0.003,
            -0.002991786447638604,
            -0.0014996577686516087,
            0.0010005475701574265,
        ],
        [
            0.04002728853240202,
            0.0368736150709568,
            0.037053838709390115,
            0.0356712062649223,
            0.03574584937258339,
            0.03950350312168215,
        ],
        &["30Y"],
    );
}

/// gfc_2008 template rate nodes 2Y -50, 5Y 0, 10Y +50, 30Y +75. 736 days is
/// -50 + 50·6/1096 = -49.72627737226277; 1826 days is exactly 5Y (0, not
/// sent); 3656 days is 50 + 25·4/7305 = 50.01368925393566. 30Y warns.
#[test]
fn off_grid_gfc_2008_rate_nodes_follow_the_shock_curve() {
    check_off_grid_shock_curve(
        &[("2Y", -50.0), ("5Y", 0.0), ("10Y", 50.0), ("30Y", 75.0)],
        [
            -50.0,
            -50.0,
            -50.0,
            -50.0,
            -49.72627737226277,
            0.0,
            50.01368925393566,
        ],
        [
            -0.005,
            -0.005,
            -0.005,
            -0.004972627737226278,
            0.0,
            0.005001368925393566,
        ],
        [
            0.03802728853240202,
            0.03487361507095681,
            0.03505383870939011,
            0.03369036497533463,
            0.037245507141235,
            0.043504324476918294,
        ],
        &["30Y"],
    );
}

#[test]
fn curve_lookups_preserve_wrong_curve_type_error() {
    use finstack_quant_core::InputError;
    use finstack_quant_core::market_data::term_structures::{ForwardCurve, HazardCurve};

    let as_of = date!(2025 - 01 - 01);
    let forward = ForwardCurve::builder("USD-OIS")
        .base_date(as_of)
        .index_tenor(Tenor::quarterly())
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::Linear)
        .extrapolation(ExtrapolationPolicy::Flat)
        .knots([(0.0, 1.0), (1.0, 0.96)])
        .build()
        .expect("forward curve should build");
    let hazard = HazardCurve::builder("USD-CDS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .recovery_rate(0.4)
        .knots([(1.0, 0.01), (5.0, 0.02)])
        .build()
        .expect("hazard curve should build");
    let mut market = MarketContext::new()
        .insert(forward)
        .expect("insert forward")
        .insert(hazard)
        .expect("insert hazard");
    let ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of,
    };
    let provider = CachedRecalibrationProvider::default();
    let env = solve_env(&provider);
    let apply_ctx = CurveApplyCtx::new(&ctx, &env);

    let par_err = curve_parallel_effects(
        CurveKind::Discount,
        &CurveId::from("USD-OIS"),
        None,
        10.0,
        &apply_ctx,
    )
    .expect_err("wrong curve type must fail");
    assert!(matches!(
        par_err,
        crate::Error::Core(finstack_quant_core::Error::Input(
            InputError::WrongCurveType {
                ref id,
                ref expected,
                ref actual,
            }
        )) if id == "USD-OIS" && expected == "Discount" && actual == "Forward"
    ));

    let node_err = curve_node_effects(
        CurveKind::Discount,
        &CurveId::from("USD-OIS"),
        None,
        &[("1Y".into(), 10.0)],
        TenorMatchMode::Exact,
        &apply_ctx,
    )
    .expect_err("wrong curve type must fail");
    assert!(matches!(
        node_err,
        crate::Error::Core(finstack_quant_core::Error::Input(
            InputError::WrongCurveType {
                ref id,
                ref expected,
                ref actual,
            }
        )) if id == "USD-OIS" && expected == "Discount" && actual == "Forward"
    ));

    let disc_err = resolve_discount_curve_id(
        ctx.market,
        Some(&CurveId::from("USD-OIS")),
        &CurveId::from("USD-CDS"),
    )
    .expect_err("non-discount curve must fail");
    assert!(matches!(
        disc_err,
        crate::Error::Core(finstack_quant_core::Error::Input(
            InputError::WrongCurveType {
                ref id,
                ref expected,
                ref actual,
            }
        )) if id == "USD-OIS" && expected == "Discount" && actual == "Forward"
    ));
}

#[test]
fn exact_rejects_same_pillar_even_with_equal_shocks() {
    // The 5Y anniversary and 60M anniversary are both 2030-01-15, which
    // is the 1826-day USD-OIS pillar. Only Interpolate admits coalescing.
    for second in ["5Y", "60M", "2030-01-15", "time:5.002739726027397"] {
        let spec = ScenarioSpec {
            id: "same-pillar".into(),
            operations: vec![OperationSpec::CurveNodeBp {
                curve_kind: CurveKind::Discount,
                curve_id: "USD-OIS".into(),
                discount_curve_id: None,
                nodes: vec![("5Y".into(), 10.0), (second.into(), 10.0)],
                match_mode: TenorMatchMode::Exact,
            }],
            ..Default::default()
        };
        let err = crate::apply_scenario(
            &spec,
            off_grid_market(),
            date!(2025 - 01 - 15),
            None,
            None,
            None,
            None,
        )
        .err()
        .expect("repeated exact target");
        assert!(err.to_string().contains("Duplicate exact node"), "{err}");
    }
}

#[test]
fn zero_curve_keeps_the_authored_coordinate_and_extrapolation_evidence() {
    let spec = ScenarioSpec {
        id: "zero-rate".into(),
        operations: vec![OperationSpec::CurveNodeBp {
            curve_kind: CurveKind::Discount,
            curve_id: "USD-OIS".into(),
            discount_curve_id: None,
            nodes: vec![("2025-01-15+2Y".into(), 0.0), ("30Y".into(), 0.0)],
            match_mode: TenorMatchMode::Interpolate,
        }],
        ..Default::default()
    };
    let result = crate::apply_scenario(
        &spec,
        off_grid_market(),
        date!(2025 - 01 - 15),
        None,
        None,
        None,
        None,
    )
    .expect("zero off-grid shock");
    let action = &result.report.actions[0];
    assert_eq!(action.changed_effects, 0);
    assert_eq!(action.shock_count, 0);
    let delivery = action.curve.as_ref().expect("curve");
    let OperationSpec::CurveNodeBp {
        nodes, match_mode, ..
    } = &delivery.request
    else {
        panic!("missing node request")
    };
    assert_eq!(*match_mode, TenorMatchMode::Interpolate);
    assert_eq!(nodes, &[("2025-01-15+2Y".into(), 0.0), ("30Y".into(), 0.0)]);
    assert!(matches!(
        result.report.warnings.as_slice(), [Warning::TenorExtrapolated {curve_id, detail}]
            if curve_id == "USD-OIS" && detail.contains("30Y")
    ));
    let mut forged = result.report.clone();
    forged.warnings.clear();
    assert!(forged.validate_evidence().is_err());
    // Equivalent date and zero delivery. The authored selector is still
    // different, so the check must fail independently of envelope hashes.
    let mut forged = result.report.clone();
    let OperationSpec::CurveNodeBp { nodes, .. } =
        &mut forged.actions[0].curve.as_mut().expect("curve").request
    else {
        panic!("missing node request")
    };
    nodes[0].0 = "24M".into();
    assert!(
        forged
            .validate_curve_shocks(&spec.operations, &result.market)
            .is_err()
    );
    let wire = serde_json::to_string(result.to_envelope()).expect("wire");
    crate::ApplicationResult::from_json(&wire).expect("admit snapshot");
    let mut tampered: serde_json::Value = serde_json::from_str(&wire).expect("wire");
    tampered["report"]["actions"][0]["curve"]["request"]["nodes"][0][0] = "24M".into();
    assert!(crate::ApplicationResult::from_json(&tampered.to_string()).is_err());
}

#[test]
fn curve_delivery_checks_the_opening_owner_and_resolved_shock() {
    let as_of = date!(2025 - 01 - 01);
    let mut market = MarketContext::new()
        .insert(wti_price_curve(as_of))
        .expect("oil");
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of,
    };
    let spec = ScenarioSpec {
        id: "audit-oil".into(),
        operations: vec![OperationSpec::CommodityCurveParallelPct {
            curve_id: "WTI".into(),
            pct: 10.0,
        }],
        ..Default::default()
    };
    let mut report = ScenarioEngine::default()
        .apply(&spec, &mut ctx)
        .expect("oil shock");
    let delivery = report.actions[0].curve.as_ref().expect("curve");
    let finstack_quant_core::market_data::context::CurveState::Price(result) = &delivery.after
    else {
        panic!("expected price delivery")
    };
    // A ten percent increase on the stated 70, 72 and 75 USD/bbl inputs.
    assert_eq!(result.prices(), &[77.0, 79.2, 82.5]);
    report.validate_evidence().expect("consistent");
    let mut forged = report.clone();
    forged.actions[0].curve.as_mut().expect("curve").before = delivery.after.clone();
    assert!(forged.validate_evidence().is_err());
    let crate::ShockMagnitude::Uniform { value, .. } = &mut report.applied_shocks[0].shock else {
        panic!("expected percent delivery")
    };
    *value = 20.0;
    assert!(report.validate_evidence().is_err());
}
