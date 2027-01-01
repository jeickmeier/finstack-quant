//! Regression policies: decision snapshots and least-squares continuation fits.

use super::build::*;
use super::engine::*;
use super::state::*;
use finstack_quant_core::{Error, Result};
use finstack_quant_models::monte_carlo::pricer::polynomial::{
    PolynomialDegree, StandardizedPolynomialPolicy,
};

#[derive(Clone)]
pub(super) struct DecisionSnapshot {
    pub(super) step: usize,
    pub(super) features: [f64; FEATURE_COUNT],
    pub(super) current_cash: f64,
    pub(super) hold_redemption: f64,
    pub(super) call: Option<f64>,
    pub(super) put: Option<f64>,
    pub(super) friction: f64,
    pub(super) a_to_next: f64,
    pub(super) b_to_next: f64,
}

impl DecisionSnapshot {
    pub(super) fn requires_policy(&self) -> bool {
        self.hold_redemption == 0.0 && (self.call.is_some() || self.put.is_some())
    }

    pub(super) fn exercise_value(&self, continuation_for_decision: f64, realized_hold: f64) -> f64 {
        self.resolve(continuation_for_decision, realized_hold)
            .amount
    }

    /// Exercise policy is evaluated exactly once. The same branch supplies
    /// both the realized payoff and any requested pricing observations.
    fn resolve(&self, continuation_for_decision: f64, realized_hold: f64) -> ResolvedDecision {
        let continuation_for_decision = if self.hold_redemption > 0.0 {
            self.hold_redemption
        } else {
            continuation_for_decision
        };
        let realized_hold = if self.hold_redemption > 0.0 {
            self.hold_redemption
        } else {
            realized_hold
        };
        let put_exercised = self.put.is_some_and(|put| put > continuation_for_decision);
        let decision_after_put = self.put.map_or(continuation_for_decision, |put| {
            continuation_for_decision.max(put)
        });
        let call = self.call.map(|price| CallComparison {
            price,
            threshold: price + self.friction,
            after_put: decision_after_put,
        });
        let (kind, amount) = if let Some(issuer) = &call
            && issuer.after_put > issuer.threshold
        {
            ("call", issuer.price)
        } else if put_exercised {
            ("put", self.put.unwrap_or(realized_hold))
        } else if self.hold_redemption > 0.0 {
            ("redemption", realized_hold)
        } else {
            ("hold", realized_hold)
        };
        ResolvedDecision {
            step: self.step,
            kind,
            amount,
            projected: continuation_for_decision,
            call,
            put: self.put,
        }
    }
}

pub(super) struct CallComparison {
    pub(super) price: f64,
    pub(super) threshold: f64,
    pub(super) after_put: f64,
}

pub(super) struct ResolvedDecision {
    pub(super) step: usize,
    pub(super) kind: &'static str,
    pub(super) amount: f64,
    pub(super) projected: f64,
    pub(super) call: Option<CallComparison>,
    pub(super) put: Option<f64>,
}

#[derive(Clone)]
pub(super) struct PathRecord {
    pub(super) snapshots: Vec<DecisionSnapshot>,
}

pub(super) type RegressionPolicy = StandardizedPolynomialPolicy<FEATURE_COUNT>;

pub(super) fn fit_make_whole_policies(
    run: TrainingRun<'_>,
    template: &ReplayTemplate,
    simulated_paths: usize,
) -> Result<Vec<RegressionPolicy>> {
    if template.make_whole_claims.is_empty() {
        return Ok(Vec::new());
    }
    let (config, terms) = (run.config, run.terms);
    let boundaries = training_boundaries(template, simulated_paths)?;
    let checkpoints = build_training_checkpoints(
        run,
        template,
        simulated_paths,
        &boundaries,
        MAKE_WHOLE_BASE_ID_OFFSET,
    )?;
    let mut policies = vec![None; template.make_whole_claims.len()];
    let mut carried_reference_values =
        vec![vec![0.0; simulated_paths]; template.make_whole_bases.len()];
    for block_index in (0..boundaries.len() - 1).rev() {
        let low = boundaries[block_index];
        let high = boundaries[block_index + 1];
        let owned = high - low;
        let claim_indices = template
            .make_whole_claims
            .iter()
            .enumerate()
            .filter(|(_, claim)| low <= claim.decision_index && claim.decision_index < high)
            .map(|(index, _)| index)
            .collect::<Vec<_>>();
        let mut features = claim_indices
            .iter()
            .map(|_| Vec::with_capacity(simulated_paths))
            .collect::<Vec<_>>();
        let mut responses = claim_indices
            .iter()
            .map(|_| Vec::with_capacity(simulated_paths))
            .collect::<Vec<_>>();
        let mut buffers_by_local = vec![Vec::new(); owned];
        for (buffer_index, &claim_index) in claim_indices.iter().enumerate() {
            let local = template.make_whole_claims[claim_index].decision_index - low;
            buffers_by_local[local].push(buffer_index);
        }

        let low_step = template.decision_steps[low];
        let high_step = template.decision_steps[high];
        let mut local_at_step = vec![None; high_step - low_step];
        for local in 0..owned {
            local_at_step[template.decision_steps[low + local] - low_step] = Some(local);
        }
        let carried = &carried_reference_values;
        let claim_indices = claim_indices.as_slice();
        let buffers_by_local = buffers_by_local.as_slice();
        let local_at_step = local_at_step.as_slice();
        let block_checkpoints = &checkpoints[block_index];
        let paths = map_paths(simulated_paths, Vec::new, |sampled, physical| {
            let (path_index, antithetic) = physical_path_identity(physical, config.antithetic);
            let record = template.replay_block(
                run,
                (MAKE_WHOLE_BASE_ID_OFFSET + path_index, antithetic),
                &block_checkpoints[physical],
                (low, high),
                None,
                sampled,
            )?;
            let mut values = Vec::with_capacity(template.make_whole_bases.len());
            let mut samples = Vec::new();
            for (basis_index, basis) in template.make_whole_bases.iter().enumerate() {
                let mut value = carried[basis_index][physical];
                for step in (low_step..high_step).rev() {
                    let next_state = terms.step_state(&record.step_states, low_step, step + 1);
                    let redemption = if template.redemption_step == Some(step + 1) {
                        next_state.outstanding
                    } else {
                        0.0
                    };
                    let factor = path_state(sampled, step)?;
                    value = factor.departing()?.discount_to_next
                        * basis.interval_adjustments[step]
                        * (next_state.reference_cash + redemption + value);
                    if let Some(local) = local_at_step[step - low_step] {
                        for &buffer_index in &buffers_by_local[local] {
                            let claim = &template.make_whole_claims[claim_indices[buffer_index]];
                            if claim.basis_index != basis_index {
                                continue;
                            }
                            let reference_features = record.snapshots[local].features;
                            samples.push((buffer_index, reference_features, value));
                        }
                    }
                }
                values.push(value);
            }
            Ok((values, samples))
        })?;
        for (physical, (values, samples)) in paths.into_iter().enumerate() {
            for (basis_index, value) in values.into_iter().enumerate() {
                carried_reference_values[basis_index][physical] = value;
            }
            for (buffer_index, reference_features, value) in samples {
                features[buffer_index].push(reference_features);
                responses[buffer_index].push(value);
            }
        }
        for (buffer_index, &claim_index) in claim_indices.iter().enumerate() {
            let decision = template.make_whole_claims[claim_index].decision_index;
            let active = active_factors(
                run,
                template.decision_steps[decision],
                true,
                &features[buffer_index],
                config.paths,
            );
            policies[claim_index] = Some(fit_policy(
                &active,
                config.paths,
                &features[buffer_index],
                &responses[buffer_index],
            )?);
        }
    }
    policies
        .into_iter()
        .enumerate()
        .map(|(index, policy)| {
            policy.ok_or_else(|| {
                Error::Internal(format!(
                    "bond hazard LSMC did not fit make-whole claim {index}"
                ))
            })
        })
        .collect()
}

pub(super) fn fit_policies(
    run: TrainingRun<'_>,
    template: &ReplayTemplate,
    simulated_paths: usize,
    make_whole_policies: &[RegressionPolicy],
) -> Result<Vec<Option<RegressionPolicy>>> {
    let config = run.config;
    let decisions = template.decision_steps.len();
    let last = decisions.checked_sub(1).ok_or_else(|| {
        Error::Internal("bond hazard LSMC replay produced no decision snapshots".into())
    })?;
    let boundaries = training_boundaries(template, simulated_paths)?;
    let checkpoints = build_training_checkpoints(
        run,
        template,
        simulated_paths,
        &boundaries,
        TRAINING_BASE_ID_OFFSET,
    )?;
    let mut policies = vec![None; decisions];
    let mut values = vec![0.0; simulated_paths];
    for block_index in (0..boundaries.len() - 1).rev() {
        let low = boundaries[block_index];
        let high = boundaries[block_index + 1];
        let owned = high - low;
        let capacity = simulated_paths.checked_mul(owned).ok_or_else(|| {
            Error::Validation("bond hazard LSMC block snapshot count overflow".to_string())
        })?;
        let mut block_snapshots = Vec::with_capacity(capacity);
        let block_checkpoints = checkpoints.get(block_index).ok_or_else(|| {
            Error::Internal("bond hazard LSMC block checkpoint boundary is missing".into())
        })?;
        if block_checkpoints.len() != simulated_paths {
            return Err(Error::Internal(
                "bond hazard LSMC block checkpoint count is inconsistent".into(),
            ));
        }
        let records = map_paths(simulated_paths, Vec::new, |sampled, physical| {
            let (path_index, antithetic) = physical_path_identity(physical, config.antithetic);
            template.replay_block(
                run,
                (TRAINING_BASE_ID_OFFSET + path_index, antithetic),
                &block_checkpoints[physical],
                (low, high),
                Some(make_whole_policies),
                sampled,
            )
        })?;
        for (physical, record) in records.into_iter().enumerate() {
            if record.snapshots.len() != owned {
                return Err(Error::Internal(
                    "bond hazard LSMC block snapshot count is inconsistent".into(),
                ));
            }
            if high == last {
                let terminal = record.terminal.ok_or_else(|| {
                    Error::Internal("bond hazard LSMC final block has no terminal snapshot".into())
                })?;
                values[physical] = terminal.current_cash
                    + terminal.exercise_value(terminal.hold_redemption, terminal.hold_redemption);
            } else if record.terminal.is_some() {
                return Err(Error::Internal(
                    "bond hazard LSMC non-terminal block produced a terminal snapshot".into(),
                ));
            }
            block_snapshots.extend(record.snapshots);
        }
        for local in (0..owned).rev() {
            let decision = low + local;
            let realized = (0..simulated_paths)
                .map(|physical| {
                    let snapshot = &block_snapshots[physical * owned + local];
                    snapshot.a_to_next * values[physical] + snapshot.b_to_next
                })
                .collect::<Vec<_>>();
            let requires_policy =
                block_requires_policy(&block_snapshots, simulated_paths, owned, local)?;
            if requires_policy {
                let features = (0..simulated_paths)
                    .map(|physical| block_snapshots[physical * owned + local].features)
                    .collect::<Vec<_>>();
                let active = active_factors(
                    run,
                    template.decision_steps[decision],
                    false,
                    &features,
                    config.paths,
                );
                let policy = fit_policy(&active, config.paths, &features, &realized)?;
                for physical in 0..simulated_paths {
                    let snapshot = &block_snapshots[physical * owned + local];
                    values[physical] = snapshot.current_cash
                        + snapshot.exercise_value(
                            policy.predict(&snapshot.features)?,
                            realized[physical],
                        );
                }
                policies[decision] = Some(policy);
            } else {
                for physical in 0..simulated_paths {
                    let snapshot = &block_snapshots[physical * owned + local];
                    values[physical] = snapshot.current_cash
                        + snapshot.exercise_value(realized[physical], realized[physical]);
                }
            }
        }
    }
    Ok(policies)
}

pub(super) fn block_requires_policy(
    snapshots: &[DecisionSnapshot],
    simulated_paths: usize,
    decisions_in_block: usize,
    local_decision: usize,
) -> Result<bool> {
    for physical in 0..simulated_paths {
        let index = physical
            .checked_mul(decisions_in_block)
            .and_then(|offset| offset.checked_add(local_decision))
            .ok_or_else(|| Error::Internal("bond hazard LSMC block index overflow".into()))?;
        let snapshot = snapshots.get(index).ok_or_else(|| {
            Error::Internal("bond hazard LSMC block snapshot is missing for a training path".into())
        })?;
        if snapshot.requires_policy() {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(super) fn value_with_policy(
    path: &PathRecord,
    policies: &[Option<RegressionPolicy>],
    mut observations: Option<&mut Vec<ResolvedDecision>>,
) -> Result<f64> {
    if path.snapshots.len() != policies.len() || path.snapshots.is_empty() {
        return Err(Error::Internal(
            "bond hazard LSMC pricing replay does not match the trained decision grid".into(),
        ));
    }
    let last = path.snapshots.len() - 1;
    let terminal = &path.snapshots[last];
    let resolved = terminal.resolve(terminal.hold_redemption, terminal.hold_redemption);
    let mut value = terminal.current_cash + resolved.amount;
    if let Some(out) = observations.as_deref_mut() {
        out.push(resolved);
    }
    for decision in (0..last).rev() {
        let snapshot = &path.snapshots[decision];
        let continuation = snapshot.a_to_next * value + snapshot.b_to_next;
        let projected = if snapshot.requires_policy() {
            let policy = policies[decision].as_ref().ok_or_else(|| {
                Error::Internal(format!(
                    "bond hazard LSMC has no fitted policy for exercise decision {decision}"
                ))
            })?;
            policy.predict(&snapshot.features)?
        } else {
            continuation
        };
        let resolved = snapshot.resolve(projected, continuation);
        value = snapshot.current_cash + resolved.amount;
        if let Some(out) = observations.as_deref_mut() {
            if resolved.kind != "hold" {
                // This earlier exercise cancels already evaluated later rights.
                out.clear();
            }
            out.push(resolved);
        }
    }
    Ok(value)
}

// Select active stochastic lattice coordinates (`0`: rate, `1`: hazard) and
// genuinely path-varying state factors `[2..FEATURE_COUNT]` (outstanding
// principal, locked floating coupon, accrued cash/PIK, cumulative return-floor
// distributions) for continuation regression (VALUATIONS-BONDS-07 §4).
//
// Make-whole reference claims are rate-marginal (never use credit `1`), and
// constant/degenerate features across training paths are excluded automatically
// so vanilla fixed bonds keep the exact minimal `[0, 1]` basis.
fn active_factors(
    run: TrainingRun<'_>,
    step: usize,
    benchmark: bool,
    features: &[[f64; FEATURE_COUNT]],
    groups: usize,
) -> Vec<usize> {
    let model = run.tree.get_config();
    let mut active = Vec::with_capacity(FEATURE_COUNT);
    if step > 0 && model.rate_vol > 0. {
        active.push(0);
    }
    if step > 0 && !benchmark && model.hazard_vol > 0. {
        active.push(1);
    }
    if step > 0 && !features.is_empty() {
        // Maintain orthonormal basis vectors for `[1, active_features]` to screen
        // out state features that are constant or linearly dependent on already
        // selected coordinates before constructing the degree-2 design matrix.
        let n = features.len();
        let inv_sqrt_n = 1.0 / (n as f64).sqrt();
        let mut basis: Vec<Vec<f64>> = vec![vec![inv_sqrt_n; n]];
        let project_orth = |col_idx: usize, basis: &[Vec<f64>]| -> Option<(Vec<f64>, f64)> {
            let mut v: Vec<f64> = features.iter().map(|row| row[col_idx]).collect();
            if v.iter().any(|x| !x.is_finite()) {
                return None;
            }
            let raw_norm = v.iter().map(|x| x * x).sum::<f64>().sqrt();
            if raw_norm <= 1e-12 {
                return None;
            }
            for q in basis {
                let dot: f64 = v.iter().zip(q.iter()).map(|(a, b)| a * b).sum();
                for (vi, qi) in v.iter_mut().zip(q.iter()) {
                    *vi -= dot * qi;
                }
            }
            let orth_norm = v.iter().map(|x| x * x).sum::<f64>().sqrt();
            let rel = orth_norm / raw_norm;
            if rel <= 1e-4 {
                return None;
            }
            for vi in &mut v {
                *vi /= orth_norm;
            }
            Some((v, rel))
        };
        for &idx in &active {
            if let Some((q, _)) = project_orth(idx, &basis) {
                basis.push(q);
            }
        }
        let state_indices: &[usize] = if benchmark { &[2] } else { &[2, 3, 4, 5, 6, 7] };
        for &idx in state_indices {
            let candidate_len = active.len() + 1;
            let candidate_cols = (candidate_len + 1) * (candidate_len + 2) / 2;
            if groups < candidate_cols.max(2) {
                break;
            }
            if let Some((q, _)) = project_orth(idx, &basis) {
                active.push(idx);
                basis.push(q);
            }
        }
    }
    active
}

pub(super) fn fit_policy(
    active: &[usize],
    groups: usize,
    features: &[[f64; FEATURE_COUNT]],
    responses: &[f64],
) -> Result<RegressionPolicy> {
    let degree = if active.is_empty() {
        PolynomialDegree::Intercept
    } else {
        PolynomialDegree::Quadratic
    };
    let columns = (active.len() + 1) * (active.len() + 2) / 2;
    if groups < columns.max(2) {
        return Err(Error::Validation(format!(
            "bond regression requires at least {} independent groups",
            columns.max(2)
        )));
    }
    match RegressionPolicy::fit(features, responses, active, degree, 1e-10, 100) {
        Ok(policy) => Ok(policy),
        Err(err) if active.iter().any(|&idx| idx >= 2) => {
            // If quadratic/cross terms among augmented state features are
            // rank-deficient, fall back to the core stochastic lattice factors
            // without weakening the 1e-10 conditioning tolerance.
            let core: Vec<usize> = active.iter().copied().filter(|&idx| idx < 2).collect();
            let core_degree = if core.is_empty() {
                PolynomialDegree::Intercept
            } else {
                PolynomialDegree::Quadratic
            };
            RegressionPolicy::fit(features, responses, &core, core_degree, 1e-10, 100)
                .map_err(|_| err)
        }
        Err(err) => Err(err),
    }
}
