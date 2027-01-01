//! Read-only projections from an already priced scenario and its matched waterfall.

use super::collector::PathTrancheMetrics;
use super::{PreparedRun, StochasticPricer};
use crate::structured_credit::pricing::simulation_engine::{
    NonWaterfallSource, PeriodPoolShock, SimulationDiagnostics, diagnostics::WaterfallObservations,
};
use crate::structured_credit::types::{StructuredCredit, TrancheCashflows};
use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;
use finstack_quant_models::capture::{
    CapturedCashflow, CapturedPath, FactorDescriptor, PathRecorder, PathRequest, PricingEvent,
    path_request, streaming,
};
use finstack_quant_models::monte_carlo::results::RunMetadata;

// Keep only one ordered batch of temporary scenario outputs alive. This does
// not participate in stream selection, antithetic pairing or reductions.
pub(super) fn batch_size() -> usize {
    // The streaming budget admits an incoming antithetic pair while a
    // completed block is awaiting delivery on the pricing thread.
    if streaming() { 2 } else { 64 }
}

impl StochasticPricer {
    pub(super) fn recorder(
        &self,
        instrument: &StructuredCredit,
        prepared: &PreparedRun,
        total: usize,
        antithetic: bool,
    ) -> Result<Option<PathRecorder>> {
        let Some(request) = path_request() else {
            return Ok(None);
        };
        // Variable events and cashflows are charged as the recorder receives them.
        // Admit the fixed-size path coordinates before simulating the first path.
        let months = instrument.frequency.months().unwrap_or(1).max(1) as usize;
        // Four account balances, a date and the time/value pair at each
        // model month. The engine also generates two periods of padding.
        request.storage_bytes(
            total,
            prepared
                .sim
                .periods
                .len()
                .max(self.payment_period_count(instrument)),
            5 + 2 * months,
            !cfg!(target_arch = "wasm32"),
        )?;
        let currency = instrument.pool.get_currency();
        let mut recorder = PathRecorder::new(
            request,
            total,
            currency,
            "structured_credit",
            &[
                "pool_balance",
                "reserve_balance",
                "spread_account",
                "funding_account",
            ],
        )?;
        let data = recorder.dataset_mut();
        data.as_of = Some(self.config.valuation_date);
        if request.states {
            data.simulation_factors.push(FactorDescriptor {
                name: "systematic_z".into(),
                unit: "standard_normal".into(),
            });
        }
        for descriptor in &mut data.factors {
            descriptor.unit = currency.to_string();
        }
        // Run metadata describes the full monthly factor grid, including
        // the padding used by path generation. Each realized path retains
        // only its observed states and separately dated payment cashflows.
        let num_steps = self.month_count(instrument);
        data.run = Some(RunMetadata {
            times: (0..=num_steps).map(|month| month as f64 / 12.0).collect(),
            seed: Some(self.config.tree_config.seed),
            use_parallel: !cfg!(target_arch = "wasm32"),
            antithetic,
            chunk_size: batch_size(),
            num_steps,
        });
        if let Some(rho) = prepared.copula_rho {
            data.parameters.insert("copula_correlation".into(), rho);
        }
        if let Some(rho) = prepared.asset_correlation {
            data.parameters.insert("asset_correlation".into(), rho);
        }
        data.parameters.extend([
            ("factor_kappa".into(), prepared.factor_kappa),
            (
                "scenario_price_shock_decimal".into(),
                instrument
                    .scenario_pricing_overrides
                    .scenario_price_shock_decimal
                    .unwrap_or(0.0),
            ),
        ]);
        Ok(Some(recorder))
    }
}

// Copy only the selected scenario's period shocks before the path engine
// consumes them. The realized payment dates can terminate early.
pub(super) struct SelectedScenario<'a> {
    pub(super) request: &'a PathRequest,
    pub(super) observations: WaterfallObservations,
    as_of: Date,
    shocks: Vec<[f64; 4]>,
    pub(super) path: Box<CapturedPath>,
}

impl<'a> SelectedScenario<'a> {
    pub(super) fn new(
        request: &'a PathRequest,
        as_of: Date,
        index: usize,
        antithetic: bool,
    ) -> Self {
        let mut path = Box::new(CapturedPath::new(index));
        if antithetic {
            path.pair(index / 2, index % 2 == 1);
        }
        Self {
            request,
            as_of,
            shocks: Vec::new(),
            observations: WaterfallObservations {
                calls: request.events.then(Default::default),
                sources: request.cashflows.then(Default::default),
            },
            path,
        }
    }

    /// Retain the evolved monthly driver used by the period aggregator,
    /// not the independent Philox innovations.
    pub(super) fn record_factors(&mut self, evolved: Vec<f64>, shocks: &[PeriodPoolShock]) {
        if self.request.states {
            self.path.simulation_states = evolved;
        }
        if self.request.events {
            self.shocks = shocks
                .iter()
                .map(|shock| {
                    [
                        shock.systematic_z,
                        shock.smm,
                        shock.mdr,
                        shock.recovery_rate,
                    ]
                })
                .collect();
        }
    }

    pub(super) fn record_waterfall(
        &mut self,
        instrument: &StructuredCredit,
        prepared: &PreparedRun,
        diagnostics: &SimulationDiagnostics,
    ) {
        let path = &mut self.path;
        path.outcomes.extend([
            (
                "draws_from_reserve".into(),
                diagnostics.draws_from_reserve.amount(),
            ),
            (
                "draws_from_principal".into(),
                diagnostics.draws_from_principal.amount(),
            ),
            ("unfunded_draws".into(), diagnostics.unfunded_draws.amount()),
            (
                "reserve_replenished".into(),
                diagnostics.reserve_replenished.amount(),
            ),
        ]);
        if !(self.request.states || self.request.events || self.request.cashflows) {
            return;
        }
        // Omit unused horizon padding, post-call shocks and settlement-only
        // records. The model clock ticks monthly from valuation, independently
        // of the contractual calendar and its business-day adjustments.
        if self.request.states {
            let months = instrument.frequency.months().unwrap_or(1).max(1) as usize;
            let periods = diagnostics
                .periods
                .iter()
                .zip(&prepared.sim.periods)
                .take_while(|(record, period)| record.payment_date == period.get_payment_date())
                .count();
            path.simulation_states
                .truncate(periods.saturating_mul(months));
            path.simulation_times = (1..=path.simulation_states.len())
                .map(|i| i as f64 / 12.0)
                .collect();
        }
        // A same-day payment is the observed time-zero state. Do not
        // introduce a duplicate point or a fictitious epsilon interval.
        if diagnostics
            .periods
            .first()
            .is_none_or(|p| p.payment_date > self.as_of)
        {
            path.point(
                0.0,
                &[
                    prepared.sim.state_template.performing_pool_balance.amount(),
                    instrument.pool.reserve_account.amount(),
                    instrument.pool.excess_spread_account.amount(),
                    0.0,
                ],
                None,
            );
            path.dates.push(Some(self.as_of));
        }
        for (index, period) in diagnostics.periods.iter().enumerate() {
            let date = period.payment_date;
            let step = path.dates.len();
            let time = years(self.as_of, date);
            path.dates.push(Some(date));
            path.point(
                time,
                &[
                    period.pool_balance.amount(),
                    period.reserve_balance.amount(),
                    period.spread_account.amount(),
                    period.funding_account.amount(),
                ],
                None,
            );
            if !self.request.events {
                continue;
            }
            let mut event = |kind: String, value: Option<f64>| {
                path.events.push(PricingEvent {
                    step,
                    time,
                    kind,
                    value,
                    ..Default::default()
                });
            };
            // Settlement-only records have no period shock or waterfall.
            if let Some(shock) = self.shocks.get(index)
                && prepared
                    .sim
                    .periods
                    .get(index)
                    .is_some_and(|p| p.get_payment_date() == date)
            {
                for (name, value) in ["systematic_z", "smm", "mdr", "recovery_rate"]
                    .into_iter()
                    .zip(shock)
                {
                    event(name.into(), Some(*value));
                }
            }
            for (kind, amount) in [
                ("default", period.defaults),
                ("recovery", period.recoveries),
                ("reinvestment", period.reinvested_par),
            ] {
                if amount.amount() != 0.0 {
                    event(kind.into(), Some(amount.amount()));
                }
            }
            for test in &period.coverage_tests {
                let decision = if test.passing { "pass" } else { "fail" };
                event(
                    format!("coverage::{decision}::{}", test.test_id),
                    test.ratio,
                );
            }
            if diagnostics.early_amortization_date == Some(date) {
                event("early_amortization".into(), None);
            }
            if let Some(call) = self
                .observations
                .calls
                .as_ref()
                .and_then(|calls| calls.get(&index))
            {
                event("call_claims".into(), Some(call.claims));
                let action = if call.scheduled {
                    "deal_call"
                } else if call.accepted {
                    "cleanup_call_accepted"
                } else {
                    "cleanup_call_declined"
                };
                event(action.into(), Some(call.proceeds));
            }
        }
    }

    pub(super) fn record_tranche(
        &mut self,
        actual: &TrancheCashflows,
        metrics: &PathTrancheMetrics,
        fair_pv: Option<f64>,
    ) {
        let id = &actual.tranche_id;
        let path = &mut self.path;
        path.outcomes.insert(format!("pv::{id}"), metrics.pv);
        path.outcomes.insert(format!("loss::{id}"), metrics.loss);
        if let Some(fair) = fair_pv {
            path.outcomes.insert(format!("fair_pv::{id}"), fair);
            path.outcomes.insert(
                format!("draw_spread_attribution::{id}"),
                metrics.option_cost,
            );
        }
    }

    /// Copy each signed cash amount and its applied discount exactly once
    /// from the PV loop. The ordinal is absent for separate lender draws.
    pub(super) fn record_payment(
        &mut self,
        id: &str,
        ordinal: Option<usize>,
        date: Date,
        amount: Money,
        df: f64,
    ) {
        let source = ordinal
            .and_then(|row| self.observations.sources.as_ref()?.get(id)?.get(&row))
            .copied();
        let kind = match source {
            None if ordinal.is_none() => "draw",
            None => "payment",
            Some(NonWaterfallSource::ReserveInterest) => "reserve_interest",
            Some(NonWaterfallSource::Redemption) => "redemption",
            Some(NonWaterfallSource::SpreadAccountRelease) => "spread_account_release",
            Some(NonWaterfallSource::PrincipalAccountRelease) => "principal_account_release",
            Some(NonWaterfallSource::ReserveAccountRelease) => "reserve_account_release",
            Some(NonWaterfallSource::RecoveryRelease) => "recovery_release",
            Some(NonWaterfallSource::LegalFinalLiquidation) => "legal_final_liquidation",
        };
        let path = &mut self.path;
        let step = path
            .dates
            .partition_point(|d| d.is_some_and(|d| d < date))
            .min(path.dates.len().saturating_sub(1));
        path.cashflows.push(CapturedCashflow {
            step,
            time: path.times[step],
            payment_time: Some(years(self.as_of, date)),
            payment_date: Some(date),
            amount,
            discount_factor: Some(df),
            component: format!("{kind}::{id}"),
        });
    }
}

fn years(origin: Date, date: Date) -> f64 {
    (date - origin).whole_days() as f64 / 365.0
}
