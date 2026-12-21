//! Monte Carlo GBM pricer for Asian options with geometric control-variate
//! variance reduction.

use super::inputs::{fixed_value, gbm_schedule, live_inputs};
use super::schedule::observed_fixings;
use crate::exotics::asian_option::types::AsianOption;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::math::stats::OnlineCovariance;
use finstack_quant_core::math::summation::neumaier_sum;
use finstack_quant_models::closed_form::asian_option_price;
use finstack_quant_models::monte_carlo::control_variate::apply_control_variate;
use finstack_quant_models::monte_carlo::payoff::asian::{Asian, AveragingMethod};
use finstack_quant_models::monte_carlo::pricer::path_dependent::{
    PathDependentPricer, PathDependentPricerConfig,
};
use finstack_quant_models::monte_carlo::process::gbm::{GbmParams, GbmProcess};
use finstack_quant_models::monte_carlo::results::MoneyEstimate;
use finstack_quant_models::monte_carlo::rng::philox::PhiloxRng;
use finstack_quant_models::monte_carlo::traits::RandomStream;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::pricer::{
    InstrumentType, ModelKey, Pricer, PricerKey, PricingError, expect_inst,
};
use finstack_quant_valuations_core::results::ValuationResult;

const MAX_CACHED_PATH_NORMALS: usize = 16_384;

#[inline(always)]
fn fast_exp_in_range(x: f64) -> f64 {
    const INV_LN2: f64 = core::f64::consts::LOG2_E;
    const LN2_HI: f64 = f64::from_bits(0x3fe6_2e42_fee0_0000);
    const LN2_LO: f64 = 1.908_214_929_270_587_7e-10_f64;
    let kf = (x * INV_LN2).round_ties_even();
    let k = kf as i64;
    let r = kf.mul_add(-LN2_HI, x) - kf * LN2_LO;
    let r2 = r * r;
    let r4 = r2 * r2;
    let r8 = r4 * r4;
    let c01 = 1.0 + r;
    let c23 = r.mul_add(1.0 / 6.0, 0.5);
    let c45 = r.mul_add(1.0 / 120.0, 1.0 / 24.0);
    let c67 = r.mul_add(1.0 / 5040.0, 1.0 / 720.0);
    let c89 = r.mul_add(1.0 / 362_880.0, 1.0 / 40_320.0);
    let c1011 = r.mul_add(1.0 / 39_916_800.0, 1.0 / 3_628_800.0);
    let c1213 = r.mul_add(1.0 / 6_227_020_800.0, 1.0 / 479_001_600.0);
    let lo = c23.mul_add(r2, c01);
    let mid = c67.mul_add(r2, c45);
    let hi = c1011.mul_add(r2, c89);
    let p_lo = mid.mul_add(r4, lo);
    let p_hi = c1213.mul_add(r4, hi);
    let poly = p_hi.mul_add(r8, p_lo);
    let scale = f64::from_bits(((k + 1023) as u64) << 52);
    scale * poly
}

#[cold]
#[inline(never)]
fn exp_fallback(x: f64) -> f64 {
    x.exp()
}

#[inline(always)]
fn fast_exp(x: f64) -> f64 {
    if x.abs() <= 700.0 {
        fast_exp_in_range(x)
    } else {
        exp_fallback(x)
    }
}

#[inline(always)]
fn fast_exp_pair(a: f64, b: f64) -> (f64, f64) {
    if a.abs() <= 700.0 && b.abs() <= 700.0 {
        (fast_exp_in_range(a), fast_exp_in_range(b))
    } else {
        (fast_exp(a), fast_exp(b))
    }
}

#[derive(Debug)]
struct AsianSeedSchedule {
    fixing_grid: super::inputs::FixingGrid,
    future_fixing_times: Vec<f64>,
    drift: std::sync::Arc<finstack_quant_models::monte_carlo::process::gbm::DriftSchedule>,
    fixing_multipliers: Vec<f64>,
    step_weights: Vec<(usize, f64, f64)>,
    all_unit_weights: bool,
    step_dt_sqrt_drift: Vec<(f64, f64, f64)>,
    drift_plus_mult_log_sum: f64,
    weighted_times: f64,
    sum_t: f64,
    t_last: f64,
}

#[derive(Debug, Clone)]
struct CachedMcPaths {
    seed: u64,
    num_paths: usize,
    num_steps: usize,
    z_all: Vec<f64>,
    base_arith_sums: Vec<f64>,
    base_log_sums: Vec<f64>,
    base_pv_amount: f64,
}

/// Seeded base inputs and configuration reused by batched MC FD Greeks.
#[derive(Debug, Clone)]
pub(crate) struct AsianMcSeed {
    t: f64,
    discount_factor: f64,
    spot: f64,
    q: f64,
    sigma: f64,
    schedule: std::sync::Arc<AsianSeedSchedule>,
    base_cfg: PathDependentPricerConfig,
    cached_paths: Option<std::sync::Arc<CachedMcPaths>>,
}

impl finstack_quant_valuations_core::metrics::MetricSeed for AsianMcSeed {
    fn seed(&self, context: &mut finstack_quant_valuations_core::metrics::MetricContext) {
        context.set_ext(self.clone());
    }
}

fn extract_cv_moments(
    cov: &OnlineCovariance,
) -> finstack_quant_core::Result<(f64, f64, f64, f64, f64)> {
    let missing = || {
        finstack_quant_core::Error::Validation(
            "Asian control variate requires at least two paired observations".into(),
        )
    };
    Ok((
        cov.get_mean_x()?.ok_or_else(missing)?,
        cov.get_mean_y()?.ok_or_else(missing)?,
        cov.get_variance_x()?.ok_or_else(missing)?,
        cov.get_variance_y()?.ok_or_else(missing)?,
        cov.get_covariance()?.ok_or_else(missing)?,
    ))
}

/// Asian option Monte Carlo pricer.
pub struct AsianOptionMcPricer {
    pub(super) config: PathDependentPricerConfig,
}

impl AsianOptionMcPricer {
    /// Create a new Asian option MC pricer with default config.
    pub fn new() -> Self {
        Self {
            config: PathDependentPricerConfig::default(),
        }
    }

    /// Price an Asian option using Monte Carlo.
    #[cfg(test)]
    pub(crate) fn price_internal(
        &self,
        inst: &AsianOption,
        curves: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<finstack_quant_core::money::Money> {
        Ok(self
            .price_internal_with_seed(inst, curves, as_of, false)?
            .0
            .mean)
    }

    fn price_internal_with_seed(
        &self,
        inst: &AsianOption,
        curves: &MarketContext,
        as_of: Date,
        capture_seed: bool,
    ) -> finstack_quant_core::Result<(MoneyEstimate, Option<AsianMcSeed>)> {
        if let Some(value) = fixed_value(inst, curves, as_of)? {
            return Ok((MoneyEstimate::deterministic(value), None));
        }
        let (bs, mut params) = live_inputs(inst, curves, as_of)?;
        let (fixing_grid, drift, fixing_multipliers) =
            gbm_schedule(&bs, &params.projected_fixings)?;
        let future_fixing_times: Vec<f64> =
            params.projected_fixings.iter().map(|f| f.time).collect();
        let hist_count = params.observed_fixings.len();
        let hist_sum: f64 = params.observed_fixings.iter().sum();
        let hist_all_positive = params
            .observed_fixings
            .iter()
            .all(|v| v.is_finite() && *v > 0.0);
        let hist_prod_log: f64 = if hist_all_positive {
            params.observed_fixings.iter().map(|v| v.ln()).sum()
        } else {
            0.0
        };
        let drift_schedule = std::sync::Arc::new(drift);
        let process = GbmProcess::new(GbmParams::new(bs.r_eff()?, bs.q, bs.sigma)?)
            .with_drift_schedule(std::sync::Arc::clone(&drift_schedule));

        let mut config =
            finstack_quant_valuations_core::instruments::pricing::monte_carlo::merged_path_config(
                &self.config,
                &inst.instrument_pricing_overrides,
                &inst.id,
            )?;
        config.use_parallel = config.use_parallel && config.num_paths >= 1024;
        let base_cfg = config.clone();

        let spot = bs.spot;
        let discount_factor = bs.df;
        let sigma = bs.sigma;

        let mut cached_paths: Option<std::sync::Arc<CachedMcPaths>> = None;
        let mut seed_step_weights: Option<Vec<(usize, f64, f64)>> = None;
        let mut seed_all_unit_weights = false;
        let mut seed_step_dt_sqrt_drift: Option<Vec<(f64, f64, f64)>> = None;

        // If arithmetic averaging, apply geometric-Asian control variate for variance reduction
        let estimate = if matches!(inst.averaging_method, AveragingMethod::Arithmetic) {
            let total_fixings = hist_count + fixing_grid.fixing_steps.len();
            if config.sobol.is_none()
                && !config.antithetic
                && config.capture.is_none()
                && !config.use_parallel
                && finstack_quant_models::capture::path_request().is_none()
                && !finstack_quant_models::capture::streaming()
                && hist_all_positive
                && config.num_paths >= 128
                && total_fixings > 0
                && fixing_multipliers.iter().all(|m| m.is_finite() && *m > 0.0)
                && config.validate().is_ok()
                && discount_factor.is_finite()
                && discount_factor > 0.0
            {
                use finstack_quant_models::types::OptionType;

                let num_steps = fixing_grid.time_grid.num_steps();
                let mut stack_weights = [(0usize, 0.0_f64, 0.0_f64); 65];
                let mut heap_weights = if num_steps > 64 {
                    vec![(0usize, 0.0_f64, 0.0_f64); num_steps + 1]
                } else {
                    Vec::new()
                };
                let step_weights: &mut [(usize, f64, f64)] = if num_steps <= 64 {
                    &mut stack_weights[..=num_steps]
                } else {
                    &mut heap_weights
                };
                for (&step, &mult) in fixing_grid
                    .fixing_steps
                    .iter()
                    .zip(fixing_multipliers.iter())
                {
                    let entry = &mut step_weights[step];
                    entry.0 += 1;
                    entry.1 += mult;
                    entry.2 += mult.ln();
                }
                let all_unit_weights = num_steps <= 64
                    && step_weights[0].0 == 0
                    && step_weights[1..].iter().all(|&(c, m, lm)| {
                        c == 1
                            && m.to_bits() == 1.0_f64.to_bits()
                            && lm.to_bits() == 0.0_f64.to_bits()
                    });

                let mut stack_drifts = [0.0_f64; 64];
                let mut stack_vsdts = [0.0_f64; 64];
                let mut heap_drifts = if num_steps > 64 {
                    Vec::with_capacity(num_steps)
                } else {
                    Vec::new()
                };
                let mut heap_vsdts = if num_steps > 64 {
                    Vec::with_capacity(num_steps)
                } else {
                    Vec::new()
                };
                let mut dt_sqrt_drift = if capture_seed {
                    Vec::with_capacity(num_steps)
                } else {
                    Vec::new()
                };
                let half_sig2 = 0.5 * sigma * sigma;
                if num_steps <= 64 {
                    for step in 0..num_steps {
                        let t_step = fixing_grid.time_grid.time(step);
                        let dt = fixing_grid.time_grid.dt(step);
                        let sqrt_dt = dt.sqrt();
                        let drift_inc = drift_schedule.log_drift_increment(t_step, t_step + dt);
                        stack_drifts[step] = drift_inc - half_sig2 * dt;
                        stack_vsdts[step] = sigma * sqrt_dt;
                        if capture_seed {
                            dt_sqrt_drift.push((drift_inc, dt, sqrt_dt));
                        }
                    }
                } else {
                    for step in 0..num_steps {
                        let t_step = fixing_grid.time_grid.time(step);
                        let dt = fixing_grid.time_grid.dt(step);
                        let sqrt_dt = dt.sqrt();
                        let drift_inc = drift_schedule.log_drift_increment(t_step, t_step + dt);
                        heap_drifts.push(drift_inc - half_sig2 * dt);
                        heap_vsdts.push(sigma * sqrt_dt);
                        if capture_seed {
                            dt_sqrt_drift.push((drift_inc, dt, sqrt_dt));
                        }
                    }
                }
                if capture_seed {
                    seed_step_weights = Some(step_weights.to_vec());
                    seed_all_unit_weights = all_unit_weights;
                    seed_step_dt_sqrt_drift = Some(dt_sqrt_drift);
                }
                let step_drifts: &[f64] = if num_steps <= 64 {
                    &stack_drifts[..num_steps]
                } else {
                    &heap_drifts
                };
                let step_vsdts: &[f64] = if num_steps <= 64 {
                    &stack_vsdts[..num_steps]
                } else {
                    &heap_vsdts
                };

                let should_cache = capture_seed
                    && num_steps > 0
                    && config.num_paths * num_steps <= MAX_CACHED_PATH_NORMALS;
                let mut z_all = if should_cache {
                    vec![0.0_f64; config.num_paths * num_steps]
                } else {
                    Vec::new()
                };
                let mut base_arith_sums = if should_cache {
                    Vec::with_capacity(config.num_paths)
                } else {
                    Vec::new()
                };
                let mut base_log_sums = if should_cache {
                    Vec::with_capacity(config.num_paths)
                } else {
                    Vec::new()
                };

                let mut z_scratch = if should_cache {
                    Vec::new()
                } else {
                    vec![0.0_f64; num_steps]
                };
                let mut log_s_buf = [0.0_f64; 64];
                let mut s_buf = [0.0_f64; 64];
                let mut cov = OnlineCovariance::new();
                let scale_payoff = inst.quantity * discount_factor;
                let is_call = matches!(inst.option_type, OptionType::Call);
                let strike = inst.strike;
                let total_fixings_f64 = total_fixings as f64;
                let inv_total_fixings = 1.0 / total_fixings_f64;
                let spot_ln = spot.ln();

                for path_id in 0..config.num_paths {
                    let z_slice: &mut [f64] = if should_cache {
                        let start = path_id * num_steps;
                        &mut z_all[start..start + num_steps]
                    } else {
                        &mut z_scratch
                    };
                    PhiloxRng::with_stream(config.seed, path_id as u64)
                        .fill_std_normals(z_slice)?;

                    let mut log_s = spot_ln;
                    let mut arith_sum = 0.0_f64;
                    let mut arith_comp = 0.0_f64;
                    let mut log_sum = 0.0_f64;

                    let (c0, m0, lm0) = step_weights[0];
                    if c0 > 0 {
                        let y = spot * m0 - arith_comp;
                        let sum_next = arith_sum + y;
                        arith_comp = (sum_next - arith_sum) - y;
                        arith_sum = sum_next;
                        log_sum += spot_ln * (c0 as f64) + lm0;
                    }

                    if all_unit_weights {
                        for step in 0..num_steps {
                            log_s +=
                                step_drifts[step].mul_add(1.0, step_vsdts[step] * z_slice[step]);
                            log_s_buf[step] = log_s;
                            log_sum += log_s;
                        }
                        let mut pair_idx = 0;
                        while pair_idx + 1 < num_steps {
                            let (e0, e1) =
                                fast_exp_pair(log_s_buf[pair_idx], log_s_buf[pair_idx + 1]);
                            let y0 = e0 - arith_comp;
                            let sum0 = arith_sum + y0;
                            arith_comp = (sum0 - arith_sum) - y0;
                            let y1 = e1 - arith_comp;
                            let sum1 = sum0 + y1;
                            arith_comp = (sum1 - sum0) - y1;
                            arith_sum = sum1;
                            pair_idx += 2;
                        }
                        if pair_idx < num_steps {
                            let e = fast_exp(log_s_buf[pair_idx]);
                            arith_sum += e - arith_comp;
                        }
                    } else if num_steps <= 64 {
                        for step in 0..num_steps {
                            log_s +=
                                step_drifts[step].mul_add(1.0, step_vsdts[step] * z_slice[step]);
                            log_s_buf[step] = log_s;
                        }
                        let mut pair_idx = 0;
                        while pair_idx + 1 < num_steps {
                            let (e0, e1) =
                                fast_exp_pair(log_s_buf[pair_idx], log_s_buf[pair_idx + 1]);
                            s_buf[pair_idx] = e0;
                            s_buf[pair_idx + 1] = e1;
                            pair_idx += 2;
                        }
                        if pair_idx < num_steps {
                            s_buf[pair_idx] = fast_exp(log_s_buf[pair_idx]);
                        }
                        for step in 0..num_steps {
                            let (c, m, lm) = step_weights[step + 1];
                            if c > 0 {
                                let y = s_buf[step] * m - arith_comp;
                                let sum_next = arith_sum + y;
                                arith_comp = (sum_next - arith_sum) - y;
                                arith_sum = sum_next;
                                log_sum += log_s_buf[step] * (c as f64) + lm;
                            }
                        }
                    } else {
                        for step in 0..num_steps {
                            log_s += step_drifts[step] + step_vsdts[step] * z_slice[step];
                            let (c, m, lm) = step_weights[step + 1];
                            if c > 0 {
                                let s = fast_exp(log_s);
                                let y = s * m - arith_comp;
                                let sum_next = arith_sum + y;
                                arith_comp = (sum_next - arith_sum) - y;
                                arith_sum = sum_next;
                                log_sum += log_s * (c as f64) + lm;
                            }
                        }
                    }

                    if should_cache {
                        base_arith_sums.push(arith_sum);
                        base_log_sums.push(log_sum);
                    }

                    let avg_a = (hist_sum + arith_sum) * inv_total_fixings;
                    let avg_g = fast_exp((hist_prod_log + log_sum) * inv_total_fixings);
                    let (pay_a, pay_g) = if is_call {
                        ((avg_a - strike).max(0.0), (avg_g - strike).max(0.0))
                    } else {
                        ((strike - avg_a).max(0.0), (strike - avg_g).max(0.0))
                    };
                    cov.update(pay_a * scale_payoff, pay_g * scale_payoff)?;
                }

                let (mean_x, mean_y, var_x, var_y, cov_xy) = extract_cv_moments(&cov)?;
                params.averaging = AveragingMethod::Geometric;
                let control_analytical = inst.quantity * asian_option_price(&params)?;
                let adj = apply_control_variate(
                    mean_x,
                    var_x,
                    mean_y,
                    var_y,
                    cov_xy,
                    control_analytical,
                    config.num_paths,
                )?;
                let estimate = MoneyEstimate::from_estimate(adj, inst.currency)?;
                if should_cache {
                    cached_paths = Some(std::sync::Arc::new(CachedMcPaths {
                        seed: config.seed,
                        num_paths: config.num_paths,
                        num_steps,
                        z_all,
                        base_arith_sums,
                        base_log_sums,
                        base_pv_amount: estimate.mean.amount(),
                    }));
                }
                estimate
            } else {
                let payoff = Asian::with_history(
                    inst.option_type,
                    inst.strike,
                    inst.quantity,
                    AveragingMethod::Arithmetic,
                    fixing_grid.fixing_steps.clone(),
                    &params.observed_fixings,
                )?
                .with_fixing_multipliers(&fixing_multipliers)?
                .with_observation_dates(
                    finstack_quant_valuations_core::instruments::pricing::monte_carlo::observation_dates(
                        &fixing_grid.time_grid,
                        as_of,
                        inst.expiry,
                        params
                            .projected_fixings
                            .iter()
                            .map(|f| f.time)
                            .zip(inst.fixing_dates.iter().copied().filter(|&d| d > as_of)),
                    ),
                );
                let pricer = PathDependentPricer::new(config).with_settlement_date(inst.expiry);
                params.averaging = AveragingMethod::Geometric;
                let control = inst.quantity * asian_option_price(&params)?;
                let (moments, _) = pricer.price_asian_pair(
                    &process,
                    bs.spot,
                    fixing_grid.time_grid.clone(),
                    &payoff,
                    inst.currency,
                    bs.df,
                )?;
                let n = moments.get_count();
                let (mean_x, mean_y, var_x, var_y, cov_xy) = extract_cv_moments(&moments)?;

                let adj = apply_control_variate(mean_x, var_x, mean_y, var_y, cov_xy, control, n)?;
                MoneyEstimate::from_estimate(adj, inst.currency)?
            }
        } else {
            let payoff = Asian::with_history(
                inst.option_type,
                inst.strike,
                inst.quantity,
                inst.averaging_method,
                fixing_grid.fixing_steps.clone(),
                &params.observed_fixings,
            )?
            .with_fixing_multipliers(&fixing_multipliers)?
            .with_observation_dates(
                finstack_quant_valuations_core::instruments::pricing::monte_carlo::observation_dates(
                    &fixing_grid.time_grid,
                    as_of,
                    inst.expiry,
                    params
                        .projected_fixings
                        .iter()
                        .map(|f| f.time)
                        .zip(inst.fixing_dates.iter().copied().filter(|&d| d > as_of)),
                ),
            );
            let pricer = PathDependentPricer::new(config).with_settlement_date(inst.expiry);
            pricer
                .price(
                    &process,
                    bs.spot,
                    fixing_grid.time_grid.clone(),
                    &payoff,
                    inst.currency,
                    bs.df,
                )?
                .estimate
        };

        let mc_seed = if capture_seed
            && matches!(inst.averaging_method, AveragingMethod::Arithmetic)
            && hist_all_positive
        {
            let future_count = fixing_grid.fixing_steps.len();
            let drift_plus_mult_log_sum =
                neumaier_sum(future_fixing_times.iter().enumerate().map(|(index, &t_i)| {
                    drift_schedule.cumulative(t_i) + fixing_multipliers[index].ln()
                }))?;
            let weighted_times = neumaier_sum(
                future_fixing_times
                    .iter()
                    .enumerate()
                    .map(|(index, &time)| (2.0 * (future_count - index) as f64 - 1.0) * time),
            )?;
            let sum_t = neumaier_sum(future_fixing_times.iter().copied())?;
            let t_last = future_fixing_times.iter().copied().fold(0.0_f64, f64::max);
            Some(AsianMcSeed {
                t: bs.t,
                discount_factor,
                spot,
                q: bs.q,
                sigma,
                schedule: std::sync::Arc::new(AsianSeedSchedule {
                    fixing_grid,
                    future_fixing_times,
                    drift: drift_schedule,
                    fixing_multipliers,
                    step_weights: seed_step_weights.unwrap_or_default(),
                    all_unit_weights: seed_all_unit_weights,
                    step_dt_sqrt_drift: seed_step_dt_sqrt_drift.unwrap_or_default(),
                    drift_plus_mult_log_sum,
                    weighted_times,
                    sum_t,
                    t_last,
                }),
                base_cfg,
                cached_paths,
            })
        } else {
            None
        };

        Ok((estimate, mc_seed))
    }
}

impl Default for AsianOptionMcPricer {
    fn default() -> Self {
        Self::new()
    }
}

impl Pricer for AsianOptionMcPricer {
    fn key(&self) -> PricerKey {
        PricerKey::new(InstrumentType::AsianOption, ModelKey::MonteCarloGBM)
    }

    #[tracing::instrument(
        name = "asian_option.mc.price_dyn",
        level = "debug",
        skip(self, instrument, market),
        fields(inst_id = %instrument.id(), as_of = %as_of),
        err,
    )]
    fn price_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<ValuationResult, PricingError> {
        self.price_for_metrics_dyn(instrument, market, as_of, &[])
    }

    fn price_for_metrics_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
        metrics: &[finstack_quant_valuations_core::metrics::MetricId],
    ) -> std::result::Result<ValuationResult, PricingError> {
        let asian = expect_inst::<AsianOption>(instrument, InstrumentType::AsianOption)?;
        let (estimate, seed) = self
            .price_internal_with_seed(asian, market, as_of, !metrics.is_empty())
            .map_err(|e| {
                PricingError::model_failure_with_context(
                    e.to_string(),
                    finstack_quant_valuations_core::pricer::PricingErrorContext::from_instrument(
                        asian,
                    )
                    .model(self.key().model),
                )
            })?;
        let mut result = ValuationResult::stamped(asian.id(), as_of, estimate.mean);
        if !matches!(
            estimate.sampling,
            finstack_quant_models::monte_carlo::results::Sampling::Deterministic
        ) {
            finstack_quant_valuations_core::instruments::pricing::monte_carlo::attach_mc_diagnostics(&mut result, &estimate);
        }
        if !metrics.is_empty()
            && let Some(seed) = seed
        {
            result = result.with_metric_seed(std::sync::Arc::new(seed));
        }
        Ok(result)
    }
}

/// Batched finite-difference Greeks `[Delta, Gamma, Vega, Vanna, Volga]` for
/// arithmetic Asian options under `ModelKey::MonteCarloGBM`, sharing a single
/// CRN simulation across all three volatility levels and analytical spot scaling.
pub(crate) fn compute_mc_fd_greeks(
    inst: &AsianOption,
    curves: &MarketContext,
    as_of: Date,
    bumps: finstack_quant_valuations_core::instruments::GreekBumps,
    seed: Option<&AsianMcSeed>,
) -> finstack_quant_core::Result<Option<[f64; 5]>> {
    use finstack_quant_core::market_data::surfaces::VolInterpolationMode;
    use finstack_quant_models::monte_carlo::payoff::asian::AveragingMethod;
    use finstack_quant_models::types::OptionType;
    use finstack_quant_valuations_core::instruments::pricing::volatility::validate_sigma;
    use finstack_quant_valuations_core::metrics::sensitivities::fd_greeks::MIN_ABSOLUTE_BUMP;

    const VOL_POINTS_PER_ABSOLUTE_VOL: f64 = 100.0;

    if inst.averaging_method != AveragingMethod::Arithmetic
        || inst
            .scenario_pricing_overrides
            .scenario_price_shock_decimal
            .is_some()
    {
        return Ok(None);
    }

    inst.validate_past_fixings(as_of)?;
    if as_of >= inst.expiry {
        return Ok(None);
    }

    let owned_base_cfg;
    let base_cfg = match seed {
        Some(s) => &s.base_cfg,
        None => {
            owned_base_cfg = finstack_quant_valuations_core::instruments::pricing::monte_carlo::merged_path_config(
                &PathDependentPricerConfig::default(),
                &inst.instrument_pricing_overrides,
                &inst.id,
            )?;
            &owned_base_cfg
        }
    };
    if base_cfg.sobol.is_some() || base_cfg.antithetic || base_cfg.capture.is_some() {
        return Ok(None);
    }
    base_cfg.validate()?;

    let mut owned_live = None;
    let (t, discount_factor, spot, _q) = match seed {
        Some(s) => (s.t, s.discount_factor, s.spot, s.q),
        None => {
            let (bs, params) = live_inputs(inst, curves, as_of)?;
            let _ = bs.r_eff()?;
            if !bs.df.is_finite() || bs.df <= 0.0 || bs.t <= 0.0 {
                return Ok(None);
            }
            let tup = (bs.t, bs.df, bs.spot, bs.q);
            owned_live = Some((bs, params));
            tup
        }
    };
    if t <= 0.0 || !discount_factor.is_finite() || discount_factor <= 0.0 {
        return Ok(None);
    }

    let (sigma, min_vol) = if let Some(sig) = inst
        .instrument_pricing_overrides
        .market_quotes
        .implied_volatility
    {
        let sig = validate_sigma(sig)?;
        (sig, sig)
    } else {
        let surface = curves.get_surface(inst.vol_surface_id.as_str())?;
        if !surface.is_flat() && surface.interpolation_mode() != VolInterpolationMode::Vol {
            return Ok(None);
        }
        let expiries = surface.expiries();
        let strikes = surface.secondary_values();
        if expiries.is_empty() || strikes.is_empty() {
            return Ok(None);
        }
        let vols = surface.vols();
        if vols.len() != expiries.len().saturating_mul(strikes.len()) {
            return Ok(None);
        }
        let mut mv = f64::INFINITY;
        for &v in vols {
            if !v.is_finite() || v < 0.0 {
                return Ok(None);
            }
            if v < mv {
                mv = v;
            }
        }
        let sig = match seed {
            Some(s) => s.sigma,
            None => match &owned_live {
                Some((bs, _)) => bs.sigma,
                None => finstack_quant_valuations_core::instruments::pricing::volatility::resolve_sigma_at(
                    &inst.instrument_pricing_overrides.market_quotes,
                    curves,
                    inst.vol_surface_id.as_str(),
                    t,
                    inst.strike,
                )?,
            },
        };
        (sig, mv)
    };

    if !min_vol.is_finite() || min_vol <= bumps.vol_bump_decimal {
        return Ok(None);
    }

    let k_abs = bumps.vol_bump_decimal;
    let sigmas = [
        sigma,
        validate_sigma(sigma + k_abs)?,
        validate_sigma(sigma - k_abs)?,
    ];

    let signed_relative = bumps.spot_bump_decimal.signum()
        * (spot * bumps.spot_bump_decimal)
            .abs()
            .max(MIN_ABSOLUTE_BUMP)
        / spot;
    let h_abs = (spot * signed_relative).abs();
    let spot_up = spot * (1.0 + signed_relative);
    let spot_down = spot * (1.0 - signed_relative);
    if !spot_up.is_finite() || spot_up <= 0.0 || !spot_down.is_finite() || spot_down <= 0.0 {
        return Ok(None);
    }
    let spot_ratios = [1.0, spot_up / spot, spot_down / spot];
    let spot_log_ratios = [0.0, spot_ratios[1].ln(), spot_ratios[2].ln()];

    let observed = observed_fixings(&inst.past_fixings, as_of);
    if !observed.iter().all(|v| v.is_finite() && *v > 0.0) {
        return Ok(None);
    }
    let hist_count = observed.len();
    let hist_sum: f64 = observed.iter().sum();
    let hist_prod_log: f64 = observed.iter().map(|v| v.ln()).sum();
    let (owned_grid, owned_ft, owned_drift, owned_mults);
    let (fixing_grid, future_fixing_times, drift, fixing_multipliers) = match seed {
        Some(s) => (
            &s.schedule.fixing_grid,
            s.schedule.future_fixing_times.as_slice(),
            s.schedule.drift.as_ref(),
            s.schedule.fixing_multipliers.as_slice(),
        ),
        None => {
            let (bs, params) = owned_live.ok_or_else(|| {
                finstack_quant_core::Error::Internal(
                    "Asian FD greeks missing live inputs when unseeded".into(),
                )
            })?;
            let (g, d, m) = gbm_schedule(&bs, &params.projected_fixings)?;
            owned_grid = g;
            owned_ft = params
                .projected_fixings
                .iter()
                .map(|f| f.time)
                .collect::<Vec<_>>();
            owned_drift = d;
            owned_mults = m;
            (
                &owned_grid,
                owned_ft.as_slice(),
                &owned_drift,
                owned_mults.as_slice(),
            )
        }
    };
    let future_count = fixing_grid.fixing_steps.len();
    let total_fixings = hist_count + future_count;
    if total_fixings == 0 || future_count == 0 {
        return Ok(None);
    }
    let total_fixings_f64 = total_fixings as f64;
    let inv_total_fixings = 1.0 / total_fixings_f64;
    let future_count_f64 = future_count as f64;

    let num_steps = fixing_grid.time_grid.num_steps();
    let mut stack_weights = [(0usize, 0.0_f64, 0.0_f64); 65];
    let mut heap_weights = Vec::new();
    let (step_weights, all_unit_weights): (&[(usize, f64, f64)], bool) = if let Some(s) = seed
        && !s.schedule.step_weights.is_empty()
    {
        (
            s.schedule.step_weights.as_slice(),
            s.schedule.all_unit_weights,
        )
    } else {
        let step_weights_mut: &mut [(usize, f64, f64)] = if num_steps <= 64 {
            &mut stack_weights[..=num_steps]
        } else {
            heap_weights.resize(num_steps + 1, (0usize, 0.0_f64, 0.0_f64));
            &mut heap_weights
        };
        for (&step, &mult) in fixing_grid
            .fixing_steps
            .iter()
            .zip(fixing_multipliers.iter())
        {
            if !mult.is_finite() || mult <= 0.0 {
                return Ok(None);
            }
            let entry = &mut step_weights_mut[step];
            entry.0 += 1;
            entry.1 += mult;
            entry.2 += mult.ln();
        }
        let unit = num_steps <= 64
            && step_weights_mut[0].0 == 0
            && step_weights_mut[1..].iter().all(|&(c, m, lm)| {
                c == 1 && m.to_bits() == 1.0_f64.to_bits() && lm.to_bits() == 0.0_f64.to_bits()
            });
        (step_weights_mut, unit)
    };

    let mut stack_drifts = [[0.0_f64; 3]; 64];
    let mut stack_vsdts = [[0.0_f64; 3]; 64];
    let mut heap_drifts = if num_steps > 64 {
        Vec::with_capacity(num_steps)
    } else {
        Vec::new()
    };
    let mut heap_vsdts = if num_steps > 64 {
        Vec::with_capacity(num_steps)
    } else {
        Vec::new()
    };
    let half_sig0_sq = 0.5 * sigmas[0] * sigmas[0];
    let half_sig1_sq = 0.5 * sigmas[1] * sigmas[1];
    let half_sig2_sq = 0.5 * sigmas[2] * sigmas[2];
    let seeded_steps = seed
        .map(|s| s.schedule.step_dt_sqrt_drift.as_slice())
        .filter(|steps| steps.len() == num_steps);
    if let Some(steps) = seeded_steps {
        if num_steps <= 64 {
            for (step, &(drift_inc, dt, sqrt_dt)) in steps.iter().enumerate() {
                stack_drifts[step] = [
                    drift_inc - half_sig0_sq * dt,
                    drift_inc - half_sig1_sq * dt,
                    drift_inc - half_sig2_sq * dt,
                ];
                stack_vsdts[step] = [
                    sigmas[0] * sqrt_dt,
                    sigmas[1] * sqrt_dt,
                    sigmas[2] * sqrt_dt,
                ];
            }
        } else {
            for &(drift_inc, dt, sqrt_dt) in steps {
                heap_drifts.push([
                    drift_inc - half_sig0_sq * dt,
                    drift_inc - half_sig1_sq * dt,
                    drift_inc - half_sig2_sq * dt,
                ]);
                heap_vsdts.push([
                    sigmas[0] * sqrt_dt,
                    sigmas[1] * sqrt_dt,
                    sigmas[2] * sqrt_dt,
                ]);
            }
        }
    } else if num_steps <= 64 {
        for step in 0..num_steps {
            let t_step = fixing_grid.time_grid.time(step);
            let dt = fixing_grid.time_grid.dt(step);
            let sqrt_dt = dt.sqrt();
            let drift_inc = drift.log_drift_increment(t_step, t_step + dt);
            stack_drifts[step] = [
                drift_inc - half_sig0_sq * dt,
                drift_inc - half_sig1_sq * dt,
                drift_inc - half_sig2_sq * dt,
            ];
            stack_vsdts[step] = [
                sigmas[0] * sqrt_dt,
                sigmas[1] * sqrt_dt,
                sigmas[2] * sqrt_dt,
            ];
        }
    } else {
        for step in 0..num_steps {
            let t_step = fixing_grid.time_grid.time(step);
            let dt = fixing_grid.time_grid.dt(step);
            let sqrt_dt = dt.sqrt();
            let drift_inc = drift.log_drift_increment(t_step, t_step + dt);
            heap_drifts.push([
                drift_inc - half_sig0_sq * dt,
                drift_inc - half_sig1_sq * dt,
                drift_inc - half_sig2_sq * dt,
            ]);
            heap_vsdts.push([
                sigmas[0] * sqrt_dt,
                sigmas[1] * sqrt_dt,
                sigmas[2] * sqrt_dt,
            ]);
        }
    }
    let step_drifts: &[[f64; 3]] = if num_steps <= 64 {
        &stack_drifts[..num_steps]
    } else {
        &heap_drifts
    };
    let step_vsdts: &[[f64; 3]] = if num_steps <= 64 {
        &stack_vsdts[..num_steps]
    } else {
        &heap_vsdts
    };

    let mc_seed = inst
        .instrument_pricing_overrides
        .model_config
        .mc_seed(&inst.id);
    let num_paths = base_cfg.num_paths;

    let scale_payoff = inst.quantity * discount_factor;
    let is_call = matches!(inst.option_type, OptionType::Call);
    let strike = inst.strike;
    let geom_spot_ratios = [
        1.0,
        (future_count_f64 * spot_log_ratios[1] * inv_total_fixings).exp(),
        (future_count_f64 * spot_log_ratios[2] * inv_total_fixings).exp(),
    ];
    let spot_ln = spot.ln();

    let cached_match = seed
        .and_then(|s| s.cached_paths.as_deref())
        .filter(|c| c.seed == mc_seed && c.num_paths == num_paths && c.num_steps == num_steps);

    let (covs, cached_base_pv) = if let Some(cached) = cached_match {
        let mut local_covs = [OnlineCovariance::default(); 9];
        let mut log_s1_buf = [0.0_f64; 64];
        let mut log_s2_buf = [0.0_f64; 64];
        let mut s1_buf = [0.0_f64; 64];
        let mut s2_buf = [0.0_f64; 64];
        for path_id in 0..num_paths {
            let z_slice = &cached.z_all[path_id * num_steps..(path_id + 1) * num_steps];
            let mut log_s1 = spot_ln;
            let mut log_s2 = spot_ln;
            let mut arith1 = 0.0_f64;
            let mut comp1 = 0.0_f64;
            let mut log1 = 0.0_f64;
            let mut arith2 = 0.0_f64;
            let mut comp2 = 0.0_f64;
            let mut log2 = 0.0_f64;

            let (c0, m0, lm0) = step_weights[0];
            if c0 > 0 {
                let cf0 = c0 as f64;
                let y1 = spot * m0 - comp1;
                let sn1 = arith1 + y1;
                comp1 = (sn1 - arith1) - y1;
                arith1 = sn1;
                log1 += spot_ln * cf0 + lm0;

                let y2 = spot * m0 - comp2;
                let sn2 = arith2 + y2;
                comp2 = (sn2 - arith2) - y2;
                arith2 = sn2;
                log2 += spot_ln * cf0 + lm0;
            }

            if all_unit_weights {
                for step in 0..num_steps {
                    let z = z_slice[step];
                    let d = step_drifts[step];
                    let v = step_vsdts[step];
                    log_s1 += d[1].mul_add(1.0, v[1] * z);
                    log_s2 += d[2].mul_add(1.0, v[2] * z);
                    log_s1_buf[step] = log_s1;
                    log_s2_buf[step] = log_s2;
                    log1 += log_s1;
                    log2 += log_s2;
                }
                for step in 0..num_steps {
                    let (e1, e2) = fast_exp_pair(log_s1_buf[step], log_s2_buf[step]);
                    let y1 = e1 - comp1;
                    let sn1 = arith1 + y1;
                    comp1 = (sn1 - arith1) - y1;
                    arith1 = sn1;

                    let y2 = e2 - comp2;
                    let sn2 = arith2 + y2;
                    comp2 = (sn2 - arith2) - y2;
                    arith2 = sn2;
                }
            } else if num_steps <= 64 {
                for step in 0..num_steps {
                    let z = z_slice[step];
                    let d = step_drifts[step];
                    let v = step_vsdts[step];
                    log_s1 += d[1].mul_add(1.0, v[1] * z);
                    log_s2 += d[2].mul_add(1.0, v[2] * z);
                    log_s1_buf[step] = log_s1;
                    log_s2_buf[step] = log_s2;
                }
                for step in 0..num_steps {
                    let (e1, e2) = fast_exp_pair(log_s1_buf[step], log_s2_buf[step]);
                    s1_buf[step] = e1;
                    s2_buf[step] = e2;
                }
                for step in 0..num_steps {
                    let (c, m, lm) = step_weights[step + 1];
                    if c > 0 {
                        let cf = c as f64;
                        let y1 = s1_buf[step] * m - comp1;
                        let sn1 = arith1 + y1;
                        comp1 = (sn1 - arith1) - y1;
                        arith1 = sn1;
                        log1 += log_s1_buf[step] * cf + lm;

                        let y2 = s2_buf[step] * m - comp2;
                        let sn2 = arith2 + y2;
                        comp2 = (sn2 - arith2) - y2;
                        arith2 = sn2;
                        log2 += log_s2_buf[step] * cf + lm;
                    }
                }
            } else {
                for step in 0..num_steps {
                    let z = z_slice[step];
                    let d = step_drifts[step];
                    let v = step_vsdts[step];
                    log_s1 += d[1] + v[1] * z;
                    log_s2 += d[2] + v[2] * z;
                    let (c, m, lm) = step_weights[step + 1];
                    if c > 0 {
                        let (s1, s2) = fast_exp_pair(log_s1, log_s2);
                        let cf = c as f64;
                        let y1 = s1 * m - comp1;
                        let sn1 = arith1 + y1;
                        comp1 = (sn1 - arith1) - y1;
                        arith1 = sn1;
                        log1 += log_s1 * cf + lm;

                        let y2 = s2 * m - comp2;
                        let sn2 = arith2 + y2;
                        comp2 = (sn2 - arith2) - y2;
                        arith2 = sn2;
                        log2 += log_s2 * cf + lm;
                    }
                }
            }

            let a_arr = [cached.base_arith_sums[path_id], arith1, arith2];
            let l_arr = [cached.base_log_sums[path_id], log1, log2];
            for k in 0..3 {
                let a_k = a_arr[k];
                let base_g = fast_exp((hist_prod_log + l_arr[k]) * inv_total_fixings);
                for j in 0..3 {
                    if k == 0 && j == 0 {
                        continue;
                    }
                    let avg_a = (hist_sum + spot_ratios[j] * a_k) * inv_total_fixings;
                    let avg_g = base_g * geom_spot_ratios[j];
                    let (pay_a, pay_g) = if is_call {
                        ((avg_a - strike).max(0.0), (avg_g - strike).max(0.0))
                    } else {
                        ((strike - avg_a).max(0.0), (strike - avg_g).max(0.0))
                    };
                    let x = pay_a * scale_payoff;
                    let y = pay_g * scale_payoff;
                    if !x.is_finite() || !y.is_finite() {
                        return Ok(None);
                    }
                    local_covs[k * 3 + j].update(x, y)?;
                }
            }
        }
        (local_covs, Some(cached.base_pv_amount))
    } else {
        let simulate_range =
            |start_path: usize,
             end_path: usize|
             -> finstack_quant_core::Result<Option<[OnlineCovariance; 9]>> {
                let mut local_covs = [OnlineCovariance::default(); 9];
                let mut z_buf = vec![0.0_f64; num_steps];
                for path_id in start_path..end_path {
                    PhiloxRng::with_stream(mc_seed, path_id as u64).fill_std_normals(&mut z_buf)?;

                    let mut log_s = [spot_ln; 3];
                    let mut arith_sum = [0.0_f64; 3];
                    let mut arith_comp = [0.0_f64; 3];
                    let mut log_sum = [0.0_f64; 3];

                    let (c0, m0, lm0) = step_weights[0];
                    if c0 > 0 {
                        let cf0 = c0 as f64;
                        for k in 0..3 {
                            let y = spot * m0 - arith_comp[k];
                            let sum_next = arith_sum[k] + y;
                            arith_comp[k] = (sum_next - arith_sum[k]) - y;
                            arith_sum[k] = sum_next;
                            log_sum[k] += spot_ln * cf0 + lm0;
                        }
                    }

                    for step in 0..num_steps {
                        let z = z_buf[step];
                        let d = step_drifts[step];
                        let v = step_vsdts[step];
                        log_s[0] += d[0] + v[0] * z;
                        log_s[1] += d[1] + v[1] * z;
                        log_s[2] += d[2] + v[2] * z;

                        let (c, m, lm) = step_weights[step + 1];
                        if c > 0 {
                            let s0 = fast_exp(log_s[0]);
                            let (s1, s2) = fast_exp_pair(log_s[1], log_s[2]);
                            let s = [s0, s1, s2];
                            let cf = c as f64;
                            for k in 0..3 {
                                let y = s[k] * m - arith_comp[k];
                                let sum_next = arith_sum[k] + y;
                                arith_comp[k] = (sum_next - arith_sum[k]) - y;
                                arith_sum[k] = sum_next;
                                log_sum[k] += log_s[k] * cf + lm;
                            }
                        }
                    }

                    for k in 0..3 {
                        let a_k = arith_sum[k];
                        let base_g = fast_exp((hist_prod_log + log_sum[k]) * inv_total_fixings);
                        for j in 0..3 {
                            let avg_a = (hist_sum + spot_ratios[j] * a_k) * inv_total_fixings;
                            let avg_g = base_g * geom_spot_ratios[j];
                            let (pay_a, pay_g) = if is_call {
                                ((avg_a - strike).max(0.0), (avg_g - strike).max(0.0))
                            } else {
                                ((strike - avg_a).max(0.0), (strike - avg_g).max(0.0))
                            };
                            let x = pay_a * scale_payoff;
                            let y = pay_g * scale_payoff;
                            if !x.is_finite() || !y.is_finite() {
                                return Ok(None);
                            }
                            local_covs[k * 3 + j].update(x, y)?;
                        }
                    }
                }
                Ok(Some(local_covs))
            };

        let merged = if base_cfg.use_parallel && num_paths >= 1024 {
            let chunk_size = (num_paths / 16).clamp(128, 1024);
            let num_chunks = num_paths.div_ceil(chunk_size);
            let chunk_covs =
                finstack_quant_core::parallel::try_map_ordered(0..num_chunks, |c_idx| {
                    let start = c_idx * chunk_size;
                    let end = (start + chunk_size).min(num_paths);
                    simulate_range(start, end)
                })?;
            let mut merged = [OnlineCovariance::default(); 9];
            for maybe_chunk in chunk_covs {
                let Some(chunk) = maybe_chunk else {
                    return Ok(None);
                };
                for (dst, src) in merged.iter_mut().zip(chunk.iter()) {
                    dst.merge(src)?;
                }
            }
            merged
        } else {
            let Some(serial) = simulate_range(0, num_paths)? else {
                return Ok(None);
            };
            serial
        };
        (merged, None)
    };

    let (base_log_fwd_sum, weighted_times, sum_t, t_last) = if let Some(s) = seed {
        (
            future_count_f64 * spot_ln + s.schedule.drift_plus_mult_log_sum,
            s.schedule.weighted_times,
            s.schedule.sum_t,
            s.schedule.t_last,
        )
    } else {
        (
            neumaier_sum(future_fixing_times.iter().enumerate().map(|(index, &t_i)| {
                (spot * drift.cumulative(t_i).exp() * fixing_multipliers[index]).ln()
            }))?,
            neumaier_sum(
                future_fixing_times
                    .iter()
                    .enumerate()
                    .map(|(index, &time)| (2.0 * (future_count - index) as f64 - 1.0) * time),
            )?,
            neumaier_sum(future_fixing_times.iter().copied())?,
            future_fixing_times.iter().copied().fold(0.0_f64, f64::max),
        )
    };
    let m_f64 = future_count_f64;
    let ratio = m_f64 * inv_total_fixings;
    let realized_factor = (hist_prod_log * inv_total_fixings).exp();

    let mut pvs = [[0.0_f64; 3]; 3];
    for j in 0..3 {
        let log_sum_j = base_log_fwd_sum + m_f64 * spot_log_ratios[j];
        let geo_mean_fwd_j = (log_sum_j / m_f64).exp();
        let geo_pow_j = realized_factor * geo_mean_fwd_j.powf(ratio);
        for (k, &sig) in sigmas.iter().enumerate() {
            if k == 0
                && j == 0
                && let Some(base_pv) = cached_base_pv
            {
                pvs[0][0] = base_pv;
                continue;
            }
            let (mean_x, mean_y, var_x, var_y, cov_xy) = extract_cv_moments(&covs[k * 3 + j])?;
            let n = num_paths;
            let control_unit = if m_f64 == 0.0 || total_fixings_f64 <= 0.0 {
                0.0
            } else {
                let vol_adj_sq = sig * sig * weighted_times / (m_f64 * m_f64);
                let mean_log_drift = -0.5 * sig * sig * sum_t / m_f64;
                let var_x_geo = ratio * ratio * vol_adj_sq;
                let fwd_x = geo_pow_j * (ratio * mean_log_drift + 0.5 * var_x_geo).exp();
                if !fwd_x.is_finite() || fwd_x <= 0.0 || var_x_geo <= 0.0 || t_last <= 0.0 {
                    let geo_avg_all = ((hist_prod_log + log_sum_j) * inv_total_fixings).exp();
                    inst.option_type.intrinsic(geo_avg_all, inst.strike) * discount_factor
                } else {
                    discount_factor
                        * finstack_quant_models::closed_form::black76_price(
                            fwd_x,
                            inst.strike,
                            var_x_geo.sqrt(),
                            1.0,
                            inst.option_type,
                        )?
                        .max(0.0)
                }
            };
            let control_analytical = inst.quantity * control_unit;
            let adj =
                apply_control_variate(mean_x, var_x, mean_y, var_y, cov_xy, control_analytical, n)?;
            let pv = MoneyEstimate::from_estimate(adj, inst.currency)?
                .mean
                .amount();
            if !pv.is_finite() {
                return Ok(None);
            }
            pvs[k][j] = pv;
        }
    }

    // pvs[vol_idx][spot_idx], where idx: 0=base, 1=up, 2=down
    let pv_base = pvs[0][0];
    let pv_s_up = pvs[0][1];
    let pv_s_dn = pvs[0][2];
    let pv_v_up = pvs[1][0];
    let pv_v_dn = pvs[2][0];
    let pv_pp = pvs[1][1];
    let pv_pm = pvs[2][1];
    let pv_mp = pvs[1][2];
    let pv_mm = pvs[2][2];

    let delta = (pv_s_up - pv_s_dn) / (2.0 * h_abs);
    let gamma = (pv_s_up - 2.0 * pv_base + pv_s_dn) / (h_abs * h_abs);
    let vol_width = k_abs * VOL_POINTS_PER_ABSOLUTE_VOL;
    let vega = (pv_v_up - pv_v_dn) / (2.0 * vol_width);
    let vanna = (pv_pp - pv_pm - pv_mp + pv_mm) / (4.0 * h_abs * vol_width);
    let volga = (pv_v_up - 2.0 * pv_base + pv_v_dn) / (vol_width * vol_width);

    if !(delta.is_finite()
        && gamma.is_finite()
        && vega.is_finite()
        && vanna.is_finite()
        && volga.is_finite())
    {
        return Ok(None);
    }
    Ok(Some([delta, gamma, vega, vanna, volga]))
}

#[cfg(test)]
mod tests {
    use super::fast_exp;
    use finstack_quant_core::math::random::box_muller;
    use finstack_quant_core::math::stats::OnlineCovariance;
    use finstack_quant_models::monte_carlo::control_variate::apply_control_variate;
    use finstack_quant_models::monte_carlo::rng::philox::PhiloxRng;
    use finstack_quant_models::monte_carlo::traits::RandomStream;

    #[test]
    fn fast_exp_matches_libm_to_sub_femto_precision() {
        for i in -7000..=7000 {
            let x = (i as f64) * 0.1;
            let exact = x.exp();
            let approx = fast_exp(x);
            let rel_err = (approx - exact).abs() / exact.abs().max(f64::MIN_POSITIVE);
            assert!(
                rel_err < 1e-14,
                "fast_exp({x})={approx} vs {exact}, rel_err={rel_err}"
            );
        }
        assert!(fast_exp(f64::NEG_INFINITY) == 0.0);
        assert!(fast_exp(f64::NAN).is_nan());
    }

    #[test]
    fn philox_normals_match_pinned_36_sequence_vectors_and_stream_boundary() {
        type PinnedUniformCase = (u64, u64, [(u64, u64); 7]);
        const PINNED_UNIFORM_PAIRS: &[PinnedUniformCase] = &[
            (
                0,
                0,
                [
                    (4606106240415483133, 4603628915248302837),
                    (4600194473572317490, 4585506641459497712),
                    (4599426243283205802, 4598566978427880774),
                    (4601149523752019002, 4601359746688528966),
                    (4604423186549696441, 4606434612034282989),
                    (4583655450331652704, 4600075134733837782),
                    (4605447464721765865, 4585137894664488368),
                ],
            ),
            (
                0,
                1,
                [
                    (4606638907152435363, 4602818520466711353),
                    (4605837646247841695, 4601369729517459894),
                    (4604870659877158723, 4604146451172732587),
                    (4603805218290027789, 4596453071594748148),
                    (4597810981226745212, 4606483862643207819),
                    (4599361660995894166, 4606790766424296775),
                    (4592862817564901848, 4605672445532212919),
                ],
            ),
            (
                0,
                199,
                [
                    (4606631402401505237, 4604810037611170485),
                    (4596487360561898564, 4602786674194795565),
                    (4607030728950549431, 4604757867767557927),
                    (4607171236383018631, 4604183684837386467),
                    (4594936724990973124, 4604138326122073201),
                    (4600621986213825378, 4595214511099577364),
                    (4599728396931808982, 4601654889093302534),
                ],
            ),
            (
                42,
                0,
                [
                    (4602112924195437246, 4599812035705090006),
                    (4599563470004762314, 4601855842216633302),
                    (4604104798671367553, 4605143050941057453),
                    (4604215806328789217, 4600501348027697046),
                    (4605732669075649029, 4597660722185981860),
                    (4598958267053647478, 4586012868832035696),
                    (4604868806979303207, 4595743463978128876),
                ],
            ),
            (
                42,
                1,
                [
                    (4593716650661988764, 4604584857266777367),
                    (4607105743743885299, 4597299314720343420),
                    (4593514024803924296, 4599787904319628990),
                    (4604305320467222969, 4584689437076467856),
                    (4603384832110617901, 4603466541982751423),
                    (4606878034684400491, 4605182952726643569),
                    (4601909773118822602, 4606726925035108247),
                ],
            ),
            (
                42,
                199,
                [
                    (4598664482766608182, 4601110367917519754),
                    (4606462511918941969, 4602164238896286610),
                    (4606053039307480957, 4580457185485360928),
                    (4604624277612591003, 4607149973240652467),
                    (4556284029368399872, 4604028328390734669),
                    (4589645709778176136, 4602803067003756467),
                    (4597003098190489556, 4597398188339919428),
                ],
            ),
            (
                0xDEAD_BEEF_CAFE_BABE,
                0,
                [
                    (4605331880889839829, 4603657479024046447),
                    (4605518600456547625, 4606134741547577855),
                    (4603868818058533867, 4603726639914732985),
                    (4601212138822237074, 4604104202232109355),
                    (4606510841947078167, 4598234378929421654),
                    (4604556534727260239, 4605191631973116897),
                    (4590100420354339096, 4601272869080565846),
                ],
            ),
            (
                0xDEAD_BEEF_CAFE_BABE,
                1,
                [
                    (4601696774060167586, 4600342558473965702),
                    (4606736483222833925, 4606414670614326461),
                    (4605762943070079257, 4602418259090252362),
                    (4604741717228537515, 4605619411408284001),
                    (4587046593447115568, 4605072681985962725),
                    (4603136143415973983, 4606599778115783859),
                    (4600964777104257630, 4603708292858432461),
                ],
            ),
            (
                0xDEAD_BEEF_CAFE_BABE,
                199,
                [
                    (4600038945769575198, 4601204896149111226),
                    (4606601360798344035, 4602296315114263010),
                    (4606832310954896987, 4601096777666706902),
                    (4603105645320139221, 4602867759425777545),
                    (4604884234179526659, 4599838224580148842),
                    (4592855993318501240, 4600587363527914730),
                    (4593637819081454760, 4603997042207565613),
                ],
            ),
        ];

        let mut cases_checked = 0_usize;
        for &(seed, stream, pairs) in PINNED_UNIFORM_PAIRS {
            let mut expected = Vec::with_capacity(14);
            for (u1_bits, u2_bits) in pairs {
                let (z1, z2) =
                    box_muller(f64::from_bits(u1_bits), f64::from_bits(u2_bits)).unwrap();
                expected.push(z1);
                expected.push(z2);
            }
            for len in [1_usize, 5, 6, 13] {
                let mut got = vec![0.0_f64; len];
                PhiloxRng::with_stream(seed, stream)
                    .fill_std_normals(&mut got)
                    .unwrap();
                for idx in 0..len {
                    assert_eq!(
                        got[idx].to_bits(),
                        expected[idx].to_bits(),
                        "mismatch seed={seed} stream={stream} len={len} idx={idx}"
                    );
                }
                cases_checked += 1;
            }
        }
        assert_eq!(cases_checked, 36);

        // Stream boundary across the 32-bit word boundary produces distinct normals.
        let mut lo = [0.0_f64; 5];
        let mut hi = [0.0_f64; 5];
        PhiloxRng::with_stream(42, 0xFFFF_FFFF)
            .fill_std_normals(&mut lo)
            .unwrap();
        PhiloxRng::with_stream(42, 0x1_0000_0000)
            .fill_std_normals(&mut hi)
            .unwrap();
        assert_ne!(lo[0].to_bits(), hi[0].to_bits());
    }

    #[test]
    fn online_covariance_preserves_extreme_variance_and_constant_control() {
        let mut seq = OnlineCovariance::new();
        for v in [0.0, 6e153, 6e153, 6e153] {
            seq.update(v, v).unwrap();
        }
        assert!((seq.get_variance_x().unwrap().unwrap() - 9e306).abs() / 9e306 < 1e-12);

        let mut left = OnlineCovariance::new();
        left.update(0.0, 0.0).unwrap();
        left.update(6e153, 6e153).unwrap();
        let mut right = OnlineCovariance::new();
        right.update(6e153, 6e153).unwrap();
        right.update(6e153, 6e153).unwrap();
        left.merge(&right).unwrap();
        assert!((left.get_variance_x().unwrap().unwrap() - 9e306).abs() / 9e306 < 1e-12);

        // Constant control leaves variance unreduced and beta unavailable.
        let mut const_ctrl = OnlineCovariance::new();
        for &(x, y) in &[(1.0, 5.0), (3.0, 5.0), (5.0, 5.0)] {
            const_ctrl.update(x, y).unwrap();
        }
        assert_eq!(const_ctrl.get_optimal_beta().unwrap(), None);
        let adj = apply_control_variate(
            const_ctrl.get_mean_x().unwrap().unwrap(),
            const_ctrl.get_variance_x().unwrap().unwrap(),
            const_ctrl.get_mean_y().unwrap().unwrap(),
            const_ctrl.get_variance_y().unwrap().unwrap(),
            const_ctrl.get_covariance().unwrap().unwrap(),
            5.0,
            3,
        )
        .unwrap();
        assert_eq!(adj.mean, 3.0);
    }
}
