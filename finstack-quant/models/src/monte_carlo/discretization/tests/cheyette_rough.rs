use super::*;
use crate::monte_carlo::process::cheyette_rough::{BaseVolatility, CheyetteRoughVolParams};
use finstack_quant_core::math::fractional::HurstExponent;

fn model(kappa: f64, base: BaseVolatility, rho: f64) -> Result<CheyetteRoughVolProcess> {
    Ok(CheyetteRoughVolProcess::new(CheyetteRoughVolParams::new(
        kappa,
        base,
        HurstExponent::new(0.25)?,
        0.,
        rho,
        &[(1., -0.02), (3., 0.04)],
    )?))
}

#[test]
fn frozen_drift_and_projection_match_independent_integrals() -> Result<()> {
    // Record 16 frozen Gaussian integration. Allow accumulated rounding of
    // the exponential, square root and arithmetic, below 1e-15 rate units.
    for (k, h, start, mean, variance) in [
        (1., 1., 0.02, 0.01865723714529067, 0.009736734913281444),
        (0., 0.5, -0.01, 0.01125, 0.045),
    ] {
        let process = model(k, BaseVolatility::flat(0.1)?, 0.8)?;
        let grid = TimeGrid::uniform(h, 1)?;
        let scheme = CheyetteRoughFrozenAmplitude::new(&process, &grid)?;
        let mut x = [start, 0.04];
        scheme.step(&process, 0., h, &mut x, &[0., 5., 0.], &mut [0.; 3])?;
        assert!((x[0] - mean).abs() < 1e-16);
        assert!((x[1] - variance).abs() < 1e-16);
    }
    let residual = independent_loading(5.551115123125783e-17, 1.);
    assert!((residual - 1.6024689053196365e-17).abs() < 1e-32);
    Ok(())
}

#[test]
fn projected_leverage_matches_both_signs_on_refined_cells() -> Result<()> {
    // Decimal precision 50, direct OU integrals with zero opening state.
    // Record 16 has the corresponding endpoint vs full-kernel covariance.
    // Eight binary64 rounding operations and the exponential fit within
    // 1e-16 in decimal-rate units, 1e-17 in squared-rate units.
    for (width, up, down, ortho, y) in [
        (
            0.25,
            0.03563652017642434,
            -0.035_147_229_240_726_1,
            0.026979676906943154,
            0.001967346701436833,
        ),
        (
            0.015625,
            0.009923482118866257,
            -0.009921078514210984,
            0.007443122316436199,
            0.0001538338276182796,
        ),
    ] {
        for (rho, draws, expected) in [
            (0.8, [1., 0., 0.], up),
            (-0.8, [1., 0., 0.], down),
            (0.8, [0., 0., 1.], ortho),
            (-0.8, [0., 0., 1.], ortho),
        ] {
            let process = model(1., BaseVolatility::flat(0.1)?, rho)?;
            let grid = TimeGrid::uniform(width, 1)?;
            let disc = CheyetteRoughFrozenAmplitude::new(&process, &grid)?;
            let mut x = [0.; 2];
            disc.step(&process, 0., width, &mut x, &draws, &mut [0.; 3])?;
            assert!((x[0] - expected).abs() < 1e-16);
            assert!((x[1] - y).abs() < 1e-17);
        }
    }
    Ok(())
}

#[test]
fn rejects_missing_breaks_or_invalid_state_without_mutation() -> Result<()> {
    let base = BaseVolatility::from_intervals(&[(0.25, 0.), (1., 0.005)])?;
    let process = model(0., base, -1.)?;
    assert!(CheyetteRoughFrozenAmplitude::new(&process, &TimeGrid::uniform(1., 2)?).is_err());
    let grid = TimeGrid::from_times(vec![0., 0.25, 1.])?;
    let disc = CheyetteRoughFrozenAmplitude::new(&process, &grid)?;
    let mut x = [0., -0.01];
    let mut work = [0.; 4];
    assert!(
        disc.step(&process, 0., 0.25, &mut x, &[0.; 3], &mut work)
            .is_err()
    );
    assert_eq!(x, [0., -0.01]);
    assert_eq!(work, [0.; 4]);
    x = [0., 0.];
    disc.step(&process, 0., 0.25, &mut x, &[1.; 3], &mut work)?;
    assert_eq!(x, [0., 0.]);
    disc.step(&process, 0.25, 0.75, &mut x, &[1.; 3], &mut work)?;
    assert!(x[0] < 0.);
    assert!(x[1] > 0.);
    Ok(())
}
