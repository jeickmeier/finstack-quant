//! Finite moving-average representations, with contemporaneous covariance per draw.
//!
//! Solve for the shift response to each innovation before forming second
//! moments. Historical convolution uses averaged impulse paths, whereas
//! covariances average the second moments computed within each draw.
use super::{
    adapters::{slot, transform},
    kernel::*,
    types::*,
};
use crate::{check_finite, check_work, check_workspace};
use finstack_quant_core::Result;

pub(super) fn evaluate(
    s: &CounterfactualSpec,
    kernel: &Kernel,
    reference: &Mat,
    w: &WoldSpec,
) -> Result<PolicyMoments> {
    if s.lower.is_some() || s.upper.is_some() {
        return Err(invalid(
            "bounded policies have no global linear Wold representation",
        ));
    }
    let o = s.outcomes.len();
    let n = s.baseline.len();
    let k = s.instruments.len();
    let q = w
        .draws
        .first()
        .ok_or_else(|| invalid("missing Wold draws"))?
        .covariance
        .len();
    let signals = w.signals.as_ref().map_or(0, Vec::len);
    guard(n.max(k).max(q).max(signals), w.draws.len())?;
    let total = w.draws.iter().map(|d| d.weight).sum::<f64>();
    if q == 0 || !total.is_finite() || w.draws.iter().any(|d| d.weight <= 0.) {
        return Err(invalid("invalid Wold mass or innovation dimension"));
    }
    let signals = w
        .signals
        .as_ref()
        .map(|x| matrix(x, x.len(), q))
        .transpose()?;
    if signals.as_ref().is_some_and(Mat::is_empty) {
        return Err(invalid("empty signal operator"));
    }
    let mut baseline = Mat::zeros(o, o);
    let mut covariance = Mat::zeros(o, o);
    let mut history = None;
    let mut prior = Mat::zeros(n, q);
    let mut impact = Mat::zeros(n, q);
    let mut sufficiency_error = None;
    for draw in &w.draws {
        let mass = draw.weight / total;
        let sigma = matrix(&draw.covariance, q, q)?;
        let factor = root(&sigma)?.transpose();
        let b = matrix(&draw.impulses, n, q)?;
        let response = draw
            .responses
            .as_ref()
            .map(|r| transform(s, matrix(r, n, k)?))
            .transpose()?;
        let r = response.as_ref().unwrap_or(reference);
        let shifts = kernel.innovation(r, &b)?;
        if let Some(signal) = &signals {
            let available = (signal * &factor).transpose();
            let required = (&shifts * &factor).transpose();
            let (coef, _) = projection(&available, &required)?;
            let error = (available * coef - required).amax();
            sufficiency_error = Some(f64::max(error, sufficiency_error.unwrap_or(0.)));
        }
        let alt = &b + r * shifts;
        for t in 0..s.dates.len() {
            let old = b.rows(t * o, o);
            let new = alt.rows(t * o, o);
            baseline += old * &sigma * old.transpose() * mass;
            covariance += new * &sigma * new.transpose() * mass;
        }
        prior += b * mass;
        impact += alt * mass;
    }
    if let Some(innovations) = &w.history {
        let len = innovations.len();
        if len == 0 {
            return Err(invalid("empty shock history"));
        }
        check_workspace(len.saturating_mul(o.saturating_add(q)).saturating_mul(10))?;
        check_work(
            len.saturating_mul(n).saturating_mul(q),
            "historical projection",
        )?;
        let eps = matrix(innovations, len, q)?;
        let mut base = Mat::zeros(len, o);
        let mut path = Mat::zeros(len, o);
        for date in 0..s.dates.len() {
            let lag = slot(s, date);
            for t in lag..len {
                for i in 0..o {
                    let row = date * o + i;
                    base[(t, i)] += prior.row(row).dot(&eps.row(t - lag));
                    path[(t, i)] += impact.row(row).dot(&eps.row(t - lag));
                }
            }
        }
        check_finite(base.iter().chain(path.iter()))?;
        history = Some(PolicyHistory {
            baseline: rows(&base),
            path: rows(&path),
        });
    }
    check_finite(baseline.iter().chain(covariance.iter()))?;
    Ok(PolicyMoments {
        baseline: rows(&baseline),
        covariance: rows(&covariance),
        sufficiency_error,
        history,
    })
}
