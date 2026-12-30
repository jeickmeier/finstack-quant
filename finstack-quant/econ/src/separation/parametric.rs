//! Independent component likelihoods and higher-order GMM on whitened data.
//!
//! Keep transformed shape parameters and whitened unmixing coefficients
//! in optimizer order for score covariance calculations. Conversion back
//! to the input series units is a separate step.
use super::{
    common::{Matrix, Sample, failure, invalid},
    diagonal::Rotation,
    estimate::{
        Candidate, SeparationCovariance as Cov, SeparationMethod as Method, SeparationSpec,
    },
};
use crate::{
    MomentSpec, MomentWeighting, check_finite, check_work, check_workspace, nonlinear_gmm, optimize,
};
use finstack_quant_core::{
    Result,
    math::{
        elementary::{exp, hypot, log, log1p},
        special_functions::{ln_gamma, log_norm_cdf, logistic, softplus},
        summation::{log_add_exp, neumaier_sum},
    },
};
use std::f64::consts::{PI, TAU};

fn dimension(v: &[f64], k: usize) -> Result<()> {
    if v.len() != k {
        return Err(invalid("one finite marginal shape is required per shock"));
    }
    check_finite(v)
}

pub(super) fn validate(spec: &SeparationSpec, k: usize) -> Result<()> {
    let mut p = k * k;
    match &spec.method {
        Method::Student { degrees, estimate } => {
            dimension(degrees, k)?;
            if degrees.iter().any(|&d| d <= 2.) {
                return Err(invalid("unit-variance Student degrees must exceed two"));
            }
            if *estimate {
                p += k;
            }
        }
        Method::SkewNormal { shapes, estimate } => {
            dimension(shapes, k)?;
            if shapes.iter().filter(|&&v| v == 0.).count() > 1 {
                return Err(invalid(
                    "multiple Gaussian marginals cannot identify a rotation",
                ));
            }
            if *estimate {
                p += k;
            }
        }
        Method::NormalMixture {
            probabilities,
            ratios,
            estimate,
        } => {
            dimension(probabilities, k)?;
            dimension(ratios, k)?;
            if probabilities.iter().any(|&v| v <= 0. || v >= 1.) || ratios.iter().any(|&r| r <= 1.)
            {
                return Err(invalid(
                    "mixture probabilities must be interior and standard deviation ratios above one",
                ));
            }
            if *estimate {
                p += 2 * k;
            }
        }
        Method::PseudoLikelihood => {}
        method => {
            if spec.covariance.is_some() {
                return Err(invalid(
                    "likelihood covariance requires a likelihood method",
                ));
            }
            if let Method::HigherMoments { order, .. } = method
                && !matches!(*order, 3 | 4)
            {
                return Err(invalid("higher moments require order three or four"));
            }
            if let Method::HigherMoments { weighting, .. } | Method::LanneLuoto { weighting } =
                method
            {
                if !matches!(
                    weighting,
                    MomentWeighting::Identity | MomentWeighting::TwoStep
                ) {
                    return Err(invalid(
                        "structural GMM supports identity or two-step weighting",
                    ));
                }
                if spec.innovations.len() / k <= p {
                    return Err(invalid(
                        "structural GMM needs more dates than linear form coefficients",
                    ));
                }
            }
            return Ok(());
        }
    }
    let n = spec.innovations.len() / k;
    if p > optimize::MAX_PARAMETERS || n <= p {
        return Err(invalid(
            "shock likelihood requires at most 32 parameters and more dates than parameters",
        ));
    }
    check_workspace(n.saturating_mul(p + 8 * k))?;
    check_work(
        n.saturating_mul(spec.starts * p * p * k * 4),
        "shock likelihood information",
    )
}

fn labels(k: usize) -> Vec<String> {
    (0..k)
        .flat_map(|i| (0..k).map(move |j| format!("shock_{i}_white_{j}")))
        .collect()
}

fn initial(start: &Matrix, method: &Method) -> (Vec<f64>, Vec<String>) {
    let k = start.nrows();
    let mut params = start.as_slice().to_vec();
    let mut names = labels(k);
    match method {
        Method::Student {
            degrees,
            estimate: true,
        } => {
            params.extend(degrees.iter().map(|v| log(v - 2.)));
            names.extend((0..k).map(|i| format!("log_df_minus_two_{i}")));
        }
        Method::SkewNormal {
            shapes,
            estimate: true,
        } => {
            params.extend(shapes);
            names.extend((0..k).map(|i| format!("shape_{i}")));
        }
        Method::NormalMixture {
            probabilities,
            ratios,
            estimate: true,
        } => {
            params.extend(probabilities.iter().map(|&v| log(v) - log1p(-v)));
            params.extend(ratios.iter().map(|v| log(v - 1.)));
            names.extend((0..k).map(|i| format!("logit_probability_{i}")));
            names.extend((0..k).map(|i| format!("log_ratio_minus_one_{i}")));
        }
        _ => {}
    }
    (params, names)
}

fn decode(method: &Method, params: &[f64], k: usize) -> Result<Method> {
    let tail = &params[k * k..];
    match method {
        Method::Student { estimate: true, .. } => Ok(Method::Student {
            degrees: tail.iter().map(|&v| 2. + exp(v)).collect(),
            estimate: true,
        }),
        Method::SkewNormal { estimate: true, .. } => Ok(Method::SkewNormal {
            shapes: tail.to_vec(),
            estimate: true,
        }),
        Method::NormalMixture { estimate: true, .. } => Ok(Method::NormalMixture {
            probabilities: tail[..k]
                .iter()
                .map(|&v| logistic(v))
                .collect::<Result<_>>()?,
            ratios: tail[k..].iter().map(|&v| 1. + exp(v)).collect(),
            estimate: true,
        }),
        _ => Ok(method.clone()),
    }
}

fn losses(x: &Matrix, params: &[f64], method: &Method) -> Result<Vec<f64>> {
    let k = x.ncols();
    let c = Matrix::from_column_slice(k, k, &params[..k * k]);
    let shocks = x * &c;
    let mut values = vec![-log(c.determinant().abs()); x.nrows()];
    let method = decode(method, params, k)?;
    for (j, col) in shocks.column_iter().enumerate() {
        match &method {
            Method::Student { degrees, .. } => {
                let nu = degrees[j];
                if nu <= 2. || !nu.is_finite() {
                    return Err(failure("Student degrees on boundary"));
                }
                let half = 0.5 * (nu + 1.);
                let base = ln_gamma(half)? - ln_gamma(0.5 * nu)? - 0.5 * log((nu - 2.) * PI);
                for (&v, nll) in col.iter().zip(&mut values) {
                    *nll += half * log1p(v * v / (nu - 2.)) - base;
                }
            }
            Method::SkewNormal { shapes, .. } => {
                let a = shapes[j];
                let mean = (2. / PI).sqrt() * a / hypot(a, 1.);
                let sd = (1. - mean * mean).sqrt();
                let base = log(2. * sd) - 0.5 * log(TAU);
                for (&v, nll) in col.iter().zip(&mut values) {
                    let u = v * sd + mean;
                    *nll += 0.5 * u * u - log_norm_cdf(u * a)? - base;
                }
            }
            Method::NormalMixture {
                probabilities,
                ratios,
                ..
            } => {
                let p = probabilities[j];
                let r = ratios[j];
                if p <= 0. || p >= 1. || r <= 1. || !r.is_finite() {
                    return Err(failure("mixture parameter on boundary"));
                }
                let s = (p + (1. - p) * r * r).sqrt();
                let first = log(p * s) - 0.5 * log(TAU);
                let second = log((1. - p) * s / r) - 0.5 * log(TAU);
                for (&v, nll) in col.iter().zip(&mut values) {
                    let a = first - 0.5 * (v * s) * (v * s);
                    let b = second - 0.5 * (v * s / r) * (v * s / r);
                    *nll -= log_add_exp(a, b);
                }
            }
            Method::PseudoLikelihood => {
                let scale = PI / 3_f64.sqrt();
                for (&v, nll) in col.iter().zip(&mut values) {
                    *nll += softplus(v * scale)? + softplus(-v * scale)? - log(scale);
                }
            }
            _ => return Err(invalid("unknown structural likelihood")),
        }
    }
    check_finite(&values)?;
    Ok(values)
}

fn inverse(a: Matrix) -> Result<Matrix> {
    let scale = a.amax();
    let v = a
        .cholesky()
        .ok_or_else(|| failure("unresolved structural likelihood information"))?
        .inverse();
    if v.amax() * scale > 1e10 {
        return Err(failure("ill-conditioned structural likelihood information"));
    }
    check_finite(v.iter())?;
    Ok(v)
}

fn covariance(x: &Matrix, params: &[f64], method: &Method, kind: Cov) -> Result<Matrix> {
    let p = params.len();
    let mut scores = Matrix::zeros(x.nrows(), p);
    let mut h = Matrix::zeros(p, p);
    let loss = |b: &[f64]| losses(x, b, method);
    let base = loss(params)?;
    let mut probe = params.to_vec();
    for (i, &u) in params.iter().enumerate() {
        let a = 2e-4 * u.abs().max(1.);
        probe[i] = u + a;
        let upper = loss(&probe)?;
        probe[i] = u - a;
        let lower = loss(&probe)?;
        for t in 0..x.nrows() {
            scores[(t, i)] = (upper[t] - lower[t]) / (2. * a);
            h[(i, i)] += ((upper[t] - base[t]) + (lower[t] - base[t])) / (a * a);
        }
        probe[i] = u;
        if kind == Cov::OuterProduct {
            continue;
        }
        for (j, &v) in params[..i].iter().enumerate() {
            let b = 2e-4 * v.abs().max(1.);
            for sign in [-1., 1.] {
                probe[i] = u + sign * a;
                probe[j] = v + b;
                let upper = loss(&probe)?;
                probe[j] = v - b;
                let lower = loss(&probe)?;
                h[(i, j)] += sign * neumaier_sum(upper.iter().zip(lower).map(|(a, b)| a - b))?
                    / (4. * a * b);
            }
            h[(j, i)] = h[(i, j)];
            probe[j] = v;
            probe[i] = u;
        }
    }
    match kind {
        Cov::OuterProduct => inverse(scores.tr_mul(&scores)),
        Cov::Hessian => inverse(h),
        Cov::Sandwich => {
            let adjusted = scores * inverse(h)?;
            Ok(adjusted.tr_mul(&adjusted))
        }
    }
}

pub(super) fn likelihood(
    sample: &Sample,
    start: &Matrix,
    spec: &SeparationSpec,
) -> Result<Candidate> {
    let x = &sample.x;
    let (init, parameters) = initial(start, &spec.method);
    let optimum = optimize::minimize(&init, |b| {
        losses(x, b, &spec.method)
            .and_then(neumaier_sum)
            .unwrap_or(f64::INFINITY)
    })?;
    let k = x.ncols();
    let c = Matrix::from_column_slice(k, k, &optimum.point[..k * k]);
    // Change of variables from original innovations to whitened rows.
    let objective = optimum.value
        + x.nrows() as f64 * neumaier_sum(sample.lower.diagonal().iter().map(|&v| log(v)))?;
    let kind = spec
        .covariance
        .unwrap_or(if matches!(spec.method, Method::PseudoLikelihood) {
            Cov::Sandwich
        } else {
            Cov::Hessian
        });
    let v = covariance(x, &optimum.point, &spec.method, kind)?;
    let method = decode(&spec.method, &optimum.point, k)?;
    let mut candidate = Candidate::new(
        Rotation {
            c,
            objective,
            iterations: optimum.iterations,
        },
        method,
    );
    candidate.parameters = parameters;
    candidate.coefficients = optimum.point;
    candidate.covariance = Some(v);
    candidate.covariance_method = Some(kind);
    Ok(candidate)
}

struct Restriction {
    factors: Vec<usize>,
    target: f64,
}

fn restrictions(k: usize, method: &Method) -> Vec<Restriction> {
    let mut terms = Vec::new();
    for a in 0..k {
        for b in a..k {
            terms.push(Restriction {
                factors: vec![a, b],
                target: if a == b { 1. } else { 0. },
            });
            if matches!(method, Method::LanneLuoto { .. }) {
                continue;
            }
            for c in b..k {
                if a != c {
                    terms.push(Restriction {
                        factors: vec![a, b, c],
                        target: 0.,
                    });
                }
                if matches!(method, Method::HigherMoments { order: 4, .. }) {
                    for d in c..k {
                        if a != d {
                            let paired = a == b && c == d;
                            terms.push(Restriction {
                                factors: vec![a, b, c, d],
                                target: if paired { 1. } else { 0. },
                            });
                        }
                    }
                }
            }
        }
        if matches!(method, Method::LanneLuoto { .. }) {
            for b in 0..k {
                if a != b {
                    terms.push(Restriction {
                        factors: vec![a, a, a, b],
                        target: 0.,
                    });
                }
            }
        }
    }
    terms
}

pub(super) fn gmm(x: &Matrix, start: &Matrix, method: &Method) -> Result<Candidate> {
    let k = x.ncols();
    let terms = restrictions(k, method);
    let weighting = match method {
        Method::HigherMoments { weighting, .. } | Method::LanneLuoto { weighting } => *weighting,
        _ => return Err(invalid("unknown structural moment method")),
    };
    check_workspace(x.nrows().saturating_mul(terms.len() * 12))?;
    let target: Vec<_> = terms.iter().map(|r| r.target).collect();
    let spec = MomentSpec {
        parameters: labels(k),
        moments: terms
            .iter()
            .map(|r| {
                r.factors
                    .iter()
                    .map(|i| format!("e{i}"))
                    .collect::<Vec<_>>()
                    .join("_")
            })
            .collect(),
        initial: start.as_slice().to_vec(),
        observed: vec![target; x.nrows()],
        weighting,
        center: true,
        bounds: None,
        weight: None,
        bandwidth: 0,
    };
    let fit = nonlinear_gmm(&spec, |b| {
        let shocks = x * Matrix::from_column_slice(k, k, b);
        Ok(shocks
            .row_iter()
            .map(|row| {
                terms
                    .iter()
                    .map(|r| r.factors.iter().map(|&j| row[j]).product())
                    .collect()
            })
            .collect())
    })?;
    let c = Matrix::from_column_slice(k, k, &fit.coefficients);
    let mut candidate = Candidate::new(
        Rotation {
            c,
            objective: fit.objective,
            iterations: fit.iterations,
        },
        method.clone(),
    );
    candidate.gmm = Some(fit);
    Ok(candidate)
}
