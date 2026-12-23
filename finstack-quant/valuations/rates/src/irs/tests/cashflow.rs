use super::*;
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::dates::BusinessDayConvention;
use finstack_quant_core::dates::{DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::fixings::fixing_series_id;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use time::macros::date;

#[test]
fn term_coupon_observation_cutoff_is_valuation_date_not_curve_base() {
    use finstack_quant_core::market_data::{
        scalars::ScalarTimeSeries, term_structures::ForwardCurve,
    };
    let mut irs = InterestRateSwap::example().expect("example");
    irs.notional = Money::from((10_000_000_i64, irs.notional.currency()));
    irs.float_leg.start = date!(2025 - 01 - 02);
    irs.float_leg.end = date!(2025 - 04 - 02);
    irs.float_leg.index_id = "TEST-TERM".into();
    irs.float_leg.forward_curve_id = "TEST-TERM".into();
    irs.float_leg.frequency = Tenor::quarterly();
    irs.float_leg.compounding = FloatingLegCompounding::Simple;
    irs.float_leg.reset_lag_days = 0;
    irs.float_leg.spread_bp = Decimal::ZERO;
    irs.float_leg.day_count = DayCount::Act360;
    irs.float_leg.calendar_id = Some("weekends_only".into());
    irs.float_leg.fixing_calendar_id = Some("weekends_only".into());
    let curve = ForwardCurve::flat(
        "TEST-TERM",
        date!(2025 - 01 - 01),
        0.04,
        finstack_quant_core::dates::DayCount::Act365F,
    )
    .expect("curve");
    let market = MarketContext::new()
        .insert(curve)
        .expect("insert market curve");
    let as_of = date!(2025 - 02 - 01);
    assert!(float_leg_schedule_with_curves_as_of(&irs, Some(&market), Some(as_of), true).is_err());
    let market = market.insert_series(
        ScalarTimeSeries::new(
            "FIXING:TEST-TERM",
            vec![(date!(2025 - 01 - 02), 0.06)],
            None,
            finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
            finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
        )
        .expect("fixing"),
    );
    let schedule = float_leg_schedule_with_curves_as_of(&irs, Some(&market), Some(as_of), true)
        .expect("schedule");
    let coupon = schedule
        .get_flows()
        .iter()
        .find(|cf| cf.get_kind() == CFKind::Floating)
        .expect("coupon");
    assert!(
        (coupon.get_amount().amount() - 150_000.0).abs() < 1e-6,
        "{}",
        coupon.get_amount()
    );
}

#[test]
fn future_ois_pv_uses_the_exact_daily_product_of_the_exported_coupon() {
    let as_of = date!(2023 - 12 - 20);
    let market = MarketContext::new()
        .insert(DiscountCurve::flat("USD-OIS", as_of, 0.0375, DayCount::Act365F).unwrap())
        .unwrap();
    let mut swap = InterestRateSwap::example().unwrap();
    swap.float_leg.forward_curve_id = swap.fixed_leg.discount_curve_id.clone();
    swap.float_leg.index_id = "USD-OIS".into();
    swap.float_leg.reset_lag_days = 0;
    swap.float_leg.payment_lag_days = 2;
    for compounding in [
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 2 },
        FloatingLegCompounding::CompoundedWithObservationShift { shift_days: 2 },
        FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days: 2 },
    ] {
        swap.float_leg.compounding = compounding;
        let schedule = |export| {
            float_leg_schedule_with_curves_as_of(&swap, Some(&market), Some(as_of), export)
                .expect("project overnight coupons")
        };
        let pv_only = schedule(false);
        let full = schedule(true);
        assert!(full.get_meta().projected_fixings.len() > 1000);
        assert!(pv_only.get_meta().projected_fixings.is_empty());
        assert_eq!(pv_only.get_flows(), full.get_flows(), "{compounding:?}");
    }
}

#[test]
fn ois_economics_mode_omits_only_projected_fixings() {
    use finstack_quant_cashflows::CashflowProvider;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::math::interp::InterpStyle;
    use finstack_quant_valuations_core::instruments::Instrument;
    use serde_json::json;

    let as_of = date!(2025 - 01 - 02);
    let mut irs = InterestRateSwap::example().expect("example IRS");
    irs.id = "OIS-PROJECTION-DETAILS".into();
    irs.notional = Money::from((10_000_000_i64, Currency::USD));
    irs.fixed_leg.start = as_of;
    irs.fixed_leg.end = date!(2025 - 01 - 10);
    irs.fixed_leg.frequency = Tenor::annual();
    irs.fixed_leg.day_count = DayCount::Act360;
    irs.fixed_leg.business_day_convention = BusinessDayConvention::Following;
    irs.fixed_leg.calendar_id = Some("weekends_only".into());
    irs.fixed_leg.stub = StubKind::ShortFront;
    irs.fixed_leg.payment_lag_days = 2;
    irs.float_leg.start = irs.fixed_leg.start;
    irs.float_leg.end = irs.fixed_leg.end;
    irs.float_leg.frequency = Tenor::annual();
    irs.float_leg.day_count = DayCount::Act360;
    irs.float_leg.business_day_convention = BusinessDayConvention::Following;
    irs.float_leg.calendar_id = Some("weekends_only".into());
    irs.float_leg.fixing_calendar_id = Some("weekends_only".into());
    irs.float_leg.forward_curve_id = "USD-OIS".into();
    irs.float_leg.stub = StubKind::ShortFront;
    irs.float_leg.reset_lag_days = 0;
    irs.float_leg.payment_lag_days = 2;
    let market = MarketContext::new()
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(as_of)
                .day_count(DayCount::Act365F)
                .knots([(0.0, 1.0), (1.0, 0.96), (5.0, 0.80)])
                .interp(InterpStyle::Linear)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("discount curve"),
        )
        .expect("insert market curve");

    // Independent decimal worksheet. Linear ACT/365F DFs, ACT/360 accrual
    // over Jan 2–10 and a 4% fixed coupon discounted to the Jan 14 payment.
    // The cutoff holds the Jan 7 overnight observation for both final days.
    const AMOUNT_TOLERANCE_USD: f64 = 1e-5;
    let jan2 = (date!(2025 - 01 - 02), 0.039_456_378_781_236_3);
    let jan3 = (date!(2025 - 01 - 03), 0.039_469_356_430_215_985);
    let jan6 = (date!(2025 - 01 - 06), 0.039_473_684_210_526_314);
    let jan7 = (date!(2025 - 01 - 07), 0.039_478_012_940_015_35);
    let jan8 = (date!(2025 - 01 - 08), 0.039_482_342_618_995_39);
    let jan9 = (date!(2025 - 01 - 09), 0.039_486_673_247_778_874);
    for (label, compounding, rate, coupon_usd, pv_usd, raw_fixings, exported_fixings) in [
        (
            "eligible",
            FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
            0.039_486_673_247_778_874,
            8_774.816_277_284_195,
            -113.922_598_307_241_78,
            vec![jan2, jan3, jan6, jan7, jan8, jan9],
            vec![jan2, jan3, jan6, jan7, jan8, jan9],
        ),
        (
            "cutoff",
            FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days: 2 },
            0.039_485_048_252_871_004,
            8_774.455_167_304_666,
            -114.283_233_402_412_52,
            vec![jan2, jan3, jan6, jan7, jan7, jan7],
            vec![jan2, jan3, jan6, jan7],
        ),
    ] {
        irs.float_leg.compounding = compounding;
        irs.validate().expect("valid compact OIS");
        let before = irs.cashflow_schedule(&market, as_of).expect("full export");
        let economics =
            float_leg_schedule_with_curves_as_of(&irs, Some(&market), Some(as_of), false)
                .expect("economics schedule");
        let full = float_leg_schedule_with_curves_as_of(&irs, Some(&market), Some(as_of), true)
            .expect("full floating schedule");
        assert!(economics.get_meta().projected_fixings.is_empty());
        assert_eq!(economics.get_flows().len(), 1);
        assert_eq!(full.get_flows().len(), 1);
        for flow in [&economics.get_flows()[0], &full.get_flows()[0]] {
            assert_eq!(flow.get_date(), date!(2025 - 01 - 14));
            assert_eq!(flow.get_kind(), CFKind::Floating);
            assert_eq!(flow.get_amount().currency(), Currency::USD);
            assert!((flow.get_accrual_factor() - 0.022_222_222_222_222_223).abs() <= 1e-12);
            assert!((flow.get_rate().expect("coupon rate") - rate).abs() <= 1e-12);
            assert!((flow.get_amount().amount() - coupon_usd).abs() <= AMOUNT_TOLERANCE_USD);
        }
        let amount_error = (economics.get_flows()[0].get_amount().amount()
            - full.get_flows()[0].get_amount().amount())
        .abs();
        assert!(amount_error <= AMOUNT_TOLERANCE_USD);
        let pv = irs.value(&market, as_of).expect("economics-only value");
        assert!(
            (pv.amount() - pv_usd).abs() <= AMOUNT_TOLERANCE_USD,
            "{label} {pv}"
        );
        let after = irs.cashflow_schedule(&market, as_of).expect("full export");
        for (observed, expected) in [
            (&full.get_meta().projected_fixings, raw_fixings),
            (&after.get_meta().projected_fixings, exported_fixings),
        ] {
            assert_eq!(observed.len(), expected.len());
            for (fixing, (date, expected_rate)) in observed.iter().zip(expected) {
                assert_eq!(
                    fixing.series_id,
                    fixing_series_id(irs.float_leg.index_id.as_str())
                );
                assert_eq!(fixing.date, date);
                assert!((fixing.value.expect("projected fixing") - expected_rate).abs() <= 1e-12);
            }
        }
        assert_eq!(
            serde_json::to_value(&before).expect("serialize before export"),
            serde_json::to_value(&after).expect("serialize after export")
        );
        eprintln!(
            "FQ_OIS_DIAGNOSTIC {}",
            json!({
                "case": format!("ois_p3/mode/{label}"),
                "data": {
                    "fixture": {"instrument": irs, "market": market, "as_of": as_of.to_string()},
                    "economics_schedule": economics,
                    "full_floating_schedule": full,
                    "public_export": after,
                    "coupon_amount_error_usd": amount_error,
                    "factor_and_rate_bound": 1e-12,
                    "coupon_amount_bound_usd": AMOUNT_TOLERANCE_USD,
                },
            })
        );
    }
}

#[test]
fn irs_leg_schedules_do_not_emit_notional_flows() {
    let irs = InterestRateSwap::example().expect("example IRS");
    let fixed = fixed_leg_schedule(&irs).expect("fixed schedule");
    assert!(
        fixed
            .get_flows()
            .iter()
            .all(|cf| cf.get_kind() == CFKind::Fixed || cf.get_kind() == CFKind::Stub),
        "fixed_leg_schedule should be coupon-only"
    );

    let as_of = irs.float_leg.start - time::Duration::days(7);
    let fwd = finstack_quant_core::market_data::term_structures::ForwardCurve::flat(
        irs.float_leg.forward_curve_id.as_str(),
        as_of,
        0.04,
        DayCount::Act360,
    )
    .expect("projection");
    let market = MarketContext::new().insert(fwd).expect("insert forward");
    let float = float_leg_schedule_with_curves_as_of(&irs, Some(&market), Some(as_of), true)
        .expect("float schedule");
    assert!(
        float
            .get_flows()
            .iter()
            .all(|cf| cf.get_kind() == CFKind::Floating),
        "float_leg_schedule should be coupon-only"
    );
}

#[test]
fn matured_term_swap_keeps_its_unsettled_payment_and_expires_without_curves() {
    use finstack_quant_core::market_data::scalars::{
        ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
    };
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_valuations_core::instruments::Instrument;
    let mut swap = InterestRateSwap::example().expect("swap");
    let start = date!(2025 - 01 - 02);
    let maturity = date!(2025 - 04 - 02);
    let pay = date!(2025 - 04 - 04);
    swap.fixed_leg.start = start;
    swap.fixed_leg.end = maturity;
    swap.fixed_leg.frequency = Tenor::quarterly();
    swap.fixed_leg.payment_lag_days = 0;
    swap.float_leg.start = start;
    swap.float_leg.end = maturity;
    swap.float_leg.frequency = Tenor::quarterly();
    swap.float_leg.reset_lag_days = 0;
    swap.float_leg.payment_lag_days = 2;
    swap.float_leg.spread_bp = Decimal::ZERO;
    let empty = MarketContext::new();
    assert_eq!(
        swap.last_payment_date(&empty, maturity)
            .expect("last payment"),
        Some(pay)
    );
    assert_eq!(swap.value(&empty, pay).expect("settled swap").amount(), 0.0);
    let disc = DiscountCurve::flat(
        swap.fixed_leg.discount_curve_id.as_str(),
        maturity,
        0.0,
        DayCount::Act365F,
    )
    .expect("discount");
    let fixing = ScalarTimeSeries::new(
        "FIXING:USD-SOFR-3M",
        vec![(start, 0.06)],
        Some(swap.notional.currency()),
        SeriesInterpolation::Step,
        SeriesExtrapolation::Error,
    )
    .expect("term fixing");
    let market = empty
        .insert(disc)
        .expect("insert discount")
        .insert_series(fixing);
    let expected = 150_000.0; // 6% annual fixing on USD 10M for 90 ACT/360 days
    assert!(
        (swap
            .pv_float_leg(&market, maturity)
            .expect("unsettled coupon")
            - expected)
            .abs()
            < 1e-8
    );
}

#[test]
fn act365l_fixed_leg_classifies_actual_coupons_without_a_synthetic_period() {
    // Offline ACT/365L fractions and USD 5% coupon on 1M.
    for (start, end, frequency, stub, expected_accrual, expected_usd, kind) in [
        (
            date!(2023 - 03 - 01),
            date!(2024 - 03 - 01),
            Tenor::annual(),
            StubKind::ShortFront,
            1.0,
            50_000.0,
            CFKind::Fixed,
        ),
        (
            date!(2024 - 03 - 01),
            date!(2025 - 01 - 01),
            Tenor::annual(),
            StubKind::ShortFront,
            0.8383561643835616,
            41917.808219178085,
            CFKind::Stub,
        ),
        (
            date!(2023 - 12 - 01),
            date!(2025 - 01 - 01),
            Tenor::annual(),
            StubKind::LongFront,
            1.0876712328767124,
            54383.56164383562,
            CFKind::Stub,
        ),
        (
            date!(2023 - 12 - 01),
            date!(2024 - 03 - 01),
            Tenor::quarterly(),
            StubKind::ShortFront,
            0.24863387978142076,
            12431.693989071038,
            CFKind::Fixed,
        ),
    ] {
        let mut irs = InterestRateSwap::example().expect("example IRS");
        irs.notional = Money::from((1_000_000_i64, irs.notional.currency()));
        irs.fixed_leg.start = start;
        irs.fixed_leg.end = end;
        irs.fixed_leg.frequency = frequency;
        irs.fixed_leg.stub = stub;
        irs.fixed_leg.day_count = DayCount::Act365L;
        irs.fixed_leg.business_day_convention = BusinessDayConvention::Unadjusted;
        irs.fixed_leg.calendar_id = Some("weekends_only".into());
        irs.fixed_leg.rate = Decimal::new(5, 2);
        let schedule = fixed_leg_schedule(&irs).expect("ACT/365L fixed schedule");
        let flows = schedule.get_flows();
        assert_eq!(flows.len(), 1);
        assert_eq!(flows[0].get_kind(), kind);
        assert!((flows[0].get_accrual_factor() - expected_accrual).abs() < 1e-14);
        assert!((flows[0].get_amount().amount() - expected_usd).abs() < 1e-8);
    }
}

#[test]
fn fixed_leg_classifies_clamped_months_on_the_original_roll_grid() {
    for (start, end, stub, expected_kinds) in [
        (
            date!(2025 - 01 - 30),
            date!(2025 - 03 - 30),
            StubKind::ShortFront,
            vec![CFKind::Fixed, CFKind::Fixed],
        ),
        (
            date!(2025 - 02 - 28),
            date!(2025 - 03 - 30),
            StubKind::LongFront,
            vec![CFKind::Fixed],
        ),
        (
            date!(2025 - 02 - 28),
            date!(2025 - 03 - 30),
            StubKind::LongBack,
            vec![CFKind::Stub],
        ),
        (
            date!(2025 - 01 - 28),
            date!(2025 - 03 - 30),
            StubKind::LongBack,
            vec![CFKind::Fixed, CFKind::Stub],
        ),
        (
            date!(2025 - 01 - 29),
            date!(2025 - 03 - 30),
            StubKind::LongFront,
            vec![CFKind::Stub, CFKind::Fixed],
        ),
    ] {
        let mut irs = InterestRateSwap::example().expect("example IRS");
        irs.fixed_leg.start = start;
        irs.fixed_leg.end = end;
        irs.fixed_leg.frequency = Tenor::monthly();
        irs.fixed_leg.stub = stub;
        irs.fixed_leg.day_count = DayCount::Act365L;
        irs.fixed_leg.business_day_convention = BusinessDayConvention::Unadjusted;
        irs.fixed_leg.calendar_id = Some("weekends_only".into());
        irs.fixed_leg.end_of_month = false;
        let schedule = fixed_leg_schedule(&irs).expect("monthly fixed schedule");
        let kinds: Vec<_> = schedule
            .get_flows()
            .iter()
            .map(|cf| cf.get_kind())
            .collect();
        assert_eq!(kinds, expected_kinds, "{start} to {end}, {stub:?}");
    }
}

#[test]
fn compounded_irs_spread_uses_holiday_adjusted_accrual_fraction() {
    let as_of = date!(2024 - 12 - 02);
    let mut irs = InterestRateSwap::example().expect("example IRS");
    irs.notional = Money::from((1_000_000_i64, irs.notional.currency()));
    irs.float_leg.start = date!(2025 - 01 - 02);
    irs.float_leg.end = date!(2025 - 07 - 04);
    irs.float_leg.frequency = Tenor::semi_annual();
    irs.float_leg.day_count = DayCount::Act360;
    irs.float_leg.business_day_convention = BusinessDayConvention::ModifiedFollowing;
    irs.float_leg.calendar_id = Some("usny".into());
    irs.float_leg.forward_curve_id = "USD-SOFR".into();
    irs.float_leg.spread_bp = Decimal::from(100);
    irs.float_leg.compounding = FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 };
    let market = MarketContext::new()
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(as_of)
                .day_count(DayCount::Act365F)
                .knots([(0.0, 1.0), (1.0, 0.97)])
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("discount"),
        )
        .expect("insert market curve")
        .insert(ForwardCurve::flat("USD-SOFR", as_of, 0.0, DayCount::Act360).expect("forward"))
        .expect("insert market curve");

    let schedule = float_leg_schedule_with_curves_as_of(&irs, Some(&market), Some(as_of), true)
        .expect("compounded schedule");
    // The short front stub ends Jan 6 after adjustment. July 4
    // moves to July 7. Both ACT/360 coupons earn 100 bp on USD 1M.
    let flows = schedule.get_flows();
    assert_eq!(flows.len(), 2);
    for (flow, (accrual, usd)) in flows.iter().zip([
        (0.011111111111111112, 111.11111111111111),
        (0.5055555555555555, 5055.555555555556),
    ]) {
        assert!(
            (flow.get_accrual_factor() - accrual).abs() < 1e-15,
            "accrual={}",
            flow.get_accrual_factor()
        );
        assert!((flow.get_amount().amount() - usd).abs() < 5e-10);
    }
}

/// A lookback leaves accrual weights on their contractual dates.
#[test]
fn overnight_shift_semantics_follow_the_production_schedule() {
    use finstack_quant_cashflows::builder::OvernightObservationSchedule;
    let calendar = finstack_quant_core::dates::calendar_by_id_strict("weekends_only").unwrap();
    let start = date!(2025 - 01 - 10);
    let end = date!(2025 - 01 - 13);
    for (method, fixing, weight_start, weight_end, days) in [
        (
            FloatingLegCompounding::CompoundedInArrears { lookback_days: 5 },
            date!(2025 - 01 - 03),
            start,
            end,
            3,
        ),
        (
            FloatingLegCompounding::CompoundedWithObservationShift { shift_days: 2 },
            date!(2025 - 01 - 08),
            date!(2025 - 01 - 08),
            date!(2025 - 01 - 09),
            1,
        ),
    ] {
        let schedule = OvernightObservationSchedule::compile(start, end, method, calendar).unwrap();
        let row = &schedule.observations()[0];
        assert_eq!(row.observation_date, fixing);
        assert_eq!(row.weight_start, weight_start);
        assert_eq!(row.weight_end, weight_end);
        assert_eq!(row.weight_days, days);
    }
}

/// Monday April 14 to Monday April 21, 2025 pays seven days on a rate observed
/// from April 10 to April 16. SOFR was not published on Good Friday, April 18.
#[test]
fn a_shifted_swap_coupon_pays_its_window_rate_on_the_calculation_period() {
    use finstack_quant_core::market_data::{
        scalars::{ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation},
        term_structures::ForwardCurve,
    };
    let mut irs = InterestRateSwap::example().expect("example");
    irs.notional = Money::from((10_000_000_i64, irs.notional.currency()));
    let leg = &mut irs.float_leg;
    leg.start = date!(2025 - 04 - 14);
    leg.end = date!(2025 - 04 - 21);
    leg.index_id = "USD-SOFR".into();
    leg.forward_curve_id = "USD-SOFR".into();
    leg.frequency = Tenor::quarterly();
    leg.compounding = FloatingLegCompounding::CompoundedWithObservationShift { shift_days: 2 };
    leg.reset_lag_days = 0;
    leg.spread_bp = Decimal::ZERO;
    leg.day_count = DayCount::Act360;
    leg.calendar_id = Some("sofr".into());
    leg.fixing_calendar_id = Some("sofr".into());
    let as_of = date!(2025 - 04 - 17);
    let market = MarketContext::new()
        .insert(ForwardCurve::flat("USD-SOFR", as_of, 0.09, DayCount::Act360).expect("curve"))
        .expect("insert market curve")
        .insert(DiscountCurve::flat("USD-OIS", as_of, 0.09, DayCount::Act365F).expect("curve"))
        .expect("insert market curve")
        .insert_series(
            ScalarTimeSeries::new(
                "FIXING:USD-SOFR",
                vec![
                    (date!(2025 - 04 - 10), 0.038),
                    (date!(2025 - 04 - 11), 0.0385),
                    (date!(2025 - 04 - 14), 0.04),
                    (date!(2025 - 04 - 15), 0.0405),
                ],
                None,
                SeriesInterpolation::Step,
                SeriesExtrapolation::Error,
            )
            .expect("fixings"),
        );
    let schedule = float_leg_schedule_with_curves_as_of(&irs, Some(&market), Some(as_of), true)
        .expect("schedule");
    let coupons: Vec<_> = schedule
        .get_flows()
        .iter()
        .filter(|flow| flow.get_kind() == CFKind::Floating)
        .collect();
    assert_eq!(coupons.len(), 1);
    // (1+3.80%/360)(1+3.85%*3/360)(1+4.00%/360)(1+4.05%/360) - 1 over six days is
    // 3.9008503436%, paid on 7/360.
    assert!((coupons[0].get_accrual_factor() - 0.019_444_444_444_444_445).abs() < 1e-15);
    assert!(
        (coupons[0].get_amount().amount() - 7_584.986_779_264_895).abs() < 1e-6,
        "{}",
        coupons[0].get_amount()
    );
}

/// W-13: A single-curve OIS leg with a non-zero rate cut-off must NOT be
/// priced via the plain compounded DF identity. The fast path freezes no
/// rates, so on a steep curve it produces the same PV as a no-cut-off leg.
/// After the fix, the rate cut-off is explicitly applied and the two legs
/// must differ.
#[test]
fn single_curve_ois_rate_cutoff_differs_from_no_cutoff() {
    use crate::{FixedLegSpec, FloatLegSpec};
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{BusinessDayConvention, DayCount, StubKind, Tenor};
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::money::Money;
    use finstack_quant_core::types::{CurveId, InstrumentId};
    use rust_decimal::Decimal;
    use time::Month;

    let date = |y: i32, m: u8, d: u8| {
        Date::from_calendar_date(y, Month::try_from(m).expect("month"), d).expect("date")
    };

    let as_of = date(2024, 1, 1);
    let start = date(2024, 1, 1);
    let end = date(2024, 4, 1);

    let disc_id = CurveId::new("USD-OIS");
    // Steep discount curve: short end ~2%, long end ~8% (steeply upward).
    let disc = DiscountCurve::builder(disc_id.clone())
        .base_date(as_of)
        .knots(vec![
            (0.0, 1.0),
            (0.10, 0.998_001_998_667_333_1),
            (0.25, 0.980_198_673_306_755_3),
            (1.0, 0.923_116_346_386_635_8),
        ])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");

    let build_swap = |id: &str, compounding: FloatingLegCompounding| {
        InterestRateSwap::builder()
            .id(InstrumentId::new(id))
            .notional(Money::from((10_000_000_i64, Currency::USD)))
            .side(PayReceive::Pay)
            .fixed_leg(FixedLegSpec {
                discount_curve_id: disc_id.clone(),
                rate: Decimal::ZERO,
                frequency: Tenor::quarterly(),
                day_count: DayCount::Act360,
                business_day_convention: BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: StubKind::ShortFront,
                start,
                end,

                payment_lag_days: 0,
                end_of_month: false,
            })
            .float_leg(FloatLegSpec {
                discount_curve_id: disc_id.clone(),
                index_id: disc_id.as_str().into(),
                forward_curve_id: disc_id.clone(), // single-curve OIS
                spread_bp: Decimal::ZERO,
                frequency: Tenor::quarterly(),
                day_count: DayCount::Act360,
                business_day_convention: BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: StubKind::ShortFront,
                reset_lag_days: 0,
                fixing_calendar_id: None,
                start,
                end,
                compounding,
                payment_lag_days: 0,
                end_of_month: false,
            })
            .build()
            .expect("swap")
    };

    let swap_no_cutoff = build_swap(
        "OIS-NO-CUTOFF",
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
    );
    // 5-day rate cut-off freezes the last 5 overnight rates of each period.
    let swap_cutoff = build_swap("OIS-CUTOFF-5D", FloatingLegCompounding::rate_cutoff(5));

    // Single-curve: only the discount curve is loaded (proj is None).
    let ctx = MarketContext::new()
        .insert(disc)
        .expect("insert market curve");

    let sched_no_cutoff =
        float_leg_schedule_with_curves_as_of(&swap_no_cutoff, Some(&ctx), Some(as_of), true)
            .expect("no-cutoff schedule");
    let sched_cutoff =
        float_leg_schedule_with_curves_as_of(&swap_cutoff, Some(&ctx), Some(as_of), true)
            .expect("cutoff schedule");

    assert_eq!(sched_no_cutoff.get_flows().len(), 1);
    assert_eq!(sched_cutoff.get_flows().len(), 1);
    let pv_no_cutoff = sched_no_cutoff.get_flows()[0].get_amount().amount();
    let pv_cutoff = sched_cutoff.get_flows()[0].get_amount().amount();

    assert!(
        (pv_no_cutoff - pv_cutoff).abs() > 1.0,
        "single-curve OIS rate cut-off must change the floating coupon on a \
         steep curve: no_cutoff={pv_no_cutoff}, cutoff={pv_cutoff}"
    );
}

#[test]
fn compounded_float_leg_propagates_invalid_fixing_index_id_instead_of_swallowing() {
    let as_of = date!(2024 - 12 - 02);
    let mut irs = InterestRateSwap::example().expect("example IRS");
    irs.float_leg.start = date!(2025 - 01 - 02);
    irs.float_leg.end = date!(2025 - 04 - 02);
    irs.float_leg.forward_curve_id = "USD-OIS".into();
    irs.float_leg.compounding = FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 };
    irs.float_leg.calendar_id = Some("weekends_only".into());
    irs.float_leg.fixing_calendar_id = Some("weekends_only".into());

    let market = MarketContext::new()
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(as_of)
                .day_count(DayCount::Act365F)
                .knots([(0.0, 1.0), (1.0, 0.96)])
                .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("discount"),
        )
        .expect("insert market curve");

    // Valid index_id with absent fixing series falls back cleanly to curve projection.
    irs.float_leg.index_id = "USD-SOFR".into();
    assert!(float_leg_schedule_with_curves_as_of(&irs, Some(&market), Some(as_of), false).is_ok());

    // Malformed fixing index_id must propagate Validation instead of being swallowed.
    for bad_id in ["", "FIXING:USD-SOFR"] {
        irs.float_leg.index_id = bad_id.into();
        let err = float_leg_schedule_with_curves_as_of(&irs, Some(&market), Some(as_of), false)
            .expect_err("invalid fixing index_id must propagate error");
        assert_eq!(
            err.kind(),
            finstack_quant_core::ErrorKind::Validation,
            "expected Validation for index_id={bad_id:?}, got: {err}"
        );
    }
}
