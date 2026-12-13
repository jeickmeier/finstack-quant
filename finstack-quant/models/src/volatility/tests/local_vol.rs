use super::test_support::{SKEWED, forwards, linspace};
use super::*;
use crate::volatility::arbitrage::{ArbitrageCheckConfig, check_surface};
use finstack_quant_core::market_data::surfaces::VolInterpolationMode;

const EXPIRIES: [f64; 4] = [0.25, 0.5, 1.0, 2.0];
const STRIKES: [f64; 7] = [70.0, 80.0, 90.0, 100.0, 110.0, 120.0, 130.0];

/// Coarse arbitrage-free skewed surface under a 2% carry.
fn test_surface() -> (VolSurface, Vec<f64>) {
    let forwards = forwards(100.0, 0.02, &EXPIRIES);
    (SKEWED.surface(&EXPIRIES, &STRIKES, &forwards), forwards)
}

fn flat_surface(expiries: &[f64], strikes: &[f64], vol: f64) -> VolSurface {
    VolSurface::from_grid(
        "FLAT",
        expiries,
        strikes,
        &vec![vol; expiries.len() * strikes.len()],
        VolGridOpts {
            secondary_axis: VolSurfaceAxis::Strike,
            quote_type: VolQuoteType::BlackLognormal,
            interpolation_mode: VolInterpolationMode::Vol,
        },
        None,
    )
    .expect("flat surface should build")
}

#[test]
fn test_surface_passes_the_arbitrage_checks() {
    let (surface, forwards) = test_surface();
    let report = check_surface(
        &surface,
        &ArbitrageCheckConfig {
            total_variance_abs_tol: Some(1e-10),
            check_local_vol_density: true,
            forward_prices: Some(forwards),
            ..ArbitrageCheckConfig::default()
        },
    )
    .expect("arbitrage check runs");
    assert_ne!(
        report.status,
        crate::volatility::arbitrage::ArbitrageStatus::Failed,
        "{:?}",
        report.violations
    );
}

#[test]
fn local_vol_rejects_unsupported_conventions_before_smoothing() {
    let (base, forwards) = test_surface();
    let shifted = VolSurface::from_grid(
        base.id(),
        base.expiries(),
        base.secondary_values(),
        base.vols(),
        VolGridOpts {
            secondary_axis: VolSurfaceAxis::Strike,
            quote_type: VolQuoteType::ShiftedBlackLognormal,
            interpolation_mode: VolInterpolationMode::Vol,
        },
        Some(&[20.0; 4]),
    )
    .expect("shifted surface");
    let normal = VolSurface::from_grid(
        base.id(),
        base.expiries(),
        base.secondary_values(),
        base.vols(),
        VolGridOpts {
            secondary_axis: VolSurfaceAxis::Strike,
            quote_type: VolQuoteType::Normal,
            interpolation_mode: VolInterpolationMode::Vol,
        },
        None,
    )
    .expect("normal surface");
    let tenor_grid = VolSurface::from_grid(
        base.id(),
        base.expiries(),
        base.secondary_values(),
        base.vols(),
        VolGridOpts {
            secondary_axis: VolSurfaceAxis::Tenor,
            quote_type: VolQuoteType::BlackLognormal,
            interpolation_mode: VolInterpolationMode::Vol,
        },
        None,
    )
    .expect("tenor surface");
    for surface in [shifted, normal, tenor_grid] {
        let expected_error = LocalVolSurface::from_implied_vol(
            &surface,
            &forwards,
            crate::volatility::local_vol::ImpliedWingPolicy::Flat,
        )
        .expect_err("unshifted Black extraction must reject incompatible metadata")
        .to_string();
        for width in [0.0, 7.5] {
            let smoothed_error = LocalVolSurface::from_implied_vol_smoothed(
                &surface,
                &forwards,
                width,
                crate::volatility::local_vol::ImpliedWingPolicy::Flat,
            )
            .expect_err("smoothing must preserve and enforce input convention")
            .to_string();
            assert_eq!(smoothed_error, expected_error);
        }
    }
}

#[test]
fn local_vol_rejects_bad_forwards_and_thin_grids() {
    let (surface, forwards) = test_surface();
    for bad in [
        vec![100.0],
        vec![100.0, 100.0, 100.0, f64::NAN],
        vec![100.0, 100.0, 0.0, 100.0],
        vec![100.0, -1.0, 100.0, 100.0],
    ] {
        let error = LocalVolSurface::from_implied_vol(
            &surface,
            &bad,
            crate::volatility::local_vol::ImpliedWingPolicy::Flat,
        )
        .expect_err("invalid forwards must be rejected");
        assert!(error.to_string().contains("forward"), "{error}");
    }

    let one_expiry = flat_surface(&[1.0], &[80.0, 90.0, 100.0, 110.0, 120.0], 0.2);
    assert!(
        LocalVolSurface::from_implied_vol(
            &one_expiry,
            &[100.0],
            crate::volatility::local_vol::ImpliedWingPolicy::Flat
        )
        .is_err()
    );
    let two_strikes = flat_surface(&[1.0, 2.0], &[90.0, 110.0], 0.2);
    assert!(
        LocalVolSurface::from_implied_vol(
            &two_strikes,
            &[100.0, 100.0],
            crate::volatility::local_vol::ImpliedWingPolicy::Flat
        )
        .is_err()
    );
    assert!(
        LocalVolSurface::from_implied_vol(
            &surface,
            &forwards,
            crate::volatility::local_vol::ImpliedWingPolicy::Flat
        )
        .is_ok()
    );
}

/// Pins the row-major (expiry = slow axis, strike = fast axis) storage
/// contract on an asymmetric grid, so a transposed index would be caught
/// rather than silently returning a neighbouring cell's volatility.
#[test]
fn local_vol_grid_is_row_major_expiry_slow_strike_fast() {
    let (surface, forwards) = test_surface();
    let lv = LocalVolSurface::from_implied_vol(
        &surface,
        &forwards,
        crate::volatility::local_vol::ImpliedWingPolicy::Flat,
    )
    .expect("extraction should succeed");

    // 4 expiries x 7 strikes: a transposition would report (7, 4).
    assert_eq!(lv.grid_shape(), (4, 7));
    assert_eq!(lv.expiries(), EXPIRIES);
    assert_eq!(lv.strikes(), STRIKES);
    assert_eq!(lv.local_vols().len(), 28);
    assert_eq!(lv.value(EXPIRIES[1], STRIKES[5]), lv.local_vols()[7 + 5]);

    // Query with the axes swapped: 0.5 is a valid expiry and 100.0 a valid
    // strike, but 100.0 is far outside the expiry axis and 0.5 far below
    // the strike axis, so both clamp to the (max expiry, min strike)
    // corner. If the axes were transposed internally these would agree.
    let in_order = lv.value(0.5, 100.0);
    let swapped = lv.value(100.0, 0.5);
    assert!(in_order.is_finite() && swapped.is_finite());
    assert!(
        (in_order - swapped).abs() > 1e-9,
        "expiry/strike axes appear interchangeable: in_order={in_order}, swapped={swapped}"
    );
}

#[test]
fn local_vol_smoothed_rejects_negative_sigma() {
    let (surface, forwards) = test_surface();
    for width in [-1.0, f64::NAN] {
        let err = LocalVolSurface::from_implied_vol_smoothed(
            &surface,
            &forwards,
            width,
            crate::volatility::local_vol::ImpliedWingPolicy::Flat,
        )
        .expect_err("invalid smoothing width should be rejected");
        assert!(
            err.to_string().contains("sigma_strikes"),
            "unexpected error: {err}"
        );
    }
}

#[test]
fn local_vol_smoothed_zero_sigma_matches_unsmoothed() {
    let (surface, forwards) = test_surface();
    let unsmoothed = LocalVolSurface::from_implied_vol(
        &surface,
        &forwards,
        crate::volatility::local_vol::ImpliedWingPolicy::Flat,
    )
    .expect("extraction should succeed");
    let smoothed = LocalVolSurface::from_implied_vol_smoothed(
        &surface,
        &forwards,
        0.0,
        crate::volatility::local_vol::ImpliedWingPolicy::Flat,
    )
    .expect("zero smoothing should delegate to unsmoothed extractor");
    assert_eq!(smoothed, unsmoothed);
}

#[test]
fn local_vol_smoothed_positive_sigma_flattens_the_skew() {
    let (surface, forwards) = test_surface();
    let raw = LocalVolSurface::from_implied_vol(
        &surface,
        &forwards,
        crate::volatility::local_vol::ImpliedWingPolicy::Flat,
    )
    .expect("raw");
    let lv = LocalVolSurface::from_implied_vol_smoothed(
        &surface,
        &forwards,
        15.0,
        crate::volatility::local_vol::ImpliedWingPolicy::Flat,
    )
    .expect("positive smoothing should succeed");

    assert!(lv.local_vols().iter().all(|v| *v > 0.0 && v.is_finite()));
    let skew = |surface: &LocalVolSurface| surface.value(1.0, 80.0) - surface.value(1.0, 120.0);
    assert!(skew(&raw) > 0.0);
    assert!(
        skew(&lv) < skew(&raw),
        "smoothing should flatten the skew: {} vs {}",
        skew(&lv),
        skew(&raw)
    );
}

#[test]
fn local_vol_interpolates_bilinearly_and_extrapolates_flat() {
    let lv = LocalVolSurface::new(
        vec![1.0, 2.0],
        vec![100.0, 200.0],
        vec![0.10, 0.20, 0.30, 0.40],
    )
    .expect("valid grid");

    assert!((lv.value(1.5, 150.0) - 0.25).abs() < 1e-15);
    assert!((lv.value(1.0, 125.0) - 0.125).abs() < 1e-15);
    assert!((lv.value(1.25, 200.0) - 0.25).abs() < 1e-15);
    // Flat outside the grid, on each side of each axis.
    assert_eq!(lv.value(0.0, 50.0), 0.10);
    assert_eq!(lv.value(5.0, 50.0), 0.30);
    assert_eq!(lv.value(0.5, 1e6), 0.20);
    assert_eq!(lv.value(9.0, 1e6), 0.40);
    assert!(lv.value(f64::NAN, 100.0).is_nan());

    let single = LocalVolSurface::new(vec![1.0], vec![100.0], vec![0.3]).expect("one node");
    assert_eq!(single.value(0.2, 80.0), 0.3);
    assert_eq!(single.value(3.0, 120.0), 0.3);
}

#[test]
fn local_vol_new_and_serde_enforce_the_grid_invariants() {
    for (expiries, strikes, vols) in [
        (vec![], vec![100.0], vec![]),
        (vec![1.0], vec![], vec![]),
        (vec![1.0, 1.0], vec![100.0], vec![0.2, 0.2]),
        (vec![2.0, 1.0], vec![100.0], vec![0.2, 0.2]),
        (vec![-1.0, 1.0], vec![100.0], vec![0.2, 0.2]),
        (vec![1.0], vec![0.0, 100.0], vec![0.2, 0.2]),
        (vec![1.0], vec![100.0, f64::INFINITY], vec![0.2, 0.2]),
        (vec![1.0], vec![100.0, 110.0], vec![0.2]),
        (vec![1.0], vec![100.0, 110.0], vec![0.2, -0.1]),
        (vec![1.0], vec![100.0, 110.0], vec![0.2, f64::NAN]),
    ] {
        assert!(
            LocalVolSurface::new(expiries.clone(), strikes.clone(), vols.clone()).is_err(),
            "({expiries:?}, {strikes:?}, {vols:?}) must be rejected"
        );
    }

    let (surface, forwards) = test_surface();
    let lv = LocalVolSurface::from_implied_vol(
        &surface,
        &forwards,
        crate::volatility::local_vol::ImpliedWingPolicy::Flat,
    )
    .expect("extraction");
    let json = serde_json::to_string(&lv).expect("serialize");
    let restored: LocalVolSurface = serde_json::from_str(&json).expect("round trip");
    assert_eq!(restored, lv);

    for bad in [
        r#"{"expiries":[1.0],"strikes":[100.0],"local_vols":[0.2],"extra":1}"#,
        r#"{"expiries":[1.0],"strikes":[100.0],"local_vols":[-0.2]}"#,
        r#"{"expiries":[1.0],"strikes":[100.0],"local_vols":[]}"#,
        r#"{"expiries":[],"strikes":[],"local_vols":[]}"#,
    ] {
        assert!(
            serde_json::from_str::<LocalVolSurface>(bad).is_err(),
            "{bad}"
        );
    }
}

/// A flat implied volatility is its own local volatility: `w = σ²T` has
/// `∂w/∂T = σ²`, no strike dependence and density one, whatever the
/// forwards are. Forward differences of a linear function are exact up to
/// rounding, so the tolerance is tight.
#[test]
fn local_vol_of_a_flat_surface_is_the_implied_vol() {
    let expiries = linspace(0.25, 2.0, 8);
    let strikes = linspace(60.0, 160.0, 21);
    let flat = flat_surface(&expiries, &strikes, 0.20);
    for carry in [0.0, 0.03, -0.02] {
        let lv = LocalVolSurface::from_implied_vol(
            &flat,
            &forwards(100.0, carry, &expiries),
            crate::volatility::local_vol::ImpliedWingPolicy::Flat,
        )
        .expect("extraction should succeed");
        for (index, vol) in lv.local_vols().iter().enumerate() {
            assert!(
                (vol - 0.20).abs() < 1e-12,
                "carry {carry}, node {index}: local vol {vol}"
            );
        }
        assert!((lv.value(0.77, 93.0) - 0.20).abs() < 1e-12);
    }
}

/// Against the exact SSVI local volatility on a fine grid with sloped
/// forwards. Interior nodes use second-order central differences.
#[test]
fn local_vol_matches_the_exact_ssvi_local_vol() {
    let expiries = linspace(0.1, 2.0, 77);
    let strikes = linspace(50.0, 170.0, 241);
    let forwards = forwards(100.0, 0.02, &expiries);
    let surface = SKEWED.surface(&expiries, &strikes, &forwards);
    let lv = LocalVolSurface::from_implied_vol(
        &surface,
        &forwards,
        crate::volatility::local_vol::ImpliedWingPolicy::Flat,
    )
    .expect("extraction");

    let mut worst: f64 = 0.0;
    for (ei, &t) in expiries.iter().enumerate() {
        // Skip the edge rows and columns, which use one-sided differences.
        if ei == 0 || ei == expiries.len() - 1 {
            continue;
        }
        for &strike in &strikes[1..strikes.len() - 1] {
            // Within about three standard deviations of the forward.
            let k = (strike / forwards[ei]).ln();
            if k.abs() > 3.0 * 0.2 * t.sqrt() {
                continue;
            }
            let exact = SKEWED.local_vol(k, t);
            worst = worst.max((lv.value(t, strike) - exact).abs());
        }
    }
    // Measured 3.7e-4 (under four basis points of volatility), at the short end.
    assert!(worst < 5e-4, "worst local-vol error {worst}");
}

/// Per-expiry forwards matter: holding the same cash-strike quotes but
/// declaring a carry changes the fixed-moneyness time derivative.
#[test]
fn local_vol_depends_on_the_forward_term_structure() {
    // w(K,T) = 0.04 T + 0.01 ln(K / 100). The center forward remains
    // 100, so **only** the fixed-moneyness time derivative changes.
    // The remapped strikes are exact nodes in both neighboring rows.
    let expiries = [0.5, 1.0, 1.5];
    let strikes = [50.0_f64, 100.0, 200.0];
    let mut builder = VolSurface::builder("CARRY")
        .expiries(&expiries)
        .secondary_values(&strikes)
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol);
    for t in expiries {
        builder = builder.row(&strikes.map(|k| (0.04 + 0.01 * (k / 100.0).ln() / t).sqrt()));
    }
    let surface = builder.build().expect("surface");
    let density = 1.0 - 0.25 * (0.25 + 1.0 / 0.04) * 0.01_f64.powi(2);
    for (forwards, slope) in [
        ([50.0, 100.0, 200.0], 0.04 + 0.02 * std::f64::consts::LN_2),
        ([100.0; 3], 0.04),
    ] {
        let local = LocalVolSurface::from_implied_vol(
            &surface,
            &forwards,
            crate::volatility::local_vol::ImpliedWingPolicy::Flat,
        )
        .expect("positive local variance");
        assert!((local.value(1.0, 100.0) - (slope / density).sqrt()).abs() < 1e-13);
    }
}

/// The surface of the type-level doc example.
#[test]
fn local_vol_of_a_cash_strike_skew_is_steeper_than_the_implied_skew() {
    let smile = [0.24, 0.22, 0.20, 0.19, 0.185];
    let strikes = [80.0, 90.0, 100.0, 110.0, 120.0];
    let mut builder = VolSurface::builder("SKEW")
        .expiries(&EXPIRIES)
        .secondary_values(&strikes)
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol);
    for _ in &EXPIRIES {
        builder = builder.row(&smile);
    }
    let surface = builder.build().expect("surface should build");
    let lv = LocalVolSurface::from_implied_vol(
        &surface,
        &forwards(100.0, 0.02, &EXPIRIES),
        crate::volatility::local_vol::ImpliedWingPolicy::Flat,
    )
    .expect("extraction should succeed");
    assert_eq!(lv.grid_shape(), (4, 5));
    assert!(lv.value(1.0, 90.0) - lv.value(1.0, 110.0) > 0.22 - 0.19);

    // The fixture of the Python and WASM tests and of their parity case.
    let host_forwards = [100.5, 101.0, 102.0, 104.0];
    let host = LocalVolSurface::from_implied_vol(
        &surface,
        &host_forwards,
        crate::volatility::local_vol::ImpliedWingPolicy::Flat,
    )
    .expect("host fixture extracts");
    assert!(host.value(1.0, 90.0) - host.value(1.0, 110.0) > 0.22 - 0.19);
    let smoothed = LocalVolSurface::from_implied_vol_smoothed(
        &surface,
        &host_forwards,
        10.0,
        crate::volatility::local_vol::ImpliedWingPolicy::Flat,
    )
    .expect("smoothed host fixture extracts");
    assert!(
        smoothed.value(1.0, 80.0) - smoothed.value(1.0, 120.0)
            < host.value(1.0, 80.0) - host.value(1.0, 120.0)
    );
}

#[test]
fn local_vol_rejects_calendar_arbitrage_naming_the_node() {
    let surface = VolSurface::builder("CALENDAR-BAD")
        .expiries(&[0.5, 1.0, 2.0])
        .secondary_values(&[80.0, 90.0, 100.0, 110.0, 120.0])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&[0.25, 0.25, 0.25, 0.25, 0.25])
        .row(&[0.25, 0.25, 0.25, 0.25, 0.25])
        .row(&[0.15, 0.15, 0.15, 0.15, 0.15])
        .build()
        .expect("surface should build");
    let error = LocalVolSurface::from_implied_vol(
        &surface,
        &[100.0; 3],
        crate::volatility::local_vol::ImpliedWingPolicy::Flat,
    )
    .expect_err("total variance falls from T=1 to T=2, seen by the backward difference at T=2")
    .to_string();
    assert!(
        error.contains("calendar arbitrage") && error.contains("expiry 2, strike 80"),
        "{error}"
    );
}

#[test]
fn local_vol_rejects_butterfly_arbitrage_naming_the_node() {
    let surface = VolSurface::builder("BUTTERFLY-BAD")
        .expiries(&[0.5, 1.0, 2.0])
        .secondary_values(&[70.0, 85.0, 100.0, 115.0, 130.0])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&[0.20, 0.45, 0.20, 0.45, 0.20])
        .row(&[0.21, 0.46, 0.21, 0.46, 0.21])
        .row(&[0.22, 0.47, 0.22, 0.47, 0.22])
        .build()
        .expect("surface should build");
    let error = LocalVolSurface::from_implied_vol(
        &surface,
        &[100.0; 3],
        crate::volatility::local_vol::ImpliedWingPolicy::Flat,
    )
    .expect_err("a concave smile has negative density")
    .to_string();
    assert!(
        error.contains("butterfly arbitrage") && error.contains("expiry 0.5"),
        "{error}"
    );
    // Heavy smoothing removes the oscillation and the surface extracts.
    LocalVolSurface::from_implied_vol_smoothed(
        &surface,
        &[100.0; 3],
        60.0,
        crate::volatility::local_vol::ImpliedWingPolicy::Flat,
    )
    .expect("smoothed surface is arbitrage-free");
}
