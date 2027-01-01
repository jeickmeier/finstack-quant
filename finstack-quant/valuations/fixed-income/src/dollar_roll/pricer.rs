//! Dollar roll pricing (Rec 15 §4).
//!
//! For the front seller and back buyer, raw PV is `long_back_raw - long_front_raw`,
//! with each closed (`CompletedDvp`) leg contributing zero. Between completed
//! front and pending back settlements, only the back obligation contributes.

use super::DollarRoll;
use crate::tba::pricer::price_tba_raw;
use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;

/// Price a dollar roll in native currency.
pub(crate) fn price_dollar_roll(
    roll: &DollarRoll,
    market: &MarketContext,
    as_of: Date,
) -> Result<Money> {
    let value = price_dollar_roll_raw(roll, market, as_of)?;
    Money::from_model_value(value, roll.notional.currency())
}

pub(crate) fn price_dollar_roll_raw(
    roll: &DollarRoll,
    market: &MarketContext,
    as_of: Date,
) -> Result<f64> {
    let front_value = if roll.front_delivery_state.is_closed() {
        0.0
    } else {
        price_tba_raw(&roll.front_leg()?, market, as_of)?
    };
    let back_value = if roll.back_delivery_state.is_closed() {
        0.0
    } else {
        price_tba_raw(&roll.back_leg()?, market, as_of)?
    };

    // Short front + long back => back_value - front_value.
    Ok(back_value - front_value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tba::TbaDeliveryState;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
    use time::macros::date;

    fn create_test_market(as_of: Date) -> MarketContext {
        let disc = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([
                (0.0, 1.0),
                (0.25, 0.99),
                (1.0, 0.96),
                (5.0, 0.80),
                (40.0, 0.20),
            ])
            .interp(InterpStyle::LogLinear)
            .day_count(DayCount::Act365F)
            .extrapolation(ExtrapolationPolicy::Extend)
            .build()
            .expect("valid curve");
        MarketContext::new()
            .insert(disc)
            .expect("insert market curve")
    }

    #[test]
    fn closed_front_leg_leaves_only_back_obligation_pv() {
        // Rec 15 §4: between completed front settlement and pending back settlement,
        // roll PV equals long_back_raw (closed front contributes zero).
        let as_of = date!(2026 - 03 - 20); // after Mar 12 front settle, before Apr 13 back settle
        let market = create_test_market(as_of);
        let mut roll = DollarRoll::example().expect("roll");

        // Open front past settlement fails.
        assert!(price_dollar_roll(&roll, &market, as_of).is_err());

        // Mark front leg CompletedDvp -> roll PV equals back_leg PV exactly.
        roll.front_delivery_state = TbaDeliveryState::CompletedDvp {
            completion_date: date!(2026 - 03 - 12),
            confirmed_invoice_cash: Money::from((9_862_222_i64, Currency::USD)),
            delivered_current_face: roll.notional,
            delivered_original_face: roll.notional,
        };
        let roll_pv = price_dollar_roll_raw(&roll, &market, as_of).expect("roll pv");
        let back_pv = price_tba_raw(&roll.back_leg().expect("back"), &market, as_of).expect("back");
        assert!((roll_pv - back_pv).abs() < 1e-12);
    }

    #[test]
    fn test_price_dollar_roll_both_open() {
        let roll = DollarRoll::example().expect("roll");
        let as_of = date!(2026 - 01 - 15);
        let market = create_test_market(as_of);
        let pv = price_dollar_roll(&roll, &market, as_of).expect("should price");
        assert!(pv.amount().abs() < roll.notional.amount());
    }
}
