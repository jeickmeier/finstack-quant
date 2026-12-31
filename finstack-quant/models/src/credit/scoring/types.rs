//! Shared types for historical corporate distress models.

use finstack_quant_core::{
    Error, Result,
    math::special_functions::{logistic, norm_cdf},
};
use num_rational::BigRational;
use num_traits::{ToPrimitive, Zero};
use serde::{Deserialize, Serialize};

/// Historical scoring specification, using the same tags as the request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ScoringModel {
    /// Original public manufacturer discriminant.
    AltmanZScore,
    /// Private manufacturer discriminant.
    AltmanZPrime,
    /// Non-manufacturer discriminant.
    AltmanZDoublePrime,
    /// Emerging market discriminant with the shifted intercept.
    AltmanEmScore,
    /// Ohlson's one-year Model 1.
    OhlsonOScore,
    /// Three-variable Zmijewski probit.
    ZmijewskiScore,
}

/// A historical screen or a native model probability, without a credit grade.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(try_from = "ScoreWire", deny_unknown_fields)]
#[non_exhaustive]
pub struct ScoringResult {
    /// Finite linear predictor, including the model's intercept.
    pub score: f64,
    /// Descriptive Altman screen, absent for probability models.
    pub zone: Option<ScoringZone>,
    /// Native logistic or probit probability, absent for Altman.
    pub model_probability: Option<f64>,
    /// Selected historical specification.
    pub model: ScoringModel,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct ScoreWire {
    model: ScoringModel,
    score: f64,
    zone: Option<ScoringZone>,
    model_probability: Option<f64>,
}

impl TryFrom<ScoreWire> for ScoringResult {
    type Error = Error;

    fn try_from(wire: ScoreWire) -> Result<Self> {
        let result = wire.model.classify(wire.score)?;
        if result.zone != wire.zone || result.model_probability != wire.model_probability {
            return Err(Error::Validation(
                "score and derived results disagree".into(),
            ));
        }
        Ok(result)
    }
}

impl ScoringModel {
    // Exact decimal coefficients in ten-thousandths. Keep the binary input
    // ratios exact through cancellation and round only the complete score.
    pub(super) fn evaluate(self, terms: &[(i32, f64)]) -> Result<ScoringResult> {
        let mut sum = BigRational::zero();
        for &(coefficient, input) in terms {
            let ratio = BigRational::from_float(input)
                .ok_or_else(|| Error::Validation("score ratio must be finite".into()))?;
            sum += BigRational::new(coefficient.into(), 10_000.into()) * ratio;
        }
        let score = sum
            .to_f64()
            .filter(|s| s.is_finite() && (*s != 0.0 || sum.is_zero()))
            .ok_or_else(|| {
                Error::Computation(format!("{self:?} score is outside binary64 range"))
            })?;
        self.classify(score)
    }

    fn classify(self, score: f64) -> Result<ScoringResult> {
        if !score.is_finite() {
            return Err(Error::Validation("score must be finite".into()));
        }
        let screen = |low, high| {
            let zone = if score < low {
                ScoringZone::Distress
            } else if score > high {
                ScoringZone::Safe
            } else {
                ScoringZone::Grey
            };
            (Some(zone), None)
        };
        let (zone, model_probability) = match self {
            Self::AltmanZScore => screen(1.81, 2.99),
            Self::AltmanZPrime => screen(1.23, 2.90),
            Self::AltmanZDoublePrime => screen(1.10, 2.60),
            Self::AltmanEmScore => screen(4.35, 5.85),
            Self::OhlsonOScore => (None, Some(logistic(score)?)),
            Self::ZmijewskiScore => (None, Some(norm_cdf(score)?)),
        };
        Ok(ScoringResult {
            score,
            zone,
            model_probability,
            model: self,
        })
    }
}

/// Descriptive Altman screen, with both boundaries in the grey interval.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ScoringZone {
    /// Above the upper cutoff.
    Safe,
    /// Between the cutoffs, inclusive.
    Grey,
    /// Below the lower cutoff.
    Distress,
}
