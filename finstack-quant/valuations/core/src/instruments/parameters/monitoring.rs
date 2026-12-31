//! Shared contractual barrier monitoring and simulation observation grid.
use finstack_quant_core::dates::{Date, DayCount, DayCountContext};
use finstack_quant_core::math::time_grid::TimeGrid;
use finstack_quant_models::monte_carlo::payoff::barrier::BarrierMonitoring as McBarrierMonitoring;
use finstack_quant_models::monte_carlo::pricer::path_dependent::PathDependentPricerConfig;

/// Evidence for the cash earned at an observed qualifying barrier hit.
/// Only complete payment and a fully outstanding amount are represented.
#[derive(
    PartialEq, Eq, Clone, Copy, Debug, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub enum AtHitPayment {
    /// The entire contractual amount remains due.
    Unpaid {
        /// Eligible first hit, on the contract calendar.
        #[schemars(with = "finstack_quant_core::wire::DateWire")]
        hit_date: Date,
        /// Confirmed cash date, including any separately established lag.
        #[schemars(with = "finstack_quant_core::wire::DateWire")]
        due_date: Date,
    },
    /// Payment or another complete discharge is confirmed.
    Discharged {
        /// Eligible first hit, on the contract calendar.
        #[schemars(with = "finstack_quant_core::wire::DateWire")]
        hit_date: Date,
        /// Effective settlement or discharge date.
        #[schemars(with = "finstack_quant_core::wire::DateWire")]
        discharge_date: Date,
    },
}

impl AtHitPayment {
    /// Check payment evidence against the eligible monitoring window.
    ///
    /// # Arguments
    ///
    /// * `evidence` - Claim state for an already observed at-hit cash event.
    /// * `earned` - Whether the known qualifying hit earned nonzero at-hit cash.
    /// * `monitoring` - Contractual observation schedule or continuous monitoring.
    /// * `start` - First eligible continuous monitoring date, if applicable.
    /// * `expiry` - Last possible qualifying observation.
    pub fn validate(
        evidence: Option<Self>,
        earned: bool,
        monitoring: &Monitoring,
        start: Option<Date>,
        expiry: Date,
    ) -> finstack_quant_core::Result<()> {
        if earned != evidence.is_some() {
            return Err(finstack_quant_core::Error::Validation(
                "at_hit_payment is required exactly for a recorded hit with nonzero at-hit cash"
                    .into(),
            ));
        }
        let Some(claim) = evidence else {
            return Ok(());
        };
        let (hit, date) = match claim {
            Self::Unpaid { hit_date, due_date } => (hit_date, due_date),
            Self::Discharged {
                hit_date,
                discharge_date,
            } => (hit_date, discharge_date),
        };
        let eligible = match monitoring {
            Monitoring::Continuous => start.is_none_or(|s| s <= hit),
            Monitoring::Discrete { observation_dates } => observation_dates.contains(&hit),
        };
        if !eligible || hit > expiry || date < hit {
            return Err(finstack_quant_core::Error::Validation(
                "ineligible at-hit event or inconsistent payment date".into(),
            ));
        }
        Ok(())
    }

    /// Resolve a qualifying outstanding payment date or a confirmed discharge.
    ///
    /// # Arguments
    ///
    /// * `as_of` - Evidence cutoff. Future evidence and overdue amounts are unresolved.
    pub fn outstanding_date(self, as_of: Date) -> finstack_quant_core::Result<Option<Date>> {
        match self {
            Self::Discharged {
                hit_date,
                discharge_date,
            } if hit_date <= discharge_date && discharge_date <= as_of => Ok(None),
            Self::Unpaid { hit_date, due_date } if hit_date <= as_of && due_date >= as_of => {
                Ok(Some(due_date))
            }
            _ => Err(finstack_quant_core::Error::Validation(
                "at-hit evidence is future-dated or outstanding cash is overdue".into(),
            )),
        }
    }

    /// Remaining contractual settlement after a known first hit.
    ///
    /// # Arguments
    ///
    /// * `amount` - Total contractual cash in settlement currency before discounting.
    /// * `as_of` - Evidence cutoff. A payment due on this date is retained.
    pub fn schedule(
        self,
        amount: finstack_quant_core::money::Money,
        as_of: Date,
    ) -> finstack_quant_core::Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        use finstack_quant_cashflows::builder::{
            CashFlowMeta, CashFlowSchedule, CashflowRepresentation,
        };
        use finstack_quant_core::cashflow::{CFKind, CashFlowParams};
        let (rows, representation) = match self.outstanding_date(as_of)? {
            Some(due) => (
                vec![
                    CashFlowParams::new(due, None, amount, CFKind::DerivativeSettlement, 0., None)
                        .build()?,
                ],
                CashflowRepresentation::Contractual,
            ),
            None => (Vec::new(), CashflowRepresentation::NoResidual),
        };
        CashFlowSchedule::from_flows(rows, None, CashFlowMeta::new(representation))
    }

    /// Resolve a confirmed at-hit cash claim independently of option exposure.
    ///
    /// # Arguments
    ///
    /// * `amount` - Contractual total in the settlement currency, before discounting.
    /// * `market` - Supplies the discount curve only for a future payment.
    /// * `discount_curve_id` - Settlement currency curve identifier.
    /// * `as_of` - Valuation date. Same-day outstanding cash is due at par.
    pub fn value(
        self,
        amount: finstack_quant_core::money::Money,
        market: &finstack_quant_core::market_data::context::MarketContext,
        discount_curve_id: &str,
        as_of: Date,
    ) -> finstack_quant_core::Result<finstack_quant_core::money::Money> {
        use finstack_quant_core::market_data::traits::Discounting;
        use finstack_quant_core::money::Money;
        let Some(due_date) = self.outstanding_date(as_of)? else {
            return Ok(Money::zero(amount.currency()));
        };
        if due_date == as_of {
            return Ok(amount);
        }
        let df = market
            .get_discount(discount_curve_id)?
            .df_between_dates(as_of, due_date)?;
        Money::from_model_value(amount.amount() * df, amount.currency())
    }
}

/// Contractual barrier-monitoring convention.
#[derive(
    PartialEq, Eq, Clone, Debug, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Monitoring {
    /// Monitor continuously through the contractual monitoring interval.
    Continuous,
    /// Monitor only at the stated contractual observation dates.
    Discrete {
        /// Strictly increasing dates on which the barrier level is observed.
        #[schemars(with = "Vec<finstack_quant_core::wire::DateWire>")]
        observation_dates: Vec<Date>,
    },
}

impl Monitoring {
    /// Whether a discrete barrier has exhausted its last eligible observation.
    ///
    /// # Arguments
    ///
    /// * `as_of` - Live valuation date. An observation today remains open.
    pub fn closed_before(&self, as_of: Date) -> bool {
        matches!(self, Self::Discrete { observation_dates } if observation_dates.last().is_some_and(|last| *last < as_of))
    }

    /// Whether current spot qualifies for a live barrier observation.
    ///
    /// # Arguments
    ///
    /// * `as_of` - Valuation date strictly before contractual expiry.
    /// * `start` - Continuous start date. Absent for an already active window.
    pub fn observes(&self, as_of: Date, start: Option<Date>) -> bool {
        match self {
            Self::Continuous => start.is_none_or(|date| date <= as_of),
            Self::Discrete { observation_dates } => observation_dates.binary_search(&as_of).is_ok(),
        }
    }

    /// Retain contractual dates on their actual simulation steps when capturing states.
    ///
    /// # Arguments
    ///
    /// * `grid` - Simulation grid returned by [`Self::time_grid`], in model years.
    /// * `as_of` - Civil date at step zero. Earlier observations are historical.
    /// * `expiry` - Civil date of the final simulation step.
    /// * `monitoring_start_date` - Deferred start for continuous monitoring, if any.
    /// * `monitoring` - Step mapping returned with `grid` for this contract.
    pub fn capture_dates(
        &self,
        grid: &TimeGrid,
        as_of: Date,
        expiry: Date,
        monitoring_start_date: Option<Date>,
        monitoring: &McBarrierMonitoring,
    ) -> Vec<Option<Date>> {
        use crate::instruments::pricing::monte_carlo::observation_dates;
        match (self, monitoring) {
            (
                Self::Discrete {
                    observation_dates: dates,
                },
                McBarrierMonitoring::Discrete { observation_steps },
            ) => observation_dates(
                grid,
                as_of,
                expiry,
                observation_steps
                    .iter()
                    .zip(dates.iter().copied().filter(|date| *date >= as_of))
                    .filter_map(|(&step, date)| grid.get_times().get(step).map(|&t| (t, date))),
            ),
            (_, McBarrierMonitoring::Continuous { start_step }) => observation_dates(
                grid,
                as_of,
                expiry,
                monitoring_start_date
                    .filter(|date| *date > as_of)
                    .and_then(|date| grid.get_times().get(*start_step).map(|&t| (t, date))),
            ),
            _ => observation_dates(grid, as_of, expiry, []),
        }
    }

    /// Build the simulation time grid for a barrier payoff and the step map
    /// the Monte Carlo barrier monitor reads from it.
    ///
    /// Every contractual observation (the monitoring start for `Continuous`,
    /// each remaining observation date for `Discrete`) is converted to a year
    /// fraction from `as_of` and inserted into the pricer's grid, so the
    /// monitor can observe the barrier on an exact grid step.
    ///
    /// # Arguments
    ///
    /// * `as_of` - Valuation date; time `0.0` of the grid. Observation dates
    ///   before it are already in the past and are dropped.
    /// * `day_count` - Day-count convention that turns an observation date
    ///   into its year fraction from `as_of`; it must be the convention the
    ///   caller used to compute `time_to_maturity`, so observation times and
    ///   the horizon share one clock.
    /// * `monitoring_start_date` - `Continuous` only: the date monitoring
    ///   begins. `None`, or a date on or before `as_of`, means monitoring is
    ///   already active at time `0.0`; a later date defers it to that step.
    ///   Ignored for `Discrete`, whose observation dates are the contract's.
    /// * `time_to_maturity` - Horizon of the grid, in years from `as_of` on
    ///   the `day_count` clock. Every observation time must lie within it.
    /// * `config` - Path-dependent pricer configuration whose step count and
    ///   grid policy the required observation times are inserted into.
    ///
    /// # Returns
    ///
    /// The time grid to simulate on and the barrier monitoring expressed in
    /// grid steps: `Continuous { start_step }` or
    /// `Discrete { observation_steps }`.
    ///
    /// # Errors
    ///
    /// Returns the day-count error for an observation date that cannot be
    /// placed on the clock, the grid builder's error when a required time is
    /// outside `[0, time_to_maturity]`, and a lookup error if a required
    /// time is missing from the built grid.
    pub fn time_grid(
        &self,
        as_of: Date,
        day_count: DayCount,
        monitoring_start_date: Option<Date>,
        time_to_maturity: f64,
        config: &PathDependentPricerConfig,
    ) -> finstack_quant_core::Result<(TimeGrid, McBarrierMonitoring)> {
        self.time_grid_with_context(
            as_of,
            day_count,
            DayCountContext::default(),
            monitoring_start_date,
            time_to_maturity,
            config,
        )
    }

    /// Build the simulation time grid for a barrier payoff using an explicit
    /// day-count context and checking for discrete clock collapses.
    ///
    /// # Arguments
    ///
    /// * `as_of` - Valuation date; time `0.0` of the grid.
    /// * `day_count` - Day-count convention converting dates to model years.
    /// * `context` - Full day-count context (calendar, frequency, coupon period,
    ///   termination status) shared with the horizon clock.
    /// * `monitoring_start_date` - Deferred continuous start date, if any.
    /// * `time_to_maturity` - Grid horizon in years from `as_of`.
    /// * `config` - Path-dependent pricer configuration.
    ///
    /// # Errors
    ///
    /// Rejects empty or non-increasing discrete observation dates, distinct
    /// discrete observation dates that collapse onto the same clock time
    /// (including a future date collapsing to `0.0`), and invalid grid knots.
    pub fn time_grid_with_context(
        &self,
        as_of: Date,
        day_count: DayCount,
        context: DayCountContext<'_>,
        monitoring_start_date: Option<Date>,
        time_to_maturity: f64,
        config: &PathDependentPricerConfig,
    ) -> finstack_quant_core::Result<(TimeGrid, McBarrierMonitoring)> {
        let date_time = |date: Date| day_count.year_fraction(as_of, date, context);

        let required_times = match self {
            Monitoring::Continuous => {
                let start = monitoring_start_date.unwrap_or(as_of);
                if start <= as_of {
                    vec![0.0]
                } else {
                    let t = date_time(start)?;
                    if t <= 0.0 {
                        return Err(finstack_quant_core::Error::Validation(format!(
                            "continuous monitoring start date {start} collapsed onto valuation date {as_of} under {day_count:?}"
                        )));
                    }
                    vec![t]
                }
            }
            Monitoring::Discrete { observation_dates } => {
                if observation_dates.is_empty()
                    || !observation_dates.windows(2).all(|w| w[0] < w[1])
                {
                    return Err(finstack_quant_core::Error::Validation(
                        "discrete barrier monitoring requires non-empty strictly increasing observation_dates"
                            .to_string(),
                    ));
                }
                let mut active: Vec<(Date, f64)> = Vec::new();
                for &date in observation_dates.iter().filter(|&&d| d >= as_of) {
                    let t = date_time(date)?;
                    if date > as_of && t <= 0.0 {
                        return Err(finstack_quant_core::Error::Validation(format!(
                            "discrete barrier observation date {date} collapsed onto valuation date {as_of} under {day_count:?}"
                        )));
                    }
                    if let Some(&(prev_date, prev_t)) = active.last()
                        && t <= prev_t
                    {
                        return Err(finstack_quant_core::Error::Validation(format!(
                            "distinct discrete barrier observation dates {prev_date} and {date} collapse on clock {day_count:?} ({prev_t} vs {t})"
                        )));
                    }
                    active.push((date, t));
                }
                active.into_iter().map(|(_, t)| t).collect()
            }
        };
        let time_grid = config.build_time_grid(time_to_maturity, &required_times)?;
        let monitoring = match self {
            Monitoring::Continuous => McBarrierMonitoring::Continuous {
                start_step: time_grid.get_index(required_times[0])?,
            },
            Monitoring::Discrete { .. } => McBarrierMonitoring::Discrete {
                observation_steps: required_times
                    .iter()
                    .copied()
                    .map(|time| time_grid.get_index(time))
                    .collect::<finstack_quant_core::Result<Vec<_>>>()?,
            },
        };
        Ok((time_grid, monitoring))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::date;

    #[test]
    fn barrier_observation_selects_the_exact_event_next_to_a_base_knot() {
        let base = date!(2025 - 01 - 01);
        let observation = date!(2025 - 04 - 01);
        let time = DayCount::Act365F
            .year_fraction(base, observation, DayCountContext::default())
            .unwrap();
        let config = PathDependentPricerConfig {
            min_steps: 2,
            steps_per_year: 1.0,
            ..PathDependentPricerConfig {
                chunk_size: 1000,
                ..PathDependentPricerConfig::new(100_000, 42, !cfg!(target_arch = "wasm32"), false)
            }
        };
        let (grid, monitoring) = Monitoring::Discrete {
            observation_dates: vec![observation],
        }
        .time_grid(
            base,
            DayCount::Act365F,
            None,
            2.0 * time.next_down(),
            &config,
        )
        .unwrap();
        assert_eq!(grid.get_time(1).unwrap(), time.next_down());
        assert_eq!(grid.get_time(2).unwrap(), time);
        assert_eq!(
            monitoring,
            McBarrierMonitoring::Discrete {
                observation_steps: vec![2]
            }
        );
    }

    #[test]
    fn discrete_monitoring_rejects_clock_collapse_under_30e360() {
        let base = date!(2025 - 01 - 01);
        let jan30 = date!(2025 - 01 - 30);
        let jan31 = date!(2025 - 01 - 31);
        let config = PathDependentPricerConfig::new(100_000, 42, false, false);
        let err = Monitoring::Discrete {
            observation_dates: vec![jan30, jan31],
        }
        .time_grid_with_context(
            base,
            DayCount::ThirtyE360,
            DayCountContext::default(),
            None,
            0.25,
            &config,
        )
        .expect_err("Jan 30 and Jan 31 collapse on 30E/360");
        assert!(err.to_string().contains("collapse"), "{err}");
    }
}
