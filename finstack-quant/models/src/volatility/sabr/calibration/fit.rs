//! Vega-weighted residual preparation and quote-fit diagnostics for SABR calibration.

use super::super::expansion::PreparedSabrStrike;
use super::super::expansion::scaled_ln_1p;
use super::super::parameters::SabrParameters;
use super::calibrator::{SabrCalibrationRequest, SabrFitControls, SabrFitMode};
use crate::volatility::{VolatilityConvention, same_number};
use finstack_quant_core::math::elementary::{exp, hypot};
use finstack_quant_core::math::scaled::{ScaledFloat as Scale, scaled_float_sum};
use finstack_quant_core::math::solver_multi::LevenbergMarquardtSolver;
use finstack_quant_core::{Error, Result};

/// Return the residual multipliers, each the square root of a normalized
/// market vega weight divided by the corresponding volatility quote.
pub(super) fn normalized_quote_weights(
    forward: f64,
    strikes: &[f64],
    market_vols: &[f64],
    time_to_expiry: f64,
    template: &SabrParameters,
    quote_type: VolatilityConvention,
) -> Result<Vec<Scale>> {
    if strikes.len() != market_vols.len()
        || strikes.is_empty()
        || market_vols.iter().any(|v| !v.is_finite() || *v <= 0.0)
    {
        return Err(Error::Validation(
            "SABR requires aligned, finite positive volatility quotes".to_owned(),
        ));
    }
    template.check_convention(quote_type)?;
    let normal = quote_type == VolatilityConvention::Normal;
    let mut distances = Vec::with_capacity(strikes.len());
    for (&strike, &vol) in strikes.iter().zip(market_vols) {
        let levels = template.checked_levels(forward, strike, time_to_expiry, normal)?;
        let delta = Scale::new(forward).add_scaled(Scale::new(-strike));
        let width = Scale::new(vol).mul_scaled(Scale::new(time_to_expiry.sqrt()));
        let d = if normal {
            delta.div_scaled(width)
        } else {
            let (x, y) =
                levels.ok_or_else(|| Error::Internal("missing Black coordinates".into()))?;
            let ell = scaled_ln_1p(delta.abs().div_scaled(Scale::new(x.min(y))))?;
            let log = if forward < strike {
                ell.neg_scaled()
            } else {
                ell
            };
            scaled_float_sum([log.div_scaled(width), width.mul_scaled(Scale::new(0.5))])?
        };
        distances.push(d.abs());
    }
    let nearest = distances
        .iter()
        .copied()
        .min_by(|a, b| a.add_scaled(b.neg_scaled()).significand().total_cmp(&0.0))
        .ok_or_else(|| Error::Validation("empty SABR quote set".into()))?;
    let weights: Vec<_> = distances
        .into_iter()
        .map(|d| {
            let gap = d
                .add_scaled(nearest.neg_scaled())
                .mul_scaled(d.add_scaled(nearest))
                .mul_scaled(Scale::new(0.5));
            if gap.exponent() > 5 {
                Ok(1e-8)
            } else {
                Ok(exp(-gap.to_f64()?).max(1e-8))
            }
        })
        .collect::<Result<_>>()?;
    let total = scaled_float_sum(weights.iter().copied().map(Scale::new))?.checked_value()?;
    let factors = weights
        .iter()
        .zip(market_vols)
        .map(|(&weight, &vol)| Scale::new((weight / total).sqrt()).div_scaled(Scale::new(vol)))
        .collect();
    Ok(factors)
}

use finstack_quant_core::math::solver::BrentSolver;
use std::cell::Cell;

pub(super) struct PreparedSabrFit<'a> {
    pub request: &'a SabrCalibrationRequest,
    pub controls: SabrFitControls,
    pub order: Vec<usize>,
    pub prepared: Vec<PreparedSabrStrike>,
    pub weights: Vec<Scale>,
    pub atm: PreparedSabrStrike,
    pub reference: f64,
    pub template: SabrParameters,
    pub solver: LevenbergMarquardtSolver,
    pub pin_solves: Cell<usize>,
    pub atm_evaluations: Cell<usize>,
    pub candidate_reprices: Cell<usize>,
    pin_cache: Cell<Option<(f64, f64, f64)>>,
}

impl<'a> PreparedSabrFit<'a> {
    pub(super) fn new(r: &'a SabrCalibrationRequest, c: SabrFitControls) -> Result<Self> {
        if r.strikes.len() < 3
            || r.strikes.len() != r.market_vols.len()
            || !r.strikes.iter().all(|x| x.is_finite())
        {
            return Err(Error::Validation(
                "SABR requires at least three aligned finite strike/vol quotes".into(),
            ));
        }
        let template = SabrParameters::new(1., r.beta, 0., 0., r.shift)?;
        let mut order: Vec<_> = (0..r.strikes.len()).collect();
        order.sort_by(|&i, &j| r.strikes[i].total_cmp(&r.strikes[j]));
        let strikes: Vec<_> = order.iter().map(|&i| r.strikes[i]).collect();
        let vols: Vec<_> = order.iter().map(|&i| r.market_vols[i]).collect();
        if strikes.windows(2).any(|pair| pair[0] >= pair[1]) {
            return Err(Error::Validation(
                "SABR optimizer strikes must be distinct".into(),
            ));
        }
        for &(k, q) in &r.companion_quotes {
            if !(q > 0. && q.is_finite() && strikes.contains(&k)) {
                return Err(Error::Validation(
                    "SABR companions require an optimizer strike and positive finite quote".into(),
                ));
            }
        }
        let weights = normalized_quote_weights(
            r.forward,
            &strikes,
            &vols,
            r.time_to_expiry,
            &template,
            r.convention,
        )?;
        let prepared = strikes
            .iter()
            .map(|&k| {
                PreparedSabrStrike::new(&template, r.forward, k, r.time_to_expiry, r.convention)
            })
            .collect::<Result<_>>()?;
        let atm = PreparedSabrStrike::new(
            &template,
            r.forward,
            r.forward,
            r.time_to_expiry,
            r.convention,
        )?;
        let distance = |k: f64| Scale::new(k).add_scaled(Scale::new(-r.forward)).abs();
        let nearest = (0..strikes.len())
            .min_by(|&i, &j| {
                distance(strikes[i])
                    .add_scaled(distance(strikes[j]).neg_scaled())
                    .significand()
                    .total_cmp(&0.)
            })
            .ok_or_else(|| Error::Validation("empty SABR smile".into()))?;
        let reference = match r.mode {
            SabrFitMode::Free => atm.leading_alpha(vols[nearest])?,
            SabrFitMode::Pinned { .. } if same_number(strikes[nearest], r.forward) => vols[nearest],
            SabrFitMode::Pinned { .. } => {
                return Err(Error::Validation(
                    "SABR pin requires an exact observed ATM strike".into(),
                ));
            }
        };
        Ok(Self {
            request: r,
            controls: c,
            order,
            prepared,
            weights,
            atm,
            reference,
            template,
            solver: LevenbergMarquardtSolver::new(
                c.residual_tolerance,
                c.step_tolerance,
                c.max_iterations,
            )?,
            pin_solves: Cell::new(0),
            atm_evaluations: Cell::new(0),
            candidate_reprices: Cell::new(0),
            pin_cache: Cell::new(None),
        })
    }

    pub(super) fn pin(&self, nu: f64, rho: f64) -> Result<f64> {
        let SabrFitMode::Pinned {
            alpha_bracket: [lo, hi],
            alpha_tolerance,
            max_updates,
            quote_tolerance,
        } = self.request.mode
        else {
            return Err(Error::Internal("unexpected free alpha pin".into()));
        };
        if let Some((n, r, a)) = self.pin_cache.get()
            && same_number(n, nu)
            && same_number(r, rho)
        {
            return Ok(a);
        }
        self.pin_solves.set(self.pin_solves.get() + 1);
        let error = |a: f64| {
            self.atm_evaluations.set(self.atm_evaluations.get() + 1);
            let p = self.template.with_fit_coordinates(a, nu, rho)?;
            self.atm.evaluate(&p).map(|v| v - self.reference)
        };
        let left = error(lo)?;
        let right = error(hi)?;
        if left > 0. || right < 0. {
            return Err(Error::Validation(
                "SABR ATM target outside pin bracket".into(),
            ));
        }
        self.atm.check_pin_branch(lo, hi, nu, rho)?;
        let a = BrentSolver::new(alpha_tolerance, max_updates)?.solve_in_bracket(
            |a| {
                if same_number(a, lo) {
                    Ok(left)
                } else if same_number(a, hi) {
                    Ok(right)
                } else {
                    error(a)
                }
            },
            lo,
            hi,
        )?;
        if error(a)?.abs() > quote_tolerance {
            return Err(Error::Validation(
                "SABR alpha solve exceeds native ATM tolerance".into(),
            ));
        }
        self.pin_cache.set(Some((nu, rho, a)));
        Ok(a)
    }

    pub(super) fn candidate(&self, p: &SabrParameters) -> Result<(Vec<f64>, f64, f64)> {
        let r = self.request;
        let mut errors = vec![0.; self.order.len()];
        let mut max = 0.0_f64;
        let mut norm = 0.0_f64;
        for (j, &i) in self.order.iter().enumerate() {
            self.candidate_reprices
                .set(self.candidate_reprices.get() + 1);
            let e = p.implied_vol(r.forward, r.strikes[i], r.time_to_expiry, r.convention)?
                - r.market_vols[i];
            errors[i] = e;
            max = max.max(e.abs());
            if let SabrFitMode::Pinned {
                quote_tolerance, ..
            } = r.mode
                && same_number(r.strikes[i], r.forward)
                && e.abs() > quote_tolerance
            {
                return Err(Error::Validation(
                    "SABR candidate violates observed ATM pin".into(),
                ));
            }
            norm = hypot(
                norm,
                self.weights[j].mul_scaled(Scale::new(e)).checked_value()?,
            );
        }
        for &(k, v) in &r.companion_quotes {
            self.candidate_reprices
                .set(self.candidate_reprices.get() + 1);
            let e = p.implied_vol(r.forward, k, r.time_to_expiry, r.convention)? - v;
            max = max.max(e.abs());
        }
        if max > r.max_abs_quote_error || !norm.is_finite() {
            return Err(Error::Validation(format!(
                "SABR maximum native error {max}, cap {}, weighted norm {norm}",
                r.max_abs_quote_error
            )));
        }
        Ok((errors, max, norm))
    }
}
