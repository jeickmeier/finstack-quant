//! Boundary condition types for PDE solvers.
//!
//! Defines the standard boundary conditions used at grid edges:
//! Dirichlet (known value), Neumann (known derivative), and extrapolation
//! that is affine in the grid coordinate or its exponential.

use finstack_quant_core::math::scaled::ScaledFloat as Scale;

/// Boundary condition at a grid edge.
///
/// Applied at each time step to the lower (`x_min`) and upper (`x_max`)
/// boundaries of the spatial domain.
#[derive(Debug, Clone, Copy)]
pub enum BoundaryCondition {
    /// Fixed value: `u(x_boundary, t) = value`.
    ///
    /// The boundary value participates in the interior stencil by shifting
    /// known terms to the right-hand side of the linear system.
    Dirichlet(f64),

    /// Fixed first derivative: `du/dx(x_boundary, t) = value`.
    ///
    /// Implemented via ghost-node elimination, modifying the stencil
    /// at the adjacent interior point.
    Neumann(f64),

    /// Vanishing second derivative: `d²u/dx² = 0` at the boundary.
    ///
    /// Extrapolates the slope of the two nearest interior nodes using the
    /// actual cell widths, including on nonuniform grids. Requires at least
    /// two interior nodes. This represents vanishing
    /// option gamma only when the grid coordinate is spot itself.
    Linear,

    /// Affine dependence on the exponential coordinate: `u(x) = a + b exp(x)`.
    ///
    /// On a log-spot grid `x = ln(S)`, this imposes vanishing spot gamma,
    /// `d²u/dS² = 0`, equivalently `d²u/dx² = du/dx`. Extrapolation uses
    /// the exact exponential cell widths, including on nonuniform grids.
    /// Requires at least two interior nodes.
    LinearInExp,

    /// The PDE itself holds on the edge, which is solved with the interior.
    ///
    /// For an edge where the diffusion normal to the edge and the mixed
    /// derivative coefficient both vanish and the convection normal to the
    /// edge points into the domain, the equation needs no boundary data: the
    /// characteristics leave through the edge. The edge nodes are unknowns of
    /// the linear systems, and their normal derivative is the second-order
    /// one-sided three-point difference (In 't Hout & Foulon 2010 use this at
    /// zero variance in the Heston equation).
    ///
    /// Supported on the lower y-edge of a 2D problem only, where the
    /// condition must hold for every x and every time. A solver given this
    /// condition on any other edge, or on an edge where the coefficient
    /// requirements fail, returns [`finstack_quant_core::Error::Validation`].
    Degenerate,
}

impl BoundaryCondition {
    pub(super) fn validate(self, n: usize) -> finstack_quant_core::Result<()> {
        if !self.scalar().is_finite() || (n < 2 && matches!(self, Self::Linear | Self::LinearInExp))
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "invalid PDE edge {self:?} for {n} interior nodes"
            )));
        }
        Ok(())
    }

    /// Prescribed value or slope; zero for conditions that carry no data.
    #[inline]
    pub(super) fn scalar(self) -> f64 {
        match self {
            Self::Dirichlet(g) | Self::Neumann(g) => g,
            Self::Linear | Self::LinearInExp | Self::Degenerate => 0.0,
        }
    }
}

/// Geometry of one end of a grid axis.
///
/// Both solvers eliminate a boundary node from the row next to it with
/// [`Self::eliminate`] and recover its value with [`Self::value`], so the two
/// cannot disagree.
#[derive(Debug, Clone, Copy)]
pub(super) struct GridEdge {
    /// Signed step from the adjacent interior node to the edge node.
    outward: f64,
    /// Extrapolation ratios for [`BoundaryCondition::Linear`] and
    /// [`BoundaryCondition::LinearInExp`]: boundary-cell over interior-cell
    /// width in the coordinate the extrapolation is linear in. `None` with a
    /// single interior node, where both conditions are inadmissible.
    ratios: Option<(Scale, Scale)>,
}

impl GridEdge {
    /// Geometry of the edge node `edge`, its neighbour `first` and the next
    /// interior node `second`, if there is one.
    pub(super) fn new(edge: f64, first: f64, second: Option<f64>) -> Self {
        let outward = edge - first;
        let ratios = second.map(|second| {
            let inward = second - first;
            // expm1(h) = expm1(h/2) (exp(h/2)+1). Split twice
            // beyond the normal exponential range, keeping the scale
            // until multiplication by the actual coupling or difference.
            let exponential = |h: f64| {
                if h <= 700. {
                    return Scale::new(h.exp_m1());
                }
                let quarter = Scale::new((h * 0.25).exp());
                let half = quarter.mul_scaled(quarter);
                half.mul_scaled(half)
            };
            (
                Scale::new(-outward).div_scaled(Scale::new(inward)),
                exponential(outward)
                    .neg_scaled()
                    .div_scaled(exponential(inward)),
            )
        });
        Self { outward, ratios }
    }

    #[inline]
    fn ratio(&self, bc: BoundaryCondition) -> Option<Scale> {
        self.ratios.map(|(linear, in_exp)| {
            if matches!(bc, BoundaryCondition::LinearInExp) {
                in_exp
            } else {
                linear
            }
        })
    }

    /// Eliminate the edge node from the adjacent row.
    ///
    /// `outer` is the row's coupling to the edge node and is cleared; `main`
    /// and `inner` are its diagonal and its coupling to the next interior
    /// node. Returns the multiplier that turns [`BoundaryCondition::scalar`]
    /// into the row's right-hand side.
    #[inline]
    pub(super) fn eliminate(
        &self,
        bc: BoundaryCondition,
        outer: &mut f64,
        main: &mut f64,
        inner: &mut f64,
    ) -> f64 {
        let coupling = std::mem::take(outer);
        match bc {
            BoundaryCondition::Dirichlet(_) => coupling,
            BoundaryCondition::Neumann(_) => {
                *main += coupling;
                coupling * self.outward
            }
            BoundaryCondition::Linear | BoundaryCondition::LinearInExp => {
                if let Some(ratio) = self.ratio(bc) {
                    if coupling != 0. {
                        let term = ratio.mul_scaled(Scale::new(coupling));
                        *main = Scale::new(*main)
                            .add_scaled(Scale::new(coupling))
                            .add_scaled(term)
                            .to_f64()
                            .unwrap_or(f64::NAN);
                        *inner = Scale::new(*inner)
                            .add_scaled(term.neg_scaled())
                            .to_f64()
                            .unwrap_or(f64::NAN);
                    }
                } else {
                    *main = f64::NAN;
                }
                0.0
            }
            BoundaryCondition::Degenerate => 0.0,
        }
    }

    /// Value at the edge node, where `interior(k)` is the `k`-th interior value
    /// counted inward from the edge.
    ///
    /// `interior(1)` is read only when the line has two interior nodes. A
    /// [`BoundaryCondition::Degenerate`] edge is solved with the interior and
    /// has no value to reconstruct; the solvers never ask for one.
    #[inline]
    pub(super) fn value(&self, bc: BoundaryCondition, interior: impl Fn(usize) -> f64) -> f64 {
        match bc {
            BoundaryCondition::Dirichlet(g) => g,
            BoundaryCondition::Neumann(g) => self.outward.mul_add(g, interior(0)),
            BoundaryCondition::Linear | BoundaryCondition::LinearInExp => {
                let u1 = interior(0);
                match self.ratio(bc) {
                    Some(ratio) => {
                        let difference = Scale::new(u1).add_scaled(Scale::new(-interior(1)));
                        if difference.is_zero() {
                            return u1;
                        }
                        Scale::new(u1)
                            .add_scaled(ratio.mul_scaled(difference))
                            .checked_value()
                            .unwrap_or(f64::NAN)
                    }
                    None => f64::NAN,
                }
            }
            BoundaryCondition::Degenerate => f64::NAN,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn affine_effects_survive_detached_overflow() {
        // 80-place Decimal evaluation of the exponential ratio times
        // the least binary64 subnormal, as specified in record 013.
        let edge = GridEdge::new(750., 0., Some(-1.));
        let u = [0., -f64::from_bits(1)];
        let value = edge.value(BoundaryCondition::LinearInExp, |i| u[i]);
        assert!((value - 411.004_113_929_028_6).abs() < 1e-11);
        let lower = GridEdge::new(0., 2., None);
        let value = lower.value(BoundaryCondition::Neumann(8.988_465_674_311_58e307), |_| {
            8.988_465_674_311_58e307
        });
        assert_eq!(value.to_bits(), (-8.988_465_674_311_58e307_f64).to_bits());
    }
}
