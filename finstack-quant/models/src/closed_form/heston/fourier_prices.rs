use super::HestonFourierSettings;
#[cfg(test)]
use super::HestonStripPricer;
use super::params::HESTON_TAIL_DIAGNOSTIC_THRESHOLD;
use super::params::HESTON_TAIL_LOG_TARGET;
#[cfg(test)]
use crate::closed_form::bs_price_unchecked;
use crate::monte_carlo::process::heston::HestonProcessParams;
use crate::types::{OptionContractParams, OptionMarketParams, OptionType};
use crate::volatility::heston::{HestonCfStatus, HestonParams, heston_pj_characteristic_function};
use finstack_quant_core::math::integration::gauss_legendre_grid;
use finstack_quant_core::{Error, Result};
use num_complex::Complex;
use std::f64::consts::PI;

fn resolve_heston_settings(
    time: f64,
    params: &HestonProcessParams,
    settings: Option<&HestonFourierSettings>,
) -> HestonFourierSettings {
    if let Some(settings) = settings {
        return *settings;
    }
    let variance_scale = if params.model.v0 == 0.0 {
        params.model.deterministic_avg_variance(time)
    } else {
        params.model.v0.min(params.model.theta)
    };
    let mut settings = HestonFourierSettings::for_maturity(time, variance_scale);
    // Include the large-frequency Heston exponential tail alongside the
    // Gaussian short-time bound. Neither bound alone covers both regimes.
    let c_inf = (1.0 - params.model.rho * params.model.rho).sqrt()
        * (params.model.v0 + params.model.kappa * params.model.theta * time)
        / params.model.vol_of_vol;
    settings.u_max = settings.u_max.max(HESTON_TAIL_LOG_TARGET / c_inf);
    settings.panels = settings.u_max.ceil() as usize;
    settings
}

struct SingleStrikeGridInputs {
    spot: f64,
    strike: f64,
    log_spot: f64,
    log_strike: f64,
    discounted_spot: f64,
    discounted_strike: f64,
    time: f64,
}

fn price_single_strike_grid(
    inputs: &SingleStrikeGridInputs,
    params: &HestonProcessParams,
    settings: &HestonFourierSettings,
) -> Option<Result<f64>> {
    let grid = gauss_legendre_grid(0.0, settings.u_max, settings.gl_order, settings.panels).ok()?;
    if grid.is_empty() {
        return Some(Err(Error::Calibration {
            category: "heston_fourier".to_string(),
            message: format!(
                "Heston strip integration is corrupted for spot={}, strike={}, time={}",
                inputs.spot, inputs.strike, inputs.time
            ),
        }));
    }

    let tail_window_start = settings.u_max * (1.0 - 0.1);
    let mut corrupted_nodes = 0_usize;
    let mut ok_nodes = 0_usize;
    let mut tail_cf_mag_sq = 0.0_f64;
    let mut tail_cf_mag_overflow = 0.0_f64;

    let i = Complex::new(0.0, 1.0);
    let mut integral1 = 0.0;
    let mut tail_abs_mass1 = 0.0;
    let mut p1_bad = false;
    let mut integral2 = 0.0;
    let mut tail_abs_mass2 = 0.0;
    let mut p2_bad = false;

    for &(phi, weight) in &grid {
        let (psi1, status1) = heston_pj_characteristic_function(
            1,
            phi,
            inputs.log_spot,
            params.r,
            params.q,
            inputs.time,
            &params.model,
        );
        let (psi2, status2) = heston_pj_characteristic_function(
            2,
            phi,
            inputs.log_spot,
            params.r,
            params.q,
            inputs.time,
            &params.model,
        );

        if status1 == HestonCfStatus::Overflow || status2 == HestonCfStatus::Overflow {
            corrupted_nodes += 1;
        }
        if status1 == HestonCfStatus::Ok && status2 == HestonCfStatus::Ok {
            ok_nodes += 1;
        }
        if phi >= tail_window_start {
            if psi1.re.abs().max(psi1.im.abs()) < 1e150 && psi2.re.abs().max(psi2.im.abs()) < 1e150
            {
                tail_cf_mag_sq = tail_cf_mag_sq.max(psi1.norm_sqr()).max(psi2.norm_sqr());
            } else {
                tail_cf_mag_overflow = tail_cf_mag_overflow.max(psi1.norm()).max(psi2.norm());
            }
        }

        let c1 = Complex::new(psi1.im / phi, -psi1.re / phi);
        let c2 = Complex::new(psi2.im / phi, -psi2.re / phi);

        let z1_zero = c1.re == 0.0 && c1.im == 0.0;
        let z2_zero = c2.re == 0.0 && c2.im == 0.0;
        let finite_phase = (phi * inputs.log_strike).is_finite();
        if z1_zero && z2_zero && finite_phase {
            continue;
        }

        let exp_term = (-i * phi * inputs.log_strike).exp();
        if !p1_bad && !(z1_zero && finite_phase) {
            let value1 = (exp_term * c1).re;
            if !value1.is_finite() {
                p1_bad = true;
            } else {
                integral1 += weight * value1;
                if phi >= tail_window_start {
                    tail_abs_mass1 += weight.abs() * value1.abs();
                }
            }
        }
        if !p2_bad && !(z2_zero && finite_phase) {
            let value2 = (exp_term * c2).re;
            if !value2.is_finite() {
                p2_bad = true;
            } else {
                integral2 += weight * value2;
                if phi >= tail_window_start {
                    tail_abs_mass2 += weight.abs() * value2.abs();
                }
            }
        }
    }

    if corrupted_nodes > 0 || ok_nodes == 0 {
        return Some(Err(Error::Calibration {
            category: "heston_fourier".to_string(),
            message: format!(
                "Heston strip integration is corrupted for spot={}, strike={}, time={}",
                inputs.spot, inputs.strike, inputs.time
            ),
        }));
    }

    let (p1, raw_p1, tail_p1) = if p1_bad {
        (f64::NAN, f64::NAN, f64::INFINITY)
    } else {
        let raw = 0.5 + integral1 / PI;
        (raw.clamp(0.0, 1.0), raw, tail_abs_mass1 / PI)
    };
    let (p2, raw_p2, tail_p2) = if p2_bad {
        (f64::NAN, f64::NAN, f64::INFINITY)
    } else {
        let raw = 0.5 + integral2 / PI;
        (raw.clamp(0.0, 1.0), raw, tail_abs_mass2 / PI)
    };

    let tail_cf_magnitude = tail_cf_mag_sq.sqrt().max(tail_cf_mag_overflow);
    let price_tolerance = HESTON_TAIL_DIAGNOSTIC_THRESHOLD * inputs.discounted_spot;
    let tail_price = inputs.discounted_spot * tail_p1 + inputs.discounted_strike * tail_p2;
    let probability_excursion = inputs.discounted_spot * (raw_p1 - p1).abs()
        + inputs.discounted_strike * (raw_p2 - p2).abs();
    if tail_cf_magnitude > 1e-8
        || tail_price > price_tolerance
        || probability_excursion > price_tolerance
        || !tail_price.is_finite()
    {
        return Some(Err(Error::Calibration {
            category: "heston_fourier".to_string(),
            message: format!(
                "Heston integration tail is unresolved: price-tail estimate={tail_price}, CF magnitude={tail_cf_magnitude}"
            ),
        }));
    }

    let call_price = inputs.discounted_spot * p1 - inputs.discounted_strike * p2;
    let lower_bound = (inputs.discounted_spot - inputs.discounted_strike).max(0.0);
    if !call_price.is_finite()
        || call_price < lower_bound - price_tolerance
        || call_price > inputs.discounted_spot + price_tolerance
    {
        return Some(Err(Error::Calibration {
            category: "heston_fourier".to_string(),
            message: format!(
                "Heston strip integration produced a non-finite price for \
                 spot={}, strike={}, time={}",
                inputs.spot, inputs.strike, inputs.time
            ),
        }));
    }

    Some(Ok(call_price.clamp(lower_bound, inputs.discounted_spot)))
}

pub(super) fn call_strike(
    spot: f64,
    strike: f64,
    time: f64,
    params: &HestonProcessParams,
    settings: Option<&HestonFourierSettings>,
) -> Result<f64> {
    validate_heston_inputs(spot, time, params)?;
    if !strike.is_finite() || strike <= 0.0 {
        return Err(Error::Validation(
            "Heston strikes must be finite and positive".to_string(),
        ));
    }
    if let Some(settings) = settings {
        settings.validate()?;
    }
    if time <= 0.0 {
        return Ok((spot - strike).max(0.0));
    }
    if params.model.vol_of_vol == 0.0 {
        let volatility = params.model.deterministic_avg_variance(time).sqrt();
        return crate::closed_form::bs_price(&OptionMarketParams {
            spot,
            strike,
            rate: params.r,
            dividend_yield: params.q,
            volatility,
            time_to_expiry: time,
            option_type: OptionType::Call,
        });
    }

    let mut grid = resolve_heston_settings(time, params, settings);
    grid.validate()?;
    let inputs = SingleStrikeGridInputs {
        spot,
        strike,
        log_spot: spot.ln(),
        log_strike: strike.ln(),
        discounted_spot: spot * (-params.q * time).exp(),
        discounted_strike: strike * (-params.r * time).exp(),
        time,
    };
    let mut previous: Option<f64> = None;
    for _ in 0..6 {
        if let Some(Ok(price)) = price_single_strike_grid(&inputs, params, &grid) {
            if let Some(old) = previous
                && (price - old).abs() <= 1e-9 * inputs.discounted_spot
            {
                return Ok(price);
            }
            previous = Some(price);
        } else {
            previous = None;
        }
        grid.u_max *= 2.0;
        let Some(panels) = grid.panels.checked_mul(4) else {
            break;
        };
        grid.panels = panels;
        if grid.validate().is_err() {
            break;
        }
    }
    Err(Error::Calibration {
        category: "heston_fourier".to_string(),
        message: format!(
            "Heston Fourier integration did not converge within the quadrature work budget for spot={spot}, time={time}"
        ),
    })
}

/// Validate the common market and model boundary before any limiting branch.
pub(super) fn validate_heston_inputs(
    spot: f64,
    time: f64,
    params: &HestonProcessParams,
) -> Result<()> {
    params.model.validate()?;
    if !spot.is_finite() || spot <= 0.0 {
        return Err(Error::Validation(
            "Heston spot must be finite and positive".into(),
        ));
    }
    for (name, value) in [("time", time), ("r", params.r), ("q", params.q)] {
        if !value.is_finite() {
            return Err(Error::Validation(format!("Heston {name} must be finite")));
        }
    }
    if time > 0.0
        && [(-params.r * time).exp(), spot * (-params.q * time).exp()]
            .iter()
            .any(|value| !value.is_finite() || *value <= 0.0)
    {
        return Err(Error::Validation(
            "Heston discounting must be finite and positive".to_string(),
        ));
    }
    Ok(())
}

/// Price a strip of European call options under the Heston model using shared
/// characteristic-function precomputation.
///
/// # Arguments
///
/// * `spot` - Current underlying spot price in the option quote currency.
/// * `strikes` - Exercise prices in result order, each in the same units as
///   `spot`; the returned vector has the same length and order.
/// * `time` - Common remaining time to expiry in years.
/// * `params` - Validated Heston rate, carry, variance, mean-reversion,
///   volatility-of-variance, and correlation parameters.
/// * `settings` - Optional Fourier integration settings applied consistently
///   to the whole strike strip. `None` uses
///   [`HestonFourierSettings::for_maturity`].
#[cfg(test)]
pub(crate) fn heston_call_prices_fourier(
    spot: f64,
    strikes: &[f64],
    time: f64,
    params: &HestonProcessParams,
    settings: Option<&HestonFourierSettings>,
) -> Result<Vec<f64>> {
    validate_heston_inputs(spot, time, params)?;
    for strike in strikes {
        if !strike.is_finite() || *strike <= 0.0 {
            return Err(Error::Validation(
                "Heston strikes must be finite and positive".to_string(),
            ));
        }
    }
    if let Some(settings) = settings {
        settings.validate()?;
    }
    if time <= 0.0 {
        return Ok(strikes
            .iter()
            .map(|&strike| (spot - strike).max(0.0))
            .collect());
    }
    if strikes.is_empty() {
        return Ok(Vec::new());
    }

    if params.model.vol_of_vol == 0.0 {
        let volatility = params.model.deterministic_avg_variance(time).sqrt();
        return strikes
            .iter()
            .map(|&strike| {
                crate::closed_form::bs_price(&crate::types::OptionMarketParams {
                    spot,
                    strike,
                    rate: params.r,
                    dividend_yield: params.q,
                    volatility,
                    time_to_expiry: time,
                    option_type: OptionType::Call,
                })
            })
            .collect();
    }

    let mut grid = resolve_heston_settings(time, params, settings);
    grid.validate()?;
    let scale = spot * (-params.q * time).exp();
    let mut previous: Option<Vec<f64>> = None;
    // Require two resolved grids to agree. Widening the interval and halving
    // panel width checks both truncation and quadrature resolution.
    for _ in 0..6 {
        if let Some(pricer) = HestonStripPricer::new(spot, time, params, &grid) {
            if let Ok(prices) = pricer.price_calls(strikes) {
                if let Some(previous) = &previous
                    && prices
                        .iter()
                        .zip(previous)
                        .all(|(price, old)| (price - old).abs() <= 1e-9 * scale)
                {
                    return Ok(prices);
                }
                previous = Some(prices);
            } else {
                previous = None;
            }
        }
        grid.u_max *= 2.0;
        let Some(panels) = grid.panels.checked_mul(4) else {
            break;
        };
        grid.panels = panels;
        if grid.validate().is_err() {
            break;
        }
    }
    Err(Error::Calibration {
        category: "heston_fourier".to_string(),
        message: format!(
            "Heston Fourier integration did not converge within the quadrature work budget for spot={spot}, time={time}"
        ),
    })
}

/// Price a European put option under the Heston model using Fourier inversion.
///
/// # Arguments
///
/// * `spot` - Current underlying spot price in the option quote currency.
/// * `strike` - Exercise price in the same units as `spot`.
/// * `time` - Remaining time to maturity in years.
/// * `params` - Validated Heston rate, carry, variance, mean-reversion,
///   volatility-of-variance, and correlation parameters.
/// * `settings` - Optional Fourier integration settings. `None` uses
///   [`HestonFourierSettings::for_maturity`].
///
/// # Returns
///
/// Put option price
///
/// # Formula
///
/// Uses put-call parity: P = C - S*exp(-qT) + K*exp(-rT)
pub(crate) fn heston_put_price_fourier(
    spot: f64,
    strike: f64,
    time: f64,
    params: &HestonProcessParams,
    settings: Option<&HestonFourierSettings>,
) -> Result<f64> {
    let call_price = call_strike(spot, strike, time, params, settings)?;
    let forward = spot * (-params.q * time.max(0.0)).exp();
    let discount_k = strike * (-params.r * time.max(0.0)).exp();
    let put_price = call_price - forward + discount_k;
    if !put_price.is_finite() {
        return Err(Error::Calibration {
            category: "heston_fourier".to_string(),
            message: format!(
                "Heston put-call parity produced a non-finite price for spot={spot}, \
                 strike={strike}, time={time}"
            ),
        });
    }
    Ok(put_price.max(0.0))
}

/// Price a European option under the Heston model using Fourier inversion.
/// # Arguments
///
/// * `contract` - Spot and strike in quote currency, annual continuous
///   rate and carry, nonnegative expiry in years, and the payoff direction.
/// * `heston` - Instantaneous opening variance and canonical annual variance
///   dynamics, including the spot/variance correlation in `(-1, 1)`.
/// * `settings` - Optional Fourier integration limits and quadrature
///   settings. Omitted settings are chosen from maturity and variance.
///
/// # Errors
///
/// Returns a validation error for invalid inputs or unrepresentable
/// discounting. Returns a calibration error when integration or put-call
/// parity cannot produce a finite resolved price.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_models::closed_form::heston_price;
/// use finstack_quant_models::types::{OptionContractParams, OptionType};
/// use finstack_quant_models::volatility::heston::HestonParams;
///
/// let contract = OptionContractParams {
///     spot: 100.0, strike: 100.0, rate: 0.05, dividend_yield: 0.02,
///     time_to_expiry: 1.0, option_type: OptionType::Call,
/// };
/// let model = HestonParams::new(0.04, 2.0, 0.04, 0.3, -0.7)?;
/// let price = heston_price(&contract, &model, None)?;
/// assert!(price > 5.0 && price < 15.0);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn heston_price(
    contract: &OptionContractParams,
    heston: &HestonParams,
    settings: Option<&HestonFourierSettings>,
) -> Result<f64> {
    contract.validate()?;
    let OptionContractParams {
        spot,
        strike,
        rate,
        dividend_yield,
        time_to_expiry,
        option_type,
    } = *contract;
    heston.validate()?;
    let dynamics = HestonProcessParams {
        r: rate,
        q: dividend_yield,
        model: *heston,
    };
    match option_type {
        OptionType::Call => call_strike(spot, strike, time_to_expiry, &dynamics, settings),
        OptionType::Put => {
            heston_put_price_fourier(spot, strike, time_to_expiry, &dynamics, settings)
        }
    }
}

/// Price one European call under the Heston model using Fourier inversion.
///
/// # Arguments
///
/// * `contract` - Call payoff, positive spot and strike in quote units, annual
///   continuous carry rates and nonnegative time to expiry in years.
/// * `heston` - Validated annual Heston variance dynamics and spot/variance correlation.
/// * `settings` - Optional integration settings. Omit to use the maturity-based defaults.
///
/// # Errors
/// Rejects non-call contracts, invalid input domains, or unresolved integration.
pub fn heston_call_price_fourier(
    contract: &OptionContractParams,
    heston: &HestonParams,
    settings: Option<&HestonFourierSettings>,
) -> Result<f64> {
    if contract.option_type != OptionType::Call {
        return Err(Error::Validation(
            "Heston call pricing requires a call payoff".into(),
        ));
    }
    heston_price(contract, heston, settings)
}

/// Black-Scholes reference for deterministic-variance regression tests.
#[cfg(test)]
pub(super) fn black_scholes_call(
    spot: f64,
    strike: f64,
    time: f64,
    r: f64,
    q: f64,
    vol: f64,
) -> f64 {
    bs_price_unchecked(spot, strike, r, q, vol, time, OptionType::Call)
}
