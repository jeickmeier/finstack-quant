//! Fixed one-percent relative shock to the basket's prepared marks.

use super::super::pricer::marked_constituent;
use super::super::{Basket, ConstituentReference};
use crate::metrics::{MetricCalculator, MetricContext, MetricId};
use finstack_quant_core::Result;
use finstack_quant_core::money::Money;
use std::collections::BTreeMap;

pub(super) struct BasketMarkShockCalculator;

impl MetricCalculator for BasketMarkShockCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let basket = context.instrument_as::<Basket>()?;
        basket.validate()?;
        let zero = Money::from((0_i64, basket.reporting_currency));
        let mut groups = BTreeMap::new();
        let mut total = zero;
        for constituent in &basket.constituents {
            let mark = marked_constituent(basket, constituent, &context.curves, context.as_of)?;
            let shocked = mark.checked_mul_f64(1.01)?;
            if mark != zero && shocked == mark {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "basket mark shock cannot be represented for {}",
                    constituent.id
                )));
            }
            let contribution = shocked
                .checked_sub(mark)?
                .checked_mul_f64(constituent.sizing.amount())?
                .checked_mul_f64(basket.unit_count)?;
            let key = match &constituent.reference {
                ConstituentReference::MarketData { price_id, .. } => {
                    ("price", price_id.to_string())
                }
                ConstituentReference::Instrument(_) => ("instrument", constituent.id.clone()),
            };
            let value = groups.entry(key).or_insert(zero);
            *value = value.checked_add(contribution)?;
            total = total.checked_add(contribution)?;
        }
        for ((kind, id), amount) in groups {
            context.insert_computed(
                MetricId::composite(&MetricId::BasketMarkShock, &[kind, &id]),
                amount.amount(),
            )?;
        }
        Ok(total.amount())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use std::sync::Arc;

    #[test]
    fn basket_mark_shock_rejects_invalid_basket_with_duplicate_constituent_ids() {
        let mut basket = Basket::example().expect("valid example basket");
        basket.constituents[1].id = basket.constituents[0].id.clone();

        let market = Arc::new(
            MarketContext::new()
                .insert_price(
                    "AAPL-SPOT",
                    MarketScalar::price(Money::new(185.0, Currency::USD).expect("valid money")),
                )
                .insert_price(
                    "UST10Y-PRICE",
                    MarketScalar::price(Money::new(98.5, Currency::USD).expect("valid money")),
                ),
        );
        let as_of = time::macros::date!(2025 - 01 - 01);
        let base_pv = Money::from((0_i64, Currency::USD));
        let mut context = MetricContext::new(
            Arc::new(basket),
            market,
            as_of,
            base_pv,
            MetricContext::default_config(),
        );

        let err = BasketMarkShockCalculator
            .calculate(&mut context)
            .expect_err("duplicate constituent IDs must fail validation");
        assert!(
            matches!(err, finstack_quant_core::Error::Validation(ref msg) if msg.contains("duplicate basket constituent id")),
            "unexpected error: {err:?}"
        );
    }
}
