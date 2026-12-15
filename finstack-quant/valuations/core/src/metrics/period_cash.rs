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
            let payment = curves
                .convert_money(
                    cf.get_amount(),
                    base_currency,
                    cf.get_date(),
                    finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
                )?
                .amount;
            cash.total = cash.total.checked_add(payment)?;
            if is_period_income(cf.get_kind()) {
                cash.income = cash.income.checked_add(payment)?;
            }
        }
    }
    Ok(cash)
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::cashflow::CashFlowParams;
    use finstack_quant_core::money::Money;
    use finstack_quant_core::money::fx::{FxConversionPolicy, FxMatrix, FxProvider};
    use time::Month;
    use time::macros::date;

    /// Period-cash hooks only: an optional opening draw skipped as in a bond,
    /// and coupons entitled `ex_days` before payment.
    #[derive(Clone, Default)]
    struct Hooks {
        draw: Option<Date>,
        ex_days: i64,
        attributes: finstack_quant_core::types::Attributes,
    }

    crate::impl_empty_cashflow_provider!(
        Hooks,
        finstack_quant_cashflows::builder::CashflowRepresentation::NoResidual
    );

    impl Instrument for Hooks {
        fn includes_valuation_date_cashflows(&self) -> bool {
            false
        }
        fn id(&self) -> &str {
            "hooks"
        }
        fn key(&self) -> crate::pricer::InstrumentType {
            crate::pricer::InstrumentType::Bond
        }
        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
        fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
            self
        }
        fn attributes(&self) -> &finstack_quant_core::types::Attributes {
            &self.attributes
        }
        fn attributes_mut(&mut self) -> &mut finstack_quant_core::types::Attributes {
            &mut self.attributes
        }
        fn market_dependencies(&self) -> Result<crate::instruments::MarketDependencies> {
            Ok(crate::instruments::MarketDependencies::new())
        }
        fn base_value(
            &self,
            _: &finstack_quant_core::market_data::context::MarketContext,
            _: Date,
        ) -> Result<Money> {
            Money::new(0.0, Currency::USD)
        }
        fn clone_box(&self) -> Box<dyn Instrument> {
            Box::new(self.clone())
        }
        fn notional_draw_date(&self) -> Option<Date> {
            self.draw
        }
        fn cash_entitlement_date(
            &self,
            flow: &finstack_quant_core::cashflow::CashFlow,
        ) -> Result<Date> {
            Ok(if flow.get_kind().is_coupon() {
                flow.get_date() - time::Duration::days(self.ex_days)
            } else {
                flow.get_date()
            })
        }
    }

    fn test_flow(day: u8, amount: f64, kind: CFKind) -> finstack_quant_core::cashflow::CashFlow {
        test_flow_in(
            day,
            Money::new(amount, Currency::USD).expect("valid money fixture"),
            kind,
        )
    }

    fn test_flow_in(
        day: u8,
        amount: Money,
        kind: CFKind,
    ) -> finstack_quant_core::cashflow::CashFlow {
        let date = Date::from_calendar_date(2025, Month::January, day).expect("flow date");
        let params = if !kind.is_principal_like() {
            CashFlowParams::new(date, None, amount, kind, 0.5, None)
        } else if kind.is_cash_settlement() {
            CashFlowParams::new(date, None, amount, kind, 0.5, None)
                .with_principal(amount.checked_neg(), date)
        } else {
            CashFlowParams::new(date, None, Money::zero(amount.currency()), kind, 0.5, None)
                .with_principal(amount, date)
        };
        params.build().expect("valid cashflow")
    }

    #[test]
    fn period_cash_converts_each_payment_at_its_date() {
        struct DatedFx;
        impl FxProvider for DatedFx {
            fn rate(
                &self,
                from: Currency,
                to: Currency,
                on: Date,
                _policy: FxConversionPolicy,
            ) -> Result<f64> {
                assert_eq!((from, to), (Currency::EUR, Currency::USD));
                Ok(if on.day() == 2 { 1.1 } else { 1.2 })
            }
        }
        let market = finstack_quant_core::market_data::context::MarketContext::new()
            .insert_fx(FxMatrix::new(std::sync::Arc::new(DatedFx), None));
        let euro_receipt = test_flow_in(2, Money::from((100_i64, Currency::EUR)), CFKind::Fixed);
        let euro_payment = test_flow_in(3, Money::from((-50_i64, Currency::EUR)), CFKind::Fixed);
        let flows = [
            euro_receipt,
            euro_payment,
            test_flow(4, 10.0, CFKind::Fixed),
        ];
        let sum = collect_cashflows_from_flows(
            &flows,
            &market,
            (
                Included(date!(2025 - 01 - 01)),
                Excluded(date!(2025 - 01 - 10)),
            ),
            Currency::USD,
            &Hooks::default(),
        )
        .unwrap();
        assert!((sum.total.amount() - 60.0).abs() < 1e-9);
        let missing_fx = finstack_quant_core::market_data::context::MarketContext::new();
        assert!(
            collect_cashflows_from_flows(
                &flows,
                &missing_fx,
                (
                    Included(date!(2025 - 01 - 01)),
                    Excluded(date!(2025 - 01 - 10))
                ),
                Currency::USD,
                &Hooks::default()
            )
            .is_err()
        );
    }

    #[test]
    fn period_cash_includes_signed_principal_and_excludes_non_cash() {
        let start = date!(2025 - 01 - 01);
        let end = date!(2025 - 01 - 10);
        let flows = [
            test_flow(2, 25_000.0, CFKind::Fixed),
            test_flow(3, -1_000_000.0, CFKind::Notional),
            test_flow(4, 50_000.0, CFKind::Amortization),
            test_flow(5, 10_000.0, CFKind::Pik),
            test_flow(6, -100_000.0, CFKind::DefaultedNotional),
            test_flow(10, 25_000.0, CFKind::Fixed),
        ];

        let sum = collect_cashflows_from_flows(
            &flows,
            &finstack_quant_core::market_data::context::MarketContext::new(),
            (Included(start), Excluded(end)),
            Currency::USD,
            &Hooks::default(),
        )
        .expect("collect");
        assert_eq!(sum.income.amount(), 25_000.0);
        assert!(
            (sum.total.amount() - (25_000.0 - 1_000_000.0 + 50_000.0)).abs() < 1e-9,
            "signed principal must enter period cash, got {sum:?}"
        );
    }

    #[test]
    fn period_cash_skips_bond_issue_draw() {
        let start = date!(2025 - 01 - 01);
        let end = date!(2025 - 01 - 10);
        let issue = date!(2025 - 01 - 02);
        let flows = [
            test_flow(2, -100.0, CFKind::Notional),
            test_flow(3, -50.0, CFKind::Notional),
        ];
        let sum = collect_cashflows_from_flows(
            &flows,
            &finstack_quant_core::market_data::context::MarketContext::new(),
            (Included(start), Excluded(end)),
            Currency::USD,
            &Hooks {
                draw: Some(issue),
                ..Hooks::default()
            },
        )
        .expect("collect");
        assert!(
            (sum.total.amount() + 50.0).abs() < 1e-12,
            "issue-date draw is excluded; later signed notional remains, got {sum:?}"
        );
    }

    #[test]
    fn period_cash_is_half_open_on_payment_date() {
        let start = date!(2025 - 01 - 05);
        let end = date!(2025 - 01 - 06);
        let flows = [
            test_flow(5, 10.0, CFKind::Fixed),
            test_flow(6, 20.0, CFKind::Fixed),
        ];
        let sum = collect_cashflows_from_flows(
            &flows,
            &finstack_quant_core::market_data::context::MarketContext::new(),
            (Included(start), Excluded(end)),
            Currency::USD,
            &Hooks::default(),
        )
        .expect("collect");
        assert!(
            (sum.total.amount() - 10.0).abs() < 1e-12,
            "only the payment-date flow in [start, end) is income, got {sum:?}"
        );
    }

    #[test]
    fn ex_coupon_counts_in_the_window_that_holds_its_entitlement_date() {
        // Coupon paid on the 10th, ex 3 days earlier (the 7th); principal
        // paid on the 10th stays on its payment date.
        let flows = [
            test_flow(10, 2.0, CFKind::Fixed),
            test_flow(10, 100.0, CFKind::Amortization),
        ];
        let gilt = Hooks {
            ex_days: 3,
            ..Hooks::default()
        };
        let window = |start: u8, end: u8| {
            let day = |d| Date::from_calendar_date(2025, Month::January, d).expect("day");
            collect_cashflows_from_flows(
                &flows,
                &finstack_quant_core::market_data::context::MarketContext::new(),
                (Excluded(day(start)), Included(day(end))),
                Currency::USD,
                &gilt,
            )
            .expect("collect")
            .total
            .amount()
        };
        assert_eq!(
            window(1, 7),
            2.0,
            "window ending on the ex-date holds the coupon"
        );
        assert_eq!(window(7, 9), 0.0, "window opening on the ex-date does not");
        assert_eq!(
            window(7, 10),
            100.0,
            "payment window holds only the principal"
        );
        assert_eq!(
            window(1, 10),
            102.0,
            "a window spanning both counts each once"
        );
    }
}
