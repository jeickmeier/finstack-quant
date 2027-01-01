//! Settlement and target amounts shared by structured-credit price and spread metrics.

use super::pricing::accrued_at;
use crate::structured_credit::{StructuredCredit, TrancheCashflows};
use finstack_quant_core::cashflow::CashFlow;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::money::Money;
use finstack_quant_core::{Error, Result};
use finstack_quant_valuations_core::metrics::{MetricContext, price_per_100};

pub(crate) fn settlement_date(deal: &StructuredCredit, as_of: Date) -> Result<Date> {
    let settlement = deal.quote_settlement_date.unwrap_or(as_of);
    if settlement < as_of || settlement < deal.closing_date {
        return Err(Error::Validation(
            "structured-credit quote settlement cannot precede valuation or closing".into(),
        ));
    }
    Ok(settlement)
}

/// One buyer entitlement date and clean/dirty conversion on the CURRENT-face
/// quote basis (`notional` is the face the buyer receives at settlement,
/// never the original face).
///
/// Cash dated on or before settlement belongs to the seller, so the price
/// excludes it (`model_dirty` discounts only later flows). The face the
/// price is quoted on matches that cash basis: the projection's opening
/// balance (`Tranche.current_balance`) moved by every principal event
/// (repayment, write-down, PIK, draw) dated on or before settlement. A
/// seasoned note valued on a payment date is therefore quoted on its
/// post-payment face.
pub(crate) struct SettlementQuote {
    pub(crate) settlement: Date,
    pub(crate) notional: f64,
    pub(crate) accrued: f64,
}

impl SettlementQuote {
    /// `opening_face` is the balance the projection starts from.
    pub(crate) fn for_tranche(
        deal: &StructuredCredit,
        as_of: Date,
        opening_face: f64,
        cashflows: &TrancheCashflows,
    ) -> Result<Self> {
        let settlement = settlement_date(deal, as_of)?;
        let accrued = cashflows
            .accrual_periods
            .iter()
            .try_fold(0.0, |sum, period| {
                Ok::<_, Error>(sum + period.accrued(settlement)?)
            })?;
        let notional = face_at_settlement(opening_face, &cashflows.detailed_flows, settlement);
        Self::new(settlement, notional, accrued)
    }

    pub(crate) fn from_context(context: &mut MetricContext) -> Result<Self> {
        let settlement = settlement_date(
            crate::structured_credit::metrics::metric_deal(context)?,
            context.as_of,
        )?;
        let opening_face = context
            .notional
            .ok_or_else(|| {
                Error::Validation("structured-credit quote requires the current face".into())
            })?
            .amount();
        let flows = context.tagged_cashflows.as_deref().ok_or_else(|| {
            Error::Validation(
                "structured-credit quote requires the projected principal events".into(),
            )
        })?;
        let notional = face_at_settlement(opening_face, flows, settlement);
        let accrued = accrued_at(context, settlement)?;
        Self::new(settlement, notional, accrued)
    }

    fn new(settlement: Date, notional: f64, accrued: f64) -> Result<Self> {
        if !notional.is_finite() || notional < 0.0 || !accrued.is_finite() {
            return Err(Error::Validation("structured-credit quote requires a finite non-negative current face and finite accrued interest".into()));
        }
        Ok(Self {
            settlement,
            notional,
            accrued,
        })
    }

    pub(crate) fn clean_target(&self, clean_price_pct: f64) -> Result<f64> {
        if self.notional <= 0.0 {
            return Err(Error::Validation(
                "structured-credit clean quote requires positive current face".into(),
            ));
        }
        if !clean_price_pct.is_finite() || clean_price_pct <= 0.0 {
            return Err(Error::Validation(
                "structured-credit clean quote must be finite and positive".into(),
            ));
        }
        self.dirty_target(clean_price_pct / 100.0 * self.notional + self.accrued)
    }

    pub(crate) fn dirty_target(&self, dirty_currency: f64) -> Result<f64> {
        if !dirty_currency.is_finite() || dirty_currency <= 0.0 {
            return Err(Error::Validation(
                "structured-credit dirty quote target must be finite and positive".into(),
            ));
        }
        Ok(dirty_currency)
    }

    pub(crate) fn external_target(&self, deal: &StructuredCredit) -> Result<Option<f64>> {
        let quotes = &deal.instrument_pricing_overrides.market_quotes;
        quotes.validate().map_err(|error| {
            Error::Validation(format!("structured-credit price quote: {error}"))
        })?;
        if let Some(dirty) = quotes.quoted_dirty_price_currency {
            self.dirty_target(dirty).map(Some)
        } else {
            quotes
                .quoted_clean_price_pct
                .map(|clean| self.clean_target(clean))
                .transpose()
        }
    }

    pub(crate) fn model_dirty_for_deal(
        &self,
        deal: &StructuredCredit,
        flows: &[(Date, Money)],
        curve: &DiscountCurve,
    ) -> Result<f64> {
        model_dirty_with_cut(
            self.settlement,
            flows,
            curve,
            deal.include_same_day_cashflows,
        )
    }

    pub(crate) fn entitled_flows(
        &self,
        deal: &StructuredCredit,
        flows: &[(Date, Money)],
    ) -> Vec<(Date, Money)> {
        flows
            .iter()
            .filter(|(date, _)| {
                if deal.include_same_day_cashflows {
                    *date >= self.settlement
                } else {
                    *date > self.settlement
                }
            })
            .copied()
            .collect()
    }

    /// Clean settlement quote per 100 of current face.
    pub(crate) fn clean_price(&self, dirty_currency: f64) -> Result<f64> {
        price_per_100(dirty_currency - self.accrued, self.notional)
    }

    /// Dirty settlement quote per 100 of current face.
    pub(crate) fn dirty_price(&self, dirty_currency: f64) -> Result<f64> {
        price_per_100(dirty_currency, self.notional)
    }
}

/// The face outstanding once every principal event dated on or before
/// `settlement` has settled: `opening_face` plus the signed principal deltas
/// (negative for repayments and write-downs, positive for PIK and draws).
pub(crate) fn face_at_settlement(opening_face: f64, flows: &[CashFlow], settlement: Date) -> f64 {
    let settled: f64 = flows
        .iter()
        .filter(|flow| {
            flow.get_balance_date()
                .is_some_and(|date| date <= settlement)
        })
        .filter_map(CashFlow::get_principal_delta)
        .map(|delta| delta.amount())
        .sum();
    (opening_face + settled).max(0.0)
}

pub(crate) fn model_dirty_with_cut(
    settlement: Date,
    flows: &[(Date, Money)],
    curve: &DiscountCurve,
    include_same_day: bool,
) -> Result<f64> {
    flows
        .iter()
        .filter(|(date, _)| {
            if include_same_day {
                *date >= settlement
            } else {
                *date > settlement
            }
        })
        .try_fold(0.0, |pv, (date, amount)| {
            let df = if *date == settlement {
                1.0
            } else {
                curve.df_between_dates(settlement, *date)?
            };
            Ok(pv + amount.amount() * df)
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::date;

    #[test]
    fn clean_quote_and_dirty_cash_cross_the_signed_accrual_once() {
        let settlement = date!(2026 - 07 - 01);
        let quote = SettlementQuote::new(settlement, 80.0, 1.5).unwrap();
        let dirty = quote.clean_target(97.5).unwrap();
        assert_eq!(dirty, 79.5);
        assert_eq!(dirty - quote.accrued, 78.0);
        assert_eq!(quote.dirty_price(dirty).unwrap(), 99.375);
        let ex = SettlementQuote::new(settlement, 80.0, -1.5).unwrap();
        assert_eq!(ex.clean_target(97.5).unwrap(), 76.5);
        let paid_down = SettlementQuote::new(settlement, 0.0, 1.5).unwrap();
        assert!(paid_down.clean_target(97.5).is_err());
        assert!(paid_down.dirty_price(1.5).is_err());
        assert!(paid_down.clean_price(1.5).is_err());
        assert_eq!(paid_down.dirty_target(1.5).unwrap(), 1.5);
    }
}
