use super::*;
use finstack_quant_cashflows::builder::FloatingLegCompounding;
use finstack_quant_core::dates::{Date, DayCount, DayCountContext, HolidayCalendar, Tenor};
use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use time::macros::date;

// Dated projection factors prepared offline with decimal arithmetic.
// Columns are the 2025 USNY ordinal date, 4% simple ACT/360 deposits based on
// Jan 2, and rising simple rates (3% plus 3% per ACT/360 year since Dec 2).
// Only Jan 2 onward is used for fixings. Separating inputs from coupon
// references lets the projector own all calendar and compounding logic.
const OVERNIGHT_FACTORS: &[(u16, f64, f64)] = &[
    (2, 1.0, 0.997_316_099_334_542_7),
    (3, 0.999_888_901_233_196_3, 0.997_225_841_162_344_8),
    (6, 0.999_555_715_994_531_4, 0.996_954_448_007_054),
    (7, 0.999_444_666_587_132_9, 0.996_863_299_626_648_3),
    (8, 0.999_333_629_517_186_5, 0.996_771_928_866_502_2),
    (9, 0.999_222_604_783_321_7, 0.996_680_335_789_347_6),
    (10, 0.999_111_592_384_167_9, 0.996_588_520_458_064_6),
    (13, 0.998_778_666_162_113_9, 0.996_312_458_880_916_4),
    (14, 0.998_667_703_083_993_4, 0.996_219_755_098_150_3),
    (15, 0.998_556_752_333_734_2, 0.996_126_829_377_724_6),
    (16, 0.998_445_813_909_966_3, 0.996_033_681_783_409_6),
    (17, 0.998_334_887_811_320_6, 0.995_940_312_379_124_1),
    (21, 0.997_891_380_531_084_6, 0.995_566_053_288_721),
    (22, 0.997_780_516_029_303_6, 0.995_471_575_662_327_1),
    (23, 0.997_669_663_844_432, 0.995_376_876_612_260_6),
    (24, 0.997_558_823_975_101_4, 0.995_281_956_203_474_5),
    (27, 0.997_226_415_170_044_7, 0.994_996_585_654_949_9),
    (28, 0.997_115_624_545_095_3, 0.994_900_780_394_615_6),
    (29, 0.997_004_846_228_847_7, 0.994_804_754_102_379_3),
    (30, 0.996_894_080_219_934_3, 0.994_708_506_844_078_2),
    (31, 0.996_783_326_516_988, 0.994_612_038_685_696_4),
    (34, 0.996_451_176_124_946_4, 0.994_322_028_094_168_9),
    (35, 0.996_340_471_628_098_8, 0.994_224_676_927_886_4),
    (36, 0.996_229_779_430_384_3, 0.994_127_105_193_487_8),
    (37, 0.996_119_099_530_436_4, 0.994_029_312_957_838),
    (38, 0.996_008_431_926_889, 0.993_931_300_287_948_5),
    (41, 0.995_676_539_746_973_3, 0.993_636_659_417_413),
    (42, 0.995_565_921_311_272_1, 0.993_537_765_612_039_5),
    (43, 0.995_455_315_165_142_6, 0.993_438_651_709_519_4),
    (44, 0.995_344_721_307_219_6, 0.993_339_317_777_741_6),
    (45, 0.995_234_139_736_137_8, 0.993_239_763_884_741_1),
    (49, 0.994_792_009_953_936_1, 0.992_840_788_975_097_4),
    (50, 0.994_681_489_788_404_1, 0.992_740_136_155_737_2),
    (51, 0.994_570_981_901_526, 0.992_639_263_786_107_1),
    (52, 0.994_460_486_291_938_1, 0.992_538_171_935_261_8),
    (55, 0.994_129_109_921_964_1, 0.992_234_300_180_831_5),
    (56, 0.994_018_663_403_808_2, 0.992_132_331_024_587_3),
    (57, 0.993_908_229_156_124_1, 0.992_030_142_734_421_4),
    (58, 0.993_797_807_177_548_8, 0.991_927_735_380_259_4),
    (59, 0.993_687_397_466_719_2, 0.991_825_109_032_172),
    (62, 0.993_356_278_707_150_2, 0.991_516_637_189_490_9),
    (63, 0.993_245_918_049_589_1, 0.991_413_135_494_095_5),
    (64, 0.993_135_569_652_961, 0.991_309_415_157_139_3),
    (65, 0.993_025_233_515_903_7, 0.991_205_476_249_560_3),
    (66, 0.992_914_909_637_055_1, 0.991_101_318_842_441_2),
    (69, 0.992_584_048_287_625_9, 0.990_788_257_275_038_4),
    (70, 0.992_473_773_423_912_1, 0.990_683_226_507_043),
    (71, 0.992_363_510_811_599_7, 0.990_577_977_596_923_2),
    (72, 0.992_253_260_449_327_6, 0.990_472_510_616_626_1),
    (73, 0.992_143_022_335_734_7, 0.990_366_825_638_242_1),
    (76, 0.991_812_418_196_335_9, 0.990_049_184_858_100_1),
    (77, 0.991_702_229_059_773_8, 0.989_942_628_533_501),
    (78, 0.991_592_052_165_088_7, 0.989_835_854_573_262_3),
    (79, 0.991_481_887_510_920_8, 0.989_728_863_050_335_4),
    (80, 0.991_371_735_095_910_1, 0.989_621_654_037_814_5),
    (83, 0.991_041_387_966_588, 0.989_299_444_704_782_3),
    (84, 0.990_931_284_490_533_5, 0.989_191_366_388_825),
    (85, 0.990_821_193_246_839_4, 0.989_083_070_950_732_4),
    (86, 0.990_711_114_234_146_7, 0.988_974_558_464_456_5),
    (87, 0.990_601_047_451_096_6, 0.988_865_829_004_091_5),
    (90, 0.990_270_957_132_052_6, 0.988_539_061_925_288_4),
    (91, 0.990_160_939_249_913_7, 0.988_429_465_232_268_4),
    (92, 0.990_050_933_590_625_9, 0.988_319_651_937_608_6),
];

fn fixing_date(ordinal: u16) -> Date {
    Date::from_ordinal_date(2025, ordinal).expect("USNY business date")
}

#[test]
fn overnight_projection_preserves_index_rates_across_curve_clocks() {
    let start = date!(2025 - 01 - 02);
    let end = date!(2025 - 04 - 02);
    let calendar = finstack_quant_core::dates::calendar_by_id_strict("usny").expect("USD calendar");
    let compounding = FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 };
    let points: Vec<_> = OVERNIGHT_FACTORS
        .iter()
        .map(|&(day, factor, _)| (fixing_date(day), factor))
        .collect();
    for curve_day_count in [DayCount::Act360, DayCount::Act365F] {
        let forward = ForwardCurve::from_dates(
            "USD-SOFR",
            start,
            &points,
            curve_day_count,
            finstack_quant_core::math::interp::InterpStyle::LogLinear,
            finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
            None,
        )
        .expect("forward curve");
        let projection = project_overnight_coupon(OvernightCouponProjectionInput {
            published_today: false,
            curve: OvernightProjectionCurve::Forward(&forward),
            fixings: None,
            fixing_id: "USD-SOFR",
            as_of: start,
            accrual_start: start,
            accrual_end: end,
            end_is_termination_date: None,
            day_count: DayCount::Act360,
            coupon_frequency: None,
            coupon_period: (start, end),
            compounding: &compounding,
            fixing_calendar: calendar,
            compounded_spread: 0.0,
            need_observation_exposures: true,
        })
        .expect("overnight projection");
        assert_eq!(projection.observation_exposures.len(), 62);
        for observation in &projection.observation_exposures {
            assert!((observation.projected_rate - 0.04).abs() < 1e-13);
        }
        // Offline product of 62 accrual factors and its first derivative
        // per unit parallel rate. The clocks must give identical economics.
        assert!((projection.parallel_forward_sensitivity - 1.009_824_655_333_972_3).abs() < 1e-8);
        assert!((projection.compound_factor - 1.010_049_045_025_685_4).abs() < 1e-13);
    }
}

#[test]
fn overnight_coupon_amount_uses_compound_factor_and_projection_yf() {
    let projection = OvernightCouponProjection {
        rate: 0.04,
        accrual_year_fraction: 0.25,
        observation_year_fraction: 0.25,
        compound_factor: 1.01,
        parallel_forward_sensitivity: 0.0,
        parallel_forward_second_sensitivity: 0.0,
        fixing_date: date!(2025 - 04 - 02),
        observation_exposures: Vec::new(),
    };
    let notional = 1_000_000.0;
    let amount = projection.coupon_amount(notional, 0.001);
    // USD 10,250 for a 1% return plus 10 bp over a quarter. The
    // binary64 input 1.01 is slightly above the exact decimal factor.
    let expected = 10_250.000_000_000_01;
    assert!(
        (amount - expected).abs() < 1e-12,
        "overnight coupon amount {amount} != N*(CF-1) + N*spread*yf {expected}"
    );
}

#[test]
fn discount_projection_uses_coupon_day_count_and_telescopes() {
    let base_date = date!(2024 - 12 - 02);
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (1.0, 0.95)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");
    let calendar = resolve_overnight_fixing_calendar(Some("usny"), "USD-SOFR", "test coupon")
        .expect("USNY calendar");
    let compounding = FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 };
    let accrual_start = date!(2025 - 01 - 02);
    let accrual_end = date!(2025 - 04 - 02);

    let projection = project_overnight_coupon(OvernightCouponProjectionInput {
        published_today: false,
        curve: OvernightProjectionCurve::Discount(&discount),
        fixings: None,
        fixing_id: "USD-SOFR",
        as_of: base_date,
        accrual_start,
        accrual_end,
        end_is_termination_date: None,
        day_count: DayCount::Act360,
        coupon_frequency: None,
        coupon_period: (accrual_start, accrual_end),
        compounding: &compounding,
        fixing_calendar: calendar,
        compounded_spread: 0.0,
        need_observation_exposures: false,
    })
    .expect("coupon projection");
    // Offline 90-day growth at a 0.95 annual ACT/365F discount
    // factor. The rate is quoted independently on the coupon's ACT/360.
    // The retired discount-identity fast path is gone, so real quote
    // sensitivities and exposures are always populated.
    assert_eq!(projection.accrual_year_fraction, 0.25);
    let expected = 1.012_727_981_564_748;

    assert!(
        (projection.compound_factor - expected).abs() < 1.0e-12,
        "daily discount projection should telescope: {} vs {}",
        projection.compound_factor,
        expected
    );
    let expected_rate = 0.050_911_926_258_992_324;
    assert!(
        (projection.rate - expected_rate).abs() < 1.0e-12,
        "projector must normalize from adjusted dates: {} vs {}",
        projection.rate,
        expected_rate
    );
    assert!(
        projection.observation_exposures.is_empty(),
        "need_observation_exposures=false should not allocate per-block exposure rows"
    );
    assert!(
        projection.parallel_forward_sensitivity > 0.0,
        "discount-identity placeholder zero derivative must be removed"
    );
}

// With no lookback, the daily walk can reuse each calendar decision, even
// across a weekend split between two coupons.
struct SingleVisitCalendar<'a> {
    inner: &'a dyn HolidayCalendar,
    visited: std::sync::Mutex<std::collections::HashSet<Date>>,
}

impl HolidayCalendar for SingleVisitCalendar<'_> {
    fn is_holiday(&self, date: Date) -> finstack_quant_core::Result<bool> {
        self.inner.is_holiday(date)
    }

    fn is_business_day(&self, date: Date) -> finstack_quant_core::Result<bool> {
        let first = self.visited.lock().expect("calendar log").insert(date);
        assert!(first, "repeated fixing-calendar lookup");
        self.inner.is_business_day(date)
    }
}

fn assert_discount_identity_fixing_date(
    base_date: Date,
    discount: &DiscountCurve,
    calendar: &dyn HolidayCalendar,
    accrual_start: Date,
    accrual_end: Date,
    expected_fixing: Date,
) -> f64 {
    let compounding = FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 };
    let input = |need_exposures: bool| OvernightCouponProjectionInput {
        published_today: false,
        curve: OvernightProjectionCurve::Discount(discount),
        fixings: None,
        fixing_id: "USD-SOFR",
        as_of: base_date,
        accrual_start,
        accrual_end,
        end_is_termination_date: None,
        day_count: DayCount::Act360,
        coupon_frequency: None,
        coupon_period: (accrual_start, accrual_end),
        compounding: &compounding,
        fixing_calendar: calendar,
        compounded_spread: 0.0,
        need_observation_exposures: need_exposures,
    };
    projection::EXPOSURE_BUILDS.set(0);
    let identity = project_overnight_coupon(input(false)).expect("coupon projection");
    let daily =
        project_overnight_coupon_daily(input(false), None).expect("daily cashflow projection");
    let mut rows = Vec::new();
    let export = OvernightCouponProjectionInput {
        fixing_calendar: &SingleVisitCalendar {
            inner: calendar,
            visited: Default::default(),
        },
        ..input(false)
    };
    let exported = project_overnight_coupon_daily(export, Some(&mut rows)).expect("export");
    assert_eq!(exported, daily);
    assert_eq!(projection::EXPOSURE_BUILDS.get(), 0);
    let walked = project_overnight_coupon(input(true)).expect("per-observation projection");
    assert_eq!(projection::EXPOSURE_BUILDS.get(), 1);
    assert_eq!(
        rows,
        walked
            .projected_fixings("USD-SOFR", base_date, discount.id().as_str())
            .expect("model rows")
    );
    assert_eq!(daily.observation_exposures.capacity(), 0);
    assert_eq!(daily.compound_factor, walked.compound_factor);
    assert_eq!(daily.rate, walked.rate);
    assert_eq!(daily.fixing_date, walked.fixing_date);
    assert_eq!(
        daily.parallel_forward_sensitivity,
        walked.parallel_forward_sensitivity
    );
    assert_eq!(
        daily.parallel_forward_second_sensitivity,
        walked.parallel_forward_second_sensitivity
    );
    let last_observation = last_overnight_observation(accrual_start, accrual_end, calendar)
        .expect("last overnight observation");

    assert!(
        (identity.compound_factor - walked.compound_factor).abs() < 1.0e-12,
        "identity CF {} vs walked CF {}",
        identity.compound_factor,
        walked.compound_factor
    );
    assert!(
        (identity.rate - walked.rate).abs() < 1.0e-12,
        "identity rate {} vs walked rate {}",
        identity.rate,
        walked.rate
    );
    assert_eq!(
        identity.parallel_forward_sensitivity,
        walked.parallel_forward_sensitivity
    );
    assert_eq!(
        identity.parallel_forward_second_sensitivity,
        walked.parallel_forward_second_sensitivity
    );
    assert_eq!(identity.fixing_date, walked.fixing_date);
    assert_eq!(identity.fixing_date, last_observation);
    assert_eq!(identity.fixing_date, expected_fixing);
    assert!(identity.observation_exposures.is_empty());
    assert!(!walked.observation_exposures.is_empty());
    identity.compound_factor
}

#[test]
fn discount_identity_matches_daily_walk_for_future_coupon() {
    let base_date = date!(2024 - 12 - 02);
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (1.0, 0.95), (2.0, 0.90)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");
    let calendar = resolve_overnight_fixing_calendar(Some("usny"), "USD-SOFR", "test coupon")
        .expect("USNY calendar");

    assert_discount_identity_fixing_date(
        base_date,
        &discount,
        calendar,
        date!(2025 - 01 - 02),
        date!(2026 - 01 - 02),
        date!(2025 - 12 - 31),
    );
    // Hagan–West interval integration on the 0.95 / 0.90 curve
    // with a split January 10–13 overnight fixing, evaluated offline.
    // The final Friday accrues one of its three days to the Saturday cutoff.
    let trailing = assert_discount_identity_fixing_date(
        base_date,
        &discount,
        calendar,
        date!(2025 - 01 - 03),
        date!(2025 - 01 - 11),
        date!(2025 - 01 - 10),
    );
    assert!((trailing - 1.001_110_120_814_331).abs() < 1e-12);
    // A Saturday start accrues the other two days at the same Friday fixing.
    let leading = assert_discount_identity_fixing_date(
        base_date,
        &discount,
        calendar,
        date!(2025 - 01 - 11),
        date!(2025 - 01 - 14),
        date!(2025 - 01 - 13),
    );
    assert!((leading - 1.000_416_212_397_737_6).abs() < 1e-12);
}

#[test]
fn compounded_coupon_reports_parallel_and_daily_risk_with_cutoff() {
    let base_date = date!(2024 - 12 - 02);
    let accrual_start = date!(2025 - 01 - 02);
    let accrual_end = date!(2025 - 04 - 02);
    let calendar = resolve_overnight_fixing_calendar(Some("usny"), "USD-SOFR", "test caplet")
        .expect("USNY calendar");
    let compounding = FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days: 1 };
    let mut points = vec![(base_date, 1.0)];
    points.extend(
        OVERNIGHT_FACTORS
            .iter()
            .map(|&(day, _, factor)| (fixing_date(day), factor)),
    );
    let forward = ForwardCurve::from_dates(
        "USD-SOFR-OIS",
        base_date,
        &points,
        DayCount::Act360,
        finstack_quant_core::math::interp::InterpStyle::LogLinear,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
        None,
    )
    .expect("dated forward curve");
    let base = project_overnight_coupon(OvernightCouponProjectionInput {
        published_today: false,
        curve: OvernightProjectionCurve::Forward(&forward),
        fixings: None,
        fixing_id: "USD-SOFR-OIS",
        as_of: base_date,
        accrual_start,
        accrual_end,
        end_is_termination_date: None,
        day_count: DayCount::Act360,
        coupon_frequency: None,
        coupon_period: (accrual_start, accrual_end),
        compounding: &compounding,
        fixing_calendar: calendar,
        compounded_spread: 0.0,
        need_observation_exposures: true,
    })
    .expect("coupon projection");

    // Decimal differentiation of the 62 simple deposit factors offline,
    // with the March 31 fixing repeated on April 1. The first and second
    // derivatives are per unit annual rate and its square. Check every
    // daily exposure so that offsetting errors cannot cancel in the total.
    assert_eq!(base.fixing_date, date!(2025 - 03 - 31));
    assert!((base.parallel_forward_sensitivity - 1.008_900_040_870_157_6).abs() < 1e-8);
    assert!((base.parallel_forward_second_sensitivity - 0.246_571_222_669_512_4).abs() < 1e-6);
    let expected_exposures = [
        0.011_211_235_694_551_598,
        0.033_627_597_066_367_68,
        0.011_211_225_314_726_889,
        0.011_211_222_719_773_714,
        0.011_211_220_124_821_74,
        0.011_211_217_529_870_969,
        0.033_627_433_644_163_51,
        0.011_211_207_150_079_894,
        0.011_211_204_555_135_13,
        0.011_211_201_960_191_564,
        0.011_211_199_365_249_202,
        0.044_832_148_093_975_295,
        0.011_211_186_390_555_405,
        0.011_211_183_795_620_25,
        0.011_211_181_200_686_295,
        0.033_627_106_804_520_29,
        0.011_211_170_820_962_49,
        0.011_211_168_226_034_542,
        0.011_211_165_631_107_795,
        0.011_211_163_036_182_25,
        0.033_626_943_387_081_18,
        0.011_211_152_656_492_078,
        0.011_211_150_061_572_538,
        0.011_211_147_466_654_2,
        0.011_211_144_871_737_064,
        0.033_626_779_971_230_39,
        0.011_211_134_492_080_528,
        0.011_211_131_897_169_397,
        0.011_211_129_302_259_468,
        0.011_211_126_707_350_739,
        0.044_830_986_245_915_506,
        0.011_211_113_732_825_115,
        0.011_211_111_137_923_594,
        0.011_211_108_543_023_275,
        0.033_626_453_144_293_64,
        0.011_211_098_163_434_007,
        0.011_211_095_568_539_694,
        0.011_211_092_973_646_58,
        0.011_211_090_378_754_67,
        0.033_626_289_733_207_64,
        0.011_211_079_999_199_037,
        0.011_211_077_404_313_131,
        0.011_211_074_809_428_427,
        0.011_211_072_214_544_924,
        0.033_626_126_323_709_85,
        0.011_211_061_835_022_925,
        0.011_211_059_240_145_428,
        0.011_211_056_645_269_132,
        0.011_211_054_050_394_038,
        0.033_625_962_915_800_264,
        0.011_211_043_670_905_672,
        0.011_211_041_076_036_585,
        0.011_211_038_481_168_696,
        0.011_211_035_886_302_01,
        0.033_625_799_509_478_84,
        0.011_211_025_506_847_279,
        0.011_211_022_911_986_598,
        0.011_211_020_317_127_12,
        0.011_211_017_722_268_842,
        0.033_625_636_104_745_57,
        0.011_211_007_342_847_744,
        0.011_211_007_342_847_744,
    ];
    assert_eq!(base.observation_exposures.len(), expected_exposures.len());
    for (exposure, expected) in base.observation_exposures.iter().zip(expected_exposures) {
        assert!((exposure.coupon_forward_derivative - expected).abs() < 1e-8);
    }
}

#[test]
fn historical_observation_has_zero_stochastic_exposure() {
    let accrual_start = date!(2025 - 01 - 02);
    let as_of = date!(2025 - 01 - 03);
    let accrual_end = date!(2025 - 01 - 07);
    let forward =
        ForwardCurve::flat("USD-SOFR-OIS", as_of, 0.04, DayCount::Act360).expect("forward curve");
    let fixings = ScalarTimeSeries::new(
        "FIXING:USD-SOFR-OIS",
        vec![(accrual_start, 0.035)],
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .expect("fixings");
    let calendar = resolve_overnight_fixing_calendar(Some("usny"), "USD-SOFR", "test coupon")
        .expect("USNY calendar");
    let compounding = FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 };
    let input = |published_today| OvernightCouponProjectionInput {
        published_today,
        curve: OvernightProjectionCurve::Forward(&forward),
        fixings: Some(&fixings),
        fixing_id: "USD-SOFR-OIS",
        as_of,
        accrual_start,
        accrual_end,
        end_is_termination_date: None,
        day_count: DayCount::Act360,
        coupon_frequency: None,
        coupon_period: (accrual_start, accrual_end),
        compounding: &compounding,
        fixing_calendar: calendar,
        compounded_spread: 0.0,
        need_observation_exposures: true,
    };
    let project =
        |published_today| project_overnight_coupon(input(published_today)).expect("projection");

    let before = project(false);
    assert!(before.observation_exposures[0].coupon_forward_derivative > 0.0);
    assert_ne!(before.observation_exposures[0].projected_rate, 0.035);
    let projection = project(true);
    assert_eq!(projection.observation_exposures[0].projected_rate, 0.035);
    assert_eq!(
        projection.observation_exposures[0].coupon_forward_derivative,
        0.0
    );
    assert!(
        projection.observation_exposures[1].coupon_forward_derivative > 0.0,
        "same-day unpublished observation should retain stochastic exposure"
    );

    let mut rows = Vec::new();
    let export = OvernightCouponProjectionInput {
        need_observation_exposures: false,
        ..input(true)
    };
    project_overnight_coupon_daily(export, Some(&mut rows)).expect("mixed realized and projected");
    let expected = projection
        .projected_fixings("USD-SOFR-OIS", as_of, forward.id().as_str())
        .expect("model rows");
    assert_eq!(rows, expected);
    // Jan 2 is available, but Jan 3 is missing by the later valuation date.
    // A failed coupon must leave the previously exported rows intact.
    let missing = OvernightCouponProjectionInput {
        as_of: accrual_end,
        need_observation_exposures: false,
        ..input(true)
    };
    let err = project_overnight_coupon_daily(missing, Some(&mut rows)).expect_err("missing Jan 3");
    assert!(err.to_string().contains("2025-01-03"), "{err}");
    assert_eq!(rows, expected);
}

#[test]
fn rejects_non_positive_compounding_factor() {
    let as_of = date!(2025 - 01 - 02);
    let forward = ForwardCurve::builder("BAD-OVERNIGHT")
        .base_date(as_of)
        .day_count(DayCount::Act360)
        .knots([(0.0, 1.0), (1.0 / 360.0, 3.0), (1.0, 3.0)])
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("finite pathological forward curve");
    let calendar = resolve_overnight_fixing_calendar(Some("usny"), "USD-SOFR", "test coupon")
        .expect("USNY calendar");
    let compounding = FloatingLegCompounding::CompoundedInArrears { lookback_days: 1 };

    let result = project_overnight_coupon(OvernightCouponProjectionInput {
        published_today: false,
        curve: OvernightProjectionCurve::Forward(&forward),
        fixings: None,
        fixing_id: "BAD-OVERNIGHT",
        as_of,
        accrual_start: date!(2025 - 01 - 03),
        accrual_end: date!(2025 - 01 - 06),
        end_is_termination_date: None,
        day_count: DayCount::Act360,
        coupon_frequency: None,
        coupon_period: (date!(2025 - 01 - 03), date!(2025 - 01 - 06)),
        compounding: &compounding,
        fixing_calendar: calendar,
        compounded_spread: 0.0,
        need_observation_exposures: false,
    });

    assert!(
        result.is_err(),
        "non-positive daily compounding factor must fail closed"
    );
}

#[test]
fn rejects_non_finite_projected_rate_or_compound_product() {
    let as_of = date!(2025 - 01 - 02);
    let forward = ForwardCurve::builder("OVERFLOW-OVERNIGHT")
        .base_date(as_of)
        .day_count(DayCount::Act360)
        .knots([(0.0, 1.0), (1.0 / 360.0, 1e-250)])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("finite pathological forward curve");
    let calendar = resolve_overnight_fixing_calendar(Some("usny"), "USD-SOFR", "test coupon")
        .expect("USNY calendar");
    let compounding = FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 };

    let result = project_overnight_coupon(OvernightCouponProjectionInput {
        published_today: false,
        curve: OvernightProjectionCurve::Forward(&forward),
        fixings: None,
        fixing_id: "OVERFLOW-OVERNIGHT",
        as_of,
        accrual_start: as_of,
        accrual_end: date!(2025 - 01 - 07),
        end_is_termination_date: None,
        day_count: DayCount::Act360,
        coupon_frequency: None,
        coupon_period: (as_of, date!(2025 - 01 - 07)),
        compounding: &compounding,
        fixing_calendar: calendar,
        compounded_spread: 0.0,
        need_observation_exposures: false,
    });

    assert!(
        result.is_err(),
        "non-finite rate-derived factors or products must fail closed"
    );
}

#[test]
fn discount_projection_rejects_non_positive_or_non_finite_relative_df() {
    let base_date = date!(2025 - 01 - 02);
    let discount = DiscountCurve::builder("UNDERFLOW-DISCOUNT")
        .base_date(base_date)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (1.0, f64::MIN_POSITIVE)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("positive finite input discount factors");

    let end_date = date!(2027 - 01 - 04);
    let yf = DayCount::Act360
        .year_fraction(base_date, end_date, DayCountContext::default())
        .expect("yf");
    let result =
        OvernightProjectionCurve::Discount(&discount).projected_rate(base_date, end_date, yf);

    assert!(
        result.is_err(),
        "underflowed relative discount factors must fail closed"
    );
}

#[test]
fn projector_uses_fixing_calendar_for_business_252_accrual() {
    let as_of = date!(2025 - 01 - 02);
    let forward =
        ForwardCurve::flat("BRL-OVERNIGHT", as_of, 0.10, DayCount::Act360).expect("forward curve");
    let calendar = resolve_overnight_fixing_calendar(Some("usny"), "USD-SOFR", "test coupon")
        .expect("calendar");
    let compounding = FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 };

    let projection = project_overnight_coupon(OvernightCouponProjectionInput {
        published_today: false,
        curve: OvernightProjectionCurve::Forward(&forward),
        fixings: None,
        fixing_id: "BRL-OVERNIGHT",
        as_of,
        accrual_start: as_of,
        accrual_end: date!(2025 - 01 - 10),
        end_is_termination_date: None,
        day_count: DayCount::Bus252,
        coupon_frequency: None,
        coupon_period: (as_of, date!(2025 - 01 - 10)),
        compounding: &compounding,
        fixing_calendar: calendar,
        compounded_spread: 0.0,
        need_observation_exposures: false,
    })
    .expect("business/252 projection");
    // Six USNY business days on a 252-day clock.
    assert_eq!(projection.accrual_year_fraction, 0.023_809_523_809_523_808);
}

#[test]
fn projector_uses_coupon_frequency_for_act_act_isma_accrual() {
    let as_of = date!(2025 - 01 - 02);
    let forward = ForwardCurve::flat("ICMA-OVERNIGHT", as_of, 0.03, DayCount::Act365F)
        .expect("forward curve");
    let calendar = resolve_overnight_fixing_calendar(Some("usny"), "USD-SOFR", "test coupon")
        .expect("calendar");
    let compounding = FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 };

    let projection = project_overnight_coupon(OvernightCouponProjectionInput {
        published_today: false,
        curve: OvernightProjectionCurve::Forward(&forward),
        fixings: None,
        fixing_id: "ICMA-OVERNIGHT",
        as_of,
        accrual_start: as_of,
        accrual_end: date!(2025 - 07 - 02),
        end_is_termination_date: None,
        day_count: DayCount::ActActIsma,
        coupon_frequency: Some(Tenor::semi_annual()),
        coupon_period: (as_of, date!(2025 - 07 - 02)),
        compounding: &compounding,
        fixing_calendar: calendar,
        compounded_spread: 0.0,
        need_observation_exposures: false,
    })
    .expect("Act/Act ISMA projection");

    assert_eq!(projection.accrual_year_fraction, 0.5);
}

/// ARRC SOFR floating-rate note matrix appendix: a July 2 to 5, 2019 coupon with a
/// five-day observation shift reads 2.41% on June 25 and 2.43% on June 26. Its
/// two-day window annualizes the product, and the rate pays on three days.
#[test]
fn an_observation_shift_annualizes_on_its_own_window() {
    let as_of = date!(2019 - 07 - 08);
    let forward = ForwardCurve::flat("USD-SOFR", as_of, 0.024, DayCount::Act360).expect("curve");
    let fixings = ScalarTimeSeries::new(
        "FIXING:USD-SOFR",
        vec![
            (date!(2019 - 06 - 25), 0.0241),
            (date!(2019 - 06 - 26), 0.0243),
        ],
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .expect("fixings");
    let calendar = resolve_overnight_fixing_calendar(Some("usny"), "USD-SOFR", "test coupon")
        .expect("calendar");
    let compounding = FloatingLegCompounding::CompoundedWithObservationShift { shift_days: 5 };
    let (start, end) = (date!(2019 - 07 - 02), date!(2019 - 07 - 05));
    let projection = project_overnight_coupon(OvernightCouponProjectionInput {
        published_today: false,
        curve: OvernightProjectionCurve::Forward(&forward),
        fixings: Some(&fixings),
        fixing_id: "USD-SOFR",
        as_of,
        accrual_start: start,
        accrual_end: end,
        end_is_termination_date: None,
        day_count: DayCount::Act360,
        coupon_frequency: None,
        coupon_period: (start, end),
        compounding: &compounding,
        fixing_calendar: calendar,
        compounded_spread: 0.0,
        need_observation_exposures: false,
    })
    .expect("shifted projection");
    assert_eq!(projection.fixing_date, date!(2019 - 06 - 26));
    assert!((projection.accrual_year_fraction - 0.008_333_333_333_333_333).abs() < 1e-17);
    assert!((projection.observation_year_fraction - 0.005_555_555_555_555_556).abs() < 1e-17);
    assert!((projection.rate - 0.024_200_813_375).abs() < 1e-13);
    // The rate on 3/360 of USD 100 million, then 12 bp of spread on the same days.
    assert!((projection.coupon_amount(100_000_000.0, 0.0) - 20_167.344_479_166_67).abs() < 1e-6);
    assert!((projection.coupon_amount(100_000_000.0, 0.0012) - 21_167.344_479_166_67).abs() < 1e-6);
}

/// Saturday January 11 to Monday the 13th counts back to one date at both ends.
#[test]
fn an_observation_shift_without_a_window_is_an_error() {
    let as_of = date!(2025 - 01 - 02);
    let forward = ForwardCurve::flat("USD-SOFR", as_of, 0.04, DayCount::Act360).expect("curve");
    let calendar = resolve_overnight_fixing_calendar(Some("usny"), "USD-SOFR", "test coupon")
        .expect("calendar");
    let compounding = FloatingLegCompounding::CompoundedWithObservationShift { shift_days: 2 };
    let (start, end) = (date!(2025 - 01 - 11), date!(2025 - 01 - 13));
    let error = project_overnight_coupon(OvernightCouponProjectionInput {
        published_today: false,
        curve: OvernightProjectionCurve::Forward(&forward),
        fixings: None,
        fixing_id: "USD-SOFR",
        as_of,
        accrual_start: start,
        accrual_end: end,
        end_is_termination_date: None,
        day_count: DayCount::Act360,
        coupon_frequency: None,
        coupon_period: (start, end),
        compounding: &compounding,
        fixing_calendar: calendar,
        compounded_spread: 0.0,
        need_observation_exposures: false,
    })
    .expect_err("empty observation window");
    assert!(
        error.to_string().contains("empty observation window"),
        "{error}"
    );
}

/// Independent Record 04 regression tests:
/// - Cutoff rejects `k >= block_count`.
/// - `distinct_quote_exposures` aggregates repeated cutoff-reused quote partials
///   (exact offline benchmark: 1/360 at 1% fixed, 3/360 + 2/360 at 2% projected).
#[test]
fn cutoff_bounds_and_distinct_quote_exposure_aggregation() {
    let as_of = date!(2025 - 01 - 02);
    // 2025-01-02 (Thu), 2025-01-03..06 (Fri-Mon, 3d), 2025-01-06..08 (Mon-Tue, Tue-Wed => 3 blocks? use Thu..Wed: Thu->Fri(1), Fri->Mon(3), Mon->Wed(2) = 4 business days)
    // Use exact Record 04 example weights 1/360 (Thu->Fri), 3/360 (Fri->Mon), 2/360 (Mon->Wed = 2 USNY days).
    let start = date!(2025 - 01 - 02); // Thu
    let end = date!(2025 - 01 - 08); // Wed (Thu->Fri, Fri->Mon, Mon->Tue, Tue->Wed = 4 blocks)
    let calendar =
        resolve_overnight_fixing_calendar(Some("usny"), "USD-SOFR", "test").expect("USNY calendar");
    let fwd = ForwardCurve::flat("USD-SOFR", as_of, 0.02, DayCount::Act360).expect("fwd");
    let fixings = ScalarTimeSeries::new(
        "FIXING:USD-SOFR",
        vec![(start, 0.01)],
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .expect("fixings");

    // cutoff_days = 4 >= block_count = 4 must error.
    let too_large = FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days: 4 };
    let err = project_overnight_coupon(OvernightCouponProjectionInput {
        published_today: true,
        curve: OvernightProjectionCurve::Forward(&fwd),
        fixings: Some(&fixings),
        fixing_id: "USD-SOFR",
        as_of,
        accrual_start: start,
        accrual_end: end,
        end_is_termination_date: None,
        day_count: DayCount::Act360,
        coupon_frequency: None,
        coupon_period: (start, end),
        compounding: &too_large,
        fixing_calendar: calendar,
        compounded_spread: 0.0,
        need_observation_exposures: true,
    })
    .expect_err("cutoff >= block_count must fail");
    assert!(
        err.to_string().contains("0 <= k < block_count"),
        "unexpected error: {err}"
    );

    // cutoff_days = 1 on 4 blocks [Thu(1d), Fri(3d), Mon(1d), Tue(1d)] reuses Mon's quote on Tue:
    // distinct_quote_exposures collapses 4 block rows into 3 distinct-quote rows.
    let cutoff_1 = FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days: 1 };
    let proj = project_overnight_coupon(OvernightCouponProjectionInput {
        published_today: true,
        curve: OvernightProjectionCurve::Forward(&fwd),
        fixings: Some(&fixings),
        fixing_id: "USD-SOFR",
        as_of,
        accrual_start: start,
        accrual_end: end,
        end_is_termination_date: None,
        day_count: DayCount::Act360,
        coupon_frequency: None,
        coupon_period: (start, end),
        compounding: &cutoff_1,
        fixing_calendar: calendar,
        compounded_spread: 0.0,
        need_observation_exposures: true,
    })
    .expect("cutoff 1 projection");
    assert_eq!(proj.observation_exposures.len(), 4);
    let distinct = proj.distinct_quote_exposures();
    assert_eq!(distinct.len(), 3);
    assert_eq!(distinct[2].observation_start, date!(2025 - 01 - 06));
    // Independent offline derivative for the reused 2025-01-06 quote across
    // Mon->Tue (1/360) and Tue->Wed (1/360) on continuous 2% ACT/360 curve.
    // Because USD-SOFR publishes T+1, the as_of=2025-01-02 fixing is unpublished
    // and all 4 blocks (1d, 3d, 1d, 1d) are projected at 2%:
    // (1/360)*2*exp(0.02*5/360)/(6/360) = 0.333_425_938_787_199.
    assert!(distinct[0].projected, "USD-SOFR as_of fixing publishes T+1");
    assert!(
        (distinct[2].coupon_forward_derivative - 0.333_425_938_787_199).abs() < 1e-12,
        "got {}",
        distinct[2].coupon_forward_derivative
    );
    assert!(
        (distinct[2].factor_accrual_year_fraction - 2.0 / 360.0).abs() < 1e-15,
        "aggregated weight must be 2/360"
    );
}

/// Decision #1 (Option B): when no explicit fixing calendar is supplied,
/// `resolve_overnight_fixing_calendar` delegates to `index_fixing_calendar_id`
/// (so `USD-SOFR` resolves `"sofr"`, closing Good Friday 2026-04-03, rather
/// than the retired currency default `"usny"` where Good Friday is open).
#[test]
fn resolve_overnight_fixing_calendar_uses_index_registry_not_currency_default() {
    let good_friday = date!(2026 - 04 - 03);
    let sofr_cal = resolve_overnight_fixing_calendar(None, "USD-SOFR", "test")
        .expect("registered USD-SOFR resolves sofr calendar");
    assert!(
        !sofr_cal.is_business_day(good_friday).expect("is_bday"),
        "Good Friday 2026-04-03 must be closed on the SOFR publication calendar"
    );

    let explicit_usny = resolve_overnight_fixing_calendar(Some("usny"), "USD-SOFR", "test")
        .expect("explicit usny override");
    assert!(
        explicit_usny.is_business_day(good_friday).expect("is_bday"),
        "explicit usny override must keep Good Friday 2026-04-03 open"
    );

    let unregistered = resolve_overnight_fixing_calendar(None, "CUSTOM-UNREGISTERED-RFR", "test")
        .expect("unregistered index falls back to weekends_only");
    assert!(
        unregistered.is_business_day(good_friday).expect("is_bday"),
        "unregistered index fixes on weekdays (weekends_only)"
    );
    assert!(
        !unregistered
            .is_business_day(date!(2026 - 04 - 04))
            .expect("sat"),
        "Saturday is closed on weekends_only"
    );
}

/// New York is open on Good Friday, April 3, 2026, and SOFR is not published. A
/// coupon that ends or starts there keeps that date. Thursday's fixing covers
/// Thursday to Monday: the coupon ending on Friday takes one of those days and
/// the next coupon takes the other three. Rates and growth were worked outside
/// the engine in exact decimals on QuantLib's SOFR calendar.
#[test]
fn coupons_meeting_on_a_fixing_holiday_share_its_fixing_by_days() {
    use FloatingLegCompounding::{
        CompoundedInArrears, CompoundedWithObservationShift, CompoundedWithRateCutoff,
    };
    let fixings = ScalarTimeSeries::new(
        "FIXING:USD-SOFR",
        vec![
            (date!(2026 - 03 - 24), 0.0400),
            (date!(2026 - 03 - 25), 0.0403),
            (date!(2026 - 03 - 26), 0.0406),
            (date!(2026 - 03 - 27), 0.0409),
            (date!(2026 - 03 - 30), 0.0412),
            (date!(2026 - 03 - 31), 0.0415),
            (date!(2026 - 04 - 01), 0.0418),
            (date!(2026 - 04 - 02), 0.0421),
            (date!(2026 - 04 - 06), 0.0424),
            (date!(2026 - 04 - 07), 0.0427),
            (date!(2026 - 04 - 08), 0.0430),
            (date!(2026 - 04 - 09), 0.0433),
        ],
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .expect("fixings");
    let as_of = date!(2026 - 04 - 14);
    let forward = ForwardCurve::flat("USD-SOFR", as_of, 0.04, DayCount::Act360).expect("curve");
    let calendar = finstack_quant_core::dates::calendar_by_id_strict("sofr").expect("calendar");
    let (monday, good_friday, next_friday) = (
        date!(2026 - 03 - 30),
        date!(2026 - 04 - 03),
        date!(2026 - 04 - 10),
    );
    // (start, end, method, rate, growth of one unit, last fixing)
    let cases = [
        (
            monday,
            good_friday,
            CompoundedInArrears { lookback_days: 0 },
            0.041_657_228_411_640_4,
            1.000_462_858_093_462_7,
            date!(2026 - 04 - 02),
        ),
        (
            monday,
            good_friday,
            CompoundedInArrears { lookback_days: 2 },
            0.041_057_021_637_892_06,
            1.000_456_189_129_31,
            date!(2026 - 03 - 31),
        ),
        (
            monday,
            good_friday,
            CompoundedWithObservationShift { shift_days: 2 },
            0.041_009_351_041_684_64,
            1.000_455_659_456_018_7,
            date!(2026 - 03 - 31),
        ),
        (
            monday,
            good_friday,
            CompoundedWithRateCutoff { cutoff_days: 2 },
            0.041_432_150_652_684_52,
            1.000_460_357_229_474_3,
            date!(2026 - 03 - 31),
        ),
        (
            good_friday,
            next_friday,
            CompoundedInArrears { lookback_days: 0 },
            0.042_541_535_345_014_44,
            1.000_827_196_520_597_5,
            date!(2026 - 04 - 09),
        ),
        (
            good_friday,
            next_friday,
            CompoundedInArrears { lookback_days: 2 },
            0.041_941_172_695_307_98,
            1.000_815_522_802_408_8,
            date!(2026 - 04 - 07),
        ),
        (
            good_friday,
            next_friday,
            CompoundedWithObservationShift { shift_days: 2 },
            0.042_196_325_532_217_16,
            1.000_820_484_107_571,
            date!(2026 - 04 - 07),
        ),
        (
            good_friday,
            next_friday,
            CompoundedWithRateCutoff { cutoff_days: 2 },
            0.042_412_873_073_556_3,
            1.000_824_694_754_208,
            date!(2026 - 04 - 07),
        ),
    ];
    for (start, end, compounding, rate, growth, last_fixing) in cases {
        // Both production paths must independently meet the published-day
        // fixture. Their product boundary and quote-risk APIs remain distinct.
        use finstack_quant_cashflows::builder::{
            OvernightIndexConstraintApplication, OvernightObservationSchedule,
            OvernightRateConstraints,
        };
        let blocks = OvernightObservationSchedule::compile(start, end, compounding, calendar)
            .expect("cashflow schedule");
        assert_eq!(
            blocks
                .get_observations()
                .last()
                .expect("observation")
                .observation_date,
            last_fixing
        );
        let mut state = blocks
            .accumulator(
                360.0,
                OvernightRateConstraints::unbounded(OvernightIndexConstraintApplication::Period),
            )
            .expect("cashflow state");
        let replay = blocks
            .advance(&mut state, end, |block| {
                finstack_quant_core::market_data::fixings::require_fixing_value_exact(
                    Some(&fixings),
                    "USD-SOFR",
                    block.observation_date,
                )
            })
            .expect("historical cashflow replay");
        assert!(
            (replay.get_raw_rate().expect("full rate") - rate).abs() < 1e-13,
            "{start} {compounding:?}"
        );

        let projection = project_overnight_coupon(OvernightCouponProjectionInput {
            published_today: false,
            curve: OvernightProjectionCurve::Forward(&forward),
            fixings: Some(&fixings),
            fixing_id: "USD-SOFR",
            as_of,
            accrual_start: start,
            accrual_end: end,
            end_is_termination_date: None,
            day_count: DayCount::Act360,
            coupon_frequency: None,
            coupon_period: (start, end),
            compounding: &compounding,
            fixing_calendar: calendar,
            compounded_spread: 0.0,
            need_observation_exposures: false,
        })
        .expect("realized coupon");
        assert_eq!(
            projection.fixing_date, last_fixing,
            "{start} {compounding:?}"
        );
        assert!(
            (projection.rate - rate).abs() < 1e-13,
            "{start} {compounding:?}: {} vs {rate}",
            projection.rate
        );
        assert!(
            (projection.compound_factor - growth).abs() < 1e-14,
            "{start} {compounding:?}: {} vs {growth}",
            projection.compound_factor
        );
    }
}
