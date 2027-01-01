use super::*;
use finstack_quant_cashflows::CashflowProvider;
use finstack_quant_core::Result;
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::{
    InflationExpectedRelease, InflationIndex, InflationLag, InflationObservation,
};
use finstack_quant_core::market_data::term_structures::{DiscountCurve, InflationCurve};
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{Attributes, CurveId, InstrumentId};
use finstack_quant_valuations_test_support::inflation::simple_index;
use rust_decimal::Decimal;
use time::Month;

#[test]
fn stored_cpi_is_not_known_before_publication() {
    use time::macros::date;
    let mut bond = InflationLinkedBond::example().expect("example");
    bond.base_cpi = 100.0;
    bond.lag = InflationLag::months(3);
    let index = InflationIndex::new(
        "US-CPI",
        vec![],
        finstack_quant_valuations_test_support::inflation::usd_cpi_series(),
        date!(2025 - 04 - 14),
    )
    .expect("index")
    .with_expected_releases(vec![InflationExpectedRelease {
        reference_month: date!(2025 - 03 - 01),
        expected_release: date!(2025 - 04 - 15),
        known_on: date!(2025 - 04 - 14),
    }])
    .expect("publication");
    let curve = InflationCurve::builder("US-CPI")
        .series(finstack_quant_valuations_test_support::inflation::usd_cpi_series())
        .base_date(date!(2025 - 03 - 01))
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Flat)
        .knots([(0.0, 120.0), (2.0, 120.0)])
        .build()
        .expect("curve");
    let market = MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
        .insert_inflation_index(index);
    assert_eq!(
        bond.index_ratio_from_market(date!(2025 - 06 - 01), &market)
            .expect("projected"),
        1.2
    );
    let published = InflationIndex::new(
        "US-CPI",
        vec![InflationObservation {
            reference_month: date!(2025 - 03 - 01),
            value: 150.0,
            available_on: date!(2025 - 04 - 15),
        }],
        finstack_quant_valuations_test_support::inflation::usd_cpi_series(),
        date!(2025 - 04 - 15),
    )
    .unwrap();
    assert_eq!(
        bond.index_ratio_from_market(
            date!(2025 - 06 - 01),
            &market.insert_inflation_index(published),
        )
        .unwrap(),
        1.5
    );
}

#[test]
fn protected_unknown_cpi_includes_option_time_value() {
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
    };
    use time::macros::date;
    let mut bond = InflationLinkedBond::example().expect("example");
    bond.base_cpi = 100.0;
    bond.lag = InflationLag::None;
    let as_of = date!(2025 - 01 - 01);
    let payment = date!(2026 - 01 - 01);
    let market = MarketContext::new()
        .insert(
            InflationCurve::builder("US-CPI")
                .series(finstack_quant_valuations_test_support::inflation::usd_cpi_series())
                .base_date(as_of)
                .day_count(DayCount::Act365F)
                .interp(InterpStyle::LogLinear)
                .extrapolation(ExtrapolationPolicy::Flat)
                .knots([(0.0, 100.0), (2.0, 100.0)])
                .build()
                .expect("curve"),
        )
        .expect("insert market curve")
        .insert_inflation_index(simple_index("US-CPI", as_of, 100.0, Currency::USD));
    assert!(
        (bond
            .payment_index_ratio(payment, &market, as_of, false)
            .expect("unprotected")
            - 1.0)
            .abs()
            < 1e-12
    );
    assert!(
        bond.payment_index_ratio(payment, &market, as_of, true)
            .is_err()
    );
    bond.floor_vol_surface_id = Some("CPI-RATIO-VOL".into());
    // Unit strike, one year, lognormal ATM ratio (QuantLib 1.43, blackFormula).
    for (sigma, expected) in [(0.0, 1.0), (0.2, 1.079_655_674_554_058)] {
        let surface = VolSurface::builder("CPI-RATIO-VOL")
            .expiries(&[0.1, 2.0])
            .secondary_values(&[0.5, 1.5])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .row(&[sigma, sigma])
            .row(&[sigma, sigma])
            .build()
            .expect("ratio vol");
        let market = market.clone().insert_surface(surface);
        let ratio = bond
            .payment_index_ratio(payment, &market, as_of, true)
            .expect("floor");
        assert!((ratio - expected).abs() < 1e-12, "{ratio} vs {expected}");
    }
}

#[test]
fn rejects_retired_top_level_quoted_clean_key() {
    let mut value = serde_json::to_value(InflationLinkedBond::example().expect("example"))
        .expect("serialize linker");
    // schema-rejection-test
    value["quoted_clean"] = serde_json::json!(100.0);
    let error = serde_json::from_value::<InflationLinkedBond>(value)
        .expect_err("retired quoted_clean must be rejected");
    assert!(error.to_string().contains("unknown field"), "{error}");
}

// ── C8 regression: breakeven inflation compounding convention ──────────────

/// Regression test for C8: the Fisher identity is only exact when both the
/// nominal yield and the real yield are expressed in the **same** compounding
/// convention.  Prior to this fix, `breakeven_inflation` applied the Fisher
/// formula directly to a Street-compounded (semi-annual) real yield and an
/// annually-compounded nominal yield, mixing conventions.
///
/// Setup: a 10-year semi-annual ILB with a 4% real coupon priced at par.
/// At par the real yield equals the coupon rate: 4 % (Street / semi-annual).
/// The annual equivalent is (1 + 0.04/2)^2 − 1 = 4.04 %.
///
/// With an 8% annually-compounded nominal yield:
///   correct  breakeven = (1.08) / (1.0404) − 1 ≈ 3.8062 %
///   (wrong)  breakeven = (1.08) / (1.04)   − 1 ≈ 3.8462 %     [~4 bp error]
///
/// The test therefore:
///   • verifies the result is within 0.5 bp of the analytically-correct value
///   • verifies the result is NOT within 0.5 bp of the convention-mismatched value
#[test]
fn breakeven_inflation_uses_consistent_annual_compounding_c8() {
    let as_of = d(2024, Month::January, 15);
    let maturity = d(2034, Month::January, 15); // 10-year bond

    // Semi-annual ILB with a 4% real coupon, priced at par (100).
    // At par the real YTM equals the coupon: 4 % Street (semi-annual).
    let mut bond = InflationLinkedBond {
        id: InstrumentId::new("ILB-C8"),
        notional: Money::from((1_000_000_i64, Currency::USD)),
        real_coupon: Decimal::try_from(0.04).expect("valid coupon"),
        frequency: Tenor::semi_annual(),
        day_count: DayCount::Thirty360,
        issue_date: as_of,
        maturity,
        base_cpi: 100.0,
        base_date: as_of,
        indexation_method: IndexationMethod::Tips,
        lag: InflationLag::None,
        deflation_protection: DeflationProtection::MaturityOnly,
        floor_vol_surface_id: None,
        business_day_convention: BusinessDayConvention::Following,
        stub: StubKind::None,
        calendar_id: None,
        discount_curve_id: CurveId::new("USD-NOM"),
        inflation_index_id: CurveId::new("US-CPI"),
        inflation_series: finstack_quant_valuations_test_support::inflation::usd_cpi_series(),
        real_yield_convention: super::types::RealYieldConvention::Street,
        real_yield_solver_controls: None,
        nominal_benchmark_bond: None,
        index_ratio_reference_date: None,
        // par → real yield == coupon (4 % semi-annual)
        instrument_pricing_overrides:
            finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default()
                .with_quoted_clean_price_pct(100.0),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Attributes::new(),
    };

    // The nominal yield is expressed in annual compounding (effective annual).
    let nominal_annual = 0.08_f64;

    // Analytically correct breakeven using annual Fisher identity:
    //   real_annual  = (1 + 0.04/2)^2 − 1 = 1.02^2 − 1
    //   breakeven    = (1 + nominal_annual) / (1 + real_annual) − 1
    let expected_breakeven = 0.038_062_283_737_024_36;
    let wrong_breakeven = 0.038_461_538_461_538_55;

    let result = bond
        .breakeven_inflation(nominal_annual, as_of)
        .expect("breakeven_inflation should succeed");

    // Must be within 0.5 bp of the analytically-correct answer.
    let tol = 5e-5; // 0.5 bp
    assert!(
        (result - expected_breakeven).abs() < tol,
        "breakeven mismatch: got {result:.6}, expected {expected_breakeven:.6}",
    );

    // Must NOT be within 0.5 bp of the convention-mismatched value.
    assert!(
        (result - wrong_breakeven).abs() > tol,
        "result {result:.6} is suspiciously close to the convention-mismatched value {wrong_breakeven:.6}"
    );

    assert!(bond.breakeven_inflation(-1.0, as_of).is_err());
    assert!(bond.breakeven_inflation(nominal_annual, maturity).is_err());
    bond.frequency = Tenor::parse("5M").expect("valid coupon tenor");
    assert!(matches!(
        bond.breakeven_inflation(nominal_annual, as_of),
        Err(finstack_quant_core::Error::Validation(message)) if message.contains("integral Street")
    ));

    // Mutation: verify annual frequency bond uses a different correction factor.
    // Annual Street == Annual compounding, so no convention gap → both old and
    // new code agree, confirming the fix is frequency-aware.
    bond.frequency = Tenor::annual();
    bond.real_coupon = Decimal::try_from(0.04).expect("valid");
    let result_annual_frequency = bond
        .breakeven_inflation(nominal_annual, as_of)
        .expect("annual-frequency breakeven");
    // For annual frequency Street ≡ Annual, so the correction is zero;
    // result should be within 0.5 bp of the "wrong" annual calculation.
    assert!(
        (result_annual_frequency - wrong_breakeven).abs() < tol,
        "annual-frequency bond should not be corrected: got {result_annual_frequency:.6}, wrong={wrong_breakeven:.6}"
    );
}

/// Regression: the canonical TIPS/linker constructors default to ACT/ACT
/// (ISMA), which requires a coupon frequency in the `DayCountContext`.
/// Previously every real year-fraction call passed `DayCountContext::default()`
/// (frequency = `None`) and errored with `MissingFrequencyForActActIsma`, so
/// a default `example()` bond could not be scheduled or accrued at all —
/// tests only passed by overriding `day_count` to `Thirty360`.
#[test]
fn act_act_isma_real_schedule_and_accrual_need_no_day_count_override() {
    let bond = InflationLinkedBond::example().expect("example");
    assert_eq!(bond.day_count, DayCount::ActActIsma);

    let as_of = d(2026, Month::April, 10); // mid-life, between coupons

    let schedule = bond
        .real_cashflow_schedule()
        .expect("ACT/ACT (ISMA) real schedule must not require a day-count override");
    let timed = bond
        .real_flow_times(&schedule, as_of)
        .expect("real yield times");
    assert!(!timed.is_empty(), "schedule should contain future flows");

    let accrued = real_accrued(&bond, as_of)
        .expect("ACT/ACT (ISMA) accrued interest must not require a day-count override");
    assert!(accrued.is_finite() && accrued >= 0.0, "accrued = {accrued}");
}

#[test]
fn icma_real_schedule_retains_long_stub_denominators() -> Result<()> {
    let mut bond = InflationLinkedBond::example()?;
    bond.issue_date = d(2025, Month::January, 15);
    bond.maturity = d(2025, Month::October, 15);
    bond.stub = StubKind::LongBack;
    let schedule = bond.real_cashflow_schedule()?;
    let coupon = schedule
        .get_flows()
        .iter()
        .find(|f| f.get_kind().is_coupon())
        .unwrap();
    let metadata = coupon.get_accrual().as_ref().unwrap();
    assert_eq!(
        metadata.get_nominal_dates(),
        &[
            bond.issue_date,
            d(2025, Month::July, 15),
            d(2026, Month::January, 15)
        ]
    );
    assert_eq!(metadata.year_fraction()?, 0.75);
    assert_eq!(coupon.get_accrual_factor(), 0.75);
    Ok(())
}

#[test]
fn real_duration_uses_dirty_model_price_denominator() {
    let issue = d(2024, Month::January, 15);
    let as_of = d(2024, Month::April, 15);
    let maturity = d(2034, Month::January, 15);
    let bond = InflationLinkedBond {
        id: InstrumentId::new("ILB-DURATION-DIRTY"),
        notional: Money::from((1_000_000_i64, Currency::USD)),
        real_coupon: Decimal::try_from(0.04).expect("valid coupon"),
        frequency: Tenor::semi_annual(),
        day_count: DayCount::Thirty360,
        issue_date: issue,
        maturity,
        base_cpi: 100.0,
        base_date: issue,
        indexation_method: IndexationMethod::Tips,
        lag: InflationLag::None,
        deflation_protection: DeflationProtection::MaturityOnly,
        floor_vol_surface_id: None,
        business_day_convention: BusinessDayConvention::Following,
        stub: StubKind::None,
        calendar_id: None,
        discount_curve_id: CurveId::new("USD-OIS"),
        inflation_index_id: CurveId::new("US-CPI"),
        inflation_series: finstack_quant_valuations_test_support::inflation::usd_cpi_series(),
        real_yield_convention: super::types::RealYieldConvention::Street,
        real_yield_solver_controls: None,
        nominal_benchmark_bond: None,
        index_ratio_reference_date: None,
        instrument_pricing_overrides:
            finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default()
                .with_quoted_clean_price_pct(100.0),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Attributes::new(),
    };
    let duration = bond.real_duration(as_of).expect("real duration");
    // Independent 50-digit Decimal analytic modified duration -P'(y)/P(y) at
    // 101 dirty, using the 20 semiannual 30/360 payments adjusted following.
    // The 1e-10 year budget covers binary rounding.
    assert!((real_accrued(&bond, as_of).unwrap() - 10_000.0).abs() < 1e-8);
    let expected_dirty_duration = 7.932_907_879_938_029;
    let clean_denominator_duration = 8.012_238_245_782_914;
    assert!(
        (duration - expected_dirty_duration).abs() < 1e-10,
        "real duration must use dirty model price denominator: got {duration}, expected {expected_dirty_duration}"
    );
    assert!(
        (duration - clean_denominator_duration).abs() > 1e-4,
        "test must distinguish dirty denominator from clean denominator"
    );
}

#[test]
fn act365l_real_yield_and_duration_retain_coupon_periods() {
    use crate::bond::pricing::quote_conversions::{YieldCompounding, price_from_ytm_timed};

    // Independent ACT/365L tables for 1M at 2%, 3.1% Street yield.
    // Each case gives clean percent, dirty USD and analytical modified
    // duration in years. Only the last semiannual period uses 365 days.
    // The 1e-7 year budget covers the 1 bp duration stencil.
    let yield_rate: f64 = 0.031;
    let fixtures = [
        (
            Tenor::annual(),
            d(2023, Month::March, 1),
            d(2023, Month::June, 1),
            d(2025, Month::March, 1),
            98.149_659_127_989_28,
            986_523.913_684_264_4,
            1.676_836_827_893_956_7,
            vec![
                (d(2024, Month::March, 1), 0.748_633_879_781_420_8, 20_000.0),
                (d(2025, Month::March, 3), 1.748_633_879_781_421, 20_000.0),
                (d(2025, Month::March, 3), 1.748_633_879_781_421, 1_000_000.0),
            ],
        ),
        (
            Tenor::semi_annual(),
            d(2023, Month::October, 15),
            d(2023, Month::December, 15),
            d(2025, Month::April, 15),
            98.573_775_739_209_81,
            989_071.090_725_431_5,
            1.296_953_247_288_464_8,
            vec![
                (d(2024, Month::April, 15), 0.333_333_333_333_333_3, 10_000.0),
                (
                    d(2024, Month::October, 15),
                    0.833_333_333_333_333_4,
                    10_000.0,
                ),
                (
                    d(2025, Month::April, 15),
                    1.331_963_470_319_634_8,
                    9_972.602_739_726_027,
                ),
                (
                    d(2025, Month::April, 15),
                    1.331_963_470_319_634_8,
                    1_000_000.0,
                ),
            ],
        ),
    ];
    for (
        frequency,
        issue,
        as_of,
        maturity,
        clean_price,
        dirty_price,
        expected_duration,
        expected,
    ) in fixtures
    {
        let mut bond = sample_bond(DeflationProtection::None);
        bond.day_count = DayCount::Act365L;
        bond.frequency = frequency;
        bond.issue_date = issue;
        bond.maturity = maturity;
        bond.instrument_pricing_overrides =
            finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default()
                .with_quoted_clean_price_pct(clean_price);

        let schedule = bond
            .real_cashflow_schedule()
            .expect("real ACT/365L schedule");
        let timed = bond
            .real_flow_times(&schedule, as_of)
            .expect("real yield times");
        // Check each distinct payment, including the co-dated principal and coupon.
        assert_eq!(timed.len(), expected.len());
        for (payment, t, amount) in expected {
            assert!(
                timed.iter().any(|&(date, actual_t, cash)| {
                    date == payment
                        && (actual_t - t).abs() < 1e-12
                        && (cash.amount() - amount).abs() < 1e-7
                }),
                "missing {amount} on {payment} at {t} years"
            );
        }
        let solved = bond.real_yield(clean_price, as_of).expect("real yield");
        assert!((solved - yield_rate).abs() < 1e-11);
        let repriced = price_from_ytm_timed(&timed, frequency, solved, YieldCompounding::Street)
            .expect("real yield price");
        assert!((repriced - dirty_price).abs() < 1e-6);
        let duration = bond.real_duration(as_of).expect("real duration");
        assert!((duration - expected_duration).abs() < 1e-7);
    }
}

fn d(year: i32, month: Month, day: u8) -> Date {
    Date::from_calendar_date(year, month, day).expect("valid date")
}

fn market_with_deflation(as_of: Date) -> MarketContext {
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (3.0, 1.0)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve should build");
    let inflation = InflationCurve::builder("US-CPI")
        .series(finstack_quant_valuations_test_support::inflation::usd_cpi_series())
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Flat)
        .knots([(0.0, 100.0), (1.0, 95.0), (2.0, 90.0)])
        .build()
        .expect("inflation curve should build");
    MarketContext::new()
        .insert(discount)
        .expect("insert market curve")
        .insert(inflation)
        .expect("insert market curve")
        .insert_inflation_index(simple_index("US-CPI", as_of, 100.0, Currency::USD))
        .insert_surface(
            finstack_quant_core::market_data::surfaces::VolSurface::builder("CPI-ZERO-VOL")
                .expiries(&[0.1, 40.0])
                .secondary_values(&[0.5, 1.5])
                .secondary_axis(finstack_quant_core::market_data::surfaces::VolSurfaceAxis::Strike)
                .quote_type(
                    finstack_quant_core::market_data::surfaces::VolQuoteType::BlackLognormal,
                )
                .interpolation_mode(
                    finstack_quant_core::market_data::surfaces::VolInterpolationMode::Vol,
                )
                .row(&[0.0, 0.0])
                .row(&[0.0, 0.0])
                .build()
                .expect("zero-vol floor fixture"),
        )
}

fn sample_bond(deflation_protection: DeflationProtection) -> InflationLinkedBond {
    InflationLinkedBond {
        id: InstrumentId::new("ILB"),
        notional: Money::from((1_000_000_i64, Currency::USD)),
        real_coupon: Decimal::try_from(0.02).expect("valid coupon"),
        frequency: Tenor::annual(),
        day_count: DayCount::Thirty360,
        issue_date: d(2024, Month::January, 15),
        maturity: d(2026, Month::January, 15),
        base_cpi: 100.0,
        base_date: d(2024, Month::January, 15),
        indexation_method: IndexationMethod::Tips,
        lag: InflationLag::None,
        deflation_protection,
        floor_vol_surface_id: Some("CPI-ZERO-VOL".into()),
        business_day_convention: BusinessDayConvention::Following,
        stub: StubKind::None,
        calendar_id: None,
        discount_curve_id: CurveId::new("USD-OIS"),
        inflation_index_id: CurveId::new("US-CPI"),
        inflation_series: finstack_quant_valuations_test_support::inflation::usd_cpi_series(),
        real_yield_convention: super::types::RealYieldConvention::Street,
        real_yield_solver_controls: None,
        nominal_benchmark_bond: None,
        index_ratio_reference_date: None,
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Attributes::new(),
    }
}

fn real_accrued(bond: &InflationLinkedBond, as_of: Date) -> Result<f64> {
    bond.real_accrued_from(&bond.real_cashflow_schedule()?, as_of)
}

#[test]
fn accrued_real_interest_matches_hand_calculation() {
    // 30/360 annual 2% on 1,000,000: coupon 20,000; 2024-01-15 → 2024-07-15
    // is 180/360 of the period, so accrued = 10,000.
    let bond = sample_bond(DeflationProtection::None);
    let accrued = real_accrued(&bond, d(2024, Month::July, 15)).expect("accrued");
    assert!(
        (accrued - 10_000.0).abs() < 1e-6,
        "30/360 accrued {accrued}"
    );

    // ACT/ACT ICMA semi-annual 2%: coupon 10,000 over 2024-01-15 → 07-15
    // (182 days); 2024-03-01 is 46 days in, so 10,000 × 46/182.
    let mut icma = sample_bond(DeflationProtection::None);
    icma.frequency = Tenor::semi_annual();
    icma.day_count = DayCount::ActActIsma;
    icma.maturity = d(2029, Month::January, 15);
    let accrued = real_accrued(&icma, d(2024, Month::March, 1)).expect("accrued");
    let expected = 2_527.472_527_472_527_4;
    assert!(
        (accrued - expected).abs() < 1e-6,
        "ICMA accrued {accrued} vs {expected}"
    );

    // Before issue and on/after maturity nothing accrues.
    assert_eq!(
        real_accrued(&icma, d(2023, Month::December, 1)).expect("accrued"),
        0.0
    );
    assert_eq!(
        real_accrued(&icma, d(2029, Month::January, 15)).expect("accrued"),
        0.0
    );
}

#[test]
fn hybrid_ref_cpi_resolves_published_and_projected_anchors_independently() {
    let mut bond = sample_bond(DeflationProtection::None);
    bond.lag = InflationLag::months(3);
    let index = InflationIndex::new(
        "US-CPI",
        vec![
            (d(2025, Month::January, 1), 100.0),
            (d(2025, Month::February, 1), 105.0),
            (d(2025, Month::March, 1), 110.0),
        ]
        .into_iter()
        .map(|(reference_month, value)| InflationObservation {
            reference_month,
            value,
            available_on: d(2025, Month::March, 1),
        })
        .collect(),
        finstack_quant_valuations_test_support::inflation::usd_cpi_series(),
        d(2025, Month::March, 1),
    )
    .expect("published CPI")
    .with_expected_releases(vec![InflationExpectedRelease {
        reference_month: d(2025, Month::April, 1),
        expected_release: d(2025, Month::May, 15),
        known_on: d(2025, Month::March, 1),
    }])
    .unwrap();
    let curve = InflationCurve::builder("US-CPI")
        .series(finstack_quant_valuations_test_support::inflation::usd_cpi_series())
        .base_date(d(2025, Month::March, 1))
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Flat)
        .knots([(0.0, 110.0), (0.084_931_506_849_315_07, 120.0)]) // Apr 1 on ACT/365F
        .build()
        .expect("projected CPI");
    let market = MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
        .insert_inflation_index(index);

    let ratio = bond
        .index_ratio_from_market(d(2025, Month::June, 15), &market)
        .expect("hybrid RefCPI");
    // Base CPI 100, 14/30 weight on April's projected 120, March fixed at 110.
    let expected = 1.146_666_666_666_666_7;
    assert!((ratio - expected).abs() < 1e-12);
}

/// Principal on a weekend maturity (Sunday 2034-01-15) is paid on the
/// Following business day, 2034-01-16,
/// in both the PV schedule and the real-yield schedule, together with the
/// final coupon.
#[test]
fn principal_paid_on_adjusted_maturity_in_pv_and_real_schedules() {
    let as_of = d(2024, Month::January, 15);
    let mut bond = sample_bond(DeflationProtection::None);
    bond.issue_date = d(2024, Month::January, 15);
    bond.maturity = d(2034, Month::January, 15); // Sunday
    let inflation = InflationCurve::builder("US-CPI")
        .series(finstack_quant_valuations_test_support::inflation::usd_cpi_series())
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Flat)
        .knots([(0.0, 100.0), (12.0, 100.0)])
        .build()
        .expect("inflation curve");
    let market = MarketContext::new()
        .insert(inflation)
        .expect("insert market curve")
        .insert_inflation_index(simple_index("US-CPI", as_of, 100.0, Currency::USD));

    let adjusted = d(2034, Month::January, 16);
    let schedule = bond.cashflow_schedule(&market, as_of).expect("pv schedule");
    let principal_dates: Vec<Date> = schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind() == CFKind::Notional)
        .map(|cf| cf.get_date())
        .collect();
    assert_eq!(principal_dates, vec![adjusted]);
    assert_ne!(principal_dates[0], bond.maturity);

    let real = bond.real_cashflow_schedule().expect("real schedule");
    assert_eq!(
        real.get_flows().last().map(|flow| flow.get_date()),
        Some(adjusted)
    );
}

#[test]
fn record_015_indexed_redemption_retires_real_face() {
    let as_of = d(2024, Month::January, 15);
    let market = market_with_deflation(as_of);
    let mut bond = sample_bond(DeflationProtection::None);
    bond.maturity = d(2027, Month::January, 15);
    let schedule = bond.cashflow_schedule(&market, as_of).unwrap();
    let row = schedule
        .get_flows()
        .iter()
        .find(|flow| flow.get_kind() == CFKind::Notional)
        .unwrap();
    // The maturity CPI is flat at 90 against issue CPI 100. The holder
    // receives indexed cash while the whole real face leaves the ledger.
    assert!((row.get_amount().amount() - 900_000.0).abs() < 1e-8);
    assert_eq!(
        row.get_principal_delta(),
        Some(Money::from((-1_000_000_i64, Currency::USD)))
    );
    assert_eq!(row.get_balance_date(), Some(d(2027, Month::January, 15)));
}

#[test]
fn maturity_only_deflation_floor_applies_only_to_principal() {
    let as_of = d(2024, Month::January, 15);
    let market = market_with_deflation(as_of);
    let bond = sample_bond(DeflationProtection::MaturityOnly);

    let schedule = bond
        .cashflow_schedule(&market, as_of)
        .expect("schedule should build");
    assert!(schedule.get_flows().len() >= 3);

    let first_coupon = schedule
        .get_flows()
        .iter()
        .find(|flow| flow.get_kind() == CFKind::InflationCoupon)
        .expect("coupon flow")
        .get_amount()
        .amount();
    let principal = schedule
        .get_flows()
        .iter()
        .find(|flow| flow.get_date() == bond.maturity && flow.get_kind() == CFKind::Notional)
        .expect("principal flow")
        .get_amount()
        .amount();

    assert!(
        first_coupon < 20_000.0,
        "coupon should still deflate under maturity-only floor"
    );
    assert_eq!(principal, 1_000_000.0);
}

#[test]
fn all_payments_deflation_floor_applies_to_coupons_and_principal() {
    let as_of = d(2024, Month::January, 15);
    let market = market_with_deflation(as_of);
    let bond = sample_bond(DeflationProtection::AllPayments);

    let schedule = bond
        .cashflow_schedule(&market, as_of)
        .expect("schedule should build");
    assert!(schedule.get_flows().len() >= 3);

    let first_coupon = schedule
        .get_flows()
        .iter()
        .find(|flow| flow.get_kind() == CFKind::InflationCoupon)
        .expect("coupon flow")
        .get_amount()
        .amount();
    let principal = schedule
        .get_flows()
        .iter()
        .find(|flow| flow.get_date() == bond.maturity && flow.get_kind() == CFKind::Notional)
        .expect("principal flow")
        .get_amount()
        .amount();

    assert_eq!(first_coupon, 20_000.0);
    assert_eq!(principal, 1_000_000.0);
}

/// UK legacy 8-month step lag reads the whole-month print: for a date of
/// 2025-06-15 the reference month is October 2024, i.e. the curve at
/// 2024-10-01 = 100 (a knot), giving ratio 100/100 = 1.0. Reading the
/// curve on 2024-10-15 would interpolate toward the November value 110.
#[test]
fn uk_step_lag_reads_first_of_month_from_curve_and_hybrid() {
    use finstack_quant_core::market_data::scalars::InflationIndex;

    let mut bond = sample_bond(DeflationProtection::None);
    bond.indexation_method = IndexationMethod::Uk;
    bond.lag = InflationLag::months(8);
    let curve = InflationCurve::builder("US-CPI")
        .series(finstack_quant_valuations_test_support::inflation::usd_cpi_series())
        .base_date(d(2024, Month::October, 1))
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Flat)
        .knots([(0.0, 100.0), (0.084_931_506_849_315_07, 110.0)]) // Nov 1 on ACT/365F
        .build()
        .expect("curve");
    let date = d(2025, Month::June, 15);

    let mid_month = curve
        .cpi_on_date(d(2024, Month::October, 15))
        .expect("mid-month cpi");
    assert!((mid_month - 100.0).abs() > 1.0, "fixture must discriminate");

    // Hybrid: prints published through September 2024, so October comes
    // from the projection curve on its first-of-month anchor.
    let index = InflationIndex::new(
        "US-CPI",
        vec![
            (d(2024, Month::August, 1), 98.0),
            (d(2024, Month::September, 1), 99.0),
        ]
        .into_iter()
        .map(|(reference_month, value)| InflationObservation {
            reference_month,
            value,
            available_on: d(2024, Month::September, 1),
        })
        .collect(),
        finstack_quant_valuations_test_support::inflation::usd_cpi_series(),
        d(2024, Month::September, 1),
    )
    .expect("published CPI")
    .with_expected_releases(vec![InflationExpectedRelease {
        reference_month: d(2024, Month::October, 1),
        expected_release: d(2024, Month::November, 15),
        known_on: d(2024, Month::September, 1),
    }])
    .unwrap();
    let market = MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
        .insert_inflation_index(index);
    let hybrid = bond
        .index_ratio_from_market(date, &market)
        .expect("hybrid ratio");
    assert!((hybrid - 1.0).abs() < 1e-12, "hybrid ratio {hybrid}");
}

/// Regression test for the UK gilt lag validation that was previously
/// `debug_assert!`-only (a release-build silent miscalc). A non-standard
/// lag (anything other than 3 or 8 months) must now fail explicitly when
/// `index_ratio_from_market` is called.
#[test]
fn uk_gilt_non_standard_lag_returns_err() {
    let as_of = d(2024, Month::January, 15);
    let mut bond = sample_bond(DeflationProtection::None);
    bond.indexation_method = IndexationMethod::Uk;
    bond.lag = InflationLag::months(5); // non-standard

    let index = InflationIndex::new(
        "UK-RPI",
        vec![
            (d(2023, Month::January, 1), 100.0),
            (d(2024, Month::January, 1), 102.0),
        ]
        .into_iter()
        .map(|(reference_month, value)| InflationObservation {
            reference_month,
            value,
            available_on: as_of,
        })
        .collect(),
        finstack_quant_valuations_test_support::inflation::usd_cpi_series(),
        as_of,
    )
    .expect("index builds");

    let market = MarketContext::new().insert_inflation_index(index);
    let result = bond.index_ratio_from_market(as_of, &market);
    let err = result.expect_err("non-standard UK lag must fail at runtime");
    assert!(
        err.to_string().contains("UK gilt indexation"),
        "error message should identify the issue: {err}"
    );
}

#[test]
fn uk_gilt_standard_lags_pass_validation() {
    let as_of = d(2024, Month::January, 15);
    let mut bond = sample_bond(DeflationProtection::None);
    bond.indexation_method = IndexationMethod::Uk;
    bond.lag = InflationLag::months(3); // modern UK standard

    // Use a Linear-interpolated index to satisfy the modern UK invariant.
    let index = InflationIndex::new(
        "US-CPI",
        vec![
            (d(2023, Month::October, 1), 100.0),
            (d(2023, Month::November, 1), 102.0),
        ]
        .into_iter()
        .map(|(reference_month, value)| InflationObservation {
            reference_month,
            value,
            available_on: as_of,
        })
        .collect(),
        finstack_quant_valuations_test_support::inflation::usd_cpi_series(),
        as_of,
    )
    .expect("index builds");

    // Modern (3-month) lag must succeed; we don't care about the exact ratio,
    // just that the validation didn't reject the bond.
    let market = MarketContext::new().insert_inflation_index(index);
    bond.index_ratio_from_market(as_of, &market)
        .expect("3-month UK gilt lag is valid");
}
#[test]
fn protected_cpi_ratio_matches_independent_lognormal_grid() {
    use finstack_quant_core::market_data::surfaces::VolSurface;
    use time::macros::date;
    let as_of = date!(2025 - 01 - 01);
    let payment = date!(2026 - 01 - 01);
    let mut bond = InflationLinkedBond::example().unwrap();
    bond.base_cpi = 100.0;
    bond.lag = InflationLag::None;
    bond.floor_vol_surface_id = Some("RATIO-VOL".into());
    let budget = 1e-5; // 0.1 bp of principal for the expected ratio.
    // QuantLib 1.43 blackFormula, unit strike, one-year ratio option
    // plus the unit principal floor. Input CPI levels are per 100 base CPI.
    for (cpi, sigma, expected) in [
        (80.0, 0.05, 1.000_000_037_198_331_7),
        (100.0, 0.05, 1.019_945_036_390_476),
        (120.0, 0.05, 1.200_001_771_255_864_6),
        (80.0, 0.20, 1.011_859_295_132_104_2),
        (100.0, 0.20, 1.079_655_674_554_058),
        (120.0, 0.20, 1.221_472_988_105_781_3),
        (80.0, 0.50, 1.094_629_657_976_505_8),
        (100.0, 0.50, 1.197_412_651_365_847_4),
        (120.0, 0.50, 1.331_089_741_385_575_8),
    ] {
        let market = MarketContext::new()
            .insert(
                InflationCurve::builder("US-CPI")
                    .series(finstack_quant_valuations_test_support::inflation::usd_cpi_series())
                    .base_date(as_of)
                    .day_count(DayCount::Act365F)
                    .interp(InterpStyle::LogLinear)
                    .extrapolation(ExtrapolationPolicy::Flat)
                    .knots([(0.0, cpi), (2.0, cpi)])
                    .build()
                    .unwrap(),
            )
            .expect("insert market curve")
            .insert_inflation_index(simple_index("US-CPI", as_of, 100.0, Currency::USD))
            .insert_surface(
                VolSurface::builder("RATIO-VOL")
                    .expiries(&[1.0])
                    .secondary_values(&[1.0])
                    .secondary_axis(
                        finstack_quant_core::market_data::surfaces::VolSurfaceAxis::Strike,
                    )
                    .quote_type(
                        finstack_quant_core::market_data::surfaces::VolQuoteType::BlackLognormal,
                    )
                    .interpolation_mode(
                        finstack_quant_core::market_data::surfaces::VolInterpolationMode::Vol,
                    )
                    .row(&[sigma])
                    .build()
                    .unwrap(),
            );
        let actual = bond
            .payment_index_ratio(payment, &market, as_of, true)
            .unwrap();
        assert!(
            (actual - expected).abs() < budget,
            "CPI={cpi}, sigma={sigma}, ratio={actual}, expected={expected}"
        );
    }
}

#[test]
fn serde_rejects_invalid_ilb_invariants() {
    let mut val =
        serde_json::to_value(InflationLinkedBond::example().expect("example")).expect("serialize");
    val["base_cpi"] = serde_json::json!(-10.0);
    assert!(serde_json::from_value::<InflationLinkedBond>(val).is_err());
}

#[test]
fn reference_cpi_uses_contractual_unadjusted_dates_when_bdc_shifts_payment() {
    use finstack_quant_cashflows::CashflowScheduleSource;
    // 2027-01-16 is Saturday -> Following shifts payment_date to Monday 2027-01-18,
    // while Reference CPI lookup remains anchored to contractual unadjusted dates.
    let issue = d(2025, Month::January, 16);
    let maturity = d(2027, Month::January, 16);

    let mut unadj = InflationLinkedBond::example().expect("example");
    unadj.issue_date = issue;
    unadj.maturity = maturity;
    unadj.base_date = issue;
    unadj.base_cpi = 300.0;
    unadj.inflation_index_id = CurveId::new("US-CPI");
    unadj.lag = InflationLag::None;
    unadj.deflation_protection = DeflationProtection::None;
    unadj.floor_vol_surface_id = None;
    unadj.frequency = Tenor::annual();
    unadj.business_day_convention = BusinessDayConvention::Unadjusted;
    unadj.calendar_id = None;

    let mut following = unadj.clone();
    following.business_day_convention = BusinessDayConvention::Following;

    let curve = InflationCurve::builder("US-CPI")
        .series(finstack_quant_valuations_test_support::inflation::usd_cpi_series())
        .base_date(issue)
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Flat)
        .knots([(0.0, 300.0), (1.0, 306.0), (2.0, 312.0), (3.0, 324.0)])
        .build()
        .expect("curve");
    let market = MarketContext::new()
        .insert(curve)
        .expect("market")
        .insert_inflation_index(simple_index("US-CPI", issue, 300.0, Currency::USD));

    let sched_unadj = unadj
        .raw_cashflow_schedule(&market, issue)
        .expect("unadjusted schedule");
    let sched_fol = following
        .raw_cashflow_schedule(&market, issue)
        .expect("following schedule");

    let unadj_last = sched_unadj.get_flows().last().expect("unadj last");
    let fol_last = sched_fol.get_flows().last().expect("fol last");
    assert!(unadj_last.get_amount().amount() > unadj.notional.amount());
    assert_eq!(
        unadj_last.get_principal_delta(),
        Some(unadj.notional.checked_neg())
    );
    assert_eq!(
        sched_unadj
            .outstanding_by_date()
            .expect("real principal")
            .last()
            .expect("redemption")
            .1,
        Money::zero(unadj.notional.currency())
    );
    assert_eq!(unadj_last.get_date(), d(2027, Month::January, 16));
    assert_eq!(fol_last.get_date(), d(2027, Month::January, 18));
    assert!(
        (unadj_last.get_amount().amount() - fol_last.get_amount().amount()).abs() < 1e-9,
        "principal indexed amount should be invariant to BDC shift: unadj={}, fol={}",
        unadj_last.get_amount().amount(),
        fol_last.get_amount().amount()
    );
}

/// Coupons on June 30 and December 30: 121 of 182 days remain on March 1, 2026.
#[test]
fn icma_real_yield_times_follow_the_contractual_roll_day() -> Result<()> {
    let mut bond = InflationLinkedBond::example()?;
    bond.issue_date = d(2024, Month::December, 30);
    bond.maturity = d(2026, Month::December, 30);
    bond.day_count = DayCount::ActActIsma;
    let timed = bond.real_flow_times(&bond.real_cashflow_schedule()?, d(2026, Month::March, 1))?;
    let expected = [
        (d(2026, Month::June, 30), 0.332_417_582_417_582_4),
        (d(2026, Month::December, 30), 0.832_417_582_417_582_4),
    ];
    for (date, years, _) in timed {
        let (_, expected) = expected
            .iter()
            .find(|(coupon, _)| *coupon == date)
            .expect("coupon date");
        assert!((years - expected).abs() < 1e-15, "{date}: {years}");
    }
    Ok(())
}

/// Independent 50-digit Python Decimal pins for Rec 05 §2-§4 real-yield
/// conventions, analytic durations, validation guards, and bond breakeven.
#[test]
fn real_yield_conventions_and_breakeven_vs_bond() -> Result<()> {
    use super::types::RealYieldConvention;

    use finstack_quant_core::types::Rate;
    use rust_decimal::Decimal;

    let as_of = d(2025, Month::January, 15);
    let maturity = d(2030, Month::January, 15);
    let mut tips = InflationLinkedBond::example()?;
    tips.issue_date = as_of;
    tips.maturity = maturity;
    tips.real_coupon = Decimal::new(4, 2);
    tips.frequency = Tenor::semi_annual();
    tips.day_count = DayCount::ActActIsma;
    tips.instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct = Some(100.0);

    let controls = super::types::RealYieldSolverControls {
        lower_bound: -0.20,
        upper_bound: 0.50,
        yield_tolerance: 1e-12,
        price_residual_tolerance: 1e-6 * tips.notional.amount(),
        max_iterations: 200,
    };
    let y_tips =
        tips.real_yield_with_convention(100.0, as_of, RealYieldConvention::TipsAuction, controls)?;
    let d_tips = tips.real_duration_with_convention(
        as_of,
        RealYieldConvention::TipsAuction,
        Some(controls),
    )?;
    assert!((y_tips - 0.04).abs() < 1e-10, "y_tips={y_tips}");
    assert!(
        (d_tips - 4.491_292_503_121_118).abs() < 1e-9,
        "d_tips={d_tips}"
    );

    let mut uk8 = tips.clone();
    uk8.indexation_method = IndexationMethod::Uk;
    uk8.deflation_protection = DeflationProtection::None;
    uk8.lag = InflationLag::months(8);
    assert!(
        uk8.real_yield_with_convention(100.0, as_of, RealYieldConvention::UkDmo3Month, controls)
            .is_err()
    );

    let mut fr = tips.clone();
    fr.indexation_method = IndexationMethod::French;
    fr.frequency = Tenor::annual();
    fr.day_count = DayCount::ActActIsma;
    assert!(
        fr.real_yield_with_convention(100.0, as_of, RealYieldConvention::TipsAuction, controls)
            .is_err()
    );
    let y_fr = fr.real_yield_with_convention(
        100.0,
        as_of,
        RealYieldConvention::FrenchCnoAnnual,
        controls,
    )?;
    let d_fr = fr.real_duration_with_convention(
        as_of,
        RealYieldConvention::FrenchCnoAnnual,
        Some(controls),
    )?;
    assert!((y_fr - 0.04).abs() < 1e-10, "y_fr={y_fr}");
    assert!((d_fr - 4.451_822_331_016_206).abs() < 1e-9, "d_fr={d_fr}");

    let mut nom_bond = {
        let __issue = as_of;
        let __maturity = maturity;
        let __conv: crate::BondConvention = crate::BondConvention::UsTreasury;
        let __rate: finstack_quant_core::types::Rate = Rate::from_percent(6.0)?;
        finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
            let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: __conv.frequency(),
                    day_count: __conv.day_count(),
                    business_day_convention: __conv.business_day_convention(),
                    calendar_id: Some(
                        __conv
                            .calendar_id()
                            .unwrap_or(finstack_quant_core::dates::WEEKENDS_ONLY_ID)
                            .into(),
                    ),
                    stub: __conv.stub_convention(),
                    grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                        && finstack_quant_core::dates::DateExt::end_of_month(__maturity)
                            == __maturity
                    {
                        finstack_quant_core::dates::GridMode::EndOfMonth
                    } else {
                        finstack_quant_core::dates::GridMode::Natural
                    },
                    payment_lag_days: 0,
                    adjust_accrual_dates: false,
                },
            )?;
            crate::bond::Bond::builder()
                .id("UST-5Y-6PCT".into())
                .notional(Money::from((1_000_000_i64, Currency::USD)))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(crate::bond::CashflowSpec::Fixed(
                    finstack_quant_cashflows::builder::FixedCouponSpec {
                        coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                        rate: __dec_rate,
                        schedule: __schedule,
                    },
                ))
                .quote_compounding(__conv.quote_compounding())
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(crate::bond::BondSettlementConvention {
                    settlement_days: __conv.settlement_days(),
                    settlement_calendar_id: match __conv {
                        crate::BondConvention::UsTreasury | crate::BondConvention::UsAgency => {
                            Some("ficc_gsd".into())
                        }
                        _ => None,
                    },
                    ex_coupon_days: __conv.ex_coupon_days().unwrap_or(0),
                    ex_coupon_after_record: __conv == crate::BondConvention::UkGilt,
                    ex_coupon_calendar_id: __conv.calendar_id().map(Into::into),
                })
                .build()
        })
    }?;
    nom_bond.settlement_convention = Some(crate::bond::BondSettlementConvention {
        settlement_days: 0,
        settlement_calendar_id: Some("weekends_only".into()),
        ex_coupon_days: 0,
        ex_coupon_after_record: false,
        ex_coupon_calendar_id: None,
    });
    let disc = finstack_quant_core::market_data::term_structures::DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (10.0, 0.70)])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()?;
    let bei = tips.breakeven_inflation_vs_bond(
        &nom_bond,
        100.0,
        &MarketContext::new().insert(disc)?,
        as_of,
    )?;
    assert!((bei - 0.019_703_960_015_379).abs() < 1e-9, "bei={bei}");
    Ok(())
}

/// Rec 04 §2 & §5: Canada 6-dp carry vs TIPS 6-dp truncation, UK DMO per-100
/// 6-dp/4-dp cash rounding, pre-April-2016 JGBi 3-dp coefficient, floor-vs-issue
/// validation, and single-pass cashflow_export_terms consistency.
#[test]
fn rec04_issue_rounding_validation_and_single_pass_export() -> Result<()> {
    use super::indexation::{
        round_cash_per_100_for_issue, round_index_ratio_for_issue,
        round_index_ratio_for_issue_dated, round_reference_for_issue,
    };

    // Canada 6-dp carry then 5-dp half-up vs TIPS 6-dp truncate then 5-dp half-up:
    // 1.0000046 -> Canada: carry to 1.000005 -> round to 1.00001;
    // TIPS: truncate to 1.000004 -> round to 1.00000.
    let lag3 = InflationLag::months(3);
    assert_eq!(
        round_reference_for_issue(IndexationMethod::Canadian, lag3, 1.000_004_6)?,
        1.000_01
    );
    assert_eq!(
        round_reference_for_issue(IndexationMethod::Tips, lag3, 1.000_004_6)?,
        1.000_00
    );
    assert_eq!(
        round_index_ratio_for_issue(IndexationMethod::Canadian, lag3, 1.000_004_6)?,
        1.000_01
    );

    // UK DMO worked examples (Rec 04 §2):
    // 3-month gilt: 1.25 * 1.10503 = 1.3812875 -> 1.381288 per 100.
    assert_eq!(
        round_cash_per_100_for_issue(IndexationMethod::Uk, lag3, 1.25 * 1.105_03)?,
        1.381_288
    );
    // 8-month gilt: 2.39539 -> truncated to 2.3953 per 100.
    assert_eq!(
        round_cash_per_100_for_issue(IndexationMethod::Uk, InflationLag::months(8), 2.395_39)?,
        2.395_3
    );

    // Pre-April-2016 JGBi rounds ratio to 3 dp; post-March-2016 rounds to 5 dp.
    assert_eq!(
        round_index_ratio_for_issue_dated(
            IndexationMethod::Japanese,
            lag3,
            d(2015, Month::March, 10),
            1.021_29
        )?,
        1.021
    );
    assert_eq!(
        round_index_ratio_for_issue_dated(
            IndexationMethod::Japanese,
            lag3,
            d(2016, Month::September, 10),
            1.021_29
        )?,
        1.021_29
    );

    // Floor-vs-issue validation rejects protection on UK, Canada, and pre-Oct-2013 JGBi.
    let mut ca = InflationLinkedBond::example()?;
    ca.indexation_method = IndexationMethod::Canadian;
    ca.deflation_protection = DeflationProtection::MaturityOnly;
    assert!(ca.validate().is_err());
    ca.deflation_protection = DeflationProtection::None;
    ca.validate()?;

    let mut uk = InflationLinkedBond::example()?;
    uk.indexation_method = IndexationMethod::Uk;
    uk.lag = lag3;
    uk.deflation_protection = DeflationProtection::MaturityOnly;
    assert!(uk.validate().is_err());

    let mut old_jgbi = InflationLinkedBond::example()?;
    old_jgbi.indexation_method = IndexationMethod::Japanese;
    old_jgbi.issue_date = d(2012, Month::March, 10);
    old_jgbi.base_date = d(2012, Month::March, 10);
    old_jgbi.deflation_protection = DeflationProtection::MaturityOnly;
    assert!(old_jgbi.validate().is_err());

    // Single-pass cashflow_export_terms matches prepared_nominal_schedule (including AllPayments floor).
    use finstack_quant_valuations_core::instruments::Instrument;
    let as_of = d(2024, Month::January, 15);
    let bond = sample_bond(DeflationProtection::AllPayments);
    let market = market_with_deflation(as_of);
    let (_, prepared) = bond.prepared_nominal_schedule(&market, as_of)?;
    let terms = bond.cashflow_export_terms(&market, as_of)?;
    let exported = terms.index_ratios.expect("exported index ratios");
    assert_eq!(exported.len(), prepared.len());
    for (exp, prep) in exported.iter().zip(&prepared) {
        assert_eq!(*exp, Some(prep.applied_multiplier));
        assert!(prep.applied_multiplier >= 1.0);
    }
    Ok(())
}

/// Rec 05 §2 & §3: registered `RealYield`/`RealDuration` honor `real_yield_convention`,
/// exact one-factor inverse reproduces Rec 05 worked example (101 due in 0.25y at 4%),
/// FrenchCnoAnnual rejects non-ICMA day count, and UkDmo3Month rejects post-fixing branch.
#[test]
fn rec05_registered_convention_one_factor_and_uk_post_fixing_rejection() -> Result<()> {
    use super::types::{RealYieldConvention, RealYieldSolverControls};
    use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
    use finstack_quant_valuations_core::metrics::MetricId;

    let as_of = d(2025, Month::January, 15);
    let maturity = d(2030, Month::January, 15);
    let controls = RealYieldSolverControls {
        lower_bound: -0.20,
        upper_bound: 0.50,
        yield_tolerance: 1e-12,
        price_residual_tolerance: 1e-6 * 1_000_000.0,
        max_iterations: 200,
    };

    // Registered RealYield/RealDuration honor TipsAuction and require explicit controls.
    let mut tips = InflationLinkedBond::example()?;
    tips.issue_date = as_of;
    tips.maturity = maturity;
    tips.base_date = as_of;
    tips.real_coupon = Decimal::new(4, 2);
    tips.lag = InflationLag::None;
    tips.deflation_protection = DeflationProtection::None;
    tips.real_yield_convention = RealYieldConvention::TipsAuction;
    tips.instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct = Some(100.0);

    let market = market_with_deflation(as_of);
    assert!(
        tips.price_with_metrics(
            &market,
            as_of,
            &[MetricId::RealYield],
            PricingOptions::default()
        )
        .is_err(),
        "non-Street convention without explicit controls must error"
    );

    tips.real_yield_solver_controls = Some(controls);
    let res = tips.price_with_metrics(
        &market,
        as_of,
        &[MetricId::RealYield, MetricId::RealDuration],
        PricingOptions::default(),
    )?;
    assert!((res.get_measures()[MetricId::RealYield.as_str()] - 0.04).abs() < 1e-10);
    assert!(
        (res.get_measures()[MetricId::RealDuration.as_str()] - 4.491_292_503_121_118).abs() < 1e-9
    );

    // Street convention in real_yield_with_convention must honor caller controls
    // (rejecting an unbracketed range rather than bypassing controls).
    let unbracketed = RealYieldSolverControls {
        lower_bound: 0.10,
        upper_bound: 0.20,
        yield_tolerance: 1e-12,
        price_residual_tolerance: 1e-6 * 1_000_000.0,
        max_iterations: 200,
    };
    let unbracketed_err = tips
        .real_yield_with_convention(100.0, as_of, RealYieldConvention::Street, unbracketed)
        .expect_err("Street real_yield_with_convention must reject unbracketed controls");
    assert!(
        unbracketed_err.to_string().contains("not bracketed"),
        "{unbracketed_err}"
    );
    let y_street_controlled =
        tips.real_yield_with_convention(100.0, as_of, RealYieldConvention::Street, controls)?;
    assert!((y_street_controlled - 0.04).abs() < 1e-10);

    // FrenchCnoAnnual rejects non-ICMA day count.
    let mut fr_bad = tips;
    fr_bad.indexation_method = IndexationMethod::French;
    fr_bad.frequency = Tenor::annual();
    fr_bad.day_count = DayCount::Act365F;
    assert!(
        fr_bad
            .real_yield_with_convention(
                100.0,
                as_of,
                RealYieldConvention::FrenchCnoAnnual,
                controls
            )
            .is_err()
    );

    // UK DMO 3-month rejects post-redemption-fixing nominal branch.
    let uk_maturity = d(2025, Month::March, 15);
    let mut uk = InflationLinkedBond::example()?;
    uk.issue_date = d(2024, Month::March, 15);
    uk.maturity = uk_maturity;
    uk.base_date = d(2024, Month::March, 15);
    uk.indexation_method = IndexationMethod::Uk;
    uk.lag = InflationLag::months(3);
    uk.deflation_protection = DeflationProtection::None;
    uk.real_yield_convention = RealYieldConvention::UkDmo3Month;
    uk.real_yield_solver_controls = Some(controls);
    uk.instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct = Some(100.0);
    // Publish both Dec 2024 and Jan 2025 anchors before cutoff -> maturity RPI is known.
    let uk_index = InflationIndex::new(
        "US-CPI",
        vec![
            InflationObservation {
                reference_month: d(2024, Month::December, 1),
                value: 101.0,
                available_on: d(2025, Month::January, 15),
            },
            InflationObservation {
                reference_month: d(2025, Month::January, 1),
                value: 101.5,
                available_on: d(2025, Month::February, 15),
            },
        ],
        finstack_quant_valuations_test_support::inflation::usd_cpi_series(),
        d(2025, Month::February, 20),
    )?;
    let post_fix_market = MarketContext::new().insert_inflation_index(uk_index);
    let err = uk
        .real_yield_with_convention_in_market(
            100.0,
            d(2025, Month::February, 20),
            RealYieldConvention::UkDmo3Month,
            controls,
            &post_fix_market,
        )
        .expect_err("post-redemption-fixing UK DMO 3-month must error");
    assert!(err.to_string().contains("redemption-determining"), "{err}");
    Ok(())
}
