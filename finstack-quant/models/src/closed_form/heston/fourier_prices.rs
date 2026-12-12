//! One scalar inversion under the bounded profile in MODELS-ANALYTIC-09.

use crate::fourier::numerical;
use crate::types::{OptionContractParams, OptionType};
use crate::volatility::heston::{Contour, HestonParams, heston_log_cf};
use finstack_quant_core::math::integration::gauss_legendre_grid;
use finstack_quant_core::math::special_functions::log_norm_cdf;
use finstack_quant_core::math::summation::NeumaierAccumulator;
use finstack_quant_core::{Error, InputError, Result};
use num_rational::BigRational;
use num_traits::{One, ToPrimitive};
use std::f64::consts::PI;

const MAX_NODES: usize = 1_048_576;
const ORDER: usize = 16;

fn convergence(reason: String, iterations: usize, last_x: f64, residual: f64) -> Error {
    InputError::SolverConvergenceFailed {
        iterations,
        last_x,
        residual,
        reason,
    }
    .into()
}

/// Each candidate is a power of two. Compute the two rational lower
/// exponents exactly before flooring, so tiny inputs and large products
/// cannot give a falsely optimistic truncation bound.
pub(super) fn select_cutoff(p: &HestonParams, t: f64) -> Result<(f64, f64)> {
    let exact =
        |v| BigRational::from_float(v).ok_or_else(|| numerical("Heston tail factor is non-finite"));
    let time = exact(t)?;
    let rho = exact(p.rho.abs())?;
    let sigma_t = exact(p.vol_of_vol)? * &time;
    let kt = exact(p.kappa)? * &time;
    let one = BigRational::one();
    let two = BigRational::from_integer(2.into());
    let four = BigRational::from_integer(4.into());
    let half = exact(0.5)?;
    let mut numerator =
        (&one - &rho * &rho) * &half * &time * (exact(p.v0)? + exact(p.theta)? * &kt * &half);
    let cash = &one + kt;
    let share = &cash + rho * &sigma_t;
    let mut slope = sigma_t;
    let mut cutoff = 1.0;
    let mut tail = 2.0;
    for candidate in 0..64 {
        let bound = |base: &BigRational| {
            let exponent = (&numerator / (base + &slope))
                .to_integer()
                .to_i32()
                .unwrap_or(i32::MAX);
            // Keep a representable upper bound even below the binary64 range.
            libm::scalbn(1.0, -exponent.min(1074))
        };
        // Share has the larger denominator and therefore the larger bound.
        // Round upwards only when the exact dyadic sum lost a positive term.
        let first = bound(&share);
        let second = bound(&cash);
        tail = first + second;
        if tail - first < second {
            tail = tail.next_up();
        }
        if tail <= f64::EPSILON {
            return Ok((cutoff, tail));
        }
        if candidate < 63 {
            numerator *= &four;
            slope *= &two;
            cutoff *= 2.0;
        }
    }
    Err(convergence(
        "Heston cutoff search exhausted".into(),
        64,
        cutoff,
        tail,
    ))
}

/// E[∫v ds] with the contour's own mean reversion, including b <= 0.
fn integrated_variance(p: &HestonParams, t: f64, side: Contour) -> f64 {
    let x = side.drift(p) * t;
    let (h, g) = if x.abs() < 1e-4 {
        let g = 0.5 - x * (1.0 / 6.0 - x * (1.0 / 24.0 - x / 120.0));
        (1.0 - x * g, g)
    } else {
        let h = -(-x).exp_m1() / x;
        (h, (1.0 - h) / x)
    };
    (p.v0 * h + p.theta * (p.kappa * t * g)) * t
}

pub(super) fn initial_panels(p: &HestonParams, t: f64, m: f64, cutoff: f64) -> Result<usize> {
    let cash = integrated_variance(p, t, Contour::Cash);
    let share = integrated_variance(p, t, Contour::Share);
    if !cash.is_finite() || !share.is_finite() || cash <= 0.0 || share <= 0.0 {
        return Err(numerical(
            "Heston expected integrated variance is unrepresentable",
        ));
    }
    let variance = cash.max(share);
    let count = (cutoff * (m.abs() + 0.5 * variance + variance.sqrt())).ceil();
    if count > (MAX_NODES / ORDER) as f64 {
        return Err(convergence(
            "Heston initial mesh exceeds work budget".into(),
            0,
            cutoff,
            count,
        ));
    }
    Ok((count as usize).max(1))
}

pub(super) fn preflight(used: usize, panels: usize) -> Option<usize> {
    used.checked_add(panels.checked_mul(ORDER)?)
        .filter(|&n| n <= MAX_NODES)
}

struct Geometry {
    m: f64,
    log_scale: f64,
    a: f64,
    b: f64,
    spread: f64,
}

impl Geometry {
    fn new(c: &OptionContractParams) -> Result<Self> {
        let t = c.time_to_expiry;
        let relative = (c.spot - c.strike) / c.strike;
        let log_ratio = if relative.abs() < 0.5 {
            relative.ln_1p()
        } else {
            c.spot.ln() - c.strike.ln()
        };
        let m = (c.rate - c.dividend_yield).mul_add(t, log_ratio);
        let low = (-m.abs()).exp();
        let (a, b, log_scale) = if m > 0.0 {
            (1.0, low, (-c.dividend_yield).mul_add(t, c.spot.ln()))
        } else {
            (low, 1.0, (-c.rate).mul_add(t, c.strike.ln()))
        };
        if !m.is_finite() || !log_scale.is_finite() {
            return Err(numerical(
                "Heston discounted leg geometry is unrepresentable",
            ));
        }
        Ok(Self {
            m,
            a,
            b,
            log_scale,
            spread: -(-m.abs()).exp_m1(),
        })
    }

    fn intrinsic(&self, option_type: OptionType) -> f64 {
        if (self.m > 0.0) == (option_type == OptionType::Call) {
            self.spread
        } else {
            0.0
        }
    }

    fn restore(&self, log_value: f64) -> Result<f64> {
        let price = (self.log_scale + log_value).exp();
        if price.is_finite() && price > 0.0 {
            Ok(price)
        } else {
            Err(numerical(
                "Heston requested positive premium is unrepresentable",
            ))
        }
    }

    // Exact deterministic dynamics. Compute sqrt(I) from the two positive
    // variance weights before their product can underflow. At forward ATM,
    // erf avoids cancellation between two probabilities near one half.
    fn deterministic(&self, c: &OptionContractParams, p: &HestonParams) -> Result<f64> {
        let t = c.time_to_expiry;
        let x = p.kappa * t;
        let a = if x == 0.0 { 1.0 } else { -(-x).exp_m1() / x };
        let sqrt_b = if x < 1e-4 {
            p.kappa.sqrt() * t.sqrt() * (0.5 - x * (1.0 / 6.0 - x / 24.0)).sqrt()
        } else {
            (1.0 - a).sqrt()
        };
        let sd = (p.v0.sqrt() * a.sqrt()).hypot(p.theta.sqrt() * sqrt_b) * t.sqrt();
        if sd <= 0.0 || !sd.is_finite() {
            return Err(numerical(
                "Heston deterministic total deviation is unrepresentable",
            ));
        }
        if self.m == 0.0 {
            let log_value = if sd < 1e-8 {
                sd.ln() - 0.5 * (2.0 * PI).ln()
            } else {
                libm::erf(sd / (2.0 * 2.0_f64.sqrt())).ln()
            };
            return self.restore(log_value);
        }
        let distance = self.m.abs();
        let z = -distance / sd;
        let first = log_norm_cdf(z + 0.5 * sd)? - distance;
        let second = log_norm_cdf(z - 0.5 * sd)?;
        let intrinsic = self.intrinsic(c.option_type);
        if intrinsic > 0.0 && first == f64::NEG_INFINITY {
            return self.restore(intrinsic.ln());
        }
        let difference = -(second - first).exp_m1();
        if !difference.is_finite() || difference <= 0.0 {
            return Err(numerical("Heston deterministic time value is unresolved"));
        }
        let log_tv = first + difference.ln();
        if intrinsic == 0.0 {
            self.restore(log_tv)
        } else {
            self.restore((intrinsic + log_tv.exp()).ln())
        }
    }
}

struct Estimate {
    share: f64,
    cash: f64,
    time_value: f64,
    roundoff: f64,
}

impl Estimate {
    fn eligible(&self, limit: f64) -> bool {
        (0.0..=1.0).contains(&self.share)
            && (0.0..=1.0).contains(&self.cash)
            && self.time_value > 0.0
            && self.time_value < limit
    }
}

/// Keep the weight and inverse frequency with the characteristic function
/// before exponentiating, including when an unweighted modulus rounds to zero.
fn estimate(
    p: &HestonParams,
    t: f64,
    g: &Geometry,
    cutoff: f64,
    panels: usize,
) -> Result<Estimate> {
    let mut share = NeumaierAccumulator::new();
    let mut cash = NeumaierAccumulator::new();
    let mut value = NeumaierAccumulator::new();
    let mut mass = NeumaierAccumulator::new();
    value.add(-0.5 * g.spread)?;
    mass.add(0.5 * (g.a + g.b))?;
    for (u, weight) in gauss_legendre_grid(0.0, cutoff, ORDER, panels)? {
        let l1 = heston_log_cf(Contour::Share, u, t, p)?;
        let l2 = heston_log_cf(Contour::Cash, u, t, p)?;
        let phase1 = u.mul_add(g.m, l1.im);
        let phase2 = u.mul_add(g.m, l2.im);
        if !phase1.is_finite() || !phase2.is_finite() {
            return Err(numerical(format!("Heston phase unresolved at u={u}")));
        }
        let factor = weight / (PI * u);
        let weighted = |log: f64| {
            if log < -700.0 {
                (log + factor.ln()).exp()
            } else {
                factor * log.exp()
            }
        };
        let f1 = weighted(l1.re) * phase1.sin();
        let f2 = weighted(l2.re) * phase2.sin();
        share.add(f1)?;
        cash.add(f2)?;
        mass.add(g.a * f1.abs() + g.b * f2.abs())?;
        // For close phases and moduli, form the difference before rounding
        // either leg. The common market phase cancels in the sine difference.
        let delta = l1.re - l2.re + g.m;
        let angle = l1.im - l2.im;
        let pair = if delta.abs() < 0.5 && angle.abs() < 0.5 {
            let sine_delta = 2.0 * (0.5 * angle).sin() * (phase2 + 0.5 * angle).cos();
            g.b * weighted(l2.re) * (delta.exp_m1() * phase1.sin() + sine_delta)
        } else {
            g.a.mul_add(f1, -g.b * f2)
        };
        value.add(pair)?;
    }
    let sign = if g.m <= 0.0 { 1.0 } else { -1.0 };
    Ok(Estimate {
        share: 0.5 + sign * share.get_total()?,
        cash: 0.5 + sign * cash.get_total()?,
        time_value: value.get_total()?,
        roundoff: 64.0 * f64::EPSILON * mass.get_total()?,
    })
}

fn invert(p: &HestonParams, t: f64, g: &Geometry) -> Result<f64> {
    let (cutoff, tail) = select_cutoff(p, t)?;
    let mut panels = initial_panels(p, t, g.m, cutoff)?;
    let limit = g.a.min(g.b);
    let mut nodes = 0;
    let mut previous: Option<f64> = None;
    let mut last_change: Option<f64> = None;
    let mut residual = tail;
    let mut reason = "initial mesh".to_string();
    loop {
        let Some(next) = preflight(nodes, panels) else {
            return Err(convergence(
                format!("Heston work budget exhausted at {reason}"),
                nodes,
                cutoff,
                residual,
            ));
        };
        let grid = estimate(p, t, g, cutoff, panels)?;
        nodes = next;
        let q = grid.time_value;
        if !grid.eligible(limit) {
            reason = format!(
                "raw probabilities ({}, {}) or time value {q} outside bounds",
                grid.share, grid.cash
            );
            previous = None;
            last_change = None;
        } else {
            reason = format!("time value {q}, mesh refinement");
            if let Some(old) = previous {
                let change = (q - old).abs();
                if let Some(last) = last_change {
                    residual = (tail + change.max(last) + grid.roundoff).next_up();
                    if residual <= 1e-9 * q && residual < limit - q {
                        return Ok(q);
                    }
                    reason = format!("time value {q}, mesh gate with roundoff {}", grid.roundoff);
                }
                last_change = Some(change);
            }
            previous = Some(q);
        }
        // A sampled grid contains at most MAX_NODES / ORDER panels.
        panels *= 2;
    }
}

/// Price a European call or put under the Heston model. At expiry the
/// original payoff is returned. Exact zero vol-of-vol uses integrated
/// deterministic variance. Positive vol-of-vol uses a bounded inversion
/// with an analytic tail bound and three successive fixed-cutoff grids.
///
/// # Arguments
///
/// * `contract` - Positive spot and strike in matching quote units, finite
///   annual continuously compounded decimal rate and dividend yield,
///   nonnegative expiry in model years and the required call or put side.
/// * `heston` - Initial and long-run annualized variance, annual mean reversion,
///   nonnegative volatility of variance and correlation strictly inside (-1, 1).
///
/// # Errors
///
/// Invalid terms fail validation. Numerical errors preserve the transform,
/// geometry or range failure. The convergence error identifies a cutoff,
/// work or time-value resolution failure, including unresolved wings.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_models::closed_form::heston_price;
/// use finstack_quant_models::types::{OptionContractParams, OptionType};
/// use finstack_quant_models::volatility::heston::HestonParams;
/// let contract = OptionContractParams {
///     spot: 100.0, strike: 100.0, rate: 0.05, dividend_yield: 0.02,
///     time_to_expiry: 1.0, option_type: OptionType::Call,
/// };
/// let model = HestonParams::new(0.04, 2.0, 0.04, 0.3, -0.7)?;
/// let price = heston_price(&contract, &model)?;
/// assert!(price > 5.0 && price < 15.0);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn heston_price(contract: &OptionContractParams, heston: &HestonParams) -> Result<f64> {
    contract.validate()?;
    heston.validate()?;
    if contract.time_to_expiry == 0.0 {
        return Ok(contract
            .option_type
            .intrinsic(contract.spot, contract.strike));
    }
    let geometry = Geometry::new(contract)?;
    if heston.vol_of_vol == 0.0 {
        return geometry.deterministic(contract, heston);
    }
    let tv = invert(heston, contract.time_to_expiry, &geometry)?;
    geometry.restore((tv + geometry.intrinsic(contract.option_type)).ln())
}
