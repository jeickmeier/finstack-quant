//! Benchmarks for market-context bumping (greeks/scenario hot path).
//!
//! Single-factor finite-difference greeks bump the shared `MarketContext` many
//! times (two sides per factor, across a portfolio). `MarketContext::bump`
//! returns a fresh perturbed context, so its cost scales with how much of the
//! context is copied per bump; this measures that against context size.

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::bumps::{
    BumpMode, BumpSpec, BumpType, BumpUnits, MarketBump, MarketDataTarget,
};
use finstack_quant_core::market_data::context::{MarketContext, MarketContextState};
use finstack_quant_core::market_data::hierarchy::{
    HierarchyTarget, MarketDataHierarchy, TagFilter, TagPredicate,
};
use finstack_quant_core::market_data::scalars::{
    MarketScalar, ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
};
use finstack_quant_core::market_data::surfaces::VolSurface;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use std::hint::black_box;

#[path = "../tests/market_data/hierarchy_json.rs"]
mod hierarchy_json;
use hierarchy_json::HierarchyJson;
use std::sync::Arc;
use time::Month;

fn base_date() -> Date {
    Date::from_calendar_date(2025, Month::January, 1).expect("valid fixture date")
}

fn discount_curve(id: &str) -> DiscountCurve {
    let knots: Vec<(f64, f64)> = (0..40)
        .map(|i| {
            let t = (i as f64) * 0.5;
            (t, (-0.04 * t).exp())
        })
        .collect();
    DiscountCurve::builder(id)
        .base_date(base_date())
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .knots(knots)
        .build()
        .expect("valid discount curve fixture")
}

/// Build a context with `n_curves` discount curves.
fn build_context(n_curves: usize) -> (MarketContext, CurveId) {
    let mut ctx = MarketContext::new();
    let mut first = None;
    for i in 0..n_curves {
        let id = format!("CURVE_{i}");
        if first.is_none() {
            first = Some(CurveId::from(id.as_str()));
        }
        ctx.insert_mut(discount_curve(&id))
            .expect("insert market curve");
    }
    (ctx, first.expect("at least one curve"))
}

fn check_bump(ctx: &MarketContext, bumped: &MarketContext, target: &CurveId, n_curves: usize) {
    assert_eq!(ctx.len(), n_curves);
    assert_eq!(bumped.len(), n_curves);
    assert_eq!(ctx.curve_ids(), bumped.curve_ids());
    for id in ctx.curve_ids() {
        let original = ctx.get_discount(id.as_str()).expect("original curve");
        let after = bumped.get_discount(id.as_str()).expect("bumped curve");
        assert_eq!(original.id(), after.id());
        assert_eq!(original.knots(), after.knots());
        assert_eq!(original.len(), 40);
        if id == target {
            assert!(!Arc::ptr_eq(&original, &after));
            for (&t, &stored_df) in original.knots().iter().zip(original.dfs()) {
                let unchanged = (-0.04 * t).exp();
                assert_eq!(stored_df.to_bits(), unchanged.to_bits());
                let expected = stored_df * (-0.0001 * t).exp();
                let actual = after.df(t).unwrap();
                assert!(actual.is_finite() && actual > 0.0);
                assert!(
                    (actual - expected).abs() <= 2e-13 * expected.abs().max(1.0),
                    "parallel bump at {t}: {actual} != {expected}"
                );
            }
            // The shock also applies between stored pillars.
            let t = 2.25;
            let expected = original.df(t).unwrap() * (-0.0001_f64 * t).exp();
            assert!((after.df(t).unwrap() - expected).abs() <= 2e-13);
        } else {
            assert!(Arc::ptr_eq(&original, &after), "unrelated curve {id}");
        }
    }
}

fn benchmark_bump(c: &mut Criterion) {
    let mut group = c.benchmark_group("context_bump");

    // The bumped factor is a single curve; the cost difference across context
    // sizes shows how much of the (unbumped) context is copied per bump.
    for &n_curves in &[8usize, 64, 256] {
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{n_curves}_curves")),
            &n_curves,
            |b, _| {
                let (ctx, target) = build_context(n_curves);
                let checked = ctx
                    .bump([MarketBump::DiscountCurve {
                        id: target.clone(),
                        spec: BumpSpec::parallel_bp(1.0),
                    }])
                    .expect("preflight bump");
                check_bump(&ctx, &checked, &target, n_curves);
                drop(checked);
                b.iter(|| {
                    let bumped = black_box(&ctx)
                        .bump([MarketBump::DiscountCurve {
                            id: target.clone(),
                            spec: BumpSpec::parallel_bp(1.0),
                        }])
                        .expect("bump");
                    black_box(bumped)
                });
            },
        );
    }

    group.finish();
}

const EXPIRIES: [f64; 3] = [0.25, 1.0, 2.0];
const STRIKES: [f64; 3] = [80.0, 100.0, 120.0];
const VOLS: [f64; 9] = [0.18, 0.19, 0.20, 0.20, 0.21, 0.22, 0.22, 0.23, 0.24];

#[derive(Clone, Copy)]
enum MixedTarget {
    Money,
    Surface,
    Series,
    TypedVol,
}

fn mixed_context(n_curves: usize) -> MarketContext {
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurfaceAxis,
    };
    let (ctx, _) = build_context(n_curves);
    let surface = VolSurface::builder("EQ-VOL")
        .expiries(&EXPIRIES)
        .secondary_values(&STRIKES)
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&VOLS[..3])
        .row(&VOLS[3..6])
        .row(&VOLS[6..])
        .build()
        .expect("fixed varied-vol surface");
    let series = ScalarTimeSeries::new(
        "SPX-CLOSE",
        (0..256)
            .map(|i| {
                (
                    base_date() + time::Duration::days(i),
                    100.0 + 0.1 * i as f64,
                )
            })
            .collect(),
        Some(Currency::USD),
        SeriesInterpolation::Step,
        SeriesExtrapolation::Error,
    )
    .expect("fixed close series");
    ctx.insert_surface(surface)
        .insert_price(
            "SPX-SPOT",
            MarketScalar::price(Money::from((100_i64, Currency::USD))),
        )
        .insert_series(series)
}

fn mixed_bump(target: MixedTarget) -> MarketBump {
    match target {
        MixedTarget::Money => MarketBump::PriceScalar {
            id: CurveId::from("SPX-SPOT"),
            spec: BumpSpec::multiplier(1.01),
        },
        MixedTarget::Surface => MarketBump::VolSurface {
            id: CurveId::from("EQ-VOL"),
            spec: BumpSpec {
                mode: BumpMode::Additive,
                units: BumpUnits::Fraction,
                value: 0.01,
                bump_type: BumpType::Parallel,
            },
        },
        MixedTarget::Series => MarketBump::Series {
            id: CurveId::from("SPX-CLOSE"),
            spec: BumpSpec::multiplier(1.01),
        },
        MixedTarget::TypedVol => MarketBump::VolBucketPct {
            vol_surface_id: CurveId::from("EQ-VOL"),
            expiries: None,
            secondary_values: None,
            pct: 5.0,
        },
    }
}

fn check_mixed_bump(
    base: &MarketContext,
    bumped: &MarketContext,
    n_curves: usize,
    target: MixedTarget,
) {
    assert_eq!(base.len(), n_curves + 3);
    assert_eq!(bumped.len(), base.len());
    assert_eq!(base.curve_ids(), bumped.curve_ids());
    for ctx in [base, bumped] {
        let stats = ctx.stats();
        assert_eq!(stats.total_curves, n_curves);
        assert_eq!(stats.surface_count, 1);
        assert_eq!(stats.price_count, 1);
        assert_eq!(stats.series_count, 1);
        assert_eq!(stats.credit_index_count, 0);
    }
    for id in base.curve_ids() {
        let original = base.get_discount(id.as_str()).expect("base curve");
        let after = bumped.get_discount(id.as_str()).expect("unchanged curve");
        assert!(Arc::ptr_eq(&original, &after), "unrelated curve {id}");
        assert_eq!(original.id(), after.id());
        assert_eq!(original.base_date(), base_date());
        assert_eq!(original.knots(), after.knots());
        assert_eq!(original.len(), 40);
        for (&time, &df) in original.knots().iter().zip(original.dfs()) {
            assert_eq!(df.to_bits(), (-0.04 * time).exp().to_bits());
        }
    }

    for (ctx, changed) in [(base, false), (bumped, true)] {
        let surface = ctx.get_surface("EQ-VOL").expect("surface");
        assert_eq!(surface.id().as_str(), "EQ-VOL");
        assert_eq!(surface.expiries(), EXPIRIES);
        assert_eq!(surface.secondary_values(), STRIKES);
        assert_eq!(surface.vols().len(), VOLS.len());
        for (&actual, original) in surface.vols().iter().zip(VOLS) {
            let expected = match (changed, target) {
                (true, MixedTarget::Surface) => original + 0.01,
                (true, MixedTarget::TypedVol) => original * 1.05,
                _ => original,
            };
            assert!(actual.is_finite());
            assert_eq!(actual.to_bits(), expected.to_bits());
        }
        let spot = ctx
            .get_price("SPX-SPOT")
            .expect("spot")
            .get_price()
            .expect("Money spot fixture changed variant");
        assert_eq!(spot.currency(), Currency::USD);
        let expected_spot = if changed && matches!(target, MixedTarget::Money) {
            101_i64
        } else {
            100_i64
        };
        assert_eq!(
            spot.amount_decimal(),
            Money::from((expected_spot, Currency::USD)).amount_decimal()
        );

        let series = ctx.get_series("SPX-CLOSE").expect("close series");
        assert_eq!(series.id().as_str(), "SPX-CLOSE");
        assert_eq!(series.currency(), Some(Currency::USD));
        assert_eq!(series.interpolation(), SeriesInterpolation::Step);
        let observations = series.observations();
        assert_eq!(observations.len(), 256);
        for (i, (date, actual)) in observations.into_iter().enumerate() {
            assert_eq!(date, base_date() + time::Duration::days(i as i64));
            let original = 100.0 + 0.1 * i as f64;
            let expected = if changed && matches!(target, MixedTarget::Series) {
                original * 1.01
            } else {
                original
            };
            assert!(actual.is_finite());
            assert_eq!(actual.to_bits(), expected.to_bits());
        }
    }
    let original_surface = base.get_surface("EQ-VOL").expect("base surface");
    let after_surface = bumped.get_surface("EQ-VOL").expect("bumped surface");
    assert_eq!(
        original_surface.interpolation_mode(),
        after_surface.interpolation_mode()
    );
    if matches!(target, MixedTarget::Money | MixedTarget::Series) {
        assert!(Arc::ptr_eq(&original_surface, &after_surface));
    }
}

fn benchmark_mixed_bump(c: &mut Criterion) {
    let mut group = c.benchmark_group("context_bump_mixed");
    // 1024 is a large-context stress case, not a claim about typical markets.
    for (name, target, n_curves) in [
        ("money_multiplier", MixedTarget::Money, 8usize),
        ("money_multiplier", MixedTarget::Money, 64),
        ("money_multiplier", MixedTarget::Money, 256),
        ("money_multiplier", MixedTarget::Money, 1024),
        ("surface_abs", MixedTarget::Surface, 256),
        ("series_multiplier", MixedTarget::Series, 256),
        ("typed_vol_bucket", MixedTarget::TypedVol, 256),
    ] {
        group.bench_with_input(
            BenchmarkId::new(name, format!("curves_{n_curves}")),
            &n_curves,
            |b, &n_curves| {
                let base = mixed_context(n_curves);
                let checked = base
                    .bump([mixed_bump(target)])
                    .expect("selected-case mixed preflight");
                check_mixed_bump(&base, &checked, n_curves, target);
                drop(checked);
                b.iter(|| {
                    let bumped = black_box(&base)
                        .bump([mixed_bump(target)])
                        .expect("mixed bump");
                    black_box(bumped)
                });
            },
        );
    }
    group.finish();
}

fn benchmark_bump_in_place(c: &mut Criterion) {
    let mut group = c.benchmark_group("context_bump_in_place");

    for &n_curves in &[8usize, 64, 256] {
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{n_curves}_curves")),
            &n_curves,
            |b, &n_curves| {
                let (mut ctx, target) = build_context(n_curves);
                let spec = BumpSpec::parallel_bp(1.0);
                let before_ptr = Arc::as_ptr(&ctx.get_discount(target.as_str()).expect("orig"));
                let tok = ctx
                    .apply_curve_bump_in_place(&target, spec)
                    .expect("preflight in-place bump");
                let expected_bumped = (-0.04_f64 * 2.25).exp() * (-0.0001_f64 * 2.25).exp();
                let actual_bumped = ctx
                    .get_discount(target.as_str())
                    .expect("bumped")
                    .df(2.25)
                    .expect("df");
                assert!((actual_bumped - expected_bumped).abs() <= 2e-13);
                ctx.revert_scratch_bump(tok).expect("preflight revert");
                let restored = ctx.get_discount(target.as_str()).expect("restored");
                assert_eq!(Arc::as_ptr(&restored), before_ptr);
                assert!((restored.df(2.25).expect("df") - (-0.04_f64 * 2.25).exp()).abs() <= 2e-13);
                drop(restored);

                b.iter(|| {
                    let tok = ctx
                        .apply_curve_bump_in_place(black_box(&target), black_box(spec))
                        .expect("in-place bump");
                    black_box(&ctx);
                    ctx.revert_scratch_bump(tok).expect("revert bump");
                });
            },
        );
    }

    group.finish();
}

fn benchmark_condition(c: &mut Criterion) {
    let mut group = c.benchmark_group("context_condition");
    let ref_date = Date::from_calendar_date(2025, Month::July, 2).expect("valid ref date");
    let future_date = Date::from_calendar_date(2028, Month::January, 1).expect("future date");

    for &n_curves in &[8usize, 64] {
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{n_curves}_curves")),
            &n_curves,
            |b, &n_curves| {
                let (ctx, target) = build_context(n_curves);
                let orig = ctx.get_discount(target.as_str()).expect("orig");
                let cond = ctx.condition(ref_date).expect("preflight condition");
                assert_eq!(cond.len(), n_curves);
                let c_curve = cond.get_discount(target.as_str()).expect("cond curve");
                assert_eq!(c_curve.base_date(), ref_date);
                assert_eq!(c_curve.source_base_date(), base_date());
                let expected = orig.df_on_date(future_date).expect("orig future")
                    / orig.df_on_date(ref_date).expect("orig ref");
                let actual = c_curve.df_on_date(future_date).expect("cond future");
                assert!((actual - expected).abs() <= 2e-13);
                drop((orig, c_curve, cond));

                b.iter(|| {
                    let conditioned = black_box(&ctx)
                        .condition(black_box(ref_date))
                        .expect("condition");
                    black_box(conditioned)
                });
            },
        );
    }

    group.finish();
}

fn benchmark_lookup(c: &mut Criterion) {
    let mut group = c.benchmark_group("context_lookup");

    group.bench_function("get_discount", |b| {
        let ctx = mixed_context(256);
        let c_ref = ctx.get_discount("CURVE_128").expect("discount lookup");
        assert_eq!(c_ref.id().as_str(), "CURVE_128");
        assert_eq!(c_ref.len(), 40);
        drop(c_ref);
        b.iter(|| {
            black_box(
                black_box(&ctx)
                    .get_discount(black_box("CURVE_128"))
                    .expect("discount lookup"),
            )
        });
    });

    group.bench_function("get_surface", |b| {
        let ctx = mixed_context(256);
        let s_ref = ctx.get_surface("EQ-VOL").expect("surface lookup");
        assert_eq!(s_ref.id().as_str(), "EQ-VOL");
        assert_eq!(s_ref.vols().len(), VOLS.len());
        drop(s_ref);
        b.iter(|| {
            black_box(
                black_box(&ctx)
                    .get_surface(black_box("EQ-VOL"))
                    .expect("surface lookup"),
            )
        });
    });

    group.bench_function("get_price", |b| {
        let ctx = mixed_context(256);
        let p_ref = ctx
            .get_price("SPX-SPOT")
            .expect("price lookup")
            .get_price()
            .expect("Money spot");
        assert_eq!(p_ref.currency(), Currency::USD);
        assert_eq!(p_ref.amount(), 100.0);
        b.iter(|| {
            black_box(
                black_box(&ctx)
                    .get_price(black_box("SPX-SPOT"))
                    .expect("price lookup"),
            )
        });
    });

    group.finish();
}

fn benchmark_state_roundtrip(c: &mut Criterion) {
    let mut group = c.benchmark_group("context_state_roundtrip");

    group.bench_with_input(
        BenchmarkId::new("to_state", "64_curves"),
        &64usize,
        |b, &n| {
            let ctx = mixed_context(n);
            let state = MarketContextState::try_from(&ctx).expect("to_state preflight");
            assert_eq!(state.curves.len(), n);
            assert_eq!(state.surfaces.len(), 1);
            assert_eq!(state.prices.len(), 1);
            assert_eq!(state.series.len(), 1);
            drop(state);

            b.iter(|| black_box(MarketContextState::try_from(black_box(&ctx)).expect("to_state")));
        },
    );

    group.bench_with_input(
        BenchmarkId::new("json_roundtrip", "64_curves"),
        &64usize,
        |b, &n| {
            let ctx = mixed_context(n);
            let orig_df = ctx
                .get_discount("CURVE_0")
                .expect("c0")
                .df(2.5)
                .expect("df");
            let state = MarketContextState::try_from(&ctx).expect("to_state");
            let json = serde_json::to_string(&state).expect("serialize state");
            let parsed: MarketContextState =
                serde_json::from_str(&json).expect("deserialize state");
            let restored = MarketContext::try_from(parsed).expect("restore context");
            assert_eq!(restored.len(), ctx.len());
            let restored_df = restored
                .get_discount("CURVE_0")
                .expect("c0")
                .df(2.5)
                .expect("df");
            assert!((restored_df - orig_df).abs() <= 1e-13);
            drop((state, json, restored));

            b.iter(|| {
                let state = MarketContextState::try_from(black_box(&ctx)).expect("to_state");
                let json = serde_json::to_string(&state).expect("serialize");
                let parsed: MarketContextState = serde_json::from_str(&json).expect("deserialize");
                let restored = MarketContext::try_from(parsed).expect("restore");
                black_box(restored)
            });
        },
    );

    group.finish();
}

fn build_bench_hierarchy() -> MarketDataHierarchy {
    let classes = ["Rates", "Credit", "Equity", "FX"];
    let regions = ["US", "EU", "UK", "APAC"];
    let sectors = ["Financials", "Industrials", "Energy", "Tech"];
    let mut builder = HierarchyJson::default();
    let mut idx = 0usize;
    for class in classes {
        for region in regions {
            for sector in sectors {
                let path = format!("{class}/{region}/{sector}");
                let t0 = MarketDataTarget::DiscountCurve(CurveId::from(format!("H_CURVE_{idx}")));
                idx += 1;
                let t1 = MarketDataTarget::DiscountCurve(CurveId::from(format!("H_CURVE_{idx}")));
                idx += 1;
                builder = builder
                    .add_node(&path)
                    .tag("region", region)
                    .tag("sector", sector)
                    .targets([t0, t1]);
            }
        }
    }
    builder.build().expect("valid bench hierarchy")
}

fn benchmark_hierarchy_resolve(c: &mut Criterion) {
    let mut group = c.benchmark_group("context_hierarchy_resolve");

    group.bench_function("unfiltered_subtree", |b| {
        let hierarchy = build_bench_hierarchy();
        let target = HierarchyTarget::new(vec!["Rates".into()], None).expect("valid target");
        let matches = hierarchy
            .resolve_matches(&target)
            .expect("resolve unfiltered");
        // 4 regions * 4 sectors * 2 targets = 32 matches at root depth 1.
        assert_eq!(matches.len(), 32);
        assert!(matches.iter().all(|m| m.matched_depth == 1));
        drop(matches);

        b.iter(|| {
            black_box(
                black_box(&hierarchy)
                    .resolve_matches(black_box(&target))
                    .expect("resolve unfiltered"),
            )
        });
    });

    group.bench_function("tag_filtered_subtree", |b| {
        let hierarchy = build_bench_hierarchy();
        let target = HierarchyTarget::new(
            vec!["Credit".into()],
            Some(TagFilter {
                predicates: vec![TagPredicate::Equals {
                    key: "sector".into(),
                    value: "Financials".into(),
                }],
            }),
        )
        .expect("valid filtered target");
        let matches = hierarchy
            .resolve_matches(&target)
            .expect("resolve filtered");
        // 4 regions * 1 matching sector * 2 targets = 8 matches at leaf depth 3.
        assert_eq!(matches.len(), 8);
        assert!(matches.iter().all(|m| {
            m.matched_depth == 3
                && m.matched_path.first().map(String::as_str) == Some("Credit")
                && m.matched_path.last().map(String::as_str) == Some("Financials")
        }));
        drop(matches);

        b.iter(|| {
            black_box(
                black_box(&hierarchy)
                    .resolve_matches(black_box(&target))
                    .expect("resolve filtered"),
            )
        });
    });

    group.finish();
}

criterion_group!(
    benches,
    benchmark_bump,
    benchmark_mixed_bump,
    benchmark_bump_in_place,
    benchmark_condition,
    benchmark_lookup,
    benchmark_state_roundtrip,
    benchmark_hierarchy_resolve,
);
criterion_main!(benches);
