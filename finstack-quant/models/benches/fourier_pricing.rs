//! Benchmarks for product-independent Fourier-pricing hot paths.
//!
//! These cover optimizations that the analytic `option_pricing` / `swaption_pricing`
//! benches do not exercise:
//!
//! - **COS scalar batches** (`fourier::cos`): `bs_cos_price`,
//!   `merton_jump_cos_price`, and `vg_cos_price` invoked independently per strike
//!   with `CosConfig::new(64, 10.0, 1e-8)`.
//! - **Heston Fourier scalar batches** (`closed_form::heston_price`):
//!   each strike includes cutoff selection and fixed-cutoff quadrature.
//!
//! Batches hold 16 or 64 strikes of one expiry. The COS timers return their full
//! price vector. The Heston timer consumes each scalar price directly without
//! allocating a batch output.

use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use finstack_quant_models::closed_form::heston_price;
use finstack_quant_models::fourier::cos::{
    CosConfig, bs_cos_price, merton_jump_cos_price, vg_cos_price,
};
use finstack_quant_models::monte_carlo::process::heston::HestonProcessParams;
use finstack_quant_models::types::{OptionContractParams, OptionMarketParams, OptionType};
use std::hint::black_box;

/// Linearly spaced strikes from 70% to 130% of `spot`, including both endpoints.
fn make_strikes(spot: f64, n: usize) -> Vec<f64> {
    (0..n)
        .map(|i| spot * (0.7 + 0.6 * (i as f64) / ((n - 1).max(1) as f64)))
        .collect()
}

fn require_prices(prices: &[f64], count: usize) {
    assert_eq!(prices.len(), count);
    assert!(prices.iter().all(|price| price.is_finite()));
}

// COS scalar pricing across a strike batch.
fn bench_cos_batch(c: &mut Criterion) {
    let mut group = c.benchmark_group("cos_batch");

    for &n in &[16_usize, 64] {
        group.throughput(Throughput::Elements(n as u64));
        group.bench_with_input(BenchmarkId::from_parameter(n), &n, |b, &n| {
            let spot = 100.0;
            let (r, q, sigma, t) = (0.03_f64, 0.01_f64, 0.20_f64, 1.0_f64);
            let config = CosConfig::new(64, 10.0, 1e-8).expect("valid controls");
            let strikes = make_strikes(spot, n);
            let price_batch = |strikes: &[f64]| {
                strikes
                    .iter()
                    .map(|&strike| {
                        bs_cos_price(
                            &OptionMarketParams {
                                spot,
                                strike,
                                rate: r,
                                dividend_yield: q,
                                volatility: sigma,
                                time_to_expiry: t,
                                option_type: OptionType::Call,
                            },
                            &config,
                        )
                        .expect("resolved COS premium")
                    })
                    .collect::<Vec<_>>()
            };
            require_prices(&price_batch(&strikes), n);

            b.iter(|| black_box(price_batch(black_box(&strikes))));
        });
    }
    group.finish();
}

// COS scalar pricing across a strike batch under Merton jump-diffusion.
fn bench_cos_merton_jump(c: &mut Criterion) {
    let mut group = c.benchmark_group("cos_merton_jump");

    for &n in &[16_usize, 64] {
        group.throughput(Throughput::Elements(n as u64));
        group.bench_with_input(BenchmarkId::from_parameter(n), &n, |b, &n| {
            let spot = 100.0;
            let (r, q, t) = (0.03_f64, 0.01_f64, 1.0_f64);
            let (sigma, mu_jump, sigma_jump, lambda) = (0.20_f64, -0.10_f64, 0.25_f64, 0.40_f64);
            let config = CosConfig::new(64, 10.0, 1e-8).expect("valid controls");
            let strikes = make_strikes(spot, n);
            let price_batch = |strikes: &[f64]| {
                strikes
                    .iter()
                    .map(|&strike| {
                        let contract = OptionContractParams {
                            spot,
                            strike,
                            rate: r,
                            dividend_yield: q,
                            time_to_expiry: t,
                            option_type: OptionType::Call,
                        };
                        merton_jump_cos_price(
                            &contract, sigma, mu_jump, sigma_jump, lambda, &config,
                        )
                        .expect("resolved Merton COS premium")
                    })
                    .collect::<Vec<_>>()
            };
            require_prices(&price_batch(&strikes), n);

            b.iter(|| black_box(price_batch(black_box(&strikes))));
        });
    }
    group.finish();
}

// COS scalar pricing across a strike batch under Variance Gamma.
fn bench_cos_vg(c: &mut Criterion) {
    let mut group = c.benchmark_group("cos_vg");

    for &n in &[16_usize, 64] {
        group.throughput(Throughput::Elements(n as u64));
        group.bench_with_input(BenchmarkId::from_parameter(n), &n, |b, &n| {
            let spot = 100.0;
            let (r, q, t) = (0.03_f64, 0.01_f64, 1.0_f64);
            let (sigma, theta, nu) = (0.20_f64, -0.10_f64, 0.20_f64);
            let config = CosConfig::new(64, 10.0, 1e-8).expect("valid controls");
            let strikes = make_strikes(spot, n);
            let price_batch = |strikes: &[f64]| {
                strikes
                    .iter()
                    .map(|&strike| {
                        let contract = OptionContractParams {
                            spot,
                            strike,
                            rate: r,
                            dividend_yield: q,
                            time_to_expiry: t,
                            option_type: OptionType::Call,
                        };
                        vg_cos_price(&contract, sigma, theta, nu, &config)
                            .expect("resolved VG COS premium")
                    })
                    .collect::<Vec<_>>()
            };
            require_prices(&price_batch(&strikes), n);

            b.iter(|| black_box(price_batch(black_box(&strikes))));
        });
    }
    group.finish();
}

// Repeated scalar Heston pricing; no cross-strike cache is shared.
fn bench_heston_fourier_scalar_batch(c: &mut Criterion) {
    let mut group = c.benchmark_group("heston_fourier_scalar_batch");

    for &n in &[1_usize, 16, 64] {
        group.throughput(Throughput::Elements(n as u64));
        group.bench_with_input(BenchmarkId::from_parameter(n), &n, |b, &n| {
            let spot = 100.0;
            let time = 1.0_f64;
            let params = HestonProcessParams::new(0.03, 0.01, 1.5, 0.04, 0.3, -0.6, 0.04)
                .expect("valid benchmark Heston parameters");
            let strikes = if n == 1 {
                vec![spot]
            } else {
                make_strikes(spot, n)
            };
            let price = |strike| {
                heston_price(
                    &OptionContractParams {
                        spot,
                        strike,
                        rate: params.r,
                        dividend_yield: params.q,
                        time_to_expiry: time,
                        option_type: OptionType::Call,
                    },
                    &params.model,
                )
                .expect("valid Heston Fourier call")
            };
            let prices: Vec<_> = strikes.iter().copied().map(price).collect();
            require_prices(&prices, n);

            b.iter(|| {
                for &strike in &strikes {
                    black_box(price(black_box(strike)));
                }
            });
        });
    }
    group.finish();
}

criterion_group!(
    benches,
    bench_cos_batch,
    bench_cos_merton_jump,
    bench_cos_vg,
    bench_heston_fourier_scalar_batch
);
criterion_main!(benches);
