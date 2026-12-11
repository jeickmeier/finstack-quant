use super::HestonFourierSettings;
use super::fourier_prices::validate_heston_inputs;
use super::params::HESTON_TAIL_DIAGNOSTIC_THRESHOLD;
use crate::monte_carlo::process::heston::HestonProcessParams;
use crate::volatility::heston::{HestonCfStatus, heston_pj_characteristic_function};
use finstack_quant_core::math::integration::gauss_legendre_grid;
use finstack_quant_core::{Error, Result};
use num_complex::Complex;
use std::f64::consts::PI;

#[cfg(test)]
#[path = "../../../tests/performance/heston_probabilities.rs"]
mod performance_tests;

/// Fraction of the upper integration range whose absolute integrand mass is
/// used to estimate the truncated Gil-Pelaez tail.
const HESTON_TAIL_WINDOW_FRACTION: f64 = 0.1;

/// Cached Heston Fourier data for pricing multiple strikes with shared parameters.
///
/// The characteristic function portion of the Gil-Pelaez integrand is independent
/// of strike, so it can be precomputed once on the composite Gauss-Legendre grid
/// and reused across a strike strip.
#[derive(Debug, Clone)]
pub(crate) struct HestonStripPricer {
    spot: f64,
    time: f64,
    params: HestonProcessParams,
    /// Composite quadrature grid as `(phi, weight)` pairs.
    grid: Vec<(f64, f64)>,
    /// Start of the tail window `u_max * (1 - HESTON_TAIL_WINDOW_FRACTION)`,
    /// precomputed from `grid` so `probability` does not rescan it per call.
    tail_window_start: f64,
    /// Largest CF magnitude in the final tenth of the integration interval.
    tail_cf_magnitude: f64,
    /// Cached `psi_1(phi) / (i * phi)` values on the grid.
    psi1_over_iphi: Vec<Complex<f64>>,
    /// Cached `psi_2(phi) / (i * phi)` values on the grid.
    psi2_over_iphi: Vec<Complex<f64>>,
    /// `true` when too many grid nodes had a non-finite or overflow-zeroed
    /// characteristic function, making the cached integral unreliable.
    pub(super) integrand_corrupted: bool,
}

/// No overflow-corrupted characteristic-function node is acceptable. Legitimate
/// tail underflow remains valid and does not count toward this threshold.
const HESTON_STRIP_MAX_CORRUPT_FRACTION: f64 = 0.0;

impl HestonStripPricer {
    /// Build a strip pricer with characteristic-function values cached on the
    /// composite Gauss-Legendre integration grid.
    ///
    /// Returns `None` for invalid inputs, non-positive maturity, or a grid
    /// exceeding the node budget. Prices reject unresolved tails and corrupt nodes.
    ///
    /// # Arguments
    ///
    /// * `spot` - Positive finite underlying price in quote units.
    /// * `time` - Positive finite remaining maturity in years.
    /// * `params` - Finite rates and valid canonical Heston variance parameters.
    /// * `settings` - Validated integration extent, quadrature order, and panel count.
    #[must_use]
    pub(crate) fn new(
        spot: f64,
        time: f64,
        params: &HestonProcessParams,
        settings: &HestonFourierSettings,
    ) -> Option<Self> {
        validate_heston_inputs(spot, time, params).ok()?;
        settings.validate().ok()?;
        if time <= 0.0 {
            return None;
        }
        let grid =
            gauss_legendre_grid(0.0, settings.u_max, settings.gl_order, settings.panels).ok()?;
        let log_spot = spot.ln();
        let mut psi1_over_iphi = Vec::with_capacity(grid.len());
        let mut psi2_over_iphi = Vec::with_capacity(grid.len());

        // Count interior nodes (φ away from the singularity) and how many of
        // them returned an **overflow**-corrupted characteristic function.
        // Legitimate underflow (well-formed inputs, |ψ| → 0 in the decayed
        // tail) contributes exactly zero to the integral and must not count
        // toward corruption — long-dated / high-κθ surfaces underflow over
        // much of the grid without any loss of pricing accuracy.
        let mut interior_nodes = 0_usize;
        let mut corrupted_nodes = 0_usize;
        let mut ok_nodes = 0_usize;
        let mut tail_cf_mag_sq = 0.0_f64;
        let mut tail_cf_mag_overflow = 0.0_f64;
        let tail_window_start = settings.u_max * (1.0 - HESTON_TAIL_WINDOW_FRACTION);

        for (phi, _) in &grid {
            interior_nodes += 1;
            let (psi1, status1) = heston_pj_characteristic_function(
                1,
                *phi,
                log_spot,
                params.r,
                params.q,
                time,
                &params.model,
            );
            let (psi2, status2) = heston_pj_characteristic_function(
                2,
                *phi,
                log_spot,
                params.r,
                params.q,
                time,
                &params.model,
            );

            if status1 == HestonCfStatus::Overflow || status2 == HestonCfStatus::Overflow {
                corrupted_nodes += 1;
            }
            if status1 == HestonCfStatus::Ok && status2 == HestonCfStatus::Ok {
                ok_nodes += 1;
            }

            if *phi >= tail_window_start {
                if psi1.re.abs().max(psi1.im.abs()) < 1e150
                    && psi2.re.abs().max(psi2.im.abs()) < 1e150
                {
                    tail_cf_mag_sq = tail_cf_mag_sq.max(psi1.norm_sqr()).max(psi2.norm_sqr());
                } else {
                    tail_cf_mag_overflow = tail_cf_mag_overflow.max(psi1.norm()).max(psi2.norm());
                }
            }
            psi1_over_iphi.push(Complex::new(psi1.im / *phi, -psi1.re / *phi));
            psi2_over_iphi.push(Complex::new(psi2.im / *phi, -psi2.re / *phi));
        }
        let tail_cf_magnitude = tail_cf_mag_sq.sqrt().max(tail_cf_mag_overflow);

        // Corrupted when too many nodes overflowed, or when *no* node carried
        // information at all (every interior node zeroed): the Gil-Pelaez
        // integral then degenerates to the 0.5 baseline and the resulting
        // price is plausible-but-wrong. Partial underflow (decayed tail) is
        // legitimate and does not count.
        let integrand_corrupted = interior_nodes == 0
            || ((corrupted_nodes as f64) / (interior_nodes as f64)
                > HESTON_STRIP_MAX_CORRUPT_FRACTION
                || ok_nodes == 0);

        Some(Self {
            spot,
            time,
            params: *params,
            grid,
            tail_window_start,
            tail_cf_magnitude,
            psi1_over_iphi,
            psi2_over_iphi,
            integrand_corrupted,
        })
    }

    /// Evaluate one Gil-Pelaez probability on the cached grid.
    ///
    /// Returns `(clamped_probability, raw_probability, tail_estimate)`. The raw
    /// (pre-clamp) probability and the truncated-tail estimate let the caller
    /// detect `u_max` truncation error that the `[0, 1]` clamp would otherwise
    /// hide (audit item 4). The tail estimate is the absolute integrand mass in
    /// the last [`HESTON_TAIL_WINDOW_FRACTION`] of the integration range,
    /// divided by π.
    fn probability(&self, log_strike: f64, cached_values: &[Complex<f64>]) -> (f64, f64, f64) {
        let i = Complex::new(0.0, 1.0);
        let mut integral = 0.0;
        let mut tail_abs_mass = 0.0;

        // `u_max` (largest grid abscissa) and the tail-window start were
        // precomputed at construction.
        let tail_window_start = self.tail_window_start;

        for ((phi, weight), cached) in self.grid.iter().zip(cached_values.iter()) {
            if cached.re == 0.0 && cached.im == 0.0 && (*phi * log_strike).is_finite() {
                continue;
            }
            let exp_term = (-i * *phi * log_strike).exp();
            let value = (exp_term * *cached).re;
            if !value.is_finite() {
                return (f64::NAN, f64::NAN, f64::INFINITY);
            }
            integral += *weight * value;
            if *phi >= tail_window_start {
                tail_abs_mass += weight.abs() * value.abs();
            }
        }

        let raw = 0.5 + integral / PI;
        (raw.clamp(0.0, 1.0), raw, tail_abs_mass / PI)
    }

    /// Price a single European call using the cached strip pricer.
    ///
    /// Returns a structured convergence error when characteristic-function
    /// corruption, an unresolved tail, or invalid bounds make the result unreliable.
    ///
    /// # Arguments
    ///
    /// * `strike` - Positive finite exercise price in the same quote units as spot.
    pub(crate) fn price_call(&self, strike: f64) -> Result<f64> {
        if !strike.is_finite() || strike <= 0.0 {
            return Err(Error::Validation(
                "Heston strike must be finite and positive".to_string(),
            ));
        }
        if self.integrand_corrupted {
            return Err(Error::Calibration {
                category: "heston_fourier".to_string(),
                message: format!(
                    "Heston strip integration is corrupted for spot={}, strike={}, time={}",
                    self.spot, strike, self.time
                ),
            });
        }

        let log_strike = strike.ln();
        let (p1, raw_p1, tail_p1) = self.probability(log_strike, &self.psi1_over_iphi);
        let (p2, raw_p2, tail_p2) = self.probability(log_strike, &self.psi2_over_iphi);

        let discounted_spot = self.spot * (-self.params.q * self.time).exp();
        let discounted_strike = strike * (-self.params.r * self.time).exp();
        let price_tolerance = HESTON_TAIL_DIAGNOSTIC_THRESHOLD * discounted_spot;
        let tail_price = discounted_spot * tail_p1 + discounted_strike * tail_p2;
        let probability_excursion =
            discounted_spot * (raw_p1 - p1).abs() + discounted_strike * (raw_p2 - p2).abs();
        // The CF magnitude catches unresolved short-time tails even when
        // cancellation makes the final-window probability integral tiny.
        if self.tail_cf_magnitude > 1e-8
            || tail_price > price_tolerance
            || probability_excursion > price_tolerance
            || !tail_price.is_finite()
        {
            return Err(Error::Calibration {
                category: "heston_fourier".to_string(),
                message: format!(
                    "Heston integration tail is unresolved: price-tail estimate={tail_price}, CF magnitude={}",
                    self.tail_cf_magnitude
                ),
            });
        }

        let call_price = discounted_spot * p1 - discounted_strike * p2;

        let lower_bound = (discounted_spot - discounted_strike).max(0.0);
        if !call_price.is_finite()
            || call_price < lower_bound - price_tolerance
            || call_price > discounted_spot + price_tolerance
        {
            return Err(Error::Calibration {
                category: "heston_fourier".to_string(),
                message: format!(
                    "Heston strip integration produced a non-finite price for \
                     spot={}, strike={}, time={}",
                    self.spot, strike, self.time
                ),
            });
        }

        Ok(call_price.clamp(lower_bound, discounted_spot))
    }

    /// Price a strip of European calls using the cached strip pricer.
    ///
    /// # Arguments
    ///
    /// * `strikes` - Positive finite exercise prices in spot units and result order.
    pub(crate) fn price_calls(&self, strikes: &[f64]) -> Result<Vec<f64>> {
        strikes
            .iter()
            .map(|&strike| self.price_call(strike))
            .collect()
    }
}

#[cfg(test)]
#[derive(Debug, Clone, Copy)]
pub(super) struct HestonPjDiagnostics {
    pub(super) probability: f64,
    pub(super) raw_probability: f64,
    pub(super) tail_estimate: f64,
    pub(super) corrupted: bool,
}

#[cfg(test)]
pub(super) fn heston_pj_with_diagnostics(
    j: u8,
    spot: f64,
    strike: f64,
    time: f64,
    params: &HestonProcessParams,
    settings: &HestonFourierSettings,
) -> HestonPjDiagnostics {
    let Ok(grid) = gauss_legendre_grid(0.0, settings.u_max, settings.gl_order, settings.panels)
    else {
        return HestonPjDiagnostics {
            probability: f64::NAN,
            raw_probability: f64::NAN,
            tail_estimate: f64::INFINITY,
            corrupted: true,
        };
    };

    heston_pj_on_grid(j, spot, strike, time, params, settings, &grid)
}

#[cfg(test)]
pub(super) fn heston_pj_on_grid(
    j: u8,
    spot: f64,
    strike: f64,
    time: f64,
    params: &HestonProcessParams,
    settings: &HestonFourierSettings,
    grid: &[(f64, f64)],
) -> HestonPjDiagnostics {
    let log_spot = spot.ln();
    let log_strike = strike.ln();
    let i = Complex::new(0.0, 1.0);
    let tail_window_start = settings.u_max * (1.0 - HESTON_TAIL_WINDOW_FRACTION);

    let mut integral = 0.0;
    let mut tail_abs_mass = 0.0;
    let mut interior_nodes = 0_usize;
    let mut corrupted_nodes = 0_usize;
    let mut ok_nodes = 0_usize;

    for (phi, weight) in grid {
        interior_nodes += 1;

        let (psi, status) = heston_pj_characteristic_function(
            j,
            *phi,
            log_spot,
            params.r,
            params.q,
            time,
            &params.model,
        );
        if status == HestonCfStatus::Overflow {
            corrupted_nodes += 1;
        }
        if status == HestonCfStatus::Ok {
            ok_nodes += 1;
        }

        let exp_term = (-i * *phi * log_strike).exp();
        let value = (exp_term * psi / (i * *phi)).re;
        if value.is_finite() {
            integral += *weight * value;
            if *phi >= tail_window_start {
                tail_abs_mass += weight.abs() * value.abs();
            }
        }
    }

    let corrupted = interior_nodes > 0
        && ((corrupted_nodes as f64) / (interior_nodes as f64) > HESTON_STRIP_MAX_CORRUPT_FRACTION
            || ok_nodes == 0);

    let raw_probability = 0.5 + integral / PI;
    HestonPjDiagnostics {
        probability: raw_probability.clamp(0.0, 1.0),
        raw_probability,
        tail_estimate: tail_abs_mass / PI,
        corrupted,
    }
}
