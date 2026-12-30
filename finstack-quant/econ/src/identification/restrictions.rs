//! Sequential nullspace draws following Arias, Rubio-Ramírez and Waggoner.
//!
//! Linear exclusions define each column's admissible subspace before
//! sampling. Previously drawn columns add orthogonality constraints.
//! Inequalities and realized-history checks then act on the complete factor.
use super::{
    IdentificationFit, ShockRestriction,
    estimate::{Model, invalid},
};
use crate::{check_finite, check_work, check_workspace, series::var};
use finstack_quant_core::{Result, math::random::Pcg64Rng};
use nalgebra::{DMatrix, DVector};

type Mat = DMatrix<f64>;
type VecD = DVector<f64>;

fn project(x: &mut VecD, rows: &[VecD]) {
    // A second orthogonalization pass controls accumulated roundoff.
    for _ in 0..2 {
        for v in rows {
            x.axpy(-x.dot(v), v, 1.);
        }
    }
}

fn append(basis: &mut Vec<VecD>, mut v: VecD) -> Result<()> {
    let scale = v.amax();
    if scale == 0. {
        return Ok(());
    }
    v /= scale;
    project(&mut v, basis);
    let length = v.norm();
    if !length.is_finite() {
        return Err(invalid("nonfinite zero restriction"));
    }
    if length > 1e-10 {
        basis.push(v / length);
    }
    Ok(())
}

fn draw(bases: &[Vec<VecD>], rng: &mut Pcg64Rng) -> Result<Mat> {
    let k = bases.len();
    let mut order: Vec<_> = (0..k).collect();
    order.sort_by_key(|&j| std::cmp::Reverse(bases[j].len()));
    let mut q = Mat::zeros(k, k);
    for (step, &j) in order.iter().enumerate() {
        let mut basis = bases[j].clone();
        for &prior in &order[..step] {
            append(&mut basis, q.column(prior).into_owned())?;
        }
        if basis.len() >= k {
            return Err(invalid(
                "linear zero restrictions leave no orthogonal shock direction",
            ));
        }
        let mut v = VecD::zeros(k);
        for x in v.iter_mut() {
            *x = rng.normal(0., 1.)?;
        }
        project(&mut v, &basis);
        let norm = v.norm();
        if norm <= 1e-12 || !norm.is_finite() {
            return Err(invalid("unresolved Gaussian nullspace draw"));
        }
        q.set_column(j, &(v / norm));
    }
    Ok(q)
}

// Used by SVEC blocks with a common rectangular response-by-direction basis.
// Long-run has already been premultiplied by the cumulative response matrix.
pub(crate) fn zero_rotation(
    impact: &Mat,
    long_run: &Mat,
    zeros: &[(usize, usize, bool)],
    seed: u32,
) -> Result<Mat> {
    let (n, k) = impact.shape();
    if long_run.shape() != (n, k) || k == 0 || k > n || k > 128 {
        return Err(invalid("incompatible zero-rotation basis dimensions"));
    }
    check_finite(impact.iter().chain(long_run.iter()))?;
    check_work(
        zeros.len().saturating_mul(k * k),
        "linear zero restrictions",
    )?;
    let mut bases = vec![Vec::new(); k];
    for &(i, j, long) in zeros {
        if i >= n || j >= k {
            return Err(invalid("zero restriction index is outside its shock block"));
        }
        let matrix = if long { long_run } else { impact };
        append(&mut bases[j], matrix.row(i).transpose())?;
    }
    let mut q = draw(&bases, &mut Pcg64Rng::new(u64::from(seed), 0))?;
    let b = impact * &q;
    for j in 0..k {
        let idx = if b[(j, j)].abs() > 1e-10 * b.column(j).norm() {
            j
        } else {
            b.column(j).iamax()
        };
        if b[(idx, j)] < 0. {
            q.column_mut(j).scale_mut(-1.);
        }
    }
    Ok(q)
}

struct Design {
    bases: Vec<Vec<VecD>>,
    responses: Vec<Mat>,
    shocks: Option<Mat>,
    history: bool,
    dates: Vec<usize>,
}

fn design(m: &Model, rules: &[ShockRestriction], uhlig: bool) -> Result<Design> {
    use ShockRestriction::*;
    let k = m.k;
    let n = m.input.innovations.as_ref().map_or(0, |v| v.len() / k);
    let mut bases = vec![Vec::new(); k];
    let responses: Vec<_> = m.ma.iter().map(|ma| ma * &m.chol).collect();
    check_finite(responses.iter().flat_map(|m| m.iter()))?;
    let mut long_run = None;
    let mut observed = false;
    let mut history = false;
    let mut signs = std::collections::BTreeMap::new();
    let mut dates = Vec::with_capacity(rules.len());
    for rule in rules {
        let date = match *rule {
            Narrative { date, .. } | Contribution { date, .. } => match &m.input.periods {
                Some(labels) => labels.binary_search(&date).ok(),
                None => usize::try_from(date).ok().filter(|&row| row < n),
            }
            .ok_or_else(|| invalid("missing narrative period in innovations"))?,
            _ => 0,
        };
        dates.push(date);
        let valid = match *rule {
            Zero {
                response,
                shock,
                horizon,
            }
            | Sign {
                response,
                shock,
                horizon,
                ..
            }
            | Magnitude {
                response,
                shock,
                horizon,
                ..
            }
            | Elasticity {
                response,
                shock,
                horizon,
                ..
            } => response < k && shock < k && horizon < responses.len(),
            Narrative { shock, .. } => shock < k,
            LongRunZero { response, shock }
            | Contribution {
                shock, response, ..
            } => shock < k && response < k,
        };
        if !valid {
            return Err(invalid(
                "restriction index outside response, shock or available innovation rows",
            ));
        }
        match *rule {
            Zero {
                response,
                shock,
                horizon,
            } => append(
                &mut bases[shock],
                responses[horizon].row(response).transpose(),
            )?,
            LongRunZero { response, shock } => {
                if long_run.is_none() {
                    long_run = Some(m.long_run()? * &m.chol);
                }
                if let Some(t) = &long_run {
                    append(&mut bases[shock], t.row(response).transpose())?;
                }
            }
            Sign {
                response,
                shock,
                horizon,
                positive,
            } => {
                if signs
                    .insert((response, shock, horizon), positive)
                    .is_some_and(|s| s != positive)
                {
                    return Err(invalid("conflicting response signs"));
                }
            }
            Magnitude { lower, upper, .. } | Elasticity { lower, upper, .. } => {
                if !lower.is_finite() || !upper.is_finite() || lower > upper {
                    return Err(invalid("restriction bounds must be finite and ordered"));
                }
                if matches!(rule, Elasticity { denominator, .. } if *denominator >= k) {
                    return Err(invalid("elasticity denominator outside response rows"));
                }
            }
            Narrative { .. } => observed = true,
            Contribution { .. } => {
                observed = true;
                history = true;
            }
        }
    }
    if uhlig && signs.is_empty() {
        return Err(invalid(
            "Uhlig penalties require signed response restrictions",
        ));
    }
    let shocks = if observed {
        let residuals =
            Mat::from_column_slice(k, n, m.input.innovations.as_deref().unwrap_or_default());
        let transformed = m
            .chol
            .solve_lower_triangular(&residuals)
            .ok_or_else(|| invalid("singular narrative shock transformation"))?;
        check_finite(transformed.iter())?;
        Some(transformed)
    } else {
        None
    };
    Ok(Design {
        bases,
        responses,
        shocks,
        history,
        dates,
    })
}

fn signed(x: f64, positive: bool) -> f64 {
    if positive { x } else { -x }
}

fn evaluate(
    m: &Model,
    d: &Design,
    rules: &[ShockRestriction],
    q: &Mat,
    uhlig: bool,
) -> Result<(Option<usize>, f64)> {
    use ShockRestriction::*;
    let shocks = d.shocks.as_ref().map(|v| q.transpose() * v);
    if let Some(values) = &shocks {
        check_finite(values.iter())?;
    }
    let history = if let Some(values) = shocks.as_ref().filter(|_| d.history) {
        Some(var::historical_shocks(
            &m.input.coefficients,
            &(&m.chol * q),
            values.as_slice(),
            &m.input.spec,
        )?)
    } else {
        None
    };
    let k = m.k;
    let mut penalty = 0.;
    let projected = |h: usize, i: usize, j: usize| -> f64 {
        d.responses[h].row(i).transpose().dot(&q.column(j))
    };
    for (index, rule) in rules.iter().enumerate() {
        let accepted = match *rule {
            Zero { .. } | LongRunZero { .. } => true,
            Sign {
                response,
                shock,
                horizon,
                positive,
            } => {
                let x = signed(projected(horizon, response, shock), positive)
                    / m.sigma[(response, response)].sqrt();
                if uhlig {
                    penalty += if x < 0. { -100. * x } else { -x };
                    true
                } else {
                    x > 1e-10
                }
            }
            Magnitude {
                response,
                shock,
                horizon,
                lower,
                upper,
            } => {
                let v = projected(horizon, response, shock);
                (lower..=upper).contains(&v)
            }
            Elasticity {
                response,
                shock,
                horizon,
                denominator,
                lower,
                upper,
            } => {
                let denom = projected(horizon, denominator, shock);
                denom.abs() > 1e-10 * d.responses[horizon].row(denominator).norm()
                    && (lower..=upper).contains(&(projected(horizon, response, shock) / denom))
            }
            Narrative {
                shock, positive, ..
            } => shocks
                .as_ref()
                .is_some_and(|values| signed(values[(shock, d.dates[index])], positive) > 1e-10),
            Contribution {
                response,
                shock,
                positive,
                dominant,
                ..
            } => {
                let start = (d.dates[index] * k + response) * k;
                let values = &history
                    .as_ref()
                    .ok_or_else(|| invalid("missing narrative history"))?[start..start + k];
                let other = values
                    .iter()
                    .enumerate()
                    .filter(|(j, _)| *j != shock)
                    .map(|(_, v)| v.abs());
                let reference = if dominant {
                    other.sum()
                } else {
                    other.fold(0., f64::max)
                };
                positive.is_none_or(|s| signed(values[shock], s) > 0.)
                    && values[shock].abs() > reference
            }
        };
        if !accepted {
            return Ok((Some(index), penalty));
        }
    }
    Ok((
        None,
        crate::ensure_finite_computation(penalty, "nonfinite Uhlig penalty")?,
    ))
}

pub(super) fn search(
    m: &Model,
    rules: &[ShockRestriction],
    draws: usize,
    budget: usize,
    seed: u32,
    uhlig: bool,
    out: &mut IdentificationFit,
) -> Result<Vec<Mat>> {
    if draws == 0 || budget < draws {
        return Err(invalid(
            "require a positive rotation count within the attempt budget",
        ));
    }
    let k = m.k;
    let n = m.input.innovations.as_ref().map_or(0, |v| v.len() / k);
    let history = rules
        .iter()
        .any(|rule| matches!(rule, ShockRestriction::Contribution { .. }));
    let (dated, storage) = if history {
        (
            n.saturating_mul(k * k * k * m.lags.len()),
            n.saturating_mul(k * k + 2 * k),
        )
    } else if rules
        .iter()
        .any(|rule| matches!(rule, ShockRestriction::Narrative { .. }))
    {
        (n.saturating_mul(k * k), n.saturating_mul(2 * k))
    } else {
        (0, 0)
    };
    let per_draw = (k * k * k * k)
        .saturating_add(8)
        .saturating_add(rules.len().saturating_mul(k))
        .saturating_add(dated);
    check_work(
        per_draw
            .saturating_mul(budget)
            .saturating_add(draws.saturating_mul(m.ma.len()).saturating_mul(k * k * k)),
        "rotation search",
    )?;
    check_workspace(
        (if uhlig { budget } else { draws })
            .saturating_mul(k * k + 8)
            .saturating_mul(4)
            .saturating_add(storage)
            .saturating_add(rules.len().saturating_mul(18))
            .saturating_add(m.ma.len().saturating_mul(10 * k * k + 12)),
    )?;
    let d = design(m, rules, uhlig)?;
    let mut rng = Pcg64Rng::new(u64::from(seed), 0);
    out.attempts = 0;
    out.rejections = vec![0; rules.len()];
    let mut accepted = Vec::new();
    for _ in 0..budget {
        out.attempts += 1;
        let q = draw(&d.bases, &mut rng)?;
        let (failed, penalty) = evaluate(m, &d, rules, &q, uhlig)?;
        if let Some(index) = failed {
            out.rejections[index] += 1;
        } else {
            accepted.push((penalty, &m.chol * q));
            if !uhlig && accepted.len() == draws {
                break;
            }
        }
    }
    if accepted.len() < draws {
        return Err(invalid(&format!(
            "rotation budget exhausted with {} of {draws} required draws, first-failure counts {:?}",
            accepted.len(),
            out.rejections
        )));
    }
    if uhlig {
        accepted.sort_by(|a, b| a.0.total_cmp(&b.0));
        accepted.truncate(draws);
        out.penalties = accepted.iter().map(|v| v.0).collect();
    }
    Ok(accepted.into_iter().map(|(_, impact)| impact).collect())
}
