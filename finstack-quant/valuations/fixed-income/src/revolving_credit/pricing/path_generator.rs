//! Three-factor Monte Carlo path generation for revolving credit facilities.
//!
//! Generates correlated paths for utilization, interest rates, and credit spreads
//! using the existing `CreditLineProcess` infrastructure.
//!
//! # Variance Reduction
//!
//! Supports antithetic variance reduction when enabled via
//! `instrument_pricing_overrides.model_config.mc_antithetic`. Each independent
//! estimator then simulates its path and the mirror with negated random
//! variates, typically reducing variance by ~50% for smooth payoff functions.
//!
//! Literal constant spreads and checked CIR dynamics are distinct laws.
//! CIR paths may reach zero and carry no artificial minimum spread.

use finstack_quant_core::Result;
use finstack_quant_core::dates::{Date, DayCount, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;

use finstack_quant_core::math::time_grid::TimeGrid;
use finstack_quant_models::capture::{CapturedPath, PathRecorder};
use finstack_quant_models::monte_carlo::discretization::credit_line::CreditLineDiscretization;
use finstack_quant_models::monte_carlo::process::credit_line::{
    CreditLineProcess, CreditLineProcessParams, CreditSpreadParams, InterestRateSpec,
    UtilizationParams,
};
use finstack_quant_models::monte_carlo::results::RunMetadata;
use finstack_quant_models::monte_carlo::rng::philox::PhiloxRng;
use finstack_quant_models::monte_carlo::traits::{
    ProcessMetadata, RandomStream, StochasticProcess,
};
use finstack_quant_models::rates::clock::model_time;
use finstack_quant_models::rates::hull_white::HullWhiteParams;
use finstack_quant_models::rates::hw1f::FittedHullWhite;

use crate::revolving_credit::cashflow_engine::ThreeFactorPathData;
use crate::revolving_credit::types::{
    CreditSpreadProcessSpec, InterestRateProcessSpec, McConfig, OveradvancePolicy, RevolvingCredit,
    RevolvingCreditMcRun, StochasticUtilizationSpec, UtilizationProcess,
};
use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_core::money::Money;
use rust_decimal::Decimal;

/// Effective model, market and dates for a single simulation.
pub(super) struct ThreeFactorRun<'a> {
    pub stoch_spec: &'a StochasticUtilizationSpec,
    pub run: &'a RevolvingCreditMcRun,
    pub mc_config: &'a McConfig,
    pub facility: &'a RevolvingCredit,
    pub market: &'a MarketContext,
    pub payment_dates: &'a [Date],
    pub as_of: Date,
}

/// The contractual pricing input is required on every leg. An additional
/// refined trajectory exists only for physical IDs selected for state capture.
pub(super) struct GeneratedPath {
    pub contractual: ThreeFactorPathData,
    pub selected: Option<Box<CapturedPath>>,
}

/// Generate one bounded batch of independent estimators at a time.
/// The invoking thread receives adjacent antithetic pairs in physical ID order.
///
/// # Arguments
///
/// * `inputs` - Market, process settings, estimator count and contractual observation dates.
/// * `recorder` - Optional diagnostic sink, populated on the calling thread.
/// * `visit` - Consumes the batch before the following one is generated.
pub(super) fn visit_three_factor_paths(
    inputs: ThreeFactorRun<'_>,
    mut recorder: Option<&mut PathRecorder>,
    mut visit: impl FnMut(Vec<GeneratedPath>, Option<&mut PathRecorder>) -> Result<()>,
) -> Result<()> {
    let ThreeFactorRun {
        stoch_spec,
        run,
        mc_config,
        facility,
        market,
        payment_dates,
        as_of,
    } = inputs;
    if run.num_paths < 2 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "stochastic revolving-credit pricing requires at least 2 independent \
             estimators (instrument_pricing_overrides.model_config.mc_paths; a single \
             estimator has no variance estimate), got {}",
            run.num_paths
        )));
    }

    // Simulation time runs on the ACT/365F model clock (the clock the rate and
    // credit processes are calibrated on); accrual keeps the facility day count.
    mc_config.validate()?;
    let day_count = crate::revolving_credit::MC_CLOCK_DAY_COUNT;
    let simulation_anchor = as_of.max(facility.issue_date);
    let UtilizationProcess::MeanReverting {
        theta,
        kappa,
        sigma,
        spread_sensitivity,
    } = &stoch_spec.utilization_process;
    let util_params = UtilizationParams::new(*kappa, *theta, *sigma)?
        .with_spread_sensitivity(*spread_sensitivity)?;
    let disc_curve = market.get_discount(facility.discount_curve_id.as_str())?;
    let mut fitted_model = None;
    let interest_rate_spec = match &facility.rate {
        RateSpec::Fixed { rate } => InterestRateSpec::Fixed {
            rate: rate.as_f64(),
        },
        RateSpec::Floating(spec) => {
            let overnight =
                crate::revolving_credit::schedule_projection::resolved_overnight_compounding(spec)?;
            if overnight.is_some()
                && matches!(
                    &mc_config.interest_rate_process,
                    Some(InterestRateProcessSpec::HullWhite1F { hw1f_sigma: sigma, .. }) if *sigma > 0.0
                )
            {
                return Err(finstack_quant_core::Error::Validation(
                    "Overnight RFR revolving-credit facilities cannot be priced with \
                     stochastic Hull-White rates: the path generator records short \
                     rates only on payment dates, not the daily fixing path required \
                     to compound an overnight coupon. Use a term index, set \
                     hull_white_1f.hw1f_sigma to 0, or price overnight facilities on the \
                     static forward curve."
                        .to_string(),
                ));
            }
            match &mc_config.interest_rate_process {
                Some(InterestRateProcessSpec::HullWhite1F {
                    hw1f_mean_reversion: kappa,
                    hw1f_sigma: sigma,
                    ..
                }) => {
                    // The fitted rate and bank share the same innovation, including
                    // the deterministic limit. Its centered state starts at zero.
                    let hw = HullWhiteParams::constant(*kappa, *sigma)?;
                    let model = FittedHullWhite::new(hw, disc_curve, as_of)?;
                    let rate = model.get_initial_rate()?;
                    fitted_model = Some(model);
                    InterestRateSpec::Fixed { rate }
                }
                None => {
                    let fwd = market.get_forward(spec.get_forward_curve_id()?.as_str())?;
                    // A forward-starting facility has no index dynamics before
                    // commitment. Bind the anchor observation at both nodes.
                    let mut times = vec![];
                    let mut rates = vec![];
                    for date in [as_of, simulation_anchor].into_iter().chain(
                        payment_dates
                            .iter()
                            .copied()
                            .filter(|&date| date > simulation_anchor),
                    ) {
                        let node = model_time(as_of, date);
                        if times.last() == Some(&node) {
                            continue;
                        }
                        let source = fwd.day_count().signed_year_fraction(
                            fwd.base_date(),
                            date.max(simulation_anchor),
                            DayCountContext::default(),
                        )?;
                        times.push(node);
                        rates.push(fwd.instantaneous_forward(source)?);
                    }
                    InterestRateSpec::DeterministicForward { times, rates }
                }
            }
        }
    };
    let credit_spread_params =
        build_credit_spread_params(mc_config, facility, market, simulation_anchor)?;

    // Reject malformed rate specifications before any path is simulated: the
    // discretization indexes rate knots by position, so a mismatched or
    // non-monotone curve must fail here rather than panic (or silently price
    // a zero rate) mid-simulation.
    interest_rate_spec.validate()?;

    // Create 3-factor process with correlation
    let mut process_params =
        CreditLineProcessParams::new(util_params, interest_rate_spec, credit_spread_params);

    if let Some(corr_matrix) = &mc_config.correlation_matrix {
        process_params = process_params.with_correlation(*corr_matrix);
    } else if let Some(rho) = mc_config.util_credit_corr {
        // Documented 2-factor shorthand: utilization–credit correlation ρ
        // with the rate factor uncorrelated. The field must be applied here,
        // never accepted-then-ignored.
        process_params =
            process_params.with_correlation([[1.0, 0.0, rho], [0.0, 1.0, 0.0], [rho, 0.0, 1.0]]);
    }

    let process = CreditLineProcess::new(process_params);

    let raw_time_points = dates_to_times(payment_dates, facility.issue_date, day_count)?;
    let obs_times: Vec<_> = payment_dates
        .iter()
        .map(|&d| model_time(as_of, d))
        .collect();
    let num_initial = obs_times.partition_point(|&t| t <= 0.0);
    let facility_start = model_time(as_of, facility.issue_date);
    let mut times = vec![0.0, model_time(as_of, simulation_anchor)];
    times.extend(obs_times.iter().copied().filter(|&t| t > 0.0));
    let mut discount_dates = vec![];
    if fitted_model.is_some() {
        use crate::revolving_credit::schedule_projection::build_payment_periods;
        discount_dates.push(as_of);
        discount_dates.extend(payment_dates.iter().copied());
        discount_dates.extend(super::unified::RevolvingCreditPricer::build_recovery_grid(
            facility,
            simulation_anchor,
            Some(payment_dates),
        )?);
        discount_dates.extend(
            facility
                .scheduled_fees_after(as_of)
                .into_iter()
                .map(|(d, _)| d),
        );
        if facility.issue_date > as_of {
            discount_dates.push(facility.issue_date);
        }
        for period in build_payment_periods(facility)? {
            discount_dates.push(period.get_payment_date());
        }
        discount_dates.retain(|d| *d >= as_of);
        discount_dates.sort_unstable();
        discount_dates.dedup();
        times.extend(discount_dates.iter().map(|&d| model_time(as_of, d)));
    }
    times.sort_unstable_by(f64::total_cmp);
    times.dedup();
    // `payment_dates` is already weekly-refined onto exact civil dates by
    // `build_refined_observation_dates` (Record 11 §3), so every simulation
    // step is retained without discarding intermediate states.
    let time_grid = TimeGrid::from_times(times)?;
    let intervals = fitted_model
        .as_ref()
        .map(|m| m.prepare_grid(&time_grid))
        .transpose()?;
    if payment_dates.windows(2).any(|pair| pair[1] <= pair[0]) {
        return Err(finstack_quant_core::Error::Validation(
            "revolving-credit payment_dates must be strictly increasing".into(),
        ));
    }
    let obs_indices = obs_times
        .iter()
        .map(|t| time_grid.get_index(t.max(0.0)))
        .collect::<Result<Vec<_>>>()?;
    let discount_indices = discount_dates
        .iter()
        .map(|&d| time_grid.get_index(model_time(as_of, d)))
        .collect::<Result<Vec<_>>>()?;

    let mut disc = CreditLineDiscretization::new(process.correlation())?;

    let num_paths = run.num_paths;
    let num_steps = time_grid.get_num_steps();
    let num_factors = process.num_factors() + usize::from(fitted_model.is_some());
    // Utilization is drawn over the commitment in force at the anchor.
    let initial_utilization = facility.utilization_at(simulation_anchor);
    let initial_state = process.get_params().initial_state(initial_utilization)?;
    process.validate_initial_state(&initial_state)?;
    disc.bind_grid(&process, &time_grid)?;
    let num_payment_dates = payment_dates.len();
    let ccy = facility.commitment.currency();
    // Precompute incoming/post-phase contractual limits and LC balances at each
    // observation node so phased funding updates follow Record 11 §2 exactly:
    // map receiving candidate to incoming terms, cap by incoming available
    // capacity, then apply any coincident limit/LC step and reset latent
    // utilization to `D / C_new` for the next interval.
    let node_terms: Vec<(Money, Money, Money)> = payment_dates
        .iter()
        .map(|&date| {
            Ok((
                facility.commitment_at(date),
                facility.effective_limit_at(date),
                facility.lc_outstanding_at(date)?,
            ))
        })
        .collect::<Result<Vec<_>>>()?;

    let seed = run.seed;
    let use_antithetic = run.antithetic;
    // Bound transient trajectories independently of the sample size. Cap
    // batches by both estimator count and the number of dated observations.
    let capture_states = recorder.as_ref().is_some_and(|r| r.request().states);
    let batch_knots = if capture_states {
        num_payment_dates.max(time_grid.get_times().len())
    } else {
        num_payment_dates
    };
    let chunk_size = (65_536 / batch_knots.max(1)).clamp(1, 256).min(num_paths);
    if let Some(recorder) = recorder.as_deref_mut() {
        let count = recorder.dataset_mut().num_paths_total;
        // The two series have different origins. Include both opening points
        // and every refined interval in the fixed-storage admission check.
        let knots = if capture_states {
            num_payment_dates.saturating_add(time_grid.get_times().len())
        } else {
            num_payment_dates
        };
        recorder
            .request()
            .storage_bytes(count, knots.saturating_sub(1), 3, true)?;
        let metadata = process.metadata();
        let dataset = recorder.dataset_mut();
        dataset.as_of = Some(as_of);
        dataset.parameters = metadata.parameters;
        dataset.correlation = metadata.correlation;
        // The credit-line step supplies the correlated shock. For fitted
        // rates its constant placeholder is overwritten on every interval.
        let params = &mut dataset.parameters;
        params.insert("normals_per_step".into(), num_factors as f64);
        params.insert("model_days_per_year".into(), 365.0);
        if let (
            Some(_),
            Some(InterestRateProcessSpec::HullWhite1F {
                hw1f_mean_reversion,
                hw1f_sigma,
                ..
            }),
        ) = (&fitted_model, &mc_config.interest_rate_process)
        {
            params.remove("rate_fixed");
            params.insert("rate_type".into(), 1.0);
            params.insert("rate_kappa".into(), *hw1f_mean_reversion);
            params.insert("rate_sigma".into(), *hw1f_sigma);
            params.insert("rate_initial".into(), initial_state[1]);
        } else if let InterestRateSpec::DeterministicForward { times, rates } =
            &process.get_params().interest_rate
        {
            for (i, (&time, &rate)) in times.iter().zip(rates).enumerate() {
                params.insert(format!("rate_time_{i}"), time);
                params.insert(format!("rate_forward_{i}"), rate);
            }
        }
        dataset.factors[1].name = match process.get_params().interest_rate {
            InterestRateSpec::DeterministicForward { .. } => "forward_rate",
            InterestRateSpec::Fixed { .. } if fitted_model.is_none() => "fixed_rate",
            _ => "short_rate",
        }
        .into();
        for (descriptor, unit) in dataset
            .factors
            .iter_mut()
            .zip(["fraction", "decimal", "decimal"])
        {
            descriptor.unit = unit.into();
        }
        if capture_states {
            dataset.simulation_factors.clone_from(&dataset.factors);
        }
        dataset.run = (num_steps > 0).then_some(RunMetadata {
            times: time_grid.get_times().to_vec(),
            seed: Some(seed),
            use_parallel: cfg!(not(target_arch = "wasm32")),
            antithetic: use_antithetic,
            chunk_size,
            num_steps,
        });
    }

    // Simulate one path from its flat `num_steps × num_factors` normal draws
    // (step-major), negated when `sign` is -1 for the antithetic partner.
    let simulate_path = |z_path: &[f64],
                         sign: f64,
                         z_step: &mut [f64],
                         state: &mut [f64],
                         mut selected: Option<Box<CapturedPath>>|
     -> Result<GeneratedPath> {
        state.copy_from_slice(&initial_state);
        // The pricing schedule observes the contractual dates only.
        let mut utilization_path = Vec::with_capacity(num_payment_dates);
        let mut short_rate_path = Vec::with_capacity(num_payment_dates);
        let mut credit_spread_path = Vec::with_capacity(num_payment_dates);

        // Record the t₀ state for every payment date at/before as_of (at
        // least the first). Pre-anchor observations record the t₀ state.
        let mut held_drawn = facility.drawn;
        for _ in 0..num_initial {
            let (commit, limit, lc) = node_terms[num_initial.saturating_sub(1)];
            let avail = limit.checked_sum_exact([lc.checked_neg()])?;
            if held_drawn.amount_decimal() > avail.amount_decimal() {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "RevolvingCredit anchor balance {} plus LC {} exceeds effective limit {}",
                    held_drawn, lc, limit
                )));
            }
            state[0] = if commit.amount_decimal() > Decimal::ZERO {
                held_drawn.amount() / commit.amount()
            } else {
                0.0
            };
            utilization_path.push(state[0]);
            short_rate_path.push(state[1]);
            credit_spread_path.push(state[2]);
        }

        if let Some(path) = &mut selected {
            path.simulation_times = time_grid.get_times().to_vec();
            path.simulation_states = Vec::with_capacity(3 * path.simulation_times.len());
            path.simulation_states.extend_from_slice(state);
        }
        let mut centered_rate = 0.0;
        let mut log_bank = 0.0;
        let mut discounts = Vec::with_capacity(discount_dates.len());
        if !discount_dates.is_empty() {
            discounts.push((as_of, 1.0));
        }
        for i in 0..num_steps {
            let t = time_grid.get_time(i)?;
            let end = time_grid.get_time(i + 1)?;
            for (dst, src) in z_step
                .iter_mut()
                .zip(&z_path[i * num_factors..(i + 1) * num_factors])
            {
                *dst = sign * src;
            }
            let z_rate = if t >= facility_start {
                // For fitted paths the kernel's fixed placeholder never
                // consumes the separate Hull–White centered state.
                if intervals.is_some() {
                    state[1] = initial_state[1];
                }
                disc.step_with_rate_shock(&process, t, end, state, &z_step[..3])
                    .map_err(|err| {
                        finstack_quant_core::Error::Validation(format!(
                            "credit-line interval {i}: {err}"
                        ))
                    })?
            } else {
                // Before commitment only the dated interest-rate model is active.
                z_step[1]
            };
            if let Some(steps) = &intervals {
                let (next, increment) = steps[i]
                    .advance(centered_rate, z_rate, z_step[3])
                    .map_err(|err| {
                        finstack_quant_core::Error::Validation(format!(
                            "joint rate and bank interval {i}: {err}"
                        ))
                    })?;
                centered_rate = next;
                state[1] = steps[i].short_rate(next);
                log_bank += increment;
                if !state[1].is_finite() || !log_bank.is_finite() {
                    return Err(finstack_quant_core::Error::Internal(format!(
                        "unrepresentable short rate or bank at interval {i}"
                    )));
                }
                if discount_indices.get(discounts.len()) == Some(&(i + 1)) {
                    let df = (-log_bank).exp();
                    if !df.is_finite() || df <= 0.0 {
                        return Err(finstack_quant_core::Error::Internal(
                            "revolving-credit bank discount out of range".into(),
                        ));
                    }
                    discounts.push((discount_dates[discounts.len()], df));
                }
            }
            if obs_indices.get(utilization_path.len()) == Some(&(i + 1)) {
                let idx = utilization_path.len();
                let obs_date = payment_dates[idx];
                if obs_date > simulation_anchor && obs_date < facility.maturity {
                    let prev_idx = idx.saturating_sub(1);
                    let (in_commit, in_limit, in_lc) = node_terms[prev_idx];
                    let in_avail = in_limit.checked_sum_exact([in_lc.checked_neg()])?;
                    let cand_drawn = if in_commit.amount_decimal() > Decimal::ZERO {
                        let raw = in_commit.checked_mul_f64(state[0])?;
                        if raw.amount_decimal() > in_avail.amount_decimal() {
                            in_avail
                        } else {
                            raw
                        }
                    } else {
                        Money::zero(ccy)
                    };
                    let (new_commit, new_limit, new_lc) = node_terms[idx];
                    if new_lc.amount_decimal() > new_limit.amount_decimal() {
                        return Err(finstack_quant_core::Error::Validation(format!(
                            "RevolvingCredit '{}': LC outstanding {} exceeds effective limit {} \
                             on {obs_date}",
                            facility.id, new_lc, new_limit
                        )));
                    }
                    let new_avail = new_limit.checked_sum_exact([new_lc.checked_neg()])?;
                    held_drawn = if cand_drawn.amount_decimal() > new_avail.amount_decimal() {
                        match facility.overadvance_policy {
                            OveradvancePolicy::Error => {
                                return Err(finstack_quant_core::Error::Validation(format!(
                                    "RevolvingCredit '{}': balance {} plus LC {} exceeds \
                                     effective limit {} on {obs_date}",
                                    facility.id, cand_drawn, new_lc, new_limit
                                )));
                            }
                            OveradvancePolicy::AutoPaydown => new_avail,
                        }
                    } else {
                        cand_drawn
                    };
                    state[0] = if new_commit.amount_decimal() > Decimal::ZERO {
                        held_drawn.amount() / new_commit.amount()
                    } else {
                        0.0
                    };
                } else {
                    // On anchor or on/after maturity, hold dollars fixed (closing
                    // phase suppresses discretionary modeled updates; Record 11 §2).
                    let (commit, _, _) = node_terms[idx];
                    state[0] = if commit.amount_decimal() > Decimal::ZERO {
                        (held_drawn.amount() / commit.amount()).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                }
                utilization_path.push(state[0]);
                short_rate_path.push(state[1]);
                credit_spread_path.push(state[2]);
            }
            if let Some(path) = &mut selected {
                path.simulation_states.extend_from_slice(state);
            }
        }

        Ok(GeneratedPath {
            selected,
            contractual: ThreeFactorPathData {
                utilization_path,
                short_rate_path,
                credit_spread_path,
                time_points: raw_time_points.clone(),
                payment_dates: payment_dates.to_vec(),
                bank_discounts: fitted_model.as_ref().map(|_| discounts),
            },
        })
    };

    // Parallel Philox path generation. Each estimator draws from its own
    // Philox substream (`stream_id = iter_idx`), so the path at index `i`
    // does not depend on which thread generates it and results are
    // bit-identical across thread counts. An antithetic estimator yields
    // the path and its negated partner.
    let paths_per_iteration = if use_antithetic { 2 } else { 1 };
    let num_iterations = num_paths;

    struct WorkerScratch {
        z_path: Vec<f64>,
        z_step: Vec<f64>,
        state: Vec<f64>,
    }

    let generate_iteration =
        |scratch: &mut WorkerScratch, iter_idx: usize, sink: Option<&PathRecorder>| {
            let mut rng = PhiloxRng::with_stream(seed, iter_idx as u64);
            // Step-major, one factor block per step: the same draw order as
            // filling one `num_factors` block per step.
            for (i, block) in scratch.z_path.chunks_mut(num_factors).enumerate() {
                rng.fill_std_normals(block).map_err(|err| {
                    finstack_quant_core::Error::Validation(format!(
                        "estimator {iter_idx}, shared draw at interval {i}: {err}"
                    ))
                })?;
            }
            [1.0, -1.0][..paths_per_iteration]
                .iter()
                .enumerate()
                .map(|(leg, &sign)| {
                    let id = iter_idx * paths_per_iteration + leg;
                    let selected = (capture_states && sink.is_some_and(|s| s.includes(id)))
                        .then(|| Box::new(CapturedPath::new(id)));
                    simulate_path(
                        &scratch.z_path,
                        sign,
                        &mut scratch.z_step,
                        &mut scratch.state,
                        selected,
                    )
                    .map_err(|err| {
                        finstack_quant_core::Error::Validation(format!(
                            "estimator {iter_idx}, leg {leg}: {err}"
                        ))
                    })
                })
                .collect::<Result<Vec<_>>>()
        };

    for start in (0..num_iterations).step_by(chunk_size) {
        let end = start.saturating_add(chunk_size).min(num_iterations);
        let chunk = finstack_quant_core::parallel::try_map_ordered_init(
            start..end,
            || WorkerScratch {
                z_path: vec![0.0; num_steps * num_factors],
                z_step: vec![0.0; num_factors],
                state: vec![0.0; initial_state.len()],
            },
            |scratch, id| generate_iteration(scratch, id, recorder.as_deref()),
        )?;
        visit(
            chunk.into_iter().flatten().collect(),
            recorder.as_deref_mut(),
        )?;
    }
    Ok(())
}

/// Credit-spread process parameters for one facility.
///
/// Market-anchored spreads start at loss given default times the hazard
/// immediately after `simulation_anchor`. The CIR mean level fits the
/// integrated hazard over the selected tenor. Explicit CIR and literal
/// constant levels are used as supplied.
///
/// # Arguments
///
/// * `mc_config` - Facility Monte Carlo configuration carrying the spread process.
/// * `facility` - Facility supplying recovery and maturity for the anchoring.
/// * `market` - Supplies the named ACT/365F hazard curve for anchored specs.
/// * `simulation_anchor` - Later of valuation and commitment, on or after
///   the hazard curve's base date.
#[doc(hidden)]
pub fn build_credit_spread_params(
    mc_config: &McConfig,
    facility: &RevolvingCredit,
    market: &MarketContext,
    simulation_anchor: Date,
) -> Result<CreditSpreadParams> {
    match &mc_config.credit_spread_process {
        CreditSpreadProcessSpec::Cir {
            kappa,
            theta,
            sigma,
            initial,
        } => CreditSpreadParams::new(*kappa, *theta, *sigma, *initial),
        CreditSpreadProcessSpec::Constant(spread) => CreditSpreadParams::constant(*spread),
        CreditSpreadProcessSpec::MarketAnchored {
            credit_curve_id,
            kappa,
            implied_vol,
            tenor_years,
        } => {
            if simulation_anchor >= facility.maturity {
                return Err(finstack_quant_core::Error::Validation(
                    "market-anchored revolving credit requires a simulation anchor before legal maturity".into(),
                ));
            }
            // Anchor both the initial state and the target average hazard at
            // the simulation date. Using the curve's first segment here would
            // reintroduce elapsed credit history for seasoned facilities.
            let hazard = market.get_hazard(credit_curve_id.as_str())?;
            if hazard.day_count() != crate::revolving_credit::MC_CLOCK_DAY_COUNT {
                return Err(finstack_quant_core::Error::Validation(
                    "market-anchored revolving credit requires an ACT/365F hazard curve".into(),
                ));
            }
            if simulation_anchor < hazard.base_date() {
                return Err(finstack_quant_core::Error::Validation(
                    "revolving-credit simulation anchor precedes the hazard curve base date".into(),
                ));
            }
            let source_time = |date| {
                hazard.day_count().year_fraction(
                    hazard.source_base_date(),
                    date,
                    hazard.day_count_context(),
                )
            };
            // A positive-time knot quotes the ending cell. Conditioning
            // makes the first live cell the right limit at the new origin.
            let lambda0 = hazard.condition(simulation_anchor)?.hazard_rate(0.0)?;
            let start = source_time(simulation_anchor)?;
            let remaining = source_time(facility.maturity)? - start;
            let (integral, t) = if let Some(tenor) = *tenor_years {
                if !tenor.is_finite() || tenor <= 0.0 {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "market-anchored tenor_years must be finite and positive, got {tenor}"
                    )));
                }
                // Record 11 §6: do not silently cap tenor_years at remaining maturity.
                if tenor > remaining + 1e-12 {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "market-anchored tenor_years ({tenor}) exceeds remaining time to legal \
                         maturity ({remaining})"
                    )));
                }
                let a = start - source_time(hazard.base_date())?;
                let b = a + tenor;
                (hazard.integrated_hazard(a, b)?, tenor)
            } else {
                (
                    hazard.integrated_hazard_between_dates(simulation_anchor, facility.maturity)?,
                    remaining,
                )
            };
            finstack_quant_core::validation::validate_f64_positive(t, "market hazard window")?;
            let avg_lambda = integral / t;
            if !avg_lambda.is_finite() || (integral > 0.0 && avg_lambda == 0.0) {
                return Err(finstack_quant_core::Error::Internal(
                    "market average hazard outside binary64 range".into(),
                ));
            }

            // Fit the integrated mean without subtracting nearly equal
            // unit weights. A negative implied target is an invalid fit.
            if !(0.0..1.0).contains(&facility.recovery_rate) {
                return Err(finstack_quant_core::Error::Validation(
                    "market-anchored credit spread requires recovery_rate in [0, 1)".into(),
                ));
            }
            let lgd = 1. - facility.recovery_rate;
            let s0 = lgd * lambda0;
            let s_bar = lgd * avg_lambda;
            let x = kappa * t;
            let weight = if x.abs() < 1e-4 {
                x * (0.5 - x * (1. / 6. - x * (1. / 24. - x / 120.)))
            } else {
                1. + (-x).exp_m1() / x
            };
            let theta = if s0 - s_bar == 0.0 {
                s0
            } else {
                s0 + (s_bar - s0) / weight
            };
            if !theta.is_finite() || theta < 0.0 {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "market-anchored CIR mean level theta ({theta}) is unattainable for \
                     s0={s0}, target mean={s_bar}, kappa={kappa}, horizon={t}"
                )));
            }
            // Mean-spread residual gate (Record 11 §6): verify the returned CIR
            // mean reproduces the target continuous average spread `s_bar`.
            const MEAN_SPREAD_RESIDUAL_TOL: f64 = 1e-12;
            let a = 1.0 - weight;
            let represented_mean = a * s0 + weight * theta;
            let residual = (represented_mean - s_bar).abs();
            if !residual.is_finite() || residual > MEAN_SPREAD_RESIDUAL_TOL {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "market-anchored CIR fit failed mean-spread residual gate: \
                     |{represented_mean} - {s_bar}| = {residual} > {MEAN_SPREAD_RESIDUAL_TOL}"
                )));
            }
            let sigma = finstack_quant_models::credit::market_anchored::cir_diffusion_coefficient(
                *implied_vol,
                s_bar,
            )?;
            CreditSpreadParams::new(*kappa, theta, sigma, s0)
        }
    }
}

/// Convert payment dates to time points (years from commitment date).
///
/// Uses the specified day count convention for consistent time fraction calculations
/// across the facility's cashflow engine and path generation.
fn dates_to_times(
    payment_dates: &[Date],
    issue_date: Date,
    day_count: DayCount,
) -> Result<Vec<f64>> {
    payment_dates
        .iter()
        .map(|&date| day_count.year_fraction(issue_date, date, DayCountContext::default()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
    use time::macros::date;

    #[test]
    fn market_anchor_uses_the_forward_cell_and_requires_model_clock() {
        let mut facility = RevolvingCredit::example().unwrap();
        facility.recovery_rate = 0.4;
        let config = McConfig {
            credit_spread_process: CreditSpreadProcessSpec::MarketAnchored {
                credit_curve_id: "RC-HZ".into(),
                kappa: 0.5,
                implied_vol: 0.0,
                tenor_years: None,
            },
            interest_rate_process: None,
            correlation_matrix: None,
            util_credit_corr: None,
        };
        let parameters = |day_count, anchor| {
            let hazard = HazardCurve::builder("RC-HZ")
                .base_date(date!(2023 - 01 - 01))
                .knots([(1.0, 0.01), (5.0, 0.05)])
                .recovery_rate(0.40)
                .day_count(day_count)
                .build()
                .unwrap();
            let market = MarketContext::new().insert(hazard).unwrap();
            build_credit_spread_params(&config, &facility, &market, anchor)
        };
        // Exactly 365 days after origin. The 1% cell ends here, leaving
        // 5% hazard throughout the remaining term, hence a flat 300 bp spread.
        let params = parameters(DayCount::Act365F, date!(2024 - 01 - 01)).unwrap();
        assert!((params.initial - 0.03).abs() < 1e-12);
        assert!((params.cir.unwrap().get_theta() - 0.03).abs() < 1e-12);
        assert!(matches!(
            parameters(DayCount::Act360, date!(2024 - 01 - 01)),
            Err(finstack_quant_core::Error::Validation(reason)) if reason.contains("ACT/365F")
        ));
        for anchor in [date!(2027 - 01 - 01), date!(2027 - 01 - 02)] {
            assert!(matches!(
                parameters(DayCount::Act365F, anchor),
                Err(finstack_quant_core::Error::Validation(reason)) if reason.contains("before legal maturity")
            ));
        }
    }

    #[test]
    fn market_anchored_credit_starts_at_simulation_anchor_hazard() {
        let mut facility = RevolvingCredit::example().expect("facility");
        facility.recovery_rate = 0.4;
        let market = MarketContext::new()
            .insert(
                HazardCurve::builder("RC-HZ")
                    .base_date(date!(2024 - 01 - 01))
                    .knots([(0.5, 0.01), (5.0, 0.05)])
                    .recovery_rate(0.40)
                    .day_count(finstack_quant_core::dates::DayCount::Act365F)
                    .build()
                    .expect("hazard curve"),
            )
            .expect("insert market curve");
        let config = McConfig {
            credit_spread_process: CreditSpreadProcessSpec::MarketAnchored {
                credit_curve_id: "RC-HZ".into(),
                kappa: 0.5,
                implied_vol: 0.2,
                tenor_years: None,
            },
            interest_rate_process: None,
            correlation_matrix: None,
            util_credit_corr: None,
        };

        let params = build_credit_spread_params(&config, &facility, &market, date!(2025 - 01 - 01))
            .expect("credit parameters");

        assert!((params.initial - 0.03).abs() < 1e-12);
    }

    /// The simulation anchor and all remaining dates lie in the
    /// constant 5% intensity segment. Offline CIR parameters use
    /// 40% recovery and 20% relative volatility.
    #[test]
    fn market_anchored_parameters_match_documented_mapping() {
        let mut facility = RevolvingCredit::example().expect("facility");
        facility.recovery_rate = 0.4;
        // Initial hazard history of 1000 log-survival units extinguishes
        // both absolute survival endpoints. The future interval is unchanged.
        for prior_intensity in [0.01, 2000.0] {
            let hazard = HazardCurve::builder("RC-HZ")
                .base_date(date!(2024 - 01 - 01))
                .knots([(0.5, prior_intensity), (5.0, 0.05)])
                .recovery_rate(0.40)
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .build()
                .expect("hazard curve");
            let market = MarketContext::new()
                .insert(hazard)
                .expect("insert market curve");
            let (kappa, implied_vol) = (0.5_f64, 0.2_f64);
            let config = McConfig {
                credit_spread_process: CreditSpreadProcessSpec::MarketAnchored {
                    credit_curve_id: "RC-HZ".into(),
                    kappa,
                    implied_vol,
                    tenor_years: None,
                },
                interest_rate_process: None,
                correlation_matrix: None,
                util_credit_corr: None,
            };
            let as_of = date!(2025 - 01 - 01);

            let params =
                build_credit_spread_params(&config, &facility, &market, as_of).expect("parameters");

            for (label, actual, expected) in [
                ("initial", params.initial, 0.03),
                ("kappa", params.cir.as_ref().unwrap().get_kappa(), 0.5),
                ("theta", params.cir.as_ref().unwrap().get_theta(), 0.03),
                (
                    "sigma",
                    params.cir.as_ref().unwrap().get_sigma(),
                    0.034_641_016_151_377_55,
                ),
            ] {
                assert!(
                    (actual - expected).abs() < 1e-12,
                    "CIR {label} was {actual}"
                );
            }
        }
    }

    #[test]
    fn endpoint_and_bank_keep_the_joint_ho_lee_covariance() {
        use finstack_quant_core::math::stats::OnlineCovariance;
        let as_of = date!(2024 - 01 - 01);
        let curve = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([(0., 1.), (1., 1.), (2., 1.)])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap();
        let grid = TimeGrid::uniform(1., 1).unwrap();
        let rates = FittedHullWhite::new(
            HullWhiteParams::constant(0., 1.).unwrap(),
            std::sync::Arc::new(curve),
            as_of,
        )
        .unwrap()
        .prepare_grid(&grid)
        .unwrap();
        let process = CreditLineProcess::new(
            CreditLineProcessParams::new(
                UtilizationParams::new(1., 0.5, 0.).unwrap(),
                InterestRateSpec::Fixed { rate: 0. },
                CreditSpreadParams::constant(0.).unwrap(),
            )
            .with_correlation([[1., 0.6, 0.], [0.6, 1., 0.], [0., 0., 1.]]),
        );
        let mut disc = CreditLineDiscretization::new(process.correlation()).unwrap();
        disc.bind_grid(&process, &grid).unwrap();
        let mut rng = PhiloxRng::with_stream(2881, 0);
        let mut normals = vec![0.; 400_000];
        rng.fill_std_normals(&mut normals).unwrap();
        let mut joint = OnlineCovariance::new();
        let mut linked = OnlineCovariance::new();
        for z in normals.as_chunks::<4>().0 {
            let mut state = [0.5, 0., 0.];
            let rate = disc
                .step_with_rate_shock(&process, 0., 1., &mut state, &z[..3])
                .unwrap();
            let (endpoint, bank) = rates[0].advance(0., rate, z[3]).unwrap();
            joint.update(endpoint, bank).unwrap();
            linked.update(z[0], bank).unwrap();
        }
        // Record 11 integrated Brownian moments. Complete diagonal pivoting
        // retains the first utilization normal. Five Gaussian sampling errors.
        assert!((joint.get_variance_x().unwrap().unwrap() - 1.).abs() < 0.0224);
        assert!(
            (joint.get_variance_y().unwrap().unwrap() - 0.333_333_333_333_333_3).abs() < 0.00746
        );
        assert!((joint.get_covariance().unwrap().unwrap() - 0.5).abs() < 0.0121);
        assert!((linked.get_covariance().unwrap().unwrap() - 0.3).abs() < 0.0103);
    }

    #[test]
    fn stochastic_hull_white_fits_curve() {
        use crate::revolving_credit::DrawRepaySpec;
        use finstack_quant_core::math::stats::OnlineCovariance;
        let mut facility = RevolvingCredit::example().expect("facility");
        facility.payment_lag_days = 5;
        let as_of = date!(2024 - 01 - 01);
        let market = MarketContext::new()
            .insert(
                DiscountCurve::builder("USD-OIS")
                    .base_date(date!(2024 - 01 - 01))
                    .day_count(DayCount::Act365F)
                    .knots([
                        (0.0, 1.0),
                        (1.0, 0.970_445_533_548_508_2),
                        (5.0, 0.860_707_976_425_057_8),
                    ])
                    .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                    .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                    .build()
                    .expect("discount curve"),
            )
            .expect("insert market curve");
        let config = McConfig {
            credit_spread_process: CreditSpreadProcessSpec::Constant(0.0),
            interest_rate_process: Some(InterestRateProcessSpec::HullWhite1F {
                hw1f_mean_reversion: 0.1,
                hw1f_sigma: 0.01,
            }),
            correlation_matrix: Some([[1.0, 0.7, 0.0], [0.7, 1.0, 0.0], [0.0, 0.0, 1.0]]),
            util_credit_corr: None,
        };
        let stochastic = StochasticUtilizationSpec {
            utilization_process: UtilizationProcess::MeanReverting {
                theta: 0.5,
                kappa: 1.0,
                sigma: 0.1,
                spread_sensitivity: 0.0,
            },
            mc_config: Some(config.clone()),
        };
        let run = RevolvingCreditMcRun {
            num_paths: 1024,
            seed: 7,
            antithetic: true,
        };
        facility.draw_repay_spec = DrawRepaySpec::Stochastic(Box::new(stochastic.clone()));
        let dates =
            crate::revolving_credit::schedule_projection::build_observation_dates(&facility)
                .expect("dates");

        let mut paths = Vec::new();
        visit_three_factor_paths(
            ThreeFactorRun {
                stoch_spec: &stochastic,
                run: &run,
                mc_config: &config,
                facility: &facility,
                market: &market,
                payment_dates: &dates,
                as_of,
            },
            None,
            |batch, _| {
                paths.extend(batch.into_iter().map(|path| path.contractual));
                Ok(())
            },
        )
        .expect("paths");

        assert_eq!(paths.len(), 2_048);
        let initial_rate = paths[0].short_rate_path[0];
        assert!(
            (initial_rate - 0.03).abs() < 5e-4,
            "initial rate: {initial_rate}"
        );
        let final_cash_date =
            crate::revolving_credit::schedule_projection::build_payment_periods(&facility)
                .expect("periods")
                .last()
                .expect("last period")
                .get_payment_date();
        assert_eq!(final_cash_date, date!(2027 - 01 - 11));
        let maturity_index = dates.binary_search(&date!(2027 - 01 - 01)).unwrap();
        let mut rate_and_discount = OnlineCovariance::new();
        let mut utilization_and_rate = OnlineCovariance::new();
        for path in paths {
            utilization_and_rate
                .update(path.utilization_path[1], path.short_rate_path[1])
                .unwrap();
            let points = path.bank_discounts.as_ref().expect("dated bank factors");
            let i = points
                .binary_search_by_key(&final_cash_date, |v| v.0)
                .unwrap();
            rate_and_discount
                .update(path.short_rate_path[maturity_index], points[i].1)
                .unwrap();
        }
        // Offline Gaussian Hull–White moments on the flat 3% curve. Use
        // the Jan 1 short rate and the Jan 11 bank discount, with five
        // standard errors for 1,024 independent antithetic pairs (SEs
        // 0.0000150 for the discount and 0.0000152 for the covariance).
        let mean = rate_and_discount.get_mean_y().unwrap().unwrap();
        let covariance = rate_and_discount.get_covariance().unwrap().unwrap();
        assert!((mean - 0.913_105_264_740_496_5).abs() < 0.000_076, "{mean}");
        assert!(
            (covariance - (-0.000_312_810_203_818_434_4)).abs() < 0.000_077,
            "{covariance}"
        );
        // First-quarter OU state correlation with annual reversion speeds
        // 1 and 0.1, innovation correlation 0.7 and sampling SE about 0.016.
        let correlation = utilization_and_rate.get_correlation().unwrap().unwrap();
        assert!(
            (correlation - 0.698_539_154_201_042_3).abs() < 0.08,
            "utilization/rate correlation={correlation}"
        );
    }

    #[test]
    fn visit_three_factor_paths_rejects_non_increasing_payment_dates() {
        let mut facility = RevolvingCredit::example().expect("facility");
        facility.rate = finstack_quant_cashflows::builder::RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(5, 2),
        };
        let market = MarketContext::new()
            .insert(
                DiscountCurve::builder(facility.discount_curve_id.clone())
                    .base_date(facility.issue_date)
                    .knots([(0.0, 1.0), (5.0, 0.86)])
                    .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
                    .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                    .day_count(finstack_quant_core::dates::DayCount::Act365F)
                    .build()
                    .expect("discount curve"),
            )
            .expect("insert discount curve");
        let stoch_spec = StochasticUtilizationSpec {
            utilization_process: UtilizationProcess::MeanReverting {
                theta: 0.5,
                kappa: 1.0,
                sigma: 0.1,
                spread_sensitivity: 0.0,
            },
            mc_config: None,
        };
        let mc_config = McConfig {
            credit_spread_process: CreditSpreadProcessSpec::Constant(0.01),
            interest_rate_process: None,
            correlation_matrix: None,
            util_credit_corr: None,
        };
        let run = RevolvingCreditMcRun {
            num_paths: 4,
            seed: 42,
            antithetic: false,
        };

        for bad_dates in [
            vec![date!(2025 - 01 - 01), date!(2025 - 01 - 01)],
            vec![date!(2025 - 04 - 01), date!(2025 - 01 - 01)],
        ] {
            let err = visit_three_factor_paths(
                ThreeFactorRun {
                    stoch_spec: &stoch_spec,
                    run: &run,
                    mc_config: &mc_config,
                    facility: &facility,
                    market: &market,
                    payment_dates: &bad_dates,
                    as_of: facility.issue_date,
                },
                None,
                |_, _| Ok(()),
            )
            .expect_err("non-increasing payment_dates must fail");
            assert!(
                err.to_string().contains("strictly increasing"),
                "unexpected error: {err}"
            );
        }
    }
}
