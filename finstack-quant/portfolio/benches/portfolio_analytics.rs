//! Book-rollup and reporting analytics that sit next to the priced book.
//!
//! These paths were previously unit-tested only. Each group uses a
//! representative institutional or synthetic fixture so Criterion measures
//! the user-facing entry point rather than a micro-loop.

#[path = "bench_common.rs"]
mod bench_common;

use bench_common::{create_institutional_portfolio, create_market_context};
use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;
use finstack_quant_core::wire::DecimalWire;
use finstack_quant_portfolio::Portfolio;
use finstack_quant_portfolio::book::Book;
use finstack_quant_portfolio::brinson::{
    BrinsonPeriodConfig, SectorPeriod, brinson_fachler, carino_link,
};
use finstack_quant_portfolio::excess_return::{
    CellConfig, ExcessReturnPosition, ReferenceReturn, cell_returns_from_reference, excess_returns,
};
use finstack_quant_portfolio::factor_brinson::{FactorBrinsonInput, factor_brinson_attribution};
use finstack_quant_portfolio::fi_attribution::{
    FiAttributionConfig, FiPositionSnapshot, FiQuote, FiQuoteLeg, FiReportingBasis,
    campisi_attribution,
};
use finstack_quant_portfolio::grid_attribution::{
    GridAttributionConfig, GridPosition, grid_attribution,
};
use finstack_quant_portfolio::grouping::aggregate_by_book;
use finstack_quant_portfolio::primitive::primitive_exposures;
use finstack_quant_portfolio::valuation::{
    PortfolioValuationOptions, RequestedMetrics, value_portfolio,
};
use finstack_quant_valuations::metrics::MetricId;
use rust_decimal_macros::dec;
use std::hint::black_box;
use time::{Date, Duration};

fn booked_institutional_portfolio(num_positions: usize) -> finstack_quant_portfolio::Portfolio {
    let source = create_institutional_portfolio(num_positions);
    let n_regions = 4_usize;
    let n_desks = 8_usize;
    let desks_per_region = n_desks / n_regions;

    let mut builder = Portfolio::builder(format!("{}_BOOKS", source.id))
        .base_currency(source.base_currency)
        .as_of(source.as_of)
        .book(Book::new("ROOT", Some("Root".into())));
    for entity in source.entities.values().cloned() {
        builder = builder.entity(entity);
    }

    for region in 0..n_regions {
        builder = builder.book(
            Book::new(format!("REGION_{region}"), Some(format!("Region {region}")))
                .with_parent("ROOT"),
        );
        for desk in 0..desks_per_region {
            let desk_idx = region * desks_per_region + desk;
            builder = builder.book(
                Book::new(format!("DESK_{desk_idx}"), Some(format!("Desk {desk_idx}")))
                    .with_parent(format!("REGION_{region}")),
            );
        }
    }

    for (index, position) in source.positions().iter().cloned().enumerate() {
        builder = builder.position(position.with_book(format!("DESK_{}", index % n_desks)));
    }
    builder.build().expect("bench: booked portfolio")
}

fn bench_book_rollup(c: &mut Criterion) {
    let mut group = c.benchmark_group("portfolio_book_rollup");
    let market = create_market_context();
    let config = FinstackConfig::default();

    // Eight desks each hold a 730-day 4% ACT/360 deposit. USD D(2)
    // .915, EUR .9325, GBP .905. Spot conversion 1.10 and 1.25.
    // Fixed USD controls allow half a cent per reported amount.
    let mut controls = booked_institutional_portfolio(250);
    controls
        .set_positions(controls.positions()[..8].to_vec())
        .expect("one per desk");
    let marks = value_portfolio(
        &controls,
        &market,
        &config,
        &PortfolioValuationOptions::default(),
    )
    .expect("deposit controls");
    let sums = aggregate_by_book(&marks, &controls.books, Currency::USD).expect("deposit rollup");
    for (book, target) in [
        ("ROOT", 39_511_908.333_333_33),
        ("DESK_0", 989_216.666_666_67),
        ("DESK_1", 2_217_899.444_444_44),
        ("DESK_2", 3_669_020.833_333_33),
        ("DESK_3", 3_956_866.666_666_67),
        ("DESK_4", 5_544_748.611_111_11),
        ("DESK_5", 7_338_041.666_666_67),
        ("DESK_6", 6_924_516.666_666_67),
        ("DESK_7", 8_871_597.777_777_78),
    ] {
        assert!(
            (sums[book].amount() - target).abs() < 0.005,
            "{book}: {:?}",
            sums[book]
        );
    }
    for (num_positions, reference) in [
        (250_usize, bench_common::TRACE_NAV_USD),
        (3_000, bench_common::LARGE_NAV_USD),
    ] {
        let portfolio = booked_institutional_portfolio(num_positions);
        let pv_only = PortfolioValuationOptions {
            strict_risk: false,
            metrics: RequestedMetrics::Only(Vec::new()),
        };
        let valuation = value_portfolio(&portfolio, &market, &config, &pv_only)
            .expect("bench: booked valuation");
        let totals = aggregate_by_book(&valuation, &portfolio.books, Currency::USD)
            .expect("bench: book rollup");
        assert_eq!(totals.len(), 13);
        // The 17 class subtotals allow one cent for quadrature error.
        assert!(
            (totals["ROOT"].amount() - reference).abs() < 0.01,
            "{:?}",
            totals["ROOT"]
        );
        // Exact Money accumulation versus binary64 summary rounding.
        assert!((totals["ROOT"].amount() - valuation.total_base_currency.amount()).abs() < 0.005);

        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{num_positions}pos")),
            &num_positions,
            |b, _| {
                b.iter(|| {
                    aggregate_by_book(
                        black_box(&valuation),
                        black_box(&portfolio.books),
                        black_box(Currency::USD),
                    )
                    .expect("bench: book rollup")
                });
            },
        );
        if num_positions == 3_000 {
            let mut desk = portfolio.books.clone();
            desk.retain(|id, _| id.as_str() == "DESK_0");
            let subset =
                aggregate_by_book(&valuation, &desk, Currency::USD).expect("bench: single desk");
            assert_eq!(subset["DESK_0"], totals["DESK_0"]);
            group.bench_function("single_desk_3000pos", |b| {
                b.iter(|| {
                    aggregate_by_book(black_box(&valuation), black_box(&desk), Currency::USD)
                        .expect("bench: single desk")
                });
            });
        }
    }
    group.finish();
}

fn bench_primitive_exposure(c: &mut Criterion) {
    let mut group = c.benchmark_group("portfolio_primitive_exposure");
    group.sample_size(10);
    let market = create_market_context();
    let metrics: [MetricId; 0] = [];

    for num_positions in [64_usize, 250] {
        let portfolio = create_institutional_portfolio(num_positions);
        let exposure =
            primitive_exposures(&portfolio, &market, &metrics).expect("primitive preflight");
        assert_eq!(exposure.base_currency, Currency::USD);
        let deposit = exposure
            .aggregates
            .iter()
            .find(|row| row.instrument_id.as_str() == "DEPOSIT_0")
            .expect("deposit primitive");
        assert_eq!(deposit.net_quantity, 1.);
        assert_eq!(deposit.gross_quantity, 1.);
        assert!((deposit.net_value.amount() - 989_216.666_666_667).abs() < 0.005);
        assert!((deposit.gross_value.amount() - 989_216.666_666_667).abs() < 0.005);
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{num_positions}pos")),
            &num_positions,
            |b, _| {
                b.iter(|| {
                    primitive_exposures(
                        black_box(&portfolio),
                        black_box(&market),
                        black_box(metrics.as_slice()),
                    )
                    .expect("bench: primitive exposure")
                });
            },
        );
    }
    group.finish();
}

/// One common series, currency and reporting basis for every attribution bench.
fn reporting_basis() -> FiReportingBasis {
    FiReportingBasis {
        portfolio_series_id: "portfolio".into(),
        benchmark_series_id: "benchmark".into(),
        return_policy: "reinvested".into(),
        valuation: "dirty settlement".into(),
        fx: "native USD".into(),
        fees: "net of fees".into(),
    }
}

/// Quarter used by the single-period Brinson, Campisi and grid benches.
const QUARTER_START: Date = time::macros::date!(2025 - 01 - 01);
const QUARTER_END: Date = time::macros::date!(2025 - 04 - 01);

/// Brinson config for the `index`-th of a chain of contiguous one-day periods.
fn daily_brinson_config(index: i64) -> BrinsonPeriodConfig {
    BrinsonPeriodConfig {
        start: QUARTER_START + Duration::days(index),
        end: QUARTER_START + Duration::days(index + 1),
        currency: Currency::USD,
        basis: reporting_basis(),
    }
}

fn brinson_sectors(n_sectors: usize, tilt: f64) -> Vec<SectorPeriod> {
    let weight = DecimalWire(match n_sectors {
        50 => dec!(0.02),
        20 => dec!(0.05),
        _ => unreachable!(),
    });
    (0..n_sectors)
        .map(|index| SectorPeriod {
            sector: format!("S{index}"),
            portfolio_weight: weight,
            benchmark_weight: weight,
            portfolio_return: Some(0.012 + tilt * (index as f64) * 1e-4),
            benchmark_return: Some(0.010 + (index as f64) * 1e-4),
        })
        .collect()
}

fn bench_brinson(c: &mut Criterion) {
    let mut group = c.benchmark_group("portfolio_brinson");
    let sectors = brinson_sectors(50, 1.0);
    let config = BrinsonPeriodConfig {
        start: QUARTER_START,
        end: QUARTER_END,
        currency: Currency::USD,
        basis: reporting_basis(),
    };
    // Equal weights and 20 bp selection in every sector. Decimal
    // calculations with 1e-12 rounding allowance for reported returns.
    let result = brinson_fachler(&sectors, &config).expect("sector preflight");
    assert_eq!(result.sectors.len(), 50);
    assert!((result.portfolio_return - 0.01445).abs() < 1e-12);
    assert!((result.benchmark_return - 0.01245).abs() < 1e-12);
    assert!((result.total_selection - 0.002).abs() < 1e-12);
    assert!(result.total_allocation.abs() < 1e-12);
    assert!(result.total_interaction.abs() < 1e-12);
    group.bench_function("brinson_fachler_50_sectors", |b| {
        b.iter(|| {
            brinson_fachler(black_box(&sectors), black_box(&config)).expect("bench: brinson")
        });
    });

    let periods: Vec<_> = (0..252)
        .map(|period| {
            brinson_fachler(
                &brinson_sectors(20, period as f64),
                &daily_brinson_config(period),
            )
            .expect("period")
        })
        .collect();
    // Decimal product of 252 period factors starting at 1.012
    // and increasing by .00095 daily, versus constant 1.01095.
    // At this scale allow 1e-12 relative error for compounding.
    let linked = carino_link(&periods).expect("linked preflight");
    assert_eq!(linked.periods.len(), 252);
    assert!((linked.portfolio_return_compounded - 19_472_786_103_712.79).abs() < 19.5);
    assert!((linked.benchmark_return_compounded - 14.55530399598337).abs() < 1e-12);
    assert!((linked.linked_selection - 19_472_786_103_698.234).abs() < 19.5);
    assert!(linked.linked_allocation.abs() < 1e-12);
    assert!(linked.linked_interaction.abs() < 1e-12);
    group.bench_function("carino_link_252x20", |b| {
        b.iter(|| carino_link(black_box(&periods)).expect("bench: carino"));
    });
    group.finish();
}

fn campisi_side(tilt: f64) -> Vec<FiPositionSnapshot> {
    let weight = DecimalWire(dec!(0.0005));
    let leg = |basis: &str, duration, opening, closing| FiQuoteLeg {
        sensitivity_basis: basis.to_string(),
        duration,
        opening: FiQuote {
            basis: basis.to_string(),
            rate: opening,
        },
        closing: FiQuote {
            basis: basis.to_string(),
            rate: closing,
        },
    };
    (0..2_000)
        .map(|index| FiPositionSnapshot {
            id: format!("POSITION-{index}"),
            sector: format!("S{}", index % 20),
            weight,
            total_return: 0.012 + tilt * (index as f64) * 1e-6,
            opening_market_value: Money::from((100_i64, Currency::USD)),
            annual_coupon: Money::from((4_i64, Currency::USD)),
            treasury: Some(leg("UST 5Y par", 5.0, 0.03, 0.029)),
            spread: Some(leg("USD-OIS settlement Z", 4.0, 0.01, 0.0105)),
        })
        .collect()
}

fn bench_campisi(c: &mut Criterion) {
    let mut group = c.benchmark_group("portfolio_campisi");
    let config = FiAttributionConfig {
        start: QUARTER_START,
        end: QUARTER_END,
        currency: Currency::USD,
        basis: reporting_basis(),
        sectors: (0..20).map(|index| format!("S{index}")).collect(),
    };
    let portfolio = campisi_side(1.0);
    let benchmark = campisi_side(0.0);
    // 90 days ACT/365F, 4% cash coupon, 5y Treasury -10 bp,
    // 4y settlement Z +5 bp. Equal sector weights isolate residual.
    let result = campisi_attribution(&portfolio, &benchmark, &config).expect("Campisi preflight");
    assert_eq!(result.sectors.len(), 20);
    assert!((result.portfolio_components.carry - 0.009863013698630137).abs() < 1e-12);
    assert!((result.portfolio_components.treasury - 0.005).abs() < 1e-12);
    assert!((result.portfolio_components.spread + 0.002).abs() < 1e-12);
    assert!((result.portfolio_components.residual - 0.000136486301369864).abs() < 1e-12);
    assert!((result.active_return - 0.0009995).abs() < 1e-12);
    assert!((result.total_residual - 0.0009995).abs() < 1e-12);
    group.bench_function("campisi_2000pos_20sectors", |b| {
        b.iter(|| {
            campisi_attribution(
                black_box(&portfolio),
                black_box(&benchmark),
                black_box(&config),
            )
            .expect("bench: campisi")
        });
    });
    group.finish();
}

fn grid_side(n_positions: usize, n_cells: usize, n_sectors: usize, tilt: f64) -> Vec<GridPosition> {
    let weight = DecimalWire(dec!(0.0005));
    (0..n_positions)
        .map(|index| GridPosition {
            cell: format!("C{}", index % n_cells),
            sector: format!("S{}", index % n_sectors),
            weight,
            total_return: 0.011 + tilt * (index as f64) * 1e-6,
        })
        .collect()
}

fn bench_grid_attribution(c: &mut Criterion) {
    let mut group = c.benchmark_group("portfolio_grid_attribution");
    let config = GridAttributionConfig {
        start: QUARTER_START,
        end: QUARTER_END,
        currency: Currency::USD,
        basis: reporting_basis(),
    };
    // The original modulo pattern visits just 20 pairs. The coprime
    // dimensions in the second case visit every cell/sector combination.
    for (name, cells, pairs) in [
        ("grid_2000pos_10x20", 10, 20),
        ("dense_grid_2000pos_11x20", 11, 220),
    ] {
        let portfolio = grid_side(2_000, cells, 20, 1.0);
        let benchmark = grid_side(2_000, cells, 20, 0.0);
        let result = grid_attribution(&portfolio, &benchmark, &config).expect("bench: grid");
        assert_eq!(result.curve_effects.len(), cells);
        assert_eq!(result.sector_effects.len(), pairs);
        // Equal weights in every cell-sector pair. All excess is
        // selection, the mean of the 2,000 zero-based micro-returns.
        assert!((result.portfolio_return - 0.0119995).abs() < 1e-12);
        assert!((result.benchmark_return - 0.011).abs() < 1e-12);
        assert!((result.active_return - 0.0009995).abs() < 1e-12);
        assert!((result.total_selection - 0.0009995).abs() < 1e-12);
        assert!(result.total_curve.abs() < 1e-12);
        assert!(result.total_sector.abs() < 1e-12);
        group.bench_function(name, |b| {
            b.iter(|| {
                grid_attribution(
                    black_box(&portfolio),
                    black_box(&benchmark),
                    black_box(&config),
                )
                .expect("bench: grid")
            });
        });
    }
    group.finish();
}

fn factor_brinson_case() -> (FactorBrinsonInput, Vec<f64>) {
    let (n_assets, n_factors) = (2_000, 20);
    let mut exposures = vec![0.0; n_assets * n_factors];
    let mut asset_returns = Vec::with_capacity(n_assets);
    let mut portfolio_weights = vec![0.0005; n_assets];
    let benchmark_weights = vec![0.0005; n_assets];
    portfolio_weights[0] = 0.0105;
    portfolio_weights[1] = -0.0095;
    for index in 0..n_assets {
        let factor = index % n_factors;
        exposures[index * n_factors + factor] = 1.0;
        asset_returns.push(0.01 + 0.001 * (factor as f64) + 0.0001 * ((index % 7) as f64));
    }
    // Independently tabulated sector returns for 100 assets per
    // sector, uniform benchmark weights and the seven-name cycle.
    let factor_returns = vec![
        0.0103, 0.011295, 0.012297, 0.013299, 0.014301, 0.015303, 0.016305, 0.0173, 0.018295,
        0.019297, 0.020299, 0.021301, 0.022303, 0.023305, 0.0243, 0.025295, 0.026297, 0.027299,
        0.028301, 0.029303,
    ];
    let input = FactorBrinsonInput {
        asset_ids: (0..n_assets).map(|index| format!("A{index}")).collect(),
        asset_returns,
        exposures,
        factor_names: (0..n_factors).map(|index| format!("F{index}")).collect(),
        portfolio_weights,
        benchmark_weights,
    };
    (input, factor_returns)
}

fn bench_factor_brinson(c: &mut Criterion) {
    let mut group = c.benchmark_group("portfolio_factor_brinson");
    let (input, factor_returns) = factor_brinson_case();
    let result = factor_brinson_attribution(&input, &factor_returns).expect("factor preflight");
    assert!((result.benchmark_return - 0.01979975).abs() < 1e-12);
    assert!((result.active_return + 0.000011).abs() < 1e-12);
    assert!((result.allocation + 0.00000995).abs() < 1e-12);
    assert!((result.selection + 0.00000105).abs() < 1e-12);
    group.bench_function("factor_brinson_2000x20", |b| {
        b.iter(|| {
            factor_brinson_attribution(black_box(&input), black_box(&factor_returns))
                .expect("bench: factor-brinson")
        });
    });
    group.finish();
}

fn bench_excess_return(c: &mut Criterion) {
    let mut group = c.benchmark_group("portfolio_excess_return");
    let reference: Vec<ReferenceReturn> = (0..40)
        .map(|index| ReferenceReturn {
            duration: 0.25 + index as f64 * 0.25,
            total_return: 0.01 + index as f64 * 0.001,
        })
        .collect();
    let table = cell_returns_from_reference(&reference, "UST", &CellConfig { width: 0.5 })
        .expect("bench: duration-cell table");
    let n_positions = 2_000_usize;
    let weight = 0.0005;
    let positions: Vec<ExcessReturnPosition> = (0..n_positions)
        .map(|index| ExcessReturnPosition {
            id: format!("P{index}"),
            weight,
            duration: 0.3 + (index % 35) as f64 * 0.25,
            total_return: 0.015 + (index as f64) * 1e-6,
        })
        .collect();

    // 0.5 year cells, quarter-year UST points and 35 duration
    // slots repeated across equal-weight positions. Decimal means.
    let result = excess_returns(&positions, &table).expect("excess preflight");
    assert_eq!(result.positions.len(), 2_000);
    assert!((result.positions[0].base_return - 0.010).abs() < 1e-12);
    assert!((result.positions[0].excess_return - 0.005).abs() < 1e-12);
    assert!((result.portfolio_total_return - 0.0159995).abs() < 1e-12);
    assert!((result.portfolio_base_return - 0.0269625).abs() < 1e-12);
    assert!((result.portfolio_excess_return + 0.010963).abs() < 1e-12);
    group.bench_function("excess_returns_2000pos", |b| {
        b.iter(|| excess_returns(black_box(&positions), black_box(&table)).expect("bench: excess"));
    });
    group.finish();
}

criterion_group!(
    benches,
    bench_book_rollup,
    bench_primitive_exposure,
    bench_brinson,
    bench_campisi,
    bench_grid_attribution,
    bench_factor_brinson,
    bench_excess_return
);
criterion_main!(benches);
