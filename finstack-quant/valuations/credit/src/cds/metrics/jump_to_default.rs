//! What an immediate default does to a single-name CDS.
//!
//! - `jump_to_default`: value right after the default less current value. The
//!   holder settles `(1 - R) × N` against the premium accrued through the
//!   valuation close, and the default ends the protection leg and every coupon
//!   not yet earned:
//!
//!   ```text
//!   jump_to_default = settlement - dirty PV of the rights the default ends
//!   ```
//!
//!   A booked upfront and an earned coupon still to be paid survive the
//!   default, so they are on neither side. Protection buyers normally gain and
//!   sellers normally lose.
//! - `default_payout`: the gross `(1 - R) × N` alone, signed.
//! - `default_exposure`: Bloomberg CDSW "Def Exposure", `default_payout` less
//!   the reported PV. The reported PV is clean under the default convention
//!   and carries any upfront and earned coupon.
//!
//! A default is covered from `protection_start()` (inclusive) until
//! `premium_leg.end` (exclusive), as in the pricer. Premium accrues on its own
//! dates: when it starts before protection, a default in between still owes the
//! accrued premium. A default before protection starts pays nothing and ends a
//! forward contract, so its jump is minus the forward's PV.

use crate::cds::CreditDefaultSwap;
use crate::cds::pricing::{default_payout, jump_to_default};
use finstack_quant_core::Result;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};

/// `jump_to_default` of a single-name CDS.
pub(crate) struct JumpToDefaultCalculator;

impl MetricCalculator for JumpToDefaultCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let cds: &CreditDefaultSwap = context.instrument_as()?;
        let disc = context
            .curves
            .get_discounting(&cds.premium_leg.discount_curve_id)?;
        let surv = context
            .curves
            .get_hazard(&cds.protection_leg.credit_curve_id)?;
        jump_to_default(cds, disc.as_ref(), surv.as_ref(), context.as_of)
    }
}

/// `default_payout` of a single-name CDS.
pub(crate) struct DefaultPayoutCalculator;

impl MetricCalculator for DefaultPayoutCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let cds: &CreditDefaultSwap = context.instrument_as()?;
        Ok(default_payout(cds, context.as_of))
    }
}

/// `default_exposure` of a single-name CDS.
pub(crate) struct DefaultExposureCalculator;

impl MetricCalculator for DefaultExposureCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let cds: &CreditDefaultSwap = context.instrument_as()?;
        Ok(default_payout(cds, context.as_of) - context.base_value.amount())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CdsDateRegime;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{Date, DayCount};
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
    use finstack_quant_core::money::Money;
    use finstack_quant_valuations_core::instruments::{Instrument, PayReceive};
    use finstack_quant_valuations_core::market::conventions::CdsValuationConvention;
    use finstack_quant_valuations_core::metrics::MetricId;
    use rust_decimal::Decimal;
    use time::macros::date;

    /// USD 10m at 100 bp ACT/360 and 40% recovery, accruing from 20 March 2025.
    /// Coupon dates of the standard schedule are rolled off weekends: 22
    /// September and 22 December 2025.
    fn contract(end: Date) -> CreditDefaultSwap {
        let mut cds = CreditDefaultSwap::example().expect("valid example");
        cds.notional = Money::new(10_000_000.0, Currency::USD).expect("finite notional");
        cds.side = PayReceive::Pay;
        cds.premium_leg.start = date!(2025 - 03 - 20);
        cds.premium_leg.end = end;
        cds.premium_leg.coupon_bp = Decimal::from(100);
        cds.premium_leg.day_count = DayCount::Act360;
        cds.protection_leg.recovery_rate = 0.4;
        cds.protection_leg.settlement_delay = 0;
        cds
    }

    fn market(cds: &CreditDefaultSwap, as_of: Date, rate: f64, hazard: f64) -> MarketContext {
        MarketContext::new()
            .insert(
                DiscountCurve::flat(
                    cds.premium_leg.discount_curve_id.as_str(),
                    as_of,
                    rate,
                    DayCount::Act365F,
                )
                .expect("discount curve"),
            )
            .expect("insert discount curve")
            .insert(
                HazardCurve::builder(cds.protection_leg.credit_curve_id.as_str())
                    .base_date(as_of)
                    .day_count(DayCount::Act365F)
                    .knots([(1.0, hazard), (10.0, hazard)])
                    .recovery_rate(0.4)
                    .build()
                    .expect("hazard curve"),
            )
            .expect("insert hazard curve")
    }

    fn metrics(cds: &CreditDefaultSwap, market: &MarketContext, as_of: Date) -> [f64; 3] {
        let ids = [
            MetricId::JumpToDefault,
            MetricId::DefaultPayout,
            MetricId::DefaultExposure,
        ];
        let result = cds
            .price_with_metrics(market, as_of, &ids, Default::default())
            .expect("default metrics");
        ids.map(|id| result.metric(id).expect("requested metric"))
    }

    // With no rates and no hazard, every discount factor and survival
    // probability is one and protection is worthless, so the terminated PV is
    // the undiscounted sum of the unearned coupons. Settling accrued premium
    // out of that sum leaves the days after the valuation close:
    //     jump = 6,000,000 + 10,000,000 × 1% × days left / 360.
    #[test]
    fn jump_is_settlement_less_the_dirty_value_of_what_ends() {
        let cds = contract(date!(2026 - 03 - 20));
        let as_of = date!(2025 - 08 - 15);
        // 16 August 2025 through 20 March 2026 inclusive: 217 days.
        let [jump, payout, exposure] = metrics(&cds, &market(&cds, as_of, 0.0, 0.0), as_of);
        assert!((jump - 6_060_277.777_777_778).abs() < 1e-6, "{jump}");
        assert_eq!(payout, 6_000_000.0);
        // The clean PV strips the same accrued premium with no discounting.
        assert!((exposure - 6_060_277.777_777_778).abs() < 1e-6);

        let mut seller = cds;
        seller.side = PayReceive::Receive;
        let [jump, payout, exposure] = metrics(&seller, &market(&seller, as_of, 0.0, 0.0), as_of);
        assert!((jump + 6_060_277.777_777_778).abs() < 1e-6);
        assert_eq!(payout, -6_000_000.0);
        assert!((exposure + 6_060_277.777_777_778).abs() < 1e-6);
    }

    #[test]
    fn valuation_convention_and_pricing_grid_do_not_move_the_jump() {
        // The convention changes the reported mark (dirty, or clean by the
        // accrued premium), not what a default is worth. A bespoke schedule
        // prices on the general grid instead of the spot schedule. Unlike the
        // clean convention, the dirty one earns no premium for the maturity
        // date itself, so it has 216 days left instead of 217.
        let as_of = date!(2025 - 08 - 15);
        for (convention, regime, expected) in [
            (
                CdsValuationConvention::BloombergCdswCleanFullPremium,
                CdsDateRegime::Standard,
                6_060_277.777_777_778,
            ),
            (
                CdsValuationConvention::BloombergCdswClean,
                CdsDateRegime::Bespoke,
                6_060_277.777_777_778,
            ),
            (
                CdsValuationConvention::IsdaDirty,
                CdsDateRegime::Standard,
                6_060_000.0,
            ),
        ] {
            let mut cds = contract(date!(2026 - 03 - 20));
            cds.valuation_convention = convention;
            cds.premium_leg.date_regime = regime;
            let [jump, ..] = metrics(&cds, &market(&cds, as_of, 0.0, 0.0), as_of);
            assert!((jump - expected).abs() < 1e-6, "{convention:?}: {jump}");
        }
    }

    #[test]
    fn booked_upfront_and_earned_coupon_survive_the_default() {
        // On Sunday 21 September 2025 the June coupon is earned in full and is
        // paid on Monday; the upfront is paid on Tuesday. Neither depends on
        // the default. 22 September 2025 through 20 March 2026 is 180 days.
        let as_of = date!(2025 - 09 - 21);
        let mut cds = contract(date!(2026 - 03 - 20));
        cds.upfront = Some((
            date!(2025 - 09 - 23),
            Money::new(300_000.0, Currency::USD).expect("finite upfront"),
        ));
        let [jump, payout, exposure] = metrics(&cds, &market(&cds, as_of, 0.0, 0.0), as_of);
        assert!((jump - 6_050_000.0).abs() < 1e-6, "{jump}");
        assert_eq!(payout, 6_000_000.0);
        // The reported PV carries both: 300,000 of upfront and 94 days of
        // premium, 20 June through 21 September (26,111.11).
        assert!(
            (exposure - 6_376_111.111_111_111).abs() < 1e-6,
            "{exposure}"
        );
    }

    #[test]
    fn protection_window_gates_the_payment_and_maturity_ends_the_jump() {
        let end = date!(2026 - 09 - 20);
        for (as_of, payout, jump) in [
            // Protection starts on 1 October 2025, but premium accrues from
            // March. A default on 15 August pays nothing, settles the accrued
            // premium and ends 401 further days of coupons.
            (date!(2025 - 08 - 15), 0.0, 111_388.888_888_888_89),
            // First covered close: 354 days left.
            (date!(2025 - 10 - 01), 6_000_000.0, 6_098_333.333_333_333),
            // Last covered close, one inclusive day of premium left.
            (date!(2026 - 09 - 19), 6_000_000.0, 6_000_277.777_777_778),
            // The Sunday maturity: the rolled coupon is still to be paid, but
            // nothing is left to end.
            (end, 0.0, 0.0),
        ] {
            let mut cds = contract(end);
            cds.protection_effective_date = Some(date!(2025 - 10 - 01));
            let actual = metrics(&cds, &market(&cds, as_of, 0.0, 0.0), as_of);
            assert_eq!(actual[1], payout, "{as_of}");
            assert!((actual[0] - jump).abs() < 1e-6, "{as_of}: {}", actual[0]);
        }
    }

    #[test]
    fn a_lagged_payment_is_discounted_to_its_settlement_date() {
        // No coupon and no hazard, so the jump is the settlement alone. A
        // default at the close of Friday 15 August opens on Saturday 16 August
        // and settles three business days later, Wednesday 20 August: five
        // days at 5% continuous ACT/365F, exp(-0.05 × 5 / 365) × 6m.
        let as_of = date!(2025 - 08 - 15);
        let mut cds = contract(date!(2026 - 03 - 20));
        cds.premium_leg.coupon_bp = Decimal::ZERO;
        cds.protection_leg.settlement_delay = 3;
        let [jump, payout, _] = metrics(&cds, &market(&cds, as_of, 0.05, 0.0), as_of);
        assert!((jump - 5_995_891.818_031_143).abs() < 1e-6, "{jump}");
        assert_eq!(payout, 6_000_000.0);
    }
}
