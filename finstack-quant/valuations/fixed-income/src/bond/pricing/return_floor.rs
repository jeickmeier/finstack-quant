//! Since-issue distribution walker and return-floor lowering.
//!
//! Provides [`realized_distributions`], which reconstructs per-coupon-date cash
//! distributions from a bond's full cashflow schedule. The output feeds
//! [`lower_return_floor`], which compiles a [`ReturnFloorSpec`] into a concrete
//! [`CallPutSchedule`], and the MOIC/XIRR metrics.
//!
//! Deterministic pricing lowers the floor onto every protected calendar date.
//! Stochastic rates-credit pricing keeps the specification intact and evaluates
//! its cumulative-distribution state on each simulated path.

use finstack_quant_core::dates::{Date, DayCount, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;

use crate::bond::pricing::tree::BondValuator;
use crate::bond::{
    Bond, CallPut, CallPutSchedule, ProtectionWindow, ReturnFloorKind, ReturnFloorSpec,
};
use finstack_quant_core::cashflow::CFKind;
use std::collections::{BTreeMap, BTreeSet};

/// One candidate redemption date with the cash paid at it and the running state.
#[derive(Clone, Copy, Debug)]
pub(crate) struct DistPoint {
    /// Coupon / candidate date (strictly after the issue `anchor`).
    pub date: Date,
    /// Cash distribution paid AT this date (cash coupons + any amortization).
    /// `PIK`, final `Notional` redemptions, fees, and margin flows are excluded.
    pub coupon: f64,
    /// Cumulative cash distributions paid strictly BEFORE this date, since issue.
    pub cum_before: f64,
    /// Outstanding principal after all same-date balance events are replayed.
    pub outstanding: f64,
}

/// Walk the bond's full cashflow schedule and reconstruct, per coupon date after
/// the issue `anchor`, the cash paid at the date, the cumulative cash before it
/// (since issue), and the outstanding principal.
///
/// # Cash classification
///
/// | CFKind                    | Treatment              |
/// |---------------------------|------------------------|
/// | `Fixed`, `Floating`, `Stub` | Cash coupon (counted) |
/// | `Amortization`            | Cash; reduces outstanding |
/// | `Notional`                | Excluded from cash; draws/repayments change outstanding |
/// | `PIK`                     | Excluded from cash; increases outstanding |
/// | Everything else           | Excluded from cash and balance |
///
/// Holder distributions remain limited to standard cash coupons and
/// amortization. Principal is independently sourced from the schedule's
/// canonical balance replay, so historical PIK, draws, and repayments are all
/// reflected even when they are not holder cash distributions.
///
/// The floor is an issuer-side term, so `anchor` should be the bond's issue
/// date. Floating coupons are forward-projected via `full_cashflow_schedule`.
///
/// # Errors
///
/// Propagates any error from [`Bond::full_cashflow_schedule`].
pub(crate) fn realized_distributions(
    bond: &Bond,
    curves: &MarketContext,
    anchor: Date,
    as_of: Date,
) -> finstack_quant_core::Result<Vec<DistPoint>> {
    let schedule = bond.full_cashflow_schedule(curves, as_of)?;
    let outstanding_by_date = schedule.outstanding_by_date()?;
    let initial = bond.notional.amount();

    // `schedule` is an owned local not used after this point, so move `flows`
    // instead of cloning. Flows are already date-ordered by `CashFlowSchedule`.
    let flows = schedule.into_flows();

    let mut points: Vec<DistPoint> = Vec::new();
    // Cash paid strictly before the current date group, since `anchor`.
    let mut cum_before = 0.0_f64;
    let mut outstanding = initial;
    let mut outstanding_index = 0;

    let mut i = 0;
    while i < flows.len() {
        let d = flows[i].get_date();

        // Aggregate all cashflows on this date into coupon and amortization buckets.
        let mut coupon_at_d = 0.0_f64;
        let mut amort_at_d = 0.0_f64;
        let mut j = i;
        while j < flows.len() && flows[j].get_date() == d {
            let cf = &flows[j];
            match cf.get_kind() {
                CFKind::Fixed | CFKind::Floating | CFKind::Stub => {
                    coupon_at_d += cf.get_amount().amount().max(0.0);
                }
                CFKind::Amortization => {
                    amort_at_d += cf.get_amount().amount().max(0.0);
                }
                // Notional redemptions (initial or final), PIK (non-cash),
                // fees, margin flows, etc. — excluded from distributions.
                _ => {}
            }
            j += 1;
        }

        let outstanding_before = outstanding;
        while outstanding_index < outstanding_by_date.len()
            && outstanding_by_date[outstanding_index].0 <= d
        {
            outstanding = outstanding_by_date[outstanding_index].1.amount();
            outstanding_index += 1;
        }
        let balance_changed = (outstanding - outstanding_before).abs() > f64::EPSILON;

        // Record cash-distribution dates and non-cash balance events. Pure PIK
        // dates therefore carry the seasoned outstanding state with zero cash.
        let cash_at_d = coupon_at_d + amort_at_d;
        if d > anchor && (cash_at_d > 0.0 || balance_changed) {
            points.push(DistPoint {
                date: d,
                coupon: cash_at_d,
                cum_before,
                outstanding,
            });
        }

        // Advance running state (applies even if d <= anchor so that
        // amortization before the observation window is tracked correctly).
        if d > anchor {
            cum_before += cash_at_d;
        }
        i = j;
    }

    Ok(points)
}

/// Protection window clipped to the bond's life: from the day after issue to
/// the day before maturity (the floor binds only on early redemption).
///
/// # Arguments
///
/// * `window` - Contractual protection window.
/// * `issue` - Bond issue date.
/// * `maturity` - Bond contractual maturity date.
///
/// Returns `(start, end)`; the window is empty when `start > end`.
pub(crate) fn protection_window_bounds(
    window: ProtectionWindow,
    issue: Date,
    maturity: Date,
) -> finstack_quant_core::Result<(Date, Date)> {
    let first_life_date = issue.next_day().ok_or_else(|| {
        finstack_quant_core::Error::Validation(
            "return-floor issue date has no representable following day".to_string(),
        )
    })?;
    let last_life_date = maturity.previous_day().ok_or_else(|| {
        finstack_quant_core::Error::Validation(
            "return-floor maturity has no representable preceding day".to_string(),
        )
    })?;
    Ok(match window {
        ProtectionWindow::Full => (first_life_date, last_life_date),
        ProtectionWindow::From(start) => (start.max(first_life_date), last_life_date),
        ProtectionWindow::Between { start, end } => {
            (start.max(first_life_date), end.min(last_life_date))
        }
    })
}

// ── Return-floor lowering ─────────────────────────────────────────────────────

/// Lower a [`ReturnFloorSpec`] into a [`CallPutSchedule`].
///
/// For each exercise candidate inside the protection window and on or after
/// `as_of` (the window ends, contractual call window ends and every schedule
/// date; see [`BondValuator::exercise_candidates`]), the minimum redemption
/// price is computed so the investor meets the target MOIC or XIRR (anchored
/// at the bond's issue date and issue price).
/// Any contractual call already on the bond is merged at shared dates (max
/// price). The resulting price is floored at par (100).
///
/// The floor binds only on early issuer-called redemptions; it does not apply
/// at maturity. A held-to-maturity investor receives the bond's natural return,
/// which may be below the target — this is call protection, not a maturity
/// guarantee.
///
/// The XIRR floor is defined on the fixed ACT/365F basis of
/// `core::cashflow::xirr` (record CORE-CONVENTIONS-017, resolution O11), from
/// the issue date and issue price. The `xirr` metrics measure a purchase at
/// today's price instead, so they do not verify the floor.
///
/// # MOIC floor
///
/// ```text
/// dirty_required(t) = m * V0 − cash_through(t)
/// clean_redemption(t) = max(dirty_required(t) − accrued(t), contractual_clean(t), par(t))
/// ```
///
/// # XIRR floor
///
/// ```text
/// dirty_required(t) = (1 + r)^yf(issue, t)
///                     * [ V0 − Σ q.coupon / (1+r)^yf(issue, q.date) ]
/// clean_redemption(t) = max(dirty_required(t) − accrued(t), contractual_clean(t), par(t))
/// ```
///
/// The exercise engine adds `accrued(t)` exactly once to that clean
/// redemption. Thus prior cash plus dirty exercise proceeds meets the return
/// target exactly whenever the return floor, rather than par or a contractual
/// call floor, is binding.
///
/// # Errors
///
/// Returns `Err` if the spec fails validation, cashflow generation fails, date
/// arithmetic fails, or the XIRR day-count calculation fails.
pub(crate) fn lower_return_floor(
    bond: &Bond,
    spec: &ReturnFloorSpec,
    curves: &MarketContext,
    as_of: Date,
) -> finstack_quant_core::Result<CallPutSchedule> {
    lower_return_floor_with_settled_history(bond, spec, curves, as_of, None)
}

/// Lower a [`ReturnFloorSpec`] into a [`CallPutSchedule`], optionally anchored
/// to an authoritative frozen ledger of covered settled distributions paid on
/// or before `as_of` (VALUATIONS-BONDS-05 §4).
///
/// When `settled_history` is `Some`, historical distributions in
/// `(issue_date, as_of]` are taken verbatim from `settled_history` instead of
/// being reconstructed from the live forward schedule, while future scheduled
/// distributions (`date > as_of`) come from `bond.full_cashflow_schedule`.
pub(crate) fn lower_return_floor_with_settled_history(
    bond: &Bond,
    spec: &ReturnFloorSpec,
    curves: &MarketContext,
    as_of: Date,
    settled_history: Option<&[(Date, f64)]>,
) -> finstack_quant_core::Result<CallPutSchedule> {
    spec.validate()?;
    let v0 = spec.issue_price.resolve(bond.notional)?;
    let issue = bond.issue_date;
    let schedule = bond.full_cashflow_schedule(curves, as_of)?;
    let accrual_index = finstack_quant_cashflows::accrual::AccrualIndex::build(
        &schedule,
        bond.notional.currency(),
        &bond.first_ex_dates(&schedule)?,
    )?;
    // The XIRR floor discounts on the verification metric's fixed basis
    // (`core::cashflow::xirr`, ACT/365F) so the guarantee holds exactly.
    let day_count = DayCount::Act365F;

    // Resolve the kind once so the loop is a single O(N) pass. For XIRR we carry a
    // running PV of coupons discounted from issue, accumulated one date at a time,
    // rather than re-summing every prior coupon per candidate (which is O(N²)).
    #[derive(Clone, Copy)]
    enum Target {
        Moic(f64),
        Xirr(f64),
    }
    let target = match spec.kind {
        ReturnFloorKind::Moic(m) => Target::Moic(m),
        ReturnFloorKind::Xirr(rate) => Target::Xirr(rate.as_decimal()),
    };

    let mut distributions = BTreeMap::<Date, f64>::new();
    if let Some(history) = settled_history {
        for &(date, amount) in history {
            if !amount.is_finite() || amount < 0.0 {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "return-floor settled history amount on {date} must be finite and non-negative, got {amount}"
                )));
            }
            if date > issue && date <= as_of {
                *distributions.entry(date).or_default() += amount;
            }
        }
    }
    for flow in schedule.get_flows() {
        if flow.get_date() <= issue {
            continue;
        }
        // When an authoritative settled history is supplied, do not overwrite
        // past settled dates (`<= as_of`) with live schedule reconstructions.
        if settled_history.is_some() && flow.get_date() <= as_of {
            continue;
        }
        if matches!(
            flow.get_kind(),
            CFKind::Fixed | CFKind::Floating | CFKind::Stub | CFKind::Amortization
        ) {
            *distributions.entry(flow.get_date()).or_default() +=
                flow.get_amount().amount().max(0.0);
        }
    }
    let outstanding_by_date = schedule.outstanding_by_date()?;

    let (window_start, window_end) = protection_window_bounds(spec.window, issue, bond.maturity)?;
    let candidate_start = window_start.max(as_of);
    // Exercise candidates: the protection and contractual call windows' ends
    // plus every schedule date (distributions and balance changes). Between
    // two such dates the required dirty proceeds are constant (MOIC) or grow
    // with time (XIRR) and the clean floor falls with accrued, so the issuer's
    // cheapest exercise within each interval is at its start.
    let mut event_dates = BondValuator::exercise_event_dates(&schedule);
    event_dates.extend([candidate_start, window_end]);
    let contractual_calls: Vec<&CallPut> = bond
        .call_put
        .as_ref()
        .map(|call_put| call_put.calls.iter().collect())
        .unwrap_or_default();
    for call in &contractual_calls {
        event_dates.extend([call.start.max(as_of), call.end.min(bond.maturity)]);
    }
    event_dates.sort_unstable();
    event_dates.dedup();

    let mut floor_by_date = BTreeMap::<Date, f64>::new();
    let mut cash_through = 0.0;
    let mut pv_distributions = 0.0;
    let mut counted_through: Option<Date> = None;
    for date in BondValuator::exercise_candidates(candidate_start, window_end, &event_dates) {
        let pending = match counted_through {
            None => distributions.range(..=date),
            Some(previous) => distributions.range((
                std::ops::Bound::Excluded(previous),
                std::ops::Bound::Included(date),
            )),
        };
        for (distribution_date, amount) in pending {
            cash_through += amount;
            if let Target::Xirr(rate) = target {
                let yf = day_count.year_fraction(
                    issue,
                    *distribution_date,
                    DayCountContext::default(),
                )?;
                pv_distributions += amount / (1.0 + rate).powf(yf);
            }
        }
        counted_through = Some(date);
        let outstanding =
            crate::balance_path::balance_on(&outstanding_by_date, date, bond.notional)
                .amount()
                .max(0.0);
        if outstanding > 0.0 {
            let dirty_required = match target {
                Target::Moic(multiple) => multiple * v0 - cash_through,
                Target::Xirr(rate) => {
                    let yf = day_count.year_fraction(issue, date, DayCountContext::default())?;
                    (v0 - pv_distributions) * (1.0 + rate).powf(yf)
                }
            };
            // Call schedule percentages are clean redemption amounts.
            // BondValuator adds accrued interest to the exercise barrier,
            // so subtract it here to avoid paying accrued twice relative
            // to the total-return target.
            let accrued = accrual_index.get_accrued(date)?.amount();
            let clean_required = dirty_required - accrued;
            floor_by_date.insert(date, 100.0 * clean_required / outstanding);
        }
    }

    // Each contractual call candidate carries both the return floor and the
    // original make-whole terms. Multiple active issuer rights remain
    // separate; the exercise engine selects the cheapest effective call after
    // applying the common floor to every right.
    let mut calls = Vec::<CallPut>::new();
    let mut contractual_dates = BTreeSet::<Date>::new();
    for call in contractual_calls {
        for date in BondValuator::exercise_candidates(
            call.start.max(as_of),
            call.end.min(bond.maturity),
            &event_dates,
        ) {
            contractual_dates.insert(date);
            calls.push(CallPut {
                start: date,
                end: date,
                price_pct_of_par: floor_by_date
                    .get(&date)
                    .copied()
                    .map_or(call.price_pct_of_par, |floor| {
                        floor.max(call.price_pct_of_par)
                    }),
                make_whole: call.make_whole.clone(),
            });
        }
    }
    calls.sort_by_key(|call| (call.start, call.end));

    // Preserve any existing puts (contractual calls already folded into `calls`).
    let puts = bond
        .call_put
        .as_ref()
        .map(|cp| cp.puts.clone())
        .unwrap_or_default();

    Ok(CallPutSchedule { calls, puts })
}

impl Bond {
    /// Return a pricing-ready clone of this bond with any `return_floor` lowered
    /// into `call_put` (merged with contractual calls) and `return_floor` cleared.
    ///
    /// When no floor is present the clone is unchanged. Gating callers on
    /// `self.return_floor.is_some()` avoids the clone otherwise.
    pub(crate) fn effective_for_pricing(
        &self,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<Bond> {
        let mut clone = self.clone();
        if let Some(spec) = self.return_floor.as_ref() {
            let merged = lower_return_floor(self, spec, curves, as_of)?;
            clone.call_put = Some(merged);
            clone.return_floor = None;
        }
        Ok(clone)
    }
}

#[cfg(test)]
#[path = "tests/return_floor.rs"]
mod tests;
