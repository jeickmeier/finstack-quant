//! What the immediate default of one name does to a CDS index position.
//!
//! The name's slice is a single-name CDS and follows the single-name
//! definitions: `jump_to_default` is its default settlement less the dirty PV
//! its default ends, and `default_payout` is its gross `(1 - R) × notional`.
//! The other names, and any booked upfront, are unchanged.
//!
//! - **Constituent pricing.** Each surviving name has its own value under
//!   `jump_to_default::<reference entity>` (and `default_payout::...`). The
//!   scalar is their average, each name counted once: the expected jump if
//!   every name were equally likely to be the next default. Two surviving
//!   constituents with one reference entity are an error.
//! - **Single-curve pricing.** The surviving names are anonymous and hold
//!   equal slices, so the scalar is the value for every one of them.
//!   `num_constituents`, the original pool size, is required.
//!
//! One name keeps its original notional however many others have defaulted:
//! `index_factor` is applied once, by the pricer's slices.
//!
//! USD 10m of a 125-name index at 40% recovery pays 48,000 on one default.

use crate::cds::pricing::{default_payout, jump_to_default};
use crate::cds_index::CdsIndex;
use crate::cds_index::pricer::per_name;
use finstack_quant_core::Result;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext, MetricId};

/// `jump_to_default` of a CDS index, on average and by constituent.
pub(crate) struct JumpToDefaultCalculator;

impl MetricCalculator for JumpToDefaultCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let index: &CdsIndex = context.instrument_as()?;
        let as_of = context.as_of;
        let jumps = per_name(index, &context.curves, as_of, |cds, disc, surv| {
            jump_to_default(cds, disc, surv, as_of)
        })?;
        Ok(jumps.publish(context, &MetricId::JumpToDefault))
    }
}

/// `default_payout` of a CDS index, on average and by constituent.
pub(crate) struct DefaultPayoutCalculator;

impl MetricCalculator for DefaultPayoutCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let index: &CdsIndex = context.instrument_as()?;
        let as_of = context.as_of;
        let payouts = per_name(index, &context.curves, as_of, |cds, _, _| {
            Ok(default_payout(cds, as_of))
        })?;
        Ok(payouts.publish(context, &MetricId::DefaultPayout))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CreditParams;
    use crate::cds_index::{CdsIndexConstituent, CdsIndexSettlement, IndexEvent, IndexEventCash};
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{Date, DayCount};
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
    use finstack_quant_core::money::Money;
    use finstack_quant_valuations_core::instruments::{Instrument, PayReceive};
    use finstack_quant_valuations_core::results::ValuationResult;
    use rust_decimal::Decimal;
    use time::macros::date;

    // USD 10m at 100 bp, valued on 15 August 2025 with 217 days of premium
    // left to 20 March 2026 inclusive. With no rates and no hazard a default
    // is worth its gross payment plus the premium no longer owed, so per unit
    // of slice notional the buyer jumps by (1 - R) + 1% × 217 / 360
    // = (1 - R) + 0.006027777...
    const AS_OF: Date = date!(2025 - 08 - 15);

    fn index() -> CdsIndex {
        let mut index = CdsIndex::example().expect("example");
        index.settlement = Some(CdsIndexSettlement {
            as_of: AS_OF,
            events: vec![],
            earned: vec![],
        });
        index.premium_leg.start = date!(2025 - 03 - 20);
        index.premium_leg.end = date!(2026 - 03 - 20);
        index.premium_leg.coupon_bp = Decimal::from(100);
        index
    }

    fn market() -> MarketContext {
        let hazard = |id: &str, recovery| {
            HazardCurve::builder(id)
                .base_date(AS_OF)
                .day_count(DayCount::Act365F)
                .knots([(1.0, 0.0), (10.0, 0.0)])
                .recovery_rate(recovery)
                .build()
                .expect("hazard curve")
        };
        MarketContext::new()
            .insert(
                DiscountCurve::flat("USD-OIS", AS_OF, 0.0, DayCount::Act365F)
                    .expect("discount curve"),
            )
            .and_then(|m| m.insert(hazard("CDX.NA.IG.HAZARD", 0.4)))
            .and_then(|m| m.insert(hazard("SHARED-HZ", 0.4)))
            .and_then(|m| m.insert(hazard("OTHER-HZ", 0.7)))
            .expect("market")
    }

    fn metrics(index: &CdsIndex, as_of: Date) -> Result<ValuationResult> {
        Ok(index.price_with_metrics(
            &market(),
            as_of,
            &[MetricId::JumpToDefault, MetricId::DefaultPayout],
            Default::default(),
        )?)
    }

    fn assert_measure(result: &ValuationResult, key: &str, expected: f64) {
        let actual = result.get_measures()[key];
        assert!((actual - expected).abs() < 1e-6, "{key}: {actual}");
    }

    #[test]
    fn single_curve_names_share_equal_slices_at_any_factor() {
        for factor in [1.0, 0.92] {
            // 80,000 per name: 48,000 of loss and 482.22 of premium.
            let mut index = index().with_index_factor(factor);
            let result = metrics(&index, AS_OF).expect("buyer metrics");
            assert_measure(&result, "jump_to_default", 48_482.222_222_222_22);
            assert_measure(&result, "default_payout", 48_000.0);
            index.side = PayReceive::Receive;
            let result = metrics(&index, AS_OF).expect("seller metrics");
            assert_measure(&result, "jump_to_default", -48_482.222_222_222_22);
            assert_measure(&result, "default_payout", -48_000.0);
        }
    }

    #[test]
    fn constituents_report_each_surviving_entity_and_their_average() {
        // A quarter of the pool has defaulted. ACME and BETA share a curve and
        // stay separate names.
        let name = |entity: &str, recovery, curve: &str, weight, defaulted| CdsIndexConstituent {
            credit: CreditParams::new(entity, recovery, curve),
            weight,
            defaulted,
        };
        let mut index = index().with_index_factor(0.75).with_constituents(vec![
            name("ACME", 0.4, "SHARED-HZ", 0.2, false),
            name("BETA", 0.4, "SHARED-HZ", 0.25, false),
            name("GAMMA", 0.7, "OTHER-HZ", 0.3, false),
            name("GONE", 0.4, "MISSING-HZ", 0.25, true),
        ]);
        index.settlement = Some(CdsIndexSettlement {
            as_of: AS_OF,
            events: vec![IndexEvent {
                id: "GONE-1".into(),
                reference_entity: Some("GONE".into()),
                effective: AS_OF,
                cash: IndexEventCash::Settled,
            }],
            earned: vec![],
        });
        let result = metrics(&index, AS_OF).expect("constituent metrics");
        // Slices of 2m, 2.5m and 3m: losses 1.2m, 1.5m and 0.9m, premium
        // 12,055.56, 15,069.44 and 18,083.33.
        assert_measure(&result, "default_payout::ACME", 1_200_000.0);
        assert_measure(&result, "default_payout::BETA", 1_500_000.0);
        assert_measure(&result, "default_payout::GAMMA", 900_000.0);
        assert_measure(&result, "default_payout", 1_200_000.0);
        assert_measure(&result, "jump_to_default::ACME", 1_212_055.555_555_555_6);
        assert_measure(&result, "jump_to_default::BETA", 1_515_069.444_444_444_5);
        assert_measure(&result, "jump_to_default::GAMMA", 918_083.333_333_333_4);
        assert_measure(&result, "jump_to_default", 1_215_069.444_444_444_5);
        assert!(!result.get_measures().contains_key("jump_to_default::GONE"));
    }

    #[test]
    fn two_constituents_with_one_name_cannot_default_separately() {
        let name = CdsIndexConstituent::active(CreditParams::new("NAME", 0.4, "SHARED-HZ"), 0.5);
        let error = metrics(&index().with_constituents(vec![name.clone(), name]), AS_OF)
            .expect_err("ambiguous reference entity");
        assert!(
            error.to_string().contains("'NAME' more than once"),
            "{error}"
        );
    }

    #[test]
    fn booked_upfront_is_not_part_of_the_jump() {
        let mut index = index();
        index.upfront = Some((
            date!(2025 - 08 - 20),
            Money::from((150_000_i64, Currency::USD)),
        ));
        let result = metrics(&index, AS_OF).expect("metrics");
        assert_measure(&result, "jump_to_default", 48_482.222_222_222_22);
    }

    #[test]
    fn exhausted_and_matured_indices_have_nothing_to_default() {
        for (mut index, as_of) in [
            (index().with_index_factor(0.0), AS_OF),
            (index(), index().premium_leg.end),
        ] {
            index.settlement = Some(CdsIndexSettlement {
                as_of,
                events: vec![],
                earned: vec![],
            });
            let result = metrics(&index, as_of).expect("metrics");
            assert_eq!(result.get_measures()["jump_to_default"], 0.0);
            assert_eq!(result.get_measures()["default_payout"], 0.0);
        }
    }

    #[test]
    fn pool_size_is_required_and_never_guessed_from_the_index_name() {
        let mut index = index();
        assert_eq!(index.index_name, "CDX.NA.IG");
        index.num_constituents = None;
        let error = metrics(&index, AS_OF).expect_err("missing pool size");
        assert!(error.to_string().contains("num_constituents"), "{error}");

        // Half a name cannot default.
        let index = index.with_num_constituents(125).with_index_factor(0.004);
        let error = metrics(&index, AS_OF).expect_err("no whole name left");
        assert!(
            error.to_string().contains("no whole surviving name"),
            "{error}"
        );
    }
}
