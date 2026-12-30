//! Benchmarks for market-context bumping (greeks/scenario hot path).
//!
//! Single-factor finite-difference greeks bump the shared `MarketContext` many
//! times (two sides per factor, across a portfolio). `MarketContext::bump`
//! returns a fresh perturbed context, so its cost scales with how much of the
//! context is copied per bump; this measures that against context size.
//!
//! Each selected case builds its context before timing. The 40-knot 4% curves,
//! 256-point series and 3x3 surface are the ones the context-bump work test uses.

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
use time::Month;

#[path = "../tests/performance/context_bump_inputs.rs"]
mod inputs;
use inputs::{DISCOUNT_KNOTS, SERIES, VOLS};

fn base_date() -> Date {
    Date::from_calendar_date(2025, Month::January, 1).expect("valid fixture date")
}

fn discount_curve(id: &str) -> DiscountCurve {
    DiscountCurve::builder(id)
        .base_date(base_date())
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .knots(DISCOUNT_KNOTS)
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

fn require_bumped_curve(ctx: &MarketContext, bumped: &MarketContext, target: &CurveId, n: usize) {
    assert_eq!(ctx.len(), n);
    assert_eq!(bumped.len(), n);
    for id in ctx.curve_ids() {
        assert_eq!(ctx.get_discount(id.as_str()).expect("curve").len(), 40);
    }
    let after = bumped.get_discount(target.as_str()).expect("bumped curve");
    for &t in after.knots() {
        let df = after.df(t).expect("bumped df");
        assert!(df.is_finite() && df > 0.0);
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
                let bumped = ctx
                    .bump([MarketDataTarget::DiscountCurve(target.clone())
                        .into_bump(BumpSpec::parallel_bp(1.0))])
                    .expect("bump");
                require_bumped_curve(&ctx, &bumped, &target, n_curves);
                drop(bumped);
                b.iter(|| {
                    let bumped = black_box(&ctx)
                        .bump([MarketDataTarget::DiscountCurve(target.clone())
                            .into_bump(BumpSpec::parallel_bp(1.0))])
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
        SERIES
            .into_iter()
            .enumerate()
            .map(|(i, value)| (base_date() + time::Duration::days(i as i64), value))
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
        MixedTarget::Money => MarketDataTarget::PriceScalar(CurveId::from("SPX-SPOT"))
            .into_bump(BumpSpec::multiplier(1.01)),
        MixedTarget::Surface => {
            MarketDataTarget::VolSurface(CurveId::from("EQ-VOL")).into_bump(BumpSpec {
                mode: BumpMode::Additive,
                units: BumpUnits::Fraction,
                value: 0.01,
                bump_type: BumpType::Parallel,
            })
        }
        MixedTarget::Series => MarketDataTarget::Series(CurveId::from("SPX-CLOSE"))
            .into_bump(BumpSpec::multiplier(1.01)),
        MixedTarget::TypedVol => MarketBump::VolBucketPct {
            vol_surface_id: CurveId::from("EQ-VOL"),
            expiries: None,
            secondary_values: None,
            pct: 5.0,
        },
    }
}

fn require_mixed_shape(base: &MarketContext, bumped: &MarketContext, n_curves: usize) {
    assert_eq!(base.len(), n_curves + 3);
    assert_eq!(bumped.len(), base.len());
    for ctx in [base, bumped] {
        let stats = ctx.stats();
        assert_eq!(stats.total_curves, n_curves);
        assert_eq!(stats.surface_count, 1);
        assert_eq!(stats.price_count, 1);
        assert_eq!(stats.series_count, 1);
        assert_eq!(stats.credit_index_count, 0);

        let surface = ctx.get_surface("EQ-VOL").expect("surface");
        assert_eq!(surface.vols().len(), VOLS.len());
        assert!(surface.vols().iter().all(|vol| vol.is_finite()));

        let observations = ctx
            .get_series("SPX-CLOSE")
            .expect("close series")
            .observations();
        assert_eq!(observations.len(), 256);
        assert!(observations.iter().all(|(_, value)| value.is_finite()));
    }
    for id in base.curve_ids() {
        assert_eq!(base.get_discount(id.as_str()).expect("curve").len(), 40);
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
                let bumped = base.bump([mixed_bump(target)]).expect("mixed bump");
                require_mixed_shape(&base, &bumped, n_curves);
                drop(bumped);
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

    for &n_curves in &[8usize, 64] {
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{n_curves}_curves")),
            &n_curves,
            |b, &n_curves| {
                let (ctx, _) = build_context(n_curves);
                let cond = ctx.condition(ref_date).expect("condition");
                assert_eq!(cond.len(), n_curves);
                drop(cond);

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
            let state = MarketContextState::try_from(&ctx).expect("to_state");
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
            let state = MarketContextState::try_from(&ctx).expect("to_state");
            let json = serde_json::to_string(&state).expect("serialize state");
            let parsed: MarketContextState =
                serde_json::from_str(&json).expect("deserialize state");
            let restored = MarketContext::try_from(parsed).expect("restore context");
            assert_eq!(restored.len(), ctx.len());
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
        assert!(!matches.is_empty());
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
        assert!(!matches.is_empty());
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
