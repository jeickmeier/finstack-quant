//! Tree-based pricing engine for callable term loans.
//!
//! This module provides market-style optionality pricing for term loans with borrower
//! call schedules, using backward induction on a tree.
//!
//! # Borrower call rule
//!
//! `ModelConfig` selects one of three rules for using a live call: an optimal
//! call at the call price (neither input set), a cutoff above it
//! (`call_friction_cents`), or a yearly call rate that moves smoothly with the
//! loan's value ([`CallRateModel`] in `call_rate`). The lender receives the
//! contractual call price under each.
//!
//! # Model routing
//!
//! A loan with an explicit `credit_curve_id` prices on the two-factor
//! rates-credit lattice; without one it prices on the risk-free short-rate
//! tree. Nothing is inferred from curve naming conventions.
//!
//! On that lattice the second factor has two uses ([`CreditFactor`]). To value a
//! loan from its curves it is the default intensity, with recovery. To price at
//! an OAS, which is the loan's whole spread over the risk-free curve, it is the
//! movement of that spread: every promised payment is made and discounted at the
//! risk-free rate plus the spread, so no default loss is counted twice.
//!
//! On the rates-credit path every model input comes from
//! [`resolve_rates_credit_config`], so the four volatility regimes
//! (deterministic/stochastic rates × deterministic/stochastic credit) are
//! selected purely by `ModelConfig` — `hw1f_sigma`, `hazard_sigma`, the
//! two mean reversions, and `rate_credit_correlation`. There are no
//! engine-side volatility defaults: an unset volatility means a deterministic
//! factor, not a hidden regime. Hazard inputs on a loan with no credit curve
//! are rejected rather than ignored, since the short-rate tree has no hazard
//! factor to apply them to.
//!
//! A floating-rate loan on the rates-only tree is rejected when short-rate
//! volatility is positive: that tree can only book today's projected coupons.
//! Set `hw1f_sigma` to zero for a frozen projection, or supply
//! `credit_curve_id` so the rates-credit lattice can replay future resets.
//!
//! `hazard_sigma` is an **absolute** hazard-rate volatility, not a
//! relative credit-spread volatility; see
//! [`models::credit::market_anchored`](finstack_quant_models::credit::market_anchored)
//! for the conversion from a market-quoted fractional spread vol.
//!
//! With a positive `hw1f_sigma`, future floating resets re-fix off the rate
//! node (see [`RatesCreditTree::price_with_node_coupons`]): the
//! full signed coupon replaces its ordinary settlement exactly once.
//! Each fixing, deposit endpoint and payment must have a node. A live
//! intervening call, path-dependent principal or future floating PIK
//! requires an instrument with enough state to carry the pending claim.

use crate::bond::pricing::tree::config::resolve_rates_credit_config;
use crate::oas_solve::{check_held_today, largest_oas_bp, solve_oas_bp};
use crate::rates_credit::{
    CreditFactor, build_rates_credit_targets, build_subdaily_rates_credit_targets,
    daily_grid_layout_with_substeps, recovery_pv, report_spread_factor,
};
use crate::term_loan::TermLoan;
use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_core::Result;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::Compounding;
use finstack_quant_core::money::Money;
use finstack_quant_models::trees::short_rate_tree::{ShortRateTree, ShortRateTreeConfig};
use finstack_quant_models::trees::tree_framework::{
    CallCap, CallExercise, CallRate, LatticeSpread, NodeClaim, NodeState, TreeValuator,
};
use finstack_quant_models::trees::two_factor_rates_credit::{NodeCoupon, RatesCreditTree};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::pricing_overrides::CallRateModel;
use finstack_quant_valuations_core::pricer::{
    InstrumentType, ModelKey, Pricer, PricerKey, PricingError,
};
use finstack_quant_valuations_core::results::ValuationResult;

/// Reject hazard-model inputs on a loan that never reaches the rates-credit
/// lattice.
///
/// Without a `credit_curve_id` the callable loan prices on the short-rate
/// tree, which has no hazard factor. Silently ignoring a configured hazard
/// volatility or rate/credit correlation would leave the user believing they
/// selected a credit regime that was never applied.
fn reject_inert_hazard_inputs(loan: &TermLoan) -> Result<()> {
    let model = &loan.instrument_pricing_overrides.model_config;
    let configured = [
        ("hazard_sigma", model.hazard_sigma),
        ("hazard_mean_reversion", model.hazard_mean_reversion),
        ("rate_credit_correlation", model.rate_credit_correlation),
    ]
    .into_iter()
    .filter_map(|(label, value)| value.map(|_| label))
    .collect::<Vec<_>>();
    if configured.is_empty() {
        return Ok(());
    }
    Err(finstack_quant_core::Error::Validation(format!(
        "TermLoan '{}' sets {} but has no credit_curve_id, so it prices on the \
         risk-free short-rate tree where the hazard factor does not exist. Set \
         credit_curve_id to opt into the rates-credit lattice, or remove the \
         hazard inputs.",
        loan.id,
        configured.join(", ")
    )))
}

/// Reject floating coupons on a stochastic rates-only tree.
fn reject_stochastic_short_rate_floating(loan: &TermLoan, rate_volatility: f64) -> Result<()> {
    if rate_volatility <= 0.0 || !matches!(loan.rate, RateSpec::Floating(_)) {
        return Ok(());
    }
    Err(finstack_quant_core::Error::Validation(format!(
        "TermLoan '{}' selects stochastic rates-only tree pricing for a floating \
         coupon, but that tree preprojects coupons. Use a credit_curve_id so the \
         rates-credit lattice can replay future resets, or set hw1f_sigma to zero.",
        loan.id
    )))
}

/// Exact integer lattice step index for a mandatory civil date on a uniform
/// ACT/365F grid over `[origin, origin + horizon_days]` with `steps` intervals.
///
/// Requires `steps * elapsed_days == j * horizon_days` identically (Rec 08 §4).
/// Never snaps, rounds, or splits off-grid dates.
fn exact_step(date: Date, origin: Date, horizon_days: u64, steps: usize) -> Result<usize> {
    if date < origin {
        return Err(finstack_quant_core::Error::Validation(format!(
            "tree event date {date} precedes valuation origin {origin}"
        )));
    }
    let elapsed_days = u64::try_from((date - origin).whole_days()).map_err(|_| {
        finstack_quant_core::Error::Validation(format!(
            "invalid elapsed days from {origin} to {date}"
        ))
    })?;
    if elapsed_days > horizon_days {
        return Err(finstack_quant_core::Error::Validation(format!(
            "tree event date {date} exceeds tree horizon ({horizon_days} days from {origin})"
        )));
    }
    let numer = u128::from(steps as u64) * u128::from(elapsed_days);
    let denom = u128::from(horizon_days);
    if numer % denom != 0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "tree event date {date} ({elapsed_days} days from {origin} on a {horizon_days}-day \
             horizon) does not land on an exact integer step for tree_steps={steps}; choose a \
             multiple of the exact alignment grid or set model_config.substeps_per_day"
        )));
    }
    usize::try_from(numer / denom).map_err(|_| {
        finstack_quant_core::Error::Validation("exact tree step index overflow".into())
    })
}

/// Exact civil date represented by lattice step `step`, or `None` for an
/// interior fractional-day numerical node (Rec 08 §4).
fn exact_step_date(
    origin: Date,
    horizon_days: u64,
    steps: usize,
    step: usize,
) -> Result<Option<Date>> {
    let numer = u128::from(step as u64) * u128::from(horizon_days);
    let denom = u128::from(steps as u64);
    if numer % denom != 0 {
        return Ok(None);
    }
    let elapsed_days = i64::try_from(numer / denom).map_err(|_| {
        finstack_quant_core::Error::Validation("tree step date offset overflow".into())
    })?;
    origin
        .checked_add(time::Duration::days(elapsed_days))
        .ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "cannot advance tree grid date by {elapsed_days} days from {origin}"
            ))
        })
        .map(Some)
}

/// Replay exact step-indexed economic balance events to capture pre-payment
/// outstanding principal at each tree step.
fn economic_outstanding_on_step_grid(
    initial_outstanding: f64,
    outstanding_events: &[(usize, f64)],
    num_steps: usize,
) -> Vec<f64> {
    let mut call_outstanding = Vec::with_capacity(num_steps);
    let mut outstanding = initial_outstanding;
    let mut event_index = 0;

    for step in 0..num_steps {
        while event_index < outstanding_events.len() && outstanding_events[event_index].0 < step {
            outstanding = outstanding_events[event_index].1;
            event_index += 1;
        }
        call_outstanding.push(outstanding.max(0.0));
    }

    call_outstanding
}

/// Replay exact step-indexed recovery exposure deltas (Rec 08 §5): cash
/// principal repayments reduce recoverable par on their actual cash-payment
/// boundary, while non-cash capitalization/write-downs act on their economic
/// dates. Returns the recoverable par remaining after step `step` settles.
fn recovery_outstanding_on_step_grid(
    initial_recovery_par: f64,
    recovery_deltas: &[(usize, f64)],
    num_steps: usize,
) -> Vec<f64> {
    let mut recovery_outstanding = Vec::with_capacity(num_steps);
    let mut outstanding = initial_recovery_par;
    let mut event_index = 0;

    for step in 0..num_steps {
        while event_index < recovery_deltas.len() && recovery_deltas[event_index].0 <= step {
            outstanding += recovery_deltas[event_index].1;
            event_index += 1;
        }
        recovery_outstanding.push(outstanding.max(0.0));
    }

    recovery_outstanding
}

/// Short-rate volatility of the risk-free short-rate tree (no credit curve)
/// when `model_config.hw1f_sigma` is unset on a fixed-rate loan. The
/// rates-credit path takes its volatilities from
/// [`resolve_rates_credit_config`].
const DEFAULT_RATE_VOLATILITY: f64 = 0.01;

/// Which claim the valuation-origin tree prices: the full holder claim at
/// `as_of`, or the buyer's settlement claim starting on `settlement` (valued
/// at `as_of`, Rec 08 §3 & §8).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ClaimScope {
    /// Holder claim: all flows strictly after `as_of` and calls from `as_of`.
    Holder,
    /// Buyer settlement claim: flows strictly after `settlement` and calls
    /// from `settlement`, valued at `as_of`.
    Buyer { settlement: Date },
}

/// Inputs bundled for [`TermLoanValuator::new`] to stay within clippy's
/// argument-count limit.
struct ValuatorBuildParams {
    as_of: Date,
    horizon_date: Date,
    horizon_days: u64,
    tree_steps: usize,
    recovery_rate: Option<f64>,
    scope: ClaimScope,
}

/// Calibrated tree plus valuator shared by direct PV and OAS solves.
enum PreparedTree {
    /// Joint rates-credit lattice with optional node-dependent coupons.
    RatesCredit {
        tree: Box<RatesCreditTree>,
        valuator: TermLoanValuator,
        node_coupons: Vec<NodeCoupon>,
    },
    /// Risk-free short-rate tree.
    ShortRate {
        tree: Box<ShortRateTree>,
        valuator: TermLoanValuator,
    },
}

impl PreparedTree {
    fn valuator(&self) -> &TermLoanValuator {
        match self {
            Self::RatesCredit { valuator, .. } | Self::ShortRate { valuator, .. } => valuator,
        }
    }

    fn valuator_mut(&mut self) -> &mut TermLoanValuator {
        match self {
            Self::RatesCredit { valuator, .. } | Self::ShortRate { valuator, .. } => valuator,
        }
    }

    /// Pricing schedule the valuator was built from.
    fn schedule(&self) -> &finstack_quant_cashflows::builder::CashFlowSchedule {
        &self.valuator().schedule
    }
}

/// Term loan valuator for tree-based callable pricing on exact integer
/// ACT/365F grids rooted at the valuation origin `as_of` (Rec 08 §3 & §4).
///
/// Implements `TreeValuator` by mapping dated loan cashflows and call schedules
/// onto exact integer step indices with zero snapping or timing corrections.
/// Call redemption is dirty: clean strike plus cash accrued at the step date.
struct TermLoanValuator {
    loan: TermLoan,
    /// Coupon + fee cashflows by exact step (paid regardless of call decision).
    coupon_fee_vec: Vec<f64>,
    /// Scheduled principal cashflows by exact step (only received if not called).
    principal_vec: Vec<f64>,
    /// Dirty call redemption by exact civil-date step (pre-exercise outstanding
    /// × clean price plus cash accrued). `None` on non-callable or
    /// fractional-day numerical steps.
    call_vec: Vec<Option<f64>>,
    /// Outstanding principal (pre-exercise) corresponding to `call_vec` steps.
    call_outstanding_vec: Vec<Option<f64>>,
    /// Outstanding principal at start of step (used for friction and call strike).
    outstanding_vec: Vec<f64>,
    /// Outstanding after scheduled payments at this step (recovery over the
    /// next interval if the loan is held).
    recovery_outstanding_vec: Vec<f64>,
    /// Recovery rate of the hazard curve; `None` when the tree has no default.
    recovery_rate: Option<f64>,
    /// Part of the OAS that the tree's second factor carries, as a decimal rate.
    /// The factor cannot go below zero, so under [`CreditFactor::Spread`] it is
    /// raised by this much and the OAS on the short rate lowered to match.
    spread_in_factor: f64,
    /// Compounding of the spread the tree is priced at.
    spread_compounding: Compounding,
    /// Call friction in cents per 100 of outstanding, used when `call_rate` is
    /// unset.
    call_friction_cents: f64,
    /// Call-rate rule selected in place of friction.
    call_rate: Option<CallRateModel>,
    /// Resolved call rate by step under `call_rate`; empty otherwise. `None`
    /// where the loan cannot be called or has nothing outstanding to call.
    call_rate_vec: Vec<Option<CallRate>>,
    /// Exact calendar date of each step, or `None` on fractional-day nodes.
    step_dates: Vec<Option<Date>>,
    /// Uniform ACT/365F tree time grid from valuation origin `as_of`.
    time_steps: Vec<f64>,
    folded: Vec<NodeCoupon>,
    /// Step index of the settlement date when pricing a buyer claim, else `0`.
    settlement_step: usize,
    /// Pricing schedule (fixings applied) the step vectors were built from.
    schedule: finstack_quant_cashflows::builder::CashFlowSchedule,
}

impl TermLoanValuator {
    fn new(
        loan: TermLoan,
        market: &MarketContext,
        schedule: finstack_quant_cashflows::builder::CashFlowSchedule,
        params: ValuatorBuildParams,
    ) -> Result<Self> {
        use finstack_quant_core::cashflow::CFKind;

        let origin = params.as_of;
        let horizon_date = params.horizon_date;
        let horizon_days = params.horizon_days;
        let tree_steps = params.tree_steps;
        let time_to_maturity = horizon_days as f64 / 365.0;
        let num_steps = tree_steps + 1;
        let time_steps: Vec<f64> = (0..=tree_steps)
            .map(|i| time_to_maturity * (i as f64 / tree_steps as f64))
            .collect();
        let step_dates: Vec<Option<Date>> = (0..=tree_steps)
            .map(|step| exact_step_date(origin, horizon_days, tree_steps, step))
            .collect::<Result<Vec<_>>>()?;

        let (flow_cutoff, call_cutoff, settlement_step) = match params.scope {
            ClaimScope::Holder => (origin, origin, 0),
            ClaimScope::Buyer { settlement } => {
                let s_step = exact_step(settlement, origin, horizon_days, tree_steps)?;
                (settlement, settlement, s_step)
            }
        };

        let out_path = schedule.outstanding_by_date()?;
        let opening_balance = schedule
            .get_opening()
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation("tracked principal required".into())
            })?
            .balance;
        let initial_funded =
            crate::balance_path::balance_on(&out_path, origin, opening_balance).amount();

        let mut coupon_fee_vec = vec![0.0; num_steps];
        let mut principal_vec = vec![0.0; num_steps];

        // Collect all live call provision start dates and verify exact placement.
        let mut exercise_dates = std::collections::BTreeSet::new();
        if let Some(ref cs) = loan.call_schedule {
            for c in &cs.calls {
                if c.date > origin && c.date < loan.maturity {
                    let _ = exact_step(c.date, origin, horizon_days, tree_steps)?;
                }
                if c.date >= call_cutoff && c.date < loan.maturity {
                    exercise_dates.insert(c.date);
                }
            }
        }
        if loan.maturity > origin && loan.maturity < horizon_date {
            let _ = exact_step(loan.maturity, origin, horizon_days, tree_steps)?;
        }

        let folded = if loan.credit_curve_id.is_some()
            && loan
                .instrument_pricing_overrides
                .model_config
                .hw1f_sigma
                .is_some_and(|v| v > 0.0)
            && matches!(loan.rate, RateSpec::Floating(_))
        {
            if crate::floating_reset_descriptors::has_future_pik(&schedule, flow_cutoff) {
                return Err(finstack_quant_core::Error::Validation(
                    "floating PIK under stochastic rates requires path-dependent principal".into(),
                ));
            }
            let mut coupons = crate::floating_reset_descriptors::build_node_coupons(
                &schedule,
                origin,
                horizon_date,
                DayCount::Act365F,
                &time_steps,
                &exercise_dates,
            )?;
            if flow_cutoff > origin {
                let cutoff_step = settlement_step;
                coupons.retain(|c| c.payment_step > cutoff_step);
            }
            coupons
        } else {
            Vec::new()
        };

        let parent_ids = schedule.get_coupon_parent_indices()?;
        for (cf, parent) in schedule.get_flows().iter().zip(parent_ids) {
            if parent.is_some_and(|id| folded.iter().any(|c| c.parent == id)) {
                continue;
            }
            if cf.get_date() <= flow_cutoff {
                continue;
            }
            match cf.get_kind() {
                CFKind::Fixed
                | CFKind::Floating
                | CFKind::Stub
                | CFKind::Fee
                | CFKind::CommitmentFee
                | CFKind::UsageFee
                | CFKind::FacilityFee
                | CFKind::LcFee
                | CFKind::FrontingFee => {
                    let step = exact_step(cf.get_date(), origin, horizon_days, tree_steps)?;
                    coupon_fee_vec[step] += cf.get_amount().amount();
                }
                CFKind::Amortization | CFKind::Notional | CFKind::PrePayment => {
                    let step = exact_step(cf.get_date(), origin, horizon_days, tree_steps)?;
                    principal_vec[step] += cf.get_amount().amount();
                }
                _ => {}
            }
        }

        // Replay economic balance changes on exact integer steps.
        let mut outstanding_events: Vec<(usize, f64)> = Vec::new();
        let mut prev_amt = initial_funded;
        for (d, amt) in &out_path {
            if *d <= origin || *d > horizon_date {
                continue;
            }
            if (amt.amount() - prev_amt).abs() > 0.0 {
                let step = exact_step(*d, origin, horizon_days, tree_steps)?;
                outstanding_events.push((step, amt.amount()));
                prev_amt = amt.amount();
            }
        }
        outstanding_events.sort_by_key(|&(step, _)| step);

        let outstanding_vec =
            economic_outstanding_on_step_grid(initial_funded, &outstanding_events, num_steps);

        // Keep the recovery exposure view distinct from the economic principal
        // book (Rec 08 §5): cash principal repayments reduce recoverable par on
        // their actual cash-payment date, while non-cash capitalization and
        // write-down changes apply on their economic balance date.
        let initial_recovery_par =
            initial_funded + crate::balance_path::principal_due_unpaid(&schedule, origin);
        let mut recovery_deltas: Vec<(usize, f64)> = Vec::new();
        for cf in schedule.get_flows() {
            let Some(delta) = cf.get_principal_delta() else {
                continue;
            };
            let delta_amt = delta.amount();
            if delta_amt == 0.0 {
                continue;
            }
            let effective_date = if cf.get_kind().is_cash_settlement() {
                cf.get_date()
            } else {
                cf.get_balance_date().unwrap_or(cf.get_date())
            };
            if effective_date <= origin || effective_date > horizon_date {
                continue;
            }
            let step = exact_step(effective_date, origin, horizon_days, tree_steps)?;
            recovery_deltas.push((step, delta_amt));
        }
        recovery_deltas.sort_by_key(|&(step, _)| step);
        let recovery_outstanding_vec =
            recovery_outstanding_on_step_grid(initial_recovery_par, &recovery_deltas, num_steps);

        // Dirty call redemption at every exact civil-date step where a call
        // provision is in force (Rec 08 §4 & §7).
        let mut call_vec: Vec<Option<f64>> = vec![None; num_steps];
        let mut call_outstanding_vec: Vec<Option<f64>> = vec![None; num_steps];
        if let Some(ref cs) = loan.call_schedule
            && !cs.calls.is_empty()
        {
            let claims = super::call::ExerciseClaims::new(&loan, &schedule)?;
            for (step, step_date) in step_dates.iter().enumerate() {
                let Some(d) = *step_date else {
                    continue;
                };
                if d < call_cutoff || d >= loan.maturity {
                    continue;
                }
                let Some(call) = cs.call_in_force(d) else {
                    continue;
                };
                let (out, accrued) = claims.at(d)?;
                let clean =
                    super::call::clean_call_price(call, &schedule, market, d, out, accrued)?;
                call_vec[step] = Some(clean + accrued);
                call_outstanding_vec[step] = Some(out);
            }
        }

        let model_config = &loan.instrument_pricing_overrides.model_config;
        let call_friction_cents = model_config.call_friction_cents.unwrap_or(0.0);
        let call_rate = model_config.call_rate;

        if folded.iter().any(|c| {
            call_vec[c.reset_step + 1..c.payment_step]
                .iter()
                .any(Option::is_some)
        }) {
            return Err(finstack_quant_core::Error::Validation(
                "cannot fold a pending floating coupon across an intervening exercise right".into(),
            ));
        }
        let mut valuator = Self {
            folded,
            loan,
            coupon_fee_vec,
            principal_vec,
            call_vec,
            call_outstanding_vec,
            outstanding_vec,
            recovery_outstanding_vec,
            recovery_rate: params.recovery_rate,
            spread_in_factor: 0.0,
            spread_compounding: Compounding::Continuous,
            call_friction_cents,
            call_rate,
            call_rate_vec: Vec::new(),
            step_dates,
            time_steps,
            settlement_step,
            schedule,
        };
        valuator.resolve_call_rates();
        Ok(valuator)
    }

    /// Give each callable civil-date step the call exposure up to the next
    /// callable step, or to maturity after the last one.
    fn resolve_call_rates(&mut self) {
        let Some(model) = self.call_rate else {
            return;
        };
        let maturity = self.loan.maturity;
        let mut covered_to = maturity;
        let mut rates = vec![None; self.call_vec.len()];
        for (step, rate) in rates.iter_mut().enumerate().rev() {
            let (Some(outstanding), Some(date)) =
                (self.call_outstanding_at(step), self.step_dates[step])
            else {
                continue;
            };
            if outstanding > 0.0 {
                *rate = Some(model.over_interval(date, covered_to, maturity, outstanding));
            }
            covered_to = date;
        }
        self.call_rate_vec = rates;
    }

    /// A spread in basis points as the lattice applies it.
    fn lattice_spread(&self, bp: f64) -> LatticeSpread {
        LatticeSpread {
            bp,
            compounding: self.spread_compounding,
            in_factor: self.spread_in_factor,
        }
    }

    #[inline]
    fn call_outstanding_at(&self, step: usize) -> Option<f64> {
        self.call_outstanding_vec.get(step).copied().flatten()
    }

    /// Rule the borrower follows at a callable step; `None` when a call rate has
    /// no outstanding principal to act on.
    #[inline]
    fn call_exercise_at(&self, step: usize) -> Option<CallExercise> {
        if self.call_rate.is_some() {
            return self
                .call_rate_vec
                .get(step)
                .copied()
                .flatten()
                .map(CallExercise::Rate);
        }
        Some(CallExercise::Threshold {
            friction: self
                .call_outstanding_at(step)
                .unwrap_or_else(|| self.outstanding_at(step))
                * (self.call_friction_cents / 10_000.0),
        })
    }

    #[inline]
    fn outstanding_at(&self, step: usize) -> f64 {
        self.outstanding_vec
            .get(step)
            .copied()
            .unwrap_or(self.loan.notional_limit.amount())
    }

    #[inline]
    fn recovery_outstanding_at(&self, step: usize) -> f64 {
        self.recovery_outstanding_vec
            .get(step)
            .copied()
            .unwrap_or_else(|| self.outstanding_at(step))
    }
}

impl TreeValuator for TermLoanValuator {
    fn claim_at_maturity(&self, state: &NodeState) -> Result<NodeClaim> {
        let step = state.step;
        Ok(NodeClaim {
            cashflow: self.coupon_fee_vec[step] + self.principal_vec[step],
            ..NodeClaim::settled(0.0)
        })
    }

    fn claim_at_node(
        &self,
        state: &NodeState,
        continuation_value: f64,
        dt: f64,
    ) -> Result<NodeClaim> {
        let step = state.step;
        let shift = state.shift.ok_or_else(|| {
            finstack_quant_core::Error::Validation("missing applied spread".into())
        })?;

        // The tree has already rate/OAS-discounted `continuation_value`. Apply
        // survival and FRP recovery only to that hold value. Current coupon
        // and (if exercised) call proceeds are cash at this node and must not
        // be survival-weighted over the next interval.
        let (risky_continuation, recovery) = if let Some(hazard) = state.hazard_rate {
            let rate = state.interest_rate.ok_or_else(|| {
                finstack_quant_core::Error::Validation("missing departing short rate".into())
            })?;
            let integrated = hazard * dt;
            let log_discount = -(rate + shift) * dt;
            let par = self.recovery_outstanding_at(step);
            let rr = self.recovery_rate.unwrap_or(0.0);
            let recovery = recovery_pv(log_discount, integrated, par, rr)?;
            (
                state.survival_weighted(continuation_value, dt)? + recovery,
                Some(recovery),
            )
        } else {
            (continuation_value, None)
        };

        Ok(NodeClaim {
            hold: risky_continuation,
            recovery,
            floor: None,
            cap: self
                .call_vec
                .get(step)
                .copied()
                .flatten()
                .zip(self.call_exercise_at(step))
                .map(|(price, exercise)| CallCap { price, exercise }),
            cashflow: self.coupon_fee_vec[step] + self.principal_vec[step],
        })
    }
}

/// How and when a loan ends. The three chances add to one; times are in years
/// of 365 days from the trade date.
#[derive(Debug, Clone, Copy)]
pub(crate) struct LoanOutcomes {
    /// Chance that the borrower calls the loan.
    pub(crate) call: f64,
    /// Chance that the loan defaults before a call or maturity.
    pub(crate) default: f64,
    /// Chance that the loan is repaid at maturity.
    pub(crate) maturity: f64,
    /// Expected time of the call given a call; `None` when there is never one.
    pub(crate) call_time: Option<f64>,
    /// Expected time until the loan ends.
    pub(crate) life: f64,
}

/// Tree-based pricer for callable term loans.
///
/// A unit struct: per-loan settings come from the loan's
/// `instrument_pricing_overrides.model_config`.
#[derive(Debug, Clone)]
pub struct TermLoanTreePricer;

impl TermLoanTreePricer {
    /// Resolve explicit step count and ACT/365F horizon from `model_config`
    /// (Rec 08 §4: no implicit 100-step default).
    fn resolve_steps(
        loan: &TermLoan,
        origin: Date,
        horizon_date: Date,
    ) -> Result<(usize, f64, u64)> {
        let model_config = &loan.instrument_pricing_overrides.model_config;
        let span_days_raw = (horizon_date - origin).whole_days();
        if span_days_raw <= 0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "TermLoan '{}' tree horizon {horizon_date} must follow valuation origin {origin}",
                loan.id
            )));
        }
        let horizon_days = u64::try_from(span_days_raw).map_err(|_| {
            finstack_quant_core::Error::Validation("tree horizon exceeds supported range".into())
        })?;
        match (model_config.substeps_per_day, model_config.tree_steps) {
            (Some(substeps_per_day), explicit_steps) => {
                let layout =
                    daily_grid_layout_with_substeps(origin, horizon_date, substeps_per_day)?;
                if let Some(steps) = explicit_steps
                    && steps != layout.steps
                {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "TermLoan '{}' sets both tree_steps={steps} and substeps_per_day={substeps_per_day} \
                         (which implies {} steps); specify one consistent step control",
                        loan.id, layout.steps
                    )));
                }
                Ok((layout.steps, layout.horizon, horizon_days))
            }
            (None, Some(steps)) => {
                if steps == 0 {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "TermLoan '{}' instrument_pricing_overrides.model_config.tree_steps must be at least 1",
                        loan.id
                    )));
                }
                Ok((steps, horizon_days as f64 / 365.0, horizon_days))
            }
            (None, None) => Err(finstack_quant_core::Error::Validation(format!(
                "TermLoan '{}' tree pricing requires an explicit step count: set \
                 model_config.tree_steps or model_config.substeps_per_day",
                loan.id
            ))),
        }
    }

    /// Risk-free short-rate volatility: `model_config.hw1f_sigma`, else zero
    /// for a floating loan without a credit curve (frozen projection) and
    /// [`DEFAULT_RATE_VOLATILITY`] otherwise.
    fn rate_volatility(loan: &TermLoan) -> f64 {
        loan.instrument_pricing_overrides
            .model_config
            .hw1f_sigma
            .unwrap_or_else(|| {
                if loan.credit_curve_id.is_none() && matches!(loan.rate, RateSpec::Floating(_)) {
                    0.0
                } else {
                    DEFAULT_RATE_VOLATILITY
                }
            })
    }

    /// Fit the tree at valuation origin `as_of` and book the loan on exact
    /// integer nodes; `None` once the final cashflow date is on or before
    /// `as_of`. `credit_factor` matters only with a credit curve.
    fn prepare(
        &self,
        loan: &TermLoan,
        market: &MarketContext,
        as_of: Date,
        credit_factor: CreditFactor,
        scope: ClaimScope,
    ) -> Result<Option<PreparedTree>> {
        loan.instrument_pricing_overrides.model_config.validate()?;
        let rate_volatility = Self::rate_volatility(loan);
        if loan.credit_curve_id.is_none() {
            reject_inert_hazard_inputs(loan)?;
            reject_stochastic_short_rate_floating(loan, rate_volatility)?;
        }
        let schedule =
            super::discounting::TermLoanDiscountingPricer::pricing_schedule(loan, market, as_of)?;
        let horizon_date = schedule
            .get_flows()
            .iter()
            .filter(|cf| cf.get_kind().is_cash_settlement())
            .map(|cf| cf.get_date())
            .max()
            .map_or(loan.maturity, |last| last.max(loan.maturity));
        let origin = as_of;
        if origin >= horizon_date {
            return Ok(None);
        }
        if let ClaimScope::Buyer { settlement } = scope
            && settlement >= horizon_date
        {
            return Ok(None);
        }

        let disc = market.get_discount(&loan.discount_curve_id)?;
        let hazard_curve = loan
            .credit_curve_id
            .as_ref()
            .map(|id| market.get_hazard(id.as_str()))
            .transpose()?;

        let explicit_substeps = loan
            .instrument_pricing_overrides
            .model_config
            .substeps_per_day;
        let (steps, time_to_maturity, horizon_days) =
            Self::resolve_steps(loan, origin, horizon_date)?;

        let effective_rate_volatility = if hazard_curve.is_some() {
            resolve_rates_credit_config(&loan.instrument_pricing_overrides, steps)?.rate_vol
        } else {
            rate_volatility
        };
        let call_origin = match scope {
            ClaimScope::Holder => origin,
            ClaimScope::Buyer { settlement } => settlement,
        };
        let has_live_make_whole = loan.call_schedule.as_ref().is_some_and(|schedule| {
            schedule.calls.iter().enumerate().any(|(index, call)| {
                matches!(call.call_type, crate::term_loan::LoanCallType::MakeWhole(_))
                    && call.date < loan.maturity
                    && schedule
                        .calls
                        .get(index + 1)
                        .is_none_or(|next| next.date > call_origin)
            })
        });
        if effective_rate_volatility > 0.0
            && matches!(loan.rate, RateSpec::Floating(_))
            && matches!(
                loan.amortization,
                finstack_quant_cashflows::builder::AmortizationSpec::LevelPayment { .. }
            )
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "TermLoan '{}' combines stochastic short-rate volatility with floating-rate \
                 level_payment amortization, which makes principal balances path-dependent; \
                 set hw1f_sigma to zero for deterministic forward-curve amortization",
                loan.id
            )));
        }
        if effective_rate_volatility > 0.0 && has_live_make_whole {
            return Err(finstack_quant_core::Error::Validation(format!(
                "TermLoan '{}' has a make-whole call, but stochastic-rate pricing does not model its exercise-date reference curve; set hw1f_sigma to zero for deterministic reference-curve pricing",
                loan.id
            )));
        }

        let mut valuator = TermLoanValuator::new(
            loan.clone(),
            market,
            schedule,
            ValuatorBuildParams {
                as_of: origin,
                horizon_date,
                horizon_days,
                tree_steps: steps,
                recovery_rate: hazard_curve
                    .as_ref()
                    .filter(|_| credit_factor == CreditFactor::Default)
                    .map(|hc| hc.recovery_rate()),
                scope,
            },
        )?;
        // A spread on top of the hazard curve is never a quote.
        valuator.spread_compounding = match credit_factor {
            CreditFactor::Spread => loan.oas_compounding()?,
            CreditFactor::Default => Compounding::Continuous,
        };

        if let Some(hc) = hazard_curve.as_ref() {
            let mut tree_cfg =
                resolve_rates_credit_config(&loan.instrument_pricing_overrides, steps)?;
            let mut targets = match explicit_substeps {
                Some(substeps_per_day) => build_subdaily_rates_credit_targets(
                    disc.as_ref(),
                    hc.as_ref(),
                    origin,
                    horizon_date,
                    substeps_per_day,
                )?,
                None => build_rates_credit_targets(
                    disc.as_ref(),
                    hc.as_ref(),
                    origin,
                    horizon_date,
                    time_to_maturity,
                    steps,
                )?,
            };
            valuator.spread_in_factor = credit_factor.configure(&mut tree_cfg, &mut targets);
            let mut tree = Box::new(RatesCreditTree::new(tree_cfg));
            tree.calibrate(&targets)?;
            let node_coupons = std::mem::take(&mut valuator.folded);
            return Ok(Some(PreparedTree::RatesCredit {
                tree,
                valuator,
                node_coupons,
            }));
        }

        let calibration_curve =
            finstack_quant_models::rates::clock::ModelDiscountCurve::new(disc.as_ref(), origin)?;
        let mut tree = Box::new(ShortRateTree::new(ShortRateTreeConfig::ho_lee(
            steps,
            rate_volatility,
        )));
        tree.calibrate(&calibration_curve, time_to_maturity)?;
        Ok(Some(PreparedTree::ShortRate { tree, valuator }))
    }

    fn price_on_tree(prepared: &PreparedTree, oas_bp: f64) -> Result<f64> {
        match prepared {
            PreparedTree::RatesCredit {
                tree,
                valuator,
                node_coupons,
            } => tree.price_with_node_coupons(
                valuator.lattice_spread(oas_bp),
                valuator,
                node_coupons,
            ),
            PreparedTree::ShortRate { tree, valuator } => {
                tree.price(valuator.lattice_spread(oas_bp), valuator)
            }
        }
    }

    /// How and when the loan ends on the default model, measured on ACT/365F
    /// directly from the valuation origin `as_of` (Rec 08 §3 & §4).
    ///
    /// Calls are decided at the loan's `curve_fit_spread`, or on the curves
    /// alone when it is unset. A quote on the loan itself is not read.
    ///
    /// # Arguments
    ///
    /// * `loan` - Term loan with a `credit_curve_id`, callable or not.
    /// * `market` - Discount and hazard curves.
    /// * `as_of` - Trade/valuation date the tree and times start from.
    ///
    /// # Errors
    ///
    /// Returns a validation error when the loan has no credit curve, matures on
    /// or before `as_of`, or is fully repaid before its maturity date, and
    /// propagates tree and market-data failures.
    pub(crate) fn outcomes(
        &self,
        loan: &TermLoan,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<LoanOutcomes> {
        let unavailable = |reason: &str| {
            finstack_quant_core::Error::Validation(format!(
                "TermLoan '{}' has no call, default and maturity chances: {reason}",
                loan.id
            ))
        };
        let Some(prepared) = self.prepare(
            loan,
            market,
            as_of,
            CreditFactor::Default,
            ClaimScope::Holder,
        )?
        else {
            return Err(unavailable("it matures on or before the valuation date"));
        };
        let PreparedTree::RatesCredit {
            tree,
            valuator,
            node_coupons,
        } = &prepared
        else {
            return Err(unavailable("they need a credit_curve_id"));
        };
        // Less than a cent left before the last step.
        let repaid_early = valuator
            .recovery_outstanding_vec
            .iter()
            .rev()
            .nth(1)
            .is_some_and(|outstanding| *outstanding < 0.01);
        if repaid_early {
            return Err(unavailable(
                "its principal is repaid before the maturity date; set maturity to the last \
                 repayment",
            ));
        }
        let (_, outcomes) = finstack_quant_models::capture::without_capture(|| {
            let spread_bp = loan.curve_fit_spread.unwrap_or(0.0) * 10_000.0;
            tree.price_with_outcomes(valuator.lattice_spread(spread_bp), valuator, node_coupons)
        })?;

        Ok(LoanOutcomes {
            call: outcomes.call,
            default: outcomes.default,
            maturity: outcomes.maturity,
            call_time: outcomes.call_time(),
            life: outcomes.life,
        })
    }

    /// Price a callable term loan using tree-based backward induction rooted
    /// directly at the valuation origin `as_of` (Rec 08 §3 & §4).
    ///
    /// With `quoted_oas` (decimal) the loan is priced at that whole spread over
    /// the risk-free curve, and the hazard curve's default losses are not charged
    /// again. Without a quote it is priced on its curves: at the hazard curve's
    /// default risk with a `credit_curve_id`, and risk-free without one.
    ///
    /// # Arguments
    ///
    /// * `loan` - Callable or credit-risky term loan to value.
    /// * `market` - Discount curve and, when `credit_curve_id` is set, hazard curve.
    /// * `as_of` - Valuation date that anchors the lattice `t = 0`.
    pub fn price_callable(
        &self,
        loan: &TermLoan,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<Money> {
        let (raw, currency) = self.price_callable_raw(loan, market, as_of)?;
        Money::from_model_value(raw, currency)
    }

    /// Unrounded `f64` tree PV on `as_of` without intermediate `Money` rounding.
    pub(crate) fn price_callable_raw(
        &self,
        loan: &TermLoan,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<(f64, finstack_quant_core::currency::Currency)> {
        if let Some(px) = loan
            .instrument_pricing_overrides
            .market_quotes
            .quoted_clean_price_pct
        {
            let schedule = super::discounting::TermLoanDiscountingPricer::pricing_schedule(
                loan, market, as_of,
            )?;
            let settlement_value =
                crate::term_loan::metrics::irr_helpers::quoted_dirty_from_clean_px(
                    loan, &schedule, as_of, px,
                )?
                .amount();
            let raw = super::discounting::TermLoanDiscountingPricer::value_at_as_of_raw(
                loan,
                market,
                as_of,
                &schedule,
                settlement_value,
            )?;
            return Ok((raw, loan.currency));
        }
        let quoted_oas = loan.instrument_pricing_overrides.market_quotes.quoted_oas;
        let (credit_factor, spread) = match quoted_oas {
            Some(oas) => (CreditFactor::Spread, oas),
            None => (CreditFactor::Default, loan.curve_fit_spread.unwrap_or(0.0)),
        };
        let oas_bp = spread * 10_000.0;
        if !oas_bp.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "TermLoan '{}' OAS must be finite, got {oas_bp}",
                loan.id
            )));
        }
        let Some(prepared) =
            self.prepare(loan, market, as_of, credit_factor, ClaimScope::Holder)?
        else {
            return Ok((0.0, loan.currency));
        };
        let pv_raw = Self::price_on_tree(&prepared, oas_bp)?;
        finstack_quant_models::capture::update_tree(|tree| {
            tree.currency = Some(loan.currency.to_string());
            tree.quantity = Some(1.0);
            tree.settlement_discount_factor = None;
            tree.pre_settlement_pv = None;
            tree.basis = Some("holder value at valuation date".into());
            if credit_factor == CreditFactor::Spread && loan.credit_curve_id.is_some() {
                report_spread_factor(tree, |_| Some(1.0));
            }
        });
        Ok((pv_raw, loan.currency))
    }

    /// Calculate OAS (in bp) for a callable term loan given a market clean price (% of par).
    ///
    /// Fits at the valuation origin `as_of` to `J(s) - F(as_of, settlement) * Q_target = 0`,
    /// where `J(s)` is the valuation-origin PV of the buyer's post-settlement claim
    /// on the exact integer lattice (Rec 08 §3 & §8).
    ///
    /// # Arguments
    ///
    /// * `loan` - Term loan whose tree model is calibrated once at `as_of` and then shifted.
    /// * `market` - Discount curve and, with a `credit_curve_id`, the hazard curve
    ///   that supplies the recovery rate.
    /// * `as_of` - Trade/valuation date anchoring the lattice and settlement financing.
    /// * `clean_price_pct_of_par` - Market clean price as a percent of funded outstanding.
    ///
    /// # Errors
    ///
    /// Returns a validation error when settlement is on or after final payment,
    /// the borrower would call at settlement at the OAS that matches the quote,
    /// or friction jumps pass over it.
    pub fn calculate_oas(
        &self,
        loan: &TermLoan,
        market: &MarketContext,
        as_of: Date,
        clean_price_pct_of_par: f64,
    ) -> Result<f64> {
        let settlement = loan.settlement_date(as_of)?;
        let Some(prepared) = self.prepare(
            loan,
            market,
            as_of,
            CreditFactor::Spread,
            ClaimScope::Buyer { settlement },
        )?
        else {
            return Err(finstack_quant_core::Error::Validation(format!(
                "TermLoan '{}' OAS is undefined when settlement {settlement} is on or after final payment",
                loan.id
            )));
        };
        let dirty_target = Self::settlement_dirty(loan, &prepared, as_of, clean_price_pct_of_par)?;
        let financing_df = market
            .get_discount(&loan.discount_curve_id)?
            .df_between_dates(as_of, settlement)?;
        if !financing_df.is_finite() || financing_df <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "TermLoan '{}' settlement financing factor DF({as_of}, {settlement}) must be positive, got {financing_df}",
                loan.id
            )));
        }
        Self::solve_spread_bp(loan, prepared, financing_df * dirty_target)
    }

    /// Spread, as a decimal, at which the default model reproduces the loan's
    /// quoted price or OAS on the buyer claim at valuation origin `as_of`.
    ///
    /// # Arguments
    ///
    /// * `loan` - Term loan with a `credit_curve_id` and one of
    ///   `quoted_clean_price_pct` and `quoted_oas`.
    /// * `market` - Discount and hazard curves.
    /// * `as_of` - Trade/valuation date used to anchor the lattice and settlement.
    ///
    /// # Errors
    ///
    /// Returns a validation error without a quote, and in the cases of
    /// [`Self::calculate_oas`].
    pub(crate) fn curve_fit_spread(
        &self,
        loan: &TermLoan,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<f64> {
        let settlement = loan.settlement_date(as_of)?;
        let scope = ClaimScope::Buyer { settlement };
        let Some(mut prepared) = self.prepare(loan, market, as_of, CreditFactor::Default, scope)?
        else {
            return Ok(0.0);
        };
        let quotes = &loan.instrument_pricing_overrides.market_quotes;
        let settlement_step = prepared.valuator().settlement_step;
        let target_at_origin = match (quotes.quoted_clean_price_pct, quotes.quoted_oas) {
            (Some(clean), _) => {
                let dirty = Self::settlement_dirty(loan, &prepared, as_of, clean)?;
                let financing_df = market
                    .get_discount(&loan.discount_curve_id)?
                    .df_between_dates(as_of, settlement)?;
                financing_df * dirty
            }
            (None, Some(oas)) => {
                let Some(mut at_oas) =
                    self.prepare(loan, market, as_of, CreditFactor::Spread, scope)?
                else {
                    return Ok(0.0);
                };
                if at_oas.valuator().call_rate.is_none() {
                    prepared.valuator_mut().call_vec[settlement_step] = None;
                    at_oas.valuator_mut().call_vec[settlement_step] = None;
                }
                finstack_quant_models::capture::without_capture(|| {
                    Self::price_on_tree(&at_oas, oas * 10_000.0)
                })?
            }
            (None, None) => {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "TermLoan '{}' tree risk needs quoted_clean_price_pct or quoted_oas",
                    loan.id
                )));
            }
        };
        Ok(Self::solve_spread_bp(loan, prepared, target_at_origin)? / 10_000.0)
    }

    /// Dirty settlement value of a clean quote, in the loan currency.
    fn settlement_dirty(
        loan: &TermLoan,
        prepared: &PreparedTree,
        as_of: Date,
        clean_price_pct_of_par: f64,
    ) -> Result<f64> {
        let dirty = crate::term_loan::metrics::irr_helpers::quoted_dirty_from_clean_px(
            loan,
            prepared.schedule(),
            as_of,
            clean_price_pct_of_par,
        )?;
        Ok(dirty.amount())
    }

    /// Spread, in basis points, at which `prepared` is worth `target_at_origin`.
    fn solve_spread_bp(
        loan: &TermLoan,
        mut prepared: PreparedTree,
        target_at_origin: f64,
    ) -> Result<f64> {
        finstack_quant_models::capture::without_capture(|| {
            // A call rate has no cutoff, so its price is never flat.
            if prepared.valuator().call_rate.is_some() {
                return solve_oas_bp(|oas| Self::price_on_tree(&prepared, oas), target_at_origin);
            }
            let instrument = format!("TermLoan '{}'", loan.id);
            let settlement_step = prepared.valuator().settlement_step;
            let friction_cents = prepared.valuator().call_friction_cents;
            let without_calls = if friction_cents > 0.0 {
                let calls = std::mem::take(&mut prepared.valuator_mut().call_vec);
                let oas_bp =
                    solve_oas_bp(|oas| Self::price_on_tree(&prepared, oas), target_at_origin)?;
                prepared.valuator_mut().call_vec = calls;
                Some(oas_bp)
            } else {
                None
            };
            let call_at_settlement = prepared.valuator_mut().call_vec[settlement_step].take();
            prepared.valuator_mut().call_friction_cents = 0.0;
            let mut oas_bp =
                solve_oas_bp(|oas| Self::price_on_tree(&prepared, oas), target_at_origin)?;
            prepared.valuator_mut().call_friction_cents = friction_cents;
            if let Some(without_calls) = without_calls {
                let horizon = prepared.valuator().time_steps.last().copied();
                oas_bp = largest_oas_bp(
                    &instrument,
                    |oas| Self::price_on_tree(&prepared, oas),
                    target_at_origin,
                    (oas_bp, without_calls),
                    horizon.unwrap_or(0.0),
                )?;
            }
            if call_at_settlement.is_some() {
                let held_today = Self::price_on_tree(&prepared, oas_bp)?;
                prepared.valuator_mut().call_vec[settlement_step] = call_at_settlement;
                let repriced = Self::price_on_tree(&prepared, oas_bp)?;
                check_held_today(
                    &instrument,
                    oas_bp,
                    target_at_origin,
                    held_today,
                    repriced,
                    "A borrower who does not call at this price needs call_rate or \
                     call_friction_cents",
                )?;
            }
            Ok(oas_bp)
        })
    }
}

impl Pricer for TermLoanTreePricer {
    fn key(&self) -> PricerKey {
        PricerKey::new(InstrumentType::TermLoan, ModelKey::Tree)
    }

    fn price_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> std::result::Result<ValuationResult, PricingError> {
        let loan = instrument
            .as_any()
            .downcast_ref::<TermLoan>()
            .ok_or_else(|| {
                PricingError::type_mismatch(InstrumentType::TermLoan, instrument.key())
            })?;

        let pv = self.price_callable(loan, market, as_of)?;

        Ok(ValuationResult::stamped(loan.id(), as_of, pv))
    }

    fn price_raw_with_currency_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> std::result::Result<(f64, finstack_quant_core::currency::Currency), PricingError> {
        let loan = instrument
            .as_any()
            .downcast_ref::<TermLoan>()
            .ok_or_else(|| {
                PricingError::type_mismatch(InstrumentType::TermLoan, instrument.key())
            })?;
        Ok(self.price_callable_raw(loan, market, as_of)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::DayCount;

    use finstack_quant_core::money::Money;
    use finstack_quant_models::trees::tree_framework::NodeState;
    use time::macros::date;

    fn dummy_loan() -> TermLoan {
        let mut loan = TermLoan::example().expect("example loan");
        loan.notional_limit = Money::from((100_i64, Currency::USD));
        loan
    }

    fn node_test_valuator(
        coupon_fee: f64,
        principal: [f64; 2],
        call: [Option<f64>; 2],
        outstanding: f64,
        recovery_outstanding: f64,
        recovery_rate: Option<f64>,
        call_friction_cents: f64,
    ) -> TermLoanValuator {
        let loan = dummy_loan();
        TermLoanValuator {
            loan,
            coupon_fee_vec: vec![coupon_fee, coupon_fee],
            principal_vec: principal.to_vec(),
            call_vec: call.to_vec(),
            call_outstanding_vec: vec![Some(outstanding), None],
            outstanding_vec: vec![outstanding, 0.0],
            recovery_outstanding_vec: vec![recovery_outstanding, 0.0],
            recovery_rate,
            spread_in_factor: 0.0,
            spread_compounding: Compounding::Continuous,
            call_friction_cents,
            call_rate: None,
            call_rate_vec: Vec::new(),
            step_dates: vec![Some(date!(2025 - 01 - 01)), Some(date!(2026 - 01 - 01))],
            time_steps: vec![0.0, 1.0],
            folded: Vec::new(),
            settlement_step: 0,
            schedule: finstack_quant_cashflows::builder::CashFlowSchedule::from_flows(
                Vec::new(),
                Some(finstack_quant_cashflows::builder::Opening {
                    opening_date: date!(2025 - 01 - 01),
                    balance: finstack_quant_core::money::Money::new(outstanding, Currency::USD)
                        .expect("notional"),
                    through_date: date!(2026 - 01 - 01),
                }),
                finstack_quant_cashflows::builder::CashFlowMeta::new(
                    finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
                ),
            )
            .expect("valid schedule fixture"),
        }
    }

    #[test]
    fn exact_step_enforces_integer_date_alignment() {
        // Rec 08 §4 independent arithmetic: day-31 event on a 92-day uniform
        // horizon fails alignment at 46 steps and aligns at 92 or 184.
        let origin = date!(2025 - 01 - 01);
        let event = date!(2025 - 02 - 01); // 31 days after origin
        assert!(exact_step(event, origin, 92, 46).is_err());
        assert_eq!(exact_step(event, origin, 92, 92).expect("92 steps"), 31);
        assert_eq!(exact_step(event, origin, 92, 184).expect("184 steps"), 62);
        // Fractional-day numerical nodes map to None; civil-day nodes map to exact date.
        assert_eq!(
            exact_step_date(origin, 92, 184, 61).expect("fractional node"),
            None
        );
        assert_eq!(
            exact_step_date(origin, 92, 184, 62).expect("civil node"),
            Some(event)
        );
    }

    #[test]
    fn outstanding_grid_keeps_pre_and_post_payment_balances() {
        let outstanding_events = [(1, 80.0), (2, 0.0)];
        let recovery_deltas = [(1, -20.0), (2, -80.0)];

        let call_outstanding = economic_outstanding_on_step_grid(100.0, &outstanding_events, 3);
        let recovery_outstanding = recovery_outstanding_on_step_grid(100.0, &recovery_deltas, 3);

        assert_eq!(call_outstanding, [100.0, 100.0, 80.0]);
        assert_eq!(recovery_outstanding, [100.0, 80.0, 0.0]);
    }

    #[test]
    fn risky_hold_weights_continuation_not_current_coupon() {
        let valuator =
            node_test_valuator(5.0, [0.0, 100.0], [None; 2], 100.0, 100.0, Some(0.4), 0.0);
        let rate = 0.03_f64;
        let hazard = 0.10_f64;
        let dt = 1.0_f64;
        let interval_df = 0.970_445_533_548_508_2;
        let state = NodeState {
            step: 0,
            interest_rate: Some(rate),
            hazard_rate: Some(hazard),
            shift: Some(0.0),
            df: Some(interval_df),
            ..NodeState::default()
        };
        let discounted_continuation = 97.044_553_354_850_82;

        let actual = valuator
            .claim_at_node(&state, discounted_continuation, dt)
            .expect("node value")
            .value();
        // One-year continuous FRP integral, 3% discount, 10% default,
        // 40% recovery on 100. The coupon of 5 is immediate.
        let expected = 96.560_452_909_885_02;
        assert!(
            (actual - expected).abs() < 1e-12,
            "actual={actual}, expected={expected}"
        );
    }

    #[test]
    fn recovery_uses_post_payment_outstanding() {
        let valuator =
            node_test_valuator(5.0, [20.0, 80.0], [None; 2], 100.0, 80.0, Some(0.4), 0.0);
        let rate = 0.03_f64;
        let hazard = 0.10_f64;
        let dt = 1.0_f64;
        let interval_df = 0.970_445_533_548_508_2;
        let state = NodeState {
            step: 0,
            interest_rate: Some(rate),
            hazard_rate: Some(hazard),
            shift: Some(0.0),
            df: Some(interval_df),
            ..NodeState::default()
        };
        let discounted_continuation = 77.635_642_683_880_65;

        let actual = valuator
            .claim_at_node(&state, discounted_continuation, dt)
            .expect("node value")
            .value();
        // Same FRP integral on 80 after the immediate 20 principal payment.
        let expected = 98.248_362_327_908_01;
        assert!(
            (actual - expected).abs() < 1e-12,
            "actual={actual}, expected={expected}"
        );
    }

    #[test]
    fn immediate_call_is_not_survival_weighted() {
        let valuator = node_test_valuator(
            5.0,
            [0.0, 100.0],
            [Some(101.0), None],
            100.0,
            100.0,
            Some(0.4),
            0.0,
        );
        let state = NodeState {
            step: 0,
            interest_rate: Some(0.0),
            hazard_rate: Some(1.0),
            shift: Some(0.0),
            df: Some(1.0),
            ..NodeState::default()
        };

        let actual = valuator
            .claim_at_node(&state, 1_000.0, 1.0)
            .expect("node value")
            .value();
        assert_eq!(actual, 106.0);
    }

    #[test]
    fn capture_loan_excludes_oas_trials() -> Result<()> {
        use finstack_quant_models::capture::{CaptureRequest, TreeWindow, with_capture};
        let mut loan = TermLoan::example()?;
        loan.instrument_pricing_overrides
            .model_config
            .substeps_per_day = Some(1);
        let market = MarketContext::new().insert(
            finstack_quant_core::market_data::term_structures::DiscountCurve::flat(
                "USD-OIS",
                loan.issue_date,
                0.04,
                DayCount::Act365F,
            )?,
        )?;
        let price = || TermLoanTreePricer.price_callable(&loan, &market, loan.issue_date);
        let request = CaptureRequest {
            paths: None,
            tree: Some(TreeWindow::default()),
        };
        let (pv, capture) = with_capture(Some(&request), || {
            let value = price()?;
            let spread =
                TermLoanTreePricer.calculate_oas(&loan, &market, loan.issue_date, 100.0)?;
            assert!(spread.is_finite());
            Ok::<_, finstack_quant_core::Error>(value)
        })?;
        assert_eq!(pv, price()?);
        assert!(capture.expect("capture").tree.is_some());
        Ok(())
    }

    #[test]
    fn b2_settlement_window_and_missing_or_zero_steps_guarded() {
        let mut loan = TermLoan::example().expect("example");
        loan.credit_curve_id = None;
        let market = MarketContext::new()
            .insert(
                finstack_quant_core::market_data::term_structures::DiscountCurve::builder(
                    "USD-OIS",
                )
                .base_date(loan.issue_date)
                .day_count(DayCount::Act365F)
                .knots([(0.0, 1.0), (10.0, 0.606_530_659_712_633_4)])
                .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("disc"),
            )
            .expect("mkt");
        // Missing explicit step count must error (DEFAULT_TREE_STEPS = 100 retired, Rec 08 §4).
        let err = TermLoanTreePricer
            .price_callable(&loan, &market, loan.issue_date)
            .expect_err("missing step count must fail");
        assert!(
            err.to_string().contains("explicit step count"),
            "unexpected error: {err}"
        );
        let mut invalid = loan.clone();
        invalid.instrument_pricing_overrides.model_config.tree_steps = Some(0);
        assert!(
            TermLoanTreePricer
                .price_callable(&invalid, &market, invalid.issue_date)
                .is_err()
        );

        // Inside T+2 settlement window (as_of < maturity <= settlement_date): pre-settlement maturity
        // redemption must be retained on the valuation-origin tree, matching deterministic carry.
        loan.instrument_pricing_overrides
            .model_config
            .substeps_per_day = Some(1);
        let pre_mat = loan.maturity.previous_day().expect("prev day");
        let tree_pv = TermLoanTreePricer
            .price_callable(&loan, &market, pre_mat)
            .expect("settlement window pv")
            .amount();
        let disc_pv = crate::term_loan::TermLoanDiscountingPricer::price(&loan, &market, pre_mat)
            .expect("disc pv")
            .amount();
        assert!(
            (tree_pv - disc_pv).abs() < 1e-6 && tree_pv > 0.0,
            "settlement-window tree PV ({tree_pv}) must match discounting carry ({disc_pv})"
        );
    }
}
