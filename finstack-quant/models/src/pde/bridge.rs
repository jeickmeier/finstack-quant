//! Feynman-Kac bridge: converts pricing parameters into PDE problems.
//!
//! Provides a ready-made [`PdeProblem1D`] implementation for standard
//! Black-Scholes pricing ([`BlackScholesPde`]) so that pricers don't need to
//! implement the trait from scratch.

use super::boundary::BoundaryCondition;
use super::problem::PdeProblem1D;

/// Vanilla payoff at log-spot `x`.
pub(super) fn vanilla_payoff(x: f64, strike: f64, is_call: bool) -> f64 {
    if !x.is_finite() {
        return f64::NAN;
    }
    // A detached exp(x) can overflow before a representable strike
    // subtraction. Near one, expm1 preserves small signed payoffs.
    let difference = if x > 709. {
        let root = (0.5 * x).exp();
        root.mul_add(root, -strike)
    } else if x.abs() <= 0.5 && (0.5..=2.).contains(&strike) {
        x.exp_m1() - (strike - 1.)
    } else {
        x.exp() - strike
    };
    if is_call {
        difference.max(0.)
    } else {
        (-difference).max(0.)
    }
}

/// Average of the vanilla payoff over the log-spot cell `[x_lo, x_hi]`.
///
/// The exact integral of `max(±(exp(x) - strike), 0)` divided by the cell
/// width, so a strike inside the cell contributes its true weight.
pub(super) fn vanilla_payoff_cell_average(x_lo: f64, x_hi: f64, strike: f64, is_call: bool) -> f64 {
    let kink = strike.ln().clamp(x_lo, x_hi);
    // In-the-money part of the cell: above the kink for a call, below for a put.
    let (from, to) = if is_call { (kink, x_hi) } else { (x_lo, kink) };
    let width = to - from;
    if width == 0.0 {
        return 0.0;
    }
    if to > 709. || width > 700. {
        // Form the mean of exp(x) on the active portion using the upper
        // endpoint, so the exponential ratio never involves exp(width).
        let root = (0.5 * to).exp();
        let average = root.mul_add(root * (-(-width).exp_m1() / width), -strike);
        let active = width / (x_hi - x_lo);
        return if is_call {
            average * active
        } else {
            -average * active
        };
    }
    let spot_integral = from.exp() * width.exp_m1();
    let intrinsic_integral = spot_integral - strike * width;
    let sign = if is_call { 1.0 } else { -1.0 };
    sign * intrinsic_integral / (x_hi - x_lo)
}

/// Far-field condition of a vanilla option at the lower (`upper = false`) or
/// upper edge of the log-spot grid: zero on the deep out-of-the-money side,
/// affine in `S = exp(x)` on the other.
pub(super) fn vanilla_boundary(is_call: bool, upper: bool) -> BoundaryCondition {
    if is_call == upper {
        BoundaryCondition::LinearInExp
    } else {
        BoundaryCondition::Dirichlet(0.0)
    }
}

/// Black-Scholes PDE in log-spot coordinates.
///
/// Solves the PDE for European/American option pricing under constant
/// volatility, risk-free rate, and dividend yield:
///
/// ```text
/// du/dt = 0.5σ² d²u/dx² + (r - q - 0.5σ²) du/dx - r u
/// ```
///
/// where `x = ln(S)` is the log-spot coordinate.
///
/// # Boundary Conditions
///
/// - **Call**: zero at the deep-OTM lower edge and affine in `S = exp(x)`
///   at the upper edge.
/// - **Put**: affine in `S = exp(x)` at the lower edge and zero at the
///   deep-OTM upper edge.
///
/// The affine far field imposes vanishing spot gamma, `u_xx = u_x`, rather
/// than vanishing curvature in the log-spot coordinate.
pub struct BlackScholesPde {
    /// Log-spot diffusion coefficient in inverse model years.
    diffusion: f64,
    /// Risk-free rate (continuous, decimal).
    rate: f64,
    /// Continuous dividend yield (decimal).
    dividend: f64,
    /// Strike price.
    strike: f64,
    /// True for call, false for put.
    is_call: bool,
}

impl BlackScholesPde {
    /// Admit a constant-coefficient vanilla log-spot generator.
    ///
    /// # Arguments
    ///
    /// * `sigma` - Nonnegative annual decimal lognormal volatility.
    /// * `rate` - Signed continuous annual decimal discount rate.
    /// * `dividend` - Signed continuous annual decimal dividend yield.
    /// * `strike` - Positive strike in spot currency units.
    /// * `is_call` - True selects the call payoff, false the put.
    pub fn new(
        sigma: f64,
        rate: f64,
        dividend: f64,
        strike: f64,
        is_call: bool,
    ) -> finstack_quant_core::Result<Self> {
        let diffusion = 0.5 * sigma * sigma;
        if !sigma.is_finite()
            || sigma < 0.
            || !diffusion.is_finite()
            || (sigma > 0. && diffusion == 0.)
            || !(rate - dividend - diffusion).is_finite()
            || !strike.is_finite()
            || strike <= 0.
        {
            return Err(finstack_quant_core::Error::Validation(
                "invalid Black-Scholes PDE coefficients or strike".into(),
            ));
        }
        Ok(Self {
            diffusion,
            rate,
            dividend,
            strike,
            is_call,
        })
    }
}

impl PdeProblem1D for BlackScholesPde {
    fn diffusion(&self, _x: f64, _t: f64) -> f64 {
        self.diffusion
    }

    fn convection(&self, _x: f64, _t: f64) -> f64 {
        self.rate - self.dividend - self.diffusion
    }

    fn reaction(&self, _x: f64, _t: f64) -> f64 {
        -self.rate
    }

    fn terminal_condition(&self, x: f64) -> f64 {
        vanilla_payoff(x, self.strike, self.is_call)
    }

    fn lower_boundary(&self, _t: f64) -> BoundaryCondition {
        vanilla_boundary(self.is_call, false)
    }

    fn upper_boundary(&self, _t: f64) -> BoundaryCondition {
        vanilla_boundary(self.is_call, true)
    }

    fn is_time_homogeneous(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::super::grid::Grid1D;
    use super::super::solver::Solver1D;
    use super::*;

    // Off-line references use QuantLib 1.43 blackFormula with continuous
    // carry and discounting. The log coordinates are fixed market inputs.
    const LOG_SPOT: f64 = 4.605_170_185_988_092;

    #[test]
    fn payoff_and_cell_mean_keep_a_representable_strike_difference() {
        // Decimal values at 100 digits for the extreme call in record 017.
        let option = BlackScholesPde::new(0.2, 0., 0., f64::MAX, true).expect("finite strike");
        let payoff = option.terminal_condition(710.);
        assert!((payoff - 4.363_016_312_993_953e307).abs() < 1e294);
        let mean = vanilla_payoff_cell_average(709.875, 710., f64::MAX, true);
        assert!((mean - 3.023_173_022_081_126_3e307).abs() < 1e294);
        let near = BlackScholesPde::new(0.2, 0., 0., 1., true).expect("unit strike");
        assert_eq!(
            near.terminal_condition(1e-20).to_bits(),
            1e-20_f64.to_bits()
        );
    }

    #[test]
    fn payoff_cell_average_integrates_the_kink_exactly() {
        // Exact exponential integrals computed with 50-digit decimal arithmetic.
        for (lo, hi, call, put) in [
            (
                4.705_170_185_988_091,
                4.905_170_185_988_091,
                22.343_944_750_177_74,
                0.,
            ),
            (
                4.305_170_185_988_091,
                4.505_170_185_988_092,
                0.,
                17.990_401_322_879_147,
            ),
            (
                4.585_170_185_988_091,
                4.635_170_185_988_091,
                0.909_067_907_033_711_2,
                0.397_346_613_510_604_46,
            ),
        ] {
            assert!((vanilla_payoff_cell_average(lo, hi, 100., true) - call).abs() < 1e-11);
            assert!((vanilla_payoff_cell_average(lo, hi, 100., false) - put).abs() < 1e-11);
        }
    }

    #[test]
    fn bs_call_pde_vs_analytical() {
        let k = 100.0;
        let r = 0.05;
        let q = 0.02;
        let sigma = 0.2;
        let t = 1.0;

        let exact = 9.227_005_508_154_061;

        let pde = BlackScholesPde::new(sigma, r, q, k, true).expect("valid model");

        let x_min = 0.0; // ~4.5 standard deviations
        let x_max = 6.214_608_098_422_191;
        let grid = Grid1D::sinh_concentrated(x_min, x_max, 301, LOG_SPOT, 0.1).expect("valid grid");
        let solver = Solver1D::builder()
            .grid(grid)
            .crank_nicolson(300)
            .build()
            .expect("valid solver");

        let solution = solver
            .solve(&pde, t)
            .expect("Crank-Nicolson solve on the admitted grid");
        let computed = solution.interpolate(LOG_SPOT).expect("within domain");

        let rel_error = (computed - exact).abs() / exact;
        assert!(
            rel_error < 0.001,
            "BS call PDE error: computed={computed:.6}, exact={exact:.6}, rel_err={rel_error:.6e}"
        );
    }

    #[test]
    fn bs_put_pde_vs_analytical() {
        let k = 110.0;
        let r = 0.05;
        let q = 0.0;
        let sigma = 0.25;
        let t = 0.5;

        let exact = 11.509_872_716_076_657;

        let pde = BlackScholesPde::new(sigma, r, q, k, false).expect("valid model");

        let x_min = 0.0;
        let x_max = 6.214_608_098_422_191;
        let grid = Grid1D::sinh_concentrated(x_min, x_max, 301, LOG_SPOT, 0.1).expect("valid grid");
        let solver = Solver1D::builder()
            .grid(grid)
            .crank_nicolson(300)
            .build()
            .expect("valid solver");

        let solution = solver
            .solve(&pde, t)
            .expect("Crank-Nicolson solve on the admitted grid");
        let computed = solution.interpolate(LOG_SPOT).expect("within domain");

        let rel_error = (computed - exact).abs() / exact;
        assert!(
            rel_error < 0.001,
            "BS put PDE error: computed={computed:.6}, exact={exact:.6}, rel_err={rel_error:.6e}"
        );
    }

    #[test]
    fn bs_pde_values_on_each_side_of_atm() {
        let k = 100.0;
        let r = 0.05;
        let q = 0.0;
        let sigma = 0.2;
        let t = 1.0;

        let pde = BlackScholesPde::new(sigma, r, q, k, true).expect("valid model");

        let x_min = 0.0;
        let x_max = 6.214_608_098_422_191;
        let grid = Grid1D::sinh_concentrated(x_min, x_max, 301, LOG_SPOT, 0.1).expect("valid grid");
        let solver = Solver1D::builder()
            .grid(grid)
            .crank_nicolson(300)
            .build()
            .expect("valid solver");

        let solution = solver
            .solve(&pde, t)
            .expect("Crank-Nicolson solve on the admitted grid");

        // The production PDE solution exposes prices at log-spot coordinates.
        // Check all three prices independently at the original delta stencil.
        for (log_spot, premium) in [
            (4.595_170_185_988_092, 9.826_297_782_739_108),
            (LOG_SPOT, 10.450_583_572_185_577),
            (4.615_170_185_988_092, 11.099_995_957_789_549),
        ] {
            assert!(
                (solution.interpolate(log_spot).expect("within domain") - premium).abs() < 0.01
            );
        }
    }

    #[test]
    fn convection_dominated_calls_are_nonnegative_and_converge_under_refinement() {
        // Centered convection previously returned -0.085976 and -0.225921
        // for these two finite, positive-volatility vanilla calls.
        // The monotone fallback restores positivity but adds O(h) diffusion:
        // the production 200/100 mesh alone does not resolve these nearly
        // deterministic OTM payoffs. Require convergence as both grids refine.
        for (spot, dividend, lo, hi, log_spot, exact, upper) in [
            (
                109.7,
                0.10,
                4.500_170_185_988_091,
                4.802_749_367_281_185,
                4.697_749_367_281_185,
                7.552_678_912_941_599e-16,
                99.260_664_758_544_76,
            ),
            (
                126.,
                0.25,
                4.350_170_185_988_092,
                5.091_281_906_951_478,
                4.836_281_906_951_478,
                3.713_802_454_789_084_5e-82,
                98.128_898_666_997_02,
            ),
        ] {
            let strike = 100.;
            let sigma = 0.001;
            let problem =
                BlackScholesPde::new(sigma, 0.0, dividend, strike, true).expect("valid model");
            let mut errors = Vec::new();
            for (nodes, steps) in [(200, 100), (400, 200), (800, 400)] {
                let grid = Grid1D::sinh_concentrated(lo, hi, nodes, LOG_SPOT, 0.1)
                    .expect("fixed production domain");
                let solution = Solver1D::builder()
                    .grid(grid)
                    .damped_crank_nicolson(4, steps)
                    .build()
                    .expect("solver")
                    .solve(&problem, 1.0)
                    .expect("convection-dominated solve");
                let price = solution.interpolate(log_spot).expect("within domain");
                assert!(
                    price >= 0.0 && price <= upper,
                    "call value {price} violates bounds for S={spot}, q={dividend}, nodes={nodes}"
                );
                errors.push((price - exact).abs());
            }
            assert!(errors.windows(2).all(|pair| pair[1] < pair[0]));
            assert!(errors[2] < errors[0] / 4.0, "mesh errors {errors:?}");
            assert!(
                errors[2] < 0.1,
                "800-node error exceeds 10 basis points of strike: {errors:?}"
            );
        }
    }

    #[test]
    fn log_spot_far_field_converges_to_deep_itm_call_value() {
        // At this strike the entire upper half of the domain is effectively
        // linear in S. Linear extrapolation in ln(S) left a >1 unit bias even
        // with 1,001 nodes; refining the mesh could not correct it.
        let exact = 99.048_770_575_499_29;
        let problem = BlackScholesPde::new(0.5, 0.05, 0.0, 1.0, true).expect("valid model");
        let mut errors = Vec::new();
        for nodes in [101, 401] {
            let grid = Grid1D::uniform(-4.605_170_185_988_091, 5.298_317_366_548_036, nodes)
                .expect("fixed log-spot domain");
            let solution = Solver1D::builder()
                .grid(grid)
                .damped_crank_nicolson(4, 1000)
                .build()
                .expect("solver")
                .solve(&problem, 1.0)
                .expect("deep ITM solve");
            errors.push((solution.interpolate(LOG_SPOT).expect("within domain") - exact).abs());
        }
        assert!(errors[1] < 0.03, "fine-grid price error {}", errors[1]);
        assert!(errors[1] < errors[0] / 4.0, "mesh errors {errors:?}");
    }
}
