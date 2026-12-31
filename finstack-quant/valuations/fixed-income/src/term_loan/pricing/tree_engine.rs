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
//! deterministic projection stays booked unchanged, the node-dependent
//! increment folds at each reset slice, and the standing call provision is
//! discretized to the floating periods' reset/payment slices. Future
//! floating PIK is rejected in that mode rather than misstating
//! path-dependent principal.

#[cfg(test)]
#[path = "../../../tests/performance/cashflow_accrual_loan_owner.rs"]
mod cashflow_accrual_owner;

use crate::bond::pricing::tree::config::resolve_rates_credit_config;
use crate::oas_solve::{check_held_today, largest_oas_bp, solve_oas_bp};
use crate::rates_credit::{
    CreditFactor, build_rates_credit_targets, continuous_frp_weight, report_spread_factor,
};
use crate::term_loan::TermLoan;
use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_core::Result;
use finstack_quant_core::dates::{Date, DayCount, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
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

/// Select the calendar date nearest each tree time on the curve's day-count axis.
fn dates_on_time_grid(
    origin: Date,
    maturity: Date,
    day_count: DayCount,
    time_steps: &[f64],
) -> Result<Vec<Date>> {
    if origin >= maturity {
        return Ok(vec![origin; time_steps.len()]);
    }

    let mut dated_times = Vec::with_capacity((maturity - origin).whole_days() as usize + 1);
    let mut date = origin;
    loop {
        let time = day_count.year_fraction(origin, date, DayCountContext::default())?;
        dated_times.push((date, time));
        if date == maturity {
            break;
        }
        date = date.next_day().ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "cannot advance tree grid date beyond {date}"
            ))
        })?;
    }

    Ok(time_steps
        .iter()
        .map(|target| {
            let upper = dated_times.partition_point(|(_, time)| *time <= *target);
            match upper {
                0 => dated_times[0].0,
                index if index == dated_times.len() => dated_times[index - 1].0,
                index => {
                    let lower = dated_times[index - 1];
                    let upper = dated_times[index];
                    if (upper.1 - target).abs() <= (target - lower.1).abs() {
                        upper.0
                    } else {
                        lower.0
                    }
                }
            }
        })
        .collect())
}

/// Replay outstanding events once to capture balances immediately before and
/// after payments at each tree time.
fn outstanding_on_time_grid(
    initial_outstanding: f64,
    outstanding_events: &[(f64, f64)],
    time_steps: &[f64],
) -> (Vec<f64>, Vec<f64>) {
    let mut call_outstanding = Vec::with_capacity(time_steps.len());
    let mut recovery_outstanding = Vec::with_capacity(time_steps.len());
    let mut outstanding = initial_outstanding;
    let mut event_index = 0;

    for step_time in time_steps {
        while event_index < outstanding_events.len()
            && outstanding_events[event_index].0 < *step_time
        {
            outstanding = outstanding_events[event_index].1;
            event_index += 1;
        }
        call_outstanding.push(outstanding.max(0.0));

        while event_index < outstanding_events.len()
            && outstanding_events[event_index].0 <= *step_time
        {
            outstanding = outstanding_events[event_index].1;
            event_index += 1;
        }
        recovery_outstanding.push(outstanding.max(0.0));
    }

    (call_outstanding, recovery_outstanding)
}

/// Tree time steps when `model_config.tree_steps` is unset.
const DEFAULT_TREE_STEPS: usize = 100;
/// Short-rate volatility of the risk-free short-rate tree (no credit curve)
/// when `model_config.hw1f_sigma` is unset on a fixed-rate loan. The
/// rates-credit path takes its volatilities from
/// [`resolve_rates_credit_config`].
const DEFAULT_RATE_VOLATILITY: f64 = 0.01;

/// Calibrated tree plus valuator shared by direct PV and OAS solves.
enum PreparedTree {
    /// Joint rates-credit lattice with optional node-dependent coupons.
    RatesCredit {
        tree: RatesCreditTree,
        valuator: TermLoanValuator,
        node_coupons: Vec<NodeCoupon>,
    },
    /// Risk-free short-rate tree.
    ShortRate {
        tree: ShortRateTree,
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

/// Term loan valuator for tree-based callable pricing.
///
/// Implements `TreeValuator` by mapping dated loan cashflows and call schedules into
/// step-indexed vectors and applying the selected borrower call rule.
/// Call redemption is dirty: clean strike plus cash accrued at the step date.
struct TermLoanValuator {
    loan: TermLoan,
    /// Coupon + fee cashflows by step (paid regardless of call decision).
    coupon_fee_vec: Vec<f64>,
    /// Coupon/fee pieces paired with true-time offsets from their assigned step.
    coupon_fee_components: Vec<Vec<(f64, f64)>>,
    /// Scheduled principal cashflows by step (only received if not called).
    principal_vec: Vec<f64>,
    /// Principal pieces paired with true-time offsets from their assigned step.
    principal_components: Vec<Vec<(f64, f64)>>,
    /// Dirty call redemption by step (pre-exercise outstanding × clean price
    /// plus cash accrued, DF-timed onto the step).
    call_vec: Vec<Option<f64>>,
    /// True-time offset from the assigned step for each call redemption.
    call_time_offset_vec: Vec<Option<f64>>,
    /// Outstanding principal (pre-exercise) corresponding to `call_vec` steps.
    ///
    /// This is used to compute exercise friction consistently with the call redemption.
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
    /// Calendar date of each step.
    step_dates: Vec<Date>,
    /// Uniform tree time grid, kept for node-coupon descriptor
    /// construction on the stochastic-rate rates-credit path.
    time_steps: Vec<f64>,
    /// Settlement origin — the tree's `t = 0`.
    origin: Date,
    /// Pricing schedule (fixings applied) the step vectors were built from.
    schedule: finstack_quant_cashflows::builder::CashFlowSchedule,
}

impl TermLoanValuator {
    fn new(
        loan: TermLoan,
        market: &MarketContext,
        as_of: Date,
        origin: Date,
        time_to_maturity: f64,
        tree_steps: usize,
        recovery_rate: Option<f64>,
    ) -> Result<Self> {
        use finstack_quant_core::cashflow::CFKind;
        let dt = time_to_maturity / tree_steps as f64;
        let time_steps: Vec<f64> = (0..=tree_steps).map(|i| i as f64 * dt).collect();
        let num_steps = tree_steps + 1;

        let raw_disc = market.get_discount(&loan.discount_curve_id)?;
        let disc = if raw_disc.base_date() < origin {
            std::borrow::Cow::Owned(raw_disc.condition(origin)?)
        } else {
            std::borrow::Cow::Borrowed(raw_disc.as_ref())
        };
        let dc_curve = disc.day_count();
        let step_dates = dates_on_time_grid(origin, loan.maturity, dc_curve, &time_steps)?;

        // DF timing correction for cashflows mapped onto the tree grid
        // (same correction the bond valuator's `value_at_step_time` applies):
        // a piece booked at `step_time` is scaled by `DF(event_time) /
        // DF(step_time)` so that, once the tree discounts it from
        // `step_time`, its PV equals the cashflow's PV at its true time.
        // Without this the floor/ceil linear split silently mis-times
        // discounting.
        let value_at_step_time = |amount: f64, event_time: f64, step_time: f64| -> Result<f64> {
            let step_df = disc.df(step_time)?;
            if step_df <= f64::EPSILON {
                return Ok(amount);
            }
            Ok(amount * disc.df(event_time)? / step_df)
        };

        let schedule =
            super::discounting::TermLoanDiscountingPricer::pricing_schedule(&loan, market, as_of)?;
        let out_path = schedule.outstanding_by_date()?;

        // Helper: outstanding BEFORE a target date (pre-exercise).
        // Initialise with the schedule's actually funded balance. The facility
        // limit includes undrawn DDTL commitment and is not current principal.
        let initial_funded = crate::balance_path::balance_on(
            &out_path,
            origin,
            schedule
                .get_opening()
                .ok_or_else(|| {
                    finstack_quant_core::Error::Validation("tracked principal required".into())
                })?
                .balance,
        )
        .amount();
        let outstanding_before = |target: Date| -> f64 {
            let mut last = initial_funded;
            for (d, amt) in &out_path {
                if *d < target {
                    last = amt.amount();
                } else {
                    break;
                }
            }
            last
        };

        // Build coupon/fee and principal flow vectors.
        let mut coupon_fee_vec = vec![0.0; num_steps];
        let mut coupon_fee_components = vec![Vec::new(); num_steps];
        let mut principal_vec = vec![0.0; num_steps];
        let mut principal_components = vec![Vec::new(); num_steps];

        // Identify exercise dates for snapping cashflows to exercise steps.
        let mut exercise_dates = std::collections::BTreeSet::new();
        if let Some(ref cs) = loan.call_schedule {
            for c in &cs.calls {
                if c.date >= origin && c.date <= loan.maturity {
                    exercise_dates.insert(c.date);
                }
            }
        }

        // Book a cashflow onto the grid: exercise cashflows snap to their
        // (ceil) step, others go to their single nearest step (no smearing
        // across adjacent slices), carrying the DF timing correction to its
        // destination step time.
        let book = |vec: &mut Vec<f64>,
                    components: &mut Vec<Vec<(f64, f64)>>,
                    amount: f64,
                    t: f64,
                    raw_clamped: f64,
                    snap: bool|
         -> Result<()> {
            let step = if snap {
                raw_clamped.ceil()
            } else {
                raw_clamped.round()
            } as usize;
            let step = step.clamp(0, num_steps - 1);
            let adjusted = value_at_step_time(amount, t, time_steps[step])?;
            vec[step] += adjusted;
            components[step].push((adjusted, t - time_steps[step]));
            Ok(())
        };

        for cf in schedule.get_flows() {
            // The tree is valued immediately after settlement. Contractual
            // funding and other flows on the settlement date have already
            // exchanged and must not enter the holder's forward value.
            if cf.get_date() <= origin {
                continue;
            }
            let t = dc_curve.year_fraction(origin, cf.get_date(), DayCountContext::default())?;
            let raw = (t / time_to_maturity) * tree_steps as f64;
            let raw_clamped = raw.clamp(0.0, tree_steps as f64);

            let is_exercise = exercise_dates.contains(&cf.get_date());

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
                    book(
                        &mut coupon_fee_vec,
                        &mut coupon_fee_components,
                        cf.get_amount().amount(),
                        t,
                        raw_clamped,
                        is_exercise,
                    )?;
                }
                // Signed principal cashflows: positive repayments/prepayments/redemption
                // and negative future DDTL funding legs. Zero-cash PrincipalPosting rows
                // carry `cash = 0` and book 0.0 without double-counting.
                CFKind::Amortization | CFKind::Notional | CFKind::PrePayment => {
                    book(
                        &mut principal_vec,
                        &mut principal_components,
                        cf.get_amount().amount(),
                        t,
                        raw_clamped,
                        is_exercise,
                    )?;
                }
                _ => {}
            }
        }

        // Replay the dated balance path in tree time order. Call exercise uses
        // the balance strictly before events at the step; recovery over the
        // following interval uses the balance after events at that step.
        let mut outstanding_events: Vec<(f64, f64)> = out_path
            .iter()
            .filter(|(d, _)| *d >= origin && *d <= loan.maturity)
            .map(|(d, amt)| {
                dc_curve
                    .year_fraction(origin, *d, DayCountContext::default())
                    .map(|t| (t, amt.amount()))
            })
            .collect::<Result<Vec<_>>>()?;
        outstanding_events.sort_by(|a, b| a.0.total_cmp(&b.0));

        let (outstanding_vec, recovery_outstanding_vec) =
            outstanding_on_time_grid(outstanding_before(origin), &outstanding_events, &time_steps);

        // Dirty call redemption (pre-exercise outstanding × call price + accrued).
        //
        // Call type semantics:
        // - Hard/Soft: borrower exercises at `price_pct_of_par` × outstanding.
        //   Soft calls behave identically to Hard in pricing; the premium is
        //   already captured in `price_pct_of_par`.
        // - MakeWhole: reference-curve PV of remaining cashflows, floored at
        //   the contractual clean call price, plus accrued once. Preparation
        //   rejects stochastic rates because no reference-curve state is modeled.
        let mut call_vec: Vec<Option<f64>> = vec![None; num_steps];
        let mut call_time_offset_vec: Vec<Option<f64>> = vec![None; num_steps];
        let mut call_outstanding_vec: Vec<Option<f64>> = vec![None; num_steps];
        if let Some(ref cs) = loan.call_schedule {
            let mut call_boundaries = Vec::with_capacity(cs.calls.len());
            for call in &cs.calls {
                if call.date > loan.maturity {
                    continue;
                }
                let start_step = if call.date <= origin {
                    0
                } else {
                    let t =
                        dc_curve.year_fraction(origin, call.date, DayCountContext::default())?;
                    let raw = (t / time_to_maturity) * tree_steps as f64;
                    (raw.clamp(0.0, tree_steps as f64).ceil() as usize).clamp(0, num_steps - 1)
                };
                call_boundaries.push((start_step, call));
            }

            // Each call entry is an effective-dated provision. It remains active
            // at every subsequent exercise step until the next entry replaces it.
            // Make-whole entries replace prior hard/soft provisions identically.
            let claims = if call_boundaries.is_empty() {
                None
            } else {
                Some(super::call::ExerciseClaims::new(&loan, &schedule)?)
            };
            let mut boundary_index = 0usize;
            let mut active_call = None;
            for step in 0..num_steps {
                while boundary_index < call_boundaries.len()
                    && call_boundaries[boundary_index].0 <= step
                {
                    active_call = Some(call_boundaries[boundary_index].1);
                    boundary_index += 1;
                }
                let (Some(call), Some(claims)) = (active_call, &claims) else {
                    continue;
                };
                let step_date = step_dates[step];
                // Calendar rounding can label the penultimate sub-day node
                // with maturity. Redemption remains booked at the terminal
                // node; there is no remaining principal to call on maturity.
                if step_date >= loan.maturity {
                    continue;
                }
                let (out, accrued) = claims.at(step_date)?;
                let clean = super::call::clean_call_price(
                    call, &schedule, market, step_date, out, accrued,
                )?;
                let event_time =
                    dc_curve.year_fraction(origin, step_date, DayCountContext::default())?;
                call_vec[step] = Some(value_at_step_time(
                    clean + accrued,
                    event_time,
                    time_steps[step],
                )?);
                call_time_offset_vec[step] = Some(event_time - time_steps[step]);
                call_outstanding_vec[step] = Some(out);
            }
        }

        let model_config = &loan.instrument_pricing_overrides.model_config;
        let call_friction_cents = model_config.call_friction_cents.unwrap_or(0.0);
        let call_rate = model_config.call_rate;

        let mut valuator = Self {
            loan,
            coupon_fee_vec,
            coupon_fee_components,
            principal_vec,
            principal_components,
            call_vec,
            call_time_offset_vec,
            call_outstanding_vec,
            outstanding_vec,
            recovery_outstanding_vec,
            recovery_rate,
            spread_in_factor: 0.0,
            spread_compounding: Compounding::Continuous,
            call_friction_cents,
            call_rate,
            call_rate_vec: Vec::new(),
            step_dates,
            time_steps,
            origin,
            schedule,
        };
        valuator.resolve_call_rates();
        Ok(valuator)
    }

    /// Give each callable step the call exposure up to the next callable step,
    /// or to maturity after the last one.
    ///
    /// Runs again whenever the callable steps change, so that the yearly rate
    /// covers the same total time however few steps allow a call.
    fn resolve_call_rates(&mut self) {
        let Some(model) = self.call_rate else {
            return;
        };
        let maturity = self.loan.maturity;
        let mut covered_to = maturity;
        let mut rates = vec![None; self.call_vec.len()];
        for (step, rate) in rates.iter_mut().enumerate().rev() {
            let Some(outstanding) = self.call_outstanding_at(step) else {
                continue;
            };
            let date = self.step_dates[step];
            if outstanding > 0.0 {
                *rate = Some(model.over_interval(date, covered_to, maturity, outstanding));
            }
            covered_to = date;
        }
        self.call_rate_vec = rates;
    }

    /// Build node-coupon descriptors for stochastic future floating resets.
    fn stochastic_node_coupons(&self, market: &MarketContext) -> Result<Vec<NodeCoupon>> {
        use crate::floating_reset_descriptors::{
            NodeCouponBuildInputs, build_node_coupons, has_future_pik,
        };

        let RateSpec::Floating(ref float_spec) = self.loan.rate else {
            return Ok(Vec::new());
        };
        let schedule = &self.schedule;
        let disc = market.get_discount(&self.loan.discount_curve_id)?;

        // PIK first: a 100% PIK floating leg emits no cash Floating flows
        // at all, so an empty descriptor list must not be read as "nothing
        // stochastic here" — the capitalized amounts themselves are
        // node-dependent.
        if has_future_pik(schedule, self.origin) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "TermLoan '{}' capitalizes coupons (PIK) after settlement while \
                 pricing floating resets under stochastic rates. A future \
                 floating PIK coupon makes outstanding principal \
                 path-dependent, which the recombining rates-credit lattice \
                 cannot represent. Price with deterministic rates (hw1f_sigma \
                 unset) or remove the PIK feature.",
                self.loan.id
            )));
        }

        build_node_coupons(
            &NodeCouponBuildInputs {
                schedule,
                params: finstack_quant_cashflows::builder::RateControls::try_from(float_spec)?,
                grid_origin: self.origin,
                time_steps: &self.time_steps,
                day_count: disc.day_count(),
                discount: disc.as_ref(),
                strip_index_constraints: float_spec.applies_daily_index_bounds(),
            },
            |step| self.outstanding_at(step),
        )
    }

    /// Restrict the standing call provision to reset/payment boundaries
    /// inside node-dependent coupon periods.
    ///
    /// A term-loan call entry is an effective-dated **standing** provision:
    /// the deterministic engine evaluates exercise at every tree step. With
    /// node-dependent coupons, an exercise strictly inside a future
    /// floating period would need the path-dependent fixing state the
    /// recombining lattice does not carry, so in stochastic-rate mode the
    /// exercise opportunity set is discretized to the periods' reset and
    /// payment slices — the market-standard convention of evaluating loan
    /// prepayment on coupon dates. Steps outside node-dependent periods
    /// (in particular the current, already-fixed period) keep every-step
    /// exercise, matching the deterministic engine.
    ///
    /// Under a call rate, each remaining step covers the time up to the next
    /// one. A right that starts inside a floating period begins at that
    /// period's payment date.
    fn restrict_exercise_to_reset_boundaries(&mut self, coupons: &[NodeCoupon]) {
        if coupons.is_empty() {
            return;
        }
        for step in 0..self.call_vec.len() {
            let interior = coupons
                .iter()
                .any(|c| step > c.reset_step && step < c.payment_step);
            if interior {
                self.call_vec[step] = None;
                self.call_time_offset_vec[step] = None;
                self.call_outstanding_vec[step] = None;
            }
        }
        self.resolve_call_rates();
    }

    /// A spread in basis points as the lattice applies it.
    fn lattice_spread(&self, bp: f64) -> LatticeSpread {
        LatticeSpread {
            bp,
            compounding: self.spread_compounding,
            in_factor: self.spread_in_factor,
        }
    }

    /// Whole OAS at a node, as a continuously compounded decimal rate.
    #[inline]
    fn oas_rate(&self, state: &NodeState) -> f64 {
        state.oas_bp / 10_000.0 + self.spread_in_factor
    }

    #[inline]
    fn value_at_oas(
        base: &[f64],
        components: &[Vec<(f64, f64)>],
        step: usize,
        oas_rate: f64,
    ) -> f64 {
        if oas_rate == 0.0 {
            return base.get(step).copied().unwrap_or(0.0);
        }
        components.get(step).map_or(0.0, |pieces| {
            pieces
                .iter()
                .map(|(amount, offset)| amount * (-oas_rate * offset).exp())
                .sum()
        })
    }

    #[inline]
    fn coupon_fee_at(&self, step: usize, oas_rate: f64) -> f64 {
        Self::value_at_oas(
            &self.coupon_fee_vec,
            &self.coupon_fee_components,
            step,
            oas_rate,
        )
    }

    #[inline]
    fn principal_cf_at(&self, step: usize, oas_rate: f64) -> f64 {
        Self::value_at_oas(
            &self.principal_vec,
            &self.principal_components,
            step,
            oas_rate,
        )
    }

    #[inline]
    fn call_at(&self, step: usize, oas_rate: f64) -> Option<f64> {
        self.call_vec.get(step).copied().flatten().map(|amount| {
            let offset = self
                .call_time_offset_vec
                .get(step)
                .copied()
                .flatten()
                .unwrap_or(0.0);
            amount * (-oas_rate * offset).exp()
        })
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
        let oas_rate = self.oas_rate(state);
        Ok(NodeClaim {
            cashflow: self.coupon_fee_at(step, oas_rate) + self.principal_cf_at(step, oas_rate),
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
        let oas_rate = self.oas_rate(state);
        let coupon_fee = self.coupon_fee_at(step, oas_rate);
        let principal_cf = self.principal_cf_at(step, oas_rate);

        // The tree has already rate/OAS-discounted `continuation_value`. Apply
        // survival and FRP recovery only to that hold value. Current coupon
        // and (if exercised) call proceeds are cash at this node and must not
        // be survival-weighted over the next interval.
        let (risky_continuation, recovery) = if let Some(hazard) = state.hazard_rate {
            let hazard = hazard.max(0.0);
            let survival = (-hazard * dt).exp();
            let interval_df = state.df.ok_or_else(|| {
                finstack_quant_core::Error::Validation(
                    "rates-credit rollback requires the applied interval discount factor".into(),
                )
            })?;
            let recovery_weight = continuous_frp_weight(interval_df, survival)?;
            let recovery = self
                .recovery_rate
                .map(|rr| rr.clamp(0.0, 1.0) * self.recovery_outstanding_at(step) * recovery_weight)
                .unwrap_or(0.0);
            (survival * continuation_value + recovery, Some(recovery))
        } else {
            (continuation_value, None)
        };

        // The borrower's call is left unresolved so the lattice can take the
        // decision across the whole level. Friction and the call rate decide
        // only whether or how often the borrower calls; the lender still
        // receives the call price.
        Ok(NodeClaim {
            hold: risky_continuation,
            recovery,
            floor: None,
            cap: self
                .call_at(step, oas_rate)
                .zip(self.call_exercise_at(step))
                .map(|(price, exercise)| CallCap { price, exercise }),
            cashflow: coupon_fee + principal_cf,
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
    /// Tree steps: `model_config.tree_steps`, else [`DEFAULT_TREE_STEPS`].
    fn tree_steps(loan: &TermLoan) -> Result<usize> {
        let steps = loan
            .instrument_pricing_overrides
            .model_config
            .tree_steps
            .unwrap_or(DEFAULT_TREE_STEPS);
        if steps == 0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "TermLoan '{}' instrument_pricing_overrides.model_config.tree_steps must be at least 1",
                loan.id
            )));
        }
        Ok(steps)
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

    /// Fit the tree and book the loan on it; `None` once the loan has matured
    /// by settlement. `credit_factor` matters only with a credit curve.
    fn prepare(
        &self,
        loan: &TermLoan,
        market: &MarketContext,
        as_of: Date,
        credit_factor: CreditFactor,
    ) -> Result<Option<PreparedTree>> {
        loan.instrument_pricing_overrides.model_config.validate()?;
        let origin = loan.settlement_date(as_of)?;
        if origin >= loan.maturity {
            return Ok(None);
        }

        let disc = market.get_discount(&loan.discount_curve_id)?;
        let time_to_maturity =
            disc.day_count()
                .year_fraction(origin, loan.maturity, DayCountContext::default())?;
        if time_to_maturity <= 0.0 {
            return Ok(None);
        }

        let steps = Self::tree_steps(loan)?;
        let rate_volatility = Self::rate_volatility(loan);
        let hazard_curve = loan
            .credit_curve_id
            .as_ref()
            .map(|id| market.get_hazard(id.as_str()))
            .transpose()?;

        let effective_rate_volatility = if hazard_curve.is_some() {
            resolve_rates_credit_config(&loan.instrument_pricing_overrides, steps)?.rate_vol
        } else {
            rate_volatility
        };
        let has_live_make_whole = loan.call_schedule.as_ref().is_some_and(|schedule| {
            schedule.calls.iter().enumerate().any(|(index, call)| {
                matches!(call.call_type, crate::term_loan::LoanCallType::MakeWhole(_))
                    && call.date < loan.maturity
                    && schedule
                        .calls
                        .get(index + 1)
                        .is_none_or(|next| next.date > origin)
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

        if hazard_curve.is_none() {
            reject_inert_hazard_inputs(loan)?;
            reject_stochastic_short_rate_floating(loan, rate_volatility)?;
        }

        let mut valuator = TermLoanValuator::new(
            loan.clone(),
            market,
            as_of,
            origin,
            time_to_maturity,
            steps,
            hazard_curve
                .as_ref()
                .filter(|_| credit_factor == CreditFactor::Default)
                .map(|hc| hc.recovery_rate()),
        )?;
        // A spread on top of the hazard curve is never a quote.
        valuator.spread_compounding = match credit_factor {
            CreditFactor::Spread => loan.oas_compounding()?,
            CreditFactor::Default => Compounding::Continuous,
        };

        if let Some(hc) = hazard_curve.as_ref() {
            let mut tree_cfg =
                resolve_rates_credit_config(&loan.instrument_pricing_overrides, steps)?;
            let mut targets = build_rates_credit_targets(
                disc.as_ref(),
                hc.as_ref(),
                origin,
                loan.maturity,
                time_to_maturity,
                steps,
            )?;
            valuator.spread_in_factor = credit_factor.configure(&mut tree_cfg, &mut targets);
            let mut tree = RatesCreditTree::new(tree_cfg);
            tree.calibrate(&targets)?;
            let node_coupons = if tree.get_config().rate_vol > 0.0 {
                let mut coupons = valuator.stochastic_node_coupons(market)?;
                valuator.restrict_exercise_to_reset_boundaries(&coupons);
                // A holiday can defer publication past settlement even when
                // the accrual starts at the root. Keep that period's exercise
                // boundaries. The unique root state has today's projected
                // coupon already booked, so its stochastic increment is zero.
                // Recomputing it by rollback introduces a spurious rate from
                // floating-point cancellation against the market forward.
                coupons.retain(|coupon| coupon.reset_step > 0);
                coupons
            } else {
                Vec::new()
            };
            return Ok(Some(PreparedTree::RatesCredit {
                tree,
                valuator,
                node_coupons,
            }));
        }

        let calibration_curve = if disc.base_date() < origin {
            std::borrow::Cow::Owned(disc.condition(origin)?)
        } else {
            std::borrow::Cow::Borrowed(disc.as_ref())
        };
        let mut tree = ShortRateTree::new(ShortRateTreeConfig {
            steps,
            volatility: rate_volatility,
            ..Default::default()
        });
        tree.calibrate(calibration_curve.as_ref(), time_to_maturity)?;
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

    /// How and when the loan ends on the default model.
    ///
    /// Calls are decided at the loan's `curve_fit_spread`, or on the curves
    /// alone when it is unset. A quote on the loan itself is not read.
    ///
    /// The tree starts at settlement, so the settlement lag is added to both
    /// times and the chances assume that the loan reaches settlement.
    ///
    /// # Arguments
    ///
    /// * `loan` - Term loan with a `credit_curve_id`, callable or not.
    /// * `market` - Discount and hazard curves.
    /// * `as_of` - Trade date the times are measured from.
    ///
    /// # Errors
    ///
    /// Returns a validation error when the loan has no credit curve, matures by
    /// settlement or is fully repaid before its maturity date, and propagates
    /// tree and market-data failures.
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
        let Some(prepared) = self.prepare(loan, market, as_of, CreditFactor::Default)? else {
            return Err(unavailable("it matures by its settlement date"));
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

        // Tree time follows the discount curve's day count. Report actual days.
        let actual_years = |from: Date, to: Date| (to - from).whole_days() as f64 / 365.0;
        let lag = actual_years(as_of, valuator.origin);
        let tree_years = valuator.time_steps.last().copied().unwrap_or(0.0);
        let scale = actual_years(valuator.origin, loan.maturity) / tree_years;
        Ok(LoanOutcomes {
            call: outcomes.call,
            default: outcomes.default,
            maturity: outcomes.maturity,
            call_time: outcomes.call_time().map(|time| lag + time * scale),
            life: lag + outcomes.life * scale,
        })
    }

    /// Price a callable term loan using tree-based backward induction.
    ///
    /// With `quoted_oas` (decimal) the loan is priced at that whole spread over
    /// the risk-free curve, and the hazard curve's default losses are not charged
    /// again. Without a quote it is priced on its curves: at the hazard curve's
    /// default risk with a `credit_curve_id`, and risk-free without one. The tree
    /// values the loan on its settlement date; the result is carried to the PV on
    /// `as_of` like the discounting engine's.
    ///
    /// # Arguments
    ///
    /// * `loan` - Callable or credit-risky term loan to value.
    /// * `market` - Discount curve and, when `credit_curve_id` is set, hazard curve.
    /// * `as_of` - Trade/valuation date used to resolve settlement and the schedule.
    pub fn price_callable(
        &self,
        loan: &TermLoan,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<Money> {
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
                )?;
            return super::discounting::TermLoanDiscountingPricer::value_at_as_of(
                loan,
                market,
                as_of,
                &schedule,
                settlement_value,
            );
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
        let Some(prepared) = self.prepare(loan, market, as_of, credit_factor)? else {
            if as_of >= loan.maturity {
                return Ok(Money::from((0_i64, loan.currency)));
            }
            // Settlement-window carry: when `as_of < loan.maturity <= settlement_date`,
            // settlement value is zero but pre-settlement cashflows in `(as_of, settlement]`
            // (including final maturity redemption) still belong to the holder on `as_of`.
            let schedule = super::discounting::TermLoanDiscountingPricer::pricing_schedule(
                loan, market, as_of,
            )?;
            return super::discounting::TermLoanDiscountingPricer::value_at_as_of(
                loan,
                market,
                as_of,
                &schedule,
                Money::from((0_i64, loan.currency)),
            );
        };
        let settlement_value = Money::new(Self::price_on_tree(&prepared, oas_bp)?, loan.currency)?;
        let carry = super::discounting::TermLoanDiscountingPricer::settlement_carry(
            loan,
            market,
            as_of,
            prepared.schedule(),
        )?;
        let pv = carry.apply(settlement_value)?;
        finstack_quant_models::capture::update_tree(|tree| {
            tree.currency = Some(loan.currency.to_string());
            tree.quantity = Some(1.0);
            tree.settlement_discount_factor = Some(carry.discount_factor);
            tree.pre_settlement_pv = Some(carry.pre_settlement_pv.amount());
            tree.basis = Some("settlement value before carry to valuation date".into());
            if credit_factor == CreditFactor::Spread && loan.credit_curve_id.is_some() {
                report_spread_factor(tree, |_| Some(1.0));
            }
        });
        Ok(pv)
    }

    /// Calculate OAS (in bp) for a callable term loan given a market clean price (% of par).
    ///
    /// # OAS Convention
    ///
    /// The OAS is the loan's **whole spread** over the risk-free curve after
    /// removing the borrower's call, the market-standard figure: one constant
    /// spread at which the promised cash, discounted through the tree with the
    /// call, is worth the quote. It is compounded like the loan's other spreads,
    /// by its `quote_compounding`, unless `oas_quote_compounding` is set. It pays for default
    /// risk as well as everything else, so the level of a hazard curve does not
    /// enter it. With a `credit_curve_id` the spread also moves over time, by
    /// `(1 - recovery) * hazard_sigma` a year, which gives the call its value on
    /// a floating-rate loan. Without one only rates move.
    ///
    /// A call exercisable at settlement is withheld while solving, because it
    /// makes the price flat at the call price. With call friction the price also
    /// jumps, and the result is the largest OAS found that reproduces the quote
    /// to 5 cents per 100. See the `oas_solve` module.
    ///
    /// # Arguments
    ///
    /// * `loan` - Term loan whose tree model is calibrated once and then shifted.
    /// * `market` - Discount curve and, with a `credit_curve_id`, the hazard curve
    ///   that supplies the recovery rate.
    /// * `as_of` - Trade/valuation date used to convert the clean quote to settlement dirty.
    /// * `clean_price_pct_of_par` - Market clean price as a percent of funded outstanding.
    ///
    /// # Errors
    ///
    /// Returns a validation error when the borrower would call at settlement at
    /// the OAS that matches the quote, or when friction jumps pass over it.
    pub fn calculate_oas(
        &self,
        loan: &TermLoan,
        market: &MarketContext,
        as_of: Date,
        clean_price_pct_of_par: f64,
    ) -> Result<f64> {
        let Some(prepared) = self.prepare(loan, market, as_of, CreditFactor::Spread)? else {
            return Ok(0.0);
        };
        let dirty_target = Self::settlement_dirty(loan, &prepared, as_of, clean_price_pct_of_par)?;
        Self::solve_spread_bp(loan, prepared, dirty_target)
    }

    /// Spread, as a decimal, at which the default model reproduces the loan's
    /// quoted price or OAS.
    ///
    /// It is what the quote pays beyond the hazard curve's default losses, so it
    /// is near zero when the loan trades in line with its curve. Risk metrics and
    /// call and default chances need the default model at the market price and
    /// hold this spread. It is not an OAS and is never reported.
    ///
    /// # Arguments
    ///
    /// * `loan` - Term loan with a `credit_curve_id` and one of
    ///   `quoted_clean_price_pct` and `quoted_oas`.
    /// * `market` - Discount and hazard curves.
    /// * `as_of` - Trade date used to resolve settlement and the schedule.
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
        let Some(mut prepared) = self.prepare(loan, market, as_of, CreditFactor::Default)? else {
            return Ok(0.0);
        };
        let quotes = &loan.instrument_pricing_overrides.market_quotes;
        let dirty_target = match (quotes.quoted_clean_price_pct, quotes.quoted_oas) {
            (Some(clean), _) => Self::settlement_dirty(loan, &prepared, as_of, clean)?,
            (None, Some(oas)) => {
                let Some(mut at_oas) = self.prepare(loan, market, as_of, CreditFactor::Spread)?
                else {
                    return Ok(0.0);
                };
                // A loan called today is worth its call price at every spread.
                // Its value if held still depends on the spread.
                // A call rate has no such cutoff.
                if at_oas.valuator().call_rate.is_none() {
                    prepared.valuator_mut().call_vec[0] = None;
                    at_oas.valuator_mut().call_vec[0] = None;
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
        Ok(Self::solve_spread_bp(loan, prepared, dirty_target)? / 10_000.0)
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

    /// Spread, in basis points, at which `prepared` is worth `dirty_target`.
    fn solve_spread_bp(
        loan: &TermLoan,
        mut prepared: PreparedTree,
        dirty_target: f64,
    ) -> Result<f64> {
        finstack_quant_models::capture::without_capture(|| {
            // A call rate has no cutoff, so its price is never flat.
            if prepared.valuator().call_rate.is_some() {
                return solve_oas_bp(|oas| Self::price_on_tree(&prepared, oas), dirty_target);
            }
            let instrument = format!("TermLoan '{}'", loan.id);
            let friction_cents = prepared.valuator().call_friction_cents;
            let without_calls = if friction_cents > 0.0 {
                let calls = std::mem::take(&mut prepared.valuator_mut().call_vec);
                let oas_bp = solve_oas_bp(|oas| Self::price_on_tree(&prepared, oas), dirty_target)?;
                prepared.valuator_mut().call_vec = calls;
                Some(oas_bp)
            } else {
                None
            };
            let call_today = prepared.valuator_mut().call_vec[0].take();
            prepared.valuator_mut().call_friction_cents = 0.0;
            let mut oas_bp = solve_oas_bp(|oas| Self::price_on_tree(&prepared, oas), dirty_target)?;
            prepared.valuator_mut().call_friction_cents = friction_cents;
            if let Some(without_calls) = without_calls {
                let horizon = prepared.valuator().time_steps.last().copied();
                oas_bp = largest_oas_bp(
                    &instrument,
                    |oas| Self::price_on_tree(&prepared, oas),
                    dirty_target,
                    (oas_bp, without_calls),
                    horizon.unwrap_or(0.0),
                )?;
            }
            if call_today.is_some() {
                let held_today = Self::price_on_tree(&prepared, oas_bp)?;
                prepared.valuator_mut().call_vec[0] = call_today;
                let repriced = Self::price_on_tree(&prepared, oas_bp)?;
                check_held_today(
                    &instrument,
                    oas_bp,
                    dirty_target,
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
            coupon_fee_components: vec![vec![(coupon_fee, 0.0)]; 2],
            principal_vec: principal.to_vec(),
            principal_components: principal
                .iter()
                .map(|amount| vec![(*amount, 0.0)])
                .collect(),
            call_vec: call.to_vec(),
            call_time_offset_vec: call.iter().map(|price| price.map(|_| 0.0)).collect(),
            call_outstanding_vec: vec![Some(outstanding), None],
            outstanding_vec: vec![outstanding, 0.0],
            recovery_outstanding_vec: vec![recovery_outstanding, 0.0],
            recovery_rate,
            spread_in_factor: 0.0,
            spread_compounding: Compounding::Continuous,
            call_friction_cents,
            call_rate: None,
            call_rate_vec: Vec::new(),
            step_dates: vec![date!(2025 - 01 - 01), date!(2026 - 01 - 01)],
            time_steps: vec![0.0, 1.0],
            origin: date!(2025 - 01 - 01),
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
    fn step_dates_follow_the_tree_day_count_axis() {
        let origin = date!(2025 - 01 - 31);
        let maturity = date!(2025 - 03 - 31);
        let day_count = DayCount::Thirty360;
        // Two equal 30-day steps on the 30/360 clock.
        let time_steps = [0.0, 0.083_333_333_333_333_33, 0.166_666_666_666_666_66];
        let dates =
            dates_on_time_grid(origin, maturity, day_count, &time_steps).expect("step dates");

        assert_eq!(dates, [origin, date!(2025 - 03 - 01), maturity]);
    }

    #[test]
    fn outstanding_grid_keeps_pre_and_post_payment_balances() {
        let time_steps = [0.0, 0.5, 1.0];
        let outstanding_events = [(0.5, 80.0), (1.0, 0.0)];

        let (call_outstanding, recovery_outstanding) =
            outstanding_on_time_grid(100.0, &outstanding_events, &time_steps);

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
        loan.instrument_pricing_overrides.model_config.tree_steps = Some(40);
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
    fn b2_settlement_window_and_zero_steps_guarded() {
        let mut loan = TermLoan::example().expect("example");
        loan.credit_curve_id = None;
        let mut invalid = loan.clone();
        invalid.instrument_pricing_overrides.model_config.tree_steps = Some(0);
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
        assert!(
            TermLoanTreePricer
                .price_callable(&invalid, &market, invalid.issue_date)
                .is_err()
        );

        // Inside T+2 settlement window (as_of < maturity <= settlement_date): pre-settlement maturity
        // redemption must be retained rather than returning 0, matching deterministic carry.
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
