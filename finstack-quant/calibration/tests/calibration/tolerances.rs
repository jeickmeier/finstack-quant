//! Shared tolerance policy for the calibration canonical test suite.
//!
//! These values aim to be "vendor grade" (Bloomberg/FINCAD-style): tight, explicit,
//! and consistent with the units used by each calibration adapter.
//!
//! ## Residual Units (important!)
//!
//! - **Rates discount/forward adapters**: residual = PV / CALIBRATION_NOTIONAL
//!   (PV is in currency units; CALIBRATION_NOTIONAL is typically 1_000_000).
//!   Example: tolerance `1e-8` ⇒ PV ≤ `0.01` per $1mm notional.
//!
//! - **Hazard adapter** (`HazardCurveTarget::calculate_residual`):
//!   residual = NPV / params.notional. With the default
//!   `HazardCurveSolveConfig::validation_tolerance = 1e-8` and
//!   `params.notional = 1.0`, this means absolute NPV-fit tolerance of `1e-8`
//!   per unit of synthetic-CDS notional. For a 5Y CDS at 100bp on a $1mm
//!   notional (~$30k protection-leg PV), this is ~$0.01 absolute = 3.3e-7
//!   relative — Bloomberg/Markit-grade tight.
//!
//! - **Base correlation adapter**: residual = complete quote-built tranche NPV /
//!   tranche notional. The quoted `upfront_fraction` is already a decimal fraction of
//!   tranche notional, and its cashflow is discounted at contractual settlement.
//!
//! - **Swaption vol adapter**: residual = |model_vol - market_vol| in **decimal** units.
//!   For Normal vols, quotes are in bp and are normalized to decimals (50bp → 0.0050).

/// Looser absolute tolerance for time-axis/year-fraction computations that involve multiple
/// floating-point steps and convention adjustments.
pub const F64_ABS_TOL_LOOSE: f64 = 1e-10;

/// Absolute DF error budgets on the USSOC ACT/365F comparison dates.
/// The first three allow 0.25, 1 and 2.5 basis points of DF respectively.
pub const BBG_DF_SHORT: f64 = 0.000025;
/// Two to ten years.
pub const BBG_DF_MID: f64 = 0.0001;
/// Ten to twenty-five years.
pub const BBG_DF_LONG: f64 = 0.00025;
/// One percentage point of DF at 25Y and 30Y, where the quoted DFs
/// are .358105 and .297434.
pub const BBG_DF_ULTRA_LONG: f64 = 0.01;

/// Continuous zero error in decimal rates. One basis point out to 25Y.
pub const BBG_ZERO_STANDARD: f64 = 0.0001;
/// On the long-end quotes, a one-point DF move corresponds to about
/// 11.3 bp at 25Y and 11.4 bp at 30Y under z = -log(DF)/T. Round up to
/// 12 bp for the independent rate check. Both error limits must hold.
pub const BBG_ZERO_ULTRA_LONG: f64 = 0.0012;

/// Base-correlation Brent root-finder (solver) tolerance.
///
/// This is the per-knot root-finding precision, kept tight and <= the
/// discount-curve validation tolerance (the
/// `CalibrationConfig` invariant requires `solver_tol <= validation_tolerance`).
#[allow(dead_code)]
pub const BASE_CORR_SOLVER_TOL: f64 = 1e-10;

/// Swaption normal-vol fit tolerance (decimal). 5bp → 0.0005.
pub const SWAPTION_VOL_FIT_TOL_NORMAL_DECIMAL: f64 = 0.0005;
