//! Phillips, Wu and Yu (2011) and Phillips, Shi and Yu (2015).
//!
//! Each endpoint admits a fixed-start statistic and a maximum across admissible starts.
//! Calibrate both sequences pointwise and their maxima globally. Dated runs are
//! retrospective and can change when the calibration sample grows.

use super::simulation::{SimulatedTail, sign, simulated_tail, validate};
use crate::{
    AdfRegression, AdfSpec, check_work, check_workspace, map_core_numeric,
    regression::bootstrap::default_level, scale::scaled_levels, series::adf::tau_statistic,
};
use finstack_quant_core::{
    Error, Result,
    math::{elementary::hypot, random::Pcg64Rng},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Null path generator used identically for global and endpoint quantiles.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BubbleCalibration {
    /// Gaussian random walk with independent standard normal innovations.
    #[default]
    GaussianWalk,
    /// Multiply each observed increment by an independent standard normal draw.
    WildNormal,
    /// Multiply each observed increment by an independent equiprobable sign.
    WildRademacher,
}

/// Sampling and simulation settings for recursive right-tailed unit-root tests.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BubbleSpec {
    /// Complete, equally spaced levels from oldest to newest, in consistent units.
    pub y: Vec<f64>,
    /// Initial integer date, default zero. Each subsequent level advances one period and the
    /// final date must fit in `i32`.
    #[serde(default)]
    pub first: i32,
    /// Minimum usable regression rows after differencing and lagging. Must exceed `lags + 2`
    /// and leave at least one endpoint in the sample.
    pub min_window: usize,
    /// Fixed number of lagged differences, default zero. Every regression has an intercept.
    #[serde(default)]
    pub lags: usize,
    /// Minimum run of rejecting endpoints to report, default one. Choose from one through
    /// `y.len() - min_window - lags`.
    #[serde(default = "one")]
    pub duration: usize,
    /// Upper critical probability, positive and at most `B / (B + 1)` for `B` replications. The
    /// default 0.95 corresponds to a 5% upper-tail test.
    #[serde(default = "default_level")]
    pub level: f64,
    /// Random walk or wild bootstrap. Defaults to an independent Gaussian walk.
    #[serde(default)]
    pub calibration: BubbleCalibration,
    /// Number B of simulated null paths, at least two.
    pub replications: usize,
    /// PCG64 seed from zero through 2^53 − 1.
    pub seed: u64,
}

fn one() -> usize {
    1
}

/// Expanding and backward-supremum ADF statistics for a common endpoint.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BubbleEndpoint {
    /// Date of the final included level and response.
    pub end: i32,
    /// ADF statistic for the window beginning at the first supplied level.
    pub adf: f64,
    /// Upper-tail test for this expanding-window statistic.
    pub adf_test: SimulatedTail,
    /// Largest ADF statistic among admissible starts at this endpoint.
    pub bsadf: f64,
    /// Date of the first level in the maximizing window, earliest on exact ties.
    pub start: i32,
    /// First response date of that maximizing window after lagging.
    pub first_response: i32,
    /// Upper-tail test of the backward supremum at this endpoint.
    pub bsadf_test: SimulatedTail,
}

/// A sustained run of pointwise rejections, including both boundary dates.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BubbleEpisode {
    /// Date of the first above-critical endpoint.
    pub start: i32,
    /// Last consecutive above-critical date, including the final sample date if still active.
    pub end: i32,
}

/// Recursive unit-root evidence and historical date stamps.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BubbleFit {
    /// Count of consecutive input levels before lagging, including the initial condition.
    pub n_obs: usize,
    /// Period code of the first supplied level, used as the fixed start in every expanding
    /// window.
    pub first: i32,
    /// Inclusive final level date and last endpoint in the recursive path.
    pub last: i32,
    /// Unit-root null tested against an explosive alternative.
    pub null: String,
    /// Right tail, where unusually large ADF statistics indicate evidence of explosiveness.
    pub tail: String,
    /// Intercept-only deterministic specification shared by observed and simulated ADF
    /// regressions.
    pub regression: AdfRegression,
    /// Fixed lag order used on every actual and simulated window.
    pub lags: usize,
    /// Minimum regression sample size in usable differences.
    pub min_window: usize,
    /// Minimum run of consecutive pointwise rejections required to report an episode.
    pub duration: usize,
    /// Probability of the simulated upper critical quantile.
    pub level: f64,
    /// Null path generator for all critical values.
    pub calibration: BubbleCalibration,
    /// Number of independent null paths reused across all endpoints and both global maxima.
    pub replications: usize,
    /// Simulation seed, with PCG64 stream zero.
    pub seed: u64,
    /// Largest expanding-window ADF statistic over endpoints, with the first input level fixed
    /// as the start.
    pub sadf: f64,
    /// Global upper-tail test of the fixed-start maximum.
    pub sadf_test: SimulatedTail,
    /// Maximum statistic over both start and end dates.
    pub gsadf: f64,
    /// Global upper-tail test of the varying-start maximum.
    pub gsadf_test: SimulatedTail,
    /// Ordered by endpoint from the first admissible window through the final level.
    pub path: Vec<BubbleEndpoint>,
    /// Runs above the expanding-window pointwise critical sequence.
    pub sadf_episodes: Vec<BubbleEpisode>,
    /// Runs above the backward-supremum pointwise critical sequence.
    pub episodes: Vec<BubbleEpisode>,
}

#[derive(Clone, Copy)]
struct Point {
    expanding: f64,
    backward: f64,
    start: usize,
}

// Append one row to a triangular QR factor with Givens rotations. The
// order is [constant, lagged changes, lagged level, response]. Keeping
// the response last gives its residual norm without subtracting two sums
// of squares. Use Core hypot even for tiny changes on a large price level.
fn append(r: &mut [f64], row: &mut [f64]) {
    let width = row.len();
    for (j, previous) in r.chunks_exact_mut(width).enumerate() {
        if row[j] == 0. {
            continue;
        }
        let norm = hypot(previous[j], row[j]);
        let c = previous[j] / norm;
        let s = row[j] / norm;
        previous[j] = norm;
        for (old, new) in previous[j + 1..].iter_mut().zip(&mut row[j + 1..]) {
            (*old, *new) = (c * *old + s * *new, c * *new - s * *old);
        }
    }
}

/// Visit starts in chronological order, initializing all endpoints at start
/// zero. Later windows replace a maximum only on strict improvement, keeping
/// its earliest start when statistics coincide.
fn scan(y: &[f64], spec: &BubbleSpec) -> Result<Vec<Point>> {
    let lag = spec.lags;
    let first_end = spec.min_window + lag;
    let count = y.len() - first_end;
    let regression = AdfSpec {
        lags: lag,
        regression: AdfRegression::Constant,
    };
    let mut path = Vec::<Point>::with_capacity(count);
    let changes: Vec<_> = y.windows(2).map(|w| w[1] - w[0]).collect();
    let k = lag + 2;
    let width = k + 1;
    let mut r = vec![0.; width * width];
    let mut row = vec![0.; width];
    for start in 0..count {
        r.fill(0.);
        for end in start + lag + 1..y.len() {
            row[0] = 1.;
            for j in 1..=lag {
                row[j] = changes[end - 1 - j] - changes[start + lag - j];
            }
            row[k - 1] = y[end - 1] - y[start + lag];
            row[k] = changes[end - 1] - changes[start + lag];
            append(&mut r, &mut row);
            let rows = end - start - lag;
            if rows < spec.min_window {
                continue;
            }
            // Start each expansion with the canonical rank-checked ADF.
            // Appending observations preserves full column rank. With the
            // lagged level last, its partial t is R[level,response] / sigma.
            let value = if rows == spec.min_window {
                tau_statistic(&y[start..=end], &regression)?.1
            } else {
                let sigma = r[k * width + k] / ((rows - k) as f64).sqrt();
                let t = r[(k - 1) * width + k] / sigma;
                crate::ensure_finite_computation(t, "unresolved recursive ADF window")?
            };
            if start == 0 {
                path.push(Point {
                    expanding: value,
                    backward: value,
                    start,
                });
            } else {
                let point = &mut path[end - first_end];
                if value > point.backward {
                    point.backward = value;
                    point.start = start;
                }
            }
        }
    }
    Ok(path)
}

fn maxima(path: &[Point]) -> (f64, f64) {
    path.iter()
        .fold((f64::NEG_INFINITY, f64::NEG_INFINITY), |(a, b), p| {
            (a.max(p.expanding), b.max(p.backward))
        })
}

fn episodes(
    path: &[BubbleEndpoint],
    duration: usize,
    significant: impl Fn(&BubbleEndpoint) -> bool,
) -> Vec<BubbleEpisode> {
    path.split(|p| !significant(p))
        .filter(|run| run.len() >= duration)
        .map(|run| BubbleEpisode {
            start: run[0].end,
            end: run[run.len() - 1].end,
        })
        .collect()
}

/// Scan for right-tailed explosive episodes with SADF and GSADF.
///
/// # Arguments
///
/// * `spec` - [`crate::BubbleSpec`] supplies consecutive finite levels in one unit and an
///   integer start date. For a start at row `i`, the first usable response is at `i + lags +
///   1`. Choose `min_window` in usable responses, `duration` in consecutive rejecting
///   endpoints and `level` as an upper critical probability. Gaussian walks simulate fresh
///   shocks. Wild calibration scales each observed increment by a random multiplier and
///   assumes serially uncorrelated changes under the null. Pointwise dates use full-sample
///   calibration without a global pretest.
///
/// # Returns
///
/// Global tests of both maxima, a chronological path of pointwise tests and inclusive
/// episode dates for each sequence. A run starts at the first rejecting endpoint, which can
/// precede confirmation by `duration - 1` periods. Empty episode lists indicate no
/// qualifying runs.
///
/// # Errors
///
/// Rejects invalid dates, inadequate windows, unresolved regression variance,
/// rank loss, excessive workspace or work, unsafe seeds and unattainable levels.
/// Every simulated path must be estimable.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{BubbleCalibration, BubbleSpec, bubble_scan};
///
/// let scan = bubble_scan(&BubbleSpec {
///     y: vec![9., 10., 9.5, 10.2, 10.1, 11., 10.4, 11.7, 12.4, 13.],
///     first: 100, min_window: 5, lags: 0, duration: 2,
///     calibration: BubbleCalibration::GaussianWalk, level: 0.95, replications: 99, seed: 7,
/// })?;
/// assert_eq!(scan.path[0].end, 105);
/// assert_eq!(scan.last, 109);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # References
///
/// * Phillips, Wu and Yu (2011). [Explosive Behavior in the 1990s Nasdaq: When Did Exuberance
///   Escalate Asset Values?](https://doi.org/10.1111/j.1468-2354.2010.00625.x). Fixed-start
///   expanding windows.
/// * Phillips, Shi and Yu (2015). [Testing for Multiple Bubbles: Historical Episodes of
///   Exuberance and Collapse in the S&P 500](https://doi.org/10.1111/iere.12132). Varying-start
///   windows and retrospective dating.
pub fn bubble_scan(spec: &BubbleSpec) -> Result<BubbleFit> {
    let b = spec.replications;
    let last = validate(&spec.y, spec.first, spec.seed, b, spec.level)?;
    let n = spec.y.len();
    let count = n.saturating_sub(spec.min_window).saturating_sub(spec.lags);
    if spec.min_window <= spec.lags.saturating_add(2) || spec.duration == 0 || spec.duration > count
    {
        return Err(Error::Validation(
            "invalid minimum ADF window, lag order or episode duration".into(),
        ));
    }
    let k = spec.lags + 2;
    // One checked fit per start and incremental QR thereafter.
    let work = n
        .saturating_add(spec.min_window)
        .saturating_mul(count)
        .saturating_mul(k + 1)
        .saturating_mul(k + 1)
        .saturating_mul(b.saturating_add(1));
    check_work(work, "recursive ADF scan")?;
    check_workspace(
        n.saturating_mul(12 * k + 64)
            .saturating_add(b.saturating_mul(2 * count + 2)),
    )?;
    let (values, _) = scaled_levels(&spec.y)?;
    let observed = scan(&values, spec).map_err(|e| map_core_numeric("observed ADF window", e))?;
    let (sadf, gsadf) = maxima(&observed);
    let mut expanding = vec![vec![0.; b]; count];
    let mut backward = vec![vec![0.; b]; count];
    let mut sadf_draws = Vec::with_capacity(b);
    let mut gsadf_draws = Vec::with_capacity(b);
    let mut rng = Pcg64Rng::new(spec.seed, 0);
    let mut simulated = vec![0.; n];
    for j in 0..b {
        for i in 1..n {
            let increment = values[i] - values[i - 1];
            simulated[i] = simulated[i - 1]
                + match spec.calibration {
                    BubbleCalibration::GaussianWalk => rng.normal(0., 1.)?,
                    BubbleCalibration::WildNormal => increment * rng.normal(0., 1.)?,
                    BubbleCalibration::WildRademacher => increment * sign(&mut rng),
                };
        }
        let path = scan(&simulated, spec)
            .map_err(|e| Error::Computation(format!("null ADF path {j} failed: {e}")))?;
        let (a, g) = maxima(&path);
        sadf_draws.push(a);
        gsadf_draws.push(g);
        for (i, p) in path.iter().enumerate() {
            expanding[i][j] = p.expanding;
            backward[i][j] = p.backward;
        }
    }
    let mut path = Vec::with_capacity(count);
    for (i, p) in observed.into_iter().enumerate() {
        let start = spec.first + p.start as i32;
        path.push(BubbleEndpoint {
            start,
            first_response: start + (spec.lags + 1) as i32,
            end: spec.first + (spec.min_window + spec.lags + i) as i32,
            adf: p.expanding,
            adf_test: simulated_tail(p.expanding, &mut expanding[i], spec.level),
            bsadf: p.backward,
            bsadf_test: simulated_tail(p.backward, &mut backward[i], spec.level),
        });
    }
    Ok(BubbleFit {
        n_obs: n,
        first: spec.first,
        last,
        null: "unit_root".into(),
        tail: "right".into(),
        regression: AdfRegression::Constant,
        lags: spec.lags,
        min_window: spec.min_window,
        duration: spec.duration,
        level: spec.level,
        seed: spec.seed,
        calibration: spec.calibration,
        replications: b,
        sadf,
        gsadf,
        sadf_test: simulated_tail(sadf, &mut sadf_draws, spec.level),
        gsadf_test: simulated_tail(gsadf, &mut gsadf_draws, spec.level),
        sadf_episodes: episodes(&path, spec.duration, |p| p.adf_test.reject),
        episodes: episodes(&path, spec.duration, |p| p.bsadf_test.reject),
        path,
    })
}
