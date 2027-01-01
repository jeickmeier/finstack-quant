//! Integration tests for inflation calibration conventions (canonical).

use finstack_quant_calibration::api::engine;
use finstack_quant_calibration::api::schema::{
    CalibrationEnvelope, CalibrationPlan, CalibrationStep, InflationCurveParams, StepParams,
};
use finstack_quant_calibration::quotes::InflationQuote;
use finstack_quant_calibration::quotes::MarketQuote;
use finstack_quant_calibration::quotes::QuoteId;
use finstack_quant_calibration::{CalibrationConfig, CalibrationMethod};
use finstack_quant_core::FxHashMap;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::{
    InflationIndex, InflationLag, InflationObservation, SeriesInterpolation,
};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::PayReceive;
use finstack_quant_valuations_core::market::conventions::ids::InflationSwapConventionId;
use finstack_quant_valuations_rates::inflation_swap::InflationSwap;
use rust_decimal::Decimal;

use crate::cal_utils;
use time::Month;

use super::tolerances::F64_ABS_TOL_LOOSE;
use finstack_quant_test_utils::assert::approx_eq;

fn create_discount_curve(base_date: Date) -> DiscountCurve {
    DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .day_count(DayCount::Act365F)
        .knots(vec![
            (0.0, 1.0),
            (1.0, 0.96),
            (3.0, 0.88),
            (5.0, 0.82),
            (10.0, 0.68),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve")
}

fn create_us_cpi_fixings() -> InflationIndex {
    let observations = vec![
        (
            Date::from_calendar_date(2024, Month::September, 1).expect("date"),
            300.0,
        ),
        (
            Date::from_calendar_date(2024, Month::October, 1).expect("date"),
            301.0,
        ),
        (
            Date::from_calendar_date(2024, Month::November, 1).expect("date"),
            302.0,
        ),
        (
            Date::from_calendar_date(2024, Month::December, 1).expect("date"),
            303.0,
        ),
    ];

    let cutoff = time::macros::date!(2025 - 01 - 15);
    InflationIndex::new(
        "USD-CPI",
        observations
            .into_iter()
            .map(|(reference_month, value)| InflationObservation {
                reference_month,
                value,
                available_on: cutoff,
            })
            .collect(),
        finstack_quant_core::market_data::scalars::InflationSeries::new(
            "US-CPI-U",
            "fixture=100",
            false,
            Currency::USD,
            "first",
        ),
        cutoff,
    )
    .expect("index")
    .with_expected_releases(
        finstack_quant_valuations_test_support::inflation::simple_index(
            "USD-CPI",
            cutoff,
            100.0,
            Currency::USD,
        )
        .get_expected_releases()
        .to_vec(),
    )
    .expect("explicit releases")
}

fn calibrated_market(index: Option<InflationIndex>, base_cpi: f64) -> (MarketContext, Date, Date) {
    let base_date = Date::from_calendar_date(2025, Month::January, 15).expect("base_date");
    let maturity = Date::from_calendar_date(2030, Month::January, 15).expect("maturity");
    let quotes = vec![MarketQuote::Inflation(InflationQuote::InflationSwap {
        id: QuoteId::new("USA-CPI-U-ZCIS-20300115"),
        maturity,
        rate: 0.02,
        index: "USA-CPI-U".to_string(),
        convention: InflationSwapConventionId::new("USD"),
    })];
    let mut source_market = MarketContext::new()
        .insert(create_discount_curve(base_date))
        .expect("insert market curve");
    let index = index.unwrap_or_else(|| {
        finstack_quant_valuations_test_support::inflation::simple_index(
            "USD-CPI",
            base_date,
            base_cpi,
            Currency::USD,
        )
    });
    source_market = source_market.insert_inflation_index(index);
    let (prior, mut market_data) = cal_utils::split_market_context(&source_market);
    cal_utils::extend_market_data(&mut market_data, &quotes);
    let mut quote_sets: FxHashMap<String, Vec<QuoteId>> = FxHashMap::default();
    quote_sets.insert("infl".to_string(), cal_utils::quote_set_ids(&quotes));

    let plan = CalibrationPlan {
        id: "plan".to_string(),
        description: None,
        quote_sets: quote_sets.into_iter().collect(),
        settings: Default::default(),
        steps: vec![CalibrationStep {
            id: "infl".to_string(),
            quote_set: "infl".to_string(),
            params: StepParams::Inflation(InflationCurveParams {
                curve_id: "USD-CPI".into(),
                currency: Currency::USD,
                base_date,
                discount_curve_id: "USD-OIS".into(),
                index: "USA-CPI-U".to_string(),
                observation_lag: "3M".to_string(),
                base_cpi,
                source_base_date: time::macros::date!(2024 - 01 - 01),
                source_base_cpi: 100.0,
                day_count: DayCount::Act365F,
                calendar_id: None,
                extrapolation: finstack_quant_core::math::interp::ExtrapolationPolicy::Flat,
                notional: 1.0,
                method: Default::default(),
                interpolation: finstack_quant_core::math::interp::InterpStyle::Linear,
            }),
        }],
    };

    let envelope = CalibrationEnvelope {
        schema_url: None,

        schema: finstack_quant_calibration::api::schema::CalibrationSchema::CURRENT,
        plan,
        market_data,
        prior_market: prior,
    };

    let result = engine::calibrate(&envelope).expect("execute");
    let ctx = MarketContext::try_from(result.result.final_market).expect("restore context");
    (ctx, base_date, maturity)
}

#[test]
fn inflation_curve_origin_is_independent_of_contract_lag() {
    let (ctx, _, _) = calibrated_market(None, 100.0);
    let curve = ctx.get_inflation_curve("USD-CPI").expect("inflation curve");
    let reference_date = time::macros::date!(2024 - 01 - 01);
    assert_eq!(curve.base_date(), reference_date);
    assert_eq!(
        curve.cpi_on_date(reference_date).expect("reference CPI"),
        100.0
    );
    // Jan 15 with 3M lag uses Oct/Nov 2029. ACT/365F from Jan 1 2024.
    let expected_t = 5.838356164383562;
    assert_eq!(curve.knots().first().copied(), Some(0.0));
    assert_eq!(curve.knots().len(), 2);
    approx_eq(
        curve.knots()[1],
        expected_t,
        F64_ABS_TOL_LOOSE,
        "lagged pillar time",
    );

    // Zero-coupon redemption 110.40808032 at a 14/31 blend of
    // October and November. Solve for the two linear CPI anchors offline.
    for (date, expected) in [
        (time::macros::date!(2029 - 10 - 01), 110.33915263576158),
        (time::macros::date!(2029 - 11 - 01), 110.4917782222895),
    ] {
        let actual = curve.cpi_on_date(date).expect("CPI");
        assert!(
            (actual - expected).abs() < 1e-7,
            "{date}: {actual} vs {expected}"
        );
    }
}

#[test]
fn inflation_calibration_preserves_explicit_contract_denominator() {
    let base_date = Date::from_calendar_date(2025, Month::January, 15).expect("base_date");
    let maturity = Date::from_calendar_date(2030, Month::January, 15).expect("maturity");

    let quotes = vec![MarketQuote::Inflation(InflationQuote::InflationSwap {
        id: QuoteId::new("USA-CPI-U-ZCIS-20300115"),
        maturity,
        rate: 0.02,
        index: "USA-CPI-U".to_string(),
        convention: InflationSwapConventionId::new("USD"),
    })];
    let source_market = MarketContext::new()
        .insert(create_discount_curve(base_date))
        .expect("insert market curve")
        .insert_inflation_index(create_us_cpi_fixings());
    let (prior, mut market_data) = cal_utils::split_market_context(&source_market);
    cal_utils::extend_market_data(&mut market_data, &quotes);
    let mut quote_sets: FxHashMap<String, Vec<QuoteId>> = FxHashMap::default();
    quote_sets.insert("infl".to_string(), cal_utils::quote_set_ids(&quotes));

    let plan = CalibrationPlan {
        id: "plan".to_string(),
        description: None,
        quote_sets: quote_sets.into_iter().collect(),
        settings: Default::default(),
        steps: vec![CalibrationStep {
            id: "infl".to_string(),
            quote_set: "infl".to_string(),
            params: StepParams::Inflation(InflationCurveParams {
                curve_id: "USD-CPI".into(),
                currency: Currency::USD,
                base_date,
                discount_curve_id: "USD-OIS".into(),
                index: "USA-CPI-U".to_string(),
                observation_lag: "3M".to_string(),
                base_cpi: 100.0,
                source_base_date: time::macros::date!(2024 - 01 - 01),
                source_base_cpi: 105.0,
                day_count: DayCount::Act365F,
                calendar_id: None,
                extrapolation: finstack_quant_core::math::interp::ExtrapolationPolicy::Flat,
                notional: 1.0,
                method: Default::default(),
                interpolation: finstack_quant_core::math::interp::InterpStyle::Linear,
            }),
        }],
    };

    let envelope = CalibrationEnvelope {
        schema_url: None,

        schema: finstack_quant_calibration::api::schema::CalibrationSchema::CURRENT,
        plan,
        market_data,
        prior_market: prior,
    };

    let result = engine::calibrate(&envelope)
        .expect("explicit denominator is not replaced by a source observation");
    let market = MarketContext::try_from(result.result.final_market).expect("market");
    assert_eq!(
        market.get_inflation_curve("USD-CPI").unwrap().base_cpi(),
        105.0
    );
}

#[test]
fn b17_inflation_calibration_matches_observed_and_explicit_base_cpi() {
    use time::macros::date;
    let index = InflationIndex::new(
        "USD-CPI",
        vec![
            InflationObservation {
                reference_month: date!(2024 - 10 - 01),
                value: 300.0,
                available_on: date!(2024 - 11 - 13),
            },
            InflationObservation {
                reference_month: date!(2024 - 11 - 01),
                value: 303.0,
                available_on: date!(2024 - 12 - 13),
            },
        ],
        finstack_quant_core::market_data::scalars::InflationSeries::new(
            "US-CPI-U",
            "fixture=100",
            false,
            Currency::USD,
            "first",
        ),
        date!(2025 - 01 - 15),
    )
    .expect("monthly CPI")
    .with_expected_releases(
        finstack_quant_valuations_test_support::inflation::simple_index(
            "USD-CPI",
            date!(2025 - 01 - 15),
            100.0,
            Currency::USD,
        )
        .get_expected_releases()
        .to_vec(),
    )
    .unwrap();
    let reference_cpi = 301.35483870967744;
    let (explicit, _, _) = calibrated_market(None, reference_cpi);
    let (observed, _, _) = calibrated_market(Some(index), reference_cpi);
    let left = explicit
        .get_inflation_curve("USD-CPI")
        .expect("explicit curve");
    let right = observed
        .get_inflation_curve("USD-CPI")
        .expect("observed curve");
    assert_eq!(left.base_date(), date!(2024 - 01 - 01));
    assert_eq!(left.base_date(), right.base_date());
    assert_eq!(left.knots(), right.knots());
    // Source origin stays at 100. The contractual base blends 300 and
    // 303 with weight 14/31. Apply five years of 2% to that denominator.
    for (t, expected) in [
        (0.0, 100.0),
        (0.1, 104.01810944727234),
        (1.0, 140.18109447272343),
        (3.0, 220.54328341817023),
        (5.0, 300.90547236361704),
    ] {
        for curve in [&left, &right] {
            let actual = curve.cpi(t).unwrap();
            assert!(
                (actual - expected).abs() < 1e-9,
                "{t}: {actual} vs {expected}"
            );
        }
    }
}

fn lag_calibration_params(lag: &str, method: CalibrationMethod) -> InflationCurveParams {
    InflationCurveParams {
        curve_id: "UK-RPI".into(),
        currency: Currency::GBP,
        base_date: time::macros::date!(2025 - 01 - 15),
        discount_curve_id: "GBP-SONIA".into(),
        index: "UK-RPI".to_string(),
        observation_lag: lag.to_string(),
        base_cpi: 100.0,
        source_base_date: time::macros::date!(2024 - 01 - 01),
        source_base_cpi: 100.0,
        day_count: DayCount::Act365F,
        calendar_id: None,
        extrapolation: finstack_quant_core::math::interp::ExtrapolationPolicy::Flat,
        notional: 1.0,
        method,
        interpolation: InterpStyle::Linear,
    }
}

fn lag_calibration_market() -> MarketContext {
    MarketContext::new()
        .insert(
            DiscountCurve::builder("GBP-SONIA")
                .base_date(time::macros::date!(2025 - 01 - 15))
                .knots([(0.0, 1.0), (10.0, 0.7408182206817179)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("GBP discount curve"),
        )
        .expect("insert market curve")
        .insert_inflation_index(
            finstack_quant_valuations_test_support::inflation::simple_index(
                "UK-RPI",
                time::macros::date!(2025 - 01 - 15),
                100.0,
                Currency::GBP,
            ),
        )
}

fn lag_calibration_quotes() -> Vec<MarketQuote> {
    vec![MarketQuote::Inflation(InflationQuote::InflationSwap {
        id: QuoteId::new("UK-RPI-ZCIS-5Y"),
        maturity: time::macros::date!(2030 - 01 - 15),
        rate: 0.02,
        index: "UK-RPI".to_string(),
        convention: InflationSwapConventionId::new("UK-RPI"),
    })]
}

#[test]
fn inflation_calibration_requires_live_monthly_exposure_for_every_selected_quote() {
    let as_of = time::macros::date!(2025 - 01 - 15);
    let index = create_us_cpi_fixings()
        .with_expected_releases(vec![
            finstack_quant_core::market_data::scalars::InflationExpectedRelease {
                reference_month: time::macros::date!(2025 - 01 - 01),
                expected_release: time::macros::date!(2025 - 02 - 12),
                known_on: as_of,
            },
        ])
        .expect("unpublished January print");
    let market = MarketContext::new()
        .insert(create_discount_curve(as_of))
        .expect("discount")
        .insert_inflation_index(index);
    let quote = |id: &str, maturity, rate| {
        MarketQuote::Inflation(InflationQuote::InflationSwap {
            id: QuoteId::new(id),
            maturity,
            rate,
            index: "USD-CPI".into(),
            convention: InflationSwapConventionId::new("USD"),
        })
    };
    // March 15 interpolates December (published) and January (unpublished).
    let partial = quote("PARTIAL", time::macros::date!(2025 - 03 - 15), 0.01);
    // February 15 interpolates November and December, both already published.
    let fixed = quote("FIXED", time::macros::date!(2025 - 02 - 15), 0.02);
    for method in [
        CalibrationMethod::Bootstrap,
        CalibrationMethod::GlobalSolve {
            use_analytical_jacobian: false,
        },
    ] {
        let mut params = lag_calibration_params("3M", method);
        params.curve_id = "USD-CPI".into();
        params.currency = Currency::USD;
        params.index = "USD-CPI".into();
        params.discount_curve_id = "USD-OIS".into();
        params.base_cpi = 303.0;
        params.source_base_date = time::macros::date!(2024 - 12 - 01);
        params.source_base_cpi = 303.0;
        let step = StepParams::Inflation(params);
        let (_, report) = cal_utils::execute_step(
            &step,
            std::slice::from_ref(&partial),
            &market,
            &CalibrationConfig::default(),
        )
        .expect("partial exposure");
        assert!(report.success, "{report:?}");
        let error = cal_utils::execute_step(
            &step,
            &[fixed.clone(), partial.clone()],
            &market,
            &CalibrationConfig::default(),
        )
        .expect_err("one live quote cannot hide a fully fixed selected quote");
        assert!(
            error.to_string().contains("FIXED")
                && error.to_string().contains("no live projected CPI"),
            "{error}"
        );
    }
}

#[test]
fn delivered_inflation_curve_reprices_with_explicit_contract_lag() {
    for method in [
        CalibrationMethod::Bootstrap,
        CalibrationMethod::GlobalSolve {
            use_analytical_jacobian: false,
        },
    ] {
        for (lag, expected_months) in [("2M", 2), ("none", 0)] {
            let params = lag_calibration_params(lag, method.clone());
            let (market, report) = cal_utils::execute_step(
                &StepParams::Inflation(params.clone()),
                &lag_calibration_quotes(),
                &lag_calibration_market(),
                &CalibrationConfig::default(),
            )
            .expect("calibrate inflation curve");
            assert!(report.success, "{method:?}, {lag}: {report:?}");
            // Residuals carry the quote id under both methods, never the
            // hard-coded calibration instrument id.
            assert_eq!(
                report.residuals.keys().collect::<Vec<_>>(),
                vec!["step-0:UK-RPI-ZCIS-5Y:tolerance_ratio"],
                "{method:?}, {lag}"
            );

            let curve = market.get_inflation_curve("UK-RPI").expect("curve");
            assert_eq!(curve.base_date(), params.source_base_date);

            // No index history and no contractual lag override: pricing must
            // inherit the same lag that calibrated the delivered curve.
            let mut swap = InflationSwap::builder()
                .id("DOWNSTREAM-RPI".into())
                .lag(InflationLag::months(expected_months))
                .notional(Money::new(1_000_000.0, Currency::GBP).expect("notional"))
                .start_date(params.base_date)
                .maturity(time::macros::date!(2030 - 01 - 15))
                .fixed_rate(Decimal::new(2, 2))
                .inflation_index_id("UK-RPI".into())
                .inflation_series(
                    finstack_quant_core::market_data::scalars::InflationSeries::new(
                        "UK-RPI",
                        "fixture=100",
                        false,
                        finstack_quant_core::currency::Currency::GBP,
                        "first",
                    ),
                )
                .discount_curve_id("GBP-SONIA".into())
                .day_count(DayCount::OneOne)
                .fixed_compounding_basis(
                    finstack_quant_valuations_rates::inflation_swap::FixedCompoundingBasis::AnnualGridShortFront,
                )
                .business_day_convention(
                    finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                )
                .side(PayReceive::Pay)
                .base_cpi(100.0)
                .interpolation(SeriesInterpolation::Step)
                .calendar_id_opt(Some("gblo".into()))
                .build()
                .expect("downstream swap");
            assert_eq!(swap.lag, Some(InflationLag::months(expected_months)));
            let inherited_pv = swap
                .npv_raw(&market, params.base_date)
                .expect("inherited PV");
            swap.lag = Some(lag.parse().expect("explicit lag"));
            let explicit_pv = swap
                .npv_raw(&market, params.base_date)
                .expect("explicit PV");
            assert!(
                (inherited_pv - explicit_pv).abs() < 1e-9,
                "{method:?}, {lag}: inherited={inherited_pv}, explicit={explicit_pv}"
            );
            assert!(
                inherited_pv.abs() < 0.02,
                "{method:?}, {lag}: calibrated swap PV={inherited_pv}"
            );
        }
    }
}

#[test]
fn inflation_calibration_rejects_unrepresentable_day_lags() {
    let error = cal_utils::execute_step(
        &StepParams::Inflation(lag_calibration_params("60D", CalibrationMethod::Bootstrap)),
        &lag_calibration_quotes(),
        &lag_calibration_market(),
        &CalibrationConfig::default(),
    )
    .expect_err("day lag cannot survive in the delivered curve metadata");
    assert!(
        error.to_string().contains("day-based observation lags"),
        "{error}"
    );
}

#[test]
fn inflation_month_lags_preserve_leap_day_and_monthly_anchor_contracts() {
    let base = time::macros::date!(2028 - 02 - 29);
    let maturity = time::macros::date!(2032 - 02 - 29);
    let market = MarketContext::new()
        .insert(
            DiscountCurve::builder("GBP-SONIA")
                .base_date(base)
                .knots([(0.0, 1.0), (10.0, 0.7408182206817179)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("discount curve"),
        )
        .expect("insert market curve");
    let quotes = [MarketQuote::Inflation(InflationQuote::InflationSwap {
        id: QuoteId::new("LEAP-DAY"),
        maturity,
        rate: 0.02,
        index: "UK-RPI".to_string(),
        convention: InflationSwapConventionId::new("UK-RPI"),
    })];
    let market = market.insert_inflation_index(
        finstack_quant_valuations_test_support::inflation::simple_index(
            "UK-RPI",
            base,
            100.0,
            Currency::GBP,
        ),
    );
    let source_origin = time::macros::date!(2024 - 01 - 01);
    for (lag, origin, expected) in [
        ("1M", source_origin, 8.005479452054795),
        ("00M", source_origin, 8.09041095890411),
        ("0M", source_origin, 8.09041095890411),
        ("none", source_origin, 8.09041095890411),
    ] {
        let mut params = lag_calibration_params(lag, CalibrationMethod::Bootstrap);
        params.base_date = base;
        let (calibrated, report) = cal_utils::execute_step(
            &StepParams::Inflation(params),
            &quotes,
            &market,
            &CalibrationConfig::default(),
        )
        .expect("calibrate leap-day quote");
        assert!(report.success, "{lag}: {report:?}");
        let curve = calibrated.get_inflation_curve("UK-RPI").expect("curve");
        assert_eq!(curve.base_date(), origin, "{lag}");
        assert_eq!(curve.knots().last().copied(), Some(expected), "{lag}");
    }
}

#[test]
fn inflation_params_reject_unsupported_seasonal_factors() {
    let params = lag_calibration_params("2M", CalibrationMethod::Bootstrap);
    for unsupported in [
        serde_json::Value::Null,
        serde_json::json!({
            "monthly_adjustments": [0.01, -0.01, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]
        }),
    ] {
        let mut payload = serde_json::to_value(&params).expect("serialize params");
        payload["seasonal_factors"] = unsupported;
        // schema-rejection-test
        let error = serde_json::from_value::<InflationCurveParams>(payload)
            .expect_err("unsupported seasonal adjustment must not be silently ignored");
        assert!(
            error
                .to_string()
                .contains("unknown field `seasonal_factors`")
        );
    }
}
