//! Forward-normalized log laws in cash (put) and reflected share (call) coordinates.

use super::{invalid_input, numerical};
use finstack_quant_core::Result;

pub(super) enum Law {
    Gaussian {
        variance: f64,
    },
    Merton {
        variance: f64,
        intensity: f64,
        mean: f64,
        jump_var: f64,
    },
    VarianceGamma {
        shape: f64,
        a: f64,
        b: f64,
        carry: f64,
    },
}

fn exp_remainder(x: f64) -> f64 {
    if x.abs() < 1e-4 {
        x * x * (0.5 + x * (1.0 / 6.0 + x * (1.0 / 24.0 + x / 120.0)))
    } else {
        x.exp_m1() - x
    }
}

impl Law {
    pub(super) fn merton(
        t: f64,
        sigma: f64,
        mu: f64,
        jump_sigma: f64,
        lambda: f64,
        call: bool,
    ) -> Result<Self> {
        if ![sigma, jump_sigma, lambda]
            .iter()
            .all(|x| x.is_finite() && *x >= 0.0)
            || !mu.is_finite()
        {
            return Err(invalid_input(
                "Merton requires nonnegative finite volatilities and lambda (jump intensity) and finite mean",
            ));
        }
        let variance = (sigma * t.sqrt()).powi(2);
        if sigma > 0.0 && t > 0.0 && variance == 0.0 {
            return Err(numerical("positive Merton variance is unrepresentable"));
        }
        if lambda == 0.0 || (mu == 0.0 && jump_sigma == 0.0) || t == 0.0 {
            return Ok(Self::Gaussian { variance });
        }
        let jump_var = jump_sigma * jump_sigma;
        if jump_sigma > 0.0 && (jump_var == 0.0 || !jump_var.is_finite()) {
            return Err(numerical("Merton positive jump variance unrepresentable"));
        }
        let mean = if call { -(mu + jump_var) } else { mu };
        let intensity = if call {
            (lambda.ln() + t.ln() + mu + 0.5 * jump_var).exp()
        } else {
            lambda * t
        };
        if !intensity.is_finite() || intensity <= 0.0 || !mean.is_finite() {
            return Err(numerical("Merton tilted jump law is unrepresentable"));
        }
        Ok(Self::Merton {
            variance,
            intensity,
            mean,
            jump_var,
        })
    }

    pub(super) fn vg(t: f64, sigma: f64, theta: f64, nu: f64, call: bool) -> Result<Self> {
        if !sigma.is_finite() || sigma <= 0.0 || !nu.is_finite() || nu <= 0.0 || !theta.is_finite()
        {
            return Err(invalid_input(
                "VG requires finite positive sigma and nu and finite theta",
            ));
        }
        let theta_clock = nu * theta;
        let half_var = (0.5 * nu * sigma) * sigma;
        let d = (-0.5 * nu * sigma).mul_add(sigma, (-nu).mul_add(theta, 1.0));
        if !d.is_finite() {
            return Err(numerical("VG forward moment arithmetic unresolved"));
        }
        if d <= 0.0 {
            return Err(invalid_input("VG forward moment must exist"));
        }
        if !theta_clock.is_finite() || !half_var.is_finite() || half_var <= 0.0 {
            return Err(numerical(
                "VG transformed drift or variance is unrepresentable",
            ));
        }
        let denom = if call { d } else { 1.0 };
        let shape = t / nu;
        let a = if call {
            -(theta_clock + 2.0 * half_var) / denom
        } else {
            theta_clock
        };
        let b = half_var / denom;
        let shift = -theta_clock - half_var;
        let log_d = if shift.abs() < 0.5 {
            shift.ln_1p()
        } else {
            d.ln()
        };
        let carry = if call { -log_d } else { log_d };
        Ok(Self::VarianceGamma { shape, a, b, carry })
    }

    pub(super) fn cumulants(&self) -> (f64, f64, f64) {
        match *self {
            Self::Gaussian { variance } => (-variance / 2.0, variance, 0.0),
            Self::Merton {
                variance,
                intensity,
                mean,
                jump_var,
            } => (
                -0.5 * variance
                    - intensity * (0.5 * jump_var + exp_remainder(mean + 0.5 * jump_var)),
                variance + intensity * (mean * mean + jump_var),
                intensity
                    * (mean.powi(4) + 6.0 * mean * mean * jump_var + 3.0 * jump_var * jump_var),
            ),
            Self::VarianceGamma { shape, a, b, carry } => (
                shape * (carry + a),
                shape * (a * a + 2.0 * b),
                shape * (6.0 * a.powi(4) + 24.0 * a * a * b + 12.0 * b * b),
            ),
        }
    }

    pub(super) fn deterministic(&self) -> bool {
        matches!(self, Self::Gaussian { variance } if *variance == 0.0)
    }

    pub(super) fn constant_payoff(&self, kink: f64) -> bool {
        if let Self::Merton {
            variance: 0.0,
            intensity,
            mean,
            jump_var: 0.0,
        } = *self
        {
            let endpoint = -intensity * mean.exp_m1();
            return (mean > 0.0 && kink <= endpoint) || (mean < 0.0 && kink >= endpoint);
        }
        false
    }

    pub(super) fn moment_domain(&self, p: f64) -> bool {
        match *self {
            Self::VarianceGamma { a, b, .. } => 1.0 - a.abs() * p - b * p * p > 0.0,
            _ => true,
        }
    }

    pub(super) fn centered_log_moment(&self, p: f64) -> f64 {
        match *self {
            Self::Gaussian { variance } => 0.5 * variance * p * p,
            Self::Merton {
                variance,
                intensity,
                mean,
                jump_var,
            } => {
                0.5 * (variance + intensity * jump_var) * p * p
                    + intensity * exp_remainder(mean * p + 0.5 * jump_var * p * p)
            }
            Self::VarianceGamma { shape, a, b, .. } => {
                let quadratic = b * p * p;
                let y = a * p + quadratic;
                let remainder = if y.abs() < 1e-4 {
                    y * y * (0.5 + y * (1.0 / 3.0 + y * (0.25 + y * 0.2)))
                } else {
                    -(-y).ln_1p() - y
                };
                shape * (remainder + quadratic)
            }
        }
    }

    pub(super) fn log_envelope(&self, u: f64) -> f64 {
        match *self {
            Self::Gaussian { variance } | Self::Merton { variance, .. } => -0.5 * variance * u * u,
            Self::VarianceGamma { shape, b, .. } => -shape * (b * u * u).ln_1p(),
        }
    }

    pub(super) fn centered_transform(&self, u: f64) -> (f64, f64) {
        match *self {
            Self::Gaussian { variance } => (-0.5 * variance * u * u, 0.0),
            Self::Merton {
                variance,
                intensity,
                mean,
                jump_var,
            } => {
                let d = mean * u;
                let a = -0.5 * jump_var * u * u;
                let sine_remainder = if d.abs() < 1e-3 {
                    let d2 = d * d;
                    d * d2 * (-1.0 / 6.0 + d2 * (1.0 / 120.0 - d2 / 5040.0))
                } else {
                    d.sin() - d
                };
                (
                    -0.5 * variance * u * u
                        + intensity * (a.exp_m1() - 2.0 * a.exp() * (0.5 * d).sin().powi(2)),
                    intensity * (a.exp() * sine_remainder + d * a.exp_m1()),
                )
            }
            Self::VarianceGamma { shape, a, b, .. } => {
                let x = b * u * u;
                let d = a * u;
                let y = d / (1.0 + x);
                let atan_remainder = if y.abs() < 1e-3 {
                    let y2 = y * y;
                    y * y2 * (-1.0 / 3.0 + y2 * (1.0 / 5.0 - y2 / 7.0))
                } else {
                    y.atan() - y
                };
                (
                    -shape * (x.ln_1p() + 0.5 * (y * y).ln_1p()),
                    shape * (atan_remainder - y * x),
                )
            }
        }
    }
}
