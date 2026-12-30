//! Log densities and conditional child CDFs for simplified pair copulas.
//!
//! The root is the conditioning variable. Rotations reflect one or both input margins and a
//! reflected child also reverses the output probability, preserving the original target
//! orientation.

use super::mixed::VineFamily;
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary::{exp, expm1, log, log1p},
        special_functions::{
            norm_cdf, standard_normal_inv_cdf, student_t_cdf, student_t_inv_cdf,
            student_t_log_normalizer,
        },
        summation::log_add_exp,
    },
};

impl VineFamily {
    pub(super) fn bounds(self) -> Option<(f64, f64)> {
        use VineFamily::*;
        match self {
            Independence => None,
            Gaussian | StudentT => Some((-0.999, 0.999)),
            Clayton | Clayton90 | Clayton180 | Clayton270 => Some((0., 30.)),
            Gumbel | Gumbel90 | Gumbel180 | Gumbel270 => Some((1., 30.)),
            Frank => Some((-35., 35.)),
        }
    }
}

// Transform each observation just once per family for the parameter search.
pub(super) enum Pair {
    Normal {
        x: f64,
        y: f64,
    },
    Student {
        x: f64,
        y: f64,
        df: f64,
        offset: f64,
    },
    Clayton {
        x: f64,
        y: f64,
        flip: bool,
    },
    Gumbel {
        x: f64,
        y: f64,
        flip: bool,
    },
    Frank {
        u: f64,
        v: f64,
    },
}

impl Pair {
    pub(super) fn new(f: VineFamily, u: f64, v: f64, df: Option<f64>) -> Result<Self> {
        use VineFamily::*;
        let flip = matches!(f, Clayton180 | Clayton270 | Gumbel180 | Gumbel270);
        let x = if matches!(f, Clayton90 | Clayton180 | Gumbel90 | Gumbel180) {
            -log1p(-u)
        } else {
            -log(u)
        };
        let y = if flip { -log1p(-v) } else { -log(v) };
        Ok(match f {
            Gaussian => Self::Normal {
                x: standard_normal_inv_cdf(u)?,
                y: standard_normal_inv_cdf(v)?,
            },
            StudentT => {
                let df = df.ok_or_else(|| Error::Validation("Missing student_df".into()))?;
                let x = student_t_inv_cdf(u, df)?;
                let y = student_t_inv_cdf(v, df)?;
                // Ratio of the conditional t_(df+1) density to the marginal t_df density.
                let offset = student_t_log_normalizer(df + 1.)? - student_t_log_normalizer(df)?
                    + 0.5 * (df + 1.) * log1p(y * y / df);
                Self::Student { x, y, df, offset }
            }
            Clayton | Clayton90 | Clayton180 | Clayton270 => Self::Clayton { x, y, flip },
            Gumbel | Gumbel90 | Gumbel180 | Gumbel270 => Self::Gumbel { x, y, flip },
            Frank => Self::Frank { u, v },
            Independence => {
                return Err(Error::Validation(
                    "Independence has no fitted parameter".into(),
                ));
            }
        })
    }

    pub(super) fn log_density(&self, p: f64) -> f64 {
        match *self {
            Self::Normal { x, y } => {
                let s = (1. - p) * (1. + p);
                let e = y - p * x;
                0.5 * (y * y - e * e / s - log(s))
            }
            Self::Student { x, y, df, offset } => {
                let s = (1. - p) * (1. + p) * (df + x * x) / (df + 1.);
                let e = y - p * x;
                offset - 0.5 * (log(s) + (df + 2.) * log1p(e * e / (s * (df + 1.))))
            }
            Self::Clayton { x, y, .. } => {
                if p == 0. {
                    return 0.;
                }
                log1p(p) + (1. + p) * (x + y) - (2. + 1. / p) * clayton(x, y, p)
            }
            Self::Gumbel { x, y, .. } => {
                if p <= 1. {
                    return 0.;
                }
                let r = gumbel(x, y, p);
                x + y - r + (p - 1.) * (log(x) + log(y) - 2. * log(r)) + log1p((p - 1.) / r)
            }
            Self::Frank { u, v } => {
                if p == 0. {
                    return 0.;
                }
                let (a, t, _, den) = frank(u, v, p);
                log(t) + log(-expm1(-t)) - t * (a + v) - 2. * log(den)
            }
        }
    }

    pub(super) fn conditional(&self, p: f64) -> Result<f64> {
        match *self {
            Self::Normal { x, y } => norm_cdf((y - p * x) / ((1. - p) * (1. + p)).sqrt()),
            Self::Student { x, y, df, .. } => student_t_cdf(
                (y - p * x) / ((1. - p) * (1. + p) * (df + x * x) / (df + 1.)).sqrt(),
                df + 1.,
            ),
            Self::Clayton { x, y, flip } => {
                let log_h = if p == 0. {
                    -y
                } else {
                    (1. + 1. / p) * (p * x - clayton(x, y, p))
                };
                reflected(log_h, flip)
            }
            Self::Gumbel { x, y, flip } => {
                let r = gumbel(x, y, p);
                reflected(x - r + (p - 1.) * (log(x) - log(r)), flip)
            }
            Self::Frank { u, v } => {
                if p == 0. {
                    return Ok(v);
                }
                let (_, _, num, den) = frank(u, v, p);
                Ok(num / den)
            }
        }
    }
}

fn reflected(log_h: f64, flip: bool) -> Result<f64> {
    if !log_h.is_finite() || log_h > 1e-12 {
        return Err(Error::Computation(
            "Unresolved copula log probability".into(),
        ));
    }
    let h = log_h.min(0.);
    Ok(if flip { -expm1(h) } else { exp(h) })
}

// log(exp(p*x) + exp(p*y) - 1), including the near-independence limit.
fn clayton(x: f64, y: f64, p: f64) -> f64 {
    let hi = p * x.max(y);
    let lo = p * x.min(y);
    hi + log1p(exp(lo - hi) * (-expm1(-lo)))
}

fn gumbel(x: f64, y: f64, p: f64) -> f64 {
    let hi = x.max(y);
    hi * exp(log_add_exp(0., p * (log(x.min(y)) - log(hi))) / p)
}

// Negative Frank is positive Frank with the root reflected. Keep both
// summands of the denominator positive even for strong dependence.
fn frank(u: f64, v: f64, p: f64) -> (f64, f64, f64, f64) {
    let a = if p < 0. { 1. - u } else { u };
    let t = p.abs();
    let num = exp(-t * a) * (-expm1(-t * v));
    let den = num + exp(-t * v) * (-expm1(-t * (1. - v)));
    (a, t, num, den)
}
