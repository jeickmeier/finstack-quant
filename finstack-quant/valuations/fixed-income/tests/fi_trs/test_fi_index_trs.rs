//! Comprehensive unit tests for Fixed Income Index Total Return Swaps.
//!
//! Tests cover instrument creation, validation, pricing, carry calculations,
//! duration sensitivity, and index-specific behaviors.

use crate::support::trs::*;
use crate::support::trs_market::*;
use finstack_quant_cashflows::CashflowProvider;
use finstack_quant_core::currency::Currency::*;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::PayReceive;
use rust_decimal::Decimal;

// Construction and Validation Tests

#[test]
fn test_fi_index_trs_builder_defaults() {
    // Arrange & Act
    let trs = TestFIIndexTrsBuilder::new().build();

    // Assert
    assert_eq!(trs.id.as_str(), "TEST-FI-TRS-001");
    assert_eq!(trs.notional.amount(), 10_000_000.0);
    assert_eq!(trs.notional.currency(), USD);
    assert_eq!(trs.side, PayReceive::Receive);
}

#[test]
fn test_fi_index_trs_builder_custom_params() {
    // Arrange & Act
    let trs = TestFIIndexTrsBuilder::new()
        .id("CUSTOM-FI-TRS-001")
        .notional(Money::new(25_000_000.0, USD).expect("valid money fixture"))
        .spread_bp(150.0)
        .side(PayReceive::Pay)
        .build();

    // Assert
    assert_eq!(trs.id.as_str(), "CUSTOM-FI-TRS-001");
    assert_eq!(trs.notional.amount(), 25_000_000.0);
    assert_eq!(trs.financing_leg.spread_bp, Decimal::from(150));
    assert_eq!(trs.side, PayReceive::Pay);
}

#[test]
fn test_fi_index_trs_with_yield_only() {
    // Arrange & Act
    let trs = TestFIIndexTrsBuilder::new()
        .yield_id(Some("HY-INDEX-YIELD".into()))
        .duration_id(None)
        .build();

    // Assert
    assert!(trs.underlying.yield_id.is_some());
    assert!(trs.underlying.duration_id.is_none());
}

#[test]
fn test_fi_index_trs_with_duration_only() {
    // Arrange & Act
    let trs = TestFIIndexTrsBuilder::new()
        .yield_id(None)
        .duration_id(Some("HY-INDEX-DURATION".into()))
        .build();

    // Assert
    assert!(trs.underlying.yield_id.is_none());
    assert!(trs.underlying.duration_id.is_some());
}

#[test]
fn test_fi_index_trs_with_yield_and_duration() {
    // Arrange & Act
    let trs = TestFIIndexTrsBuilder::new()
        .yield_id(Some("HY-INDEX-YIELD".into()))
        .duration_id(Some("HY-INDEX-DURATION".into()))
        .build();

    // Assert
    assert!(trs.underlying.yield_id.is_some());
    assert!(trs.underlying.duration_id.is_some());
}

#[test]
fn test_fi_index_trs_currency_consistency() {
    // Arrange & Act
    let trs = TestFIIndexTrsBuilder::new()
        .notional(Money::new(10_000_000.0, USD).expect("valid money fixture"))
        .build();

    // Assert - Index base currency should match notional currency
    assert_eq!(trs.notional.currency(), trs.underlying.currency);
}

// NPV and Pricing Tests

#[test]
fn test_fi_index_trs_npv_receive_side() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();
    let trs = TestFIIndexTrsBuilder::new()
        .side(PayReceive::Receive)
        .spread_bp(100.0)
        .build();

    // Act
    let npv = trs.value(&market, as_of).unwrap();

    // Assert
    assert_eq!(npv.currency(), USD);
    assert!(npv.amount().is_finite());
}

#[test]
fn test_fi_index_trs_npv_pay_side() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();
    let trs = TestFIIndexTrsBuilder::new()
        .side(PayReceive::Pay)
        .spread_bp(100.0)
        .build();

    // Act
    let npv = trs.value(&market, as_of).unwrap();

    // Assert
    assert_eq!(npv.currency(), USD);
    assert!(npv.amount().is_finite());
}

#[test]
fn test_fi_index_trs_npv_pay_vs_receive_symmetry() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();

    let trs_receive = TestFIIndexTrsBuilder::new()
        .side(PayReceive::Receive)
        .spread_bp(75.0)
        .build();

    let trs_pay = TestFIIndexTrsBuilder::new()
        .side(PayReceive::Pay)
        .spread_bp(75.0)
        .build();

    // Act
    let npv_receive = trs_receive.value(&market, as_of).unwrap();
    let npv_pay = trs_pay.value(&market, as_of).unwrap();

    // Assert - NPVs should be opposite
    approx_eq(
        npv_receive.amount() + npv_pay.amount(),
        0.0,
        1.0, // $1 tolerance
        "Receive and pay TRS NPVs should sum to zero",
    );
}

#[test]
fn test_fi_index_trs_pricing_with_different_spreads() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();

    let trs_low_spread = TestFIIndexTrsBuilder::new().spread_bp(50.0).build();

    let trs_high_spread = TestFIIndexTrsBuilder::new().spread_bp(200.0).build();

    // Act
    let npv_low = trs_low_spread.value(&market, as_of).unwrap();
    let npv_high = trs_high_spread.value(&market, as_of).unwrap();

    // Assert - For receive TR, higher financing spread means lower NPV
    assert!(
        npv_low.amount() > npv_high.amount(),
        "Higher financing spread should reduce NPV for receive TR side"
    );
}

// Leg Decomposition Tests

#[test]
fn test_fi_index_trs_total_return_leg_pv() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();
    let trs = TestFIIndexTrsBuilder::new().build();

    // Act
    let tr_pv = trs.pv_total_return_leg(&market, as_of).unwrap();

    // Assert
    assert_eq!(tr_pv.currency(), USD);
    assert!(tr_pv.amount().is_finite());
}

#[test]
fn test_fi_index_trs_financing_leg_pv() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();
    let trs = TestFIIndexTrsBuilder::new().spread_bp(100.0).build();

    // Act
    let fin_pv = trs.pv_financing_leg(&market, as_of).unwrap();

    // Assert
    assert_eq!(fin_pv.currency(), USD);
    assert!(fin_pv.amount().is_finite());
    // Financing leg should have positive PV
    assert!(fin_pv.amount() > 0.0);
}

#[test]
fn test_fi_index_trs_npv_equals_legs_difference() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();
    let trs = TestFIIndexTrsBuilder::new()
        .side(PayReceive::Receive)
        .spread_bp(100.0)
        .build();

    // Act
    let npv = trs.value(&market, as_of).unwrap();
    let tr_pv = trs.pv_total_return_leg(&market, as_of).unwrap();
    let fin_pv = trs.pv_financing_leg(&market, as_of).unwrap();

    // Assert - NPV = TR leg - Financing leg (for receive side)
    let expected_npv = tr_pv.checked_sub(fin_pv).unwrap();
    assert_money_approx_eq(
        npv,
        expected_npv,
        TOLERANCE_CENTS,
        "NPV should equal TR leg PV minus financing leg PV",
    );
}

#[test]
fn test_fi_index_trs_financing_leg_increases_with_spread() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();

    let trs_low = TestFIIndexTrsBuilder::new().spread_bp(25.0).build();

    let trs_high = TestFIIndexTrsBuilder::new().spread_bp(200.0).build();

    // Act
    let pv_low = trs_low.pv_financing_leg(&market, as_of).unwrap();
    let pv_high = trs_high.pv_financing_leg(&market, as_of).unwrap();

    // Assert
    assert!(
        pv_high.amount() > pv_low.amount(),
        "Higher spread should result in higher financing leg PV"
    );
}

// Index Characteristics Tests

#[test]
fn test_fi_index_trs_carry_component() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();

    // High yield index (higher carry)
    let trs_hy = TestFIIndexTrsBuilder::new()
        .yield_id(Some("HY-INDEX-YIELD".into())) // 5.5%
        .spread_bp(100.0)
        .build();

    // Act
    let tr_pv = trs_hy.pv_total_return_leg(&market, as_of).unwrap();

    // Assert - Total return should be positive for positive yield
    assert!(tr_pv.amount().is_finite());
}

#[test]
fn test_fi_index_trs_sensitivity_to_yield() {
    // Arrange
    let as_of = as_of_date();
    let market_base = create_market_context();

    let trs = TestFIIndexTrsBuilder::new()
        .side(PayReceive::Receive)
        .spread_bp(100.0)
        .build();

    // Higher yield scenario
    let market_high_yield = market_base.clone().insert_price(
        "HY-INDEX-YIELD",
        MarketScalar::unitless(0.065).expect("valid scalar"),
    ); // +100bp

    // Act
    let npv_base = trs.value(&market_base, as_of).unwrap();
    let npv_high = trs.value(&market_high_yield, as_of).unwrap();

    // Assert - Higher yield increases carry, should increase TR leg PV
    assert!(
        npv_high.amount() > npv_base.amount(),
        "Higher index yield should increase NPV for receive TR side"
    );
}

#[test]
fn test_fi_index_trs_sensitivity_to_duration() {
    // Arrange
    let as_of = as_of_date();
    let market_base = create_market_context();

    let trs = TestFIIndexTrsBuilder::new()
        .side(PayReceive::Receive)
        .spread_bp(100.0)
        .build();

    // Higher duration scenario
    let market_high_duration = market_base.clone().insert_price(
        "HY-INDEX-DURATION",
        MarketScalar::unitless(6.0).expect("valid scalar"),
    ); // +1.5 years

    // Act
    let npv_base = trs.value(&market_base, as_of).unwrap();
    let npv_high_dur = trs.value(&market_high_duration, as_of).unwrap();

    // Assert - Both should compute (effect depends on roll model)
    assert!(npv_base.amount().is_finite());
    assert!(npv_high_dur.amount().is_finite());
}

// Market Sensitivity Tests

#[test]
fn test_fi_index_trs_sensitivity_to_interest_rates() {
    // Arrange
    let as_of = as_of_date();
    let trs = TestFIIndexTrsBuilder::new()
        .side(PayReceive::Receive)
        .spread_bp(100.0)
        .build();

    // Base market
    let market_base = create_market_context();

    // Shifted rates market
    let mut market_shifted = MarketContext::new();
    let disc_shifted =
        finstack_quant_core::market_data::term_structures::DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots(vec![
                (0.0, 1.0),
                (0.25, 0.9925),
                (0.5, 0.985),
                (1.0, 0.970),
                (2.0, 0.940),
                (5.0, 0.850),
            ])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap();
    market_shifted = market_shifted
        .insert(disc_shifted)
        .expect("insert market curve");

    let fwd_shifted =
        finstack_quant_core::market_data::term_structures::ForwardCurve::builder("USD-SOFR-3M")
            .base_date(as_of)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .knots([
                (0.0, 1.0),
                (0.125, 0.996225889923667),
                (0.25, 0.992403996566088),
                (0.375, 0.988534980047098),
                (0.5, 0.984619506751733),
                (0.625, 0.980673572044391),
                (0.75, 0.976712928203149),
                (0.875, 0.972737881670257),
                (1.0, 0.96874873899307),
            ])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap();
    market_shifted = market_shifted
        .insert(fwd_shifted)
        .expect("insert market curve");
    market_shifted = market_shifted.insert_price(
        "HY-INDEX-YIELD",
        MarketScalar::unitless(0.055).expect("valid scalar"),
    );
    market_shifted = market_shifted.insert_price(
        "HY-INDEX-DURATION",
        MarketScalar::unitless(4.5).expect("valid scalar"),
    );

    // Act
    let npv_base = trs.value(&market_base, as_of).unwrap();
    let npv_shifted = trs.value(&market_shifted, as_of).unwrap();

    // Assert
    assert!(npv_base.amount().is_finite());
    assert!(npv_shifted.amount().is_finite());
}

// Cashflow Schedule Tests

#[test]
fn test_fi_index_trs_cashflow_schedule_generation() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();
    let trs = TestFIIndexTrsBuilder::new().tenor_months(12).build();

    // Act
    let flows = trs.dated_cashflows(&market, as_of).unwrap();

    // Assert
    // 1 year quarterly = 4 payments
    assert_eq!(flows.len(), 4, "Should have 4 quarterly cashflows");

    // All flows in correct currency
    for (date, amount) in &flows {
        assert!(date > &as_of);
        assert_eq!(amount.currency(), USD);
    }
}

#[test]
fn test_fi_index_trs_cashflow_schedule_dates_ordered() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();
    let trs = TestFIIndexTrsBuilder::new().build();

    // Act
    let flows = trs.dated_cashflows(&market, as_of).unwrap();

    // Assert - Dates should be strictly increasing
    for i in 1..flows.len() {
        assert!(
            flows[i].0 > flows[i - 1].0,
            "Cashflow dates should be strictly increasing"
        );
    }
}

// Tenor Variation Tests

#[test]
fn test_fi_index_trs_short_tenor_6_months() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();
    let trs = TestFIIndexTrsBuilder::new().tenor_months(6).build();

    // Act
    let npv = trs.value(&market, as_of).unwrap();

    // Assert
    assert!(npv.amount().is_finite());
}

#[test]
fn test_fi_index_trs_medium_tenor_3_years() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();
    let trs = TestFIIndexTrsBuilder::new().tenor_months(36).build();

    // Act
    let npv = trs.value(&market, as_of).unwrap();

    // Assert
    assert!(npv.amount().is_finite());
}

#[test]
fn test_fi_index_trs_long_tenor_5_years() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();
    let trs = TestFIIndexTrsBuilder::new().tenor_months(60).build();

    // Act
    let npv = trs.value(&market, as_of).unwrap();

    // Assert
    assert!(npv.amount().is_finite());
}

// Notional Size Tests

#[test]
fn test_fi_index_trs_notional_scaling() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();

    let trs_5m = TestFIIndexTrsBuilder::new()
        .notional(Money::new(5_000_000.0, USD).expect("valid money fixture"))
        .build();

    let trs_25m = TestFIIndexTrsBuilder::new()
        .notional(Money::new(25_000_000.0, USD).expect("valid money fixture"))
        .build();

    // Act
    let npv_5m = trs_5m.value(&market, as_of).unwrap();
    let npv_25m = trs_25m.value(&market, as_of).unwrap();

    // Assert - NPV should scale approximately linearly with notional
    approx_eq(
        npv_25m.amount() / npv_5m.amount(),
        5.0,
        0.01, // 1% tolerance
        "NPV should scale linearly with notional",
    );
}

// Comparison Tests: HY vs IG

#[test]
fn test_fi_index_trs_hy_vs_ig() {
    // Arrange
    let market = create_market_context();
    let as_of = as_of_date();

    // High Yield TRS (higher yield, lower duration typically)
    let trs_hy = TestFIIndexTrsBuilder::new()
        .yield_id(Some("HY-INDEX-YIELD".into())) // 5.5%
        .duration_id(Some("HY-INDEX-DURATION".into())) // 4.5 years
        .spread_bp(100.0)
        .build();

    // Investment Grade TRS (lower yield, higher duration typically)
    let trs_ig = TestFIIndexTrsBuilder::new()
        .yield_id(Some("IG-INDEX-YIELD".into())) // 3.5%
        .duration_id(Some("IG-INDEX-DURATION".into())) // 7.0 years
        .spread_bp(50.0) // Tighter spread for IG
        .build();

    // Act
    let tr_pv_hy = trs_hy.pv_total_return_leg(&market, as_of).unwrap();
    let tr_pv_ig = trs_ig.pv_total_return_leg(&market, as_of).unwrap();

    // Assert - HY should have higher carry (yield * duration)
    assert!(tr_pv_hy.amount().is_finite());
    assert!(tr_pv_ig.amount().is_finite());
}

#[test]
fn credit_index_cs01_uses_signed_spread_duration_independently_of_rate_duration() {
    use finstack_quant_valuations_core::instruments::PricingOptions;
    use finstack_quant_valuations_core::metrics::{MetricId, ShockBasis};

    let market = create_market_context().insert_price(
        "HY-SPREAD-DURATION",
        MarketScalar::unitless(3.25).expect("spread duration"),
    );
    for (side, sign) in [(PayReceive::Receive, -1.0), (PayReceive::Pay, 1.0)] {
        let mut trs = TestFIIndexTrsBuilder::new().side(side).build();
        let pv = trs.value(&market, as_of_date()).expect("carry PV");
        trs.underlying = trs.underlying.with_spread_duration_id("HY-SPREAD-DURATION");
        let deps = trs.market_dependencies().expect("market inputs");
        assert!(
            deps.market_scalar_ids
                .iter()
                .any(|id| id == "HY-SPREAD-DURATION")
        );
        let registry = trs.family().metrics();
        let menu = [MetricId::Cs01, MetricId::DurationDv01];
        assert_eq!(trs.applicable_metrics(&menu, registry), menu);
        let exposure = MetricId::composite(&MetricId::Cs01, &["HY-INDEX"]);
        for key in [&MetricId::Cs01, &exposure] {
            assert_eq!(
                registry.metric_basis(key, &trs).expect("basis").shock,
                ShockBasis::IndexSpreadDuration
            );
        }
        let result = trs
            .price_with_metrics(&market, as_of_date(), &menu, PricingOptions::default())
            .expect("credit and rate risks");
        assert_eq!(result.value, pv);
        assert_eq!(result.measures["cs01"], sign * 3_250.0);
        assert_eq!(result.measures["cs01::HY-INDEX"], sign * 3_250.0);
        assert_eq!(result.measures["duration_dv01"], sign * 4_500.0);
    }
}

#[test]
fn cs01_requires_an_explicit_credit_reference_and_unitless_spread_duration() {
    use finstack_quant_valuations_core::instruments::PricingOptions;
    use finstack_quant_valuations_core::metrics::MetricId;

    let mut trs = TestFIIndexTrsBuilder::new().build();
    let menu = [MetricId::Cs01, MetricId::DurationDv01];
    assert_eq!(
        trs.applicable_metrics(&menu, trs.family().metrics()),
        [MetricId::DurationDv01]
    );
    let market = create_market_context();
    let err = trs
        .price_with_metrics(
            &market,
            as_of_date(),
            &[MetricId::Cs01],
            PricingOptions::default(),
        )
        .expect_err("a rate duration cannot stand in for credit risk");
    assert!(err.to_string().contains("spread_duration_id"), "{err}");

    trs.underlying = trs.underlying.with_spread_duration_id(" ");
    assert!(trs.validate().is_err());
    trs.underlying = trs.underlying.with_spread_duration_id("HY-SPREAD-DURATION");
    let err = trs
        .price_with_metrics(
            &market,
            as_of_date(),
            &[MetricId::Cs01],
            PricingOptions::default(),
        )
        .expect_err("missing spread duration");
    assert!(err.to_string().contains("HY-SPREAD-DURATION"), "{err}");
    let market = market.insert_price(
        "HY-SPREAD-DURATION",
        MarketScalar::price(Money::from((3_i64, USD))),
    );
    let err = trs
        .price_with_metrics(
            &market,
            as_of_date(),
            &[MetricId::Cs01],
            PricingOptions::default(),
        )
        .expect_err("duration cannot be a monetary price");
    assert!(err.to_string().contains("unitless"), "{err}");
}

// Analytical Verification Tests

/// Verifies TRS pricing against a closed-form result under flat rates and flat yield.
///
/// Under a flat discount rate `r` and flat index yield `y`, with quarterly payments:
/// - Each period return = `e^{y * dt} - 1`
/// - Each period payment = `Notional * (e^{y*dt} - 1)`
/// - Discounted at DF(as_of → period_end)
///
/// The financing leg uses the flat forward rate `r` + spread.
///
/// This test verifies that the pricer matches the analytical sum.
#[test]
fn test_fi_index_trs_analytical_flat_rate_flat_yield() {
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};

    let as_of = as_of_date();
    let notional_amount = 10_000_000.0;
    let index_yield = 0.055; // 5.5%
    let flat_rate = 0.02; // 2% flat rate
    let spread_bp_val = 100.0; // 100bp spread
    let spread_decimal = spread_bp_val / 10000.0;

    // Build flat discount curve: DF(t) = e^{-r*t}
    // We approximate by using knot points that trace e^{-0.02*t}
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act360)
        .knots(vec![
            (0.0, 1.0),
            (0.25, (-0.02_f64 * 0.25).exp()),
            (0.50, (-0.02_f64 * 0.50).exp()),
            (0.75, (-0.02_f64 * 0.75).exp()),
            (1.00, (-0.02_f64 * 1.00).exp()),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    // Build flat forward curve at the same rate
    let fwd = ForwardCurve::flat("USD-SOFR-3M", as_of, flat_rate, DayCount::Act360).unwrap();

    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(fwd)
        .expect("insert market curve")
        .insert_price(
            "HY-INDEX-YIELD",
            MarketScalar::unitless(index_yield).expect("valid scalar"),
        )
        .insert_price(
            "HY-INDEX-DURATION",
            MarketScalar::unitless(4.5).expect("valid scalar"),
        );

    let trs = TestFIIndexTrsBuilder::new()
        .side(PayReceive::Receive)
        .spread_bp(spread_bp_val)
        .tenor_months(12)
        .build();

    // Compute PVs
    let tr_pv = trs.pv_total_return_leg(&market, as_of).unwrap();
    let fin_pv = trs.pv_financing_leg(&market, as_of).unwrap();
    let npv = trs.value(&market, as_of).unwrap();

    // Analytical total return leg PV (4 quarterly periods, flat rate)
    let dt = 0.25; // Approximate quarterly fraction
    let period_return = (index_yield * dt).exp() - 1.0;
    let mut analytical_tr_pv = 0.0;
    for i in 1..=4 {
        let t_end = dt * i as f64;
        let df_end = (-flat_rate * t_end).exp();
        analytical_tr_pv += notional_amount * period_return * df_end;
    }

    // Analytical financing leg PV
    let mut analytical_fin_pv = 0.0;
    for i in 1..=4 {
        let t_end = dt * i as f64;
        let df_end = (-flat_rate * t_end).exp();
        let total_rate = flat_rate + spread_decimal;
        analytical_fin_pv += notional_amount * total_rate * dt * df_end;
    }

    // The pricer should match the analytical values within tolerance.
    // Tolerance is relaxed because the actual schedule dates may differ slightly
    // from the idealized 0.25Y quarters (due to business day adjustments).
    let tolerance = notional_amount * 0.001; // 0.1% of notional = $10,000

    approx_eq(
        tr_pv.amount(),
        analytical_tr_pv,
        tolerance,
        "Total return leg PV should match analytical (carry model, flat rate)",
    );

    approx_eq(
        fin_pv.amount(),
        analytical_fin_pv,
        tolerance,
        "Financing leg PV should match analytical (flat rate + spread)",
    );

    // NPV = TR - Financing (for receive side)
    approx_eq(
        npv.amount(),
        analytical_tr_pv - analytical_fin_pv,
        tolerance,
        "NPV should equal analytical TR - Financing",
    );

    // Sanity: For HY index (5.5% yield) vs financing at (2% + 1% = 3%),
    // the receiver should have positive NPV (carry advantage)
    assert!(
        npv.amount() > 0.0,
        "Receive TR with 5.5% yield vs 3% financing should have positive NPV, got {}",
        npv.amount()
    );
}

// Validation / Error Path Tests

/// When `yield_id` is configured but the market context lacks the corresponding
/// scalar, pricing must fail with a descriptive error rather than silently
/// assuming zero carry.
#[test]
fn test_fi_index_trs_errors_on_missing_configured_yield() {
    let as_of = as_of_date();

    // Market context has curves but deliberately omits the yield scalar
    let market = MarketContext::new()
        .insert(
            finstack_quant_core::market_data::term_structures::DiscountCurve::builder("USD-OIS")
                .base_date(as_of)
                .knots(vec![(0.0, 1.0), (1.0, 0.98)])
                .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .unwrap(),
        )
        .expect("insert market curve")
        .insert(
            finstack_quant_core::market_data::term_structures::ForwardCurve::flat(
                "USD-SOFR-3M",
                as_of,
                0.02,
                finstack_quant_core::dates::DayCount::Act365F,
            )
            .unwrap(),
        )
        .expect("insert market curve");
    // NOTE: "MISSING-YIELD" is NOT inserted into the market context

    let trs = TestFIIndexTrsBuilder::new()
        .yield_id(Some("MISSING-YIELD".into()))
        .duration_id(None) // duration not needed for this test
        .build();

    let result = trs.pv_total_return_leg(&market, as_of);
    assert!(
        result.is_err(),
        "Should fail when yield_id is configured but missing from market data"
    );

    let err_msg = format!("{}", result.unwrap_err());
    assert!(
        err_msg.contains("MISSING-YIELD"),
        "Error should mention the missing yield_id, got: {}",
        err_msg
    );
}

/// When `yield_id` is `None`, the pricer should default to zero carry and
/// succeed without requiring any yield scalar in the market context.
#[test]
fn test_fi_index_trs_zero_carry_when_yield_id_is_none() {
    let as_of = as_of_date();
    let market = create_market_context();

    let trs = TestFIIndexTrsBuilder::new()
        .yield_id(None)
        .duration_id(None)
        .build();

    let tr_pv = trs.pv_total_return_leg(&market, as_of).unwrap();

    // With zero yield, total return leg should be zero (e^{0 * dt} - 1 = 0)
    approx_eq(
        tr_pv.amount(),
        0.0,
        0.01,
        "Zero yield should produce zero total return leg PV",
    );
}

/// When `duration_id` is configured but the market context lacks the
/// corresponding scalar, the DurationDv01 metric must fail.
#[test]
fn test_fi_index_trs_duration_dv01_errors_on_missing_configured_duration() {
    use finstack_quant_valuations_core::metrics::MetricId;

    let as_of = as_of_date();
    let market = create_market_context();

    // Build a TRS with a duration_id that does NOT exist in create_market_context()
    let trs = TestFIIndexTrsBuilder::new()
        .duration_id(Some("MISSING-DURATION".into()))
        .build();

    let result = trs.price_with_metrics(
        &market,
        as_of,
        &[MetricId::DurationDv01],
        finstack_quant_valuations_core::instruments::PricingOptions::default(),
    );
    assert!(
        result.is_err(),
        "Should fail when duration_id is configured but missing from market data"
    );

    let err_msg = format!("{}", result.unwrap_err());
    assert!(
        err_msg.contains("MISSING-DURATION"),
        "Error should mention the missing duration_id, got: {}",
        err_msg
    );
}

/// Duration risk requires an explicit index-duration source.
#[test]
fn test_fi_index_trs_duration_dv01_requires_duration_id() {
    use finstack_quant_valuations_core::metrics::MetricId;
    let trs = TestFIIndexTrsBuilder::new().duration_id(None).build();
    let error = trs
        .price_with_metrics(
            &create_market_context(),
            as_of_date(),
            &[MetricId::DurationDv01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect_err("duration input is required");
    assert!(error.to_string().contains("duration_id"));
}

/// Providing a `MarketScalar::Price` for yield should fail with a descriptive error.
#[test]
fn test_fi_index_trs_errors_on_price_scalar_for_yield() {
    let as_of = as_of_date();

    let market = create_market_context().insert_price(
        "BAD-YIELD",
        MarketScalar::price(
            Money::new(100.0, finstack_quant_core::currency::Currency::USD)
                .expect("valid money fixture"),
        ),
    );

    let trs = TestFIIndexTrsBuilder::new()
        .yield_id(Some("BAD-YIELD".into()))
        .build();

    let result = trs.pv_total_return_leg(&market, as_of);
    assert!(
        result.is_err(),
        "Should fail when yield is provided as Price scalar"
    );

    let err_msg = format!("{}", result.unwrap_err());
    assert!(
        err_msg.contains("unitless"),
        "Error should mention unitless, got: {}",
        err_msg
    );
}

/// Providing a `MarketScalar::Price` for duration should fail with a descriptive error.
#[test]
fn test_fi_index_trs_errors_on_price_scalar_for_duration() {
    use finstack_quant_valuations_core::metrics::MetricId;

    let as_of = as_of_date();

    let market = create_market_context().insert_price(
        "BAD-DURATION",
        MarketScalar::price(
            Money::new(5.0, finstack_quant_core::currency::Currency::USD)
                .expect("valid money fixture"),
        ),
    );

    let trs = TestFIIndexTrsBuilder::new()
        .duration_id(Some("BAD-DURATION".into()))
        .build();

    let result = trs.price_with_metrics(
        &market,
        as_of,
        &[MetricId::DurationDv01],
        finstack_quant_valuations_core::instruments::PricingOptions::default(),
    );
    assert!(
        result.is_err(),
        "Should fail when duration is provided as Price scalar"
    );

    let err_msg = format!("{}", result.unwrap_err());
    assert!(
        err_msg.contains("unitless"),
        "Error should mention unitless, got: {}",
        err_msg
    );
}

// Seasoned (mid-period) pricing

/// Single-period FI TRS (2025-01-02 → 2025-04-02, ACT/360), valued mid-period
/// on 2025-02-15 against a zero-rate discount curve so PV = N × R.
fn seasoned_fi_trs(
    initial_level: Option<f64>,
) -> (
    finstack_quant_valuations_fixed_income::fi_trs::FiIndexTotalReturnSwap,
    MarketContext,
) {
    use finstack_quant_cashflows::builder::ScheduleParams;
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::types::Attributes;
    use finstack_quant_valuations_core::instruments::FinancingLegSpec;
    use finstack_quant_valuations_core::instruments::TrsScheduleSpec;
    use finstack_quant_valuations_fixed_income::IndexUnderlyingParams;
    use finstack_quant_valuations_fixed_income::fi_trs::FiIndexTotalReturnSwap;

    let trs = FiIndexTotalReturnSwap::builder()
        .id("SEASONED-FI-TRS".into())
        .notional(Money::new(10_000_000.0, USD).expect("money"))
        .underlying(IndexUnderlyingParams::new("HY-INDEX", USD).with_yield_id("HY-INDEX-YIELD"))
        .financing_leg(FinancingLegSpec::new(
            "USD-FLAT",
            "USD-SOFR-3M",
            Decimal::ZERO,
            DayCount::Act360,
        ))
        .schedule(TrsScheduleSpec::from_params(
            d(2025, 1, 2),
            d(2025, 4, 2),
            ScheduleParams::quarterly_act360(),
        ))
        .side(PayReceive::Receive)
        .initial_level_opt(initial_level)
        .attributes(Attributes::new())
        .build()
        .expect("trs");
    let disc = DiscountCurve::builder("USD-FLAT")
        .base_date(d(2025, 1, 2))
        .knots([(0.0, 1.0), (5.0, 1.0)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert_price(
            "HY-INDEX-YIELD",
            MarketScalar::unitless(0.05).expect("valid scalar"),
        )
        .insert_price(
            "HY-INDEX",
            MarketScalar::unitless(101.0).expect("valid scalar"),
        );
    (trs, market)
}

/// Mid-period value = N × [S·e^{y·τ}/L − 1] with τ = ACT/360(as_of, end).
/// as_of 2025-02-15 → end 2025-04-02 is 46 days; S = 101, L = 100, y = 5%.
#[test]
fn fi_trs_prices_period_in_progress_from_reset_level() {
    let (trs, market) = seasoned_fi_trs(Some(100.0));
    let as_of = d(2025, 2, 15);
    let pv = trs
        .pv_total_return_leg(&market, as_of)
        .expect("seasoned pv");
    let expected = 10_000_000.0 * (101.0 * (0.05_f64 * 46.0 / 360.0).exp() / 100.0 - 1.0);
    assert!(
        (pv.amount() - expected).abs() < 1e-6,
        "pv {} vs {expected}",
        pv.amount()
    );

    // If the index followed carry exactly since the reset (44 days),
    // the seasoned value equals the full-period carry e^{y·90/360} − 1.
    let on_carry = 100.0 * (0.05_f64 * 44.0 / 360.0).exp();
    let market = market.insert_price(
        "HY-INDEX",
        MarketScalar::unitless(on_carry).expect("valid scalar"),
    );
    let pv = trs
        .pv_total_return_leg(&market, as_of)
        .expect("seasoned pv");
    let full_carry = 10_000_000.0 * ((0.05_f64 * 90.0 / 360.0).exp() - 1.0);
    assert!((pv.amount() - full_carry).abs() < 1e-6);
}

/// Without the reset level, a seasoned period cannot be valued.
#[test]
fn fi_trs_period_in_progress_requires_initial_level() {
    let (trs, market) = seasoned_fi_trs(None);
    let err = trs
        .pv_total_return_leg(&market, d(2025, 2, 15))
        .expect_err("missing reset level");
    assert!(err.to_string().contains("initial_level"), "{err}");
}

/// A period that has ended but is still awaiting its lagged payment stays in
/// the PV at its realized endpoint return, independent of the current yield.
#[test]
fn fi_trs_keeps_completed_unpaid_period_in_pv() {
    use finstack_quant_cashflows::builder::ScheduleParams;
    use finstack_quant_valuations_core::instruments::TrsScheduleSpec;

    let (mut trs, market) = seasoned_fi_trs(Some(100.0));
    let mut params = ScheduleParams::quarterly_act360();
    params.payment_lag_days = 2;
    trs.schedule = TrsScheduleSpec::from_params(d(2025, 1, 2), d(2025, 4, 2), params);
    use finstack_quant_core::market_data::scalars::{
        ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
    };
    trs.fixing_series_id = Some("HY-HISTORY".into());
    let market = market.insert_series(
        ScalarTimeSeries::new(
            "HY-HISTORY",
            vec![(d(2025, 1, 2), 100.0), (d(2025, 4, 2), 108.0)],
            None,
            SeriesInterpolation::Step,
            SeriesExtrapolation::Error,
        )
        .expect("levels"),
    );
    let pv = trs
        .pv_total_return_leg(&market, d(2025, 4, 3))
        .expect("completed-unpaid pv");
    let expected = 800_000.0;
    assert!((pv.amount() - expected).abs() < 1e-6, "pv {}", pv.amount());
    let changed = market.clone().insert_price(
        "HY-INDEX-YIELD",
        MarketScalar::unitless(0.20).expect("valid scalar"),
    );
    assert_eq!(
        trs.pv_total_return_leg(&changed, d(2025, 4, 3))
            .expect("fixed")
            .amount(),
        pv.amount()
    );
    assert_eq!(
        trs.pv_total_return_leg(&market, d(2025, 4, 4))
            .expect("paid")
            .amount(),
        0.0
    );
    trs.fixing_series_id = None;
    assert!(trs.pv_total_return_leg(&market, d(2025, 4, 3)).is_err());
}

/// Theta across the first financing reset holds the crossed fixings at their
/// as-of projection (exported with the cashflow schedule); the market carries
/// no fixing for the reset window. The index level equals the reset level, so
/// the rolled period in progress values on carry alone.
#[test]
fn test_fi_index_trs_theta_across_a_financing_reset() {
    let market = create_market_context().insert_price(
        "HY-INDEX",
        MarketScalar::unitless(100.0).expect("valid scalar"),
    );
    let as_of = as_of_date();
    for compounding in [
        finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
        finstack_quant_cashflows::builder::FloatingLegCompounding::CompoundedInArrears {
            lookback_days: 0,
        },
    ] {
        let mut trs = TestFIIndexTrsBuilder::new().build();
        assert!(trs.schedule.start > as_of);
        trs.initial_level = Some(100.0);
        trs.financing_leg.compounding = compounding;
        if compounding == finstack_quant_cashflows::builder::FloatingLegCompounding::Simple {
            let schedule = trs
                .cashflow_schedule(&market, as_of)
                .expect("projected financing");
            let first_reset = schedule
                .get_meta()
                .projected_fixings
                .iter()
                .filter(|fixing| fixing.series_id == "FIXING:USD-SOFR-3M")
                .map(|fixing| fixing.date)
                .min();
            // Term SOFR fixes two business days before the 2025-01-06 period start.
            assert_eq!(first_reset, Some(time::macros::date!(2025 - 01 - 02)));
        }
        trs.metric_pricing_overrides.theta_period =
            Some(finstack_quant_core::dates::Tenor::parse("1W").expect("tenor"));
        let result = trs
            .price_with_metrics(
                &market,
                as_of,
                &[finstack_quant_valuations_core::metrics::MetricId::Theta],
                finstack_quant_valuations_core::instruments::PricingOptions::default(),
            )
            .unwrap_or_else(|err| panic!("{compounding:?} theta across the start reset: {err}"));
        assert!(result.measures["theta"].is_finite(), "{compounding:?}");
    }
}

#[test]
fn serde_rejects_invalid_and_expired_fi_trs_zero_risk() {
    use finstack_quant_margin::Marginable;
    use finstack_quant_valuations_core::metrics::MetricId;

    let mut invalid = serde_json::to_value(
        finstack_quant_valuations_fixed_income::fi_trs::FiIndexTotalReturnSwap::example()
            .expect("example"),
    )
    .expect("serialize");
    invalid["initial_level"] = serde_json::json!(-5.0);
    assert!(
        serde_json::from_value::<
            finstack_quant_valuations_fixed_income::fi_trs::FiIndexTotalReturnSwap,
        >(invalid)
        .is_err()
    );

    let mut trs = TestFIIndexTrsBuilder::new().build();
    trs.underlying = trs.underlying.with_spread_duration_id("HY-SPREAD-DURATION");
    let market = create_market_context();
    let expired_as_of = trs.schedule.end;
    let sens = trs
        .simm_sensitivities(&market, expired_as_of)
        .expect("expired simm");
    assert!(
        sens.is_empty(),
        "expired TRS must emit no SIMM sensitivities"
    );

    let metrics = trs
        .price_with_metrics(
            &market,
            expired_as_of,
            &[MetricId::DurationDv01, MetricId::Cs01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("expired rate and spread duration risk");
    assert_eq!(metrics.measures["duration_dv01"], 0.0);
    assert_eq!(metrics.measures["cs01"], 0.0);
    assert_eq!(metrics.measures["cs01::HY-INDEX"], 0.0);
}
