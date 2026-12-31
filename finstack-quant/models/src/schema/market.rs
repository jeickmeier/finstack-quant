//! Yield curve, volatility and Fourier pricing examples.

use crate::fourier::cos::CosConfig;
use crate::rates::{
    dtsm::{DieboldLi, YieldForecast, YieldPanel, YieldPca},
    hull_white::{HullWhiteCalibrationParams, HullWhiteParams},
};
use crate::volatility::{
    VolatilityConvention,
    arbitrage::{ArbitrageCheckConfig, check_surface},
    heston::HestonParams,
    local_vol::LocalVolSurface,
    rough_heston::{RoughHestonControls, RoughHestonFourierParams},
    sabr::{SabrCalibrationOutcome, SabrParameters},
    svi::SviParams,
};
use finstack_quant_core::{
    Result,
    market_data::surfaces::{VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis},
    schema::example,
};
use serde_json::Value;

pub(super) fn yield_forecast() -> Result<Vec<Value>> {
    example(&YieldForecast {
        horizon: 1,
        yields: vec![0.03, 0.03],
        tenors: vec![1.0, 5.0],
        factors: [0.03, 0.0, 0.0],
        lower_95: vec![0.029, 0.029],
        upper_95: vec![0.031, 0.031],
    })
}

fn panel() -> Result<YieldPanel> {
    // A single tenor moves up and down by 1/256. Its sample variance
    // survives example rounding and can be reconstructed from the scores.
    YieldPanel::from_rows(
        vec![1.0, 5.0],
        vec![
            vec![0.03125, 0.04],
            vec![0.03125, 0.04],
            vec![0.03515625, 0.04],
            vec![0.03125, 0.04],
        ],
        None,
    )
}

pub(super) fn yield_panel() -> Result<Vec<Value>> {
    example(&panel()?)
}

pub(super) fn yield_pca() -> Result<Vec<Value>> {
    example(&YieldPca::fit(&panel()?, "indexed")?)
}

pub(super) fn yield_pca_view() -> Result<Vec<Value>> {
    example(&YieldPca::fit(&panel()?, "indexed")?.truncated(1)?)
}

pub(super) fn diebold_li() -> Result<Vec<Value>> {
    example(&DieboldLi::new(0.7308)?)
}

pub(super) fn hull_white_calibration_params() -> Result<Vec<Value>> {
    example(&HullWhiteCalibrationParams::default())
}

pub(super) fn hull_white_params() -> Result<Vec<Value>> {
    example(&HullWhiteParams::constant(0.03, 0.01)?)
}

pub(super) fn volatility_convention() -> Result<Vec<Value>> {
    example(&VolatilityConvention::Lognormal)
}

fn bounds_check() -> ArbitrageCheckConfig {
    ArbitrageCheckConfig {
        max_volatility: Some(1.0),
        ..Default::default()
    }
}

pub(super) fn arbitrage_check_config() -> Result<Vec<Value>> {
    example(&bounds_check())
}

pub(super) fn arbitrage_report() -> Result<Vec<Value>> {
    let surface = VolSurface::builder("FLAT-20")
        .expiries(&[0.5, 1.0])
        .secondary_values(&[90.0, 110.0])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&[0.20, 0.20])
        .row(&[0.20, 0.20])
        .build()?;
    example(&check_surface(&surface, &bounds_check())?)
}

pub(super) fn heston_params() -> Result<Vec<Value>> {
    example(&HestonParams::new(0.04, 2.0, 0.04, 0.3, -0.5)?)
}

pub(super) fn local_vol_surface() -> Result<Vec<Value>> {
    example(&LocalVolSurface::new(
        vec![0.5, 1.0],
        vec![90.0, 110.0],
        vec![0.22, 0.19, 0.21, 0.20],
    )?)
}

pub(super) fn rough_heston_controls() -> Result<Vec<Value>> {
    example(&RoughHestonControls::new(1e-6, 1e-6)?)
}

pub(super) fn rough_heston_fourier_params() -> Result<Vec<Value>> {
    example(&RoughHestonFourierParams::new(
        0.04, 2.0, 0.04, 0.3, -0.5, 0.1,
    )?)
}

fn rates_smile() -> Result<SabrParameters> {
    SabrParameters::new(0.04, 0.5, 0.3, -0.25, None)
}

pub(super) fn sabr_calibration_outcome() -> Result<Vec<Value>> {
    // Publish the same native fit across hosts. Running the optimizer during
    // schema generation lets target-specific roundoff alter the example's
    // residuals and work counts. Deserialization checks the stored fit.
    let fit = serde_json::from_str::<SabrCalibrationOutcome>(include_str!(
        "published/sabr_calibration_outcome.json"
    ))
    .map_err(|e| finstack_quant_core::Error::Internal(format!("SABR fit example: {e}")))?;
    example(&fit)
}

pub(super) fn sabr_parameters() -> Result<Vec<Value>> {
    example(&rates_smile()?)
}

pub(super) fn svi_params() -> Result<Vec<Value>> {
    example(&SviParams::new(0.02, 0.1, -0.3, 0.0, 0.2)?)
}

pub(super) fn cos_config() -> Result<Vec<Value>> {
    example(&CosConfig::new(128, 10.0, 1e-8)?)
}
