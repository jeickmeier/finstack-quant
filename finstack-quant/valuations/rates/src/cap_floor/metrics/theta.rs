//! Theta calculator for interest rate options.
//!
//! Hold opening curves and volatility fixed until the next fixing or last
//! payment. Theta is the ex-payment PV change plus coupon receipts less any
//! premium settled during that roll.

use crate::cap_floor::CapFloor;
use crate::cap_floor::pricing::projection::{resolve_optioned_coupon, term_index_rate};
use finstack_quant_cashflows::fixings::{ProjectedFixing, project_fixing_observations};
use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::fixings::{fixing_series_id, validate_fixing_index_id};
use finstack_quant_models::types::OptionType;
use finstack_quant_valuations_core::metrics::sensitivities::theta::{
    calculate_theta_date, theta_period,
};
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext, MetricId};

/// Theta calculator (bump-and-reprice with customizable period)
pub(crate) struct ThetaCalculator;

impl MetricCalculator for ThetaCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let option: &CapFloor = context.instrument_as()?;

        let as_of = context.as_of;
        let limit = next_option_theta_expiry(option, &context.curves, as_of)?.unwrap_or(as_of);
        let rolled_date = calculate_theta_date(as_of, theta_period(context), Some(limit))?;
        let (cash, roll_down) = if rolled_date > as_of {
            let (market, cash) = theta_roll(option, &context.curves, as_of, rolled_date)?;
            let rolled = context.reprice_money(&market, rolled_date)?;
            (cash, rolled.amount() - context.base_value.amount())
        } else {
            (0.0, 0.0)
        };
        context.computed.insert(MetricId::ThetaCarry, cash);
        context.computed.insert(MetricId::ThetaRollDown, roll_down);
        context.computed.insert(
            MetricId::ThetaPeriodDays,
            (rolled_date - as_of).whole_days().max(0) as f64,
        );
        Ok(cash + roll_down)
    }
}

fn cap_fixing_series_id(option: &CapFloor) -> Result<String> {
    let index_id = validate_fixing_index_id(option.contractual_index())?;
    Ok(fixing_series_id(index_id))
}

/// Project fixings for surviving coupons and settle cash in (as_of, rolled_date].
fn theta_roll(
    option: &CapFloor,
    market: &MarketContext,
    as_of: Date,
    rolled_date: Date,
) -> Result<(MarketContext, f64)> {
    let series_id = cap_fixing_series_id(option)?;
    let mut cash = option
        .premium
        .filter(|(date, _)| *date > as_of && *date <= rolled_date)
        .map_or(0.0, |(_, premium)| -premium.amount());
    let direction = OptionType::from(option.rate_option_type.is_cap());
    let strike = option.strike_f64()?;
    // The publication clock determines when observations enter the closing
    // information set. A prior overnight value date can still be unpublished.
    let mut fixings = Vec::new();
    for period in option.pricing_periods()? {
        if period.payment_date <= as_of {
            continue;
        }
        if period.payment_date <= rolled_date {
            // The roll stops at the next live fixing. Settling coupons use
            // their opening fixings (including any spread) without discount.
            let coupon = resolve_optioned_coupon(option, &period, market, as_of)?;
            cash += option.notional.amount()
                * coupon.accrual_year_fraction
                * direction.intrinsic(coupon.forward, strike);
            continue;
        }
        if option.overnight_coupon.is_some() {
            let coupon = resolve_optioned_coupon(option, &period, market, as_of)?;
            fixings.extend(
                coupon
                    .observation_exposures
                    .into_iter()
                    .filter(|obs| obs.observation_start <= rolled_date)
                    .map(|obs| ProjectedFixing {
                        series_id: series_id.clone(),
                        date: obs.observation_start,
                        value: Some(obs.projected_rate),
                    }),
            );
        } else {
            let date = period.reset_date.unwrap_or(period.accrual_start);
            let publication = finstack_quant_cashflows::builder::rate_publication_date(
                option.contractual_index(),
                date,
            )?;
            if publication >= as_of && publication <= rolled_date {
                fixings.push(ProjectedFixing {
                    series_id: series_id.clone(),
                    date,
                    value: Some(term_index_rate(option, &period, market, as_of)?),
                });
            }
        }
    }
    let rolled = project_fixing_observations(market, &fixings, as_of, rolled_date)?;
    Ok((rolled, cash))
}

fn next_option_theta_expiry(
    option: &CapFloor,
    market: &finstack_quant_core::market_data::context::MarketContext,
    as_of: Date,
) -> Result<Option<Date>> {
    let mut final_payment = option
        .premium
        .map(|(date, _)| date)
        .filter(|date| *date > as_of);
    let mut has_unpublished_same_day = false;
    for period in option.pricing_periods()? {
        if period.payment_date <= as_of {
            continue;
        }
        final_payment = Some(final_payment.map_or(period.payment_date, |current: Date| {
            current.max(period.payment_date)
        }));
        let fixed_before_valuation = if option.overnight_coupon.is_some() {
            period.accrual_end < as_of
        } else {
            period.reset_date.unwrap_or(period.accrual_start) < as_of
        };
        if fixed_before_valuation {
            continue;
        }
        let fixing_date = resolve_optioned_coupon(option, &period, market, as_of)?.fixing_date;
        if option.overnight_coupon.is_some() {
            if fixing_date >= as_of {
                return Ok(Some(fixing_date));
            }
        } else if fixing_date > as_of {
            return Ok(Some(fixing_date));
        } else if fixing_date == as_of
            && !market.get_fixing_published(option.contractual_index(), as_of)
        {
            has_unpublished_same_day = true;
        }
    }
    if has_unpublished_same_day {
        // Only cap theta at `as_of` when no later period with a future fixing
        // remains (e.g. a single caplet resetting today with no FIXING series).
        return Ok(Some(as_of));
    }
    Ok(final_payment)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cap_floor::RateOptionType;
    use crate::cap_floor::{OvernightCouponConvention, OvernightSpreadCompounding};
    use finstack_quant_cashflows::builder::FloatingLegCompounding;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::scalars::{
        ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
    };
    use finstack_quant_core::market_data::term_structures::ForwardCurve;
    use finstack_quant_core::money::Money;
    use time::macros::date;

    #[test]
    fn theta_settles_the_fixed_payoff_and_holder_premium_exactly_once() {
        use finstack_quant_core::dates::Tenor;
        use finstack_quant_core::market_data::term_structures::DiscountCurve;
        use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};

        let as_of = date!(2024 - 04 - 02);
        let maturity = date!(2024 - 04 - 03);
        let mut option = CapFloor::example().expect("cap");
        option.forward_curve_id = "TEST-TERM-3M".into();
        option.maturity = maturity;
        option.spread_bp = 50.into();
        option.metric_pricing_overrides.theta_period = Some(Tenor::weekly());
        option.premium = Some((maturity, Money::from((1_000_i64, Currency::USD))));
        for (kind, fixing, payoff_rate) in [
            (RateOptionType::Caplet, 0.05, 0.025),
            (RateOptionType::Floorlet, 0.02, 0.005),
            (RateOptionType::Caplet, 0.02, 0.0),
        ] {
            option.rate_option_type = kind;
            let market = MarketContext::new()
                .insert(
                    DiscountCurve::flat("USD-OIS", as_of, 0.05, DayCount::Act365F).expect("disc"),
                )
                .expect("discount")
                .insert_series(
                    ScalarTimeSeries::new(
                        "FIXING:TEST-TERM-3M",
                        vec![(option.start_date, fixing)],
                        Some(Currency::USD),
                        SeriesInterpolation::Linear,
                        SeriesExtrapolation::Flat,
                    )
                    .expect("term fixing"),
                );
            let cash = 10_000_000.0 * (91.0 / 360.0) * payoff_rate - 1_000.0;
            let roll_down = -option
                .value(&market, as_of)
                .expect("opening value")
                .amount();
            let expected = [
                (MetricId::ThetaCarry, cash),
                (MetricId::ThetaRollDown, roll_down),
                (MetricId::ThetaPeriodDays, 1.0),
                (MetricId::Theta, cash + roll_down),
            ];
            let price = |date, ids: &[MetricId]| {
                option
                    .price_with_metrics(&market, date, ids, PricingOptions::default())
                    .expect("theta components")
            };
            let ids = expected.each_ref().map(|(id, _)| id.clone());
            let joint = price(as_of, &ids);
            let settled = price(maturity, &ids);
            for (id, value) in expected {
                let direct = price(as_of, std::slice::from_ref(&id));
                let actual = direct.metric(id.clone()).expect("direct component");
                assert!(
                    (actual - value).abs() < 1e-8,
                    "{id} = {actual}, expected {value}"
                );
                assert_eq!(joint.metric(id.clone()), Some(actual));
                assert_eq!(settled.metric(id), Some(0.0));
            }
        }
    }

    #[test]
    fn theta_expiry_uses_shared_rfr_cutoff_fixing() {
        let as_of = date!(2024 - 01 - 02);
        let mut option = CapFloor::new(crate::cap_floor::CapFloorParams {
            id: "RFR-THETA-FIXING".into(),
            rate_option_type: RateOptionType::Caplet,
            notional: Money::from((1_000_000_i64, Currency::USD)),
            strike: 0.05,
            start_date: date!(2024 - 01 - 03),
            maturity: date!(2024 - 04 - 03),
            frequency: None,
            day_count: DayCount::Act360,
            discount_curve_id: "USD-OIS".into(),
            index_id: None,
            forward_curve_id: "USD-SOFR-OIS".into(),
            vol_surface_id: "USD-CAP-VOL".into(),
        })
        .expect("caplet");
        option.overnight_coupon = Some(OvernightCouponConvention {
            compounding: FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days: 1 },
            payment_lag_days: 2,
            fixing_calendar_id: Some("usny".into()),
            payment_calendar_id: Some("usny".into()),
            spread_compounding: OvernightSpreadCompounding::Exclude,
        });
        let market = MarketContext::new()
            .insert(
                ForwardCurve::flat("USD-SOFR-OIS", as_of, 0.05, DayCount::Act360).expect("forward"),
            )
            .expect("insert market curve");

        let next = next_option_theta_expiry(&option, &market, as_of)
            .expect("theta expiry")
            .expect("next fixing");

        assert_eq!(next, date!(2024 - 04 - 01));
    }

    #[test]
    fn overnight_theta_roll_holds_raw_fixings_and_preserves_published_history() {
        use finstack_quant_core::dates::Tenor;
        use finstack_quant_core::market_data::term_structures::DiscountCurve;
        use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
        use finstack_quant_valuations_core::metrics::MetricId;
        let as_of = date!(2024 - 01 - 05);
        let accrual_start = date!(2024 - 01 - 04);
        let monday = date!(2024 - 01 - 08);
        let mut option = CapFloor::new(crate::cap_floor::CapFloorParams {
            id: "SOFR-THETA-ROLL".into(),
            rate_option_type: RateOptionType::Caplet,
            notional: Money::from((1_000_000_i64, Currency::USD)),
            strike: 0.04,
            start_date: accrual_start,
            maturity: date!(2024 - 01 - 12),
            frequency: None,
            day_count: DayCount::Act360,
            discount_curve_id: "USD-DISC".into(),
            index_id: Some("USD-SOFR".into()),
            forward_curve_id: "USD-PROJ".into(),
            vol_surface_id: "UNUSED".into(),
        })
        .expect("caplet");
        option.spread_bp = 150.into();
        option.vol_type = crate::cap_floor::CapFloorVolType::Normal;
        option
            .instrument_pricing_overrides
            .market_quotes
            .implied_volatility = Some(0.01);
        option.metric_pricing_overrides.theta_period = Some(Tenor::monthly());
        option.overnight_coupon = Some(OvernightCouponConvention {
            compounding: FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days: 1 },
            payment_lag_days: 2,
            fixing_calendar_id: Some("usny".into()),
            payment_calendar_id: Some("usny".into()),
            spread_compounding: OvernightSpreadCompounding::Include,
        });
        let curve = ForwardCurve::flat("USD-PROJ", as_of, 0.04, DayCount::Act360).expect("curve");
        let monday_rate = curve
            .rate_between_dates(monday, date!(2024 - 01 - 09), 1.0 / 360.0)
            .expect("Monday fixing");
        let friday_rate = curve
            .rate_between_dates(as_of, monday, 3.0 / 360.0)
            .expect("weekend fixing");
        let market = MarketContext::new()
            .insert(curve)
            .expect("projection source")
            .insert(
                DiscountCurve::flat("USD-DISC", as_of, 0.035, DayCount::Act365F)
                    .expect("discount curve"),
            )
            .expect("discount");
        let market = market
            .with_published_fixings(as_of, vec!["USD-SOFR".into()])
            .expect("Friday SOFR publication");
        let period = option.pricing_periods().expect("periods").remove(0);
        // Thursday's overnight fixing has already been released at the Friday cutoff.
        assert!(theta_roll(&option, &market, as_of, monday).is_err());
        let with_history = market.insert_series(
            ScalarTimeSeries::new(
                "FIXING:USD-SOFR",
                vec![(accrual_start, 0.03), (monday, 0.07)],
                Some(Currency::USD),
                SeriesInterpolation::Linear,
                SeriesExtrapolation::Flat,
            )
            .expect("recorded fixings"),
        );
        let expiry = next_option_theta_expiry(&option, &with_history, as_of).expect("expiry");
        let rolled_date = calculate_theta_date(as_of, Tenor::monthly(), expiry).expect("roll");
        // The caplet's final observation precedes its Friday maturity by two working days.
        assert_eq!(rolled_date, date!(2024 - 01 - 10));
        assert!(resolve_optioned_coupon(&option, &period, &with_history, rolled_date).is_err());
        let (rolled, cash) =
            theta_roll(&option, &with_history, as_of, rolled_date).expect("carry fixings");
        assert_eq!(cash, 0.0);
        let series = rolled
            .get_series("FIXING:USD-SOFR")
            .expect("rolled fixings");
        assert_eq!(series.interpolation(), SeriesInterpolation::Linear);
        assert_eq!(series.extrapolation(), SeriesExtrapolation::Flat);
        assert_eq!(
            series
                .get_value_exact(accrual_start)
                .expect("historic fixing"),
            0.03
        );
        assert!(
            (series
                .get_value_exact(monday)
                .expect("projected Monday fixing")
                - monday_rate)
                .abs()
                < 1e-12
        );
        assert_eq!(
            with_history
                .get_series("FIXING:USD-SOFR")
                .expect("opening series")
                .get_value_exact(monday)
                .expect("preloaded future fixing"),
            0.07
        );
        assert!(
            (series.get_value_exact(as_of).expect("crossed fixing") - friday_rate).abs() < 1e-12
        );
        assert!(series.get_value_exact(rolled_date).is_err());
        assert_eq!(series.observations().len(), 4);
        let coupon =
            resolve_optioned_coupon(&option, &period, &rolled, rolled_date).expect("rolled coupon");
        assert_eq!(coupon.fixing_date, rolled_date);
        // Reprice on the actual bounded horizon with its four independently
        // specified observations. The January 10 fixing is still live that morning.
        let tuesday = date!(2024 - 01 - 09);
        let tuesday_rate = with_history
            .get_forward("USD-PROJ")
            .expect("projection curve")
            .rate_between_dates(tuesday, rolled_date, 1.0 / 360.0)
            .expect("Tuesday fixing");
        let manual = with_history.clone().insert_series(
            ScalarTimeSeries::new(
                "FIXING:USD-SOFR",
                vec![
                    (accrual_start, 0.03),
                    (as_of, friday_rate),
                    (monday, monday_rate),
                    (tuesday, tuesday_rate),
                ],
                Some(Currency::USD),
                SeriesInterpolation::Linear,
                SeriesExtrapolation::Flat,
            )
            .expect("manual horizon fixings"),
        );
        let manual = manual.roll_fixing_publications(as_of, rolled_date);
        let expected = option
            .value(&manual, rolled_date)
            .expect("manual horizon PV")
            .amount()
            - option
                .value(&with_history, as_of)
                .expect("base PV")
                .amount();
        let result = option
            .price_with_metrics(
                &with_history,
                as_of,
                &[MetricId::Theta],
                PricingOptions::default(),
            )
            .expect("monthly caplet theta");
        assert_eq!(
            result.metric(MetricId::ThetaPeriodDays),
            Some((rolled_date - as_of).whole_days() as f64)
        );
        let actual = result.measures["theta"];
        assert!((actual - expected).abs() < 1e-8, "{actual} vs {expected}");

        assert!(
            with_history
                .get_series("FIXING:USD-SOFR")
                .expect("base series")
                .get_value_exact(as_of)
                .is_err()
        );
    }

    #[test]
    fn theta_skips_paid_period_before_resolving_fixing() {
        let as_of = date!(2025 - 04 - 03);
        let option = CapFloor::new(crate::cap_floor::CapFloorParams {
            id: "PAID-THETA".into(),
            rate_option_type: RateOptionType::Caplet,
            notional: Money::from((1_000_000_i64, Currency::USD)),
            strike: 0.05,
            start_date: date!(2025 - 01 - 02),
            maturity: date!(2025 - 04 - 02),
            frequency: None,
            day_count: DayCount::Act360,
            discount_curve_id: "USD-OIS".into(),
            index_id: None,
            forward_curve_id: "TEST-TERM-3M".into(),
            vol_surface_id: "USD-CAP-VOL".into(),
        })
        .expect("caplet");

        let next = next_option_theta_expiry(&option, &MarketContext::new(), as_of)
            .expect("paid period should not resolve missing fixings");

        assert_eq!(next, None);
    }

    #[test]
    fn theta_uses_delayed_payment_after_contractual_maturity() {
        let as_of = date!(2025 - 04 - 03);
        let mut option = CapFloor::new(crate::cap_floor::CapFloorParams {
            id: "DELAYED-THETA".into(),
            rate_option_type: RateOptionType::Caplet,
            notional: Money::from((1_000_000_i64, Currency::USD)),
            strike: 0.05,
            start_date: date!(2025 - 01 - 02),
            maturity: date!(2025 - 04 - 02),
            frequency: None,
            day_count: DayCount::Act360,
            discount_curve_id: "USD-OIS".into(),
            index_id: None,
            forward_curve_id: "USD-SOFR-OIS".into(),
            vol_surface_id: "USD-CAP-VOL".into(),
        })
        .expect("caplet");
        option.overnight_coupon = Some(OvernightCouponConvention {
            compounding: FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days: 1 },
            payment_lag_days: 2,
            fixing_calendar_id: Some("usny".into()),
            payment_calendar_id: Some("usny".into()),
            spread_compounding: OvernightSpreadCompounding::Exclude,
        });

        let next = next_option_theta_expiry(&option, &MarketContext::new(), as_of)
            .expect("fixed delayed period should not re-resolve fixings");

        assert_eq!(next, Some(date!(2025 - 04 - 04)));
    }

    #[test]
    fn theta_expiry_does_not_freeze_on_reset_day_of_multi_period_cap() {
        use finstack_quant_core::market_data::surfaces::{
            VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
        };
        use finstack_quant_core::market_data::term_structures::DiscountCurve;
        use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
        use finstack_quant_valuations_core::metrics::MetricId;

        let as_of = date!(2024 - 01 - 02);
        let option = CapFloor::new(crate::cap_floor::CapFloorParams {
            id: "RESET-DAY-CAP".into(),
            rate_option_type: RateOptionType::Cap,
            notional: Money::from((1_000_000_i64, Currency::USD)),
            strike: 0.05,
            start_date: as_of,
            maturity: date!(2024 - 07 - 02),
            frequency: Some(finstack_quant_core::dates::Tenor::quarterly()),
            day_count: DayCount::Act360,
            discount_curve_id: "USD-OIS".into(),
            index_id: None,
            forward_curve_id: "TEST-TERM-3M".into(),
            vol_surface_id: "USD-CAP-VOL".into(),
        })
        .expect("cap");
        let surface = VolSurface::builder("USD-CAP-VOL")
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .expiries(&[0.25, 0.5, 1.0])
            .secondary_values(&[0.03, 0.05, 0.08])
            .row(&[0.25, 0.25, 0.25])
            .row(&[0.25, 0.25, 0.25])
            .row(&[0.25, 0.25, 0.25])
            .build()
            .expect("surface");
        let market = MarketContext::new()
            .insert(DiscountCurve::flat("USD-OIS", as_of, 0.05, DayCount::Act365F).expect("disc"))
            .expect("insert disc")
            .insert(ForwardCurve::flat("TEST-TERM-3M", as_of, 0.05, DayCount::Act360).expect("fwd"))
            .expect("insert fwd")
            .insert_surface(surface);

        let next = next_option_theta_expiry(&option, &market, as_of)
            .expect("theta expiry")
            .expect("future reset or payment date");
        assert!(
            next > as_of,
            "same-day fixing on multi-period cap must not clamp theta horizon to as_of, got {next}"
        );

        let theta = option
            .price_with_metrics(
                &market,
                as_of,
                &[MetricId::Theta],
                PricingOptions::default(),
            )
            .expect("multi-period cap theta on reset date")
            .measures["theta"];
        assert!(
            theta.is_finite() && theta.abs() > 0.0,
            "multi-period cap theta on reset day must reflect live caplet decay, got {theta}"
        );
    }
}
