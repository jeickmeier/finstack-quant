use finstack_quant_core::{Error, Result};
/// Calibrated Black-Karasinski trinomial lattice data.
///
/// The lattice lives in x = ln r with Hull-White trinomial geometry: node
/// spacing `dx = √(3 Var[Δx | x])`, width capped at `j_max` with branch switching at
/// the edges, and per-node mean-reverting transition probabilities. The
/// short rate at node (i, j) is `r = exp(a_i + (j − j_max_i)·dx)` where the
/// per-step additive shift `a_i` is calibrated to the discount curve via
/// Arrow-Debreu forward induction.
#[derive(Debug, Clone)]
pub(super) struct BkTrinomialLattice {
    /// Width cap on |j| (Hull-White branch-switching boundary)
    pub(super) j_max: usize,
    /// Single table of transition probabilities indexed by `j_signed + cap`
    /// where `cap = steps.min(j_max)`.
    pub(super) cap: usize,
    /// Transition probabilities `(p_up, p_mid, p_down)` for `j_signed in -cap..=cap`.
    pub(super) probs_by_j: Vec<(f64, f64, f64)>,
}

impl BkTrinomialLattice {
    /// Branches of node `index` on level `step`: storage indices on the next
    /// level, highest first, and their probabilities.
    ///
    /// Once the width is capped, the two edge nodes branch inward.
    #[inline]
    pub(super) fn children(&self, step: usize, index: usize) -> [(usize, f64); 3] {
        let width = step.min(self.j_max) as i32;
        let next_width = (step + 1).min(self.j_max) as i32;
        let j = index as i32 - width;
        let (up, mid, down) = self.probs_by_j[(j + self.cap as i32) as usize];
        let inward = if width == next_width && j.abs() == width {
            -j.signum()
        } else {
            0
        };
        let center = (j + next_width + inward) as usize;
        [(center + 1, up), (center, mid), (center - 1, down)]
    }
}

/// Compute trinomial transition probabilities for node j.
pub(super) fn compute_probabilities(
    kappa: f64,
    dt: f64,
    dx: f64,
    j: i32,
    j_max: usize,
) -> Result<(f64, f64, f64)> {
    if !kappa.is_finite() || !dt.is_finite() || !dx.is_finite() || dt <= 0.0 || dx <= 0.0 {
        return Err(Error::Validation(
            "Black-Karasinski probabilities require finite, positive inputs".to_string(),
        ));
    }

    let z = f64::from(j) * -(-kappa * dt).exp_m1();
    let m = 1.0 / 3.0 + z * z;
    let (up, mid, down) = if j.unsigned_abs() as usize == j_max {
        let far = (m - z.abs()) * 0.5;
        let mid = 2.0 * z.abs() - m;
        let near = 1.0 - 1.5 * z.abs() + 0.5 * m;
        if j > 0 {
            (near, mid, far)
        } else {
            (far, mid, near)
        }
    } else {
        ((m - z) * 0.5, 1.0 - m, (m + z) * 0.5)
    };
    if [up, mid, down].iter().any(|p| !(0.0..=1.0).contains(p))
        || (up + mid + down - 1.0).abs() > 8.0 * f64::EPSILON
    {
        return Err(Error::Validation(format!("invalid BK weights at {j}")));
    }
    Ok((up, mid, down))
}

impl BkTrinomialLattice {
    pub(super) fn prepare(steps: usize, kappa: f64, dt: f64, dx: f64) -> Result<Self> {
        let delta = -(-kappa * dt).exp_m1();
        let cap = (1..=steps)
            .find(|&j| j as f64 * delta >= 0.184)
            .unwrap_or(steps);
        // The outermost state at uncapped maturity has no departing branch.
        let active = cap.min(steps - 1);
        let probs_by_j = (-(active as i32)..=active as i32)
            .map(|j| compute_probabilities(kappa, dt, dx, j, cap))
            .collect::<Result<_>>()?;
        Ok(Self {
            j_max: cap,
            cap: active,
            probs_by_j,
        })
    }
}
