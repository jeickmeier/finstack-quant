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
use finstack_quant_models::closed_form::{bachelier_price, black76_price};
use finstack_quant_models::types::{OptionContractParams, OptionType};
use finstack_quant_models::volatility::VolBoundary;
use finstack_quant_models::volatility::arbitrage::{
    ArbitrageCheckConfig, ArbitrageStatus, check_surface,
};
use finstack_quant_models::volatility::local_vol::{LocalVolGridKind, LocalVolSurface};
use finstack_quant_models::volatility::rough_heston::{
    RoughHestonControls, RoughHestonFourierParams,
};
use finstack_quant_models::volatility::sabr::{
    SabrCalibrationRequest, SabrFitControls, SabrFitMode,
};
use finstack_quant_models::volatility::sabr::{SabrCalibrator, SabrParameters, SabrSmile};
use finstack_quant_models::volatility::svi::{SviParams, calibrate_svi};
use finstack_quant_models::volatility::variance_replication::{
    VarianceWings, carr_madan_forward_variance,
};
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

// Offline 1.43 QuantLib Black, Bachelier and SABR quotes. The
// Gatheral-Jacquier SSVI panels (sigma0=.20, rho=-.5, eta=.6) have
// independent Dupire checkpoints from central differences (h=1e-4).
#[derive(serde::Deserialize)]
struct Volatility {
    fwd: Vec<f64>,
    implied: Vec<f64>,
    flat: Vec<f64>,
    small: Vec<f64>,
    extracted: Vec<[f64; 3]>,
    calibrated: Vec<[f64; 3]>,
    sabr: std::collections::BTreeMap<String, Vec<f64>>,
    svi: std::collections::BTreeMap<String, Vec<[f64; 2]>>,
    black: Vec<(f64, f64, bool, f64)>,
    bach: Vec<(f64, f64, bool, f64)>,
    fx: Vec<f64>,
    queries: Vec<(f64, f64, f64)>,
}

fn reference() -> Volatility {
    serde_json::from_str(include_str!("support/volatility.json"))
        .expect("independent volatility grids")
}

fn ssvi(expiries: &[f64], strikes: &[f64], vols: &[f64]) -> VolSurface {
    VolSurface::from_grid(
        "SSVI",
        expiries,
        strikes,
        vols,
        VolGridOpts {
            secondary_axis: VolSurfaceAxis::Strike,
            quote_type: VolQuoteType::BlackLognormal,
            interpolation_mode: VolInterpolationMode::Vol,
        },
        None,
    )
    .expect("SSVI surface")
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
    let delivery_forwards = reference().fx;
    (surface, expiries, delivery_forwards)
}

fn bench_sabr_smile_eval(c: &mut Criterion) {
    let mut group = c.benchmark_group("sabr_smile_eval");

    for &n in &[16_usize, 64, 256] {
        group.throughput(Throughput::Elements(n as u64));
        group.bench_with_input(BenchmarkId::from_parameter(n), &n, |b, &n| {
            let params = SabrParameters::new(0.035, 0.5, 0.40, -0.25, None).expect("valid SABR");
            let forward = 0.04_f64;
            let expiry = 2.0_f64;
            let smile = SabrSmile::new(
                params,
                forward,
                expiry,
                finstack_quant_models::volatility::VolatilityConvention::Lognormal,
            )
            .expect("valid smile");
            let strikes = linspace(0.015, 0.075, n);

            let vols = smile.generate_smile(&strikes).expect("SABR smile");
            let repeat = smile.generate_smile(&strikes).expect("SABR smile repeat");
            assert_eq!(vols.len(), n);
            assert!(vols.iter().all(|&v| v.is_finite() && v > 0.05 && v < 2.0));
            assert!(vols[0] > vols[n - 1], "negative SABR skew expected");

            let controls = reference();
            let quotes = &controls.sabr[&n.to_string()];
            assert_eq!(quotes.len(), n);
            for (value, target) in vols.iter().zip(quotes) {
                assert!((value - target).abs() < 1e-11);
            }
            let expected_atm = 0.178_575_195_312_500_02;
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
            let true_params =
                SabrParameters::new(0.035, 0.5, 0.40, -0.25, None).expect("valid SABR");
            let forward = 0.04_f64;
            let expiry = 2.0_f64;
            let beta = 0.5_f64;
            let strikes = linspace(0.020, 0.065, n);
            let market_vols = reference()
                .sabr
                .remove(&n.to_string())
                .expect("SABR quotes");
            let calibrator = SabrCalibrator::new(SabrFitControls {
                residual_tolerance: 1e-12,
                step_tolerance: 1e-12,
                max_iterations: 2000,
                nu_bounds: [0.001, 2.0],
                rho_bounds: [-0.99, 0.99],
            })
            .expect("fit controls");

            let out1 = calibrator
                .calibrate(&SabrCalibrationRequest {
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
            let out2 = calibrator
                .calibrate(&SabrCalibrationRequest {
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
                .expect("SABR calibration repeat");
            assert_eq!(out1.parameters.beta(), beta);
            assert!(out1.max_abs_quote_error.is_finite() && out1.max_abs_quote_error < 1e-4);
            // Requiring every residual to meet the old RMS budget is
            // stronger than checking a single aggregate statistic.
            assert_eq!(out1.quote_errors.len(), n);
            assert!(out1.quote_errors.iter().all(|e| e.abs() < 1e-5));
            assert!((out1.parameters.alpha() - true_params.alpha()).abs() < 5e-3);
            assert!((out1.parameters.nu() - true_params.nu()).abs() < 5e-3);
            assert!((out1.parameters.rho() - true_params.rho()).abs() < 5e-3);
            assert_eq!(
                out1.parameters.alpha().to_bits(),
                out2.parameters.alpha().to_bits()
            );
            assert_eq!(
                out1.parameters.nu().to_bits(),
                out2.parameters.nu().to_bits()
            );
            assert_eq!(
                out1.parameters.rho().to_bits(),
                out2.parameters.rho().to_bits()
            );
            assert_eq!(
                out1.max_abs_quote_error.to_bits(),
                out2.max_abs_quote_error.to_bits()
            );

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
            // Offline raw SVI (a=.02,b=.15,rho=-.30,m=.02,sigma=.25).
            let controls = reference();
            let data = &controls.svi[&n.to_string()];
            let fit_controls = finstack_quant_models::volatility::svi::SviFitControls {
                seed: finstack_quant_models::volatility::svi::SviParams::new(
                    0.04, 0.1, 0., 0., 0.1,
                )
                .expect("interior seed"),
                residual_tolerance: 1e-12,
                step_tolerance: 1e-12,
                max_iterations: 300,
                density_points: vec![-2., -1., -0.5, -0.3, -0.1, 0., 0.1, 0.3, 0.5, 1., 2.],
                density_tolerance: 1e-10,
            };
            let vols: Vec<_> = data.iter().map(|row| row[1]).collect();
            let fit1 = calibrate_svi(&strikes, &vols, forward, expiry, 1e-3, &fit_controls)
                .expect("SVI calibration")
                .parameters;
            let fit2 = calibrate_svi(&strikes, &vols, forward, expiry, 1e-3, &fit_controls)
                .expect("SVI calibration repeat")
                .parameters;
            fit1.validate().expect("valid calibrated SVI");
            assert!((0..=200).all(|i| {
                fit1.durrleman_g(-1.5 + 0.015 * f64::from(i))
                    .expect("density")
                    >= -1e-10
            }));
            assert!(fit1.durrleman_g(0.0).expect("density") > 0.0);
            for &[k, target] in data {
                let got = fit1.implied_vol(k, expiry).expect("fitted vol");
                assert!(
                    (got - target).abs() < 1e-5,
                    "SVI fit error at log-moneyness {k}: {got} vs {target}"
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
                        &fit_controls,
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
        let inputs = reference().black;
        assert_eq!(inputs.len(), 64);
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
        let inputs = reference().bach;
        assert_eq!(inputs.len(), 64);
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
        let controls = reference();
        let expiries = [0.25, 0.5, 0.75, 1.0, 1.5, 2.0, 3.0, 4.0, 5.0, 7.0];
        let strikes = linspace(70.0, 130.0, 25);
        let forwards = controls.fwd;
        let surface = ssvi(&expiries, &strikes, &controls.implied);

        let lv1 = LocalVolSurface::from_implied_vol(
            &surface,
            &forwards,
            finstack_quant_models::volatility::local_vol::ImpliedWingPolicy::Flat,
            None,
            None,
        )
        .expect("local vol extract");
        let lv2 = LocalVolSurface::from_implied_vol(
            &surface,
            &forwards,
            finstack_quant_models::volatility::local_vol::ImpliedWingPolicy::Flat,
            None,
            None,
        )
        .expect("local vol extract repeat");
        assert_eq!(lv1.grid_shape(), (10, 25));
        assert_eq!(lv1.kind(), LocalVolGridKind::Pointwise);
        assert!(lv1.local_vols().iter().all(|&v| v.is_finite() && v > 0.0));
        assert_eq!(controls.extracted.len(), 168);
        for [t, k, expected] in controls.extracted {
            assert!(
                (lv1.value(t, k, VolBoundary::Flat).unwrap() - expected).abs() < 5e-3,
                "Dupire at t={t}, K={k}"
            );
        }
        assert!(
            lv1.value(1.0, 85.0, VolBoundary::Flat).unwrap()
                > lv1.value(1.0, 115.0, VolBoundary::Flat).unwrap()
        );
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
                    None,
                    None,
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
        let controls = reference();
        let forwards = [101.511_306_461_571_89, 103.045_453_395_351_7];
        let dfs = [0.975_309_912_028_332_6, 0.951_229_424_500_714];
        let surface = ssvi(&expiries, &strikes, &controls.small);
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
        assert!(
            lv1.value(0.25, 92.5, VolBoundary::Flat).unwrap()
                > lv1.value(0.25, 107.5, VolBoundary::Flat).unwrap()
        );
        assert_eq!(controls.calibrated.len(), 6);
        for [t, k, expected] in controls.calibrated {
            assert!(
                (lv1.value(t, k, VolBoundary::Flat).unwrap() - expected).abs() < 0.03,
                "calibrated local vol at t={t}, K={k}"
            );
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
        let surface = ssvi(&expiries, &strikes, &reference().flat);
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
            "FX-STRIKES",
            1e-3,
        )
        .expect("materialize FX delta surface");
        let mat2 = materialize_fx_delta_surface(
            &delta_surface,
            &delivery_forwards,
            VolInterpolationMode::Vol,
            "FX-STRIKES",
            1e-3,
        )
        .expect("materialize FX delta surface repeat");
        assert_eq!(mat1.expiries(), expiries.as_slice());
        assert!(mat1.secondary_values().len() >= 5);

        // Verify 1Y pillar strikes match pillar vols [atm, sp25, sc25, sp10, sc10].
        let pillar_vols =
            get_fx_delta_pillar_vols(&delta_surface, 3).expect("1Y FX delta pillar vols");
        let t_1y = expiries[3];
        let fwd_1y = delivery_forwards[3];
        let k_25p = delta_to_strike(false, 0.25, fwd_1y, pillar_vols.put_25d, t_1y, 1e-3)
            .expect("25D put strike");
        let k_25c = delta_to_strike(true, 0.25, fwd_1y, pillar_vols.call_25d, t_1y, 1e-3)
            .expect("25D call strike");
        let k_10p = delta_to_strike(
            false,
            0.10,
            fwd_1y,
            pillar_vols.put_10d.expect("10d put"),
            t_1y,
            1e-3,
        )
        .expect("10D put strike");
        let k_10c = delta_to_strike(
            true,
            0.10,
            fwd_1y,
            pillar_vols.call_10d.expect("10d call"),
            t_1y,
            1e-3,
        )
        .expect("10D call strike");
        // One-year RR/BF quotes and forward-delta inversion using Python NormalDist.

        for (raw, tgt) in [
            pillar_vols.atm,
            pillar_vols.put_25d,
            pillar_vols.call_25d,
            pillar_vols.put_10d.expect("10d put"),
            pillar_vols.call_10d.expect("10d call"),
        ]
        .iter()
        .zip([0.1, 0.0973, 0.1083, 0.0951, 0.1161])
        {
            assert!((raw - tgt).abs() < 1e-12);
        }
        for (raw, tgt) in [
            (k_25p, 1.055_923_745_641_76),
            (k_25c, 1.214_365_678_008_735_5),
            (k_10p, 0.997_958_717_178_39),
            (k_10c, 1.311_062_558_194_370_7),
        ] {
            assert!((raw - tgt).abs() < 1e-9);
        }
        assert!(
            (get_surface_vol_clamped(&mat1, t_1y, k_25p).expect("valid volatility lookup")
                - pillar_vols.put_25d)
                .abs()
                < 1e-12
        );
        assert!(
            (get_surface_vol_clamped(&mat1, t_1y, k_25c).expect("valid volatility lookup")
                - pillar_vols.call_25d)
                .abs()
                < 1e-12
        );
        assert!(
            (get_surface_vol_clamped(&mat1, t_1y, k_10p).expect("valid volatility lookup")
                - pillar_vols.put_10d.expect("10d put"))
            .abs()
                < 1e-12
        );
        assert!(
            (get_surface_vol_clamped(&mat1, t_1y, k_10c).expect("valid volatility lookup")
                - pillar_vols.call_10d.expect("10d call"))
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
                    "FX-STRIKES",
                    1e-3,
                )
                .expect("bench: materialize FX delta surface"),
            )
        });
    });

    group.throughput(Throughput::Elements(64));
    group.bench_function("eval_batch_64", |b| {
        let (delta_surface, expiries, delivery_forwards) = build_fx_delta_fixture();
        let queries = reference().queries;
        let eval_batch = |qs: &[(f64, f64, f64)]| -> Vec<f64> {
            qs.iter()
                .map(|&(t, k, f)| {
                    get_fx_delta_vol(&delta_surface, t, k, f, VolBoundary::Flat, 1e-3)
                        .expect("FX delta vol")
                        .sigma
                })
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
        let k_25p = delta_to_strike(false, 0.25, fwd_1y, pillar_vols.put_25d, t_1y, 1e-3)
            .expect("25D put strike");
        let k_25c = delta_to_strike(true, 0.25, fwd_1y, pillar_vols.call_25d, t_1y, 1e-3)
            .expect("25D call strike");
        let k_10p = delta_to_strike(
            false,
            0.10,
            fwd_1y,
            pillar_vols.put_10d.expect("10d put"),
            t_1y,
            1e-3,
        )
        .expect("10D put strike");
        let k_10c = delta_to_strike(
            true,
            0.10,
            fwd_1y,
            pillar_vols.call_10d.expect("10d call"),
            t_1y,
            1e-3,
        )
        .expect("10D call strike");
        // One-year RR/BF quotes and forward-delta inversion using Python NormalDist.

        for (raw, tgt) in [
            pillar_vols.atm,
            pillar_vols.put_25d,
            pillar_vols.call_25d,
            pillar_vols.put_10d.expect("10d put"),
            pillar_vols.call_10d.expect("10d call"),
        ]
        .iter()
        .zip([0.1, 0.0973, 0.1083, 0.0951, 0.1161])
        {
            assert!((raw - tgt).abs() < 1e-12);
        }
        for (raw, tgt) in [
            (k_25p, 1.055_923_745_641_76),
            (k_25c, 1.214_365_678_008_735_5),
            (k_10p, 0.997_958_717_178_39),
            (k_10c, 1.311_062_558_194_370_7),
        ] {
            assert!((raw - tgt).abs() < 1e-9);
        }
        assert!(
            (get_fx_delta_vol(&delta_surface, t_1y, k_25p, fwd_1y, VolBoundary::Flat, 1e-3)
                .expect("25D put vol")
                .sigma
                - pillar_vols.put_25d)
                .abs()
                < 1e-12
        );
        assert!(
            (get_fx_delta_vol(&delta_surface, t_1y, k_25c, fwd_1y, VolBoundary::Flat, 1e-3)
                .expect("25D call vol")
                .sigma
                - pillar_vols.call_25d)
                .abs()
                < 1e-12
        );
        assert!(
            (get_fx_delta_vol(&delta_surface, t_1y, k_10p, fwd_1y, VolBoundary::Flat, 1e-3)
                .expect("10D put vol")
                .sigma
                - pillar_vols.put_10d.expect("10d put"))
            .abs()
                < 1e-12
        );
        assert!(
            (get_fx_delta_vol(&delta_surface, t_1y, k_10c, fwd_1y, VolBoundary::Flat, 1e-3)
                .expect("10D call vol")
                .sigma
                - pillar_vols.call_10d.expect("10d call"))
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
            let t = 1.0_f64;
            let forward = 103.045_453_395_351_7;
            let strikes = linspace(40.0, 220.0, n);
            let svi = SviParams::new(0.02, 0.15, -0.30, 0.02, 0.25).expect("valid SVI");
            // Flat-vol analytical control: forward variance == sigma^2 == 0.04.
            let flat_var =
                carr_madan_forward_variance(&strikes, forward, t, VarianceWings::FlatBlack, |_| {
                    Ok(0.20)
                })
                .expect("flat Carr-Madan variance")
                .variance;
            assert!(
                (flat_var - 0.04).abs() < 1e-3,
                "flat variance replication mismatch: {flat_var} vs 0.04"
            );

            let svi_vol = |k: f64| {
                let moneyness = finstack_quant_core::math::stable_positive_log_ratio(k, forward)?;
                svi.implied_vol(moneyness, t)
            };
            let var1 = carr_madan_forward_variance(
                &strikes,
                forward,
                t,
                VarianceWings::FlatBlack,
                svi_vol,
            )
            .expect("SVI Carr-Madan variance")
            .variance;
            let var2 = carr_madan_forward_variance(
                &strikes,
                forward,
                t,
                VarianceWings::FlatBlack,
                svi_vol,
            )
            .expect("SVI Carr-Madan repeat")
            .variance;
            // Offline erfc Black premiums, trapezoids on the forward-split
            // refined mesh and flat wings from truncated lognormal moments.
            let target = match n {
                64 => 0.082_656_597_595_934_84,
                256 => 0.082_590_588_421_362_8,
                _ => unreachable!("variance grid"),
            };
            assert!((var1 - target).abs() < 1e-10);
            assert_eq!(var1.to_bits(), var2.to_bits());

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
