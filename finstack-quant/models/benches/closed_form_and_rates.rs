//! Benchmarks for closed-form option pricers and interest-rate models.
//!
//! Covers:
//! - Black-Scholes, Black-76, and Bachelier batch pricing, Greeks, and implied volatility
//! - Closed-form exotics (discrete geometric and arithmetic Asian, continuous barrier, lookback, quanto)
//! - Analytic Hull-White 1F ZCB options and 20Y quarterly cap/floor
//! - Hull-White 1F Monte Carlo TARN and LSMC callable-note engines (`Hw1fMcPricer`, `Hw1fLsmcPricer`)
//! - Dynamic term-structure models (`DieboldLi`, `YieldPca`)
//!
//! Fixtures and numerical/determinism preflights run only for selected
//! Criterion cases, outside `b.iter`.

use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::DayCount;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::math::special_functions::norm_cdf;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::BarrierType;
use finstack_quant_models::closed_form::{
    AsianPriceParams, AsianProjection, BarrierParams, DEFAULT_THETA_DAYS_PER_YEAR, IvControls,
    OptionModel, asian_option_price, bachelier_price, barrier_price, black76_price, bs_greeks_many,
    bs_price, bs_price_many, fixed_strike_lookback_call, fixed_strike_lookback_put,
    floating_strike_lookback_call, floating_strike_lookback_put, implied_vol, quanto_option_price,
};
use finstack_quant_models::monte_carlo::payoff::asian::AveragingMethod;
use finstack_quant_models::monte_carlo::traits::{PathState, Payoff, StateKey};
use finstack_quant_models::rates::clock::ModelDiscountCurve;
use finstack_quant_models::rates::dtsm::{DieboldLi, YieldPanel, YieldPca};
use finstack_quant_models::rates::hull_white::{
    HullWhiteCalibrationParams, HullWhiteParams, hw_bond_vol, hw1f_cap_floor_price,
    hw1f_zcb_option_price,
};
use finstack_quant_models::rates::hw1f::{
    ExerciseBoundaryPayoff, FittedHullWhite, Hw1fLsmcPricer, Hw1fMcConfig, Hw1fMcPricer,
    Hw1fTermForward, PeriodForwardCoeffs, ShortRateBasis,
};
use finstack_quant_models::types::{OptionMarketParams, OptionType};
use nalgebra::DMatrix;
use std::f64::consts::PI;
use std::hint::black_box;
use std::sync::Arc;

fn linspace(lo: f64, hi: f64, n: usize) -> Vec<f64> {
    (0..n)
        .map(|i| lo + (hi - lo) * i as f64 / (n - 1).max(1) as f64)
        .collect()
}

fn check_vec_bitwise_eq(a: &[f64], b: &[f64]) {
    assert_eq!(a.len(), b.len());
    assert!(
        a.iter()
            .map(|v| v.to_bits())
            .eq(b.iter().map(|v| v.to_bits())),
        "benchmark output must repeat bit-for-bit"
    );
}

/// Independent Black-Scholes formula using core `norm_cdf` (never calls `models::closed_form::bs_price`).
fn independent_bs(
    spot: f64,
    strike: f64,
    rate: f64,
    div: f64,
    vol: f64,
    t: f64,
    is_call: bool,
) -> f64 {
    let vol_sqrt_t = vol * t.sqrt();
    let d1 = ((spot / strike).ln() + (rate - div + 0.5 * vol * vol) * t) / vol_sqrt_t;
    let d2 = d1 - vol_sqrt_t;
    let disc_s = spot * (-div * t).exp();
    let disc_k = strike * (-rate * t).exp();
    if is_call {
        disc_s * norm_cdf(d1).expect("cdf d1") - disc_k * norm_cdf(d2).expect("cdf d2")
    } else {
        disc_k * norm_cdf(-d2).expect("cdf -d2") - disc_s * norm_cdf(-d1).expect("cdf -d1")
    }
}

fn build_dtsm_panel() -> YieldPanel {
    let tenors = vec![0.25, 0.5, 1.0, 2.0, 3.0, 5.0, 7.0, 10.0, 20.0, 30.0];
    let n_dates = 250_usize;
    let n_tenors = tenors.len();
    let lambda = 0.7308_f64;

    let loadings: Vec<(f64, f64)> = tenors
        .iter()
        .map(|&tau| {
            let lt = lambda * tau;
            let slope = (1.0 - (-lt).exp()) / lt;
            let curv = slope - (-lt).exp();
            (slope, curv)
        })
        .collect();

    let mut data = DMatrix::zeros(n_dates, n_tenors);
    let mut b0 = 0.045_f64;
    let mut b1 = -0.015_f64;
    let mut b2 = 0.008_f64;
    for i in 0..n_dates {
        let t = i as f64;
        b0 = 0.045 + 0.92 * (b0 - 0.045) + 0.0012 * (t * 0.71).sin() + 0.0005 * (t * 1.93).cos();
        b1 = -0.015 + 0.85 * (b1 + 0.015) + 0.0010 * (t * 1.13).cos() - 0.0004 * (t * 2.41).sin();
        b2 = 0.008 + 0.78 * (b2 - 0.008) + 0.0015 * (t * 1.57).sin() + 0.0006 * (t * 0.43).cos();
        for (j, &(slope, curv)) in loadings.iter().enumerate() {
            let noise = 1e-4 * (((i * 7 + j * 13) as f64) * 0.61).sin();
            data[(i, j)] = b0 + b1 * slope + b2 * curv + noise;
        }
    }
    YieldPanel::new(data, tenors, None).expect("valid 250x10 YieldPanel")
}

#[derive(Clone)]
struct TarnPayoff {
    coeffs: Arc<[PeriodForwardCoeffs]>,
    notional: f64,
    target_cap: f64,
    accrual: f64,
    event_idx: usize,
    acc_coupons: f64,
    pv: f64,
    redeemed: bool,
}

impl TarnPayoff {
    fn new(coeffs: Arc<[PeriodForwardCoeffs]>) -> Self {
        Self {
            coeffs,
            notional: 100.0,
            target_cap: 15.0,
            accrual: 0.25,
            event_idx: 0,
            acc_coupons: 0.0,
            pv: 0.0,
            redeemed: false,
        }
    }
}

impl Payoff for TarnPayoff {
    fn on_event(&mut self, state: &mut PathState) -> finstack_quant_core::Result<()> {
        if self.event_idx >= self.coeffs.len() {
            return Ok(());
        }
        if self.redeemed {
            self.event_idx += 1;
            return Ok(());
        }
        let r = state.get_key(StateKey::ShortRate).unwrap_or(0.0);
        let bank = state.get_key(StateKey::BankAccount).unwrap_or(1.0);
        let fwd = self.coeffs[self.event_idx].simple_forward(r);
        let raw_coupon = self.notional * (0.08 - 1.5 * fwd).max(0.0) * self.accrual;
        if self.acc_coupons + raw_coupon >= self.target_cap {
            let capped = (self.target_cap - self.acc_coupons).max(0.0);
            self.pv += (capped + self.notional) / bank;
            self.acc_coupons = self.target_cap;
            self.redeemed = true;
        } else {
            self.pv += raw_coupon / bank;
            self.acc_coupons += raw_coupon;
            if self.event_idx + 1 == self.coeffs.len() {
                self.pv += self.notional / bank;
            }
        }
        self.event_idx += 1;
        Ok(())
    }

    fn value(&self, currency: Currency) -> finstack_quant_core::Result<Money> {
        Money::new(self.pv, currency)
    }

    fn reset(&mut self) {
        self.event_idx = 0;
        self.acc_coupons = 0.0;
        self.pv = 0.0;
        self.redeemed = false;
    }
}

#[derive(Clone)]
struct CallableNotePayoff {
    basis: ShortRateBasis,
    cashflow_pvs: [f64; 13],
    event_idx: usize,
}

impl CallableNotePayoff {
    fn new() -> Self {
        Self {
            basis: ShortRateBasis::new(2).expect("valid quadratic short-rate basis"),
            cashflow_pvs: [0.0; 13],
            event_idx: 0,
        }
    }
}

impl Payoff for CallableNotePayoff {
    fn on_event(&mut self, state: &mut PathState) -> finstack_quant_core::Result<()> {
        if self.event_idx < self.cashflow_pvs.len() {
            let bank = state.get_key(StateKey::BankAccount).unwrap_or(1.0);
            let cf = if self.event_idx == 12 { 101.25 } else { 1.25 };
            self.cashflow_pvs[self.event_idx] = cf / bank;
            self.event_idx += 1;
        }
        Ok(())
    }

    fn value(&self, currency: Currency) -> finstack_quant_core::Result<Money> {
        Money::new(self.cashflow_pvs.iter().sum(), currency)
    }

    fn reset(&mut self) {
        self.cashflow_pvs = [0.0; 13];
        self.event_idx = 0;
    }
}

impl ExerciseBoundaryPayoff for CallableNotePayoff {
    fn intrinsic_at(
        &self,
        _exercise_idx: usize,
        _short_rate: f64,
        currency: Currency,
    ) -> finstack_quant_core::Result<Money> {
        Money::new(100.0, currency)
    }

    fn continuation_basis(&self, _exercise_idx: usize, _t_years: f64, short_rate: f64) -> Vec<f64> {
        self.basis.row(short_rate)
    }

    fn value_after(
        &self,
        exercise_idx: usize,
        currency: Currency,
    ) -> finstack_quant_core::Result<Money> {
        Money::new(
            self.cashflow_pvs[(exercise_idx + 1)..].iter().sum(),
            currency,
        )
    }
}

fn bench_closed_form_batch(c: &mut Criterion) {
    let mut group = c.benchmark_group("closed_form_batch");

    // 1. bs_price_many_256 (128 calls + 128 puts)
    group.throughput(Throughput::Elements(256));
    group.bench_function("bs_price_many_256", |b| {
        let spot = 100.0_f64;
        let rate = 0.05_f64;
        let div = 0.02_f64;
        let vol = 0.20_f64;
        let t = 1.0_f64;
        let strikes = linspace(70.0, 130.0, 128);
        let call_mkt = OptionMarketParams {
            spot,
            strike: 100.0,
            rate,
            dividend_yield: div,
            volatility: vol,
            time_to_expiry: t,
            option_type: OptionType::Call,
        };
        let put_mkt = OptionMarketParams {
            option_type: OptionType::Put,
            ..call_mkt.clone()
        };

        let calls = bs_price_many(&call_mkt, None, Some(&strikes)).expect("BS calls");
        let puts = bs_price_many(&put_mkt, None, Some(&strikes)).expect("BS puts");
        let calls_rep = bs_price_many(&call_mkt, None, Some(&strikes)).expect("BS calls repeat");
        let puts_rep = bs_price_many(&put_mkt, None, Some(&strikes)).expect("BS puts repeat");
        let disc_s = spot * (-div * t).exp();
        let df = (-rate * t).exp();
        for ((&k, &c_px), &p_px) in strikes.iter().zip(&calls).zip(&puts) {
            let parity = disc_s - k * df;
            assert!(c_px.is_finite() && p_px.is_finite());
            assert!(((c_px - p_px) - parity).abs() < 1e-11);
            let ref_c = independent_bs(spot, k, rate, div, vol, t, true);
            let ref_p = independent_bs(spot, k, rate, div, vol, t, false);
            assert!(
                (c_px - ref_c).abs() < 1e-10,
                "BS call mismatch at K={k}: {c_px} vs {ref_c}"
            );
            assert!(
                (p_px - ref_p).abs() < 1e-10,
                "BS put mismatch at K={k}: {p_px} vs {ref_p}"
            );
        }
        // Non-tautological ATM check with strictly positive time value.
        let atm_c = bs_price_many(&call_mkt, None, Some(&[spot])).expect("BS ATM call")[0];
        let atm_p = bs_price_many(&put_mkt, None, Some(&[spot])).expect("BS ATM put")[0];
        let ref_atm_c = independent_bs(spot, spot, rate, div, vol, t, true);
        let ref_atm_p = independent_bs(spot, spot, rate, div, vol, t, false);
        let call_intrinsic = (disc_s - spot * df).max(0.0);
        assert!(atm_c > call_intrinsic + 5.0 && atm_p > 5.0);
        assert!((atm_c - ref_atm_c).abs() < 1e-10 && (atm_p - ref_atm_p).abs() < 1e-10);
        assert!(calls.windows(2).all(|w| w[0] + 1e-12 >= w[1]));
        assert!(puts.windows(2).all(|w| w[0] <= w[1] + 1e-12));
        check_vec_bitwise_eq(&calls, &calls_rep);
        check_vec_bitwise_eq(&puts, &puts_rep);

        b.iter(|| {
            let c_out = bs_price_many(black_box(&call_mkt), None, Some(black_box(&strikes)))
                .expect("bench: BS calls");
            let p_out = bs_price_many(black_box(&put_mkt), None, Some(black_box(&strikes)))
                .expect("bench: BS puts");
            black_box((c_out, p_out))
        });
    });

    // 2. bs_greeks_many_256 (128 calls + 128 puts)
    group.throughput(Throughput::Elements(256));
    group.bench_function("bs_greeks_many_256", |b| {
        let spot = 100.0_f64;
        let rate = 0.05_f64;
        let div = 0.02_f64;
        let vol = 0.20_f64;
        let t = 1.0_f64;
        let strikes = linspace(70.0, 130.0, 128);
        let call_mkt = OptionMarketParams {
            spot,
            strike: 100.0,
            rate,
            dividend_yield: div,
            volatility: vol,
            time_to_expiry: t,
            option_type: OptionType::Call,
        };
        let put_mkt = OptionMarketParams {
            option_type: OptionType::Put,
            ..call_mkt.clone()
        };

        let cg1 = bs_greeks_many(&call_mkt, None, Some(&strikes), DEFAULT_THETA_DAYS_PER_YEAR)
            .expect("BS call greeks");
        let pg1 = bs_greeks_many(&put_mkt, None, Some(&strikes), DEFAULT_THETA_DAYS_PER_YEAR)
            .expect("BS put greeks");
        let cg2 = bs_greeks_many(&call_mkt, None, Some(&strikes), DEFAULT_THETA_DAYS_PER_YEAR)
            .expect("BS call greeks repeat");
        let pg2 = bs_greeks_many(&put_mkt, None, Some(&strikes), DEFAULT_THETA_DAYS_PER_YEAR)
            .expect("BS put greeks repeat");
        let eq_div = (-div * t).exp();
        for (((c_opt, p_opt), c_rep), p_rep) in cg1.iter().zip(&pg1).zip(&cg2).zip(&pg2) {
            let cg = c_opt.expect("call greeks regular domain");
            let pg = p_opt.expect("put greeks regular domain");
            let cr = c_rep.expect("call greeks repeat");
            let pr = p_rep.expect("put greeks repeat");
            assert!(cg.is_valid() && pg.is_valid());
            assert!(((cg.get_delta() - pg.get_delta()) - eq_div).abs() < 1e-12);
            assert!((cg.get_gamma() - pg.get_gamma()).abs() < 1e-12);
            assert!((cg.get_vega() - pg.get_vega()).abs() < 1e-12);
            for (got, rep) in [(cg, cr), (pg, pr)] {
                assert_eq!(got.get_delta().to_bits(), rep.get_delta().to_bits());
                assert_eq!(got.get_gamma().to_bits(), rep.get_gamma().to_bits());
                assert_eq!(got.get_vega().to_bits(), rep.get_vega().to_bits());
                assert_eq!(got.get_theta().to_bits(), rep.get_theta().to_bits());
                assert_eq!(got.get_rho_r().to_bits(), rep.get_rho_r().to_bits());
                assert_eq!(got.get_rho_q().to_bits(), rep.get_rho_q().to_bits());
            }
        }
        // Central finite-difference sanity check at ATM.
        let eps_s = 1e-4_f64;
        let eps_v = 1e-4_f64;
        let atm_g = bs_greeks_many(&call_mkt, None, Some(&[100.0]), DEFAULT_THETA_DAYS_PER_YEAR)
            .expect("ATM greeks")[0]
            .expect("ATM greeks valid");
        let up_s = bs_price(&OptionMarketParams {
            spot: spot + eps_s,
            ..call_mkt.clone()
        })
        .expect("up spot");
        let dn_s = bs_price(&OptionMarketParams {
            spot: spot - eps_s,
            ..call_mkt.clone()
        })
        .expect("dn spot");
        assert!((atm_g.get_delta() - (up_s - dn_s) / (2.0 * eps_s)).abs() < 1e-5);
        let up_v = bs_price(&OptionMarketParams {
            volatility: vol + eps_v,
            ..call_mkt.clone()
        })
        .expect("up vol");
        let dn_v = bs_price(&OptionMarketParams {
            volatility: vol - eps_v,
            ..call_mkt.clone()
        })
        .expect("dn vol");
        assert!((atm_g.get_vega() - ((up_v - dn_v) / (2.0 * eps_v)) * 0.01).abs() < 1e-5);

        b.iter(|| {
            let c_out = bs_greeks_many(
                black_box(&call_mkt),
                None,
                Some(black_box(&strikes)),
                DEFAULT_THETA_DAYS_PER_YEAR,
            )
            .expect("bench: BS call greeks");
            let p_out = bs_greeks_many(
                black_box(&put_mkt),
                None,
                Some(black_box(&strikes)),
                DEFAULT_THETA_DAYS_PER_YEAR,
            )
            .expect("bench: BS put greeks");
            black_box((c_out, p_out))
        });
    });

    // 3. bs_implied_vol_64
    group.throughput(Throughput::Elements(64));
    group.bench_function("bs_implied_vol_64", |b| {
        let spot = 100.0_f64;
        let rate = 0.05_f64;
        let div = 0.02_f64;
        let t = 1.0_f64;
        let strikes = linspace(75.0, 125.0, 64);
        let items: Vec<(f64, f64, OptionType, f64)> = strikes
            .into_iter()
            .enumerate()
            .map(|(i, k)| {
                let opt = if i % 2 == 0 {
                    OptionType::Call
                } else {
                    OptionType::Put
                };
                let sigma = 0.16 + 0.16 * (i as f64 / 63.0);
                let price = bs_price(&OptionMarketParams {
                    spot,
                    strike: k,
                    rate,
                    dividend_yield: div,
                    volatility: sigma,
                    time_to_expiry: t,
                    option_type: opt,
                })
                .expect("BS price");
                (k, price, opt, sigma)
            })
            .collect();

        let controls = IvControls::new(5.0, 1e-15, 150, 0.0, 1e-9).expect("controls");
        let solve = |xs: &[(f64, f64, OptionType, f64)]| -> Vec<f64> {
            xs.iter()
                .map(|&(k, px, opt, _)| {
                    implied_vol(
                        &OptionModel::BlackScholes {
                            spot,
                            strike: k,
                            rate,
                            div_yield: div,
                            expiry: t,
                            is_call: opt == OptionType::Call,
                            theta_days_per_year: None,
                        },
                        px,
                        &controls,
                    )
                    .expect("BS IV")
                })
                .collect()
        };

        let out1 = solve(&items);
        let out2 = solve(&items);
        for (&got, &(_, _, _, true_vol)) in out1.iter().zip(&items) {
            assert!(got.is_finite() && (got - true_vol).abs() < 1e-11);
        }
        check_vec_bitwise_eq(&out1, &out2);

        b.iter(|| black_box(solve(black_box(&items))));
    });

    // 4. black76_64
    group.throughput(Throughput::Elements(64));
    group.bench_function("black76_64", |b| {
        let forward = 100.0_f64;
        let vol = 0.22_f64;
        let t = 1.0_f64;
        let strikes = linspace(75.0, 125.0, 32);

        let eval = |ks: &[f64]| -> Vec<f64> {
            let mut out = Vec::with_capacity(ks.len() * 2);
            for &k in ks {
                out.push(
                    black76_price(forward, k, vol, t, OptionType::Call).expect("Black76 call"),
                );
                out.push(black76_price(forward, k, vol, t, OptionType::Put).expect("Black76 put"));
            }
            out
        };

        let out1 = eval(&strikes);
        let out2 = eval(&strikes);
        for (i, &k) in strikes.iter().enumerate() {
            let c_px = out1[2 * i];
            let p_px = out1[2 * i + 1];
            assert!(c_px.is_finite() && p_px.is_finite());
            assert!(((c_px - p_px) - (forward - k)).abs() < 1e-12);
        }
        // Non-tautological ATM Black-76 closed-form check with strictly positive time value.
        let atm_b76_ref = forward * (2.0 * norm_cdf(0.5 * vol * t.sqrt()).expect("cdf ATM") - 1.0);
        let atm_b76_c =
            black76_price(forward, forward, vol, t, OptionType::Call).expect("Black76 ATM c");
        let atm_b76_p =
            black76_price(forward, forward, vol, t, OptionType::Put).expect("Black76 ATM p");
        assert!(atm_b76_ref > 5.0);
        assert!(
            (atm_b76_c - atm_b76_ref).abs() < 1e-10 && (atm_b76_p - atm_b76_ref).abs() < 1e-10,
            "Black-76 ATM mismatch: c={atm_b76_c}, p={atm_b76_p} vs {atm_b76_ref}"
        );
        check_vec_bitwise_eq(&out1, &out2);

        b.iter(|| black_box(eval(black_box(&strikes))));
    });

    // 5. bachelier_64
    group.throughput(Throughput::Elements(64));
    group.bench_function("bachelier_64", |b| {
        let forward = 0.025_f64;
        let vol_n = 0.0075_f64;
        let t = 2.0_f64;
        let strikes = linspace(-0.01, 0.06, 32);

        let eval = |ks: &[f64]| -> Vec<f64> {
            let mut out = Vec::with_capacity(ks.len() * 2);
            for &k in ks {
                out.push(
                    bachelier_price(forward, k, vol_n, t, OptionType::Call)
                        .expect("Bachelier call"),
                );
                out.push(
                    bachelier_price(forward, k, vol_n, t, OptionType::Put).expect("Bachelier put"),
                );
            }
            out
        };

        let out1 = eval(&strikes);
        let out2 = eval(&strikes);
        for (i, &k) in strikes.iter().enumerate() {
            let c_px = out1[2 * i];
            let p_px = out1[2 * i + 1];
            assert!(c_px.is_finite() && p_px.is_finite());
            assert!(((c_px - p_px) - (forward - k)).abs() < 1e-13);
        }
        // Non-tautological ATM Bachelier closed-form check: vol_n * sqrt(T / (2*pi)).
        let atm_bach_ref = vol_n * (t / (2.0 * PI)).sqrt();
        let atm_bach_c = bachelier_price(forward, forward, vol_n, t, OptionType::Call)
            .expect("Bachelier ATM call");
        let atm_bach_p = bachelier_price(forward, forward, vol_n, t, OptionType::Put)
            .expect("Bachelier ATM put");
        assert!(atm_bach_ref > 1e-3);
        assert!(
            (atm_bach_c - atm_bach_ref).abs() < 1e-12 && (atm_bach_p - atm_bach_ref).abs() < 1e-12,
            "Bachelier ATM mismatch: c={atm_bach_c}, p={atm_bach_p} vs {atm_bach_ref}"
        );
        check_vec_bitwise_eq(&out1, &out2);

        b.iter(|| black_box(eval(black_box(&strikes))));
    });

    group.finish();
}

fn bench_closed_form_exotics(c: &mut Criterion) {
    let mut group = c.benchmark_group("closed_form_exotics");

    group.throughput(Throughput::Elements(252));
    for (name, averaging) in [
        ("asian_geom_252", AveragingMethod::Geometric),
        ("asian_tw_252", AveragingMethod::Arithmetic),
    ] {
        group.bench_function(name, |b| {
            let market = OptionMarketParams {
                spot: 100.0,
                strike: 100.0,
                rate: 0.05,
                dividend_yield: 0.02,
                volatility: 0.20,
                time_to_expiry: 1.0,
                option_type: OptionType::Call,
            };
            let fixture = |count: usize| AsianPriceParams {
                strike: market.strike,
                option_type: market.option_type,
                averaging,
                volatility: market.volatility,
                payment_time: market.time_to_expiry,
                payment_df: (-market.rate * market.time_to_expiry).exp(),
                observed_fixings: vec![],
                projected_fixings: (1..=count)
                    .map(|i| {
                        let time = market.time_to_expiry * i as f64 / count as f64;
                        let forward =
                            market.spot * ((market.rate - market.dividend_yield) * time).exp();
                        AsianProjection { time, forward }
                    })
                    .collect(),
            };
            let single = asian_option_price(&fixture(1)).expect("single Asian fixing");
            let vanilla = bs_price(&market).expect("BS call");
            assert!((single - vanilla).abs() < 1e-12);

            let params = fixture(252);
            let price = asian_option_price(&params).expect("Asian benchmark");
            assert_eq!(
                price.to_bits(),
                asian_option_price(&params)
                    .expect("Asian benchmark replay")
                    .to_bits()
            );
            assert!(price > 0.0 && price < vanilla);

            // Independent references for equally spaced fixings and flat carry.
            let rows = &params.projected_fixings;
            let n = rows.len() as f64;
            let variance = market.volatility.powi(2);
            let (mean, log_variance) = match averaging {
                AveragingMethod::Geometric => {
                    let log_mean = market.spot.ln()
                        + (market.rate - market.dividend_yield - 0.5 * variance)
                            * market.time_to_expiry
                            * (n + 1.0)
                            / (2.0 * n);
                    let v = variance * market.time_to_expiry * (n + 1.0) * (2.0 * n + 1.0)
                        / (6.0 * n * n);
                    ((log_mean + 0.5 * v).exp(), v)
                }
                AveragingMethod::Arithmetic => {
                    let mean = rows.iter().map(|row| row.forward).sum::<f64>() / n;
                    let mut covariance_sum = 0.0;
                    for x in rows {
                        for y in rows {
                            covariance_sum +=
                                x.forward * y.forward * (variance * x.time.min(y.time)).exp_m1();
                        }
                    }
                    (mean, (covariance_sum / (n * mean).powi(2)).ln_1p())
                }
            };
            let expected = params.payment_df
                * independent_bs(
                    mean,
                    market.strike,
                    0.0,
                    0.0,
                    log_variance.sqrt(),
                    1.0,
                    true,
                );
            assert!(
                (price - expected).abs() < 1e-10,
                "{name}: {price} vs {expected}"
            );
            b.iter(|| black_box(asian_option_price(black_box(&params)).expect("Asian benchmark")));
        });
    }

    // 3. barrier_64
    group.throughput(Throughput::Elements(64));
    group.bench_function("barrier_64", |b| {
        let spot = 100.0_f64;
        let t = 1.0_f64;
        let rate = 0.05_f64;
        let div = 0.02_f64;
        let vol = 0.20_f64;
        let strikes = linspace(85.0, 115.0, 8);
        let specs: Vec<(BarrierParams, BarrierType, OptionType)> = strikes
            .iter()
            .flat_map(|&k| {
                let down = BarrierParams::new(spot, k, 80.0, t, rate, div, vol);
                let up = BarrierParams::new(spot, k, 125.0, t, rate, div, vol);
                [
                    (down, BarrierType::DownAndOut, OptionType::Call),
                    (down, BarrierType::DownAndIn, OptionType::Call),
                    (down, BarrierType::DownAndOut, OptionType::Put),
                    (down, BarrierType::DownAndIn, OptionType::Put),
                    (up, BarrierType::UpAndOut, OptionType::Call),
                    (up, BarrierType::UpAndIn, OptionType::Call),
                    (up, BarrierType::UpAndOut, OptionType::Put),
                    (up, BarrierType::UpAndIn, OptionType::Put),
                ]
            })
            .collect();

        let eval = |xs: &[(BarrierParams, BarrierType, OptionType)]| -> Vec<f64> {
            xs.iter()
                .map(|&(p, bt, ot)| barrier_price(&p, bt, ot))
                .collect()
        };

        let out1 = eval(&specs);
        let out2 = eval(&specs);
        assert_eq!(out1.len(), 64);
        for (pair_idx, pair) in out1.chunks_exact(2).enumerate() {
            let (p, _, opt) = specs[pair_idx * 2];
            assert!(
                pair[0].is_finite() && pair[0] > 0.0,
                "knock-out must be strictly positive, got {}",
                pair[0]
            );
            assert!(
                pair[1].is_finite() && pair[1] > 0.0,
                "knock-in must be strictly positive, got {}",
                pair[1]
            );
            let vanilla = bs_price(&OptionMarketParams {
                spot: p.spot,
                strike: p.strike,
                rate: p.rate,
                dividend_yield: p.div_yield,
                volatility: p.vol,
                time_to_expiry: p.time,
                option_type: opt,
            })
            .expect("BS vanilla");
            assert!(
                ((pair[0] + pair[1]) - vanilla).abs() < 1e-11,
                "barrier in-out parity violation: {} + {} vs {}",
                pair[0],
                pair[1],
                vanilla
            );
        }
        // Independent Reiner-Rubinstein reflection checks (Down-and-In/Out call, Up-and-In/Out put).
        let mu_exp = 2.0 * (rate - div - 0.5 * vol * vol) / (vol * vol);
        let atm_down = BarrierParams::new(spot, 100.0, 80.0, t, rate, div, vol);
        let c_di_ref = (80.0 / spot).powf(mu_exp)
            * independent_bs(80.0 * 80.0 / spot, 100.0, rate, div, vol, t, true);
        let c_do_ref = independent_bs(spot, 100.0, rate, div, vol, t, true) - c_di_ref;
        let c_di_got = barrier_price(&atm_down, BarrierType::DownAndIn, OptionType::Call);
        let c_do_got = barrier_price(&atm_down, BarrierType::DownAndOut, OptionType::Call);
        assert!(c_di_ref > 0.01 && c_do_ref > 5.0);
        assert!(
            (c_di_got - c_di_ref).abs() < 1e-10 && (c_do_got - c_do_ref).abs() < 1e-10,
            "Reiner-Rubinstein down call mismatch: DI={c_di_got} vs {c_di_ref}, DO={c_do_got} vs {c_do_ref}"
        );
        let atm_up = BarrierParams::new(spot, 100.0, 125.0, t, rate, div, vol);
        let p_ui_ref = (125.0 / spot).powf(mu_exp)
            * independent_bs(125.0 * 125.0 / spot, 100.0, rate, div, vol, t, false);
        let p_uo_ref = independent_bs(spot, 100.0, rate, div, vol, t, false) - p_ui_ref;
        let p_ui_got = barrier_price(&atm_up, BarrierType::UpAndIn, OptionType::Put);
        let p_uo_got = barrier_price(&atm_up, BarrierType::UpAndOut, OptionType::Put);
        assert!(p_ui_ref > 0.01 && p_uo_ref > 5.0);
        assert!(
            (p_ui_got - p_ui_ref).abs() < 1e-10 && (p_uo_got - p_uo_ref).abs() < 1e-10,
            "Reiner-Rubinstein up put mismatch: UI={p_ui_got} vs {p_ui_ref}, UO={p_uo_got} vs {p_uo_ref}"
        );
        check_vec_bitwise_eq(&out1, &out2);

        b.iter(|| black_box(eval(black_box(&specs))));
    });

    // 4. lookback_64
    group.throughput(Throughput::Elements(64));
    group.bench_function("lookback_64", |b| {
        let spot = 100.0_f64;
        let t = 1.0_f64;
        let tuples: Vec<(f64, f64, f64, f64, f64, f64)> = (0..16)
            .map(|i| {
                let k = 85.0 + 30.0 * (i as f64 / 15.0);
                let vol = 0.15 + 0.15 * (i as f64 / 15.0);
                let (r, q) = if i % 4 == 0 {
                    (0.03, 0.03)
                } else {
                    (0.05, 0.02)
                };
                let s_max = spot + 5.0 * (i % 3) as f64;
                let s_min = spot - 5.0 * (i % 3) as f64;
                (k, r, q, vol, s_max, s_min)
            })
            .collect();

        let eval = |xs: &[(f64, f64, f64, f64, f64, f64)]| -> Vec<f64> {
            let mut out = Vec::with_capacity(xs.len() * 4);
            for &(k, r, q, vol, s_max, s_min) in xs {
                out.push(fixed_strike_lookback_call(spot, k, t, r, q, vol, s_max));
                out.push(fixed_strike_lookback_put(spot, k, t, r, q, vol, s_min));
                out.push(floating_strike_lookback_call(spot, t, r, q, vol, s_min));
                out.push(floating_strike_lookback_put(spot, t, r, q, vol, s_max));
            }
            out
        };

        let out1 = eval(&tuples);
        let out2 = eval(&tuples);
        assert_eq!(out1.len(), 64);
        for (chunk, &(k, r, q, vol, s_max, s_min)) in out1.chunks_exact(4).zip(&tuples) {
            assert!(chunk.iter().all(|&v| v.is_finite() && v >= 0.0));
            let bs_c = bs_price(&OptionMarketParams {
                spot,
                strike: k,
                rate: r,
                dividend_yield: q,
                volatility: vol,
                time_to_expiry: t,
                option_type: OptionType::Call,
            })
            .expect("BS call");
            let bs_p = bs_price(&OptionMarketParams {
                spot,
                strike: k,
                rate: r,
                dividend_yield: q,
                volatility: vol,
                time_to_expiry: t,
                option_type: OptionType::Put,
            })
            .expect("BS put");
            let bs_c_min = bs_price(&OptionMarketParams {
                spot,
                strike: s_min,
                rate: r,
                dividend_yield: q,
                volatility: vol,
                time_to_expiry: t,
                option_type: OptionType::Call,
            })
            .expect("BS call at s_min");
            let bs_p_max = bs_price(&OptionMarketParams {
                spot,
                strike: s_max,
                rate: r,
                dividend_yield: q,
                volatility: vol,
                time_to_expiry: t,
                option_type: OptionType::Put,
            })
            .expect("BS put at s_max");
            assert!(chunk[0] > bs_c);
            assert!(chunk[1] > bs_p);
            assert!(chunk[2] > bs_c_min);
            assert!(chunk[3] > bs_p_max);
        }
        check_vec_bitwise_eq(&out1, &out2);

        b.iter(|| black_box(eval(black_box(&tuples))));
    });

    // 5. quanto_64
    group.throughput(Throughput::Elements(64));
    group.bench_function("quanto_64", |b| {
        let spot = 100.0_f64;
        let r_dom = 0.05_f64;
        let r_for = 0.02_f64;
        let div = 0.015_f64;
        let vol_s = 0.20_f64;
        let vol_fx = 0.12_f64;
        let rho = -0.35_f64;
        let t = 1.0_f64;
        let strikes = linspace(75.0, 125.0, 32);

        let eval = |ks: &[f64]| -> Vec<f64> {
            let mut out = Vec::with_capacity(ks.len() * 2);
            for &k in ks {
                let call_mkt = OptionMarketParams {
                    spot,
                    strike: k,
                    rate: r_dom,
                    dividend_yield: div,
                    volatility: vol_s,
                    time_to_expiry: t,
                    option_type: OptionType::Call,
                };
                let put_mkt = OptionMarketParams {
                    option_type: OptionType::Put,
                    ..call_mkt.clone()
                };
                out.push(quanto_option_price(&call_mkt, r_for, vol_fx, rho).unwrap());
                out.push(quanto_option_price(&put_mkt, r_for, vol_fx, rho).unwrap());
            }
            out
        };

        let out1 = eval(&strikes);
        let out2 = eval(&strikes);
        let df_dom = (-r_dom * t).exp();
        let adj_fwd_spot = spot * ((r_for - div - rho * vol_s * vol_fx) * t).exp();
        for (i, &k) in strikes.iter().enumerate() {
            let c_px = out1[2 * i];
            let p_px = out1[2 * i + 1];
            let parity = df_dom * (adj_fwd_spot - k);
            assert!(c_px.is_finite() && p_px.is_finite());
            assert!(((c_px - p_px) - parity).abs() < 1e-11);
        }
        // Uncorrelated domestic-equals-foreign limit matches BS.
        let atm_mkt = OptionMarketParams {
            spot,
            strike: spot,
            rate: r_dom,
            dividend_yield: div,
            volatility: vol_s,
            time_to_expiry: t,
            option_type: OptionType::Call,
        };
        let bs_atm = bs_price(&atm_mkt).expect("BS ATM");
        let q_limit = quanto_option_price(&atm_mkt, r_dom, vol_fx, 0.0).unwrap();
        assert!((q_limit - bs_atm).abs() < 1e-11);
        check_vec_bitwise_eq(&out1, &out2);

        b.iter(|| black_box(eval(black_box(&strikes))));
    });

    group.finish();
}

fn bench_rates_hull_white_analytic(c: &mut Criterion) {
    let mut group = c.benchmark_group("rates_hull_white_analytic");

    // 1. bond_option_64
    group.throughput(Throughput::Elements(64));
    group.bench_function("bond_option_64", |b| {
        let rate = 0.035_f64;
        let kappa = 0.05_f64;
        let sigma = 0.012_f64;
        let cases: Vec<(f64, f64, f64, f64, f64)> = (0..32)
            .map(|i| {
                let expiry = 0.5 + 7.5 * (i as f64 / 31.0);
                let maturity = expiry + 2.0 + 8.0 * ((i % 4) as f64 / 3.0);
                let p0_exp = (-rate * expiry).exp();
                let p0_mat = (-rate * maturity).exp();
                let fwd_bond = p0_mat / p0_exp;
                let moneyness = 0.95 + 0.10 * ((i % 8) as f64 / 7.0);
                let strike = fwd_bond * moneyness;
                (expiry, maturity, p0_exp, p0_mat, strike)
            })
            .collect();

        let eval = |xs: &[(f64, f64, f64, f64, f64)]| -> Vec<f64> {
            let mut out = Vec::with_capacity(xs.len() * 2);
            for &(expiry, maturity, p0_exp, p0_mat, strike) in xs {
                let vol = hw_bond_vol(kappa, sigma, 0.0, expiry, maturity).expect("bond volatility");
                out.push(hw1f_zcb_option_price(p0_exp, p0_mat, strike, vol, true).expect("bond call"));
                out.push(hw1f_zcb_option_price(p0_exp, p0_mat, strike, vol, false).expect("bond put"));
            }
            out
        };

        let out1 = eval(&cases);
        let out2 = eval(&cases);
        for (i, &(_, _, p0_exp, p0_mat, strike)) in cases.iter().enumerate() {
            let c_px = out1[2 * i];
            let p_px = out1[2 * i + 1];
            assert!(c_px.is_finite() && c_px >= 0.0 && p_px.is_finite() && p_px >= 0.0);
            assert!(((c_px - p_px) - (p0_mat - strike * p0_exp)).abs() < 1e-13);
        }
        // Independent ATM bond-option closed-form check with strictly positive time value.
        let atm_exp = 2.0_f64;
        let atm_mat = 5.0_f64;
        let atm_p0_exp = (-rate * atm_exp).exp();
        let atm_p0_mat = (-rate * atm_mat).exp();
        let atm_strike = atm_p0_mat / atm_p0_exp;
        let atm_vol = hw_bond_vol(kappa, sigma, 0.0, atm_exp, atm_mat).expect("bond volatility");
        let b_ind = (1.0 - (-kappa * (atm_mat - atm_exp)).exp()) / kappa;
        let vol_ind = b_ind * sigma * ((1.0 - (-2.0 * kappa * atm_exp).exp()) / (2.0 * kappa)).sqrt();
        assert!((atm_vol - vol_ind).abs() < 1e-13);
        let expected_atm_bond_opt =
            atm_p0_mat * (2.0 * norm_cdf(0.5 * vol_ind).expect("cdf bond ATM") - 1.0);
        let atm_bond_c = hw1f_zcb_option_price(atm_p0_exp, atm_p0_mat, atm_strike, atm_vol, true).expect("ATM bond call");
        let atm_bond_p = hw1f_zcb_option_price(atm_p0_exp, atm_p0_mat, atm_strike, atm_vol, false).expect("ATM bond put");
        assert!(expected_atm_bond_opt > 1e-4);
        assert!(
            (atm_bond_c - expected_atm_bond_opt).abs() < 1e-12
                && (atm_bond_p - expected_atm_bond_opt).abs() < 1e-12,
            "HW1F ATM bond option mismatch: c={atm_bond_c}, p={atm_bond_p} vs {expected_atm_bond_opt}"
        );
        check_vec_bitwise_eq(&out1, &out2);

        b.iter(|| black_box(eval(black_box(&cases))));
    });

    // 2. cap_floor_20y_80q
    group.throughput(Throughput::Elements(80));
    group.bench_function("cap_floor_20y_80q", |b| {
        let as_of = time::macros::date!(2025 - 01 - 01);
        let curve = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .interp(InterpStyle::LogLinear)
            .extrapolation(ExtrapolationPolicy::Extend)
            .knots([
                (0.0, 1.0),
                (5.0, (-0.175_f64).exp()),
                (10.0, (-0.38_f64).exp()),
                (25.0, (-1.00_f64).exp()),
            ])
            .build()
            .expect("valid USD-OIS discount curve");
        let model_curve = ModelDiscountCurve::new(&curve, as_of).expect("valid model curve");
        let params = HullWhiteParams::piecewise(
            0.05,
            vec![0.0, 2.0, 5.0, 10.0],
            vec![0.012, 0.010, 0.0085, 0.0075],
        )
        .expect("valid piecewise HW1F params");
        let periods: Vec<(f64, f64, f64, f64, f64)> = (0..80)
            .map(|i| {
                let t_fix = 0.25 * (i + 1) as f64;
                let t_end = t_fix + 0.25;
                (t_fix, t_fix, t_end, t_end, 0.25)
            })
            .collect();
        let strike = 0.04_f64;
        let df_fn = |t: f64| model_curve.get_df(t);

        let cap1 =
            hw1f_cap_floor_price(&params, &df_fn, &df_fn, &periods, strike, true).expect("20Y cap");
        let cap2 = hw1f_cap_floor_price(&params, &df_fn, &df_fn, &periods, strike, true)
            .expect("20Y cap repeat");
        let floor = hw1f_cap_floor_price(&params, &df_fn, &df_fn, &periods, strike, false)
            .expect("20Y floor");
        let swap_pv: f64 = periods
            .iter()
            .map(|&(_, t_start, t_end, _, tau)| {
                let p_s = model_curve.get_df(t_start).expect("df start");
                let p_e = model_curve.get_df(t_end).expect("df end");
                p_s - (1.0 + strike * tau) * p_e
            })
            .sum();
        assert!(cap1.is_finite() && cap1 > 0.0 && floor.is_finite() && floor > 0.0);
        assert!(
            ((cap1 - floor) - swap_pv).abs() < 1e-12,
            "HW1F cap-floor parity mismatch: {} vs {swap_pv}",
            cap1 - floor
        );
        assert_eq!(cap1.to_bits(), cap2.to_bits());

        b.iter(|| {
            black_box(
                hw1f_cap_floor_price(
                    black_box(&params),
                    &df_fn,
                    &df_fn,
                    black_box(&periods),
                    black_box(strike),
                    true,
                )
                .expect("bench: HW1F 20Y cap"),
            )
        });
    });

    group.finish();
}

fn bench_rates_hw1f_engines(c: &mut Criterion) {
    let mut group = c.benchmark_group("rates_hw1f_engines");

    // 1. mc_tarn_2048_20q
    group.throughput(Throughput::Elements(2_048));
    group.bench_function("mc_tarn_2048_20q", |b| {
        let as_of = time::macros::date!(2025 - 01 - 01);
        let rate = 0.03_f64;
        let curve = Arc::new(
            DiscountCurve::builder("USD-OIS")
                .base_date(as_of)
                .day_count(DayCount::Act365F)
                .interp(InterpStyle::LogLinear)
                .extrapolation(ExtrapolationPolicy::Extend)
                .knots([(0.0, 1.0), (10.0, (-10.0 * rate).exp())])
                .build()
                .expect("flat discount curve"),
        );
        let disc_trait: Arc<dyn Discounting> = Arc::clone(&curve) as Arc<dyn Discounting>;
        let model = FittedHullWhite::new(
            HullWhiteParams::constant(0.05, 0.015).expect("valid HW1F"),
            Arc::clone(&disc_trait),
            as_of,
        )
        .expect("fitted HW1F");

        let event_times: Vec<f64> = (1..=20).map(|i| 0.25 * i as f64).collect();
        let term_fwd = Hw1fTermForward::new(
            HullWhiteCalibrationParams::new(0.05, 0.015).expect("valid cal params"),
            curve.as_ref(),
            as_of,
        )
        .expect("term forward");
        let coeffs: Arc<[PeriodForwardCoeffs]> = event_times
            .iter()
            .map(|&t| term_fwd.period_coeffs(t, 0.25).expect("period coeffs"))
            .collect::<Vec<_>>()
            .into();

        let pricer = Hw1fMcPricer {
            model,
            terminal_time: 5.0,
            sampling_times: Vec::new(),
            event_times: event_times.clone(),
            config: Hw1fMcConfig {
                num_paths: 1_024,
                seed: 42,
                antithetic: true,
                min_steps_between_events: 4,
                basis_degree: 2,
                oos_lsmc: false,
            },
            currency: Currency::USD,
        };

        let est1 = pricer
            .price(|| TarnPayoff::new(Arc::clone(&coeffs)), None)
            .expect("HW1F MC TARN")
            .estimate;
        let est2 = pricer
            .price(|| TarnPayoff::new(Arc::clone(&coeffs)), None)
            .expect("HW1F MC TARN repeat")
            .estimate;
        assert_eq!(est1.num_paths, 1_024);
        assert_eq!(est1.num_simulated_paths, 2_048);
        assert_eq!(est1.mean.currency(), Currency::USD);
        assert!(
            est1.mean.amount().is_finite() && est1.stderr.expect("sampled HW1F estimate") > 0.0
        );
        assert!(est1.ci_95.expect("sampled HW1F estimate").0.amount() <= est1.mean.amount());
        assert!(est1.mean.amount() <= est1.ci_95.expect("sampled HW1F estimate").1.amount());
        assert!(est1.mean.amount() > 100.0 * (-rate * 5.0).exp() && est1.mean.amount() < 115.0);
        assert_eq!(est1.mean.amount().to_bits(), est2.mean.amount().to_bits());
        assert_eq!(
            est1.stderr.expect("sampled HW1F estimate").to_bits(),
            est2.stderr.expect("sampled HW1F estimate").to_bits()
        );
        assert_eq!(
            est1.ci_95
                .expect("sampled HW1F estimate")
                .0
                .amount()
                .to_bits(),
            est2.ci_95
                .expect("sampled HW1F estimate")
                .0
                .amount()
                .to_bits()
        );
        assert_eq!(
            est1.ci_95
                .expect("sampled HW1F estimate")
                .1
                .amount()
                .to_bits(),
            est2.ci_95
                .expect("sampled HW1F estimate")
                .1
                .amount()
                .to_bits()
        );

        // Deterministic-limit independent check (sigma = 1e-12).
        let det_model = FittedHullWhite::new(
            HullWhiteParams::constant(0.05, 1e-12).expect("det HW1F"),
            disc_trait,
            as_of,
        )
        .expect("det fitted HW1F");
        let det_fwd = Hw1fTermForward::new(
            HullWhiteCalibrationParams::new(0.05, 1e-12).expect("det cal"),
            curve.as_ref(),
            as_of,
        )
        .expect("det term fwd");
        let det_coeffs: Arc<[PeriodForwardCoeffs]> = event_times
            .iter()
            .map(|&t| det_fwd.period_coeffs(t, 0.25).expect("det coeffs"))
            .collect::<Vec<_>>()
            .into();
        let det_pricer = Hw1fMcPricer {
            model: det_model,
            terminal_time: 5.0,
            sampling_times: Vec::new(),
            event_times: event_times.clone(),
            config: Hw1fMcConfig {
                num_paths: 8,
                seed: 42,
                // Pair averaging cancels first-order noise at this tiny sigma.
                // The remaining sample interval would be narrower than one ULP.
                antithetic: false,
                min_steps_between_events: 4,
                basis_degree: 2,
                oos_lsmc: false,
            },
            currency: Currency::USD,
        };
        let det_est = det_pricer
            .price(|| TarnPayoff::new(Arc::clone(&det_coeffs)), None)
            .expect("det HW1F TARN")
            .estimate;
        let simple_fwd = (rate * 0.25).exp_m1() / 0.25;
        let cpn = 100.0 * (0.08 - 1.5 * simple_fwd).max(0.0) * 0.25;
        let mut expected_det = 0.0_f64;
        let mut acc = 0.0_f64;
        for (idx, &t) in event_times.iter().enumerate() {
            let df = (-rate * t).exp();
            if acc + cpn >= 15.0 {
                expected_det += ((15.0 - acc).max(0.0) + 100.0) * df;
                break;
            }
            expected_det += cpn * df;
            acc += cpn;
            if idx + 1 == event_times.len() {
                expected_det += 100.0 * df;
            }
        }
        assert!(
            (det_est.mean.amount() - expected_det).abs() < 1e-4,
            "deterministic TARN mismatch: {} vs {expected_det}",
            det_est.mean.amount()
        );

        b.iter(|| {
            black_box(
                black_box(&pricer)
                    .price(|| TarnPayoff::new(Arc::clone(black_box(&coeffs))), None)
                    .expect("bench: HW1F MC TARN")
                    .estimate,
            )
        });
    });

    // 2. lsmc_callable_2048_12q
    group.throughput(Throughput::Elements(4_096));
    group.bench_function("lsmc_callable_2048_12q", |b| {
        let as_of = time::macros::date!(2025 - 01 - 01);
        let rate = 0.03_f64;
        let curve = Arc::new(
            DiscountCurve::builder("USD-OIS")
                .base_date(as_of)
                .day_count(DayCount::Act365F)
                .interp(InterpStyle::LogLinear)
                .extrapolation(ExtrapolationPolicy::Extend)
                .knots([(0.0, 1.0), (10.0, (-10.0 * rate).exp())])
                .build()
                .expect("flat discount curve"),
        );
        let model = FittedHullWhite::new(
            HullWhiteParams::constant(0.05, 0.015).expect("valid HW1F"),
            curve as Arc<dyn Discounting>,
            as_of,
        )
        .expect("fitted HW1F");
        let event_times: Vec<f64> = (1..=13).map(|i| 0.25 * i as f64).collect();
        let exercise_times: Vec<f64> = (1..=12).map(|i| 0.25 * i as f64).collect();

        let pricer = Hw1fLsmcPricer {
            model,
            training_groups: 1_024,
            rank_tolerance: 1e-12,
            svd_iterations: 1_000,
            terminal_time: 3.25,
            sampling_times: Vec::new(),
            event_times,
            exercise_times,
            config: Hw1fMcConfig {
                num_paths: 1_024,
                seed: 42,
                antithetic: true,
                min_steps_between_events: 4,
                basis_degree: 2,
                oos_lsmc: false,
            },
            currency: Currency::USD,
        };

        let est1 = pricer
            .price(CallableNotePayoff::new, None)
            .expect("HW1F LSMC")
            .estimate;
        let est2 = pricer
            .price(CallableNotePayoff::new, None)
            .expect("HW1F LSMC repeat")
            .estimate;
        assert_eq!(est1.num_paths, 1_024);
        assert_eq!(est1.num_simulated_paths, 2_048);
        assert_eq!(est1.mean.currency(), Currency::USD);
        assert!(
            est1.mean.amount().is_finite() && est1.stderr.expect("sampled HW1F estimate") > 0.0
        );
        assert!(est1.ci_95.expect("sampled HW1F estimate").0.amount() <= est1.mean.amount());
        assert!(est1.mean.amount() <= est1.ci_95.expect("sampled HW1F estimate").1.amount());
        let v_straight: f64 = (1..=13)
            .map(|i| 1.25 * (-rate * 0.25 * i as f64).exp())
            .sum::<f64>()
            + 100.0 * (-rate * 3.25).exp();
        let v_first_call = (1.25 + 100.0) * (-rate * 0.25).exp();
        assert!(est1.mean.amount() > 90.0 && est1.mean.amount() < v_straight);
        assert!(
            est1.mean.amount() <= v_first_call + 6.0 * est1.stderr.expect("sampled HW1F estimate")
        );
        assert_eq!(est1.mean.amount().to_bits(), est2.mean.amount().to_bits());
        assert_eq!(
            est1.stderr.expect("sampled HW1F estimate").to_bits(),
            est2.stderr.expect("sampled HW1F estimate").to_bits()
        );
        assert_eq!(
            est1.ci_95
                .expect("sampled HW1F estimate")
                .0
                .amount()
                .to_bits(),
            est2.ci_95
                .expect("sampled HW1F estimate")
                .0
                .amount()
                .to_bits()
        );
        assert_eq!(
            est1.ci_95
                .expect("sampled HW1F estimate")
                .1
                .amount()
                .to_bits(),
            est2.ci_95
                .expect("sampled HW1F estimate")
                .1
                .amount()
                .to_bits()
        );

        b.iter(|| {
            black_box(
                black_box(&pricer)
                    .price(CallableNotePayoff::new, None)
                    .expect("bench: HW1F LSMC callable")
                    .estimate,
            )
        });
    });

    group.finish();
}

fn bench_rates_dtsm(c: &mut Criterion) {
    let mut group = c.benchmark_group("rates_dtsm");
    group.throughput(Throughput::Elements(250 * 10));

    group.bench_function("diebold_li_fit_250x10", |b| {
        let panel = build_dtsm_panel();

        let fit1 = DieboldLi::new(Some(0.7308))
            .expect("valid lambda")
            .fit(&panel)
            .expect("Diebold-Li fit");
        let fit2 = DieboldLi::new(Some(0.7308))
            .expect("valid lambda")
            .fit(&panel)
            .expect("Diebold-Li fit repeat");
        assert!(
            fit1.factors()
                .expect("factors")
                .r_squared_avg
                .is_some_and(|score| score > 0.95)
        );
        let phi1 = fit1.phi().expect("phi");
        let phi2 = fit2.phi().expect("phi repeat");
        let mu1 = fit1.long_run_mean().expect("mean solve").expect("fitted");
        let mu2 = fit2.long_run_mean().expect("mean solve").expect("fitted");
        let q1 = fit1.q_cov().expect("covariance").expect("fitted");
        assert!(phi1.iter().all(|v| v.is_finite()));
        assert!(mu1.iter().all(|v| v.is_finite()));
        assert!(q1.iter().all(|v| v.is_finite()));
        assert!(
            phi1.iter()
                .map(|v| v.to_bits())
                .eq(phi2.iter().map(|v| v.to_bits()))
        );
        assert!(
            mu1.iter()
                .map(|v| v.to_bits())
                .eq(mu2.iter().map(|v| v.to_bits()))
        );
        let fc = fit1.forecast(12).expect("12-step forecast");
        for ((&y, &lo), &hi) in fc.yields.iter().zip(&fc.lower_95).zip(&fc.upper_95) {
            assert!(y.is_finite() && lo.is_finite() && hi.is_finite() && lo <= y && y <= hi);
        }

        b.iter(|| {
            black_box(
                DieboldLi::new(Some(0.7308))
                    .expect("valid lambda")
                    .fit(black_box(&panel))
                    .expect("bench: Diebold-Li fit"),
            )
        });
    });

    group.bench_function("pca_fit_250x10", |b| {
        let panel = build_dtsm_panel();

        let pca1 = YieldPca::fit(&panel).expect("YieldPca fit");
        let pca2 = YieldPca::fit(&panel).expect("YieldPca fit repeat");
        assert_eq!(pca1.num_components(), 10);
        let ev1 = pca1.eigenvalues();
        let ev2 = pca2.eigenvalues();
        assert!(ev1[0] > 0.0);
        assert!(ev1.iter().all(|&v| v.is_finite() && v >= 0.0));
        assert!(ev1.windows(2).all(|w| w[0] + 1e-14 >= w[1]));
        let ve_sum: f64 = pca1.variance_explained().iter().sum();
        assert!((ve_sum - 1.0).abs() < 1e-12);
        let cum_last = *pca1.cumulative_variance().last().expect("nonempty cumvar");
        assert!((cum_last - 1.0).abs() < 1e-12);
        let load1 = pca1.loadings();
        let load2 = pca2.loadings();
        let ortho_err = (load1.transpose() * load1 - DMatrix::identity(10, 10))
            .abs()
            .max();
        assert!(
            ortho_err < 1e-11,
            "PCA loadings not orthonormal: {ortho_err:e}"
        );
        assert!(
            ev1.iter()
                .map(|v| v.to_bits())
                .eq(ev2.iter().map(|v| v.to_bits()))
        );
        assert!(
            load1
                .iter()
                .map(|v| v.to_bits())
                .eq(load2.iter().map(|v| v.to_bits()))
        );

        b.iter(|| black_box(YieldPca::fit(black_box(&panel)).expect("bench: YieldPca fit")));
    });

    group.finish();
}

criterion_group!(
    benches,
    bench_closed_form_batch,
    bench_closed_form_exotics,
    bench_rates_hull_white_analytic,
    bench_rates_hw1f_engines,
    bench_rates_dtsm
);
criterion_main!(benches);
