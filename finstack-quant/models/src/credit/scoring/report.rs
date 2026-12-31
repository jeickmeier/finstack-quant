//! Tagged dispatch for the six supported historical specifications.

use finstack_quant_core::Result;
use serde::{Deserialize, Serialize};

use super::{
    AltmanZDoublePrimeInput, AltmanZPrimeInput, AltmanZScoreInput, OhlsonOScoreInput,
    ScoringResult, ZmijewskiInput, altman_em_score, altman_z_double_prime, altman_z_prime,
    altman_z_score, ohlson_o_score, zmijewski_score,
};

/// One scoring model and its input ratios.
///
/// The `model` tag names the scoring function; `input` carries that model's
/// input struct. `altman_em_score` takes the Z''-Score ratios.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(
    tag = "model",
    content = "input",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub enum CreditScoreRequest {
    /// [`altman_z_score`]: original Altman Z-Score for public manufacturers.
    AltmanZScore(AltmanZScoreInput),
    /// [`altman_z_prime`]: Altman Z'-Score for private firms.
    AltmanZPrime(AltmanZPrimeInput),
    /// [`altman_z_double_prime`]: Altman Z''-Score for non-manufacturers.
    AltmanZDoublePrime(AltmanZDoublePrimeInput),
    /// [`altman_em_score`]: Altman EM-Score for emerging-market corporates.
    AltmanEmScore(AltmanZDoublePrimeInput),
    /// [`ohlson_o_score`]: Ohlson O-Score logistic model.
    OhlsonOScore(OhlsonOScoreInput),
    /// [`zmijewski_score`]: Zmijewski probit model.
    ZmijewskiScore(ZmijewskiInput),
}

/// Score the explicitly selected model without grading its probability.
///
/// # Arguments
///
/// * `request` - The scoring model and its finite input ratios (decimal
///   ratios; Ohlson's two indicators exactly `0` or `1`).
///
/// # Errors
///
/// Rejects missing or invalid predictors and unrepresentable scores.
///
/// # Examples
///
/// ```
/// use finstack_quant_models::credit::scoring::{
///     credit_score, CreditScoreRequest, ZmijewskiInput,
/// };
///
/// let report = credit_score(&CreditScoreRequest::ZmijewskiScore(ZmijewskiInput {
///     net_income_to_total_assets: 0.1,
///     total_debt_to_total_assets: 0.4,
///     current_assets_to_current_liabilities: 2.0,
/// }))?;
/// assert!(report.model_probability.is_some());
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn credit_score(request: &CreditScoreRequest) -> Result<ScoringResult> {
    match request {
        CreditScoreRequest::AltmanZScore(input) => altman_z_score(input),
        CreditScoreRequest::AltmanZPrime(input) => altman_z_prime(input),
        CreditScoreRequest::AltmanZDoublePrime(input) => altman_z_double_prime(input),
        CreditScoreRequest::AltmanEmScore(input) => altman_em_score(input),
        CreditScoreRequest::OhlsonOScore(input) => ohlson_o_score(input),
        CreditScoreRequest::ZmijewskiScore(input) => zmijewski_score(input),
    }
}

#[cfg(test)]
mod tests {
    use finstack_quant_core::Error;

    use super::*;

    fn zmijewski() -> CreditScoreRequest {
        CreditScoreRequest::ZmijewskiScore(ZmijewskiInput {
            net_income_to_total_assets: 0.1,
            total_debt_to_total_assets: 0.4,
            current_assets_to_current_liabilities: 2.0,
        })
    }

    #[test]
    fn probit_returns_only_native_probability_and_rejects_tampering() {
        let score = credit_score(&zmijewski()).expect("score");
        // Independent standard normal reference at -2.5077.
        assert!((score.model_probability.unwrap() - 0.006075989497021214).abs() < 1e-12);
        assert_eq!(score.zone, None);
        let mut wire = serde_json::to_value(&score).unwrap();
        assert_eq!(
            serde_json::from_value::<ScoringResult>(wire.clone()).unwrap(),
            score
        );
        wire["model_probability"] = serde_json::json!(0.5);
        assert!(serde_json::from_value::<ScoringResult>(wire.clone()).is_err());
        wire["model"] = serde_json::json!("unknown");
        assert!(serde_json::from_value::<ScoringResult>(wire).is_err());
    }

    #[test]
    fn altman_has_no_grade() {
        let report = credit_score(&CreditScoreRequest::AltmanZScore(AltmanZScoreInput {
            working_capital_to_total_assets: 0.1,
            retained_earnings_to_total_assets: 0.2,
            ebit_to_total_assets: 0.15,
            market_equity_to_total_liabilities: 1.5,
            sales_to_total_assets: 1.8,
        }))
        .expect("report");
        assert_eq!(report.model_probability, None);
        assert!(report.zone.is_some());
    }

    #[test]
    fn em_score_uses_the_z_double_prime_ratios() {
        let input = AltmanZDoublePrimeInput {
            working_capital_to_total_assets: 0.2,
            retained_earnings_to_total_assets: 0.3,
            ebit_to_total_assets: 0.15,
            book_equity_to_total_liabilities: 1.2,
        };
        let report = credit_score(&CreditScoreRequest::AltmanEmScore(input)).expect("report");
        assert!((report.score - 7.808).abs() < 1e-12);
    }

    #[test]
    fn non_finite_ratio_is_a_validation_error() {
        let request = CreditScoreRequest::ZmijewskiScore(ZmijewskiInput {
            net_income_to_total_assets: f64::NAN,
            total_debt_to_total_assets: 0.4,
            current_assets_to_current_liabilities: 2.0,
        });
        assert!(matches!(credit_score(&request), Err(Error::Validation(_))));
    }

    #[test]
    fn request_wire_form_is_model_tagged_and_strict() {
        let json = serde_json::to_value(zmijewski()).expect("serialize");
        assert_eq!(json["model"], "zmijewski_score");
        assert_eq!(json["input"]["net_income_to_total_assets"], 0.1);
        let back: CreditScoreRequest = serde_json::from_value(json.clone()).expect("deserialize");
        assert_eq!(back, zmijewski());
        let mut extra = json.clone();
        extra["input"]["extra"] = serde_json::json!(1);
        assert!(serde_json::from_value::<CreditScoreRequest>(extra).is_err());
        let mut unknown = json;
        unknown["model"] = serde_json::json!("beaver");
        assert!(serde_json::from_value::<CreditScoreRequest>(unknown).is_err());
    }
}
