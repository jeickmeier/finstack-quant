//! Portfolio margin over real USD term repos and expiry-resolved SIMM inputs.

use std::sync::Arc;

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_margin::calculators::im::SimmCalculator;
use finstack_quant_margin::types::{
    NettingSetId, SimmCurvatureSensitivity, SimmRiskClass, SimmSensitivities,
};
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
            id,
            Money::from((principal, Currency::USD)),
            CollateralSpec::new("UST-10Y", 50_000.0, "UST_10Y_PRICE"),
            0.045,
            date!(2025 - 01 - 02),
            date!(2025 - 02 - 03),
            "USD-OIS",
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

fn bench_margin_aggregation(c: &mut Criterion) {
    let mut group = c.benchmark_group("portfolio_margin_aggregation");
    group.sample_size(10);
    let as_of = date!(2025 - 01 - 01);
    let market = MarketContext::new()
        .insert(
            DiscountCurve::flat("USD-OIS", as_of, 0.0, DayCount::Act365F).expect("USD discount"),
        )
        .expect("USD market");
    let collateral_balances = finstack_quant_core::FxHashMap::default();

    // Decimal worksheet. Each $10m lot earns $40k over 32 days on ACT/360
    // at par discount. IR risk is 33 days on ACT/365 at one basis point of
    // principal, SIMM v2.6 D.2 regular 3M weight 90. Each set has 64 or 256
    // lots. Allow one microdollar for floating-point accumulation.
    for (n_positions, total_im, total_vm, sets) in [
        (
            256_usize,
            5_207_671.232_876_712,
            -25_600_000.0,
            [
                ("A", 520_767.123_287_671_25, -2_560_000.0),
                ("B", 1_041_534.246_575_342_5, -5_120_000.0),
                ("C", 1_562_301.369_863_013_7, -7_680_000.0),
                ("D", 2_083_068.493_150_685, -10_240_000.0),
            ],
        ),
        (
            1_024,
            20_830_684.931_506_85,
            -102_400_000.0,
            [
                ("A", 2_083_068.493_150_685, -10_240_000.0),
                ("B", 4_166_136.986_301_37, -20_480_000.0),
                ("C", 6_249_205.479_452_055, -30_720_000.0),
                ("D", 8_332_273.972_602_74, -40_960_000.0),
            ],
        ),
    ] {
        let portfolio = margin_portfolio(n_positions, as_of);
        let result = portfolio_margin(&portfolio, &market, as_of, &collateral_balances)
            .expect("portfolio margin");
        assert!(result.degraded_positions.is_empty());
        assert_eq!(result.positions_without_margin, 0);
        assert_eq!(result.total_positions, n_positions);
        assert_eq!(result.by_netting_set.len(), 4);
        assert!((result.total_initial_margin.amount() - total_im).abs() < 1e-6);
        assert_eq!(result.total_variation_margin.amount(), total_vm);
        for (id, im, vm) in sets {
            let set = &result.by_netting_set[&NettingSetId::bilateral(id, "REPO_NETTING")];
            assert!((set.initial_margin.amount() - im).abs() < 1e-6);
            assert_eq!(set.variation_margin.amount(), vm);
        }
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{n_positions}pos_x_4sets")),
            &n_positions,
            |b, _| {
                b.iter(|| {
                    portfolio_margin(
                        std::hint::black_box(&portfolio),
                        std::hint::black_box(&market),
                        as_of,
                        std::hint::black_box(&collateral_balances),
                    )
                    .expect("bench: portfolio margin")
                });
            },
        );
    }
    group.finish();
}

fn bench_expiry_resolved_curvature(c: &mut Criterion) {
    let calculator = SimmCalculator::new(finstack_quant_margin::SimmVersion::default())
        .expect("embedded registry");
    let mut group = c.benchmark_group("simm_expiry_resolved_curvature");
    // SIMM v2.6 paragraph 11 and D.2. Per-factor curvature USD 480.8219178
    // after separate 14-day and 365-day expiry scaling. Same 5Y tenor,
    // squared subcurve correlation 0.993², theta zero, 99.5% normal quantile,
    // IR historical volatility ratio 0.47. Decimal worksheet, USD 1e-6.
    for (factor_count, expected) in [(16, 229_781.968_695_182_32), (64, 918_869.469_211_724_9)] {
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
        let as_of = date!(2025 - 01 - 15);
        let result = calculator
            .calculate_from_sensitivities(&sensitivities, Currency::USD, as_of)
            .expect("IR curvature");
        assert!((result.amount.amount() - expected).abs() < 1e-6);
        assert!((result.breakdown["interest_rate_Curvature"].amount() - expected).abs() < 1e-6);
        group.bench_with_input(
            BenchmarkId::from_parameter(factor_count),
            &sensitivities,
            |b, sensitivities| {
                b.iter(|| {
                    calculator
                        .calculate_from_sensitivities(
                            std::hint::black_box(sensitivities),
                            Currency::USD,
                            as_of,
                        )
                        .expect("valid expiry-resolved curvature inputs")
                });
            },
        );
    }
    group.finish();
}

criterion_group!(
    benches,
    bench_margin_aggregation,
    bench_expiry_resolved_curvature
);
criterion_main!(benches);
