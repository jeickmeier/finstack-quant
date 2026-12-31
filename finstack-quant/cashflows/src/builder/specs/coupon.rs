//! Coupon specification types for fixed and floating rate coupons.

use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::types::CurveId;
use rust_decimal::Decimal;

use super::schedule::ScheduleParams;

/// Coupon cashflow type for fixed/floating coupons.
///
/// - `Cash`: 100% paid in cash.
/// - `PIK`: 100% capitalized into principal.
/// - `Split`: pay the quoted cash share and capitalize its exact complement.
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
#[serde(rename_all = "snake_case")]
pub enum CouponType {
    /// Entire coupon paid in cash.
    Cash,
    /// Entire coupon capitalized into principal, rounded once, half-even, to
    /// 12 decimal places.
    Pik,
    /// Coupon split between cash and PIK. The capitalized amount is rounded
    /// once, half-even, to 12 decimal places and cash is the exact remainder.
    #[non_exhaustive]
    Split {
        /// Exact fraction of the coupon paid in cash, in [0, 1].
        #[serde(
            serialize_with = "finstack_quant_core::wire::decimal::serialize",
            deserialize_with = "deserialize_cash_fraction"
        )]
        #[schemars(with = "finstack_quant_core::wire::DecimalWire")]
        cash_fraction: Decimal,
    },
}

fn deserialize_cash_fraction<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Decimal, D::Error> {
    let quote = finstack_quant_core::wire::decimal::deserialize(d)?;
    CouponType::split(quote).map_err(serde::de::Error::custom)?;
    Ok(quote)
}

impl CouponType {
    /// Construct a coupon paid partly in cash and partly capitalized.
    ///
    /// # Arguments
    ///
    /// * `cash_fraction` - Exact decimal share paid in cash in [0, 1].
    ///
    /// # Errors
    ///
    /// Returns a validation error for a share outside this interval.
    pub fn split(cash_fraction: Decimal) -> finstack_quant_core::Result<Self> {
        let coupon = Self::Split { cash_fraction };
        coupon.validate()?;
        Ok(coupon)
    }

    /// Check that the exact quoted cash share lies in [0, 1].
    pub fn validate(self) -> finstack_quant_core::Result<()> {
        if !(Decimal::ZERO..=Decimal::ONE).contains(&self.get_cash_fraction()) {
            return Err(finstack_quant_core::Error::Validation(
                "cash fraction must lie in [0, 1]".into(),
            ));
        }
        Ok(())
    }

    /// Exact share paid in cash, including the Cash and Pik endpoints.
    pub fn get_cash_fraction(self) -> Decimal {
        match self {
            Self::Cash => Decimal::ONE,
            Self::Pik => Decimal::ZERO,
            Self::Split { cash_fraction } => cash_fraction,
        }
    }

    /// Exact complement of the cash share, before rounding posted principal.
    pub fn get_pik_fraction(self) -> Decimal {
        Decimal::ONE - self.get_cash_fraction()
    }

    pub(crate) fn split_parts(self) -> finstack_quant_core::Result<(Decimal, Decimal)> {
        self.validate()?;
        Ok((self.get_cash_fraction(), self.get_pik_fraction()))
    }
}

/// Fixed-rate coupon specification.
///
/// This type combines the coupon quote, payment behavior, and schedule
/// conventions required to emit a fixed-rate leg.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FixedCouponSpec {
    /// Coupon settlement behavior: cash, PIK, or an explicit split of the
    /// coupon amount.
    pub coupon_type: CouponType,
    /// Coupon rate as a decimal (e.g., 0.05 for 5%). Uses Decimal for exact representation.
    #[serde(with = "finstack_quant_core::wire::decimal")]
    #[schemars(with = "finstack_quant_core::wire::DecimalWire")]
    pub rate: Decimal,
    /// Accrual and payment schedule conventions.
    pub schedule: ScheduleParams,
}

/// How the fixings of one accrual period combine into the period rate.
///
/// One canonical enum for every floating leg and coupon: swaps, basis and
/// cross-currency legs, TRS financing, IR futures, FRN / loan / structured
/// credit coupons.
///
/// | Variant | Period rate | Typical use |
/// |---------|-------------|-------------|
/// | `simple` | One term fixing / forward over the period | EURIBOR, Term SOFR, legacy IBOR |
/// | `simple_average` | `(Σ rᵢ·dᵢ) / D` of daily overnight fixings | Averaged overnight loans, Fed-Funds futures |
/// | `compounded_in_arrears` | `[∏(1 + rᵢ·dᵢ/B) − 1]·B/D` | SOFR / SONIA / €STR / TONA OIS (lookback 0) |
/// | `compounded_with_observation_shift` | as above, over a window ending before the period does | ISDA 2021 observation shift |
/// | `compounded_with_rate_cutoff` | as above, last fixings frozen | ARRC lockout / SWPM "Rate Cut-Off Days" |
///
/// `dᵢ` and `D` are calendar days and `B` is the index's day-count basis. The
/// lookback, shift and cut-off are business days and must be non-negative.
///
/// # References
///
/// - ISDA 2021 Definitions, compounded RFR conventions `docs/REFERENCES.md#isda-2021-definitions`
/// - ARRC (2020). "SOFR: A User's Guide." `docs/REFERENCES.md#arrc-sofr-users-guide`
/// - BoE SONIA conventions `docs/REFERENCES.md#boe-sonia-key-features`
///
/// # Examples
///
/// ```
/// use finstack_quant_cashflows::builder::FloatingLegCompounding;
///
/// assert_eq!(FloatingLegCompounding::default(), FloatingLegCompounding::Simple);
/// assert_eq!(
///     FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
///     FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 }
/// );
/// ```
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
pub enum FloatingLegCompounding {
    /// Simple term-rate projection: one fixing or forward over the period.
    ///
    /// `Coupon = Notional × (Forward_Rate + Spread) × DCF`. This is the
    /// simple form assumes unit gearing. Registered overnight indices reject it.
    #[default]
    Simple,

    /// Arithmetic average of daily overnight fixings weighted by accrual days,
    /// `Rate = (Σ rᵢ·dᵢ) / D`, for instruments that contractually specify a
    /// simple-average overnight index.
    SimpleAverage,

    /// Compounded in arrears (overnight RFR rates).
    ///
    /// `Coupon = Notional × [∏(1 + rᵢ·dᵢ/B) − 1]` over the daily observations
    /// of the accrual period.
    CompoundedInArrears {
        /// Business days by which observation dates move backward while the
        /// day-count weights stay on the original accrual dates ("lookback
        /// without observation shift", ISDA 2021 / ARRC). `0` is plain
        /// in-arrears, the cleared-OIS convention.
        #[schemars(range(min = 0, max = 2147483647))]
        lookback_days: u32,
    },

    /// Compounded in arrears with the ISDA 2021 observation shift.
    ///
    /// The observation window runs from `shift_days` business days before the
    /// accrual start to `shift_days` business days before the accrual end. Each
    /// fixing in it carries its own calendar days, and the window's calendar
    /// days annualize the product (`D` in the table above). The rate then pays
    /// on the accrual period's own day-count fraction. An accrual period whose
    /// two ends count back to one date has no window and is an error.
    CompoundedWithObservationShift {
        /// Business days to count back from each end of the accrual period.
        #[schemars(range(min = 0, max = 2147483647))]
        shift_days: u32,
    },

    /// Compounded in arrears with a rate cut-off near the period end.
    ///
    /// The last `cutoff_days` business-day observations are frozen at the
    /// fixing immediately preceding them: for fixings `b_1..b_n` the source is
    /// `b_{n-cutoff}`, so a positive cut-off must leave a preceding fixing.
    /// Reference: ARRC, December 3, 2021 Statement, Appendix A ("Lockout").
    CompoundedWithRateCutoff {
        /// Business days before period end over which the rate is frozen.
        #[schemars(range(min = 0, max = 2147483647))]
        cutoff_days: u32,
    },
}

/// Overnight compounding conventions with explicit observation mechanics.
impl FloatingLegCompounding {
    /// Compounded RFR with an end-of-period rate cut-off.
    ///
    /// # Arguments
    ///
    /// * `cutoff_days` - Business days before period end over which the
    ///   overnight rate is frozen.
    pub fn rate_cutoff(cutoff_days: u32) -> Self {
        Self::CompoundedWithRateCutoff { cutoff_days }
    }

    /// Whether the period rate is built from daily overnight fixings (every
    /// variant except [`Self::Simple`]).
    pub fn is_overnight(&self) -> bool {
        !matches!(self, Self::Simple)
    }
}

/// Where overnight index floors/caps are applied for daily-compounded rates.
#[derive(
    Clone,
    Copy,
    Debug,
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
pub enum OvernightIndexConstraintApplication {
    /// Apply index floors/caps to each sampled daily fixing before compounding.
    ///
    /// This matches common floored SOFR loan conventions.
    #[default]
    Daily,
    /// Apply index floors/caps once to the compounded period index rate.
    ///
    /// This preserves the historical period-level behavior for contracts that
    /// explicitly define floors/caps on the period index rate.
    Period,
}

/// Floating coupon benchmark and exact controls. Simple term requests use
/// the registered benchmark tenor, independently of the payment frequency.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields, remote = "Self")]
pub struct FloatingRateSpec {
    /// Contractual index in the selected annual-decimal fixing snapshot.
    pub index_id: finstack_quant_core::types::IndexId,
    /// Associated projection factor curve, required only for unpublished observations.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub forward_curve_id: Option<CurveId>,

    /// Spread/margin over index in basis points. Uses Decimal for exact representation.
    #[serde(with = "finstack_quant_core::wire::decimal")]
    #[schemars(with = "finstack_quant_core::wire::DecimalWire")]
    pub spread_bp: Decimal,

    /// Gearing/leverage multiplier, applied before the all-in
    /// floor and cap; [`Self::gearing_includes_spread`] sets whether it also
    /// scales the spread.
    ///
    /// Example: gearing = 2.0 with `gearing_includes_spread = true`
    /// doubles `index + spread`.
    ///
    /// **Restriction:** gearing must be strictly positive (`gearing > 0`);
    /// projection rejects zero or negative gearing, so inverse floaters
    /// (negative gearing) are not currently expressible with this field.
    #[serde(with = "finstack_quant_core::wire::decimal")]
    #[schemars(with = "finstack_quant_core::wire::DecimalWire")]
    pub gearing: Decimal,

    /// Whether gearing includes the spread.
    ///
    /// - `true`: `rate = (index + spread) * gearing`
    /// - `false`: `rate = (index * gearing) + spread` (Affine model)
    pub gearing_includes_spread: bool,

    /// Floor on index rate in basis points (applied to index component).
    ///
    /// Example: index_floor_bp = Some(0.0) ensures index rate >= 0%.
    #[serde(default)]
    #[serde(with = "finstack_quant_core::wire::optional_decimal")]
    #[schemars(with = "Option<finstack_quant_core::wire::DecimalWire>")]
    pub index_floor_bp: Option<Decimal>,

    /// Floor on all-in rate in basis points (Min Coupon).
    ///
    /// Applied to the final calculated rate after gearing and spread.
    #[serde(default)]
    #[serde(with = "finstack_quant_core::wire::optional_decimal")]
    #[schemars(with = "Option<finstack_quant_core::wire::DecimalWire>")]
    pub all_in_floor_bp: Option<Decimal>,

    /// Cap on all-in rate in basis points (applied after spread and gearing).
    ///
    /// Example: all_in_cap_bp = Some(1000.0) ensures all-in rate <= 10%.
    #[serde(default)]
    #[serde(with = "finstack_quant_core::wire::optional_decimal")]
    #[schemars(with = "Option<finstack_quant_core::wire::DecimalWire>")]
    pub all_in_cap_bp: Option<Decimal>,

    /// Cap on index rate in basis points (applied to index component).
    #[serde(default)]
    #[serde(with = "finstack_quant_core::wire::optional_decimal")]
    #[schemars(with = "Option<finstack_quant_core::wire::DecimalWire>")]
    pub index_cap_bp: Option<Decimal>,

    /// Index floor/cap application policy for overnight-compounded coupons.
    ///
    /// With changing principal, the builder retains daily compounded-rate
    /// increments. Any bound applied to the final period index or all-in
    /// rate contributes a uniform annual-rate adjustment over the coupon's
    /// contractual accrual time; interim cumulative prefixes are not bounded.

    #[serde(skip_serializing_if = "Option::is_none")]
    pub overnight_index_constraints: Option<OvernightIndexConstraintApplication>,

    /// Term reset lag in business days before the actual parent start. Overnight methods require zero.
    pub reset_lag_days: i32,

    /// Calendar on which the reset lag is counted and overnight rates are
    /// observed.
    ///
    /// When omitted, a registered index uses its own fixing calendar (`sofr`
    /// for `USD-SOFR`) and any other index uses weekends only. The coupon
    /// schedule's calendar never supplies it.
    #[serde(default)]
    pub fixing_calendar_id: Option<finstack_quant_core::types::CalendarId>,

    /// One term fixing (`Simple`) or an explicit overnight aggregation method.
    pub compounding: FloatingLegCompounding,

    /// Day-count basis for the overnight compounding denominator.
    ///
    /// This controls the annualization factor used when compounding daily
    /// overnight fixings: 360 for SOFR and €STR, 365 for SONIA and TONA. It
    /// belongs to the index and never comes from the coupon's accrual day count.
    ///
    /// When `None` and `compounding` is an overnight variant, a registered index
    /// supplies its own day count. An index that is not registered needs an
    /// explicit `Act360` or `Act365F`. A value that contradicts the registered
    /// index is an error. Forbidden for term coupons.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overnight_basis: Option<DayCount>,

    /// Annualization convention for a custom term benchmark. Registered indices
    /// require the registered day count if this is supplied. Custom variable-term
    /// observations require an explicit day count for their own index interval.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index_day_count: Option<DayCount>,
}

impl FloatingRateSpec {
    /// Whether the index floor/cap applies to each overnight observation.
    ///
    /// True for overnight compounding with
    /// [`OvernightIndexConstraintApplication::Daily`]; the period-level rate
    /// composition must then drop the index bounds, which the observation
    /// replay has already applied.
    #[must_use]
    pub fn applies_daily_index_bounds(&self) -> bool {
        self.compounding.is_overnight()
            && self.overnight_index_constraints == Some(OvernightIndexConstraintApplication::Daily)
    }

    /// Fixing calendar identifier in force: [`Self::fixing_calendar_id`] when
    /// set, otherwise the registered index's own fixing calendar, otherwise
    /// `weekends_only`.
    ///
    /// # Errors
    ///
    /// Returns an error if the index convention registry fails to load. The
    /// identifier itself is not resolved here.
    pub fn get_fixing_calendar_id(&self) -> finstack_quant_core::Result<&str> {
        crate::builder::index_conventions::index_fixing_calendar_id(
            self.index_id.as_str(),
            self.fixing_calendar_id.as_deref(),
        )
    }

    /// Registered term-market adjustment, available to products whose contracts
    /// explicitly observe the benchmark on an adjusted publication day.
    /// Custom indices have no registered adjustment.
    pub fn get_term_market_convention(
        &self,
    ) -> finstack_quant_core::Result<Option<finstack_quant_core::dates::BusinessDayConvention>>
    {
        Ok(
            crate::builder::RatePublication::resolve(self.index_id.as_str())?
                .get_term_market_convention(),
        )
    }

    /// Resolve the associated curve identifier for a required projection.
    pub fn get_forward_curve_id(&self) -> finstack_quant_core::Result<&CurveId> {
        self.forward_curve_id
            .as_ref()
            .filter(|id| !id.is_empty() && id.trim() == id.as_str())
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(format!(
                    "no valid projection source for {}",
                    self.index_id
                ))
            })
    }

    /// Validate the denomination of a registered index.
    ///
    /// # Arguments
    ///
    /// * `currency` - Currency in which principal and interest are denominated.
    pub fn validate_currency(
        &self,
        currency: finstack_quant_core::currency::Currency,
    ) -> finstack_quant_core::Result<()> {
        if let Some(index) = crate::builder::index_conventions::index(self.index_id.as_str())?
            && index.currency != currency
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "index {} is denominated in {}, not {currency}",
                self.index_id, index.currency
            )));
        }
        Ok(())
    }

    /// Validate the selected benchmark method, controls and fixing calendar.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        use crate::builder::index_conventions::{index, overnight_index_day_count};
        use finstack_quant_core::Error;
        let id = self.index_id.as_str();
        finstack_quant_core::market_data::fixings::validate_fixing_index_id(id)?;
        crate::builder::RateControls::from_spec(self).validate()?;
        if self.reset_lag_days < 0 {
            return Err(Error::Validation(
                "reset_lag_days must be non-negative".into(),
            ));
        }
        finstack_quant_core::dates::calendar_by_id_strict(self.get_fixing_calendar_id()?)?;
        if self.compounding.is_overnight() {
            if index(id)?.is_some_and(|r| r.tenor.is_some()) {
                return Err(Error::Validation(format!(
                    "{id} is a term index and cannot supply overnight observations"
                )));
            }
            if self.reset_lag_days != 0 {
                return Err(Error::Validation("overnight observations require reset_lag_days = 0; specify offsets in compounding".into()));
            }
            if self.index_day_count.is_some() || self.overnight_index_constraints.is_none() {
                return Err(Error::Validation("overnight coupons require explicit overnight_index_constraints and no term index_day_count".into()));
            }
            overnight_index_day_count(id, self.overnight_basis)?;
            let lag = match self.compounding {
                FloatingLegCompounding::CompoundedInArrears { lookback_days } => lookback_days,
                FloatingLegCompounding::CompoundedWithObservationShift { shift_days } => shift_days,
                FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days } => cutoff_days,
                _ => 0,
            };
            if i32::try_from(lag).is_err() {
                return Err(Error::Validation(
                    "overnight offset exceeds i32::MAX".into(),
                ));
            }
        } else {
            if self.overnight_basis.is_some() || self.overnight_index_constraints.is_some() {
                return Err(Error::Validation(
                    "term coupons reject overnight controls".into(),
                ));
            }
            if index(id)?.is_some_and(|r| r.tenor.is_none()) {
                return Err(Error::Validation(format!(
                    "{id} is an overnight index that fixes daily"
                )));
            }
        }
        Ok(())
    }
}

impl serde::Serialize for FloatingRateSpec {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.validate().map_err(serde::ser::Error::custom)?;
        Self::serialize(self, serializer)
    }
}
impl<'de> serde::Deserialize<'de> for FloatingRateSpec {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = Self::deserialize(deserializer)?;
        value.validate().map_err(serde::de::Error::custom)?;
        Ok(value)
    }
}

/// Floating coupon specification (composes FloatingRateSpec).
///
/// Used by the cashflow builder for instruments with floating rate coupons.
/// Embeds the canonical `FloatingRateSpec` for rate projection and adds
/// coupon-specific settings like payment frequency and PIK behavior.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FloatingCouponSpec {
    /// Floating rate specification (contains index, spread, floor, cap, etc).
    pub rate_spec: FloatingRateSpec,

    /// Coupon type (Cash/PIK/Split).
    pub coupon_type: CouponType,

    /// Accrual and payment schedule conventions.
    pub schedule: ScheduleParams,
}

/// Step-up/step-down coupon specification.
///
/// Defines a coupon that changes rate at specified dates, commonly used
/// in bank capital instruments (AT1/Tier 2) and some agency bonds.
///
/// The rate for each coupon period is determined by the last step date
/// that falls on or before the period start date. If no step has occurred,
/// the initial rate is used.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_core::dates::{Date, DayCount, BusinessDayConvention, StubKind};
/// use finstack_quant_cashflows::builder::{CouponType, ScheduleParams, StepUpCouponSpec};
/// use rust_decimal_macros::dec;
/// use time::Month;
///
/// let spec = StepUpCouponSpec {
///     coupon_type: CouponType::Cash,
///     initial_rate: dec!(0.03),
///     step_schedule: vec![
///         (Date::from_calendar_date(2027, Month::January, 1).unwrap(), dec!(0.04)),
///         (Date::from_calendar_date(2029, Month::January, 1).unwrap(), dec!(0.05)),
///     ],
///     schedule: ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
///         frequency: Tenor::semi_annual(),
///         day_count: DayCount::Thirty360,
///         business_day_convention: BusinessDayConvention::Following,
///         calendar_id: Some("weekends_only".into()),
///         stub: StubKind::None,
///         grid: finstack_quant_core::dates::GridMode::Natural,
///         payment_lag_days: 0,
///         adjust_accrual_dates: false,
///     }).expect("valid schedule conventions"),
/// };
/// ```
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StepUpCouponSpec {
    /// Coupon type (Cash/PIK/Split).
    pub coupon_type: CouponType,
    /// Initial coupon rate (annual, decimal). Used until the first step date.
    #[serde(with = "finstack_quant_core::wire::decimal")]
    #[schemars(with = "finstack_quant_core::wire::DecimalWire")]
    pub initial_rate: Decimal,
    /// Step schedule: (effective_date, new_rate). Must be sorted by date.
    /// Each entry sets the rate from that date forward until the next step.
    ///
    /// **Date convention:** `effective_date` is compared against each
    /// accrual period's *unadjusted* `accrual_start`. Specify dates as
    /// unadjusted accrual-period boundaries (typically the issue date plus
    /// integer multiples of `frequency`); business-day adjustment is not
    /// applied here. An off-cycle change waits for the next raw period start.
    #[schemars(
        with = "Vec<(finstack_quant_core::wire::DateWire, finstack_quant_core::wire::DecimalWire)>"
    )]
    #[serde(with = "step_wire")]
    pub step_schedule: Vec<(Date, Decimal)>,
    /// Accrual and payment schedule conventions.
    pub schedule: ScheduleParams,
}

impl StepUpCouponSpec {
    /// Admit a dated rate program before resolving its contractual windows.
    ///
    /// # Arguments
    ///
    /// * `initial_rate` - Signed annual decimal quote before the first effective date.
    /// * `step_schedule` - Strictly increasing unadjusted effective dates and signed annual decimal quotes.
    /// * `schedule` - Guarded accrual, calendar and payment conventions for the full horizon.
    /// * `coupon_type` - Explicit election applied once to each parent amount.
    pub fn new(
        initial_rate: Decimal,
        step_schedule: Vec<(Date, Decimal)>,
        schedule: ScheduleParams,
        coupon_type: CouponType,
    ) -> finstack_quant_core::Result<Self> {
        coupon_type.validate()?;
        crate::builder::coupon_api::valid_step_dates(
            "StepUp coupon schedule",
            step_schedule.iter().map(|step| step.0),
        )?;
        Ok(Self {
            initial_rate,
            step_schedule,
            schedule,
            coupon_type,
        })
    }
}

mod step_wire {
    use super::{Date, Decimal};
    use finstack_quant_core::wire::{DateWire, DecimalWire};
    use serde::{Deserialize, Deserializer, Serializer};

    pub(super) fn serialize<S: Serializer>(
        steps: &[(Date, Decimal)],
        s: S,
    ) -> Result<S::Ok, S::Error> {
        crate::builder::coupon_api::valid_step_dates(
            "StepUp coupon schedule",
            steps.iter().map(|step| step.0),
        )
        .map_err(serde::ser::Error::custom)?;
        s.collect_seq(steps.iter().map(|&(d, r)| (DateWire(d), DecimalWire(r))))
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        d: D,
    ) -> Result<Vec<(Date, Decimal)>, D::Error> {
        let steps = Vec::<(DateWire, DecimalWire)>::deserialize(d)?;
        crate::builder::coupon_api::valid_step_dates(
            "StepUp coupon schedule",
            steps.iter().map(|(date, _)| date.0),
        )
        .map_err(serde::de::Error::custom)?;
        Ok(steps
            .into_iter()
            .map(|(date, rate)| (date.0, rate.0))
            .collect())
    }
}
