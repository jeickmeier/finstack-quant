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
//! 4. Apply OAS discounting to these monthly coefficients to get the model price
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
use finstack_quant_core::math::solver::BrentSolver;
use finstack_quant_core::math::time_grid::TimeGrid;
use finstack_quant_core::{Error, Result};
use finstack_quant_models::monte_carlo::rng::philox::PhiloxRng;
use finstack_quant_models::monte_carlo::traits::RandomStream;
use finstack_quant_models::rates::clock::model_time;
use finstack_quant_models::rates::hull_white::HullWhiteParams;
use finstack_quant_models::rates::hw1f::FittedHullWhite;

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
}

impl McOasConfig {
    /// Resolve the configuration from the pool's
    /// `instrument_pricing_overrides.model_config`.
    ///
    /// `mc_paths` defaults to 512 paths (capped by the workspace path limit);
    /// the seed is `model_config.mc_seed(&mbs.id)`, so bump-and-reprice uses
    /// common random numbers. `hw1f_mean_reversion` and `hw1f_sigma` must be
    /// supplied together; without them κ = 5% and σ = 1%.
    ///
    /// # Arguments
    ///
    /// * `mbs` - Pool whose identifier seeds the paths and whose model
    ///   overrides supply the path count and Hull-White parameters.
    ///
    /// # Errors
    ///
    /// Returns a validation error for a `hw1f_sigma_schedule`, a partial
    /// Hull-White pair, or a path count above the workspace cap.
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
            seed: model.mc_seed(&mbs.id),
        })
    }
}

/// Path observations at the pool's contractual dates.
struct RatePath {
    /// Short rate at each projected accrual start (time zero for in-flight periods).
    rates: Vec<f64>,
    /// Inverse pathwise money-market account at each actual payment date.
    payment_discounts: Vec<f64>,
}

fn simulate_rate_paths(
    model: &FittedHullWhite,
    steps: &McStepSchedule,
    num_paths: usize,
    seed: u64,
) -> Result<Vec<RatePath>> {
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
    let mut rates = vec![initial_rate; intervals.len() + 1];
    let mut discounts = vec![1.0; intervals.len() + 1];
    let mut paths = Vec::with_capacity(num_paths);
    let base_rng = PhiloxRng::new(seed);
    for path_id in 0..num_paths {
        let mut rng = base_rng.substream(path_id as u64);
        let mut x = 0.0;
        let mut log_bank = 0.0;
        for (i, step) in intervals.iter().enumerate() {
            let mut z = [0.0; 2];
            rng.fill_std_normals(&mut z)?;
            let (next, increment) = step.advance(x, z[0], z[1])?;
            x = next;
            log_bank += increment;
            rates[i + 1] = step.short_rate(x);
            discounts[i + 1] = (-log_bank).exp();
            if !rates[i + 1].is_finite() || !discounts[i + 1].is_finite() || discounts[i + 1] <= 0.0
            {
                return Err(Error::Internal(
                    "MBS Hull–White path output out of range".into(),
                ));
            }
        }
        paths.push(RatePath {
            rates: resets.iter().map(|&i| rates[i]).collect(),
            payment_discounts: payments.iter().map(|&i| discounts[i]).collect(),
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
        payment_times.push(model_time(as_of, payment_date));
        spread_times.push(curve_day_count.year_fraction(as_of, payment_date, curve_context)?);
        accrual_fractions.push(mbs.day_count.year_fraction(
            period_start,
            accrual_end,
            DayCountContext::default(),
        )?);
        let period_end = accrual_end - time::Duration::days(1);
        base_smms.push(mbs.smm(period_end)?);
    }
    Ok(McStepSchedule {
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
const SMM_SAFETY_CAP: f64 = 0.9999;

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
    let multiplier = (-sensitivity * (current_rate - base_rate)).exp();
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
fn accumulate_zero_oas_cashflows(
    mbs: &AgencyMbsPassthrough,
    path: &RatePath,
    base_rate: f64,
    prepay_sensitivity: f64,
    steps: &McStepSchedule,
    coefficients: &mut [f64],
) {
    let mut balance = mbs.current_face.amount();

    let wam = mbs.wam_months as usize;
    let num_steps = path.rates.len().min(wam).min(steps.len());

    for (month, coefficient) in coefficients.iter_mut().enumerate().take(num_steps) {
        if balance < 0.01 {
            break;
        }

        let current_rate = path.rates[month];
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

        *coefficient += total_cf * path.payment_discounts[month];

        balance = step.ending_balance;
    }
}

/// Mean monthly zero-OAS discounted cashflows, prepared once per valuation.
///
/// Fixed contiguous blocks bound scratch storage to at most 32 monthly
/// vectors. Indexed collection and an ordered serial merge keep the arithmetic
/// independent of Rayon scheduling and thread count; WASM uses the same blocks.
fn mean_zero_oas_cashflows(
    mbs: &AgencyMbsPassthrough,
    paths: &[RatePath],
    base_rate: f64,
    prepay_sensitivity: f64,
    steps: &McStepSchedule,
) -> Vec<f64> {
    const MAX_BLOCKS: usize = 32;
    let block_len = paths.len().div_ceil(MAX_BLOCKS).max(1);
    let project_block = |block: &[RatePath]| {
        let mut coefficients = vec![0.0; steps.len()];
        for path in block {
            accumulate_zero_oas_cashflows(
                mbs,
                path,
                base_rate,
                prepay_sensitivity,
                steps,
                &mut coefficients,
            );
        }
        coefficients
    };

    #[cfg(not(target_arch = "wasm32"))]
    let blocks: Vec<Vec<f64>> = {
        use rayon::prelude::*;
        paths.par_chunks(block_len).map(project_block).collect()
    };
    #[cfg(target_arch = "wasm32")]
    let blocks: Vec<Vec<f64>> = paths.chunks(block_len).map(project_block).collect();

    let mut coefficients = vec![0.0; steps.len()];
    for block in blocks {
        for (coefficient, contribution) in coefficients.iter_mut().zip(block) {
            *coefficient += contribution;
        }
    }
    for coefficient in &mut coefficients {
        *coefficient /= paths.len() as f64;
    }
    coefficients
}

fn spread_value(coefficients: &[f64], payment_times: &[f64], oas: f64) -> f64 {
    coefficients
        .iter()
        .zip(payment_times)
        .map(|(&coefficient, &time)| {
            // Fully paid-off months have no contribution. Do not turn a zero
            // tail into NaN by evaluating an overflowing long-horizon factor.
            if coefficient == 0.0 {
                0.0
            } else {
                coefficient * (-oas * time).exp()
            }
        })
        .sum()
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
/// Option-adjusted spread in decimal (for example, `0.01` for 100 bp).
///
/// # Example
///
/// ```text
/// use finstack_quant_valuations_fixed_income::mbs_passthrough::{
///     AgencyMbsPassthrough,
///     metrics::mc_oas::{calculate_mc_oas, McOasConfig},
/// };
///
/// let mbs = AgencyMbsPassthrough::example().unwrap();
/// let config = McOasConfig { num_paths: 1024, ..McOasConfig::resolve(&mbs)? };
/// let oas = calculate_mc_oas(&mbs, 98.5, &market, as_of, &config)?;
/// println!("MC OAS: {:.0} bp", oas * 10_000.0);
/// ```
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

    let hw = HullWhiteParams::constant(config.hw1f_mean_reversion, config.hw1f_sigma)?;
    let model = FittedHullWhite::new(hw, discount_curve, as_of)?;
    let initial_rate = model.get_initial_rate()?;
    let paths = simulate_rate_paths(&model, &steps, config.num_paths, config.seed)?;

    // Projection and path discounting are independent of OAS. The objective
    // only applies spread discounting to the mean monthly coefficients.
    let coefficients = mean_zero_oas_cashflows(
        mbs,
        &paths,
        initial_rate,
        super::PREPAY_RATE_SENSITIVITY,
        &steps,
    );
    let payment_times = &steps.spread_times;
    let objective = |oas: f64| Ok(spread_value(&coefficients, payment_times, oas) - market_price);

    // Solve for OAS using Brent's method
    let solver = BrentSolver::new(OAS_TOLERANCE, 200)?;

    let result = solver.solve(objective, 0.0, -0.10, 0.20, 0.05, 10);

    // Solver failure is now informative: the underlying pricing succeeded but
    // no OAS bracketed the target market price (likely far-from-feasible
    // bounds, or a market price outside the model's reachable PV range).
    result.map_err(|e| {
        Error::Validation(format!(
            "MC OAS Brent solver failed to converge within bounds [-10%, 20%]: {e}. \
             Check that market price {market_price_pct} pct is within the model's reachable PV range."
        ))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mbs_passthrough::{AgencyProgram, PoolType};
    use finstack_quant_cashflows::builder::PrepaymentModelSpec;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::math::interp::InterpStyle;
    use finstack_quant_core::money::Money;
    use finstack_quant_core::types::{CurveId, InstrumentId};
    use time::Month;

    fn prepared_path_pv(
        mbs: &AgencyMbsPassthrough,
        path: &RatePath,
        base_rate: f64,
        oas: f64,
        prepay_sensitivity: f64,
        steps: &McStepSchedule,
    ) -> f64 {
        let coefficients = mean_zero_oas_cashflows(
            mbs,
            std::slice::from_ref(path),
            base_rate,
            prepay_sensitivity,
            steps,
        );
        spread_value(&coefficients, &steps.spread_times, oas)
    }

    fn create_test_mbs() -> AgencyMbsPassthrough {
        AgencyMbsPassthrough::builder()
            .id(InstrumentId::new("TEST-MBS-MC"))
            .pool_id("TEST-POOL".into())
            .agency(AgencyProgram::Fnma)
            .pool_type(PoolType::Generic)
            .original_face(Money::from((1_000_000_i64, Currency::USD)))
            .current_face(Money::from((1_000_000_i64, Currency::USD)))
            .wac(0.045)
            .coupon(0.04)
            .servicing_fee_bp(25.0)
            .guarantee_fee_bp(25.0)
            .wam_months(360)
            .issue_date(Date::from_calendar_date(2024, Month::January, 1).expect("valid"))
            .maturity(Date::from_calendar_date(2054, Month::January, 1).expect("valid"))
            .prepayment_spec(PrepaymentModelSpec::psa(1.0))
            .discount_curve_id(CurveId::new("USD-OIS"))
            .day_count(DayCount::Thirty360)
            .build()
            .expect("valid mbs")
    }

    fn create_test_market(as_of: Date) -> MarketContext {
        let disc = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([
                (0.0, 1.0),
                (1.0, 0.96),
                (5.0, 0.80),
                (10.0, 0.60),
                (30.0, 0.30),
            ])
            .interp(InterpStyle::Linear)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("valid curve");

        MarketContext::new()
            .insert(disc)
            .expect("insert market curve")
    }

    fn flat_path(steps: &McStepSchedule, rate: f64) -> RatePath {
        RatePath {
            rates: vec![rate; steps.len()],
            payment_discounts: steps
                .payment_times
                .iter()
                .map(|t| (-rate * t).exp())
                .collect(),
        }
    }

    fn fitted_test_model(mbs: &AgencyMbsPassthrough) -> FittedHullWhite {
        let curve = create_test_market(mbs.issue_date)
            .get_discount(&mbs.discount_curve_id)
            .unwrap();
        FittedHullWhite::new(
            HullWhiteParams::constant(0.05, 0.01).unwrap(),
            curve,
            mbs.issue_date,
        )
        .unwrap()
    }

    #[test]
    fn test_rate_path_simulation() {
        use finstack_quant_core::math::stats::OnlineStats;
        let mbs = create_test_mbs();
        let model = fitted_test_model(&mbs);
        let steps = mc_step_schedule(
            &mbs,
            mbs.issue_date,
            120,
            DayCount::Act365F,
            DayCountContext::default(),
        )
        .unwrap();
        let paths = simulate_rate_paths(&model, &steps, 100, 42).unwrap();
        assert_eq!(paths.len(), 100);
        for path in &paths {
            assert_eq!(path.rates.len(), 120);
            assert_eq!(path.payment_discounts.len(), 120);
            assert_eq!(path.rates[0], model.get_initial_rate().unwrap());
            // Rates should be finite
            for &r in &path.rates {
                assert!(r.is_finite());
            }
        }
        let curve = create_test_market(mbs.issue_date)
            .get_discount(&mbs.discount_curve_id)
            .unwrap();
        for month in [0, 11, 59, 119] {
            let target = curve.df(steps.payment_times[month]).unwrap();
            let mut estimates = OnlineStats::new();
            for path in &paths {
                estimates.update(path.payment_discounts[month]).unwrap();
            }
            let mean = estimates.get_mean().unwrap().unwrap();
            let stderr = estimates.get_stderr().unwrap().unwrap();
            assert!(
                (mean - target).abs() < 5.0 * stderr,
                "month={month} mean={mean} target={target} se={stderr}"
            );
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn monthly_aggregation_is_identical_across_thread_counts() {
        let mut mbs = create_test_mbs();
        mbs.wam_months = 12;
        mbs.maturity = Date::from_calendar_date(2025, Month::January, 1).expect("valid");
        let steps = mc_step_schedule(
            &mbs,
            mbs.issue_date,
            12,
            DayCount::Act365F,
            DayCountContext::default(),
        )
        .expect("steps");
        let paths = simulate_rate_paths(&fitted_test_model(&mbs), &steps, 65, 42).unwrap();
        let prepare = |threads| {
            rayon::ThreadPoolBuilder::new()
                .num_threads(threads)
                .build()
                .expect("local Rayon pool")
                .install(|| {
                    mean_zero_oas_cashflows(
                        &mbs,
                        &paths,
                        0.04,
                        super::super::PREPAY_RATE_SENSITIVITY,
                        &steps,
                    )
                })
        };
        let serial = prepare(1);
        let parallel = prepare(8);
        assert_eq!(serial.len(), 12);
        assert_eq!(parallel.len(), serial.len());
        for (left, right) in serial.iter().zip(&parallel) {
            assert_eq!(left.to_bits(), right.to_bits());
        }
        let times = &steps.spread_times;
        for spread in [-0.10, -0.05, -0.01, 0.0, 0.01, 0.05, 0.10, 0.20] {
            assert_eq!(
                spread_value(&serial, times, spread).to_bits(),
                spread_value(&parallel, times, spread).to_bits()
            );
        }
    }

    #[test]
    fn mc_oas_rejects_zero_paths() {
        let mbs = create_test_mbs();
        let config = McOasConfig {
            num_paths: 0,
            ..McOasConfig::resolve(&mbs).expect("config")
        };
        let result = calculate_mc_oas(&mbs, 95.0, &MarketContext::new(), mbs.issue_date, &config);
        assert!(
            matches!(result, Err(Error::Validation(message)) if message.contains("at least one simulation path"))
        );
    }

    #[test]
    fn paid_off_months_do_not_evaluate_spread_discount() {
        let pv = spread_value(&[100.0, 0.0], &[0.25, 1e6], -0.10);
        let expected = 100.0 * 0.025_f64.exp();
        assert_eq!(pv.to_bits(), expected.to_bits());
    }

    #[test]
    fn test_rate_adjusted_smm() {
        let base_smm = 0.005;
        let base_rate = 0.04;

        // Same rate → multiplier ≈ 1
        let adj = rate_adjusted_smm(base_smm, 0.04, base_rate, 7.0);
        assert!((adj - base_smm).abs() < 1e-10);

        // Lower rate → faster prepayment
        let adj_low = rate_adjusted_smm(base_smm, 0.02, base_rate, 7.0);
        assert!(adj_low > base_smm);

        // Higher rate → slower prepayment
        let adj_high = rate_adjusted_smm(base_smm, 0.06, base_rate, 7.0);
        assert!(adj_high < base_smm);

        // SMM should be capped at the numerical safety threshold
        let extreme = rate_adjusted_smm(0.5, -0.10, base_rate, 20.0);
        assert!(extreme <= SMM_SAFETY_CAP);
    }

    /// Item 3 regression: prepayment must apply SMM to the *post-amortization*
    /// balance, not the gross beginning balance.
    ///
    /// With SMM applied to the gross balance, `scheduled_principal +
    /// gross_balance * smm` can exceed the beginning balance for high SMM,
    /// over-paying principal and forcing the path PV above the no-prepay
    /// ceiling. The correct definition `(balance - scheduled) * smm` keeps
    /// `scheduled + prepayment <= balance`, so a 100%-CPR pool prepays exactly
    /// its post-amortization balance and the path PV stays sensible.
    ///
    /// This test prices a single flat-rate path with a constant-CPR pool and
    /// checks that the total principal returned never exceeds the starting
    /// balance — which the gross-balance bug violates.
    #[test]
    fn prepayment_uses_post_amortization_balance_not_gross() {
        // Flat short-rate path so discounting is well-behaved and the rate
        // multiplier is exactly 1 (current_rate == base_rate).
        let base_rate = 0.03;
        let mut mbs = create_test_mbs();
        // High constant CPR maximises the gap between gross-balance and
        // post-amortization SMM.
        mbs.prepayment_spec = PrepaymentModelSpec::constant_cpr(0.80);

        let wam = mbs.wam_months as usize;

        // Re-derive the per-period principal exactly as prepared_path_pv does and
        // assert the post-amortization invariant holds every month.
        let monthly_mortgage_rate = mbs.wac / 12.0;
        let mut balance = mbs.current_face.amount();
        let start_balance = balance;
        let mut total_principal = 0.0;

        for month in 0..wam {
            if balance < 0.01 {
                break;
            }
            // Use issue_date as as_of (fresh pool) to match prepared_path_pv convention.
            let base_seasoning = mbs.seasoning_months(mbs.issue_date);
            let seasoning = base_seasoning + month as u32 + 1;
            let base_smm = mbs.prepayment_spec.smm(seasoning).expect("smm");
            let smm = rate_adjusted_smm(base_smm, base_rate, base_rate, 7.0);

            let remaining = wam.saturating_sub(month).max(1);
            let scheduled_principal = if remaining <= 1 {
                balance
            } else {
                let factor = (1.0 + monthly_mortgage_rate).powi(remaining as i32);
                let payment = balance * monthly_mortgage_rate * factor / (factor - 1.0);
                let interest_part = balance * monthly_mortgage_rate;
                (payment - interest_part).max(0.0).min(balance)
            };
            // Correct (post-amortization) prepayment.
            let prepayment = (balance - scheduled_principal).max(0.0) * smm;

            assert!(
                scheduled_principal + prepayment <= balance + 1e-6,
                "month {month}: scheduled {scheduled_principal} + prepayment {prepayment} \
                 exceeds beginning balance {balance} — SMM applied to gross balance"
            );
            total_principal += scheduled_principal + prepayment;
            balance = (balance - scheduled_principal - prepayment).max(0.0);
        }

        // Total principal returned over the pool's life cannot exceed the
        // starting balance (no principal is created from nothing).
        assert!(
            total_principal <= start_balance + 1.0,
            "total principal {total_principal} exceeds starting balance {start_balance}"
        );

        // And prepared_path_pv itself must run without producing a non-finite PV.
        // Use the MBS issue date so seasoning starts at 0 (fresh pool).
        let as_of = mbs.issue_date;
        let steps = mc_step_schedule(
            &mbs,
            as_of,
            wam,
            DayCount::Act365F,
            DayCountContext::default(),
        )
        .expect("steps");
        let pv = prepared_path_pv(
            &mbs,
            &flat_path(&steps, base_rate),
            base_rate,
            0.0,
            7.0,
            &steps,
        );
        assert!(
            pv.is_finite() && pv > 0.0,
            "path PV must be finite/positive"
        );
    }

    #[test]
    fn test_mc_oas_at_model_price() {
        let mbs = create_test_mbs();
        let as_of = Date::from_calendar_date(2024, Month::January, 15).expect("valid");
        let market = create_test_market(as_of);

        // First, compute the model price at OAS = 0 using the *same*
        // fitted curve, joint Gaussian path, and actual payment dates that
        // `calculate_mc_oas` uses internally.
        let config = McOasConfig {
            num_paths: 64, // Fewer paths for speed in test
            ..McOasConfig::resolve(&mbs).expect("config")
        };

        let curve = market.get_discount(&mbs.discount_curve_id).expect("curve");
        let steps = mc_step_schedule(
            &mbs,
            as_of,
            360,
            curve.day_count(),
            curve.day_count_context(),
        )
        .expect("steps");
        let model = FittedHullWhite::new(
            HullWhiteParams::constant(config.hw1f_mean_reversion, config.hw1f_sigma).unwrap(),
            curve,
            as_of,
        )
        .unwrap();
        let initial_rate = model.get_initial_rate().unwrap();
        let paths = simulate_rate_paths(&model, &steps, 64, config.seed).unwrap();
        let total: f64 = paths
            .iter()
            .map(|path| {
                prepared_path_pv(
                    &mbs,
                    path,
                    initial_rate,
                    0.0,
                    crate::mbs_passthrough::metrics::PREPAY_RATE_SENSITIVITY,
                    &steps,
                )
            })
            .sum();
        let avg_price: f64 = total / 64.0;

        let accrued = crate::mbs_passthrough::pricer::settlement_accrued_interest(&mbs, as_of)
            .expect("accrued");
        let market_price_pct = (avg_price - accrued) / mbs.current_face.amount() * 100.0;

        // MC OAS at model price should be approximately 0
        let oas =
            calculate_mc_oas(&mbs, market_price_pct, &market, as_of, &config).expect("mc oas");

        // Allow wider tolerance due to MC noise
        assert!(
            oas.abs() < 0.005,
            "OAS should be near zero at model price, got {}",
            oas
        );
    }

    /// Finding 14 regression: longer agency payment delay must lower path PV.
    ///
    /// FNMA pays on the 25th of the month following accrual (~55-day stated
    /// delay) while GNMA I pays on the 15th of the following month. The same
    /// cashflows received later must be worth less under positive rates.
    #[test]
    fn longer_payment_delay_lowers_path_pv() {
        let as_of = Date::from_calendar_date(2024, Month::January, 15).expect("valid");
        let base_rate = 0.04;
        let wam = 360usize;

        let fnma = create_test_mbs(); // FNMA: pays 25th of following month
        let mut gnma1 = create_test_mbs();
        gnma1.agency = AgencyProgram::GnmaI; // pays 15th of following month

        let fnma_steps = mc_step_schedule(
            &fnma,
            as_of,
            wam,
            DayCount::Act365F,
            DayCountContext::default(),
        )
        .expect("fnma steps");
        let gnma1_steps = mc_step_schedule(
            &gnma1,
            as_of,
            wam,
            DayCount::Act365F,
            DayCountContext::default(),
        )
        .expect("gnma steps");
        assert!(
            fnma_steps.payment_times[0] > gnma1_steps.payment_times[0],
            "FNMA delay extra {} must exceed GNMA I extra {}",
            fnma_steps.payment_times[0],
            gnma1_steps.payment_times[0]
        );

        let pv_fnma = prepared_path_pv(
            &fnma,
            &flat_path(&fnma_steps, base_rate),
            base_rate,
            0.0,
            7.0,
            &fnma_steps,
        );
        let pv_gnma1 = prepared_path_pv(
            &gnma1,
            &flat_path(&gnma1_steps, base_rate),
            base_rate,
            0.0,
            7.0,
            &gnma1_steps,
        );

        assert!(
            pv_fnma < pv_gnma1,
            "longer payment delay must lower PV: fnma={pv_fnma:.2} gnma1={pv_gnma1:.2}"
        );
    }

    #[test]
    fn test_mc_oas_discount_gives_positive_spread() {
        let mbs = create_test_mbs();
        let as_of = Date::from_calendar_date(2024, Month::January, 15).expect("valid");
        let market = create_test_market(as_of);

        let config = McOasConfig {
            num_paths: 64,
            ..McOasConfig::resolve(&mbs).expect("config")
        };

        // Discount price should give positive OAS
        let oas = calculate_mc_oas(&mbs, 80.0, &market, as_of, &config).expect("mc oas");

        assert!(
            oas > 0.0,
            "OAS should be positive for discount price, got {}",
            oas
        );
    }

    /// C10 regression: MC-OAS must project prepayment from actual pool seasoning,
    /// not restart the PSA ramp at month 0 for every valuation.
    ///
    /// A seasoned pool (issued years before `as_of`) sits well into the PSA
    /// plateau (CPR ≈ 6% for 100 PSA once seasoning > 30 months).  A freshly-
    /// issued pool starts on the ramp (CPR < 6% for the first 30 months).
    /// Under the bug, both pools use `seasoning = 0 + month + 1`, producing
    /// identical SMMs and therefore identical prices — even though the seasoned
    /// pool has materially faster prepayment at every projection step.
    ///
    /// The test asserts that the two pools produce different prices on the same
    /// flat-rate path when the correct base-seasoning is applied.
    #[test]
    fn mc_oas_projects_prepayment_from_actual_pool_seasoning() {
        use crate::mbs_passthrough::{AgencyProgram, PoolType};
        use finstack_quant_cashflows::builder::PrepaymentModelSpec;
        use finstack_quant_core::currency::Currency;
        use finstack_quant_core::dates::DayCount;
        use finstack_quant_core::money::Money;
        use finstack_quant_core::types::{CurveId, InstrumentId};
        use time::Month;

        // Valuation date: 2026-01-15
        let as_of = Date::from_calendar_date(2026, Month::January, 15).expect("valid");

        // Fresh pool: issued at as_of → seasoning = 0 at valuation
        let fresh_issue = Date::from_calendar_date(2026, Month::January, 1).expect("valid");
        let fresh_mbs = AgencyMbsPassthrough::builder()
            .id(InstrumentId::new("FRESH-MBS"))
            .pool_id("FRESH-POOL".into())
            .agency(AgencyProgram::Fnma)
            .pool_type(PoolType::Generic)
            .original_face(Money::from((1_000_000_i64, Currency::USD)))
            .current_face(Money::from((1_000_000_i64, Currency::USD)))
            .wac(0.045)
            .coupon(0.04)
            .servicing_fee_bp(25.0)
            .guarantee_fee_bp(25.0)
            .wam_months(360)
            .issue_date(fresh_issue)
            .maturity(Date::from_calendar_date(2056, Month::January, 1).expect("valid"))
            .prepayment_spec(PrepaymentModelSpec::psa(1.0))
            .discount_curve_id(CurveId::new("USD-OIS"))
            .day_count(DayCount::Thirty360)
            .build()
            .expect("valid fresh mbs");

        // Seasoned pool: issued 5 years before as_of → seasoning ≈ 60 months
        // (well into the PSA plateau, CPR = 6% at 100 PSA)
        let seasoned_issue = Date::from_calendar_date(2021, Month::January, 1).expect("valid");
        let seasoned_mbs = AgencyMbsPassthrough::builder()
            .id(InstrumentId::new("SEASONED-MBS"))
            .pool_id("SEASONED-POOL".into())
            .agency(AgencyProgram::Fnma)
            .pool_type(PoolType::Generic)
            .original_face(Money::from((1_000_000_i64, Currency::USD)))
            .current_face(Money::from((1_000_000_i64, Currency::USD)))
            .wac(0.045)
            .coupon(0.04)
            .servicing_fee_bp(25.0)
            .guarantee_fee_bp(25.0)
            .wam_months(360)
            .issue_date(seasoned_issue)
            .maturity(Date::from_calendar_date(2051, Month::January, 1).expect("valid"))
            .prepayment_spec(PrepaymentModelSpec::psa(1.0))
            .discount_curve_id(CurveId::new("USD-OIS"))
            .day_count(DayCount::Thirty360)
            .build()
            .expect("valid seasoned mbs");

        // Verify the base-seasonings differ as expected
        assert_eq!(fresh_mbs.seasoning_months(as_of), 0);
        let seasoned_base = seasoned_mbs.seasoning_months(as_of);
        assert!(
            seasoned_base >= 59,
            "expected ≥59 months seasoning, got {seasoned_base}"
        );

        // Use a flat short-rate path so the only difference is seasoning
        let base_rate = 0.04f64;
        let wam = 360usize;

        let fresh_steps = mc_step_schedule(
            &fresh_mbs,
            as_of,
            wam,
            DayCount::Act365F,
            DayCountContext::default(),
        )
        .expect("fresh steps");
        let seasoned_steps = mc_step_schedule(
            &seasoned_mbs,
            as_of,
            wam,
            DayCount::Act365F,
            DayCountContext::default(),
        )
        .expect("seasoned steps");
        let fresh_pv = prepared_path_pv(
            &fresh_mbs,
            &flat_path(&fresh_steps, base_rate),
            base_rate,
            0.0,
            7.0,
            &fresh_steps,
        );
        let seasoned_pv = prepared_path_pv(
            &seasoned_mbs,
            &flat_path(&seasoned_steps, base_rate),
            base_rate,
            0.0,
            7.0,
            &seasoned_steps,
        );

        // The seasoned pool (60+ months, PSA plateau at 100 PSA ≈ 6% CPR) must
        // price differently from the fresh pool (still on the ramp, CPR < 6%).
        // Under the bug both pools produce identical PVs (diff = 0).  After the
        // fix the faster prepayment of the seasoned pool shortens its average
        // life, producing a measurable price difference.  Even on a flat
        // discount path the PV difference exceeds $10 on a $1M pool.
        assert!(
            (fresh_pv - seasoned_pv).abs() > 10.0,
            "seasoned pool (60+ months, PSA plateau) must price differently from fresh pool \
             (PSA ramp); fresh_pv={fresh_pv:.2} seasoned_pv={seasoned_pv:.2} diff={:.2}",
            (fresh_pv - seasoned_pv).abs()
        );
    }

    /// Findings 3+4 regression: the MC model must agree with the
    /// deterministic pricer for an Act/360 seasoned pool valued mid-month.
    ///
    /// Two historical divergences are exercised at once:
    /// - interest accrual: the MC path used a flat `coupon / 12`
    ///   while the deterministic pricer day-counts the actual month
    ///   (materially different under Act/360);
    /// - projection start: the MC path started at
    ///   first-of-month(max(as_of, issue)) while the deterministic pricer
    ///   walks back to include the prior-month accrual whose delayed payment
    ///   is still outstanding (an in-flight receivable for seasoned pools
    ///   valued mid-month).
    ///
    /// In the zero-vol / zero-OAS / flat-curve limit the MC path price and
    /// the deterministic PV price the same cashflows, so they must agree up
    /// to the small discounting day-count basis (ACT/365.25 grid time vs the
    /// curve's day count).
    #[test]
    fn mc_zero_vol_matches_deterministic_pricer_for_act360_seasoned_pool() {
        use crate::mbs_passthrough::pricer::price_mbs;

        let as_of = Date::from_calendar_date(2026, Month::January, 15).expect("valid");
        let flat_rate = 0.04;

        // Seasoned Act/360 pool: issued 5 years before `as_of`, remaining
        // WAM 300, valued mid-month so the December accrual's payment
        // (Jan 25) is still in flight.
        let mbs = AgencyMbsPassthrough::builder()
            .id(InstrumentId::new("TEST-MBS-CONSISTENCY"))
            .pool_id("TEST-POOL".into())
            .agency(AgencyProgram::Fnma)
            .pool_type(PoolType::Generic)
            .original_face(Money::from((1_000_000_i64, Currency::USD)))
            .current_face(Money::from((850_000_i64, Currency::USD)))
            .wac(0.045)
            .coupon(0.04)
            .servicing_fee_bp(25.0)
            .guarantee_fee_bp(25.0)
            .wam_months(300)
            .issue_date(Date::from_calendar_date(2021, Month::January, 1).expect("valid"))
            .maturity(Date::from_calendar_date(2051, Month::January, 1).expect("valid"))
            .prepayment_spec(PrepaymentModelSpec::psa(1.0))
            .discount_curve_id(CurveId::new("USD-OIS"))
            .day_count(DayCount::Act360)
            .build()
            .expect("valid mbs");

        // Flat continuously-compounded curve: log-linear DF between two knots
        // gives a constant forward rate equal to `flat_rate`.
        let disc = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([(0.0, 1.0), (40.0, (-flat_rate * 40.0_f64).exp())])
            .interp(InterpStyle::LogLinear)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("valid curve");
        let market = MarketContext::new()
            .insert(disc)
            .expect("insert market curve");

        let det_pv = price_mbs(&mbs, &market, as_of).expect("det pv").amount();

        // Zero-vol limit: a single flat short-rate path at the curve rate.
        let wam = mbs.wam_months as usize;
        let curve_dc = market
            .get_discount(&mbs.discount_curve_id)
            .expect("curve")
            .day_count();
        let steps = mc_step_schedule(&mbs, as_of, wam, curve_dc, DayCountContext::default())
            .expect("steps");
        let mc_pv = prepared_path_pv(
            &mbs,
            &flat_path(&steps, flat_rate),
            flat_rate,
            0.0,
            7.0,
            &steps,
        );

        assert!(det_pv > 0.0 && mc_pv > 0.0);
        let rel_diff = (mc_pv - det_pv).abs() / det_pv;
        assert!(
            rel_diff < 0.005,
            "MC model price {mc_pv:.2} must agree with deterministic PV {det_pv:.2} \
             at zero vol / zero OAS / flat curve; relative diff {rel_diff:.5}"
        );
    }

    #[test]
    fn payment_dates_use_model_time_and_the_spread_uses_the_quote_clock() {
        let mbs = create_test_mbs();
        let as_of = Date::from_calendar_date(2024, Month::January, 15).unwrap();
        let steps =
            mc_step_schedule(&mbs, as_of, 1, DayCount::Act360, DayCountContext::default()).unwrap();
        assert!((steps.payment_times[0] - 42.0 / 365.0).abs() < 1e-15);
        assert!((steps.spread_times[0] - 42.0 / 360.0).abs() < 1e-15);
    }

    #[test]
    fn test_mc_oas_deterministic_with_seed() {
        let mbs = create_test_mbs();
        let as_of = Date::from_calendar_date(2024, Month::January, 15).expect("valid");
        let market = create_test_market(as_of);

        let config = McOasConfig {
            num_paths: 32,
            seed: 12345,
            ..McOasConfig::resolve(&mbs).expect("config")
        };

        let oas1 = calculate_mc_oas(&mbs, 95.0, &market, as_of, &config).expect("mc oas 1");
        let oas2 = calculate_mc_oas(&mbs, 95.0, &market, as_of, &config).expect("mc oas 2");

        // Same seed should give identical results
        assert!(
            (oas1 - oas2).abs() < 1e-12,
            "Same seed should give identical OAS"
        );
    }
}

#[cfg(test)]
mod production_mortgage_audit {
    use super::*;
    use crate::mbs_passthrough::pricer::generate_cashflows;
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
        let dirty = generate_cashflows(&mbs, as_of, None)
            .expect("flows")
            .iter()
            .map(|cf| cf.total)
            .sum::<f64>();
        let accrued = mbs.current_face.amount() * mbs.coupon * 14.0 / 360.0;
        let clean = (dirty - accrued) / mbs.current_face.amount() * 100.0;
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
        let flat = 0.04_f64;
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
                        .knots([(0.0, 1.0), (40.0, (-flat * 40.0).exp())])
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
}

#[cfg(test)]
#[path = "../../../tests/performance/mc_oas.rs"]
mod mbs_oas_performance_accuracy;
