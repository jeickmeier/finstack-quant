//! CDS tranche market quote schema.

use super::ids::QuoteId;
use finstack_quant_core::validation::{
    require_with, validate_f64_finite, validate_f64_positive, validate_f64_unit_interval,
};
use finstack_quant_core::{Error, Result};
use finstack_quant_valuations_core::market::conventions::ids::CdsConventionKey;
use serde::{Deserialize, Serialize};

/// Market quote for a CDS index tranche.
///
/// CDS tranches represent slices of credit risk on a CDS index, defined by attachment and
/// detachment points. Quotes include upfront payments and running spreads for pricing.
///
/// # Upfront Convention
///
/// `upfront_pct` is expressed as a **decimal fraction** of tranche notional (consistent with
/// `CdsQuote`). For example, `-0.025` means a -2.5% upfront payment. Values with `abs() > 1.0`
/// are rejected by [`CdsTrancheQuote::validate`].
///
/// # Examples
///
/// ```rust
/// use finstack_quant_calibration::quotes::CdsTrancheQuote;
/// use finstack_quant_calibration::quotes::QuoteId;
/// use finstack_quant_valuations_core::market::conventions::ids::{CdsConventionKey, CdsDocClause};
/// use finstack_quant_core::dates::Date;
/// use finstack_quant_core::currency::Currency;
///
/// # fn example() -> finstack_quant_core::Result<()> {
/// let quote = CdsTrancheQuote {
///     fit_tolerance: 1e-3,
///     upfront_basis: finstack_quant_calibration::quotes::CdsUpfrontBasis::ActualCash,
///     settlement_date: time::macros::date!(2025-03-26),
///     credit_events: Vec::new(),
///     id: QuoteId::new("CDX-IG-3-7"),
///     index: "CDX.NA.IG".to_string(),
///     series: 46,
///     index_version: 1,
///     attachment: 0.03,
///     detachment: 0.07,
///     maturity: Date::from_calendar_date(2029, time::Month::June, 20).unwrap(),
///     upfront_pct: -0.025,
///     coupon_bp: 500.0,
///     convention: CdsConventionKey {
///         currency: Currency::USD,
///         doc_clause: CdsDocClause::Cr14,
///     },
/// };
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct CdsTrancheQuote {
    /// Unique identifier.
    pub id: QuoteId,
    /// Index identifier (e.g. CDX.NA.HY).
    pub index: String,
    /// CDS index series number.
    pub series: u16,
    /// Published version of this index series, starting at one.
    pub index_version: u16,
    /// Attachment point (decimal, e.g. 0.03).
    pub attachment: f64,
    /// Detachment point (decimal, e.g. 0.07).
    pub detachment: f64,
    /// Maturity date.
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "finstack_quant_core::wire::DateWire")
    )]
    pub maturity: finstack_quant_core::dates::Date,
    /// Upfront payment as a decimal fraction of tranche notional (e.g., -0.025 for -2.5%).
    pub upfront_pct: f64,
    /// Maximum accepted absolute repricing error as a fraction of original tranche notional.
    pub fit_tolerance: f64,
    /// Whether the signed upfront is clean or actual buyer settlement cash.
    pub upfront_basis: super::CdsUpfrontBasis,
    /// Contractual buyer cash settlement date for this quote.
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "finstack_quant_core::wire::DateWire")
    )]
    pub settlement_date: finstack_quant_core::dates::Date,
    /// Recognized credit events as of the quote close, in original pool units.
    pub credit_events: Vec<finstack_quant_valuations_credit::cds_tranche::TrancheCreditEvent>,
    /// Contractual running coupon of the tranche, in basis points.
    pub coupon_bp: f64,
    /// Convention key (currency + doc clause).
    pub convention: CdsConventionKey,
}

impl CdsTrancheQuote {
    /// Get the unique identifier of the quote.
    ///
    /// # Returns
    ///
    /// A reference to the quote's [`QuoteId`].
    ///
    /// # Examples
    ///
    /// ```rust
    /// use finstack_quant_calibration::quotes::CdsTrancheQuote;
    /// use finstack_quant_calibration::quotes::QuoteId;
    /// use finstack_quant_valuations_core::market::conventions::ids::{CdsConventionKey, CdsDocClause};
    /// use finstack_quant_core::dates::Date;
    /// use finstack_quant_core::currency::Currency;
    ///
    /// # fn example() -> finstack_quant_core::Result<()> {
    /// let quote = CdsTrancheQuote {
    ///     fit_tolerance: 1e-3,
    ///     upfront_basis: finstack_quant_calibration::quotes::CdsUpfrontBasis::ActualCash,
    ///     settlement_date: time::macros::date!(2025-03-26),
    ///     credit_events: Vec::new(),
    ///     id: QuoteId::new("CDX-IG-3-7"),
    ///     index: "CDX.NA.IG".to_string(),
    ///     series: 46,
    ///     index_version: 1,
    ///     attachment: 0.03,
    ///     detachment: 0.07,
    ///     maturity: Date::from_calendar_date(2029, time::Month::June, 20).unwrap(),
    ///     upfront_pct: -0.025,
    ///     coupon_bp: 500.0,
    ///     convention: CdsConventionKey {
    ///         currency: Currency::USD,
    ///         doc_clause: CdsDocClause::Cr14,
    ///     },
    /// };
    ///
    /// assert_eq!(quote.id().as_str(), "CDX-IG-3-7");
    /// # Ok(())
    /// # }
    /// ```
    pub fn id(&self) -> &QuoteId {
        &self.id
    }

    /// Validate attachment/detachment, running spread, and decimal upfront bounds.
    pub fn validate(&self) -> Result<()> {
        if self.index_version == 0 {
            return Err(finstack_quant_core::Error::Validation(
                "Index version must be positive".into(),
            ));
        }
        validate_f64_positive(self.fit_tolerance, "fit_tolerance")?;
        validate_f64_unit_interval(self.attachment, "attachment")?;
        validate_f64_unit_interval(self.detachment, "detachment")?;
        if self.attachment >= self.detachment {
            return Err(Error::Validation(format!(
                "attachment must be less than detachment; got attachment={}, detachment={}",
                self.attachment, self.detachment
            )));
        }
        validate_f64_finite(self.upfront_pct, "upfront_pct")?;
        require_with(self.upfront_pct.abs() <= 1.0, || {
            format!(
                "Invalid upfront_pct: |value| exceeds 1 (got {})",
                self.upfront_pct
            )
        })?;
        validate_f64_positive(self.coupon_bp, "coupon_bp")
    }
}
