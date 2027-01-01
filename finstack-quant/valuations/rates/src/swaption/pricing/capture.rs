//! Shared held-out decision capture for the swaption LSMC engines.
//! Keep one fitted policy per exercise date. Project the reachable decisions
//! from existing pricing states one path at a time in delivery order.

use finstack_quant_core::{
    Result, currency::Currency, dates::Date, math::time_grid::TimeGrid, money::Money,
};
use finstack_quant_models::{
    capture::{
        CaptureBudget, CapturedCashflow, CapturedPath, PathRecorder, PricingEvent, path_request,
        publish,
    },
    monte_carlo::pricer::polynomial::StandardizedPolynomialPolicy,
    monte_carlo::results::RunMetadata,
    rates::hw1f::{Hw1fMcConfig, SampleSplit},
};

pub(super) struct Settlement {
    pub step: usize,
    pub amount: f64,
    pub exercise: f64,
    // Only a contractual cash settlement emits a dated payment.
    pub cash: Option<(Date, f64)>,
}

struct Policy<const N: usize> {
    step: usize,
    coefficients: Option<StandardizedPolynomialPolicy<N>>,
}

pub(super) struct SwaptionCapture<const N: usize> {
    pub(super) recorder: PathRecorder,
    split: SampleSplit,
    explicit_split: Option<(usize, usize)>,
    policies: Vec<Policy<N>>,
    currency: Currency,
    scratch: CaptureBudget,
    owner_bytes: usize,
}

impl<const N: usize> SwaptionCapture<N> {
    pub(super) fn new(
        config: &Hw1fMcConfig,
        currency: Currency,
        grid: &TimeGrid,
        model: &str,
        factors: impl FnOnce() -> Vec<String>,
    ) -> Result<Option<Self>> {
        Self::new_with_split(config, currency, grid, model, factors, None)
    }

    pub(super) fn new_with_split(
        config: &Hw1fMcConfig,
        currency: Currency,
        grid: &TimeGrid,
        model: &str,
        factors: impl FnOnce() -> Vec<String>,
        explicit_split: Option<(usize, usize)>,
    ) -> Result<Option<Self>> {
        let Some(request) = path_request() else {
            return Ok(None);
        };
        let split = config.split();
        let (training_groups, estimators) = match explicit_split {
            Some((train_g, price_g)) => (train_g, price_g),
            None if split.oos_lsmc => {
                let est = config.num_paths / 2;
                (config.num_paths - est, est)
            }
            None => (config.num_paths, config.num_paths),
        };
        let legs = estimators * split.multiplicity;
        let names = factors();
        request.storage_bytes(legs, grid.get_num_steps(), names.len(), false)?;
        let mut recorder = PathRecorder::new(
            request,
            legs,
            currency,
            model,
            &names.iter().map(String::as_str).collect::<Vec<_>>(),
        )?;
        let data = recorder.dataset_mut();
        for factor in &mut data.factors {
            factor.unit = if factor.name == "log_bank" {
                "log_ratio"
            } else {
                "annual_decimal"
            }
            .into();
        }
        data.parameters
            .insert("training_groups".into(), training_groups as f64);
        data.parameters
            .insert("out_of_sample".into(), f64::from(split.oos_lsmc));
        data.parameters
            .insert("basis_degree".into(), config.basis_degree as f64);
        data.run = Some(RunMetadata {
            times: grid.get_times().to_vec(),
            seed: Some(config.seed),
            use_parallel: false,
            antithetic: config.antithetic,
            chunk_size: 1,
            num_steps: grid.get_num_steps(),
        });
        Ok(Some(Self {
            recorder,
            split,
            explicit_split,
            policies: Vec::new(),
            currency,
            scratch: CaptureBudget::default(),
            owner_bytes: 0,
        }))
    }

    // Ids in the priced population remain contiguous even when training
    // and pricing groups alternate or occupy a disjoint suffix.
    fn selected(&self, physical: usize) -> Option<usize> {
        let m = self.split.multiplicity;
        if let Some((train_groups, _)) = self.explicit_split {
            let group = physical / m;
            if group < train_groups {
                return None;
            }
            let id = (group - train_groups) * m + physical % m;
            return self.recorder.includes(id).then_some(id);
        }
        if !self.split.is_price(physical) {
            return None;
        }
        let id = if self.split.oos_lsmc {
            (physical / m / 2) * m + physical % m
        } else {
            physical
        };
        self.recorder.includes(id).then_some(id)
    }

    /// Finish capture when a frozen origin (`t = 0`) exercise decision skips
    /// all held-out pricing path draws (Rec 09 Cl. 8).
    pub(super) fn finish_origin_exercise(
        mut self,
        origin_exercise_value: f64,
        train_mean_pv: f64,
        initial_state: &[f64],
    ) {
        let request = *self.recorder.request();
        if request.events {
            finstack_quant_models::capture::publish_event(PricingEvent {
                step: 0,
                time: 0.0,
                kind: "exercise".into(),
                value: Some(origin_exercise_value),
                exercise: Some(origin_exercise_value),
                continuation: Some(train_mean_pv),
            });
        }
        let mut path = CapturedPath::new(0);
        path.pv = origin_exercise_value;
        path.outcomes.insert("exercise_time".into(), 0.0);
        path.outcomes.insert("stopping_step".into(), 0.0);
        path.outcomes.insert("origin_exercised".into(), 1.0);
        if let Ok(payment) = Money::from_model_value(origin_exercise_value, self.currency) {
            path.settlement = Some(payment);
        }
        if request.events {
            path.events.push(PricingEvent {
                step: 0,
                time: 0.0,
                kind: "exercise".into(),
                value: Some(origin_exercise_value),
                exercise: Some(origin_exercise_value),
                continuation: Some(train_mean_pv),
            });
        }
        if request.states {
            path.point(0.0, initial_state, None);
        } else if request.payoffs {
            path.times.push(0.0);
        }
        if request.payoffs {
            path.payoffs.push(Some(origin_exercise_value));
        }
        self.recorder.push(path);
        publish(self.recorder.finish());
    }

    // Pricing owners may need a stopping index per simulated trajectory.
    pub(super) fn retain_owner_bytes(&mut self, bytes: usize) {
        if let Err(error) = self.scratch.charge(bytes) {
            self.recorder.fail(error.to_string());
            return;
        }
        self.owner_bytes += bytes;
    }

    // A skipped regression is itself a pricing decision. A scalar-only
    // export never needs regression coefficients or an event buffer.
    pub(super) fn freeze(
        &mut self,
        step: usize,
        coefficients: Option<StandardizedPolynomialPolicy<N>>,
    ) {
        if !self.recorder.request().events {
            return;
        }
        let bytes = size_of::<Policy<N>>()
            + coefficients
                .as_ref()
                .map_or(0, StandardizedPolynomialPolicy::heap_bytes);
        if let Err(error) = self.scratch.charge(bytes) {
            self.recorder.fail(error.to_string());
            return;
        }
        if self.policies.try_reserve(1).is_err() {
            self.recorder
                .fail("Unable to allocate swaption capture policies".into());
            return;
        }
        self.policies.push(Policy { step, coefficients });
    }

    pub(super) fn finish(
        mut self,
        grid: &TimeGrid,
        values: &[f64],
        scale: f64,
        settlement: impl Fn(usize) -> Result<Settlement>,
        states: impl Fn(usize, &mut CapturedPath, usize) -> Result<()>,
        mut alternatives: impl FnMut(
            usize,
            usize,
            Option<&StandardizedPolynomialPolicy<N>>,
        ) -> Result<(Option<f64>, Option<f64>)>,
    ) {
        let m = self.split.multiplicity;
        let request = *self.recorder.request();
        let policy_bytes = self.policies.iter().fold(
            self.owner_bytes + self.policies.capacity() * size_of::<Policy<N>>(),
            |bytes, policy| {
                bytes
                    + policy
                        .coefficients
                        .as_ref()
                        .map_or(0, StandardizedPolynomialPolicy::heap_bytes)
            },
        );
        'paths: for (physical, &value) in values.iter().enumerate() {
            let Some(id) = self.selected(physical) else {
                continue;
            };
            let mut path = CapturedPath::new(id);
            if m == 2 {
                path.pair(id / 2, id % 2 == 1);
            }
            path.pv = value * scale;
            path.outcomes
                .insert("simulation_path_id".into(), physical as f64);
            let Settlement {
                step: last,
                amount,
                exercise: terminal_exercise,
                cash,
            } = match settlement(physical) {
                Ok(settlement) => settlement,
                Err(error) => {
                    self.recorder.fail(error.to_string());
                    break;
                }
            };
            let last_time = match grid.get_time(last) {
                Ok(time) => time,
                Err(error) => {
                    self.recorder.fail(error.to_string());
                    break;
                }
            };
            let start = self.policies.partition_point(|p| p.step > last);
            let reachable = &self.policies[start..];
            let event_count = if request.events {
                reachable.len() + usize::from(reachable.first().is_none_or(|p| p.step != last))
            } else {
                0
            };
            let extra = policy_bytes.saturating_add(
                event_count
                    .saturating_mul(size_of::<PricingEvent>() + "insufficient_training".len()),
            );
            if let Err(error) = self.recorder.reserve_points(&mut path, last + 1, extra) {
                self.recorder.fail(error.to_string());
                break;
            }
            if path.events.try_reserve_exact(event_count).is_err() {
                self.recorder
                    .fail("Unable to allocate swaption capture events".into());
                break;
            }
            let payment = match Money::from_model_value(amount, self.currency) {
                Ok(payment) => payment,
                Err(error) => {
                    self.recorder.fail(error.to_string());
                    break;
                }
            };
            path.settlement = Some(payment);
            if amount > 0.0 {
                path.outcomes.insert("exercise_time".into(), last_time);
                if request.cashflows
                    && let Some((date, discount)) = cash
                {
                    path.cashflows.push(CapturedCashflow {
                        step: last,
                        time: last_time,
                        payment_time: Some(last_time),
                        payment_date: Some(date),
                        discount_factor: Some(discount),
                        amount: payment,
                        component: "cash_settlement".into(),
                    });
                }
            }
            if request.events {
                // The pricing kernel selected the stopping step. Frozen
                // regressions supply the alternative values at visited dates.
                for policy in reachable.iter().rev() {
                    let step = policy.step;
                    let time = match grid.get_time(step) {
                        Ok(time) => time,
                        Err(error) => {
                            self.recorder.fail(error.to_string());
                            break 'paths;
                        }
                    };
                    let (exercise, continuation) =
                        match alternatives(physical, step, policy.coefficients.as_ref()) {
                            Ok(values) => values,
                            Err(error) => {
                                self.recorder.fail(error.to_string());
                                break 'paths;
                            }
                        };
                    let kind = if step == last {
                        "exercise"
                    } else if policy.coefficients.is_none() {
                        "insufficient_training"
                    } else {
                        "continue"
                    };
                    path.events.push(PricingEvent {
                        step,
                        time,
                        kind: kind.into(),
                        value: if step == last {
                            Some(amount)
                        } else {
                            continuation
                        },
                        exercise,
                        continuation,
                    });
                }
                if path.events.last().is_none_or(|event| event.step != last) {
                    path.events.push(PricingEvent {
                        step: last,
                        time: last_time,
                        kind: if amount > 0.0 { "exercise" } else { "expire" }.into(),
                        value: Some(amount),
                        exercise: Some(terminal_exercise),
                        continuation: None,
                    });
                }
            }
            if request.states {
                if let Err(error) = states(physical, &mut path, last) {
                    self.recorder.fail(error.to_string());
                    break;
                }
            } else if request.payoffs {
                path.times.extend_from_slice(&grid.get_times()[..=last]);
            }
            if request.payoffs {
                path.payoffs.resize(last + 1, None);
                path.payoffs[last] = Some(amount);
            }
            self.recorder.push(path);
        }
        publish(self.recorder.finish());
    }
}
