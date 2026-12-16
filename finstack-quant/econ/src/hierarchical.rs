//! Sector fixed effects and one Gaussian random intercept per issuer.
//! Profile restricted likelihood as in Bates et al. (2015), JSS 67(1),
//! doi:10.18637/jss.v067.i01. Within-issuer contrasts are independent
//! of the variance ratio, so their thin QR factor can be reused.

use crate::{check_names, check_workspace};
use finstack_quant_core::{
    Error, Result,
    math::{solver::BrentSolver, summation::neumaier_sum},
};
use nalgebra::DMatrix;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// One released observation of an issuer in a frozen sector classification.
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
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MixedEffectsSpec {
    /// Distinct predictor labels. Empty fits sector means with issuer offsets.
    pub names: Vec<String>,
    /// Predictors given separate slopes per sector. Omit for common slopes.
    #[serde(default)]
    pub interactions: Vec<String>,
    /// Complete observations, with one frozen sector classification per issuer.
    pub rows: Vec<MixedObservation>,
}

/// Partial pooling of one issuer's deviation from the fitted population.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IssuerEffect {
    /// Training issuer identifier.
    pub issuer: String,
    /// Sector used when estimating the effect.
    pub sector: String,
    /// Number of retained issuer observations.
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
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MixedEffectsFit {
    /// Input predictor labels in training order.
    pub names: Vec<String>,
    /// Predictors with sector-specific slopes.
    pub interactions: Vec<String>,
    /// Ordered training sectors. The first is the reference level.
    pub sectors: Vec<String>,
    /// Intercept, slopes and sector contrasts in coefficient order.
    pub terms: Vec<String>,
    /// Fixed effects in original units.
    pub coefficients: Vec<f64>,
    /// Variance components and issuer-level shrinkage estimates.
    pub random: RandomIntercepts,
}

/// Conditional estimate for an existing issuer or population mean for a new issuer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PredictMixedSpec {
    /// Frozen fit, estimated before the prediction date.
    pub fit: MixedEffectsFit,
    /// Predictor names matching the training order.
    pub names: Vec<String>,
    /// Stable borrower ID. Unseen borrowers receive zero offset.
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
    /// Conditional mean in the training outcome units.
    pub mean: f64,
}

#[derive(Debug)]
struct Design {
    width: usize,
    sectors: Vec<String>,
    interactions: Vec<usize>,
    within: bool,
}

impl Design {
    fn new(
        sectors: Vec<String>,
        drivers: &[String],
        interactions: &[String],
        within: bool,
    ) -> Result<Self> {
        if (within || sectors.len() < 2) && !interactions.is_empty() {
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
            within,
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
        if !self.within {
            for j in 1..self.sectors.len() {
                let active = index == j;
                out.push(f64::from(active));
                out.extend(
                    self.interactions
                        .iter()
                        .map(|&k| if active { x[k] } else { 0.0 }),
                );
            }
        }
        Ok(())
    }
}

fn invalid(msg: &str) -> Error {
    Error::Validation(msg.into())
}

fn design(sectors: &[String], names: &[String], interactions: &[String]) -> Result<Design> {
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
    Design::new(sectors.to_vec(), names, interactions, false)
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
        let mut log_det = 0.;
        for (i, &n) in self.counts.iter().enumerate() {
            let eigenvalue = 1. + n as f64 * ratio;
            log_det += libm::log(eigenvalue);
            stack.row_mut(width + i).copy_from(&self.means.row(i));
            stack
                .row_mut(width + i)
                .scale_mut((n as f64 / eigenvalue).sqrt());
        }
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
        let fixed_det = neumaier_sum((0..p).map(|j| libm::log(r[(j, j)].abs())))?;
        let criterion = log_det + 2. * (fixed_det + self.df as f64 * libm::log(r[(p, p)].abs()));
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
            let h = z.column(i).rows(0, p).norm_squared() + self.df as f64 * z[(p, i)].powi(2);
            w * (1. - w * h)
        }))
    }

    fn minima(&self) -> Result<Vec<(f64, f64)>> {
        // The weight of an n-row issuer changes fastest near ratio 1/n
        // on a log scale. Keep these knots even for very large issuers.
        let mut grid: Vec<_> = (0..=32).map(|j| libm::expm1(f64::from(j))).collect();
        for n in self.counts.iter().copied().collect::<BTreeSet<_>>() {
            grid.extend([0.25, 0.5, 1., 2., 4.].map(|a| a / n as f64));
        }
        grid.sort_by(f64::total_cmp);
        grid.dedup();
        let width = self.within.ncols();
        let work = width
            .saturating_mul(width)
            .saturating_mul(width + self.counts.len());
        let mut budget = 1_000_000_000 / work;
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
                    return Err(invalid("issuer effect overflow"));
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
/// * `spec` - Complete issuer observations, fixed sector membership and exogenous
///   predictors. Assume independent Gaussian issuer intercepts and independent,
///   homoskedastic Gaussian row errors. Report variances in squared outcome units.
///
/// # Errors
///
/// Rejects inconsistent dimensions, missing labels, singular designs and samples
/// without separately estimable between-issuer and idiosyncratic variances.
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
    if n.saturating_mul(width).saturating_mul(width) > 1_000_000_000 {
        return Err(invalid("mixed design exceeds the work budget"));
    }
    let sectors: Vec<_> = levels.into_iter().map(str::to_owned).collect();
    let model = design(&sectors, &spec.names, &spec.interactions)?;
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
    let residual_variance = residual_sd.powi(2);
    let issuer_variance = ratio * residual_variance;
    if !issuer_variance.is_finite()
        || !residual_variance.is_finite()
        || residual_variance <= 0.
        || coefficients.iter().any(|b| !b.is_finite())
    {
        return Err(invalid(
            "mixed estimates not representable in original units",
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
    pub(crate) fn offset(&self, issuer: &str, sector: &str) -> Result<Option<f64>> {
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
/// * `spec` - Frozen mixed fit, one issuer and represented sector, and one complete
///   predictor row with the original ordering, units and names.
///
/// # Errors
///
/// Rejects unknown sectors, issuer reclassification, inconsistent fits and nonfinite predictors.
pub fn predict_mixed(spec: &PredictMixedSpec) -> Result<PredictMixedFit> {
    let f = &spec.fit;
    let d = design(&f.sectors, &f.names, &f.interactions)?;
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
    let population = neumaier_sum(row.iter().zip(&f.coefficients).map(|(x, b)| x * b))?;
    let offset = random.offset(&spec.issuer, &spec.sector)?;
    Ok(PredictMixedFit {
        population,
        offset,
        mean: neumaier_sum([population, offset.unwrap_or(0.)])?,
    })
}

pub(crate) fn mixed_effects_example() -> MixedEffectsSpec {
    MixedEffectsSpec {
        names: vec![],
        interactions: vec![],
        rows: [("A", 1.), ("A", 3.), ("B", 5.), ("B", 7.)]
            .into_iter()
            .map(|(issuer, y)| MixedObservation {
                issuer: issuer.into(),
                sector: "Food".into(),
                x: vec![],
                y,
            })
            .collect(),
    }
}

pub(crate) fn predict_mixed_example() -> Result<PredictMixedSpec> {
    Ok(PredictMixedSpec {
        fit: mixed_effects(&mixed_effects_example())?,
        names: vec![],
        issuer: "A".into(),
        sector: "Food".into(),
        x: vec![],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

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
            let ratio = r.issuer_variance / r.residual_variance;
            let logdet = neumaier_sum(
                r.effects
                    .iter()
                    .map(|e| libm::log1p(e.count as f64 * ratio)),
            )?;
            let fixed = neumaier_sum(
                r.effects
                    .iter()
                    .map(|e| e.count as f64 / (1. + e.count as f64 * ratio)),
            )?;
            let objective =
                logdet + libm::log(fixed) + 183. * libm::log(183. * r.residual_variance);
            // Dense R likelihood and two separate optimizations in golden/hierarchical.R.
            assert!((objective - 972.9268739826791).abs() < 1e-9);
            assert!((ratio - 0.01168941473).abs() < 1e-7);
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
        assert!(consistent_weight(
            0.875000000991,
            2. * 7.00000004493 / 1.99999999471
        ));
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
        // nlme 3.1-169, tests/golden/hierarchical.R. Variance-component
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
        struct Membership {
            entity: String,
            available: i32,
            sector: String,
            active: bool,
            holdout: bool,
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
            membership: Vec<Membership>,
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
            let mut selected = BTreeMap::<(&str, &str, i32), &crate::Release>::new();
            for r in releases
                .iter()
                .filter(|r| r.available <= day.cutoff && r.period <= day.origin)
            {
                let key = (r.entity.as_str(), r.name.as_str(), r.period);
                if selected
                    .get(&key)
                    .is_none_or(|prev| r.available > prev.available)
                {
                    selected.insert(key, r);
                }
            }
            let mut members = BTreeMap::<&str, &Membership>::new();
            for m in fixture
                .membership
                .iter()
                .filter(|m| m.available <= day.cutoff)
            {
                if members
                    .get(m.entity.as_str())
                    .is_none_or(|prev| m.available > prev.available)
                {
                    members.insert(m.entity.as_str(), m);
                }
            }
            members.retain(|_, m| m.active);
            let mut macro_rows = BTreeMap::<i32, Vec<f64>>::new();
            let first = selected
                .values()
                .map(|r| r.period)
                .min()
                .unwrap_or(day.origin);
            for p in first..=day.origin {
                if let Some(row) = target
                    .dynamics
                    .names
                    .iter()
                    .map(|name| selected.get(&("macro", name.as_str(), p)).map(|r| r.value))
                    .collect::<Option<Vec<_>>>()
                {
                    macro_rows.insert(p, row);
                }
            }
            let last_macro = *macro_rows.last_key_value().unwrap().0;
            let bridge = crate::nowcast(&crate::NowcastSpec {
                entity: "macro".into(),
                targets: target.dynamics.names.clone(),
                releases: releases.to_vec(),
                factor: None,
                monthly: fixture.nowcast.monthly.clone(),
                rules: fixture.nowcast.rules.clone(),
                calendar: fixture.calendar.clone(),
                first: last_macro + 1,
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
                history: macro_rows.iter().map(|(&p, v)| (p, v.clone())).collect(),
                initial: Some(crate::InitialMoments {
                    mean: bridge.means.iter().map(|v| v.unwrap()).collect(),
                    covariance: bridge.covariance.unwrap(),
                }),
                current: day.origin,
                end: day.origin + 1,
                max_lags: fixture.max_lags,
                scenarios: fixture.scenarios.clone(),
            })?;

            let mut rows = Vec::new();
            for (&entity, member) in members.iter().filter(|(_, m)| !m.holdout) {
                for ((_, _, p), record) in selected.range(
                    (entity, target.name.as_str(), first)
                        ..(entity, target.name.as_str(), day.origin),
                ) {
                    if let Some(x) = macro_rows.get(p) {
                        rows.push(MixedObservation {
                            issuer: entity.into(),
                            sector: member.sector.clone(),
                            x: x.clone(),
                            y: record.value,
                        });
                    }
                }
            }
            let fit = mixed_effects(&MixedEffectsSpec {
                names: target.dynamics.names.clone(),
                interactions: target.interactions.clone(),
                rows,
            })?;
            let base = &paths.paths[0];
            let i = (8103 - base.first) as usize * base.names.len();
            let pred = predict_mixed(&PredictMixedSpec {
                fit: fit.clone(),
                names: target.dynamics.names.clone(),
                issuer: "Juniper Packaging".into(),
                sector: "Packaging".into(),
                x: base.mean[i..i + 3].to_vec(),
            })?;
            let spruce = predict_mixed(&PredictMixedSpec {
                fit: fit.clone(),
                names: target.dynamics.names.clone(),
                issuer: "Spruce".into(),
                sector: "Packaging".into(),
                x: base.mean[i..i + 3].to_vec(),
            })?;

            let (periods, macro_x): (Vec<_>, Vec<_>) =
                macro_rows.iter().map(|(&p, v)| (p, v.clone())).unzip();
            let fcf_y: Vec<_> = periods
                .iter()
                .map(|p| {
                    selected
                        .get(&("Juniper Packaging", "fcf", *p))
                        .map(|r| r.value)
                })
                .collect();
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
        assert!((pred.mean - pred.population - juniper.offset).abs() < 1e-7);
        assert!(
            nardl_fit
                .responses
                .iter()
                .flat_map(|r| r.increase.iter().chain(&r.decrease))
                .all(|v| v.is_finite())
        );

        for row in &mut fixture.releases {
            if row.available > day.cutoff {
                row.value *= -3.;
            }
        }
        assert_eq!((fit, pred, spruce, nardl_fit), replay(&fixture.releases)?);
        Ok(())
    }
}
