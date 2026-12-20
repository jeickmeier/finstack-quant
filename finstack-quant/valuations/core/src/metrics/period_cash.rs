//! Period cash: signed economic cash an instrument pays over a horizon, split
//! into income and principal, for theta and total-return attribution.

use crate::instruments::Instrument;
use Bound::{Excluded, Included};
use finstack_quant_core::Result;
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use std::ops::{Bound, RangeBounds};

/// Signed cash receipts used by total-return and income attribution.
#[derive(Debug, Clone, Copy)]
pub struct PeriodCash {
    /// All eligible economic cash in the requested reporting currency,
    /// including principal repayments and signed notional exchanges.
    pub total: finstack_quant_core::money::Money,
    /// Coupon, interest and fee cash in the same reporting currency as
    /// `total`; principal, recovery and notional exchanges are excluded.
    pub income: finstack_quant_core::money::Money,
}

/// Convert a signed economic payment once at its payment-date FX rate.
pub(crate) fn convert_payment(
    amount: finstack_quant_core::money::Money,
    market: &MarketContext,
    due: Date,
    base_currency: Currency,
) -> Result<finstack_quant_core::money::Money> {
    Ok(market
        .convert_money(
            amount,
            base_currency,
            due,
            finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
        )?
        .amount)
}

/// Collect period economic cash while separating income from principal receipts.
///
/// Uses the full `cashflow_schedule()` so that each flow's [`CFKind`] is
/// available for filtering. A flow enters the sum when its **entitlement date**
/// ([`Instrument::cash_entitlement_date`]: the payment date, or a bond
/// coupon's ex-date) falls in the receipt interval defined by the instrument
/// valuation boundary and the period-cash policy below includes it. So a
/// coupon that goes ex inside the window counts there, even when it is paid
/// after the window closes, and not again in the window that holds its
/// payment. Amounts are signed: positive is cash
/// to the long holder, negative is cash paid by the long holder.
///
/// # Period-cash policy
///
/// Included (signed):
/// - Coupons and stub interest: [`CFKind::Fixed`], [`CFKind::Floating`],
///   [`CFKind::InflationCoupon`], [`CFKind::Stub`], [`CFKind::AccruedOnDefault`]
/// - Fees: [`CFKind::Fee`], [`CFKind::CommitmentFee`], [`CFKind::UsageFee`],
///   [`CFKind::FacilityFee`], [`CFKind::LcFee`], [`CFKind::FrontingFee`],
///   [`CFKind::MarginInterest`]
/// - Principal that is period cash: [`CFKind::Notional`] (signed, so XCCY
///   exchanges and amortizing redemptions are included),
///   [`CFKind::Amortization`], [`CFKind::PrePayment`],
///   [`CFKind::RevolvingDraw`], [`CFKind::RevolvingRepayment`],
///   [`CFKind::Recovery`]
/// - Credit protection cash: [`CFKind::ProtectionPayment`]
///
/// Excluded (not instrument cash income):
/// - [`CFKind::Pik`] (capitalized, not paid)
/// - [`CFKind::DefaultedNotional`] (write-down, not a cash transfer)
/// - Collateral/margin transfers: IM/VM post/return and collateral
///   substitution
/// - An opening notional draw (`CFKind::Notional` < 0 on
///   `Bond.issue_date` or a deposit's effective start): trade-level
///   purchase / funding cash, not in PV and not buy-and-hold period
///   income
///
/// A flow entitled on the opening date enters period cash if still due at that
/// valuation. A flow entitled on the closing date enters period cash if already
/// settled at that valuation. [`Instrument::includes_cashflows_on`] resolves
/// these endpoints independently.
///
/// Each eligible payment is converted once at its payment-date FX rate.
/// Principal enters `total` without being labeled coupon or interest income.
///
/// # Arguments
///
/// * `instrument` - Instrument supplying classified cashflows and its
///   same-day settlement convention.
/// * `curves` - Market snapshot used to construct the schedule and convert
///   each signed receipt at its payment date; missing FX rates fail the call.
/// * `start_date` - Opening valuation date; the instrument's PV boundary
///   determines whether same-day payments are included.
/// * `end_date` - Closing valuation date; the complementary PV boundary
///   determines whether same-day payments are included.
/// * `base_currency` - Reporting currency shared by the returned total and income.
///
/// # Errors
///
/// Propagates cashflow construction, FX conversion and monetary addition errors.
pub fn collect_period_cash(
    instrument: &dyn crate::instruments::Instrument,
    curves: &finstack_quant_core::market_data::context::MarketContext,
    start_date: Date,
    end_date: Date,
    base_currency: Currency,
) -> Result<PeriodCash> {
    if let Some(cash) =
        instrument.period_cash_override(curves, start_date, end_date, base_currency)?
    {
        return Ok(cash);
    }
    if let Some(cash) = component_cash(instrument, curves, start_date, end_date, base_currency)? {
        return Ok(cash);
    }
    let schedule = instrument.cashflow_schedule(curves, start_date)?;
    collect_cashflows_from_flows(
        schedule.get_flows(),
        curves,
        receipt_dates(instrument, start_date, end_date)?,
        base_currency,
        instrument,
    )
}

// A net mark can combine components with different payment-date cutoffs.
// Apply the sign after each component has classified and converted its cash.
fn component_cash(
    instrument: &dyn Instrument,
    curves: &MarketContext,
    start: Date,
    end: Date,
    currency: Currency,
) -> Result<Option<PeriodCash>> {
    let components = instrument.period_cash_components();
    if components.is_empty() {
        return Ok(None);
    }
    let zero = finstack_quant_core::money::Money::from((0_i64, currency));
    let mut net = PeriodCash {
        total: zero,
        income: zero,
    };
    for (leg, weight) in components {
        let cash = collect_period_cash(leg, curves, start, end, currency)?;
        net.total = net.total.checked_add(cash.total.checked_mul_f64(weight)?)?;
        net.income = net
            .income
            .checked_add(cash.income.checked_mul_f64(weight)?)?;
    }
    Ok(Some(net))
}

pub(crate) fn collect_period_cash_cached(
    context: &mut crate::metrics::MetricContext,
    start_date: Date,
    end_date: Date,
    base_currency: Currency,
) -> Result<PeriodCash> {
    let curves = std::sync::Arc::clone(&context.curves);
    let instrument = std::sync::Arc::clone(&context.instrument);
    if let Some(cash) =
        instrument.period_cash_override(&curves, start_date, end_date, base_currency)?
    {
        return Ok(cash);
    }
    if let Some(cash) = component_cash(
        instrument.as_ref(),
        &curves,
        start_date,
        end_date,
        base_currency,
    )? {
        return Ok(cash);
    }
    let dates = receipt_dates(instrument.as_ref(), start_date, end_date)?;
    let flows = context.tagged_cashflows_cached()?;
    collect_cashflows_from_flows(flows, &curves, dates, base_currency, instrument.as_ref())
}

/// Eligible economic payments by payment date, with the same filtering and FX
/// basis as period-cash aggregation. Used to accumulate intermediate cash at
/// yield. A coupon that went ex inside the window can be paid after `end_date`.
pub(crate) fn period_cash_by_date_cached(
    context: &mut crate::metrics::MetricContext,
    end_date: Date,
) -> Result<Vec<(Date, f64)>> {
    let curves = std::sync::Arc::clone(&context.curves);
    let start_date = context.as_of;
    let currency = context.base_value.currency();
    let instrument = std::sync::Arc::clone(&context.instrument);
    let mut payments = Vec::new();
    let mut append = |leg: &dyn Instrument,
                      weight: f64,
                      flows: &[finstack_quant_core::cashflow::CashFlow]|
     -> Result<()> {
        let dates = receipt_dates(leg, start_date, end_date)?;
        for flow in flows {
            let cash = collect_cashflows_from_flows(
                std::slice::from_ref(flow),
                &curves,
                dates,
                currency,
                leg,
            )?;
            let amount = weight * cash.total.amount();
            if amount != 0.0 {
                payments.push((flow.get_date(), amount));
            }
        }
        Ok(())
    };
    let components = instrument.period_cash_components();
    if components.is_empty() {
        append(instrument.as_ref(), 1.0, context.tagged_cashflows_cached()?)?;
    } else {
        for (leg, weight) in components {
            let schedule = leg.cashflow_schedule(&curves, start_date)?;
            append(leg, weight, schedule.get_flows())?;
        }
    }
    Ok(payments)
}

/// Interest and fee cash; principal settlement is economic cash but not income.
fn is_period_income(kind: CFKind) -> bool {
    match kind {
        CFKind::Fixed
        | CFKind::Floating
        | CFKind::InflationCoupon
        | CFKind::Stub
        | CFKind::Fee
        | CFKind::CommitmentFee
        | CFKind::UsageFee
        | CFKind::FacilityFee
        | CFKind::LcFee
        | CFKind::FrontingFee
        | CFKind::AccruedOnDefault
        | CFKind::MarginInterest => true,
        // Excluded: PIK (not cash), defaulted-notional write-downs,
        // IM/VM/collateral substitution, and any future `CFKind` variant.
        _ => false,
    }
}

fn is_period_economic_cash(kind: CFKind) -> bool {
    is_period_income(kind)
        || matches!(
            kind,
            CFKind::Notional
                | CFKind::Amortization
                | CFKind::PrePayment
                | CFKind::RevolvingDraw
                | CFKind::RevolvingRepayment
                | CFKind::Recovery
                | CFKind::ProtectionPayment
                | CFKind::DerivativeSettlement
        )
}

fn receipt_dates(
    instrument: &dyn Instrument,
    start: Date,
    end: Date,
) -> Result<(Bound<Date>, Bound<Date>)> {
    let first = if instrument.includes_cashflows_on(start)? {
        Included(start)
    } else {
        Excluded(start)
    };
    let last = if instrument.includes_cashflows_on(end)? {
        Excluded(end)
    } else {
        Included(end)
    };
    Ok((first, last))
}

fn collect_cashflows_from_flows(
    flows: &[finstack_quant_core::cashflow::CashFlow],
    curves: &finstack_quant_core::market_data::context::MarketContext,
    dates: (Bound<Date>, Bound<Date>),
    base_currency: Currency,
    instrument: &dyn Instrument,
) -> Result<PeriodCash> {
    let zero = finstack_quant_core::money::Money::from((0_i64, base_currency));
    let mut cash = PeriodCash {
        total: zero,
        income: zero,
    };
    let skip_issue_draw_on = instrument.notional_draw_date();
    for cf in flows {
        if is_period_economic_cash(cf.get_kind())
            && dates.contains(&instrument.cash_entitlement_date(cf)?)
        {
            if cf.get_kind() == CFKind::Notional
                && cf.get_amount().amount() < 0.0
                && skip_issue_draw_on == Some(cf.get_date())
            {
                continue;
            }
            let payment = convert_payment(cf.get_amount(), curves, cf.get_date(), base_currency)?;
            cash.total = cash.total.checked_add(payment)?;
            if is_period_income(cf.get_kind()) {
                cash.income = cash.income.checked_add(payment)?;
            }
        }
    }
    Ok(cash)
}
