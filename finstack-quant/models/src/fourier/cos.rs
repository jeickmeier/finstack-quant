//! Checked scalar Fourier-cosine pricing with separate spectral and window error budgets.
//! Calls use the bounded reflected payoff in the share measure, puts in the cash measure.

use super::{invalid_input, law::Law, numerical};
use crate::types::{OptionContractParams, OptionMarketParams, OptionType};
use finstack_quant_core::math::summation::NeumaierAccumulator;
use finstack_quant_core::{InputError, Result};
use std::f64::consts::PI;

const MAX_TERMS: usize = 65_536;

/// Starting search resolution and required absolute error per underlying unit.
#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(try_from = "CosControls")]
#[cfg_attr(feature = "json-schema", schemars(!try_from, deny_unknown_fields))]
pub struct CosConfig {
    /// Initial number of cosine terms, from 2 through 65,536.
    #[cfg_attr(feature = "json-schema", schemars(range(min = 2, max = 65536)))]
    initial_terms: usize,
    /// Positive initial multiplier on the cumulant width.
    #[cfg_attr(feature = "json-schema", schemars(extend("exclusiveMinimum"=0.0)))]
    initial_l: f64,
    /// Positive absolute tolerance in discounted premium units per underlying.
    #[cfg_attr(feature = "json-schema", schemars(extend("exclusiveMinimum"=0.0)))]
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
    market.validate_allow_zero_vol()?;
    let variance = (market.volatility * market.time_to_expiry.sqrt()).powi(2);
    if variance == 0.0 && market.volatility > 0.0 && market.time_to_expiry > 0.0 {
        return Err(numerical("positive Gaussian variance is unrepresentable"));
    }
    price(&market.contract(), config, &Law::Gaussian { variance })
}

/// Price a Merton jump-diffusion European option by bounded Fourier inversion.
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
    let relative = (contract.strike - contract.spot) / contract.spot;
    let log_ratio = if relative.abs() < 0.5 {
        relative.ln_1p()
    } else {
        contract.strike.ln() - contract.spot.ln()
    };
    let log_strike_over_forward = log_ratio - (contract.rate - contract.dividend_yield) * t;
    let (kink, base, rate) = if call {
        (
            -log_strike_over_forward,
            contract.spot,
            contract.dividend_yield,
        )
    } else {
        (log_strike_over_forward, contract.strike, contract.rate)
    };
    let scale = if rate == 0.0 {
        base
    } else {
        (base.ln() - rate * t).exp()
    };
    let intrinsic = if kink > 0.0 { -(-kink).exp_m1() } else { 0.0 };
    if !scale.is_finite() || scale <= 0.0 || !kink.is_finite() {
        return Err(numerical(
            "COS discounted payoff geometry is unrepresentable",
        ));
    }
    if law.deterministic() || law.constant_payoff(kink) {
        return native_price(intrinsic, scale);
    }
    let tau = (config.price_abs_tol / scale).next_down();
    let (center, variance, fourth) = law.cumulants();
    if ![center, variance, fourth].iter().all(|v| v.is_finite()) || variance <= 0.0 || fourth < 0.0
    {
        return Err(numerical("COS stochastic cumulants are unrepresentable"));
    }
    let mut probe = 1.0 / variance.sqrt();
    let mut admitted = false;
    for _ in 0..64 {
        if law.moment_domain(probe) {
            admitted = true;
            break;
        }
        probe *= 0.5;
    }
    if !admitted {
        return Err(numerical("COS could not admit a two-sided moment probe"));
    }
    let log_plus = law.centered_log_moment(probe);
    let log_minus = law.centered_log_moment(-probe);
    if !log_plus.is_finite() || !log_minus.is_finite() {
        return Err(numerical("COS centered log moment is unrepresentable"));
    }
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
        let attenuation = -law.log_envelope((3.0 * n as f64 / width).next_down());
        let upper = attenuation_bound(attenuation - slack * (1.0 + attenuation.abs()));
        let error = (4.0 * width * upper / (9.0 * (n - 1) as f64)).next_up();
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
    let remainder = if ell < 1e-4 {
        ell * ell * (0.5 + ell * (-1.0 / 6.0 + ell / 24.0))
    } else {
        ell + (-ell).exp_m1()
    };
    for i in 0..n {
        let u = i as f64 * PI / width;
        let coefficient = if i == 0 {
            (ell * (-gap.exp_m1()) + gap.exp() * remainder) / width
        } else {
            let z = u * ell;
            let (sinc, one_minus_cos) = if ell >= width {
                (0.0, if i % 2 == 0 { 0.0 } else { 2.0 })
            } else if z.abs() < 1e-4 {
                (
                    1.0 - z * z * (1.0 / 6.0 - z * z / 120.0),
                    2.0 * (0.5 * z).sin().powi(2),
                )
            } else {
                (z.sin() / z, 2.0 * (0.5 * z).sin().powi(2))
            };
            let integral = if z.abs() < 1e-4 {
                remainder - ell * z * z * (1.0 / 6.0 - z * z / 120.0) + one_minus_cos
            } else {
                ell * sinc + (-ell).exp_m1() + one_minus_cos
            };
            (2.0 / width) * gap.exp() * integral / (1.0 + u * u)
        };
        let (log_modulus, phase) = law.centered_transform(u);
        if !phase.is_finite() || log_modulus.is_nan() || log_modulus > 0.0 {
            return Err(numerical("invalid centered COS characteristic function"));
        }
        let phase_component = match i % 4 {
            0 => phase.cos(),
            1 => -phase.sin(),
            2 => -phase.cos(),
            _ => phase.sin(),
        };
        let term = coefficient * log_modulus.exp() * phase_component;
        sum.add(term)?;
        // Include the phase contribution even close to a zero of the cosine.
        let radial = coefficient.abs() * log_modulus.exp();
        mass.add(term.abs() + radial * phase.abs())?;
    }
    let value = sum.get_total()?;
    let error = window_error + series_error + slack * mass.get_total()?;
    if !value.is_finite() || error > tau || error >= value || value < intrinsic || value > 1.0 {
        return Err(convergence(
            "unresolved COS premium or payoff bounds",
            n,
            width,
            error,
        ));
    }
    native_price(value, scale)
}

fn native_price(value: f64, scale: f64) -> Result<f64> {
    let premium = value * scale;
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
        for side in [OptionType::Call, OptionType::Put] {
            for (strike, t, vol) in [
                (80.0, 1.0, 0.2),
                (100.0, 1.0 / 365.0, 0.01),
                (120.0, 30.0, 0.2),
            ] {
                let contract = OptionContractParams {
                    rate: 0.05,
                    dividend_yield: 0.02,
                    option_type: side,
                    ..market(strike, t)
                };
                let inputs = contract.with_volatility(vol).unwrap();
                let expected = crate::closed_form::bs_price(&inputs).unwrap();
                let actual = bs_cos_price(&inputs, &cfg).unwrap();
                assert!((actual - expected).abs() < 1e-8, "{actual} vs {expected}");
                assert_eq!(
                    merton_jump_cos_price(&contract, vol, 1000.0, 1000.0, 0.0, &cfg).unwrap(),
                    actual
                );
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
    fn long_dated_compensated_jump_law_preserves_parity() {
        let cfg = CosConfig::new(32, 10.0, 1e-8).unwrap();
        for t in [10.0, 20.0, 30.0] {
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
            assert!((call - put - 100.0 * (1.0 - (-0.05 * t).exp())).abs() < 2e-8);
        }
    }

    #[test]
    fn short_dated_merton_refuses_unresolved_window() {
        let config = CosConfig::new(128, 10.0, 1e-8).unwrap();
        for k in [101.0, 102.0] {
            let price =
                merton_jump_cos_price(&market(k, 1.0 / 365.0), 0.1, -0.2, 0.2, 1.0, &config);
            assert!(matches!(
                price,
                Err(finstack_quant_core::Error::Input(
                    InputError::SolverConvergenceFailed { .. }
                ))
            ));
        }
    }

    #[test]
    fn short_dated_vg_refuses_unresolved_spectrum() {
        // The one-day near-atomic law has a conditional-gamma reference near
        // 0.06920741. Even 65,536 terms cannot qualify the requested tolerance.
        let config = CosConfig::new(128, 10.0, 1e-8).unwrap();
        let value = vg_cos_price(&market(100.0, 1.0 / 365.0), 0.12, -0.14, 0.2, &config);
        assert!(
            matches!(value,Err(finstack_quant_core::Error::Input(InputError::SolverConvergenceFailed{iterations:MAX_TERMS,reason,..})) if reason.contains("series"))
        );
    }

    #[test]
    fn direct_prices_agree_with_independent_merton_and_vg_references() {
        let config = CosConfig::new(32, 10.0, 1e-8).unwrap();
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
            assert!((price - 1.0 / 3.0).abs() < 1e-8);
        }
    }
}
