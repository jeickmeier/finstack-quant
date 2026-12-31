//! Actual-grid hybrid approximation of the unit-normalized RL driver.
//! The newest integral is exact. Earlier cells retain their orthogonal
//! projection on the corresponding Brownian increment.
use crate::monte_carlo::simulate::MAX_STORED_VALUES;
use finstack_quant_core::{
    Error, Result,
    math::{
        fractional::HurstExponent,
        summation::{scaled_dot, scaled_dot_pairs},
        time_grid::TimeGrid,
    },
};

pub(crate) fn reserve<T>(n: usize) -> Result<Vec<T>> {
    let mut output = Vec::new();
    output
        .try_reserve_exact(n)
        .map_err(|e| Error::Validation(format!("cannot reserve {n} rough path entries: {e}")))?;
    Ok(output)
}

/// Triangular loadings on the actual grid, with a separate newest-cell
/// residual. Exactly half Hurst uses only linear storage.
#[derive(Debug)]
pub struct RiemannLiouvilleVolterra {
    weights: Vec<f64>,
    residuals: Vec<f64>,
    variances: Vec<f64>,
    times: Vec<f64>,
    brownian: bool,
}

/// (A^p - B^p) / (p * width * A^(p-1)), p = H+1/2, for a past cell.
/// The two Volterra laws use different normalizations of this same average.
pub(crate) fn power_average_factor(h: f64, a: f64, b: f64, width: f64) -> f64 {
    let p = h + 0.5;
    // Factor the width out before taking a divided difference. The ratio
    // may even round to zero when both lags round to the same float.
    let r = width / a;
    if r < f64::MIN_POSITIVE {
        // The relative change is below binary64 precision. Dividing two
        // subnormals here can destroy the leading term of the average.
        1.
    } else if r <= 0.5 {
        -(p * (-r).ln_1p()).exp_m1() / (p * r)
    } else {
        (1. - (b / a).powf(p)) / (p * r)
    }
}

fn older(h: f64, a: f64, b: f64, width: f64) -> Result<f64> {
    let correction = power_average_factor(h, a, b, width);
    let mut c = (2. * h).sqrt() * width.sqrt() * a.powf(h - 0.5) * correction;
    if !c.is_normal() {
        c = (0.5 * ((2. * h).ln() + width.ln()) + (h - 0.5) * a.ln() + correction.ln()).exp();
    }
    if !c.is_finite() || c <= 0. {
        return Err(Error::Computation(
            "unrepresentable older RL loading".into(),
        ));
    }
    Ok(c)
}

impl RiemannLiouvilleVolterra {
    /// Prepare the hybrid levels and matched variances on a zero-origin grid.
    ///
    /// # Arguments
    ///
    /// * `grid` - Exact model times, including zero. No uniform layout is assumed.
    /// * `hurst` - Dimensionless exponent in (0,1). Half selects Brownian levels.
    pub fn new(grid: &TimeGrid, hurst: HurstExponent) -> Result<Self> {
        let h = hurst.get_value();
        let brownian = h.to_bits() == 0.5_f64.to_bits();
        let n = grid.get_num_steps();
        let cells = if brownian {
            n
        } else {
            n.checked_mul(n + 1)
                .ok_or_else(|| Error::Validation("RL triangle overflows".into()))?
                / 2
        };
        if cells > MAX_STORED_VALUES {
            return Err(Error::Validation("RL plan exceeds 64 million cells".into()));
        }
        let mut weights = reserve(cells + 1)?;
        let mut residuals = reserve(n)?;
        let mut variances = reserve(n + 1)?;
        let mut times = reserve(n + 1)?;
        times.extend_from_slice(grid.get_times());
        variances.push(0.);
        for (i, &width) in grid.get_dts().iter().enumerate() {
            let t = times[i + 1];
            if brownian {
                weights.push(width.sqrt());
                residuals.push(0.);
                variances.push(t);
                continue;
            }
            let start = weights.len();
            for j in 0..i {
                weights.push(
                    older(h, t - times[j], t - times[j + 1], grid.get_dts()[j]).map_err(|e| {
                        Error::Computation(format!("RL row {} cell {j}: {e}", i + 1))
                    })?,
                );
            }
            let scale = width.powf(h) / (h + 0.5);
            let a = scale * (2. * h).sqrt();
            let b = scale * (h - 0.5).abs();
            if !a.is_finite() || !b.is_finite() || a <= 0. || b <= 0. {
                return Err(Error::Computation(format!(
                    "unrepresentable newest RL load at {i}"
                )));
            }
            weights.push(a);
            weights.push(b);
            let row = &weights[start..];
            variances.push(scaled_dot(row, row)?);
            residuals.push(
                weights
                    .pop()
                    .ok_or_else(|| Error::Internal("missing RL residual".into()))?,
            );
        }
        Ok(Self {
            weights,
            residuals,
            variances,
            times,
            brownian,
        })
    }

    /// Node variances in model-time units raised to twice Hurst, including origin zero.
    pub fn get_variances(&self) -> &[f64] {
        &self.variances
    }

    pub(crate) fn preparation_bytes(&self) -> usize {
        // The triangle (or linear Brownian row) is capped before allocation.
        (self.weights.capacity()
            + self.residuals.capacity()
            + self.variances.capacity()
            + self.times.capacity())
            * size_of::<f64>()
    }

    pub(crate) fn times(&self) -> &[f64] {
        &self.times
    }

    pub(crate) fn next_level(
        &self,
        past: &[f64],
        previous: f64,
        drive: f64,
        near: f64,
    ) -> Result<f64> {
        let i = past.len();
        if self.brownian {
            return scaled_dot(&[1., self.weights[i]], &[previous, drive]);
        }
        let start = i * (i + 1) / 2;
        let row = &self.weights[start..=start + i];
        scaled_dot_pairs(
            row.iter()
                .copied()
                .zip(past.iter().copied())
                .chain([(row[i], drive), (self.residuals[i], near)]),
        )
    }

    /// Return all RL levels, including the zero origin.
    ///
    /// # Arguments
    ///
    /// * `normals` - Chronological pairs of independent standard normals
    ///   (Brownian drive, newest-cell residual), including reserved residuals at half Hurst.
    pub fn generate(&self, normals: &[f64]) -> Result<Vec<f64>> {
        let n = self.residuals.len();
        if normals.len() != 2 * n || normals.iter().any(|v| !v.is_finite()) {
            return Err(Error::Validation(
                "RL expects two finite normals per cell".into(),
            ));
        }
        let mut levels = reserve(n + 1)?;
        let mut past = reserve(n)?;
        levels.push(0.);
        for pair in normals.as_chunks::<2>().0 {
            levels.push(self.next_level(&past, levels[past.len()], pair[0], pair[1])?);
            past.push(pair[0]);
        }
        Ok(levels)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sampled_variance_refines_on_uniform_and_graded_grids() -> Result<()> {
        // Independent direct power differences and dense Gaussian row norms,
        // record 16. The 64-cell case accumulates rounding across all cells.
        for (steps, uniform, graded) in [
            (4, 0.9992964449124504, 0.9996660674056288),
            (16, 0.999601029387637, 0.9995735465637444),
            (64, 0.9997975488200739, 0.999734646180717),
        ] {
            let grid = TimeGrid::uniform(1., steps)?;
            let quadratic = TimeGrid::from_times(grid.get_times().iter().map(|x| x * x).collect())?;
            for (grid, expected) in [(&grid, uniform), (&quadratic, graded)] {
                let plan = RiemannLiouvilleVolterra::new(grid, HurstExponent::new(0.25)?)?;
                assert!((plan.get_variances()[steps] - expected).abs() < 1.5e-14);
            }
        }
        Ok(())
    }
    #[test]
    fn projection_uses_actual_widths_and_resolves_adjacent_hurst() -> Result<()> {
        // Record 13 independent examples. Tolerances include the rounding of
        // the last printed digit and binary64 power evaluations.
        let plan = |times: Vec<f64>, h| {
            RiemannLiouvilleVolterra::new(&TimeGrid::from_times(times)?, HurstExponent::new(h)?)
        };
        let sample = plan(vec![0., 1., 2.], 0.25)?;
        let y = sample.generate(&[1., 0., 0., 0.])?;
        assert!((y[1] - 0.94280904).abs() < 5e-9);
        assert!((y[2] - 0.64280045).abs() < 5e-9);
        assert!((sample.get_variances()[2] - 1.41319241).abs() < 5e-9);
        let uneven = plan(vec![0., 0.75, 1.], 0.1)?;
        assert!((uneven.get_variances()[2] - 0.9940908814).abs() < 5e-11);
        let near = plan(vec![0., 1.], 0.5_f64.next_down())?;
        assert!((near.generate(&[0., 1.])?[1] - 5.551115123e-17).abs() < 5e-27);
        let close = plan(vec![0., 8.673617379884035e-19, 1.], 0.25)?;
        assert!((close.generate(&[1., 0., 0., 0.])?[2] - 6.585445080e-10).abs() < 5e-20);
        let half = plan(vec![0., 0.25, 4.25], 0.5)?;
        assert_eq!(half.generate(&[1., 4., -1., 3.])?, [0., 0.5, -1.5]);
        assert_eq!(half.get_variances(), [0., 0.25, 4.25]);
        assert!(half.generate(&[0.; 2]).is_err());
        assert!(half.generate(&[0., 0., 0., f64::NAN]).is_err());
        assert_eq!(plan(vec![0.], 0.2)?.generate(&[])?, [0.]);
        assert!(
            RiemannLiouvilleVolterra::new(&TimeGrid::uniform(1., 12000)?, HurstExponent::new(0.1)?)
                .is_err()
        );
        Ok(())
    }
}
