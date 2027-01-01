//! Factor sensitivity and factor risk benchmarks.
//!
//! - P&L profiles and factor sensitivities by repricing
//! - factor stress and full factor-model analysis
//! - parametric factor decomposition
//! - an equity delta in a market with 1,024 unrelated curves

#[path = "support/repricing.rs"]
mod repricing;

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, VolatilityClock};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::surfaces::{
    VolGridOpts, VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::Compounding;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use finstack_quant_factor::risk::decompose_factors;
use finstack_quant_factor::{
    BumpSizeConfig, FactorCovarianceMatrix, FactorDefinition, FactorId, FactorType, MarketMapping,
    RiskMeasure, SensitivityMatrix, UnmatchedPolicy,
};
use finstack_quant_models::types::{ExerciseStyle, OptionType};
use finstack_quant_portfolio::factor_model::FactorModel;
use finstack_quant_portfolio::sensitivity::{compute_factor_sensitivities, compute_pnl_profiles};
use finstack_quant_valuations::instruments::equity::equity_option::EquityOption;
use finstack_quant_valuations::instruments::{SettlementType, rates::deposit::Deposit};
use repricing::{
    CURVE_ID, bench_portfolio, deposit, repricing_factors, repricing_instruments, repricing_market,
};
use time::{Duration, macros::date};

fn sparse_repricing_market(as_of: Date, n_factors: usize) -> MarketContext {
    (0..n_factors).fold(MarketContext::new(), |market, factor_index| {
        let curve = DiscountCurve::builder(format!("USD-CURVE-{factor_index}"))
            .base_date(as_of)
            .interp(InterpStyle::MonotoneConvex)
            .knots([(0.0, 1.0), (1.0, 0.97), (5.0, 0.80), (10.0, 0.60)])
            .day_count(DayCount::Act365F)
            .extrapolation(ExtrapolationPolicy::Extend)
            .build()
            .expect("bench: sparse discount curve should build");
        market.insert(curve).expect("insert market curve")
    })
}

fn sparse_repricing_instruments(n: usize, factors: usize) -> Vec<Deposit> {
    (0..n)
        .map(|i| {
            deposit(
                format!("SPARSE_POS_{i}"),
                i,
                CurveId::new(format!("USD-CURVE-{}", i % factors)),
            )
        })
        .collect()
}

fn sparse_repricing_factors(n_factors: usize) -> Vec<FactorDefinition> {
    (0..n_factors)
        .map(|factor_index| FactorDefinition {
            id: FactorId::new(format!("sparse_rates_{factor_index}")),
            factor_type: FactorType::Rates,
            market_mapping: MarketMapping::CurveParallel {
                curve_ids: vec![CurveId::new(format!("USD-CURVE-{factor_index}"))],
                units: finstack_quant_core::market_data::bumps::BumpUnits::RateBp,
            },
            description: None,
        })
        .collect()
}

fn bench_full_repricing(c: &mut Criterion) {
    let mut group = c.benchmark_group("full_repricing_pnl_profiles");
    group.sample_size(10);

    let n_factors = 24;
    for &n_positions in &[256_usize, 1024] {
        group.bench_with_input(
            BenchmarkId::new(
                "compute_pnl_profiles",
                format!("{n_positions}p_x_{n_factors}f"),
            ),
            &n_positions,
            |b, _| {
                let as_of = date!(2025 - 01 - 01);
                let market = repricing_market(as_of);
                let portfolio = bench_portfolio(repricing_instruments(n_positions), as_of);
                let factors = repricing_factors(n_factors);

                b.iter(|| {
                    let profiles = compute_pnl_profiles(
                        &portfolio,
                        &factors,
                        &market,
                        as_of,
                        Some(BumpSizeConfig {
                            rates_bp: Some(1.0),
                            ..Default::default()
                        }),
                        Some(5),
                    )
                    .expect("bench: pnl profiles should compute");
                    std::hint::black_box(profiles);
                });
            },
        );

        group.bench_with_input(
            BenchmarkId::new(
                "dependency_routed_profiles",
                format!("{n_positions}p_x_{n_factors}f"),
            ),
            &n_positions,
            |b, _| {
                let as_of = date!(2025 - 01 - 01);
                let sparse_market = sparse_repricing_market(as_of, n_factors);
                let sparse_portfolio =
                    bench_portfolio(sparse_repricing_instruments(n_positions, n_factors), as_of);
                let sparse_factors = sparse_repricing_factors(n_factors);
                b.iter(|| {
                    let profiles = compute_pnl_profiles(
                        &sparse_portfolio,
                        &sparse_factors,
                        &sparse_market,
                        as_of,
                        Some(BumpSizeConfig {
                            rates_bp: Some(1.0),
                            ..Default::default()
                        }),
                        Some(5),
                    )
                    .expect("bench: dependency-routed pnl profiles should compute");
                    std::hint::black_box(profiles);
                });
            },
        );
    }
    group.finish();
}

fn bench_delta_based_sensitivities(c: &mut Criterion) {
    let mut group = c.benchmark_group("delta_based_sensitivities");
    group.sample_size(10);

    let n_factors = 24;
    for &n_positions in &[256_usize, 1024] {
        group.bench_with_input(
            BenchmarkId::new(
                "compute_sensitivities",
                format!("{n_positions}p_x_{n_factors}f"),
            ),
            &n_positions,
            |b, _| {
                let as_of = date!(2025 - 01 - 01);
                let market = repricing_market(as_of);
                let portfolio = bench_portfolio(repricing_instruments(n_positions), as_of);
                let factors = repricing_factors(n_factors);

                b.iter(|| {
                    let matrix = compute_factor_sensitivities(
                        &portfolio,
                        &factors,
                        &market,
                        as_of,
                        Some(BumpSizeConfig {
                            rates_bp: Some(1.0),
                            ..Default::default()
                        }),
                    )
                    .expect("bench: delta sensitivities should compute");
                    std::hint::black_box(matrix);
                });
            },
        );

        group.bench_with_input(
            BenchmarkId::new(
                "dependency_routed_sensitivities",
                format!("{n_positions}p_x_{n_factors}f"),
            ),
            &n_positions,
            |b, _| {
                let as_of = date!(2025 - 01 - 01);
                let sparse_market = sparse_repricing_market(as_of, n_factors);
                let sparse_portfolio =
                    bench_portfolio(sparse_repricing_instruments(n_positions, n_factors), as_of);
                let sparse_factors = sparse_repricing_factors(n_factors);
                b.iter(|| {
                    let matrix = compute_factor_sensitivities(
                        &sparse_portfolio,
                        &sparse_factors,
                        &sparse_market,
                        as_of,
                        Some(BumpSizeConfig {
                            rates_bp: Some(1.0),
                            ..Default::default()
                        }),
                    )
                    .expect("bench: dependency-routed delta sensitivities should compute");
                    std::hint::black_box(matrix);
                });
            },
        );
    }
    group.finish();
}

// Factor stress

fn factor_stress_model() -> finstack_quant_portfolio::factor_model::FactorModel {
    use finstack_quant_factor::{CurveType, DependencyType, FactorModelConfig};
    use finstack_quant_factor::{DependencyFilter, MappingRule, MatchingConfig};

    let factor_id = FactorId::new("rates_stress");
    let covariance = FactorCovarianceMatrix::new(vec![factor_id.clone()], vec![0.04])
        .expect("bench: factor covariance should build");
    FactorModel::from_config(FactorModelConfig {
        factors: vec![FactorDefinition {
            id: factor_id.clone(),
            factor_type: FactorType::Rates,
            market_mapping: MarketMapping::CurveParallel {
                curve_ids: vec![CurveId::new(CURVE_ID)],
                units: finstack_quant_core::market_data::bumps::BumpUnits::RateBp,
            },
            description: None,
        }],
        covariance,
        matching: MatchingConfig::MappingTable(vec![MappingRule {
            dependency_filter: DependencyFilter {
                dependency_type: Some(DependencyType::Discount),
                curve_type: Some(CurveType::Discount),
                id: Some(CURVE_ID.to_string()),
            },
            attribute_filter: finstack_quant_factor::AttributeFilter::default(),
            factor_id,
        }]),

        horizon_years: 1.0,
        risk_measure: RiskMeasure::Variance,
        bump_config: Some(BumpSizeConfig {
            rates_bp: Some(1.0),
            ..Default::default()
        }),
        unmatched_policy: Some(UnmatchedPolicy::Warn),
    })
    .expect("bench: factor model should build")
}

fn bench_factor_stress(c: &mut Criterion) {
    let mut group = c.benchmark_group("factor_stress");
    group.sample_size(10);

    for n_positions in [256_usize, 1024] {
        group.bench_with_input(
            BenchmarkId::new("factor_stress_pnl", format!("{n_positions}p_x_1f")),
            &n_positions,
            |b, _| {
                let as_of = date!(2025 - 01 - 01);
                let market = repricing_market(as_of);
                let model = factor_stress_model();
                let stresses = vec![(FactorId::new("rates_stress"), 10.0)];
                let portfolio = bench_portfolio(repricing_instruments(n_positions), as_of);
                b.iter(|| {
                    let result = model
                        .factor_stress_pnl(
                            &portfolio,
                            &market,
                            as_of,
                            std::hint::black_box(&stresses),
                        )
                        .expect("bench: factor stress P&L should succeed");
                    std::hint::black_box(result);
                });
            },
        );
        group.bench_with_input(
            BenchmarkId::new("factor_stress", format!("{n_positions}p_x_1f")),
            &n_positions,
            |b, _| {
                let as_of = date!(2025 - 01 - 01);
                let market = repricing_market(as_of);
                let model = factor_stress_model();
                let stresses = vec![(FactorId::new("rates_stress"), 10.0)];
                let portfolio = bench_portfolio(repricing_instruments(n_positions), as_of);
                b.iter(|| {
                    let result = model
                        .factor_stress(&portfolio, &market, as_of, std::hint::black_box(&stresses))
                        .expect("bench: factor stress should succeed");
                    std::hint::black_box(result);
                });
            },
        );
    }
    group.finish();
}

fn bench_factor_model_analyze(c: &mut Criterion) {
    let mut group = c.benchmark_group("factor_model_analyze");
    group.sample_size(10);

    for n_positions in [256_usize, 1024] {
        group.bench_with_input(
            BenchmarkId::new("analyze", format!("{n_positions}p_x_1f")),
            &n_positions,
            |b, _| {
                let as_of = date!(2025 - 01 - 01);
                let market = repricing_market(as_of);
                let model = factor_stress_model();
                let portfolio = bench_portfolio(repricing_instruments(n_positions), as_of);
                b.iter(|| {
                    let result = model
                        .analyze(&portfolio, &market, as_of)
                        .expect("bench: factor-model analyze should succeed");
                    std::hint::black_box(result);
                });
            },
        );
    }
    group.finish();
}

// Parametric factor decomposition

fn diagonal_covariance(n_factors: usize) -> FactorCovarianceMatrix {
    let factor_ids: Vec<FactorId> = (0..n_factors)
        .map(|i| FactorId::new(format!("F{i}")))
        .collect();
    let mut data = vec![0.0_f64; n_factors * n_factors];
    for i in 0..n_factors {
        data[i * n_factors + i] = 0.04; // 0.2 bp volatility per factor
    }
    FactorCovarianceMatrix::new(factor_ids, data).expect("bench: covariance should build")
}

fn bench_parametric_decomposition(c: &mut Criterion) {
    let mut group = c.benchmark_group("parametric_factor_decomposition");
    group.sample_size(10);

    // Independent decimal controls. Each column is an arithmetic progression
    // with step .01. Its sum is the midpoint times the row count. Sum squared
    // column totals on a 0.04 bp² diagonal. A 1e-14 relative allowance covers
    // binary conversion and reduction rounding.
    for (n_positions, n_factors, expected) in [
        (256_usize, 24_usize, 574_850_636.185_6),
        (1024, 24, 9_950_951_737.655_296),
        (1024, 64, 21_666_541_607.059_456),
    ] {
        group.bench_with_input(
            BenchmarkId::new(
                "decompose_variance",
                format!("{n_positions}p_x_{n_factors}f"),
            ),
            &n_positions,
            |b, _| {
                let measure = RiskMeasure::Variance;
                let position_ids: Vec<String> = (0..n_positions).map(|i| format!("P{i}")).collect();
                let factor_ids: Vec<finstack_quant_factor::FactorId> = (0..n_factors)
                    .map(|i| FactorId::new(format!("F{i}")))
                    .collect();
                let mut matrix = SensitivityMatrix::zeros(position_ids, factor_ids)
                    .expect("valid sensitivity axes");
                for p in 0..n_positions {
                    for f in 0..n_factors {
                        matrix
                            .set_delta(p, f, 100.0 + (p as f64) * 0.01 - (f as f64) * 0.5)
                            .expect("in-range sensitivity");
                    }
                }
                let covariance = diagonal_covariance(n_factors);
                let basis = finstack_quant_factor::FactorBasis {
                    reporting_currency: Currency::USD,
                    horizon_years: 1.0,
                    sensitivity_units: vec![
                        finstack_quant_factor::FactorCoordinate::RatesBp;
                        n_factors
                    ],
                    covariance_units: vec![
                        finstack_quant_factor::FactorCoordinate::RatesBp;
                        n_factors
                    ],
                };
                let control = decompose_factors(&matrix, &covariance, &measure, &basis)
                    .expect("variance control");
                assert!((control.total_risk - expected).abs() <= expected * 1e-14);
                b.iter(|| {
                    let decomposition = decompose_factors(&matrix, &covariance, &measure, &basis)
                        .expect("bench: parametric decomposition should succeed");
                    std::hint::black_box(decomposition);
                });
            },
        );
    }
    group.finish();
}

/// Call on an equity, with its own discount curve, dividend yield and volatility surface.
fn equity_call(as_of: Date) -> EquityOption {
    EquityOption::builder()
        .id("CCM-CONTEXT-CALL".into())
        .underlying_ticker("CCM-EQUITY".to_string())
        .strike(100.0)
        .option_type(OptionType::Call)
        .exercise_style(ExerciseStyle::European)
        .expiry(as_of + Duration::days(365))
        .quantity(1.0)
        .currency(Currency::USD)
        .day_count(DayCount::Act365F)
        .settlement(SettlementType::Cash)
        .discount_curve_id("CCM-USD-OIS".into())
        .spot_id("SPX-SPOT".into())
        .vol_surface_id("CCM-EQ-VOL".into())
        .div_yield_id_opt(Some("CCM-DIV".into()))
        .attributes(Default::default())
        .build()
        .expect("equity call")
}

/// Market of the call plus unrelated 40-knot discount curves.
fn equity_market(as_of: Date, unrelated_curves: usize) -> MarketContext {
    let points: Vec<_> = (0..40).map(|i| (f64::from(i) * 0.5, 0.05)).collect();
    let mut market = MarketContext::new();
    let unrelated = (0..unrelated_curves).map(|i| format!("CCM-UNUSED-{i}"));
    for id in std::iter::once("CCM-USD-OIS".to_string()).chain(unrelated) {
        let curve = DiscountCurve::from_zero_rates(
            id,
            as_of,
            &points,
            Compounding::Continuous,
            DayCount::Act365F,
            InterpStyle::LogLinear,
            ExtrapolationPolicy::Extend,
        )
        .expect("discount curve");
        market.insert_mut(curve).expect("insert market curve");
    }
    let clock =
        VolatilityClock::new(as_of, DayCount::Act365F, Default::default()).expect("vol clock");
    let surface = VolSurface::from_grid(
        "CCM-EQ-VOL",
        &[0.25, 1.0, 2.0],
        &[80.0, 100.0, 120.0],
        &[0.20; 9],
        VolGridOpts {
            secondary_axis: VolSurfaceAxis::Strike,
            quote_type: VolQuoteType::BlackLognormal,
            interpolation_mode: VolInterpolationMode::Vol,
        },
        None,
    )
    .expect("volatility surface")
    .with_expiry_clock(clock);
    let spot = Money::new(100.0, Currency::USD).expect("spot");
    market
        .insert_surface(surface)
        .insert_price("SPX-SPOT", MarketScalar::price(spot))
        .insert_price(
            "CCM-DIV",
            MarketScalar::unitless(0.02).expect("dividend yield"),
        )
}

fn bench_context_bump_equity_delta(c: &mut Criterion) {
    c.bench_function(
        "context_bump_consumer/equity_delta_engine/curves_1024",
        |b| {
            let as_of = date!(2025 - 01 - 01);
            let market = equity_market(as_of, 1024);
            let portfolio = bench_portfolio(vec![equity_call(as_of)], as_of);
            let bump_config = BumpSizeConfig {
                rates_bp: Some(1.0),
                credit_bp: Some(1.0),
                equity_pct: Some(1.0),
                fx_pct: Some(1.0),
                vol_points: Some(1.0),
                overrides: Default::default(),
            };
            let factors = [FactorDefinition {
                id: FactorId::new("CCM-EQUITY-PCT"),
                factor_type: FactorType::Equity,
                market_mapping: MarketMapping::EquitySpot {
                    tickers: vec!["SPX-SPOT".into()],
                },
                description: None,
            }];
            b.iter(|| {
                compute_factor_sensitivities(
                    std::hint::black_box(&portfolio),
                    std::hint::black_box(&factors),
                    std::hint::black_box(&market),
                    as_of,
                    Some(bump_config.clone()),
                )
                .expect("equity factor sensitivity")
            });
        },
    );
}

criterion_group!(
    benches,
    bench_full_repricing,
    bench_delta_based_sensitivities,
    bench_factor_stress,
    bench_factor_model_analyze,
    bench_parametric_decomposition,
    bench_context_bump_equity_delta
);
criterion_main!(benches);
