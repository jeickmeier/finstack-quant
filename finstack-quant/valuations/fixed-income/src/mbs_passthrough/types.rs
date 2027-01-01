//! Agency MBS passthrough types and implementations.
//!
//! Defines [`AgencyMbsPassthrough`] and its explicit distribution rule
//! ([`MbsPaymentRule`]), factor-vintage provenance ([`FactorVintage`]),
//! separate pending P&I ledger ([`PendingDistribution`]), optional literal
//! terminal principal override ([`TerminalPrincipalRule`]), and explicit
//! refinancing-rate response policy ([`PrepaymentResponseSpec`]).

use finstack_quant_cashflows::builder::PrepaymentModelSpec;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DateExt, DayCount, HolidayCalendar, adjust, calendar_by_id_strict,
};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{Attributes, CurveId, InstrumentId, PoolId};
use finstack_quant_core::{Error, Result};
use finstack_quant_valuations_core::impl_instrument_base;
use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
use time::Month;

/// Agency program enumeration.
///
/// Identifies the government-sponsored enterprise (GSE) or government agency
/// that guarantees the mortgage-backed security.
///
/// # GNMA Programs
///
/// Ginnie Mae has two distinct programs with different payment day conventions:
/// - **GNMA I**: Single-issuer pools paying on the 15th of M+1.
/// - **GNMA II**: Multi-issuer pools paying on the 20th of M+1.
///
/// Their persisted wire values are `fnma`, `fhlmc`, `gnma_i`, and `gnma_ii`.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum AgencyProgram {
    /// Fannie Mae (Federal National Mortgage Association)
    Fnma,
    /// Freddie Mac (Federal Home Loan Mortgage Corporation)
    Fhlmc,
    /// Ginnie Mae I - single-issuer pools paying on the 15th of M+1.
    GnmaI,
    /// Ginnie Mae II - multi-issuer pools paying on the 20th of M+1.
    #[serde(rename = "gnma_ii")]
    GnmaII,
}

impl AgencyProgram {
    /// Standard day of the following month on which the agency pays P&I for
    /// regular book-entry fixed-rate single-family securities (UMBS for
    /// FNMA/FHLMC; legacy Freddie Mac Gold PCs use the 15th via
    /// [`MbsPaymentRule::fhlmc_gold`]).
    pub(crate) fn standard_payment_day(&self) -> u8 {
        match self {
            AgencyProgram::Fnma | AgencyProgram::Fhlmc => 25,
            AgencyProgram::GnmaI => 15,
            AgencyProgram::GnmaII => 20,
        }
    }

    /// Returns the canonical string representation.
    pub fn as_str(&self) -> &'static str {
        match self {
            AgencyProgram::Fnma => "fnma",
            AgencyProgram::Fhlmc => "fhlmc",
            AgencyProgram::GnmaII => "gnma_ii",
            AgencyProgram::GnmaI => "gnma_i",
        }
    }

    /// Returns `true` if this is a Ginnie Mae program (any variant).
    pub fn is_gnma(&self) -> bool {
        matches!(self, AgencyProgram::GnmaI | AgencyProgram::GnmaII)
    }
}

impl std::fmt::Display for AgencyProgram {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

/// Day-of-month rule for an agency MBS distribution date.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum PaymentDayRule {
    /// Exact calendar day of the distribution month (`1..=31`). An impossible
    /// calendar day in a target month (for example February 30) returns a
    /// validation error rather than clamping.
    ExactDay(u8),
    /// Last calendar day of the distribution month.
    MonthEnd,
}

/// Explicit monthly distribution date and calendar rule for an agency MBS.
///
/// Replaces the retired `stated_delay_days` heuristic and hardcoded `usny`
/// calendar per Rec 13 §2. Every payment rule explicitly binds a positive
/// month offset from the original accrual month, an unclamped day-of-month
/// rule, a business-day adjustment convention, and a qualified holiday
/// calendar identifier.
#[derive(
    Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct MbsPaymentRule {
    /// Positive number of calendar months after the accrual month in which
    /// distribution occurs (for example `1` for regular M+1 agency remittance).
    pub month_offset: u32,
    /// Unadjusted day-of-month rule within the distribution month.
    pub payment_day: PaymentDayRule,
    /// Business-day adjustment convention applied to the unadjusted due date.
    pub business_day_convention: BusinessDayConvention,
    /// Qualified holiday calendar identifier (for example `"usny"` for
    /// Federal Reserve New York business days). Never silently defaulted.
    pub calendar_id: String,
}

impl MbsPaymentRule {
    /// Construct and validate an explicit monthly distribution rule.
    ///
    /// # Arguments
    ///
    /// * `month_offset` - Positive integer count of calendar months after the
    ///   accrual month in which payment occurs (`>= 1`).
    /// * `payment_day` - Unclamped day-of-month rule (`ExactDay(1..=31)` or
    ///   `MonthEnd`).
    /// * `business_day_convention` - Business-day adjustment rule applied to
    ///   the unadjusted due date.
    /// * `calendar_id` - Qualified holiday calendar identifier resolved
    ///   strictly against the core calendar registry.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if `month_offset == 0`, an exact day is
    /// outside `1..=31`, or `calendar_id` is empty or unknown.
    pub fn new(
        month_offset: u32,
        payment_day: PaymentDayRule,
        business_day_convention: BusinessDayConvention,
        calendar_id: impl Into<String>,
    ) -> Result<Self> {
        let rule = Self {
            month_offset,
            payment_day,
            business_day_convention,
            calendar_id: calendar_id.into(),
        };
        rule.validate()?;
        Ok(rule)
    }

    /// Construct the standard regular book-entry M+1 Following rule for an
    /// agency program using an explicitly supplied holiday calendar.
    ///
    /// Uses the 25th for FNMA and FHLMC UMBS, 15th for GNMA I, and 20th for
    /// GNMA II. For legacy Freddie Mac Gold PCs (15th of M+1), use
    /// [`Self::fhlmc_gold`].
    ///
    /// # Arguments
    ///
    /// * `agency` - Agency program determining the standard M+1 payment day.
    /// * `calendar_id` - Qualified holiday calendar identifier (for example
    ///   `"usny"`).
    pub fn for_agency(agency: AgencyProgram, calendar_id: impl Into<String>) -> Result<Self> {
        Self::new(
            1,
            PaymentDayRule::ExactDay(agency.standard_payment_day()),
            BusinessDayConvention::Following,
            calendar_id,
        )
    }

    /// Construct the M+1 15th-day Following rule for legacy Freddie Mac fixed
    /// Gold PCs with an explicitly supplied holiday calendar.
    ///
    /// # Arguments
    ///
    /// * `calendar_id` - Qualified holiday calendar identifier (for example
    ///   `"usny"`).
    pub fn fhlmc_gold(calendar_id: impl Into<String>) -> Result<Self> {
        Self::new(
            1,
            PaymentDayRule::ExactDay(15),
            BusinessDayConvention::Following,
            calendar_id,
        )
    }

    /// Validate that the month offset, day rule, and calendar identifier are
    /// well-formed and resolvable.
    pub fn validate(&self) -> Result<()> {
        if self.month_offset == 0 {
            return Err(Error::Validation(
                "MBS payment_rule.month_offset must be at least 1".into(),
            ));
        }
        if let PaymentDayRule::ExactDay(day) = self.payment_day
            && !(1..=31).contains(&day)
        {
            return Err(Error::Validation(format!(
                "MBS payment_rule.payment_day exact day must be in 1..=31, got {day}"
            )));
        }
        if self.calendar_id.trim().is_empty() {
            return Err(Error::Validation(
                "MBS payment_rule.calendar_id cannot be empty".into(),
            ));
        }
        let _ = calendar_by_id_strict(&self.calendar_id)?;
        Ok(())
    }

    /// Resolve the unadjusted distribution due date for an accrual month
    /// without clamping impossible calendar days.
    ///
    /// # Arguments
    ///
    /// * `period_start` - Date inside the original accrual month.
    pub fn unadjusted_payment_date(&self, period_start: Date) -> Result<Date> {
        if self.month_offset == 0 {
            return Err(Error::Validation(
                "MBS payment_rule.month_offset must be at least 1".into(),
            ));
        }
        let offset = i32::try_from(self.month_offset).map_err(|_| {
            Error::Validation("MBS payment_rule.month_offset exceeds calendar range".into())
        })?;
        let base_index = period_start
            .year()
            .checked_mul(12)
            .and_then(|y| y.checked_add(i32::from(u8::from(period_start.month())) - 1))
            .and_then(|m| m.checked_add(offset))
            .ok_or_else(|| Error::Validation("MBS payment date year/month overflow".into()))?;
        let pay_year = base_index.div_euclid(12);
        let pay_month = Month::try_from((base_index.rem_euclid(12) + 1) as u8)
            .map_err(|e| Error::Validation(e.to_string()))?;
        let day = match self.payment_day {
            PaymentDayRule::ExactDay(d) => d,
            PaymentDayRule::MonthEnd => pay_month.length(pay_year),
        };
        Date::from_calendar_date(pay_year, pay_month, day).map_err(|e| {
            Error::Validation(format!(
                "impossible MBS payment date {pay_year}-{:02}-{day:02} for rule {:?}: {e}",
                pay_month as u8, self.payment_day
            ))
        })
    }

    /// Compute the adjusted distribution cash date for an accrual period using
    /// a pre-resolved holiday calendar.
    ///
    /// # Arguments
    ///
    /// * `period_start` - Date inside the original accrual month.
    /// * `calendar` - Holiday calendar matching `self.calendar_id`.
    pub fn payment_date_on(
        &self,
        period_start: Date,
        calendar: &dyn HolidayCalendar,
    ) -> Result<Date> {
        let unadjusted = self.unadjusted_payment_date(period_start)?;
        let adjusted = adjust(unadjusted, self.business_day_convention, calendar)?;
        let accrual_end = period_start.end_of_month();
        if adjusted <= accrual_end {
            return Err(Error::Validation(format!(
                "MBS adjusted payment date {adjusted} must follow accrual month end {accrual_end}"
            )));
        }
        Ok(adjusted)
    }

    /// Compute the adjusted distribution cash date by resolving
    /// `self.calendar_id` strictly.
    ///
    /// # Arguments
    ///
    /// * `period_start` - Date inside the original accrual month.
    pub fn payment_date(&self, period_start: Date) -> Result<Date> {
        let calendar = calendar_by_id_strict(&self.calendar_id)?;
        self.payment_date_on(period_start, calendar)
    }

    /// Close of the last calendar day of the month immediately preceding the
    /// distribution month (the covered ordinary month-end record-date rule
    /// per Rec 13 §2).
    ///
    /// # Arguments
    ///
    /// * `period_start` - Date inside the original accrual month.
    pub fn record_date(&self, period_start: Date) -> Result<Date> {
        let unadjusted = self.unadjusted_payment_date(period_start)?;
        let first_of_pay_month = unadjusted
            .replace_day(1)
            .map_err(|e| Error::Validation(e.to_string()))?;
        first_of_pay_month
            .previous_day()
            .ok_or_else(|| Error::Validation("MBS record date underflow".into()))
    }
}

/// Explicit factor-vintage and publication provenance for an agency MBS
/// opening balance snapshot (Rec 13 §6).
///
/// For post-distribution factor profiles, `F(m)` represents the continuing
/// balance after principal payable in distribution month `m` (accrual month
/// `m - 1`), so the continuing projection begins with accrual month
/// `(effective_year, effective_month)`.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FactorVintage {
    /// Effective factor/distribution year.
    pub effective_year: i32,
    /// Effective factor/distribution month (`1..=12`).
    pub effective_month: u8,
    /// Optional published factor in `[0, 1]`. When supplied, validated against
    /// `current_face / original_face`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub published_factor: Option<f64>,
    /// Information cut or publication date of this factor vintage.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub publication_date: Option<Date>,
    /// Optional publication source identifier (for example `"fnma_monthly_factor"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// Optional publication or correction version label (for example `"v1"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
}

impl FactorVintage {
    /// First day of the factor's effective continuing-accrual month.
    pub fn effective_month_start(&self) -> Result<Date> {
        let month = Month::try_from(self.effective_month).map_err(|_| {
            Error::Validation(format!(
                "MBS factor_vintage.effective_month must be in 1..=12, got {}",
                self.effective_month
            ))
        })?;
        Date::from_calendar_date(self.effective_year, month, 1)
            .map_err(|e| Error::Validation(format!("invalid factor_vintage effective month: {e}")))
    }

    /// Validate effective month and optional published-factor reconciliation
    /// against `original_face` and `current_face`.
    ///
    /// # Arguments
    ///
    /// * `original_face` - Positive original face amount of the position.
    /// * `current_face` - Non-negative continuing face amount in the same currency.
    pub fn validate(&self, original_face: Money, current_face: Money) -> Result<()> {
        let _ = self.effective_month_start()?;
        if let Some(factor) = self.published_factor {
            if !factor.is_finite() || !(0.0..=1.0).contains(&factor) {
                return Err(Error::Validation(format!(
                    "MBS factor_vintage.published_factor must be finite in [0, 1], got {factor}"
                )));
            }
            let expected_face = original_face.amount() * factor;
            let actual_face = current_face.amount();
            let tol = 1e-6 * original_face.amount().max(1.0);
            if (expected_face - actual_face).abs() > tol {
                return Err(Error::Validation(format!(
                    "MBS factor_vintage.published_factor ({factor}) implies face {expected_face}, \
                     disagreeing with current_face {actual_face} beyond {tol}"
                )));
            }
        }
        Ok(())
    }
}

/// Ownership and settlement status of a determined pending P&I distribution.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum PendingDistributionStatus {
    /// Determined unpaid P&I receivable owned by the current holder.
    PendingHolderReceivable,
    /// Prior-month distribution retained by the seller under record-date
    /// transfer rules; excluded from buyer valuation.
    SellerRetained,
    /// Already settled cash; excluded from forward valuation.
    Settled,
}

/// Determined prior-month P&I distribution carried separately from the
/// continuing balance projection (Rec 13 §6).
///
/// Actual pending distributions are never reconstructed from continuing
/// `current_face`, modeled WAM, or today's PSA. When `reflected_in_current_face`
/// is `true`, the pending principal is already reflected in opening
/// `current_face` and does not reduce the continuing principal track a second
/// time.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PendingDistribution {
    /// First calendar day of the accrual month that generated this P&I.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub accrual_start: Date,
    /// Last calendar day of the accrual month that generated this P&I.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub accrual_end: Date,
    /// Record date establishing entitlement to this distribution.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub record_date: Date,
    /// Original scheduled payment date under the security's payment rule.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub scheduled_payment_date: Date,
    /// Authorized actual remittance cash date (must not be inferred from a
    /// past scheduled date).
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub cash_date: Date,
    /// Determined investor interest receipt for this distribution (`>= 0`).
    pub interest: Money,
    /// Determined total principal receipt for this distribution (`>= 0`).
    /// Published as total principal repayment without fabricating a
    /// scheduled/voluntary split.
    pub principal: Money,
    /// Whether `principal` has already been deducted from opening
    /// `current_face`.
    pub reflected_in_current_face: bool,
    /// Ownership and payment state of this distribution.
    pub status: PendingDistributionStatus,
}

impl PendingDistribution {
    /// Derive a determined pending distribution from adjacent post-distribution
    /// factors `prior_factor` (`F(m-1)`) and `current_factor` (`F(m)`) per
    /// Rec 13 §6.
    ///
    /// Computes `principal = original_face * (prior_factor - current_factor)`
    /// and `interest = original_face * prior_factor * coupon / 12`, tagging
    /// `reflected_in_current_face = true`.
    ///
    /// # Arguments
    ///
    /// * `mbs` - Pool providing `original_face`, net `coupon`, and
    ///   `payment_rule`.
    /// * `prior_factor` - Prior-month post-distribution factor `F(m-1)` in `[0, 1]`.
    /// * `current_factor` - Current-month post-distribution factor `F(m)` in `[0, prior_factor]`.
    /// * `accrual_start` - First calendar day of the accrual month `m-1`.
    /// * `status` - Ownership/settlement status of the derived claim.
    pub fn from_adjacent_factors(
        mbs: &AgencyMbsPassthrough,
        prior_factor: f64,
        current_factor: f64,
        accrual_start: Date,
        status: PendingDistributionStatus,
    ) -> Result<Self> {
        if !prior_factor.is_finite()
            || !current_factor.is_finite()
            || !(0.0..=1.0).contains(&prior_factor)
            || !(0.0..=1.0).contains(&current_factor)
            || current_factor > prior_factor
        {
            return Err(Error::Validation(format!(
                "adjacent factors must satisfy 0 <= current_factor ({current_factor}) <= prior_factor ({prior_factor}) <= 1"
            )));
        }
        let month_start = accrual_start
            .replace_day(1)
            .map_err(|e| Error::Validation(e.to_string()))?;
        let accrual_end = month_start.end_of_month();
        let record_date = mbs.payment_rule.record_date(month_start)?;
        let scheduled_payment_date = mbs.payment_rule.payment_date(month_start)?;
        let ccy = mbs.original_face.currency();
        let orig = mbs.original_face.amount();
        let principal = Money::from_model_value(orig * (prior_factor - current_factor), ccy)?;
        let interest = Money::from_model_value(orig * prior_factor * mbs.coupon / 12.0, ccy)?;
        let dist = Self {
            accrual_start: month_start,
            accrual_end,
            record_date,
            scheduled_payment_date,
            cash_date: scheduled_payment_date,
            interest,
            principal,
            reflected_in_current_face: true,
            status,
        };
        dist.validate(ccy)?;
        Ok(dist)
    }

    /// Validate currency consistency, non-negativity, and date ordering.
    ///
    /// # Arguments
    ///
    /// * `currency` - Expected pool currency.
    pub fn validate(&self, currency: Currency) -> Result<()> {
        if self.interest.currency() != currency || self.principal.currency() != currency {
            return Err(Error::Validation(format!(
                "MBS pending distribution currency must match pool currency {currency}"
            )));
        }
        if !self.interest.amount().is_finite() || self.interest.amount() < 0.0 {
            return Err(Error::Validation(format!(
                "MBS pending distribution interest must be finite and non-negative, got {}",
                self.interest.amount()
            )));
        }
        if !self.principal.amount().is_finite() || self.principal.amount() < 0.0 {
            return Err(Error::Validation(format!(
                "MBS pending distribution principal must be finite and non-negative, got {}",
                self.principal.amount()
            )));
        }
        if self.accrual_end < self.accrual_start {
            return Err(Error::Validation(
                "MBS pending distribution accrual_end cannot precede accrual_start".into(),
            ));
        }
        if self.scheduled_payment_date <= self.accrual_end {
            return Err(Error::Validation(
                "MBS pending distribution scheduled_payment_date must follow accrual_end".into(),
            ));
        }
        if self.cash_date <= self.accrual_end {
            return Err(Error::Validation(
                "MBS pending distribution cash_date must follow accrual_end".into(),
            ));
        }
        Ok(())
    }
}

/// Authorized literal terminal principal discharge rule when legal final
/// maturity precedes the modeled WAM depletion (Rec 13 §1).
///
/// Without this explicit rule, an MBS whose ordinary no-prepayment installments
/// extend past `maturity` fails validation rather than silently truncating
/// projection or forcing `remaining_months = 1`.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct TerminalPrincipalRule {
    /// Final accrual month end on which all remaining modeled residual
    /// principal is contractually discharged (must be `<= maturity`).
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub final_accrual_month_end: Date,
    /// Authorized cash remittance date for the terminal discharge (must follow
    /// `final_accrual_month_end`).
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub payment_date: Date,
}

impl TerminalPrincipalRule {
    /// Validate ordering relative to legal final maturity.
    ///
    /// # Arguments
    ///
    /// * `maturity` - Legal final maturity date of the MBS security.
    pub fn validate(&self, maturity: Date) -> Result<()> {
        if self.final_accrual_month_end > maturity {
            return Err(Error::Validation(format!(
                "MBS terminal_principal_rule.final_accrual_month_end ({}) cannot exceed maturity ({maturity})",
                self.final_accrual_month_end
            )));
        }
        if self.payment_date <= self.final_accrual_month_end {
            return Err(Error::Validation(format!(
                "MBS terminal_principal_rule.payment_date ({}) must follow final_accrual_month_end ({})",
                self.payment_date, self.final_accrual_month_end
            )));
        }
        Ok(())
    }
}

/// Explicit refinancing-rate prepayment response policy for MBS effective rate
/// risk and Monte Carlo OAS (Rec 14 §§2–3).
///
/// Replaces the retired implicit doubling rule and WAM-endpoint / short-rate
/// refinancing proxies.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(tag = "mode", rename_all = "snake_case", deny_unknown_fields)]
pub enum PrepaymentResponseSpec {
    /// Hold projected monthly mortality fixed across rate shocks and
    /// simulated Hull-White paths; requires no refinance curve lookup.
    Frozen,
    /// Survival-exponent refinancing response:
    /// `H = -log1p(-m)`, `H_shocked = H * exp(-sensitivity * (q_live(d) - q_ref(d)))`,
    /// `m_shocked = -expm1(-H_shocked)`, where `q(d) = -log P_R(d, T) / ACT365F(d, T)`
    /// for fixed calendar tenor `T = d + proxy_tenor_months`.
    Responsive {
        /// Finite non-negative sensitivity `β` per unit of annual decimal
        /// refinancing rate (for example `ln(2) / 0.01` for doubling per 100 bp
        /// decline).
        sensitivity: f64,
        /// Positive calendar tenor in whole months for the forward refinance
        /// proxy `q(d)` (for example `120` for a 10-year constant-tenor proxy).
        proxy_tenor_months: u32,
        /// Optional distinct refinance discount curve identifier. When `None`,
        /// explicitly shares the pool's `discount_curve_id`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        refinance_curve_id: Option<CurveId>,
    },
}

impl PrepaymentResponseSpec {
    /// Construct a frozen-prepayment policy (no refinancing rate response).
    #[must_use]
    pub fn frozen() -> Self {
        Self::Frozen
    }

    /// Construct and validate a responsive survival-exponent refinancing policy.
    ///
    /// # Arguments
    ///
    /// * `sensitivity` - Finite non-negative sensitivity `β` per unit annual
    ///   decimal refinancing rate.
    /// * `proxy_tenor_months` - Positive whole-month calendar tenor for the
    ///   dated forward refinance proxy `q(d)`.
    /// * `refinance_curve_id` - Optional distinct refinance curve; `None`
    ///   explicitly shares the pool's `discount_curve_id`.
    pub fn responsive(
        sensitivity: f64,
        proxy_tenor_months: u32,
        refinance_curve_id: Option<CurveId>,
    ) -> Result<Self> {
        let spec = Self::Responsive {
            sensitivity,
            proxy_tenor_months,
            refinance_curve_id,
        };
        spec.validate()?;
        Ok(spec)
    }

    /// Validate sensitivity, proxy tenor, and optional curve identifier.
    pub fn validate(&self) -> Result<()> {
        match self {
            Self::Frozen => Ok(()),
            Self::Responsive {
                sensitivity,
                proxy_tenor_months,
                refinance_curve_id,
            } => {
                if !sensitivity.is_finite() || *sensitivity < 0.0 {
                    return Err(Error::Validation(format!(
                        "MBS prepayment_response.sensitivity must be finite and non-negative, got {sensitivity}"
                    )));
                }
                if *proxy_tenor_months == 0 {
                    return Err(Error::Validation(
                        "MBS prepayment_response.proxy_tenor_months must be positive".into(),
                    ));
                }
                if let Some(curve_id) = refinance_curve_id
                    && curve_id.as_str().trim().is_empty()
                {
                    return Err(Error::Validation(
                        "MBS prepayment_response.refinance_curve_id cannot be empty".into(),
                    ));
                }
                Ok(())
            }
        }
    }
}

impl finstack_quant_cashflows::CashflowScheduleSource for AgencyMbsPassthrough {
    fn notional(&self) -> finstack_quant_core::Result<Option<Money>> {
        Ok(Some(self.current_face))
    }

    fn raw_cashflow_schedule(
        &self,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
    ) -> Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        let _ = curves;
        crate::mbs_passthrough::pricer::build_projected_schedule(self, as_of, None)
    }
}

/// Pool type classification.
///
/// Labels a pool as generic (TBA-eligible) or specified. The label is
/// informational metadata carried with the instrument: pricing, prepayment
/// and metrics treat both variants identically.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    Hash,
    Default,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum PoolType {
    /// Generic pool (TBA-eligible, standard assumptions)
    #[default]
    Generic,
    /// Specified pool with known loan-level characteristics
    Specified,
}

/// Agency MBS passthrough instrument (pool or specified pool).
///
/// Represents an agency mortgage-backed security where principal and interest
/// payments from the underlying mortgage pool are passed through to investors
/// under the stated net security coupon (`1/12` full-month 30/360 accrual) and
/// gross WAC level-pay amortization.
///
/// # Cashflow Sign Convention
///
/// All cashflows are from the holder's (investor's) perspective:
/// - Principal and interest received are positive
/// - The initial purchase price is handled at trade level
///
/// # Examples
///
/// ```rust
/// use finstack_quant_valuations_fixed_income::mbs_passthrough::{
///     AgencyMbsPassthrough, AgencyProgram, MbsPaymentRule, PoolType,
/// };
/// use finstack_quant_cashflows::builder::PrepaymentModelSpec;
/// use finstack_quant_core::currency::Currency;
/// use finstack_quant_core::money::Money;
/// use finstack_quant_core::dates::{Date, DayCount};
/// use finstack_quant_core::types::{CurveId, InstrumentId};
/// use time::Month;
///
/// let mbs = AgencyMbsPassthrough::builder()
///     .id(InstrumentId::new("FN-MA1234"))
///     .pool_id("MA1234".into())
///     .agency(AgencyProgram::Fnma)
///     .pool_type(PoolType::Generic)
///     .original_face(Money::from((1_000_000_i64, Currency::USD)))
///     .current_face(Money::from((950_000_i64, Currency::USD)))
///     .wac(0.045)
///     .coupon(0.04)
///     .servicing_fee_bp(25.0)
///     .guarantee_fee_bp(25.0)
///     .wam_months(348)
///     .issue_date(Date::from_calendar_date(2024, Month::January, 1).unwrap())
///     .issue_loan_age_months(0)
///     .maturity(Date::from_calendar_date(2054, Month::January, 1).unwrap())
///     .payment_rule(MbsPaymentRule::for_agency(AgencyProgram::Fnma, "usny").unwrap())
///     .prepayment_spec(PrepaymentModelSpec::psa(1.0).unwrap())
///     .discount_curve_id(CurveId::new("USD-OIS"))
///     .day_count(DayCount::Thirty360)
///     .build()
///     .expect("Valid MBS");
/// ```
#[derive(
    PartialEq,
    Clone,
    Debug,
    finstack_quant_valuations_macros::FinancialBuilder,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(deny_unknown_fields, remote = "Self")]
pub struct AgencyMbsPassthrough {
    /// Unique instrument identifier.
    pub id: InstrumentId,
    /// Pool identifier (CUSIP or internal pool ID).
    pub pool_id: PoolId,
    /// Agency program (FNMA, FHLMC, GNMA I, GNMA II).
    pub agency: AgencyProgram,
    /// Pool type label (generic or specified). Informational only: no
    /// pricing, prepayment or metric calculation reads it.
    #[builder(default)]
    #[serde(default)]
    pub pool_type: PoolType,
    /// Original face amount (initial principal balance).
    pub original_face: Money,
    /// Current continuing face amount (remaining principal balance in
    /// `[0, original_face]`). Zero continuing face is permitted when pending
    /// distributions remain owned or the pool is retired.
    pub current_face: Money,
    /// Weighted average coupon (gross annual rate on underlying mortgages).
    pub wac: f64,
    /// Net pass-through coupon paid to the investor, as an annual decimal
    /// (`0.04` = 4%). Governs investor interest cash directly.
    pub coupon: f64,
    /// Optional disclosed annual servicing fee in basis points (`25.0` = 0.25%),
    /// retained as provenance. Never defaulted to `0.0` when omitted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub servicing_fee_bp: Option<f64>,
    /// Optional disclosed annual agency guarantee fee (g-fee) in basis points
    /// (`25.0` = 0.25%), retained as provenance. Never defaulted to `0.0` when
    /// omitted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guarantee_fee_bp: Option<f64>,
    /// Exact integer count of remaining modeled monthly installments on
    /// `current_face`. Must be positive whenever `current_face > 0`.
    pub wam_months: u32,
    /// Issue date of the pool.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub issue_date: Date,
    /// Weighted average loan age in whole months at the start of the issue
    /// month. Places the pool on the PSA/CPR seasoning ramp: the issue month's
    /// accrual reads month `issue_loan_age_months + 1`, advancing by one per
    /// calendar month.
    pub issue_loan_age_months: u32,
    /// Explicit end date of the latest accrual period whose P&I is already
    /// settled or accounted for prior to the continuing projection.
    ///
    /// For seasoned pools valued after the issue month, supply either this
    /// field or [`Self::factor_vintage`] rather than relying on date inference.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub last_paid_accrual_end: Option<Date>,
    /// Legal final maturity date of the security. Ordinary no-prepayment
    /// installments must fit within `maturity` unless an explicit
    /// [`Self::terminal_principal_rule`] is authorized.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub maturity: Date,
    /// Explicit monthly distribution date, business-day adjustment, and
    /// qualified holiday calendar rule (Rec 13 §2).
    pub payment_rule: MbsPaymentRule,
    /// Optional factor-vintage and publication metadata (Rec 13 §6).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub factor_vintage: Option<FactorVintage>,
    /// Determined prior-month P&I distributions carried separately from the
    /// continuing balance projection (Rec 13 §6).
    #[builder(default)]
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pending_distributions: Vec<PendingDistribution>,
    /// Optional separately authorized terminal principal discharge rule for a
    /// legal final earlier than modeled WAM depletion (Rec 13 §1).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terminal_principal_rule: Option<TerminalPrincipalRule>,
    /// Prepayment model specification.
    pub prepayment_spec: PrepaymentModelSpec,
    /// Optional explicit refinancing-rate response policy for effective rate
    /// risk and Monte Carlo OAS (Rec 14 §§2–3).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prepayment_response: Option<PrepaymentResponseSpec>,
    /// Discount curve identifier for pricing.
    pub discount_curve_id: CurveId,
    /// Day count convention for agency MBS accrual. Must be
    /// [`DayCount::Thirty360`]; full monthly investor interest uses `1/12`
    /// unconditionally per Rec 13 §3.
    pub day_count: DayCount,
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
    /// Attributes for scenario selection and tagging.
    #[builder(default)]
    #[serde(default)]
    pub attributes: Attributes,
}

finstack_quant_valuations_core::validate_on_deserialize!(AgencyMbsPassthrough);

impl AgencyMbsPassthrough {
    /// Create a canonical example MBS for testing and documentation.
    ///
    /// Returns a FNMA 30-year pool with explicit payment rule, factor-vintage
    /// metadata, and responsive refinancing profile.
    pub fn example() -> finstack_quant_core::Result<Self> {
        use time::macros::date;
        Self::builder()
            .id(InstrumentId::new("FN-MA1234"))
            .pool_id("MA1234".into())
            .agency(AgencyProgram::Fnma)
            .pool_type(PoolType::Generic)
            .original_face(Money::from((1_000_000_i64, Currency::USD)))
            .current_face(Money::from((950_000_i64, Currency::USD)))
            .wac(0.045)
            .coupon(0.04)
            .servicing_fee_bp(25.0)
            .guarantee_fee_bp(25.0)
            .wam_months(348)
            .issue_date(date!(2022 - 01 - 01))
            .last_paid_accrual_end(date!(2023 - 12 - 31))
            .issue_loan_age_months(0)
            .maturity(date!(2057 - 01 - 01))
            .payment_rule(MbsPaymentRule::for_agency(AgencyProgram::Fnma, "usny")?)
            .factor_vintage(FactorVintage {
                effective_year: 2024,
                effective_month: 1,
                published_factor: Some(0.95),
                publication_date: Some(date!(2024 - 01 - 05)),
                source: Some("fnma_monthly_factor".into()),
                version: Some("v1".into()),
            })
            .prepayment_spec(PrepaymentModelSpec::psa(1.0)?)
            .prepayment_response(PrepaymentResponseSpec::responsive(
                std::f64::consts::LN_2 / 0.01,
                120,
                None,
            )?)
            .discount_curve_id(CurveId::new("USD-OIS"))
            .day_count(DayCount::Thirty360)
            .instrument_pricing_overrides(InstrumentPricingOverrides::default())
            .attributes(
                Attributes::new()
                    .with_tag("mbs")
                    .with_tag("agency")
                    .with_meta("program", "fnma"),
            )
            .build()
    }

    /// Compute the exact adjusted distribution payment date for an accrual
    /// period using [`Self::payment_rule`].
    ///
    /// # Arguments
    ///
    /// * `period_start` - Accrual-period start date; only its year and month
    ///   feed [`Self::payment_rule`].
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] for an impossible calendar day, invalid
    /// calendar identifier, or an adjusted date that does not follow the
    /// accrual month.
    pub fn payment_date_for_accrual_period(&self, period_start: Date) -> Result<Date> {
        self.payment_rule.payment_date(period_start)
    }

    /// Compute the distribution payment date using a pre-resolved holiday
    /// calendar, for projection loops.
    pub(crate) fn payment_date_on(
        &self,
        period_start: Date,
        calendar: &dyn HolidayCalendar,
    ) -> Result<Date> {
        self.payment_rule.payment_date_on(period_start, calendar)
    }

    /// Record date establishing entitlement to the distribution for
    /// `period_start`.
    ///
    /// # Arguments
    ///
    /// * `period_start` - Date inside the original accrual month.
    pub fn record_date_for_accrual_period(&self, period_start: Date) -> Result<Date> {
        self.payment_rule.record_date(period_start)
    }

    /// Weighted average loan age (WALA) on a date, in whole months:
    /// [`Self::issue_loan_age_months`] plus the calendar months from the issue
    /// month to the date's month.
    ///
    /// # Arguments
    ///
    /// * `as_of` - Date at which the age is measured.
    pub fn seasoning_months(&self, as_of: Date) -> u32 {
        let months = (as_of.year() - self.issue_date.year()) * 12
            + i32::from(u8::from(as_of.month()))
            - i32::from(u8::from(self.issue_date.month()));
        self.issue_loan_age_months
            .saturating_add(u32::try_from(months).unwrap_or(0))
    }

    /// SMM (single monthly mortality) at the pool age on `date`.
    ///
    /// # Arguments
    ///
    /// * `date` - Date whose pool age ([`Self::seasoning_months`]) drives the
    ///   PSA/CPR seasoning ramp. For an accrual month pass its exclusive end
    ///   (the first day of the next month).
    ///
    /// # Errors
    ///
    /// Returns a validation error when the prepayment model yields an SMM that
    /// is not finite or lies outside `[0, 1]`.
    pub fn smm(&self, date: Date) -> finstack_quant_core::Result<f64> {
        let seasoning = self.seasoning_months(date).max(1);
        let smm = self.prepayment_spec.smm(seasoning)?;
        if !smm.is_finite() || !(0.0..=1.0).contains(&smm) {
            return Err(Error::Validation(format!(
                "MBS prepayment model returned invalid SMM={smm} at seasoning {seasoning} months; expected finite value in [0.0, 1.0]"
            )));
        }
        Ok(smm)
    }

    /// Pool factor: `current_face / original_face`.
    ///
    /// Derived from the two faces rather than stored as cash authority.
    /// Returns `0.0` for a zero original face instead of dividing by zero.
    pub fn factor(&self) -> f64 {
        let original = self.original_face.amount();
        if original == 0.0 {
            return 0.0;
        }
        self.current_face.amount() / original
    }

    /// Calculate the implied net pass-through coupon from WAC and disclosed
    /// fees when both `servicing_fee_bp` and `guarantee_fee_bp` are present.
    ///
    /// Returns `None` if either fee disclosure is omitted (fees are never
    /// defaulted to `0.0`).
    pub fn calculated_net_coupon(&self) -> Option<f64> {
        let servicing = self.servicing_fee_bp?;
        let guarantee = self.guarantee_fee_bp?;
        Some(self.wac - servicing / 10_000.0 - guarantee / 10_000.0)
    }

    /// Validate structural invariants of this agency MBS passthrough.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        finstack_quant_valuations_core::instruments::Instrument::validate_invariants(self)
    }

    /// Opt-in validation of an exact spread decomposition
    /// `wac = coupon + (servicing_fee_bp + guarantee_fee_bp + additional_retained_bp) / 10_000`
    /// for a same-basis synthetic pool (Rec 13 §3).
    ///
    /// Real pools with independently published WAC, coupon, and fee disclosures
    /// are not subject to an automatic `1e-6` fee-consistency gate.
    ///
    /// # Arguments
    ///
    /// * `additional_retained_bp` - Non-negative finite additional retained
    ///   spread in basis points beyond servicing and guarantee fees (e.g. `0.0`).
    /// * `tolerance` - Positive finite annual decimal tolerance for the identity
    ///   check.
    pub fn validate_exact_spread_decomposition(
        &self,
        additional_retained_bp: f64,
        tolerance: f64,
    ) -> Result<()> {
        if !additional_retained_bp.is_finite() || additional_retained_bp < 0.0 {
            return Err(Error::Validation(format!(
                "MBS '{}' additional_retained_bp must be finite and non-negative, got {additional_retained_bp}",
                self.id
            )));
        }
        if !tolerance.is_finite() || tolerance <= 0.0 {
            return Err(Error::Validation(format!(
                "MBS '{}' spread decomposition tolerance must be finite and positive, got {tolerance}",
                self.id
            )));
        }
        let servicing = self.servicing_fee_bp.ok_or_else(|| {
            Error::Validation(format!(
                "MBS '{}' exact spread decomposition requires explicit servicing_fee_bp",
                self.id
            ))
        })?;
        let guarantee = self.guarantee_fee_bp.ok_or_else(|| {
            Error::Validation(format!(
                "MBS '{}' exact spread decomposition requires explicit guarantee_fee_bp",
                self.id
            ))
        })?;
        let implied = self.wac - (servicing + guarantee + additional_retained_bp) / 10_000.0;
        let diff = (self.coupon - implied).abs();
        if !diff.is_finite() || diff > tolerance {
            return Err(Error::Validation(format!(
                "MBS '{}' coupon {} disagrees with exact spread decomposition {} by {diff} > {tolerance}",
                self.id, self.coupon, implied
            )));
        }
        Ok(())
    }
}

impl finstack_quant_valuations_core::instruments::Instrument for AgencyMbsPassthrough {
    fn cashflow_discount_curve(&self) -> Option<&finstack_quant_core::types::CurveId> {
        Some(&self.discount_curve_id)
    }

    fn includes_valuation_date_cashflows(&self) -> bool {
        false
    }

    fn cashflow_export_terms(
        &self,
        _market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<
        finstack_quant_valuations_core::instruments::cashflow_export::CashflowExportTerms,
    > {
        let projection = super::pricer::project_cashflows(self, as_of, None)?;
        let states = projection
            .diagnostics
            .into_iter()
            .map(|row| {
                (
                    row.payment_date,
                    finstack_quant_valuations_core::instruments::cashflow_export::CashflowPoolState {
                        smm: row.smm,
                        beginning_balance: row.beginning_balance,
                        ending_balance: row.ending_balance,
                    },
                )
            })
            .collect();
        let mut terms = finstack_quant_valuations_core::instruments::cashflow_export::CashflowExportTerms::from_schedule(
            projection.schedule,
        );
        terms.pool_states = Some(states);
        Ok(terms)
    }

    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::AgencyMbsPassthrough,
        crate::FIXED_INCOME
    );

    fn default_model(&self) -> finstack_quant_valuations_core::pricer::ModelKey {
        finstack_quant_valuations_core::pricer::ModelKey::Discounting
    }

    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_valuations_core::instruments::MarketDependencies>
    {
        let mut deps = finstack_quant_valuations_core::instruments::MarketDependencies::new();
        deps.add_discount_curve(self.discount_curve_id.clone());
        if let Some(PrepaymentResponseSpec::Responsive {
            refinance_curve_id: Some(refi_id),
            ..
        }) = &self.prepayment_response
        {
            deps.add_discount_curve(refi_id.clone());
        }
        Ok(deps)
    }

    fn validate_invariants(&self) -> finstack_quant_core::Result<()> {
        for (label, value) in [("wac", self.wac), ("coupon", self.coupon)] {
            if !value.is_finite() || value < 0.0 {
                return Err(Error::Validation(format!(
                    "MBS '{}' {label} must be finite and non-negative, got {value}",
                    self.id
                )));
            }
        }
        for (label, opt) in [
            ("servicing_fee_bp", self.servicing_fee_bp),
            ("guarantee_fee_bp", self.guarantee_fee_bp),
        ] {
            if let Some(value) = opt
                && (!value.is_finite() || value < 0.0)
            {
                return Err(Error::Validation(format!(
                    "MBS '{}' {label} must be finite and non-negative, got {value}",
                    self.id
                )));
            }
        }
        if self.day_count != DayCount::Thirty360 {
            return Err(Error::Validation(format!(
                "MBS '{}' requires DayCount::Thirty360 for the named agency full-month 1/12 investor accrual convention, got {:?}",
                self.id, self.day_count
            )));
        }
        self.payment_rule.validate()?;
        if !self.original_face.amount().is_finite() || self.original_face.amount() <= 0.0 {
            return Err(Error::Validation(format!(
                "MBS '{}' original_face must be finite and positive, got {}",
                self.id,
                self.original_face.amount()
            )));
        }
        if !self.current_face.amount().is_finite()
            || self.current_face.amount() < 0.0
            || self.current_face.amount() > self.original_face.amount()
        {
            return Err(Error::Validation(format!(
                "MBS '{}' current_face ({}) must be finite in [0, original_face={}]",
                self.id,
                self.current_face.amount(),
                self.original_face.amount()
            )));
        }
        if self.current_face.currency() != self.original_face.currency() {
            return Err(Error::Validation(format!(
                "MBS '{}' current_face currency {} must match original_face currency {}",
                self.id,
                self.current_face.currency(),
                self.original_face.currency()
            )));
        }
        if self.current_face.amount() > 0.0 && self.wam_months == 0 {
            return Err(Error::Validation(format!(
                "MBS '{}' wam_months must be positive while current_face ({}) is positive",
                self.id,
                self.current_face.amount()
            )));
        }
        if self.discount_curve_id.as_str().trim().is_empty() {
            return Err(Error::Validation(format!(
                "MBS '{}' discount_curve_id cannot be empty",
                self.id
            )));
        }
        self.prepayment_spec.validate()?;
        finstack_quant_core::validation::validate_date_range_strict(
            self.issue_date,
            self.maturity,
            "MBS issue-to-maturity",
        )?;
        if let Some(last_paid) = self.last_paid_accrual_end
            && (last_paid < self.issue_date || last_paid > self.maturity)
        {
            return Err(Error::Validation(format!(
                "MBS last_paid_accrual_end {last_paid} must fall between issue date {} and maturity {}",
                self.issue_date, self.maturity
            )));
        }
        if let Some(vintage) = &self.factor_vintage {
            vintage.validate(self.original_face, self.current_face)?;
            if let Some(last_paid) = self.last_paid_accrual_end {
                let expected_open = last_paid
                    .replace_day(1)
                    .map_err(|e| Error::Validation(e.to_string()))?
                    .end_of_month()
                    + time::Duration::days(1);
                let vintage_open = vintage.effective_month_start()?;
                if expected_open != vintage_open {
                    return Err(Error::Validation(format!(
                        "MBS '{}' last_paid_accrual_end ({last_paid}) implies opening month {expected_open}, \
                         disagreeing with factor_vintage effective month {vintage_open}",
                        self.id
                    )));
                }
            }
        }
        for pending in &self.pending_distributions {
            pending.validate(self.current_face.currency())?;
        }
        if let Some(rule) = &self.terminal_principal_rule {
            rule.validate(self.maturity)?;
        }
        if let Some(response) = &self.prepayment_response {
            response.validate()?;
        }
        Ok(())
    }

    fn base_value(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<finstack_quant_core::money::Money> {
        crate::mbs_passthrough::pricer::price_mbs(self, market, as_of)
    }

    fn base_value_raw_with_currency(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<(f64, finstack_quant_core::currency::Currency)> {
        Ok((
            crate::mbs_passthrough::pricer::price_mbs_raw(self, market, as_of)?,
            self.current_face.currency(),
        ))
    }

    fn rate_risk_rebuild(
        &self,
        base: &finstack_quant_core::market_data::context::MarketContext,
        bumped: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<
        Option<Box<dyn finstack_quant_valuations_core::instruments::Instrument>>,
    > {
        let pool = super::metrics::duration::rate_risk_pool(self, base, bumped, as_of)?;
        Ok(Some(Box::new(pool)))
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}

#[cfg(test)]
fn agency_payment_date(agency: AgencyProgram, year: i32, month: Month) -> Result<Date> {
    let rule = MbsPaymentRule::for_agency(agency, "usny")?;
    rule.payment_date(Date::from_calendar_date(year, month, 1).expect("date"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::date;

    #[test]
    fn agency_convention_vector_is_stable() {
        let cases = [
            (
                AgencyProgram::Fnma,
                "fnma",
                false,
                Date::from_calendar_date(2024, Month::February, 26).expect("valid date"),
            ),
            (
                AgencyProgram::Fhlmc,
                "fhlmc",
                false,
                Date::from_calendar_date(2024, Month::February, 26).expect("valid date"),
            ),
            (
                AgencyProgram::GnmaI,
                "gnma_i",
                true,
                Date::from_calendar_date(2024, Month::February, 15).expect("valid date"),
            ),
            (
                AgencyProgram::GnmaII,
                "gnma_ii",
                true,
                Date::from_calendar_date(2024, Month::February, 20).expect("valid date"),
            ),
        ];

        for (agency, canonical_name, is_gnma, expected_payment_date) in cases {
            assert_eq!(agency.as_str(), canonical_name);
            assert_eq!(agency.to_string(), canonical_name);
            assert_eq!(agency.is_gnma(), is_gnma);
            assert_eq!(
                agency_payment_date(agency, 2024, Month::January).expect("valid payment date"),
                expected_payment_date
            );
        }
    }

    #[test]
    fn explicit_payment_rule_rejects_impossible_day_without_clamping() {
        let rule = MbsPaymentRule::new(
            1,
            PaymentDayRule::ExactDay(30),
            BusinessDayConvention::Following,
            "usny",
        )
        .expect("rule itself has day in 1..=31");
        // January + 1 month = February; February 30 is impossible and must fail,
        // not clamp to February 28/29.
        let err = rule
            .payment_date(date!(2024 - 01 - 01))
            .expect_err("Feb 30 must fail without clamping");
        assert!(err.to_string().contains("impossible"), "{err}");

        // Explicit MonthEnd succeeds for February.
        let month_end = MbsPaymentRule::new(
            1,
            PaymentDayRule::MonthEnd,
            BusinessDayConvention::Following,
            "usny",
        )
        .expect("month-end rule");
        assert_eq!(
            month_end.payment_date(date!(2024 - 01 - 01)).expect("pay"),
            date!(2024 - 02 - 29)
        );
    }

    #[test]
    fn retired_stated_delay_days_is_rejected_on_wire() {
        let mbs = AgencyMbsPassthrough::example().expect("example");
        let mut value = serde_json::to_value(&mbs).expect("serialize");
        value
            .as_object_mut()
            .expect("object")
            .insert("stated_delay_days".into(), serde_json::json!(55));
        let err = serde_json::from_value::<AgencyMbsPassthrough>(value)
            .expect_err("retired stated_delay_days must be rejected");
        assert!(err.to_string().contains("stated_delay_days"), "{err}");
    }

    #[test]
    fn payment_rule_rejects_zero_offset_and_unknown_calendar() {
        assert!(
            MbsPaymentRule::new(
                0,
                PaymentDayRule::ExactDay(25),
                BusinessDayConvention::Following,
                "usny",
            )
            .is_err()
        );
        assert!(
            MbsPaymentRule::new(
                1,
                PaymentDayRule::ExactDay(25),
                BusinessDayConvention::Following,
                "nonexistent_calendar_id",
            )
            .is_err()
        );
        // Custom calendar (e.g. weekends_only) works without hardcoded usny.
        let wknd = MbsPaymentRule::for_agency(AgencyProgram::Fnma, "weekends_only")
            .expect("weekends_only rule");
        // Nov 2025 -> Dec 25, 2025 is Thursday (holiday in usny, business day in weekends_only).
        assert_eq!(
            wknd.payment_date(date!(2025 - 11 - 01)).expect("wknd pay"),
            date!(2025 - 12 - 25)
        );
    }

    #[test]
    fn independent_wac_and_coupon_without_fee_gate_and_no_zero_fee_defaults() {
        // Real pool with independently disclosed WAC and coupon and omitted fees:
        // must validate cleanly without 1e-6 fee gate and leave fees as None.
        let mut value =
            serde_json::to_value(AgencyMbsPassthrough::example().expect("example")).expect("json");
        let obj = value.as_object_mut().expect("object");
        obj.remove("servicing_fee_bp");
        obj.remove("guarantee_fee_bp");
        obj.insert("wac".into(), serde_json::json!(0.04623));
        obj.insert("coupon".into(), serde_json::json!(0.04));

        let mbs: AgencyMbsPassthrough =
            serde_json::from_value(value).expect("independent WAC/coupon without fees is valid");
        assert_eq!(mbs.servicing_fee_bp, None);
        assert_eq!(mbs.guarantee_fee_bp, None);
        assert_eq!(mbs.calculated_net_coupon(), None);
        assert!(mbs.validate().is_ok());

        // Opt-in exact spread decomposition fails when fees are absent.
        assert!(mbs.validate_exact_spread_decomposition(0.0, 1e-6).is_err());

        // Opt-in exact spread decomposition succeeds when all components reconcile.
        let example = AgencyMbsPassthrough::example().expect("example");
        assert!(
            example
                .validate_exact_spread_decomposition(0.0, 1e-12)
                .is_ok()
        );
    }

    #[test]
    fn non_30_360_day_count_is_rejected() {
        let mut mbs = AgencyMbsPassthrough::example().expect("example");
        mbs.day_count = DayCount::Act360;
        let err = mbs
            .validate()
            .expect_err("arbitrary investor accrual day count must be rejected");
        assert!(err.to_string().contains("1/12 investor accrual"), "{err}");
    }

    #[test]
    fn agency_program_accepts_only_canonical_gnma_ii() {
        let agency =
            serde_json::from_str::<AgencyProgram>("\"gnma_ii\"").expect("canonical GNMA spelling");
        assert_eq!(agency, AgencyProgram::GnmaII);
        for legacy in ["gnma", "gnma_i_i"] {
            serde_json::from_str::<AgencyProgram>(&format!("\"{legacy}\""))
                .expect_err("legacy GNMA spelling must be rejected");
        }
    }

    #[test]
    fn agency_program_rejects_retired_upper_case_values() {
        for retired in ["FNMA", "FHLMC", "GNMA_I", "GNMA_II"] {
            serde_json::from_str::<AgencyProgram>(&format!("\"{retired}\""))
                .expect_err("upper-case agency program must be rejected");
        }
    }

    #[test]
    fn test_mbs_example_and_serde_roundtrip() {
        let mbs = AgencyMbsPassthrough::example().expect("AgencyMbsPassthrough example is valid");
        assert_eq!(mbs.id.as_str(), "FN-MA1234");
        assert_eq!(mbs.agency, AgencyProgram::Fnma);
        assert_eq!(mbs.pool_type, PoolType::Generic);
        assert!((mbs.factor() - 0.95).abs() < 1e-10);
        assert!(mbs.attributes.has_tag("mbs"));

        let json = serde_json::to_string(&mbs).expect("serialize");
        let deserialized: AgencyMbsPassthrough = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(mbs, deserialized);
    }

    #[test]
    fn agency_payments_match_rec13_fed_schedule() {
        // Rec 13 independent arithmetic checks:
        // April 2026 accrual on 25th-day profile pays May 26 (Memorial Day May 25).
        assert_eq!(
            agency_payment_date(AgencyProgram::Fnma, 2026, Month::April).expect("payment"),
            date!(2026 - 05 - 26)
        );
        // January 2026 accrual on 15th-day profile pays February 17 (Presidents Day Feb 16).
        assert_eq!(
            agency_payment_date(AgencyProgram::GnmaI, 2026, Month::January).expect("payment"),
            date!(2026 - 02 - 17)
        );
        // May 2026 accrual on 20th-day profile pays June 22 (June 20 Saturday).
        assert_eq!(
            agency_payment_date(AgencyProgram::GnmaII, 2026, Month::May).expect("payment"),
            date!(2026 - 06 - 22)
        );
    }

    #[test]
    fn factor_vintage_reconciles_published_factor_with_faces() {
        let mut mbs = AgencyMbsPassthrough::example().expect("example");
        mbs.factor_vintage = Some(FactorVintage {
            effective_year: 2024,
            effective_month: 1,
            published_factor: Some(0.90), // disagrees with 950k / 1m = 0.95
            publication_date: None,
            source: None,
            version: None,
        });
        assert!(mbs.validate().is_err());
    }

    #[test]
    fn adjacent_factors_pending_distribution_matches_rec13_example() {
        // Rec 13 §6 arithmetic: original face 1,000,000, June factor 0.90,
        // July factor 0.88, coupon 6% -> pending principal 20,000, interest 4,500.
        let mut mbs = AgencyMbsPassthrough::example().expect("example");
        mbs.original_face = Money::from((1_000_000_i64, Currency::USD));
        mbs.current_face = Money::from((880_000_i64, Currency::USD));
        mbs.coupon = 0.06;
        mbs.wac = 0.065;
        let pending = PendingDistribution::from_adjacent_factors(
            &mbs,
            0.90,
            0.88,
            date!(2025 - 06 - 01),
            PendingDistributionStatus::PendingHolderReceivable,
        )
        .expect("pending");
        assert!((pending.principal.amount() - 20_000.0).abs() < 1e-9);
        assert!((pending.interest.amount() - 4_500.0).abs() < 1e-9);
        assert!(pending.reflected_in_current_face);
        assert_eq!(pending.record_date, date!(2025 - 06 - 30));
        assert_eq!(pending.scheduled_payment_date, date!(2025 - 07 - 25));
    }
}
