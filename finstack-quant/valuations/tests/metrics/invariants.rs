//! Invariant tests for financial metrics.
//!
//! These tests verify fundamental invariants that must hold across all market conditions:
//!
//! 1. **DV01 sum-to-parallel**: Sum of bucketed DV01 ≈ parallel DV01
//! 2. **MC determinism**: Fixed seed produces identical results with parallel on/off
//!
//! Uses proptest for property-based testing to discover edge cases.

use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::fixed_income::bond::{Bond, CashflowSpec};
use finstack_quant_valuations::metrics::{MetricContext, MetricId};

use proptest::prelude::*;
use proptest::test_runner::FileFailurePersistence::WithSource;
use serde_json::json;
use std::sync::Arc;
use time::macros::date;

/// Build a discount curve with a given flat rate.
fn build_discount_curve(rate: f64) -> DiscountCurve {
    let as_of = date!(2025 - 01 - 01);
    DiscountCurve::from_zero_rates(
        "USD-OIS",
        as_of,
        &[
            (0.0, rate),
            (1.0, rate),
            (2.0, rate),
            (5.0, rate),
            (10.0, rate),
            (20.0, rate),
            (30.0, rate),
        ],
        finstack_quant_core::math::Compounding::Continuous,
        DayCount::Act365F,
        finstack_quant_core::math::interp::InterpStyle::MonotoneConvex,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
    )
    .unwrap()
}

#[test]
fn bucketed_dv01_uses_configured_bucket_grid() {
    let as_of = date!(2025 - 01 - 01);
    let maturity = as_of.saturating_add(time::Duration::days(10 * 365));
    let bond = Bond::builder()
        .id("CUSTOM_DV01_GRID".into())
        .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(as_of)
        .maturity(maturity)
        .cashflow_spec(
            CashflowSpec::fixed(0.05, Tenor::semi_annual(), DayCount::Thirty360)
                .expect("finite test coupon"),
        )
        .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
        .discount_curve_id("USD-OIS".into())
        .build()
        .expect("bond");
    let market = MarketContext::new()
        .insert(build_discount_curve(0.04))
        .expect("insert market curve");
    let pv = bond.value(&market, as_of).expect("pv");
    let mut cfg = FinstackConfig::default();
    cfg.extensions
        .insert(
            "valuations.sensitivities.v1",
            json!({"dv01_buckets_years": [4.0, 6.0]}),
        )
        .expect("valid extension key");

    let mut context =
        MetricContext::new(Arc::new(bond), Arc::new(market), as_of, pv, Arc::new(cfg));
    finstack_quant_valuations::pricer::STANDARD
        .metrics()
        .compute(&[MetricId::BucketedDv01], &mut context)
        .expect("bucketed dv01");

    let keys: Vec<&str> = context.computed.keys().map(MetricId::as_str).collect();
    assert!(
        keys.contains(&"bucketed_dv01::USD-OIS::4y")
            && keys.contains(&"bucketed_dv01::USD-OIS::6y"),
        "custom DV01 buckets missing from computed keys: {keys:?}"
    );
    assert!(
        !keys.contains(&"bucketed_dv01::USD-OIS::5y"),
        "standard bucket leaked despite custom grid: {keys:?}"
    );
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 20,
        ..ProptestConfig::with_failure_persistence(WithSource("proptest-regressions"))
    })]

    /// Property: Sum of bucketed DV01 should equal parallel DV01 within tight tolerance.
    ///
    /// The triangular key-rate method partitions the rate sensitivity across buckets
    /// such that the sum equals the parallel sensitivity. This invariant should hold
    /// for any valid bond configuration and market conditions.
    #[test]
    fn prop_bucketed_dv01_sums_to_parallel(
        coupon_rate in 0.01f64..0.08f64,
        notional in 1_000_000.0f64..50_000_000.0f64,
        maturity_years in 2u32..20u32,
        flat_rate in 0.01f64..0.08f64,
    ) {
        let as_of = date!(2025 - 01 - 01);
        let issue = as_of;
        let maturity = as_of.saturating_add(time::Duration::days(i64::from(maturity_years) * 365));

        // Build bond
        let bond = Bond::builder()
            .id("PROP_DV01_TEST".into())
            .notional(Money::new(notional, Currency::USD).expect("valid money fixture"))
            .issue_date(issue)
            .maturity(maturity)
            .cashflow_spec(CashflowSpec::fixed(
                coupon_rate,
                Tenor::semi_annual(),
                DayCount::Thirty360,
            ).expect("finite test coupon"))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .build()
            .expect("Bond construction should succeed");

        // Build market
        let disc = build_discount_curve(flat_rate);
        let market = MarketContext::new().insert(disc).expect("insert market curve");

        // Compute metrics
        let metrics = vec![MetricId::Dv01, MetricId::BucketedDv01];
        let registry = finstack_quant_valuations::pricer::STANDARD.metrics();
        let pv = bond.value(&market, as_of).expect("Bond valuation should succeed");

        let mut context = MetricContext::new(
            Arc::new(bond),
            Arc::new(market),
            as_of,
            pv,
            MetricContext::default_config(),
        );

        let results = registry.compute(&metrics, &mut context).expect("Metrics should compute");

        let parallel_dv01 = results[&MetricId::Dv01];
        let bucketed = results[&MetricId::BucketedDv01];
        for key in ["bucketed_dv01::USD-OIS::1y", "bucketed_dv01::USD-OIS::5y"] {
            prop_assert!(
                context.computed.iter().any(|(id, value)| id.as_str() == key && value.is_finite()),
                "Missing or invalid {}", key
            );
        }
        let series: Vec<f64> = context
            .computed
            .iter()
            .filter(|(id, _)| id.as_str().starts_with("bucketed_dv01::USD-OIS::"))
            .map(|(_, value)| *value)
            .collect();
        prop_assert!(!series.is_empty(), "Expected bucketed DV01 entries");
        let sum_bucketed: f64 = series.iter().sum();
        prop_assert!(
            (sum_bucketed - bucketed).abs() <= 1e-8 * sum_bucketed.abs().max(1.0),
            "Per-bucket sum {sum_bucketed} should match scalar BucketedDv01 {bucketed}"
        );
        prop_assert!(parallel_dv01 < 0.0);
        prop_assert!(
            (sum_bucketed - parallel_dv01).abs() < 0.001 * parallel_dv01.abs(),
            "Bucketed DV01 sum {sum_bucketed} should match parallel {parallel_dv01} within 0.1%"
        );
    }

    /// Property: Both bucketed and parallel DV01 should be negative for long bond positions.
    ///
    /// A long bond position loses value when rates rise (parallel bump is +1bp),
    /// so DV01 should be negative.
    #[test]
    fn prop_dv01_sign_negative_for_long_bond(
        coupon_rate in 0.02f64..0.06f64,
        maturity_years in 3u32..15u32,
        flat_rate in 0.02f64..0.06f64,
    ) {
        let as_of = date!(2025 - 01 - 01);
        let issue = as_of;
        let maturity = as_of.saturating_add(time::Duration::days(i64::from(maturity_years) * 365));

        // Build bond with $10M notional for significant DV01
        let bond = Bond::builder()
            .id("PROP_SIGN_TEST".into())
            .notional(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
            .issue_date(issue)
            .maturity(maturity)
            .cashflow_spec(CashflowSpec::fixed(
                coupon_rate,
                Tenor::semi_annual(),
                DayCount::Thirty360,
            ).expect("finite test coupon"))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .build()
            .expect("Bond construction should succeed");

        let disc = build_discount_curve(flat_rate);
        let market = MarketContext::new().insert(disc).expect("insert market curve");

        let metrics = vec![MetricId::Dv01];
        let registry = finstack_quant_valuations::pricer::STANDARD.metrics();
        let pv = bond.value(&market, as_of).expect("Bond valuation should succeed");

        let mut context = MetricContext::new(
            Arc::new(bond),
            Arc::new(market),
            as_of,
            pv,
            MetricContext::default_config(),
        );

        let results = registry.compute(&metrics, &mut context).expect("Metrics should compute");
        let dv01 = results.get(&MetricId::Dv01).copied().expect("requested metric is required");

        // DV01 should be negative for long bond
        prop_assert!(
            dv01 < 0.0,
            "DV01 ({:.4}) should be negative for long bond position",
            dv01
        );
    }
}

mod mc_invariants {
    //! Monte Carlo determinism invariants.
    //!
    //! Tests that MC pricing produces identical results with the same seed
    //! across multiple runs. This is critical for reproducibility.

    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
    };
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_models::monte_carlo::payoff::asian::AveragingMethod;
    use finstack_quant_models::types::OptionType;
    use finstack_quant_valuations::instruments::Instrument;
    use finstack_quant_valuations::instruments::exotics::asian_option::AsianOption;
    use time::macros::date;

    fn create_mc_market(spot: f64, vol: f64, rate: f64) -> MarketContext {
        let as_of = date!(2024 - 01 - 01);

        let disc = DiscountCurve::from_zero_rates(
            "USD-OIS",
            as_of,
            &[(0.0, rate), (1.0, rate), (2.0, rate)],
            finstack_quant_core::math::Compounding::Continuous,
            DayCount::Act365F,
            finstack_quant_core::math::interp::InterpStyle::MonotoneConvex,
            finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
        )
        .unwrap();

        let vol_surface = VolSurface::builder("SPOT_VOL")
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .expiries(&[0.5, 1.0, 2.0])
            .secondary_values(&[80.0, 100.0, 120.0])
            .row(&[vol, vol, vol])
            .row(&[vol, vol, vol])
            .row(&[vol, vol, vol])
            .build()
            .unwrap();

        MarketContext::new()
            .insert(disc)
            .expect("insert market curve")
            .insert_surface(vol_surface)
            .insert_price("SPOT", MarketScalar::unitless(spot).expect("valid scalar"))
    }

    /// Test that MC pricing with the same seed produces identical results.
    ///
    /// This is the core determinism invariant: given the same inputs and seed,
    /// MC pricing should produce bit-exact identical results across runs.
    #[test]
    fn test_mc_same_seed_determinism() {
        let as_of = date!(2024 - 01 - 01);
        let expiry = date!(2025 - 01 - 01);

        let option = AsianOption {
            id: "MC_SEED_DETERMINISM".into(),
            underlying_ticker: "SPOT".to_string(),
            spot_id: "SPOT".into(),
            strike: 100.0,
            option_type: OptionType::Call,
            expiry,
            quantity: 1.0,
            currency: Currency::USD,
            averaging_method: AveragingMethod::Arithmetic,
            fixing_dates: vec![date!(2024 - 07 - 01), date!(2025 - 01 - 01)],
            day_count: DayCount::Act365F,
            discount_curve_id: "USD-OIS".into(),
            vol_surface_id: "SPOT_VOL".into(),
            div_yield_id: None,
            instrument_pricing_overrides: Default::default(),
            metric_pricing_overrides: Default::default(),
            scenario_pricing_overrides: Default::default(),
            attributes: Default::default(),
            past_fixings: vec![],
        };

        let market = create_mc_market(100.0, 0.25, 0.05);

        // Price multiple times with same seed
        let mut prices = Vec::with_capacity(5);
        for _ in 0..5 {
            let pv = option.value(&market, as_of).expect("Option should price");
            prices.push(pv.amount());
        }

        // All prices should be identical (bit-exact)
        let first = prices[0];
        for (i, &price) in prices.iter().enumerate() {
            assert_eq!(
                price, first,
                "Run {} produced different price ({}) than first run ({})",
                i, price, first
            );
        }
    }

    /// Test MC determinism with different market conditions.
    ///
    /// Verify that the determinism invariant holds across various market
    /// conditions (different spots, vols, rates).
    #[test]
    fn test_mc_determinism_various_markets() {
        let as_of = date!(2024 - 01 - 01);
        let expiry = date!(2025 - 01 - 01);

        let option = AsianOption {
            id: "MC_VARIOUS_MARKETS".into(),
            underlying_ticker: "SPOT".to_string(),
            spot_id: "SPOT".into(),
            strike: 100.0,
            option_type: OptionType::Call,
            expiry,
            quantity: 1.0,
            currency: Currency::USD,
            averaging_method: AveragingMethod::Arithmetic,
            fixing_dates: vec![date!(2024 - 07 - 01), date!(2025 - 01 - 01)],
            day_count: DayCount::Act365F,
            discount_curve_id: "USD-OIS".into(),
            vol_surface_id: "SPOT_VOL".into(),
            div_yield_id: None,
            instrument_pricing_overrides: Default::default(),
            metric_pricing_overrides: Default::default(),
            scenario_pricing_overrides: Default::default(),
            attributes: Default::default(),
            past_fixings: vec![],
        };

        // Test with different market conditions
        let test_cases = [
            (90.0, 0.20, 0.03),  // Lower spot, lower vol, lower rate
            (100.0, 0.25, 0.05), // Base case
            (110.0, 0.30, 0.07), // Higher spot, higher vol, higher rate
        ];

        for (spot, vol, rate) in test_cases {
            let market = create_mc_market(spot, vol, rate);

            // Price twice and verify identical
            let pv1 = option
                .value(&market, as_of)
                .expect("First pricing should succeed");
            let pv2 = option
                .value(&market, as_of)
                .expect("Second pricing should succeed");

            assert_eq!(
                pv1.amount(),
                pv2.amount(),
                "Spot={}, Vol={}, Rate={}: prices should be identical ({} vs {})",
                spot,
                vol,
                rate,
                pv1.amount(),
                pv2.amount()
            );
        }
    }
}

/// Property tests for CDS pricing invariants.
mod cds_invariants {
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{DateExt, DayCount};
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
    use finstack_quant_core::money::Money;
    use finstack_quant_valuations::instruments::Instrument;
    use finstack_quant_valuations::metrics::MetricId;

    use proptest::prelude::*;
    use proptest::test_runner::FileFailurePersistence::WithSource;
    use time::macros::date;

    /// Build a discount + hazard curve pair. `recovery` sets the hazard
    /// curve's bootstrap recovery; callers must pass the same recovery the
    /// CDS trade uses, since the ISDA recovery-consistency guard requires the
    /// same R in both legs.
    fn build_test_curves(
        flat_rate: f64,
        hazard_rate: f64,
        recovery: f64,
    ) -> (DiscountCurve, HazardCurve) {
        let as_of = date!(2025 - 01 - 01);

        let disc = DiscountCurve::from_zero_rates(
            "USD-OIS",
            as_of,
            &[
                (0.0, flat_rate),
                (1.0, flat_rate),
                (5.0, flat_rate),
                (10.0, flat_rate),
            ],
            finstack_quant_core::math::Compounding::Continuous,
            DayCount::Act365F,
            finstack_quant_core::math::interp::InterpStyle::MonotoneConvex,
            finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
        )
        .unwrap();

        let hazard = HazardCurve::builder("TEST-CREDIT")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .recovery_rate(recovery)
            .knots(vec![
                (1.0, hazard_rate),
                (5.0, hazard_rate),
                (10.0, hazard_rate),
            ])
            .build()
            .unwrap();

        (disc, hazard)
    }

    fn metric_value(
        cds: &finstack_quant_valuations::instruments::credit_derivatives::cds::CreditDefaultSwap,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
        metric: MetricId,
    ) -> f64 {
        let result = cds
            .price_with_metrics(
                market,
                as_of,
                std::slice::from_ref(&metric),
                finstack_quant_valuations::instruments::PricingOptions::default(),
            )
            .expect("metric should compute");
        result.get_measures()[&metric]
    }

    proptest! {
        #![proptest_config(ProptestConfig {
            cases: 15,
            ..ProptestConfig::with_failure_persistence(WithSource("proptest-regressions"))
        })]

        /// Property: Par spread roundtrip should be idempotent.
        ///
        /// Given a CDS with spread S and hazard curve H:
        /// 1. Compute par spread P from H
        /// 2. P should be close to the input spread when hazard is calibrated
        ///
        /// Note: We test that par spread calculation is stable, not exact roundtrip
        /// since we don't have a hazard calibration step here.
        #[test]
        fn prop_par_spread_is_positive_for_positive_hazard(
            spread_bp in 50.0f64..500.0f64,
            recovery in 0.2f64..0.6f64,
            hazard_rate in 0.005f64..0.05f64,
        ) {
            let as_of = date!(2025 - 01 - 01);
            let maturity = as_of.add_months(60).expect("valid date shift"); // 5Y CDS
            // Build the hazard curve at the trade recovery so the ISDA
            // recovery-consistency guard (same R in both legs) is satisfied.
            let (disc, hazard) = build_test_curves(0.04, hazard_rate, recovery);

            let cds = crate::metrics::credit_support::cds_buy_protection(
                "PROP_PAR_TEST",
                Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
                spread_bp,
                as_of,
                maturity,
                "USD-OIS",
                "TEST-CREDIT",
            ).expect("CDS construction should succeed");

            // Set the contractual recovery to the observed market recovery.
            let mut cds_with_recovery = cds;
            cds_with_recovery.protection_leg.recovery_rate = recovery;

            let market = MarketContext::new()
                .insert(disc).expect("insert market curve")
                .insert(hazard).expect("insert market curve");
            let ps = metric_value(&cds_with_recovery, &market, as_of, MetricId::ParSpread);
            prop_assert!(
                ps > 0.0,
                "Par spread ({:.2} bp) should be positive for hazard rate {:.4}",
                ps,
                hazard_rate
            );
        }

        /// Property: Protection leg PV decreases with higher recovery rate.
        ///
        /// Higher recovery means smaller loss-given-default (LGD = 1 - R), so
        /// the expected protection payout is lower.
        #[test]
        fn prop_protection_leg_decreases_with_recovery(
            hazard_rate in 0.01f64..0.03f64,
        ) {
            let as_of = date!(2025 - 01 - 01);
            let maturity = as_of.add_months(60).expect("valid date shift");

            let cds_low_recovery = crate::metrics::credit_support::cds_buy_protection(
                "PROP_RECOVERY_LOW",
                Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
                100.0,
                as_of,
                maturity,
                "USD-OIS",
                "TEST-CREDIT",
            ).expect("CDS construction should succeed");

            let mut cds_high_recovery = cds_low_recovery.clone();
            cds_high_recovery.id = "PROP_RECOVERY_HIGH".into();

            // Set different recovery rates
            let mut cds_low = cds_low_recovery;
            cds_low.protection_leg.recovery_rate = 0.30; // Low recovery = high LGD
            cds_high_recovery.protection_leg.recovery_rate = 0.50; // High recovery = low LGD

            // Each trade needs a hazard curve whose bootstrap recovery matches
            // its own recovery (ISDA same-R-in-both-legs guard). The λ knots
            // are identical across both curves, so the protection-leg PVs are
            // directly comparable.
            let (disc_low, hazard_low) = build_test_curves(0.04, hazard_rate, 0.30);
            let market_low = MarketContext::new()
                .insert(disc_low).expect("insert market curve")
                .insert(hazard_low).expect("insert market curve");
            let (disc_high, hazard_high) = build_test_curves(0.04, hazard_rate, 0.50);
            let market_high = MarketContext::new()
                .insert(disc_high).expect("insert market curve")
                .insert(hazard_high).expect("insert market curve");
            let prot_low = metric_value(&cds_low, &market_low, as_of, MetricId::ProtectionLegPv);
            let prot_high =
                metric_value(&cds_high_recovery, &market_high, as_of, MetricId::ProtectionLegPv);

            // Higher recovery = lower protection PV (smaller payout)
            prop_assert!(
                prot_low > prot_high,
                "Protection PV with low recovery ({:.2}) should exceed high recovery ({:.2})",
                prot_low, prot_high
            );
        }
    }
}

fn build_cds_market(flat_rate: f64, spread_bp: f64) -> MarketContext {
    let as_of = date!(2025 - 01 - 01);

    let disc = DiscountCurve::from_zero_rates(
        "USD-OIS",
        as_of,
        &[
            (0.0, flat_rate),
            (1.0, flat_rate),
            (5.0, flat_rate),
            (10.0, flat_rate),
            (30.0, flat_rate),
        ],
        finstack_quant_core::math::Compounding::Continuous,
        DayCount::Act365F,
        finstack_quant_core::math::interp::InterpStyle::MonotoneConvex,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
    )
    .unwrap();

    let source = MarketContext::new()
        .insert(disc)
        .expect("insert market curve");
    let hazard = crate::metrics::credit_support::calibrated_hazard_curve_with_pillars(
        &source,
        as_of,
        "TEST-CREDIT",
        "TEST-CREDIT",
        "USD-OIS",
        &[
            (365, spread_bp),
            (3 * 365, spread_bp),
            (5 * 365, spread_bp),
            (10 * 365, spread_bp),
        ],
    )
    .expect("hazard calibration should succeed");

    source.insert(hazard).expect("insert market curve")
}

/// Property tests for bucketed CS01 invariants.
mod cs01_invariants {
    use super::build_cds_market;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::DateExt;
    use finstack_quant_core::money::Money;

    use finstack_quant_valuations::instruments::Instrument;
    use finstack_quant_valuations::metrics::MetricId;
    use proptest::prelude::*;
    use proptest::test_runner::FileFailurePersistence::WithSource;
    use time::macros::date;

    proptest! {
        #![proptest_config(ProptestConfig {
            cases: 10,
            ..ProptestConfig::with_failure_persistence(WithSource("proptest-regressions"))
        })]

        /// Property: CS01 should be positive for protection buyer.
        ///
        /// A protection buyer benefits from spread widening (pays fixed, receives
        /// more valuable protection). Thus CS01 (dPV/dSpread) should be positive.
        #[test]
        fn prop_cs01_positive_for_protection_buyer(
            spread_bp in 50.0f64..300.0f64,
            quote_bp in 60.0f64..180.0f64,
        ) {
            let as_of = date!(2025 - 01 - 01);
            let maturity = as_of.add_months(60).expect("valid date shift");

            let cds = crate::metrics::credit_support::cds_buy_protection(
                "PROP_CS01_TEST",
                Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
                spread_bp,
                as_of,
                maturity,
                "USD-OIS",
                "TEST-CREDIT",
            ).expect("CDS construction should succeed");

            let market = build_cds_market(0.04, quote_bp);
            let results = cds.price_with_metrics(
                &market,
                as_of,
                &[MetricId::Cs01],
                crate::metrics::credit_support::pricing_options(),
            ).expect("Metrics should compute");
            let cs01 = results.get_measures()
                .get(&MetricId::Cs01)
                .copied()
                .expect("requested metric is required");

            // CS01 should be positive for protection buyer
            // (spread widening increases protection value)
            prop_assert!(
                cs01 > 0.0,
                "CS01 ({:.4}) should be positive for protection buyer",
                cs01
            );
        }
    }
}

/// Tests that CS-Gamma is the second derivative of PV w.r.t. par-spread shifts,
/// consistent with CS01 = first derivative (both use par-spread re-bootstrapping).
#[cfg(test)]
mod cs_gamma_consistency {
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{DateExt, DayCount};
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
    use finstack_quant_core::money::Money;

    use finstack_quant_valuations::instruments::Instrument;
    use finstack_quant_valuations::metrics::{MetricContext, MetricId};
    use std::sync::Arc;
    use time::macros::date;

    fn compute_metric_error(
        cds: &finstack_quant_valuations::instruments::credit_derivatives::cds::CreditDefaultSwap,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
        metric: MetricId,
    ) -> String {
        let pv = cds
            .value(market, as_of)
            .expect("CDS valuation should succeed");
        let registry = finstack_quant_valuations::pricer::STANDARD.metrics();
        let mut context = MetricContext::new(
            Arc::new(cds.clone()),
            Arc::new(market.clone()),
            as_of,
            pv,
            MetricContext::default_config(),
        );
        registry
            .compute(std::slice::from_ref(&metric), &mut context)
            .expect_err("standard spread risk requires quote-space replay")
            .to_string()
    }

    /// Standard CS-Gamma requires quote-space replay on HazardCurve.
    #[test]
    fn cs_gamma_requires_replay_recipe_without_par_spreads() {
        let as_of = date!(2025 - 01 - 01);
        let maturity = as_of.add_months(60).expect("valid date shift"); // 5Y CDS

        let cds = crate::metrics::credit_support::cds_buy_protection(
            "CS_GAMMA_FALLBACK",
            Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
            200.0,
            as_of,
            maturity,
            "USD-OIS",
            "TEST-CREDIT-NOPAR",
        )
        .expect("CDS construction should succeed");

        // A directly specified hazard curve has no lossless quote replay recipe,
        // so standard CS-Gamma must reject it instead of changing risk units.
        let disc = DiscountCurve::from_zero_rates(
            "USD-OIS",
            as_of,
            &[(0.0, 0.04), (1.0, 0.04), (5.0, 0.04), (10.0, 0.04)],
            finstack_quant_core::math::Compounding::Continuous,
            DayCount::Act365F,
            finstack_quant_core::math::interp::InterpStyle::MonotoneConvex,
            finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
        )
        .unwrap();
        let hazard_no_par = HazardCurve::builder("TEST-CREDIT-NOPAR")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .recovery_rate(0.40)
            .knots(vec![(1.0, 0.025), (5.0, 0.035), (10.0, 0.045)])
            // Intentionally no replay recipe.
            .build()
            .unwrap();

        let market = MarketContext::new()
            .insert(disc)
            .expect("insert market curve")
            .insert(hazard_no_par)
            .expect("insert market curve");
        let error = compute_metric_error(&cds, &market, as_of, MetricId::SpreadGamma);
        assert!(error.contains("calibration recipe"));
    }
}

/// Tests for bucketed CS01 sum invariants.
#[cfg(test)]
mod bucketed_cs01_invariants {
    use super::build_cds_market;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::DateExt;
    use finstack_quant_core::money::Money;

    use finstack_quant_valuations::instruments::Instrument;
    use finstack_quant_valuations::metrics::MetricId;
    use time::macros::date;

    /// Test that bucketed CS01 values are consistent with parallel CS01.
    ///
    /// For a 5Y CDS, the bucketed CS01 should show sensitivity concentrated
    /// in the 5Y bucket region. The buckets should have the same sign as
    /// parallel CS01 (positive for protection buyer).
    #[test]
    fn test_bucketed_cs01_consistency() {
        let as_of = date!(2025 - 01 - 01);
        let maturity = as_of.add_months(60).expect("valid date shift"); // 5Y CDS

        let cds = crate::metrics::credit_support::cds_buy_protection(
            "CS01_BUCKET_TEST",
            Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
            100.0,
            as_of,
            maturity,
            "USD-OIS",
            "TEST-CREDIT",
        )
        .expect("CDS construction should succeed");

        let market = build_cds_market(0.04, 120.0);
        let results = cds
            .price_with_metrics(
                &market,
                as_of,
                &[MetricId::Cs01, MetricId::BucketedCs01],
                crate::metrics::credit_support::pricing_options(),
            )
            .expect("Metrics should compute");
        let parallel_cs01 = results
            .get_measures()
            .get(&MetricId::Cs01)
            .copied()
            .expect("requested metric is required");

        // Parallel CS01 should be positive for protection buyer
        assert!(
            parallel_cs01 > 0.0,
            "Parallel CS01 ({:.4}) should be positive for protection buyer",
            parallel_cs01
        );

        // Check bucketed CS01 properties
        let series: Vec<_> = results
            .get_measures()
            .iter()
            .filter(|(id, _)| id.as_str().starts_with("bucketed_cs01::TEST-CREDIT::"))
            .collect();
        let non_zero_count = series.iter().filter(|(_, value)| value.abs() > 1.0).count();
        assert!(
            non_zero_count > 0,
            "Bucketed CS01 should have at least one non-zero bucket"
        );

        assert_eq!(series.len(), 4, "one bucket per calibration quote");
        let series_sum: f64 = series.iter().map(|(_, value)| **value).sum();
        let bucket_sum = results.get_measures()[&MetricId::BucketedCs01];
        assert!(
            (series_sum - bucket_sum).abs() <= 1e-8 * series_sum.abs().max(1.0),
            "Per-bucket CS01 sum ({series_sum}) should match scalar BucketedCs01 ({bucket_sum})"
        );
        // Independent secant fit to the four 120 bp quotes at each +/-1 bp
        // shock. 12-point Gauss-Legendre coupon integration with ACT/365F
        // discounting, USD per bp to one cent for bootstrap residuals.
        assert!((parallel_cs01 - 4_322.891_158_33).abs() < 0.01);
        assert!((bucket_sum - 4_322.890_699_08).abs() < 0.01);
        let tolerance = 0.02 * parallel_cs01.abs().max(1.0);
        assert!(
            (bucket_sum - parallel_cs01).abs() <= tolerance,
            "Bucketed quote CS01 should reconcile with parallel CS01: sum={bucket_sum}, \
             parallel={parallel_cs01}, tolerance={tolerance}"
        );
    }
}

#[cfg(test)]
mod additional_invariants {
    //! Additional invariant tests that don't use proptest.

    use super::*;

    /// Bucketed DV01 should sum to parallel for a range of maturities.
    #[test]
    fn test_dv01_sum_invariant_across_maturities() {
        let as_of = date!(2025 - 01 - 01);
        let disc = build_discount_curve(0.04);
        let market = MarketContext::new()
            .insert(disc)
            .expect("insert market curve");
        let registry = finstack_quant_valuations::pricer::STANDARD.metrics();

        for years in [2, 5, 10, 15, 20] {
            let maturity = as_of.saturating_add(time::Duration::days(i64::from(years) * 365));

            let bond = Bond::builder()
                .id(format!("MATURITY_{}Y", years).into())
                .notional(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
                .issue_date(as_of)
                .maturity(maturity)
                .cashflow_spec(
                    CashflowSpec::fixed(0.04, Tenor::semi_annual(), DayCount::Thirty360)
                        .expect("finite test coupon"),
                )
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .build()
                .expect("Bond construction should succeed");

            let metrics = vec![MetricId::Dv01, MetricId::BucketedDv01];
            let pv = bond
                .value(&market, as_of)
                .expect("Valuation should succeed");

            let mut context = MetricContext::new(
                Arc::new(bond),
                Arc::new(market.clone()),
                as_of,
                pv,
                MetricContext::default_config(),
            );

            let results = registry
                .compute(&metrics, &mut context)
                .expect("Metrics should compute");
            let parallel_dv01 = results[&MetricId::Dv01];
            let bucketed = results[&MetricId::BucketedDv01];
            for key in ["bucketed_dv01::USD-OIS::1y", "bucketed_dv01::USD-OIS::5y"] {
                assert!(
                    context
                        .computed
                        .iter()
                        .any(|(id, value)| id.as_str() == key && value.is_finite()),
                    "Missing or invalid {key}"
                );
            }
            let sum_bucketed: f64 = context
                .computed
                .iter()
                .filter(|(id, _)| id.as_str().starts_with("bucketed_dv01::USD-OIS::"))
                .map(|(_, value)| *value)
                .sum();
            assert!(
                (sum_bucketed - bucketed).abs() <= 1e-8 * sum_bucketed.abs().max(1.0),
                "{years}Y per-bucket sum {sum_bucketed} vs scalar {bucketed}"
            );
            assert!(parallel_dv01 < 0.0);
            assert!(
                (sum_bucketed - parallel_dv01).abs() < 0.001 * parallel_dv01.abs(),
                "{years}Y bond bucketed sum {sum_bucketed} vs parallel {parallel_dv01}"
            );
        }
    }
}
