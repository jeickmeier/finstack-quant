//! Benchmarks for volatility modeling, calibration, arbitrage checks, and replication.
//!
//! Covers:
//! - SABR smile evaluation (`SabrSmile::generate_smile`) and multi-start calibration (`SabrCalibrator`)
//! - SVI calibration (`calibrate_svi`)
//! - Black and Bachelier implied-volatility inversion batches
//! - Pointwise Dupire local-vol extraction (`LocalVolSurface::from_implied_vol`) and PDE calibration (`LocalVolSurface::calibrate`)
//! - Rough Heston Fourier European pricing (`RoughHestonFourierParams::price_european`)
//! - Volatility surface arbitrage suite (`check_surface`)
//! - FX delta-surface materialization and query evaluation
//! - Carr-Madan forward variance replication
//!
//! Fixtures and numerical/determinism preflights run only for selected
//! Criterion cases, outside `b.iter`.

use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::surfaces::{
    FxDeltaVolSurface, VolGridOpts, VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::money::fx::CurrencyPair;
use finstack_quant_models::closed_form::{IvControls, OptionModel, implied_vol};
use finstack_quant_models::closed_form::{bachelier_price, black76_price, bs_price};
use finstack_quant_models::types::{OptionContractParams, OptionType};
use finstack_quant_models::volatility::arbitrage::{
    ArbitrageCheckConfig, ArbitrageStatus, check_surface,
};
use finstack_quant_models::volatility::local_vol::{LocalVolGridKind, LocalVolSurface};
use finstack_quant_models::volatility::rough_heston::{
    RoughHestonControls, RoughHestonFourierParams,
};
use finstack_quant_models::volatility::sabr::{SabrCalibrator, SabrParameters, SabrSmile};
use finstack_quant_models::volatility::svi::{SviParams, calibrate_svi};
use finstack_quant_models::volatility::variance_replication::carr_madan_forward_variance;
use finstack_quant_models::volatility::{
    delta_to_strike, get_fx_delta_pillar_vols, get_fx_delta_vol, get_surface_vol_clamped,
    materialize_fx_delta_surface,
};
use std::hint::black_box;

fn linspace(lo: f64, hi: f64, n: usize) -> Vec<f64> {
    (0..n)
        .map(|i| lo + (hi - lo) * i as f64 / (n - 1).max(1) as f64)
        .collect()
}

/// Arbitrage-free Gatheral & Jacquier (2014) SSVI analytic test surface
/// (`eta * (1 + |rho|) = 0.90 <= 2.0`).
struct Ssvi {
    sigma0: f64,
    rho: f64,
    eta: f64,
}

const SKEWED_SSVI: Ssvi = Ssvi {
    sigma0: 0.20,
    rho: -0.50,
    eta: 0.60,
};

impl Ssvi {
    fn total_variance(&self, k: f64, t: f64) -> (f64, f64, f64, f64) {
        let theta = self.sigma0 * self.sigma0 * t;
        let phi = self.eta / theta.sqrt();
        let root = ((phi * k + self.rho).powi(2) + 1.0 - self.rho * self.rho).sqrt();
        let w = 0.5 * theta * (1.0 + self.rho * phi * k + root);
        let dw_dk = 0.5 * theta * phi * (self.rho + (phi * k + self.rho) / root);
        let d2w_dk2 = 0.5 * theta * phi * phi * (1.0 - self.rho * self.rho) / root.powi(3);
        let dw_dtheta = 0.5 * (1.0 + self.rho * phi * k + root)
            - 0.25 * phi * k * (self.rho + (phi * k + self.rho) / root);
        (w, self.sigma0 * self.sigma0 * dw_dtheta, dw_dk, d2w_dk2)
    }

    fn implied_vol(&self, k: f64, t: f64) -> f64 {
        (self.total_variance(k, t).0 / t).sqrt()
    }

    fn local_vol(&self, k: f64, t: f64) -> f64 {
        let (w, dw_dt, dw_dk, d2w_dk2) = self.total_variance(k, t);
        let density = 1.0 - k / w * dw_dk
            + 0.25 * (-0.25 - 1.0 / w + k * k / (w * w)) * dw_dk * dw_dk
            + 0.5 * d2w_dk2;
        (dw_dt / density).sqrt()
    }

    fn surface(&self, expiries: &[f64], strikes: &[f64], forwards: &[f64]) -> VolSurface {
        let mut vols = Vec::with_capacity(expiries.len() * strikes.len());
        for (&t, &forward) in expiries.iter().zip(forwards) {
            for &strike in strikes {
                vols.push(self.implied_vol((strike / forward).ln(), t));
            }
        }
        VolSurface::from_grid(
            "SSVI",
            expiries,
            strikes,
            &vols,
            VolGridOpts {
                secondary_axis: VolSurfaceAxis::Strike,
                quote_type: VolQuoteType::BlackLognormal,
                interpolation_mode: VolInterpolationMode::Vol,
            },
            None,
        )
        .expect("arbitrage-free SSVI surface")
    }
}

fn ssvi_10x25_fixture() -> (Vec<f64>, Vec<f64>, Vec<f64>, VolSurface) {
    let expiries = vec![0.25, 0.5, 0.75, 1.0, 1.5, 2.0, 3.0, 4.0, 5.0, 7.0];
    let strikes = linspace(70.0, 130.0, 25);
    let spot = 100.0_f64;
    let carry = 0.03_f64;
    let forwards: Vec<f64> = expiries.iter().map(|&t| spot * (carry * t).exp()).collect();
    let surface = SKEWED_SSVI.surface(&expiries, &strikes, &forwards);
    (expiries, strikes, forwards, surface)
}

fn build_fx_delta_fixture() -> (FxDeltaVolSurface, Vec<f64>, Vec<f64>) {
    let pair = CurrencyPair::new(Currency::EUR, Currency::USD).expect("EUR/USD pair");
    let expiries = vec![1.0 / 12.0, 0.25, 0.5, 1.0, 2.0, 3.0, 5.0, 7.0];
    let atm_vols = [0.085, 0.090, 0.095, 0.100, 0.105, 0.108, 0.110, 0.112];
    let rr_25d = [0.008, 0.009, 0.010, 0.011, 0.012, 0.013, 0.014, 0.015];
    let bf_25d = [
        0.0020, 0.0022, 0.0025, 0.0028, 0.0031, 0.0034, 0.0037, 0.0040,
    ];
    let rr_10d = [0.015, 0.017, 0.019, 0.021, 0.023, 0.025, 0.026, 0.028];
    let bf_10d = [
        0.0040, 0.0045, 0.0050, 0.0056, 0.0062, 0.0068, 0.0074, 0.0080,
    ];
    let surface = FxDeltaVolSurface::from_params(
        finstack_quant_core::market_data::surfaces::FxDeltaVolSurfaceParams {
            id: "EURUSD-DELTA".into(),
            pair,
            expiries: expiries.to_vec(),
            atm_vols: atm_vols.to_vec(),
            rr_25d: rr_25d.to_vec(),
            bf_25d: bf_25d.to_vec(),
            rr_10d: Some(rr_10d.to_vec()),
            bf_10d: Some(bf_10d.to_vec()),
            expiry_clock: None,
        },
    )
    .expect("valid FX delta vol surface");
    let delivery_forwards: Vec<f64> = expiries
        .iter()
        .map(|&t| 1.10 * ((0.03_f64 - 0.01_f64) * t).exp())
        .collect();
    (surface, expiries, delivery_forwards)
}

fn bench_sabr_smile_eval(c: &mut Criterion) {
    let mut group = c.benchmark_group("sabr_smile_eval");

    for &n in &[16_usize, 64, 256] {
        group.throughput(Throughput::Elements(n as u64));
        group.bench_with_input(BenchmarkId::from_parameter(n), &n, |b, &n| {
            let params = SabrParameters::new(0.035, 0.5, 0.40, -0.25).expect("valid SABR");
            let forward = 0.04_f64;
            let expiry = 2.0_f64;
            let smile = SabrSmile::new(params, forward, expiry, VolQuoteType::BlackLognormal);
            let strikes = linspace(0.015, 0.075, n);

            let vols = smile.generate_smile(&strikes).expect("SABR smile");
            let repeat = smile.generate_smile(&strikes).expect("SABR smile repeat");
            assert_eq!(vols.len(), n);
            assert!(vols.iter().all(|&v| v.is_finite() && v > 0.05 && v < 2.0));
            assert!(vols[0] > vols[n - 1], "negative SABR skew expected");

            let f_beta = forward.powf(0.5);
            let expected_atm = 0.035 / f_beta
                * (1.0
                    + expiry
                        * (0.25 / 24.0 * 0.035_f64.powi(2) / (f_beta * f_beta)
                            + 0.25 * (-0.25) * 0.5 * 0.40 * 0.035 / f_beta
                            + (2.0 - 3.0 * 0.25_f64.powi(2)) / 24.0 * 0.40_f64.powi(2)));
            let atm = smile.atm_vol().expect("SABR ATM vol");
            assert!(
                (atm - expected_atm).abs() < 1e-13,
                "SABR ATM mismatch: {atm} vs {expected_atm}"
            );
            assert!(
                vols.iter()
                    .map(|v| v.to_bits())
                    .eq(repeat.iter().map(|v| v.to_bits()))
            );

            b.iter(|| {
                black_box(
                    smile
                        .generate_smile(black_box(&strikes))
                        .expect("bench: SABR"),
                )
            });
        });
    }

    group.finish();
}

fn bench_sabr_calibration(c: &mut Criterion) {
    let mut group = c.benchmark_group("sabr_calibration");

    for &(label, n) in &[("7_strikes", 7_usize), ("15_strikes", 15_usize)] {
        group.throughput(Throughput::Elements(n as u64));
        group.bench_with_input(BenchmarkId::from_parameter(label), &n, |b, &n| {
            let true_params = SabrParameters::new(0.035, 0.5, 0.40, -0.25).expect("valid SABR");
            let forward = 0.04_f64;
            let expiry = 2.0_f64;
            let beta = 0.5_f64;
            let strikes = linspace(0.020, 0.065, n);
            let market_vols = SabrSmile::new(
                true_params.clone(),
                forward,
                expiry,
                VolQuoteType::BlackLognormal,
            )
            .generate_smile(&strikes)
            .expect("synthetic SABR smile");
            let calibrator = SabrCalibrator::new();

            let out1 = calibrator
                .calibrate(
                    forward,
                    &strikes,
                    &market_vols,
                    expiry,
                    beta,
                    VolQuoteType::BlackLognormal,
                )
                .expect("SABR calibration");
            let out2 = calibrator
                .calibrate(
                    forward,
                    &strikes,
                    &market_vols,
                    expiry,
                    beta,
                    VolQuoteType::BlackLognormal,
                )
                .expect("SABR calibration repeat");
            out1.parameters.validate().expect("valid calibrated SABR");
            assert!(
                out1.max_relative_quote_error.is_finite() && out1.max_relative_quote_error < 1e-4
            );
            let rmse = (out1.quote_errors.iter().map(|e| e * e).sum::<f64>() / n as f64).sqrt();
            assert!(rmse < 1e-5, "SABR calibration RMSE too large: {rmse:e}");
            assert!((out1.parameters.alpha - true_params.alpha).abs() < 5e-3);
            assert!((out1.parameters.nu - true_params.nu).abs() < 5e-3);
            assert!((out1.parameters.rho - true_params.rho).abs() < 5e-3);
            assert_eq!(
                out1.parameters.alpha.to_bits(),
                out2.parameters.alpha.to_bits()
            );
            assert_eq!(out1.parameters.nu.to_bits(), out2.parameters.nu.to_bits());
            assert_eq!(out1.parameters.rho.to_bits(), out2.parameters.rho.to_bits());
            assert_eq!(
                out1.max_relative_quote_error.to_bits(),
                out2.max_relative_quote_error.to_bits()
            );

            b.iter(|| {
                black_box(
                    calibrator
                        .calibrate(
                            black_box(forward),
                            black_box(&strikes),
                            black_box(&market_vols),
                            black_box(expiry),
                            black_box(beta),
                            VolQuoteType::BlackLognormal,
                        )
                        .expect("bench: SABR calibration"),
                )
            });
        });
    }

    group.finish();
}

fn bench_svi_calibration(c: &mut Criterion) {
    let mut group = c.benchmark_group("svi_calibration");

    for &(label, n) in &[("11_strikes", 11_usize), ("25_strikes", 25_usize)] {
        group.throughput(Throughput::Elements(n as u64));
        group.bench_with_input(BenchmarkId::from_parameter(label), &n, |b, &n| {
            let true_svi = SviParams::new(0.02, 0.15, -0.30, 0.02, 0.25).expect("valid SVI");
            let forward = 100.0_f64;
            let expiry = 1.0_f64;
            let strikes = linspace(70.0, 130.0, n);
            let vols: Vec<f64> = strikes
                .iter()
                .map(|&k| {
                    true_svi
                        .implied_vol((k / forward).ln(), expiry)
                        .expect("svi vol")
                })
                .collect();

            let fit1 =
                calibrate_svi(&strikes, &vols, forward, expiry, 1e-3).expect("SVI calibration");
            let fit2 = calibrate_svi(&strikes, &vols, forward, expiry, 1e-3)
                .expect("SVI calibration repeat");
            fit1.validate().expect("valid calibrated SVI");
            assert!((0..=200).all(|i| fit1.durrleman_g(-1.5 + 0.015 * f64::from(i)) >= -1e-10));
            assert!(fit1.durrleman_g(0.0) > 0.0);
            for (&k, &target) in strikes.iter().zip(&vols) {
                let got = fit1
                    .implied_vol((k / forward).ln(), expiry)
                    .expect("fitted vol");
                assert!(
                    (got - target).abs() < 1e-5,
                    "SVI fit error at K={k}: {got} vs {target}"
                );
            }
            assert_eq!(fit1.a().to_bits(), fit2.a().to_bits());
            assert_eq!(fit1.b().to_bits(), fit2.b().to_bits());
            assert_eq!(fit1.rho().to_bits(), fit2.rho().to_bits());
            assert_eq!(fit1.m().to_bits(), fit2.m().to_bits());
            assert_eq!(fit1.sigma().to_bits(), fit2.sigma().to_bits());

            b.iter(|| {
                black_box(
                    calibrate_svi(
                        black_box(&strikes),
                        black_box(&vols),
                        black_box(forward),
                        black_box(expiry),
                        1e-3,
                    )
                    .expect("bench: SVI calibration"),
                )
            });
        });
    }

    group.finish();
}

fn bench_implied_vol_batch(c: &mut Criterion) {
    let mut group = c.benchmark_group("implied_vol_batch");
    let controls = IvControls::new(5.0, 1e-15, 150, 0.0, 1e-8).expect("controls");
    group.throughput(Throughput::Elements(64));

    group.bench_function("black_64", |b| {
        let forward = 100.0_f64;
        let t = 1.0_f64;
        let strikes = linspace(70.0, 130.0, 64);
        let inputs: Vec<(f64, f64, bool, f64)> = strikes
            .into_iter()
            .enumerate()
            .map(|(i, k)| {
                let m = k / forward - 1.0;
                let sigma = 0.18 + 0.25 * m * m - 0.08 * m;
                let is_call = i % 2 == 0;
                let price = if is_call {
                    black76_price(
                        forward,
                        k,
                        sigma,
                        t,
                        finstack_quant_models::types::OptionType::Call,
                    )
                    .expect("valid option inputs")
                } else {
                    black76_price(
                        forward,
                        k,
                        sigma,
                        t,
                        finstack_quant_models::types::OptionType::Put,
                    )
                    .expect("valid option inputs")
                };
                (price, k, is_call, sigma)
            })
            .collect();

        let solve_batch = |items: &[(f64, f64, bool, f64)]| -> Vec<f64> {
            items
                .iter()
                .map(|&(price, k, is_call, _)| {
                    implied_vol(
                        &OptionModel::Black76 {
                            forward,
                            strike: k,
                            expiry: t,
                            is_call,
                        },
                        price,
                        &controls,
                    )
                    .expect("Black IV")
                })
                .collect()
        };

        let out1 = solve_batch(&inputs);
        let out2 = solve_batch(&inputs);
        for (&got, &(price, k, is_call, true_sigma)) in out1.iter().zip(&inputs) {
            assert!(got.is_finite() && (got - true_sigma).abs() < 1e-11);
            let repriced = if is_call {
                black76_price(
                    forward,
                    k,
                    got,
                    t,
                    finstack_quant_models::types::OptionType::Call,
                )
                .expect("valid option inputs")
            } else {
                black76_price(
                    forward,
                    k,
                    got,
                    t,
                    finstack_quant_models::types::OptionType::Put,
                )
                .expect("valid option inputs")
            };
            assert!((repriced - price).abs() < 1e-11);
        }
        assert!(
            out1.iter()
                .map(|v| v.to_bits())
                .eq(out2.iter().map(|v| v.to_bits()))
        );

        b.iter(|| black_box(solve_batch(black_box(&inputs))));
    });

    group.bench_function("bachelier_64", |b| {
        let forward = 0.025_f64;
        let t = 2.0_f64;
        let strikes = linspace(-0.01, 0.06, 64);
        let inputs: Vec<(f64, f64, bool, f64)> = strikes
            .into_iter()
            .enumerate()
            .map(|(i, k)| {
                let sigma_n = 0.006 + 0.002 * ((i % 5) as f64 / 4.0);
                let is_call = i % 2 == 0;
                let price = if is_call {
                    bachelier_price(
                        forward,
                        k,
                        sigma_n,
                        t,
                        finstack_quant_models::types::OptionType::Call,
                    )
                    .expect("valid option inputs")
                } else {
                    bachelier_price(
                        forward,
                        k,
                        sigma_n,
                        t,
                        finstack_quant_models::types::OptionType::Put,
                    )
                    .expect("valid option inputs")
                };
                (price, k, is_call, sigma_n)
            })
            .collect();

        let solve_batch = |items: &[(f64, f64, bool, f64)]| -> Vec<f64> {
            items
                .iter()
                .map(|&(price, k, is_call, _)| {
                    implied_vol(
                        &OptionModel::Bachelier {
                            forward,
                            strike: k,
                            expiry: t,
                            is_call,
                        },
                        price,
                        &controls,
                    )
                    .expect("Bachelier IV")
                })
                .collect()
        };

        let out1 = solve_batch(&inputs);
        let out2 = solve_batch(&inputs);
        for (&got, &(price, k, is_call, true_sigma)) in out1.iter().zip(&inputs) {
            assert!(got.is_finite() && (got - true_sigma).abs() < 1e-11);
            let repriced = if is_call {
                bachelier_price(
                    forward,
                    k,
                    got,
                    t,
                    finstack_quant_models::types::OptionType::Call,
                )
                .expect("valid option inputs")
            } else {
                bachelier_price(
                    forward,
                    k,
                    got,
                    t,
                    finstack_quant_models::types::OptionType::Put,
                )
                .expect("valid option inputs")
            };
            assert!((repriced - price).abs() < 1e-11);
        }
        assert!(
            out1.iter()
                .map(|v| v.to_bits())
                .eq(out2.iter().map(|v| v.to_bits()))
        );

        b.iter(|| black_box(solve_batch(black_box(&inputs))));
    });

    group.finish();
}

fn bench_local_vol_extract(c: &mut Criterion) {
    let mut group = c.benchmark_group("local_vol_extract");
    group.throughput(Throughput::Elements(250));

    group.bench_function("10x25", |b| {
        let (expiries, strikes, forwards, surface) = ssvi_10x25_fixture();

        let lv1 = LocalVolSurface::from_implied_vol(
            &surface,
            &forwards,
            finstack_quant_models::volatility::local_vol::ImpliedWingPolicy::Flat,
        )
        .expect("local vol extract");
        let lv2 = LocalVolSurface::from_implied_vol(
            &surface,
            &forwards,
            finstack_quant_models::volatility::local_vol::ImpliedWingPolicy::Flat,
        )
        .expect("local vol extract repeat");
        assert_eq!(lv1.grid_shape(), (10, 25));
        assert_eq!(lv1.kind(), LocalVolGridKind::Pointwise);
        assert!(lv1.local_vols().iter().all(|&v| v.is_finite() && v > 0.0));
        for ei in 1..9 {
            let t = expiries[ei];
            let f = forwards[ei];
            for &k in &strikes[2..23] {
                let expected = SKEWED_SSVI.local_vol((k / f).ln(), t);
                let got = lv1.value(t, k);
                assert!(
                    (got - expected).abs() < 5e-3,
                    "Dupire local vol mismatch at (t={t}, K={k}): {got} vs {expected}"
                );
            }
        }
        assert!(lv1.value(1.0, 85.0) > lv1.value(1.0, 115.0));
        assert!(
            lv1.local_vols()
                .iter()
                .map(|v| v.to_bits())
                .eq(lv2.local_vols().iter().map(|v| v.to_bits()))
        );

        b.iter(|| {
            black_box(
                LocalVolSurface::from_implied_vol(
                    black_box(&surface),
                    black_box(&forwards),
                    finstack_quant_models::volatility::local_vol::ImpliedWingPolicy::Flat,
                )
                .expect("bench: local vol extract"),
            )
        });
    });

    group.finish();
}

fn bench_local_vol_calibration(c: &mut Criterion) {
    let mut group = c.benchmark_group("local_vol_calibration");
    group.sample_size(20);
    group.throughput(Throughput::Elements(10));

    group.bench_function("2x5", |b| {
        let expiries = [0.5_f64, 1.0_f64];
        let strikes = [85.0_f64, 92.5, 100.0, 107.5, 115.0];
        let spot = 100.0_f64;
        let rate = 0.05_f64;
        let div = 0.02_f64;
        let carry = rate - div;
        let forwards: Vec<f64> = expiries.iter().map(|&t| spot * (carry * t).exp()).collect();
        let dfs: Vec<f64> = expiries.iter().map(|&t| (-rate * t).exp()).collect();
        let surface = SKEWED_SSVI.surface(&expiries, &strikes, &forwards);
        let premium_tol = 0.03_f64;

        let lv1 = LocalVolSurface::calibrate(&surface, spot, &forwards, &dfs, premium_tol)
            .expect("local vol calibration");
        let lv2 = LocalVolSurface::calibrate(&surface, spot, &forwards, &dfs, premium_tol)
            .expect("local vol calibration repeat");
        assert_eq!(lv1.grid_shape(), (2, 5));
        assert_eq!(lv1.kind(), LocalVolGridKind::Calibrated);
        assert!(
            lv1.local_vols()
                .iter()
                .all(|&v| v.is_finite() && v > 0.05 && v < 1.0)
        );
        assert!(lv1.value(0.25, 92.5) > lv1.value(0.25, 107.5));
        for &t_mid in &[0.25_f64, 0.75_f64] {
            let f_mid = spot * (carry * t_mid).exp();
            for &k in &strikes[1..4] {
                let expected = SKEWED_SSVI.local_vol((k / f_mid).ln(), t_mid);
                let got = lv1.value(t_mid, k);
                assert!(
                    (got - expected).abs() < 0.03,
                    "calibrated local vol mismatch at (t={t_mid}, K={k}): {got} vs {expected}"
                );
            }
        }
        assert!(
            lv1.local_vols()
                .iter()
                .map(|v| v.to_bits())
                .eq(lv2.local_vols().iter().map(|v| v.to_bits()))
        );

        b.iter(|| {
            black_box(
                LocalVolSurface::calibrate(
                    black_box(&surface),
                    black_box(spot),
                    black_box(&forwards),
                    black_box(&dfs),
                    black_box(premium_tol),
                )
                .expect("bench: local vol calibration"),
            )
        });
    });

    group.finish();
}

fn bench_rough_heston_fourier(c: &mut Criterion) {
    let mut group = c.benchmark_group("rough_heston_fourier");
    group.sample_size(10);
    group.throughput(Throughput::Elements(1));

    group.bench_function("atm_1y", |b| {
        let params =
            RoughHestonFourierParams::new(0.04, 2.0, 0.04, 0.3, -0.7, 0.1).expect("rough Heston");
        let contract = OptionContractParams {
            spot: 1.0,
            strike: 1.0,
            rate: 0.0,
            dividend_yield: 0.0,
            time_to_expiry: 1.0,
            option_type: OptionType::Call,
        };
        let controls = RoughHestonControls::new(5e-4, 5e-3).expect("valid controls");

        let p1 = params
            .price_european(&contract, &controls)
            .expect("rough Heston call");
        let p2 = params
            .price_european(&contract, &controls)
            .expect("rough Heston call repeat");
        assert!(p1.is_finite() && p1 > 0.0 && p1 < 1.0);
        assert!(
            (p1 - 0.075_750_688_498).abs() < 5e-4,
            "rough Heston Fourier disagrees with reference: {p1}"
        );
        assert_eq!(p1.to_bits(), p2.to_bits());

        b.iter(|| {
            black_box(
                params
                    .price_european(black_box(&contract), black_box(&controls))
                    .expect("bench: rough Heston Fourier"),
            )
        });
    });

    group.finish();
}

fn bench_vol_surface_arbitrage(c: &mut Criterion) {
    let mut group = c.benchmark_group("vol_surface_arbitrage");
    group.throughput(Throughput::Elements(250));

    group.bench_function("10x25", |b| {
        let expiries = vec![0.25, 0.5, 0.75, 1.0, 1.5, 2.0, 3.0, 4.0, 5.0, 7.0];
        let strikes = linspace(70.0, 130.0, 25);
        let forwards = vec![100.0_f64; expiries.len()];
        let surface = SKEWED_SSVI.surface(&expiries, &strikes, &forwards);
        let config = ArbitrageCheckConfig {
            price_abs_tol: Some(1e-8),
            total_variance_abs_tol: Some(1e-10),
            check_local_vol_density: true,
            forward_prices: Some(forwards),
            ..Default::default()
        };

        let r1 = check_surface(&surface, &config).expect("arbitrage check");
        let r2 = check_surface(&surface, &config).expect("arbitrage check repeat");
        assert_eq!(r1.status, ArbitrageStatus::Passed);
        assert!(r1.violations.is_empty());
        assert!(
            !r1.coverage.is_empty()
                && r1
                    .coverage
                    .iter()
                    .all(|cov| cov.status == ArbitrageStatus::Passed && cov.evaluated > 0)
        );
        assert_eq!(r1.status, r2.status);
        assert_eq!(r1.violations.len(), r2.violations.len());
        assert_eq!(r1.coverage.len(), r2.coverage.len());
        for (c1, c2) in r1.coverage.iter().zip(&r2.coverage) {
            assert_eq!(
                (&c1.check, c1.evaluated, c1.required, c1.breaches, c1.status),
                (&c2.check, c2.evaluated, c2.required, c2.breaches, c2.status)
            );
        }

        b.iter(|| {
            black_box(
                check_surface(black_box(&surface), black_box(&config))
                    .expect("bench: arbitrage check"),
            )
        });
    });

    group.finish();
}

fn bench_fx_delta_surface(c: &mut Criterion) {
    let mut group = c.benchmark_group("fx_delta_surface");

    group.throughput(Throughput::Elements(8 * 5));
    group.bench_function("materialize_8x5", |b| {
        let (delta_surface, expiries, delivery_forwards) = build_fx_delta_fixture();

        let mat1 = materialize_fx_delta_surface(
            &delta_surface,
            &delivery_forwards,
            VolInterpolationMode::Vol,
        )
        .expect("materialize FX delta surface");
        let mat2 = materialize_fx_delta_surface(
            &delta_surface,
            &delivery_forwards,
            VolInterpolationMode::Vol,
        )
        .expect("materialize FX delta surface repeat");
        assert_eq!(mat1.expiries(), expiries.as_slice());
        assert!(mat1.secondary_values().len() >= 5);

        // Verify 1Y pillar strikes match pillar vols [atm, sp25, sc25, sp10, sc10].
        let pillar_vols =
            get_fx_delta_pillar_vols(&delta_surface, 3).expect("1Y FX delta pillar vols");
        let t_1y = expiries[3];
        let fwd_1y = delivery_forwards[3];
        let k_25p =
            delta_to_strike(false, 0.25, fwd_1y, pillar_vols[1], t_1y).expect("25D put strike");
        let k_25c =
            delta_to_strike(true, 0.25, fwd_1y, pillar_vols[2], t_1y).expect("25D call strike");
        let k_10p =
            delta_to_strike(false, 0.10, fwd_1y, pillar_vols[3], t_1y).expect("10D put strike");
        let k_10c =
            delta_to_strike(true, 0.10, fwd_1y, pillar_vols[4], t_1y).expect("10D call strike");
        assert!(
            (get_surface_vol_clamped(&mat1, t_1y, k_25p).expect("valid volatility lookup")
                - pillar_vols[1])
                .abs()
                < 1e-12
        );
        assert!(
            (get_surface_vol_clamped(&mat1, t_1y, k_25c).expect("valid volatility lookup")
                - pillar_vols[2])
                .abs()
                < 1e-12
        );
        assert!(
            (get_surface_vol_clamped(&mat1, t_1y, k_10p).expect("valid volatility lookup")
                - pillar_vols[3])
                .abs()
                < 1e-12
        );
        assert!(
            (get_surface_vol_clamped(&mat1, t_1y, k_10c).expect("valid volatility lookup")
                - pillar_vols[4])
                .abs()
                < 1e-12
        );
        for &t in &expiries {
            for &k in mat1.secondary_values() {
                assert_eq!(
                    get_surface_vol_clamped(&mat1, t, k)
                        .expect("valid volatility lookup")
                        .to_bits(),
                    get_surface_vol_clamped(&mat2, t, k)
                        .expect("valid volatility lookup")
                        .to_bits()
                );
            }
        }

        b.iter(|| {
            black_box(
                materialize_fx_delta_surface(
                    black_box(&delta_surface),
                    black_box(&delivery_forwards),
                    VolInterpolationMode::Vol,
                )
                .expect("bench: materialize FX delta surface"),
            )
        });
    });

    group.throughput(Throughput::Elements(64));
    group.bench_function("eval_batch_64", |b| {
        let (delta_surface, expiries, delivery_forwards) = build_fx_delta_fixture();
        let queries: Vec<(f64, f64, f64)> = (0..64)
            .map(|i| {
                let t = 0.15 + 6.35 * (i % 8) as f64 / 7.0;
                let f = 1.10 * ((0.03_f64 - 0.01_f64) * t).exp();
                let k = 0.95 + 0.35 * (i / 8) as f64 / 7.0;
                (t, k, f)
            })
            .collect();

        let eval_batch = |qs: &[(f64, f64, f64)]| -> Vec<f64> {
            qs.iter()
                .map(|&(t, k, f)| get_fx_delta_vol(&delta_surface, t, k, f).expect("FX delta vol"))
                .collect()
        };

        let out1 = eval_batch(&queries);
        let out2 = eval_batch(&queries);
        assert_eq!(out1.len(), 64);
        assert!(out1.iter().all(|&v| v.is_finite() && v > 0.05 && v < 0.30));
        // Verify exact 1Y pillar vol recovery [atm, sp25, sc25, sp10, sc10] at pillar strikes.
        let pillar_vols =
            get_fx_delta_pillar_vols(&delta_surface, 3).expect("1Y FX delta pillar vols");
        let t_1y = expiries[3];
        let fwd_1y = delivery_forwards[3];
        let k_25p =
            delta_to_strike(false, 0.25, fwd_1y, pillar_vols[1], t_1y).expect("25D put strike");
        let k_25c =
            delta_to_strike(true, 0.25, fwd_1y, pillar_vols[2], t_1y).expect("25D call strike");
        let k_10p =
            delta_to_strike(false, 0.10, fwd_1y, pillar_vols[3], t_1y).expect("10D put strike");
        let k_10c =
            delta_to_strike(true, 0.10, fwd_1y, pillar_vols[4], t_1y).expect("10D call strike");
        assert!(
            (get_fx_delta_vol(&delta_surface, t_1y, k_25p, fwd_1y).expect("25D put vol")
                - pillar_vols[1])
                .abs()
                < 1e-12
        );
        assert!(
            (get_fx_delta_vol(&delta_surface, t_1y, k_25c, fwd_1y).expect("25D call vol")
                - pillar_vols[2])
                .abs()
                < 1e-12
        );
        assert!(
            (get_fx_delta_vol(&delta_surface, t_1y, k_10p, fwd_1y).expect("10D put vol")
                - pillar_vols[3])
                .abs()
                < 1e-12
        );
        assert!(
            (get_fx_delta_vol(&delta_surface, t_1y, k_10c, fwd_1y).expect("10D call vol")
                - pillar_vols[4])
                .abs()
                < 1e-12
        );
        assert!(
            out1.iter()
                .map(|v| v.to_bits())
                .eq(out2.iter().map(|v| v.to_bits()))
        );

        b.iter(|| black_box(eval_batch(black_box(&queries))));
    });

    group.finish();
}

fn bench_variance_replication(c: &mut Criterion) {
    let mut group = c.benchmark_group("variance_replication");

    for &(label, n) in &[("64_strikes", 64_usize), ("256_strikes", 256_usize)] {
        group.throughput(Throughput::Elements(n as u64));
        group.bench_with_input(BenchmarkId::from_parameter(label), &n, |b, &n| {
            let spot = 100.0_f64;
            let r = 0.03_f64;
            let q = 0.0_f64;
            let t = 1.0_f64;
            let forward = spot * (r * t).exp();
            let strikes = linspace(40.0, 220.0, n);
            let svi = SviParams::new(0.02, 0.15, -0.30, 0.02, 0.25).expect("valid SVI");
            let bs_fn = |k: f64, v: f64, opt: OptionType| {
                bs_price(&finstack_quant_models::types::OptionMarketParams {
                    spot,
                    strike: k,
                    rate: r,
                    dividend_yield: q,
                    volatility: v,
                    time_to_expiry: t,
                    option_type: opt,
                })
            };

            // Flat-vol analytical control: forward variance == sigma^2 == 0.04.
            let flat_var =
                carr_madan_forward_variance(&strikes, forward, r, t, |_, _| Ok(0.20), bs_fn)
                    .expect("flat Carr-Madan variance");
            assert!(
                (flat_var - 0.04).abs() < 1e-3,
                "flat variance replication mismatch: {flat_var} vs 0.04"
            );

            let svi_vol = |expiry: f64, k: f64| svi.implied_vol((k / forward).ln(), expiry);
            let var1 = carr_madan_forward_variance(&strikes, forward, r, t, svi_vol, bs_fn)
                .expect("SVI Carr-Madan variance");
            let var2 = carr_madan_forward_variance(&strikes, forward, r, t, svi_vol, bs_fn)
                .expect("SVI Carr-Madan repeat");
            assert!(var1.is_finite() && var1 > svi.total_variance(0.0) * 0.5);
            assert_eq!(var1.to_bits(), var2.to_bits());

            b.iter(|| {
                black_box(
                    carr_madan_forward_variance(
                        black_box(&strikes),
                        black_box(forward),
                        black_box(r),
                        black_box(t),
                        svi_vol,
                        bs_fn,
                    )
                    .expect("bench: Carr-Madan variance"),
                )
            });
        });
    }

    group.finish();
}

criterion_group!(
    benches,
    bench_sabr_smile_eval,
    bench_sabr_calibration,
    bench_svi_calibration,
    bench_implied_vol_batch,
    bench_local_vol_extract,
    bench_local_vol_calibration,
    bench_rough_heston_fourier,
    bench_vol_surface_arbitrage,
    bench_fx_delta_surface,
    bench_variance_replication
);
criterion_main!(benches);
