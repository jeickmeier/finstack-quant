//! Inflation reference observations and market-convention production regressions.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{DayCount, calendar_by_id_strict};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::{
    InflationIndex, InflationLag, InflationObservation,
};
use finstack_quant_core::market_data::term_structures::{DiscountCurve, InflationCurve};
use finstack_quant_core::money::Money;
use finstack_quant_valuations::instruments::fixed_income::inflation_linked_bond::InflationLinkedBond;
use finstack_quant_valuations::instruments::rates::inflation_swap::{
    FixedCompoundingBasis, InflationSwap,
};
use finstack_quant_valuations::instruments::rates::repo::Repo;
use finstack_quant_valuations::market::conventions::{
    ConventionRegistry,
    ids::{CdsConventionKey, CdsDocClause, InflationSwapConventionId, XccyConventionId},
};
use rust_decimal::Decimal;
use time::macros::date;

#[test]
fn b17_fixed_inflation_leg_compounds_one_per_annual_period() {
    let as_of = date!(2024 - 01 - 15);
    let market = MarketContext::new()
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(as_of)
                .knots([(0.0, 1.0), (40.0, 1.0)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("discount"),
        )
        .expect("insert market curve");
    let mut swap = InflationSwap::example().expect("example");
    swap.day_count = ConventionRegistry::try_global()
        .expect("registry")
        .require_inflation_swap(&InflationSwapConventionId::new("USD-CPI"))
        .expect("USD inflation")
        .day_count;
    swap.fixed_compounding_basis = FixedCompoundingBasis::AnnualGridShortFront;
    // Annual compounding at 2% on USD 1M with no discounting.
    for (maturity, expected) in [
        (date!(2029 - 01 - 15), 104_080.803_2),
        (date!(2054 - 01 - 15), 811_361.584_103_354_8),
    ] {
        swap.maturity = maturity;
        let actual = swap
            .pv_fixed_leg(&market, as_of)
            .expect("fixed PV")
            .amount();
        assert!(
            (actual - expected).abs() < 1e-7,
            "{maturity}: {actual} vs {expected}"
        );
    }
}

/// A maturity that is not an anniversary of the start leaves a short first
/// period. It compounds for its share of a year, so the fixed amount is
/// continuous in the maturity date instead of jumping by a full year of
/// compounding one day past the anniversary.
#[test]
fn fixed_inflation_leg_counts_a_stub_as_a_fraction_of_a_year() {
    let as_of = date!(2024 - 01 - 15);
    let market = MarketContext::new()
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(as_of)
                .knots([(0.0, 1.0), (40.0, 1.0)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("discount"),
        )
        .expect("insert market curve");
    let mut swap = InflationSwap::example().expect("example");
    swap.day_count = DayCount::OneOne;
    swap.fixed_compounding_basis = FixedCompoundingBasis::AnnualGridShortFront;
    assert_eq!(
        swap.start_date, as_of,
        "fixture starts on the valuation date"
    );

    // USD 1M compounded at 2%. Reference exponents include the stub on
    // its own annual reference period, with the existing sub-cent budget.
    for (maturity, expected) in [
        (date!(2029 - 01 - 16), 104_140.705_374_672_57), // 5 + 1/365
        (date!(2029 - 02 - 15), 105_939.282_661_090_1),  // 5 + 31/365
        (date!(2028 - 12 - 15), 102_230.511_856_708_17), // 4 + 335/366
    ] {
        swap.maturity = maturity;
        let actual = swap
            .pv_fixed_leg(&market, as_of)
            .expect("fixed PV")
            .amount();
        assert!(
            (actual - expected).abs() < 1e-6,
            "{maturity}: {actual} vs {expected}"
        );
    }
}

#[test]
fn monthly_cpi_has_the_same_reference_month_in_index_and_hybrid_sources() {
    let mut bond = InflationLinkedBond::example().expect("example");
    bond.base_cpi = 300.0;
    bond.lag = InflationLag::months(3);
    let index = InflationIndex::new(
        "US-CPI",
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
        date!(2025 - 01 - 16),
    )
    .expect("published monthly CPI");
    bond.inflation_index_id = "US-CPI".into();
    let historical = MarketContext::new().insert_inflation_index(index);
    let hybrid = historical
        .clone()
        .insert(
            InflationCurve::builder("US-CPI")
                .series(
                    finstack_quant_core::market_data::scalars::InflationSeries::new(
                        "US-CPI-U",
                        "fixture=100",
                        false,
                        finstack_quant_core::currency::Currency::USD,
                        "first",
                    ),
                )
                .base_date(date!(2024 - 11 - 01))
                .day_count(DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
                .knots([(0.0, 303.0), (1.0, 310.0)])
                .build()
                .expect("projection"),
        )
        .expect("insert market curve");
    let expected = 1.004_838_709_677_419_4; // 15/31 between CPI 300 and 303, relative to 300.
    for market in [&historical, &hybrid] {
        let actual = bond
            .index_ratio_from_market(date!(2025 - 01 - 16), market)
            .expect("reference CPI");
        assert!((actual - expected).abs() < 1e-12, "{actual} vs {expected}");
    }
}

#[test]
fn m20_historical_inflation_requires_an_observation() {
    let as_of = date!(2025 - 01 - 15);
    let market = MarketContext::new()
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(as_of)
                .knots([(0.0, 1.0), (10.0, 1.0)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("discount"),
        )
        .expect("insert market curve")
        .insert(
            InflationCurve::builder("US-CPI")
                .series(
                    finstack_quant_core::market_data::scalars::InflationSeries::new(
                        "US-CPI-U",
                        "fixture=100",
                        false,
                        finstack_quant_core::currency::Currency::USD,
                        "first",
                    ),
                )
                .base_date(as_of)
                .day_count(DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
                .knots([(0.0, 300.0), (10.0, 360.0)])
                .build()
                .expect("projection"),
        )
        .expect("insert market curve");
    let swap = InflationSwap::example().expect("example");
    assert!(
        swap.pv_inflation_leg(&market, as_of).is_err(),
        "a past start fixing must not be replaced with the curve's base CPI"
    );
}

#[test]
fn m19_real_duration_requires_the_same_clean_quote_as_real_yield() {
    let mut bond = InflationLinkedBond::example().expect("example");
    bond.instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct = None;
    let error = bond
        .real_duration(date!(2025 - 01 - 15))
        .expect_err("real duration needs the clean quote");
    assert!(
        error
            .to_string()
            .contains("instrument_pricing_overrides.market_quotes.quoted_clean_price_pct")
    );
}

#[test]
fn b20_asian_cds_premiums_use_actual_360() {
    let registry = ConventionRegistry::try_global().expect("registry");
    for currency in [
        Currency::JPY,
        Currency::KRW,
        Currency::AUD,
        Currency::NZD,
        Currency::HKD,
        Currency::SGD,
    ] {
        let convention = registry
            .resolve_cds(&CdsConventionKey {
                currency,
                doc_clause: CdsDocClause::IsdaAs,
            })
            .expect("Asian CDS");
        assert_eq!(convention.day_count, DayCount::Act360, "{currency}");
    }
}

#[test]
fn b20_eurusd_mtm_convention_resets_the_usd_leg() {
    use finstack_quant_valuations::instruments::{NotionalExchange, ResettingSide};
    let convention = ConventionRegistry::try_global()
        .expect("registry")
        .require_xccy(&XccyConventionId::new("EUR/USD-XCCY"))
        .expect("EUR/USD");
    assert_eq!(
        convention.notional_exchange,
        NotionalExchange::MtmResetting {
            resetting_side: ResettingSide::Leg2
        }
    );
}

#[test]
fn m21_uk_inflation_uses_a_registered_london_calendar() {
    let convention = ConventionRegistry::try_global()
        .expect("registry")
        .require_inflation_swap(&InflationSwapConventionId::new("UK-RPI"))
        .expect("RPI");
    assert!(
        calendar_by_id_strict(&convention.calendar_id).is_ok(),
        "{}",
        convention.calendar_id
    );
}

#[test]
fn m23_repo_conveniences_require_explicit_conventions_for_any_currency() {
    use finstack_quant_valuations::instruments::rates::repo::CollateralSpec;
    let collateral = CollateralSpec::new("GILT", 100.0, "GILT-PRICE");
    let as_of = date!(2025 - 01 - 15);
    let term_repo = Repo::term(
        finstack_quant_valuations::instruments::rates::repo::TermRepoParams {
            id: "GBP-REPO".into(),
            cash_amount: Money::from((100_000_i64, Currency::GBP)),
            collateral: collateral.clone(),
            repo_rate: 0.05,
            start_date: as_of,
            maturity: date!(2025 - 01 - 22),
            haircut: 0.02,
            day_count: DayCount::Act365F,
            business_day_convention: finstack_quant_core::dates::BusinessDayConvention::Following,
            calendar_id: "gblo".into(),
            discount_curve_id: "GBP-OIS".into(),
        },
    )
    .expect("explicit GBP term repo should succeed without hidden currency defaults");
    // Explicit contract terms via the builder match the explicit TermRepoParams helper.
    let builder_repo = Repo::builder()
        .id("GBP-REPO".into())
        .cash_amount(Money::from((100_000_i64, Currency::GBP)))
        .collateral(collateral)
        .repo_rate(Decimal::new(5, 2))
        .start_date(as_of)
        .maturity(date!(2025 - 01 - 22))
        .day_count(DayCount::Act365F)
        .haircut(0.02)
        .business_day_convention(finstack_quant_core::dates::BusinessDayConvention::Following)
        .discount_curve_id("GBP-OIS".into())
        .calendar_id_opt(Some("gblo".into()))
        .build()
        .expect("builder GBP repo");
    assert_eq!(term_repo.day_count, builder_repo.day_count);
    assert_eq!(term_repo.calendar_id, builder_repo.calendar_id);
    assert_eq!(term_repo.haircut, builder_repo.haircut);
}

#[test]
fn b17_projected_inflation_uses_contract_month_interpolation_weights() {
    use finstack_quant_core::dates::DayCountContext;
    let as_of = date!(2025 - 01 - 15);
    let origin = date!(2024 - 10 - 01);
    let time = |date| {
        DayCount::Act365F
            .year_fraction(origin, date, DayCountContext::default())
            .expect("clock")
    };
    let market = MarketContext::new()
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(as_of)
                .knots([(0.0, 1.0), (5.0, 1.0)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("discount"),
        )
        .expect("insert market curve")
        .insert(
            InflationCurve::builder("US-CPI")
                .series(
                    finstack_quant_core::market_data::scalars::InflationSeries::new(
                        "US-CPI-U",
                        "fixture=100",
                        false,
                        finstack_quant_core::currency::Currency::USD,
                        "first",
                    ),
                )
                .base_date(origin)
                .day_count(DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
                .knots([
                    (0.0, 300.0),
                    (time(date!(2025 - 11 - 01)), 303.0),
                    (time(date!(2025 - 12 - 01)), 306.0),
                ])
                .build()
                .expect("projection"),
        )
        .expect("insert market curve")
        .insert_inflation_index(
            finstack_quant_valuations_test_support::inflation::simple_index(
                "US-CPI",
                as_of,
                300.0,
                Currency::USD,
            ),
        );
    let mut swap = InflationSwap::example().expect("example");
    swap.start_date = as_of;
    swap.maturity = date!(2026 - 02 - 16);
    swap.base_cpi = Some(300.0);
    swap.lag = Some(InflationLag::months(3));
    let actual = swap
        .pv_inflation_leg(&market, as_of)
        .expect("inflation PV")
        .amount();
    let expected = 15_357.142_857_142_857; // USD 1M, CPI 303–306 at 15/28 relative to 300.
    assert!((actual - expected).abs() < 1e-7, "{actual} vs {expected}");
}
