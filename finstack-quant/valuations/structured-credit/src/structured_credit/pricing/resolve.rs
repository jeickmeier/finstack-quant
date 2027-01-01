//! Resolution of a deal's base waterfall into its concrete waterfall.
//!
//! This is the seam through which declarative [`WaterfallRules`] are layered
//! onto the base waterfall produced by `StructuredCredit::create_waterfall`.
//! Each rule edits the period's waterfall in place; the simulation clones the
//! base waterfall at most once per period, on the first rule that applies, so
//! deals that configure no rules run the base waterfall unchanged.

use crate::structured_credit::types::{
    AfcSpec, AllocationMode, FundingSource, PaymentCalculation, PaymentType, Recipient, ShiftMode,
    ShiftingInterestSpec, ShiftingInterestStep, StepDownSpec, StepDownTrigger, Waterfall,
    WaterfallRules,
};
use finstack_quant_core::FxHashMap;
use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;
use std::collections::BTreeSet;

/// Rewrite the interest recipients of available-funds-capped tranches to
/// capped interest at `cap_rate`.
///
/// # Arguments
///
/// * `waterfall` - Period waterfall edited in place.
/// * `afc` - Available-funds-cap rule naming the capped tranches.
/// * `cap_rate` - Cap rate (decimal), the live collateral net WAC.
pub(crate) fn apply_afc_cap(waterfall: &mut Waterfall, afc: &AfcSpec, cap_rate: f64) {
    for tier in &mut waterfall.tiers {
        for recipient in &mut tier.recipients {
            // Rewrite TrancheInterest -> CappedTrancheInterest for capped
            // tranches. Compute the replacement first so the immutable borrow
            // from the match ends before the reassignment.
            let replacement = match &recipient.calculation {
                PaymentCalculation::TrancheInterest {
                    tranche_id,
                    rounding,
                } if afc.capped_tranches.iter().any(|t| t == tranche_id) => {
                    Some(PaymentCalculation::CappedTrancheInterest {
                        tranche_id: tranche_id.clone(),
                        cap_rate,
                        rounding: *rounding,
                    })
                }
                _ => None,
            };
            if let Some(new_calc) = replacement {
                recipient.calculation = new_calc;
            }
        }
    }
}

/// Per-period deal-health metrics evaluated against [`StepDownTrigger`]s.
///
/// Each ratio is `Option<f64>`: `None` when its required denominator is
/// non-positive or missing, so evaluating a trigger that reads an unavailable
/// metric fails explicitly instead of comparing against a silent `0.0` or
/// `f64::INFINITY` sentinel (Record 13 item 1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct StepDownMetrics {
    /// Delinquent balance as a fraction of the current pool balance.
    pub delinquency_rate: Option<f64>,
    /// Cumulative loss as a fraction of the original pool balance.
    pub cumulative_loss_fraction: Option<f64>,
    /// Overcollateralization ratio: current pool ÷ rated (non-equity) notes.
    pub oc_ratio: Option<f64>,
    /// Senior credit enhancement: `(pool − senior note) ÷ pool`.
    pub credit_enhancement: Option<f64>,
}

/// Whether a single trigger passes given this period's metrics.
///
/// Returns `Err(Validation)` when the metric required by `trigger` is
/// unavailable (e.g. zero denominator).
fn trigger_passes(
    trigger: &StepDownTrigger,
    metrics: &StepDownMetrics,
) -> finstack_quant_core::Result<bool> {
    let require = |val: Option<f64>, name: &str| -> finstack_quant_core::Result<f64> {
        val.ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "step-down / shifting-interest trigger requires positive denominator for {name}"
            ))
        })
    };
    Ok(match trigger {
        StepDownTrigger::MaxCumulativeLoss(max) => {
            require(metrics.cumulative_loss_fraction, "cumulative_loss_fraction")? <= *max
        }
        StepDownTrigger::MinOcRatio(min) => require(metrics.oc_ratio, "oc_ratio")? >= *min,
        StepDownTrigger::MinCreditEnhancement(min) => {
            require(metrics.credit_enhancement, "credit_enhancement")? >= *min
        }
        StepDownTrigger::MaxDelinquency(max) => {
            require(metrics.delinquency_rate, "delinquency_rate")? <= *max
        }
    })
}

/// Whether the step-down condition holds this period: seasoned past the
/// step-down date and every configured trigger passing (vacuously true for an
/// empty trigger list).
fn step_down_active(
    spec: &StepDownSpec,
    date: Date,
    metrics: &StepDownMetrics,
) -> finstack_quant_core::Result<bool> {
    if date < spec.step_down_date {
        return Ok(false);
    }
    for trigger in &spec.triggers {
        if !trigger_passes(trigger, metrics)? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Apply per-period step-down to the waterfall's principal allocation.
///
/// Whether the deal's step-down is in effect this period: a `StepDownSpec`
/// is configured, `date` is on or after the step-down date and every
/// [`StepDownTrigger`] passes on `metrics`.
pub(crate) fn step_down_in_effect(
    rules: Option<&WaterfallRules>,
    date: Date,
    metrics: &StepDownMetrics,
) -> finstack_quant_core::Result<bool> {
    match rules.and_then(|r| r.step_down.as_ref()) {
        Some(sd) => step_down_active(sd, date, metrics),
        None => Ok(false),
    }
}

/// Switch every principal tier to pro-rata allocation weighted by current
/// balance, releasing subordination to the junior tranches. Call only while
/// [`step_down_in_effect`] holds.
///
/// # Arguments
///
/// * `waterfall` - Period waterfall edited in place.
/// * `tranche_balances` - Live note balances used as pro-rata weights.
pub(crate) fn apply_step_down(
    waterfall: &mut Waterfall,
    tranche_balances: &FxHashMap<String, Money>,
) {
    for tier in &mut waterfall.tiers {
        if tier.payment_type != PaymentType::Principal {
            continue;
        }
        tier.allocation_mode = AllocationMode::ProRata;

        // Step-down principal is pro-rata by current balance, matching shifting
        // interest. Zero-balance recipients receive no allocation.
        for recipient in &mut tier.recipients {
            let balance = tranche_id_of(recipient, TrancheRecipientScope::PrincipalOrInterest)
                .and_then(|id| tranche_balances.get(id))
                .map_or(0.0, |m| m.amount().max(0.0));
            recipient.weight = Some(balance);
        }

        // Degenerate case: every referenced tranche is retired. Leave the tier
        // at equal weights rather than emitting an all-zero weight vector,
        // which `validate_tiers` rejects as an invalid pro-rata tier.
        if tier
            .recipients
            .iter()
            .all(|r| r.weight.unwrap_or(0.0) <= 0.0)
        {
            for recipient in &mut tier.recipients {
                recipient.weight = None;
            }
        }
    }
}

#[derive(Clone, Copy)]
enum TrancheRecipientScope {
    PrincipalOnly,
    PrincipalOrInterest,
}

/// Tranche id referenced by a recipient within the requested payment scope.
fn tranche_id_of(recipient: &Recipient, scope: TrancheRecipientScope) -> Option<&str> {
    match &recipient.calculation {
        PaymentCalculation::TranchePrincipal { tranche_id, .. } => Some(tranche_id.as_str()),
        PaymentCalculation::TrancheInterest { tranche_id, .. }
            if matches!(scope, TrancheRecipientScope::PrincipalOrInterest) =>
        {
            Some(tranche_id.as_str())
        }
        _ => None,
    }
}

/// Allocate and round scheduled and unscheduled principal separately against
/// shared senior/subordinate caps before summing (Record 13 item 2).
///
/// Returns `(senior_total, subordinate_total)` in exact currency units.
pub(crate) fn allocate_shifting_interest_streams(
    scheduled: Money,
    unscheduled: Money,
    senior_prorata_share: f64,
    schedule_senior_pct: f64,
    senior_cap: Money,
    subordinate_cap: Money,
) -> finstack_quant_core::Result<(Money, Money)> {
    let ccy = scheduled.currency();
    let allocate_one = |stream: Money,
                        senior_share: f64,
                        rem_sr: Money,
                        rem_sub: Money|
     -> finstack_quant_core::Result<(Money, Money)> {
        let amt = stream.amount().max(0.0);
        if amt <= 0.0 {
            return Ok((Money::zero(ccy), Money::zero(ccy)));
        }
        let share = senior_share.clamp(0.0, 1.0);
        let raw_sr = Money::from_model_value(amt * share, ccy)?;
        let sr = Money::from_decimal(raw_sr.amount_decimal().min(rem_sr.amount_decimal()), ccy);
        let left = stream.checked_sub(sr)?;
        let sub = Money::from_decimal(left.amount_decimal().min(rem_sub.amount_decimal()), ccy);
        // Any excess above subordinate cap spills to remaining senior capacity.
        let spill = left.checked_sub(sub)?;
        let sr_spill = Money::from_decimal(
            spill
                .amount_decimal()
                .min(rem_sr.checked_sub(sr)?.amount_decimal()),
            ccy,
        );
        Ok((sr.checked_add(sr_spill)?, sub))
    };

    let (sr_sched, sub_sched) =
        allocate_one(scheduled, senior_prorata_share, senior_cap, subordinate_cap)?;
    let rem_sr = senior_cap.checked_sub(sr_sched)?;
    let rem_sub = subordinate_cap.checked_sub(sub_sched)?;
    let (sr_unsched, sub_unsched) =
        allocate_one(unscheduled, schedule_senior_pct, rem_sr, rem_sub)?;
    Ok((
        sr_sched.checked_add(sr_unsched)?,
        sub_sched.checked_add(sub_unsched)?,
    ))
}

/// Scheduled and unscheduled principal streams for shifting-interest allocation.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ShiftingInterestStreams {
    /// Contractual scheduled principal for the period.
    pub(crate) scheduled: Money,
    /// Unscheduled principal (prepayments + released recoveries) for the period.
    pub(crate) unscheduled: Money,
}

/// Apply per-period shifting-interest weights to the principal tiers,
/// computing scheduled and unscheduled allocations separately and rounding
/// each stream against shared note caps before summing (Record 13 item 2).
pub(crate) fn apply_shifting_interest(
    waterfall: &mut Waterfall,
    si: &ShiftingInterestSpec,
    months_from_closing: u32,
    senior_prorata_share: f64,
    streams: ShiftingInterestStreams,
    tranche_balances: &FxHashMap<String, Money>,
    metrics: &StepDownMetrics,
) -> finstack_quant_core::Result<()> {
    let mut locked_out = false;
    for trigger in &si.triggers {
        if !trigger_passes(trigger, metrics)? {
            locked_out = true;
            break;
        }
    }
    let step = if locked_out {
        1.0
    } else {
        senior_share(&si.schedule, months_from_closing)
    };
    let senior_prorata_share = senior_prorata_share.clamp(0.0, 1.0);
    let schedule_senior_pct = match si.mode {
        ShiftMode::ShiftOfSubordinate => senior_prorata_share + step * (1.0 - senior_prorata_share),
        ShiftMode::SeniorShare => step,
    };

    let ccy = waterfall.currency;
    let senior_cap = tranche_balances
        .get(si.senior_id.as_str())
        .copied()
        .unwrap_or_else(|| Money::zero(ccy));
    let other_cap_sum: f64 = tranche_balances
        .iter()
        .filter(|(id, _)| id.as_str() != si.senior_id.as_str())
        .map(|(_, m)| m.amount().max(0.0))
        .sum();
    let other_cap = Money::from_model_value(other_cap_sum, ccy)?;
    let (sr_alloc, sub_alloc) = allocate_shifting_interest_streams(
        streams.scheduled,
        streams.unscheduled,
        senior_prorata_share,
        schedule_senior_pct,
        senior_cap,
        other_cap,
    )?;
    let combined_alloc = sr_alloc.amount() + sub_alloc.amount();
    let senior_decimal = if combined_alloc > 0.0 {
        (sr_alloc.amount() / combined_alloc).clamp(0.0, 1.0)
    } else {
        schedule_senior_pct.clamp(0.0, 1.0)
    };

    for tier in &mut waterfall.tiers {
        if tier.payment_type != PaymentType::Principal {
            continue;
        }
        tier.allocation_mode = AllocationMode::ProRata;
        let other_ids: BTreeSet<&str> = tier
            .recipients
            .iter()
            .filter_map(|r| tranche_id_of(r, TrancheRecipientScope::PrincipalOnly))
            .filter(|id| *id != si.senior_id.as_str())
            .collect();
        let other_total: f64 = other_ids
            .iter()
            .map(|id| tranche_balances.get(*id).map_or(0.0, |m| m.amount()))
            .sum();
        let other_count = other_ids.len();
        for recipient in &mut tier.recipients {
            let id =
                tranche_id_of(recipient, TrancheRecipientScope::PrincipalOnly).map(str::to_string);
            if let Some(id) = id {
                let weight = if id == si.senior_id {
                    senior_decimal
                } else if other_total > 0.0 {
                    (1.0 - senior_decimal) * tranche_balances.get(&id).map_or(0.0, |m| m.amount())
                        / other_total
                } else if other_count > 0 {
                    (1.0 - senior_decimal) / other_count as f64
                } else {
                    0.0
                };
                recipient.weight = Some(weight);
            } else {
                recipient.weight = Some(0.0);
            }
        }
        if tier
            .recipients
            .iter()
            .all(|r| r.weight.unwrap_or(0.0) <= 0.0)
        {
            for recipient in &mut tier.recipients {
                recipient.weight = None;
            }
        }
    }
    Ok(())
}

/// Compute required principal paydown to reach target OC, accounting for
/// funding cash already included in the collateral base `current_pool`
/// (Record 13 item 3): if paying `x` consumes `c = min(x, cash_inside_base)`
/// from `current_pool`, the post-action base is `B' = current_pool - c` and
/// post-action notes are `N' = notes - x`, requiring `B' - N' >= target(B')`.
///
/// Closed-form two-branch solution for `target(B') = max(floor_amt, f · B')`:
/// 1. Inside-cash branch (`x <= c_eff`): `B' - N' = B - N` is invariant. When
///    `B - N >= floor_amt`, solving `f · (B - x) <= B - N` yields
///    `x_inside = max(0, (N - (1 - f) · B) / f)` (or `0` when `f == 0`). If
///    `x_inside <= c_eff`, that is the exact minimum paydown.
/// 2. Outside-cash branch (`c = c_eff`): `B' = max(0, B - c_eff)` and
///    `T' = spec.target(B', original_pool)`, yielding
///    `x = clamp(N - max(0, B' - T'), 0, max(0, N))`.
pub(crate) fn target_oc_required_paydown(
    spec: &super::super::types::TargetOcSpec,
    current_pool: f64,
    original_pool: f64,
    notes: f64,
    cash_inside_base: f64,
) -> f64 {
    let b = current_pool.max(0.0);
    let n = notes.max(0.0);
    let c_eff = cash_inside_base.min(b).max(0.0);
    if c_eff <= 0.0 {
        let target = spec.target(b, original_pool);
        return (n - (b - target).max(0.0)).max(0.0).min(n);
    }

    let floor_amt = (spec.floor_fraction_of_original * original_pool).max(0.0);
    let f = spec.fraction_of_current.max(0.0);
    let opening_oc = b - n;
    if opening_oc >= floor_amt {
        let x_inside = if f > 0.0 {
            ((n - (1.0 - f) * b) / f).max(0.0)
        } else {
            0.0
        };
        if x_inside <= c_eff {
            return x_inside.min(n);
        }
    }

    let pool_after = (b - c_eff).max(0.0);
    let target = spec.target(pool_after, original_pool);
    (n - (pool_after - target).max(0.0)).max(0.0).min(n)
}

/// Apply targeted-overcollateralization amortization to the principal tiers.
pub(crate) fn apply_target_oc(
    waterfall: &mut Waterfall,
    spec: &super::super::types::TargetOcSpec,
    current_pool: f64,
    original_pool: f64,
    cash_inside_base: f64,
    tranche_balances: &FxHashMap<String, Money>,
) {
    // Deduplicate tranche IDs so a class named in multiple principal tiers
    // (e.g., regular + turbo) is counted once in aggregate notes.
    let note_ids: BTreeSet<&str> = waterfall
        .tiers
        .iter()
        .filter(|tier| tier.payment_type == PaymentType::Principal)
        .flat_map(|tier| tier.recipients.iter())
        .filter_map(|recipient| tranche_id_of(recipient, TrancheRecipientScope::PrincipalOnly))
        .collect();
    let notes: f64 = note_ids
        .iter()
        .map(|id| tranche_balances.get(*id).map_or(0.0, |m| m.amount()))
        .sum();
    let mut required =
        target_oc_required_paydown(spec, current_pool, original_pool, notes, cash_inside_base);
    for tier in &mut waterfall.tiers {
        match tier.payment_type {
            PaymentType::Principal => {
                tier.funding = Some(FundingSource::InterestThenPrincipal);
                tier.recipients.retain(|recipient| {
                    !matches!(recipient.calculation, PaymentCalculation::ResidualCash)
                });
                for recipient in &mut tier.recipients {
                    if let PaymentCalculation::TranchePrincipal {
                        tranche_id,
                        target_balance,
                        ..
                    } = &mut recipient.calculation
                    {
                        let balance = tranche_balances
                            .get(tranche_id.as_str())
                            .copied()
                            .unwrap_or(Money::from((0_i64, waterfall.currency)));
                        let pay = balance.amount().max(0.0).min(required);
                        required -= pay;
                        *target_balance =
                            Money::from_model_value(balance.amount() - pay, balance.currency())
                                .ok()
                                .or(Some(balance));
                    }
                }
            }
            PaymentType::Residual => {
                tier.funding = Some(FundingSource::InterestThenPrincipal);
            }
            _ => {}
        }
    }
}

/// Point every `NetWacCarryover` recipient at its tranche's carryover
/// balance brought into the period.
///
/// # Arguments
///
/// * `waterfall` - Period waterfall edited in place.
/// * `carryover` - Net-WAC carryover balance per tranche id.
pub(crate) fn apply_net_wac_carryover(
    waterfall: &mut Waterfall,
    carryover: &FxHashMap<String, Money>,
) {
    for tier in &mut waterfall.tiers {
        for recipient in &mut tier.recipients {
            if let PaymentCalculation::NetWacCarryover { tranche_id, amount } =
                &mut recipient.calculation
                && let Some(balance) = carryover.get(tranche_id.as_str())
            {
                *amount = *balance;
            }
        }
    }
}

/// Point every `ReserveReplenishment` recipient at this period's reserve
/// target (the template inserts the recipient with a placeholder target).
///
/// # Arguments
///
/// * `waterfall` - Period waterfall edited in place.
/// * `target` - Reserve target balance for the period.
pub(crate) fn apply_reserve_target(waterfall: &mut Waterfall, target: Money) {
    for tier in &mut waterfall.tiers {
        for recipient in &mut tier.recipients {
            if let PaymentCalculation::ReserveReplenishment { target_balance } =
                &mut recipient.calculation
            {
                *target_balance = target;
            }
        }
    }
}

/// Lock out investor principal during a controlled-accumulation period.
///
/// Sets every `TranchePrincipal` recipient's target to the tranche's *current*
/// balance, so the principal tier requests nothing this period and the investor
/// balances stay flat. Residual cash (including excess interest that would
/// otherwise sweep into senior principal) flows on to the equity/residual tier.
/// Pool principal itself is withheld from the waterfall separately (held in the
/// accumulation funding account) and released as a bullet at the accumulation
/// end. Only called while accumulating.
///
/// # Arguments
///
/// * `waterfall` - Period waterfall edited in place.
/// * `tranche_balances` - Live note balances held flat this period.
pub(crate) fn apply_accumulation_lockout(
    waterfall: &mut Waterfall,
    tranche_balances: &FxHashMap<String, Money>,
) {
    for tier in &mut waterfall.tiers {
        if tier.payment_type != PaymentType::Principal {
            continue;
        }
        for recipient in &mut tier.recipients {
            if let PaymentCalculation::TranchePrincipal {
                tranche_id,
                target_balance,
                ..
            } = &mut recipient.calculation
                && let Some(balance) = tranche_balances.get(tranche_id.as_str())
            {
                *target_balance = Some(*balance);
            }
        }
    }
}

/// Senior share in effect at `months`: the `senior_decimal` of the schedule step
/// with the greatest `months_from_closing` not exceeding `months` (or the
/// earliest step's share when the deal is younger than every step, defaulting to
/// full lock-out for an empty schedule).
///
/// Scanning for the max-qualifying step — rather than breaking on the first
/// later step — keeps the result correct even if the schedule is not sorted
/// ascending. (`WaterfallRules::validate` enforces a strictly-ascending
/// schedule, so this is defense-in-depth for any direct caller.)
fn senior_share(schedule: &[ShiftingInterestStep], months: u32) -> f64 {
    schedule
        .iter()
        .filter(|s| s.months_from_closing <= months)
        .max_by_key(|s| s.months_from_closing)
        .or_else(|| schedule.iter().min_by_key(|s| s.months_from_closing))
        .map_or(1.0, |s| s.senior_decimal)
}

#[cfg(test)]
mod step_down_weight_tests {
    use super::*;
    use crate::structured_credit::types::{StepDownSpec, WaterfallTier};
    use finstack_quant_core::currency::Currency;
    use time::Month;

    fn principal_tier() -> WaterfallTier {
        WaterfallTier::new("principal", 1, PaymentType::Principal)
            .allocation_mode(AllocationMode::Sequential)
            .add_recipient(Recipient::tranche_principal("A_principal", "A", None))
            .add_recipient(Recipient::tranche_principal("B_principal", "B", None))
    }

    /// Metrics that pass every trigger, so the date alone drives activation.
    fn healthy_metrics() -> StepDownMetrics {
        StepDownMetrics {
            delinquency_rate: Some(0.0),
            cumulative_loss_fraction: Some(0.0),
            oc_ratio: Some(2.0),
            credit_enhancement: Some(0.5),
        }
    }

    fn balances(a: f64, b: f64) -> FxHashMap<String, Money> {
        let mut m = FxHashMap::default();
        m.insert(
            "A".to_string(),
            Money::new(a, Currency::USD).expect("valid money fixture"),
        );
        m.insert(
            "B".to_string(),
            Money::new(b, Currency::USD).expect("valid money fixture"),
        );
        m
    }

    fn stepped_down_rules(date: Date) -> WaterfallRules {
        WaterfallRules {
            step_down: Some(StepDownSpec {
                step_down_date: date,
                triggers: Vec::new(),
            }),
            ..Default::default()
        }
    }

    /// Active step-down principal is weighted by current tranche balance.
    #[test]
    fn step_down_weights_principal_by_current_balance() {
        let date = Date::from_calendar_date(2026, Month::January, 1).expect("date");
        let base = Waterfall::new(Currency::USD)
            .add_tier(principal_tier())
            .validated()
            .expect("valid waterfall");
        let rules = stepped_down_rules(date);
        let metrics = healthy_metrics();

        assert!(step_down_in_effect(Some(&rules), date, &metrics).expect("step down"));
        let mut resolved = base;
        apply_step_down(&mut resolved, &balances(500.0, 50.0));

        let tier = resolved
            .tiers
            .iter()
            .find(|t| t.payment_type == PaymentType::Principal)
            .expect("principal tier");
        assert_eq!(tier.allocation_mode, AllocationMode::ProRata);

        let weight = |id: &str| {
            tier.recipients
                .iter()
                .find(|r| r.id == id)
                .and_then(|r| r.weight)
                .expect("principal recipient must have a weight")
        };
        assert!(
            (weight("A_principal") - 500.0).abs() < 1e-9,
            "senior weight must be its current balance, got {}",
            weight("A_principal")
        );
        assert!(
            (weight("B_principal") - 50.0).abs() < 1e-9,
            "junior weight must be its current balance, got {}",
            weight("B_principal")
        );
    }

    /// Fully retired tiers leave weights unset instead of emitting all zeros.
    #[test]
    fn step_down_with_all_tranches_retired_leaves_weights_unset() {
        let date = Date::from_calendar_date(2026, Month::January, 1).expect("date");
        let base = Waterfall::new(Currency::USD)
            .add_tier(principal_tier())
            .validated()
            .expect("valid waterfall");
        let rules = stepped_down_rules(date);

        assert!(step_down_in_effect(Some(&rules), date, &healthy_metrics()).expect("step down"));
        let mut resolved = base;
        apply_step_down(&mut resolved, &balances(0.0, 0.0));

        let tier = resolved
            .tiers
            .iter()
            .find(|t| t.payment_type == PaymentType::Principal)
            .expect("principal tier");
        assert!(
            tier.recipients.iter().all(|r| r.weight.is_none()),
            "a fully-retired structure must not emit an all-zero weight vector"
        );
    }

    /// A step-down before its date is not in effect.
    #[test]
    fn step_down_is_not_in_effect_before_its_date() {
        let future = Date::from_calendar_date(2030, Month::January, 1).expect("date");
        let now = Date::from_calendar_date(2026, Month::January, 1).expect("date");
        let rules = stepped_down_rules(future);
        assert!(!step_down_in_effect(Some(&rules), now, &healthy_metrics()).expect("step down"));
        assert!(!step_down_in_effect(None, now, &healthy_metrics()).expect("step down"));
    }

    #[test]
    fn target_oc_deduplicates_duplicate_tranche_principal_recipients() {
        use crate::structured_credit::types::TargetOcSpec;

        let mut wf = Waterfall::new(Currency::USD)
            .add_tier(
                WaterfallTier::new("principal_regular", 1, PaymentType::Principal)
                    .allocation_mode(AllocationMode::Sequential)
                    .add_recipient(Recipient::tranche_principal("A_reg", "A", None)),
            )
            .add_tier(
                WaterfallTier::new("principal_turbo", 2, PaymentType::Principal)
                    .allocation_mode(AllocationMode::Sequential)
                    .add_recipient(Recipient::tranche_principal("A_turbo", "A", None))
                    .add_recipient(Recipient::tranche_principal("B_turbo", "B", None)),
            )
            .validated()
            .expect("valid waterfall");
        let spec = TargetOcSpec {
            fraction_of_current: 0.2,
            floor_fraction_of_original: 0.0,
        };
        // Unique notes = 100 + 50 = 150; current_pool - target_oc = 100 - 20 = 80; required = 70.
        apply_target_oc(&mut wf, &spec, 100.0, 100.0, 0.0, &balances(100.0, 50.0));

        let target_of = |tier_idx: usize, rec_id: &str| {
            let rec = wf.tiers[tier_idx]
                .recipients
                .iter()
                .find(|r| r.id == rec_id)
                .expect("recipient");
            match rec.calculation {
                PaymentCalculation::TranchePrincipal {
                    target_balance: Some(bal),
                    ..
                } => bal.amount(),
                _ => panic!("expected TranchePrincipal with target_balance"),
            }
        };
        assert!((target_of(0, "A_reg") - 30.0).abs() < 1e-9);
        assert!((target_of(1, "A_turbo") - 100.0).abs() < 1e-9);
        assert!((target_of(1, "B_turbo") - 50.0).abs() < 1e-9);
    }

    #[test]
    fn shifting_interest_deduplicates_duplicate_junior_recipients() {
        let mut wf = Waterfall::new(Currency::USD)
            .add_tier(
                WaterfallTier::new("principal", 1, PaymentType::Principal)
                    .allocation_mode(AllocationMode::Sequential)
                    .add_recipient(Recipient::tranche_principal("A_prin", "A", None))
                    .add_recipient(Recipient::tranche_principal("B_prin_1", "B", None))
                    .add_recipient(Recipient::tranche_principal("B_prin_2", "B", None))
                    .add_recipient(Recipient::tranche_principal("C_prin", "C", None)),
            )
            .validated()
            .expect("valid waterfall");
        let mut bals = balances(100.0, 60.0);
        bals.insert(
            "C".to_string(),
            Money::new(40.0, Currency::USD).expect("valid money fixture"),
        );
        let si = ShiftingInterestSpec {
            senior_id: "A".to_string(),
            schedule: vec![ShiftingInterestStep {
                months_from_closing: 0,
                senior_decimal: 0.5,
            }],
            mode: ShiftMode::SeniorShare,
            triggers: Vec::new(),
        };
        // Unique junior total = 60 + 40 = 100; senior share = 0.5 -> junior share = 0.5.
        apply_shifting_interest(
            &mut wf,
            &si,
            0,
            0.5,
            ShiftingInterestStreams {
                scheduled: Money::zero(Currency::USD),
                unscheduled: Money::from((100_i64, Currency::USD)),
            },
            &bals,
            &healthy_metrics(),
        )
        .expect("shifting interest");

        let weight_of = |rec_id: &str| {
            wf.tiers[0]
                .recipients
                .iter()
                .find(|r| r.id == rec_id)
                .and_then(|r| r.weight)
                .expect("weight")
        };
        assert!((weight_of("A_prin") - 0.5).abs() < 1e-9);
        assert!((weight_of("B_prin_1") - 0.3).abs() < 1e-9);
        assert!((weight_of("C_prin") - 0.2).abs() < 1e-9);
    }

    #[test]
    fn target_oc_required_paydown_exact_closed_form_branches() {
        let linear = crate::structured_credit::types::TargetOcSpec {
            fraction_of_current: 0.10,
            floor_fraction_of_original: 0.0,
        };
        // Inside-cash branch: B=100, N=95, C=100, f=0.10 -> exact 50.0 (B'=50, N'=45, OC=5=10%*50).
        let x1 = target_oc_required_paydown(&linear, 100.0, 100.0, 95.0, 100.0);
        assert!((x1 - 50.0).abs() < 1e-12, "x1={x1}");

        // Inside-cash branch: B=100, N=92, C=25, f=0.10 -> exact 20.0 (B'=80, N'=72, OC=8=10%*80).
        let x2 = target_oc_required_paydown(&linear, 100.0, 100.0, 92.0, 25.0);
        assert!((x2 - 20.0).abs() < 1e-12, "x2={x2}");

        // Outside-cash branch: B=100, N=95, C=10, f=0.10 -> exact 14.0 (B'=90, T'=9, N'=81).
        let x3 = target_oc_required_paydown(&linear, 100.0, 100.0, 95.0, 10.0);
        assert!((x3 - 14.0).abs() < 1e-12, "x3={x3}");

        // Floor binding on outside-cash branch: B=100, N=95, C=10, f=0.05, floor=8 -> B'=90, T'=8, x=13.0.
        let floored = crate::structured_credit::types::TargetOcSpec {
            fraction_of_current: 0.05,
            floor_fraction_of_original: 0.08,
        };
        let x4 = target_oc_required_paydown(&floored, 100.0, 100.0, 95.0, 10.0);
        assert!((x4 - 13.0).abs() < 1e-12, "x4={x4}");
    }
}
