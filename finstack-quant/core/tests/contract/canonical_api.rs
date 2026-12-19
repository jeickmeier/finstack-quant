//! Tests for canonical API behavior.
//!
//! These tests verify consistent results and proper error handling
//! for core financial computation APIs.
//!
//! # Test Structure
//!
//! Tests are organized by module:
//! - **NPV**: Tests for `npv()` with various discount curves
//! - **IRR**: Tests for `irr()` and `xirr()`
//! - **Quadrature**: Tests for `GaussHermiteQuadrature::new()`

use finstack_quant_core::cashflow::{irr, npv, xirr};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::integration::GaussHermiteQuadrature;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::Money;
use time::Month;

/// 60-digit Decimal annual discounting with exact calendar day counts.
/// Dollar amounts allow binary64 interpolation and decimal conversion error.
const USD_TOLERANCE: f64 = 1e-9;

/// A zero rate discounts at exactly one: the value is the sum of the flows.
const ZERO_RATE_TOLERANCE: f64 = 1e-12;

/// Tolerance for IRR comparisons (solver tolerance).
const IRR_TOLERANCE: f64 = 1e-6;

/// Helper to create dates.
fn d(year: i32, month: u8, day: u8) -> Date {
    Date::from_calendar_date(year, Month::try_from(month).unwrap(), day).unwrap()
}

/// Annual zero quote with a flat log-linear tail.
fn annual_curve(id: &str, base: Date, rate: f64, day_count: DayCount) -> DiscountCurve {
    DiscountCurve::from_zero_rates(
        id,
        base,
        &[(1.0, rate)],
        finstack_quant_core::math::Compounding::Periodic(std::num::NonZeroU32::MIN),
        day_count,
        InterpStyle::LogLinear,
        ExtrapolationPolicy::Extend,
    )
    .expect("valid annual zero rate")
}

// NPV Tests (Canonical API)

mod npv_tests {
    use super::*;

    /// Test NPV with a flat discount curve (the canonical approach).
    #[test]
    fn npv_with_flat_curve() {
        let base = d(2024, 1, 1);
        let flows = vec![
            (
                base,
                Money::new(-100_000.0, Currency::USD).expect("valid money fixture"),
            ),
            (
                d(2025, 1, 1),
                Money::new(110_000.0, Currency::USD).expect("valid money fixture"),
            ),
        ];
        let curve = annual_curve("TEST", base, 0.05, DayCount::Act365F);
        // The redemption falls 366 days after the investment.
        let investment = npv(&curve, base, &flows, true).unwrap();
        let future = npv(&curve, base, &flows, false).unwrap();
        assert!((investment.amount() - 4_747.901_997_724_368).abs() < USD_TOLERANCE);
        assert!((future.amount() - 104_747.901_997_724_37).abs() < USD_TOLERANCE);
    }

    /// Test NPV across various discount rates.
    #[test]
    fn npv_various_rates() {
        let base = d(2024, 1, 1);
        let flows = vec![
            (
                base,
                Money::new(-50_000.0, Currency::USD).expect("valid money fixture"),
            ),
            (
                d(2024, 7, 1),
                Money::new(25_000.0, Currency::USD).expect("valid money fixture"),
            ),
            (
                d(2025, 1, 1),
                Money::new(30_000.0, Currency::USD).expect("valid money fixture"),
            ),
        ];

        // 182 and 366 days on the ACT/365F clock.
        for (rate, included, excluded) in [
            (0.0, 5000.0, 55000.0),
            (0.01, 4_578.429_401_199_751, 54_578.429_401_199_75),
            (0.05, 2_966.742_141_510_424_5, 52_966.742_141_510_425),
            (0.1, 1_105.283_726_064_57, 51_105.283_726_064_57),
            (0.25, -3_647.152_023_478_006_4, 46_352.847_976_521_996),
        ] {
            let curve = annual_curve("TEST", base, rate, DayCount::Act365F);
            for (today, expected) in [(true, included), (false, excluded)] {
                let pv = npv(&curve, base, &flows, today).unwrap();
                // At a zero rate every factor is one and the value is the
                // exact sum of the flows, so that row keeps the tight bound.
                let tolerance = if rate == 0.0 {
                    ZERO_RATE_TOLERANCE
                } else {
                    USD_TOLERANCE
                };
                assert!(
                    (pv.amount() - expected).abs() < tolerance,
                    "rate={rate}, include_today={today}, pv={pv:?}"
                );
            }
        }
    }

    /// Test NPV with different day count conventions.
    #[test]
    fn npv_different_day_counts() {
        let base = d(2024, 1, 1);
        let flows = vec![
            (
                base,
                Money::new(-100.0, Currency::USD).expect("valid money fixture"),
            ),
            (
                d(2024, 7, 1),
                Money::new(105.0, Currency::USD).expect("valid money fixture"),
            ),
        ];
        // 182 actual days or 180 under 30/360.
        for (day_count, included, excluded) in [
            (
                DayCount::Act365F,
                2.476_356_524_223_143,
                102.476_356_524_223_15,
            ),
            (
                DayCount::Act360,
                2.441_736_400_771_939_8,
                102.441_736_400_771_94,
            ),
            (
                DayCount::Thirty360,
                2.469_507_659_595_983_7,
                102.469_507_659_595_99,
            ),
        ] {
            let curve = annual_curve("TEST", base, 0.05, day_count);
            for (today, expected) in [(true, included), (false, excluded)] {
                let pv = npv(&curve, base, &flows, today).unwrap();
                assert!(
                    (pv.amount() - expected).abs() < 1e-12,
                    "day_count={day_count:?}, include_today={today}, pv={pv:?}"
                );
            }
        }
    }
}

// IRR Tests (Canonical API)

mod irr_tests {
    use super::*;

    /// Periodic IRR takes no guess (record 017 #7): a par-like stream
    /// returns its coupon rate.
    #[test]
    fn periodic_irr_is_canonical() {
        let flows = [-100.0, 10.0, 10.0, 10.0, 110.0];
        let rate = irr(&flows).unwrap();
        assert!(
            (rate - 0.10).abs() < IRR_TOLERANCE,
            "par stream should return its 10% coupon: {rate}"
        );
    }

    /// Test IRR with various cashflow patterns.
    #[test]
    fn dated_irr_various_patterns() {
        let test_cases = vec![
            // Simple: invest, receive
            vec![(d(2024, 1, 1), -100_000.0), (d(2025, 1, 1), 110_000.0)],
            // Multiple distributions
            vec![
                (d(2024, 1, 1), -100_000.0),
                (d(2024, 6, 1), 30_000.0),
                (d(2025, 1, 1), 80_000.0),
            ],
            // High return
            vec![(d(2024, 1, 1), -50_000.0), (d(2025, 1, 1), 150_000.0)],
            // Low return
            vec![(d(2024, 1, 1), -100_000.0), (d(2025, 1, 1), 101_000.0)],
        ];

        // ACT/365F roots from independent 60-digit Decimal bisection.
        let roots = [
            0.099_713_585_934_141_24,
            0.120_314_617_509_533_48,
            1.991_008_482_788_446_4,
            0.009_972_541_809_967_095,
        ];
        assert_eq!(test_cases.len(), roots.len());
        for (flows, expected) in test_cases.into_iter().zip(roots) {
            let rate = xirr(&flows).unwrap();
            assert!((rate - expected).abs() < 1e-10, "rate={rate}");
        }
    }

    /// XIRR has one clock, ACT/365F (record 017 #3): 182 days are 182/365.
    #[test]
    fn xirr_clock_is_fixed_act365f() {
        let flows: Vec<(Date, f64)> = vec![(d(2024, 1, 1), -100_000.0), (d(2024, 7, 1), 102_500.0)];
        let rate = xirr(&flows).unwrap();
        assert!((rate - 0.050_767_551_846_438_025).abs() < 1e-10);
    }
}

// Gauss-Hermite Quadrature Tests (Canonical API)

mod quadrature_tests {
    use super::*;

    /// Test creating quadrature with all supported orders.
    #[test]
    fn new_supported_orders() {
        for order in [5, 7, 10, 15, 20] {
            let quad = GaussHermiteQuadrature::new(order).expect("valid order");
            assert_eq!(
                quad.get_points().len(),
                order,
                "Order {} should have {} points",
                order,
                order
            );
        }
    }

    /// Test integration correctness with known integrals.
    #[test]
    fn quadrature_integration_correctness() {
        // E[X²] = 1 for standard normal
        let expected_x2 = 1.0;
        // E[X⁴] = 3 for standard normal
        let expected_x4 = 3.0;

        for order in [5, 7, 10, 15, 20] {
            let quad = GaussHermiteQuadrature::new(order).expect("valid order");

            let result_x2 = quad.integrate(|x| Ok(x * x)).expect("finite integral");
            let result_x4 = quad.integrate(|x| Ok(x.powi(4))).expect("finite integral");

            // All supported orders are exact for x² (degree 2) and x⁴ (degree 4)
            // because n-point GH is exact for polynomials of degree ≤ 2n-1, and our
            // minimum supported order is 5 (exact up to degree 9).
            let tolerance_x2 = 1e-10;
            let tolerance_x4 = 1e-10;

            assert!(
                (result_x2 - expected_x2).abs() < tolerance_x2,
                "Order {}: E[X²] should be ~1.0, got {}",
                order,
                result_x2
            );
            assert!(
                (result_x4 - expected_x4).abs() < tolerance_x4,
                "Order {}: E[X⁴] should be ~3.0, got {}",
                order,
                result_x4
            );
        }
    }

    /// Test that `new()` returns `Err` for unsupported orders.
    #[test]
    fn new_rejects_unsupported_orders() {
        let unsupported = [
            0, 1, 2, 3, 4, 6, 8, 9, 11, 12, 13, 14, 16, 17, 18, 19, 21, 100,
        ];

        for order in unsupported {
            assert!(
                GaussHermiteQuadrature::new(order).is_err(),
                "Order {} should be unsupported",
                order
            );
        }
    }
}
