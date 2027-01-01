//! Pricing tests for inflation caps/floors.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DayCount, StubKind, Tenor, TenorUnit,
};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::{
    InflationExpectedRelease, InflationLag, InflationObservation, SeriesInterpolation,
};
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
use finstack_quant_valuations_core::pricer::ModelKey;
use finstack_quant_valuations_rates::cap_floor::RateOptionType;
use finstack_quant_valuations_rates::inflation_cap_floor::InflationCapFloor;
use finstack_quant_valuations_test_support::discount_forward_curves::flat_discount;
use finstack_quant_valuations_test_support::inflation::{flat_inflation_curve, simple_index};
use finstack_quant_valuations_test_support::volatility::{
    flat_vol_surface, flat_vol_surface_with_quote_type,
};
use rust_decimal::Decimal;
use time::{Duration, Month};

#[test]
fn cap_floor_parity_matches_same_forward_swap_across_quote_volatilities() {
    use finstack_quant_core::market_data::surfaces::VolQuoteType;
    use finstack_quant_valuations_rates::inflation_swap::YoYInflationSwap;
    use time::macros::date;

    let as_of = date!(2025 - 01 - 02);
    // Offline Black-76 and Bachelier premiums with linear monthly CPI
    // interpolation (1/31 February weight) and continuous 3% ACT/365F
    // discounting. Each USD triple is (cap, floor, pay-fixed swap), in
    // increasing strike order. Budget 1e-7 USD across the three legs.
    for (start, model, quote_type, sigma, cases) in [
        (
            date!(2025 - 01 - 02),
            ModelKey::Black76,
            VolQuoteType::BlackLognormal,
            0.0,
            [
                (9_652.488_502_976_3, 0.0, 9_652.488_502_976_3),
                (0.0, 51.966_832_508_8, -51.966_832_508_8),
                (0.0, 9_756.422_167_993_9, -9_756.422_167_993_9),
            ],
        ),
        (
            date!(2025 - 01 - 02),
            ModelKey::Black76,
            VolQuoteType::BlackLognormal,
            0.2,
            [
                (9_652.681_222_657_7, 0.192_719_681_5, 9_652.488_502_976_3),
                (1_518.114_991_875_5, 1_570.081_824_384_3, -51.966_832_508_8),
                (35.977_337_312_0, 9_792.399_505_305_9, -9_756.422_167_993_9),
            ],
        ),
        (
            date!(2025 - 01 - 02),
            ModelKey::Black76,
            VolQuoteType::BlackLognormal,
            0.4,
            [
                (9_745.121_625_188_8, 92.633_122_212_5, 9_652.488_502_976_3),
                (3_046.655_051_265_5, 3_098.621_883_774_4, -51.966_832_508_8),
                (
                    751.271_502_057_0,
                    10_507.693_670_050_9,
                    -9_756.422_167_993_9,
                ),
            ],
        ),
        (
            date!(2025 - 01 - 02),
            ModelKey::Normal,
            VolQuoteType::Normal,
            0.0,
            [
                (9_652.488_502_976_3, 0.0, 9_652.488_502_976_3),
                (0.0, 51.966_832_508_8, -51.966_832_508_8),
                (0.0, 9_756.422_167_993_9, -9_756.422_167_993_9),
            ],
        ),
        (
            date!(2025 - 01 - 02),
            ModelKey::Normal,
            VolQuoteType::Normal,
            0.01,
            [
                (10_469.298_304_908_1, 816.809_801_931_9, 9_652.488_502_976_3),
                (3_845.589_633_948_8, 3_897.556_466_457_6, -51.966_832_508_8),
                (
                    800.320_059_724_1,
                    10_556.742_227_718_0,
                    -9_756.422_167_993_9,
                ),
            ],
        ),
        (
            date!(2025 - 01 - 02),
            ModelKey::Normal,
            VolQuoteType::Normal,
            0.02,
            [
                (
                    13_507.562_439_267_4,
                    3_855.073_936_291_1,
                    9_652.488_502_976_3,
                ),
                (7_717.079_421_285_3, 7_769.046_253_794_2, -51.966_832_508_8),
                (
                    3_823.006_477_235_9,
                    13_579.428_645_229_8,
                    -9_756.422_167_993_9,
                ),
            ],
        ),
        (
            date!(2026 - 01 - 02),
            ModelKey::Black76,
            VolQuoteType::BlackLognormal,
            0.0,
            [
                (9_417.645_335_842_5, 0.0, 9_417.645_335_842_5),
                (0.0, 0.0, 0.0),
                (0.0, 9_417.645_335_842_5, -9_417.645_335_842_5),
            ],
        ),
        (
            date!(2026 - 01 - 02),
            ModelKey::Black76,
            VolQuoteType::BlackLognormal,
            0.2,
            [
                (9_426.360_897_975_2, 8.715_562_132_7, 9_417.645_335_842_5),
                (2_118.271_712_989_7, 2_118.271_712_989_7, 0.0),
                (220.542_543_499_9, 9_638.187_879_342_3, -9_417.645_335_842_5),
            ],
        ),
        (
            date!(2026 - 01 - 02),
            ModelKey::Black76,
            VolQuoteType::BlackLognormal,
            0.4,
            [
                (9_808.112_957_348_8, 390.467_621_506_3, 9_417.645_335_842_5),
                (4_194.668_001_116_2, 4_194.668_001_116_2, 0.0),
                (
                    1_771.405_318_890_4,
                    11_189.050_654_732_8,
                    -9_417.645_335_842_5,
                ),
            ],
        ),
        (
            date!(2026 - 01 - 02),
            ModelKey::Normal,
            VolQuoteType::Normal,
            0.0,
            [
                (9_417.645_335_842_5, 0.0, 9_417.645_335_842_5),
                (0.0, 0.0, 0.0),
                (0.0, 9_417.645_335_842_5, -9_417.645_335_842_5),
            ],
        ),
        (
            date!(2026 - 01 - 02),
            ModelKey::Normal,
            VolQuoteType::Normal,
            0.01,
            [
                (
                    11_297.795_619_083_1,
                    1_880.150_283_240_6,
                    9_417.645_335_842_5,
                ),
                (5_313.337_400_029_5, 5_313.337_400_029_4, 0.0),
                (
                    1_880.150_283_240_6,
                    11_297.795_619_083_1,
                    -9_417.645_335_842_5,
                ),
            ],
        ),
        (
            date!(2026 - 01 - 02),
            ModelKey::Normal,
            VolQuoteType::Normal,
            0.02,
            [
                (
                    15_992.831_759_136_4,
                    6_575.186_423_293_9,
                    9_417.645_335_842_5,
                ),
                (10_626.674_800_058_9, 10_626.674_800_058_9, 0.0),
                (
                    6_575.186_423_293_9,
                    15_992.831_759_136_4,
                    -9_417.645_335_842_5,
                ),
            ],
        ),
    ] {
        let end = start.replace_year(start.year() + 1).unwrap();
        let mut cap = InflationCapFloor::example().unwrap();
        cap.start_date = start;
        cap.maturity = end;
        cap.rate_option_type = RateOptionType::Caplet;
        cap.lag = Some(InflationLag::None);
        cap.business_day_convention = BusinessDayConvention::Unadjusted;
        let mut swap = YoYInflationSwap::example().unwrap();
        swap.start_date = start;
        swap.maturity = end;
        swap.lag = Some(InflationLag::None);
        swap.business_day_convention = BusinessDayConvention::Unadjusted;
        let market = MarketContext::new()
            .insert(flat_discount("USD-OIS", as_of, 0.03, DayCount::Act365F))
            .expect("insert market curve")
            .insert(flat_inflation_curve("US-CPI", as_of, 300.0, 0.02).unwrap())
            .expect("insert market curve")
            .insert_inflation_index(simple_index("US-CPI", as_of, 300.0, Currency::USD))
            .insert_surface(flat_vol_surface_with_quote_type(
                "USD-INFL-VOL",
                &[1.0, 2.0],
                &[0.01, 0.02, 0.03],
                sigma,
                quote_type,
                None,
            ));
        for (strike, (cap_ref, floor_ref, swap_ref)) in [0.01, 0.02, 0.03].into_iter().zip(cases) {
            cap.strike = Decimal::try_from(strike).unwrap();
            swap.fixed_rate = cap.strike;
            let mut floor = cap.clone();
            floor.rate_option_type = RateOptionType::Floorlet;
            for (name, actual, expected) in [
                (
                    "cap",
                    cap.npv_raw_with_model(&market, as_of, model).unwrap(),
                    cap_ref,
                ),
                (
                    "floor",
                    floor.npv_raw_with_model(&market, as_of, model).unwrap(),
                    floor_ref,
                ),
                ("swap", swap.npv_raw(&market, as_of).unwrap(), swap_ref),
            ] {
                assert!(
                    (actual - expected).abs() < 3e-8,
                    "{name}, {model:?}, sigma {sigma}, strike {strike}, start {start}: {actual} vs {expected}"
                );
            }
        }
    }
}

#[test]
fn zero_and_day_lag_caplets_do_not_consume_unpublished_denominators() {
    use finstack_quant_core::market_data::scalars::{InflationIndex, SeriesInterpolation};
    use finstack_quant_core::market_data::surfaces::VolQuoteType;
    use finstack_quant_core::market_data::term_structures::InflationCurve;
    use finstack_quant_valuations_rates::inflation_cap_floor::InflationVolatilityExpiry;
    use time::macros::date;

    let as_of = date!(2026 - 01 - 20);
    let last_release = date!(2026 - 03 - 13);
    let market = MarketContext::new()
        .insert(flat_discount("USD-OIS", as_of, 0.0, DayCount::Act365F))
        .expect("insert market curve")
        .insert(
            InflationCurve::builder("US-CPI")
                .series(finstack_quant_valuations_test_support::inflation::usd_cpi_series())
                .base_date(date!(2025 - 12 - 01))
                .day_count(DayCount::Act365F)
                .interp(InterpStyle::LogLinear)
                .extrapolation(ExtrapolationPolicy::Flat)
                .knots([(0.0, 310.0), (2.0, 310.0)])
                .build()
                .unwrap(),
        )
        .expect("insert market curve")
        .insert_inflation_index(
            InflationIndex::new(
                "US-CPI",
                vec![],
                finstack_quant_valuations_test_support::inflation::usd_cpi_series(),
                as_of,
            )
            .unwrap()
            .with_expected_releases(vec![
                InflationExpectedRelease {
                    reference_month: date!(2026 - 01 - 01),
                    expected_release: date!(2026 - 02 - 13),
                    known_on: as_of,
                },
                InflationExpectedRelease {
                    reference_month: date!(2026 - 02 - 01),
                    expected_release: last_release,
                    known_on: as_of,
                },
            ])
            .unwrap(),
        )
        .insert_surface(flat_vol_surface_with_quote_type(
            "USD-INFL-VOL",
            &[0.01, 1.0],
            &[0.0],
            0.01,
            VolQuoteType::Normal,
            None,
        ));
    for (lag, start, end) in [
        (
            InflationLag::None,
            date!(2026 - 01 - 01),
            date!(2026 - 02 - 01),
        ),
        (
            InflationLag::days(10),
            date!(2026 - 01 - 11),
            date!(2026 - 02 - 11),
        ),
    ] {
        let mut cap = InflationCapFloor::example().unwrap();
        cap.start_date = start;
        cap.maturity = end;
        cap.lag = Some(lag);
        cap.interpolation = Some(SeriesInterpolation::Step);
        cap.rate_option_type = RateOptionType::Caplet;
        cap.volatility_expiry = InflationVolatilityExpiry::PublicationDate;
        cap.strike = Decimal::ZERO;
        // ATM Bachelier USD premium at 1% normal volatility. Both
        // anchors project to 310. There are 52 days to publication
        // and 31 ACT/365F days of accrual.
        let expected = 127.889_277_772_474_9;
        let actual = cap
            .npv_raw_with_model(&market, as_of, ModelKey::Normal)
            .unwrap();
        assert!(
            (actual - expected).abs() < 1e-7,
            "{lag:?}: {actual} vs {expected}"
        );
    }
}

#[test]
fn monthly_publication_controls_availability_and_explicit_quote_clock() {
    use finstack_quant_core::market_data::scalars::{InflationIndex, SeriesInterpolation};
    use finstack_quant_core::market_data::surfaces::VolQuoteType;
    use finstack_quant_core::market_data::term_structures::InflationCurve;
    use finstack_quant_valuations_core::instruments::Instrument;
    use finstack_quant_valuations_rates::inflation_cap_floor::InflationVolatilityExpiry;
    use finstack_quant_valuations_rates::inflation_swap::{InflationSwap, YoYInflationSwap};
    use time::macros::date;

    let as_of = date!(2026 - 01 - 20);
    let release = date!(2026 - 02 - 13);
    let january = date!(2026 - 01 - 01);
    let index = InflationIndex::new(
        "US-CPI",
        vec![
            InflationObservation {
                reference_month: date!(2025 - 01 - 01),
                value: 300.0,
                available_on: date!(2025 - 02 - 13),
            },
            InflationObservation {
                reference_month: date!(2025 - 12 - 01),
                value: 305.0,
                available_on: date!(2026 - 01 - 13),
            },
        ],
        finstack_quant_valuations_test_support::inflation::usd_cpi_series(),
        as_of,
    )
    .unwrap()
    .with_expected_releases(vec![InflationExpectedRelease {
        reference_month: january,
        expected_release: release,
        known_on: as_of,
    }])
    .unwrap();
    let market = MarketContext::new()
        .insert(flat_discount("USD-OIS", as_of, 0.0, DayCount::Act365F))
        .expect("insert market curve")
        .insert(
            InflationCurve::builder("US-CPI")
                .series(finstack_quant_valuations_test_support::inflation::usd_cpi_series())
                .base_date(date!(2025 - 12 - 01))
                .day_count(DayCount::Act365F)
                .interp(InterpStyle::LogLinear)
                .extrapolation(ExtrapolationPolicy::Flat)
                .knots([(0.0, 306.0), (2.0, 306.0)])
                .build()
                .unwrap(),
        )
        .expect("insert market curve")
        .insert_inflation_index(index.clone())
        .insert_surface(flat_vol_surface_with_quote_type(
            "USD-INFL-VOL",
            &[0.001, 1.0],
            &[0.02],
            0.01,
            VolQuoteType::Normal,
            None,
        ));
    let mut cap = InflationCapFloor::example().unwrap();
    cap.start_date = date!(2025 - 04 - 01);
    cap.maturity = date!(2026 - 04 - 01);
    cap.strike = Decimal::try_from(0.02).unwrap();
    cap.rate_option_type = RateOptionType::Caplet;
    cap.interpolation = Some(SeriesInterpolation::Step);
    // Existing reference-date quotes cannot be silently reinterpreted after
    // that reference date has passed while the observation is still unknown.
    assert!(
        cap.npv_raw_with_model(&market, as_of, ModelKey::Normal)
            .is_err()
    );
    cap.volatility_expiry = InflationVolatilityExpiry::PublicationDate;
    let pv = cap
        .npv_raw_with_model(&market, as_of, ModelKey::Normal)
        .unwrap();
    // ATM Bachelier USD premium with 24 days to publication at 1% normal volatility.
    let expected = 1_022.984_973_470_631_8;
    assert!((pv - expected).abs() < 1e-7, "{pv} vs {expected}");

    let mut zc = InflationSwap::example().unwrap();
    zc.start_date = cap.start_date;
    zc.maturity = cap.maturity;
    let mut yoy = YoYInflationSwap::example().unwrap();
    yoy.start_date = cap.start_date;
    yoy.maturity = cap.maturity;
    for valuation_date in [as_of, release - Duration::days(1)] {
        assert!(zc.value(&market, valuation_date).is_ok());
        assert!(yoy.value(&market, valuation_date).is_ok());
        assert!(
            cap.npv_raw_with_model(&market, valuation_date, ModelKey::Normal)
                .unwrap()
                > 0.0
        );
    }
    for valuation_date in [release, release + Duration::days(1)] {
        assert!(zc.value(&market, valuation_date).is_ok());
        assert!(yoy.value(&market, valuation_date).is_ok());
        assert!(
            cap.npv_raw_with_model(&market, valuation_date, ModelKey::Normal)
                .is_err()
        );
    }
    let mut observations = index.observations().to_vec();
    observations.push(InflationObservation {
        reference_month: january,
        value: 306.0,
        available_on: release,
    });
    let published = InflationIndex::new(
        "US-CPI",
        observations,
        finstack_quant_valuations_test_support::inflation::usd_cpi_series(),
        release,
    )
    .unwrap()
    .with_expected_releases(index.get_expected_releases().to_vec())
    .unwrap();
    let published_market = market.insert_inflation_index(published);
    for valuation_date in [release, release + Duration::days(1)] {
        assert!(zc.value(&published_market, valuation_date).is_ok());
        assert!(yoy.value(&published_market, valuation_date).is_ok());
        let fixed_pv = cap
            .npv_raw_with_model(&published_market, valuation_date, ModelKey::Normal)
            .unwrap();
        assert!(
            fixed_pv.abs() < 1e-7,
            "known ATM payoff must have no time value"
        );
    }
}

#[test]
fn test_caplet_intrinsic_after_fixing() {
    let as_of = Date::from_calendar_date(2025, Month::April, 15).unwrap();
    let start = as_of - Duration::days(60);
    let end = as_of + Duration::days(30);

    let notional = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");
    let disc = flat_discount("USD-OIS", as_of, 0.02, DayCount::Act365F);
    let infl_curve = flat_inflation_curve("US-CPI-U", as_of, 300.0, 0.02).unwrap();
    let index = simple_index("US-CPI-U", as_of, 300.0, Currency::USD);
    let vol_surface = flat_vol_surface("US-CPI-VOL", &[0.25], &[0.02], 0.20, None);

    let ctx = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(infl_curve)
        .expect("insert market curve")
        .insert_inflation_index(index)
        .insert_surface(vol_surface);

    let caplet = InflationCapFloor::builder()
        .id("INF-CAPLET".into())
        .rate_option_type(RateOptionType::Caplet)
        .notional(notional)
        .strike(Decimal::try_from(0.02).expect("valid decimal"))
        .start_date(start)
        .maturity(end)
        .frequency(Tenor::new(3, TenorUnit::Months).expect("valid tenor fixture"))
        .day_count(DayCount::Act365F)
        .stub(StubKind::None)
        .business_day_convention(BusinessDayConvention::Following)
        .calendar_id_opt(None)
        .inflation_index_id(CurveId::new("US-CPI-U"))
        .inflation_series(finstack_quant_valuations_test_support::inflation::usd_cpi_series())
        .discount_curve_id(CurveId::new("USD-OIS"))
        .vol_surface_id(CurveId::new("US-CPI-VOL"))
        .instrument_pricing_overrides(InstrumentPricingOverrides::default())
        .lag(InflationLag::months(3))
        .interpolation(SeriesInterpolation::Linear)
        .volatility_expiry(
            finstack_quant_valuations_rates::inflation_cap_floor::InflationVolatilityExpiry::ReferenceDate,
        )
        .attributes(Attributes::new())
        .build()
        .unwrap();

    // Offline USD intrinsic value using the monthly CPI history at 0.2%
    // growth, 3-month lag, February/May daily weights, 90 days ACT/365F
    // accrual and 30 days of 2% continuous discounting.
    let expected = 1_053.293_939_256_188_9;

    let pv = caplet
        .npv_with_model(&ctx, as_of, ModelKey::Normal)
        .unwrap();
    assert!(
        (pv.amount() - expected).abs() < 1e-6,
        "{pv:?} vs {expected}"
    );
}

#[test]
fn test_floor_value_with_negative_forward_normal_model() {
    let as_of = Date::from_calendar_date(2025, Month::January, 2).unwrap();
    let start = as_of;
    let end = Date::from_calendar_date(2026, Month::January, 2).unwrap();

    let notional = Money::new(5_000_000.0, Currency::USD).expect("valid money fixture");
    let disc = flat_discount("USD-OIS", as_of, 0.01, DayCount::Act365F);
    let infl_curve = flat_inflation_curve("US-CPI-U", as_of, 300.0, -0.01).unwrap();
    let index = simple_index("US-CPI-U", as_of, 300.0, Currency::USD);
    let vol_surface = flat_vol_surface_with_quote_type(
        "US-CPI-VOL",
        &[1.0],
        &[0.0],
        0.01,
        finstack_quant_core::market_data::surfaces::VolQuoteType::Normal,
        None,
    );

    let ctx = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(infl_curve)
        .expect("insert market curve")
        .insert_inflation_index(index)
        .insert_surface(vol_surface);

    let floorlet = InflationCapFloor::builder()
        .id("INF-FLOOR".into())
        .rate_option_type(RateOptionType::Floorlet)
        .notional(notional)
        .strike(Decimal::try_from(0.0).expect("valid decimal"))
        .start_date(start)
        .maturity(end)
        .frequency(Tenor::new(1, TenorUnit::Years).expect("valid tenor fixture"))
        .day_count(DayCount::Act365F)
        .stub(StubKind::None)
        .business_day_convention(BusinessDayConvention::Following)
        .calendar_id_opt(None)
        .inflation_index_id(CurveId::new("US-CPI-U"))
        .inflation_series(finstack_quant_valuations_test_support::inflation::usd_cpi_series())
        .discount_curve_id(CurveId::new("USD-OIS"))
        .vol_surface_id(CurveId::new("US-CPI-VOL"))
        .instrument_pricing_overrides(InstrumentPricingOverrides::default())
        .lag(InflationLag::None)
        .interpolation(SeriesInterpolation::Linear)
        .volatility_expiry(
            finstack_quant_valuations_rates::inflation_cap_floor::InflationVolatilityExpiry::ReferenceDate,
        )
        .attributes(Attributes::new())
        .build()
        .unwrap();

    let caplet = InflationCapFloor::builder()
        .id("INF-CAP".into())
        .rate_option_type(RateOptionType::Caplet)
        .notional(notional)
        .strike(Decimal::try_from(0.0).expect("valid decimal"))
        .start_date(start)
        .maturity(end)
        .frequency(Tenor::new(1, TenorUnit::Years).expect("valid tenor fixture"))
        .day_count(DayCount::Act365F)
        .stub(StubKind::None)
        .business_day_convention(BusinessDayConvention::Following)
        .calendar_id_opt(None)
        .inflation_index_id(CurveId::new("US-CPI-U"))
        .inflation_series(finstack_quant_valuations_test_support::inflation::usd_cpi_series())
        .discount_curve_id(CurveId::new("USD-OIS"))
        .vol_surface_id(CurveId::new("US-CPI-VOL"))
        .instrument_pricing_overrides(InstrumentPricingOverrides::default())
        .lag(InflationLag::None)
        .interpolation(SeriesInterpolation::Linear)
        .volatility_expiry(
            finstack_quant_valuations_rates::inflation_cap_floor::InflationVolatilityExpiry::ReferenceDate,
        )
        .attributes(Attributes::new())
        .build()
        .unwrap();

    let floor_pv = floorlet
        .npv_with_model(&ctx, as_of, ModelKey::Normal)
        .unwrap();
    let cap_pv = caplet
        .npv_with_model(&ctx, as_of, ModelKey::Normal)
        .unwrap();

    assert!(floor_pv.amount() > cap_pv.amount());
    assert!(floor_pv.amount() > 0.0);
}

#[test]
fn inflation_cap_floor_uses_rate_option_type_key() {
    let json =
        serde_json::to_value(InflationCapFloor::example().expect("example")).expect("serialize");
    assert_eq!(json["rate_option_type"], "cap");

    let mut retired = json;
    let object = retired.as_object_mut().expect("object");
    object.remove("rate_option_type");
    // schema-rejection-test: `option_type` is now `rate_option_type`
    object.insert("option_type".to_string(), serde_json::json!("cap"));
    assert!(serde_json::from_value::<InflationCapFloor>(retired).is_err());
}
