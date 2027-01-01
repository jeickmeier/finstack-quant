use super::{
    FinancingLegContext, TotalReturnLegParams, TrsEngine, TrsReturnModel,
    financing_period_projection, financing_period_rate,
};
use crate::instruments::FinancingLegSpec;
use crate::instruments::TrsScheduleSpec;
use finstack_quant_cashflows::builder::FloatingLegCompounding;
use finstack_quant_cashflows::builder::ScheduleParams;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DateExt, DayCount, DayCountContext, StubKind, Tenor,
};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use rust_decimal::Decimal;
use time::Month;

fn date(y: i32, m: u8, d: u8) -> Date {
    Date::from_calendar_date(y, Month::try_from(m).expect("month"), d).expect("date")
}

#[test]
fn act365l_financing_coupons_preserve_actual_periods_and_the_pv_spread_identity() {
    // Independent ACT/365L schedule references for USD 1m. For each
    // period the two entries are (end projection factor, floating USD,
    // all-in USD). Term deposits are simple at 5%, overnight deposits
    // compound at 5% on weekdays including Friday's weekend accrual.
    // The terminal factors suffice on an unshifted, unseasoned coupon.
    // The full daily rate path is covered by the overnight projector tests.
    for (start, end, frequency, stub, expected_annuity, term, overnight) in [
        (
            date(2023, 3, 1),
            date(2024, 3, 1),
            Tenor::annual(),
            StubKind::ShortFront,
            1_000_000.0,
            (0.952_380_952_380_952_3, 50_000.0, 60_000.0),
            (
                0.951_235_441_362_620_1,
                51_264.446_757_288_526,
                61_264.446_757_288_526,
            ),
        ),
        (
            date(2023, 12, 1),
            date(2024, 3, 1),
            Tenor::quarterly(),
            StubKind::ShortFront,
            248_633.879_781_420_78,
            (
                0.987_720_955_336_661_7,
                12_431.693_989_071_038,
                14_918.032_786_885_246,
            ),
            (
                0.987_646_817_487_715,
                12_507.692_318_300_506,
                14_994.031_116_114_713,
            ),
        ),
        (
            date(2024, 3, 1),
            date(2025, 1, 1),
            Tenor::annual(),
            StubKind::ShortFront,
            838_356.164_383_561_7,
            (
                0.959_768_603_733_894_3,
                41_917.808_219_178_085,
                50_301.369_863_013_7,
            ),
            (
                0.958_953_722_469_620_4,
                42_803.189_109_764_295,
                51_186.750_753_599_91,
            ),
        ),
        (
            date(2023, 12, 1),
            date(2025, 1, 1),
            Tenor::annual(),
            StubKind::LongFront,
            1_087_671.232_876_712_2,
            (
                0.948_421_462_907_626_3,
                54_383.561_643_835_616,
                65_260.273_972_602_74,
            ),
            (
                0.947_075_342_906_789_4,
                55_882.203_553_914_456,
                66_758.915_882_681_58,
            ),
        ),
    ] {
        let as_of = start.previous_day().expect("valuation date");
        let schedule = TrsScheduleSpec::from_params(
            start,
            end,
            ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency,
                day_count: DayCount::Act365L,
                business_day_convention: BusinessDayConvention::Unadjusted,
                calendar_id: Some("weekends_only".into()),
                stub,
                grid: finstack_quant_core::dates::GridMode::Natural,
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            })
            .expect("valid schedule conventions"),
        );
        let disc = DiscountCurve::builder("DISC")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (3.0, 1.0)])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("flat discount");
        let notional = Money::from((1_000_000_i64, Currency::USD));
        for (compounding, (end_factor, expected_float, expected_total)) in [
            (FloatingLegCompounding::Simple, term),
            (
                FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
                overnight,
            ),
        ] {
            let fwd = ForwardCurve::from_dates(
                "TERM",
                as_of,
                &[(as_of, 1.0), (start, 1.0), (end, end_factor)],
                DayCount::Act365F,
                finstack_quant_core::math::interp::InterpStyle::LogLinear,
                finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
                None,
            )
            .expect("dated forward factors");
            let market = MarketContext::new()
                .insert(disc.clone())
                .expect("insert market curve")
                .insert(fwd)
                .expect("insert market curve");
            let financing = FinancingLegSpec {
                discount_curve_id: CurveId::new("DISC"),
                forward_curve_id: CurveId::new("TERM"),
                index_id: finstack_quant_core::types::IndexId::new("TERM"),
                reset_lag_days: 0,
                spread_bp: Decimal::from(100),
                day_count: DayCount::Act365L,
                compounding,
            };
            let annuity = TrsEngine::financing_annuity(
                &financing, &schedule, notional, &market, as_of, false,
            )
            .expect("ACT/365L annuity");
            let float_pv = TrsEngine::pv_financing_float_only(
                &financing, &schedule, notional, &market, as_of, false,
            )
            .expect("ACT/365L floating PV");
            let total_pv =
                TrsEngine::pv_financing_leg(&financing, &schedule, notional, &market, as_of, false)
                    .expect("ACT/365L financing PV");
            // Original annuity tolerance in USD. Allow sub-microdollar
            // rounding of the daily factors in both financing prices.
            assert!((annuity - expected_annuity).abs() < 1e-8);
            assert!(
                (float_pv - expected_float).abs() < 1e-7,
                "{start} -> {end}, {compounding:?}: expected {expected_float}, got {float_pv}"
            );
            assert!((total_pv.amount() - expected_total).abs() < 1e-7);
        }
    }
}

struct FlatReturnModel {
    rate: f64,
}

struct SequencedReturnModel {
    returns: [f64; 3],
    next_idx: std::sync::atomic::AtomicUsize,
}

impl TrsReturnModel for FlatReturnModel {
    fn period_return(
        &self,
        _inputs: &super::PeriodReturnInputs,
        _context: &MarketContext,
    ) -> finstack_quant_core::Result<f64> {
        Ok(self.rate)
    }
}

impl TrsReturnModel for SequencedReturnModel {
    fn period_return(
        &self,
        _inputs: &super::PeriodReturnInputs,
        _context: &MarketContext,
    ) -> finstack_quant_core::Result<f64> {
        let idx = self.next_idx.load(std::sync::atomic::Ordering::SeqCst);
        self.next_idx
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(self.returns[idx])
    }
}

#[test]
fn trs_total_return_leg_preserves_small_residual_after_large_cancelling_periods() {
    let as_of = date(2025, 1, 1);
    let end = date(2025, 4, 1);
    let schedule = TrsScheduleSpec::from_params(
        as_of,
        end,
        ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
            frequency: Tenor::monthly(),
            day_count: DayCount::Act365F,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: Some("weekends_only".into()),
            stub: StubKind::None,
            grid: finstack_quant_core::dates::GridMode::Natural,
            payment_lag_days: 0,
            adjust_accrual_dates: false,
        })
        .expect("valid schedule conventions"),
    );

    let disc = DiscountCurve::builder(CurveId::new("DISC"))
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (1.0, 1.0)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");

    let ctx = MarketContext::new()
        .insert(disc)
        .expect("insert market curve");
    let params = TotalReturnLegParams {
        schedule: &schedule,
        notional: Money::from((1_i64, Currency::USD)),
        discount_curve_id: "DISC",
        include_today: false,
    };
    let model = SequencedReturnModel {
        returns: [1e16, 1.0, -1e16],
        next_idx: std::sync::atomic::AtomicUsize::new(0),
    };

    let pv = TrsEngine::pv_total_return_leg_with_model(params, &ctx, as_of, &model).expect("pv");

    assert_eq!(pv.amount(), 1.0);
}

#[test]
fn trs_total_return_leg_uses_curve_df_between_dates() {
    let as_of = date(2024, 12, 31);
    let start = date(2025, 1, 1);
    let end = date(2026, 1, 1);
    let schedule = TrsScheduleSpec::from_params(
        start,
        end,
        ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act365F,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: Some("weekends_only".into()),
            stub: StubKind::None,
            grid: finstack_quant_core::dates::GridMode::Natural,
            payment_lag_days: 0,
            adjust_accrual_dates: false,
        })
        .expect("valid schedule conventions"),
    );

    let disc = DiscountCurve::builder(CurveId::new("DISC"))
        .base_date(as_of)
        .day_count(DayCount::Act360)
        .knots([(0.0, 1.0), (1.0, 0.95)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");

    let ctx = MarketContext::new()
        .insert(disc)
        .expect("insert market curve");
    let params = TotalReturnLegParams {
        schedule: &schedule,
        notional: Money::from((1_000_000_i64, Currency::USD)),
        discount_curve_id: "DISC",
        include_today: false,
    };
    let model = FlatReturnModel { rate: 0.05 };

    let pv = TrsEngine::pv_total_return_leg_with_model(params, &ctx, as_of, &model).expect("pv");

    // Offline quarterly USD 50,000 payments, discounted at 91, 182,
    // 274 and 366 ACT/360 days on a 0.95 annual factor, to the cent.
    assert!((pv.amount() - 193_621.007_927_147_64).abs() < 0.01);
}

#[test]
fn trs_financing_leg_uses_curve_clock_and_contractual_accrual() {
    let as_of = date(2024, 12, 31);
    let start = date(2025, 1, 1);
    let end = date(2026, 1, 1);
    let schedule = TrsScheduleSpec::from_params(
        start,
        end,
        ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act365F,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: Some("weekends_only".into()),
            stub: StubKind::None,
            grid: finstack_quant_core::dates::GridMode::Natural,
            payment_lag_days: 0,
            adjust_accrual_dates: false,
        })
        .expect("valid schedule conventions"),
    );

    let disc = DiscountCurve::builder(CurveId::new("DISC"))
        .base_date(as_of)
        .day_count(DayCount::Act360)
        .knots([(0.0, 1.0), (1.0, 0.95)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");

    let fwd = ForwardCurve::from_zero_rates(
        CurveId::new("FWD"),
        as_of,
        &[(0.0, 0.03), (1.0, 0.04)],
        finstack_quant_core::math::Compounding::Continuous,
        DayCount::Act360,
        finstack_quant_core::math::interp::InterpStyle::LogLinear,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
    )
    .expect("forward curve");

    let ctx = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(fwd)
        .expect("insert market curve");

    let financing = FinancingLegSpec {
        discount_curve_id: CurveId::new("DISC"),
        forward_curve_id: CurveId::new("FWD"),
        index_id: finstack_quant_core::types::IndexId::new("FWD"),
        reset_lag_days: 0,
        spread_bp: Decimal::ZERO,
        day_count: DayCount::Act365F,
        compounding: FloatingLegCompounding::Simple,
    };

    let pv = TrsEngine::pv_financing_leg(
        &financing,
        &schedule,
        Money::from((1_000_000_i64, Currency::USD)),
        &ctx,
        as_of,
        false,
    )
    .expect("pv");

    // Quarterly ACT/365F coupons on a 4% continuous ACT/360 projection,
    // discounted at the same 0.95 yearly factor as the return leg.
    // A one-cent bound distinguishes the contractual and curve clocks.
    assert!((pv.amount() - 39_456.790_621_862_994).abs() < 0.01);
}

/// Regression test: an in-progress compounded financing period that
/// straddles `as_of` must splice realized daily fixings (period_start → as_of)
/// with projected forwards (as_of → period_end), NOT project the whole period
/// from the forward curve. This test verifies that the spliced result differs
/// from the all-projected result, and matches a hand-computed expected value.
#[test]
fn trs_financing_leg_ois_in_progress_splices_realized_and_projected() {
    // Period: 2025-01-06 (Mon) → 2025-02-03 (Mon), 28 days. as_of = 2025-01-20 (Mon, mid-period).
    // Both endpoints are Mondays so ModifiedFollowing leaves them unchanged.
    // The January 17 SOFR is first published after the January 20 holiday.
    let period_start = date(2025, 1, 6);
    let period_end = date(2025, 2, 3);
    let as_of = date(2025, 1, 20);

    // Flat OIS forward at 5%.
    let fwd = ForwardCurve::flat(CurveId::new("SOFR"), period_start, 0.05, DayCount::Act360)
        .expect("forward curve");

    // Include January 17 in the input series to verify that it cannot be used early.
    let realized_dates: Vec<Date> = {
        let mut ds = Vec::new();
        let mut d = period_start;
        while d < as_of {
            let wd = d.weekday();
            use time::Weekday;
            if !matches!(wd, Weekday::Saturday | Weekday::Sunday) {
                ds.push(d);
            }
            d = d.next_day().expect("next day");
        }
        ds
    };
    let realized_obs: Vec<(Date, f64)> = realized_dates.iter().map(|&d| (d, 0.04)).collect();
    let fixing_series = ScalarTimeSeries::new(
        "FIXING:SOFR",
        realized_obs,
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .expect("fixing series");

    let disc = DiscountCurve::builder(CurveId::new("DISC"))
        .base_date(as_of)
        .day_count(DayCount::Act360)
        .knots([(0.0, 1.0), (1.0, 1.0)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");

    let ctx = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(fwd.clone())
        .expect("insert market curve")
        .insert_series(fixing_series);

    // TRS with a single monthly period (period_start → period_end).
    // Use StubKind::Short so ScheduleBuilder does not require an exact integer
    // multiple of the tenor between start and end dates.
    let schedule = TrsScheduleSpec::from_params(
        period_start,
        period_end,
        ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
            frequency: Tenor::monthly(),
            day_count: DayCount::Act365F,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: Some("weekends_only".into()),
            stub: StubKind::ShortBack,
            grid: finstack_quant_core::dates::GridMode::Natural,
            payment_lag_days: 0,
            adjust_accrual_dates: false,
        })
        .expect("valid schedule conventions"),
    );

    let financing = FinancingLegSpec {
        discount_curve_id: CurveId::new("DISC"),
        forward_curve_id: CurveId::new("SOFR"),
        index_id: finstack_quant_core::types::IndexId::new("SOFR"),
        reset_lag_days: 0,
        spread_bp: Decimal::ZERO,
        day_count: DayCount::Act360,
        compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
    };

    let notional = Money::from((1_000_000_i64, Currency::USD));
    let pv_spliced =
        TrsEngine::pv_financing_leg(&financing, &schedule, notional, &ctx, as_of, false)
            .expect("pv_spliced");

    // At the January 20 cutoff, January 16 is the last published value date.
    // Subsequent funding factors telescope along the flat 5% continuous curve.
    // Eight one-day and one three-day ACT/360 fixings at 4%, then 17
    // projected days. The independently compounded USD cash is undiscounted.
    let expected_pv = 3_589.655_848_684_368;

    // Compute the all-projected value (the buggy result before the fix).
    let ctx_no_fixings = MarketContext::new()
        .insert(
            DiscountCurve::builder(CurveId::new("DISC"))
                .base_date(as_of)
                .day_count(DayCount::Act360)
                .knots([(0.0, 1.0), (1.0, 1.0)])
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("disc no_fixings"),
        )
        .expect("insert market curve")
        .insert(fwd)
        .expect("insert market curve");
    let pv_all_projected = TrsEngine::pv_financing_leg(
        &financing,
        &schedule,
        notional,
        &ctx_no_fixings,
        as_of,
        false,
    );
    // The spliced PV must match the hand-computed expected value.
    let diff = (pv_spliced.amount() - expected_pv).abs();
    assert!(
        diff < 1.0, // within $1 on $1M notional
        "Spliced PV ({:.2}) must match expected ({:.2}); diff = {:.4}",
        pv_spliced.amount(),
        expected_pv,
        diff
    );

    // The all-projected path (no fixings) must error after the fix, because
    // a missing realized fixing for an in-progress OIS period is a hard error.
    assert!(
        pv_all_projected.is_err(),
        "In-progress OIS financing period without fixings must error after the fix"
    );

    // The spliced result must differ materially from the all-projected-at-5%
    // result (which would be CF_5pct - 1 normalized, i.e. biased high since
    // the realized sub-period was actually at 4%).
    let pv_all5 = 3_895.957_042_874_243_6;
    assert!(
        (pv_spliced.amount() - pv_all5).abs() > 100.0,
        "Spliced PV ({:.2}) must differ materially from all-5% projected ({:.2})",
        pv_spliced.amount(),
        pv_all5
    );
}

#[test]
fn trs_term_rate_started_period_requires_exact_reset_fixing() {
    let period_start = date(2025, 1, 6);
    let period_end = date(2025, 4, 7);
    let as_of = date(2025, 2, 3);
    let fwd = ForwardCurve::flat("USD-TERM-3M", period_start, 0.05, DayCount::Act360)
        .expect("forward curve");
    let financing = FinancingLegSpec {
        discount_curve_id: CurveId::new("DISC"),
        forward_curve_id: CurveId::new("USD-TERM-3M"),
        index_id: finstack_quant_core::types::IndexId::new("USD-TERM-3M"),
        reset_lag_days: 0,
        spread_bp: Decimal::ZERO,
        day_count: DayCount::Act360,
        compounding: FloatingLegCompounding::Simple,
    };
    let year_fraction = DayCount::Act360
        .year_fraction(period_start, period_end, DayCountContext::default())
        .expect("year fraction");

    let missing = financing_period_rate(
        &financing,
        &fwd,
        None,
        period_start,
        period_end,
        year_fraction,
        Tenor::quarterly(),
        as_of,
        finstack_quant_core::dates::WEEKENDS_ONLY_ID,
        Currency::USD,
    )
    .expect_err("started term period without fixing must fail");
    assert!(missing.to_string().contains("FIXING:USD-TERM-3M"));

    let fixings = ScalarTimeSeries::new(
        "FIXING:USD-TERM-3M",
        vec![(period_start, 0.041)],
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .expect("fixing series");
    let observed = financing_period_rate(
        &financing,
        &fwd,
        Some(&fixings),
        period_start,
        period_end,
        year_fraction,
        Tenor::quarterly(),
        as_of,
        finstack_quant_core::dates::WEEKENDS_ONLY_ID,
        Currency::USD,
    )
    .expect("exact reset fixing");
    assert!((observed - 0.041).abs() < 1e-14);

    let future = financing_period_rate(
        &financing,
        &fwd,
        None,
        period_end,
        period_end.add_months(3).expect("valid date shift"),
        year_fraction,
        Tenor::quarterly(),
        as_of,
        finstack_quant_core::dates::WEEKENDS_ONLY_ID,
        Currency::USD,
    )
    .expect("future term period projects");
    // 7 April to 7 July, 91 ACT/360 days at 5% continuous, quoted simple.
    assert!((future - 0.050_317_307_618_303_16).abs() < 1e-14);
}

#[test]
fn trs_term_rate_period_resetting_on_valuation_date_uses_published_fixing_or_projects() {
    let as_of = date(2025, 1, 6);
    let period_end = date(2025, 4, 7);
    let fwd =
        ForwardCurve::flat("USD-TERM-3M", as_of, 0.05, DayCount::Act360).expect("forward curve");
    let financing = FinancingLegSpec {
        discount_curve_id: CurveId::new("DISC"),
        forward_curve_id: CurveId::new("USD-TERM-3M"),
        index_id: finstack_quant_core::types::IndexId::new("USD-TERM-3M"),
        reset_lag_days: 0,
        spread_bp: Decimal::ZERO,
        day_count: DayCount::Act360,
        compounding: FloatingLegCompounding::Simple,
    };
    let year_fraction = DayCount::Act360
        .year_fraction(as_of, period_end, DayCountContext::default())
        .expect("year fraction");
    let project = |fixings: Option<&ScalarTimeSeries>, published_today| {
        let leg = FinancingLegContext {
            published_today,
            financing: &financing,
            fwd: &fwd,
            fixings,
            coupon_frequency: Tenor::quarterly(),
            as_of,
            calendar_id: finstack_quant_core::dates::WEEKENDS_ONLY_ID,
            accrual_bdc: BusinessDayConvention::ModifiedFollowing,
            currency: Currency::USD,
            collect_fixings: true,
        };
        financing_period_projection(&leg, as_of, period_end, year_fraction).expect("projection")
    };

    let published = ScalarTimeSeries::new(
        "FIXING:USD-TERM-3M",
        vec![(as_of, 0.041)],
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .expect("fixing series");
    let fixed = project(Some(&published), true);
    assert!((fixed.rate - 0.041).abs() < 1e-14);
    assert!(
        fixed.fixings.is_empty(),
        "a published fixing is not an exposure"
    );

    let projected = project(Some(&published), false);
    // 91 ACT/360 days, 5% continuous rate converted to the simple fixing.
    let expected = 0.050_317_307_618_303_16;
    assert!((projected.rate - expected).abs() < 1e-14);
    assert_eq!(projected.fixings.len(), 1);
    assert_eq!(projected.fixings[0].date(), as_of);
}

#[test]
fn trs_registered_term_financing_fixes_its_reset_lag_early_and_projects_from_period_start() {
    // USD-SOFR-3M publishes a two-business-day reset lag: a period starting
    // 2026-07-30 fixes on 2026-07-28, whose spot deposit starts on the period
    // start. Fixing on the period start would project a deposit two business
    // days later.
    let as_of = date(2026, 4, 30);
    let period_start = date(2026, 7, 30);
    let period_end = date(2026, 10, 30);
    let fwd =
        ForwardCurve::flat("USD-SOFR-3M", as_of, 0.043, DayCount::Act360).expect("forward curve");
    let financing = FinancingLegSpec {
        discount_curve_id: CurveId::new("DISC"),
        forward_curve_id: CurveId::new("USD-SOFR-3M"),
        index_id: finstack_quant_core::types::IndexId::new("USD-SOFR-3M"),
        reset_lag_days: 2,
        spread_bp: Decimal::ZERO,
        day_count: DayCount::Act360,
        compounding: FloatingLegCompounding::Simple,
    };
    let year_fraction = DayCount::Act360
        .year_fraction(period_start, period_end, DayCountContext::default())
        .expect("year fraction");
    let leg = FinancingLegContext {
        published_today: false,
        financing: &financing,
        fwd: &fwd,
        fixings: None,
        coupon_frequency: Tenor::quarterly(),
        as_of,
        calendar_id: finstack_quant_core::dates::WEEKENDS_ONLY_ID,
        accrual_bdc: BusinessDayConvention::ModifiedFollowing,
        currency: Currency::USD,
        collect_fixings: true,
    };
    let projected = financing_period_projection(&leg, period_start, period_end, year_fraction)
        .expect("projection");
    assert_eq!(projected.fixings.len(), 1);
    assert_eq!(projected.fixings[0].date(), date(2026, 7, 28));
    // 92 ACT/360 days beginning July 30, 4.3% continuous projection.
    let expected = 0.043_237_128_909_534_71;
    assert!((projected.rate - expected).abs() < 1e-14);
}

#[test]
fn trs_unshifted_overnight_matches_term_and_exceeds_lookback_on_upward_curve() {
    let as_of = date(2024, 12, 31);
    let start = date(2025, 1, 15);
    let end = date(2025, 10, 15);
    let schedule = TrsScheduleSpec::from_params(
        start,
        end,
        ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act365F,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: Some("weekends_only".into()),
            stub: StubKind::None,
            grid: finstack_quant_core::dates::GridMode::Natural,
            payment_lag_days: 0,
            adjust_accrual_dates: false,
        })
        .expect("valid schedule conventions"),
    );

    let disc = DiscountCurve::builder(CurveId::new("DISC"))
        .base_date(as_of)
        .day_count(DayCount::Act360)
        .knots([(0.0, 1.0), (1.0, 0.95)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");

    // Steep upward-sloping overnight forward: 3% -> 6% over the year.
    let fwd = ForwardCurve::from_zero_rates(
        CurveId::new("FWD"),
        as_of,
        &[(0.0, 0.03), (0.25, 0.035), (0.5, 0.045), (1.0, 0.06)],
        finstack_quant_core::math::Compounding::Continuous,
        DayCount::Act360,
        finstack_quant_core::math::interp::InterpStyle::LogLinear,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
    )
    .expect("forward curve");

    let ctx = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(fwd)
        .expect("insert market curve");
    let notional = Money::from((1_000_000_i64, Currency::USD));

    let term = FinancingLegSpec::new(
        "DISC",
        "FWD",
        "FWD",
        0,
        Decimal::ZERO,
        DayCount::Act365F,
        FloatingLegCompounding::Simple,
    );
    let ois = term
        .clone()
        .with_compounding(FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 });

    let ois_lookback = term
        .clone()
        .with_compounding(FloatingLegCompounding::CompoundedInArrears { lookback_days: 5 });

    let pv_term = TrsEngine::pv_financing_leg(&term, &schedule, notional, &ctx, as_of, false)
        .expect("term-rate financing pv");
    let pv_ois = TrsEngine::pv_financing_leg(&ois, &schedule, notional, &ctx, as_of, false)
        .expect("OIS financing pv");
    let pv_lookback =
        TrsEngine::pv_financing_leg(&ois_lookback, &schedule, notional, &ctx, as_of, false)
            .expect("OIS lookback financing pv");

    assert!(
        (pv_ois.amount() - pv_term.amount()).abs() < 1e-6,
        "Unshifted OIS compounding must telescope to term-rate on a shared factor curve: ois={}, term={}",
        pv_ois.amount(),
        pv_term.amount()
    );
    assert!(
        pv_ois.amount() > pv_lookback.amount(),
        "Unshifted OIS compounding must exceed positive-lookback compounding on an upward curve: ois={}, lookback={}",
        pv_ois.amount(),
        pv_lookback.amount()
    );

    // The lookback gap should be material (a fraction of a bp up to a few
    // bp of notional) but not absurd — guards against a degenerate
    // near-zero pass or a units blunder.
    // Original 0.1 to 50 bp bounds in USD on this one million notional.
    assert!((10.0..5_000.0).contains(&(pv_ois.amount() - pv_lookback.amount())));
}

#[test]
fn overnight_compounded_rate_and_coupon_use_adjusted_dates() {
    let start = date(2025, 1, 2);
    let end = date(2025, 4, 2);
    let fwd = ForwardCurve::flat("USD-SOFR-OIS", start, 0.04, DayCount::Act360).expect("forward");
    let financing = FinancingLegSpec {
        discount_curve_id: CurveId::new("USD-OIS"),
        forward_curve_id: CurveId::new("USD-SOFR-OIS"),
        index_id: finstack_quant_core::types::IndexId::new("USD-SOFR-OIS"),
        reset_lag_days: 0,
        spread_bp: Decimal::ZERO,
        day_count: DayCount::Act360,
        compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
    };
    let yf = DayCount::Act360
        .year_fraction(start, end, DayCountContext::default())
        .expect("yf");
    let actual = financing_period_rate(
        &financing,
        &fwd,
        None,
        start,
        end,
        yf,
        Tenor::quarterly(),
        start,
        "usny",
        Currency::USD,
    )
    .expect("trs overnight");
    // Offline ACT/360 rate and USD amount for 90 days of continuous
    // 4% overnight growth. The unadjusted 0.50 schedule fraction supplied
    // below must have no effect on the cash amount.
    assert!((actual - 0.040_200_668_336_672_234).abs() < 1e-12);
    let leg = FinancingLegContext {
        published_today: false,
        financing: &financing,
        fwd: &fwd,
        fixings: None,
        coupon_frequency: Tenor::quarterly(),
        as_of: start,
        calendar_id: "usny",
        accrual_bdc: BusinessDayConvention::ModifiedFollowing,
        currency: Currency::USD,
        collect_fixings: false,
    };
    let projected =
        financing_period_projection(&leg, start, end, 0.50).expect("trs overnight projection");
    let amount = projected.unsigned_coupon(1_000_000.0, 0.0);
    assert!((amount - 10_050.167_084_168_059).abs() < 1e-6);
}

/// Independent regression test for Record 06:
/// - Overnight spread accrues on contractual A_i (3/360), NOT observation
///   fraction (2/360). On $1M notional with shift quotes 0.03 and 0.04 over
///   two 1/360 weights, native growth is 21001/108000000; contractual spread
///   accrual 3/360 at 20bp gives $211.12037037 (vs buggy $205.56481481).
/// - Exact zero annuity is valid (returns Ok(0.0)) and requires no forward curve.
/// - Tiny positive annuity (1e-14) with numerator 2e-16 yields exact 200 bp.
#[test]
fn overnight_spread_accrues_on_contractual_fraction_and_par_spread_removes_epsilon_floor() {
    let as_of = date(2025, 1, 1);
    let start = date(2019, 7, 2);
    let end = date(2019, 7, 5);
    let schedule = TrsScheduleSpec::from_params(
        start,
        end,
        ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::Unadjusted,
            calendar_id: Some("usny".into()),
            stub: StubKind::ShortBack,
            grid: finstack_quant_core::dates::GridMode::Natural,
            payment_lag_days: 0,
            adjust_accrual_dates: false,
        })
        .expect("schedule"),
    );
    let fixings = ScalarTimeSeries::new(
        "FIXING:USD-SOFR",
        vec![(date(2019, 6, 25), 0.03), (date(2019, 6, 26), 0.04)],
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .expect("fixings");
    let fwd =
        ForwardCurve::flat("USD-SOFR", date(2019, 6, 1), 0.03, DayCount::Act360).expect("forward");
    let financing = FinancingLegSpec {
        discount_curve_id: CurveId::new("DISC"),
        forward_curve_id: CurveId::new("USD-SOFR"),
        index_id: finstack_quant_core::types::IndexId::new("USD-SOFR"),
        reset_lag_days: 0,
        spread_bp: Decimal::from(20),
        day_count: DayCount::Act360,
        compounding: FloatingLegCompounding::CompoundedWithObservationShift { shift_days: 5 },
    };
    // Contractual A_i = 3/360, observation weights = 1/360 + 1/360 = 2/360.
    let contractual_yf = 3.0 / 360.0;
    let leg = FinancingLegContext {
        published_today: false,
        financing: &financing,
        fwd: &fwd,
        fixings: Some(&fixings),
        coupon_frequency: Tenor::quarterly(),
        as_of: date(2019, 7, 8),
        calendar_id: "usny",
        accrual_bdc: BusinessDayConvention::Unadjusted,
        currency: Currency::USD,
        collect_fixings: false,
    };
    let projected = financing_period_projection(&leg, start, end, contractual_yf)
        .expect("shifted overnight projection");
    assert_eq!(projected.year_fraction, contractual_yf);
    // Shifted growth annualized over 2/360 applied to 3/360:
    // ((1 + 0.03/360)*(1 + 0.04/360) - 1) * (3/2) * 1e6 + 1e6 * 0.002 * 3/360
    let cash_with_spread = projected.unsigned_coupon(1_000_000.0, 0.002);
    // Independent offline decimal reference (Record 06):
    // ((1 + 0.03/360)*(1 + 0.04/360) - 1) * (3/2) * 1e6 + 1e6 * 0.002 * (3/360)
    // = 291.68055555555556 + 16.66666666666667 = 308.34722222222222.
    let expected_native_spread_cash = 308.347_222_222_222_23;
    assert!(
        (cash_with_spread - expected_native_spread_cash).abs() < 1e-8,
        "got {cash_with_spread}, expected {expected_native_spread_cash}"
    );
    // Explicitly distinguish from the old observation-fraction bug (2/360 spread = 302.79166667):
    let buggy_2_360 = 302.791_666_666_666_7;
    assert!(
        (cash_with_spread - buggy_2_360).abs() > 5.0,
        "spread must accrue on contractual 3/360, not observation 2/360"
    );

    // financing_annuity requires NO forward curve and permits exact zero annuity.
    let disc_only = DiscountCurve::flat("DISC", as_of, 0.0, DayCount::Act365F).expect("disc");
    let disc_market = MarketContext::new().insert(disc_only).expect("insert disc");
    let zero_annuity = TrsEngine::financing_annuity(
        &financing,
        &schedule,
        Money::from((1_000_000_i64, Currency::USD)),
        &disc_market,
        as_of,
        false,
    )
    .expect("expired schedule yields Ok(0.0) without forward curve");
    assert_eq!(zero_annuity, 0.0);

    let future_schedule = TrsScheduleSpec::from_params(
        as_of.next_day().expect("next"),
        date(2025, 4, 2),
        ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: Some("usny".into()),
            stub: StubKind::ShortBack,
            grid: finstack_quant_core::dates::GridMode::Natural,
            payment_lag_days: 0,
            adjust_accrual_dates: false,
        })
        .expect("schedule"),
    );
    let pos_annuity = TrsEngine::financing_annuity(
        &financing,
        &future_schedule,
        Money::from((1_000_000_i64, Currency::USD)),
        &disc_market,
        as_of,
        false,
    )
    .expect("annuity without forward curve");
    assert!(pos_annuity > 0.0);

    // Tiny positive annuity (1e-14) is accepted (ANNUITY_EPSILON 1e-12 removed).
    let tiny_disc = DiscountCurve::flat("DISC", as_of, 0.0, DayCount::Act365F).expect("disc");
    let tiny_fwd = ForwardCurve::flat("USD-SOFR", as_of, 0.0, DayCount::Act360).expect("fwd");
    let tiny_market = MarketContext::new()
        .insert(tiny_disc)
        .expect("d")
        .insert(tiny_fwd)
        .expect("f");
    let zero_ann_err = TrsEngine::par_spread_bp(super::ParSpreadParams {
        total_return_pv: Money::from((0_i64, Currency::USD)),
        financing: &financing,
        schedule: &future_schedule,
        notional: Money::from((1_000_000_i64, Currency::USD)),
        market: &tiny_market,
        as_of,
        annuity: 0.0,
        include_today: false,
    });
    assert!(
        zero_ann_err.is_err(),
        "exact zero annuity has no par spread"
    );

    let tiny_par = TrsEngine::par_spread_bp_checked(
        Money::new(2.0e-16, Currency::USD).expect("m"),
        Ok(0.0),
        Money::from((1_i64, Currency::USD)),
        1.0e-14,
        1.0e-18,
    )
    .expect("tiny positive annuity 1e-14 succeeds");
    assert!((tiny_par - 200.0).abs() < 1e-10, "got {tiny_par}");
}

#[test]
fn par_spread_bp_rejects_currency_mismatch() {
    let as_of = date(2025, 1, 2);
    let end = date(2025, 4, 2);
    let schedule = TrsScheduleSpec::from_params(
        as_of,
        end,
        ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: Some("usny".into()),
            stub: StubKind::None,
            grid: finstack_quant_core::dates::GridMode::Natural,
            payment_lag_days: 0,
            adjust_accrual_dates: false,
        })
        .expect("valid schedule conventions"),
    );
    let financing = FinancingLegSpec {
        discount_curve_id: CurveId::new("USD-OIS"),
        forward_curve_id: CurveId::new("USD-SOFR-3M"),
        index_id: finstack_quant_core::types::IndexId::new("USD-SOFR-3M"),
        reset_lag_days: 2,
        spread_bp: Decimal::ZERO,
        day_count: DayCount::Act360,
        compounding: FloatingLegCompounding::Simple,
    };
    let err = TrsEngine::par_spread_bp(super::ParSpreadParams {
        total_return_pv: Money::from((10_000_i64, Currency::EUR)),
        financing: &financing,
        schedule: &schedule,
        notional: Money::from((1_000_000_i64, Currency::USD)),
        market: &MarketContext::new(),
        as_of,
        annuity: 250_000.0,
        include_today: false,
    })
    .expect_err("EUR total return PV vs USD notional must reject");
    assert!(matches!(
        err,
        finstack_quant_core::Error::CurrencyMismatch {
            expected: Currency::USD,
            actual: Currency::EUR,
        }
    ));
}

#[test]
fn trs_include_today_includes_same_day_payment_at_unit_df() {
    let start = date(2025, 1, 2);
    let end = date(2025, 4, 2);
    let as_of = end;
    let schedule = TrsScheduleSpec::from_params(
        start,
        end,
        ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::Unadjusted,
            calendar_id: Some("weekends_only".into()),
            stub: StubKind::None,
            grid: finstack_quant_core::dates::GridMode::Natural,
            payment_lag_days: 0,
            adjust_accrual_dates: false,
        })
        .expect("valid schedule conventions"),
    );
    // Curve anchored on `as_of` with steep discount factors: same-day payment MUST use DF = 1.0.
    let disc = DiscountCurve::builder(CurveId::new("DISC"))
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (1.0, 0.5)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");
    let ctx = MarketContext::new().insert(disc).expect("insert curve");
    let model = FlatReturnModel { rate: 0.05 };
    let notional = Money::from((1_000_000_i64, Currency::USD));

    let excluded = TrsEngine::pv_total_return_leg_with_model(
        TotalReturnLegParams {
            schedule: &schedule,
            notional,
            discount_curve_id: "DISC",
            include_today: false,
        },
        &ctx,
        as_of,
        &model,
    )
    .expect("excluded pv");
    assert_eq!(excluded.amount(), 0.0);

    let included = TrsEngine::pv_total_return_leg_with_model(
        TotalReturnLegParams {
            schedule: &schedule,
            notional,
            discount_curve_id: "DISC",
            include_today: true,
        },
        &ctx,
        as_of,
        &model,
    )
    .expect("included pv");
    assert!(
        (included.amount() - 50_000.0).abs() < 1e-8,
        "expected exact 50,000 at unit DF, got {}",
        included.amount()
    );
}

#[test]
fn trs_financing_uses_explicit_index_id_and_reset_lag_days() {
    let start = date(2025, 1, 2);
    let end = date(2025, 4, 2);
    let as_of = date(2025, 2, 1);
    let schedule = TrsScheduleSpec::from_params(
        start,
        end,
        ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::Unadjusted,
            calendar_id: Some("weekends_only".into()),
            stub: StubKind::None,
            grid: finstack_quant_core::dates::GridMode::Natural,
            payment_lag_days: 0,
            adjust_accrual_dates: false,
        })
        .expect("valid schedule conventions"),
    );
    let disc = DiscountCurve::flat("USD-OIS", as_of, 0.04, DayCount::Act365F).expect("disc");
    let fwd = ForwardCurve::flat("USD-SOFR-3M", as_of, 0.04, DayCount::Act360).expect("fwd");
    // Seasoned fixing stored under explicit `index_id` ("CUSTOM-IDX"), NOT `forward_curve_id`.
    let fixing = ScalarTimeSeries::new(
        "FIXING:CUSTOM-IDX",
        vec![(start, 0.08)],
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .expect("series");
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert disc")
        .insert(fwd)
        .expect("insert fwd")
        .insert_series(fixing);
    let financing = FinancingLegSpec {
        discount_curve_id: CurveId::new("USD-OIS"),
        forward_curve_id: CurveId::new("USD-SOFR-3M"),
        index_id: finstack_quant_core::types::IndexId::new("CUSTOM-IDX"),
        reset_lag_days: 0,
        spread_bp: Decimal::ZERO,
        day_count: DayCount::Act360,
        compounding: FloatingLegCompounding::Simple,
    };
    let fin_pv = TrsEngine::pv_financing_leg(
        &financing,
        &schedule,
        Money::from((1_000_000_i64, Currency::USD)),
        &market,
        as_of,
        false,
    )
    .expect("financing pv using explicit index_id");
    // Independently computed offline: 1_000_000 * 0.08 * (90/360) * exp(-0.04 * 60 / 365)
    let expected = 19_868.924_555_906_78;
    assert!(
        (fin_pv.amount() - expected).abs() < 1e-6,
        "expected {expected} from explicit index_id fixing 0.08, got {}",
        fin_pv.amount()
    );
}

#[test]
fn compounded_overnight_trs_uses_explicit_index_id_for_calendar_and_projected_fixings() {
    let as_of = date(2025, 1, 2);
    let start = date(2025, 1, 6);
    let end = date(2025, 1, 13);
    // Unspecified calendar forces overnight calendar resolution through index_id ("USD-SOFR"),
    // NOT forward_curve_id ("CUSTOM-OIS-CURVE", which has no registered calendar).
    let schedule = TrsScheduleSpec::from_params(
        start,
        end,
        ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
            frequency: Tenor::weekly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::Unadjusted,
            calendar_id: Some("usny".into()),
            stub: StubKind::None,
            grid: finstack_quant_core::dates::GridMode::Natural,
            payment_lag_days: 0,
            adjust_accrual_dates: false,
        })
        .expect("valid schedule conventions"),
    );
    let disc = DiscountCurve::flat("USD-OIS", as_of, 0.04, DayCount::Act365F).expect("disc");
    let fwd = ForwardCurve::flat("CUSTOM-OIS-CURVE", as_of, 0.04, DayCount::Act360).expect("fwd");
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert disc")
        .insert(fwd)
        .expect("insert fwd");
    let financing = FinancingLegSpec {
        discount_curve_id: CurveId::new("USD-OIS"),
        forward_curve_id: CurveId::new("CUSTOM-OIS-CURVE"),
        index_id: finstack_quant_core::types::IndexId::new("USD-SOFR"),
        reset_lag_days: 0,
        spread_bp: Decimal::ZERO,
        day_count: DayCount::Act360,
        compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
    };
    let (_flows, projected) = TrsEngine::cashflows_financing_leg_with_fixings(
        &financing,
        &schedule,
        Money::from((1_000_000_i64, Currency::USD)),
        &market,
        as_of,
        false,
    )
    .expect("compounded overnight TRS should resolve USD-SOFR calendar via index_id");
    assert!(
        !projected.is_empty(),
        "expected projected overnight fixings for future weekly period"
    );
    for fixing in &projected {
        assert_eq!(fixing.index_id(), "USD-SOFR");
        assert_eq!(fixing.source(), "CUSTOM-OIS-CURVE");
    }
}
