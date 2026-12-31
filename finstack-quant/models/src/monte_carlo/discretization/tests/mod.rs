use super::cheyette_rough::CheyetteRoughFrozenAmplitude;
use super::exact::ExactGbm;
use super::lmm_predictor_corrector::LmmPredictorCorrector;
use super::rough_bergomi::RoughBergomiEuler;
use super::rough_heston::RoughHestonHybrid;
use crate::monte_carlo::process::cheyette_rough::BaseVolatility;
use crate::monte_carlo::process::cheyette_rough::{
    CheyetteRoughVolParams, CheyetteRoughVolProcess,
};
use crate::monte_carlo::process::gbm::{GbmParams, GbmProcess};
use crate::monte_carlo::process::lmm::{LmmParams, LmmProcess};
use crate::monte_carlo::process::rough_bergomi::{RoughBergomiParams, RoughBergomiProcess};
use crate::monte_carlo::process::rough_heston::{RoughHestonParams, RoughHestonProcess};
use crate::monte_carlo::traits::Discretization;
use crate::volatility::heston::HestonParams;
use finstack_quant_core::market_data::term_structures::ForwardVarianceCurve;
use finstack_quant_core::math::fractional::HurstExponent;

#[test]
fn work_size_matches_scheme_layout() {
    let grid = finstack_quant_core::math::time_grid::TimeGrid::uniform(1., 1).unwrap();
    let hurst = HurstExponent::new(0.1).expect("valid hurst");

    let gbm = GbmProcess::new(GbmParams::new(0.05, 0.02, 0.2).expect("valid gbm"));
    assert_eq!(ExactGbm::new().work_size(&gbm), 0);

    let cheyette = CheyetteRoughVolProcess::new(
        CheyetteRoughVolParams::new(
            0.03,
            BaseVolatility::flat(0.005).expect("valid flat curve"),
            hurst,
            1.5,
            -0.3,
            &[(0.0, 0.02), (10.0, 0.03)],
        )
        .expect("valid cheyette"),
    );
    assert_eq!(
        CheyetteRoughFrozenAmplitude::new(&cheyette, &grid)
            .unwrap()
            .work_size(&cheyette),
        3
    );

    let bergomi = RoughBergomiProcess::new(
        RoughBergomiParams::new(
            0.05,
            0.02,
            hurst,
            1.9,
            -0.9,
            ForwardVarianceCurve::flat(0.04).expect("valid flat curve"),
        )
        .expect("valid bergomi"),
    );
    assert_eq!(
        RoughBergomiEuler::new(&bergomi, &grid)
            .unwrap()
            .work_size(&bergomi),
        3
    );

    let lmm = LmmProcess::new(LmmParams {
        num_forwards: 3,
        num_factors: 2,
        tenors: vec![0.0, 1.0, 2.0, 3.0],
        accrual_factors: vec![1.0, 1.0, 1.0],
        displacements: vec![0.005, 0.005, 0.005],
        vol_times: vec![],
        vol_values: vec![vec![
            [0.15, 0.05, 0.0],
            [0.12, 0.08, 0.0],
            [0.10, 0.10, 0.0],
        ]],
        initial_forwards: vec![0.03, 0.03, 0.03],
    })
    .expect("valid LMM");
    assert_eq!(LmmPredictorCorrector::new().work_size(&lmm), 9);

    let heston = RoughHestonProcess::new(
        RoughHestonParams::new(
            0.05,
            0.02,
            hurst,
            HestonParams::new(0.04, 2.0, 0.04, 0.3, -0.7).expect("valid Heston parameters"),
        )
        .expect("valid rough model"),
    );
    let times: Vec<f64> = (0..=50).map(|i| i as f64 / 50.0).collect();
    let hybrid = RoughHestonHybrid::new(&times, &heston).expect("valid hybrid");
    // One history rate per cell.
    assert_eq!(hybrid.work_size(&heston), 50);
}
