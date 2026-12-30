//! Validate reduced forms before forming impulse and rotation operators.
//!
//! Each accepted factor must reproduce the input covariance. Compute
//! responses from that factor before updating the extrema, preserving one
//! whole candidate as the reported path even under set identification.

use super::{
    IdentificationFit, IdentificationMethod, IdentificationSpec, proxy, restrictions, system,
};
use crate::{check_finite, check_names, check_work, check_workspace, series::var};
use finstack_quant_core::{Error, Result};
use nalgebra::DMatrix;

pub(super) fn invalid(reason: &str) -> Error {
    Error::Validation(reason.into())
}

pub(super) fn flat(m: &DMatrix<f64>) -> Vec<f64> {
    m.transpose().as_slice().to_vec()
}

fn factor(s: &DMatrix<f64>) -> Result<DMatrix<f64>> {
    check_finite(s.iter())?;
    s.clone().cholesky().map(|c| c.l()).ok_or_else(|| {
        invalid("structural identification requires positive definite innovation covariance")
    })
}

pub(super) struct Model<'a> {
    pub input: &'a IdentificationSpec,
    pub k: usize,
    pub chol: DMatrix<f64>,
    pub sigma: DMatrix<f64>,
    pub ma: Vec<DMatrix<f64>>,
    pub lags: Vec<DMatrix<f64>>,
}

impl<'a> Model<'a> {
    fn new(input: &'a IdentificationSpec) -> Result<Self> {
        let spec = &input.spec;
        let k = spec.names.len();
        let l = spec.lags;
        let h = spec.horizon;
        let width = k.saturating_mul(l);
        if k == 0
            || k > 128
            || l == 0
            || width > 1024
            || input.coefficients.len() != k * (width + usize::from(spec.intercept))
            || input.covariance.len() != k * k
        {
            return Err(invalid(
                "invalid structural VAR dimensions, lag coefficients or covariance",
            ));
        }
        let cells = h.saturating_add(1).saturating_mul(k * k);
        let obs = input.innovations.as_deref().unwrap_or_default();
        if input.innovations.is_some() && (obs.is_empty() || !obs.len().is_multiple_of(k)) {
            return Err(invalid("innovations require complete date rows"));
        }
        if let Some(periods) = &input.periods
            && (obs.is_empty()
                || periods.len() != obs.len() / k
                || periods
                    .windows(2)
                    .any(|w| w[0].checked_add(1) != Some(w[1])))
        {
            return Err(invalid(
                "periods must be consecutive and aligned with innovation rows",
            ));
        }
        // Reserve matrix storage, per-horizon matrix headers, returned paths and
        // any pointwise confidence sets before running the shared VAR recursion.
        let aux = match &input.method {
            IdentificationMethod::Proxy { .. } => {
                (h.saturating_add(1)).saturating_mul(k).saturating_mul(16)
            }
            IdentificationMethod::Rotations { restrictions, .. } => {
                restrictions.len().saturating_mul(18)
            }
            _ => 0,
        };
        check_workspace(
            cells
                .saturating_mul(10)
                .saturating_add(h.saturating_mul(12))
                .saturating_add(aux)
                .saturating_add(obs.len().saturating_mul(5))
                .saturating_add(width * width * 4),
        )?;
        check_work(cells.saturating_mul(width), "structural response recursion")?;
        check_names(&spec.names, false)?;
        check_finite(
            input
                .coefficients
                .iter()
                .chain(&input.covariance)
                .chain(obs),
        )?;
        let sigma = DMatrix::from_row_slice(k, k, &input.covariance);
        for i in 0..k {
            for j in 0..i {
                if (sigma[(i, j)] - sigma[(j, i)]).abs()
                    > 64. * f64::EPSILON * sigma[(i, i)].abs().sqrt() * sigma[(j, j)].abs().sqrt()
                {
                    return Err(invalid("innovation covariance must be symmetric"));
                }
            }
        }
        let chol = factor(&sigma)?;
        let p = usize::from(spec.intercept);
        let lags = (0..l)
            .map(|lag| {
                DMatrix::from_fn(k, k, |i, j| {
                    input.coefficients[i * (width + p) + p + lag * k + j]
                })
            })
            .collect();
        let ma = var::responses(&input.coefficients, &DMatrix::identity(k, k), spec)?
            .chunks_exact(k * k)
            .map(|slice| DMatrix::from_row_slice(k, k, slice))
            .collect();
        Ok(Self {
            input,
            k,
            chol,
            sigma,
            ma,
            lags,
        })
    }

    pub(super) fn stationary(&self) -> Result<()> {
        let spec = &self.input.spec;
        check_work(
            (self.k * spec.lags).saturating_pow(3),
            "structural VAR stability",
        )?;
        let radius = var::companion_radius(&self.input.coefficients, &self.input.covariance, spec)?;
        if !radius.is_finite() || radius >= var::ROOT_LIMIT {
            return Err(invalid(
                "long-run and spectral restrictions require stationary VAR dynamics",
            ));
        }
        Ok(())
    }

    pub(super) fn long_run(&self) -> Result<DMatrix<f64>> {
        self.stationary()?;
        let mut polynomial = DMatrix::identity(self.k, self.k);
        for lag in &self.lags {
            polynomial -= lag;
        }
        let multiplier = polynomial
            .try_inverse()
            .ok_or_else(|| invalid("singular long-run lag polynomial"))?;
        check_finite(multiplier.iter())?;
        Ok(multiplier)
    }

    fn whiten(&self, impact: &DMatrix<f64>) -> Result<DMatrix<f64>> {
        check_finite(impact.iter())?;
        let q = self
            .chol
            .solve_lower_triangular(impact)
            .ok_or_else(|| invalid("unresolved impact factor"))?;
        let discrepancy = q.transpose() * &q - DMatrix::identity(self.k, self.k);
        if discrepancy.iter().any(|v| !v.is_finite() || v.abs() > 1e-8) {
            return Err(invalid(
                "impact factor must reproduce the supplied innovation covariance",
            ));
        }
        Ok(q)
    }
}

/// Identify one-standard-deviation structural innovations in an ordered reduced-form VAR.
///
/// All coefficient, covariance and response axes follow [`crate::VarFit`]. Only
/// the target column of a proxy or maximum-share fit has identifying content.
/// The other orthogonal directions complete the factor for variance accounting.
///
/// Choose Cholesky when variables earlier in the ordering cannot react
/// within the period to later shocks. Long-run restrictions instead
/// constrain cumulative responses in a stable system. Use rotations for
/// joint signs and exclusions, or a proxy when an instrument is relevant
/// for one shock and excluded from the others. Variance maximization
/// selects a direction by objective alone.
///
/// # Arguments
///
/// * `spec` - [`crate::IdentificationSpec`] combines a reduced form with the
///   assumption used to choose its structural factor. For k ordered series
///   and p positive lags, supply k equation rows, each containing the optional
///   intercept followed by p blocks of k slopes, most recent lag first.
///   Flatten the positive definite k × k innovation covariance by row in
///   the same units and series order. Use horizon zero for impact alone.
///   A proxy or historical restriction requires complete innovation rows
///   after lag conditioning. Match dates to `periods` when supplied, otherwise
///   use zero-based innovation row indices.
///
/// # Returns
///
/// [`crate::IdentificationFit`] stores the first retained factor and its
/// complete path, plus all candidate factors and coordinatewise extrema.
/// Under soft signs the first factor minimizes the retained penalty.
/// Extrema describe sampled rotations and have no coverage probability.
///
/// # References
///
/// - Arias, Rubio-Ramírez and Waggoner (2014), [Inference Based on SVARs Identified with Sign and Zero Restrictions: Theory and Applications](https://www.federalreserve.gov/pubs/ifdp/2014/1100/default.htm),
///   for the sequential nullspace construction. The soft-sign option ranks proposals.
/// - Montiel Olea, Stock and Watson (2021), [Inference in Structural Vector Autoregressions identified with an external instrument](https://doi.org/10.1016/j.jeconom.2020.05.014),
///   for weak-proxy inversion. Here the lag coefficients are held fixed.
///
/// # Examples
///
/// Identify a recursively ordered output and rate system. Placing output
/// first excludes an immediate output effect of the rate shock.
///
/// ```
/// use finstack_quant_econ::{IdentificationMethod, IdentificationSpec, VarSpec, identify};
///
/// let fit = identify(&IdentificationSpec {
///     spec: VarSpec {
///         names: vec!["output".into(), "rate".into()], lags: 1, intercept: false, horizon: 1,
///     },
///     coefficients: vec![0.4, 0.2, 0., 0.5],
///     covariance: vec![4., 2., 2., 2.],
///     innovations: None, periods: None, method: IdentificationMethod::Cholesky,
/// })?;
/// assert_eq!(fit.impacts.len(), 1);
/// assert_eq!(fit.responses.len(), 8);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # Errors
///
/// Rejects invalid dimensions or restrictions, failed identification, exhausted
/// rotation budgets, singular covariance and divergent long-run calculations.
pub fn identify(spec: &IdentificationSpec) -> Result<IdentificationFit> {
    use IdentificationMethod::*;
    let m = Model::new(spec)?;
    let k = m.k;
    let mut out = IdentificationFit {
        names: spec.spec.names.clone(),
        method: spec.method.clone(),
        impact: vec![],
        scales: vec![1.; k],
        impacts: vec![],
        rotations: vec![],
        responses: vec![],
        lower: vec![],
        upper: vec![],
        attempts: 1,
        rejections: vec![],
        penalties: vec![],
        a: None,
        b: None,
        share: None,
        proxy: None,
    };
    let candidates = match &spec.method {
        Cholesky => vec![m.chol.clone()],
        Supplied { impact } => {
            if impact.len() != k * k {
                return Err(invalid("supplied impact must be square"));
            }
            vec![DMatrix::from_row_slice(k, k, impact)]
        }
        LongRun => {
            let t = m.long_run()?;
            let cumulative = factor(&(&t * &m.sigma * t.transpose()))?;
            vec![
                t.lu()
                    .solve(&cumulative)
                    .ok_or_else(|| invalid("singular long-run transformation"))?,
            ]
        }
        System { a, b } => {
            let (impact, sa, sb) = system::solve(&m, a.as_deref(), b.as_deref())?;
            out.a = Some(flat(&sa));
            out.b = Some(flat(&sb));
            vec![impact]
        }
        Rotations {
            restrictions,
            draws,
            budget,
            seed,
            uhlig,
        } => restrictions::search(&m, restrictions, *draws, *budget, *seed, *uhlig, &mut out)?,
        Proxy {
            instrument,
            target,
            level,
        } => {
            let (impact, diagnostics) = proxy::identify_proxy(&m, instrument, *target, *level)?;
            out.proxy = Some(diagnostics);
            vec![impact]
        }
        HorizonShare {
            target,
            zero_impact,
            ..
        }
        | FrequencyShare {
            target,
            zero_impact,
            ..
        } => {
            let (impact, share) = system::maximize(&m, *target, *zero_impact)?;
            out.share = Some(share);
            vec![impact]
        }
    };
    for impact in candidates {
        let q = m.whiten(&impact)?;
        let responses: Vec<_> = m.ma.iter().flat_map(|a| flat(&(a * &impact))).collect();
        check_finite(&responses)?;
        if out.impact.is_empty() {
            out.impact = flat(&impact);
            out.lower = responses.clone();
            out.upper = responses.clone();
            out.responses = responses;
        } else {
            for ((lo, hi), r) in out.lower.iter_mut().zip(&mut out.upper).zip(responses) {
                *lo = lo.min(r);
                *hi = hi.max(r);
            }
        }
        out.impacts.push(flat(&impact));
        out.rotations.push(flat(&q));
    }
    Ok(out)
}
