//! CDS market quote schema.

use super::ids::{Pillar, QuoteId};
use finstack_quant_core::validation::{validate_f64_finite, validate_f64_positive};
use finstack_quant_core::{Error, Result};
use finstack_quant_valuations_core::market::conventions::ids::CdsConventionKey;
use serde::{Deserialize, Serialize};

/// Standard fixed running coupons for ISDA-style upfront CDS quotes.
///
/// North American conventions (SNAC) use 100bp (IG) and 500bp (HY);
/// European/STEC conventions additionally trade 25bp and 1000bp fixed
/// coupons (ISDA Standard European Contract, Big Bang/Small Bang 2009).
const STANDARD_UPFRONT_RUNNING_COUPONS_BP: [f64; 4] = [25.0, 100.0, 500.0, 1000.0];

fn is_standard_upfront_running_coupon_bp(coupon_bp: f64) -> bool {
    // Running coupons are quoted in whole bp market standards, so an absolute
    // tolerance is intentional here.
    STANDARD_UPFRONT_RUNNING_COUPONS_BP
        .iter()
        .any(|standard| (coupon_bp - standard).abs() <= 1e-9)
}

/// Market quote for credit default swap (CDS) instruments.
///
/// CDS quotes can be specified in three formats:
/// 1. **Par spread**: The spread that makes the CDS have zero present value
/// 2. **Upfront + running**: A fixed upfront payment plus a running spread
/// 3. **Conventional spread**: A fixed-coupon CDS quoted via a spread.
///    A separate flat hazard for each maturity converts it into a clean upfront
///    before the term curve is fitted.
///
/// # Examples
///
/// Par spread quote:
/// ```rust
/// use finstack_quant_calibration::quotes::CdsQuote;
/// use finstack_quant_calibration::quotes::{Pillar, QuoteId};
/// use finstack_quant_valuations_core::market::conventions::ids::{CdsConventionKey, CdsDocClause};
/// use finstack_quant_core::currency::Currency;
///
/// # fn example() -> finstack_quant_core::Result<()> {
/// let quote = CdsQuote::CdsParSpread {
///     id: QuoteId::new("CDS-ABC-CORP-5Y"),
///     entity: "ABC Corp".to_string(),
///     convention: CdsConventionKey {
///         currency: Currency::USD,
///         doc_clause: CdsDocClause::Cr14,
///     },
///     pillar: Pillar::Tenor("5Y".parse()?),
///     spread_bp: 150.0,
///     recovery_rate: 0.40,
/// };
/// # Ok(())
/// # }
/// ```
///
/// Upfront quote:
/// ```rust
/// use finstack_quant_calibration::quotes::{CdsQuote, CdsUpfrontBasis, CdsUpfrontParams, Pillar, QuoteId};
/// use finstack_quant_valuations_core::market::conventions::ids::{CdsConventionKey, CdsDocClause};
/// use finstack_quant_core::currency::Currency;
///
/// # fn example() -> finstack_quant_core::Result<()> {
/// let quote = CdsQuote::upfront(CdsUpfrontParams {
///     id: QuoteId::new("CDS-ABC-CORP-5Y"),
///     entity: "ABC Corp".to_string(),
///     convention: CdsConventionKey {
///         currency: Currency::USD,
///         doc_clause: CdsDocClause::Cr14,
///     },
///     pillar: Pillar::Tenor("5Y".parse()?),
///     coupon_bp: 500.0,
///     upfront_fraction: 0.02, // 2% of notional before the accrued premium rebate
///     upfront_basis: CdsUpfrontBasis::Clean,
///     recovery_rate: 0.40,
/// })?;
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum CdsQuote {
    /// Credit Default Swap (par spread).
    CdsParSpread {
        /// Unique identifier for the quote.
        id: QuoteId,
        /// Reference entity name.
        entity: String,
        /// Convention key (currency + doc clause).
        convention: CdsConventionKey,
        /// Maturity pillar.
        pillar: Pillar,
        /// Par spread in basis points (e.g. 100.0).
        spread_bp: f64,
        /// Recovery rate assumption (e.g. 0.40).
        recovery_rate: f64,
    },
    /// Conventional spread quoted on a standard fixed-coupon single-name or index CDS.
    /// Conversion uses a flat hazard calibrated independently for this maturity.
    /// The curve fits the resulting clean upfront and retains par-equivalent risk.
    CdsQuotedSpread {
        /// Unique identifier for the quote.
        id: QuoteId,
        /// Reference entity or index name.
        entity: String,
        /// Contract currency and documentation clause.
        convention: CdsConventionKey,
        /// Contract maturity as a tenor or an explicit calendar date.
        pillar: Pillar,
        /// Positive conventional spread in basis points, used only for conversion.
        spread_bp: f64,
        /// Contractual running coupon in basis points (25, 100, 500 or 1000).
        coupon_bp: f64,
        /// Recovery assumption as a decimal fraction.
        recovery_rate: f64,
    },
    /// Credit Default Swap (upfront + running).
    CdsUpfront {
        /// Unique identifier for the quote.
        id: QuoteId,
        /// Reference entity name.
        entity: String,
        /// Convention key.
        convention: CdsConventionKey,
        /// Maturity pillar.
        pillar: Pillar,
        /// Contractual running coupon in basis points (25.0, 100.0, 500.0 or 1000.0).
        coupon_bp: f64,
        /// Signed upfront fraction of notional (0.01 is 1%).
        upfront_fraction: f64,
        /// Whether the fraction is a clean quote or actual buyer cash at settlement.
        upfront_basis: CdsUpfrontBasis,
        /// Recovery rate assumption.
        recovery_rate: f64,
    },
}

/// Representation of a single-name CDS upfront quote.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CdsUpfrontBasis {
    /// Clean fraction of notional, before deducting the accrued premium rebate.
    Clean,
    /// Actual signed cash as a fraction of notional, including the rebate.
    ActualCash,
}

/// Fields for authoring an upfront-plus-running-coupon CDS quote.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CdsUpfrontParams {
    /// Unique identifier used to label the quote and its calibration residual.
    pub id: QuoteId,
    /// Reference entity name.
    pub entity: String,
    /// Contract currency and ISDA documentation clause.
    pub convention: CdsConventionKey,
    /// CDS maturity as a tenor or a calendar date.
    pub pillar: Pillar,
    /// Standard running coupon in basis points per annum (25, 100, 500 or 1000).
    pub coupon_bp: f64,
    /// Signed upfront amount as a fraction of notional. Positive amounts are paid by the protection buyer.
    pub upfront_fraction: f64,
    /// Whether the amount is a clean quote or actual cash at settlement.
    pub upfront_basis: CdsUpfrontBasis,
    /// Assumed recovery as a decimal fraction in `[0, 1)`.
    pub recovery_rate: f64,
}

impl CdsQuote {
    /// Build a validated quote with a standard running coupon and an upfront amount.
    ///
    /// # Arguments
    /// * `params` - Quote identity, CDS convention, maturity, coupon in basis
    ///   points, and upfront amount and recovery as fractions of notional.
    ///
    /// # Errors
    ///
    /// Returns a validation error if the running coupon is nonstandard, the upfront
    /// amount is non-finite, or the assumed recovery rate falls outside `[0, 1)`.
    pub fn upfront(params: CdsUpfrontParams) -> Result<Self> {
        let CdsUpfrontParams {
            id,
            entity,
            convention,
            pillar,
            coupon_bp,
            upfront_fraction,
            upfront_basis,
            recovery_rate,
        } = params;
        let quote = Self::CdsUpfront {
            id,
            entity,
            convention,
            pillar,
            coupon_bp,
            upfront_fraction,
            upfront_basis,
            recovery_rate,
        };
        quote.validate()?;
        Ok(quote)
    }

    /// Get the unique identifier of the quote.
    ///
    /// # Returns
    ///
    /// A reference to the quote's [`QuoteId`].
    ///
    /// # Examples
    ///
    /// ```rust
    /// use finstack_quant_calibration::quotes::CdsQuote;
    /// use finstack_quant_calibration::quotes::{Pillar, QuoteId};
    /// use finstack_quant_valuations_core::market::conventions::ids::{CdsConventionKey, CdsDocClause};
    /// use finstack_quant_core::currency::Currency;
    ///
    /// # fn example() -> finstack_quant_core::Result<()> {
    /// let quote = CdsQuote::CdsParSpread {
    ///     id: QuoteId::new("CDS-ABC-CORP-5Y"),
    ///     entity: "ABC Corp".to_string(),
    ///     convention: CdsConventionKey {
    ///         currency: Currency::USD,
    ///         doc_clause: CdsDocClause::Cr14,
    ///     },
    ///     pillar: Pillar::Tenor("5Y".parse()?),
    ///     spread_bp: 150.0,
    ///     recovery_rate: 0.40,
    /// };
    ///
    /// assert_eq!(quote.id().as_str(), "CDS-ABC-CORP-5Y");
    /// # Ok(())
    /// # }
    /// ```
    pub fn id(&self) -> &QuoteId {
        match self {
            CdsQuote::CdsParSpread { id, .. }
            | CdsQuote::CdsQuotedSpread { id, .. }
            | CdsQuote::CdsUpfront { id, .. } => id,
        }
    }

    /// Return a copy of a par or conventional quote with its observed spread shifted by `bump_bp`.
    ///
    /// # Arguments
    /// * `bump_bp` - Additive shift in basis points applied to `spread_bp`
    ///   (`1.0` = 1bp).
    ///
    /// # Errors
    ///
    /// Rejects invalid resulting quotes and nonzero moves lost to rounding.
    /// Returns a validation error for [`CdsQuote::CdsUpfront`]: its running
    /// coupon is contractual (25/100/500/1000bp), so it carries no quoted spread
    /// to bump. Convert upfront quotes to par-spread quotes before bumping.
    pub fn bump_spread_bp(&self, bump_bp: f64) -> finstack_quant_core::Result<Self> {
        let mut quote = self.clone();
        match &mut quote {
            Self::CdsParSpread { spread_bp, .. } | Self::CdsQuotedSpread { spread_bp, .. } => {
                let bumped = *spread_bp + bump_bp;
                if bump_bp != 0.0 && bumped == *spread_bp {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "CDS quote '{}' cannot represent a {bump_bp} bp shift at {spread_bp} bp",
                        self.id()
                    )));
                }
                *spread_bp = bumped;
            }
            Self::CdsUpfront { id, .. } => {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "CDS quote '{id}' is an upfront quote: its contractual coupon cannot be \
                     spread-bumped; convert it to a par-spread quote first"
                )));
            }
        }
        quote.validate()?;
        Ok(quote)
    }

    /// Return a copy of this quote with `recovery_rate` replaced.
    pub(crate) fn with_recovery_rate(&self, recovery_rate: f64) -> Self {
        let mut quote = self.clone();
        match &mut quote {
            Self::CdsParSpread {
                recovery_rate: current,
                ..
            }
            | Self::CdsQuotedSpread {
                recovery_rate: current,
                ..
            }
            | Self::CdsUpfront {
                recovery_rate: current,
                ..
            } => *current = recovery_rate,
        }
        quote
    }

    /// Project this quote's identity, entity, convention, and recovery rate onto a
    /// [`CdsQuote::CdsParSpread`] with the supplied `pillar` and `spread_bp`.
    pub(crate) fn to_par_spread_quote(&self, pillar: Pillar, spread_bp: f64) -> Self {
        Self::CdsParSpread {
            id: self.id().clone(),
            entity: self.entity().to_string(),
            convention: self.convention().clone(),
            pillar,
            spread_bp,
            recovery_rate: self.recovery_rate(),
        }
    }

    /// Validate spreads, recovery, upfront amount, and market-standard running coupons.
    pub fn validate(&self) -> Result<()> {
        match self {
            Self::CdsParSpread { spread_bp, .. } | Self::CdsQuotedSpread { spread_bp, .. } => {
                validate_f64_positive(*spread_bp, "spread_bp")?;
            }
            Self::CdsUpfront {
                coupon_bp,
                upfront_fraction,
                ..
            } => {
                validate_f64_positive(*coupon_bp, "coupon_bp")?;
                validate_f64_finite(*upfront_fraction, "upfront_fraction")?;
            }
        }
        let recovery = self.recovery_rate();
        finstack_quant_core::validation::require_with((0.0..1.0).contains(&recovery), || {
            format!(
                "Recovery rate must be a finite value in [0.0, 1.0) for CDS calibration, got {recovery}"
            )
        })?;
        self.validate_market_conventions()
    }

    /// Convention key carried by the quote.
    pub fn convention(&self) -> &CdsConventionKey {
        match self {
            Self::CdsParSpread { convention, .. }
            | Self::CdsQuotedSpread { convention, .. }
            | Self::CdsUpfront { convention, .. } => convention,
        }
    }

    /// Reference entity named by the quote.
    pub fn entity(&self) -> &str {
        match self {
            Self::CdsParSpread { entity, .. }
            | Self::CdsQuotedSpread { entity, .. }
            | Self::CdsUpfront { entity, .. } => entity,
        }
    }

    /// Maturity pillar of the quoted CDS.
    pub fn pillar(&self) -> &Pillar {
        match self {
            Self::CdsParSpread { pillar, .. }
            | Self::CdsQuotedSpread { pillar, .. }
            | Self::CdsUpfront { pillar, .. } => pillar,
        }
    }

    /// Recovery rate assumed by the quote, as a decimal in `[0, 1]`.
    pub fn recovery_rate(&self) -> f64 {
        match self {
            Self::CdsParSpread { recovery_rate, .. }
            | Self::CdsQuotedSpread { recovery_rate, .. }
            | Self::CdsUpfront { recovery_rate, .. } => *recovery_rate,
        }
    }

    /// Running coupon, in basis points, of the CDS built from this quote.
    ///
    /// Par-spread quotes return the par spread (the built CDS runs at par).
    /// Conventional-spread and upfront quotes return the contractual running coupon.
    pub fn coupon_bp(&self) -> f64 {
        match self {
            CdsQuote::CdsParSpread { spread_bp, .. } => *spread_bp,
            CdsQuote::CdsUpfront { coupon_bp, .. }
            | CdsQuote::CdsQuotedSpread { coupon_bp, .. } => *coupon_bp,
        }
    }

    /// Validate market-standard constraints that depend on the quote style.
    ///
    /// Fixed-coupon quotes require a standard running coupon.
    fn validate_market_conventions(&self) -> Result<()> {
        if let CdsQuote::CdsUpfront { coupon_bp, .. } | CdsQuote::CdsQuotedSpread { coupon_bp, .. } =
            self
            && !is_standard_upfront_running_coupon_bp(*coupon_bp)
        {
            return Err(Error::Validation(format!(
                "Fixed-coupon CDS quotes require a standard running coupon of 25bp, 100bp, 500bp or 1000bp; got {}bp",
                coupon_bp
            )));
        }

        Ok(())
    }
}
