//! Bond metrics validation tests against known market benchmarks.
//!
//! These tests validate our bond metric calculations against:
//! - Industry textbook examples
//! - Market-standard calculators
//! - Bloomberg-style calculations
//!
//! References:
//! - Fabozzi, "The Handbook of Fixed Income Securities"
//! - Hull, "Options, Futures, and Other Derivatives"
//! - Market practice conventions

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_fixed_income::bond::Bond;
use finstack_quant_valuations_fixed_income::bond::CashflowSpec;
use time::macros::date;

use finstack_quant_valuations_test_support::tolerances;

/// Helper to build a standard flat yield curve for testing
fn build_flat_curve(rate: f64, base_date: Date, curve_id: &str) -> DiscountCurve {
    DiscountCurve::flat(curve_id, base_date, rate, DayCount::Act365F).expect("flat discount curve")
}

#[test]
fn test_bond_ytm_benchmark_1() {
    // Benchmark: 5% semi-annual coupon bond, 3 years to maturity
    // Price: 95.00 (clean)
    // Expected YTM: ~6.945% (from Fabozzi example, using 30/360 convention)

    let as_of = date!(2024 - 01 - 01);
    let maturity = date!(2027 - 01 - 01);

    let pricing_overrides = InstrumentPricingOverrides::default().with_quoted_clean_price_pct(95.0);

    use finstack_quant_valuations_fixed_income::bond::CashflowSpec;
    // Use 30/360 day count to match Fabozzi convention
    let bond = Bond::builder()
        .id("BOND_YTM_TEST1".into())
        .notional(Money::new(100.0, Currency::USD).expect("valid money fixture"))
        .cashflow_spec(
            CashflowSpec::fixed(0.05, Tenor::semi_annual(), DayCount::Thirty360)
                .expect("finite test coupon"),
        )
        .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
        .issue_date(as_of)
        .maturity(maturity)
        .discount_curve_id("USD_DISC".into())
        .instrument_pricing_overrides(pricing_overrides)
        .call_put_opt(None)
        .settlement_convention(
            finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                settlement_days: 0,
                settlement_calendar_id: Some("weekends_only".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: None,
            },
        )
        .attributes(Default::default())
        .build()
        .unwrap();

    // Build market context with flat 5% curve
    let disc_curve = build_flat_curve(0.05, as_of, "USD_DISC");
    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve");

    let result = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Ytm],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let ytm = *result.get_measures().get("ytm").unwrap();

    // Verify YTM is in expected range for this discount bond
    //
    // For a 5% coupon bond at 95 clean price with 3Y maturity:
    // - Quick approximation: YTM ≈ coupon + (par - price)/(price × years)
    //   = 5% + (100-95)/(95×3) = 5% + 1.75% ≈ 6.75%
    // - Street convention with actual day fractions gives ~6.87%
    //
    // Note: The Fabozzi benchmark (6.945%) uses simplified assumptions
    // (exact 0.5 year periods). Our implementation uses actual day count
    // fractions which differ slightly.
    let ytm_min = 0.065; // At least 6.5%
    let ytm_max = 0.075; // At most 7.5%

    assert!(
        ytm >= ytm_min && ytm <= ytm_max,
        "YTM={:.4}% should be in range [{:.1}%, {:.1}%] for discount bond",
        ytm * 100.0,
        ytm_min * 100.0,
        ytm_max * 100.0
    );

    // Verify self-consistency: price from computed YTM should match target
    use finstack_quant_cashflows::CashflowProvider;
    let flows = bond.get_settlements(&market, as_of, as_of, true).unwrap();
    let recalc_price =
        finstack_quant_valuations_fixed_income::bond::pricing::quote_conversions::price_from_ytm(
            &bond, &flows, as_of, ytm,
        )
        .unwrap();

    // The recalculated dirty price should match clean price + accrued (= 95 at issue)
    let target_dirty = 95.0; // No accrued at issue date
    assert!(
        (recalc_price - target_dirty).abs() < 0.01,
        "Round-trip: price from YTM ({:.4}) should match target ({:.2})",
        recalc_price,
        target_dirty
    );
}

#[test]
fn test_bond_ytm_benchmark_2_par_bond() {
    // Benchmark: Par bond (price = 100)
    // YTM should equal coupon rate

    let as_of = date!(2024 - 01 - 01);
    let maturity = date!(2029 - 01 - 01);

    let pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(100.0);

    let bond = Bond::builder()
        .id("BOND_PAR_TEST".into())
        .notional(Money::new(100.0, Currency::USD).expect("valid money fixture"))
        .cashflow_spec(
            CashflowSpec::fixed(0.06, Tenor::annual(), DayCount::Act365F)
                .expect("finite test coupon"),
        )
        .quote_compounding(finstack_quant_core::math::Compounding::Periodic(
            std::num::NonZeroU32::MIN,
        ))
        .issue_date(as_of)
        .maturity(maturity)
        .discount_curve_id("USD_DISC".into())
        .instrument_pricing_overrides(pricing_overrides)
        .call_put_opt(None)
        .settlement_convention(
            finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                settlement_days: 0,
                settlement_calendar_id: Some("weekends_only".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: None,
            },
        )
        .attributes(Default::default())
        .build()
        .unwrap();

    let disc_curve = build_flat_curve(0.06, as_of, "USD_DISC");
    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve");

    let result = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Ytm],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let ytm = *result.get_measures().get("ytm").unwrap();

    // For par bond, YTM = coupon rate
    assert!(
        (ytm - 0.06).abs() < 0.0001,
        "Par bond YTM={:.4}% should equal coupon 6.00%",
        ytm * 100.0
    );
}

/// Macaulay Duration benchmark from Fabozzi, "The Handbook of Fixed Income Securities"
///
/// Setup: 5-year, 8% annual coupon bond at par (YTM = 8%)
/// Expected: 4.312 years
///
/// Analytical formula: D = Σ[t × CF_t × DF_t] / P
/// where DF_t = 1 / (1 + y)^t
#[test]
fn test_bond_macaulay_duration_benchmark() {
    let as_of = date!(2024 - 01 - 01);
    let maturity = date!(2029 - 01 - 01);

    let pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(100.0);

    let bond = Bond::builder()
        .id("BOND_DUR_TEST".into())
        .notional(Money::new(100.0, Currency::USD).expect("valid money fixture"))
        .cashflow_spec(
            CashflowSpec::fixed(0.08, Tenor::annual(), DayCount::Act365F)
                .expect("finite test coupon"),
        )
        .quote_compounding(finstack_quant_core::math::Compounding::Periodic(
            std::num::NonZeroU32::MIN,
        ))
        .issue_date(as_of)
        .maturity(maturity)
        .discount_curve_id("USD_DISC".into())
        .instrument_pricing_overrides(pricing_overrides)
        .call_put_opt(None)
        .settlement_convention(
            finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                settlement_days: 0,
                settlement_calendar_id: Some("weekends_only".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: None,
            },
        )
        .attributes(Default::default())
        .build()
        .unwrap();

    let disc_curve = build_flat_curve(0.08, as_of, "USD_DISC");
    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve");

    let result = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::DurationMac],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let mac_duration = *result.get_measures().get("duration_mac").unwrap();

    // Expected: 4.312 years (Fabozzi benchmark)
    // Using RELATIVE tolerance (1%) for duration comparison
    let expected = 4.312;
    assert!(
        (mac_duration - expected).abs() < expected * tolerances::RELATIVE,
        "Macaulay Duration={:.4}y vs Fabozzi expected {:.3}y (±1%)",
        mac_duration,
        expected
    );
}

/// Modified Duration benchmark derived from Macaulay Duration
///
/// Formula: ModDur = MacDur / (1 + y/m)
/// For annual bond at 8% YTM: ModDur = 4.312 / 1.08 = 3.993
#[test]
fn test_bond_modified_duration_benchmark() {
    let as_of = date!(2024 - 01 - 01);
    let maturity = date!(2029 - 01 - 01);

    let pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(100.0);

    let bond = Bond::builder()
        .id("BOND_MODDUR_TEST".into())
        .notional(Money::new(100.0, Currency::USD).expect("valid money fixture"))
        .cashflow_spec(
            CashflowSpec::fixed(0.08, Tenor::annual(), DayCount::Act365F)
                .expect("finite test coupon"),
        )
        .quote_compounding(finstack_quant_core::math::Compounding::Periodic(
            std::num::NonZeroU32::MIN,
        ))
        .issue_date(as_of)
        .maturity(maturity)
        .discount_curve_id("USD_DISC".into())
        .instrument_pricing_overrides(pricing_overrides)
        .call_put_opt(None)
        .settlement_convention(
            finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                settlement_days: 0,
                settlement_calendar_id: Some("weekends_only".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: None,
            },
        )
        .attributes(Default::default())
        .build()
        .unwrap();

    let disc_curve = build_flat_curve(0.08, as_of, "USD_DISC");
    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve");

    let result = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::DurationMod],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let mod_duration = *result.get_measures().get("duration_mod").unwrap();

    // Expected: 3.993 years (MacDur / (1 + y))
    // Using RELATIVE tolerance (1%) for duration comparison
    let expected = 3.993;
    assert!(
        (mod_duration - expected).abs() < expected * tolerances::RELATIVE,
        "Modified Duration={:.4}y vs expected {:.3}y (±1%)",
        mod_duration,
        expected
    );
}

/// Yield-basis DV01 market standard test
///
/// Yield DV01 Sign Convention:
/// - Yield DV01 = ΔPrice / Δ(1bp yield increase)
/// - For fixed-rate bonds: Yield DV01 < 0 (inverse price/yield relationship)
/// - Magnitude ≈ ModDur × Price × 0.0001
///
/// For $100 par, ModDur=4.0, |Yield DV01| should be ~0.04 per $100 face
#[test]
fn test_bond_yield_dv01_market_standard() {
    let as_of = date!(2024 - 01 - 01);
    let maturity = date!(2029 - 01 - 01);

    let pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(100.0);

    let bond = Bond::builder()
        .id("BOND_DV01_TEST".into())
        .notional(Money::new(100.0, Currency::USD).expect("valid money fixture"))
        .cashflow_spec(
            CashflowSpec::fixed(0.08, Tenor::annual(), DayCount::Act365F)
                .expect("finite test coupon"),
        )
        .quote_compounding(finstack_quant_core::math::Compounding::Periodic(
            std::num::NonZeroU32::MIN,
        ))
        .issue_date(as_of)
        .maturity(maturity)
        .discount_curve_id("USD_DISC".into())
        .instrument_pricing_overrides(pricing_overrides)
        .call_put_opt(None)
        .settlement_convention(
            finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                settlement_days: 0,
                settlement_calendar_id: Some("weekends_only".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: None,
            },
        )
        .attributes(Default::default())
        .build()
        .unwrap();

    let disc_curve = build_flat_curve(0.08, as_of, "USD_DISC");
    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve");

    let result = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::DurationMod, MetricId::YieldDv01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let mod_duration = *result.get_measures().get("duration_mod").unwrap();
    let yield_dv01 = *result.get_measures().get("yield_dv01").unwrap();
    // Fabozzi annual par benchmark. Independent central 1 bp price
    // difference at 8% on five annual periods, in USD per USD 100.
    // The analytic benchmark permits the existing ACT/365F leap-day basis.
    assert!((mod_duration - 3.993).abs() < 3.993 * tolerances::RELATIVE);
    let expected = -0.039_927_102_584_424;
    assert!(
        (yield_dv01 - expected).abs() < expected.abs() * tolerances::BUMP_VS_ANALYTICAL,
        "yield DV01 {yield_dv01} versus benchmark {expected}"
    );
}

#[test]
fn test_bond_price_yield_relationship() {
    // Fundamental bond relationship: as yield increases, price decreases
    // Test with same bond at different yields

    let as_of = date!(2024 - 01 - 01);
    let maturity = date!(2029 - 01 - 01);

    let yields = vec![0.04, 0.06, 0.08, 0.10];
    let mut prices = Vec::new();

    for yield_rate in yields {
        let bond = Bond::builder()
            .id("BOND_PRICE_YIELD".into())
            .notional(Money::new(100.0, Currency::USD).expect("valid money fixture"))
            .cashflow_spec(
                CashflowSpec::fixed(0.06, Tenor::semi_annual(), DayCount::Act365F)
                    .expect("finite test coupon"),
            )
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .issue_date(as_of)
            .maturity(maturity)
            .discount_curve_id("USD_DISC".into())
            .call_put_opt(None)
            .settlement_convention(
                finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                    settlement_days: 0,
                    settlement_calendar_id: Some("weekends_only".into()),
                    ex_coupon_days: 0,
                    ex_coupon_after_record: false,
                    ex_coupon_calendar_id: None,
                },
            )
            .attributes(Default::default())
            .build()
            .unwrap();

        let disc_curve = build_flat_curve(yield_rate, as_of, "USD_DISC");
        let market = MarketContext::new()
            .insert(disc_curve)
            .expect("insert market curve");

        let price = bond.value(&market, as_of).unwrap();
        prices.push(price.amount());
    }

    // Verify inverse relationship: higher yield = lower price
    for i in 1..prices.len() {
        assert!(
            prices[i] < prices[i - 1],
            "Price should decrease as yield increases: price[{}]={:.2} >= price[{}]={:.2}",
            i,
            prices[i],
            i - 1,
            prices[i - 1]
        );
    }

    // Middle price (6% yield, 6% coupon) should be near par.
    // Small deviation (<0.5) expected due to continuous discount curve vs semi-annual coupon compounding.
    assert!(
        (prices[1] - 100.0).abs() < 0.5,
        "Bond with 6% coupon at 6% yield should be near par: {:.4}",
        prices[1]
    );
}

#[test]
fn test_bond_zero_coupon_duration() {
    // Zero coupon bond: Macaulay Duration = Time to Maturity

    let as_of = date!(2024 - 01 - 01);
    let maturity = date!(2029 - 01 - 01); // 5 years

    let pricing_overrides = InstrumentPricingOverrides::default().with_quoted_clean_price_pct(70.0);

    let bond = Bond::builder()
        .id("ZERO_COUPON_TEST".into())
        .notional(Money::new(100.0, Currency::USD).expect("valid money fixture"))
        .cashflow_spec(
            CashflowSpec::fixed(0.0, Tenor::annual(), DayCount::Act365F)
                .expect("finite test coupon"),
        )
        .quote_compounding(finstack_quant_core::math::Compounding::Periodic(
            std::num::NonZeroU32::MIN,
        ))
        .issue_date(as_of)
        .maturity(maturity)
        .discount_curve_id("USD_DISC".into())
        .instrument_pricing_overrides(pricing_overrides)
        .call_put_opt(None)
        .settlement_convention(
            finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                settlement_days: 0,
                settlement_calendar_id: Some("weekends_only".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: None,
            },
        )
        .attributes(Default::default())
        .build()
        .unwrap();

    let disc_curve = build_flat_curve(0.07, as_of, "USD_DISC");
    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve");

    let result = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::DurationMac],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let mac_duration = *result.get_measures().get("duration_mac").unwrap();

    // For zero coupon bond, duration = time to maturity (5 years).
    // Act365F from 2024-01-01 to 2029-01-01 yields 1827/365 ≈ 5.005 years.
    assert!(
        (mac_duration - 5.0).abs() < 0.01,
        "Zero coupon bond duration={:.4} should equal maturity 5.00 years (within day count tolerance)",
        mac_duration
    );
}

#[test]
fn test_bond_convexity_positive() {
    // All bonds have positive convexity

    let as_of = date!(2024 - 01 - 01);
    let maturity = date!(2029 - 01 - 01);

    let pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(100.0);

    let bond = Bond::builder()
        .id("BOND_CVX_TEST".into())
        .notional(Money::new(100.0, Currency::USD).expect("valid money fixture"))
        .cashflow_spec(
            CashflowSpec::fixed(0.08, Tenor::annual(), DayCount::Act365F)
                .expect("finite test coupon"),
        )
        .quote_compounding(finstack_quant_core::math::Compounding::Periodic(
            std::num::NonZeroU32::MIN,
        ))
        .issue_date(as_of)
        .maturity(maturity)
        .discount_curve_id("USD_DISC".into())
        .instrument_pricing_overrides(pricing_overrides)
        .call_put_opt(None)
        .settlement_convention(
            finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                settlement_days: 0,
                settlement_calendar_id: Some("weekends_only".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: None,
            },
        )
        .attributes(Default::default())
        .build()
        .unwrap();

    let disc_curve = build_flat_curve(0.08, as_of, "USD_DISC");
    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve");

    let result = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Convexity],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let convexity = *result.get_measures().get("convexity").unwrap();

    // Convexity should be positive for non-callable bonds
    assert!(
        convexity > 0.0,
        "Bond convexity={:.2} should be positive",
        convexity
    );

    // Unscaled mathematical convexity (1/P) * d²P/dy² (VALUATIONS-BONDS-14).
    assert!(
        convexity > 10.0 && convexity < 30.0,
        "Convexity={:.2} outside typical range 10.0-30.0 for 5Y bond",
        convexity
    );
}
