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
use finstack_quant_core::table::TableColumnData;
use finstack_quant_core::wire::DecimalWire;
use finstack_quant_portfolio::Portfolio;
use finstack_quant_portfolio::attribution::{AttributionPeriodConfig, ReportingBasis};
use finstack_quant_portfolio::book::Book;
use finstack_quant_portfolio::brinson::{SectorPeriod, brinson_fachler, carino_link};
use finstack_quant_portfolio::excess_return::{
    CellConfig, ExcessReturnPosition, ReferenceReturn, cell_returns_from_reference, excess_returns,
};
use finstack_quant_portfolio::factor_brinson::{
    FactorBrinsonInput, FactorBrinsonResult, factor_brinson_attribution,
};
use finstack_quant_portfolio::fi_attribution::{
    FiAttributionConfig, FiPositionSnapshot, FiQuote, FiQuoteLeg, campisi_attribution,
};
use finstack_quant_portfolio::grid_attribution::{GridPosition, grid_attribution};
use finstack_quant_portfolio::grouping::aggregate_by_book;
use finstack_quant_portfolio::performance::{LinkedReturn, twrr_linked};
use finstack_quant_portfolio::primitive::primitive_exposures;
use finstack_quant_portfolio::valuation::{
    PortfolioValuationOptions, RequestedMetrics, value_portfolio,
};
use finstack_quant_valuations::metrics::MetricId;
use rust_decimal_macros::dec;
use std::cell::LazyCell;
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
    for entity in source.entities().values().cloned() {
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

fn rollup_controls() -> (
    finstack_quant_core::market_data::context::MarketContext,
    FinstackConfig,
) {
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
    let sums = aggregate_by_book(&marks, controls.books(), Currency::USD).expect("deposit rollup");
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
    (market, config)
}

fn bench_book_rollup(c: &mut Criterion) {
    let mut group = c.benchmark_group("portfolio_book_rollup");
    // Qualify only selected books, once per size and outside every timed loop.
    let controls = LazyCell::new(rollup_controls);
    for (num_positions, reference) in [
        (250_usize, bench_common::TRACE_NAV_USD),
        (3_000, bench_common::LARGE_NAV_USD),
    ] {
        let inputs = LazyCell::new(|| {
            let (market, config) = &*controls;
            let portfolio = booked_institutional_portfolio(num_positions);
            let pv_only = PortfolioValuationOptions {
                strict_risk: false,
                metrics: RequestedMetrics::Only(Vec::new()),
            };
            let valuation = value_portfolio(&portfolio, market, config, &pv_only)
                .expect("bench: booked valuation");
            let totals = aggregate_by_book(&valuation, portfolio.books(), Currency::USD)
                .expect("bench: book rollup");
            assert_eq!(totals.len(), 13);
            // The 17 class subtotals allow one cent for quadrature error.
            assert!(
                (totals["ROOT"].amount() - reference).abs() < 0.01,
                "{:?}",
                totals["ROOT"]
            );
            // Exact Money accumulation versus binary64 summary rounding.
            assert!(
                (totals["ROOT"].amount() - valuation.total_base_currency.amount()).abs() < 0.005
            );

            (portfolio.books().clone(), valuation, totals)
        });
        group.bench_function(
            BenchmarkId::from_parameter(format!("{num_positions}pos")),
            |b| {
                let (books, valuation, _) = &*inputs;
                b.iter(|| {
                    aggregate_by_book(
                        black_box(valuation),
                        black_box(books),
                        black_box(Currency::USD),
                    )
                    .expect("bench: book rollup")
                });
            },
        );
        if num_positions == 3_000 {
            let desk = LazyCell::new(|| {
                let (books, valuation, totals) = &*inputs;
                let mut desk = books.clone();
                desk.retain(|id, _| id.as_str() == "DESK_0");
                let subset =
                    aggregate_by_book(valuation, &desk, Currency::USD).expect("bench: single desk");
                assert_eq!(subset["DESK_0"], totals["DESK_0"]);
                desk
            });
            group.bench_function("single_desk_3000pos", |b| {
                let (_, valuation, _) = &*inputs;
                let desk = &*desk;
                b.iter(|| {
                    aggregate_by_book(black_box(valuation), black_box(desk), Currency::USD)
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
    let config = FinstackConfig::default();
    let metrics: [MetricId; 0] = [];

    for num_positions in [64_usize, 250] {
        let inputs = LazyCell::new(|| {
            let portfolio = create_institutional_portfolio(num_positions);
            let exposure = primitive_exposures(&portfolio, &market, &config, &metrics)
                .expect("primitive preflight");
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
            portfolio
        });
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{num_positions}pos")),
            &num_positions,
            |b, _| {
                let portfolio = &*inputs;
                b.iter(|| {
                    primitive_exposures(
                        black_box(portfolio),
                        black_box(&market),
                        black_box(&config),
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
fn reporting_basis() -> ReportingBasis {
    ReportingBasis {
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
fn daily_brinson_config(index: i64) -> AttributionPeriodConfig {
    AttributionPeriodConfig {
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
    let inputs = LazyCell::new(|| {
        let sectors = brinson_sectors(50, 1.0);
        let config = AttributionPeriodConfig {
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
        (sectors, config)
    });
    group.bench_function("brinson_fachler_50_sectors", |b| {
        let (sectors, config) = &*inputs;
        b.iter(|| brinson_fachler(black_box(sectors), black_box(config)).expect("bench: brinson"));
    });

    let prepare = |n: i64, constant: bool| {
        (0..n)
            .map(|period| {
                let tilt = if constant { 1.0 } else { period as f64 };
                brinson_fachler(&brinson_sectors(20, tilt), &daily_brinson_config(period))
                    .expect("period")
            })
            .collect::<Vec<_>>()
    };

    // Preserve the original, rising 252-day request. Even with reduced
    // fractions the Carino-scaled rows exceed the 16,384-bit contract.
    // Never compare the time to reject it with a successful link.
    let rejected = LazyCell::new(|| {
        let periods = prepare(252, false);
        let run = || carino_link(black_box(&periods)).expect_err("size limit");
        let check = |error: &finstack_quant_portfolio::Error| {
            assert!(
                matches!(error, finstack_quant_portfolio::Error::InvalidInput(message)
                if message == "Brinson exact arithmetic exceeds its size limit")
            );
        };
        check(&run());
        periods
    });
    group.bench_function("reject_size_limit_252x20", |b| {
        let periods = &*rejected;
        b.iter(|| carino_link(black_box(periods)).expect_err("size limit"));
    });

    // Independent 65-digit decimal products and Carino factors. At 126 days
    // use the original upward tilt. The second series keeps a fixed 20 bp
    // selection gap for every sector for a full 252-day successful link.
    // A relative 1e-12 allowance covers binary conversion and linking.
    let rising = [
        9.261547896425588,
        37.46641223215244,
        65.6712765678793,
        93.87614090360616,
        122.08100523933302,
        150.28586957505988,
        178.49073391078673,
        206.69559824651358,
        234.90046258224044,
        263.1053269179673,
        291.31019125369414,
        319.515055589421,
        347.71991992514785,
        375.92478426087473,
        404.1296485966016,
        432.33451293232844,
        460.5393772680553,
        488.74424160378214,
        516.949105939509,
        545.1539702752359,
    ];
    for (id, n, constant, portfolio, benchmark, active, selections) in [
        (
            "carino_link_rising_126x20",
            126,
            false,
            5547.099203014222,
            2.9440212976077307,
            5544.155181716615,
            rising,
        ),
        (
            "carino_link_constant_252x20",
            252,
            true,
            24.596360108621383,
            14.555303995983367,
            10.041056112638017,
            [0.5020528056319008; 20],
        ),
    ] {
        let inputs = LazyCell::new(|| {
            let periods = prepare(n, constant);
            let linked = carino_link(&periods).expect("linked preflight");
            assert_eq!(linked.periods, periods);
            assert!((linked.portfolio_return_compounded - portfolio).abs() <= 1e-12 * portfolio);
            assert!((linked.benchmark_return_compounded - benchmark).abs() <= 1e-12);
            assert!((linked.linked_selection - active).abs() <= 1e-12 * active);
            assert_eq!(linked.linked_allocation, 0.0);
            assert_eq!(linked.linked_interaction, 0.0);
            assert!((linked.active_return_compounded - active).abs() <= 1e-12 * active);
            assert_eq!(linked.linked_sectors.len(), selections.len());
            for (i, (effect, expected)) in linked.linked_sectors.iter().zip(selections).enumerate()
            {
                assert_eq!(effect.sector, format!("S{i}"));
                assert_eq!(effect.allocation, 0.0);
                assert_eq!(effect.interaction, 0.0);
                assert!((effect.selection - expected).abs() <= 1e-12 * expected);
                assert!((effect.total - expected).abs() <= 1e-12 * expected);
            }
            periods
        });
        group.bench_function(id, |b| {
            let periods = &*inputs;
            b.iter(|| carino_link(black_box(periods)).expect("bench: carino"));
        });
    }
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
    let inputs = LazyCell::new(|| {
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
        let result =
            campisi_attribution(&portfolio, &benchmark, &config).expect("Campisi preflight");
        assert_eq!(result.sectors.len(), 20);
        assert!((result.portfolio_components.carry - 0.009863013698630137).abs() < 1e-12);
        assert!((result.portfolio_components.treasury - 0.005).abs() < 1e-12);
        assert!((result.portfolio_components.spread + 0.002).abs() < 1e-12);
        assert!((result.portfolio_components.residual - 0.000136486301369864).abs() < 1e-12);
        assert!((result.active_return - 0.0009995).abs() < 1e-12);
        assert!((result.total_residual - 0.0009995).abs() < 1e-12);
        (portfolio, benchmark, config)
    });
    group.bench_function("campisi_2000pos_20sectors", |b| {
        let (portfolio, benchmark, config) = &*inputs;
        b.iter(|| {
            campisi_attribution(
                black_box(portfolio),
                black_box(benchmark),
                black_box(config),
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
    let config = AttributionPeriodConfig {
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
        let inputs = LazyCell::new(|| {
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
            (portfolio, benchmark)
        });
        group.bench_function(name, |b| {
            let (portfolio, benchmark) = &*inputs;
            b.iter(|| {
                grid_attribution(
                    black_box(portfolio),
                    black_box(benchmark),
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
    let base_weight = finstack_quant_core::wire::DecimalWire(rust_decimal::Decimal::new(5, 4));
    let mut portfolio_weights = vec![base_weight; n_assets];
    let benchmark_weights = vec![base_weight; n_assets];
    portfolio_weights[0] =
        finstack_quant_core::wire::DecimalWire(rust_decimal::Decimal::new(105, 4));
    portfolio_weights[1] =
        finstack_quant_core::wire::DecimalWire(rust_decimal::Decimal::new(-95, 4));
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
    let inputs = LazyCell::new(|| {
        let (input, factor_returns) = factor_brinson_case();
        let check = |result: &FactorBrinsonResult| {
            assert!((result.benchmark_return - 0.01979975).abs() < 1e-12);
            assert!((result.active_return + 0.000011).abs() < 1e-12);
            assert!((result.allocation + 0.00000995).abs() < 1e-12);
            assert!((result.selection + 0.00000105).abs() < 1e-12);
        };
        let run = || {
            factor_brinson_attribution(black_box(&input), black_box(&factor_returns))
                .expect("factor-brinson")
        };
        check(&run());
        (input, factor_returns)
    });
    group.bench_function("factor_brinson_2000x20", |b| {
        let (input, factor_returns) = &*inputs;
        b.iter(|| {
            factor_brinson_attribution(black_box(input), black_box(factor_returns))
                .expect("bench: factor-brinson")
        });
    });
    group.finish();
}

fn bench_excess_return(c: &mut Criterion) {
    let mut group = c.benchmark_group("portfolio_excess_return");
    let inputs = LazyCell::new(|| {
        let reference: Vec<ReferenceReturn> = (0..40)
            .map(|index| ReferenceReturn {
                duration: 0.25 + index as f64 * 0.25,
                total_return: 0.01 + index as f64 * 0.001,
            })
            .collect();
        let table = cell_returns_from_reference(&reference, "UST", &CellConfig { width: 0.5 })
            .expect("bench: duration-cell table");
        let n_positions = 2_000_usize;
        let weight = finstack_quant_core::wire::DecimalWire(rust_decimal::Decimal::new(5, 4));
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
        (positions, table)
    });
    group.bench_function("excess_returns_2000pos", |b| {
        let (positions, table) = &*inputs;
        b.iter(|| excess_returns(black_box(positions), black_box(table)).expect("bench: excess"));
    });
    group.finish();
}

fn bench_twrr_linked(c: &mut Criterion) {
    use time::macros::date;

    // Two annual gross factors of 2^-30 preserve a positive balance of 2^-60.
    // The displayed cumulative loss rounds to -1 while the annual rate remains distinct.
    let tiny_balance = -0.999_999_999_068_677_4;
    let year = vec![
        date!(2021 - 01 - 01),
        date!(2021 - 07 - 01),
        date!(2022 - 01 - 01),
    ];
    let daily = |n| {
        (0..=n)
            .map(|day| date!(2021 - 01 - 01) + Duration::days(day))
            .collect::<Vec<_>>()
    };
    let mut terminal_252 = vec![0.0; 252];
    terminal_252[251] = -1.0;
    let mut rounded_1024 = vec![0.0; 1024];
    rounded_1024[0] = tiny_balance;
    rounded_1024[1023] = tiny_balance;
    let cases = [
        // Ordinary one-year growth is exactly 5/8.
        (
            "ordinary",
            vec![0.25, -0.5],
            year.clone(),
            -0.375,
            Some(-0.375),
            false,
        ),
        ("terminal", vec![0.25, -1.0], year, -1.0, Some(-1.0), true),
        (
            "rounded",
            vec![tiny_balance; 2],
            vec![
                date!(2021 - 01 - 01),
                date!(2022 - 01 - 01),
                date!(2023 - 01 - 01),
            ],
            -1.0,
            Some(tiny_balance),
            false,
        ),
        (
            "tiny",
            vec![1e-17],
            vec![date!(2021 - 01 - 01), date!(2021 - 01 - 02)],
            1e-17,
            None,
            false,
        ),
        ("flat_252", vec![0.0; 252], daily(252), 0.0, None, false),
        ("terminal_252", terminal_252, daily(252), -1.0, None, true),
        (
            "flat_1024",
            vec![0.0; 1024],
            daily(1024),
            0.0,
            Some(0.0),
            false,
        ),
        // Two exact gross factors 2^-30 and zero intervening returns. The
        // ACT/365F annualized display uses positive wealth over 1024 days.
        (
            "rounded_1024",
            rounded_1024,
            daily(1024),
            -1.0,
            Some(-0.9999996352828819),
            false,
        ),
    ];
    let mut group = c.benchmark_group("twrr_linked");
    for (name, periods, dates, cumulative, annualised, terminal) in cases {
        let checked = LazyCell::new(|| {
            let result = twrr_linked(&periods, &dates).expect("linked return");
            assert_eq!(result.start, dates[0]);
            assert_eq!(result.end, dates[periods.len()]);
            assert_eq!(result.num_periods, periods.len());
            assert_eq!(result.terminal_loss, terminal);
            assert_eq!(result.cumulative, cumulative);
            assert_eq!(result.annualised, annualised);
            assert_eq!(result.is_annualised, annualised.is_some());
            let table = result.to_table().expect("TWRR table");
            assert_eq!(table.get_row_count(), 1);
            for (field, data) in [
                ("start", TableColumnData::Date(vec![dates[0]])),
                ("end", TableColumnData::Date(vec![dates[periods.len()]])),
                (
                    "num_periods",
                    TableColumnData::NullableInt64(vec![Some(periods.len() as i64)]),
                ),
                (
                    "cumulative",
                    TableColumnData::NullableFloat64(vec![Some(cumulative)]),
                ),
                (
                    "annualised",
                    TableColumnData::NullableFloat64(vec![annualised]),
                ),
                (
                    "terminal_loss",
                    TableColumnData::NullableBoolean(vec![Some(terminal)]),
                ),
                (
                    "is_annualised",
                    TableColumnData::NullableBoolean(vec![Some(annualised.is_some())]),
                ),
            ] {
                assert_eq!(table.column(field).expect("table column").data, data);
            }
            result
        });
        group.bench_function(BenchmarkId::new("link", name), |b| {
            LazyCell::force(&checked);
            b.iter(|| twrr_linked(black_box(&periods), black_box(&dates)).expect("link"));
        });
        group.bench_function(BenchmarkId::new("export", name), |b| {
            let result = &*checked;
            b.iter(|| black_box(result).to_table().expect("export"));
        });
        let bytes = LazyCell::new(|| {
            let wire = serde_json::to_vec(&*checked).expect("encode");
            let restored: LinkedReturn = serde_json::from_slice(&wire).expect("restore");
            assert_eq!(restored, *checked);
            wire
        });
        group.bench_function(BenchmarkId::new("encode", name), |b| {
            LazyCell::force(&bytes);
            let result = &*checked;
            b.iter(|| serde_json::to_vec(black_box(result)).expect("encode"));
        });
        group.bench_function(BenchmarkId::new("restore", name), |b| {
            let wire = &*bytes;
            b.iter(|| serde_json::from_slice::<LinkedReturn>(black_box(wire)).expect("restore"));
        });
    }
    for n in [252, 1024] {
        let mut periods = vec![0.0; n];
        periods[0] = -1.0;
        let dates = daily(n as i64);
        let reject =
            || twrr_linked(black_box(&periods), black_box(&dates)).expect_err("early loss");
        let check = |error: &finstack_quant_portfolio::Error| {
            assert!(matches!(error,
                finstack_quant_portfolio::Error::Core(
                    finstack_quant_core::Error::Validation(msg)
                ) if msg.contains("final terminal")));
        };
        check(&reject());
        group.bench_function(BenchmarkId::new("reject_early_loss", n), |b| b.iter(reject));
    }
    let bad = r#"{"start":"2021-01-01","end":"2023-01-01","cumulative":-1.0,"annualised":-0.9,"terminal_loss":true,"is_annualised":true,"num_periods":2}"#;
    let reject =
        || serde_json::from_str::<LinkedReturn>(black_box(bad)).expect_err("false terminal");
    let check = |error: &serde_json::Error| {
        assert!(error.is_data() && error.to_string().contains("annualised == -1.0"));
    };
    check(&reject());
    group.bench_function("reject_restore/false_terminal", |b| b.iter(reject));
    for (label, order) in [("mixed", [0, 1, 2, 0]), ("held_out", [2, 0, 1, 2])] {
        let periods = [[0.25, -0.5], [0.25, -1.0], [-1.0, 0.25]];
        let dates = [
            date!(2021 - 01 - 01),
            date!(2021 - 07 - 01),
            date!(2022 - 01 - 01),
        ];
        let run = || order.map(|i| twrr_linked(black_box(&periods[i]), black_box(&dates)));
        for (i, result) in order.into_iter().zip(run()) {
            match i {
                0 => assert_eq!(result.expect("ordinary").annualised, Some(-0.375)),
                1 => assert!(result.expect("terminal").terminal_loss),
                _ => assert!(matches!(
                    result,
                    Err(finstack_quant_portfolio::Error::Core(
                        finstack_quant_core::Error::Validation(_)
                    ))
                )),
            }
        }
        group.bench_function(BenchmarkId::new("stream", label), |b| b.iter(run));
    }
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
    bench_excess_return,
    bench_twrr_linked
);
criterion_main!(benches);
