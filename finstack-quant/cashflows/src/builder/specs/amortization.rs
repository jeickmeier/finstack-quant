//! Amortization specification types for principal schedules.
//!
//! Defines how principal amortizes over time for instruments and cashflow legs.

use std::hash::{Hash, Hasher};

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;
use rust_decimal::Decimal;

fn validate_fraction(fraction: Decimal) -> finstack_quant_core::Result<()> {
    if !(Decimal::ZERO..=Decimal::ONE).contains(&fraction) {
        return Err(finstack_quant_core::Error::Validation(format!(
            "amortization fraction must be in [0, 1], got {fraction}"
        )));
    }
    Ok(())
}

/// Policy controlling how [`AmortizationSpec::LevelPayment`] responds to
/// coupon rate changes (floating-rate resets or step-up coupon steps).
#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    Hash,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "snake_case")]
pub enum LevelPaymentResetPolicy {
    /// Re-solve the level payment from the live outstanding balance over the
    /// remaining amortization periods whenever the coupon rate changes
    /// (standard ARM / floating-rate commercial mortgage convention).
    #[default]
    ReamortizeOnReset,
    /// Hold the payment fixed at its origination-solved level. If period
    /// interest exceeds the fixed payment, cap scheduled principal at zero
    /// (cash interest is still paid in full, leaving a larger residual balloon).
    FixedPaymentCapZero,
    /// Hold the payment fixed at its origination-solved level. If period
    /// interest exceeds the fixed payment, cap cash interest paid at the fixed
    /// payment and capitalize the unpaid interest shortfall into principal as
    /// `CFKind::Pik` (negative amortization).
    FixedPaymentNegativeAmort,
}

/// Policy controlling how unscheduled prepayments (`CFKind::PrePayment`, such as
/// cash sweeps, proceeds sweeps, or external waterfall postings) reduce future
/// scheduled amortization installments.
///
/// [`AmortizationSpec::StepRemaining`] fixes the balance after each date instead
/// of the installments, so no order changes it: a prepayment always reduces the
/// next payments.
#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    Hash,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "snake_case")]
pub enum PrepaymentApplicationOrder {
    /// Credit prepayments against the maturity balloon and latest scheduled
    /// installments first, leaving near-term scheduled installments unchanged
    /// until the remaining balance is exhausted (standard institutional term
    /// loan mandatory-sweep convention).
    #[default]
    InverseOrder,
    /// Scale all remaining scheduled amortization installments proportionally
    /// by `(balance_before - prepayment) / balance_before`.
    ProRata,
    /// Credit prepayments against the earliest upcoming scheduled installments
    /// in chronological order (standard LSTA voluntary-prepayment / direct
    /// order of maturity convention).
    ForwardOrder,
}

impl PrepaymentApplicationOrder {
    /// Returns `true` for the default [`Self::InverseOrder`] variant.
    #[must_use]
    pub fn is_inverse_order(&self) -> bool {
        matches!(self, Self::InverseOrder)
    }
}

/// Amortization specification for principal over time.
///
/// Describes how principal amortizes or is exchanged during the life of the contract.
/// Used by instruments (e.g., bonds, term loans) and cashflow legs for consistent behavior.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "snake_case", remote = "Self")]
pub enum AmortizationSpec {
    /// No scheduled reduction. Other principal activity and redemption remain independent.
    None,
    /// Linear principal paydown towards a target final notional amount over all periods.
    LinearTo {
        /// Target remaining principal at the end of the amortization schedule.
        final_notional: Money,
    },
    /// Remaining principal after scheduled amortization, before any terminal redemption.
    /// Targets include PIK capitalized and principal events effective on that date.
    /// A target may exceed initial or earlier remaining principal when funded by
    /// intervening draws or PIK, but must not exceed the live balance on its date
    /// by more than the principal prepaid so far. A prepayment reduces the next
    /// payments to a target, whatever [`PrepaymentApplicationOrder`] is selected.
    /// Each pair stores `(date, remaining_principal_after_amortization)`.
    StepRemaining {
        /// Ordered list of `(date, remaining_principal_after_amortization)`.
        #[schemars(with = "Vec<(finstack_quant_core::wire::DateWire, Money)>")]
        schedule: Vec<(Date, Money)>,
    },
    /// Pay a fixed share of original principal at each coupon accrual boundary,
    /// capped by remaining outstanding principal.
    PercentOfOriginalPerPeriod {
        /// Exact fraction in `[0, 1]`, encoded as a decimal string. `"0.05"` repays
        /// 5% of original principal per boundary, with no annualization.
        #[serde(with = "finstack_quant_core::wire::decimal")]
        #[schemars(with = "finstack_quant_core::wire::DecimalWire")]
        fraction: Decimal,
    },
    /// Pay a fixed share of outstanding principal at each coupon accrual boundary.
    /// Payments decline geometrically when there are no other principal movements.
    PercentOfRemainingPerPeriod {
        /// Exact fraction in `[0, 1]`, encoded as a decimal string. `"0.05"` repays
        /// 5% of the remaining balance per boundary, with no annualization.
        #[serde(with = "finstack_quant_core::wire::decimal")]
        #[schemars(with = "finstack_quant_core::wire::DecimalWire")]
        fraction: Decimal,
    },
    /// Pay the current outstanding principal in equal installments over the
    /// remaining coupon accrual boundaries in `(start, end]`. Each boundary
    /// uses the balance after that date's PIK, draws, and explicit repayments.
    /// The final installment pays the remaining principal in full.
    /// Principal changes economically on each accrual boundary; cash settles on
    /// that coupon's adjusted, lagged payment date.
    LinearBetween {
        /// Economic amortization start, on or after issue; installments fall
        /// on coupon accrual boundaries strictly after it.
        #[schemars(with = "finstack_quant_core::wire::DateWire")]
        start: Date,
        /// Economic end of amortization (full repayment), which must be an
        /// actual coupon accrual boundary on or before the effective terminal
        /// accrual date. Cash settlement may follow this date due to payment lag.
        #[schemars(with = "finstack_quant_core::wire::DateWire")]
        end: Date,
    },
    /// Custom principal exchanges on specific dates (absolute cash amounts).
    /// Positive amounts reduce outstanding (i.e., principal paid by issuer).
    /// Each payment must be covered by the live balance, including prior draws
    /// and PIK. Lifetime repayments may therefore exceed initial principal.
    CustomPrincipal {
        /// List of `(date, principal_amount)` exchanges; amounts are absolute cashflows.
        #[schemars(with = "Vec<(finstack_quant_core::wire::DateWire, Money)>")]
        items: Vec<(Date, Money)>,
    },
    /// Signed debt-service installments at coupon accrual boundaries.
    /// A positive installment repays principal in cash. A negative installment
    /// converts that much of the current cash coupon into capitalized interest.
    /// When it equals the coupon rounded half-even to 12 decimal places, the
    /// whole coupon is deferred and no cash is left.
    Sculpted {
        /// Strictly increasing economic dates and signed amounts in the loan currency.
        #[schemars(with = "Vec<(finstack_quant_core::wire::DateWire, Money)>")]
        items: Vec<(Date, Money)>,
    },
    /// Annuity / level total debt service (principal plus cash interest) over
    /// active coupon accrual boundaries in `(start, end]`.
    ///
    /// Computes the periodic level payment using exact period accrual discount
    /// factors `d_k = 1 / prod(1 + r_j * alpha_j)`, handling non-uniform day
    /// counts (`Act/360`, `Act/365F`) and stub periods without residual drift.
    /// Supports an optional interest-only grace period via `start`, an explicit
    /// balloon target via `final_notional`, or an amortization horizon longer
    /// than loan maturity via `amortization_periods` (mutually exclusive with
    /// `final_notional`).
    LevelPayment {
        /// Optional economic amortization start (interest-only grace period ends
        /// on `start`; installments fall on coupon boundaries strictly after it).
        /// Defaults to the issue date.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
        start: Option<Date>,
        /// Optional economic end of level-payment amortization (defaults to the
        /// terminal coupon accrual boundary).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
        end: Option<Date>,
        /// Optional target remaining balloon principal at `end`. Mutually
        /// exclusive with `amortization_periods`. Defaults to zero when neither
        /// is set.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        final_notional: Option<Money>,
        /// Optional total amortization period count (must be at least the number
        /// of active coupon boundaries; values greater than the active count
        /// leave a natural balloon redeemed as `CFKind::Notional` at maturity).
        /// Mutually exclusive with `final_notional`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        amortization_periods: Option<u32>,
        /// Policy for floating-rate resets and step-up coupon changes. Defaults
        /// to [`LevelPaymentResetPolicy::ReamortizeOnReset`].
        #[serde(default)]
        reset_policy: LevelPaymentResetPolicy,
    },
    /// Period-weighted scheduled amortization across active coupon accrual
    /// boundaries in `(start, end]`.
    ///
    /// Non-negative weights are aligned 1-to-1 with the active coupon boundaries
    /// and normalized by their sum to distribute `(funded_principal - final_notional)`.
    /// Supports seasonal, step-up, step-down, and deferred weighted profiles.
    WeightedSchedule {
        /// Optional economic amortization start (grace/IO period ends on `start`;
        /// weights apply to coupon boundaries strictly after it). Defaults to
        /// the issue date.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
        start: Option<Date>,
        /// Optional economic end of weighted amortization (defaults to the
        /// terminal coupon accrual boundary).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
        end: Option<Date>,
        /// Non-negative period weights aligned 1-to-1 with active coupon
        /// boundaries in `(start, end]`. Must be non-empty with strictly
        /// positive sum.
        weights: Vec<f64>,
        /// Optional target remaining principal after the weighted schedule
        /// completes. Defaults to zero.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        final_notional: Option<Money>,
    },
}

impl serde::Serialize for AmortizationSpec {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.validate().map_err(serde::ser::Error::custom)?;
        Self::serialize(self, serializer)
    }
}

impl<'de> serde::Deserialize<'de> for AmortizationSpec {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = Self::deserialize(deserializer)?;
        value.validate().map_err(serde::de::Error::custom)?;
        Ok(value)
    }
}

/// [`Hash`] is manual because the schedule weights use `f64`,
/// which cannot participate in a derived [`Eq`]/[`Hash`] impl.
impl Hash for AmortizationSpec {
    fn hash<H: Hasher>(&self, state: &mut H) {
        core::mem::discriminant(self).hash(state);
        match self {
            Self::None => {}
            Self::LinearTo { final_notional } => final_notional.hash(state),
            Self::StepRemaining { schedule } => schedule.hash(state),
            Self::PercentOfOriginalPerPeriod { fraction }
            | Self::PercentOfRemainingPerPeriod { fraction } => fraction.hash(state),
            Self::LinearBetween { start, end } => {
                start.hash(state);
                end.hash(state);
            }
            Self::CustomPrincipal { items } | Self::Sculpted { items } => items.hash(state),
            Self::LevelPayment {
                start,
                end,
                final_notional,
                amortization_periods,
                reset_policy,
            } => {
                start.hash(state);
                end.hash(state);
                final_notional.hash(state);
                amortization_periods.hash(state);
                reset_policy.hash(state);
            }
            Self::WeightedSchedule {
                start,
                end,
                weights,
                final_notional,
            } => {
                start.hash(state);
                end.hash(state);
                weights.len().hash(state);
                for &w in weights {
                    (w + 0.0).to_bits().hash(state);
                }
                final_notional.hash(state);
            }
        }
    }
}

/// Dated opening principal with an explicit amortization rule.
///
/// Combines initial principal with amortization behavior for complete
/// notional lifecycle management.
#[derive(Debug, Clone, PartialEq, serde::Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Notional {
    /// Initial principal amount outstanding at leg inception.
    pub initial: Money,
    /// Economic date of the opening balance, before any movements on that date.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub opening_date: Date,
    /// Amortisation rule applied after each period.
    pub amort: AmortizationSpec,
}

impl<'de> serde::Deserialize<'de> for Notional {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            initial: Money,
            #[serde(deserialize_with = "finstack_quant_core::wire::DateWire::deserialize_date")]
            opening_date: Date,
            amort: AmortizationSpec,
        }
        let fields = Fields::deserialize(deserializer)?;
        Self::new(fields.initial, fields.opening_date, fields.amort)
            .map_err(serde::de::Error::custom)
    }
}

impl Notional {
    /// Construct a notional, checking its terms independently of any funding events.
    ///
    /// # Arguments
    ///
    /// * `initial` - Nonnegative opening principal in the leg currency, before additional draws.
    /// * `opening_date` - Economic date of the opening stock before same-day movements.
    /// * `amort` - Amortization rule in that currency. The schedule checks that draws
    ///   and capitalized interest cover the targets on their economic dates.
    ///
    /// # Errors
    ///
    /// Returns a validation error for a negative opening balance or malformed terms.
    pub fn new(
        initial: Money,
        opening_date: Date,
        amort: AmortizationSpec,
    ) -> finstack_quant_core::Result<Self> {
        let notional = Self {
            initial,
            opening_date,
            amort,
        };
        notional.validate_structure()?;
        Ok(notional)
    }

    /// Convenience accessor for currency.
    pub fn currency(&self) -> Currency {
        self.initial.currency()
    }

    /// Validate a standalone notional assuming no additional funding for its balloon.
    ///
    /// Available principal for dated repayments and remaining-balance targets is
    /// checked during schedule building, after draws and PIK have been applied.
    ///
    /// # Validation Rules
    ///
    /// - `LinearTo`: Currency must match initial; `final_notional` must be
    ///   non-negative and not exceed initial, even if later funding is expected.
    /// - `StepRemaining`: Dates must be strictly increasing (sorted, no duplicates);
    ///   currencies must match; remaining amounts must be finite and non-negative.
    /// - `PercentOfOriginalPerPeriod` / `PercentOfRemainingPerPeriod`: The exact
    ///   fraction per boundary must be in `[0, 1]`.
    /// - `LinearBetween`: `start` must precede `end`.
    /// - `CustomPrincipal`: Amounts must be finite and non-negative; all
    ///   currencies must match initial. Repayment coverage depends on the live balance.
    /// - `Sculpted`: Dates must be strictly increasing and signed installments
    ///   must be in the notional currency. Available coupon interest is checked at emission.
    /// - `LevelPayment`: `final_notional` and `amortization_periods` are mutually
    ///   exclusive; `amortization_periods` must be positive; `start < end` when both set;
    ///   `final_notional` must be finite, non-negative, and currency-matched.
    /// - `WeightedSchedule`: `weights` must be non-empty, finite, non-negative, with
    ///   strictly positive sum; `start < end` when both set; `final_notional` must be
    ///   finite, non-negative, and currency-matched.
    ///
    /// # Errors
    ///
    /// Returns an error if any validation rule is violated.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        self.validate_structure()?;
        if let Some(target) = self.amort.final_target()
            && target.amount_decimal() > self.initial.amount_decimal()
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "final_notional ({}) cannot exceed initial notional ({}) without additional funding",
                target.amount_decimal(),
                self.initial.amount_decimal()
            )));
        }
        Ok(())
    }

    /// Check intrinsic terms only. Funding is a property of the balance path.
    pub(crate) fn validate_structure(&self) -> finstack_quant_core::Result<()> {
        if self.initial.amount_decimal() < Decimal::ZERO {
            return Err(finstack_quant_core::Error::Validation(format!(
                "initial notional must be non-negative; got {}",
                self.initial.amount_decimal()
            )));
        }
        self.amort
            .validate_for_currency(Some(self.initial.currency()))?;
        if let AmortizationSpec::LinearTo { final_notional } = &self.amort
            && final_notional.amount_decimal() > self.initial.amount_decimal()
        {
            return Err(finstack_quant_core::Error::Validation(
                "LinearTo final_notional cannot exceed initial notional".into(),
            ));
        }
        Ok(())
    }
}

impl AmortizationSpec {
    /// Validate rule-local constraints before a principal has been supplied.
    pub(crate) fn validate(&self) -> finstack_quant_core::Result<()> {
        self.validate_for_currency(
            self.dated_amounts()
                .first()
                .map(|(_, amount)| amount.currency()),
        )
    }

    fn validate_final_notional(
        currency: Option<Currency>,
        rule: &str,
        target: Money,
    ) -> finstack_quant_core::Result<()> {
        if let Some(currency) = currency
            && target.currency() != currency
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{rule} final_notional currency ({}) must match initial currency ({})",
                target.currency(),
                currency
            )));
        }
        let amount = target.amount_decimal();
        if amount < Decimal::ZERO {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{rule} final_notional ({amount}) must be finite and non-negative"
            )));
        }
        Ok(())
    }

    fn validate_for_currency(&self, currency: Option<Currency>) -> finstack_quant_core::Result<()> {
        match self {
            AmortizationSpec::None => Ok(()),
            AmortizationSpec::LinearTo { final_notional } => {
                Self::validate_final_notional(currency, "LinearTo", *final_notional)
            }
            AmortizationSpec::StepRemaining { schedule } => {
                let mut prev_date: Option<Date> = None;

                for (date, remaining) in schedule {
                    if let Some(currency) = currency
                        && remaining.currency() != currency
                    {
                        return Err(finstack_quant_core::Error::Validation(format!(
                            "StepRemaining currency ({}) must match initial currency ({})",
                            remaining.currency(),
                            currency
                        )));
                    }

                    if let Some(pd) = prev_date
                        && *date <= pd
                    {
                        return Err(finstack_quant_core::Error::Validation(format!(
                            "StepRemaining dates must be strictly increasing; found {} after {}",
                            date, pd
                        )));
                    }

                    if remaining.amount_decimal() < Decimal::ZERO {
                        return Err(finstack_quant_core::Error::Validation(format!(
                            "StepRemaining target {} must be finite and non-negative",
                            remaining.amount_decimal()
                        )));
                    }

                    prev_date = Some(*date);
                }
                Ok(())
            }
            AmortizationSpec::PercentOfOriginalPerPeriod { fraction }
            | AmortizationSpec::PercentOfRemainingPerPeriod { fraction } => {
                validate_fraction(*fraction)
            }
            AmortizationSpec::LinearBetween { start, end } => {
                if start >= end {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "LinearBetween start {start} must precede end {end}"
                    )));
                }
                Ok(())
            }
            AmortizationSpec::CustomPrincipal { items } => {
                for (_date, amount) in items {
                    if let Some(currency) = currency
                        && amount.currency() != currency
                    {
                        return Err(finstack_quant_core::Error::Validation(format!(
                            "CustomPrincipal currency ({}) must match initial currency ({})",
                            amount.currency(),
                            currency
                        )));
                    }
                    if amount.amount_decimal() < Decimal::ZERO {
                        return Err(finstack_quant_core::Error::Validation(format!(
                            "CustomPrincipal amounts must be finite and non-negative; got {}",
                            amount.amount_decimal()
                        )));
                    }
                }
                Ok(())
            }
            AmortizationSpec::Sculpted { items } => {
                if items.windows(2).any(|pair| pair[0].0 >= pair[1].0) {
                    return Err(finstack_quant_core::Error::Validation(
                        "Sculpted dates must be strictly increasing".into(),
                    ));
                }
                if items
                    .iter()
                    .any(|(_, amount)| currency.is_some_and(|c| amount.currency() != c))
                {
                    return Err(finstack_quant_core::Error::Validation(
                        "Sculpted installment currency must match initial currency".into(),
                    ));
                }
                Ok(())
            }
            AmortizationSpec::LevelPayment {
                start,
                end,
                final_notional,
                amortization_periods,
                reset_policy: _,
            } => {
                if let (Some(s), Some(e)) = (start, end)
                    && s >= e
                {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "LevelPayment start {s} must precede end {e}"
                    )));
                }
                if final_notional.is_some() && amortization_periods.is_some() {
                    return Err(finstack_quant_core::Error::Validation(
                        "LevelPayment cannot specify both final_notional and amortization_periods"
                            .into(),
                    ));
                }
                if *amortization_periods == Some(0) {
                    return Err(finstack_quant_core::Error::Validation(
                        "LevelPayment amortization_periods must be strictly positive".into(),
                    ));
                }
                if let Some(target) = final_notional {
                    Self::validate_final_notional(currency, "LevelPayment", *target)?;
                }
                Ok(())
            }
            AmortizationSpec::WeightedSchedule {
                start,
                end,
                weights,
                final_notional,
            } => {
                if let (Some(s), Some(e)) = (start, end)
                    && s >= e
                {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "WeightedSchedule start {s} must precede end {e}"
                    )));
                }
                if weights.is_empty() {
                    return Err(finstack_quant_core::Error::Validation(
                        "WeightedSchedule weights must be non-empty".into(),
                    ));
                }
                let mut sum = 0.0;
                for &w in weights {
                    if !w.is_finite() || w < 0.0 {
                        return Err(finstack_quant_core::Error::Validation(format!(
                            "WeightedSchedule weights must be finite and non-negative; got {w}"
                        )));
                    }
                    sum += w;
                }
                if !sum.is_finite() || sum <= 0.0 {
                    return Err(finstack_quant_core::Error::Validation(
                        "WeightedSchedule weights must have a strictly positive sum".into(),
                    ));
                }
                if let Some(target) = final_notional {
                    Self::validate_final_notional(currency, "WeightedSchedule", *target)?;
                }
                Ok(())
            }
        }
    }
}

impl AmortizationSpec {
    /// Construct a fixed share of original principal payable at each coupon boundary.
    ///
    /// # Arguments
    ///
    /// * `fraction` - Exact per-boundary share in `[0, 1]`. A value of `0.05`
    ///   repays 5% of original principal, capped by the outstanding balance.
    ///
    /// # Errors
    ///
    /// Returns a validation error if the fraction lies outside the closed unit interval.
    pub fn percent_of_original_per_period(fraction: Decimal) -> finstack_quant_core::Result<Self> {
        validate_fraction(fraction)?;
        Ok(Self::PercentOfOriginalPerPeriod { fraction })
    }

    /// Construct a declining-balance rule payable at each coupon boundary.
    ///
    /// # Arguments
    ///
    /// * `fraction` - Exact per-boundary share in `[0, 1]`. A value of `0.05`
    ///   repays 5% of the remaining outstanding principal.
    ///
    /// # Errors
    ///
    /// Returns a validation error if the fraction lies outside the closed unit interval.
    pub fn percent_of_remaining_per_period(fraction: Decimal) -> finstack_quant_core::Result<Self> {
        validate_fraction(fraction)?;
        Ok(Self::PercentOfRemainingPerPeriod { fraction })
    }

    /// Explicit balance goal at the end of the active amortization window.
    pub(crate) fn final_target(&self) -> Option<Money> {
        match self {
            Self::LinearTo { final_notional } => Some(*final_notional),
            Self::LevelPayment { final_notional, .. }
            | Self::WeightedSchedule { final_notional, .. } => *final_notional,
            _ => None,
        }
    }

    /// Dated amounts of repayment and remaining balance rules.
    pub(crate) fn dated_amounts(&self) -> &[(Date, Money)] {
        match self {
            Self::StepRemaining { schedule } => schedule,
            Self::CustomPrincipal { items } | Self::Sculpted { items } => items,
            _ => &[],
        }
    }

    /// Optional `(start, end)` economic window bounds for windowed amortization rules.
    pub(crate) fn window_bounds(&self) -> (Option<Date>, Option<Date>) {
        match self {
            Self::LinearBetween { start, end } => (Some(*start), Some(*end)),
            Self::LevelPayment { start, end, .. } | Self::WeightedSchedule { start, end, .. } => {
                (*start, *end)
            }
            _ => (None, None),
        }
    }
}
