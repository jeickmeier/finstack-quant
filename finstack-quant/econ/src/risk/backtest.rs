//! Score signed lower-tail forecasts on matched dates. Replays can pass
//! a sparse subset of their original calendar. Preserve the period keys
//! so a missing submission cannot create a new adjacent transition.

use crate::{
    HacKernel, check_work, check_workspace, regression::inference::quadratic,
    series::correlogram::long_run,
};
use finstack_quant_core::math::elementary;
use finstack_quant_core::{
    Error, Result,
    math::{special_functions::chi_squared_survival, stats::mean},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Lower-tail confidence and inference choices for matched forecasts.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RiskSpec {
    /// VaR and ES confidence in (0.5, 1), e.g. 0.99 for the worst 1%.
    pub confidence: f64,
    /// Largest Bartlett lag for joint VaR and ES scores, below the number
    /// of scheduled observations. Zero (default) uses only the same date.
    #[serde(default)]
    pub bandwidth: usize,
}

impl RiskSpec {
    pub(super) fn validate(self, n: usize) -> Result<()> {
        if !(self.confidence > 0.5 && self.confidence < 1.) || self.bandwidth >= n {
            return Err(Error::Validation(
                "Risk confidence must be in (0.5, 1) and bandwidth below the sample size".into(),
            ));
        }
        check_work(n.saturating_mul(self.bandwidth + 1), "Risk calibration")?;
        check_workspace(n.saturating_mul(40))
    }
}

/// Upper-tail chi-squared inference, with an explicit reason if unidentified.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RiskTest {
    /// Likelihood ratio or joint Wald statistic when identified.
    pub statistic: Option<f64>,
    /// Degrees of freedom of the asymptotic reference distribution.
    pub df: usize,
    /// Probability of at least this statistic under the null hypothesis.
    pub p_value: Option<f64>,
    /// Reason the statistic and probability are absent.
    pub unavailable: Option<String>,
}

impl RiskTest {
    fn identified(statistic: f64, df: usize) -> Result<Self> {
        Ok(Self {
            statistic: Some(statistic),
            df,
            p_value: Some(
                chi_squared_survival(statistic, df)
                    .map_err(|err| crate::map_core_numeric("VaR backtest p-value failed", err))?,
            ),
            unavailable: None,
        })
    }

    fn unavailable(reason: &str, df: usize) -> Self {
        Self {
            statistic: None,
            df,
            p_value: None,
            unavailable: Some(reason.into()),
        }
    }
}

/// VaR breach frequency, clustering, severity and joint ES calibration.
///
/// Tests report availability separately. In particular, joint calibration
/// requires ES, both breach states, at least three matched dates, more dates
/// than the bandwidth and usable score covariance.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RiskBacktest {
    /// Number of scored forecasts, excluding any failed replay attempts.
    pub n_obs: usize,
    /// Confidence and joint test lag policy used.
    pub spec: RiskSpec,
    /// Count of outcomes strictly below the forecast quantile.
    pub breaches: usize,
    /// Expected count under correct conditional coverage.
    pub expected_breaches: f64,
    /// Count of exact ties, excluded from breaches.
    pub ties: usize,
    /// Adjacent transition counts indexed by prior then current status.
    /// Index 0 denotes a nonbreach, index 1 a breach.
    pub transitions: [[usize; 2]; 2],
    /// Mean signed outcome on breach dates, absent without a breach.
    pub mean_breach_actual: Option<f64>,
    /// Mean of VaR minus actual over breaches in original units, absent without a breach.
    pub mean_exceedance: Option<f64>,
    /// Unconditional coverage test of a breach frequency of one minus confidence.
    pub kupiec: RiskTest,
    /// First-order Markov alternative against independent breach indicators.
    pub independence: RiskTest,
    /// Joint test of unconditional coverage and independence.
    pub conditional_coverage: RiskTest,
    /// Joint test of zero mean quantile and expected shortfall identification scores.
    pub joint_calibration: RiskTest,
}

pub(super) struct Observation {
    pub(super) period: i64,
    pub(super) actual: f64,
    pub(super) var: f64,
    pub(super) es: Option<f64>,
}

impl Observation {
    pub(super) fn breached(&self) -> bool {
        self.actual < self.var
    }
}

pub(super) fn check_forecast(var: f64, es: Option<f64>) -> Result<()> {
    if !var.is_finite() || es.is_some_and(|e| !e.is_finite() || e > var) {
        return Err(Error::Validation(
            "Forecasts must be finite with signed ES <= VaR".into(),
        ));
    }
    Ok(())
}

/// Backtest signed one-period VaR and optional expected shortfall forecasts.
///
/// A breach requires a strictly lower realization. Tests assume continuous
/// outcomes at the forecast quantile. Inspect ties and expected breach counts
/// before interpreting the asymptotic probabilities, especially in small tails.
/// Coverage uses likelihood ratios. Joint calibration uses the two-sided
/// simple test with the selected Bartlett bandwidth.
/// Prepared forecasts must have been frozen before each period. Use
/// [`crate::risk_replay()`] for a dated history with explicit issue periods.
///
/// # Arguments
///
/// * `actual` - A nonempty sequence of finite, realized outcomes for consecutive
///   nonoverlapping periods, oldest first. Use signed decimal returns
///   or P&L in one currency. Losses are negative.
/// * `var` - One finite lower quantile frozen before each corresponding
///   `actual` period, using the same signed units. At confidence 0.99
///   supply the 1% quantile. Only strictly lower outcomes breach it.
/// * `es` - Optional lower-tail expected outcome for each period, in the same
///   order and signed units. Every entry must be finite and no larger than
///   the paired `var`. Pass `None` for VaR-only testing.
/// * `spec` - [`crate::RiskSpec`] sets common confidence strictly between 0.5
///   and 1. The Bartlett bandwidth is a lag count below the sample size.
///   Zero uses only same-period scores for joint calibration.
///
/// # Returns
///
/// Breach and tie counts, adjacent transitions, conditional severity and
/// separate coverage and calibration tests. A test can have an `unavailable`
/// reason while the other results remain usable. Omitting ES leaves joint
/// calibration unavailable.
///
/// # Errors
///
/// Rejects invalid settings, unmatched or nonfinite values, inverted tail
/// forecasts, excessive work or workspace and unrepresentable statistics.
///
/// # Examples
///
/// Inspect the availability of tests for a short VaR-only history.
///
/// ```
/// use finstack_quant_econ::{RiskSpec, risk_backtest};
///
/// let actual = [-0.01, 0.008, -0.025, 0.004];
/// let var = [-0.015, -0.015, -0.020, -0.018];
/// let result = risk_backtest(&actual, &var, None, &RiskSpec {
///     confidence: 0.95,
///     bandwidth: 0,
/// })?;
/// assert_eq!(result.n_obs, 4);
/// assert!(result.joint_calibration.unavailable.is_some());
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # References
///
/// * Kupiec (1995), [Techniques for Verifying the Accuracy of Risk Measurement Models](https://doi.org/10.3905/jod.1995.407942).
///   Unconditional coverage measures the frequency of breaches.
/// * Christoffersen (1998), [Evaluating Interval Forecasts](https://doi.org/10.2307/2527341).
///   The independence and conditional coverage tests use consecutive outcomes.
/// * Nolde and Ziegel (2017), [Elicitability and backtesting: Perspectives for banking regulation](https://doi.org/10.1214/17-AOAS1041).
///   Joint calibration uses the signed VaR and expected shortfall scores.
pub fn risk_backtest(
    actual: &[f64],
    var: &[f64],
    es: Option<&[f64]>,
    spec: &RiskSpec,
) -> Result<RiskBacktest> {
    spec.validate(actual.len())?;
    if var.len() != actual.len()
        || es.is_some_and(|e| e.len() != actual.len())
        || actual.iter().any(|x| !x.is_finite())
    {
        return Err(Error::Validation(
            "Risk backtesting requires aligned forecasts and finite outcomes".into(),
        ));
    }
    let mut rows = Vec::with_capacity(actual.len());
    for (i, (&actual, &var)) in actual.iter().zip(var).enumerate() {
        let es = es.map(|e| e[i]);
        check_forecast(var, es)?;
        rows.push(Observation {
            period: i as i64,
            actual,
            var,
            es,
        });
    }
    score(&rows, *spec)
}

// Twice the log likelihood gain from fitting the two cell proportions.
// Compute the deviance one cell at a time. The limiting value of x log x
// at zero keeps all-hit and no-hit samples valid for unconditional coverage.
fn deviance(count: usize, expected: f64) -> f64 {
    if count == 0 {
        return 2.0 * expected;
    }
    let x = count as f64;
    let relative = (expected - x) / x;
    let gain = if relative.abs() < 1e-5 {
        // z - log(1+z), evaluated without losing the leading quadratic term.
        x * elementary::powi(relative, 2)
            * (0.5 - relative / 3.0 + elementary::powi(relative, 2) / 4.0)
    } else {
        x * elementary::log(x / expected) + (expected - x)
    };
    2.0 * gain
}

fn coverage(transitions: [[usize; 2]; 2], kupiec: f64) -> Result<(RiskTest, RiskTest)> {
    let [[a, b], [c, d]] = transitions;
    let totals = [a + c, b + d];
    if a + b == 0 || c + d == 0 || totals.contains(&0) {
        let msg = "Both breach states are required as transition origins and destinations";
        return Ok((RiskTest::unavailable(msg, 1), RiskTest::unavailable(msg, 2)));
    }
    let count = (a + b + c + d) as f64;
    let mut lr = 0.;
    for row in transitions {
        let n = (row[0] + row[1]) as f64;
        for (cell, total) in row.into_iter().zip(totals) {
            lr += deviance(cell, total as f64 * n / count);
        }
    }
    Ok((
        RiskTest::identified(lr, 1)?,
        RiskTest::identified(kupiec + lr, 2)?,
    ))
}

pub(super) fn score(rows: &[Observation], spec: RiskSpec) -> Result<RiskBacktest> {
    let n_obs = rows.len();
    let mut transitions = [[0; 2]; 2];
    for pair in rows.windows(2) {
        if pair[1].period - pair[0].period == 1 {
            transitions[usize::from(pair[0].breached())][usize::from(pair[1].breached())] += 1;
        }
    }
    let mut values = Vec::new();
    let mut gaps = Vec::new();
    let mut ties = 0;
    for row in rows {
        if row.breached() {
            values.push(row.actual);
            gaps.push(row.var - row.actual);
        } else if row.actual.partial_cmp(&row.var) == Some(std::cmp::Ordering::Equal) {
            ties += 1;
        }
    }
    if gaps.iter().any(|d| !d.is_finite()) {
        return Err(Error::Computation(
            "VaR breach severity exceeds the numerical range".into(),
        ));
    }
    let breaches = values.len();
    let expected_breaches = n_obs as f64 * (1. - spec.confidence);
    let lr = deviance(breaches, expected_breaches)
        + deviance(n_obs - breaches, n_obs as f64 * spec.confidence);
    let (independence, conditional_coverage) = coverage(transitions, lr)?;
    Ok(RiskBacktest {
        n_obs,
        spec,
        breaches,
        expected_breaches,
        ties,
        transitions,
        mean_breach_actual: mean(&values).map_err(|err| {
            crate::map_core_numeric("VaR backtest breach mean cannot be represented", err)
        })?,
        mean_exceedance: mean(&gaps).map_err(|err| {
            crate::map_core_numeric("VaR backtest exceedance mean cannot be represented", err)
        })?,
        kupiec: RiskTest::identified(lr, 1)?,
        independence,
        conditional_coverage,
        joint_calibration: joint_calibration(rows, spec, breaches)?,
    })
}

fn joint_calibration(rows: &[Observation], spec: RiskSpec, breaches: usize) -> Result<RiskTest> {
    let n = rows.len();
    let unsupported = |why: &str| Ok(RiskTest::unavailable(why, 2));
    if rows.iter().any(|row| row.es.is_none()) {
        return unsupported("Expected shortfall forecasts are absent");
    }
    if n < 3 || n <= spec.bandwidth || breaches == 0 || breaches == n {
        return unsupported("Joint calibration needs enough matched dates and both breach states");
    }
    // Multiply the second identification score by alpha and scale by a
    // common magnitude to preserve the Wald statistic across currency units.
    let alpha = 1. - spec.confidence;
    let scale = rows.iter().fold(0.0_f64, |s, row| {
        s.max(row.es.unwrap_or_default().abs())
            .max(row.var.abs())
            .max(row.actual.min(row.var).abs())
    });
    let mut dates = Vec::with_capacity(n);
    let mut hit = Vec::with_capacity(n);
    let mut severity = Vec::with_capacity(n);
    for row in rows {
        dates.push(row.period);
        hit.push(alpha - f64::from(row.breached()));
        let shortfall = (row.var - row.actual).max(0.) / scale;
        let es = row.es.unwrap_or_default();
        let difference = es - row.var;
        let gap = if difference.is_finite() {
            difference / scale
        } else {
            es / scale - row.var / scale
        };
        severity.push(alpha.mul_add(gap, shortfall));
    }
    // Under calibration both moments have mean zero. At bandwidth zero
    // use the uncentered second moment as in the simple calibration test.
    let omega = long_run(
        &dates,
        &[&hit, &severity],
        spec.bandwidth,
        HacKernel::Bartlett,
        false,
    )?;
    let moments = [
        mean(&hit)
            .map_err(|err| {
                crate::map_core_numeric("VaR backtest hit mean cannot be represented", err)
            })?
            .unwrap_or_default(),
        mean(&severity)
            .map_err(|err| {
                crate::map_core_numeric("VaR backtest severity mean cannot be represented", err)
            })?
            .unwrap_or_default(),
    ];
    match quadratic(&moments, &omega)? {
        Some(value) => RiskTest::identified(n as f64 * value, 2),
        None => unsupported("Joint calibration covariance has insufficient rank"),
    }
}
