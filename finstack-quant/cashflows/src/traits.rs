//! Complete source schedules and explicit settlement views.
use crate::builder::{CashFlowMeta, CashFlowSchedule, Opening};
use finstack_quant_core::cashflow::{CFKind, CashFlowParams};
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::{Error, Result};

/// Instrument-owned schedule generation.
pub trait CashflowScheduleSource: Send + Sync {
    /// Return the instrument notional where defined, independent of schedule principal.
    fn notional(&self) -> Result<Option<Money>> {
        Ok(None)
    }

    /// Build the complete signed source history, retaining historical rows.
    ///
    /// # Arguments
    ///
    /// * `curves` - Market projections and historical observations available to the source.
    /// * `as_of` - Information date for observations and projections, independent of payment selection.
    ///
    /// # Errors
    ///
    /// Returns a validation error for unsupported payoffs or missing source history.
    fn raw_cashflow_schedule(
        &self,
        curves: &MarketContext,
        as_of: Date,
    ) -> Result<CashFlowSchedule> {
        let _ = (curves, as_of);
        Err(Error::Validation(
            "unsupported cashflow schedule for unmodeled payoff".into(),
        ))
    }
}

/// Canonical complete schedules and native cash selection.
pub trait CashflowProvider: CashflowScheduleSource {
    /// Return the source schedule with all dated activity intact.
    ///
    /// # Arguments
    ///
    /// * `curves` - Source projection curves and historical fixings.
    /// * `as_of` - Information date, independent of settlement selection.
    ///
    /// # Errors
    ///
    /// Propagates source and schedule validation failures.
    fn cashflow_schedule(&self, curves: &MarketContext, as_of: Date) -> Result<CashFlowSchedule> {
        let schedule = self.raw_cashflow_schedule(curves, as_of)?;
        schedule.validate()?;
        Ok(schedule)
    }

    /// Return signed native settlement amounts for an explicit payment window.
    ///
    /// # Arguments
    ///
    /// * `curves` - Source projection curves and historical fixings.
    /// * `as_of` - Information date for generating the complete history.
    /// * `cutoff` - Earliest payment date to consider.
    /// * `include_cutoff` - Keep same-day payments when true.
    ///
    /// # Errors
    ///
    /// Propagates source and schedule validation failures before payment filtering.
    fn get_settlements(
        &self,
        curves: &MarketContext,
        as_of: Date,
        cutoff: Date,
        include_cutoff: bool,
    ) -> Result<Vec<(Date, Money)>> {
        self.cashflow_schedule(curves, as_of)?
            .get_settlements(cutoff, include_cutoff)
    }
}

impl<T> CashflowProvider for T where T: CashflowScheduleSource + ?Sized {}

/// Build a native settlement collection without inventing principal movements or accruals.
///
/// # Arguments
///
/// * `flows` - Signed amounts by payment date, retaining native currency and duplicate rows.
/// * `kind` - Explicit cash classification requiring no principal effect or reset.
/// * `opening` - Optional tracked principal and inclusive coverage for constant stock.
/// * `meta` - Explicit representation and any source metadata.
///
/// # Errors
///
/// Rejects unsupported classifications, invalid rows and inconsistent schedule metadata.
pub fn schedule_from_dated_flows(
    flows: Vec<(Date, Money)>,
    kind: CFKind,
    opening: Option<Opening>,
    meta: CashFlowMeta,
) -> Result<CashFlowSchedule> {
    if kind.is_principal_like() || !kind.is_cash_settlement() || kind == CFKind::Floating {
        return Err(Error::Validation(format!(
            "schedule_from_dated_flows cannot build {kind} rows without full event details for principal, noncash activity or resets"
        )));
    }
    let classified = flows
        .into_iter()
        .map(|(date, amount)| CashFlowParams::new(date, None, amount, kind, 0.0, None).build())
        .collect::<Result<Vec<_>>>()?;
    CashFlowSchedule::from_flows(classified, opening, meta)
}
