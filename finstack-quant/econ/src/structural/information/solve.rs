//! Matrix validation, shared filtering and information experiments.
//!
//! [`crate::information()`] dispatches on the specification. Likelihood comparisons
//! share observations across candidates, and revision regressions require forecasts of
//! the same target.

use super::{InformationFit, InformationSpec, Rows, allocation, averages};
use crate::{
    Covariance, HacKernel, KalmanSpec, LinearSpec, check_finite, check_work, check_workspace,
};
use finstack_quant_core::{Error, Result, math::linalg::validate_covariance_matrix};
use nalgebra::DMatrix;

pub(super) type Mat = DMatrix<f64>;

pub(super) const TOL: f64 = 1e-11;
pub(super) const LIMIT: usize = 2000;

pub(super) fn invalid(message: &str) -> Error {
    Error::Validation(format!("Information: {message}"))
}

pub(super) fn failed(message: &str) -> Error {
    Error::Computation(format!("Information: {message}"))
}

pub(super) fn matrix(rows: &[Vec<f64>], n: usize, m: usize) -> Result<Mat> {
    if n == 0 || m == 0 || rows.len() != n || rows.iter().any(|row| row.len() != m) {
        return Err(invalid("nonempty aligned matrices required"));
    }
    check_workspace(n.saturating_mul(m).saturating_mul(32))?;
    check_finite(rows.iter().flatten())?;
    Ok(Mat::from_row_iterator(n, m, rows.iter().flatten().copied()))
}

pub(super) fn covariance(rows: &[Vec<f64>], n: usize) -> Result<Mat> {
    check_work(
        n.saturating_pow(3).saturating_mul(16),
        "information eigensystem",
    )?;
    let value = matrix(rows, n, n)?;
    validate_covariance_matrix(value.as_slice(), n)?;
    Ok(symmetric(&value))
}

pub(super) fn symmetric(value: &Mat) -> Mat {
    value * 0.5 + value.transpose() * 0.5
}

pub(super) fn rows(m: &Mat) -> Rows {
    m.row_iter()
        .map(|row| row.iter().copied().collect())
        .collect()
}

pub(super) fn flat(m: &Mat) -> Vec<f64> {
    m.transpose().as_slice().to_vec()
}

pub(super) fn stable(a: &Mat, q: &Mat) -> Result<Mat> {
    let n = a.nrows();
    let values = crate::linear_states::stationary_covariance(&flat(a), q.as_slice(), n)?;
    Ok(Mat::from_row_slice(n, n, &values))
}

pub(super) fn discrepancy(left: &Mat, right: &Mat) -> Result<f64> {
    let difference = left - right;
    if !difference.iter().all(|v| v.is_finite()) {
        return Err(failed("nonfinite iterate"));
    }
    Ok(difference.amax() / left.amax().max(right.amax()).max(1.))
}

fn estimate(systems: &[KalmanSpec], data: &[Vec<Option<f64>>]) -> Result<InformationFit> {
    let m = data.first().map_or(0, Vec::len);
    if m == 0
        || systems.is_empty()
        || data.iter().any(|row| row.len() != m)
        || !data.iter().flatten().any(Option::is_some)
    {
        return Err(invalid(
            "likelihood requires candidates and a rectangular observed sample",
        ));
    }
    check_workspace(
        data.len()
            .saturating_mul(m)
            .saturating_mul(8)
            .saturating_add(systems.len()),
    )?;
    let mut work = 0_usize;
    let mut log_likelihoods = Vec::with_capacity(systems.len());
    let mut selected = 0;
    for (i, system) in systems.iter().enumerate() {
        let n = system.initial_mean.len();
        if system.observation_offset.len() != m
            || system.horizon != 0
            || n == 0
            || system.initial_covariance.len() != n.saturating_mul(n)
            || system.state_offset.len() != n
            || system.process_covariance.len() != system.initial_covariance.len()
            || system.transition.len() != system.initial_covariance.len()
            || system.measurement_covariance.len() != m.saturating_mul(m)
            || system.observation.len() != n.saturating_mul(m)
        {
            return Err(invalid(
                "candidate systems need conformable matrices, shared observables and zero forecast horizon",
            ));
        }
        work = work.saturating_add(
            n.saturating_add(m)
                .saturating_pow(3)
                .saturating_mul(data.len()),
        );
        check_work(work, "information likelihood grid")?;
        check_workspace(n.saturating_add(m).saturating_pow(2).saturating_mul(16))?;
        let request = crate::LinearStateSpec {
            system: system.clone(),
            y: data.iter().flatten().map(|x| x.unwrap_or(0.)).collect(),
            observed: data.iter().flatten().map(Option::is_some).collect(),
            initialization: crate::StateInitialization::Explicit,
            cross: None,
            observation_path: None,
            regularization: 0.,
        };
        let value = crate::linear_states::state_likelihood(&request)?;
        if !value.is_finite() {
            return Err(failed("nonfinite information likelihood"));
        }
        if i == 0 || value > log_likelihoods[selected] {
            selected = i;
        }
        log_likelihoods.push(value);
    }
    Ok(InformationFit::Estimate {
        log_likelihoods,
        selected,
    })
}

fn revisions(
    realized: &[f64],
    current: &[f64],
    previous: &[f64],
    bandwidth: usize,
) -> Result<InformationFit> {
    let n = realized.len();
    if current.len() != n || previous.len() != n || n < 3 || bandwidth >= n {
        return Err(invalid(
            "match at least three target dates and choose a shorter HAC bandwidth",
        ));
    }
    check_workspace(n.saturating_mul(24))?;
    let changes = current
        .iter()
        .zip(previous)
        .map(|(v, p)| v - p)
        .collect::<Vec<_>>();
    let errors = realized
        .iter()
        .zip(current)
        .map(|(v, p)| v - p)
        .collect::<Vec<_>>();
    let specification = LinearSpec {
        names: vec!["revision".into()],
        intercept: true,
        covariance: Covariance::Hac {
            bandwidth,
            kernel: HacKernel::Bartlett,
        },
        level: 0.95,
        weights: None,
        periods: None,
        clusters: None,
        other_clusters: None,
    };
    crate::linear(&changes, &errors, &specification)
        .map(|fit| InformationFit::Revisions { fit: Box::new(fit) })
}

/// Solve an information experiment and report its equilibrium diagnostics.
///
/// # Arguments
///
/// * `spec` - [`crate::InformationSpec`]. Choose the experiment before setting axes.
///   Gaussian and strategic problems use state-ordered covariance and loss inputs, with
///   capacity in bits per period or loss per nat. Dynamic regimes are chronological and
///   the last persists. Sticky and dispersed experiments take a positive horizon
///   including impact and optional complete observation rows. Likelihood comparisons use
///   a common sample with explicit missing cells. Revision regressions require at least
///   three matching target dates across all three series.
///
/// # Returns
///
/// An [`crate::InformationFit`] variant matching the experiment. Gaussian allocations
/// report posterior uncertainty and information use. For sticky or dispersed beliefs,
/// inspect the tail diagnostic alongside the finite responses.
///
/// # Errors
///
/// Rejects indefinite covariances, infeasible budgets, malformed axes, excessive
/// work, singular systems and unresolved fixed points. Inspect `truncated` before
/// treating a finite moving average as an infinite history.
///
/// # References
///
/// - Maćkowiak, Matějka and Wiederholt (2023), [Rational Inattention: A
///   Review](https://doi.org/10.1257/jel.20211524). Background for the endogenous
///   signal experiments. Sticky-information cohorts instead supply exogenous update
///   probabilities.
///
/// # Examples
///
/// Allocate one bit to a scalar state with prior variance four. Omitting a transition
/// requests a single tracking decision.
///
/// ```
/// use finstack_quant_econ::{InformationBudget, InformationFit, InformationSpec, information};
///
/// let fit = information(&InformationSpec::Gaussian {
///     prior: vec![vec![4.0]], loss: vec![vec![1.0]],
///     budget: InformationBudget::Bits(1.0), transition: None, discount: None, target: None,
/// })?;
/// assert!(matches!(fit, InformationFit::Gaussian(allocation) if allocation.rank == 1));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn information(spec: &InformationSpec) -> Result<InformationFit> {
    match spec {
        InformationSpec::Gaussian {
            prior,
            loss,
            budget,
            transition,
            discount,
            target,
        } => allocation::gaussian(
            prior,
            loss,
            *budget,
            transition.as_deref(),
            discount.unwrap_or(0.),
            target.as_deref(),
        ),
        InformationSpec::Dynamic {
            initial,
            transition,
            loss,
            discount,
            regimes,
        } => allocation::dynamic(initial, transition, loss, *discount, regimes),
        InformationSpec::Strategic {
            prior,
            exposures,
            coupling,
            weights,
            budget,
        } => allocation::strategic(prior, exposures, coupling, weights, *budget),
        InformationSpec::Estimate {
            systems,
            observations,
        } => estimate(systems, observations),
        InformationSpec::Revisions {
            realized,
            current,
            previous,
            bandwidth,
        } => revisions(realized, current, previous, *bandwidth),
        InformationSpec::Household {
            persistence,
            households,
        } => allocation::household(*persistence, households),
        InformationSpec::Sticky {
            lag,
            lead,
            covariance,
            cohorts,
            horizon,
            observations,
        } => averages::sticky(
            lag,
            lead,
            covariance,
            cohorts,
            *horizon,
            observations.as_deref(),
        ),
        InformationSpec::Dispersed {
            transition,
            covariance,
            common,
            private,
            feedback,
            horizon,
            observations,
        } => averages::dispersed(
            transition,
            covariance,
            common,
            private,
            feedback,
            *horizon,
            observations.as_deref(),
        ),
    }
}
