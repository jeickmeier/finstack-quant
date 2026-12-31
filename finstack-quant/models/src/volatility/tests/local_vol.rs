use super::*;
use crate::volatility::arbitrage::{ArbitrageCheckConfig, check_surface};
use finstack_quant_core::market_data::surfaces::VolInterpolationMode;

const EXPIRIES: [f64; 4] = [0.25, 0.5, 1.0, 2.0];
const STRIKES: [f64; 7] = [70.0, 80.0, 90.0, 100.0, 110.0, 120.0, 130.0];

// Gatheral–Jacquier SSVI, 20% ATM, rho=-0.5 and eta=0.6. The coarse
// quotes and outright forwards (2% carry) were evaluated offline.
const FORWARDS: [f64; 4] = [
    100.5012520859401,
    101.00501670841679,
    102.02013400267558,
    104.08107741923882,
];
fn skew_surface(expiries: &[f64], strikes: &[f64], vols: &[f64]) -> VolSurface {
    VolSurface::from_grid(
        "SSVI",
        expiries,
        strikes,
        vols,
        VolGridOpts {
            secondary_axis: VolSurfaceAxis::Strike,
            quote_type: VolQuoteType::BlackLognormal,
            interpolation_mode: VolInterpolationMode::Vol,
        },
        None,
    )
    .expect("SSVI grid")
}
fn test_surface() -> (VolSurface, Vec<f64>) {
    let quotes = [
        0.31279417852395863,
        0.2736493471326952,
        0.23581493509591855,
        0.2015109157275538,
        0.17866762402835198,
        0.17329074246192167,
        0.17801642937060327,
        0.28314238492286264,
        0.25366238269215174,
        0.22625749595913022,
        0.20214287875801762,
        0.1841733255724609,
        0.17497315402075808,
        0.1733094571741233,
        0.2611824386581625,
        0.23952217792146557,
        0.21999622427919158,
        0.20304235256459668,
        0.18949367416327673,
        0.18014667170338633,
        0.1750290636253162,
        0.24566113482707175,
        0.23006593098539596,
        0.21627976074429187,
        0.20432521698494127,
        0.1943264091319174,
        0.18641013312839494,
        0.18058984273030843,
    ];
    (
        skew_surface(&EXPIRIES, &STRIKES, &quotes),
        FORWARDS.to_vec(),
    )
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
            None,
            None,
        )
        .expect_err("unshifted Black extraction must reject incompatible metadata")
        .to_string();
        for width in [0.0, 7.5] {
            let smoothed_error = LocalVolSurface::from_implied_vol(
                &surface,
                &forwards,
                crate::volatility::local_vol::ImpliedWingPolicy::Flat,
                None,
                Some(width),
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
            None,
            None,
        )
        .expect_err("invalid forwards must be rejected");
        assert!(error.to_string().contains("forward"), "{error}");
    }

    let one_expiry = flat_surface(&[1.0], &[80.0, 90.0, 100.0, 110.0, 120.0], 0.2);
    assert!(
        LocalVolSurface::from_implied_vol(
            &one_expiry,
            &[100.0],
            crate::volatility::local_vol::ImpliedWingPolicy::Flat,
            None,
            None
        )
        .is_err()
    );
    let two_strikes = flat_surface(&[1.0, 2.0], &[90.0, 110.0], 0.2);
    assert!(
        LocalVolSurface::from_implied_vol(
            &two_strikes,
            &[100.0, 100.0],
            crate::volatility::local_vol::ImpliedWingPolicy::Flat,
            None,
            None
        )
        .is_err()
    );
    assert!(
        LocalVolSurface::from_implied_vol(
            &surface,
            &forwards,
            crate::volatility::local_vol::ImpliedWingPolicy::Flat,
            None,
            None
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
        None,
        None,
    )
    .expect("extraction should succeed");

    // 4 expiries x 7 strikes: a transposition would report (7, 4).
    assert_eq!(lv.grid_shape(), (4, 7));
    assert_eq!(lv.expiries(), EXPIRIES);
    assert_eq!(lv.strikes(), STRIKES);
    assert_eq!(lv.local_vols().len(), 28);
    assert_eq!(
        lv.value(EXPIRIES[1], STRIKES[5], VolBoundary::Flat)
            .unwrap(),
        lv.local_vols()[7 + 5]
    );

    // Query with the axes swapped: 0.5 is a valid expiry and 100.0 a valid
    // strike, but 100.0 is far outside the expiry axis and 0.5 far below
    // the strike axis, so both clamp to the (max expiry, min strike)
    // corner. If the axes were transposed internally these would agree.
    let in_order = lv.value(0.5, 100.0, VolBoundary::Flat).unwrap();
    let swapped = lv.value(100.0, 0.5, VolBoundary::Flat).unwrap();
    assert!((lv.value(0.5, 100.0, VolBoundary::Flat).unwrap() - 0.19912350456814767).abs() < 1e-10);
    assert!((lv.value(0.5, 120.0, VolBoundary::Flat).unwrap() - 0.1621451922156107).abs() < 1e-10);
    assert!((lv.value(2.0, 70.0, VolBoundary::Flat).unwrap() - 0.28262107114045504).abs() < 1e-10);

    assert!(
        (in_order - swapped).abs() > 1e-9,
        "expiry/strike axes appear interchangeable: in_order={in_order}, swapped={swapped}"
    );
}

#[test]
fn local_vol_smoothed_rejects_negative_sigma() {
    let (surface, forwards) = test_surface();
    for width in [0.0, -1.0, f64::NAN] {
        let err = LocalVolSurface::from_implied_vol(
            &surface,
            &forwards,
            crate::volatility::local_vol::ImpliedWingPolicy::Flat,
            None,
            Some(width),
        )
        .expect_err("invalid smoothing width should be rejected");
        assert!(
            err.to_string().contains("sigma_strikes"),
            "unexpected error: {err}"
        );
    }
}

#[test]
fn singleton_uses_full_stencils_and_checks_reconstruction() {
    let surface = flat_surface(&[1., 2.], &[80., 100., 120.], 0.2);
    let forwards = [100., 110.];
    let local = LocalVolSurface::from_implied_vol(
        &surface,
        &forwards,
        ImpliedWingPolicy::Strict,
        Some([0, 1, 1, 2]),
        None,
    )
    .unwrap();
    assert_eq!(local.grid_shape(), (1, 1));
    assert!((local.value(1., 100., VolBoundary::Strict).unwrap() - 0.2).abs() < 1e-14);
    assert!(local.value(2., 100., VolBoundary::Strict).is_err());
    let mut wire = serde_json::to_value(&local).unwrap();
    assert_eq!(
        serde_json::from_value::<LocalVolSurface>(wire.clone()).unwrap(),
        local
    );
    wire["local_vols"][0] = serde_json::json!(0.3);
    assert!(serde_json::from_value::<LocalVolSurface>(wire).is_err());
    assert!(
        LocalVolSurface::from_implied_vol(
            &surface,
            &forwards,
            ImpliedWingPolicy::Flat,
            Some([1, 1, 0, 1]),
            None
        )
        .is_err()
    );
}

#[test]
fn local_vol_smoothed_positive_sigma_flattens_the_skew() {
    let (surface, forwards) = test_surface();
    let raw = LocalVolSurface::from_implied_vol(
        &surface,
        &forwards,
        crate::volatility::local_vol::ImpliedWingPolicy::Flat,
        None,
        None,
    )
    .expect("raw");
    let lv = LocalVolSurface::from_implied_vol(
        &surface,
        &forwards,
        crate::volatility::local_vol::ImpliedWingPolicy::Flat,
        None,
        Some(15.0),
    )
    .expect("positive smoothing should succeed");

    assert!(lv.local_vols().iter().all(|v| *v > 0.0 && v.is_finite()));
    // Independent NumPy quadratic fits in log strike after Gaussian averaging.
    assert!((raw.value(1.0, 80.0, VolBoundary::Flat).unwrap() - 0.26498689549497073).abs() < 1e-10);
    assert!((raw.value(1.0, 120.0, VolBoundary::Flat).unwrap() - 0.1660692893514455).abs() < 1e-10);
    assert!((lv.value(1.0, 80.0, VolBoundary::Flat).unwrap() - 0.25061870961549954).abs() < 1e-10);
    assert!((lv.value(1.0, 120.0, VolBoundary::Flat).unwrap() - 0.17257827023633932).abs() < 1e-10);
}

#[test]
fn local_vol_interpolates_bilinearly_and_extrapolates_flat() {
    let lv = LocalVolSurface::new(
        vec![1.0, 2.0],
        vec![100.0, 200.0],
        vec![0.10, 0.20, 0.30, 0.40],
    )
    .expect("valid grid");

    assert!((lv.value(1.5, 150.0, VolBoundary::Flat).unwrap() - 0.25).abs() < 1e-15);
    assert!((lv.value(1.0, 125.0, VolBoundary::Flat).unwrap() - 0.125).abs() < 1e-15);
    assert!((lv.value(1.25, 200.0, VolBoundary::Flat).unwrap() - 0.25).abs() < 1e-15);
    // Flat outside the grid, on each side of each axis.
    assert_eq!(lv.value(0.0, 50.0, VolBoundary::Flat).unwrap(), 0.10);
    assert_eq!(lv.value(5.0, 50.0, VolBoundary::Flat).unwrap(), 0.30);
    assert_eq!(lv.value(0.5, 1e6, VolBoundary::Flat).unwrap(), 0.20);
    assert_eq!(lv.value(9.0, 1e6, VolBoundary::Flat).unwrap(), 0.40);
    assert!(lv.value(f64::NAN, 100.0, VolBoundary::Flat).is_err());

    let single = LocalVolSurface::new(vec![1.0], vec![100.0], vec![0.3]).expect("one node");
    assert!(single.value(0.2, 80.0, VolBoundary::Strict).is_err());
    assert!(
        single
            .value(f64::INFINITY, 80.0, VolBoundary::Flat)
            .is_err()
    );
    assert_eq!(single.value(0.2, 80.0, VolBoundary::Flat).unwrap(), 0.3);
    assert_eq!(single.value(3.0, 120.0, VolBoundary::Flat).unwrap(), 0.3);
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
        None,
        None,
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
    let expiries = [0.25, 0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0];
    let strikes = [
        60.0, 65.0, 70.0, 75.0, 80.0, 85.0, 90.0, 95.0, 100.0, 105.0, 110.0, 115.0, 120.0, 125.0,
        130.0, 135.0, 140.0, 145.0, 150.0, 155.0, 160.0,
    ];
    let flat = flat_surface(&expiries, &strikes, 0.20);
    for (carry, forwards) in [
        (
            0.0,
            [100.0, 100.0, 100.0, 100.0, 100.0, 100.0, 100.0, 100.0],
        ),
        (
            0.03,
            [
                100.75281954445339,
                101.51130646157189,
                102.27550341644461,
                103.0454533953517,
                103.8211997081825,
                104.6027859908717,
                105.39025620785374,
                106.18365465453596,
            ],
        ),
        (
            -0.02,
            [
                99.50124791926824,
                99.0049833749168,
                98.51119396030626,
                98.01986733067552,
                97.53099120283326,
                97.04455335485082,
                96.56054162575664,
                96.07894391523232,
            ],
        ),
    ] {
        let lv = LocalVolSurface::from_implied_vol(
            &flat,
            &forwards,
            crate::volatility::local_vol::ImpliedWingPolicy::Flat,
            None,
            None,
        )
        .expect("extraction should succeed");
        for (index, vol) in lv.local_vols().iter().enumerate() {
            assert!(
                (vol - 0.20).abs() < 1e-12,
                "carry {carry}, node {index}: local vol {vol}"
            );
        }
        assert!((lv.value(0.77, 93.0, VolBoundary::Flat).unwrap() - 0.20).abs() < 1e-12);
    }
}

/// Against the exact SSVI local volatility on a fine grid with sloped
/// forwards. Interior nodes use second-order central differences.
#[test]
fn local_vol_matches_the_exact_ssvi_local_vol() {
    // The same SSVI parameters as the coarse grid. Independent five-point
    // derivatives at h=0.0001 on the continuous smile supply Dupire samples
    // within three standard deviations. The five vol bp allowance covers
    // second-order differences on the coarser production extraction grid.
    #[derive(serde::Deserialize)]
    struct Grid {
        expiries: Vec<f64>,
        strikes: Vec<f64>,
        forwards: Vec<f64>,
        quotes: Vec<f64>,
    }
    let grid: Grid = serde_json::from_str(include_str!("ssvi.json")).unwrap();
    let samples: Vec<(usize, usize, f64)> =
        serde_json::from_str(include_str!("ssvi_samples.json")).unwrap();
    let surface = skew_surface(&grid.expiries, &grid.strikes, &grid.quotes);
    let lv = LocalVolSurface::from_implied_vol(
        &surface,
        &grid.forwards,
        ImpliedWingPolicy::Flat,
        None,
        None,
    )
    .expect("extraction");
    assert_eq!(lv.grid_shape(), (77, 241));
    assert_eq!(samples.len(), 15650);
    for (i, j, expected) in samples {
        let actual = lv
            .value(grid.expiries[i], grid.strikes[j], VolBoundary::Flat)
            .unwrap();
        assert!(
            (actual - expected).abs() < 5e-4,
            "i={i} j={j} vol={actual} expected={expected}"
        );
    }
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
    let builder = VolSurface::builder("CARRY")
        .expiries(&expiries)
        .secondary_values(&strikes)
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol);
    let surface = builder
        .row(&[0.16166959017948024, 0.2, 0.23208391502040573])
        .row(&[0.1818475410732863, 0.2, 0.21663672773931814])
        .row(&[0.1880931120383387, 0.2, 0.2112367894182568])
        .build()
        .unwrap();
    for (forwards, expected) in [
        ([50.0, 100.0, 200.0], 0.2321572012043375),
        ([100.0; 3], 0.20006315490147203),
    ] {
        let local = LocalVolSurface::from_implied_vol(
            &surface,
            &forwards,
            crate::volatility::local_vol::ImpliedWingPolicy::Flat,
            None,
            None,
        )
        .expect("positive local variance");
        assert!((local.value(1.0, 100.0, VolBoundary::Flat).unwrap() - expected).abs() < 1e-13);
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
        &FORWARDS,
        crate::volatility::local_vol::ImpliedWingPolicy::Flat,
        None,
        None,
    )
    .expect("extraction should succeed");
    assert_eq!(lv.grid_shape(), (4, 5));
    assert!((lv.value(1.0, 90.0, VolBoundary::Flat).unwrap() - 0.2472006557809728).abs() < 1e-10);
    assert!((lv.value(1.0, 110.0, VolBoundary::Flat).unwrap() - 0.17467255719317476).abs() < 1e-10);

    // The fixture of the Python and WASM tests and of their parity case.
    let host_forwards = [100.5, 101.0, 102.0, 104.0];
    let host = LocalVolSurface::from_implied_vol(
        &surface,
        &host_forwards,
        crate::volatility::local_vol::ImpliedWingPolicy::Flat,
        None,
        None,
    )
    .expect("host fixture extracts");
    assert!((host.value(1.0, 80.0, VolBoundary::Flat).unwrap() - 0.2912731227799236).abs() < 1e-10);
    assert!(
        (host.value(1.0, 90.0, VolBoundary::Flat).unwrap() - 0.24725592463936838).abs() < 1e-10
    );
    assert!(
        (host.value(1.0, 110.0, VolBoundary::Flat).unwrap() - 0.17468980048786986).abs() < 1e-10
    );
    assert!(
        (host.value(1.0, 120.0, VolBoundary::Flat).unwrap() - 0.17107830176331978).abs() < 1e-10
    );

    let smoothed = LocalVolSurface::from_implied_vol(
        &surface,
        &host_forwards,
        crate::volatility::local_vol::ImpliedWingPolicy::Flat,
        None,
        Some(10.0),
    )
    .expect("smoothed host fixture extracts");
    assert!(
        (smoothed.value(1.0, 80.0, VolBoundary::Flat).unwrap() - 0.2601936237810184).abs() < 1e-10
    );
    assert!(
        (smoothed.value(1.0, 120.0, VolBoundary::Flat).unwrap() - 0.17326347031593015).abs()
            < 1e-10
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
        None,
        None,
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
        None,
        None,
    )
    .expect_err("a concave smile has negative density")
    .to_string();
    assert!(
        error.contains("butterfly arbitrage") && error.contains("expiry 0.5"),
        "{error}"
    );
    // Heavy smoothing removes the oscillation and the surface extracts.
    LocalVolSurface::from_implied_vol(
        &surface,
        &[100.0; 3],
        crate::volatility::local_vol::ImpliedWingPolicy::Flat,
        None,
        Some(60.0),
    )
    .expect("smoothed surface is arbitrage-free");
}

#[test]
fn dupire_keeps_representable_sigma_when_variance_is_out_of_range() {
    // With constant sigma the space derivatives vanish and the local
    // coefficient equals sigma, even when sigma squared cannot be stored.
    for sigma in [1e-200, 1e200] {
        let surface = flat_surface(&[1., 2.], &[80., 100., 120.], sigma);
        let local = LocalVolSurface::from_implied_vol(
            &surface,
            &[100., 100.],
            ImpliedWingPolicy::Strict,
            None,
            Some(5.),
        )
        .unwrap();
        assert_eq!(local.value(1., 100., VolBoundary::Strict).unwrap(), sigma);
    }
}
