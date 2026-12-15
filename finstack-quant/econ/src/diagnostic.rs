//! Spread diagnostics, with separate inference for estimated weights and
//! observations collected after those weights have been frozen.

use crate::{
    AdfRegression, AdfSpec, AdfTest, Covariance, CusumTest, EngleGrangerSpec, EngleGrangerTest,
    HalfLifeInterval, HalfLifeSpec, HurstFit, JohansenSpec, JohansenTest, KpssRegression, KpssSpec,
    KpssTest, LinearSpec, MeanReversion, VarianceRatioTest, adf, check_names, check_workspace,
    cusum_test, engle_granger, half_life_interval, hurst, johansen, kpss, linear, mean_reversion,
    series::scaled_levels, variance_ratio,
};
use finstack_quant_core::{
    Error, Result,
    math::{
        stats::{mean, population_std},
        summation::neumaier_sum,
    },
};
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
    /// Only KPSS rejects.
    Nonstationary,
    /// Both tests reject their respective nulls.
    Conflicting,
    /// Neither test rejects its null.
    Inconclusive,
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
    /// Unit-root test including finite-sample cutoffs.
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
    /// Half-life uncertainty in observation periods for stable, fixed-mean fits.
    pub half_life_interval: Option<HalfLifeInterval>,
    /// Fitted stationary standard deviation in spread units, when defined.
    pub stationary_std: Option<f64>,
    /// Last deviation from fitted equilibrium in stationary standard deviations.
    pub z_score: Option<f64>,
    /// OLS residual CUSUM for the stable AR(1) with an intercept.
    pub cusum: Option<CusumTest>,
    /// Whether CUSUM rejects stability at the specified significance level.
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
    if !z.is_finite() || (z == 0.0 && value != center) {
        return Err(Error::Internal("Unrepresentable spread Z-score".into()));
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
/// * `y` - Consecutive, finite levels in a common unit, oldest first.
///   For hedge weights estimated from the same data use [`spread_study()`]
///   with a disjoint evaluation window.
/// * `spec` - Deterministic terms, lag choices in observation periods,
///   bootstrap settings and common coverage. Trend mode omits fixed-mean
///   parameters. An unstable AR coefficient omits stationary statistics.
///
/// # Errors
///
/// Rejects unsupported specifications, insufficient data, unidentified
/// component tests and unrepresentable statistics.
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
    let ar = mean_reversion(y)?;
    let (center, phi) = (ar.equilibrium, ar.phi);
    report.reversion = Some(ar);
    let Some(center) = center else {
        report.unavailable = Some("AR(1) persistence has magnitude at least one".into());
        return Ok(report);
    };

    // Fit the same AR(1) in shifted, scaled units to keep residual sums
    // representable. Residual CUSUM is invariant to this change in units.
    let (mut scaled, scale) = scaled_levels(y)?;
    let origin = scaled[0];
    for v in &mut scaled {
        *v -= origin;
    }
    let fit = linear(
        &scaled[..y.len() - 1],
        &scaled[1..],
        &LinearSpec {
            names: vec!["lag".into()],
            intercept: true,
            covariance: Covariance::Classical,
            level,
            weights: None,
            clusters: None,
            other_clusters: None,
            periods: None,
        },
    )?;
    let sd = ((fit.rss / fit.n_obs as f64) / (1.0 - phi.abs()) / (1.0 + phi.abs())).sqrt() * scale;
    if !sd.is_finite() || sd <= 0.0 {
        return Err(Error::Internal(
            "Unresolved stationary spread dispersion".into(),
        ));
    }
    report.stationary_std = Some(sd);
    report.z_score = Some(standardize(report.current, center, sd)?);
    let stability = cusum_test(&fit)?;
    report.break_detected = Some(stability.p_value < 1.0 - level);
    report.cusum = Some(stability);
    report.half_life_interval = Some(half_life_interval(y, &spec.interval)?);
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
/// times the second. For a basket use the leading Johansen vector. Inspect
/// the training tests before interpreting either candidate as cointegrated.
/// The holdout report is conditional on those weights. Only the frozen
/// training moments enter the dated Z-scores.
///
/// # Arguments
///
/// * `data` - Flat observation-major matrix of finite, aligned security levels,
///   such as credit spreads in basis points. Each row must contain one value
///   per security, observed at the corresponding period in `spec`.
/// * `spec` - Column labels, consecutive period ordinals, inclusive training
///   cutoff and constant-mean holdout settings. Both windows must be long
///   enough for their respective estimators.
///
/// # Errors
///
/// Rejects misalignment, gaps, invalid training cutoffs, unsupported models,
/// singular hedge fits, zero training dispersion or failed component tests.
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
        if test.eigenvalues[0] - test.eigenvalues[1] <= 16.0 * f64::EPSILON * split as f64 {
            return Err(Error::Validation(
                "Leading Johansen hedge is unidentified at tied eigenvalues".into(),
            ));
        }
        (test.vectors[0].clone(), None, Some(test))
    };
    // Hedge terms can nearly cancel. Restore the multiplication errors
    // alongside each product before summing the legs.
    let mut training_spread = data
        .chunks_exact(k)
        .map(|row| {
            neumaier_sum(weights.iter().zip(row).flat_map(|(&w, &x)| {
                let product = w * x;
                [product, w.mul_add(x, -product)]
            }))
        })
        .collect::<Result<Vec<_>>>()?;
    let holdout_spread = training_spread.split_off(split);
    let training_mean = mean(&training_spread)?.unwrap_or_default();
    let training_std = population_std(&training_spread)?.unwrap_or_default();
    if training_std == 0.0 {
        return Err(Error::Validation(
            "Spread has no training dispersion".into(),
        ));
    }
    let holdout_z_scores = holdout_spread
        .iter()
        .map(|&value| standardize(value, training_mean, training_std))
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
