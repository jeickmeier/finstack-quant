//! Weight risk calculator for baskets.
//!
//! Computes sensitivity to weight changes for each constituent.
//! For each constituent, bumps its weight by 1bp and adjusts other weights
//! proportionally to preserve the original total weight, then measures the
//! impact on basket PV.
//!
//! # Formula
//! ```text
//! WeightRisk_i = Notional * bump_size * (mark_i - sum_{j != i}(w_j * mark_j) / sum_{j != i}(w_j))
//! ```
//! Where `bump_size` is 1bp (`0.0001`) change in weight.

use super::super::pricer::marked_constituent;
use crate::instruments::basket::Basket;
use crate::metrics::{MetricCalculator, MetricContext, MetricId};
use finstack_quant_core::{Result, money::Money};

/// Standard weight bump: 1bp (0.0001)
const WEIGHT_BUMP: f64 = 0.0001;

/// Weight risk calculator for baskets.
pub(crate) struct WeightRiskCalculator;

impl MetricCalculator for WeightRiskCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let basket: &Basket = context.instrument_as()?;
        basket.validate()?;

        let weights: Vec<f64> = basket
            .constituents
            .iter()
            .map(|c| match c.sizing {
                super::super::types::ConstituentSizing::Weight(w) => Ok(w),
                super::super::types::ConstituentSizing::Units(_) => {
                    Err(finstack_quant_core::Error::Validation(
                        "WeightRisk requires weight-based constituents; explicit units do not define a financed weight direction".into(),
                    ))
                }
            })
            .collect::<Result<Vec<_>>>()?;

        let total_weight: f64 = weights.iter().sum();
        for (constituent, &weight) in basket.constituents.iter().zip(&weights) {
            let total_other_weight = total_weight - weight;
            let donor_remaining = total_other_weight - WEIGHT_BUMP;
            if total_other_weight == 0.0
                || !donor_remaining.is_finite()
                || (donor_remaining / total_other_weight) <= 0.0
            {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "WeightRisk cannot fund a {WEIGHT_BUMP} reallocation into '{}' from the other weights without zeroing or reversing donor weights",
                    constituent.id
                )));
            }
        }

        let as_of = context.as_of;
        let marks: Vec<Money> = basket
            .constituents
            .iter()
            .map(|constituent| {
                marked_constituent(basket, constituent, context.curves.as_ref(), as_of)
            })
            .collect::<Result<Vec<_>>>()?;

        let total_weighted_mark: f64 = weights
            .iter()
            .zip(&marks)
            .map(|(&weight, mark)| weight * mark.amount())
            .sum();
        let unit_count = basket.unit_count;

        let mut series: Vec<(String, f64)> = Vec::with_capacity(basket.constituents.len());

        for ((constituent, &weight), mark) in basket.constituents.iter().zip(&weights).zip(&marks) {
            let total_other_weight = total_weight - weight;
            let mark_amount = mark.amount();
            let other_weighted_mark = total_weighted_mark - weight * mark_amount;
            // Bumping w_i by WEIGHT_BUMP and scaling w_{j != i} by
            // (total_other_weight - WEIGHT_BUMP) / total_other_weight shifts NAV by
            // WEIGHT_BUMP * (mark_i - other_weighted_mark / total_other_weight);
            // fixed accrued expenses cancel out.
            let risk =
                unit_count * WEIGHT_BUMP * (mark_amount - other_weighted_mark / total_other_weight);

            series.push((constituent.id.clone(), risk));
        }

        context.store_bucketed_series(MetricId::WeightRisk, series)?;

        // Separate reallocation directions are not summed into a scalar total_risk;
        // read per-direction sensitivities from `weight_risk::<constituent_id>`.
        Ok(0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::instruments::Instrument;
    use crate::instruments::basket::{
        BasketAssetType, BasketConstituent, BasketExpense, BasketPricingConfig,
        ConstituentReference,
    };
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_core::types::{Attributes, InstrumentId, PriceId};
    use std::sync::Arc;

    #[test]
    fn linear_weight_risk_matches_funded_transfer_values() {
        let constituents = vec![
            BasketConstituent {
                id: "AAPL".to_string(),
                reference: ConstituentReference::MarketData {
                    price_id: PriceId::new("AAPL"),
                    asset_type: BasketAssetType::Equity,
                },
                sizing: crate::instruments::basket::ConstituentSizing::Weight(0.5),
                ticker: Some("AAPL".to_string()),
            },
            BasketConstituent {
                id: "MSFT".to_string(),
                reference: ConstituentReference::MarketData {
                    price_id: PriceId::new("MSFT"),
                    asset_type: BasketAssetType::Equity,
                },
                sizing: crate::instruments::basket::ConstituentSizing::Weight(0.3),
                ticker: Some("MSFT".to_string()),
            },
            BasketConstituent {
                id: "GOOGL".to_string(),
                reference: ConstituentReference::MarketData {
                    price_id: PriceId::new("GOOGL"),
                    asset_type: BasketAssetType::Equity,
                },
                sizing: crate::instruments::basket::ConstituentSizing::Weight(0.2),
                ticker: Some("GOOGL".to_string()),
            },
        ];

        let basket = Basket::builder()
            .id(InstrumentId::new("BASKET-3"))
            .constituents(constituents)
            .expense(BasketExpense::Accrued {
                amount: Money::new(2.5, Currency::USD).expect("valid expense"),
            })
            .reporting_currency(Currency::USD)
            .unit_count(100_000.0)
            .attributes(Attributes::new())
            .pricing_config(BasketPricingConfig::default())
            .build()
            .expect("valid basket");

        let market = Arc::new(
            MarketContext::new()
                .insert_price(
                    "AAPL",
                    MarketScalar::price(Money::new(150.0, Currency::USD).expect("valid money")),
                )
                .insert_price(
                    "MSFT",
                    MarketScalar::price(Money::new(300.0, Currency::USD).expect("valid money")),
                )
                .insert_price(
                    "GOOGL",
                    MarketScalar::price(Money::new(2800.0, Currency::USD).expect("valid money")),
                ),
        );
        let as_of = time::macros::date!(2025 - 01 - 01);
        let base_pv = basket.value(market.as_ref(), as_of).expect("base pv");

        let mut context = MetricContext::new(
            Arc::new(basket),
            market,
            as_of,
            base_pv,
            MetricContext::default_config(),
        );
        let total_risk = WeightRiskCalculator
            .calculate(&mut context)
            .expect("weight risk");

        // USD NAV changes for a funded 1 bp weight transfer, evaluated
        // offline from the three quoted marks. Fixed expenses cancel.
        for (id, expected) in [
            ("AAPL", -11_500.0),
            ("MSFT", -6_071.428_571_428_572),
            ("GOOGL", 25_937.5),
        ] {
            let actual = context.computed[&MetricId::composite(&MetricId::WeightRisk, &[id])];
            assert!(
                (actual - expected).abs() < 1e-6,
                "{id}: {actual} vs {expected}"
            );
        }
        assert_eq!(total_risk, 0.0);
    }

    #[test]
    fn weight_risk_rejects_donor_sign_reversal() {
        let constituents = vec![
            BasketConstituent {
                id: "LONG".to_string(),
                reference: ConstituentReference::MarketData {
                    price_id: PriceId::new("AAPL"),
                    asset_type: BasketAssetType::Equity,
                },
                sizing: crate::instruments::basket::ConstituentSizing::Weight(1.0),
                ticker: Some("AAPL".to_string()),
            },
            BasketConstituent {
                id: "TINY-DONOR".to_string(),
                reference: ConstituentReference::MarketData {
                    price_id: PriceId::new("MSFT"),
                    asset_type: BasketAssetType::Equity,
                },
                sizing: crate::instruments::basket::ConstituentSizing::Weight(0.000_05), // Less than WEIGHT_BUMP = 0.0001 -> donor reverses sign.
                ticker: Some("MSFT".to_string()),
            },
        ];
        let basket = Basket::builder()
            .id(InstrumentId::new("BASKET-REVERSAL"))
            .constituents(constituents)
            .expense(BasketExpense::None)
            .reporting_currency(Currency::USD)
            .unit_count(1_000.0)
            .attributes(Attributes::new())
            .pricing_config(BasketPricingConfig::default())
            .build()
            .expect("valid basket");
        let market = Arc::new(
            MarketContext::new()
                .insert_price(
                    "AAPL",
                    MarketScalar::price(Money::new(100.0, Currency::USD).expect("money")),
                )
                .insert_price(
                    "MSFT",
                    MarketScalar::price(Money::new(200.0, Currency::USD).expect("money")),
                ),
        );
        let as_of = time::macros::date!(2025 - 01 - 01);
        let base_pv = basket.value(market.as_ref(), as_of).expect("base pv");
        let mut context = MetricContext::new(
            Arc::new(basket),
            market,
            as_of,
            base_pv,
            MetricContext::default_config(),
        );
        let err = WeightRiskCalculator
            .calculate(&mut context)
            .expect_err("donor sign reversal must be rejected");
        assert!(err.to_string().contains("reversing"), "{err}");
    }
}
