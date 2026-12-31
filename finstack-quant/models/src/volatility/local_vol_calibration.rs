//! Tenor-by-tenor fit of normalized calls to the original Black premiums.

use crate::closed_form::black_unit_price;
use crate::pde::{BoundaryCondition, Grid1D, PdeProblem1D, Solver1D};
use crate::types::OptionType;
use finstack_quant_core::market_data::surfaces::VolSurface;
use finstack_quant_core::math::solver_multi::LevenbergMarquardtSolver;
use finstack_quant_core::{Error, Result};

/// Fast clamped piecewise-linear interpolation with precomputed reciprocal widths.
#[inline]
fn linear_clamped_preinv(xs: &[f64], inv_dx: &[f64], ys: &[f64], x: f64) -> f64 {
    if !x.is_finite() {
        return f64::NAN;
    }
    if x <= xs[0] {
        return ys[0];
    }
    let last = xs.len() - 1;
    if x >= xs[last] {
        return ys[last];
    }
    let upper = xs.partition_point(|node| *node <= x);
    let lower = upper - 1;
    if xs[lower].to_bits() == x.to_bits() {
        return ys[lower];
    }
    let weight = (x - xs[lower]) * inv_dx[lower];
    ys[lower] + weight * (ys[upper] - ys[lower])
}

/// Precompute backward PDE time levels and interpolated log-forward factors
/// matching `ThetaStepper::time_levels`.
fn build_time_forwards(
    dt: f64,
    log_start_forward: f64,
    log_end_forward: f64,
    n_steps: usize,
) -> Result<(Vec<f64>, Vec<f64>, f64)> {
    let step_dt = dt / n_steps as f64;
    let inv_step_dt = 1.0 / step_dt;
    let time_levels = crate::pde::ThetaStepper::crank_nicolson(n_steps).time_levels(dt)?;
    let forwards = time_levels
        .iter()
        .map(|&remaining| {
            let w = remaining / dt;
            (w * log_start_forward + (1. - w) * log_end_forward).exp()
        })
        .collect();
    Ok((time_levels, forwards, inv_step_dt))
}

/// Coefficients of the forward Dupire equation for C/(DF*F) on x=log(K/F).
/// In these coordinates it is C_t = sigma² (C_xx-C_x)/2. The PDE solver
/// marches down its own clock; elapsed calibration time runs the other way.
struct Bucket<'a> {
    grid: &'a Grid1D,
    exp_x: &'a [f64],
    x0: f64,
    inv_dx: f64,
    initial: &'a [f64],
    strikes: &'a [f64],
    inv_dk: &'a [f64],
    vols: &'a [f64],
    dt: f64,
    log_forward_start: f64,
    log_forward_end: f64,
    time_levels: &'a [f64],
    forwards: &'a [f64],
    inv_step_dt: f64,
    n_steps: usize,
}

impl Bucket<'_> {
    #[inline]
    fn grid_index(&self, x: f64) -> Option<usize> {
        let points = self.grid.points();
        let idx = ((x - self.x0) * self.inv_dx).round() as isize;
        if idx >= 0 {
            let idx = idx as usize;
            if idx < points.len() && points[idx].to_bits() == x.to_bits() {
                return Some(idx);
            }
        }
        None
    }

    #[inline]
    fn forward_at(&self, remaining: f64) -> f64 {
        let idx = ((self.dt - remaining) * self.inv_step_dt).round() as isize;
        if idx >= 0 {
            let idx = idx as usize;
            if idx <= self.n_steps && self.time_levels[idx].to_bits() == remaining.to_bits() {
                return self.forwards[idx];
            }
        }
        let w = remaining / self.dt;
        (w * self.log_forward_start + (1.0 - w) * self.log_forward_end).exp()
    }
}

impl PdeProblem1D for Bucket<'_> {
    fn diffusion(&self, x: f64, remaining: f64) -> f64 {
        let exp_x = match self.grid_index(x) {
            Some(idx) => self.exp_x[idx],
            None => x.exp(),
        };
        let strike = exp_x * self.forward_at(remaining);
        let sigma = linear_clamped_preinv(self.strikes, self.inv_dk, self.vols, strike);
        0.5 * sigma * sigma
    }

    fn convection(&self, x: f64, remaining: f64) -> f64 {
        -self.diffusion(x, remaining)
    }

    fn reaction(&self, _: f64, _: f64) -> f64 {
        0.0
    }

    fn terminal_condition(&self, x: f64) -> f64 {
        match self.grid_index(x) {
            Some(idx) => self.initial[idx],
            None => self.grid.interpolate(self.initial, x).unwrap_or(f64::NAN),
        }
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
    exp_x: Vec<f64>,
    x0: f64,
    inv_dx: f64,
    n_steps: usize,
    solver: Solver1D,
    calls: Vec<f64>,
}

impl Mesh {
    fn new(half_width: f64, refinement: usize) -> Result<Self> {
        let n_points = 320 * refinement + 1;
        let n_steps = 40 * refinement;
        let grid = Grid1D::uniform(-half_width, half_width, n_points)?;
        let points = grid.points();
        let x0 = points[0];
        let dx = (half_width - (-half_width)) / (n_points - 1) as f64;
        let inv_dx = 1.0 / dx;
        let exp_x = points.iter().map(|&x| x.exp()).collect();
        let calls = points.iter().map(|x| (-x.exp_m1()).max(0.0)).collect();
        let solver = Solver1D::builder()
            .grid(grid.clone())
            .damped_crank_nicolson(2, n_steps)
            .build()?;
        Ok(Self {
            grid,
            exp_x,
            x0,
            inv_dx,
            n_steps,
            solver,
            calls,
        })
    }

    fn advance(&self, slice: &Slice<'_>, vols: &[f64], is_fine: bool) -> Result<Vec<f64>> {
        let (time_levels, forwards, inv_step_dt) = if is_fine {
            (
                &slice.time_levels_fine,
                &slice.forwards_fine,
                slice.inv_step_dt_fine,
            )
        } else {
            (
                &slice.time_levels_coarse,
                &slice.forwards_coarse,
                slice.inv_step_dt_coarse,
            )
        };
        let bucket = Bucket {
            grid: &self.grid,
            exp_x: &self.exp_x,
            x0: self.x0,
            inv_dx: self.inv_dx,
            initial: &self.calls,
            strikes: slice.strikes,
            inv_dk: &slice.inv_dk,
            vols,
            dt: slice.dt,
            log_forward_start: slice.log_start_forward,
            log_forward_end: slice.log_end_forward,
            time_levels,
            forwards,
            inv_step_dt,
            n_steps: self.n_steps,
        };
        Ok(self.solver.solve(&bucket, slice.dt)?.into_values())
    }

    fn residuals(&self, slice: &Slice<'_>, calls: &[f64], out: &mut [f64]) -> Result<()> {
        for ((target, &x), error) in slice.targets.iter().zip(&slice.target_x).zip(out) {
            *error = self.grid.interpolate(calls, x)? - target;
        }
        Ok(())
    }
}

struct Slice<'a> {
    strikes: &'a [f64],
    inv_dk: Vec<f64>,
    targets: Vec<f64>,
    target_x: Vec<f64>,
    dt: f64,
    log_start_forward: f64,
    log_end_forward: f64,
    time_levels_coarse: Vec<f64>,
    forwards_coarse: Vec<f64>,
    inv_step_dt_coarse: f64,
    time_levels_fine: Vec<f64>,
    forwards_fine: Vec<f64>,
    inv_step_dt_fine: f64,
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
    let inv_dk: Vec<f64> = strikes.windows(2).map(|w| 1.0 / (w[1] - w[0])).collect();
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
            .map(|(&k, &v)| black_unit_price(forward, k, v, expiry, OptionType::Call) / forward)
            .collect();
        let dt = expiry - previous_t;
        let log_start_forward = previous_forward.ln();
        let log_end_forward = forward.ln();
        let target_x = strikes.iter().map(|&k| k.ln() - log_end_forward).collect();
        let (time_levels_coarse, forwards_coarse, inv_step_dt_coarse) =
            build_time_forwards(dt, log_start_forward, log_end_forward, coarse.n_steps)?;
        let (time_levels_fine, forwards_fine, inv_step_dt_fine) =
            build_time_forwards(dt, log_start_forward, log_end_forward, fine.n_steps)?;
        let slice = Slice {
            strikes,
            inv_dk: inv_dk.clone(),
            targets,
            target_x,
            dt,
            log_start_forward,
            log_end_forward,
            time_levels_coarse,
            forwards_coarse,
            inv_step_dt_coarse,
            time_levels_fine,
            forwards_fine,
            inv_step_dt_fine,
        };
        let lm = LevenbergMarquardtSolver::new((0.1 * tol).clamp(1e-15, 1e-5), 1e-12, 80)?;
        let initial: Vec<_> = quoted.iter().map(|&v| v.max(1e-5)).collect();
        let fit = lm.solve_least_squares(
            |params, out| {
                let vols: Vec<_> = params.iter().map(|s| s.abs()).collect();
                let calls = coarse.advance(&slice, &vols, false)?;
                coarse.residuals(&slice, &calls, out)?;
                Ok(())
            },
            &initial,
            strikes.len(),
        )?;
        let vols: Vec<_> = fit.params.iter().map(|s| s.abs()).collect();
        let mut errors = vec![0.0; strikes.len()];
        for (mesh, is_fine) in [(&mut coarse, false), (&mut fine, true)] {
            let calls = mesh.advance(&slice, &vols, is_fine)?;
            mesh.residuals(&slice, &calls, &mut errors)?;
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
                let target = black_unit_price(forwards[i], strike, row[0], t, OptionType::Call);
                let model = black_unit_price(forwards[i], strike, implied, t, OptionType::Call);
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
    use crate::volatility::VolBoundary;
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
    fn host_skew_replays_independent_normalized_premiums() {
        // Same market as monte_carlo_references.json. The separate SciPy
        // cash-strike Dupire PDE has 6,000 intervals and 480 steps per
        // tenor. Ten vol bp covers its mesh difference from the log grid.
        let strikes = [90.0, 100.0, 110.0];
        let market = VolSurface::from_grid(
            "HOST",
            &[0.5, 1.0],
            &strikes,
            &[0.22, 0.20, 0.19, 0.23, 0.21, 0.20],
            VolGridOpts {
                secondary_axis: VolSurfaceAxis::Strike,
                quote_type: VolQuoteType::BlackLognormal,
                interpolation_mode: VolInterpolationMode::Vol,
            },
            None,
        )
        .unwrap();
        let local = LocalVolSurface::calibrate(
            &market,
            100.0,
            &[101.51130646157189, 103.0454533953517],
            &[0.9801986733067553, 0.9607894391523232],
            0.02,
        )
        .unwrap();
        assert_eq!(local.grid_shape(), (2, 3));
        for (actual, expected) in local.local_vols().iter().zip([
            0.2585961968572928,
            0.1880257518561554,
            0.18254480050415794,
            0.29754837419724656,
            0.19053441022262174,
            0.1968542547871708,
        ]) {
            assert!(
                (actual - expected).abs() < 0.001,
                "node {actual} expected {expected}"
            );
        }
        // Replay on a separate production PDE grid at 160 time steps per
        // tenor. The targets are independent Black calls per unit forward.
        // Each normalized budget is two discounted cents for its tenor.
        let mut mesh = Mesh::new(2.0, 4).unwrap();
        let reference = [
            (
                4.605170185988092,
                4.6201701859880915,
                [
                    -0.1203605156578262,
                    -0.014999999999999902,
                    0.08031017980432496,
                ],
                [
                    0.1318051311897523,
                    0.06371027942167456,
                    0.023646759708591054,
                ],
                0.00020100250417188025,
            ),
            (
                4.6201701859880915,
                4.635170185988091,
                [
                    -0.1353605156578265,
                    -0.030000000000000138,
                    0.06531017980432466,
                ],
                [0.16340576205881172, 0.0980018038605578, 0.05293398058044908],
                0.0002020100334168336,
            ),
        ];
        for ((log_start_forward, log_end_forward, x, targets, tol), vols) in reference
            .into_iter()
            .zip(local.local_vols().as_chunks::<3>().0)
        {
            let (time_levels_coarse, forwards_coarse, inv_step_dt_coarse) =
                build_time_forwards(0.5, log_start_forward, log_end_forward, mesh.n_steps)
                    .expect("valid grid");
            let (time_levels_fine, forwards_fine, inv_step_dt_fine) =
                build_time_forwards(0.5, log_start_forward, log_end_forward, 320)
                    .expect("valid grid");
            let slice = Slice {
                strikes: &strikes,
                inv_dk: vec![0.1, 0.1],
                targets: targets.to_vec(),
                target_x: x.to_vec(),
                dt: 0.5,
                log_start_forward,
                log_end_forward,
                time_levels_coarse,
                forwards_coarse,
                inv_step_dt_coarse,
                time_levels_fine,
                forwards_fine,
                inv_step_dt_fine,
            };
            mesh.calls = mesh.advance(&slice, vols, false).unwrap();
            for (coord, expected) in x.into_iter().zip(targets) {
                let actual = mesh
                    .grid
                    .interpolate(&mesh.calls, coord)
                    .expect("valid grid");
                assert!(
                    (actual - expected).abs() < tol,
                    "premium {actual} expected {expected}"
                );
            }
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
        // Independent two-bucket forward variances are 0.04 and 0.005.
        // calibrate_vols replays each premium internally. Assert the actual
        // calibrated and interpolated nodes at both tenors to roundoff.
        for k in strikes {
            assert!((local.value(0.0, k, VolBoundary::Flat).unwrap() - 0.2).abs() < 1e-14);
            assert!((local.value(0.5, k, VolBoundary::Flat).unwrap() - 0.2).abs() < 1e-14);
            assert!(
                (local.value(1.0, k, VolBoundary::Flat).unwrap() - 0.07071067811865475).abs()
                    < 1e-14
            );
            assert!(
                (local.value(1.5, k, VolBoundary::Flat).unwrap() - 0.07071067811865475).abs()
                    < 1e-14
            );
        }
        let restored: LocalVolSurface =
            serde_json::from_value(serde_json::to_value(&local).expect("encode")).expect("decode");
        assert!(
            (restored.value(1.5, 100.0, VolBoundary::Flat).unwrap() - 0.07071067811865475).abs()
                < 1e-14
        );
        let diagnostic = LocalVolSurface::from_implied_vol(
            &market,
            &[100.0, 100.0],
            crate::volatility::local_vol::ImpliedWingPolicy::Flat,
            None,
            None,
        )
        .expect("diagnostic");
        assert!(
            (diagnostic.value(1.0, 100.0, VolBoundary::Flat).unwrap() - 0.07071067811865475).abs()
                < 1e-12
        );
    }
}
