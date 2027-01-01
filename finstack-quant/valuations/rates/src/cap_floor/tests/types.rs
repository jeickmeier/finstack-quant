use super::*;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::surfaces::{
    VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_test_support::date::date;

#[path = "../../../tests/support/cap_floor.rs"]
mod cap_floor_market;
use cap_floor_market::test_market_context;

/// The 4.5% cap and floor independently reproduce the two Black premiums
/// whose difference is the USD -1,578.600510159 forward swap value.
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

    // QuantLib 1.43 Black-76, 20% volatility, ACT/365F to Feb 28, May 30,
    // Aug 29 and Nov 27, 2024. ACT/360 accruals span 92, 92, 91 and 90 days.
    // Log-linear 3M SOFR projection and Hagan-West TEST-DISC discounting
    // on Jun 3, Sep 3, Dec 2 and Mar 3. Splitting the original USD 0.05
    // parity budget between the two prices also detects common pricing errors.
    const PREMIUM_TOLERANCE_USD: f64 = 0.025;
    assert_eq!(cap_pv.currency(), Currency::USD);
    assert_eq!(floor_pv.currency(), Currency::USD);
    assert!(
        (cap_pv.amount() - 1_839.080_033_513_832_2).abs() < PREMIUM_TOLERANCE_USD,
        "cap premium {cap_pv}"
    );
    assert!(
        (floor_pv.amount() - 3_417.680_543_672_914_6).abs() < PREMIUM_TOLERANCE_USD,
        "floor premium {floor_pv}"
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
    // T−2 USNY business days from the adjusted Dec 2 reset.
    assert_eq!(cap.expiry(), Some(date(2024, 11, 27)));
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
    // Last observation before the two-day cutoff, Mar 3 end.
    assert_eq!(cap.expiry(), Some(date(2025, 2, 26)));
    let deps = finstack_quant_valuations_core::instruments::Instrument::market_dependencies(&cap)
        .expect("dependencies");
    assert!(
        deps.curves.forward_curves.is_empty(),
        "single-curve overnight caps must not require a redundant forward curve"
    );
}

#[test]
fn act365l_overnight_cap_uses_each_adjusted_full_coupon() {
    // Offline 2026-12-16. The endpoint DFs encode the original
    // 5% simple weekday fixings compounded over each adjusted window.
    // Log-linear interpolation preserves the entire compound factor
    // at zero spread. The final columns pin ACT/365L and USD PV.
    for (
        start,
        end,
        frequency,
        stub,
        adjusted_start,
        adjusted_end,
        payment,
        terminal_df,
        accrual,
        expected,
    ) in [
        (
            date(2023, 3, 1),
            date(2024, 3, 2),
            Tenor::annual(),
            StubKind::LongFront,
            date(2023, 3, 1),
            date(2024, 3, 4),
            date(2024, 3, 7),
            0.9508457504812603,
            1.0081967213114753,
            11367.423989582758,
        ),
        (
            date(2024, 3, 2),
            date(2025, 1, 1),
            Tenor::annual(),
            StubKind::ShortFront,
            date(2024, 3, 4),
            date(2025, 1, 1),
            date(2025, 1, 6),
            0.9593478130405002,
            0.8301369863013699,
            9169.336445694697,
        ),
        (
            date(2023, 12, 2),
            date(2025, 1, 1),
            Tenor::annual(),
            StubKind::LongFront,
            date(2023, 12, 4),
            date(2025, 1, 1),
            date(2025, 1, 6),
            0.9474645519518224,
            1.0794520547945206,
            12270.375420645962,
        ),
        (
            date(2023, 12, 2),
            date(2024, 3, 2),
            Tenor::quarterly(),
            StubKind::ShortFront,
            date(2023, 12, 4),
            date(2024, 3, 4),
            date(2024, 3, 7),
            0.9876468174877107,
            0.24863387978142076,
            2562.3371270481216,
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
        let forward = ForwardCurve::from_dates(
            "USD-SOFR-OIS",
            as_of,
            &[
                (as_of, 1.),
                (adjusted_start, 1.),
                (adjusted_end, terminal_df),
            ],
            DayCount::Act365F,
            finstack_quant_core::math::interp::InterpStyle::LogLinear,
            finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
            None,
        )
        .expect("overnight curve");
        let vol = VolSurface::builder("TEST-VOL")
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .expiries(&[0.001, 3.0])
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
        assert_eq!(period.get_accrual_start(), adjusted_start);
        assert_eq!(period.get_accrual_end(), adjusted_end);
        assert_eq!(period.get_payment_date(), payment);
        assert!((period.get_accrual_year_fraction() - accrual).abs() < 1e-14);
        let value = cap.value(&market, as_of).expect("ACT/365L cap price");
        assert!((value.amount() - expected).abs() < 1e-7, "{start} -> {end}");
    }
}

/// Caplets on compounded SOFR that meet on Good Friday 2026 accrue on the New York
/// schedule dates and read their last fixing on the SOFR day before.
#[test]
fn overnight_caplets_accrue_on_the_schedule_calendar_across_a_sofr_holiday() {
    let caplet = |start_date, maturity| {
        let mut caplet = CapFloor::new(crate::cap_floor::CapFloorParams {
            id: "SOFR-CAPLET".into(),
            rate_option_type: RateOptionType::Caplet,
            notional: Money::from((1_000_000_i64, Currency::USD)),
            strike: 0.04,
            start_date,
            maturity,
            frequency: None,
            day_count: DayCount::Act360,
            discount_curve_id: "TEST-DISC".into(),
            index_id: None,
            forward_curve_id: "USD-SOFR-OIS".into(),
            vol_surface_id: "TEST-VOL".into(),
        })
        .expect("valid caplet");
        caplet.calendar_id = Some("usny".into());
        caplet.overnight_coupon = Some(OvernightCouponConvention {
            compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
            payment_lag_days: 2,
            fixing_calendar_id: Some("sofr".into()),
            payment_calendar_id: Some("usny".into()),
            spread_compounding: OvernightSpreadCompounding::Exclude,
        });
        caplet
    };
    let good_friday = date(2026, 4, 3);
    // (start, end, accrual days, payment date, last fixing)
    for (start, end, days, payment, last_fixing) in [
        (
            date(2026, 3, 3),
            good_friday,
            31.0,
            date(2026, 4, 7),
            date(2026, 4, 2),
        ),
        (
            good_friday,
            date(2026, 5, 4),
            31.0,
            date(2026, 5, 6),
            date(2026, 5, 1),
        ),
    ] {
        let caplet = caplet(start, end);
        let periods = caplet.pricing_periods().expect("periods");
        let [period] = periods.as_slice() else {
            panic!("one period expected, got {}", periods.len());
        };
        assert_eq!(
            (period.get_accrual_start(), period.get_accrual_end()),
            (start, end)
        );
        assert!((period.get_accrual_year_fraction() * 360.0 - days).abs() < 1e-9);
        assert_eq!(period.get_payment_date(), payment);
        assert_eq!(
            caplet.final_fixing_date().expect("last fixing"),
            last_fixing
        );
    }
}
