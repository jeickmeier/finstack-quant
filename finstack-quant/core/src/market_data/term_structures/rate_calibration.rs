//! Serializable rate-curve calibration replay conventions.

use crate::currency::Currency;
use crate::dates::{Date, DayCount, Tenor};
use crate::types::{CurveId, IndexId};

/// Marker for [`RateCalibrationFutureContractId`].
#[derive(Debug, Clone, Copy, Default, schemars::JsonSchema)]
pub struct RateCalibrationFutureContractTag;

/// Serialized identifier for an interest-rate futures convention.
///
/// Alias of [`crate::types::Id`].
pub type RateCalibrationFutureContractId = crate::types::Id<RateCalibrationFutureContractTag>;

/// Numerical method used to calibrate a rate curve.
#[derive(
    Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum RateCalibrationMethod {
    /// Sequential bootstrap.
    Bootstrap,
    /// Simultaneous solve of all curve parameters.
    GlobalSolve {
        /// Whether the original solve requested its specialized Jacobian.
        use_analytical_jacobian: bool,
    },
}

/// OIS floating-leg compounding convention used during calibration.
#[derive(
    Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum RateCalibrationOisCompounding {
    /// Simple term-rate accrual.
    Simple,
    /// Daily compounding in arrears, optionally with a lookback or observation shift.
    CompoundedInArrears {
        /// Business-day lookback applied to rate observations.
        lookback_days: u32,
    },
    /// Daily compounding with an ISDA observation shift.
    CompoundedWithObservationShift {
        /// Business days by which observations and accrual weights are shifted.
        shift_days: u32,
    },
    /// Daily compounding with the final observed rate held through a cutoff window.
    CompoundedWithRateCutoff {
        /// Number of business days in the rate-cutoff window.
        cutoff_days: u32,
    },
}

/// A named overnight projection role supplied by the fitted discount evaluator.
#[derive(
    Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct OvernightProjection {
    /// Exact overnight fixing benchmark authorized for discount-backed projection.
    pub index_id: IndexId,
    /// Market identifier for the projection role. A distinct ID publishes an exact named view.
    pub projection_curve_id: CurveId,
}

/// Role of a curve and its linked rate-curve identifier during calibration.
#[derive(
    Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum RateCalibrationCurveRole {
    /// Discount curve, linked to the projection curve used to price its instruments.
    Discount {
        /// Projection curve identifier used by the calibration instruments.
        projection_curve_id: CurveId,
    },
    /// One fitted discount evaluator authoritatively supplies a named overnight benchmark role.
    LinkedOvernight {
        /// Source of the calibrated factors and original quote recipe.
        discount_curve_id: CurveId,
        /// Identifier under which the overnight projection is queried.
        projection_curve_id: CurveId,
        /// Exact overnight fixing benchmark qualified by the calibration.
        index_id: IndexId,
    },
    /// Projection curve, linked to the discount curve used to price its instruments.
    Projection {
        /// Discount curve identifier used by the calibration instruments.
        discount_curve_id: CurveId,
    },
}

/// Typed maturity specification retained from an original market quote.
#[derive(
    Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum RateCalibrationPillar {
    /// Relative tenor resolved from the calibration base date.
    Tenor(Tenor),
    /// Absolute calendar date.
    Date(
        #[schemars(with = "crate::wire::DateWire")]
        #[serde(deserialize_with = "crate::wire::DateWire::deserialize_date")]
        Date,
    ),
}

/// Lossless rate quote representation used by calibration replay.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum RateCalibrationQuote {
    /// Money-market deposit quote.
    Deposit {
        /// Referenced rate index.
        index_id: IndexId,
        /// Relative-tenor or absolute-date pillar.
        pillar: RateCalibrationPillar,
        /// Quoted deposit rate.
        rate: f64,
    },
    /// Forward-rate agreement quote.
    Fra {
        /// Referenced rate index.
        index_id: IndexId,
        /// FRA start pillar.
        start: RateCalibrationPillar,
        /// FRA end pillar.
        end: RateCalibrationPillar,
        /// Quoted FRA rate.
        rate: f64,
    },
    /// Interest-rate futures quote.
    Futures {
        /// Convention-registry identifier for the futures contract.
        contract: RateCalibrationFutureContractId,
        /// Futures expiry date.
        #[schemars(with = "crate::wire::DateWire")]
        #[serde(deserialize_with = "crate::wire::DateWire::deserialize_date")]
        expiry: Date,
        /// Quoted futures price.
        price: f64,
        /// Optional pre-computed convexity adjustment.
        convexity_adjustment: Option<f64>,
    },
    /// Interest-rate swap quote.
    Swap {
        /// Referenced floating-rate index.
        index_id: IndexId,
        /// Relative-tenor or absolute-date maturity pillar.
        pillar: RateCalibrationPillar,
        /// Quoted fixed rate.
        rate: f64,
        /// Optional floating-leg spread.
        spread_decimal: Option<f64>,
    },
    /// Tenor-basis spread quote versus the linked discount curve.
    Basis {
        /// Referenced projection-rate index.
        index_id: IndexId,
        /// Relative-tenor or absolute-date maturity pillar.
        pillar: RateCalibrationPillar,
        /// Quoted basis spread in decimal form.
        spread_decimal: f64,
    },
}

/// Identity and resolved maturity of a quote in its original evaluator.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RateQuoteBinding {
    /// Original stable market quote identifier.
    pub quote_id: String,
    /// Contractual maturity resolved using the instrument conventions.
    #[schemars(with = "crate::wire::DateWire")]
    #[serde(deserialize_with = "crate::wire::DateWire::deserialize_date")]
    pub pillar_date: Date,
    /// Curve-clock year fraction at the resolved maturity.
    pub pillar_time: f64,
}

/// The outcome of one calibration, independent of any later transformations.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CalibrationOutcome {
    /// Implementation and release that produced this record.
    pub producer: String,
    /// Original evaluator, excluding the recipe itself and post-fit FX policy.
    pub output: serde_json::Value,
    /// Required external evaluators keyed by curve ID, excluding their recipe sidecars.
    pub dependencies: std::collections::BTreeMap<String, serde_json::Value>,
    /// Signed quote residuals in present value per unit of notional.
    pub residuals_per_unit: std::collections::BTreeMap<String, f64>,
    /// Whether the original fit passed its recorded acceptance policy.
    pub accepted: bool,
}

impl CalibrationOutcome {
    pub(super) fn validate<'a>(&self, ids: impl Iterator<Item = &'a str>) -> crate::Result<()> {
        let ids: std::collections::BTreeSet<_> = ids.collect();
        if self.producer.trim().is_empty()
            || self
                .output
                .get("id")
                .and_then(serde_json::Value::as_str)
                .is_none_or(|id| id.trim().is_empty())
            || self
                .dependencies
                .iter()
                .any(|(id, value)| id.trim().is_empty() || value["id"] != *id)
            || ids.is_empty()
            || self.residuals_per_unit.len() != ids.len()
            || self
                .residuals_per_unit
                .iter()
                .any(|(id, residual)| !ids.contains(id.as_str()) || !residual.is_finite())
        {
            return Err(crate::Error::Validation(
                "invalid calibration output, dependency or quote residual binding".into(),
            ));
        }
        Ok(())
    }
}

/// Provenance of the benchmark list attached to a rate curve.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum RateCalibrationOrigin {
    /// Transcribed observations with no executed solve. Ineligible for automatic replay.
    Benchmark,
    /// A historical calibration requiring source qualification before replay.
    Fit(Box<RateCalibrationExecution>),
}

impl RateCalibrationOrigin {
    /// Return recorded execution data only for a fitted source.
    #[must_use]
    pub fn fit(&self) -> Option<&RateCalibrationExecution> {
        match self {
            Self::Benchmark => None,
            Self::Fit(fit) => Some(fit),
        }
    }
}

/// Executed evaluator, resolved instruments and original outcome of a rate calibration.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RateCalibrationExecution {
    /// Resolved quote identities and maturities, in input order.
    pub bindings: Vec<RateQuoteBinding>,
    /// Discount or projection evaluator parameters, including pricing dependencies.
    pub step_params: serde_json::Value,
    /// Solver controls and residual acceptance thresholds used by the evaluator.
    pub calibration_config: serde_json::Value,
    /// Bound source state, external dependencies and original residual report.
    pub outcome: CalibrationOutcome,
}

/// Benchmark conventions and quotes associated with a rate curve.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RateCalibrationRecipe {
    /// Original execution evidence. A transcribed benchmark list has no qualified replay.
    pub execution: RateCalibrationOrigin,
    /// Currency of the calibrated curve.
    pub currency: Currency,
    /// Numerical calibration method.
    pub method: RateCalibrationMethod,
    /// Day count used for the curve's time axis.
    pub curve_day_count: DayCount,
    /// Optional OIS floating-leg compounding override.
    pub ois_compounding: Option<RateCalibrationOisCompounding>,
    /// Discount/projection role and linked curve identifier.
    pub role: RateCalibrationCurveRole,
    /// Complete typed quote set required for exact replay.
    pub quotes: Vec<RateCalibrationQuote>,
}

impl RateCalibrationRecipe {
    /// Only a recorded solve has historical provenance. Transcribed
    /// benchmark lists describe the original, untransformed market.
    pub(super) fn history(&self) -> Option<Self> {
        self.execution.fit().map(|_| self.clone())
    }

    pub(crate) fn validate(&self) -> crate::Result<()> {
        let Some(fit) = self.execution.fit() else {
            return Ok(());
        };
        let mut ids = std::collections::BTreeSet::new();
        if !fit.step_params.is_object()
            || !fit.calibration_config.is_object()
            || fit.bindings.len() != self.quotes.len()
            || fit.bindings.iter().any(|binding| {
                binding.quote_id.trim().is_empty()
                    || !ids.insert(binding.quote_id.as_str())
                    || !binding.pillar_time.is_finite()
                    || binding.pillar_time <= 0.0
            })
        {
            return Err(crate::Error::Validation(
                "invalid rate quote, solver or instrument bindings".into(),
            ));
        }
        fit.outcome.validate(ids.into_iter())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixed_rate_quotes_round_trip_pillars_and_swap_spread() {
        let json = serde_json::json!({
            "execution": "benchmark",
            "currency": "USD",
            "method": "bootstrap",
            "curve_day_count": "act_365f",
            "ois_compounding": null,
            "role": {
                "discount": {
                    "projection_curve_id": "USD-OIS"
                }
            },
            "quotes": [
                {
                    "deposit": {
                        "index_id": "USD-SOFR-OIS",
                        "pillar": { "date": "2025-02-03" },
                        "rate": 0.043
                    }
                },
                {
                    "fra": {
                        "index_id": "USD-SOFR-3M",
                        "start": {
                            "tenor": {
                                "count": 3,
                                "unit": "months"
                            }
                        },
                        "end": { "date": "2025-07-02" },
                        "rate": 0.041
                    }
                },
                {
                    "futures": {
                        "contract": "CME:SR3",
                        "expiry": "2025-09-17",
                        "price": 95.75,
                        "convexity_adjustment": 0.0001
                    }
                },
                {
                    "swap": {
                        "index_id": "USD-SOFR-OIS",
                        "pillar": {
                            "tenor": {
                                "count": 5,
                                "unit": "years"
                            }
                        },
                        "rate": 0.039,
                        "spread_decimal": 0.00025
                    }
                }
            ]
        });

        let mut legacy = json.clone();
        legacy["quotes"][2]["futures"]["vol_surface_id"] =
            serde_json::Value::String("USD-SR3-VOL".to_string());
        assert!(
            serde_json::from_value::<RateCalibrationRecipe>(legacy).is_err(),
            "removed futures volatility-surface IDs must not be accepted"
        );

        let recipe: RateCalibrationRecipe =
            serde_json::from_value(json).expect("mixed typed rate recipe");
        let serialized = serde_json::to_value(recipe).expect("serialize mixed typed rate recipe");
        let _restored: RateCalibrationRecipe =
            serde_json::from_value(serialized.clone()).expect("round-trip mixed typed rate recipe");

        assert_eq!(
            serialized["quotes"][0]["deposit"]["pillar"]["date"],
            "2025-02-03"
        );
        assert_eq!(serialized["quotes"][1]["fra"]["start"]["tenor"]["count"], 3);
        assert_eq!(serialized["quotes"][3]["swap"]["spread_decimal"], 0.00025);
    }

    #[test]
    fn global_solve_requires_explicit_jacobian_policy() {
        let json = serde_json::json!({
            "execution": "benchmark",
            "currency": "USD",
            "method": { "global_solve": {} },
            "curve_day_count": "act_365f",
            "ois_compounding": null,
            "role": {
                "discount": {
                    "projection_curve_id": "USD-OIS"
                }
            },
            "quotes": []
        });

        assert!(serde_json::from_value::<RateCalibrationRecipe>(json).is_err());
    }
}
