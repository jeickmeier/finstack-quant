//! A tranche's fitted Student-t dependence law and its calibration basis.

use super::MarketContext;
use crate::dates::Date;
use crate::decimal::f64_to_decimal;
use crate::math::interp::exact_f64_eq;
use crate::types::{CurveId, TrancheInterval};
use crate::{Error, InputError, Result};
use std::sync::Arc;

/// Single-tranche Student-t fit on a dated index and a fixed asset correlation.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StudentTFit {
    /// Authored identifier selected by trades using this fitted law.
    pub id: String,
    /// Identifier of the original tranche quote.
    pub quote_id: String,
    /// Market identifier of the index pool.
    pub index_id: String,
    /// Canonical digest of the exact market ID, original exposures and hazard roles.
    pub exposure_fingerprint: String,
    /// Published index series.
    pub series: u16,
    /// Published version within the index series.
    pub index_version: u16,
    /// Literal contractual maturity of the quoted tranche.
    #[schemars(with = "crate::wire::DateWire")]
    #[serde(deserialize_with = "crate::wire::DateWire::deserialize_date")]
    pub maturity: Date,
    /// Original pool principal fraction at which losses begin to affect the tranche.
    pub attachment: f64,
    /// Original pool principal fraction at which the tranche is exhausted.
    pub detachment: f64,
    /// Discount role used to value premium, protection and settlement.
    pub discount_curve_id: CurveId,
    /// Valuation close at calibration.
    #[schemars(with = "crate::wire::DateWire")]
    #[serde(deserialize_with = "crate::wire::DateWire::deserialize_date")]
    pub base_date: Date,
    /// Unitless Student-t degrees of freedom inferred from the quote, in `(2, 1e8]`.
    pub degrees_of_freedom: f64,
    /// Fixed asset correlation applied at both active tranche boundaries.
    pub correlation: f64,
}

impl StudentTFit {
    pub(super) fn validate_pool(
        &self,
        pool: &crate::market_data::term_structures::CreditIndexData,
    ) -> Result<()> {
        if pool.get_exposure_fingerprint(&self.index_id)? != self.exposure_fingerprint {
            return Err(Error::Validation(format!(
                "Student-t fit {} does not match its original credit pool",
                self.id
            )));
        }
        Ok(())
    }
}

impl MarketContext {
    /// Publish a validated set of Student-t parameters under the authored identifier.
    ///
    /// # Arguments
    ///
    /// * `fit` - Dated index identity, boundary fractions, fitted degrees of freedom
    ///   and fixed asset correlation used together to price a tranche.
    ///
    /// # Errors
    ///
    /// Requires the original pool to be registered. Rejects changed exposures, invalid
    /// tranche bounds, dates, model parameters or identifiers.
    pub fn insert_student_t_fit_mut(&mut self, fit: StudentTFit) -> Result<()> {
        if [
            &fit.id,
            &fit.quote_id,
            fit.index_id.as_str(),
            fit.discount_curve_id.as_str(),
        ]
        .iter()
        .any(|key| key.trim().is_empty())
            || fit.index_version == 0
            || fit.base_date >= fit.maturity
            || !fit.degrees_of_freedom.is_finite()
            || fit.degrees_of_freedom <= 2.0
            || fit.degrees_of_freedom > crate::math::distributions::MAX_CHI_SQUARED_DF
            || !(0.0..1.0).contains(&fit.correlation)
        {
            return Err(Error::Validation(format!(
                "Invalid fitted Student-t parameters or contract for {}",
                fit.id
            )));
        }
        TrancheInterval::from_decimal_fractions(
            f64_to_decimal(fit.attachment)?,
            f64_to_decimal(fit.detachment)?,
        )?;
        fit.validate_pool(self.get_credit_index(&fit.index_id)?.as_ref())?;
        if let Some(previous) = self.student_t_fits.get(&fit.id)
            && (previous.index_id != fit.index_id
                || previous.series != fit.series
                || previous.index_version != fit.index_version
                || previous.maturity != fit.maturity
                || !exact_f64_eq(previous.attachment, fit.attachment)
                || !exact_f64_eq(previous.detachment, fit.detachment)
                || previous.discount_curve_id != fit.discount_curve_id)
        {
            return Err(Error::Validation(format!(
                "Student-t fit ID {} is already bound to another tranche",
                fit.id
            )));
        }
        Arc::make_mut(&mut self.student_t_fits).insert(fit.id.clone(), fit);
        self.invalidate_scratch_tokens();
        Ok(())
    }

    /// Every published Student-t fit, in identifier order.
    ///
    /// Attribution snapshots these with the correlation family so a fitted
    /// dependence change between two markets is attributed rather than left
    /// in residual.
    pub fn student_t_fits(&self) -> impl Iterator<Item = &StudentTFit> {
        self.student_t_fits.values()
    }

    /// Remove every published Student-t fit.
    ///
    /// Used before installing a complete replacement set, so fits present
    /// only in the replaced market do not survive.
    pub fn clear_student_t_fits_mut(&mut self) {
        if !self.student_t_fits.is_empty() {
            self.student_t_fits = Arc::default();
            self.invalidate_scratch_tokens();
        }
    }

    /// Resolve a complete fitted Student-t law and its contractual basis.
    ///
    /// # Arguments
    ///
    /// * `id` - Exact market identifier authored on the calibration step.
    ///
    /// # Errors
    ///
    /// Returns a missing-market-data error when the fit is absent.
    pub fn get_student_t_fit(&self, id: &str) -> Result<&StudentTFit> {
        self.student_t_fits
            .get(id)
            .ok_or_else(|| InputError::NotFound { id: id.to_owned() }.into())
    }
}
