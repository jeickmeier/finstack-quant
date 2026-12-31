//! Benchmarks for closed-form option pricers and interest-rate models.
//!
//! Covers:
//! - Black-Scholes, Black-76, and Bachelier batch pricing, Greeks, and implied volatility
//! - Closed-form exotics (discrete geometric and arithmetic Asian, continuous barrier, lookback, quanto)
//! - Analytic Hull-White 1F ZCB options and 20Y quarterly cap/floor
//! - Hull-White 1F term-forward observations and LSMC fixed-cash exercise (`Hw1fMcPricer`, `Hw1fLsmcPricer`)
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

fn check_vec_bitwise_eq(a: &[f64], b: &[f64]) {
    assert_eq!(a.len(), b.len());
    assert!(
        a.iter()
            .map(|v| v.to_bits())
            .eq(b.iter().map(|v| v.to_bits())),
        "benchmark output must repeat bit-for-bit"
    );
}

// QuantLib 1.43 Black, Bachelier, analytic barrier, European Greeks,
// quanto-adjusted Black and Hull-White bond-option grids. Greeks use
// per-day theta and per-percentage-point vega/rhos. Lookbacks use a
// 96-node integral of the reflected Brownian maximum/minimum tails.
#[derive(serde::Deserialize)]
struct References {
    call: Vec<[f64; 7]>,
    put: Vec<[f64; 7]>,
    iv: Vec<(f64, f64, bool, f64)>,
    black: Vec<f64>,
    bach: Vec<f64>,
    quanto: Vec<f64>,
    barriers: Vec<f64>,
    lookback: Vec<f64>,
    asian: Vec<[f64; 2]>,
    hw: Vec<(f64, f64, f64, f64, f64)>,
    hw_prices: Vec<f64>,
}
fn reference() -> References {
    serde_json::from_str(include_str!("support/closed.json")).expect("independent price grids")
}

fn check_prices(prices: &[f64], targets: &[f64], tolerance: f64) {
    assert_eq!(prices.len(), targets.len());
    for (value, target) in prices.iter().zip(targets) {
        assert!(
            (value - target).abs() < tolerance,
            "price {value} vs {target}"
        );
    }
}

#[derive(serde::Deserialize)]
struct Panel {
    levels: Vec<f64>,
    eigenvalues: Vec<f64>,
    shares: Vec<f64>,
}

fn yields() -> Panel {
    // Offline 250x10 Nelson-Siegel panel with lambda=.7308. PCA
    // controls use NumPy eigvalsh of the first-difference covariance.
    serde_json::from_str(include_str!("support/yield_panel.json")).expect("historical yields")
}

fn build_dtsm_panel() -> YieldPanel {
    let tenors = vec![0.25, 0.5, 1.0, 2.0, 3.0, 5.0, 7.0, 10.0, 20.0, 30.0];
    let data = DMatrix::from_row_slice(250, 10, &yields().levels);
    YieldPanel::new(data, tenors, None).expect("valid 250x10 YieldPanel")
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
        let controls = reference();
        assert_eq!(calls.len(), 128);
        assert_eq!(puts.len(), 128);
        for (values, targets) in [(&calls, &controls.call), (&puts, &controls.put)] {
            assert_eq!(values.len(), targets.len());
            for (got, row) in values.iter().zip(targets) {
                assert!((got - row[0]).abs() < 1e-11);
            }
        }
        let atm_c = bs_price_many(&call_mkt, None, Some(&[spot])).expect("BS ATM call")[0];
        let atm_p = bs_price_many(&put_mkt, None, Some(&[spot])).expect("BS ATM put")[0];
        assert!((atm_c - 9.227_005_508_154_061).abs() < 1e-10);
        assert!((atm_p - 6.330_080_627_549_918).abs() < 1e-10);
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

        let cg1 = bs_greeks_many(&call_mkt, None, Some(&strikes)).expect("BS call greeks");
        let pg1 = bs_greeks_many(&put_mkt, None, Some(&strikes)).expect("BS put greeks");
        let cg2 = bs_greeks_many(&call_mkt, None, Some(&strikes)).expect("BS call greeks repeat");
        let pg2 = bs_greeks_many(&put_mkt, None, Some(&strikes)).expect("BS put greeks repeat");
        let controls = reference();
        assert_eq!(cg1.len(), controls.call.len());
        assert_eq!(pg1.len(), controls.put.len());
        for (i, (((c_opt, p_opt), c_rep), p_rep)) in
            cg1.iter().zip(&pg1).zip(&cg2).zip(&pg2).enumerate()
        {
            let cg = c_opt.expect("call greeks regular domain");
            let pg = p_opt.expect("put greeks regular domain");
            let cr = c_rep.expect("call greeks repeat");
            let pr = p_rep.expect("put greeks repeat");
            assert!(cg.is_valid() && pg.is_valid());
            for (greeks, row) in [(cg, controls.call[i]), (pg, controls.put[i])] {
                check_prices(
                    &[
                        greeks.get_delta(),
                        greeks.get_gamma(),
                        greeks.get_vega(),
                        greeks.get_theta(),
                        greeks.get_rho_r(),
                        greeks.get_rho_q(),
                    ],
                    &row[1..],
                    1e-12,
                );
            }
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
        let atm = bs_greeks_many(&call_mkt, None, Some(&[100.0])).expect("ATM Greeks")[0]
            .expect("regular domain");
        assert!((atm.get_delta() - 0.586_851_146_134_764_9).abs() < 1e-12);
        assert!((atm.get_vega() - 37.901_157_510_017_42).abs() < 1e-12);
        b.iter(|| {
            let c_out = bs_greeks_many(black_box(&call_mkt), None, Some(black_box(&strikes)))
                .expect("bench: BS call greeks");
            let p_out = bs_greeks_many(black_box(&put_mkt), None, Some(black_box(&strikes)))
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
        let items = reference().iv;
        assert_eq!(items.len(), 64);
        let controls = IvControls::new(5.0, 1e-15, 150, 0.0, 1e-9).expect("controls");
        let solve = |xs: &[(f64, f64, bool, f64)]| -> Vec<f64> {
            xs.iter()
                .map(|&(k, px, opt, _)| {
                    implied_vol(
                        &OptionModel::BlackScholes {
                            spot,
                            strike: k,
                            rate,
                            div_yield: div,
                            expiry: t,
                            is_call: opt,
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
        check_prices(&out1, &reference().black, 1e-12);
        let atm_b76_ref = 8.759_062_508_463_362;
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
        check_prices(&out1, &reference().bach, 1e-13);
        let atm_bach_ref = 0.004_231_421_876_608_172;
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
            let controls = reference();
            assert_eq!(controls.asian.len(), 252);
            let fixture = |rows: &[[f64; 2]]| AsianPriceParams {
                strike: market.strike,
                option_type: market.option_type,
                averaging,
                volatility: market.volatility,
                payment_time: market.time_to_expiry,
                payment_df: 0.951_229_424_500_714,
                observed_fixings: vec![],
                projected_fixings: rows
                    .iter()
                    .map(|&[time, forward]| AsianProjection { time, forward })
                    .collect(),
            };
            let single =
                asian_option_price(&fixture(&controls.asian[251..])).expect("single Asian fixing");
            assert!((single - 9.227_005_508_154_061).abs() < 1e-12);
            let vanilla = bs_price(&market).expect("BS call");
            assert!((single - vanilla).abs() < 1e-12);

            let params = fixture(&controls.asian);
            let price = asian_option_price(&params).expect("Asian benchmark");
            assert_eq!(
                price.to_bits(),
                asian_option_price(&params)
                    .expect("Asian benchmark replay")
                    .to_bits()
            );
            assert!(price > 0.0 && price < vanilla);

            // Offline Gaussian log-average and first two arithmetic
            // moments from the 252x252 covariance matrix, priced by QuantLib.
            let expected = match averaging {
                AveragingMethod::Geometric => 5.002_015_851_972_226,
                AveragingMethod::Arithmetic => 5.210_536_038_691_15,
            };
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

        let out1 = eval(&specs);
        let out2 = eval(&specs);
        assert_eq!(out1.len(), 64);
        check_prices(&out1,&reference().barriers,1e-11);
        let atm_down = BarrierParams::new(spot, 80.0, t, rate, div, vol).unwrap();
        let c_di_ref=0.093_699_071_655_927_96;
        let c_do_ref=9.133_306_436_498_124;
        let c_di_got = barrier_price(&atm_down,100.,BarrierType::DownAndIn, OptionType::Call).unwrap();
        let c_do_got = barrier_price(&atm_down,100.,BarrierType::DownAndOut, OptionType::Call).unwrap();
        assert!(c_di_ref > 0.01 && c_do_ref > 5.0);
        assert!(
            (c_di_got - c_di_ref).abs() < 1e-10 && (c_do_got - c_do_ref).abs() < 1e-10,
            "Reiner-Rubinstein down call mismatch: DI={c_di_got} vs {c_di_ref}, DO={c_do_got} vs {c_do_ref}"
        );
        let atm_up = BarrierParams::new(spot, 125.0, t, rate, div, vol).unwrap();
        let p_ui_ref=0.077_317_880_674_496_74;
        let p_uo_ref=6.252_762_746_875_409;
        let p_ui_got = barrier_price(&atm_up,100.,BarrierType::UpAndIn, OptionType::Put).unwrap();
        let p_uo_got = barrier_price(&atm_up,100.,BarrierType::UpAndOut, OptionType::Put).unwrap();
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

        let out1 = eval(&tuples);
        let out2 = eval(&tuples);
        assert_eq!(out1.len(), 64);
        check_prices(&out1, &reference().lookback, 1e-8);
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
                for option_type in [OptionType::Call, OptionType::Put] {
                    out.push(
                        quanto_option_price(&QuantoPriceParams {
                            spot,
                            strike: k,
                            time: t,
                            volatility: vol_s,
                            fx_volatility: vol_fx,
                            correlation: rho,
                            option_type,
                            foreign_log_carry: (r_for - div) * t,
                            payment_df: (-r_dom * t).exp(),
                        })
                        .unwrap(),
                    );
                }
            }
            out
        };

        let out1 = eval(&strikes);
        let out2 = eval(&strikes);
        check_prices(&out1, &reference().quanto, 1e-11);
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
        let q_limit = quanto_option_price(&QuantoPriceParams {
            spot,
            strike: spot,
            time: t,
            volatility: vol_s,
            fx_volatility: vol_fx,
            correlation: 0.,
            option_type: OptionType::Call,
            foreign_log_carry: 0.035,
            payment_df: 0.951229424500714,
        })
        .unwrap();
        assert!((q_limit - bs_atm).abs() < 1e-11);
        assert!((q_limit - 9.523_537_533_277_045).abs() < 1e-11);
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
        let kappa = 0.05_f64;
        let sigma = 0.012_f64;
        let model = HullWhiteParams::constant(kappa, sigma).expect("constant model");
        let controls=reference();
        let cases=controls.hw;
        assert_eq!(cases.len(),32);
        let eval = |xs: &[(f64, f64, f64, f64, f64)]| -> Vec<f64> {
            let mut out = Vec::with_capacity(xs.len() * 2);
            for &(expiry, maturity, p0_exp, p0_mat, strike) in xs {
                let vol = model.bond_vol(0.0, expiry, maturity).expect("bond volatility");
                out.push(hw1f_zcb_option_price(p0_exp, p0_mat, strike, vol, true).expect("bond call"));
                out.push(hw1f_zcb_option_price(p0_exp, p0_mat, strike, vol, false).expect("bond put"));
            }
            out
        };

        let out1 = eval(&cases);
        let out2 = eval(&cases);
        check_prices(&out1,&controls.hw_prices,1e-13);
        let atm_p0_exp=0.932_393_819_905_948_3;
        let atm_p0_mat=0.839_457_020_769_207_4;
        let atm_strike=0.900_324_522_586_265_6;
        let atm_vol=model.bond_vol(0.0,2.0,5.0).expect("bond volatility");
        assert!((atm_vol-0.045_009_019_757_892_65).abs()<1e-13);
        let expected_atm_bond_opt=0.015_072_018_866_133_24;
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
                (5.0, 0.839_457_020_769_207_4),
                (10.0, 0.683_861_409_212_355_8),
                (25.0, 0.367_879_441_171_442_33),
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
        // Independent 80 caplet/floorlet strip. Piecewise OU variances
        // integrated to each reset, QuantLib Black on the discount ratio.
        assert!((cap1 - 0.112_929_960_317_278_23).abs() < 1e-12);
        assert!((floor - 0.120_492_948_933_232_17).abs() < 1e-12);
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

    // 1. mc_forwards_2048_20q
    group.throughput(Throughput::Elements(2_048));
    group.bench_function("mc_forwards_2048_20q", |b| {
        let as_of = time::macros::date!(2025 - 01 - 01);
        let curve = Arc::new(
            DiscountCurve::builder("USD-OIS")
                .base_date(as_of)
                .day_count(DayCount::Act365F)
                .interp(InterpStyle::LogLinear)
                .extrapolation(ExtrapolationPolicy::Extend)
                .knots([(0.0, 1.0), (10.0, 0.740_818_220_681_717_9)])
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
            HullWhiteParams::constant(0.05, 0.015).expect("valid cal params"),
            curve.as_ref(),
            as_of,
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
            event_times: event_times.clone(),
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

        let est1 = pricer
            .price(|| ForwardObservation::new(Arc::clone(&coeffs)), None)
            .expect("HW1F MC forward")
            .estimate;
        let est2 = pricer
            .price(|| ForwardObservation::new(Arc::clone(&coeffs)), None)
            .expect("HW1F MC forward repeat")
            .estimate;
        assert_eq!(est1.num_paths, 1_024);
        assert_eq!(est1.num_simulated_paths, 2_048);
        assert_eq!(est1.mean.currency(), Currency::USD);
        assert!(
            est1.mean.amount().is_finite() && est1.stderr.expect("sampled HW1F estimate") > 0.0
        );
        assert!(est1.ci_95.expect("sampled HW1F estimate").0.amount() <= est1.mean.amount());
        assert!(est1.mean.amount() <= est1.ci_95.expect("sampled HW1F estimate").1.amount());
        // Gaussian exponential moment for the last quarterly forward.
        // 1,024 antithetic pairs and four substeps per quarter.
        assert!((est1.mean.amount() - 0.032_538_314_438_167_15).abs() < 0.000_05);
        assert!(est1.stderr.expect("forward SE") < 0.000_009);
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
            HullWhiteParams::constant(0.05, 1e-12).expect("det cal"),
            curve.as_ref(),
            as_of,
        )
        .expect("det term fwd");
        let det_coeffs: Arc<[PeriodForwardCoeffs]> = event_times
            .iter()
            .map(|&t| {
                det_fwd
                    .period_coeffs(t, t + 0.25, 0.25)
                    .expect("det coeffs")
            })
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
            }
            .sampling(),
            currency: Currency::USD,
        };
        let det_est = det_pricer
            .price(|| ForwardObservation::new(Arc::clone(&det_coeffs)), None)
            .expect("deterministic HW1F forward")
            .estimate;
        // Flat 3% continuous to three-month simple at vanishing sigma.
        assert!((det_est.mean.amount() - 0.030_112_781_778_135_755).abs() < 1e-10);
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

    // 2. lsmc_fixed_cash_2048_12q
    group.throughput(Throughput::Elements(4_096));
    group.bench_function("lsmc_fixed_cash_2048_12q", |b| {
        let as_of = time::macros::date!(2025 - 01 - 01);
        let curve = Arc::new(
            DiscountCurve::builder("USD-OIS")
                .base_date(as_of)
                .day_count(DayCount::Act365F)
                .interp(InterpStyle::LogLinear)
                .extrapolation(ExtrapolationPolicy::Extend)
                .knots([(0.0, 1.0), (10.0, 0.740_818_220_681_717_9)])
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
            }
            .sampling(),
            currency: Currency::USD,
        };

        let est1 = pricer
            .price(FixedCashSchedule::new, None)
            .expect("HW1F LSMC")
            .estimate;
        let est2 = pricer
            .price(FixedCashSchedule::new, None)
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
        // Independent Gaussian backward induction with 128 Hermite nodes and
        // 14,001 centered-rate grid points. An independent 240k-path policy
        // replay gave 90.6015 (unpaired path SD 4.128). Keep the existing
        // allowances for finite training and sampling error.
        assert!((est1.mean.amount() - 90.605_943_085_680_22).abs() < 0.41);
        assert!(est1.stderr.expect("LSMC SE") < 0.09);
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
    group.throughput(Throughput::Elements(250 * 10));

    group.bench_function("diebold_li_fit_250x10", |b| {
        let panel = build_dtsm_panel();

        let fit1 = DieboldLi::new(0.7308)
            .expect("valid lambda")
            .fit(&panel, "indexed")
            .expect("Diebold-Li fit");
        let fit2 = DieboldLi::new(0.7308)
            .expect("valid lambda")
            .fit(&panel, "indexed")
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
                DieboldLi::new(0.7308)
                    .expect("valid lambda")
                    .fit(black_box(&panel), "indexed")
                    .expect("bench: Diebold-Li fit"),
            )
        });
    });

    group.bench_function("pca_fit_250x10", |b| {
        let panel = build_dtsm_panel();

        let pca1 = YieldPca::fit(&panel, "indexed").expect("YieldPca fit");
        let pca2 = YieldPca::fit(&panel, "indexed").expect("YieldPca fit repeat");
        // Independent NumPy SVD of the centered 249 x 10 differences gives
        // s[4]=0.00349424, s[5]=1.01021e-16. Only five axes clear the
        // dimension-scaled cutoff. The full covariance references are unchanged.
        assert_eq!(pca1.num_components(), 5);
        let ev1 = pca1.eigenvalues().expect("panel variances");
        let ev2 = pca2.eigenvalues().expect("panel variances");
        assert!(ev1[0] > 0.0);
        assert!(ev1.iter().all(|&v| v.is_finite() && v >= 0.0));
        assert!(ev1.windows(2).all(|w| w[0] + 1e-14 >= w[1]));
        let controls = yields();
        check_prices(&ev1, &controls.eigenvalues[..5], 1e-14);
        check_prices(pca1.variance_explained(), &controls.shares[..5], 1e-12);
        let cum_last = *pca1.cumulative_variance().last().expect("nonempty cumvar");
        assert!((cum_last - 1.0).abs() < 1e-12);
        let load1 = pca1.loadings();
        let load2 = pca2.loadings();
        assert!(load1.is_orthogonal(1e-11));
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

        b.iter(|| {
            black_box(YieldPca::fit(black_box(&panel), "indexed").expect("bench: YieldPca fit"))
        });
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
