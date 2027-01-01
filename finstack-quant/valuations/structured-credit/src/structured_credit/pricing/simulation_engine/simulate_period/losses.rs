//! Realized-loss allocation and the loss-driven period tests.

use super::super::state::{SimulationState, WRITEDOWN_DE_MINIMIS};
use crate::structured_credit::types::{StructuredCredit, Waterfall};
use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;

/// The loss-allocation policy decides whether realized loss reaches the
/// note balances now (`WriteDown`: RMBS/CMBS realized-loss allocation) or
/// only as unpaid principal at legal final (`ParPreserving`: CLO/ABS notes
/// carry par, keep accruing their full coupon ahead of the residual, and
/// the OC tests do the de-levering). The cumulative realized loss still drives
/// every loss-based trigger under both policies.
///
/// Under `WriteDown` the cumulative realized loss not yet allocated is
/// written off the notes bottom-up (each capped at its balance, the excess
/// cascading upward) before the waterfall runs.
///
/// # Arguments
///
/// * `state` - Simulation state whose note balances and results are written down.
/// * `instrument` - Deal whose loss-allocation policy applies.
/// * `pay_date` - Payment date the write-downs are dated.
pub(super) fn allocate_realized_loss(
    state: &mut SimulationState,
    instrument: &StructuredCredit,
    pay_date: Date,
) -> Result<()> {
    let write_down_at_default = matches!(
        instrument.effective_loss_allocation()?,
        crate::structured_credit::LossAllocationPolicy::WriteDown
    );

    if write_down_at_default && state.cumulative_realized_loss > WRITEDOWN_DE_MINIMIS {
        // Allocate incremental net loss bottom-up. Cap each tranche's
        // write-down at current balance so
        // `principal_repaid + write-down ≤ original_balance`; any excess loss
        // cascades to the next-most-senior tranche.
        let mut already_allocated_money = Money::zero(state.currency);
        for tranche in &state.tranches.tranches {
            if let Some(res) = state.results.get(tranche.id.as_str()) {
                already_allocated_money =
                    already_allocated_money.checked_add(res.total_writedown)?;
            }
        }
        let already_allocated = already_allocated_money.amount();
        let mut remaining_loss =
            (state.cumulative_realized_loss - state.initial_realized_loss - already_allocated)
                .max(0.0);
        // Iterate `loss_alloc_order` by index rather than cloning it each
        // period: each `idx` read is a short immutable borrow of `state` that
        // ends before the tranche-balance / results mutations below, so there
        // is no borrow conflict and no per-period allocation.
        for k in 0..state.loss_alloc_order.len() {
            let idx = state.loss_alloc_order[k];
            if remaining_loss <= WRITEDOWN_DE_MINIMIS {
                break;
            }
            let tranche_id_str = state.tranches.tranches[idx].id.as_str();

            // The tranche can absorb at most its current outstanding balance.
            // `tranche_balances` already nets out every prior principal
            // payment AND prior write-down, so capping the incremental
            // write-down here keeps `principal_repaid + write-down ≤ face`.
            let current = state
                .tranche_balances
                .get(tranche_id_str)
                .map(|m| m.amount())
                .unwrap_or(0.0);
            if current <= WRITEDOWN_DE_MINIMIS {
                continue;
            }

            let incremental = remaining_loss.min(current);
            remaining_loss -= incremental;
            if incremental > WRITEDOWN_DE_MINIMIS {
                // Reduce tranche balance BEFORE waterfall execution.
                if let Some(current_balance) = state.tranche_balances.get_mut(tranche_id_str) {
                    let new_balance = (current_balance.amount() - incremental).max(0.0);
                    *current_balance = Money::from_model_value(new_balance, state.currency)?;
                }

                let writedown = Money::from_model_value(incremental, state.currency)?;
                if let Some(res) = state.results.get_mut(tranche_id_str) {
                    res.writedown_flows.push((pay_date, writedown));
                    res.total_writedown = res.total_writedown.checked_add(writedown)?;
                }
            }
        }

        // Unallocated loss after every tranche is fully impaired. Assign
        // (do not `+=`): `remaining_loss` is already the cumulative residual.
        if remaining_loss > WRITEDOWN_DE_MINIMIS {
            state.cumulative_loss_unallocated = remaining_loss;
        }

        // Invariant: unallocated loss can only be non-zero once every tranche
        // is fully written down (no notional left to absorb it). Debug-only —
        // compiled out in release builds.
        if cfg!(debug_assertions) && state.cumulative_loss_unallocated > WRITEDOWN_DE_MINIMIS {
            let mut total_face = Money::zero(state.currency);
            let mut total_writedown = Money::zero(state.currency);
            let mut total_principal = Money::zero(state.currency);
            for tranche in &state.tranches.tranches {
                total_face = total_face.checked_add(tranche.current_balance)?;
                if let Some(res) = state.results.get(tranche.id.as_str()) {
                    total_writedown = total_writedown.checked_add(res.total_writedown)?;
                    total_principal = total_principal.checked_add(res.total_principal)?;
                }
            }
            let total_face = total_face.amount();
            let total_writedown = total_writedown.amount();
            let total_principal = total_principal.amount();
            debug_assert!(
                total_writedown + total_principal >= total_face - WRITEDOWN_DE_MINIMIS,
                "unallocated loss {} surfaced but structure is not fully \
                 retired: face={total_face}, writedown={total_writedown}, \
                 principal={total_principal}",
                state.cumulative_loss_unallocated,
            );
        }
    }
    Ok(())
}

/// Recovery value of defaulted collateral whose cash has not yet arrived:
/// the OC tests carry it as collateral (CLO convention: defaulted
/// obligations at their assumed recovery), so a default costs the test its
/// expected loss rather than the whole defaulted par.
/// Defaulted collateral is carried at its modeled recovery value by
/// default; a `MarketValue` rule carries the defaulted par at that price.
///
/// # Arguments
///
/// * `state` - Simulation state holding the recovery queue.
/// * `waterfall` - Base waterfall whose coverage rules set the valuation.
pub(super) fn defaulted_collateral_value(
    state: &SimulationState,
    waterfall: &Waterfall,
) -> Result<Money> {
    Ok(
        match waterfall
            .coverage_rules
            .as_ref()
            .map(|rules| rules.defaulted_valuation)
            .unwrap_or_default()
        {
            crate::structured_credit::types::DefaultedValuation::Recovery => {
                state.recovery_queue.pending_amount(state.currency)?
            }
            crate::structured_credit::types::DefaultedValuation::MarketValue { pct } => {
                Money::from_model_value(
                    state.recovery_queue.pending_par(state.currency)?.amount() * pct / 100.0,
                    state.currency,
                )?
            }
        },
    )
}

/// Early amortization (master-trust style): once cumulative losses reach the
/// configured threshold, the revolving period ends immediately and the deal
/// begins amortizing, regardless of the scheduled revolving-period end.
/// Either test is an event: once it fires the revolving period stays
/// closed. The excess-spread test reads the duration-weighted trailing average
/// of the annualized excess spread over three completed calendar months.
///
/// # Arguments
///
/// * `state` - Simulation state with the cumulative loss and excess-spread history.
/// * `instrument` - Deal whose early-amortization rule is tested.
///
/// # Errors
///
/// Returns `Error::Validation` if a cumulative-loss early-amortization rule is
/// configured on a deal with a non-positive original pool balance.
pub(super) fn early_amortization_trigger_reason(
    state: &SimulationState,
    instrument: &StructuredCredit,
) -> Result<Option<&'static str>> {
    let Some(spec) = instrument
        .waterfall_rules
        .as_ref()
        .and_then(|rules| rules.early_amortization.as_ref())
    else {
        return Ok(None);
    };
    let loss_breached = match spec.max_cumulative_loss {
        Some(max_loss) => {
            let denom = state.original_pool_balance.amount();
            if denom <= 0.0 {
                return Err(finstack_quant_core::Error::Validation(
                    "early-amortization cumulative loss test requires positive original pool balance"
                        .to_string(),
                ));
            }
            state.cumulative_realized_loss / denom >= max_loss
        }
        None => false,
    };
    if loss_breached {
        return Ok(Some("cumulative_loss_threshold"));
    }
    let spread_breached = spec.min_excess_spread_3m.is_some_and(|floor| {
        const TARGET_MONTHS: f64 = 3.0;
        let mut remaining = TARGET_MONTHS;
        let mut weighted_sum = 0.0_f64;
        for &(months, rate) in state.excess_spread_history.iter().rev() {
            if remaining <= 1e-9 {
                break;
            }
            let w = months.max(0.0).min(remaining);
            weighted_sum += w * rate;
            remaining -= w;
        }
        remaining <= 1e-9 && (weighted_sum / TARGET_MONTHS) < floor
    });
    Ok(spread_breached.then_some("excess_spread_3m"))
}

#[cfg(test)]
pub(super) fn early_amortization_event(
    state: &SimulationState,
    instrument: &StructuredCredit,
) -> Result<bool> {
    Ok(early_amortization_trigger_reason(state, instrument)?.is_some())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::structured_credit::types::{LossRecognition, TrancheStructure, WaterfallRules};
    use crate::structured_credit::{AssetPool, EarlyAmortizationSpec};
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::money::Money;

    fn test_state(
        orig_balance: f64,
        history: Vec<(f64, f64)>,
    ) -> (StructuredCredit, SimulationState<'static>) {
        let mut deal = StructuredCredit::example().expect("deal");
        deal.waterfall_rules = Some(WaterfallRules {
            early_amortization: Some(EarlyAmortizationSpec {
                max_cumulative_loss: Some(0.05),
                min_excess_spread_3m: Some(0.02),
                ..EarlyAmortizationSpec::default()
            }),
            ..WaterfallRules::default()
        });
        let pool: &'static AssetPool = Box::leak(Box::new(deal.pool.clone()));
        let tranches: &'static TrancheStructure = Box::leak(Box::new(deal.tranches.clone()));
        let mut state =
            SimulationState::new(pool, tranches, deal.closing_date, deal.closing_date, 12)
                .expect("state");
        state.original_pool_balance = Money::new(orig_balance, Currency::USD).expect("money");
        state.loss_recognition = LossRecognition::AtDefault;
        state.excess_spread_history = history;
        (deal, state)
    }

    #[test]
    fn early_amortization_excess_spread_requires_three_completed_calendar_months() {
        // Two 1-month periods (2 months total) must NOT trigger even below floor.
        let (deal, state_2m) = test_state(1_000_000.0, vec![(1.0, 0.0), (1.0, 0.0)]);
        assert!(!early_amortization_event(&state_2m, &deal).expect("eval"));

        // One quarterly period (3 months total) satisfies the 3-month window.
        let (deal, state_3m) = test_state(1_000_000.0, vec![(3.0, 0.01)]);
        assert!(early_amortization_event(&state_3m, &deal).expect("eval"));

        // Duration-weighted trailing 3 months: 1m at 0.03 + 2m at 0.018 => 0.022 >= 0.02.
        let (deal, state_weighted) = test_state(1_000_000.0, vec![(1.0, 0.03), (2.0, 0.018)]);
        assert!(!early_amortization_event(&state_weighted, &deal).expect("eval"));
    }

    #[test]
    fn early_amortization_rejects_zero_original_pool_balance() {
        let (deal, state) = test_state(0.0, Vec::new());
        let err = early_amortization_event(&state, &deal)
            .expect_err("zero original pool balance must error");
        assert!(err.to_string().contains("original pool balance"), "{err}");
    }
}
