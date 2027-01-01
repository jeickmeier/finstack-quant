//! Portfolio margin over USD term repos and expiry-resolved SIMM curvature inputs.

use std::hint::black_box;
use std::sync::Arc;

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::Money;
use finstack_quant_margin::calculators::im::SimmCalculator;
use finstack_quant_margin::types::{SimmCurvatureSensitivity, SimmRiskClass, SimmSensitivities};
use finstack_quant_portfolio::types::DUMMY_ENTITY_ID;
use finstack_quant_portfolio::{
    Portfolio, margin::portfolio_margin, position::Position, position::PositionUnit, types::Entity,
};
use finstack_quant_valuations::instruments::rates::repo::{CollateralSpec, Repo};
use time::macros::date;

fn margin_portfolio(n_positions: usize, as_of: Date) -> Portfolio {
    let mut builder = Portfolio::builder("MARGIN_BENCH")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new(DUMMY_ENTITY_ID));
    let repos = [
        ("A", 10_000_000_i64),
        ("B", 20_000_000),
        ("C", 30_000_000),
        ("D", 40_000_000),
    ]
    .map(|(id, principal)| {
        let repo = Repo::term(
            finstack_quant_valuations::instruments::rates::repo::TermRepoParams {
                id: id.into(),
                cash_amount: Money::from((principal, Currency::USD)),
                collateral: CollateralSpec::new("UST-10Y", 50_000.0, "UST_10Y_PRICE"),
                repo_rate: 0.045,
                start_date: date!(2025 - 01 - 02),
                maturity: date!(2025 - 02 - 03),
                haircut: 0.02,
                day_count: finstack_quant_core::dates::DayCount::Act360,
                business_day_convention:
                    finstack_quant_core::dates::BusinessDayConvention::Following,
                calendar_id: "usny".into(),
                discount_curve_id: "USD-OIS".into(),
            },
        )
        .expect("term repo");
        (id, Arc::new(repo))
    });

    for (index, (id, repo)) in repos.iter().cycle().take(n_positions).enumerate() {
        let position = Position::new(
            format!("POS_{index}"),
            DUMMY_ENTITY_ID,
            *id,
            Arc::<Repo>::clone(repo),
            1.0,
            PositionUnit::Notional(None),
        )
        .expect("bench: margin position");
        builder = builder.position(position);
    }
    builder.build().expect("bench: margin portfolio")
}

/// Ten knots over ten years, on a zero curve rising from 4% to 5%.
fn margin_market(as_of: Date) -> MarketContext {
    let knots = [0.0, 0.25, 0.5, 1.0, 2.0, 3.0, 4.0, 5.0, 7.0, 10.0]
        .map(|t: f64| (t, (-(0.05 - 0.01 * (-t / 3.0).exp()) * t).exp()));
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots(knots)
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("USD discount");
    MarketContext::new().insert(curve).expect("USD market")
}

fn bench_margin_aggregation(c: &mut Criterion) {
    let mut group = c.benchmark_group("portfolio_margin_aggregation");
    group.sample_size(10);
    let as_of = date!(2025 - 01 - 01);
    let market = margin_market(as_of);
    let collateral_balances = finstack_quant_core::FxHashMap::default();

    for n_positions in [256_usize, 1_024] {
        let portfolio = margin_portfolio(n_positions, as_of);
        group.bench_function(
            BenchmarkId::from_parameter(format!("{n_positions}pos_x_4sets")),
            |b| {
                let margin = || {
                    portfolio_margin(
                        black_box(&portfolio),
                        black_box(&market),
                        as_of,
                        black_box(&collateral_balances),
                    )
                    .expect("portfolio margin")
                };
                let result = margin();
                assert!(result.degraded_positions.is_empty());
                assert_eq!(result.positions_without_margin, 0);
                b.iter(margin);
            },
        );
    }
    group.finish();
}

fn bench_expiry_resolved_curvature(c: &mut Criterion) {
    let calculator = SimmCalculator::new(finstack_quant_margin::SimmVersion::default())
        .expect("embedded registry");
    let as_of = date!(2025 - 01 - 15);
    let mut group = c.benchmark_group("simm_expiry_resolved_curvature");
    for factor_count in [16, 64] {
        let mut sensitivities = SimmSensitivities::new(Currency::USD);
        sensitivities.curvature = (0..factor_count)
            .flat_map(|factor| {
                [("2W", 1_000.0), ("1Y", -1_000.0)].map(|(expiry, vega)| SimmCurvatureSensitivity {
                    risk_class: SimmRiskClass::InterestRate,
                    bucket: "USD".into(),
                    factor: format!("CURVE_{factor}"),
                    risk_tenor: Some("5Y".into()),
                    expiry_tenor: expiry.into(),
                    volatility_weighted_vega: vega,
                })
            })
            .collect();
        group.bench_function(BenchmarkId::from_parameter(factor_count), |b| {
            b.iter(|| {
                calculator
                    .calculate_from_sensitivities(black_box(&sensitivities), Currency::USD, as_of)
                    .expect("expiry-resolved curvature")
            });
        });
    }
    group.finish();
}

criterion_group!(
    benches,
    bench_margin_aggregation,
    bench_expiry_resolved_curvature
);
criterion_main!(benches);
