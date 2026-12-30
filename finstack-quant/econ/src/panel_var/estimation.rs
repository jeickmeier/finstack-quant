//! Equation-wise panel GMM, common-support selection and structural analysis.
//!
//! Estimate each candidate on common dates before computing paths for the
//! winner. Bootstrap samples retain that choice. Serial diagnostics and the
//! innovation covariance use differenced residuals even for forward
//! deviations.

use super::{
    causality::exclusions,
    design::{Design, Sample, design},
    types::*,
};
use crate::{
    DynamicPanelFit, VarSpec, check_work, check_workspace,
    dynamic_panel::{estimate, invalid},
    series::var::{ROOT_LIMIT, companion_radius, responses, scaled_innovation_covariance, shares},
};
use finstack_quant_core::{
    Result,
    math::{elementary::log, linalg::rows_of, summation::neumaier_sum},
};
use nalgebra::DMatrix;
use std::collections::BTreeMap;

struct Fit {
    design: Design,
    equations: Vec<DynamicPanelFit>,
    model: PanelVarModel,
}

fn estimate_model(
    panel: &PanelVarData,
    spec: &PanelVarSpec,
    sample: &Sample,
    model: PanelVarModel,
) -> Result<Fit> {
    let design = design(panel, spec, model, sample)?;
    let mut equations = Vec::new();
    for j in 0..panel.names.len() {
        let (data, differences) = design.equation(j);
        let (fit, _) = estimate(
            data,
            design.names.clone(),
            design.instruments.clone(),
            spec.two_step,
            spec.windmeijer,
            differences,
        )?;
        equations.push(fit);
    }
    Ok(Fit {
        model,
        design,
        equations,
    })
}

fn score(fit: &Fit) -> Result<PanelVarScore> {
    let first = &fit.equations[0];
    let df = first.df * fit.equations.len();
    let objective = if first.two_step {
        // Exactly identified equations contribute zero by construction.
        Some(neumaier_sum(
            fit.equations.iter().filter_map(|f| f.hansen_j),
        )?)
    } else {
        None
    };
    let ln_n = log(first.entities as f64);
    Ok(PanelVarScore {
        model: fit.model,
        instruments: first.instruments.len(),
        df,
        objective,
        aic: objective.map(|x| x - 2. * df as f64),
        bic: objective.map(|x| x - ln_n * df as f64),
        hq: objective.map(|x| x - 2.01 * log(ln_n) * df as f64),
    })
}

struct Paths {
    covariance: DMatrix<f64>,
    irf: Vec<f64>,
    generalized: Vec<f64>,
    fevd: Vec<f64>,
    radius: f64,
}

fn paths(fit: &Fit, spec: &PanelVarSpec) -> Result<Paths> {
    let k = fit.equations.len();
    let n = fit.equations[0].rows.len();
    let var = VarSpec {
        lags: fit.model.lags,
        names: spec.panel.names.clone(),
        intercept: false,
        horizon: spec.horizon,
    };
    let beta: Vec<_> = fit
        .equations
        .iter()
        .flat_map(|f| f.coefficients.iter().copied())
        .collect();
    // For serially independent level innovations E[Δu Δu′] = 2Σ.
    let errors = DMatrix::from_fn(k, n, |j, i| {
        fit.equations[j].residuals[i] * std::f64::consts::FRAC_1_SQRT_2
    });
    let scales: Vec<_> = errors.row_iter().map(|row| row.amax()).collect();
    if scales.contains(&0.) {
        return Err(invalid("zero panel innovation variance"));
    }
    let covariance = DMatrix::from_row_slice(
        k,
        k,
        &scaled_innovation_covariance(errors.as_slice(), k, &scales)?,
    );
    let impact = covariance
        .clone()
        .cholesky()
        .ok_or_else(|| invalid("singular panel innovation covariance"))?
        .l();
    for j in 0..k {
        if impact[(j, j)] <= (16. * f64::EPSILON * k as f64).sqrt() * covariance[(j, j)].sqrt() {
            return Err(invalid("unresolved panel innovation covariance"));
        }
    }
    let radius = companion_radius(&beta, covariance.as_slice(), &var)?;
    let irf = responses(&beta, &impact, &var)?;
    let fevd = shares(&irf, &var)?;
    let marginal = DMatrix::from_fn(k, k, |i, j| covariance[(i, j)] / covariance[(j, j)].sqrt());
    let generalized = responses(&beta, &marginal, &var)?;
    Ok(Paths {
        covariance,
        irf,
        generalized,
        fevd,
        radius,
    })
}

fn resample(
    p: &PanelVarData,
    units: &BTreeMap<i32, Vec<usize>>,
    ids: &[i32],
) -> Result<PanelVarData> {
    if ids.len() != units.len() {
        return Err(invalid(
            "each bootstrap draw needs one ID per original issuer",
        ));
    }
    let mut rows = 0usize;
    for id in ids {
        let unit = units
            .get(id)
            .ok_or_else(|| invalid("unknown bootstrap issuer"))?;
        rows = rows.saturating_add(unit.len());
    }
    check_workspace(rows.saturating_mul(p.names.len()).saturating_mul(16))?;
    let mut out = PanelVarData {
        names: p.names.clone(),
        values: Vec::with_capacity(rows),
        entities: Vec::with_capacity(rows),
        periods: Vec::with_capacity(rows),
    };
    for (i, id) in ids.iter().enumerate() {
        let copy = i32::try_from(i).map_err(|_| invalid("too many bootstrap issuers"))?;
        for &r in &units[id] {
            out.entities.push(copy);
            out.periods.push(p.periods[r]);
            out.values.push(p.values[r].clone());
        }
    }
    Ok(out)
}

/// Fit a homogeneous panel VAR by dynamic GMM and identify recursive shocks.
///
/// All series are endogenous. Each equation uses issuer-level moments with
/// the same lag window. System GMM requires stationary initial conditions.
/// Forward deviations at t−1 use future observations from t to the end of
/// the calendar run. Serial tests always use first-difference errors. The
/// innovation covariance assumes serially independent level shocks.
/// Selection minimizes summed equation criteria on common dates. Responses
/// are finite-horizon paths, also returned when a fitted system is unstable.
///
/// # Arguments
///
/// * `spec` - [`crate::PanelVarSpec`] contains finite level vectors in recursive
///   shock order. Choose the transformation, instrument pooling and whether to
///   add level equations. Supply one or more lag and instrument windows,
///   enabling two steps for model selection or covariance correction. Set a
///   positive horizon in calendar periods. Each optional bootstrap draw must
///   list one original ID per entity, allowing repeats.
///
/// # Returns
///
/// The selected candidate index, scores and equation estimates in series
/// order. Impulse paths include impact and the final horizon, whereas variance
/// shares begin at step one. Check `stable` before extrapolating. Singular
/// exclusion tests have absent statistics and probabilities without dropping
/// the fitted equations.
///
/// # Errors
///
/// Rejects unsupported or excessive instruments, rank failures, invalid
/// calendars and resamples, nonfinite data and singular shock covariances.
/// A failed candidate or bootstrap refit aborts the request.
///
/// # References
///
/// - Andrews and Lu (2001). [Consistent model and moment selection procedures for
///   GMM estimation with application to dynamic panel data
///   models](https://doi.org/10.1016/S0304-4076(00)00077-4). The implementation
///   sums equation criteria for selection without claiming a joint chi-square
///   law.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{
///     PanelVarCriterion, PanelVarData, PanelVarModel, PanelVarSpec, PanelVarTransform, panel_var,
/// };
///
/// let fit = panel_var(&PanelVarSpec {
///     panel: PanelVarData {
///         names: vec!["sales".into(), "cost".into()],
///         entities: vec![1,1,1,1, 2,2,2,2, 3,3,3,3, 4,4,4,4],
///         periods: vec![1,2,3,4, 1,2,3,4, 1,2,3,4, 1,2,3,4],
///         values: vec![
///             vec![2.,1.], vec![3.,4.], vec![6.,3.], vec![4.,2.],
///             vec![1.,5.], vec![2.,3.], vec![5.,2.], vec![6.,3.],
///             vec![4.,3.], vec![5.,6.], vec![2.,1.], vec![4.,5.],
///             vec![3.,6.], vec![2.,1.], vec![4.,5.], vec![1.,2.],
///         ],
///     },
///     transform: PanelVarTransform::Fd, system: false, collapse: true,
///     two_step: false, windmeijer: false,
///     models: vec![PanelVarModel { lags: 1, min_lag: 2, max_lag: 2 }],
///     selection: PanelVarCriterion::Bic, horizon: 2, bootstrap: vec![],
/// })?;
/// assert_eq!(fit.irf.len(), 12);
/// assert_eq!(fit.fevd.len(), 8);
/// assert!(fit.scores[0].bic.is_none());
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn panel_var(spec: &PanelVarSpec) -> Result<PanelVarFit> {
    let panel = &spec.panel;
    let n = panel.values.len();
    let k = panel.names.len();
    if spec.horizon == 0
        || spec.models.is_empty()
        || spec.models.iter().any(|m| {
            m.lags == 0 || m.lags >= n || m.min_lag < 2 || m.max_lag < m.min_lag || m.max_lag >= n
        })
        || (!spec.two_step && (spec.windmeijer || spec.models.len() > 1))
    {
        return Err(invalid(
            "check model lags, horizon and two-step covariance or selection requirements",
        ));
    }
    let paths_size = spec
        .horizon
        .saturating_add(1)
        .saturating_mul(k)
        .saturating_mul(k)
        .saturating_mul(spec.bootstrap.len().saturating_add(3));
    check_workspace(paths_size.saturating_mul(6))?;
    let history = spec
        .models
        .iter()
        .map(|m| (m.lags + 1).max(m.min_lag))
        .max()
        .ok_or_else(|| invalid("missing models"))?;
    check_work(
        paths_size.saturating_mul(k).saturating_mul(history),
        "panel VAR dynamics",
    )?;
    check_work(
        n.saturating_mul(spec.models.len()).saturating_mul(history),
        "panel VAR models",
    )?;
    let sample = Sample::new(panel, history)?;
    let mut scores = Vec::new();
    let mut best = None;
    let mut selected = 0;
    let mut minimum = f64::INFINITY;
    for (index, &model) in spec.models.iter().enumerate() {
        let fit = estimate_model(panel, spec, &sample, model)?;
        let candidate = score(&fit)?;
        let value = match spec.selection {
            PanelVarCriterion::Aic => candidate.aic,
            PanelVarCriterion::Bic => candidate.bic,
            PanelVarCriterion::Hq => candidate.hq,
        };
        if best.is_none() || value.is_some_and(|v| v < minimum) {
            minimum = value.unwrap_or(0.);
            selected = index;
            best = Some(fit);
        }
        scores.push(candidate);
    }
    let fit = best.ok_or_else(|| invalid("no panel VAR selected"))?;
    let main = paths(&fit, spec)?;
    let granger = exclusions(&fit.equations, &panel.names, fit.model.lags)?;
    let mut bootstrap_irf = Vec::new();
    let mut bootstrap_fevd = Vec::new();
    if !spec.bootstrap.is_empty() {
        let mut units = BTreeMap::<i32, Vec<usize>>::new();
        for (r, &id) in panel.entities.iter().enumerate() {
            units.entry(id).or_default().push(r);
        }
        for ids in &spec.bootstrap {
            let draw = resample(panel, &units, ids)?;
            let run = Sample::new(&draw, history)?;
            let refit = estimate_model(&draw, spec, &run, fit.model)?;
            let response = paths(&refit, spec)?;
            bootstrap_irf.push(response.irf);
            bootstrap_fevd.push(response.fevd);
        }
    }
    Ok(PanelVarFit {
        names: panel.names.clone(),
        n_obs: fit.equations[0].rows.len(),
        selected,
        scores,
        equations: fit.equations,
        instrument_matrix: rows_of(&fit.design.z),
        covariance: rows_of(&main.covariance),
        spectral_radius: main.radius,
        stable: main.radius < ROOT_LIMIT,
        granger,
        irf: main.irf,
        generalized: main.generalized,
        fevd: main.fevd,
        bootstrap_irf,
        bootstrap_fevd,
    })
}
