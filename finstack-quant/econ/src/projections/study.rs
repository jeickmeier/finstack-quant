//! Dated projection methods and joint inference.
//!
//! Build each horizon on its own exact calendar support. Marginal fits
//! contribute aligned influence columns. Spline and GMM methods instead
//! collect eligible frames before a common estimation step.
use super::{
    common::{covariance, finite, interval, invalid},
    estimates, joint,
};
use crate::{
    AndersonRubinComponent, ProjectionBand, ProjectionRow, ProjectionSpec,
    projection::{self, Sample},
};
use finstack_quant_core::{Result, math::special_functions::logistic};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Dependence allowed between shock-date observations.
///
/// White applies to either design. Use HAC for a single series and
/// Driscoll–Kraay for a panel. The common bandwidth must be below the input
/// row count and is used as supplied, without a horizon-specific increase.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum ProjectionInference {
    /// White HC0, treating individual observations as independent.
    White,
    /// Single-series Bartlett HAC on actual dates.
    Hac {
        /// Maximum included lag in calendar periods, including zero.
        bandwidth: usize,
    },
    /// Bartlett HAC after summing entity scores at each calendar date.
    DriscollKraay {
        /// Maximum included lag in calendar periods, including zero.
        bandwidth: usize,
    },
}

impl ProjectionInference {
    pub(super) fn bandwidth(self) -> usize {
        match self {
            Self::White => 0,
            Self::Hac { bandwidth } | Self::DriscollKraay { bandwidth } => bandwidth,
        }
    }
}

/// Shock identification, smoothing or adjustment for horizon regressions.
///
/// Use IV with a single row-level instrument. Joint GMM takes a separate
/// rectangular instrument matrix and estimates supported leads together.
/// State and propensity methods require predictors aligned to the original
/// observations, before exclusions at any horizon.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum ProjectionMethod {
    /// Separate OLS regression at each horizon.
    Linear,
    /// Just-identified IV with inversion of the reduced-form Wald test.
    Iv {
        /// Nonempty, strictly increasing finite effects in outcome units per shock unit.
        grid: Vec<f64>,
    },
    /// Two-step joint linear GMM over supported horizons after partial regression.
    JointGmm {
        /// One finite row per observation with at least one instrument and fewer
        /// columns than observations. Exclude controls and constant.
        instruments: Vec<Vec<f64>>,
    },
    /// Cubic B-splines over at least two distinct horizons with free controls at each lead.
    Smooth {
        /// Finite knots in calendar periods, strictly increasing and
        /// interior to the horizon range. An empty vector omits interior knots.
        knots: Vec<f64>,
        /// Positive multiplier on summed squared second differences of basis coefficients.
        penalty: f64,
    },
    /// Interact the shock and controls with a logistic function of the previous state.
    Logistic {
        /// Finite state observations in original row order. The fit lags these by one calendar period.
        states: Vec<f64>,
        /// Finite state value where each regime has half weight.
        /// Higher states increase the weight on the high-state response.
        midpoint: f64,
        /// Positive transition steepness in reciprocal state units.
        slope: f64,
    },
    /// Single-series inverse probability weighting requiring shocks of exactly zero or one.
    Propensity {
        /// Include separate linear outcome models in the two arms for doubly robust adjustment.
        augmented: bool,
        /// One known treatment probability strictly between zero and
        /// one per input row, in original order. Omit to fit a binary
        /// logit with intercept on the retained controls at each horizon.
        /// Both treatment arms must remain represented.
        probabilities: Option<Vec<f64>>,
    },
}

/// Horizon-specific projection settings for [`crate::projections()`].
///
/// Choose a common dependence rule for the stacked responses. Supply one
/// or more distinct horizons and preserve the original row order in every
/// method-specific input, including entity codes when supplied.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProjectionStudySpec {
    /// Dated observations. Omit binary state. Supply the instrument only for IV.
    pub rows: Vec<ProjectionRow>,
    /// Omit for a single series with distinct periods. For a panel,
    /// supply one integer code per row and unique entity-period pairs.
    /// Entity effects are absorbed separately at each horizon.
    pub entities: Option<Vec<i32>>,
    /// Unique nonnegative periods from the shock to the outcome, in requested order.
    pub horizons: Vec<u32>,
    /// Number of consecutive lags of both outcome and shock. Zero omits
    /// automatic lags. Missing required dates exclude that origin.
    pub lags: usize,
    /// Sum increments through the horizon inclusive, requiring a gap-free path.
    pub cumulative: bool,
    /// Central normal interval coverage strictly between zero and one.
    pub level: f64,
    /// Estimation method and any method-specific instruments or conditioning variables.
    pub method: ProjectionMethod,
    /// Dependence assumptions for the sandwich covariance. Use White
    /// for independent rows, HAC for a series or Driscoll–Kraay for a panel.
    /// Any supplied bandwidth applies unchanged to all horizons.
    pub inference: ProjectionInference,
}

/// Marginal estimation support and impulse estimates.
///
/// `effects` and available uncertainty vectors follow the fit's label order.
/// Use `covariance_offset` to locate the corresponding block. Weak IV can
/// leave a grid test available without a conventional interval.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProjectionEstimate {
    /// Requested lead in calendar periods, where zero is contemporaneous.
    pub horizon: u32,
    /// Zero-based original row numbers at the shock origins after all exclusions.
    pub rows: Vec<usize>,
    /// Number of distinct dates among retained shock origins.
    pub dates: usize,
    /// Responses in label order. Empty when unavailable.
    pub effects: Vec<f64>,
    /// Sandwich errors in label order. Suppressed when IV is weak.
    pub std_errors: Vec<f64>,
    /// Pointwise normal intervals in effect units.
    pub pointwise: Vec<ProjectionBand>,
    /// Starting row and column in the joint covariance, absent without supported inference.
    pub covariance_offset: Option<usize>,
    /// Single-instrument first-stage robust Wald statistic when defined.
    pub first_stage_wald: Option<f64>,
    /// True for an unresolved or weak IV first stage under the Wald threshold of ten.
    pub weak_instrument: bool,
    /// Nonrejection mask in supplied candidate order for IV.
    pub ar_accepted: Vec<bool>,
    /// Consecutive accepted grid runs without interpolation, truncated at grid endpoints.
    pub ar_set: Vec<AndersonRubinComponent>,
    /// Treatment probabilities or high-state weights in retained row order.
    pub probabilities: Vec<f64>,
    /// Excluded instruments after control and fixed-effect projection for joint GMM.
    pub instruments: Vec<Vec<f64>>,
    /// Reason for an unavailable estimate or withheld uncertainty.
    pub unavailable: Option<String>,
}

impl ProjectionEstimate {
    fn empty(horizon: u32) -> Self {
        Self {
            horizon,
            rows: vec![],
            dates: 0,
            effects: vec![],
            std_errors: vec![],
            pointwise: vec![],
            covariance_offset: None,
            first_stage_wald: None,
            weak_instrument: false,
            ar_accepted: vec![],
            ar_set: vec![],
            probabilities: vec![],
            instruments: vec![],
            unavailable: None,
        }
    }
}

/// Projection estimates and covariance in requested horizon order.
///
/// Only responses with a covariance offset occupy the joint matrix.
/// Logistic projections label low and high effects separately. Other
/// methods use a single effect per supported horizon.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProjectionStudyFit {
    /// Within-horizon effect labels in coefficient order.
    pub labels: Vec<String>,
    /// One record per requested horizon, preserving unsupported leads.
    pub responses: Vec<ProjectionEstimate>,
    /// Sandwich ordered by supported horizon then label. See each covariance offset.
    pub covariance: Vec<Vec<f64>>,
    /// Inference rule and effective truncation lag.
    pub inference: ProjectionInference,
    /// Joint two-step GMM overidentifying statistic, absent for exact identification.
    pub hansen_j: Option<f64>,
    /// Excess moments over supported horizons, present only for overidentified joint GMM.
    pub hansen_df: Option<usize>,
    /// Upper-tail chi-square probability, absent without an overidentification test.
    pub hansen_p_value: Option<f64>,
}

pub(super) struct Frame {
    pub sample: Sample,
    pub intercept: bool,
    pub width: usize,
    pub excluded: Vec<Vec<f64>>,
    pub index: usize,
}

fn validate(spec: &ProjectionStudySpec) -> Result<(ProjectionSpec, projection::Calendar)> {
    let n = spec.rows.len();
    let panel = spec.entities.is_some();
    let opt = ProjectionSpec {
        horizons: spec.horizons.clone(),
        lags: spec.lags,
        cumulative: spec.cumulative,
        level: spec.level,
        bandwidth: spec.inference.bandwidth(),
        bootstrap: None,
        identification: None,
    };
    let calendar = projection::validate(&spec.rows, spec.entities.as_deref(), &opt)?;
    if spec.rows[0].state.is_some()
        || spec.rows[0].instrument.is_some() != matches!(spec.method, ProjectionMethod::Iv { .. })
    {
        return Err(invalid(
            "omit row states and supply an instrument only for IV projections",
        ));
    }
    if matches!(spec.inference, ProjectionInference::DriscollKraay { .. }) && !panel
        || matches!(spec.inference, ProjectionInference::Hac { .. }) && panel
    {
        return Err(invalid(
            "use HAC for one series or Driscoll-Kraay for a panel",
        ));
    }
    let mut extras = 0;
    let mut outputs = spec.horizons.len();
    match &spec.method {
        ProjectionMethod::Linear => {}
        ProjectionMethod::Iv { grid } => {
            crate::check_finite(grid)?;
            if grid.is_empty() || grid.windows(2).any(|w| w[0] >= w[1]) {
                return Err(invalid("IV requires an increasing effect grid"));
            }
            crate::check_workspace(outputs.saturating_mul(grid.len()).saturating_mul(8))?;
        }
        ProjectionMethod::Logistic {
            states,
            midpoint,
            slope,
        } => {
            if states.len() != n || !midpoint.is_finite() || !slope.is_finite() || *slope <= 0. {
                return Err(invalid(
                    "logistic projections require aligned states, finite midpoint and positive slope",
                ));
            }
            crate::check_finite(states)?;
            outputs *= 2;
        }
        ProjectionMethod::Propensity { probabilities, .. } => {
            if panel || spec.rows.iter().any(|r| !matches!(r.shock, 0.0 | 1.0)) {
                return Err(invalid(
                    "propensity requires a single series with binary shocks",
                ));
            }
            if let Some(p) = probabilities
                && (p.len() != n || p.iter().any(|&v| !(v > 0. && v < 1.)))
            {
                return Err(invalid(
                    "treatment probabilities must be aligned and strictly between zero and one",
                ));
            }
        }
        ProjectionMethod::JointGmm { instruments } => {
            extras = instruments.first().map_or(0, Vec::len);
            if extras == 0
                || extras >= n
                || instruments.len() != n
                || instruments.iter().any(|row| row.len() != extras)
            {
                return Err(invalid(
                    "expected aligned instrument rows with fewer instruments than observations",
                ));
            }
            crate::check_finite(instruments.iter().flatten())?;
            outputs = outputs.saturating_mul(extras);
        }
        ProjectionMethod::Smooth { knots, penalty } => {
            crate::check_finite(knots)?;
            let (lo, hi) = limits(spec);
            if lo >= hi
                || !penalty.is_finite()
                || *penalty <= 0.
                || knots.windows(2).any(|w| w[0] >= w[1])
                || knots.iter().any(|&v| v <= lo || v >= hi)
            {
                return Err(invalid(
                    "smoothing requires distinct horizons, ordered interior knots and a positive penalty",
                ));
            }
            let k = knots.len() + 4;
            let stacked = n.saturating_mul(outputs).saturating_add(k);
            crate::check_workspace(stacked.saturating_mul(k).saturating_mul(12))?;
            crate::check_work(
                stacked
                    .saturating_mul(k)
                    .saturating_mul(k.saturating_add(outputs)),
                "smoothed projections",
            )?;
        }
    }
    let w = spec.rows[0].controls.len() + spec.lags * 2 + extras + 3;
    let terms = n.saturating_mul(spec.horizons.len());
    crate::check_workspace(
        terms
            .saturating_mul(w)
            .saturating_mul(20)
            .saturating_add(outputs.saturating_pow(2).saturating_mul(16)),
    )?;
    crate::check_work(
        terms.saturating_mul(w.saturating_pow(2)).saturating_add(
            n.saturating_mul(outputs.saturating_pow(2))
                .saturating_mul(opt.bandwidth + 1),
        ),
        "projection system",
    )?;
    Ok((opt, calendar))
}

pub(super) fn limits(spec: &ProjectionStudySpec) -> (f64, f64) {
    spec.horizons
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), &h| {
            (lo.min(f64::from(h)), hi.max(f64::from(h)))
        })
}

fn frame(
    spec: &ProjectionStudySpec,
    opt: &ProjectionSpec,
    calendar: &projection::Calendar,
    est: &mut ProjectionEstimate,
    index: usize,
    eligible: Option<&[usize]>,
) -> Result<Frame> {
    let mut sample = Sample::collect(
        &spec.rows,
        opt,
        calendar,
        est.horizon,
        None,
        &mut est.rows,
        eligible,
    )?;
    let n = sample.y.len();
    if n == 0 {
        return Err(invalid("no complete origins at this horizon"));
    }
    let width = sample.controls.len() / n;
    let mut columns: Vec<_> = crate::panel::columns_of(&sample.controls, width).collect();
    let extra = match &spec.method {
        ProjectionMethod::Logistic {
            states,
            midpoint,
            slope,
        } => {
            for &i in &est.rows {
                let issuer = spec.entities.as_ref().map_or(0, |entities| entities[i]);
                let t = spec.rows[i].period - 1;
                let past = calendar[&(issuer, t)];
                est.probabilities
                    .push(logistic(finite(slope * (states[past] - midpoint))?)?);
            }
            columns.push(est.probabilities.clone());
            for j in 0..width {
                let product = columns[j]
                    .iter()
                    .zip(&est.probabilities)
                    .map(|(x, p)| x * p)
                    .collect();
                columns.push(product);
            }
            columns.push(
                sample
                    .shock
                    .iter()
                    .zip(&est.probabilities)
                    .map(|(x, p)| x * p)
                    .collect(),
            );
            0
        }
        ProjectionMethod::JointGmm { instruments } => {
            let count = instruments[0].len();
            columns.extend((0..count).map(|_| Vec::with_capacity(n)));
            for &i in &est.rows {
                for (column, &value) in columns[width..].iter_mut().zip(&instruments[i]) {
                    column.push(value);
                }
            }
            count
        }
        _ => 0,
    };
    let total = columns.len();
    sample.controls = crate::panel::row_major(&columns);
    let width = total - extra;
    let intercept = spec.entities.is_none();
    let absorbed = if intercept {
        1
    } else {
        let weights: std::collections::BTreeMap<_, _> = est
            .rows
            .iter()
            .copied()
            .zip(est.probabilities.iter().copied())
            .collect();
        let rank = sample.absorb(total, &mut est.rows);
        if !weights.is_empty() {
            est.probabilities = est.rows.iter().map(|i| weights[i]).collect();
        }
        rank?
    };
    est.dates = sample
        .dates
        .iter()
        .collect::<std::collections::BTreeSet<_>>()
        .len();
    if est.dates <= opt.bandwidth || sample.y.len() <= absorbed + width + extra.max(1) {
        return Err(invalid(
            "insufficient dates or residual degrees of freedom at this horizon",
        ));
    }
    let excluded = if extra > 0 {
        let mut columns: Vec<_> = crate::panel::columns_of(&sample.controls, total).collect();
        let excluded = columns.split_off(width);
        sample.controls = crate::panel::row_major(&columns);
        excluded
    } else {
        vec![]
    };
    Ok(Frame {
        sample,
        width,
        intercept,
        excluded,
        index,
    })
}

/// Estimate horizon-specific shock responses and their common sandwich covariance.
///
/// Shock histories and outcomes follow exact calendar leads and lags. Panel
/// projections absorb issuer effects on each retained sample. Inference uses
/// the specified common Bartlett bandwidth, so choose it to reflect overlap.
/// IV grid inversion tests each null without relying on strong identification.
/// Causal interpretations require valid shock or treatment identification.
///
/// # References
///
/// * Jordà (2005), [Estimation and Inference of Impulse Responses by Local Projections](https://doi.org/10.1257/0002828053828518).
/// * Barnichon and Brownlees (2019), [Impulse Response Estimation by Smooth Local Projections](https://doi.org/10.1162/rest_a_00778).
///   The smooth method uses a second-difference penalty on cubic spline coefficients.
///
/// # Arguments
///
/// * `spec` - A [`crate::ProjectionStudySpec`] with distinct calendar
///   horizons, finite dated rows and optional aligned entity codes. Express
///   lags and horizons at the observation frequency. Supply outcome increments
///   when accumulating through each horizon. Omit binary row states. The
///   [`crate::ProjectionMethod`] determines which extra columns to supply
///   in original row order. Only IV takes a row-level instrument. Select
///   [`crate::ProjectionInference`] for a single series or a panel and a
///   two-sided confidence level in (0, 1). Choose the common bandwidth
///   explicitly to account for overlap across the requested leads.
///
/// # Returns
///
/// A [`crate::ProjectionStudyFit`] preserving every requested horizon.
/// Responses carry source indices and any marginal failure reason. Read the
/// joint covariance by response offset then effect label. The matrix can be
/// empty when no horizon supports inference.
///
/// # Errors
///
/// Rejects inconsistent keys, nonfinite values, unsupported options, excessive
/// work and unidentified joint systems. Marginal support failures are reported
/// at their original positions in the response vector.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{
///     ProjectionInference, ProjectionMethod, ProjectionRow, ProjectionStudySpec, projections,
/// };
///
/// let rows = [(0, 1., 3.), (1, -1., 1.), (2, 2., 0.), (3, 0., 4.), (4, 1., 2.), (5, 3., 2.)]
///     .into_iter()
///     .map(|(period, shock, outcome)| ProjectionRow {
///         period, shock, outcome, instrument: None, state: None, controls: vec![],
///     })
///     .collect();
/// let fit = projections(&ProjectionStudySpec {
///     rows, entities: None, horizons: vec![0, 1], lags: 0, cumulative: false,
///     level: 0.9, method: ProjectionMethod::Linear, inference: ProjectionInference::White,
/// })?;
/// assert_eq!(fit.responses[0].covariance_offset, Some(0));
/// assert_eq!(fit.responses[1].covariance_offset, Some(1));
/// assert_eq!(fit.covariance.len(), 2);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn projections(spec: &ProjectionStudySpec) -> Result<ProjectionStudyFit> {
    let (opt, calendar) = validate(spec)?;
    let transition = matches!(spec.method, ProjectionMethod::Logistic { .. });
    let eligible = transition.then(|| {
        spec.rows
            .iter()
            .enumerate()
            .filter_map(|(i, row)| {
                let key = (
                    spec.entities.as_ref().map_or(0, |v| v[i]),
                    row.period.checked_sub(1)?,
                );
                calendar.contains_key(&key).then_some(i)
            })
            .collect::<Vec<_>>()
    });
    let labels = if transition {
        vec!["low".into(), "high".into()]
    } else {
        vec!["effect".into()]
    };
    let mut output = ProjectionStudyFit {
        labels,
        responses: vec![],
        covariance: vec![],
        inference: spec.inference,
        hansen_j: None,
        hansen_df: None,
        hansen_p_value: None,
    };
    let mut frames = Vec::new();
    let mut scores = Vec::new();
    for (i, &horizon) in spec.horizons.iter().enumerate() {
        let mut est = ProjectionEstimate::empty(horizon);
        let result =
            frame(spec, &opt, &calendar, &mut est, i, eligible.as_deref()).and_then(|data| {
                if matches!(
                    spec.method,
                    ProjectionMethod::JointGmm { .. } | ProjectionMethod::Smooth { .. }
                ) {
                    frames.push(data);
                } else {
                    let influence = estimates::marginal(spec, &data, &mut est)?;
                    if !influence.is_empty() {
                        est.covariance_offset = Some(scores.len());
                    }
                    scores.extend(influence);
                }
                Ok(())
            });
        if let Err(err) = result {
            est.unavailable = Some(err.to_string());
        }
        output.responses.push(est);
    }
    if !frames.is_empty() {
        scores = joint::estimate(spec, frames, &mut output)?;
    }
    output.covariance = covariance(spec, &scores)?;
    let critical = crate::normal_critical(spec.level)?;
    for response in &mut output.responses {
        if let Some(offset) = response.covariance_offset {
            for (j, &effect) in response.effects.iter().enumerate() {
                let error = finite(output.covariance[offset + j][offset + j].sqrt())?;
                response.std_errors.push(error);
                response.pointwise.push(interval(effect, error, critical)?);
            }
        }
    }
    Ok(output)
}
