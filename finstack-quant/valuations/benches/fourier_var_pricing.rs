//! Benchmark for the valuation-owned Taylor-VaR hot path.

#![allow(clippy::unwrap_used)]

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
use finstack_quant_valuations::metrics::risk::var_calculator::calculate_var_with_dispatch;
use finstack_quant_valuations::metrics::risk::{
    MarketHistory, MarketScenario, RiskFactorShift, RiskFactorType, VarConfig, VarMethod,
};
use finstack_quant_valuations::pricer::PricingDispatch;
use std::hint::black_box;
use time::Month;
mod support;

fn make_var_market() -> MarketContext {
    let base = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(base)
        .knots([
            (0.0, 1.0),
            (0.5, 0.985),
            (1.0, 0.970),
            (2.0, 0.940),
            (3.0, 0.910),
            (5.0, 0.850),
            (7.0, 0.800),
            (10.0, 0.730),
        ])
        .interp(InterpStyle::LogLinear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
}

fn make_var_bond(base: Date) -> Bond {
    Bond::fixed(
        "BOND-10Y",
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        finstack_quant_core::types::Rate::from_decimal(0.045).expect("valid rate fixture"),
        base,
        time::macros::date!(2034 - 12 - 30),
        finstack_quant_core::dates::StubKind::ShortFront,
        "USD-OIS",
    )
    .unwrap()
}

fn make_history(as_of: Date, n: usize) -> MarketHistory {
    // Synthetic shock inputs only. Production Taylor VaR owns all repricing
    // and the distribution and tail statistics for these scenarios.
    let scenarios = (0..n)
        .map(|index| {
            let bump = ((index as f64) - (n as f64) / 2.0) * 0.0002;
            MarketScenario::new(
                as_of,
                vec![RiskFactorShift {
                    factor: RiskFactorType::DiscountRate {
                        curve_id: CurveId::from("USD-OIS"),
                        tenor_years: 5.0,
                        grid_years: finstack_quant_valuations::metrics::STANDARD_BUCKETS_YEARS
                            .to_vec(),
                    },
                    shift: bump,
                }],
            )
        })
        .collect();
    MarketHistory::new(as_of, 252, scenarios)
}

fn multi_tenor_history(as_of: Date, n: usize) -> MarketHistory {
    let scenarios = (0..n)
        .map(|index| {
            // The same tenor can have different key-rate bump wings across grids.
            let grid: &[f64] = if index % 2 == 0 {
                &finstack_quant_valuations::metrics::STANDARD_BUCKETS_YEARS
            } else {
                &[1.0, 2.0, 5.0, 10.0, 20.0]
            };
            let mut shifts: Vec<_> = [2.0, 5.0, 10.0]
                .into_iter()
                .enumerate()
                .map(|(i, tenor_years)| RiskFactorShift {
                    factor: RiskFactorType::DiscountRate {
                        curve_id: CurveId::from("USD-OIS"),
                        tenor_years,
                        grid_years: grid.to_vec(),
                    },
                    shift: (((index * (i + 1)) % 101) as f64 - 50.0) * 0.00001,
                })
                .collect();
            shifts.rotate_left(index % 3);
            MarketScenario::new(as_of, shifts)
        })
        .collect();
    MarketHistory::new(as_of, n as u32, scenarios)
}

fn bench_taylor_var(c: &mut Criterion) {
    let mut group = c.benchmark_group("taylor_var");
    let base = Date::from_calendar_date(2025, Month::January, 1).unwrap();

    for (n, multi_tenor) in [(250_usize, false), (1000, false), (1000, true)] {
        let id = if multi_tenor {
            BenchmarkId::new("multi_tenor", n)
        } else {
            BenchmarkId::from_parameter(n)
        };
        group.bench_with_input(id, &n, |b, &n| {
            let market = make_var_market();
            let bond = make_var_bond(base);
            let history = if multi_tenor {
                multi_tenor_history(base, n)
            } else {
                make_history(base, n)
            };
            let config = VarConfig::var_99()
                .with_method(VarMethod::TaylorApproximation)
                .with_reporting_currency(Currency::USD);
            assert_eq!(config.method, VarMethod::TaylorApproximation);
            assert_eq!(config.reporting_currency, Some(Currency::USD));
            let base_value = bond
                .value(&market, base)
                .expect("Taylor VaR base bond price");
            assert_eq!(base_value.currency(), Currency::USD);
            // Independent QuantLib US settlement schedule, modified following
            // payments, 30/360 coupons and ACT/365F log-linear discounts.
            assert!((base_value.amount() - 11_124_749.997674854).abs() < 1e-7);
            support::bench(
                b,
                || {
                    calculate_var_with_dispatch(
                        black_box(&[&bond as &dyn Instrument]),
                        &market,
                        &history,
                        base,
                        &config,
                        PricingDispatch::InstrumentDefault,
                        None,
                    )
                    .expect("Taylor VaR")
                },
                |result| {
                    assert_eq!(result.num_scenarios, n);
                    assert_eq!(result.pnl_distribution.len(), n);
                    assert_eq!(result.confidence_level, 0.99);
                    assert!(result.var.is_finite() && result.var <= 0.0);
                    if multi_tenor {
                        assert!(result.var < 0.0);
                        assert!(result.pnl_distribution.last().is_some_and(|pnl| *pnl > 0.0));
                    }
                    assert!(
                        result.expected_shortfall.is_finite()
                            && result.expected_shortfall <= result.var
                    );
                    assert!(
                        result
                            .pnl_distribution
                            .iter()
                            .all(|value| value.is_finite())
                    );
                    assert!(
                        result
                            .pnl_distribution
                            .windows(2)
                            .all(|pair| pair[0] <= pair[1])
                    );
                },
            );
        });
    }
    group.finish();
}

criterion_group!(benches, bench_taylor_var);
criterion_main!(benches);
