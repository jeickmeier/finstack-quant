//! Common test utilities and fixtures for ILB tests

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DateExt, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::{
    InflationExpectedRelease, InflationIndex, InflationLag, InflationObservation,
};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::market_data::term_structures::InflationCurve;
pub use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId};
pub use finstack_quant_test_utils::assert::relative_eq;
use finstack_quant_valuations_fixed_income::inflation_linked_bond::{
    DeflationProtection, IndexationMethod, InflationLinkedBond,
};
pub use finstack_quant_valuations_test_support::date::date as d;
pub use finstack_quant_valuations_test_support::inflation::simple_index;
use rust_decimal::Decimal;

// Synthetic monthly index levels tabulated offline using 45-digit Decimal.
// US CPI-U starts at 250 in Oct 2019 (0.2% monthly), UK RPI at 280 in
// Jul 2019 (0.25% monthly). Keep the 664-month projection in each case.
fn monthly_observations(start: Date, data: &str) -> Vec<(Date, f64)> {
    let levels: Vec<f64> = serde_json::from_str(data).expect("monthly index levels");
    levels
        .into_iter()
        .enumerate()
        .map(|(i, level)| (start.add_months(i as i32).expect("reference month"), level))
        .collect()
}

/// Create a standard TIPS bond for testing
pub fn sample_tips() -> InflationLinkedBond {
    let mut bond = InflationLinkedBond::builder()
        .id(InstrumentId::new("TIPS-TEST"))
        .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .real_coupon(Decimal::try_from(0.0125).expect("valid decimal")) // 1.25% real coupon
        .frequency(Tenor::semi_annual())
        .day_count(DayCount::ActAct)
        .issue_date(d(2020, 1, 15))
        .maturity(d(2030, 1, 15))
        .base_cpi(250.0)
        .base_date(d(2019, 10, 1))
        .indexation_method(IndexationMethod::Tips)
        .lag(InflationLag::months(3))
        .deflation_protection(DeflationProtection::MaturityOnly)
        .floor_vol_surface_id(CurveId::new("CPI-ZERO-VOL"))
        .business_day_convention(BusinessDayConvention::Following)
        .stub(StubKind::ShortBack)
        .discount_curve_id(CurveId::new("USD-OIS"))
        .inflation_index_id(CurveId::new("US-CPI-U"))
        .inflation_series(finstack_quant_valuations_test_support::inflation::usd_cpi_series())
        .attributes(Attributes::new())
        .build()
        .unwrap();

    bond.instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct = Some(100.0);
    bond.index_ratio_reference_date = Some(d(2025, 1, 2));
    let mut benchmark = {
        let __issue = d(2020, 1, 15);
        let __maturity = d(2030, 1, 15);
        let __conv: finstack_quant_valuations_fixed_income::BondConvention =
            finstack_quant_valuations_fixed_income::BondConvention::UsTreasury;
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_percent(3.5).expect("valid rate");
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
            finstack_quant_valuations_fixed_income::bond::Bond::builder()
                .id("UST-10Y-BENCHMARK".into())
                .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(
                    finstack_quant_valuations_fixed_income::bond::CashflowSpec::Fixed(
                        finstack_quant_cashflows::builder::FixedCouponSpec {
                            coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                            rate: __dec_rate,
                            schedule: __schedule,
                        },
                    ),
                )
                .quote_compounding(__conv.quote_compounding())
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(
                    finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                        settlement_days: __conv.settlement_days(),
                        settlement_calendar_id: match __conv {
                            finstack_quant_valuations_fixed_income::BondConvention::UsTreasury
                            | finstack_quant_valuations_fixed_income::BondConvention::UsAgency => {
                                Some("ficc_gsd".into())
                            }
                            _ => None,
                        },
                        ex_coupon_days: __conv.ex_coupon_days().unwrap_or(0),
                        ex_coupon_after_record: __conv
                            == finstack_quant_valuations_fixed_income::BondConvention::UkGilt,
                        ex_coupon_calendar_id: __conv.calendar_id().map(Into::into),
                    },
                )
                .build()
        })
    }
    .expect("valid nominal benchmark bond");
    benchmark.settlement_convention = Some(
        finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
            settlement_days: 0,
            settlement_calendar_id: Some("weekends_only".into()),
            ex_coupon_days: 0,
            ex_coupon_after_record: false,
            ex_coupon_calendar_id: None,
        },
    );
    benchmark
        .instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct = Some(100.0);
    bond.nominal_benchmark_bond = Some(Box::new(benchmark));
    bond
}

/// Create a UK Index-Linked Gilt for testing
pub fn sample_uk_linker() -> InflationLinkedBond {
    let mut bond = InflationLinkedBond::builder()
        .id(InstrumentId::new("UK-GILT-TEST"))
        .notional(Money::new(1_000_000.0, Currency::GBP).expect("valid money fixture"))
        .real_coupon(Decimal::try_from(0.00625).expect("valid decimal")) // 0.625% real coupon
        .frequency(Tenor::semi_annual())
        .day_count(DayCount::ActAct)
        .issue_date(d(2020, 3, 22))
        .maturity(d(2040, 3, 22))
        .base_cpi(280.0)
        .base_date(d(2019, 7, 1))
        .indexation_method(IndexationMethod::Uk)
        .lag(InflationLag::months(8))
        .deflation_protection(DeflationProtection::None)
        .business_day_convention(BusinessDayConvention::Following)
        .stub(StubKind::ShortBack)
        .discount_curve_id(CurveId::new("GBP-NOMINAL"))
        .inflation_index_id(CurveId::new("UK-RPI"))
        .inflation_series(
            finstack_quant_core::market_data::scalars::InflationSeries::new(
                "UK-RPI",
                "fixture=100",
                false,
                finstack_quant_core::currency::Currency::GBP,
                "first",
            ),
        )
        .attributes(Attributes::new())
        .build()
        .unwrap();

    bond.instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct = Some(100.0);
    bond.index_ratio_reference_date = Some(d(2025, 1, 2));
    bond
}

/// Create a market context with inflation index (linear interpolation for TIPS)
pub fn market_context_with_index() -> (MarketContext, InflationIndex) {
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(d(2025, 1, 2))
        .knots([
            (0.0, 1.0),
            (0.5, 0.99),
            (1.0, 0.98),
            (2.0, 0.96),
            (5.0, 0.90),
            (10.0, 0.82),
        ])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    // Cover the bond's full lagged history so schedule generation can look up
    // early coupon fixings instead of failing on missing 2020-era observations.
    let cutoff = d(2025, 1, 2);
    let levels = monthly_observations(d(2019, 10, 1), include_str!("us_cpi_u.json"));
    let observations = levels[..64].to_vec();
    let index = fixing_snapshot(
        "US-CPI-U",
        observations,
        finstack_quant_valuations_test_support::inflation::usd_cpi_series(),
        cutoff,
    )
    .unwrap()
    .with_expected_releases(future_releases(cutoff))
    .unwrap();

    let ctx = MarketContext::new()
        .insert_surface(zero_floor_vol())
        .insert(disc)
        .expect("insert market curve")
        .insert(index_projection(&index, &levels))
        .expect("insert market curve")
        .insert_inflation_index(index.clone());

    (ctx, index)
}

/// Create a market context with inflation curve (for forward projections)
pub fn market_context_with_curve() -> (MarketContext, InflationCurve) {
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(d(2025, 1, 2))
        .knots([
            (0.0, 1.0),
            (0.5, 0.99),
            (1.0, 0.98),
            (2.0, 0.96),
            (5.0, 0.90),
            (10.0, 0.82),
        ])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    let inflation_base = d(2025, 1, 2);
    let curve = InflationCurve::builder("US-CPI-U")
        .series(finstack_quant_valuations_test_support::inflation::usd_cpi_series())
        .base_date(inflation_base)
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Flat)
        .knots([
            (0.0, 300.0),
            (0.5, 303.0),
            (1.0, 306.0),
            (2.0, 312.0),
            (5.0, 330.0),
            (10.0, 366.0),
        ])
        .build()
        .unwrap();

    let ctx = MarketContext::new()
        .insert_surface(zero_floor_vol())
        .insert_inflation_index(
            finstack_quant_valuations_test_support::inflation::simple_index(
                "US-CPI-U",
                inflation_base,
                300.0,
                Currency::USD,
            ),
        )
        .insert(disc)
        .expect("insert market curve")
        .insert(curve)
        .expect("insert market curve");

    (
        ctx,
        InflationCurve::builder("US-CPI-U")
            .series(finstack_quant_valuations_test_support::inflation::usd_cpi_series())
            .base_date(inflation_base)
            .day_count(DayCount::Act365F)
            .interp(InterpStyle::LogLinear)
            .extrapolation(ExtrapolationPolicy::Flat)
            .knots([
                (0.0, 300.0),
                (0.5, 303.0),
                (1.0, 306.0),
                (2.0, 312.0),
                (5.0, 330.0),
                (10.0, 366.0),
            ])
            .build()
            .unwrap(),
    )
}

/// Create a UK market context with step interpolation
pub fn uk_market_context() -> (MarketContext, InflationIndex) {
    let disc = DiscountCurve::builder("GBP-NOMINAL")
        .base_date(d(2025, 1, 2))
        .knots([
            (0.0, 1.0),
            (0.5, 0.985),
            (1.0, 0.97),
            (2.0, 0.94),
            (5.0, 0.87),
            (15.0, 0.65),
        ])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    let cutoff = d(2025, 1, 2);
    let levels = monthly_observations(d(2019, 7, 1), include_str!("uk_rpi.json"));
    let observations = levels[..67].to_vec();
    let index = fixing_snapshot(
        "UK-RPI",
        observations,
        finstack_quant_core::market_data::scalars::InflationSeries::new(
            "UK-RPI",
            "fixture=100",
            false,
            finstack_quant_core::currency::Currency::GBP,
            "first",
        ),
        cutoff,
    )
    .unwrap()
    .with_expected_releases(future_releases(cutoff))
    .unwrap();

    let ctx = MarketContext::new()
        .insert_surface(zero_floor_vol())
        .insert(disc)
        .expect("insert market curve")
        .insert(index_projection(&index, &levels))
        .expect("insert market curve")
        .insert_inflation_index(index.clone());

    (ctx, index)
}

/// Tolerance for floating point comparisons
pub const EPSILON: f64 = 1e-9;

/// Relative tolerance for financial calculations
pub const REL_TOL: f64 = 1e-6;

/// Helper to check relative difference
pub fn relative_diff(a: f64, b: f64) -> f64 {
    if b.abs() < EPSILON {
        (a - b).abs()
    } else {
        ((a - b) / b).abs()
    }
}

/// Explicit deterministic ratio-volatility assumption for schedule tests.
pub fn zero_floor_vol() -> finstack_quant_core::market_data::surfaces::VolSurface {
    finstack_quant_core::market_data::surfaces::VolSurface::builder("CPI-ZERO-VOL")
        .expiries(&[0.01, 100.0])
        .secondary_values(&[0.5, 1.5])
        .secondary_axis(finstack_quant_core::market_data::surfaces::VolSurfaceAxis::Strike)
        .quote_type(finstack_quant_core::market_data::surfaces::VolQuoteType::BlackLognormal)
        .interpolation_mode(finstack_quant_core::market_data::surfaces::VolInterpolationMode::Vol)
        .row(&[0.0, 0.0])
        .row(&[0.0, 0.0])
        .build()
        .unwrap()
}

// Forecasts retain all future levels; the observation snapshot contains only
// explicitly available historical months.
fn index_projection(index: &InflationIndex, levels: &[(Date, f64)]) -> InflationCurve {
    InflationCurve::from_dates(
        (index.id(), index.get_series().clone()),
        levels[0].0,
        levels,
        DayCount::Act365F,
        InterpStyle::LogLinear,
        ExtrapolationPolicy::Flat,
        None,
    )
    .expect("dated inflation projection")
}

/// Synthetic snapshot whose selected monthly versions all become available on `knowledge_date`.
pub fn fixing_snapshot(
    id: &str,
    observations: Vec<(Date, f64)>,
    series: finstack_quant_core::market_data::scalars::InflationSeries,
    knowledge_date: Date,
) -> finstack_quant_core::Result<InflationIndex> {
    InflationIndex::new(
        id,
        observations
            .into_iter()
            .map(|(reference_month, value)| InflationObservation {
                reference_month,
                value,
                available_on: knowledge_date,
            })
            .collect(),
        series,
        knowledge_date,
    )
}

fn future_releases(cutoff: Date) -> Vec<InflationExpectedRelease> {
    (1..=664)
        .map(|months| {
            let reference_month = cutoff.replace_day(1).unwrap().add_months(months).unwrap();
            InflationExpectedRelease {
                reference_month,
                expected_release: reference_month,
                known_on: cutoff,
            }
        })
        .collect()
}
