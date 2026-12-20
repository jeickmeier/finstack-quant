//! CDS option values per original notional, in exercise settlement units.

use super::forward::{Schedule, delivered, front_end, prepare};
use crate::cds::CreditDefaultSwap;
use crate::cds_option::{CdsOption, CdsOptionStrike};
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::integration::gauss_legendre_integrate_adaptive;
use finstack_quant_core::math::solver::BrentSolver;
use finstack_quant_core::math::special_functions::norm_pdf_unchecked;
use finstack_quant_core::math::summation::NeumaierAccumulator;
use finstack_quant_core::math::units::BASIS_POINTS_PER_UNIT;
use finstack_quant_core::money::Money;
use finstack_quant_core::{Error, Result};
use finstack_quant_models::types::OptionType;
use rust_decimal::Decimal;
use std::sync::Arc;

fn context(
    option: &CdsOption,
    cds: &CreditDefaultSwap,
    market: &MarketContext,
    as_of: Date,
    sigma: f64,
) -> Result<ForwardCdsContext> {
    let disc = market.get_discount(&option.discount_curve_id)?;
    let surv = market.get_hazard(&option.credit_curve_id)?;
    ForwardCdsContext::build(option, &disc, &surv, cds, as_of, sigma)
}

pub(crate) fn npv(
    option: &CdsOption,
    cds: &CreditDefaultSwap,
    market: &MarketContext,
    sigma: f64,
    as_of: Date,
) -> Result<Money> {
    let ctx = context(option, cds, market, as_of, sigma)?;
    Money::from_model_value(
        ctx.price_per_n()? * option.notional.amount(),
        option.notional.currency(),
    )
}

pub(crate) fn theta(
    option: &CdsOption,
    cds: &CreditDefaultSwap,
    market: &MarketContext,
    sigma: f64,
    as_of: Date,
) -> Result<f64> {
    let mut ctx = context(option, cds, market, as_of, sigma)?;
    let base = ctx.price_per_n()?;
    // The dated cash target stays fixed. The spread location must be
    // recalibrated after changing total variance, including on the last day.
    let carry = if option.is_cdx_market() && ctx.t_expiry > 0.0 {
        // A quoted day of time decay unwinds the same fraction of the
        // expiry discount as it removes from the variance horizon.
        let elapsed = (1.0 / 365.25_f64).min(ctx.t_expiry);
        let discount = market.get_discount(&option.discount_curve_id)?;
        let df = discount.df_between_dates(as_of, option.expiry)?;
        let unwind = df.powf(-elapsed / ctx.t_expiry);
        ctx.t_expiry -= elapsed;
        unwind
    } else {
        let remaining_days = (option.expiry - as_of).whole_days();
        ctx.t_expiry = (remaining_days - 1).max(0) as f64 / 365.0;
        1.0
    };
    Ok((carry * ctx.price_per_n()? - base) * option.notional.amount())
}

pub(crate) fn forward_par_at_expiry_bp(
    option: &CdsOption,
    cds: &CreditDefaultSwap,
    market: &MarketContext,
    as_of: Date,
) -> Result<f64> {
    // Both forward quotes are independent of strike and volatility.
    let disc = market.get_discount(&option.discount_curve_id)?;
    let surv = market.get_hazard(&option.credit_curve_id)?;
    let legs = delivered(option, cds, &disc, &surv, as_of)?;
    let mut protection = legs.protection;
    if option.is_cdx_market() {
        let (survival, loss) = front_end(option, &disc, &surv, as_of)?;
        let settlement = option.exercise_settlement_date.unwrap_or(option.expiry);
        let confirmed = option.realized_loss / disc.df_between_dates(option.expiry, settlement)?;
        protection += (loss + confirmed / option.index_factor) / survival;
        if !protection.is_finite() {
            return Err(Error::Validation(
                "CDX forward has no surviving annuity".into(),
            ));
        }
    }
    Ok(protection / legs.annuity * BASIS_POINTS_PER_UNIT)
}

/// Model-resolved terms that are invariant within a risk calculation.
/// CDX freezes the adjustment at expiry. Dated contracts freeze settlement cash.
#[derive(Clone, Copy)]
pub(crate) struct Exercise {
    strike_cash: f64,
    sigma: f64,
    coupon: f64,
}

impl Exercise {
    fn resolve(option: &CdsOption, schedule: &Schedule, sigma: f64) -> Result<Self> {
        let coupon = option.effective_coupon_bp()? / Decimal::new(10_000, 0);
        let factor = if option.underlying_is_index {
            option.strike_index_factor.ok_or_else(|| {
                Error::Validation("Missing original CDS index strike factor".into())
            })?
        } else {
            1.0
        };
        // Par strikes have zero clean exercise payment. Price strikes
        // supply that payment directly. Only a non-par spread needs a fit.
        let strike_cash = factor
            * match option.strike {
                CdsOptionStrike::Spread(k) if k == coupon => 0.0,
                CdsOptionStrike::Spread(k) => {
                    // The dated fit quotes cash at exercise settlement. CDSO
                    // compares it with the price strike at expiry (2018, App. D).
                    let mut annuity = schedule.fit(k.as_f64())?.annuity;
                    if option.is_cdx_market() {
                        annuity *= schedule.settlement_df;
                    }
                    (k - coupon).as_f64() * annuity
                }
                CdsOptionStrike::CleanPricePct(price) => {
                    (Decimal::new(100, 0) - price).as_f64() / 100.0
                }
            };
        if !strike_cash.is_finite() {
            return Err(Error::Validation(
                "Non-finite CDS option strike cash".into(),
            ));
        }
        Ok(Self {
            strike_cash,
            sigma,
            coupon: coupon.as_f64(),
        })
    }

    pub(crate) fn for_risk(
        option: &CdsOption,
        cds: &CreditDefaultSwap,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<Self> {
        let sigma = if as_of == option.expiry {
            0.0
        } else {
            crate::cds_option::pricer::resolve_sigma(option, market, as_of)?
        };
        let discount = market.get_discount(&option.discount_curve_id)?;
        Self::resolve(option, &prepare(option, cds, &discount, as_of)?, sigma)
    }

    /// Keep the original strike payment and annual volatility while rebuilding
    /// the scenario's forward, expected losses and settlement discount factor.
    pub(crate) fn reprice(
        self,
        option: &CdsOption,
        cds: &CreditDefaultSwap,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<f64> {
        let discount = market.get_discount(&option.discount_curve_id)?;
        let hazard = market.get_hazard(&option.credit_curve_id)?;
        let ctx = ForwardCdsContext::with_exercise(option, &discount, &hazard, cds, as_of, self)?;
        Ok(ctx.price_per_n()? * option.notional.amount())
    }
}

/// The spread coordinate used to quote option volatility. All contractual
/// cash flows have already been valued from the delivered schedule.
#[derive(Clone)]
enum SpreadStates {
    Dated(Arc<Schedule>),
    CdxMarket {
        horizon: f64,
        log_discount: f64,
        expiry_in_settlement: f64,
    },
}

/// Integral of the continuously discounted survival probability on a unit
/// interval. exp_m1 avoids subtracting nearly equal exponentials.
fn survival_integral(x: f64) -> f64 {
    if x == 0.0 { 1.0 } else { -(-x).exp_m1() / x }
}

/// Market and contract terms shared by calibration, valuation and risk.
#[doc(hidden)]
#[derive(Clone)]
pub struct ForwardCdsContext {
    /// Loss given default, as a fraction of live notional.
    pub lgd: f64,
    /// Remaining diffusion years in the selected volatility convention.
    pub t_expiry: f64,
    /// Annual lognormal spread volatility, in decimal units.
    pub sigma: f64,
    /// Discount factor from valuation to exercise settlement.
    pub df_to_settlement: f64,
    /// Conditional survival from valuation through expiry close.
    pub survival_to_expiry: f64,
    /// Clean delivered CDS par spread as a decimal, excluding front-end loss.
    pub forward_par_spread: f64,
    /// Clean conditional risky annuity in exercise settlement units.
    pub bootstrapped_l_at_expiry: f64,
    states: SpreadStates,
    no_default_annuity: f64,
    max_protection: f64,
    /// Decimal running coupon.
    pub coupon: f64,
    /// Legal strike independent of any shocked curves.
    strike: CdsOptionStrike,
    /// Payment from protection buyer, per original notional.
    strike_cash: f64,
    /// Call buys protection and put sells protection.
    pub option_type: OptionType,
    /// Current index factor or one for single names.
    pub scale: f64,
    /// Unpaid confirmed loss as a fraction of original index notional.
    pub realized_loss: f64,
    /// Expected future front-end loss per current notional.
    pub front_end_protection: f64,
    /// Whether the underlying is an index.
    pub is_index: bool,
    /// Whether default before exercise extinguishes the right.
    pub knockout: bool,
}

impl ForwardCdsContext {
    /// Resolve dated legs, exercise payment and covered losses.
    ///
    /// # Arguments
    ///
    /// - `option` - Contract supplying the coupon, strike and settlement terms.
    /// - `disc` - Payment-currency discount curve for all dated amounts.
    /// - `surv` - Underlying hazard curve on the contractual recovery basis.
    /// - `cds` - Delivered CDS providing the original coupon schedule.
    /// - `as_of` - Valuation close on or before exercise.
    /// - `sigma` - Annual lognormal spread volatility as a decimal from zero to five.
    pub fn build(
        option: &CdsOption,
        disc: &DiscountCurve,
        surv: &HazardCurve,
        cds: &CreditDefaultSwap,
        as_of: Date,
        sigma: f64,
    ) -> Result<Self> {
        let schedule = prepare(option, cds, disc, as_of)?;
        let exercise = Exercise::resolve(option, &schedule, sigma)?;
        Self::from_schedule(option, disc, surv, schedule, as_of, exercise)
    }

    pub(crate) fn with_shared_schedule(
        option: &CdsOption,
        disc: &DiscountCurve,
        surv: &HazardCurve,
        schedule: Arc<Schedule>,
        as_of: Date,
        exercise: Exercise,
    ) -> Result<Self> {
        let Exercise {
            strike_cash,
            sigma,
            coupon,
        } = exercise;
        if !(0.0..=crate::cds_option::types::MAX_IMPLIED_VOL).contains(&sigma) {
            return Err(Error::Validation(
                "CDS option volatility must be in [0, 5]".into(),
            ));
        }
        let lgd = 1.0 - option.recovery_rate;
        if !(lgd > 0.0 && lgd <= 1.0) {
            return Err(Error::Validation(
                "CDS option recovery must be in [0, 1)".into(),
            ));
        }
        let df_to_settlement = disc.df_between_dates(
            as_of,
            option.exercise_settlement_date.unwrap_or(option.expiry),
        )?;
        let (survival_to_expiry, front_end_protection) = front_end(option, disc, surv, as_of)?;
        let legs = schedule.value(surv)?;
        let expiry_in_settlement = if option.is_cdx_market() {
            schedule.settlement_df.recip()
        } else {
            1.0
        };
        let (states, no_default_annuity, max_protection) = if option.is_cdx_market() {
            let horizon = (option.underlying_maturity - option.expiry).whole_days() as f64 / 360.0;
            let ratio = disc.df_between_dates(option.expiry, option.underlying_maturity)?;
            let log_discount = -ratio.ln();
            (
                SpreadStates::CdxMarket {
                    horizon,
                    log_discount,
                    expiry_in_settlement,
                },
                expiry_in_settlement * horizon * survival_integral(log_discount),
                lgd * expiry_in_settlement * ratio.max(1.0),
            )
        } else {
            let annuity = schedule.no_default_annuity;
            let bound = schedule.max_protection;
            (SpreadStates::Dated(schedule), annuity, bound)
        };
        Ok(Self {
            lgd,
            t_expiry: option.time_to_expiry(as_of)?,
            sigma,
            df_to_settlement,
            survival_to_expiry,
            forward_par_spread: legs.protection / legs.annuity,
            bootstrapped_l_at_expiry: legs.annuity,
            states,
            no_default_annuity,
            max_protection,
            coupon,
            strike: option.strike,
            strike_cash: strike_cash * expiry_in_settlement,
            option_type: option.option_type,
            scale: if option.underlying_is_index {
                option.index_factor
            } else {
                1.0
            },
            realized_loss: option.realized_loss * expiry_in_settlement,
            front_end_protection,
            is_index: option.underlying_is_index,
            knockout: option.knockout,
        })
    }

    pub(crate) fn with_exercise(
        option: &CdsOption,
        disc: &DiscountCurve,
        surv: &HazardCurve,
        cds: &CreditDefaultSwap,
        as_of: Date,
        exercise: Exercise,
    ) -> Result<Self> {
        let schedule = prepare(option, cds, disc, as_of)?;
        Self::with_shared_schedule(option, disc, surv, Arc::new(schedule), as_of, exercise)
    }

    fn from_schedule(
        option: &CdsOption,
        disc: &DiscountCurve,
        surv: &HazardCurve,
        schedule: Schedule,
        as_of: Date,
        exercise: Exercise,
    ) -> Result<Self> {
        let Exercise {
            strike_cash,
            sigma,
            coupon,
        } = exercise;
        if !(0.0..=crate::cds_option::types::MAX_IMPLIED_VOL).contains(&sigma) {
            return Err(Error::Validation(
                "CDS option volatility must be in [0, 5]".into(),
            ));
        }
        let lgd = 1.0 - option.recovery_rate;
        if !(lgd > 0.0 && lgd <= 1.0) {
            return Err(Error::Validation(
                "CDS option recovery must be in [0, 1)".into(),
            ));
        }
        let df_to_settlement = disc.df_between_dates(
            as_of,
            option.exercise_settlement_date.unwrap_or(option.expiry),
        )?;
        let (survival_to_expiry, front_end_protection) = front_end(option, disc, surv, as_of)?;
        let legs = schedule.value(surv)?;
        // Keep every term in the same settlement units for integration.
        // The outer discount then values strike and loss at legal expiry
        // for CDX, including when rates move after the strike was resolved.
        let expiry_in_settlement = if option.is_cdx_market() {
            schedule.settlement_df.recip()
        } else {
            1.0
        };
        let (states, no_default_annuity, max_protection) = if option.is_cdx_market() {
            let horizon = (option.underlying_maturity - option.expiry).whole_days() as f64 / 360.0;
            let ratio = disc.df_between_dates(option.expiry, option.underlying_maturity)?;
            let log_discount = -ratio.ln();
            (
                SpreadStates::CdxMarket {
                    horizon,
                    log_discount,
                    expiry_in_settlement,
                },
                expiry_in_settlement * horizon * survival_integral(log_discount),
                // For negative rates, the largest possible default DF
                // is at maturity rather than at exercise.
                lgd * expiry_in_settlement * ratio.max(1.0),
            )
        } else {
            let annuity = schedule.no_default_annuity;
            let bound = schedule.max_protection;
            (SpreadStates::Dated(Arc::new(schedule)), annuity, bound)
        };
        Ok(Self {
            lgd,
            t_expiry: option.time_to_expiry(as_of)?,
            sigma,
            df_to_settlement,
            survival_to_expiry,
            forward_par_spread: legs.protection / legs.annuity,
            bootstrapped_l_at_expiry: legs.annuity,
            states,
            no_default_annuity,
            max_protection,
            coupon,
            strike: option.strike,
            strike_cash: strike_cash * expiry_in_settlement,
            option_type: option.option_type,
            scale: if option.underlying_is_index {
                option.index_factor
            } else {
                1.0
            },
            realized_loss: option.realized_loss * expiry_in_settlement,
            front_end_protection,
            is_index: option.underlying_is_index,
            knockout: option.knockout,
        })
    }

    /// Protection buyer sign for a payer or receiver.
    pub fn sign(&self) -> f64 {
        match self.option_type {
            OptionType::Call => 1.0,
            OptionType::Put => -1.0,
        }
    }

    /// Risky annuity in settlement units at the simulated spread.
    ///
    /// # Arguments
    ///
    /// - `s` - Nonnegative decimal par spread at exercise.
    pub fn state_annuity(&self, s: f64) -> Result<f64> {
        match &self.states {
            SpreadStates::Dated(schedule) => Ok(schedule.fit(s)?.annuity),
            SpreadStates::CdxMarket {
                horizon,
                log_discount,
                expiry_in_settlement,
            } => {
                if !s.is_finite() || s < 0.0 {
                    return Err(Error::Validation("Invalid CDX exercise spread".into()));
                }
                let x = log_discount + s * horizon / self.lgd;
                Ok(expiry_in_settlement * horizon * survival_integral(x))
            }
        }
    }

    /// Protection less coupon PV per live notional at exercise settlement.
    ///
    /// # Arguments
    ///
    /// - `s` - Nonnegative decimal par spread at exercise.
    pub fn swap_value_per_n(&self, s: f64) -> Result<f64> {
        Ok((s - self.coupon) * self.state_annuity(s)?)
    }

    /// Deterministic strike contribution per live notional.
    pub fn signed_strike_adjustment_per_n(&self) -> f64 {
        -self.sign() * self.strike_cash / self.scale
    }

    /// Contractual spread in decimal units for a spread-struck option.
    pub fn spread_strike(&self) -> Result<f64> {
        self.strike
            .spread_decimal()
            .map(|s| s.as_f64())
            .ok_or_else(|| Error::Validation("CDS option has a clean-price strike".into()))
    }

    /// Confirmed loss contribution per live notional.
    pub fn signed_loss_settlement_per_n(&self) -> f64 {
        self.sign() * self.realized_loss / self.scale
    }

    /// Survival weighting outside the exercise expectation.
    pub fn exercise_survival_multiplier(&self) -> f64 {
        if self.knockout || !self.is_index {
            self.survival_to_expiry
        } else {
            1.0
        }
    }

    fn clean_forward(&self) -> f64 {
        (self.forward_par_spread - self.coupon) * self.bootstrapped_l_at_expiry
    }

    /// Clean delivered hedge value per original notional on the valuation date.
    pub fn clean_forward_pv_per_n(&self) -> f64 {
        self.df_to_settlement * self.scale * self.survival_to_expiry * self.clean_forward()
    }

    /// Calibration target per live notional in exercise settlement units.
    pub fn forward_value(&self) -> f64 {
        if self.is_index && !self.knockout {
            self.survival_to_expiry * self.clean_forward() + self.front_end_protection
        } else {
            self.clean_forward()
        }
    }

    fn intrinsic(&self, mark: f64) -> f64 {
        self.sign() * (self.scale * mark - self.strike_cash + self.realized_loss)
    }

    fn discounted_payoff(&self, exercise: f64) -> f64 {
        let default_payment = if !self.is_index && self.option_type == OptionType::Call {
            self.front_end_protection
        } else {
            0.0
        };
        self.df_to_settlement * (self.exercise_survival_multiplier() * exercise + default_payment)
    }

    /// Discounted option value per original notional before currency rounding.
    pub fn price_per_n(&self) -> Result<f64> {
        // Deterministic front-end loss can exceed the discounted maximum
        // protection on the residual trade. No spread law is needed here.
        if self.sigma == 0.0 || self.t_expiry == 0.0 {
            let target = self.forward_value();
            if !target.is_finite() {
                return Err(Error::Validation(
                    "Non-finite CDS option cash target".into(),
                ));
            }
            return Ok(self.discounted_payoff(self.intrinsic(target).max(0.0)));
        }
        if let Some(pv) = try_dated_price_in_log_hazard(self)? {
            return Ok(pv);
        }
        price_with_calibrated_mean(self, calibrate_lognormal_mean(self)?, self.t_expiry)
    }

    fn zero_mark(&self) -> f64 {
        -self.coupon * self.no_default_annuity
    }

    /// Shift today's forward PV per original notional, holding fixed the
    /// exercise payment, volatility and shape of the spread-to-cash map.
    pub(crate) fn price_with_forward_shift(&self, shift_pv: f64) -> Result<f64> {
        let mut shifted = self.clone();
        shifted.front_end_protection += shift_pv / (self.df_to_settlement * self.scale);
        shifted.price_per_n()
    }

    fn checked_target(&self) -> Result<f64> {
        let target = self.forward_value();
        if !(self.zero_mark()..self.max_protection).contains(&target) {
            return Err(Error::Validation(format!(
                "CDS option forward {target} outside CDS spread-state support"
            )));
        }
        Ok(target)
    }
}

// For a normalized integrand bounded by one the omitted two-sided
// standard-normal mass is less than 1.25e-15. Keep the quadrature budget
// separate from the subsequent root residual check.
const LIMIT: f64 = 8.0;
const TAIL: f64 = 1.25e-15;
const INTEGRATION_BUDGET: f64 = 1e-12;
const FIT_BUDGET: f64 = 1e-10;

fn expectation(bound: f64, splits: &[f64], value: impl Fn(f64) -> Result<f64>) -> Result<f64> {
    let mut sum = NeumaierAccumulator::default();
    let mut left = -LIMIT;
    for right in splits.iter().copied().chain([LIMIT]) {
        let budget = INTEGRATION_BUDGET * (right - left) / (2.0 * LIMIT);
        sum.add(gauss_legendre_integrate_adaptive(
            |z| Ok((value(z)? / bound) * norm_pdf_unchecked(z)),
            left,
            right,
            16,
            budget,
            32,
            100_000,
        )?)?;
        left = right;
    }
    Ok(sum.get_total()? * bound)
}

/// Fit the mean of a lognormal spread to a settlement cash target.
///
/// # Arguments
///
/// - `ctx` - Resolved option cash flows, diffusion clock and volatility.
pub fn calibrate_lognormal_mean(ctx: &ForwardCdsContext) -> Result<f64> {
    let target = ctx.checked_target()?;
    if target <= ctx.zero_mark() {
        return Ok(0.0);
    }
    let scale = (-ctx.zero_mark()).max(ctx.max_protection);
    let width = ctx.sigma * ctx.t_expiry.sqrt();
    let residual = |log_m: f64| -> Result<f64> {
        let location = log_m - 0.5 * width * width;
        let value = expectation(scale, &[], |z| {
            ctx.swap_value_per_n((location + width * z).exp())
        })?;
        Ok((value - target) / scale)
    };
    let solver = BrentSolver::new(1e-12, 100)?;
    // Start near the implied spread at the no-default annuity. Extreme
    // floating-point spreads need not admit a dated par conversion.
    let guess = ((target - ctx.zero_mark()) / ctx.no_default_annuity).ln();
    let log_m = solver.solve(residual, guess, -744.0, 709.0, 0.25, 6)?;
    let m = log_m.exp();
    let error = residual(m.ln())?.abs() + INTEGRATION_BUDGET + TAIL;
    if !error.is_finite() || error > FIT_BUDGET {
        return Err(Error::Validation(format!(
            "CDS option calibration failed normalized cash fit: {error}"
        )));
    }
    Ok(m)
}

// Under negative rates a distressed mark can turn down as default moves
// earlier. Locate sign changes across the normal range, then still integrate
// the positive part on every interval, regardless of endpoint signs.
fn exercise_crossings(exercise: impl Fn(f64) -> Result<f64>) -> Result<Vec<f64>> {
    let solver = BrentSolver::new(1e-12, 100)?;
    let mut splits = Vec::new();
    let mut left = -LIMIT;
    let mut previous = exercise(left)?;
    while left < LIMIT {
        let right = left + 0.5;
        let next = exercise(right)?;
        if next == 0.0 && right < LIMIT {
            splits.push(right);
        } else if previous != 0.0 && next != 0.0 && previous.signum() != next.signum() {
            let z = solver.solve_in_bracket(&exercise, left, right)?;
            if z.abs() < LIMIT {
                splits.push(z);
            }
        }
        left = right;
        previous = next;
    }
    Ok(splits)
}

struct LogHazardNode {
    weight_d_lns_dx: f64,
    log_spread: f64,
    swap_value: f64,
}

fn build_dated_log_hazard_nodes(
    schedule: &Schedule,
    coupon: f64,
    scale: f64,
    width: f64,
    guess_log_m: f64,
) -> Option<Vec<LogHazardNode>> {
    let s_guess = guess_log_m.exp().max(1e-12);
    let h_center = schedule.fit_with_hazard(s_guess).ok()?.1;
    if !h_center.is_finite() || h_center <= 0.0 {
        return None;
    }
    let log_h_center = h_center.ln();
    let half_span = (LIMIT + 2.0) * width + 0.5;
    let x_lo = (log_h_center - half_span).max(-45.0);
    let x_hi = (log_h_center + half_span).min(4.0);
    if x_lo.partial_cmp(&x_hi) != Some(std::cmp::Ordering::Less) {
        return None;
    }
    let grid =
        finstack_quant_core::math::integration::gauss_legendre_grid(x_lo, x_hi, 16, 16).ok()?;
    let mut nodes = Vec::with_capacity(grid.len());
    for (x, weight) in grid {
        let h = x.exp();
        let (legs, dp_dh, da_dh) = schedule.flat_legs_with_deriv(h);
        if !legs.protection.is_finite()
            || !legs.annuity.is_finite()
            || legs.annuity <= 0.0
            || legs.protection <= 0.0
        {
            return None;
        }
        let s = legs.protection / legs.annuity;
        let ds_dh =
            (dp_dh * legs.annuity - legs.protection * da_dh) / (legs.annuity * legs.annuity);
        let d_lns_dx = (h / s) * ds_dh;
        if !d_lns_dx.is_finite() || d_lns_dx <= 0.0 {
            return None;
        }
        let swap_value = (s - coupon) * legs.annuity;
        if !swap_value.is_finite() || swap_value.abs() > scale * 1.01 {
            return None;
        }
        nodes.push(LogHazardNode {
            weight_d_lns_dx: weight * d_lns_dx,
            log_spread: s.ln(),
            swap_value,
        });
    }
    Some(nodes)
}

pub(super) fn try_dated_price_in_log_hazard(ctx: &ForwardCdsContext) -> Result<Option<f64>> {
    let SpreadStates::Dated(schedule) = &ctx.states else {
        return Ok(None);
    };
    if !schedule.is_non_increasing_df {
        return Ok(None);
    }
    let target = ctx.checked_target()?;
    if target <= ctx.zero_mark() {
        return Ok(Some(ctx.discounted_payoff(ctx.intrinsic(target).max(0.0))));
    }
    let lo = ctx.intrinsic(ctx.zero_mark());
    let hi = ctx.intrinsic(ctx.max_protection);
    let bound = lo.max(hi);
    if bound <= 0.0 {
        return Ok(Some(ctx.discounted_payoff(0.0)));
    }
    if lo.min(hi) >= 0.0 {
        return Ok(Some(ctx.discounted_payoff(ctx.intrinsic(target).max(0.0))));
    }
    let scale = (-ctx.zero_mark()).max(ctx.max_protection);
    let width = ctx.sigma * ctx.t_expiry.sqrt();
    if width <= 0.0 || !width.is_finite() {
        return Ok(None);
    }
    let guess_log_m = ((target - ctx.zero_mark()) / ctx.no_default_annuity).ln();
    if !guess_log_m.is_finite() {
        return Ok(None);
    }
    let Some(nodes) = build_dated_log_hazard_nodes(schedule, ctx.coupon, scale, width, guess_log_m)
    else {
        return Ok(None);
    };
    let eval_moments = |log_m: f64| -> (f64, f64, f64) {
        let location = log_m - 0.5 * width * width;
        let inv_w = 1.0 / width;
        let mut norm = 0.0;
        let mut val = 0.0;
        let mut dval = 0.0;
        for node in &nodes {
            let z = (node.log_spread - location) * inv_w;
            if z.abs() > LIMIT {
                continue;
            }
            let w_pdf = node.weight_d_lns_dx * inv_w * norm_pdf_unchecked(z);
            norm += w_pdf;
            let contrib = w_pdf * node.swap_value;
            val += contrib;
            dval += contrib * z * inv_w;
        }
        (norm, val, dval)
    };
    let mut log_m = guess_log_m;
    let mut converged = false;
    for _ in 0..25 {
        let (norm, val, dval) = eval_moments(log_m);
        if (norm - 1.0).abs() > 1e-12 || !val.is_finite() || !dval.is_finite() {
            return Ok(None);
        }
        let resid = (val - target) / scale;
        if resid.abs() <= 1e-14 {
            converged = true;
            break;
        }
        let deriv = dval / scale;
        if deriv.abs() <= 1e-16 {
            return Ok(None);
        }
        let step = (resid / deriv).clamp(-2.0, 2.0);
        if step.abs() <= 1e-13 && resid.abs() <= 1e-13 {
            converged = true;
            break;
        }
        log_m -= step;
    }
    if !converged {
        return Ok(None);
    }
    let m = log_m.exp();
    if !m.is_finite() || m <= 0.0 {
        return Ok(None);
    }
    let (norm, val, _) = eval_moments(log_m);
    if (norm - 1.0).abs() > 1e-12
        || ((val - target) / scale).abs() + INTEGRATION_BUDGET + TAIL > FIT_BUDGET
    {
        return Ok(None);
    }
    let location = m.ln() - 0.5 * width * width;
    let candidate_spread = match (ctx.strike, ctx.strike_cash, ctx.realized_loss) {
        (CdsOptionStrike::Spread(k), _, 0.0) => Some(k.as_f64()),
        (CdsOptionStrike::CleanPricePct(_), 0.0, 0.0) => Some(ctx.coupon),
        _ => None,
    };
    let verified_crossing_spread = if let Some(k_f64) = candidate_spread
        && k_f64 > 0.0
    {
        match ctx.swap_value_per_n(k_f64) {
            Ok(v) if ctx.intrinsic(v).abs() <= 1e-12 * scale => Some(k_f64),
            _ => None,
        }
    } else {
        None
    };
    let splits = match verified_crossing_spread {
        Some(k_f64) => {
            let z_star = (k_f64.ln() - location) / width;
            if z_star.abs() < LIMIT {
                vec![z_star]
            } else {
                Vec::new()
            }
        }
        None => {
            let exercise = |z: f64| -> Result<f64> {
                Ok(ctx.intrinsic(ctx.swap_value_per_n((location + width * z).exp())?))
            };
            let Ok(detected) = exercise_crossings(exercise) else {
                return Ok(None);
            };
            let Ok(expected) = expectation(bound, &detected, |z| Ok(exercise(z)?.max(0.0))) else {
                return Ok(None);
            };
            return Ok(Some(ctx.discounted_payoff(expected)));
        }
    };
    if splits.is_empty() {
        let Ok(mid_swap) = ctx.swap_value_per_n(location.exp()) else {
            return Ok(None);
        };
        let mid_val = ctx.intrinsic(mid_swap);
        return Ok(Some(ctx.discounted_payoff(if mid_val > 0.0 {
            ctx.intrinsic(target).max(0.0)
        } else {
            0.0
        })));
    }
    let z_star = splits[0];
    let log_s_star = location + width * z_star;
    let Ok((_, h_star)) = schedule.fit_with_hazard(log_s_star.exp()) else {
        return Ok(None);
    };
    let Ok((_, h_lo)) = schedule.fit_with_hazard((location - LIMIT * width).exp()) else {
        return Ok(None);
    };
    let Ok((_, h_hi)) = schedule.fit_with_hazard((location + LIMIT * width).exp()) else {
        return Ok(None);
    };
    if !h_star.is_finite()
        || h_star <= 0.0
        || !h_lo.is_finite()
        || h_lo <= 0.0
        || !h_hi.is_finite()
        || h_hi <= 0.0
    {
        return Ok(None);
    }
    let x_star = h_star.ln();
    let x_lo = h_lo.ln().min(x_star);
    let x_hi = h_hi.ln().max(x_star);
    let span = (x_hi - x_lo).max(1e-30);
    let mut sum = NeumaierAccumulator::default();
    let inv_w = 1.0 / width;
    for (left, right) in [(x_lo, x_star), (x_star, x_hi)] {
        if right <= left {
            continue;
        }
        let budget = (INTEGRATION_BUDGET * 0.1) * (right - left) / span;
        let Ok(val) = gauss_legendre_integrate_adaptive(
            |x| {
                let h = x.exp();
                let (legs, dp_dh, da_dh) = schedule.flat_legs_with_deriv(h);
                if legs.annuity <= 0.0 || legs.protection <= 0.0 {
                    return Ok(0.0);
                }
                let s = legs.protection / legs.annuity;
                let z = (s.ln() - location) * inv_w;
                if z.abs() > LIMIT {
                    return Ok(0.0);
                }
                let ds_dh = (dp_dh * legs.annuity - legs.protection * da_dh)
                    / (legs.annuity * legs.annuity);
                let d_lns_dx = (h / s) * ds_dh;
                let payoff = ctx.intrinsic((s - ctx.coupon) * legs.annuity).max(0.0);
                Ok((payoff / bound) * d_lns_dx * inv_w * norm_pdf_unchecked(z))
            },
            left,
            right,
            16,
            budget,
            32,
            100_000,
        ) else {
            return Ok(None);
        };
        sum.add(val)?;
    }
    Ok(Some(ctx.discounted_payoff(sum.get_total()? * bound)))
}

/// Integrate the holder payoff, splitting at detected exercise crossings.
///
/// # Arguments
///
/// - `ctx` - Dated contract, settlement and default terms.
/// - `m` - Fitted mean spread in decimal units at the supplied horizon.
/// - `t_expiry` - Nonnegative diffusion horizon in model years.
pub fn price_with_calibrated_mean(ctx: &ForwardCdsContext, m: f64, t_expiry: f64) -> Result<f64> {
    if !m.is_finite() || m < 0.0 || !t_expiry.is_finite() || t_expiry < 0.0 {
        return Err(Error::Validation(
            "Invalid CDS spread mean or horizon".into(),
        ));
    }
    let width = ctx.sigma * t_expiry.sqrt();
    let lo = ctx.intrinsic(ctx.zero_mark());
    let hi = ctx.intrinsic(ctx.max_protection);
    let bound = lo.max(hi);
    if bound <= 0.0 {
        return Ok(ctx.discounted_payoff(0.0));
    }
    if lo.min(hi) >= 0.0 || width == 0.0 || m == 0.0 {
        return Ok(ctx.discounted_payoff(ctx.intrinsic(ctx.checked_target()?).max(0.0)));
    }
    let location = m.ln() - 0.5 * width * width;
    let exercise = |z: f64| -> Result<f64> {
        Ok(ctx.intrinsic(ctx.swap_value_per_n((location + width * z).exp())?))
    };
    let splits = exercise_crossings(exercise)?;
    let expected = expectation(bound, &splits, |z| Ok(exercise(z)?.max(0.0)))?;
    Ok(ctx.discounted_payoff(expected))
}
