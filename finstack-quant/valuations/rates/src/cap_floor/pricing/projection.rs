//! Canonical optioned-coupon projection for every cap/floor pathway.

use crate::cap_floor::{CapFloor, OvernightSpreadCompounding};
use finstack_quant_cashflows::builder::SchedulePeriod;
use finstack_quant_core::dates::{Date, DayCount, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
#[cfg(test)]
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_valuations_core::instruments::pricing::overnight::{
    OvernightCouponProjectionInput, OvernightObservationExposure, OvernightProjectionCurve,
    project_overnight_coupon, resolve_overnight_fixing_calendar,
};

/// Resolved economics for one optioned cap/floor coupon.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct OptionedCouponProjection {
    /// Projected equivalent annual coupon rate.
    pub forward: f64,
    /// Deterministic spread added after projecting the stochastic index.
    pub additive_spread: f64,
    /// Contractual date on which the optioned coupon is fully determined.
    pub fixing_date: Date,
    /// Contractual payment date after any overnight payment delay.
    pub payment_date: Date,
    /// Accrual fraction multiplying the option payoff.
    pub accrual_year_fraction: f64,
    /// Sensitivity to a parallel bump of projected overnight factors.
    pub parallel_forward_sensitivity: f64,
    /// Second sensitivity to the same parallel projected-forward bump.
    pub parallel_forward_second_sensitivity: f64,
    /// Whether this is a compounded overnight rather than term-index coupon.
    pub is_compounded_overnight: bool,
    /// Date-specific stochastic exposures for compounded overnight observations.
    pub observation_exposures: Vec<OvernightObservationExposure>,
}

/// Canonical market inputs shared by standard pricing, HW pricing, Greeks, and implied vol.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct OptionedCapletInputs {
    /// Resolved contractual coupon and dates.
    pub coupon: OptionedCouponProjection,
    /// Discount factor from valuation to contractual payment.
    pub discount_factor: f64,
    /// ACT/365F option time to the contractual final fixing.
    pub time_to_fixing: f64,
}

fn fixing_series_id(cap_floor: &CapFloor) -> finstack_quant_core::Result<String> {
    let index_id = finstack_quant_core::market_data::fixings::validate_fixing_index_id(
        cap_floor.contractual_index(),
    )?;
    Ok(finstack_quant_core::market_data::fixings::fixing_series_id(
        index_id,
    ))
}

/// Resolve the exact coupon projection consumed by pricing, HW, and metrics.
pub(crate) fn resolve_optioned_coupon(
    cap_floor: &CapFloor,
    period: &SchedulePeriod,
    market: &MarketContext,
    as_of: Date,
) -> finstack_quant_core::Result<OptionedCouponProjection> {
    let spread = cap_floor.spread_rate()?;

    if let Some(overnight) = &cap_floor.overnight_coupon {
        market.validate_projection_index(
            &cap_floor.forward_curve_id,
            &cap_floor.contractual_index().into(),
        )?;
        let forward_curve = match market.get_forward(cap_floor.forward_curve_id.as_ref()) {
            Ok(curve) => Some(curve),
            Err(_) if cap_floor.forward_curve_id == cap_floor.discount_curve_id => None,
            Err(error) => return Err(error),
        };
        let discount_projection = if forward_curve.is_none()
            && cap_floor.forward_curve_id == cap_floor.discount_curve_id
        {
            Some(market.get_discounting(cap_floor.discount_curve_id.as_ref())?)
        } else {
            None
        };
        let projection_curve = if let Some(curve) = &forward_curve {
            OvernightProjectionCurve::Forward(curve.as_ref())
        } else {
            let curve = discount_projection.as_ref().ok_or_else(|| {
                finstack_quant_core::Error::Validation(format!(
                    "CapFloor '{}' has no projection curve '{}'",
                    cap_floor.id, cap_floor.forward_curve_id
                ))
            })?;
            OvernightProjectionCurve::Discount(curve.as_ref())
        };
        let calendar_id = overnight
            .fixing_calendar_id
            .as_deref()
            .or(cap_floor.calendar_id.as_deref());
        let calendar = resolve_overnight_fixing_calendar(
            calendar_id,
            cap_floor.notional.currency(),
            &format!("CapFloor '{}'", cap_floor.id),
        )?;
        let series_id = fixing_series_id(cap_floor)?;
        let fixings = match market.get_series(&series_id) {
            Ok(series) => Some(series),
            Err(err) if err.kind() == finstack_quant_core::ErrorKind::NotFound => None,
            Err(err) => return Err(err),
        };
        let compounded_spread = match overnight.spread_compounding {
            OvernightSpreadCompounding::Exclude => 0.0,
            OvernightSpreadCompounding::Include => spread,
        };
        let projection = project_overnight_coupon(OvernightCouponProjectionInput {
            published_today: market.get_fixing_published(cap_floor.contractual_index(), as_of),
            curve: projection_curve,
            fixings,
            fixing_id: cap_floor.contractual_index(),
            as_of,
            accrual_start: period.accrual_start,
            accrual_end: period.accrual_end,
            end_is_termination_date: None,
            day_count: cap_floor.day_count,
            coupon_frequency: Some(cap_floor.frequency),
            coupon_period: (period.accrual_start, period.accrual_end),
            compounding: &overnight.compounding,
            fixing_calendar: calendar,
            compounded_spread,
            need_observation_exposures: true,
        })?;
        let coupon_rate = match overnight.spread_compounding {
            OvernightSpreadCompounding::Exclude => projection.rate + spread,
            OvernightSpreadCompounding::Include => projection.rate,
        };
        return Ok(OptionedCouponProjection {
            forward: coupon_rate,
            additive_spread: match overnight.spread_compounding {
                OvernightSpreadCompounding::Exclude => spread,
                OvernightSpreadCompounding::Include => 0.0,
            },
            fixing_date: projection.fixing_date,
            payment_date: period.payment_date,
            accrual_year_fraction: projection.accrual_year_fraction,
            parallel_forward_sensitivity: projection.parallel_forward_sensitivity,
            parallel_forward_second_sensitivity: projection.parallel_forward_second_sensitivity,
            is_compounded_overnight: true,
            observation_exposures: projection.observation_exposures,
        });
    }

    let fixing_date = period.reset_date.unwrap_or(period.accrual_start);
    let index_forward = term_index_rate(cap_floor, period, market, as_of)?;

    Ok(OptionedCouponProjection {
        forward: index_forward + spread,
        additive_spread: spread,
        fixing_date,
        payment_date: period.payment_date,
        accrual_year_fraction: period.accrual_year_fraction,
        parallel_forward_sensitivity: 1.0,
        parallel_forward_second_sensitivity: 0.0,
        is_compounded_overnight: false,
        observation_exposures: Vec::new(),
    })
}

/// Raw contractual term fixing before coupon spread, at the opening publication cutoff.
pub(in crate::cap_floor) fn term_index_rate(
    cap_floor: &CapFloor,
    period: &SchedulePeriod,
    market: &MarketContext,
    as_of: Date,
) -> finstack_quant_core::Result<f64> {
    let index_id = cap_floor.contractual_index();
    let fixing_date = period.reset_date.unwrap_or(period.accrual_start);
    let fixing = finstack_quant_cashflows::builder::observed_index_fixing(
        fixing_date,
        crate::swap_legs::optional_fixing_series(market, index_id)?,
        index_id,
        as_of,
        market.get_fixing_published(index_id, as_of),
    )?;
    if let Some(observed) = fixing {
        Ok(observed)
    } else {
        market.validate_term_projection(&cap_floor.forward_curve_id)?;
        let fwd = if cap_floor.forward_curve_id == cap_floor.discount_curve_id {
            crate::swap_legs::ResolvedProjectionCurve::Discount(
                market.get_discounting(&cap_floor.discount_curve_id)?,
            )
        } else {
            crate::swap_legs::ResolvedProjectionCurve::Forward(
                market.get_forward(&cap_floor.forward_curve_id)?,
            )
        };
        fwd.term_rate(
            index_id,
            fixing_date,
            period,
            cap_floor.resolved_schedule_calendar_id()?,
        )
    }
}

/// Resolve the complete path-independent coupon, fixing, payment, and discount inputs.
pub(crate) fn resolve_optioned_caplet_inputs(
    cap_floor: &CapFloor,
    period: &SchedulePeriod,
    market: &MarketContext,
    as_of: Date,
) -> finstack_quant_core::Result<OptionedCapletInputs> {
    let coupon = resolve_optioned_coupon(cap_floor, period, market, as_of)?;
    let discount_factor = if coupon.payment_date > as_of {
        let discount = market.get_discounting(cap_floor.discount_curve_id.as_ref())?;
        discount
            .as_ref()
            .df_between_dates(as_of, coupon.payment_date)?
    } else {
        0.0
    };
    let time_to_fixing = if coupon.fixing_date > as_of {
        DayCount::Act365F.year_fraction(as_of, coupon.fixing_date, DayCountContext::default())?
    } else {
        0.0
    };
    Ok(OptionedCapletInputs {
        coupon,
        discount_factor,
        time_to_fixing,
    })
}

/// A caplet/floorlet still to be paid, with its forward and strike taken net
/// of the coupon's additive spread (the option is on the index alone).
pub(crate) struct UnpaidCaplet {
    /// Canonical coupon, discount and fixing-time inputs.
    pub inputs: OptionedCapletInputs,
    /// Projected index forward: coupon forward minus the additive spread.
    pub forward: f64,
    /// Contract strike minus the same additive spread.
    pub strike: f64,
}

/// Lazily resolve every coupon of `cap_floor` paying after `as_of`, in
/// schedule order: the caplet loop shared by pricing and the analytic Greeks.
///
/// # Errors
///
/// Fails up front when the strike or the pricing schedule is invalid; each
/// item fails when its coupon projection or discount factor cannot be resolved.
pub(crate) fn unpaid_caplets<'a>(
    cap_floor: &'a CapFloor,
    market: &'a MarketContext,
    as_of: Date,
) -> finstack_quant_core::Result<impl Iterator<Item = finstack_quant_core::Result<UnpaidCaplet>> + 'a>
{
    let strike = cap_floor.strike_f64()?;
    let periods = cap_floor.pricing_periods()?;
    Ok(periods
        .into_iter()
        .filter(move |period| period.payment_date > as_of)
        .map(move |period| {
            let inputs = resolve_optioned_caplet_inputs(cap_floor, &period, market, as_of)?;
            let spread = inputs.coupon.additive_spread;
            Ok(UnpaidCaplet {
                forward: inputs.coupon.forward - spread,
                strike: strike - spread,
                inputs,
            })
        }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cap_floor::RateOptionType;
    use crate::cap_floor::{
        CapFloorVolType, OvernightCouponConvention, OvernightSpreadCompounding,
    };
    use finstack_quant_cashflows::builder::FloatingLegCompounding;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{DayCount, DayCountContext};
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
    };
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
    use finstack_quant_core::money::Money;
    use finstack_quant_valuations_core::instruments::Instrument;
    use rust_decimal::Decimal;
    use time::macros::date;

    fn compounded_sofr_caplet() -> CapFloor {
        let mut caplet = CapFloor::new(crate::cap_floor::CapFloorParams {
            id: "SOFR-CAPLET".into(),
            rate_option_type: RateOptionType::Caplet,
            notional: Money::from((1_000_000_i64, Currency::USD)),
            strike: 0.04,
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
        caplet.vol_type = CapFloorVolType::Normal;
        caplet.overnight_coupon = Some(OvernightCouponConvention {
            compounding: FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days: 1 },
            payment_lag_days: 2,
            fixing_calendar_id: Some("usny".into()),
            payment_calendar_id: Some("usny".into()),
            spread_compounding: OvernightSpreadCompounding::Exclude,
        });
        caplet
    }

    fn market(as_of: Date) -> MarketContext {
        let discount = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (0.5, 0.98), (1.0, 0.95)])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("discount");
        let forward = ForwardCurve::builder("USD-SOFR-OIS")
            .base_date(as_of)
            .day_count(DayCount::Act360)
            .knots([
                (0.0, 1.0),
                (0.1, 0.997253777786236),
                (0.2, 0.994017964053935),
                (0.3, 0.990132341339749),
                (0.4, 0.98544036498412),
                (0.5, 0.979953654267085),
                (0.625, 0.972555510415284),
                (0.75, 0.965062415944077),
                (0.875, 0.957477434793823),
                (1.0, 0.9498036499622),
            ])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("forward");
        let surface = VolSurface::builder("USD-CAP-VOL")
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::Normal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .expiries(&[0.1, 0.5, 1.0])
            .secondary_values(&[0.01, 0.04, 0.08])
            .row(&[0.005, 0.005, 0.005])
            .row(&[0.005, 0.005, 0.005])
            .row(&[0.005, 0.005, 0.005])
            .build()
            .expect("surface");
        MarketContext::new()
            .insert(discount)
            .expect("insert market curve")
            .insert(forward)
            .expect("insert market curve")
            .insert_surface(surface)
    }

    #[test]
    fn additive_spread_and_strike_translation_preserves_black_price() {
        let as_of = date!(2024 - 12 - 02);
        let mut market = market(as_of);
        let surface = VolSurface::builder("USD-CAP-VOL")
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .expiries(&[0.1, 1.0])
            .secondary_values(&[0.01, 0.04, 0.08])
            .row(&[0.15, 0.25, 0.35])
            .row(&[0.15, 0.25, 0.35])
            .build()
            .expect("Black skew");
        market = market.insert_surface(surface);
        for overnight in [false, true] {
            let mut base = compounded_sofr_caplet();
            base.vol_type = CapFloorVolType::Lognormal;
            if !overnight {
                base.overnight_coupon = None;
            }
            let mut translated = base.clone();
            translated.spread_bp = Decimal::from(100);
            translated.strike += Decimal::new(1, 2);
            let first =
                super::super::pricer::price_cap_floor(&base, &market, as_of).expect("base price");
            let second = super::super::pricer::price_cap_floor(&translated, &market, as_of)
                .expect("translated price");
            assert!(
                (first.amount() - second.amount()).abs() < 1e-8,
                "{first} vs {second}"
            );
        }
    }

    #[test]
    fn sofr_cutoff_caplet_uses_compounded_coupon_and_delayed_payment() {
        let as_of = date!(2024 - 12 - 02);
        let caplet = compounded_sofr_caplet();
        let kink = 120.0 / 360.0; // 2025-04-01 (cutoff freezes 2025-03-31 rate for final day)
        let steep_forward = ForwardCurve::builder("USD-SOFR-OIS")
            .base_date(as_of)
            .day_count(DayCount::Act360)
            .knots([
                (0.0, 1.0),
                (kink, (-0.03_f64 * kink).exp()),
                (0.5, (-0.03_f64 * kink - 0.12_f64 * (0.5 - kink)).exp()),
            ])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("steep forward");
        let market = market(as_of)
            .insert(steep_forward)
            .expect("insert market curve");
        caplet
            .validate_for_pricing()
            .expect("valid overnight caplet");
        let period = caplet
            .pricing_periods()
            .expect("periods")
            .into_iter()
            .next()
            .expect("one period");
        let projection =
            resolve_optioned_coupon(&caplet, &period, &market, as_of).expect("projection");
        let simple = market
            .get_forward(caplet.forward_curve_id.as_ref())
            .expect("forward")
            .rate_between_dates(
                period.accrual_start,
                period.accrual_end,
                period.accrual_year_fraction,
            )
            .expect("simple forward");

        assert_eq!(projection.fixing_date, date!(2025 - 03 - 31));
        assert_eq!(projection.payment_date, date!(2025 - 04 - 04));
        assert!(
            (projection.forward - simple).abs() > 1.0e-6,
            "contractual compounded coupon {} must differ from old simple forward {}",
            projection.forward,
            simple
        );
    }

    #[test]
    fn pricing_and_metric_projection_share_coupon_and_payment_date() {
        let as_of = date!(2024 - 12 - 02);
        let caplet = compounded_sofr_caplet();
        let market = market(as_of);
        let period = caplet.pricing_periods().expect("periods").remove(0);
        let projection =
            resolve_optioned_coupon(&caplet, &period, &market, as_of).expect("projection");
        let pv = caplet.value(&market, as_of).expect("price").amount();
        assert!(pv.is_finite() && pv >= 0.0);

        let discount = market.get_discount("USD-OIS").expect("discount");
        let delayed_df = discount
            .df_between_dates(as_of, projection.payment_date)
            .expect("delayed df");
        let undelayed_df = discount
            .df_between_dates(as_of, period.accrual_end)
            .expect("undelayed df");
        assert!(
            (delayed_df - undelayed_df).abs() > 1.0e-8,
            "payment delay must change the discount input"
        );
    }

    #[test]
    fn nonzero_spread_policy_changes_compounded_coupon() {
        let as_of = date!(2024 - 12 - 02);
        let market = market(as_of);
        let mut exclude = compounded_sofr_caplet();
        exclude.spread_bp = Decimal::from(100);
        let mut include = exclude.clone();
        include
            .overnight_coupon
            .as_mut()
            .expect("overnight terms")
            .spread_compounding = OvernightSpreadCompounding::Include;
        let period = exclude.pricing_periods().expect("periods").remove(0);

        let excluded = resolve_optioned_coupon(&exclude, &period, &market, as_of)
            .expect("excluded spread projection");
        let included = resolve_optioned_coupon(&include, &period, &market, as_of)
            .expect("included spread projection");

        assert!(
            (included.forward - excluded.forward).abs() > 1.0e-8,
            "daily-compounded and simply-added spreads must differ: {} vs {}",
            included.forward,
            excluded.forward
        );
    }

    #[test]
    fn zero_spread_is_policy_compatible() {
        let as_of = date!(2024 - 12 - 02);
        let market = market(as_of);
        let exclude = compounded_sofr_caplet();
        let mut include = exclude.clone();
        include
            .overnight_coupon
            .as_mut()
            .expect("overnight terms")
            .spread_compounding = OvernightSpreadCompounding::Include;
        let period = exclude.pricing_periods().expect("periods").remove(0);

        let excluded = resolve_optioned_coupon(&exclude, &period, &market, as_of)
            .expect("excluded spread projection");
        let included = resolve_optioned_coupon(&include, &period, &market, as_of)
            .expect("included spread projection");

        assert_eq!(included.forward, excluded.forward);
        assert_eq!(
            included.parallel_forward_sensitivity,
            excluded.parallel_forward_sensitivity
        );
    }

    #[test]
    fn good_friday_term_caplet_uses_published_reset_at_the_market_cutoff() {
        use finstack_quant_core::market_data::scalars::{
            ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
        };
        let mut caplet = CapFloor::example().expect("cap");
        caplet.rate_option_type = RateOptionType::Caplet;
        caplet.index_id = Some("USD-SOFR-3M".into());
        caplet.forward_curve_id = "DESK-USD-PROJ".into();
        caplet.start_date = date!(2024 - 04 - 02);
        caplet.maturity = date!(2024 - 04 - 16);
        let fixing_date = date!(2024 - 03 - 28);
        let period = caplet.pricing_periods().expect("term period")[0];
        assert_eq!(period.reset_date, Some(fixing_date));
        assert_eq!(caplet.final_fixing_date().expect("expiry"), fixing_date);
        let series = ScalarTimeSeries::new(
            "FIXING:USD-SOFR-3M",
            vec![(fixing_date, 0.08), (date!(2024 - 03 - 29), 0.91)],
            Some(Currency::USD),
            SeriesInterpolation::Step,
            SeriesExtrapolation::Error,
        )
        .expect("fixings");
        let market = MarketContext::new()
            .insert(
                ForwardCurve::flat("DESK-USD-PROJ", fixing_date, 0.02, DayCount::Act360)
                    .expect("forward"),
            )
            .expect("insert forward")
            .insert_series(series);
        let before =
            resolve_optioned_coupon(&caplet, &period, &market, fixing_date).expect("unpublished");
        let quoted = market
            .get_forward("DESK-USD-PROJ")
            .expect("curve")
            .rate_between_dates(date!(2024 - 04 - 02), date!(2024 - 07 - 02), 91.0 / 360.0)
            .expect("published three-month tenor");
        assert!((before.forward - quoted).abs() < 1e-12);
        assert_eq!(before.accrual_year_fraction, 14.0 / 360.0);
        let wrong_tenor = market
            .get_forward("DESK-USD-PROJ")
            .expect("curve")
            .to_builder_with_id("DESK-USD-PROJ")
            .index_tenor(finstack_quant_core::dates::Tenor::semi_annual())
            .build()
            .expect("six-month curve");
        let wrong_market = MarketContext::new()
            .insert(wrong_tenor)
            .expect("insert curve");
        let error = resolve_optioned_coupon(&caplet, &period, &wrong_market, fixing_date)
            .expect_err("three-month benchmark cannot use a six-month projection curve");
        assert!(error.to_string().contains("index tenor"));
        let released = market
            .with_published_fixings(fixing_date, vec!["USD-SOFR-3M".into()])
            .expect("publication phase");
        let after =
            resolve_optioned_coupon(&caplet, &period, &released, fixing_date).expect("published");
        assert_eq!(after.forward, 0.08);
    }

    #[test]
    fn term_coupon_adds_contractual_spread_after_projection() {
        let as_of = date!(2024 - 12 - 02);
        let market = market(as_of);
        let mut caplet = compounded_sofr_caplet();
        caplet.overnight_coupon = None;
        caplet.spread_bp = Decimal::from(100);
        let period = caplet.pricing_periods().expect("periods").remove(0);
        let projected =
            resolve_optioned_coupon(&caplet, &period, &market, as_of).expect("term projection");
        let simple = market
            .get_forward(caplet.forward_curve_id.as_ref())
            .expect("forward")
            .rate_between_dates(
                period.accrual_start,
                period.accrual_end,
                period.accrual_year_fraction,
            )
            .expect("simple forward");

        assert!((projected.forward - (simple + 0.01)).abs() < 1.0e-12);
    }

    #[test]
    fn shared_path_inputs_resolve_coupon_fixing_and_payment_once() {
        let as_of = date!(2024 - 12 - 02);
        let caplet = compounded_sofr_caplet();
        let market = market(as_of);
        let period = caplet.pricing_periods().expect("periods").remove(0);

        let resolved = resolve_optioned_caplet_inputs(&caplet, &period, &market, as_of)
            .expect("shared caplet inputs");

        assert_eq!(resolved.coupon.fixing_date, date!(2025 - 03 - 31));
        assert_eq!(resolved.coupon.payment_date, date!(2025 - 04 - 04));
        assert_eq!(
            resolved.coupon.accrual_year_fraction,
            period.accrual_year_fraction
        );
        assert_eq!(
            resolved.discount_factor,
            market
                .get_discount("USD-OIS")
                .expect("discount")
                .df_between_dates(as_of, resolved.coupon.payment_date)
                .expect("payment discount")
        );
        assert_eq!(
            resolved.time_to_fixing,
            DayCount::Act365F
                .year_fraction(
                    as_of,
                    resolved.coupon.fixing_date,
                    DayCountContext::default()
                )
                .expect("fixing time")
        );
    }

    #[test]
    fn overnight_accrual_end_adjusts_before_payment_delay() {
        let as_of = date!(2024 - 12 - 02);
        let market = market(as_of);
        let mut caplet = compounded_sofr_caplet();
        caplet.maturity = date!(2025 - 07 - 04);
        caplet
            .overnight_coupon
            .as_mut()
            .expect("overnight terms")
            .compounding = FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 };
        let period = caplet.pricing_periods().expect("periods").remove(0);

        let resolved = resolve_optioned_caplet_inputs(&caplet, &period, &market, as_of)
            .expect("resolved inputs");

        assert_eq!(period.accrual_end, date!(2025 - 07 - 07));
        let adjusted_accrual = DayCount::Act360
            .year_fraction(
                period.accrual_start,
                period.accrual_end,
                DayCountContext::default(),
            )
            .expect("adjusted accrual fraction");
        let unadjusted_accrual = DayCount::Act360
            .year_fraction(
                caplet.start_date,
                caplet.maturity,
                DayCountContext::default(),
            )
            .expect("unadjusted accrual fraction");
        assert_eq!(period.accrual_year_fraction, adjusted_accrual);
        assert_ne!(adjusted_accrual, unadjusted_accrual);
        assert_eq!(
            resolved
                .coupon
                .observation_exposures
                .last()
                .expect("last observation")
                .observation_end,
            date!(2025 - 07 - 07)
        );
        assert_eq!(resolved.coupon.payment_date, date!(2025 - 07 - 09));
    }

    #[test]
    fn same_day_term_fixing_is_not_yet_published_but_has_zero_option_time() {
        let as_of = date!(2025 - 01 - 02);
        let mut caplet = compounded_sofr_caplet();
        caplet.overnight_coupon = None;
        caplet.forward_curve_id = "TEST-TERM-3M".into();
        let period = caplet.pricing_periods().expect("periods").remove(0);
        let market = MarketContext::new()
            .insert(
                DiscountCurve::builder("USD-OIS")
                    .base_date(as_of)
                    .day_count(DayCount::Act365F)
                    .knots([(0.0, 1.0), (1.0, 0.95)])
                    .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                    .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                    .build()
                    .expect("discount"),
            )
            .expect("insert market curve")
            .insert({
                let mut pts = if period.accrual_start > as_of {
                    vec![(as_of, 1.0), (period.accrual_start, 1.0)]
                } else {
                    vec![(period.accrual_start, 1.0)]
                };
                pts.push((
                    period.accrual_end,
                    1.0 / (1.0 + 0.12 * period.accrual_year_fraction),
                ));
                ForwardCurve::from_dates(
                    "TEST-TERM-3M",
                    as_of,
                    &pts,
                    DayCount::Act360,
                    finstack_quant_core::math::interp::InterpStyle::LogLinear,
                    finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
                    None,
                )
                .expect("forward")
            })
            .expect("insert market curve");

        let resolved = resolve_optioned_caplet_inputs(&caplet, &period, &market, as_of)
            .expect("same-day fixed inputs");

        assert!((resolved.coupon.forward - 0.12).abs() < 1e-13);
        assert_eq!(resolved.time_to_fixing, 0.0);
    }

    #[test]
    fn overnight_caplet_propagates_invalid_fixing_index_id_instead_of_swallowing() {
        let as_of = date!(2024 - 12 - 02);
        let mut caplet = compounded_sofr_caplet();
        caplet.forward_curve_id = "FIXING:USD-SOFR-OIS".into();
        let period = caplet.pricing_periods().expect("periods").remove(0);

        let forward = ForwardCurve::flat("FIXING:USD-SOFR-OIS", as_of, 0.04, DayCount::Act360)
            .expect("forward");
        let market = market(as_of).insert(forward).expect("insert market curve");

        let err = resolve_optioned_coupon(&caplet, &period, &market, as_of)
            .expect_err("malformed fixing index id must propagate Validation");
        assert_eq!(
            err.kind(),
            finstack_quant_core::ErrorKind::Validation,
            "unexpected error: {err}"
        );
    }
}
