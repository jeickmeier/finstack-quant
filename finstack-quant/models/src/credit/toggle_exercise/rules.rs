//! Validated credit observations and single-coupon election rules.
use super::{EquityComparison, EquityComparisonParams, EquityDecision};
use finstack_quant_core::{Error, Result};
use serde::{Deserialize, Serialize};

/// Observable feature selected by a threshold or logistic rule.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CreditStateVariable {
    /// Annual decimal default intensity, measured on the identified basis.
    HazardRate,
    /// Signed distance on the caller's measure and horizon.
    DistanceToDefault,
    /// Debt divided by assets, with debt scope identified by the caller.
    Leverage,
}

/// Inputs at one eligible election, on the specified basis.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum CreditStateInput {
    /// One observed credit feature and its interpretation.
    Feature {
        /// Metric supplied to the exercise rule.
        variable: CreditStateVariable,
        /// Signed distance or nonnegative annual intensity or leverage ratio.
        value: f64,
        /// Nonempty source and definition, including measure and horizon when relevant.
        #[schemars(length(min = 1))]
        basis: String,
    },
    /// Two eligible actions in the same monetary units.
    EquityComparison {
        /// Positive firm asset value immediately before the coupon.
        #[schemars(extend("exclusiveMinimum" = 0.0))]
        asset_value: f64,
        /// Positive outstanding modeled debt before either action.
        #[schemars(extend("exclusiveMinimum" = 0.0))]
        debt: f64,
        /// Cash outflow under the cash election.
        #[schemars(range(min = 0.0))]
        cash_outflow: f64,
        /// Principal capitalized under the PIK election.
        #[schemars(range(min = 0.0))]
        pik_addition: f64,
    },
}

/// Immutable observation for one eligible coupon.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(try_from = "CreditStateInput")]
pub struct CreditState(CreditStateInput);

impl TryFrom<CreditStateInput> for CreditState {
    type Error = Error;

    fn try_from(input: CreditStateInput) -> Result<Self> {
        Self::new(input)
    }
}

impl CreditState {
    /// Check only the inputs meaningful to this election.
    ///
    /// # Arguments
    /// * `input` - One named and qualified feature or both action amounts with
    ///   pre-election assets and debt on the same monetary basis.
    pub fn new(input: CreditStateInput) -> Result<Self> {
        match &input {
            CreditStateInput::Feature {
                variable,
                value,
                basis,
            } => {
                if basis.trim().is_empty()
                    || !value.is_finite()
                    || (*variable != CreditStateVariable::DistanceToDefault && *value < 0.0)
                {
                    return Err(Error::Validation("credit feature requires a basis and finite value, nonnegative for hazard and leverage".into()));
                }
            }
            CreditStateInput::EquityComparison {
                asset_value,
                debt,
                cash_outflow,
                pik_addition,
            } => {
                if !asset_value.is_finite()
                    || *asset_value <= 0.0
                    || !debt.is_finite()
                    || *debt <= 0.0
                    || !cash_outflow.is_finite()
                    || *cash_outflow < 0.0
                    || !pik_addition.is_finite()
                    || *pik_addition < 0.0
                    || !(debt + pik_addition).is_finite()
                {
                    return Err(Error::Validation("equity comparison requires finite positive assets and debt, nonnegative cash and PIK amounts and representable debt after PIK".into()));
                }
            }
        }
        Ok(Self(input))
    }

    fn observation(&self, required: CreditStateVariable) -> Result<f64> {
        match &self.0 {
            CreditStateInput::Feature {
                variable, value, ..
            } if *variable == required => Ok(*value),
            _ => Err(Error::Validation(format!(
                "missing required toggle feature {required:?}"
            ))),
        }
    }

    /// Export the observed feature or action amounts, leaving inapplicable columns null.
    pub fn to_table(&self) -> Result<finstack_quant_core::table::TableEnvelope> {
        use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
        let (basis, values) = match &self.0 {
            CreditStateInput::Feature {
                variable,
                value,
                basis,
            } => {
                let mut values = [None; 7];
                let index = match variable {
                    CreditStateVariable::HazardRate => 0,
                    CreditStateVariable::DistanceToDefault => 1,
                    CreditStateVariable::Leverage => 2,
                };
                values[index] = Some(*value);
                (Some(basis.clone()), values)
            }
            CreditStateInput::EquityComparison {
                asset_value,
                debt,
                cash_outflow,
                pik_addition,
            } => (
                None,
                [
                    None,
                    None,
                    None,
                    Some(*asset_value),
                    Some(*debt),
                    Some(*cash_outflow),
                    Some(*pik_addition),
                ],
            ),
        };
        let names = [
            "hazard_rate",
            "distance_to_default",
            "leverage",
            "asset_value",
            "debt",
            "cash_outflow",
            "pik_addition",
        ];
        let mut columns: Vec<_> = names
            .into_iter()
            .zip(values)
            .map(|(name, value)| {
                TableColumn::new(name, TableColumnData::NullableFloat64(vec![value]))
            })
            .collect();
        columns.push(TableColumn::new(
            "basis",
            TableColumnData::NullableString(vec![basis]),
        ));
        TableEnvelope::new(columns, Default::default())
    }
}

/// Strict threshold direction. Equality elects cash.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ThresholdDirection {
    /// Pay in kind above the threshold.
    Above,
    /// Pay in kind below the threshold.
    Below,
}

/// Election rule for one eligible coupon.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum ToggleExerciseModel {
    /// Strict feature trigger.
    Threshold(ThresholdToggle),
    /// Conditional logistic probability.
    Stochastic(StochasticToggle),
    /// Single-coupon paired simulation of cash and PIK equity.
    EquityComparison(EquityComparison),
}

fn finite<'de, D: serde::Deserializer<'de>>(deserializer: D) -> std::result::Result<f64, D::Error> {
    let value = f64::deserialize(deserializer)?;
    if !value.is_finite() {
        return Err(serde::de::Error::custom(
            "toggle coefficient must be finite",
        ));
    }
    Ok(value)
}

/// Hard threshold toggle configuration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ThresholdToggle {
    state_variable: CreditStateVariable,
    #[serde(deserialize_with = "finite")]
    threshold: f64,
    direction: ThresholdDirection,
}

/// Logistic toggle configuration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StochasticToggle {
    state_variable: CreditStateVariable,
    #[serde(deserialize_with = "finite")]
    intercept: f64,
    #[serde(deserialize_with = "finite")]
    sensitivity: f64,
}

impl ToggleExerciseModel {
    /// Construct a strict threshold rule.
    ///
    /// # Arguments
    /// * `variable` - Annual hazard, signed distance or debt-to-assets ratio to observe.
    /// * `threshold` - Finite trigger in that feature's units.
    /// * `direction` - Strict side of the trigger on which to elect PIK.
    pub fn threshold(
        variable: CreditStateVariable,
        threshold: f64,
        direction: ThresholdDirection,
    ) -> Result<Self> {
        finstack_quant_core::validation::validate_f64_finite(threshold, "threshold")?;
        Ok(Self::Threshold(ThresholdToggle {
            state_variable: variable,
            threshold,
            direction,
        }))
    }

    /// Construct a conditional logistic election rule.
    ///
    /// # Arguments
    /// * `variable` - Annual hazard, signed distance or debt-to-assets ratio to observe.
    /// * `intercept` - Finite log odds at zero feature value.
    /// * `sensitivity` - Finite slope of log odds per feature unit.
    pub fn stochastic(
        variable: CreditStateVariable,
        intercept: f64,
        sensitivity: f64,
    ) -> Result<Self> {
        finstack_quant_core::validation::validate_f64_finite(intercept, "intercept")?;
        finstack_quant_core::validation::validate_f64_finite(sensitivity, "sensitivity")?;
        Ok(Self::Stochastic(StochasticToggle {
            state_variable: variable,
            intercept,
            sensitivity,
        }))
    }

    /// Construct a paired, discretely monitored comparison of two equity outcomes.
    ///
    /// # Arguments
    /// * `params` - Explicit GBM assumptions, horizon, monitoring steps, paths, work limit and PCG replay identity.
    pub fn equity_comparison(params: EquityComparisonParams) -> Result<Self> {
        Ok(Self::EquityComparison(params.try_into()?))
    }

    /// Feature required by this policy, or none for the two-action comparison.
    pub fn state_variable(&self) -> Option<CreditStateVariable> {
        match self {
            Self::Threshold(t) => Some(t.state_variable),
            Self::Stochastic(s) => Some(s.state_variable),
            Self::EquityComparison(_) => None,
        }
    }

    /// Bind a coupon identity to the base replay stream before running a decision.
    ///
    /// # Arguments
    /// * `offset` - Zero-based decision index added to the configured stream
    ///   with checked arithmetic. Feature rules have no internal stream.
    pub fn for_decision(&self, offset: u64) -> Result<Self> {
        let mut bound = self.clone();
        if let Self::EquityComparison(comparison) = &mut bound {
            comparison.advance_stream(offset)?;
        }
        Ok(bound)
    }

    /// Report the action, paired mean, origin tests and exact replay controls.
    ///
    /// # Arguments
    /// * `state` - Pre-election assets, modeled debt and the two eligible payment amounts.
    pub fn compare_equity(&self, state: &CreditState) -> Result<EquityDecision> {
        match (self, &state.0) {
            (
                Self::EquityComparison(comparison),
                CreditStateInput::EquityComparison {
                    asset_value,
                    debt,
                    cash_outflow,
                    pik_addition,
                },
            ) => comparison.evaluate(*asset_value, *debt, *cash_outflow, *pik_addition),
            _ => Err(Error::Validation(
                "compare_equity requires an equity comparison rule and action amounts".into(),
            )),
        }
    }

    /// Decide whether this coupon is paid in kind.
    ///
    /// # Arguments
    /// * `state` - Qualified selected feature or pre-election assets, debt and both action amounts.
    /// * `u` - Explicit [0, 1) uniform for the stochastic rule, ignored by
    ///   thresholds and omitted for equity comparisons with their own replay stream.
    pub fn should_pik(&self, state: &CreditState, u: Option<f64>) -> Result<bool> {
        match self {
            Self::Threshold(t) => {
                let x = state.observation(t.state_variable)?;
                Ok(match t.direction {
                    ThresholdDirection::Above => x > t.threshold,
                    ThresholdDirection::Below => x < t.threshold,
                })
            }
            Self::Stochastic(s) => {
                let x = state.observation(s.state_variable)?;
                let draw = u.filter(|draw| (0.0..1.0).contains(draw)).ok_or_else(|| {
                    Error::Validation("stochastic toggle requires a uniform in [0, 1)".into())
                })?;
                let eta = s.sensitivity.mul_add(x, s.intercept);
                finstack_quant_core::validation::validate_f64_finite(eta, "logistic predictor")?;
                Ok(draw == 0.0 || draw.ln() - (-draw).ln_1p() < eta)
            }
            Self::EquityComparison(_) => {
                if u.is_some() {
                    return Err(Error::Validation(
                        "equity comparison takes seed and stream, not a uniform".into(),
                    ));
                }
                Ok(self.compare_equity(state)?.should_pik)
            }
        }
    }
}
