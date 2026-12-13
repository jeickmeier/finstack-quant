//! Constituent capped expectations by exact default counts, subsets or grid convolution.
use super::pool::PoolPayoff;
use super::pricer::{
    CdsTranchePricer, GRID_STEP, MAX_CONVOLUTION_WORK, MAX_GRID_POINTS, PoolExposure,
};
use finstack_quant_core::{Error, Result};
use finstack_quant_models::correlation::CopulaSpec;
use std::cell::RefCell;

pub(super) struct PreparedHeterogeneousPool {
    marginals: Vec<finstack_quant_models::correlation::PreparedMarginal>,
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
    /// Integrate the prepared constituent pool using a bounded count, subset
    /// or grid distribution at every factor node.
    pub(super) fn expectation(
        &self,
        pricer: &CdsTranchePricer,
        payoff: PoolPayoff,
        correlation: f64,
        exposure: PoolExposure,
    ) -> Result<f64> {
        let exposures = match exposure {
            PoolExposure::Loss => &self.loss_exposures,
            PoolExposure::Recovery => &self.recovery_exposures,
        };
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
        let maximum = finstack_quant_core::math::summation::neumaier_sum(
            weights.iter().zip(exposures).map(|(w, e)| w * e),
        )?;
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
        if correlation.to_bits() == 1.0_f64.to_bits()
            && matches!(pricer.copula_spec, CopulaSpec::StudentT { .. })
        {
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
        self.integrate_payoff(
            payoff,
            exposures,
            |i, node| pricer.conditional_pd(node, self.marginals[i]),
            |integrand| {
                pricer.integrate_factors(&self.marginals, correlation, &|factors| {
                    integrand(&law.condition(factors)?)
                })
            },
        )
    }

    /// Apply the conditional loss distribution under the requested factor integral.
    fn integrate_payoff<Node>(
        &self,
        payoff: PoolPayoff,
        exposures: &[f64],
        conditional_p: impl Fn(usize, &Node) -> Result<f64>,
        integrate: impl FnOnce(&dyn Fn(&Node) -> Result<f64>) -> Result<f64>,
    ) -> Result<f64> {
        let weights = &self.weights;
        let count = weights.len();
        let exact_states = u32::try_from(count)
            .ok()
            .and_then(|bits| 1_usize.checked_shl(bits))
            .filter(|&states| states <= MAX_GRID_POINTS);
        // Distinct-PD pools with identical contractual exposures need only the
        // default count. Exact equality is essential: even tiny exposure
        // differences belong to the original subset/grid algorithms. A zero
        // exposure retains its existing cheap path and resource behavior.
        if equal_positive_exposures(weights, &self.recovery_exposures) && exposures[0] != 0.0 {
            if exact_states.is_none() {
                // Preserve the existing heterogeneous resource failure before
                // replacing its grid with a smaller exact count distribution.
                let max_grid_index: f64 = (0..count)
                    .map(|i| (weights[i] * exposures[i] / GRID_STEP).ceil())
                    .sum();
                if !max_grid_index.is_finite() {
                    return Err(Error::Validation(
                        "non-finite heterogeneous pool exposure".to_owned(),
                    ));
                }
                checked_convolution_grid(count, max_grid_index)?;
            }
            let points = checked_count_points(count)?;
            let pmf = RefCell::new(vec![0.0; points]);
            return integrate(&|factors| {
                let mut pmf = pmf.borrow_mut();
                default_count_pmf(&mut pmf, (0..count).map(|i| conditional_p(i, factors)))?;
                count_expectation(&pmf, weights[0], exposures[0], payoff)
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
        let max_grid_index: f64 = (0..count)
            .map(|i| (weights[i] * exposures[i] / GRID_STEP).ceil())
            .sum();
        if !max_grid_index.is_finite() {
            return Err(Error::Validation(
                "non-finite heterogeneous pool exposure".to_owned(),
            ));
        }
        let max_points = checked_convolution_grid(count, max_grid_index)?;
        let buffers = RefCell::new((vec![0.0; max_points], vec![0.0; max_points]));
        integrate(&|factors| {
            let mut buffers = buffers.borrow_mut();
            let (first, second) = &mut *buffers;
            first[0] = 1.0;
            let mut len = 1;
            let mut in_first = true;
            for i in 0..count {
                let p = conditional_p(i, factors)?;
                len = if in_first {
                    accumulate_issuer_pmf(
                        first,
                        len,
                        second,
                        max_points,
                        weights[i],
                        exposures[i],
                        p,
                    )
                } else {
                    accumulate_issuer_pmf(
                        second,
                        len,
                        first,
                        max_points,
                        weights[i],
                        exposures[i],
                        p,
                    )
                };
                in_first = !in_first;
            }
            grid_expectation(
                if in_first {
                    &first[..len]
                } else {
                    &second[..len]
                },
                payoff,
            )
        })
    }

    #[cfg(test)]
    pub(super) fn conditional_capped(&self, cap: f64, exposure: PoolExposure) -> Result<f64> {
        let amounts = match exposure {
            PoolExposure::Loss => &self.loss_exposures,
            PoolExposure::Recovery => &self.recovery_exposures,
        };
        self.integrate_payoff(
            PoolPayoff::Cap(cap),
            amounts,
            |i, _| Ok(self.probabilities[i]),
            |payoff| payoff(&()),
        )
    }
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

/// Overwrite an N+1 scratch buffer with the exact Poisson-binomial PMF.
///
/// The caller supplies N valid conditional probabilities in issuer order.
/// Descending updates retain the previous issuer's coefficients in place;
/// each new endpoint is assigned before use, so scratch reuse needs no clear.
fn default_count_pmf(
    pmf: &mut [f64],
    probabilities: impl Iterator<Item = Result<f64>>,
) -> Result<()> {
    pmf[0] = 1.0;
    for (i, p) in probabilities.enumerate() {
        let p = p?;
        let survival = 1.0 - p;
        pmf[i + 1] = pmf[i] * p;
        for k in (1..=i).rev() {
            pmf[k] = pmf[k] * survival + pmf[k - 1] * p;
        }
        pmf[0] *= survival;
    }
    Ok(())
}

/// Apply the payoff to the actual common contractual weight, without normalizing.
fn count_expectation(pmf: &[f64], weight: f64, exposure: f64, payoff: PoolPayoff) -> Result<f64> {
    finstack_quant_core::math::summation::neumaier_sum(
        pmf.iter()
            .enumerate()
            .map(|(k, &mass)| mass * payoff.value(k as f64 * weight * exposure)),
    )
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
/// `loss_exact = weight * lgd / GRID_STEP` is split into floor + frac bins to
/// preserve fractional loss contributions when the issuer's loss does not align
/// with the grid. Mass conservation: each input mass `m` is distributed as
/// `m*(1-p)` to no-default bin, `m*p*(1-frac)` to floor bin, `m*p*frac` to ceil
/// bin (or floor if ceil is past the grid).
#[inline]
fn accumulate_issuer_pmf(
    src: &[f64],
    src_len: usize,
    dst: &mut [f64],
    max_points: usize,
    weight: f64,
    lgd: f64,
    p: f64,
) -> usize {
    let loss_exact = weight * lgd / GRID_STEP;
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

        if j < new_len {
            dst[j] += mass * (1.0 - p);
        }

        let j_floor = j + loss_floor;
        let j_ceil = j_floor + 1;

        if j_floor < new_len {
            dst[j_floor] += mass * p * (1.0 - frac);
        }
        if j_ceil < new_len && frac > 0.0 {
            dst[j_ceil] += mass * p * frac;
        } else if j_floor < new_len && frac > 0.0 {
            // Ceil falls off the grid; collapse the fractional piece into floor
            // to preserve total mass.
            dst[j_floor] += mass * p * frac;
        }
    }

    new_len
}

/// Average the payoff over a PMF where bin `i` represents loss `i * GRID_STEP`.
///
/// Uses Neumaier compensated summation to maintain accuracy when the PMF has
/// many bins (up to `MAX_GRID_POINTS`).
#[inline]
fn grid_expectation(pmf: &[f64], payoff: PoolPayoff) -> Result<f64> {
    finstack_quant_core::math::summation::neumaier_sum(
        pmf.iter()
            .enumerate()
            .map(|(i, &mass)| mass * payoff.value(i as f64 * GRID_STEP)),
    )
}

#[cfg(test)]
mod work_limit_tests {
    use super::*;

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
        assert!((full * 100_000_000.0 - 24_500.0).abs() < 1e-8);
        let capped = pool
            .expectation(&pricer, PoolPayoff::Cap(0.30), 1.0, PoolExposure::Loss)
            .expect("perfect dependence");
        // First name alone defaults over U in (0.0001, 0.001]; below that both default.
        assert!((capped - (0.0009 * 0.20 + 0.0001 * 0.30)).abs() < 1e-18);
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
