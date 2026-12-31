//! One independent pilot followed by a fixed, disjoint pricing sample.
use super::config::MAX_NUM_PATHS;
use super::pricing::{McEngine, McPricingInputs, PathScratch, Stage, validate_discounted_payoff};
use crate::monte_carlo::{
    control_variate::{AsianControl, Coefficient, ControlledPrice},
    discretization::exact::ExactGbm,
    payoff::asian::AsianPair,
    process::gbm::GbmProcess,
    rng::philox::PhiloxRng,
};
use crate::monte_carlo::{
    estimate::IndependentEstimatorAccumulator, results::MoneyEstimate, traits::StochasticProcess,
};
use finstack_quant_core::Error;
use finstack_quant_core::math::stats::exact::{rational, rational_to_f64};
use finstack_quant_core::{Result, math::stats::OnlineCovariance, money::Money};
use num_rational::BigRational;
use std::sync::OnceLock;

// Express every completed cash amount in units of 10^-28 before any
// differences or averaging. The shared denominator is fixed for a run,
// so no GCD reduction is needed on the hot path.
fn group_value(first: Money, second: Option<Money>) -> BigRational {
    let units = |value: Money| {
        let d = value.amount_decimal();
        let mantissa = BigRational::from_integer(d.mantissa().into());
        mantissa.numer() * 10_i128.pow(28 - d.scale())
    };
    let mut total = units(first);
    if let Some(value) = second {
        total += units(value);
    }
    let divisor = if second.is_some() { 2 } else { 1 };
    BigRational::new_raw(total, (divisor * 10_i128.pow(28)).into())
}

fn difference(value: &BigRational, origin: &BigRational) -> Result<f64> {
    debug_assert_eq!(value.denom(), origin.denom());
    rational_to_f64(&BigRational::new_raw(
        value.numer() - origin.numer(),
        value.denom().clone(),
    ))
}

fn adjusted(
    target: &BigRational,
    control: &BigRational,
    expectation: &BigRational,
    beta: &BigRational,
) -> BigRational {
    debug_assert_eq!(target.denom(), control.denom());
    debug_assert_eq!(target.denom(), expectation.denom());
    BigRational::new_raw(
        target.numer() * beta.denom() + (expectation.numer() - control.numer()) * beta.numer(),
        target.denom() * beta.denom(),
    )
}

impl McEngine {
    pub(crate) fn controlled_asian(
        &self,
        inputs: McPricingInputs<'_, PhiloxRng, GbmProcess, ExactGbm, AsianPair>,
        control: AsianControl,
    ) -> Result<ControlledPrice> {
        let _capture_scope = crate::capture::enter_direct_price(self.config.capture);
        let prepared = self.prepare(&inputs)?;
        let known = inputs.payoff.expectation(
            inputs.process,
            inputs.initial_state[0],
            &self.config.time_grid,
            inputs.discount_factor,
            inputs.currency,
        )?;
        let mut recorder = self.recorder(
            inputs.currency,
            inputs.discount_factor,
            inputs.process.dim(),
            None,
            inputs.payoff,
            self.config.seed,
        )?;
        let discount = finstack_quant_core::decimal::f64_to_decimal(inputs.discount_factor)?;
        let paired = self.config.antithetic;
        let controls = |scratch: &PathScratch<AsianPair>,
                        id: usize|
         -> Result<(BigRational, [Option<f64>; 2])> {
            let value = |payoff: &AsianPair, leg: usize| {
                payoff
                    .control_value(inputs.currency)
                    .and_then(|money| {
                        validate_discounted_payoff(id, money, inputs.currency, discount)
                    })
                    .map_err(|err| {
                        Error::Validation(format!("control group {id}, leg {leg}: {err}"))
                    })
            };
            let first = value(&scratch.payoff, 0)?;
            let other = scratch
                .payoff_anti
                .as_ref()
                .map(|payoff| value(payoff, 1))
                .transpose()?;
            Ok((
                group_value(first, other),
                [Some(first.amount()), other.map(|v| v.amount())],
            ))
        };
        let (beta, pilot_groups) = match control.coefficient {
            Coefficient::Fixed(beta) if beta.is_finite() => (beta, 0),
            Coefficient::Fixed(_) => {
                return Err(Error::Validation(
                    "control coefficient must be finite".into(),
                ));
            }
            Coefficient::Pilot(groups) => {
                if !(2..=MAX_NUM_PATHS).contains(&groups) {
                    return Err(Error::Validation(
                        "control pilot requires 2..=10000000 groups".into(),
                    ));
                }
                let pivot = OnceLock::new();
                let fit = self
                    .run_loops(
                        inputs,
                        &prepared,
                        Stage::Pilot(groups),
                        OnlineCovariance::new,
                        |moments, scratch, id, target| {
                            let (value, legs) = controls(scratch, id)?;
                            let target = group_value(target.primary, target.reflected);
                            let (x0, y0) = pivot.get_or_init(|| (target.clone(), value.clone()));
                            moments.update(difference(&target, x0)?, difference(&value, y0)?)?;
                            Ok(legs)
                        },
                        OnlineCovariance::merge,
                    )
                    .map_err(|e| Error::Validation(format!("control pilot: {e}")))?;
                let beta = fit.get_optimal_beta()?.ok_or_else(|| {
                    Error::Validation("control pilot has constant geometric PV".into())
                })?;
                (beta, groups)
            }
        };
        if let Some(recorder) = recorder.as_mut() {
            // Captured path IDs are pricing-local. The root seed and the
            // pilot count recover the actual Philox addresses for replay.
            let parameters = &mut recorder.dataset_mut().parameters;
            parameters.insert("mc_pilot_groups".into(), pilot_groups as f64);
            parameters.insert("mc_control_beta".into(), beta);
            parameters.insert("mc_geometric_control_pv".into(), known.amount());
        }
        let expectation = group_value(known, paired.then_some(known));
        let slope = rational(beta)?;
        let pivot = OnceLock::new();
        let statistics = self
            .run_loops(
                inputs,
                &prepared,
                Stage::Controlled {
                    pilot_groups,
                    recorder: recorder.as_mut(),
                },
                || IndependentEstimatorAccumulator::new(paired),
                |statistics, scratch, id, target| {
                    let (value, legs) = controls(scratch, id)?;
                    let target = group_value(target.primary, target.reflected);
                    let z = adjusted(&target, &value, &expectation, &slope);
                    let origin = pivot.get_or_init(|| z.clone());
                    let centered = difference(&z, origin).map_err(|e| {
                        Error::Validation(format!("control adjustment group {id}: {e}"))
                    })?;
                    statistics.observe_unit_mean(centered)?;
                    Ok(legs)
                },
                IndependentEstimatorAccumulator::merge,
            )
            .map_err(|e| Error::Validation(format!("controlled pricing: {e}")))?;
        let origin = pivot
            .into_inner()
            .ok_or_else(|| Error::Validation("empty controlled pricing sample".into()))?;
        let mut estimate = statistics.finish_estimate()?;
        let restore = |value| rational_to_f64(&(&origin + rational(value)?));
        estimate.mean = restore(estimate.mean)?;
        estimate.ci_95 = (restore(estimate.ci_95.0)?, restore(estimate.ci_95.1)?);
        estimate.validate()?;
        let estimate = MoneyEstimate::from_estimate(estimate, inputs.currency)?;
        Ok(ControlledPrice {
            pricing: self.finish_result(estimate, recorder, self.config.seed)?,
            beta,
            control,
            expectation: known,
            pilot_groups,
            pilot_trajectories: pilot_groups * if paired { 2 } else { 1 },
        })
    }
}
