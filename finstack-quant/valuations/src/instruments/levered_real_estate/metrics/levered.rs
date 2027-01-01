//! Metrics for [`LeveredRealEstateEquity`].

use super::super::{LeveredRealEstateEquity, levered_pricer};
use crate::instruments::Instrument;
use crate::metrics::{MetricCalculator, MetricContext};
use finstack_quant_core::Error;
use finstack_quant_valuations_core::metrics::returns::{YieldBasis, xirr_on_basis};
use finstack_quant_valuations_equity::real_estate::metrics::moic;
use finstack_quant_valuations_equity::real_estate::pricer as asset_pricer;

/// Levered equity IRR (XIRR-style) from the levered equity cashflow schedule.
///
/// The schedule is netted by date only. Financing whose debt-service dates
/// fall between the NOI dates (or any period where debt service exceeds NOI)
/// adds sign changes; core XIRR then returns the unique root, or the root
/// closest to zero when there are several, and errors only when no rate
/// solves.
#[derive(Debug, Default)]
pub(super) struct LeveredIrr;

impl MetricCalculator for LeveredIrr {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let inst: &LeveredRealEstateEquity = context.instrument_as()?;

        let flows = levered_pricer::equity_cashflows(inst, &context.curves, context.as_of)?;
        xirr_on_basis(
            flows.as_slice(),
            YieldBasis::try_from(inst.irr_day_count())?,
        )
    }
}

/// Equity multiple (MOIC-like): total inflows / total outflows (absolute).
#[derive(Debug, Default)]
pub(super) struct EquityMultiple;

impl MetricCalculator for EquityMultiple {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let inst: &LeveredRealEstateEquity = context.instrument_as()?;

        let flows = levered_pricer::equity_cashflows(inst, &context.curves, context.as_of)?;
        moic(flows.into_iter().map(|(_, a)| a), "EquityMultiple")
    }
}

/// Loan-to-value at `as_of`: financing PV / asset PV.
///
/// Uses present values (not face/outstanding) to keep the metric consistent with
/// the library's valuation approach.
#[derive(Debug, Default)]
pub(super) struct LoanToValue;

impl MetricCalculator for LoanToValue {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let inst: &LeveredRealEstateEquity = context.instrument_as()?;

        let asset_pv = inst.asset.value(&context.curves, context.as_of)?;
        let denom = asset_pv.amount();
        if denom <= 0.0 {
            return Err(Error::Validation(
                "LoanToValue: asset PV must be positive".into(),
            ));
        }
        let gross_debt_pv =
            levered_pricer::gross_liability_pv(inst, &context.curves, context.as_of)?;
        Ok(gross_debt_pv / denom)
    }
}

/// True when a cashflow kind counts as *scheduled* debt service.
///
/// Market DSCR uses NOI over scheduled debt service: cash interest, fees, and
/// (unless interest-only) scheduled amortization. Balloon/funding `Notional`
/// legs, PIK accruals, prepayments, and revolver movements are excluded.
fn is_scheduled_debt_service(
    kind: finstack_quant_core::cashflow::CFKind,
    interest_only: bool,
) -> bool {
    use finstack_quant_core::cashflow::CFKind;
    match kind {
        CFKind::Notional
        | CFKind::Pik
        | CFKind::DefaultedNotional
        | CFKind::PrePayment
        | CFKind::RevolvingDraw
        | CFKind::RevolvingRepayment => false,
        CFKind::Amortization => !interest_only,
        _ => true,
    }
}

fn min_dscr(
    context: &MetricContext,
    interest_only: bool,
    metric_name: &str,
) -> finstack_quant_core::Result<f64> {
    let inst: &LeveredRealEstateEquity = context.instrument_as()?;

    let as_of = context.as_of;
    let exit = asset_pricer::horizon_date(&inst.asset, as_of)?;

    // Errors when no NOI falls on/after `as_of`, so the loop below runs.
    let noi = asset_pricer::future_noi_flows(&inst.asset, as_of)?;

    let schedules = levered_pricer::financing_schedules_supported(inst, &context.curves, as_of)?;

    let mut min_dscr = f64::INFINITY;
    let mut prev = as_of;
    for (d, noi_amt) in noi {
        if d > exit {
            break;
        }
        if d <= prev {
            return Err(Error::Validation(format!(
                "{metric_name}: NOI schedule must be strictly increasing after as_of for complete period alignment (got {d} <= {prev})"
            )));
        }
        let mut debt_service = 0.0;
        for sched in &schedules {
            for cf in sched.get_flows() {
                if cf.get_date() <= prev || cf.get_date() > d || cf.get_amount().amount() <= 0.0 {
                    continue;
                }
                // Maturity balloon principal is separated from scheduled debt service.
                if cf.get_date() == exit
                    && cf.get_kind() == finstack_quant_core::cashflow::CFKind::Amortization
                {
                    continue;
                }
                if is_scheduled_debt_service(cf.get_kind(), interest_only) {
                    debt_service += cf.get_amount().amount();
                }
            }
        }

        if debt_service == 0.0 {
            prev = d;
            continue;
        }
        min_dscr = min_dscr.min(noi_amt / debt_service);
        prev = d;
    }

    if !min_dscr.is_finite() {
        return Err(Error::Validation(format!(
            "{metric_name}: could not compute (no qualifying positive debt service period)"
        )));
    }
    Ok(min_dscr)
}

/// Minimum DSCR over the NOI dates in the asset schedule:
/// NOI / (cash interest + fees + scheduled amortization).
///
/// Balloon principal at maturity, prepayments, and revolver movements are
/// excluded — DSCR measures coverage of *scheduled* debt service only.
/// This is a simplified DSCR proxy computed on NOI dates. It is intended for
/// screening and covenant-like reporting, not legal covenant calculation.
#[derive(Debug, Default)]
pub(super) struct DscrMin;

impl MetricCalculator for DscrMin {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        min_dscr(context, false, "DscrMin")
    }
}

/// Minimum interest-only DSCR over the NOI dates in the asset schedule:
/// NOI / (cash interest + fees), excluding scheduled principal/amortization.
#[derive(Debug, Default)]
pub(super) struct DscrMinInterestOnly;

impl MetricCalculator for DscrMinInterestOnly {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        min_dscr(context, true, "DscrMinInterestOnly")
    }
}

/// Loan-to-value at origination: initial debt drawn / purchase price.
#[derive(Debug, Default)]
pub(super) struct LoanToValueAtOrigination;

impl MetricCalculator for LoanToValueAtOrigination {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let inst: &LeveredRealEstateEquity = context.instrument_as()?;

        let purchase = asset_pricer::required_purchase_price(&inst.asset)?;
        if purchase <= 0.0 {
            return Err(Error::Validation(
                "LoanToValueAtOrigination: purchase_price must be positive".into(),
            ));
        }

        let schedules =
            levered_pricer::financing_schedules_supported(inst, &context.curves, context.as_of)?;
        // Origination draw = each financing's initial documented acquisition advance
        // (earliest draw date), excluding later redraws and refinancings.
        let is_draw = |cf: &finstack_quant_core::cashflow::CashFlow| {
            matches!(
                cf.get_kind(),
                finstack_quant_core::cashflow::CFKind::Notional
                    | finstack_quant_core::cashflow::CFKind::RevolvingDraw
            ) && cf.get_amount().amount() < 0.0
        };
        let mut drawn = 0.0;
        for sched in &schedules {
            let Some(first_draw_date) = sched
                .get_flows()
                .iter()
                .filter(|cf| is_draw(cf))
                .map(|cf| cf.get_date())
                .min()
            else {
                continue;
            };
            drawn += sched
                .get_flows()
                .iter()
                .filter(|cf| cf.get_date() == first_draw_date && is_draw(cf))
                .map(|cf| -cf.get_amount().amount())
                .sum::<f64>();
        }
        if drawn <= 0.0 {
            return Err(Error::Validation(
                "LoanToValueAtOrigination: no documented acquisition advance found".into(),
            ));
        }

        Ok(drawn / purchase)
    }
}

/// Debt payoff at exit (absolute amount).
#[derive(Debug, Default)]
pub(super) struct DebtPayoffAtExit;

impl MetricCalculator for DebtPayoffAtExit {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let inst: &LeveredRealEstateEquity = context.instrument_as()?;

        let payoff = inst.financing_payoff_at_exit(&context.curves, context.as_of)?;
        Ok(payoff.amount())
    }
}
