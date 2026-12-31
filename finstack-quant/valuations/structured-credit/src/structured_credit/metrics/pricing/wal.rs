//! WAL (Weighted Average Life) calculator for structured credit.

use crate::structured_credit::types::TrancheCashflows;
use finstack_quant_cashflows::aggregation::repayment_life;
use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};

/// ACT/365F life of eligible principal repayments, in years. A cash premium
/// or distribution above par does not increase the weight. No eligible
/// positive repayment gives `None`, including on a retired tranche.
///
/// # Arguments
///
/// * `cashflows` - Waterfall receipts with matching classified principal
///   effects. Funding, fees, interest, capitalization and losses are excluded.
/// * `as_of` - Valuation date. Supplied same-day payments are eligible at zero time.
///
/// # Errors
///
/// Returns an error on mismatched currencies or unclassified principal receipts.
pub fn calculate_tranche_wal(cashflows: &TrancheCashflows, as_of: Date) -> Result<Option<f64>> {
    tranche_repayment_life(cashflows, as_of, true)
}

pub(crate) fn tranche_repayment_life(
    cashflows: &TrancheCashflows,
    as_of: Date,
    include_as_of: bool,
) -> Result<Option<f64>> {
    let currency = cashflows.final_balance.currency();
    cashflows.validate_currency(currency)?;
    let classified = cashflows.detailed_flows.iter().filter(|flow| {
        flow.get_kind().is_repayment_like()
            && flow.get_amount().amount_decimal() > rust_decimal::Decimal::ZERO
    });
    // The waterfall books positive receipts in payment order. Require
    // their paired par effects even for historical payments and sweeps.
    if !classified
        .map(|flow| (flow.get_date(), flow.get_amount()))
        .eq(cashflows
            .principal_flows
            .iter()
            .copied()
            .filter(|(_, amount)| !amount.amount_decimal().is_zero()))
    {
        return Err(finstack_quant_core::Error::Validation(
            "tranche WAL requires matching classified principal receipts".into(),
        ));
    }
    repayment_life(
        repaid_par(&cashflows.detailed_flows),
        as_of,
        currency,
        include_as_of,
    )
}

fn repaid_par(
    flows: &[finstack_quant_core::cashflow::CashFlow],
) -> impl Iterator<Item = (Date, finstack_quant_core::money::Money)> + '_ {
    flows
        .iter()
        .filter(|flow| flow.get_kind().is_repayment_like())
        .filter_map(|flow| {
            let delta = flow.get_principal_delta()?;
            (delta.amount_decimal() < rust_decimal::Decimal::ZERO)
                .then(|| (flow.get_date(), delta.checked_neg()))
        })
}

pub(crate) struct WalCalculator;

impl MetricCalculator for WalCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let life = if let Some(details) = context.ext::<TrancheCashflows>() {
            calculate_tranche_wal(details, context.as_of)?
        } else if let Some(flows) = context.tagged_cashflows.as_ref() {
            repayment_life(
                repaid_par(flows),
                context.as_of,
                context.base_value.currency(),
                true,
            )?
        } else {
            return Err(finstack_quant_core::Error::from(
                finstack_quant_core::InputError::NotFound {
                    id: "detailed_tranche_cashflows or tagged_cashflows (WAL requires principal-classified flows)".into(),
                },
            ));
        };
        life.ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "tranche WAL is unavailable without eligible par repayments".into(),
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::structured_credit::StructuredCredit;
    use finstack_quant_core::cashflow::{CFKind, CashFlowParams};
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::money::Money;
    use std::sync::Arc;
    use time::Month;

    #[test]
    fn wal_uses_tagged_principal_flows_only() {
        let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
        let instrument = Arc::new(StructuredCredit::example().expect("valid deal"));
        let curves = Arc::new(MarketContext::new());
        let base_value = Money::from((0_i64, Currency::USD));

        let mut context = MetricContext::new(
            instrument,
            curves,
            as_of,
            base_value,
            MetricContext::default_config(),
        );
        context.tagged_cashflows = Some(vec![
            {
                let maturity = Date::from_calendar_date(2030, Month::January, 1).expect("date");
                let draw = Money::from((10_000_i64, Currency::USD));
                CashFlowParams::new(
                    maturity,
                    None,
                    draw.checked_neg(),
                    CFKind::Notional,
                    0.0,
                    None,
                )
                .with_principal(draw, maturity)
                .build()
                .expect("valid draw")
            },
            CashFlowParams::new(
                Date::from_calendar_date(2026, Month::January, 1).expect("valid date"),
                None,
                Money::from((10_i64, Currency::USD)),
                CFKind::Fixed,
                0.0,
                None,
            )
            .build()
            .expect("valid cashflow"),
            {
                let cash = Money::from((100_i64, Currency::USD));
                CashFlowParams::new(
                    Date::from_calendar_date(2026, Month::January, 1).expect("valid date"),
                    None,
                    cash,
                    CFKind::Amortization,
                    0.0,
                    None,
                )
                .with_principal(
                    Money::from((-80_i64, Currency::USD)),
                    Date::from_calendar_date(2025, Month::December, 29).expect("valid date"),
                )
                .build()
                .expect("valid cashflow")
            },
            {
                let cash = Money::from((50_i64, Currency::USD));
                CashFlowParams::new(
                    Date::from_calendar_date(2027, Month::January, 1).expect("valid date"),
                    None,
                    cash,
                    CFKind::PrePayment,
                    0.0,
                    None,
                )
                .with_principal(
                    cash.checked_neg(),
                    Date::from_calendar_date(2027, Month::January, 1).expect("valid date"),
                )
                .build()
                .expect("valid cashflow")
            },
        ]);

        let wal = WalCalculator.calculate(&mut context).expect("wal");
        // Hand-weighted payment times in years for 80 and 50 of principal.
        let expected = 1.384_615_384_615_384_6;
        assert!(
            (wal - expected).abs() < 1e-9,
            "wal={wal}, expected={expected}"
        );
    }

    /// Write-downs are losses, not principal repayments: the tagged-cashflow
    /// fallback must ignore `DefaultedNotional` flows so it matches the
    /// primary `principal_flows` path (which never contains write-downs).
    #[test]
    fn wal_fallback_excludes_writedowns() {
        let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
        let instrument = Arc::new(StructuredCredit::example().expect("valid deal"));
        let curves = Arc::new(MarketContext::new());
        let base_value = Money::from((0_i64, Currency::USD));

        let mut context = MetricContext::new(
            instrument,
            curves,
            as_of,
            base_value,
            MetricContext::default_config(),
        );
        context.tagged_cashflows = Some(vec![
            {
                let cash = Money::from((100_i64, Currency::USD));
                CashFlowParams::new(
                    Date::from_calendar_date(2026, Month::January, 1).expect("valid date"),
                    None,
                    cash,
                    CFKind::Amortization,
                    0.0,
                    None,
                )
                .with_principal(
                    cash.checked_neg(),
                    Date::from_calendar_date(2026, Month::January, 1).expect("valid date"),
                )
                .build()
                .expect("valid cashflow")
            },
            // A large write-down much later: if counted as principal it would
            // drag WAL far above 1y.
            // A noncash write-down: zero cash, explicit balance decrease.
            CashFlowParams::new(
                Date::from_calendar_date(2030, Month::January, 1).expect("valid date"),
                None,
                Money::zero(Currency::USD),
                CFKind::DefaultedNotional,
                0.0,
                None,
            )
            .with_principal(
                Money::from((-500_i64, Currency::USD)),
                Date::from_calendar_date(2030, Month::January, 1).expect("valid date"),
            )
            .build()
            .expect("valid cashflow"),
        ]);

        let wal = WalCalculator.calculate(&mut context).expect("wal");
        assert!(
            (wal - 1.0).abs() < 1e-2,
            "wal={wal}: write-down must not be weighted as principal"
        );
    }
}
