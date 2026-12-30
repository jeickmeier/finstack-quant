//! Quarterly autoregressive distributed lags. All lags refer to calendar
//! ordinals, including when an issuer skipped a filing or a driver is missing.

use crate::{
    Covariance, LinearFit, LinearSpec, check_finite, check_names, check_workspace, linear,
    series::var::{ROOT_LIMIT, ar_radius},
};
use finstack_quant_core::math::elementary;
use finstack_quant_core::{Error, Result, math::summation::scaled_dot_pairs};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Autoregressive and distributed lag counts in calendar periods.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct ArdlOrder {
    /// Previous outcomes. Forecast ARDL permits zero while panel ARDL requires at least one.
    pub p: usize,
    /// Last lag of each driver, zero for contemporaneous inputs only.
    pub q: usize,
}

/// A common set of drivers and a predeclared grid of lag orders.
///
/// [`crate::ardl()`] requires the lags of the largest candidate orders
/// even when fitting a shorter equation. A missing quarter can therefore
/// exclude several target dates from every score.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ArdlSpec {
    /// Distinct driver names in column order at each lag. Include at least one.
    pub names: Vec<String>,
    /// Unique candidates in tie-breaking order. At least one stable fit is required.
    pub orders: Vec<ArdlOrder>,
    /// Include Q2, Q3 and Q4 indicators. Periods divisible by four are fiscal Q1.
    #[serde(default)]
    pub seasonal: bool,
    /// Earliest fiscal quarter for outcomes and their lagged inputs, inclusive.
    /// Omit to allow the entire supplied history.
    #[serde(default)]
    pub start: Option<i32>,
}

/// Inputs for projecting a frozen ARDL equation over calendar quarters.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ArdlPredictionSpec {
    /// Released outcomes paired as `(period, value)` in target units. The last quarter anchors the recursion.
    pub history: Vec<(i32, f64)>,
    /// Historical and projected driver rows paired as `(period, values)` in fitted `spec.names` order.
    pub drivers: Vec<(i32, Vec<f64>)>,
    /// Inclusive final fiscal quarter ordinal strictly after the last released outcome.
    pub end: i32,
}

/// Deterministic conditional mean forecasts from a frozen ARDL equation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ArdlPrediction {
    /// Chronological projected fiscal quarter ordinals after the last released outcome through `end`.
    pub periods: Vec<i32>,
    /// Conditional mean forecasts in target units aligned with `periods`.
    pub mean: Vec<f64>,
}

/// Common-sample fit diagnostics, including unstable candidates.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ArdlScore {
    /// Candidate outcome lag count and largest included driver lag.
    pub order: ArdlOrder,
    /// Gaussian BIC, including the estimated innovation variance in the penalty.
    pub bic: f64,
    /// Largest inverse root modulus of the autoregressive polynomial.
    pub spectral_radius: f64,
    /// Whether the autoregressive terms permit a stationary recursion.
    pub stable: bool,
}

/// A frozen quarterly equation selected by BIC on one common sample.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ArdlFit {
    /// Requested drivers, seasonality and candidate order grid.
    pub spec: ArdlSpec,
    /// First stable candidate attaining the lowest BIC.
    pub order: ArdlOrder,
    /// Intercept, outcome lags, drivers by lag then column and optional season indicators.
    pub terms: Vec<String>,
    /// Slopes in original outcome units per unit of each term.
    pub coefficients: Vec<f64>,
    /// Full design rank including intercept and season indicators.
    pub rank: usize,
    /// Chronological fiscal ordinals and one-step observed-minus-fitted innovations.
    pub residuals: Vec<(i32, f64)>,
    /// Quarters in the training window missing an outcome, driver or required lag.
    pub excluded: Vec<i32>,
    /// Diagnostics in the requested order on the same retained quarters.
    pub scores: Vec<ArdlScore>,
    /// Companion spectral radius of the selected outcome dynamics.
    pub spectral_radius: f64,
}

impl ArdlSpec {
    pub(crate) fn validate(&self) -> Result<()> {
        check_workspace(
            self.orders
                .len()
                .saturating_add(self.names.len())
                .saturating_mul(8),
        )?;
        check_names(&self.names, true)?;
        let mut seen = BTreeSet::new();
        if self.names.is_empty()
            || self.orders.is_empty()
            || self.orders.iter().any(|order| !seen.insert(*order))
        {
            return Err(Error::Validation(
                "ARDL needs drivers and a nonempty grid of distinct orders".into(),
            ));
        }
        let bytes = self.names.iter().map(String::len).sum::<usize>();
        for &order in &self.orders {
            // Charge generated labels as well as the numerical design. This
            // bounds lag counts before any conversion to a calendar offset.
            check_workspace(
                self.width(order)
                    .saturating_mul(12)
                    .saturating_add(bytes.saturating_mul(order.q.saturating_add(1))),
            )?;
        }
        Ok(())
    }

    fn width(&self, order: ArdlOrder) -> usize {
        self.names
            .len()
            .saturating_mul(order.q.saturating_add(1))
            .saturating_add(order.p)
            .saturating_add(if self.seasonal { 4 } else { 1 })
    }

    fn terms(&self, order: ArdlOrder) -> Vec<String> {
        let mut terms = vec!["intercept".to_owned()];
        terms.extend((1..=order.p).map(|lag| format!("outcome[{lag}]")));
        for lag in 0..=order.q {
            terms.extend(self.names.iter().map(|name| format!("{name}[t-{lag}]")));
        }
        if self.seasonal {
            terms.extend((2..=4).map(|quarter| format!("Q{quarter}")));
        }
        terms
    }

    // The identical calendar lookup and column order apply to estimation,
    // scenario projection and recursive simulation.
    fn append_row(
        &self,
        order: ArdlOrder,
        period: i32,
        outcome: impl Fn(i32) -> Option<f64>,
        driver: impl Fn(i32, usize) -> Option<f64>,
        row: &mut Vec<f64>,
    ) -> Result<()> {
        for lag in 1..=order.p {
            row.push(
                period
                    .checked_sub(lag as i32)
                    .and_then(&outcome)
                    .ok_or_else(|| {
                        Error::Validation(format!("missing outcome lag {lag} at quarter {period}"))
                    })?,
            );
        }
        for lag in 0..=order.q {
            let date = period.checked_sub(lag as i32);
            for column in 0..self.names.len() {
                row.push(
                    date.and_then(|t| driver(t, column))
                        .filter(|value| value.is_finite())
                        .ok_or_else(|| {
                            Error::Validation(format!(
                                "missing or invalid driver lag {lag} at quarter {period}"
                            ))
                        })?,
                );
            }
        }
        if self.seasonal {
            row.extend((1..=3).map(|slot| f64::from(period.rem_euclid(4) == slot)));
        }
        Ok(())
    }
}

fn steps(from: i32, to: i32) -> Result<usize> {
    usize::try_from(i64::from(to) - i64::from(from))
        .ok()
        .filter(|&n| n > 0)
        .ok_or_else(|| Error::Validation("projection must end after the last observation".into()))
}

// Retain the winning regression on the common lag-grid sample for symmetry
// tests and reporting. Only the frozen equation escapes into a public fit.
pub(crate) struct Selection {
    pub(crate) equation: LinearFit,
    pub(crate) order: ArdlOrder,
    pub(crate) design: Vec<f64>,
    pub(crate) target: Vec<f64>,
    spec: ArdlSpec,
    periods: Vec<i32>,
    excluded: Vec<i32>,
    scores: Vec<ArdlScore>,
    spectral_radius: f64,
}

impl Selection {
    pub(crate) fn into_fit(self) -> ArdlFit {
        ArdlFit {
            spec: self.spec,
            order: self.order,
            terms: self.equation.names,
            coefficients: self.equation.coefficients,
            rank: self.equation.rank,
            residuals: self
                .periods
                .into_iter()
                .zip(self.equation.residuals)
                .collect(),
            excluded: self.excluded,
            scores: self.scores,
            spectral_radius: self.spectral_radius,
        }
    }
}

/// Estimate on visible quarters only. No lag may precede the window start.
/// Every order uses the same complete rows, even when a shorter lag would
/// recover an extra observation. Any unidentified candidate fails the grid.
///
/// # Arguments
///
/// * `spec` - Driver labels, candidate orders and quarterly indicators.
/// * `y` - Released outcomes by fiscal quarter, in target units.
/// * `x` - Driver vectors by quarter in the order of `spec.names`. Only
///   quarters through the latest outcome are used.
/// * `start` - Inclusive earliest quarter for both the outcome and its inputs.
pub(crate) fn select(
    spec: &ArdlSpec,
    y: &BTreeMap<i32, f64>,
    x: &BTreeMap<i32, Vec<f64>>,
    start: i32,
) -> Result<Selection> {
    spec.validate()?;
    let mut window = y.range(start..);
    let (&first, _) = window
        .next()
        .ok_or_else(|| Error::Validation("no ARDL outcomes in the training window".into()))?;
    let last = window.next_back().map_or(first, |(&t, _)| t);
    let max_width = spec
        .orders
        .iter()
        .map(|&o| spec.width(o))
        .max()
        .unwrap_or_default();
    let rows = usize::try_from(i64::from(last) - i64::from(first) + 1)
        .map_err(|_| Error::Validation("ARDL calendar too large".into()))?;
    check_workspace(
        // Include the retained design while fitting the next candidate.
        rows.saturating_mul(max_width.saturating_mul(14).saturating_add(32))
            .saturating_add(spec.orders.len().saturating_mul(8)),
    )?;
    crate::checks::check_work(
        rows.saturating_mul(max_width)
            .saturating_mul(max_width)
            .saturating_mul(spec.orders.len()),
        "ARDL grid",
    )?;
    let p = spec
        .orders
        .iter()
        .map(|o| o.p as i32)
        .max()
        .unwrap_or_default();
    let q = spec
        .orders
        .iter()
        .map(|o| o.q as i32)
        .max()
        .unwrap_or_default();
    let (periods, excluded): (Vec<_>, Vec<_>) = (first..=last).partition(|&t| {
        t.checked_sub(p.max(q)).is_some_and(|s| s >= start)
            && (t - p..=t).all(|k| y.contains_key(&k))
            && (t - q..=t).all(|k| x.contains_key(&k))
    });
    let target: Vec<_> = periods.iter().map(|t| y[t]).collect();
    let mut scores = Vec::with_capacity(spec.orders.len());
    let mut best = None;
    let mut best_bic = f64::INFINITY;
    for &order in &spec.orders {
        let mut design = Vec::with_capacity(target.len() * (spec.width(order) - 1));
        for &period in &periods {
            spec.append_row(
                order,
                period,
                |t| y.get(&t).copied(),
                |t, i| {
                    x.get(&t)
                        .filter(|r| r.len() == spec.names.len())
                        .map(|r| r[i])
                },
                &mut design,
            )?;
        }
        let equation = linear(
            &design,
            &target,
            &LinearSpec {
                periods: None,
                names: spec.terms(order).into_iter().skip(1).collect(),
                intercept: true,
                covariance: Covariance::Classical,
                level: 0.95,
                weights: None,
                clusters: None,
                other_clusters: None,
            },
        )?;
        let n = equation.n_obs as f64;
        if equation.negligible_residuals || equation.rss == 0.0 {
            return Err(Error::Validation(
                "ARDL BIC requires positive innovation variance".into(),
            ));
        }
        let bic = n
            * (1.0 + elementary::log(std::f64::consts::TAU) + elementary::log(equation.rss)
                - elementary::log(n))
            + (equation.rank + 1) as f64 * elementary::log(n);
        let spectral_radius = ar_radius(&equation.coefficients[1..1 + order.p])?;
        let stable = spectral_radius < ROOT_LIMIT;
        scores.push(ArdlScore {
            order,
            bic,
            spectral_radius,
            stable,
        });
        if stable && bic < best_bic {
            best_bic = bic;
            best = Some((order, equation, spectral_radius, design));
        }
    }
    let (order, equation, spectral_radius, design) = best.ok_or_else(|| {
        Error::Validation("all ARDL candidates have unstable outcome dynamics".into())
    })?;
    Ok(Selection {
        spec: spec.clone(),
        order,
        equation,
        design,
        target,
        periods,
        excluded,
        scores,
        spectral_radius,
    })
}

/// Project conditional means from the first unreported quarter through the target.
///
/// # Arguments
///
/// * `fit` - Frozen equation including the selected order and ordered coefficients.
/// * `y` - Released outcome history by quarter. Its last key anchors the recursion.
/// * `x` - Historical and projected driver vectors by quarter in fitted name order.
/// * `end` - Inclusive final fiscal quarter after the last released outcome.
pub(crate) fn project(
    fit: &ArdlFit,
    y: &BTreeMap<i32, f64>,
    x: &BTreeMap<i32, Vec<f64>>,
    end: i32,
) -> Result<BTreeMap<i32, f64>> {
    let mut projection = Recursion::new(fit, y, end)?;
    let first = projection.first;
    let path = projection.run(
        |t, i| {
            x.get(&t)
                .filter(|r| r.len() == fit.spec.names.len())
                .map(|r| r[i])
        },
        |_| Some(0.0),
    )?;
    Ok((first..=end).zip(path.iter().copied()).collect())
}

/// Fit an autoregressive distributed lag model by BIC across stable order candidates.
///
/// All equations include an intercept and contemporaneous drivers. Calendar
/// gaps never shorten a lag. Supply only versions known at the decision day,
/// for example by first selecting them with [`crate::releases_as_of()`].
///
/// # Arguments
///
/// * `x` - Flatten the finite driver matrix by quarter, then by driver in `spec.names`
///   order. Supply `periods.len()` rows with one value per named series, including
///   quarters where the outcome is missing. Keep each driver's units consistent across
///   dates and omit the intercept and lag columns, which are constructed internally.
/// * `y` - One outcome per entry of `periods`, in the units to forecast. Use `Some` for
///   a finite observed value, including a genuine zero. A `None` removes that date and
///   any candidate training row that needs it as an outcome lag.
/// * `periods` - Distinct fiscal quarter ordinals aligned with `x` and `y`. Input rows
///   can arrive out of order. Consecutive quarters differ by one and gaps stay missing.
///   With seasonal indicators, ordinals divisible by four denote fiscal Q1.
/// * `spec` - [`crate::ArdlSpec`] defines the driver columns and a nonempty ordered
///   grid of distinct lag pairs. Each `p` counts previous outcomes and `q` includes
///   driver lags zero through `q`. Optional `start` also bounds the earliest eligible
///   lag. The grid determines the common sample and breaks BIC ties.
///
/// # Returns
///
/// The first stable minimizer in request order, with named coefficients,
/// chronological innovations, excluded quarters and a common-sample score
/// for every candidate including unstable alternatives. Pass the frozen
/// fit to [`crate::predict_ardl()`] or [`crate::simulate_ardl()`].
///
/// # Errors
///
/// Rejects invalid grids, mismatched dimensions, duplicate periods, nonfinite inputs,
/// rank-deficient designs or lag grids where every candidate has unstable dynamics.
///
/// # References
///
/// Schwarz (1978), [Estimating the Dimension of a Model](https://doi.org/10.1214/aos/1176344136),
/// gives the information criterion. Here the candidates share the same
/// complete calendar rows and selection excludes unstable autoregressions.
///
/// # Examples
///
/// Fit a contemporaneous driver and project two quarters without refitting.
///
/// ```
/// use finstack_quant_econ::{ardl, predict_ardl, ArdlOrder, ArdlSpec, ArdlPredictionSpec};
///
/// let fit = ardl(
///     &[10., 13., 12., 15., 18., 16.],
///     &[Some(4.), Some(5.), Some(6.), Some(5.), Some(8.), Some(7.)],
///     &[1, 2, 3, 4, 5, 6],
///     &ArdlSpec {
///         names: vec!["orders".into()], orders: vec![ArdlOrder { p: 0, q: 0 }],
///         seasonal: false, start: None,
///     },
/// )?;
/// let forecast = predict_ardl(&fit, &ArdlPredictionSpec {
///     history: vec![(6, 7.)],
///     drivers: vec![(7, vec![17.]), (8, vec![18.])],
///     end: 8,
/// })?;
/// assert_eq!(forecast.periods, [7, 8]);
/// assert_eq!(forecast.mean.len(), 2);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn ardl(x: &[f64], y: &[Option<f64>], periods: &[i32], spec: &ArdlSpec) -> Result<ArdlFit> {
    select_rows(x, y, periods, spec).map(Selection::into_fit)
}

pub(crate) fn select_rows(
    x: &[f64],
    y: &[Option<f64>],
    periods: &[i32],
    spec: &ArdlSpec,
) -> Result<Selection> {
    spec.validate()?;
    let n = periods.len();
    let k = spec.names.len();
    if y.len() != n
        || x.len()
            != n.checked_mul(k)
                .ok_or_else(|| Error::Validation("ARDL dimensions overflow".into()))?
    {
        return Err(Error::Validation(
            "ARDL periods, outcomes and driver rows must align".into(),
        ));
    }
    check_workspace(n.saturating_mul(k.saturating_add(4)))?;
    check_finite(x)?;
    if y.iter().flatten().any(|v| !v.is_finite()) {
        return Err(Error::Validation(
            "all present ARDL outcomes must be finite".into(),
        ));
    }
    let mut y_map = BTreeMap::new();
    let mut x_map = BTreeMap::new();
    for (i, &period) in periods.iter().enumerate() {
        if x_map
            .insert(period, x[i * k..(i + 1) * k].to_vec())
            .is_some()
        {
            return Err(Error::Validation("duplicate period in ARDL sample".into()));
        }
        if let Some(value) = y[i] {
            y_map.insert(period, value);
        }
    }
    select(spec, &y_map, &x_map, spec.start.unwrap_or(i32::MIN))
}

/// Project conditional means recursively from a frozen ARDL equation over calendar quarters.
///
/// # Arguments
///
/// * `fit` - Pass the complete [`crate::ArdlFit`] returned by [`crate::ardl()`]. Its
///   selected order, term sequence and coefficients fix the recursion. Preserve the
///   original driver names, scales and fiscal season convention.
/// * `spec` - [`crate::ArdlPredictionSpec`] supplies unique fiscal ordinals paired with
///   released outcomes and driver rows. The latest outcome anchors step zero. Include
///   the required outcome lags and every driver row needed from the earliest lag
///   through the inclusive `end`, strictly after that anchor. Order each driver vector
///   as in `fit.spec.names`.
///
/// # Returns
///
/// A conditional mean in target units for every quarter from the successor
/// of the last observed outcome through `end`. Forecasts replace missing
/// future outcome lags as the recursion advances. Driver rows stay fixed.
///
/// # Errors
///
/// Rejects invalid or unstable equations, duplicate or nonfinite inputs, missing
/// required driver or outcome lags, or projections that fail to advance past `history`.
///
/// # References
///
/// Hyndman and Athanasopoulos (2021), *Forecasting: Principles and Practice*, 3rd ed.,
/// [Forecasting with regression](https://otexts.com/fpptr/forecasting-regression.html),
/// distinguish forecasts with assumed drivers from retrospective reruns
/// using realized values. This recursion takes the supplied path as given.
pub fn predict_ardl(fit: &ArdlFit, spec: &ArdlPredictionSpec) -> Result<ArdlPrediction> {
    fit.spec.validate()?;
    let k = fit.spec.names.len();
    check_workspace(
        spec.history
            .len()
            .saturating_add(spec.drivers.len().saturating_mul(k.saturating_add(2)))
            .saturating_mul(4),
    )?;
    let mut y_map = BTreeMap::new();
    for &(period, value) in &spec.history {
        if !value.is_finite() {
            return Err(Error::Validation(
                "ARDL outcome history values must be finite".into(),
            ));
        }
        if y_map.insert(period, value).is_some() {
            return Err(Error::Validation(
                "duplicate quarter in ARDL prediction history".into(),
            ));
        }
    }
    let mut x_map = BTreeMap::new();
    for (period, row) in &spec.drivers {
        if row.len() != k || row.iter().any(|v| !v.is_finite()) {
            return Err(Error::Validation(
                "ARDL prediction driver rows must match fitted names and be finite".into(),
            ));
        }
        if x_map.insert(*period, row.clone()).is_some() {
            return Err(Error::Validation(
                "duplicate quarter in ARDL prediction drivers".into(),
            ));
        }
    }
    let path = project(fit, &y_map, &x_map, spec.end)?;
    Ok(ArdlPrediction {
        periods: path.keys().copied().collect(),
        mean: path.into_values().collect(),
    })
}

// A point forecast validates its own input. Simulations borrow this same checked
// equation and reset only the forecast values and scratch row between draws.
pub(super) struct Recursion<'a> {
    fit: &'a ArdlFit,
    y: &'a BTreeMap<i32, f64>,
    first: i32,
    end: i32,
    path: Vec<f64>,
    row: Vec<f64>,
}

impl<'a> Recursion<'a> {
    pub(super) fn new(fit: &'a ArdlFit, y: &'a BTreeMap<i32, f64>, end: i32) -> Result<Self> {
        fit.spec.validate()?;
        let (&last, _) = y
            .last_key_value()
            .ok_or_else(|| Error::Validation("missing outcome history".into()))?;
        let n = steps(last, end)?;
        let width = fit.spec.width(fit.order);
        check_workspace(n.saturating_mul(8).saturating_add(width))?;
        if n.saturating_mul(width)
            .saturating_add(fit.order.p.saturating_pow(3))
            > crate::checks::MAX_WORK
            || !fit.spec.orders.contains(&fit.order)
            || fit.rank != width
            || fit.coefficients.len() != width
            || fit.coefficients.iter().any(|v| !v.is_finite())
            || fit.terms != fit.spec.terms(fit.order)
            || ar_radius(&fit.coefficients[1..1 + fit.order.p])? >= ROOT_LIMIT
        {
            return Err(Error::Validation(
                "invalid or unstable ARDL equation or path size".into(),
            ));
        }
        Ok(Self {
            fit,
            y,
            first: last + 1,
            end,
            path: Vec::with_capacity(n),
            row: Vec::with_capacity(width),
        })
    }

    pub(super) fn run(
        &mut self,
        driver: impl Fn(i32, usize) -> Option<f64>,
        shock: impl Fn(i32) -> Option<f64>,
    ) -> Result<&[f64]> {
        self.path.clear();
        for period in self.first..=self.end {
            self.row.clear();
            self.row.push(1.0);
            self.fit.spec.append_row(
                self.fit.order,
                period,
                |t| {
                    if t < self.first {
                        self.y.get(&t)
                    } else {
                        self.path.get(t.abs_diff(self.first) as usize)
                    }
                    .copied()
                },
                &driver,
                &mut self.row,
            )?;
            let innovation = shock(period)
                .filter(|s| s.is_finite())
                .ok_or_else(|| Error::Validation("missing or invalid ARDL shock".into()))?;
            let terms = self
                .row
                .iter()
                .copied()
                .zip(self.fit.coefficients.iter().copied());
            let value = scaled_dot_pairs(terms.chain([(innovation, 1.)]))?;
            self.path.push(value);
        }
        Ok(&self.path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(values: &[f64], expected: &[f64]) {
        assert_eq!(values.len(), expected.len());
        for (&v, &target) in values.iter().zip(expected) {
            assert!(
                (v - target).abs() < 1e-10 * (1.0 + target.abs()),
                "{v} vs {target}"
            );
        }
    }

    #[test]
    fn gapped_quarters_match_independent_r_lagged_regressions() {
        // stats::lm on one complete-case sample, tests/reference/ardl.R.
        // Outcome 22 and both drivers of quarter 9 are missing.
        let outcomes: [f64; 44] = [
            1.226538, 2.414129, 0.898513, 2.58262, 3.285224, 4.022494, 3.764685, 2.150234,
            0.980887, 4.123096, 2.779987, 5.379283, 4.622894, 4.603417, 3.643364, 6.898956,
            5.825761, 6.610794, 5.726733, 6.615167, 5.552239, 5.986306, 0.0, 3.947843, 4.209938,
            3.820918, 4.017739, 4.551881, 3.875039, 6.65832, 5.654739, 5.335703, 2.554101,
            2.750672, 2.495017, 5.162769, 4.552534, 4.286206, 3.519614, 6.287833, 4.238439,
            7.869181, 4.608666, 6.708696,
        ];
        #[allow(clippy::approx_constant, reason = "0.318 is a driver value, not 1/pi")]
        let drivers: [[f64; 2]; 48] = [
            [-0.205, 1.228],
            [-2.313, -0.629],
            [-0.816, 0.247],
            [-0.197, 0.867],
            [-0.911, 0.67],
            [-0.778, -0.859],
            [0.964, -0.94],
            [-2.181, 0.014],
            [-1.224, 1.325],
            [0.0, 0.0],
            [0.074, 0.691],
            [1.55, 0.129],
            [-0.83, 1.495],
            [-1.29, 1.588],
            [-0.394, 1.707],
            [1.41, -0.744],
            [0.105, -0.066],
            [0.872, 0.552],
            [0.687, 1.608],
            [-0.125, -0.029],
            [0.303, 0.047],
            [0.123, -0.559],
            [0.396, 1.112],
            [-2.035, 0.36],
            [0.161, -1.29],
            [-0.678, 0.076],
            [0.845, -1.406],
            [0.318, -0.638],
            [0.035, 1.243],
            [1.193, 0.144],
            [0.478, 0.239],
            [-0.867, -1.167],
            [-1.454, 0.073],
            [-1.332, -0.559],
            [0.4, -0.412],
            [1.558, -0.923],
            [-0.546, -0.981],
            [-0.423, -0.022],
            [0.419, 0.768],
            [1.126, -1.853],
            [0.027, 2.064],
            [1.162, -1.199],
            [-0.297, 1.859],
            [0.667, -0.592],
            [0.191, 0.438],
            [-0.158, -1.159],
            [-0.157, -0.543],
            [0.801, 0.295],
        ];
        let y = (0..).zip(outcomes).filter(|&(t, _)| t != 22).collect();
        let x = (0..)
            .zip(drivers)
            .filter(|&(t, _)| t != 9)
            .map(|(t, row)| (t, row.to_vec()))
            .collect();
        let spec = ArdlSpec {
            names: vec!["sales".into(), "cost".into()],
            seasonal: true,
            orders: [(0, 0), (1, 0), (1, 1), (2, 1)]
                .into_iter()
                .map(|(p, q)| ArdlOrder { p, q })
                .collect(),
            start: None,
        };
        let fit = select(&spec, &y, &x, 0).unwrap().into_fit();
        assert_eq!(fit.order, spec.orders[2]);
        assert_eq!(fit.rank, 9);
        assert_eq!(fit.excluded, [0, 1, 9, 10, 22, 23, 24]);
        assert_eq!(
            fit.terms,
            [
                "intercept",
                "outcome[1]",
                "sales[t-0]",
                "cost[t-0]",
                "sales[t-1]",
                "cost[t-1]",
                "Q2",
                "Q3",
                "Q4"
            ]
        );
        assert_eq!(
            fit.residuals.iter().map(|r| r.0).collect::<Vec<_>>(),
            [
                2, 3, 4, 5, 6, 7, 8, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 25, 26, 27, 28,
                29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43
            ]
        );
        close(
            &fit.residuals.iter().map(|r| r.1).collect::<Vec<_>>(),
            &[
                0.20138570877578918,
                0.07572277127403695,
                0.24541973357925914,
                -0.23311267283612383,
                0.08808367028914474,
                -0.22109511450971892,
                -0.17081033744081606,
                -0.319869681840818,
                0.08154957964148482,
                0.037734402008614686,
                -0.017456820148672097,
                0.22459874078885042,
                0.009750883709174634,
                0.048514124052955375,
                -0.024979348982411175,
                -0.019182212887240955,
                -0.1543492007582093,
                -0.1752069425787089,
                0.051843576294759275,
                -0.18165895198369167,
                0.1535154053610627,
                -0.0834813845517095,
                -0.0672356833945363,
                -0.08132049343524546,
                0.07980237056499402,
                -0.01685764749267771,
                -0.024628986473066845,
                0.06320689476256999,
                -0.028972329029426026,
                0.04619272708672856,
                0.1700770629787564,
                -0.1485280040608392,
                -0.010049525427157157,
                0.04258564622676566,
                0.19201511994734988,
                0.10126734478335547,
                0.06552957570541676,
            ],
        );
        close(
            &fit.scores.iter().map(|r| r.bic).collect::<Vec<_>>(),
            &[
                134.59260017523218,
                91.6112010598443,
                -7.772911661419521,
                -6.909746999026929,
            ],
        );
        close(
            &fit.coefficients,
            &[
                2.1440825294016697,
                0.5111088306576542,
                0.8425072926518792,
                -0.20301823903394264,
                0.366834784578974,
                0.6361414822452847,
                0.8214668483461044,
                -0.6945845835154183,
                0.38777775856029967,
            ],
        );
        close(
            &project(&fit, &y, &x, 47)
                .unwrap()
                .into_values()
                .collect::<Vec<_>>(),
            &[
                5.513036245223962,
                6.234188286296819,
                3.818564015958388,
                4.695502151810911,
            ],
        );
    }

    fn equation() -> ArdlFit {
        let order = ArdlOrder { p: 1, q: 1 };
        let spec = ArdlSpec {
            names: vec!["orders".into()],
            orders: vec![order],
            seasonal: false,
            start: None,
        };
        ArdlFit {
            terms: spec.terms(order),
            spec,
            order,
            coefficients: vec![0.0, 0.5, 0.3, 0.1],
            rank: 4,
            spectral_radius: 0.5,
            residuals: vec![],
            excluded: vec![],
            scores: vec![],
        }
    }

    #[test]
    fn driver_lags_cancel_before_the_intercept_and_shock_are_rounded() -> Result<()> {
        let fit = ArdlFit {
            coefficients: vec![3., 0.5, 2., -2.],
            ..equation()
        };
        let y = BTreeMap::from([(0, 4.)]);
        let mut recursion = Recursion::new(&fit, &y, 1)?;
        // Opposite driver effects cancel. Intercept 3, lag effect 2 and shock 1 remain.
        assert_eq!(recursion.run(|_, _| Some(f64::MAX), |_| Some(1.))?, &[6.]);
        Ok(())
    }

    #[test]
    fn all_steps_use_driver_history_and_propagate_innovations() {
        let fit = equation();
        let y = BTreeMap::from([(0, 0.0)]);
        let mut x: BTreeMap<_, _> = (0..=40).map(|t| (t, vec![f64::from(t > 0)])).collect();
        let base = project(&fit, &y, &x, 40).unwrap();
        close(
            &[base[&1], base[&2], base[&3], base[&4], base[&40]],
            &[0.3, 0.55, 0.675, 0.7375, 0.8],
        );
        x.remove(&3);
        assert!(project(&fit, &y, &x, 4).is_err());
    }

    #[test]
    fn borrowed_draws_reset_after_partial_failure_and_propagate_each_shock() {
        let fit = equation();
        let y = BTreeMap::from([(0, 0.0)]);
        let driver = |t, _| Some(f64::from(t > 0));
        let mut recursion = Recursion::new(&fit, &y, 4).unwrap();
        let shocked = recursion
            .run(driver, |t| Some(if t == 1 { 2.0 } else { 0.0 }))
            .unwrap();
        close(shocked, &[2.3, 1.55, 1.175, 0.9875]);
        assert!(recursion.run(driver, |t| (t < 3).then_some(1.)).is_err());
        assert!(recursion.run(driver, |_| Some(f64::NAN)).is_err());
        assert!(recursion.run(|_, _| None, |_| Some(0.)).is_err());
        assert!(
            recursion
                .run(|_, _| Some(f64::INFINITY), |_| Some(0.))
                .is_err()
        );
        close(
            recursion.run(driver, |_| Some(0.)).unwrap(),
            &[0.3, 0.55, 0.675, 0.7375],
        );
    }

    #[test]
    fn fixed_window_excludes_earlier_lags_and_future_drivers() {
        let spec = equation().spec;
        let mut y: BTreeMap<_, _> = (0..30).map(|t| (t, f64::from((13 * t + 1) % 5))).collect();
        let mut x: BTreeMap<_, _> = (0..40).map(|t| (t, vec![f64::from((3 * t) % 7)])).collect();
        let original = select(&spec, &y, &x, 8).unwrap().into_fit();
        assert_eq!(original.excluded, [8]);
        assert_eq!(original.residuals[0].0, 9);
        y.insert(7, 500.0);
        x.insert(7, vec![12.0]);
        x.insert(30, vec![85.0]);
        assert_eq!(select(&spec, &y, &x, 8).unwrap().into_fit(), original);
        let constant = (0..30).map(|t| (t, vec![1.0])).collect();
        assert!(select(&spec, &y, &constant, 0).is_err());
    }

    #[test]
    fn unstable_lower_bic_is_reported_but_never_projected() {
        let y = (0..25)
            .map(|t| (t, 1.3_f64.powi(t) + f64::from((3 * t) % 4)))
            .collect();
        let x = (0..25).map(|t| (t, vec![f64::from((7 * t) % 5)])).collect();
        let mut spec = ArdlSpec {
            names: vec!["driver".into()],
            orders: vec![ArdlOrder { p: 1, q: 0 }],
            seasonal: false,
            start: None,
        };
        assert!(select(&spec, &y, &x, 0).is_err());
        spec.orders.push(ArdlOrder { p: 0, q: 0 });
        let selected = select(&spec, &y, &x, 0).unwrap().into_fit();
        assert!(!selected.scores[0].stable);
        assert!(selected.scores[0].bic < selected.scores[1].bic);
        assert_eq!(selected.order, spec.orders[1]);
    }

    #[test]
    fn bad_equations_and_unbounded_calendars_are_rejected() {
        let x = BTreeMap::from([(0, vec![0.0]), (1, vec![1.0])]);
        let y = BTreeMap::from([(0, 0.0)]);
        let mut model = equation();
        assert!(project(&model, &y, &x, i32::MAX).is_err());
        model.coefficients[1] = 1.01;
        assert!(project(&model, &y, &x, 1).is_err());
        model.coefficients[1] = f64::NAN;
        assert!(project(&model, &y, &x, 1).is_err());
        model.coefficients.clear();
        assert!(project(&model, &y, &x, 1).is_err());
        model.spec.orders.push(model.order);
        assert!(model.spec.validate().is_err());
        model.spec.orders = vec![ArdlOrder {
            p: usize::MAX,
            q: usize::MAX,
        }];
        assert!(model.spec.validate().is_err());
    }
}
