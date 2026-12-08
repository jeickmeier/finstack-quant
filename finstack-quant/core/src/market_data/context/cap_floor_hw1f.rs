//! Atomic Hull–White cap/floor calibrations, identified by their market roles.

use super::MarketContext;
use crate::dates::Date;
use crate::math::piecewise::PiecewiseConstantCurve;
use crate::types::{CurveId, IndexId};
use crate::{Error, InputError, Result};
use std::sync::Arc;

/// Market identities of a calibrated cap/floor volatility strip.
#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct CapFloorHullWhiteKey {
    /// Discount curve used for premium and coupon present values.
    pub discount_curve_id: CurveId,
    /// Projection curve used for the coupon's term forward rate.
    pub forward_curve_id: CurveId,
    /// Contractual rate index defining the quoted caplet schedule.
    pub index_id: IndexId,
}

impl std::fmt::Display for CapFloorHullWhiteKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("cap_floor_hw1f")?;
        for id in [
            self.discount_curve_id.as_str(),
            self.forward_curve_id.as_str(),
            self.index_id.as_str(),
        ] {
            write!(f, "/{}:{id}", id.len())?;
        }
        Ok(())
    }
}

/// Absolute short-rate volatility per square root ACT/365F model year.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum CapFloorHullWhiteVolatility {
    /// Positive constant short-rate volatility.
    Scalar(f64),
    /// Right-continuous absolute volatility by ACT/365F time from the model's base date.
    Piecewise(PiecewiseConstantCurve),
}

/// Complete fitted model for one cap/floor strip.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct CapFloorHullWhiteModel {
    /// Market roles identifying the fitted strip.
    pub key: CapFloorHullWhiteKey,
    /// Valuation date at which the volatility clock starts.
    #[cfg_attr(feature = "json-schema", schemars(with = "crate::wire::DateWire"))]
    pub base_date: Date,
    /// Mean reversion in inverse model years, finite and positive.
    pub kappa: f64,
    /// Volatility fitted together with this mean reversion.
    pub volatility: CapFloorHullWhiteVolatility,
}

impl MarketContext {
    /// Install the complete calibration atomically for its exact market roles.
    ///
    /// # Arguments
    ///
    /// * `model` - Fitted mean reversion, absolute rate volatility and valuation
    ///   date for the specified discount curve, projection curve and index.
    ///
    /// # Errors
    ///
    /// Returns a validation error for empty identifiers or invalid parameters.
    pub fn insert_cap_floor_hw1f_mut(&mut self, model: CapFloorHullWhiteModel) -> Result<()> {
        let key = &model.key;
        if [
            key.discount_curve_id.as_str(),
            key.forward_curve_id.as_str(),
            key.index_id.as_str(),
        ]
        .iter()
        .any(|id| id.trim().is_empty())
        {
            return Err(Error::Validation(
                "cap/floor Hull-White model requires three non-blank market roles".into(),
            ));
        }
        if !model.kappa.is_finite() || model.kappa <= 0.0 {
            return Err(Error::Validation(
                "cap/floor Hull-White mean reversion must be positive and finite".into(),
            ));
        }
        if let CapFloorHullWhiteVolatility::Scalar(sigma) = &model.volatility
            && (!sigma.is_finite() || *sigma <= 0.0)
        {
            return Err(Error::Validation(
                "cap/floor Hull-White scalar volatility must be positive and finite".into(),
            ));
        }
        Arc::make_mut(&mut self.cap_floor_hw1f_models).insert(model.key.clone(), model);
        self.invalidate_scratch_tokens();
        Ok(())
    }

    /// Every installed cap/floor Hull–White calibration, in key order.
    ///
    /// Attribution snapshots these with the volatility family so a model
    /// change between two markets is attributed rather than left in residual.
    pub fn cap_floor_hw1f_models(&self) -> impl Iterator<Item = &CapFloorHullWhiteModel> {
        self.cap_floor_hw1f_models.values()
    }

    /// Remove every installed cap/floor Hull–White calibration.
    ///
    /// Used before installing a complete replacement set, so models present
    /// only in the replaced market do not survive.
    pub fn clear_cap_floor_hw1f_models_mut(&mut self) {
        if !self.cap_floor_hw1f_models.is_empty() {
            self.cap_floor_hw1f_models = Arc::default();
            self.invalidate_scratch_tokens();
        }
    }

    /// Read a complete cap/floor Hull–White calibration for an exact strip.
    ///
    /// # Arguments
    ///
    /// * `key` - Exact discount, projection and index identifiers used for calibration.
    ///
    /// # Errors
    ///
    /// Returns a missing-market-data error when the triple has no fitted model.
    pub fn get_cap_floor_hw1f(
        &self,
        key: &CapFloorHullWhiteKey,
    ) -> Result<&CapFloorHullWhiteModel> {
        self.cap_floor_hw1f_models.get(key).ok_or_else(|| {
            InputError::NotFound {
                id: key.to_string(),
            }
            .into()
        })
    }
}
