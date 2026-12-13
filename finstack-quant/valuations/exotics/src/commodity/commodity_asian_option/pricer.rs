//! Dated commodity Asian pricing under a single lognormal factor.
//!
//! The price curve supplies a forward for each pending contractual date.
//! The shared Asian model prices one unit, discounted at the payment date.
//! The instrument owns observation eligibility, market selection and quantity.

use crate::commodity::commodity_asian_option::types::CommodityAsianOption;
use crate::exotics::asian_option::pricer::schedule::observed_fixings;
use finstack_quant_core::dates::{Date, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::money::Money;
use finstack_quant_core::{Error, Result};
use finstack_quant_models::closed_form::{AsianPriceParams, AsianProjection, asian_option_price};
#[cfg(test)]
use finstack_quant_models::monte_carlo::payoff::asian::AveragingMethod;
#[cfg(test)]
use finstack_quant_models::types::OptionType;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::pricing::volatility::resolve_sigma_at;
use finstack_quant_valuations_core::pricer::{
    InstrumentType, ModelKey, Pricer, PricerKey, PricingError, expect_inst,
};
use finstack_quant_valuations_core::results::ValuationResult;

/// Present value for a commodity Asian option.
pub(crate) fn compute_pv(
    inst: &CommodityAsianOption,
    market: &MarketContext,
    as_of: Date,
) -> Result<Money> {
    if as_of > inst.expiry {
        return Ok(Money::zero(inst.underlying.currency));
    }
    inst.validate_past_fixings(as_of)?;
    let observed_fixings = observed_fixings(&inst.past_fixings, as_of);
    let pending = &inst.fixing_dates[observed_fixings.len()..];
    let model_time = |date| {
        inst.day_count
            .year_fraction(as_of, date, DayCountContext::default())
    };
    let payment_time = model_time(inst.expiry)?;

    let mut projected_fixings = Vec::with_capacity(pending.len());
    let volatility = if pending.is_empty() {
        // The realized claim needs no forecast or volatility source.
        0.0
    } else {
        let curve = market.get_price_curve(&inst.forward_curve_id)?;
        for &date in pending {
            let time = model_time(date)?;
            if !time.is_finite() || time <= 0.0 {
                return Err(Error::Validation(format!(
                    "CommodityAsianOption '{}' pending fixing {date} requires a positive model time",
                    inst.id
                )));
            }
            projected_fixings.push(AsianProjection {
                time,
                forward: curve.price_on_date(date)?,
            });
        }
        resolve_sigma_at(
            &inst.instrument_pricing_overrides.market_quotes,
            market,
            inst.vol_surface_id.as_str(),
            payment_time,
            inst.strike,
        )?
    };

    // A day-count collision does not discharge a payment on a later civil date.
    let payment_df = if as_of == inst.expiry {
        1.0
    } else {
        market
            .get_discount(&inst.discount_curve_id)?
            .df_between_dates(as_of, inst.expiry)?
    };
    let price = asian_option_price(&AsianPriceParams {
        strike: inst.strike,
        option_type: inst.option_type,
        averaging: inst.averaging_method,
        volatility,
        payment_time,
        payment_df,
        observed_fixings,
        projected_fixings,
    })?;
    Money::from_model_value(price * inst.quantity, inst.underlying.currency)
}

/// The registered `AsianTurnbullWakeman` key uses the contract's averaging method.
/// Arithmetic uses the two-moment lognormal baseline on projected fixings.
/// Geometric uses the exact discrete Kemna–Vorst law.
pub struct CommodityAsianOptionAnalyticalPricer;

impl Pricer for CommodityAsianOptionAnalyticalPricer {
    fn key(&self) -> PricerKey {
        PricerKey::new(
            InstrumentType::CommodityAsianOption,
            ModelKey::AsianTurnbullWakeman,
        )
    }

    #[tracing::instrument(
        name = "commodity_asian_option.analytical.price_dyn",
        level = "debug",
        skip(self, instrument, market),
        fields(inst_id = %instrument.id(), as_of = %as_of),
        err,
    )]
    fn price_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<ValuationResult, PricingError> {
        let asian =
            expect_inst::<CommodityAsianOption>(instrument, InstrumentType::CommodityAsianOption)?;

        let pv = compute_pv(asian, market, as_of)?;

        Ok(ValuationResult::stamped(asian.id(), as_of, pv))
    }
}

/// Prepare the discrete law used by the independent quadrature and moment fixtures.
#[cfg(test)]
fn fixture_price(
    averaging: AveragingMethod,
    option_type: OptionType,
    strike: f64,
    volatility: f64,
    payment_df: f64,
    history: &[f64],
    forwards: &[(f64, f64)],
) -> Result<f64> {
    asian_option_price(&AsianPriceParams {
        strike,
        option_type,
        averaging,
        volatility,
        payment_time: forwards.last().map_or(0.0, |row| row.0),
        payment_df,
        observed_fixings: history.to_vec(),
        projected_fixings: forwards
            .iter()
            .map(|&(time, forward)| AsianProjection { time, forward })
            .collect(),
    })
}

#[cfg(test)]
#[path = "../../../tests/performance/commodity_asian_option.rs"]
mod performance_accuracy;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commodity::CommodityUnderlyingParams;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
    };
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, PriceCurve};
    use finstack_quant_core::types::{CurveId, InstrumentId};
    use time::Month;

    fn date(year: i32, month: u8, day: u8) -> Date {
        Date::from_calendar_date(year, Month::try_from(month).expect("valid month"), day)
            .expect("valid date")
    }

    fn flat_vol_surface(id: &str, expiries: &[f64], strikes: &[f64], vol: f64) -> VolSurface {
        let mut builder = VolSurface::builder(id)
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .expiries(expiries)
            .secondary_values(strikes);
        for _ in expiries {
            builder = builder.row(&vec![vol; strikes.len()]);
        }
        builder.build().expect("vol surface should build in tests")
    }

    fn build_commodity_market(
        as_of: Date,
        flat_forward_price: f64,
        vol: f64,
        rate: f64,
    ) -> MarketContext {
        let expiries = [0.25, 0.5, 1.0, 2.0];
        let strikes = [60.0, 70.0, 75.0, 80.0, 90.0];

        let disc = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([(0.0, 1.0), (5.0, (-rate * 5.0).exp())])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("discount curve");

        let price_curve = PriceCurve::builder("CL-FORWARD")
            .kind(finstack_quant_core::market_data::term_structures::PriceCurveKind::Price)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
            .base_date(as_of)
            .knots([(0.0, flat_forward_price), (2.0, flat_forward_price)])
            .build()
            .expect("price curve");

        MarketContext::new()
            .insert(disc)
            .expect("insert market curve")
            .insert(price_curve)
            .expect("insert market curve")
            .insert_surface(flat_vol_surface("CL-VOL", &expiries, &strikes, vol))
    }

    fn build_contango_market(
        as_of: Date,
        spot: f64,
        far_price: f64,
        vol: f64,
        rate: f64,
    ) -> MarketContext {
        let expiries = [0.25, 0.5, 1.0, 2.0];
        let strikes = [60.0, 70.0, 75.0, 80.0, 90.0];

        let disc = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([(0.0, 1.0), (5.0, (-rate * 5.0).exp())])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("discount curve");

        let price_curve = PriceCurve::builder("CL-FORWARD")
            .kind(finstack_quant_core::market_data::term_structures::PriceCurveKind::Price)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
            .base_date(as_of)
            .knots([(0.0, spot), (1.0, far_price)])
            .build()
            .expect("price curve");

        MarketContext::new()
            .insert(disc)
            .expect("insert market curve")
            .insert(price_curve)
            .expect("insert market curve")
            .insert_surface(flat_vol_surface("CL-VOL", &expiries, &strikes, vol))
    }

    fn base_option(fixing_dates: Vec<Date>, settlement: Date) -> CommodityAsianOption {
        CommodityAsianOption::builder()
            .id(InstrumentId::new("TEST-ASIAN"))
            .underlying(CommodityUnderlyingParams::new(
                "Energy",
                "CL",
                "BBL",
                Currency::USD,
            ))
            .strike(75.0)
            .option_type(OptionType::Call)
            .averaging_method(AveragingMethod::Arithmetic)
            .fixing_dates(fixing_dates)
            .quantity(1000.0)
            .expiry(settlement)
            .forward_curve_id(CurveId::new("CL-FORWARD"))
            .discount_curve_id(CurveId::new("USD-OIS"))
            .vol_surface_id(CurveId::new("CL-VOL"))
            .day_count(DayCount::Act365F)
            .attributes(finstack_quant_core::types::Attributes::new())
            .build()
            .expect("should build")
    }

    #[test]
    fn colliding_model_dates_cannot_turn_a_forward_quote_into_a_realized_fixing() {
        let as_of = date(2025, 1, 30);
        let fixing = date(2025, 1, 31);
        let mut option = base_option(vec![as_of, fixing], fixing);
        option.past_fixings = vec![(as_of, 90.0)];
        option.day_count = DayCount::ThirtyE360;
        let market = build_commodity_market(as_of, 80.0, 0.25, 0.05);
        let error = option.value(&market, as_of).unwrap_err();
        assert!(error.to_string().contains("2025-01-31"), "{error}");
    }

    #[test]
    fn collapsed_payment_clock_preserves_unpaid_realized_cash() {
        let today = date(2025, 1, 30);
        let payment = date(2025, 1, 31);
        let mut option = base_option(vec![today], payment);
        option.day_count = DayCount::ThirtyE360;
        option.past_fixings = vec![(today, -5.0)];
        option.option_type = OptionType::Put;
        let discount = DiscountCurve::builder("USD-OIS")
            .base_date(today)
            .knots([(0.0, 1.0), (1.0, 0.95)])
            .day_count(DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("dated discount");
        let df = discount.df_between_dates(today, payment).expect("one day");
        let market = MarketContext::new()
            .insert(discount)
            .expect("discount only");
        assert!(df < 1.0);
        let pv = option.value(&market, today).expect("fixed cash");
        assert!((pv.amount() - 80_000.0 * df).abs() < 1e-8);
        let due = option
            .value(&MarketContext::new(), payment)
            .expect("due today");
        assert!((due.amount() - 80_000.0).abs() < 1e-8);
    }

    #[test]
    fn today_is_required_and_arithmetic_history_accepts_signed_levels() {
        let yesterday = date(2025, 1, 1);
        let today = date(2025, 1, 2);
        let future = date(2025, 6, 30);
        let mut option = base_option(vec![yesterday, today, future], future);
        option.option_type = OptionType::Put;
        option.past_fixings = vec![(yesterday, -10.0)];
        let error = option.value(&MarketContext::new(), today).unwrap_err();
        assert!(error.to_string().contains("2025-01-02"), "{error}");
        option.past_fixings.push((today, 0.0));
        let market = build_commodity_market(today, 80.0, 0.0, 0.0);
        let pv = option
            .value(&market, today)
            .expect("signed arithmetic fixings");
        assert!((pv.amount() - 1000.0 * (75.0 - 70.0 / 3.0)).abs() < 1e-8);
        option.averaging_method = AveragingMethod::Geometric;
        assert!(option.value(&market, today).is_err());
    }

    #[test]
    fn nonpositive_pending_forwards_fail_even_for_zero_volatility() {
        let today = date(2025, 1, 1);
        let fixing = date(2025, 6, 30);
        let mut option = base_option(vec![fixing], fixing);
        for forward in [-5.0, 0.0] {
            let market = build_commodity_market(today, forward, 0.0, 0.0);
            for method in [AveragingMethod::Arithmetic, AveragingMethod::Geometric] {
                option.averaging_method = method;
                assert!(
                    option.value(&market, today).is_err(),
                    "{method:?}, {forward}"
                );
            }
        }
    }

    #[test]
    fn distinct_contract_dates_share_a_positive_model_time_without_losing_a_forward() {
        let today = date(2025, 1, 1);
        let a = date(2025, 1, 30);
        let b = date(2025, 1, 31);
        let mut option = base_option(vec![a, b], date(2025, 7, 1));
        option.day_count = DayCount::ThirtyE360;
        let market = build_contango_market(today, 70.0, 130.0, 0.3, 0.0);
        let curve = market.get_price_curve("CL-FORWARD").expect("forward curve");
        let fa = curve.price_on_date(a).expect("first fixing");
        let fb = curve.price_on_date(b).expect("second fixing");
        assert!(fb > fa);
        let expected = finstack_quant_models::closed_form::black76_price(
            fa.midpoint(fb),
            option.strike,
            0.3,
            29.0 / 360.0,
            OptionType::Call,
        )
        .expect("single lognormal payoff");
        let pv = option.value(&market, today).expect("tied model times");
        assert!((pv.amount() - option.quantity * expected).abs() < 1e-8);
    }

    #[test]
    fn test_flat_forward_call_positive() {
        let as_of = date(2025, 1, 3);
        let fixing_dates = vec![
            date(2025, 1, 31),
            date(2025, 2, 28),
            date(2025, 3, 31),
            date(2025, 4, 30),
            date(2025, 5, 31),
            date(2025, 6, 30),
        ];
        let settlement = date(2025, 7, 2);
        let option = base_option(fixing_dates, settlement);
        let market = build_commodity_market(as_of, 80.0, 0.30, 0.05);

        let pv = option
            .value(&market, as_of)
            .expect("pricing should succeed");
        assert!(
            pv.amount() > 0.0,
            "ITM call should have positive value, got {}",
            pv.amount()
        );
    }

    #[test]
    fn test_flat_forward_put_positive() {
        let as_of = date(2025, 1, 3);
        let fixing_dates = vec![date(2025, 1, 31), date(2025, 2, 28), date(2025, 3, 31)];
        let settlement = date(2025, 4, 2);

        let mut option = base_option(fixing_dates, settlement);
        option.option_type = OptionType::Put;
        option.strike = 80.0;

        let market = build_commodity_market(as_of, 75.0, 0.30, 0.05);

        let pv = option
            .value(&market, as_of)
            .expect("pricing should succeed");
        assert!(
            pv.amount() > 0.0,
            "ITM put should have positive value, got {}",
            pv.amount()
        );
    }

    #[test]
    fn seasoned_calls_match_independent_prices_with_dated_forwards_and_payment_lag() {
        // Independent example in the commodity Asian decision. The model uses
        // Act/360 while the two dated market curves use Act/365F.
        use finstack_quant_core::market_data::term_structures::PriceCurveKind;
        use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};

        let today = date(2025, 1, 1);
        let after = |days| today + time::Duration::days(days);
        let mut option = base_option(vec![today, after(90), after(270)], after(360));
        option.past_fixings = vec![(today, 68.0)];
        option.strike = 80.0;
        option.quantity = 600.0;
        option.day_count = DayCount::Act360;
        option
            .instrument_pricing_overrides
            .market_quotes
            .implied_volatility = Some(0.35);

        let discount = DiscountCurve::builder("USD-OIS")
            .base_date(today)
            .knots([(0.0, 1.0), (360.0 / 365.0, 0.984)])
            .day_count(DayCount::Act365F)
            .interp(InterpStyle::Linear)
            .extrapolation(ExtrapolationPolicy::Extend)
            .build()
            .expect("payment curve");
        let forwards = PriceCurve::builder("CL-FORWARD")
            .kind(PriceCurveKind::Price)
            .day_count(DayCount::Act365F)
            .interp(InterpStyle::Linear)
            .extrapolation(ExtrapolationPolicy::Flat)
            .base_date(today)
            .knots([(0.0, 70.0), (90.0 / 365.0, 75.0), (270.0 / 365.0, 92.0)])
            .build()
            .expect("forward curve");
        let market = MarketContext::new()
            .insert(discount)
            .expect("discount")
            .insert(forwards)
            .expect("forwards");

        for (method, expected) in [
            (AveragingMethod::Geometric, 1_827.014_796_30),
            (AveragingMethod::Arithmetic, 2_491.857_910_68),
        ] {
            option.averaging_method = method;
            let pv = option
                .value(&market, today)
                .expect("override without a surface");
            assert_eq!(pv.currency(), Currency::USD);
            assert!(
                (pv.amount() - expected).abs() < 1e-6,
                "{method:?} got {pv:?}"
            );
        }
    }

    #[test]
    fn test_seasoned_option_uses_realized_fixings() {
        let as_of = date(2025, 4, 15);
        let fixing_dates = vec![
            date(2025, 1, 31),
            date(2025, 2, 28),
            date(2025, 3, 31),
            date(2025, 4, 30),
            date(2025, 5, 31),
            date(2025, 6, 30),
        ];
        let settlement = date(2025, 7, 2);

        let mut option = base_option(fixing_dates, settlement);
        // Realized fixings at high prices (ITM)
        option.past_fixings = vec![
            (date(2025, 1, 31), 80.0),
            (date(2025, 2, 28), 82.0),
            (date(2025, 3, 31), 78.0),
        ];

        let market = build_commodity_market(as_of, 79.0, 0.25, 0.05);

        let pv = option
            .value(&market, as_of)
            .expect("seasoned pricing should succeed");
        assert!(
            pv.amount() > 0.0,
            "Seasoned ITM call should have positive value, got {}",
            pv.amount()
        );
    }

    /// a scheduled fixing date on/before as_of with no
    /// realized value must be a hard error, not a silent distortion of the
    /// effective strike.
    #[test]
    fn missing_past_fixing_is_an_error() {
        let as_of = date(2025, 4, 15);
        let fixing_dates = vec![
            date(2025, 1, 31),
            date(2025, 2, 28),
            date(2025, 3, 31),
            date(2025, 4, 30),
            date(2025, 5, 31),
        ];
        let settlement = date(2025, 6, 2);

        let mut option = base_option(fixing_dates, settlement);
        // 2025-02-28 is missing.
        option.past_fixings = vec![(date(2025, 1, 31), 80.0), (date(2025, 3, 31), 78.0)];

        let market = build_commodity_market(as_of, 79.0, 0.25, 0.05);
        let err = option
            .value(&market, as_of)
            .expect_err("missing past fixing must error");
        assert!(
            err.to_string().contains("2025-02-28"),
            "error should name the missing fixing date, got: {err}"
        );
    }

    #[test]
    fn duplicate_realized_fixing_is_an_error() {
        let as_of = date(2025, 3, 15);
        let fixing_dates = vec![date(2025, 1, 31), date(2025, 2, 28), date(2025, 4, 30)];
        let settlement = date(2025, 5, 2);

        let mut option = base_option(fixing_dates, settlement);
        option.past_fixings = vec![
            (date(2025, 1, 31), 80.0),
            (date(2025, 1, 31), 81.0),
            (date(2025, 2, 28), 78.0),
        ];

        let market = build_commodity_market(as_of, 79.0, 0.25, 0.05);
        let err = option
            .value(&market, as_of)
            .expect_err("duplicate fixing must error");
        assert!(
            err.to_string().contains("duplicate"),
            "error should mention the duplicate, got: {err}"
        );
    }

    /// a past fixing whose date is not on the fixing
    /// schedule is a date mismatch, not silently-ignorable data.
    #[test]
    fn date_mismatched_realized_fixing_is_an_error() {
        let as_of = date(2025, 3, 15);
        let fixing_dates = vec![date(2025, 1, 31), date(2025, 2, 28), date(2025, 4, 30)];
        let settlement = date(2025, 5, 2);

        let mut option = base_option(fixing_dates, settlement);
        option.past_fixings = vec![
            (date(2025, 1, 31), 80.0),
            // 2025-03-01 is not a scheduled fixing date.
            (date(2025, 3, 1), 79.5),
            (date(2025, 2, 28), 78.0),
        ];

        let market = build_commodity_market(as_of, 79.0, 0.25, 0.05);
        let err = option
            .value(&market, as_of)
            .expect_err("date-mismatched fixing must error");
        assert!(
            err.to_string().contains("not a scheduled fixing date"),
            "error should flag the mismatch, got: {err}"
        );
    }

    #[test]
    fn test_expired_option_returns_intrinsic() {
        // Use as_of = expiry (not after) to avoid date range issues
        let settlement = date(2025, 7, 2);
        let as_of = settlement;
        let fixing_dates = vec![date(2025, 4, 30), date(2025, 5, 31), date(2025, 6, 30)];

        let mut option = base_option(fixing_dates, settlement);
        option.past_fixings = vec![
            (date(2025, 4, 30), 80.0),
            (date(2025, 5, 31), 82.0),
            (date(2025, 6, 30), 78.0),
        ];

        let market = build_commodity_market(as_of, 79.0, 0.25, 0.05);

        let pv = option
            .value(&market, as_of)
            .expect("expired should succeed");
        // Average = (80+82+78)/3 = 80.0, strike = 75, intrinsic = 5 * 1000 = 5000
        let expected = (80.0 - 75.0) * 1000.0;
        assert!(
            (pv.amount() - expected).abs() < 1.0,
            "Expired call should return intrinsic {}, got {}",
            expected,
            pv.amount()
        );
    }

    #[test]
    fn test_contango_curve_affects_pricing() {
        let as_of = date(2025, 1, 3);
        let fixing_dates = vec![date(2025, 3, 31), date(2025, 6, 30), date(2025, 9, 30)];
        let settlement = date(2025, 10, 2);

        let option = base_option(fixing_dates, settlement);

        // Flat forward curve
        let flat_market = build_commodity_market(as_of, 75.0, 0.25, 0.05);
        let flat_pv = option
            .value(&flat_market, as_of)
            .expect("flat should succeed")
            .amount();

        // Contango: forward prices increase (spot=70, 1Y=80)
        let contango_market = build_contango_market(as_of, 70.0, 80.0, 0.25, 0.05);
        let contango_pv = option
            .value(&contango_market, as_of)
            .expect("contango should succeed")
            .amount();

        // With contango and ATM strike of 75, the later fixings have higher forwards
        // So the contango option should differ from flat
        assert!(
            (flat_pv - contango_pv).abs() > 0.01,
            "Contango should produce different pricing than flat (flat={}, contango={})",
            flat_pv,
            contango_pv
        );
    }

    #[test]
    fn test_registry_pricer() {
        let as_of = date(2025, 1, 3);
        let fixing_dates = vec![date(2025, 2, 28), date(2025, 3, 31), date(2025, 4, 30)];
        let settlement = date(2025, 5, 2);

        let option = base_option(fixing_dates, settlement);
        let market = build_commodity_market(as_of, 80.0, 0.25, 0.05);

        let pricer = CommodityAsianOptionAnalyticalPricer;
        let result = pricer
            .price_dyn(&option, &market, as_of)
            .expect("registry pricer should succeed");

        assert!(
            result.value.amount() > 0.0,
            "Registry pricer should return positive value"
        );
    }

    /// Fresh geometric Asian must match a direct numerical integration of
    /// `E[df·max(G − K, 0)]` under the Kemna-Vorst lognormal law for the
    /// geometric average of martingale forwards :
    /// `ln G ~ N(ln geo_mean − (σ²/2m)Σt_i, (σ²/m²)ΣΣmin(t_i,t_j))`.
    /// The pre-fix pricer used the raw geometric mean as the Black-76 forward,
    /// overstating `E[G]` by `exp((σ²/2)(Σt/m − ΣΣmin/m²))`.
    #[test]
    fn geometric_kv_matches_lognormal_integration() {
        let fwds = [(0.25_f64, 80.0_f64), (0.5, 82.0), (0.75, 84.0), (1.0, 86.0)];
        let (strike, sigma, df) = (83.0_f64, 0.30_f64, 0.97_f64);

        let analytic = fixture_price(
            AveragingMethod::Geometric,
            OptionType::Call,
            strike,
            sigma,
            df,
            &[],
            &fwds,
        )
        .expect("finite geometric commodity price");

        // Kemna-Vorst lognormal moments of G.
        let m = fwds.len() as f64;
        let log_sum: f64 = fwds.iter().map(|(_, f)| f.ln()).sum();
        let geo_mean = (log_sum / m).exp();
        let mut var_sum = 0.0;
        for (ti, _) in &fwds {
            for (tj, _) in &fwds {
                var_sum += sigma * sigma * ti.min(*tj);
            }
        }
        let v = var_sum / (m * m);
        let sum_t: f64 = fwds.iter().map(|(t, _)| *t).sum();
        let mu = geo_mean.ln() - 0.5 * sigma * sigma * sum_t / m;
        let sd = v.sqrt();

        let dz = 0.0005;
        let mut z = -8.0;
        let mut integral = 0.0;
        while z < 8.0 {
            let g = (mu + z * sd).exp();
            let payoff = (g - strike).max(0.0);
            let phi = (-0.5 * z * z).exp() / (2.0 * std::f64::consts::PI).sqrt();
            integral += payoff * phi * dz;
            z += dz;
        }
        let numeric = integral * df;

        assert!(
            (analytic - numeric).abs() < 2e-3 * numeric.max(1.0),
            "fresh geometric KV analytic ({analytic}) must match lognormal \
             integration ({numeric})"
        );

        // Sanity: E[G] must be *below* the raw geometric mean of forwards
        // (drift dominates the variance convexity for monotone schedules).
        let e_g = (mu + 0.5 * v).exp();
        assert!(
            e_g < geo_mean,
            "Kemna-Vorst E[G]={e_g} must be below the raw geo mean {geo_mean}"
        );
    }

    /// The seasoned geometric price must match a direct numerical integration of
    /// `E[df·max(A·G_fut^(m/n) − K, 0)]` under the same lognormal model the pricer
    /// assumes for `G_fut`. This validates the (forward, variance) moments of
    /// `X = A·G_fut^(m/n)`. The previous naive strike-transform priced
    /// `max(G_fut − K_adj, 0)` — overstating the remaining variance by `n/m` — and
    /// is shown here to differ materially.
    #[test]
    fn seasoned_geometric_matches_lognormal_integration() {
        let fwds = [(0.20_f64, 78.0_f64), (0.45, 81.0), (0.70, 85.0)];
        let (strike, sigma, df) = (80.0_f64, 0.35_f64, 0.96_f64);
        // Three realized fixings (n = 6 total, m = 3 remaining).
        let hist_prod_log: f64 = [77.0_f64.ln(), 79.0_f64.ln(), 76.0_f64.ln()].iter().sum();
        let total_fixings = 6usize;

        let analytic = fixture_price(
            AveragingMethod::Geometric,
            OptionType::Call,
            strike,
            sigma,
            df,
            &[77.0, 79.0, 76.0],
            &fwds,
        )
        .expect("finite seasoned geometric price");

        // Reconstruct the lognormal moments of G_fut used by the pricer.
        let m = fwds.len() as f64;
        let n = total_fixings as f64;
        let log_sum: f64 = fwds.iter().map(|(_, f)| f.ln()).sum();
        let geo_mean_fwd = (log_sum / m).exp();
        let mut var_sum = 0.0;
        for (ti, _) in &fwds {
            for (tj, _) in &fwds {
                var_sum += sigma * sigma * ti.min(*tj);
            }
        }
        let v = var_sum / (m * m);
        let a = (hist_prod_log / n).exp();
        let r = m / n;

        // E[df·max(A·G_fut^r − K, 0)] via fine left-Riemann quadrature in z, with
        // ln G_fut = mu + z·sd under the Kemna-Vorst law :
        // mu = ln(geo_mean) − (σ²/2m) Σ t_j.
        let sum_t: f64 = fwds.iter().map(|(t, _)| *t).sum();
        let mu = geo_mean_fwd.ln() - 0.5 * sigma * sigma * sum_t / m;
        let sd = v.sqrt();
        let dz = 0.0005;
        let mut z = -8.0;
        let mut integral = 0.0;
        while z < 8.0 {
            let g_fut = (mu + z * sd).exp();
            let x = a * g_fut.powf(r);
            let payoff = (x - strike).max(0.0);
            let phi = (-0.5 * z * z).exp() / (2.0 * std::f64::consts::PI).sqrt();
            integral += payoff * phi * dz;
            z += dz;
        }
        let numeric = integral * df;

        assert!(
            (analytic - numeric).abs() < 2e-3 * numeric.max(1.0),
            "seasoned geometric analytic ({analytic}) must match lognormal integration ({numeric})"
        );

        // The corrected price must differ materially from the old naive transform.
        let k_adj = ((n * strike.ln() - hist_prod_log) / m).exp();
        let old_naive = fixture_price(
            AveragingMethod::Geometric,
            OptionType::Call,
            k_adj,
            sigma,
            df,
            &[],
            &fwds,
        )
        .expect("finite geometric price");
        assert!(
            (analytic - old_naive).abs() / numeric.max(1.0) > 0.05,
            "fix must materially change the price vs the naive transform: \
             corrected={analytic} naive={old_naive}"
        );
    }

    #[test]
    fn geometric_zero_vol_calls_and_puts_preserve_seasoning() {
        let forwards = [(0.15_f64, 70.0_f64), (0.8, 80.0)];
        for history in [&[][..], &[60.0_f64][..]] {
            let product = 70.0 * 80.0 * history.iter().product::<f64>();
            let average = product.powf(1.0 / (history.len() + forwards.len()) as f64);
            for strike in [average - 5.0, average, average + 5.0] {
                for kind in [OptionType::Call, OptionType::Put] {
                    let payoff = match kind {
                        OptionType::Call => (average - strike).max(0.0),
                        OptionType::Put => (strike - average).max(0.0),
                    };
                    let value = fixture_price(
                        AveragingMethod::Geometric,
                        kind,
                        strike,
                        0.0,
                        0.96,
                        history,
                        &forwards,
                    )
                    .expect("finite zero-vol price");
                    assert!((value - 0.96 * payoff).abs() < 1e-10);
                }
            }
        }
    }

    #[test]
    fn post_expiry_option_is_zero_without_market_data() {
        let option = CommodityAsianOption::example().expect("example");
        let as_of = option.expiry + time::Duration::days(1);
        let pv = compute_pv(&option, &MarketContext::new(), as_of)
            .expect("settled Asian option must be zero");
        assert_eq!(pv.amount(), 0.0);
    }

    #[test]
    fn arithmetic_zero_and_small_volatility_preserve_seasoning() {
        let forwards = [(0.25, 70.0), (0.75, 80.0)];
        let df = 0.96;
        for history in [&[][..], &[60.0_f64][..]] {
            let average =
                (history.iter().sum::<f64>() + 150.0) / (history.len() + forwards.len()) as f64;
            for offset in [-5.0_f64, 0.0, 5.0] {
                let strike = average + offset;
                let price = |kind, sigma| {
                    fixture_price(
                        AveragingMethod::Arithmetic,
                        kind,
                        strike,
                        sigma,
                        df,
                        history,
                        &forwards,
                    )
                };
                for kind in [OptionType::Call, OptionType::Put] {
                    let intrinsic = df * kind.intrinsic(average, strike);
                    let deterministic = price(kind, 0.0).expect("deterministic price");
                    assert!((deterministic - intrinsic).abs() < 1e-10);
                    for sigma in [1e-10, 1e-5] {
                        let result = price(kind, sigma);
                        if offset == 0.0 {
                            let atm = result.expect("positive ATM time value");
                            assert!(atm > 0.0 && atm < 0.001);
                        } else if intrinsic > 0.0 {
                            assert!(
                                (result.expect("resolvable ITM value") - intrinsic).abs() < 1e-10
                            );
                        } else {
                            assert!(matches!(result, Err(Error::Internal(_))));
                        }
                    }
                }
            }
        }
    }
}
