//! Independent deterministic starts and transformed analytic Jacobian.
use super::super::{expansion::PreparedSabrStrike, parameters::SabrParameters};
use super::calibrator::{SabrCalibrationOutcome, SabrFitControls, SabrFitMode};
use super::fit::PreparedSabrFit;
use finstack_quant_core::math::{
    elementary::hypot,
    scaled::{ScaledFloat as Scale, scaled_float_sum},
    special_functions::logistic,
};
use finstack_quant_core::{Error, Result};
use std::cell::Cell;

fn starts() -> [f64; 3] {
    // sinh(log(3)) = 4/3. After the inverse map the two nonzero
    // starts have logistic fractions 1/4 and 3/4 respectively.
    [-4.0 / 3.0, 0., 4.0 / 3.0]
}
fn physical(x: f64, [lo, hi]: [f64; 2]) -> Result<f64> {
    let width = hi - lo;
    let v = if x <= 0. {
        width.mul_add(logistic(x)?, lo)
    } else {
        (-width).mul_add(logistic(-x)?, hi)
    };
    if !(lo.is_finite() && hi.is_finite() && lo < v && v < hi) {
        return Err(Error::Validation(format!(
            "SABR logistic coordinate {x} outside open interval ({lo}, {hi})"
        )));
    }
    Ok(v)
}

pub(super) fn axis(bounds: [f64; 2]) -> Result<[f64; 3]> {
    let [a, b, c] = starts();
    Ok([
        physical(libm::asinh(a), bounds)?,
        physical(libm::asinh(b), bounds)?,
        physical(libm::asinh(c), bounds)?,
    ])
}

pub(super) fn restore(fit: &PreparedSabrFit<'_>, x: &[f64]) -> Result<SabrParameters> {
    // Precondition both unbounded logits by optimizing their hyperbolic
    // sines. Large QR steps then grow the logits logarithmically, preserving
    // nearby finite open-interval values without accepting rounded endpoints.
    let n = libm::asinh(x[x.len() - 2]);
    let h = libm::asinh(x[x.len() - 1]);
    if x.len() == 3 {
        return free_parameters(&fit.template, fit.reference, fit.controls, &[x[0], n, h]);
    }
    let nu = physical(n, fit.controls.nu_bounds)?;
    let rho = physical(h, fit.controls.rho_bounds)?;
    fit.template
        .with_fit_coordinates(fit.pin(nu, rho)?, nu, rho)
}
pub(super) fn free_parameters(
    template: &SabrParameters,
    seed: f64,
    c: SabrFitControls,
    x: &[f64],
) -> Result<SabrParameters> {
    let nu = physical(x[1], c.nu_bounds)?;
    let rho = physical(x[2], c.rho_bounds)?;
    let alpha = Scale::new(seed)
        .mul_scaled(super::super::expansion::scaled_exp(x[0])?)
        .checked_value()?;
    template.with_fit_coordinates(alpha, nu, rho)
}

fn derivative(v: f64, [lo, hi]: [f64; 2]) -> Scale {
    Scale::new(v - lo)
        .mul_scaled(Scale::new(hi - v))
        .div_scaled(Scale::new(hi - lo))
}

pub(super) fn compute_sabr_jacobian(
    strikes: &[PreparedSabrStrike],
    weights: &[Scale],
    p: &SabrParameters,
    c: SabrFitControls,
    pin: Option<&PreparedSabrStrike>,
    out: &mut [f64],
) -> Result<()> {
    let chain = [
        Scale::new(p.alpha()),
        derivative(p.nu(), c.nu_bounds),
        derivative(p.rho(), c.rho_bounds),
    ];
    let atm = pin.map(|k| k.gradient(p)).transpose()?;
    let offset = usize::from(atm.is_some());
    for (i, (k, &weight)) in strikes.iter().zip(weights).enumerate() {
        let g = k.gradient(p)?;
        for j in offset..3 {
            let partial = if let Some(a) = atm {
                if a[0] <= 0. {
                    return Err(Error::Internal("nonpositive ATM alpha partial".into()));
                }
                scaled_float_sum([
                    Scale::new(g[j]),
                    Scale::new(-g[0])
                        .mul_scaled(Scale::new(a[j]))
                        .div_scaled(Scale::new(a[0])),
                ])?
            } else {
                Scale::new(g[j])
            };
            out[i * (3 - offset) + j - offset] = partial
                .mul_scaled(chain[j])
                .mul_scaled(weight)
                .checked_value()?;
        }
    }
    Ok(())
}

pub(super) fn fit_starts(fit: &PreparedSabrFit<'_>) -> Result<SabrCalibrationOutcome> {
    let r = fit.request;
    let pinned = matches!(r.mode, SabrFitMode::Pinned { .. });
    let residuals = Cell::new(0);
    let jacobians = Cell::new(0);
    let mut total = Some(0);
    let mut best: Option<SabrCalibrationOutcome> = None;
    let mut rejected = Vec::new();
    for (i, n) in starts().into_iter().enumerate() {
        for (j, h) in starts().into_iter().enumerate() {
            let index = 3 * i + j;
            let initial = [0., n, h];
            let x0 = &initial[usize::from(pinned)..];
            let initial = match restore(fit, x0) {
                Ok(p) => p,
                Err(e) => {
                    rejected.push(format!("{index} initial parameters: {e}"));
                    continue;
                }
            };
            let result = fit.solver.solve_least_squares_with_jacobian(
                |x, out| {
                    residuals.set(residuals.get() + 1);
                    let p = restore(fit, x)?;
                    for (k, &row) in fit.order.iter().enumerate() {
                        let error = fit.prepared[k].evaluate(&p)? - r.market_vols[row];
                        out[k] = fit.weights[k]
                            .mul_scaled(Scale::new(error))
                            .checked_value()?;
                    }
                    Ok(())
                },
                |x, out| {
                    jacobians.set(jacobians.get() + 1);
                    let p = restore(fit, x)?;
                    compute_sabr_jacobian(
                        &fit.prepared,
                        &fit.weights,
                        &p,
                        fit.controls,
                        pinned.then_some(&fit.atm),
                        out,
                    )?;
                    // Chain the two logit columns through d asinh(u)/du.
                    // The free log-alpha column, when present, is unchanged.
                    let n = x.len();
                    let d_nu = hypot(x[n - 2], 1.0);
                    let d_rho = hypot(x[n - 1], 1.0);
                    for row in out.chunks_exact_mut(n) {
                        row[n - 2] = Scale::new(row[n - 2])
                            .div_scaled(Scale::new(d_nu))
                            .checked_value()?;
                        row[n - 1] = Scale::new(row[n - 1])
                            .div_scaled(Scale::new(d_rho))
                            .checked_value()?;
                    }
                    Ok(())
                },
                x0,
                fit.prepared.len(),
            );
            let solution = match result {
                Ok(s) => s,
                Err(e) => {
                    total = None;
                    rejected.push(format!("{index} solver: {e}"));
                    continue;
                }
            };
            let stats = solution.stats;
            total = total.map(|x| x + stats.iterations);
            let parameters = match restore(fit, &solution.params) {
                Ok(p) => p,
                Err(e) => {
                    rejected.push(format!("{index} physical candidate: {e}"));
                    continue;
                }
            };
            let (quote_errors, max_abs_quote_error, weighted_norm) =
                match fit.candidate(&parameters) {
                    Ok(s) => s,
                    Err(e) => {
                        rejected.push(format!(
                            "{index} candidate {:?} after {} steps: {e}",
                            stats.termination_reason, stats.iterations
                        ));
                        continue;
                    }
                };
            if best
                .as_ref()
                .is_none_or(|b| weighted_norm < b.weighted_norm)
            {
                best = Some(SabrCalibrationOutcome {
                    request: r.clone(),
                    controls: fit.controls,
                    parameters,
                    total_iterations: total,
                    winning_iterations: stats.iterations,
                    accepted_steps: stats.accepted_steps,
                    termination: format!("{:?}", stats.termination_reason),
                    winning_index: index,
                    winning_start: [initial.alpha(), initial.nu(), initial.rho()],
                    residual_evaluations: 0,
                    jacobian_evaluations: 0,
                    pin_solves: 0,
                    atm_evaluations: 0,
                    candidate_reprices: 0,
                    quote_errors,
                    max_abs_quote_error,
                    weighted_norm,
                    rejections: Vec::new(),
                });
            }
        }
    }
    let mut best = best.ok_or_else(|| Error::Calibration {
        message: format!(
            "no deterministic SABR start fits every quote within native cap {}: {}",
            r.max_abs_quote_error,
            rejected.join("; ")
        ),
        category: "sabr_multi_start".into(),
    })?;
    best.total_iterations = total;
    best.residual_evaluations = residuals.get();
    best.jacobian_evaluations = jacobians.get();
    best.pin_solves = fit.pin_solves.get();
    best.atm_evaluations = fit.atm_evaluations.get();
    best.candidate_reprices = fit.candidate_reprices.get();
    best.rejections = rejected;
    Ok(best)
}
