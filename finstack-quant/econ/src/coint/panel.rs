//! Aggregate slopes and panel tests on balanced, consecutive time series.
//!
//! Mean-group and pooled regressions summarize unit slopes under independence. Residual and
//! adjustment diagnostics can instead share bootstrap block indices across units. Fisher
//! aggregation uses a separate independence assumption for its component probabilities.

use super::{
    common::*,
    estimation::{CointEstimator, CointegratingFit, estimate, estimation_width},
    panel_diagnostics::{Tests, johansen_unit, kao, pedroni, westerlund},
};
use crate::{AdfRegression, HacKernel};
use finstack_quant_core::{
    Result,
    math::{
        elementary, linalg::rows_of, random::Pcg64Rng, special_functions::chi_squared_survival,
        summation::neumaier_sum,
    },
};
use nalgebra::DVector;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Estimator or null test applied to the full panel.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum PanelCointMethod {
    /// Arithmetic mean of unit slopes. Use the cross-unit dispersion for uncertainty.
    MeanGroup(CointEstimator),
    /// Common slope by precision pooling after unit-specific nuisance fits.
    Pooled(CointEstimator),
    /// Four within and three between statistics under heterogeneous slopes.
    Pedroni,
    /// Five residual tests under a common slope and unit intercepts.
    Kao,
    /// Group and pooled ECM adjustment tests of no cointegration.
    Westerlund,
    /// Combine individual rank-zero trace and maximum-eigenvalue probabilities.
    FisherJohansen,
}

/// Balanced panel with every unit on the same consecutive time axis.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PanelCointSpec {
    /// Two or more [`crate::CointData`] histories with equal row counts, identical dates and
    /// the same ordered regressor columns. Input order determines the rows of unit diagnostics.
    pub units: Vec<CointData>,
    /// Mean-group or pooled slope estimator, residual tests, ECM tests or rank tests.
    pub method: PanelCointMethod,
    /// Within-unit deterministic terms. Kao requires a constant.
    pub regression: AdfRegression,
    /// Number of lagged changes in ADF, ECM, DOLS or Johansen. The levels VAR order is `lags +
    /// 1`. Use zero for FMOLS and CCR.
    pub lags: usize,
    /// Leading regressor differences in DOLS or Westerlund, zero otherwise.
    pub leads: usize,
    /// HAC bandwidth in periods, smaller than the number of first differences per unit.
    /// Fisher–Johansen requires zero.
    pub bandwidth: usize,
    /// Lag weighting for within-unit long-run covariance corrections where required by the
    /// chosen estimator or test.
    pub kernel: HacKernel,
    /// Optional circular calibration of test statistics. Required by Fisher, unavailable for slopes.
    pub bootstrap: Option<CointBootstrap>,
}

/// Panel estimates or test statistics, including the individual contributions.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PanelCointFit {
    /// Estimator or diagnostic determining which slope, test and unit-level output vectors are
    /// populated.
    pub method: PanelCointMethod,
    /// Number of aligned input units sharing the same period count and regressor layout.
    pub n_units: usize,
    /// Original number of periods per unit.
    pub periods: usize,
    /// Aggregated level slopes in column order. Empty for tests.
    pub slopes: Vec<f64>,
    /// Covariance of aggregated slopes under independent units. Empty for tests.
    pub covariance: Vec<Vec<f64>>,
    /// Individual long-run regressions for mean-group or pooled estimates.
    pub fits: Vec<CointegratingFit>,
    /// Panel statistic labels in output order.
    pub names: Vec<String>,
    /// Panel statistics, unstandardized for Pedroni and Westerlund.
    pub statistics: Vec<f64>,
    /// True for left-tail rejection of no cointegration.
    pub lower_tail: Vec<bool>,
    /// Panel probabilities. Absent entries require bootstrap calibration.
    pub p_values: Vec<Option<f64>>,
    /// Names of the diagnostic columns in `unit_statistics`. Unit rows follow input order.
    pub unit_names: Vec<String>,
    /// One row of test inputs or individual statistics per unit.
    pub unit_statistics: Vec<Vec<f64>>,
    /// Fisher component bootstrap probabilities in the same order, otherwise empty.
    pub unit_p_values: Vec<Vec<f64>>,
    /// Reference law or resampling convention and associated assumptions about dependence
    /// across units.
    pub calibration: String,
    /// Seed, draw count and circular block length, absent for methods run without bootstrap
    /// calibration.
    pub bootstrap: Option<CointBootstrap>,
}

impl PanelCointSpec {
    fn validate(&self) -> Result<(usize, usize)> {
        if self.units.len() < 2 {
            return Err(invalid("panel cointegration requires at least two units"));
        }
        let (n, k) = self.units[0].validate()?;
        for unit in &self.units[1..] {
            if unit.validate()? != (n, k) {
                return Err(invalid(
                    "panel cointegration requires balanced units with common columns",
                ));
            }
        }
        if self.lags.saturating_add(self.leads).saturating_add(1) >= n {
            return Err(invalid("panel change orders exceed the sample"));
        }
        let d = powers(self.regression);
        let width = match self.method {
            PanelCointMethod::MeanGroup(method) | PanelCointMethod::Pooled(method) => {
                if self.bootstrap.is_some() {
                    return Err(invalid("bootstrap is only defined for panel tests"));
                }
                estimation_width(k, method, self.lags, self.leads, d)?
            }
            PanelCointMethod::Pedroni | PanelCointMethod::Kao => {
                if self.leads != 0 || self.method == PanelCointMethod::Kao && d != 1 {
                    return Err(invalid(
                        "residual panel tests require zero leads and Kao requires unit intercepts",
                    ));
                }
                (k + d).max(self.lags + 1).max(k + 1)
            }
            PanelCointMethod::FisherJohansen => {
                if self.leads != 0 || self.bootstrap.is_none() || self.bandwidth != 0 || k > 11 {
                    return Err(invalid(
                        "Fisher–Johansen needs a bootstrap, zero leads and bandwidth, and at most eleven regressors",
                    ));
                }
                (k + 1).saturating_mul(self.lags + 1).saturating_add(d)
            }
            PanelCointMethod::Westerlund => {
                let width = k
                    .saturating_mul(self.leads + self.lags + 2)
                    .saturating_add(d + self.lags + 1);
                if n - 1 - self.lags - self.leads <= width {
                    return Err(invalid("insufficient Westerlund ECM degrees of freedom"));
                }
                width
            }
        };
        budget(
            n,
            width,
            self.bandwidth,
            self.kernel,
            self.units.len(),
            self.bootstrap,
            1,
        )?;
        Ok((n, k))
    }
}

fn aggregate(
    s: &PanelCointSpec,
    method: CointEstimator,
    k: usize,
    result: &mut PanelCointFit,
) -> Result<()> {
    let n = s.units.len() as f64;
    result.fits = s
        .units
        .iter()
        .map(|data| {
            estimate(
                data,
                method,
                powers(s.regression),
                s.lags,
                s.leads,
                s.bandwidth,
                s.kernel,
            )
        })
        .collect::<Result<_>>()?;
    let mut matrix = Mat::zeros(k, k);
    let mut b = DVector::zeros(k);
    if matches!(s.method, PanelCointMethod::Pooled(_)) {
        for fit in &result.fits {
            let precision = inverse(&Mat::from_fn(k, k, |i, j| fit.covariance[i][j]))?;
            b += &precision * DVector::from_column_slice(&fit.slopes);
            matrix += precision;
        }
        matrix = inverse(&matrix)?;
        b = &matrix * b;
        result.calibration =
            "independent units, common slope and inverse covariance weights".into();
    } else {
        for fit in &result.fits {
            b += DVector::from_column_slice(&fit.slopes) / n
        }
        for fit in &result.fits {
            let delta = DVector::from_column_slice(&fit.slopes) - &b;
            matrix += &delta * delta.transpose() / (n * (n - 1.));
        }
        result.calibration =
            "independent heterogeneous units, sample covariance of slopes divided by unit count"
                .into();
    }
    crate::check_finite(b.iter().chain(matrix.iter()))?;
    result.slopes = b.as_slice().to_vec();
    result.covariance = rows_of(&matrix);
    Ok(())
}

fn fisher(s: &PanelCointSpec, result: &mut PanelCointFit) -> Result<()> {
    let boot = s
        .bootstrap
        .ok_or_else(|| invalid("missing rank-test bootstrap"))?;
    let mut rng = Pcg64Rng::new(u64::from(boot.seed), 0);
    for data in &s.units {
        let values = johansen_unit(data, s)?;
        let mut counts = [1usize; 2];
        for _ in 0..boot.replications {
            let simulated = johansen_unit(
                &data.resample(&draw(result.periods - 1, boot, &mut rng))?,
                s,
            )?;
            for (j, c) in counts.iter_mut().enumerate() {
                *c += usize::from(simulated[j] >= values[j]);
            }
        }
        result.unit_statistics.push(values);
        result.unit_p_values.push(
            counts
                .map(|c| c as f64 / (boot.replications + 1) as f64)
                .to_vec(),
        );
    }
    result.names = vec!["fisher_trace".into(), "fisher_max_eigen".into()];
    result.unit_names = vec!["trace".into(), "max_eigen".into()];
    for j in 0..2 {
        let statistic = neumaier_sum(
            result
                .unit_p_values
                .iter()
                .map(|p| -2. * elementary::log(p[j])),
        )?;
        result.statistics.push(statistic);
        result.lower_tail.push(false);
        result
            .p_values
            .push(Some(chi_squared_survival(statistic, 2 * s.units.len())?));
    }
    result.calibration = "rank zero, independent difference blocks and approximate Fisher \
        chi-square with twice the unit count degrees of freedom"
        .into();
    Ok(())
}

fn panel_test(s: &PanelCointSpec, units: &[CointData]) -> Result<Tests> {
    match s.method {
        PanelCointMethod::Pedroni => pedroni(units, s),
        PanelCointMethod::Kao => kao(units, s),
        PanelCointMethod::Westerlund => westerlund(units, s),
        _ => Err(invalid("expected a residual or adjustment panel test")),
    }
}

/// Estimate long-run panel slopes or test the null of no cointegration.
///
/// Pooled slopes use unit precision matrices. Mean-group slopes allow
/// heterogeneous exposures. Pedroni, Kao and Westerlund simulations resample
/// common circular blocks of the joint differences and reintegrate them.
/// Fisher–Johansen instead combines independent unit probabilities.
///
/// # Arguments
///
/// * `spec` - [`crate::PanelCointSpec`] requires at least two units on identical dates with
///   the same regressor columns and units. Choose a slope estimator or a diagnostic before
///   specifying difference orders and the HAC window. Omit bootstrap settings for slope
///   estimation. Fisher–Johansen requires them and uses zero leads and bandwidth. Residual
///   and adjustment tests can use common block draws across units.
///
/// # Returns
///
/// For slope estimation, pooled or mean-group slopes, their covariance and separate unit
/// fits. For diagnostics, named panel statistics and per-unit contributions. An absent
/// p-value indicates missing calibration and is distinct from a failure to reject.
///
/// # Errors
///
/// Rejects unbalanced data, rank loss, unestimable designs, unsupported
/// inference settings, invalid bootstrap replications and oversized inputs.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{
///     AdfRegression, CointData, CointEstimator, HacKernel, PanelCointMethod,
///     PanelCointSpec, panel_cointegration,
/// };
///
/// let a = CointData {
///     y: vec![20., 21., 19., 23., 24., 22., 27., 29., 26., 30., 33., 32.],
///     x: [10., 11., 9., 12., 13., 11., 14., 15., 13., 16., 18., 17.]
///         .into_iter().map(|v| vec![v]).collect(),
/// };
/// let b = CointData {
///     y: vec![1., 3., 2., 2., 5., 7., 6., 8., 6., 5., 7., 9.],
///     x: [3., 2., 4., 2., 3., 6., 7., 7., 6., 4., 5., 8.]
///         .into_iter().map(|v| vec![v]).collect(),
/// };
/// let fit = panel_cointegration(&PanelCointSpec {
///     units: vec![a, b], method: PanelCointMethod::MeanGroup(CointEstimator::Dols),
///     regression: AdfRegression::Constant, lags: 0, leads: 0, bandwidth: 1,
///     kernel: HacKernel::Bartlett, bootstrap: None,
/// })?;
/// assert_eq!(fit.fits.len(), 2);
/// assert_eq!(fit.slopes.len(), 1);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # References
///
/// * Pedroni (2004). [Panel Cointegration: Asymptotic and Finite Sample Properties of Pooled
///   Time Series Tests with an Application to the PPP
///   Hypothesis](https://doi.org/10.1017/S0266466604203073). Within- and between-unit
///   statistics.
/// * Westerlund (2007). [Testing for Error Correction in Panel
///   Data](https://doi.org/10.1111/j.1468-0084.2007.00477.x). Error-correction diagnostics.
///   Here the raw statistics can be calibrated by shared circular blocks.
pub fn panel_cointegration(spec: &PanelCointSpec) -> Result<PanelCointFit> {
    let (periods, k) = spec.validate()?;
    let mut result = PanelCointFit {
        periods,
        n_units: spec.units.len(),
        method: spec.method,
        slopes: vec![],
        covariance: vec![],
        fits: vec![],
        names: vec![],
        statistics: vec![],
        lower_tail: vec![],
        p_values: vec![],
        unit_names: vec![],
        unit_statistics: vec![],
        unit_p_values: vec![],
        calibration: "uncalibrated".into(),
        bootstrap: spec.bootstrap,
    };
    match spec.method {
        PanelCointMethod::Pooled(method) | PanelCointMethod::MeanGroup(method) => {
            aggregate(spec, method, k, &mut result)?
        }
        PanelCointMethod::FisherJohansen => fisher(spec, &mut result)?,
        _ => {
            let tests = panel_test(spec, &spec.units)?;
            if let Some(boot) = spec.bootstrap {
                let mut counts = vec![1usize; tests.values.len()];
                let mut rng = Pcg64Rng::new(u64::from(boot.seed), 0);
                for _ in 0..boot.replications {
                    let ix = draw(periods - 1, boot, &mut rng);
                    let units = spec
                        .units
                        .iter()
                        .map(|data| data.resample(&ix))
                        .collect::<Result<Vec<_>>>()?;
                    let simulation = panel_test(spec, &units)?;
                    for (j, count) in counts.iter_mut().enumerate() {
                        let (a, b) = (simulation.values[j], tests.values[j]);
                        *count += usize::from(if tests.lower[j] { a <= b } else { a >= b });
                    }
                }
                result.p_values = counts
                    .into_iter()
                    .map(|c| Some(c as f64 / (boot.replications + 1) as f64))
                    .collect();
                result.calibration =
                    "common time blocks of differences, preserving contemporaneous dependence"
                        .into();
            } else {
                result.p_values = tests.probabilities;
                if spec.method == PanelCointMethod::Kao {
                    result.calibration = "standard normal lower tails, independent units".into();
                }
            }
            result.names = tests.names.into_iter().map(String::from).collect();
            result.unit_names = tests.unit_names.into_iter().map(String::from).collect();
            result.unit_statistics = tests.units;
            result.statistics = tests.values;
            result.lower_tail = tests.lower;
        }
    }
    Ok(result)
}
