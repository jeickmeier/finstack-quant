//! WAL (Weighted Average Life) calculator for structured credit.

use crate::structured_credit::types::TrancheCashflows;
use finstack_quant_cashflows::aggregation::repayment_life;
use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};

/// ACT/365F weighted average time until the tranche receives its future principal.
/// A retired tranche with no remaining repayments has zero years remaining.
///
/// # Arguments
///
/// * `cashflows` - The waterfall's nonnegative principal payments and final stock
///   in the tranche currency. Funding, interest and write-downs are excluded.
/// * `as_of` - Valuation date. Only principal cash payments strictly after this date
///   enter the weighted average.
///
/// # Errors
///
/// Returns an error on an invalid repayment weight or currency, or when the
/// waterfall projects a remaining balance but no future principal receipts.
pub fn calculate_tranche_wal(cashflows: &TrancheCashflows, as_of: Date) -> Result<f64> {
    match future_repayment_life(cashflows, as_of)? {
        Some(years) => Ok(years),
        None if cashflows.final_balance.amount_decimal().is_zero() => Ok(0.0),
        None => Err(finstack_quant_core::Error::Validation(
            "tranche WAL has no future principal repayment for its remaining balance".into(),
        )),
    }
}

pub(crate) fn future_repayment_life(
    cashflows: &TrancheCashflows,
    as_of: Date,
) -> Result<Option<f64>> {
    repayment_life(
        cashflows.principal_flows.iter().copied(),
        as_of,
        cashflows.final_balance.currency(),
        false,
    )
}

pub(crate) struct WalCalculator;

impl MetricCalculator for WalCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        if let Some(details) = context.ext::<TrancheCashflows>() {
            return calculate_tranche_wal(details, context.as_of);
        }

        if let Some(flows) = context.tagged_cashflows.as_ref() {
            let repayments = flows
                .iter()
                .filter(|flow| flow.get_kind().is_repayment_like())
                .filter_map(|flow| {
                    let delta = flow.get_principal_delta()?;
                    delta
                        .amount_decimal()
                        .is_sign_negative()
                        .then(|| (flow.get_date(), delta.checked_neg()))
                });
            return repayment_life(
                repayments,
                context.as_of,
                context.base_value.currency(),
                false,
            )?
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(
                    "tranche WAL has no future tagged principal repayments".into(),
                )
            });
        }

        // WAL is defined on principal flows only. Aggregate positive flows
        // (interest + principal, undifferentiated) would silently produce a
        // wrong average life, so error instead of degrading.
        Err(finstack_quant_core::Error::from(
            finstack_quant_core::InputError::NotFound {
                id: "detailed_tranche_cashflows or tagged_cashflows (WAL requires \
                     principal-classified flows)"
                    .to_string(),
            },
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::cashflow::{CFKind, CashFlowParams};
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::money::Money;
    use finstack_quant_core::types::Attributes;
    use finstack_quant_valuations_core::instruments::Instrument;
    use finstack_quant_valuations_core::pricer::InstrumentType;
    use std::sync::Arc;
    use time::Month;

    #[derive(Clone, Debug)]
    struct DummyInstrument {
        attrs: Attributes,
    }

    finstack_quant_valuations_core::impl_empty_cashflow_provider!(
        DummyInstrument,
        finstack_quant_cashflows::builder::CashflowRepresentation::NoResidual
    );

    impl Instrument for DummyInstrument {
        fn includes_valuation_date_cashflows(&self) -> bool {
            true
        }
        /// Test mock: reads no market data.
        fn market_dependencies(
            &self,
        ) -> finstack_quant_core::Result<
            finstack_quant_valuations_core::instruments::MarketDependencies,
        > {
            Ok(finstack_quant_valuations_core::instruments::MarketDependencies::new())
        }

        fn id(&self) -> &str {
            "dummy"
        }

        fn key(&self) -> InstrumentType {
            InstrumentType::StructuredCredit
        }

        fn base_value(
            &self,
            _ctx: &MarketContext,
            _as_of: Date,
        ) -> finstack_quant_core::Result<Money> {
            Ok(Money::from((0_i64, Currency::USD)))
        }

        fn as_any(&self) -> &dyn std::any::Any {
            self
        }

        fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
            self
        }

        fn attributes(&self) -> &Attributes {
            &self.attrs
        }

        fn attributes_mut(&mut self) -> &mut Attributes {
            &mut self.attrs
        }

        fn clone_box(&self) -> Box<dyn Instrument> {
            Box::new(self.clone())
        }
    }

    #[test]
    fn wal_uses_tagged_principal_flows_only() {
        let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
        let instrument = Arc::new(DummyInstrument {
            attrs: Attributes::new(),
        }) as Arc<dyn Instrument>;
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
                .with_principal_delta(draw)
                .with_principal_date(maturity)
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
                .with_principal_delta(Money::from((-80_i64, Currency::USD)))
                .with_principal_date(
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
                .with_principal_delta(cash.checked_neg())
                .with_principal_date(
                    Date::from_calendar_date(2027, Month::January, 1).expect("valid date"),
                )
                .build()
                .expect("valid cashflow")
            },
        ]);

        let wal = WalCalculator.calculate(&mut context).expect("wal");
        let expected = (80.0 * 1.0 + 50.0 * 2.0) / 130.0;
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
        let instrument = Arc::new(DummyInstrument {
            attrs: Attributes::new(),
        }) as Arc<dyn Instrument>;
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
                .with_principal_delta(cash.checked_neg())
                .with_principal_date(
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
            .with_principal_delta(Money::from((-500_i64, Currency::USD)))
            .with_principal_date(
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
