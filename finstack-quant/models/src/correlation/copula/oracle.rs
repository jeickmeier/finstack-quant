//! Factor-space expectations computed independently of the copulas, used by
//! the copula unit tests as a quadrature reference.

use finstack_quant_core::Result;
use finstack_quant_core::math::integration::GaussHermiteQuadrature;

/// `E[f(Z_1, ..., Z_n)]` over `n` independent standard normals, with an
/// `order`-point Gauss-Hermite rule in every dimension.
pub(crate) fn normals(n: usize, order: usize, f: &dyn Fn(&[f64]) -> Result<f64>) -> Result<f64> {
    fn nest(
        rule: &GaussHermiteQuadrature,
        f: &dyn Fn(&[f64]) -> Result<f64>,
        scratch: &mut Vec<f64>,
        n: usize,
    ) -> Result<f64> {
        if scratch.len() == n {
            return f(scratch);
        }
        rule.integrate(|z| {
            scratch.push(z);
            let value = nest(rule, f, scratch, n);
            scratch.pop();
            value
        })
    }
    let rule = GaussHermiteQuadrature::new(order)?;
    nest(&rule, f, &mut Vec::with_capacity(n), n)
}

/// `E[f(Z, W)]` for the Student-t factors: `Z ~ N(0, 1)` by 20-point
/// Gauss-Hermite and the shared scale `W ~ Gamma(ν/2, ν/2)` by the
/// `mixing_order`-point rule of `StudentTCopula::mixing_quadrature`. The
/// integrand receives `[z, w]` and returns a pair.
pub(crate) fn student_t_pair(
    nu: f64,
    mixing_order: u8,
    f: &super::FactorPairIntegrand<'_>,
) -> Result<(f64, f64)> {
    let rule = GaussHermiteQuadrature::new(20)?;
    let inv_sqrt_pi = 1.0 / std::f64::consts::PI.sqrt();
    let (mut first, mut second) = (0.0, 0.0);
    for (scale, scale_weight) in super::StudentTCopula::mixing_quadrature(nu, mixing_order)? {
        for (&z, &hermite_weight) in rule.get_points().iter().zip(rule.get_weights()) {
            let (a, b) = f(&[std::f64::consts::SQRT_2 * z, scale])?;
            let weight = hermite_weight * inv_sqrt_pi * scale_weight;
            first += weight * a;
            second += weight * b;
        }
    }
    Ok((first, second))
}

/// Scalar form of [`student_t_pair`] with the default 20-point scale rule.
pub(crate) fn student_t(nu: f64, f: &dyn Fn(&[f64]) -> Result<f64>) -> Result<f64> {
    student_t_pair(nu, 20, &|factors| Ok((f(factors)?, 0.0))).map(|pair| pair.0)
}
