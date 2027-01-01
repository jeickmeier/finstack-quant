//! Thin facade for bond cashflow specification.
//!
//! This module provides a clean, ergonomic API for bonds by wrapping the canonical
//! builder coupon specs (`FixedCouponSpec`, `FloatingCouponSpec`) with convenience
//! constructors that apply sensible defaults.
//!
//! # Features
//!
//! - Fixed-rate bonds with configurable coupon rates and frequencies
//! - Floating-rate notes (FRNs) with index spreads and margins
//! - Amortizing bonds with custom principal repayment schedules
//! - Step-up/step-down coupon bonds with scheduled rate changes
//! - Full parity with builder coupon specs (floors/caps, BDC, calendars, PIK, etc.)
//!
//! # Examples
//!
//! ```rust
//! use finstack_quant_valuations_fixed_income::bond::CashflowSpec;
//! use finstack_quant_core::dates::{Tenor, DayCount};
//!
//! // Fixed-rate bond: 5% annual coupon, semi-annual payments
//! let fixed = CashflowSpec::fixed(0.05, Tenor::semi_annual(), DayCount::Thirty360)
//!     .expect("5% is a finite coupon");
//!
//! // Floating-rate note: SOFR + 200bps, quarterly payments, registry reset lag
//! let floating = CashflowSpec::floating(
//!     "USD-SOFR-3M",
//!     200.0, // margin in basis points
//!     Tenor::quarterly(),
//!     DayCount::Act360,
//!     None,
//! )
//! .expect("200bps is a finite margin");
//! ```
//!
//! # See Also
//!
//! - [`crate::bond::Bond`] for bond construction using cashflow specs
//! - [`finstack_quant_cashflows::builder`] for full builder coupon specifications

use finstack_quant_cashflows::builder::{
    AmortizationSpec, CashFlowSchedule, CompiledCashFlowPlan, CouponType, FixedCouponSpec,
    FloatingCouponSpec, FloatingRateSpec, PrincipalExchange, StepUpCouponSpec,
};
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use finstack_quant_core::types::IndexId;
use finstack_quant_valuations_core::market::conventions::ConventionRegistry;
use finstack_quant_valuations_core::market::conventions::{RateIndexConventions, RateIndexKind};
use rust_decimal::Decimal;

fn rate_index_defaults(forward_curve_id: &CurveId) -> Option<RateIndexConventions> {
    let registry = ConventionRegistry::try_global().ok()?;
    let id = IndexId::new(forward_curve_id.as_str());
    registry.require_rate_index(&id).ok().cloned()
}

/// Couponless (zero-coupon) principal-only bond specification
/// (VALUATIONS-BONDS-01 §1–§2).
///
/// Compiles only the contractual principal exchange (initial draw and literal
/// maturity redemption) without synthesizing a `0.0` fixed coupon schedule.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ZeroCouponSpec {
    /// Day count convention used for yield and quote-time measurement.
    pub day_count: DayCount,
    /// Nominal yield compounding reference frequency (e.g., `Tenor::annual()`).
    pub frequency: Tenor,
    /// Business-day convention for settlement / exercise date adjustments.
    pub business_day_convention: BusinessDayConvention,
    /// Optional holiday calendar identifier for business-day adjustments.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub calendar_id: Option<finstack_quant_core::types::CalendarId>,
}

/// Supplied validated cashflow schedule (single tagged election replacing the
/// competing `Bond::custom_cashflows` override per VALUATIONS-BONDS-01 §1, §3).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CustomCashflowSpec {
    /// Pre-built validated contractual cashflow schedule.
    pub schedule: CashFlowSchedule,
    /// Optional explicit schedule conventions (day count, nominal frequency,
    /// BDC, calendar) for downstream quote/yield/settlement consumers. Never
    /// inferred from modal payment gaps.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conventions: Option<finstack_quant_cashflows::builder::ScheduleParams>,
}

/// Thin facade over canonical builder coupon specs for bond cashflows.
///
/// Wraps `FixedCouponSpec`, `FloatingCouponSpec`, `StepUpCouponSpec`,
/// amortizing structures, genuine couponless (`ZeroCoupon`), and supplied
/// schedules (`Custom`) as one single tagged election on [`crate::bond::Bond`].
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CashflowSpec {
    /// Fixed-rate bond using the canonical `FixedCouponSpec`.
    Fixed(FixedCouponSpec),

    /// Floating-rate note using the canonical `FloatingCouponSpec`.
    Floating(FloatingCouponSpec),

    /// Step-up/step-down coupon bond with scheduled rate changes.
    StepUp(StepUpCouponSpec),

    /// Amortizing bond (principal payments during life).
    Amortizing {
        /// Base cashflow specification (fixed or floating).
        base: Box<CashflowSpec>,
        /// Amortization schedule.
        schedule: AmortizationSpec,
    },

    /// Couponless (zero-coupon) principal-only bond (no synthetic zero coupon).
    ZeroCoupon(ZeroCouponSpec),

    /// Pre-built validated cashflow schedule (single tagged election replacing
    /// the retired `Bond::custom_cashflows` field).
    Custom(Box<CustomCashflowSpec>),
}

/// Coupon schedule shared by the convenience constructors: Following,
/// short-front stub, no end-of-month roll, no payment lag, unadjusted accrual.
fn default_schedule(
    frequency: Tenor,
    day_count: DayCount,
    calendar_id: &str,
) -> finstack_quant_core::Result<finstack_quant_cashflows::builder::ScheduleParams> {
    finstack_quant_cashflows::builder::ScheduleParams::new(
        finstack_quant_cashflows::builder::ScheduleParamsInput {
            frequency,
            day_count,
            business_day_convention: BusinessDayConvention::Following,
            calendar_id: Some(calendar_id.into()),
            stub: StubKind::ShortFront,
            grid: finstack_quant_core::dates::GridMode::Natural,
            payment_lag_days: 0,
            adjust_accrual_dates: false,
        },
    )
}

impl CashflowSpec {
    pub(super) fn floating_spec(
        forward_curve_id: CurveId,
        spread_bp: Decimal,
        frequency: Tenor,
        day_count: DayCount,
        reset_lag_days: Option<i32>,
    ) -> finstack_quant_core::Result<Self> {
        let defaults = rate_index_defaults(&forward_curve_id);
        let reset_lag_days = reset_lag_days.unwrap_or_else(|| {
            defaults
                .as_ref()
                .map(|conv| conv.default_reset_lag_days)
                .unwrap_or(2)
        });
        // An overnight index accrues from daily fixings on its own calendar.
        let overnight = defaults
            .as_ref()
            .filter(|conv| conv.kind == RateIndexKind::OvernightRfr);
        let compounding = overnight.and_then(|conv| conv.ois_compounding);
        let overnight_basis = overnight.map(|conv| conv.day_count);
        let fixing_calendar_id = overnight.map(|conv| conv.fixing_calendar_id.as_str().into());
        let custom_basis = defaults.is_none().then_some(day_count);
        let calendar_id = defaults
            .map(|conv| conv.market_calendar_id)
            .unwrap_or_else(|| "weekends_only".to_string());
        Ok(Self::Floating(FloatingCouponSpec {
            rate_spec: FloatingRateSpec {
                index_id: forward_curve_id.as_str().into(),
                forward_curve_id: Some(forward_curve_id),
                spread_bp,
                gearing: Decimal::ONE,
                gearing_includes_spread: true,
                index_floor_bp: None,
                all_in_cap_bp: None,
                all_in_floor_bp: None,
                index_cap_bp: None,
                overnight_index_constraints: compounding.map(|_| {
                    finstack_quant_cashflows::builder::OvernightIndexConstraintApplication::Daily
                }),
                reset_lag_days,
                fixing_calendar_id,
                compounding: compounding
                    .unwrap_or(finstack_quant_cashflows::builder::FloatingLegCompounding::Simple),
                overnight_basis,
                index_day_count: custom_basis,
            },
            coupon_type: CouponType::Cash,
            schedule: default_schedule(frequency, day_count, &calendar_id)?,
        }))
    }

    fn fixed_spec(
        rate: Decimal,
        frequency: Tenor,
        day_count: DayCount,
    ) -> finstack_quant_core::Result<FixedCouponSpec> {
        Ok(FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate,
            schedule: default_schedule(frequency, day_count, "weekends_only")?,
        })
    }

    /// Create a fixed-rate specification with sensible defaults.
    ///
    /// # Arguments
    ///
    /// * `coupon` - Annual coupon rate as decimal (e.g., 0.05 for 5%)
    /// * `frequency` - Payment frequency (e.g., `Tenor::semi_annual()`)
    /// * `day_count` - Day count convention (e.g., `DayCount::Thirty360`)
    ///
    /// # Defaults
    ///
    /// - `coupon_type`: Cash (100% cash payment)
    /// - `business_day_convention`: Following
    /// - `stub`: ShortFront
    /// - `calendar_id`: "weekends_only"
    ///
    /// # Returns
    ///
    /// A `CashflowSpec::Fixed` variant with the specified coupon rate, frequency, and day count.
    ///
    /// # Errors
    ///
    /// Returns a validation error if `coupon` is not finite (`NaN`, `±inf`) or
    /// is too large to represent as a `Decimal`.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use finstack_quant_valuations_fixed_income::bond::CashflowSpec;
    /// use finstack_quant_core::dates::{Tenor, DayCount};
    ///
    /// // US Treasury-style: 4% coupon, semi-annual, 30/360
    /// let spec = CashflowSpec::fixed(0.04, Tenor::semi_annual(), DayCount::Thirty360)
    ///     .expect("4% is a finite coupon");
    /// ```
    ///
    /// # See Also
    ///
    /// For full control (PIK, custom calendars, stubs), construct `FixedCouponSpec` directly
    /// and wrap in `CashflowSpec::Fixed(...)`.
    pub fn fixed(
        coupon: f64,
        frequency: Tenor,
        day_count: DayCount,
    ) -> finstack_quant_core::Result<Self> {
        let rate = finstack_quant_core::decimal::f64_to_decimal(coupon)?;
        Ok(Self::Fixed(Self::fixed_spec(rate, frequency, day_count)?))
    }

    /// Create a floating-rate specification with sensible defaults.
    ///
    /// # Arguments
    ///
    /// * `forward_curve_id` - Forward curve and rate index identifier: a term
    ///   index (e.g., "USD-SOFR-3M") or an overnight index (e.g., "USD-SOFR")
    /// * `spread_bp` - Spread over index in basis points (e.g., 200.0 for 200bps)
    /// * `frequency` - Payment frequency (e.g., `Tenor::quarterly()`)
    /// * `day_count` - Day count convention (e.g., `DayCount::Act360`)
    /// * `reset_lag_days` - Business days before period start the rate fixes;
    ///   `None` takes the rate-index registry default (for example T-0 for
    ///   `AUD-BBSW-3M`), T-2 for unregistered indices. A registered term index
    ///   applies its publication adjustment after the lag, including T-0,
    ///   without changing the coupon accrual dates. For an overnight index it
    ///   moves only the reported reset date, not the daily observations
    ///
    /// # Defaults
    ///
    /// - `coupon_type`: Cash (100% cash payment)
    /// - `gearing`: 1.0
    /// - `index_floor_bp`: None
    /// - `all_in_cap_bp`: None
    /// - `business_day_convention`: Following
    /// - `stub`: ShortFront
    /// - `calendar_id`: Market default from index registry (fallback: "weekends_only")
    /// - `compounding`, `overnight_basis`, `fixing_calendar_id`: for a registered
    ///   overnight index, the registry's method, day count and fixing calendar
    ///   (`USD-SOFR`: compounded in arrears with no lookback, Act/360, `sofr`);
    ///   unset for a term index
    ///
    /// # Market Conventions for Reset Lag
    ///
    /// Different indices use different reset lag conventions:
    /// - **Term SOFR** (`USD-SOFR-3M`): T-2 (2 business days before period start)
    /// - **Overnight SOFR** (`USD-SOFR`): T-0, observed daily
    /// - **EURIBOR**: T-2
    /// - **LIBOR (historical)**: T-0 to T-2 depending on currency
    /// - **SONIA**: T-0 (same day)
    /// - **BBSW**: T-0 (same day)
    ///
    /// # Returns
    ///
    /// A `CashflowSpec::Floating` variant with the specified index, margin, frequency, and day count.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use finstack_quant_valuations_fixed_income::bond::CashflowSpec;
    /// use finstack_quant_core::dates::{Tenor, DayCount};
    /// use finstack_quant_core::types::CurveId;
    ///
    /// // FRN: 3M SOFR + 200bps, quarterly payments (default T-2 reset)
    /// let spec = CashflowSpec::floating(
    ///     CurveId::new("USD-SOFR-3M"),
    ///     200.0,  // 200 basis points
    ///     Tenor::quarterly(),
    ///     DayCount::Act360,
    ///     None,
    /// )
    /// .expect("200bps is a finite margin");
    ///
    /// // SONIA-linked FRN with a T-0 (same-day) fixing
    /// let sonia = CashflowSpec::floating(
    ///     CurveId::new("GBP-SONIA"),
    ///     150.0,
    ///     Tenor::quarterly(),
    ///     DayCount::Act365F,
    ///     Some(0),
    /// )
    /// .expect("150bps is a finite margin");
    /// ```
    ///
    /// # Errors
    ///
    /// Returns a validation error if `spread_bp` is not finite or not
    /// representable as a `Decimal`.
    ///
    /// # See Also
    ///
    /// - For full control (floors/caps/gearing), construct `FloatingCouponSpec` directly
    ///   and wrap in `CashflowSpec::Floating(...)`.
    pub fn floating(
        forward_curve_id: impl Into<CurveId>,
        spread_bp: f64,
        frequency: Tenor,
        day_count: DayCount,
        reset_lag_days: Option<i32>,
    ) -> finstack_quant_core::Result<Self> {
        let spread_bp = finstack_quant_core::decimal::f64_to_decimal(spread_bp)?;
        Self::floating_spec(
            forward_curve_id.into(),
            spread_bp,
            frequency,
            day_count,
            reset_lag_days,
        )
    }

    /// Create a step-up coupon specification with sensible defaults.
    ///
    /// # Arguments
    ///
    /// * `initial_rate` - Initial annual coupon rate as decimal (e.g., 0.03 for 3%)
    /// * `steps` - Schedule of (date, new_rate) pairs, sorted by date
    /// * `frequency` - Payment frequency
    /// * `day_count` - Day count convention
    ///
    /// # Defaults
    ///
    /// - `coupon_type`: Cash (100% cash payment)
    /// - `business_day_convention`: Following
    /// - `stub`: ShortFront
    /// - `calendar_id`: "weekends_only"
    ///
    /// # Examples
    ///
    /// ```rust
    /// use finstack_quant_valuations_fixed_income::bond::CashflowSpec;
    /// use finstack_quant_core::dates::{Date, Tenor, DayCount};
    /// use time::Month;
    ///
    /// // Bond: 3% for years 1-3, then 4.5% for years 4-5
    /// let step_date = Date::from_calendar_date(2028, Month::January, 15).unwrap();
    /// let spec = CashflowSpec::step_up(
    ///     0.03,
    ///     vec![(step_date, 0.045)],
    ///     Tenor::semi_annual(),
    ///     DayCount::Thirty360,
    /// )
    /// .expect("3%/4.5% are finite coupons");
    /// ```
    ///
    /// # Errors
    ///
    /// Returns a validation error if the initial rate or any step rate is not
    /// finite (`NaN`, `±inf`) or is not representable as a `Decimal`.
    pub fn step_up(
        initial_rate: f64,
        steps: Vec<(finstack_quant_core::dates::Date, f64)>,
        frequency: Tenor,
        day_count: DayCount,
    ) -> finstack_quant_core::Result<Self> {
        let initial = finstack_quant_core::decimal::f64_to_decimal(initial_rate)?;
        let step_schedule: Vec<(finstack_quant_core::dates::Date, Decimal)> = steps
            .into_iter()
            .map(|(d, r)| Ok((d, finstack_quant_core::decimal::f64_to_decimal(r)?)))
            .collect::<finstack_quant_core::Result<Vec<_>>>()?;

        Ok(Self::StepUp(StepUpCouponSpec {
            coupon_type: CouponType::Cash,
            initial_rate: initial,
            step_schedule,
            schedule: default_schedule(frequency, day_count, "weekends_only")?,
        }))
    }

    /// Create an amortizing bond specification.
    ///
    /// Combines a base cashflow specification (fixed or floating) with an amortization
    /// schedule that specifies principal repayments during the bond's life.
    ///
    /// # Arguments
    ///
    /// * `base` - Base cashflow specification (fixed or floating) for coupon payments
    /// * `schedule` - Amortization schedule specifying principal repayment dates and amounts
    ///
    /// # Returns
    ///
    /// A `CashflowSpec::Amortizing` variant combining the base spec with the amortization schedule.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use finstack_quant_valuations_fixed_income::bond::CashflowSpec;
    /// use finstack_quant_cashflows::builder::AmortizationSpec;
    /// use finstack_quant_core::dates::{Tenor, DayCount, Date};
    /// use finstack_quant_core::money::Money;
    /// use finstack_quant_core::currency::Currency;
    /// use time::Month;
    ///
    /// // Base fixed-rate spec
    /// let base = CashflowSpec::fixed(0.05, Tenor::annual(), DayCount::Act365F)
    ///     .expect("5% is a finite coupon");
    ///
    /// // Amortization: 1/3 principal each year
    /// let step1 = Date::from_calendar_date(2026, Month::January, 1).unwrap();
    /// let step2 = Date::from_calendar_date(2027, Month::January, 1).unwrap();
    /// let maturity = Date::from_calendar_date(2028, Month::January, 1).unwrap();
    /// let amort = AmortizationSpec::StepRemaining {
    ///     schedule: vec![
    ///         (step1, Money::new(333_333.33, Currency::USD).expect("valid money fixture")),
    ///         (step2, Money::new(666_666.67, Currency::USD).expect("valid money fixture")),
    ///         (maturity, Money::from((0_i64, Currency::USD))),
    ///     ],
    /// };
    ///
    /// let amortizing_spec = CashflowSpec::amortizing(base, amort);
    /// ```
    pub fn amortizing(base: CashflowSpec, schedule: AmortizationSpec) -> Self {
        Self::Amortizing {
            base: Box::new(base),
            schedule,
        }
    }

    /// Create a genuine couponless (zero-coupon) specification without
    /// synthesizing a `0.0` fixed coupon leg (VALUATIONS-BONDS-01 §2).
    ///
    /// # Arguments
    ///
    /// * `day_count` - Day count convention for quote/yield time measurement.
    /// * `frequency` - Nominal yield compounding reference frequency.
    /// * `business_day_convention` - Business-day adjustment convention.
    /// * `calendar_id` - Optional holiday calendar identifier.
    pub fn zero_coupon(
        day_count: DayCount,
        frequency: Tenor,
        business_day_convention: BusinessDayConvention,
        calendar_id: Option<finstack_quant_core::types::CalendarId>,
    ) -> Self {
        Self::ZeroCoupon(ZeroCouponSpec {
            day_count,
            frequency,
            business_day_convention,
            calendar_id,
        })
    }

    /// Create a supplied validated cashflow schedule specification without
    /// explicit quote/yield schedule conventions.
    ///
    /// # Arguments
    ///
    /// * `schedule` - Pre-built validated contractual cashflow schedule.
    pub fn custom(schedule: CashFlowSchedule) -> Self {
        Self::Custom(Box::new(CustomCashflowSpec {
            schedule,
            conventions: None,
        }))
    }

    /// Create a supplied validated cashflow schedule specification with
    /// explicit quote/yield/settlement schedule conventions.
    ///
    /// # Arguments
    ///
    /// * `schedule` - Pre-built validated contractual cashflow schedule.
    /// * `conventions` - Explicit schedule parameters (day count, frequency,
    ///   BDC, calendar) for downstream quote/settlement consumers.
    pub fn custom_with_conventions(
        schedule: CashFlowSchedule,
        conventions: finstack_quant_cashflows::builder::ScheduleParams,
    ) -> Self {
        Self::Custom(Box::new(CustomCashflowSpec {
            schedule,
            conventions: Some(conventions),
        }))
    }

    /// Return the supplied schedule when this spec is [`CashflowSpec::Custom`].
    pub fn custom_schedule(&self) -> Option<&CashFlowSchedule> {
        match self {
            Self::Custom(spec) => Some(&spec.schedule),
            _ => None,
        }
    }

    /// Whether this spec is a supplied custom cashflow schedule.
    pub fn is_custom(&self) -> bool {
        matches!(self, Self::Custom(_))
    }

    /// Whether this spec is a genuine couponless zero-coupon bond.
    pub fn is_zero_coupon(&self) -> bool {
        matches!(self, Self::ZeroCoupon(_))
    }

    /// Get the payment/reference frequency from this specification, if defined.
    ///
    /// Returns `None` for a bare [`CashflowSpec::Custom`] without explicit
    /// `conventions` (frequency is never inferred from modal payment gaps).
    pub fn try_frequency(&self) -> Option<Tenor> {
        match self {
            Self::Fixed(spec) => Some(spec.schedule.get_frequency()),
            Self::Floating(spec) => Some(spec.schedule.get_frequency()),
            Self::StepUp(spec) => Some(spec.schedule.get_frequency()),
            Self::Amortizing { base, .. } => base.try_frequency(),
            Self::ZeroCoupon(spec) => Some(spec.frequency),
            Self::Custom(spec) => spec.conventions.as_ref().map(|s| s.get_frequency()),
        }
    }

    /// Get the payment frequency from this specification.
    ///
    /// For bare [`CashflowSpec::Custom`] specs without explicit conventions,
    /// prefer [`Self::try_frequency`].
    pub fn frequency(&self) -> Tenor {
        self.try_frequency().unwrap_or_else(Tenor::annual)
    }

    /// Get the day count convention from this specification, if defined.
    ///
    /// Returns `None` for a bare [`CashflowSpec::Custom`] without explicit
    /// `conventions`.
    pub fn try_day_count(&self) -> Option<DayCount> {
        match self {
            Self::Fixed(spec) => Some(spec.schedule.get_day_count()),
            Self::Floating(spec) => Some(spec.schedule.get_day_count()),
            Self::StepUp(spec) => Some(spec.schedule.get_day_count()),
            Self::Amortizing { base, .. } => base.try_day_count(),
            Self::ZeroCoupon(spec) => Some(spec.day_count),
            Self::Custom(spec) => spec.conventions.as_ref().map(|s| s.get_day_count()),
        }
    }

    /// Get the day count convention from this specification.
    ///
    /// For bare [`CashflowSpec::Custom`] specs without explicit conventions,
    /// prefer [`Self::try_day_count`].
    pub fn day_count(&self) -> DayCount {
        self.try_day_count().unwrap_or(DayCount::Act365F)
    }

    /// Business-day convention of the cashflow specification, if defined.
    pub(crate) fn business_day_convention(&self) -> Option<BusinessDayConvention> {
        match self {
            Self::Fixed(spec) => Some(spec.schedule.get_business_day_convention()),
            Self::Floating(spec) => Some(spec.schedule.get_business_day_convention()),
            Self::StepUp(spec) => Some(spec.schedule.get_business_day_convention()),
            Self::Amortizing { base, .. } => base.business_day_convention(),
            Self::ZeroCoupon(spec) => Some(spec.business_day_convention),
            Self::Custom(spec) => spec
                .conventions
                .as_ref()
                .map(|s| s.get_business_day_convention()),
        }
    }

    /// Calendar identifier of the cashflow specification, if defined.
    pub(crate) fn calendar_id(&self) -> Option<&str> {
        match self {
            Self::Fixed(spec) => spec.schedule.get_calendar_id().map(|id| id.as_str()),
            Self::Floating(spec) => spec.schedule.get_calendar_id().map(|id| id.as_str()),
            Self::StepUp(spec) => spec.schedule.get_calendar_id().map(|id| id.as_str()),
            Self::Amortizing { base, .. } => base.calendar_id(),
            Self::ZeroCoupon(spec) => spec.calendar_id.as_deref(),
            Self::Custom(spec) => spec
                .conventions
                .as_ref()
                .and_then(|s| s.get_calendar_id().map(|id| id.as_str())),
        }
    }

    /// Schedule conventions of the coupon leg (the base leg for amortizing
    /// specs), when this spec carries a coupon schedule.
    pub fn try_schedule(&self) -> Option<&finstack_quant_cashflows::builder::ScheduleParams> {
        match self {
            Self::Fixed(spec) => Some(&spec.schedule),
            Self::Floating(spec) => Some(&spec.schedule),
            Self::StepUp(spec) => Some(&spec.schedule),
            Self::Amortizing { base, .. } => base.try_schedule(),
            Self::ZeroCoupon(_) => None,
            Self::Custom(spec) => spec.conventions.as_ref(),
        }
    }

    /// Require schedule conventions for calculations that depend on a
    /// contractual coupon grid (e.g., ICMA, Moosmüller, generated period roll).
    pub(crate) fn require_schedule(
        &self,
    ) -> finstack_quant_core::Result<&finstack_quant_cashflows::builder::ScheduleParams> {
        self.try_schedule().ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "bond cashflow specification does not carry a contractual coupon schedule"
                    .to_string(),
            )
        })
    }

    /// Mutable schedule conventions of the coupon leg (the base leg for
    /// amortizing specs), when this spec carries one.
    pub(crate) fn try_schedule_mut(
        &mut self,
    ) -> Option<&mut finstack_quant_cashflows::builder::ScheduleParams> {
        match self {
            Self::Fixed(spec) => Some(&mut spec.schedule),
            Self::Floating(spec) => Some(&mut spec.schedule),
            Self::StepUp(spec) => Some(&mut spec.schedule),
            Self::Amortizing { base, .. } => base.try_schedule_mut(),
            Self::ZeroCoupon(_) => None,
            Self::Custom(spec) => spec.conventions.as_mut(),
        }
    }

    /// Coupon payment mode of the underlying leg, including amortizing bonds.
    pub(crate) fn coupon_type(&self) -> finstack_quant_cashflows::builder::CouponType {
        match self {
            Self::Fixed(spec) => spec.coupon_type,
            Self::Floating(spec) => spec.coupon_type,
            Self::StepUp(spec) => spec.coupon_type,
            Self::Amortizing { base, .. } => base.coupon_type(),
            Self::ZeroCoupon(_) | Self::Custom(_) => CouponType::Cash,
        }
    }

    /// Convert the coupon leg to pay entirely in cash.
    ///
    /// Sets `coupon_type` to [`CouponType::Cash`] on the fixed, floating or
    /// step-up coupon spec (the base spec for amortizing bonds), so PIK and
    /// split coupons no longer capitalize into principal. Rates, schedules
    /// and amortization are unchanged.
    ///
    /// [`CouponType::Cash`]: finstack_quant_cashflows::builder::CouponType::Cash
    pub(crate) fn make_cash_pay(&mut self) {
        use finstack_quant_cashflows::builder::CouponType;
        match self {
            Self::Fixed(spec) => spec.coupon_type = CouponType::Cash,
            Self::Floating(spec) => spec.coupon_type = CouponType::Cash,
            Self::StepUp(spec) => spec.coupon_type = CouponType::Cash,
            Self::Amortizing { base, .. } => base.make_cash_pay(),
            Self::ZeroCoupon(_) | Self::Custom(_) => {}
        }
    }

    /// Floating coupon leg, when the coupon leg is floating (directly or as
    /// the base of an amortizing spec).
    pub(crate) fn floating_coupon_spec(&self) -> Option<&FloatingCouponSpec> {
        match self {
            Self::Floating(spec) => Some(spec),
            Self::Amortizing { base, .. } => base.floating_coupon_spec(),
            Self::Fixed(_) | Self::StepUp(_) | Self::ZeroCoupon(_) | Self::Custom(_) => None,
        }
    }

    /// Fixed coupon leg, when the coupon leg is fixed (directly or as the base
    /// of an amortizing spec).
    pub(crate) fn fixed_coupon_spec(&self) -> Option<&FixedCouponSpec> {
        match self {
            Self::Fixed(spec) => Some(spec),
            Self::Amortizing { base, .. } => base.fixed_coupon_spec(),
            Self::Floating(_) | Self::StepUp(_) | Self::ZeroCoupon(_) | Self::Custom(_) => None,
        }
    }

    /// Floating-rate terms of the coupon leg, when it is floating (directly or
    /// as the base of an amortizing spec).
    pub(crate) fn floating_rate_spec(&self) -> Option<&FloatingRateSpec> {
        self.floating_coupon_spec().map(|spec| &spec.rate_spec)
    }

    /// Compile the contractual schedule shared by straight and convertible bonds.
    ///
    /// # Arguments
    ///
    /// * `notional` - Opening par amount in the bond currency.
    /// * `issue` - Original funding and accrual start date.
    /// * `maturity` - Unadjusted contractual maturity and final redemption date.
    pub(crate) fn compile_plan(
        &self,
        notional: Money,
        issue: Date,
        maturity: Date,
    ) -> finstack_quant_core::Result<CompiledCashFlowPlan> {
        let (coupon, amortization) = match self {
            Self::Amortizing { base, schedule } => (base.as_ref(), schedule.clone()),
            _ => (self, AmortizationSpec::None),
        };
        let mut builder = CashFlowSchedule::builder();
        let _ = builder
            .principal(notional, issue, issue, maturity)?
            .principal_exchange(PrincipalExchange::InitialAndFinal)?
            .amortization(amortization)?;
        match coupon {
            Self::Fixed(spec) => {
                let _ = builder.fixed_cf(spec.clone())?;
            }
            Self::Floating(spec) => {
                let _ = builder.floating_cf(spec.clone())?;
            }
            Self::StepUp(spec) => {
                let _ = builder.step_up_cf(spec.clone())?;
            }
            Self::ZeroCoupon(_) => {
                // Genuine couponless principal-only generation: literal
                // `(issue, maturity)` principal exchange with zero synthetic
                // coupon rows (VALUATIONS-BONDS-01 §2).
            }
            Self::Custom(_) => {
                return Err(finstack_quant_core::Error::Validation(
                    "custom cashflow schedule does not compile a generated plan".to_string(),
                ));
            }
            Self::Amortizing { .. } => {
                return Err(finstack_quant_core::Error::Validation(
                    "amortizing cashflow spec cannot nest another amortizing spec".to_string(),
                ));
            }
        }
        let plan = builder.compile_plan()?;
        // FRNs observe the registered term market's publication calendar,
        // independently of payment adjustment on the bond's own calendar.
        if let Self::Floating(spec) = coupon
            && let Some(convention) = spec.rate_spec.get_term_market_convention()?
        {
            return plan.with_term_fixing_convention(convention);
        }
        Ok(plan)
    }

    /// Get the fixed annual coupon rate, if this specification has one.
    ///
    /// # Returns
    ///
    /// - `Some(rate)` for fixed-rate bonds (the coupon as a decimal, e.g. `0.05`).
    /// - `Some(initial_rate)` for step-up bonds (the rate in force at issue).
    /// - `Some(0.0)` for genuine zero-coupon bonds.
    /// - `Some(..)` for amortizing bonds whose base leg is fixed/step-up/zero-coupon.
    /// - `None` for floating-rate and bare custom-schedule bonds.
    ///
    /// This is used by conventions (e.g. the CME bond-future conversion factor)
    /// that require the security's stated annual coupon.
    pub fn fixed_coupon_rate(&self) -> Option<f64> {
        match self {
            Self::Fixed(spec) => f64::try_from(spec.rate).ok(),
            Self::StepUp(spec) => f64::try_from(spec.initial_rate).ok(),
            Self::ZeroCoupon(_) => Some(0.0),
            Self::Floating(_) | Self::Custom(_) => None,
            Self::Amortizing { base, .. } => base.fixed_coupon_rate(),
        }
    }

    /// Stated coupon of a plain `Fixed` or `ZeroCoupon` spec as a decimal (`0.05` = 5%).
    ///
    /// Returns `Ok(None)` for step-up, floating, amortizing, and custom specs,
    /// so callers choose whether those shapes are an error or fall back.
    ///
    /// # Errors
    ///
    /// Returns a validation error when the `Decimal` rate is not
    /// representable as `f64`, instead of coercing it to zero.
    pub(crate) fn plain_fixed_rate(&self) -> finstack_quant_core::Result<Option<f64>> {
        match self {
            Self::Fixed(spec) => f64::try_from(spec.rate).map(Some).map_err(|_| {
                finstack_quant_core::Error::Validation(format!(
                    "fixed coupon rate {} is not representable as f64",
                    spec.rate
                ))
            }),
            Self::ZeroCoupon(_) => Ok(Some(0.0)),
            Self::Floating(_) | Self::StepUp(_) | Self::Amortizing { .. } | Self::Custom(_) => {
                Ok(None)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::dates::Date;
    use time::Month;

    #[test]
    fn test_step_up_serde_roundtrip() {
        let original = CashflowSpec::step_up(
            0.03,
            vec![
                (
                    Date::from_calendar_date(2027, Month::January, 15).unwrap(),
                    0.045,
                ),
                (
                    Date::from_calendar_date(2029, Month::January, 15).unwrap(),
                    0.05,
                ),
            ],
            Tenor::semi_annual(),
            DayCount::Thirty360,
        )
        .expect("step-up coupons are finite");

        let json = serde_json::to_string(&original).expect("serialize");
        let deserialized: CashflowSpec = serde_json::from_str(&json).expect("deserialize");

        // Verify the roundtrip preserves the variant and key properties
        match &deserialized {
            CashflowSpec::StepUp(spec) => {
                assert_eq!(spec.initial_rate, Decimal::try_from(0.03).unwrap());
                assert_eq!(spec.step_schedule.len(), 2);
                assert_eq!(spec.schedule.get_frequency(), Tenor::semi_annual());
                assert_eq!(spec.schedule.get_day_count(), DayCount::Thirty360);
            }
            other => panic!("Expected StepUp variant, got {:?}", other),
        }
    }

    #[test]
    fn registered_bbsw_resets_same_day_on_the_sydney_calendar() {
        let inferred = CashflowSpec::floating(
            CurveId::new("AUD-BBSW-3M"),
            0.0,
            Tenor::quarterly(),
            DayCount::Act365F,
            None,
        )
        .expect("valid BBSW spec");
        let CashflowSpec::Floating(inferred) = inferred else {
            panic!("floating constructor returns a floating spec");
        };
        assert_eq!(inferred.rate_spec.reset_lag_days, 0);
        assert_eq!(
            inferred
                .schedule
                .get_calendar_id()
                .expect("calendar")
                .as_str(),
            "auce"
        );

        let explicit = CashflowSpec::floating(
            CurveId::new("AUD-BBSW-3M"),
            0.0,
            Tenor::quarterly(),
            DayCount::Act365F,
            Some(1),
        )
        .expect("explicit reset lag is valid");
        let CashflowSpec::Floating(explicit) = explicit else {
            panic!("floating constructor returns a floating spec");
        };
        assert_eq!(explicit.rate_spec.reset_lag_days, 1);
    }

    #[test]
    fn test_step_up_convenience_constructor() {
        let spec = CashflowSpec::step_up(
            0.03,
            vec![(
                Date::from_calendar_date(2028, Month::January, 15).unwrap(),
                0.045,
            )],
            Tenor::semi_annual(),
            DayCount::Thirty360,
        )
        .expect("step-up coupons are finite");

        assert_eq!(spec.frequency(), Tenor::semi_annual());
        assert_eq!(spec.day_count(), DayCount::Thirty360);

        match &spec {
            CashflowSpec::StepUp(s) => {
                assert_eq!(s.initial_rate, Decimal::try_from(0.03).unwrap());
                assert_eq!(s.step_schedule.len(), 1);
                assert_eq!(s.coupon_type, CouponType::Cash);
            }
            other => panic!("Expected StepUp variant, got {:?}", other),
        }
    }

    /// The `f64`-taking convenience constructors must reject a non-finite
    /// coupon with a validation error rather than silently coercing it to
    /// zero (the pre-fix behavior).
    #[test]
    fn non_finite_coupon_is_rejected() {
        assert!(
            CashflowSpec::fixed(f64::NAN, Tenor::semi_annual(), DayCount::Thirty360).is_err(),
            "NaN coupon must be rejected"
        );
        assert!(
            CashflowSpec::fixed(f64::INFINITY, Tenor::annual(), DayCount::Act365F).is_err(),
            "infinite coupon must be rejected"
        );
        assert!(
            CashflowSpec::floating(
                CurveId::new("USD-SOFR-3M"),
                f64::NAN,
                Tenor::quarterly(),
                DayCount::Act360,
                None
            )
            .is_err(),
            "NaN floating margin must be rejected"
        );
        assert!(
            CashflowSpec::step_up(
                f64::NEG_INFINITY,
                vec![],
                Tenor::semi_annual(),
                DayCount::Thirty360,
            )
            .is_err(),
            "non-finite step-up initial rate must be rejected"
        );
        // A non-finite rate buried in the step schedule is rejected too.
        assert!(
            CashflowSpec::step_up(
                0.03,
                vec![(
                    Date::from_calendar_date(2030, Month::January, 1).unwrap(),
                    f64::NAN,
                )],
                Tenor::semi_annual(),
                DayCount::Thirty360,
            )
            .is_err(),
            "non-finite step rate must be rejected"
        );
        // A finite coupon still constructs successfully.
        assert!(
            CashflowSpec::fixed(0.05, Tenor::semi_annual(), DayCount::Thirty360).is_ok(),
            "a finite coupon must still build"
        );
    }
}
