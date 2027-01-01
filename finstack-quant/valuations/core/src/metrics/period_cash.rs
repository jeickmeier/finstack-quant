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

impl PeriodCash {
    /// Cash paid on one date, converted into the reporting currency.
    ///
    /// # Arguments
    ///
    /// * `paid` - Signed cash the holder receives, positive for a receipt.
    /// * `is_income` - Whether the cash is a coupon or fee rather than a
    ///   settlement of the contract's value.
    /// * `market` - Market supplying the FX rate on `date`.
    /// * `date` - Payment date, which sets the FX rate.
    /// * `base_currency` - Reporting currency of the result.
    ///
    /// # Errors
    ///
    /// Returns an error when the FX rate is missing.
    pub fn paid_on(
        paid: finstack_quant_core::money::Money,
        is_income: bool,
        market: &MarketContext,
        date: Date,
        base_currency: Currency,
    ) -> Result<Self> {
        let total = convert_payment(paid, market, date, base_currency)?;
        let income = if is_income {
            total
        } else {
            finstack_quant_core::money::Money::from((0_i64, base_currency))
        };
        Ok(Self { total, income })
    }

    /// No cash in the reporting currency.
    ///
    /// # Arguments
    ///
    /// * `base_currency` - Reporting currency of the zero amounts.
    pub fn zero(base_currency: Currency) -> Self {
        let zero = finstack_quant_core::money::Money::from((0_i64, base_currency));
        Self {
            total: zero,
            income: zero,
        }
    }

    /// Add another amount of period cash in the same reporting currency.
    ///
    /// # Arguments
    ///
    /// * `other` - Cash to add; its currency must equal this one's.
    ///
    /// # Errors
    ///
    /// Returns an error when the currencies differ or a sum is not finite.
    pub fn checked_add(self, other: Self) -> Result<Self> {
        Ok(Self {
            total: self.total.checked_add(other.total)?,
            income: self.income.checked_add(other.income)?,
        })
    }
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
/// # Instruments without a schedule
///
/// An option, a listed future or another contract with an empty schedule still
/// pays at settlement. When its [`Instrument::last_payment_date`] falls in the
/// receipt interval, the payment is the value that leaves its price overnight:
/// its value on that date less its value the next day, which is zero unless the
/// contract keeps carrying its settled payoff. That value comes
///
/// - on a market that knows the outcome
///   ([`MarketContext::get_fixings_known_through`] on or after the payment
///   date), from the observation the instrument records. An instrument without
///   one ([`Instrument::has_settlement_record`]) is an error, because the
///   settled amount is unknown and is not zero;
/// - otherwise, from the opening market held over the roll, as theta holds it.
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
/// Propagates cashflow construction, FX conversion and monetary addition
/// errors, and fails when a contract without a schedule settles in the window
/// at an amount nothing records.
pub fn collect_period_cash(
    instrument: &dyn crate::instruments::Instrument,
    curves: &finstack_quant_core::market_data::context::MarketContext,
    start_date: Date,
    end_date: Date,
    base_currency: Currency,
) -> Result<PeriodCash> {
    if let Some(cash) = unscheduled_cash(
        instrument,
        curves,
        start_date,
        end_date,
        base_currency,
        None,
    )? {
        return Ok(cash);
    }
    let schedule = instrument.cashflow_schedule(curves, start_date)?;
    scheduled_cash(
        instrument,
        schedule.get_flows(),
        curves,
        (start_date, end_date),
        base_currency,
        None,
    )
}

/// Cash an instrument reports itself, or through its components, instead of a schedule.
fn unscheduled_cash(
    instrument: &dyn Instrument,
    curves: &MarketContext,
    start: Date,
    end: Date,
    currency: Currency,
    dispatch: Option<&crate::pricer::PricingDispatch>,
) -> Result<Option<PeriodCash>> {
    if let Some(cash) = instrument.period_cash_override(curves, start, end, currency)? {
        return Ok(Some(cash));
    }
    if instrument.has_only_terminal_payment() {
        return scheduled_cash(instrument, &[], curves, (start, end), currency, dispatch).map(Some);
    }
    component_cash(instrument, curves, start, end, currency, dispatch)
}

/// Cash the schedule lists in the window, or the terminal settlement of a
/// contract whose schedule is empty.
fn scheduled_cash(
    instrument: &dyn Instrument,
    flows: &[finstack_quant_core::cashflow::CashFlow],
    curves: &MarketContext,
    (start, end): (Date, Date),
    currency: Currency,
    dispatch: Option<&crate::pricer::PricingDispatch>,
) -> Result<PeriodCash> {
    if flows.is_empty() {
        let settled = terminal_settlement(instrument, curves, (start, end), currency, dispatch)?;
        let mut cash = PeriodCash::zero(currency);
        if let Some((_, amount)) = settled {
            cash.total = amount;
        }
        return Ok(cash);
    }
    let dates = receipt_dates(instrument, start, end)?;
    collect_cashflows_from_flows(flows, curves, dates, currency, instrument)
}

/// Payment date and amount of the settlement an empty schedule leaves out,
/// `None` when it falls outside the window. See [`collect_period_cash`].
fn terminal_settlement(
    instrument: &dyn Instrument,
    curves: &MarketContext,
    (start, end): (Date, Date),
    currency: Currency,
    dispatch: Option<&crate::pricer::PricingDispatch>,
) -> Result<Option<(Date, finstack_quant_core::money::Money)>> {
    let dates = receipt_dates(instrument, start, end)?;
    let Some(due) = instrument
        .last_payment_date(curves, start)?
        .filter(|due| dates.contains(due))
    else {
        return Ok(None);
    };
    if !instrument.includes_cashflows_on(due)? {
        return Err(finstack_quant_core::Error::Validation(format!(
            "'{}' pays on {due}, inside the period-cash window {start} to {end}, but it lists no \
             cashflows and its value on that date leaves the payment out",
            instrument.id()
        )));
    }
    let model = dispatch
        .and_then(|d| d.model())
        .unwrap_or_else(|| instrument.default_model());
    let known = curves
        .get_fixings_known_through()
        .is_some_and(|known| known >= due);
    // A payment on the opening date is fixed by the opening market itself.
    let held = if due == start {
        None
    } else if !known {
        instrument.theta_observed_state(curves, start, end, model)?
    } else if instrument.has_settlement_record() {
        None
    } else {
        return Err(finstack_quant_core::Error::Validation(format!(
            "'{}' settled on {due}, inside the window {start} to {end}, but it records no \
             settlement observation; supply the observed settlement, or end one window and \
             start the next on {due}",
            instrument.id()
        )));
    };
    let settled = held.as_deref().unwrap_or(instrument);
    // The roll forgets an exercise it could not know, and with it that
    // exercise's settlement date.
    let Some(due) = settled
        .last_payment_date(curves, start)?
        .filter(|due| dates.contains(due))
    else {
        return Ok(None);
    };
    let after = due.next_day().ok_or_else(|| {
        finstack_quant_core::Error::Validation(format!("payment date {due} is out of range"))
    })?;
    let due_market = curves.condition_from(start, due)?;
    let after_market = curves.condition_from(start, after)?;
    let (pv_due, pv_after) = if let Some(d) = dispatch {
        (
            d.price_money(
                settled,
                &due_market,
                due,
                crate::instruments::PricingOptions::default(),
            )?,
            d.price_money(
                settled,
                &after_market,
                after,
                crate::instruments::PricingOptions::default(),
            )?,
        )
    } else {
        (
            settled.value(&due_market, due)?,
            settled.value(&after_market, after)?,
        )
    };
    let paid = pv_due.checked_sub(pv_after)?;
    convert_payment(paid, curves, due, currency).map(|amount| Some((due, amount)))
}

// A net mark can combine components with different payment-date cutoffs.
// Apply the sign after each component has classified and converted its cash.
fn component_cash(
    instrument: &dyn Instrument,
    curves: &MarketContext,
    start: Date,
    end: Date,
    currency: Currency,
    dispatch: Option<&crate::pricer::PricingDispatch>,
) -> Result<Option<PeriodCash>> {
    let components = instrument.period_cash_components();
    if components.is_empty() {
        return Ok(None);
    }
    let mut net = PeriodCash::zero(currency);
    for (leg, weight) in components {
        let cash =
            if let Some(cash) = unscheduled_cash(leg, curves, start, end, currency, dispatch)? {
                cash
            } else {
                let schedule = leg.cashflow_schedule(curves, start)?;
                scheduled_cash(
                    leg,
                    schedule.get_flows(),
                    curves,
                    (start, end),
                    currency,
                    dispatch,
                )?
            };
        net = net.checked_add(PeriodCash {
            total: cash.total.checked_mul_f64(weight)?,
            income: cash.income.checked_mul_f64(weight)?,
        })?;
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
    let dispatch = context.clone_pricer_dispatch();
    if let Some(cash) = unscheduled_cash(
        instrument.as_ref(),
        &curves,
        start_date,
        end_date,
        base_currency,
        Some(&dispatch),
    )? {
        return Ok(cash);
    }
    scheduled_cash(
        instrument.as_ref(),
        context.tagged_cashflows_cached()?,
        &curves,
        (start_date, end_date),
        base_currency,
        Some(&dispatch),
    )
}

/// Eligible economic payments by payment date, with the same filtering and FX
/// basis as period-cash aggregation. Used to accumulate intermediate cash at
/// yield. A coupon that went ex inside the window can be paid after `end_date`.
/// Cash an instrument reports without dates counts on `end_date`.
pub(crate) fn period_cash_by_date_cached(
    context: &mut crate::metrics::MetricContext,
    end_date: Date,
) -> Result<Vec<(Date, f64)>> {
    let dispatch = context.clone_pricer_dispatch();
    let mut ledger = DatedCash {
        curves: std::sync::Arc::clone(&context.curves),
        window: (context.as_of, end_date),
        currency: context.base_value.currency(),
        dispatch: Some(dispatch),
        payments: Vec::new(),
    };
    let instrument = std::sync::Arc::clone(&context.instrument);
    if !ledger.add_unscheduled(instrument.as_ref(), 1.0)? {
        ledger.add_flows(instrument.as_ref(), 1.0, context.tagged_cashflows_cached()?)?;
    }
    Ok(ledger.payments)
}

/// Payments of one instrument tree in the window, dated and in one currency.
struct DatedCash {
    curves: std::sync::Arc<MarketContext>,
    window: (Date, Date),
    currency: Currency,
    dispatch: Option<crate::pricer::PricingDispatch>,
    payments: Vec<(Date, f64)>,
}

impl DatedCash {
    /// Add cash the instrument reports itself or through its components.
    /// Returns `false` when it must be read from the schedule instead.
    fn add_unscheduled(&mut self, instrument: &dyn Instrument, weight: f64) -> Result<bool> {
        let (start, end) = self.window;
        let curves = std::sync::Arc::clone(&self.curves);
        if let Some(cash) = instrument.period_cash_override(&curves, start, end, self.currency)? {
            self.payments.push((end, weight * cash.total.amount()));
            return Ok(true);
        }
        if instrument.has_only_terminal_payment() {
            self.add_flows(instrument, weight, &[])?;
            return Ok(true);
        }
        let components = instrument.period_cash_components();
        for (leg, leg_weight) in &components {
            let weight = weight * leg_weight;
            if !self.add_unscheduled(*leg, weight)? {
                let schedule = leg.cashflow_schedule(&curves, start)?;
                self.add_flows(*leg, weight, schedule.get_flows())?;
            }
        }
        Ok(!components.is_empty())
    }

    fn add_flows(
        &mut self,
        instrument: &dyn Instrument,
        weight: f64,
        flows: &[finstack_quant_core::cashflow::CashFlow],
    ) -> Result<()> {
        let (start, end) = self.window;
        if flows.is_empty() {
            let settled = terminal_settlement(
                instrument,
                &self.curves,
                (start, end),
                self.currency,
                self.dispatch.as_ref(),
            )?;
            self.payments
                .extend(settled.map(|(due, amount)| (due, weight * amount.amount())));
            return Ok(());
        }
        let dates = receipt_dates(instrument, start, end)?;
        for flow in flows {
            let cash = collect_cashflows_from_flows(
                std::slice::from_ref(flow),
                &self.curves,
                dates,
                self.currency,
                instrument,
            )?;
            let amount = weight * cash.total.amount();
            if amount != 0.0 {
                self.payments.push((flow.get_date(), amount));
            }
        }
        Ok(())
    }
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
    let mut cash = PeriodCash::zero(base_currency);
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
