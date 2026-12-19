//! Tests for Tsiveriotis-Zhang credit/equity decomposition.
//!
//! Exercises the code path where `credit_curve_id` is set to a separate curve
//! with meaningful credit spread. These tests verify that:
//! - Wider credit spreads lower the bond floor (cash component discounted at risky rate)
//! - The equity component is still discounted at risk-free (conversion value preserved)
//! - CS01 is non-zero when a credit curve is present
//! - DV01 and CS01 are distinct (one bumps risk-free, the other bumps credit)

use super::fixtures::*;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::fixed_income::convertible::price_convertible_bond;
use finstack_quant_valuations::metrics::MetricId;

fn calibrated_credit_market() -> finstack_quant_core::market_data::context::MarketContext {
    let market = create_market_context();
    let hazard = crate::instruments::test_support::credit::calibrated_hazard_curve(
        &market,
        dates::base_date(),
        "USD-CREDIT",
        "ISSUER",
        "USD-OIS",
    )
    .expect("replayable credit curve");
    market.insert(hazard).expect("insert market curve")
}

#[test]
fn cs01_rejects_a_materialized_hazard_without_quote_replay() {
    let bond = create_convertible_with_credit();
    let market = create_market_context_with_credit(200.0);
    let error = bond
        .price_with_metrics(
            &market,
            dates::base_date(),
            &[MetricId::Cs01],
            crate::instruments::test_support::credit::pricing_options(),
        )
        .expect_err("quote-space CS01 requires replay inputs");
    assert!(
        error.to_string().contains("lossless calibration recipe"),
        "{error}"
    );
}

#[test]
fn test_credit_spread_reduces_price() {
    let bond = create_convertible_with_credit();
    let bond_no_credit = create_standard_convertible();

    // Same market but the credit bond uses a separate, wider credit curve
    let market_with_credit = create_market_context_with_credit(200.0); // 200bp spread

    let price_with_credit = price_convertible_bond(&bond, &market_with_credit, dates::base_date())
        .expect("should price with credit curve");
    let price_no_credit =
        price_convertible_bond(&bond_no_credit, &market_with_credit, dates::base_date())
            .expect("should price without credit curve");

    // With credit spread, the cash component is discounted more aggressively,
    // so total price should be lower (OTM convertibles affected most).
    // For ITM (spot=150, conv_value=1500 >> par), the effect is smaller since
    // the equity component dominates. But the bond floor component is reduced.
    assert!(
        price_with_credit.amount() < price_no_credit.amount(),
        "Credit spread should reduce price: with_credit={}, no_credit={}",
        price_with_credit.amount(),
        price_no_credit.amount()
    );
}

#[test]
fn test_wider_credit_spread_reduces_price_further() {
    let bond = create_convertible_with_credit();

    let market_100bp = create_market_context_with_credit(100.0);
    let market_300bp = create_market_context_with_credit(300.0);

    let price_100bp = price_convertible_bond(&bond, &market_100bp, dates::base_date())
        .expect("should price at 100bp spread");
    let price_300bp = price_convertible_bond(&bond, &market_300bp, dates::base_date())
        .expect("should price at 300bp spread");

    assert!(
        price_300bp.amount() < price_100bp.amount(),
        "Wider spread should reduce price: 300bp={}, 100bp={}",
        price_300bp.amount(),
        price_100bp.amount()
    );
}

#[test]
fn test_credit_spread_effect_larger_for_otm() {
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::term_structures::HazardCurve;

    let as_of = dates::base_date();
    let risk_free = create_standard_convertible();
    let defaultable = create_convertible_with_credit();

    // Independent 200-step CRR reference, USD per bond. The stock jumps to
    // zero on default. Both cases use the same linear discount factors,
    // ACT/365F semiannual coupons, 25% volatility and 2% dividend yield.
    // The 200 bp hazard reduces the OTM price by about 7.8%, the ITM by 2%.
    for (spot, expected_base, expected_credit) in [
        (50.0, 1_123.084_190_060_667_7, 1_035.288_752_124_123_7),
        (150.0, 1_664.721_514_319_726_8, 1_631.061_547_693_583_9),
    ] {
        let market = create_market_context_with_params(
            spot,
            market_params::VOL_STANDARD,
            market_params::DIV_YIELD,
        )
        .insert(
            HazardCurve::flat("USD-CREDIT", as_of, 0.02, 0.0, DayCount::Act365F)
                .expect("flat 2% hazard"),
        )
        .expect("insert issuer hazard");
        let base = price_convertible_bond(&risk_free, &market, as_of).expect("no credit");
        let credit = price_convertible_bond(&defaultable, &market, as_of).expect("issuer credit");
        assert!(
            (base.amount() - expected_base).abs() < 1e-8,
            "{spot}: {base:?}"
        );
        assert!(
            (credit.amount() - expected_credit).abs() < 1e-8,
            "{spot}: {credit:?}"
        );
    }
}

#[test]
fn test_cs01_nonzero_with_credit_curve() {
    let bond = create_convertible_with_credit();
    let market = calibrated_credit_market();

    let result = bond
        .price_with_metrics(
            &market,
            dates::base_date(),
            &[MetricId::Cs01],
            crate::instruments::test_support::credit::pricing_options(),
        )
        .expect("should compute CS01");

    let cs01 = *result.measures.get("cs01").expect("CS01 should be present");

    // CS01 should be negative (wider credit spread reduces PV)
    assert!(
        cs01 < 0.0,
        "CS01 should be negative for a bond with credit curve: got {}",
        cs01
    );

    // CS01 magnitude: for a 5Y bond at 200bp spread, expect a non-trivial value
    assert!(
        cs01.abs() > 0.001,
        "CS01 magnitude should be meaningful: got {}",
        cs01
    );
}

#[test]
fn test_cs01_zspread_fallback_without_credit_curve() {
    let bond = create_standard_convertible(); // no credit_curve_id
    let market = create_market_context();

    let result = bond
        .price_with_metrics(
            &market,
            dates::base_date(),
            &[MetricId::Cs01],
            crate::instruments::test_support::credit::pricing_options(),
        )
        .expect("should compute CS01");

    let cs01 = *result.measures.get("cs01").expect("CS01 should be present");

    // Without a separate credit curve, CS01 falls back to the z-spread bump
    // method (market convention): a 1bp shock on the cash-component (risky)
    // discounting only. It must be negative and non-trivial for a long
    // convertible, not a silent zero.
    assert!(
        cs01 < 0.0,
        "z-spread fallback CS01 should be negative for a long convertible: got {}",
        cs01
    );
    assert!(
        cs01.abs() > 0.001,
        "z-spread fallback CS01 magnitude should be meaningful: got {}",
        cs01
    );
}

#[test]
fn test_dv01_and_cs01_are_distinct() {
    let mut bond = create_convertible_with_credit();
    bond.recovery_rate = Some(0.4);
    let market = calibrated_credit_market();

    let result = bond
        .price_with_metrics(
            &market,
            dates::base_date(),
            &[MetricId::Dv01, MetricId::Cs01],
            crate::instruments::test_support::credit::pricing_options(),
        )
        .expect("should compute DV01 and CS01");

    let dv01 = *result.measures.get("dv01").expect("DV01 should be present");
    let cs01 = *result.measures.get("cs01").expect("CS01 should be present");

    // Both should be non-zero and different
    assert!(dv01.abs() > 1e-6, "DV01 should be non-zero: {}", dv01);
    assert!(cs01.abs() > 1e-6, "CS01 should be non-zero: {}", cs01);
    assert!(
        (dv01 - cs01).abs() > 1e-6,
        "DV01 ({}) and CS01 ({}) should differ (different curves bumped)",
        dv01,
        cs01
    );
}

/// Quote-replay bucketed CS01 must reconcile to parallel CS01.
#[test]
fn test_convertible_bucketed_cs01_reconciles_to_parallel() {
    let bond = create_convertible_with_credit();
    let market = calibrated_credit_market();

    let result = bond
        .price_with_metrics(
            &market,
            dates::base_date(),
            &[MetricId::Cs01, MetricId::BucketedCs01],
            crate::instruments::test_support::credit::pricing_options(),
        )
        .expect("should compute Cs01 and BucketedCs01");

    let cs01 = *result
        .measures
        .get("cs01")
        .expect("parallel Cs01 should be computed");
    let bucketed = *result
        .measures
        .get("bucketed_cs01")
        .expect("BucketedCs01 should be computed");

    assert!(
        cs01.is_finite() && bucketed.is_finite(),
        "CS01 metrics must be finite (cs01={cs01}, bucketed={bucketed})"
    );
    assert!(
        cs01.abs() > 1e-6,
        "parallel CS01 should be non-trivial for a convertible with a credit curve: {cs01}"
    );
    // Allow for central-difference and tree discretization error.
    assert!(
        (bucketed - cs01).abs() <= 1e-5 + 1e-4 * cs01.abs(),
        "bucketed CS01 ({bucketed}) must reconcile to parallel CS01 ({cs01})"
    );

    // Four ACT/360 par-quote pillars at 365, 1095, 1825 and 3650 days.
    let series = result.metric_series(&MetricId::BucketedCs01);
    assert_eq!(series.len(), 4);
    for tenor in ["12m", "37m", "61m", "122m"] {
        let key = format!("bucketed_cs01::USD-CREDIT::{tenor}");
        assert!(result.measures[key.as_str()].is_finite(), "{key}");
    }
    // Conservation: the stored total is the sum of the per-pillar buckets.
    let series_sum: f64 = series.iter().map(|(_, v)| *v).sum();
    let total_tol = 1e-6_f64.max(1e-10 * bucketed.abs());
    assert!(
        (series_sum - bucketed).abs() <= total_tol,
        "Bucketed CS01 stored total ({bucketed}) must equal bucket sum ({series_sum})"
    );
}

#[test]
fn test_recovery_rate_increases_price() {
    // With recovery > 0, the credit spread effect is reduced, so PV increases.
    let mut bond_zero_recovery = create_convertible_with_credit();
    bond_zero_recovery.recovery_rate = Some(0.0);

    let mut bond_40pct_recovery = create_convertible_with_credit();
    bond_40pct_recovery.recovery_rate = Some(0.40);

    let market = create_market_context_with_credit(200.0);

    let price_zero = price_convertible_bond(&bond_zero_recovery, &market, dates::base_date())
        .expect("should price zero recovery");

    let price_40 = price_convertible_bond(&bond_40pct_recovery, &market, dates::base_date())
        .expect("should price 40% recovery");

    assert!(
        price_40.amount() > price_zero.amount(),
        "40% recovery should increase price vs zero recovery: 40%={}, 0%={}",
        price_40.amount(),
        price_zero.amount()
    );
}

#[test]
fn test_full_principal_recovery_does_not_restore_defaulted_coupons() {
    let mut bond = create_convertible_with_credit();
    bond.recovery_rate = Some(1.0);
    bond.conversion.ratio = Some(1e-8);
    let market = create_market_context_with_credit(200.0);
    let credit = price_convertible_bond(&bond, &market, dates::base_date())
        .expect("FRP price")
        .amount();
    bond.credit_curve_id = None;
    let risk_free = price_convertible_bond(&bond, &market, dates::base_date())
        .expect("no default")
        .amount();
    // A premium coupon bond loses its future coupons on default even at 100%
    // principal recovery. Default is not equivalent to risk-free continuation.
    assert!(credit < risk_free - 0.01, "{credit} vs {risk_free}");
}

#[test]
fn test_recovery_rate_monotonic() {
    // Higher recovery rate should always increase PV (for same credit curve)
    let market = create_market_context_with_credit(300.0);

    let recovery_levels = [0.0, 0.20, 0.40, 0.60, 0.80];
    let mut prev_price = 0.0;

    for &r in &recovery_levels {
        let mut bond = create_convertible_with_credit();
        bond.recovery_rate = Some(r);

        let price = price_convertible_bond(&bond, &market, dates::base_date())
            .expect("should price")
            .amount();

        if r > 0.0 {
            assert!(
                price >= prev_price - 0.01, // small tolerance for tree discretization
                "Price should increase with recovery: R={}, price={}, prev={}",
                r,
                price,
                prev_price
            );
        }
        prev_price = price;
    }
}

#[test]
fn test_greeks_with_credit_curve() {
    let bond = create_convertible_with_credit();
    let market = create_market_context_with_credit(200.0);

    let result = bond
        .price_with_metrics(
            &market,
            dates::base_date(),
            &[
                MetricId::Delta,
                MetricId::Gamma,
                MetricId::Vega,
                MetricId::Rho,
            ],
            crate::instruments::test_support::credit::pricing_options(),
        )
        .expect("should compute Greeks with credit curve");

    let delta = *result.measures.get("delta").expect("delta present");
    let gamma = *result.measures.get("gamma").expect("gamma present");
    let vega = *result.measures.get("vega").expect("vega present");
    let rho = *result.measures.get("rho").expect("rho present");

    // Delta should be positive (ITM at spot=150)
    assert!(delta > 0.0, "Delta should be positive: {}", delta);
    // Gamma of a deep-ITM voluntary convertible is ~0 (value sits on the
    // conversion kink), so lattice finite-difference gamma is dominated by
    // discretization noise: measured oscillation across step counts (100..1600)
    // and bump sizes (1%..5%) spans roughly [-0.01, +0.09] with no systematic
    // sign. Assert only that it stays within that noise floor.
    assert!(
        gamma >= -0.05,
        "Gamma should be non-negative up to lattice noise: {}",
        gamma
    );
    // Vega should be non-negative (option value increases with vol)
    assert!(vega >= -1e-6, "Vega should be non-negative: {}", vega);
    // Rho should be finite
    assert!(rho.is_finite(), "Rho should be finite: {}", rho);
}
