//! Regression cases for the model crate's affine bond reconstruction.
//! Price per unit face. The analytic values were tabulated offline on
//! 2026-12-16 from Brigo & Mercurio (2006), §3.3.1, eqs. 3.39–3.40.

use finstack_quant_core::dates::DayCount;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_models::rates::hull_white::{HullWhiteCalibrationParams, hw_b, hw_ln_a};
use finstack_quant_models::rates::hw1f::Hw1fTermForward;
use time::macros::date;

#[test]
fn reconstructed_bond_rejects_invalid_curve_samples() {
    for invalid in [f64::NAN, f64::INFINITY, 0., -1.] {
        assert!(hw_ln_a(0.1, 0.01, 1., 2., &|_| invalid).is_err());
    }
}

#[test]
fn test_hw_bond_price_b_factor() {
    assert!((hw_b(0.1, 0., 1.) - 0.9516258196404043).abs() < 1e-10);
}

#[test]
fn test_bond_price_exact_a_reproduces_curve_non_flat() {
    // Humped instantaneous forwards f(t) = 2% + 3% t exp(-0.4t).
    // Include a short left segment at each observation to supply f(t)
    // exactly to the log-linear curve's left-derivative convention.
    let as_of = date!(2025 - 01 - 01);
    let curve = DiscountCurve::builder("HUMP")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .knots([
            (0., 1.),
            (0.4, 0.9899929229367032),
            (0.5, 0.9868022832303656),
            (0.9, 0.9728454697275145),
            (1., 0.9689512403481019),
            (2., 0.9269538725207063),
            (2.4, 0.909567457635461),
            (2.5, 0.9052490230327092),
            (3., 0.8840360933591354),
            (3.9, 0.8481882378207116),
            (4., 0.8444451897230063),
            (5., 0.809471346380675),
            (7., 0.7526365550033426),
        ])
        .build()
        .expect("curve");
    let fwd = Hw1fTermForward::new(
        HullWhiteCalibrationParams {
            kappa: 0.2,
            sigma: 0.015,
        },
        &curve,
        as_of,
    )
    .unwrap();
    for (t, tau, r, expected) in [
        (0.5, 1.5, 0.032280961296169725, 0.9392707410963856),
        (1., 2., 0.04010960138106918, 0.9121340206530181),
        (2.5, 2.5, 0.047590958087858175, 0.8935823366906183),
        (4., 3., 0.044227582159358646, 0.8902617531428597),
    ] {
        let price = fwd
            .period_coeffs(t, tau, tau)
            .expect("curve")
            .discount_factor(r);
        assert!(
            (price - expected).abs() < 1e-9,
            "t={t}, tenor={tau}, price={price}"
        );
    }
}

#[test]
fn test_bond_price_reprices_curve_at_t0() {
    // Quadratic log D(t) = -0.025t - 0.005t², with initial forward 2.5%.
    let as_of = date!(2025 - 01 - 01);
    let bonds = [
        (0.25, 0.9934589861764217),
        (1., 0.9704455335485082),
        (5., 0.7788007830714049),
        (10., 0.4723665527410147),
    ];
    let curve = DiscountCurve::builder("QUAD")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .knots(
            [(0., 1.), (0.1, 0.9975031223974601)]
                .into_iter()
                .chain(bonds),
        )
        .build()
        .expect("curve");
    let fwd = Hw1fTermForward::new(
        HullWhiteCalibrationParams {
            kappa: 0.15,
            sigma: 0.01,
        },
        &curve,
        as_of,
    )
    .unwrap();
    for (maturity, expected) in bonds {
        let price = fwd
            .period_coeffs(0., maturity, maturity)
            .expect("curve")
            .discount_factor(0.025);
        assert!(
            (price - expected).abs() < 1e-6,
            "maturity={maturity}, price={price}"
        );
    }
}
