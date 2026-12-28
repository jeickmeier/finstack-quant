//! Credit Default Swap (CDS) types and implementations.
//!
//! # Convention Defaults
//!
//! This module uses **ISDA North American (IsdaNa)** as the default convention
//! when no explicit convention is specified. This choice aligns with:
//!
//! - The ISDA CDS Standard Model (2014) which was developed primarily for
//!   US/Canadian CDS markets
//! - Bloomberg and Markit pricing tools which default to NA conventions
//! - The dominance of US credit markets in global CDS trading volume
//!
//! For European or Asian CDS, explicitly specify `CdsConvention::IsdaEu` or
//! `CdsConvention::IsdaAs` respectively. Use
//! [`ConventionRegistry::primary_cds_family`](finstack_quant_valuations_core::market::conventions::ConventionRegistry::primary_cds_family)
//! for automatic detection based on currency.
//!
//! Standard CDS protection pays at default in the model. The spot
//! upfront and accrued premium settle three business days after trade.
//! Currency-specific calendars come from the selected regional family.
//!
//! ## Example: Explicit Convention Selection
//!
//! ```
//! use finstack_quant_core::currency::Currency;
//! use finstack_quant_valuations_core::market::conventions::{CdsConvention, ConventionRegistry};
//!
//! let registry = ConventionRegistry::try_global().expect("CDS registry");
//!
//! // Detect from currency (recommended for cross-regional portfolios).
//! assert_eq!(
//!     registry.primary_cds_family(Currency::EUR),
//!     Some(CdsConvention::IsdaEu)
//! );
//! assert_eq!(
//!     registry.primary_cds_family(Currency::JPY),
//!     Some(CdsConvention::IsdaAs)
//! );
//!
//! // USD has an explicit North American registration.
//! assert_eq!(
//!     registry.primary_cds_family(Currency::USD),
//!     Some(CdsConvention::IsdaNa)
//! );
//! ```

use crate::constants::isda::STANDARD_RECOVERY_SENIOR;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_core::validation;
use finstack_quant_margin::types::OtcMarginSpec;
use finstack_quant_valuations_core::market::conventions::CdsValuationConvention;
use finstack_quant_valuations_core::market::conventions::ids::{CdsConventionKey, CdsDocClause};
use finstack_quant_valuations_core::market::conventions::{
    CdsConvention, CdsConventionSpec, ConventionRegistry,
};
use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;
use time::macros::date;

use crate::cds::pricing::{
    clean_quote_accrual_fraction, npv_full, par_spread, premium_cashflow_accruals,
};
use finstack_quant_valuations_core::impl_instrument_base;

use crate::{PremiumLegSpec, ProtectionLegSpec};
use finstack_quant_valuations_core::instruments::PayReceive;

/// Credit Default Swap instrument.
///
/// # Market Standards & Citations (Week 5)
///
/// ## ISDA Standards
///
/// This implementation follows the **ISDA 2014 Credit Derivatives Definitions**:
/// - **Section 1.1:** General Terms and Credit Events
/// - **Section 3.2:** Fixed Payments (Premium Leg)
/// - **Section 3.3:** Floating Payments (Protection Leg)
/// - **Section 7.1:** Settlement Terms
///
/// ## ISDA CDS Standard Model
///
/// The pricing engine implements the **ISDA CDS Standard Model (2009)**:
/// - Quarterly premium payments (20th of Mar/Jun/Sep/Dec - IMM dates)
/// - ACT/360 day count
/// - Business-day rule and payment calendar from the region's record in the
///   CDS convention registry (North America: Following on `usny`)
/// - Accrual-on-default included in premium leg
/// - Standard spot cash settles at T+3 business days and protection pays at default.
///
/// ## Integration Method
///
/// The standard clean model integrates default and accrual together over
/// civil days, splitting at intensity changes and interpolating log discount
/// factors. Explicit payment delays shift default-contingent cash flows
/// by the requested number of business days.
///
/// ## References
///
/// - ISDA 2014 Credit Derivatives Definitions `docs/REFERENCES.md#isda-2014-credit-definitions`
/// - "Modelling Single-name and Multi-name Credit Derivatives" by O'Kane (2008) `docs/REFERENCES.md#o-kane-2008`
/// - ISDA CDS Standard Model Implementation (Markit, 2009) `docs/REFERENCES.md#isda-cds-standard-model`
/// - Bloomberg CDSW / *The Bloomberg CDS Model* (DOCS 2057273)
///   `docs/REFERENCES.md#bloomberg-cds-model`
///
/// See unit tests and `examples/` for usage.
#[derive(
    Clone,
    Debug,
    finstack_quant_valuations_macros::FinancialBuilder,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(deny_unknown_fields, remote = "Self")]
pub struct CreditDefaultSwap {
    /// Whether scheduled premium and actual upfront payable on the valuation date
    /// are still due. A booked trade must explicitly elect this boundary.
    pub include_valuation_date_cashflows: bool,
    /// Unique instrument identifier
    pub id: InstrumentId,
    /// Notional amount
    pub notional: Money,
    /// Buyer/seller perspective
    pub side: PayReceive,
    /// ISDA convention
    pub convention: CdsConvention,
    /// Premium leg specification
    pub premium_leg: PremiumLegSpec,
    /// Protection leg specification
    pub protection_leg: ProtectionLegSpec,
    /// Instrument-owned pricing inputs.
    #[builder(default)]
    #[serde(
        default,
        skip_serializing_if = "finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::is_empty"
    )]
    pub instrument_pricing_overrides:
        finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides,
    /// Metric-time pricing configuration.
    #[builder(default)]
    #[serde(
        default,
        skip_serializing_if = "finstack_quant_valuations_core::instruments::pricing_overrides::MetricPricingOverrides::is_empty"
    )]
    pub metric_pricing_overrides:
        finstack_quant_valuations_core::instruments::pricing_overrides::MetricPricingOverrides,
    /// Scenario-only pricing adjustments.
    #[builder(default)]
    #[serde(
        default,
        skip_serializing_if = "finstack_quant_valuations_core::instruments::pricing_overrides::ScenarioPricingOverrides::is_empty"
    )]
    pub scenario_pricing_overrides:
        finstack_quant_valuations_core::instruments::pricing_overrides::ScenarioPricingOverrides,
    /// Valuation presentation convention.
    ///
    /// Defaults to Bloomberg CDSW clean. Set `IsdaDirty` only when
    /// reproducing academic ISDA Standard Model literature.
    #[serde(default)]
    #[builder(default)]
    pub valuation_convention: CdsValuationConvention,
    /// Upfront payment (Date, Money).
    ///
    /// The amount is defined as a payment from Protection Buyer to Protection Seller.
    /// - If positive: Buyer pays Seller.
    /// - If negative: Seller pays Buyer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<(finstack_quant_core::wire::DateWire, Money)>")]
    pub upfront: Option<(Date, Money)>,
    /// ISDA documentation clause for restructuring credit events.
    ///
    /// Controls which restructuring events trigger protection payments and
    /// the maximum deliverable obligation maturity upon restructuring:
    ///
    /// - **Cr14** (Full Restructuring): All restructuring events trigger; no maturity cap.
    /// - **Mr14** (Modified Restructuring): Restructuring triggers with 30-month maturity cap.
    /// - **Mm14** (Modified-Modified Restructuring): Restructuring triggers with 60-month cap.
    /// - **Xr14** (No Restructuring): Restructuring does not trigger protection.
    ///
    /// If `None`, the effective clause is derived from the CDS convention:
    /// - `IsdaNa` / `IsdaAs` -> `Xr14` (no restructuring, North American / Asian standard)
    /// - `IsdaEu` -> `Mm14` (modified-modified restructuring, European standard)
    ///
    /// See [`doc_clause_effective`](Self::doc_clause_effective) for resolution logic.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doc_clause: Option<CdsDocClause>,
    /// Optional protection effective date for forward-starting CDS.
    ///
    /// When `Some(date)`, protection begins on the specified date rather than
    /// the premium leg start date. This allows a CDS where premium accrues
    /// from the original start date but credit protection only kicks in later.
    ///
    /// Must satisfy: `premium.start <= protection_effective_date <= premium.end`.
    ///
    /// When `None`, protection starts on the premium leg start date (standard CDS).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub protection_effective_date: Option<Date>,
    /// Optional OTC margin specification for VM/IM.
    ///
    /// For cleared CDS (e.g., via ICE Clear Credit), use
    /// `OtcMarginSpec::cleared("ICE", Currency::USD, "USD-OIS")`. For bilateral
    /// CDS, use `OtcMarginSpec::bilateral_simm(...)`; an explicit
    /// `SimmCreditClassification` is required so CS01 is routed to the correct CQ sector
    /// bucket or the credit non-qualifying risk class.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub margin_spec: Option<OtcMarginSpec>,
    /// Additional attributes
    #[serde(default)]
    #[builder(default)]
    pub attributes: Attributes,
}

finstack_quant_valuations_core::validate_on_deserialize!(CreditDefaultSwap);

/// Trade terms of a standard-convention CDS or CDS index trade.
///
/// The convention-driven schedule terms (day count, frequency, stub,
/// business-day convention, calendar and settlement lag) are not part of this
/// bundle: [`CreditDefaultSwap::from_convention`] takes them from the regional
/// ISDA convention it is given, and
/// [`crate::cds_index::CdsIndex::from_preset`] from the preset's convention.
///
/// # Examples
///
/// ```
/// use finstack_quant_core::currency::Currency;
/// use finstack_quant_core::money::Money;
/// use finstack_quant_core::types::{CurveId, InstrumentId};
/// use finstack_quant_valuations_core::instruments::PayReceive;
/// use finstack_quant_valuations_credit::cds::CdsTradeParams;
/// use time::macros::date;
///
/// let params = CdsTradeParams {
///     id: InstrumentId::new("CDX-IG-42"),
///     notional: Money::from((10_000_000_i64, Currency::USD)),
///     side: PayReceive::Pay,
///     include_valuation_date_cashflows: false,
///     start: date!(2024 - 03 - 20),
///     end: date!(2029 - 06 - 20),
///     recovery_rate: 0.40,
///     discount_curve_id: CurveId::new("USD-OIS"),
///     credit_curve_id: CurveId::new("CDX.NA.IG.HAZARD"),
/// };
/// assert_eq!(params.recovery_rate, 0.40);
/// ```
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CdsTradeParams {
    /// Whether scheduled premium and actual upfront dated as of valuation are still due.
    pub include_valuation_date_cashflows: bool,
    /// Unique instrument identifier.
    pub id: InstrumentId,
    /// Contract notional; its currency is the premium and protection currency.
    pub notional: Money,
    /// Protection direction: `pay` buys protection (pays premium), `receive` sells it.
    pub side: PayReceive,
    /// Premium accrual start (effective) date.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub start: Date,
    /// Scheduled maturity date.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub end: Date,
    /// Assumed recovery as a decimal fraction of par in `[0, 1]` (0.40 = 40%).
    pub recovery_rate: f64,
    /// Discount curve identifier for both legs.
    pub discount_curve_id: finstack_quant_core::types::CurveId,
    /// Hazard (credit) curve identifier for the protection leg.
    pub credit_curve_id: finstack_quant_core::types::CurveId,
}

pub(crate) fn cash_is_eligible(payment_date: Date, as_of: Date, include_today: bool) -> bool {
    payment_date > as_of || (include_today && payment_date == as_of)
}

impl CreditDefaultSwap {
    /// Return the CDS par spread implied by an immutable market snapshot.
    ///
    /// The result is expressed in basis points and uses this contract's
    /// valuation convention, premium schedule, discount curve, hazard curve,
    /// and recovery assumption. Bloomberg CDSW clean full-premium presentation
    /// uses the full annuity in this measure. Use [`Self::zero_upfront_spread`]
    /// for the running coupon that reprices a no-upfront contract at zero PV.
    ///
    /// # Arguments
    ///
    /// * `market` - Market containing the discount and hazard curves named by
    ///   this CDS. Curve recovery metadata must match the contract recovery.
    /// * `as_of` - Valuation date used for settlement and accrued-premium
    ///   conventions.
    ///
    /// # Errors
    ///
    /// Returns an error when the instrument is invalid, required curves are
    /// missing, recovery assumptions conflict, or par-spread pricing fails.
    pub fn par_spread(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<f64> {
        finstack_quant_valuations_core::instruments::Instrument::validate_for_pricing(self)?;
        let discount = market.get_discounting(self.premium_leg.discount_curve_id.as_str())?;
        let hazard = market.get_hazard(self.protection_leg.credit_curve_id.as_str())?;
        par_spread(self, discount.as_ref(), hazard.as_ref(), as_of)
    }

    /// Running coupon in basis points that gives zero PV without an upfront payment.
    ///
    /// A clean valuation uses the full premium annuity less accrued premium per
    /// unit coupon. This is the equivalent running quote for hazard spread risk.
    ///
    /// # Arguments
    ///
    /// * `market` - Snapshot containing this CDS's discount and calibrated hazard curves.
    /// * `as_of` - Valuation date for cashflow eligibility and accrued premium.
    ///
    /// # Errors
    /// Returns an error for invalid CDS terms, missing curves, inconsistent recovery,
    /// or a nonpositive or numerically unusable annuity.
    pub fn zero_upfront_spread(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<f64> {
        finstack_quant_valuations_core::instruments::Instrument::validate_for_pricing(self)?;
        let discount = market.get_discounting(self.premium_leg.discount_curve_id.as_str())?;
        let hazard = market.get_hazard(self.protection_leg.credit_curve_id.as_str())?;
        super::pricing::zero_upfront_spread(self, discount.as_ref(), &hazard, as_of)
    }

    /// Accrued premium fraction for a clean quote on this CDS.
    ///
    /// # Arguments
    ///
    /// * `as_of` - Quote valuation date. The current contractual coupon period
    ///   accrues through this civil date. Standard spot trades include the
    ///   opening day. At the close before a coupon roll the expiring coupon
    ///   is earned and the step-in rebate resets to zero.
    ///
    /// # Errors
    ///
    /// Returns an error if the coupon schedule or day count cannot be resolved.
    pub fn clean_quote_accrual(&self, as_of: Date) -> finstack_quant_core::Result<f64> {
        clean_quote_accrual_fraction(self, as_of)
    }

    /// Create a canonical example CDS for testing and documentation.
    ///
    /// Returns a 5-year investment-grade CDS with standard ISDA conventions.
    pub fn example() -> finstack_quant_core::Result<Self> {
        let coupon_bp = Decimal::try_from(100.0).map_err(|e: rust_decimal::Error| {
            finstack_quant_core::Error::Validation(e.to_string())
        })?;

        Self::from_convention(
            CdsConvention::IsdaNa,
            coupon_bp,
            CdsTradeParams {
                include_valuation_date_cashflows: false,
                id: InstrumentId::new("CDS-CORP-5Y"),
                notional: Money::from((10_000_000_i64, Currency::USD)),
                side: PayReceive::Pay,
                start: date!(2024 - 03 - 20),
                end: date!(2029 - 03 - 20),
                recovery_rate: STANDARD_RECOVERY_SENIOR,
                discount_curve_id: finstack_quant_core::types::CurveId::new("USD-OIS"),
                credit_curve_id: finstack_quant_core::types::CurveId::new("CORP-HAZARD"),
            },
        )
    }

    pub(crate) fn market_conventions(
        convention: CdsConvention,
        currency: Currency,
    ) -> finstack_quant_core::Result<&'static CdsConventionSpec> {
        ConventionRegistry::try_global()?.resolve_cds(&CdsConventionKey {
            currency,
            doc_clause: convention.as_doc_clause(),
        })
    }

    /// Create a CDS on the standard terms of a regional ISDA convention.
    ///
    /// The premium leg follows the quarterly roll schedule. The registry
    /// selects the currency-specific record within the convention family,
    /// using the family default when no currency record exists. Protection
    /// pays at default. The clean spot rebate settles at T+3 business days.
    /// No contractual upfront, documentation clause, protection effective
    /// date or margin specification is set. Use [`builder()`](Self::builder)
    /// for explicit contractual terms.
    ///
    /// # Arguments
    ///
    /// * `convention` - Regional ISDA convention whose registry record supplies
    ///   the premium day count, payment frequency, stub rule, business-day
    ///   rule and calendar for the notional currency.
    /// * `coupon_bp` - Contractual running premium coupon in basis points
    ///   (`100` = 1% a year), stored exactly on the premium leg.
    /// * `params` - Trade terms: instrument id, notional (its currency is the
    ///   premium and protection currency), side (`Pay` buys protection),
    ///   premium accrual start and scheduled maturity, recovery rate as a
    ///   decimal fraction of par in `[0, 1)`, discount and hazard curve ids,
    ///   and whether cashflows dated on the valuation date are still owed.
    ///
    /// # Errors
    ///
    /// Returns an error when the convention registry cannot be loaded or
    /// holds no record for `convention`, when `params.start` is after
    /// `params.end`, or when `params.recovery_rate` is outside `[0, 1)`.
    ///
    /// # Examples
    ///
    /// ```
    /// use finstack_quant_core::currency::Currency;
    /// use finstack_quant_core::money::Money;
    /// use finstack_quant_core::types::{CurveId, InstrumentId};
    /// use finstack_quant_valuations_core::instruments::PayReceive;
    /// use finstack_quant_valuations_core::market::conventions::CdsConvention;
    /// use finstack_quant_valuations_credit::cds::{CdsTradeParams, CreditDefaultSwap};
    /// use rust_decimal::Decimal;
    /// use time::macros::date;
    ///
    /// # fn main() -> finstack_quant_core::Result<()> {
    /// let cds = CreditDefaultSwap::from_convention(
    ///     CdsConvention::IsdaNa,
    ///     Decimal::from(100),
    ///     CdsTradeParams {
    ///         include_valuation_date_cashflows: false,
    ///         id: InstrumentId::new("CDS-CORP-5Y"),
    ///         notional: Money::from((10_000_000_i64, Currency::USD)),
    ///         side: PayReceive::Pay,
    ///         start: date!(2024 - 03 - 20),
    ///         end: date!(2029 - 06 - 20),
    ///         recovery_rate: 0.40,
    ///         discount_curve_id: CurveId::new("USD-OIS"),
    ///         credit_curve_id: CurveId::new("CORP-HAZARD"),
    ///     },
    /// )?;
    /// assert_eq!(cds.convention, CdsConvention::IsdaNa);
    /// assert_eq!(cds.premium_leg.coupon_bp, Decimal::from(100));
    /// assert_eq!(cds.protection_leg.settlement_delay, 0);
    /// # Ok(())
    /// # }
    /// ```
    pub fn from_convention(
        convention: CdsConvention,
        coupon_bp: Decimal,
        params: CdsTradeParams,
    ) -> finstack_quant_core::Result<Self> {
        let CdsTradeParams {
            id,
            notional,
            side,
            include_valuation_date_cashflows,
            start,
            end,
            recovery_rate,
            discount_curve_id,
            credit_curve_id,
        } = params;
        let spec = Self::market_conventions(convention, notional.currency())?;
        let day_count = spec.day_count;
        let frequency = spec.frequency;
        let business_day_convention = spec.business_day_convention;
        let stub = spec.stub;

        let cds = Self {
            id,
            notional,
            side,
            include_valuation_date_cashflows,
            convention,
            premium_leg: PremiumLegSpec {
                date_regime: crate::CdsDateRegime::Standard,
                start,
                end,
                frequency,
                stub,
                business_day_convention,
                calendar_id: Some(spec.calendar_id.as_str().into()),
                day_count,
                coupon_bp,
                discount_curve_id,
            },
            protection_leg: ProtectionLegSpec {
                credit_curve_id,
                recovery_rate,
                settlement_delay: 0,
            },
            instrument_pricing_overrides: Default::default(),
            metric_pricing_overrides: Default::default(),
            scenario_pricing_overrides: Default::default(),
            valuation_convention: CdsValuationConvention::default(),
            upfront: None,
            doc_clause: None,
            protection_effective_date: None,
            margin_spec: None,
            attributes: Attributes::new(),
        };

        cds.validate()?;
        Ok(cds)
    }

    /// Validate all CDS parameters.
    ///
    /// Performs comprehensive validation of the CDS instrument:
    /// - Premium leg start date must be before end date
    /// - Recovery rate must be in [0, 1]
    ///
    /// Note: Zero notional and negative spreads are allowed as they represent
    /// valid edge cases (testing scenarios, unusual market conditions).
    ///
    /// # Errors
    ///
    /// Returns `Error::Validation` with a descriptive message if any validation fails.
    ///
    /// # Example
    ///
    /// ```
    /// use finstack_quant_core::currency::Currency;
    /// use finstack_quant_core::money::Money;
    /// use finstack_quant_core::types::CurveId;
    /// use finstack_quant_valuations_credit::constants::isda::STANDARD_RECOVERY_SENIOR;
    /// use finstack_quant_valuations_core::market::conventions::CdsConvention;
    /// use finstack_quant_valuations_credit::cds::CreditDefaultSwap;
    /// use finstack_quant_valuations_core::instruments::PayReceive;
    /// use finstack_quant_valuations_credit::{CdsDateRegime, PremiumLegSpec, ProtectionLegSpec};
    /// use finstack_quant_core::types::Attributes;
    /// use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
    /// use rust_decimal::Decimal;
    /// use time::macros::date;
    ///
    /// # fn main() -> finstack_quant_core::Result<()> {
    /// let cds = CreditDefaultSwap::builder()
    ///     .include_valuation_date_cashflows(false)
    ///     .id("CDS-EXAMPLE".into())
    ///     .notional(Money::from((10_000_000_i64, Currency::USD)))
    ///     .side(PayReceive::Pay)
    ///     .convention(CdsConvention::IsdaNa)
    ///     .premium_leg(PremiumLegSpec {
    ///         date_regime: CdsDateRegime::Standard,
    ///         start: date!(2024 - 03 - 20),
    ///         end: date!(2029 - 03 - 20),
    ///         frequency: CdsConvention::IsdaNa.get_spec().expect("CDS registry").frequency,
    ///         stub: CdsConvention::IsdaNa.get_spec().expect("CDS registry").stub,
    ///         business_day_convention: CdsConvention::IsdaNa.get_spec().expect("CDS registry").business_day_convention,
    ///         calendar_id: Some(CdsConvention::IsdaNa.get_spec().expect("CDS registry").calendar_id.as_str().into()),
    ///         day_count: CdsConvention::IsdaNa.get_spec().expect("CDS registry").day_count,
    ///         coupon_bp: Decimal::try_from(100.0).expect("valid bp"),
    ///         discount_curve_id: CurveId::new("USD-OIS"),
    ///     })
    ///     .protection_leg(ProtectionLegSpec {
    ///         credit_curve_id: CurveId::new("CORP-HAZARD"),
    ///         recovery_rate: STANDARD_RECOVERY_SENIOR,
    ///         settlement_delay: 0,
    ///     })
    ///     .instrument_pricing_overrides(InstrumentPricingOverrides::default())
    ///     .attributes(Attributes::new())
    ///     .build()?;
    /// cds.validate()?; // Validates all parameters
    /// # Ok(())
    /// # }
    /// ```
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        // start == end is allowed for an expired CDS.
        finstack_quant_core::validation::validate_date_range_non_strict(
            self.premium_leg.start,
            self.premium_leg.end,
            "CDS premium",
        )?;

        // Validate recovery rate (must be in [0, 1])
        validation::validate_recovery_rate(self.protection_leg.recovery_rate)?;

        // Validate protection_effective_date bounds if set
        if let Some(ped) = self.protection_effective_date {
            if ped < self.premium_leg.start {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "CDS protection_effective_date ({}) must be >= premium start date ({})",
                    ped, self.premium_leg.start
                )));
            }
            if ped > self.premium_leg.end {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "CDS protection_effective_date ({}) must be <= premium end date ({})",
                    ped, self.premium_leg.end
                )));
            }
        }

        let currency = self.notional.currency();
        if let Some((_, upfront)) = self.upfront
            && upfront.currency() != currency
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CDS upfront currency {} must match notional currency {}",
                upfront.currency(),
                currency
            )));
        }

        if let Some(margin_spec) = &self.margin_spec {
            margin_spec.validate_for_credit()?;
        }

        // Note: Zero notional is allowed for testing scenarios
        // Note: Negative spreads are allowed (theoretically possible in unusual market conditions)

        Ok(())
    }

    /// Resolve the effective documentation clause.
    ///
    /// If an explicit `doc_clause` is set on the instrument, returns it directly.
    /// Otherwise, derives the standard clause from the CDS convention:
    ///
    /// | Convention | Default Clause | Rationale |
    /// |-----------|---------------|-----------|
    /// | `IsdaNa` | `Xr14` | NA standard: no restructuring (post-Big Bang) |
    /// | `IsdaEu` | `Mm14` | European standard: modified-modified restructuring |
    /// | `IsdaAs` | `Xr14` | Asian standard: follows NA convention |
    /// | `Custom` | `Xr14` | Conservative default |
    ///
    /// For meta-clauses (`IsdaNa`, `IsdaEu`, `IsdaAs` on `CdsDocClause`), the
    /// method further resolves them to their concrete restructuring variant.
    #[must_use]
    pub fn doc_clause_effective(&self) -> CdsDocClause {
        match self.doc_clause {
            Some(clause) => clause.effective(),
            None => match self.convention {
                CdsConvention::IsdaNa | CdsConvention::IsdaAs | CdsConvention::Custom => {
                    CdsDocClause::Xr14
                }
                CdsConvention::IsdaEu => CdsDocClause::Mm14,
            },
        }
    }

    /// Returns the effective protection start date.
    ///
    /// For a forward-starting CDS, this returns the `protection_effective_date`.
    /// For a standard (spot) CDS, this returns `premium.start`.
    #[must_use]
    pub fn protection_start(&self) -> Date {
        self.protection_effective_date
            .unwrap_or(self.premium_leg.start)
    }

    pub(crate) fn uses_clean_price(&self) -> bool {
        self.valuation_convention.uses_clean_price()
    }

    pub(crate) fn uses_full_premium_par_spread_denominator(&self) -> bool {
        self.valuation_convention.par_spread_uses_full_premium()
    }

    pub(crate) fn uses_adjusted_premium_accrual_dates(&self) -> bool {
        self.valuation_convention
            .uses_adjusted_premium_accrual_dates()
    }

    fn npv_raw_internal(
        &self,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<f64> {
        // Unchecked kernel: every caller enters through the validated pricing
        // lifecycle (`Instrument::value*` or the pricer registry).
        let disc = market.get_discounting(&self.premium_leg.discount_curve_id)?;
        let surv = market.get_hazard(&self.protection_leg.credit_curve_id)?;
        npv_full(self, disc.as_ref(), surv.as_ref(), as_of)
    }

    // (no public/raw-NPV helper; use `Instrument::value_raw()` instead)
}

impl finstack_quant_valuations_core::instruments::Instrument for CreditDefaultSwap {
    fn includes_valuation_date_cashflows(&self) -> bool {
        self.include_valuation_date_cashflows
    }
    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::Cds,
        crate::CREDIT
    );

    fn validate_invariants(&self) -> finstack_quant_core::Result<()> {
        CreditDefaultSwap::validate(self)
    }

    fn default_model(&self) -> finstack_quant_valuations_core::pricer::ModelKey {
        finstack_quant_valuations_core::pricer::ModelKey::HazardRate
    }

    fn single_name_cds_binding(
        &self,
    ) -> Option<finstack_quant_valuations_core::instruments::SingleNameCdsBinding<'_>> {
        Some(
            finstack_quant_valuations_core::instruments::SingleNameCdsBinding {
                credit_curve_id: &self.protection_leg.credit_curve_id,
                protection_currency: self.notional.currency(),
                maturity: self.premium_leg.end,
            },
        )
    }

    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_valuations_core::instruments::MarketDependencies>
    {
        let mut deps = finstack_quant_valuations_core::instruments::MarketDependencies::new();
        deps.add_discount_curve(self.premium_leg.discount_curve_id.clone());
        deps.add_credit_curve(self.protection_leg.credit_curve_id.clone());
        Ok(deps)
    }
    fn as_marginable(&self) -> Option<&dyn finstack_quant_margin::Marginable> {
        Some(self)
    }
    fn base_value(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<finstack_quant_core::money::Money> {
        let npv_amount = self.npv_raw_internal(market, as_of)?;
        finstack_quant_core::money::Money::from_model_value(npv_amount, self.notional.currency())
    }

    fn base_value_raw(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<f64> {
        self.npv_raw_internal(market, as_of)
    }

    fn base_value_raw_with_currency(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<(f64, finstack_quant_core::currency::Currency)> {
        Ok((
            self.npv_raw_internal(market, as_of)?,
            self.notional.currency(),
        ))
    }

    fn valuation_details(
        &self,
        _market: &finstack_quant_core::market_data::context::MarketContext,
        _as_of: finstack_quant_core::dates::Date,
    ) -> Option<finstack_quant_valuations_core::results::ValuationDetails> {
        crate::family::credit_derivative_details(
            finstack_quant_valuations_core::pricer::ModelKey::HazardRate,
            Some("isda_standard_model"),
        )
    }

    fn expiry(&self) -> Option<finstack_quant_core::dates::Date> {
        Some(self.premium_leg.end)
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}

impl finstack_quant_cashflows::CashflowScheduleSource for CreditDefaultSwap {
    fn notional(&self) -> finstack_quant_core::Result<Option<finstack_quant_core::money::Money>> {
        Ok(Some(self.notional))
    }

    fn raw_cashflow_schedule(
        &self,
        _curves: &MarketContext,
        _as_of: Date,
    ) -> finstack_quant_core::Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        use finstack_quant_cashflows::builder::{CashFlowMeta, CashflowRepresentation};
        use finstack_quant_core::cashflow::{CFKind, CashFlowParams};

        let spread = self.premium_leg.coupon_bp.to_f64().ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "premium.coupon_bp cannot be represented as f64".to_string(),
            )
        })? / 10_000.0;
        // Holder view: the protection buyer (Pay) pays the premium and the
        // protection seller (Receive) receives it.
        let signed = |amount: Money| {
            if self.side.sign() < 0.0 {
                amount.checked_neg()
            } else {
                amount
            }
        };
        let mut flows = premium_cashflow_accruals(self)?
            .into_iter()
            .map(|(end, accrual)| {
                let premium = Money::from_model_value(
                    self.notional.amount() * spread * accrual,
                    self.notional.currency(),
                )?;
                CashFlowParams::new(
                    end,
                    None,
                    signed(premium),
                    CFKind::Fixed,
                    accrual,
                    Some(spread),
                )
                .build()
            })
            .collect::<finstack_quant_core::Result<Vec<_>>>()?;
        if let Some((date, amount)) = self.upfront {
            flows.push(
                CashFlowParams::new(date, None, signed(amount), CFKind::Fee, 0.0, None).build()?,
            );
        }

        finstack_quant_cashflows::schedule_from_classified_flows(
            flows,
            self.premium_leg.day_count,
            finstack_quant_cashflows::ScheduleBuildOpts {
                notional_hint: Some(self.notional),
                meta: CashFlowMeta {
                    representation: CashflowRepresentation::Projected,
                    ..Default::default()
                },
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::types::CurveId;
    use rust_decimal::prelude::ToPrimitive;
    use time::macros::date;

    #[test]
    fn from_convention_applies_the_registry_record() {
        let cds = CreditDefaultSwap::from_convention(
            CdsConvention::IsdaNa,
            Decimal::try_from(100.0).expect("valid spread_bp"),
            crate::cds::CdsTradeParams {
                id: InstrumentId::new("CDS-CORP-5Y"),
                notional: Money::from((10_000_000_i64, Currency::USD)),
                side: PayReceive::Pay,
                include_valuation_date_cashflows: false,
                start: date!(2025 - 03 - 20),
                end: date!(2030 - 03 - 20),
                recovery_rate: 0.40,
                discount_curve_id: finstack_quant_core::types::CurveId::new("USD-OIS"),
                credit_curve_id: finstack_quant_core::types::CurveId::new("CORP-HAZARD"),
            },
        )
        .expect("ISDA CDS constructor should succeed");

        assert_eq!(cds.id, InstrumentId::new("CDS-CORP-5Y"));
        assert_eq!(cds.notional, Money::from((10_000_000_i64, Currency::USD)));
        assert_eq!(cds.side, PayReceive::Pay);
        assert_eq!(cds.convention, CdsConvention::IsdaNa);
        assert_eq!(cds.premium_leg.start, date!(2025 - 03 - 20));
        assert_eq!(cds.premium_leg.end, date!(2030 - 03 - 20));
        assert_eq!(
            cds.premium_leg.day_count,
            CdsConvention::IsdaNa
                .get_spec()
                .expect("CDS registry")
                .day_count
        );
        assert_eq!(
            cds.premium_leg.frequency,
            CdsConvention::IsdaNa
                .get_spec()
                .expect("CDS registry")
                .frequency
        );
        assert_eq!(
            cds.premium_leg.business_day_convention,
            CdsConvention::IsdaNa
                .get_spec()
                .expect("CDS registry")
                .business_day_convention
        );
        assert_eq!(
            cds.premium_leg.calendar_id.as_deref(),
            Some(
                CdsConvention::IsdaNa
                    .get_spec()
                    .expect("CDS registry")
                    .calendar_id
                    .as_str()
            )
        );
        assert_eq!(cds.premium_leg.coupon_bp.to_f64(), Some(100.0));
        assert_eq!(cds.premium_leg.discount_curve_id, CurveId::new("USD-OIS"));
        assert_eq!(
            cds.protection_leg.credit_curve_id,
            CurveId::new("CORP-HAZARD")
        );
        assert_eq!(cds.protection_leg.recovery_rate, 0.40);
        assert_eq!(cds.protection_leg.settlement_delay, 0);
    }

    #[test]
    fn builder_rejects_invalid_cds_recovery_rate() {
        let cds = CreditDefaultSwap::example().expect("example");
        let mut protection = cds.protection_leg;
        protection.recovery_rate = 1.1;

        let error = CreditDefaultSwap::builder()
            .include_valuation_date_cashflows(false)
            .id(cds.id)
            .notional(cds.notional)
            .side(cds.side)
            .convention(cds.convention)
            .premium_leg(cds.premium_leg)
            .protection_leg(protection)
            .attributes(cds.attributes)
            .build()
            .expect_err("recovery above one must fail at the builder boundary");

        assert!(error.to_string().to_lowercase().contains("recovery"));
    }

    #[test]
    fn simm_margin_spec_without_credit_classification_is_rejected() {
        let mut cds = CreditDefaultSwap::example().expect("example");
        cds.margin_spec = Some(
            finstack_quant_margin::types::OtcMarginSpec::usd_bilateral("USD-OIS")
                .expect("margin spec"),
        );

        let error = cds.validate().expect_err("classification is mandatory");
        assert!(error.to_string().contains("simm_credit_classification"));
    }

    #[test]
    fn classified_simm_margin_spec_is_valid() {
        let mut cds = CreditDefaultSwap::example().expect("example");
        cds.margin_spec = Some(
            finstack_quant_margin::types::OtcMarginSpec::usd_bilateral("USD-OIS")
                .expect("margin spec")
                .with_simm_credit_classification(
                    finstack_quant_margin::types::SimmCreditClassification::Qualifying {
                        sector: finstack_quant_margin::types::SimmCreditSector::Financial,
                    },
                ),
        );

        cds.validate().expect("classified CDS");
    }

    #[test]
    fn validate_rejects_an_accrual_start_after_maturity() {
        let mut cds = CreditDefaultSwap::example().expect("example");
        cds.premium_leg.start = date!(2031 - 01 - 02);
        cds.premium_leg.end = date!(2030 - 12 - 20);

        let error = cds.validate().expect_err("start after maturity");
        assert!(error.to_string().contains("must not be after end date"));
    }

    /// A clean USD trade one day before a literal maturity settles its
    /// upfront at T+3, after maturity; the resolved contract still validates.
    #[test]
    fn resolved_short_dated_contract_with_upfront_after_maturity_validates() {
        let mut cds = CreditDefaultSwap::example().expect("example");
        let spec = CreditDefaultSwap::market_conventions(cds.convention, cds.notional.currency())
            .expect("conventions");
        let dates = crate::CdsDateRegime::Standard
            .resolve(&crate::cds::CdsDateTerms {
                trade_date: date!(2026 - 03 - 19),
                maturity: crate::cds::CdsMaturity::Date(date!(2026 - 03 - 20)),
                accrual_start: None,
                calendar_id: &spec.calendar_id,
                business_day_convention: spec.business_day_convention,
                settlement_days: spec.settlement_days,
                valuation_convention:
                    finstack_quant_valuations_core::market::conventions::CdsValuationConvention::BloombergCdswClean,
            })
            .expect("resolved dates");
        assert_eq!(dates.upfront_settlement, date!(2026 - 03 - 24));
        assert_eq!(dates.maturity, date!(2026 - 03 - 20));

        cds.premium_leg.start = dates.accrual_start;
        cds.premium_leg.end = dates.maturity;
        cds.upfront = Some((
            dates.upfront_settlement,
            Money::new(10_000.0, cds.notional.currency()).expect("upfront amount"),
        ));

        cds.validate().expect("resolved contract validates");
    }
}
