//! Del Negro and Schorfheide (2004), DOI 10.1111/j.1468-2354.2004.00139.x.
//! The dummy sample size may be fractional. Keep real degrees of freedom
//! throughout the normal inverse-Wishart update and normalization.
use super::{
    common::{Mat, covariance, index, invalid, stationary},
    projection::{PopulationVar, positive_root, regression},
    types::{DsgeVarFit, DsgeVarPoint, DsgeVarPosterior, DsgeVarSpec},
    var_projection,
};
use crate::structural::dynamics::flat;
use crate::{
    VarSpec,
    bayesian::{joint_data, log_abs_diag},
    series::var::{companion_roots, responses},
};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary,
        special_functions::ln_gamma,
        summation::{log_sum_exp, neumaier_sum},
    },
};

/// Integrate a DSGE-VAR over a discrete joint prior on structural calibrations and shrinkage.
///
/// At each point, project stationary deviations onto their lags. Finite
/// shrinkage uses exact population moments as dummy cross products. The
/// structural rotation is the row-orthogonal factor of the model impact,
/// applied to the lower Cholesky factor of the posterior mean covariance.
/// Conditional responses use the posterior mean VAR at each grid point.
///
/// # Arguments
///
/// * `spec` - [`crate::DsgeVarSpec`]. Select one observed variable per independent unit
///   shock of a stationary model. Enter complete, equally spaced rows of steady-state
///   deviations in the selected order. Reserve a positive number of initial lags and set
///   the last response horizon, counting impact as zero. Give each joint prior point
///   positive mass. With finite strength λ and T rows after lags, λT minus the regressor
///   count including any intercept must exceed the series count minus one. Posterior
///   degrees of freedom must exceed the series count plus one for the covariance mean.
///
/// # Returns
///
/// A [`crate::DsgeVarFit`] containing posterior results in prior order and the
/// integrated log evidence. The response array averages conditional plug-in responses
/// over support points, starting at impact.
///
/// # Errors
///
/// Rejects missing observations, singular impacts or projections, invalid
/// priors, unreliable likelihoods, excessive work and nonstationary models.
///
/// # References
///
/// - Del Negro and Schorfheide (2004), [Priors from General Equilibrium Models for
///   VARs](https://doi.org/10.1111/j.1468-2354.2004.00139.x). Structural population
///   moments inform the VAR prior. This implementation integrates over discrete
///   calibration and shrinkage points.
///
/// # Examples
///
/// Compare finite shrinkage with exact restrictions in the scalar model example. One
/// initial lag leaves four observations in the likelihood.
///
/// ```
/// use finstack_quant_core::schema::find_schema_artifact;
/// use finstack_quant_econ::{DsgeVarPoint, DsgeVarSpec, dsge_var, schema::ARTIFACTS};
///
/// let document = find_schema_artifact(ARTIFACTS, "model_spec.schema.json")?.generate()?;
/// let fit = dsge_var(&DsgeVarSpec {
///     model: serde_json::from_value(document["examples"][0].clone())?,
///     variables: vec!["x".into()], lags: 1, intercept: false, horizons: 2,
///     data: vec![vec![0.0], vec![0.3], vec![0.24], vec![0.192], vec![0.1536]],
///     prior: vec![
///         DsgeVarPoint { strength: Some(1.0), parameters: Default::default(), mass: 1.0 },
///         DsgeVarPoint { strength: None, parameters: Default::default(), mass: 1.0 },
///     ],
/// })?;
/// assert_eq!(fit.n_obs, 4);
/// assert!(fit.points[0].df.is_some());
/// assert!(fit.points[1].df.is_none());
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn dsge_var(spec: &DsgeVarSpec) -> Result<DsgeVarFit> {
    let k = spec.variables.len();
    let n = spec.data.len().saturating_sub(spec.lags);
    let states = spec.model.variables.len();
    let count = spec.prior.len();
    if k == 0
        || spec.model.shocks.len() != k
        || spec.lags == 0
        || n == 0
        || count == 0
        || spec.data.iter().any(|r| r.len() != k)
    {
        return Err(invalid(
            "expected complete data beyond positive lags, a joint prior and one innovation per series",
        ));
    }
    let width = k
        .saturating_mul(spec.lags.saturating_add(1))
        .saturating_add(usize::from(spec.intercept));
    let path = k
        .saturating_pow(2)
        .saturating_mul(spec.horizons.saturating_add(1));
    let square = width.saturating_pow(2);
    let storage = square
        .saturating_mul(14)
        .saturating_add(n.saturating_mul(width).saturating_mul(5))
        .saturating_add(states.saturating_pow(2).saturating_mul(18))
        .saturating_add(
            count.saturating_mul(
                square
                    .saturating_mul(8)
                    .saturating_add(path.saturating_mul(4))
                    .saturating_add(64),
            ),
        );
    crate::check_workspace(storage)?;
    let work = square
        .saturating_mul(width.saturating_add(n))
        .saturating_add(path.saturating_mul(width))
        .saturating_add(
            states
                .saturating_pow(3)
                .saturating_mul(spec.lags.saturating_add(16)),
        );
    crate::check_work(count.saturating_mul(work), "DSGE-VAR hierarchy")?;
    crate::check_names(&spec.variables, false)?;
    crate::check_finite(spec.data.iter().flatten())?;
    let var = VarSpec {
        names: spec.variables.clone(),
        lags: spec.lags,
        horizon: spec.horizons,
        intercept: spec.intercept,
    };
    let data = joint_data(
        &spec.data.iter().flatten().copied().collect::<Vec<_>>(),
        &var,
        0,
    );
    let mut points = Vec::with_capacity(count);
    let mut logs = Vec::with_capacity(count);
    let mut masses = Vec::with_capacity(count);
    for point in &spec.prior {
        if !point.mass.is_finite() || point.mass <= 0. {
            return Err(invalid("prior masses must be finite and positive"));
        }
        let result = conditional(spec, &var, &data, point)?;
        masses.push(elementary::log(point.mass));
        points.push(result);
    }
    // Subtract the common likelihood offset before adding log prior mass.
    // Otherwise even modest prior odds disappear with very small densities.
    let offset = points
        .iter()
        .map(|p| p.log_evidence)
        .fold(f64::NEG_INFINITY, f64::max);
    for (point, &mass) in points.iter().zip(&masses) {
        logs.push((point.log_evidence - offset) + mass);
    }
    let mut map_index = 0;
    for (i, &log) in logs.iter().enumerate() {
        if log > logs[map_index] {
            map_index = i;
        }
    }
    let norm = crate::ensure_finite_computation(
        log_sum_exp(logs.iter().copied()),
        "nonfinite hierarchical evidence",
    )?;
    let log_evidence = crate::ensure_finite_computation(
        offset + (norm - log_sum_exp(masses.iter().copied())),
        "nonfinite integrated DSGE-VAR evidence",
    )?;
    for (point, log) in points.iter_mut().zip(logs) {
        point.probability = elementary::exp(log - norm);
    }
    let average = |select: fn(&DsgeVarPosterior) -> &[f64]| {
        (0..select(&points[0]).len())
            .map(|i| neumaier_sum(points.iter().map(|p| p.probability * select(p)[i])))
            .collect::<Result<Vec<_>>>()
    };
    let coefficients = average(|p| &p.coefficients)?;
    let responses = average(|p| &p.responses)?;
    Ok(DsgeVarFit {
        variables: spec.variables.clone(),
        shocks: spec.model.shocks.clone(),
        n_obs: n,
        log_evidence,
        map_index,
        points,
        coefficients,
        responses,
    })
}
fn conditional(
    spec: &DsgeVarSpec,
    var: &VarSpec,
    data: &Mat,
    point: &DsgeVarPoint,
) -> Result<DsgeVarPosterior> {
    let mut model = spec.model.clone();
    for (name, &value) in &point.parameters {
        let p = model
            .parameters
            .iter_mut()
            .find(|p| p.name == *name)
            .ok_or_else(|| invalid("unknown parameter in DSGE-VAR prior"))?;
        p.value = value;
    }
    let law = stationary(model)?;
    let idx = spec
        .variables
        .iter()
        .map(|name| index(&law.fit.variables, name))
        .collect::<Result<Vec<_>>>()?;
    let k = idx.len();
    let c = law.b.select_rows(&idx);
    let rotation = positive_root(&c * c.transpose())?
        .solve_lower_triangular(&c)
        .ok_or_else(|| invalid("unidentified impact rotation"))?;
    crate::check_finite(rotation.iter())?;
    if (&rotation * rotation.transpose() - Mat::identity(k, k)).amax() > 1e-9 {
        return Err(invalid("unreliable structural rotation"));
    }
    let mut moments = Vec::with_capacity(var.lags + 1);
    let mut lag = covariance(&law)?.select_columns(&idx);
    for h in 0..=var.lags {
        moments.push(lag.select_rows(&idx));
        if h < var.lags {
            lag = &law.a * lag;
        }
    }
    let pop = var_projection(&moments, var.intercept)?;
    let conditional = update(&pop, data, point.strength)?;
    let coefficients = conditional.beta.as_slice().to_vec();
    let covariance = flat(&conditional.covariance);
    let impact = positive_root(conditional.covariance)? * &rotation;
    crate::check_finite(impact.iter())?;
    let roots = companion_roots(&coefficients, &covariance, var)?;
    let spectral_radius = roots.iter().map(|z| z.norm()).fold(0., f64::max);
    let responses = responses(&coefficients, &impact, var)?;
    Ok(DsgeVarPosterior {
        point: point.clone(),
        log_evidence: conditional.evidence,
        probability: 0.,
        autocovariances: moments.iter().map(flat).collect(),
        population_coefficients: pop.coefficients.as_slice().to_vec(),
        population_covariance: flat(&pop.covariance),
        df: conditional.df,
        coefficients,
        covariance,
        spectral_radius,
        rotation: flat(&rotation),
        responses,
    })
}

struct Update {
    beta: Mat,
    covariance: Mat,
    evidence: f64,
    df: Option<f64>,
}

fn update(pop: &PopulationVar, data: &Mat, strength: Option<f64>) -> Result<Update> {
    let n = data.nrows();
    let (m, k) = pop.coefficients.shape();
    let Some(lambda) = strength else {
        let residual = data.columns(m, k) - data.columns(0, m) * &pop.coefficients;
        let l = positive_root(pop.covariance.clone())?;
        let z = l
            .solve_lower_triangular(&residual.transpose())
            .ok_or_else(|| invalid("invalid population residual covariance"))?;
        let evidence = -0.5
            * ((n * k) as f64 * elementary::log(std::f64::consts::TAU) + z.norm_squared())
            - n as f64 * log_abs_diag(&l)?;
        return Ok(Update {
            beta: pop.coefficients.clone(),
            covariance: pop.covariance.clone(),
            df: None,
            evidence: crate::ensure_finite_computation(
                evidence,
                "nonfinite population log likelihood",
            )?,
        });
    };
    let size = lambda * n as f64;
    let df0 = size - m as f64;
    let df = df0 + n as f64;
    if !size.is_finite() || df0 <= k as f64 - 1. || df <= k as f64 + 1. {
        return Err(invalid(
            "improper DSGE-VAR prior or undefined posterior covariance mean",
        ));
    }
    let prior = &pop.root * size.sqrt();
    let mut stack = Mat::zeros(n + m + k, m + k);
    stack.rows_mut(0, n).copy_from(data);
    stack.rows_mut(n, m + k).copy_from(&prior);
    crate::check_finite(stack.iter())?;
    let post = stack.qr().unpack_r();
    let (beta, scale) = regression(&post, k)?;
    let covariance = scale / (df - k as f64 - 1.);
    let normalizer = |r: &Mat, nu: f64| -> Result<f64> {
        let x = r.view((0, 0), (m, m)).into_owned();
        let y = r.view((m, m), (k, k)).into_owned();
        let gamma = (0..k)
            .map(|j| ln_gamma(0.5 * (nu - j as f64)))
            .collect::<Result<Vec<_>>>()?;
        Ok(k as f64 * log_abs_diag(&x)? + nu * log_abs_diag(&y)? - neumaier_sum(gamma)?)
    };
    let a = normalizer(&prior, df0)?;
    let b = normalizer(&post, df)?;
    let evidence = neumaier_sum([
        a,
        -b,
        -0.5 * (n * k) as f64 * elementary::log(std::f64::consts::PI),
    ])?;
    if (a.abs() + b.abs()) * f64::EPSILON > 1e-8 * evidence.abs().max(1.) {
        return Err(Error::Computation(
            "Unreliable DSGE-VAR marginal likelihood due to cancellation".into(),
        ));
    }
    Ok(Update {
        beta,
        covariance,
        evidence,
        df: Some(df),
    })
}
