//! Boundary condition types for PDE solvers.
//!
//! Defines the standard boundary conditions used at grid edges:
//! Dirichlet (known value), Neumann (known derivative), and extrapolation
//! that is affine in the grid coordinate or its exponential.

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
    /// actual cell widths, including on nonuniform grids. With only one
    /// interior node, the extension is constant. This represents vanishing
    /// option gamma only when the grid coordinate is spot itself.
    Linear,

    /// Affine dependence on the exponential coordinate: `u(x) = a + b exp(x)`.
    ///
    /// On a log-spot grid `x = ln(S)`, this imposes vanishing spot gamma,
    /// `d²u/dS² = 0`, equivalently `d²u/dx² = du/dx`. Extrapolation uses
    /// the exact exponential cell widths, including on nonuniform grids.
    /// With only one interior node the extension is constant.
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
    /// single interior node, where both conditions extend it as a constant.
    ratios: Option<(f64, f64)>,
}

impl GridEdge {
    /// Geometry of the edge node `edge`, its neighbour `first` and the next
    /// interior node `second`, if there is one.
    pub(super) fn new(edge: f64, first: f64, second: Option<f64>) -> Self {
        let outward = edge - first;
        let ratios = second.map(|second| {
            let inward = second - first;
            (-outward / inward, -outward.exp_m1() / inward.exp_m1())
        });
        Self { outward, ratios }
    }

    #[inline]
    fn ratio(&self, bc: BoundaryCondition) -> Option<f64> {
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
                    *main += (1.0 + ratio) * coupling;
                    *inner -= ratio * coupling;
                } else {
                    *main += coupling;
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
            BoundaryCondition::Neumann(g) => interior(0) + self.outward * g,
            BoundaryCondition::Linear | BoundaryCondition::LinearInExp => {
                let u1 = interior(0);
                match self.ratio(bc) {
                    Some(ratio) => u1 + ratio * (u1 - interior(1)),
                    None => u1,
                }
            }
            BoundaryCondition::Degenerate => f64::NAN,
        }
    }
}
