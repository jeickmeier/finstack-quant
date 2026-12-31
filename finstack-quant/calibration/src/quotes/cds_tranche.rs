//! CDS tranche market quote schema.

use super::ids::QuoteId;
use finstack_quant_core::decimal::f64_to_decimal;
use finstack_quant_core::types::TrancheInterval;
use finstack_quant_core::validation::{
    require_with, validate_f64_finite, validate_f64_positive, validate_f64_unit_interval,
};
use finstack_quant_core::{Error, InputError, Result};
use finstack_quant_valuations_core::market::conventions::ids::CdsConventionKey;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

/// Market quote for a CDS index tranche.
///
/// CDS tranches represent slices of credit risk on a CDS index, defined by attachment and
/// detachment points. Quotes include upfront payments and running spreads for pricing.
///
/// # Upfront Convention
///
/// `upfront_fraction` is expressed as a **decimal fraction** of tranche notional (consistent with
/// `CdsQuote`). For example, `-0.025` means a -2.5% upfront payment. Values with `abs() > 1.0`
/// are rejected by [`CdsTrancheQuote::validate`].
///
/// # Examples
///
/// ```rust
/// use finstack_quant_calibration::quotes::CdsTrancheQuote;
/// use finstack_quant_calibration::quotes::QuoteId;
/// use finstack_quant_valuations_credit::cds_tranche::{TrancheSchedule, TrancheTerms, TrancheSettlement};
/// use finstack_quant_valuations_core::market::conventions::ids::{CdsConventionKey, CdsDocClause};
/// use finstack_quant_core::dates::Date;
/// use finstack_quant_core::currency::Currency;
///
/// # fn example() -> finstack_quant_core::Result<()> {
/// let quote = CdsTrancheQuote {
///     schedule: TrancheSchedule::Quarterly {
///         first_accrual_day: time::macros::date!(2025-03-20),
///         calendar_id: "nyse".into(),
///     },
///     terms: TrancheTerms {
///         first_covered_day: time::macros::date!(2025-03-20),
///         settlement: TrancheSettlement::same_day(),
///     },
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
///     upfront_fraction: -0.025,
///     coupon_bp: 500.0,
///     convention: CdsConventionKey {
///         currency: Currency::USD,
///         doc_clause: CdsDocClause::Cr14,
///     },
/// };
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields, remote = "Self")]
pub struct CdsTrancheQuote {
    /// Unique identifier.
    pub id: QuoteId,
    /// Index identifier (e.g. CDX.NA.HY).
    pub index: String,
    /// CDS index series number.
    pub series: u16,
    /// Published version of this index series, starting at one.
    pub index_version: u16,
    /// Original-pool attachment as a decimal fraction in `[0, 1)`, e.g. 0.03 for 3%.
    #[schemars(range(min = 0.0, max = 1.0))]
    pub attachment: f64,
    /// Original-pool detachment as a decimal fraction above attachment and at most 1,
    /// e.g. 0.07 for 7%. Both shortest decimals must fit Decimal and remain distinct in percent.
    #[schemars(range(min = 0.0, max = 1.0))]
    pub detachment: f64,
    /// Authored original premium anchor and calendar, or explicit coupon slices.
    pub schedule: finstack_quant_valuations_credit::cds_tranche::TrancheSchedule,
    /// First covered civil day, protection settlement, claims and loss controls.
    pub terms: finstack_quant_valuations_credit::cds_tranche::TrancheTerms,
    /// Unadjusted final day of coverage and premium accrual.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub maturity: finstack_quant_core::dates::Date,
    /// Upfront payment as a decimal fraction of tranche notional (e.g., -0.025 for -2.5%).
    #[schemars(range(min = -1.0, max = 1.0))]
    pub upfront_fraction: f64,
    /// Maximum accepted absolute repricing error as a fraction of original tranche notional.
    pub fit_tolerance: f64,
    /// Whether the signed upfront is clean or actual buyer settlement cash.
    /// A clean upfront requires subtracting accrued premium through valuation close.
    /// This field is independent of the residual running quote basis on the terms.
    pub upfront_basis: super::CdsUpfrontBasis,
    /// Contractual buyer cash settlement date for this quote.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub settlement_date: finstack_quant_core::dates::Date,
    /// Recognized credit events as of the quote close, in original pool units.
    pub credit_events: Vec<finstack_quant_valuations_credit::cds_tranche::TrancheCreditEvent>,
    /// Finite signed contractual running coupon in basis points, including zero.
    pub coupon_bp: f64,
    /// Convention key (currency + doc clause).
    pub convention: CdsConventionKey,
}

finstack_quant_valuations_core::validate_on_deserialize!(
    CdsTrancheQuote,
    CdsTrancheQuote::validate
);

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
    /// use finstack_quant_valuations_credit::cds_tranche::{TrancheSchedule, TrancheTerms, TrancheSettlement};
    /// use finstack_quant_valuations_core::market::conventions::ids::{CdsConventionKey, CdsDocClause};
    /// use finstack_quant_core::dates::Date;
    /// use finstack_quant_core::currency::Currency;
    ///
    /// # fn example() -> finstack_quant_core::Result<()> {
    /// let quote = CdsTrancheQuote {
    ///     schedule: TrancheSchedule::Quarterly {
    ///         first_accrual_day: time::macros::date!(2025-03-20),
    ///         calendar_id: "nyse".into(),
    ///     },
    ///     terms: TrancheTerms {
    ///         first_covered_day: time::macros::date!(2025-03-20),
    ///         settlement: TrancheSettlement::same_day(),
    ///     },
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
    ///     upfront_fraction: -0.025,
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

    /// Validate the tranche interval, signed coupon, upfront, premium dates,
    /// coverage, settlement calendar and numerical controls before pricing.
    pub fn validate(&self) -> Result<()> {
        self.validated_interval().map(|_| ())
    }

    /// Validate the quote and return its pricing interval and exact notional fraction.
    pub(crate) fn validated_interval(&self) -> Result<(TrancheInterval, Decimal)> {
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
        validate_f64_finite(self.upfront_fraction, "upfront_fraction")?;
        require_with(self.upfront_fraction.abs() <= 1.0, || {
            format!(
                "Invalid upfront_fraction: |value| exceeds 1 (got {})",
                self.upfront_fraction
            )
        })?;
        validate_f64_finite(self.coupon_bp, "coupon_bp")?;
        self.schedule
            .validate(self.terms.first_covered_day, self.maturity)?;
        self.terms.settlement.validate_controls()?;
        let attachment = f64_to_decimal(self.attachment)?;
        let detachment = f64_to_decimal(self.detachment)?;
        let interval = TrancheInterval::from_decimal_fractions(attachment, detachment)?;
        let width = detachment
            .checked_sub(attachment)
            .ok_or(InputError::ConversionOverflow)?;
        Ok((interval, width))
    }
}
