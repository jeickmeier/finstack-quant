//! Exact search over a finite signed weight grid, with one common VAR projection.

use super::{BasketProjection, basket_spread, project_basket};
use crate::{check_finite, check_work, check_workspace, checks::map_core_numeric};
use finstack_quant_core::{
    Error, Result,
    math::{stats::CenterScale, summation::scaled_dot},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Inclusive linear exposure limits on the signed, unit-gross weights.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BasketExposure {
    /// Finite exposure per unit weight in security order, such as market betas.
    pub loadings: Vec<f64>,
    /// Lowest permitted weighted exposure in the loadings' units.
    pub lower: f64,
    /// Highest permitted weighted exposure in the same units.
    pub upper: f64,
}

/// Rebalancing budget in integer units of the current grid.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BasketTurnover {
    /// Signed previous holdings by security, including zeros for new positions.
    /// Holdings need not belong to the new grid.
    pub previous_units: Vec<i32>,
    /// Inclusive sum of absolute changes across all legs, counting both sides.
    pub max_units: u32,
}

/// Constraints for an exhaustive minimum-predictability search.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BasketSpec {
    /// Unique, nonempty security labels in matrix column order.
    pub names: Vec<String>,
    /// Distinct allowed signed integer holdings for each leg, including zero.
    /// Both positive and negative holdings must be available.
    pub grid: Vec<i32>,
    /// Required sum of absolute holdings. Divide each holding by this positive
    /// count to obtain a signed weight with unit gross exposure.
    pub gross_units: u32,
    /// Maximum absolute sum of signed holdings, from zero through gross_units.
    /// Zero enforces neutrality in the chosen weight convention.
    pub max_net_units: u32,
    /// Maximum number of nonzero positions, between two and the column count.
    pub max_legs: usize,
    /// Minimum population standard deviation of response spread levels,
    /// in spread units, nonnegative and unannualized.
    pub min_std: f64,
    /// Optional inclusive upper limit on the same dispersion.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_std: Option<f64>,
    /// Additional factor or leg bounds. Omission imposes no extra exposures.
    #[serde(default)]
    pub exposures: Vec<BasketExposure>,
    /// Optional two-sided turnover budget relative to a supplied portfolio.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turnover: Option<BasketTurnover>,
}

/// Best feasible signed portfolio on the supplied grid.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BasketFit {
    /// Security order for all holdings and weights.
    pub names: Vec<String>,
    /// Number of consecutive one-step regression responses.
    pub n_obs: usize,
    /// Signed integer holdings chosen from the grid.
    pub units: Vec<i32>,
    /// Signed unit-gross multipliers ready for basket_spread.
    pub weights: Vec<f64>,
    /// Number of nonzero legs selected.
    pub legs: usize,
    /// Signed sum of holdings in grid units.
    pub net_units: i64,
    /// Sum of absolute changes in units, present when turnover was constrained.
    pub turnover_units: Option<u32>,
    /// Weighted factor exposures in specification order.
    pub exposures: Vec<f64>,
    /// Population standard deviation of the response spread in level units.
    pub spread_std: f64,
    /// Fraction of response variance explained by all lagged legs.
    pub predictability: f64,
    /// Minimum continuous R² with all constraints removed, including the grid.
    pub lower_bound: f64,
    /// Number of feasible signed assignments, counting opposite directions separately.
    pub feasible: usize,
}

impl BasketSpec {
    fn validate(&self) -> Result<Vec<i32>> {
        let k = self.names.len();
        if self.gross_units == 0
            || self.max_net_units > self.gross_units
            || !(2..=k).contains(&self.max_legs)
            || !self.min_std.is_finite()
            || self.min_std < 0.
            || self
                .max_std
                .is_some_and(|v| !v.is_finite() || v < self.min_std)
        {
            return Err(Error::Validation(
                "Invalid basket gross, net, leg or dispersion limits".into(),
            ));
        }
        check_workspace(
            self.grid
                .len()
                .saturating_add(self.exposures.len().saturating_mul(k)),
        )?;
        let mut grid = self.grid.clone();
        grid.sort_unstable_by(|a, b| b.cmp(a));
        if !grid.contains(&0)
            || !grid.iter().any(|v| *v > 0)
            || !grid.iter().any(|v| *v < 0)
            || grid.windows(2).any(|w| w[0] == w[1])
            || grid.iter().any(|v| v.unsigned_abs() > self.gross_units)
        {
            return Err(Error::Validation(
                "Basket grid needs distinct units within gross, zero and both signs".into(),
            ));
        }
        for e in &self.exposures {
            if e.loadings.len() != k
                || !e.lower.is_finite()
                || !e.upper.is_finite()
                || e.lower > e.upper
            {
                return Err(Error::Validation(
                    "Exposure needs ordered finite bounds and one loading per leg".into(),
                ));
            }
            check_finite(&e.loadings)?;
        }
        if self
            .turnover
            .as_ref()
            .is_some_and(|t| t.previous_units.len() != k)
        {
            return Err(Error::Validation(
                "Basket turnover needs one previous holding per leg".into(),
            ));
        }
        Ok(grid)
    }
}

#[derive(Clone, Copy, Default)]
struct PartialBasket {
    gross: u64,
    net: i64,
    legs: usize,
    turnover: u64,
}

struct Search<'a> {
    spec: &'a BasketSpec,
    responses: Vec<f64>,
    projection: &'a BasketProjection,
    grid: Vec<i32>,
    units: Vec<i32>,
    work: usize,
    feasible: usize,
    best: Option<BasketFit>,
}

impl Search<'_> {
    fn visit(&mut self, i: usize, prefix: PartialBasket) -> Result<()> {
        let spec = self.spec;
        let k = self.units.len();
        if i == k {
            return self.evaluate(prefix);
        }
        self.work = self.work.saturating_add(self.grid.len());
        check_work(self.work, "Basket grid search")?;
        for j in 0..self.grid.len() {
            let value = self.grid[j];
            let next = PartialBasket {
                gross: prefix.gross + u64::from(value.unsigned_abs()),
                net: prefix.net + i64::from(value),
                legs: prefix.legs + usize::from(value != 0),
                turnover: prefix.turnover
                    + spec
                        .turnover
                        .as_ref()
                        .map_or(0, |t| u64::from(value.abs_diff(t.previous_units[i]))),
            };
            if next.legs > spec.max_legs
                || next.gross > u64::from(spec.gross_units)
                || spec
                    .turnover
                    .as_ref()
                    .is_some_and(|t| next.turnover > u64::from(t.max_units))
            {
                continue;
            }
            let remaining = u64::from(spec.gross_units) - next.gross;
            let slots = (k - i - 1).min(spec.max_legs - next.legs);
            let largest = self.grid[0]
                .unsigned_abs()
                .max(self.grid[self.grid.len() - 1].unsigned_abs());
            if next.legs + slots < 2
                || remaining > slots as u64 * u64::from(largest)
                || next.net.unsigned_abs() > remaining + u64::from(spec.max_net_units)
            {
                continue;
            }
            self.units[i] = value;
            self.visit(i + 1, next)?;
        }
        Ok(())
    }

    fn evaluate(&mut self, state: PartialBasket) -> Result<()> {
        let spec = self.spec;
        let k = self.units.len();
        let n = self.responses.len() / k;
        self.work = self
            .work
            .saturating_add(self.responses.len().saturating_mul(3))
            .saturating_add(spec.exposures.len().saturating_mul(k));
        check_work(self.work, "Basket grid search")?;
        // Scale only after multiplying the integer holdings so exact offsetting
        // exposures remain zero even when 1 / gross_units is not representable.
        let mut weights: Vec<_> = self.units.iter().map(|&u| f64::from(u)).collect();
        let gross = f64::from(spec.gross_units);
        let mut exposures = Vec::with_capacity(spec.exposures.len());
        for e in &spec.exposures {
            let value = scaled_dot(&e.loadings, &weights)
                .map_err(|e| map_core_numeric("Basket exposure", e))?
                / gross;
            if value < e.lower || value > e.upper {
                return Ok(());
            }
            exposures.push(value);
        }
        for value in &mut weights {
            *value /= gross;
        }
        let mut spread = basket_spread(&self.responses, &weights)?;
        let moments = CenterScale::fit(&spread)?;
        let sd = moments
            .population_std()?
            .ok_or_else(|| Error::Computation("Unresolved basket dispersion".into()))?;
        if sd == 0. {
            return Err(Error::Computation("Basket spread lost resolution".into()));
        }
        if sd < spec.min_std || spec.max_std.is_some_and(|limit| sd > limit) {
            return Ok(());
        }
        // Squared norm of the projection onto the entire lag space, divided
        // by n because the standardized response has population variance one.
        for value in &mut spread {
            *value = super::score(&moments, *value)?;
        }
        let lag = self
            .projection
            .lag
            .u()
            .ok_or_else(|| Error::Computation("Missing basket lag basis".into()))?;
        let fitted = lag.tr_mul(&nalgebra::DVector::from_vec(spread));
        let predictability = fitted.norm_squared() / n as f64;
        let root = self.projection.model.singular_values()[k - 1];
        let lower_bound = root * root;
        let tolerance = 64. * f64::EPSILON * n as f64;
        if !predictability.is_finite()
            || predictability > 1. + tolerance
            || predictability + tolerance < lower_bound
        {
            return Err(Error::Computation("Unresolved basket projection".into()));
        }
        self.feasible += 1;
        if self
            .best
            .as_ref()
            .is_some_and(|best| best.predictability <= predictability)
        {
            return Ok(());
        }
        self.best = Some(BasketFit {
            names: spec.names.clone(),
            n_obs: n,
            units: self.units.clone(),
            weights,
            legs: state.legs,
            net_units: state.net,
            turnover_units: spec.turnover.as_ref().map(|_| state.turnover as u32),
            exposures,
            spread_std: sd,
            predictability,
            lower_bound,
            feasible: 0,
        });
        Ok(())
    }
}

/// Minimize [Box–Tiao predictability](https://proceedings.mlr.press/v28/cuturi13.pdf)
/// over a finite grid of signed, unit-gross baskets with at least two legs.
///
/// All candidates use the same intercept and all lagged securities as predictors.
/// The search is exhaustive up to mathematically infeasible prefixes. Exact score
/// ties select the lexicographically largest signed holdings in column order.
/// The minimum is global on this grid only. A small R² does not prove stationarity.
///
/// # Arguments
///
/// * `x` - Finite consecutive equally spaced formation levels flattened by row,
///   oldest first, in fixed units per leg. For k columns supply at least 2k + 2
///   rows. The first row is used only as a predictor.
/// * `spec` - Column labels, signed grid, gross and net counts, sparsity and
///   population spread dispersion limits, optional linear bounds and turnover.
///   Each unit represents 1 / gross_units of the gross weight budget.
///
/// # Errors
///
/// Rejects malformed or rank-deficient panels, invalid constraints, no feasible
/// grid portfolio, unresolved arithmetic or excessive work. A stopped search
/// never returns a partial optimum.
pub fn constrained_basket(x: &[f64], spec: &BasketSpec) -> Result<BasketFit> {
    let grid = spec.validate()?;
    let projection = project_basket(x, &spec.names)?;
    let k = spec.names.len();
    // Remove the intercept before forming the basket. Large constant column
    // offsets could otherwise erase small, economically relevant deviations.
    let mut responses = x[k..].to_vec();
    for j in 0..k {
        let column: Vec<_> = responses.chunks_exact(k).map(|row| row[j]).collect();
        let moments = CenterScale::fit(&column)?;
        for row in responses.chunks_exact_mut(k) {
            row[j] = moments.centered(row[j])?;
        }
    }
    let mut search = Search {
        spec,
        responses,
        projection: &projection,
        grid,
        units: vec![0; k],
        work: 0,
        feasible: 0,
        best: None,
    };
    search.visit(0, PartialBasket::default())?;
    let mut fit = search
        .best
        .ok_or_else(|| Error::Validation("No feasible basket on the supplied grid".into()))?;
    fit.feasible = search.feasible;
    Ok(fit)
}
