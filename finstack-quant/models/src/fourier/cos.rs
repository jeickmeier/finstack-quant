//! Checked scalar Fourier-cosine pricing with separate spectral and window error budgets.
//! Calls use the bounded reflected payoff in the share measure, puts in the cash measure.

use super::{invalid_input, law::Law, numerical};
use crate::types::{OptionContractParams, OptionMarketParams, OptionType};
use finstack_quant_core::math::summation::NeumaierAccumulator;
use finstack_quant_core::{InputError, Result};
use std::f64::consts::PI;

const MAX_TERMS: usize = 65_536;

/// Starting search resolution and required absolute error per underlying unit.
#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(try_from = "CosControls")]
#[schemars(!try_from, deny_unknown_fields)]
pub struct CosConfig {
    /// Initial number of cosine terms, from 2 through 65,536.
    #[schemars(range(min = 2, max = 65536))]
    initial_terms: usize,
    /// Positive initial multiplier on the cumulant width.
    #[schemars(extend("exclusiveMinimum"=0.0))]
    initial_l: f64,
    /// Positive absolute tolerance in discounted premium units per underlying.
    #[schemars(extend("exclusiveMinimum"=0.0))]
    price_abs_tol: f64,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct CosControls {
    initial_terms: usize,
    initial_l: f64,
    price_abs_tol: f64,
}

impl TryFrom<CosControls> for CosConfig {
    type Error = finstack_quant_core::Error;
    fn try_from(value: CosControls) -> Result<Self> {
        Self::new(value.initial_terms, value.initial_l, value.price_abs_tol)
    }
}

impl CosConfig {
    /// Construct immutable search controls for scalar COS pricing.
    ///
    /// # Arguments
    /// * `initial_terms` - Starting term count, from 2 through 65,536.
    /// * `initial_l` - Positive finite initial cumulant-window multiplier.
    /// * `price_abs_tol` - Positive finite absolute tolerance in discounted premium units.
    pub fn new(initial_terms: usize, initial_l: f64, price_abs_tol: f64) -> Result<Self> {
        if !(2..=MAX_TERMS).contains(&initial_terms)
            || !initial_l.is_finite()
            || initial_l <= 0.0
            || !price_abs_tol.is_finite()
            || price_abs_tol <= 0.0
        {
            return Err(invalid_input(
                "COS requires initial_terms in 2..=65536 and positive finite initial_l and price_abs_tol",
            ));
        }
        Ok(Self {
            initial_terms,
            initial_l,
            price_abs_tol,
        })
    }
}

/// Price a Black-Scholes European option by bounded Fourier inversion.
///
/// # Arguments
/// * `market` - Positive spot and strike, finite annual continuous rates, nonnegative decimal volatility and expiry in years, and payoff side.
/// * `config` - Initial search geometry and required absolute discounted premium tolerance.
pub fn bs_cos_price(market: &OptionMarketParams, config: &CosConfig) -> Result<f64> {
    market.validate()?;
    let variance = super::law::diffusion_variance(market.volatility, market.time_to_expiry)?;
    price(&market.contract(), config, &Law::Gaussian { variance })
}

/// Price a Merton jump-diffusion European option by bounded Fourier inversion.
///
/// The normalized log return includes both the Brownian Itô drift
/// `-sigma² T/2` and the Poisson compensator
/// `-lambda T expm1(mu_jump + sigma_jump²/2)`.
///
/// # Arguments
/// * `contract` - Spot and strike, annual continuous rates, expiry in years, and payoff side.
/// * `sigma` - Nonnegative annual decimal diffusion volatility.
/// * `mu_jump` - Finite mean of a single log jump.
/// * `sigma_jump` - Finite nonnegative standard deviation of a log jump.
/// * `lambda` - Expected jump arrivals per year, finite and nonnegative.
/// * `config` - Initial search geometry and required absolute discounted premium tolerance.
pub fn merton_jump_cos_price(
    contract: &OptionContractParams,
    sigma: f64,
    mu_jump: f64,
    sigma_jump: f64,
    lambda: f64,
    config: &CosConfig,
) -> Result<f64> {
    contract.validate()?;
    let law = Law::merton(
        contract.time_to_expiry,
        sigma,
        mu_jump,
        sigma_jump,
        lambda,
        contract.option_type == OptionType::Call,
    )?;
    price(contract, config, &law)
}

/// Price a variance-gamma European option by bounded Fourier inversion.
///
/// # Arguments
/// * `contract` - Spot and strike, annual continuous rates, expiry in years, and payoff side.
/// * `sigma` - Positive annual decimal volatility of subordinated Brownian motion.
/// * `theta` - Finite drift per unit of the gamma clock, subject to existence of the forward moment.
/// * `nu` - Finite positive variance rate of the gamma clock.
/// * `config` - Initial search geometry and required absolute discounted premium tolerance.
pub fn vg_cos_price(
    contract: &OptionContractParams,
    sigma: f64,
    theta: f64,
    nu: f64,
    config: &CosConfig,
) -> Result<f64> {
    contract.validate()?;
    let law = Law::vg(
        contract.time_to_expiry,
        sigma,
        theta,
        nu,
        contract.option_type == OptionType::Call,
    )?;
    price(contract, config, &law)
}

fn convergence(
    reason: &str,
    iterations: usize,
    last_x: f64,
    residual: f64,
) -> finstack_quant_core::Error {
    InputError::SolverConvergenceFailed {
        iterations,
        residual,
        last_x,
        reason: reason.into(),
    }
    .into()
}

// Upper bound exp(-x) by a dyadic value (ln 2 < 0.7), retaining a positive
// representable upper bound even when the exponential would underflow.
fn attenuation_bound(x: f64) -> f64 {
    if x.is_nan() || x <= 0.0 {
        return 1.0;
    }
    let exponent = (x / 0.7).next_down().floor().min(1074.0) as i32;
    if exponent > 1022 {
        f64::from_bits(1_u64 << (1074 - exponent))
    } else {
        2.0_f64.powi(-exponent)
    }
}

fn price(contract: &OptionContractParams, config: &CosConfig, law: &Law) -> Result<f64> {
    let t = contract.time_to_expiry;
    if t == 0.0 {
        return Ok(contract
            .option_type
            .intrinsic(contract.spot, contract.strike));
    }
    let call = contract.option_type == OptionType::Call;
    let log_strike_over_forward = -crate::closed_form::deterministic_log_moneyness(
        contract.spot,
        contract.strike,
        contract.rate,
        contract.dividend_yield,
        t,
    )
    .ok_or_else(|| numerical("COS payoff geometry is unresolved"))?;
    let (kink, base, rate) = if call {
        (
            -log_strike_over_forward,
            contract.spot,
            contract.dividend_yield,
        )
    } else {
        (log_strike_over_forward, contract.strike, contract.rate)
    };
    if !kink.is_finite() {
        return Err(numerical("COS payoff geometry is unrepresentable"));
    }
    let exact = law.deterministic() || law.constant_payoff(kink);
    if exact && kink <= 0.0 {
        return Ok(0.0);
    }
    let log_scale = (-rate).mul_add(t, base.ln());
    if !log_scale.is_finite() {
        return Err(numerical(
            "COS discounted payoff geometry is unrepresentable",
        ));
    }
    let scale = if rate == 0.0 { base } else { log_scale.exp() };
    let intrinsic = if kink > 0.0 { -(-kink).exp_m1() } else { 0.0 };
    if exact {
        return native_price(intrinsic, scale, log_scale);
    }
    let tau = if scale.is_normal() {
        config.price_abs_tol / scale
    } else {
        (config.price_abs_tol.ln() - log_scale).exp()
    }
    .next_down();
    if tau <= 0.0 {
        return Err(numerical("COS normalized tolerance is unrepresentable"));
    }
    let (center, variance, fourth) = law.cumulants()?;
    if ![center, variance, fourth].iter().all(|v| v.is_finite()) || variance <= 0.0 || fourth < 0.0
    {
        return Err(numerical("COS stochastic cumulants are unrepresentable"));
    }
    let mut probe = 1.0 / variance.sqrt();
    let mut admitted = None;
    for _ in 0..64 {
        admitted = law.centered_moment_bounds(probe)?;
        if admitted.is_some() {
            break;
        }
        probe *= 0.5;
    }
    let (log_plus, log_minus) =
        admitted.ok_or_else(|| numerical("COS could not admit a two-sided moment probe"))?;
    let mut half_width = config.initial_l * (variance + fourth.sqrt()).sqrt();
    let mut window_error = f64::INFINITY;
    let relative_kink = kink - center;
    let slack = 64.0 * f64::EPSILON;
    let mut window_accepted = false;
    for _ in 0..64 {
        let ph = probe * half_width;
        window_error = (attenuation_bound(ph - log_plus - slack * (ph + log_plus.abs() + 1.0))
            + attenuation_bound(ph - log_minus - slack * (ph + log_minus.abs() + 1.0)))
        .next_up();
        if relative_kink > -half_width && window_error <= tau / 4.0 {
            window_accepted = true;
            break;
        }
        half_width *= 2.0;
    }
    if !window_accepted {
        return Err(convergence(
            "COS omitted window mass exceeds tolerance",
            64,
            half_width,
            window_error,
        ));
    }
    let width = 2.0 * half_width;
    if !width.is_finite() || width <= 0.0 {
        return Err(numerical("COS window width is unresolved"));
    }
    let mut n = config.initial_terms;
    let series_error = loop {
        let attenuation = law.attenuation_lower((3.0 * n as f64 / width).next_down());
        let upper = attenuation_bound(attenuation - slack * (1.0 + attenuation.abs()));
        let error = ((4.0 * width * upper).next_up() / (9.0 * (n - 1) as f64)).next_up();
        if error <= tau / 4.0 {
            break error;
        }
        if n == MAX_TERMS {
            return Err(convergence(
                "COS omitted series exceeds tolerance",
                n,
                width,
                error,
            ));
        }
        n = (2 * n).min(MAX_TERMS);
    };
    let ell = (relative_kink + half_width).clamp(0.0, width);
    let gap = (half_width - relative_kink).min(0.0);
    let mut sum = NeumaierAccumulator::new();
    let mut mass = NeumaierAccumulator::new();
    let (remainder, scaled_remainder) = if ell < 1e-4 {
        let factor = ell * (0.5 + ell * (-1.0 / 6.0 + ell / 24.0));
        (ell * factor, (ell / width) * factor)
    } else {
        let value = ell + (-ell).exp_m1();
        (value, value / width)
    };
    let du = PI / width;
    if !du.is_finite() || !(du * n as f64).is_finite() {
        return Err(numerical("COS frequencies are unrepresentable"));
    }
    let neg_ell_expm1 = (-ell).exp_m1();
    let gap_exp = gap.exp();
    let two_over_width_gap = (2.0 / width) * gap_exp;
    let full_ell = ell >= width;
    let coeff_0 = (ell / width) * (-gap.exp_m1()) + gap_exp * scaled_remainder;

    // `u == 0` gives `(log_modulus, phase) = (0, 0)` for every law.
    sum.add(coeff_0)?;
    mass.add(coeff_0.abs())?;

    let ctx = CosSeriesCtx {
        n,
        du,
        ell,
        remainder,
        neg_ell_expm1,
        two_over_width_gap,
        full_ell,
    };

    match *law {
        Law::Gaussian { variance } => {
            eval_gaussian_cos_series(&ctx, variance, &mut sum, &mut mass)?;
        }
        Law::Merton {
            variance,
            intensity,
            mean,
            jump_var,
        } => {
            let half_dm = 0.5 * mean * du;
            let (s_m_step, c_m_step) = half_dm.sin_cos();
            let mut s_m = 0.0_f64;
            let mut c_m = 1.0_f64;
            let mut have_sc_m = false;
            eval_general_cos_series(&ctx, &mut sum, &mut mass, |i, u| {
                let d = mean * u;
                let a = -0.5 * jump_var * u * u;
                let exp_m1_a = a.exp_m1();
                let exp_a = 1.0 + exp_m1_a;
                let (sin_sq_half, sine_remainder) = if d.abs() < 1e-3 {
                    let d2 = d * d;
                    let s = (0.5 * d).sin();
                    (
                        s * s,
                        d * d2 * (-1.0 / 6.0 + d2 * (1.0 / 120.0 - d2 / 5040.0)),
                    )
                } else {
                    if !have_sc_m || (i & 31) == 0 {
                        (s_m, c_m) = (0.5 * d).sin_cos();
                        have_sc_m = true;
                    } else {
                        let ns = s_m * c_m_step + c_m * s_m_step;
                        let nc = c_m * c_m_step - s_m * s_m_step;
                        s_m = ns;
                        c_m = nc;
                    }
                    (s_m * s_m, 2.0 * s_m * c_m - d)
                };
                (
                    -0.5 * variance * u * u + intensity * (exp_m1_a - 2.0 * exp_a * sin_sq_half),
                    intensity * (exp_a * sine_remainder + d * exp_m1_a),
                )
            })?;
        }
        Law::VarianceGamma { shape, a, b, .. } => {
            eval_general_cos_series(&ctx, &mut sum, &mut mass, |_, u| {
                let x = b * u * u;
                let d = a * u;
                let y = d / (1.0 + x);
                let atan_remainder = if y.abs() < 1e-3 {
                    let y2 = y * y;
                    y * y2 * (-1.0 / 3.0 + y2 * (1.0 / 5.0 - y2 / 7.0))
                } else {
                    y.atan() - y
                };
                let log_term = if x.is_finite() && d.is_finite() && x < 1e100 && d.abs() < 1e100 {
                    0.5 * (x * (2.0 + x) + d * d).ln_1p()
                } else {
                    x.ln_1p() + 0.5 * (y * y).ln_1p()
                };
                (-shape * log_term, shape * (atan_remainder - y * x))
            })?;
        }
    }
    let value = sum.get_total()?;
    let error =
        ((window_error + series_error).next_up() + (slack * mass.get_total()?).next_up()).next_up();
    if !value.is_finite() || error > tau || error >= value || value < intrinsic || value > 1.0 {
        return Err(convergence(
            "unresolved COS premium or payoff bounds",
            n,
            width,
            error,
        ));
    }
    native_price(value, scale, log_scale)
}

struct CosSeriesCtx {
    n: usize,
    du: f64,
    ell: f64,
    remainder: f64,
    neg_ell_expm1: f64,
    two_over_width_gap: f64,
    full_ell: bool,
}

impl CosSeriesCtx {
    // Keep the half-angle recurrence in one place. The Gaussian series
    // skips every odd mode, so its step is twice the general one.
    #[inline]
    fn coefficients<const STEP: usize>(&self) -> impl Iterator<Item = (usize, f64, f64)> + '_ {
        let (s_step, c_step) = if self.full_ell {
            (0.0, 1.0)
        } else {
            (0.5 * STEP as f64 * self.du * self.ell).sin_cos()
        };
        let (mut s, mut c) = (0.0, 1.0);
        let mut have_angle = false;
        (STEP..self.n).step_by(STEP).map(move |i| {
            let u = i as f64 * self.du;
            let z = u * self.ell;
            let integral = if self.full_ell {
                self.neg_ell_expm1 + if i.is_multiple_of(2) { 0.0 } else { 2.0 }
            } else if z.abs() < 1e-4 {
                let s_tiny = (0.5 * z).sin();
                self.remainder - self.ell * z * z * (1.0 / 6.0 - z * z / 120.0)
                    + 2.0 * s_tiny * s_tiny
            } else {
                if !have_angle || (i / STEP).is_multiple_of(32) {
                    (s, c) = (0.5 * z).sin_cos();
                    have_angle = true;
                } else {
                    (s, c) = (s * c_step + c * s_step, c * c_step - s * s_step);
                }
                let sinc = (2.0 * s * c) / z;
                self.ell * sinc + self.neg_ell_expm1 + 2.0 * s * s
            };
            // For u = iπ/width, (2/width)/u ≤ 2/π. Divide out u before
            // squaring can overflow. Keep one division for ordinary modes.
            let coefficient = if u > f64::MAX.sqrt() {
                (self.two_over_width_gap / u) * integral / (u + u.recip())
            } else {
                self.two_over_width_gap * integral / (1.0 + u * u)
            };
            (i, u, coefficient)
        })
    }
}

#[inline]
fn eval_gaussian_cos_series(
    ctx: &CosSeriesCtx,
    variance: f64,
    sum: &mut NeumaierAccumulator,
    mass: &mut NeumaierAccumulator,
) -> Result<()> {
    for (i, u, coefficient) in ctx.coefficients::<2>() {
        let log_modulus = -0.5 * variance * u * u;
        if log_modulus.is_nan() || log_modulus > 0.0 {
            return Err(numerical("invalid centered COS characteristic function"));
        }
        let phase_component = if i.is_multiple_of(4) { 1.0 } else { -1.0 };
        let exp_lm = log_modulus.exp();
        let term = coefficient * exp_lm * phase_component;
        sum.add(term)?;
        mass.add(term.abs())?;
    }
    Ok(())
}

#[inline]
fn eval_general_cos_series<F>(
    ctx: &CosSeriesCtx,
    sum: &mut NeumaierAccumulator,
    mass: &mut NeumaierAccumulator,
    mut cf: F,
) -> Result<()>
where
    F: FnMut(usize, f64) -> (f64, f64),
{
    for (i, u, coefficient) in ctx.coefficients::<1>() {
        let (log_modulus, phase) = cf(i, u);
        if !phase.is_finite() || log_modulus.is_nan() || log_modulus > 0.0 {
            return Err(numerical("invalid centered COS characteristic function"));
        }
        let phase_component = match i & 3 {
            0 => phase.cos(),
            1 => -phase.sin(),
            2 => -phase.cos(),
            _ => phase.sin(),
        };
        let exp_lm = log_modulus.exp();
        let term = coefficient * exp_lm * phase_component;
        sum.add(term)?;
        // Include the phase contribution even close to a zero of the cosine.
        let radial = coefficient.abs() * exp_lm;
        mass.add(term.abs() + radial * phase.abs())?;
    }
    Ok(())
}

fn native_price(value: f64, scale: f64, log_scale: f64) -> Result<f64> {
    let premium = if scale.is_normal() {
        value * scale
    } else {
        (value.ln() + log_scale).exp()
    };
    if !premium.is_finite() || (value > 0.0 && premium == 0.0) {
        return Err(numerical(
            "COS native premium outside the representable range",
        ));
    }
    Ok(premium)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn market(strike: f64, t: f64) -> OptionContractParams {
        OptionContractParams {
            spot: 100.0,
            strike,
            time_to_expiry: t,
            rate: 0.0,
            dividend_yield: 0.0,
            option_type: OptionType::Call,
        }
    }

    #[test]
    fn high_frequencies_preserve_the_atm_limit_in_both_series() {
        let config = CosConfig::new(4096, 512.0, 1e-8).unwrap();
        // 2^520 spot and 2^-520 annual volatility. Integrating the
        // centered Gaussian at this scale gives the displayed binary64
        // premium. For active jumps condition on Poisson(1) counts (0–49),
        // using the same deviation for each independent jump.
        let scale = 3.432398830065305e+156;
        let sigma = 2.913414348125081e-157;
        let expected = 0.398_942_280_401_432_7;
        let active = 0.5476410899257097;
        for option_type in [OptionType::Call, OptionType::Put] {
            let contract = OptionContractParams {
                spot: scale,
                option_type,
                ..market(scale, 1.0)
            };
            let inputs = contract.with_volatility(sigma).unwrap();
            for (actual, reference) in [
                (bs_cos_price(&inputs, &config).unwrap(), expected),
                (
                    merton_jump_cos_price(&contract, sigma, 0.1, 0.2, 0.0, &config).unwrap(),
                    expected,
                ),
                (
                    merton_jump_cos_price(&contract, sigma, 0.0, 0.0, 1.0, &config).unwrap(),
                    expected,
                ),
                (
                    merton_jump_cos_price(&contract, sigma, 0.0, sigma, 1.0, &config).unwrap(),
                    active,
                ),
            ] {
                assert!((actual - reference).abs() < 1e-8, "{actual} vs {reference}");
            }
        }
    }

    #[test]
    fn reject_unresolved_subnormal_half_variance() {
        // Five subnormal units round to two when halved. Using that value
        // in the Gaussian exponent would silently shrink σ by sqrt(4/5).
        let sigma = 4.970239661431059e-162;
        let contract = OptionContractParams {
            spot: 2.0119754139020219e+161,
            ..market(2.0119754139020219e+161, 1.0)
        };
        let cfg = CosConfig::new(4096, 512.0, 1e-8).unwrap();
        assert!(bs_cos_price(&contract.with_volatility(sigma).unwrap(), &cfg).is_err());
        assert!(merton_jump_cos_price(&contract, sigma, 0.1, 0.2, 0.0, &cfg).is_err());
    }

    #[test]
    fn deterministic_zero_precedes_discount_scale_overflow() {
        let cfg = CosConfig::new(32, 10.0, 1e-8).unwrap();
        let contract = OptionContractParams {
            spot: 1.0,
            rate: -1001.0,
            dividend_yield: -1000.0,
            ..market(1.0, 1.0)
        };
        assert_eq!(
            bs_cos_price(&contract.with_volatility(0.0).unwrap(), &cfg).unwrap(),
            0.0
        );
        let put = OptionContractParams {
            option_type: OptionType::Put,
            ..contract
        };
        assert!(bs_cos_price(&put.with_volatility(0.0).unwrap(), &cfg).is_err());
    }

    #[test]
    fn deterministic_premium_can_fit_when_both_discounted_legs_overflow() {
        let cfg = CosConfig::new(32, 10.0, 1e-8).unwrap();
        let contract = OptionContractParams {
            spot: 1.0,
            rate: -710.0,
            dividend_yield: -710.0001,
            ..market(1.0, 1.0)
        };
        // 100-digit subtraction of the exponentials of the represented rates.
        let expected = 2.234_106_469_062_602e304;
        let actual = bs_cos_price(&contract.with_volatility(0.0).unwrap(), &cfg).unwrap();
        assert!((actual / expected - 1.0).abs() < 1e-13);
    }

    #[test]
    fn scalar_domain_and_control_validation() {
        let c = market(100.0, 1.0);
        let cfg = CosConfig::new(32, 10.0, 1e-8).unwrap();
        for bad in [f64::NAN, f64::INFINITY, -0.1] {
            assert!(merton_jump_cos_price(&c, bad, -0.05, 0.1, 1.0, &cfg).is_err());
            assert!(merton_jump_cos_price(&c, 0.2, -0.05, bad, 1.0, &cfg).is_err());
            assert!(merton_jump_cos_price(&c, 0.2, -0.05, 0.1, bad, &cfg).is_err());
            assert!(vg_cos_price(&c, bad, -0.1, 0.2, &cfg).is_err());
            assert!(vg_cos_price(&c, 0.2, -0.1, bad, &cfg).is_err());
            let bad_spot = OptionContractParams { spot: bad, ..c };
            assert!(vg_cos_price(&bad_spot, 0.2, -0.1, 0.2, &cfg).is_err());
        }
        assert!(vg_cos_price(&c, 0.2, 10.0, 0.2, &cfg).is_err());
        assert!(vg_cos_price(&c, 0.0, 0.0, 1.0, &cfg).is_err());
        assert!(merton_jump_cos_price(&c, 0.2, 1000.0, 0.1, 1.0, &cfg).is_err());
        for n in [0, 1, 65537] {
            assert!(CosConfig::new(n, 10.0, 1e-8).is_err());
        }
        assert!(CosConfig::new(64, 0.0, 1e-8).is_err());
        assert!(CosConfig::new(64, 10.0, 0.0).is_err());
        assert!(
            serde_json::from_str::<CosConfig>(
                r#"{"initial_terms":1,"initial_l":10,"price_abs_tol":1e-8}"#
            )
            .is_err()
        );
    }

    #[test]
    fn gaussian_and_inactive_jumps_match_closed_form_across_maturities() {
        let cfg = CosConfig::new(32, 10.0, 1e-8).unwrap();
        // Independent 100-digit Gaussian integration per unit of spot.
        // The configured COS absolute error budget is 1e-8 per premium.
        for (strike, t, vol, call, put) in [
            (80.0, 1.0, 0.2, 22.76412545378315, 0.8426120831647403),
            (
                100.0,
                0.0027397260273972603,
                0.01,
                0.025245677815426512,
                0.017027287833499133,
            ),
            (120.0, 30.0, 0.2, 34.06342849531986, 5.957884103728797),
        ] {
            for (side, expected) in [(OptionType::Call, call), (OptionType::Put, put)] {
                let contract = OptionContractParams {
                    rate: 0.05,
                    dividend_yield: 0.02,
                    option_type: side,
                    ..market(strike, t)
                };
                let inputs = contract.with_volatility(vol).unwrap();
                let actual = bs_cos_price(&inputs, &cfg).unwrap();
                assert!((actual - expected).abs() < 1e-8, "{actual} vs {expected}");
                let jump =
                    merton_jump_cos_price(&contract, vol, 1000.0, 1000.0, 0.0, &cfg).unwrap();
                assert!((jump - expected).abs() < 1e-8, "{jump} vs {expected}");
                assert_eq!(jump, actual);
            }
        }
    }

    #[test]
    fn one_sided_pure_jump_support_resolves_an_exact_inactive_call() {
        let cfg = CosConfig::new(32, 10.0, 1e-8).unwrap();
        // With only fixed negative log jumps the largest possible terminal
        // spot is 100 * exp(1 - exp(-0.2)), below the strike.
        let call = market(125.0, 1.0);
        assert_eq!(
            merton_jump_cos_price(&call, 0.0, -0.2, 0.0, 1.0, &cfg).unwrap(),
            0.0
        );
        let put = OptionContractParams {
            option_type: OptionType::Put,
            ..call
        };
        assert!(
            (merton_jump_cos_price(&put, 0.0, -0.2, 0.0, 1.0, &cfg).unwrap() - 25.0).abs() < 1e-12
        );
    }

    #[test]
    fn long_dated_compensated_jump_law_matches_conditional_black_mixture() {
        let cfg = CosConfig::new(32, 10.0, 1e-8).unwrap();
        // Poisson mixture of conditional QuantLib Black premiums through
        // count 199 at ten years and 299 for the longer maturities. Jump drift compensated under the pricing measure.
        for (t, expected_call, expected_put) in [
            (10.0, 67.46817140126578, 28.121237372529084),
            (20.0, 85.01210419297868, 21.8000483101229),
            (30.0, 92.73707049635892, 15.050086511202664),
        ] {
            let c = OptionContractParams {
                rate: 0.05,
                ..market(100.0, t)
            };
            let call = merton_jump_cos_price(&c, 0.2, -0.3, 0.2, 2.0, &cfg).unwrap();
            let put = merton_jump_cos_price(
                &OptionContractParams {
                    option_type: OptionType::Put,
                    ..c
                },
                0.2,
                -0.3,
                0.2,
                2.0,
                &cfg,
            )
            .unwrap();
            assert!((call - expected_call).abs() < 1e-8);
            assert!((put - expected_put).abs() < 1e-8);
        }
    }

    #[test]
    fn atomic_merton_exhausts_the_spectral_budget() {
        // MODELS-ANALYTIC-10. The cash window qualifies at L=20. Its
        // no-diffusion envelope leaves a tail above 1e-4 at the term cap.
        let cfg = CosConfig::new(32, 20.0, 1e-8).unwrap();
        let c = OptionContractParams {
            spot: 1.0,
            option_type: OptionType::Put,
            ..market(1.0, 1.0)
        };
        let result = merton_jump_cos_price(&c, 0.0, -1.0, 0.0, 0.04, &cfg);
        assert!(matches!(
            result,
            Err(finstack_quant_core::Error::Input(InputError::SolverConvergenceFailed {
                iterations: MAX_TERMS, reason, residual, ..
            })) if reason.contains("series") && residual > 1e-4
        ));
    }

    #[test]
    fn short_dated_merton_refuses_unresolved_window() {
        let config = CosConfig::new(128, 10.0, 1e-8).unwrap();
        for k in [101.0, 102.0] {
            let price = merton_jump_cos_price(
                &market(k, 0.002_739_726_027_397_260_3),
                0.1,
                -0.2,
                0.2,
                1.0,
                &config,
            );
            assert!(matches!(
                price,
                Err(finstack_quant_core::Error::Input(
                    InputError::SolverConvergenceFailed { .. }
                ))
            ));
        }
    }

    #[test]
    fn variance_gamma_expiry_checks_the_original_martingale_sign() {
        let config = CosConfig::new(32, 10.0, 1e-8).unwrap();
        let input = market(99.0, 0.0);
        assert_eq!(
            vg_cos_price(&input, 1.0, 0.5_f64.next_down(), 1.0, &config).unwrap(),
            1.0
        );
        assert!(vg_cos_price(&input, 1.0, 0.5, 1.0, &config).is_err());
    }

    #[test]
    fn short_dated_vg_refuses_unresolved_spectrum() {
        // The one-day near-atomic law has a conditional-gamma reference near
        // 0.06920741. Even 65,536 terms cannot qualify the requested tolerance.
        let config = CosConfig::new(128, 10.0, 1e-8).unwrap();
        let value = vg_cos_price(
            &market(100.0, 0.002_739_726_027_397_260_3),
            0.12,
            -0.14,
            0.2,
            &config,
        );
        assert!(
            matches!(value,Err(finstack_quant_core::Error::Input(InputError::SolverConvergenceFailed{iterations:MAX_TERMS,reason,..})) if reason.contains("series"))
        );
    }

    #[test]
    fn direct_prices_agree_with_independent_merton_and_vg_references() {
        let config = CosConfig::new(32, 10.0, 1e-8).unwrap();
        // Discounted units for S=100, K=110 and T=1. Condition on
        // Poisson(0.4) counts and price each shifted lognormal with
        // QuantLib blackFormula. The first 200 terms exhaust the mass
        // to binary64 precision. Use the configured 1e-8 COS budget.
        for (side, expected) in [
            (OptionType::Call, 6.612743286008),
            (OptionType::Put, 14.356768601427),
        ] {
            let contract = OptionContractParams {
                rate: 0.03,
                dividend_yield: 0.01,
                option_type: side,
                ..market(110.0, 1.0)
            };
            let price = merton_jump_cos_price(&contract, 0.2, -0.1, 0.25, 0.4, &config).unwrap();
            assert!((price - expected).abs() < 1e-8);
        }
        for side in [OptionType::Call, OptionType::Put] {
            let contract = OptionContractParams {
                spot: 1.0,
                option_type: side,
                ..market(1.0, 4.0)
            };
            let price = vg_cos_price(&contract, 0.5, -0.125, 4.0, &config).unwrap();
            // With T=nu=4 the gamma clock has shape one. The log spot
            // is asymmetric Laplace with exponential rates 2 on the
            // positive side and 1 on the negative side. Integrating either
            // unit-strike payoff gives one third in spot units.
            assert!((price - 0.333_333_333_333_333_3).abs() < 1e-8);
        }
    }
}
