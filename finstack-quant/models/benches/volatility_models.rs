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
//! Each selected case builds its skewed quotes before timing. Surfaces follow a
//! Gatheral-Jacquier SSVI with 20% at-the-money volatility.

use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::surfaces::{
    FxDeltaVolSurface, VolGridOpts, VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::money::fx::CurrencyPair;
use finstack_quant_models::closed_form::{IvControls, OptionModel, implied_vol};
use finstack_quant_models::closed_form::{bachelier_price, black76_price};
use finstack_quant_models::types::{OptionContractParams, OptionType};
use finstack_quant_models::volatility::arbitrage::{ArbitrageCheckConfig, check_surface};
use finstack_quant_models::volatility::local_vol::{
    ImpliedWingPolicy, LocalVolGridKind, LocalVolSurface,
};
use finstack_quant_models::volatility::rough_heston::{
    RoughHestonControls, RoughHestonFourierParams,
};
use finstack_quant_models::volatility::sabr::{
    SabrCalibrationRequest, SabrFitControls, SabrFitMode,
};
use finstack_quant_models::volatility::sabr::{SabrCalibrator, SabrParameters, SabrSmile};
use finstack_quant_models::volatility::svi::{SviParams, calibrate_svi};
use finstack_quant_models::volatility::variance_replication::carr_madan_forward_variance;
use finstack_quant_models::volatility::{get_fx_delta_vol, materialize_fx_delta_surface};
use std::hint::black_box;

fn linspace(lo: f64, hi: f64, n: usize) -> Vec<f64> {
    (0..n)
        .map(|i| lo + (hi - lo) * i as f64 / (n - 1).max(1) as f64)
        .collect()
}

/// Expiry and strike axes from a sparse to a dense listed chain.
const SURFACE_GRIDS: [(&str, &[f64], usize); 3] = [
    ("5x10", &[0.25, 0.5, 1.0, 2.0, 5.0], 10),
    (
        "10x25",
        &[0.25, 0.5, 0.75, 1.0, 1.5, 2.0, 3.0, 4.0, 5.0, 7.0],
        25,
    ),
    (
        "12x50",
        &[
            0.25, 0.5, 0.75, 1.0, 1.25, 1.5, 2.0, 3.0, 4.0, 5.0, 7.0, 10.0,
        ],
        50,
    ),
];

/// Forwards of a 100 spot growing at `carry` per year.
fn forwards(expiries: &[f64], carry: f64) -> Vec<f64> {
    expiries.iter().map(|t| 100.0 * (carry * t).exp()).collect()
}

/// Arbitrage-free SSVI vols with 20% at-the-money volatility, correlation -0.5
/// and square-root skew 0.6.
fn ssvi(expiries: &[f64], strikes: &[f64], forwards: &[f64]) -> VolSurface {
    let mut vols = Vec::with_capacity(expiries.len() * strikes.len());
    for (t, forward) in expiries.iter().zip(forwards) {
        let atm_variance = 0.04 * t;
        let phi = 0.6 / atm_variance.sqrt();
        for strike in strikes {
            let x = phi * (strike / forward).ln();
            let variance = 0.5 * atm_variance * (1.0 - 0.5 * x + ((x - 0.5).powi(2) + 0.75).sqrt());
            vols.push((variance / t).sqrt());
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
    .expect("SSVI surface")
}

fn sabr_smile() -> SabrSmile {
    let params = SabrParameters::new(0.035, 0.5, 0.40, -0.25).expect("valid SABR");
    SabrSmile::new(params, 0.04, 2.0, VolQuoteType::BlackLognormal)
}

fn svi_smile() -> SviParams {
    SviParams::new(0.02, 0.15, -0.30, 0.02, 0.25).expect("valid SVI")
}

/// EUR/USD outright forward for a 1.10 spot and 2% carry.
fn eurusd_forward(t: f64) -> f64 {
    1.10 * (0.02 * t).exp()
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
    let delivery_forwards = expiries.iter().map(|&t| eurusd_forward(t)).collect();
    (surface, expiries, delivery_forwards)
}

fn bench_sabr_smile_eval(c: &mut Criterion) {
    let mut group = c.benchmark_group("sabr_smile_eval");

    for &n in &[10_usize, 25, 50] {
        group.throughput(Throughput::Elements(n as u64));
        group.bench_with_input(BenchmarkId::from_parameter(n), &n, |b, &n| {
            let smile = sabr_smile();
            let strikes = linspace(0.015, 0.075, n);

            let vols = smile.generate_smile(&strikes).expect("SABR smile");
            assert_eq!(vols.len(), n);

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

    for &(label, n) in &[
        ("7_strikes_model_quotes", 7_usize),
        ("15_strikes_model_quotes", 15),
    ] {
        group.throughput(Throughput::Elements(n as u64));
        group.bench_with_input(BenchmarkId::from_parameter(label), &n, |b, &n| {
            let forward = 0.04_f64;
            let expiry = 2.0_f64;
            let beta = 0.5_f64;
            let strikes = linspace(0.020, 0.065, n);
            let market_vols = sabr_smile().generate_smile(&strikes).expect("SABR quotes");
            let calibrator = SabrCalibrator::new();

            let fit = calibrator
                .calibrate(
                    forward,
                    strikes: strikes.to_vec(),
                    market_vols: market_vols.to_vec(),
                    time_to_expiry: expiry,
                    beta,
                    convention: finstack_quant_models::volatility::VolatilityConvention::Lognormal,
                    shift: None,
                    mode: SabrFitMode::Free,
                    max_abs_quote_error: 1e-4,
                    companion_quotes: vec![],
                })
                .expect("SABR calibration");
            assert_eq!(fit.quote_errors.len(), n);

            b.iter(|| {
                black_box(
                    calibrator
                        .calibrate(&SabrCalibrationRequest {
                            forward: black_box(forward),
                            strikes: black_box(&strikes).to_vec(),
                            market_vols: black_box(&market_vols).to_vec(),
                            time_to_expiry: black_box(expiry),
                            beta: black_box(beta),
                            convention:
                                finstack_quant_models::volatility::VolatilityConvention::Lognormal,
                            shift: None,
                            mode: SabrFitMode::Free,
                            max_abs_quote_error: 1e-4,
                            companion_quotes: vec![],
                        })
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
            let forward = 100.0_f64;
            let expiry = 1.0_f64;
            let strikes = linspace(70.0, 130.0, n);
            let smile = svi_smile();
            let vols: Vec<f64> = strikes
                .iter()
                .map(|k: &f64| {
                    smile
                        .implied_vol((k / forward).ln(), expiry)
                        .expect("SVI quote")
                })
                .collect();

            b.iter(|| {
                black_box(
                    calibrate_svi(
                        black_box(&strikes),
                        black_box(&vols),
                        black_box(forward),
                        black_box(expiry),
                        1e-3,
                        &fit_controls,
                    )
                    .expect("bench: SVI calibration"),
                )
            });
        });
    }

    group.finish();
}

/// Calls at even positions and puts at odd ones.
fn option_side(index: usize) -> (bool, OptionType) {
    if index.is_multiple_of(2) {
        (true, OptionType::Call)
    } else {
        (false, OptionType::Put)
    }
}

fn bench_implied_vol_batch(c: &mut Criterion) {
    let mut group = c.benchmark_group("implied_vol_batch");
    let controls = IvControls::new(5.0, 1e-15, 150, 0.0, 1e-8).expect("controls");
    group.throughput(Throughput::Elements(64));

    group.bench_function("black_64", |b| {
        let forward = 100.0_f64;
        let t = 1.0_f64;
        // Alternating calls and puts on a smile that falls from 22.7% at a strike
        // of 70 to 17.4% near 116.
        let inputs: Vec<(f64, f64, bool)> = linspace(70.0, 130.0, 64)
            .into_iter()
            .enumerate()
            .map(|(i, k)| {
                let x = k / forward - 1.0;
                let (is_call, option_type) = option_side(i);
                let vol = 0.18 - 0.08 * x + 0.25 * x * x;
                let price = black76_price(forward, k, vol, t, option_type).expect("Black quote");
                (price, k, is_call)
            })
            .collect();
        let solve_batch = |items: &[(f64, f64, bool)]| -> Vec<f64> {
            items
                .iter()
                .map(|&(price, k, is_call)| {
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

        b.iter(|| black_box(solve_batch(black_box(&inputs))));
    });

    group.bench_function("bachelier_64", |b| {
        let forward = 0.025_f64;
        let t = 2.0_f64;
        // Alternating calls and puts at normal vols of 60 to 80 bp.
        let inputs: Vec<(f64, f64, bool)> = linspace(-0.01, 0.06, 64)
            .into_iter()
            .enumerate()
            .map(|(i, k)| {
                let (is_call, option_type) = option_side(i);
                let vol = 0.006 + 0.0005 * (i % 5) as f64;
                let price =
                    bachelier_price(forward, k, vol, t, option_type).expect("Bachelier quote");
                (price, k, is_call)
            })
            .collect();
        let solve_batch = |items: &[(f64, f64, bool)]| -> Vec<f64> {
            items
                .iter()
                .map(|&(price, k, is_call)| {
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

        b.iter(|| black_box(solve_batch(black_box(&inputs))));
    });

    group.finish();
}

fn bench_local_vol_extract(c: &mut Criterion) {
    let mut group = c.benchmark_group("local_vol_extract");

    for (label, expiries, num_strikes) in SURFACE_GRIDS {
        group.throughput(Throughput::Elements((expiries.len() * num_strikes) as u64));
        group.bench_function(label, |b| {
            let strikes = linspace(70.0, 130.0, num_strikes);
            let forwards = forwards(expiries, 0.03);
            let surface = ssvi(expiries, &strikes, &forwards);

            let local_vols =
                LocalVolSurface::from_implied_vol(&surface, &forwards, ImpliedWingPolicy::Flat)
                    .expect("local vol extract");
            assert_eq!(local_vols.grid_shape(), (expiries.len(), num_strikes));
            assert_eq!(local_vols.kind(), LocalVolGridKind::Pointwise);

            b.iter(|| {
                black_box(
                    LocalVolSurface::from_implied_vol(
                        black_box(&surface),
                        black_box(&forwards),
                        ImpliedWingPolicy::Flat,
                    )
                    .expect("bench: local vol extract"),
                )
            });
        });
    }

    group.finish();
}

fn bench_local_vol_calibration(c: &mut Criterion) {
    let mut group = c.benchmark_group("local_vol_calibration");
    group.sample_size(20);

    let grids: [(&str, &[f64], usize); 3] = [
        ("2x5", &[0.5, 1.0], 5),
        ("3x5", &[0.25, 0.5, 1.0], 5),
        ("3x7", &[0.25, 0.5, 1.0], 7),
    ];
    for (label, expiries, num_strikes) in grids {
        group.throughput(Throughput::Elements((expiries.len() * num_strikes) as u64));
        group.bench_function(label, |b| {
            let strikes = linspace(85.0, 115.0, num_strikes);
            let spot = 100.0_f64;
            let forwards = forwards(expiries, 0.03);
            let dfs: Vec<f64> = expiries.iter().map(|t| (-0.05 * t).exp()).collect();
            let surface = ssvi(expiries, &strikes, &forwards);
            let premium_tol = 0.03_f64;

            let local_vols =
                LocalVolSurface::calibrate(&surface, spot, &forwards, &dfs, premium_tol)
                    .expect("local vol calibration");
            assert_eq!(local_vols.grid_shape(), (expiries.len(), num_strikes));
            assert_eq!(local_vols.kind(), LocalVolGridKind::Calibrated);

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
    }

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

    for (label, expiries, num_strikes) in SURFACE_GRIDS {
        group.throughput(Throughput::Elements((expiries.len() * num_strikes) as u64));
        group.bench_function(label, |b| {
            let strikes = linspace(70.0, 130.0, num_strikes);
            let forwards = forwards(expiries, 0.0);
            let surface = ssvi(expiries, &strikes, &forwards);
            let config = ArbitrageCheckConfig {
                price_abs_tol: Some(1e-8),
                total_variance_abs_tol: Some(1e-10),
                check_local_vol_density: true,
                forward_prices: Some(forwards),
                ..Default::default()
            };

            b.iter(|| {
                black_box(
                    check_surface(black_box(&surface), black_box(&config))
                        .expect("bench: arbitrage check"),
                )
            });
        });
    }

    group.finish();
}

fn bench_fx_delta_surface(c: &mut Criterion) {
    let mut group = c.benchmark_group("fx_delta_surface");

    group.throughput(Throughput::Elements(8 * 5));
    group.bench_function("materialize_8x5", |b| {
        let (delta_surface, expiries, delivery_forwards) = build_fx_delta_fixture();

        let surface = materialize_fx_delta_surface(
            &delta_surface,
            &delivery_forwards,
            VolInterpolationMode::Vol,
            "FX-STRIKES",
            1e-3,
        )
        .expect("materialize FX delta surface");
        assert_eq!(surface.expiries(), expiries.as_slice());
        assert!(surface.secondary_values().len() >= 5);

        b.iter(|| {
            black_box(
                materialize_fx_delta_surface(
                    black_box(&delta_surface),
                    black_box(&delivery_forwards),
                    VolInterpolationMode::Vol,
                    "FX-STRIKES",
                    1e-3,
                )
                .expect("bench: materialize FX delta surface"),
            )
        });
    });

    group.throughput(Throughput::Elements(64));
    group.bench_function("eval_batch_64", |b| {
        let (delta_surface, _, _) = build_fx_delta_fixture();
        // Eight strikes by eight expiries.
        let queries: Vec<(f64, f64, f64)> = linspace(0.95, 1.30, 8)
            .into_iter()
            .flat_map(|k| {
                linspace(0.15, 6.5, 8)
                    .into_iter()
                    .map(move |t| (t, k, eurusd_forward(t)))
            })
            .collect();
        let eval_batch = |qs: &[(f64, f64, f64)]| -> Vec<f64> {
            qs.iter()
                .map(|&(t, k, f)| {
                    get_fx_delta_vol(&delta_surface, t, k, f, VolBoundary::Flat, 1e-3)
                        .expect("FX delta vol")
                        .sigma
                })
                .collect()
        };

        assert_eq!(eval_batch(&queries).len(), 64);

        b.iter(|| black_box(eval_batch(black_box(&queries))));
    });

    group.finish();
}

fn bench_variance_replication(c: &mut Criterion) {
    let mut group = c.benchmark_group("variance_replication");

    for &(label, n) in &[("64_strikes", 64_usize), ("256_strikes", 256_usize)] {
        group.throughput(Throughput::Elements(n as u64));
        group.bench_with_input(BenchmarkId::from_parameter(label), &n, |b, &n| {
            let t = 1.0_f64;
            let forward = spot * ((r - q) * t).exp();
            let strikes = linspace(40.0, 220.0, n);
            let svi = svi_smile();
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

            let svi_vol = |expiry: f64, k: f64| {
                let moneyness = finstack_quant_core::math::stable_positive_log_ratio(k, forward)?;
                svi.implied_vol(moneyness, t)
            };
            b.iter(|| {
                black_box(
                    carr_madan_forward_variance(
                        black_box(&strikes),
                        black_box(forward),
                        black_box(t),
                        VarianceWings::FlatBlack,
                        svi_vol,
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
