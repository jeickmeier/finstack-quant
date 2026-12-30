//! ARDL order search, error correction and linear or partial-sum responses.
//!
//! Compare candidate lag orders after discarding the longest requested history
//! once. The selected unrestricted change equation also determines the
//! equivalent levels coefficients and conditional step paths.

use super::{ArdlBoundTest, ArdlReference, inference, lags::ecm_row};
use crate::{
    Covariance, LinearFit, LinearSpec, WaldSpec, WaldTest, check_finite, check_names, check_work,
    check_workspace, ensure_finite_computation, linear, map_core_numeric,
    series::var::{ROOT_LIMIT, ar_radius},
    structural_change::asymmetric::{signed_sums, step},
    wald_test,
};
use finstack_quant_core::{
    Error, Result,
    math::{elementary, summation::neumaier_sum},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// A candidate autoregressive order and potentially distinct distributed lags.
///
/// Every candidate uses the same start date, after the longest outcome or
/// driver lag requested anywhere in the grid. Order distances count
/// observation periods.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DistributedOrder {
    /// Number of lagged outcomes, at least one.
    pub p: usize,
    /// One last included lag per original driver in `names` order, zero for
    /// the current level alone. Both signed branches inherit this lag.
    pub q: Vec<usize>,
}

/// Deterministic cases in Pesaran, Shin and Smith (2001).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ArdlCase {
    /// I. Omit both deterministic terms and test the levels alone.
    None,
    /// II. Constant included in the joint null.
    RestrictedConstant,
    /// III. Include a constant outside the joint null and omit the trend.
    Constant,
    /// IV. Test the trend jointly with levels and leave the constant unrestricted.
    RestrictedTrend,
    /// V. Include both constant and trend outside the joint null.
    Trend,
}

impl ArdlCase {
    pub(super) fn intercept(self) -> bool {
        self != Self::None
    }
    pub(super) fn trend(self) -> bool {
        matches!(self, Self::RestrictedTrend | Self::Trend)
    }
    pub(super) fn t_test(self) -> bool {
        !matches!(self, Self::RestrictedConstant | Self::RestrictedTrend)
    }
}

/// Penalized Gaussian likelihood on a common estimation sample.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ArdlCriterion {
    /// Akaike penalty of two per fitted parameter.
    Aic,
    /// Schwarz penalty of the log sample size per fitted parameter.
    Bic,
    /// Hannan–Quinn penalty of twice the log log sample size per parameter.
    Hq,
}

/// Conditional ARDL in levels with optional asymmetric driver changes.
///
/// Supply a distinct lag vector per candidate in original driver order.
/// Splitting a driver creates two columns for inference. Match the
/// reference bounds to that expanded dimension and the deterministic case.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ArdlBoundsSpec {
    /// One nonblank label per driver before splitting. The original and
    /// expanded names must each be unique after trimming and exclude
    /// `intercept`.
    pub names: Vec<String>,
    /// Finite outcome levels at consecutive, equally spaced dates in
    /// chronological order. Use one consistent response unit throughout.
    pub y: Vec<f64>,
    /// Finite driver levels in the same row order, one column per name.
    pub x: Vec<Vec<f64>>,
    /// Nonempty grid in tie-breaking order. Both signs inherit the original driver's lag.
    pub orders: Vec<DistributedOrder>,
    /// Deterministic specification and associated null restrictions.
    pub case: ArdlCase,
    /// Criterion to minimize, including one variance parameter in the penalty.
    pub criterion: ArdlCriterion,
    /// Last reported horizon for a permanent unit step. Zero returns only impact.
    pub horizon: usize,
    /// Driver names to split into cumulative increases and signed decreases, default empty.
    #[serde(default)]
    pub asymmetric: Vec<String>,
    /// True if any input is known to be integrated of order two. Such a fit is rejected.
    #[serde(default)]
    pub known_i2: bool,
    /// Tail size strictly between zero and 0.5, matching the requested critical values.
    pub alpha: f64,
    /// Matched critical values or a seeded null simulation.
    pub reference: ArdlReference,
}

/// Model search diagnostics in the supplied candidate order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ArdlCandidate {
    /// Candidate lag specification before splitting any asymmetric driver.
    pub order: DistributedOrder,
    /// Penalized negative twice Gaussian log likelihood.
    pub score: f64,
}

/// Equality restrictions for one partial-sum pair, conditional on the chosen order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ArdlSymmetry {
    /// Input driver label shared by the two signed partial sums.
    pub name: String,
    /// Equal long-run slopes, testing the two level coefficients at their common denominator.
    pub long_run: WaldTest,
    /// Equal coefficients at all included difference lags, absent for a levels-only driver.
    pub short_run: Option<WaldTest>,
    /// Joint equality of both level and difference effects.
    pub joint: WaldTest,
}

/// Selected levels equation, equivalent change equation and bounds inference.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ArdlBoundsFit {
    /// Common observation count, excluding the longest requested lag.
    pub n_obs: usize,
    /// Selected order before the partial-sum expansion.
    pub order: DistributedOrder,
    /// All common-sample candidate scores in input order.
    pub scores: Vec<ArdlCandidate>,
    /// Deterministic terms governing the F and t nulls.
    pub case: ArdlCase,
    /// Driver labels after expansion. The minus branch accumulates nonpositive changes.
    pub names: Vec<String>,
    /// Unrestricted change equation on lagged levels, changes and deterministic terms.
    pub ecm: LinearFit,
    /// Coefficients on lagged outcomes in levels, beginning at lag one.
    pub autoregressive: Vec<f64>,
    /// Level coefficients by expanded driver from lag zero through its last lag.
    pub distributed: Vec<Vec<f64>>,
    /// One-step conditional predictions in levels, evaluated using level lags.
    pub level_predictions: Vec<f64>,
    /// One-step conditional levels reconstructed from the fitted first differences.
    pub ecm_predictions: Vec<f64>,
    /// Outcome units per unit driver increase, including the slope on each signed decrease series.
    pub long_run: Vec<f64>,
    /// Classical delta-method standard errors of long-run slopes, conditional on selected lags.
    pub std_errors: Vec<f64>,
    /// Permanent-step responses by expanded driver from impact through horizon.
    /// Minus branches use a negative unit change and include its sign.
    pub multipliers: Vec<Vec<f64>>,
    /// Largest autoregressive companion root modulus. Values at or above one
    /// rule out interpreting the long-run ratio as a stable limit.
    pub radius: f64,
    /// Symmetry restrictions per asymmetric original driver.
    pub symmetry: Vec<ArdlSymmetry>,
    /// Joint PSS levels test including any restricted deterministic term.
    pub f_test: ArdlBoundTest,
    /// Left-tail test on the lagged outcome for cases I, III and V, absent
    /// when the null restricts a deterministic term.
    pub t_test: Option<ArdlBoundTest>,
    /// Qualifications for boundary or unstable roots, order selection and
    /// partial-sum dependence. Empty when none of these apply.
    pub warnings: Vec<String>,
}

struct Expanded {
    names: Vec<String>,
    x: Vec<Vec<f64>>,
    // Index into the original driver's lag vector.
    source: Vec<usize>,
    // Indices of positive branches. The negative branch follows immediately.
    pairs: Vec<usize>,
}

impl Expanded {
    fn expand(&self, order: &DistributedOrder) -> DistributedOrder {
        DistributedOrder {
            p: order.p,
            q: self.source.iter().map(|&j| order.q[j]).collect(),
        }
    }
}

fn prepare(s: &ArdlBoundsSpec) -> Result<(Expanded, usize)> {
    let k = s.names.len();
    let n = s.y.len();
    check_names(&s.names, true)?;
    check_names(&s.asymmetric, false)?;
    check_finite(&s.y)?;
    if s.known_i2 || !(s.alpha > 0. && s.alpha < 0.5) {
        return Err(Error::Validation(
            "ARDL bounds exclude known I(2) inputs and require 0 < alpha < 0.5".into(),
        ));
    }
    if k == 0
        || n == 0
        || n != s.x.len()
        || s.orders.is_empty()
        || s.x.iter().any(|r| r.len() != k)
        || s.asymmetric.iter().any(|a| !s.names.contains(a))
    {
        return Err(Error::Validation(
            "ARDL requires aligned levels, driver labels, asymmetric subset and candidate orders"
                .into(),
        ));
    }
    for row in &s.x {
        check_finite(row)?;
    }
    let mut start = 0;
    let mut width = 0;
    let mut seen = BTreeSet::new();
    for o in &s.orders {
        if o.p == 0 || o.q.len() != k || !seen.insert(o) {
            return Err(Error::Validation(
                "ARDL orders must be distinct with p >= 1 and one q per original driver".into(),
            ));
        }
        start = start.max(o.p).max(o.q.iter().copied().max().unwrap_or(0));
        let cols = o.q.iter().fold(o.p.saturating_add(2), |width, &q| {
            width.saturating_add(q.saturating_add(1).saturating_mul(2))
        });
        width = width.max(cols);
    }
    if start >= n {
        return Err(Error::Validation(
            "ARDL lags exceed the estimation history".into(),
        ));
    }
    let steps = s.horizon.saturating_add(1);
    check_workspace(
        n.saturating_mul(width)
            .saturating_mul(20)
            .saturating_add(k.saturating_mul(steps).saturating_mul(4))
            .saturating_add(width.saturating_mul(s.names.iter().map(String::len).sum())),
    )?;
    check_work(
        n.saturating_mul(width)
            .saturating_mul(width)
            .saturating_mul(s.orders.len())
            .saturating_add(width.saturating_mul(k).saturating_mul(steps)),
        "ARDL order search and responses",
    )?;
    let mut names = Vec::new();
    let mut source = Vec::new();
    let mut pairs = Vec::new();
    for (j, name) in s.names.iter().enumerate() {
        if s.asymmetric.contains(name) {
            pairs.push(source.len());
            names.extend([format!("{name}+"), format!("{name}-")]);
            source.extend([j, j]);
        } else {
            names.push(name.clone());
            source.push(j);
        }
    }
    check_names(&names, true)?;
    let x = if pairs.is_empty() {
        s.x.clone()
    } else {
        let levels: BTreeMap<_, _> = (0..).zip(s.x.iter().cloned()).collect();
        let sums = signed_sums(&levels, 0, n as i32 - 1)?;
        s.x.iter()
            .zip(sums.into_values())
            .map(|(row, signed)| {
                let mut values = Vec::with_capacity(source.len());
                for (j, &v) in row.iter().enumerate() {
                    if s.asymmetric.contains(&s.names[j]) {
                        values.extend_from_slice(&signed[2 * j..2 * j + 2]);
                    } else {
                        values.push(v);
                    }
                }
                values
            })
            .collect()
    };
    Ok((
        Expanded {
            names,
            x,
            source,
            pairs,
        },
        start,
    ))
}

impl DistributedOrder {
    pub(super) fn width(&self, case: ArdlCase) -> usize {
        self.p + self.q.len() + self.q.iter().sum::<usize>() + usize::from(case.trend())
    }

    pub(super) fn design(
        &self,
        case: ArdlCase,
        start: usize,
        y: &[f64],
        x: &[Vec<f64>],
    ) -> (Vec<f64>, Vec<f64>) {
        let mut design = Vec::with_capacity(self.width(case) * (y.len() - start));
        let mut response = Vec::with_capacity(y.len() - start);
        for t in start..y.len() {
            response.push(y[t] - y[t - 1]);
            ecm_row(&mut design, self.p, &self.q, |j| y[t - j], |j| &x[t - j]);
            if case.trend() {
                design.push(t as f64);
            }
        }
        (design, response)
    }

    fn changes(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
        (0..self.q.iter().copied().max().unwrap_or(0)).flat_map(|lag| {
            self.q
                .iter()
                .enumerate()
                .filter_map(move |(j, &q)| (q > lag).then_some((j, lag)))
        })
    }
}

fn select(
    s: &ArdlBoundsSpec,
    e: &Expanded,
    start: usize,
) -> Result<(Vec<ArdlCandidate>, usize, LinearFit)> {
    let mut scores = Vec::new();
    let mut best = None;
    let n = (s.y.len() - start) as f64;
    let penalty = match s.criterion {
        ArdlCriterion::Aic => 2.,
        ArdlCriterion::Bic => elementary::log(n),
        ArdlCriterion::Hq => 2. * elementary::log(elementary::log(n)),
    };
    for (index, order) in s.orders.iter().enumerate() {
        let o = e.expand(order);
        let mut names = vec!["outcome[t-1]".into()];
        names.extend(
            e.names
                .iter()
                .zip(&o.q)
                .map(|(label, &q)| format!("{label}[t-{}]", usize::from(q > 0))),
        );
        names.extend((1..o.p).map(|j| format!("dy[{j}]")));
        names.extend(
            o.changes()
                .map(|(j, lag)| format!("d({})[{lag}]", e.names[j])),
        );
        if s.case.trend() {
            names.push("trend".into());
        }
        let (design, y) = o.design(s.case, start, &s.y, &e.x);
        let mut fit = linear(
            &design,
            &y,
            &LinearSpec {
                names,
                intercept: s.case.intercept(),
                covariance: Covariance::Classical,
                level: 0.95,
                weights: None,
                periods: None,
                clusters: None,
                other_clusters: None,
            },
        )?;
        if fit.negligible_residuals || fit.rss <= 0. {
            return Err(Error::Validation(
                "ARDL search needs nondegenerate innovations".into(),
            ));
        }
        fit.rows = (start..s.y.len()).collect();
        let score = n
            * (1. + elementary::log(std::f64::consts::TAU) + elementary::log(fit.rss)
                - elementary::log(n))
            + (fit.rank + 1) as f64 * penalty;
        if best.as_ref().is_none_or(|(_, v, _)| score < *v) {
            best = Some((index, score, fit));
        }
        scores.push(ArdlCandidate {
            order: order.clone(),
            score,
        });
    }
    let (index, _, fit) = best.ok_or_else(|| Error::Validation("empty ARDL grid".into()))?;
    Ok((scores, index, fit))
}

struct Levels {
    ar: Vec<f64>,
    beta: Vec<Vec<f64>>,
    slopes: Vec<f64>,
    se: Vec<f64>,
    multipliers: Vec<Vec<f64>>,
}

fn convert(
    s: &ArdlBoundsSpec,
    e: &Expanded,
    o: &DistributedOrder,
    fit: &LinearFit,
) -> Result<Levels> {
    let ci = usize::from(s.case.intercept());
    let k = e.names.len();
    let b = &fit.coefficients;
    let phi = b[ci];
    let mut ar = vec![0.; o.p];
    ar[0] = 1. + phi;
    for j in 1..o.p {
        let d = b[ci + k + j];
        ar[j - 1] += d;
        ar[j] -= d;
    }
    let scale = neumaier_sum(ar.iter().map(|a| a.abs()).chain([1.]))?;
    if phi.abs() <= f64::EPSILON.sqrt() * scale {
        return Err(Error::Validation(
            "ARDL long-run ratio undefined at near-zero adjustment".into(),
        ));
    }
    let mut beta: Vec<_> = o.q.iter().map(|q| vec![0.; q + 1]).collect();
    let mut slopes = Vec::new();
    let mut se = Vec::new();
    for (j, row) in beta.iter_mut().enumerate() {
        let col = ci + 1 + j;
        row[usize::from(o.q[j] > 0)] = b[col];
        let theta = -b[col] / phi;
        let v = &fit.covariance;
        let variance = neumaier_sum([
            v[col][col],
            2. * theta * v[ci][col],
            theta * theta * v[ci][ci],
        ])?;
        slopes.push(ensure_finite_computation(
            theta,
            "ARDL multiplier overflow",
        )?);
        se.push(ensure_finite_computation(
            variance.sqrt() / phi.abs(),
            "ARDL delta variance undefined",
        )?);
    }
    for (i, (j, lag)) in o.changes().enumerate() {
        let delta = b[ci + k + o.p + i];
        beta[j][lag] += delta;
        beta[j][lag + 1] -= delta;
    }
    let multipliers = beta
        .iter()
        .enumerate()
        .map(|(j, terms)| {
            let mut values = step(&ar, terms, s.horizon)?;
            if j > 0 && e.pairs.contains(&(j - 1)) {
                for v in &mut values {
                    *v = -*v;
                }
            }
            Ok(values)
        })
        .collect::<Result<_>>()?;
    Ok(Levels {
        ar,
        beta,
        slopes,
        se,
        multipliers,
    })
}

fn symmetry(
    s: &ArdlBoundsSpec,
    e: &Expanded,
    o: &DistributedOrder,
    fit: &LinearFit,
) -> Result<Vec<ArdlSymmetry>> {
    let ci = usize::from(s.case.intercept());
    let restriction = |i: usize| {
        let mut r = vec![0.; fit.rank];
        r[i] = 1.;
        r[i + 1] = -1.;
        r
    };
    let test = |r: Vec<Vec<f64>>| {
        wald_test(
            fit,
            &WaldSpec {
                targets: vec![0.; r.len()],
                restrictions: r,
            },
        )
    };
    let mut results = Vec::new();
    for &j in &e.pairs {
        let level = restriction(ci + 1 + j);
        let mut short: Vec<_> = o
            .changes()
            .enumerate()
            .filter(|(_, (col, _))| *col == j)
            .map(|(i, _)| restriction(ci + o.p + e.names.len() + i))
            .collect();
        let short_run = if short.is_empty() {
            None
        } else {
            Some(test(short.clone())?)
        };
        let long_run = test(vec![level.clone()])?;
        short.push(level);
        results.push(ArdlSymmetry {
            name: s.names[e.source[j]].clone(),
            long_run,
            short_run,
            joint: test(short)?,
        });
    }
    Ok(results)
}

fn fit(s: &ArdlBoundsSpec) -> Result<ArdlBoundsFit> {
    let (e, start) = prepare(s)?;
    let (scores, index, ecm) = select(s, &e, start)?;
    let order = s.orders[index].clone();
    let o = e.expand(&order);
    let levels = convert(s, &e, &o, &ecm)?;
    let radius = ar_radius(&levels.ar)?;
    let symmetry = symmetry(s, &e, &o, &ecm)?;
    let (f_test, t_test) = inference::tests(s, &o, &ecm)?;
    let mut level_predictions = Vec::new();
    let mut ecm_predictions = Vec::new();
    for (r, t) in (start..s.y.len()).enumerate() {
        let c = if s.case.intercept() {
            ecm.coefficients[0]
        } else {
            0.
        };
        let trend = if s.case.trend() {
            ecm.coefficients[ecm.rank - 1] * t as f64
        } else {
            0.
        };
        let lagged = levels
            .ar
            .iter()
            .enumerate()
            .map(|(j, b)| b * s.y[t - j - 1]);
        let terms = levels.beta.iter().enumerate().flat_map(|(j, row)| {
            let x = &e.x;
            row.iter()
                .enumerate()
                .map(move |(lag, b)| b * x[t - lag][j])
        });
        level_predictions.push(neumaier_sum(lagged.chain(terms).chain([c, trend]))?);
        ecm_predictions.push(neumaier_sum([
            s.y[t - 1],
            s.y[t] - s.y[t - 1],
            -ecm.residuals[r],
        ])?);
    }
    let mut warnings = Vec::new();
    if radius >= ROOT_LIMIT {
        warnings.push(
            "Unstable outcome dynamics. The long-run ratio need not be a limiting step response."
                .into(),
        );
    }
    if scores.len() > 1 {
        warnings.push("Inference conditions on the selected order.".into());
    }
    if !symmetry.is_empty() {
        warnings.push("Bounds use the expanded driver count. Partial sums may violate the independent null simulation.".into());
    }
    Ok(ArdlBoundsFit {
        n_obs: ecm.n_obs,
        order,
        scores,
        case: s.case,
        names: e.names,
        ecm,
        autoregressive: levels.ar,
        distributed: levels.beta,
        level_predictions,
        ecm_predictions,
        long_run: levels.slopes,
        std_errors: levels.se,
        multipliers: levels.multipliers,
        radius,
        symmetry,
        f_test,
        t_test,
        warnings,
    })
}

/// Select a conditional ARDL or NARDL and test for a levels relationship.
///
/// Fit all candidates on a common sample, retaining the first minimum.
/// The Pesaran–Shin–Smith bounds allow I(0) and I(1) regressors. The caller
/// must rule out higher integration orders. A statistic between or on the
/// two critical points leaves the decision inconclusive.
///
/// # Arguments
///
/// * `spec` - [`crate::ArdlBoundsSpec`] pairs each finite outcome level with one
///   row of driver levels on a consecutive calendar. Supply distinct candidate
///   orders with one last lag per original driver and identify any asymmetric
///   drivers by name. Match the critical-value reference to the deterministic
///   case, expanded driver count and tail probability. Choose a criterion and
///   the final step horizon in observation periods.
///
/// # Returns
///
/// Common-sample scores, the selected error-correction equation and level
/// predictions, and permanent-step paths in expanded driver order. The F test
/// is always present. Cases II and IV omit the t test. Inspect warnings before
/// treating a long-run ratio as a limiting response.
///
/// # Errors
///
/// Rejects invalid levels, lags, known I(2) series, singular designs, unresolved
/// adjustment, insufficient simulation support and excessive work.
///
/// # References
///
/// - Pesaran, Shin and Smith (2001). [Bounds testing approaches to the analysis
///   of level relationships](https://doi.org/10.1002/jae.616). The five
///   deterministic cases determine the restrictions. The built-in critical points
///   are independently simulated approximations.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{
///     ArdlBoundsSpec, ArdlCase, ArdlCriterion, ArdlReference, DistributedOrder, ardl_bounds,
/// };
///
/// let fit = ardl_bounds(&ArdlBoundsSpec {
///     names: vec!["sales".into()],
///     y: vec![2., 4., 1., 3., 2., 5., 6., 3., 7., 2.],
///     x: vec![vec![4.], vec![3.], vec![2.], vec![5.], vec![1.],
///             vec![3.], vec![5.], vec![2.], vec![3.], vec![4.]],
///     orders: vec![DistributedOrder { p: 1, q: vec![1] }],
///     case: ArdlCase::RestrictedConstant, criterion: ArdlCriterion::Bic,
///     horizon: 2, asymmetric: vec![], known_i2: false,
///     alpha: 0.05, reference: ArdlReference::Asymptotic,
/// })?;
/// assert!(fit.t_test.is_none());
/// assert_eq!(fit.multipliers[0].len(), 3);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn ardl_bounds(spec: &ArdlBoundsSpec) -> Result<ArdlBoundsFit> {
    fit(spec).map_err(|error| map_core_numeric("ARDL bounds", error))
}
