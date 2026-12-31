//! Checked continuous first-passage cash and terminal payoff expectations.
use super::super::black::{deterministic_log_moneyness, mills_quotient, shifted_log_moneyness};
use super::super::{bs_price, vanilla::checked_premium};
use crate::types::{OptionMarketParams, OptionType};
use finstack_quant_core::math::integration::adaptive_simpson;
use finstack_quant_core::math::special_functions::{log_norm_cdf, norm_cdf, norm_pdf};
use finstack_quant_core::math::summation::log_add_exp;
use finstack_quant_core::types::{BarrierDirection, BarrierType, PayoutTiming};
use finstack_quant_core::validation::{
    validate_f64_finite, validate_f64_non_negative, validate_f64_positive,
};
use finstack_quant_core::{Error, Result};

/// Constant continuous GBM parameters for the eligible remaining window.
#[derive(Clone, Copy, Debug)]
pub struct BarrierParams {
    spot: f64,
    barrier: f64,
    time: f64,
    rate: f64,
    div_yield: f64,
    vol: f64,
}

/// Trigger and payment date of a conditional cash amount.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarrierCash {
    /// Pay at the first eligible hit.
    HitAtHit,
    /// Pay at expiry if hit.
    HitAtExpiry,
    /// Pay at expiry if never hit.
    NoHitAtExpiry,
}

impl BarrierCash {
    /// Translate an explicit product rebate to its cash trigger.
    ///
    /// # Arguments
    ///
    /// * `kind` - Knockouts pay on hit and knock-ins pay on survival.
    /// * `timing` - Contractual payment timing. No-hit cash requires expiry.
    pub fn from_rebate(kind: BarrierType, timing: PayoutTiming) -> Result<Self> {
        validate_rebate_timing("barrier", kind, true, Some(timing))?;
        Ok(if kind.is_knock_in() {
            Self::NoHitAtExpiry
        } else if timing == PayoutTiming::AtHit {
            Self::HitAtHit
        } else {
            Self::HitAtExpiry
        })
    }
}

fn unresolved() -> Error {
    Error::Internal("unresolved continuous barrier geometry".into())
}

impl BarrierParams {
    /// Admit the complete path law before selecting an entitlement.
    ///
    /// # Arguments
    ///
    /// * `spot` - Eligible positive current spot in price units.
    /// * `barrier` - Positive inclusive trigger in the same price units.
    /// * `time` - Nonnegative monitoring horizon in model years.
    /// * `rate` - Continuous annual domestic discount rate as a decimal.
    /// * `div_yield` - Continuous annual dividend yield or foreign rate as a decimal.
    /// * `vol` - Nonnegative annual decimal relative volatility.
    pub fn new(
        spot: f64,
        barrier: f64,
        time: f64,
        rate: f64,
        div_yield: f64,
        vol: f64,
    ) -> Result<Self> {
        validate_f64_positive(spot, "barrier spot")?;
        validate_f64_positive(barrier, "barrier level")?;
        validate_f64_non_negative(time, "barrier horizon")?;
        validate_f64_finite(rate, "barrier rate")?;
        validate_f64_finite(div_yield, "barrier yield")?;
        validate_f64_non_negative(vol, "barrier volatility")?;
        Ok(Self {
            spot,
            barrier,
            time,
            rate,
            div_yield,
            vol,
        })
    }

    fn certain_hit(&self, direction: BarrierDirection) -> Result<Option<bool>> {
        let up = direction == BarrierDirection::Up;
        if if up {
            self.spot >= self.barrier
        } else {
            self.spot <= self.barrier
        } {
            return Ok(Some(true));
        }
        if self.time == 0. {
            return Ok(Some(false));
        }
        if self.vol > 0. {
            return Ok(None);
        }
        let m = deterministic_log_moneyness(
            self.spot,
            self.barrier,
            self.rate,
            self.div_yield,
            self.time,
        )
        .ok_or_else(unresolved)?;
        Ok(Some(if up { m >= 0. } else { m <= 0. }))
    }

    fn path(&self, direction: BarrierDirection) -> Result<Path> {
        let d = if direction == BarrierDirection::Up {
            1.
        } else {
            -1.
        };
        let w = self.vol * self.time.sqrt();
        let a = d * shifted_log_moneyness(self.barrier, self.spot, 0.);
        let x = a / w;
        let b = d * ((self.rate - self.div_yield) * self.time.sqrt() / self.vol - 0.5 * w);
        if !w.is_finite() || !b.is_finite() || !x.is_finite() || x <= 0. {
            return Err(unresolved());
        }
        Ok(Path { d, w, x, b })
    }
}

// x is the barrier distance and b the oriented mean, both in units of
// total standard deviation w. Image mass uses exp(2bx) Φ(-b-x).
struct Path {
    d: f64,
    w: f64,
    x: f64,
    b: f64,
}

fn log_diff(high: f64, low: f64) -> Result<f64> {
    if high > low {
        Ok(high + (-(low - high).exp_m1()).ln())
    } else {
        Err(unresolved())
    }
}

fn log_image(x: f64, b: f64) -> Result<f64> {
    if x + b > 10. {
        // Factor out the reflected normal density before taking the
        // logarithm. This avoids two enormous cancelling exponents.
        let z = x + b;
        let mut r = 0.;
        for n in (1..=24).rev() {
            r = 1. / (z + f64::from(n) * r);
        }
        Ok(-0.5 * (x - b) * (x - b) - 0.5 * std::f64::consts::TAU.ln() + r.ln())
    } else {
        Ok(2. * x * b + log_norm_cdf(-x - b)?)
    }
}
fn log_hit(x: f64, b: f64) -> Result<f64> {
    Ok(log_add_exp(log_norm_cdf(b - x)?, log_image(x, b)?))
}

fn log_survival(x: f64, b: f64) -> Result<f64> {
    if b == 0. {
        return Ok(libm::erf(x * std::f64::consts::FRAC_1_SQRT_2).ln());
    }
    if b - x >= 4. {
        return Ok(-0.5 * (b - x) * (b - x) - 0.5 * std::f64::consts::TAU.ln()
            + (2. * x).ln()
            + mills_quotient(b - x, b + x).ln());
    }
    if x * (1. + b.abs()) < 1e-5 {
        // Φ(x-b)-Φ(-x-b), expanding the centered density integral.
        let area = 2. * x * norm_pdf(b)? * (1. + (b * b - 1.) * x * x / 6.);
        let q = area - (2. * x * b).exp_m1() * norm_cdf(-b - x)?;
        if q > 0. {
            return Ok(q.ln());
        }
        return Err(unresolved());
    }
    log_diff(log_norm_cdf(x - b)?, log_image(x, b)?)
}

impl Path {
    fn log_at_hit(&self, rt: f64) -> Result<f64> {
        let Self { x, b, .. } = *self;
        let hit = log_hit(x, b)?;
        if rt == 0. {
            return Ok(hit);
        }
        let discriminant = b.mul_add(b, 2. * rt);
        if discriminant >= 0. {
            let root = discriminant.sqrt();
            let difference = if b > 0. {
                -2. * rt / (b + root)
            } else {
                b - root
            };
            return Ok(difference * x + log_hit(x, root)?);
        }
        // Integrate in the discounted time coordinate. Near certain hit
        // compare survival tails instead of two rounded CDF values.
        let c = -rt;
        let log_e = if c > 50. { c } else { c.exp_m1().ln() };
        let survival = log_survival(x, b)?;
        let g = |v: f64| -> Result<f64> {
            if v == 0. || v.to_bits() == 1.0f64.to_bits() {
                return Ok(v);
            }
            let u = if c < 1. {
                (c.exp_m1() * (1. - v)).ln_1p() / c
            } else {
                1. + (v * (-c).exp_m1()).ln_1p() / c
            };
            if !(0.0..1.0).contains(&u) || u == 0. {
                return Err(unresolved());
            }
            let t = u.sqrt();
            if hit < -std::f64::consts::LN_2 {
                let ratio = log_hit(x / t, b * t)? - hit;
                if ratio > 0. {
                    return Err(unresolved());
                }
                Ok(-ratio.exp_m1())
            } else {
                let later = log_survival(x / t, b * t)?;
                if later.partial_cmp(&survival) == Some(std::cmp::Ordering::Equal) {
                    return Ok(0.);
                }
                Ok((log_diff(later, survival)? - hit).exp())
            }
        };
        let mid = g(0.5)?;
        let tolerance = 1e-12 * ((-log_e).exp() + 0.5 * mid).min(1.);
        if tolerance <= 0. {
            return Err(unresolved());
        }
        let integral = adaptive_simpson(
            |v| {
                if v.to_bits() == 0.5f64.to_bits() {
                    Ok(mid)
                } else {
                    g(v)
                }
            },
            0.,
            1.,
            tolerance,
            48,
            100_000,
        )?;
        if integral <= 0. || integral > 1. {
            return Err(unresolved());
        }
        Ok(hit + log_add_exp(0., log_e + integral.ln()))
    }
}

/// Probability of a hit during the inclusive remaining window.
///
/// # Arguments
///
/// * `params` - Admitted constant path law and current eligible observation.
/// * `direction` - Up hits at or above the level, down at or below.
pub fn barrier_touch_probability(
    params: &BarrierParams,
    direction: BarrierDirection,
) -> Result<f64> {
    if let Some(hit) = params.certain_hit(direction)? {
        return Ok(if hit { 1. } else { 0. });
    }
    let p = params.path(direction)?;
    let hit = log_hit(p.x, p.b)?;
    let value = if hit > -std::f64::consts::LN_2 {
        -log_survival(p.x, p.b)?.exp_m1()
    } else {
        hit.exp()
    };
    if (0.0..=1.0).contains(&value) {
        Ok(value)
    } else {
        Err(unresolved())
    }
}

/// Discounted conditional cash evaluated directly in the requested payment scale.
///
/// # Arguments
///
/// * `params` - Admitted path law with constant discount rate.
/// * `direction` - Inclusive trigger direction, independent of cash entitlement.
/// * `cash` - Hit or survival event and contractual payment timing.
/// * `amount` - Nonnegative cash amount in payment currency units.
pub fn barrier_cash(
    params: &BarrierParams,
    direction: BarrierDirection,
    cash: BarrierCash,
    amount: f64,
) -> Result<f64> {
    validate_f64_non_negative(amount, "barrier cash amount")?;
    if amount == 0. {
        return Ok(0.);
    }
    let p = params;
    let rt = p.rate * p.time;
    let factor = if let Some(hit) = p.certain_hit(direction)? {
        if hit == (cash == BarrierCash::NoHitAtExpiry) {
            return Ok(0.);
        }
        if cash == BarrierCash::HitAtHit {
            if if direction == BarrierDirection::Up {
                p.spot >= p.barrier
            } else {
                p.spot <= p.barrier
            } {
                return Ok(amount);
            }
            -p.rate * (shifted_log_moneyness(p.barrier, p.spot, 0.) / (p.rate - p.div_yield))
        } else {
            -rt
        }
    } else {
        let path = p.path(direction)?;
        match cash {
            BarrierCash::HitAtExpiry => log_hit(path.x, path.b)? - rt,
            BarrierCash::NoHitAtExpiry => log_survival(path.x, path.b)? - rt,
            BarrierCash::HitAtHit => path.log_at_hit(rt)?,
        }
    };
    if factor == 0. {
        return Ok(amount);
    }
    checked_premium((amount.ln() + factor).exp(), true, "barrier cash")
}

/// Validate a barrier product's rebate and its payment timing together.
///
/// A rebate requires an explicit timing, and a timing requires a rebate: no
/// timing is invented for cash that does not exist. A knock-in (no-hit)
/// rebate is only determined at expiry, so it must use
/// [`PayoutTiming::AtExpiry`]; [`PayoutTiming::AtHit`] is rejected rather
/// than silently repriced.
///
/// # Arguments
///
/// * `product` - Product name used to prefix the error message, for example
///   `"BarrierOption"`.
/// * `barrier_type` - Contractual barrier classification; only its in/out
///   sense matters here.
/// * `has_rebate` - Whether the product carries a rebate amount (including an
///   explicit zero amount).
/// * `timing` - The product's selected rebate payment timing, or `None` when
///   the product has no rebate.
///
/// # Errors
///
/// Returns [`finstack_quant_core::Error::Validation`] when a rebate has no
/// timing, a timing has no rebate, or a knock-in rebate selects `AtHit`.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_core::types::{BarrierType, PayoutTiming};
/// use finstack_quant_models::closed_form::validate_rebate_timing;
///
/// assert!(validate_rebate_timing("Example", BarrierType::UpAndOut, true, Some(PayoutTiming::AtHit)).is_ok());
/// assert!(validate_rebate_timing("Example", BarrierType::DownAndIn, true, Some(PayoutTiming::AtHit)).is_err());
/// assert!(validate_rebate_timing("Example", BarrierType::UpAndOut, true, None).is_err());
/// assert!(validate_rebate_timing("Example", BarrierType::UpAndOut, false, None).is_ok());
/// ```
pub fn validate_rebate_timing(
    product: &str,
    barrier_type: BarrierType,
    has_rebate: bool,
    timing: Option<PayoutTiming>,
) -> finstack_quant_core::Result<()> {
    match (has_rebate, timing) {
        (true, None) => Err(finstack_quant_core::Error::Validation(format!(
            "{product} rebate requires an explicit rebate_timing (at_hit or at_expiry)"
        ))),
        (false, Some(_)) => Err(finstack_quant_core::Error::Validation(format!(
            "{product} rebate_timing requires a rebate"
        ))),
        (true, Some(PayoutTiming::AtHit)) if barrier_type.is_knock_in() => {
            Err(finstack_quant_core::Error::Validation(format!(
                "{product} knock-in rebates are paid only if no hit occurred, so rebate_timing must be at_expiry"
            )))
        }
        (false, None) | (true, Some(_)) => Ok(()),
    }
}

// Log probability on a truncated support. Use upper-tail symmetry for
// positive lower endpoints so the subtraction retains small probabilities.
fn log_interval(lo: f64, hi: f64) -> Result<f64> {
    if lo >= hi {
        return Ok(f64::NEG_INFINITY);
    }
    if lo > 0. {
        log_diff(log_norm_cdf(-lo)?, log_norm_cdf(-hi)?)
    } else {
        log_diff(log_norm_cdf(hi)?, log_norm_cdf(lo)?)
    }
}

impl Path {
    // Exponential tilting shifts the Gaussian mean by d*w for the stock
    // moment. Intersect exercise with each side of the absorbing boundary
    // before differencing the direct and image measures.
    fn moment(&self, k: f64, increasing: bool, hit: bool, mean: f64) -> Result<f64> {
        let x = self.x;
        let (lo, hi) = if increasing {
            (k, f64::INFINITY)
        } else {
            (f64::NEG_INFINITY, k)
        };
        // For a surviving lower tail ending at k < x, shifting the mean
        // by x-k turns the direct CDF into a full survival term plus
        // an image weighted by 1-exp(-2x(x-k)). Both terms are positive,
        // including when spot is just one representable step from contact.
        // When x(x-k) >= 1 the original image is at most exp(-2)
        // times the direct mass. Keep the unshifted coordinates there
        // to avoid losing strike information at remote barriers.
        if !hit && !increasing && k < x && x * (x - k) < 1. {
            let gap = x - k;
            let shifted = mean + gap;
            let log_weight = (-(-2. * x * gap).exp_m1()).ln();
            return Ok(log_add_exp(
                log_survival(x, shifted)?,
                log_image(x, shifted)? + log_weight,
            ));
        }
        let upper = hi.min(x);
        let full_image =
            upper.partial_cmp(&x) == Some(std::cmp::Ordering::Equal) && lo == f64::NEG_INFINITY;
        let image = if full_image {
            log_image(x, mean)?
        } else {
            2. * x * mean + log_interval(lo - 2. * x - mean, upper - 2. * x - mean)?
        };
        if hit {
            Ok(log_add_exp(
                image,
                log_interval(lo.max(x) - mean, hi - mean)?,
            ))
        } else if full_image {
            log_survival(x, mean)
        } else {
            log_diff(log_interval(lo - mean, upper - mean)?, image)
        }
    }
}

/// Discounted no-rebate premium on a continuously monitored European option.
///
/// # Arguments
///
/// * `params` - Admitted path law for the eligible remaining monitoring window.
/// * `strike` - Positive exercise price in spot units.
/// * `barrier_type` - Inclusive direction and knock-in or knockout event.
/// * `option_type` - European call or put on the terminal spot.
pub fn barrier_price(
    params: &BarrierParams,
    strike: f64,
    barrier_type: BarrierType,
    option_type: OptionType,
) -> Result<f64> {
    validate_f64_positive(strike, "barrier strike")?;
    let p = params;
    let vanilla = || {
        bs_price(&OptionMarketParams {
            spot: p.spot,
            strike,
            rate: p.rate,
            dividend_yield: p.div_yield,
            volatility: p.vol,
            time_to_expiry: p.time,
            option_type,
        })
    };
    let direction = barrier_type.direction();
    let hit = barrier_type.is_knock_in();
    if let Some(crossed) = p.certain_hit(direction)? {
        return if crossed == hit { vanilla() } else { Ok(0.) };
    }
    let increasing = barrier_type.is_up() == (option_type == OptionType::Call);
    if increasing
        && (if barrier_type.is_up() {
            strike >= p.barrier
        } else {
            strike <= p.barrier
        })
    {
        return if hit { vanilla() } else { Ok(0.) };
    }
    let path = p.path(direction)?;
    let Path { x, b, d, w } = path;
    let k = d * shifted_log_moneyness(strike, p.spot, 0.) / w;
    // Bound the entire omitted knock-in payoff by the asset (call) or
    // strike (put) times the corresponding tilted hitting probability.
    if !hit {
        let upper = match option_type {
            OptionType::Call => p.spot.ln() - p.div_yield * p.time + log_hit(x, b + d * w)?,
            OptionType::Put => strike.ln() - p.rate * p.time + log_hit(x, b)?,
        };
        if upper < f64::from_bits(1).ln() - std::f64::consts::LN_2 {
            return vanilla();
        }
    }
    let width = d * shifted_log_moneyness(p.barrier, strike, 0.) / w;
    let value = if !hit && increasing && width * (1. + x + b.abs() + w) < 1e-4 {
        // Integrate y(1-y) on the killed interval y=(z-k)/(x-k),
        // through quadratic order in scaled width. Its normalized moments
        // E[y]=1/2, E[y²]=3/10, E[y(1-y)]=1/5 give these coefficients.
        let a = x - b;
        let correction = width * (0.25 * d * w - 0.5 * b)
            + 0.3
                * ((w * width).powi(2) / 6. + (a * width).powi(2) / 2.
                    - width * width / 2.
                    - (a * width) * (x * width)
                    + 2. * (x * width).powi(2) / 3.)
            - 0.1 * d * (w * width) * (b * width);
        strike.ln() - p.rate * p.time - 0.5 * (x - b) * (x - b) - 0.5 * std::f64::consts::TAU.ln()
            + w.ln()
            + x.ln()
            + 3. * width.ln()
            - 3f64.ln()
            + correction.ln_1p()
    } else {
        let stock =
            p.spot.ln() - p.div_yield * p.time + path.moment(k, increasing, hit, b + d * w)?;
        let cash = strike.ln() - p.rate * p.time + path.moment(k, increasing, hit, b)?;
        if option_type == OptionType::Call {
            log_diff(stock, cash)?
        } else {
            log_diff(cash, stock)?
        }
    };
    checked_premium(value.exp(), true, "barrier")
}
