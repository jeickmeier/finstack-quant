//! Term loan instrument type and core specifications.
//!
//! This module defines the [`TermLoan`] instrument type and its associated specifications
//! including rate types and trait implementations.
//!
//! # Overview
//!
//! The [`TermLoan`] type represents a fully-validated term loan instrument with:
//! - Fixed or floating rate specifications
//! - Optional DDTL (delayed-draw) features
//! - Covenant-driven events
//! - Amortization schedules
//! - Call schedules
//!
//! # Quick Example
//!
//! ```rust
//! use finstack_quant_valuations_fixed_income::term_loan::TermLoan;
//! use finstack_quant_core::currency::Currency;
//! use finstack_quant_core::money::Money;
//! use finstack_quant_core::dates::*;
//! use finstack_quant_core::types::{InstrumentId, CurveId};
//! use time::Month;
//!
//! # fn example() -> Result<(), Box<dyn std::error::Error>> {
//! // Create a simple example term loan
//! let loan = TermLoan::example().unwrap();
//!
//! assert_eq!(loan.currency, Currency::USD);
//! assert_eq!(loan.notional_limit, Money::from((10_000_000_i64, Currency::USD)));
//! # Ok(())
//! # }
//! ```
//!
//! # See Also
//!
//! - [`RateSpec`] for rate type definitions
//! - [`super`] module for the term-loan specification types

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DayCount, StubKind, Tenor, calendar_by_id_strict,
};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, InstrumentId};
use rust_decimal::Decimal;

use super::spec::{DdtlSpec, LoanCallSchedule, TermLoanCovenantEvents};
use crate::loan_terms::OidEirSpec;
use crate::loan_terms::UpfrontFee;
use finstack_quant_cashflows::builder::{
    AmortizationSpec, CouponType, FloatingRateSpec, PrepaymentApplicationOrder, RateSpec,
};
use finstack_quant_core::types::Attributes;
use finstack_quant_valuations_core::impl_instrument_base;
use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;

fn default_settlement_days() -> u32 {
    2
}

/// Term loan instrument with covenant and DDTL support.
///
/// Represents a fully-validated institutional term loan with support for:
/// - Fixed or floating interest rates
/// - Delayed-draw term loan (DDTL) features
/// - Payment-in-kind (PIK) interest
/// - Flexible amortization schedules
/// - Covenant-driven events (margin step-ups, cash sweeps, PIK toggles)
/// - Original issue discount (OID) handling
/// - Borrower call schedules
///
/// # Construction
///
/// Build with [`TermLoan::builder()`]; `build()` validates the complete
/// contract (dates, currencies, DDTL draws against the commitment in force,
/// covenant and call schedules):
///
/// ```
/// use finstack_quant_valuations_fixed_income::term_loan::TermLoan;
///
/// let loan = TermLoan::example()?;
/// loan.validate()?;
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # Cashflow Generation
///
/// Uses the [`CashflowProvider`](finstack_quant_cashflows::CashflowProvider) trait:
/// - `dated_cashflows()` returns signed canonical schedule flows (coupons, amortization, redemptions)
/// - `cashflow_schedule()` returns the signed canonical schedule with `CFKind` metadata
///
/// # Pricing
///
/// Implements [`Instrument::value()`](finstack_quant_valuations_core::instruments::Instrument::value)
/// using deterministic cashflow discounting. PIK interest is capitalized and excluded from PV.
///
/// # Invariants
///
/// - `issue < maturity`
/// - `notional_limit.currency() == currency`
/// - All monetary amounts are in the same currency
/// - Amortization does not exceed outstanding principal
///
/// # Thread Safety
///
/// This type is `Send + Sync` as all fields are thread-safe.
#[derive(
    Clone,
    Debug,
    finstack_quant_valuations_macros::FinancialBuilder,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(deny_unknown_fields, remote = "Self")]
pub struct TermLoan {
    /// Unique instrument identifier
    pub id: InstrumentId,

    /// Currency for all cashflows
    pub currency: Currency,

    /// Maximum commitment / notional limit
    pub notional_limit: Money,

    /// Issue (effective) date
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub issue_date: Date,

    /// Maturity date
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub maturity: Date,

    /// Rate specification (fixed or floating)
    pub rate: RateSpec,

    /// Payment frequency for coupons and fees. Simple term resets may be more
    /// frequent, with their interest settling together on the payment date.
    pub frequency: Tenor,

    /// Separate earning cadence for term coupons settling on each payment date.
    /// Omit for one observation per payment period.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reset_frequency: Option<Tenor>,

    /// Quote compounding of the discount margin, z-spread and OAS (pricing,
    /// quote inversion and CS01), stated independently of `frequency`.
    /// Required: there is no default.
    pub quote_compounding: finstack_quant_core::math::Compounding,

    /// Day count convention
    pub day_count: DayCount,

    /// Annual basis of this loan's yield quotes (yield to maturity, call and
    /// worst) and of its effective-interest-rate accretion, separate from the
    /// coupon accrual `day_count`. Required: there is no default basis.
    pub yield_basis: finstack_quant_valuations_core::metrics::returns::YieldBasis,

    /// Business day convention
    pub business_day_convention: BusinessDayConvention,

    /// Optional calendar id for adjustments
    pub calendar_id: Option<finstack_quant_core::types::CalendarId>,

    /// Stub rule
    #[builder(default = StubKind::ShortFront)]
    #[serde(default = "finstack_quant_core::wire::stub_short_front")]
    pub stub: StubKind,

    /// Discount curve identifier
    pub discount_curve_id: CurveId,

    /// Optional credit curve identifier (explicit opt-in only; no fallback to `discount_curve_id`)
    pub credit_curve_id: Option<CurveId>,

    /// Scheduled principal amortization (the shared cashflows
    /// `AmortizationSpec`). All variants are supported; original-balance rules
    /// (`LinearTo`, `PercentOfOriginalPerPeriod`, `WeightedSchedule`) and
    /// `LinearBetween` / `LevelPayment` apply per funded draw.
    pub amortization: AmortizationSpec,

    /// Policy controlling how unscheduled prepayments (cash sweeps, proceeds
    /// sweeps, or external waterfall postings) reduce future scheduled
    /// amortization installments. Defaults to
    /// [`PrepaymentApplicationOrder::InverseOrder`].
    #[builder(default)]
    #[serde(
        default,
        skip_serializing_if = "PrepaymentApplicationOrder::is_inverse_order"
    )]
    pub prepayment_application_order: PrepaymentApplicationOrder,

    /// Coupon split type (Cash/PIK/Split)
    #[builder(default = CouponType::Cash)]
    #[serde(default = "default_coupon_type")]
    pub coupon_type: CouponType,

    /// Upfront (arrangement or OID) fee paid on `issue_date`, as an amount or
    /// a fraction of the commitment (the DDTL `commitment`, else
    /// `notional_limit`).
    pub upfront_fee: Option<UpfrontFee>,

    /// Optional DDTL parameters; None => plain term loan
    pub ddtl: Option<DdtlSpec>,

    /// Optional covenant spec
    pub covenants: Option<TermLoanCovenantEvents>,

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

    /// Optional EIR amortization settings for reporting schedules
    pub oid_eir: Option<OidEirSpec>,

    /// Optional call schedule (borrower callability)
    pub call_schedule: Option<LoanCallSchedule>,

    /// Settlement days (T+n) used as the valuation/accrued anchor. Default is 2.
    ///
    /// Note: the LSTA target settlement for par/near-par secondary loan trades
    /// is T+7 (with delayed compensation beyond T+7, and T+20 for distressed).
    /// The T+2 default here is a pricing-anchor choice, not an LSTA
    /// convention; set `settlement_days: 7` to anchor at the LSTA par-trade
    /// target.
    #[builder(default = 2)]
    #[serde(default = "default_settlement_days")]
    pub settlement_days: u32,

    /// Attributes for tagging and scenarios
    #[builder(default)]
    #[serde(default)]
    pub attributes: Attributes,

    /// Spread, as a decimal, at which the tree's default model reproduces the
    /// loan's quote. Risk calculations set it on their own copy of the loan, in
    /// place of the quote, and hold it while curves move. It is not a term of
    /// the loan and never appears in its JSON.
    #[builder(skip)]
    #[serde(skip)]
    #[schemars(skip)]
    pub(crate) curve_fit_spread: Option<f64>,
}

fn default_coupon_type() -> CouponType {
    CouponType::Cash
}

finstack_quant_valuations_core::validate_on_deserialize!(TermLoan);

impl TermLoan {
    /// Validate the complete loan contract, including DDTL and event schedules.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        let context = format!("Term loan '{}'", self.id.as_str());
        self.instrument_pricing_overrides.validate()?;
        if self.issue_date >= self.maturity {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{context} issue_date must precede maturity"
            )));
        }
        self.validate_money(self.notional_limit, "notional_limit", true)?;
        if self.discount_curve_id.as_str().trim().is_empty()
            || self
                .credit_curve_id
                .as_ref()
                .is_some_and(|id| id.as_str().trim().is_empty())
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{context} curve identifiers cannot be empty"
            )));
        }
        if let Some(calendar_id) = self.calendar_id.as_deref() {
            calendar_by_id_strict(calendar_id)?;
        }
        if self.reset_frequency.is_some()
            && !matches!(&self.rate, RateSpec::Floating(spec) if !spec.compounding.is_overnight())
        {
            return Err(finstack_quant_core::Error::Validation(
                "TermLoan reset_frequency applies only to term-index coupons".into(),
            ));
        }
        if let RateSpec::Floating(rate) = &self.rate {
            rate.validate()?;
            rate.validate_currency(self.notional_limit.currency())?;
        }
        self.coupon_type.validate()?;
        match &self.upfront_fee {
            Some(UpfrontFee::Amount(fee)) => self.validate_money(*fee, "upfront_fee", false)?,
            Some(UpfrontFee::FractionOfCommitment(fraction))
                if !(fraction.is_finite() && (0.0..=1.0).contains(fraction)) =>
            {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "{context} upfront_fee.fraction_of_commitment must be in [0, 1]"
                )));
            }
            _ => {}
        }
        self.validate_amortization(&context)?;
        if let Some(ddtl) = &self.ddtl {
            self.validate_ddtl(ddtl, &context)?;
        }
        let calendar_id = self
            .calendar_id
            .as_deref()
            .unwrap_or(finstack_quant_core::dates::WEEKENDS_ONLY_ID);
        let periods = finstack_quant_cashflows::builder::build_periods(
            finstack_quant_cashflows::builder::BuildPeriodsParams {
                start: self.issue_date,
                end: self.maturity,
                frequency: self.frequency,
                stub: self.stub,
                business_day_convention: self.business_day_convention,
                calendar_id: Some(calendar_id),
                grid: finstack_quant_core::dates::GridMode::Natural,
                day_count: self.day_count,
                payment_lag_days: 0,
                end_is_termination_date: Some(true),
                fixing_calendar_id: None,
                reset_lag_days: None,
                adjust_accrual_dates: false,
            },
        )?;
        if periods.is_empty() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{context} must generate at least one payment period"
            )));
        }
        let accrual_starts: Vec<Date> = periods.iter().map(|p| p.get_accrual_start()).collect();
        if let Some(covenants) = &self.covenants {
            self.validate_covenants(covenants, &accrual_starts, &context)?;
        }
        if let Some(schedule) = &self.call_schedule {
            schedule.validate()?;
            if schedule
                .calls
                .iter()
                .any(|call| call.date < self.issue_date || call.date >= self.maturity)
            {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "{context} call dates must lie in [issue, maturity)"
                )));
            }
        }
        Ok(())
    }

    fn validate_money(
        &self,
        money: Money,
        field: &str,
        strictly_positive: bool,
    ) -> finstack_quant_core::Result<()> {
        let amount = money.amount_decimal();
        if money.currency() != self.currency
            || (strictly_positive && amount <= Decimal::ZERO)
            || (!strictly_positive && amount < Decimal::ZERO)
        {
            let sign = if strictly_positive {
                "positive"
            } else {
                "non-negative"
            };
            return Err(finstack_quant_core::Error::Validation(format!(
                "Term loan '{}' {field} must be {sign}, finite, and denominated in {}",
                self.id.as_str(),
                self.currency
            )));
        }
        Ok(())
    }

    fn validate_amortization(&self, context: &str) -> finstack_quant_core::Result<()> {
        match &self.amortization {
            AmortizationSpec::None => {}
            AmortizationSpec::LinearTo { final_notional } => {
                self.validate_money(*final_notional, "linear_to final_notional", false)?;
                if final_notional.amount_decimal() > self.notional_limit.amount_decimal() {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "{context} linear_to final_notional cannot exceed notional_limit"
                    )));
                }
            }
            AmortizationSpec::StepRemaining { schedule } => {
                let mut prior_remaining = self.notional_limit.amount_decimal();
                for (date, remaining) in schedule {
                    if *date <= self.issue_date || *date > self.maturity {
                        return Err(finstack_quant_core::Error::Validation(format!(
                            "{context} step_remaining dates must lie in (issue, maturity]"
                        )));
                    }
                    self.validate_money(*remaining, "step_remaining target", false)?;
                    let target = remaining.amount_decimal();
                    if target > self.notional_limit.amount_decimal() {
                        return Err(finstack_quant_core::Error::Validation(format!(
                            "{context} step_remaining target cannot exceed notional_limit"
                        )));
                    }
                    if target > prior_remaining {
                        return Err(finstack_quant_core::Error::Validation(format!(
                            "{context} step_remaining target balances must be non-increasing"
                        )));
                    }
                    prior_remaining = target;
                }
                if schedule.windows(2).any(|w| w[0].0 >= w[1].0) {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "{context} step_remaining dates must be strictly increasing"
                    )));
                }
            }
            AmortizationSpec::LinearBetween { start, end } => {
                if *start < self.issue_date || *start >= *end || *end > self.maturity {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "{context} linear amortization dates must lie in loan life and be ordered"
                    )));
                }
            }
            AmortizationSpec::PercentOfRemainingPerPeriod { fraction }
            | AmortizationSpec::PercentOfOriginalPerPeriod { fraction } => {
                if !(Decimal::ZERO..=Decimal::ONE).contains(fraction) {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "{context} amortization fraction must be a decimal in [0, 1]"
                    )));
                }
            }
            AmortizationSpec::CustomPrincipal { items } | AmortizationSpec::Sculpted { items } => {
                let custom = matches!(self.amortization, AmortizationSpec::CustomPrincipal { .. });
                let mut remaining = if self.ddtl.is_some() {
                    Money::from((0_i64, self.currency))
                } else {
                    self.notional_limit
                };
                let mut draw_cursor = 0usize;
                let mut sorted_draws: Vec<(Date, Money)> = self
                    .ddtl
                    .as_ref()
                    .map(|ddtl| ddtl.draws.iter().map(|d| (d.date, d.amount)).collect())
                    .unwrap_or_default();
                sorted_draws.sort_by_key(|(d, _)| *d);
                for (date, amount) in items {
                    if *date <= self.issue_date || *date > self.maturity {
                        return Err(finstack_quant_core::Error::Validation(format!(
                            "{context} dated amortization must lie in (issue, maturity]"
                        )));
                    }
                    if custom {
                        self.validate_money(*amount, "custom amortization", true)?;
                    }
                    while draw_cursor < sorted_draws.len() && sorted_draws[draw_cursor].0 <= *date {
                        remaining = remaining.checked_sum_exact([sorted_draws[draw_cursor].1])?;
                        draw_cursor += 1;
                    }
                    // A signed sculpted installment can capitalize unpaid interest.
                    // Later repayments may use that principal, never future PIK.
                    remaining = remaining.checked_sum_exact([amount.checked_neg()])?;
                    if remaining.amount_decimal() < Decimal::ZERO {
                        return Err(finstack_quant_core::Error::Validation(format!(
                            "{context} amortization cannot exceed funded principal on {date}"
                        )));
                    }
                }
                if items.windows(2).any(|items| items[0].0 >= items[1].0) {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "{context} amortization dates must be strictly ordered"
                    )));
                }
            }
            AmortizationSpec::LevelPayment {
                start,
                end,
                final_notional,
                amortization_periods,
                reset_policy: _,
            } => {
                if let Some(s) = start
                    && (*s < self.issue_date || *s >= self.maturity)
                {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "{context} level_payment start must lie in [issue, maturity)"
                    )));
                }
                if let Some(e) = end
                    && (*e <= self.issue_date || *e > self.maturity)
                {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "{context} level_payment end must lie in (issue, maturity]"
                    )));
                }
                if let (Some(s), Some(e)) = (start, end)
                    && s >= e
                {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "{context} level_payment start must precede end"
                    )));
                }
                if final_notional.is_some() && amortization_periods.is_some() {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "{context} level_payment cannot set both final_notional and amortization_periods"
                    )));
                }
                if let Some(periods) = amortization_periods
                    && *periods == 0
                {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "{context} level_payment amortization_periods must be strictly positive"
                    )));
                }
                if let Some(target) = final_notional {
                    self.validate_money(*target, "level_payment final_notional", false)?;
                    if target.amount_decimal() > self.notional_limit.amount_decimal() {
                        return Err(finstack_quant_core::Error::Validation(format!(
                            "{context} level_payment final_notional cannot exceed notional_limit"
                        )));
                    }
                }
            }
            AmortizationSpec::WeightedSchedule {
                start,
                end,
                weights,
                final_notional,
            } => {
                if let Some(s) = start
                    && (*s < self.issue_date || *s >= self.maturity)
                {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "{context} weighted_schedule start must lie in [issue, maturity)"
                    )));
                }
                if let Some(e) = end
                    && (*e <= self.issue_date || *e > self.maturity)
                {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "{context} weighted_schedule end must lie in (issue, maturity]"
                    )));
                }
                if let (Some(s), Some(e)) = (start, end)
                    && s >= e
                {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "{context} weighted_schedule start must precede end"
                    )));
                }
                if weights.is_empty()
                    || weights.iter().any(|w| !w.is_finite() || *w < 0.0)
                    || weights.iter().sum::<f64>() <= 0.0
                {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "{context} weighted_schedule weights must be non-empty, finite, non-negative with positive sum"
                    )));
                }
                if let Some(target) = final_notional {
                    self.validate_money(*target, "weighted_schedule final_notional", false)?;
                    if target.amount_decimal() > self.notional_limit.amount_decimal() {
                        return Err(finstack_quant_core::Error::Validation(format!(
                            "{context} weighted_schedule final_notional cannot exceed notional_limit"
                        )));
                    }
                }
            }
        }
        Ok(())
    }

    fn validate_ddtl(&self, ddtl: &DdtlSpec, context: &str) -> finstack_quant_core::Result<()> {
        self.validate_money(ddtl.commitment, "ddtl.commitment", true)?;
        ddtl.validate()?;
        if self.notional_limit.amount_decimal() > ddtl.commitment.amount_decimal() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{context} notional_limit cannot exceed ddtl.commitment"
            )));
        }
        if ddtl.availability_start < self.issue_date || ddtl.availability_end > self.maturity {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{context} DDTL availability must lie inside the loan life"
            )));
        }
        let mut cumulative_draws = Money::zero(self.currency);
        for draw in &ddtl.draws {
            if draw.date < ddtl.availability_start || draw.date > ddtl.availability_end {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "{context} DDTL draws must lie inside the availability window"
                )));
            }
            self.validate_money(draw.amount, "DDTL draw", true)?;
            cumulative_draws = cumulative_draws.checked_sum_exact([draw.amount])?;
            let effective_limit = ddtl.limit_in_force_at(draw.date).amount_decimal();
            if cumulative_draws.amount_decimal() > effective_limit {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "{context} cumulative DDTL draws exceed the effective commitment"
                )));
            }
        }
        if ddtl
            .draws
            .windows(2)
            .any(|draws| draws[0].date >= draws[1].date)
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{context} DDTL draw dates must be strictly increasing"
            )));
        }
        let mut prior_limit = ddtl.commitment.amount_decimal();
        for step in &ddtl.commitment_steps {
            if step.date < ddtl.availability_start || step.date > ddtl.availability_end {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "{context} ddtl.commitment_steps dates must lie inside the availability window"
                )));
            }
            self.validate_money(step.amount, "ddtl.commitment_steps amount", false)?;
            if step.amount.amount_decimal() > prior_limit {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "{context} ddtl.commitment_steps amounts cannot increase"
                )));
            }
            if !step.reduction_fee_bp.is_zero() {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "{context} ddtl.commitment_steps carry no reduction fee; reduction_fee_bp must be 0"
                )));
            }
            prior_limit = step.amount.amount_decimal();
        }
        if ddtl
            .commitment_steps
            .windows(2)
            .any(|steps| steps[0].date >= steps[1].date)
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{context} ddtl.commitment_steps dates must be strictly increasing"
            )));
        }
        match &ddtl.oid_policy {
            Some(
                super::spec::OidPolicy::WithheldBp(bp) | super::spec::OidPolicy::SeparateBp(bp),
            ) if *bp < Decimal::ZERO || *bp > Decimal::from(10_000) => {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "{context} ddtl.oid_policy basis points must be in [0, 10000]"
                )));
            }
            Some(
                super::spec::OidPolicy::WithheldAmount(amount)
                | super::spec::OidPolicy::SeparateAmount(amount),
            ) => {
                self.validate_money(*amount, "DDTL OID amount", false)?;
                finstack_quant_core::validation::validate_money_currency(
                    *amount,
                    ddtl.commitment.currency(),
                    "DDTL OID amount currency must match ddtl.commitment",
                )?;
                if amount.amount_decimal() > ddtl.commitment.amount_decimal() {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "{context} DDTL OID amount cannot exceed ddtl.commitment"
                    )));
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn validate_covenants(
        &self,
        covenants: &TermLoanCovenantEvents,
        accrual_starts: &[Date],
        context: &str,
    ) -> finstack_quant_core::Result<()> {
        for step in &covenants.margin_steps {
            if step.date < self.issue_date
                || step.date > self.maturity
                || step.delta_bp < Decimal::ZERO
            {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "{context} covenants.margin_steps must be non-negative and inside the loan life"
                )));
            }
            if !accrual_starts.contains(&step.date) {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "{context} covenants.margin_steps date {} must match an original coupon period start",
                    step.date
                )));
            }
        }
        for toggle in &covenants.pik_toggles {
            if toggle.date < self.issue_date || toggle.date > self.maturity {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "{context} PIK toggles must lie inside the loan life"
                )));
            }
        }
        for sweep in &covenants.cash_sweeps {
            if sweep.date <= self.issue_date || sweep.date > self.maturity {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "{context} cash sweeps must lie in (issue, maturity]"
                )));
            }
            self.validate_money(sweep.amount, "cash sweep", true)?;
        }
        if covenants
            .draw_stop_dates
            .iter()
            .any(|date| *date < self.issue_date || *date > self.maturity)
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{context} draw-stop dates must lie inside the loan life"
            )));
        }
        if covenants
            .margin_steps
            .windows(2)
            .any(|events| events[0].date >= events[1].date)
            || covenants
                .pik_toggles
                .windows(2)
                .any(|events| events[0].date >= events[1].date)
            || covenants
                .cash_sweeps
                .windows(2)
                .any(|events| events[0].date >= events[1].date)
            || covenants
                .draw_stop_dates
                .windows(2)
                .any(|dates| dates[0] >= dates[1])
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{context} covenant event dates must be strictly increasing within each schedule"
            )));
        }
        let mut seen_sources = std::collections::BTreeSet::new();
        for rule in &covenants.proceeds_rules {
            if !seen_sources.insert(rule.source) {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "{context} covenants.proceeds_rules contains duplicate rule for {:?}",
                    rule.source
                )));
            }
            rule.validate(Some(self.currency))?;
        }
        for (idx, event) in covenants.proceeds_events.iter().enumerate() {
            if event.date <= self.issue_date || event.date > self.maturity {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "{context} covenants.proceeds_events[{idx}] dated {} must lie in (issue_date, maturity]",
                    event.date
                )));
            }
            self.validate_money(event.net_proceeds, "proceeds_events net_proceeds", false)?;
            if let Some(reinvested) = event.reinvested_amount {
                self.validate_money(reinvested, "proceeds_events reinvested_amount", false)?;
            }
            let Some(rule) = covenants
                .proceeds_rules
                .iter()
                .find(|r| r.source == event.source)
            else {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "{context} covenants.proceeds_events[{idx}] references {:?} with no matching entry in proceeds_rules",
                    event.source
                )));
            };
            let _ = rule.compute_sweep_amount(event.net_proceeds, event.reinvested_amount)?;
            let _ = rule.due_date(event.date)?;
        }
        Ok(())
    }

    /// Create a canonical example term loan for testing and documentation.
    ///
    /// Generates a 5-year USD term loan with:
    /// - $10M notional
    /// - 6% fixed rate
    /// - Quarterly payments
    /// - 2.5% per-period amortization
    /// - Act/360 day count
    ///
    /// # Examples
    ///
    /// ```rust
    /// use finstack_quant_valuations_fixed_income::term_loan::TermLoan;
    /// use finstack_quant_core::currency::Currency;
    ///
    /// let loan = TermLoan::example().unwrap();
    /// assert_eq!(loan.currency, Currency::USD);
    /// assert_eq!(loan.notional_limit.amount(), 10_000_000.0);
    /// ```
    pub fn example() -> finstack_quant_core::Result<Self> {
        use finstack_quant_core::dates::BusinessDayConvention;
        use finstack_quant_core::dates::StubKind;
        use time::macros::date;
        TermLoan::builder()
            .id(InstrumentId::new("TERM-LOAN-USD-5Y"))
            .currency(Currency::USD)
            .notional_limit(Money::from((10_000_000_i64, Currency::USD)))
            .issue_date(date!(2024 - 01 - 01))
            .maturity(date!(2029 - 01 - 01))
            .rate(RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(6, 2),
            })
            .frequency(Tenor::quarterly())
            .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
            .day_count(DayCount::Act360)
            .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
            .business_day_convention(BusinessDayConvention::ModifiedFollowing)
            .calendar_id_opt(None)
            .stub(StubKind::None)
            .discount_curve_id(CurveId::new("USD-OIS"))
            .credit_curve_id_opt(None)
            .amortization(AmortizationSpec::PercentOfRemainingPerPeriod {
                fraction: Decimal::new(25, 3),
            })
            .coupon_type(finstack_quant_cashflows::builder::CouponType::Cash)
            .upfront_fee_opt(None)
            .ddtl_opt(None)
            .covenants_opt(None)
            .instrument_pricing_overrides(InstrumentPricingOverrides::default())
            .oid_eir_opt(None)
            .call_schedule_opt(None)
            .attributes(Attributes::new())
            .build()
    }

    /// Create an example floating-rate term loan with delayed-draw for testing and documentation.
    ///
    /// Returns a 7-year USD leveraged term loan with:
    /// - $20M DDTL commitment, SOFR + 400bps
    /// - Quarterly payments, Act/360
    /// - 12-month draw availability
    /// - 1% per-period amortization (of original notional)
    /// - 0% SOFR floor
    pub fn example_floating_with_ddtl() -> finstack_quant_core::Result<Self> {
        use finstack_quant_core::dates::BusinessDayConvention;
        use finstack_quant_core::dates::StubKind;
        use time::macros::date;

        let floating_rate = FloatingRateSpec {
            index_id: "USD-SOFR-3M".into(),
            forward_curve_id: Some(CurveId::new("USD-SOFR-3M")),
            spread_bp: Decimal::new(400, 0),
            gearing: Decimal::ONE,
            gearing_includes_spread: true,
            index_floor_bp: Some(Decimal::ZERO),
            all_in_floor_bp: None,
            all_in_cap_bp: None,
            index_cap_bp: None,
            overnight_index_constraints: None,
            reset_lag_days: 2,
            fixing_calendar_id: None,
            compounding: finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
            overnight_basis: None,
            index_day_count: None,
        };

        let ddtl = DdtlSpec {
            commitment: Money::from((20_000_000_i64, Currency::USD)),
            availability_start: date!(2024 - 01 - 15),
            availability_end: date!(2025 - 01 - 15),
            draws: vec![
                crate::loan_terms::DrawEvent {
                    date: date!(2024 - 04 - 15),
                    amount: Money::from((10_000_000_i64, Currency::USD)),
                },
                crate::loan_terms::DrawEvent {
                    date: date!(2024 - 07 - 15),
                    amount: Money::from((5_000_000_i64, Currency::USD)),
                },
            ],
            commitment_steps: vec![crate::loan_terms::CommitmentStep {
                date: date!(2024 - 10 - 15),
                amount: Money::from((15_000_000_i64, Currency::USD)),
                reduction_fee_bp: Decimal::ZERO,
            }],
            usage_fee_bp: Decimal::from(25),
            commitment_fee_bp: Decimal::from(50),
            fee_base: super::spec::CommitmentFeeBase::Undrawn,
            oid_policy: None,
        };

        TermLoan::builder()
            .id(InstrumentId::new("TL-FLOAT-DDTL-7Y"))
            .currency(Currency::USD)
            .notional_limit(Money::from((20_000_000_i64, Currency::USD)))
            .issue_date(date!(2024 - 01 - 15))
            .maturity(date!(2031 - 01 - 15))
            .rate(RateSpec::Floating(floating_rate))
            .frequency(Tenor::quarterly())
            .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
            .day_count(DayCount::Act360)
            .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
            .business_day_convention(BusinessDayConvention::ModifiedFollowing)
            .calendar_id_opt(None)
            .stub(StubKind::ShortFront)
            .discount_curve_id(CurveId::new("USD-OIS"))
            .credit_curve_id_opt(None)
            .amortization(AmortizationSpec::PercentOfOriginalPerPeriod {
                fraction: Decimal::new(1, 2),
            })
            .coupon_type(CouponType::Cash)
            .upfront_fee_opt(None)
            .ddtl_opt(Some(ddtl))
            .covenants_opt(None)
            .instrument_pricing_overrides(InstrumentPricingOverrides::default())
            .oid_eir_opt(None)
            .call_schedule_opt(None)
            .attributes(Attributes::new())
            .build()
    }

    /// Callable investment-grade term loan with make-whole and hard call schedule.
    ///
    /// $30M fixed 4.5%, 7Y, with:
    /// - Make-whole call at T+50bp for years 1-3
    /// - Soft call at 102% for years 3-5
    /// - Hard call at par from year 5
    pub fn example_callable() -> finstack_quant_core::Result<Self> {
        use finstack_quant_core::dates::BusinessDayConvention;
        use finstack_quant_core::dates::StubKind;
        use time::macros::date;

        let call_schedule = LoanCallSchedule {
            calls: vec![
                super::spec::LoanCall {
                    date: date!(2025 - 01 - 15),
                    price_pct_of_par: 100.0,
                    call_type: super::spec::LoanCallType::MakeWhole(crate::bond::MakeWholeSpec {
                        reference_curve_id: CurveId::new("USD-OIS"),
                        spread_bp: 50.0,
                    }),
                },
                super::spec::LoanCall {
                    date: date!(2027 - 01 - 15),
                    price_pct_of_par: 102.0,
                    call_type: super::spec::LoanCallType::Soft,
                },
                super::spec::LoanCall {
                    date: date!(2029 - 01 - 15),
                    price_pct_of_par: 100.0,
                    call_type: super::spec::LoanCallType::Hard,
                },
            ],
        };

        TermLoan::builder()
            .id(InstrumentId::new("TL-CALLABLE-IG-7Y"))
            .currency(Currency::USD)
            .notional_limit(Money::from((30_000_000_i64, Currency::USD)))
            .issue_date(date!(2024 - 01 - 15))
            .maturity(date!(2031 - 01 - 15))
            .rate(RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(45, 3),
            })
            .frequency(Tenor::semi_annual())
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .day_count(DayCount::Thirty360)
            .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act365F)
            .business_day_convention(BusinessDayConvention::ModifiedFollowing)
            .calendar_id_opt(None)
            .stub(StubKind::None)
            .discount_curve_id(CurveId::new("USD-OIS"))
            .credit_curve_id_opt(Some(CurveId::new("USD-CREDIT-IG")))
            .amortization(AmortizationSpec::None)
            .coupon_type(CouponType::Cash)
            .upfront_fee_opt(None)
            .ddtl_opt(None)
            .covenants_opt(None)
            .instrument_pricing_overrides(InstrumentPricingOverrides {
                model_config:
                    finstack_quant_valuations_core::instruments::pricing_overrides::ModelConfig {
                        substeps_per_day: Some(1),
                        ..Default::default()
                    },
                ..Default::default()
            })
            .oid_eir_opt(None)
            .call_schedule_opt(Some(call_schedule))
            .settlement_days(2)
            .attributes(Attributes::new())
            .build()
    }

    /// Resolve settlement date from `as_of` using business-day conventions when available.
    ///
    /// If `calendar_id` is set, settlement days are treated as business days on that calendar.
    /// Otherwise, a weekends-only weekday roll is used as default behavior.
    ///
    /// # Arguments
    ///
    /// * `as_of` - Valuation date from which the nonnegative settlement-day lag is counted.
    ///
    /// # Errors
    ///
    /// Returns an error if the settlement-day count exceeds the signed offset range,
    /// the shifted date exceeds the calendar, or the calendar cannot be resolved.
    pub fn settlement_date(&self, as_of: Date) -> finstack_quant_core::Result<Date> {
        crate::loan_terms::settlement_date(as_of, self.settlement_days, self.calendar_id.as_deref())
    }
}

impl finstack_quant_valuations_core::instruments::Instrument for TermLoan {
    fn metric_basis(
        &self,
        registry: &finstack_quant_valuations_core::metrics::MetricRegistry,
        id: &finstack_quant_valuations_core::metrics::MetricId,
    ) -> Option<finstack_quant_valuations_core::metrics::MetricBasis> {
        use finstack_quant_valuations_core::metrics::{MetricId, ShockBasis};
        use finstack_quant_valuations_core::pricer::ModelKey;

        let mut basis = registry.declared_basis(id, self.key())?;
        if basis.shock == ShockBasis::ParSpread {
            if self.default_model() == ModelKey::Tree
                && self.credit_curve_id.is_none()
                && (id.base_str() == MetricId::Cs01.as_str()
                    || id.base_str() == MetricId::BucketedCs01.as_str())
            {
                return None;
            }
            basis.shock = self.credit_spread_basis(id);
        }
        Some(basis)
    }

    fn credit_spread_basis(
        &self,
        _id: &finstack_quant_valuations_core::metrics::MetricId,
    ) -> finstack_quant_valuations_core::metrics::ShockBasis {
        use finstack_quant_valuations_core::metrics::ShockBasis;
        let tree = self.default_model() == finstack_quant_valuations_core::pricer::ModelKey::Tree;
        if tree && self.credit_curve_id.is_some() {
            ShockBasis::ParSpread
        } else {
            ShockBasis::ZSpread
        }
    }

    fn applicable_metrics(
        &self,
        menu: &[finstack_quant_valuations_core::metrics::MetricId],
        registry: &finstack_quant_valuations_core::metrics::MetricRegistry,
    ) -> Vec<finstack_quant_valuations_core::metrics::MetricId> {
        use finstack_quant_valuations_core::metrics::MetricId;
        use finstack_quant_valuations_core::pricer::ModelKey;

        let mut metrics = registry.applicable_subset(menu, self.key());
        if self.default_model() == ModelKey::Tree && self.credit_curve_id.is_none() {
            metrics.retain(|metric| *metric != MetricId::Cs01 && *metric != MetricId::BucketedCs01);
        }
        metrics
    }

    fn includes_valuation_date_cashflows(&self) -> bool {
        false
    }
    fn cashflow_discount_curve(&self) -> Option<&finstack_quant_core::types::CurveId> {
        Some(&self.discount_curve_id)
    }

    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::TermLoan,
        crate::FIXED_INCOME
    );

    fn earned_cash_interest(
        &self,
        schedule: &finstack_quant_cashflows::builder::CashFlowSchedule,
        date: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<finstack_quant_core::money::Money> {
        crate::earned_interest::EarnedCoupons::cash(schedule, date, self.currency)
    }

    fn validate_invariants(&self) -> finstack_quant_core::Result<()> {
        self.validate()
    }

    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_valuations_core::instruments::MarketDependencies>
    {
        let mut deps = finstack_quant_valuations_core::instruments::MarketDependencies::new();
        deps.add_discount_curve(self.discount_curve_id.clone());
        if let Some(credit_curve_id) = &self.credit_curve_id {
            deps.add_credit_curve(credit_curve_id.clone());
        }
        if let Some(schedule) = &self.call_schedule {
            for call in &schedule.calls {
                if let super::spec::LoanCallType::MakeWhole(spec) = &call.call_type {
                    deps.add_discount_curve(spec.reference_curve_id.clone());
                }
            }
        }
        if let RateSpec::Floating(spec) = &self.rate {
            if let Some(id) = &spec.forward_curve_id {
                deps.add_forward_curve(id.clone());
            }
            deps.add_series_id(finstack_quant_core::market_data::fixings::fixing_series_id(
                spec.index_id.as_str(),
            ));
        }
        Ok(deps)
    }

    fn default_model(&self) -> finstack_quant_valuations_core::pricer::ModelKey {
        // A supplied hazard curve is part of the economic contract even for
        // non-callable loans. Route those loans through the rates+credit tree
        // so survival and recovery affect PV and credit sensitivities.
        if self.credit_curve_id.is_some() {
            return finstack_quant_valuations_core::pricer::ModelKey::Tree;
        }
        if self
            .call_schedule
            .as_ref()
            .is_some_and(|cs| !cs.calls.is_empty())
        {
            return finstack_quant_valuations_core::pricer::ModelKey::Tree;
        }
        finstack_quant_valuations_core::pricer::ModelKey::Discounting
    }

    fn base_value(
        &self,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<Money> {
        match self.default_model() {
            finstack_quant_valuations_core::pricer::ModelKey::Tree => {
                crate::term_loan::pricing::TermLoanTreePricer.price_callable(self, curves, as_of)
            }
            finstack_quant_valuations_core::pricer::ModelKey::Discounting => {
                crate::term_loan::pricing::TermLoanDiscountingPricer::price(self, curves, as_of)
            }
            model => Err(finstack_quant_core::Error::Validation(format!(
                "TermLoan '{}' has no pricer for model {model:?}",
                self.id
            ))),
        }
    }

    fn base_value_raw_with_currency(
        &self,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<(f64, Currency)> {
        match self.default_model() {
            finstack_quant_valuations_core::pricer::ModelKey::Tree => {
                crate::term_loan::pricing::TermLoanTreePricer
                    .price_callable_raw(self, curves, as_of)
            }
            finstack_quant_valuations_core::pricer::ModelKey::Discounting => {
                crate::term_loan::pricing::TermLoanDiscountingPricer::price_raw(self, curves, as_of)
            }
            model => Err(finstack_quant_core::Error::Validation(format!(
                "TermLoan '{}' has no pricer for model {model:?}",
                self.id
            ))),
        }
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}

impl finstack_quant_cashflows::CashflowScheduleSource for TermLoan {
    fn notional(&self) -> finstack_quant_core::Result<Option<finstack_quant_core::money::Money>> {
        Ok(Some(self.notional_limit))
    }

    fn raw_cashflow_schedule(
        &self,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        crate::term_loan::cashflows::generate_cashflows(self, curves, as_of)
    }
}

impl TermLoan {
    /// Compounding of the loan's OAS: `oas_quote_compounding` when set, else the
    /// loan's own `quote_compounding`.
    pub(crate) fn oas_compounding(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_core::math::Compounding> {
        self.instrument_pricing_overrides
            .model_config
            .oas_compounding(self.quote_compounding)
    }

    /// Unadjusted start date of each coupon period, in order.
    ///
    /// A [`CouponElection`](crate::loan_terms::CouponElection) takes effect on
    /// one of these dates.
    ///
    /// # Errors
    ///
    /// Propagates the coupon schedule's construction error.
    pub fn coupon_period_starts(
        &self,
    ) -> finstack_quant_core::Result<Vec<finstack_quant_core::dates::Date>> {
        crate::term_loan::cashflows::coupon_period_starts(self)
    }

    /// Clean price the borrower pays to prepay on `exercise`, as a multiple of the principal repaid (`1.02` is 102% of par).
    ///
    /// The provision in force applies: the last entry of `call_schedule` dated on
    /// or before `exercise`. A hard call pays its stated price. A make-whole pays
    /// the reference value of the remaining cashflows, floored at its stated
    /// price; it is linear in principal, so a part prepayment pays the same
    /// multiple. A soft call pays its stated price on a refinancing and par on an
    /// ordinary prepayment. A loan without a call schedule is prepaid at par.
    /// Accrued interest is not included.
    ///
    /// Returns `None` before the first entry, when the loan cannot be called.
    ///
    /// # Arguments
    ///
    /// * `schedule` - The loan's schedule in the lender's perspective, with every
    ///   earlier prepayment applied. Only a make-whole reads it.
    /// * `market` - Holds the make-whole reference discount curve. Other
    ///   provisions read nothing from it.
    /// * `exercise` - Prepayment date. Cashflows due on or before it are not part
    ///   of a make-whole value.
    /// * `purpose` - Whether the borrower repays from its own cash or refinances.
    ///
    /// # Errors
    ///
    /// Returns an error when a make-whole reference curve is missing from
    /// `market` or starts after `exercise`, and propagates schedule and discount
    /// errors.
    pub fn prepayment_price(
        &self,
        schedule: &finstack_quant_cashflows::builder::CashFlowSchedule,
        market: &finstack_quant_core::market_data::context::MarketContext,
        exercise: Date,
        purpose: crate::loan_terms::PrepaymentPurpose,
    ) -> finstack_quant_core::Result<Option<f64>> {
        let Some(calls) = &self.call_schedule else {
            return Ok(Some(1.0));
        };
        let Some(call) = calls.call_in_force(exercise) else {
            return Ok(None);
        };
        let stated = call.price_pct_of_par / 100.0;
        let spec = match &call.call_type {
            super::spec::LoanCallType::Hard => return Ok(Some(stated)),
            super::spec::LoanCallType::Soft => {
                return Ok(Some(match purpose {
                    crate::loan_terms::PrepaymentPurpose::Ordinary => 1.0,
                    crate::loan_terms::PrepaymentPurpose::Refinancing => stated,
                }));
            }
            super::spec::LoanCallType::MakeWhole(spec) => spec,
        };
        let base_date = market.get_discount(&spec.reference_curve_id)?.base_date();
        if exercise < base_date {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Term loan '{}' cannot price its make-whole on {exercise}: reference curve \
                 '{}' starts on {base_date}",
                self.id, spec.reference_curve_id
            )));
        }
        let claims = super::pricing::call::ExerciseClaims::new(self, schedule)?;
        let (outstanding, accrued) = claims.at(exercise)?;
        if outstanding <= 0.0 {
            return Ok(Some(stated));
        }
        let clean = super::pricing::call::clean_call_price(
            call,
            schedule,
            market,
            exercise,
            outstanding,
            accrued,
        )?;
        // The division may round a make-whole a hair below its stated minimum.
        Ok(Some((clean / outstanding).max(stated)))
    }

    /// Amortization of the loan's original issue discount and one-time fees.
    ///
    /// Covers discount withheld from the funding and fees paid once, such as the
    /// upfront fee; running fees are period costs. An omitted or default
    /// `oid_eir` leaves every fee out, so only withheld discount amortizes;
    /// include [`IntegralFeeKind::UpfrontAndOrigination`](crate::loan_terms::IntegralFeeKind::UpfrontAndOrigination)
    /// in `oid_eir.integral_fees` to amortize upfront fees. The amortization
    /// follows the effective-interest method on `yield_basis`. A loan that is never
    /// drawn spreads its upfront fee evenly to maturity.
    ///
    /// # Arguments
    ///
    /// * `schedule` - The loan's full contractual schedule in the lender's
    ///   perspective, from the issue date on and without later prepayments. Past
    ///   floating coupons are at their fixings.
    ///
    /// # Errors
    ///
    /// Returns an error when the flows have no effective rate or an amount is not
    /// representable.
    pub fn oid_schedule(
        &self,
        schedule: &finstack_quant_cashflows::builder::CashFlowSchedule,
    ) -> finstack_quant_core::Result<crate::loan_quotes::OidSchedule> {
        crate::term_loan::cashflows::build_oid_schedule(self, schedule)
    }

    /// Recompile the contractual schedule with dynamic schedule adjustments applied.
    ///
    /// The schedule is rebuilt from the loan's own terms, not adjusted row by
    /// row: each affected coupon accrues on the dated principal under the
    /// loan's rate, day count, cash/PIK split, dynamic margin steps, and PIK
    /// spread premiums; draw stops halt later DDTL draws; balance-based fees
    /// follow the changed balance; and an accelerated maturity truncates the
    /// schedule and redeems remaining principal early. With default adjustments
    /// this is the loan's ordinary projected schedule.
    ///
    /// # Arguments
    ///
    /// * `market` - Market the loan's floating coupons and fixings are read
    ///   from; a fixed-rate loan needs none of it.
    /// * `as_of` - Market information cutoff for realized and projected interest rates.
    /// * `adjustments` - Off-schedule principal postings, dated PIK coupon
    ///   elections (with optional spread step-ups), dynamic margin steps,
    ///   draw-stop date, and accelerated maturity date.
    ///
    /// # Errors
    ///
    /// Returns a validation error when a posting is in another currency, is
    /// effective outside the life of the loan or repays more than the
    /// principal outstanding on its date, an election does not start a
    /// coupon period, or an accelerated maturity is on or before `issue_date`,
    /// and propagates schedule errors.
    pub fn cashflow_schedule_with_adjustments(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
        adjustments: &crate::loan_terms::LoanScheduleAdjustments<'_>,
    ) -> finstack_quant_core::Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        crate::term_loan::cashflows::generate_cashflows_with_adjustments(
            self,
            market,
            as_of,
            adjustments,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn date_offset_rejects_wrapping_settlement_days() {
        let mut loan = TermLoan::example().expect("example loan");
        loan.settlement_days = u32::MAX;
        for calendar in [None, Some("weekends_only".into())] {
            loan.calendar_id = calendar;
            assert!(loan.settlement_date(loan.issue_date).is_err());
        }
    }

    #[test]
    fn floating_term_loan_uses_the_canonical_fixing_series_id() {
        let loan = TermLoan::example_floating_with_ddtl().expect("floating example");
        let RateSpec::Floating(spec) = &loan.rate else {
            unreachable!("floating example must use a floating rate");
        };
        let expected =
            finstack_quant_core::market_data::fixings::fixing_series_id(spec.index_id.as_str());

        let deps =
            finstack_quant_valuations_core::instruments::Instrument::market_dependencies(&loan)
                .expect("dependencies");
        assert_eq!(deps.series_ids, vec![expected]);
    }

    #[test]
    fn serde_rejects_invalid_term_loan_ddtl_and_call_schedule() {
        let mut loan = serde_json::to_value(TermLoan::example().expect("example")).expect("json");
        loan["maturity"] = loan["issue_date"].clone();
        assert!(serde_json::from_value::<TermLoan>(loan).is_err());

        let mut ddtl = serde_json::to_value(DdtlSpec {
            commitment: Money::from((1_000_000_i64, Currency::USD)),
            availability_start: time::macros::date!(2026 - 01 - 01),
            availability_end: time::macros::date!(2026 - 06 - 01),
            draws: vec![],
            commitment_steps: vec![],
            usage_fee_bp: Decimal::ZERO,
            commitment_fee_bp: Decimal::ZERO,
            fee_base: super::super::spec::CommitmentFeeBase::Undrawn,
            oid_policy: None,
        })
        .expect("json");
        ddtl["availability_start"] = serde_json::json!("2027-01-01");
        assert!(serde_json::from_value::<DdtlSpec>(ddtl).is_err());

        let mut call = serde_json::to_value(crate::term_loan::LoanCall {
            date: time::macros::date!(2026 - 01 - 01),
            price_pct_of_par: 101.0,
            call_type: crate::term_loan::LoanCallType::Hard,
        })
        .expect("json");
        call["price_pct_of_par"] = serde_json::json!(-5.0);
        assert!(serde_json::from_value::<crate::term_loan::LoanCall>(call).is_err());
    }
}
