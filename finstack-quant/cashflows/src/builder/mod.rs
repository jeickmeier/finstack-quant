//! Composable cashflow builder for instruments.
//!
//! Entry point: `CashFlowSchedule::builder()`.
//!
//! # Types
//!
//! - `CashFlowSchedule`, `CashFlowBuilder`, `Notional`
//! - `FixedCouponSpec`, `FloatingCouponSpec`, `CouponType`
//! - `AmortizationSpec`, `FeeSpec`, `ScheduleParams`
//! - `PrepaymentModelSpec`, `DefaultModelSpec`, `RecoveryModelSpec`
//!   (credit calculators re-exported here; `CashFlowBuilder.build()` does not
//!   consume them)
//!
//! # Usage
//!
//! ```rust
//! use finstack_quant_core::currency::Currency;
//! use finstack_quant_core::dates::{Date, Tenor, DayCount, BusinessDayConvention, StubKind};
//! use finstack_quant_core::money::Money;
//! use finstack_quant_cashflows::builder::{
//!     CashFlowSchedule, CouponType, FixedCouponSpec, RollRule, ScheduleParams,
//! };
//! use rust_decimal_macros::dec;
//! use time::Month;
//!
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! let issue = Date::from_calendar_date(2025, Month::January, 15)?;
//! let maturity = Date::from_calendar_date(2026, Month::January, 15)?;
//!
//! let fixed_spec = FixedCouponSpec {
//!     coupon_type: CouponType::Cash,
//!     rate: dec!(0.05),
//!     schedule: ScheduleParams {
//!         frequency: Tenor::semi_annual(),
//!         day_count: DayCount::Thirty360,
//!         business_day_convention: BusinessDayConvention::ModifiedFollowing,
//!         calendar_id: "weekends_only".into(),
//!         stub: StubKind::ShortFront,
//!         end_of_month: false,
//!         payment_lag_days: 0,
//!         adjust_accrual_dates: false,
//!         roll_rule: RollRule::None,
//!     },
//! };
//!
//! let schedule = CashFlowSchedule::builder()
//!     .principal(Money::from((1_000_000_i64, Currency::USD)), issue, maturity)
//!     .fixed_cf(fixed_spec)
//!     .build(None, None)?;
//!
//! assert!(!schedule.get_flows().is_empty());
//! # Ok(())
//! # }
//! ```

mod compiler;
mod coupon_api;
mod credit_rates;
pub(crate) mod date_generation;
mod emission;
mod floating_replay;
pub(crate) mod index_conventions;
mod legs;
mod orchestrator;
mod overnight;
mod overnight_fixings;
pub(crate) mod periods;
mod pipeline;
mod rate_helpers;
pub(crate) mod schedule;
mod specs;

pub use credit_rates::{
    PSA_RAMP_MONTHS, PSA_TERMINAL_CPR, SDA_PEAK_CDR, abs_to_smm, annual_to_monthly,
    monthly_to_annual, psa_cpr,
};
pub use date_generation::{IcmaGrid, icma_coupon_period, icma_grid_from_dates, icma_year_fraction};
pub(crate) use emission::{
    GENERATED_PRINCIPAL_SCALE, ProjectedFeeSegment, ProjectedPeriodRate, generated_principal,
    post_modelled_principal,
};
pub use floating_replay::{
    CompiledFloatingCoupon, FloatingCouponEconomics, FloatingCouponPeriod,
    FloatingCouponReplayState, FloatingCouponSettlement, FloatingRateObservation,
};
pub use index_conventions::{
    RATE_INDEX_CONVENTIONS_JSON, RatePublication, overnight_index_basis, overnight_index_day_count,
    rate_publication_date, term_index_interval, term_reset_date, validate_projection_tenor,
};
pub use orchestrator::CashFlowBuilder;
pub use overnight::{
    OvernightObservationSchedule, OvernightObservationSlice, OvernightRateAccumulator,
    OvernightRateConstraints, OvernightRateReplay, overnight_day_count_basis,
};
pub use overnight_fixings::{OvernightFixing, OvernightFixings};
pub use periods::{
    BuildPeriodsParams, SchedulePeriod, build_periods, build_single_period, compute_reset_date,
    contractual_accrual, period_accrual, schedule_cashflow_accrual, term_reset_starts,
};
pub use pipeline::CompiledCashFlowPlan;
pub use rate_helpers::{
    FloatingRateParams, apply_bp_bounds, calculate_floating_rate, observed_index_fixing,
    observed_published_fixing, project_floating_rate, project_index_rate, project_overnight_rate,
};
pub use schedule::merge::merge_cashflow_schedules;
pub use schedule::table::CashFlowRow;
pub use schedule::types::{
    CashFlowMeta, CashFlowSchedule, CashflowRepresentation, OvernightCoupon,
};
pub use specs::amortization::{
    AmortizationSpec, LevelPaymentResetPolicy, Notional, PrepaymentApplicationOrder,
};
pub use specs::coupon::{
    CouponType, FixedCouponSpec, FloatingCouponSpec, FloatingLegCompounding, FloatingRateSpec,
    OvernightIndexConstraintApplication, StepUpCouponSpec,
};
pub use specs::default::DefaultModelSpec;
pub use specs::fees::{FeeAccrualBasis, FeeBase, FeeSpec, FeeTier, evaluate_fee_tiers};
pub use specs::prepayment::PrepaymentModelSpec;
pub use specs::principal::{PrincipalEventSpec, PrincipalExchange};
pub use specs::rate::RateSpec;
pub use specs::recovery::RecoveryModelSpec;
pub use specs::schedule::{RollRule, ScheduleParams};
