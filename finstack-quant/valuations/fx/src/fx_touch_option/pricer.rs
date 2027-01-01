//! FX touch option pricer implementation.

use crate::fx_barrier_option::FxBarrierObservation;
use crate::fx_touch_option::types::{FxTouchOption, TouchType};
use crate::market_inputs::FxSpotBasis;
use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{BarrierDirection, PayoutTiming};
use finstack_quant_valuations_core::instruments::{Monitoring, PaymentDisposition};

pub(crate) fn compute_pv(
    inst: &FxTouchOption,
    curves: &MarketContext,
    as_of: Date,
) -> Result<Money> {
    let raw = compute_pv_raw(inst, curves, as_of)?;
    Money::from_model_value(raw, inst.quote_currency)
}

pub(crate) fn compute_pv_raw(
    inst: &FxTouchOption,
    curves: &MarketContext,
    as_of: Date,
) -> Result<f64> {
    inst.validate()?;
    let start = inst.monitoring_start_date.ok_or_else(|| {
        finstack_quant_core::Error::Validation(
            "FxTouchOption requires monitoring_start_date".to_string(),
        )
    })?;
    if let Some(obs) = &inst.barrier_observation {
        obs.validate_at(as_of, &Monitoring::Continuous, start, inst.expiry)?;
    }
    let sign = inst.position.sign();
    if let Some(payment) = inst.at_hit_payment {
        let signed =
            Money::from_model_value(sign * inst.payout_amount.amount(), inst.quote_currency)?;
        return payment
            .value(
                signed,
                curves,
                inst.domestic_discount_curve_id.as_str(),
                as_of,
            )
            .map(|m| m.amount());
    }
    if inst.payment_status == Some(PaymentDisposition::Discharged) && as_of >= inst.payment_date {
        return Ok(0.0);
    }
    if as_of < start {
        return Err(finstack_quant_core::Error::Validation(
            "FxTouchOption analytical pricing requires monitoring_start_date on or before as_of; future monitoring windows are unsupported"
                .to_string(),
        ));
    }
    if as_of > start && inst.barrier_observation.is_none() {
        return Err(finstack_quant_core::Error::Validation(
            "Seasoned FX touch option requires barrier_observation after monitoring starts"
                .to_string(),
        ));
    }

    let known_cash = |hit: bool, live_immediate_hit: bool| -> Result<f64> {
        if hit != (inst.touch_type == TouchType::OneTouch) || inst.payout_amount.amount() == 0. {
            if inst.payment_status == Some(PaymentDisposition::Discharged)
                && inst.payment_date > as_of
            {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "future cash due {} cannot be discharged at {as_of}",
                    inst.payment_date
                )));
            }
            return Ok(0.0);
        }
        if live_immediate_hit && inst.payout_timing == PayoutTiming::AtHit {
            return Ok(sign * inst.payout_amount.amount());
        }
        if !PaymentDisposition::payable(inst.payment_status, inst.payment_date, as_of)? {
            return Ok(0.0);
        }
        if as_of == inst.payment_date {
            return Ok(sign * inst.payout_amount.amount());
        }
        let df = curves
            .get_discount(inst.domestic_discount_curve_id.as_str())?
            .df_between_dates(as_of, inst.payment_date)?;
        Ok(sign * inst.payout_amount.amount() * df)
    };

    let is_breached = inst
        .barrier_observation
        .as_ref()
        .map(FxBarrierObservation::is_breached);
    if as_of >= inst.expiry || is_breached == Some(true) {
        let hit = is_breached.ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "Expired FX touch option requires explicit barrier_observation".into(),
            )
        })?;
        return known_cash(hit, false);
    }

    if inst.payment_status == Some(PaymentDisposition::Discharged) {
        return Err(finstack_quant_core::Error::Validation(format!(
            "future cash due {} cannot be discharged at {as_of}",
            inst.payment_date
        )));
    }

    let request = input_request(inst, curves, as_of);
    let opening_spot = request.spot()?;
    let cash_spot = if matches!(inst.spot_basis, FxSpotBasis::Cash) {
        opening_spot
    } else {
        let domestic = curves.get_discount(inst.domestic_discount_curve_id.as_str())?;
        let foreign = curves.get_discount(inst.foreign_discount_curve_id.as_str())?;
        let (cash, _, _) =
            inst.spot_basis
                .cash_rate(opening_spot, domestic.as_ref(), foreign.as_ref(), as_of)?;
        cash
    };
    let new_hit = match inst.barrier_direction {
        BarrierDirection::Up => cash_spot >= inst.barrier,
        BarrierDirection::Down => cash_spot <= inst.barrier,
    };
    if new_hit {
        return known_cash(true, true);
    }

    let crate::market_inputs::FxOptionInputs {
        spot,
        r_domestic: r_d,
        r_foreign: r_f,
        sigma,
        t,
        df_domestic: df_dom_exp,
        ..
    } = crate::market_inputs::collect_fx_option_inputs_at_spot(request, opening_spot)?;
    if t <= 0. {
        return Err(finstack_quant_core::Error::Validation(
            "live FX touch needs positive model time".into(),
        ));
    }

    let defer_factor =
        if inst.payout_timing == PayoutTiming::AtExpiry && inst.payment_date > inst.expiry {
            let df_dom_pay = curves
                .get_discount(inst.domestic_discount_curve_id.as_str())?
                .df_between_dates(as_of, inst.payment_date)?;
            let ratio = df_dom_pay / df_dom_exp;
            finstack_quant_core::validation::validate_f64_positive(
                ratio,
                "FxTouchOption deferred payment factor",
            )?;
            ratio
        } else {
            1.0
        };

    Ok(sign * defer_factor * price_touch(inst, spot, r_d, r_f, sigma, t)?)
}

/// Resolve the matrix-based spot needed by touch-option metrics.
pub(crate) fn fx_spot(inst: &FxTouchOption, curves: &MarketContext, as_of: Date) -> Result<f64> {
    input_request(inst, curves, as_of).spot()
}

pub(crate) fn input_request<'a>(
    inst: &'a FxTouchOption,
    curves: &'a MarketContext,
    as_of: Date,
) -> crate::market_inputs::FxOptionInputRequest<'a> {
    crate::market_inputs::FxOptionInputRequest {
        market: curves,
        as_of,
        base_currency: inst.base_currency,
        quote_currency: inst.quote_currency,
        expiry: inst.expiry,
        delivery: inst.expiry,
        spot_basis: inst.spot_basis,
        day_count: inst.day_count,
        domestic_discount_curve_id: &inst.domestic_discount_curve_id,
        foreign_discount_curve_id: &inst.foreign_discount_curve_id,
        vol_surface_id: inst.vol_surface_id.as_str(),
        vol_strike: Some(inst.barrier),
        instrument_pricing_overrides: &inst.instrument_pricing_overrides,
        spot_id: None,
        rate_context: "FxTouchOption",
    }
}

/// Unsigned total touch payout in quote currency at expiry/hit, discounted by the checked cash law.
fn price_touch(
    inst: &FxTouchOption,
    spot: f64,
    r_d: f64,
    r_f: f64,
    sigma: f64,
    t: f64,
) -> Result<f64> {
    use finstack_quant_models::closed_form::{BarrierCash, BarrierParams, barrier_cash};
    let cash = match (inst.touch_type, inst.payout_timing) {
        (TouchType::OneTouch, PayoutTiming::AtHit) => BarrierCash::HitAtHit,
        (TouchType::OneTouch, PayoutTiming::AtExpiry) => BarrierCash::HitAtExpiry,
        (TouchType::NoTouch, PayoutTiming::AtExpiry) => BarrierCash::NoHitAtExpiry,
        (TouchType::NoTouch, PayoutTiming::AtHit) => {
            return Err(finstack_quant_core::Error::Validation(
                "no-touch requires expiry payment".into(),
            ));
        }
    };
    let params = BarrierParams::new(spot, inst.barrier, t, r_d, r_f, sigma)?;
    barrier_cash(
        &params,
        inst.barrier_direction,
        cash,
        inst.payout_amount.amount(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{Date, DayCount};
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
    };
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::money::Money;
    use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
    use finstack_quant_core::types::Attributes;
    use finstack_quant_core::types::{CurveId, InstrumentId};
    use finstack_quant_valuations_core::instruments::{Instrument, Position};
    use std::sync::Arc;
    use time::macros::date;

    fn build_market(as_of: Date) -> MarketContext {
        let usd_curve = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (1.0, 0.970_445_533_548_508_2)])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("usd curve");
        let eur_curve = DiscountCurve::builder("EUR-OIS")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (1.0, 0.990_049_833_749_168_1)])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("eur curve");
        let vol_surface = VolSurface::builder("EURUSD-VOL")
            .expiries(&[0.25, 0.5, 1.0, 2.0])
            .secondary_values(&[0.9, 1.0, 1.1, 1.2, 1.3])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .row(&[0.15; 5])
            .row(&[0.15; 5])
            .row(&[0.15; 5])
            .row(&[0.15; 5])
            .build()
            .expect("vol surface");
        let provider = SimpleFxProvider::new();
        provider
            .set_quotes(&[(Currency::EUR, Currency::USD, 1.20)])
            .expect("valid rate");
        let fx_matrix = FxMatrix::new(Arc::new(provider), None);

        MarketContext::new()
            .insert(usd_curve)
            .expect("insert market curve")
            .insert(eur_curve)
            .expect("insert market curve")
            .insert_surface(vol_surface)
            .insert_fx(fx_matrix)
    }

    fn build_option(expiry: Date) -> FxTouchOption {
        FxTouchOption::builder()
            .id(InstrumentId::new("FX-TOUCH-TEST"))
            .position(Position::Long)
            .spot_basis(FxSpotBasis::Cash)
            .base_currency(Currency::EUR)
            .quote_currency(Currency::USD)
            .barrier(1.10)
            .touch_type(TouchType::OneTouch)
            .barrier_direction(BarrierDirection::Down)
            .payout_amount(Money::from((100_000_i64, Currency::USD)))
            .payout_timing(PayoutTiming::AtExpiry)
            .monitoring_start_date(date!(2024 - 01 - 01))
            .expiry(expiry)
            .payment_date(expiry)
            .day_count(DayCount::Act365F)
            .domestic_discount_curve_id(CurveId::new("USD-OIS"))
            .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
            .vol_surface_id(CurveId::new("EURUSD-VOL"))
            .attributes(Attributes::new())
            .build()
            .expect("fx touch option")
    }

    #[test]
    fn fx_touch_pricer_compute_pv_matches_instrument_value() {
        let as_of = date!(2024 - 01 - 01);
        let expiry = date!(2025 - 01 - 01);
        let option = build_option(expiry);
        let market = build_market(as_of);

        let via_pricer = compute_pv(&option, &market, as_of).expect("pricer pv");
        let via_instrument = option.value(&market, as_of).expect("instrument pv");

        assert!((via_pricer.amount() - via_instrument.amount()).abs() < 1e-10);
        assert_eq!(via_pricer.currency(), via_instrument.currency());
    }

    #[test]
    fn deferred_payment_date_and_negative_discriminant_match_decision_reference() {
        // Independent FX-TOUCH decision check:
        // Up barrier 1.29, spot 1.15, T=0.75 (270 Act360 days), r_d=-0.08, r_f=-0.10645,
        // sigma=0.23, USD 125,000:
        //   AtHit: 72,053.29461904; AtExpiry: 74,873.92937702.
        //   Payment 0.125y (45 Act360 days) later:
        //     OneTouch deferred: 75,626.42487750; NoTouch deferred: 58,437.09777927.
        let as_of = date!(2025 - 01 - 01);
        let expiry = as_of + time::Duration::days(270);
        let pay_later = expiry + time::Duration::days(45);
        let flat = |id: &str, rate: f64| {
            DiscountCurve::from_zero_rates(
                id,
                as_of,
                &[(0.0, rate), (1.0, rate)],
                finstack_quant_core::math::Compounding::Continuous,
                DayCount::Act360,
                finstack_quant_core::math::interp::InterpStyle::LogLinear,
                finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
            )
            .expect("flat curve")
        };
        let provider = SimpleFxProvider::new();
        provider
            .set_quotes(&[(Currency::EUR, Currency::USD, 1.15)])
            .expect("spot");
        let market = MarketContext::new()
            .insert(flat("USD-OIS", -0.08))
            .expect("usd")
            .insert(flat("EUR-OIS", -0.10645))
            .expect("eur")
            .insert_fx(FxMatrix::new(Arc::new(provider), None));

        let mut opt = FxTouchOption::builder()
            .id(InstrumentId::new("FXTOUCH-DECISION-REF"))
            .position(Position::Long)
            .spot_basis(FxSpotBasis::Cash)
            .base_currency(Currency::EUR)
            .quote_currency(Currency::USD)
            .barrier(1.29)
            .touch_type(TouchType::OneTouch)
            .barrier_direction(BarrierDirection::Up)
            .payout_amount(Money::from((125_000_i64, Currency::USD)))
            .payout_timing(PayoutTiming::AtHit)
            .monitoring_start_date(as_of)
            .expiry(expiry)
            .payment_date(expiry)
            .day_count(DayCount::Act360)
            .domestic_discount_curve_id(CurveId::new("USD-OIS"))
            .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
            .vol_surface_id(CurveId::new("EURUSD-VOL"))
            .attributes(Attributes::new())
            .build()
            .expect("touch");
        opt.instrument_pricing_overrides
            .market_quotes
            .implied_volatility = Some(0.23);

        let at_hit = opt.value(&market, as_of).expect("at hit").amount();
        assert!((at_hit - 72_053.294_619_04).abs() < 1e-4, "at_hit={at_hit}");

        opt.payout_timing = PayoutTiming::AtExpiry;
        let at_expiry = opt.value(&market, as_of).expect("at expiry").amount();
        assert!(
            (at_expiry - 74_873.929_377_02).abs() < 1e-4,
            "at_expiry={at_expiry}"
        );

        opt.payment_date = pay_later;
        let deferred_hit = opt.value(&market, as_of).expect("deferred hit").amount();
        assert!(
            (deferred_hit - 75_626.424_877_50).abs() < 1e-4,
            "deferred_hit={deferred_hit}"
        );

        opt.touch_type = TouchType::NoTouch;
        let deferred_surv = opt.value(&market, as_of).expect("deferred surv").amount();
        assert!(
            (deferred_surv - 58_437.097_779_27).abs() < 1e-4,
            "deferred_surv={deferred_surv}"
        );

        opt.position = Position::Short;
        let short_surv = opt.value(&market, as_of).expect("short surv").amount();
        assert!((short_surv + 58_437.097_779_27).abs() < 1e-4);
    }

    fn build_no_touch(
        expiry: Date,
        timing: PayoutTiming,
    ) -> finstack_quant_core::Result<FxTouchOption> {
        FxTouchOption::builder()
            .id(InstrumentId::new("FX-NOTOUCH-TEST"))
            .position(Position::Long)
            .spot_basis(FxSpotBasis::Cash)
            .base_currency(Currency::EUR)
            .quote_currency(Currency::USD)
            .barrier(1.10)
            .touch_type(TouchType::NoTouch)
            .barrier_direction(BarrierDirection::Down)
            .payout_amount(Money::from((100_000_i64, Currency::USD)))
            .payout_timing(timing)
            .monitoring_start_date(date!(2024 - 01 - 01))
            .expiry(expiry)
            .payment_date(expiry)
            .day_count(DayCount::Act365F)
            .domestic_discount_curve_id(CurveId::new("USD-OIS"))
            .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
            .vol_surface_id(CurveId::new("EURUSD-VOL"))
            .attributes(Attributes::new())
            .build()
    }

    #[test]
    fn no_touch_at_hit_is_rejected_during_construction() {
        let expiry = date!(2025 - 01 - 01);
        build_no_touch(expiry, PayoutTiming::AtExpiry).expect("no-touch at-expiry must construct");
        let error = build_no_touch(expiry, PayoutTiming::AtHit)
            .expect_err("no-touch at-hit must be rejected");
        assert!(error.to_string().contains("must be at_expiry"));
    }

    #[test]
    fn future_touch_monitoring_is_rejected_before_market_lookup() {
        let as_of = date!(2024 - 01 - 01);
        let mut option = build_option(date!(2025 - 01 - 01));
        option.monitoring_start_date = Some(option.expiry);
        for observed in [
            None,
            Some(FxBarrierObservation::not_breached(
                as_of, "WMR-4PM", "london",
            )),
            Some(FxBarrierObservation::breached(
                option.expiry,
                1.05,
                "WMR-4PM",
                "london",
            )),
        ] {
            option.barrier_observation = observed;
            let error = option
                .value(&MarketContext::new(), as_of)
                .expect_err("future monitoring");
            assert!(matches!(error, finstack_quant_core::Error::Validation(_)));
        }
    }

    #[test]
    fn zero_vol_no_touch_preserves_certain_payment() {
        let as_of = date!(2024 - 01 - 01);
        let expiry = date!(2025 - 01 - 01);
        let market = build_market(as_of)
            .insert(
                DiscountCurve::builder("EUR-OIS")
                    .base_date(as_of)
                    .day_count(DayCount::Act365F)
                    .knots([(0.0, 1.0), (1.0, 0.970_445_533_548_508_2)])
                    .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                    .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                    .build()
                    .expect("flat curve"),
            )
            .expect("insert market curve");
        let mut option = build_option(expiry);
        option
            .instrument_pricing_overrides
            .market_quotes
            .implied_volatility = Some(0.0);
        for (direction, barrier) in [(BarrierDirection::Down, 1.10), (BarrierDirection::Up, 1.30)] {
            option.barrier_direction = direction;
            option.barrier = barrier;
            option.touch_type = TouchType::NoTouch;
            let no_touch = option.value(&market, as_of).expect("no touch").amount();
            assert!((no_touch - 97_036.577_417_974_23).abs() < 1e-8);
            option.touch_type = TouchType::OneTouch;
            assert_eq!(
                option.value(&market, as_of).expect("one touch").amount(),
                0.0
            );
        }
    }

    #[test]
    fn zero_vol_touch_uses_drift_and_contractual_payment_time() {
        let as_of = date!(2024 - 01 - 01);
        let expiry = date!(2025 - 01 - 01);
        for (direction, domestic, foreign, trigger, distant, hit_pv, expiry_pv) in [
            (
                BarrierDirection::Up,
                0.03_f64,
                0.01_f64,
                1.212_060_200_501_001_5,
                1.248_972_929_030_865_8,
                98_511.193_960_306_26,
                97_036.577_417_974_23,
            ),
            (
                BarrierDirection::Down,
                0.01,
                0.03,
                1.188_059_800_499_001_7,
                1.152_947_326_982_787_7,
                99_501.247_919_268_24,
                99_002.270_946_775_58,
            ),
        ] {
            let mut market = build_market(as_of);
            for (id, rate) in [("USD-OIS", domestic), ("EUR-OIS", foreign)] {
                market = market
                    .insert(
                        DiscountCurve::builder(id)
                            .base_date(as_of)
                            .day_count(DayCount::Act365F)
                            .knots([
                                (0.0, 1.0),
                                (
                                    1.0,
                                    finstack_quant_core::math::Compounding::Continuous
                                        .df_from_rate(rate, 1.0)
                                        .expect("continuous zero rate"),
                                ),
                            ])
                            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                            .extrapolation(
                                finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
                            )
                            .build()
                            .expect("flat curve"),
                    )
                    .expect("insert market curve");
            }
            let mut option = build_option(expiry);
            option.barrier_direction = direction;
            option.barrier = trigger;
            option
                .instrument_pricing_overrides
                .market_quotes
                .implied_volatility = Some(0.0);
            option.payout_timing = PayoutTiming::AtHit;
            let at_hit = option.value(&market, as_of).expect("hit payment").amount();
            assert!((at_hit - hit_pv).abs() < 1e-7);
            option.payout_timing = PayoutTiming::AtExpiry;
            let at_expiry = option
                .value(&market, as_of)
                .expect("expiry payment")
                .amount();
            assert!((at_expiry - expiry_pv).abs() < 1e-8);
            assert!(at_hit > at_expiry);
            option.touch_type = TouchType::NoTouch;
            assert_eq!(
                option.value(&market, as_of).expect("no touch").amount(),
                0.0
            );

            option.barrier = distant;
            assert!(
                (option.value(&market, as_of).expect("survival").amount() - expiry_pv).abs() < 1e-8
            );
            option.touch_type = TouchType::OneTouch;
            assert_eq!(option.value(&market, as_of).expect("miss").amount(), 0.0);
        }
    }

    #[test]
    fn historical_one_touch_obligation_survives_expiry_until_discharge() {
        use finstack_quant_valuations_core::instruments::AtHitPayment;
        let mut option = FxTouchOption::example().unwrap();
        option.expiry = date!(2025 - 01 - 01);
        option.payment_date = date!(2025 - 01 - 01);
        option.payout_timing = PayoutTiming::AtHit;
        let hit_date = date!(2024 - 12 - 31);
        let due_date = date!(2025 - 01 - 02);
        option.barrier_observation = Some(FxBarrierObservation::breached(
            hit_date, 1.04, "WMR-4PM", "london",
        ));
        let market = MarketContext::new();
        assert!(option.value(&market, due_date).is_err());
        option.at_hit_payment = Some(AtHitPayment::Unpaid { hit_date, due_date });
        assert_eq!(
            option.value(&market, due_date).unwrap(),
            Money::from((1_000_000_i64, Currency::USD))
        );
        option.at_hit_payment = Some(AtHitPayment::Discharged {
            hit_date,
            discharge_date: due_date,
        });
        assert_eq!(
            option.value(&market, due_date).unwrap(),
            Money::zero(Currency::USD)
        );
    }

    #[test]
    fn post_expiry_deferred_payout_survives_until_payment_date_or_discharge() {
        // FX-TOUCH decision check: Jan 7-12 window, up barrier 1.25, Jan 10 equality hit,
        // USD 20,000 due Jan 14 is worth USD 19,940 at DF 0.997 and USD 20,000 on unpaid due day.
        let hit_date = date!(2025 - 01 - 10);
        let expiry = date!(2025 - 01 - 12);
        let post_expiry = date!(2025 - 01 - 13);
        let due = date!(2025 - 01 - 14);
        let dt = DayCount::Act365F
            .year_fraction(
                post_expiry,
                due,
                finstack_quant_core::dates::DayCountContext::default(),
            )
            .expect("dt");
        let usd = DiscountCurve::builder("USD-OIS")
            .base_date(post_expiry)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (dt, 0.997), (1.0, 0.96)])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("usd");
        let market = MarketContext::new().insert(usd).expect("usd");

        let mut opt = FxTouchOption::builder()
            .id(InstrumentId::new("FXTOUCH-DEFERRED-POST"))
            .position(Position::Long)
            .spot_basis(FxSpotBasis::Cash)
            .base_currency(Currency::EUR)
            .quote_currency(Currency::USD)
            .barrier(1.25)
            .touch_type(TouchType::OneTouch)
            .barrier_direction(BarrierDirection::Up)
            .payout_amount(Money::from((20_000_i64, Currency::USD)))
            .payout_timing(PayoutTiming::AtExpiry)
            .monitoring_start_date(date!(2025 - 01 - 07))
            .expiry(expiry)
            .payment_date(due)
            .barrier_observation_opt(Some(FxBarrierObservation::breached(
                hit_date, 1.25, "WMR-4PM", "london",
            )))
            .day_count(DayCount::Act365F)
            .domestic_discount_curve_id(CurveId::new("USD-OIS"))
            .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
            .vol_surface_id(CurveId::new("EURUSD-VOL"))
            .attributes(Attributes::new())
            .build()
            .expect("touch");

        let pv_post = opt
            .value(&market, post_expiry)
            .expect("post expiry")
            .amount();
        assert!((pv_post - 19_940.0).abs() < 1e-8, "pv_post={pv_post}");

        // On due day, requires explicit payment_status; Pending pays par without curves.
        assert!(opt.value(&MarketContext::new(), due).is_err());
        opt.payment_status = Some(PaymentDisposition::Pending);
        assert_eq!(
            opt.value(&MarketContext::new(), due).expect("due day"),
            Money::from((20_000_i64, Currency::USD))
        );
        // Discharged pays 0.
        opt.payment_status = Some(PaymentDisposition::Discharged);
        assert_eq!(
            opt.value(&MarketContext::new(), due).expect("discharged"),
            Money::zero(Currency::USD)
        );
    }

    #[test]
    fn negative_rate_quadrature_converges_for_at_hit_one_touch() {
        let mut option = build_option(date!(2025 - 01 - 01));
        option.touch_type = TouchType::OneTouch;
        option.barrier_direction = BarrierDirection::Down;
        option.payout_timing = PayoutTiming::AtHit;
        let pv = price_touch(&option, 1.20, -0.05, -0.05, 0.20, 1.0)
            .expect("lambda^2 < 0 quadrature should succeed");
        let expected = 70_206.406_625_301_49;
        assert!(
            (pv - expected).abs() < 1e-4,
            "quadrature touch pv={pv}, expected {expected}"
        );
    }
}
