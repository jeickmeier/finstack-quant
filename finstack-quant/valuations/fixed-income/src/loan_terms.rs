//! Loan terms shared by term loans, revolving credit facilities, asset-backed
//! facilities and structured-credit notes.
//!
//! These are the contractual terms a credit agreement carries beyond the coupon
//! (which is the cashflows [`RateSpec`](finstack_quant_cashflows::builder::RateSpec)):
//! commitment changes, draws, margin and fee steps, letters of credit, upfront
//! economics and the effective-interest-rate reporting switch.
//! `TermLoan`, `RevolvingCredit` and `AssetBackedFacility` compose them so an
//! analyst enters a term sheet the same way for any facility.
//!
//! # Quick Example
//! ```rust
//! use finstack_quant_valuations_fixed_income::loan_terms::{
//!     CommitmentStep, MarginStep,
//! };
//! use finstack_quant_core::currency::Currency;
//! use finstack_quant_core::money::Money;
//! use rust_decimal_macros::dec;
//! use time::macros::date;
//!
//! // Commitment steps down to 6M on 2027-01-15 with a 25 bp reduction fee.
//! let step = CommitmentStep {
//!     date: date!(2027 - 01 - 15),
//!     amount: Money::new(6_000_000.0, Currency::USD)?,
//!     reduction_fee_bp: dec!(25),
//! };
//! // Margin rises 100 bp on the same date.
//! let margin = MarginStep { date: step.date, delta_bp: dec!(100) };
//! assert_eq!(margin.delta_bp, dec!(100));
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

use finstack_quant_cashflows::builder::PrincipalEventSpec;
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;
use rust_decimal::Decimal;

/// A coupon payment election taking effect at the start of a coupon period.
///
/// From `effective_date` the loan's coupons are paid as `coupon_type` (all
/// cash, all PIK, or a cash/PIK split), until the next election. It is the
/// dated form of a borrower's PIK election under a toggle provision.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_cashflows::builder::CouponType;
/// use finstack_quant_valuations_fixed_income::loan_terms::CouponElection;
/// use rust_decimal_macros::dec;
/// use time::macros::date;
///
/// // 40% of each coupon capitalizes from the period starting 1 April.
/// let election = CouponElection {
///     effective_date: date!(2025 - 04 - 01),
///     coupon_type: CouponType::split(dec!(0.6)).expect("cash share"),
///     pik_margin_step_bp: dec!(75),
/// };
/// assert_eq!(election.effective_date, date!(2025 - 04 - 01));
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CouponElection {
    /// Start of the first coupon period the election applies to. It must be
    /// a coupon-period start of the loan.
    pub effective_date: Date,
    /// How coupons are paid from that period on: cash, PIK, or a split whose
    /// fractions are decimals summing to one.
    pub coupon_type: finstack_quant_cashflows::builder::CouponType,
    /// Additional interest margin in basis points applied while this election
    /// is in force (for example `75` for a +75 bp PIK toggle premium; `0` when
    /// reverting to cash or when no PIK premium applies).
    pub pik_margin_step_bp: Decimal,
}

/// Dynamic schedule adjustments applied when recompiling a loan or revolving
/// credit schedule from its contractual terms.
///
/// Used by statement waterfalls and covenant enforcement engines to apply
/// off-schedule principal changes, PIK coupon elections, dynamic margin steps
/// (including negative step-downs on cure), draw stops, and accelerated
/// maturities without mutating the underlying contract.
#[derive(Debug, Clone, Default)]
pub struct LoanScheduleAdjustments<'a> {
    /// Principal changes already settled outside the schedule.
    pub postings: &'a [PrincipalPosting],
    /// Dated coupon payment elections (term loans only).
    pub elections: &'a [CouponElection],
    /// Additional dated margin steps (may carry negative `delta_bp` when
    /// reversing a previously imposed penalty or grid step-up).
    pub margin_steps: &'a [MarginStep],
    /// Additional dated steps of the running fees (revolving credit facilities
    /// only). Each delta is relative, like a margin step.
    pub fee_steps: &'a [FeeStep],
    /// Optional dynamic draw-stop date halting contractual draws dated on or
    /// after this date.
    pub draw_stop: Option<Date>,
    /// Optional accelerated maturity date truncating coupons, fees, and
    /// amortization and redeeming remaining principal early.
    pub accelerated_maturity: Option<Date>,
}

/// Why a borrower repays a loan before its maturity, which decides whether a
/// soft-call premium is owed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrepaymentPurpose {
    /// Repayment from the borrower's own cash.
    Ordinary,
    /// Repayment from new debt that replaces the loan, treated as a repricing.
    Refinancing,
}

/// Event-driven mandatory prepayment proceeds source category.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    PartialOrd,
    Ord,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum ProceedsSource {
    /// Net cash proceeds from non-ordinary-course asset sales or disposals.
    AssetDisposal,
    /// Net cash proceeds from equity issuances (IPO, follow-on, sponsor equity cure).
    EquityIssuance,
    /// Net cash proceeds from non-permitted or refinancing debt issuances.
    DebtIssuance,
    /// Casualty or property insurance recoveries not reinvested in replacement assets.
    Insurance,
    /// Condemnation or eminent-domain compensation awards.
    Condemnation,
    /// Other contractual extraordinary non-recurring cash receipts.
    ExtraordinaryReceipt,
}

/// Contractual rule sizing and timing an event-driven mandatory prepayment
/// sweep from extraordinary cash proceeds (asset sales, debt/equity issuance,
/// insurance/condemnation recoveries, extraordinary receipts).
///
/// Eligible net proceeds are `(net_proceeds - reinvested_amount).max(0)`.
/// When `de_minimis_threshold` is configured, only the net excess strictly
/// above the basket is swept:
/// `sweep = (eligible - threshold).max(0) * sweep_fraction`.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProceedsSweepRule {
    /// Triggering proceeds source category (unique per rule list).
    pub source: ProceedsSource,
    /// Fraction of eligible excess net proceeds swept to mandatory prepayment,
    /// as a decimal in `[0, 1]` (for example `1.0` for 100%).
    pub sweep_fraction: f64,
    /// Optional de-minimis threshold basket in the facility or waterfall
    /// currency; only eligible proceeds strictly exceeding this threshold are
    /// swept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub de_minimis_threshold: Option<Money>,
    /// Optional reinvestment window in calendar days. When set, un-reinvested
    /// proceeds sweep on `event_date + reinvestment_window_days` (capped at
    /// effective maturity on a standalone loan).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reinvestment_window_days: Option<u32>,
    /// Optional prepayment application order override (`InverseOrder`,
    /// `ProRata`, or `ForwardOrder`) for this source; `None` inherits the
    /// loan's `prepayment_application_order`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub application_order: Option<finstack_quant_cashflows::builder::PrepaymentApplicationOrder>,
}

impl ProceedsSweepRule {
    /// Validate rule bounds and optional threshold currency.
    ///
    /// # Arguments
    ///
    /// * `expected_currency` - When `Some`, checks `de_minimis_threshold`
    ///   against this currency.
    ///
    /// # Errors
    ///
    /// Returns a validation error when `sweep_fraction` is outside `[0, 1]`
    /// or non-finite, or `de_minimis_threshold` is negative or in another
    /// currency.
    pub fn validate(
        &self,
        expected_currency: Option<finstack_quant_core::currency::Currency>,
    ) -> finstack_quant_core::Result<()> {
        if !self.sweep_fraction.is_finite() || !(0.0..=1.0).contains(&self.sweep_fraction) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "ProceedsSweepRule({:?}): sweep_fraction must be finite in [0, 1], got {}",
                self.source, self.sweep_fraction
            )));
        }
        if let Some(threshold) = self.de_minimis_threshold {
            if threshold.amount() < 0.0 {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "ProceedsSweepRule({:?}): de_minimis_threshold must be non-negative, got {threshold}",
                    self.source
                )));
            }
            if let Some(ccy) = expected_currency
                && threshold.currency() != ccy
            {
                return Err(finstack_quant_core::Error::CurrencyMismatch {
                    expected: ccy,
                    actual: threshold.currency(),
                });
            }
        }
        Ok(())
    }

    /// Compute the mandatory sweep amount for an event's `net_proceeds` and
    /// optional `reinvested` portion under this rule.
    ///
    /// # Arguments
    ///
    /// * `net_proceeds` - Non-negative net cash proceeds received.
    /// * `reinvested` - Optional portion reinvested within the reinvestment
    ///   window (`0 <= reinvested <= net_proceeds`, same currency).
    ///
    /// # Errors
    ///
    /// Returns a validation or currency-mismatch error when inputs are
    /// negative, `reinvested > net_proceeds`, or currencies disagree.
    pub fn compute_sweep_amount(
        &self,
        net_proceeds: Money,
        reinvested: Option<Money>,
    ) -> finstack_quant_core::Result<Money> {
        let ccy = net_proceeds.currency();
        if net_proceeds.amount() < 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "ProceedsSweepRule({:?}): net_proceeds must be non-negative, got {net_proceeds}",
                self.source
            )));
        }
        let reinvested_amt = match reinvested {
            Some(m) => {
                if m.currency() != ccy {
                    return Err(finstack_quant_core::Error::CurrencyMismatch {
                        expected: ccy,
                        actual: m.currency(),
                    });
                }
                if m.amount() < 0.0 || m.amount() > net_proceeds.amount() + 1e-9 {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "ProceedsSweepRule({:?}): reinvested_amount ({m}) must lie in [0, net_proceeds ({net_proceeds})]",
                        self.source
                    )));
                }
                m.amount()
            }
            None => 0.0,
        };
        let threshold_amt = match self.de_minimis_threshold {
            Some(t) => {
                if t.currency() != ccy {
                    return Err(finstack_quant_core::Error::CurrencyMismatch {
                        expected: ccy,
                        actual: t.currency(),
                    });
                }
                t.amount()
            }
            None => 0.0,
        };
        let eligible = (net_proceeds.amount() - reinvested_amt).max(0.0);
        let excess = (eligible - threshold_amt).max(0.0);
        let sweep = excess * self.sweep_fraction;
        Money::new(sweep, ccy)
    }

    /// Resolve the due date of a proceeds event received on `event_date`,
    /// adding [`reinvestment_window_days`](Self::reinvestment_window_days) when set.
    ///
    /// # Arguments
    ///
    /// * `event_date` - Economic date the proceeds were received.
    ///
    /// # Errors
    ///
    /// Returns a validation error if adding the reinvestment window overflows
    /// the supported date range.
    pub fn due_date(&self, event_date: Date) -> finstack_quant_core::Result<Date> {
        let Some(days) = self.reinvestment_window_days else {
            return Ok(event_date);
        };
        event_date
            .checked_add(time::Duration::days(i64::from(days)))
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(format!(
                    "ProceedsSweepRule({:?}): reinvestment window {days} days from {event_date} exceeds date range",
                    self.source
                ))
            })
    }
}

/// Dated realization of extraordinary proceeds subject to a
/// [`ProceedsSweepRule`] on a standalone [`TermLoan`](crate::term_loan::TermLoan).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProceedsEvent {
    /// Economic date on which net cash proceeds were received.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub date: Date,
    /// Proceeds source category matching a configured [`ProceedsSweepRule`].
    pub source: ProceedsSource,
    /// Net cash proceeds received after expenses and taxes, in the loan
    /// currency (non-negative).
    pub net_proceeds: Money,
    /// Optional portion reinvested within the rule's reinvestment window, in
    /// the loan currency (`0 <= reinvested_amount <= net_proceeds`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reinvested_amount: Option<Money>,
}

/// A principal change posted to a loan outside its contractual schedule.
///
/// A posting is a change in outstanding principal that has already been
/// settled elsewhere, for example a prepayment paid by a borrower's cash
/// waterfall or interest capitalized by an election. The loan recompiles its
/// contractual schedule from its own terms with the posting applied: coupons
/// and balance-based fees accrue on the changed principal from
/// `effective_date`, later amortization and the maturity redemption are
/// sized on what remains, and the posting itself is a zero-cash principal
/// row, because its cash is not a cashflow of the schedule.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_core::currency::Currency;
/// use finstack_quant_core::money::Money;
/// use finstack_quant_valuations_fixed_income::loan_terms::PrincipalPosting;
/// use time::macros::date;
///
/// // 40 of principal repaid at the close of 31 March: the lower balance
/// // earns from 1 April.
/// let posting = PrincipalPosting {
///     effective_date: date!(2025 - 04 - 01),
///     delta: Money::new(-40.0, Currency::USD)?,
/// };
/// assert!(posting.delta.amount() < 0.0);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PrincipalPosting {
    /// First day the changed principal earns interest and fees. A change
    /// posted at the close of a day is effective on the following day.
    pub effective_date: Date,
    /// Signed change in outstanding principal, in the loan currency:
    /// negative for a repayment, positive for a capitalization.
    pub delta: Money,
}

impl PrincipalPosting {
    /// Classification of the zero-cash balance change. An external
    /// capitalization increases principal without booking coupon PIK again.
    #[must_use]
    pub fn get_kind(&self) -> CFKind {
        if self.delta.amount_decimal() > Decimal::ZERO {
            CFKind::Notional
        } else {
            CFKind::PrePayment
        }
    }

    pub(crate) fn principal_event(&self) -> finstack_quant_core::Result<PrincipalEventSpec> {
        PrincipalEventSpec::new(
            self.effective_date,
            self.effective_date,
            self.delta,
            Money::zero(self.delta.currency()),
            self.get_kind(),
        )
    }
}

/// A scheduled draw `{date, amount}` on a committed facility.
///
/// A delayed-draw term loan funds on `date` (inside its availability
/// window); an asset-backed facility funds on the first payment date on or
/// after `date`.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DrawEvent {
    /// Date of the draw.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub date: Date,
    /// Amount drawn from the available commitment, in the facility currency
    /// (positive).
    pub amount: Money,
}

/// Dated margin step (covenant penalty, scheduled change or pricing-grid move).
///
/// Shifts the interest margin by `delta_bp` from `date` onward (effective-from
/// date). Steps are cumulative. A negative `delta_bp` steps the margin down (a
/// leverage-grid improvement); term loans accept only non-negative steps.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MarginStep {
    /// Effective-from date of the margin change.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub date: Date,
    /// Change in margin, in basis points (`100` = 1%); negative steps down.
    #[serde(with = "finstack_quant_core::wire::decimal")]
    #[schemars(with = "finstack_quant_core::wire::DecimalWire")]
    pub delta_bp: Decimal,
}

/// Fee category that can be explicitly elected as integral to a loan's
/// effective interest rate under record VALUATIONS-OTHER-FIXED-INCOME-06 §7.
///
/// A fee's contract type or running cash-cost eligibility does not make it
/// integral; each category enters the effective-interest-rate schedule only
/// when explicitly listed in [`OidEirSpec::integral_fees`].
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum IntegralFeeKind {
    /// Upfront arrangement, origination, scheduled fixed, or separately paid
    /// OID fees (`CFKind::Fee` and explicit extra upfront fees).
    UpfrontAndOrigination,
    /// Commitment fees on undrawn capacity (`CFKind::CommitmentFee`).
    Commitment,
    /// Usage / utilization fees on drawn balances (`CFKind::UsageFee`).
    Usage,
    /// Facility fees on total commitment (`CFKind::FacilityFee`).
    Facility,
    /// Letter-of-credit participation fees (`CFKind::LcFee`).
    LetterOfCredit,
    /// Letter-of-credit fronting fees (`CFKind::FrontingFee`).
    Fronting,
}

/// Optional configuration for effective interest rate (EIR) amortization schedules.
///
/// When enabled, EIR amortization schedules are computed for reporting using
/// the loan's full cashflow schedule (including OID effects) and only the fee
/// categories explicitly authorized in [`Self::integral_fees`].
#[derive(
    Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(deny_unknown_fields, default)]
pub struct OidEirSpec {
    /// Explicit fee categories authorized as integral to the effective
    /// interest rate (record VALUATIONS-OTHER-FIXED-INCOME-06 §7).
    ///
    /// Empty by default: no fee category enters EIR or discount amortization
    /// unless explicitly elected.
    pub integral_fees: std::collections::BTreeSet<IntegralFeeKind>,
}

impl OidEirSpec {
    /// Construct an EIR fee-eligibility specification from an explicit set of
    /// integral fee categories.
    ///
    /// # Arguments
    ///
    /// * `integral_fees` - Fee categories authorized as integral to the
    ///   effective interest rate.
    #[must_use]
    pub fn new(integral_fees: impl IntoIterator<Item = IntegralFeeKind>) -> Self {
        Self {
            integral_fees: integral_fees.into_iter().collect(),
        }
    }

    /// Construct an EIR specification authorizing only upfront/origination
    /// fees (`IntegralFeeKind::UpfrontAndOrigination`).
    #[must_use]
    pub fn upfront_only() -> Self {
        Self::new([IntegralFeeKind::UpfrontAndOrigination])
    }

    /// Whether a schedule cashflow of `kind` is authorized as an integral fee.
    ///
    /// # Arguments
    ///
    /// * `kind` - Cashflow kind to test against [`Self::integral_fees`].
    #[must_use]
    pub fn includes_kind(&self, kind: CFKind) -> bool {
        let Some(category) = (match kind {
            CFKind::Fee => Some(IntegralFeeKind::UpfrontAndOrigination),
            CFKind::CommitmentFee => Some(IntegralFeeKind::Commitment),
            CFKind::UsageFee => Some(IntegralFeeKind::Usage),
            CFKind::FacilityFee => Some(IntegralFeeKind::Facility),
            CFKind::LcFee => Some(IntegralFeeKind::LetterOfCredit),
            CFKind::FrontingFee => Some(IntegralFeeKind::Fronting),
            _ => None,
        }) else {
            return false;
        };
        self.integral_fees.contains(&category)
    }

    /// Whether upfront/origination fees (including extra upfront receipts not
    /// carried on the schedule) are authorized as integral.
    #[must_use]
    pub fn includes_upfront(&self) -> bool {
        self.integral_fees
            .contains(&IntegralFeeKind::UpfrontAndOrigination)
    }
}

/// A scheduled change of a facility's commitment.
///
/// The commitment equals `amount` from `date` forward until the next step.
/// Steps down are amortizing commitments, availability expiries and voluntary
/// reductions; steps up are accordion exercises. Utilization is always drawn
/// balance over the commitment in force, so a stochastic revolving facility
/// books the implied principal change at the step.
///
/// A delayed-draw term loan (`DdtlSpec::commitment_steps`) accepts only
/// non-increasing steps inside its availability window and no reduction fee
/// (`reduction_fee_bp` must be zero).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CommitmentStep {
    /// Date the new commitment takes effect (strictly after the commitment
    /// date, on or before maturity).
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub date: Date,
    /// Commitment in force from `date`, in the facility currency (zero ends
    /// availability, as at a term-out). The drawn balance plus outstanding
    /// letters of credit must not exceed it.
    pub amount: Money,
    /// One-off reduction or cancellation fee, in basis points of the reduced
    /// amount (not per annum), paid by the borrower on `date` when the
    /// commitment steps down. Ignored on a step up. Defaults to zero.
    #[serde(default, with = "finstack_quant_core::wire::decimal")]
    #[schemars(with = "finstack_quant_core::wire::DecimalWire")]
    pub reduction_fee_bp: Decimal,
}

/// A dated change of a revolving facility's running fees.
///
/// Each delta shifts every tier of the corresponding fee, in basis points per
/// annum, from `date` forward. A leverage or ratings grid the analyst has
/// forecast is entered as one step per grid change.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FeeStep {
    /// Date the deltas take effect (strictly inside the facility life).
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub date: Date,
    /// Change to the commitment fee on the undrawn commitment, in basis
    /// points per annum. Defaults to `0.0`.
    #[serde(default)]
    pub commitment_delta_bp: f64,
    /// Change to the usage fee on the drawn balance, in basis points per
    /// annum. Defaults to `0.0`.
    #[serde(default)]
    pub usage_delta_bp: f64,
    /// Change to the facility fee on the total commitment, in basis points
    /// per annum. Defaults to `0.0`.
    #[serde(default)]
    pub facility_delta_bp: f64,
}

/// A dated fixed fee under a facility: amendment, waiver, extension or
/// consent fees the borrower pays on a known date.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ScheduledFee {
    /// Payment date (strictly after the commitment date, on or before
    /// maturity).
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub date: Date,
    /// Fee amount in the facility currency (non-negative).
    pub amount: Money,
}

/// Upfront (arrangement or original-issue-discount) fee of a facility.
///
/// Paid by the borrower to the lender on the issue date. Enters the
/// present value only while the commitment date lies after the valuation
/// date, and the effective-interest-rate metrics always.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum UpfrontFee {
    /// Absolute amount in the facility currency.
    Amount(Money),
    /// Fraction of the opening commitment, as a decimal (`0.02` = 2%).
    FractionOfCommitment(f64),
}

impl UpfrontFee {
    /// Fee amount for a facility with the given opening commitment.
    ///
    /// # Arguments
    ///
    /// * `commitment` - Opening commitment the fractional form is applied to;
    ///   the absolute form ignores it.
    ///
    /// # Errors
    ///
    /// Returns an error when the fraction is non-finite or the fee is outside
    /// the Decimal range.
    pub fn amount(&self, commitment: Money) -> finstack_quant_core::Result<Money> {
        match self {
            Self::Amount(money) => Ok(*money),
            Self::FractionOfCommitment(fraction) => commitment.checked_mul_f64(*fraction),
        }
    }
}

/// Issuance or expiry of a letter of credit under a facility's LC sublimit.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LcEvent {
    /// Date the letter of credit is issued or expires (strictly after the
    /// simulation anchor, on or before maturity).
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub date: Date,
    /// Face amount issued or expiring, in the facility currency (positive).
    pub amount: Money,
    /// `true` for an issuance (LC outstanding rises), `false` for an expiry
    /// or cancellation.
    pub is_issue: bool,
}

/// Letter-of-credit sub-facility of a revolving credit facility.
///
/// Outstanding letters of credit reduce availability and the commitment-fee
/// base, count as usage for fee tiers, accrue an LC fee plus a fronting fee,
/// and are contingent exposure at default. LC usage is deterministic in both
/// pricing modes; a stochastic utilization process is capped at
/// `1 − LC(t) / C(t)`.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LetterOfCreditSpec {
    /// Maximum LC face outstanding at any time, in the facility currency.
    pub sublimit: Money,
    /// LC face outstanding at the simulation anchor, in the facility currency.
    pub outstanding: Money,
    /// Future issuances and expiries, replayed on top of `outstanding`.
    #[serde(default)]
    pub events: Vec<LcEvent>,
    /// LC fee on the outstanding face, in basis points per annum. `None`
    /// accrues the facility's floating margin (the market convention for
    /// standby letters of credit); a fixed-rate facility must supply it.
    #[serde(default)]
    pub fee_bp: Option<f64>,
    /// Fronting fee paid to the issuing bank on the outstanding face, in
    /// basis points per annum. Defaults to `0.0`.
    #[serde(default)]
    pub fronting_fee_bp: f64,
    /// Fraction of the outstanding face assumed drawn at default (credit
    /// conversion factor), as a decimal in `[0, 1]`; funded at par and
    /// recovered at the facility recovery rate. Defaults to `0.0`.
    #[serde(default)]
    pub leq: f64,
}

/// Commitment in force on `date`: the last of `steps` dated on or before it,
/// else `opening`.
pub(crate) fn commitment_in_force(steps: &[CommitmentStep], opening: Money, date: Date) -> Money {
    steps
        .iter()
        .rev()
        .find(|step| step.date <= date)
        .map_or(opening, |step| step.amount)
}

/// Settlement date of a loan quote on `as_of`: `settlement_days` business
/// days forward on `calendar_id`, or weekdays when no calendar is set.
///
/// # Errors
///
/// Returns an error when the settlement-day count exceeds the signed offset
/// range, the shifted date exceeds the calendar, or `calendar_id` names an
/// unknown calendar.
pub(crate) fn settlement_date(
    as_of: Date,
    settlement_days: u32,
    calendar_id: Option<&str>,
) -> finstack_quant_core::Result<Date> {
    use finstack_quant_core::dates::DateExt;

    if settlement_days == 0 {
        return Ok(as_of);
    }
    let settlement_days = i32::try_from(settlement_days).map_err(|_| {
        finstack_quant_core::Error::Validation("settlement days exceed supported range".into())
    })?;
    let cal_id = calendar_id.unwrap_or(finstack_quant_core::dates::WEEKENDS_ONLY_ID);
    let calendar = finstack_quant_core::dates::calendar_by_id_strict(cal_id)?;
    as_of.add_business_days(settlement_days, calendar)
}

/// Configure a [`finstack_quant_cashflows::builder::CashFlowBuilder`] coupon leg
/// from a fixed or floating [`finstack_quant_cashflows::builder::RateSpec`] and
/// cumulative margin-step deltas in basis points.
pub(crate) fn apply_rate_and_margin_steps(
    builder: &mut finstack_quant_cashflows::builder::CashFlowBuilder,
    rate: &finstack_quant_cashflows::builder::RateSpec,
    coupon_type: finstack_quant_cashflows::builder::CouponType,
    schedule: finstack_quant_cashflows::builder::ScheduleParams,
    base_delta_bp: Decimal,
    margin_deltas: std::collections::BTreeMap<Date, Decimal>,
) -> finstack_quant_core::Result<()> {
    use finstack_quant_cashflows::builder::{FloatingCouponSpec, RateSpec, StepUpCouponSpec};
    match rate {
        RateSpec::Fixed { rate } => {
            let initial_rate = *rate + base_delta_bp / Decimal::from(10_000);
            let mut running_rate = initial_rate;
            let mut step_schedule = Vec::with_capacity(margin_deltas.len());
            for (date, delta_bp) in margin_deltas {
                running_rate += delta_bp / Decimal::from(10_000);
                step_schedule.push((date, running_rate));
            }
            let _ = builder.step_up_cf(StepUpCouponSpec {
                coupon_type,
                initial_rate,
                step_schedule,
                schedule,
            })?;
        }
        RateSpec::Floating(spec) => {
            // LSTA convention: a margin change takes effect from the start of
            // the next interest period on or after its effective date, never
            // mid-period. The coupon grid itself does not move.
            let base_spread = spec.spread_bp + base_delta_bp;
            let mut running = base_spread;
            let steps: Vec<(Date, Decimal)> = margin_deltas
                .into_iter()
                .map(|(date, delta_bp)| {
                    running += delta_bp;
                    (date, running)
                })
                .collect();
            let mut rate_spec = spec.clone();
            rate_spec.spread_bp = base_spread;
            let _ = builder.floating_step_cf(
                FloatingCouponSpec {
                    coupon_type,
                    rate_spec,
                    schedule,
                },
                steps,
            )?;
        }
    }
    Ok(())
}

/// Resolve loan-owned coupon or reset starts against the original contractual horizon.
pub(crate) fn loan_period_starts(
    schedule: &finstack_quant_cashflows::builder::ScheduleParams,
    cadence: finstack_quant_core::dates::Tenor,
    issue: Date,
    maturity: Date,
) -> finstack_quant_core::Result<Vec<Date>> {
    use finstack_quant_cashflows::builder::{BuildPeriodsParams, build_periods};
    let mut params =
        BuildPeriodsParams::from_schedule(schedule, issue, maturity, None, None, Some(true));
    params.frequency = cadence;
    Ok(build_periods(params)?
        .into_iter()
        .map(|period| period.get_accrual_start())
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::currency::Currency;

    #[test]
    fn upfront_fee_fraction_scales_with_the_commitment() {
        let commitment = Money::new(50_000_000.0, Currency::USD).expect("money");
        let pct = UpfrontFee::FractionOfCommitment(0.02)
            .amount(commitment)
            .expect("fee");
        assert!((pct.amount() - 1_000_000.0).abs() < 1e-9);
        let abs = UpfrontFee::Amount(Money::new(250_000.0, Currency::USD).expect("money"))
            .amount(commitment)
            .expect("fee");
        assert!((abs.amount() - 250_000.0).abs() < 1e-9);
    }

    #[test]
    fn upfront_fee_wire_shape_is_tagged_snake_case() {
        let json = serde_json::to_value(UpfrontFee::FractionOfCommitment(0.02)).expect("json");
        assert_eq!(json, serde_json::json!({"fraction_of_commitment": 0.02}));
    }

    #[test]
    // schema-rejection-test
    fn retired_pct_of_commitment_key_is_rejected() {
        serde_json::from_value::<UpfrontFee>(serde_json::json!({"pct_of_commitment": 0.02}))
            .expect_err("pct_of_commitment is retired");
    }
}
