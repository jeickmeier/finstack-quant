//! Shared tail, variance, and historical-scenario kernels for risk decomposition.

use finstack_quant_core::math::{
    stats::{RankedOrder, TieGroup, exact},
    summation::scaled_sum,
};
use finstack_quant_core::{Error, decimal::f64_to_decimal};
use std::collections::BTreeSet;
use tracing::warn;

use crate::RiskMeasure;

pub(super) fn validate_position_ids<'a>(
    position_ids: impl IntoIterator<Item = &'a String>,
) -> finstack_quant_core::Result<BTreeSet<&'a String>> {
    let mut seen = BTreeSet::new();
    for id in position_ids {
        if id.trim().is_empty() {
            return Err(Error::Validation("position_id must not be blank".into()));
        }
        if !seen.insert(id) {
            return Err(Error::Validation(format!(
                "duplicate position_id '{id}' in position_ids"
            )));
        }
    }
    Ok(seen)
}

/// Normal-tail multipliers at `confidence`: the quantile `z = Φ⁻¹(c)` and the
/// expected-shortfall multiplier `φ(z) / (1 − c)`.
pub(super) fn tail_multipliers(confidence: f64) -> finstack_quant_core::Result<(f64, f64)> {
    let z = finstack_quant_core::math::special_functions::standard_normal_inv_cdf(confidence)?;
    Ok((
        z,
        finstack_quant_core::math::special_functions::norm_pdf(z)? / (1.0 - confidence),
    ))
}

// The supplied confidence is a decimal fraction. Count full observations
// and the remainder before converting to f64 so adjacent confidence inputs
// remain distinct even when a product rounds to an integer.
fn tail_mass(confidence: f64, count: usize) -> finstack_quant_core::Result<(usize, f64)> {
    let decimal = f64_to_decimal(confidence)?;
    // A validated confidence in (0.5, 1) has at most 17 decimal places.
    // Its numerator times a usize count therefore fits in u128.
    let scale = 10_u128.pow(decimal.scale());
    let numerator = (scale - decimal.mantissa().unsigned_abs()) * count as u128;
    Ok((
        (numerator / scale) as usize,
        (numerator % scale) as f64 / scale as f64,
    ))
}

/// Empirical tail weights over scenario P&Ls ordered from worst to best.
/// The weights sum to `(1 − confidence)·n` observation equivalents. Scenarios
/// tied at the boundary P&L share the remaining weight equally.
///
/// Historical expected shortfall and stress attribution both average the
/// tail through these weights, so their tail means agree.
#[derive(Default)]
pub(super) struct TailWeights {
    /// Total tail mass in observation equivalents.
    pub(super) tail_mass: f64,
    /// Sorted ranks below this index lie strictly inside the tail (weight 1).
    pub(super) before_boundary: usize,
    /// Sorted ranks below this index carry weight; ranks in
    /// `before_boundary..after_boundary` share `boundary_mass` equally.
    pub(super) after_boundary: usize,
    // Store before adding full scenarios so a tiny fraction is not rounded away.
    boundary_mass: f64,
}

impl TailWeights {
    fn from_tie_group(whole: usize, fraction: f64, group: TieGroup) -> Self {
        let before_boundary = group.start;
        let after_boundary = group.end;
        let boundary_mass = (whole - before_boundary) as f64 + fraction;
        Self {
            tail_mass: whole as f64 + fraction,
            before_boundary,
            after_boundary,
            boundary_mass,
        }
    }

    #[cfg(test)]
    fn from_order(whole: usize, fraction: f64, order: &RankedOrder) -> Self {
        let boundary = whole + usize::from(fraction > 0.0) - 1;
        let group = order
            .tie_groups()
            .find(|g| boundary >= g.start && boundary < g.end)
            .expect("boundary rank must lie in an ordered tie group");
        Self::from_tie_group(whole, fraction, group)
    }

    fn mean(&self, values: &[f64]) -> finstack_quant_core::Result<f64> {
        // A constant tail is exact even if the shared boundary weight is
        // recurring in binary or the unscaled sum would overflow.
        if let Some(&first) = values.first()
            && values
                .iter()
                .all(|&value| value.to_bits() == first.to_bits())
        {
            return Ok(first);
        }
        // Keep compensated reduction for one-sided losses. With offsets,
        // compensate the sum before applying any fractional weight.
        let mixed = values.iter().any(|&x| x < 0.0) && values.iter().any(|&x| x > 0.0);
        let mean = if !mixed {
            let weighted: Vec<f64> = values
                .iter()
                .enumerate()
                .map(|(rank, value)| self.weight(rank) * value)
                .collect();
            scaled_sum(&weighted)
                .ok()
                .map(|total| total / self.tail_mass)
        } else if self.before_boundary == 0
            || self.boundary_mass >= (self.after_boundary - self.before_boundary) as f64
        {
            // All weights are equal and cancel in the average.
            scaled_sum(values).ok().map(|sum| sum / values.len() as f64)
        } else {
            None
        };
        if let Some(mean) = mean.filter(|m| m.is_normal()) {
            return Ok(mean);
        }
        // Apply the shared weight once to the exact boundary sum. This also
        // handles totals outside the floating-point range with a finite mean.
        let (full, tied) = values.split_at(self.before_boundary);
        let boundary = exact::rational(self.boundary_mass)?;
        let mass = exact::rational(full.len() as f64)? + &boundary;
        let weight = boundary / exact::rational(tied.len() as f64)?;
        let total = exact::sum(full)? + weight * exact::sum(tied)?;
        exact::rational_to_f64(&(total / mass))
    }

    /// Weight of the scenario at sorted `rank`; zero outside the tail.
    pub(super) fn weight(&self, rank: usize) -> f64 {
        if rank < self.before_boundary {
            1.0
        } else if rank < self.after_boundary {
            self.boundary_mass / (self.after_boundary - self.before_boundary) as f64
        } else {
            0.0
        }
    }
}

/// Reconcile a compensated sum of signed contributions against `total` with a
/// cancellation-aware tolerance proportional to the largest term magnitude.
pub(super) fn verify_conservation(
    total: f64,
    terms: &[f64],
    label: &str,
) -> finstack_quant_core::Result<f64> {
    let sum = scaled_sum(terms)?;
    let peak = terms
        .iter()
        .fold(total.abs(), |acc, &term| acc.max(term.abs()));
    let tol = (64.0 * f64::EPSILON * (terms.len() as f64 + 1.0)) * peak;
    if (sum - total).abs() > tol {
        return Err(Error::Internal(format!(
            "{label}: contribution sum ({sum}) failed conservation against total ({total})"
        )));
    }
    Ok(sum)
}

/// Signed `σ` multiplier under the P&L-loss sign convention (`None` for `Variance`).
pub(super) fn signed_sigma_multiplier(
    measure: RiskMeasure,
) -> finstack_quant_core::Result<Option<f64>> {
    match measure {
        RiskMeasure::Variance => Ok(None),
        RiskMeasure::Volatility => Ok(Some(1.0)),
        RiskMeasure::VaR { confidence } => Ok(Some(
            -finstack_quant_core::math::special_functions::standard_normal_inv_cdf(confidence)?,
        )),
        RiskMeasure::ExpectedShortfall { confidence } => {
            let (_, es_multiplier) = tail_multipliers(confidence)?;
            Ok(Some(-es_multiplier))
        }
    }
}

pub(super) struct PreparedHistoricalScenarios<'a> {
    pub(super) position_ids: &'a [String],
    pub(super) position_pnls: &'a [f64],
    pub(super) n_scenarios: usize,
    pub(super) confidence: f64,
    pub(super) tail: TailWeights,
    pub(super) portfolio_pnls: Vec<(usize, f64)>,
    pub(super) portfolio_tail_mean: f64,
    pub(super) position_tail_means: Vec<f64>,
}

impl<'a> PreparedHistoricalScenarios<'a> {
    pub(super) fn prepare(
        position_ids: &'a [String],
        position_pnls: &'a [f64],
        n_scenarios: usize,
        confidence: f64,
    ) -> finstack_quant_core::Result<Self> {
        validate_position_ids(position_ids)?;
        let n_positions = position_ids.len();
        let expected_len = n_scenarios.checked_mul(n_positions).ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "position_pnls size overflows usize for n_scenarios ({n_scenarios}) * \
                 n_positions ({n_positions})"
            ))
        })?;
        if position_pnls.len() != expected_len {
            return Err(finstack_quant_core::Error::Validation(format!(
                "position_pnls length ({}) must equal n_scenarios ({n_scenarios}) * \
                 n_positions ({n_positions}) = {expected_len}",
                position_pnls.len()
            )));
        }

        finstack_quant_core::validation::validate_tail_confidence(confidence, "confidence")?;

        if n_positions == 0 {
            return Ok(Self {
                position_ids,
                position_pnls,
                n_scenarios,
                confidence,
                tail: TailWeights::default(),
                portfolio_pnls: Vec::new(),
                portfolio_tail_mean: 0.0,
                position_tail_means: Vec::new(),
            });
        }

        let (whole, fraction) = tail_mass(confidence, n_scenarios)?;
        if whole < 2 {
            return Err(Error::Validation(format!(
                "historical decomposition requires at least two tail scenarios of probability mass for confidence {confidence} and {n_scenarios} scenarios"
            )));
        }
        if whole < 30 {
            warn!(
                whole,
                n_scenarios, confidence, "Small historical tail sample"
            );
        }

        // Pre-flight: any non-finite P&L corrupts the sort below
        // (`partial_cmp(NaN, _) = None`) and silently degrades the tail ordering.
        if let Some(bad_idx) = position_pnls.iter().position(|p| !p.is_finite()) {
            let scenario = bad_idx / n_positions;
            let position = bad_idx % n_positions;
            return Err(finstack_quant_core::Error::Validation(format!(
                "position_pnls contains non-finite value at scenario {scenario}, \
                 position {position} (value = {}); upstream P&L generator must \
                 produce finite values",
                position_pnls[bad_idx]
            )));
        }

        // Resolve offsetting positions before sorting. Losing a small residual
        // here changes both the tail membership and the attribution weights.
        let mut raw_portfolio_pnls = Vec::with_capacity(n_scenarios);
        for row in position_pnls.chunks_exact(n_positions) {
            let pnl = scaled_sum(row).or_else(|_| exact::rational_to_f64(&exact::sum(row)?))?;
            raw_portfolio_pnls.push(pnl);
        }
        let order = RankedOrder::new(&raw_portfolio_pnls)?;
        let boundary = whole + usize::from(fraction > 0.0) - 1;
        let group = order
            .tie_groups()
            .find(|g| boundary >= g.start && boundary < g.end)
            .ok_or_else(|| Error::Internal("missing boundary tie group".into()))?;
        let tail = TailWeights::from_tie_group(whole, fraction, group);
        let portfolio_pnls = order.entries().to_vec();
        let rows = &portfolio_pnls[..tail.after_boundary];
        let mut values: Vec<_> = rows.iter().map(|&(_, pnl)| pnl).collect();
        let portfolio_tail_mean = tail.mean(&values)?;
        let mut position_tail_means = Vec::with_capacity(n_positions);
        for i in 0..n_positions {
            for (entry, &(s, _)) in values.iter_mut().zip(rows) {
                *entry = position_pnls[s * n_positions + i];
            }
            let mean = tail.mean(&values)?;
            if portfolio_tail_mean != 0.0 && !(mean / portfolio_tail_mean).is_finite() {
                return Err(Error::Validation(
                    "nonfinite historical tail risk share".into(),
                ));
            }
            position_tail_means.push(mean);
        }
        Ok(Self {
            position_ids,
            position_pnls,
            n_scenarios,
            confidence,
            tail,
            portfolio_tail_mean,
            position_tail_means,
            portfolio_pnls,
        })
    }
}

#[cfg(test)]
pub(crate) fn historical_sample_pnls() -> (Vec<String>, Vec<f64>, usize) {
    let ids = vec!["A".into(), "B".into(), "C".into()];
    let n_scenarios = 200;
    let pnls: Vec<f64> = (0..n_scenarios * 3)
        .map(|k| {
            let x = (k as f64 * 0.731).sin() * 100.0;
            x - (k % 7) as f64 * 3.5
        })
        .collect();
    (ids, pnls, n_scenarios)
}

#[cfg(test)]
mod tests {
    #[test]
    fn historical_tail_retains_small_losses_between_offsetting_positions()
    -> finstack_quant_core::Result<()> {
        let ids = ["long".into(), "fee".into(), "short".into()];
        for row in [[1e16, -1.0, -1e16], [1e16, -1e16, -1.0]] {
            let pnls = row.repeat(40);
            let risk = super::PreparedHistoricalScenarios::prepare(&ids, &pnls, 40, 0.95)?;
            assert!(risk.portfolio_pnls.iter().all(|&(_, loss)| loss == -1.0));
            assert_eq!(risk.portfolio_tail_mean, -1.0);
        }
        Ok(())
    }

    #[test]
    fn boundary_weight_preserves_offsetting_contributions() -> finstack_quant_core::Result<()> {
        let ids = ["a".into(), "b".into(), "fee".into()];
        let mut pnls = [0.0, 0.0, -1.0].repeat(40);
        pnls[..6].copy_from_slice(&[1e16, -1e16, -1.0, -1e16 + 2.0, 1e16 - 2.0, -1.0]);
        let risk = super::PreparedHistoricalScenarios::prepare(&ids, &pnls, 40, 0.95)?;
        // All 40 scenarios tie. The first two offset to 2 before equal weighting.
        assert_eq!(risk.position_tail_means, [0.05, -0.05, -1.0]);
        Ok(())
    }

    #[test]
    fn mixed_tail_keeps_fraction_below_one_ulp_of_mass() -> finstack_quant_core::Result<()> {
        let (whole, fraction) = super::tail_mass(0.5714285714285714, 7)?;
        let order = super::RankedOrder::new(&[-4.0, -3.0, -2.0, -1.0])?;
        let weights = super::TailWeights::from_order(whole, fraction, &order);
        // The 2e-16 fourth weight is lost if reconstructed from rounded 3.0.
        let mean = weights.mean(&[1.0, -1.0, 0.0, 1e16])?;
        assert!((mean - 2.0 / 3.0).abs() < f64::EPSILON);
        Ok(())
    }

    #[test]
    fn decimal_tail_boundaries_keep_small_fractions() -> finstack_quant_core::Result<()> {
        assert_eq!(super::tail_mass(0.99, 1000)?, (10, 0.0));
        assert_eq!(super::tail_mass(0.90, 20)?, (2, 0.0));
        assert_eq!(super::tail_mass(0.99, 250)?, (2, 0.5));
        for conf in [0.95_f64, 0.99_f64] {
            let (w_dn, f_dn) = super::tail_mass(conf.next_down(), 200)?;
            let (w_ex, f_ex) = super::tail_mass(conf, 200)?;
            let (w_up, f_up) = super::tail_mass(conf.next_up(), 200)?;
            assert!(w_dn as f64 + f_dn > w_ex as f64 + f_ex);
            assert!(w_ex as f64 + f_ex > w_up as f64 + f_up);
        }
        let (whole, fraction) = super::tail_mass(0.99_f64.next_down(), 200)?;
        assert_eq!(whole, 2);
        assert!(fraction > 0.0 && fraction < 1e-9);
        Ok(())
    }
}
