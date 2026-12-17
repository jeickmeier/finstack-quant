//! Credit-derivative numerical and ISDA constants.

/// Numerical tolerance constants for credit spread comparisons.
pub mod numerical {
    /// Tolerance for comparing floating-point rates and spreads.
    ///
    /// Used when checking if two rates or spreads are equal (1e-12).
    pub const RATE_COMPARISON_TOLERANCE: f64 = 1e-12;
}

/// ISDA 2014 standard recovery conventions.
pub mod isda {
    /// Standard recovery rate for senior unsecured debt (40%).
    pub const STANDARD_RECOVERY_SENIOR: f64 = 0.40;
}

/// Credit-derivative pricing numerical thresholds.
pub mod credit {
    /// Survival probability floor below which a reference entity is treated as defaulted.
    pub const SURVIVAL_PROBABILITY_FLOOR: f64 = 1e-15;

    /// Par spread risky-annuity denominator tolerance below which par spread is undefined.
    pub const PAR_SPREAD_DENOM_TOLERANCE: f64 = 1e-12;
}
