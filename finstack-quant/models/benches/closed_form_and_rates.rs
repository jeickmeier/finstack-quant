//! Benchmarks for closed-form option pricers and interest-rate models.
//!
//! Covers:
//! - Black-Scholes prices and Greeks for one expiry of 10, 25 and 50 strikes
//! - Black-Scholes implied volatility, Black-76 and Bachelier over 64 options
//! - Closed-form exotics (Asian with 12, 52 and 252 fixings, continuous barrier, lookback, quanto)
//! - Analytic Hull-White 1F bond options and quarterly caps of 5, 10 and 20 years
//! - Hull-White 1F term-forward observations and LSMC account-unit exercise (`Hw1fMcPricer`, `Hw1fLsmcPricer`)
//! - Dynamic term-structure models (`DieboldLi`, `YieldPca`) on 252, 1,260 and 2,520 days
//!
//! Rates cases use one rising 30-year discount curve of 25 knots. Inputs are
//! built inside the selected case, before timing.

use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::math::random::Pcg64Rng;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::BarrierType;
use finstack_quant_models::closed_form::{
    AsianPriceParams, AsianProjection, BarrierParams, IvControls, LookbackPriceParams, OptionModel,
    QuantoPriceParams, asian_option_price, bachelier_price, barrier_price, black76_price,
    bs_greeks_many, bs_price, bs_price_many, implied_vol, lookback_option_price,
    quanto_option_price,
};
use finstack_quant_models::monte_carlo::payoff::asian::AveragingMethod;
use finstack_quant_models::monte_carlo::traits::{PathState, Payoff, StateKey};
use finstack_quant_models::rates::clock::ModelDiscountCurve;
use finstack_quant_models::rates::dtsm::{DieboldLi, YieldPanel, YieldPca};
use finstack_quant_models::rates::hull_white::{
    HullWhiteParams, hw1f_cap_floor_price, hw1f_zcb_option_price,
};
use finstack_quant_models::rates::hw1f::{
    ExerciseBoundaryPayoff, FittedHullWhite, Hw1fLsmcPricer, Hw1fMcConfig, Hw1fMcPricer,
    Hw1fTermForward, PeriodForwardCoeffs, ShortRateBasis,
};
use finstack_quant_models::types::{OptionMarketParams, OptionType};
use nalgebra::DMatrix;
use std::hint::black_box;
use std::sync::Arc;

fn linspace(lo: f64, hi: f64, n: usize) -> Vec<f64> {
    (0..n)
        .map(|i| lo + (hi - lo) * i as f64 / (n - 1).max(1) as f64)
        .collect()
}

const AS_OF: Date = time::macros::date!(2025 - 01 - 01);

/// Discount factor on a zero curve that rises from 3% to 4.5%.
fn rising_df(t: f64) -> f64 {
    let zero = 0.045 - 0.015 * (-t / 4.0).exp();
    (-zero * t).exp()
}

/// 25 knots over 30 years.
fn discount_curve() -> DiscountCurve {
    DiscountCurve::builder("USD-OIS")
        .base_date(AS_OF)
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .knots(
            linspace(0.0, 30.0, 25)
                .into_iter()
                .map(|t| (t, rising_df(t))),
        )
        .build()
        .expect("valid USD-OIS discount curve")
}

/// Days of one, five and ten years of history.
const HISTORY_DAYS: [usize; 3] = [252, 1_260, 2_520];

/// Daily zero rates at ten tenors. Mean-reverting level, slope and curvature
/// drive the curve, and 0.5 bp of noise per tenor gives the panel full rank.
fn yield_panel(days: usize) -> YieldPanel {
    const DECAY: f64 = 0.7308;
    // Long-run mean, daily persistence and daily volatility of each factor.
    const FACTORS: [(f64, f64, f64); 3] = [
        (0.046, 0.99, 0.000_5),
        (-0.014, 0.985, 0.000_4),
        (-0.010, 0.97, 0.000_8),
    ];
    let tenors = vec![0.25, 0.5, 1.0, 2.0, 3.0, 5.0, 7.0, 10.0, 20.0, 30.0];
    let mut rng = Pcg64Rng::new(2020, 0);
    let mut factors = FACTORS.map(|(mean, _, _)| mean);
    let mut yields = DMatrix::zeros(days, tenors.len());
    for mut row in yields.row_iter_mut() {
        for (factor, (mean, persistence, vol)) in factors.iter_mut().zip(FACTORS) {
            let shock = rng.normal(0.0, vol).expect("normal draw");
            *factor = mean + persistence * (*factor - mean) + shock;
        }
        let [level, slope, curvature] = factors;
        for (rate, &tenor) in row.iter_mut().zip(&tenors) {
            let decayed = (-DECAY * tenor).exp();
            let slope_loading = (1.0 - decayed) / (DECAY * tenor);
            let noise = rng.normal(0.0, 0.000_05).expect("normal draw");
            *rate = level + slope * slope_loading + curvature * (slope_loading - decayed) + noise;
        }
    }
    YieldPanel::new(yields, tenors, None).expect("valid yield panel")
}

// Observe the raw production three-month forward at every event. The
// integrated TARN and callable range-accrual benchmarks live in
// valuations/exotics/benches/rate_exotics_pricing.rs.
#[derive(Clone)]
struct ForwardObservation {
    coeffs: Arc<[PeriodForwardCoeffs]>,
    index: usize,
    observed: Option<f64>,
}
impl ForwardObservation {
    fn new(coeffs: Arc<[PeriodForwardCoeffs]>) -> Self {
        Self {
            coeffs,
            index: 0,
            observed: None,
        }
    }
}

fn require_bank(state: &PathState) -> finstack_quant_core::Result<f64> {
    state
        .get(StateKey::BankAccount)
        .filter(|b| b.is_finite() && *b > 0.0)
        .ok_or_else(|| finstack_quant_core::Error::Validation("bank account required".into()))
}

impl Payoff for ForwardObservation {
    fn on_event(&mut self, state: &mut PathState) -> finstack_quant_core::Result<()> {
        require_bank(state)?;
        let short = state
            .get(StateKey::ShortRate)
            .filter(|r| r.is_finite())
            .ok_or_else(|| finstack_quant_core::Error::Validation("short rate required".into()))?;
        let coeff = self
            .coeffs
            .get(self.index)
            .ok_or_else(|| finstack_quant_core::Error::Validation("unexpected fixing".into()))?;
        self.observed = Some(coeff.simple_forward(short)?);
        self.index += 1;
        Ok(())
    }
    fn value(&self, currency: Currency) -> finstack_quant_core::Result<Money> {
        let observed = self
            .observed
            .filter(|_| self.index == self.coeffs.len())
            .ok_or_else(|| finstack_quant_core::Error::Validation("missing final fixing".into()))?;
        Money::new(observed, currency)
    }
    fn reset(&mut self) {
        self.observed = None;
        self.index = 0;
    }
}

// Supply only contractual amounts. The HW1F engine owns bank discounting,
// simulation, backward regression and the out-of-sample decision rule.
#[derive(Clone)]
struct FixedCashSchedule {
    scheduled: [Option<Money>; 13],
    exercise: Money,
    basis: ShortRateBasis,
}
impl FixedCashSchedule {
    fn new() -> Self {
        let mut scheduled = [None; 13];
        scheduled[12] = Some(Money::new(100.0, Currency::USD).expect("redemption"));
        Self {
            scheduled,
            exercise: Money::new(100.0, Currency::USD).expect("issuer settlement"),
            basis: ShortRateBasis::new(2).expect("quadratic basis"),
        }
    }
}
impl Payoff for FixedCashSchedule {
    fn on_event(&mut self, state: &mut PathState) -> finstack_quant_core::Result<()> {
        require_bank(state)?;
        Ok(())
    }
    fn value(&self, _currency: Currency) -> finstack_quant_core::Result<Money> {
        Err(finstack_quant_core::Error::Validation(
            "issuer schedule requires dated payments and exercise decisions".into(),
        ))
    }
    fn reset(&mut self) {}
}
impl ExerciseBoundaryPayoff for FixedCashSchedule {
    fn scheduled_cash(
        &self,
        event_idx: usize,
        _log_bank: f64,
        _currency: Currency,
    ) -> finstack_quant_core::Result<Option<Money>> {
        self.scheduled.get(event_idx).copied().ok_or_else(|| {
            finstack_quant_core::Error::Validation("unexpected payment event".into())
        })
    }

    fn intrinsic_at(
        &self,
        _exercise_idx: usize,
        _short_rate: f64,
        _currency: Currency,
    ) -> finstack_quant_core::Result<Money> {
        Ok(self.exercise)
    }
    fn continuation_basis(&self, _exercise_idx: usize, _t_years: f64, short_rate: f64) -> Vec<f64> {
        self.basis.row(short_rate)
    }
}

/// One-year at-the-money call. Batch cases replace its strike.
fn equity_call() -> OptionMarketParams {
    OptionMarketParams {
        spot: 100.0,
        strike: 100.0,
        rate: 0.05,
        dividend_yield: 0.02,
        volatility: 0.20,
        time_to_expiry: 1.0,
        option_type: OptionType::Call,
    }
}

fn bench_closed_form_batch(c: &mut Criterion) {
    let mut group = c.benchmark_group("closed_form_batch");

    // A call and a put at every strike of one expiry.
    for n in [10_usize, 25, 50] {
        group.throughput(Throughput::Elements(2 * n as u64));
        group.bench_with_input(BenchmarkId::new("bs_price_many", n), &n, |b, &n| {
            let strikes = linspace(70.0, 130.0, n);
            let call_mkt = equity_call();
            let put_mkt = OptionMarketParams {
                option_type: OptionType::Put,
                ..call_mkt.clone()
            };
            for market in [&call_mkt, &put_mkt] {
                let prices = bs_price_many(market, None, Some(&strikes)).expect("BS prices");
                assert_eq!(prices.len(), n);
            }

            b.iter(|| {
                let c_out = bs_price_many(black_box(&call_mkt), None, Some(black_box(&strikes)))
                    .expect("bench: BS calls");
                let p_out = bs_price_many(black_box(&put_mkt), None, Some(black_box(&strikes)))
                    .expect("bench: BS puts");
                black_box((c_out, p_out))
            });
        });

        group.bench_with_input(BenchmarkId::new("bs_greeks_many", n), &n, |b, &n| {
            let strikes = linspace(70.0, 130.0, n);
            let call_mkt = equity_call();
            let put_mkt = OptionMarketParams {
                option_type: OptionType::Put,
                ..call_mkt.clone()
            };
            for market in [&call_mkt, &put_mkt] {
                let greeks =
                    bs_greeks_many(market, None, Some(&strikes), DEFAULT_THETA_DAYS_PER_YEAR)
                        .expect("BS Greeks");
                assert_eq!(greeks.len(), n);
                assert!(greeks.iter().all(|g| g.is_some_and(|g| g.is_valid())));
            }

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
    }

    // The volatility rises from 16% to 32% with the strike.
    group.throughput(Throughput::Elements(64));
    group.bench_function("bs_implied_vol_64", |b| {
        let market = equity_call();
        let quotes: Vec<(f64, f64, bool)> = linspace(75.0, 125.0, 64)
            .into_iter()
            .zip(linspace(0.16, 0.32, 64))
            .enumerate()
            .map(|(i, (strike, volatility))| {
                let is_call = i % 2 == 0;
                let price = bs_price(&OptionMarketParams {
                    strike,
                    volatility,
                    option_type: if is_call {
                        OptionType::Call
                    } else {
                        OptionType::Put
                    },
                    ..market.clone()
                })
                .expect("BS quote");
                (strike, price, is_call)
            })
            .collect();
        let controls = IvControls::new(5.0, 1e-15, 150, 0.0, 1e-9).expect("controls");
        let solve = |xs: &[(f64, f64, bool)]| -> Vec<f64> {
            xs.iter()
                .map(|&(strike, price, is_call)| {
                    implied_vol(
                        &OptionModel::BlackScholes {
                            spot: market.spot,
                            strike,
                            rate: market.rate,
                            div_yield: market.dividend_yield,
                            expiry: market.time_to_expiry,
                            is_call,
                            theta_days_per_year: None,
                        },
                        price,
                        &controls,
                    )
                    .expect("BS IV")
                })
                .collect()
        };

        b.iter(|| black_box(solve(black_box(&quotes))));
    });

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

        b.iter(|| black_box(eval(black_box(&strikes))));
    });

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

        b.iter(|| black_box(eval(black_box(&strikes))));
    });

    group.finish();
}

fn bench_closed_form_exotics(c: &mut Criterion) {
    let mut group = c.benchmark_group("closed_form_exotics");

    // Monthly, weekly and daily averaging over one year.
    for n in [12_usize, 52, 252] {
        group.throughput(Throughput::Elements(n as u64));
        for (name, averaging) in [
            ("asian_geom", AveragingMethod::Geometric),
            ("asian_tw", AveragingMethod::Arithmetic),
        ] {
            group.bench_function(format!("{name}_{n}"), |b| {
                let market = equity_call();
                let carry = market.rate - market.dividend_yield;
                let params = AsianPriceParams {
                    strike: market.strike,
                    option_type: market.option_type,
                    averaging,
                    volatility: market.volatility,
                    payment_time: market.time_to_expiry,
                    payment_df: (-market.rate * market.time_to_expiry).exp(),
                    observed_fixings: vec![],
                    projected_fixings: (1..=n)
                        .map(|i| {
                            let time = i as f64 / n as f64;
                            AsianProjection {
                                time,
                                forward: market.spot * (carry * time).exp(),
                            }
                        })
                        .collect(),
                };

                b.iter(|| {
                    black_box(asian_option_price(black_box(&params)).expect("Asian benchmark"))
                });
            });
        }
    }

    group.throughput(Throughput::Elements(64));
    group.bench_function("barrier_64", |b| {
        let spot = 100.0_f64;
        let t = 1.0_f64;
        let rate = 0.05_f64;
        let div = 0.02_f64;
        let vol = 0.20_f64;
        let strikes = linspace(85.0, 115.0, 8);
        let specs: Vec<(BarrierParams,f64, BarrierType, OptionType)> = strikes
            .iter()
            .flat_map(|&k| {
                let down = BarrierParams::new(spot, 80.0, t, rate, div, vol).unwrap();
                let up = BarrierParams::new(spot, 125.0, t, rate, div, vol).unwrap();
                [
                    (down,k, BarrierType::DownAndOut, OptionType::Call),
                    (down,k, BarrierType::DownAndIn, OptionType::Call),
                    (down,k, BarrierType::DownAndOut, OptionType::Put),
                    (down,k, BarrierType::DownAndIn, OptionType::Put),
                    (up,k, BarrierType::UpAndOut, OptionType::Call),
                    (up,k, BarrierType::UpAndIn, OptionType::Call),
                    (up,k, BarrierType::UpAndOut, OptionType::Put),
                    (up,k, BarrierType::UpAndIn, OptionType::Put),
                ]
            })
            .collect();

        let eval = |xs: &[(BarrierParams,f64, BarrierType, OptionType)]| -> Vec<f64> {
            xs.iter()
                .map(|&(p,k,bt,ot)| barrier_price(&p,k,bt,ot).unwrap())
                .collect()
        };

        assert_eq!(eval(&specs).len(), 64);

        b.iter(|| black_box(eval(black_box(&specs))));
    });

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
                for (strike, option_type, extremum) in [
                    (Some(k), OptionType::Call, s_max),
                    (Some(k), OptionType::Put, s_min),
                    (None, OptionType::Call, s_min),
                    (None, OptionType::Put, s_max),
                ] {
                    out.push(
                        lookback_option_price(&LookbackPriceParams {
                            spot,
                            strike,
                            option_type,
                            extremum,
                            time: t,
                            carry: r - q,
                            discount: (-r * t).exp(),
                            volatility: vol,
                        })
                        .unwrap(),
                    );
                }
            }
            out
        };

        assert_eq!(eval(&tuples).len(), 64);

        b.iter(|| black_box(eval(black_box(&tuples))));
    });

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
                    ..call_mkt
                };
                out.push(quanto_option_price(&call_mkt, r_for, vol_fx, rho).expect("quanto call"));
                out.push(quanto_option_price(&put_mkt, r_for, vol_fx, rho).expect("quanto put"));
            }
            out
        };

        b.iter(|| black_box(eval(black_box(&strikes))));
    });

    group.finish();
}

fn bench_rates_hull_white_analytic(c: &mut Criterion) {
    let mut group = c.benchmark_group("rates_hull_white_analytic");

    // A call and a put on 32 bonds: expiries to 8 years, bond terms from 2 to 10
    // years and strikes within 5% of the forward price.
    group.throughput(Throughput::Elements(64));
    group.bench_function("bond_option_64", |b| {
        let model = HullWhiteParams::constant(0.05, 0.012).expect("constant model");
        let cases: Vec<(f64, f64, f64, f64, f64)> = linspace(0.5, 8.0, 32)
            .into_iter()
            .enumerate()
            .map(|(i, expiry)| {
                let maturity = expiry + 2.0 + 8.0 * (i % 4) as f64 / 3.0;
                let (p0_exp, p0_mat) = (rising_df(expiry), rising_df(maturity));
                let moneyness = 0.95 + 0.1 * (i % 8) as f64 / 7.0;
                (
                    expiry,
                    maturity,
                    p0_exp,
                    p0_mat,
                    moneyness * p0_mat / p0_exp,
                )
            })
            .collect();
        let eval = |xs: &[(f64, f64, f64, f64, f64)]| -> Vec<f64> {
            let mut out = Vec::with_capacity(xs.len() * 2);
            for &(expiry, maturity, p0_exp, p0_mat, strike) in xs {
                let vol = model
                    .bond_vol(0.0, expiry, maturity)
                    .expect("bond volatility");
                out.push(
                    hw1f_zcb_option_price(p0_exp, p0_mat, strike, vol, true).expect("bond call"),
                );
                out.push(
                    hw1f_zcb_option_price(p0_exp, p0_mat, strike, vol, false).expect("bond put"),
                );
            }
            out
        };

        b.iter(|| black_box(eval(black_box(&cases))));
    });

    // Quarterly caps, first reset after three months.
    for years in [5_usize, 10, 20] {
        let quarters = 4 * years;
        group.throughput(Throughput::Elements(quarters as u64));
        group.bench_function(format!("cap_{years}y_{quarters}q"), |b| {
            let curve = discount_curve();
            let model_curve = ModelDiscountCurve::new(&curve, AS_OF).expect("valid model curve");
            let params = HullWhiteParams::piecewise(
                0.05,
                vec![0.0, 2.0, 5.0, 10.0],
                vec![0.012, 0.010, 0.0085, 0.0075],
            )
            .expect("valid piecewise HW1F params");
            let periods: Vec<(f64, f64, f64, f64, f64)> = (0..quarters)
                .map(|i| {
                    let t_fix = 0.25 * (i + 1) as f64;
                    let t_end = t_fix + 0.25;
                    (t_fix, t_fix, t_end, t_end, 0.25)
                })
                .collect();
            let strike = 0.04_f64;
            let df_fn = |t: f64| model_curve.get_df(t);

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
                    .expect("bench: HW1F cap"),
                )
            });
        });
    }

    group.finish();
}

fn bench_rates_hw1f_engines(c: &mut Criterion) {
    let mut group = c.benchmark_group("rates_hw1f_engines");

    // 1,024 antithetic pairs.
    group.throughput(Throughput::Elements(2_048));
    group.bench_function("mc_forwards_2048_20q", |b| {
        let curve = Arc::new(discount_curve());
        let disc_trait: Arc<dyn Discounting> = Arc::clone(&curve) as Arc<dyn Discounting>;
        let model = FittedHullWhite::new(
            HullWhiteParams::constant(0.05, 0.015).expect("valid HW1F"),
            disc_trait,
            AS_OF,
        )
        .expect("fitted HW1F");

        let event_times: Vec<f64> = (1..=20).map(|i| 0.25 * i as f64).collect();
        let term_fwd = Hw1fTermForward::new(
            HullWhiteParams::constant(0.05, 0.015).expect("valid cal params"),
            curve.as_ref(),
            AS_OF,
        )
        .expect("term forward");
        let coeffs: Arc<[PeriodForwardCoeffs]> = event_times
            .iter()
            .map(|&t| {
                term_fwd
                    .period_coeffs(t, t + 0.25, 0.25)
                    .expect("period coeffs")
            })
            .collect::<Vec<_>>()
            .into();

        let pricer = Hw1fMcPricer {
            model,
            terminal_time: 5.0,
            sampling_times: Vec::new(),
            event_times,
            config: Hw1fMcConfig {
                num_paths: 1_024,
                seed: 42,
                antithetic: true,
                min_steps_between_events: 4,
                basis_degree: 2,
                oos_lsmc: false,
            }
            .sampling(),
            currency: Currency::USD,
        };

        let estimate = pricer
            .price(|| ForwardObservation::new(Arc::clone(&coeffs)), None)
            .expect("HW1F MC forward")
            .estimate;
        assert_eq!(estimate.num_paths, 1_024);
        assert_eq!(estimate.num_simulated_paths, 2_048);
        assert_eq!(estimate.mean.currency(), Currency::USD);

        b.iter(|| {
            black_box(
                black_box(&pricer)
                    .price(
                        || ForwardObservation::new(Arc::clone(black_box(&coeffs))),
                        None,
                    )
                    .expect("bench: HW1F MC forward")
                    .estimate,
            )
        });
    });

    // 1,024 antithetic pairs to fit the policy and 1,024 to value it.
    group.throughput(Throughput::Elements(4_096));
    group.bench_function("lsmc_account_units_2048_12q_rising_curve", |b| {
        let model = FittedHullWhite::new(
            HullWhiteParams::constant(0.05, 0.015).expect("valid HW1F"),
            Arc::new(discount_curve()) as Arc<dyn Discounting>,
            AS_OF,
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
            }
            .sampling(),
            currency: Currency::USD,
        };

        let estimate = pricer
            .price(AccountUnits::new, None)
            .expect("HW1F LSMC")
            .estimate;
        assert_eq!(estimate.num_paths, 1_024);
        assert_eq!(estimate.num_simulated_paths, 2_048);
        assert_eq!(estimate.mean.currency(), Currency::USD);

        b.iter(|| {
            black_box(
                black_box(&pricer)
                    .price(FixedCashSchedule::new, None)
                    .expect("bench: HW1F LSMC callable")
                    .estimate,
            )
        });
    });

    group.finish();
}

fn bench_rates_dtsm(c: &mut Criterion) {
    let mut group = c.benchmark_group("rates_dtsm");

    for days in HISTORY_DAYS {
        group.throughput(Throughput::Elements(days as u64 * 10));

        group.bench_function(format!("diebold_li_fit_{days}x10"), |b| {
            let panel = yield_panel(days);
            let fit = DieboldLi::new(Some(0.7308))
                .expect("valid lambda")
                .fit(&panel)
                .expect("Diebold-Li fit");
            let phi = fit.phi().expect("phi");
            let mean = fit.long_run_mean().expect("mean solve").expect("fitted");
            let q_cov = fit.q_cov().expect("covariance").expect("fitted");
            assert!(phi.iter().all(|v| v.is_finite()));
            assert!(mean.iter().all(|v| v.is_finite()));
            assert!(q_cov.iter().all(|v| v.is_finite()));

            b.iter(|| {
                black_box(
                    DieboldLi::new(Some(0.7308))
                        .expect("valid lambda")
                        .fit(black_box(&panel))
                        .expect("bench: Diebold-Li fit"),
                )
            });
        });

        group.bench_function(format!("pca_fit_{days}x10"), |b| {
            let panel = yield_panel(days);
            let pca = YieldPca::fit(&panel).expect("YieldPca fit");
            assert_eq!(pca.num_components(), 10);

            b.iter(|| black_box(YieldPca::fit(black_box(&panel)).expect("bench: YieldPca fit")));
        });
    }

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
