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
/// Extract positive paid-through settled distributions from `bond.settled_history`
/// when `as_of > bond.issue_date` (VALUATIONS-BONDS-05 §4).
///
/// Returns `Ok(Vec::new())` when `as_of <= bond.issue_date` (no past issue-to-cut
/// interval exists) or when the floor is proved inactive. Errors when a seasoned
/// active return floor lacks an authoritative settled ledger covering `as_of`.
pub(crate) fn require_return_floor_settled_history(
    bond: &Bond,
    as_of: Date,
) -> finstack_quant_core::Result<Vec<(Date, f64)>> {
    if as_of <= bond.issue_date {
        return Ok(Vec::new());
    }
    let history = bond.settled_history.as_ref().ok_or_else(|| {
        finstack_quant_core::Error::Validation(format!(
            "seasoned return_floor on bond '{}' at {as_of} (> issue_date {}) requires an explicit \
             covered settled_history ledger (VALUATIONS-BONDS-05 §4)",
            bond.id.as_str(),
            bond.issue_date
        ))
    })?;
    if history.through_date < as_of {
        return Err(finstack_quant_core::Error::Validation(format!(
            "return_floor settled_history on bond '{}' covers through {}, which precedes as_of {as_of}",
            bond.id.as_str(),
            history.through_date
        )));
    }
    let mut entries = Vec::with_capacity(history.flows.len());
    for flow in &history.flows {
        if flow.amount.currency() != bond.notional.currency() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "return_floor settled_history currency ({}) does not match bond notional currency ({})",
                flow.amount.currency(),
                bond.notional.currency()
            )));
        }
        let amt = flow.amount.amount();
        if !amt.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "return_floor settled_history amount on {} must be finite",
                flow.date
            )));
        }
        if flow.date > bond.issue_date && flow.date <= as_of && amt > 0.0 {
            entries.push((flow.date, amt));
        }
    }
    Ok(entries)
}

pub(crate) fn lower_return_floor(
    bond: &Bond,
    spec: &ReturnFloorSpec,
    curves: &MarketContext,
    as_of: Date,
) -> finstack_quant_core::Result<CallPutSchedule> {
    spec.validate()?;
    let (window_start, window_end) =
        protection_window_bounds(spec.window, bond.issue_date, bond.maturity)?;
    let candidate_start = window_start.max(as_of);
    let has_active_call_overlap = candidate_start <= window_end
        && bond.call_put.as_ref().is_some_and(|cp| {
            cp.calls.iter().any(|call| {
                let c_start = call.start.max(as_of);
                let c_end = call.end.min(bond.maturity);
                c_start <= c_end && c_start <= window_end && c_end >= candidate_start
            })
        });
    if !has_active_call_overlap {
        // Inactive floor (VALUATIONS-BONDS-05 §1 & §4): validate terms and leave
        // contractual calls/puts untouched without requiring settled history.
        let _ = spec.issue_price.resolve(bond.notional)?;
        return Ok(bond.call_put.clone().unwrap_or_default());
    }
    let settled = require_return_floor_settled_history(bond, as_of)?;
    lower_return_floor_with_settled_history(bond, spec, curves, as_of, Some(&settled))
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
