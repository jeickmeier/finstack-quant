//! Expected Loss metric for CDS Index.
//!
//! Calculates the expected loss at maturity for a CDS index using:
//! EL = Notional × PD × LGD
//!
//! For a CDS index, we use the index-level hazard curve and average recovery rate,
//! which represents the expected loss across all constituents assuming equal weighting.

use crate::cds_index::{CdsIndex, IndexPricing};
use finstack_quant_core::Result;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};

/// Expected Loss calculator for CDS Index.
pub(crate) struct ExpectedLossCalculator;

impl MetricCalculator for ExpectedLossCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let index: &CdsIndex = context.instrument_as()?;

        let as_of = context.as_of;

        // If already at/after maturity, no forward expected loss.
        if as_of >= index.premium_leg.end {
            return Ok(0.0);
        }

        let scale = index.index_factor;
        let notional = index.notional.amount() * scale;

        if index.pricing == IndexPricing::Constituents {
            // Defaulted constituents have already been settled and are
            // removed from forward exposure (their notional is captured by
            // `index_factor`). Exclude them from the forward EL and weight
            // surviving names so they sum to 1.
            let active: Vec<_> = index.constituents.iter().filter(|c| !c.defaulted).collect();
            if active.is_empty() {
                return Ok(0.0);
            }
            let sum_w: f64 = active.iter().map(|c| c.weight).sum();
            if sum_w <= 0.0 {
                return Ok(0.0);
            }

            let mut weighted_el = 0.0;
            for constituent in active {
                let hazard = context
                    .curves
                    .get_hazard(constituent.credit.credit_curve_id.as_str())?;
                let default_prob =
                    hazard.conditional_default_prob_on_dates(as_of, index.premium_leg.end)?;
                let lgd = 1.0 - constituent.credit.recovery_rate;
                weighted_el += (constituent.weight / sum_w) * default_prob * lgd;
            }

            return Ok(notional * weighted_el);
        }

        // Index-level expected loss using the index hazard curve and recovery.
        let hazard = context
            .curves
            .get_hazard(index.protection_leg.credit_curve_id.as_str())?;
        let default_prob =
            hazard.conditional_default_prob_on_dates(as_of, index.premium_leg.end)?;
        let lgd = 1.0 - index.protection_leg.recovery_rate;

        Ok(notional * default_prob * lgd)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CreditParams;
    use crate::cds_index::CdsIndexConstituent;
    use finstack_quant_core::dates::{Date, DayCount};
    use finstack_quant_core::market_data::{
        context::MarketContext,
        term_structures::{DiscountCurve, HazardCurve},
    };
    use finstack_quant_valuations_core::instruments::Instrument;
    use finstack_quant_valuations_core::metrics::MetricId;
    use time::macros::date;

    fn expected_loss(index: &CdsIndex, market: &MarketContext, as_of: Date) -> Result<f64> {
        Ok(index
            .price_with_metrics(market, as_of, &[MetricId::ExpectedLoss], Default::default())?
            .metric(MetricId::ExpectedLoss)
            .expect("expected loss metric"))
    }

    fn market() -> MarketContext {
        MarketContext::new()
            .insert(
                DiscountCurve::flat("USD-OIS", date!(2025 - 01 - 01), 0.03, DayCount::Act365F)
                    .expect("discount curve"),
            )
            .expect("insert discount")
    }

    fn hazard(id: &str, rate: f64, recovery: f64) -> HazardCurve {
        HazardCurve::builder(id)
            .base_date(date!(1900 - 01 - 01))
            .knots([(100.0, 7.0), (101.0, rate)])
            .recovery_rate(recovery)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .build()
            .expect("hazard")
    }

    #[test]
    fn expected_loss_single_curve_uses_conditional_pd_and_index_factor() {
        // USD 10m index at 40% recovery. One ACT/365F year of exponential
        // default intensity on the 75% remaining face, or zero after exhaustion.
        for (rate, live) in [
            (0.0, 0.0),
            (0.02, 89_105.970_119_601_14),
            (10.0, 4_499_795.700_316_069),
        ] {
            for (factor, expected) in [(0.0, 0.0), (0.75, live)] {
                let mut index = CdsIndex::example().expect("index");
                index.premium_leg.end = date!(2026 - 01 - 01);
                index.index_factor = factor;
                index.protection_leg.recovery_rate = 0.4;
                let market = market()
                    .insert(hazard(
                        index.protection_leg.credit_curve_id.as_str(),
                        rate,
                        0.4,
                    ))
                    .expect("insert market curve");
                let actual = expected_loss(&index, &market, date!(2025 - 01 - 01)).expect("EL");
                assert!((actual - expected).abs() < 1e-8);
                assert_eq!(
                    expected_loss(&index, &market, date!(2026 - 01 - 01)).expect("matured"),
                    0.0
                );
            }
        }
    }

    #[test]
    fn expected_loss_constituents_preserve_explicit_defaults_and_active_weights() {
        let mut index = CdsIndex::example().expect("index");
        index.premium_leg.end = date!(2026 - 01 - 01);
        index.index_factor = 0.80;
        let mut index = index.with_constituents(vec![
            CdsIndexConstituent::active(CreditParams::new("FIRST", 0.20, "FIRST-HZ"), 0.2),
            CdsIndexConstituent::active(CreditParams::new("SECOND", 0.50, "SECOND-HZ"), 0.6),
            CdsIndexConstituent {
                credit: CreditParams::new("DEFAULTED", 0.40, "MISSING-HZ"),
                weight: 0.2,
                defaulted: true,
            },
        ]);
        let market = market()
            .insert(hazard("FIRST-HZ", 0.02, 0.20))
            .expect("insert market curve")
            .insert(hazard("SECOND-HZ", 0.04, 0.50))
            .expect("insert market curve");
        // Offline ACT/365F one-year exponential losses for USD 2m and USD 6m
        // at 80% and 50% LGD. The remaining USD 2m was already settled.
        let as_of = date!(2025 - 01 - 01);
        let live = expected_loss(&index, &market, as_of).expect("live names");
        assert!((live - 149_313.805_252_222_08).abs() < 1e-8);

        index.index_factor = 0.75;
        let error =
            expected_loss(&index, &market, as_of).expect_err("factor below surviving weights");
        assert!(
            error
                .to_string()
                .contains("is below 1 - sum_defaulted_weights"),
            "{error}"
        );
        for constituent in &mut index.constituents {
            constituent.defaulted = true;
        }
        let error =
            expected_loss(&index, &market, as_of).expect_err("factor above surviving weights");
        assert!(
            error
                .to_string()
                .contains("exceeds 1 - sum_defaulted_weights"),
            "{error}"
        );
        index.index_factor = 0.0;
        assert_eq!(expected_loss(&index, &market, as_of).expect("settled"), 0.0);
    }
}
