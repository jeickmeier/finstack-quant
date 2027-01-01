//! Least-squares Monte Carlo engine for option-bearing credit-risky bonds.

use super::observations::{PricingPath, recorder};
use super::policy::*;
use super::state::*;
use crate::bond::Bond;
use crate::rates_credit::{CreditFactor, report_spread_factor};
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::math::stats::OnlineStats;
use finstack_quant_core::{Error, Result};
use finstack_quant_models::capture::{CapturedPath, PathRecorder, publish, update_tree};
use finstack_quant_models::monte_carlo::results::MoneyEstimate;
use finstack_quant_models::monte_carlo::seed::derive_seed;
use finstack_quant_models::trees::tree_framework::LatticeSpread;
use finstack_quant_models::trees::two_factor_rates_credit::RatesCreditTree;
use finstack_quant_valuations_core::instruments::pricing::monte_carlo::MAX_MC_PATHS;

thread_local! {
    static ESTIMATOR_CAPTURE: std::cell::RefCell<Option<Vec<f64>>> =
        const { std::cell::RefCell::new(None) };
}

/// Summary of a paired per-estimator LSMC difference `up[i] - down[i]`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct PairedLsmcDifference {
    /// Sample mean of the matched estimator differences.
    pub(crate) mean: f64,
    /// Two-sided 95% Student-t confidence-interval half-width of the paired differences.
    pub(crate) ci_half_width: f64,
}

/// Capture per-estimator logical-draw values produced inside `f` without
/// changing pricer trait signatures (VALUATIONS-BONDS-18 §6).
pub(crate) fn capture_estimators<T>(
    f: impl FnOnce() -> Result<T>,
) -> Result<(T, Option<Vec<f64>>)> {
    struct Guard(Option<Vec<f64>>);
    impl Drop for Guard {
        fn drop(&mut self) {
            ESTIMATOR_CAPTURE.with(|slot| {
                *slot.borrow_mut() = self.0.take();
            });
        }
    }
    let previous = ESTIMATOR_CAPTURE.with(|slot| slot.replace(Some(Vec::new())));
    let mut guard = Guard(previous);
    let result = f();
    let captured = ESTIMATOR_CAPTURE.with(|slot| slot.replace(guard.0.take()));
    let value = result?;
    Ok((value, captured.filter(|vals| !vals.is_empty())))
}

/// Compute the paired per-estimator difference `scale * (up[i] - down[i])` and
/// its exact 95% Student-t confidence-interval half-width.
pub(crate) fn paired_difference(
    up: &[f64],
    down: &[f64],
    scale: f64,
    target_ci_half_width: Option<f64>,
    label: &str,
) -> Result<PairedLsmcDifference> {
    if up.len() != down.len() || up.len() < 2 {
        return Err(Error::Validation(format!(
            "{label}: paired LSMC estimators require matching lengths >= 2 (got {} vs {})",
            up.len(),
            down.len()
        )));
    }
    let mut stats = OnlineStats::new();
    for (&u, &d) in up.iter().zip(down.iter()) {
        stats.update((u - d) * scale)?;
    }
    let mean = stats.get_mean()?.ok_or_else(|| {
        Error::Validation(format!(
            "{label}: could not compute mean for paired LSMC difference"
        ))
    })?;
    let ci_half_width = stats.get_ci_half_width(0.05)?.ok_or_else(|| {
        Error::Validation(format!(
            "{label}: could not compute Student-t 95% CI half-width for paired LSMC difference"
        ))
    })?;
    if !mean.is_finite() || !ci_half_width.is_finite() {
        return Err(Error::Validation(format!(
            "{label}: paired LSMC difference produced non-finite estimate (mean={mean}, ci={ci_half_width})"
        )));
    }
    if let Some(target) = target_ci_half_width
        && ci_half_width > target
    {
        return Err(Error::Validation(format!(
            "{label}: paired LSMC 95% Student-t CI half-width {ci_half_width} exceeds target {target}"
        )));
    }
    Ok(PairedLsmcDifference {
        mean,
        ci_half_width,
    })
}

pub(super) const TRAINING_DOMAIN: &str = "bond_hazard_lsmc_training";
pub(super) const MAKE_WHOLE_TRAINING_DOMAIN: &str = "bond_hazard_lsmc_make_whole_training";
pub(super) const PRICING_DOMAIN: &str = "bond_hazard_lsmc_pricing";
/// Reserved Philox logical base-ID offsets keeping benchmark (make-whole)
/// training, continuation training, and pricing streams strictly disjoint
/// per VALUATIONS-BONDS-07 §7 (`0` benchmark, `10M` continuation, `20M` pricing).
pub(super) const MAKE_WHOLE_BASE_ID_OFFSET: u64 = 0;
pub(super) const TRAINING_BASE_ID_OFFSET: u64 = 10_000_000;
pub(super) const PRICING_BASE_ID_OFFSET: u64 = 20_000_000;
pub(super) const FEATURE_COUNT: usize = 8;
/// Decision snapshots one training block may hold before training is split into
/// checkpointed blocks. A few exercise dates fit in one block, which needs no
/// checkpoint pass and so samples every training path once instead of twice.
pub(super) const MAX_BLOCK_SNAPSHOTS: usize = 1 << 20;

/// Runtime controls for bond LSMC.
#[derive(Debug, Clone, Copy)]
pub(crate) struct BondLsmcConfig {
    /// Independent estimators sampled exactly in each stage; at least two are
    /// required to estimate sampling uncertainty. Each estimator uses two
    /// physical factor paths when `antithetic` is true.
    pub(crate) paths: usize,
    /// Whether consecutive factor paths form one antithetic estimator.
    pub(crate) antithetic: bool,
    /// Root seed used only as a caller-visible reproducibility input.
    pub(crate) seed: u64,
    /// Spread over the short rate: the whole OAS under
    /// [`CreditFactor::Spread`], else a spread on top of default losses.
    pub(crate) oas: LatticeSpread,
    /// Meaning of the tree's second factor.
    pub(crate) credit_factor: CreditFactor,
    /// Optional required final 95% confidence-interval half-width in currency units.
    pub(crate) target_ci_half_width: Option<f64>,
}

impl BondLsmcConfig {
    /// Resolve explicit bond-owned Monte Carlo controls with no embedded
    /// defaults (VALUATIONS-BONDS-07 §7).
    ///
    /// Requires explicit `mc_paths` in `2..=10_000_000`, explicit
    /// `mc_antithetic`, and explicit `mc_seed_scenario`.
    pub(crate) fn for_bond(
        bond: &Bond,
        oas: LatticeSpread,
        credit_factor: CreditFactor,
    ) -> Result<Self> {
        let model = &bond.instrument_pricing_overrides.model_config;
        let paths = model.mc_paths.ok_or_else(|| {
            Error::Validation(format!(
                "Bond '{}' hazard LSMC requires explicit instrument_pricing_overrides.model_config.mc_paths \
                 in 2..={MAX_MC_PATHS} (VALUATIONS-BONDS-07 §7)",
                bond.id.as_str()
            ))
        })?;
        if !(2..=MAX_MC_PATHS).contains(&paths) {
            return Err(Error::Validation(format!(
                "Bond '{}' hazard LSMC mc_paths must be in 2..={MAX_MC_PATHS}, got {paths}",
                bond.id.as_str()
            )));
        }
        let antithetic = model.mc_antithetic.ok_or_else(|| {
            Error::Validation(format!(
                "Bond '{}' hazard LSMC requires explicit instrument_pricing_overrides.model_config.mc_antithetic \
                 (VALUATIONS-BONDS-07 §7)",
                bond.id.as_str()
            ))
        })?;
        let scenario = model.mc_seed_scenario.as_deref().ok_or_else(|| {
            Error::Validation(format!(
                "Bond '{}' hazard LSMC requires explicit instrument_pricing_overrides.model_config.mc_seed_scenario \
                 (VALUATIONS-BONDS-07 §7)",
                bond.id.as_str()
            ))
        })?;
        let config = Self {
            paths,
            antithetic,
            seed: derive_seed(&bond.id, scenario),
            oas,
            credit_factor,
            target_ci_half_width: model.mc_target_ci_half_width,
        };
        config.validate()?;
        Ok(config)
    }

    /// Independent exercise, make-whole and valuation domains, in that order.
    pub(super) fn stage_seeds(self, bond: &Bond) -> Result<[u64; 3]> {
        let train_seed = mix_seed(self.seed, derive_seed(&bond.id, TRAINING_DOMAIN));
        let make_whole_seed =
            mix_seed(self.seed, derive_seed(&bond.id, MAKE_WHOLE_TRAINING_DOMAIN));
        let pricing_seed = mix_seed(self.seed, derive_seed(&bond.id, PRICING_DOMAIN));
        if train_seed == pricing_seed
            || train_seed == make_whole_seed
            || make_whole_seed == pricing_seed
        {
            return Err(Error::Internal(
                "bond hazard LSMC seed domains collided".into(),
            ));
        }
        Ok([train_seed, make_whole_seed, pricing_seed])
    }

    pub(super) fn validate(self) -> Result<()> {
        if self.paths < 2 {
            return Err(Error::Validation(
                "bond hazard LSMC requires at least two independent pricing estimators".to_string(),
            ));
        }
        if !self.oas.bp.is_finite() {
            return Err(Error::Validation(format!(
                "bond hazard LSMC OAS must be finite, got {}",
                self.oas.bp
            )));
        }
        if self
            .target_ci_half_width
            .is_some_and(|target| !target.is_finite() || target <= 0.0)
        {
            return Err(Error::Validation(format!(
                "bond hazard LSMC target 95% CI half-width must be positive and finite, got {:?}",
                self.target_ci_half_width
            )));
        }
        Ok(())
    }
}

/// Price estimate plus stage-level simulation diagnostics.
#[derive(Debug, Clone)]
pub(crate) struct BondLsmcResult {
    /// Price, standard error, and 95% confidence interval. The standard error
    /// is the sampling uncertainty of the estimate under the frozen fitted
    /// policy; it excludes regression, time-grid, and model error.
    pub(crate) estimate: MoneyEstimate,
    /// Unique independent estimator identities in exercise-policy training.
    pub(crate) training_paths: usize,
    /// Unique primary plus antithetic physical paths in exercise-policy training.
    pub(crate) training_simulated_paths: usize,
    /// Unique independent estimator identities in make-whole training.
    pub(crate) make_whole_training_paths: usize,
    /// Unique primary plus antithetic physical paths in make-whole training.
    pub(crate) make_whole_training_simulated_paths: usize,
    /// Unique primary plus antithetic physical paths in out-of-sample pricing.
    pub(crate) pricing_simulated_paths: usize,
    /// Root seed used to derive independent training and pricing streams.
    pub(crate) seed: u64,
    /// Calibrated simulation times in ACT/365F year fractions.
    pub(crate) time_grid: Vec<f64>,
}

/// Fit an exercise policy and value it on an independent factor-path stream.
///
/// # Arguments
///
/// * `tree` - Rates-credit lattice calibrated for the scenario.
/// * `bond` - Contract whose coupon resets and exercise rights are replayed.
/// * `market` - Scenario curves and fixing histories used by the replay.
/// * `as_of` - Valuation date at the root of the lattice.
/// * `config` - Pricing path budget, sampling controls and OAS in basis points.
/// * `schedule` - Scenario schedule used to determine the lattice horizon.
pub(crate) fn price_bond_lsmc(
    tree: &RatesCreditTree,
    bond: &Bond,
    market: &MarketContext,
    as_of: Date,
    config: &BondLsmcConfig,
    schedule: &finstack_quant_cashflows::builder::CashFlowSchedule,
) -> Result<BondLsmcResult> {
    simulate(tree, bond, market, as_of, config, schedule, true)
}

/// [`price_bond_lsmc`] for a holder who keeps the bond through `as_of`: rights
/// exercisable on that date are withheld. The OAS search solves on this value.
pub(crate) fn price_bond_lsmc_held_today(
    tree: &RatesCreditTree,
    bond: &Bond,
    market: &MarketContext,
    as_of: Date,
    config: &BondLsmcConfig,
    schedule: &finstack_quant_cashflows::builder::CashFlowSchedule,
) -> Result<BondLsmcResult> {
    simulate(tree, bond, market, as_of, config, schedule, false)
}

fn simulate(
    tree: &RatesCreditTree,
    bond: &Bond,
    market: &MarketContext,
    as_of: Date,
    config: &BondLsmcConfig,
    schedule: &finstack_quant_cashflows::builder::CashFlowSchedule,
    exercise_today: bool,
) -> Result<BondLsmcResult> {
    config.validate()?;
    if bond.has_exercise_rights() && bond.has_custom_cashflows() {
        return Err(Error::Validation(format!(
            "Bond '{}' cannot use custom cashflows with rates-credit LSMC options because the custom schedule does not preserve the contractual reset, accrual, PIK, and exercise-state decomposition",
            bond.id.as_str()
        )));
    }
    let mut template = ReplayTemplate::new(tree, bond, market, as_of, schedule)?;
    if !exercise_today && let Some(today) = template.exercise.first_mut() {
        today.clear();
    }
    let [train_seed, make_whole_seed, pricing_seed] = config.stage_seeds(bond)?;

    let pricing_estimators = config.paths;
    let pricing_simulated_paths = simulated_path_count(pricing_estimators, config.antithetic)?;
    let currency = bond.notional.currency();
    // Keep the replay output transient even for a streamed all-path export.
    // Long daily grids use fewer concurrent paths than short maturities.
    let batch = if finstack_quant_models::capture::path_request().is_some() {
        (65_536 / template.times.len())
            .clamp(1, 256)
            .min(pricing_estimators)
    } else {
        pricing_estimators
    };
    let mut capture = recorder(
        config,
        tree,
        currency,
        pricing_simulated_paths,
        pricing_seed,
        batch,
    )?;
    tree.capture_topology()?;
    update_tree(|data| {
        data.basis = Some(if config.credit_factor == CreditFactor::Spread {
            let step = template.times[1] - template.times[0];
            report_spread_factor(data, |short_rate| {
                let shift = config.oas.shift(short_rate?).ok()?;
                Some((-shift * step).exp())
            });
            "calibrated short rate; discount factors include the bond's spread".into()
        } else {
            "calibrated factors before OAS and recovery".into()
        });
    });
    let needs_training = template.exercise.iter().any(|entries| !entries.is_empty());
    let training_estimators = usize::from(needs_training) * config.paths;
    let training_simulated_paths = if needs_training {
        simulated_path_count(training_estimators, config.antithetic)?
    } else {
        0
    };
    let make_whole_training_paths =
        usize::from(!template.make_whole_claims.is_empty()) * config.paths;
    let make_whole_training_simulated_paths = if make_whole_training_paths > 0 {
        simulated_path_count(make_whole_training_paths, config.antithetic)?
    } else {
        0
    };
    let terms = ReplayTerms::new(&template, tree, bond, config)?;
    let make_whole_policies = fit_make_whole_policies(
        TrainingRun {
            tree,
            bond,
            config,
            seed: make_whole_seed,
            terms: &terms,
        },
        &template,
        make_whole_training_simulated_paths,
    )?;
    let policies = if needs_training {
        fit_policies(
            TrainingRun {
                tree,
                bond,
                config,
                seed: train_seed,
                terms: &terms,
            },
            &template,
            training_simulated_paths,
            &make_whole_policies,
        )?
    } else {
        vec![None; template.decision_steps.len()]
    };

    // Pricing estimators are independent: each draws its own factor path
    // stream, and they are folded into the statistics in path order, so the
    // estimate is bit-identical to a serial run.
    let make_whole_policies = make_whole_policies.as_slice();
    let policies = policies.as_slice();
    let template = &template;
    let terms = &terms;
    let mut stats = OnlineStats::new();
    let legs = if config.antithetic { 2 } else { 1 };
    for start in (0..pricing_estimators).step_by(batch) {
        let estimators = map_paths(
            batch.min(pricing_estimators - start),
            || (Vec::new(), ReplayBuffers::default()),
            |(sampled, buffers), offset| {
                let group = start + offset;
                let mut selected = Vec::new();
                let mut price_leg = |reflected| -> Result<f64> {
                    let id = legs * group + usize::from(reflected);
                    let request = capture
                        .as_ref()
                        .filter(|rec| rec.includes(id))
                        .map(PathRecorder::request);
                    tree.sample_path_into(
                        pricing_seed,
                        PRICING_BASE_ID_OFFSET + group as u64,
                        reflected,
                        sampled,
                    )?;
                    buffers.floating_cash = request
                        .is_some_and(|request| request.cashflows && !template.floating.is_empty())
                        .then(Vec::new);
                    let record = template.replay(
                        bond,
                        sampled,
                        Some(make_whole_policies),
                        terms,
                        buffers,
                    )?;
                    let mut decisions = Vec::new();
                    let amount =
                        value_with_policy(&record, policies, request.map(|_| &mut decisions))?;
                    if let Some(request) = request {
                        let mut path = CapturedPath::new(id);
                        if config.antithetic {
                            path.pair(group, reflected);
                        }
                        path.pv = amount;
                        selected.push(
                            PricingPath {
                                request,
                                template,
                                terms,
                                states: sampled,
                                buffers,
                                currency,
                            }
                            .record(path, decisions),
                        );
                    }
                    Ok(amount)
                };
                let primary = price_leg(false)?;
                let value = if config.antithetic {
                    0.5 * (primary + price_leg(true)?)
                } else {
                    primary
                };
                Ok((value, selected))
            },
        )?;
        for (value, selected) in estimators {
            stats.update(value)?;
            ESTIMATOR_CAPTURE.with(|slot| {
                if let Some(buf) = slot.borrow_mut().as_mut() {
                    buf.push(value);
                }
            });
            for result in selected {
                if let Some(rec) = capture.as_mut() {
                    match result {
                        Ok(path) => rec.push(path),
                        Err(error) => rec.fail(error.to_string()),
                    }
                }
            }
        }
    }

    if let Some(target) = config.target_ci_half_width {
        let actual = stats.get_ci_half_width(0.05)?.unwrap_or(f64::NAN);
        if !actual.is_finite() || actual > target {
            return Err(Error::Validation(format!(
                "Bond '{}' hazard LSMC exhausted its fixed budget of {} independent pricing estimators with 95% CI half-width {actual}, above target {target}",
                bond.id.as_str(),
                pricing_estimators
            )));
        }
    }
    let estimate = finstack_quant_models::monte_carlo::estimate::Estimate::from_stats(&stats)?
        .with_num_simulated_paths(pricing_simulated_paths);
    if let Some(rec) = capture {
        publish(rec.finish());
    }
    Ok(BondLsmcResult {
        estimate: MoneyEstimate::from_estimate(estimate, bond.notional.currency())?,
        training_paths: training_estimators,
        training_simulated_paths,
        make_whole_training_paths,
        make_whole_training_simulated_paths,
        pricing_simulated_paths,
        seed: config.seed,
        time_grid: tree.time_grid()?.to_vec(),
    })
}

/// Run `work` for each path index, in parallel where the target allows, and
/// return the results in path order, so consumers fold them exactly as a serial
/// loop would. The lowest-indexed failure is the one reported.
pub(super) fn map_paths<T: Send, S>(
    paths: usize,
    init: impl Fn() -> S + Send + Sync,
    work: impl Fn(&mut S, usize) -> Result<T> + Send + Sync,
) -> Result<Vec<T>> {
    finstack_quant_core::parallel::try_map_ordered_init(0..paths, init, work)
}

pub(super) fn simulated_path_count(estimators: usize, antithetic: bool) -> Result<usize> {
    if antithetic {
        estimators.checked_mul(2).ok_or_else(|| {
            Error::Validation("bond hazard LSMC factor-path count overflow".to_string())
        })
    } else {
        Ok(estimators)
    }
}

/// Decisions per training block: `⌈√D⌉` for `D` decision transitions.
///
/// Training stores one factor/product checkpoint per path at each block
/// boundary and replays paths within a block, so `√D` balances checkpoint
/// storage (`D / block` boundaries) against replay length per block.
pub(super) fn training_block_len(decision_count: usize) -> usize {
    ((decision_count.max(1) as f64).sqrt().ceil() as usize).max(1)
}

pub(super) fn training_boundaries(
    template: &ReplayTemplate,
    simulated_paths: usize,
) -> Result<Vec<usize>> {
    let transitions = template
        .decision_steps
        .len()
        .checked_sub(1)
        .ok_or_else(|| {
            Error::Internal("bond hazard LSMC requires at least one decision transition".into())
        })?;
    let block_len = if transitions.saturating_mul(simulated_paths) <= MAX_BLOCK_SNAPSHOTS {
        transitions.max(1)
    } else {
        training_block_len(transitions)
    };
    let mut boundaries = Vec::with_capacity(transitions.div_ceil(block_len) + 1);
    boundaries.push(0);
    let mut decision = 0;
    while decision < transitions {
        decision = (decision + block_len).min(transitions);
        boundaries.push(decision);
    }
    Ok(boundaries)
}

/// Inputs shared by every training replay of one regression fit: the factor
/// tree, the bond and its LSMC config, the fit's path-stream seed and the
/// replay terms.
#[derive(Clone, Copy)]
pub(super) struct TrainingRun<'a> {
    pub(super) tree: &'a RatesCreditTree,
    pub(super) bond: &'a Bond,
    pub(super) config: &'a BondLsmcConfig,
    pub(super) seed: u64,
    pub(super) terms: &'a ReplayTerms,
}

pub(super) fn build_training_checkpoints(
    run: TrainingRun<'_>,
    template: &ReplayTemplate,
    simulated_paths: usize,
    boundaries: &[usize],
    base_id_offset: u64,
) -> Result<Vec<Vec<TrainingCheckpoint>>> {
    let TrainingRun {
        tree,
        bond,
        config,
        seed,
        terms,
    } = run;
    if let [0, _] = boundaries {
        let product = ReplayCursor::new(template)?.checkpoint();
        let roots = (0..simulated_paths)
            .map(|physical| {
                let (path_index, leg) = physical_path_identity(physical, config.antithetic);
                Ok(TrainingCheckpoint {
                    factor: tree.root_checkpoint(seed, base_id_offset + path_index, leg)?,
                    product: product.clone(),
                })
            })
            .collect::<Result<Vec<_>>>()?;
        return Ok(vec![roots, Vec::new()]);
    }
    let per_path = map_paths(simulated_paths, Vec::new, |sampled, physical| {
        let (path_index, antithetic) = physical_path_identity(physical, config.antithetic);
        tree.sample_path_into(seed, base_id_offset + path_index, antithetic, sampled)?;
        let mut cursor = ReplayCursor::new(template)?;
        let mut captured = Vec::with_capacity(boundaries.len());
        let mut boundary_index = 0_usize;
        for step in 0..template.times.len() {
            while boundary_index < boundaries.len()
                && template.decision_steps[boundaries[boundary_index]] == step
            {
                let prefix_step = step.saturating_sub(template.max_rate_history_steps);
                let factor = sampled.get(prefix_step).ok_or_else(|| {
                    Error::Internal(
                        "bond hazard LSMC checkpoint prefix is outside sampled path".into(),
                    )
                })?;
                captured.push(TrainingCheckpoint {
                    factor: factor.checkpoint()?,
                    product: cursor.checkpoint(),
                });
                boundary_index += 1;
            }
            terms.advance(&mut cursor, template, bond, sampled, step)?;
        }
        if boundary_index != boundaries.len() {
            return Err(Error::Internal(
                "bond hazard LSMC failed to capture every training boundary".into(),
            ));
        }
        Ok(captured)
    })?;
    let mut checkpoints = boundaries
        .iter()
        .map(|_| Vec::with_capacity(simulated_paths))
        .collect::<Vec<_>>();
    for captured in per_path {
        for (boundary, checkpoint) in checkpoints.iter_mut().zip(captured) {
            boundary.push(checkpoint);
        }
    }
    Ok(checkpoints)
}

pub(super) fn physical_path_identity(physical: usize, antithetic: bool) -> (u64, bool) {
    if antithetic {
        ((physical / 2) as u64, physical % 2 == 1)
    } else {
        (physical as u64, false)
    }
}

#[inline]
fn mix_seed(left: u64, right: u64) -> u64 {
    left.rotate_left(17) ^ right.wrapping_mul(0x9e37_79b9_7f4a_7c15)
}
