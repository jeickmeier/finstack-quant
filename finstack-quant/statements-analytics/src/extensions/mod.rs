//! Concrete extension implementations.
//!
//! - [`CorkscrewExtension`] — roll-forward validation for balance-sheet accounts
//! - [`CreditScorecardExtension`] — credit scorecard rating assignment

mod corkscrew;
mod scorecards;

pub use corkscrew::extension::{
    AccountType, ArticulationCheck, CorkscrewAccount, CorkscrewConfig, CorkscrewExtension,
    CorkscrewReport, CorkscrewStatus,
};
pub use scorecards::extension::CreditScorecardExtension;
pub use scorecards::report::{
    MinimumCheck, ScorecardFactorResult, ScorecardGroupResult, ScorecardReport, ScorecardStatus,
};
pub use scorecards::template::{
    AnalystScore, FactorScoring, MetricDirection, NotchAdjustment, NotchRule, ScorecardAggregation,
    ScorecardConfig, ScorecardFactor, ScorecardGroup, ScorecardTemplate,
    internal_scorecard_template,
};
