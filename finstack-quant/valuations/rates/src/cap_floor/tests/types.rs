use super::*;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::DateExt;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::surfaces::{
    VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_test_support::date::date;

#[path = "../../../tests/support/cap_floor.rs"]
mod cap_floor_market;
use cap_floor_market::test_market_context;

/// Test cap-floor parity: Cap(K) - Floor(K) = Forward Swap PV
///
/// This verifies the fundamental no-arbitrage relationship:
/// Cap(K) - Floor(K) = sum_i [ DF(T_i) * tau_i * (F_i - K) ]
///
/// where F_i is the forward rate for period i.
///
/// # References
///
/// - Hull, J.C. "Options, Futures, and Other Derivatives", Chapter 28 `docs/REFERENCES.md#hull-options-futures`
/// - This parity holds for European-style options under Black model
#[test]
fn cap_floor_parity_holds() {
    let base_date = date(2024, 1, 1);
    let start_date = date(2024, 3, 1);
    let end_date = date(2025, 3, 1);
    let strike = 0.045;
    let notional = Money::from((1_000_000_i64, Currency::USD));

    let ctx = test_market_context(base_date);

    // Create cap and floor with identical parameters
    let cap = CapFloor::new(crate::cap_floor::CapFloorParams {
        id: "TEST-CAP".into(),
        rate_option_type: RateOptionType::Cap,
        notional,
        strike,
        start_date,
        maturity: end_date,
        frequency: Some(Tenor::quarterly()),
        day_count: DayCount::Act360,
        discount_curve_id: "TEST-DISC".into(),
        index_id: None,
        forward_curve_id: "USD-SOFR-3M".into(),
        vol_surface_id: "TEST-VOL".into(),
    })
    .expect("valid strike");

    let floor = CapFloor::new(crate::cap_floor::CapFloorParams {
        id: "TEST-FLOOR".into(),
        rate_option_type: RateOptionType::Floor,
        notional,
        strike,
        start_date,
        maturity: end_date,
        frequency: Some(Tenor::quarterly()),
        day_count: DayCount::Act360,
        discount_curve_id: "TEST-DISC".into(),
        index_id: None,
        forward_curve_id: "USD-SOFR-3M".into(),
        vol_surface_id: "TEST-VOL".into(),
    })
    .expect("valid strike");

    let cap_pv = cap
        .value(&ctx, base_date)
        .expect("cap pricing should succeed");
    let floor_pv = floor
        .value(&ctx, base_date)
        .expect("floor pricing should succeed");

    // Calculate expected forward swap value: sum of DF * tau * (F - K)
    let disc = ctx.get_discount(CurveId::new("TEST-DISC")).expect("disc");
    let fwd = ctx.get_forward(CurveId::new("USD-SOFR-3M")).expect("fwd");

    // Use the instrument's resolved market calendar and stub so the parity
    // reference shares exactly the priced schedule.
    let periods = finstack_quant_cashflows::builder::build_periods(
        finstack_quant_cashflows::builder::BuildPeriodsParams {
            start: start_date,
            end: end_date,
            frequency: Tenor::quarterly(),
            stub: cap.stub,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: cap
                .resolved_schedule_calendar_id()
                .expect("resolved calendar"),
            end_of_month: false,
            day_count: DayCount::Act360,
            payment_lag_days: 0,
            reset_lag_days: None,
            adjust_accrual_dates: false,
            roll_rule: finstack_quant_cashflows::builder::RollRule::None,
        },
    )
    .expect("periods");

    let mut expected_swap_pv = 0.0;
    // T-2 fixes, two-business-day spot and a three-month quoted SOFR tenor.
    // The coupon clock retains its contractual unadjusted boundaries.
    let quoted_intervals = [
        (date(2024, 3, 1), date(2024, 6, 3)),
        (date(2024, 6, 3), date(2024, 9, 3)),
        (date(2024, 9, 3), date(2024, 12, 3)),
        (date(2024, 12, 2), date(2025, 3, 3)),
    ];
    assert_eq!(periods.len(), quoted_intervals.len());
    for (p, (start, end)) in periods.into_iter().zip(quoted_intervals) {
        let tau = p.accrual_year_fraction;
        let index_alpha = DayCount::Act360
            .year_fraction(start, end, DayCountContext::default())
            .expect("index year fraction");
        let forward = fwd
            .rate_between_dates(start, end, index_alpha)
            .expect("forward");
        let df = disc
            .df_between_dates(base_date, p.payment_date)
            .expect("df");
        expected_swap_pv += df * tau * notional.amount() * (forward - strike);
    }

    // Cap - Floor should equal the forward swap PV
    let cap_minus_floor = cap_pv.amount() - floor_pv.amount();
    let parity_error = (cap_minus_floor - expected_swap_pv).abs();

    // Allow for small numerical tolerance (< 0.05 currency units on 1MM notional).
    // The tolerance accounts for day count fraction differences between the cap/floor
    // schedule and the analytical calculation, which can cause ~0.01 divergence.
    assert!(
        parity_error < 0.05,
        "Cap-floor parity violated: Cap({:.2}) - Floor({:.2}) = {:.4}, expected {:.4}, error = {:.6}",
        cap_pv.amount(),
        floor_pv.amount(),
        cap_minus_floor,
        expected_swap_pv,
        parity_error
    );
}

#[test]
fn payment_lag_resolution_uses_convention_or_fallback() {
    let instrument_with_unknown_index = CapFloor::new(crate::cap_floor::CapFloorParams {
        id: "CAP-LAG-UNKNOWN".into(),
        rate_option_type: RateOptionType::Cap,
        notional: Money::from((1_000_000_i64, Currency::USD)),
        strike: 0.04,
        start_date: date(2024, 3, 1),
        maturity: date(2025, 3, 1),
        frequency: Some(Tenor::quarterly()),
        day_count: DayCount::Act360,
        discount_curve_id: "TEST-DISC".into(),
        index_id: None,
        forward_curve_id: "DOES-NOT-EXIST".into(),
        vol_surface_id: "TEST-VOL".into(),
    })
    .expect("valid strike");
    assert_eq!(
        instrument_with_unknown_index.resolved_payment_lag_days(),
        0,
        "Unknown index should default to zero payment lag"
    );

    let instrument_with_convention = CapFloor::new(crate::cap_floor::CapFloorParams {
        id: "CAP-LAG-CONVENTION".into(),
        rate_option_type: RateOptionType::Cap,
        notional: Money::from((1_000_000_i64, Currency::USD)),
        strike: 0.04,
        start_date: date(2024, 3, 1),
        maturity: date(2025, 3, 1),
        frequency: Some(Tenor::quarterly()),
        day_count: DayCount::Act360,
        discount_curve_id: "TEST-DISC".into(),
        index_id: None,
        forward_curve_id: "USD-SOFR-OIS".into(),
        vol_surface_id: "TEST-VOL".into(),
    })
    .expect("valid strike");
    assert!(
        instrument_with_convention.resolved_payment_lag_days() >= 0,
        "Convention-based lag should resolve to a non-negative business-day delay"
    );
}
#[test]
fn expiry_is_last_term_fixing_not_maturity() {
    let cap = CapFloor::new(crate::cap_floor::CapFloorParams {
        id: "CAP-EXPIRY".into(),
        rate_option_type: RateOptionType::Cap,
        notional: Money::from((1_000_000_i64, Currency::USD)),
        strike: 0.04,
        start_date: date(2024, 3, 1),
        maturity: date(2025, 3, 1),
        frequency: Some(Tenor::quarterly()),
        day_count: DayCount::Act360,
        discount_curve_id: "TEST-DISC".into(),
        index_id: None,
        forward_curve_id: "USD-SOFR-3M".into(),
        vol_surface_id: "TEST-VOL".into(),
    })
    .expect("valid cap");
    let expected = cap
        .pricing_periods()
        .expect("periods")
        .last()
        .and_then(|period| period.reset_date)
        .expect("last reset date");
    assert_eq!(cap.expiry(), Some(expected));
    assert!(expected < cap.maturity);
}

#[test]
fn overnight_expiry_respects_rate_cutoff() {
    let mut cap = CapFloor::new(crate::cap_floor::CapFloorParams {
        id: "RFR-CAP-EXPIRY".into(),
        rate_option_type: RateOptionType::Cap,
        notional: Money::from((1_000_000_i64, Currency::USD)),
        strike: 0.04,
        start_date: date(2024, 3, 1),
        maturity: date(2025, 3, 1),
        frequency: Some(Tenor::quarterly()),
        day_count: DayCount::Act360,
        discount_curve_id: "USD-SOFR-OIS".into(),
        index_id: None,
        forward_curve_id: "USD-SOFR-OIS".into(),
        vol_surface_id: "TEST-VOL".into(),
    })
    .expect("valid cap");
    cap.overnight_coupon = Some(OvernightCouponConvention {
        compounding: FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days: 2 },
        payment_lag_days: 2,
        fixing_calendar_id: Some("usny".into()),
        payment_calendar_id: Some("usny".into()),
        spread_compounding: OvernightSpreadCompounding::Exclude,
    });
    let last_period = cap
        .pricing_periods()
        .expect("periods")
        .into_iter()
        .last()
        .expect("last period");
    let calendar =
        finstack_quant_core::dates::calendar_by_id_strict("usny").expect("USNY calendar");
    let expected = last_period
        .accrual_end
        .add_business_days(-3, calendar)
        .expect("cutoff reference date");
    assert_eq!(cap.expiry(), Some(expected));
    let deps = finstack_quant_valuations_core::instruments::Instrument::market_dependencies(&cap)
        .expect("dependencies");
    assert!(
        deps.curves.forward_curves.is_empty(),
        "single-curve overnight caps must not require a redundant forward curve"
    );
}

#[test]
fn act365l_overnight_cap_uses_each_adjusted_full_coupon() {
    for (start, end, frequency, stub, denominator) in [
        (
            date(2023, 3, 1),
            date(2024, 3, 2),
            Tenor::annual(),
            StubKind::LongFront,
            366.0,
        ),
        (
            date(2024, 3, 2),
            date(2025, 1, 1),
            Tenor::annual(),
            StubKind::ShortFront,
            365.0,
        ),
        (
            date(2023, 12, 2),
            date(2025, 1, 1),
            Tenor::annual(),
            StubKind::LongFront,
            365.0,
        ),
        (
            date(2023, 12, 2),
            date(2024, 3, 2),
            Tenor::quarterly(),
            StubKind::ShortFront,
            366.0,
        ),
    ] {
        let as_of = start.previous_day().expect("valuation day");
        let mut cap = CapFloor::new(crate::cap_floor::CapFloorParams {
            id: "ACT365L-OVERNIGHT-CAP".into(),
            rate_option_type: RateOptionType::Cap,
            notional: Money::from((1_000_000_i64, Currency::USD)),
            strike: 0.04,
            start_date: start,
            maturity: end,
            frequency: Some(frequency),
            day_count: DayCount::Act365L,
            discount_curve_id: "TEST-DISC".into(),
            index_id: None,
            forward_curve_id: "USD-SOFR-OIS".into(),
            vol_surface_id: "TEST-VOL".into(),
        })
        .expect("cap");
        cap.stub = stub;
        cap.calendar_id = Some("weekends_only".into());
        cap.overnight_coupon = Some(OvernightCouponConvention {
            compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
            payment_lag_days: 3,
            fixing_calendar_id: Some("weekends_only".into()),
            payment_calendar_id: Some("weekends_only".into()),
            spread_compounding: OvernightSpreadCompounding::Exclude,
        });
        let discount = DiscountCurve::builder("TEST-DISC")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (3.0, 1.0)])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("flat discount curve");
        let forward = {
            let mut pts = vec![(as_of, 1.0), (start, 1.0)];
            let mut day = start;
            let mut fac = 1.0;
            // Extend beyond `end` so weekend-rolled coupon end dates are covered on exact weekday pillars.
            let horizon = end + time::Duration::days(7);
            while day < horizon {
                let next = <finstack_quant_core::dates::Date as finstack_quant_core::dates::DateExt>::add_weekdays(day, 1)
                    .expect("next overnight interval");
                fac /= 1.0 + 0.05 * (next - day).whole_days() as f64 / denominator;
                pts.push((next, fac));
                day = next;
            }
            ForwardCurve::from_dates(
                "USD-SOFR-OIS",
                as_of,
                &pts,
                DayCount::Act365F,
                finstack_quant_core::math::interp::InterpStyle::LogLinear,
                finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
                None,
            )
            .expect("flat overnight curve")
        };
        let vol = VolSurface::builder("TEST-VOL")
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .expiries(&[0.01, 3.0])
            .secondary_values(&[0.01, 0.1])
            .row(&[0.0, 0.0])
            .row(&[0.0, 0.0])
            .build()
            .expect("zero volatility");
        let market = MarketContext::new()
            .insert(discount)
            .expect("insert market curve")
            .insert(forward)
            .expect("insert market curve")
            .insert_surface(vol);
        let periods = cap.pricing_periods().expect("adjusted overnight periods");
        assert_eq!(periods.len(), 1);
        let period = periods[0];
        let accrual = (period.accrual_end - period.accrual_start).whole_days() as f64 / denominator;
        assert!((period.accrual_year_fraction - accrual).abs() < 1e-14);
        let calendar = finstack_quant_core::dates::calendar_by_id_strict("weekends_only")
            .expect("weekend calendar");
        assert_eq!(
            period.payment_date,
            period
                .accrual_end
                .add_business_days(3, calendar)
                .expect("payment delay")
        );
        let mut factor = 1.0;
        let mut day = period.accrual_start;
        while day < period.accrual_end {
            let next = day
                .add_business_days(1, calendar)
                .expect("next weekday")
                .min(period.accrual_end);
            factor *= 1.0 + 0.05 * (next - day).whole_days() as f64 / denominator;
            day = next;
        }
        let expected = 1_000_000.0 * (factor - 1.0 - 0.04 * accrual).max(0.0);
        let value = cap.value(&market, as_of).expect("ACT/365L cap price");
        assert!((value.amount() - expected).abs() < 1e-7, "{start} -> {end}");
    }
}
