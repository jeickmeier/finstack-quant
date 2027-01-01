//! CMO waterfall engine.
//!
//! This module implements the waterfall logic for distributing collateral
//! cashflows to CMO tranches according to their priority and type.

use super::types::{CmoTranche, CmoTrancheType, CmoWaterfall};
use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;

/// Cashflow allocation for a single period.
#[derive(Debug, Clone)]
pub struct TrancheAllocation {
    /// Tranche ID
    pub tranche_id: String,
    /// Principal allocated
    pub principal: f64,
    /// Scheduled principal allocated
    pub scheduled_principal: f64,
    /// Prepayment principal allocated
    pub prepayment_principal: f64,
    /// Interest allocated
    pub interest: f64,
    /// Unpaid interest this period (coupon demand minus allocated interest).
    ///
    /// Non-zero when the collateral interest is insufficient to cover the
    /// tranche's coupon (interest-deficient structures). For an accrual (Z)
    /// tranche during the accretion phase this is the unfunded portion of the
    /// period accrual (which is not capitalized).
    pub interest_shortfall: f64,
    /// Interest capitalized into the balance this period.
    ///
    /// Non-zero only for accrual (Z) tranches during the accretion phase: the
    /// funded accrual is added to the tranche balance and an equal amount of
    /// interest collections is redirected as accretion-directed principal.
    pub accreted_interest: f64,
    /// Ending balance
    pub ending_balance: f64,
}

/// Waterfall execution result for a single period.
#[derive(Debug, Clone)]
pub struct CmoWaterfallPeriodResult {
    /// Allocations by tranche
    pub allocations: Vec<TrancheAllocation>,
    /// Residual principal (if any)
    pub residual_principal: f64,
    /// Residual interest (if any)
    pub residual_interest: f64,
}

/// Execute waterfall while preserving scheduled-principal vs prepayment buckets.
///
/// `collateral_survival` is the fraction of the collateral balance that
/// survives this period (`ending / beginning`); IO strip notionals amortize
/// with it.
///
/// # Arguments
///
/// * `waterfall` - Mutable CMO waterfall; tranche balances and payment history
///   are updated in place.
/// * `scheduled_principal` - Level-pay collateral principal collected this
///   period before voluntary prepayments.
/// * `prepayment_principal` - Voluntary/prepaid collateral principal collected
///   this period.
/// * `available_interest` - Total collateral interest available this period.
/// * `collateral_survival` - Collateral ending/beginning balance ratio for
///   this period, in `[0, 1]`. An IO strip accrues on its current notional
///   and its notional is multiplied by this ratio at period end.
/// * `accrual_fraction` - Year fraction of this period's accrual month on the
///   collateral's day count (exactly 1/12 on 30/360). Tranche coupons and Z
///   accretion accrue over it, like the collateral interest that funds them.
/// * `payment_date` - Actual contractual payment date used to select each
///   PAC tranche's original principal target. Targets are never regenerated.
///
/// # Accrual (Z) tranches
///
/// While any current-pay (non-accrual) principal tranche is outstanding at the
/// start of the period ("accretion phase"), an accrual tranche receives no
/// cash. Its period accrual (`balance × coupon × accrual_fraction`) is funded from the
/// interest collections remaining after the current-pay coupons are paid,
/// capitalized into its balance, and an equal amount is redirected as
/// accretion-directed principal to the current-pay tranches in the normal
/// principal order. If remaining interest cannot fully fund the accrual, only
/// the funded portion is capitalized and the unfunded remainder is reported as
/// `interest_shortfall` on the accrual tranche. Once every current-pay tranche
/// is retired, the accrual tranche becomes current-pay: it receives cash
/// interest on its accreted balance plus principal until retired.
///
/// Accretion-directed principal is classified as *scheduled* principal in the
/// scheduled/prepayment breakdown: it is a deterministic, coupon-driven amount
/// (independent of prepayment behavior), so it joins the pool scheduled bucket
/// before the pro-rata source attribution.
///
/// Reference: Fabozzi, *The Handbook of Mortgage-Backed Securities* (7th
/// ed.), Ch. 21, accrual (Z) bonds in sequential-pay CMO structures.
pub fn execute_waterfall_with_principal_breakdown(
    waterfall: &mut CmoWaterfall,
    scheduled_principal: f64,
    prepayment_principal: f64,
    available_interest: f64,
    collateral_survival: f64,
    accrual_fraction: f64,
    payment_date: Date,
) -> finstack_quant_core::Result<CmoWaterfallPeriodResult> {
    validate_pac_schedules(waterfall)?;
    execute_validated_waterfall_with_principal_breakdown(
        waterfall,
        scheduled_principal,
        prepayment_principal,
        available_interest,
        collateral_survival,
        accrual_fraction,
        payment_date,
    )
}

/// Validate every PAC tranche's dated principal schedule once before looping
/// across payment periods.
pub(crate) fn validate_pac_schedules(waterfall: &CmoWaterfall) -> finstack_quant_core::Result<()> {
    for tranche in waterfall
        .tranches
        .iter()
        .filter(|tranche| tranche.tranche_type == CmoTrancheType::Pac)
    {
        tranche
            .pac_schedule
            .as_ref()
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(format!(
                    "PAC tranche '{}' requires its original dated principal schedule",
                    tranche.id
                ))
            })?
            .validate()?;
    }
    Ok(())
}

pub(crate) fn execute_validated_waterfall_with_principal_breakdown(
    waterfall: &mut CmoWaterfall,
    scheduled_principal: f64,
    prepayment_principal: f64,
    available_interest: f64,
    collateral_survival: f64,
    accrual_fraction: f64,
    payment_date: Date,
) -> finstack_quant_core::Result<CmoWaterfallPeriodResult> {
    let tranches = &waterfall.tranches;
    let n = tranches.len();
    let mut remaining_principal = scheduled_principal + prepayment_principal;
    let mut remaining_interest = available_interest;

    // Per-tranche buckets indexed like `waterfall.tranches`.
    let mut interest_allocations = vec![0.0_f64; n];
    let mut interest_shortfalls = vec![0.0_f64; n];
    let mut accretion_amounts = vec![0.0_f64; n];
    let mut principal_allocations = vec![0.0_f64; n];

    // Tranche indices in ascending `priority` (lower value = paid first).
    // A stable sort keeps tranches sharing a priority in insertion order.
    let mut by_priority: Vec<usize> = (0..n).collect();
    by_priority.sort_by_key(|&i| tranches[i].priority);

    // Accretion phase: determined at period start — an accrual (Z) tranche
    // capitalizes interest while any current-pay (non-accrual) principal
    // tranche is still outstanding.
    let accretion_phase = tranches.iter().any(|t| {
        t.receives_principal()
            && t.tranche_type != CmoTrancheType::Accrual
            && t.current_face.amount() > 0.0
    });

    // First pass: distribute interest to interest-bearing tranches in
    // priority order, so that on an interest shortfall senior tranches are
    // paid before juniors. Interest is always capped at what the collateral
    // delivered (`remaining_interest`); any unmet coupon demand is recorded
    // as a per-tranche shortfall.
    for &i in &by_priority {
        let tranche = &tranches[i];
        if !tranche.is_interest_bearing() {
            continue;
        }
        // Accrual (Z) tranches receive no cash interest during the accretion
        // phase; their accrual is capitalized after this loop.
        if accretion_phase && tranche.tranche_type == CmoTrancheType::Accrual {
            continue;
        }
        // An IO strip's current notional is not a principal balance: it
        // references a slice of the pool's interest and amortizes with the
        // collateral at period end (see the output loop).
        let notional = tranche.current_face.amount();
        if notional <= 0.0 {
            continue;
        }
        // Interest accrues over the collateral's accrual fraction.
        let monthly_interest = notional * tranche.coupon * accrual_fraction;
        let allocated_interest = monthly_interest.min(remaining_interest);
        remaining_interest -= allocated_interest;
        interest_allocations[i] = allocated_interest;
        interest_shortfalls[i] = (monthly_interest - allocated_interest).max(0.0);
    }

    // Accretion pass: fund each accrual (Z) tranche's period accrual from the
    // interest remaining after the current-pay coupons. The funded accrual is
    // capitalized into the Z balance (applied in the output loop below) and an
    // equal cash amount joins the principal pool as accretion-directed
    // principal — interest collections redirected, not new money, so per-period
    // cash is conserved. An unfunded remainder is reported as
    // `interest_shortfall` and is NOT capitalized (accrete only what is
    // funded).
    let mut accretion_directed = 0.0;
    if accretion_phase {
        for &i in &by_priority {
            let tranche = &tranches[i];
            if tranche.tranche_type != CmoTrancheType::Accrual {
                continue;
            }
            let balance = tranche.current_face.amount();
            if balance <= 0.0 || tranche.coupon <= 0.0 {
                continue;
            }
            let accrual = balance * tranche.coupon * accrual_fraction;
            let funded = accrual.min(remaining_interest);
            remaining_interest -= funded;
            accretion_directed += funded;
            accretion_amounts[i] = funded;
            interest_shortfalls[i] = (accrual - funded).max(0.0);
        }
        remaining_principal += accretion_directed;
    }

    // Second pass: distribute principal by priority group. During the
    // accretion phase accrual (Z) tranches are locked out of principal — they
    // only receive principal via the sweep below once every current-pay
    // tranche is retired. PO strips are NOT senior to all other classes: a PO
    // pays down at its own priority position like any other principal
    // tranche.
    let mut pac_targets = vec![0.0_f64; n];
    for (i, tranche) in tranches.iter().enumerate() {
        if tranche.tranche_type == CmoTrancheType::Pac {
            let schedule = tranche.pac_schedule.as_ref().ok_or_else(|| {
                finstack_quant_core::Error::Validation(format!(
                    "PAC tranche '{}' requires its original dated principal schedule",
                    tranche.id
                ))
            })?;
            pac_targets[i] =
                schedule.claim_for_date(payment_date, tranche.current_face.amount())?;
        }
    }
    let mut group_start = 0;
    let mut group: Vec<usize> = Vec::with_capacity(n);
    while group_start < n && remaining_principal > 0.0 {
        let priority = tranches[by_priority[group_start]].priority;
        let mut group_end = group_start;
        group.clear();
        while group_end < n && tranches[by_priority[group_end]].priority == priority {
            let i = by_priority[group_end];
            let tranche = &tranches[i];
            if tranche.receives_principal()
                && !(accretion_phase && tranche.tranche_type == CmoTrancheType::Accrual)
            {
                group.push(i);
            }
            group_end += 1;
        }
        group_start = group_end;
        if group.is_empty() {
            continue;
        }
        for (i, amount) in allocate_principal_to_group(
            tranches,
            &group,
            &pac_targets,
            remaining_principal,
            waterfall.pro_rata_same_priority,
        ) {
            remaining_principal -= amount;
            principal_allocations[i] = amount;
        }
    }

    // Broken-structure sweep (finding 16): when the regular allocation leaves
    // principal undistributed while tranches are still outstanding (e.g. a
    // broken PAC whose supports are exhausted, leaving the PAC capped at its
    // schedule), the excess accelerates the remaining tranches beyond their
    // schedules in priority order, balance-capped. Principal is conserved:
    // `residual_principal` is non-zero only when every principal-receiving
    // tranche is fully retired.
    if remaining_principal > 1e-12 {
        // Accrual (Z) tranches sort behind every current-pay tranche: they
        // absorb leftover principal only after all current-pay balances are
        // exhausted (e.g. the transition period in which the last senior
        // retires). A Z's capacity includes the accretion capitalized this
        // period, which has not yet been applied to `current_face`.
        let mut sweep_order: Vec<usize> = (0..n)
            .filter(|&i| tranches[i].receives_principal())
            .collect();
        sweep_order.sort_by_key(|&i| {
            (
                tranches[i].tranche_type == CmoTrancheType::Accrual,
                tranches[i].priority,
            )
        });
        for i in sweep_order {
            if remaining_principal <= 1e-12 {
                break;
            }
            let capacity = (tranches[i].current_face.amount() + accretion_amounts[i]
                - principal_allocations[i])
                .max(0.0);
            let extra = capacity.min(remaining_principal);
            if extra > 0.0 {
                principal_allocations[i] += extra;
                remaining_principal -= extra;
            }
        }
    }

    // Classify contractual scheduled principal before allocating excess.
    // PAC targets define scheduled payments at the tranche level. A PAC tranche's
    // collar allocation is scheduled principal by construction (capped by
    // the PAC schedule); any excess above the PAC schedule is prepayment.
    // The remaining pool scheduled/prepayment is then split pro-rata across
    // every other tranche's allocation, which is order-independent and
    // conserves total principal. PACs can transform collateral prepayments
    // into scheduled tranche principal.
    // Accretion-directed principal joins the scheduled bucket: it is a
    // deterministic coupon-driven redirection of interest collections, not a
    // function of prepayment behavior (see function docs).
    let scheduled_attribution = attribute_scheduled_principal(
        tranches,
        &pac_targets,
        &principal_allocations,
        scheduled_principal + accretion_directed,
        prepayment_principal,
    );

    let mut allocations = Vec::with_capacity(n);

    // Output in deterministic priority order.
    for &i in &by_priority {
        let tranche = &mut waterfall.tranches[i];
        let principal = principal_allocations[i];
        let interest = interest_allocations[i];
        let (scheduled_principal, prepayment_principal) = scheduled_attribution[i];
        let accreted_interest = accretion_amounts[i];

        let beginning = tranche.current_face.amount();
        // IO strips receive no principal: their notional amortizes with the
        // collateral instead of via principal payments. An accrual (Z)
        // tranche's balance grows by the funded accrual capitalized this
        // period before any principal paydown.
        let ending = if tranche.tranche_type == CmoTrancheType::InterestOnly {
            beginning * collateral_survival.clamp(0.0, 1.0)
        } else {
            (beginning + accreted_interest - principal).max(0.0)
        };

        tranche.current_face = Money::from_model_value(ending, tranche.current_face.currency())?;

        allocations.push(TrancheAllocation {
            tranche_id: tranche.id.clone(),
            principal,
            scheduled_principal,
            prepayment_principal,
            interest,
            interest_shortfall: interest_shortfalls[i],
            accreted_interest,
            ending_balance: ending,
        });
    }

    Ok(CmoWaterfallPeriodResult {
        allocations,
        residual_principal: remaining_principal,
        residual_interest: remaining_interest,
    })
}

/// Allocate principal to one priority group (tranche indices in insertion
/// order); returns `(tranche index, amount)` pairs.
fn allocate_principal_to_group(
    tranches: &[CmoTranche],
    group: &[usize],
    pac_targets: &[f64],
    available: f64,
    pro_rata: bool,
) -> Vec<(usize, f64)> {
    let mut allocations = Vec::with_capacity(group.len());
    let mut remaining = available;

    // Separate PAC from others
    let (pac_tranches, other_tranches): (Vec<usize>, Vec<usize>) = group
        .iter()
        .partition(|&&i| tranches[i].tranche_type == CmoTrancheType::Pac);
    let balance = |i: usize| tranches[i].current_face.amount();

    // Each PAC claims `max(0, live_face − planned_ending_face)` (Record 18
    // item 4), catching up missed principal and reducing the claim after early
    // paydown. If the group is short, targets share the shortfall proportionally.
    let targets: Vec<_> = pac_tranches
        .iter()
        .map(|&i| (i, balance(i).min(pac_targets[i]).max(0.0)))
        .collect();
    let requested: f64 = targets.iter().map(|(_, amount)| amount).sum();
    let scale = if requested > 0.0 {
        (remaining / requested).min(1.0)
    } else {
        0.0
    };
    for (i, target) in targets {
        let paid = target * scale;
        allocations.push((i, paid));
        remaining -= paid;
    }

    // Support tranches absorb excess/shortfall
    // For sequential without PAC, just go in order
    if pro_rata {
        let mut to_allocate = remaining;
        let mut tranche_totals: Vec<f64> = vec![0.0; other_tranches.len()];
        let mut active: Vec<(usize, f64)> = other_tranches
            .iter()
            .enumerate()
            .map(|(k, &i)| (k, balance(i)))
            .filter(|(_, b)| *b > 0.0)
            .collect();

        while to_allocate > 1e-12 && !active.is_empty() {
            let total_balance: f64 = active.iter().map(|(_, b)| b).sum();
            let mut next = Vec::new();
            let mut round_alloc = 0.0;
            for &(k, bal) in &active {
                let share = (to_allocate * bal / total_balance).min(bal);
                tranche_totals[k] += share;
                round_alloc += share;
                let rem = bal - share;
                if rem > 1e-12 {
                    next.push((k, rem));
                }
            }
            to_allocate -= round_alloc;
            active = next;
        }

        for (k, &total) in tranche_totals.iter().enumerate() {
            if total > 0.0 {
                allocations.push((other_tranches[k], total));
            }
        }
    } else {
        // Sequential allocation (first tranche gets everything first)
        for &i in &other_tranches {
            if remaining <= 0.0 {
                break;
            }
            let bal = balance(i);
            if bal <= 0.0 {
                continue;
            }
            let allocated = bal.min(remaining);
            allocations.push((i, allocated));
            remaining -= allocated;
        }
    }

    allocations
}

/// Attribute scheduled-vs-prepayment principal to each tranche at source.
///
/// The collateral pool delivers a fixed `scheduled_principal` (level-pay
/// amortization) and `prepayment_principal` (SMM-driven) for the period.
/// This function maps that split onto per-tranche principal allocations
/// without depending on iteration order:
///
/// * A PAC tranche's allocation is scheduled principal up to the PAC
///   schedule amount for the period; any excess (fast-prepay) is
///   prepayment.
/// * The remaining pool scheduled principal (after PAC claims) and the
///   pool prepayment principal are split pro-rata across every other
///   tranche's allocation, and across any PAC excess.
///
/// Returns `(scheduled, prepayment)` per tranche index, whose sums equal
/// the distributed scheduled and prepayment principal.
fn attribute_scheduled_principal(
    tranches: &[CmoTranche],
    pac_targets: &[f64],
    principal_allocations: &[f64],
    scheduled_principal: f64,
    prepayment_principal: f64,
) -> Vec<(f64, f64)> {
    let mut result = vec![(0.0_f64, 0.0_f64); tranches.len()];
    let is_pac = |i: usize| tranches[i].tranche_type == CmoTrancheType::Pac;

    let claims: Vec<_> = (0..tranches.len())
        .map(|i| {
            if is_pac(i) {
                pac_targets[i].min(principal_allocations[i]).max(0.0)
            } else {
                0.0
            }
        })
        .collect();
    let requested: f64 = claims.iter().sum();
    // PAC principal up to its contractual target is scheduled at the tranche
    // level, even when collateral prepayments funded that target.
    let pac_scheduled_claimed = requested;
    for (i, claim) in claims.into_iter().enumerate() {
        result[i].0 = claim;
    }

    // Remaining pool scheduled principal after PAC claims, plus the full
    // prepayment pool, are split pro-rata across all prepayment-eligible
    // amounts: every non-PAC allocation and any PAC excess over schedule.
    let remaining_scheduled = (scheduled_principal - pac_scheduled_claimed).max(0.0);
    let prepay_pool = prepayment_principal.max(0.0);

    // Prepayment-eligible amount per tranche index.
    let eligible: Vec<(usize, f64)> = (0..tranches.len())
        .filter(|&i| principal_allocations[i] > 0.0)
        .map(|i| {
            let alloc = principal_allocations[i];
            // PAC excess over its scheduled portion is prepayment-eligible.
            let amount = if is_pac(i) {
                (alloc - result[i].0).max(0.0)
            } else {
                alloc
            };
            (i, amount)
        })
        .filter(|&(_, amount)| amount > 0.0)
        .collect();

    let total_eligible: f64 = eligible.iter().map(|(_, a)| a).sum();
    if total_eligible <= 0.0 {
        return result;
    }

    // Pro-rata split of (remaining_scheduled, prepay_pool) over eligible
    // amounts. When the eligible total is below the pool total (residual
    // principal), both buckets shrink proportionally.
    let split_total = remaining_scheduled + prepay_pool;
    if split_total > 0.0 {
        for (i, amount) in eligible {
            let frac = amount / split_total;
            result[i].0 += remaining_scheduled * frac;
            result[i].1 += prepay_pool * frac;
        }
    }

    result
}

#[cfg(test)]
#[path = "tests/waterfall.rs"]
mod tests;
