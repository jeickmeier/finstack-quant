//! Period simulation driver.

use super::super::conservation::{assert_cash_conserved, recycle_reinvestment_principal};
use super::super::orchestration::model_age;
use super::super::period_helpers::{SimulationPeriod, live_afc_cap_rate};
use super::super::state::{SimulationState, WRITEDOWN_DE_MINIMIS};
use crate::structured_credit::types::{
    LossRecognition, RecipientType, StructuredCredit, Waterfall,
};
use finstack_quant_core::FxHashMap;
use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;

use super::super::*;
use super::cash::{AccumulationPhase, WaterfallCash};
use super::period_waterfall::{PeriodRuleFlags, PeriodRuleFlows, insert_hedge_payments};

/// Deal-level inputs shared by the phases of one period.
pub(in super::super) struct PeriodInputs<'a> {
    /// The deal being simulated.
    pub(super) instrument: &'a StructuredCredit,
    /// The deal's base waterfall.
    pub(super) waterfall: &'a Waterfall,
    /// Market data for floating coupons and fees.
    pub(super) context: &'a MarketContext,
    /// Dates of the period.
    pub(super) period: SimulationPeriod,
    /// Start of the period (the previous payment date, or closing).
    pub(super) period_start: Date,
    /// Interest claim per tranche as the waterfall spec defines it.
    pub(super) claim_caps: &'a FxHashMap<&'a str, Option<f64>>,
}

/// Simulate a single payment period.
///
/// Period execution order matches INTEX/Bloomberg convention:
///   1. Calculate pool cashflows (interest, principal, default, recovery)
///   2. Allocate losses through capital structure (using expected loss at default)
///   3. Execute waterfall on post-loss tranche balances
///   4. Record cashflows and update tranche balances
///   5. Update pool balance
///
/// Loss allocation uses **expected net loss** = default * (1 - recovery_rate),
/// applied at the point of default. This decouples loss recognition from cash
/// timing of recovery receipts (which are lagged). Recoveries still flow through
/// the waterfall as cash when they mature from the recovery queue.
/// Zero out a negative residual within the de-minimis tolerance.
pub(super) fn snap_de_minimis(amount: Money) -> Money {
    if amount.amount() < 0.0 && amount.amount() >= -WRITEDOWN_DE_MINIMIS {
        Money::from((0_i64, amount.currency()))
    } else {
        amount
    }
}

pub(in super::super) fn simulate_period(
    state: &mut SimulationState,
    instrument: &StructuredCredit,
    waterfall: &Waterfall,
    period: SimulationPeriod,
    context: &MarketContext,
    months_per_period: f64,
    source: &mut (impl PoolFlowSource + ?Sized),
) -> Result<()> {
    let pay_date = period.payment;
    let as_of = period.valuation;
    // Opening collateral balance: the base for this period's excess spread.
    let opening_pool_balance = state.pool_outstanding.amount();
    // Seasoning for PSA/SDA ramps = collateral age, not deal age: the
    // pool's balance-weighted average loan age at closing (WALA, derived
    // from asset acquisition dates) plus the months elapsed since closing.
    // Seasoned collateral therefore enters the ramp partway up instead of
    // restarting at month zero on the deal closing date.
    let pool_age = |date| -> Result<u32> {
        Ok(state.closing_seasoning_months + model_age(instrument, state.closing_date, date)?)
    };
    let seasoning = pool_age(period.accrual_start)?..pool_age(period.accrual_end)?;
    state.seasoning_months = seasoning.end;

    // Capture period start before updating prev_date (for accrual calculations)
    let period_start = period.accrual_start;
    let previous_payment = state.prev_date.unwrap_or(state.closing_date);

    // Reserve interest accrues on the opening balance, before this period's
    // collateral draws debit the account; it is routed after the pool flows.
    let reserve_interest_amount =
        super::super::reserve::reserve_interest_amount(state, previous_payment, pay_date)?;

    // Live available-funds cap for this period: the current collateral WAC (net
    // of the AFC fee load), read from the start-of-period pool state before this
    // period's pool flows amortize it. `0.0` when no AFC rule is configured. Used
    // for both the cash *routed* to capped tranches (the per-period AFC waterfall
    // below) and the interest *recorded* (Step 5), so the two cannot diverge.
    let live_afc_cap = live_afc_cap_rate(instrument, state, context, period_start)?;

    // Per-tranche interest CLAIMS as the waterfall spec defines them (F3): an
    // uncapped recipient owes the full coupon, a capped recipient owes the
    // capped coupon (the capped-off portion never defers), and a debt tranche
    // with no interest recipient owes nothing. Extracted from the base
    // waterfall with the live AFC cap applied exactly as the AFC rule
    // does, so these claims match what the period waterfall allocates. Shared
    // by the excess-spread/reserve sizing below and the Step-5 recording.
    let claim_caps = crate::structured_credit::pricing::waterfall::interest_claim_caps(
        waterfall,
        instrument
            .waterfall_rules
            .as_ref()
            .and_then(|rules| rules.afc.as_ref()),
        live_afc_cap,
    );

    // Card master trust: the first period outside the revolving period (its
    // scheduled end, an early-amortization event, a trigger that stops
    // reinvestment, or redemption) fixes the investor allocation on the
    // receivables held at the period's opening. When the period opens already
    // outside the window the base is fixed before the pool flows; when this
    // period's own event closes the window the flows have run on the live
    // (equal) opening balance and the base is fixed from it afterwards.
    let card_opening_balances = instrument
        .credit_model
        .card
        .as_ref()
        .filter(|_| state.card_flow_base.is_none())
        .map(|card| -> Result<Vec<f64>> {
            card.investor_flow_base(&state.pool_state.balances, state.currency)
        })
        .transpose()?;
    if let Some(base) = card_opening_balances.as_ref() {
        let revolving = !state.early_amortization_triggered
            && !period.redemption
            && state
                .pool
                .reinvestment_period
                .as_ref()
                .is_some_and(|window| window.is_active && pay_date <= window.end);
        if !revolving {
            state.card_flow_base = Some(base.clone());
        }
    }

    // Lender draws: scheduled draws due by this payment date and, while the
    // deal revolves, a re-advance up to the note's commitment and the
    // borrowing base. The cash joins principal proceeds (recycled while
    // revolving) and the note's balance rises by the same amount.
    apply_tranche_draws(state, instrument, &period, pay_date)?;

    // ── Step 1: Calculate pool cashflows for the period ──────────────
    // Special-servicing flags at the period's opening: a loan defaulting
    // this period is specially serviced (and pays the fee) from the next.
    let special_serviced_open = state.pool_state.special_serviced.clone();
    let pool_flows = source.calculate_pool_flows(PoolFlowRequest {
        state,
        instrument,
        pay_date,
        accrual_end: period.accrual_end,
        prev_date: period_start,
        seasoning,
        months_per_period,
        context,
    })?;

    // Route the reserve interest per the pool's destination: waterfall
    // proceeds, a named tranche (outside the waterfall and the IC numerator),
    // or the reserve itself.
    let reserve_interest =
        super::super::reserve::route_reserve_interest(state, reserve_interest_amount, pay_date)?;

    // Hedge swaps settle through the waterfall: net receipts join interest
    // proceeds below, net payments become fee recipients in the period
    // waterfall.
    let hedge_flows = super::super::hedges::period_hedge_flows(state, previous_payment, pay_date)?;

    // Principal consumed by the collateral this period: draws funded from
    // principal collections and revolver repayments diverted to replenish the
    // reserve. Neither reaches the waterfall.
    let principal_to_collateral = pool_flows
        .draw_from_principal
        .checked_add(pool_flows.reserve_replenished)?;
    // Draw funding and replenishment are each bounded by the collections, so
    // a negative remainder can only be float noise; snap it before the
    // waterfall's sign check.
    let pool_principal = snap_de_minimis(
        pool_flows
            .scheduled_principal
            .checked_add(pool_flows.prepayment)?
            .checked_sub(principal_to_collateral)?,
    );
    if pool_principal.amount() < -WRITEDOWN_DE_MINIMIS {
        return Err(finstack_quant_core::Error::Validation(format!(
            "collateral consumed {} of principal but only {} was collected on {}",
            principal_to_collateral.amount(),
            pool_flows
                .scheduled_principal
                .checked_add(pool_flows.prepayment)?
                .amount(),
            pay_date
        )));
    }

    let inputs = PeriodInputs {
        instrument,
        waterfall,
        context,
        period,
        period_start,
        claim_caps: &claim_caps,
    };
    if state.collect_diagnostics {
        super::cash::record_opening_accruals(state, &inputs)?;
    }

    state.prev_date = Some(pay_date);

    super::cash::queue_recoveries(state, &pool_flows, pay_date)?;

    // Release matured recoveries (these become cash for waterfall distribution)
    let (released_recoveries, released_par) = state
        .recovery_queue
        .release_matured(pay_date, state.currency)?;

    // Snapshot opening pre-writedown tranche balances before Step 2 loss
    // allocation so period coupon entitlement matches `metrics::pricing::accrued`
    // and standard ABS/CLO indentures (Decision #15 Option A), while coverage
    // tests and principal caps continue to observe post-writedown balances.
    let opening_tranche_balances = state.tranche_balances.clone();

    // ── Step 2: Loss allocation through capital structure ────────────
    //
    // INTEX/Moody's Analytics convention: allocate expected net loss at the
    // point of default, NOT when lagged recoveries arrive. This ensures:
    //   - Tranche balances reflect economic reality before the waterfall runs
    //   - Interest accrues only on non-impaired notional
    //   - OC/IC coverage tests see correct post-loss balances
    //   - No risk of paying interest on subsequently written-down principal
    //
    // Net loss = defaulted principal − realized recovery. Using the actual
    // recovered amount (rather than `default × (1 − mean_recovery)`) makes the
    // write-down reflect per-name recovery dispersion; it reduces to the old
    // formula when every default recovers at the period systematic rate.
    // This is a permanent, irreversible write-down.
    // Why there is no writedown REVERSAL (writeup) mechanism.
    //
    // The writedown is taken NET of the period's realized recovery, and that
    // recovery is determined at default time (the lag affects only when the
    // CASH arrives, not the amount). So there is no later surprise recovery
    // that a writeup would recognize: adding one would double-count the
    // recovery already netted here.
    //
    // A writeup mechanism would be required under the alternative convention
    // where writedowns are taken GROSS at default and recoveries restore
    // notional as they arrive. This engine does not use that convention.
    // Under at-liquidation recognition (RMBS/CMBS servicing convention) the
    // loss is booked when the claim settles after the recovery lag instead:
    // the released claims' defaulted par less the recovery cash they return.
    let period_expected_loss = match state.loss_recognition {
        LossRecognition::AtDefault => pool_flows
            .default
            .checked_sub(pool_flows.recovery)?
            .amount()
            .max(0.0),
        LossRecognition::AtLiquidation => released_par
            .checked_sub(released_recoveries)?
            .amount()
            .max(0.0),
    };
    state.cumulative_realized_loss += period_expected_loss;

    let defaulted_collateral_value = super::losses::defaulted_collateral_value(state, waterfall)?;
    super::losses::allocate_realized_loss(state, instrument, pay_date)?;

    // Pre-reinvestment/pre-reserve trigger evaluation: runs before
    // reinvestment purchases and before excess-spread/reserve/funding-account
    // adjustments so breach outcomes (e.g., `stop_reinvestment`) govern
    // current-period buying. Apply this period's hedge payments and live AFC
    // cap so IC denominators match the waterfall's capped interest claims.
    let trigger_waterfall =
        prepare_trigger_waterfall(waterfall, instrument, &hedge_flows.payments, live_afc_cap);
    let trigger_actions = super::super::triggers::advance(
        state,
        &trigger_waterfall,
        period,
        period_start,
        super::super::triggers::TriggerCashInputs {
            interest: pool_flows
                .interest
                .checked_add(pool_flows.call_premium)?
                .checked_add(reserve_interest.to_waterfall)?
                .checked_add(hedge_flows.receipts)?
                .checked_add(state.undistributed_interest)?,
            principal: pool_principal
                .checked_add(released_recoveries)?
                .checked_add(state.undistributed_principal)?,
            defaulted_collateral_value,
        },
        &opening_tranche_balances,
        context,
    )?;

    // Early amortization (master-trust style): once cumulative losses or the
    // trailing excess spread breach the rule, the revolving period ends and
    // stays closed.
    let trigger_reason = super::losses::early_amortization_trigger_reason(state, instrument)?;
    if trigger_reason.is_some() {
        state.early_amortization_triggered = true;
    }
    let early_amortization = trigger_actions.accelerate || state.early_amortization_triggered;
    if early_amortization && state.early_amortization_date.is_none() {
        state.early_amortization_date = Some(pay_date);
        state.early_amortization_reason = Some(
            trigger_reason
                .unwrap_or("tranche_trigger_acceleration")
                .to_string(),
        );
    }

    // Apply current-period trigger outcomes before buying replacement collateral.
    let is_reinvestment_active = !early_amortization
        && !period.redemption
        && !trigger_actions.stop_reinvestment
        && state
            .pool
            .reinvestment_period
            .as_ref()
            .is_some_and(|period| period.is_active && pay_date <= period.end);

    if let (Some(base), false, true) = (
        card_opening_balances,
        is_reinvestment_active,
        state.card_flow_base.is_none(),
    ) {
        state.card_flow_base = Some(base);
    }

    // Controlled accumulation (master-trust style): after any revolving period
    // and before the bullet date, collected pool principal is held in a funding
    // account (investor balances flat) and released as a bullet at the
    // accumulation end. Suspended while reinvestment recycles principal and on
    // early amortization (which pays down immediately). `principal_diverted`
    // marks controlled accumulation only; reinvestment is deducted separately
    // via `reinvested_cash`.
    let accumulation_spec = instrument
        .waterfall_rules
        .as_ref()
        .and_then(|rules| rules.controlled_accumulation.as_ref());
    let is_accumulating = accumulation_spec.is_some_and(|spec| {
        !early_amortization
            && !is_reinvestment_active
            && pay_date >= spec.start
            && pay_date < spec.bullet_date
    });
    let principal_diverted = is_accumulating;

    let reinvested_cash = if is_reinvestment_active {
        reinvestment_budget(state, pool_principal, pay_date, context)?
    } else {
        Money::from((0_i64, state.currency))
    };

    // ── Step 3: Prepare waterfall inputs ─────────────────────────────
    // Total principal from pool (scheduled + prepayment, net of principal
    // consumed by collateral draws and reserve replenishment).
    let total_principal_from_pool = pool_principal;

    // During controlled accumulation (`principal_diverted`), pool principal is
    // withheld in the funding account; during reinvestment, `reinvested_cash`
    // is subtracted explicitly. Recoveries are CASH and always flow through
    // the waterfall.
    let mut principal_available_for_waterfall = if principal_diverted {
        released_recoveries
    } else {
        total_principal_from_pool
            .checked_sub(reinvested_cash)?
            .checked_add(released_recoveries)?
    };

    let carried_cash = state
        .undistributed_interest
        .checked_add(state.undistributed_principal)?;
    principal_available_for_waterfall =
        principal_available_for_waterfall.checked_add(state.undistributed_principal)?;
    // Interest proceeds: pool interest, call/put premia above par, reserve
    // interest routed to the waterfall, plus interest carried from prior periods.
    let interest_available_for_waterfall = pool_flows
        .interest
        .checked_add(pool_flows.call_premium)?
        .checked_add(reserve_interest.to_waterfall)?
        .checked_add(hedge_flows.receipts)?
        .checked_add(state.undistributed_interest)?;
    let mut cash = WaterfallCash {
        total: interest_available_for_waterfall.checked_add(principal_available_for_waterfall)?,
        interest: interest_available_for_waterfall,
        principal: principal_available_for_waterfall,
    };

    // Excess-spread capture/draw and the reserve release/draw size against
    // what the waterfall owes ahead of the residual this period.
    let debt_interest_due = super::cash::debt_interest_due(
        state,
        &inputs,
        pool_flows.interest,
        &special_serviced_open,
        &opening_tranche_balances,
    )?;
    let spread_net_capture =
        super::cash::apply_excess_spread(state, instrument, &mut cash, debt_interest_due)?;
    let (reserve_target, reserve_net_capture) =
        super::cash::apply_reserve(state, instrument, &mut cash, debt_interest_due)?;
    let funding_net_release = super::cash::apply_funding_account(
        state,
        accumulation_spec,
        AccumulationPhase {
            is_accumulating,
            early_amortization,
        },
        pay_date,
        total_principal_from_pool,
        &mut cash,
    )?;

    // ── Step 4: Execute Waterfall on post-loss balances ──────────────
    let afc_carryover = instrument
        .waterfall_rules
        .as_ref()
        .and_then(|rules| rules.afc.as_ref())
        .is_some_and(|afc| afc.carryover);
    let period_waterfall = super::period_waterfall::resolve_period_waterfall(
        state,
        &inputs,
        &PeriodRuleFlags {
            is_accumulating,
            is_reinvestment_active,
            live_afc_cap,
            reserve_target,
            trigger_actions: &trigger_actions,
        },
        &PeriodRuleFlows {
            scheduled_principal: pool_flows.scheduled_principal,
            prepayment: pool_flows.prepayment,
            released_recoveries,
            hedge_payments: &hedge_flows.payments,
        },
    )?;

    // Canonical asset balances already reflect amortization, defaults, and
    // any par purchased with reinvested cash. Restricted cash is passed once.
    let coverage_test_pool_balance =
        Money::from_model_value(state.pool_state.balances.iter().sum(), state.currency)?;

    // Equity's cash to date for the incentive-fee hurdle: capital at closing
    // against every recorded equity distribution (waterfall payments and
    // reserve interest routed straight to equity).
    let needs_equity_history = period_waterfall.tiers.iter().any(|tier| {
        tier.recipients.iter().any(|recipient| {
            matches!(
                recipient.calculation,
                crate::structured_credit::PaymentCalculation::IncentiveFee { .. }
            )
        })
    });
    let equity_history = if needs_equity_history {
        Some(state.equity_history()?)
    } else {
        None
    };
    let unresolved_npl = state.unresolved_npl();

    let waterfall_context = crate::structured_credit::pricing::waterfall::WaterfallContext {
        available_cash: cash.total,
        interest_collections: cash.interest,
        principal_collections: cash.principal,
        payment_date: pay_date,
        accrual_end: period.accrual_end,
        period_start,
        valuation_date: as_of,
        pool_balance: coverage_test_pool_balance,
        market: context,
        tranche_balances: Some(&state.tranche_balances),
        opening_tranche_balances: Some(&opening_tranche_balances),
        asset_balances: Some(&state.pool_state.balances),
        live_collateral: Some(state.live_collateral(&unresolved_npl)),
        special_serviced: Some(&special_serviced_open),
        deferred_interest: Some(&state.deferred_interest),
        reserve_balance: state.reserve_balance,
        // Funding-account principal is still collateral for the notes.
        restricted_cash: state.principal_funding_account,
        defaulted_collateral_value,
        recovery_proceeds: released_recoveries,
        floating_rate_shift: state.floating_rate_shift,
        equity_history: equity_history.as_ref(),
        prior_breach_states: Some(&state.coverage_test_breach_states),
    };

    let waterfall_result = crate::structured_credit::pricing::waterfall::execute_waterfall(
        &period_waterfall,
        state.tranches,
        &state.pool,
        waterfall_context,
    )?;
    for (test_id, _ratio, passing) in &waterfall_result.coverage_tests {
        state
            .coverage_test_breach_states
            .insert(test_id.clone(), !passing);
    }
    // Carry residual cash forward. Tier payments are rounded to the currency's
    // smallest unit, so the residual can sit a few ulps below zero; snapping
    // sub-cent negatives keeps a period with no other interest (an instrument
    // pool between coupon dates) from failing the waterfall's sign check.
    state.undistributed_interest = snap_de_minimis(waterfall_result.remaining_interest);
    state.undistributed_principal = snap_de_minimis(waterfall_result.remaining_principal);

    // Update reserve balance from waterfall distributions to ReserveAccount recipients.
    let distributions = waterfall_result.distributions()?;
    for (recipient, amount) in &distributions {
        if let RecipientType::ReserveAccount(_) = recipient {
            state.reserve_balance = state.reserve_balance.checked_add(*amount)?;
        }
    }

    // ── Step 5: Record flows and update balances ─────────────────────
    let note_interest_due = super::record::record_tranche_flows(
        state,
        &inputs,
        &waterfall_result,
        &distributions,
        afc_carryover,
        &opening_tranche_balances,
    )?;

    // Asset state is authoritative, including par bought away from par.
    state.pool_outstanding =
        Money::from_model_value(state.pool_state.balances.iter().sum(), state.currency)?;

    // Realized excess spread this period, annualized on the opening pool
    // balance: interest collections plus hedge receipts, less the debt coupons
    // due, the fees paid (including hedge payments to SwapCounterparty), and
    // the net charge-off. Feeds the early-amortization excess-spread test.
    let waterfall_fees: f64 = distributions
        .iter()
        .filter(|(recipient, _)| {
            matches!(
                recipient,
                RecipientType::ServiceProvider(_) | RecipientType::ManagerFee(_)
            )
        })
        .map(|(_, amount)| amount.amount())
        .sum();
    // Special-servicing workout and liquidation fees were taken inside the
    // pool flows, so the collections above are already net of them.
    let fees_paid = waterfall_fees + pool_flows.special_servicing_fees.amount();
    let net_charge_off = pool_flows
        .default
        .checked_sub(pool_flows.recovery)?
        .amount()
        .max(0.0);
    let excess = pool_flows.interest.amount() + hedge_flows.receipts.amount()
        - note_interest_due
        - waterfall_fees
        - net_charge_off;
    let excess_spread = if opening_pool_balance > 0.0 {
        excess / opening_pool_balance * 12.0 / months_per_period.max(1e-9)
    } else {
        0.0
    };
    state
        .excess_spread_history
        .push((months_per_period, excess_spread));

    // Pool cash must equal recipient distributions plus residual cash and net
    // side-account capture. Reserve draws are negative capture; controlled-
    // accumulation releases add cash back to the waterfall.
    // Principal consumed by collateral draws and reserve replenishment never
    // reached the waterfall (positive capture); call premia and reserve
    // interest routed to the waterfall are cash added on top of pool flows
    // (negative capture).
    let side_net_capture =
        spread_net_capture + reserve_net_capture - funding_net_release - carried_cash.amount()
            + reinvested_cash.amount()
            + principal_to_collateral.amount()
            - pool_flows.call_premium.amount()
            - reserve_interest.to_waterfall.amount()
            - hedge_flows.receipts.amount();
    assert_cash_conserved(
        cash.total,
        &pool_flows,
        released_recoveries,
        principal_diverted,
        &waterfall_result,
        side_net_capture,
    )?;

    state.has_simulated_period = true;
    record_period_diagnostics(
        state,
        PeriodDiagnosticsInputs {
            pay_date,
            pool_flows: &pool_flows,
            released_recoveries,
            reinvested_cash,
            fees_paid,
            period_waterfall: &period_waterfall,
            waterfall_result,
        },
    )?;

    Ok(())
}

fn prepare_trigger_waterfall<'a>(
    waterfall: &'a Waterfall,
    instrument: &StructuredCredit,
    hedge_payments: &[(String, Money, crate::structured_credit::types::SwapPriority)],
    live_afc_cap: f64,
) -> std::borrow::Cow<'a, Waterfall> {
    let mut trigger_waterfall = std::borrow::Cow::Borrowed(waterfall);
    if !hedge_payments.is_empty() {
        insert_hedge_payments(trigger_waterfall.to_mut(), hedge_payments);
    }
    if let Some(afc) = instrument
        .waterfall_rules
        .as_ref()
        .and_then(|rules| rules.afc.as_ref())
    {
        crate::structured_credit::pricing::resolve::apply_afc_cap(
            trigger_waterfall.to_mut(),
            afc,
            live_afc_cap,
        );
    }
    trigger_waterfall
}

fn reinvestment_budget(
    state: &mut SimulationState,
    pool_principal: Money,
    pay_date: Date,
    context: &MarketContext,
) -> Result<Money> {
    let recyclable = pool_principal.checked_add(state.undistributed_principal)?;
    // Notes listed as amortizing are paid down before anything is
    // recycled: their whole outstanding balance is owed out of principal
    // proceeds, so only the excess over it can buy collateral.
    let (required_paydown, price) = match state.pool.reinvestment_period.as_ref() {
        Some(period) => {
            let mut required = Money::zero(state.currency);
            for id in &period.amortizing_tranches {
                if let Some(&bal) = state.tranche_balances.get(id.as_str())
                    && bal.amount_decimal() > rust_decimal::Decimal::ZERO
                {
                    required = required.checked_add(bal)?;
                }
            }
            (
                required,
                period.assumptions.as_ref().map_or(100.0, |a| a.price_pct),
            )
        }
        None => (Money::zero(state.currency), 100.0),
    };
    // Exact Decimal cash budget so no rounding drift spends beyond `recyclable`.
    let budget = if required_paydown.amount_decimal() >= recyclable.amount_decimal() {
        Money::zero(state.currency)
    } else {
        recyclable.checked_sub(required_paydown)?
    };
    recycle_reinvestment_principal(state, budget, price / 100.0, pay_date, context)
}

struct PeriodDiagnosticsInputs<'a> {
    pay_date: Date,
    pool_flows: &'a crate::structured_credit::pricing::simulation_engine::pool_flows::PoolFlows,
    released_recoveries: Money,
    reinvested_cash: Money,
    fees_paid: f64,
    period_waterfall: &'a Waterfall,
    waterfall_result: crate::structured_credit::types::WaterfallDistribution,
}

fn record_period_diagnostics(
    state: &mut SimulationState,
    diag: PeriodDiagnosticsInputs<'_>,
) -> Result<()> {
    if state.collect_diagnostics {
        let coverage_tests = build_coverage_test_diagnostics(
            diag.period_waterfall,
            &diag.waterfall_result.coverage_tests,
        )?;
        let non_zero = |m: Money| (m.amount_decimal() > rust_decimal::Decimal::ZERO).then_some(m);
        let record = super::super::diagnostics::PeriodDiagnostics {
            interest_collections: diag.pool_flows.interest,
            principal_collections: diag
                .pool_flows
                .scheduled_principal
                .checked_add(diag.pool_flows.prepayment)?,
            defaults: diag.pool_flows.default,
            recoveries: diag.released_recoveries,
            reinvested_par: diag.reinvested_cash,
            fees_paid: Money::from_model_value(diag.fees_paid, state.currency)?,
            unpaid_advance_residual: non_zero(diag.pool_flows.unpaid_advance_residual),
            npl_gross_proceeds: non_zero(diag.pool_flows.npl_gross_proceeds),
            npl_carry_costs: non_zero(diag.pool_flows.npl_carry_costs),
            npl_net_shortfall: non_zero(diag.pool_flows.npl_net_shortfall),
            excess_spread: state
                .excess_spread_history
                .last()
                .map(|&(_, rate)| rate)
                .unwrap_or(0.0),
            coverage_tests,
            waterfall: diag.waterfall_result,
            non_waterfall_payments: std::mem::take(&mut state.pending_non_waterfall_payments),
            ..super::super::diagnostics::PeriodDiagnostics::from_state(state, diag.pay_date)?
        };
        state.period_diagnostics.push(record);

        state
            .reserve_balance_path
            .push((diag.pay_date, state.reserve_balance));
    } else {
        state.pending_non_waterfall_payments.clear();
    }
    Ok(())
}

/// Apply the scheduled draws due on `pay_date` and, while revolving, the
/// borrowing-base re-advance, to the note balances and the period's cash.
pub(super) fn apply_tranche_draws(
    state: &mut SimulationState,
    instrument: &StructuredCredit,
    period: &SimulationPeriod,
    pay_date: Date,
) -> Result<()> {
    let mut draws: Vec<(String, Money)> = Vec::new();
    while let Some(draw) = instrument.tranche_draws.get(state.next_tranche_draw) {
        if draw.date > pay_date {
            break;
        }
        draws.push((draw.tranche_id.clone(), draw.amount));
        state.next_tranche_draw += 1;
    }
    if let Some(readvance) = instrument.tranche_readvance.as_ref() {
        let revolving = !state.early_amortization_triggered
            && !period.redemption
            && state
                .pool
                .reinvestment_period
                .as_ref()
                .is_some_and(|window| window.is_active && pay_date <= window.end);
        if revolving
            && let Some(rules) = instrument
                .coverage_rules
                .as_ref()
                .and_then(|rules| rules.borrowing_base.as_ref())
        {
            let unresolved_npl = state.unresolved_npl();
            let base = rules
                .evaluate_live(
                    &state.pool,
                    Some(&state.pool_state.balances),
                    Some(state.live_collateral(&unresolved_npl)),
                )?
                .borrowing_base
                .amount();
            let balance = state
                .tranche_balances
                .get(readvance.tranche_id.as_str())
                .map_or(0.0, Money::amount);
            let headroom = readvance.commitment.amount().min(base) - balance;
            if headroom > 0.0 {
                let draw_amount = Money::from_model_value(headroom, state.currency)?;
                if draw_amount.amount() > 0.0 {
                    draws.push((readvance.tranche_id.clone(), draw_amount));
                }
            }
        }
    }
    for (tranche_id, amount) in draws {
        if let Some(balance) = state.tranche_balances.get_mut(&tranche_id) {
            *balance = balance.checked_add(amount)?;
        }
        state.undistributed_principal = state.undistributed_principal.checked_add(amount)?;
        state.tranche_draws.push((tranche_id, pay_date, amount));
    }
    Ok(())
}

/// Build per-period coverage-test diagnostics by matching each evaluated
/// waterfall test result against its specification on `period_waterfall`.
pub(super) fn build_coverage_test_diagnostics(
    period_waterfall: &Waterfall,
    evaluated_tests: &[(String, Option<f64>, bool)],
) -> Result<Vec<super::super::diagnostics::CoverageTestDiagnostic>> {
    let trigger_levels: FxHashMap<&str, f64> = period_waterfall
        .coverage_tests()
        .map(|spec| (spec.id.as_str(), spec.trigger_level))
        .collect();
    evaluated_tests
        .iter()
        .map(|(test_id, ratio, passing)| {
            let trigger_level = trigger_levels
                .get(test_id.as_str())
                .copied()
                .ok_or_else(|| {
                    finstack_quant_core::Error::Internal(format!(
                        "waterfall reported coverage test '{test_id}' that is absent from \
                             period waterfall coverage_tests"
                    ))
                })?;
            let ratio = *ratio;
            Ok(super::super::diagnostics::CoverageTestDiagnostic {
                test_id: test_id.clone(),
                ratio,
                trigger_level,
                cushion: ratio.map(|ratio| ratio - trigger_level),
                passing: *passing,
            })
        })
        .collect()
}
