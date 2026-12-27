//! Quarterly borrower transitions. The ordered probit models the surviving
//! grade conditional on the start grade, fundamentals and macro conditions.
//! Default comes from a separate obligor hazard path. See Nickell, Perraudin
//! and Varotto (2001), Bank of England Working Paper 133.

mod evaluation;
mod ordered;

use ordered::{check_history, check_scale, probability_mass};

pub use evaluation::{
    EvaluateMigrationFit, EvaluateMigrationSpec, MigrationOutcome, evaluate_migration,
};
pub use ordered::{
    MigrationFit, MigrationRow, MigrationSpec, PredictMigrationFit, PredictMigrationSpec,
    migration, predict_migration,
};

#[cfg(test)]
mod tests;
