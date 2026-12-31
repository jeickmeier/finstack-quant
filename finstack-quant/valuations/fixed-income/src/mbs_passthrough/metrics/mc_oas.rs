//! Monte Carlo Option-Adjusted Spread (OAS) for agency MBS.
//!
//! Computes OAS using stochastic interest rate paths (Hull-White 1-factor)
//! with rate-dependent prepayment speeds, following the market-standard
//! approach used by Bloomberg, QuantLib, and other professional systems.
//!
//! # Methodology
//!
//! 1. Simulate N interest rate paths using HW1F exact discretization
//! 2. For each path, project cashflows with rate-dependent prepayment
//! 3. Average each month's cashflows discounted at the simulated short rates
//! 4. Apply OAS discounting to these monthly coefficients to get the model price.
//!    The OAS is semiannual unless `model_config.oas_quote_compounding` is set,
//!    and adds to the discount curve's zero rate to each payment on that basis
//! 5. Use Brent's method to find OAS that equates model price to market price
//!
//! # Prepayment Model
//!
//! The standard PSA model is modified with a rate-dependent multiplier:
//! - When rates fall (refinancing incentive), prepayment speeds increase
//! - When rates rise, prepayment speeds decrease (lock-in effect)
//!
//! The multiplier is:
//! ```text
//! multiplier = exp(-β × (rate - base_rate))
//! ```
//! where β defaults to the module-shared [`super::PREPAY_RATE_SENSITIVITY`]
//! (`ln(2)/0.01 ≈ 69.3`, i.e. prepayment speed roughly doubles per 100 bp
//! rate drop) so the MC-OAS engine and the effective duration/convexity
//! engine price the prepayment option consistently.
//!
//! # References
//!
//! - Fabozzi, F. J. (2016). *Bond Markets, Analysis, and Strategies*. Pearson.
//! - Hayre, L. (2001). *Salomon Smith Barney Guide to Mortgage-Backed and
//!   Asset-Backed Securities*. John Wiley & Sons.
//! - O'Kane, D. (2008). *Modelling Single-name and Multi-name Credit
//!   Derivatives*. John Wiley & Sons. `docs/REFERENCES.md#o-kane-2008`

use crate::mbs_passthrough::AgencyMbsPassthrough;
use crate::mbs_passthrough::pricer::{
    first_unpaid_accrual_start, pool_month_step, quote_basis_pool, settlement_accrued_interest,
};
use finstack_quant_core::dates::{Date, DayCount, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::Compounding;
use finstack_quant_core::math::solver::BrentSolver;
use finstack_quant_core::math::time_grid::TimeGrid;
use finstack_quant_core::{Error, Result};
use finstack_quant_models::monte_carlo::rng::philox::PhiloxRng;
use finstack_quant_models::monte_carlo::traits::RandomStream;
use finstack_quant_models::rates::clock::model_time;
use finstack_quant_models::rates::hull_white::HullWhiteParams;
use finstack_quant_models::rates::hw1f::{FittedHullWhite, FittedHullWhiteStep};

/// Default number of Monte Carlo paths when `model_config.mc_paths` is unset.
const DEFAULT_NUM_PATHS: usize = 512;

/// Brent solver tolerance for the OAS root-find (decimal spread).
const OAS_TOLERANCE: f64 = 1e-7;

/// Hull-White mean reversion κ used when the pool supplies no override.
const DEFAULT_HW1F_MEAN_REVERSION: f64 = 0.05;

/// Hull-White short-rate volatility σ used when the pool supplies no override.
const DEFAULT_HW1F_SIGMA: f64 = 0.01;

/// Monte Carlo OAS sampling and model parameters resolved for one pool.
///
/// Each path simulates the pool's WAM in monthly steps, and prepayment uses
/// the module-shared [`super::PREPAY_RATE_SENSITIVITY`].
#[derive(Debug, Clone)]
pub(crate) struct McOasConfig {
    /// Number of simulation paths.
    pub num_paths: usize,
    /// Hull-White mean reversion speed κ.
    pub hw1f_mean_reversion: f64,
    /// Hull-White short-rate volatility σ.
    pub hw1f_sigma: f64,
    /// Root RNG seed for the rate paths.
    pub seed: u64,
    /// Compounding of the OAS.
    pub oas_compounding: Compounding,
}

impl McOasConfig {
    /// Resolve the configuration from the pool's
    /// `instrument_pricing_overrides.model_config`.
    ///
    /// `mc_paths` defaults to 512 paths (capped by the workspace path limit);
    /// the seed is `model_config.mc_seed(&mbs.id, "base")`, so bump-and-reprice uses
    /// common random numbers. `hw1f_mean_reversion` and `hw1f_sigma` must be
    /// supplied together; without them κ = 5% and σ = 1%. The OAS is semiannual
    /// unless `oas_quote_compounding` is set.
    ///
    /// # Arguments
    ///
    /// * `mbs` - Pool whose identifier seeds the paths and whose model
    ///   overrides supply the path count and Hull-White parameters.
    ///
    /// # Errors
    ///
    /// Returns a validation error for a `hw1f_sigma_schedule`, a partial
    /// Hull-White pair, a path count above the workspace cap or a simple OAS
    /// compounding.
    pub(crate) fn resolve(mbs: &AgencyMbsPassthrough) -> Result<Self> {
        let model = &mbs.instrument_pricing_overrides.model_config;
        if model.hw1f_sigma_schedule.is_some() {
            return Err(Error::Validation(
                "MBS MC-OAS takes a scalar hw1f_sigma; hw1f_sigma_schedule is not supported".into(),
            ));
        }
        let (hw1f_mean_reversion, hw1f_sigma) = match (model.hw1f_mean_reversion, model.hw1f_sigma)
        {
            (None, None) => (DEFAULT_HW1F_MEAN_REVERSION, DEFAULT_HW1F_SIGMA),
            (Some(kappa), Some(sigma)) => (kappa, sigma),
            _ => {
                return Err(Error::Validation(
                    "MBS MC-OAS requires hw1f_mean_reversion and hw1f_sigma together".into(),
                ));
            }
        };
        Ok(Self {
            num_paths:
                finstack_quant_valuations_core::instruments::pricing::monte_carlo::resolve_mc_paths(
                    model.mc_paths,
                    DEFAULT_NUM_PATHS,
                )?,
            hw1f_mean_reversion,
            hw1f_sigma,
            seed: model.mc_seed(&mbs.id, "base"),
            oas_compounding: model.oas_compounding(Compounding::SEMI_ANNUAL)?,
        })
    }
}

/// Maximum number of contiguous path blocks for bounded scratch storage.
const MAX_BLOCKS: usize = 32;

/// Precomputed Hull-White simulation grid and index lookups shared across paths.
struct PreparedHwGrid {
    intervals: Vec<FittedHullWhiteStep>,
    resets: Vec<usize>,
    payments: Vec<usize>,
    initial_rate: f64,
}

/// Reusable per-worker scratch buffers for single-path Hull-White simulation.
struct PathScratch<'a> {
    rates: &'a mut [f64],
    discounts: &'a mut [f64],
    path_rates: &'a mut [f64],
    path_discounts: &'a mut [f64],
}

fn prepare_hw_grid(model: &FittedHullWhite, steps: &McStepSchedule) -> Result<PreparedHwGrid> {
    let mut times = vec![0.0];
    times.extend_from_slice(&steps.reset_times);
    times.extend_from_slice(&steps.payment_times);
    times.sort_unstable_by(f64::total_cmp);
    times.dedup();
    let grid = TimeGrid::from_times(times)?;
    let intervals = model.prepare_grid(&grid)?;
    let indices = |times: &[f64]| {
        times
            .iter()
            .map(|&t| grid.get_index(t))
            .collect::<Result<Vec<_>>>()
    };
    let resets = indices(&steps.reset_times)?;
    let payments = indices(&steps.payment_times)?;
    let initial_rate = model.get_initial_rate()?;
    Ok(PreparedHwGrid {
        intervals,
        resets,
        payments,
        initial_rate,
    })
}

fn simulate_single_path(
    prepared: &PreparedHwGrid,
    base_rng: &PhiloxRng,
    path_id: usize,
    scratch: &mut PathScratch<'_>,
) -> Result<()> {
    let mut rng = base_rng.substream(path_id as u64);
    let mut x = 0.0;
    let mut log_bank = 0.0;
    scratch.rates[0] = prepared.initial_rate;
    scratch.discounts[0] = 1.0;
    for (i, step) in prepared.intervals.iter().enumerate() {
        let mut z = [0.0; 2];
        rng.fill_std_normals(&mut z)?;
        let (next, increment) = step.advance(x, z[0], z[1])?;
        x = next;
        log_bank += increment;
        scratch.rates[i + 1] = step.short_rate(x);
        scratch.discounts[i + 1] = (-log_bank).exp();
        if !scratch.rates[i + 1].is_finite()
            || !scratch.discounts[i + 1].is_finite()
            || scratch.discounts[i + 1] <= 0.0
        {
            return Err(Error::Internal(
                "MBS Hull–White path output out of range".into(),
            ));
        }
    }
    for (dst, &idx) in scratch.path_rates.iter_mut().zip(&prepared.resets) {
        *dst = scratch.rates[idx];
    }
    for (dst, &idx) in scratch.path_discounts.iter_mut().zip(&prepared.payments) {
        *dst = scratch.discounts[idx];
    }
    Ok(())
}

fn merge_block_coefficients(blocks: Vec<Vec<f64>>, num_steps: usize, num_paths: usize) -> Vec<f64> {
    let mut coefficients = vec![0.0; num_steps];
    for block in blocks {
        for (coefficient, contribution) in coefficients.iter_mut().zip(block) {
            *coefficient += contribution;
        }
    }
    if num_paths > 0 {
        for coefficient in &mut coefficients {
            *coefficient /= num_paths as f64;
        }
    }
    coefficients
}

/// Path observations at the pool's contractual dates.
#[cfg(test)]
struct RatePath {
    /// Short rate at each projected accrual start (time zero for in-flight periods).
    rates: Vec<f64>,
    /// Inverse pathwise money-market account at each actual payment date.
    payment_discounts: Vec<f64>,
}

#[cfg(test)]
fn simulate_rate_paths(
    model: &FittedHullWhite,
    steps: &McStepSchedule,
    num_paths: usize,
    seed: u64,
) -> Result<Vec<RatePath>> {
    let prepared = prepare_hw_grid(model, steps)?;
    let mut rates = vec![prepared.initial_rate; prepared.intervals.len() + 1];
    let mut discounts = vec![1.0; prepared.intervals.len() + 1];
    let mut path_rates = vec![0.0; prepared.resets.len()];
    let mut path_discounts = vec![0.0; prepared.payments.len()];
    let mut paths = Vec::with_capacity(num_paths);
    let base_rng = PhiloxRng::with_stream(seed, 0);
    for path_id in 0..num_paths {
        let mut scratch = PathScratch {
            rates: &mut rates,
            discounts: &mut discounts,
            path_rates: &mut path_rates,
            path_discounts: &mut path_discounts,
        };
        simulate_single_path(&prepared, &base_rng, path_id, &mut scratch)?;
        paths.push(RatePath {
            rates: path_rates.clone(),
            payment_discounts: path_discounts.clone(),
        });
    }
    Ok(paths)
}

/// Per-step accrual and payment schedule shared by every simulated path.
///
/// Precomputed once per valuation so that the MC engine projects the same
/// accrual periods as the deterministic pricer
/// ([`generate_cashflows`](crate::mbs_passthrough::pricer::generate_cashflows)):
/// projection starts at [`first_unpaid_accrual_start`] (including a
/// prior-month accrual whose delayed payment is still outstanding), interest
/// accrues on the pool's day-count fraction over the actual calendar month,
/// and prepayment seasoning is measured at each accrual period end.
struct McStepSchedule {
    /// Agency payment date of each accrual month.
    payment_dates: Vec<Date>,
    /// ACT/365F times of the rate observations and bank-account payments.
    reset_times: Vec<f64>,
    payment_times: Vec<f64>,
    /// Actual payment times on the OAS quotation clock.
    spread_times: Vec<f64>,
    /// Pool day-count year fraction of each accrual month.
    accrual_fractions: Vec<f64>,
    /// Base (rate-unadjusted) SMM of each step from the pool's prepayment
    /// model at the pool seasoning of the accrual period end, exactly as in
    /// the deterministic pricer. Validated finite and in `[0, 1]`.
    base_smms: Vec<f64>,
}

impl McStepSchedule {
    fn len(&self) -> usize {
        self.payment_times.len()
    }
}

/// Build the [`McStepSchedule`] for `num_steps` monthly projection steps.
fn mc_step_schedule(
    mbs: &AgencyMbsPassthrough,
    as_of: Date,
    num_steps: usize,
    curve_day_count: DayCount,
    curve_context: DayCountContext<'_>,
) -> Result<McStepSchedule> {
    use finstack_quant_core::dates::DateExt;

    let start_month = first_unpaid_accrual_start(mbs, as_of)?;
    let projection_months = i32::try_from(num_steps).map_err(|_| {
        finstack_quant_core::Error::Validation(
            "MBS projection months exceed supported range".into(),
        )
    })?;
    start_month.add_months(projection_months)?;

    let mut payment_dates = Vec::with_capacity(num_steps);
    let mut payment_times = Vec::with_capacity(num_steps);
    let mut spread_times = Vec::with_capacity(num_steps);
    let mut reset_times = Vec::with_capacity(num_steps);
    let mut accrual_fractions = Vec::with_capacity(num_steps);
    let mut base_smms = Vec::with_capacity(num_steps);
    for m in 0..num_steps {
        let period_start = start_month.add_months(m as i32)?;
        let accrual_end = period_start.add_months(1)?;
        let payment_date = mbs.payment_date_for_accrual_period(period_start)?;
        reset_times.push(model_time(as_of, period_start.max(as_of)));
        payment_dates.push(payment_date);
        payment_times.push(model_time(as_of, payment_date));
        spread_times.push(curve_day_count.year_fraction(as_of, payment_date, curve_context)?);
        accrual_fractions.push(mbs.day_count.year_fraction(
            period_start,
            accrual_end,
            DayCountContext::default(),
        )?);
        base_smms.push(mbs.smm(accrual_end)?);
    }
    Ok(McStepSchedule {
        payment_dates,
        reset_times,
        payment_times,
        spread_times,
        accrual_fractions,
        base_smms,
    })
}

/// Numerical safety cap on the adjusted SMM.
///
/// This is **not a market convention** — it is a guard against full-balance
/// prepayment in a single month, which would zero out the remaining schedule
/// and risk divide-by-zero / NaN in downstream amortization. A 0.9999 cap
/// implies a residual ≥ 1bp of pool balance per month, which is below MC
/// noise and below any rationally observable prepayment behavior.
///
/// Do not raise to 1.0 (degenerate balance) and do not lower below ~0.99 (real
/// pool data, e.g. burnout-adjusted refi waves, can plausibly clear ≥ 99% in a
/// single month under extreme rate moves).
pub(super) const SMM_SAFETY_CAP: f64 = 0.9999;

/// Compute rate-dependent SMM (Single Monthly Mortality) from the base PSA model.
///
/// The base SMM from the PSA model is adjusted by a multiplier that depends on
/// the current short rate relative to the base rate:
///
/// ```text
/// adjusted_smm = base_smm × exp(-β × (current_rate - base_rate))
/// ```
///
/// This captures the refinancing incentive: lower rates → faster prepayment.
/// The output is clamped to `[0.0, SMM_SAFETY_CAP]` for numerical robustness;
/// see [`SMM_SAFETY_CAP`] for the rationale.
fn rate_adjusted_smm(base_smm: f64, current_rate: f64, base_rate: f64, sensitivity: f64) -> f64 {
    if base_smm <= 0.0 {
        return 0.0;
    }
    let exponent = (-sensitivity * (current_rate - base_rate)).min(700.0);
    let multiplier = exponent.exp();
    (base_smm * multiplier).clamp(0.0, SMM_SAFETY_CAP)
}

/// Add one path's zero-OAS discounted cashflows to the monthly coefficients.
///
/// Prepayment and amortization depend on the path's rates, not the trial OAS,
/// so each path is projected only once before the spread solver starts.
///
/// The projection grid, accrual fractions, and seasoning come from the
/// precomputed [`McStepSchedule`], which mirrors the deterministic pricer:
/// step 0 is the earliest unpaid accrual period (possibly a prior-month
/// in-flight receivable), interest accrues on the pool day-count over the
/// actual calendar month, and the PSA/CPR ramp reflects the true pool age.
///
fn accumulate_zero_oas_cashflows_slices(
    mbs: &AgencyMbsPassthrough,
    rates: &[f64],
    payment_discounts: &[f64],
    base_rate: f64,
    prepay_sensitivity: f64,
    steps: &McStepSchedule,
    coefficients: &mut [f64],
) {
    let mut balance = mbs.current_face.amount();

    let wam = mbs.wam_months as usize;
    let num_steps = rates.len().min(wam).min(steps.len());

    for (month, coefficient) in coefficients.iter_mut().enumerate().take(num_steps) {
        if balance <= 0.0 {
            break;
        }

        let current_rate = rates[month];
        let base_smm = steps.base_smms[month];

        // Rate-adjusted SMM
        let smm = rate_adjusted_smm(base_smm, current_rate, base_rate, prepay_sensitivity);

        // `wam_months` is the remaining WAM at `as_of`, so at projection step `month`
        // (0-based) there are `wam_months − month` level payments left, including
        // the current one (same convention as the deterministic pricer).
        let step = pool_month_step(
            balance,
            wam.saturating_sub(month) as u32,
            mbs.wac,
            smm,
            mbs.coupon,
            steps.accrual_fractions[month],
        );
        let (scheduled_principal, prepayment, interest) =
            (step.scheduled_principal, step.prepayment, step.interest);

        // Total cashflow
        let total_cf = scheduled_principal + prepayment + interest;

        *coefficient += total_cf * payment_discounts[month];

        balance = step.ending_balance;
    }
}

#[cfg(test)]
fn accumulate_zero_oas_cashflows(
    mbs: &AgencyMbsPassthrough,
    path: &RatePath,
    base_rate: f64,
    prepay_sensitivity: f64,
    steps: &McStepSchedule,
    coefficients: &mut [f64],
) {
    accumulate_zero_oas_cashflows_slices(
        mbs,
        &path.rates,
        &path.payment_discounts,
        base_rate,
        prepay_sensitivity,
        steps,
        coefficients,
    );
}

/// Mean monthly zero-OAS discounted cashflows, simulated and accumulated in
/// bounded blocks without retaining per-path `RatePath` storage.
///
/// Fixed contiguous blocks bound scratch storage to at most 32 monthly
/// vectors. Indexed collection and an ordered serial merge keep the arithmetic
/// independent of Rayon scheduling and thread count; WASM uses the same blocks.
fn mean_zero_oas_cashflows_fused(
    mbs: &AgencyMbsPassthrough,
    model: &FittedHullWhite,
    base_rate: f64,
    prepay_sensitivity: f64,
    steps: &McStepSchedule,
    config: &McOasConfig,
) -> Result<Vec<f64>> {
    let num_paths = config.num_paths;
    let prepared = prepare_hw_grid(model, steps)?;
    let base_rng = PhiloxRng::with_stream(config.seed, 0);
    let block_len = num_paths.div_ceil(MAX_BLOCKS).max(1);
    let num_blocks = num_paths.div_ceil(block_len);

    let blocks = finstack_quant_core::parallel::try_map_ordered(
        0..num_blocks,
        |block_idx| -> Result<Vec<f64>> {
            let start = block_idx * block_len;
            let end = (start + block_len).min(num_paths);
            let mut rates = vec![prepared.initial_rate; prepared.intervals.len() + 1];
            let mut discounts = vec![1.0; prepared.intervals.len() + 1];
            let mut path_rates = vec![0.0; prepared.resets.len()];
            let mut path_discounts = vec![0.0; prepared.payments.len()];
            let mut coefficients = vec![0.0; steps.len()];
            for path_id in start..end {
                let mut scratch = PathScratch {
                    rates: &mut rates,
                    discounts: &mut discounts,
                    path_rates: &mut path_rates,
                    path_discounts: &mut path_discounts,
                };
                simulate_single_path(&prepared, &base_rng, path_id, &mut scratch)?;
                accumulate_zero_oas_cashflows_slices(
                    mbs,
                    &path_rates,
                    &path_discounts,
                    base_rate,
                    prepay_sensitivity,
                    steps,
                    &mut coefficients,
                );
            }
            Ok(coefficients)
        },
    )?;

    Ok(merge_block_coefficients(blocks, steps.len(), num_paths))
}

/// Mean monthly zero-OAS discounted cashflows, prepared once per valuation.
///
/// Fixed contiguous blocks bound scratch storage to at most 32 monthly
/// vectors. Indexed collection and an ordered serial merge keep the arithmetic
/// independent of Rayon scheduling and thread count; WASM uses the same blocks.
#[cfg(test)]
fn mean_zero_oas_cashflows(
    mbs: &AgencyMbsPassthrough,
    paths: &[RatePath],
    base_rate: f64,
    prepay_sensitivity: f64,
    steps: &McStepSchedule,
) -> Vec<f64> {
    let block_len = paths.len().div_ceil(MAX_BLOCKS).max(1);
    let num_blocks = paths.len().div_ceil(block_len);
    let blocks = finstack_quant_core::parallel::try_map_ordered(
        0..num_blocks,
        |block_idx| -> Result<Vec<f64>> {
            let start = block_idx * block_len;
            let end = (start + block_len).min(paths.len());
            let mut coefficients = vec![0.0; steps.len()];
            for path in &paths[start..end] {
                accumulate_zero_oas_cashflows(
                    mbs,
                    path,
                    base_rate,
                    prepay_sensitivity,
                    steps,
                    &mut coefficients,
                );
            }
            Ok(coefficients)
        },
    )
    .expect("infallible block projection");

    merge_block_coefficients(blocks, steps.len(), paths.len())
}

/// Continuously compounded zero rate of the discount curve from `as_of` to each
/// payment, on the OAS quotation clock.
fn payment_zero_rates(
    discount: &dyn Discounting,
    as_of: Date,
    steps: &McStepSchedule,
) -> Result<Vec<f64>> {
    steps
        .payment_dates
        .iter()
        .zip(&steps.spread_times)
        .map(|(&date, &time)| {
            if time > 0.0 {
                Ok(-discount.df_between_dates(as_of, date)?.ln() / time)
            } else {
                Ok(0.0)
            }
        })
        .collect()
}

/// Value of the monthly coefficients at `oas`, added on `compounding` to the
/// zero rate of each payment.
fn spread_value(
    coefficients: &[f64],
    payment_times: &[f64],
    zero_rates: &[f64],
    compounding: Compounding,
    oas: f64,
) -> Result<f64> {
    let mut value = finstack_quant_core::math::summation::NeumaierAccumulator::default();
    for ((&coefficient, &time), &zero_rate) in
        coefficients.iter().zip(payment_times).zip(zero_rates)
    {
        // Fully paid-off months have no contribution. Do not turn a zero
        // tail into NaN by evaluating an overflowing long-horizon factor.
        if coefficient != 0.0 {
            let shift = compounding.continuous_spread_shift(zero_rate, oas)?;
            value.add(coefficient * (-shift * time).exp())?;
        }
    }
    value.get_total()
}

/// Calculate Monte Carlo OAS for an agency MBS.
///
/// Uses stochastic interest rate paths with rate-dependent prepayment to
/// compute the OAS that equates the average discounted cashflow to the
/// market price.
///
/// # Arguments
///
/// * `mbs` - Agency MBS passthrough instrument
/// * `market_price_pct` - Clean price as a percentage of current face (e.g., 98.5);
///   calendar-month accrued interest at `as_of` is added to the solver target.
///   The target buys the settlement-month accrual onward, so the projection
///   excludes the prior month's in-flight payment (see `quote_basis_pool`).
/// * `market` - Market context with discount curves
/// * `as_of` - Valuation date
/// * `config` - Monte Carlo configuration with at least one independent path,
///   Hull-White parameters and a deterministic root seed.
///
/// # Returns
///
/// Option-adjusted spread in decimal (for example, `0.01` for 100 bp) on
/// `config.oas_compounding`.
pub(crate) fn calculate_mc_oas(
    mbs: &AgencyMbsPassthrough,
    market_price_pct: f64,
    market: &MarketContext,
    as_of: Date,
    config: &McOasConfig,
) -> Result<f64> {
    if config.num_paths == 0 {
        return Err(Error::Validation(
            "MBS MC-OAS requires at least one simulation path".into(),
        ));
    }

    // The clean quote plus settlement-month accrued buys the settlement-month
    // accrual onward, so project the pool the buyer receives: the prior
    // month's in-flight P&I belongs to the seller.
    let quote_pool = quote_basis_pool(mbs, as_of)?;
    let mbs = &quote_pool;
    let market_price = market_price_pct / 100.0 * mbs.current_face.amount()
        + settlement_accrued_interest(mbs, as_of)?;

    let discount_curve = market.get_discount(&mbs.discount_curve_id)?;
    let num_steps = mbs.wam_months as usize;
    // Validate the calendar horizon before allocating rate paths.
    let steps = mc_step_schedule(
        mbs,
        as_of,
        num_steps,
        discount_curve.day_count(),
        discount_curve.day_count_context(),
    )?;

    let zero_rates = payment_zero_rates(discount_curve.as_ref(), as_of, &steps)?;

    let hw = HullWhiteParams::constant(config.hw1f_mean_reversion, config.hw1f_sigma)?;
    let model = FittedHullWhite::new(hw, discount_curve, as_of)?;
    let initial_rate = model.get_initial_rate()?;
    // Projection and path discounting are independent of OAS. The objective
    // only applies spread discounting to the mean monthly coefficients.
    let coefficients = mean_zero_oas_cashflows_fused(
        mbs,
        &model,
        initial_rate,
        super::PREPAY_RATE_SENSITIVITY,
        &steps,
        config,
    )?;
    let objective = |oas: f64| {
        Ok(spread_value(
            &coefficients,
            &steps.spread_times,
            &zero_rates,
            config.oas_compounding,
            oas,
        )? - market_price)
    };

    // Solve for OAS using Brent's method
    let solver = BrentSolver::new(OAS_TOLERANCE, 200)?;

    let oas = solver.solve(objective, 0.0, -0.10, 0.20, 0.05, 10).map_err(|e| {
        Error::Validation(format!(
            "MC OAS Brent solver failed to converge within bounds [-10%, 20%]: {e}. \
             Check that market price {market_price_pct} pct is within the model's reachable PV range."
        ))
    })?;
    // Verify the solved OAS reprices the target dirty price within tolerance (Rec 14).
    let residual = objective(oas)?.abs();
    let tol = 1e-6 * mbs.current_face.amount().max(1.0);
    if !residual.is_finite() || residual > tol {
        return Err(Error::Validation(format!(
            "MBS '{}' MC OAS {oas} failed repricing residual check: |PV(oas) - target| = {residual} > {tol}",
            mbs.id
        )));
    }
    Ok(oas)
}

#[cfg(test)]
#[path = "tests/mc_oas.rs"]
mod tests;

#[cfg(test)]
mod production_mortgage_audit {
    use super::*;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use time::macros::date;

    #[test]
    fn mbs_clean_quote_reprices_at_zero_oas_in_zero_vol_limit() {
        let as_of = date!(2024 - 01 - 15);
        let mut mbs = AgencyMbsPassthrough::example().expect("mbs");
        mbs.issue_date = date!(2024 - 01 - 01);
        mbs.wam_months = 12;
        mbs.maturity = date!(2025 - 01 - 01);
        let market = MarketContext::new()
            .insert(
                DiscountCurve::builder("USD-OIS")
                    .base_date(as_of)
                    .knots([(0.0, 1.0), (5.0, 1.0)])
                    .day_count(finstack_quant_core::dates::DayCount::Act365F)
                    .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                    .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                    .build()
                    .expect("curve"),
            )
            .expect("insert market curve");
        // Offline 12-month annuity-ratio projection at 100 PSA (January
        // 2024 is PSA month 1), flat zero rates and 14 days of 30/360
        // accrued, in clean price points.
        let clean = 102.021_272_042_840_27;
        let config = McOasConfig {
            num_paths: 2,
            hw1f_sigma: 1e-10,
            ..McOasConfig::resolve(&mbs).expect("config")
        };
        let oas = calculate_mc_oas(&mbs, clean, &market, as_of, &config).expect("oas");
        assert!(oas.abs() < 1e-8, "oas {oas}");
    }

    /// A clean quote buys the settlement-month accrual onward: the prior
    /// month's P&I, still in flight until the agency payment date, belongs to
    /// the seller. The same pool quoted at the same clean price before
    /// (Feb 10) and after (Feb 27) the Feb 26 payment of the January accrual
    /// must solve to the same OAS.
    ///
    /// Hand check of the tolerance: with a flat 4% curve and a 4% pass-through
    /// the dirty target and the projected PV both carry at ~4%/yr over the 17
    /// days, so the residual carry mismatch is below 0.01 price points on a
    /// ~6-year duration pool, i.e. well under 0.1 bp. Before the fix the
    /// Feb 10 solve priced the in-flight January flow against a target that
    /// excludes it: 6.80 bp on Feb 10 versus 2.41 bp on Feb 27.
    #[test]
    fn mc_oas_is_stable_across_the_in_flight_payment_date() {
        let mut mbs = AgencyMbsPassthrough::example().expect("mbs");
        mbs.issue_date = date!(2023 - 01 - 01);
        mbs.maturity = date!(2053 - 01 - 01);
        mbs.wam_months = 347;
        let quote = 99.5;
        let config = McOasConfig {
            num_paths: 2,
            hw1f_sigma: 1e-10,
            ..McOasConfig::resolve(&mbs).expect("config")
        };
        let oas_at = |as_of: Date| {
            let market = MarketContext::new()
                .insert(
                    DiscountCurve::builder("USD-OIS")
                        .base_date(as_of)
                        .knots([(0.0, 1.0), (40.0, 0.201_896_517_994_655_38)])
                        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
                        .day_count(finstack_quant_core::dates::DayCount::Act365F)
                        .extrapolation(
                            finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
                        )
                        .build()
                        .expect("curve"),
                )
                .expect("insert market curve");
            calculate_mc_oas(&mbs, quote, &market, as_of, &config).expect("oas")
        };
        let before = oas_at(date!(2024 - 02 - 10));
        let after = oas_at(date!(2024 - 02 - 27));
        assert!(
            (before - after).abs() < 1e-5,
            "OAS must not jump across the payment date: before={before} after={after}"
        );
        assert!(
            (before - 6.804e-4).abs() > 1e-5,
            "Feb 10 OAS must no longer price the seller's in-flight January flow"
        );
    }

    #[test]
    fn rate_adjusted_smm_handles_extreme_negative_shock_without_nan() {
        let zero_base = rate_adjusted_smm(0.0, -20.0, 0.05, 69.3);
        assert_eq!(zero_base, 0.0);

        let positive_base = rate_adjusted_smm(0.01, -20.0, 0.05, 69.3);
        assert_eq!(positive_base, SMM_SAFETY_CAP);
    }
}

#[cfg(test)]
#[path = "../../../tests/performance/mc_oas.rs"]
mod mbs_oas_performance_accuracy;
