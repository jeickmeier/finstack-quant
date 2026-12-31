use super::diagnostics::{
    NonWaterfallPayment, PeriodDiagnostics, SimulationDiagnostics, WaterfallObservations,
    first_coverage_breaches, tranche_credit_enhancement,
};
use super::recovery::RecoveryQueue;
use crate::structured_credit::assumptions::embedded_registry;
use crate::structured_credit::types::{
    AssetPool, EquityHistory, IncentiveFeeSpec, LiveCollateral, LossRecognition, PoolState,
    RecipientType, TrancheCashflows, TrancheSeniority, TrancheStructure,
};
use finstack_quant_core::FxHashMap;
use finstack_quant_core::Result;
use finstack_quant_core::cashflow::{CFKind, CashFlowParams};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::dates::DateExt;
use finstack_quant_core::money::Money;

use crate::structured_credit::types::pool::weighted_avg_rating_factor;
/// De minimis threshold for write-down recording (avoids noise from fp rounding).
pub(super) const WRITEDOWN_DE_MINIMIS: f64 = 0.01;

/// Cleanup-call premium; currently zero because the deal has no premium term.
/// Internal state for period-by-period simulation.
pub(super) struct SimulationState<'a> {
    /// Optional diagnostic sink, isolated from all economic state.
    pub(super) observations: Option<&'a mut WaterfallObservations>,
    /// AssetPool state (SoA layout)
    pub(super) pool_state: PoolState,
    /// Total pool outstanding (sum of balances)
    pub(super) pool_outstanding: Money,
    pub(super) recovery_queue: RecoveryQueue,
    pub(super) tranche_balances: FxHashMap<String, Money>,
    /// Deferred (PIK) interest per tranche, carried forward to next period.
    pub(super) deferred_interest: FxHashMap<String, Money>,
    pub(super) results: FxHashMap<String, TrancheCashflows>,
    pub(super) prev_date: Option<Date>,
    pub(super) currency: Currency,
    pub(super) recovery_lag_months: u32,
    /// Asset pool; owned once a reinvestment purchase has added a synthetic row.
    pub(super) pool: std::borrow::Cow<'a, AssetPool>,
    pub(super) tranches: &'a TrancheStructure,
    pub(super) closing_date: Date,
    pub(super) pool_balance_cleanup_threshold: f64,
    pub(super) tranche_recipient_keys: Vec<RecipientType>,
    /// Independently evolving OC/IC breach states for this simulation path.
    pub(super) tranche_triggers: Vec<super::triggers::TrancheTriggerState>,
    /// Projected hedge-swap flows for this run, bucketed per period by
    /// `hedges::period_hedge_flows`.
    pub(super) hedge_schedules: Vec<super::hedges::HedgeSchedule>,
    /// Annualized excess spread realized in each simulated period, oldest
    /// first; the early-amortization excess-spread test reads the last three.
    pub(super) excess_spread_history: Vec<f64>,
    /// Per-period deal accounting for [`SimulationDiagnostics::periods`].
    pub(super) period_diagnostics: Vec<PeriodDiagnostics>,
    /// Whether to assemble full per-period diagnostics and opening accruals.
    /// Uncaptured Monte Carlo paths retain only classified repayment rows.
    pub(super) collect_diagnostics: bool,
    /// Tracks whether at least one payment period has completed.
    pub(super) has_simulated_period: bool,
    /// Payments to tranches outside the waterfall not yet attached to a period
    /// record (see [`PeriodDiagnostics::non_waterfall_payments`]).
    pub(super) pending_non_waterfall_payments: Vec<NonWaterfallPayment>,
    /// Whether an early-amortization event has occurred; once set the
    /// revolving period stays closed.
    pub(super) early_amortization_triggered: bool,
    /// Card master trust: the per-asset investor flow base fixed at the end
    /// of the revolving period (`CardPortfolioSpec::investor_flow_base`);
    /// `None` while revolving or without a card model.
    pub(super) card_flow_base: Option<Vec<f64>>,
    /// Manager incentive fee applied to the terminal sweeps and the call
    /// residual reaching equity (the waterfall carries its own recipients).
    pub(super) incentive_fee: Option<IncentiveFeeSpec>,
    /// When collateral losses are booked into `cumulative_realized_loss`.
    pub(super) loss_recognition: LossRecognition,
    /// Whether the reserve balance retires note principal at legal final
    /// (`ReserveAccountSpec::covers_principal_at_final`); `false` releases
    /// it to the residual holder.
    pub(super) reserve_covers_principal_at_final: bool,
    /// Net-WAC carryover outstanding per capped tranche: interest the
    /// available-funds cap withheld and not yet repaid from excess.
    pub(super) carryover_balance: FxHashMap<String, Money>,
    /// Payment date of the early-amortization (or acceleration) event, once
    /// one has fired.
    pub(super) early_amortization_date: Option<Date>,
    /// Index of the next scheduled `tranche_draws` entry not yet applied.
    pub(super) next_tranche_draw: usize,
    /// Every lender draw applied, as `(tranche id, payment date, amount)`.
    pub(super) tranche_draws: Vec<(String, Date, Money)>,
    /// Cumulative net loss realized in this scenario
    /// (`default_amount * (1 - recovery_rate)`), accumulated period by period.
    ///
    /// "Realized" here means realized *within the simulated path*: it uses the
    /// expected recovery at the point of default rather than lagged cash
    /// recoveries (the INTEX/Moody's Analytics convention — loss allocation
    /// reflects economic loss at default, not the cash-timing of recovery
    /// receipts). It is a running realized loss, not a forward-looking expected
    /// loss; trap/early-amortization/step-down triggers key off it as a fraction
    /// of the original pool.
    pub(super) cumulative_realized_loss: f64,
    /// Loss already reflected in the supplied current note balances; not allocated again.
    pub(super) initial_realized_loss: f64,
    /// Cumulative net loss that exceeds the structure's total absorbable
    /// notional (every tranche fully written down). Surfaced rather than
    /// silently dropped by the loss-allocation `min(...)` cap, so the
    /// per-period cash-conservation check can account for it.
    pub(super) cumulative_loss_unallocated: f64,
    /// Original (cut-off) pool balance, the base of every "fraction of the
    /// original pool" quantity: cumulative-loss triggers, the clean-up call
    /// factor and the cumulative-loss/timing default curves. See
    /// `AssetPool::original_balance_or_reconstructed`.
    pub(super) original_pool_balance: Money,
    /// Performing pool balance at simulation start (excluding pre-defaulted assets).
    /// Used as denominator for loss allocation percentage.
    pub(super) performing_pool_balance: Money,
    /// Pre-computed tranche indices sorted by loss allocation order:
    /// equity (first loss) → subordinated → mezzanine → senior.
    /// Computed once, reused every period.
    pub(super) loss_alloc_order: Vec<usize>,
    /// Balance-weighted average collateral age (WALA) in months at closing,
    /// derived from each asset's `acquisition_date`. PSA/SDA seasoning ramps
    /// are keyed off LOAN age, not deal age, so seasoned collateral must
    /// start partway up the ramp. Assets without an `acquisition_date`
    /// contribute zero age (collateral assumed new at closing).
    pub(super) closing_seasoning_months: u32,
    /// Pool age in whole model months at the end of the last simulated period.
    pub(super) seasoning_months: u32,
    /// Current reserve account balance.
    pub(super) reserve_balance: Money,
    /// Current excess-spread (spread-account) balance. Carries period to period:
    /// funded from captured residual interest and drawn to cover debt interest
    /// shortfalls. See `ExcessSpreadSpec`.
    pub(super) spread_account: Money,
    /// Current controlled-accumulation principal funding account balance. During
    /// the accumulation period, collected pool principal is held here (investor
    /// balances flat) and released as a bullet at the accumulation end. See
    /// `ControlledAccumulationSpec`.
    pub(super) principal_funding_account: Money,
    /// Interest retained by the waterfall, available to later interest tiers.
    pub(super) undistributed_interest: Money,
    /// Principal retained by the waterfall, available for later capital payments.
    pub(super) undistributed_principal: Money,
    /// Valuation date separating published index fixings from projected ones.
    pub(super) valuation_date: Date,
    /// Additive shift applied to FLOATING rate projections this period,
    /// so OAS-simulated coupons follow the same rate path as the discounting.
    /// Zero for every non-OAS run, making this exact identity there.
    pub(super) floating_rate_shift: f64,
    /// Cumulative collateral draws funded from the reserve account.
    pub(super) draws_from_reserve: Money,
    /// Cumulative collateral draws funded from principal collections.
    pub(super) draws_from_principal: Money,
    /// Cumulative collateral draws that could not be funded.
    pub(super) cumulative_unfunded_draws: Money,
    /// Cumulative revolver repayments diverted to replenish the reserve.
    pub(super) reserve_replenished: Money,
    /// End-of-period reserve balances.
    pub(super) reserve_balance_path: Vec<(Date, Money)>,
    /// Reserve interest earned per period, before routing.
    pub(super) reserve_interest_paid: Vec<(Date, Money)>,
}

/// Deal-health metrics for this period's step-down trigger evaluation.
///
/// Computes, on current balances: cumulative loss (fraction of the *original*
/// pool), the overcollateralization ratio (pool ÷ rated non-equity notes), and
/// senior credit enhancement ([`tranche_credit_enhancement`] of the lowest
/// payment-priority tranche). See [`StepDownTrigger`].
///
/// [`StepDownTrigger`]: crate::structured_credit::StepDownTrigger
pub(super) fn step_down_metrics(
    state: &SimulationState,
) -> crate::structured_credit::pricing::resolve::StepDownMetrics {
    // Include the controlled-accumulation funding account. That principal
    // has left the asset balances but is still collateral for the notes, so
    // omitting it depresses both the OC ratio and credit enhancement during
    // accumulation and can trip a step-down trigger that has not truly fired.
    // Same reasoning as the coverage-test numerator in `simulate_period`.
    let pool = state.pool_outstanding.amount() + state.principal_funding_account.amount();
    let delinquent: f64 = state
        .pool_state
        .delinquent
        .iter()
        .map(|buckets| super::delinquency::delinquent_balance(buckets))
        .sum();
    let delinquency_rate = if state.pool_outstanding.amount() > 0.0 {
        delinquent / state.pool_outstanding.amount()
    } else {
        0.0
    };
    let cumulative_loss_fraction = if state.original_pool_balance.amount() > 0.0 {
        state.cumulative_realized_loss / state.original_pool_balance.amount()
    } else {
        0.0
    };
    let rated_note_balance: f64 = state
        .tranches
        .tranches
        .iter()
        .filter(|t| t.seniority != TrancheSeniority::Equity)
        .map(|t| {
            state
                .tranche_balances
                .get(t.id.as_str())
                .map_or(0.0, |m| m.amount())
        })
        .sum();
    crate::structured_credit::pricing::resolve::StepDownMetrics {
        delinquency_rate,
        cumulative_loss_fraction,
        oc_ratio: if rated_note_balance > 0.0 {
            pool / rated_note_balance
        } else {
            f64::INFINITY
        },
        credit_enhancement: state
            .tranches
            .tranches
            .iter()
            .min_by_key(|t| t.payment_priority)
            .map_or(0.0, |senior| tranche_credit_enhancement(state, senior)),
    }
}

/// Loop-invariant pieces of the initial [`SimulationState`], computed once
/// per pricing run.
///
/// The stochastic engine constructs an identical initial state for every
/// scenario path; only the mutable simulation fields differ (they start from
/// the same values and diverge through the waterfall). Freezing the registry
/// lookup, balance scans, WALA loop, and loss-order sort into a template and
/// cloning the per-path copies is bit-identical — map insertion order is
/// preserved exactly, so FxHashMap bucket layout and every `.values()`
/// iteration order downstream stay unchanged.
pub(crate) struct StateTemplate {
    results: FxHashMap<String, TrancheCashflows>,
    tranche_balances: FxHashMap<String, Money>,
    deferred_interest: FxHashMap<String, Money>,
    tranche_recipient_keys: Vec<RecipientType>,
    pool_state: PoolState,
    loss_alloc_order: Vec<usize>,
    closing_seasoning_months: u32,
    currency: Currency,
    original_pool_balance: Money,
    pub(crate) performing_pool_balance: Money,
    pool_balance_cleanup_threshold: f64,
    initial_recovery_queue: RecoveryQueue,
    initial_realized_loss: f64,
}

impl StateTemplate {
    pub(crate) fn new(
        pool: &AssetPool,
        tranches: &TrancheStructure,
        closing_date: Date,
        recovery_lag_months: u32,
    ) -> Result<Self> {
        let currency = pool.get_currency();
        let pool_balance_cleanup_threshold = embedded_registry()?.pool_balance_cleanup_threshold();

        let results: FxHashMap<String, TrancheCashflows> = tranches
            .tranches
            .iter()
            .map(|t| {
                (
                    t.id.to_string(),
                    TrancheCashflows {
                        tranche_id: t.id.to_string(),
                        cashflows: Vec::new(),
                        detailed_flows: Vec::new(),
                        accrual_periods: Vec::new(),
                        interest_flows: Vec::new(),
                        principal_flows: Vec::new(),
                        pik_flows: Vec::new(),
                        deferred_flows: Vec::new(),
                        writedown_flows: Vec::new(),
                        final_balance: t.current_balance,
                        total_interest: Money::from((0_i64, currency)),
                        total_principal: Money::from((0_i64, currency)),
                        total_pik: Money::from((0_i64, currency)),
                        total_deferred: Money::from((0_i64, currency)),
                        total_writedown: Money::from((0_i64, currency)),
                    },
                )
            })
            .collect();

        let tranche_balances: FxHashMap<String, Money> = tranches
            .tranches
            .iter()
            .map(|t| (t.id.to_string(), t.current_balance))
            .collect();

        // Map each tranche to its waterfall distribution key.
        // Equity tranches receive residual via RecipientType::Equity in the
        // standard waterfall, so their key must match that variant.
        let tranche_recipient_keys: Vec<RecipientType> = tranches
            .tranches
            .iter()
            .map(|t| {
                if t.seniority == TrancheSeniority::Equity {
                    RecipientType::Equity
                } else {
                    RecipientType::Tranche(t.id.to_string())
                }
            })
            .collect();

        let pool_state = PoolState::from_pool(pool);

        let deferred_interest: FxHashMap<String, Money> = tranches
            .tranches
            .iter()
            .map(|t| (t.id.to_string(), t.deferred_interest))
            .collect();

        let total_pool_balance = pool.total_balance()?;
        // The original (cut-off) balance every "fraction of the original pool"
        // quantity is stated against; equals the current balance for a
        // new-issue pool, the tallies' reconstruction for a seasoned one.
        let original_pool_balance = pool.original_balance_or_reconstructed()?;

        // Performing balance excludes pre-defaulted assets. Used as denominator
        // for loss allocation — pre-defaulted assets are already priced into the
        // deal structure and should not trigger additional write-downs.
        let performing_pool_balance = pool.performing_balance()?;

        // Junior-first loss order by `payment_priority` (total order from
        // `assign_priorities`), not the four-level seniority enum.
        let mut loss_alloc_order: Vec<usize> = (0..tranches.tranches.len()).collect();
        loss_alloc_order.sort_by(|&a, &b| {
            tranches.tranches[b]
                .payment_priority
                .cmp(&tranches.tranches[a].payment_priority)
        });

        let closing_seasoning_months = pool.seasoning_months(closing_date, closing_date)?;

        let mut initial_recovery_queue = RecoveryQueue::new();
        let mut pending_recovery_total = 0.0;
        for asset in &pool.assets {
            if let (true, Some(date), Some(amount)) =
                (asset.defaulted, asset.default_date, asset.recovery_amount)
            {
                initial_recovery_queue.add_recovery(
                    date.add_months(super::period_helpers::months_i32(
                        recovery_lag_months,
                        "recovery lag months",
                    )?)?,
                    amount,
                    asset.balance,
                );
            }
            if asset.defaulted
                && let Some(amount) = asset.recovery_amount
            {
                pending_recovery_total += amount.amount();
            }
        }
        let initial_realized_loss = (pool
            .cumulative_defaults
            .amount()
            .max(total_pool_balance.amount() - performing_pool_balance.amount())
            - pool.cumulative_recoveries.amount()
            - pending_recovery_total)
            .max(0.0);

        Ok(Self {
            results,
            tranche_balances,
            deferred_interest,
            tranche_recipient_keys,
            pool_state,
            loss_alloc_order,
            closing_seasoning_months,
            currency,
            original_pool_balance,
            performing_pool_balance,
            pool_balance_cleanup_threshold,
            initial_recovery_queue,
            initial_realized_loss,
        })
    }
}

impl<'a> SimulationState<'a> {
    /// Build a fresh per-path state from the shared [`StateTemplate`].
    ///
    /// Clones the template's maps and vectors in declaration order so every
    /// path's FxHashMaps have identical key sets and insertion sequences,
    /// keeping downstream `.values()` iteration order path-independent.
    pub(super) fn from_template(
        template: &StateTemplate,
        pool: &'a AssetPool,
        tranches: &'a TrancheStructure,
        closing_date: Date,
        state_date: Date,
        recovery_lag_months: u32,
    ) -> Self {
        let recovery_queue = template.initial_recovery_queue.clone();
        let initial_realized_loss = template.initial_realized_loss;
        Self {
            observations: None,
            pool_state: template.pool_state.clone(),
            pool_outstanding: template.performing_pool_balance,
            recovery_queue,
            tranche_balances: template.tranche_balances.clone(),
            deferred_interest: template.deferred_interest.clone(),
            results: template.results.clone(),
            prev_date: Some(state_date),
            currency: template.currency,
            recovery_lag_months,
            pool: std::borrow::Cow::Borrowed(pool),
            tranches,
            closing_date,
            pool_balance_cleanup_threshold: template.pool_balance_cleanup_threshold,
            tranche_recipient_keys: template.tranche_recipient_keys.clone(),
            tranche_triggers: super::triggers::initial_states(tranches),
            hedge_schedules: Vec::new(),
            excess_spread_history: Vec::new(),
            period_diagnostics: Vec::new(),
            collect_diagnostics: true,
            has_simulated_period: false,
            pending_non_waterfall_payments: Vec::new(),
            early_amortization_triggered: false,
            card_flow_base: None,
            incentive_fee: None,
            loss_recognition: LossRecognition::AtDefault,
            reserve_covers_principal_at_final: true,
            carryover_balance: FxHashMap::default(),
            early_amortization_date: None,
            next_tranche_draw: 0,
            tranche_draws: Vec::new(),
            cumulative_realized_loss: initial_realized_loss,
            initial_realized_loss,
            cumulative_loss_unallocated: 0.0,
            original_pool_balance: template.original_pool_balance,
            performing_pool_balance: template.performing_pool_balance,
            loss_alloc_order: template.loss_alloc_order.clone(),
            closing_seasoning_months: template.closing_seasoning_months,
            seasoning_months: template.closing_seasoning_months,
            reserve_balance: pool.reserve_account,
            spread_account: pool.excess_spread_account,
            principal_funding_account: Money::from((0_i64, template.currency)),
            undistributed_interest: Money::from((0_i64, template.currency)),
            undistributed_principal: pool.collection_account,
            valuation_date: state_date,
            floating_rate_shift: 0.0,
            draws_from_reserve: Money::from((0_i64, template.currency)),
            draws_from_principal: Money::from((0_i64, template.currency)),
            cumulative_unfunded_draws: Money::from((0_i64, template.currency)),
            reserve_replenished: Money::from((0_i64, template.currency)),
            reserve_balance_path: Vec::new(),
            reserve_interest_paid: Vec::new(),
        }
    }

    /// Test-only convenience: builds a [`StateTemplate`] and instantiates a
    /// state from it in one call.
    ///
    /// Production paths go through [`SimulationState::from_template`] so the
    /// initial-state computation exists in exactly one place.
    #[cfg(test)]
    pub(super) fn new(
        pool: &'a AssetPool,
        tranches: &'a TrancheStructure,
        closing_date: Date,
        state_date: Date,
        recovery_lag_months: u32,
    ) -> Result<Self> {
        let template = StateTemplate::new(pool, tranches, closing_date, recovery_lag_months)?;
        Ok(Self::from_template(
            &template,
            pool,
            tranches,
            closing_date,
            state_date,
            recovery_lag_months,
        ))
    }

    /// Called immediately after posting a payment to its tranche. Link
    /// the payment to its original row without creating an extra cashflow.
    pub(super) fn record_non_waterfall(&mut self, payment: NonWaterfallPayment) {
        if let Some(sources) = self.observations.as_mut().and_then(|o| o.sources.as_mut())
            && let Some(row) = self
                .results
                .get(&payment.tranche_id)
                .and_then(|t| t.cashflows.len().checked_sub(1))
        {
            sources
                .entry(payment.tranche_id.clone())
                .or_default()
                .insert(row, payment.source);
        }
        self.pending_non_waterfall_payments.push(payment);
    }

    pub(super) fn is_pool_exhausted(&self) -> bool {
        self.pool_outstanding.amount() <= self.pool_balance_cleanup_threshold
    }

    /// Finalize tranche results and return them with the deal-level accounting;
    /// errors when an emitted row is invalid.
    pub(super) fn finalize_with_diagnostics(
        mut self,
    ) -> Result<(FxHashMap<String, TrancheCashflows>, SimulationDiagnostics)> {
        let periods = std::mem::take(&mut self.period_diagnostics);
        let diagnostics = SimulationDiagnostics {
            first_breaches: first_coverage_breaches(&periods, &self.tranche_triggers),
            periods,
            reserve_balance_path: std::mem::take(&mut self.reserve_balance_path),
            reserve_interest_paid: std::mem::take(&mut self.reserve_interest_paid),
            draws_from_reserve: self.draws_from_reserve,
            draws_from_principal: self.draws_from_principal,
            unfunded_draws: self.cumulative_unfunded_draws,
            reserve_replenished: self.reserve_replenished,
            early_amortization_date: self.early_amortization_date,
            tranche_draws: std::mem::take(&mut self.tranche_draws),
        };
        for (tranche_id, res) in self.results.iter_mut() {
            let mut final_balance = self
                .tranche_balances
                .get(tranche_id)
                .copied()
                .unwrap_or(Money::from((0_i64, self.currency)));
            if final_balance.amount() < 0.0 && final_balance.amount().abs() <= WRITEDOWN_DE_MINIMIS
            {
                final_balance = Money::from((0_i64, self.currency));
            }
            res.final_balance = final_balance;

            // Every path needs the same classified par effects for WAL.
            // Only diagnostics also need coupon rows and the full event ledger.
            let initial_par = self
                .tranches
                .tranches
                .iter()
                .find(|t| t.id.as_str() == tranche_id)
                .map_or(rust_decimal::Decimal::ZERO, |t| {
                    t.current_balance.amount_decimal()
                });
            let mut staged: Vec<(Date, u8, Money)> = Vec::new();
            if self.collect_diagnostics {
                for &(date, amount) in &res.interest_flows {
                    if amount.amount_decimal() > rust_decimal::Decimal::ZERO {
                        staged.push((date, 0, amount));
                    }
                }
            }
            for (draw_tranche_id, date, amount) in &diagnostics.tranche_draws {
                if draw_tranche_id == tranche_id
                    && amount.amount_decimal() > rust_decimal::Decimal::ZERO
                {
                    staged.push((*date, 1, *amount));
                }
            }
            for &(date, amount) in &res.pik_flows {
                if amount.amount_decimal() > rust_decimal::Decimal::ZERO {
                    staged.push((date, 2, amount));
                }
            }
            for &(date, amount) in &res.principal_flows {
                if amount.amount_decimal() > rust_decimal::Decimal::ZERO {
                    staged.push((date, 3, amount));
                }
            }
            for &(date, amount) in &res.writedown_flows {
                if amount.amount_decimal() > rust_decimal::Decimal::ZERO {
                    staged.push((date, 4, amount));
                }
            }
            staged.sort_by_key(|&(date, rank, _)| (date, rank));

            let mut remaining_par = initial_par;
            for (date, rank, amount) in staged {
                let row = match rank {
                    0 => {
                        CashFlowParams::new(date, None, amount, CFKind::Fixed, 0.0, None).build()?
                    }
                    1 => {
                        remaining_par = remaining_par
                            .checked_add(amount.amount_decimal())
                            .ok_or_else(|| {
                                finstack_quant_core::Error::Validation(
                                    "tranche par overflow during draw capitalization".to_string(),
                                )
                            })?;
                        CashFlowParams::new(
                            date,
                            None,
                            amount.checked_neg(),
                            CFKind::Notional,
                            0.0,
                            None,
                        )
                        // The par change equals the drawn funding (record CORE-CONVENTIONS-015 #4).
                        .with_principal(amount, date)
                        .build()?
                    }
                    2 => {
                        remaining_par = remaining_par
                            .checked_add(amount.amount_decimal())
                            .ok_or_else(|| {
                                finstack_quant_core::Error::Validation(
                                    "tranche par overflow during PIK capitalization".to_string(),
                                )
                            })?;
                        CashFlowParams::new(
                            date,
                            None,
                            Money::zero(amount.currency()),
                            CFKind::Pik,
                            0.0,
                            None,
                        )
                        .with_principal(amount, date)
                        .build()?
                    }
                    3 => {
                        let par_retired = amount
                            .amount_decimal()
                            .min(remaining_par)
                            .max(rust_decimal::Decimal::ZERO);
                        remaining_par -= par_retired;
                        // Actual cash includes equity residual and reserve sweeps above par;
                        // explicit par reduction is bounded by remaining tranche par.
                        CashFlowParams::new(date, None, amount, CFKind::Amortization, 0.0, None)
                            .with_principal(
                                Money::from_decimal(-par_retired, amount.currency()),
                                date,
                            )
                            .build()?
                    }
                    _ => {
                        let par_written_down = amount
                            .amount_decimal()
                            .min(remaining_par)
                            .max(rust_decimal::Decimal::ZERO);
                        remaining_par -= par_written_down;
                        CashFlowParams::new(
                            date,
                            None,
                            Money::zero(amount.currency()),
                            CFKind::DefaultedNotional,
                            0.0,
                            None,
                        )
                        // A noncash write-down: zero cash and an explicit balance decrease on its event
                        // date (record CORE-CONVENTIONS-015 #4, #6).
                        .with_principal(
                            Money::from_decimal(-par_written_down, amount.currency()),
                            date,
                        )
                        .build()?
                    }
                };
                if self.collect_diagnostics || rank == 3 {
                    res.detailed_flows.push(row);
                }
            }
        }

        Ok((self.results, diagnostics))
    }
}

/// Balance-weighted composition of the performing pool: fixed-rate coupon,
/// floating spread (bp) and selected rating factor. Empty populations and
/// incomplete rating-factor coverage leave the respective measure unavailable.
pub(super) fn pool_composition(
    state: &SimulationState,
) -> Result<(Option<f64>, Option<f64>, Option<f64>)> {
    let mut fixed_balance = 0.0_f64;
    let mut coupon = 0.0_f64;
    let mut floating_balance = 0.0_f64;
    let mut spread = 0.0_f64;
    for (i, balance) in state.pool_state.balances.iter().enumerate() {
        if *balance <= 0.0 || state.pool_state.defaulted[i] {
            continue;
        }
        match (
            state.pool_state.curve_indices[i],
            state.pool_state.spread_bp[i],
        ) {
            (Some(_), Some(spread_bp)) => {
                floating_balance += balance;
                spread += balance * spread_bp;
            }
            _ => {
                fixed_balance += balance;
                coupon += balance * state.pool_state.rates[i];
            }
        }
    }
    let weighted = |sum: f64, total: f64| (total > 0.0).then(|| sum / total);
    Ok((
        weighted(coupon, fixed_balance),
        weighted(spread, floating_balance),
        weighted_avg_rating_factor(
            state.pool.rating_factor_table.as_ref(),
            state
                .pool_state
                .balances
                .iter()
                .zip(&state.pool_state.defaulted)
                .zip(&state.pool.assets)
                .filter(|((_, defaulted), _)| !**defaulted)
                .map(|((balance, _), asset)| (*balance, asset.rating)),
        )?,
    ))
}

impl SimulationState<'_> {
    /// Equity's cash to date for the incentive-fee hurdle: capital at closing
    /// against every recorded equity distribution (waterfall payments, reserve
    /// interest routed straight to equity and terminal sweeps).
    pub(super) fn equity_history(&self) -> Result<EquityHistory> {
        let mut invested = Money::from((0_i64, self.currency));
        let mut distributions: Vec<(Date, Money)> = Vec::new();
        for tranche in self
            .tranches
            .tranches
            .iter()
            .filter(|tranche| tranche.seniority == TrancheSeniority::Equity)
        {
            invested = invested.checked_add(tranche.original_balance)?;
            if let Some(result) = self.results.get(tranche.id.as_str()) {
                distributions.extend(
                    result
                        .interest_flows
                        .iter()
                        .chain(result.principal_flows.iter())
                        .copied(),
                );
            }
        }
        distributions.sort_by_key(|(date, _)| *date);
        Ok(EquityHistory {
            invested_on: self.closing_date,
            invested,
            distributions,
        })
    }
}

impl SimulationState<'_> {
    /// `true` per asset while its NPL timeline has not resolved.
    /// Servicer advances outstanding across the pool.
    pub(super) fn servicer_advances_outstanding(&self) -> f64 {
        self.pool_state.advances.iter().sum()
    }

    pub(super) fn unresolved_npl(&self) -> Vec<bool> {
        self.pool_state
            .liquidation
            .iter()
            .map(|spec| spec.is_some())
            .collect()
    }

    /// Live delinquency buckets and NPL flags for the eligibility rules.
    pub(super) fn live_collateral<'a>(&'a self, unresolved_npl: &'a [bool]) -> LiveCollateral<'a> {
        LiveCollateral {
            delinquent: &self.pool_state.delinquent,
            unresolved_npl,
        }
    }
}
