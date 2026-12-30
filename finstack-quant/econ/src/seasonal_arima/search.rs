//! Common rows and deterministic order traversal.
//! Validate the full order list before choosing differences. Stepwise visits
//! only untried neighbors of the current winner after its first successful fit.
use super::{estimate::Problem, filter::prepare, types::*};
use crate::{
    check_finite, check_level, check_work, check_workspace, map_core_numeric,
    optimize::MAX_PARAMETERS,
};
use finstack_quant_core::{Error, Result};
use std::{cell::Cell, collections::BTreeSet};

impl SarimaOrder {
    pub(super) fn degrees(self) -> [usize; 4] {
        [self.p, self.q, self.seasonal_p, self.seasonal_q]
    }
    pub(super) fn dimension(self, period: usize) -> usize {
        let ar = self
            .p
            .saturating_add(period.saturating_mul(self.seasonal_p));
        let ma = self
            .q
            .saturating_add(period.saturating_mul(self.seasonal_q));
        ar.max(ma.saturating_add(1))
    }
    fn neighbor(self, other: Self) -> bool {
        self.degrees()
            .iter()
            .zip(other.degrees())
            .map(|(a, b)| a.abs_diff(b))
            .sum::<usize>()
            == 1
    }
}

fn invalid(reason: &str) -> Error {
    Error::Validation(format!("SARIMA {reason}"))
}

fn validate(s: &SarimaSpec) -> Result<usize> {
    let first = s
        .orders
        .first()
        .ok_or_else(|| invalid("requires candidate orders"))?;
    let n = s.y.len();
    if s.period == 0
        || s.period > i32::MAX as usize
        || s.horizon == 0
        || first.d > 2
        || first.seasonal_d > 1
        || (s.differencing.is_some() && s.fixed.is_some())
    {
        return Err(invalid(
            "requires a valid period, horizon, difference orders and deterministic term. Fixed parameters cannot use automatic differences",
        ));
    }
    check_level(s.level)?;
    let cols = s.x.first().map_or(0, Vec::len);
    if (s.x.is_empty() && !s.future_x.is_empty())
        || (!s.x.is_empty() && (cols == 0 || s.x.len() != n || s.future_x.len() != s.horizon))
        || s.x.iter().chain(&s.future_x).any(|row| row.len() != cols)
    {
        return Err(invalid(
            "level regressor rows must match the sample and horizon",
        ));
    }
    check_finite(
        s.y.iter()
            .chain(s.x.iter().flatten())
            .chain(s.future_x.iter().flatten()),
    )?;
    let lost = first.d + s.period * first.seasonal_d;
    let mut seen = BTreeSet::new();
    let mut max_state = 1;
    let mut burn = 0;
    check_workspace(s.orders.len().saturating_mul(80))?;
    for order in &s.orders {
        if order.d != first.d
            || order.seasonal_d != first.seasonal_d
            || (s.period < 2
                && (order.seasonal_p > 0 || order.seasonal_q > 0 || order.seasonal_d > 0))
            || order
                .degrees()
                .into_iter()
                .fold(0usize, usize::saturating_add)
                > MAX_PARAMETERS
            || !seen.insert(order.degrees())
        {
            return Err(invalid(
                "requires distinct comparable orders, at most 32 dynamic coefficients and seasonal period >= 2",
            ));
        }
        max_state = max_state.max(order.dimension(s.period));
        if s.method != SarimaMethod::Exact {
            burn = burn.max(
                order
                    .p
                    .saturating_add(s.period.saturating_mul(order.seasonal_p)),
            );
        }
    }
    if n <= lost.saturating_add(burn) {
        return Err(invalid("common conditioning sample leaves no observations"));
    }
    if let Some(f) = &s.fixed {
        if s.orders.len() != 1
            || first.degrees()
                != [
                    f.ar.len(),
                    f.ma.len(),
                    f.seasonal_ar.len(),
                    f.seasonal_ma.len(),
                ]
            || f.regression.len() != cols
            || !(f.variance > 0. && f.variance.is_finite())
            || !f.constant.is_finite()
            || (s.term == SarimaTerm::None && f.constant != 0.)
        {
            return Err(invalid(
                "fixed parameters require one matching order, term, regression and positive variance",
            ));
        }
        check_finite(
            f.ar.iter()
                .chain(&f.ma)
                .chain(&f.seasonal_ar)
                .chain(&f.seasonal_ma)
                .chain(&f.regression),
        )?;
    }
    // Bound both output paths, state matrices and the simultaneous regression.
    let matrices = max_state
        .saturating_pow(2)
        .saturating_add(cols.saturating_pow(2));
    let series = n.saturating_mul(cols + 3).saturating_add(s.horizon);
    check_workspace(matrices.saturating_add(series).saturating_mul(24))?;
    let per_horizon = max_state
        .saturating_pow(2)
        .saturating_add(lost)
        .saturating_add(cols);
    let mut work = s
        .horizon
        .saturating_mul(per_horizon)
        .saturating_mul(s.orders.len());
    if s.search == SarimaSearch::Stepwise {
        work = work.saturating_add(s.orders.len().saturating_pow(2));
    }
    check_work(work, "SARIMA forecast and order traversal")?;
    Ok(burn)
}

fn score(criterion: SarimaCriterion, fit: &SarimaFit) -> Result<f64> {
    match criterion {
        SarimaCriterion::Aic => Ok(fit.aic),
        SarimaCriterion::Aicc => fit.aicc.ok_or_else(|| invalid("AICc needs n > k + 1")),
        SarimaCriterion::Bic => Ok(fit.bic),
        SarimaCriterion::Hq => Ok(fit.hq),
    }
}

fn select(s: &SarimaSpec) -> Result<SarimaFit> {
    let burn = validate(s)?;
    let decision = s
        .differencing
        .map(|controls| super::difference::choose(s, controls))
        .transpose()?;
    let first = s.orders[0];
    let (d, seasonal_d) = decision
        .as_ref()
        .map_or((first.d, first.seasonal_d), |fit| (fit.d, fit.seasonal_d));
    if s.term == SarimaTerm::Drift && d + seasonal_d != 1 {
        return Err(invalid("drift requires exactly one selected difference"));
    }
    let data = prepare(s, burn, d, seasonal_d)?;
    let mut visited = vec![false; s.orders.len()];
    let mut best: Option<(f64, usize, SarimaFit)> = None;
    let mut candidates = Vec::new();
    let work = Cell::new(0);
    loop {
        let previous = best.as_ref().map(|(_, i, _)| *i);
        for (index, &candidate) in s.orders.iter().enumerate() {
            let order = SarimaOrder {
                d,
                seasonal_d,
                ..candidate
            };
            if visited[index]
                || (s.search == SarimaSearch::Stepwise
                    && previous.is_some_and(|i| !order.neighbor(s.orders[i])))
            {
                continue;
            }
            visited[index] = true;
            let problem = Problem {
                spec: s,
                data: &data,
                order,
                work: &work,
            };
            let result = problem
                .fit()
                .and_then(|fit| Ok((score(s.criterion, &fit)?, fit)));
            check_work(work.get(), "SARIMA search")?;
            let mut candidate = SarimaCandidate {
                index,
                order,
                score: None,
                failure: None,
            };
            match result {
                Ok((value, fit)) => {
                    candidate.score = Some(value);
                    if best.as_ref().is_none_or(|(prior, i, _)| {
                        value.total_cmp(prior).then(index.cmp(i)).is_lt()
                    }) {
                        best = Some((value, index, fit));
                    }
                }
                Err(err) => candidate.failure = Some(err.to_string()),
            }
            candidates.push(candidate);
            if s.search == SarimaSearch::Stepwise && previous.is_none() && best.is_some() {
                break;
            }
        }
        if s.search == SarimaSearch::Grid || previous == best.as_ref().map(|(_, i, _)| *i) {
            break;
        }
    }
    let Some((_, _, mut fit)) = best else {
        let failures = candidates
            .iter()
            .take(5)
            .map(|c| {
                format!(
                    "order {}: {}",
                    c.index,
                    c.failure.as_deref().unwrap_or("no score")
                )
            })
            .collect::<Vec<_>>();
        return Err(invalid(&format!(
            "no successful candidate ({})",
            failures.join(", ")
        )));
    };
    fit.candidates = candidates;
    if let Some(selected) = decision {
        fit.seasonal_test = selected.seasonal;
        fit.ordinary_tests = selected.ordinary;
    }
    Ok(fit)
}

/// Estimate or filter a regression with multiplicative seasonal ARIMA disturbances.
///
/// Subtract level regressors before differencing. AR factors have negative
/// polynomial signs and MA factors have positive signs. Exact likelihood
/// conditions on the observations lost to differencing and initializes the
/// stationary process with its unconditional covariance. CSS conditions on
/// the maximum expanded AR lag across candidates. Grid and stepwise searches
/// retain failures. Nonlinear optima and stepwise order choices can be local.
/// Optional automatic differencing applies a joint seasonal HEGY test
/// followed by sequential KPSS tests before comparing any ARMA scores.
///
/// Supply distinct orders with common differences and at most 32 dynamic
/// coefficients per order. Seasonal terms require a period of at least two.
/// Fixed filtering requires a single matching order and excludes automatic
/// differencing. See [`crate::SarimaSpec`] for the regressor and drift rules.
///
/// # Arguments
///
/// * `spec` - Use [`crate::SarimaSpec`] for finite, consecutive levels and a
///   positive horizon. If fitting level regressors, give one finite row for each
///   sample date and forecast step, with identical column order throughout. Supply
///   distinct comparable orders, a likelihood method and a coverage fraction in (0,
///   1). For fixed filtering use one matching order without automatic differencing.
///
/// # Returns
///
/// The winning [`crate::SarimaFit`] includes a trace for every visited order.
/// A rejected candidate has a failure reason in place of its score. Unvisited
/// orders in a stepwise search have no trace entry. Gaussian limits cover
/// individual future levels conditional on the supplied regressors.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{sarima, SarimaCriterion, SarimaFixed, SarimaMethod,
///     SarimaOrder, SarimaSearch, SarimaSpec, SarimaTerm};
///
/// let spec = SarimaSpec {
///     y: vec![3., 2., 1., 4.], x: vec![], future_x: vec![],
///     orders: vec![SarimaOrder {
///         p: 1, d: 0, q: 0, seasonal_p: 0, seasonal_d: 0, seasonal_q: 0,
///     }],
///     period: 1, differencing: None, method: SarimaMethod::Exact,
///     term: SarimaTerm::None, search: SarimaSearch::Grid,
///     criterion: SarimaCriterion::Aic, horizon: 2, level: 0.95,
///     fixed: Some(SarimaFixed {
///         ar: vec![0.5], ma: vec![], seasonal_ar: vec![], seasonal_ma: vec![],
///         regression: vec![], constant: 0., variance: 2.,
///     }),
/// };
/// let fit = sarima(&spec)?;
/// assert_eq!(fit.iterations, 0);
/// assert_eq!(fit.forecasts, [2., 1.]);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # Errors
///
/// Rejects invalid orders or dimensions, excessive work and empty samples.
/// A search fails when no candidate has admissible roots, a resolved scale
/// and a defined selection criterion.
///
/// # References
///
/// - Hyndman and Athanasopoulos (2021),
///   [Forecasting: Principles and Practice](https://otexts.com/fpp3/arima.html).
///   Chapter 9 covers differencing, ARIMA equations and forecasts.
/// - Hyndman and Khandakar (2008),
///   [Automatic Time Series Forecasting: The forecast Package for R](https://www.jstatsoft.org/article/view/v027i03).
///   Related stepwise approach. Here the caller supplies candidate orders and
///   automatic differencing uses HEGY followed by KPSS.
pub fn sarima(spec: &SarimaSpec) -> Result<SarimaFit> {
    select(spec).map_err(|e| map_core_numeric("SARIMA", e))
}
