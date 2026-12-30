//! Restricted score systems on an as-of panel. Conditional Gaussian EM uses
//! lagged states so every required cross moment is a same-date smoother block.
use super::{
    rank::invalid,
    reporting::{FactorSystemFit, report},
    transition,
};
use crate::{
    DynamicFactorSpec, FactorAggregation, KalmanFit, KalmanSpec, PcaSpec, check_finite,
    check_level, check_work, check_workspace,
    factors::{Vintage, training},
    kalman, pca,
};
use finstack_quant_core::{
    Error, Result,
    math::{stats::LeastSquares, summation::neumaier_sum},
};
use nalgebra::{DMatrix, DVector};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Estimation after extracting the release vintage.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum FactorMethod {
    /// Estimate parameters on block principal components, then smooth once.
    TwoStep,
    /// Iterate exact conditional moments and constrained parameter updates.
    Em,
}

/// Dynamic factors with restricted loadings and diagonal or full monthly transitions.
///
/// `allowed` and `autoregressive` use the series order of `model`. A loading
/// restriction affects the measurement equation. The optional rotation instead
/// chooses shock directions for the reported impulse responses.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FactorSystemSpec {
    /// Archive, publication cutoff, monthly grid, rank and EM stopping controls.
    pub model: DynamicFactorSpec,
    /// Two-step estimates or EM initialized at those estimates.
    pub method: FactorMethod,
    /// Positive lag order of an unrestricted monthly factor VAR with correlated
    /// innovations. It must be shorter than the panel in months.
    /// Omit for independent AR(1) factors with unit innovation variance.
    pub transition_lags: Option<usize>,
    /// One row per series and one column per factor, with at least one true
    /// entry per row. False fixes the corresponding loading at zero.
    pub allowed: Vec<Vec<bool>>,
    /// One flag per series. Each true entry adds a monthly AR(1) idiosyncratic state.
    /// White measurement noise remains at the publication frequency.
    pub autoregressive: Vec<bool>,
    /// Orthogonal rotation applied on the right of the lower innovation Cholesky factor. Identity if absent.
    pub rotation: Option<Vec<Vec<f64>>>,
    /// Months of observation predictions after the grid and response lags after impact.
    pub horizon: usize,
    /// Pointwise predictive coverage as a fraction strictly between zero and one.
    pub level: f64,
}

pub(super) struct System {
    pub model: KalmanSpec,
    pub width: usize,
    pub ids: Vec<Option<usize>>,
    pub rotation: DMatrix<f64>,
    pub order: Option<usize>,
}

const FLOOR: f64 = 1e-8;
fn ar(a: f64, b: f64) -> Result<f64> {
    let value = a / b;
    if b <= 0. || !value.is_finite() {
        return Err(invalid("unresolved factor autoregression"));
    }
    Ok(value.clamp(-0.999, 0.999))
}

impl System {
    fn new(s: &FactorSystemSpec, v: &Vintage<'_>) -> Result<Self> {
        let (m, r) = (v.width, s.model.factors);
        if s.allowed.len() != m
            || s.autoregressive.len() != m
            || s.allowed
                .iter()
                .any(|row| row.len() != r || !row.iter().any(|b| *b))
        {
            return Err(invalid(
                "supply one nonempty factor loading mask and one AR flag per series",
            ));
        }
        check_level(s.level)?;
        let mut width = r;
        let ids = s
            .autoregressive
            .iter()
            .map(|&yes| {
                yes.then(|| {
                    width += 1;
                    width - 1
                })
            })
            .collect();
        let p = s.transition_lags.unwrap_or(1);
        if p == 0 || p >= v.months {
            return Err(invalid(
                "factor transition order must be positive and shorter than the panel",
            ));
        }
        // The extra lag exposes all regression moments in a single smoothed block.
        let lags = s
            .model
            .series
            .iter()
            .map(|x| x.aggregation.weights().len())
            .max()
            .unwrap_or(1)
            .max(p + 1);
        let k = lags.saturating_mul(width);
        let q = k.saturating_add(m);
        let t = v.months.saturating_add(s.horizon).saturating_add(1);
        check_workspace(t.saturating_mul(q).saturating_mul(q).saturating_mul(26))?;
        let steps = if s.method == FactorMethod::Em {
            s.model.max_iterations
        } else {
            0
        };
        let cost = v
            .months
            .saturating_mul(steps.saturating_add(2))
            .saturating_add(s.horizon);
        check_work(
            cost.saturating_mul(q).saturating_mul(q).saturating_mul(q),
            "factor state estimation",
        )?;
        let rotation = if let Some(rows) = &s.rotation {
            if rows.len() != r || rows.iter().any(|a| a.len() != r) {
                return Err(invalid("factor rotation must be square"));
            }
            check_finite(rows.iter().flatten())?;
            let u = DMatrix::from_row_slice(r, r, &rows.concat());
            let gap = u.transpose() * &u - DMatrix::identity(r, r);
            if gap.iter().any(|x| !x.is_finite() || x.abs() > 1e-10) {
                return Err(invalid("factor rotation must be orthogonal"));
            }
            u
        } else {
            DMatrix::identity(r, r)
        };
        let mut model = KalmanSpec {
            initial_mean: vec![0.; k],
            initial_covariance: vec![0.; k * k],
            transition: vec![0.; k * k],
            state_offset: vec![0.; k],
            process_covariance: vec![0.; k * k],
            observation: vec![0.; k * m],
            observation_offset: vec![0.; m],
            measurement_covariance: vec![0.; m * m],
            horizon: 0,
        };
        for i in 0..k {
            model.initial_covariance[i * (k + 1)] = 1.;
            if i < width {
                model.process_covariance[i * (k + 1)] = 1.
            } else {
                model.transition[i * (k + 1) - width] = 1.
            }
        }
        Ok(Self {
            model,
            width,
            ids,
            rotation,
            order: s.transition_lags,
        })
    }
    fn measure(
        &mut self,
        j: usize,
        weights: &[f64],
        cols: &[usize],
        beta: &[f64],
        noise: f64,
    ) -> Result<()> {
        if !noise.is_finite() || noise < -1e-9 {
            return Err(invalid("factor noise variance is unresolved"));
        }
        let k = self.model.initial_mean.len();
        for (lag, w) in weights.iter().enumerate() {
            let offset = j * k + lag * self.width;
            for (&c, &v) in cols.iter().zip(beta) {
                self.model.observation[offset + c] = w * v
            }
            if let Some(id) = self.ids[j] {
                self.model.observation[offset + id] = *w
            }
        }
        self.model.measurement_covariance[j * (self.ids.len() + 1)] = noise.max(FLOOR);
        Ok(())
    }
}

fn columns(mask: &[bool]) -> Vec<usize> {
    mask.iter()
        .enumerate()
        .filter_map(|(j, b)| b.then_some(j))
        .collect()
}

// Factors sharing the same monthly support are extracted jointly.
// Missing monthly values enter the seed at their within-vintage means only.
fn scores(s: &FactorSystemSpec, z: &[Option<f64>], sys: &mut System) -> Result<DMatrix<f64>> {
    let (m, r) = (s.allowed.len(), s.model.factors);
    let n = z.len() / m;
    let k = sys.model.initial_mean.len();
    let mut out = DMatrix::zeros(n, r);
    let mut groups = std::collections::BTreeMap::<Vec<usize>, Vec<usize>>::new();
    for c in 0..r {
        let key = s
            .model
            .series
            .iter()
            .enumerate()
            .filter_map(|(j, a)| {
                (a.aggregation == FactorAggregation::Monthly && s.allowed[j][c]).then_some(j)
            })
            .collect::<Vec<_>>();
        groups.entry(key).or_default().push(c);
    }
    for (support, components) in groups {
        if support.len() < components.len() {
            return Err(invalid("insufficient monthly support for factor block"));
        }
        let data = z
            .chunks_exact(m)
            .flat_map(|row| support.iter().map(|&j| row[j].unwrap_or(0.)))
            .collect::<Vec<_>>();
        let fit = pca(
            &data,
            &PcaSpec {
                names: support
                    .iter()
                    .map(|&j| s.model.series[j].name.clone())
                    .collect(),
                standardize: false,
                components: Some(components.len()),
                threshold: None,
            },
        )?;
        for (a, c) in components.into_iter().enumerate() {
            if s.transition_lags.is_some() {
                for t in 0..n {
                    out[(t, c)] = fit.scores[t][a]
                }
                continue;
            }
            let prior = neumaier_sum(fit.scores[..n - 1].iter().map(|v| v[a] * v[a]))?;
            let cross = neumaier_sum(fit.scores.windows(2).map(|w| w[1][a] * w[0][a]))?;
            let phi = ar(cross, prior)?;
            let scale = (neumaier_sum(fit.scores.windows(2).map(|w| {
                let u = w[1][a] - phi * w[0][a];
                u * u
            }))? / (n - 1) as f64)
                .sqrt();
            if scale <= f64::EPSILON * fit.singular_values[a] {
                return Err(invalid("factor has no identifiable innovations"));
            }
            sys.model.transition[c * (k + 1)] = phi;
            for t in 0..n {
                out[(t, c)] = fit.scores[t][a] / scale
            }
        }
    }
    if let Some(p) = sys.order {
        transition::initialize(sys, &mut out, p)?;
    }
    Ok(out)
}

fn initialize(s: &FactorSystemSpec, z: &[Option<f64>], sys: &mut System) -> Result<()> {
    let f = scores(s, z, sys)?;
    let m = s.allowed.len();
    let k = sys.model.initial_mean.len();
    for (j, series) in s.model.series.iter().enumerate() {
        let cols = columns(&s.allowed[j]);
        let w = series.aggregation.weights();
        let mut x = Vec::new();
        let mut y = Vec::new();
        let mut dates = Vec::new();
        for (t, row) in z.chunks_exact(m).enumerate() {
            let Some(observed) = row[j] else { continue };
            if t + 1 < w.len() {
                continue;
            }
            dates.push(t);
            y.push(observed);
            for &c in &cols {
                x.push(neumaier_sum(
                    w.iter().enumerate().map(|(a, b)| b * f[(t - a, c)]),
                )?);
            }
        }
        if y.len() <= cols.len() {
            return Err(invalid(
                "too few complete monthly windows to initialize loadings",
            ));
        }
        let ls = LeastSquares::fit(&x, cols.len(), &y, false, None)?;
        let mut noise = ls.rss()? / y.len() as f64;
        if let Some(id) = sys.ids[j] {
            let e = ls.residuals();
            let mut a = 0.;
            let mut b = 0.;
            for (t, d) in dates.windows(2).enumerate() {
                if d[1] == d[0] + 1 {
                    a += e[t + 1] * e[t];
                    b += e[t] * e[t]
                }
            }
            let phi = if b > FLOOR { ar(a, b)? } else { 0. };
            noise *= 0.5;
            let q = noise * (1. - phi * phi) / neumaier_sum(w.iter().map(|v| v * v))?;
            sys.model.transition[id * (k + 1)] = phi;
            sys.model.process_covariance[id * (k + 1)] = q.max(FLOOR);
            for a in (id..k).step_by(sys.width) {
                sys.model.initial_covariance[a * (k + 1)] = q.max(FLOOR) / (1. - phi * phi)
            }
        }
        sys.measure(j, w, &cols, ls.coefficients(), noise)?;
    }
    Ok(())
}

fn update_process(sys: &mut System, f: &KalmanFit, r: usize) -> Result<()> {
    let k = f.states;
    let first = if let Some(p) = sys.order {
        transition::maximize(sys, f, r, p)?;
        r
    } else {
        0
    };
    for c in first..sys.width {
        let prev = c + sys.width;
        let mut cross = 0.;
        let mut xx = 0.;
        let mut yy = 0.;
        for t in 1..f.periods {
            let u = f.smoothed_mean[t * k + c];
            let v = f.smoothed_mean[t * k + prev];
            let cov = &f.smoothed_covariance[t * k * k..];
            cross += u * v + cov[c * k + prev];
            xx += v * v + cov[prev * (k + 1)];
            yy += u * u + cov[c * (k + 1)];
        }
        let phi = ar(cross, xx)?;
        sys.model.transition[c * (k + 1)] = phi;
        if c >= r {
            let q = (yy - 2. * phi * cross + phi * phi * xx) / (f.periods - 1) as f64;
            if !q.is_finite() || q < -1e-9 {
                return Err(invalid("unresolved idiosyncratic process variance"));
            }
            sys.model.process_covariance[c * (k + 1)] = q.max(FLOOR);
        }
    }
    Ok(())
}

// Each row solves a constrained expected least squares problem. Subtract
// the latent idiosyncratic term from y inside the conditional expectation.
fn maximize(
    s: &FactorSystemSpec,
    z: &[Option<f64>],
    sys: &mut System,
    f: &KalmanFit,
) -> Result<()> {
    update_process(sys, f, s.model.factors)?;
    let k = f.states;
    for (j, series) in s.model.series.iter().enumerate() {
        let w = series.aggregation.weights();
        let cols = columns(&s.allowed[j]);
        let r = cols.len();
        let mut normal = DMatrix::<f64>::zeros(r, r);
        let mut rhs = DVector::<f64>::zeros(r);
        let mut yy = 0.;
        let mut count = 0;
        for (t, row) in z.chunks_exact(f.series).enumerate() {
            let Some(y) = row[j] else { continue };
            count += 1;
            let u = &f.smoothed_mean[t * k..];
            let p = &f.smoothed_covariance[t * k * k..];
            let avg = |c: usize| {
                w.iter()
                    .enumerate()
                    .map(|(a, b)| b * u[a * sys.width + c])
                    .sum::<f64>()
            };
            let moment = |c: usize, d: usize| {
                let mut total = 0.;
                for (a, wa) in w.iter().enumerate() {
                    let i = a * sys.width + c;
                    for (b, wb) in w.iter().enumerate() {
                        let l = b * sys.width + d;
                        total += wa * wb * (u[i] * u[l] + p[i * k + l]);
                    }
                }
                total
            };
            yy += y * y + sys.ids[j].map_or(0., |id| moment(id, id) - 2. * y * avg(id));
            for (a, &c) in cols.iter().enumerate() {
                rhs[a] += y * avg(c) - sys.ids[j].map_or(0., |id| moment(c, id));
                for (b, &d) in cols.iter().enumerate() {
                    normal[(a, b)] += moment(c, d)
                }
            }
        }
        let beta = normal
            .cholesky()
            .ok_or_else(|| invalid("unidentified conditional factor loading"))?
            .solve(&rhs);
        let noise = (yy - beta.dot(&rhs)) / f64::from(count);
        sys.measure(j, w, &cols, beta.as_slice(), noise)?;
    }
    Ok(())
}

/// Estimate a block-restricted, mixed-frequency dynamic factor system.
///
/// Fit independent stationary AR(1) factors or a full factor VAR with
/// unrestricted innovation covariance. Forecasts are finite-horizon
/// conditional projections even for unstable estimates. See the reported
/// companion radius. Aggregation applies to common and optional
/// idiosyncratic states alike. Filtered estimates use parameters estimated
/// on the whole selected vintage. Refit by cutoff for historical decisions.
///
/// # Arguments
///
/// * `spec` - [`crate::FactorSystemSpec`] combines a publication-dated model grid with
///   a series-by-factor loading mask and one idiosyncratic AR flag per series. Allow at
///   least one loading in every row. Choose two-step estimation or EM and optionally
///   replace independent factors with a full monthly VAR. The rotation specifies
///   orthogonal shock directions. The horizon counts months and the interval level is a
///   fraction in `(0, 1)`.
///
/// # Returns
///
/// Monthly latent states, conditional measurements and future Gaussian
/// bands in the original series units. Quarterly forecasts appear at quarter
/// ends, whereas common components and responses use rolling monthly
/// windows. Check `stable` before interpreting longer projections.
///
/// # Errors
///
/// Rejects deficient training support, invalid calendars, missing blocks,
/// nonorthogonal rotations, oversized systems and nonconvergent EM fits.
///
/// # References
///
/// Bańbura and Modugno (2014), [Maximum likelihood estimation of factor models
/// on datasets with arbitrary pattern of missing data](https://doi.org/10.1002/jae.2306),
/// describe EM with incomplete panels. This system also supports restricted
/// loading masks, explicit factor VAR lags and user-selected shock rotations.
///
/// # Examples
///
/// Keep an unobserved month on the grid to distinguish a pending
/// measurement from the forecasts beyond the grid.
///
/// ```
/// use finstack_quant_econ::{DynamicFactorSpec, FactorAggregation, FactorMethod,
///     FactorRelease, FactorSeries, FactorSystemSpec, factor_system};
///
/// let mut model = DynamicFactorSpec {
///     series: vec![], releases: vec![], first_month: 0, last_month: 6, cutoff: 190,
///     factors: 1, max_iterations: 150, tolerance: 0.0001,
/// };
/// for (name, amounts) in [
///     ("orders", [-1., 2., 0., 1., 2., -1.]),
///     ("survey", [1., 3., 2., 4., 2., 0.]),
/// ] {
///     model.series.push(FactorSeries {
///         name: name.into(), aggregation: FactorAggregation::Monthly,
///     });
///     for ((month, available), value) in [(0, 32), (1, 61), (2, 92),
///         (3, 122), (4, 153), (5, 183)].into_iter().zip(amounts)
///     {
///         model.releases.push(FactorRelease {
///             id: format!("{name}-{month}"), name: name.into(), month, available, value,
///         });
///     }
/// }
/// let fit = factor_system(&FactorSystemSpec {
///     model, method: FactorMethod::TwoStep, transition_lags: None,
///     allowed: vec![vec![true], vec![true]], autoregressive: vec![false, false],
///     horizon: 2, level: 0.9, rotation: None,
/// })?;
/// assert_eq!(fit.source_ids[6][0], None);
/// assert!(fit.nowcasts[6][0].is_some());
/// assert_eq!(fit.forecasts.len(), 2);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn factor_system(spec: &FactorSystemSpec) -> Result<FactorSystemFit> {
    let v = Vintage::new(&spec.model, spec.model.cutoff)?;
    let mut sys = System::new(spec, &v)?;
    let data = training(&spec.model, &v)?;
    let z = &data.full[..data.dates * v.width];
    initialize(spec, z, &mut sys)?;
    let mut iterations = 0;
    if spec.method == FactorMethod::Em {
        let mut old = kalman(z, &sys.model)?;
        loop {
            maximize(spec, z, &mut sys, &old)?;
            iterations += 1;
            let next = kalman(z, &sys.model)?;
            let change =
                (next.log_likelihood - old.log_likelihood) / (1. + old.log_likelihood.abs());
            if !change.is_finite() || change < -1e-9 {
                return Err(Error::Computation(
                    "restricted EM likelihood decreased".into(),
                ));
            }
            if change.abs() <= spec.model.tolerance {
                break;
            }
            if iterations >= spec.model.max_iterations {
                return Err(Error::Computation(
                    "restricted EM exhausted the iteration limit".into(),
                ));
            }
            old = next;
        }
    }
    sys.model.horizon = spec.horizon;
    let fit = kalman(&data.full, &sys.model)?;
    report(spec, &v, &sys, &fit, data.means, data.scales, iterations)
}
