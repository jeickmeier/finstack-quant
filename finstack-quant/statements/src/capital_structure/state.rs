//! Mutable runtime state for waterfall evaluation.
//!
//! [`CapitalStructureState`] tracks opening/closing balances, coupon elections, and
//! dated unpaid or advance claims across periods. It is mutated by the waterfall engine during
//! sequential evaluation and is therefore the runtime counterpart to the
//! static [`WaterfallSpec`](super::WaterfallSpec).

use crate::capital_structure::principal::{
    PeriodPrincipalFlows, PrincipalAllocation, PrincipalClaim,
};
use crate::capital_structure::{CashflowBreakdown, LoanPricingChange, LoanPricingSource};
use crate::error::Result;
use finstack_quant_cashflows::builder::CashFlowSchedule;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, Period};
use finstack_quant_core::decimal::decimal_to_f64_nearest;
use finstack_quant_core::money::Money;
use finstack_quant_valuations::instruments::fixed_income::loan_terms::{
    CouponElection, FeeStep, MarginStep, PrincipalPosting, ProceedsSource,
};
use indexmap::{IndexMap, IndexSet};
use rust_decimal::Decimal;

/// A debt or hedge instrument as the capital-structure runtime holds it.
pub(crate) type Debt = std::sync::Arc<dyn finstack_quant_valuations::instruments::Instrument>;

/// Period-level enforcement flags derived from uncured covenant breaches.
#[derive(Debug, Clone, Default)]
pub(crate) struct ActiveCovenantFlags {
    /// Block equity distributions while an uncured breach with `BlockDistributions` is active.
    pub(crate) block_distributions: bool,
    /// Minimum ECF sweep fraction enforced by active `CashSweep` breach consequences.
    pub(crate) covenant_sweep_floor: f64,
    /// Active covenant cash-trap fractions keyed by optional target reserve id.
    pub(crate) trapped_reserves: IndexMap<Option<String>, f64>,
    /// Whether an uncured breach with the `Default` consequence is enforced.
    pub(crate) default: bool,
}

/// Capital structure state tracking for dynamic evaluation.
///
/// Maintains balances, coupon elections, and dated unpaid or advance claims across periods.
///
/// This state is mutated by the waterfall engine during sequential evaluation
/// and is therefore the runtime counterpart to the static [`WaterfallSpec`](super::WaterfallSpec).
#[derive(Clone, Default)]
pub(crate) struct CapitalStructureState {
    /// Opening balances by instrument ID at the start of the current period
    pub(crate) opening_balances: IndexMap<String, Money>,

    /// Closing balances by instrument ID at the end of the current period
    pub(crate) closing_balances: IndexMap<String, Money>,

    /// Dated coupon elections the PIK toggle has made per loan, in effective
    /// order. The owner recompiles the schedule from its terms and this
    /// ledger; an election's duration is counted from these dates, so a
    /// period evaluated again changes nothing.
    pub(crate) coupon_elections: IndexMap<String, Vec<CouponElection>>,

    /// Dated sweep obligations not yet paid in full, oldest first: the due
    /// date of each and what remains of it. An obligation whose due date has
    /// passed is arrears.
    pub(crate) sweep_obligations: Vec<(finstack_quant_core::dates::Date, Money)>,

    /// Dated event-driven proceeds sweep obligations queued under a
    /// reinvestment window, keyed by [`ProceedsSource`], oldest first.
    pub(crate) proceeds_obligations: IndexMap<ProceedsSource, Vec<(Date, Money)>>,

    /// Unpaid interest/fee shortfall per instrument from the prior period's
    /// available-cash cap. Carried forward as a claim in the next period's
    /// interest category and re-recorded if it remains unpaid.
    pub(crate) interest_shortfall: IndexMap<String, Money>,

    /// Unpaid scheduled-principal claims from prior available-cash caps.
    /// Original payment and economic principal dates survive each carry so
    /// early and delayed settlements affect outstanding exactly once.
    pub(crate) principal_shortfall: IndexMap<String, Vec<PrincipalClaim>>,

    /// Principal cash already paid whose economic reduction occurs in a
    /// future period. These lots reserve repayment capacity until that date;
    /// otherwise an intermediate reporting period could repay the same debt twice.
    pub(crate) principal_advance_payments: IndexMap<String, Vec<PrincipalClaim>>,

    /// Unpaid fee shortfall per instrument from the prior period's
    /// available-cash cap. Carried forward as a claim in the next period's
    /// *fee* category (kept separate from `interest_shortfall` so fee arrears
    /// are not demoted into the interest rung) and re-recorded if unpaid.
    pub(crate) fee_shortfall: IndexMap<String, Money>,

    /// Schedule per instrument as it stands: the contractual schedule, then
    /// the owner's recompilation after each principal change the waterfall
    /// posts.
    pub(crate) residual_schedules: IndexMap<String, CashFlowSchedule>,

    /// Every principal change the waterfall has posted to an instrument
    /// (prepayments and sweeps), each effective the day after its period
    /// close. The owner recompiles the schedule from its terms and this ledger.
    pub(crate) postings: IndexMap<String, Vec<PrincipalPosting>>,

    /// Unamortized discount and upfront fees per term loan and revolver.
    pub(crate) oid: IndexMap<String, crate::capital_structure::oid::OidLedger>,

    /// Dated current-period claims, supplied by market-aware evaluation or
    /// explicitly by callers allocating schedules with separate cash dates.
    pub(crate) period_principal_flows: IndexMap<String, PeriodPrincipalFlows>,

    /// Live reserve account balances carried across periods (keyed by `ReserveSpec::id`).
    pub(crate) reserve_balances: IndexMap<String, Money>,

    /// Dynamic margin steps applied per instrument (pricing grids, default
    /// interest and covenant step-ups).
    pub(crate) margin_steps: IndexMap<String, Vec<MarginStep>>,

    /// Dynamic commitment-fee steps applied per revolver by pricing grids.
    pub(crate) fee_steps: IndexMap<String, Vec<FeeStep>>,

    /// Margin and commitment fee each source last set on an instrument, in
    /// basis points over its own terms. The steps above hold the differences.
    pub(crate) pricing_levels: IndexMap<(String, LoanPricingSource), (Decimal, Decimal)>,

    /// Active dynamic draw-stop date per instrument.
    pub(crate) draw_stops: IndexMap<String, Date>,

    /// Sticky accelerated maturity date per instrument.
    pub(crate) accelerated_maturities: IndexMap<String, Date>,

    /// Active waterfall/consequence enforcement flags from maintenance covenants.
    pub(crate) active_covenant_flags: ActiveCovenantFlags,

    /// Replacement debt of a refinancing that has not been issued. It has no
    /// balance and no cashflows.
    pub(crate) unissued: IndexSet<String>,

    /// Issued replacement debt with its final principal, in place of the
    /// model's instrument, which states the maximum.
    pub(crate) issued: IndexMap<String, Debt>,

    /// Gate metric of each pending refinancing at the last period close, by
    /// replacement id. Absent when the metric had no value.
    pub(crate) gate_readings: IndexMap<String, f64>,

    /// Closed-loop maintenance covenant engine cloned atomically per path and period.
    pub(crate) covenant_engine: Option<finstack_quant_covenants::CovenantEngine>,
}

impl CapitalStructureState {
    /// Create a new empty state.
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Set the pricing `change.source` contributes to its instrument from
    /// `change.effective_date`. Only the difference from its last level is
    /// posted, so sources add up and each can end on its own.
    ///
    /// Returns the change, or `None` when the level is already in force.
    pub(crate) fn set_pricing(
        &mut self,
        change: LoanPricingChange,
    ) -> Result<Option<LoanPricingChange>> {
        let id = &change.instrument_id;
        let level = self
            .pricing_levels
            .entry((id.clone(), change.source))
            .or_default();
        let (Some(margin), Some(fee)) = (
            change.margin_delta_bp.checked_sub(level.0),
            change.commitment_fee_delta_bp.checked_sub(level.1),
        ) else {
            return Err(crate::error::Error::capital_structure(format!(
                "pricing change of instrument '{id}' overflowed"
            )));
        };
        *level = (change.margin_delta_bp, change.commitment_fee_delta_bp);
        if !margin.is_zero() {
            self.margin_steps
                .entry(id.clone())
                .or_default()
                .push(MarginStep {
                    date: change.effective_date,
                    delta_bp: margin,
                });
        }
        if !fee.is_zero() {
            self.fee_steps.entry(id.clone()).or_default().push(FeeStep {
                date: change.effective_date,
                commitment_delta_bp: decimal_to_f64_nearest(fee),
                usage_delta_bp: 0.0,
                facility_delta_bp: 0.0,
            });
        }
        Ok((!margin.is_zero() || !fee.is_zero()).then_some(change))
    }

    /// The model's instruments, with each issued replacement at its final
    /// principal.
    pub(crate) fn current_instruments(
        &self,
        instruments: &IndexMap<String, Debt>,
    ) -> IndexMap<String, Debt> {
        let mut current = instruments.clone();
        for (id, issued) in &self.issued {
            current.insert(id.clone(), std::sync::Arc::clone(issued));
        }
        current
    }

    /// Get opening balance for an instrument, defaulting to zero if not present.
    pub(crate) fn get_opening_balance(&self, instrument_id: &str, currency: Currency) -> Money {
        self.opening_balances
            .get(instrument_id)
            .copied()
            .unwrap_or_else(|| Money::from((0_i64, currency)))
    }

    /// Update closing balance for an instrument.
    pub(crate) fn set_closing_balance(&mut self, instrument_id: String, balance: Money) {
        self.closing_balances.insert(instrument_id, balance);
    }

    /// Advance state to next period: closing balances become opening balances.
    ///
    /// Closing balances are cleared after promotion so matured instruments
    /// (balance == 0) do not carry stale data into the next evaluation cycle.
    pub(crate) fn advance_period(&mut self) {
        self.opening_balances = std::mem::take(&mut self.closing_balances);
        self.period_principal_flows.clear();
    }

    /// Set dated principal claims for the current waterfall period.
    ///
    /// Market-aware evaluation supplies these from the residual schedule.
    /// Every instrument in a waterfall needs them, including an empty list
    /// when nothing is due: no claim is synthesized from aggregate principal.
    /// The contractual breakdown's debt balance must be its economic closing
    /// balance before cash allocation.
    ///
    /// # Arguments
    ///
    /// * `instrument_id` - Exact instrument key in the contractual flow map.
    /// * `period` - Actual half-open reporting interval, including fiscal dates.
    /// * `claims` - Nonnegative current cash-principal claims in native currency;
    ///   payment dates must lie in `period`, while economic dates may precede
    ///   or follow it. Their amounts must sum to contractual principal cash.
    ///
    /// # Errors
    ///
    /// Returns a capital-structure error for an empty/reversed period,
    /// negative claims, or cash dates outside the reporting interval.
    pub(crate) fn set_period_principal_flows(
        &mut self,
        instrument_id: impl Into<String>,
        period: &Period,
        claims: Vec<PrincipalClaim>,
    ) -> Result<()> {
        let flows = PeriodPrincipalFlows::new(period, claims)?;
        self.period_principal_flows
            .insert(instrument_id.into(), flows);
        Ok(())
    }

    pub(crate) fn stage_principal(
        &mut self,
        instrument_id: &str,
        contractual: &CashflowBreakdown,
    ) -> Result<PrincipalAllocation> {
        // Scheduled principal is always dated: no claim is synthesized from
        // the period's aggregate principal.
        let period = self
            .period_principal_flows
            .get(instrument_id)
            .ok_or_else(|| {
                crate::error::Error::capital_structure(format!(
                    "instrument '{instrument_id}' has no dated principal claims for the period; \
                 supply each scheduled principal payment with its due and effective dates"
                ))
            })?;
        let allocation = PrincipalAllocation::new(
            period,
            contractual,
            self.principal_shortfall
                .get(instrument_id)
                .cloned()
                .unwrap_or_default(),
            self.principal_advance_payments
                .get(instrument_id)
                .cloned()
                .unwrap_or_default(),
        )?;
        self.principal_shortfall.shift_remove(instrument_id);
        self.principal_advance_payments.shift_remove(instrument_id);
        Ok(allocation)
    }
}
