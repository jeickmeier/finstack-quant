//! Book rollup, primitive exposure, performance attribution and linked returns.
//!
//! The first two groups run on the mixed book of `bench_common.rs`, the others on
//! synthetic weights and returns.

#[path = "bench_common.rs"]
mod bench_common;

use bench_common::{BookTerms, create_market_context, create_portfolio};
use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;
use finstack_quant_core::wire::DecimalWire;
use finstack_quant_portfolio::Portfolio;
use finstack_quant_portfolio::attribution::{AttributionPeriodConfig, ReportingBasis};
use finstack_quant_portfolio::book::Book;
use finstack_quant_portfolio::brinson::{SectorPeriod, brinson_fachler, carino_link};
use finstack_quant_portfolio::excess_return::{
    CellConfig, ExcessReturnPosition, ReferenceReturn, cell_returns_from_reference, excess_returns,
};
use finstack_quant_portfolio::factor_brinson::{FactorBrinsonInput, factor_brinson_attribution};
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
use time::macros::date;
use time::{Date, Duration};

/// Mixed book spread over eight desks in four regions.
fn booked_portfolio(num_positions: usize) -> Portfolio {
    let source = create_portfolio(num_positions, &BookTerms::default());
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

fn bench_book_rollup(c: &mut Criterion) {
    let mut group = c.benchmark_group("portfolio_book_rollup");
    for num_positions in [250_usize, 3_000] {
        let inputs = LazyCell::new(|| {
            let portfolio = booked_portfolio(num_positions);
            let pv_only = PortfolioValuationOptions {
                strict_risk: false,
                metrics: RequestedMetrics::Only(Vec::new()),
            };
            let valuation = value_portfolio(
                &portfolio,
                &create_market_context(),
                &FinstackConfig::default(),
                &pv_only,
            )
            .expect("bench: booked valuation");
            (portfolio.books().clone(), valuation)
        });
        group.bench_function(
            BenchmarkId::from_parameter(format!("{num_positions}pos")),
            |b| {
                let (books, valuation) = &*inputs;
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
            group.bench_function("single_desk_3000pos", |b| {
                let (books, valuation) = &*inputs;
                let mut desk = books.clone();
                desk.retain(|id, _| id.as_str() == "DESK_0");
                b.iter(|| {
                    aggregate_by_book(black_box(valuation), black_box(&desk), Currency::USD)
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
        group.bench_function(
            BenchmarkId::from_parameter(format!("{num_positions}pos")),
            |b| {
                let portfolio = create_portfolio(num_positions, &BookTerms::default());
                b.iter(|| {
                    primitive_exposures(
                        black_box(&portfolio),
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
const QUARTER_START: Date = date!(2025 - 01 - 01);
const QUARTER_END: Date = date!(2025 - 04 - 01);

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
    let sectors = brinson_sectors(50, 1.0);
    let config = AttributionPeriodConfig {
        start: QUARTER_START,
        end: QUARTER_END,
        currency: Currency::USD,
        basis: reporting_basis(),
    };
    group.bench_function("brinson_fachler_50_sectors", |b| {
        b.iter(|| {
            brinson_fachler(black_box(&sectors), black_box(&config)).expect("bench: brinson")
        });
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

    // Rising sector returns over 252 days exceed the exact-arithmetic size limit, so this
    // times a rejection. The same series links over 126 days.
    let rejected = LazyCell::new(|| prepare(252, false));
    group.bench_function("reject_size_limit_252x20", |b| {
        let periods = &*rejected;
        b.iter(|| carino_link(black_box(periods)).expect_err("size limit"));
    });
    for (id, n, constant) in [
        ("carino_link_rising_126x20", 126, false),
        ("carino_link_constant_252x20", 252, true),
    ] {
        let inputs = LazyCell::new(|| prepare(n, constant));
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
    let config = FiAttributionConfig {
        start: QUARTER_START,
        end: QUARTER_END,
        currency: Currency::USD,
        basis: reporting_basis(),
        sectors: (0..20).map(|index| format!("S{index}")).collect(),
    };
    let portfolio = campisi_side(1.0);
    let benchmark = campisi_side(0.0);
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
    let config = AttributionPeriodConfig {
        start: QUARTER_START,
        end: QUARTER_END,
        currency: Currency::USD,
        basis: reporting_basis(),
    };
    // Position `i` is in cell `i % cells` and sector `i % 20`: 20 occupied pairs with ten
    // cells, and all 220 pairs with eleven.
    for (name, cells) in [("grid_2000pos_10x20", 10), ("dense_grid_2000pos_11x20", 11)] {
        let portfolio = grid_side(2_000, cells, 20, 1.0);
        let benchmark = grid_side(2_000, cells, 20, 0.0);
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
    let base_weight = DecimalWire(dec!(0.0005));
    let mut portfolio_weights = vec![base_weight; n_assets];
    let benchmark_weights = vec![base_weight; n_assets];
    portfolio_weights[0] = DecimalWire(dec!(0.0105));
    portfolio_weights[1] = DecimalWire(dec!(-0.0095));
    for index in 0..n_assets {
        let factor = index % n_factors;
        exposures[index * n_factors + factor] = 1.0;
        asset_returns.push(0.01 + 0.001 * (factor as f64) + 0.0001 * ((index % 7) as f64));
    }
    // Factor returns must explain the benchmark return, so each is the mean over its assets.
    let mut factor_returns = vec![0.0; n_factors];
    for (index, asset_return) in asset_returns.iter().enumerate() {
        factor_returns[index % n_factors] += asset_return / (n_assets / n_factors) as f64;
    }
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
    let positions: Vec<ExcessReturnPosition> = (0..2_000)
        .map(|index| ExcessReturnPosition {
            id: format!("P{index}"),
            weight: DecimalWire(dec!(0.0005)),
            duration: 0.3 + (index % 35) as f64 * 0.25,
            total_return: 0.015 + (index as f64) * 1e-6,
        })
        .collect();
    group.bench_function("excess_returns_2000pos", |b| {
        b.iter(|| excess_returns(black_box(&positions), black_box(&table)).expect("bench: excess"));
    });
    group.finish();
}

fn bench_twrr_linked(c: &mut Criterion) {
    let daily = |n: usize| {
        (0..=n as i64)
            .map(|day| date!(2021 - 01 - 01) + Duration::days(day))
            .collect::<Vec<_>>()
    };
    // Two such periods leave a positive balance, although the cumulative loss rounds to -1.
    let near_total_loss = 2.0_f64.powi(-30) - 1.0;
    let year = [
        date!(2021 - 01 - 01),
        date!(2021 - 07 - 01),
        date!(2022 - 01 - 01),
    ];
    let mut terminal_252 = vec![0.0; 252];
    terminal_252[251] = -1.0;
    let mut rounded_1024 = vec![0.0; 1024];
    rounded_1024[0] = near_total_loss;
    rounded_1024[1023] = near_total_loss;
    let cases = [
        ("ordinary", vec![0.25, -0.5], year.to_vec()),
        ("terminal", vec![0.25, -1.0], year.to_vec()),
        (
            "rounded",
            vec![near_total_loss; 2],
            vec![
                date!(2021 - 01 - 01),
                date!(2022 - 01 - 01),
                date!(2023 - 01 - 01),
            ],
        ),
        ("tiny", vec![1e-17], daily(1)),
        ("flat_252", vec![0.0; 252], daily(252)),
        ("terminal_252", terminal_252, daily(252)),
        ("flat_1024", vec![0.0; 1024], daily(1024)),
        ("rounded_1024", rounded_1024, daily(1024)),
    ];
    let mut group = c.benchmark_group("twrr_linked");
    for (name, periods, dates) in cases {
        let result = twrr_linked(&periods, &dates).expect("linked return");
        let wire = serde_json::to_vec(&result).expect("encode");
        group.bench_function(BenchmarkId::new("link", name), |b| {
            b.iter(|| twrr_linked(black_box(&periods), black_box(&dates)).expect("link"));
        });
        group.bench_function(BenchmarkId::new("export", name), |b| {
            b.iter(|| black_box(&result).to_table().expect("export"));
        });
        group.bench_function(BenchmarkId::new("encode", name), |b| {
            b.iter(|| serde_json::to_vec(black_box(&result)).expect("encode"));
        });
        group.bench_function(BenchmarkId::new("restore", name), |b| {
            b.iter(|| serde_json::from_slice::<LinkedReturn>(black_box(&wire)).expect("restore"));
        });
    }
    // A total loss before the last period is rejected.
    for n in [252, 1024] {
        let mut periods = vec![0.0; n];
        periods[0] = -1.0;
        let dates = daily(n);
        group.bench_function(BenchmarkId::new("reject_early_loss", n), |b| {
            b.iter(|| twrr_linked(black_box(&periods), black_box(&dates)).expect_err("early loss"));
        });
    }
    // A terminal loss has an annualised return of -1.
    let false_terminal = r#"{"start":"2021-01-01","end":"2023-01-01","cumulative":-1.0,"annualised":-0.9,"terminal_loss":true,"is_annualised":true,"num_periods":2}"#;
    group.bench_function("reject_restore/false_terminal", |b| {
        b.iter(|| {
            serde_json::from_str::<LinkedReturn>(black_box(false_terminal))
                .expect_err("false terminal")
        });
    });
    // Streams of an ordinary return, a terminal loss and a rejected early loss.
    let periods = [[0.25, -0.5], [0.25, -1.0], [-1.0, 0.25]];
    for (label, order) in [("mixed", [0, 1, 2, 0]), ("held_out", [2, 0, 1, 2])] {
        group.bench_function(BenchmarkId::new("stream", label), |b| {
            b.iter(|| order.map(|i| twrr_linked(black_box(&periods[i]), black_box(&year))));
        });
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
