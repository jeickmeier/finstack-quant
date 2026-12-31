//! Zmijewski (1984) probit bankruptcy prediction model.
//!
//! A three-predictor probit model capturing profitability (ROA),
//! leverage (debt ratio), and liquidity (current ratio). The probit
//! link function maps the linear predictor to a probability via the
//! standard normal CDF.
//!
//! # References
//!
//! Zmijewski, M. E. (1984). "Methodological Issues Related to the Estimation
//! of Financial Distress Prediction Models." *Journal of Accounting Research*,
//! 22, 59-82. `docs/REFERENCES.md#zmijewski-1984`

use super::types::{ScoringModel, ScoringResult};
use finstack_quant_core::Result;

/// Input for the Zmijewski (1984) probit bankruptcy prediction model.
///
/// # References
///
/// Zmijewski, M. E. (1984). "Methodological Issues Related to the Estimation
/// of Financial Distress Prediction Models." *Journal of Accounting Research*,
/// 22, 59-82. `docs/REFERENCES.md#zmijewski-1984`
#[derive(Debug, Clone, Copy, PartialEq, schemars::JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct ZmijewskiInput {
    /// Net Income / Total Assets (ROA).
    pub net_income_to_total_assets: f64,
    /// Total Debt / Total Assets (leverage / financial leverage ratio).
    pub total_debt_to_total_assets: f64,
    /// Current Assets / Current Liabilities (current ratio / liquidity).
    pub current_assets_to_current_liabilities: f64,
}

crate::credit::input::finite_credit_input!(
    ZmijewskiInput,
    [
        net_income_to_total_assets,
        total_debt_to_total_assets,
        current_assets_to_current_liabilities
    ]
);

/// Compute the Zmijewski probit score.
///
/// ```text
/// Y = -4.336 - 4.513 * X1 + 5.679 * X2 + 0.004 * X3
/// PD = Phi(Y)
/// ```
///
/// The named historical specification uses the positive liquidity coefficient
/// reported in Shumway Table 4. It has no automatic zone or grade.
///
/// # Errors
///
/// Returns [`finstack_quant_core::Error::Validation`] if any input is NaN or infinite.
///
/// # Arguments
///
/// * `input` - Finite profitability, leverage, and liquidity ratios for the
///   original three-factor Zmijewski distress model.
pub fn zmijewski_score(input: &ZmijewskiInput) -> Result<ScoringResult> {
    input.validate_finite()?;

    ScoringModel::ZmijewskiScore.evaluate(&[
        (-43360, 1.0),
        (-45130, input.net_income_to_total_assets),
        (56790, input.total_debt_to_total_assets),
        (40, input.current_assets_to_current_liabilities),
    ])
}
