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
        source_markets: None,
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

    let effects = vol_index_node_effects(
        &CurveId::from("VIX"),
        &[("0Y".into(), 1.0)],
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
                nodes: vec![("3M".into(), 1.0)],
                match_mode: TenorMatchMode::Exact,
            },
            OperationSpec::VolIndexNodePts {
                curve_id: "VIX".into(),
                nodes: vec![("3M".into(), 1.0)],
                match_mode: TenorMatchMode::Exact,
            },
        ],
        priority: 0,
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

    let updated_forward = market.get_forward("USD-SOFR").expect("forward exists");
    assert_eq!(updated_forward.index_tenor(), Some(Tenor::quarterly()));
    assert_eq!(updated_forward.day_count(), DayCount::Act365F);
    assert_eq!(updated_forward.interp_style(), InterpStyle::CubicHermite);
    assert_eq!(updated_forward.extrapolation(), ExtrapolationPolicy::Error);
    assert_eq!(updated_forward.fx_policy(), Some("preserve-me"));

    let updated_vol = market.get_vol_index_curve("VIX").expect("vol exists");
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

/// Off-pillar interpolated node bump on a log-linear discount curve
/// delivers the requested zero shift at the request tenor under the
/// native interpolant, with no first-order warning.
#[test]
fn interpolated_node_bump_on_discount_curve_hits_native_interpolant() {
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

    assert!(
        !effects.iter().any(|e| matches!(
            e,
            ScenarioEffect::Warning(Warning::InterpolatedNodeBumpFirstOrder { .. })
        )),
        "direct-shift interpolated discount bump must not warn first-order, got {effects:?}"
    );

    assert_eq!(effects.len(), 2);
    for (effect, time) in effects.iter().zip([1., 5.]) {
        let ScenarioEffect::MarketBump(bump) = effect else {
            panic!("expected discount bump");
        };
        let (_, spec) = bump.target_and_spec().expect("curve bump");
        assert!(
            matches!(spec.bump_type,BumpType::TriangularKeyRate{target_bucket,..} if target_bucket==time)
        );
        assert!((spec.value - 25.).abs() < 1e-9);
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
    // Log-linear midpoint of 0.98 and 0.90 with +25bp continuous zero.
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
        None,
        &[("3Y".into(), 10.0)],
        TenorMatchMode::Interpolate,
        &CurveApplyCtx::new(&ctx, &env),
    )
    .expect_err("display par spreads must not substitute for a replay recipe");

    assert!(error.to_string().contains("no lossless calibration recipe"));
}

/// The first-order warning must not fire when no approximation is in
/// play: exact pillar matches (Σw² = 1) and direct-shift curve kinds
/// (forward) deliver the shock exactly.
#[test]
fn exact_and_direct_shift_node_bumps_do_not_warn_first_order() {
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};

    let as_of = date!(2025 - 01 - 01);
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots(vec![(0.0, 1.0), (1.0, 0.98), (5.0, 0.90), (10.0, 0.80)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve should build");
    let forward = ForwardCurve::builder("USD-SOFR")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([
            (0.0, 1.0),
            (1.0, 0.9792189645694596),
            (5.0, 0.8958341352965282),
        ])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("forward curve should build");
    let mut market = MarketContext::new()
        .insert(discount)
        .expect("insert market curve")
        .insert(forward)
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
    // Exact pillar hit on a direct-shift discount curve: no approximation.
    let effects = curve_node_effects(
        CurveKind::Discount,
        &CurveId::from("USD-OIS"),
        None,
        &[("5Y".into(), 25.0)],
        TenorMatchMode::Exact,
        &CurveApplyCtx::new(&ctx, &env),
    )
    .expect("exact discount node bump should apply");
    assert!(
        !effects.iter().any(|e| matches!(
            e,
            ScenarioEffect::Warning(Warning::InterpolatedNodeBumpFirstOrder { .. })
        )),
        "exact pillar bump must not warn first-order"
    );

    // Off-pillar interpolated bump on a direct-shift (forward) curve: the
    // 1/Σw² correction is exact there, so no warning either.
    let effects = curve_node_effects(
        CurveKind::Forward,
        &CurveId::from("USD-SOFR"),
        None,
        &[("3Y".into(), 25.0)],
        TenorMatchMode::Interpolate,
        &CurveApplyCtx::new(&ctx, &env),
    )
    .expect("interpolated forward node bump should apply");
    assert!(
        !effects.iter().any(|e| matches!(
            e,
            ScenarioEffect::Warning(Warning::InterpolatedNodeBumpFirstOrder { .. })
        )),
        "direct-shift interpolated bump must not warn first-order"
    );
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
fn commodity_interpolated_node_hits_native_price_percent() {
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
    let expected = 80.85; // 3Y is the midpoint of 72 and 75.
    assert!(
        (bumped.price(3.0).unwrap() - expected).abs() < 1e-10,
        "price(3Y) should move +10%: got {} expected {expected}",
        bumped.price(3.0).unwrap()
    );
}

#[test]
fn commodity_relative_shock_handles_exact_zero_and_underflow() {
    assert_eq!(checked_commodity_level(70.0, -100.0).unwrap(), 0.0);
    assert!(checked_commodity_level(f64::from_bits(1), -99.0).is_err());
    assert!(checked_commodity_level(70.0, f64::from_bits(1)).is_err());
    assert!(checked_commodity_level(f64::MAX, 100.0).is_err());
}

/// Solve-to-par quote-space pillar bumps for 30/360 pillars 1Y/3Y/5Y.
fn par_cds_pillar_bumps(nodes: &[(&str, f64)]) -> (Vec<(f64, f64)>, usize) {
    let nodes: Vec<(String, f64)> = nodes.iter().map(|(t, bp)| ((*t).into(), *bp)).collect();
    let result = resolve_bump_targets(
        "USD-CDS",
        &nodes,
        &[1.0, 3.0, 5.0],
        TenorMatchMode::Interpolate,
        NodeClock::Anniversary {
            as_of: date!(2025 - 01 - 01),
            day_count: DayCount::Thirty360,
        },
        BumpDelivery::SolveToPar,
    )
    .expect("targets resolve");
    let first_order = result
        .warnings
        .iter()
        .filter(|w| matches!(w, Warning::InterpolatedNodeBumpFirstOrder { .. }))
        .count();
    (result.targets, first_order)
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

/// Two off-pillar nodes sharing the 3Y pillar: minimise a²+b²+c² subject
/// to (a+b)/2 = 10 and (b+c)/2 = 10 → a = c = 20/3, b = 40/3. Each pillar
/// is sent once (the hazard replay rejects duplicate quote targets).
#[test]
fn par_cds_interpolated_nodes_share_pillars_by_joint_min_norm_solve() {
    let (seen, first_order) = par_cds_pillar_bumps(&[("2Y", 10.0), ("4Y", 10.0)]);
    assert_pillar_bumps(
        &seen,
        &[
            (1.0, 6.666666666666667),
            (3.0, 13.333333333333334),
            (5.0, 6.666666666666667),
        ],
    );
    assert_eq!(
        first_order, 2,
        "one first-order warning per off-pillar node"
    );
}

/// On-pillar nodes bump only their own pillars; the zero 1Y bump is dropped.
#[test]
fn par_cds_on_pillar_interpolated_nodes_send_only_their_pillars() {
    let (seen, first_order) = par_cds_pillar_bumps(&[("3Y", 10.0), ("5Y", 10.0)]);
    assert_pillar_bumps(&seen, &[(3.0, 10.0), (5.0, 10.0)]);
    assert_eq!(first_order, 0, "on-pillar nodes are not interpolated");
}

/// A single off-pillar node keeps the 1/Σw² split: 2Y at weights ½/½
/// puts the full 10 bp on both 1Y and 3Y.
#[test]
fn par_cds_single_interpolated_node_keeps_min_norm_split() {
    let (seen, first_order) = par_cds_pillar_bumps(&[("2Y", 10.0)]);
    assert_pillar_bumps(&seen, &[(1.0, 10.0), (3.0, 10.0)]);
    assert_eq!(first_order, 1);

    // Weights ¾/¼ at 1.5Y: x = w·r/Σw² = (0.75, 0.25)·10/0.625.
    let (seen, _) = par_cds_pillar_bumps(&[("18M", 10.0)]);
    assert_pillar_bumps(&seen, &[(1.0, 12.0), (3.0, 4.0)]);
}

/// A twist through the shared 3Y pillar leaves it untouched:
/// (a+b)/2 = 10, (b+c)/2 = -10 → a = 20, b = 0 (dropped), c = -20.
#[test]
fn par_cds_interpolated_twist_drops_the_shared_pillar() {
    let (seen, _) = par_cds_pillar_bumps(&[("2Y", 10.0), ("4Y", -10.0)]);
    assert_pillar_bumps(&seen, &[(1.0, 20.0), (5.0, -20.0)]);
}

/// Flat-extrapolated nodes beyond 5Y all land on the 5Y pillar: equal
/// sizes are delivered once, conflicting sizes cannot be and are rejected.
#[test]
fn par_cds_extrapolated_nodes_on_one_pillar_must_agree() {
    let (seen, _) = par_cds_pillar_bumps(&[("6Y", 10.0), ("7Y", 10.0)]);
    assert_pillar_bumps(&seen, &[(5.0, 10.0)]);

    let nodes = vec![("6Y".to_string(), 10.0), ("7Y".to_string(), 20.0)];
    let err = resolve_bump_targets(
        "USD-CDS",
        &nodes,
        &[1.0, 3.0, 5.0],
        TenorMatchMode::Interpolate,
        NodeClock::Anniversary {
            as_of: date!(2025 - 01 - 01),
            day_count: DayCount::Thirty360,
        },
        BumpDelivery::SolveToPar,
    )
    .err()
    .expect("conflicting shocks on one pillar must be rejected");
    assert!(
        err.to_string().contains("cannot be delivered together"),
        "{err}"
    );
}

/// USD-OIS-shaped discount curve (ACT/365F from 2025-01-15) with pillars at
/// 34, 92, 372, 736, 1826 and 3656 days: only 1826 days (5Y) is a tenor
/// anniversary, the others sit a few days off the 1M/3M/1Y/2Y/10Y grid the
/// way calibrated deposit/swap pillars do.
fn off_grid_market() -> MarketContext {
    let knots: Vec<(f64, f64)> = [0.0, 34.0, 92.0, 372.0, 736.0, 1826.0, 3656.0]
        .into_iter()
        .zip([1.0, 0.996, 0.99, 0.96, 0.925, 0.83, 0.68])
        .map(|(days, df)| (days / 365.0, df))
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

/// Requests that resolve onto (nearly) the same pillars with different sizes
/// are rejected, whether the pillars sit on the tenor grid or a few days off
/// it. Off the grid the linear system is exactly solvable only by moving a
/// neighbouring pillar by thousands of bp (e.g. 10Y = 3652/365 has weight
/// 4/1830 on the 5Y pillar, so 10Y +50 with 30Y +75 flat on the 3656-day
/// pillar needs (50·1830 − 75·1826)/4 = −11,362.5 bp there).
#[test]
fn off_grid_pillars_reject_near_conflicting_node_shocks() {
    let cases: [&[(&str, f64)]; 5] = [
        &[("10Y", 50.0), ("30Y", 75.0)],
        // covid_2020 and gfc_2008 template rate nodes.
        &[("2Y", -30.0), ("10Y", 10.0), ("30Y", 20.0)],
        &[("2Y", -50.0), ("5Y", 0.0), ("10Y", 50.0), ("30Y", 75.0)],
        // An all-positive steepener: 2Y (730 days) sits 6 days short of the
        // 736-day pillar and 3Y pins that pillar, so delivering 2Y exactly
        // needs the 372-day pillar to fall by over 100 bp. A larger 10Y node
        // elsewhere on the curve must not mask it.
        &[("2Y", 20.0), ("3Y", 25.0), ("5Y", 30.0), ("10Y", 35.0)],
        &[
            ("1M", 5.0),
            ("3M", 10.0),
            ("1Y", 15.0),
            ("2Y", 20.0),
            ("3Y", 25.0),
            ("5Y", 30.0),
            ("10Y", 35.0),
        ],
    ];
    for nodes in cases {
        let err = discount_node_effects(&mut off_grid_market(), nodes)
            .err()
            .unwrap_or_else(|| panic!("{nodes:?} must be rejected"));
        assert!(
            err.to_string().contains("cannot be delivered together"),
            "{nodes:?}: {err}"
        );
    }

    // The same 10Y/30Y request on pillars exactly at the tenor anniversaries
    // is an exact conflict on the 10Y pillar and is rejected the same way.
    let on_grid = DiscountCurve::builder("USD-OIS")
        .base_date(date!(2025 - 01 - 15))
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .knots(vec![
            (0.0, 1.0),
            (365.0 / 365.0, 0.96),
            (730.0 / 365.0, 0.925),
            (1826.0 / 365.0, 0.83),
            (3652.0 / 365.0, 0.68),
        ])
        .build()
        .expect("discount curve should build");
    let mut market = MarketContext::new().insert(on_grid).expect("insert curve");
    let err = discount_node_effects(&mut market, &[("10Y", 50.0), ("30Y", 75.0)])
        .expect_err("on-grid conflict must be rejected");
    assert!(
        err.to_string().contains("cannot be delivered together"),
        "{err}"
    );
}

/// Well-separated requests on the off-grid curve still deliver: each
/// requested tenor's continuous zero rate moves by exactly its size, and a
/// node at the one anniversary pillar (5Y = 1826 days) is a single full-size
/// key-rate bump on that pillar.
#[test]
fn off_grid_steepener_with_zero_front_nodes_is_delivered() {
    // Every pillar named, the short end unchanged: the joint solve may put a
    // small share on the t = 0 knot coupled to zero-size nodes, which is not a
    // blow-up and must not be rejected.
    let nodes = [
        ("1M", 0.0),
        ("3M", 0.0),
        ("1Y", 7.0),
        ("2Y", 20.0),
        ("5Y", 60.0),
        ("10Y", 80.0),
    ];
    discount_node_effects(&mut off_grid_market(), &nodes).expect("steepener applies");
}

#[test]
fn off_grid_pillars_deliver_separated_node_shocks_exactly() {
    let effects = discount_node_effects(&mut off_grid_market(), &[("5Y", 25.0)])
        .expect("on-pillar node applies");
    assert_eq!(effects.len(), 1, "{effects:?}");
    let ScenarioEffect::MarketBump(bump) = &effects[0] else {
        panic!("expected discount bump, got {effects:?}");
    };
    let (_, spec) = bump.target_and_spec().expect("curve bump");
    assert!(
        matches!(spec.bump_type, BumpType::TriangularKeyRate { target_bucket, .. }
            if target_bucket == 1826.0 / 365.0),
        "{spec:?}"
    );
    // Native-interpolant delivery tolerance is 1e-12 in decimal rate = 1e-8 bp.
    assert!((spec.value - 25.0).abs() < 1e-8, "{spec:?}");

    let nodes = [("2Y", -50.0), ("5Y", 0.0), ("10Y", 50.0)];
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
                id: "off-grid-steepener".into(),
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
        .expect("separated nodes apply");
    let after = ctx.market.get_discount("USD-OIS").expect("curve");
    // Tenor anniversaries from 2025-01-15 under ACT/365F: 730, 1826, 3652 days.
    for ((tenor, bp), days) in nodes.iter().zip([730.0, 1826.0, 3652.0]) {
        let t = days / 365.0;
        let cc = finstack_quant_core::math::Compounding::Continuous;
        let moved = after.zero_rate(t, cc).unwrap() - before.zero_rate(t, cc).unwrap();
        assert!(
            (moved - bp * 1e-4).abs() < 1e-12,
            "{tenor}: zero moved {moved}, requested {bp} bp"
        );
    }
}
