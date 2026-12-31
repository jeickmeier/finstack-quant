//! The original coupon and the ordered exact inputs to its settlement.

use super::coupon_amount::{allocate, exact, restore, weight};
use super::emission::{generated_principal, post_modelled_principal};
use super::{CouponType, FloatingRateSpec, TermObservation};
use finstack_quant_core::cashflow::{CFKind, CashFlow, CashFlowAccrual, CashFlowParams};
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::decimal::decimal_to_f64_nearest;
use finstack_quant_core::money::Money;
use finstack_quant_core::{Error, Result};
use num_rational::BigRational;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

/// One constant economic balance over a contiguous part of an original coupon.
/// The first part starts on the parent start, and each following part starts on
/// the preceding end. The signed contribution is balance times unit growth.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CouponContribution {
    /// Exclusive end of this interval.
    #[serde(deserialize_with = "finstack_quant_core::wire::DateWire::deserialize_date")]
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub end: Date,
    /// Nonnegative principal held throughout the interval.
    pub balance: Money,
    /// Admitted year fraction from the original parent start through this end.
    #[serde(with = "finstack_quant_core::wire::decimal")]
    #[schemars(with = "finstack_quant_core::wire::DecimalWire")]
    pub prefix: Decimal,
    /// Signed exact rate-times-time or allocated overnight growth per unit of principal.
    #[serde(with = "growth_wire")]
    #[schemars(with = "String")]
    pub unit_growth: BigRational,
}

// A reduced rational is necessary here. Intermediate growth can have more
// significant digits than Decimal or a recurring denominator from the bridge.
mod growth_wire {
    use num_rational::BigRational;
    use serde::Deserialize;
    use serde::{Deserializer, Serializer};

    pub(super) fn serialize<S: Serializer>(value: &BigRational, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(value)
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<BigRational, D::Error> {
        let text = String::deserialize(d)?;
        if text.len() > 512 {
            return Err(serde::de::Error::custom(
                "coupon contribution exceeds precision budget",
            ));
        }
        let value: BigRational = text.parse().map_err(serde::de::Error::custom)?;
        if text != value.to_string() {
            return Err(serde::de::Error::custom(
                "expected canonical signed rational growth",
            ));
        }
        Ok(value)
    }
}

/// Whole contractual coupon retained independently of its settlement rows.
/// The observation blocks of overnight coupons are retained in the schedule's
/// overnight parents. Composite cash rows deliberately omit single-slice context.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CouponCalculation {
    /// Original contractual accrual, including any nominal reference intervals.
    pub accrual: CashFlowAccrual,
    /// Unadjusted start used to select the contractual rate.
    #[serde(deserialize_with = "finstack_quant_core::wire::DateWire::deserialize_date")]
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub unadjusted_start: Date,
    /// Unadjusted end of the contractual period.
    #[serde(deserialize_with = "finstack_quant_core::wire::DateWire::deserialize_date")]
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub unadjusted_end: Date,
    /// Nominal schedule anchor.
    #[serde(deserialize_with = "finstack_quant_core::wire::DateWire::deserialize_date")]
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub anchor: Date,
    /// Parent cash date, independent of capitalization.
    #[serde(deserialize_with = "finstack_quant_core::wire::DateWire::deserialize_date")]
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub payment_date: Date,
    /// Original accrual end if an explicit early termination cut this period short.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub original_end: Option<Date>,
    /// Whether the original accrual period is a stub.
    pub is_stub: bool,
    /// Contractual payment election.
    pub coupon_type: CouponType,
    /// All-in annual decimal quote before cash or PIK allocation.
    #[serde(with = "finstack_quant_core::wire::decimal")]
    #[schemars(with = "finstack_quant_core::wire::DecimalWire")]
    pub rate: Decimal,
    /// Floating controls, absent for fixed and step-selected rates.
    pub floating: Option<FloatingRateSpec>,
    /// Publication adjustment after the reset lag. Absence means no adjustment.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fixing_convention: Option<finstack_quant_core::dates::BusinessDayConvention>,
    /// Genuine single term observation before and after controls.
    pub term: Option<TermObservation>,
    /// Ordered contributions covering the complete coupon.
    pub contributions: Vec<CouponContribution>,
    /// True for the opposite side of a cash-only contract. Rates, growth
    /// and principal remain in their original contractual convention.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub payer: bool,
    /// Signed amount before allocation, including the contractual side.
    pub total: Money,
    /// Signed cash settled at the payment date.
    pub cash: Money,
    /// Increase of principal from the coupon election at the accrual end.
    pub pik: Money,
    /// Additional interest deferred by scheduled debt service, if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deferral: Option<CouponDeferral>,
}

/// A scheduled payment below the contractual cash interest.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CouponDeferral {
    /// Principal after intervening economic events and before the deferral.
    pub opening: Money,
    /// Extra capitalization in the amortization phase.
    pub posted: Money,
}

impl CouponCalculation {
    pub(super) fn defer(
        &mut self,
        cash_after: Money,
        capitalized: Money,
        opening: Money,
    ) -> Result<()> {
        if self.deferral.is_some() {
            return Err(Error::Validation(
                "interest already deferred for this coupon".into(),
            ));
        }
        let deferral = CouponDeferral {
            opening,
            posted: capitalized,
        };
        deferral.validate(self.cash, cash_after)?;
        self.cash = cash_after;
        self.deferral = Some(deferral);
        Ok(())
    }

    /// Reverse the side of a cash-only contract, preserving its quoted rate,
    /// observations and balances. Both the parent total and settlement change sign.
    ///
    /// # Errors
    ///
    /// Returns a validation error for a malformed parent, any election with
    /// a PIK share, or scheduled deferral of cash interest.
    pub fn negate_cash(mut self) -> Result<Self> {
        self.validate()?;
        if !self.coupon_type.get_pik_fraction().is_zero() || self.deferral.is_some() {
            return Err(Error::Validation(
                "changing the payment side requires a cash-only coupon without deferrals".into(),
            ));
        }
        self.payer = !self.payer;
        self.total = self.total.checked_neg();
        self.cash = self.cash.checked_neg();
        Ok(self)
    }

    /// Classification of the cash component when a cash share is selected.
    pub fn get_kind(&self) -> CFKind {
        if self.floating.is_some() {
            CFKind::Floating
        } else if self.is_stub {
            CFKind::Stub
        } else {
            CFKind::Fixed
        }
    }

    /// Settle the earned part of an original coupon at an early termination.
    ///
    /// # Arguments
    ///
    /// * `date` - Exclusive earning cutoff and latest permitted payment date.
    ///   Completed coupons keep their original amounts. For a partial fixed or
    ///   term coupon, retain the locked rate and all balances before the cut.
    ///
    /// # Returns
    ///
    /// The retained calculation and all its cash and capitalization rows, or
    /// `None` if earning has yet to start.
    ///
    /// # Errors
    ///
    /// Rejects invalid parents, unsupported partial observations, early-paid
    /// cash, partial deferrals and unrepresentable amounts.
    pub fn settle_by(mut self, date: Date) -> Result<Option<(Self, Vec<CashFlow>)>> {
        self.validate()?;
        let start = self.accrual.get_start();
        let end = self.accrual.get_end();
        if date < end
            && self.payment_date <= date
            && !self.coupon_type.get_cash_fraction().is_zero()
        {
            return Err(Error::Validation(
                "cannot shorten an already paid coupon".into(),
            ));
        }
        if date <= start {
            return Ok(None);
        }
        if self
            .accrual
            .get_coupon_period()
            .is_some_and(|period| date < period.get_end())
        {
            return Err(Error::Validation(
                "partial multi-reset settlement requires its original payment owner".into(),
            ));
        }
        if date < end {
            if self.deferral.is_some()
                || self
                    .floating
                    .as_ref()
                    .is_some_and(|spec| spec.compounding.is_overnight())
            {
                return Err(Error::Validation(
                    "partial coupon requires a deferral or overnight termination rule".into(),
                ));
            }
            self.original_end.get_or_insert(end);
            self.accrual = self.accrual.subperiod(start, date)?;
            let i = self.contributions.partition_point(|part| part.end < date);
            self.contributions.truncate(i + 1);
            let (last, earlier) = self
                .contributions
                .split_last_mut()
                .ok_or_else(|| Error::Validation("coupon has no contributions".into()))?;
            let previous = earlier.last().map_or(Decimal::ZERO, |part| part.prefix);
            last.end = date;
            last.prefix = weight(self.accrual.year_fraction()?)?;
            last.unit_growth = exact(self.rate) * (exact(last.prefix) - exact(previous));
            let mut stock = last.balance;
            let total = amount(&self.contributions)?;
            let total = if self.payer { -total } else { total };
            let (cash, pik) = allocate(total, self.coupon_type, &mut stock)?;
            let currency = self.total.currency();
            self.total = Money::from_decimal(total, currency);
            self.cash = Money::from_decimal(cash, currency);
            self.pik = Money::from_decimal(pik, currency);
        }
        self.payment_date = self.payment_date.min(date);
        self.validate()?;
        let rows = [self.cash_row()?, self.pik_row()?, self.deferral_row()?]
            .into_iter()
            .flatten()
            .collect();
        Ok(Some((self, rows)))
    }

    fn row(&self, date: Date, amount: Money, kind: CFKind) -> Result<CashFlowParams> {
        let single = self.contributions.len() == 1 && self.accrual.get_nominal_dates().len() <= 2;
        let fraction = self
            .contributions
            .last()
            .ok_or_else(|| Error::Validation("coupon has no contributions".into()))?
            .prefix;
        let reset = self
            .term
            .as_ref()
            .filter(|_| single && kind == CFKind::Floating)
            .map(|o| o.fixing_date);
        // An overnight reference quote cannot describe the growth allocated
        // across changing balances. It remains available on this parent.
        let composite_overnight = self.contributions.len() > 1
            && self
                .floating
                .as_ref()
                .is_some_and(|spec| spec.compounding.is_overnight());
        let params = CashFlowParams::new(
            date,
            reset,
            amount,
            kind,
            decimal_to_f64_nearest(fraction),
            (!composite_overnight).then(|| decimal_to_f64_nearest(self.rate)),
        );
        Ok(if single {
            params.with_accrual(self.accrual.clone())
        } else {
            params
        })
    }

    /// Reconstruct the exact settlement, including an enabled zero cash row.
    pub(crate) fn cash_row(&self) -> Result<Option<CashFlow>> {
        if self.coupon_type.get_cash_fraction().is_zero() {
            return Ok(None);
        }
        self.row(self.payment_date, self.cash, self.get_kind())?
            .build()
            .map(Some)
    }

    pub(super) fn pik_row(&self) -> Result<Option<CashFlow>> {
        if self.pik.amount_decimal().is_zero() {
            return Ok(None);
        }
        self.capitalized_row(self.pik).map(Some)
    }

    pub(super) fn deferral_row(&self) -> Result<Option<CashFlow>> {
        self.deferral
            .as_ref()
            .map(|d| self.capitalized_row(d.posted))
            .transpose()
    }

    fn capitalized_row(&self, amount: Money) -> Result<CashFlow> {
        let end = self
            .accrual
            .get_coupon_period()
            .unwrap_or(&self.accrual)
            .get_end();
        self.row(end, Money::zero(amount.currency()), CFKind::Pik)?
            .with_principal(amount, end)
            .build()
    }

    /// Validate a restored parent's coverage, observation, exact sum and allocation.
    pub fn validate(&self) -> Result<()> {
        self.accrual.validate()?;
        if self.unadjusted_start >= self.unadjusted_end {
            return Err(Error::Validation(
                "unordered contractual coupon dates".into(),
            ));
        }
        let overnight = self
            .floating
            .as_ref()
            .is_some_and(|s| s.compounding.is_overnight());
        if let Some(spec) = &self.floating {
            spec.validate()?;
            spec.validate_currency(self.total.currency())?;
        }
        if self
            .original_end
            .is_some_and(|end| end <= self.accrual.get_end())
        {
            return Err(Error::Validation("invalid original coupon end".into()));
        }
        if self.accrual.get_projected_index_rate() != self.term.as_ref().map(|o| o.raw_rate)
            || (self.fixing_convention.is_some() && self.term.is_none())
            || self.term.is_some() != (self.floating.is_some() && !overnight)
            || self
                .term
                .as_ref()
                .is_some_and(|term| term.rate != self.rate)
        {
            return Err(Error::Validation("invalid coupon term observation".into()));
        }
        if let (Some(term), Some(spec)) = (&self.term, &self.floating) {
            term.validate_for_dates(
                spec,
                self.total.currency(),
                self.accrual.get_start(),
                self.original_end.unwrap_or(self.accrual.get_end()),
                self.fixing_convention,
            )?;
        }
        let mut date = self.accrual.get_start();
        let mut prefix = Decimal::ZERO;
        let mut overnight_growth = BigRational::default();
        let mut stock = Money::zero(self.total.currency());
        for part in &self.contributions {
            if part.end <= date
                || part.end > self.accrual.get_end()
                || part.prefix < prefix
                || part.balance.currency() != self.total.currency()
                || part.balance.amount_decimal() < Decimal::ZERO
            {
                return Err(Error::Validation(
                    "invalid parent coupon contribution".into(),
                ));
            }
            let start = self.accrual.get_start();
            // Product-owned resets retain the payment clock. Use the same
            // difference of contractual prefixes as SchedulePeriod::slice,
            // including its original termination rule and ACT/365L basis.
            let clock = self.accrual.get_coupon_period().unwrap_or(&self.accrual);
            let expected = if (start, part.end) == (clock.get_start(), clock.get_end()) {
                clock.year_fraction()?
            } else if matches!(
                clock.get_day_count(),
                DayCount::Act365L | DayCount::ActActIsma
            ) {
                // The denominator can extend past an accelerated maturity.
                clock.subperiod(start, part.end)?.year_fraction()?
            } else {
                super::contractual_accrual(
                    clock.get_day_count(),
                    (clock.get_start(), clock.get_end()),
                    start,
                    part.end,
                    clock.day_count_context()?,
                )?
            };
            if part.prefix != weight(expected)? {
                return Err(Error::Validation(
                    "coupon prefix disagrees with contractual accrual".into(),
                ));
            }
            if overnight {
                overnight_growth += &part.unit_growth;
                check_precision(&overnight_growth)?;
            } else if part.unit_growth != exact(self.rate) * (exact(part.prefix) - exact(prefix)) {
                return Err(Error::Validation("invalid simple coupon growth".into()));
            }
            date = part.end;
            prefix = part.prefix;
            stock = part.balance;
        }
        if self.payer && (!self.coupon_type.get_pik_fraction().is_zero() || self.deferral.is_some())
        {
            return Err(Error::Validation(
                "a payer coupon cannot capitalize interest".into(),
            ));
        }
        let contractual_total = if self.payer {
            self.total.checked_neg()
        } else {
            self.total
        };
        if date != self.accrual.get_end()
            || (overnight && overnight_growth != exact(self.rate) * exact(prefix))
            || amount(&self.contributions)? != contractual_total.amount_decimal()
        {
            return Err(Error::Validation(
                "coupon contributions do not reconcile".into(),
            ));
        }
        let (cash, pik) = allocate(self.total.amount_decimal(), self.coupon_type, &mut stock)?;
        let expected = Money::from_decimal(cash, self.total.currency());
        if let Some(deferral) = &self.deferral {
            deferral.validate(expected, self.cash)?;
        }
        if (self.deferral.is_none() && self.cash != expected)
            || self.pik != Money::from_decimal(pik, self.total.currency())
        {
            return Err(Error::Validation(
                "coupon allocation does not reconcile".into(),
            ));
        }
        Ok(())
    }

    pub(crate) fn retained_bytes(&self) -> usize {
        let mut bytes = size_of::<Self>()
            .saturating_add(
                self.accrual
                    .retained_bytes()
                    .saturating_sub(size_of::<CashFlowAccrual>()),
            )
            .saturating_add(
                self.contributions
                    .capacity()
                    .saturating_mul(size_of::<CouponContribution>()),
            );
        if let Some(spec) = &self.floating {
            bytes = bytes
                .saturating_add(spec.index_id.as_str().len())
                .saturating_add(
                    spec.forward_curve_id
                        .as_ref()
                        .map_or(0, |id| id.as_str().len()),
                )
                .saturating_add(
                    spec.fixing_calendar_id
                        .as_ref()
                        .map_or(0, |id| id.as_str().len()),
                );
        }
        if let Some(model) = self.term.as_ref().and_then(|term| term.model.as_ref()) {
            bytes = bytes
                .saturating_add(model.index_id().len())
                .saturating_add(model.source().len());
        }
        if let Some(obs) = &self.term {
            bytes = bytes
                .saturating_add(obs.index_id.as_str().len())
                .saturating_add(obs.source.as_ref().map_or(0, |id| id.as_str().len()));
        }
        for part in &self.contributions {
            for integer in [part.unit_growth.numer(), part.unit_growth.denom()] {
                bytes = bytes.saturating_add(integer.bits().div_ceil(64) as usize * 8);
            }
        }
        bytes
    }
}

pub(super) fn amount(parts: &[CouponContribution]) -> Result<Decimal> {
    let mut total = BigRational::default();
    for part in parts {
        if part.balance.amount_decimal() < Decimal::ZERO {
            return Err(Error::Validation("negative coupon principal".into()));
        }
        total += exact(part.balance.amount_decimal()) * &part.unit_growth;
        check_precision(&total)?;
    }
    restore(&total)
}

// Decimal inputs and a single shared overnight clock have a bounded
// common denominator. Reject arbitrary wire primes before they accumulate.
fn check_precision(value: &BigRational) -> Result<()> {
    if value.denom().bits() > 2048 || value.numer().bits() > 2048 {
        return Err(Error::Validation(
            "parent coupon exceeds exact arithmetic budget".into(),
        ));
    }
    Ok(())
}

impl CouponDeferral {
    fn validate(&self, before: Money, after: Money) -> Result<()> {
        if self.posted.amount_decimal() <= Decimal::ZERO
            || self.opening.amount_decimal() < Decimal::ZERO
            || after.amount_decimal() < Decimal::ZERO
            || before.amount_decimal() <= Decimal::ZERO
            || before.currency() != after.currency()
            || before.currency() != self.posted.currency()
        {
            return Err(Error::Validation("invalid coupon deferral".into()));
        }
        let (closing, actual) = post_modelled_principal(self.opening, self.posted)?;
        let reconciled = if after.amount_decimal().is_zero() {
            let rounded = Money::from_decimal(
                generated_principal(before.amount_decimal()),
                before.currency(),
            );
            self.opening.checked_add(rounded)? == closing
                || self.opening.checked_add(before)? == closing
        } else {
            after.checked_sum_exact([self.posted])? == before
        };
        if !reconciled || self.posted != actual {
            return Err(Error::Validation(
                "coupon deferral does not reconcile".into(),
            ));
        }
        Ok(())
    }
}
