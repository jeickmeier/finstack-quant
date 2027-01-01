//! Core types and entry points for the revolving credit cashflow engine.

use std::sync::OnceLock;

use finstack_quant_core::Result;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
use finstack_quant_core::market_data::term_structures::ForwardCurve;
use finstack_quant_core::money::Money;

use finstack_quant_cashflows::builder::{CashFlowSchedule, FloatingRateSpec, SchedulePeriod};
use finstack_quant_core::cashflow::{CFKind, CashFlow, CashFlowParams};

use super::super::types::{DrawRepaySpec, RevolvingCredit};

/// Path data from 3-factor Monte Carlo simulation.
///
/// Contains the full trajectory of utilization, interest rates, and credit spreads
/// at each observation date (contractual accrual boundaries plus term-index
/// reset dates), enabling cashflow generation and survival probability
/// computation.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ThreeFactorPathData {
    /// Utilization trajectory at each payment date [0, 1]
    pub utilization_path: Vec<f64>,
    /// Rate trajectory for floating coupons. Deterministic-forward paths
    /// store raw curve-basis index rates; their baseline is annualized on each
    /// contractual coupon before spread, gearing and bounds are applied.
    /// Stochastic-rate paths store the ACT/365F model short rate, while explicit
    /// zero-volatility constant-rate paths store contractual rates.
    pub short_rate_path: Vec<f64>,
    /// Credit spread trajectory (for survival probability)
    pub credit_spread_path: Vec<f64>,
    /// Time points corresponding to each value: years from the commitment date
    /// on the ACT/365F model clock (`MC_CLOCK_DAY_COUNT`).
    pub time_points: Vec<f64>,
    /// Observation dates aligned with the trajectories: the contractual
    /// accrual boundaries plus every term-index reset date inside the facility
    /// life, sorted ascending. The name predates the separation of accrual,
    /// reset and adjusted payment dates.
    #[schemars(with = "Vec<finstack_quant_core::wire::DateWire>")]
    pub payment_dates: Vec<Date>,
    /// Dated pathwise discount factors from valuation, ordered by cash or recovery date.
    /// Present for fitted short-rate paths. Fixed and deterministic-forward paths use the market curve.
    #[schemars(with = "Option<Vec<(finstack_quant_core::wire::DateWire, f64)>>")]
    pub bank_discounts: Option<Vec<(Date, f64)>>,
}

impl ThreeFactorPathData {
    /// Validate the structural invariants of the path data.
    ///
    /// All four trajectories must be aligned 1:1 with `payment_dates`, there
    /// must be at least two points (a single point cannot define a period),
    /// `payment_dates` must be strictly increasing (the cashflow engine looks
    /// accrual boundaries up by binary search), and `time_points` must be
    /// strictly increasing. Downstream consumers
    /// index these vectors in lockstep — a length mismatch previously
    /// panicked deep inside the cashflow engine instead of returning an
    /// error.
    pub fn validate(&self) -> Result<()> {
        let n = self.payment_dates.len();
        if n < 2 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "ThreeFactorPathData requires at least 2 payment dates, got {n}"
            )));
        }
        let lens = [
            ("utilization_path", self.utilization_path.len()),
            ("short_rate_path", self.short_rate_path.len()),
            ("credit_spread_path", self.credit_spread_path.len()),
            ("time_points", self.time_points.len()),
        ];
        for (name, len) in lens {
            if len != n {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "ThreeFactorPathData {name} length ({len}) must match payment_dates ({n})"
                )));
            }
        }
        if self.payment_dates.windows(2).any(|w| w[1] <= w[0]) {
            return Err(finstack_quant_core::Error::Validation(
                "ThreeFactorPathData payment_dates must be strictly increasing".to_string(),
            ));
        }
        if self
            .time_points
            .windows(2)
            .any(|w| !w[0].is_finite() || !w[1].is_finite() || w[1] <= w[0])
        {
            return Err(finstack_quant_core::Error::Validation(
                "ThreeFactorPathData time_points must be finite and strictly increasing"
                    .to_string(),
            ));
        }
        if let Some(points) = &self.bank_discounts
            && (points.is_empty()
                || points.windows(2).any(|w| w[0].0 >= w[1].0)
                || points.iter().any(|(_, df)| !df.is_finite() || *df <= 0.0))
        {
            return Err(finstack_quant_core::Error::Validation(
                "fitted path bank discounts must be positive, finite and date ordered".into(),
            ));
        }
        Ok(())
    }
}

/// Enhanced cashflow schedule with embedded 3-factor path data.
///
/// Wraps a standard `CashFlowSchedule` with optional path data for stochastic simulations.
/// This enables downstream pricers to access both cashflows and the underlying state trajectories.
#[derive(Debug, Clone)]
pub struct PathAwareCashflowSchedule {
    /// Standard cashflow schedule
    pub schedule: CashFlowSchedule,
    /// Optional 3-factor path data (present for stochastic paths)
    pub path_data: Option<ThreeFactorPathData>,
}

/// Unified cashflow generator for revolving credit facilities.
///
/// Supports both deterministic (event-based) and stochastic (path-based) cashflow generation
/// with a single implementation of core calculation logic.
pub struct CashflowEngine<'a> {
    /// Reference to the facility being priced
    pub(super) facility: &'a RevolvingCredit,
    /// Optional market context for curve-based rate projections
    pub(super) market: Option<&'a MarketContext>,
    /// Canonical periods retaining contractual accrual and adjusted payment dates.
    pub(super) payment_periods: Vec<SchedulePeriod>,
    /// Contractual periods of the revolving phase, which an early end does not cut.
    /// They set the deposit that a custom index is fixed for.
    pub(super) index_periods: Vec<SchedulePeriod>,
    /// Contractual reset dates for floating rate fixings (if applicable)
    pub(super) reset_dates: Option<Vec<Date>>,
    /// Projected term index per reset date, filled on first use. The curve is
    /// fixed for the engine's life, so Monte Carlo paths share one projection.
    pub(super) term_indices: Vec<OnceLock<f64>>,
    /// Day count convention for accrual calculations
    pub(super) day_count: DayCount,
    /// Valuation date (cashflows before this are excluded)
    pub(super) as_of: Date,
    /// Optional historical fixing series for the floating rate index.
    /// Published resets require an exact fixing in the selected information
    /// snapshot. A pending observation is projected from the named curve.
    pub(super) fixing_series: Option<&'a ScalarTimeSeries>,
    /// Dynamic schedule adjustments applied on top of contractual terms.
    pub(super) adjustments: crate::loan_terms::LoanScheduleAdjustments<'a>,
    /// Effective maturity date (contractual maturity or accelerated maturity).
    pub(super) effective_maturity: Date,
    /// Include issue-date opening funding and upfront fee flows when `as_of == issue_date`
    /// (used by origination EIR so upfront fees and opening funding share one canonical source).
    pub(super) include_origination_flows: bool,
}

/// Contractual periods up to the term-out conversion, or to maturity without one.
fn revolving_periods(facility: &RevolvingCredit) -> Result<Vec<SchedulePeriod>> {
    let end = facility
        .term_out
        .as_ref()
        .map_or(facility.maturity, |spec| spec.conversion_date);
    super::super::schedule_projection::build_payment_periods_to(facility, end, end)
}

/// One empty projection slot per reset date.
fn unprojected(reset_dates: &Option<Vec<Date>>) -> Vec<OnceLock<f64>> {
    let resets = reset_dates.as_ref().map_or(0, Vec::len);
    std::iter::repeat_with(OnceLock::new).take(resets).collect()
}

pub(super) struct StochasticRateCurves {
    pub(super) overnight_fwd: Option<(
        std::sync::Arc<ForwardCurve>,
        finstack_quant_cashflows::builder::FloatingLegCompounding,
    )>,
    pub(super) hw_term_curves: Option<(
        std::sync::Arc<ForwardCurve>,
        std::sync::Arc<finstack_quant_core::market_data::term_structures::DiscountCurve>,
        finstack_quant_models::rates::hull_white::HullWhiteParams,
    )>,
    pub(super) deterministic_fwd: Option<std::sync::Arc<ForwardCurve>>,
}

impl<'a> CashflowEngine<'a> {
    pub(super) fn period_day_count_context(
        &self,
        period_start: Date,
        period_end: Date,
    ) -> finstack_quant_core::dates::DayCountContext<'_> {
        super::super::schedule_projection::accrual_context(
            self.day_count,
            self.facility.frequency,
            (period_start, period_end),
        )
    }

    pub(super) fn notional_flow(date: Date, cash: Money) -> Result<CashFlow> {
        // The par change equals the cash (record CORE-CONVENTIONS-015 #4).
        CashFlowParams::new(date, None, cash, CFKind::Notional, 0.0, None)
            .with_principal(cash.checked_neg(), date)
            .build()
    }

    /// Retire the exact drawn stock at contractual maturity, settling cash on its payment date.
    pub(super) fn push_terminal_repayment(
        &self,
        flows: &mut Vec<CashFlow>,
        drawn: Money,
    ) -> Result<()> {
        let terminal = self
            .payment_periods
            .last()
            .ok_or(finstack_quant_core::InputError::TooFewPoints)?;
        if drawn.amount_decimal().is_zero() {
            return Ok(());
        }
        let (row_date, cash) = if terminal.get_payment_date() > self.as_of {
            (terminal.get_payment_date(), drawn)
        } else if terminal.get_accrual_end() >= self.as_of {
            // Preceding settlement can retire cash before contractual principal.
            (terminal.get_accrual_end(), Money::zero(drawn.currency()))
        } else {
            return Ok(());
        };
        flows.push(
            CashFlowParams::new(row_date, None, cash, CFKind::Notional, 0.0, None)
                .with_principal(drawn.checked_neg(), terminal.get_accrual_end())
                .build()?,
        );
        Ok(())
    }

    pub(super) fn schedule_meta(&self) -> finstack_quant_cashflows::builder::CashFlowMeta {
        finstack_quant_cashflows::builder::CashFlowMeta {
            coupon_calculations: Vec::new(),
            retained_fixings: None,
            overnight_coupons: Vec::new(),
            projected_fixings: Vec::new(),
            representation: finstack_quant_cashflows::builder::CashflowRepresentation::Projected,
            calendar_ids: Vec::new(),
            commitment: Some(self.facility.commitment),
            issue_date: Some(self.facility.issue_date),
            maturity: Some(self.effective_maturity),
        }
    }

    /// Projected term index for the fixing that takes effect on `reset_effective`.
    pub(super) fn term_index_rate(
        &self,
        spec: &FloatingRateSpec,
        fwd: &ForwardCurve,
        reset_effective: Date,
    ) -> Result<f64> {
        let resets = self.reset_dates.as_deref().unwrap_or_default();
        let slot = resets
            .binary_search(&reset_effective)
            .ok()
            .and_then(|index| self.term_indices.get(index));
        if let Some(rate) = slot.and_then(OnceLock::get) {
            return Ok(*rate);
        }
        let rate = super::super::schedule_projection::project_term_index(
            self.facility,
            spec,
            fwd,
            &self.index_periods,
            resets,
            reset_effective,
        )?;
        Ok(slot.map_or(rate, |slot| *slot.get_or_init(|| rate)))
    }

    /// Export only contractual forwards actually used to anchor the simulation.
    /// Each reset slot is shared by all paths. Neither simulated short rates nor
    /// path-averaged coupon cash is a raw projection of the contractual index.
    pub(crate) fn projected_term_fixings(
        &self,
    ) -> Result<Vec<finstack_quant_cashflows::fixings::ProjectedFixing>> {
        use finstack_quant_cashflows::builder::RateSpec;
        use finstack_quant_cashflows::fixings::ProjectedFixing;

        let RateSpec::Floating(spec) = &self.facility.rate else {
            return Ok(Vec::new());
        };
        let mut observations = Vec::new();
        for (&effective, slot) in self.reset_dates.iter().flatten().zip(&self.term_indices) {
            if let Some(&rate) = slot.get() {
                let fixing = super::super::schedule_projection::floating_fixing_date(
                    spec,
                    effective,
                    self.facility,
                )?;
                observations.push(ProjectedFixing::new(
                    spec.index_id.as_str(),
                    fixing,
                    rate,
                    self.as_of,
                    spec.get_forward_curve_id()?.as_str(),
                )?);
            }
        }
        Ok(observations)
    }

    pub(super) fn resolve_rate_curves(
        &self,
        has_bank_discounts: bool,
    ) -> Result<StochasticRateCurves> {
        use crate::revolving_credit::types::InterestRateProcessSpec;
        let hw_params = match &self.facility.draw_repay_spec {
            DrawRepaySpec::Stochastic(spec) => match spec
                .mc_config
                .as_ref()
                .and_then(|c| c.interest_rate_process.as_ref())
            {
                Some(InterestRateProcessSpec::HullWhite1F {
                    hw1f_mean_reversion,
                    hw1f_sigma,
                }) => Some(
                    finstack_quant_models::rates::hull_white::HullWhiteParams::constant(
                        *hw1f_mean_reversion,
                        *hw1f_sigma,
                    )?,
                ),
                None => None,
            },
            DrawRepaySpec::Deterministic(_) => None,
        };
        let (overnight_fwd, hw_term_curves) = match &self.facility.rate {
            finstack_quant_cashflows::builder::RateSpec::Floating(spec) => {
                let overnight =
                    super::super::schedule_projection::resolved_overnight_compounding(spec)?;
                match (self.market, overnight) {
                    (Some(market), Some(compounding)) => (
                        Some((
                            market.get_forward(spec.get_forward_curve_id()?.as_str())?,
                            compounding,
                        )),
                        None,
                    ),
                    (Some(market), None) if has_bank_discounts => {
                        let hw = hw_params.ok_or_else(|| {
                            finstack_quant_core::Error::Validation(format!(
                                "RevolvingCredit '{}': stochastic term-index projection with \
                                 pathwise bank discounts requires InterestRateProcessSpec::HullWhite1F",
                                self.facility.id
                            ))
                        })?;
                        (
                            None,
                            Some((
                                market.get_forward(spec.get_forward_curve_id()?.as_str())?,
                                market.get_discount(self.facility.discount_curve_id.as_str())?,
                                hw,
                            )),
                        )
                    }
                    (None, _) if has_bank_discounts => {
                        return Err(finstack_quant_core::Error::Validation(format!(
                            "Market context required to project the '{}' index over a \
                             stochastic short-rate path",
                            spec.index_id
                        )));
                    }
                    _ => (None, None),
                }
            }
            finstack_quant_cashflows::builder::RateSpec::Fixed { .. } => (None, None),
        };
        let deterministic_forward_mode = !has_bank_discounts
            && matches!(
                &self.facility.draw_repay_spec,
                DrawRepaySpec::Stochastic(spec)
                    if spec.mc_config.as_ref().and_then(|config| config.interest_rate_process.as_ref()).is_none()
            );
        let deterministic_fwd = match (&self.facility.rate, deterministic_forward_mode) {
            (finstack_quant_cashflows::builder::RateSpec::Floating(spec), true)
                if overnight_fwd.is_none() =>
            {
                let market = self.market.ok_or_else(|| {
                    finstack_quant_core::Error::Validation(
                        "Market context required for a deterministic-forward revolving-credit path"
                            .into(),
                    )
                })?;
                Some(market.get_forward(spec.get_forward_curve_id()?.as_str())?)
            }
            _ => None,
        };
        Ok(StochasticRateCurves {
            overnight_fwd,
            hw_term_curves,
            deterministic_fwd,
        })
    }

    pub(super) fn observed_fixing(
        &self,
        spec: &FloatingRateSpec,
        fixing_date: Date,
    ) -> Result<Option<f64>> {
        let cutoff = self
            .market
            .map_or(self.as_of, |market| market.get_information_date(self.as_of));
        let published_today = self
            .market
            .is_some_and(|market| market.get_fixing_published(spec.index_id.as_str(), cutoff));
        let fixing = finstack_quant_cashflows::builder::observed_index_fixing(
            fixing_date,
            self.fixing_series,
            spec.index_id.as_str(),
            cutoff,
            published_today,
        )?;
        if fixing.is_some()
            && let Some(actual) = self.fixing_series.and_then(|series| series.currency())
            && actual != self.facility.commitment.currency()
        {
            return Err(finstack_quant_core::Error::CurrencyMismatch {
                expected: self.facility.commitment.currency(),
                actual,
            });
        }
        Ok(fixing)
    }

    /// Create a new cashflow engine.
    ///
    /// # Arguments
    ///
    /// * `facility` - The revolving credit facility
    /// * `market` - Optional market context for floating rate projections
    /// * `as_of` - Valuation date
    /// * `fixing_series` - Optional historical fixings for the floating rate index.
    ///   The exact fixing is required once the selected market snapshot marks a
    ///   release as published. The optional curve supplies unpublished resets.
    ///
    /// # Returns
    ///
    /// A new engine instance ready to generate cashflows
    pub fn new(
        facility: &'a RevolvingCredit,
        market: Option<&'a MarketContext>,
        as_of: Date,
        fixing_series: Option<&'a ScalarTimeSeries>,
    ) -> Result<Self> {
        let payment_periods = super::super::schedule_projection::build_payment_periods(facility)?;
        let reset_dates = super::super::schedule_projection::build_reset_dates(facility)?;
        let day_count = facility.day_count;

        Ok(Self {
            facility,
            market,
            payment_periods,
            index_periods: revolving_periods(facility)?,
            term_indices: unprojected(&reset_dates),
            reset_dates,
            day_count,
            as_of,
            fixing_series,
            adjustments: crate::loan_terms::LoanScheduleAdjustments::default(),
            effective_maturity: facility.maturity,
            include_origination_flows: false,
        })
    }

    /// Cumulative margin delta (contractual + dynamic adjustments) in force on `date`.
    pub(super) fn effective_margin_delta_bp_at(&self, date: Date) -> f64 {
        use rust_decimal::prelude::ToPrimitive;
        let dynamic: f64 = self
            .adjustments
            .margin_steps
            .iter()
            .filter(|step| step.date <= date)
            .map(|step| step.delta_bp.to_f64().unwrap_or_default())
            .sum();
        self.facility.margin_delta_bp_at(date) + dynamic
    }

    /// Deterministic schedule of `facility` on `market`, with the index's
    /// historical fixings applied to resets before `as_of` and `adjustments`
    /// applied to balances, margins, draw stops, and maturity.
    pub(crate) fn deterministic(
        facility: &'a RevolvingCredit,
        market: &'a MarketContext,
        as_of: Date,
        adjustments: &crate::loan_terms::LoanScheduleAdjustments<'a>,
    ) -> Result<PathAwareCashflowSchedule> {
        let fixings = super::super::schedule_projection::resolve_fixings(facility, market)?;
        let effective_maturity = adjustments
            .accelerated_maturity
            .map_or(facility.maturity, |m| m.min(facility.maturity));
        // The revolving periods run to the term-out conversion, if there is one.
        let revolving_end = facility
            .term_out
            .as_ref()
            .map(|spec| spec.conversion_date)
            .filter(|conversion| effective_maturity <= *conversion);
        let payment_periods = super::super::schedule_projection::build_payment_periods_to(
            facility,
            revolving_end.unwrap_or(facility.maturity),
            effective_maturity,
        )?;
        let reset_dates = super::super::schedule_projection::build_reset_dates(facility)?;
        let engine = Self {
            facility,
            market: Some(market),
            payment_periods,
            index_periods: revolving_periods(facility)?,
            term_indices: unprojected(&reset_dates),
            reset_dates,
            day_count: facility.day_count,
            as_of,
            fixing_series: fixings,
            adjustments: adjustments.clone(),
            effective_maturity,
            include_origination_flows: false,
        };
        engine.generate_deterministic()
    }

    /// Deterministic origination schedule anchored at `facility.issue_date`,
    /// including issue-date opening funding and upfront fee flows in the
    /// canonical ledger (Record 10 §7).
    pub(crate) fn origination_deterministic(
        facility: &'a RevolvingCredit,
        market: &'a MarketContext,
    ) -> Result<CashFlowSchedule> {
        let fixings = super::super::schedule_projection::resolve_fixings(facility, market)?;
        let payment_periods = super::super::schedule_projection::build_payment_periods(facility)?;
        let reset_dates = super::super::schedule_projection::build_reset_dates(facility)?;
        let engine = Self {
            facility,
            market: Some(market),
            payment_periods,
            index_periods: revolving_periods(facility)?,
            term_indices: unprojected(&reset_dates),
            reset_dates,
            day_count: facility.day_count,
            as_of: facility.issue_date,
            fixing_series: fixings,
            adjustments: crate::loan_terms::LoanScheduleAdjustments::default(),
            effective_maturity: facility.maturity,
            include_origination_flows: true,
        };
        Ok(engine.generate_deterministic()?.schedule)
    }

    /// Generate deterministic cashflows (no path data).
    ///
    /// Uses the facility's `DrawRepaySpec::Deterministic` events to construct
    /// the cashflow schedule with intra-period event slicing.
    ///
    /// # Returns
    ///
    /// A schedule with no embedded path data
    pub fn generate_deterministic(&self) -> Result<PathAwareCashflowSchedule> {
        let schedule = self.build_deterministic_schedule()?;
        Ok(PathAwareCashflowSchedule {
            schedule,
            path_data: None,
        })
    }

    /// Generate cashflows for a single MC path from 3-factor model.
    ///
    /// Uses utilization, rate, and spread trajectories to generate cashflows
    /// period by period.
    ///
    /// # Arguments
    ///
    /// * `path_data` - 3-factor trajectories for this path
    ///
    /// # Returns
    ///
    /// A schedule with embedded path data
    pub fn generate_stochastic_path(
        &self,
        path_data: ThreeFactorPathData,
    ) -> Result<PathAwareCashflowSchedule> {
        path_data.validate()?;
        let schedule = self.build_path_schedule(&path_data)?;
        Ok(PathAwareCashflowSchedule {
            schedule,
            path_data: Some(path_data),
        })
    }

    /// The drawn balance at `check_date` must fit the effective limit in force there,
    /// and LC events must lie strictly after `issue_date`.
    pub(super) fn check_anchor_capacity(&self, check_date: Date, drawn: Money) -> Result<()> {
        let limit = self.facility.effective_limit_at(check_date);
        let lc = self.facility.lc_outstanding_at(check_date)?;
        let usage = drawn.checked_sum_exact([lc])?;
        if usage.amount_decimal() > limit.amount_decimal() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "RevolvingCredit drawn {} plus letters of credit {} exceeds the \
                 effective limit {} in force on {check_date}",
                drawn, lc, limit
            )));
        }
        if let Some(event) = self
            .facility
            .lc
            .iter()
            .flat_map(|lc| lc.events.iter())
            .find(|event| event.date <= self.facility.issue_date)
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "RevolvingCredit LC event dated {} is on or before the commitment date {}; \
                 date LC events strictly after issue_date",
                event.date, self.facility.issue_date
            )));
        }
        Ok(())
    }

    /// Last reset-effective date at or before `date` (falls back to `date`
    /// itself when the facility has no reset grid).
    pub(super) fn reset_effective_at(&self, date: Date) -> Date {
        self.reset_dates
            .as_ref()
            .and_then(|dates| dates.iter().rev().find(|&&reset| reset <= date).copied())
            .unwrap_or(date)
    }

    /// Append the upfront fee (single source of truth, Record 10 §7),
    /// commitment-reduction fees on step-downs, and scheduled fixed fees
    /// dated after `as_of` (or on `issue_date` for origination schedules)
    /// and on or before `effective_maturity`.
    pub(super) fn push_scheduled_fees(&self, flows: &mut Vec<CashFlow>) -> Result<()> {
        let upfront = self.facility.upfront_fee_amount()?;
        if !upfront.amount_decimal().is_zero()
            && (self.facility.issue_date > self.as_of || self.include_origination_flows)
            && self.facility.issue_date <= self.effective_maturity
        {
            flows.push(
                CashFlowParams::new(
                    self.facility.issue_date,
                    None,
                    upfront,
                    CFKind::Fee,
                    0.0,
                    None,
                )
                .build()?,
            );
        }
        for (date, fee) in self.facility.commitment_step_fees(self.as_of)? {
            if date <= self.effective_maturity {
                flows.push(CashFlowParams::new(date, None, fee, CFKind::Fee, 0.0, None).build()?);
            }
        }
        for (date, fee) in self.facility.scheduled_fees_after(self.as_of) {
            if date <= self.effective_maturity {
                flows.push(CashFlowParams::new(date, None, fee, CFKind::Fee, 0.0, None).build()?);
            }
        }
        Ok(())
    }
}

/// Drawn balance of a deterministic facility on `target_date`.
///
/// Starts from `drawn` at `issue_date` and replays the draw/repay events dated
/// strictly after `issue_date` up to and including `target_date`, including any
/// historical events in `(issue_date, as_of]` (Record 10 §1). When no
/// historical events precede `as_of`, dates on or before `as_of` return
/// `drawn`.
///
/// # Arguments
///
/// * `facility` - Facility with a `DrawRepaySpec::Deterministic` schedule;
///   a stochastic facility is a validation error.
/// * `as_of` - Valuation date (preserved in signature for caller context).
/// * `target_date` - Date the balance is wanted for; events dated on it are
///   applied.
///
/// # Errors
///
/// Returns a validation error for a stochastic facility, or when a replayed
/// event would breach the commitment or repay more than the balance.
pub fn calculate_drawn_balance_at_date(
    facility: &RevolvingCredit,
    as_of: Date,
    target_date: Date,
) -> Result<Money> {
    let _ = as_of;
    let mut draw_repay_events = match &facility.draw_repay_spec {
        DrawRepaySpec::Deterministic(events) => events.clone(),
        DrawRepaySpec::Stochastic(_) => {
            return Err(finstack_quant_core::Error::Validation(
                "calculate_drawn_balance_at_date requires DrawRepaySpec::Deterministic".to_string(),
            ));
        }
    };
    draw_repay_events.sort_by_key(|event| event.date);

    facility.drawn_balance_at(&draw_repay_events, facility.issue_date, target_date)
}
