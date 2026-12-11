//! Benchmarks for product-independent Fourier-pricing hot paths.
//!
//! These cover optimizations that the analytic `option_pricing` / `swaption_pricing`
//! benches do not exercise:
//!
//! - **COS scalar batches** (`fourier::cos`): `bs_cos_price`,
//!   `merton_jump_cos_price`, and `vg_cos_price` invoked independently per strike
//!   with `CosConfig::new(64, 10.0, 1e-8)`.
//! - **Heston Fourier scalar batches** (`closed_form::heston_call_price_fourier`):
//!   each strike invokes the scalar API independently, including its adaptive
//!   grid construction and characteristic-function precomputation. This does
//!   not measure the internal shared-strip implementation.
//!
//! Fixtures and financial checks run only for selected Criterion cases, before
//! timing. The COS timers return their full price vector; Heston consumes a single
//! scalar price directly or every scalar price and its sum, without adding a
//! batch output allocation.

use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use finstack_quant_models::closed_form::{
    HestonFourierSettings, bs_price, heston_call_price_fourier,
};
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

/// Check every call against discounted no-arbitrage bounds and strike ordering.
fn validate_call_prices(spot: f64, strikes: &[f64], prices: &[f64], r: f64, q: f64, time: f64) {
    assert_eq!(prices.len(), strikes.len(), "one price per strike");
    let discounted_spot = spot * (-q * time).exp();
    let discount = (-r * time).exp();
    let tolerance = 1e-9 * discounted_spot;
    for (&strike, &price) in strikes.iter().zip(prices) {
        let lower_bound = (discounted_spot - strike * discount).max(0.0);
        assert!(price.is_finite(), "non-finite call price at K={strike}");
        assert!(
            price >= lower_bound - tolerance && price <= discounted_spot + tolerance,
            "call at K={strike} violates discounted bounds: {price}"
        );
    }
    assert!(
        strikes.windows(2).all(|pair| pair[0] < pair[1]),
        "fixture strikes must increase"
    );
    assert!(
        prices.windows(2).all(|pair| pair[0] + tolerance >= pair[1]),
        "calls must be non-increasing in strike"
    );
}

/// Compare fixture landmarks with a deliberately wider, finer initial grid.
fn validate_heston_convergence(
    spot: f64,
    strikes: &[f64],
    prices: &[f64],
    time: f64,
    params: &HestonProcessParams,
) {
    // This is a grid-convergence control using the canonical CF and checked
    // adaptive driver, not an independent Heston implementation. Three
    // landmarks bound untimed setup work even for the 256-strike case.
    let settings = HestonFourierSettings::new(400.0, 800, 16)
        .expect("valid Heston convergence-control settings");
    let mut landmarks = vec![0, strikes.len() / 2, strikes.len() - 1];
    landmarks.dedup();
    for index in landmarks {
        let strike = strikes[index];
        let reference = {
            let dynamics = params;
            heston_call_price_fourier(
                &finstack_quant_models::types::OptionContractParams {
                    spot,
                    strike,
                    rate: dynamics.r,
                    dividend_yield: dynamics.q,
                    time_to_expiry: time,
                    option_type: finstack_quant_models::types::OptionType::Call,
                },
                &dynamics.model,
                Some(&settings),
            )
        }
        .expect("converged Heston landmark reference");
        assert!(reference.is_finite(), "non-finite Heston reference");
        // Both drivers require 1e-9 discounted-spot agreement between grids;
        // leave one order of magnitude for their different starting grids.
        assert!(
            (prices[index] - reference).abs() <= 1e-8 * spot,
            "Heston grid disagreement at K={strike}: {} vs {reference}",
            prices[index]
        );
    }
}

/// Check a resolved-grid reference and the independent Black-Scholes limit.
fn validate_heston_controls() {
    let params = HestonProcessParams::new(0.05, 0.0, 2.0, 0.04, 0.3, -0.7, 0.04)
        .expect("valid Heston short-expiry control parameters");
    // The reference in models/src/closed_form/heston/tests.rs comes from a
    // 20,000-frequency, 320,000-node integration, independent of default grids.
    let short_expiry = {
        let dynamics = &params;
        heston_call_price_fourier(
            &finstack_quant_models::types::OptionContractParams {
                spot: 100.0,
                strike: 100.0,
                rate: dynamics.r,
                dividend_yield: dynamics.q,
                time_to_expiry: 0.001,
                option_type: finstack_quant_models::types::OptionType::Call,
            },
            &dynamics.model,
            None,
        )
    }
    .expect("converged Heston short-expiry control");
    assert!(
        short_expiry.is_finite() && (short_expiry - 0.254_803_543_342).abs() < 1e-9,
        "Heston short-expiry reference disagreement: {short_expiry}"
    );

    let params = HestonProcessParams::new(0.03, 0.01, 1.5, 0.04, 1e-10, -0.6, 0.04)
        .expect("valid near-deterministic Heston control parameters");
    let heston = {
        let dynamics = &params;
        heston_call_price_fourier(
            &finstack_quant_models::types::OptionContractParams {
                spot: 100.0,
                strike: 100.0,
                rate: dynamics.r,
                dividend_yield: dynamics.q,
                time_to_expiry: 1.0,
                option_type: finstack_quant_models::types::OptionType::Call,
            },
            &dynamics.model,
            None,
        )
    }
    .expect("converged near-deterministic Heston control");
    let reference = bs_price(&finstack_quant_models::types::OptionMarketParams {
        spot: 100.0,
        strike: 100.0,
        rate: 0.03,
        dividend_yield: 0.01,
        volatility: 0.2,
        time_to_expiry: 1.0,
        option_type: OptionType::Call,
    })
    .expect("valid Black-Scholes limit control");
    // This is an independent closed-form control, with the O(vol_of_vol)
    // correction bound used by the model's deterministic-limit regression.
    assert!(
        heston.is_finite() && (heston - reference).abs() < 20.0 * params.model.vol_of_vol + 1e-9,
        "Heston deterministic-limit disagreement: {heston} vs {reference}"
    );
}

// COS scalar pricing across a strike batch.
fn bench_cos_batch(c: &mut Criterion) {
    let mut group = c.benchmark_group("cos_batch");

    for &n in &[16_usize, 64, 256] {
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
            let prices = price_batch(&strikes);
            validate_call_prices(spot, &strikes, &prices, r, q, t);
            for (&strike, &price) in strikes.iter().zip(&prices) {
                let reference = bs_price(&OptionMarketParams {
                    spot,
                    strike,
                    rate: r,
                    dividend_yield: q,
                    volatility: sigma,
                    time_to_expiry: t,
                    option_type: OptionType::Call,
                })
                .expect("valid Black-Scholes reference");
                assert!(
                    reference.is_finite() && (price - reference).abs() < 1e-6,
                    "COS disagrees with Black-Scholes at K={strike}: {price} vs {reference}"
                );
            }
            let repeat = price_batch(&strikes);
            assert!(
                prices
                    .iter()
                    .map(|v| v.to_bits())
                    .eq(repeat.iter().map(|v| v.to_bits())),
                "BS COS batch must repeat bit-for-bit"
            );

            b.iter(|| black_box(price_batch(black_box(&strikes))));
        });
    }
    group.finish();
}

// COS scalar pricing across a strike batch under Merton jump-diffusion.
fn bench_cos_merton_jump(c: &mut Criterion) {
    let mut group = c.benchmark_group("cos_merton_jump");

    for &n in &[16_usize, 64, 256] {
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
            let prices = price_batch(&strikes);
            validate_call_prices(spot, &strikes, &prices, r, q, t);

            // Published Merton COS reference (fourier/cos.rs) at K = 110.0.
            let ref_contract = OptionContractParams {
                spot: 100.0,
                strike: 110.0,
                rate: 0.03,
                dividend_yield: 0.01,
                time_to_expiry: 1.0,
                option_type: OptionType::Call,
            };
            let ref_price =
                merton_jump_cos_price(&ref_contract, sigma, mu_jump, sigma_jump, lambda, &config)
                    .expect("Merton reference call");
            assert!(
                (ref_price - 6.612_743_286_008).abs() < 1e-8,
                "Merton COS reference disagreement: {ref_price}"
            );

            // Independent Black-Scholes limit checks (zero and tiny jump intensity).
            let bs_ref = bs_price(&ref_contract.with_volatility(sigma).expect("valid BS"))
                .expect("BS reference");
            let merton_zero =
                merton_jump_cos_price(&ref_contract, sigma, mu_jump, sigma_jump, 0.0, &config)
                    .expect("Merton zero-jump");
            assert!(
                (merton_zero - bs_ref).abs() < 1e-7,
                "Merton zero-jump disagrees with BS: {merton_zero} vs {bs_ref}"
            );
            let merton_tiny =
                merton_jump_cos_price(&ref_contract, sigma, mu_jump, sigma_jump, 1e-9, &config)
                    .expect("Merton near-BS");
            assert!(
                (merton_tiny - bs_ref).abs() < 1e-5,
                "Merton near-BS disagrees with BS: {merton_tiny} vs {bs_ref}"
            );

            let repeat = price_batch(&strikes);
            assert!(
                prices
                    .iter()
                    .map(|v| v.to_bits())
                    .eq(repeat.iter().map(|v| v.to_bits())),
                "Merton COS batch must repeat bit-for-bit"
            );

            b.iter(|| black_box(price_batch(black_box(&strikes))));
        });
    }
    group.finish();
}

// COS scalar pricing across a strike batch under Variance Gamma.
fn bench_cos_vg(c: &mut Criterion) {
    let mut group = c.benchmark_group("cos_vg");

    for &n in &[16_usize, 64, 256] {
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
            let prices = price_batch(&strikes);
            validate_call_prices(spot, &strikes, &prices, r, q, t);

            // Exact analytical VG call value: S=K=1, r=q=0, T=4, sigma=0.5, theta=-0.125, nu=4 => 1/3.
            let exact_vg = vg_cos_price(
                &OptionContractParams {
                    spot: 1.0,
                    strike: 1.0,
                    rate: 0.0,
                    dividend_yield: 0.0,
                    time_to_expiry: 4.0,
                    option_type: OptionType::Call,
                },
                0.5,
                -0.125,
                4.0,
                &config,
            )
            .expect("exact VG reference");
            assert!(
                (exact_vg - 1.0 / 3.0).abs() < 1e-8,
                "VG exact analytical disagreement: {exact_vg}"
            );

            // Independent Black-Scholes Gaussian limit (theta = 0, small nu).
            let atm_contract = OptionContractParams {
                spot,
                strike: spot,
                rate: r,
                dividend_yield: q,
                time_to_expiry: t,
                option_type: OptionType::Call,
            };
            let bs_atm = bs_price(&atm_contract.with_volatility(sigma).expect("valid BS"))
                .expect("BS ATM reference");
            let vg_bs_limit =
                vg_cos_price(&atm_contract, sigma, 0.0, 1e-4, &config).expect("VG BS limit");
            assert!(
                (vg_bs_limit - bs_atm).abs() < 1e-3,
                "VG Black-Scholes limit disagreement: {vg_bs_limit} vs {bs_atm}"
            );

            let repeat = price_batch(&strikes);
            assert!(
                prices
                    .iter()
                    .map(|v| v.to_bits())
                    .eq(repeat.iter().map(|v| v.to_bits())),
                "VG COS batch must repeat bit-for-bit"
            );

            b.iter(|| black_box(price_batch(black_box(&strikes))));
        });
    }
    group.finish();
}

// Repeated scalar Heston pricing; no cross-strike cache is shared.
fn bench_heston_fourier_scalar_batch(c: &mut Criterion) {
    let mut group = c.benchmark_group("heston_fourier_scalar_batch");

    for &n in &[1_usize, 16, 64, 256] {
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
            let prices: Vec<f64> = strikes
                .iter()
                .map(|&strike| {
                    {
                        let dynamics = &params;
                        heston_call_price_fourier(
                            &finstack_quant_models::types::OptionContractParams {
                                spot,
                                strike,
                                rate: dynamics.r,
                                dividend_yield: dynamics.q,
                                time_to_expiry: time,
                                option_type: finstack_quant_models::types::OptionType::Call,
                            },
                            &dynamics.model,
                            None,
                        )
                    }
                    .expect("valid Heston preflight price")
                })
                .collect();
            validate_call_prices(spot, &strikes, &prices, params.r, params.q, time);
            validate_heston_convergence(spot, &strikes, &prices, time, &params);
            validate_heston_controls();
            let repeat_first = heston_call_price_fourier(
                &OptionContractParams {
                    spot,
                    strike: strikes[0],
                    rate: params.r,
                    dividend_yield: params.q,
                    time_to_expiry: time,
                    option_type: OptionType::Call,
                },
                &params.model,
                None,
            )
            .expect("valid Heston repeat price");
            assert_eq!(
                prices[0].to_bits(),
                repeat_first.to_bits(),
                "Heston Fourier scalar price must repeat bit-for-bit"
            );

            if n == 1 {
                let strike = strikes[0];
                b.iter(|| {
                    black_box(
                        {
                            let dynamics = &params;
                            heston_call_price_fourier(
                                &finstack_quant_models::types::OptionContractParams {
                                    spot,
                                    strike: black_box(strike),
                                    rate: dynamics.r,
                                    dividend_yield: dynamics.q,
                                    time_to_expiry: time,
                                    option_type: finstack_quant_models::types::OptionType::Call,
                                },
                                &dynamics.model,
                                None,
                            )
                        }
                        .expect("Heston Fourier call price"),
                    )
                });
            } else {
                b.iter(|| {
                    let mut acc = 0.0_f64;
                    for &k in &strikes {
                        let price = {
                            let dynamics = &params;
                            heston_call_price_fourier(
                                &finstack_quant_models::types::OptionContractParams {
                                    spot,
                                    strike: black_box(k),
                                    rate: dynamics.r,
                                    dividend_yield: dynamics.q,
                                    time_to_expiry: time,
                                    option_type: finstack_quant_models::types::OptionType::Call,
                                },
                                &dynamics.model,
                                None,
                            )
                        }
                        .expect("Heston Fourier call price");
                        acc += black_box(price);
                    }
                    black_box(acc)
                });
            }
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
