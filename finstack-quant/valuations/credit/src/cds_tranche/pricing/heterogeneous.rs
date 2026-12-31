//! Constituent capped expectations by exact default counts, subsets or grid convolution.
use super::pool::PoolPayoff;
use super::pricer::{CdsTranchePricer, MAX_CONVOLUTION_WORK, MAX_GRID_POINTS, PoolExposure};
use finstack_quant_core::{Error, Result};
use finstack_quant_models::correlation::ConditionalDefault;
use finstack_quant_models::correlation::CopulaSpec;
use std::cell::RefCell;
use std::collections::BTreeMap;

pub(super) struct PreparedHeterogeneousPool {
    pub(super) marginals: Vec<finstack_quant_models::correlation::PreparedMarginal>,
    probabilities: Vec<f64>,
    weights: Vec<f64>,
    loss_exposures: Vec<f64>,
    recovery_exposures: Vec<f64>,
}
impl PreparedHeterogeneousPool {
    pub(super) fn new(
        marginals: Vec<finstack_quant_models::correlation::PreparedMarginal>,
        probabilities: Vec<f64>,
        weights: Vec<f64>,
        recoveries: Vec<f64>,
    ) -> Self {
        Self {
            marginals,
            probabilities,
            weights,
            loss_exposures: recoveries.iter().map(|recovery| 1.0 - recovery).collect(),
            recovery_exposures: recoveries,
        }
    }
    fn exposures(&self, exposure: PoolExposure) -> &[f64] {
        match exposure {
            PoolExposure::Loss => &self.loss_exposures,
            PoolExposure::Recovery => &self.recovery_exposures,
        }
    }
    fn maximum(&self, exposure: PoolExposure) -> Result<f64> {
        finstack_quant_core::math::summation::neumaier_sum(
            self.weights
                .iter()
                .zip(self.exposures(exposure))
                .map(|(w, e)| w * e),
        )
    }

    /// Share the exact issuer count law for both strikes when the opposite
    /// channel is uncapped. Each cap keeps its own quadrature estimator.
    pub(super) fn common_caps(
        &self,
        pricer: &CdsTranchePricer,
        [loss_a, rec_a, loss_d, rec_d]: [f64; 4],
        correlation: f64,
    ) -> Result<Option<[(f64, f64); 2]>> {
        use PoolExposure::{Loss, Recovery};
        let count = self.weights.len();
        if count < 2
            || correlation >= 1.0
            || !matches!(pricer.copula_spec, CopulaSpec::Gaussian)
            || !equal_positive_exposures(&self.weights, &self.recovery_exposures)
        {
            return Ok(None);
        }
        let max_loss = self.maximum(Loss)?;
        let max_recovery = self.maximum(Recovery)?;
        let (exposure, low, high, opposite, uncapped) =
            if rec_d >= max_recovery && loss_a > 0.0 && loss_d < max_loss {
                (Loss, loss_a, loss_d, Recovery, rec_d)
            } else if loss_a >= max_loss && rec_d > 0.0 && rec_a < max_recovery {
                (Recovery, rec_d, rec_a, Loss, loss_a)
            } else {
                return Ok(None);
            };
        let mean = self.expectation(pricer, PoolPayoff::Cap(uncapped), correlation, opposite)?;
        let amounts = self.exposures(exposure);
        if subset_states(count).is_none() {
            checked_heterogeneous_grid_points(&self.weights, amounts, pricer.step())?;
        }
        checked_count_points(count)?;
        let weight = self.weights[0];
        let unit = amounts[0];
        let points = 1
            + (1..count)
                .find(|&k| k as f64 * weight * unit >= high)
                .unwrap_or(count);
        let law = pricer.copula_spec.prepare(correlation)?;
        let pmf = RefCell::new(vec![0.0; points]);
        let (first, second) =
            pricer.integrate_factors_pair(&self.marginals, correlation, &|factors| {
                let node = law.condition(factors)?;
                let mut pmf = pmf.borrow_mut();
                let visits = conditional_count_pmf(
                    &mut pmf,
                    self.marginals
                        .iter()
                        .map(|&m| pricer.conditional_pd(&node, m)),
                    false,
                )?;
                pricer.charge_work(0, visits + 2 * points)?;
                Ok((
                    count_expectation(&pmf, weight, unit, PoolPayoff::Cap(low), None)?,
                    count_expectation(&pmf, weight, unit, PoolPayoff::Cap(high), None)?,
                ))
            })?;
        Ok(Some(match exposure {
            Loss => [(first, mean), (second, mean)],
            Recovery => [(mean, second), (mean, first)],
        }))
    }

    /// Integrate the prepared constituent pool using a bounded count, subset
    /// or grid distribution at every factor node.
    pub(super) fn expectation(
        &self,
        pricer: &CdsTranchePricer,
        payoff: PoolPayoff,
        correlation: f64,
        exposure: PoolExposure,
    ) -> Result<f64> {
        let exposures = self.exposures(exposure);
        let weights = &self.weights;
        if !(0.0..=1.0).contains(&correlation)
            || matches!(payoff, PoolPayoff::Cap(cap) if !cap.is_finite() || cap < 0.0)
        {
            return Err(Error::Validation(
                "invalid tranche cap or asset correlation".into(),
            ));
        }
        if matches!(payoff, PoolPayoff::Cap(0.0)) {
            return Ok(0.0);
        }
        let maximum = self.maximum(exposure)?;
        if weights.len() == 1 {
            return Ok(payoff.value(maximum) * self.probabilities[0]);
        }
        if payoff.value(maximum) == 0.0 {
            return Ok(0.0);
        }
        if matches!(payoff, PoolPayoff::Cap(cap) if cap >= maximum) {
            return finstack_quant_core::math::summation::neumaier_sum(
                weights
                    .iter()
                    .zip(exposures)
                    .zip(&self.probabilities)
                    .map(|((w, e), p)| (w * e) * p),
            );
        }
        if correlation.to_bits() == 1.0_f64.to_bits() {
            let mut names: Vec<_> = self
                .probabilities
                .iter()
                .copied()
                .zip(weights.iter().zip(exposures).map(|(w, e)| w * e))
                .collect();
            names.sort_by(|a, b| b.0.total_cmp(&a.0));
            let mut amount = finstack_quant_core::math::summation::NeumaierAccumulator::new();
            let mut expected = finstack_quant_core::math::summation::NeumaierAccumulator::new();
            let mut previous_pd = 1.0;
            for (pd, increment) in names {
                expected.add((previous_pd - pd) * payoff.value(amount.get_total()?))?;
                amount.add(increment)?;
                previous_pd = pd;
            }
            expected.add(previous_pd * payoff.value(amount.get_total()?))?;
            return expected.get_total();
        }
        let law = pricer.copula_spec.prepare(correlation)?;
        self.with_conditional_payoff(pricer, payoff, exposure, |integrand| {
            pricer.integrate_factors(&self.marginals, correlation, &|factors| {
                integrand(&law.condition(factors)?)
            })
        })
    }

    /// Prepare one finite-pool distribution for repeated factor evaluations.
    /// The pool owns conditional probabilities, exposures and state limits.
    pub(super) fn with_conditional_payoff(
        &self,
        pricer: &CdsTranchePricer,
        payoff: PoolPayoff,
        exposure: PoolExposure,
        integrate: impl FnOnce(&dyn Fn(&ConditionalDefault) -> Result<f64>) -> Result<f64>,
    ) -> Result<f64> {
        let conditional_p =
            |i: usize, node: &ConditionalDefault| pricer.conditional_pd(node, self.marginals[i]);
        let exposures = self.exposures(exposure);
        let weights = &self.weights;
        let count = weights.len();
        let step = pricer.step();
        let exact_states = subset_states(count);
        // Distinct-PD pools with identical contractual exposures need only the
        // default count. Exact equality is essential: even tiny exposure
        // differences belong to the original subset/grid algorithms. A zero
        // exposure retains its existing cheap path and resource behavior.
        if equal_positive_exposures(weights, &self.recovery_exposures) && exposures[0] != 0.0 {
            if exact_states.is_none() {
                // Preserve the existing heterogeneous resource failure before
                // replacing its grid with a smaller exact count distribution.
                checked_heterogeneous_grid_points(weights, exposures, step)?;
            }
            let points = checked_count_points(count)?;
            // A senior band has a flat lower tail. Count survivors instead
            // when that tail contains more states than the saturated upper
            // tail. Once reached, either absorbing state has the same payoff
            // for every further count, even with different issuer PDs.
            let value = |k: usize| payoff.value(k as f64 * weights[0] * exposures[0]);
            let terminal = value(count);
            let upper = (0..points)
                .find(|&k| value(k).to_bits() == terminal.to_bits())
                .unwrap_or(count);
            let lower = (0..points).rev().find(|&k| value(k) == 0.0).unwrap_or(0);
            let survivors = count - lower < upper;
            let points = 1 + upper.min(count - lower);
            let pmf = RefCell::new(vec![0.0; points]);
            return integrate(&|factors| {
                let mut pmf = pmf.borrow_mut();
                let visits = conditional_count_pmf(
                    &mut pmf,
                    (0..count).map(|i| conditional_p(i, factors)),
                    survivors,
                )?;
                pricer.charge_work(0, visits + points)?;
                count_expectation(
                    &pmf,
                    weights[0],
                    exposures[0],
                    payoff,
                    survivors.then_some(count),
                )
            });
        }
        // Small bespoke pools can retain every contractual loss state within
        // the same storage limit as the convolution grid. This avoids rounding
        // a concentrated issuer across the tranche attachment/detachment kink.
        if let Some(states) = exact_states {
            let mut state_payoffs = vec![0.0; states];
            for i in 0..count {
                let offset = 1_usize << i;
                let loss = weights[i] * exposures[i];
                for state in 0..offset {
                    state_payoffs[state + offset] = state_payoffs[state] + loss;
                }
            }
            for loss in &mut state_payoffs {
                *loss = payoff.value(*loss);
            }
            let probabilities = RefCell::new(vec![0.0; states]);
            return integrate(&|factors| {
                let mut probabilities = probabilities.borrow_mut();
                pricer.charge_work(0, 2 * states - 1)?;
                probabilities[0] = 1.0;
                for i in 0..count {
                    let offset = 1_usize << i;
                    let p = conditional_p(i, factors)?;
                    for state in 0..offset {
                        let mass = probabilities[state];
                        probabilities[state + offset] = mass * p;
                        probabilities[state] = mass * (1.0 - p);
                    }
                }
                require_mass(&probabilities, count)?;
                finstack_quant_core::math::summation::neumaier_sum(
                    probabilities
                        .iter()
                        .zip(&state_payoffs)
                        .map(|(p, loss)| p * loss),
                )
            });
        }
        // The PMF spans every reachable loss, including the mass above the cap.
        // Fractional-bin interpolation can round each name upward. Bound the
        // sum of those rounded supports, not just the rounded aggregate loss,
        // so no reachable probability mass falls off the convolution grid.
        let max_points = checked_heterogeneous_grid_points(weights, exposures, step)?;
        // Conditional subsets that differ only by which names within one
        // equal-increment group defaulted have the same payoff. Keep all
        // such states exactly whenever their product fits the work limits.
        if let Some(groups) = CountGroups::prepare(weights, exposures, max_points) {
            // Only after the full grid and Cartesian work checks, fold
            // each group's tail into its first saturated count. All other
            // groups contribute nonnegative amounts, so no higher count
            // can change the payoff. Test the actual represented payoff at
            // each count to preserve narrow bands and complementary strikes.
            let saturated = match payoff {
                PoolPayoff::Cap(cap) => cap,
                PoolPayoff::Band { .. } | PoolPayoff::RecoveryBand { .. } => 1.0,
            };
            let axes: Vec<_> = groups
                .by_increment
                .iter()
                .map(|(&bits, names)| {
                    let increment = f64::from_bits(bits);
                    let last = (1..names.len())
                        .find(|&k| payoff.value(k as f64 * increment) >= saturated)
                        .unwrap_or(names.len());
                    (increment, names, last + 1)
                })
                .collect();
            let states = axes.iter().map(|&(_, _, points)| points).product::<usize>();
            debug_assert!(states <= groups.states);
            let mut payoffs = vec![0.0; states];
            let mut stride = 1;
            for &(increment, _, points) in &axes {
                for k in 1..points {
                    for i in 0..stride {
                        payoffs[k * stride + i] = payoffs[i] + k as f64 * increment;
                    }
                }
                stride *= points;
            }
            for amount in &mut payoffs {
                *amount = payoff.value(*amount);
            }
            let buffers = RefCell::new((vec![0.0; count + 1], vec![0.0; states]));
            return integrate(&|factors| {
                let mut buffers = buffers.borrow_mut();
                let (pmf, joint) = &mut *buffers;
                joint[0] = 1.0;
                let mut stride = 1;
                let mut visits = states;
                for &(_, names, points) in &axes {
                    visits += conditional_count_pmf(
                        &mut pmf[..points],
                        names.iter().map(|&i| conditional_p(i, factors)),
                        false,
                    )?;
                    // Write the zero-default slice last: it holds the
                    // distribution over all preceding groups.
                    for k in (0..points).rev() {
                        for i in 0..stride {
                            joint[k * stride + i] = joint[i] * pmf[k];
                        }
                    }
                    stride *= points;
                    visits += stride;
                }
                pricer.charge_work(0, visits)?;
                require_mass(joint, count)?;
                finstack_quant_core::math::summation::neumaier_sum(
                    joint.iter().zip(&payoffs).map(|(mass, value)| mass * value),
                )
            });
        }
        let rounding_variance = finstack_quant_core::math::summation::neumaier_sum(
            weights
                .iter()
                .zip(exposures)
                .zip(&self.probabilities)
                .map(|((&w, &e), &pd)| {
                    let alpha = (w * e / step).fract();
                    pd * alpha * (1.0 - alpha)
                }),
        )?;
        let allowance = 0.5 * step * rounding_variance.sqrt();
        match payoff {
            PoolPayoff::Cap(_) => pricer.check_grid(allowance)?,
            PoolPayoff::Band { width_pct, .. } | PoolPayoff::RecoveryBand { width_pct, .. } => {
                pricer.check_grid(200.0 * allowance / width_pct)?
            }
        }
        // The first rounded bin at or above the cap absorbs every larger
        // shift. No later default can lower a cumulative loss or recovery.
        let max_points = match payoff {
            PoolPayoff::Cap(cap) => {
                max_points.min(((cap / step).ceil() as usize).saturating_add(1))
            }
            _ => max_points,
        };
        let buffers = RefCell::new((vec![0.0; max_points], vec![0.0; max_points]));
        integrate(&|factors| {
            let mut buffers = buffers.borrow_mut();
            let (first, second) = &mut *buffers;
            first[0] = 1.0;
            let mut len = 1;
            let mut in_first = true;
            let mut visits = 0;
            for i in 0..count {
                let p = conditional_p(i, factors)?;
                visits += len;
                len = if in_first {
                    accumulate_issuer_pmf(
                        first,
                        len,
                        second,
                        max_points,
                        weights[i] * exposures[i],
                        step,
                        p,
                    )
                } else {
                    accumulate_issuer_pmf(
                        second,
                        len,
                        first,
                        max_points,
                        weights[i] * exposures[i],
                        step,
                        p,
                    )
                };
                in_first = !in_first;
            }
            let pmf = if in_first {
                &first[..len]
            } else {
                &second[..len]
            };
            require_mass(pmf, count)?;
            pricer.charge_work(0, visits)?;
            grid_expectation(pmf, payoff, step)
        })
    }
}

/// The Cartesian product of exact conditional count distributions. Each
/// issuer keeps its own probability even within an equal-increment group.
struct CountGroups {
    by_increment: BTreeMap<u64, Vec<usize>>,
    states: usize,
}

impl CountGroups {
    fn prepare(weights: &[f64], exposures: &[f64], grid_points: usize) -> Option<Self> {
        // Never expand more states per node than the checked convolution's
        // issuer-grid work. Stop counting before allocating any PMFs.
        let visit_limit = weights
            .len()
            .checked_mul(grid_points)?
            .min(MAX_CONVOLUTION_WORK);
        let mut by_increment = BTreeMap::<u64, Vec<usize>>::new();
        for (index, (weight, exposure)) in weights.iter().zip(exposures).enumerate() {
            let increment = weight * exposure;
            if increment > 0.0 {
                by_increment
                    .entry(increment.to_bits())
                    .or_default()
                    .push(index);
                // Even two states per group would exceed the storage limit.
                if by_increment.len() >= usize::BITS as usize
                    || 1_usize << by_increment.len() > MAX_GRID_POINTS
                {
                    return None;
                }
            }
        }
        let mut states = 1usize;
        let mut work = 0usize;
        for names in by_increment.values() {
            let points = names.len().checked_add(1)?;
            states = states.checked_mul(points)?;
            // Bound the Poisson-binomial updates and the joint PMF expansion.
            work = work
                .checked_add(points.checked_mul(names.len())?)?
                .checked_add(states)?;
            if states > MAX_GRID_POINTS || work > visit_limit {
                return None;
            }
        }
        if work.checked_add(states)? > visit_limit {
            return None;
        }
        Some(Self {
            by_increment,
            states,
        })
    }
}

fn subset_states(count: usize) -> Option<usize> {
    u32::try_from(count)
        .ok()
        .and_then(|bits| 1_usize.checked_shl(bits))
        .filter(|&states| states <= MAX_GRID_POINTS)
}

/// Exact contractual equality after the caller has excluded zero weights.
#[expect(
    clippy::float_cmp,
    reason = "Contractual exposure equality must be exact; a tolerance would change the finite-pool model"
)]
fn equal_positive_exposures(weights: &[f64], recoveries: &[f64]) -> bool {
    let (Some(&weight), Some(&recovery)) = (weights.first(), recoveries.first()) else {
        return false;
    };
    weight > 0.0
        && weights.len() == recoveries.len()
        && weights.iter().all(|&value| value == weight)
        && recoveries.iter().all(|&value| value == recovery)
}

/// Bound the new count distribution independently of the old grid preflight.
fn checked_count_points(count: usize) -> Result<usize> {
    let points = count
        .checked_add(1)
        .ok_or_else(|| Error::Validation("heterogeneous default-count size overflow".to_owned()))?;
    if points > MAX_GRID_POINTS {
        return Err(Error::Validation(format!(
            "heterogeneous default-count PMF exceeds the limit of {MAX_GRID_POINTS} points"
        )));
    }
    let work = count.checked_mul(points).ok_or_else(|| {
        Error::Validation("heterogeneous default-count work estimate overflow".to_owned())
    })?;
    if work > MAX_CONVOLUTION_WORK {
        return Err(Error::Validation(format!(
            "heterogeneous default-count recurrence requires up to {work} count-state visits per factor evaluation, exceeding the limit of {MAX_CONVOLUTION_WORK}; reduce the positive-weight constituent count"
        )));
    }
    Ok(points)
}

/// Sanity check for positive recurrences. A mass discrepancy is never
/// repaired by renormalizing the distribution.
fn require_mass(pmf: &[f64], count: usize) -> Result<()> {
    let mass = finstack_quant_core::math::summation::neumaier_sum(pmf.iter().copied())?;
    if pmf.iter().any(|&p| p < 0.0)
        || (mass - 1.0).abs() > 32.0 * (count as f64 + 1.0) * f64::EPSILON
    {
        return Err(Error::Validation(
            "invalid conditional tranche probability mass".into(),
        ));
    }
    Ok(())
}

/// Poisson-binomial distribution with an absorbing last state. For a full
/// buffer this is exactly the all-default or all-surviving state. A shorter buffer is used
/// only when the payoff is constant for the entire final count interval.
fn conditional_count_pmf(
    pmf: &mut [f64],
    probabilities: impl Iterator<Item = Result<f64>>,
    survivors: bool,
) -> Result<usize> {
    pmf.fill(0.0);
    pmf[0] = 1.0;
    let last = pmf.len() - 1;
    let mut count = 0;
    let mut visits = 0;
    for p in probabilities {
        let pd = p?;
        // Keep the original default probability even when 1 - pd rounds to 1.
        let (p, stay) = if survivors {
            (1.0 - pd, pd)
        } else {
            (pd, 1.0 - pd)
        };
        count += 1;
        if p == 0.0 || last == 0 {
            continue;
        }
        visits += (count + 1).min(pmf.len());
        if count >= last {
            pmf[last] += pmf[last - 1] * p;
        }
        for k in (1..=count.min(last - 1)).rev() {
            pmf[k] = pmf[k] * stay + pmf[k - 1] * p;
        }
        pmf[0] *= stay;
    }
    require_mass(pmf, count)?;
    Ok(visits)
}

/// Apply the payoff to the actual common contractual weight, without normalizing.
fn count_expectation(
    pmf: &[f64],
    weight: f64,
    exposure: f64,
    payoff: PoolPayoff,
    survivor_pool: Option<usize>,
) -> Result<f64> {
    finstack_quant_core::math::summation::neumaier_sum(pmf.iter().enumerate().map(|(k, &mass)| {
        let defaults = survivor_pool.map_or(k, |n| n - k);
        mass * payoff.value(defaults as f64 * weight * exposure)
    }))
}

fn checked_heterogeneous_grid_points(
    weights: &[f64],
    exposures: &[f64],
    step: f64,
) -> Result<usize> {
    let count = weights.len();
    let max_grid_index: f64 = (0..count)
        .map(|i| (weights[i] * exposures[i] / step).ceil())
        .sum();
    if !max_grid_index.is_finite() {
        return Err(Error::Validation(
            "non-finite heterogeneous pool exposure".to_owned(),
        ));
    }
    checked_convolution_grid(count, max_grid_index)
}

/// Check conservative PMF storage and work before allocation or convolution.
fn checked_convolution_grid(count: usize, max_grid_index: f64) -> Result<usize> {
    if !max_grid_index.is_finite() || max_grid_index < 0.0 {
        return Err(Error::Validation(
            "non-finite or negative heterogeneous grid extent".to_owned(),
        ));
    }
    if max_grid_index.ceil() >= MAX_GRID_POINTS as f64 {
        return Err(Error::Validation(format!(
            "heterogeneous exact convolution grid is exceeding the limit of {MAX_GRID_POINTS} points"
        )));
    }
    let points = (max_grid_index.ceil() as usize)
        .checked_add(1)
        .ok_or_else(|| Error::Validation("heterogeneous grid size overflow".to_owned()))?;
    let work = count.checked_mul(points).ok_or_else(|| {
        Error::Validation("heterogeneous convolution work estimate overflow".to_owned())
    })?;
    if work > MAX_CONVOLUTION_WORK {
        return Err(Error::Validation(format!(
            "heterogeneous exact convolution requires up to {work} issuer-grid visits per factor evaluation, exceeding the limit of {MAX_CONVOLUTION_WORK}; reduce the positive-weight constituent count"
        )));
    }
    Ok(points)
}

/// Convolve a single issuer's loss contribution into the destination PMF buffer.
///
/// Reads the active prefix `src[..src_len]`, writes the new active prefix into
/// `dst[..returned_len]`, and zeros only what it touches in `dst` so the buffer
/// can be reused without reallocating between issuers.
///
/// `loss_exact = increment / step` is split into floor + frac bins to
/// preserve fractional loss contributions when the issuer's loss does not align
/// with the grid. Mass conservation: each input mass `m` is distributed as
/// `m*(1-p)` to no-default bin, `m*p*(1-frac)` to floor bin, `m*p*frac` to ceil
/// bin. Both shifts saturate at the absorbing cap bin.
#[inline]
fn accumulate_issuer_pmf(
    src: &[f64],
    src_len: usize,
    dst: &mut [f64],
    max_points: usize,
    increment: f64,
    step: f64,
    p: f64,
) -> usize {
    let loss_exact = increment / step;
    let loss_floor = loss_exact.floor() as usize;
    let frac = loss_exact - loss_floor as f64;

    let new_len = (src_len + loss_floor + 2).min(max_points).min(dst.len());

    // Zero only the active prefix that we're about to write.
    for slot in dst[..new_len].iter_mut() {
        *slot = 0.0;
    }

    for j in 0..src_len {
        let mass = src[j];
        if mass == 0.0 {
            continue;
        }

        dst[j] += mass * (1.0 - p);
        let j_floor = j + loss_floor;
        dst[j_floor.min(new_len - 1)] += mass * p * (1.0 - frac);
        if frac > 0.0 {
            dst[(j_floor + 1).min(new_len - 1)] += mass * p * frac;
        }
    }

    new_len
}

/// Average the payoff over a PMF where bin `i` represents loss `i * step`.
///
/// Uses Neumaier compensated summation to maintain accuracy when the PMF has
/// many bins (up to `MAX_GRID_POINTS`).
#[inline]
fn grid_expectation(pmf: &[f64], payoff: PoolPayoff, step: f64) -> Result<f64> {
    finstack_quant_core::math::summation::neumaier_sum(
        pmf.iter()
            .enumerate()
            .map(|(i, &mass)| mass * payoff.value(i as f64 * step)),
    )
}

#[cfg(test)]
mod work_limit_tests {
    use super::*;

    #[test]
    fn paired_caps_preserve_loss_and_reversed_recovery_strikes() {
        let pricer = CdsTranchePricer::gaussian();
        let pds = vec![0.25, 0.50];
        let marginals = pds
            .iter()
            .map(|&pd| pricer.copula_spec.prepare_marginal(pd).expect("valid PD"))
            .collect();
        let pool = PreparedHeterogeneousPool::new(marginals, pds, vec![0.5; 2], vec![0.5; 2]);
        // Independent Bernoulli enumeration gives masses 3/8, 4/8 and
        // 1/8 at amounts 0, 1/4 and 1/2 in each channel.
        for (strikes, expected) in [
            (
                [0.125, 0.875, 0.375, 0.625],
                [(0.078125, 0.1875), (0.171875, 0.1875)],
            ),
            (
                [0.625, 0.375, 0.875, 0.125],
                [(0.1875, 0.171875), (0.1875, 0.078125)],
            ),
        ] {
            let actual = pool
                .common_caps(&pricer, strikes, 0.0)
                .expect("independent counts");
            assert_eq!(actual, Some(expected));
        }
    }

    #[test]
    fn student_t_heterogeneous_caps_preserve_marginals_and_nested_defaults() {
        let spec = CopulaSpec::student_t(4.0).expect("valid Student-t");
        let pds = vec![0.001, 0.0001];
        let marginals = pds
            .iter()
            .map(|&pd| spec.prepare_marginal(pd).expect("valid PD"))
            .collect();
        let pool = PreparedHeterogeneousPool::new(marginals, pds, vec![0.4, 0.6], vec![0.50, 0.25]);
        let pricer = CdsTranchePricer::with_copula(spec).expect("Student-t pricer");
        let full = pool
            .expectation(&pricer, PoolPayoff::Cap(1.0), 0.3, PoolExposure::Loss)
            .expect("full pool");
        assert!((full - 0.000_245).abs() < 1e-16);
        let capped = pool
            .expectation(&pricer, PoolPayoff::Cap(0.30), 1.0, PoolExposure::Loss)
            .expect("perfect dependence");
        // First name alone defaults over U in (0.0001, 0.001]; below that both default.
        assert!((capped - 0.000_21).abs() < 1e-18);
    }

    #[test]
    fn capped_recursions_absorb_both_upper_splits_and_preserve_rare_defaults() {
        // One coin toss. Both 2.5-step offsets exceed the absorbing first bin.
        let mut grid = [0.0; 2];
        accumulate_issuer_pmf(&[1.0], 1, &mut grid, 2, 0.0025, 0.001, 0.375);
        assert_eq!(grid, [0.625, 0.375]);
        // The absorbing count is reached on either of two independent defaults.
        // P(X >= 1) is 1.9999999999999999e-17 rounded to binary64.
        let mut counts = [0.0; 2];
        conditional_count_pmf(&mut counts, [Ok(1e-17), Ok(1e-17)].into_iter(), false)
            .expect("rare events");
        assert_eq!(counts, [1.0, 2e-17]);
        // Only simultaneous defaults reach a 75–100% band with two
        // half-unit losses. The independent probability is 10^-34.
        conditional_count_pmf(&mut counts, [Ok(1e-17), Ok(1e-17)].into_iter(), true)
            .expect("survivor count");
        let rare = count_expectation(
            &counts,
            0.5,
            1.0,
            PoolPayoff::Band {
                attach_pct: 75.0,
                width_pct: 25.0,
            },
            Some(2),
        )
        .expect("last-loss tranche");
        assert!((rare - 1e-34).abs() < 1e-49);
        assert!(require_mass(&[0.3, 0.69], 1).is_err());
        assert!(require_mass(&[-0.1, 1.1], 1).is_err());
    }

    #[test]
    fn convolution_work_limit_checks_boundary_without_running_convolution() {
        // 100 * 50,000 visits is the configured budget; one extra grid point
        // must fail even though both grids fit the independent storage cap.
        assert_eq!(
            checked_convolution_grid(100, 49_998.0).expect("below work limit"),
            49_999
        );
        assert_eq!(
            checked_convolution_grid(100, 49_999.0).expect("at work limit"),
            50_000
        );
        assert!(checked_convolution_grid(100, 50_000.0).is_err());
        assert!(checked_convolution_grid(65_535, 65_535.0).is_err());
    }

    #[test]
    fn grouped_counts_respect_grid_work_and_storage_budgets() {
        let weights = [0.05; 20];
        let exposures = [
            0.4, 0.4, 0.4, 0.4, 0.4, 0.4, 0.4, 0.4, 0.4, 0.4, 0.6, 0.6, 0.6, 0.6, 0.6, 0.6, 0.6,
            0.6, 0.6, 0.6,
        ];
        // Two independent 11-state groups, requiring up to 473 visits.
        let groups = CountGroups::prepare(&weights, &exposures, 24).expect("within visit budget");
        assert_eq!(groups.states, 121);
        assert!(CountGroups::prepare(&weights, &exposures, 23).is_none());
        assert!(CountGroups::prepare(&weights, &exposures, usize::MAX).is_none());
        // 18 unique increments already exceed the state limit.
        assert!(
            CountGroups::prepare(
                &[0.05; 18],
                &[
                    0.1, 0.11, 0.12, 0.13, 0.14, 0.15, 0.16, 0.17, 0.18, 0.19, 0.2, 0.21, 0.22,
                    0.23, 0.24, 0.25, 0.26, 0.27
                ],
                10_000
            )
            .is_none()
        );
    }

    #[test]
    fn grouped_counts_match_exact_two_group_enumeration_at_one_node() {
        // The 20-name pool of the budget test above: weight 0.05 each, ten
        // names with exposure 0.4 and ten with 0.6, so a default adds 0.02 or
        // 0.03 of pool notional. Twenty names exceed the exact-subset limit
        // and the exposures differ, so the pool takes the grouped-count path.
        let pds = [
            0.01, 0.02, 0.03, 0.05, 0.08, 0.10, 0.15, 0.20, 0.25, 0.30, 0.02, 0.04, 0.06, 0.09,
            0.12, 0.16, 0.22, 0.28, 0.35, 0.45,
        ];
        let exposures = [
            0.4, 0.4, 0.4, 0.4, 0.4, 0.4, 0.4, 0.4, 0.4, 0.4, 0.6, 0.6, 0.6, 0.6, 0.6, 0.6, 0.6,
            0.6, 0.6, 0.6,
        ];
        let pricer = CdsTranchePricer::gaussian();
        let marginals = pds
            .iter()
            .map(|&pd| pricer.copula_spec.prepare_marginal(pd).expect("valid PD"))
            .collect();
        let pool = PreparedHeterogeneousPool::new(
            marginals,
            pds.to_vec(),
            vec![0.05; 20],
            exposures.to_vec(),
        );
        // At zero correlation the conditional law returns each authored
        // probability unchanged, so the node fixes the literals above.
        let node = pricer
            .copula_spec
            .prepare(0.0)
            .expect("independent law")
            .condition(&[0.0])
            .expect("finite factor");
        // Offline exact rational enumeration (Python `fractions`): the two
        // exact Poisson-binomial count laws K1, K2 of the ten-name groups,
        // then the sum over all 121 (k1, k2) of P(k1) P(k2) f(0.02 k1 + 0.03 k2).
        // A NumPy sum over all 2^20 default subsets agrees to 1e-16.
        //   f(L) = min(L, 0.07):                     0.057906768521456624028...
        //   f(L) = clamp((100 L - 3) / 4, 0, 1):     0.733182323489287922371...
        for (payoff, expected) in [
            (PoolPayoff::Cap(0.07), 0.057_906_768_521_456_62),
            (
                PoolPayoff::Band {
                    attach_pct: 3.0,
                    width_pct: 4.0,
                },
                0.733_182_323_489_287_9,
            ),
        ] {
            let actual = pool
                .with_conditional_payoff(&pricer, payoff, PoolExposure::Recovery, |value| {
                    value(&node)
                })
                .expect("grouped conditional expectation");
            assert!((actual - expected).abs() < 1e-13, "{actual} vs {expected}");
        }
    }

    #[test]
    fn convolution_work_estimate_rejects_overflow_and_invalid_extent() {
        assert!(checked_convolution_grid(usize::MAX, 1.0).is_err());
        for extent in [f64::INFINITY, f64::NAN, -1.0, MAX_GRID_POINTS as f64] {
            assert!(checked_convolution_grid(1, extent).is_err());
        }
    }
}

#[cfg(test)]
#[path = "../../../tests/performance/count.rs"]
mod count_tests;
