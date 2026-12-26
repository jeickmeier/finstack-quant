//! Replay-template state: cash, balance, coupon, exercise and checkpoint records.

use super::engine::*;
use super::policy::*;
use crate::bond::{Bond, CallPut, ReturnFloorKind};
use crate::rates_credit::continuous_frp_weight;
use finstack_quant_cashflows::builder::{CompiledFloatingCoupon, FloatingCouponReplayState};
use finstack_quant_core::dates::{Date, DayCount, DayCountContext};
use finstack_quant_core::{Error, Result};
use finstack_quant_models::trees::tree_framework::LatticeSpread;
use finstack_quant_models::trees::two_factor_rates_credit::{
    BandTable, RatesCreditPathCheckpoint, RatesCreditPathState, RatesCreditTree,
};
use smallvec::SmallVec;
use std::collections::BTreeMap;

#[derive(Clone)]
pub(super) struct CashEvent {
    pub(super) kind: finstack_quant_core::cashflow::CFKind,
    pub(super) amount_at_step: f64,
    pub(super) event_minus_step: f64,
}

#[derive(Clone, Copy)]
pub(super) struct BalanceEvent {
    pub(super) delta: f64,
}

#[derive(Clone)]
pub(super) struct AccrualClaim {
    pub(super) start: Date,
    pub(super) end: Date,
    pub(super) payment: Date,
    pub(super) day_count: finstack_quant_core::dates::DayCount,
    pub(super) day_count_context: DayCountContext<'static>,
    pub(super) amount: f64,
    pub(super) pik: bool,
}

#[derive(Clone, Copy)]
pub(super) struct DistributionEvent {
    pub(super) date: Date,
    pub(super) amount: f64,
}

#[derive(Clone, Copy)]
pub(super) struct ReturnFloorTemplate {
    pub(super) kind: ReturnFloorKind,
    pub(super) issue_price: f64,
    pub(super) issue_date: Date,
    pub(super) day_count: DayCount,
}

impl ReturnFloorTemplate {
    pub(super) fn redemption(
        self,
        date: Date,
        outstanding: f64,
        cumulative_cash: f64,
        cumulative_target_pv: f64,
        accrued: f64,
    ) -> Result<f64> {
        let required = match self.kind {
            ReturnFloorKind::Moic(multiple) => multiple * self.issue_price - cumulative_cash,
            ReturnFloorKind::Xirr(rate) => {
                let target = rate.as_decimal();
                let year_fraction = self.day_count.year_fraction(
                    self.issue_date,
                    date,
                    DayCountContext::default(),
                )?;
                (self.issue_price - cumulative_target_pv) * (1.0 + target).powf(year_fraction)
            }
        };
        if !required.is_finite() {
            return Err(Error::Validation(format!(
                "return-floor redemption at {date} is not finite"
            )));
        }
        Ok((required - accrued).max(outstanding).max(0.0))
    }

    pub(super) fn target_pv(self, date: Date, amount: f64) -> Result<f64> {
        match self.kind {
            ReturnFloorKind::Moic(_) => Ok(0.0),
            ReturnFloorKind::Xirr(rate) => {
                let year_fraction = self.day_count.year_fraction(
                    self.issue_date,
                    date,
                    DayCountContext::default(),
                )?;
                Ok(amount / (1.0 + rate.as_decimal()).powf(year_fraction))
            }
        }
    }
}

#[derive(Clone)]
pub(super) struct FloatingCoupon {
    pub(super) reset_step: usize,
    pub(super) accrual_start_step: usize,
    pub(super) payment_step: usize,
    /// Economic accrual end at which PIK changes the principal balance.
    pub(super) effective_end_step: usize,
    /// The cash share is still unsettled at the origin, so it is paid at
    /// `payment_step`; a share settled before the origin is not paid again.
    pub(super) pays_cash: bool,
    /// The PIK share is still uncapitalized at the origin.
    pub(super) capitalizes: bool,
    pub(super) compiled: CompiledFloatingCoupon,
    pub(super) rate_model: FloatingRateModel,
    pub(super) initial_notional: Option<f64>,
    pub(super) initial_term_rate: Option<f64>,
}

#[derive(Clone)]
pub(super) enum FloatingRateModel {
    Term(ObservedRateSource),
    Overnight(OvernightCoupon),
}

#[derive(Clone)]
pub(super) struct ConditionalRate {
    pub(super) observation_step: usize,
    pub(super) accrual: f64,
    pub(super) base_index_rate: f64,
    pub(super) base_discount_forward: f64,
    pub(super) conditional_discount_factors: Vec<f64>,
}

impl ConditionalRate {
    pub(super) fn rate(&self, path: &[RatesCreditPathState]) -> Result<f64> {
        let first_step = path.first().map(|state| state.step).ok_or_else(|| {
            Error::Internal("bond hazard LSMC conditional rate path is empty".into())
        })?;
        let offset = self.observation_step.checked_sub(first_step).ok_or_else(|| {
            Error::Internal(format!(
                "bond hazard LSMC conditional rate step {} precedes sampled segment start {first_step}",
                self.observation_step
            ))
        })?;
        let state = path
            .get(offset)
            .filter(|state| state.step == self.observation_step)
            .ok_or_else(|| {
                Error::Internal(
                    "bond hazard LSMC conditional rate step is outside the sampled path".into(),
                )
            })?;
        let node_df = self
            .conditional_discount_factors
            .get(state.rate_node)
            .copied()
            .ok_or_else(|| {
                Error::Internal(format!(
                    "bond hazard LSMC rate node {} is outside conditional-forward slice {}",
                    state.rate_node, self.observation_step
                ))
            })?;
        if !node_df.is_finite() || node_df <= 0.0 {
            return Err(Error::Internal(
                "bond hazard LSMC conditional discount factor is not positive and finite".into(),
            ));
        }
        let node_forward = (1.0 / node_df - 1.0) / self.accrual;
        let rate = self.base_index_rate + node_forward - self.base_discount_forward;
        if rate.is_finite() {
            Ok(rate)
        } else {
            Err(Error::Internal(
                "bond hazard LSMC produced a non-finite conditional index rate".into(),
            ))
        }
    }
}

#[derive(Clone)]
pub(super) enum ObservedRateSource {
    Fixed(f64),
    Conditional(ConditionalRate),
}

impl ObservedRateSource {
    pub(super) fn rate(&self, path: &[RatesCreditPathState]) -> Result<f64> {
        match self {
            Self::Fixed(rate) => Ok(*rate),
            Self::Conditional(rate) => rate.rate(path),
        }
    }
}

#[derive(Clone)]
pub(super) struct OvernightCoupon {
    pub(super) sources: BTreeMap<Date, ObservedRateSource>,
    pub(super) max_history_steps: usize,
}

#[derive(Clone)]
pub(super) struct ExerciseDate {
    pub(super) date: Date,
    pub(super) calls: Vec<ExerciseCall>,
    pub(super) puts: Vec<CallPut>,
    pub(super) return_floor: bool,
}

#[derive(Clone)]
pub(super) struct ExerciseCall {
    pub(super) price_pct_of_par: f64,
    pub(super) make_whole: Option<MakeWholeExercise>,
}

#[derive(Clone)]
pub(super) enum MakeWholeExercise {
    Deterministic(f64),
    Conditional(usize),
}

#[derive(Clone)]
pub(super) struct MakeWholeClaim {
    pub(super) exercise_step: usize,
    pub(super) decision_index: usize,
    pub(super) basis_index: usize,
}

#[derive(Clone)]
pub(super) struct MakeWholeBasis {
    pub(super) interval_adjustments: Vec<f64>,
}

/// Per-path scratch arrays of [`ReplayTemplate::replay`], reused across the
/// paths one worker prices.
#[derive(Debug, Default)]
pub(super) struct ReplayBuffers {
    pub(super) step_cash: Vec<f64>,
    pub(super) outstanding_after_events: Vec<f64>,
    /// Individual floating settlements from this replay, in emission order.
    pub(super) floating_cash: Option<Vec<f64>>,
}

#[derive(Clone)]
pub(super) struct ReplayTemplate {
    pub(super) times: Vec<f64>,
    pub(super) step_dates: Vec<Option<Date>>,
    pub(super) static_cash: Vec<Vec<CashEvent>>,
    pub(super) balance_events: Vec<Vec<BalanceEvent>>,
    pub(super) floating: Vec<FloatingCoupon>,
    pub(super) floating_reset_ids: Vec<Vec<usize>>,
    pub(super) floating_accrual_start_ids: Vec<Vec<usize>>,
    pub(super) floating_payment_ids: Vec<Vec<usize>>,
    pub(super) floating_balance_ids: Vec<Vec<usize>>,
    pub(super) static_accruals: Vec<AccrualClaim>,
    pub(super) static_distributions: Vec<Vec<DistributionEvent>>,
    pub(super) static_redemption_pik: f64,
    pub(super) exercise: Vec<Vec<ExerciseDate>>,
    pub(super) decision_steps: Vec<usize>,
    pub(super) initial_outstanding: f64,
    pub(super) redemption_step: Option<usize>,
    pub(super) call_friction_cents: f64,
    pub(super) recovery_rate: f64,
    pub(super) return_floor: Option<ReturnFloorTemplate>,
    pub(super) historical_distribution_cash: f64,
    pub(super) historical_distribution_target_pv: f64,
    pub(super) make_whole_claims: Vec<MakeWholeClaim>,
    pub(super) make_whole_bases: Vec<MakeWholeBasis>,
    pub(super) max_rate_history_steps: usize,
}

#[derive(Default)]
pub(super) struct FloatingBuild {
    pub(super) nominal_dates: Vec<Date>,
    pub(super) day_count_context: Option<DayCountContext<'static>>,
    pub(super) reset: Option<Date>,
    pub(super) start: Option<Date>,
    pub(super) end: Option<Date>,
    pub(super) payment: Option<Date>,
    pub(super) day_count: Option<finstack_quant_core::dates::DayCount>,
    pub(super) accrual: f64,
    pub(super) base_index_rate: Option<f64>,
    /// The group holds the coupon's unsettled cash row.
    pub(super) has_cash: bool,
    /// The group holds the coupon's uncapitalized PIK row.
    pub(super) has_pik: bool,
}

#[derive(Clone)]
pub(super) struct LiveFloatingCheckpoint {
    pub(super) coupon_id: usize,
    pub(super) state: FloatingCouponReplayState,
}

#[derive(Clone)]
pub(super) struct ProductCheckpoint {
    pub(super) outstanding: f64,
    pub(super) cumulative_distribution_cash: f64,
    pub(super) cumulative_distribution_target_pv: f64,
    pub(super) live_floating: SmallVec<[LiveFloatingCheckpoint; 1]>,
}

#[derive(Clone)]
pub(super) struct TrainingCheckpoint {
    pub(super) factor: RatesCreditPathCheckpoint,
    pub(super) product: ProductCheckpoint,
}

pub(super) struct BlockPathRecord {
    pub(super) snapshots: Vec<DecisionSnapshot>,
    pub(super) terminal: Option<DecisionSnapshot>,
    pub(super) step_states: Vec<StepReplay>,
}

#[derive(Clone)]
pub(super) struct ReplayCursor {
    pub(super) floating_cash: Option<Vec<f64>>,
    pub(super) outstanding: f64,
    pub(super) cumulative_distribution_cash: f64,
    pub(super) cumulative_distribution_target_pv: f64,
    pub(super) floating: Vec<FloatingCouponReplayState>,
}

#[derive(Clone, Copy, Default)]
pub(super) struct StepReplay {
    pub(super) current_cash: f64,
    pub(super) reference_cash: f64,
    pub(super) outstanding: f64,
    pub(super) cumulative_distribution_cash: f64,
    pub(super) cumulative_distribution_target_pv: f64,
}

/// Weights of one lattice interval under the run's OAS.
#[derive(Clone, Copy)]
pub(super) struct IntervalTerms {
    /// Risk-free-plus-OAS discount factor times interval survival.
    pub(super) risky_df: f64,
    /// Discounted default weight of the interval (`continuous_frp_weight`).
    pub(super) frp_weight: f64,
}

/// Discount factor, over each interval, of the OAS on the short rate.
enum OasDiscount {
    /// One factor per interval: a continuous spread moves every rate alike.
    Constant(Vec<f64>),
    /// A periodic spread moves the continuous rate by an amount that depends on
    /// its level.
    ByRate {
        oas: LatticeSpread,
        years: Vec<f64>,
        /// Factors of the rate nodes paths usually visit.
        usual: BandTable<f64>,
    },
}

impl OasDiscount {
    /// `years` are the interval lengths; `tree` holds the nodes to tabulate.
    fn new(oas: LatticeSpread, years: Vec<f64>, tree: Option<&RatesCreditTree>) -> Result<Self> {
        if oas.is_constant() {
            let shift = oas.shift(0.0)?;
            return Ok(Self::Constant(
                years.iter().map(|dt| (-shift * dt).exp()).collect(),
            ));
        }
        let usual = match tree {
            Some(tree) => {
                let bands = (0..years.len()).map(|step| tree.usual_rate_nodes(step));
                BandTable::build(bands, |step, node| {
                    let rate = tree.state_at(step, node, 0)?.short_rate;
                    Ok::<_, Error>((-oas.shift(rate)? * years[step]).exp())
                })?
            }
            None => BandTable::default(),
        };
        Ok(Self::ByRate { oas, years, usual })
    }

    /// Factor over the interval starting at `factor`.
    #[inline]
    fn at(&self, factor: &RatesCreditPathState) -> Result<f64> {
        match self {
            Self::Constant(factors) => Ok(factors[factor.step]),
            Self::ByRate { oas, years, usual } => match usual.get(factor.step, factor.rate_node) {
                Some(discount) => Ok(discount),
                None => Ok((-oas.shift(factor.short_rate)? * years[factor.step]).exp()),
            },
        }
    }
}

/// Everything one pricing run reuses across paths: the replay's arithmetic with
/// the run's OAS, minus whatever depends on the sampled path.
pub(super) struct ReplayTerms {
    /// Discount factor of the OAS on the short rate.
    oas_df: OasDiscount,
    /// Product state per step, when no coupon re-fixes on the path: a fixed
    /// coupon bond's balance and cash are the same on every path.
    static_steps: Option<Vec<StepReplay>>,
    /// [`IntervalTerms`] of the rate nodes paths usually visit, when hazard is
    /// deterministic and rates are not, so survival over each interval does not
    /// depend on the path. Each interval pays two logarithms and an `expm1`,
    /// and tens of thousands of paths cross the same few nodes.
    intervals: Option<BandTable<IntervalTerms>>,
}

impl ReplayTerms {
    pub(super) fn new(
        template: &ReplayTemplate,
        tree: &RatesCreditTree,
        bond: &Bond,
        config: &BondLsmcConfig,
    ) -> Result<Self> {
        let static_steps = if template.floating.is_empty() {
            let mut cursor = ReplayCursor::new(template)?;
            Some(
                (0..template.times.len())
                    .map(|step| cursor.advance_step(template, bond, &[], step))
                    .collect::<Result<Vec<_>>>()?,
            )
        } else {
            None
        };
        let model = tree.get_config();
        let tabled = model.hazard_vol == 0.0 && model.rate_vol > 0.0;
        let years: Vec<f64> = template.times.windows(2).map(|t| t[1] - t[0]).collect();
        let steps = years.len();
        // The interval table already holds the OAS of the usual nodes.
        let oas_df = OasDiscount::new(config.oas, years, (!tabled).then_some(tree))?;
        let intervals = if tabled {
            let bands = (0..steps).map(|step| tree.usual_rate_nodes(step));
            Some(BandTable::build(bands, |step, node| {
                let factor = tree.state_at(step, node, 0)?;
                let interval_df = factor.discount_to_next * oas_df.at(&factor)?;
                Ok::<_, finstack_quant_core::Error>(IntervalTerms {
                    risky_df: interval_df * factor.survival_to_next,
                    frp_weight: continuous_frp_weight(interval_df, factor.survival_to_next)
                        .unwrap_or(f64::NAN),
                })
            })?)
        } else {
            None
        };
        Ok(Self {
            oas_df,
            static_steps,
            intervals,
        })
    }

    /// Product state at `step`, advancing `cursor` when it depends on the path.
    #[inline]
    pub(super) fn advance(
        &self,
        cursor: &mut ReplayCursor,
        template: &ReplayTemplate,
        bond: &Bond,
        path: &[RatesCreditPathState],
        step: usize,
    ) -> Result<StepReplay> {
        match &self.static_steps {
            Some(steps) => Ok(steps[step]),
            None => cursor.advance_step(template, bond, path, step),
        }
    }

    /// Whether the replay keeps no per-path step states.
    pub(super) fn product_is_static(&self) -> bool {
        self.static_steps.is_some()
    }

    /// State of `step` from the static table, or from a path's own record.
    #[inline]
    pub(super) fn step_state(
        &self,
        recorded: &[StepReplay],
        low_step: usize,
        step: usize,
    ) -> StepReplay {
        match &self.static_steps {
            Some(steps) => steps[step],
            None => recorded[step - low_step],
        }
    }

    /// Weights of the interval starting at `factor`.
    #[inline]
    pub(super) fn interval(&self, factor: &RatesCreditPathState) -> Result<IntervalTerms> {
        if let Some(terms) = self
            .intervals
            .as_ref()
            .and_then(|table| table.get(factor.step, factor.rate_node))
            // A NaN weight marks a node whose weight failed; recomputing it on
            // demand reports that failure only if a path reaches the node.
            .filter(|terms| !terms.frp_weight.is_nan())
        {
            return Ok(terms);
        }
        let interval_df = factor.discount_to_next * self.oas_df.at(factor)?;
        Ok(IntervalTerms {
            risky_df: interval_df * factor.survival_to_next,
            frp_weight: continuous_frp_weight(interval_df, factor.survival_to_next)?,
        })
    }
}

pub(super) struct ExerciseInputs<'a> {
    pub(super) bond: &'a Bond,
    pub(super) step: usize,
    pub(super) path: &'a [RatesCreditPathState],
    pub(super) outstanding: f64,
    pub(super) locked_coupon: f64,
    pub(super) coupon_states: &'a [FloatingCouponReplayState],
    pub(super) cumulative_distribution_cash: f64,
    pub(super) cumulative_distribution_target_pv: f64,
    pub(super) make_whole_policies: Option<&'a [RegressionPolicy]>,
}
