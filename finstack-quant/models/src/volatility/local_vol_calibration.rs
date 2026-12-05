//! Tenor-by-tenor fit of normalized calls to the original Black premiums.

use crate::closed_form::black_call;
use crate::pde::{BoundaryCondition, Grid1D, PdeProblem1D, Solver1D};
use crate::volatility::source::linear_clamped;
use finstack_quant_core::market_data::surfaces::VolSurface;
use finstack_quant_core::math::solver_multi::LevenbergMarquardtSolver;
use finstack_quant_core::{Error, Result};

/// Coefficients of the forward Dupire equation for C/(DF*F) on x=log(K/F).
/// In these coordinates it is C_t = sigma² (C_xx-C_x)/2. The PDE solver
/// marches down its own clock; elapsed calibration time runs the other way.
struct Bucket<'a> {
    grid: &'a Grid1D,
    initial: &'a [f64],
    strikes: &'a [f64],
    vols: &'a [f64],
    dt: f64,
    log_forward_start: f64,
    log_forward_end: f64,
}

impl PdeProblem1D for Bucket<'_> {
    fn diffusion(&self, x: f64, remaining: f64) -> f64 {
        let w = remaining / self.dt;
        let strike = (x + w * self.log_forward_start + (1.0 - w) * self.log_forward_end).exp();
        0.5 * linear_clamped(self.strikes, self.vols, strike).powi(2)
    }

    fn convection(&self, x: f64, remaining: f64) -> f64 {
        -self.diffusion(x, remaining)
    }

    fn reaction(&self, _: f64, _: f64) -> f64 {
        0.0
    }

    fn terminal_condition(&self, x: f64) -> f64 {
        self.grid.interpolate(self.initial, x)
    }

    fn lower_boundary(&self, _: f64) -> BoundaryCondition {
        BoundaryCondition::Dirichlet(-self.grid.points()[0].exp_m1())
    }

    fn upper_boundary(&self, _: f64) -> BoundaryCondition {
        BoundaryCondition::Dirichlet(0.0)
    }

    fn is_time_homogeneous(&self) -> bool {
        self.log_forward_start.to_bits() == self.log_forward_end.to_bits()
    }
}

struct Mesh {
    grid: Grid1D,
    solver: Solver1D,
    calls: Vec<f64>,
}

impl Mesh {
    fn new(half_width: f64, refinement: usize) -> Result<Self> {
        let grid = Grid1D::uniform(-half_width, half_width, 320 * refinement + 1)?;
        let calls = grid
            .points()
            .iter()
            .map(|x| (-x.exp_m1()).max(0.0))
            .collect();
        let solver = Solver1D::builder()
            .grid(grid.clone())
            .rannacher(2, 40 * refinement)
            .build()?;
        Ok(Self {
            grid,
            solver,
            calls,
        })
    }

    fn advance(&self, slice: &Slice<'_>, vols: &[f64]) -> Result<Vec<f64>> {
        let bucket = Bucket {
            grid: &self.grid,
            initial: &self.calls,
            strikes: slice.strikes,
            vols,
            dt: slice.dt,
            log_forward_start: slice.start_forward.ln(),
            log_forward_end: slice.end_forward.ln(),
        };
        Ok(self.solver.solve(&bucket, slice.dt)?.values)
    }

    fn residuals(&self, slice: &Slice<'_>, calls: &[f64], out: &mut [f64]) {
        for ((target, &strike), error) in slice.targets.iter().zip(slice.strikes).zip(out) {
            let x = strike.ln() - slice.end_forward.ln();
            *error = self.grid.interpolate(calls, x) - target;
        }
    }
}

struct Slice<'a> {
    strikes: &'a [f64],
    targets: Vec<f64>,
    dt: f64,
    start_forward: f64,
    end_forward: f64,
}

/// Bootstrap the full sequence on one mesh and replay it on a wider, twice-refined mesh.
fn fit_skew(
    surface: &VolSurface,
    spot: f64,
    forwards: &[f64],
    discount_factors: &[f64],
    premium_tolerance: f64,
    width: f64,
    refinement: usize,
) -> Result<Vec<f64>> {
    let strikes = surface.secondary_values();
    let expiries = surface.expiries();
    let rows = surface.vols().chunks_exact(strikes.len());
    let mut calibrated = Vec::with_capacity(surface.vols().len());
    let mut coarse = Mesh::new(width, refinement)?;
    let mut fine = Mesh::new(width * 1.1, 2 * refinement)?;
    let mut previous_t = 0.0;
    let mut previous_forward = spot;
    for (i, ((quoted, &expiry), &forward)) in rows.zip(expiries).zip(forwards).enumerate() {
        let pv_scale = forward * discount_factors[i];
        let tol = premium_tolerance / pv_scale;
        let targets = strikes
            .iter()
            .zip(quoted)
            .map(|(&k, &v)| black_call(forward, k, v, expiry) / forward)
            .collect();
        let slice = Slice {
            strikes,
            targets,
            dt: expiry - previous_t,
            start_forward: previous_forward,
            end_forward: forward,
        };
        let lm = LevenbergMarquardtSolver::new((0.1 * tol).clamp(1e-15, 1e-5), 1e-12, 80)?;
        let initial: Vec<_> = quoted.iter().map(|&v| v.max(1e-5)).collect();
        let fit = lm.solve_least_squares(
            |params, out| {
                let vols: Vec<_> = params.iter().map(|s| s.abs()).collect();
                let calls = coarse.advance(&slice, &vols)?;
                coarse.residuals(&slice, &calls, out);
                Ok(())
            },
            &initial,
            strikes.len(),
        )?;
        let vols: Vec<_> = fit.params.iter().map(|s| s.abs()).collect();
        let mut errors = vec![0.0; strikes.len()];
        for mesh in [&mut coarse, &mut fine] {
            let calls = mesh.advance(&slice, &vols)?;
            mesh.residuals(&slice, &calls, &mut errors);
            for (&strike, &error) in strikes.iter().zip(&errors) {
                let discounted_error = error * pv_scale;
                if !discounted_error.is_finite() || discounted_error.abs() > premium_tolerance {
                    return Err(Error::Validation(format!(
                        "discounted local-vol premium at expiry {expiry}, strike {strike} misses by {discounted_error} (tolerance {premium_tolerance})"
                    )));
                }
            }
            mesh.calls = calls;
        }
        calibrated.extend(vols);
        previous_t = expiry;
        previous_forward = forward;
    }
    Ok(calibrated)
}

pub(super) fn calibrate_vols(
    surface: &VolSurface,
    spot: f64,
    forwards: &[f64],
    discount_factors: &[f64],
    premium_tolerance: f64,
) -> Result<Vec<f64>> {
    if !(spot.is_finite() && spot > 0.0 && premium_tolerance.is_finite() && premium_tolerance > 0.0)
    {
        return Err(Error::Validation(
            "local-vol calibration requires finite positive spot and premium tolerance".into(),
        ));
    }
    let strikes = surface.secondary_values();
    let expiries = surface.expiries();
    if expiries[0] <= 0.0
        || discount_factors.len() != expiries.len()
        || discount_factors
            .iter()
            .zip(forwards)
            .any(|(&df, &f)| !df.is_finite() || df <= 0.0 || !(df * f).is_finite() || df * f == 0.0)
    {
        return Err(Error::Validation("local-vol calibration requires positive quoted tenors and one finite positive discount factor and prepaid forward per tenor".into()));
    }
    let rows = surface.vols().chunks_exact(strikes.len());
    let mut calibrated = Vec::with_capacity(surface.vols().len());
    if rows
        .clone()
        .all(|row| row.iter().all(|v| v.to_bits() == row[0].to_bits()))
    {
        let mut previous_variance = 0.0;
        let mut previous_expiry = 0.0;
        let mut accumulated_variance = 0.0_f64;
        for (i, (row, &t)) in rows.zip(expiries).enumerate() {
            let total = (row[0] * t.sqrt()).powi(2);
            let variance = (total - previous_variance) / (t - previous_expiry);
            if !variance.is_finite() || variance < 0.0 {
                return Err(Error::Validation(format!(
                    "invalid forward variance at expiry {t}"
                )));
            }
            let sigma = variance.sqrt();
            calibrated.extend(std::iter::repeat_n(sigma, strikes.len()));
            accumulated_variance += (sigma * (t - previous_expiry).sqrt()).powi(2);
            let implied = accumulated_variance.sqrt() / t.sqrt();
            for &strike in strikes {
                let target = black_call(forwards[i], strike, row[0], t);
                let model = black_call(forwards[i], strike, implied, t);
                let error = discount_factors[i] * (model - target);
                if !error.is_finite() || error.abs() > premium_tolerance {
                    return Err(Error::Validation(format!(
                        "discounted local-vol premium at expiry {t}, strike {strike} misses by {error} (tolerance {premium_tolerance})"
                    )));
                }
            }
            previous_expiry = t;
            previous_variance = total;
        }
    } else {
        let mut log_extent: f64 = 0.0;
        let mut max_std_dev: f64 = 0.0;
        for ((row, &t), &forward) in rows.clone().zip(expiries).zip(forwards) {
            for (&vol, &strike) in row.iter().zip(strikes) {
                max_std_dev = max_std_dev.max(vol * t.sqrt());
                log_extent = log_extent.max((strike.ln() - forward.ln()).abs());
            }
        }
        let width = log_extent + (8.0 * max_std_dev).max(0.2);
        let fit = |refinement| {
            fit_skew(
                surface,
                spot,
                forwards,
                discount_factors,
                premium_tolerance,
                width,
                refinement,
            )
        };
        calibrated = fit(1).or_else(|_| fit(2)).or_else(|_| fit(4))?;
    }
    Ok(calibrated)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::volatility::local_vol::LocalVolSurface;
    use finstack_quant_core::market_data::surfaces::{
        VolGridOpts, VolInterpolationMode, VolQuoteType, VolSurfaceAxis,
    };

    #[test]
    fn skew_premium_budget_is_in_discounted_units_per_expiry() {
        let market = VolSurface::from_grid(
            "SKEW",
            &[1.0, 2.0],
            &[90.0, 100.0, 110.0],
            &[0.22, 0.20, 0.19, 0.22, 0.20, 0.19],
            VolGridOpts {
                secondary_axis: VolSurfaceAxis::Strike,
                quote_type: VolQuoteType::BlackLognormal,
                interpolation_mode: VolInterpolationMode::Vol,
            },
            None,
        )
        .expect("market");
        let fit = |dfs: &[f64], budget| {
            LocalVolSurface::calibrate(&market, 100.0, &[100.0, 100.0], dfs, budget)
        };
        let model = fit(&[0.001, 0.0005], 3e-5).expect("discounted pricing budget");
        let rescaled =
            fit(&[1.0, 0.5], 0.03).expect("same pricing budget in normalized call units");
        assert!(
            model
                .local_vols()
                .iter()
                .zip(rescaled.local_vols())
                .all(|(a, b)| (a - b).abs() < 1e-12)
        );
        assert!(fit(&[1.0, 1.0], 3e-5).is_err());
        for bad in [&[0.98][..], &[1.0, 0.0], &[f64::NAN, 0.98]] {
            assert!(fit(bad, 0.03).is_err());
        }
    }

    #[test]
    fn two_tenor_calibration_replays_variance_from_inception() {
        let strikes = [90.0, 100.0, 110.0];
        let market = VolSurface::from_grid(
            "TERM",
            &[1.0, 2.0],
            &strikes,
            &[0.2, 0.2, 0.2, 0.15, 0.15, 0.15],
            VolGridOpts {
                secondary_axis: VolSurfaceAxis::Strike,
                quote_type: VolQuoteType::BlackLognormal,
                interpolation_mode: VolInterpolationMode::TotalVariance,
            },
            None,
        )
        .expect("valid surface");
        let local =
            LocalVolSurface::calibrate(&market, 100.0, &[100.0, 100.0], &[0.98, 0.95], 1e-10)
                .expect("calibrated");
        for t in [1.0, 2.0] {
            let vol = ((local.value(0.0, 100.0).powi(2)
                + (t - 1.0) * local.value(1.0, 100.0).powi(2))
                / t)
                .sqrt();
            let target = if t == 1.0 { 0.2 } else { 0.15 };
            for k in strikes {
                assert!(
                    (black_call(100.0, k, vol, t) - black_call(100.0, k, target, t)).abs() < 1e-11
                );
            }
        }
        let restored: LocalVolSurface =
            serde_json::from_value(serde_json::to_value(&local).expect("encode")).expect("decode");
        assert!((restored.value(1.5, 100.0) - 0.005_f64.sqrt()).abs() < 1e-14);
        let diagnostic =
            LocalVolSurface::from_implied_vol(&market, &[100.0, 100.0]).expect("diagnostic");
        assert!((diagnostic.value(1.0, 100.0) - 0.005_f64.sqrt()).abs() < 1e-12);
    }
}
