//! Spread diagnostics, with separate inference for estimated weights and
//! observations collected after those weights have been frozen.

use crate::{
    AdfRegression, AdfSpec, AdfTest, CusumTest, EngleGrangerSpec, EngleGrangerTest,
    HalfLifeInterval, HalfLifeSpec, HurstFit, JohansenSpec, JohansenTest, KpssRegression, KpssSpec,
    KpssTest, MeanReversion, VarianceRatioTest, adf, check_names, check_workspace, engle_granger,
    hurst, johansen, kpss, persistence::half_life_interval_with_fit,
    regression::inference::cusum_from_residuals, series::reversion::ar1_fit, variance_ratio,
};
use finstack_quant_core::{Error, Result};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Joint specification for equally spaced spread levels.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReversionSpec {
    /// Lagged changes in the ADF regression. Zero gives ordinary Dickey–Fuller.
    pub lags: usize,
    /// Largest autocovariance lag in the KPSS long-run variance estimate.
    pub bandwidth: usize,
    /// Largest increment lag in periods for Hurst estimation, at least two.
    pub max_lag: usize,
    /// Holding periods at which to test variance ratios, each at least two.
    pub horizons: Vec<usize>,
    /// Constant or linear trend. Both stationarity tests use this same choice.
    pub regression: AdfRegression,
    /// Seed, draw count and common coverage level (0.90, 0.95 or 0.99).
    /// The coverage sets the rejection thresholds even in trend mode.
    pub interval: HalfLifeSpec,
}

/// Joint interpretation of the ADF unit-root and KPSS stationarity nulls.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum StationarityEvidence {
    /// ADF rejects and KPSS does not, relative to an unknown fixed mean.
    LevelStationary,
    /// ADF rejects and KPSS does not, relative to a linear trend.
    TrendStationary,
    /// KPSS rejects stationarity while ADF fails to reject a unit root.
    Nonstationary,
    /// Both tests reject their respective nulls.
    Conflicting,
    /// Neither test rejects, leaving the distinction between the two nulls unresolved.
    Inconclusive,
}

impl StationarityEvidence {
    /// Wire tag for this joint stationarity reading.
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::LevelStationary => "level_stationary",
            Self::TrendStationary => "trend_stationary",
            Self::Nonstationary => "nonstationary",
            Self::Conflicting => "conflicting",
            Self::Inconclusive => "inconclusive",
        }
    }
}

/// Persistence, scaling and stability of one observed or frozen-weight spread.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReversionReport {
    /// Number of input levels, before lags.
    pub n_obs: usize,
    /// Last observed spread in the original units.
    pub current: f64,
    /// Common coverage of the interval and test cutoffs.
    pub level: f64,
    /// ADF unit-root test including finite-sample cutoffs for the selected deterministic terms.
    pub adf: AdfTest,
    /// Stationarity test with the corresponding deterministic terms.
    pub kpss: KpssTest,
    /// Joint reading of ADF and KPSS at the selected cutoffs.
    pub evidence: StationarityEvidence,
    /// Increment scaling on the original levels.
    pub hurst: HurstFit,
    /// Random-walk diagnostics at the requested holding periods.
    pub variance_ratio: VarianceRatioTest,
    /// Conditional AR(1) fit, omitted for trend stationarity.
    pub reversion: Option<MeanReversion>,
    /// Half-life uncertainty in observation periods, absent without a stable fixed-mean fit.
    pub half_life_interval: Option<HalfLifeInterval>,
    /// Fitted stationary standard deviation in spread units, when defined.
    pub stationary_std: Option<f64>,
    /// Last deviation in stationary standard deviations, absent without a stable fixed mean.
    pub z_score: Option<f64>,
    /// OLS residual CUSUM, absent without a stable AR(1) with an intercept.
    pub cusum: Option<CusumTest>,
    /// Whether CUSUM rejects stability at one minus coverage, absent when CUSUM is unavailable.
    pub break_detected: Option<bool>,
    /// Reason that fixed-mean diagnostics are unavailable, if applicable.
    pub unavailable: Option<String>,
}

fn evidence(adf: &AdfTest, kpss: &KpssTest, level: f64) -> Result<StationarityEvidence> {
    // The KPSS tail probability can be a table bound. Compare statistics
    // directly, also using the finite-sample rather than asymptotic ADF law.
    let (left, right) = match level {
        0.90 => (adf.critical_10pct, kpss.critical_10pct),
        0.95 => (adf.critical_5pct, kpss.critical_5pct),
        0.99 => (adf.critical_1pct, kpss.critical_1pct),
        _ => {
            return Err(Error::Validation(
                "Reversion report requires coverage of 0.90, 0.95 or 0.99".into(),
            ));
        }
    };
    use StationarityEvidence::*;
    Ok(match (adf.statistic < left, kpss.statistic > right) {
        (true, false) if adf.regression == AdfRegression::Trend => TrendStationary,
        (true, false) => LevelStationary,
        (false, true) => Nonstationary,
        (true, true) => Conflicting,
        (false, false) => Inconclusive,
    })
}

fn standardize(value: f64, center: f64, scale: f64) -> Result<f64> {
    let difference = value - center;
    let z = if difference.is_finite() {
        difference / scale
    } else {
        value / scale - center / scale
    };
    if !z.is_finite() || (z == 0.0 && difference != 0.0) {
        return Err(Error::Computation("Unrepresentable spread Z-score".into()));
    }
    Ok(z)
}

/// Evaluate [stationarity](https://www.statsmodels.org/stable/examples/notebooks/generated/stationarity_detrending_adf_kpss.html),
/// decay and stability on a common spread history.
///
/// Both tests use their own critical values at the requested coverage.
/// The AR(1) results are conditional estimates, even when stationarity
/// evidence is inconclusive. The CUSUM diagnostic assumes a stable model
/// with uncorrelated, homoskedastic innovations. Hurst and variance ratios
/// describe increments and do not enter the stationarity classification.
///
/// # Arguments
///
/// * `y` - A single spread's finite levels in a consistent unit such as basis points,
///   oldest first at equal observation intervals. Use previously frozen hedge
///   weights. To estimate weights on a separate training sample use
///   [`crate::spread_study()`].
/// * `spec` - [`crate::ReversionSpec`] sets ADF lagged changes, KPSS bandwidth, Hurst
///   maximum lag and variance-ratio horizons in observation periods. Choose a
///   constant or trend for both stationarity tests and set the bootstrap seed, draws
///   and common coverage (0.90, 0.95 or 0.99). A trend omits fixed-mean diagnostics.
///
/// # Returns
///
/// Joint ADF and KPSS evidence with separate increment diagnostics.
/// Trend mode retains the tests but omits the fixed-mean AR fit. With
/// absolute persistence at least one, the fit remains available but
/// stationary summaries and stability diagnostics are absent. Inspect
/// `unavailable` for the reason.
///
/// # Errors
///
/// Rejects unsupported specifications, insufficient data, unidentified
/// component tests and unrepresentable statistics.
///
/// # References
///
/// Kwiatkowski, Phillips, Schmidt and Shin (1992), [Testing the null
/// hypothesis of stationarity against the alternative of a unit root](https://doi.org/10.1016/0304-4076(92)90104-Y)
/// sets out the stationarity null. Here it complements the ADF unit-root test.
pub fn reversion_report(y: &[f64], spec: &ReversionSpec) -> Result<ReversionReport> {
    spec.interval.validate()?;
    let regression = match spec.regression {
        AdfRegression::Constant => KpssRegression::Constant,
        AdfRegression::Trend => KpssRegression::Trend,
        AdfRegression::None => {
            return Err(Error::Validation(
                "ADF and KPSS need matching constant or trend specifications".into(),
            ));
        }
    };
    let level = spec.interval.level;
    let adf = adf(
        y,
        &AdfSpec {
            lags: spec.lags,
            regression: spec.regression,
        },
    )?;
    let kpss = kpss(
        y,
        &KpssSpec {
            bandwidth: spec.bandwidth,
            regression,
        },
    )?;
    let mut report = ReversionReport {
        n_obs: y.len(),
        current: y[y.len() - 1],
        level,
        evidence: evidence(&adf, &kpss, level)?,
        adf,
        kpss,
        hurst: hurst(y, spec.max_lag)?,
        variance_ratio: variance_ratio(y, &spec.horizons)?,
        reversion: None,
        half_life_interval: None,
        stationary_std: None,
        z_score: None,
        cusum: None,
        break_detected: None,
        unavailable: None,
    };
    if spec.regression == AdfRegression::Trend {
        report.unavailable = Some("A trend does not identify a fixed equilibrium".into());
        return Ok(report);
    }
    let ar_series = ar1_fit(y)?;
    let center = ar_series.fit.equilibrium;
    let interval_fit = ar_series.fit;
    report.reversion = Some(ar_series.fit);
    let Some(center) = center else {
        report.unavailable = Some("AR(1) persistence has magnitude at least one".into());
        return Ok(report);
    };

    let n_obs = interval_fit.n_obs;
    if n_obs <= 2 {
        return Err(Error::Validation(
            "Reversion diagnostics require positive AR(1) residual degrees of freedom".into(),
        ));
    }
    let sd = ar_series.stationary_std()?;
    report.stationary_std = Some(sd);
    report.z_score = Some(standardize(report.current, center, sd)?);
    let stability = cusum_from_residuals(&ar_series.residuals, n_obs - 2)?;
    report.break_detected = Some(stability.p_value < 1.0 - level);
    report.cusum = Some(stability);
    report.half_life_interval = Some(half_life_interval_with_fit(
        y,
        &interval_fit,
        &spec.interval,
    )?);
    Ok(report)
}

/// Prespecified hedge training and holdout windows for one spread.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SpreadStudySpec {
    /// Two to twelve distinct security labels in matrix order. The first is the dependent
    /// leg of a two-security fit.
    pub names: Vec<String>,
    /// Consecutive, increasing ordinals aligned to matrix rows.
    pub periods: Vec<i32>,
    /// Last training period inclusive. Holdout begins one period later.
    pub train_end: i32,
    /// Holdout diagnostics with a constant. Lagged changes also set the
    /// training Engle–Granger lags or Johansen order minus one.
    pub report: ReversionSpec,
    /// Fixed hedge vector in column order, one finite weight per security with a
    /// nonzero first entry, such as `[1.0, -1.37]` for the first leg less 1.37
    /// times the second. Omit to estimate the hedge on the training window. The
    /// training tests are always those of the estimated hedge, so a fixed vector
    /// can be read against them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weights: Option<Vec<f64>>,
}

/// Estimated training relationship and disjoint frozen-weight evaluation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SpreadStudy {
    /// Fitted column order, evaluation dates, split and settings.
    pub spec: SpreadStudySpec,
    /// Pairwise training test, present for two securities only.
    pub engle_granger: Option<EngleGrangerTest>,
    /// System training tests, present for three or more securities only.
    pub johansen: Option<JohansenTest>,
    /// Hedge vector in input column order, fixed for the entire study.
    pub weights: Vec<f64>,
    /// In-sample hedge values in spread units, before centering.
    pub training_spread: Vec<f64>,
    /// Arithmetic mean of training spread levels.
    pub training_mean: f64,
    /// Population standard deviation of training spread levels.
    pub training_std: f64,
    /// Levels under the original hedge vector, after the last training period.
    pub holdout_spread: Vec<f64>,
    /// Holdout levels standardized with the frozen training moments only.
    pub holdout_z_scores: Vec<f64>,
    /// Retrospective diagnostics estimated exclusively on the holdout window.
    pub holdout: ReversionReport,
}

/// Estimate an ordered hedge on training data and test it on later observations.
///
/// For a pair the spread is the first leg minus its estimated hedge ratio
/// times the second. For a basket use the leading Johansen vector. A fixed
/// `spec.weights` vector replaces the estimated one for every spread level,
/// moment and holdout test, for example to stress the hedge ratio. Inspect
/// the training tests before interpreting either candidate as cointegrated.
/// The holdout report is conditional on those weights. Only the frozen
/// training moments enter the dated Z-scores.
///
/// # Arguments
///
/// * `data` - Flattened observation-major matrix of finite security levels, such as
///   spreads in basis points. Provide one row per `spec.periods` entry and one column
///   per `spec.names` entry in that order. Each row represents the same observation
///   time for all legs.
/// * `spec` - [`crate::SpreadStudySpec`] names two to twelve legs, supplies
///   consecutive period ordinals and separates training from holdout after the
///   inclusive `train_end`. Use constant-mean holdout settings. Omit `weights` to
///   estimate the hedge on training data or give one finite weight per leg with a
///   nonzero first weight. Both windows must support their respective tests.
///
/// # Returns
///
/// Training cointegration tests and moments, the selected hedge vector
/// and a disjoint holdout path. `holdout_z_scores` uses training moments,
/// whereas `holdout` summarizes the full evaluation window retrospectively.
/// Neither series represents executed positions or realized trading returns.
///
/// # Errors
///
/// Rejects misalignment, gaps, invalid training cutoffs, unsupported models,
/// singular hedge fits, fixed weights of the wrong length, nonfinite or with a
/// zero first weight, zero training dispersion or failed component tests.
///
/// # References
///
/// For pairs see Engle and Granger (1987), [Co-integration and Error
/// Correction: Representation, Estimation, and Testing](https://ideas.repec.org/a/ecm/emetrp/v55y1987i2p251-76.html).
/// For systems see Johansen (1991), [Estimation and Hypothesis Testing
/// of Cointegration Vectors in Gaussian Vector Autoregressive Models](https://doi.org/10.2307/2938278).
/// Both training tests precede the holdout in this workflow.
pub fn spread_study(data: &[f64], spec: &SpreadStudySpec) -> Result<SpreadStudy> {
    let k = spec.names.len();
    let n = spec.periods.len();
    if !(2..=12).contains(&k)
        || n.checked_mul(k) != Some(data.len())
        || data.iter().any(|v| !v.is_finite())
    {
        return Err(Error::Validation(
            "Spread study needs two to twelve finite security levels per period in matrix order"
                .into(),
        ));
    }
    check_names(&spec.names, false)?;
    if spec.report.regression != AdfRegression::Constant
        || spec
            .periods
            .windows(2)
            .any(|p| p[0].checked_add(1) != Some(p[1]))
    {
        return Err(Error::Validation(
            "Spread study requires a constant and consecutive increasing periods".into(),
        ));
    }
    let split = spec.periods.partition_point(|&p| p <= spec.train_end);
    if split == 0 || split == n {
        return Err(Error::Validation(
            "Training cutoff must leave two nonempty windows".into(),
        ));
    }
    check_workspace(n.saturating_mul(12))?;
    let train = &data[..split * k];
    let (weights, engle_granger, johansen) = if k == 2 {
        let (y, x): (Vec<_>, Vec<_>) = train.chunks_exact(k).map(|row| (row[0], row[1])).unzip();
        let test = engle_granger(
            &y,
            &x,
            &EngleGrangerSpec {
                lags: spec.report.lags,
                regression: AdfRegression::Constant,
            },
        )?;
        (vec![1.0, -test.hedge_ratio], Some(test), None)
    } else {
        let test = johansen(
            train,
            &JohansenSpec {
                names: spec.names.clone(),
                lags: spec
                    .report
                    .lags
                    .checked_add(1)
                    .ok_or_else(|| Error::Validation("Johansen order exceeds range".into()))?,
                regression: AdfRegression::Constant,
            },
        )?;
        // A rotation within a tied eigenspace would change the selected trade.
        if spec.weights.is_none()
            && test.eigenvalues[0] - test.eigenvalues[1] <= 16.0 * f64::EPSILON * split as f64
        {
            return Err(Error::Validation(
                "Leading Johansen hedge is unidentified at tied eigenvalues".into(),
            ));
        }
        (test.vectors[0].clone(), None, Some(test))
    };
    let weights = match &spec.weights {
        None => weights,
        Some(fixed) => {
            if fixed.len() != k || fixed.iter().any(|w| !w.is_finite()) || fixed[0] == 0.0 {
                return Err(Error::Validation(
                    "Fixed hedge weights need one finite weight per security and a nonzero first weight"
                        .into(),
                ));
            }
            fixed.clone()
        }
    };
    let mut training_spread = crate::basket_spread(data, &weights)?;
    let holdout_spread = training_spread.split_off(split);
    let cs = crate::baskets::spread_scale(&training_spread)?;
    let training_mean = cs.mean();
    let training_std = cs.population_std()?.unwrap_or_default();
    if training_std == 0.0 {
        return Err(Error::Computation(
            "Unrepresentable training dispersion".into(),
        ));
    }
    let holdout_z_scores = holdout_spread
        .iter()
        .map(|&v| crate::baskets::score(&cs, v))
        .collect::<Result<Vec<_>>>()?;
    let holdout = reversion_report(&holdout_spread, &spec.report)?;
    Ok(SpreadStudy {
        spec: spec.clone(),
        engle_granger,
        johansen,
        weights,
        training_spread,
        training_mean,
        training_std,
        holdout_spread,
        holdout_z_scores,
        holdout,
    })
}
