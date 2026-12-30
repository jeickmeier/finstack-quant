//! Minimum distance with common innovations across all objective and derivative evaluations.
//!
//! [`crate::match_model()`] keeps empirical targets in request order throughout
//! weighting, residual reporting and local identification checks.

use super::{
    common::{Mat, covariance, index, invalid, stationary},
    projection::positive_root,
    types::{MatchFit, MatchSpec, MatchTarget},
};
use crate::structural::dynamics::Linear;
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary,
        linalg::{BoundedSvd, SvdOptions},
        summation::neumaier_sum,
    },
};
use nalgebra::DVector;
use std::cell::Cell;

/// Fit named structural coefficients to empirical responses and moments.
///
/// A local quasi-Newton search starts at the supplied model parameters.
/// Each evaluation resolves the model under its original bounds and
/// uses identical simulation shocks. The loss is the full quadratic
/// form of fitted minus requested targets. Local identification requires
/// weighted sensitivity singular values above 1e-7 times the largest.
///
/// # Arguments
///
/// * `spec` - [`crate::MatchSpec`]. Select one to 32 distinct coefficients of a
///   stationary model and at least as many ordered targets. Use a symmetric positive
///   definite weight matrix with one row and column per target. Match responses in level
///   deviations for the specified positive impulse size in model standard deviations.
///   For simulated targets only, supply common draws by date then declared innovation,
///   including discarded burn-in dates. Leave at least two overlapping retained
///   observations per simulated covariance.
///
/// # Returns
///
/// A [`crate::MatchFit`] with coefficients in parameter order, fitted values and
/// signed residuals in target order, and a target-by-parameter sensitivity matrix. Its
/// weighted singular values diagnose local identification.
///
/// # Errors
///
/// Rejects inconsistent scales, dates, names, invalid or unstable starting
/// models, singular local identification, exhausted work budgets, and
/// failure of the objective or numerical derivatives to converge.
///
/// # References
///
/// - Christiano, Eichenbaum and Evans (2005), [Nominal Rigidities and the Dynamic
///   Effects of a Shock to Monetary Policy](https://doi.org/10.1086/426038).
///   Illustrates matching structural impulse responses. This routine accepts
///   externally identified responses and can combine them with covariance and
///   simulation targets.
///
/// # Examples
///
/// Fit persistence in the published autoregression to a one-period response. The
/// innovation loading stays fixed at its declared value.
///
/// ```
/// use finstack_quant_core::schema::find_schema_artifact;
/// use finstack_quant_econ::{MatchSpec, MatchTarget, ModelSpec, match_model, schema::ARTIFACTS};
///
/// let document = find_schema_artifact(ARTIFACTS, "model_spec.schema.json")?.generate()?;
/// let mut model: ModelSpec = serde_json::from_value(document["examples"][0].clone())?;
/// model.parameters[0].value = 0.5;
/// let fit = match_model(&MatchSpec {
///     model, parameters: vec!["rho".into()],
///     targets: vec![MatchTarget::Impulse {
///         variable: "x".into(), shock: "e".into(), horizon: 1, scale: 1.0, value: 0.24,
///     }],
///     weight: vec![vec![1.0]], draws: None, burn: 0,
/// })?;
/// assert_eq!(fit.parameters, ["rho"]);
/// assert_eq!(fit.rank, 1);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn match_model(spec: &MatchSpec) -> Result<MatchFit> {
    let fit = Problem::new(spec)?;
    let initial = fit
        .indices
        .iter()
        .map(|&i| spec.model.parameters[i].value)
        .collect::<Vec<_>>();
    let (y0, loss0) = fit.evaluate(&initial)?;
    // Avoid scaling a quasi-Newton problem by unresolvable rounding noise.
    let exact = y0
        .iter()
        .zip(fit.target.iter())
        .all(|(a, b)| (a - b).abs() <= 64. * f64::EPSILON * a.abs().max(b.abs()));
    let (estimates, iterations) = if loss0 == 0. || exact {
        (initial, 0)
    } else {
        let opt = crate::optimize::minimize(&initial, |x| {
            fit.evaluate(x).map_or(f64::INFINITY, |(_, loss)| loss)
        })?;
        (opt.point, opt.iterations)
    };
    let (fitted, loss) = fit.evaluate(&estimates)?;
    let residuals = &fitted - &fit.target;
    let sensitivity = fit.jacobian(&estimates)?;
    let weighted = fit.root.tr_mul(&sensitivity);
    crate::check_finite(weighted.iter())?;
    let svd = BoundedSvd::compute(
        weighted,
        SvdOptions::singular_values_only(f64::EPSILON, false),
    )?;
    let singular_values = svd.singular_values().to_vec();
    let rank = singular_values
        .iter()
        .filter(|&&z| z > 1e-7 * singular_values[0])
        .count();
    if rank < estimates.len() {
        return Err(invalid(
            "structural moment sensitivity is not full column rank",
        ));
    }
    Ok(MatchFit {
        parameters: spec.parameters.clone(),
        estimates,
        fitted: fitted.as_slice().to_vec(),
        residuals: residuals.as_slice().to_vec(),
        loss,
        sensitivity: sensitivity
            .row_iter()
            .map(|r| r.iter().copied().collect())
            .collect(),
        singular_values,
        rank,
        iterations,
    })
}

struct Problem<'a> {
    spec: &'a MatchSpec,
    indices: Vec<usize>,
    target: DVector<f64>,
    root: Mat,
    work: usize,
    spent: Cell<usize>,
}
impl<'a> Problem<'a> {
    fn new(spec: &'a MatchSpec) -> Result<Self> {
        let k = spec.parameters.len();
        let n = spec.model.variables.len();
        let q = spec.model.shocks.len();
        let m = spec.targets.len();
        if k == 0
            || k > crate::optimize::MAX_PARAMETERS
            || m < k
            || n == 0
            || q == 0
            || spec.weight.len() != m
            || spec.weight.iter().any(|r| r.len() != m)
        {
            return Err(invalid(
                "matching requires one to 32 parameters, at least as many targets and a square loss weight",
            ));
        }
        crate::check_names(&spec.parameters, false)?;
        let sim = spec.targets.iter().any(|t| {
            matches!(
                t,
                MatchTarget::SimulatedMoment { .. } | MatchTarget::SimulatedCovariance { .. }
            )
        });
        if sim != spec.draws.is_some() || (!sim && spec.burn > 0) {
            return Err(invalid(
                "common draws and burn apply exactly to simulated targets",
            ));
        }
        let mut dates = 0;
        if let Some(draws) = &spec.draws {
            dates = draws.len();
            if dates <= spec.burn || draws.iter().any(|r| r.len() != q) {
                return Err(invalid(
                    "draws must cover every innovation and extend past burn-in",
                ));
            }
            crate::check_finite(draws.iter().flatten())?;
        }
        let state = n.saturating_mul(n.saturating_add(q));
        crate::check_workspace(
            m.saturating_pow(2)
                .saturating_mul(14)
                .saturating_add(state.saturating_mul(16))
                .saturating_add(dates.saturating_mul(n.saturating_add(q)).saturating_mul(3)),
        )?;
        crate::check_work(m.saturating_pow(3), "Moment weight matrix")?;
        let mut work = state
            .saturating_mul(dates.saturating_add(n.saturating_mul(16)))
            .saturating_add(m.saturating_pow(2));
        let mut target = Vec::with_capacity(m);
        for t in &spec.targets {
            let (steps, value) = match *t {
                MatchTarget::Impulse {
                    horizon,
                    scale,
                    value,
                    ..
                } if scale.is_finite() && scale > 0. => (horizon, value),
                MatchTarget::Autocovariance { lag, value, .. } => (lag, value),
                MatchTarget::SimulatedMoment {
                    power: 1..=4,
                    value,
                    ..
                } => (0, value),
                MatchTarget::SimulatedCovariance { lag, value, .. }
                    if (dates - spec.burn).saturating_sub(lag) >= 2 =>
                {
                    (0, value)
                }
                _ => {
                    return Err(invalid(
                        "invalid impulse scale, simulation power or covariance lag",
                    ));
                }
            };
            work = work
                .saturating_add(steps.saturating_mul(state))
                .saturating_add(dates);
            target.push(value);
        }
        crate::check_work(work, "Structural target evaluation")?;
        crate::check_finite(&target)?;
        let indices = spec
            .parameters
            .iter()
            .map(|name| {
                spec.model
                    .parameters
                    .iter()
                    .position(|p| p.name == *name)
                    .ok_or_else(|| invalid(&format!("unknown model parameter {name}")))
            })
            .collect::<Result<Vec<_>>>()?;
        let root = positive_root(Mat::from_fn(m, m, |i, j| spec.weight[i][j]))?;
        Ok(Self {
            spec,
            indices,
            target: DVector::from_vec(target),
            root,
            work,
            spent: Cell::new(0),
        })
    }
    fn evaluate(&self, x: &[f64]) -> Result<(DVector<f64>, f64)> {
        let spent = self.spent.get().saturating_add(self.work);
        self.spent.set(spent);
        crate::check_work(spent, "Structural moment search")?;
        let mut model = self.spec.model.clone();
        for (&i, &v) in self.indices.iter().zip(x) {
            model.parameters[i].value = v;
        }
        let law = stationary(model)?;
        let covariance = if self
            .spec
            .targets
            .iter()
            .any(|t| matches!(t, MatchTarget::Autocovariance { .. }))
        {
            Some(covariance(&law)?)
        } else {
            None
        };
        let mut path = Mat::zeros(
            law.a.nrows(),
            self.spec
                .draws
                .as_ref()
                .map_or(0, |d| d.len() - self.spec.burn),
        );
        if let Some(draws) = &self.spec.draws {
            let mut state = DVector::zeros(law.a.nrows());
            for (i, row) in draws.iter().enumerate() {
                state = &law.a * state + &law.b * DVector::from_column_slice(row);
                crate::check_finite(state.iter())?;
                if i >= self.spec.burn {
                    path.set_column(i - self.spec.burn, &state);
                }
            }
        }
        let fitted = self
            .spec
            .targets
            .iter()
            .map(|t| moment(t, &law, covariance.as_ref(), &path))
            .collect::<Result<Vec<_>>>()?;
        crate::check_finite(&fitted)?;
        let fitted = DVector::from_vec(fitted);
        let residual = &fitted - &self.target;
        let loss = self.root.tr_mul(&residual).norm_squared();
        if loss == 0. && residual.amax() > 0. {
            return Err(Error::Computation("Structural loss underflow".into()));
        }
        Ok((
            fitted,
            crate::ensure_finite_computation(loss, "nonfinite structural loss")?,
        ))
    }
    fn jacobian(&self, x: &[f64]) -> Result<Mat> {
        let mut derivatives = Mat::zeros(self.target.len(), x.len());
        for (i, &v) in x.iter().enumerate() {
            let mut h = elementary::cbrt(f64::EPSILON) * v.abs().max(1.);
            let mut at = x.to_vec();
            let mut column = None;
            for _ in 0..12 {
                at[i] = v + h;
                let plus = self.evaluate(&at);
                at[i] = v - h;
                let minus = self.evaluate(&at);
                if let (Ok((a, _)), Ok((b, _))) = (plus, minus) {
                    column = Some((a - b) / (2. * h));
                    break;
                }
                h *= 0.5;
            }
            let col = column
                .ok_or_else(|| Error::Computation("Unresolved local moment sensitivity".into()))?;
            derivatives.set_column(i, &col);
        }
        Ok(derivatives)
    }
}

fn moment(target: &MatchTarget, law: &Linear, covariance: Option<&Mat>, path: &Mat) -> Result<f64> {
    let row = |name: &str| index(&law.fit.variables, name);
    let advance = |mut vector: DVector<f64>, h: usize| {
        for _ in 0..h {
            vector = &law.a * vector;
        }
        vector
    };
    match target {
        MatchTarget::Impulse {
            variable,
            shock,
            horizon,
            scale,
            ..
        } => {
            let impact = law.b.column(index(&law.fit.shocks, shock)?).into_owned();
            Ok(advance(impact, *horizon)[row(variable)?] * scale)
        }
        MatchTarget::Autocovariance {
            variable,
            other,
            lag,
            ..
        } => {
            let p = covariance.ok_or_else(|| invalid("missing stationary covariance"))?;
            Ok(advance(p.column(row(other)?).into_owned(), *lag)[row(variable)?])
        }
        MatchTarget::SimulatedMoment {
            variable, power, ..
        } => {
            let series = path.row(row(variable)?);
            Ok(
                neumaier_sum(series.iter().map(|&x| elementary::powi(x, *power as i32)))?
                    / path.ncols() as f64,
            )
        }
        MatchTarget::SimulatedCovariance {
            variable,
            other,
            lag,
            ..
        } => {
            let (i, j) = (row(variable)?, row(other)?);
            let count = path.ncols() - lag;
            let a = neumaier_sum((0..count).map(|h| path[(i, h + lag)]))? / count as f64;
            let b = neumaier_sum((0..count).map(|h| path[(j, h)]))? / count as f64;
            Ok(
                neumaier_sum((0..count).map(|h| (path[(i, h + lag)] - a) * (path[(j, h)] - b)))?
                    / count as f64,
            )
        }
    }
}
