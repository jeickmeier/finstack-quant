//! Agency MBS passthrough instrument module.
//!
//! This module provides the [`AgencyMbsPassthrough`] instrument for modeling
//! agency mortgage-backed securities (FNMA, FHLMC, GNMA) with prepayment
//! modeling, explicit distribution calendars, factor-vintage metadata, and
//! separate pending P&I ownership ledgers.
//!
//! # Overview
//!
//! Agency MBS passthroughs are securities backed by pools of conforming
//! mortgages, guaranteed by government-sponsored enterprises (GSEs) or
//! government agencies. Cashflows from the underlying mortgages (principal
//! and interest) are passed through to investors under the stated net security
//! coupon (`1/12` monthly accrual on the 30/360 parent) and gross WAC
//! level-pay amortization.
//!
//! # Key Features
//!
//! - **Prepayment modeling**: PSA curves, constant CPR and CPR vectors via
//!   `PrepaymentModelSpec`; survival-exponent refinancing response and
//!   stochastic Hull-White paths through MC-OAS
//! - **Explicit payment rules**: [`MbsPaymentRule`] with explicit month offset,
//!   unclamped day rule, business-day convention, and qualified calendar ID
//! - **Factor-vintage & pending ledger**: [`FactorVintage`] and
//!   [`PendingDistribution`] separate determined prior-month P&I from the
//!   continuing balance projection
//! - **Risk metrics**: Monte Carlo OAS, frozen-strip Z-spread, effective
//!   duration/convexity, WAL, and key-rate DV01
//!
//! # Examples
//!
//! ```rust
//! use finstack_quant_valuations_fixed_income::mbs_passthrough::{
//!     AgencyMbsPassthrough, AgencyProgram, MbsPaymentRule, PoolType,
//! };
//! use finstack_quant_cashflows::builder::PrepaymentModelSpec;
//! use finstack_quant_core::currency::Currency;
//! use finstack_quant_core::money::Money;
//! use finstack_quant_core::dates::{Date, DayCount};
//! use finstack_quant_core::types::{CurveId, InstrumentId};
//! use time::Month;
//!
//! let mbs = AgencyMbsPassthrough::builder()
//!     .id(InstrumentId::new("FN-MA1234"))
//!     .pool_id("MA1234".into())
//!     .agency(AgencyProgram::Fnma)
//!     .pool_type(PoolType::Generic)
//!     .original_face(Money::from((1_000_000_i64, Currency::USD)))
//!     .current_face(Money::from((950_000_i64, Currency::USD)))
//!     .wac(0.045)
//!     .coupon(0.04)
//!     .servicing_fee_bp(25.0)
//!     .guarantee_fee_bp(25.0)
//!     .wam_months(348)
//!     .issue_date(Date::from_calendar_date(2024, Month::January, 1).unwrap())
//!     .issue_loan_age_months(0)
//!     .maturity(Date::from_calendar_date(2054, Month::January, 1).unwrap())
//!     .payment_rule(MbsPaymentRule::for_agency(AgencyProgram::Fnma, "usny").unwrap())
//!     .prepayment_spec(PrepaymentModelSpec::psa(1.0).unwrap())
//!     .discount_curve_id(CurveId::new("USD-OIS"))
//!     .day_count(DayCount::Thirty360)
//!     .build()
//!     .expect("Valid MBS");
//!
//! let example_mbs = AgencyMbsPassthrough::example().unwrap();
//! assert_eq!(mbs.agency, example_mbs.agency);
//! ```

#[doc(hidden)]
pub mod metrics;
#[doc(hidden)]
pub mod pricer;
mod types;

pub use metrics::mc_oas::{
    FrozenStripZSpreadResult, McOasConfig, McOasResult, McOasSolverControls,
    calculate_mc_oas_detailed, evaluate_mc_oas_price, frozen_strip_z_spread,
    frozen_strip_z_spread_from_clean,
};
pub use types::{
    AgencyMbsPassthrough, AgencyMbsPassthroughBuilder, AgencyProgram, FactorVintage,
    MbsPaymentRule, PaymentDayRule, PendingDistribution, PendingDistributionStatus, PoolType,
    PrepaymentResponseSpec, TerminalPrincipalRule,
};
