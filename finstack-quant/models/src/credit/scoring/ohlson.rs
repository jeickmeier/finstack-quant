//! Ohlson O-Score logistic bankruptcy prediction model (1980).
//!
//! The O-Score is a nine-predictor logistic regression model that estimates
//! the probability of bankruptcy within one year (Model 1). Unlike the Altman Z-Score
//! (which uses discriminant analysis), the O-Score directly produces a
//! probability via the logistic transform.
//!
//! # References
//!
//! Ohlson, J. A. (1980). "Financial Ratios and the Probabilistic Prediction
//! of Bankruptcy." *Journal of Accounting Research*, 18(1), 109-131. `docs/REFERENCES.md#ohlson-1980`

use super::types::{ScoringModel, ScoringResult};
use finstack_quant_core::{Error, Result};

fn check_binary_indicator(field: &'static str, value: f64) -> Result<()> {
    if matches!(
        value.to_bits(),
        0 | 0x8000_0000_0000_0000 | 0x3ff0_0000_0000_0000
    ) {
        Ok(())
    } else {
        Err(Error::Validation(format!(
            "input field '{field}' must be exactly 0 or 1, got {value}"
        )))
    }
}

/// Input for the Ohlson O-Score logistic model (1980).
///
/// Nine predictors capturing size, leverage, performance, and liquidity.
///
/// # References
///
/// Ohlson, J. A. (1980). "Financial Ratios and the Probabilistic Prediction
/// of Bankruptcy." *Journal of Accounting Research*, 18(1), 109-131. `docs/REFERENCES.md#ohlson-1980`
#[derive(Debug, Clone, Copy, PartialEq, schemars::JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct OhlsonOScoreInput {
    /// Natural log of nominal USD assets in dollars divided by the preceding
    /// year’s US GNP price-level index (1968 = 100). Both must be positive.
    pub log_total_assets_adjusted: f64,
    /// Total Liabilities / Total Assets.
    pub total_liabilities_to_total_assets: f64,
    /// Working Capital / Total Assets.
    pub working_capital_to_total_assets: f64,
    /// Current Liabilities / Current Assets.
    pub current_liabilities_to_current_assets: f64,
    /// 1 if Total Liabilities > Total Assets, else 0.
    pub liabilities_exceed_assets: f64,
    /// Net Income / Total Assets (ROA).
    pub net_income_to_total_assets: f64,
    /// Funds from Operations / Total Liabilities.
    pub funds_from_operations_to_total_liabilities: f64,
    /// 1 if net income was negative for the last two years, else 0.
    pub negative_net_income_two_years: f64,
    /// (NI_t - NI_{t-1}) / (|NI_t| + |NI_{t-1}|) -- change in net income.
    pub net_income_change: f64,
}

crate::credit::input::finite_credit_input!(
    OhlsonOScoreInput,
    [
        log_total_assets_adjusted,
        total_liabilities_to_total_assets,
        working_capital_to_total_assets,
        current_liabilities_to_current_assets,
        liabilities_exceed_assets,
        net_income_to_total_assets,
        funds_from_operations_to_total_liabilities,
        negative_net_income_two_years,
        net_income_change
    ]
);

/// Compute the Ohlson O-Score.
///
/// O = -1.32 - 0.407 * X1 + 6.03 * X2 - 1.43 * X3 + 0.0757 * X4
///     - 1.72 * X5 - 2.37 * X6 - 1.83 * X7 + 0.285 * X8 - 0.521 * X9
///
/// PD = 1 / (1 + exp(-O))    (logistic transform)
///
/// Model 1 produces a native one-year probability without a zone.
///
/// # Errors
///
/// Returns [`Error::Validation`] if any input is NaN or infinite, or if a binary indicator is not 0 or 1,
/// or if normalized earnings change is outside [-1, 1].
///
/// # Examples
///
/// A healthy firm: low leverage, positive earnings, no recent losses.
///
/// ```
/// use finstack_quant_models::credit::scoring::{ohlson_o_score, OhlsonOScoreInput};
///
/// let healthy = OhlsonOScoreInput {
///     log_total_assets_adjusted: 12.0,
///     total_liabilities_to_total_assets: 0.40,
///     working_capital_to_total_assets: 0.20,
///     current_liabilities_to_current_assets: 0.50,
///     liabilities_exceed_assets: 0.0,
///     net_income_to_total_assets: 0.08,
///     funds_from_operations_to_total_liabilities: 0.30,
///     negative_net_income_two_years: 0.0,
///     net_income_change: 0.10,
/// };
/// let result = ohlson_o_score(&healthy)?;
/// // Well below Ohlson's optimal cutoff O ≈ −3.23 (P* = 0.038)
/// assert!(result.score < -3.23);
/// assert!(result.zone.is_none());
/// // Implied PD via logistic transform: 1 / (1 + exp(-O))
/// assert!(result.model_probability.is_some_and(|pd| pd < 0.019));
/// # Ok::<_, finstack_quant_core::Error>(())
/// ```
///
/// # Arguments
///
/// * `input` - Finite accounting and binary-indicator inputs for the original
///   Ohlson O-Score distress model.
pub fn ohlson_o_score(input: &OhlsonOScoreInput) -> Result<ScoringResult> {
    input.validate_finite()?;
    check_binary_indicator("liabilities_exceed_assets", input.liabilities_exceed_assets)?;
    check_binary_indicator(
        "negative_net_income_two_years",
        input.negative_net_income_two_years,
    )?;

    if !(-1.0..=1.0).contains(&input.net_income_change) {
        return Err(Error::Validation(
            "net_income_change must be in [-1, 1]".into(),
        ));
    }
    ScoringModel::OhlsonOScore.evaluate(&[
        (-13200, 1.0),
        (-4070, input.log_total_assets_adjusted),
        (60300, input.total_liabilities_to_total_assets),
        (-14300, input.working_capital_to_total_assets),
        (757, input.current_liabilities_to_current_assets),
        (-17200, input.liabilities_exceed_assets),
        (-23700, input.net_income_to_total_assets),
        (-18300, input.funds_from_operations_to_total_liabilities),
        (2850, input.negative_net_income_two_years),
        (-5210, input.net_income_change),
    ])
}
