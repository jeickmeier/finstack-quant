//! Schedule and cashflow generation tests for caps/floors.
//!
//! Validates period generation for multi-period caps and floors.

use finstack_quant_cashflows::builder::{BuildPeriodsParams, SchedulePeriod, build_periods};
use finstack_quant_core::Result;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use time::macros::date;

fn build_schedule(
    start: Date,
    end: Date,
    frequency: Tenor,
    business_day_convention: BusinessDayConvention,
) -> Result<Vec<SchedulePeriod>> {
    build_periods(BuildPeriodsParams {
        start,
        end,
        frequency,
        stub: StubKind::None,
        business_day_convention,
        calendar_id: Some("weekends_only"),
        grid: finstack_quant_core::dates::GridMode::Natural,
        day_count: DayCount::Act360,
        payment_lag_days: 0,
        end_is_termination_date: Some(true),
        fixing_calendar_id: None,
        reset_lag_days: None,
        adjust_accrual_dates: false,
    })
}

#[test]
fn test_quarterly_schedule_generation() -> Result<()> {
    let start = date!(2024 - 01 - 01);
    let end = date!(2025 - 01 - 01);

    let schedule = build_schedule(
        start,
        end,
        Tenor::quarterly(),
        BusinessDayConvention::ModifiedFollowing,
    )?;

    // Should have 4 quarterly periods
    assert_eq!(schedule.len(), 4, "Should have 4 quarterly periods");
    assert_eq!(schedule[0].get_accrual_start(), start);
    assert_eq!(schedule.last().unwrap().get_accrual_end(), end);
    Ok(())
}

#[test]
fn test_semi_annual_schedule() -> Result<()> {
    let start = date!(2024 - 01 - 01);
    let end = date!(2026 - 01 - 01);

    let schedule = build_schedule(
        start,
        end,
        Tenor::semi_annual(),
        BusinessDayConvention::Following,
    )?;

    // 2 years semi-annual = 4 periods
    assert_eq!(schedule.len(), 4, "Should have 4 semi-annual periods");
    Ok(())
}

#[test]
fn test_annual_schedule() -> Result<()> {
    let start = date!(2024 - 01 - 01);
    let end = date!(2029 - 01 - 01);

    let schedule = build_schedule(
        start,
        end,
        Tenor::annual(),
        BusinessDayConvention::Following,
    )?;

    // 5 years annual = 5 periods
    assert_eq!(schedule.len(), 5, "Should have 5 annual periods");
    Ok(())
}

#[test]
fn test_monthly_schedule() -> Result<()> {
    let start = date!(2024 - 01 - 01);
    let end = date!(2024 - 07 - 01);

    let schedule = build_schedule(
        start,
        end,
        Tenor::monthly(),
        BusinessDayConvention::Following,
    )?;

    // 6 months = 6 periods
    assert_eq!(schedule.len(), 6, "Should have 6 monthly periods");
    Ok(())
}

#[test]
fn test_schedule_ordering() -> Result<()> {
    let start = date!(2024 - 01 - 01);
    let end = date!(2025 - 01 - 01);

    let schedule = build_schedule(
        start,
        end,
        Tenor::quarterly(),
        BusinessDayConvention::Following,
    )?;

    // Verify dates are in ascending order
    for i in 1..schedule.len() {
        assert!(
            schedule[i].get_payment_date() > schedule[i - 1].get_payment_date(),
            "Dates should be in ascending order"
        );
    }
    Ok(())
}

#[test]
fn test_period_coverage() -> Result<()> {
    let start = date!(2024 - 01 - 01);
    let end = date!(2025 - 01 - 01);

    let schedule = build_schedule(
        start,
        end,
        Tenor::quarterly(),
        BusinessDayConvention::Following,
    )?;

    // First period should start at start
    assert_eq!(
        schedule[0].get_accrual_start(),
        start,
        "First period should start at schedule start"
    );

    // Last period should end at end
    assert_eq!(
        schedule.last().unwrap().get_accrual_end(),
        end,
        "Last period should end at schedule end"
    );
    Ok(())
}

#[test]
fn test_year_fraction_calculation() {
    let start = date!(2024 - 01 - 01);
    let end = date!(2024 - 04 - 01);

    let day_count = DayCount::Act360;
    let yf = day_count
        .year_fraction(
            start,
            end,
            finstack_quant_core::dates::DayCountContext::default(),
        )
        .unwrap();

    // 91 days / 360 = 0.2527...
    assert!(
        yf > 0.25 && yf < 0.26,
        "Year fraction should be ~0.25: {}",
        yf
    );
}

#[test]
fn test_different_day_count_conventions() {
    let start = date!(2024 - 01 - 01);
    let end = date!(2024 - 07 - 01);

    let act360 = DayCount::Act360
        .year_fraction(
            start,
            end,
            finstack_quant_core::dates::DayCountContext::default(),
        )
        .unwrap();
    let act365 = DayCount::Act365F
        .year_fraction(
            start,
            end,
            finstack_quant_core::dates::DayCountContext::default(),
        )
        .unwrap();
    let thirty_360 = DayCount::Thirty360
        .year_fraction(
            start,
            end,
            finstack_quant_core::dates::DayCountContext::default(),
        )
        .unwrap();

    // Different day counts should produce different results
    assert!(act360 != act365, "ACT/360 should differ from ACT/365F");
    assert!(act360 != thirty_360, "ACT/360 should differ from 30/360");
}

#[test]
fn test_leap_year_handling() {
    let start = date!(2024 - 02 - 28);
    let end = date!(2024 - 03 - 01); // 2024 is a leap year

    let day_count = DayCount::Act365F;
    let yf = day_count
        .year_fraction(
            start,
            end,
            finstack_quant_core::dates::DayCountContext::default(),
        )
        .unwrap();

    // Should account for Feb 29 - 2 days in a 366-day year
    assert!(yf > 0.0, "Should handle leap year: {}", yf);
    assert!(yf < 0.01, "Two days should be small fraction: {}", yf);
}

#[test]
fn test_cap_floor_raw_cashflow_schedule_emits_period_flows() {
    use finstack_quant_cashflows::CashflowScheduleSource;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
    };
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
    use finstack_quant_core::money::Money;
    use finstack_quant_valuations_rates::cap_floor::{CapFloor, CapFloorVolType, RateOptionType};
    use rust_decimal::Decimal;

    let as_of = date!(2024 - 01 - 01);
    let disc = DiscountCurve::from_zero_rates(
        "USD_OIS",
        as_of,
        &[(1.0, 0.05), (5.0, 0.05)],
        finstack_quant_core::math::Compounding::Continuous,
        DayCount::Act360,
        finstack_quant_core::math::interp::InterpStyle::MonotoneConvex,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
    )
    .unwrap();
    let fwd = ForwardCurve::flat("USD_LIBOR_3M", as_of, 0.05, DayCount::Act360).unwrap();
    let vol = VolSurface::builder("USD_CAP_VOL")
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&[0.001, 1.0, 5.0])
        .secondary_values(&[0.01, 0.05, 0.10])
        .row(&[0.30, 0.30, 0.30])
        .row(&[0.30, 0.30, 0.30])
        .row(&[0.30, 0.30, 0.30])
        .build()
        .unwrap();
    let market = MarketContext::new()
        .insert(disc)
        .unwrap()
        .insert(fwd)
        .unwrap()
        .insert_surface(vol);
    let cap = CapFloor {
        id: "CAP-SCHED".into(),
        rate_option_type: RateOptionType::Cap,
        notional: Money::new(1_000_000.0, Currency::USD).unwrap(),
        strike: Decimal::try_from(0.05).unwrap(),
        start_date: date!(2024 - 03 - 01),
        maturity: date!(2025 - 03 - 01),
        frequency: Tenor::quarterly(),
        day_count: DayCount::Act360,
        stub: StubKind::None,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: None,
        discount_curve_id: "USD_OIS".into(),
        index_id: None,
        forward_curve_id: "USD_LIBOR_3M".into(),
        vol_surface_id: "USD_CAP_VOL".into(),
        vol_type: CapFloorVolType::Lognormal,
        vol_shift: 0.0,
        overnight_coupon: None,
        premium: None,
        spread_bp: Decimal::ZERO,
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Default::default(),
    };
    let sched = cap
        .raw_cashflow_schedule(&market, as_of)
        .expect("raw_cashflow_schedule must succeed");
    assert_eq!(sched.get_flows().len(), 4);
    assert!(
        sched
            .get_flows()
            .iter()
            .all(|f| f.get_amount().amount() > 0.0)
    );
}

#[test]
fn test_cap_floor_instrument_cashflows_reconciles_black76_and_hull_white_1f() {
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
    };
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_valuations_core::instruments::Instrument;
    use finstack_quant_valuations_core::instruments::PricingOptions;
    use finstack_quant_valuations_core::instruments::cashflow_export::instrument_cashflows;
    use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
    use finstack_quant_valuations_core::pricer::ModelKey;
    use finstack_quant_valuations_rates::cap_floor::CapFloor;

    let as_of = date!(2023 - 12 - 01);
    let mut cap = CapFloor::example().expect("CapFloor example");
    cap.instrument_pricing_overrides = InstrumentPricingOverrides::default()
        .with_hw1f_mean_reversion(0.03)
        .with_hw1f_sigma(0.01);

    let disc = DiscountCurve::from_zero_rates(
        cap.discount_curve_id.as_str(),
        as_of,
        &[(1.0, 0.04), (10.0, 0.04)],
        finstack_quant_core::math::Compounding::Continuous,
        DayCount::Act365F,
        finstack_quant_core::math::interp::InterpStyle::MonotoneConvex,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
    )
    .unwrap();
    let fwd =
        finstack_quant_valuations_test_support::discount_forward_curves::flat_forward_with_tenor(
            cap.forward_curve_id.as_str(),
            as_of,
            0.045,
            10.0,
        );
    let vol = VolSurface::builder(cap.vol_surface_id.as_str())
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&[0.001, 1.0, 10.0])
        .secondary_values(&[0.01, 0.05, 0.10])
        .row(&[0.30, 0.30, 0.30])
        .row(&[0.30, 0.30, 0.30])
        .row(&[0.30, 0.30, 0.30])
        .build()
        .unwrap();
    let market = MarketContext::new()
        .insert(disc)
        .unwrap()
        .insert(fwd)
        .unwrap()
        .insert_surface(vol);

    let black_export = instrument_cashflows(&cap, &market, "2023-12-01", "black76")
        .expect("CapFloor black76 export");
    let black_export_pv: f64 = black_export.flows.iter().map(|row| row.pv).sum();
    let black_pv = cap.value(&market, as_of).expect("Black76 PV").amount();
    assert!(!black_export.flows.is_empty());
    assert!((black_export_pv - black_pv).abs() < 1e-4);

    let hw_export = instrument_cashflows(&cap, &market, "2023-12-01", "hull_white_1f")
        .expect("CapFloor hull_white_1f export");
    let hw_export_pv: f64 = hw_export.flows.iter().map(|row| row.pv).sum();
    assert_eq!(hw_export.flows.len(), black_export.flows.len());
    let hw_pv = cap
        .price_with_metrics(
            &market,
            as_of,
            &[],
            PricingOptions::default().with_model(ModelKey::HullWhite1F),
        )
        .expect("HW1F price")
        .value
        .amount();
    assert!(
        (hw_export_pv - hw_pv).abs() < 1e-4,
        "HW1F export PV {hw_export_pv} must reconcile with HW1F PV {hw_pv}"
    );
    assert!(
        (hw_export_pv - black_export_pv).abs() > 1.0,
        "HW1F export must differ from Black76 export"
    );
    assert!(
        cap.raw_cashflow_schedule_for_model(&market, as_of, ModelKey::Normal)
            .is_err(),
        "Lognormal CapFloor must reject Normal cashflow export"
    );
}
