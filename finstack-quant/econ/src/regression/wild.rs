//! One-way wild cluster bootstrap with CR1 studentization.

use super::{bootstrap::groups, linear::fit_without_diagnostics};
use crate::{
    Covariance, LinearSpec, check_finite, check_level, check_work, check_workspace,
    map_core_numeric,
};
use finstack_quant_core::{
    Error, Result,
    math::{random::Pcg64Rng, stats::LeastSquares},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Cluster multiplier schedule for the wild bootstrap.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum WildWeights {
    /// Enumerate all 2^G Rademacher vectors. Supply an empty draw list.
    Exact,
    /// Equal probability sign draws, coded −1 or 1.
    Rademacher,
    /// Equiprobable six-point draws. Codes ±1, ±2 and ±3 give ±√(1/2), ±1 and ±√(3/2).
    Webb,
}

/// A coefficient test or discrete confidence set for one-way clustered OLS.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WildClusterSpec {
    /// Distinct slope names in predictor order, excluding the optional constant.
    pub names: Vec<String>,
    /// Add a leading constant named `intercept`.
    pub intercept: bool,
    /// Signed group identifier per row, with at least two distinct groups.
    pub clusters: Vec<i32>,
    /// Exact coefficient name to test, including the constant if fitted.
    pub term: String,
    /// Nonempty strictly increasing candidate values in coefficient units.
    pub nulls: Vec<f64>,
    /// Confidence level strictly between zero and one.
    pub level: f64,
    /// Impose each null in the residual fit (WCR), or reuse OLS residuals (WCU).
    pub restricted: bool,
    /// Enumerate signs, replay supplied codes or sample multipliers with replacement.
    pub weights: WildWeights,
    /// At least two draws for fixed schedules, one code per ascending cluster ID.
    /// Leave empty for exact or seeded schedules. Reuse the schedule across all nulls.
    #[serde(default)]
    pub draws: Vec<Vec<i8>>,
    /// Unsigned PCG64 seed for simulated Rademacher or Webb draws. Supply only with replications.
    #[serde(default)]
    pub seed: Option<u32>,
    /// Number of simulated draws, at least two. Omit for exact or fixed schedules.
    #[serde(default)]
    pub replications: Option<usize>,
}

/// Two-sided studentized wild cluster tests in candidate order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WildClusterTest {
    /// Tested coefficient label.
    pub term: String,
    /// Unrestricted OLS coefficient.
    pub estimate: f64,
    /// One-way CR1 standard error in coefficient units.
    pub std_error: f64,
    /// Number of independent groups.
    pub cluster_count: usize,
    /// Number of equally weighted draws per candidate.
    pub replications: usize,
    /// PCG64 seed for simulated schedules, absent for enumeration or fixed codes.
    pub seed: Option<u32>,
    /// Multiplier law and enumeration policy.
    pub weights: WildWeights,
    /// Whether each pilot imposed the candidate restriction.
    pub restricted: bool,
    /// Requested coverage fraction.
    pub level: f64,
    /// Tested values in coefficient units.
    pub nulls: Vec<f64>,
    /// Observed signed t statistics.
    pub statistics: Vec<f64>,
    /// Counts of absolute bootstrap statistics at least as extreme, including ties.
    pub exceedances: Vec<usize>,
    /// Empirical two-sided tail fractions without a pseudocount.
    pub p_values: Vec<f64>,
    /// Grid membership where the p-value exceeds one minus the level. No interpolation.
    pub accepted: Vec<bool>,
    /// Inference limitations from the original clustered regression.
    pub warnings: Vec<String>,
}

impl WildClusterSpec {
    fn replications(&self, count: usize) -> Result<usize> {
        if self.seed.is_some() || self.replications.is_some() {
            if let Some(n) = self.replications
                && self.seed.is_some()
                && n >= 2
                && self.draws.is_empty()
                && self.weights != WildWeights::Exact
            {
                return Ok(n);
            }
            return Err(Error::Validation(
                "simulated multipliers require a seed, at least two replications, \
                 empty draws and Rademacher or Webb weights"
                    .into(),
            ));
        }
        if self.weights == WildWeights::Exact {
            if !self.draws.is_empty() || count >= usize::BITS as usize {
                return Err(Error::Validation(
                    "exact signs need empty draws and a representable draw count".into(),
                ));
            }
            return Ok(1 << count);
        }
        let limit = if self.weights == WildWeights::Webb {
            3
        } else {
            1
        };
        if self.draws.len() < 2
            || self.draws.iter().any(|row| {
                row.len() != count
                    || row
                        .iter()
                        .any(|code| !(1..=limit).contains(&code.unsigned_abs()))
            })
        {
            return Err(Error::Validation(
                "supply at least two draws with one valid multiplier code per cluster".into(),
            ));
        }
        Ok(self.draws.len())
    }

    fn multiplier(&self, draw: usize, group: usize, rng: &mut Option<Pcg64Rng>) -> f64 {
        let codes: &[i8] = match self.weights {
            WildWeights::Exact => {
                return if draw & (1 << group) == 0 { -1. } else { 1. };
            }
            WildWeights::Rademacher => &[-1, 1],
            WildWeights::Webb => &[-3, -2, -1, 1, 2, 3],
        };
        let code = f64::from(match rng {
            Some(stream) => codes[Pcg64Rng::index_sampler(codes.len()).sample(stream)],
            None => self.draws[draw][group],
        });
        if self.weights == WildWeights::Webb {
            code.signum() * (code.abs() / 2.).sqrt()
        } else {
            code
        }
    }
}

// Partial out the nuisance columns once. Restricted residuals equal the
// unrestricted residuals plus (estimate - null) times the residualized term.
fn partial_term(x: &[f64], n: usize, model: &LinearSpec, j: usize) -> Result<Vec<f64>> {
    let width = model.names.len();
    let mut column = vec![1.; n];
    let Some(slope) = j.checked_sub(usize::from(model.intercept)) else {
        if width == 0 {
            return Ok(column);
        }
        return LeastSquares::fit(x, width, &column, false, None)
            .map(|fit| fit.residuals().to_vec())
            .map_err(|e| map_core_numeric("partial constant", e));
    };
    let mut others = Vec::with_capacity(n * (width - 1));
    for (value, row) in column.iter_mut().zip(x.chunks_exact(width)) {
        *value = row[slope];
        others.extend_from_slice(&row[..slope]);
        others.extend_from_slice(&row[slope + 1..]);
    }
    if width == 1 && !model.intercept {
        return Ok(column);
    }
    LeastSquares::fit(&others, width - 1, &column, model.intercept, None)
        .map(|fit| fit.residuals().to_vec())
        .map_err(|e| map_core_numeric("partial slope", e))
}

/// Invert one-way wild cluster t tests on a supplied grid of OLS coefficient values.
///
/// Both observed and simulated statistics use CR1. Each absolute tail includes
/// ties within 64 machine epsilons at the observed scale (at least one).
/// With few clusters the support can be coarse. A fixed schedule is only as
/// representative as the supplied draws. Seeded simulations draw one independent
/// multiplier per cluster in ascending ID order from PCG64 stream zero.
/// Every null uses the same schedule. No failed replication is discarded.
///
/// # Arguments
///
/// * `x` - Finite row-major predictors in slope order, excluding the constant.
/// * `y` - Finite unweighted outcomes aligned with predictors and cluster codes.
/// * `spec` - Design, tested coefficient, candidate values, pilot and draw schedule.
///
/// # Errors
///
/// Rejects invalid shapes, draws or settings, rank loss, unresolved standard
/// errors, nonfinite statistics and requests exceeding work or storage limits.
pub fn wild_cluster(x: &[f64], y: &[f64], spec: &WildClusterSpec) -> Result<WildClusterTest> {
    check_level(spec.level)?;
    check_finite(&spec.nulls)?;
    if spec.nulls.is_empty() || spec.nulls.windows(2).any(|pair| pair[0] >= pair[1]) {
        return Err(Error::Validation(
            "nulls must be nonempty and strictly increasing".into(),
        ));
    }
    let n = y.len();
    let k = spec.names.len().saturating_add(usize::from(spec.intercept));
    let m = spec.nulls.len();
    check_workspace(
        n.saturating_mul(k.saturating_mul(12).saturating_add(48))
            .saturating_add(m.saturating_mul(5)),
    )?;
    let blocks = groups(&spec.clusters, n)?;
    let replications = spec.replications(blocks.len())?;
    check_work(
        replications
            .saturating_mul(m)
            .saturating_mul(n)
            .saturating_mul(k.max(1).saturating_pow(2)),
        "wild cluster bootstrap",
    )?;
    let model = LinearSpec {
        names: spec.names.clone(),
        intercept: spec.intercept,
        clusters: Some(spec.clusters.clone()),
        covariance: Covariance::Cr1,
        level: spec.level,
        weights: None,
        periods: None,
        other_clusters: None,
    };
    let fit = fit_without_diagnostics(x, y, &model)?;
    let j = fit
        .names
        .iter()
        .position(|name| name == &spec.term)
        .ok_or_else(|| Error::Validation("unknown wild cluster coefficient".into()))?;
    if fit.statistics[j].is_none() {
        return Err(Error::Validation(
            "wild cluster test requires a resolved CR1 standard error".into(),
        ));
    }
    let estimate = fit.coefficients[j];
    let std_error = fit.std_errors[j];
    let statistics: Vec<_> = spec
        .nulls
        .iter()
        .map(|b| (estimate - b) / std_error)
        .collect();
    check_finite(&statistics)?;
    let mut exceedances = vec![0; m];
    let mut response = vec![0.; n];
    let mut sample = |residuals: &[f64], targets: &[f64], counts: &mut [usize]| -> Result<()> {
        // Rewind the stream at each restricted null to reuse the same draws
        // without allocating a replications-by-clusters matrix.
        let mut rng = spec.seed.map(|seed| Pcg64Rng::new(u64::from(seed), 0));
        for draw in 0..replications {
            for (g, rows) in blocks.iter().enumerate() {
                let weight = spec.multiplier(draw, g, &mut rng);
                for &i in rows {
                    response[i] = weight * residuals[i];
                }
            }
            // Regressing only the weighted errors subtracts the generating
            // coefficient analytically and avoids cancellation for large levels.
            let simulated = fit_without_diagnostics(x, &response, &model)
                .map_err(|e| Error::Computation(format!("wild cluster draw {draw}: {e}")))?;
            let t = simulated.statistics[j].ok_or_else(|| {
                Error::Computation(format!(
                    "undefined CR1 statistic in wild cluster draw {draw}"
                ))
            })?;
            for (target, count) in targets.iter().zip(counts.iter_mut()) {
                let tolerance = 64. * f64::EPSILON * target.abs().max(1.);
                *count += usize::from(t.abs() >= target.abs() - tolerance);
            }
        }
        Ok(())
    };
    if spec.restricted {
        let partial = partial_term(x, n, &model, j)?;
        let mut residuals = vec![0.; n];
        for (i, null) in spec.nulls.iter().enumerate() {
            for ((value, term), error) in residuals.iter_mut().zip(&partial).zip(&fit.residuals) {
                *value = (estimate - null).mul_add(*term, *error);
            }
            sample(&residuals, &statistics[i..=i], &mut exceedances[i..=i])?;
        }
    } else {
        sample(&fit.residuals, &statistics, &mut exceedances)?;
    }
    let p_values: Vec<_> = exceedances
        .iter()
        .map(|&c| c as f64 / replications as f64)
        .collect();
    let accepted = p_values.iter().map(|&p| p > 1. - spec.level).collect();
    Ok(WildClusterTest {
        term: spec.term.clone(),
        estimate,
        std_error,
        cluster_count: blocks.len(),
        replications,
        seed: spec.seed,
        weights: spec.weights,
        restricted: spec.restricted,
        level: spec.level,
        nulls: spec.nulls.clone(),
        statistics,
        exceedances,
        p_values,
        accepted,
        warnings: fit.warnings,
    })
}
