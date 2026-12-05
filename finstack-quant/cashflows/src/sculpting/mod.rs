//! DSCR / target-coverage debt sculpting solver.
//!
//! Sizes debt capacity and generates a sculpted principal repayment schedule
//! from forecast Cash Flow Available for Debt Service (CFADS) and contractual
//! coupon/schedule terms. The solver reuses [`crate::builder::CashFlowBuilder`]'s
//! exact schedule and rate projection so the emitted [`crate::builder::AmortizationSpec`]
//! reproduces target coverage ratios across `CashFlowBuilder`, `Bond`, `TermLoan`,
//! and `LeveredRealEstateEquity`.

mod solver;
mod spec;

pub use solver::sculpt_debt;
pub use spec::{
    CfadsAlignment, SculptedDebtResult, SculptedPeriod, SculptingBindingConstraint,
    SculptingConstraints, SculptingRequest, TargetDscrSpec,
};
