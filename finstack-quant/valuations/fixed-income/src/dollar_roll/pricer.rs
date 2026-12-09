//! Dollar roll pricing.
//!
//! Dollar roll value is the net of the two TBA legs plus any
//! implied carry benefit or cost.

use super::DollarRoll;
use crate::tba::pricer::price_tba;
use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;

/// Price a dollar roll.
///
/// The dollar roll value is computed as:
/// - Front leg: Short TBA (receive price at front settlement)
/// - Back leg: Long TBA (pay price at back settlement)
///
/// Net value = Back leg value - Front leg value
///
/// Positive value means the back purchase is more valuable than the front
/// sale from the buyer's perspective.
pub(crate) fn price_dollar_roll(
    roll: &DollarRoll,
    market: &MarketContext,
    as_of: Date,
) -> Result<Money> {
    let front_leg = roll.front_leg()?;
    let back_leg = roll.back_leg()?;

    let front_value = price_tba(&front_leg, market, as_of)?;
    let back_value = price_tba(&back_leg, market, as_of)?;

    // TBA value from buyer's perspective = pool_value - trade_payment.
    // Dollar roll is short front (sell) + long back (buy), so:
    //   roll_value = back_value - front_value
    let value = back_value.amount() - front_value.amount();

    Money::from_model_value(value, roll.notional.currency())
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::math::interp::InterpStyle;
    use time::Month;

    fn create_test_market(as_of: Date) -> MarketContext {
        let disc = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([
                (0.0, 1.0),
                (0.25, 0.99),
                (1.0, 0.96),
                (5.0, 0.80),
                (30.0, 0.30),
            ])
            .interp(InterpStyle::Linear)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("valid curve");

        MarketContext::new()
            .insert(disc)
            .expect("insert market curve")
    }

    #[test]
    fn test_price_dollar_roll() {
        let roll = DollarRoll::example().expect("DollarRoll example is valid");
        let as_of = Date::from_calendar_date(2024, Month::January, 15).expect("valid");
        let market = create_test_market(as_of);

        let pv = price_dollar_roll(&roll, &market, as_of).expect("should price");

        // Value should be reasonable
        assert!(pv.amount().abs() < roll.notional.amount());
    }

    /// Settlement day: the leg leaves PV and its invoice and the pool it
    /// delivers or receives (at market on the settlement date) enter period
    /// cash, so a zero-rate one-day theta across either settlement is zero.
    #[test]
    fn settlement_period_cash_includes_the_delivered_pool_at_market() {
        use finstack_quant_valuations_core::instruments::Instrument;
        use finstack_quant_valuations_core::metrics::collect_period_cash;

        let roll = DollarRoll::example().expect("dollar roll");
        let base = time::macros::date!(2024 - 01 - 01);
        let discount = DiscountCurve::builder("USD-OIS")
            .base_date(base)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .knots([(0.0, 1.0), (40.0, 1.0)])
            .build()
            .expect("zero-rate curve");
        let market = MarketContext::new()
            .insert(discount)
            .expect("discount curve");
        assert!(!roll.includes_valuation_date_cashflows());
        for leg in [
            roll.front_leg().expect("front leg"),
            roll.back_leg().expect("back leg"),
        ] {
            let payment = leg.effective_settlement_date().expect("settlement date");
            let start = payment.previous_day().expect("day before delivery");
            let currency = roll.notional.currency();
            let opening = roll.value(&market, start).expect("open dollar roll");
            let closing = roll.value(&market, payment).expect("remaining dollar roll");
            let cash = collect_period_cash(&roll, &market, start, payment, currency)
                .expect("settlement cash");
            assert_ne!(cash.total.amount(), 0.0);
            let theta = closing.amount() - opening.amount() + cash.total.amount();
            assert!(theta.abs() < 1e-6, "settlement-day theta {theta}");
        }
    }

    /// On a sloped curve the delivered pool is valued with the valuation-date
    /// market, so the settling front leg contributes `(P - T) * (DF - 1)`:
    /// its forward value `P - T` was carried at `DF(t0, settle)` and is now
    /// realised undiscounted. The back leg contributes its own one-day roll.
    #[test]
    fn front_settlement_theta_on_a_sloped_curve_realises_the_discounted_forward() {
        use finstack_quant_core::dates::Tenor;
        use finstack_quant_core::market_data::traits::Discounting;
        use finstack_quant_valuations_core::instruments::Instrument;
        use finstack_quant_valuations_core::metrics::MetricId;

        let mut roll = DollarRoll::example().expect("dollar roll");
        roll.metric_pricing_overrides.theta_period = Some(Tenor::parse("1D").expect("1D"));
        let settle = roll.effective_front_settlement_date().expect("front");
        let as_of = settle.previous_day().expect("day before");
        let market = create_test_market(as_of);
        let theta = roll
            .price_with_metrics(&market, as_of, &[MetricId::Theta], Default::default())
            .expect("theta")
            .measures["theta"];

        let df = market
            .get_discount("USD-OIS")
            .expect("curve")
            .df_between_dates(as_of, settle)
            .expect("df");
        assert!(df < 1.0);
        let front = roll.front_leg().expect("front leg");
        let back = roll.back_leg().expect("back leg");
        let front_forward = price_tba(&front, &market, as_of).expect("front").amount() / df;
        let back_roll = price_tba(
            &back,
            &market.condition(settle).expect("rolled market"),
            settle,
        )
        .expect("back t1")
        .amount()
            - price_tba(&back, &market, as_of).expect("back t0").amount();
        let expected = front_forward * (df - 1.0) + back_roll;
        assert!(
            (theta - expected).abs() < 1e-6,
            "theta {theta}, expected {expected}"
        );
    }
}
