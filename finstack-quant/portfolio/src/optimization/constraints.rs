//! Declarative portfolio optimization constraints and inequality operators.

use super::types::MetricExpr;
use super::universe::PositionFilter;
use serde::{Deserialize, Serialize};

/// Inequality/equality operator.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Inequality {
    /// Less‑than or equal: `lhs <= rhs`.
    Le,
    /// Greater‑than or equal: `lhs >= rhs`.
    Ge,
    /// Equality: `lhs == rhs`.
    Eq,
}

impl std::str::FromStr for Inequality {
    type Err = crate::Error;

    /// Parse an inequality from its serde name or symbol alias.
    ///
    /// Accepts `le`/`<=`, `ge`/`>=` and `eq`/`==`.
    ///
    /// # Arguments
    ///
    /// * `s` - Operator text; matching is exact (no trimming, no case folding).
    ///
    /// # Errors
    ///
    /// Returns an invalid-input error naming the unrecognised text.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "le" | "<=" => Ok(Self::Le),
            "ge" | ">=" => Ok(Self::Ge),
            "eq" | "==" => Ok(Self::Eq),
            other => Err(crate::Error::invalid_input(format!(
                "Unknown inequality {other:?}; expected one of le/ge/eq or <=/>=/=="
            ))),
        }
    }
}

/// Declarative constraint specification.
#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Constraint {
    /// General metric bound, e.g. duration `<= 4.0`.
    MetricBound {
        /// Name the bound's slack is reported under. Unlabeled bounds report
        /// as `metric_bound[<index>]` (their index in the constraint list);
        /// two constraints reporting under one name (including `budget` and
        /// the turnover cap's name) are rejected.
        label: Option<String>,
        /// Metric expression on the left‑hand side.
        metric: MetricExpr,
        /// Operator (<=, >=, ==).
        op: Inequality,
        /// Right‑hand side constant.
        rhs: f64,
    },

    /// Weight bounds for all positions matching the filter.
    ///
    /// For an existing position the first matching bound replaces the
    /// weighting scheme's default box (long `[0, 1]`, short or negative-PV
    /// `[-1, 0]`, `UnitScaling` `[0, ∞)`), so a bound may widen it: a 130/30
    /// `[-0.3, 1.3]` allows leverage and a sign flip, and a cap on a
    /// negative-PV holding is the range the solver uses. Further matching
    /// bounds, and a candidate's own `min_weight`/`max_weight`, intersect;
    /// an empty intersection is an error naming the position. Each side of a
    /// traded position reports its slack under `<label>[<position_id>].min`
    /// or `.max`, naming the bound that set it (`weight_bounds` unlabeled).
    WeightBounds {
        /// Human‑readable label for debugging/diagnostics.
        label: Option<String>,
        /// Filter to select positions for this constraint.
        filter: PositionFilter,
        /// Inclusive minimum weight.
        min: f64,
        /// Inclusive maximum weight.
        max: f64,
    },

    /// Maximum turnover constraint: `Σ |w_new - w_current| <= max_turnover`.
    MaxTurnover {
        /// Human‑readable label for debugging/diagnostics.
        label: Option<String>,
        /// Maximum allowed turnover (sum of absolute weight changes).
        max_turnover: f64,
    },

    /// Budget/normalization constraint: usually `∑ w_i == 1.0`.
    ///
    /// Without one, the optimizer keeps the starting book's net share,
    /// `∑ w_i == ∑ w0_i` (net / gross: 1 for a long-only book).
    Budget {
        /// Right‑hand side constant (typically 1.0 for normalization).
        rhs: f64,
    },
}

impl Constraint {
    /// Get the constraint label (for diagnostics).
    #[must_use]
    pub fn label(&self) -> Option<&str> {
        match self {
            Self::MetricBound { label, .. }
            | Self::WeightBounds { label, .. }
            | Self::MaxTurnover { label, .. } => label.as_deref(),
            Self::Budget { .. } => Some("budget"),
        }
    }

    /// Attach a diagnostic label to this constraint.
    ///
    /// Chain after a constructor, e.g.
    /// `Constraint::exposure_limit("rating", "CCC", 0.2)?.with_label("ccc_limit")`.
    ///
    /// No-op for [`Constraint::Budget`], which always reports the fixed label
    /// `"budget"` via [`Constraint::label`].
    ///
    /// # Arguments
    ///
    /// * `label` - Diagnostic name used as the key in
    ///   [`super::PortfolioOptimizationResult::constraint_slacks`] and
    ///   [`super::PortfolioOptimizationResult::binding_constraints`].
    #[must_use]
    pub fn with_label(mut self, label: impl Into<String>) -> Self {
        let label_str = label.into();
        match &mut self {
            Self::MetricBound { label, .. }
            | Self::WeightBounds { label, .. }
            | Self::MaxTurnover { label, .. } => {
                *label = Some(label_str);
            }
            Self::Budget { .. } => {}
        }
        self
    }

    /// Shorthand for attribute exposure limit: `sum w_i * I[attr == value] <= max_share`.
    ///
    /// # Arguments
    ///
    /// * `key` - Position attribute key to test, such as `rating` or `sector`.
    /// * `value` - Text attribute value that marks a position as in the bucket
    ///   (exact match).
    /// * `max_share` - Weight share of the bucket, as a decimal fraction of the
    ///   portfolio in `[0, 1]`; the bucket weight must be at most this.
    ///
    /// # Errors
    ///
    /// Returns [`crate::Error::InvalidInput`] if `max_share` is not in `[0, 1]`.
    pub fn exposure_limit(
        key: impl Into<String>,
        value: impl Into<String>,
        max_share: f64,
    ) -> crate::Result<Self> {
        Self::exposure_bound(key, value, "max_share", Inequality::Le, max_share)
    }

    /// Shorthand for attribute exposure minimum: `sum w_i * I[attr == value] >= min_share`.
    ///
    /// # Arguments
    ///
    /// * `key` - Position attribute key to test, such as `rating` or `sector`.
    /// * `value` - Text attribute value that marks a position as in the bucket
    ///   (exact match).
    /// * `min_share` - Weight share of the bucket, as a decimal fraction of the
    ///   portfolio in `[0, 1]`; the bucket weight must be at least this.
    ///
    /// # Errors
    ///
    /// Returns [`crate::Error::InvalidInput`] if `min_share` is not in `[0, 1]`.
    pub fn exposure_minimum(
        key: impl Into<String>,
        value: impl Into<String>,
        min_share: f64,
    ) -> crate::Result<Self> {
        Self::exposure_bound(key, value, "min_share", Inequality::Ge, min_share)
    }

    /// `sum w_i * I[attr == value] OP share`, with `share` checked to lie in `[0, 1]`.
    fn exposure_bound(
        key: impl Into<String>,
        value: impl Into<String>,
        share_name: &str,
        op: Inequality,
        share: f64,
    ) -> crate::Result<Self> {
        if !(0.0..=1.0).contains(&share) {
            return Err(crate::Error::invalid_input(format!(
                "{share_name} must be in [0, 1], got {share}"
            )));
        }
        Ok(Self::MetricBound {
            label: None,
            metric: super::types::MetricExpr::WeightedSum {
                metric: super::types::PerPositionMetric::AttributeIndicator(
                    crate::types::AttributeTest::new(
                        key,
                        crate::types::ComparisonOp::Eq,
                        crate::types::AttributeValue::Text(value.into()),
                    ),
                ),
                filter: None,
            },
            op,
            rhs: share,
        })
    }

    /// Check the constraint's own inputs, independent of any portfolio.
    ///
    /// [`super::optimize`] calls this for every constraint before solving, so
    /// constraints built directly as variants or deserialized from JSON get the
    /// same checks. Rules per variant:
    ///
    /// - `Budget`: `rhs` finite and non-negative.
    /// - `WeightBounds`: `min` and `max` finite with `min <= max`, and any
    ///   numeric attribute thresholds inside `filter` finite.
    /// - `MaxTurnover`: `max_turnover` finite and non-negative.
    /// - `MetricBound`: `rhs` finite, and any `Constant` or numeric attribute
    ///   thresholds inside `metric` and its filter finite. The bound is generic
    ///   (a duration, a yield, an exposure share), so no range is imposed; the
    ///   `[0, 1]` share range is checked by [`Constraint::exposure_limit`] and
    ///   [`Constraint::exposure_minimum`], which build the exposure shape.
    ///
    /// # Returns
    ///
    /// `Ok(())` when every input satisfies the rules above.
    ///
    /// # Errors
    ///
    /// Returns [`crate::Error::InvalidInput`] naming the offending input.
    pub fn validate(&self) -> crate::Result<()> {
        match self {
            Self::MetricBound { metric, rhs, .. } => {
                if !rhs.is_finite() {
                    return Err(crate::Error::invalid_input(format!(
                        "metric bound rhs must be finite, got {rhs}"
                    )));
                }
                metric.validate()?;
            }
            Self::WeightBounds {
                filter, min, max, ..
            } => {
                if !min.is_finite() || !max.is_finite() || min > max {
                    return Err(crate::Error::invalid_input(format!(
                        "weight bounds min ({min}) and max ({max}) must be finite with min <= max"
                    )));
                }
                filter.validate()?;
            }
            Self::MaxTurnover { max_turnover, .. } => {
                if !max_turnover.is_finite() || *max_turnover < 0.0 {
                    return Err(crate::Error::invalid_input(format!(
                        "max_turnover must be finite and non-negative, got {max_turnover}"
                    )));
                }
            }
            Self::Budget { rhs } => {
                if !rhs.is_finite() || *rhs < 0.0 {
                    return Err(crate::Error::invalid_input(format!(
                        "budget rhs must be finite and non-negative, got {rhs}"
                    )));
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_exposure_limit_validation() {
        assert!(Constraint::exposure_limit("rating", "CCC", 0.0).is_ok());
        assert!(Constraint::exposure_limit("rating", "CCC", 1.0).is_ok());
        assert!(Constraint::exposure_limit("rating", "CCC", 0.5).is_ok());

        let result = Constraint::exposure_limit("rating", "CCC", -0.1);
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("max_share"));

        let result = Constraint::exposure_limit("rating", "CCC", 1.5);
        assert!(result.is_err());
    }

    #[test]
    fn test_exposure_minimum_validation() {
        assert!(Constraint::exposure_minimum("rating", "IG", 0.5).is_ok());

        let result = Constraint::exposure_minimum("rating", "IG", -0.1);
        assert!(result.is_err());

        let result = Constraint::exposure_minimum("rating", "IG", 1.1);
        assert!(result.is_err());
    }

    #[test]
    fn validate_checks_each_variant() {
        let bounds = |min, max| Constraint::WeightBounds {
            label: None,
            filter: PositionFilter::All,
            min,
            max,
        };
        assert!(bounds(0.0, 0.1).validate().is_ok());
        assert!(bounds(0.05, 0.05).validate().is_ok());
        assert!(bounds(0.2, 0.1).validate().is_err());
        assert!(bounds(f64::NAN, 0.1).validate().is_err());
        assert!(bounds(0.0, f64::INFINITY).validate().is_err());

        let turnover = |max_turnover| Constraint::MaxTurnover {
            label: None,
            max_turnover,
        };
        assert!(turnover(0.0).validate().is_ok());
        assert!(turnover(0.5).validate().is_ok());
        assert!(turnover(-0.1).validate().is_err());
        assert!(turnover(f64::NAN).validate().is_err());

        assert!(Constraint::Budget { rhs: 1.0 }.validate().is_ok());
        assert!(Constraint::Budget { rhs: 0.0 }.validate().is_ok());
        assert!(Constraint::Budget { rhs: -1.0 }.validate().is_err());
        assert!(Constraint::Budget { rhs: f64::NAN }.validate().is_err());

        let exposure = Constraint::exposure_limit("rating", "CCC", 0.2).expect("valid share");
        assert!(exposure.validate().is_ok());
        let Constraint::MetricBound {
            label, metric, op, ..
        } = exposure
        else {
            panic!("exposure_limit builds a metric bound");
        };
        let unbounded = Constraint::MetricBound {
            label,
            metric,
            op,
            rhs: f64::INFINITY,
        };
        assert!(unbounded.validate().is_err());

        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let bad_const = Constraint::MetricBound {
                label: None,
                metric: MetricExpr::WeightedSum {
                    metric: super::super::types::PerPositionMetric::Constant(bad),
                    filter: None,
                },
                op: Inequality::Le,
                rhs: 1.0,
            };
            assert!(bad_const.validate().is_err());

            let bad_filter = Constraint::WeightBounds {
                label: None,
                filter: PositionFilter::ByAttribute(crate::types::AttributeTest::new(
                    "score",
                    crate::types::ComparisonOp::Ge,
                    bad,
                )),
                min: 0.0,
                max: 1.0,
            };
            assert!(bad_filter.validate().is_err());
        }
    }
}
