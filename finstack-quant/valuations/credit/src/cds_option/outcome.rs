//! Confirmed outcomes replace diffusion pricing when the option is no longer live.
use super::CdsOption;
use crate::{cds::CreditDefaultSwap, cds_index::CdsIndex};
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::{context::MarketContext, traits::Discounting};
use finstack_quant_core::money::Money;
use finstack_quant_core::{Error, Result};
use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions, SettlementType};
use finstack_quant_valuations_core::metrics::{MetricContext, MetricId};

/// Authoritative exercise or earlier default status for a CDS option.
/// Cash is signed to the holder and still owed on the contractual exercise
/// payment date. Use settled or transferred status after rights leave the option.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub enum CdsOptionOutcome {
    /// Expired without exercise.
    Expired,
    /// Exercise cash was paid in full.
    Settled,
    /// Delivery and related rights are now booked outside this option.
    Transferred,
    /// Confirmed earlier default terminated a single-name option.
    KnockedOut {
        /// Effective date of the covered credit event.
        #[schemars(with = "finstack_quant_core::wire::DateWire")]
        effective: Date,
    },
    /// Front-end cash following a confirmed single-name default.
    DefaultCash {
        /// Effective date of the covered credit event.
        #[schemars(with = "finstack_quant_core::wire::DateWire")]
        effective: Date,
        /// Actual signed holder entitlement in the notional currency.
        amount: Money,
    },
    /// Exercised cash settlement.
    Cash {
        /// Actual signed holder entitlement in the notional currency.
        amount: Money,
    },
    /// Physical exercise with single-name delivery still held by the option.
    Delivery {
        /// Delivered trade, excluding separate option exercise cash.
        cds: Box<CreditDefaultSwap>,
        /// Signed holder exercise cash in the notional currency.
        amount: Money,
    },
    /// Physical exercise with index delivery still held by the option.
    IndexDelivery {
        /// Delivered index, excluding separate option exercise cash.
        index: Box<CdsIndex>,
        /// Signed holder exercise cash in the notional currency.
        amount: Money,
    },
}

impl CdsOptionOutcome {
    pub(super) fn delivered(&self) -> Option<&dyn Instrument> {
        match self {
            Self::Delivery { cds, .. } => Some(cds.as_ref()),
            Self::IndexDelivery { index, .. } => Some(index.as_ref()),
            _ => None,
        }
    }

    pub(super) fn cash(&self) -> Option<Money> {
        match self {
            Self::Cash { amount }
            | Self::DefaultCash { amount, .. }
            | Self::Delivery { amount, .. }
            | Self::IndexDelivery { amount, .. } => Some(*amount),
            _ => None,
        }
    }

    pub(super) fn validate(&self, option: &CdsOption) -> Result<()> {
        let physical = option.settlement == SettlementType::Physical;
        let side = match option.option_type {
            finstack_quant_models::types::OptionType::Call => {
                finstack_quant_valuations_core::instruments::PayReceive::Pay
            }
            finstack_quant_models::types::OptionType::Put => {
                finstack_quant_valuations_core::instruments::PayReceive::Receive
            }
        };
        let valid = match self {
            Self::Expired => true,
            Self::Settled | Self::Cash { .. } => !physical,
            Self::Transferred => physical,
            Self::KnockedOut { effective } => {
                !option.underlying_is_index && option.knockout && *effective <= option.expiry
            }
            Self::DefaultCash { effective, .. } => {
                !option.underlying_is_index && !option.knockout && *effective <= option.expiry
            }
            Self::Delivery { cds, .. } => {
                physical
                    && !option.underlying_is_index
                    && cds.side == side
                    && cds.premium_leg.coupon_bp == option.effective_coupon_bp()?
                    && cds.premium_leg.discount_curve_id == option.discount_curve_id
                    && cds.notional == option.notional
                    && cds.upfront.is_none()
                    && cds.premium_leg.end == option.underlying_maturity
                    && cds.protection_leg.credit_curve_id == option.credit_curve_id
            }
            Self::IndexDelivery { index, .. } => {
                physical
                    && option.underlying_is_index
                    && index.side == side
                    && index.premium_leg.coupon_bp == option.effective_coupon_bp()?
                    && index.premium_leg.discount_curve_id == option.discount_curve_id
                    && index.notional == option.notional
                    && index.upfront.is_none()
                    && index.premium_leg.end == option.underlying_maturity
            }
        };
        if !valid
            || self
                .cash()
                .is_some_and(|amount| amount.currency() != option.notional.currency())
        {
            return Err(Error::Validation(
                "Inconsistent CDS option exercise, delivery or event cash".into(),
            ));
        }
        if let Some(trade) = self.delivered() {
            trade.validate_for_pricing()?;
        }
        Ok(())
    }

    /// Delivery keeps the underlying product's replay conventions and
    /// per-name attribution. Cash alone has no credit sensitivity.
    pub(super) fn delivered_metric(
        &self,
        context: &mut MetricContext,
        metric: MetricId,
    ) -> Result<f64> {
        let Some(trade) = self.delivered() else {
            return Ok(0.0);
        };
        let mut options = PricingOptions::default().with_config(context.get_config());
        options.recalibration_provider = context.get_recalibration_provider();
        let result = trade
            .price_with_metrics(
                &context.curves,
                context.as_of,
                std::slice::from_ref(&metric),
                options,
            )
            .map_err(|err| Error::Validation(format!("Delivered CDS risk failed: {err}")))?;
        for (key, value) in result.get_measures() {
            if key.decode_components(&metric).is_some() {
                *context.computed.entry(key.clone()).or_default() += value;
            }
        }
        result
            .metric(metric)
            .ok_or_else(|| Error::Validation("Delivered CDS risk is unavailable".into()))
    }

    pub(super) fn value_raw(
        &self,
        option: &CdsOption,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<f64> {
        self.validate(option)?;
        let due = option.exercise_settlement_date.unwrap_or(option.expiry);
        let effective = match self {
            Self::DefaultCash { effective, .. } | Self::KnockedOut { effective } => *effective,
            Self::Settled => due,
            _ => option.expiry,
        };
        if as_of < effective {
            return Err(Error::Validation(
                "CDS option outcome is not yet effective at valuation close".into(),
            ));
        }
        let mut value = 0.0;
        if let Some(amount) = self.cash() {
            if due < as_of {
                return Err(Error::Validation(
                    "CDS option exercise cash is overdue and unresolved".into(),
                ));
            }
            value = amount.amount();
            if due > as_of && value != 0.0 {
                value *= market
                    .get_discount(&option.discount_curve_id)?
                    .df_between_dates(as_of, due)?;
            }
        }
        if let Some(trade) = self.delivered() {
            value += trade.value_raw(market, as_of)?;
        }
        Ok(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
    use time::macros::date;

    #[test]
    fn physical_exercise_values_delivered_cds_and_cash_once_until_transfer() -> Result<()> {
        let close = date!(2025 - 06 - 20);
        let mut option = CdsOption::example()?;
        option.settlement = SettlementType::Physical;
        option.underlying_maturity = date!(2025 - 09 - 20);
        let mut cds = CreditDefaultSwap::example()?;
        cds.premium_leg.start = close;
        cds.premium_leg.end = date!(2025 - 09 - 20);
        option.outcome = Some(CdsOptionOutcome::Delivery {
            cds: Box::new(cds),
            amount: Money::from((26_000_i64, Currency::USD)),
        });
        let market = MarketContext::new()
            .insert(DiscountCurve::flat(
                "USD-OIS",
                close,
                0.0,
                DayCount::Act365F,
            )?)?
            .insert(HazardCurve::flat(
                "CORP-HAZARD",
                close,
                0.0,
                0.4,
                DayCount::Act365F,
            )?)?;
        // 92 unearned ACT/360 days at 100 bp on USD 10m after the
        // single opening-day rebate. The holder receives USD 26,000.
        let physical = option.value(&market, close)?;
        assert!(
            (physical.amount() - 444.444_444_444_444_46).abs() < 1e-8,
            "{physical:?}"
        );
        option.outcome = Some(CdsOptionOutcome::Transferred);
        assert_eq!(option.value(&MarketContext::new(), close)?.amount(), 0.0);
        Ok(())
    }

    #[test]
    fn prior_knockout_requires_a_covered_single_name_and_known_date() -> Result<()> {
        let mut option = CdsOption::example()?;
        option.knockout = true;
        option.outcome = Some(CdsOptionOutcome::KnockedOut {
            effective: date!(2025 - 04 - 01),
        });
        let empty = MarketContext::new();
        assert!(option.value(&empty, date!(2025 - 03 - 31)).is_err());
        assert_eq!(option.value(&empty, date!(2025 - 04 - 01))?.amount(), 0.0);
        option.knockout = false;
        assert!(option.value(&empty, date!(2025 - 04 - 01)).is_err());
        Ok(())
    }
}
