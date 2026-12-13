//! Monte Carlo GBM pricer for Asian options with geometric control-variate
//! variance reduction.

use super::analytic::seasoned_geometric_asian_control;
use super::inputs::{
    asian_drift_and_fixing_multipliers, expired_value, map_fixings_to_exact_steps,
    prepare_exact_asian_schedule,
};
use crate::exotics::asian_option::types::AsianOption;
use finstack_quant_core::dates::{Date, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::summation::neumaier_sum;
use finstack_quant_core::money::Money;
use finstack_quant_models::monte_carlo::control_variate::apply_control_variate;
use finstack_quant_models::monte_carlo::payoff::asian::{Asian, AsianFixingHistory};
use finstack_quant_models::monte_carlo::pricer::path_dependent::{
    PathDependentPricer, PathDependentPricerConfig,
};
use finstack_quant_models::monte_carlo::process::gbm::{GbmParams, GbmProcess};
use finstack_quant_models::monte_carlo::results::MoneyEstimate;
use finstack_quant_models::types::OptionMarketParams;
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

#[inline(always)]
fn philox_mulhilo(a: u32, b: u32) -> (u32, u32) {
    let prod = (a as u64) * (b as u64);
    ((prod >> 32) as u32, prod as u32)
}

#[inline(always)]
fn philox_u01_pair(seed: u64, stream_id: u64, counter: u64) -> (f64, f64) {
    const PHILOX_M0: u32 = 0xD251_1F53;
    const PHILOX_M1: u32 = 0xCD9E_8D57;
    const PHILOX_W0: u32 = 0x9E37_79B9;
    const PHILOX_W1: u32 = 0xBB67_AE85;
    const SCALE: f64 = 1.0 / (1u64 << 52) as f64;

    let mut v0 = (counter & 0xFFFF_FFFF) as u32;
    let mut v1 = ((counter >> 32) & 0xFFFF_FFFF) as u32;
    let mut v2 = (stream_id & 0xFFFF_FFFF) as u32;
    let mut v3 = ((stream_id >> 32) & 0xFFFF_FFFF) as u32;
    let mut k0 = (seed & 0xFFFF_FFFF) as u32;
    let mut k1 = ((seed >> 32) & 0xFFFF_FFFF) as u32;

    for _ in 0..10 {
        let (hi0, lo0) = philox_mulhilo(v0, PHILOX_M0);
        let (hi1, lo1) = philox_mulhilo(v2, PHILOX_M1);
        v0 = hi1 ^ v1 ^ k0;
        v1 = lo1;
        v2 = hi0 ^ v3 ^ k1;
        v3 = lo0;
        k0 = k0.wrapping_add(PHILOX_W0);
        k1 = k1.wrapping_add(PHILOX_W1);
    }

    let w0 = ((v1 as u64) << 32) | (v0 as u64);
    let w1 = ((v3 as u64) << 32) | (v2 as u64);
    (
        ((w0 >> 12) as f64 + 0.5) * SCALE,
        ((w1 >> 12) as f64 + 0.5) * SCALE,
    )
}

#[inline]
fn fill_philox_std_normals(
    seed: u64,
    stream_id: u64,
    out: &mut [f64],
) -> finstack_quant_core::Result<()> {
    let mut counter = 0_u64;
    let mut i = 0;
    while i + 1 < out.len() {
        let (u1, u2) = philox_u01_pair(seed, stream_id, counter);
        counter = counter.wrapping_add(1);
        let (z1, z2) = finstack_quant_core::math::random::box_muller(u1, u2)?;
        out[i] = z1;
        out[i + 1] = z2;
        i += 2;
    }
    if i < out.len() {
        let (u1, u2) = philox_u01_pair(seed, stream_id, counter);
        let (z1, _) = finstack_quant_core::math::random::box_muller(u1, u2)?;
        out[i] = z1;
    }
    Ok(())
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

#[derive(Clone, Copy, Default)]
struct McCovAccum {
    count: usize,
    x0: f64,
    y0: f64,
    sx: f64,
    sy: f64,
    sxx: f64,
    syy: f64,
    sxy: f64,
}

impl McCovAccum {
    #[inline(always)]
    fn update(&mut self, x: f64, y: f64) {
        if self.count == 0 {
            self.x0 = x;
            self.y0 = y;
            self.count = 1;
        } else {
            let dx = x - self.x0;
            let dy = y - self.y0;
            self.sx += dx;
            self.sy += dy;
            self.sxx += dx * dx;
            self.syy += dy * dy;
            self.sxy += dx * dy;
            self.count += 1;
        }
    }

    fn merge(&mut self, other: &Self) {
        if other.count == 0 {
            return;
        }
        if self.count == 0 {
            *self = *other;
            return;
        }
        let nb = other.count as f64;
        let dx0 = other.x0 - self.x0;
        let dy0 = other.y0 - self.y0;
        self.sx += other.sx + nb * dx0;
        self.sy += other.sy + nb * dy0;
        self.sxx += other.sxx + 2.0 * dx0 * other.sx + nb * dx0 * dx0;
        self.syy += other.syy + 2.0 * dy0 * other.sy + nb * dy0 * dy0;
        self.sxy += other.sxy + dx0 * other.sy + dy0 * other.sx + nb * dx0 * dy0;
        self.count += other.count;
    }

    fn moments(&self) -> (f64, f64, f64, f64, f64) {
        if self.count == 0 {
            (0.0, 0.0, 0.0, 0.0, 0.0)
        } else if self.count == 1 {
            (self.x0, self.y0, 0.0, 0.0, 0.0)
        } else {
            let n = self.count as f64;
            let inv_n = 1.0 / n;
            let d = (self.count - 1) as f64;
            let inv_d = 1.0 / d;
            let mean_x = self.x0 + self.sx * inv_n;
            let mean_y = self.y0 + self.sy * inv_n;
            let m2_x = (self.sxx - self.sx * self.sx * inv_n).max(0.0);
            let m2_y = (self.syy - self.sy * self.sy * inv_n).max(0.0);
            let c_xy = self.sxy - self.sx * self.sy * inv_n;
            (mean_x, mean_y, m2_x * inv_d, m2_y * inv_d, c_xy * inv_d)
        }
    }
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
    ) -> finstack_quant_core::Result<Money> {
        Ok(self.price_internal_with_seed(inst, curves, as_of, false)?.0)
    }

    fn price_internal_with_seed(
        &self,
        inst: &AsianOption,
        curves: &MarketContext,
        as_of: Date,
        capture_seed: bool,
    ) -> finstack_quant_core::Result<(Money, Option<AsianMcSeed>)> {
        inst.validate_past_fixings(as_of)?;
        // Day counts reject reversed dates; expired contracts use their
        // realized payoff without reading live market inputs.
        let t = if as_of >= inst.expiry {
            0.0
        } else {
            inst.day_count
                .year_fraction(as_of, inst.expiry, DayCountContext::default())?
        };

        let (hist_sum, hist_prod_log, hist_count) = inst.accumulated_state(as_of);

        if t <= 0.0 {
            return Ok((
                expired_value(inst, curves, hist_sum, hist_prod_log, hist_count)?,
                None,
            ));
        }

        let disc_curve = curves.get_discount(inst.discount_curve_id.as_str())?;
        let discount_factor = disc_curve.df_between_dates(as_of, inst.expiry)?;
        // Keep drift consistent with date-based discounting: exp(-r * t) == DF(as_of, maturity).
        // A non-positive/non-finite df means a corrupted curve; error rather
        // than silently pricing at a zero rate.
        let r =
            finstack_quant_valuations_core::instruments::pricing::discounting::zero_rate_from_df(
                discount_factor,
                t,
                "AsianOption discount curve",
            )?;

        let spot_scalar = curves.get_price(&inst.spot_id)?;
        let spot =
            finstack_quant_valuations_core::instruments::pricing::market_inputs::scalar_price_amount(
                spot_scalar,
                inst.currency,
            )?;
        finstack_quant_core::validation::validate_f64_positive(
            spot,
            "spot price for asian mc pricer",
        )?;

        let q = finstack_quant_valuations_core::instruments::pricing::market_inputs::resolve_optional_dividend_yield(
            curves,
            inst.div_yield_id.as_ref(),
        )?;

        // Get volatility (override → surface)
        let sigma =
            finstack_quant_valuations_core::instruments::pricing::volatility::resolve_sigma_at(
                &inst.instrument_pricing_overrides.market_quotes,
                curves,
                inst.vol_surface_id.as_str(),
                t,
                inst.strike,
            )?;

        let gbm_params = GbmParams::new(r, q, sigma)?;
        let process = GbmProcess::new(gbm_params);

        let base_cfg =
            finstack_quant_valuations_core::instruments::pricing::monte_carlo::merged_path_config(
                &self.config,
                &inst.instrument_pricing_overrides,
            )?;

        // Exact GBM with a carry schedule knotted at the contractual fixing
        // dates has exact transitions over arbitrary step lengths, so stepping
        // directly across `[0, future_fixing_times..., expiry]` reproduces the
        // exact joint fixing distribution without unobserved daily sub-steps.
        let (fixing_grid, future_fixing_times, drift, fixing_multipliers) = if let Some(sched) =
            prepare_exact_asian_schedule(inst, disc_curve.as_ref(), as_of, t, q)?
        {
            (
                sched.fixing_grid,
                sched.future_fixing_times,
                sched.drift,
                sched.fixing_multipliers,
            )
        } else {
            let grid = map_fixings_to_exact_steps(&inst.fixing_dates, inst.day_count, as_of, t)?;
            let ft = grid.future_times();
            let (d, m) = asian_drift_and_fixing_multipliers(inst, curves, as_of, q)?;
            (grid, ft, d, m)
        };
        let drift_schedule = std::sync::Arc::new(drift);
        let process = process.with_drift_schedule(std::sync::Arc::clone(&drift_schedule));

        let averaging = inst.averaging_method;

        // Derive deterministic seed from instrument ID and scenario

        let seed = inst
            .instrument_pricing_overrides
            .model_config
            .mc_seed(&inst.id);

        let mut config = base_cfg.clone();
        config.seed = seed;
        config.use_parallel = config.use_parallel && config.num_paths >= 1024;

        let mut cached_paths: Option<std::sync::Arc<CachedMcPaths>> = None;
        let mut seed_step_weights: Option<Vec<(usize, f64, f64)>> = None;
        let mut seed_all_unit_weights = false;
        let mut seed_step_dt_sqrt_drift: Option<Vec<(f64, f64, f64)>> = None;

        // If arithmetic averaging, apply geometric-Asian control variate for variance reduction
        let result_money = if matches!(
            inst.averaging_method,
            finstack_quant_models::monte_carlo::payoff::asian::AveragingMethod::Arithmetic
        ) {
            let total_fixings = hist_count + fixing_grid.fixing_steps.len();
            if !config.use_sobol
                && !config.antithetic
                && !config.path_capture.enabled
                && !config.use_parallel
                && config.num_paths > 0
                && total_fixings > 0
                && fixing_multipliers.iter().all(|m| m.is_finite() && *m > 0.0)
                && config.validate().is_ok()
                && discount_factor.is_finite()
                && discount_factor >= 0.0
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
                let mut cov = McCovAccum::default();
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
                    fill_philox_std_normals(config.seed, path_id as u64, z_slice)?;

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
                    cov.update(pay_a * scale_payoff, pay_g * scale_payoff);
                }

                let (mean_x, mean_y, var_x, var_y, cov_xy) = cov.moments();
                let control_analytical = inst.quantity
                    * seasoned_geometric_asian_control(
                        &OptionMarketParams {
                            spot,
                            strike: inst.strike,
                            rate: r,
                            volatility: sigma,
                            time_to_expiry: t,
                            dividend_yield: q,
                            option_type: inst.option_type,
                        },
                        discount_factor,
                        hist_prod_log,
                        hist_count,
                        &future_fixing_times,
                        Some(drift_schedule.as_ref()),
                        Some(&fixing_multipliers),
                    )?;
                let adj = apply_control_variate(
                    mean_x,
                    var_x,
                    mean_y,
                    var_y,
                    cov_xy,
                    control_analytical,
                    config.num_paths,
                );
                let mean_money = MoneyEstimate::from_estimate(adj, inst.currency)?.mean;
                if should_cache {
                    cached_paths = Some(std::sync::Arc::new(CachedMcPaths {
                        seed: config.seed,
                        num_paths: config.num_paths,
                        num_steps,
                        z_all,
                        base_arith_sums,
                        base_log_sums,
                        base_pv_amount: mean_money.amount(),
                    }));
                }
                mean_money
            } else {
                let future_fixing_times = fixing_grid.future_times();
                let pricer = PathDependentPricer::new(config);
                let arith_payoff = Asian::with_history(
                    inst.option_type,
                    inst.strike,
                    inst.quantity,
                    finstack_quant_models::monte_carlo::payoff::asian::AveragingMethod::Arithmetic,
                    fixing_grid.fixing_steps.clone(),
                    AsianFixingHistory {
                        sum: hist_sum,
                        log_sum: hist_prod_log,
                        count: hist_count,
                    },
                )?
                .with_fixing_multipliers(&fixing_multipliers)?;
                let moments = pricer.price_asian_pair(
                    &process,
                    spot,
                    fixing_grid.time_grid.clone(),
                    &arith_payoff,
                    inst.currency,
                    discount_factor,
                )?;

                let n = moments.get_count();
                let (mean_x, mean_y) = (
                    moments.get_mean_x()?.unwrap_or(0.0),
                    moments.get_mean_y()?.unwrap_or(0.0),
                );
                let (var_x, var_y) = (
                    moments.get_variance_x()?.unwrap_or(0.0),
                    moments.get_variance_y()?.unwrap_or(0.0),
                );
                let cov_xy = moments.get_covariance()?.unwrap_or(0.0);

                let control_analytical = inst.quantity
                    * seasoned_geometric_asian_control(
                        &OptionMarketParams {
                            spot,
                            strike: inst.strike,
                            rate: r,
                            volatility: sigma,
                            time_to_expiry: t,
                            dividend_yield: q,
                            option_type: inst.option_type,
                        },
                        discount_factor,
                        hist_prod_log,
                        hist_count,
                        &future_fixing_times,
                        Some(drift_schedule.as_ref()),
                        Some(&fixing_multipliers),
                    )?;
                let adj = apply_control_variate(
                    mean_x,
                    var_x,
                    mean_y,
                    var_y,
                    cov_xy,
                    control_analytical,
                    n,
                );
                MoneyEstimate::from_estimate(adj, inst.currency)?.mean
            }
        } else {
            let pricer = PathDependentPricer::new(config);
            let payoff = Asian::with_history(
                inst.option_type,
                inst.strike,
                inst.quantity,
                averaging,
                fixing_grid.fixing_steps.clone(),
                AsianFixingHistory {
                    sum: hist_sum,
                    log_sum: hist_prod_log,
                    count: hist_count,
                },
            )?
            .with_fixing_multipliers(&fixing_multipliers)?;
            pricer
                .price(
                    &process,
                    spot,
                    fixing_grid.time_grid.clone(),
                    &payoff,
                    inst.currency,
                    discount_factor,
                )?
                .mean
        };

        let mc_seed = if capture_seed
            && matches!(
                inst.averaging_method,
                finstack_quant_models::monte_carlo::payoff::asian::AveragingMethod::Arithmetic
            ) {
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
                t,
                discount_factor,
                spot,
                q,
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

        Ok((result_money, mc_seed))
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
        let (pv, seed) = self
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
        let mut result = ValuationResult::stamped(asian.id(), as_of, pv);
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
    use finstack_quant_valuations_core::instruments::pricing::market_inputs::scalar_price_amount;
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
            )?;
            &owned_base_cfg
        }
    };
    if base_cfg.use_sobol || base_cfg.antithetic || base_cfg.path_capture.enabled {
        return Ok(None);
    }
    base_cfg.validate()?;

    let (t, discount_factor, spot, q) = match seed {
        Some(s) => (s.t, s.discount_factor, s.spot, s.q),
        None => {
            let t = inst
                .day_count
                .year_fraction(as_of, inst.expiry, DayCountContext::default())?;
            if t <= 0.0 {
                return Ok(None);
            }
            let disc_curve = curves.get_discount(inst.discount_curve_id.as_str())?;
            let discount_factor = disc_curve.df_between_dates(as_of, inst.expiry)?;
            let _r = finstack_quant_valuations_core::instruments::pricing::discounting::zero_rate_from_df(
                discount_factor,
                t,
                "AsianOption discount curve",
            )?;
            if !discount_factor.is_finite() || discount_factor < 0.0 {
                return Ok(None);
            }
            let spot_scalar = curves.get_price(&inst.spot_id)?;
            let spot = scalar_price_amount(spot_scalar, inst.currency)?;
            finstack_quant_core::validation::validate_f64_positive(
                spot,
                "spot price for asian fd greeks",
            )?;
            let q = finstack_quant_valuations_core::instruments::pricing::market_inputs::resolve_optional_dividend_yield(
                curves,
                inst.div_yield_id.as_ref(),
            )?;
            (t, discount_factor, spot, q)
        }
    };
    if t <= 0.0 || !discount_factor.is_finite() || discount_factor < 0.0 {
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
            None => {
                finstack_quant_valuations_core::instruments::pricing::volatility::resolve_sigma_at(
                    &inst.instrument_pricing_overrides.market_quotes,
                    curves,
                    inst.vol_surface_id.as_str(),
                    t,
                    inst.strike,
                )?
            }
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

    let (hist_sum, hist_prod_log, hist_count) = inst.accumulated_state(as_of);
    let (owned_grid, owned_ft, owned_drift, owned_mults);
    let (fixing_grid, future_fixing_times, drift, fixing_multipliers) = match seed {
        Some(s) => (
            &s.schedule.fixing_grid,
            s.schedule.future_fixing_times.as_slice(),
            s.schedule.drift.as_ref(),
            s.schedule.fixing_multipliers.as_slice(),
        ),
        None => {
            let disc_curve = curves.get_discount(inst.discount_curve_id.as_str())?;
            if let Some(sched) =
                prepare_exact_asian_schedule(inst, disc_curve.as_ref(), as_of, t, q)?
            {
                owned_grid = sched.fixing_grid;
                owned_ft = sched.future_fixing_times;
                owned_drift = sched.drift;
                owned_mults = sched.fixing_multipliers;
            } else {
                owned_grid =
                    map_fixings_to_exact_steps(&inst.fixing_dates, inst.day_count, as_of, t)?;
                owned_ft = owned_grid.future_times();
                let (d, m) = asian_drift_and_fixing_multipliers(inst, curves, as_of, q)?;
                owned_drift = d;
                owned_mults = m;
            }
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
    if total_fixings == 0 {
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
        let mut local_covs = [McCovAccum::default(); 9];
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
                    local_covs[k * 3 + j].update(x, y);
                }
            }
        }
        (local_covs, Some(cached.base_pv_amount))
    } else {
        let simulate_range = |start_path: usize,
                              end_path: usize|
         -> finstack_quant_core::Result<Option<[McCovAccum; 9]>> {
            let mut local_covs = [McCovAccum::default(); 9];
            let mut z_buf = vec![0.0_f64; num_steps];
            for path_id in start_path..end_path {
                fill_philox_std_normals(mc_seed, path_id as u64, &mut z_buf)?;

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
                        local_covs[k * 3 + j].update(x, y);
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
            let mut merged = [McCovAccum::default(); 9];
            for maybe_chunk in chunk_covs {
                let Some(chunk) = maybe_chunk else {
                    return Ok(None);
                };
                for (dst, src) in merged.iter_mut().zip(chunk.iter()) {
                    dst.merge(src);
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
            let (mean_x, mean_y, var_x, var_y, cov_xy) = covs[k * 3 + j].moments();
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
                    crate::exotics::asian_option::types::average_intrinsic(
                        inst.option_type,
                        geo_avg_all,
                        inst.strike,
                    ) * discount_factor
                } else {
                    finstack_quant_models::closed_form::black76_price(
                        fwd_x,
                        inst.strike,
                        discount_factor,
                        var_x_geo.sqrt(),
                        1.0,
                        inst.option_type,
                    )?
                    .max(0.0)
                }
            };
            let control_analytical = inst.quantity * control_unit;
            let adj =
                apply_control_variate(mean_x, var_x, mean_y, var_y, cov_xy, control_analytical, n);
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
    use super::{fast_exp, fill_philox_std_normals};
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
    fn inline_philox_normals_match_models_rng_bit_for_bit() {
        for seed in [0_u64, 42, 0xDEAD_BEEF_CAFE_BABE] {
            for stream in [0_u64, 1, 199] {
                for len in [1usize, 5, 6, 13] {
                    let mut ref_buf = vec![0.0_f64; len];
                    let mut fast_buf = vec![0.0_f64; len];
                    let base = PhiloxRng::new(seed);
                    let mut sub = base.substream(stream);
                    assert!(sub.fill_std_normals(&mut ref_buf).is_ok());
                    assert!(fill_philox_std_normals(seed, stream, &mut fast_buf).is_ok());
                    for idx in 0..len {
                        assert_eq!(
                            fast_buf[idx].to_bits(),
                            ref_buf[idx].to_bits(),
                            "mismatch seed={seed} stream={stream} len={len} idx={idx}"
                        );
                    }
                }
            }
        }
    }
}
