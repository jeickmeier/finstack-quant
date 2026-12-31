//! Dynamic term structure models (Diebold-Li, PCA).
//!
//! This module extends the static parametric curve infrastructure with
//! time-series models that capture how the yield curve evolves over time.
//! It provides two complementary approaches:
//!
//! 1. **Diebold-Li**: Treats Nelson-Siegel factors as time-varying, enabling
//!    yield curve forecasting via VAR(1) dynamics.
//! 2. **PCA**: Decomposes yield curve changes into orthogonal principal
//!    components for risk decomposition and scenario generation.
//!
//! # Architecture
//!
//! Both models operate on a [`YieldPanel`]
//! -- a matrix of yield observations across dates and tenors. The Diebold-Li
//! model extracts interpretable Nelson-Siegel factors (level, slope, curvature)
//! and models their dynamics. PCA provides a purely statistical decomposition of
//! yield changes.
//!
//! # Quick Start
//!
//! ```rust
//! use finstack_quant_models::rates::dtsm::{DieboldLi, YieldPca, YieldPanel};
//!
//! // Eight observations of decimal yields at half, two, five and ten years.
//! let tenors = vec![0.5, 2.0, 5.0, 10.0];
//! let rows = vec![
//!     vec![0.035_521_87, 0.042_951_45, 0.047_341_83, 0.048_762_6],
//!     vec![0.037_376_08, 0.045_008_49, 0.049_414_04, 0.050_775_02],
//!     vec![0.035_732_31, 0.043_290_28, 0.047_941_77, 0.049_561_5],
//!     vec![0.032_888_2, 0.040_79, 0.045_569_17, 0.047_183_57],
//!     vec![0.032_250_88, 0.040_414_8, 0.045_262_85, 0.046_846_39],
//!     vec![0.034_203_57, 0.042_105_65, 0.047_044_09, 0.048_808_33],
//!     vec![0.036_275_46, 0.044_175_22, 0.048_949_73, 0.050_560_47],
//!     vec![0.035_600_21, 0.043_410_51, 0.047_966_74, 0.049_404_64],
//! ];
//! let panel = YieldPanel::from_rows(tenors, rows, None).unwrap();
//!
//! // Diebold-Li: extract factors, fit VAR, forecast
//! let model = DieboldLi::new(0.7308)
//!     .unwrap()
//!     .extract_factors(&panel)
//!     .unwrap()
//!     .fit_var("indexed")
//!     .unwrap();
//!
//! let forecast = model.forecast(12).unwrap();
//! // NumPy least squares and SVD controls, allowing for solver rounding.
//! assert!((forecast.yields[0] - 0.034_881_147_833_018_565).abs() < 1e-10);
//!
//! // PCA: decompose yield changes
//! let pca = YieldPca::fit(&panel, "indexed").unwrap();
//! let scenario_shock = pca.scenario(&[2.0, -1.0]).unwrap();
//! assert!((scenario_shock[0] - 0.004_060_816_890_560_404).abs() < 1e-10);
//! ```
//!
//! # References
//!
//! - Diebold, F. X., & Li, C. (2006). "Forecasting the Term Structure of
//!   Government Bond Yields." *Journal of Econometrics*, 130(2), 337-364. `docs/REFERENCES.md#diebold-li-2006`
//! - Litterman, R., & Scheinkman, J. (1991). "Common Factors Affecting
//!   Bond Returns." *Journal of Fixed Income*, 1(1), 54-61. `docs/REFERENCES.md#litterman-scheinkman-1991`

/// Diebold-Li dynamic Nelson-Siegel model. `docs/REFERENCES.md#diebold-li-2006` `docs/REFERENCES.md#nelson-siegel-1987`
mod diebold_li;
/// PCA-based yield curve analysis.
mod pca;
/// Shared types: YieldPanel, FactorTimeSeries, YieldForecast.
mod types;
mod var;

pub use diebold_li::{DieboldLi, nelson_siegel_yields};
pub use pca::{YieldPca, YieldPcaView};
pub use types::{FactorTimeSeries, YieldForecast, YieldPanel};

#[cfg(test)]
mod test_data;
#[cfg(test)]
use test_data::{fixture_rows, panel_inputs};
