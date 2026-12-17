//! Examples of process parameters and Monte Carlo path contracts.

use crate::monte_carlo::{
    pricer::path_dependent::{SobolConstruction, SobolProfile},
    process::{
        brownian::BrownianParams,
        cheyette_rough::{BaseVolatility, CheyetteRoughVolParams},
        cir::CirParams,
        gbm::GbmParams,
        lmm::LmmParams,
        local_vol::LocalVolParams,
        multi_ou::MultiOuParams,
        ou::HullWhite1FParams,
        rough_bergomi::RoughBergomiParams,
        rough_heston::RoughHestonParams,
        schwartz_smith::SchwartzSmithParams,
    },
    results::Sampling,
    simulate::{FbmSpec, PathSimulationSpec, PathSummary, ProcessSpec, SchemeSpec, TimeGridSpec},
};
use crate::volatility::{heston::HestonParams, local_vol::LocalVolSurface};
use finstack_quant_core::Result;
use finstack_quant_core::market_data::term_structures::ForwardVarianceCurve;
use finstack_quant_core::math::fractional::HurstExponent;
use finstack_quant_core::schema::example;
use serde_json::Value;

fn gbm() -> Result<GbmParams> {
    GbmParams::new(0.03, 0.01, 0.20)
}

fn simulation() -> Result<PathSimulationSpec> {
    Ok(PathSimulationSpec {
        process: ProcessSpec::Gbm(gbm()?),
        scheme: SchemeSpec::LogEuler,
        initial_state: vec![100.0],
        time_grid: TimeGridSpec::Uniform {
            expiry: 1.0,
            num_steps: 2,
        },
        num_paths: 2,
        seed: 42,
        antithetic: false,
        fbm: None,
    })
}

pub(super) fn fbm_spec() -> Result<Vec<Value>> {
    example(&FbmSpec::Volterra {})
}

pub(super) fn path_simulation_spec() -> Result<Vec<Value>> {
    example(&simulation()?)
}

pub(super) fn path_summary() -> Result<Vec<Value>> {
    let summary = PathSummary {
        num_paths: 2,
        num_simulated_paths: 2,
        dim: 1,
        times: vec![0.0, 0.5, 1.0],
        factor_names: vec!["spot".to_owned()],
        values: vec![100.0, 99.0, 103.0, 100.0, 105.0, 110.0],
    };
    summary.validate()?;
    example(&summary)
}

pub(super) fn process_spec() -> Result<Vec<Value>> {
    example(&simulation()?.process)
}

pub(super) fn scheme_spec() -> Result<Vec<Value>> {
    example(&simulation()?.scheme)
}

pub(super) fn time_grid_spec() -> Result<Vec<Value>> {
    example(&simulation()?.time_grid)
}

pub(super) fn brownian_params() -> Result<Vec<Value>> {
    example(&BrownianParams::new(0.01, 0.20)?)
}

pub(super) fn cheyette_rough_vol_params() -> Result<Vec<Value>> {
    example(&CheyetteRoughVolParams::new(
        0.1,
        BaseVolatility::flat(0.005)?,
        HurstExponent::new(0.1)?,
        1.2,
        -0.3,
        &[(0.0, 0.03), (1.0, 0.035)],
    )?)
}

pub(super) fn cir_params() -> Result<Vec<Value>> {
    example(&CirParams::new(0.5, 0.04, 0.1)?)
}

pub(super) fn gbm_params() -> Result<Vec<Value>> {
    example(&gbm()?)
}

pub(super) fn hull_white1_f_params() -> Result<Vec<Value>> {
    example(&HullWhite1FParams::new(0.1, 0.01, 0.03)?)
}

pub(super) fn lmm_params() -> Result<Vec<Value>> {
    let params = LmmParams {
        num_forwards: 2,
        num_factors: 2,
        tenors: vec![0.5, 1.0, 1.5],
        accrual_factors: vec![0.5, 0.5],
        displacements: vec![0.0, 0.0],
        vol_times: vec![],
        vol_values: vec![vec![[0.2, 0.0, 0.0], [0.18, 0.06, 0.0]]],
        initial_forwards: vec![0.03, 0.035],
    };
    params.validate()?;
    example(&params)
}

pub(super) fn local_vol_params() -> Result<Vec<Value>> {
    let surface = LocalVolSurface::new(
        vec![0.5, 1.0],
        vec![90.0, 100.0, 110.0],
        vec![0.22, 0.20, 0.19, 0.23, 0.21, 0.20],
    )?;
    example(&LocalVolParams::new(0.03, 0.01, surface)?)
}

pub(super) fn multi_ou_params() -> Result<Vec<Value>> {
    example(&MultiOuParams::new(
        vec![0.5, 1.0],
        vec![0.03, 0.04],
        vec![0.01, 0.02],
        Some(vec![1.0, 0.25, 0.25, 1.0]),
    )?)
}

pub(super) fn rough_bergomi_params() -> Result<Vec<Value>> {
    example(&RoughBergomiParams::new(
        0.03,
        0.01,
        HurstExponent::new(0.1)?,
        1.9,
        -0.7,
        ForwardVarianceCurve::flat(0.04)?,
    )?)
}

pub(super) fn rough_heston_params() -> Result<Vec<Value>> {
    let params = RoughHestonParams {
        r: 0.03,
        q: 0.01,
        hurst: HurstExponent::new(0.1)?,
        model: HestonParams::new(0.04, 2.0, 0.04, 0.3, -0.7)?,
    };
    params.validate()?;
    example(&params)
}

pub(super) fn schwartz_smith_params() -> Result<Vec<Value>> {
    example(&SchwartzSmithParams::new(1.5, 0.25, 0.02, 0.15, 0.3)?)
}

pub(super) fn sampling() -> Result<Vec<Value>> {
    example(&Sampling::Independent)
}

pub(super) fn sobol_profile() -> Result<Vec<Value>> {
    example(&SobolProfile {
        seed: 42,
        replicates: 4,
        points_per_replicate: 256,
        construction: SobolConstruction::BrownianBridge,
    })
}
