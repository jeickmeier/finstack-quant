//! Sector fixed effects and one Gaussian random intercept per issuer.
//! Profile restricted likelihood as in Bates et al. (2015), JSS 67(1),
//! doi:10.18637/jss.v067.i01. Within-issuer contrasts are independent
//! of the variance ratio, so their thin QR factor can be reused.

use crate::{check_names, check_workspace, checks::map_core_numeric};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary,
        solver::BrentSolver,
        summation::{NeumaierAccumulator, neumaier_sum, scaled_dot},
    },
};
use nalgebra::DMatrix;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// One released observation of an issuer in a frozen sector classification.
///
/// Only supply information available at estimation time. The model groups rows
/// by issuer without inferring a calendar or selecting revisions.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MixedObservation {
    /// Stable, nonempty borrower identifier across observations.
    pub issuer: String,
    /// Nonempty sector name, constant within each issuer.
    pub sector: String,
    /// Finite predictors in the declared order, excluding the intercept.
    pub x: Vec<f64>,
    /// Finite outcome in common units, for example decimal EBITDA margin.
    pub y: f64,
}

/// Linear mixed model of repeated observations with independent issuer effects.
///
/// Include at least one repeated issuer, more issuers than sectors and more
/// observations than fixed terms. Interactions require multiple sectors and
/// must identify predictors in `names`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MixedEffectsSpec {
    /// Nonblank predictor names in the order of each `x`, unique after
    /// trimming and excluding `intercept`. Empty fits sector means with issuer
    /// offsets.
    pub names: Vec<String>,
    /// Distinct labels drawn from `names` whose slopes may differ by sector.
    /// Omitted or empty gives common slopes. Requires two or more sectors when
    /// nonempty.
    #[serde(default)]
    pub interactions: Vec<String>,
    /// Complete observations, with one frozen sector classification per issuer.
    pub rows: Vec<MixedObservation>,
}

/// Partial pooling of one issuer's deviation from the fitted population.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IssuerEffect {
    /// Training identifier used to retrieve this offset at prediction time.
    pub issuer: String,
    /// Sector used when estimating the effect.
    pub sector: String,
    /// Number of training observations contributing to the issuer mean residual.
    pub count: usize,
    /// Weight on the issuer's mean residual. Zero means complete pooling.
    pub weight: f64,
    /// Conditional issuer intercept adjustment in outcome units.
    pub offset: f64,
}

/// Another nearby REML minimum with a material impact on an issuer forecast.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MixedAlternative {
    /// Alternative between-issuer variance divided by its residual variance.
    pub variance_ratio: f64,
    /// Increase in minus twice the profiled log likelihood from the selected minimum.
    pub criterion_gap: f64,
    /// Issuer with the largest absolute offset change.
    pub issuer: String,
    /// Alternative weight on this issuer's mean residual.
    pub weight: f64,
    /// Alternative issuer adjustment in original outcome units.
    pub offset: f64,
}

/// Estimated variance components and conditional issuer effects.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RandomIntercepts {
    /// Between-issuer variance in squared outcome units, possibly zero.
    pub issuer_variance: f64,
    /// Idiosyncratic variance in squared outcome units.
    pub residual_variance: f64,
    /// Shrunken intercept adjustments in lexical issuer order.
    pub effects: Vec<IssuerEffect>,
    /// Other minima within two criterion units that change an issuer offset
    /// by at least a tenth of the selected residual standard deviation.
    pub competitors: Vec<MixedAlternative>,
}

/// REML estimates conditional on a fixed set of exogenous predictors.
///
/// The first sector supplies the reference intercept and slopes. Each
/// subsequent sector contributes an intercept contrast followed by slope
/// contrasts for the interaction predictors in their requested order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MixedEffectsFit {
    /// Input predictor labels in training order.
    pub names: Vec<String>,
    /// Training labels of predictors with sector-specific slopes, empty for common slopes.
    pub interactions: Vec<String>,
    /// Ordered training sectors. The first is the reference level.
    pub sectors: Vec<String>,
    /// Intercept, slopes and sector contrasts in coefficient order.
    pub terms: Vec<String>,
    /// One coefficient per entry of `terms`, in outcome units for intercepts and
    /// outcome units per predictor unit for slopes and their contrasts.
    pub coefficients: Vec<f64>,
    /// Variance components and issuer-level shrinkage estimates.
    pub random: RandomIntercepts,
}

/// Prediction request for one known issuer or a new issuer in a trained
/// sector.
///
/// Provide only original predictors. The training design determines the
/// reference sector and reconstructs sector indicators and interactions.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PredictMixedSpec {
    /// Frozen output of [`crate::mixed_effects()`], estimated before
    /// prediction. Retain its term order and all issuer offsets.
    pub fit: MixedEffectsFit,
    /// Predictor names matching the training order.
    pub names: Vec<String>,
    /// Stable borrower ID. Unseen borrowers use the population mean with no offset.
    pub issuer: String,
    /// A represented sector, matching the fitted one for known borrowers.
    pub sector: String,
    /// One row of finite predictors, in original training units.
    pub x: Vec<f64>,
}

/// Expected outcome conditional on the supplied predictors.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PredictMixedFit {
    /// Sector prediction before applying the issuer adjustment.
    pub population: f64,
    /// Estimated issuer offset, absent for an unseen issuer.
    pub offset: Option<f64>,
    /// Conditional mean in training outcome units, equal to `population` for a new issuer.
    pub mean: f64,
}

#[derive(Debug)]
struct Design {
    width: usize,
    sectors: Vec<String>,
    interactions: Vec<usize>,
}

impl Design {
    fn new(sectors: Vec<String>, drivers: &[String], interactions: &[String]) -> Result<Self> {
        if sectors.len() < 2 && !interactions.is_empty() {
            return Err(Error::Validation(
                "sector interactions require multiple represented sectors in a population fit"
                    .into(),
            ));
        }
        Ok(Self {
            width: drivers.len(),
            sectors,
            interactions: interactions
                .iter()
                .map(|term| {
                    drivers.iter().position(|name| name == term).ok_or_else(|| {
                        Error::Validation(format!("unsupported panel interaction driver {term:?}"))
                    })
                })
                .collect::<Result<_>>()?,
        })
    }

    fn terms(&self, drivers: &[String]) -> Vec<String> {
        let mut names = drivers.to_vec();
        for sector in self.sectors.iter().skip(1) {
            names.push(format!("sector[{sector}]"));
            names.extend(
                self.interactions
                    .iter()
                    .map(|&k| format!("sector[{sector}] × {}", drivers[k])),
            );
        }
        names
    }

    fn encode(&self, sector: &str, x: &[f64], out: &mut Vec<f64>) -> Result<()> {
        if x.len() != self.width || x.iter().any(|v| !v.is_finite()) {
            return Err(Error::Validation(
                "panel forecast requires complete finite driver values".into(),
            ));
        }
        let index = self
            .sectors
            .binary_search_by(|s| s.as_str().cmp(sector))
            .map_err(|_| Error::Validation(format!("unrepresented forecast sector {sector:?}")))?;
        out.extend_from_slice(x);
        for j in 1..self.sectors.len() {
            let active = index == j;
            out.push(f64::from(active));
            out.extend(
                self.interactions
                    .iter()
                    .map(|&k| if active { x[k] } else { 0.0 }),
            );
        }
        Ok(())
    }
}

fn invalid(msg: &str) -> Error {
    Error::Validation(msg.into())
}

fn sector_design(sectors: &[String], names: &[String], interactions: &[String]) -> Result<Design> {
    check_names(names, true)?;
    check_names(interactions, false)?;
    if sectors.is_empty()
        || !sectors.is_sorted_by(|a, b| a < b)
        || sectors.iter().any(|s| s.trim().is_empty())
    {
        return Err(invalid(
            "mixed effects need ordered, unique, nonempty sectors",
        ));
    }
    Design::new(sectors.to_vec(), names, interactions)
}

fn dimension(sectors: usize, names: usize, interactions: usize) -> usize {
    names.saturating_add(1).saturating_add(
        sectors
            .saturating_sub(1)
            .saturating_mul(interactions.saturating_add(1)),
    )
}

// V_i / sigma² = I + ratio * 11'. Only the issuer mean sees the non-unit eigenvalue.
// QR of [X y] yields both the fixed design determinant and the residual norm.
struct Profile {
    within: DMatrix<f64>,
    means: DMatrix<f64>,
    counts: Vec<usize>,
    df: usize,
}

impl Profile {
    fn evaluate(&self, ratio: f64) -> Result<(f64, DMatrix<f64>)> {
        let width = self.within.ncols();
        let mut stack = DMatrix::zeros(width + self.counts.len(), width);
        stack.rows_mut(0, width).copy_from(&self.within);
        let map_sum = |err| map_core_numeric("Mixed effects log-determinant sum overflowed", err);
        let mut log_det = NeumaierAccumulator::new();
        for (i, &n) in self.counts.iter().enumerate() {
            let eigenvalue = 1. + n as f64 * ratio;
            log_det.add(elementary::log(eigenvalue)).map_err(map_sum)?;
            stack.row_mut(width + i).copy_from(&self.means.row(i));
            stack
                .row_mut(width + i)
                .scale_mut((n as f64 / eigenvalue).sqrt());
        }
        let log_det = log_det.get_total().map_err(map_sum)?;
        let r = stack.qr().unpack_r();
        let p = width - 1;
        let tol = 32. * f64::EPSILON * (self.df + p) as f64;
        if r.diagonal()
            .iter()
            .any(|v| !v.is_finite() || v.abs() <= tol)
        {
            return Err(invalid(
                "mixed effects require full rank and resolved residual variation",
            ));
        }
        let fixed_det = neumaier_sum((0..p).map(|j| elementary::log(r[(j, j)].abs())))?;
        let criterion =
            log_det + 2. * (fixed_det + self.df as f64 * elementary::log(r[(p, p)].abs()));
        Ok((criterion, r))
    }

    // Differentiate log |V| + log |X'V⁻¹X| + df log RSS with respect
    // to the variance ratio. For each issuer, solving R' z = [x̄, ȳ]
    // gives the leverage coordinates and the mean residual divided by
    // sqrt(RSS). This avoids differencing nearly equal likelihoods.
    fn derivative(&self, ratio: f64, r: &DMatrix<f64>) -> Result<f64> {
        let p = r.ncols() - 1;
        let z = r
            .tr_solve_upper_triangular(&self.means.transpose())
            .ok_or_else(|| invalid("singular mixed profile"))?;
        neumaier_sum(self.counts.iter().enumerate().map(|(i, &n)| {
            let w = n as f64 / (1. + n as f64 * ratio);
            let h = z.column(i).rows(0, p).norm_squared()
                + self.df as f64 * elementary::powi(z[(p, i)], 2);
            w * (1. - w * h)
        }))
    }

    fn minima(&self) -> Result<Vec<(f64, f64)>> {
        // The weight of an n-row issuer changes fastest near ratio 1/n
        // on a log scale. Keep these knots even for very large issuers.
        let mut grid: Vec<_> = (0..=32).map(|j| elementary::expm1(f64::from(j))).collect();
        for n in self.counts.iter().copied().collect::<BTreeSet<_>>() {
            grid.extend([0.25, 0.5, 1., 2., 4.].map(|a| a / n as f64));
        }
        grid.sort_by(f64::total_cmp);
        grid.dedup();
        let width = self.within.ncols();
        let work = width
            .saturating_mul(width)
            .saturating_mul(width + self.counts.len());
        let mut budget = crate::checks::MAX_WORK / work;
        let mut evaluate = |v| {
            budget = budget
                .checked_sub(1)
                .ok_or_else(|| invalid("mixed REML search exceeds the work budget"))?;
            let (cost, r) = self.evaluate(v)?;
            Ok((cost, self.derivative(v, &r)?))
        };
        let solver = BrentSolver::new(1e-13, 100)?;
        let (zero, mut slope) = evaluate(0.)?;
        let mut minima = Vec::new();
        if slope >= 0. {
            minima.push((0., zero));
        }
        let mut previous = 0.;
        let mut worst = zero;
        let mut endpoint = zero;
        for &ratio in &grid[1..] {
            let (value, next) = evaluate(ratio)?;
            endpoint = value;
            worst = worst.max(value);
            if slope < 0. && next >= 0. {
                let root =
                    solver.solve_in_bracket(|v| evaluate(v).map(|pair| pair.1), previous, ratio)?;
                minima.push((root, evaluate(root)?.0));
            }
            previous = ratio;
            slope = next;
        }
        let best = minima.iter().map(|&(_, v)| v).fold(f64::INFINITY, f64::min);
        if minima.is_empty() || endpoint <= best || worst - best <= 1e-8 {
            return Err(invalid(
                "mixed variance components are not separately resolved",
            ));
        }
        // Minima arrived in increasing ratio order. Prefer more pooling on
        // numerical ties, regardless of the ordering of the training rows.
        let tol = 64. * f64::EPSILON * best.abs().max(1.);
        let winner = minima
            .iter()
            .position(|&(_, v)| v - best <= tol)
            .ok_or_else(|| invalid("unresolved mixed profile minimum"))?;
        minima.swap(0, winner);
        Ok(minima)
    }

    fn offsets(&self, ratio: f64, beta: &[f64], scale: f64) -> Result<Vec<(f64, f64)>> {
        let p = beta.len();
        self.counts
            .iter()
            .enumerate()
            .map(|(i, &count)| {
                let delta = neumaier_sum(
                    std::iter::once(self.means[(i, p)])
                        .chain((0..p).map(|j| -beta[j] * self.means[(i, j)])),
                )?;
                let value = ratio * count as f64;
                let weight = value / (1. + value);
                let offset = weight * delta * scale;
                if !offset.is_finite() {
                    return Err(Error::Computation("issuer effect overflow".into()));
                }
                Ok((weight, offset))
            })
            .collect()
    }
}

/// Estimate sector effects and partially pooled issuer intercepts by REML.
///
/// # Arguments
///
/// * `spec` - [`crate::MixedEffectsSpec`] groups complete rows by stable issuer
///   ID, with a single sector per issuer. Supply finite exogenous predictors in
///   name order and identify any slopes that vary by sector in `interactions`.
///   At least one issuer must repeat and issuers must outnumber sectors. The
///   model assumes independent Gaussian issuer intercepts and independent,
///   homoskedastic Gaussian row errors.
///
/// # Returns
///
/// Fixed coefficients in `terms` order, variance components and a shrunken
/// offset per training issuer. A zero issuer variance implies complete
/// pooling. Inspect `random.competitors` for nearby minima that materially
/// change an offset.
///
/// # Errors
///
/// Rejects inconsistent dimensions, missing labels, singular designs and samples
/// without separately estimable between-issuer and idiosyncratic variances.
/// The profiled REML search scans variance ratios `sigma_u^2 / sigma^2` on the
/// log-spaced grid `expm1(0..=32)` (upper bound `expm1(32) ≈ 7.90e13`) plus
/// issuer-count knots `0.25/n .. 4/n`. Ratios above `expm1(32)` fail as
/// unresolved.
///
/// # References
///
/// - Bates, Mächler, Bolker and Walker (2015). [Fitting Linear Mixed-Effects
///   Models Using lme4](https://doi.org/10.18637/jss.v067.i01). This
///   implementation profiles a single issuer-to-residual variance ratio.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{
///     MixedEffectsSpec, MixedObservation, PredictMixedSpec, mixed_effects, predict_mixed,
/// };
///
/// let rows = [("A", 1.), ("A", 3.), ("B", 5.), ("B", 7.)]
///     .into_iter()
///     .map(|(issuer, y)| MixedObservation {
///         issuer: issuer.into(), sector: "Food".into(), x: vec![], y,
///     })
///     .collect();
/// let fit = mixed_effects(&MixedEffectsSpec {
///     names: vec![], interactions: vec![], rows,
/// })?;
/// let prediction = predict_mixed(&PredictMixedSpec {
///     fit, names: vec![], issuer: "C".into(), sector: "Food".into(), x: vec![],
/// })?;
/// assert!(prediction.offset.is_none());
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn mixed_effects(spec: &MixedEffectsSpec) -> Result<MixedEffectsFit> {
    let n = spec.rows.len();
    check_workspace(n.saturating_mul(24))?;
    let mut groups: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    let mut levels = BTreeSet::new();
    for (i, row) in spec.rows.iter().enumerate() {
        if row.issuer.trim().is_empty() || !row.y.is_finite() {
            return Err(invalid("missing issuer or nonfinite mixed response"));
        }
        let group = groups.entry(&row.issuer).or_default();
        if group
            .first()
            .is_some_and(|&j| spec.rows[j].sector != row.sector)
        {
            return Err(invalid("one sector is required per issuer"));
        }
        group.push(i);
        levels.insert(row.sector.as_str());
    }
    let p = dimension(levels.len(), spec.names.len(), spec.interactions.len());
    if n <= p || groups.len() <= levels.len() || n == groups.len() {
        return Err(invalid(
            "mixed effects need repeated rows and issuer contrasts within sectors",
        ));
    }
    let width = p + 1;
    check_workspace(n.saturating_mul(width).saturating_mul(8))?;
    crate::checks::check_work(
        n.saturating_mul(width).saturating_mul(width),
        "mixed design",
    )?;
    let sectors: Vec<_> = levels.into_iter().map(str::to_owned).collect();
    let model = sector_design(&sectors, &spec.names, &spec.interactions)?;
    let mut terms = model.terms(&spec.names);
    check_names(&terms, true)?;
    terms.insert(0, "intercept".into());
    let mut rows = Vec::with_capacity(n * width);
    for row in &spec.rows {
        rows.push(1.);
        model.encode(&row.sector, &row.x, &mut rows)?;
        rows.push(row.y);
    }
    let mut x = DMatrix::from_row_slice(n, width, &rows);
    let mut scale = Vec::with_capacity(width);
    for mut col in x.column_iter_mut() {
        let s = col.amax();
        if s == 0. {
            return Err(invalid("mixed effects need nonzero columns"));
        }
        col.iter_mut().for_each(|v| *v /= s);
        scale.push(s);
    }
    let mut means = DMatrix::zeros(groups.len(), width);
    for (i, ids) in groups.values().enumerate() {
        for j in 0..width {
            let mu = neumaier_sum(ids.iter().map(|&k| x[(k, j)]))? / ids.len() as f64;
            means[(i, j)] = mu;
            for &k in ids {
                x[(k, j)] -= mu;
            }
        }
    }
    let profile = Profile {
        within: x.qr().unpack_r(),
        means,
        counts: groups.values().map(Vec::len).collect(),
        df: n - p,
    };
    let minima = profile.minima()?;
    let (ratio, cost) = minima[0];
    let solve = |ratio| {
        let (_, r) = profile.evaluate(ratio)?;
        let b = r
            .view((0, 0), (p, p))
            .solve_upper_triangular(&r.view((0, p), (p, 1)))
            .ok_or_else(|| invalid("singular mixed design"))?;
        let residual_sd = r[(p, p)].abs() / (profile.df as f64).sqrt() * scale[p];
        Ok::<_, Error>((b, residual_sd))
    };
    let (beta, residual_sd) = solve(ratio)?;
    let coefficients: Vec<_> = (0..p).map(|j| beta[j] * scale[p] / scale[j]).collect();
    let residual_variance = elementary::powi(residual_sd, 2);
    let issuer_variance = ratio * residual_variance;
    if !issuer_variance.is_finite()
        || !residual_variance.is_finite()
        || residual_variance <= 0.
        || coefficients.iter().any(|b| !b.is_finite())
    {
        return Err(Error::Computation(
            "mixed estimates not representable in original units".into(),
        ));
    }
    let offsets = profile.offsets(ratio, beta.as_slice(), scale[p])?;
    let effects: Vec<_> = groups
        .iter()
        .zip(offsets)
        .map(|((&issuer, ids), (weight, offset))| IssuerEffect {
            issuer: issuer.into(),
            sector: spec.rows[ids[0]].sector.clone(),
            count: ids.len(),
            weight,
            offset,
        })
        .collect();
    let mut competitors = Vec::new();
    for &(variance_ratio, other) in &minima[1..] {
        let criterion_gap = (other - cost).max(0.);
        if criterion_gap > 2. {
            continue;
        }
        let (b, _) = solve(variance_ratio)?;
        let alternative = profile.offsets(variance_ratio, b.as_slice(), scale[p])?;
        let change = |i: usize| (alternative[i].1 - effects[i].offset).abs();
        // Resolve equally affected issuers in lexical order.
        let mut i = 0;
        for j in 1..effects.len() {
            if change(j) > change(i) + 64. * f64::EPSILON * scale[p] {
                i = j;
            }
        }
        if change(i) >= 0.1 * residual_sd {
            competitors.push(MixedAlternative {
                variance_ratio,
                criterion_gap,
                issuer: effects[i].issuer.clone(),
                weight: alternative[i].0,
                offset: alternative[i].1,
            });
        }
    }
    Ok(MixedEffectsFit {
        names: spec.names.clone(),
        interactions: spec.interactions.clone(),
        sectors,
        terms,
        coefficients,
        random: RandomIntercepts {
            issuer_variance,
            residual_variance,
            effects,
            competitors,
        },
    })
}

impl RandomIntercepts {
    fn offset(&self, issuer: &str, sector: &str) -> Result<Option<f64>> {
        let Ok(i) = self
            .effects
            .binary_search_by(|e| e.issuer.as_str().cmp(issuer))
        else {
            return Ok(None);
        };
        let e = &self.effects[i];
        if e.sector != sector {
            return Err(invalid("issuer sector differs from training"));
        }
        Ok(Some(e.offset))
    }
}

// Each published 12-significant-digit field carries at most 5e-12 relative
// rounding error. For w = z/(1+z), the derivative with respect to log(z)
// is w(1-w). Both variance components contribute, plus w's own rounding.
fn consistent_weight(weight: f64, ratio: f64) -> bool {
    let expected = ratio / (1. + ratio);
    let tolerance =
        5e-12 * (weight.abs() + 2. * expected * (1. - expected)) + 16. * f64::EPSILON * expected;
    (weight - expected).abs() <= tolerance
}

/// Predict a mixed-model conditional mean, pooling unseen issuers at sector level.
///
/// # Arguments
///
/// * `spec` - [`crate::PredictMixedSpec`] pairs a frozen
///   [`crate::MixedEffectsFit`] with one complete predictor row in the original
///   order and units. Repeat the training names exactly, omitting the intercept
///   and derived contrasts. Supply a known sector and a nonblank issuer ID. A
///   training issuer must retain its sector. An unseen issuer receives the
///   sector prediction.
///
/// # Returns
///
/// Population and conditional means for this row in the training outcome
/// units. A known issuer has a finite `offset`, possibly zero. For a new
/// issuer the offset is absent and the conditional mean equals the population
/// prediction.
///
/// # Errors
///
/// Rejects unknown sectors, issuer reclassification, inconsistent fits and nonfinite predictors.
///
/// # References
///
/// - Bates, Mächler, Bolker and Walker (2015). [Fitting Linear Mixed-Effects
///   Models Using lme4](https://doi.org/10.18637/jss.v067.i01). Known issuers use
///   the fitted conditional random effect.
pub fn predict_mixed(spec: &PredictMixedSpec) -> Result<PredictMixedFit> {
    let f = &spec.fit;
    let d = sector_design(&f.sectors, &f.names, &f.interactions)?;
    let random = &f.random;
    if spec.issuer.trim().is_empty()
        || spec.names != f.names
        || f.coefficients.len() != dimension(f.sectors.len(), f.names.len(), f.interactions.len())
        || f.coefficients.iter().any(|v| !v.is_finite())
        || random.residual_variance <= 0.
        || !random.residual_variance.is_finite()
        || random.issuer_variance < 0.
        || !random.issuer_variance.is_finite()
        || random.effects.len() <= f.sectors.len()
        || !random.effects.is_sorted_by(|a, b| a.issuer < b.issuer)
        || random.effects.iter().any(|g| {
            let ratio = random.issuer_variance / random.residual_variance * g.count as f64;
            g.issuer.trim().is_empty()
                || g.count == 0
                || f.sectors.binary_search(&g.sector).is_err()
                || !g.offset.is_finite()
                || !(0.0..=1.0).contains(&g.weight)
                || !ratio.is_finite()
                || !consistent_weight(g.weight, ratio)
                || (g.weight == 0. && g.offset != 0.)
        })
    {
        return Err(invalid("invalid frozen mixed fit or prediction labels"));
    }
    let mut terms = d.terms(&f.names);
    terms.insert(0, "intercept".into());
    if f.terms != terms {
        return Err(invalid("inconsistent mixed coefficient labels"));
    }
    let mut row = vec![1.];
    d.encode(&spec.sector, &spec.x, &mut row)?;
    let population = scaled_dot(&row, &f.coefficients)?;
    let offset = random.offset(&spec.issuer, &spec.sector)?;
    Ok(PredictMixedFit {
        population,
        offset,
        mean: neumaier_sum([population, offset.unwrap_or(0.)])?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::regression::{mixed_effects_example, predict_mixed_example};

    #[test]
    fn balanced_and_population_means() -> Result<()> {
        let spec = mixed_effects_example();
        let fit = mixed_effects(&spec)?;
        assert!((fit.coefficients[0] - 4.).abs() < 1e-10);
        assert!((fit.random.issuer_variance - 7.).abs() < 1e-5);
        assert!((fit.random.residual_variance - 2.).abs() < 1e-5);
        let mut ask = PredictMixedSpec {
            fit,
            ..predict_mixed_example()?
        };
        let estimate = predict_mixed(&ask)?;
        assert!((estimate.mean - 2.25).abs() < 1e-6);
        ask.issuer = "new".into();
        let cold = predict_mixed(&ask)?;
        assert_eq!(cold.offset, None);
        assert!((cold.mean - 4.).abs() < 1e-10);
        ask.sector = "unknown".into();
        assert!(predict_mixed(&ask).is_err());
        Ok(())
    }

    #[test]
    fn identifies_competing_minima_in_an_unbalanced_panel() -> Result<()> {
        let mut rows = Vec::new();
        for (i, mean) in [2.13, -2.13, 2.13, -2.13, -0.16, 0., 0.16]
            .into_iter()
            .enumerate()
        {
            let count = if i < 4 { 1 } else { 60 };
            for t in 0..count {
                let noise = if count == 1 {
                    0.
                } else {
                    (59_f64 / 60.).sqrt() * if t % 2 == 0 { 1. } else { -1. }
                };
                rows.push(MixedObservation {
                    issuer: i.to_string(),
                    sector: "Food".into(),
                    x: vec![],
                    y: mean + noise,
                });
            }
        }
        let mut spec = MixedEffectsSpec {
            names: vec![],
            interactions: vec![],
            rows,
        };
        for _ in 0..2 {
            let r = mixed_effects(&spec)?.random;
            // tests/reference/hierarchical.R, objective(small$minimum, TRUE)
            // with the two minima optimized separately on the dense REML profile.
            assert!((r.residual_variance - 1.0751012317296895).abs() < 1e-7);
            assert!((r.issuer_variance - 0.01256730417381962).abs() < 1e-7);
            assert!((r.effects[0].offset - 0.0246107679).abs() < 2e-7);
            assert_eq!(r.competitors.len(), 1);
            let alt = &r.competitors[0];
            assert_eq!(alt.issuer, "0");
            assert!((alt.variance_ratio - 1.32930314).abs() < 2e-6);
            assert!((alt.criterion_gap - 0.15844068283).abs() < 1e-9);
            assert!((alt.offset - 1.21556342).abs() < 1e-6);
            spec.rows.reverse();
        }
        Ok(())
    }

    #[test]
    fn published_fit_round_trips_but_forged_terms_and_weights_do_not() -> Result<()> {
        let mut request = predict_mixed_example()?;
        let example = finstack_quant_core::schema::example(&request.fit)?;
        let json = serde_json::to_string(&example[0]).unwrap();
        request.fit = serde_json::from_str(&json).unwrap();
        assert!((predict_mixed(&request)?.mean - 2.25).abs() < 1e-8);
        request.issuer = "new".into();
        assert!(predict_mixed(&request)?.offset.is_none());
        // Additional case where the rounded variance and weight fields
        // disagree beyond binary64 precision.
        assert!(consistent_weight(0.875000000991, 7.000000063445));
        for defect in 0..4 {
            let mut invalid = request.clone();
            match defect {
                0 => invalid.fit.random.effects[0].count += 1,
                1 => invalid.fit.random.effects[0].weight += 1e-6,
                2 => invalid.fit.terms[0] = "wrong".into(),
                _ => invalid.sector = "unknown".into(),
            }
            assert!(predict_mixed(&invalid).is_err());
        }
        Ok(())
    }

    #[test]
    fn rejects_flat_and_runaway_variance_profiles() {
        let mut spec = mixed_effects_example();
        // Fitting a separate fixed indicator for each issuer removes every
        // between-issuer contrast. There is no information on issuer variance.
        spec.names = vec!["indicator".into()];
        for row in &mut spec.rows {
            row.x = vec![f64::from(row.issuer == "B")];
        }
        assert!(mixed_effects(&spec).is_err());
        let mut spec = mixed_effects_example();
        // Exact agreement within each issuer drives the variance ratio to infinity.
        for row in &mut spec.rows {
            row.y = f64::from(row.issuer == "B");
        }
        assert!(mixed_effects(&spec).is_err());
    }

    #[test]
    fn unbalanced_reference_includes_a_singleton() -> Result<()> {
        // nlme 3.1-169, tests/reference/hierarchical.R. Variance-component
        // optimizers differ at the eighth decimal place of the profile optimum.
        let rows = "AAABBCCCCDDDE"
            .chars()
            .zip([0., 1., 3., 2., 4., 1., 0., 1., 3., 3., 1., 4., 1.])
            .zip([
                10., 11., 17., 17., 21., 25., 24., 26., 30., 24., 20., 28., 23.,
            ])
            .map(|((name, x), y)| MixedObservation {
                issuer: name.to_string(),
                sector: if name <= 'B' { "Food" } else { "Retail" }.into(),
                x: vec![x],
                y,
            })
            .collect();
        let fit = mixed_effects(&MixedEffectsSpec {
            names: vec!["x".into()],
            interactions: vec![],
            rows,
        })?;
        for (&value, expected) in fit
            .coefficients
            .iter()
            .zip([10.85091258, 2.29532055, 9.80993170])
        {
            assert!((value - expected).abs() < 2e-6);
        }
        let reclassified = PredictMixedSpec {
            fit: fit.clone(),
            names: vec!["x".into()],
            issuer: "A".into(),
            sector: "Retail".into(),
            x: vec![1.],
        };
        assert!(predict_mixed(&reclassified).is_err());
        let r = fit.random;
        assert!((r.residual_variance - 0.55444875).abs() < 2e-6);
        assert!((r.issuer_variance - 6.04838823).abs() < 1e-5);
        for (g, expected) in
            r.effects
                .iter()
                .zip([-1.20776840, 1.20776840, 2.65906665, -2.69922092, 0.04015428])
        {
            assert!((g.offset - expected).abs() < 2e-6);
        }
        assert!(r.effects[4].weight < r.effects[2].weight);
        Ok(())
    }

    #[test]
    fn pooled_boundary_and_invalid_designs() -> Result<()> {
        let mut spec = mixed_effects_example();
        spec.rows[2].y = 1.;
        spec.rows[3].y = 3.;
        let fit = mixed_effects(&spec)?;
        assert_eq!(fit.random.issuer_variance, 0.);
        spec.rows[1].sector = "Another".into();
        assert!(mixed_effects(&spec).is_err());
        spec.rows.truncate(1);
        assert!(mixed_effects(&spec).is_err());
        Ok(())
    }

    #[test]
    fn juniper_mixed_and_asymmetric_replay() -> Result<()> {
        #[derive(Deserialize)]
        struct Decision {
            origin: i32,
            period_end: i32,
            cutoff: i32,
            decision: i32,
        }
        #[derive(Deserialize)]
        struct Panel {
            history: Vec<(i32, Vec<f64>)>,
            fcf: Vec<(i32, f64)>,
        }
        #[derive(Deserialize)]
        struct Dynamics {
            names: Vec<String>,
            orders: Vec<crate::ArdlOrder>,
            seasonal: bool,
        }
        #[derive(Deserialize)]
        struct Target {
            name: String,
            dynamics: Dynamics,
            interactions: Vec<String>,
        }
        #[derive(Deserialize)]
        struct Bridge {
            monthly: Vec<crate::MonthlyRelease>,
            rules: Vec<crate::BridgeRule>,
            min_history: usize,
            min_errors: usize,
        }
        #[derive(Deserialize)]
        struct Fixture {
            calendar: Vec<crate::FiscalPeriod>,
            decisions: Vec<Decision>,
            releases: Vec<crate::Release>,
            targets: Vec<Target>,
            nowcast: Bridge,
            scenarios: Vec<crate::Scenario>,
            max_lags: usize,
        }

        let mut fixture: Fixture =
            serde_json::from_str(include_str!("../examples/quarterly_borrower.json")).unwrap();
        let day = fixture
            .decisions
            .iter()
            .find(|d| d.decision == 20361)
            .unwrap();
        let target = fixture.targets.iter().find(|t| t.name == "fcf").unwrap();

        let replay = |releases: &[crate::Release]| -> Result<(
            MixedEffectsFit,
            PredictMixedFit,
            PredictMixedFit,
            crate::NardlFit,
        )> {
            // Independent September panel, inclusive cutoff day 20360.
            // Eleven active non-holdout issuers, 8040 through 8101.
            let panel: Panel =
                serde_json::from_str(include_str!("../tests/data/quarterly_borrower_inputs.json"))
                    .unwrap();
            let rows: Vec<MixedObservation> =
                serde_json::from_str(include_str!("../tests/data/quarterly_mixed_panel.json"))
                    .unwrap();
            assert_eq!(rows.len(), 682);
            let bridge = crate::nowcast(&crate::NowcastSpec {
                entity: "macro".into(),
                targets: target.dynamics.names.clone(),
                releases: releases.to_vec(),
                factor: None,
                monthly: fixture.nowcast.monthly.clone(),
                rules: fixture.nowcast.rules.clone(),
                calendar: fixture.calendar.clone(),
                first: 8102,
                last: day.origin,
                period_end: day.period_end,
                cutoff: day.cutoff,
                previous_cutoff: None,
                window: None,
                min_history: fixture.nowcast.min_history,
                min_errors: fixture.nowcast.min_errors,
            })?;
            let paths = crate::conditional_var(&crate::ConditionalVarSpec {
                names: target.dynamics.names.clone(),
                history: panel.history.clone(),
                initial: Some(crate::InitialMoments {
                    mean: bridge.means.iter().map(|v| v.unwrap()).collect(),
                    covariance: bridge.covariance.unwrap(),
                }),
                current: day.origin,
                end: 8103,
                max_lags: fixture.max_lags,
                scenarios: fixture.scenarios.clone(),
            })?;

            let fit = mixed_effects(&MixedEffectsSpec {
                names: target.dynamics.names.clone(),
                interactions: target.interactions.clone(),
                rows,
            })?;
            let base = &paths.paths[0];
            assert_eq!(base.first, 8102);
            assert!((base.mean[3] + 3.558009695039423e-5).abs() < 1e-11);
            let pred = predict_mixed(&PredictMixedSpec {
                fit: fit.clone(),
                names: target.dynamics.names.clone(),
                issuer: "Juniper Packaging".into(),
                sector: "Packaging".into(),
                x: base.mean[3..6].to_vec(),
            })?;
            let spruce = predict_mixed(&PredictMixedSpec {
                fit: fit.clone(),
                names: target.dynamics.names.clone(),
                issuer: "Spruce".into(),
                sector: "Packaging".into(),
                x: base.mean[3..6].to_vec(),
            })?;

            let (periods, macro_x) = panel.history.into_iter().unzip();
            let fcf_y = panel.fcf.into_iter().map(|(_, v)| Some(v)).collect();
            let nardl_fit = crate::nardl(&crate::NardlSpec {
                periods,
                y: fcf_y,
                x: macro_x,
                dynamics: crate::ArdlSpec {
                    names: target.dynamics.names.clone(),
                    orders: target.dynamics.orders.clone(),
                    seasonal: target.dynamics.seasonal,
                    start: None,
                },
                horizon: 1,
            })?;
            Ok((fit, pred, spruce, nardl_fit))
        };

        let (fit, pred, spruce, nardl_fit) = replay(&fixture.releases)?;
        assert!(!fit.random.effects.iter().any(|r| r.issuer == "Spruce"));
        assert!(spruce.offset.is_none());
        let juniper = fit
            .random
            .effects
            .iter()
            .find(|r| r.issuer == "Juniper Packaging")
            .unwrap();
        // R nlme::lme REML, FCF ~ output*sector + cost + rate with
        // random issuer intercepts. One dollar in forecasts and 1 ppm
        // on USD squared components allow for optimizer termination.
        assert!((fit.random.residual_variance - 27435814952893.28).abs() < 27_435_815.);
        assert!((fit.random.issuer_variance - 15399246425712.55).abs() < 15_399_247.);
        assert!((juniper.offset + 1588590.248793006).abs() < 1.);
        assert!((pred.population - 8088599.105072201).abs() < 1.);
        assert!((pred.mean - 6500008.856279194).abs() < 1.);
        assert!((spruce.mean - 8088599.105072201).abs() < 1.);
        // Independent 60-digit Python Decimal OLS NARDL(1,0) reference on
        // quarterly_borrower_inputs.json (61 common rows, seasonal=true, horizon=1);
        // 1 USD forecast tolerance covers float64 vs exact QR roundoff on ~1e8 responses.
        let expected_nardl = [
            (
                "output",
                [157_694_323.098_904_16, 156_956_037.313_428_04],
                [-114_581_268.122_493_91, -114_044_826.988_315_57],
                156_959_477.677_787_84,
                -114_047_326.769_559_44,
            ),
            (
                "cost",
                [-91_808_734.380_616_9, -91_378_908.612_359_87],
                [135_911_542.621_096, 135_275_238.421_759_96],
                -91_380_911.572_843_63,
                135_278_203.558_475_94,
            ),
            (
                "rate",
                [-253_503_473.543_759_64, -252_316_633.032_267_1],
                [11_248_154.009_383_04, 11_195_492.936_652_064],
                -252_322_163.632_851_36,
                11_195_738.333_869_966,
            ),
        ];
        assert_eq!(nardl_fit.responses.len(), expected_nardl.len());
        for (response, (name, inc, dec, lr_inc, lr_dec)) in
            nardl_fit.responses.iter().zip(expected_nardl)
        {
            assert_eq!(response.name, name);
            for (&got, want) in response.increase.iter().zip(inc) {
                assert!((got - want).abs() < 1., "{name} inc: {got} vs {want}");
            }
            for (&got, want) in response.decrease.iter().zip(dec) {
                assert!((got - want).abs() < 1., "{name} dec: {got} vs {want}");
            }
            assert!(
                (response.long_run_increase.unwrap() - lr_inc).abs() < 1.,
                "{name} lr_inc"
            );
            assert!(
                (response.long_run_decrease.unwrap() - lr_dec).abs() < 1.,
                "{name} lr_dec"
            );
        }

        for row in &mut fixture.releases {
            if row.available > day.cutoff {
                row.value = -999_999.;
            }
        }
        assert_eq!((fit, pred, spruce, nardl_fit), replay(&fixture.releases)?);
        Ok(())
    }
}
